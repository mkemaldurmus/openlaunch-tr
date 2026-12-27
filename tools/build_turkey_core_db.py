#!/usr/bin/env python3
"""Build the optional Türkiye Çekirdek (Turkish core) unified SQLite slice.

Standard-library only (sqlite3 + FTS5, json, hashlib, pathlib). No pip deps
and no Rust/Cargo changes. Designed for WP26 (portable Turkey bundle).

WHAT IT DOES
------------
Reads an existing unified OpenLaunch SQLite database strictly read-only
(SQLite URI ``mode=ro`` plus ``PRAGMA query_only=ON``) and atomically writes a
smaller, self-contained "Türkiye Çekirdek" SQLite file (temp file in the
destination directory + ``os.replace``). The source database is never written:
its size and mtime are verified unchanged before the temp file is promoted.

Schema fidelity
~~~~~~~~~~~~~~~
The output schema is created from the *source* ``sqlite_master`` DDL for the
copied tables, indexes and triggers, so columns, UNIQUE constraints, CHECK
constraints (including ``vehicle_verified = 0``), defaults and provenance
fields are identical to the source. All FTS5 virtual tables from the source
that index a copied table are re-created with their exact source DDL and
rebuilt from the sliced content (``INSERT INTO <fts>(<fts>) VALUES('rebuild')``).

Tables copied
~~~~~~~~~~~~~
Core content tables: ``dtcs``, ``dids_pids``, ``proxi_coding``, ``ecus``,
``seedkey_refs``, ``routines``, ``can_messages``, ``manuals``, ``translations``,
``wmi``, ``sources``, ``ecu_topology``. Small ledger tables ``dataset_ledger``
and ``file_ledger`` are copied in full when present (optional in older DBs).

Selection rules (also reported by ``--json``)
~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
* ``TR_CORE_BRANDS`` — exactly 14 canonical Turkish-market brand families:
  volkswagen, audi, skoda, seat, renault, dacia, fiat, opel, peugeot, citroen,
  ford, toyota, hyundai, kia.
* Brand alias/group expansion mirrors the unified app's brand handling
  (``crates/openlaunch-core/src/unified_db.rs`` groups/aliases):
    - volkswagen family: volkswagen, vw, vws, vag, porsche
    - seat family: seat, cupra
    - fiat family: fiat, alfaromeo, alfa, lancia, stellantis
    - opel family: opel, vauxhall, gm
    - peugeot family: peugeot, psa, ds; citroen family: citroen, psa
    - renault/dacia remain separate canonical entries (Renault group).
  Matching is case-insensitive on trimmed ``brand``. Composite/concatenated
  brand strings found in some third-party DBC imports (for example
  ``vwaudiseatskoda``) are not invented into the alias table; only the
  explicit aliases above match.
* ``dtcs``: every row whose brand matches the expanded selected set **or**
  whose ``title_tr``/``description_tr`` is non-empty after trimming
  (all Turkish DTCs, even for unselected brands), plus selected-brand English
  DTCs. Brand ``generic`` rows are included only when they carry Turkish text.
* ``dids_pids``, ``proxi_coding``, ``ecus``, ``seedkey_refs``, ``routines``,
  ``can_messages``, ``manuals``: rows whose brand matches the expanded set.
* ``translations``: every row with ``locale = 'tr'`` (case-insensitive).
* ``wmi``: all rows (small lookup table, 913 rows in the full DB).
* ``ecu_topology``: all rows for every brand (small; needed for full topology
  coverage, 233 rows in the full DB).
* ``dataset_ledger`` / ``file_ledger``: all rows when present (small; keeps
  ``data-status`` accounting intact).
* ``sources``: source rows referenced by copied rows via their ``source``
  and ``sources`` (JSON array) provenance columns, including transitive
  references found inside those ``sources`` rows. Unreferenced source rows
  are not copied. Source keys referenced by rows but missing from the source
  ``sources`` table (if any) are counted in the JSON summary.

Every copied row keeps its original provenance (source/sources/license/tier/
confidence) and ``vehicle_verified = 0``. The output is deterministic for the
same input (stable table/index/row/source ordering; no timestamps in the DB
or JSON summary). Output size depends on the source DB; the script reports
actual bytes/MiB and whether it is near the nominal ~200 MiB target, and
accepts an optional ``--max-mb`` hard ceiling (checked before atomic replace).

CLI
~~~
    python3 -B tools/build_turkey_core_db.py \\
        --source data/openlaunch_unified.sqlite \\
        --out data/openlaunch_turkey_core.sqlite [--json] [--max-mb 250]

Defaults: ``--source`` falls back to ``$OPENLAUNCH_UNIFIED_DB`` then
``data/openlaunch_unified.sqlite`` (relative to repository root); ``--out``
falls back to ``$OPENLAUNCH_TURKEY_CORE_DB`` then
``data/openlaunch_turkey_core.sqlite``. NOTE: in git worktrees ``data/`` is a
symlink to the shared data directory; pass ``--out`` explicitly for scratch
outputs. ``--selftest`` builds a temporary synthetic unified-schema fixture
and validates the slicer end-to-end without touching ``data/``.
"""

from __future__ import annotations

import argparse
import hashlib
import io
import json
import os
import re
import sqlite3
import sys
import tempfile
import urllib.parse
from contextlib import redirect_stderr, redirect_stdout
from pathlib import Path

sys.dont_write_bytecode = True

TOOLS = Path(__file__).resolve().parent
ROOT = TOOLS.parent
DEFAULT_SOURCE = ROOT / "data" / "openlaunch_unified.sqlite"
DEFAULT_OUT = ROOT / "data" / "openlaunch_turkey_core.sqlite"
SOURCE_ENV = "OPENLAUNCH_UNIFIED_DB"
OUT_ENV = "OPENLAUNCH_TURKEY_CORE_DB"

TARGET_MIB = 200.0
NEAR_TARGET_TOLERANCE_MIB = 50.0

# Exactly 14 canonical Turkish-market brand families. Alias expansion mirrors
# crates/openlaunch-core/src/unified_db.rs (BRAND_GROUP_* / BRAND_ALIASES).
TR_CORE_BRANDS: tuple[str, ...] = (
    "volkswagen",
    "audi",
    "skoda",
    "seat",
    "renault",
    "dacia",
    "fiat",
    "opel",
    "peugeot",
    "citroen",
    "ford",
    "toyota",
    "hyundai",
    "kia",
)
assert len(TR_CORE_BRANDS) == 14 and len(set(TR_CORE_BRANDS)) == 14

