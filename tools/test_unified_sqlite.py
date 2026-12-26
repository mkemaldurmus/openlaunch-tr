#!/usr/bin/env python3
"""Verification suite for the unified OpenLaunch SQLite index (WP10).

Standard-library only. Runs against data/openlaunch_unified.sqlite (invokes
tools/build_unified_sqlite.py when the DB is missing). Verifies schema,
provenance/confidence invariants, dedup/normalization, grounded row counts,
samples, FTS5 search, exact-lookup latency and that the generated DB remains
gitignored/untracked.
"""

from __future__ import annotations

import json
import os
import shutil
import sqlite3
import statistics
import subprocess
import sys
import tempfile
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
DB_PATH = ROOT / "data" / "openlaunch_unified.sqlite"
BUILD_SCRIPT = ROOT / "tools" / "build_unified_sqlite.py"

ALLOWED_CONFIDENCE = {
    "oem_manual",
    "multi_source_confirmed",
    "forum_reported",
    "imported_unverified",
}

COMMON_PROV = {"source", "sources", "license", "tier", "confidence", "vehicle_verified"}

REQUIRED_TABLES = {
    "dtcs": {
        "code",
        "brand",
        "scope",
        "title",
        "title_tr",
        "description",
        "description_tr",
        "aliases",
        "related_codes",
        "extra",
        "conflicts",
    },
    "dids_pids": {
        "kind",
        "identifier",
        "name",
        "description",
        "brand",
        "scope",
        "header",
        "ecu",
        "unit",
        "formula",
        "min_value",
        "max_value",
        "aliases",
        "extra",
        "conflicts",
    },
    "proxi_coding": {
        "kind",
        "identifier",
        "brand",
        "platform",
        "scope",
        "byte_index",
        "bit_mask",
        "feature",
        "values_json",
        "notes",
        "aliases",
        "extra",
        "conflicts",
    },
    "ecus": {
        "kind",
        "identifier",
        "name",
        "brand",
        "scope",
        "platform",
        "part_number",
        "engine",
        "vehicle",
        "tx_id",
        "rx_id",
        "protocol",
        "keys",
        "aliases",
        "extra",
        "conflicts",
    },
    "seedkey_refs": {
        "kind",
        "identifier",
        "name",
        "provider",
        "access_level",
        "seed_length",
        "key_length",
        "brand",
        "scope",
        "keys",
        "aliases",
        "extra",
        "conflicts",
    },
    "sources": {
        "source_key",
        "path",
        "title",
        "kind",
        "license",
        "tier",
        "confidence",
        "vehicle_verified",
        "sha256",
        "bytes",
        "records",
        "url",
        "notes",
        "source",
        "sources",
    },
}

EXTRA_TABLES = {
    "routines": {
        "kind",
        "identifier",
        "name",
        "description",
        "ecu",
        "routine_id",
        "options",
        "procedure",
        "brand",
        "scope",
        "extra",
        "conflicts",
    },
    "can_messages": {
        "kind",
        "identifier",
        "name",
        "bus",
        "dlc",
        "period_ms",
        "content",
        "fields_json",
        "brand",
        "vehicle",
        "scope",
        "extra",
        "conflicts",
    },
    "manuals": {
        "kind",
        "identifier",
        "title",
        "path",
        "url",
        "chars",
        "keywords",
        "content",
        "brand",
        "scope",
        "extra",
        "conflicts",
    },
    "translations": {
        "locale",
        "context",
        "key",
        "value",
        "scope",
        "extra",
        "conflicts",
    },
    "wmi": {"kind", "code", "name", "scope", "extra"},
}

ALL_DATA_TABLES = list(REQUIRED_TABLES) + list(EXTRA_TABLES)

JSON_COLUMNS = {
    "dtcs": ["aliases", "related_codes", "sources", "extra", "conflicts"],
    "dids_pids": ["aliases", "sources", "extra", "conflicts"],
    "proxi_coding": ["values_json", "aliases", "sources", "extra", "conflicts"],
    "ecus": ["keys", "aliases", "sources", "extra", "conflicts"],
    "seedkey_refs": ["keys", "aliases", "sources", "extra", "conflicts"],
    "routines": ["sources", "extra", "conflicts"],
    "can_messages": ["fields_json", "sources", "extra", "conflicts"],
    "manuals": ["keywords", "sources", "extra", "conflicts"],
    "translations": ["sources", "extra", "conflicts"],
    "wmi": ["sources", "extra"],
    "sources": ["sources"],
}

ARRAY_COLUMNS = {
    "dtcs": ["aliases", "related_codes", "sources", "conflicts"],
    "dids_pids": ["aliases", "sources", "conflicts"],
    "proxi_coding": ["aliases", "sources", "conflicts"],
    "ecus": ["aliases", "sources", "conflicts"],
    "seedkey_refs": ["aliases", "sources", "conflicts"],
    "routines": ["sources", "conflicts"],
    "can_messages": ["sources", "conflicts"],
    "manuals": ["sources", "conflicts"],
    "translations": ["sources", "conflicts"],
    "wmi": ["sources"],
    "sources": ["sources"],
}

MINIMUMS = {
    "dtcs": 80000,
    "dids_pids": 62000,
    "proxi_coding": 3400,
    "ecus": 3500,
    "seedkey_refs": 2700,
    "sources": 550,
    "routines": 3500,
    "can_messages": 70,
    "manuals": 110,
    "translations": 9500,
    "wmi": 900,
}

DEDUP_KEYS = {
    "dtcs": ("code", "brand", "scope"),
    "dids_pids": ("kind", "identifier", "brand", "scope"),
    "proxi_coding": ("kind", "identifier", "platform", "scope"),
    "ecus": ("kind", "identifier", "brand", "scope"),
    "seedkey_refs": ("kind", "identifier", "provider", "scope"),
    "routines": ("kind", "identifier", "brand", "scope"),
    "can_messages": ("kind", "identifier", "scope"),
    "manuals": ("kind", "identifier"),
    "translations": ("locale", "context", "key", "scope"),
    "wmi": ("kind", "code", "scope"),
    "sources": ("source_key",),
}

CANONICAL_FIELDS = [
    ("dtcs", "code"),
    ("dids_pids", "identifier"),
    ("proxi_coding", "identifier"),
    ("ecus", "identifier"),
    ("seedkey_refs", "identifier"),
    ("can_messages", "identifier"),
    ("manuals", "identifier"),
]

FTS_EXPECTED = [
    ("dtcs_fts", "dtcs"),
    ("dids_pids_fts", "dids_pids"),
    ("proxi_coding_fts", "proxi_coding"),
    ("ecus_fts", "ecus"),
    ("seedkey_refs_fts", "seedkey_refs"),
    ("manuals_fts", "manuals"),
    ("can_messages_fts", "can_messages"),
]


class Checker:
    def __init__(self) -> None:
        self.passed = 0
        self.failed: list[str] = []

    def check(self, name: str, cond: bool, detail: str = "") -> bool:
        if cond:
            self.passed += 1
            print(f"[PASS] {name}" + (f" — {detail}" if detail else ""))
        else:
            self.failed.append(name)
            print(f"[FAIL] {name}" + (f" — {detail}" if detail else ""))
        return cond

    def section(self, title: str) -> None:
        print(f"\n== {title} ==")


def table_exists(con: sqlite3.Connection, name: str) -> bool:
    return (
        con.execute(
            "SELECT COUNT(*) FROM sqlite_master WHERE type IN ('table','view') AND name=?",
            (name,),
        ).fetchone()[0]
        > 0
    )


def table_columns(con: sqlite3.Connection, name: str) -> set[str]:
    return {row[1] for row in con.execute(f"PRAGMA table_info({name})")}


def scalar(con: sqlite3.Connection, sql: str, params: tuple = ()):
    row = con.execute(sql, params).fetchone()
    return row[0] if row else None


