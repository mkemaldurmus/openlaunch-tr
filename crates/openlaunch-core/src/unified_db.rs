//! Read-only reader and query layer for the unified SQLite/FTS5 database
//! (`data/openlaunch_unified.sqlite`, WP10/WP12) and the WP18-B Single
//! Source of Truth read API:
//!
//! * [`UnifiedDb::dataset_ledger`] / [`UnifiedDb::ledger_summary`] read the
//!   per-dataset reconciliation table (`dataset_ledger`, missing in older DBs
//!   yields an empty ledger instead of an error).
//! * [`UnifiedDb::check_data_freshness`] compares `data/*/*` folders against
//!   `dataset_ledger` (directory metadata only, ~2 ms target) and reports
//!   new/modified/missing dataset folders.
//! * If `data/bmw/bmw-unified-db/bmw.sqlite` (or `OPENLAUNCH_BMW_DB`) exists
//!   it is `ATTACH`ed strictly read-only as schema `bmw`; the optional deep
//!   BMW job/coding/DTC index is merged by [`UnifiedDb::search_unified`]
//!   together with optional brand/kind filters.
//!
//! The database is opened strictly read-only (`SQLITE_OPEN_READ_ONLY`), so no
//! call in this module can mutate the 146 MB unified index (or the attached
//! BMW database, opened with URI `mode=ro`). Every returned row keeps its
//! provenance: `source` (the exact local file path), `confidence`
//! (`oem_manual`, `multi_source_confirmed`, `forum_reported`,
//! `imported_unverified`, `auto_glossary_tr` or
//! `generic_sae_tr_backfill`) and `vehicle_verified` (always `false`; no
//! record has been confirmed on a physical vehicle).
//!
//! FTS5 queries are built from alphanumeric tokens only and each token is
//! quoted before being passed to `MATCH`, so arbitrary user input cannot
//! inject FTS5 syntax (`OR`, `NEAR(...)`, `*`, `^`, parentheses, quotes...).
//! An empty or punctuation-only query returns no hits instead of an error.
//!
//! Database absence is a normal, non-panicking outcome: [`default_db_path`]
//! returns `None` when no database is present, [`UnifiedDb::open_read_only`]
//! returns a clean [`Error`] for missing, unreadable, invalid or incomplete
//! files, and a missing/broken BMW sidecar database never prevents opening
//! the main unified DB (`bmw_sqlite_attached()` simply stays `false`).

use crate::json::{self, Json};
use crate::transport::{Error, Result};
use crate::write_preflight::PreflightProfile;
use rusqlite::{Connection, OpenFlags, Row};
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

/// Allowed confidence tiers enforced by the unified DB schema.
pub const CONFIDENCE_TIERS: [&str; 6] = [
    "oem_manual",
    "multi_source_confirmed",
    "forum_reported",
    "imported_unverified",
    "auto_glossary_tr",
    "generic_sae_tr_backfill",
];

/// Base data tables counted by [`UnifiedDb::stats`] (FTS mirror tables are
/// not double-counted).
pub const BASE_TABLES: [&str; 11] = [
    "dtcs",
    "dids_pids",
    "proxi_coding",
    "ecus",
    "seedkey_refs",
    "routines",
    "can_messages",
    "manuals",
    "translations",
    "wmi",
    "sources",
];

/// FTS5 external-content index tables required by [`UnifiedDb::search_fts`].
pub const FTS_TABLES: [&str; 7] = [
    "dtcs_fts",
    "dids_pids_fts",
    "proxi_coding_fts",
    "ecus_fts",
    "seedkey_refs_fts",
    "manuals_fts",
    "can_messages_fts",
];

const REQUIRED_TABLES: [&str; 18] = [
    "dtcs",
    "dids_pids",
    "proxi_coding",
    "ecus",
    "seedkey_refs",
    "routines",
    "can_messages",
    "manuals",
    "translations",
    "wmi",
    "sources",
    "dtcs_fts",
    "dids_pids_fts",
    "proxi_coding_fts",
    "ecus_fts",
    "seedkey_refs_fts",
    "manuals_fts",
    "can_messages_fts",
];

const STATS_SQL: &str = "\
SELECT COUNT(*), \
       COALESCE(SUM(CASE WHEN vehicle_verified <> 0 THEN 1 ELSE 0 END), 0), \
       COALESCE(SUM(CASE WHEN confidence = 'oem_manual' THEN 1 ELSE 0 END), 0), \
       COALESCE(SUM(CASE WHEN confidence = 'multi_source_confirmed' THEN 1 ELSE 0 END), 0), \
       COALESCE(SUM(CASE WHEN confidence = 'forum_reported' THEN 1 ELSE 0 END), 0), \
       COALESCE(SUM(CASE WHEN confidence = 'imported_unverified' THEN 1 ELSE 0 END), 0), \
       COALESCE(SUM(CASE WHEN confidence = 'auto_glossary_tr' THEN 1 ELSE 0 END), 0), \
       COALESCE(SUM(CASE WHEN confidence = 'generic_sae_tr_backfill' THEN 1 ELSE 0 END), 0) \
FROM {table}";

const SEARCH_FTS_SQL: &str = "\
SELECT * FROM (\
  SELECT 'dtcs' AS kind, d.code AS identifier, \
         COALESCE(NULLIF(d.title, ''), NULLIF(d.title_tr, ''), '') AS title, \
         COALESCE(NULLIF(d.description, ''), NULLIF(d.description_tr, ''), '') AS description, \
         d.brand AS brand, d.source AS source, d.confidence AS confidence, \
         d.vehicle_verified AS vehicle_verified \
  FROM (SELECT rowid AS rid FROM dtcs_fts \
        WHERE dtcs_fts MATCH ?1 ORDER BY rowid LIMIT ?2) r \
  JOIN dtcs d ON d.id = r.rid\
) \
UNION ALL \
SELECT * FROM (\
  SELECT 'dids_pids' AS kind, d.identifier AS identifier, \
         COALESCE(NULLIF(d.name, ''), NULLIF(d.description, ''), '') AS title, \
         COALESCE(d.description, '') AS description, \
         d.brand AS brand, d.source AS source, d.confidence AS confidence, \
         d.vehicle_verified AS vehicle_verified \
  FROM (SELECT rowid AS rid FROM dids_pids_fts \
        WHERE dids_pids_fts MATCH ?1 ORDER BY rowid LIMIT ?2) r \
  JOIN dids_pids d ON d.id = r.rid\
) \
UNION ALL \
SELECT * FROM (\
  SELECT 'proxi_coding' AS kind, d.identifier AS identifier, \
         COALESCE(NULLIF(d.feature, ''), d.identifier) AS title, \
         COALESCE(NULLIF(d.notes, ''), d.values_json, '') AS description, \
         d.brand AS brand, d.source AS source, d.confidence AS confidence, \
         d.vehicle_verified AS vehicle_verified \
  FROM (SELECT rowid AS rid FROM proxi_coding_fts \
        WHERE proxi_coding_fts MATCH ?1 ORDER BY rowid LIMIT ?2) r \
  JOIN proxi_coding d ON d.id = r.rid\
) \
UNION ALL \
SELECT * FROM (\
  SELECT 'ecus' AS kind, d.identifier AS identifier, \
         COALESCE(d.name, '') AS title, \
         COALESCE(NULLIF(d.platform, ''), NULLIF(d.vehicle, ''), NULLIF(d.part_number, ''), '') AS description, \
         d.brand AS brand, d.source AS source, d.confidence AS confidence, \
         d.vehicle_verified AS vehicle_verified \
  FROM (SELECT rowid AS rid FROM ecus_fts \
        WHERE ecus_fts MATCH ?1 ORDER BY rowid LIMIT ?2) r \
  JOIN ecus d ON d.id = r.rid\
) \
UNION ALL \
SELECT * FROM (\
  SELECT 'seedkey_refs' AS kind, d.identifier AS identifier, \
         COALESCE(NULLIF(d.name, ''), NULLIF(d.provider, ''), d.identifier) AS title, \
         trim(COALESCE(d.provider, '') || ' ' || COALESCE(d.access_level, '')) AS description, \
         d.brand AS brand, d.source AS source, d.confidence AS confidence, \
         d.vehicle_verified AS vehicle_verified \
  FROM (SELECT rowid AS rid FROM seedkey_refs_fts \
        WHERE seedkey_refs_fts MATCH ?1 ORDER BY rowid LIMIT ?2) r \
  JOIN seedkey_refs d ON d.id = r.rid\
) \
UNION ALL \
SELECT * FROM (\
  SELECT 'manuals' AS kind, d.identifier AS identifier, \
         COALESCE(NULLIF(d.title, ''), d.identifier) AS title, \
         COALESCE(NULLIF(d.path, ''), substr(COALESCE(d.content, ''), 1, 240), '') AS description, \
         d.brand AS brand, d.source AS source, d.confidence AS confidence, \
         d.vehicle_verified AS vehicle_verified \
  FROM (SELECT rowid AS rid FROM manuals_fts \
        WHERE manuals_fts MATCH ?1 ORDER BY rowid LIMIT ?2) r \
  JOIN manuals d ON d.id = r.rid\
) \
UNION ALL \
SELECT * FROM (\
  SELECT 'can_messages' AS kind, d.identifier AS identifier, \
         COALESCE(d.name, '') AS title, \
         COALESCE(NULLIF(trim(COALESCE(d.bus, '') || ' ' || COALESCE(d.vehicle, '')), ''), \
                  substr(COALESCE(d.content, ''), 1, 240), '') AS description, \
         d.brand AS brand, d.source AS source, d.confidence AS confidence, \
         d.vehicle_verified AS vehicle_verified \
  FROM (SELECT rowid AS rid FROM can_messages_fts \
        WHERE can_messages_fts MATCH ?1 ORDER BY rowid LIMIT ?2) r \
  JOIN can_messages d ON d.id = r.rid\
)";

const DTC_COLUMNS: &str = "code, brand, title, title_tr, description, description_tr, \
                            source, confidence, vehicle_verified";

const PROXI_COLUMNS: &str = "kind, identifier, brand, platform, byte_index, bit_mask, \
                             feature, values_json, notes, source, confidence, vehicle_verified";

const ROUTINE_COLUMNS: &str = "kind, identifier, name, description, ecu, routine_id, options, \
                               procedure, brand, source, confidence, vehicle_verified";

const SEEDKEY_COLUMNS: &str = "kind, identifier, name, provider, access_level, seed_length, \
                               key_length, brand, scope, keys, extra, source, confidence, \
                               vehicle_verified";

const SEARCH_CODES_SQL: &str = "\
SELECT code, brand, title, title_tr, description, description_tr, source, confidence, vehicle_verified \
FROM dtcs WHERE code >= ?1 AND code < ?2 \
ORDER BY code ASC, brand ASC, scope ASC, id ASC LIMIT ?3";

const WMI_SQL: &str = "\
SELECT kind, code, name, scope, source, confidence, vehicle_verified \
FROM wmi WHERE code = ?1 COLLATE NOCASE \
ORDER BY CASE WHEN scope = '' THEN 0 ELSE 1 END, id ASC LIMIT 1";

/// Provenance `source` written on hits read from the attached BMW index.
const BMW_SQLITE_SOURCE: &str = "data/bmw/bmw-unified-db/bmw.sqlite";
/// Environment override for the optional read-only BMW SQLite sidecar.
const BMW_DB_ENV: &str = "OPENLAUNCH_BMW_DB";
/// Default filename of the runtime real-vehicle verification overlay.
pub const VERIFIED_OVERLAY_FILENAME: &str = "verified_overlay.sqlite";
/// Environment override for the runtime real-vehicle verification overlay.
pub const VERIFIED_OVERLAY_ENV: &str = "OPENLAUNCH_VERIFIED_OVERLAY";

/// Schema for the runtime `verified_overlay.sqlite` written only by
/// `verify-session --promote` from real-vehicle session evidence. The base
/// `openlaunch_unified.sqlite` tables remain untouched and unverified.
pub const VERIFIED_OVERLAY_SCHEMA_SQL: &str = "\
CREATE TABLE IF NOT EXISTS verified_sessions ( \
    session_sha256 TEXT PRIMARY KEY, \
    source_path TEXT NOT NULL, \
    vin TEXT NOT NULL, \
    verified_at TEXT NOT NULL, \
    iface TEXT, \
    os TEXT, \
    adapter TEXT, \
    records_promoted INTEGER NOT NULL DEFAULT 0, \
    vehicle_verified INTEGER NOT NULL DEFAULT 1 \
); \
CREATE TABLE IF NOT EXISTS verified_records ( \
    kind TEXT NOT NULL, \
    identifier TEXT NOT NULL, \
    brand TEXT NOT NULL, \
    vin TEXT NOT NULL, \
    verified_at TEXT NOT NULL, \
    session_sha256 TEXT NOT NULL, \
    evidence_json TEXT NOT NULL, \
    data_hex TEXT NOT NULL, \
    PRIMARY KEY (kind, identifier, brand, vin, session_sha256) \
); \
CREATE INDEX IF NOT EXISTS idx_verified_records_kind_identifier \
    ON verified_records(kind, identifier); \
CREATE INDEX IF NOT EXISTS idx_verified_records_vin \
    ON verified_records(vin);";

/// Initialize (or verify) the runtime verified-overlay schema on an open
/// writable SQLite connection. Never called by `UnifiedDb` read paths.
pub fn init_verified_overlay_schema(conn: &Connection) -> Result<()> {
    conn.execute_batch(VERIFIED_OVERLAY_SCHEMA_SQL)?;
    Ok(())
}
/// Relations that must exist in the attached `bmw` schema before it is used.
const REQUIRED_BMW_RELATIONS: [&str; 4] = ["search", "v_did", "fdl_code", "job"];
/// Raw `bmw.search.kind` values grouped under my unified kind names.
const BMW_GROUPS: [&str; 8] = [
    "job",
    "coding",
    "ecu",
    "dtc",
    "did",
    "measurement",
    "option",
    "translation",
];

// ---------------------------------------------------------------------------
// Public row types
// ---------------------------------------------------------------------------

/// Real-vehicle proof attached to a row whose kind/identifier/brand matches a
/// promoted record in the runtime `verified_overlay.sqlite`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerificationEvidence {
    pub vin: String,
    pub verified_at: String,
    pub session_sha256: String,
}

fn push_verification_json(
    entries: &mut Vec<(&'static str, Json)>,
    vehicle_verified: bool,
    verification: &Option<VerificationEvidence>,
) {
    entries.push(("vehicle_verified", Json::Bool(vehicle_verified)));
    if vehicle_verified {
        if let Some(evidence) = verification {
            entries.push(("vin", jstr(&evidence.vin)));
            entries.push(("verified_at", jstr(&evidence.verified_at)));
            entries.push(("session_sha256", jstr(&evidence.session_sha256)));
        }
    }
}

/// Tier value that quarantines synthetic placeholder rows (for example the
/// `erdesigns-delphi-obd` `0x0301..0x0305` actuator entries) from every live
/// execution and listing path.
pub const SYNTHETIC_PLACEHOLDER_TIER: &str = "synthetic_placeholder";

/// Supported workshop routine categories used by `routines-db` and the DB
/// catalog bridge.
pub const ROUTINE_CATEGORIES: [&str; 9] = [
    "oil", "dpf", "epb", "injector", "bms", "sas", "tba", "bleed", "actuator",
];

/// Workshop service category used for filtering and safety preconditions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RoutineCategory {
    Oil,
    Dpf,
    Epb,
    Injector,
    Bms,
    Sas,
    Tba,
    Bleed,
    Actuator,
}

impl RoutineCategory {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().replace('_', "-").as_str() {
            "oil" | "oil-reset" | "service" | "service-reset" => Some(RoutineCategory::Oil),
            "dpf" | "dpf-regen" | "particulate" | "fap" => Some(RoutineCategory::Dpf),
            "epb" | "epb-service" | "parking-brake" => Some(RoutineCategory::Epb),
            "injector" | "injectors" | "ima" | "c2i" => Some(RoutineCategory::Injector),
            "bms" | "battery" | "battery-registration" => Some(RoutineCategory::Bms),
            "sas" | "steering-angle" | "steering" => Some(RoutineCategory::Sas),
            "tba" | "throttle" | "throttle-relearn" => Some(RoutineCategory::Tba),
            "bleed" | "abs-bleed" | "abs-brake-bleed" | "brake-bleed" => {
                Some(RoutineCategory::Bleed)
            }
            "actuator" | "actuators" | "ioctl" | "actuation" => Some(RoutineCategory::Actuator),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            RoutineCategory::Oil => "oil",
            RoutineCategory::Dpf => "dpf",
            RoutineCategory::Epb => "epb",
            RoutineCategory::Injector => "injector",
            RoutineCategory::Bms => "bms",
            RoutineCategory::Sas => "sas",
            RoutineCategory::Tba => "tba",
            RoutineCategory::Bleed => "bleed",
            RoutineCategory::Actuator => "actuator",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            RoutineCategory::Oil => "Oil / service interval reset",
            RoutineCategory::Dpf => "DPF regeneration / reset",
            RoutineCategory::Epb => "EPB service mode / calibration",
            RoutineCategory::Injector => "Injector coding / test",
            RoutineCategory::Bms => "Battery registration / BMS",
            RoutineCategory::Sas => "Steering angle sensor calibration",
            RoutineCategory::Tba => "Throttle / accelerator adaptation",
            RoutineCategory::Bleed => "ABS / brake hydraulic bleed",
            RoutineCategory::Actuator => "Actuator / bidirectional test",
        }
    }

    pub fn keywords(self) -> &'static [&'static str] {
        match self {
            RoutineCategory::Oil => &[
                "oil",
                "huile",
                "vidange",
                "service interval",
                "service_interval",
                "service reset",
                "service-reset",
            ],
            RoutineCategory::Dpf => &[
                "dpf",
                "particle filter",
                "particulate filter",
                "fap",
                "regen",
            ],
            RoutineCategory::Epb => &[
                "epb",
                "parking brake",
                "parking_brake",
                "caliper",
                "handbrake",
                "frein de stationnement",
            ],
            RoutineCategory::Injector => &[
                "injector",
                "injecteur",
                "injector coding",
                "c2i",
                "ima ",
            ],
            RoutineCategory::Bms => &[
                "battery",
                "batterie",
                "bms",
                "batterieregistrierung",
            ],
            RoutineCategory::Sas => &[
                "steering angle",
                "steering_angle",
                "steering wheel angle",
                "lenkwinkel",
                "angle sensor",
                " sas",
            ],
            RoutineCategory::Tba => &[
                "throttle",
                "accelerator",
                "pedal",
                "papillon",
                "drossel",
                "tba",
            ],
            RoutineCategory::Bleed => &[
                "bleed",
                "bleeding",
                "purge",
                "entlueft",
                "entlüft",
                "luft in",
            ],
            RoutineCategory::Actuator => &[
                "actuator",
                "actuation",
                "ioctl",
                "output control",
                "output_control",
                "actuator_test",
                "gds4all_actuationtest",
            ],
        }
    }

    pub fn matches_text(self, text: &str) -> bool {
        let lower = text.to_ascii_lowercase();
        self.keywords().iter().any(|kw| lower.contains(kw))
    }

    pub fn preflight_profile(self) -> PreflightProfile {
        match self {
            RoutineCategory::Dpf => PreflightProfile::KoerStationary,
            RoutineCategory::Epb | RoutineCategory::Bleed => PreflightProfile::KoeoHighVoltage,
            _ => PreflightProfile::KoeoStandard,
        }
    }

    pub fn preconditions(self) -> &'static [&'static str] {
        match self {
            RoutineCategory::Oil => &[
                "Ignition on, engine off (KOEO), vehicle stationary",
                "Battery voltage >= 11.8 V (KoeoStandard profile)",
                "Perform after the oil and filter change is complete",
                "Catalog entry is unverified (vehicle_verified:false); confirm ECU/RID on vehicle",
            ],
            RoutineCategory::Dpf => &[
                "Engine running at operating temperature (RPM > 400), coolant >= 70 C",
                "Vehicle stationary (0 km/h), park outdoors on level ground",
                "Handbrake on, transmission in P/N, exhaust area clear (exhaust > 600 C risk)",
                "Keep TesterPresent active and poll RoutineControl 0x31 0x03 status",
                "Catalog entry is unverified (vehicle_verified:false); confirm ECU/RID on vehicle",
            ],
            RoutineCategory::Epb => &[
                "Ignition on, engine off (KOEO) with external battery charger/support",
                "Battery voltage >= 12.5 V (KoeoHighVoltage profile)",
                "Vehicle level, transmission in P/N, wheels chocked; EPB released before retract",
                "Never close/calibrate calipers while pads/calipers are removed",
                "Catalog entry is unverified (vehicle_verified:false); confirm ECU/RID on vehicle",
            ],
            RoutineCategory::Injector => &[
                "Ignition on, engine off (KOEO) unless OEM test requires running engine",
                "Battery voltage >= 11.8 V (KoeoStandard profile)",
                "Record injector IMA/C2I/trim codes before writing; read back and verify after write",
                "Catalog entry is unverified (vehicle_verified:false); confirm ECU/RID on vehicle",
            ],
            RoutineCategory::Bms => &[
                "Ignition on, engine off (KOEO), battery voltage >= 11.8 V",
                "Replacement battery capacity/type/serial known before registering",
                "Catalog entry is unverified (vehicle_verified:false); confirm ECU/RID on vehicle",
            ],
            RoutineCategory::Sas => &[
                "Vehicle on level ground, wheels straight ahead",
                "Ignition on, engine off (KOEO), battery voltage >= 11.8 V",
                "Do not turn the steering wheel during calibration",
                "Catalog entry is unverified (vehicle_verified:false); confirm ECU/RID on vehicle",
            ],
            RoutineCategory::Tba => &[
                "Ignition on, engine off (KOEO), all consumers off",
                "Do not touch the accelerator pedal during relearn",
                "Battery voltage >= 11.8 V (KoeoStandard profile)",
                "Catalog entry is unverified (vehicle_verified:false); confirm ECU/RID on vehicle",
            ],
            RoutineCategory::Bleed => &[
                "Ignition on, engine off (KOEO) with battery charger/support",
                "Battery voltage >= 12.5 V (KoeoHighVoltage profile)",
                "Keep brake fluid reservoir topped up; bleed at calipers as instructed",
                "Catalog entry is unverified (vehicle_verified:false); confirm ECU/RID on vehicle",
            ],
            RoutineCategory::Actuator => &[
                "Ignition on, engine off (KOEO) unless OEM test requires engine running",
                "Battery voltage >= 11.8 V; keep hands/tools clear of moving parts",
                "Use IoControlGuard so 0x2F 0x00 ReturnControlToECU is sent on exit/error",
                "Catalog entry is unverified (vehicle_verified:false); confirm DID/service on vehicle",
            ],
        }
    }

    /// SQLite `LIKE` patterns (already wrapped in `%...%`) for this category.
    pub fn sql_patterns(self) -> Vec<String> {
        self.keywords()
            .iter()
            .map(|kw| format!("%{}%", kw.to_ascii_lowercase()))
            .collect()
    }
}

/// Classify one routine/actuator row from its text fields. Returns the first
/// matching category in deterministic order (specific service categories
/// before the generic actuator bucket).
pub fn classify_routine_category(
    kind: &str,
    identifier: &str,
    name: &str,
    description: &str,
    options: &str,
    procedure: &str,
    extra: &str,
) -> Option<RoutineCategory> {
    let haystack = format!(
        "{kind} {identifier} {name} {description} {options} {procedure} {extra}"
    )
    .to_ascii_lowercase();
    [
        RoutineCategory::Oil,
        RoutineCategory::Dpf,
        RoutineCategory::Epb,
        RoutineCategory::Injector,
        RoutineCategory::Bms,
        RoutineCategory::Sas,
        RoutineCategory::Tba,
        RoutineCategory::Bleed,
        RoutineCategory::Actuator,
    ]
    .into_iter()
    .find(|category| category.matches_text(&haystack))
}

/// One actuator / IO-control candidate aggregated from `routines`,
/// `dids_pids` or `proxi_coding` (0x2F/0x30-like rows). Always keeps
/// `vehicle_verified: false`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActuationRow {
    /// Source table: `routines`, `dids_pids` or `proxi_coding`.
    pub source_table: String,
    pub kind: String,
    pub identifier: String,
    pub name: Option<String>,
    pub description: Option<String>,
    pub brand: String,
    pub ecu: Option<String>,
    pub routine_id: Option<String>,
    pub options: Option<String>,
    pub procedure: Option<String>,
    pub extra: String,
    pub source: String,
    pub confidence: String,
    pub vehicle_verified: bool,
}

impl ActuationRow {
    pub fn to_json(&self) -> Json {
        jobj(vec![
            ("source_table", jstr(&self.source_table)),
            ("kind", jstr(&self.kind)),
            ("identifier", jstr(&self.identifier)),
            ("name", jopt(&self.name)),
            ("description", jopt(&self.description)),
            ("brand", jstr(&self.brand)),
            ("ecu", jopt(&self.ecu)),
            ("routine_id", jopt(&self.routine_id)),
            ("options", jopt(&self.options)),
            ("procedure", jopt(&self.procedure)),
            ("extra", jstr(&self.extra)),
            ("source", jstr(&self.source)),
            ("confidence", jstr(&self.confidence)),
            ("vehicle_verified", Json::Bool(false)),
        ])
    }
}

/// One ranked hit from [`UnifiedDb::search_fts`]. `kind` is the base table
/// name (`dtcs`, `dids_pids`, `proxi_coding`, `ecus`, `seedkey_refs`,
/// `manuals` or `can_messages`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchHit {
    pub kind: String,
    pub identifier: String,
    pub title: String,
    pub description: String,
    pub brand: String,
    pub source: String,
    pub confidence: String,
    pub vehicle_verified: bool,
    pub verification: Option<VerificationEvidence>,
}

impl SearchHit {
    pub fn to_json(&self) -> Json {
        let mut entries = vec![
            ("kind", jstr(&self.kind)),
            ("identifier", jstr(&self.identifier)),
            ("title", jstr(&self.title)),
            ("description", jstr(&self.description)),
            ("brand", jstr(&self.brand)),
            ("source", jstr(&self.source)),
            ("confidence", jstr(&self.confidence)),
        ];
        push_verification_json(&mut entries, self.vehicle_verified, &self.verification);
        jobj(entries)
    }
}

/// A DTC lookup row from `dtcs`, preserving both English and Turkish text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DtcRow {
    pub code: String,
    pub brand: String,
    pub title: Option<String>,
    pub title_tr: Option<String>,
    pub description: Option<String>,
    pub description_tr: Option<String>,
    pub source: String,
    pub confidence: String,
    pub vehicle_verified: bool,
    pub verification: Option<VerificationEvidence>,
}

impl DtcRow {
    pub fn to_json(&self) -> Json {
        let mut entries = vec![
            ("code", jstr(&self.code)),
            ("brand", jstr(&self.brand)),
            ("title", jopt(&self.title)),
            ("title_tr", jopt(&self.title_tr)),
            ("description", jopt(&self.description)),
            ("description_tr", jopt(&self.description_tr)),
            ("source", jstr(&self.source)),
            ("confidence", jstr(&self.confidence)),
        ];
        push_verification_json(&mut entries, self.vehicle_verified, &self.verification);
        jobj(entries)
    }
}

/// A PROXI / coding byte row from `proxi_coding`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProxiRow {
    pub kind: String,
    pub identifier: String,
    pub brand: String,
    pub platform: String,
    pub byte_index: Option<u8>,
    pub bit_mask: Option<String>,
    pub feature: Option<String>,
    pub values_json: String,
    pub notes: Option<String>,
    pub source: String,
    pub confidence: String,
    pub vehicle_verified: bool,
}

impl ProxiRow {
    pub fn to_json(&self) -> Json {
        jobj(vec![
            ("kind", jstr(&self.kind)),
            ("identifier", jstr(&self.identifier)),
            ("brand", jstr(&self.brand)),
            ("platform", jstr(&self.platform)),
            (
                "byte_index",
                self.byte_index.map_or(Json::Null, |v| Json::Number(f64::from(v))),
            ),
            ("bit_mask", jopt(&self.bit_mask)),
            ("feature", jopt(&self.feature)),
            ("values_json", jstr(&self.values_json)),
            ("notes", jopt(&self.notes)),
            ("source", jstr(&self.source)),
            ("confidence", jstr(&self.confidence)),
            ("vehicle_verified", Json::Bool(false)),
        ])
    }
}

/// A service/actuator routine reference from `routines`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoutineRow {
    pub kind: String,
    pub identifier: String,
    pub name: Option<String>,
    pub description: Option<String>,
    pub ecu: Option<String>,
    pub routine_id: Option<String>,
    pub options: Option<String>,
    pub procedure: Option<String>,
    pub brand: String,
    pub source: String,
    pub confidence: String,
    pub vehicle_verified: bool,
}

impl RoutineRow {
    pub fn to_json(&self) -> Json {
        jobj(vec![
            ("kind", jstr(&self.kind)),
            ("identifier", jstr(&self.identifier)),
            ("name", jopt(&self.name)),
            ("description", jopt(&self.description)),
            ("ecu", jopt(&self.ecu)),
            ("routine_id", jopt(&self.routine_id)),
            ("options", jopt(&self.options)),
            ("procedure", jopt(&self.procedure)),
            ("brand", jstr(&self.brand)),
            ("source", jstr(&self.source)),
            ("confidence", jstr(&self.confidence)),
            ("vehicle_verified", Json::Bool(false)),
        ])
    }
}

/// A seed-key algorithm/ECU-record reference from `seedkey_refs` (UnlockECU,
/// PSA seed-key attributes, key platforms, etc.).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SeedkeyRow {
    pub kind: String,
    pub identifier: String,
    pub name: Option<String>,
    pub provider: String,
    pub access_level: Option<String>,
    pub seed_length: Option<i64>,
    pub key_length: Option<i64>,
    pub brand: String,
    pub scope: String,
    pub keys_json: String,
    pub extra_json: String,
    pub source: String,
    pub confidence: String,
    pub vehicle_verified: bool,
}

impl SeedkeyRow {
    pub fn to_json(&self) -> Json {
        jobj(vec![
            ("kind", jstr(&self.kind)),
            ("identifier", jstr(&self.identifier)),
            ("name", jopt(&self.name)),
            ("provider", jstr(&self.provider)),
            ("access_level", jopt(&self.access_level)),
            (
                "seed_length",
                self.seed_length.map_or(Json::Null, |v| Json::Number(v as f64)),
            ),
            (
                "key_length",
                self.key_length.map_or(Json::Null, |v| Json::Number(v as f64)),
            ),
            ("brand", jstr(&self.brand)),
            ("scope", jstr(&self.scope)),
            ("keys_json", jstr(&self.keys_json)),
            ("extra_json", jstr(&self.extra_json)),
            ("source", jstr(&self.source)),
            ("confidence", jstr(&self.confidence)),
            ("vehicle_verified", Json::Bool(false)),
        ])
    }
}

/// A World Manufacturer Identifier row from `wmi`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WmiRow {
    pub kind: String,
    pub code: String,
    pub name: Option<String>,
    pub scope: String,
    pub source: String,
    pub confidence: String,
    pub vehicle_verified: bool,
}

impl WmiRow {
    pub fn to_json(&self) -> Json {
        jobj(vec![
            ("kind", jstr(&self.kind)),
            ("code", jstr(&self.code)),
            ("name", jopt(&self.name)),
            ("scope", jstr(&self.scope)),
            ("source", jstr(&self.source)),
            ("confidence", jstr(&self.confidence)),
            ("vehicle_verified", Json::Bool(false)),
        ])
    }
}

/// Row count and `vehicle_verified` proof for one base table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TableStat {
    pub table: String,
    pub rows: u64,
    pub vehicle_verified_nonzero: u64,
}

impl TableStat {
    pub fn to_json(&self) -> Json {
        jobj(vec![
            ("table", jstr(&self.table)),
            ("rows", jnum_u64(self.rows)),
            ("vehicle_verified_nonzero", jnum_u64(self.vehicle_verified_nonzero)),
        ])
    }
}

/// Count of rows for one confidence tier.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfidenceStat {
    pub confidence: String,
    pub rows: u64,
}

/// Summary returned by [`UnifiedDb::stats`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DbStats {
    pub tables: Vec<TableStat>,
    pub total_rows: u64,
    pub confidence: Vec<ConfidenceStat>,
    pub vehicle_verified_nonzero: u64,
    pub all_vehicle_verified_false: bool,
}

impl DbStats {
    pub fn to_json(&self) -> Json {
        let tables = Json::Array(self.tables.iter().map(TableStat::to_json).collect());
        let confidence = Json::Object(
            self.confidence
                .iter()
                .map(|c| (c.confidence.clone(), jnum_u64(c.rows)))
                .collect(),
        );
        jobj(vec![
            ("tables", tables),
            ("total_rows", jnum_u64(self.total_rows)),
            ("confidence", confidence),
            ("vehicle_verified_nonzero", jnum_u64(self.vehicle_verified_nonzero)),
            ("all_vehicle_verified_false", Json::Bool(self.all_vehicle_verified_false)),
        ])
    }
}

/// One row from the WP18-B `dataset_ledger` reconciliation table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DatasetLedgerRow {
    pub dataset: String,
    pub status: String,
    pub ingestor: Option<String>,
    pub file_count: i64,
    pub total_bytes: i64,
    pub latest_mtime_ns: Option<i64>,
    pub sqlite_rows: i64,
    pub license: Option<String>,
    pub reason: Option<String>,
    pub synced_at: Option<String>,
}

impl DatasetLedgerRow {
    pub fn to_json(&self) -> Json {
        jobj(vec![
            ("dataset", jstr(&self.dataset)),
            ("status", jstr(&self.status)),
            ("ingestor", jopt(&self.ingestor)),
            ("file_count", jnum_i64(self.file_count)),
            ("total_bytes", jnum_i64(self.total_bytes)),
            ("latest_mtime_ns", jopt_i64(self.latest_mtime_ns)),
            ("sqlite_rows", jnum_i64(self.sqlite_rows)),
            ("license", jopt(&self.license)),
            ("reason", jopt(&self.reason)),
            ("synced_at", jopt(&self.synced_at)),
        ])
    }
}

/// Aggregate reconciliation view returned by [`UnifiedDb::ledger_summary`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LedgerSummary {
    pub total: u64,
    pub in_sqlite: u64,
    pub attached_sqlite: u64,
    pub external_tool: u64,
    pub no_usable_data: u64,
    pub unlinked_data: u64,
    pub rows: Vec<DatasetLedgerRow>,
}

impl LedgerSummary {
    pub fn to_json(&self) -> Json {
        let all_reconciled = self.unlinked_data == 0 && self.total > 0;
        let rows = Json::Array(self.rows.iter().map(DatasetLedgerRow::to_json).collect());
        jobj(vec![
            ("total", jnum_u64(self.total)),
            ("in_sqlite", jnum_u64(self.in_sqlite)),
            ("attached_sqlite", jnum_u64(self.attached_sqlite)),
            ("external_tool", jnum_u64(self.external_tool)),
            ("no_usable_data", jnum_u64(self.no_usable_data)),
            ("unlinked_data", jnum_u64(self.unlinked_data)),
            ("all_reconciled", Json::Bool(all_reconciled)),
            ("rows", rows),
        ])
    }
}

/// Aggregate WP22-B file-level ledger summary returned by
/// [`UnifiedDb::file_ledger_summary`] / [`UnifiedDb::file_ledger_summary_with_data_dir`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FileLedgerSummary {
    pub total_files: u64,
    pub ingested: u64,
    pub duplicate: u64,
    pub non_data_code: u64,
    pub raw_trace: u64,
    pub quarantined: u64,
    pub unaccounted: u64,
    pub unaccounted_data_files: u64,
}

impl FileLedgerSummary {
    pub fn to_json(&self) -> Json {
        let all_accounted = self.total_files > 0 && self.unaccounted == 0;
        jobj(vec![
            ("total_files", jnum_u64(self.total_files)),
            ("ingested", jnum_u64(self.ingested)),
            ("duplicate", jnum_u64(self.duplicate)),
            ("non_data_code", jnum_u64(self.non_data_code)),
            ("raw_trace", jnum_u64(self.raw_trace)),
            ("quarantined", jnum_u64(self.quarantined)),
            ("unaccounted", jnum_u64(self.unaccounted)),
            ("unaccounted_data_files", jnum_u64(self.unaccounted_data_files)),
            ("all_accounted", Json::Bool(all_accounted)),
        ])
    }
}

/// Aggregate WP29 `web_url_ledger` summary returned by
/// [`UnifiedDb::web_url_ledger_summary`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WebUrlLedgerSummary {
    pub total_urls: u64,
    pub repo_slugs: u64,
    pub git_clones: u64,
    pub downloaded_ingested: u64,
    pub downloaded_tool_or_ref: u64,
    pub checked_no_data: u64,
    pub rejected_policy: u64,
    pub dead_end: u64,
    pub synced: bool,
    pub synced_at: Option<String>,
}

impl WebUrlLedgerSummary {
    pub fn to_json(&self) -> Json {
        jobj(vec![
            ("total_urls", jnum_u64(self.total_urls)),
            ("repo_slugs", jnum_u64(self.repo_slugs)),
            ("git_clones", jnum_u64(self.git_clones)),
            ("downloaded_ingested", jnum_u64(self.downloaded_ingested)),
            ("downloaded_tool_or_ref", jnum_u64(self.downloaded_tool_or_ref)),
            ("checked_no_data", jnum_u64(self.checked_no_data)),
            ("rejected_policy", jnum_u64(self.rejected_policy)),
            ("dead_end_http_or_paywall", jnum_u64(self.dead_end)),
            ("synced", Json::Bool(self.synced)),
            ("synced_at", jopt(&self.synced_at)),
        ])
    }
}

/// Result of comparing on-disk `data/*/*` dataset folders with
/// `dataset_ledger`, returned by [`UnifiedDb::check_data_freshness`] and the
/// free [`check_data_freshness`] helper.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DataFreshness {
    pub stale: bool,
    pub disk_dataset_count: usize,
    pub ledger_dataset_count: usize,
    pub new_datasets: Vec<String>,
    pub modified_datasets: Vec<String>,
    pub missing_datasets: Vec<String>,
    pub checked_in_us: u64,
    pub warning: Option<String>,
}

impl DataFreshness {
    pub fn has_warning(&self) -> bool {
        self.warning.is_some() || self.stale
    }

    pub fn to_json(&self) -> Json {
        let list = |values: &[String]| Json::Array(values.iter().map(|v| jstr(v)).collect());
        jobj(vec![
            ("stale", Json::Bool(self.stale)),
            ("disk_dataset_count", jnum_u64(self.disk_dataset_count as u64)),
            (
                "ledger_dataset_count",
                jnum_u64(self.ledger_dataset_count as u64),
            ),
            ("new_datasets", list(&self.new_datasets)),
            ("modified_datasets", list(&self.modified_datasets)),
            ("missing_datasets", list(&self.missing_datasets)),
            ("checked_in_us", jnum_u64(self.checked_in_us)),
            (
                "warning",
                self.warning.as_deref().map_or(Json::Null, jstr),
            ),
            ("has_warning", Json::Bool(self.has_warning())),
        ])
    }
}

/// A counted name (used for the top ECU names in a vehicle summary).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NamedCount {
    pub name: String,
    pub count: u64,
}

impl NamedCount {
    pub fn to_json(&self) -> Json {
        jobj(vec![
            ("name", jstr(&self.name)),
            ("count", jnum_u64(self.count)),
        ])
    }
}

/// Lightweight per-brand capability/data counts used by mechanic-facing
/// coverage guides (no sample rows, no FTS/AI work). All rows are counted
/// from the unified read-only database using the same brand alias/group
/// expansion as [`UnifiedDb::vehicle_summary`].
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct BrandSupportCounts {
    pub ecu_count: u64,
    pub dtc_count: u64,
    pub did_count: u64,
    pub proxi_count: u64,
    pub routine_count: u64,
    pub topology_count: u64,
}

impl BrandSupportCounts {
    pub fn total(&self) -> u64 {
        self.ecu_count
            .saturating_add(self.dtc_count)
            .saturating_add(self.did_count)
            .saturating_add(self.proxi_count)
            .saturating_add(self.routine_count)
            .saturating_add(self.topology_count)
    }
}

/// Per-brand overview returned by [`UnifiedDb::vehicle_summary`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VehicleSummary {
    pub brand: String,
    pub ecu_count: u64,
    pub dtc_count: u64,
    pub did_count: u64,
    pub proxi_count: u64,
    pub routine_count: u64,
    pub top_ecus: Vec<NamedCount>,
    pub sample_ecus: Vec<SearchHit>,
    pub sample_dtcs: Vec<SearchHit>,
    pub sample_dids: Vec<SearchHit>,
    pub sample_proxi: Vec<SearchHit>,
    pub vehicle_verified: bool,
}

impl VehicleSummary {
    fn zero(brand: String) -> Self {
        VehicleSummary {
            brand,
            ecu_count: 0,
            dtc_count: 0,
            did_count: 0,
            proxi_count: 0,
            routine_count: 0,
            top_ecus: Vec::new(),
            sample_ecus: Vec::new(),
            sample_dtcs: Vec::new(),
            sample_dids: Vec::new(),
            sample_proxi: Vec::new(),
            vehicle_verified: false,
        }
    }

    pub fn to_json(&self) -> Json {
        let hits_json = |hits: &[SearchHit]| {
            Json::Array(hits.iter().map(SearchHit::to_json).collect())
        };
        jobj(vec![
            ("brand", jstr(&self.brand)),
            ("ecu_count", jnum_u64(self.ecu_count)),
            ("dtc_count", jnum_u64(self.dtc_count)),
            ("did_count", jnum_u64(self.did_count)),
            ("proxi_count", jnum_u64(self.proxi_count)),
            ("routine_count", jnum_u64(self.routine_count)),
            (
                "top_ecus",
                Json::Array(self.top_ecus.iter().map(NamedCount::to_json).collect()),
            ),
            ("sample_ecus", hits_json(&self.sample_ecus)),
            ("sample_dtcs", hits_json(&self.sample_dtcs)),
            ("sample_dids", hits_json(&self.sample_dids)),
            ("sample_proxi", hits_json(&self.sample_proxi)),
            ("vehicle_verified", Json::Bool(self.vehicle_verified)),
        ])
    }
}


/// One ECU diagnostic address pair from the WP25 `ecu_topology` table.
///
/// All rows carry `vehicle_verified = false` (imported/unconfirmed until a
/// bench/real-vehicle check). `addressing` is one of `11bit`, `29bit` or
/// `bmw_ext` (BMW D-CAN 0x6F1 extended addressing).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EcuTopologyRow {
    pub brand: String,
    pub ecu_name: String,
    pub protocol: String,
    pub tx_id: u32,
    pub rx_id: u32,
    pub addressing: String,
    pub bus: String,
    pub scope: String,
    pub source: String,
    pub license: String,
    pub confidence: String,
    pub vehicle_verified: bool,
    pub verification: Option<VerificationEvidence>,
}

impl EcuTopologyRow {
    pub fn tx_hex(&self) -> String {
        if self.addressing == "11bit" {
            format!("0x{:03X}", self.tx_id)
        } else {
            format!("0x{:08X}", self.tx_id)
        }
    }

    pub fn rx_hex(&self) -> String {
        if self.addressing == "11bit" {
            format!("0x{:03X}", self.rx_id)
        } else {
            format!("0x{:08X}", self.rx_id)
        }
    }

    pub fn to_json(&self) -> Json {
        let mut entries = vec![
            ("brand", jstr(&self.brand)),
            ("ecu_name", jstr(&self.ecu_name)),
            ("name", jstr(&self.ecu_name)),
            ("protocol", jstr(&self.protocol)),
            ("tx_id", Json::Number(f64::from(self.tx_id))),
            ("rx_id", Json::Number(f64::from(self.rx_id))),
            ("tx_id_hex", jstr(&self.tx_hex())),
            ("rx_id_hex", jstr(&self.rx_hex())),
            ("addressing", jstr(&self.addressing)),
            ("bus", jstr(&self.bus)),
            ("scope", jstr(&self.scope)),
            ("source", jstr(&self.source)),
            ("license", jstr(&self.license)),
            ("confidence", jstr(&self.confidence)),
        ];
        push_verification_json(&mut entries, self.vehicle_verified, &self.verification);
        jobj(entries)
    }
}

/// One DID/PID definition row from the unified `dids_pids` table, used by
/// the read-only WP25 `live-db` command to build a UDS `0x22` or KWP `0x21`
/// request and decode its response. Every row is unverified
/// (`vehicle_verified = false`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LiveDidRow {
    pub kind: String,
    pub identifier: String,
    pub name: Option<String>,
    pub description: Option<String>,
    pub brand: String,
    pub header: Option<String>,
    pub ecu: Option<String>,
    pub unit: Option<String>,
    pub formula: Option<String>,
    pub min_value: Option<String>,
    pub max_value: Option<String>,
    pub extra: String,
    pub source: String,
    pub license: String,
    pub confidence: String,
    pub vehicle_verified: bool,
    pub verification: Option<VerificationEvidence>,
}

impl LiveDidRow {
    pub fn to_json(&self) -> Json {
        let mut entries = vec![
            ("kind", jstr(&self.kind)),
            ("identifier", jstr(&self.identifier)),
            ("name", jopt(&self.name)),
            ("description", jopt(&self.description)),
            ("brand", jstr(&self.brand)),
            ("header", jopt(&self.header)),
            ("ecu", jopt(&self.ecu)),
            ("unit", jopt(&self.unit)),
            ("formula", jopt(&self.formula)),
            ("min_value", jopt(&self.min_value)),
            ("max_value", jopt(&self.max_value)),
            ("extra", jstr(&self.extra)),
            ("source", jstr(&self.source)),
            ("license", jstr(&self.license)),
            ("confidence", jstr(&self.confidence)),
        ];
        push_verification_json(&mut entries, self.vehicle_verified, &self.verification);
        jobj(entries)
    }
}

/// Result of applying a dids_pids formula to raw DID record bytes.
/// `value` is `None` for text/hex/ASCII records or formula errors; `text`
/// always carries a printable representation; `unit` is the resolved unit.
#[derive(Clone, Debug, PartialEq)]
pub struct DidDecodedValue {
    pub value: Option<f64>,
    pub text: String,
    pub unit: Option<String>,
    pub formula_error: Option<String>,
}

impl LiveDidRow {
    /// Decode raw DID record bytes with this row's formula and unit.
    pub fn decode_bytes(&self, data: &[u8]) -> DidDecodedValue {
        decode_did_value(data, self.formula.as_deref(), self.unit.as_deref())
    }
}

/// Parse a 4-hex DID identifier in bare (`"18E4"`), `0x`/`0X` prefixed
/// (`"0x18e4"`) or UDS request-style (`"2218E4"`) form. Whitespace is
/// ignored; malformed input returns `None`.
pub fn parse_did_identifier(identifier: &str) -> Option<u16> {
    let compact: String = identifier
        .trim()
        .chars()
        .filter(|ch| !ch.is_whitespace())
        .collect();
    let digits = compact
        .strip_prefix("0x")
        .or_else(|| compact.strip_prefix("0X"))
        .unwrap_or(&compact);
    let upper = digits.to_ascii_uppercase();
    if upper.is_empty() || !upper.chars().all(|ch| ch.is_ascii_hexdigit()) {
        return None;
    }
    match upper.len() {
        4 => u16::from_str_radix(&upper, 16).ok(),
        6 if upper.starts_with("22") => u16::from_str_radix(&upper[2..], 16).ok(),
        _ => None,
    }
}

// ---------------------------------------------------------------------------
// UnifiedDb
// ---------------------------------------------------------------------------

/// Read-only handle to `openlaunch_unified.sqlite`.
#[derive(Debug)]
pub struct UnifiedDb {
    conn: Connection,
    bmw_attached: Cell<bool>,
    did_cache: RefCell<HashMap<(String, u16), Option<LiveDidRow>>>,
    verified_overlay_attached: Cell<bool>,
}

impl UnifiedDb {
    /// Open an existing unified SQLite database strictly read-only.
    ///
    /// When `OPENLAUNCH_BMW_DB` points to an existing file, or the sibling
    /// path `<db_parent>/bmw/bmw-unified-db/bmw.sqlite` exists, that BMW
    /// database is `ATTACH`ed read-only as schema `bmw` on a best-effort
    /// basis (the main DB still opens if the sidecar is missing or invalid).
    ///
    /// Returns [`Error::Io`] when the path is missing/unreadable and
    /// [`Error::Protocol`] when the file is not a valid SQLite database or is
    /// missing any required base/FTS5 table. Never creates a database.
    pub fn open_read_only(path: &Path) -> Result<Self> {
        let flags = OpenFlags::SQLITE_OPEN_READ_ONLY
            | OpenFlags::SQLITE_OPEN_NO_MUTEX
            | OpenFlags::SQLITE_OPEN_URI;
        let conn = Connection::open_with_flags(path, flags).map_err(|err| {
            Error::Io(format!(
                "cannot open unified SQLite DB {}: {err}",
                path.display()
            ))
        })?;
        conn.set_prepared_statement_cache_capacity(64);

        let existing = (|| -> std::result::Result<HashSet<String>, rusqlite::Error> {
            let mut stmt =
                conn.prepare("SELECT name FROM sqlite_master WHERE type = 'table'")?;
            let names = stmt.query_map([], |row| row.get::<_, String>(0))?;
            let mut set = HashSet::new();
            for name in names {
                set.insert(name?);
            }
            Ok(set)
        })()
        .map_err(|err| {
            Error::Protocol(format!(
                "invalid unified SQLite DB {}: {err}",
                path.display()
            ))
        })?;

        let missing: Vec<&str> = REQUIRED_TABLES
            .iter()
            .copied()
            .filter(|table| !existing.contains(*table))
            .collect();
        if !missing.is_empty() {
            return Err(Error::Protocol(format!(
                "unified SQLite DB {} is missing required tables: {}",
                path.display(),
                missing.join(", ")
            )));
        }

        let db = UnifiedDb {
            conn,
            bmw_attached: Cell::new(false),
            did_cache: RefCell::new(HashMap::new()),
            verified_overlay_attached: Cell::new(false),
        };
        if let Some(bmw_path) = default_bmw_sqlite_path(path) {
            let _ = db.attach_bmw_sqlite(&bmw_path);
        }
        if let Some(overlay_path) = default_verified_overlay_path(path) {
            let _ = db.attach_verified_overlay(&overlay_path);
        }
        Ok(db)
    }

    /// Whether an optional column exists (schema evolution tolerance; e.g.
    /// `tier` is absent in older fixtures). Table/column names are internal
    /// constants, never user input.
    fn table_has_column(&self, table: &str, column: &str) -> Result<bool> {
        let mut stmt = self
            .conn
            .prepare_cached("SELECT COUNT(*) FROM pragma_table_info(?1) WHERE name = ?2")?;
        let count: i64 = stmt.query_row(rusqlite::params![table, column], |row| row.get(0))?;
        Ok(count > 0)
    }

    /// SQL predicate excluding `tier = 'synthetic_placeholder'` rows when the
    /// table has a `tier` column; `None` when the column is absent so older
    /// fixtures keep working.
    fn synthetic_filter_sql(&self, table: &str, alias: &str) -> Result<Option<String>> {
        if !self.table_has_column(table, "tier")? {
            return Ok(None);
        }
        let mut clause = format!(
            "LOWER(TRIM(COALESCE({alias}.tier, ''))) <> '{SYNTHETIC_PLACEHOLDER_TIER}'"
        );
        if table == "routines" {
            // Defensive legacy quarantine before/without the tier mark: the
            // erdesigns-delphi-obd 0x0301..0x0305 actuator placeholders are
            // never real OEM routine ids.
            clause.push_str(
                " AND NOT (LOWER(COALESCE(source, '')) LIKE '%erdesigns-delphi-obd%' \
                  AND LOWER(COALESCE(kind, '')) = 'actuator_test' \
                  AND UPPER(COALESCE(identifier, '')) IN ('0301','0302','0303','0304','0305'))",
            );
        }
        Ok(Some(clause))
    }

    /// Row counts per base table, total rows, confidence distribution and a
    /// proof that every row has `vehicle_verified = 0` (all tables).
    pub fn stats(&self) -> Result<DbStats> {
        let mut tables = Vec::with_capacity(BASE_TABLES.len());
        let mut confidence_counts = [0u64; CONFIDENCE_TIERS.len()];
        let mut total_rows: u64 = 0;
        let mut vehicle_verified_nonzero: u64 = 0;

        for table in BASE_TABLES {
            let sql = STATS_SQL.replace("{table}", table);
            let mut stmt = self.conn.prepare_cached(&sql)?;
            let (
                rows,
                verified_nonzero,
                oem_manual,
                multi_source_confirmed,
                forum_reported,
                imported_unverified,
                auto_glossary_tr,
                generic_sae_tr_backfill,
            ) = stmt.query_row([], |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, i64>(1)?,
                    row.get::<_, i64>(2)?,
                    row.get::<_, i64>(3)?,
                    row.get::<_, i64>(4)?,
                    row.get::<_, i64>(5)?,
                    row.get::<_, i64>(6)?,
                    row.get::<_, i64>(7)?,
                ))
            })?;
            let rows = to_u64(rows, table)?;
            let verified_nonzero = to_u64(verified_nonzero, table)?;
            let per_confidence = [
                to_u64(oem_manual, table)?,
                to_u64(multi_source_confirmed, table)?,
                to_u64(forum_reported, table)?,
                to_u64(imported_unverified, table)?,
                to_u64(auto_glossary_tr, table)?,
                to_u64(generic_sae_tr_backfill, table)?,
            ];
            for (slot, count) in confidence_counts.iter_mut().zip(per_confidence) {
                *slot += count;
            }
            total_rows += rows;
            vehicle_verified_nonzero += verified_nonzero;
            tables.push(TableStat {
                table: table.to_string(),
                rows,
                vehicle_verified_nonzero: verified_nonzero,
            });
        }

        let mut confidence: Vec<ConfidenceStat> = CONFIDENCE_TIERS
            .iter()
            .zip(confidence_counts)
            .map(|(tier, rows)| ConfidenceStat {
                confidence: (*tier).to_string(),
                rows,
            })
            .collect();
        let classified: u64 = confidence.iter().map(|c| c.rows).sum();
        if classified < total_rows {
            confidence.push(ConfidenceStat {
                confidence: "unknown".to_string(),
                rows: total_rows - classified,
            });
        }

        Ok(DbStats {
            tables,
            total_rows,
            confidence,
            vehicle_verified_nonzero,
            all_vehicle_verified_false: vehicle_verified_nonzero == 0,
        })
    }

    /// JSON string form of [`UnifiedDb::stats`]. On error returns
    /// `{"error":"..."}` instead of panicking.
    pub fn stats_json(&self) -> String {
        match self.stats() {
            Ok(stats) => json::stringify(&stats.to_json()),
            Err(err) => json::stringify(&jobj(vec![("error", jstr(&err.to_string()))])),
        }
    }

    /// Read all rows from the WP18-B `dataset_ledger` reconciliation table,
    /// ordered by `dataset`.
    ///
    /// Columns are resolved by name (missing columns fall back to their schema
    /// defaults), and databases built before WP18-B that do not have the
    /// table return an empty vector instead of an error.
    pub fn dataset_ledger(&self) -> Result<Vec<DatasetLedgerRow>> {
        let exists: bool = self.conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM sqlite_master \
             WHERE type = 'table' AND name = 'dataset_ledger')",
            [],
            |row| row.get(0),
        )?;
        if !exists {
            return Ok(Vec::new());
        }

        let mut columns: HashSet<String> = HashSet::new();
        {
            let mut stmt = self
                .conn
                .prepare("SELECT name FROM pragma_table_info('dataset_ledger')")?;
            let names = stmt.query_map([], |row| row.get::<_, String>(0))?;
            for name in names {
                columns.insert(name?.to_ascii_lowercase());
            }
        }
        let text_or_empty = |name: &str| -> String {
            if columns.contains(name) {
                format!("COALESCE(CAST({name} AS TEXT), '')")
            } else {
                "''".to_string()
            }
        };
        let text_or_null = |name: &str| -> String {
            if columns.contains(name) {
                format!("CAST({name} AS TEXT)")
            } else {
                "NULL".to_string()
            }
        };
        let int_or_zero = |name: &str| -> String {
            if columns.contains(name) {
                format!("COALESCE(CAST({name} AS INTEGER), 0)")
            } else {
                "0".to_string()
            }
        };
        let int_or_null = |name: &str| -> String {
            if columns.contains(name) {
                format!("CAST({name} AS INTEGER)")
            } else {
                "NULL".to_string()
            }
        };
        let sql = format!(
            "SELECT {}, {}, {}, {}, {}, {}, {}, {}, {}, {} \
             FROM dataset_ledger ORDER BY 1 ASC",
            text_or_empty("dataset"),
            text_or_empty("status"),
            text_or_null("ingestor"),
            int_or_zero("file_count"),
            int_or_zero("total_bytes"),
            int_or_null("latest_mtime_ns"),
            int_or_zero("sqlite_rows"),
            text_or_null("license"),
            text_or_null("reason"),
            text_or_null("synced_at"),
        );
        let mut stmt = self.conn.prepare(&sql)?;
        let mut rows = stmt.query([])?;
        let mut out = Vec::new();
        while let Some(row) = rows.next()? {
            out.push(DatasetLedgerRow {
                dataset: row.get::<_, Option<String>>(0)?.unwrap_or_default(),
                status: row.get::<_, Option<String>>(1)?.unwrap_or_default(),
                ingestor: row.get::<_, Option<String>>(2)?,
                file_count: row.get::<_, Option<i64>>(3)?.unwrap_or(0),
                total_bytes: row.get::<_, Option<i64>>(4)?.unwrap_or(0),
                latest_mtime_ns: row.get::<_, Option<i64>>(5)?,
                sqlite_rows: row.get::<_, Option<i64>>(6)?.unwrap_or(0),
                license: row.get::<_, Option<String>>(7)?,
                reason: row.get::<_, Option<String>>(8)?,
                synced_at: row.get::<_, Option<String>>(9)?,
            });
        }
        Ok(out)
    }

    /// Aggregate status counts plus all rows from `dataset_ledger`.
    ///
    /// When the table is absent the returned summary has zero counts and an
    /// empty `rows` list; JSON `all_reconciled` is true only when there is at
    /// least one row and `unlinked_data == 0`.
    pub fn ledger_summary(&self) -> Result<LedgerSummary> {
        let rows = self.dataset_ledger()?;
        let mut in_sqlite = 0u64;
        let mut attached_sqlite = 0u64;
        let mut external_tool = 0u64;
        let mut no_usable_data = 0u64;
        let mut unlinked_data = 0u64;
        for row in &rows {
            match row.status.trim().to_ascii_uppercase().as_str() {
                "IN_SQLITE" => in_sqlite += 1,
                "ATTACHED_SQLITE" => attached_sqlite += 1,
                "EXTERNAL_TOOL" => external_tool += 1,
                "NO_USABLE_DATA" => no_usable_data += 1,
                "UNLINKED_DATA" => unlinked_data += 1,
                _ => {}
            }
        }
        Ok(LedgerSummary {
            total: u64::try_from(rows.len()).unwrap_or(u64::MAX),
            in_sqlite,
            attached_sqlite,
            external_tool,
            no_usable_data,
            unlinked_data,
            rows,
        })
    }

    /// Aggregate counts from the WP29 `web_url_ledger` table.
    ///
    /// Missing table / pre-WP29 databases return a zero summary
    /// (`synced = false`) instead of an error.
    pub fn web_url_ledger_summary(&self) -> Result<WebUrlLedgerSummary> {
        let exists: bool = self.conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM sqlite_master \
             WHERE type = 'table' AND name = 'web_url_ledger')",
            [],
            |row| row.get(0),
        )?;
        if !exists {
            return Ok(WebUrlLedgerSummary::default());
        }
        let mut stmt = self.conn.prepare(
            "SELECT COALESCE(CAST(status AS TEXT), ''), COALESCE(CAST(repo_slug AS TEXT), ''), \
                    COALESCE(CAST(source_type AS TEXT), ''), COALESCE(CAST(updated_at AS TEXT), '') \
             FROM web_url_ledger",
        )?;
        let mut rows = stmt.query([])?;
        let mut summary = WebUrlLedgerSummary::default();
        let mut slugs: HashSet<String> = HashSet::new();
        while let Some(row) = rows.next()? {
            let status: String = row.get(0)?;
            let slug: String = row.get(1)?;
            let source_type: String = row.get(2)?;
            let updated_at: String = row.get(3)?;
            summary.total_urls += 1;
            if !slug.trim().is_empty() {
                slugs.insert(slug.trim().to_ascii_lowercase());
            }
            if source_type.eq_ignore_ascii_case("git_clone") {
                summary.git_clones += 1;
            }
            match status.trim() {
                "DOWNLOADED_INGESTED" => summary.downloaded_ingested += 1,
                "DOWNLOADED_TOOL_OR_REF" => summary.downloaded_tool_or_ref += 1,
                "CHECKED_NO_DATA" => summary.checked_no_data += 1,
                "REJECTED_POLICY" => summary.rejected_policy += 1,
                "DEAD_END_HTTP_OR_PAYWALL" => summary.dead_end += 1,
                _ => {}
            }
            if !updated_at.is_empty() {
                summary.synced_at = Some(
                    summary
                        .synced_at
                        .take()
                        .map_or(updated_at.clone(), |cur| cur.max(updated_at)),
                );
            }
        }
        summary.repo_slugs = u64::try_from(slugs.len()).unwrap_or(u64::MAX);
        summary.synced = summary.total_urls > 0;
        Ok(summary)
    }

    fn file_ledger_columns(&self) -> Result<Option<HashSet<String>>> {
        let exists: bool = self.conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM sqlite_master \
             WHERE type = 'table' AND name = 'file_ledger')",
            [],
            |row| row.get(0),
        )?;
        if !exists {
            return Ok(None);
        }
        let mut columns: HashSet<String> = HashSet::new();
        let mut stmt = self
            .conn
            .prepare("SELECT name FROM pragma_table_info('file_ledger')")?;
        let names = stmt.query_map([], |row| row.get::<_, String>(0))?;
        for name in names {
            columns.insert(name?.to_ascii_lowercase());
        }
        Ok(Some(columns))
    }

    /// Aggregate status counts from the WP22-B `file_ledger` table (DB only).
    ///
    /// Status `DUPLICATE_OF:<target>` counts as `duplicate`; unknown statuses
    /// count as `unaccounted`. Databases predating WP22-B that lack the table
    /// return a zero summary instead of an error.
    pub fn file_ledger_summary(&self) -> Result<FileLedgerSummary> {
        let Some(columns) = self.file_ledger_columns()? else {
            return Ok(FileLedgerSummary::default());
        };
        if !columns.contains("status") {
            return Ok(FileLedgerSummary::default());
        }
        let mut stmt = self
            .conn
            .prepare("SELECT COALESCE(CAST(status AS TEXT), '') FROM file_ledger")?;
        let mut rows = stmt.query([])?;
        let mut summary = FileLedgerSummary::default();
        while let Some(row) = rows.next()? {
            let status: String = row.get(0)?;
            summary.total_files += 1;
            let trimmed = status.trim();
            match trimmed {
                "INGESTED" => summary.ingested += 1,
                "NON_DATA_CODE" => summary.non_data_code += 1,
                "RAW_TRACE" => summary.raw_trace += 1,
                "QUARANTINED" => summary.quarantined += 1,
                _ if trimmed
                    .strip_prefix("DUPLICATE_OF:")
                    .is_some_and(|target| !target.is_empty()) =>
                {
                    summary.duplicate += 1;
                }
                _ => summary.unaccounted += 1,
            }
        }
        Ok(summary)
    }

    /// Sorted repo-relative structured paths present in `file_ledger`.
    /// Returns `Ok(None)` when the table is missing.
    fn file_ledger_rel_paths(&self) -> Result<Option<HashSet<String>>> {
        let Some(columns) = self.file_ledger_columns()? else {
            return Ok(None);
        };
        if !columns.contains("rel_path") {
            return Ok(Some(HashSet::new()));
        }
        let mut stmt = self
            .conn
            .prepare("SELECT COALESCE(CAST(rel_path AS TEXT), '') FROM file_ledger")?;
        let mut rows = stmt.query([])?;
        let mut paths = HashSet::new();
        while let Some(row) = rows.next()? {
            paths.insert(row.get::<_, String>(0)?);
        }
        Ok(Some(paths))
    }

    /// Disk-aware WP22-B file-ledger summary: adds disk structured files that
    /// are missing from `file_ledger` to `unaccounted` / `unaccounted_data_files`.
    /// Missing `file_ledger` table returns the zero summary gracefully.
    pub fn file_ledger_summary_with_data_dir(
        &self,
        data_dir: &Path,
    ) -> Result<FileLedgerSummary> {
        let Some(columns) = self.file_ledger_columns()? else {
            return Ok(FileLedgerSummary::default());
        };
        if !columns.contains("status") {
            return Ok(FileLedgerSummary::default());
        }
        let mut summary = self.file_ledger_summary()?;
        let ledger_paths = self.file_ledger_rel_paths()?.unwrap_or_default();
        let disk_paths = scan_structured_rel_paths(data_dir);
        let missing = disk_paths
            .iter()
            .filter(|path| !ledger_paths.contains(*path))
            .count();
        let missing_u64 = u64::try_from(missing).unwrap_or(u64::MAX);
        summary.unaccounted_data_files = missing_u64;
        summary.unaccounted = summary.unaccounted.saturating_add(missing_u64);
        let disk_count = u64::try_from(disk_paths.len()).unwrap_or(u64::MAX);
        summary.total_files = summary.total_files.max(disk_count);
        Ok(summary)
    }

    /// Structured disk paths under `data_dir` absent from `file_ledger`.
    /// Missing `file_ledger` table returns an empty vector (graceful).
    pub fn unaccounted_file_ledger_paths(&self, data_dir: &Path) -> Result<Vec<String>> {
        let Some(ledger_paths) = self.file_ledger_rel_paths()? else {
            return Ok(Vec::new());
        };
        let disk_paths = scan_structured_rel_paths(data_dir);
        Ok(disk_paths
            .into_iter()
            .filter(|path| !ledger_paths.contains(path))
            .collect())
    }

    /// Compare the dataset folders present under `data_dir` with the
    /// `dataset_ledger` rows using only directory/file metadata (no file
    /// contents), mirroring `tools/data_inventory.py::discover_dataset_dirs`.
    ///
    /// A dataset is reported as `modified` when the ledger recorded a positive
    /// `latest_mtime_ns` and the current folder (or direct top-level file)
    /// mtime is newer. Missing ledger table/rows, unreadable directories and
    /// empty directories never panic; they surface as a stale warning.
    pub fn check_data_freshness(&self, data_dir: &Path) -> Result<DataFreshness> {
        let started = Instant::now();
        let ledger_rows = self.dataset_ledger()?;
        let ledger_dataset_count = ledger_rows.len();
        let mut ledger_mtimes: HashMap<String, Option<i64>> =
            HashMap::with_capacity(ledger_rows.len());
        for row in &ledger_rows {
            ledger_mtimes.insert(row.dataset.clone(), row.latest_mtime_ns);
        }
        let disk = discover_disk_datasets(data_dir);
        let disk_dataset_count = disk.len();

        let mut new_datasets = Vec::new();
        let mut modified_datasets = Vec::new();
        for (dataset, disk_mtime) in &disk {
            match ledger_mtimes.get(dataset) {
                None => new_datasets.push(dataset.clone()),
                Some(Some(ledger_mtime))
                    if *ledger_mtime > 0 && *disk_mtime > *ledger_mtime =>
                {
                    modified_datasets.push(dataset.clone());
                }
                _ => {}
            }
        }
        let mut missing_datasets: Vec<String> = ledger_mtimes
            .keys()
            .filter(|dataset| !disk.contains_key(*dataset))
            .cloned()
            .collect();
        new_datasets.sort();
        modified_datasets.sort();
        missing_datasets.sort();

        let stale = !new_datasets.is_empty()
            || !modified_datasets.is_empty()
            || !missing_datasets.is_empty()
            || ledger_rows.is_empty();
        let warning = if !stale {
            None
        } else if new_datasets.is_empty()
            && modified_datasets.is_empty()
            && missing_datasets.is_empty()
        {
            Some("stale data: dataset_ledger missing or empty; run data-sync".to_string())
        } else {
            Some(format!(
                "stale data: {} new, {} modified, {} missing dataset folder(s); run data-sync",
                new_datasets.len(),
                modified_datasets.len(),
                missing_datasets.len()
            ))
        };
        let checked_in_us = u64::try_from(started.elapsed().as_micros()).unwrap_or(u64::MAX);
        Ok(DataFreshness {
            stale,
            disk_dataset_count,
            ledger_dataset_count,
            new_datasets,
            modified_datasets,
            missing_datasets,
            checked_in_us,
            warning,
        })
    }

    /// Whether the optional read-only BMW SQLite sidecar is attached as
    /// schema `bmw`.
    pub fn bmw_sqlite_attached(&self) -> bool {
        self.bmw_attached.get()
    }

    /// Whether the runtime `verified_overlay.sqlite` proof layer is attached
    /// read-only as schema `verified`.
    pub fn verified_overlay_attached(&self) -> bool {
        self.verified_overlay_attached.get()
    }

    /// Number of rows in the attached `verified.verified_records` table
    /// (`0` when no overlay is attached).
    pub fn verified_records_count(&self) -> Result<u64> {
        if !self.verified_overlay_attached.get() {
            return Ok(0);
        }
        let count: i64 = self.conn.query_row(
            "SELECT COUNT(*) FROM verified.verified_records",
            [],
            |row| row.get(0),
        )?;
        to_u64(count, "verified_records")
    }

    /// Explicitly attach a runtime `verified_overlay.sqlite` read-only as
    /// schema `verified`. Returns `Ok(true)` when attached/usable (including
    /// when already attached), `Ok(false)` when the path is missing,
    /// unreadable, not a valid SQLite DB or missing the expected overlay
    /// schema. Never creates or mutates any file.
    pub fn attach_verified_overlay(&self, path: &Path) -> Result<bool> {
        if self.verified_overlay_attached.get() {
            return Ok(true);
        }
        if !path.is_file() {
            return Ok(false);
        }
        let uri = sqlite_read_only_uri(path);
        if self
            .conn
            .execute("ATTACH DATABASE ?1 AS verified", rusqlite::params![uri])
            .is_err()
        {
            return Ok(false);
        }
        let schema_ok = (|| -> std::result::Result<bool, rusqlite::Error> {
            let table_count: i64 = self.conn.query_row(
                "SELECT COUNT(*) FROM verified.sqlite_master \
                 WHERE type = 'table' AND name = 'verified_records'",
                [],
                |row| row.get(0),
            )?;
            if table_count == 0 {
                return Ok(false);
            }
            let mut columns = HashSet::new();
            {
                let mut stmt = self.conn.prepare(
                    "SELECT name FROM pragma_table_info('verified_records', 'verified')",
                )?;
                let names = stmt.query_map([], |row| row.get::<_, String>(0))?;
                for name in names {
                    columns.insert(name?.to_ascii_lowercase());
                }
            }
            Ok([
                "kind",
                "identifier",
                "brand",
                "vin",
                "verified_at",
                "session_sha256",
                "evidence_json",
                "data_hex",
            ]
            .iter()
            .all(|column| columns.contains(*column)))
        })();
        match schema_ok {
            Ok(true) => {
                self.verified_overlay_attached.set(true);
                Ok(true)
            }
            _ => {
                let _ = self.conn.execute("DETACH DATABASE verified", []);
                Ok(false)
            }
        }
    }

    fn load_overlay_proofs(&self) -> Result<Vec<OverlayProof>> {
        if !self.verified_overlay_attached.get() {
            return Ok(Vec::new());
        }
        let mut stmt = self.conn.prepare(
            "SELECT COALESCE(CAST(kind AS TEXT), ''), \
                    COALESCE(CAST(identifier AS TEXT), ''), \
                    COALESCE(CAST(brand AS TEXT), ''), \
                    COALESCE(CAST(vin AS TEXT), ''), \
                    COALESCE(CAST(verified_at AS TEXT), ''), \
                    COALESCE(CAST(session_sha256 AS TEXT), '') \
             FROM verified.verified_records \
             ORDER BY verified_at DESC, session_sha256 ASC, kind ASC, identifier ASC",
        )?;
        let mut rows = stmt.query([])?;
        let mut proofs = Vec::new();
        while let Some(row) = rows.next()? {
            let kind: String = row.get(0)?;
            let identifier: String = row.get(1)?;
            let brand: String = row.get(2)?;
            let vin: String = row.get(3)?;
            let verified_at: String = row.get(4)?;
            let session_sha256: String = row.get(5)?;
            if vin.trim().is_empty()
                || verified_at.trim().is_empty()
                || session_sha256.trim().is_empty()
            {
                continue;
            }
            proofs.push(OverlayProof {
                kind: normalize_overlay_kind(&kind),
                identifier_norm: normalize_overlay_identifier(&identifier),
                brand,
                evidence: VerificationEvidence {
                    vin,
                    verified_at,
                    session_sha256,
                },
            });
        }
        Ok(proofs)
    }

    fn apply_search_verification(&self, hits: &mut [SearchHit]) -> Result<()> {
        if hits.is_empty() || !self.verified_overlay_attached.get() {
            return Ok(());
        }
        let proofs = self.load_overlay_proofs()?;
        for hit in hits.iter_mut() {
            let kinds: &[&str] = match hit.kind.as_str() {
                "dtcs" => &["dtc"],
                "dids_pids" => &["did"],
                "ecus" => &["ecu", "topology"],
                _ => continue,
            };
            if let Some(evidence) =
                find_overlay_proof(&proofs, kinds, &hit.identifier, &hit.brand)
            {
                hit.vehicle_verified = true;
                hit.verification = Some(evidence.clone());
            }
        }
        Ok(())
    }

    fn apply_dtc_verification(&self, rows: &mut [DtcRow]) -> Result<()> {
        if rows.is_empty() || !self.verified_overlay_attached.get() {
            return Ok(());
        }
        let proofs = self.load_overlay_proofs()?;
        for row in rows.iter_mut() {
            if let Some(evidence) = find_overlay_proof(&proofs, &["dtc"], &row.code, &row.brand)
            {
                row.vehicle_verified = true;
                row.verification = Some(evidence.clone());
            }
        }
        Ok(())
    }

    fn apply_live_did_verification(&self, rows: &mut [LiveDidRow]) -> Result<()> {
        if rows.is_empty() || !self.verified_overlay_attached.get() {
            return Ok(());
        }
        let proofs = self.load_overlay_proofs()?;
        for row in rows.iter_mut() {
            if let Some(evidence) =
                find_overlay_proof(&proofs, &["did"], &row.identifier, &row.brand)
            {
                row.vehicle_verified = true;
                row.verification = Some(evidence.clone());
            }
        }
        Ok(())
    }

    fn apply_topology_verification(&self, rows: &mut [EcuTopologyRow]) -> Result<()> {
        if rows.is_empty() || !self.verified_overlay_attached.get() {
            return Ok(());
        }
        let proofs = self.load_overlay_proofs()?;
        for row in rows.iter_mut() {
            if let Some(evidence) = find_topology_proof(&proofs, row) {
                row.vehicle_verified = true;
                row.verification = Some(evidence.clone());
            }
        }
        Ok(())
    }

    /// Explicitly attach a BMW unified SQLite database read-only as schema
    /// `bmw`. Returns `Ok(true)` when attached/usable (including when already
    /// attached), `Ok(false)` when the path is missing, unreadable, not a
    /// valid SQLite DB or missing the expected BMW schema. Never creates or
    /// mutates any file.
    pub fn attach_bmw_sqlite(&self, path: &Path) -> Result<bool> {
        if self.bmw_attached.get() {
            return Ok(true);
        }
        if !path.is_file() {
            return Ok(false);
        }
        let uri = sqlite_read_only_uri(path);
        if self
            .conn
            .execute("ATTACH DATABASE ?1 AS bmw", rusqlite::params![uri])
            .is_err()
        {
            return Ok(false);
        }
        let schema_ok = (|| -> std::result::Result<bool, rusqlite::Error> {
            let relation_count: i64 = self.conn.query_row(
                "SELECT COUNT(DISTINCT name) FROM bmw.sqlite_master \
                 WHERE type IN ('table', 'view') \
                   AND name IN ('search', 'v_did', 'fdl_code', 'job')",
                [],
                |row| row.get(0),
            )?;
            if relation_count < REQUIRED_BMW_RELATIONS.len() as i64 {
                return Ok(false);
            }
            let mut columns = HashSet::new();
            {
                let mut stmt = self
                    .conn
                    .prepare("SELECT name FROM pragma_table_info('search', 'bmw')")?;
                let names = stmt.query_map([], |row| row.get::<_, String>(0))?;
                for name in names {
                    columns.insert(name?.to_ascii_lowercase());
                }
            }
            Ok(columns.contains("kind") && columns.contains("key") && columns.contains("text"))
        })();
        match schema_ok {
            Ok(true) => {
                self.bmw_attached.set(true);
                Ok(true)
            }
            _ => {
                let _ = self.conn.execute("DETACH DATABASE bmw", []);
                Ok(false)
            }
        }
    }

    /// Filtered full-text search across the unified DB and, when attached and
    /// compatible, the read-only `bmw` sidecar.
    ///
    /// * `brand_filter`: trimmed/lowercased with brand aliases and groups
    ///   (spaces/hyphens/underscores ignored for matching):
    ///   - existing single-brand aliases: `vw` -> `volkswagen`,
    ///     `mercedes-benz`/`merc`/`mb` -> `mercedes`,
    ///     `alfa romeo`/`alfa` -> `alfaromeo`, `bimmer` -> `bmw`,
    ///     `chevy` -> `chevrolet`, `land rover` -> `landrover`;
    ///   - `vag` expands to `volkswagen`, `audi`, `skoda`, `seat`, `cupra`,
    ///     `porsche` (plus stored `vag` rows normalized to `volkswagen`);
    ///   - `opel`/`gm`/`vauxhall` are bidirectional and each expands to
    ///     `opel`, `gm`, `vauxhall`;
    ///   - `fiat` expands to `fiat`, `alfaromeo`, `alfa`, `lancia`,
    ///     `stellantis`;
    ///   - `psa` expands to `peugeot`, `citroen`, `ds`, `psa`;
    ///   - `mb`/`mercedes`/`mercedes-benz`/`merc` are bidirectional and each
    ///     expands to `mercedes` + stored `mb` rows;
    ///   - `renault` expands to `renault`, `dacia`.
    ///
    /// Listed non-trigger brands (`audi`, `dacia`, `peugeot`, `alfa`,
    /// `lancia`, `stellantis`, ...) keep exact single-brand semantics
    /// (aliases still normalize, e.g. `alfa`/`alfa romeo` -> `alfaromeo`).
    /// Empty means no brand filter; hit brands are normalized through the
    /// same alias table before set membership, so stored alias-brand rows
    /// (`vag`, `mb`, `alfa`, `vauxhall`, ...) match their group too.
    /// * `kind_filter`: `dtc`/`dtcs` -> `dtcs`; `did`/`pid`/`dids_pids` ->
    ///   `dids_pids`; `ecu`/`ecus` -> `ecus`; `coding`/`proxi`/
    ///   `proxi_coding` -> `proxi_coding` (plus attached `bmw_coding`);
    ///   `can`/`can_messages` -> `can_messages`; `manual`/`manuals` ->
    ///   `manuals`; `routine`/`routines` -> `routines`; `seedkey`/
    ///   `seedkey_refs` -> `seedkey_refs`; `job`/`bmw_job` -> attached
    ///   `bmw_job`; `bmw` -> all attached BMW kinds; empty/`all` -> no kind
    ///   filter; unknown kinds return an empty result.
    /// * Attached BMW rows are queried only when `brand_filter` is absent or
    ///   `bmw` and the kind filter is compatible, and are mapped to
    ///   `bmw_job`, `bmw_coding`, `bmw_ecu`, `bmw_dtc`, `bmw_did`,
    ///   `bmw_measurement`, `bmw_option`, `bmw_translation` (or
    ///   `bmw_<raw_kind>`), branded `bmw` with source
    ///   `data/bmw/bmw-unified-db/bmw.sqlite`, confidence
    ///   `imported_unverified` and `vehicle_verified = false`.
    ///
    /// Results are deterministic: ranked main hits first, then attached hits,
    /// deduplicated by `(kind, identifier, brand, source)` (so one source file
    /// can expose the same code under multiple brands) and truncated to `limit`.
    pub fn search_unified(
        &self,
        query: &str,
        brand_filter: Option<&str>,
        kind_filter: Option<&str>,
        limit: usize,
    ) -> Result<Vec<SearchHit>> {
        if limit == 0 {
            return Ok(Vec::new());
        }
        let Some(parsed) = parse_fts_query(query) else {
            return Ok(Vec::new());
        };
        let Some(spec) = parse_unified_kind_filter(kind_filter) else {
            return Ok(Vec::new());
        };
        let brand = brand_filter.and_then(brand_filter_from);

        let mut main_hits: Vec<SearchHit> = Vec::new();
        if spec.include_main {
            let mut pool = limit
                .saturating_mul(4)
                .max(32)
                .min(200usize.max(limit));
            let mut attempts = 0u8;
            loop {
                attempts = attempts.saturating_add(1);
                let hits = self.search_fts(query, pool)?;
                let exhausted = hits.len() < pool;
                main_hits.clear();
                for hit in hits {
                    if let Some(main_kind) = spec.main_kind {
                        if hit.kind != main_kind {
                            continue;
                        }
                    }
                    if let Some(filter) = &brand {
                        if !filter.matches(&hit.brand) {
                            continue;
                        }
                    }
                    main_hits.push(hit);
                    if main_hits.len() >= limit {
                        break;
                    }
                }
                if main_hits.len() >= limit || exhausted || attempts >= 2 {
                    break;
                }
                let bigger = limit
                    .saturating_mul(32)
                    .max(400)
                    .min(500usize.max(limit));
                if bigger <= pool {
                    break;
                }
                pool = bigger;
            }
        }

        let mut bmw_hits: Vec<SearchHit> = Vec::new();
        let include_bmw = self.bmw_attached.get()
            && brand.as_ref().is_none_or(|filter| filter.includes_bmw())
            && !spec.bmw_groups.is_empty();
        if include_bmw {
            let bmw_expr = if spec.bmw_groups.as_slice() == BMW_GROUPS.as_slice() {
                parsed.match_expr.clone()
            } else {
                let mut allowed_raw: Vec<&'static str> = Vec::new();
                for group in &spec.bmw_groups {
                    for raw in bmw_raw_kinds(group) {
                        if !allowed_raw.contains(raw) {
                            allowed_raw.push(raw);
                        }
                    }
                }
                if allowed_raw.is_empty() {
                    String::new()
                } else {
                    let clauses: Vec<String> = allowed_raw
                        .iter()
                        .map(|raw| format!("kind : \"{raw}\""))
                        .collect();
                    format!("({}) AND ({})", parsed.match_expr, clauses.join(" OR "))
                }
            };
            if !bmw_expr.is_empty() {
                let lim = i64::try_from(limit).unwrap_or(i64::MAX);
                let mut stmt = self.conn.prepare(
                    "SELECT COALESCE(CAST(kind AS TEXT), ''), \
                            COALESCE(CAST(key AS TEXT), ''), \
                            COALESCE(CAST(text AS TEXT), '') \
                     FROM bmw.search WHERE search MATCH ?1 \
                     ORDER BY rowid LIMIT ?2",
                )?;
                let mut rows = stmt.query(rusqlite::params![bmw_expr, lim])?;
                while let Some(row) = rows.next()? {
                    let raw_kind: String = row.get(0)?;
                    let key: String = row.get(1)?;
                    let text: String = row.get(2)?;
                    bmw_hits.push(map_bmw_hit(&raw_kind, &key, &text));
                }
            }
        }

        let mut out = Vec::with_capacity(limit.min(main_hits.len() + bmw_hits.len()));
        let mut seen: HashSet<(String, String, String, String)> = HashSet::new();
        for hit in main_hits.into_iter().chain(bmw_hits) {
            let key = (
                hit.kind.clone(),
                hit.identifier.clone(),
                hit.brand.clone(),
                hit.source.clone(),
            );
            if seen.insert(key) {
                out.push(hit);
                if out.len() >= limit {
                    break;
                }
            }
        }
        self.apply_search_verification(&mut out)?;
        Ok(out)
    }

    /// Full-text search across all seven FTS5 tables.
    ///
    /// User input is split into alphanumeric tokens (at most 16 tokens of at
    /// most 64 characters each), each quoted as an FTS5 term; punctuation and
    /// FTS operators are treated as separators and can never alter the query.
    /// Each FTS5 table returns a bounded rowid-ordered candidate set (fast
    /// even for very common terms), which is then ranked with a lightweight
    /// deterministic relevance heuristic (exact/prefix identifier, token hits
    /// in title/description/brand) and truncated to `limit`.
    pub fn search_fts(&self, query: &str, limit: usize) -> Result<Vec<SearchHit>> {
        if limit == 0 {
            return Ok(Vec::new());
        }
        let Some(parsed) = parse_fts_query(query) else {
            return Ok(Vec::new());
        };
        // Fetch a few candidates beyond `limit` per table so the local
        // relevance sort can promote better matches without ever scoring the
        // entire FTS match set (which is what makes common terms slow).
        let candidates_per_table = if limit <= 64 {
            i64::try_from(limit.saturating_mul(4).max(32)).unwrap_or(i64::MAX)
        } else {
            i64::try_from(limit).unwrap_or(i64::MAX)
        };
        let mut sql = SEARCH_FTS_SQL.to_string();
        if self.table_has_column("dids_pids", "tier")? {
            sql = sql.replace(
                "JOIN dids_pids d ON d.id = r.rid",
                "JOIN dids_pids d ON d.id = r.rid AND \
                 LOWER(TRIM(COALESCE(d.tier, ''))) <> 'synthetic_placeholder'",
            );
        }
        if self.table_has_column("proxi_coding", "tier")? {
            sql = sql.replace(
                "JOIN proxi_coding d ON d.id = r.rid",
                "JOIN proxi_coding d ON d.id = r.rid AND \
                 LOWER(TRIM(COALESCE(d.tier, ''))) <> 'synthetic_placeholder'",
            );
        }
        let mut stmt = self.conn.prepare_cached(&sql)?;
        let mut rows = stmt.query(rusqlite::params![parsed.match_expr, candidates_per_table])?;
        let mut scored: Vec<(i64, SearchHit)> = Vec::new();
        while let Some(row) = rows.next()? {
            let hit = map_union_hit(row)?;
            let score = relevance_score(&hit, &parsed);
            scored.push((score, hit));
        }
        scored.sort_by(|(score_a, hit_a), (score_b, hit_b)| {
            score_b
                .cmp(score_a)
                .then_with(|| kind_priority(&hit_a.kind).cmp(&kind_priority(&hit_b.kind)))
                .then_with(|| hit_a.identifier.cmp(&hit_b.identifier))
                .then_with(|| hit_a.brand.cmp(&hit_b.brand))
                .then_with(|| hit_a.source.cmp(&hit_b.source))
                .then_with(|| hit_a.title.cmp(&hit_b.title))
        });
        scored.truncate(limit);
        let mut out: Vec<SearchHit> = scored.into_iter().map(|(_, hit)| hit).collect();
        self.apply_search_verification(&mut out)?;
        Ok(out)
    }

    /// Exact DTC code lookup, optionally filtered by brand (case-insensitive,
    /// aliases and groups such as `vag`, `opel`/`gm`/`vauxhall`, `fiat`,
    /// `psa`, `mb`/`mercedes`, `renault` expanded like
    /// [`UnifiedDb::search_unified`]). Blank brand means no filter.
    pub fn lookup_dtc(&self, code: &str, brand: Option<&str>) -> Result<Vec<DtcRow>> {
        let code = code.trim().to_ascii_uppercase();
        if code.is_empty() {
            return Ok(Vec::new());
        }
        if let Some(filter) = brand.and_then(brand_filter_from) {
            let sql = format!(
                "SELECT {DTC_COLUMNS} FROM dtcs WHERE code = ? AND {} \
                 ORDER BY CASE WHEN brand = ? THEN 0 ELSE 1 END, brand ASC, \
                          CASE WHEN scope = '' THEN 0 ELSE 1 END, scope, id",
                brand_in_clause(&filter)
            );
            let mut stmt = self.conn.prepare_cached(&sql)?;
            let mut params = vec![rusqlite::types::Value::Text(code)];
            params.extend(brand_params(&filter));
            params.push(rusqlite::types::Value::Text(filter.primary.clone()));
            let mut rows = stmt.query(rusqlite::params_from_iter(params))?;
            let mut out = Vec::new();
            while let Some(row) = rows.next()? {
                out.push(map_dtc_row(row)?);
            }
            self.apply_dtc_verification(&mut out)?;
            return Ok(out);
        }
        let sql = format!(
            "SELECT {DTC_COLUMNS} FROM dtcs WHERE code = ?1 \
             ORDER BY CASE WHEN brand = 'generic' THEN 1 ELSE 0 END, brand, \
                      CASE WHEN scope = '' THEN 0 ELSE 1 END, scope, id"
        );
        let mut stmt = self.conn.prepare_cached(&sql)?;
        let mut rows = stmt.query(rusqlite::params![code])?;
        let mut out = Vec::new();
        while let Some(row) = rows.next()? {
            out.push(map_dtc_row(row)?);
        }
        self.apply_dtc_verification(&mut out)?;
        Ok(out)
    }

    /// Prefix search over DTC codes (for example `P010` -> `P0100...`).
    pub fn search_codes(&self, q: &str, limit: usize) -> Result<Vec<DtcRow>> {
        let q = q.trim().to_ascii_uppercase();
        if q.is_empty() || limit == 0 {
            return Ok(Vec::new());
        }
        let upper = format!("{q}{}", char::MAX);
        let lim = i64::try_from(limit).unwrap_or(i64::MAX);
        let mut stmt = self.conn.prepare_cached(SEARCH_CODES_SQL)?;
        let mut rows = stmt.query(rusqlite::params![q, upper, lim])?;
        let mut out = Vec::new();
        while let Some(row) = rows.next()? {
            out.push(map_dtc_row(row)?);
        }
        self.apply_dtc_verification(&mut out)?;
        Ok(out)
    }

    /// PROXI/coding rows for one byte index, or all rows when `byte` is `None`.
    pub fn proxi_bytes(&self, byte: Option<u8>) -> Result<Vec<ProxiRow>> {
        self.proxi_for_brand(byte, None)
    }

    /// PROXI/coding rows optionally filtered by byte index and brand. The
    /// brand filter uses the same aliases/groups as
    /// [`UnifiedDb::search_unified`] (`vag`, `opel`/`gm`/`vauxhall`, `fiat`,
    /// `psa`, `mb`/`mercedes`, `renault`, ...); a blank brand means no filter.
    pub fn proxi_for_brand(&self, byte: Option<u8>, brand: Option<&str>) -> Result<Vec<ProxiRow>> {
        let filter = brand.and_then(brand_filter_from);
        let mut clauses: Vec<String> = Vec::new();
        let mut params: Vec<rusqlite::types::Value> = Vec::new();
        if let Some(byte) = byte {
            clauses.push("byte_index = ?".to_string());
            params.push(rusqlite::types::Value::Integer(i64::from(byte)));
        }
        if let Some(filter) = &filter {
            clauses.push(brand_in_clause(filter));
            params.extend(brand_params(filter));
        }
        if let Some(synth) = self.synthetic_filter_sql("proxi_coding", "proxi_coding")? {
            clauses.push(synth);
        }
        let where_sql = if clauses.is_empty() {
            String::new()
        } else {
            format!(" WHERE {}", clauses.join(" AND "))
        };
        let order_sql = if byte.is_some() {
            " ORDER BY brand, identifier, id"
        } else {
            " ORDER BY CASE WHEN byte_index IS NULL THEN 1 ELSE 0 END, byte_index, \
               brand, identifier, id"
        };
        let sql = format!("SELECT {PROXI_COLUMNS} FROM proxi_coding{where_sql}{order_sql}");
        let mut stmt = self.conn.prepare_cached(&sql)?;
        let mut rows = stmt.query(rusqlite::params_from_iter(params))?;
        let mut out = Vec::new();
        while let Some(row) = rows.next()? {
            out.push(map_proxi_row(row)?);
        }
        Ok(out)
    }

    /// Routines for one brand (aliases/groups expanded like
    /// [`UnifiedDb::search_unified`]), or every routine when `brand` is
    /// `None`. A present blank brand still returns no rows. Synthetic
    /// placeholder rows (`tier='synthetic_placeholder'`) are excluded when
    /// the optional `tier` column exists.
    pub fn routines_for(&self, brand: Option<&str>) -> Result<Vec<RoutineRow>> {
        self.routines_by_category(brand, None)
    }

    /// Routines filtered by brand (alias/group aware) and optional workshop
    /// category (`oil|dpf|epb|injector|bms|sas|tba|bleed|actuator`, with
    /// common aliases). Always excludes `tier='synthetic_placeholder'` rows
    /// when the `tier` column is present.
    pub fn routines_by_category(
        &self,
        brand: Option<&str>,
        category: Option<&str>,
    ) -> Result<Vec<RoutineRow>> {
        let parsed_category = match category {
            Some(raw) if !raw.trim().is_empty() => {
                Some(RoutineCategory::parse(raw).ok_or_else(|| {
                    Error::Protocol(format!(
                        "unknown routine category '{raw}' (try: {})",
                        ROUTINE_CATEGORIES.join("|")
                    ))
                })?)
            }
            _ => None,
        };
        let filter = brand.and_then(brand_filter_from);
        if brand.is_some() && filter.is_none() {
            return Ok(Vec::new());
        }
        let mut clauses: Vec<String> = Vec::new();
        let mut params: Vec<rusqlite::types::Value> = Vec::new();
        if let Some(filter) = &filter {
            clauses.push(brand_in_clause(filter));
            params.extend(brand_params(filter));
        }
        if let Some(cat) = parsed_category {
            let has_extra = self.table_has_column("routines", "extra")?;
            let text_expr = if has_extra {
                "LOWER(COALESCE(kind,'') || ' ' || COALESCE(identifier,'') || ' ' || \
                 COALESCE(name,'') || ' ' || COALESCE(description,'') || ' ' || \
                 COALESCE(options,'') || ' ' || COALESCE(procedure,'') || ' ' || \
                 COALESCE(extra,''))"
            } else {
                "LOWER(COALESCE(kind,'') || ' ' || COALESCE(identifier,'') || ' ' || \
                 COALESCE(name,'') || ' ' || COALESCE(description,'') || ' ' || \
                 COALESCE(options,'') || ' ' || COALESCE(procedure,''))"
            };
            let mut ors = Vec::new();
            for pattern in cat.sql_patterns() {
                ors.push(format!("{text_expr} LIKE ?"));
                params.push(rusqlite::types::Value::Text(pattern));
            }
            if !ors.is_empty() {
                clauses.push(format!("({})", ors.join(" OR ")));
            }
        }
        if let Some(synth) = self.synthetic_filter_sql("routines", "routines")? {
            clauses.push(synth);
        }
        let where_sql = if clauses.is_empty() {
            String::new()
        } else {
            format!(" WHERE {}", clauses.join(" AND "))
        };
        let order_sql = match &filter {
            Some(filter) => {
                params.push(rusqlite::types::Value::Text(filter.primary.clone()));
                " ORDER BY CASE WHEN brand = ? THEN 0 ELSE 1 END, brand, kind, identifier, id"
            }
            None => " ORDER BY brand, kind, identifier, id",
        };
        let sql = format!("SELECT {ROUTINE_COLUMNS} FROM routines{where_sql}{order_sql}");
        let mut stmt = self.conn.prepare_cached(&sql)?;
        let mut rows = stmt.query(rusqlite::params_from_iter(params))?;
        let mut out = Vec::new();
        while let Some(row) = rows.next()? {
            out.push(map_routine_row(row)?);
        }
        Ok(out)
    }

    /// Actuator / IO-control candidates aggregated from `routines`
    /// (`actuator_test`, `gds4all_actuationtest`, ...), `dids_pids`
    /// (`psa_re_ioctl`, ioctl/actuator kinds) and `proxi_coding` rows that
    /// explicitly carry ioctl/actuator kinds. `tier='synthetic_placeholder'`
    /// rows are excluded from every source table when the `tier` column
    /// exists. All rows keep `vehicle_verified: false`.
    pub fn actuation_rows_for(
        &self,
        brand: Option<&str>,
        category: Option<&str>,
    ) -> Result<Vec<ActuationRow>> {
        let parsed_category = match category {
            Some(raw) if !raw.trim().is_empty() => {
                Some(RoutineCategory::parse(raw).ok_or_else(|| {
                    Error::Protocol(format!(
                        "unknown routine category '{raw}' (try: {})",
                        ROUTINE_CATEGORIES.join("|")
                    ))
                })?)
            }
            _ => None,
        };
        let filter = brand.and_then(brand_filter_from);
        if brand.is_some() && filter.is_none() {
            return Ok(Vec::new());
        }
        let mut out = Vec::new();
        self.collect_actuation_routines(filter.as_ref(), parsed_category, &mut out)?;
        self.collect_actuation_dids(filter.as_ref(), parsed_category, &mut out)?;
        self.collect_actuation_proxi(filter.as_ref(), parsed_category, &mut out)?;
        out.sort_by(|a, b| {
            (
                &a.source_table,
                &a.brand,
                &a.kind,
                &a.identifier,
                &a.name,
                &a.routine_id,
            )
                .cmp(&(
                    &b.source_table,
                    &b.brand,
                    &b.kind,
                    &b.identifier,
                    &b.name,
                    &b.routine_id,
                ))
        });
        Ok(out)
    }

    fn collect_actuation_routines(
        &self,
        filter: Option<&BrandFilter>,
        category: Option<RoutineCategory>,
        out: &mut Vec<ActuationRow>,
    ) -> Result<()> {
        let has_extra = self.table_has_column("routines", "extra")?;
        let extra_expr = if has_extra { "COALESCE(extra,'{}')" } else { "'{}'" };
        let text_expr = if has_extra {
            "LOWER(COALESCE(kind,'') || ' ' || COALESCE(identifier,'') || ' ' || \
             COALESCE(name,'') || ' ' || COALESCE(description,'') || ' ' || \
             COALESCE(options,'') || ' ' || COALESCE(procedure,'') || ' ' || COALESCE(extra,''))"
        } else {
            "LOWER(COALESCE(kind,'') || ' ' || COALESCE(identifier,'') || ' ' || \
             COALESCE(name,'') || ' ' || COALESCE(description,'') || ' ' || \
             COALESCE(options,'') || ' ' || COALESCE(procedure,''))"
        };
        let mut clauses = vec!["(LOWER(COALESCE(kind,'')) LIKE '%actuator%' \
              OR LOWER(COALESCE(kind,'')) LIKE '%actuation%' \
              OR LOWER(COALESCE(kind,'')) LIKE '%ioctl%' \
              OR LOWER(COALESCE(name,'')) LIKE '%actuator%' \
              OR LOWER(COALESCE(name,'')) LIKE '%actuation%')"
            .to_string()];
        let mut params: Vec<rusqlite::types::Value> = Vec::new();
        if let Some(filter) = filter {
            clauses.push(brand_in_clause(filter));
            params.extend(brand_params(filter));
        }
        if let Some(cat) = category {
            let patterns = cat.sql_patterns();
            if !patterns.is_empty() {
                let mut ors = Vec::new();
                for pattern in patterns {
                    ors.push(format!("{text_expr} LIKE ?"));
                    params.push(rusqlite::types::Value::Text(pattern));
                }
                clauses.push(format!("({})", ors.join(" OR ")));
            }
        }
        if let Some(synth) = self.synthetic_filter_sql("routines", "routines")? {
            clauses.push(synth);
        }
        let order_sql = match filter {
            Some(filter) => {
                params.push(rusqlite::types::Value::Text(filter.primary.clone()));
                " ORDER BY CASE WHEN brand = ? THEN 0 ELSE 1 END, brand, kind, identifier, id"
            }
            None => " ORDER BY brand, kind, identifier, id",
        };
        let sql = format!(
            "SELECT kind, identifier, name, description, ecu, routine_id, options, \
                    procedure, {extra_expr}, brand, source, confidence, vehicle_verified \
             FROM routines WHERE {}{order_sql}",
            clauses.join(" AND ")
        );
        let mut stmt = self.conn.prepare_cached(&sql)?;
        let mut rows = stmt.query(rusqlite::params_from_iter(params))?;
        while let Some(row) = rows.next()? {
            out.push(ActuationRow {
                source_table: "routines".to_string(),
                kind: row.get(0)?,
                identifier: row.get(1)?,
                name: row.get::<_, Option<String>>(2)?,
                description: row.get::<_, Option<String>>(3)?,
                brand: row.get::<_, Option<String>>(9)?.unwrap_or_default(),
                ecu: row.get::<_, Option<String>>(4)?,
                routine_id: row.get::<_, Option<String>>(5)?,
                options: row.get::<_, Option<String>>(6)?,
                procedure: row.get::<_, Option<String>>(7)?,
                extra: row.get::<_, Option<String>>(8)?.unwrap_or_else(|| "{}".into()),
                source: row.get::<_, Option<String>>(10)?.unwrap_or_default(),
                confidence: row.get::<_, Option<String>>(11)?.unwrap_or_default(),
                vehicle_verified: read_vehicle_verified(row, 12)?,
            });
        }
        Ok(())
    }

    fn collect_actuation_dids(
        &self,
        filter: Option<&BrandFilter>,
        category: Option<RoutineCategory>,
        out: &mut Vec<ActuationRow>,
    ) -> Result<()> {
        let has_extra = self.table_has_column("dids_pids", "extra")?;
        let extra_expr = if has_extra { "COALESCE(extra,'{}')" } else { "'{}'" };
        let text_expr = if has_extra {
            "LOWER(COALESCE(kind,'') || ' ' || COALESCE(identifier,'') || ' ' || \
             COALESCE(name,'') || ' ' || COALESCE(description,'') || ' ' || COALESCE(extra,''))"
        } else {
            "LOWER(COALESCE(kind,'') || ' ' || COALESCE(identifier,'') || ' ' || \
             COALESCE(name,'') || ' ' || COALESCE(description,''))"
        };
        let mut clauses = vec!["(LOWER(COALESCE(kind,'')) LIKE '%ioctl%' \
              OR LOWER(COALESCE(kind,'')) LIKE '%actuator%' \
              OR LOWER(COALESCE(kind,'')) LIKE '%actuation%')"
            .to_string()];
        let mut params: Vec<rusqlite::types::Value> = Vec::new();
        if let Some(filter) = filter {
            clauses.push(brand_in_clause(filter));
            params.extend(brand_params(filter));
        }
        if let Some(cat) = category {
            let patterns = cat.sql_patterns();
            if !patterns.is_empty() {
                let mut ors = Vec::new();
                for pattern in patterns {
                    ors.push(format!("{text_expr} LIKE ?"));
                    params.push(rusqlite::types::Value::Text(pattern));
                }
                clauses.push(format!("({})", ors.join(" OR ")));
            }
        }
        if let Some(synth) = self.synthetic_filter_sql("dids_pids", "dids_pids")? {
            clauses.push(synth);
        }
        let order_sql = match filter {
            Some(filter) => {
                params.push(rusqlite::types::Value::Text(filter.primary.clone()));
                " ORDER BY CASE WHEN brand = ? THEN 0 ELSE 1 END, brand, kind, identifier, id"
            }
            None => " ORDER BY brand, kind, identifier, id",
        };
        let sql = format!(
            "SELECT kind, identifier, name, description, brand, ecu, {extra_expr}, \
                    source, confidence, vehicle_verified \
             FROM dids_pids WHERE {}{order_sql}",
            clauses.join(" AND ")
        );
        let mut stmt = self.conn.prepare_cached(&sql)?;
        let mut rows = stmt.query(rusqlite::params_from_iter(params))?;
        while let Some(row) = rows.next()? {
            out.push(ActuationRow {
                source_table: "dids_pids".to_string(),
                kind: row.get(0)?,
                identifier: row.get(1)?,
                name: row.get::<_, Option<String>>(2)?,
                description: row.get::<_, Option<String>>(3)?,
                brand: row.get::<_, Option<String>>(4)?.unwrap_or_default(),
                ecu: row.get::<_, Option<String>>(5)?,
                routine_id: None,
                options: None,
                procedure: None,
                extra: row.get::<_, Option<String>>(6)?.unwrap_or_else(|| "{}".into()),
                source: row.get::<_, Option<String>>(7)?.unwrap_or_default(),
                confidence: row.get::<_, Option<String>>(8)?.unwrap_or_default(),
                vehicle_verified: read_vehicle_verified(row, 9)?,
            });
        }
        Ok(())
    }

    fn collect_actuation_proxi(
        &self,
        filter: Option<&BrandFilter>,
        category: Option<RoutineCategory>,
        out: &mut Vec<ActuationRow>,
    ) -> Result<()> {
        let has_extra = self.table_has_column("proxi_coding", "extra")?;
        let extra_expr = if has_extra { "COALESCE(extra,'{}')" } else { "'{}'" };
        let text_expr = if has_extra {
            "LOWER(COALESCE(kind,'') || ' ' || COALESCE(identifier,'') || ' ' || \
             COALESCE(feature,'') || ' ' || COALESCE(notes,'') || ' ' || COALESCE(extra,''))"
        } else {
            "LOWER(COALESCE(kind,'') || ' ' || COALESCE(identifier,'') || ' ' || \
             COALESCE(feature,'') || ' ' || COALESCE(notes,''))"
        };
        let mut clauses = vec!["(LOWER(COALESCE(kind,'')) LIKE '%ioctl%' \
              OR LOWER(COALESCE(kind,'')) LIKE '%actuator%' \
              OR LOWER(COALESCE(kind,'')) LIKE '%actuation%')"
            .to_string()];
        let mut params: Vec<rusqlite::types::Value> = Vec::new();
        if let Some(filter) = filter {
            clauses.push(brand_in_clause(filter));
            params.extend(brand_params(filter));
        }
        if let Some(cat) = category {
            let patterns = cat.sql_patterns();
            if !patterns.is_empty() {
                let mut ors = Vec::new();
                for pattern in patterns {
                    ors.push(format!("{text_expr} LIKE ?"));
                    params.push(rusqlite::types::Value::Text(pattern));
                }
                clauses.push(format!("({})", ors.join(" OR ")));
            }
        }
        if let Some(synth) = self.synthetic_filter_sql("proxi_coding", "proxi_coding")? {
            clauses.push(synth);
        }
        let order_sql = match filter {
            Some(filter) => {
                params.push(rusqlite::types::Value::Text(filter.primary.clone()));
                " ORDER BY CASE WHEN brand = ? THEN 0 ELSE 1 END, brand, kind, identifier, id"
            }
            None => " ORDER BY brand, kind, identifier, id",
        };
        let sql = format!(
            "SELECT kind, identifier, feature, notes, values_json, {extra_expr}, brand, \
                    source, confidence, vehicle_verified \
             FROM proxi_coding WHERE {}{order_sql}",
            clauses.join(" AND ")
        );
        let mut stmt = self.conn.prepare_cached(&sql)?;
        let mut rows = stmt.query(rusqlite::params_from_iter(params))?;
        while let Some(row) = rows.next()? {
            out.push(ActuationRow {
                source_table: "proxi_coding".to_string(),
                kind: row.get(0)?,
                identifier: row.get(1)?,
                name: row.get::<_, Option<String>>(2)?,
                description: row.get::<_, Option<String>>(3)?,
                brand: row.get::<_, Option<String>>(6)?.unwrap_or_default(),
                ecu: None,
                routine_id: None,
                options: row.get::<_, Option<String>>(4)?,
                procedure: None,
                extra: row.get::<_, Option<String>>(5)?.unwrap_or_else(|| "{}".into()),
                source: row.get::<_, Option<String>>(7)?.unwrap_or_default(),
                confidence: row.get::<_, Option<String>>(8)?.unwrap_or_default(),
                vehicle_verified: read_vehicle_verified(row, 9)?,
            });
        }
        Ok(())
    }

    /// Real ECU TX/RX topology for a brand (alias/group aware).
    ///
    /// Reads the WP25 `ecu_topology` table using the same brand alias/group
    /// expansion as [`UnifiedDb::search_unified`] (e.g. `vag`/`vw` ->
    /// volkswagen group, `alfa` -> alfaromeo, `mb` -> mercedes, `dacia` ->
    /// renault/dacia). Returns an empty vector when the brand is blank or the
    /// optional `ecu_topology` table is absent (older DB builds). Invalid /
    /// out-of-range CAN IDs are skipped defensively.
    pub fn ecu_topology_for_brand(&self, brand: &str) -> Result<Vec<EcuTopologyRow>> {
        let Some(filter) = brand_filter_from(brand) else {
            return Ok(Vec::new());
        };
        let table_exists: bool = self.conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM sqlite_master \
             WHERE type = 'table' AND name = 'ecu_topology')",
            [],
            |row| row.get(0),
        )?;
        if !table_exists {
            return Ok(Vec::new());
        }
        let sql = format!(
            "SELECT COALESCE(CAST(brand AS TEXT), ''), \
                    COALESCE(CAST(ecu_name AS TEXT), ''), \
                    COALESCE(CAST(protocol AS TEXT), ''), \
                    COALESCE(CAST(tx_id AS INTEGER), 0), \
                    COALESCE(CAST(rx_id AS INTEGER), 0), \
                    COALESCE(CAST(addressing AS TEXT), ''), \
                    COALESCE(CAST(bus AS TEXT), ''), \
                    COALESCE(CAST(scope AS TEXT), ''), \
                    COALESCE(CAST(source AS TEXT), ''), \
                    COALESCE(CAST(license AS TEXT), ''), \
                    COALESCE(CAST(confidence AS TEXT), ''), \
                    vehicle_verified \
             FROM ecu_topology WHERE {} \
             ORDER BY CASE WHEN brand = ? THEN 0 ELSE 1 END, \
                      brand ASC, ecu_name ASC, tx_id ASC, rx_id ASC",
            brand_in_clause(&filter)
        );
        let mut stmt = self.conn.prepare_cached(&sql)?;
        let mut params = brand_params(&filter);
        params.push(rusqlite::types::Value::Text(filter.primary.clone()));
        let mut rows = stmt.query(rusqlite::params_from_iter(params))?;
        let mut out = Vec::new();
        while let Some(row) = rows.next()? {
            let tx_raw: i64 = row.get(3)?;
            let rx_raw: i64 = row.get(4)?;
            if tx_raw <= 0 || rx_raw <= 0 {
                continue;
            }
            let Ok(tx_id) = u32::try_from(tx_raw) else { continue };
            let Ok(rx_id) = u32::try_from(rx_raw) else { continue };
            let addressing: String = row.get(5)?;
            let limit = match addressing.as_str() {
                "11bit" => 0x7FF,
                "29bit" | "bmw_ext" => 0x1FFF_FFFF,
                _ => continue,
            };
            if tx_id > limit || rx_id > limit {
                continue;
            }
            let vehicle_verified = read_vehicle_verified(row, 11)?;
            out.push(EcuTopologyRow {
                brand: row.get(0)?,
                ecu_name: row.get(1)?,
                protocol: row.get(2)?,
                tx_id,
                rx_id,
                addressing,
                bus: row.get(6)?,
                scope: row.get(7)?,
                source: row.get(8)?,
                license: row.get(9)?,
                confidence: row.get(10)?,
                vehicle_verified,
                verification: None,
            });
        }
        self.apply_topology_verification(&mut out)?;
        Ok(out)
    }

    /// Look up read-only DID/PID definitions for a brand (alias/group aware,
    /// same expansion as [`UnifiedDb::search_unified`]).
    ///
    /// `query` is trimmed and matched case-insensitively as text against
    /// `name`/`description`/`identifier` or as a hex identifier. A hex query
    /// with optional `0x` prefix of 2, 4 or 6 characters is normalized
    /// (a 6-hex token starting with `22`, e.g. UDS `22 10 00`, also derives
    /// the 4-hex DID `1000`). Exact identifier matches rank first, followed
    /// by rows with a formula, rows with a unit, shorter identifiers and
    /// finally `id` order. Blank queries or unknown brands return an empty
    /// vector. `limit` is clamped to `1..=200`.
    pub fn live_dids_for_brand(
        &self,
        brand: &str,
        query: &str,
        limit: usize,
    ) -> Result<Vec<LiveDidRow>> {
        let Some(filter) = brand_filter_from(brand) else {
            return Ok(Vec::new());
        };
        let trimmed = query.trim();
        if trimmed.is_empty() {
            return Ok(Vec::new());
        }
        let hex_candidate = {
            let digits = trimmed
                .strip_prefix("0x")
                .or_else(|| trimmed.strip_prefix("0X"))
                .unwrap_or(trimmed);
            if !digits.is_empty()
                && digits.chars().all(|c| c.is_ascii_hexdigit())
                && matches!(digits.len(), 2 | 4 | 6)
            {
                Some(digits.to_ascii_uppercase())
            } else {
                None
            }
        };
        let q = hex_candidate
            .clone()
            .unwrap_or_else(|| trimmed.to_ascii_uppercase());
        let did4 = match &hex_candidate {
            Some(hex) if hex.len() == 6 && hex.starts_with("22") => hex[4..].to_string(),
            _ => String::new(),
        };
        let limit = limit.clamp(1, 200);
        let mut brand_clause = brand_in_clause(&filter);
        if let Some(synth) = self.synthetic_filter_sql("dids_pids", "dids_pids")? {
            brand_clause.push_str(" AND ");
            brand_clause.push_str(&synth);
        }
        let sql = format!(
            "SELECT kind, identifier, name, description, brand, header, ecu, unit, \
                    formula, min_value, max_value, COALESCE(extra, '{{}}'), source, \
                    COALESCE(license, 'unspecified'), confidence, vehicle_verified \
             FROM dids_pids WHERE {} AND ( \
                UPPER(identifier) = ? \
                OR UPPER(identifier) = '0X' || ? \
                OR UPPER(identifier) LIKE '%' || ? || '%' \
                OR (? <> '' AND (UPPER(identifier) LIKE '%' || ? || '%' \
                    OR UPPER(identifier) LIKE '%0X' || ? || '%')) \
                OR UPPER(COALESCE(name, '')) LIKE '%' || ? || '%' \
                OR UPPER(COALESCE(description, '')) LIKE '%' || ? || '%' \
             ) \
             ORDER BY CASE WHEN UPPER(identifier) = ? OR UPPER(identifier) = '0X' || ? \
                           THEN 0 ELSE 1 END, \
                      CASE WHEN formula IS NOT NULL AND TRIM(formula) <> '' \
                           THEN 0 ELSE 1 END, \
                      CASE WHEN unit IS NOT NULL AND TRIM(unit) <> '' \
                           THEN 0 ELSE 1 END, \
                      LENGTH(identifier) ASC, id ASC \
             LIMIT ?",
            brand_clause
        );
        let mut params = brand_params(&filter);
        let mut push_text = |value: &str| {
            params.push(rusqlite::types::Value::Text(value.to_string()));
        };
        push_text(&q);
        push_text(&q);
        push_text(&q);
        push_text(&did4);
        push_text(&did4);
        push_text(&did4);
        push_text(&q);
        push_text(&q);
        push_text(&q);
        push_text(&q);
        params.push(rusqlite::types::Value::Integer(i64::from(
            u32::try_from(limit).unwrap_or(u32::MAX),
        )));
        let mut stmt = self.conn.prepare_cached(&sql)?;
        let mut rows = stmt.query(rusqlite::params_from_iter(params))?;
        let mut out = Vec::new();
        while let Some(row) = rows.next()? {
            out.push(map_live_did_row(row)?);
        }
        self.apply_live_did_verification(&mut out)?;
        Ok(out)
    }

    /// Look up a single DID/PID definition by its 4-hex identifier for a
    /// brand (alias/group aware).
    ///
    /// Accepts bare 4-hex identifiers as well as `0x`/`0X` prefixed strings
    /// (whitespace and surrounding spaces are ignored, e.g. `"0x18e4"`,
    /// `"0X18E4"`, `"18E4"`); a 6-hex UDS request-style identifier beginning
    /// with `22` (`"2218E4"`) is also accepted. Rows matching the requested
    /// brand/group are preferred (exact canonical brand first), then exact
    /// identifier matches, rows with a formula/unit/name, and finally lowest
    /// `id`. When the brand/group has no matching row, a global read-only
    /// fallback is attempted so generic catalogs still resolve; the returned
    /// row keeps its original `brand`/`source`/`confidence` provenance and
    /// `vehicle_verified = false`.
    pub fn lookup_did_identifier(
        &self,
        brand: &str,
        identifier: &str,
    ) -> Result<Option<LiveDidRow>> {
        let Some(did) = parse_did_identifier(identifier) else {
            return Ok(None);
        };
        self.lookup_did(brand, did)
    }

    /// Look up a single DID/PID definition by numeric DID for a brand
    /// (alias/group aware, brand prioritized). See
    /// [`UnifiedDb::lookup_did_identifier`] for the matching and ordering
    /// rules. All returned rows keep `vehicle_verified = false`.
    pub fn lookup_did(&self, brand: &str, did: u16) -> Result<Option<LiveDidRow>> {
        let brand_key = brand.trim().to_ascii_lowercase();
        if brand_key.is_empty() {
            return Ok(None);
        }
        let cache_key = (brand_key.clone(), did);
        if let Some(cached) = self.did_cache.borrow().get(&cache_key) {
            return Ok(cached.clone());
        }
        let filter = brand_filter_from(brand);
        let mut found = match &filter {
            Some(filter) => self.query_lookup_did(Some(filter), did)?,
            None => None,
        };
        if found.is_none() {
            found = self.query_lookup_did(None, did)?;
        }
        self.did_cache
            .borrow_mut()
            .insert(cache_key, found.clone());
        Ok(found)
    }

    fn query_lookup_did(
        &self,
        filter: Option<&BrandFilter>,
        did: u16,
    ) -> Result<Option<LiveDidRow>> {
        let did4 = format!("{did:04X}");
        let forms = [
            did4.clone(),
            format!("0X{did4}"),
            format!("22{did4}"),
            format!("0X22{did4}"),
        ];
        let match_clause =
            "UPPER(REPLACE(TRIM(CAST(identifier AS TEXT)), ' ', '')) IN (?, ?, ?, ?)";
        let order_rank = "ORDER BY \
            CASE WHEN LOWER(TRIM(COALESCE(brand, ''))) = LOWER(?) THEN 0 ELSE 1 END, \
            CASE WHEN UPPER(REPLACE(TRIM(CAST(identifier AS TEXT)), ' ', '')) = ? THEN 0 \
                 WHEN UPPER(REPLACE(TRIM(CAST(identifier AS TEXT)), ' ', '')) = ? THEN 1 \
                 ELSE 2 END, \
            CASE WHEN formula IS NOT NULL AND TRIM(formula) <> '' THEN 0 ELSE 1 END, \
            CASE WHEN unit IS NOT NULL AND TRIM(unit) <> '' THEN 0 ELSE 1 END, \
            CASE WHEN name IS NOT NULL AND TRIM(name) <> '' THEN 0 ELSE 1 END, \
            CASE WHEN description IS NOT NULL AND TRIM(description) <> '' THEN 0 ELSE 1 END, \
            id ASC LIMIT 1";
        let select = "SELECT kind, identifier, name, description, brand, header, ecu, unit, \
                      formula, min_value, max_value, COALESCE(extra, '{}'), source, \
                      COALESCE(license, 'unspecified'), confidence, vehicle_verified \
                      FROM dids_pids";
        let synth_clause = self.synthetic_filter_sql("dids_pids", "dids_pids")?;
        let sql = match filter {
            Some(filter) => {
                let mut where_clause = brand_in_clause(filter);
                if let Some(synth) = &synth_clause {
                    where_clause.push_str(" AND ");
                    where_clause.push_str(synth);
                }
                format!("{select} WHERE {where_clause} AND {match_clause} {order_rank}")
            }
            None => {
                let extra = synth_clause
                    .as_ref()
                    .map(|synth| format!(" AND {synth}"))
                    .unwrap_or_default();
                format!(
                    "{select} WHERE {match_clause}{extra} ORDER BY \
                     CASE WHEN UPPER(REPLACE(TRIM(CAST(identifier AS TEXT)), ' ', '')) = ? THEN 0 \
                          WHEN UPPER(REPLACE(TRIM(CAST(identifier AS TEXT)), ' ', '')) = ? THEN 1 \
                          ELSE 2 END, \
                     CASE WHEN formula IS NOT NULL AND TRIM(formula) <> '' THEN 0 ELSE 1 END, \
                     CASE WHEN unit IS NOT NULL AND TRIM(unit) <> '' THEN 0 ELSE 1 END, \
                     CASE WHEN name IS NOT NULL AND TRIM(name) <> '' THEN 0 ELSE 1 END, \
                     CASE WHEN description IS NOT NULL AND TRIM(description) <> '' THEN 0 ELSE 1 END, \
                     id ASC LIMIT 1"
                )
            }
        };
        let mut params: Vec<rusqlite::types::Value> = Vec::new();
        if let Some(filter) = filter {
            params.extend(brand_params(filter));
        }
        for form in &forms {
            params.push(rusqlite::types::Value::Text(form.clone()));
        }
        if let Some(filter) = filter {
            params.push(rusqlite::types::Value::Text(
                filter.primary.to_ascii_lowercase(),
            ));
        }
        params.push(rusqlite::types::Value::Text(forms[0].clone()));
        params.push(rusqlite::types::Value::Text(forms[1].clone()));
        let mut stmt = self.conn.prepare_cached(&sql)?;
        let mut rows = stmt.query(rusqlite::params_from_iter(params))?;
        match rows.next()? {
            Some(row) => Ok(Some(map_live_did_row(row)?)),
            None => Ok(None),
        }
    }

    /// Seed-key references matching an ECU identifier/name, provider (for
    /// example `UnlockECU`), brand or scope. Exact case-insensitive match is
    /// tried first; a bounded substring fallback (max 200 rows) handles
    /// partial ECU names.
    pub fn seedkeys_for(&self, ecu: &str) -> Result<Vec<SeedkeyRow>> {
        let needle = ecu.trim();
        if needle.is_empty() {
            return Ok(Vec::new());
        }
        let exact_sql = format!(
            "SELECT {SEEDKEY_COLUMNS} FROM seedkey_refs \
             WHERE identifier = ?1 COLLATE NOCASE \
                OR name = ?1 COLLATE NOCASE \
                OR provider = ?1 COLLATE NOCASE \
                OR brand = ?1 COLLATE NOCASE \
                OR scope = ?1 COLLATE NOCASE \
             ORDER BY kind, identifier COLLATE NOCASE, provider COLLATE NOCASE, \
                      scope, access_level, id"
        );
        let mut exact_rows = {
            let mut stmt = self.conn.prepare_cached(&exact_sql)?;
            let mut rows = stmt.query(rusqlite::params![needle])?;
            let mut out = Vec::new();
            while let Some(row) = rows.next()? {
                out.push(map_seedkey_row(row)?);
            }
            out
        };
        if !exact_rows.is_empty() || needle.chars().count() < 2 {
            return Ok(exact_rows);
        }

        let pattern = format!("%{}%", escape_like(needle));
        let fallback_sql = format!(
            "SELECT {SEEDKEY_COLUMNS} FROM seedkey_refs \
             WHERE identifier COLLATE NOCASE LIKE ?1 ESCAPE '\\' \
                OR name COLLATE NOCASE LIKE ?1 ESCAPE '\\' \
                OR provider COLLATE NOCASE LIKE ?1 ESCAPE '\\' \
                OR brand COLLATE NOCASE LIKE ?1 ESCAPE '\\' \
                OR scope COLLATE NOCASE LIKE ?1 ESCAPE '\\' \
                OR source COLLATE NOCASE LIKE ?1 ESCAPE '\\' \
             ORDER BY kind, identifier COLLATE NOCASE, provider COLLATE NOCASE, \
                      scope, access_level, id LIMIT 200"
        );
        let mut stmt = self.conn.prepare_cached(&fallback_sql)?;
        let mut rows = stmt.query(rusqlite::params![pattern])?;
        while let Some(row) = rows.next()? {
            exact_rows.push(map_seedkey_row(row)?);
        }
        Ok(exact_rows)
    }

    /// Resolve a 17-character VIN (or a 2/3-character WMI) against `wmi`.
    /// Tries the first three characters first, then the first two (the local
    /// VinInfo catalog contains some 2-character entries, e.g. `1H` Honda).
    pub fn wmi_lookup(&self, vin_or_wmi: &str) -> Result<Option<WmiRow>> {
        let cleaned: String = vin_or_wmi
            .chars()
            .filter(|ch| ch.is_ascii_alphanumeric())
            .map(|ch| ch.to_ascii_uppercase())
            .collect();
        let chars: Vec<char> = cleaned.chars().collect();
        if chars.len() < 2 {
            return Ok(None);
        }
        let mut candidates = Vec::with_capacity(2);
        if chars.len() >= 3 {
            candidates.push(chars[..3].iter().collect::<String>());
        }
        let prefix2: String = chars[..2].iter().collect();
        if !candidates.contains(&prefix2) {
            candidates.push(prefix2);
        }
        let mut stmt = self.conn.prepare_cached(WMI_SQL)?;
        for candidate in candidates {
            let mut rows = stmt.query(rusqlite::params![candidate])?;
            if let Some(row) = rows.next()? {
                return Ok(Some(map_wmi_row(row)?));
            }
        }
        Ok(None)
    }

    /// Per-brand counts plus sample rows and top ECU names. The brand filter
    /// is alias/group aware like [`UnifiedDb::search_unified`] (`vag`,
    /// `opel`/`gm`/`vauxhall`, `fiat`, `psa`, `mb`/`mercedes`, `renault`,
    /// plus single-brand aliases); counts aggregate every brand in the
    /// expanded group while `summary.brand` keeps the trimmed lowercase
    /// requested label. Samples prefer the requested brand first, then the
    /// remaining group brands in deterministic brand/id order.
    pub fn vehicle_summary(&self, brand: &str) -> Result<VehicleSummary> {
        let display_brand = normalize_brand(brand);
        if display_brand.is_empty() {
            return Ok(VehicleSummary::zero(display_brand));
        }
        let Some(filter) = brand_filter_from(brand) else {
            return Ok(VehicleSummary::zero(display_brand));
        };

        let mut summary = VehicleSummary::zero(display_brand);
        summary.ecu_count = self.brand_count("ecus", &filter)?;
        summary.dtc_count = self.brand_count("dtcs", &filter)?;
        summary.did_count = self.brand_count("dids_pids", &filter)?;
        summary.proxi_count = self.brand_count("proxi_coding", &filter)?;
        summary.routine_count = self.brand_count("routines", &filter)?;

        {
            let sql = format!(
                "SELECT COALESCE(NULLIF(TRIM(name), ''), identifier) AS n, COUNT(*) AS c \
                 FROM ecus WHERE {} GROUP BY n ORDER BY c DESC, n ASC LIMIT 8",
                brand_in_clause(&filter)
            );
            let mut stmt = self.conn.prepare_cached(&sql)?;
            let mut rows = stmt.query(rusqlite::params_from_iter(brand_params(&filter)))?;
            while let Some(row) = rows.next()? {
                let name: String = row.get(0)?;
                let count: i64 = row.get(1)?;
                summary.top_ecus.push(NamedCount {
                    name,
                    count: to_u64(count, "top_ecus")?,
                });
            }
        }

        let brand_clause = brand_in_clause(&filter);
        let did_synth = self
            .synthetic_filter_sql("dids_pids", "dids_pids")?
            .map(|s| format!(" AND {s}"))
            .unwrap_or_default();
        let proxi_synth = self
            .synthetic_filter_sql("proxi_coding", "proxi_coding")?
            .map(|s| format!(" AND {s}"))
            .unwrap_or_default();
        summary.sample_ecus = self.summary_hits(
            "ecus",
            &format!(
                "SELECT identifier, COALESCE(NULLIF(name, ''), ''), \
                        COALESCE(NULLIF(platform, ''), NULLIF(vehicle, ''), \
                                 NULLIF(part_number, ''), ''), \
                        brand, source, confidence, vehicle_verified \
                 FROM ecus WHERE {brand_clause} \
                 ORDER BY CASE WHEN brand = ? THEN 0 ELSE 1 END, brand ASC, id ASC LIMIT 5"
            ),
            &filter,
        )?;
        summary.sample_dtcs = self.summary_hits(
            "dtcs",
            &format!(
                "SELECT code, COALESCE(NULLIF(title, ''), NULLIF(title_tr, ''), ''), \
                        COALESCE(NULLIF(description, ''), NULLIF(description_tr, ''), ''), \
                        brand, source, confidence, vehicle_verified \
                 FROM dtcs WHERE {brand_clause} \
                 ORDER BY CASE WHEN brand = ? THEN 0 ELSE 1 END, brand ASC, id ASC LIMIT 5"
            ),
            &filter,
        )?;
        summary.sample_dids = self.summary_hits(
            "dids_pids",
            &format!(
                "SELECT identifier, COALESCE(NULLIF(name, ''), NULLIF(description, ''), ''), \
                        COALESCE(description, ''), brand, source, confidence, vehicle_verified \
                 FROM dids_pids WHERE {brand_clause}{did_synth} \
                 ORDER BY CASE WHEN brand = ? THEN 0 ELSE 1 END, brand ASC, id ASC LIMIT 5"
            ),
            &filter,
        )?;
        summary.sample_proxi = self.summary_hits(
            "proxi_coding",
            &format!(
                "SELECT identifier, COALESCE(NULLIF(feature, ''), identifier), \
                        COALESCE(NULLIF(notes, ''), values_json, ''), \
                        brand, source, confidence, vehicle_verified \
                 FROM proxi_coding WHERE {brand_clause}{proxi_synth} \
                 ORDER BY CASE WHEN brand = ? THEN 0 ELSE 1 END, \
                          CASE WHEN byte_index IS NULL THEN 1 ELSE 0 END, \
                          byte_index, brand ASC, id ASC LIMIT 5"
            ),
            &filter,
        )?;
        summary.vehicle_verified = summary
            .sample_ecus
            .iter()
            .chain(summary.sample_dtcs.iter())
            .chain(summary.sample_dids.iter())
            .chain(summary.sample_proxi.iter())
            .any(|hit| hit.vehicle_verified);

        Ok(summary)
    }

    /// Batched per-brand counts for mechanic-facing coverage guides. Runs one
    /// grouped scan per table (not one scan per brand) while keeping the same
    /// alias/group expansion and synthetic-row filtering as `vehicle_summary`.
    pub fn brand_support_counts_batch(&self, brands: &[&str]) -> Result<Vec<BrandSupportCounts>> {
        let filters: Vec<Option<BrandFilter>> =
            brands.iter().map(|brand| brand_filter_from(brand)).collect();
        let mut out = vec![BrandSupportCounts::default(); brands.len()];
        self.add_grouped_support_counts(
            "ecus",
            &filters,
            &mut out,
            true,
            |c| &mut c.ecu_count,
        )?;
        self.add_grouped_support_counts(
            "dtcs",
            &filters,
            &mut out,
            true,
            |c| &mut c.dtc_count,
        )?;
        self.add_grouped_support_counts(
            "dids_pids",
            &filters,
            &mut out,
            true,
            |c| &mut c.did_count,
        )?;
        self.add_grouped_support_counts(
            "proxi_coding",
            &filters,
            &mut out,
            true,
            |c| &mut c.proxi_count,
        )?;
        self.add_grouped_support_counts(
            "routines",
            &filters,
            &mut out,
            true,
            |c| &mut c.routine_count,
        )?;
        let table_exists: bool = self.conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM sqlite_master \
             WHERE type = 'table' AND name = 'ecu_topology')",
            [],
            |row| row.get(0),
        )?;
        if table_exists {
            self.add_grouped_support_counts(
                "ecu_topology",
                &filters,
                &mut out,
                false,
                |c| &mut c.topology_count,
            )?;
        }
        Ok(out)
    }

    fn add_grouped_support_counts(
        &self,
        table: &str,
        filters: &[Option<BrandFilter>],
        out: &mut [BrandSupportCounts],
        apply_synthetic_filter: bool,
        field: fn(&mut BrandSupportCounts) -> &mut u64,
    ) -> Result<()> {
        let synth = if apply_synthetic_filter {
            self.synthetic_filter_sql(table, table)?
        } else {
            None
        };
        let sql = match synth {
            Some(s) => format!(
                "SELECT COALESCE(CAST(brand AS TEXT), ''), COUNT(*) \
                 FROM {table} WHERE {s} GROUP BY 1"
            ),
            None => format!(
                "SELECT COALESCE(CAST(brand AS TEXT), ''), COUNT(*) \
                 FROM {table} GROUP BY 1"
            ),
        };
        let mut stmt = self.conn.prepare(&sql)?;
        let mut rows = stmt.query([])?;
        while let Some(row) = rows.next()? {
            let raw_brand: String = row.get(0)?;
            let count: i64 = row.get(1)?;
            let count = to_u64(count, table)?;
            for (idx, filter) in filters.iter().enumerate() {
                if let Some(filter) = filter {
                    if filter.matches(&raw_brand) {
                        let slot = field(&mut out[idx]);
                        *slot = slot.saturating_add(count);
                    }
                }
            }
        }
        Ok(())
    }

    /// Fast per-brand counts for the mechanic-facing support guide.
    /// Returns zero counts for unknown/blank brands and gracefully ignores
    /// installations where the optional `ecu_topology` table is absent.
    pub fn brand_support_counts(&self, brand: &str) -> Result<BrandSupportCounts> {
        let Some(filter) = brand_filter_from(brand) else {
            return Ok(BrandSupportCounts::default());
        };
        let mut counts = BrandSupportCounts {
            ecu_count: self.brand_count("ecus", &filter)?,
            dtc_count: self.brand_count("dtcs", &filter)?,
            did_count: self.brand_count("dids_pids", &filter)?,
            proxi_count: self.brand_count("proxi_coding", &filter)?,
            routine_count: self.brand_count("routines", &filter)?,
            topology_count: 0,
        };
        let table_exists: bool = self.conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM sqlite_master \
             WHERE type = 'table' AND name = 'ecu_topology')",
            [],
            |row| row.get(0),
        )?;
        if table_exists {
            let sql = format!(
                "SELECT COUNT(*) FROM ecu_topology WHERE {}",
                brand_in_clause(&filter)
            );
            let mut stmt = self.conn.prepare_cached(&sql)?;
            let count: i64 = stmt.query_row(
                rusqlite::params_from_iter(brand_params(&filter)),
                |row| row.get(0),
            )?;
            counts.topology_count = to_u64(count, "ecu_topology")?;
        }
        Ok(counts)
    }

    fn brand_count(&self, table: &str, filter: &BrandFilter) -> Result<u64> {
        let mut where_clause = brand_in_clause(filter);
        if let Some(synth) = self.synthetic_filter_sql(table, table)? {
            where_clause.push_str(" AND ");
            where_clause.push_str(&synth);
        }
        let sql = format!("SELECT COUNT(*) FROM {table} WHERE {where_clause}");
        let mut stmt = self.conn.prepare_cached(&sql)?;
        let count: i64 = stmt.query_row(
            rusqlite::params_from_iter(brand_params(filter)),
            |row| row.get(0),
        )?;
        to_u64(count, table)
    }

    fn summary_hits(
        &self,
        kind: &str,
        sql: &str,
        filter: &BrandFilter,
    ) -> Result<Vec<SearchHit>> {
        let mut stmt = self.conn.prepare_cached(sql)?;
        let mut params = brand_params(filter);
        params.push(rusqlite::types::Value::Text(filter.primary.clone()));
        let mut rows = stmt.query(rusqlite::params_from_iter(params))?;
        let mut out = Vec::new();
        while let Some(row) = rows.next()? {
            let identifier: String = row.get(0)?;
            let title: String = row.get(1)?;
            let description: String = row.get(2)?;
            let brand: String = row.get(3)?;
            let source: String = row.get(4)?;
            let confidence: String = row.get(5)?;
            let vehicle_verified = read_vehicle_verified(row, 6)?;
            out.push(SearchHit {
                kind: kind.to_string(),
                identifier,
                title,
                description,
                brand,
                source,
                confidence,
                vehicle_verified,
                verification: None,
            });
        }
        self.apply_search_verification(&mut out)?;
        Ok(out)
    }
}

/// Default database path resolution: `OPENLAUNCH_UNIFIED_DB` if it points to
/// an existing file, then `data/openlaunch_unified.sqlite` relative to the
/// current directory and `../../data/openlaunch_unified.sqlite` (crate tests
/// run from `crates/openlaunch-core`). Returns `None` when no DB exists.
pub fn default_db_path() -> Option<PathBuf> {
    if let Some(value) = std::env::var_os("OPENLAUNCH_UNIFIED_DB") {
        let path = PathBuf::from(value);
        if path.is_file() {
            return Some(path);
        }
    }
    for candidate in [
        "data/openlaunch_unified.sqlite",
        "../../data/openlaunch_unified.sqlite",
    ] {
        let path = PathBuf::from(candidate);
        if path.is_file() {
            return Some(path);
        }
    }
    None
}

/// Convenience wrapper around [`UnifiedDb::check_data_freshness`] that opens
/// the default unified DB. Returns a clean [`Error::Io`] when no database is
/// present (`OPENLAUNCH_UNIFIED_DB` unset and no `data/openlaunch_unified.sqlite`).
pub fn check_data_freshness(data_dir: &Path) -> Result<DataFreshness> {
    let db_path = default_db_path().ok_or_else(|| {
        Error::Io(format!(
            "unified SQLite database not found (set OPENLAUNCH_UNIFIED_DB or place \
             data/openlaunch_unified.sqlite); cannot check freshness of {}",
            data_dir.display()
        ))
    })?;
    let db = UnifiedDb::open_read_only(&db_path)?;
    db.check_data_freshness(data_dir)
}

#[derive(Clone, Debug)]
struct OverlayProof {
    kind: String,
    identifier_norm: String,
    brand: String,
    evidence: VerificationEvidence,
}

fn normalize_overlay_kind(raw: &str) -> String {
    match raw.trim().to_ascii_lowercase().as_str() {
        "did" | "dids" | "pid" | "pids" | "dids_pids" => "did".to_string(),
        "dtc" | "dtcs" => "dtc".to_string(),
        "ecu" | "ecus" => "ecu".to_string(),
        "topology" | "ecu_topology" | "topologies" => "topology".to_string(),
        other => other.to_string(),
    }
}

fn normalize_overlay_identifier(raw: &str) -> String {
    let cleaned: String = raw
        .trim()
        .chars()
        .filter(|ch| !ch.is_whitespace() && !matches!(ch, ':' | '-' | '_'))
        .collect::<String>()
        .to_ascii_uppercase();
    cleaned
        .strip_prefix("0X")
        .unwrap_or(&cleaned)
        .to_string()
}

fn overlay_identifier_match(kind: &str, overlay_ident: &str, query_ident: &str) -> bool {
    if overlay_ident.is_empty() || query_ident.is_empty() {
        return false;
    }
    if overlay_ident == query_ident {
        return true;
    }
    // SAE/J2012 base DTC (5 chars) is a prefix of the UDS 7-char code with
    // failure-type byte; allow matching either representation.
    kind == "dtc"
        && ((overlay_ident.len() == 5 && query_ident.starts_with(overlay_ident))
            || (query_ident.len() == 5 && overlay_ident.starts_with(query_ident)))
}

fn overlay_brand_compatible(overlay_brand: &str, row_brand: &str) -> bool {
    let row = row_brand.trim();
    if row.is_empty() || row.eq_ignore_ascii_case("generic") {
        return true;
    }
    let overlay = overlay_brand.trim();
    if overlay.is_empty() {
        return false;
    }
    if overlay.eq_ignore_ascii_case("generic") {
        return true;
    }
    if let Some(filter) = brand_filter_from(overlay) {
        if filter.matches(row) {
            return true;
        }
    }
    normalize_brand_alias(overlay) == normalize_brand_alias(row)
}

fn find_overlay_proof<'a>(
    proofs: &'a [OverlayProof],
    kinds: &[&str],
    identifier: &str,
    brand: &str,
) -> Option<&'a VerificationEvidence> {
    let query = normalize_overlay_identifier(identifier);
    for proof in proofs {
        if !kinds.iter().any(|kind| *kind == proof.kind) {
            continue;
        }
        if !overlay_brand_compatible(&proof.brand, brand) {
            continue;
        }
        if overlay_identifier_match(&proof.kind, &proof.identifier_norm, &query) {
            return Some(&proof.evidence);
        }
    }
    None
}

fn find_topology_proof<'a>(
    proofs: &'a [OverlayProof],
    row: &EcuTopologyRow,
) -> Option<&'a VerificationEvidence> {
    let candidates = [
        normalize_overlay_identifier(&row.ecu_name),
        normalize_overlay_identifier(&format!("{:X}:{:X}", row.tx_id, row.rx_id)),
        normalize_overlay_identifier(&format!("{:X}-{:X}", row.tx_id, row.rx_id)),
        normalize_overlay_identifier(&format!("0x{:X}:0x{:X}", row.tx_id, row.rx_id)),
        normalize_overlay_identifier(&format!("{:X}", row.tx_id)),
        normalize_overlay_identifier(&format!("{:X}", row.rx_id)),
    ];
    for proof in proofs {
        if !matches!(proof.kind.as_str(), "topology" | "ecu") {
            continue;
        }
        if !overlay_brand_compatible(&proof.brand, &row.brand) {
            continue;
        }
        if candidates
            .iter()
            .any(|candidate| overlay_identifier_match(&proof.kind, &proof.identifier_norm, candidate))
        {
            return Some(&proof.evidence);
        }
    }
    None
}

/// Resolve a readable runtime verified overlay: `OPENLAUNCH_VERIFIED_OVERLAY`
/// when it points to an existing file, otherwise the existing sibling
/// `verified_overlay.sqlite` next to the unified DB. Never creates a file.
pub fn default_verified_overlay_path(db_path: &Path) -> Option<PathBuf> {
    if let Some(value) = std::env::var_os(VERIFIED_OVERLAY_ENV) {
        if !value.is_empty() {
            let path = PathBuf::from(value);
            if path.is_file() {
                return Some(path);
            }
        }
    }
    let parent = db_path.parent()?;
    let candidate = parent.join(VERIFIED_OVERLAY_FILENAME);
    if candidate.is_file() {
        Some(candidate)
    } else {
        None
    }
}

/// Resolve the write target for `verify-session --promote`:
/// `$OPENLAUNCH_VERIFIED_OVERLAY` when non-empty, else the sibling
/// `verified_overlay.sqlite` next to `db_path`, else `data/verified_overlay.sqlite`.
pub fn verified_overlay_write_path(db_path: Option<&Path>) -> PathBuf {
    if let Some(value) = std::env::var_os(VERIFIED_OVERLAY_ENV) {
        if !value.is_empty() {
            return PathBuf::from(value);
        }
    }
    if let Some(db_path) = db_path {
        if let Some(parent) = db_path.parent() {
            if !parent.as_os_str().is_empty() {
                return parent.join(VERIFIED_OVERLAY_FILENAME);
            }
        }
    }
    PathBuf::from("data").join(VERIFIED_OVERLAY_FILENAME)
}

/// Resolve the optional read-only BMW sidecar: `OPENLAUNCH_BMW_DB` when it
/// names an existing file, otherwise `<db_parent>/bmw/bmw-unified-db/bmw.sqlite`.
fn default_bmw_sqlite_path(db_path: &Path) -> Option<PathBuf> {
    if let Some(value) = std::env::var_os(BMW_DB_ENV) {
        let path = PathBuf::from(value);
        if path.is_file() {
            return Some(path);
        }
    }
    let parent = db_path.parent()?;
    let candidate = parent
        .join("bmw")
        .join("bmw-unified-db")
        .join("bmw.sqlite");
    if candidate.is_file() {
        Some(candidate)
    } else {
        None
    }
}

/// Build a SQLite URI that opens `path` strictly read-only (`mode=ro`).
fn sqlite_read_only_uri(path: &Path) -> String {
    let raw = path.to_string_lossy();
    let mut encoded = String::with_capacity(raw.len() + 16);
    for ch in raw.chars() {
        match ch {
            '%' => encoded.push_str("%25"),
            '?' => encoded.push_str("%3F"),
            '#' => encoded.push_str("%23"),
            ' ' => encoded.push_str("%20"),
            other => encoded.push(other),
        }
    }
    format!("file:{encoded}?mode=ro")
}

// ---------------------------------------------------------------------------
// Error conversion and row mapping
// ---------------------------------------------------------------------------

impl From<rusqlite::Error> for Error {
    fn from(err: rusqlite::Error) -> Self {
        Error::Protocol(format!("sqlite: {err}"))
    }
}

/// Read `vehicle_verified` and enforce the repository's hard invariant: every
/// unified DB row must be unverified (`0`). A non-zero value is reported as a
/// protocol error instead of silently returning a verified record.
fn read_vehicle_verified(row: &Row<'_>, index: usize) -> Result<bool> {
    let raw: i64 = row.get(index)?;
    if raw == 0 {
        Ok(false)
    } else {
        Err(Error::Protocol(format!(
            "unexpected vehicle_verified={raw} in unified DB; all records must stay unverified"
        )))
    }
}

fn to_u64(value: i64, label: &str) -> Result<u64> {
    u64::try_from(value)
        .map_err(|_| Error::Protocol(format!("negative count for {label}: {value}")))
}

fn map_union_hit(row: &Row<'_>) -> Result<SearchHit> {
    let kind: String = row.get(0)?;
    let identifier: String = row.get(1)?;
    let title: String = row.get(2)?;
    let description: String = row.get(3)?;
    let brand: String = row.get(4)?;
    let source: String = row.get(5)?;
    let confidence: String = row.get(6)?;
    let vehicle_verified = read_vehicle_verified(row, 7)?;
    Ok(SearchHit {
        kind,
        identifier,
        title,
        description,
        brand,
        source,
        confidence,
        vehicle_verified,
        verification: None,
    })
}

fn map_dtc_row(row: &Row<'_>) -> Result<DtcRow> {
    Ok(DtcRow {
        code: row.get(0)?,
        brand: row.get(1)?,
        title: row.get::<_, Option<String>>(2)?,
        title_tr: row.get::<_, Option<String>>(3)?,
        description: row.get::<_, Option<String>>(4)?,
        description_tr: row.get::<_, Option<String>>(5)?,
        source: row.get(6)?,
        confidence: row.get(7)?,
        vehicle_verified: read_vehicle_verified(row, 8)?,
        verification: None,
    })
}

fn map_proxi_row(row: &Row<'_>) -> Result<ProxiRow> {
    let byte_index = match row.get::<_, Option<i64>>(4)? {
        None => None,
        Some(value) => Some(u8::try_from(value).map_err(|_| {
            Error::Protocol(format!("byte_index out of 0..=255 range in proxi_coding: {value}"))
        })?),
    };
    Ok(ProxiRow {
        kind: row.get(0)?,
        identifier: row.get(1)?,
        brand: row.get(2)?,
        platform: row.get(3)?,
        byte_index,
        bit_mask: row.get::<_, Option<String>>(5)?,
        feature: row.get::<_, Option<String>>(6)?,
        values_json: row.get(7)?,
        notes: row.get::<_, Option<String>>(8)?,
        source: row.get(9)?,
        confidence: row.get(10)?,
        vehicle_verified: read_vehicle_verified(row, 11)?,
    })
}

fn map_live_did_row(row: &Row<'_>) -> Result<LiveDidRow> {
    Ok(LiveDidRow {
        kind: row.get(0)?,
        identifier: row.get(1)?,
        name: row.get(2)?,
        description: row.get(3)?,
        brand: row.get(4)?,
        header: row.get(5)?,
        ecu: row.get(6)?,
        unit: row.get(7)?,
        formula: row.get(8)?,
        min_value: row.get(9)?,
        max_value: row.get(10)?,
        extra: row.get(11)?,
        source: row.get(12)?,
        license: row.get(13)?,
        confidence: row.get(14)?,
        vehicle_verified: read_vehicle_verified(row, 15)?,
        verification: None,
    })
}

fn map_routine_row(row: &Row<'_>) -> Result<RoutineRow> {
    Ok(RoutineRow {
        kind: row.get(0)?,
        identifier: row.get(1)?,
        name: row.get::<_, Option<String>>(2)?,
        description: row.get::<_, Option<String>>(3)?,
        ecu: row.get::<_, Option<String>>(4)?,
        routine_id: row.get::<_, Option<String>>(5)?,
        options: row.get::<_, Option<String>>(6)?,
        procedure: row.get::<_, Option<String>>(7)?,
        brand: row.get(8)?,
        source: row.get(9)?,
        confidence: row.get(10)?,
        vehicle_verified: read_vehicle_verified(row, 11)?,
    })
}

fn map_seedkey_row(row: &Row<'_>) -> Result<SeedkeyRow> {
    Ok(SeedkeyRow {
        kind: row.get(0)?,
        identifier: row.get(1)?,
        name: row.get::<_, Option<String>>(2)?,
        provider: row.get(3)?,
        access_level: row.get::<_, Option<String>>(4)?,
        seed_length: row.get::<_, Option<i64>>(5)?,
        key_length: row.get::<_, Option<i64>>(6)?,
        brand: row.get(7)?,
        scope: row.get(8)?,
        keys_json: row.get(9)?,
        extra_json: row.get(10)?,
        source: row.get(11)?,
        confidence: row.get(12)?,
        vehicle_verified: read_vehicle_verified(row, 13)?,
    })
}

fn map_wmi_row(row: &Row<'_>) -> Result<WmiRow> {
    Ok(WmiRow {
        kind: row.get(0)?,
        code: row.get(1)?,
        name: row.get::<_, Option<String>>(2)?,
        scope: row.get(3)?,
        source: row.get(4)?,
        confidence: row.get(5)?,
        vehicle_verified: read_vehicle_verified(row, 6)?,
    })
}

// ---------------------------------------------------------------------------
// DID value decoding
// ---------------------------------------------------------------------------

fn did_unit_or_none(raw: Option<&str>) -> Option<String> {
    raw.map(str::trim)
        .filter(|unit| !unit.is_empty())
        .map(str::to_string)
}

fn format_did_number(value: f64) -> String {
    if value.is_finite() && value.fract() == 0.0 && value.abs() < 9_007_199_254_740_992.0 {
        format!("{}", value as i64)
    } else {
        format!("{value}")
    }
}

fn need_did_bytes<'a>(
    data: &'a [u8],
    n: usize,
    what: &str,
) -> std::result::Result<&'a [u8], String> {
    if data.len() >= n {
        Ok(&data[..n])
    } else {
        Err(format!(
            "formula {what} needs {n} data byte(s), got {}",
            data.len()
        ))
    }
}

fn decode_did_ascii(data: &[u8], length: Option<usize>) -> String {
    let slice = match length {
        Some(n) if n > 0 && n < data.len() => &data[..n],
        _ => data,
    };
    let mut out = String::new();
    for &byte in slice {
        if byte == 0 {
            break;
        }
        if (0x20..=0x7E).contains(&byte) {
            out.push(byte as char);
        } else if matches!(byte, b'\t' | b'\n' | b'\r') {
            out.push(' ');
        }
    }
    out.trim().to_string()
}

fn decode_did_typed_kind(
    kind: &str,
    data: &[u8],
    scale: f64,
    offset: f64,
    length: Option<usize>,
    unit: Option<String>,
) -> std::result::Result<(Option<f64>, String, Option<String>), String> {
    let kind = kind.trim().to_ascii_lowercase();
    let numeric = |raw: f64,
                   text: Option<String>,
                   unit: Option<String>|
     -> std::result::Result<(Option<f64>, String, Option<String>), String> {
        let value = raw * scale + offset;
        if !value.is_finite() {
            return Err("formula produced non-finite value".to_string());
        }
        let text = text.unwrap_or_else(|| format_did_number(value));
        Ok((Some(value), text, unit))
    };
    match kind.as_str() {
        "uint8" => {
            let bytes = need_did_bytes(data, 1, "uint8")?;
            numeric(f64::from(bytes[0]), None, unit)
        }
        "int8" => {
            let bytes = need_did_bytes(data, 1, "int8")?;
            numeric(f64::from(bytes[0] as i8), None, unit)
        }
        "uint16_be" => {
            let bytes = need_did_bytes(data, 2, "uint16_be")?;
            numeric(
                f64::from(u16::from_be_bytes([bytes[0], bytes[1]])),
                None,
                unit,
            )
        }
        "int16_be" => {
            let bytes = need_did_bytes(data, 2, "int16_be")?;
            numeric(
                f64::from(i16::from_be_bytes([bytes[0], bytes[1]])),
                None,
                unit,
            )
        }
        "uint32_be" => {
            let bytes = need_did_bytes(data, 4, "uint32_be")?;
            numeric(
                f64::from(u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])),
                None,
                unit,
            )
        }
        "int32_be" => {
            let bytes = need_did_bytes(data, 4, "int32_be")?;
            numeric(
                f64::from(i32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])),
                None,
                unit,
            )
        }
        "uint16_le" => {
            let bytes = need_did_bytes(data, 2, "uint16_le")?;
            numeric(
                f64::from(u16::from_le_bytes([bytes[0], bytes[1]])),
                None,
                unit,
            )
        }
        "int16_le" => {
            let bytes = need_did_bytes(data, 2, "int16_le")?;
            numeric(
                f64::from(i16::from_le_bytes([bytes[0], bytes[1]])),
                None,
                unit,
            )
        }
        "uint32_le" => {
            let bytes = need_did_bytes(data, 4, "uint32_le")?;
            numeric(
                f64::from(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])),
                None,
                unit,
            )
        }
        "int32_le" => {
            let bytes = need_did_bytes(data, 4, "int32_le")?;
            numeric(
                f64::from(i32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])),
                None,
                unit,
            )
        }
        "bool" => {
            let bytes = need_did_bytes(data, 1, "bool")?;
            let flag = bytes[0] != 0;
            let text = if flag { "true" } else { "false" }.to_string();
            numeric(if flag { 1.0 } else { 0.0 }, Some(text), unit)
        }
        "enum" => {
            let bytes = need_did_bytes(data, 1, "enum")?;
            numeric(f64::from(bytes[0]), None, unit)
        }
        "bytes" | "hex" => Ok((None, did_hex(data), unit)),
        "ascii" => Ok((None, decode_did_ascii(data, length), unit)),
        other => Err(format!("unsupported formula kind '{other}'")),
    }
}

fn did_hex(data: &[u8]) -> String {
    data.iter().map(|b| format!("{b:02X}")).collect()
}

fn is_did_literal_kind(formula: &str) -> bool {
    matches!(
        formula,
        "uint8"
            | "int8"
            | "uint16_be"
            | "int16_be"
            | "uint32_be"
            | "int32_be"
            | "uint16_le"
            | "int16_le"
            | "uint32_le"
            | "int32_le"
            | "bool"
            | "enum"
            | "bytes"
            | "hex"
            | "ascii"
    )
}

fn did_json_number_field(
    object: &Json,
    key: &str,
) -> std::result::Result<Option<f64>, String> {
    let Some(value) = object.get(key) else {
        return Ok(None);
    };
    match value {
        Json::Number(number) if number.is_finite() => Ok(Some(*number)),
        Json::Number(_) => Err(format!("non-finite {key} in formula JSON")),
        Json::String(raw) => {
            let expr = raw.trim();
            if expr.is_empty() {
                return Ok(None);
            }
            let equation = crate::equation::Equation::parse(expr)
                .map_err(|err| format!("bad {key} '{expr}' in formula JSON: {err}"))?;
            let number = equation
                .eval(&[])
                .map_err(|err| format!("bad {key} '{expr}' in formula JSON: {err}"))?;
            if number.is_finite() {
                Ok(Some(number))
            } else {
                Err(format!("non-finite {key} in formula JSON"))
            }
        }
        _ => Err(format!("bad {key} type in formula JSON")),
    }
}

fn decode_did_json_formula(
    data: &[u8],
    formula: &str,
    base_unit: Option<String>,
) -> std::result::Result<(Option<f64>, String, Option<String>), String> {
    let parsed = crate::json::parse(formula)
        .map_err(|err| format!("invalid formula JSON: {err}"))?;
    if parsed.as_object().is_none() {
        return Err("formula JSON is not an object".to_string());
    }
    let kind = parsed
        .get("kind")
        .and_then(Json::as_str)
        .map(str::trim)
        .filter(|kind| !kind.is_empty())
        .ok_or_else(|| "formula JSON missing kind".to_string())?;
    let scale = did_json_number_field(&parsed, "scale")?.unwrap_or(1.0);
    let offset = did_json_number_field(&parsed, "offset")?.unwrap_or(0.0);
    let length = parsed
        .get("length")
        .or_else(|| parsed.get("length_bytes"))
        .and_then(|value| match value {
            Json::Number(n) if n.is_finite() && *n >= 0.0 && n.fract() == 0.0 => {
                Some(*n as usize)
            }
            Json::String(text) => text.trim().parse::<usize>().ok(),
            _ => None,
        });
    let unit = base_unit.or_else(|| {
        parsed
            .get("unit")
            .and_then(Json::as_str)
            .map(str::trim)
            .filter(|unit| !unit.is_empty())
            .map(str::to_string)
    });
    decode_did_typed_kind(kind, data, scale, offset, length, unit)
}

fn decode_did_key_value_formula(
    data: &[u8],
    formula: &str,
    base_unit: Option<String>,
) -> std::result::Result<(Option<f64>, String, Option<String>), String> {
    let mut scale_expr = "1".to_string();
    let mut offset_expr = "0".to_string();
    let mut unit = base_unit;
    for part in formula.split(';') {
        let Some((key, value)) = part.split_once('=') else {
            continue;
        };
        let key = key.trim().to_ascii_lowercase();
        let value = value.trim();
        match key.as_str() {
            "scale" => scale_expr = value.to_string(),
            "offset" => offset_expr = value.to_string(),
            "unit" => {
                let trimmed = value.trim_matches('"');
                if unit.is_none() && !trimmed.is_empty() {
                    unit = Some(trimmed.to_string());
                }
            }
            _ => {}
        }
    }
    let eval_const = |expr: &str, what: &str| -> std::result::Result<f64, String> {
        let equation = crate::equation::Equation::parse(expr)
            .map_err(|err| format!("bad {what} '{expr}': {err}"))?;
        let number = equation
            .eval(&[])
            .map_err(|err| format!("bad {what} '{expr}': {err}"))?;
        if number.is_finite() {
            Ok(number)
        } else {
            Err(format!("non-finite {what}"))
        }
    };
    let scale = eval_const(&scale_expr, "scale")?;
    let offset = eval_const(&offset_expr, "offset")?;
    let raw = match data.len() {
        0 => return Err("formula needs at least 1 data byte".to_string()),
        1 => f64::from(data[0]),
        _ => f64::from(u16::from_be_bytes([data[0], data[1]])),
    };
    let value = raw * scale + offset;
    if !value.is_finite() {
        return Err("formula produced non-finite value".to_string());
    }
    Ok((Some(value), format_did_number(value), unit))
}

fn raw_be_did_value(data: &[u8]) -> f64 {
    let mut value: u32 = 0;
    for byte in data.iter().take(4) {
        value = (value << 8) | u32::from(*byte);
    }
    f64::from(value)
}

fn is_did_raw_boundary(byte: Option<u8>) -> bool {
    !matches!(byte, Some(b) if b.is_ascii_alphanumeric() || b == b'_')
}

fn did_raw_word_ranges(expr: &str) -> Vec<(usize, usize)> {
    let bytes = expr.as_bytes();
    let mut ranges = Vec::new();
    let mut index = 0usize;
    while index + 3 <= bytes.len() {
        if bytes[index].eq_ignore_ascii_case(&b'r')
            && bytes[index + 1].eq_ignore_ascii_case(&b'a')
            && bytes[index + 2].eq_ignore_ascii_case(&b'w')
            && is_did_raw_boundary(index.checked_sub(1).map(|i| bytes[i]))
            && is_did_raw_boundary(bytes.get(index + 3).copied())
        {
            ranges.push((index, index + 3));
            index += 3;
        } else {
            index += 1;
        }
    }
    ranges
}

fn replace_did_raw_word(expr: &str, raw: f64) -> String {
    let ranges = did_raw_word_ranges(expr);
    if ranges.is_empty() {
        return expr.to_string();
    }
    let raw_text = format_did_number(raw);
    let mut out = String::with_capacity(expr.len() + raw_text.len());
    let mut last = 0usize;
    for (start, end) in ranges {
        out.push_str(&expr[last..start]);
        out.push_str(&raw_text);
        last = end;
    }
    out.push_str(&expr[last..]);
    out
}

fn did_eval_error(data: &[u8], unit: Option<String>, message: String) -> DidDecodedValue {
    DidDecodedValue {
        value: None,
        text: did_hex(data),
        unit,
        formula_error: Some(message),
    }
}

fn decode_did_raw_expression(
    formula: &str,
    data: &[u8],
    base_unit: Option<String>,
) -> DidDecodedValue {
    let raw = raw_be_did_value(data);
    let expr = replace_did_raw_word(formula, raw);
    let bytes = &data[..data.len().min(4)];
    match crate::equation::Equation::parse(&expr).and_then(|eq| eq.eval(bytes)) {
        Ok(value) if value.is_finite() => DidDecodedValue {
            value: Some(value),
            text: format_did_number(value),
            unit: base_unit,
            formula_error: None,
        },
        Ok(value) => did_eval_error(
            data,
            base_unit,
            format!("formula produced non-finite value {value}"),
        ),
        Err(err) => did_eval_error(data, base_unit, err.to_string()),
    }
}

fn decode_did_torque_formula(
    formula: &str,
    data: &[u8],
    base_unit: Option<String>,
) -> DidDecodedValue {
    let bytes = &data[..data.len().min(4)];
    match crate::equation::Equation::parse(formula).and_then(|eq| eq.eval(bytes)) {
        Ok(value) if value.is_finite() => DidDecodedValue {
            value: Some(value),
            text: format_did_number(value),
            unit: base_unit,
            formula_error: None,
        },
        Ok(value) => did_eval_error(
            data,
            base_unit,
            format!("formula produced non-finite value {value}"),
        ),
        Err(err) => did_eval_error(data, base_unit, err.to_string()),
    }
}

fn decode_did_empty_formula(data: &[u8], unit: Option<String>) -> DidDecodedValue {
    if data.is_empty() {
        return DidDecodedValue {
            value: None,
            text: String::new(),
            unit,
            formula_error: None,
        };
    }
    let printable = data
        .iter()
        .filter(|&&byte| {
            byte == b'\t'
                || byte == b'\n'
                || byte == b'\r'
                || (0x20..=0x7E).contains(&byte)
        })
        .count();
    if printable * 100 >= data.len() * 70 {
        let mut text = String::new();
        for &byte in data {
            if byte == 0 {
                break;
            }
            if (0x20..=0x7E).contains(&byte) {
                text.push(byte as char);
            } else if matches!(byte, b'\t' | b'\n' | b'\r') {
                text.push(' ');
            }
        }
        return DidDecodedValue {
            value: None,
            text: text.trim().to_string(),
            unit,
            formula_error: None,
        };
    }
    DidDecodedValue {
        value: None,
        text: did_hex(data),
        unit,
        formula_error: None,
    }
}

/// Decode raw DID record bytes using the unified-DB formula styles:
///
/// * JSON descriptors such as `{"kind":"uint16_be","scale":0.1,"unit":"bar"}`
/// * key/value descriptors such as `service=0x22; scale=0.1; offset=0`
/// * Torque-style expressions over bytes `A`..`D` (`((A*256)+B)/4`) and
///   `raw`-word expressions (`(raw * .1) + 0`) via [`crate::equation::Equation`]
/// * bare kind literals (`uint16_be`, `ascii`, ...)
/// * raw hex (or printable ASCII) fallback when no formula is present.
///
/// Formula errors never panic: they return `value = None`, the raw hex text
/// and a `formula_error` message.
pub fn decode_did_value(
    data: &[u8],
    formula: Option<&str>,
    row_unit: Option<&str>,
) -> DidDecodedValue {
    let base_unit = did_unit_or_none(row_unit);
    let formula_trimmed = formula.map(str::trim).unwrap_or("");
    if formula_trimmed.is_empty() {
        return decode_did_empty_formula(data, base_unit);
    }
    if formula_trimmed.starts_with('{') {
        return match decode_did_json_formula(data, formula_trimmed, base_unit.clone()) {
            Ok((value, text, unit)) => DidDecodedValue {
                value,
                text,
                unit,
                formula_error: None,
            },
            Err(err) => did_eval_error(data, base_unit, err),
        };
    }
    let lowered = formula_trimmed.to_ascii_lowercase();
    if lowered.contains('=')
        && (lowered.contains("scale=")
            || lowered.contains("offset=")
            || lowered.contains("service="))
    {
        return match decode_did_key_value_formula(data, formula_trimmed, base_unit.clone()) {
            Ok((value, text, unit)) => DidDecodedValue {
                value,
                text,
                unit,
                formula_error: None,
            },
            Err(err) => did_eval_error(data, base_unit, err),
        };
    }
    if is_did_literal_kind(&lowered) {
        return match decode_did_typed_kind(&lowered, data, 1.0, 0.0, None, base_unit.clone()) {
            Ok((value, text, unit)) => DidDecodedValue {
                value,
                text,
                unit,
                formula_error: None,
            },
            Err(err) => did_eval_error(data, base_unit, err),
        };
    }
    if !did_raw_word_ranges(formula_trimmed).is_empty() {
        return decode_did_raw_expression(formula_trimmed, data, base_unit);
    }
    decode_did_torque_formula(formula_trimmed, data, base_unit)
}

// ---------------------------------------------------------------------------
// Query / JSON helpers
// ---------------------------------------------------------------------------

fn system_time_to_ns(time: SystemTime) -> i64 {
    match time.duration_since(UNIX_EPOCH) {
        Ok(duration) => i64::try_from(duration.as_nanos()).unwrap_or(i64::MAX),
        Err(_) => 0,
    }
}

fn metadata_mtime_ns(metadata: &fs::Metadata) -> i64 {
    metadata
        .modified()
        .map(system_time_to_ns)
        .unwrap_or(0)
}

/// Mirror `tools/data_inventory.py::discover_dataset_dirs`, tracking an
/// approximate latest mtime per dataset key using directory metadata only for
/// depth-2 datasets (direct file metadata for top-level/`(root)` datasets).
fn discover_disk_datasets(data_dir: &Path) -> BTreeMap<String, i64> {
    let mut keys: BTreeMap<String, i64> = BTreeMap::new();
    let root = fs::canonicalize(data_dir).unwrap_or_else(|_| data_dir.to_path_buf());
    let Ok(root_entries) = fs::read_dir(&root) else {
        return keys;
    };
    let mut has_root_files = false;
    let mut root_direct_max = 0i64;
    let mut top_dirs: Vec<(String, PathBuf)> = Vec::new();
    for entry in root_entries.flatten() {
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        let name = entry.file_name().to_string_lossy().into_owned();
        if file_type.is_dir() {
            top_dirs.push((name, entry.path()));
        } else if file_type.is_file() || file_type.is_symlink() {
            has_root_files = true;
            // The generated unified DB (and WAL/SHM sidecars) is rebuilt by
            // data-sync itself; it must not look like a modified `(root)` file.
            let generated_db = name == "openlaunch_unified.sqlite"
                || name.starts_with("openlaunch_unified.sqlite-");
            if !generated_db {
                if let Ok(metadata) = entry.metadata() {
                    root_direct_max = root_direct_max.max(metadata_mtime_ns(&metadata));
                }
            }
        }
    }
    top_dirs.sort_by(|a, b| a.0.cmp(&b.0));
    for (top_name, top_path) in top_dirs {
        let mut has_subdirs = false;
        let mut has_direct_files = false;
        let mut direct_latest = 0i64;
        if let Ok(children) = fs::read_dir(&top_path) {
            for child in children.flatten() {
                let Ok(file_type) = child.file_type() else {
                    continue;
                };
                if file_type.is_dir() {
                    has_subdirs = true;
                    let child_name = child.file_name().to_string_lossy().into_owned();
                    let child_mtime = child
                        .metadata()
                        .map(|metadata| metadata_mtime_ns(&metadata))
                        .unwrap_or(0);
                    keys.insert(format!("{top_name}/{child_name}"), child_mtime);
                } else if file_type.is_file() || file_type.is_symlink() {
                    has_direct_files = true;
                    if let Ok(metadata) = child.metadata() {
                        direct_latest = direct_latest.max(metadata_mtime_ns(&metadata));
                    }
                }
            }
        }
        if has_direct_files || !has_subdirs {
            let top_mtime = fs::symlink_metadata(&top_path)
                .map(|metadata| metadata_mtime_ns(&metadata))
                .unwrap_or(0);
            let value = if has_direct_files {
                direct_latest.max(top_mtime)
            } else {
                top_mtime
            };
            keys.insert(top_name, value);
        }
    }
    if has_root_files {
        keys.insert("(root)".to_string(), root_direct_max);
    }
    keys
}

/// Structured data extensions covered by the WP22-B file-level ledger gate
/// (must match `tools/build_unified_sqlite.py::STRUCTURED_EXTENSIONS`).
const STRUCTURED_FILE_EXTS: [&str; 13] = [
    "dbc", "csv", "tsv", "json", "xml", "xlsx", "lbl", "xpl", "cbf", "odx", "pdx", "sqlite",
    "sql",
];

fn is_structured_file_name(name: &str) -> bool {
    if name.starts_with(".openlaunch_unified.sqlite.tmp") {
        return false;
    }
    let Some((stem, ext)) = name.rsplit_once('.') else {
        return false;
    };
    if stem.is_empty() && name.starts_with('.') && name.matches('.').count() == 1 {
        return false;
    }
    let lower = ext.to_ascii_lowercase();
    STRUCTURED_FILE_EXTS.contains(&lower.as_str())
}

fn scan_structured_rel_paths(data_dir: &Path) -> Vec<String> {
    fn walk(base: &Path, dir: &Path, out: &mut Vec<String>) {
        let Ok(entries) = fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let Ok(file_type) = entry.file_type() else {
                continue;
            };
            if file_type.is_symlink() {
                continue;
            }
            let path = entry.path();
            if file_type.is_dir() {
                let name = entry.file_name();
                if name == ".git" {
                    continue;
                }
                walk(base, &path, out);
            } else if file_type.is_file() {
                let name_os = entry.file_name();
                let name = name_os.to_string_lossy();
                if name.starts_with(".openlaunch_unified.sqlite.tmp") {
                    continue;
                }
                if dir == base && name == "openlaunch_unified.sqlite" {
                    continue;
                }
                if !is_structured_file_name(&name) {
                    continue;
                }
                if let Ok(rel) = path.strip_prefix(base) {
                    let rel_s = rel.to_string_lossy().replace('\\', "/");
                    out.push(format!("data/{rel_s}"));
                }
            }
        }
    }
    let mut out = Vec::new();
    walk(data_dir, data_dir, &mut out);
    out.sort();
    out
}

fn normalize_brand(raw: &str) -> String {
    raw.trim().to_lowercase()
}

/// Lowercase brand key with hyphens/underscores converted to spaces and
/// whitespace collapsed: `"  Mercedes-Benz "` -> `"mercedes benz"`.
fn normalize_brand_key(raw: &str) -> String {
    let lowered: String = raw
        .trim()
        .to_lowercase()
        .chars()
        .map(|ch| if matches!(ch, '-' | '_') { ' ' } else { ch })
        .collect();
    lowered.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Separator-free brand key: `"alfa romeo"`/`"alfa-romeo"` -> `"alfaromeo"`.
fn compact_brand_key(raw: &str) -> String {
    normalize_brand_key(raw).replace(' ', "")
}

/// Canonical brand name used to compare unified hit brands and filters,
/// applying the alias table on both sides. Whitespace/hyphens/underscores are
/// removed so `alfa romeo` / `alfa-romeo` -> `alfaromeo` and
/// `land rover` / `land-rover` -> `landrover`.
fn normalize_brand_alias(raw: &str) -> String {
    let compact = compact_brand_key(raw);
    match compact.as_str() {
        "" => String::new(),
        "vw" | "vws" | "vag" => "volkswagen".to_string(),
        "merc" | "mercedes" | "mercedesbenz" | "mb" => "mercedes".to_string(),
        "alfa" | "alfaromeo" => "alfaromeo".to_string(),
        "bimmer" => "bmw".to_string(),
        "chevy" => "chevrolet".to_string(),
        "vauxhall" => "opel".to_string(),
        "landrover" => "landrover".to_string(),
        _ => compact,
    }
}

// Group brand filters. `->` groups expand only from the group keyword;
// listed member brands keep exact single-brand filtering. `<->` groups
// (`opel`/`gm`/`vauxhall`, `mercedes`/`mb` + aliases) expand from every
// member in the group so all directions return the whole group.
const BRAND_GROUP_VAG: &[&str] = &[
    "volkswagen",
    "audi",
    "skoda",
    "seat",
    "cupra",
    "porsche",
];
const BRAND_GROUP_OPEL: &[&str] = &["opel", "gm", "vauxhall"];
const BRAND_GROUP_FIAT: &[&str] = &["fiat", "alfaromeo", "alfa", "lancia", "stellantis"];
const BRAND_GROUP_PSA: &[&str] = &["peugeot", "citroen", "ds", "psa"];
const BRAND_GROUP_MB: &[&str] = &["mercedes", "mb"];
const BRAND_GROUP_RENAULT: &[&str] = &["renault", "dacia"];

/// Compact normalized filter key -> canonical unified-DB brand members.
fn brand_group_members(compact_key: &str) -> Option<&'static [&'static str]> {
    match compact_key {
        "vag" => Some(BRAND_GROUP_VAG),
        "opel" | "gm" | "vauxhall" => Some(BRAND_GROUP_OPEL),
        "fiat" => Some(BRAND_GROUP_FIAT),
        "psa" => Some(BRAND_GROUP_PSA),
        "mb" | "mercedes" | "mercedesbenz" | "merc" => Some(BRAND_GROUP_MB),
        "renault" => Some(BRAND_GROUP_RENAULT),
        _ => None,
    }
}

/// Alias spellings that normalize into a canonical brand. Used to build the
/// SQL `brand IN (...)` list so rows stored under alias brand strings (e.g.
/// `vag`, `mb`, `alfa`, `vauxhall`) still match their canonical/group filter.
const BRAND_ALIASES: &[(&str, &str)] = &[
    ("vw", "volkswagen"),
    ("vws", "volkswagen"),
    ("vag", "volkswagen"),
    ("volkswagen", "volkswagen"),
    ("merc", "mercedes"),
    ("mercedes", "mercedes"),
    ("mercedes-benz", "mercedes"),
    ("mercedes_benz", "mercedes"),
    ("mercedesbenz", "mercedes"),
    ("mercedes benz", "mercedes"),
    ("mb", "mercedes"),
    ("alfa", "alfaromeo"),
    ("alfaromeo", "alfaromeo"),
    ("alfa-romeo", "alfaromeo"),
    ("alfa_romeo", "alfaromeo"),
    ("alfa romeo", "alfaromeo"),
    ("bimmer", "bmw"),
    ("bmw", "bmw"),
    ("chevy", "chevrolet"),
    ("chevrolet", "chevrolet"),
    ("vauxhall", "opel"),
    ("opel", "opel"),
    ("gm", "gm"),
    ("land rover", "landrover"),
    ("land-rover", "landrover"),
    ("land_rover", "landrover"),
    ("landrover", "landrover"),
];

/// Expanded brand filter for unified queries.
#[derive(Debug, Clone, PartialEq, Eq)]
struct BrandFilter {
    /// Primary canonical brand (used to prioritize exact-brand rows in
    /// deterministic summaries/lookups); e.g. `vag` -> `volkswagen`.
    primary: String,
    /// Canonical normalized brands used to match hit brands.
    normalized: BTreeSet<String>,
    /// Raw brand spellings (canonical + stored aliases) for SQL `IN`.
    sql_values: BTreeSet<String>,
}

impl BrandFilter {
    fn matches(&self, hit_brand: &str) -> bool {
        self.normalized.contains(&normalize_brand_alias(hit_brand))
    }

    fn includes_bmw(&self) -> bool {
        self.normalized.contains("bmw")
    }
}

/// Expand a raw brand filter into group/alias canonical brands plus the raw
/// DB brand spellings needed for SQL filters. Returns `None` for blank input.
fn brand_filter_from(raw: &str) -> Option<BrandFilter> {
    let compact = compact_brand_key(raw);
    if compact.is_empty() {
        return None;
    }
    let primary = normalize_brand_alias(raw);
    let members: Vec<String> = match brand_group_members(&compact) {
        Some(group) => group.iter().map(|member| (*member).to_string()).collect(),
        None => vec![primary.clone()],
    };
    let mut normalized = BTreeSet::new();
    let mut sql_values = BTreeSet::new();
    for member in &members {
        let canonical = normalize_brand_alias(member);
        if !canonical.is_empty() {
            normalized.insert(canonical);
        }
        sql_values.insert(member.clone());
        let compact_member = compact_brand_key(member);
        if !compact_member.is_empty() {
            sql_values.insert(compact_member);
        }
    }
    for (alias, canonical) in BRAND_ALIASES {
        if normalized.contains(*canonical) {
            sql_values.insert((*alias).to_string());
            let compact_alias = compact_brand_key(alias);
            if !compact_alias.is_empty() {
                sql_values.insert(compact_alias);
            }
        }
    }
    for canonical in &normalized {
        sql_values.insert(canonical.clone());
    }
    if !primary.is_empty() {
        normalized.insert(primary.clone());
    }
    Some(BrandFilter {
        primary,
        normalized,
        sql_values,
    })
}

fn brand_in_clause(filter: &BrandFilter) -> String {
    let placeholders = vec!["?"; filter.sql_values.len()].join(",");
    format!("brand IN ({placeholders})")
}

fn brand_params(filter: &BrandFilter) -> Vec<rusqlite::types::Value> {
    filter
        .sql_values
        .iter()
        .map(|value| rusqlite::types::Value::Text(value.clone()))
        .collect()
}

#[derive(Debug, Clone)]
struct UnifiedKindFilter {
    include_main: bool,
    main_kind: Option<&'static str>,
    bmw_groups: Vec<&'static str>,
}

/// Translate a CLI/kind alias into the main table restriction and compatible
/// attached BMW groups. Returns `None` for unknown kind names.
fn parse_unified_kind_filter(kind_filter: Option<&str>) -> Option<UnifiedKindFilter> {
    let normalized = kind_filter
        .map(|raw| raw.trim().to_lowercase())
        .unwrap_or_default();
    let with_main = |main_kind: &'static str, bmw_groups: Vec<&'static str>| UnifiedKindFilter {
        include_main: true,
        main_kind: Some(main_kind),
        bmw_groups,
    };
    match normalized.as_str() {
        "" | "all" => Some(UnifiedKindFilter {
            include_main: true,
            main_kind: None,
            bmw_groups: BMW_GROUPS.to_vec(),
        }),
        "dtc" | "dtcs" | "bmw_dtc" => Some(with_main("dtcs", vec!["dtc"])),
        "did" | "dids" | "did_pid" | "dids_pids" | "pid" | "pids" | "bmw_did" => {
            Some(with_main("dids_pids", vec!["did"]))
        }
        "ecu" | "ecus" | "bmw_ecu" => Some(with_main("ecus", vec!["ecu"])),
        "coding" | "proxi" | "proxi_coding" | "bmw_coding" => {
            Some(with_main("proxi_coding", vec!["coding"]))
        }
        "can" | "can_message" | "can_messages" => Some(with_main("can_messages", Vec::new())),
        "manual" | "manuals" => Some(with_main("manuals", Vec::new())),
        "routine" | "routines" => Some(with_main("routines", Vec::new())),
        "seedkey" | "seedkeys" | "seedkey_refs" => Some(with_main("seedkey_refs", Vec::new())),
        "job" | "jobs" | "bmw_job" => Some(UnifiedKindFilter {
            include_main: false,
            main_kind: None,
            bmw_groups: vec!["job"],
        }),
        "measurement" | "measurements" | "bmw_measurement" => Some(UnifiedKindFilter {
            include_main: false,
            main_kind: None,
            bmw_groups: vec!["measurement"],
        }),
        "option" | "options" | "bmw_option" => Some(UnifiedKindFilter {
            include_main: false,
            main_kind: None,
            bmw_groups: vec!["option"],
        }),
        "translation" | "translations" | "bmw_translation" => Some(UnifiedKindFilter {
            include_main: false,
            main_kind: None,
            bmw_groups: vec!["translation"],
        }),
        "bmw" => Some(UnifiedKindFilter {
            include_main: false,
            main_kind: None,
            bmw_groups: BMW_GROUPS.to_vec(),
        }),
        _ => None,
    }
}

fn bmw_raw_kinds(group: &str) -> &'static [&'static str] {
    match group {
        "job" => &["job"],
        "coding" => &["coding", "coding_fsw", "fdl"],
        "ecu" => &["ecu"],
        "dtc" => &["dtc", "dtc_en", "generic_dtc"],
        "did" => &["std_did"],
        "measurement" => &["measurement", "obd_signal"],
        "option" => &["option"],
        "translation" => &["translation"],
        _ => &[],
    }
}

fn map_bmw_kind(raw: &str) -> String {
    match raw.trim() {
        "job" => "bmw_job".to_string(),
        "coding" | "coding_fsw" | "fdl" => "bmw_coding".to_string(),
        "ecu" => "bmw_ecu".to_string(),
        "dtc" | "dtc_en" | "generic_dtc" => "bmw_dtc".to_string(),
        "std_did" => "bmw_did".to_string(),
        "measurement" | "obd_signal" => "bmw_measurement".to_string(),
        "option" => "bmw_option".to_string(),
        "translation" => "bmw_translation".to_string(),
        "" => "bmw_unknown".to_string(),
        other => {
            let cleaned: String = other
                .chars()
                .map(|ch| {
                    if ch.is_ascii_alphanumeric() || ch == '_' {
                        ch
                    } else {
                        '_'
                    }
                })
                .collect();
            format!("bmw_{cleaned}")
        }
    }
}

fn map_bmw_hit(raw_kind: &str, key: &str, text: &str) -> SearchHit {
    let text = text.trim();
    let first_line = text.lines().next().unwrap_or("").trim();
    let title = if first_line.is_empty() {
        let key_trimmed = key.trim();
        if key_trimmed.is_empty() {
            "bmw".to_string()
        } else {
            key_trimmed.to_string()
        }
    } else {
        let mut truncated: String = first_line.chars().take(200).collect();
        if first_line.chars().count() > 200 {
            truncated.push('…');
        }
        truncated
    };
    SearchHit {
        kind: map_bmw_kind(raw_kind),
        identifier: key.trim().to_string(),
        title,
        description: text.to_string(),
        brand: "bmw".to_string(),
        source: BMW_SQLITE_SOURCE.to_string(),
        confidence: "imported_unverified".to_string(),
        vehicle_verified: false,
        verification: None,
    }
}

/// Parsed, injection-safe FTS5 query.
struct ParsedFtsQuery {
    match_expr: String,
    lower_tokens: Vec<String>,
    phrase: String,
}

/// Turn arbitrary text into a safe FTS5 MATCH expression: alphanumeric tokens
/// only, each wrapped in double quotes and combined with implicit AND.
/// Returns `None` for empty or punctuation-only input.
fn parse_fts_query(raw: &str) -> Option<ParsedFtsQuery> {
    const MAX_TOKENS: usize = 16;
    const MAX_TOKEN_CHARS: usize = 64;

    let mut tokens: Vec<String> = Vec::new();
    let mut current = String::new();
    let mut current_chars = 0usize;
    for ch in raw.chars() {
        if ch.is_alphanumeric() {
            if current_chars < MAX_TOKEN_CHARS {
                current.push(ch);
                current_chars += 1;
            }
        } else if !current.is_empty() {
            tokens.push(std::mem::take(&mut current));
            current_chars = 0;
            if tokens.len() == MAX_TOKENS {
                break;
            }
        }
    }
    if !current.is_empty() && tokens.len() < MAX_TOKENS {
        tokens.push(current);
    }
    if tokens.is_empty() {
        return None;
    }
    let mut match_expr = String::new();
    for (index, token) in tokens.iter().enumerate() {
        if index > 0 {
            match_expr.push(' ');
        }
        match_expr.push('"');
        match_expr.push_str(token);
        match_expr.push('"');
    }
    let lower_tokens: Vec<String> = tokens.iter().map(|t| t.to_lowercase()).collect();
    let phrase = lower_tokens.join(" ");
    Some(ParsedFtsQuery {
        match_expr,
        lower_tokens,
        phrase,
    })
}

fn relevance_score(hit: &SearchHit, query: &ParsedFtsQuery) -> i64 {
    let identifier = hit.identifier.to_lowercase();
    let title = hit.title.to_lowercase();
    let description = hit.description.to_lowercase();
    let brand = hit.brand.to_lowercase();
    let mut score = 0i64;
    if !query.phrase.is_empty() && identifier == query.phrase {
        score += 1_000;
    } else if !query.phrase.is_empty() && identifier.starts_with(&query.phrase) {
        score += 250;
    }
    for token in &query.lower_tokens {
        if identifier == *token {
            score += 300;
        }
        if title.contains(token.as_str()) {
            score += 40;
        }
        if identifier.contains(token.as_str()) {
            score += 20;
        }
        if brand == *token {
            score += 15;
        }
        if description.contains(token.as_str()) {
            score += 5;
        }
    }
    if !hit.title.is_empty() {
        score += 2;
    }
    score
}

fn kind_priority(kind: &str) -> u8 {
    match kind {
        "dtcs" => 0,
        "dids_pids" => 1,
        "proxi_coding" => 2,
        "ecus" => 3,
        "seedkey_refs" => 4,
        "manuals" => 5,
        "can_messages" => 6,
        _ => 7,
    }
}

fn escape_like(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for ch in value.chars() {
        if matches!(ch, '%' | '_' | '\\') {
            out.push('\\');
        }
        out.push(ch);
    }
    out
}

fn jstr(value: &str) -> Json {
    Json::String(value.to_string())
}

fn jopt(value: &Option<String>) -> Json {
    match value {
        Some(text) => Json::String(text.clone()),
        None => Json::Null,
    }
}

fn jnum_u64(value: u64) -> Json {
    Json::Number(value as f64)
}

fn jnum_i64(value: i64) -> Json {
    Json::Number(value as f64)
}

fn jopt_i64(value: Option<i64>) -> Json {
    value.map_or(Json::Null, jnum_i64)
}

fn jobj(entries: Vec<(&str, Json)>) -> Json {
    Json::Object(
        entries
            .into_iter()
            .map(|(key, value)| (key.to_string(), value))
            .collect(),
    )
}

/// Format a JSON value as compact text (std-only, no serde).
pub fn json_string(value: &Json) -> String {
    json::stringify(value)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transport::Error;
    use std::fs;
    use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

    fn real_db() -> Option<UnifiedDb> {
        let Some(path) = default_db_path() else {
            eprintln!("skip: data/openlaunch_unified.sqlite not present");
            return None;
        };
        match UnifiedDb::open_read_only(&path) {
            Ok(db) => Some(db),
            Err(err) => panic!("failed to open {}: {err}", path.display()),
        }
    }

    fn assert_valid_confidence(value: &str) -> bool {
        CONFIDENCE_TIERS.contains(&value)
    }

    fn assert_json_roundtrip(value: &Json) {
        let text = json::stringify(value);
        assert!(
            json::parse(&text).is_ok(),
            "invalid JSON produced: {text}"
        );
    }

    fn unique_temp_path(tag: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        std::env::temp_dir().join(format!(
            "openlaunch_unified_db_{tag}_{}_{nanos}.sqlite",
            std::process::id()
        ))
    }

    fn unique_temp_dir(tag: &str) -> PathBuf {
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let id = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        std::env::temp_dir().join(format!(
            "openlaunch_unified_db_{tag}_{}_{nanos}_{id}",
            std::process::id()
        ))
    }

    fn mini_fixture_path() -> PathBuf {
        PathBuf::from(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/unified_mini.sqlite"
        ))
    }

    fn copy_mini_fixture(tag: &str) -> PathBuf {
        let dst = unique_temp_path(tag);
        fs::copy(mini_fixture_path(), &dst).expect("copy mini fixture");
        dst
    }

    fn bool_field(value: &Json, key: &str) -> Option<bool> {
        match value.get(key) {
            Some(Json::Bool(flag)) => Some(*flag),
            _ => None,
        }
    }

    #[derive(Debug, Clone)]
    struct TestLedgerRow {
        dataset: String,
        status: String,
        ingestor: Option<String>,
        file_count: i64,
        total_bytes: i64,
        latest_mtime_ns: Option<i64>,
        sqlite_rows: i64,
        license: Option<String>,
        reason: Option<String>,
        synced_at: Option<String>,
    }

    impl TestLedgerRow {
        fn new(
            dataset: &str,
            status: &str,
            sqlite_rows: i64,
            latest_mtime_ns: Option<i64>,
            reason: Option<&str>,
        ) -> Self {
            TestLedgerRow {
                dataset: dataset.to_string(),
                status: status.to_string(),
                ingestor: None,
                file_count: 0,
                total_bytes: 0,
                latest_mtime_ns,
                sqlite_rows,
                license: None,
                reason: reason.map(str::to_string),
                synced_at: None,
            }
        }

        fn ingestor(mut self, value: &str) -> Self {
            self.ingestor = Some(value.to_string());
            self
        }

        fn files(mut self, count: i64, bytes: i64) -> Self {
            self.file_count = count;
            self.total_bytes = bytes;
            self
        }

        fn license(mut self, value: &str) -> Self {
            self.license = Some(value.to_string());
            self
        }

        fn synced(mut self, value: &str) -> Self {
            self.synced_at = Some(value.to_string());
            self
        }
    }

    fn install_ledger(db_path: &Path, rows: &[TestLedgerRow]) {
        let conn = rusqlite::Connection::open(db_path).expect("open temp fixture for ledger");
        conn.execute_batch(
            "DROP TABLE IF EXISTS dataset_ledger; \
             CREATE TABLE dataset_ledger (\
                dataset TEXT PRIMARY KEY, \
                status TEXT NOT NULL, \
                ingestor TEXT, \
                file_count INTEGER NOT NULL DEFAULT 0, \
                total_bytes INTEGER NOT NULL DEFAULT 0, \
                latest_mtime_ns INTEGER, \
                sqlite_rows INTEGER NOT NULL DEFAULT 0, \
                license TEXT, \
                reason TEXT, \
                synced_at TEXT\
             );",
        )
        .expect("create dataset_ledger");
        for row in rows {
            conn.execute(
                "INSERT INTO dataset_ledger(dataset, status, ingestor, file_count, total_bytes, \
                 latest_mtime_ns, sqlite_rows, license, reason, synced_at) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
                rusqlite::params![
                    row.dataset.as_str(),
                    row.status.as_str(),
                    row.ingestor.as_deref(),
                    row.file_count,
                    row.total_bytes,
                    row.latest_mtime_ns,
                    row.sqlite_rows,
                    row.license.as_deref(),
                    row.reason.as_deref(),
                    row.synced_at.as_deref(),
                ],
            )
            .expect("insert dataset_ledger row");
        }
    }

    fn install_reordered_ledger(db_path: &Path) {
        let conn = rusqlite::Connection::open(db_path).expect("open temp fixture for reordered ledger");
        conn.execute_batch(
            "DROP TABLE IF EXISTS dataset_ledger; \
             CREATE TABLE dataset_ledger (\
                status TEXT NOT NULL, \
                dataset TEXT PRIMARY KEY, \
                reason TEXT, \
                sqlite_rows INTEGER\
             ); \
             INSERT INTO dataset_ledger(status, dataset, reason, sqlite_rows) \
             VALUES ('NO_USABLE_DATA', 'legacy/set', 'old schema', 0);",
        )
        .expect("install reordered ledger");
    }

    fn install_file_ledger(db_path: &Path, rows: &[(&str, &str, i64)]) {
        let conn = rusqlite::Connection::open(db_path)
            .expect("open temp fixture for file_ledger");
        conn.execute_batch(
            "DROP TABLE IF EXISTS file_ledger; \
             CREATE TABLE file_ledger (\
                rel_path TEXT PRIMARY KEY, \
                dataset TEXT NOT NULL, \
                ext TEXT NOT NULL, \
                size_bytes INTEGER NOT NULL DEFAULT 0, \
                status TEXT NOT NULL, \
                sqlite_rows INTEGER NOT NULL DEFAULT 0, \
                ingestor TEXT, \
                reason TEXT NOT NULL DEFAULT '', \
                synced_at TEXT NOT NULL\
             );",
        )
        .expect("create file_ledger");
        for (rel, status, sqlite_rows) in rows {
            let ext = rel.rsplit_once('.').map(|(_, e)| e).unwrap_or("");
            let dataset = rel.split('/').skip(1).take(2).collect::<Vec<_>>().join("/");
            let reason = if *status == "INGESTED" { "" } else { "test reason" };
            conn.execute(
                "INSERT INTO file_ledger(rel_path, dataset, ext, size_bytes, status, \
                 sqlite_rows, ingestor, reason, synced_at) \
                 VALUES (?1, ?2, ?3, 10, ?4, ?5, 'test', ?6, '2026-12-27T00:00:00Z')",
                rusqlite::params![rel, dataset, ext, status, sqlite_rows, reason],
            )
            .expect("insert file_ledger row");
        }
    }

    #[test]
    fn default_path_is_readable_when_present() {
        if let Some(path) = default_db_path() {
            assert!(path.is_file(), "resolved path must exist: {}", path.display());
            let db = UnifiedDb::open_read_only(&path).expect("open default unified DB");
            let stats = db.stats().expect("stats");
            assert!(stats.total_rows >= 203_163);
        } else {
            eprintln!("skip: default unified DB not present");
        }
    }

    #[test]
    fn stats_real_counts_confidence_and_vehicle_verified_proof() {
        let Some(db) = real_db() else {
            return;
        };
        let stats = db.stats().expect("stats");
        let expected: [(&str, u64); 11] = [
            ("dtcs", 87_462),
            ("dids_pids", 83_989),
            ("proxi_coding", 3_627),
            ("ecus", 4_890),
            ("seedkey_refs", 2_828),
            ("routines", 5_486),
            ("can_messages", 3_102),
            ("manuals", 127),
            ("translations", 10_109),
            ("wmi", 913),
            ("sources", 630),
        ];
        assert_eq!(stats.tables.len(), expected.len());
        for (stat, (table, rows)) in stats.tables.iter().zip(expected) {
            assert_eq!(stat.table, table);
            assert!(
                stat.rows >= rows,
                "row count for {table}: {} below baseline {rows}",
                stat.rows
            );
            assert_eq!(stat.vehicle_verified_nonzero, 0, "verified rows in {table}");
        }
        assert!(stats.total_rows >= 203_163);
        assert_eq!(stats.vehicle_verified_nonzero, 0);
        assert!(stats.all_vehicle_verified_false);

        let mut confidence_sum = 0u64;
        for stat in &stats.confidence {
            assert!(
                assert_valid_confidence(&stat.confidence),
                "unexpected confidence tier: {}",
                stat.confidence
            );
            confidence_sum += stat.rows;
        }
        assert_eq!(confidence_sum, stats.total_rows);
        let confidence = |tier: &str| {
            stats
                .confidence
                .iter()
                .find(|c| c.confidence == tier)
                .map_or(0, |c| c.rows)
        };
        assert_eq!(stats.confidence.len(), CONFIDENCE_TIERS.len());
        assert_eq!(confidence("unknown"), 0);
        assert!(confidence("oem_manual") >= 90);
        assert!(confidence("multi_source_confirmed") >= 986);
        assert!(confidence("forum_reported") >= 600);
        assert!(confidence("imported_unverified") >= 201_339);
        assert!(confidence("generic_sae_tr_backfill") >= 51_000);

        let json_text = db.stats_json();
        let parsed = json::parse(&json_text).expect("stats_json must be valid JSON");
        let parsed_total = parsed
            .get("total_rows")
            .and_then(Json::as_f64)
            .expect("stats_json total_rows");
        assert!(parsed_total >= 203_163.0);
        assert_eq!(parsed_total, stats.total_rows as f64);
        assert_eq!(
            parsed
                .get("all_vehicle_verified_false")
                .and_then(|v| match v {
                    Json::Bool(b) => Some(*b),
                    _ => None,
                }),
            Some(true)
        );
        assert_eq!(parsed.get("tables").and_then(Json::as_array).map(<[Json]>::len), Some(11));
        assert_json_roundtrip(&stats.to_json());
    }

    #[test]
    fn lookup_dtc_p0100_b1000_and_brand_filter() {
        let Some(db) = real_db() else {
            return;
        };
        let p0100 = db.lookup_dtc("P0100", None).expect("P0100 lookup");
        assert!(!p0100.is_empty());
        assert!(p0100.iter().all(|r| !r.vehicle_verified));
        assert!(p0100.iter().all(|r| assert_valid_confidence(&r.confidence)));
        assert!(p0100.iter().all(|r| !r.source.is_empty()));
        let generic = p0100
            .iter()
            .find(|r| r.brand == "generic")
            .expect("generic P0100 row");
        assert_eq!(
            generic.title.as_deref(),
            Some("Mass or Volume Air Flow Sensor A Circuit")
        );
        assert_eq!(
            generic.title_tr.as_deref(),
            Some("Hava akış ölçer devresi arızası")
        );
        assert!(generic
            .description
            .as_deref()
            .is_some_and(|d| d.contains("mass air flow sensor (MAF)")));
        assert_eq!(generic.source, "data/obdex/P0xxx_enriched.yaml");
        // WP19 TR glossary rows merge into this key with auto_glossary_tr /
        // multi_source_confirmed precedence, so the merged tier is one of the
        // allowed provenance tiers (not a downgraded/unknown value).
        assert!(
            matches!(
                generic.confidence.as_str(),
                "imported_unverified"
                    | "auto_glossary_tr"
                    | "multi_source_confirmed"
                    | "generic_sae_tr_backfill"
            ),
            "unexpected generic P0100 confidence: {}",
            generic.confidence
        );
        assert_json_roundtrip(&generic.to_json());

        let fiat = db.lookup_dtc("p0100", Some("FIAT")).expect("Fiat P0100");
        assert!(fiat.len() >= 2);
        assert!(fiat
            .iter()
            .all(|r| BRAND_GROUP_FIAT.contains(&r.brand.as_str())));
        assert!(fiat.iter().all(|r| !r.vehicle_verified));
        let manual = fiat
            .iter()
            .find(|r| r.source.contains("fiat_ducato_edc16c39_manual.json"))
            .expect("Fiat EDC16C39 manual P0100");
        assert_eq!(manual.confidence, "generic_sae_tr_backfill");
        assert_eq!(manual.title, None);
        assert_eq!(manual.description.as_deref(), Some("Air flow meter"));
        assert!(manual
            .description_tr
            .as_deref()
            .is_some_and(|tr| !tr.trim().is_empty()));

        let b1000 = db.lookup_dtc("B1000", None).expect("B1000 lookup");
        assert!(!b1000.is_empty());
        assert!(b1000.iter().all(|r| !r.vehicle_verified));
        let bmw = b1000
            .iter()
            .find(|r| r.brand == "bmw")
            .expect("BMW B1000 row");
        assert_eq!(bmw.confidence, "generic_sae_tr_backfill");
        assert_eq!(
            bmw.title.as_deref(),
            Some("Airbag ECU malfunction (SRS module internal failure)")
        );
        assert!(bmw
            .description_tr
            .as_deref()
            .is_some_and(|tr| !tr.trim().is_empty()));
        assert!(bmw.source.contains("bmw_diag_dim01_dtcs.md"));
        let b1000_generic = b1000
            .iter()
            .find(|r| r.brand == "generic")
            .expect("generic B1000 row");
        assert_eq!(
            b1000_generic.title.as_deref(),
            Some("Electronic control unit malfunction")
        );
        assert_eq!(b1000_generic.source, "crates/openlaunch-core/src/dtc.rs");

        assert!(db.lookup_dtc("", None).expect("empty code").is_empty());
        assert!(db
            .lookup_dtc("NOPE_NO_SUCH_CODE", None)
            .expect("unknown code")
            .is_empty());
    }

    #[test]
    fn search_codes_prefix_respects_limit_and_filters() {
        let Some(db) = real_db() else {
            return;
        };
        let hits = db.search_codes("P010", 10).expect("prefix codes");
        assert!(!hits.is_empty());
        assert!(hits.len() <= 10);
        assert!(hits.iter().all(|r| r.code.starts_with("P010")));
        assert!(hits.iter().all(|r| !r.vehicle_verified));
        assert!(hits.iter().any(|r| r.code == "P0100"));
        assert_json_roundtrip(&hits[0].to_json());

        let limited = db.search_codes("P01", 5).expect("limited codes");
        assert_eq!(limited.len(), 5);
        assert!(db.search_codes("P010", 0).expect("zero limit").is_empty());
        assert!(db.search_codes("   ", 5).expect("blank").is_empty());
        assert!(db.search_codes("%", 5).expect("wildcard").is_empty());
        assert!(db
            .search_codes("'; DROP TABLE dtcs; --", 5)
            .expect("injection text")
            .is_empty());
        assert!(db.stats().expect("stats after weird query").tables[0].rows >= 87_462);
    }

    #[test]
    fn proxi_bytes_fiat_157_and_all_rows() {
        let Some(db) = real_db() else {
            return;
        };
        let byte157 = db.proxi_bytes(Some(157)).expect("byte 157");
        assert!(!byte157.is_empty());
        let fiat = byte157
            .iter()
            .find(|r| r.brand == "fiat")
            .expect("Fiat byte 157 row");
        assert_eq!(fiat.kind, "proxi_byte");
        assert_eq!(fiat.identifier, "BYTE_157");
        assert_eq!(fiat.byte_index, Some(157));
        assert_eq!(
            fiat.feature.as_deref(),
            Some("Apple CarPlay enable (Uconnect 7\" VP2R7_357+)")
        );
        assert_eq!(
            fiat.values_json,
            r#"{"0x00":"Disabled","0x01":"Enabled"}"#
        );
        assert!(fiat.source.contains("fiat_proxi_bytes_verified.json"));
        assert_eq!(fiat.confidence, "multi_source_confirmed");
        assert!(!fiat.vehicle_verified);
        assert_json_roundtrip(&fiat.to_json());

        let all = db.proxi_bytes(None).expect("all proxi rows");
        assert!(all.len() >= 3_627);
        assert!(all.iter().all(|r| !r.vehicle_verified));
        assert!(all.iter().all(|r| assert_valid_confidence(&r.confidence)));
        assert!(all.iter().all(|r| !r.source.is_empty()));
        assert!(all.iter().filter(|r| r.byte_index.is_none()).count() >= 606);
        assert!(db.proxi_bytes(Some(255)).expect("unused byte").is_empty());
    }

    #[test]
    fn routines_for_fiat_and_all() {
        let Some(db) = real_db() else {
            return;
        };
        let fiat = db.routines_for(Some("Fiat")).expect("Fiat routines");
        assert!(fiat.len() >= 180);
        assert!(fiat
            .iter()
            .all(|r| BRAND_GROUP_FIAT.contains(&r.brand.as_str())));
        let routine = fiat
            .iter()
            .find(|r| r.kind == "manual_service_procedure")
            .expect("manual Fiat service routine");
        assert_eq!(routine.kind, "manual_service_procedure");
        assert_eq!(routine.identifier, "FIAT_EDC16C39_SERVICE_COMMANDS");
        assert_eq!(
            routine.name.as_deref(),
            Some("Fiat Ducato EDC16C39 service commands")
        );
        assert_eq!(routine.brand, "fiat");
        assert!(routine.source.contains("fiat_ducato_edc16c39_manual.json"));
        assert_eq!(routine.confidence, "oem_manual");
        assert!(!routine.vehicle_verified);
        assert_json_roundtrip(&routine.to_json());

        let all = db.routines_for(None).expect("all routines");
        assert!(all.len() >= 5_486);
        assert!(all.iter().all(|r| !r.vehicle_verified));
        assert!(all.iter().all(|r| assert_valid_confidence(&r.confidence)));
        assert!(all.iter().all(|r| !r.brand.is_empty()));
        assert!(db
            .routines_for(Some("no-such-brand"))
            .expect("unknown brand")
            .is_empty());
        assert!(db.routines_for(Some("")).expect("blank brand").is_empty());
    }

    #[test]
    fn seedkeys_unlockecu_anc_psa_and_fallback() {
        let Some(db) = real_db() else {
            return;
        };
        let unlock = db.seedkeys_for("UnlockECU").expect("UnlockECU seedkeys");
        assert!(!unlock.is_empty());
        assert!(unlock.iter().all(|r| r.provider == "UnlockECU"));
        assert!(unlock
            .iter()
            .all(|r| r.source.contains("unlock-ecu/UnlockECU")));
        assert!(unlock
            .iter()
            .all(|r| r.confidence == "imported_unverified"));
        assert!(unlock.iter().all(|r| !r.vehicle_verified));
        assert!(unlock
            .iter()
            .any(|r| r.identifier == "DAIMLERSTANDARDSECURITYALGO"));
        assert_json_roundtrip(&unlock[0].to_json());

        let anc = db.seedkeys_for("ANC_205M").expect("ANC_205M seedkeys");
        assert!(!anc.is_empty());
        assert!(anc.iter().all(|r| r.identifier == "ANC_205M"));
        assert!(anc.iter().all(|r| !r.vehicle_verified));
        assert!(anc
            .iter()
            .all(|r| r.provider == "DaimlerStandardSecurityAlgo"));
        assert!(anc.iter().any(|r| r.access_level.as_deref() == Some("11")
            && r.seed_length == Some(8)
            && r.key_length == Some(4)));
        let sample = &anc[0];
        assert_eq!(sample.kind, "unlockecu_ecu");
        // WP33: UnlockECU staged rows map Daimler providers to mercedes
        // instead of the old generic hardcode.
        assert_eq!(sample.brand, "mercedes");
        assert!(sample.source.ends_with("UnlockECU/db.json"));
        assert!(sample.keys_json.starts_with('['));
        assert_json_roundtrip(&sample.to_json());
        let lower = db.seedkeys_for("anc_205m").expect("case-insensitive seedkey");
        assert_eq!(lower.len(), anc.len());

        let psa = db.seedkeys_for("AAS_UDS_G4").expect("PSA seedkey");
        assert!(!psa.is_empty());
        let psa_key = psa
            .iter()
            .find(|r| r.kind == "psa_ecu_key" && r.identifier == "AAS_UDS_G4")
            .expect("PSA AAS_UDS_G4 key row");
        assert_eq!(psa_key.provider, "psa-seedkey-algorithm");
        assert_eq!(psa_key.brand, "psa");
        assert_eq!(psa_key.scope, "PARKING ECU (AAS)");
        assert!(psa_key.extra_json.contains(r#""raw_key":"0000""#));
        assert!(!psa_key.vehicle_verified);

        let partial = db.seedkeys_for("205M").expect("fallback substring");
        assert!(!partial.is_empty());
        assert!(partial.iter().all(|r| !r.vehicle_verified));
        assert!(db.seedkeys_for("").expect("empty seedkey query").is_empty());
        assert!(db
            .seedkeys_for("no-such-ecu-xyz")
            .expect("unknown seedkey")
            .is_empty());
    }

    #[test]
    fn wmi_lookup_vin_and_direct_wmi() {
        let Some(db) = real_db() else {
            return;
        };
        let bmw = db
            .wmi_lookup("WBA3A5C50DF357123")
            .expect("BMW VIN lookup")
            .expect("BMW WMI row");
        assert_eq!(bmw.kind, "wmi");
        assert_eq!(bmw.code, "WBA");
        assert_eq!(bmw.name.as_deref(), Some("BMW"));
        assert!(bmw.source.contains("vin/wmi.json"));
        assert_eq!(bmw.confidence, "imported_unverified");
        assert!(!bmw.vehicle_verified);
        assert_json_roundtrip(&bmw.to_json());

        let fiat = db
            .wmi_lookup("zfa35600006123456")
            .expect("Fiat VIN lookup")
            .expect("Fiat WMI row");
        assert_eq!(fiat.code, "ZFA");
        assert_eq!(fiat.name.as_deref(), Some("Fiat"));

        // The catalog stores some manufacturers under a 2-character code.
        let honda = db
            .wmi_lookup("1HGCM82633A004352")
            .expect("Honda VIN lookup")
            .expect("Honda 2-char WMI fallback");
        assert_eq!(honda.code, "1H");
        assert_eq!(honda.name.as_deref(), Some("Honda"));

        let honda3 = db
            .wmi_lookup("JHMCU26809C201234")
            .expect("Honda 3-char lookup")
            .expect("Honda JHM");
        assert_eq!(honda3.code, "JHM");
        assert_eq!(honda3.name.as_deref(), Some("Honda"));

        assert!(db.wmi_lookup("").expect("empty VIN").is_none());
        assert!(db.wmi_lookup("A").expect("short VIN").is_none());
        assert!(db.wmi_lookup("ZZZ").expect("unknown WMI").is_none());
        assert!(db.wmi_lookup("🌍🌍🌍").expect("non-ascii VIN").is_none());
    }

    #[test]
    fn brand_support_counts_batch_matches_individual_and_summary() {
        let db = UnifiedDb::open_read_only(&mini_fixture_path()).expect("open mini fixture");
        let brands = ["renault", "fiat", "no-such-brand", ""];
        let batch = db
            .brand_support_counts_batch(&brands)
            .expect("batch support counts");
        assert_eq!(batch.len(), brands.len());
        for (idx, brand) in brands.iter().enumerate() {
            let single = db
                .brand_support_counts(brand)
                .expect("single support counts");
            assert_eq!(batch[idx], single, "brand {brand:?}");
        }
        assert_eq!(batch[0].ecu_count, 1);
        assert_eq!(batch[0].dtc_count, 1);
        assert_eq!(batch[0].did_count, 1);
        assert_eq!(batch[0].topology_count, 2);
        assert_eq!(batch[1].topology_count, 2);
        assert_eq!(batch[1].total(), 2);
        assert_eq!(batch[2].total(), 0);
        assert_eq!(batch[3].total(), 0);

        let summary = db.vehicle_summary("renault").expect("renault summary");
        assert_eq!(batch[0].ecu_count, summary.ecu_count);
        assert_eq!(batch[0].dtc_count, summary.dtc_count);
        assert_eq!(batch[0].did_count, summary.did_count);
        assert_eq!(batch[0].proxi_count, summary.proxi_count);
        assert_eq!(batch[0].routine_count, summary.routine_count);

        let Some(real) = real_db() else {
            return;
        };
        let real_brands = ["fiat", "renault", "vw", "togg", "no-such-brand", ""];
        let real_batch = real
            .brand_support_counts_batch(&real_brands)
            .expect("real batch support counts");
        for (idx, brand) in real_brands.iter().enumerate() {
            let single = real
                .brand_support_counts(brand)
                .expect("real single support counts");
            assert_eq!(real_batch[idx], single, "real brand {brand:?}");
        }
        assert!(real_batch[0].total() > 0);
        assert!(real_batch[2].total() > 0);
        assert_eq!(real_batch[3].total(), 0);
        assert_eq!(real_batch[4].total(), 0);
        assert_eq!(real_batch[5].total(), 0);
    }

    #[test]
    fn vehicle_summary_fiat_counts_samples_and_top_names() {
        let Some(db) = real_db() else {
            return;
        };
        let summary = db.vehicle_summary("Fiat").expect("Fiat summary");
        assert_eq!(summary.brand, "fiat");
        assert!(summary.ecu_count >= 600);
        assert!(summary.dtc_count >= 647);
        assert!(summary.did_count >= 2_890);
        assert!(summary.proxi_count >= 98);
        assert!(summary.routine_count >= 180);
        assert!(!summary.vehicle_verified);
        assert!(!summary.top_ecus.is_empty());
        // WP33 re-branded the Citroen Saxo line (1 of 13) from fiat to citroen.
        assert!(summary
            .top_ecus
            .iter()
            .any(|c| c.name == "IAW8P.12/2" && c.count >= 12));
        assert_eq!(summary.sample_ecus.len(), 5);
        assert_eq!(summary.sample_dtcs.len(), 5);
        assert_eq!(summary.sample_dids.len(), 5);
        assert_eq!(summary.sample_proxi.len(), 5);
        assert!(summary.sample_dtcs.iter().any(|h| h.identifier == "B1000"));
        for sample in summary
            .sample_ecus
            .iter()
            .chain(&summary.sample_dtcs)
            .chain(&summary.sample_dids)
            .chain(&summary.sample_proxi)
        {
            assert!(BRAND_GROUP_FIAT.contains(&sample.brand.as_str()));
            assert!(!sample.vehicle_verified);
            assert!(!sample.source.is_empty());
            assert!(assert_valid_confidence(&sample.confidence));
            assert_json_roundtrip(&sample.to_json());
        }
        let parsed = json::parse(&json_string(&summary.to_json())).expect("summary JSON");
        assert_eq!(parsed.get("brand").and_then(Json::as_str), Some("fiat"));
        assert_eq!(
            parsed.get("ecu_count").and_then(Json::as_f64),
            Some(summary.ecu_count as f64)
        );
        assert_json_roundtrip(&summary.to_json());

        let upper = db.vehicle_summary("FIAT").expect("uppercase brand");
        assert_eq!(upper, summary);

        let unknown = db
            .vehicle_summary("no-such-brand")
            .expect("unknown brand summary");
        assert_eq!(unknown.ecu_count, 0);
        assert_eq!(unknown.dtc_count, 0);
        assert_eq!(unknown.did_count, 0);
        assert_eq!(unknown.proxi_count, 0);
        assert!(unknown.top_ecus.is_empty());
        assert!(unknown.sample_ecus.is_empty());
        assert!(!unknown.vehicle_verified);

        let empty = db.vehicle_summary("  ").expect("empty brand summary");
        assert_eq!(empty.ecu_count, 0);
        assert!(empty.brand.is_empty());
    }

    #[test]
    fn search_fts_hits_sanitizes_input_and_stays_fast() {
        let Some(db) = real_db() else {
            return;
        };
        let hits = db.search_fts("P0100", 10).expect("FTS P0100");
        assert!(!hits.is_empty());
        assert!(hits.len() <= 10);
        let allowed_kinds = [
            "dtcs",
            "dids_pids",
            "proxi_coding",
            "ecus",
            "seedkey_refs",
            "manuals",
            "can_messages",
        ];
        for hit in &hits {
            assert!(allowed_kinds.contains(&hit.kind.as_str()));
            assert!(!hit.identifier.is_empty());
            assert!(!hit.source.is_empty());
            assert!(assert_valid_confidence(&hit.confidence));
            assert!(!hit.vehicle_verified);
            assert_json_roundtrip(&hit.to_json());
        }
        assert!(hits.iter().any(|h| h.kind == "dtcs" && h.identifier == "P0100"));
        assert!(db
            .search_fts("hava akış", 5)
            .expect("Turkish diacritic FTS")
            .iter()
            .all(|h| !h.vehicle_verified));
        let unlock = db.search_fts("UnlockECU", 5).expect("FTS UnlockECU");
        assert!(!unlock.is_empty());
        assert!(unlock.iter().any(|h| h.kind == "seedkey_refs"));
        let oxygen = db.search_fts("oxygen sensor", 10).expect("FTS phrase terms");
        assert!(!oxygen.is_empty());
        assert!(oxygen.iter().all(|h| !h.vehicle_verified));
        assert_eq!(db.search_fts("fiat", 3).expect("limited FTS").len(), 3);

        // Sanitization: FTS5 operators / quotes / punctuation are neutralized.
        for query in [
            "",
            "   ",
            "\" OR 1=1 --",
            "NEAR(foo bar)",
            "* ^ ( ) :",
            "column:value",
            "P0100\x00junk",
            "'; DROP TABLE dtcs; --",
        ] {
            let result = db.search_fts(query, 10).expect("malformed FTS query must not error");
            assert!(result.iter().all(|h| !h.vehicle_verified));
        }
        assert!(db.search_fts("P0100", 0).expect("zero limit").is_empty());
        assert!(db.stats().expect("stats after malformed queries").tables[0].rows >= 87_462);

        // Warm the prepared FTS5 statement, then measure a few runs.
        for _ in 0..5 {
            let _ = db.search_fts("P0100", 10).expect("warmup");
        }
        let mut samples: Vec<Duration> = Vec::with_capacity(21);
        for _ in 0..21 {
            let started = Instant::now();
            let result = db.search_fts("P0100", 10).expect("timed FTS");
            samples.push(started.elapsed());
            assert!(!result.is_empty());
        }
        samples.sort();
        let median = samples[samples.len() / 2];
        let max = *samples.last().expect("non-empty samples");
        eprintln!("search_fts('P0100', 10) warm median={median:?} max={max:?}");
        // WP29 expanded the DB to ~1.8M data rows (FTS corpus ~2x WP27);
        // keep a generous upper bound that still catches pathological scans.
        assert!(
            median < Duration::from_millis(50),
            "warm FTS median {median:?} exceeded 50 ms"
        );

        // Report a broader two-token query timing too (assertion generous to
        // avoid flakiness on loaded CI runners).
        for _ in 0..3 {
            let _ = db.search_fts("oxygen sensor", 10).expect("warmup2");
        }
        let mut samples2: Vec<Duration> = Vec::with_capacity(11);
        for _ in 0..11 {
            let started = Instant::now();
            let _ = db.search_fts("oxygen sensor", 10).expect("timed FTS2");
            samples2.push(started.elapsed());
        }
        samples2.sort();
        let median2 = samples2[samples2.len() / 2];
        eprintln!("search_fts('oxygen sensor', 10) warm median={median2:?}");
        assert!(
            median2 < Duration::from_millis(20),
            "warm two-token FTS median {median2:?} exceeded 20 ms"
        );
    }

    #[test]
    fn malformed_inputs_never_panic_or_mutate() {
        let Some(db) = real_db() else {
            return;
        };
        let weird = [
            "",
            "   ",
            "'; DROP TABLE dtcs; --",
            "\" OR 1=1 --",
            "🌍🌍🌍",
            "İĞÜŞÖÇ",
            "\u{0000}\u{0001}\u{0002}",
        ];
        for input in weird {
            let dtcs = db.lookup_dtc(input, None).expect("lookup_dtc weird");
            assert!(dtcs.iter().all(|r| !r.vehicle_verified));
            let codes = db.search_codes(input, 5).expect("search_codes weird");
            assert!(codes.iter().all(|r| !r.vehicle_verified));
            let hits = db.search_fts(input, 5).expect("search_fts weird");
            assert!(hits.iter().all(|h| !h.vehicle_verified));
            let seeds = db.seedkeys_for(input).expect("seedkeys weird");
            assert!(seeds.iter().all(|r| !r.vehicle_verified));
            let routines = db
                .routines_for(Some(input))
                .expect("routines weird");
            assert!(routines.iter().all(|r| !r.vehicle_verified));
            let summary = db.vehicle_summary(input).expect("summary weird");
            assert!(!summary.vehicle_verified);
            let wmi = db.wmi_lookup(input).expect("wmi weird");
            assert!(wmi.is_none_or(|row| !row.vehicle_verified));
            let proxi = db
                .lookup_dtc(input, Some(input))
                .expect("lookup_dtc weird brand");
            assert!(proxi.iter().all(|r| !r.vehicle_verified));
        }
        assert!(db.proxi_bytes(Some(255)).expect("proxi unused byte").is_empty());
        assert!(db.stats().expect("stats after malformed inputs").total_rows >= 203_163);
    }

    #[test]
    fn missing_and_invalid_db_files_return_clean_errors() {
        let missing = unique_temp_path("missing");
        assert!(!missing.exists());
        let err = UnifiedDb::open_read_only(&missing).expect_err("missing DB must fail");
        assert!(
            matches!(err, Error::Io(_) | Error::Protocol(_)),
            "unexpected error: {err:?}"
        );
        assert!(matches!(err, Error::Io(_)));
        assert!(!missing.exists(), "read-only open must not create a file");

        let invalid = unique_temp_path("invalid");
        fs::write(&invalid, b"this is definitely not a sqlite database").expect("write temp");
        let result = UnifiedDb::open_read_only(&invalid);
        let _ = fs::remove_file(&invalid);
        let err = result.expect_err("garbage file must fail");
        assert!(
            matches!(err, Error::Io(_) | Error::Protocol(_)),
            "unexpected error: {err:?}"
        );
        assert!(matches!(err, Error::Protocol(_)));

        let empty = unique_temp_path("empty");
        fs::write(&empty, b"").expect("write empty temp");
        let result = UnifiedDb::open_read_only(&empty);
        let _ = fs::remove_file(&empty);
        let err = result.expect_err("empty file must fail schema validation");
        assert!(matches!(err, Error::Protocol(_)));

        let dir_err = UnifiedDb::open_read_only(&std::env::temp_dir())
            .expect_err("directory path must fail");
        assert!(matches!(dir_err, Error::Io(_) | Error::Protocol(_)));
    }

    fn opencode_temp_path(tag: &str) -> PathBuf {
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let dir = PathBuf::from("/tmp/opencode");
        fs::create_dir_all(&dir).expect("create /tmp/opencode");
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        dir.join(format!(
            "openlaunch_wp28_{tag}_{}_{}_{nanos}.sqlite",
            std::process::id(),
            NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        ))
    }

    fn copy_mini_fixture_to_opencode(tag: &str) -> PathBuf {
        let dst = opencode_temp_path(tag);
        fs::copy(mini_fixture_path(), &dst).expect("copy mini fixture");
        dst
    }

    #[test]
    fn wp28_synthetic_placeholder_rows_are_excluded_from_all_listing_paths() {
        let db_path = copy_mini_fixture_to_opencode("synthetic_filter");
        {
            let conn = rusqlite::Connection::open(&db_path).expect("open fixture");
            conn.execute_batch(
                "INSERT INTO routines(kind, identifier, name, description, ecu, routine_id, brand, source, confidence, tier) VALUES \
                 ('psa_re_routine','4059','Forced regeneration of the particle filter','DPF forced regen','CMM/SID208','0x4059','fiat','fixture-wp28','imported_unverified','psa_re'), \
                 ('psa_re_routine','7001','Oil service reset','Oil counter reset','CMM/SID208','0x7001','fiat','fixture-wp28','imported_unverified',NULL), \
                 ('actuator_test','0301','Zzquarantine throttle placeholder','synthetic erdesigns placeholder','0x12','0x0301','fiat','data/global/erdesigns-delphi-obd/catalogs/fiat.json','imported_unverified','synthetic_placeholder'), \
                 ('actuator_test','0302','Zzlegacy throttle placeholder','legacy synthetic erdesigns placeholder','0x12','0x0302','fiat','data/global/erdesigns-delphi-obd/catalogs/fiat.json','imported_unverified','unverified'), \
                 ('actuator_test','F002','Cooling fan test','real actuator test','0x12','0xF002','fiat','fixture-wp28','imported_unverified',NULL); \
                 INSERT INTO proxi_coding(kind, identifier, brand, feature, source, confidence, tier) VALUES \
                 ('proxi_byte','ZZQ_PROXI','fiat','Zzquarantineproxi','fixture-wp28','imported_unverified','synthetic_placeholder'), \
                 ('proxi_byte','NORMAL_PROXI','fiat','Normal proxi feature','fixture-wp28','imported_unverified',NULL); \
                 INSERT INTO dids_pids(kind, identifier, name, description, brand, source, confidence, tier) VALUES \
                 ('psa_re_ioctl','0F02','Zzquarantineioctl','synthetic ioctl','fiat','fixture-wp28','imported_unverified','synthetic_placeholder'), \
                 ('psa_re_ioctl','01','Coolant pump control','real ioctl actuator test','fiat','fixture-wp28','imported_unverified','psa_re'); \
                 INSERT INTO proxi_coding_fts(proxi_coding_fts) VALUES('rebuild'); \
                 INSERT INTO dids_pids_fts(dids_pids_fts) VALUES('rebuild');",
            )
            .expect("insert WP28 fixture rows");
        }
        let db = UnifiedDb::open_read_only(&db_path).expect("open fixture read-only");

        // routines_for/list + category query exclude synthetic_placeholder.
        let all = db.routines_for(Some("fiat")).expect("routines_for fiat");
        assert!(all.iter().any(|r| r.identifier == "4059"));
        assert!(all.iter().any(|r| r.identifier == "7001"));
        assert!(all.iter().any(|r| r.identifier == "F002"));
        assert!(
            all.iter().all(|r| r.identifier != "0301" && r.identifier != "0302"),
            "synthetic placeholder leaked into routines_for: {all:?}"
        );
        let dpf = db
            .routines_by_category(Some("fiat"), Some("dpf"))
            .expect("dpf category");
        assert_eq!(dpf.len(), 1);
        assert_eq!(dpf[0].identifier, "4059");
        let actuator = db
            .routines_by_category(Some("fiat"), Some("actuator"))
            .expect("actuator category");
        assert!(actuator.iter().any(|r| r.identifier == "F002"));
        assert!(actuator
            .iter()
            .all(|r| r.identifier != "0301" && r.identifier != "0302"));
        assert!(db
            .routines_by_category(Some("fiat"), Some("nonsense"))
            .is_err());

        // proxi_coding listing + FTS exclude synthetic_placeholder.
        let proxi = db.proxi_for_brand(None, Some("fiat")).expect("proxi fiat");
        assert!(proxi.iter().any(|r| r.identifier == "NORMAL_PROXI"));
        assert!(proxi.iter().all(|r| r.identifier != "ZZQ_PROXI"));
        for (query, identifier) in [
            ("Zzquarantineproxi", "ZZQ_PROXI"),
            ("Zzquarantineioctl", "0F02"),
        ] {
            let search = db.search_fts(query, 20).expect("fts");
            assert!(
                search.iter().all(|h| h.identifier != identifier),
                "synthetic placeholder {identifier} leaked into FTS search {query}: {search:?}"
            );
        }

        // Actuation aggregation includes real rows from routines + dids_pids
        // and excludes synthetic_placeholder rows from both.
        let act = db
            .actuation_rows_for(Some("fiat"), None)
            .expect("actuation rows");
        assert!(act.iter().any(|r| {
            r.source_table == "routines" && r.identifier == "F002"
        }));
        assert!(act.iter().any(|r| {
            r.source_table == "dids_pids" && r.identifier == "01"
        }));
        assert!(
            act.iter().all(|r| r.identifier != "0301"
                && r.identifier != "0302"
                && r.identifier != "0F02"),
            "synthetic placeholder leaked into actuation_rows_for: {act:?}"
        );
        assert!(act.iter().all(|r| !r.vehicle_verified));
        // Unknown category is rejected cleanly for actuation too.
        assert!(db.actuation_rows_for(Some("fiat"), Some("nope")).is_err());
        drop(db);
        let _ = fs::remove_file(&db_path);
    }

    #[test]
    fn wp28_missing_tier_column_is_tolerated_gracefully() {
        let db_path = copy_mini_fixture_to_opencode("missing_tier");
        {
            let conn = rusqlite::Connection::open(&db_path).expect("open fixture");
            conn.execute_batch(
                "ALTER TABLE routines DROP COLUMN tier; \
                 INSERT INTO routines(kind, identifier, name, brand, source, confidence) \
                 VALUES ('psa_re_routine','7001','Oil service reset','fiat','fixture-wp28','imported_unverified');",
            )
            .expect("drop tier column and insert routine");
        }
        let db = UnifiedDb::open_read_only(&db_path).expect("open old-schema fixture");
        let rows = db.routines_for(Some("fiat")).expect("routines_for old schema");
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].identifier, "7001");
        assert!(!rows[0].vehicle_verified);
        drop(db);
        let _ = fs::remove_file(&db_path);
    }

    #[test]
    fn unified_mini_fixture_opens_without_data_dir() {
        let fixture = std::path::Path::new(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/unified_mini.sqlite"
        ));
        assert!(fixture.is_file(), "missing fixture {}", fixture.display());
        let db = UnifiedDb::open_read_only(fixture).expect("open mini fixture");

        let stats = db.stats().expect("mini fixture stats");
        assert!(stats.total_rows > 0);
        assert_eq!(stats.vehicle_verified_nonzero, 0);
        assert!(stats.all_vehicle_verified_false);
        assert_eq!(stats.tables.len(), BASE_TABLES.len());
        for stat in &stats.tables {
            assert_eq!(stat.vehicle_verified_nonzero, 0, "table {}", stat.table);
        }
        let raw = json::parse(&db.stats_json()).expect("stats_json valid");
        assert_eq!(
            raw.get("total_rows").and_then(Json::as_f64),
            Some(stats.total_rows as f64)
        );

        let hits = db.search_fts("P0100", 10).expect("mini fixture FTS P0100");
        assert!(hits
            .iter()
            .any(|hit| hit.kind == "dtcs" && hit.identifier == "P0100"));
        assert!(hits.iter().all(|hit| !hit.vehicle_verified));
        let airflow = db
            .search_fts("air flow", 10)
            .expect("mini fixture FTS air flow");
        assert!(!airflow.is_empty());
        assert!(airflow.iter().all(|hit| !hit.vehicle_verified));

        let dtcs = db
            .lookup_dtc("P0100", Some("renault"))
            .expect("mini fixture lookup_dtc");
        assert_eq!(dtcs.len(), 1);
        let dtc = &dtcs[0];
        assert_eq!(dtc.brand, "renault");
        assert_eq!(
            dtc.title.as_deref(),
            Some("Mass or Volume Air Flow Sensor A Circuit")
        );
        assert!(dtc
            .description
            .as_deref()
            .is_some_and(|text| text.to_ascii_lowercase().contains("air flow")));
        assert_eq!(dtc.confidence, "imported_unverified");
        assert!(!dtc.vehicle_verified);
        assert!(!dtc.source.is_empty());

        let wmi = db
            .wmi_lookup("VF112345678901234")
            .expect("mini fixture wmi_lookup")
            .expect("VF1 WMI row");
        assert_eq!(wmi.code, "VF1");
        assert_eq!(wmi.name.as_deref(), Some("Renault"));
        assert!(!wmi.vehicle_verified);

        let summary = db.vehicle_summary("renault").expect("mini fixture summary");
        assert_eq!(summary.brand, "renault");
        assert_eq!(summary.ecu_count, 1);
        assert_eq!(summary.dtc_count, 1);
        assert_eq!(summary.did_count, 1);
        assert_eq!(summary.proxi_count, 0);
        assert_eq!(summary.routine_count, 0);
        assert_eq!(summary.top_ecus.len(), 1);
        assert_eq!(summary.top_ecus[0].name, "EMS_VF1");
        assert_eq!(summary.sample_ecus.len(), 1);
        assert_eq!(summary.sample_dtcs.len(), 1);
        assert_eq!(summary.sample_dids.len(), 1);
        assert!(summary.sample_proxi.is_empty());
        assert!(!summary.vehicle_verified);
        for hit in summary
            .sample_ecus
            .iter()
            .chain(&summary.sample_dtcs)
            .chain(&summary.sample_dids)
        {
            assert_eq!(hit.brand, "renault");
            assert!(!hit.vehicle_verified);
            assert!(!hit.source.is_empty());
        }
    }

    #[test]
    fn dataset_ledger_reads_fixture_and_missing_table_is_empty() {
        // The pre-WP18-B mini fixture has no dataset_ledger table: graceful empty.
        let fixture = mini_fixture_path();
        let raw_db = UnifiedDb::open_read_only(&fixture).expect("open mini fixture");
        assert!(raw_db.dataset_ledger().expect("missing ledger").is_empty());
        let empty_summary = raw_db.ledger_summary().expect("empty summary");
        assert_eq!(empty_summary.total, 0);
        assert_eq!(empty_summary.in_sqlite, 0);
        assert_eq!(empty_summary.attached_sqlite, 0);
        assert_eq!(empty_summary.external_tool, 0);
        assert_eq!(empty_summary.no_usable_data, 0);
        assert_eq!(empty_summary.unlinked_data, 0);
        assert!(empty_summary.rows.is_empty());
        let empty_json = json::parse(&json::stringify(&empty_summary.to_json()))
            .expect("empty summary JSON");
        assert_eq!(empty_json.get("total").and_then(Json::as_f64), Some(0.0));
        assert_eq!(bool_field(&empty_json, "all_reconciled"), Some(false));
        assert_json_roundtrip(&empty_summary.to_json());

        // Temp copy with a populated ledger.
        let db_path = copy_mini_fixture("ledger");
        let rows = vec![
            TestLedgerRow::new("vag/vagdroid", "IN_SQLITE", 42, Some(111), None)
                .ingestor("vag")
                .files(3, 1234)
                .license("MIT")
                .synced("2026-12-26T00:00:00Z"),
            TestLedgerRow::new(
                "bmw/bmw-unified-db",
                "ATTACHED_SQLITE",
                500,
                Some(222),
                Some("attached read-only bmw.sqlite"),
            )
            .ingestor("bmw_mb"),
            TestLedgerRow::new(
                "emptybrand",
                "EXTERNAL_TOOL",
                0,
                None,
                Some("emulator tool"),
            ),
            TestLedgerRow::new(
                "ghost/gone",
                "NO_USABLE_DATA",
                0,
                None,
                Some("binary log only"),
            ),
        ];
        install_ledger(&db_path, &rows);
        let db = UnifiedDb::open_read_only(&db_path).expect("open ledger fixture");
        let ledger = db.dataset_ledger().expect("ledger rows");
        assert_eq!(ledger.len(), 4);
        let datasets: Vec<&str> = ledger.iter().map(|r| r.dataset.as_str()).collect();
        assert_eq!(
            datasets,
            vec![
                "bmw/bmw-unified-db",
                "emptybrand",
                "ghost/gone",
                "vag/vagdroid"
            ]
        );
        let vag = ledger
            .iter()
            .find(|r| r.dataset == "vag/vagdroid")
            .expect("vag row");
        assert_eq!(vag.status, "IN_SQLITE");
        assert_eq!(vag.ingestor.as_deref(), Some("vag"));
        assert_eq!(vag.file_count, 3);
        assert_eq!(vag.total_bytes, 1234);
        assert_eq!(vag.latest_mtime_ns, Some(111));
        assert_eq!(vag.sqlite_rows, 42);
        assert_eq!(vag.license.as_deref(), Some("MIT"));
        assert_eq!(vag.reason, None);
        assert_eq!(vag.synced_at.as_deref(), Some("2026-12-26T00:00:00Z"));
        assert_json_roundtrip(&vag.to_json());
        let parsed_row = json::parse(&json::stringify(&vag.to_json())).expect("row JSON");
        assert_eq!(
            parsed_row.get("dataset").and_then(Json::as_str),
            Some("vag/vagdroid")
        );
        assert_eq!(
            parsed_row.get("sqlite_rows").and_then(Json::as_f64),
            Some(42.0)
        );
        assert_eq!(
            parsed_row.get("latest_mtime_ns").and_then(Json::as_f64),
            Some(111.0)
        );
        assert_eq!(parsed_row.get("reason"), Some(&Json::Null));

        let summary = db.ledger_summary().expect("summary");
        assert_eq!(summary.total, 4);
        assert_eq!(summary.in_sqlite, 1);
        assert_eq!(summary.attached_sqlite, 1);
        assert_eq!(summary.external_tool, 1);
        assert_eq!(summary.no_usable_data, 1);
        assert_eq!(summary.unlinked_data, 0);
        assert_eq!(summary.rows, ledger);
        let summary_value = summary.to_json();
        assert_json_roundtrip(&summary_value);
        let summary_json =
            json::parse(&json::stringify(&summary_value)).expect("summary JSON");
        assert_eq!(bool_field(&summary_json, "all_reconciled"), Some(true));
        assert_eq!(
            summary_json
                .get("rows")
                .and_then(Json::as_array)
                .map(<[Json]>::len),
            Some(4)
        );

        // An UNLINKED_DATA row makes all_reconciled false.
        let mut with_unlinked = rows.clone();
        with_unlinked.push(TestLedgerRow::new(
            "new/unlinked",
            "UNLINKED_DATA",
            0,
            None,
            Some("unprocessed data"),
        ));
        install_ledger(&db_path, &with_unlinked);
        let db = UnifiedDb::open_read_only(&db_path).expect("reopen ledger fixture");
        let unlinked_summary = db.ledger_summary().expect("unlinked summary");
        assert_eq!(unlinked_summary.total, 5);
        assert_eq!(unlinked_summary.unlinked_data, 1);
        let unlinked_json =
            json::parse(&json::stringify(&unlinked_summary.to_json())).expect("unlinked JSON");
        assert_eq!(bool_field(&unlinked_json, "all_reconciled"), Some(false));

        // Reordered/partial legacy schema still resolves columns by name.
        install_reordered_ledger(&db_path);
        let db = UnifiedDb::open_read_only(&db_path).expect("reopen reordered ledger fixture");
        let legacy = db.dataset_ledger().expect("legacy ledger rows");
        assert_eq!(legacy.len(), 1);
        assert_eq!(legacy[0].dataset, "legacy/set");
        assert_eq!(legacy[0].status, "NO_USABLE_DATA");
        assert_eq!(legacy[0].ingestor, None);
        assert_eq!(legacy[0].file_count, 0);
        assert_eq!(legacy[0].total_bytes, 0);
        assert_eq!(legacy[0].latest_mtime_ns, None);
        assert_eq!(legacy[0].sqlite_rows, 0);
        assert_eq!(legacy[0].license, None);
        assert_eq!(legacy[0].reason.as_deref(), Some("old schema"));
        assert_eq!(legacy[0].synced_at, None);
        assert_json_roundtrip(&legacy[0].to_json());

        let _ = fs::remove_file(&db_path);
    }

    #[test]
    fn file_ledger_summary_counts_statuses_and_handles_missing_table() {
        // Mini fixture has no file_ledger table: graceful zero summary.
        let fixture = mini_fixture_path();
        let raw_db = UnifiedDb::open_read_only(&fixture).expect("open mini fixture");
        let empty = raw_db.file_ledger_summary().expect("missing table summary");
        assert_eq!(empty, FileLedgerSummary::default());
        assert_eq!(empty.total_files, 0);
        let empty_json =
            json::parse(&json::stringify(&empty.to_json())).expect("empty file ledger JSON");
        for key in [
            "total_files",
            "ingested",
            "duplicate",
            "non_data_code",
            "raw_trace",
            "quarantined",
            "unaccounted",
            "unaccounted_data_files",
            "all_accounted",
        ] {
            assert!(empty_json.get(key).is_some(), "missing key {key}");
        }
        assert_eq!(bool_field(&empty_json, "all_accounted"), Some(false));
        let empty_dir = unique_temp_dir("file_ledger_empty");
        fs::create_dir_all(&empty_dir).expect("create empty dir");
        assert_eq!(
            raw_db
                .file_ledger_summary_with_data_dir(&empty_dir)
                .expect("missing table disk-aware summary"),
            FileLedgerSummary::default()
        );
        assert!(raw_db
            .unaccounted_file_ledger_paths(&empty_dir)
            .expect("missing table unaccounted paths")
            .is_empty());
        let _ = fs::remove_dir_all(&empty_dir);

        // Temp copy with counts for each status bucket plus one unknown status.
        let db_path = copy_mini_fixture("file_ledger");
        install_file_ledger(
            &db_path,
            &[
                ("data/a.json", "INGESTED", 12),
                ("data/b.csv", "INGESTED", 3),
                ("data/c.json", "DUPLICATE_OF:data/a.json", 0),
                ("data/d.dbc", "NON_DATA_CODE", 0),
                ("data/e.csv", "RAW_TRACE", 0),
                ("data/f.json", "QUARANTINED", 0),
                ("data/g.json", "SOMETHING_ELSE", 0),
            ],
        );
        let db = UnifiedDb::open_read_only(&db_path).expect("open file_ledger fixture");
        let summary = db.file_ledger_summary().expect("file ledger summary");
        assert_eq!(summary.total_files, 7);
        assert_eq!(summary.ingested, 2);
        assert_eq!(summary.duplicate, 1);
        assert_eq!(summary.non_data_code, 1);
        assert_eq!(summary.raw_trace, 1);
        assert_eq!(summary.quarantined, 1);
        assert_eq!(summary.unaccounted, 1);
        assert_eq!(summary.unaccounted_data_files, 0);
        let summary_json = summary.to_json();
        assert_json_roundtrip(&summary_json);
        let parsed = json::parse(&json::stringify(&summary_json)).expect("summary JSON");
        assert_eq!(parsed.get("total_files").and_then(Json::as_f64), Some(7.0));
        assert_eq!(parsed.get("duplicate").and_then(Json::as_f64), Some(1.0));
        assert_eq!(parsed.get("unaccounted").and_then(Json::as_f64), Some(1.0));
        assert_eq!(bool_field(&parsed, "all_accounted"), Some(false));

        // Only valid known statuses -> all_accounted true.
        install_file_ledger(
            &db_path,
            &[
                ("data/a.json", "INGESTED", 12),
                ("data/b.csv", "DUPLICATE_OF:data/a.json", 0),
                ("data/c.dbc", "NON_DATA_CODE", 0),
                ("data/d.csv", "RAW_TRACE", 0),
                ("data/e.json", "QUARANTINED", 0),
            ],
        );
        let db = UnifiedDb::open_read_only(&db_path).expect("reopen file_ledger fixture");
        let clean = db.file_ledger_summary().expect("clean summary");
        assert_eq!(clean.total_files, 5);
        assert_eq!(clean.unaccounted, 0);
        let clean_json = clean.to_json();
        assert_eq!(bool_field(&clean_json, "all_accounted"), Some(true));
        let _ = fs::remove_file(&db_path);
    }

    #[test]
    fn file_ledger_disk_aware_detects_unaccounted_files() {
        let data_dir = unique_temp_dir("file_ledger_disk");
        fs::create_dir_all(data_dir.join(".git")).expect("create .git");
        fs::write(data_dir.join("a.json"), b"{}").expect("write a.json");
        fs::write(data_dir.join("b.csv"), b"x,y\n").expect("write b.csv");
        fs::write(data_dir.join("ignored.txt"), b"ignore").expect("write txt");
        fs::write(data_dir.join(".git/config.json"), b"{}").expect("write git json");
        fs::write(data_dir.join("openlaunch_unified.sqlite"), b"db")
            .expect("write generated db");
        fs::write(data_dir.join(".openlaunch_unified.sqlite.tmp.1.sqlite"), b"tmp")
            .expect("write temp db");

        let db_path = copy_mini_fixture("file_ledger_disk");
        install_file_ledger(&db_path, &[("data/a.json", "INGESTED", 5)]);
        let db = UnifiedDb::open_read_only(&db_path).expect("open disk-aware fixture");
        let summary = db
            .file_ledger_summary_with_data_dir(&data_dir)
            .expect("disk-aware summary");
        assert_eq!(summary.total_files, 2);
        assert_eq!(summary.ingested, 1);
        assert_eq!(summary.unaccounted, 1);
        assert_eq!(summary.unaccounted_data_files, 1);
        let json_value = summary.to_json();
        assert_eq!(bool_field(&json_value, "all_accounted"), Some(false));
        assert_eq!(
            db.unaccounted_file_ledger_paths(&data_dir)
                .expect("unaccounted paths"),
            vec!["data/b.csv".to_string()]
        );

        install_file_ledger(
            &db_path,
            &[
                ("data/a.json", "INGESTED", 5),
                ("data/b.csv", "NON_DATA_CODE", 0),
            ],
        );
        let db = UnifiedDb::open_read_only(&db_path).expect("reopen disk-aware fixture");
        let clean = db
            .file_ledger_summary_with_data_dir(&data_dir)
            .expect("clean disk-aware summary");
        assert_eq!(clean.total_files, 2);
        assert_eq!(clean.ingested, 1);
        assert_eq!(clean.non_data_code, 1);
        assert_eq!(clean.unaccounted, 0);
        assert_eq!(clean.unaccounted_data_files, 0);
        assert_eq!(bool_field(&clean.to_json(), "all_accounted"), Some(true));
        assert!(db
            .unaccounted_file_ledger_paths(&data_dir)
            .expect("clean unaccounted paths")
            .is_empty());

        let _ = fs::remove_dir_all(&data_dir);
        let _ = fs::remove_file(&db_path);
    }

    #[test]
    fn file_ledger_real_db_summary_when_present() {
        let Some(db) = real_db() else {
            return;
        };
        let summary = db.file_ledger_summary().expect("real file_ledger summary");
        if summary.total_files == 0 {
            eprintln!("skip: file_ledger table not present in current real DB (pre-WP22-B)");
            return;
        }
        assert_eq!(summary.unaccounted, 0, "file_ledger must have 0 unaccounted rows");
        assert!(summary.ingested > 0, "file_ledger must have ingested rows");
        assert!(summary.duplicate > 0, "file_ledger must have duplicate rows");
        assert!(summary.total_files > 0);
        let value = summary.to_json();
        assert_json_roundtrip(&value);
        assert_eq!(bool_field(&value, "all_accounted"), Some(true));
    }

    #[test]
    fn freshness_detects_new_modified_missing_and_clean_state() {
        let data_root = unique_temp_dir("fresh_data");
        fs::create_dir_all(data_root.join("vag/vagdroid")).expect("mkdir vagdroid");
        fs::write(data_root.join("vag/vagdroid/labels.lbl"), b"x").expect("write label");
        fs::create_dir_all(data_root.join("vag/vag-blocks")).expect("mkdir vag blocks");
        fs::write(data_root.join("vag/vag-blocks/blocks.txt"), b"x").expect("write blocks");
        fs::create_dir_all(data_root.join("fiat/topfiles/sub")).expect("mkdir topfiles");
        fs::write(data_root.join("fiat/direct.txt"), b"x").expect("write fiat direct");
        fs::write(data_root.join("fiat/topfiles/direct.txt"), b"x").expect("write direct");
        fs::write(data_root.join("fiat/topfiles/sub/nested.txt"), b"x").expect("write nested");
        fs::create_dir_all(data_root.join("emptybrand")).expect("mkdir emptybrand");
        fs::write(data_root.join("README.md"), b"root").expect("write root file");

        let db_path = copy_mini_fixture("fresh_db");
        let ledger = vec![
            TestLedgerRow::new("(root)", "IN_SQLITE", 1, Some(i64::MAX), None),
            TestLedgerRow::new("emptybrand", "EXTERNAL_TOOL", 0, None, Some("tool")),
            TestLedgerRow::new("fiat", "IN_SQLITE", 1, Some(i64::MAX), None),
            TestLedgerRow::new("fiat/topfiles", "IN_SQLITE", 2, Some(i64::MAX), None),
            TestLedgerRow::new("ghost/gone", "NO_USABLE_DATA", 0, None, Some("binary")),
            TestLedgerRow::new("vag/vagdroid", "IN_SQLITE", 1, Some(i64::MAX), None),
            TestLedgerRow::new("vag/vag-blocks", "IN_SQLITE", 1, Some(1), None),
        ];
        install_ledger(&db_path, &ledger);
        fs::create_dir_all(data_root.join("newbrand/newset")).expect("mkdir newset");
        fs::write(data_root.join("newbrand/newset/extra.csv"), b"a,b\n").expect("write extra");

        let db = UnifiedDb::open_read_only(&db_path).expect("open freshness fixture");
        let fresh = db.check_data_freshness(&data_root).expect("freshness check");
        assert!(fresh.stale);
        assert!(fresh.has_warning());
        assert_eq!(fresh.ledger_dataset_count, 7);
        assert_eq!(fresh.disk_dataset_count, 7);
        assert_eq!(fresh.new_datasets, vec!["newbrand/newset"]);
        assert_eq!(fresh.modified_datasets, vec!["vag/vag-blocks"]);
        assert_eq!(fresh.missing_datasets, vec!["ghost/gone"]);
        let warning = fresh.warning.as_deref().expect("warning text");
        assert!(warning.contains("1 new"), "{warning}");
        assert!(warning.contains("1 modified"), "{warning}");
        assert!(warning.contains("1 missing"), "{warning}");
        assert!(warning.contains("data-sync"), "{warning}");
        let fresh_json = fresh.to_json();
        assert_json_roundtrip(&fresh_json);
        let parsed = json::parse(&json::stringify(&fresh_json)).expect("freshness JSON");
        assert_eq!(bool_field(&parsed, "stale"), Some(true));
        assert_eq!(bool_field(&parsed, "has_warning"), Some(true));
        assert_eq!(
            parsed
                .get("new_datasets")
                .and_then(Json::as_array)
                .map(<[Json]>::len),
            Some(1)
        );
        assert!(parsed.get("checked_in_us").and_then(Json::as_f64).is_some());
        assert!(parsed.get("warning").and_then(Json::as_str).is_some());

        // Clean reconciliation: ledger covers disk and mtimes are not newer.
        let clean_ledger = vec![
            TestLedgerRow::new("(root)", "IN_SQLITE", 1, Some(i64::MAX), None),
            TestLedgerRow::new("emptybrand", "EXTERNAL_TOOL", 0, None, Some("tool")),
            TestLedgerRow::new("fiat", "IN_SQLITE", 1, Some(i64::MAX), None),
            TestLedgerRow::new("fiat/topfiles", "IN_SQLITE", 2, Some(i64::MAX), None),
            TestLedgerRow::new("newbrand/newset", "IN_SQLITE", 1, Some(i64::MAX), None),
            TestLedgerRow::new("vag/vagdroid", "IN_SQLITE", 1, Some(i64::MAX), None),
            TestLedgerRow::new("vag/vag-blocks", "IN_SQLITE", 1, Some(i64::MAX), None),
        ];
        install_ledger(&db_path, &clean_ledger);
        let db = UnifiedDb::open_read_only(&db_path).expect("reopen freshness fixture");
        let clean = db.check_data_freshness(&data_root).expect("clean freshness");
        assert!(!clean.stale);
        assert!(!clean.has_warning());
        assert_eq!(clean.warning, None);
        assert_eq!(clean.disk_dataset_count, 7);
        assert_eq!(clean.ledger_dataset_count, 7);
        assert!(clean.new_datasets.is_empty());
        assert!(clean.modified_datasets.is_empty());
        assert!(clean.missing_datasets.is_empty());
        assert_json_roundtrip(&clean.to_json());
        let clean_json = json::parse(&json::stringify(&clean.to_json())).expect("clean JSON");
        assert_eq!(bool_field(&clean_json, "has_warning"), Some(false));
        assert_eq!(clean_json.get("warning"), Some(&Json::Null));

        // Empty ledger + empty disk dir yields the dedicated stale warning.
        let empty_root = unique_temp_dir("fresh_empty_data");
        fs::create_dir_all(&empty_root).expect("mkdir empty root");
        let no_ledger_db_path = copy_mini_fixture("fresh_no_ledger");
        let empty_db =
            UnifiedDb::open_read_only(&no_ledger_db_path).expect("open mini copy");
        let empty_fresh = empty_db
            .check_data_freshness(&empty_root)
            .expect("empty freshness");
        assert!(empty_fresh.stale);
        assert_eq!(empty_fresh.disk_dataset_count, 0);
        assert_eq!(empty_fresh.ledger_dataset_count, 0);
        assert!(empty_fresh.new_datasets.is_empty());
        assert!(empty_fresh.missing_datasets.is_empty());
        assert!(empty_fresh
            .warning
            .as_deref()
            .is_some_and(|w| w.contains("missing or empty")));
        assert_json_roundtrip(&empty_fresh.to_json());

        // Free function resolves default_db_path (if present) and stays panic-free.
        match default_db_path() {
            Some(_) => {
                let via_free = check_data_freshness(&data_root).expect("free freshness check");
                assert_eq!(via_free.disk_dataset_count, 7);
            }
            None => {
                assert!(check_data_freshness(&data_root).is_err());
            }
        }

        let _ = fs::remove_dir_all(&data_root);
        let _ = fs::remove_dir_all(&empty_root);
        let _ = fs::remove_file(&db_path);
        let _ = fs::remove_file(&no_ledger_db_path);
    }

    #[test]
    fn freshness_scan_latency_budget_is_generous_for_many_datasets() {
        let data_root = unique_temp_dir("fresh_latency_data");
        for brand in 0..12 {
            for index in 0..20 {
                fs::create_dir_all(
                    data_root.join(format!("brand{brand:02}/dataset{index:02}")),
                )
                .expect("mkdir latency dataset");
            }
        }
        let db_path = copy_mini_fixture("fresh_latency_db");
        let db = UnifiedDb::open_read_only(&db_path).expect("open latency fixture");
        let first = db
            .check_data_freshness(&data_root)
            .expect("latency warmup");
        assert_eq!(first.disk_dataset_count, 240);
        assert!(first.stale);
        let measured = db
            .check_data_freshness(&data_root)
            .expect("latency measured");
        assert_eq!(measured.disk_dataset_count, 240);
        assert_eq!(measured.ledger_dataset_count, 0);
        assert_eq!(measured.new_datasets.len(), 240);
        eprintln!(
            "check_data_freshness(240 dirs) checked_in_us={}",
            measured.checked_in_us
        );
        assert!(
            measured.checked_in_us < 100_000,
            "freshness scan took {} us (budget 100 ms)",
            measured.checked_in_us
        );
        let _ = fs::remove_dir_all(&data_root);
        let _ = fs::remove_file(&db_path);
    }

    #[test]
    fn dataset_ledger_real_db_reconciliation_when_present() {
        let Some(db) = real_db() else {
            return;
        };
        let rows = db.dataset_ledger().expect("real ledger");
        if rows.is_empty() {
            eprintln!("skip: dataset_ledger table not present in current real DB (pre-WP18-B)");
            let summary = db.ledger_summary().expect("real summary absent");
            assert_eq!(summary.total, 0);
            assert!(summary.rows.is_empty());
            return;
        }
        let summary = db.ledger_summary().expect("real ledger summary");
        assert_eq!(summary.total, u64::try_from(rows.len()).unwrap_or(u64::MAX));
        assert!(
            summary.total > 200,
            "expected 238+ datasets in dataset_ledger, got {}",
            summary.total
        );
        assert_eq!(summary.unlinked_data, 0, "UNLINKED_DATA must be 0");
        assert!(summary.in_sqlite > 0);
        let count_status = |status: &str| -> u64 {
            u64::try_from(
                rows.iter()
                    .filter(|r| r.status.eq_ignore_ascii_case(status))
                    .count(),
            )
            .unwrap_or(u64::MAX)
        };
        assert_eq!(summary.in_sqlite, count_status("IN_SQLITE"));
        assert_eq!(summary.attached_sqlite, count_status("ATTACHED_SQLITE"));
        assert_eq!(summary.external_tool, count_status("EXTERNAL_TOOL"));
        assert_eq!(summary.no_usable_data, count_status("NO_USABLE_DATA"));
        assert_eq!(summary.unlinked_data, count_status("UNLINKED_DATA"));
        let mut sorted = rows.clone();
        sorted.sort_by(|a, b| a.dataset.cmp(&b.dataset));
        assert_eq!(rows, sorted, "dataset_ledger rows must be sorted by dataset");
        for row in &rows {
            assert!(!row.dataset.trim().is_empty());
            assert!(!row.status.trim().is_empty());
            assert!(row.file_count >= 0, "negative file_count for {}", row.dataset);
            assert!(row.total_bytes >= 0, "negative total_bytes for {}", row.dataset);
            assert!(row.sqlite_rows >= 0, "negative sqlite_rows for {}", row.dataset);
            let status = row.status.trim().to_ascii_uppercase();
            assert!(
                matches!(
                    status.as_str(),
                    "IN_SQLITE"
                        | "ATTACHED_SQLITE"
                        | "EXTERNAL_TOOL"
                        | "NO_USABLE_DATA"
                        | "UNLINKED_DATA"
                ),
                "unexpected status {} for {}",
                row.status,
                row.dataset
            );
            if status == "IN_SQLITE" {
                assert!(
                    row.sqlite_rows > 0,
                    "IN_SQLITE dataset without rows: {}",
                    row.dataset
                );
            } else {
                assert!(
                    row.reason
                        .as_deref()
                        .is_some_and(|reason| !reason.trim().is_empty()),
                    "non-IN_SQLITE dataset lacks reason: {} ({})",
                    row.dataset,
                    row.status
                );
            }
        }
        let summary_value = summary.to_json();
        assert_json_roundtrip(&summary_value);
        let parsed = json::parse(&json::stringify(&summary_value)).expect("real ledger JSON");
        assert_eq!(bool_field(&parsed, "all_reconciled"), Some(true));
        assert_eq!(
            parsed.get("total").and_then(Json::as_f64),
            Some(summary.total as f64)
        );
        assert_eq!(
            parsed
                .get("rows")
                .and_then(Json::as_array)
                .map(<[Json]>::len),
            Some(rows.len())
        );
        assert_json_roundtrip(&rows[0].to_json());

        if let Some(db_path) = default_db_path() {
            if let Some(data_dir) = db_path.parent() {
                if data_dir.is_dir() {
                    let fresh = db
                        .check_data_freshness(data_dir)
                        .expect("real freshness check");
                    assert_eq!(fresh.ledger_dataset_count, rows.len());
                    assert!(fresh.disk_dataset_count > 200);
                    assert_json_roundtrip(&fresh.to_json());
                }
            }
        }
    }

    #[test]
    fn search_unified_filters_brands_kinds_limits_and_dedupes() {
        assert_eq!(normalize_brand_alias("  VW "), "volkswagen");
        assert_eq!(normalize_brand_alias("Mercedes-Benz"), "mercedes");
        assert_eq!(normalize_brand_alias("alfa romeo"), "alfaromeo");
        assert_eq!(normalize_brand_alias("FIAT"), "fiat");
        assert_eq!(normalize_brand_alias("   "), "");

        let Some(db) = real_db() else {
            return;
        };

        assert!(db
            .search_unified("P0100", None, None, 0)
            .expect("zero limit")
            .is_empty());
        for (query, brand, kind) in [
            ("", None, None),
            ("   ", Some("bmw"), Some("dtc")),
            ("* ^ ( ) :", None, None),
            ("'; DROP TABLE dtcs; --", Some("fiat"), Some("dtc")),
            ("\" OR 1=1 --", Some("bmw"), Some("coding")),
            ("NEAR(foo bar)", None, Some("pid")),
            ("P0100\x00junk", Some("fiat"), None),
            ("🌍🌍🌍", None, None),
            ("İĞÜŞÇ", Some("vw"), None),
            ("\u{0000}\u{0001}\u{0002}", None, Some("job")),
        ] {
            let hits = db
                .search_unified(query, brand, kind, 5)
                .expect("weird search must not error");
            assert!(hits.len() <= 5);
            for hit in &hits {
                assert!(!hit.vehicle_verified);
                assert!(!hit.source.is_empty());
                assert!(assert_valid_confidence(&hit.confidence));
            }
        }
        let baseline_rows = db.stats().expect("stats before").total_rows;
        assert!(baseline_rows >= 203_163);

        let all = db
            .search_unified("P0100", None, None, 10)
            .expect("unfiltered unified search");
        assert!(!all.is_empty());
        assert!(all.len() <= 10);
        assert!(all.iter().any(|h| h.kind == "dtcs" || h.kind == "bmw_dtc"));
        for hit in &all {
            assert!(!hit.vehicle_verified);
            assert!(assert_valid_confidence(&hit.confidence));
            assert!(!hit.identifier.is_empty());
            assert!(!hit.source.is_empty());
            assert_json_roundtrip(&hit.to_json());
        }
        let again = db
            .search_unified("P0100", None, None, 10)
            .expect("deterministic search");
        assert_eq!(all, again);

        let fiat = db
            .search_unified("P0100", Some("FIAT"), None, 20)
            .expect("fiat filter");
        assert!(!fiat.is_empty());
        assert!(fiat
            .iter()
            .all(|h| BRAND_GROUP_FIAT.contains(&h.brand.as_str())));
        let fiat_trimmed = db
            .search_unified("p0100", Some("  fiat  "), Some("all"), 20)
            .expect("fiat trimmed/all");
        assert_eq!(fiat, fiat_trimmed);
        let fiat_dtc = db
            .search_unified("P0100", Some("fiat"), Some("dtc"), 20)
            .expect("fiat dtc");
        let fiat_dtcs = db
            .search_unified("P0100", Some("fiat"), Some("dtcs"), 20)
            .expect("fiat dtcs");
        assert!(!fiat_dtc.is_empty());
        assert_eq!(fiat_dtc, fiat_dtcs);
        assert!(fiat_dtc
            .iter()
            .all(|h| h.kind == "dtcs" && BRAND_GROUP_FIAT.contains(&h.brand.as_str())));

        let vw = db
            .search_unified("P0100", Some("vw"), None, 10)
            .expect("vw alias");
        assert!(!vw.is_empty());
        assert!(vw
            .iter()
            .all(|h| normalize_brand_alias(&h.brand) == "volkswagen"));
        let merc = db
            .search_unified("BlueTec", Some("Mercedes-Benz"), Some("dtc"), 10)
            .expect("mercedes alias");
        assert!(!merc.is_empty());
        assert!(merc.iter().all(|h| h.kind == "dtcs"));
        assert!(merc
            .iter()
            .all(|h| normalize_brand_alias(&h.brand) == "mercedes"));

        let did_a = db
            .search_unified("2218E4", Some("fiat"), Some("did"), 20)
            .expect("did filter");
        let did_b = db
            .search_unified("2218E4", Some("fiat"), Some("pid"), 20)
            .expect("pid alias");
        let did_c = db
            .search_unified("2218E4", Some("fiat"), Some("dids_pids"), 20)
            .expect("dids_pids alias");
        assert!(!did_a.is_empty());
        assert_eq!(did_a, did_b);
        assert_eq!(did_a, did_c);
        assert!(did_a.iter().all(|h| {
            h.kind == "dids_pids" && BRAND_GROUP_FIAT.contains(&h.brand.as_str())
        }));

        let coding = db
            .search_unified("CarPlay", Some("fiat"), Some("coding"), 20)
            .expect("coding alias");
        let proxi = db
            .search_unified("CarPlay", Some("fiat"), Some("proxi"), 20)
            .expect("proxi alias");
        let proxi_coding = db
            .search_unified("CarPlay", Some("fiat"), Some("proxi_coding"), 20)
            .expect("proxi_coding alias");
        assert!(!coding.is_empty());
        assert_eq!(coding, proxi);
        assert_eq!(coding, proxi_coding);
        assert!(coding.iter().all(|h| {
            h.kind == "proxi_coding" && BRAND_GROUP_FIAT.contains(&h.brand.as_str())
        }));

        let can_hits = db
            .search_unified("Ducato", None, Some("can"), 5)
            .expect("can filter");
        assert!(!can_hits.is_empty());
        assert!(can_hits.iter().all(|h| h.kind == "can_messages"));
        let can_hits_long = db
            .search_unified("Ducato", None, Some("can_messages"), 5)
            .expect("can_messages alias");
        assert_eq!(can_hits, can_hits_long);

        let manual_hits = db
            .search_unified("Shift Gearbox", None, Some("manual"), 5)
            .expect("manual filter");
        assert!(!manual_hits.is_empty());
        assert!(manual_hits.iter().all(|h| h.kind == "manuals"));
        let manual_hits_long = db
            .search_unified("Shift Gearbox", None, Some("manuals"), 5)
            .expect("manuals alias");
        assert_eq!(manual_hits, manual_hits_long);

        let seed_hits = db
            .search_unified("UnlockECU", None, Some("seedkey"), 5)
            .expect("seedkey filter");
        assert!(!seed_hits.is_empty());
        assert!(seed_hits.iter().all(|h| h.kind == "seedkey_refs"));
        let seed_hits_long = db
            .search_unified("UnlockECU", None, Some("seedkey_refs"), 5)
            .expect("seedkey_refs alias");
        assert_eq!(seed_hits, seed_hits_long);

        let ecu_hits = db
            .search_unified("Marelli", Some("fiat"), Some("ecu"), 20)
            .expect("ecu filter");
        assert!(!ecu_hits.is_empty());
        assert!(ecu_hits.iter().all(|h| {
            h.kind == "ecus" && BRAND_GROUP_FIAT.contains(&h.brand.as_str())
        }));
        let ecu_hits_long = db
            .search_unified("Marelli", Some("fiat"), Some("ecus"), 20)
            .expect("ecus alias");
        assert_eq!(ecu_hits, ecu_hits_long);

        let routine_hits = db
            .search_unified("Ducato", None, Some("routine"), 5)
            .expect("routine filter");
        assert!(routine_hits.iter().all(|h| h.kind == "routines"));
        let routine_long = db
            .search_unified("Ducato", None, Some("routines"), 5)
            .expect("routines alias");
        assert_eq!(routine_hits, routine_long);

        let unknown = db
            .search_unified("P0100", None, Some("no_such_kind"), 10)
            .expect("unknown kind");
        assert!(unknown.is_empty());

        for limit in [1usize, 3, 7] {
            let hits = db
                .search_unified("injector", None, None, limit)
                .expect("limit search");
            assert!(hits.len() <= limit);
            let mut keys = HashSet::new();
            for hit in &hits {
                assert!(
                    keys.insert((
                        hit.kind.clone(),
                        hit.identifier.clone(),
                        hit.source.clone()
                    )),
                    "duplicate hit {hit:?}"
                );
            }
        }
        let capped = db
            .search_unified("injector", None, None, 2)
            .expect("capped search");
        assert_eq!(capped.len(), 2);
        assert_eq!(
            db.stats().expect("stats after unified search").total_rows,
            baseline_rows
        );
    }

    #[test]
    fn bmw_sqlite_attach_and_search_when_present() {
        let Some(db_path) = default_db_path() else {
            eprintln!("skip: default unified DB not present");
            return;
        };
        let bmw_path = default_bmw_sqlite_path(&db_path);
        let Some(bmw_path) = bmw_path else {
            let db = UnifiedDb::open_read_only(&db_path).expect("open without bmw");
            assert!(!db.bmw_sqlite_attached());
            let missing = unique_temp_path("bmw_missing");
            assert!(!db
                .attach_bmw_sqlite(&missing)
                .expect("missing explicit attach returns false"));
            assert!(!db.bmw_sqlite_attached());
            let fallback = db
                .search_unified("P0100", None, None, 5)
                .expect("search without bmw");
            assert!(fallback.iter().all(|h| !h.kind.starts_with("bmw_")));
            return;
        };
        let bmw_abs = fs::canonicalize(&bmw_path).unwrap_or_else(|_| bmw_path.clone());

        let db = UnifiedDb::open_read_only(&db_path).expect("open real db with bmw");
        assert!(
            db.bmw_sqlite_attached(),
            "expected auto ATTACH of {}",
            bmw_abs.display()
        );
        let jobs: i64 = db
            .conn
            .query_row("SELECT COUNT(*) FROM bmw.job", [], |row| row.get(0))
            .expect("query bmw.job");
        assert!(jobs > 0);
        let fdl: i64 = db
            .conn
            .query_row("SELECT COUNT(*) FROM bmw.fdl_code", [], |row| row.get(0))
            .expect("query bmw.fdl_code");
        assert!(fdl > 0);
        let dids: i64 = db
            .conn
            .query_row("SELECT COUNT(*) FROM bmw.v_did", [], |row| row.get(0))
            .expect("query bmw.v_did");
        assert!(dids > 0);
        let search_rows: i64 = db
            .conn
            .query_row(
                "SELECT COUNT(*) FROM bmw.search WHERE search MATCH '\"LWS5\"'",
                [],
                |row| row.get(0),
            )
            .expect("query bmw.search");
        assert!(search_rows > 0);
        assert!(db.attach_bmw_sqlite(&bmw_abs).expect("idempotent attach"));
        assert!(db.bmw_sqlite_attached());

        // Every write path into the attached BMW DB must be rejected.
        assert!(db
            .conn
            .execute("INSERT INTO bmw.job(sgbd, name) VALUES ('x', 'y')", [])
            .is_err());
        assert!(db
            .conn
            .execute("CREATE TABLE bmw.__should_not_exist(x INTEGER)", [])
            .is_err());
        assert!(db.conn.execute("DELETE FROM bmw.job", []).is_err());

        let coding = db
            .search_unified("LWS5", Some("bmw"), Some("coding"), 10)
            .expect("bmw coding search");
        assert!(!coding.is_empty());
        assert!(coding.iter().any(|h| {
            h.kind == "bmw_coding"
                && h.brand == "bmw"
                && h.source == BMW_SQLITE_SOURCE
                && h.confidence == "imported_unverified"
                && !h.vehicle_verified
        }));
        for hit in &coding {
            assert!(!hit.vehicle_verified);
            if hit.kind.starts_with("bmw_") {
                assert_eq!(hit.brand, "bmw");
                assert_eq!(hit.source, BMW_SQLITE_SOURCE);
                assert_eq!(hit.confidence, "imported_unverified");
                assert!(!hit.identifier.is_empty());
                assert_json_roundtrip(&hit.to_json());
            }
        }

        let jobs_hits = db
            .search_unified("LWS5", Some("bmw"), Some("job"), 10)
            .expect("bmw job search");
        assert!(!jobs_hits.is_empty());
        assert!(jobs_hits.iter().all(|h| {
            h.kind == "bmw_job"
                && h.brand == "bmw"
                && h.source == BMW_SQLITE_SOURCE
                && h.confidence == "imported_unverified"
                && !h.vehicle_verified
                && !h.identifier.is_empty()
        }));

        let any_bmw = db
            .search_unified("LWS5", None, Some("bmw"), 10)
            .expect("kind bmw search");
        assert!(!any_bmw.is_empty());
        assert!(any_bmw
            .iter()
            .all(|h| h.kind.starts_with("bmw_") && h.brand == "bmw"));

        let non_bmw_brand = db
            .search_unified("LWS5", Some("fiat"), Some("coding"), 10)
            .expect("fiat coding must skip bmw");
        assert!(non_bmw_brand
            .iter()
            .all(|h| !h.kind.starts_with("bmw_")));

        let dtc_bmw = db
            .search_unified("LWS5", Some("bmw"), Some("dtc"), 5)
            .expect("bmw dtc search");
        assert!(!dtc_bmw.is_empty());
        assert!(dtc_bmw
            .iter()
            .all(|h| h.kind == "dtcs" || h.kind == "bmw_dtc"));
        assert!(dtc_bmw.iter().all(|h| {
            h.kind == "dtcs"
                || (h.brand == "bmw" && h.source == BMW_SQLITE_SOURCE && !h.vehicle_verified)
        }));

        // Explicit attach from a detached temp DB copy without sibling bmw.sqlite.
        let cold_dir = unique_temp_dir("bmw_cold");
        fs::create_dir_all(&cold_dir).expect("mkdir cold dir");
        let cold_path = cold_dir.join("unified.sqlite");
        fs::copy(mini_fixture_path(), &cold_path).expect("copy mini fixture cold");
        let cold = UnifiedDb::open_read_only(&cold_path).expect("open cold fixture");
        assert!(!cold.bmw_sqlite_attached());
        let missing = cold_dir.join("no-such-bmw.sqlite");
        assert!(!cold
            .attach_bmw_sqlite(&missing)
            .expect("missing explicit attach"));
        assert!(!cold.bmw_sqlite_attached());
        assert!(cold
            .attach_bmw_sqlite(&bmw_abs)
            .expect("explicit bmw attach"));
        assert!(cold.bmw_sqlite_attached());
        let cold_hits = cold
            .search_unified("LWS5", Some("bmw"), Some("job"), 5)
            .expect("cold attached search");
        assert!(!cold_hits.is_empty());
        assert!(cold.conn.execute("DELETE FROM bmw.job", []).is_err());

        // Garbage file and wrong-schema SQLite DB are rejected cleanly.
        let cold2_dir = unique_temp_dir("bmw_cold2");
        fs::create_dir_all(&cold2_dir).expect("mkdir cold2 dir");
        let cold2_path = cold2_dir.join("unified.sqlite");
        fs::copy(mini_fixture_path(), &cold2_path).expect("copy mini fixture cold2");
        let cold2 = UnifiedDb::open_read_only(&cold2_path).expect("open cold2 fixture");
        let garbage = cold2_dir.join("garbage.sqlite");
        fs::write(&garbage, b"not a sqlite database").expect("write garbage");
        assert!(!cold2
            .attach_bmw_sqlite(&garbage)
            .expect("garbage attach returns false"));
        assert!(!cold2.bmw_sqlite_attached());
        let wrong_schema = cold2_dir.join("wrong.sqlite");
        {
            let conn = rusqlite::Connection::open(&wrong_schema).expect("create wrong schema db");
            conn.execute_batch("CREATE TABLE other(x INTEGER);")
                .expect("wrong schema table");
        }
        assert!(!cold2
            .attach_bmw_sqlite(&wrong_schema)
            .expect("wrong schema attach returns false"));
        assert!(!cold2.bmw_sqlite_attached());
        let main_after_failed_attach = cold2
            .search_unified("P0100", None, None, 5)
            .expect("main search after failed attaches");
        assert!(!main_after_failed_attach.is_empty());
        assert!(main_after_failed_attach
            .iter()
            .all(|h| !h.kind.starts_with("bmw_")));

        drop(cold);
        drop(cold2);
        let _ = fs::remove_dir_all(&cold_dir);
        let _ = fs::remove_dir_all(&cold2_dir);
    }

    fn brand_set(values: &[&str]) -> BTreeSet<String> {
        values.iter().map(|value| (*value).to_string()).collect()
    }

    #[test]
    fn brand_alias_groups_expand_and_match_hits() {
        for (raw, expected) in [
            ("  VW ", "volkswagen"),
            ("vw", "volkswagen"),
            ("vws", "volkswagen"),
            ("vag", "volkswagen"),
            ("Mercedes", "mercedes"),
            ("Mercedes-Benz", "mercedes"),
            ("mercedes_benz", "mercedes"),
            ("mercedes benz", "mercedes"),
            ("merc", "mercedes"),
            ("mb", "mercedes"),
            ("alfa", "alfaromeo"),
            ("alfa romeo", "alfaromeo"),
            ("alfa-romeo", "alfaromeo"),
            ("alfa_romeo", "alfaromeo"),
            ("alfaromeo", "alfaromeo"),
            ("bimmer", "bmw"),
            ("chevy", "chevrolet"),
            ("vauxhall", "opel"),
            ("land rover", "landrover"),
            ("land-rover", "landrover"),
            ("LandRover", "landrover"),
            ("FIAT", "fiat"),
            ("   ", ""),
        ] {
            assert_eq!(normalize_brand_alias(raw), expected, "{raw}");
        }

        let vag = brand_filter_from("vag").expect("vag group");
        assert_eq!(vag.primary, "volkswagen");
        assert_eq!(
            vag.normalized,
            brand_set(&["volkswagen", "audi", "skoda", "seat", "cupra", "porsche"])
        );
        assert!(vag.sql_values.contains("vag"));
        assert!(vag.matches("vag"));
        assert!(vag.matches("VOLKSWAGEN"));
        assert!(vag.matches("audi"));
        assert!(!vag.matches("bmw"));
        assert!(!vag.includes_bmw());
        for raw in [" vag ", "VAG", "VaG"] {
            assert_eq!(
                brand_filter_from(raw).expect("vag variants").normalized,
                vag.normalized
            );
        }
        // Existing alias `vw` stays exact volkswagen, not the whole VAG group.
        let vw = brand_filter_from("vw").expect("vw alias");
        assert_eq!(vw.normalized, brand_set(&["volkswagen"]));
        assert!(vw.matches("volkswagen"));
        assert!(vw.matches("vag"));
        assert!(!vw.matches("audi"));
        assert!(!vw.includes_bmw());

        // opel <-> gm / vauxhall expands in both directions.
        let opel = brand_filter_from("opel").expect("opel group");
        assert_eq!(opel.normalized, brand_set(&["opel", "gm"]));
        assert_eq!(opel.sql_values, brand_set(&["opel", "gm", "vauxhall"]));
        for raw in ["opel", "OPEL", "gm", "GM", "vauxhall", "Vauxhall"] {
            let filter = brand_filter_from(raw).expect("opel variants");
            assert_eq!(filter.normalized, opel.normalized, "{raw}");
            assert_eq!(filter.sql_values, opel.sql_values, "{raw}");
        }
        for brand in ["opel", "gm", "vauxhall"] {
            assert!(opel.matches(brand), "{brand}");
        }
        assert!(!opel.matches("chevrolet"));

        // fiat -> fiat / alfaromeo / alfa / lancia / stellantis.
        let fiat = brand_filter_from("fiat").expect("fiat group");
        assert_eq!(
            fiat.normalized,
            brand_set(&["fiat", "alfaromeo", "lancia", "stellantis"])
        );
        for brand in ["fiat", "alfaromeo", "alfa", "lancia", "stellantis"] {
            assert!(fiat.sql_values.contains(brand), "{brand}");
            assert!(fiat.matches(brand), "{brand}");
        }
        assert!(!fiat.matches("bmw"));
        // Canonical aliases map alfa romeo -> alfaromeo; listed non-trigger
        // members keep exact single-brand semantics.
        for raw in ["alfa", "alfa romeo", "alfa-romeo", "Alfa_Romeo", "alfaromeo"] {
            let filter = brand_filter_from(raw).expect("alfa aliases");
            assert_eq!(filter.normalized, brand_set(&["alfaromeo"]), "{raw}");
            assert!(filter.matches("alfa"));
            assert!(filter.matches("alfaromeo"));
            assert!(!filter.matches("fiat"), "{raw} must stay exact");
            assert!(!filter.matches("lancia"), "{raw} must stay exact");
        }
        for raw in [
            "lancia",
            "stellantis",
            "peugeot",
            "citroen",
            "ds",
            "audi",
            "dacia",
            "porsche",
        ] {
            let filter = brand_filter_from(raw).expect("single brand");
            let expected = normalize_brand_alias(raw);
            assert_eq!(filter.normalized, brand_set(&[expected.as_str()]), "{raw}");
        }
        assert!(brand_filter_from("lancia").expect("lancia").matches("lancia"));
        assert!(!brand_filter_from("lancia").expect("lancia").matches("stellantis"));
        assert!(brand_filter_from("stellantis")
            .expect("stellantis")
            .matches("stellantis"));
        assert!(!brand_filter_from("stellantis")
            .expect("stellantis")
            .matches("fiat"));

        // psa -> peugeot / citroen / ds / psa.
        let psa = brand_filter_from("psa").expect("psa group");
        assert_eq!(
            psa.normalized,
            brand_set(&["peugeot", "citroen", "ds", "psa"])
        );
        for brand in ["peugeot", "citroen", "ds", "psa"] {
            assert!(psa.matches(brand), "{brand}");
        }
        assert!(!psa.matches("fiat"));

        // mb <-> mercedes: every alias expands to mercedes + stored mb rows.
        let mb = brand_filter_from("mb").expect("mb group");
        assert_eq!(mb.normalized, brand_set(&["mercedes"]));
        assert!(mb.sql_values.contains("mb"));
        assert!(mb.sql_values.contains("mercedes"));
        for raw in [
            "mb",
            "MB",
            "mercedes",
            "Mercedes",
            "mercedes-benz",
            "Mercedes-Benz",
            "merc",
            "MERC",
        ] {
            let filter = brand_filter_from(raw).expect("mb variants");
            assert_eq!(filter.normalized, mb.normalized, "{raw}");
            assert!(filter.sql_values.contains("mb"), "{raw}");
            assert!(filter.sql_values.contains("mercedes"), "{raw}");
            assert!(filter.matches("mb") && filter.matches("mercedes"), "{raw}");
        }

        // renault -> renault / dacia; dacia itself stays exact.
        let renault = brand_filter_from("renault").expect("renault group");
        assert_eq!(renault.normalized, brand_set(&["renault", "dacia"]));
        assert!(renault.matches("renault") && renault.matches("dacia"));
        let dacia = brand_filter_from("dacia").expect("dacia");
        assert_eq!(dacia.normalized, brand_set(&["dacia"]));
        assert!(!dacia.matches("renault"));

        assert!(brand_filter_from("   ").is_none());
        let unknown = brand_filter_from("  Aston Martin ").expect("unknown brand");
        assert_eq!(unknown.normalized, brand_set(&["astonmartin"]));
        assert!(unknown.matches("astonmartin"));
        for raw in ["bmw", "bimmer"] {
            assert!(brand_filter_from(raw).expect("bmw").includes_bmw(), "{raw}");
        }
        assert!(!brand_filter_from("vag").expect("vag").includes_bmw());
    }

    const PROBE_BRANDS: &[(&str, &str)] = &[
        ("volkswagen", "G0001"),
        ("audi", "G0002"),
        ("skoda", "G0003"),
        ("seat", "G0004"),
        ("cupra", "G0005"),
        ("porsche", "G0006"),
        ("vag", "G0007"),
        ("opel", "G0008"),
        ("gm", "G0009"),
        ("vauxhall", "G0010"),
        ("fiat", "G0011"),
        ("alfaromeo", "G0012"),
        ("alfa", "G0013"),
        ("lancia", "G0014"),
        ("stellantis", "G0015"),
        ("peugeot", "G0016"),
        ("citroen", "G0017"),
        ("ds", "G0018"),
        ("psa", "G0019"),
        ("mercedes", "G0020"),
        ("mb", "G0021"),
        ("renault", "G0022"),
        ("dacia", "G0023"),
        ("bmw", "G0024"),
    ];

    fn install_brand_group_probe_fixture(db_path: &Path) {
        let conn = rusqlite::Connection::open(db_path).expect("open probe fixture");
        for (brand, _code) in PROBE_BRANDS {
            let dtc_source = format!("data/test/brand_group_probe/{brand}/dtcs.json");
            conn.execute(
                "INSERT INTO dtcs(code, brand, title, description, source, confidence, vehicle_verified) \
                 VALUES ('Z9999', ?1, ?2, ?3, ?4, 'imported_unverified', 0)",
                rusqlite::params![
                    brand,
                    format!("GroupProbe DTC {brand}"),
                    format!("GroupProbe DTC description {brand}"),
                    dtc_source,
                ],
            )
            .expect("insert probe dtc");
            let ecu_source = format!("data/test/brand_group_probe/{brand}/ecus.json");
            conn.execute(
                "INSERT INTO ecus(kind, identifier, name, brand, source, confidence, vehicle_verified) \
                 VALUES ('test_ecu', 'ECU_GROUP', ?1, ?2, ?3, 'imported_unverified', 0)",
                rusqlite::params![
                    format!("GroupProbeECU {brand}"),
                    brand,
                    ecu_source,
                ],
            )
            .expect("insert probe ecu");
            let did_source = format!("data/test/brand_group_probe/{brand}/dids.json");
            conn.execute(
                "INSERT INTO dids_pids(kind, identifier, name, description, brand, source, confidence, vehicle_verified) \
                 VALUES ('test_did', 'DID_GROUP', 'GroupProbeDID', 'GroupProbe DID', ?1, ?2, 'imported_unverified', 0)",
                rusqlite::params![brand, did_source],
            )
            .expect("insert probe did");
            let proxi_source = format!("data/test/brand_group_probe/{brand}/proxi.json");
            conn.execute(
                "INSERT INTO proxi_coding(kind, identifier, brand, byte_index, feature, source, confidence, vehicle_verified) \
                 VALUES ('proxi_byte', ?1, ?2, 7, ?3, ?4, 'imported_unverified', 0)",
                rusqlite::params![
                    format!("PROXI_GROUP_{brand}"),
                    brand,
                    format!("GroupProbe Proxi {brand}"),
                    proxi_source,
                ],
            )
            .expect("insert probe proxi");
            let routine_source = format!("data/test/brand_group_probe/{brand}/routines.json");
            conn.execute(
                "INSERT INTO routines(kind, identifier, name, brand, source, confidence, vehicle_verified) \
                 VALUES ('test_routine', 'ROUTINE_GROUP', ?1, ?2, ?3, 'imported_unverified', 0)",
                rusqlite::params![
                    format!("GroupProbeRoutine {brand}"),
                    brand,
                    routine_source,
                ],
            )
            .expect("insert probe routine");
        }
        conn.execute_batch(
            "INSERT INTO dtcs_fts(dtcs_fts) VALUES('rebuild'); \
             INSERT INTO ecus_fts(ecus_fts) VALUES('rebuild'); \
             INSERT INTO dids_pids_fts(dids_pids_fts) VALUES('rebuild'); \
             INSERT INTO proxi_coding_fts(proxi_coding_fts) VALUES('rebuild');",
        )
        .expect("rebuild probe FTS indexes");
    }

    fn probe_dtc_brands(db: &UnifiedDb, brand: &str) -> BTreeSet<String> {
        db.lookup_dtc("Z9999", Some(brand))
            .expect("probe lookup_dtc")
            .into_iter()
            .map(|row| row.brand)
            .collect()
    }

    fn probe_search_brands(
        db: &UnifiedDb,
        brand: &str,
        kind: &str,
        limit: usize,
    ) -> BTreeSet<String> {
        db.search_unified("GroupProbe", Some(brand), Some(kind), limit)
            .expect("probe search_unified")
            .into_iter()
            .map(|hit| hit.brand)
            .collect()
    }

    #[test]
    fn brand_group_filters_work_across_unified_query_apis() {
        let db_path = copy_mini_fixture("brand_groups");
        install_brand_group_probe_fixture(&db_path);
        let db = UnifiedDb::open_read_only(&db_path).expect("open probe fixture");
        assert!(!db.bmw_sqlite_attached());

        // lookup_dtc group expansion (stored alias-brand rows included).
        let vag_raw = brand_set(&[
            "volkswagen",
            "audi",
            "skoda",
            "seat",
            "cupra",
            "porsche",
            "vag",
        ]);
        assert_eq!(probe_dtc_brands(&db, "vag"), vag_raw);
        assert_eq!(probe_dtc_brands(&db, " VAG "), vag_raw);
        assert_eq!(
            probe_dtc_brands(&db, "vw"),
            brand_set(&["volkswagen", "vag"])
        );
        let opel_raw = brand_set(&["opel", "gm", "vauxhall"]);
        for alias in ["opel", "OPEL", "gm", "vauxhall"] {
            assert_eq!(probe_dtc_brands(&db, alias), opel_raw, "{alias}");
        }
        let fiat_raw = brand_set(&["fiat", "alfaromeo", "alfa", "lancia", "stellantis"]);
        assert_eq!(probe_dtc_brands(&db, "fiat"), fiat_raw);
        assert_eq!(probe_dtc_brands(&db, "FIAT"), fiat_raw);
        assert_eq!(
            probe_dtc_brands(&db, "alfa"),
            brand_set(&["alfa", "alfaromeo"])
        );
        assert_eq!(
            probe_dtc_brands(&db, "alfa romeo"),
            brand_set(&["alfa", "alfaromeo"])
        );
        assert_eq!(probe_dtc_brands(&db, "alfa-romeo"), brand_set(&["alfa", "alfaromeo"]));
        assert_eq!(probe_dtc_brands(&db, "lancia"), brand_set(&["lancia"]));
        assert_eq!(
            probe_dtc_brands(&db, "stellantis"),
            brand_set(&["stellantis"])
        );
        assert_eq!(
            probe_dtc_brands(&db, "psa"),
            brand_set(&["peugeot", "citroen", "ds", "psa"])
        );
        for alias in ["mb", "mercedes", "Mercedes-Benz", "merc"] {
            assert_eq!(
                probe_dtc_brands(&db, alias),
                brand_set(&["mercedes", "mb"]),
                "{alias}"
            );
        }
        assert_eq!(
            probe_dtc_brands(&db, "renault"),
            brand_set(&["renault", "dacia"])
        );
        assert_eq!(probe_dtc_brands(&db, "dacia"), brand_set(&["dacia"]));
        assert_eq!(probe_dtc_brands(&db, "audi"), brand_set(&["audi"]));
        assert_eq!(probe_dtc_brands(&db, "bmw"), brand_set(&["bmw"]));
        assert!(db
            .lookup_dtc("Z9999", Some("virgin-no-such-brand"))
            .expect("unknown brand")
            .is_empty());

        // routines_for matches the same group sets and keeps ordering stable.
        let routine_brands = |brand: &str| -> BTreeSet<String> {
            db.routines_for(Some(brand))
                .expect("probe routines_for")
                .into_iter()
                .map(|row| row.brand)
                .collect()
        };
        assert_eq!(routine_brands("vag"), vag_raw);
        assert_eq!(routine_brands("opel"), opel_raw);
        assert_eq!(routine_brands("gm"), opel_raw);
        assert_eq!(routine_brands("vauxhall"), opel_raw);
        assert_eq!(routine_brands("fiat"), fiat_raw);
        assert_eq!(
            routine_brands("psa"),
            brand_set(&["peugeot", "citroen", "ds", "psa"])
        );
        for alias in ["mb", "mercedes", "mercedes-benz", "merc"] {
            assert_eq!(
                routine_brands(alias),
                brand_set(&["mercedes", "mb"]),
                "{alias}"
            );
        }
        assert_eq!(
            routine_brands("renault"),
            brand_set(&["renault", "dacia"])
        );
        assert_eq!(routine_brands("dacia"), brand_set(&["dacia"]));
        assert!(db
            .routines_for(Some("virgin-no-such-brand"))
            .expect("unknown brand")
            .is_empty());
        assert!(db.routines_for(Some("")).expect("blank brand").is_empty());

        // proxi_for_brand expands groups; proxi_bytes remains the unfiltered API.
        let proxi_brands = |brand: &str| -> BTreeSet<String> {
            db.proxi_for_brand(Some(7), Some(brand))
                .expect("probe proxi_for_brand")
                .into_iter()
                .map(|row| row.brand)
                .collect()
        };
        assert_eq!(proxi_brands("vag"), vag_raw);
        assert_eq!(proxi_brands("opel"), opel_raw);
        assert_eq!(proxi_brands("gm"), opel_raw);
        assert_eq!(proxi_brands("vauxhall"), opel_raw);
        assert_eq!(proxi_brands("fiat"), fiat_raw);
        assert_eq!(
            proxi_brands("psa"),
            brand_set(&["peugeot", "citroen", "ds", "psa"])
        );
        for alias in ["mb", "mercedes", "mercedes-benz", "merc"] {
            assert_eq!(
                proxi_brands(alias),
                brand_set(&["mercedes", "mb"]),
                "{alias}"
            );
        }
        assert_eq!(
            proxi_brands("renault"),
            brand_set(&["renault", "dacia"])
        );
        assert_eq!(proxi_brands("dacia"), brand_set(&["dacia"]));
        let all_proxi = db.proxi_bytes(Some(7)).expect("all probe proxi");
        assert_eq!(
            all_proxi.len(),
            PROBE_BRANDS.len(),
            "proxi_bytes must stay unfiltered"
        );
        assert_eq!(
            db.proxi_for_brand(Some(7), None)
                .expect("proxi_for_brand none")
                .len(),
            all_proxi.len()
        );
        assert!(db
            .proxi_for_brand(Some(7), Some("virgin-no-such-brand"))
            .expect("unknown proxi brand")
            .is_empty());

        // vehicle_summary aggregates every brand in the group.
        let vag_summary = db.vehicle_summary("vag").expect("vag summary");
        assert_eq!(vag_summary.brand, "vag");
        assert_eq!(vag_summary.ecu_count, 7);
        assert_eq!(vag_summary.dtc_count, 7);
        assert_eq!(vag_summary.did_count, 7);
        assert_eq!(vag_summary.proxi_count, 7);
        assert_eq!(vag_summary.routine_count, 7);
        for hit in vag_summary
            .sample_ecus
            .iter()
            .chain(&vag_summary.sample_dtcs)
            .chain(&vag_summary.sample_dids)
            .chain(&vag_summary.sample_proxi)
        {
            assert!(vag_raw.contains(&hit.brand), "{hit:?}");
            assert!(!hit.vehicle_verified);
        }
        let opel_summary = db.vehicle_summary("gm").expect("gm summary");
        assert_eq!(opel_summary.brand, "gm");
        assert_eq!(opel_summary.ecu_count, 3);
        assert_eq!(opel_summary.dtc_count, 3);
        assert_eq!(opel_summary.did_count, 3);
        assert_eq!(opel_summary.proxi_count, 3);
        assert_eq!(opel_summary.routine_count, 3);
        let fiat_summary = db.vehicle_summary("fiat").expect("fiat summary");
        assert_eq!(fiat_summary.brand, "fiat");
        assert_eq!(fiat_summary.ecu_count, 5);
        assert_eq!(fiat_summary.dtc_count, 5);
        assert_eq!(fiat_summary.did_count, 5);
        assert_eq!(fiat_summary.proxi_count, 5);
        assert_eq!(fiat_summary.routine_count, 5);
        for hit in fiat_summary
            .sample_ecus
            .iter()
            .chain(&fiat_summary.sample_dtcs)
            .chain(&fiat_summary.sample_dids)
            .chain(&fiat_summary.sample_proxi)
        {
            assert!(fiat_raw.contains(&hit.brand), "{hit:?}");
        }
        let psa_summary = db.vehicle_summary("psa").expect("psa summary");
        assert_eq!(psa_summary.ecu_count, 4);
        assert_eq!(psa_summary.routine_count, 4);
        let mb_summary = db.vehicle_summary("mb").expect("mb summary");
        assert_eq!(mb_summary.brand, "mb");
        assert_eq!(mb_summary.ecu_count, 2);
        assert_eq!(mb_summary.dtc_count, 2);
        assert_eq!(mb_summary.routine_count, 2);
        let renault_group = db.vehicle_summary("renault").expect("renault summary");
        let dacia_only = db.vehicle_summary("dacia").expect("dacia summary");
        assert_eq!(dacia_only.ecu_count, 1);
        assert_eq!(dacia_only.dtc_count, 1);
        assert_eq!(dacia_only.routine_count, 1);
        assert!(renault_group.ecu_count >= dacia_only.ecu_count + 2);
        assert!(renault_group.dtc_count >= dacia_only.dtc_count + 2);
        assert!(renault_group.routine_count > dacia_only.routine_count);
        let single_audi = db.vehicle_summary("audi").expect("audi summary");
        assert_eq!(single_audi.ecu_count, 1);
        assert_eq!(single_audi.routine_count, 1);
        assert_eq!(single_audi.proxi_count, 1);
        let blank_summary = db.vehicle_summary("   ").expect("blank summary");
        assert_eq!(blank_summary.ecu_count, 0);

        // search_unified applies the same group semantics to FTS hits, with
        // ranking/dedup/limit deterministic and attached BMW excluded.
        assert_eq!(probe_search_brands(&db, "vag", "dtc", 50), vag_raw);
        assert_eq!(probe_search_brands(&db, "VAG", "dtc", 50), vag_raw);
        let vag_limited = db
            .search_unified("GroupProbe", Some("vag"), Some("dtc"), 3)
            .expect("limited group search");
        assert_eq!(vag_limited.len(), 3);
        assert!(vag_limited
            .iter()
            .all(|hit| hit.kind == "dtcs" && vag_raw.contains(&hit.brand)));
        let vag_limited_again = db
            .search_unified("GroupProbe", Some("vag"), Some("dtcs"), 3)
            .expect("limited group search again");
        assert_eq!(vag_limited, vag_limited_again);
        assert_eq!(
            probe_search_brands(&db, "vw", "dtc", 50),
            brand_set(&["volkswagen", "vag"])
        );
        for alias in ["opel", "gm", "vauxhall"] {
            assert_eq!(probe_search_brands(&db, alias, "dtc", 50), opel_raw, "{alias}");
        }
        assert_eq!(probe_search_brands(&db, "fiat", "dtc", 50), fiat_raw);
        assert_eq!(
            probe_search_brands(&db, "alfa", "dtc", 50),
            brand_set(&["alfa", "alfaromeo"])
        );
        assert_eq!(
            probe_search_brands(&db, "lancia", "dtc", 50),
            brand_set(&["lancia"])
        );
        assert_eq!(
            probe_search_brands(&db, "stellantis", "dtc", 50),
            brand_set(&["stellantis"])
        );
        assert_eq!(
            probe_search_brands(&db, "psa", "dtc", 50),
            brand_set(&["peugeot", "citroen", "ds", "psa"])
        );
        for alias in ["mb", "mercedes", "Mercedes-Benz", "merc"] {
            assert_eq!(
                probe_search_brands(&db, alias, "dtc", 50),
                brand_set(&["mercedes", "mb"]),
                "{alias}"
            );
        }
        assert_eq!(
            probe_search_brands(&db, "renault", "dtc", 50),
            brand_set(&["renault", "dacia"])
        );
        assert_eq!(
            probe_search_brands(&db, "dacia", "dtc", 50),
            brand_set(&["dacia"])
        );
        assert_eq!(
            probe_search_brands(&db, "bmw", "dtc", 50),
            brand_set(&["bmw"])
        );
        assert!(db
            .search_unified("GroupProbe", Some("vag"), Some("dtc"), 50)
            .expect("vag search")
            .iter()
            .all(|hit| !hit.kind.starts_with("bmw_") && !hit.vehicle_verified));
        assert!(db
            .search_unified("GroupProbe", Some("virgin-no-such-brand"), Some("dtc"), 50)
            .expect("unknown brand search")
            .is_empty());

        drop(db);
        let _ = fs::remove_file(&db_path);
    }

    #[test]
    fn brand_group_filters_real_db_smoke_when_present() {
        let Some(db) = real_db() else {
            return;
        };
        let vag = db.lookup_dtc("B1000", Some("vag")).expect("vag B1000");
        assert!(!vag.is_empty());
        assert!(vag
            .iter()
            .all(|row| BRAND_GROUP_VAG.contains(&row.brand.as_str())
                || row.brand == "vag"));
        assert!(vag.iter().any(|row| row.brand == "vag"));
        assert!(vag.iter().all(|row| !row.vehicle_verified));

        let fiat = db.lookup_dtc("P0100", Some("fiat")).expect("fiat P0100");
        assert!(fiat.iter().all(|row| BRAND_GROUP_FIAT.contains(&row.brand.as_str())));
        assert!(fiat.iter().any(|row| row.brand == "fiat"));
        let fiat_stellantis = db
            .lookup_dtc("P0100", Some("stellantis"))
            .expect("stellantis P0100");
        if !fiat_stellantis.is_empty() {
            assert!(fiat.iter().any(|row| row.brand == "stellantis"));
        }
        assert!(!fiat
            .iter()
            .any(|row| normalize_brand_alias(&row.brand) == "bmw"));

        let opel_brands: BTreeSet<String> = db
            .lookup_dtc("B1000", Some("opel"))
            .expect("opel B1000")
            .into_iter()
            .map(|row| row.brand)
            .collect();
        for alias in ["gm", "vauxhall"] {
            let alias_brands: BTreeSet<String> = db
                .lookup_dtc("B1000", Some(alias))
                .expect("opel alias B1000")
                .into_iter()
                .map(|row| row.brand)
                .collect();
            assert_eq!(opel_brands, alias_brands, "{alias}");
        }
        assert!(opel_brands.iter().all(|brand| BRAND_GROUP_OPEL.contains(&brand.as_str())));

        let mb_brands: BTreeSet<String> = db
            .lookup_dtc("B1000", Some("mb"))
            .expect("mb B1000")
            .into_iter()
            .map(|row| row.brand)
            .collect();
        for alias in ["mercedes", "mercedes-benz", "merc"] {
            let alias_brands: BTreeSet<String> = db
                .lookup_dtc("B1000", Some(alias))
                .expect("mercedes alias B1000")
                .into_iter()
                .map(|row| row.brand)
                .collect();
            assert_eq!(mb_brands, alias_brands, "{alias}");
        }
        assert!(mb_brands
            .iter()
            .all(|brand| brand == "mercedes" || brand == "mb"));

        let psa_routines = db.routines_for(Some("psa")).expect("psa routines");
        assert!(!psa_routines.is_empty());
        let psa_brands: BTreeSet<&str> = psa_routines.iter().map(|row| row.brand.as_str()).collect();
        assert!(psa_brands
            .iter()
            .all(|brand| BRAND_GROUP_PSA.contains(brand)));
        assert!(db.routines_for(Some("dacia")).expect("dacia routines")
            .iter()
            .all(|row| row.brand == "dacia"));
        assert!(db.routines_for(Some("renault")).expect("renault routines")
            .iter()
            .any(|row| row.brand == "dacia"));

        let vag_summary = db.vehicle_summary("vag").expect("vag summary");
        let vw_summary = db.vehicle_summary("volkswagen").expect("vw summary");
        assert!(vag_summary.ecu_count >= vw_summary.ecu_count);
        assert!(vag_summary.dtc_count >= vw_summary.dtc_count);
        assert!(vag_summary.sample_dtcs.iter().all(|hit| {
            BRAND_GROUP_VAG.contains(&hit.brand.as_str()) || hit.brand == "vag"
        }));
        let fiat_summary = db.vehicle_summary("fiat").expect("fiat summary");
        assert!(fiat_summary.dtc_count >= 747);
        assert!(fiat_summary.sample_dtcs.iter().all(|hit| {
            BRAND_GROUP_FIAT.contains(&hit.brand.as_str())
        }));
    }

    #[test]
    fn ecu_topology_for_brand_reads_fixture_and_expands_aliases() {
        let db_path = copy_mini_fixture("ecu_topology");
        let db = UnifiedDb::open_read_only(&db_path).expect("open topology fixture");

        let vag = db.ecu_topology_for_brand("vag").expect("vag topology");
        assert_eq!(vag.len(), 1);
        assert_eq!(vag[0].brand, "volkswagen");
        assert_eq!(vag[0].ecu_name, "Gateway");
        assert_eq!((vag[0].tx_id, vag[0].rx_id), (0x710, 0x77A));
        assert_eq!(vag[0].addressing, "11bit");
        assert!(!vag[0].vehicle_verified);
        assert_eq!(vag[0].tx_hex(), "0x710");
        // vw alias resolves to volkswagen as well.
        assert_eq!(db.ecu_topology_for_brand("vw").expect("vw").len(), 1);

        // renault group includes renault + dacia rows; fixture has 2 renault rows.
        let renault = db.ecu_topology_for_brand("renault").expect("renault");
        assert_eq!(renault.len(), 2);
        assert!(renault.iter().all(|r| r.brand == "renault"));
        assert_eq!(db.ecu_topology_for_brand("dacia").expect("dacia").len(), 0);

        // fiat group includes alfaromeo 29-bit rows; both addressings intact.
        let fiat = db.ecu_topology_for_brand("fiat").expect("fiat group");
        assert_eq!(fiat.len(), 2);
        assert!(fiat.iter().all(|r| r.addressing == "29bit"));
        assert!(fiat.iter().all(|r| r.tx_id == 0x18DA10F1 && r.rx_id == 0x18DAF110));
        assert!(fiat.iter().all(|r| r.tx_hex() == "0x18DA10F1"));
        let alfa = db.ecu_topology_for_brand("alfa").expect("alfa alias");
        assert_eq!(alfa.len(), 1);
        assert_eq!(alfa[0].brand, "alfaromeo");

        // BMW extended addressing and JSON serialization proof.
        let bmw = db.ecu_topology_for_brand("bimmer").expect("bmw alias");
        assert_eq!(bmw.len(), 1);
        assert_eq!(bmw[0].addressing, "bmw_ext");
        assert_eq!((bmw[0].tx_id, bmw[0].rx_id), (0x6F1, 0x612));
        assert_json_roundtrip(&bmw[0].to_json());

        // blank/unknown brand returns empty, never errors.
        assert!(db.ecu_topology_for_brand("  ").expect("blank").is_empty());
        assert!(db.ecu_topology_for_brand("unknownbrand").expect("unknown").is_empty());

        // Real DB (when present) must carry the curated topology.
        if let Some(real) = real_db() {
            if let Ok(vag_real) = real.ecu_topology_for_brand("vag") {
                if !vag_real.is_empty() {
                    assert!(vag_real.len() >= 90, "vag rows {}", vag_real.len());
                    assert!(vag_real.iter().all(|r| !r.vehicle_verified));
                    assert!(vag_real.iter().any(|r| r.tx_id == 0x710 && r.rx_id == 0x77A));
                }
            }
        }
        let _ = fs::remove_file(&db_path);
    }

    #[test]
    fn live_dids_for_brand_reads_fixture_and_expands_aliases() {
        let db_path = copy_mini_fixture("live_dids");
        let db = UnifiedDb::open_read_only(&db_path).expect("open live-did fixture");

        let rows = db
            .live_dids_for_brand("renault", "010C", 25)
            .expect("renault 010C");
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].kind, "obd_pid");
        assert_eq!(rows[0].identifier, "010C");
        assert_eq!(rows[0].name.as_deref(), Some("Engine speed"));
        assert_eq!(rows[0].formula.as_deref(), Some("((A*256)+B)/4"));
        assert_eq!(rows[0].unit.as_deref(), Some("rpm"));
        assert_eq!(rows[0].brand, "renault");
        assert_eq!(rows[0].license, "CC0-1.0");
        assert!(!rows[0].vehicle_verified);
        assert_json_roundtrip(&rows[0].to_json());

        let text = db
            .live_dids_for_brand("renault", "engine speed", 25)
            .expect("text query");
        assert_eq!(text, rows);
        let prefixed = db
            .live_dids_for_brand("renault", " 0x010c ", 25)
            .expect("0x query");
        assert_eq!(prefixed, rows);
        assert_eq!(
            db.live_dids_for_brand("renault", "010C", 0)
                .expect("limit 0 clamps to 1")
                .len(),
            1
        );
        assert!(db
            .live_dids_for_brand("unknownbrand", "010C", 25)
            .expect("unknown brand")
            .is_empty());
        assert!(db
            .live_dids_for_brand("renault", "   ", 25)
            .expect("blank query")
            .is_empty());

        // Group/alias expansion: renault includes dacia rows and alfa resolves
        // to alfaromeo.
        let conn = rusqlite::Connection::open(&db_path).expect("open fixture for inserts");
        conn.execute(
            "INSERT INTO dids_pids(kind, identifier, name, brand, unit, formula, \
             source, confidence, vehicle_verified) \
             VALUES ('test_did', 'BEEF', 'Dacia test value', 'dacia', 'km/h', 'A', \
             'test-fixture', 'imported_unverified', 0)",
            [],
        )
        .expect("insert dacia row");
        conn.execute(
            "INSERT INTO dids_pids(kind, identifier, name, brand, unit, formula, \
             source, confidence, vehicle_verified) \
             VALUES ('test_did', 'DA10F1:221000:34', 'Motor rpm', 'alfaromeo', 'rpm', \
             '((A*256)+B)/4', 'test-fixture', 'imported_unverified', 0)",
            [],
        )
        .expect("insert alfa row");
        drop(conn);

        let group = db
            .live_dids_for_brand("renault", "BEEF", 25)
            .expect("renault group includes dacia");
        assert_eq!(group.len(), 1);
        assert_eq!(group[0].brand, "dacia");
        let alias = db
            .live_dids_for_brand("alfa", "221000", 25)
            .expect("alfa alias");
        assert_eq!(alias.len(), 1);
        assert_eq!(alias[0].identifier, "DA10F1:221000:34");
        assert_eq!(alias[0].formula.as_deref(), Some("((A*256)+B)/4"));

        // Real DB (when present and rebuilt with WP25 tables) must resolve
        // Alfa 22 10 00 to the CarScanner PID with the Torque RPM formula.
        if let Some(real) = real_db() {
            // WP33 re-branded 223 Alfa Giulia/Stelvio Fiat-TR rows to
            // alfaromeo; use the max limit so the exact 221000 fiat_uds_pid
            // row does not push the CarScanner PID out of the top-20 window.
            if let Ok(alfa_real) = real.live_dids_for_brand("alfa", "221000", 200) {
                if !alfa_real.is_empty() {
                    assert!(alfa_real.iter().any(|row| {
                        row.kind == "alfa_carscanner_pid"
                            && row.formula.as_deref() == Some("((A*256)+B)/4")
                    }));
                }
            }
        }
        let _ = fs::remove_file(&db_path);
    }

    #[test]
    fn lookup_did_handles_prefixes_brand_priority_and_fallbacks() {
        let db_path = copy_mini_fixture("wp27_lookup_did");
        {
            let conn = rusqlite::Connection::open(&db_path).expect("open fixture for inserts");
            let inserts = [
                // Same DID under VAG first (lower id), then Renault: Renault
                // must win for a Renault lookup even though its id is larger.
                ("fixture_did", "0X18E4", "VAG rail pressure", "volkswagen", "bar",
                 "{\"kind\":\"uint16_be\",\"scale\":0.1,\"unit\":\"bar\"}",
                 "fixture-vag"),
                ("fixture_did", "18E4", "Rail pressure", "renault", "bar",
                 "{\"kind\":\"uint16_be\",\"scale\":0.1,\"unit\":\"bar\"}",
                 "fixture-renault"),
                ("fixture_did", "0x18e5", "Rail temperature", "renault", "°C",
                 "(raw * 0.1) - 40", "fixture-renault"),
                ("fixture_did", "18E6", "Key value intake", "renault", "kPa",
                 "service=0x22; scale=1.0/4.0; offset=0", "fixture-renault"),
                ("fixture_did", "2218E7", "Service request style", "renault", "rpm",
                 "((A*256)+B)/4", "fixture-renault"),
                // Global fallback row (brand not in Renault group).
                ("fixture_did", "18E8", "Fiat-only generic DID", "fiat", "V",
                 "uint16_be", "fixture-fiat"),
            ];
            for (kind, identifier, name, brand, unit, formula, source) in inserts {
                conn.execute(
                    "INSERT INTO dids_pids(kind, identifier, name, description, brand, \
                     unit, formula, source, confidence, vehicle_verified) \
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, 'imported_unverified', 0)",
                    rusqlite::params![
                        kind,
                        identifier,
                        name,
                        format!("{name} description"),
                        brand,
                        unit,
                        formula,
                        source,
                    ],
                )
                .expect("insert fixture DID row");
            }
        }
        let meta_before = fs::metadata(&db_path).expect("fixture metadata");
        let (len_before, mtime_before) = (meta_before.len(), meta_before.modified().unwrap());
        let db = UnifiedDb::open_read_only(&db_path).expect("open fixture read-only");

        let renault = db
            .lookup_did("renault", 0x18E4)
            .expect("lookup renault 18E4")
            .expect("renault row");
        assert_eq!(renault.brand, "renault");
        assert_eq!(renault.name.as_deref(), Some("Rail pressure"));
        assert_eq!(renault.unit.as_deref(), Some("bar"));
        assert_eq!(
            renault.formula.as_deref(),
            Some("{\"kind\":\"uint16_be\",\"scale\":0.1,\"unit\":\"bar\"}")
        );
        assert_eq!(renault.source, "fixture-renault");
        assert!(!renault.vehicle_verified);

        // 4-hex, 0x, 0X, mixed-case and 22-prefixed identifier forms resolve
        // to the same brand-prioritized row.
        for form in ["18E4", "18e4", "0x18E4", "0X18E4", "0x18E4", "2218E4"] {
            let row = db
                .lookup_did_identifier("renault", form)
                .expect("lookup identifier")
                .unwrap_or_else(|| panic!("no row for form {form}"));
            assert_eq!(row.brand, "renault", "{form}");
            assert_eq!(row.identifier, "18E4", "{form}");
            assert_eq!(row.name.as_deref(), Some("Rail pressure"), "{form}");
        }
        // VAG group picks the Volkswagen row (stored as 0X18E4).
        let vag = db
            .lookup_did_identifier("vag", "18E4")
            .expect("vag lookup")
            .expect("vag row");
        assert_eq!(vag.brand, "volkswagen");
        assert_eq!(vag.name.as_deref(), Some("VAG rail pressure"));

        // Prefixed mixed-case identifier and 22-service form lookups.
        let temp = db
            .lookup_did_identifier("renault", "0X18E5")
            .expect("temp lookup")
            .expect("temp row");
        assert_eq!(temp.name.as_deref(), Some("Rail temperature"));
        assert_eq!(temp.identifier, "0x18e5");
        let service = db
            .lookup_did_identifier("renault", "2218E7")
            .expect("service style lookup")
            .expect("service style row");
        assert_eq!(service.name.as_deref(), Some("Service request style"));

        // Unknown DID in brand has no global match -> None; brandless or
        // malformed queries return None without error.
        assert!(db.lookup_did("renault", 0x9999).expect("unknown did").is_none());
        assert!(db
            .lookup_did_identifier("renault", "0x12")
            .expect("bad identifier")
            .is_none());
        assert!(db.lookup_did("   ", 0x18E4).expect("blank brand").is_none());

        // Brand-prioritized fallback still resolves rows from other brands
        // while preserving their original provenance.
        let global = db
            .lookup_did("renault", 0x18E8)
            .expect("global fallback")
            .expect("global row");
        assert_eq!(global.brand, "fiat");
        assert_eq!(global.name.as_deref(), Some("Fiat-only generic DID"));
        assert_eq!(global.source, "fixture-fiat");
        assert!(!global.vehicle_verified);

        // Read-only proof: the fixture copy was not modified by lookups.
        let meta_after = fs::metadata(&db_path).expect("fixture metadata after");
        assert_eq!(meta_after.len(), len_before);
        assert_eq!(meta_after.modified().unwrap(), mtime_before);
        drop(db);
        let _ = fs::remove_file(&db_path);
    }

    #[test]
    fn decode_did_value_covers_torque_json_key_value_and_raw_fallbacks() {
        // Torque expression over bytes A/B: 0C30 = 3120 / 4 = 780 rpm.
        let torque = decode_did_value(&[0x0C, 0x30], Some("((A*256)+B)/4"), Some("rpm"));
        assert_eq!(torque.value, Some(780.0));
        assert_eq!(torque.text, "780");
        assert_eq!(torque.unit.as_deref(), Some("rpm"));
        assert!(torque.formula_error.is_none());

        // JSON typed formula with scale/unit.
        let json = decode_did_value(
            &[0x0F, 0xA0],
            Some("{\"kind\":\"uint16_be\",\"scale\":0.1,\"unit\":\"bar\"}"),
            None,
        );
        assert_eq!(json.value, Some(400.0));
        assert_eq!(json.text, "400");
        assert_eq!(json.unit.as_deref(), Some("bar"));
        assert!(json.formula_error.is_none());

        // Key-value style with explicit scale/offset.
        let kv = decode_did_value(
            &[0x64],
            Some("service=0x22; scale=0.1; offset=-40"),
            Some("°C"),
        );
        assert_eq!(kv.value, Some(-30.0));
        assert_eq!(kv.unit.as_deref(), Some("°C"));

        // `raw`-word expression (big-endian integer of first bytes).
        let raw_expr = decode_did_value(&[0x04, 0xD2], Some("(raw * .1) + 0"), None);
        assert_eq!(raw_expr.value, Some(123.4));
        assert_eq!(raw_expr.text, "123.4");

        // Raw hex / ASCII fallback when no formula is present.
        let hex_fallback = decode_did_value(&[0xDE, 0xAD], None, None);
        assert_eq!(hex_fallback.value, None);
        assert_eq!(hex_fallback.text, "DEAD");
        assert!(hex_fallback.formula_error.is_none());
        let ascii_fallback = decode_did_value(b"RAIL", Some(""), None);
        assert_eq!(ascii_fallback.value, None);
        assert_eq!(ascii_fallback.text, "RAIL");

        // Bad formula never panics; raw hex plus formula_error preserved.
        let bad = decode_did_value(&[0x01, 0x02], Some("{\"kind\":\"mystery\"}"), None);
        assert_eq!(bad.value, None);
        assert_eq!(bad.text, "0102");
        assert!(bad
            .formula_error
            .as_deref()
            .is_some_and(|err| err.contains("unsupported formula kind")));

        // Decode through LiveDidRow helper uses row formula/unit.
        let row = LiveDidRow {
            kind: "fixture_did".into(),
            identifier: "18E4".into(),
            name: Some("Rail pressure".into()),
            description: None,
            brand: "renault".into(),
            header: None,
            ecu: None,
            unit: Some("bar".into()),
            formula: Some("{\"kind\":\"uint16_be\",\"scale\":0.1}".into()),
            min_value: None,
            max_value: None,
            extra: "{}".into(),
            source: "fixture".into(),
            license: "CC0-1.0".into(),
            confidence: "imported_unverified".into(),
            vehicle_verified: false,
            verification: None,
        };
        let decoded = row.decode_bytes(&[0x0F, 0xA0]);
        assert_eq!(decoded.value, Some(400.0));
        assert_eq!(decoded.unit.as_deref(), Some("bar"));
    }

    #[allow(clippy::too_many_arguments)]
    fn insert_overlay_record(
        conn: &Connection,
        kind: &str,
        identifier: &str,
        brand: &str,
        vin: &str,
        verified_at: &str,
        session_sha256: &str,
        data_hex: &str,
    ) {
        conn.execute(
            "INSERT INTO verified_records \
             (kind, identifier, brand, vin, verified_at, session_sha256, evidence_json, data_hex) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, '{}', ?7)",
            rusqlite::params![
                kind,
                identifier,
                brand,
                vin,
                verified_at,
                session_sha256,
                data_hex
            ],
        )
        .expect("insert verified record");
    }

    #[test]
    fn verified_overlay_attach_marks_only_proven_records_read_only() {
        let dir = unique_temp_dir("verified_overlay");
        fs::create_dir_all(&dir).expect("mkdir overlay test dir");
        let db_path = dir.join("unified.sqlite");
        fs::copy(mini_fixture_path(), &db_path).expect("copy mini fixture");
        {
            let conn = Connection::open(&db_path).expect("open fixture for extra rows");
            conn.execute_batch(
                "INSERT INTO dids_pids(kind, identifier, name, description, brand, unit, formula, \
                    source, confidence, vehicle_verified) \
                 VALUES ('test_did', '010D', 'Engine oil temperature', 'Unproven DID', 'renault', \
                    'C', 'A', 'test-fixture', 'imported_unverified', 0); \
                 INSERT INTO dtcs(code, brand, title, description, source, confidence, vehicle_verified) \
                 VALUES ('P0101', 'renault', 'Unproven DTC', 'Unproven DTC', 'test-fixture', \
                    'imported_unverified', 0); \
                 INSERT INTO dids_pids_fts(dids_pids_fts) VALUES('rebuild'); \
                 INSERT INTO dtcs_fts(dtcs_fts) VALUES('rebuild'); \
                 INSERT INTO ecus_fts(ecus_fts) VALUES('rebuild');",
            )
            .expect("insert extra base rows");
        }
        let base_before = fs::read(&db_path).expect("snapshot base db");
        let overlay_path = dir.join(VERIFIED_OVERLAY_FILENAME);
        let session_sha = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
        {
            let conn = Connection::open(&overlay_path).expect("create overlay");
            init_verified_overlay_schema(&conn).expect("overlay schema");
            conn.execute(
                "INSERT INTO verified_sessions \
                 (session_sha256, source_path, vin, verified_at, iface, os, adapter, \
                  records_promoted, vehicle_verified) \
                 VALUES (?1, '/tmp/session.jsonl', 'VF1ABC123DE456789', \
                         '2026-12-27T12:00:00Z', 'can0', 'linux', NULL, 4, 1)",
                rusqlite::params![session_sha],
            )
            .expect("insert verified session");
            for (kind, identifier, data) in [
                ("did", "010C", "0BB8"),
                ("dtc", "P0100", "24"),
                ("topology", "Engine", ""),
                ("ecu", "EMS_VF1", ""),
            ] {
                insert_overlay_record(
                    &conn,
                    kind,
                    identifier,
                    "renault",
                    "VF1ABC123DE456789",
                    "2026-12-27T12:00:00Z",
                    session_sha,
                    data,
                );
            }
        }
        let overlay_before = fs::read(&overlay_path).expect("snapshot overlay db");

        let db = UnifiedDb::open_read_only(&db_path).expect("open with sibling overlay");
        assert!(db.verified_overlay_attached());
        assert_eq!(db.verified_records_count().unwrap(), 4);
        assert!(!db.bmw_sqlite_attached());

        // Proven DID -> vehicle_verified true with VIN/date/session evidence.
        let dids = db
            .live_dids_for_brand("renault", "010C", 25)
            .expect("proven DID");
        assert_eq!(dids.len(), 1);
        assert!(dids[0].vehicle_verified, "{:?}", dids[0]);
        let evidence = dids[0].verification.as_ref().expect("did evidence");
        assert_eq!(evidence.vin, "VF1ABC123DE456789");
        assert_eq!(evidence.verified_at, "2026-12-27T12:00:00Z");
        assert_eq!(evidence.session_sha256, session_sha);
        let did_json = dids[0].to_json();
        assert_eq!(did_json.get("vehicle_verified"), Some(&Json::Bool(true)));
        assert_eq!(
            did_json.get("vin").and_then(Json::as_str),
            Some("VF1ABC123DE456789")
        );
        assert_eq!(
            did_json.get("verified_at").and_then(Json::as_str),
            Some("2026-12-27T12:00:00Z")
        );
        assert_eq!(
            did_json.get("session_sha256").and_then(Json::as_str),
            Some(session_sha)
        );
        // Unproven DID stays false with no evidence fields.
        let unproven_did = db
            .live_dids_for_brand("renault", "010D", 25)
            .expect("unproven DID");
        assert_eq!(unproven_did.len(), 1);
        assert!(!unproven_did[0].vehicle_verified);
        assert!(unproven_did[0].verification.is_none());
        let unproven_json = unproven_did[0].to_json();
        assert_eq!(
            unproven_json.get("vehicle_verified"),
            Some(&Json::Bool(false))
        );
        assert!(unproven_json.get("vin").is_none());

        // Proven DTC vs unproven DTC (base table rows all remain unverified).
        let dtc = db.lookup_dtc("P0100", None).expect("proven DTC");
        assert_eq!(dtc.len(), 1);
        assert!(dtc[0].vehicle_verified);
        let dtc_json = dtc[0].to_json();
        assert_eq!(dtc_json.get("vehicle_verified"), Some(&Json::Bool(true)));
        assert_eq!(
            dtc_json.get("session_sha256").and_then(Json::as_str),
            Some(session_sha)
        );
        let unproven_dtc = db.lookup_dtc("P0101", None).expect("unproven DTC");
        assert_eq!(unproven_dtc.len(), 1);
        assert!(!unproven_dtc[0].vehicle_verified);
        assert!(unproven_dtc[0].to_json().get("vin").is_none());

        // Proven topology row vs unproven row in the same brand.
        let topology = db
            .ecu_topology_for_brand("renault")
            .expect("renault topology");
        let engine = topology
            .iter()
            .find(|row| row.ecu_name == "Engine")
            .expect("Engine topology");
        let uch = topology
            .iter()
            .find(|row| row.ecu_name == "UCH")
            .expect("UCH topology");
        assert!(engine.vehicle_verified);
        assert_eq!(
            engine
                .verification
                .as_ref()
                .map(|ev| ev.vin.as_str()),
            Some("VF1ABC123DE456789")
        );
        assert_eq!(
            engine.to_json().get("vehicle_verified"),
            Some(&Json::Bool(true))
        );
        assert_eq!(
            engine.to_json().get("vin").and_then(Json::as_str),
            Some("VF1ABC123DE456789")
        );
        assert!(!uch.vehicle_verified);
        assert!(uch.to_json().get("vin").is_none());

        // Search hits carry proof for proven identifiers only.
        let did_hits = db
            .search_unified("engine", Some("renault"), Some("did"), 10)
            .expect("did search");
        assert!(did_hits.iter().any(|hit| {
            hit.kind == "dids_pids"
                && hit.identifier == "010C"
                && hit.vehicle_verified
                && hit.to_json().get("vin").and_then(Json::as_str)
                    == Some("VF1ABC123DE456789")
        }));
        assert!(did_hits.iter().any(|hit| {
            hit.kind == "dids_pids"
                && hit.identifier == "010D"
                && !hit.vehicle_verified
                && hit.to_json().get("vin").is_none()
        }));
        let ecu_hits = db
            .search_unified("EMS_VF1", Some("renault"), Some("ecu"), 10)
            .expect("ecu search");
        assert!(ecu_hits.iter().any(|hit| {
            hit.kind == "ecus" && hit.identifier == "EMS_VF1" && hit.vehicle_verified
        }));
        let summary = db.vehicle_summary("renault").expect("summary");
        assert!(summary.vehicle_verified);

        // Base-table proof remains all-zero even while overlay rows are true.
        let stats = db.stats().expect("stats");
        assert_eq!(stats.vehicle_verified_nonzero, 0);
        assert!(stats.all_vehicle_verified_false);
        for table in BASE_TABLES {
            let count: i64 = db
                .conn
                .query_row(
                    &format!("SELECT COUNT(*) FROM {table} WHERE vehicle_verified <> 0"),
                    [],
                    |row| row.get(0),
                )
                .unwrap();
            assert_eq!(count, 0, "base table {table} must stay unverified");
        }

        // Attached overlay schema is strictly read-only.
        assert!(db
            .conn
            .execute("DELETE FROM verified.verified_records", [])
            .is_err());
        assert!(db
            .conn
            .execute(
                "INSERT INTO verified.verified_records \
                 (kind, identifier, brand, vin, verified_at, session_sha256, evidence_json, data_hex) \
                 VALUES ('did', 'FFFF', 'renault', 'VF1ABC123DE456789', '2026-12-27T12:00:00Z', 'x', '{}', '')",
                [],
            )
            .is_err());
        assert!(db.verified_overlay_attached());

        // Base and overlay files stay byte-identical.
        drop(db);
        assert_eq!(fs::read(&db_path).unwrap(), base_before);
        assert_eq!(fs::read(&overlay_path).unwrap(), overlay_before);

        // Missing/garbage/wrong-schema overlays silently fall back to base.
        let cold_dir = unique_temp_dir("verified_overlay_cold");
        fs::create_dir_all(&cold_dir).expect("mkdir cold");
        let cold_db_path = cold_dir.join("unified.sqlite");
        fs::copy(mini_fixture_path(), &cold_db_path).expect("copy cold fixture");
        let cold_before = fs::read(&cold_db_path).unwrap();
        let fresh = UnifiedDb::open_read_only(&cold_db_path).expect("open cold");
        assert!(!fresh.verified_overlay_attached());
        assert_eq!(fresh.verified_records_count().unwrap(), 0);
        assert!(!cold_dir.join(VERIFIED_OVERLAY_FILENAME).exists());
        assert!(!fresh
            .live_dids_for_brand("renault", "010C", 25)
            .unwrap()[0]
            .vehicle_verified);
        drop(fresh);
        assert_eq!(fs::read(&cold_db_path).unwrap(), cold_before);

        let garbage = cold_dir.join(VERIFIED_OVERLAY_FILENAME);
        fs::write(&garbage, b"not a sqlite overlay").unwrap();
        let garbage_before = fs::read(&garbage).unwrap();
        let db = UnifiedDb::open_read_only(&cold_db_path).expect("open with garbage overlay");
        assert!(!db.verified_overlay_attached());
        assert_eq!(db.verified_records_count().unwrap(), 0);
        assert!(!db.lookup_dtc("P0100", None).unwrap()[0].vehicle_verified);
        drop(db);
        assert_eq!(fs::read(&garbage).unwrap(), garbage_before);

        fs::remove_file(&garbage).unwrap();
        {
            let conn = Connection::open(&garbage).unwrap();
            conn.execute_batch("CREATE TABLE other(x INTEGER);").unwrap();
        }
        let db = UnifiedDb::open_read_only(&cold_db_path).expect("open with wrong-schema overlay");
        assert!(!db.verified_overlay_attached());
        assert!(!db.attach_verified_overlay(&cold_dir.join("missing.sqlite")).unwrap());
        drop(db);
        assert_eq!(fs::read(&cold_db_path).unwrap(), cold_before);

        let _ = fs::remove_dir_all(&dir);
        let _ = fs::remove_dir_all(&cold_dir);
    }
}