TR_CORE_BRAND_ALIASES: dict[str, tuple[str, ...]] = {
    "volkswagen": ("volkswagen", "vw", "vws", "vag", "porsche"),
    "audi": ("audi",),
    "skoda": ("skoda",),
    "seat": ("seat", "cupra"),
    "renault": ("renault",),
    "dacia": ("dacia",),
    "fiat": ("fiat", "alfaromeo", "alfa", "lancia", "stellantis"),
    "opel": ("opel", "vauxhall", "gm"),
    "peugeot": ("peugeot", "psa", "ds"),
    "citroen": ("citroen", "psa"),
    "ford": ("ford",),
    "toyota": ("toyota",),
    "hyundai": ("hyundai",),
    "kia": ("kia",),
}
assert set(TR_CORE_BRAND_ALIASES) == set(TR_CORE_BRANDS)

BRAND_TABLES: tuple[str, ...] = (
    "dids_pids",
    "proxi_coding",
    "ecus",
    "seedkey_refs",
    "routines",
    "can_messages",
    "manuals",
)
REQUIRED_TABLES: tuple[str, ...] = (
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
    "ecu_topology",
)
OPTIONAL_TABLES: tuple[str, ...] = ("dataset_ledger", "file_ledger")
ALL_TABLES: tuple[str, ...] = (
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
    "ecu_topology",
    "dataset_ledger",
    "file_ledger",
    "sources",
)


class CoreDbError(RuntimeError):
    """Clean, user-facing error raised by the Turkey core slicer."""


# ---------------------------------------------------------------------------
# SQLite helpers
# ---------------------------------------------------------------------------
def _quote_ident(name: str) -> str:
    return '"' + name.replace('"', '""') + '"'


def _ro_uri(path: Path) -> str:
    raw = str(path.resolve())
    quoted = urllib.parse.quote(raw, safe="/:")
    return f"file:{quoted}?mode=ro"


def _open_read_only(path: Path) -> sqlite3.Connection:
    con = sqlite3.connect(_ro_uri(path), uri=True)
    con.execute("PRAGMA query_only = ON")
    con.execute("PRAGMA busy_timeout = 5000")
    return con


def _stat_identity(path: Path) -> tuple[int, int]:
    st = path.stat()
    return (st.st_size, st.st_mtime_ns)


def _sha256_file(path: Path) -> str:
    digest = hashlib.sha256()
    with open(path, "rb") as fh:
        while True:
            chunk = fh.read(1024 * 1024)
            if not chunk:
                break
            digest.update(chunk)
    return digest.hexdigest()


def expanded_brand_aliases() -> tuple[str, ...]:
    aliases: set[str] = set()
    for brand in TR_CORE_BRANDS:
        for alias in TR_CORE_BRAND_ALIASES[brand]:
            aliases.add(alias)
    return tuple(sorted(aliases))


# ---------------------------------------------------------------------------
# Source schema inspection
# ---------------------------------------------------------------------------
def _read_source_schema(src: sqlite3.Connection) -> dict:
    rows = src.execute(
        "SELECT type, name, tbl_name, sql FROM sqlite_master "
        "WHERE sql IS NOT NULL ORDER BY rowid"
    ).fetchall()
    tables: dict[str, str] = {}
    fts_tables: dict[str, str] = {}
    indexes: dict[str, tuple[str, str]] = {}
    triggers: dict[str, tuple[str, str]] = {}
    for typ, name, tbl_name, sql in rows:
        if typ == "table":
            upper = sql.lstrip().upper()
            if upper.startswith("CREATE VIRTUAL TABLE"):
                if "USING FTS5" in upper:
                    fts_tables[name] = sql
                # non-FTS virtual tables are not part of the unified schema
            elif name in ALL_TABLES:
                tables[name] = sql
        elif typ == "index":
            indexes[name] = (tbl_name, sql)
        elif typ == "trigger":
            triggers[name] = (tbl_name, sql)

    missing_required = [t for t in REQUIRED_TABLES if t not in tables]
    if missing_required:
        raise CoreDbError(
            "source database is missing required table(s): "
            + ", ".join(missing_required)
        )
    core_tables = [t for t in ALL_TABLES if t in tables]
    optional_missing = [t for t in OPTIONAL_TABLES if t not in tables]

    core_set = set(core_tables)
    core_indexes = {
        name: (tbl, sql)
        for name, (tbl, sql) in indexes.items()
        if tbl in core_set
    }
    core_triggers = {
        name: (tbl, sql)
        for name, (tbl, sql) in triggers.items()
        if tbl in core_set
    }

    fts_copy: dict[str, str] = {}
    fts_bases: dict[str, str] = {}
    skipped_fts: list[str] = []
    for name in sorted(fts_tables):
        sql = fts_tables[name]
        match = re.search(
            r"content\s*=\s*['\"]?([A-Za-z_][A-Za-z0-9_]*)", sql, re.IGNORECASE
        )
        if not match:
            skipped_fts.append(f"{name} (contentless/unknown content table)")
            continue
        base = match.group(1)
        if base not in core_set:
            skipped_fts.append(f"{name} (base table {base} not copied)")
            continue
        fts_copy[name] = sql
        fts_bases[name] = base

    return {
        "tables": tables,
        "core_tables": core_tables,
        "optional_missing": optional_missing,
        "indexes": core_indexes,
        "triggers": core_triggers,
        "fts_tables": fts_copy,
        "fts_bases": fts_bases,
        "skipped_fts": skipped_fts,
    }


def _table_columns(con: sqlite3.Connection, table: str) -> list[str]:
    return [row[1] for row in con.execute(f"PRAGMA table_info({_quote_ident(table)})")]


def _order_clause(con: sqlite3.Connection, table: str, sql: str) -> str:
    if "WITHOUT ROWID" in sql.upper():
        info = con.execute(f"PRAGMA table_info({_quote_ident(table)})").fetchall()
        pk = [row[1] for row in sorted((r for r in info if r[5] > 0), key=lambda r: r[5])]
        if pk:
            return " ORDER BY " + ", ".join(_quote_ident(c) for c in pk)
    return " ORDER BY rowid"


# ---------------------------------------------------------------------------
# Source-key extraction / resolution
# ---------------------------------------------------------------------------
def _extract_refs(value) -> list[str]:
    if value is None:
        return []
    if isinstance(value, (bytes, bytearray)):
        value = bytes(value).decode("utf-8", "replace")
    if isinstance(value, str):
        text = value.strip()
        if not text:
            return []
        try:
            parsed = json.loads(text)
        except Exception:
            return [text]
        if isinstance(parsed, str):
            parsed = parsed.strip()
            return [parsed] if parsed else []
        if isinstance(parsed, list):
            out: list[str] = []
            for item in parsed:
                if isinstance(item, str) and item.strip():
                    out.append(item.strip())
                elif isinstance(item, dict):
                    for key in ("source_key", "key", "source"):
                        val = item.get(key)
                        if isinstance(val, str) and val.strip():
                            out.append(val.strip())
                            break
            return out
        if isinstance(parsed, dict):
            out = []
            for key, val in parsed.items():
                if isinstance(key, str) and key.strip():
                    out.append(key.strip())
                if isinstance(val, str) and val.strip():
                    out.append(val.strip())
            return out
        return []
    return [str(value).strip()] if str(value).strip() else []