def ensure_db(ck: Checker) -> bool:
    if DB_PATH.exists():
        return True
    ck.section("Database missing — invoking builder")
    if not BUILD_SCRIPT.exists():
        ck.check("build script exists", False, str(BUILD_SCRIPT))
        return False
    print(f"data/openlaunch_unified.sqlite not found; running {BUILD_SCRIPT.relative_to(ROOT)} ...")
    proc = subprocess.run(
        [sys.executable, str(BUILD_SCRIPT)],
        cwd=str(ROOT),
        text=True,
        capture_output=True,
    )
    if proc.stdout:
        print(proc.stdout.rstrip())
    if proc.stderr:
        print(proc.stderr.rstrip(), file=sys.stderr)
    ok = proc.returncode == 0 and DB_PATH.exists()
    ck.check(
        "builder invocation produced data/openlaunch_unified.sqlite",
        ok,
        f"exit={proc.returncode}",
    )
    return ok


def discover_dataset_keys(root: Path) -> set[str]:
    """Mirror tools/data_inventory.py discover_dataset_dirs / dataset_of."""
    keys: set[str] = set()
    try:
        top_entries = sorted(os.scandir(root), key=lambda e: e.name)
    except OSError:
        return keys
    has_root_files = False
    for top in top_entries:
        try:
            if not top.is_dir(follow_symlinks=False):
                if top.is_file(follow_symlinks=False) or top.is_symlink():
                    has_root_files = True
                continue
        except OSError:
            continue
        has_subdirs = False
        has_direct_files = False
        try:
            children = sorted(os.scandir(top.path), key=lambda e: e.name)
        except OSError:
            children = []
        for child in children:
            try:
                if child.is_dir(follow_symlinks=False):
                    has_subdirs = True
                    keys.add(f"{top.name}/{child.name}")
                elif child.is_file(follow_symlinks=False) or child.is_symlink():
                    has_direct_files = True
            except OSError:
                continue
        if has_direct_files or not has_subdirs:
            keys.add(top.name)
    if has_root_files:
        keys.add("(root)")
    return keys


def verify_dataset_ledger(con: sqlite3.Connection, ck: Checker) -> None:
    ck.section("WP18-B dataset_ledger reconciliation & tags")
    exists = table_exists(con, "dataset_ledger")
    ck.check("dataset_ledger table exists", exists)
    if not exists:
        return
    required_cols = {
        "dataset", "status", "ingestor", "file_count", "total_bytes",
        "latest_mtime_ns", "sqlite_rows", "license", "reason", "synced_at",
    }
    cols = table_columns(con, "dataset_ledger")
    ck.check(
        "dataset_ledger has required columns",
        required_cols <= cols,
        f"missing={sorted(required_cols - cols)}",
    )
    rows = con.execute(
        "SELECT dataset, status, ingestor, file_count, total_bytes, latest_mtime_ns, "
        "sqlite_rows, license, reason, synced_at FROM dataset_ledger ORDER BY dataset"
    ).fetchall()
    ledger_keys = {r[0] for r in rows}
    disk_keys = discover_dataset_keys(ROOT / "data")
    ck.check(
        "dataset_ledger row count == disk dataset folders (exact reconciliation)",
        len(rows) == len(disk_keys) and ledger_keys == disk_keys,
        f"ledger={len(rows)} disk={len(disk_keys)} "
        f"missing_in_ledger={sorted(disk_keys - ledger_keys)[:5]} "
        f"extra_in_ledger={sorted(ledger_keys - disk_keys)[:5]}",
    )
    allowed_status = {
        "IN_SQLITE", "ATTACHED_SQLITE", "EXTERNAL_TOOL", "NO_USABLE_DATA", "UNLINKED_DATA",
    }
    by_status: dict[str, int] = {}
    bad_status = []
    unlinked = []
    zero_in_sqlite = []
    empty_reason = []
    for dataset, status, ingestor, file_count, total_bytes, latest, sqlite_rows, lic, reason, synced in rows:
        by_status[status] = by_status.get(status, 0) + 1
        if status not in allowed_status:
            bad_status.append((dataset, status))
        if status == "UNLINKED_DATA":
            unlinked.append(dataset)
        if status == "IN_SQLITE" and int(sqlite_rows or 0) <= 0:
            zero_in_sqlite.append(dataset)
        if status != "IN_SQLITE" and not str(reason or "").strip():
            empty_reason.append(dataset)
    print("  dataset_ledger status counts: " + ", ".join(
        f"{k}={by_status.get(k, 0)}" for k in sorted(allowed_status)
    ))
    ck.check("dataset_ledger statuses are valid", not bad_status, f"bad={bad_status[:5]}")
    ck.check("dataset_ledger UNLINKED_DATA == 0", not unlinked, f"unlinked={unlinked[:10]}")
    ck.check(
        "dataset_ledger every IN_SQLITE row has sqlite_rows > 0",
        not zero_in_sqlite,
        f"zero_rows={zero_in_sqlite[:10]}",
    )
    ck.check(
        "dataset_ledger every non-IN_SQLITE row has non-empty reason",
        not empty_reason,
        f"missing_reason={empty_reason[:10]}",
    )
    unattached = scalar(
        con, "SELECT COUNT(*) FROM dataset_ledger WHERE dataset='bmw/bmw-unified-db' AND status='ATTACHED_SQLITE'"
    )
    ck.check("bmw/bmw-unified-db is ATTACHED_SQLITE", unattached == 1, f"count={unattached}")
    # data_tags.json must have zero UNLINKED_DATA entries and cover all disk datasets.
    tags_path = ROOT / "tools" / "data_tags.json"
    try:
        tags_raw = json.loads(tags_path.read_text(encoding="utf-8"))
        tags = tags_raw.get("tags", {})
    except Exception as exc:
        tags = {}
        ck.check("tools/data_tags.json parses", False, str(exc))
    unlinked_tags = [k for k, v in tags.items() if isinstance(v, dict) and v.get("tag") == "UNLINKED_DATA"]
    missing_tags = sorted(disk_keys - set(tags))
    ck.check(
        "data_tags.json has 0 UNLINKED_DATA tags (--unlinked-only empty)",
        not unlinked_tags,
        f"unlinked={unlinked_tags[:10]}",
    )
    ck.check(
        "data_tags.json covers every disk dataset",
        not missing_tags,
        f"missing={missing_tags[:10]}",
    )
    bad_tag_reasons = [
        k for k, v in tags.items()
        if not isinstance(v, dict) or not str(v.get("reason") or "").strip()
    ]
    ck.check(
        "data_tags.json every entry has a non-empty reason",
        not bad_tag_reasons,
        f"bad={bad_tag_reasons[:10]}",
    )


def _find_cli_binary() -> Path | None:
    candidates = [
        c for c in (
            ROOT / "target" / "release" / "openlaunch-cli",
            ROOT / "target" / "debug" / "openlaunch-cli",
        )
        if c.is_file()
    ]
    if not candidates:
        return None
    return max(candidates, key=lambda p: p.stat().st_mtime_ns)


def _ensure_cli_binary(ck: Checker) -> Path | None:
    binary = _find_cli_binary()
    if binary is not None:
        return binary
    print("openlaunch-cli binary missing; building debug binary for live freshness regression ...")
    proc = subprocess.run(
        ["cargo", "build", "--offline", "--locked", "-p", "openlaunch-cli"],
        cwd=str(ROOT),
        text=True,
        capture_output=True,
    )
    binary = _find_cli_binary()
    ck.check(
        "openlaunch-cli binary available for live freshness regression",
        proc.returncode == 0 and binary is not None,
        f"rc={proc.returncode} stderr={proc.stderr.strip()[-300:]}",
    )
    return binary


def _run_cli_json(binary: Path, args: list[str], data_dir: Path) -> dict:
    env = dict(os.environ)
    env["OPENLAUNCH_DATA_DIR"] = str(data_dir)
    proc = subprocess.run(
        [str(binary), *args],
        cwd=str(ROOT),
        env=env,
        text=True,
        capture_output=True,
    )
    if proc.returncode != 0:
        raise RuntimeError(
            f"CLI failed rc={proc.returncode}: {' '.join(args)}\n{proc.stdout}\n{proc.stderr}"
        )
    return json.loads(proc.stdout)


