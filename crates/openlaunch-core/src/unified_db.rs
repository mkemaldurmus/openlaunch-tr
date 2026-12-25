//! Read-only reader and query layer for the unified SQLite/FTS5 database
//! (`data/openlaunch_unified.sqlite`, WP10/WP12).
//!
//! The database is opened strictly read-only (`SQLITE_OPEN_READ_ONLY`), so no
//! call in this module can mutate the 146 MB unified index. Every returned
//! row keeps its provenance: `source` (the exact local file path),
//! `confidence` (`oem_manual`, `multi_source_confirmed`, `forum_reported` or
//! `imported_unverified`) and `vehicle_verified` (always `false`; no record
//! has been confirmed on a physical vehicle).
//!
//! FTS5 queries are built from alphanumeric tokens only and each token is
//! quoted before being passed to `MATCH`, so arbitrary user input cannot
//! inject FTS5 syntax (`OR`, `NEAR(...)`, `*`, `^`, parentheses, quotes...).
//! An empty or punctuation-only query returns no hits instead of an error.
//!
//! Database absence is a normal, non-panicking outcome: [`default_db_path`]
//! returns `None` when no database is present, and [`UnifiedDb::open_read_only`]
//! returns a clean [`Error`] for missing, unreadable, invalid or incomplete
//! files.

use crate::json::{self, Json};
use crate::transport::{Error, Result};
use rusqlite::{Connection, OpenFlags, Row};
use std::collections::HashSet;
use std::path::{Path, PathBuf};

/// Allowed confidence tiers enforced by the unified DB schema.
pub const CONFIDENCE_TIERS: [&str; 4] = [
    "oem_manual",
    "multi_source_confirmed",
    "forum_reported",
    "imported_unverified",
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
       COALESCE(SUM(CASE WHEN confidence = 'imported_unverified' THEN 1 ELSE 0 END), 0) \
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

// ---------------------------------------------------------------------------
// Public row types
// ---------------------------------------------------------------------------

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
}

impl SearchHit {
    pub fn to_json(&self) -> Json {
        jobj(vec![
            ("kind", jstr(&self.kind)),
            ("identifier", jstr(&self.identifier)),
            ("title", jstr(&self.title)),
            ("description", jstr(&self.description)),
            ("brand", jstr(&self.brand)),
            ("source", jstr(&self.source)),
            ("confidence", jstr(&self.confidence)),
            ("vehicle_verified", Json::Bool(false)),
        ])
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
}

impl DtcRow {
    pub fn to_json(&self) -> Json {
        jobj(vec![
            ("code", jstr(&self.code)),
            ("brand", jstr(&self.brand)),
            ("title", jopt(&self.title)),
            ("title_tr", jopt(&self.title_tr)),
            ("description", jopt(&self.description)),
            ("description_tr", jopt(&self.description_tr)),
            ("source", jstr(&self.source)),
            ("confidence", jstr(&self.confidence)),
            ("vehicle_verified", Json::Bool(false)),
        ])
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
            ("vehicle_verified", Json::Bool(false)),
        ])
    }
}

// ---------------------------------------------------------------------------
// UnifiedDb
// ---------------------------------------------------------------------------

/// Read-only handle to `openlaunch_unified.sqlite`.
#[derive(Debug)]
pub struct UnifiedDb {
    conn: Connection,
}