def _collect_row_refs(refs: set[str], row, source_idx: int | None, sources_idx: int | None) -> None:
    if source_idx is not None:
        refs.update(_extract_refs(row[source_idx]))
    if sources_idx is not None:
        refs.update(_extract_refs(row[sources_idx]))


# ---------------------------------------------------------------------------
# Row copying
# ---------------------------------------------------------------------------
def _copy_rows(
    src: sqlite3.Connection,
    dst: sqlite3.Connection,
    table: str,
    where_sql: str | None,
    params: list,
    refs: set[str] | None,
    order_sql: str,
) -> int:
    cols = _table_columns(src, table)
    quoted_cols = ", ".join(_quote_ident(c) for c in cols)
    where = f" WHERE {where_sql}" if where_sql else ""
    select_sql = (
        f"SELECT {quoted_cols} FROM {_quote_ident(table)}{where}{order_sql}"
    )
    insert_sql = (
        f"INSERT INTO {_quote_ident(table)} ({quoted_cols}) "
        f"VALUES ({', '.join('?' for _ in cols)})"
    )
    source_idx = cols.index("source") if "source" in cols else None
    sources_idx = cols.index("sources") if "sources" in cols else None
    cur = src.execute(select_sql, params)
    copied = 0
    while True:
        batch = cur.fetchmany(2000)
        if not batch:
            break
        dst.executemany(insert_sql, batch)
        copied += len(batch)
        if refs is not None and (source_idx is not None or sources_idx is not None):
            for row in batch:
                _collect_row_refs(refs, row, source_idx, sources_idx)
    return copied


def _copy_sources(
    src: sqlite3.Connection,
    dst: sqlite3.Connection,
    refs: set[str],
    order_sql: str,
) -> tuple[int, list[str]]:
    cols = _table_columns(src, "sources")
    quoted_cols = ", ".join(_quote_ident(c) for c in cols)
    select_one = (
        f"SELECT {quoted_cols} FROM {_quote_ident('sources')} "
        "WHERE source_key = ?"
    )
    insert_sql = (
        f"INSERT INTO {_quote_ident('sources')} ({quoted_cols}) "
        f"VALUES ({', '.join('?' for _ in cols)})"
    )
    source_idx = cols.index("source") if "source" in cols else None
    sources_idx = cols.index("sources") if "sources" in cols else None
    key_idx = cols.index("source_key")

    selected: dict[str, tuple] = {}
    attempted: set[str] = set()
    queue: list[str] = sorted(refs)
    unresolved: list[str] = []

    pos = 0
    while pos < len(queue):
        key = queue[pos]
        pos += 1
        if key in attempted:
            continue
        attempted.add(key)
        row = src.execute(select_one, (key,)).fetchone()
        if row is None:
            unresolved.append(key)
            continue
        selected[key] = row
        new_refs: set[str] = set()
        _collect_row_refs(new_refs, row, source_idx, sources_idx)
        for extra in sorted(new_refs):
            if extra != row[key_idx] and extra not in attempted:
                queue.append(extra)

    # Deterministic insertion order while preserving original ids/rows.
    for key in sorted(selected):
        dst.execute(insert_sql, selected[key])
    return len(selected), sorted(unresolved)