def verify_live_new_dataset_regression(ck: Checker) -> None:
    """End-to-end: new folder -> Rust check_data_freshness catches it ->
    sync_data.py --index-dataset auto-sniffs into SQLite -> search finds it."""
    ck.section("WP18-B live new-dataset freshness -> auto-sniff -> search regression")
    binary = _ensure_cli_binary(ck)
    ck.check("CLI binary for live regression", binary is not None, str(binary))
    if binary is None:
        return
    tmp_root = Path(tempfile.mkdtemp(prefix="openlaunch_wp18b_live_", dir="/tmp/opencode" if Path("/tmp/opencode").is_dir() else None))
    try:
        tmp_data = tmp_root / "data"
        tmp_data.mkdir(parents=True)
        tmp_db = tmp_root / "live_copy.sqlite"
        shutil.copyfile(DB_PATH, tmp_db)
        # Mirror every existing ledger dataset key on disk with matching mtimes.
        src_con = sqlite3.connect(f"file:{db_path_uri(DB_PATH)}", uri=True)
        try:
            ledger_rows = src_con.execute(
                "SELECT dataset, latest_mtime_ns FROM dataset_ledger ORDER BY dataset"
            ).fetchall()
        finally:
            src_con.close()
        top_keys: set[str] = set()
        child_keys: list[str] = []
        for dataset, latest in ledger_rows:
            if dataset == "(root)":
                continue
            if "/" in dataset:
                child_keys.append(dataset)
            else:
                top_keys.add(dataset)
        # Create depth-2 dirs and set their mtime to the ledger value.
        for dataset in child_keys:
            d = tmp_data / dataset
            d.mkdir(parents=True, exist_ok=True)
        # Create top-level dirs; add a direct placeholder file when the top
        # key coexists with child folders (mirrors real disk layout).
        by_latest = {dataset: latest for dataset, latest in ledger_rows}
        for key in sorted(top_keys):
            d = tmp_data / key
            d.mkdir(parents=True, exist_ok=True)
            has_children = any(child.startswith(key + "/") for child in child_keys)
            if has_children:
                placeholder = d / "placeholder.dat"
                placeholder.write_bytes(b"x")
        # Root-level placeholder for "(root)" key.
        if any(dataset == "(root)" for dataset, _ in ledger_rows):
            root_placeholder = tmp_data / "root_placeholder.dat"
            root_placeholder.write_bytes(b"x")
        # Set all mtimes to the ledger latest values (0 when ledger None).
        for path in sorted(tmp_data.rglob("*")):
            latest = None
            rel = path.relative_to(tmp_data).as_posix()
            if path.parent == tmp_data:
                key = "(root)" if path.name.startswith("root_placeholder") else rel
            elif "/" in rel:
                key = "/".join(rel.split("/")[:2])
            else:
                key = rel
            latest = by_latest.get(key)
            ns = int(latest) if latest is not None else 0
            try:
                os.utime(path, ns=(ns, ns))
            except OSError:
                pass
        for key in sorted(set(top_keys) | {"(root)"} if any(d == "(root)" for d, _ in ledger_rows) else top_keys):
            target = tmp_data if key == "(root)" else tmp_data / key
            if target.is_dir():
                latest = by_latest.get(key)
                ns = int(latest) if latest is not None else 0
                try:
                    os.utime(target, ns=(ns, ns))
                except OSError:
                    pass
        # Freshness check before adding the new folder should be clean.
        before = _run_cli_json(
            binary, ["data-status", "--unified-db", str(tmp_db)], tmp_data
        )
        ck.check(
            "temp mirrored data root is clean before new folder",
            before.get("freshness", {}).get("stale") is False,
            f"freshness={before.get('freshness')}",
        )
        # Add a brand-new dataset folder with a Torque CSV PID.
        sample_dir = tmp_data / "wp18b_live_sample"
        sample_dir.mkdir()
        (sample_dir / "sample_pids.csv").write_text(
            '"Name","ShortName","ModeAndPID","Equation","Min Value","Max Value","Units","Header"\n'
            '"WP18BZebraBoost","WP18B","221234","(A*256+B)/4",0,8000,"rpm","7E0"\n',
            encoding="utf-8",
        )
        caught = _run_cli_json(
            binary, ["data-status", "--unified-db", str(tmp_db)], tmp_data
        )
        fresh = caught.get("freshness", {})
        ck.check(
            "Rust check_data_freshness catches newly added dataset folder",
            fresh.get("stale") is True
            and "wp18b_live_sample" in (fresh.get("new_datasets") or [])
            and bool(caught.get("stale_data_warning")),
            f"freshness={fresh} warning={caught.get('stale_data_warning')}",
        )
        # One command: sync_data.py --index-dataset auto-sniffs into SQLite.
        proc = subprocess.run(
            [
                sys.executable, "-B", str(ROOT / "tools" / "sync_data.py"),
                "--index-dataset", str(sample_dir),
                "--data-root", str(tmp_data),
                "--db", str(tmp_db),
                "--strict",
            ],
            cwd=str(ROOT),
            text=True,
            capture_output=True,
        )
        ck.check(
            "sync_data.py --index-dataset auto-sniffs new folder into SQLite (strict)",
            proc.returncode == 0,
            f"rc={proc.returncode} out={proc.stdout.strip()[-300:]} err={proc.stderr.strip()[-300:]}",
        )
        after = _run_cli_json(
            binary, ["data-status", "--unified-db", str(tmp_db)], tmp_data
        )
        after_fresh = after.get("freshness", {})
        ck.check(
            "freshness is clean after incremental auto-sniff index",
            after_fresh.get("stale") is False
            and "wp18b_live_sample" not in (after_fresh.get("new_datasets") or []),
            f"freshness={after_fresh}",
        )
        search = _run_cli_json(
            binary,
            ["search", "WP18BZebraBoost", "--unified-db", str(tmp_db), "--limit", "5"],
            tmp_data,
        )
        results = search.get("results") or []
        found = any(
            "ZEBRA" in str(r.get("title", "")).upper()
            or "ZEBRA" in str(r.get("description", "")).upper()
            or str(r.get("identifier", "")).upper() == "221234"
            for r in results
        )
        ck.check(
            "CLI search finds newly auto-sniffed dataset row (FTS)",
            search.get("command") == "search" and search.get("count", 0) >= 1 and found,
            f"count={search.get('count')} results={results[:2]}",
        )
    finally:
        shutil.rmtree(tmp_root, ignore_errors=True)


def db_path_uri(path: Path) -> str:
    return str(path.resolve())


def verify_schema(con: sqlite3.Connection, ck: Checker) -> bool:
    ck.section("Schema and required tables")
    ok = True
    for table, required_cols in {**REQUIRED_TABLES, **EXTRA_TABLES}.items():
        exists = table_exists(con, table)
        missing = (required_cols | COMMON_PROV) - table_columns(con, table) if exists else set()
        good = exists and not missing
        detail = "ok" if good else ("missing table" if not exists else f"missing columns: {sorted(missing)}")
        ok = ck.check(f"table {table} has required columns", good, detail) and ok
    # FTS5 virtual tables
    fts_rows = {
        r[0]: r[1]
        for r in con.execute(
            "SELECT name, sql FROM sqlite_master WHERE type='table' AND name LIKE '%_fts'"
        )
    }
    for fts, base in FTS_EXPECTED:
        sql = fts_rows.get(fts, "") or ""
        good = fts in fts_rows and "fts5" in sql.lower() and table_exists(con, base)
        ck.check(f"FTS5 virtual table {fts} exists (external content {base})", good)
        if good:
            fts_count = scalar(con, f"SELECT COUNT(*) FROM {fts}")
            base_count = scalar(con, f"SELECT COUNT(*) FROM {base}")
            ck.check(
                f"{fts} count matches {base}",
                fts_count == base_count,
                f"{fts_count} vs {base_count}",
            )
    return ok


def verify_counts(con: sqlite3.Connection, ck: Checker) -> dict[str, int]:
    ck.section("Grounded row counts")
    counts: dict[str, int] = {}
    for table in ALL_DATA_TABLES:
        n = scalar(con, f"SELECT COUNT(*) FROM {table}")
        counts[table] = n
        minimum = MINIMUMS.get(table, 1)
        ck.check(
            f"{table} row count >= {minimum}",
            n >= minimum,
            f"rows={n}",
        )
    print("\nTable row counts:")
    for table in ALL_DATA_TABLES:
        print(f"  {table:<14} {counts[table]:>8}")
    return counts