impl UnifiedDb {
    /// Open an existing unified SQLite database strictly read-only.
    ///
    /// Returns [`Error::Io`] when the path is missing/unreadable and
    /// [`Error::Protocol`] when the file is not a valid SQLite database or is
    /// missing any required base/FTS5 table. Never creates a database.
    pub fn open_read_only(path: &Path) -> Result<Self> {
        let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX;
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

        Ok(UnifiedDb { conn })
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
            ) = stmt.query_row([], |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, i64>(1)?,
                    row.get::<_, i64>(2)?,
                    row.get::<_, i64>(3)?,
                    row.get::<_, i64>(4)?,
                    row.get::<_, i64>(5)?,
                ))
            })?;
            let rows = to_u64(rows, table)?;
            let verified_nonzero = to_u64(verified_nonzero, table)?;
            let per_confidence = [
                to_u64(oem_manual, table)?,
                to_u64(multi_source_confirmed, table)?,
                to_u64(forum_reported, table)?,
                to_u64(imported_unverified, table)?,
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
        let mut stmt = self.conn.prepare_cached(SEARCH_FTS_SQL)?;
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
        Ok(scored.into_iter().map(|(_, hit)| hit).collect())
    }

    /// Exact DTC code lookup, optionally filtered by brand (case-insensitive).
    pub fn lookup_dtc(&self, code: &str, brand: Option<&str>) -> Result<Vec<DtcRow>> {
        let code = code.trim().to_ascii_uppercase();
        if code.is_empty() {
            return Ok(Vec::new());
        }
        let brand = brand
            .map(normalize_brand)
            .filter(|value| !value.is_empty());
        let sql = match brand {
            Some(_) => format!(
                "SELECT {DTC_COLUMNS} FROM dtcs WHERE code = ?1 AND brand = ?2 \
                 ORDER BY CASE WHEN scope = '' THEN 0 ELSE 1 END, scope, id"
            ),
            None => format!(
                "SELECT {DTC_COLUMNS} FROM dtcs WHERE code = ?1 \
                 ORDER BY CASE WHEN brand = 'generic' THEN 1 ELSE 0 END, brand, \
                          CASE WHEN scope = '' THEN 0 ELSE 1 END, scope, id"
            ),
        };
        let mut stmt = self.conn.prepare_cached(&sql)?;
        let mut rows = match &brand {
            Some(brand) => stmt.query(rusqlite::params![code, brand])?,
            None => stmt.query(rusqlite::params![code])?,
        };
        let mut out = Vec::new();
        while let Some(row) = rows.next()? {
            out.push(map_dtc_row(row)?);
        }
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
        Ok(out)
    }

    /// PROXI/coding rows for one byte index, or all rows when `byte` is `None`.
    pub fn proxi_bytes(&self, byte: Option<u8>) -> Result<Vec<ProxiRow>> {
        let sql = match byte {
            Some(_) => format!(
                "SELECT {PROXI_COLUMNS} FROM proxi_coding WHERE byte_index = ?1 \
                 ORDER BY brand, identifier, id"
            ),
            None => format!(
                "SELECT {PROXI_COLUMNS} FROM proxi_coding \
                 ORDER BY CASE WHEN byte_index IS NULL THEN 1 ELSE 0 END, byte_index, \
                          brand, identifier, id"
            ),
        };
        let mut stmt = self.conn.prepare_cached(&sql)?;
        let mut rows = match byte {
            Some(byte) => stmt.query(rusqlite::params![i64::from(byte)])?,
            None => stmt.query([])?,
        };
        let mut out = Vec::new();
        while let Some(row) = rows.next()? {
            out.push(map_proxi_row(row)?);
        }
        Ok(out)
    }

    /// Routines for one brand, or every routine when `brand` is `None`.
    pub fn routines_for(&self, brand: Option<&str>) -> Result<Vec<RoutineRow>> {
        let brand = brand.map(normalize_brand);
        if brand.as_deref() == Some("") {
            return Ok(Vec::new());
        }
        let sql = match brand {
            Some(_) => format!(
                "SELECT {ROUTINE_COLUMNS} FROM routines WHERE brand = ?1 \
                 ORDER BY kind, identifier, id"
            ),
            None => format!(
                "SELECT {ROUTINE_COLUMNS} FROM routines ORDER BY brand, kind, identifier, id"
            ),
        };
        let mut stmt = self.conn.prepare_cached(&sql)?;
        let mut rows = match &brand {
            Some(brand) => stmt.query(rusqlite::params![brand])?,
            None => stmt.query([])?,
        };
        let mut out = Vec::new();
        while let Some(row) = rows.next()? {
            out.push(map_routine_row(row)?);
        }
        Ok(out)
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

    /// Per-brand counts plus sample rows and top ECU names.
    pub fn vehicle_summary(&self, brand: &str) -> Result<VehicleSummary> {
        let brand = normalize_brand(brand);
        if brand.is_empty() {
            return Ok(VehicleSummary::zero(brand));
        }

        let mut summary = VehicleSummary::zero(brand.clone());
        summary.ecu_count = self.brand_count("ecus", &brand)?;
        summary.dtc_count = self.brand_count("dtcs", &brand)?;
        summary.did_count = self.brand_count("dids_pids", &brand)?;
        summary.proxi_count = self.brand_count("proxi_coding", &brand)?;
        summary.routine_count = self.brand_count("routines", &brand)?;

        {
            let mut stmt = self.conn.prepare_cached(
                "SELECT COALESCE(NULLIF(TRIM(name), ''), identifier) AS n, COUNT(*) AS c \
                 FROM ecus WHERE brand = ?1 GROUP BY n ORDER BY c DESC, n ASC LIMIT 8",
            )?;
            let mut rows = stmt.query(rusqlite::params![brand])?;
            while let Some(row) = rows.next()? {
                let name: String = row.get(0)?;
                let count: i64 = row.get(1)?;
                summary.top_ecus.push(NamedCount {
                    name,
                    count: to_u64(count, "top_ecus")?,
                });
            }
        }

        summary.sample_ecus = self.summary_hits(
            "ecus",
            "SELECT identifier, COALESCE(NULLIF(name, ''), ''), \
                    COALESCE(NULLIF(platform, ''), NULLIF(vehicle, ''), \
                             NULLIF(part_number, ''), ''), \
                    brand, source, confidence, vehicle_verified \
             FROM ecus WHERE brand = ?1 ORDER BY id ASC LIMIT 5",
            &brand,
        )?;
        summary.sample_dtcs = self.summary_hits(
            "dtcs",
            "SELECT code, COALESCE(NULLIF(title, ''), NULLIF(title_tr, ''), ''), \
                    COALESCE(NULLIF(description, ''), NULLIF(description_tr, ''), ''), \
                    brand, source, confidence, vehicle_verified \
             FROM dtcs WHERE brand = ?1 ORDER BY id ASC LIMIT 5",
            &brand,
        )?;
        summary.sample_dids = self.summary_hits(
            "dids_pids",
            "SELECT identifier, COALESCE(NULLIF(name, ''), NULLIF(description, ''), ''), \
                    COALESCE(description, ''), brand, source, confidence, vehicle_verified \
             FROM dids_pids WHERE brand = ?1 ORDER BY id ASC LIMIT 5",
            &brand,
        )?;
        summary.sample_proxi = self.summary_hits(
            "proxi_coding",
            "SELECT identifier, COALESCE(NULLIF(feature, ''), identifier), \
                    COALESCE(NULLIF(notes, ''), values_json, ''), \
                    brand, source, confidence, vehicle_verified \
             FROM proxi_coding WHERE brand = ?1 \
             ORDER BY CASE WHEN byte_index IS NULL THEN 1 ELSE 0 END, byte_index, id \
             LIMIT 5",
            &brand,
        )?;

        Ok(summary)
    }

    fn brand_count(&self, table: &str, brand: &str) -> Result<u64> {
        let sql = format!("SELECT COUNT(*) FROM {table} WHERE brand = ?1");
        let mut stmt = self.conn.prepare_cached(&sql)?;
        let count: i64 = stmt.query_row(rusqlite::params![brand], |row| row.get(0))?;
        to_u64(count, table)
    }

    fn summary_hits(&self, kind: &str, sql: &str, brand: &str) -> Result<Vec<SearchHit>> {
        let mut stmt = self.conn.prepare_cached(sql)?;
        let mut rows = stmt.query(rusqlite::params![brand])?;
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
            });
        }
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
// Query / JSON helpers
// ---------------------------------------------------------------------------