# ---------------------------------------------------------------------------
# Core builder
# ---------------------------------------------------------------------------
def build_turkey_core_db(
    source: Path | str,
    out: Path | str,
    *,
    max_mb: float | None = None,
) -> dict:
    source_path = Path(source)
    out_path = Path(out)
    if max_mb is not None and max_mb <= 0:
        raise CoreDbError("--max-mb must be a positive number of MiB")
    if not source_path.exists():
        raise CoreDbError(f"source database not found: {source_path}")
    if not source_path.is_file():
        raise CoreDbError(f"source database is not a regular file: {source_path}")
    if out_path.exists() and out_path.is_dir():
        raise CoreDbError(f"output path is a directory: {out_path}")
    try:
        if out_path.resolve() == source_path.resolve():
            raise CoreDbError(
                f"--out must differ from --source (refusing to overwrite source {source_path})"
            )
    except OSError:
        pass

    src_identity_before = _stat_identity(source_path)
    src_sha_before = _sha256_file(source_path)

    out_path.parent.mkdir(parents=True, exist_ok=True)
    fd, tmp_name = tempfile.mkstemp(
        prefix=f".{out_path.name}.tmp.", dir=str(out_path.parent)
    )
    os.close(fd)
    tmp_path = Path(tmp_name)

    src: sqlite3.Connection | None = None
    dst: sqlite3.Connection | None = None
    try:
        try:
            src = _open_read_only(source_path)
            schema = _read_source_schema(src)
            source_counts = {
                t: src.execute(
                    f"SELECT COUNT(*) FROM {_quote_ident(t)}"
                ).fetchone()[0]
                for t in schema["core_tables"]
            }
        except sqlite3.DatabaseError as exc:
            raise CoreDbError(
                f"source database is unreadable/corrupt: {source_path}: {exc}"
            ) from exc

        aliases = expanded_brand_aliases()
        brand_ph = ", ".join("?" for _ in aliases)
        brand_in = f"LOWER(TRIM(brand)) IN ({brand_ph})"
        where_clauses: dict[str, tuple[str | None, list]] = {
            "dtcs": (
                f"({brand_in} OR COALESCE(TRIM(title_tr), '') <> '' "
                "OR COALESCE(TRIM(description_tr), '') <> '')",
                list(aliases),
            ),
            "translations": ("LOWER(TRIM(locale)) = ?", ["tr"]),
            "wmi": (None, []),
            "ecu_topology": (None, []),
            "dataset_ledger": (None, []),
            "file_ledger": (None, []),
        }
        for table in BRAND_TABLES:
            where_clauses[table] = (brand_in, list(aliases))

        try:
            dst = sqlite3.connect(str(tmp_path), isolation_level=None)
            dst.execute("PRAGMA page_size = 4096")
            dst.execute("PRAGMA journal_mode = DELETE")
            dst.execute("PRAGMA synchronous = OFF")
            dst.execute("PRAGMA temp_store = MEMORY")
            dst.execute("PRAGMA cache_size = -65536")
            dst.execute("BEGIN")

            for table in schema["core_tables"]:
                dst.execute(schema["tables"][table])

            counts: dict[str, int] = {}
            refs: set[str] = set()
            for table in schema["core_tables"]:
                if table == "sources":
                    continue
                where_sql, params = where_clauses[table]
                order_sql = _order_clause(src, table, schema["tables"][table])
                counts[table] = _copy_rows(
                    src, dst, table, where_sql, params, refs, order_sql
                )

            for index_name in sorted(schema["indexes"]):
                _tbl, index_sql = schema["indexes"][index_name]
                dst.execute(index_sql)
            for trigger_name in sorted(schema["triggers"]):
                _tbl, trigger_sql = schema["triggers"][trigger_name]
                dst.execute(trigger_sql)

            for fts_name in sorted(schema["fts_tables"]):
                dst.execute(schema["fts_tables"][fts_name])
                dst.execute(
                    f"INSERT INTO {_quote_ident(fts_name)} "
                    f"({_quote_ident(fts_name)}) VALUES ('rebuild')"
                )

            source_order = _order_clause(src, "sources", schema["tables"]["sources"])
            source_count, unresolved_refs = _copy_sources(
                src, dst, refs, source_order
            )
            counts["sources"] = source_count

            dst.execute("COMMIT")

            integrity_row = dst.execute("PRAGMA integrity_check").fetchone()
            integrity = integrity_row[0] if integrity_row else "no result"
            if integrity != "ok":
                raise CoreDbError(f"output integrity_check failed: {integrity_row}")

            bad_verified = 0
            for table in schema["core_tables"]:
                cols = _table_columns(dst, table)
                if "vehicle_verified" in cols:
                    bad_verified += dst.execute(
                        f"SELECT COUNT(*) FROM {_quote_ident(table)} "
                        "WHERE vehicle_verified IS NULL OR vehicle_verified <> 0"
                    ).fetchone()[0]
            if bad_verified:
                raise CoreDbError(
                    f"vehicle_verified invariant violated in output: {bad_verified} row(s)"
                )
        except sqlite3.Error as exc:
            try:
                if dst is not None:
                    dst.execute("ROLLBACK")
            except sqlite3.Error:
                pass
            raise CoreDbError(f"SQLite error while building slice: {exc}") from exc
        finally:
            if dst is not None:
                dst.close()
                dst = None
    except Exception:
        if src is not None:
            src.close()
        try:
            tmp_path.unlink()
        except OSError:
            pass
        raise
    finally:
        if src is not None:
            src.close()

    try:
        src_identity_after = _stat_identity(source_path)
        src_sha_after = _sha256_file(source_path)
        if src_identity_after != src_identity_before or src_sha_after != src_sha_before:
            raise CoreDbError(
                "source database changed while slicing (size/mtime/sha256 mismatch); aborting"
            )

        os.chmod(tmp_path, 0o644)
        size_bytes = tmp_path.stat().st_size
        if max_mb is not None and size_bytes > max_mb * 1024 * 1024:
            raise CoreDbError(
                f"output size {size_bytes / 1048576.0:.2f} MiB exceeds "
                f"--max-mb {max_mb:g} MiB; refusing to write {out_path}"
            )
        with open(tmp_path, "rb") as fh:
            os.fsync(fh.fileno())
        output_sha = _sha256_file(tmp_path)
        os.replace(tmp_path, out_path)
    except Exception:
        try:
            tmp_path.unlink()
        except OSError:
            pass
        raise

    size_mib = size_bytes / 1048576.0
    near_target = abs(size_mib - TARGET_MIB) <= NEAR_TARGET_TOLERANCE_MIB
    if near_target:
        size_note = (
            f"near target: {size_mib:.2f} MiB vs nominal {TARGET_MIB:g} MiB "
            f"(+/-{NEAR_TARGET_TOLERANCE_MIB:g} MiB)"
        )
    elif size_mib < TARGET_MIB:
        size_note = (
            f"below nominal target: {size_mib:.2f} MiB vs {TARGET_MIB:g} MiB"
        )
    else:
        size_note = (
            f"above nominal target: {size_mib:.2f} MiB vs {TARGET_MIB:g} MiB"
        )

    summary = {
        "tool": "build_turkey_core_db",
        "source": str(source_path),
        "out": str(out_path),
        "source_bytes": src_identity_before[0],
        "source_counts": source_counts,
        "source_rows_total": sum(source_counts.values()),
        "tables": {t: counts[t] for t in schema["core_tables"] if t in counts},
        "copied_rows_total": sum(counts.values()),
        "selected_brands": list(TR_CORE_BRANDS),
        "selected_aliases": {
            b: list(TR_CORE_BRAND_ALIASES[b]) for b in TR_CORE_BRANDS
        },
        "expanded_brand_aliases": list(aliases),
        "fts_tables": dict(sorted(schema["fts_bases"].items())),
        "skipped_fts_tables": list(schema["skipped_fts"]),
        "optional_tables_missing": list(schema["optional_missing"]),
        "unresolved_source_refs": unresolved_refs[:50],
        "unresolved_source_refs_count": len(unresolved_refs),
        "vehicle_verified_nonzero": 0,
        "integrity_check": "ok",
        "source_unchanged": True,
        "output_bytes": size_bytes,
        "output_mib": round(size_mib, 3),
        "output_sha256": output_sha,
        "target_mib": TARGET_MIB,
        "near_target_tolerance_mib": NEAR_TARGET_TOLERANCE_MIB,
        "near_target": near_target,
        "size_note": size_note,
        "max_mb": max_mb,
    }
    return summary


# ---------------------------------------------------------------------------
# Human-readable summary
# ---------------------------------------------------------------------------
def _print_summary(summary: dict) -> None:
    print(
        f"Built Türkiye Çekirdek SQLite slice: {summary['out']} "
        f"({summary['output_bytes']} bytes, {summary['output_mib']:.2f} MiB)"
    )
    print(f"  source: {summary['source']} ({summary['source_bytes']} bytes)")
    print(
        "  selected brands (14): " + ", ".join(summary["selected_brands"])
    )
    print("  per-table rows (copied / source):")
    for table, count in summary["tables"].items():
        src_count = summary["source_counts"].get(table, 0)
        print(f"    {table:<16} {count:>8} / {src_count:>8}")
    fts = ", ".join(summary["fts_tables"]) or "(none)"
    print(f"  FTS5 tables rebuilt: {fts}")
    if summary["unresolved_source_refs_count"]:
        print(
            "  unresolved source refs: "
            f"{summary['unresolved_source_refs_count']}"
        )
    print(
        f"  integrity_check={summary['integrity_check']} "
        f"vehicle_verified_nonzero={summary['vehicle_verified_nonzero']} "
        "source_unchanged=true"
    )
    print(f"  size: {summary['size_note']}")
    print(f"  sha256: {summary['output_sha256']}")