def verify_provenance(con: sqlite3.Connection, ck: Checker) -> None:
    ck.section("Provenance, confidence, license and vehicle_verified invariants")
    allowed = ",".join(f"'{c}'" for c in sorted(ALLOWED_CONFIDENCE))
    for table in ALL_DATA_TABLES:
        n = scalar(con, f"SELECT COUNT(*) FROM {table}")
        bad_vv = scalar(
            con,
            f"SELECT COUNT(*) FROM {table} WHERE vehicle_verified IS NULL OR vehicle_verified <> 0",
        )
        ck.check(
            f"{table}: every row vehicle_verified == 0",
            bad_vv == 0,
            f"violations={bad_vv}/{n}",
        )
        bad_conf = scalar(
            con,
            f"SELECT COUNT(*) FROM {table} WHERE confidence IS NULL OR confidence NOT IN ({allowed})",
        )
        ck.check(
            f"{table}: confidence in allowed set",
            bad_conf == 0,
            f"violations={bad_conf}",
        )
        bad_src = scalar(
            con,
            f"SELECT COUNT(*) FROM {table} WHERE source IS NULL OR trim(source) = ''",
        )
        ck.check(
            f"{table}: source non-empty",
            bad_src == 0,
            f"violations={bad_src}",
        )
        bad_lic = scalar(
            con,
            f"SELECT COUNT(*) FROM {table} WHERE license IS NULL OR trim(license) = ''",
        )
        ck.check(
            f"{table}: license non-empty (known or 'unspecified')",
            bad_lic == 0,
            f"violations={bad_lic}",
        )
        bad_tier = scalar(
            con,
            f"SELECT COUNT(*) FROM {table} WHERE tier IS NOT NULL AND (typeof(tier) != 'text' OR trim(tier) = '')",
        )
        ck.check(
            f"{table}: tier NULL or non-empty text",
            bad_tier == 0,
            f"violations={bad_tier}",
        )
        json_cols = JSON_COLUMNS.get(table, [])
        for col in json_cols:
            try:
                bad_json = scalar(
                    con,
                    f"SELECT COUNT(*) FROM {table} WHERE {col} IS NULL OR json_valid({col}) = 0",
                )
            except sqlite3.OperationalError:
                bad_json = 0
                for (val,) in con.execute(f"SELECT {col} FROM {table}"):
                    if val is None:
                        bad_json += 1
                        continue
                    try:
                        json.loads(val)
                    except Exception:
                        bad_json += 1
            ck.check(
                f"{table}.{col}: valid JSON on all rows",
                bad_json == 0,
                f"invalid={bad_json}",
            )
        for col in ARRAY_COLUMNS.get(table, []):
            try:
                bad_arr = scalar(
                    con,
                    f"SELECT COUNT(*) FROM {table} WHERE json_type({col}) IS NOT 'array'",
                )
                if col == "sources":
                    bad_arr += scalar(
                        con,
                        f"SELECT COUNT(*) FROM {table} WHERE json_array_length({col}) < 1",
                    )
            except sqlite3.OperationalError:
                bad_arr = 0
                for (val,) in con.execute(f"SELECT {col} FROM {table}"):
                    try:
                        parsed = json.loads(val)
                        if not isinstance(parsed, list) or (col == "sources" and not parsed):
                            bad_arr += 1
                    except Exception:
                        bad_arr += 1
            ck.check(
                f"{table}.{col}: JSON array" + (" non-empty" if col == "sources" else ""),
                bad_arr == 0,
                f"violations={bad_arr}",
            )

    # Referential integrity of every sources JSON array against sources table
    source_keys = {r[0] for r in con.execute("SELECT source_key FROM sources")}
    ck.check("sources table has >= 550 source keys", len(source_keys) >= 550, f"keys={len(source_keys)}")
    for table in ALL_DATA_TABLES:
        bad = 0
        bad_examples = []
        for src, js in con.execute(f"SELECT source, sources FROM {table}"):
            try:
                arr = json.loads(js)
            except Exception:
                bad += 1
                continue
            if not isinstance(arr, list) or not arr:
                bad += 1
                continue
            if any(k not in source_keys for k in arr):
                bad += 1
                if len(bad_examples) < 3:
                    bad_examples.append(arr[:2])
                continue
            if src not in arr or arr != sorted(set(arr)):
                bad += 1
                if len(bad_examples) < 3:
                    bad_examples.append({"source": src, "sources": arr[:3]})
        ck.check(
            f"{table}: provenance sources reference registered source keys (sorted/unique, source included)",
            bad == 0,
            f"bad={bad}" + (f" examples={bad_examples}" if bad_examples else ""),
        )
    # Source registry local files exist
    missing_files = [
        p
        for (p,) in con.execute("SELECT path FROM sources")
        if not (ROOT / p).exists()
    ]
    ck.check(
        "sources registry paths exist on disk",
        not missing_files,
        f"missing={missing_files[:3]} (count {len(missing_files)})",
    )
    # sha256 present and non-empty for local files
    bad_hash = scalar(
        con,
        "SELECT COUNT(*) FROM sources WHERE sha256 IS NULL OR length(sha256) != 64 OR bytes IS NULL",
    )
    ck.check("sources registry files hashed (sha256 + bytes)", bad_hash == 0, f"violations={bad_hash}")
    # license distribution summary
    print("\nSource license distribution:")
    for lic, n in con.execute(
        "SELECT license, COUNT(*) FROM sources GROUP BY 1 ORDER BY 2 DESC"
    ):
        print(f"  {lic:<42} {n:>5}")


def verify_dedup(con: sqlite3.Connection, ck: Checker) -> None:
    ck.section("Deduplication and canonicalization")
    for table, cols in DEDUP_KEYS.items():
        group = ",".join(cols)
        dup_groups = scalar(
            con,
            f"SELECT COUNT(*) FROM (SELECT {group}, COUNT(*) c FROM {table} GROUP BY {group} HAVING c > 1)",
        )
        ck.check(
            f"{table}: unique on ({group})",
            dup_groups == 0,
            f"duplicate groups={dup_groups}",
        )
    for table, col in CANONICAL_FIELDS:
        bad = scalar(
            con,
            f"SELECT COUNT(*) FROM {table} WHERE {col} IS NULL OR {col} = '' OR {col} != UPPER(TRIM({col}))",
        )
        ck.check(
            f"{table}.{col}: canonical uppercase/trimmed non-empty",
            bad == 0,
            f"violations={bad}",
        )
    # Merged duplicate sources preserved: check a multi-source row actually carries them
    merged = scalar(
        con,
        "SELECT COUNT(*) FROM dtcs WHERE json_array_length(sources) >= 2",
    )
    ck.check(
        "dtcs has multi-source merged rows preserving source lists",
        merged > 1000,
        f"multi_source_rows={merged}",
    )
    conflicts = scalar(con, "SELECT COUNT(*) FROM dtcs WHERE json_array_length(conflicts) > 0")
    ck.check(
        "dtcs conflicts preserved for disagreeing sources",
        conflicts > 0,
        f"rows_with_conflicts={conflicts}",
    )
    conflicts_dids = scalar(con, "SELECT COUNT(*) FROM dids_pids WHERE json_array_length(conflicts) > 0")
    ck.check(
        "dids_pids conflicts preserved for disagreeing sources",
        conflicts_dids > 0,
        f"rows_with_conflicts={conflicts_dids}",
    )


def verify_distributions(con: sqlite3.Connection, ck: Checker) -> None:
    ck.section("Confidence and tier distributions")
    print("\nConfidence distribution per table:")
    total_conf: dict[str, int] = {}
    for table in ALL_DATA_TABLES:
        dist = dict(
            con.execute(f"SELECT confidence, COUNT(*) FROM {table} GROUP BY 1 ORDER BY 2 DESC")
        )
        for k, v in dist.items():
            total_conf[k] = total_conf.get(k, 0) + v
        print(
            f"  {table:<14} "
            + ", ".join(f"{k}={v}" for k, v in sorted(dist.items(), key=lambda kv: -kv[1]))
        )
    print(
        "\nOverall confidence distribution: "
        + ", ".join(f"{k}={v}" for k, v in sorted(total_conf.items(), key=lambda kv: -kv[1]))
    )
    allowed = {k for k in total_conf if k in ALLOWED_CONFIDENCE}
    ck.check(
        "all observed confidence values are allowed",
        set(total_conf) <= ALLOWED_CONFIDENCE,
        f"observed={sorted(total_conf)}",
    )
    ck.check(
        "multiple confidence tiers are represented",
        len(allowed) >= 3,
        f"tiers={sorted(allowed)}",
    )
    print("\nTop tier values per table:")
    for table in ALL_DATA_TABLES:
        rows = con.execute(
            f"SELECT COALESCE(tier, 'NULL'), COUNT(*) FROM {table} GROUP BY 1 ORDER BY 2 DESC LIMIT 6"
        ).fetchall()
        print(f"  {table:<14} " + ", ".join(f"{t}={n}" for t, n in rows))