fn normalize_brand(raw: &str) -> String {
    raw.trim().to_lowercase()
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

    #[test]
    fn default_path_is_readable_when_present() {
        if let Some(path) = default_db_path() {
            assert!(path.is_file(), "resolved path must exist: {}", path.display());
            let db = UnifiedDb::open_read_only(&path).expect("open default unified DB");
            let stats = db.stats().expect("stats");
            assert_eq!(stats.total_rows, 203_163);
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
            assert_eq!(stat.rows, rows, "row count for {table}");
            assert_eq!(stat.vehicle_verified_nonzero, 0, "verified rows in {table}");
        }
        assert_eq!(stats.total_rows, 203_163);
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
        assert_eq!(confidence("oem_manual"), 228);
        assert_eq!(confidence("multi_source_confirmed"), 986);
        assert_eq!(confidence("forum_reported"), 610);
        assert_eq!(confidence("imported_unverified"), 201_339);

        let json_text = db.stats_json();
        let parsed = json::parse(&json_text).expect("stats_json must be valid JSON");
        assert_eq!(
            parsed.get("total_rows").and_then(Json::as_f64),
            Some(203_163.0)
        );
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
        assert_eq!(generic.confidence, "imported_unverified");
        assert_json_roundtrip(&generic.to_json());

        let fiat = db.lookup_dtc("p0100", Some("FIAT")).expect("Fiat P0100");
        assert_eq!(fiat.len(), 2);
        assert!(fiat.iter().all(|r| r.brand == "fiat"));
        assert!(fiat.iter().all(|r| !r.vehicle_verified));
        let manual = fiat
            .iter()
            .find(|r| r.confidence == "oem_manual")
            .expect("Fiat EDC16C39 manual P0100");
        assert!(manual.source.contains("fiat_ducato_edc16c39_manual.json"));
        assert_eq!(manual.title, None);
        assert_eq!(manual.description.as_deref(), Some("Air flow meter"));

        let b1000 = db.lookup_dtc("B1000", None).expect("B1000 lookup");
        assert!(!b1000.is_empty());
        assert!(b1000.iter().all(|r| !r.vehicle_verified));
        let bmw = b1000
            .iter()
            .find(|r| r.brand == "bmw")
            .expect("BMW B1000 row");
        assert_eq!(bmw.confidence, "forum_reported");
        assert_eq!(
            bmw.title.as_deref(),
            Some("Airbag ECU malfunction (SRS module internal failure)")
        );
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
        assert_eq!(db.stats().expect("stats after weird query").tables[0].rows, 87_462);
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
        assert_eq!(all.len(), 3_627);
        assert!(all.iter().all(|r| !r.vehicle_verified));
        assert!(all.iter().all(|r| assert_valid_confidence(&r.confidence)));
        assert!(all.iter().all(|r| !r.source.is_empty()));
        assert_eq!(all.iter().filter(|r| r.byte_index.is_none()).count(), 606);
        assert!(db.proxi_bytes(Some(255)).expect("unused byte").is_empty());
    }

    #[test]
    fn routines_for_fiat_and_all() {
        let Some(db) = real_db() else {
            return;
        };
        let fiat = db.routines_for(Some("Fiat")).expect("Fiat routines");
        assert_eq!(fiat.len(), 180);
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
        assert_eq!(all.len(), 5_486);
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
        assert_eq!(sample.brand, "generic");
        assert!(sample.source.ends_with("UnlockECU/db.json"));
        assert!(sample.keys_json.starts_with('['));
        assert_json_roundtrip(&sample.to_json());
        let lower = db.seedkeys_for("anc_205m").expect("case-insensitive seedkey");
        assert_eq!(lower.len(), anc.len());

        let psa = db.seedkeys_for("AAS_UDS_G4").expect("PSA seedkey");
        assert_eq!(psa.len(), 1);
        assert_eq!(psa[0].kind, "psa_ecu_key");
        assert_eq!(psa[0].provider, "psa-seedkey-algorithm");
        assert_eq!(psa[0].brand, "psa");
        assert_eq!(psa[0].scope, "PARKING ECU (AAS)");
        assert!(psa[0].extra_json.contains(r#""raw_key":"0000""#));
        assert!(!psa[0].vehicle_verified);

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
    fn vehicle_summary_fiat_counts_samples_and_top_names() {
        let Some(db) = real_db() else {
            return;
        };
        let summary = db.vehicle_summary("Fiat").expect("Fiat summary");
        assert_eq!(summary.brand, "fiat");
        assert_eq!(summary.ecu_count, 600);
        assert_eq!(summary.dtc_count, 647);
        assert_eq!(summary.did_count, 2890);
        assert_eq!(summary.proxi_count, 98);
        assert_eq!(summary.routine_count, 180);
        assert!(!summary.vehicle_verified);
        assert!(!summary.top_ecus.is_empty());
        assert!(summary
            .top_ecus
            .iter()
            .any(|c| c.name == "IAW8P.12/2" && c.count == 13));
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
            assert_eq!(sample.brand, "fiat");
            assert!(!sample.vehicle_verified);
            assert!(!sample.source.is_empty());
            assert!(assert_valid_confidence(&sample.confidence));
            assert_json_roundtrip(&sample.to_json());
        }
        let parsed = json::parse(&json_string(&summary.to_json())).expect("summary JSON");
        assert_eq!(parsed.get("brand").and_then(Json::as_str), Some("fiat"));
        assert_eq!(
            parsed.get("ecu_count").and_then(Json::as_f64),
            Some(600.0)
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
        assert_eq!(
            db.stats().expect("stats after malformed queries").tables[0].rows,
            87_462
        );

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
        assert!(
            median < Duration::from_millis(5),
            "warm FTS median {median:?} exceeded 5 ms"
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
        assert_eq!(
            db.stats().expect("stats after malformed inputs").total_rows,
            203_163
        );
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
}