# ---------------------------------------------------------------------------
# Selftest
# ---------------------------------------------------------------------------
def _tmp_root() -> str | None:
    preferred = Path("/tmp/opencode")
    if preferred.is_dir():
        return str(preferred)
    return None


def _build_selftest_fixture(path: Path) -> None:
    """Build a compact unified-schema fixture with all relevant tables/FTS."""
    if str(TOOLS) not in sys.path:
        sys.path.insert(0, str(TOOLS))
    import build_unified_sqlite as unified  # lazy import: stdlib-only sibling tool

    def prov(source_key: str, extra_sources: list[str] | None = None) -> dict:
        keys = [source_key] + list(extra_sources or [])
        deduped = list(dict.fromkeys(keys))
        return {
            "source": source_key,
            "sources": json.dumps(deduped, separators=(",", ":")),
            "license": "CC0-1.0",
            "tier": "fixture",
            "confidence": "imported_unverified",
            "vehicle_verified": 0,
        }

    source_keys = [
        "fixture/renault.json",
        "fixture/vag.json",
        "fixture/bmw.json",
        "fixture/honda.json",
        "fixture/psa.json",
        "fixture/shared.json",
        "fixture/unused.json",
        "fixture/topology.json",
        "fixture/wmi.json",
        "fixture/generic.json",
        "fixture/en_only.json",
    ]

    def insert(con: sqlite3.Connection, table: str, row: dict) -> None:
        cols = list(row)
        con.execute(
            f"INSERT INTO {table} ({', '.join(cols)}) "
            f"VALUES ({', '.join('?' for _ in cols)})",
            [row[c] for c in cols],
        )

    con = sqlite3.connect(str(path))
    try:
        con.execute("PRAGMA page_size = 4096")
        con.execute("PRAGMA journal_mode = DELETE")
        con.execute("PRAGMA synchronous = OFF")
        con.execute("PRAGMA temp_store = MEMORY")
        unified.create_schema(con)

        # --- dtcs ---------------------------------------------------------
        insert(con, "dtcs", {
            "code": "P0100", "brand": "renault", "scope": "",
            "title": "Renault airflow sensor selectedterm",
            "description": "English renault dtc",
            **prov("fixture/renault.json", ["fixture/shared.json"]),
        })
        insert(con, "dtcs", {
            "code": "P0200", "brand": "vag", "scope": "",
            "title": "VAG injector circuit vagterm",
            **prov("fixture/vag.json"),
        })
        insert(con, "dtcs", {
            "code": "P0300", "brand": "bmw", "scope": "",
            "title": "BMW Turkish misfire",
            "title_tr": "Silindir ateşleme hatası",
            "description_tr": "Türkçe açıklama bmwtrterm",
            **prov("fixture/bmw.json"),
        })
        insert(con, "dtcs", {
            "code": "P0400", "brand": "honda", "scope": "",
            "title": "Honda hiddenterm",
            "title_tr": "", "description_tr": "   ",
            **prov("fixture/honda.json"),
        })
        insert(con, "dtcs", {
            "code": "P0500", "brand": "vw", "scope": "",
            "title": "VW speed sensor vwterm",
            **prov("fixture/vag.json"),
        })
        insert(con, "dtcs", {
            "code": "P0600", "brand": "psa", "scope": "",
            "title": "PSA ECU fault psaterm",
            **prov("fixture/psa.json"),
        })
        insert(con, "dtcs", {
            "code": "P0700", "brand": "fiat", "scope": "",
            "title": "Fiat transmission fatterm",
            **prov("fixture/shared.json"),
        })
        insert(con, "dtcs", {
            "code": "P0800", "brand": "generic", "scope": "",
            "title": "Generic English only genericterm",
            **prov("fixture/generic.json"),
        })

        # --- dids_pids ----------------------------------------------------
        insert(con, "dids_pids", {
            "kind": "obd_pid", "identifier": "010C",
            "name": "Engine speed selectedpidterm",
            "description": "Toyota pid", "brand": "toyota", "scope": "",
            "unit": "rpm", "formula": "((A*256)+B)/4",
            **prov("fixture/shared.json"),
        })
        insert(con, "dids_pids", {
            "kind": "obd_pid", "identifier": "010D",
            "name": "Vehicle speed aliasopelterm",
            "description": "Vauxhall alias of opel", "brand": "vauxhall", "scope": "",
            "unit": "km/h", "formula": "A",
            **prov("fixture/shared.json"),
        })
        insert(con, "dids_pids", {
            "kind": "obd_pid", "identifier": "010E",
            "name": "Hidden pid hiddenpidterm",
            "description": "Honda pid", "brand": "honda", "scope": "",
            "unit": "", "formula": "",
            **prov("fixture/honda.json"),
        })

        # --- proxi_coding -------------------------------------------------
        insert(con, "proxi_coding", {
            "kind": "proxi", "identifier": "byte5", "brand": "seat",
            "platform": "MQB", "scope": "", "byte_index": 5,
            "feature": "selectedproxiterm", "values_json": "{}",
            **prov("fixture/shared.json"),
        })
        insert(con, "proxi_coding", {
            "kind": "proxi", "identifier": "byte6", "brand": "bmw",
            "platform": "F", "scope": "", "byte_index": 6,
            "feature": "hiddenproxiterm", "values_json": "{}",
            **prov("fixture/shared.json"),
        })

        # --- ecus ---------------------------------------------------------
        insert(con, "ecus", {
            "kind": "ecu", "identifier": "EMS_H", "name": "selectedecuterm",
            "brand": "hyundai", "scope": "",
            **prov("fixture/shared.json"),
        })
        insert(con, "ecus", {
            "kind": "ecu", "identifier": "PCM_M", "name": "hiddenecuterm",
            "brand": "mazda", "scope": "",
            **prov("fixture/shared.json"),
        })

        # --- seedkey_refs -------------------------------------------------
        insert(con, "seedkey_refs", {
            "kind": "seedkey", "identifier": "SK1", "name": "selectedseedterm",
            "provider": "algo", "access_level": "level1", "brand": "psa", "scope": "",
            **prov("fixture/shared.json"),
        })
        insert(con, "seedkey_refs", {
            "kind": "seedkey", "identifier": "SK2", "name": "hiddenseedterm",
            "provider": "algo", "access_level": "level1", "brand": "mercedes", "scope": "",
            **prov("fixture/shared.json"),
        })

        # --- routines -----------------------------------------------------
        insert(con, "routines", {
            "kind": "routine", "identifier": "R1", "name": "selectedroutine",
            "brand": "ford", "scope": "",
            **prov("fixture/shared.json"),
        })
        insert(con, "routines", {
            "kind": "routine", "identifier": "R2", "name": "hiddenroutine",
            "brand": "bmw", "scope": "",
            **prov("fixture/shared.json"),
        })

        # --- can_messages -------------------------------------------------
        insert(con, "can_messages", {
            "kind": "can", "identifier": "0x100", "name": "selectedcanterm",
            "content": "selectedcanterm", "brand": "audi", "scope": "",
            **prov("fixture/shared.json"),
        })
        insert(con, "can_messages", {
            "kind": "can", "identifier": "0x200", "name": "hiddencanterm",
            "content": "hiddencanterm", "brand": "nissan", "scope": "",
            **prov("fixture/shared.json"),
        })

        # --- manuals ------------------------------------------------------
        insert(con, "manuals", {
            "kind": "manual", "identifier": "manual_fiat_1",
            "title": "selectedmanualterm Fiat guide",
            "path": "docs/fiat.txt", "content": "selectedmanualterm content",
            "brand": "fiat", "scope": "",
            **prov("fixture/shared.json"),
        })
        insert(con, "manuals", {
            "kind": "manual", "identifier": "manual_honda_1",
            "title": "hiddenmanualterm Honda guide",
            "path": "docs/honda.txt", "content": "hiddenmanualterm content",
            "brand": "honda", "scope": "",
            **prov("fixture/honda.json"),
        })

        # --- translations -------------------------------------------------
        insert(con, "translations", {
            "locale": "tr", "context": "dtc", "key": "P0100",
            "value": "Hava akış ölçer", "scope": "glossary",
            **prov("fixture/renault.json"),
        })
        insert(con, "translations", {
            "locale": "tr", "context": "dtc", "key": "P0300",
            "value": "Silindir ateşleme", "scope": "glossary",
            **prov("fixture/bmw.json"),
        })
        insert(con, "translations", {
            "locale": "en", "context": "dtc", "key": "P0100",
            "value": "Air flow", "scope": "glossary",
            **prov("fixture/en_only.json"),
        })

        # --- wmi ----------------------------------------------------------
        insert(con, "wmi", {
            "kind": "wmi", "code": "VF1", "name": "Renault", "scope": "",
            **prov("fixture/wmi.json"),
        })
        insert(con, "wmi", {
            "kind": "wmi", "code": "WVW", "name": "Volkswagen", "scope": "",
            **prov("fixture/wmi.json"),
        })

        # --- ecu_topology (all brands kept) -------------------------------
        topology_rows = [
            ("volkswagen", "Gateway", "UDS", 0x710, 0x77A, "11bit", "CAN"),
            ("bmw", "DME", "UDS", 0x6F1, 0x612, "bmw_ext", "D-CAN"),
            ("mazda", "PCM", "UDS", 0x7E0, 0x7E8, "11bit", "CAN"),
        ]
        for brand, name, protocol, tx, rx, addr, bus in topology_rows:
            insert(con, "ecu_topology", {
                "brand": brand, "ecu_name": name, "protocol": protocol,
                "tx_id": tx, "rx_id": rx, "addressing": addr, "bus": bus,
                "scope": "fixture", "extra": "{}",
                **prov("fixture/topology.json"),
            })

        # --- ledgers ------------------------------------------------------
        for ds, rows in (("fixture/a", 6), ("fixture/b", 2)):
            insert(con, "dataset_ledger", {
                "dataset": ds, "status": "IN_SQLITE", "ingestor": "fixture",
                "file_count": 1, "total_bytes": 10, "latest_mtime_ns": 123,
                "sqlite_rows": rows, "license": "CC0-1.0", "reason": "",
                "synced_at": "2026-01-01T00:00:00Z",
            })
        insert(con, "file_ledger", {
            "rel_path": "fixture/a.txt", "dataset": "fixture/a", "ext": ".txt",
            "size_bytes": 10, "status": "INGESTED", "sqlite_rows": 6,
            "ingestor": "fixture", "reason": "",
            "synced_at": "2026-01-01T00:00:00Z",
        })
        insert(con, "file_ledger", {
            "rel_path": "fixture/b.py", "dataset": "fixture/b", "ext": ".py",
            "size_bytes": 20, "status": "NON_DATA_CODE", "sqlite_rows": 0,
            "ingestor": "fixture", "reason": "",
            "synced_at": "2026-01-01T00:00:00Z",
        })

        # --- sources ------------------------------------------------------
        for idx, key in enumerate(source_keys, start=1):
            insert(con, "sources", {
                "source_key": key, "path": key,
                "title": f"Fixture source {key}", "kind": "generated_fixture",
                "license": "CC0-1.0", "tier": "fixture",
                "confidence": "imported_unverified", "vehicle_verified": 0,
                "sha256": None, "bytes": None, "records": idx, "url": None,
                "notes": "Synthetic fixture; no record is vehicle-verified",
                "source": key, "sources": json.dumps([key], separators=(",", ":")),
            })

        for ddl in unified.INDEXES:
            con.execute(ddl)
        for fts_name, base, cols in unified.FTS_SPECS:
            con.execute(
                f"CREATE VIRTUAL TABLE {fts_name} USING fts5("
                f"{cols}, content='{base}', content_rowid='id', "
                "tokenize='unicode61 remove_diacritics 2')"
            )
            con.execute(f"INSERT INTO {fts_name}({fts_name}) VALUES('rebuild')")
        con.commit()
    finally:
        con.close()