def verify_samples(con: sqlite3.Connection, ck: Checker) -> None:
    ck.section("Grounded sample rows and required non-empty fields")
    # OBDex + builtin Turkish translations
    row = con.execute(
        """SELECT title, title_tr, description, description_tr FROM dtcs
           WHERE code='P0100' AND brand='generic'"""
    ).fetchone()
    ck.check(
        "dtcs P0100 generic (OBDex + builtin TR) has EN/TR title & description",
        bool(row)
        and bool(row[0])
        and bool(row[1])
        and bool(row[2])
        and bool(row[3])
        and "Hava" in row[1]
        and "Hava" in row[3],
        str(row[:2] if row else None),
    )
    n_p0100 = scalar(con, "SELECT COUNT(*) FROM dtcs WHERE code='P0100'")
    ck.check("dtcs P0100 present across multiple brands", n_p0100 >= 5, f"rows={n_p0100}")
    # PyPSADiag Diagbox DTC
    row = con.execute(
        "SELECT description FROM dtcs WHERE code='B1000' AND brand='stellantis' AND scope='BCM'"
    ).fetchone()
    ck.check(
        "dtcs PyPSADiag Diagbox B1000 (BCM) present with description",
        bool(row and row[0] == "Calibration download"),
        f"row={row}",
    )
    n_b1000 = scalar(con, "SELECT COUNT(*) FROM dtcs WHERE code='B1000'")
    ck.check("dtcs B1000 present (multi-module/multi-brand)", n_b1000 >= 20, f"rows={n_b1000}")
    # Fiat EDC16C39 manual (110 DTCs, oem_manual)
    n_edc = scalar(
        con,
        "SELECT COUNT(*) FROM dtcs WHERE brand='fiat' AND scope='edc16c39' AND confidence='oem_manual'",
    )
    ck.check("Fiat EDC16C39 manual DTCs indexed (110, oem_manual)", n_edc == 110, f"rows={n_edc}")
    # Fiat PROXI byte 157
    row = con.execute(
        """SELECT feature, values_json, confidence FROM proxi_coding
           WHERE kind='proxi_byte' AND byte_index=157"""
    ).fetchone()
    vals = json.loads(row[1]) if row else {}
    ck.check(
        "Fiat PROXI byte 157 (Apple CarPlay) has 0x00/0x01 values",
        bool(row)
        and "CarPlay" in (row[0] or "")
        and "0x01" in vals
        and "Enabled" in vals.get("0x01", ""),
        f"feature={row[0] if row else None}",
    )
    ck.check(
        "Fiat PROXI byte 157 confidence is multi_source_confirmed",
        bool(row and row[2] == "multi_source_confirmed"),
        f"confidence={row[2] if row else None}",
    )
    n_proxi_bytes = scalar(
        con, "SELECT COUNT(*) FROM proxi_coding WHERE kind='proxi_byte'"
    )
    ck.check("Fiat PROXI verified byte set indexed (16 bytes)", n_proxi_bytes == 16, f"rows={n_proxi_bytes}")
    n_pq25 = scalar(con, "SELECT COUNT(*) FROM proxi_coding WHERE kind='vcds_coding'")
    ck.check("VAG PQ25 VCDS coding rules indexed (39)", n_pq25 == 39, f"rows={n_pq25}")
    n_pq25_b0 = scalar(
        con,
        "SELECT COUNT(*) FROM proxi_coding WHERE kind='vcds_coding' AND byte_index=0",
    )
    ck.check("VAG PQ25 byte 0 rules present", n_pq25_b0 >= 1, f"rows={n_pq25_b0}")
    # BMW BimmerCode 102613
    row = con.execute(
        "SELECT title, description FROM dtcs WHERE code='102613' AND brand='bmw'"
    ).fetchone()
    ck.check(
        "BMW BimmerCode DTC 102613 present with non-empty title/description",
        bool(row and row[0] and row[1] and "Hot film air mass meter" in row[0]),
        f"title={row[0] if row else None}",
    )
    n_bimmer = scalar(con, "SELECT COUNT(*) FROM dtcs WHERE brand='bmw' AND tier='bimmercode'")
    ck.check("BimmerCode DTC corpus indexed (>= 9,000 rows)", n_bimmer >= 9000, f"rows={n_bimmer}")
    # Beemuu BMW research DTC
    row = con.execute(
        "SELECT title FROM dtcs WHERE code='29CD' AND brand='bmw' LIMIT 1"
    ).fetchone()
    ck.check(
        "BeeEmUu BMW research DTC 29CD indexed",
        bool(row and row[0] and "Misfire cylinder 1" in row[0]),
        f"row={row}",
    )
    # Fiat 29-bit UDS PIDs
    row = con.execute(
        """SELECT name, unit, formula FROM dids_pids
           WHERE kind='fiat_uds_pid' AND identifier='2218E4' AND brand='fiat' LIMIT 1"""
    ).fetchone()
    ck.check(
        "Fiat 29-bit UDS PID 2218E4 (DPF) indexed with formula/unit",
        bool(row and row[1] == "%" and row[2] and "65535" in row[2]),
        f"row={row}",
    )
    n_danardi = scalar(con, "SELECT COUNT(*) FROM dids_pids WHERE kind='fiat_uds_pid'")
    ck.check("Fiat danardi78 UDS PID rows indexed (>= 170)", n_danardi >= 170, f"rows={n_danardi}")
    n_opel = scalar(con, "SELECT COUNT(*) FROM dids_pids WHERE kind='opel_dpf_pid'")
    ck.check("Opel diesel DPF PIDs indexed (5)", n_opel == 5, f"rows={n_opel}")
    # PSA-RE diag (Apache-2.0, generated JSON under data/stellantis/psa-re-parsed)
    n_psa_did = scalar(con, "SELECT COUNT(*) FROM dids_pids WHERE kind='psa_re_did'")
    ck.check("PSA-RE DID rows indexed (11,938)", n_psa_did == 11938, f"rows={n_psa_did}")
    n_psa_lid = scalar(con, "SELECT COUNT(*) FROM dids_pids WHERE kind='psa_re_lid'")
    ck.check("PSA-RE LID rows indexed (4,215)", n_psa_lid == 4215, f"rows={n_psa_lid}")
    n_psa_ioctl = scalar(con, "SELECT COUNT(*) FROM dids_pids WHERE kind='psa_re_ioctl'")
    ck.check("PSA-RE ioctl rows indexed (2,888)", n_psa_ioctl == 2888, f"rows={n_psa_ioctl}")
    row = con.execute(
        "SELECT name, ecu FROM dids_pids WHERE kind='psa_re_did' AND identifier='0021' AND brand='psa' LIMIT 1"
    ).fetchone()
    ck.check(
        "PSA-RE DID 0x0021 vehicle mileage indexed with ECU path",
        bool(row and row[0] == "Vehicle mileage" and row[1] == "CMM/INJ_ZNA_K_KWP"),
        f"row={row}",
    )
    n_psa_ecu = scalar(con, "SELECT COUNT(*) FROM ecus WHERE kind='psa_re_ecu'")
    ck.check("PSA-RE ECU metadata rows indexed (486)", n_psa_ecu == 486, f"rows={n_psa_ecu}")
    n_subaru_dtc = scalar(con, "SELECT COUNT(*) FROM dtcs WHERE brand='subaru' AND scope='subaru_dit'")
    ck.check("Subaru DIT logger DTC rows indexed (473 unique)", n_subaru_dtc == 473, f"rows={n_subaru_dtc}")
    row = con.execute(
        "SELECT title FROM dtcs WHERE brand='subaru' AND scope='subaru_dit' AND code='P000A' LIMIT 1"
    ).fetchone()
    ck.check(
        "Subaru DIT P000A description indexed",
        bool(row and row[0] and "Intake Camshaft" in row[0]),
        f"row={row}",
    )
    # Delphi DID sample
    row = con.execute(
        "SELECT name, scope FROM dids_pids WHERE kind='delphi_did' AND brand='bmw' AND identifier='F100' LIMIT 1"
    ).fetchone()
    ck.check(
        "Delphi-OBD BMW DID F100 indexed",
        bool(row and row[0]),
        f"row={row}",
    )
    # Marelli / EDC16 ECUs
    row = con.execute(
        "SELECT part_number, platform FROM ecus WHERE kind='marelli_catalog' AND name='MJD6F3B1' LIMIT 1"
    ).fetchone()
    ck.check(
        "Fiat Marelli catalog ECU MJD6F3B1 indexed with part number",
        bool(row and row[0] and len(row[0]) == 12),
        f"row={row}",
    )
    n_marelli = scalar(con, "SELECT COUNT(*) FROM ecus WHERE kind='marelli_catalog'")
    ck.check("Marelli catalog rows indexed (>= 500)", n_marelli >= 500, f"rows={n_marelli}")
    n_edc_compat = scalar(con, "SELECT COUNT(*) FROM ecus WHERE kind='edc16_compat'")
    ck.check("EDC16C39 compatibility list indexed (19)", n_edc_compat == 19, f"rows={n_edc_compat}")
    # UnlockECU
    row = con.execute(
        """SELECT name, provider, keys FROM seedkey_refs
           WHERE kind='unlockecu_ecu' AND identifier='ACC_205_ENTRIEGELN' LIMIT 1"""
    ).fetchone()
    ck.check(
        "UnlockECU ECU lookup acc_205_entriegeln returns provider + keys",
        bool(row and row[0] == "acc_205_entriegeln" and row[1] == "EDIFF290" and row[2] and "F6133C8" in row[2]),
        f"provider={row[1] if row else None}",
    )
    n_unlock = scalar(con, "SELECT COUNT(*) FROM seedkey_refs WHERE kind='unlockecu_ecu'")
    ck.check("UnlockECU deduped ECU rows indexed (>= 2,600)", n_unlock >= 2600, f"rows={n_unlock}")
    n_honda = scalar(
        con,
        "SELECT COUNT(*) FROM seedkey_refs WHERE kind='unlockecu_ecu' AND provider='HondaAlgo1'",
    )
    ck.check("UnlockECU HondaAlgo1 provider rows indexed", n_honda > 1000, f"rows={n_honda}")
    n_algos = scalar(con, "SELECT COUNT(*) FROM seedkey_refs WHERE kind='unlockecu_algorithm'")
    ck.check("UnlockECU Security/*.cs algorithm references indexed (43)", n_algos == 43, f"rows={n_algos}")
    # PSA keys
    row = con.execute(
        "SELECT keys FROM seedkey_refs WHERE kind='psa_ecu_key' AND identifier='NAC'"
    ).fetchone()
    ck.check(
        "PSA ECU key NAC -> D91C indexed",
        bool(row and json.loads(row[0]) == ["D91C"]),
        f"keys={row[0] if row else None}",
    )
    n_psa = scalar(con, "SELECT COUNT(*) FROM seedkey_refs WHERE kind='psa_ecu_key'")
    ck.check("PSA ECU_KEYS.md rows indexed (>= 130)", n_psa >= 130, f"rows={n_psa}")
    # Beemuu signals / EV / wican / renault / community sheets
    n_beemuu = scalar(con, "SELECT COUNT(*) FROM dids_pids WHERE kind='beemuu_signal'")
    ck.check("BeeEmUu signal index rows indexed (>= 200)", n_beemuu >= 200, f"rows={n_beemuu}")
    n_ev = scalar(con, "SELECT COUNT(*) FROM dids_pids WHERE kind='ev_battery_field'")
    ck.check("Delphi-OBD EV battery fields indexed (344)", n_ev == 344, f"rows={n_ev}")
    row = con.execute(
        "SELECT name FROM dids_pids WHERE kind='ev_battery_field' AND identifier='6335' LIMIT 1"
    ).fetchone()
    ck.check(
        "EV battery field DID 0x6335 indexed",
        bool(row and row[0]),
        f"row={row}",
    )
    n_wmi = scalar(con, "SELECT COUNT(*) FROM wmi WHERE kind='wmi'")
    ck.check("WMI table indexed (>= 900)", n_wmi >= 900, f"rows={n_wmi}")
    row = con.execute("SELECT name FROM wmi WHERE code='WBA'").fetchone()
    ck.check("WMI WBA (BMW) lookup returns name", bool(row and row[0]), f"row={row}")
    n_wican = scalar(con, "SELECT COUNT(*) FROM dids_pids WHERE kind='wican_param'")
    ck.check("WiCAN vehicle-profile params indexed (>= 1,800)", n_wican >= 1800, f"rows={n_wican}")
    n_torque = scalar(con, "SELECT COUNT(*) FROM dids_pids WHERE kind='torque_pid'")
    ck.check("Community Torque PID rows indexed (>= 500)", n_torque >= 500, f"rows={n_torque}")
    n_sheets = scalar(con, "SELECT COUNT(*) FROM can_messages WHERE kind='sheet_tab'")
    ck.check("Community sheet summaries indexed (55)", n_sheets == 55, f"rows={n_sheets}")
    # Renault WP9
    n_k9k = scalar(con, "SELECT COUNT(*) FROM dids_pids WHERE kind='renault_k9k_pid'")
    ck.check("Renault K9K PID CSV rows indexed (>= 800)", n_k9k >= 800, f"rows={n_k9k}")
    n_r5 = scalar(con, "SELECT COUNT(*) FROM dids_pids WHERE kind='renault_r5_did'")
    ck.check("Renault 5 E-Tech 29-bit DIDs indexed (2,761)", n_r5 == 2761, f"rows={n_r5}")
    row = con.execute(
        "SELECT description, aliases FROM dtcs WHERE code='DF002' AND brand='renault' AND scope='df_map'"
    ).fetchone()
    ck.check(
        "Renault DF002 map row indexed with OBD alias",
        bool(row and row[0] == "ECU" and "P0613" in json.loads(row[1])),
        f"row={row}",
    )
    n_spring = scalar(con, "SELECT COUNT(*) FROM dtcs WHERE brand='dacia' AND scope LIKE 'canze_spring:%'")
    ck.check("CanZE Spring DTC rows indexed (>= 900)", n_spring >= 900, f"rows={n_spring}")
    n_spring_ecus = scalar(con, "SELECT COUNT(*) FROM ecus WHERE kind='canze_spring_ecu'")
    ck.check("CanZE Spring ECUs indexed (18)", n_spring_ecus == 18, f"rows={n_spring_ecus}")
    # Manuals / SSP / reports
    row = con.execute(
        "SELECT title, chars, content FROM manuals WHERE kind='vw_ssp' AND identifier='SSP_308'"
    ).fetchone()
    ck.check(
        "VW SSP 308 (DSG) has text and keywords",
        bool(row and row[1] and row[1] > 10000 and row[2] and "Shift Gearbox" in row[2]),
        f"chars={row[1] if row else None}",
    )
    n_ssp = scalar(con, "SELECT COUNT(*) FROM manuals WHERE kind='vw_ssp'")
    ck.check("VW SSP manuals rows indexed (>= 61)", n_ssp >= 61, f"rows={n_ssp}")
    n_archive = scalar(con, "SELECT COUNT(*) FROM manuals WHERE kind='archive_manual'")
    ck.check("Archive PDF manual text rows indexed (>= 10)", n_archive >= 10, f"rows={n_archive}")
    n_diag = scalar(con, "SELECT COUNT(*) FROM manuals WHERE kind='diag_report'")
    ck.check("Diagnostic report text rows indexed (>= 49)", n_diag >= 49, f"rows={n_diag}")
    n_diag_dtc = scalar(
        con, "SELECT COUNT(*) FROM dtcs WHERE brand='renault' AND scope='diag_report'"
    )
    ck.check("Real diagnostic report DTC rows indexed (>= 30)", n_diag_dtc >= 30, f"rows={n_diag_dtc}")
    # Turkish qt.ts + erdesigns tr
    row = con.execute(
        """SELECT value FROM translations
           WHERE locale='tr' AND context='default' AND key='Zone' AND scope='../EcuZoneTreeView.py'"""
    ).fetchone()
    ck.check("PyPSADiag Turkish .qt.ts translates Zone -> Alan", bool(row and row[0] == "Alan"), f"row={row}")
    row = con.execute(
        "SELECT value FROM translations WHERE locale='tr' AND context='erdesigns' AND key='app.navigation.dtc'"
    ).fetchone()
    ck.check(
        "Delphi-OBD Turkish UI strings indexed",
        bool(row and row[0] == "Arıza teşhis kodları"),
        f"row={row}",
    )
    n_trans = scalar(con, "SELECT COUNT(*) FROM translations WHERE context='default'")
    ck.check("PyPSADiag translated .qt.ts rows indexed (>= 9,000)", n_trans >= 9000, f"rows={n_trans}")
    # CAN reference docs
    row = con.execute(
        "SELECT content FROM can_messages WHERE kind='can_frame' AND identifier='281' LIMIT 1"
    ).fetchone()
    ck.check(
        "Ducato X250 CAN frame 281 reference indexed",
        bool(row and "RPM" in row[0]),
        f"len={len(row[0]) if row else 0}",
    )
    row = con.execute(
        "SELECT content FROM can_messages WHERE kind='can_frame' AND identifier='0FC' LIMIT 1"
    ).fetchone()
    ck.check(
        "Ducato 2023 CAN frame 0FC reference indexed",
        bool(row and "RPM" in row[0]),
        f"len={len(row[0]) if row else 0}",
    )
    n_traces = scalar(con, "SELECT COUNT(*) FROM can_messages WHERE kind='fiatcan_trace'")
    ck.check("fiatcan trace summaries indexed (3)", n_traces == 3, f"rows={n_traces}")
    n_subaru_dbc = scalar(con, "SELECT COUNT(*) FROM can_messages WHERE kind='subaru_dit_dbc_message'")
    ck.check("Subaru DIT DBC messages indexed (77)", n_subaru_dbc == 77, f"rows={n_subaru_dbc}")
    n_psa_buses = scalar(con, "SELECT COUNT(*) FROM can_messages WHERE kind='psa_re_can_frame'")
    ck.check("PSA-RE bus frame rows indexed (2,943)", n_psa_buses == 2943, f"rows={n_psa_buses}")
    row = con.execute(
        """SELECT name, bus, dlc, period_ms FROM can_messages
           WHERE kind='psa_re_can_frame' AND identifier='10C'
             AND scope LIKE 'AEE2010.full/HS.IS#%' LIMIT 1"""
    ).fetchone()
    ck.check(
        "PSA-RE CAN frame 0x10C GAS_ECU_VERSION indexed with bus/DLC/period",
        bool(row and row[0] == "GAS_ECU_VERSION" and row[1] == "HS.IS" and row[2] == "8" and row[3] == "trigger"),
        f"row={row}",
    )
    n_psa_nodes = scalar(con, "SELECT COUNT(*) FROM ecus WHERE kind='psa_re_node'")
    ck.check("PSA-RE topology nodes indexed (675)", n_psa_nodes == 675, f"rows={n_psa_nodes}")
    row = con.execute(
        "SELECT name, platform FROM ecus WHERE kind='psa_re_node' AND identifier='AEE2001.FULL/BSI' LIMIT 1"
    ).fetchone()
    ck.check(
        "PSA-RE topology node AEE2001.full/BSI indexed",
        bool(row and row[0] == "Body control module / main gateway" and row[1] == "AEE2001.full"),
        f"row={row}",
    )
    # Routines
    n_service = scalar(con, "SELECT COUNT(*) FROM routines WHERE kind='service_routine'")
    ck.check("Workshop service routines indexed (>= 20)", n_service >= 20, f"rows={n_service}")
    n_routines = scalar(con, "SELECT COUNT(*) FROM routines WHERE kind='uds_routine'")
    ck.check("Delphi UDS routines indexed (>= 2,300)", n_routines >= 2300, f"rows={n_routines}")
    n_psa_routines = scalar(con, "SELECT COUNT(*) FROM routines WHERE kind='psa_re_routine'")
    ck.check("PSA-RE routines indexed (1,472)", n_psa_routines == 1472, f"rows={n_psa_routines}")
    # Non-empty field ratios (negative/empty source fields are not fabricated)
    total_dtcs = scalar(con, "SELECT COUNT(*) FROM dtcs")
    with_desc = scalar(
        con,
        "SELECT COUNT(*) FROM dtcs WHERE COALESCE(title, '') != '' OR COALESCE(description, '') != ''",
    )
    ck.check(
        "dtcs mostly have title/description (no fabricated blanks)",
        with_desc >= int(total_dtcs * 0.99),
        f"{with_desc}/{total_dtcs} populated",
    )
    total_dids = scalar(con, "SELECT COUNT(*) FROM dids_pids")
    with_name = scalar(
        con,
        "SELECT COUNT(*) FROM dids_pids WHERE COALESCE(name, '') != '' OR COALESCE(description, '') != ''",
    )
    ck.check(
        "dids_pids mostly have name/description",
        with_name >= int(total_dids * 0.99),
        f"{with_name}/{total_dids} populated",
    )