def _fts_count(con: sqlite3.Connection, fts_table: str, term: str) -> int:
    return con.execute(
        f"SELECT COUNT(*) FROM {_quote_ident(fts_table)} "
        f"WHERE {_quote_ident(fts_table)} MATCH ?",
        (term,),
    ).fetchone()[0]


def _expect_core_error(fn, expected_fragment: str, label: str) -> str:
    try:
        fn()
    except CoreDbError as exc:
        msg = str(exc)
        if expected_fragment.lower() not in msg.lower():
            raise AssertionError(
                f"{label}: expected error containing {expected_fragment!r}, got {msg!r}"
            )
        return msg
    raise AssertionError(f"{label}: expected CoreDbError, none raised")


def selftest() -> None:
    tmp_dir = tempfile.mkdtemp(prefix="wp26-turkey-core-selftest-", dir=_tmp_root())
    tmp = Path(tmp_dir)
    try:
        fixture = tmp / "source_unified.sqlite"
        _build_selftest_fixture(fixture)
        src_identity = _stat_identity(fixture)
        src_sha = _sha256_file(fixture)

        out1 = tmp / "out1.sqlite"
        out2 = tmp / "out2.sqlite"
        summary = build_turkey_core_db(fixture, out1)
        summary_again = build_turkey_core_db(fixture, out2)

        # --- source untouched --------------------------------------------
        assert _stat_identity(fixture) == src_identity, "source size/mtime changed"
        assert _sha256_file(fixture) == src_sha, "source sha256 changed"
        assert summary["source_unchanged"] is True
        assert summary["source_counts"]["dtcs"] == 8

        # --- deterministic output ----------------------------------------
        assert Path(out1).read_bytes() == Path(out2).read_bytes(), (
            "two builds from identical input differ"
        )
        assert summary["output_sha256"] == summary_again["output_sha256"]

        # --- expected counts ---------------------------------------------
        expected_counts = {
            "dtcs": 6,
            "dids_pids": 2,
            "proxi_coding": 1,
            "ecus": 1,
            "seedkey_refs": 1,
            "routines": 1,
            "can_messages": 1,
            "manuals": 1,
            "translations": 2,
            "wmi": 2,
            "ecu_topology": 3,
            "dataset_ledger": 2,
            "file_ledger": 2,
            "sources": 7,
        }
        assert summary["tables"] == expected_counts, (
            f"unexpected counts: {summary['tables']}"
        )
        assert len(summary["selected_brands"]) == 14
        assert summary["unresolved_source_refs_count"] == 0
        assert summary["near_target"] in (True, False)
        assert "MiB" in summary["size_note"]

        # --- open output read-only and inspect ---------------------------
        con = sqlite3.connect(_ro_uri(Path(out1)), uri=True)
        con.execute("PRAGMA query_only = ON")
        try:
            assert con.execute("PRAGMA integrity_check").fetchone()[0] == "ok"
            try:
                con.execute("CREATE TABLE _should_fail(x)")
                raise AssertionError("read-only output accepted a write")
            except sqlite3.OperationalError:
                pass

            # schema fidelity for tables/indexes/FTS DDL
            src_con = sqlite3.connect(_ro_uri(fixture), uri=True)
            try:
                src_schema = {
                    (r[0], r[1]): r[2]
                    for r in src_con.execute(
                        "SELECT type, name, sql FROM sqlite_master WHERE sql IS NOT NULL"
                    )
                }
            finally:
                src_con.close()
            out_schema = {
                (r[0], r[1]): r[2]
                for r in con.execute(
                    "SELECT type, name, sql FROM sqlite_master WHERE sql IS NOT NULL"
                )
            }
            for table in (
                "dtcs", "dids_pids", "proxi_coding", "ecus", "seedkey_refs",
                "routines", "can_messages", "manuals", "translations", "wmi",
                "ecu_topology", "dataset_ledger", "file_ledger", "sources",
            ):
                assert out_schema[("table", table)] == src_schema[("table", table)], (
                    f"table DDL changed for {table}"
                )
            for fts_table in summary["fts_tables"]:
                assert out_schema[("table", fts_table)] == src_schema[("table", fts_table)], (
                    f"FTS DDL changed for {fts_table}"
                )
            for (typ, name), sql in src_schema.items():
                if typ == "index" and name.startswith("idx_"):
                    assert out_schema.get((typ, name)) == sql, f"index DDL changed: {name}"
            for table in (
                "dtcs", "dids_pids", "proxi_coding", "ecus", "seedkey_refs",
                "routines", "can_messages", "manuals", "translations", "wmi",
                "ecu_topology", "sources",
            ):
                ddl = out_schema[("table", table)]
                assert "CHECK (vehicle_verified = 0)" in ddl, (
                    f"vehicle_verified CHECK missing from {table}"
                )
                bad = con.execute(
                    f"SELECT COUNT(*) FROM {_quote_ident(table)} "
                    "WHERE vehicle_verified <> 0 OR vehicle_verified IS NULL"
                ).fetchone()[0]
                assert bad == 0, f"vehicle_verified invariant broken in {table}"

            # exact selections
            dtcs_rows = set(
                con.execute("SELECT code, brand FROM dtcs").fetchall()
            )
            assert dtcs_rows == {
                ("P0100", "renault"),
                ("P0200", "vag"),
                ("P0300", "bmw"),
                ("P0500", "vw"),
                ("P0600", "psa"),
                ("P0700", "fiat"),
            }, f"unexpected dtcs rows: {dtcs_rows}"
            tr_values = sorted(
                r[0] for r in con.execute("SELECT value FROM translations").fetchall()
            )
            assert tr_values == ["Hava akış ölçer", "Silindir ateşleme"], tr_values
            assert con.execute(
                "SELECT COUNT(*) FROM translations WHERE locale <> 'tr'"
            ).fetchone()[0] == 0

            # all ecu_topology rows preserved verbatim
            topo_cols = [
                r[1] for r in con.execute("PRAGMA table_info(ecu_topology)")
            ]
            qcols = ", ".join(_quote_ident(c) for c in topo_cols)
            out_topo = con.execute(
                f"SELECT {qcols} FROM ecu_topology ORDER BY id"
            ).fetchall()
            src_con = sqlite3.connect(_ro_uri(fixture), uri=True)
            try:
                src_topo = src_con.execute(
                    f"SELECT {qcols} FROM ecu_topology ORDER BY id"
                ).fetchall()
            finally:
                src_con.close()
            assert out_topo == src_topo and len(out_topo) == 3
            assert {row[1] for row in out_topo} == {"volkswagen", "bmw", "mazda"}

            # wmi + ledgers copied in full
            assert con.execute("SELECT COUNT(*) FROM wmi").fetchone()[0] == 2
            assert con.execute("SELECT COUNT(*) FROM dataset_ledger").fetchone()[0] == 2
            assert con.execute("SELECT COUNT(*) FROM file_ledger").fetchone()[0] == 2

            # referenced sources copied; unreferenced/excluded sources omitted
            src_keys = {
                r[0] for r in con.execute("SELECT source_key FROM sources").fetchall()
            }
            assert src_keys == {
                "fixture/renault.json",
                "fixture/vag.json",
                "fixture/bmw.json",
                "fixture/psa.json",
                "fixture/shared.json",
                "fixture/topology.json",
                "fixture/wmi.json",
            }, f"unexpected sources: {src_keys}"

            # FTS5 external-content indexes rebuilt for sliced content
            assert set(summary["fts_tables"]) == {
                "dtcs_fts", "dids_pids_fts", "proxi_coding_fts", "ecus_fts",
                "seedkey_refs_fts", "manuals_fts", "can_messages_fts",
            }
            assert _fts_count(con, "dtcs_fts", "selectedterm") == 1
            assert _fts_count(con, "dtcs_fts", "hiddenterm") == 0
            assert _fts_count(con, "dtcs_fts", "bmwtrterm") == 1
            assert _fts_count(con, "dtcs_fts", "genericterm") == 0
            assert _fts_count(con, "dids_pids_fts", "selectedpidterm") == 1
            assert _fts_count(con, "dids_pids_fts", "hiddenpidterm") == 0
            assert _fts_count(con, "proxi_coding_fts", "selectedproxiterm") == 1
            assert _fts_count(con, "proxi_coding_fts", "hiddenproxiterm") == 0
            assert _fts_count(con, "ecus_fts", "selectedecuterm") == 1
            assert _fts_count(con, "ecus_fts", "hiddenecuterm") == 0
            assert _fts_count(con, "seedkey_refs_fts", "selectedseedterm") == 1
            assert _fts_count(con, "seedkey_refs_fts", "hiddenseedterm") == 0
            assert _fts_count(con, "manuals_fts", "selectedmanualterm") == 1
            assert _fts_count(con, "manuals_fts", "hiddenmanualterm") == 0
            assert _fts_count(con, "can_messages_fts", "selectedcanterm") == 1
            assert _fts_count(con, "can_messages_fts", "hiddencanterm") == 0
        finally:
            con.close()

        # --- CLI --json + clean errors -----------------------------------
        out_json = tmp / "out_json.sqlite"
        buf = io.StringIO()
        with redirect_stdout(buf):
            rc = main(["--source", str(fixture), "--out", str(out_json), "--json"])
        assert rc == 0, f"--json CLI returned {rc}"
        parsed = json.loads(buf.getvalue())
        assert parsed["tables"] == expected_counts
        assert Path(out_json).read_bytes() == Path(out1).read_bytes()

        missing_src = tmp / "does_not_exist.sqlite"
        out_bad = tmp / "should_not_exist.sqlite"
        err = io.StringIO()
        with redirect_stderr(err):
            rc = main(["--source", str(missing_src), "--out", str(out_bad)])
        assert rc == 1 and "not found" in err.getvalue().lower()
        assert not out_bad.exists()

        corrupt = tmp / "corrupt.sqlite"
        corrupt.write_bytes(b"this is definitely not a sqlite database" * 8)
        corrupt_before = (corrupt.stat().st_size, corrupt.stat().st_mtime_ns, corrupt.read_bytes())
        err = io.StringIO()
        with redirect_stderr(err):
            rc = main(["--source", str(corrupt), "--out", str(out_bad)])
        assert rc == 1
        assert "corrupt" in err.getvalue().lower() or "not a database" in err.getvalue().lower(), (
            err.getvalue()
        )
        assert not out_bad.exists()
        assert (corrupt.stat().st_size, corrupt.stat().st_mtime_ns, corrupt.read_bytes()) == corrupt_before

        _expect_core_error(
            lambda: build_turkey_core_db(missing_src, out_bad),
            "not found", "missing source",
        )
        _expect_core_error(
            lambda: build_turkey_core_db(fixture, fixture),
            "--out must differ", "source overwrite guard",
        )
        out_over = tmp / "over_limit.sqlite"
        _expect_core_error(
            lambda: build_turkey_core_db(fixture, out_over, max_mb=0.0001),
            "--max-mb", "max-mb guard",
        )
        assert not out_over.exists()
        assert _stat_identity(fixture) == src_identity and _sha256_file(fixture) == src_sha

        print(
            "selftest OK: build_turkey_core_db — "
            f"{summary['copied_rows_total']} rows across {len(summary['tables'])} tables "
            f"({summary['output_bytes']} bytes, {summary['output_mib']:.2f} MiB), "
            "7 FTS5 tables rebuilt, all ecu_topology + TR DTCs/translations kept, "
            "unselected non-TR rows excluded, vehicle_verified=0 intact, "
            "source untouched, deterministic output, read-only open verified, "
            "clean errors verified"
        )
    finally:
        for path in sorted(tmp.rglob("*"), reverse=True):
            try:
                if path.is_file() or path.is_symlink():
                    path.unlink()
                elif path.is_dir():
                    path.rmdir()
            except OSError:
                pass
        try:
            tmp.rmdir()
        except OSError:
            pass


# ---------------------------------------------------------------------------
# CLI
# ---------------------------------------------------------------------------
def parse_args(argv: list[str] | None = None) -> argparse.Namespace:
    parser = argparse.ArgumentParser(
        description=(
            "Build the optional Türkiye Çekirdek (Turkish core) SQLite slice "
            "from an existing unified OpenLaunch SQLite DB (source is read-only)."
        )
    )
    parser.add_argument(
        "--source",
        default=None,
        help=(
            "Source unified SQLite DB (default: $OPENLAUNCH_UNIFIED_DB or "
            "data/openlaunch_unified.sqlite under repo root); opened mode=ro."
        ),
    )
    parser.add_argument(
        "--out",
        default=None,
        help=(
            "Output slice path (default: $OPENLAUNCH_TURKEY_CORE_DB or "
            "data/openlaunch_turkey_core.sqlite under repo root); written atomically."
        ),
    )
    parser.add_argument(
        "--json",
        action="store_true",
        help="Print only the machine-readable JSON summary to stdout.",
    )
    parser.add_argument(
        "--max-mb",
        type=float,
        default=None,
        help="Optional hard ceiling in MiB; fail cleanly before replacing --out.",
    )
    parser.add_argument(
        "--selftest",
        action="store_true",
        help="Run the temporary synthetic-fixture selftest (touches no data/ files).",
    )
    return parser.parse_args(argv)


def main(argv: list[str] | None = None) -> int:
    args = parse_args(argv)
    if args.selftest:
        try:
            selftest()
        except Exception as exc:  # noqa: BLE001
            print(f"build_turkey_core_db: selftest FAILED: {exc}", file=sys.stderr)
            return 1
        return 0

    source = args.source or os.environ.get(SOURCE_ENV) or str(DEFAULT_SOURCE)
    out = args.out or os.environ.get(OUT_ENV) or str(DEFAULT_OUT)
    try:
        summary = build_turkey_core_db(source, out, max_mb=args.max_mb)
    except CoreDbError as exc:
        print(f"build_turkey_core_db: error: {exc}", file=sys.stderr)
        return 1
    except (OSError, sqlite3.Error) as exc:
        print(f"build_turkey_core_db: error: {exc}", file=sys.stderr)
        return 1

    if args.json:
        print(json.dumps(summary, ensure_ascii=False, indent=2, sort_keys=True))
    else:
        _print_summary(summary)
    return 0


if __name__ == "__main__":
    sys.exit(main())