def verify_fts(con: sqlite3.Connection, ck: Checker) -> None:
    ck.section("FTS5 search sanity")
    checks = [
        ("dtcs_fts exact code P0100", "dtcs_fts", "P0100", "code", "P0100"),
        ("dtcs_fts text injector", "dtcs_fts", "injector", "code", None),
        ("dtcs_fts text fuel", "dtcs_fts", "fuel", "code", None),
        ("dids_pids_fts text DPF", "dids_pids_fts", "DPF", "identifier", None),
        ("dids_pids_fts text battery", "dids_pids_fts", "battery", "identifier", None),
        ("dids_pids_fts exact 2218E4", "dids_pids_fts", "2218E4", "identifier", "2218E4"),
        ("proxi_coding_fts text CarPlay", "proxi_coding_fts", "CarPlay", "identifier", None),
        ("ecus_fts text Marelli", "ecus_fts", "Marelli", "identifier", None),
        ("seedkey_refs_fts prefix Honda*", "seedkey_refs_fts", "Honda*", "identifier", None),
        ("manuals_fts text DSG", "manuals_fts", "DSG", "identifier", None),
        ("can_messages_fts text Ducato", "can_messages_fts", "Ducato", "identifier", None),
    ]
    for label, fts, query, col, expect in checks:
        try:
            rows = con.execute(
                f"SELECT {col} FROM {fts} WHERE {fts} MATCH ? LIMIT 5", (query,)
            ).fetchall()
        except sqlite3.OperationalError as exc:
            ck.check(f"FTS query {label}", False, str(exc))
            continue
        if expect is not None:
            ok = any(str(row[0]) == expect for row in rows)
        else:
            ok = len(rows) > 0
        ck.check(
            f"FTS query {label}",
            ok,
            f"matches={len(rows)} first={rows[0][0] if rows else None}",
        )
    # Joined FTS + base table lookup returns real row
    join_row = con.execute(
        """SELECT d.code, d.brand, d.title FROM dtcs_fts f
           JOIN dtcs d ON d.id = f.rowid
           WHERE dtcs_fts MATCH 'P0100' AND d.brand='generic' LIMIT 1"""
    ).fetchone()
    ck.check(
        "FTS rowid joins back to dtcs P0100 generic row",
        bool(join_row and join_row[0] == "P0100"),
        f"row={join_row}",
    )
    # Turkish content searchable through FTS (unicode61)
    tr_rows = con.execute(
        "SELECT code FROM dtcs_fts WHERE dtcs_fts MATCH 'Yakıt*' LIMIT 3"
    ).fetchall()
    if not tr_rows:
        tr_rows = con.execute(
            "SELECT code FROM dtcs_fts WHERE dtcs_fts MATCH 'Hava*' LIMIT 3"
        ).fetchall()
    ck.check(
        "FTS Turkish title/description tokens searchable",
        len(tr_rows) > 0,
        f"matches={tr_rows[:3]}",
    )


def measure_query(con: sqlite3.Connection, sql: str, params: tuple = (), iterations: int = 250):
    for _ in range(25):
        row = con.execute(sql, params).fetchone()
    durations_ms = []
    for _ in range(iterations):
        start = time.perf_counter_ns()
        row = con.execute(sql, params).fetchone()
        end = time.perf_counter_ns()
        durations_ms.append((end - start) / 1_000_000.0)
    durations_ms.sort()
    median = statistics.median(durations_ms)
    p95 = durations_ms[min(len(durations_ms) - 1, int(len(durations_ms) * 0.95))]
    return median, p95, row


def verify_latency(con: sqlite3.Connection, ck: Checker) -> None:
    ck.section("Exact lookup latency samples")
    queries = [
        (
            "dtcs exact code P0100",
            "SELECT code, brand, title FROM dtcs WHERE code = ? LIMIT 1",
            ("P0100",),
            5.0,
        ),
        (
            "dtcs exact code B1000",
            "SELECT code, brand, description FROM dtcs WHERE code = ? LIMIT 1",
            ("B1000",),
            5.0,
        ),
        (
            "proxi_coding Fiat byte 157",
            "SELECT byte_index, feature, values_json FROM proxi_coding WHERE kind='proxi_byte' AND byte_index = ? LIMIT 1",
            (157,),
            5.0,
        ),
        (
            "dids_pids Fiat PID 2218E4",
            "SELECT identifier, name, formula FROM dids_pids WHERE kind='fiat_uds_pid' AND identifier = ? LIMIT 1",
            ("2218E4",),
            5.0,
        ),
        (
            "dids_pids Delphi BMW DID F100",
            "SELECT identifier, name FROM dids_pids WHERE kind='delphi_did' AND brand='bmw' AND identifier = ? LIMIT 1",
            ("F100",),
            5.0,
        ),
        (
            "ecus Marelli MJD6F3B1",
            "SELECT identifier, name, part_number FROM ecus WHERE kind='marelli_catalog' AND name = ? LIMIT 1",
            ("MJD6F3B1",),
            5.0,
        ),
        (
            "seedkey_refs UnlockECU ACC_205_ENTRIEGELN",
            "SELECT identifier, provider, keys FROM seedkey_refs WHERE kind='unlockecu_ecu' AND identifier = ? LIMIT 1",
            ("ACC_205_ENTRIEGELN",),
            5.0,
        ),
        (
            "seedkey_refs PSA key NAC",
            "SELECT identifier, keys FROM seedkey_refs WHERE kind='psa_ecu_key' AND identifier = ? LIMIT 1",
            ("NAC",),
            5.0,
        ),
        (
            "manuals SSP_308",
            "SELECT identifier, title, chars FROM manuals WHERE kind='vw_ssp' AND identifier = ? LIMIT 1",
            ("SSP_308",),
            5.0,
        ),
        (
            "translations tr Zone",
            "SELECT value FROM translations WHERE locale='tr' AND context='default' AND key=? AND scope=?",
            ("Zone", "../EcuZoneTreeView.py"),
            5.0,
        ),
        (
            "dtcs_fts P0100",
            "SELECT code FROM dtcs_fts WHERE dtcs_fts MATCH 'P0100' LIMIT 1",
            (),
            5.0,
        ),
        (
            "dtcs_fts injector",
            "SELECT code FROM dtcs_fts WHERE dtcs_fts MATCH 'injector' LIMIT 5",
            (),
            10.0,
        ),
    ]
    print(f"  {'query':<44} {'median':>10} {'p95':>10}  result")
    for label, sql, params, bound in queries:
        median, p95, row = measure_query(con, sql, params)
        result = "ok" if row is not None else "MISSING"
        print(f"  {label:<44} {median:8.4f}ms {p95:8.4f}ms  {result}")
        ck.check(
            f"latency {label} median <= {bound:.1f} ms (target < 1 ms)",
            row is not None and median <= bound,
            f"median={median:.4f}ms p95={p95:.4f}ms",
        )


def verify_git_status(ck: Checker) -> None:
    ck.section("Generated DB is untracked / gitignored")
    try:
        rel = DB_PATH.relative_to(ROOT).as_posix()
    except ValueError:
        ck.check("DB is under repository root", False, str(DB_PATH))
        return
    inside = subprocess.run(
        ["git", "-C", str(ROOT), "rev-parse", "--is-inside-work-tree"],
        capture_output=True,
        text=True,
    )
    if inside.returncode != 0 or inside.stdout.strip() != "true":
        ck.check("repository is a git worktree", False, inside.stderr.strip() or inside.stdout.strip())
        return
    tracked = subprocess.run(
        ["git", "-C", str(ROOT), "ls-files", "--error-unmatch", rel],
        capture_output=True,
        text=True,
    )
    ck.check(
        f"{rel} is NOT tracked by git",
        tracked.returncode != 0,
        "git ls-files --error-unmatch failed as expected"
        if tracked.returncode != 0
        else f"tracked: {tracked.stdout.strip()}",
    )
    ignored = subprocess.run(
        ["git", "-C", str(ROOT), "check-ignore", "-q", "--", rel],
        capture_output=True,
        text=True,
    )
    if ignored.returncode == 0:
        ck.check(f"{rel} is gitignored", True, "git check-ignore matched")
        return
    # Worktree data symlink case: git reports the symlink as untracked (?? data)
    status = subprocess.run(
        ["git", "-C", str(ROOT), "status", "--porcelain", "--untracked-files=all", "--", rel],
        capture_output=True,
        text=True,
    )
    if status.stdout.strip().startswith("??"):
        ck.check(f"{rel} is untracked/ignored", True, f"git status: {status.stdout.strip()}")
        return
    data_rel = DB_PATH.parent.relative_to(ROOT).as_posix()
    status2 = subprocess.run(
        ["git", "-C", str(ROOT), "status", "--porcelain", "--untracked-files=normal", "--", data_rel],
        capture_output=True,
        text=True,
    )
    if status2.stdout.strip().startswith("??"):
        ck.check(
            f"{rel} is untracked/ignored (via untracked {data_rel} symlink)",
            True,
            f"git status: {status2.stdout.strip()} (data is a symlink in worktrees; ignored in main repo)",
        )
        return
    ck.check(
        f"{rel} is gitignored or untracked",
        False,
        f"check-ignore rc={ignored.returncode}; status={status.stdout.strip()!r}; data_status={status2.stdout.strip()!r}",
    )


def main() -> int:
    t_start = time.perf_counter()
    ck = Checker()
    print("WP10 unified SQLite verification")
    print(f"repository: {ROOT}")
    print(f"database:   {DB_PATH}")
    if not ensure_db(ck):
        print("\nRESULT: FAILED (database unavailable)")
        return 1
    size_mib = DB_PATH.stat().st_size / (1024 * 1024)
    print(f"size:       {size_mib:.1f} MiB")
    print(f"sqlite:     {sqlite3.sqlite_version}")
    try:
        con = sqlite3.connect(f"file:{DB_PATH}?mode=ro", uri=True)
    except sqlite3.Error:
        con = sqlite3.connect(str(DB_PATH))
    try:
        integrity = scalar(con, "PRAGMA integrity_check")
        ck.check("PRAGMA integrity_check", integrity == "ok", str(integrity))
        if not verify_schema(con, ck):
            print("\nRESULT: FAILED (schema incomplete)")
            return 1
        verify_counts(con, ck)
        verify_provenance(con, ck)
        verify_dedup(con, ck)
        verify_distributions(con, ck)
        verify_samples(con, ck)
        verify_dataset_ledger(con, ck)
        verify_fts(con, ck)
        verify_latency(con, ck)
        verify_git_status(ck)
    finally:
        con.close()
    verify_live_new_dataset_regression(ck)
    elapsed = time.perf_counter() - t_start
    ck.section("Summary")
    print(f"checks passed: {ck.passed}")
    print(f"checks failed: {len(ck.failed)}")
    if ck.failed:
        for name in ck.failed:
            print(f"  FAILED: {name}")
        print(f"\nRESULT: FAILED in {elapsed:.2f}s")
        return 1
    print(f"\nRESULT: ALL CHECKS PASSED in {elapsed:.2f}s")
    return 0


if __name__ == "__main__":
    sys.exit(main())
