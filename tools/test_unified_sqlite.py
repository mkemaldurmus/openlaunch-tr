#!/usr/bin/env python3
"""Verification suite for the unified OpenLaunch SQLite index (WP10).

Standard-library only. Runs against data/openlaunch_unified.sqlite (invokes
tools/build_unified_sqlite.py when the DB is missing). Verifies schema,
provenance/confidence invariants, dedup/normalization, grounded row counts,
samples, FTS5 search, exact-lookup latency and that the generated DB remains
gitignored/untracked.
"""

from __future__ import annotations

import http.client
import importlib.util
import json
import os
import re
import shutil
import socket
import sqlite3
import statistics
import subprocess
import sys
import tempfile
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
DATA_DIR = ROOT / "data"
DB_PATH = ROOT / "data" / "openlaunch_unified.sqlite"
BUILD_SCRIPT = ROOT / "tools" / "build_unified_sqlite.py"

ALLOWED_CONFIDENCE = {
    "oem_manual",
    "multi_source_confirmed",
    "forum_reported",
    "imported_unverified",
    "auto_glossary_tr",
    "generic_sae_tr_backfill",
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


def _test_tmp_base() -> str | None:
    """Temp parent for test scratch dirs (override for small tmpfs hosts)."""
    override = os.environ.get("OPENLAUNCH_TEST_TMP")
    if override:
        Path(override).mkdir(parents=True, exist_ok=True)
        return override
    return "/tmp/opencode" if Path("/tmp/opencode").is_dir() else None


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


def verify_file_ledger(con: sqlite3.Connection, ck: Checker) -> None:
    ck.section("WP22-B file_ledger file-level proof ledger")
    exists = table_exists(con, "file_ledger")
    ck.check("file_ledger table exists", exists)
    if not exists:
        return
    required_cols = {
        "rel_path",
        "dataset",
        "ext",
        "size_bytes",
        "status",
        "sqlite_rows",
        "ingestor",
        "reason",
        "synced_at",
    }
    cols = table_columns(con, "file_ledger")
    ck.check(
        "file_ledger has required columns",
        required_cols <= cols,
        f"missing={sorted(required_cols - cols)}",
    )
    rows = con.execute(
        "SELECT rel_path, dataset, ext, size_bytes, status, sqlite_rows, ingestor, "
        "reason, synced_at FROM file_ledger ORDER BY rel_path"
    ).fetchall()
    ck.check("file_ledger has rows", bool(rows), f"rows={len(rows)}")
    valid_simple = {"INGESTED", "NON_DATA_CODE", "RAW_TRACE", "QUARANTINED"}
    buckets = {
        "INGESTED": 0,
        "DUPLICATE_OF": 0,
        "NON_DATA_CODE": 0,
        "RAW_TRACE": 0,
        "QUARANTINED": 0,
    }
    invalid_status: list[str] = []
    ingested_zero_rows: list[str] = []
    missing_reason: list[str] = []
    bad_paths: list[str] = []
    ledger_keys: set[str] = set()
    for rel_path, dataset, ext, size_bytes, status, sqlite_rows, ingestor, reason, synced in rows:
        rel_path = str(rel_path or "")
        ledger_keys.add(rel_path)
        status_str = str(status or "")
        if not rel_path.startswith("data/"):
            bad_paths.append(rel_path)
        if status_str == "INGESTED":
            buckets["INGESTED"] += 1
            if int(sqlite_rows or 0) <= 0:
                ingested_zero_rows.append(rel_path)
        elif status_str.startswith("DUPLICATE_OF:"):
            buckets["DUPLICATE_OF"] += 1
            if len(status_str) <= len("DUPLICATE_OF:"):
                invalid_status.append(f"{rel_path} ({status_str})")
        elif status_str in valid_simple:
            buckets[status_str] += 1
        else:
            invalid_status.append(f"{rel_path} ({status_str})")
        if status_str != "INGESTED" and not str(reason or "").strip():
            missing_reason.append(rel_path)
        if not str(dataset or "").strip() or not str(ext or "").strip():
            bad_paths.append(rel_path)
        if not str(synced or "").strip() or int(size_bytes or 0) < 0:
            bad_paths.append(rel_path)
    print("  file_ledger status counts: " + ", ".join(
        f"{k}={v}" for k, v in buckets.items()
    ) + f" total={len(rows)}")
    ck.check(
        "file_ledger statuses are valid",
        not invalid_status,
        f"invalid={invalid_status[:5]}",
    )
    ck.check(
        "file_ledger counts sum to total row count",
        sum(buckets.values()) + len(invalid_status) == len(rows),
        f"sum={sum(buckets.values()) + len(invalid_status)} rows={len(rows)}",
    )
    ck.check(
        "file_ledger has ingested rows",
        buckets["INGESTED"] > 0,
        f"ingested={buckets['INGESTED']}",
    )
    ck.check(
        "file_ledger has duplicate rows (DUPLICATE_OF:*)",
        buckets["DUPLICATE_OF"] > 0,
        f"duplicate={buckets['DUPLICATE_OF']}",
    )
    ck.check(
        "file_ledger every INGESTED row has sqlite_rows > 0",
        not ingested_zero_rows,
        f"zero_rows={ingested_zero_rows[:5]}",
    )
    ck.check(
        "file_ledger every non-INGESTED row has non-empty reason",
        not missing_reason,
        f"missing_reason={missing_reason[:5]}",
    )
    ck.check(
        "file_ledger rel_path/dataset/ext/synced/size fields are well-formed",
        not bad_paths,
        f"bad={bad_paths[:5]}",
    )

    sys.path.insert(0, str(ROOT / "tools"))
    import build_unified_sqlite as builder  # noqa: E402

    disk_rel_paths = [
        rel
        for rel, _ in builder.iter_structured_data_files(DATA_DIR, refresh=True)
    ]
    unaccounted = sorted(rel for rel in disk_rel_paths if rel not in ledger_keys)
    ck.check(
        "file_ledger every structured disk file is present in ledger (unaccounted_data_files == 0)",
        not unaccounted,
        f"disk={len(disk_rel_paths)} ledger={len(rows)} "
        f"unaccounted={len(unaccounted)} sample={unaccounted[:5]}",
    )

    known = con.execute(
        "SELECT status, sqlite_rows FROM file_ledger WHERE rel_path='data/automotive9/BMW.json'"
    ).fetchone()
    wp22_ingested = scalar(
        con,
        "SELECT COUNT(*) FROM file_ledger WHERE status='INGESTED' "
        "AND rel_path LIKE 'data/%/wp22_deep_hunt/%' AND sqlite_rows > 0",
    ) or 0
    ck.check(
        "file_ledger sample known ingested file has status INGESTED and rows > 0 (WP22 wp22 rows reported)",
        bool(known) and known[0] == "INGESTED" and int(known[1] or 0) > 0,
        f"known={known} wp22_ingested={wp22_ingested}",
    )
    dup_sample = con.execute(
        "SELECT rel_path, status FROM file_ledger WHERE status LIKE 'DUPLICATE_OF:%' ORDER BY rel_path LIMIT 1"
    ).fetchone()
    ck.check(
        "file_ledger has a sample DUPLICATE_OF row with concrete target",
        bool(dup_sample) and dup_sample[1].startswith("DUPLICATE_OF:")
        and len(dup_sample[1]) > len("DUPLICATE_OF:"),
        f"sample={dup_sample}",
    )
    hollow_quarantined = scalar(
        con,
        "SELECT COUNT(*) FROM file_ledger WHERE status='QUARANTINED' "
        "AND rel_path LIKE '%/signalsets/v3/default.json'",
    ) or 0
    ck.check(
        "file_ledger OBDb hollow signalsets are QUARANTINED (not INGESTED)",
        hollow_quarantined > 0,
        f"hollow_quarantined={hollow_quarantined}",
    )
    malformed = con.execute(
        "SELECT status FROM file_ledger WHERE rel_path='data/mitsubishi/refs/libmut/requestID.xml'"
    ).fetchone()
    ck.check(
        "file_ledger malformed requestID.xml is QUARANTINED",
        bool(malformed) and malformed[0] == "QUARANTINED",
        f"status={malformed[0] if malformed else None}",
    )


def _find_cli_binary() -> Path | None:
    roots: list[Path] = []
    env_target = os.environ.get("CARGO_TARGET_DIR")
    if env_target:
        roots.append(Path(env_target))
    roots.append(ROOT / "target")
    candidates = []
    for target_root in roots:
        for profile in ("release", "debug"):
            candidate = target_root / profile / "openlaunch-cli"
            if candidate.is_file():
                candidates.append(candidate)
    if not candidates:
        return None
    return max(candidates, key=lambda p: p.stat().st_mtime_ns)


def _cli_source_mtime_ns() -> int:
    newest = 0
    # Only binary source inputs (src/**, workspace manifests) count: adding an
    # integration test under crates/*/tests/ does not require rebuilding the CLI.
    for path in [
        ROOT / "Cargo.toml",
        ROOT / "Cargo.lock",
        *ROOT.glob("crates/*/src/**/*.rs"),
        *ROOT.glob("crates/*/Cargo.toml"),
    ]:
        try:
            newest = max(newest, path.stat().st_mtime_ns)
        except OSError:
            continue
    return newest


_CLI_BINARY_CACHE: dict[str, Path | None] = {}


def _ensure_cli_binary(ck: Checker) -> Path | None:
    if "binary" in _CLI_BINARY_CACHE:
        return _CLI_BINARY_CACHE["binary"]
    binary = _find_cli_binary()
    source_mtime = _cli_source_mtime_ns()
    if binary is not None:
        try:
            if source_mtime <= binary.stat().st_mtime_ns:
                _CLI_BINARY_CACHE["binary"] = binary
                return binary
        except OSError:
            pass
        print("openlaunch-cli binary is older than Rust sources; rebuilding debug binary ...")
    else:
        print("openlaunch-cli binary missing; building debug binary for live/WP19 regressions ...")
    proc = subprocess.run(
        ["cargo", "build", "--offline", "--locked", "-p", "openlaunch-cli"],
        cwd=str(ROOT),
        text=True,
        capture_output=True,
    )
    binary = _find_cli_binary()
    if proc.returncode == 0 and binary is not None and _cli_source_mtime_ns() <= binary.stat().st_mtime_ns:
        _CLI_BINARY_CACHE["binary"] = binary
        return binary
    _CLI_BINARY_CACHE["binary"] = None
    ck.check(
        "openlaunch-cli binary available for live/WP19 regressions",
        False,
        f"rc={proc.returncode} binary={binary} stderr={proc.stderr.strip()[-300:]}",
    )
    return None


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


def _load_ingestor_module(name: str):
    """Import one tools/ingestors/<name>.py module without running its CLI."""
    path = ROOT / "tools" / "ingestors" / f"{name}.py"
    if not path.is_file():
        return None, f"missing {path.relative_to(ROOT).as_posix()}"
    ingestors_dir = str(ROOT / "tools" / "ingestors")
    if ingestors_dir not in sys.path:
        sys.path.insert(0, ingestors_dir)
    spec = importlib.util.spec_from_file_location(f"openlaunch_test_ingestor_{name}", path)
    if spec is None or spec.loader is None:
        return None, f"cannot create import spec for {path}"
    module = importlib.util.module_from_spec(spec)
    try:
        spec.loader.exec_module(module)
    except Exception as exc:  # noqa: BLE001
        return None, f"import failed: {type(exc).__name__}: {exc}"
    if not callable(getattr(module, "ingest", None)):
        return None, f"{path.relative_to(ROOT).as_posix()} does not expose callable ingest()"
    return module, None


def _looks_turkish(text: str) -> bool:
    if not text:
        return False
    if re.search(r"[çğıöşüÇĞİÖŞÜ]", text):
        return True
    low = text.lower()
    return any(
        word in low
        for word in (
            "arıza", "hata", "devre", "sistem", "sensör", "sıcaklık", "yetersiz",
            "katalizör", "silindir", "motor", "hava", "yakıt", "ateşleme", "sinyal",
        )
    )


def verify_wp19_bmw_index(con: sqlite3.Connection, ck: Checker) -> None:
    """WP19 lane 1: BMW SGBD/.prg + ediabasx docs read-only index rows exist."""
    ck.section("WP19 BMW SGBD/.prg index regression")
    _module, module_err = _load_ingestor_module("bmw_prg_index")
    ck.check(
        "tools/ingestors/bmw_prg_index.py exists and exposes ingest()",
        module_err is None,
        module_err or "ok",
    )
    bmw_match = (
        "("
        "source IN ('data/bmw/bmw-advanced-tools','data/bmw/ediabasx-docs-sgbd') "
        "OR source LIKE 'data/bmw/bmw-advanced-tools/%' "
        "OR source LIKE 'data/bmw/ediabasx-docs-sgbd/%'"
        ")"
    )
    where = bmw_match
    for table, minimum in (("ecus", 100), ("routines", 1000), ("manuals", 10)):
        try:
            n = scalar(con, f"SELECT COUNT(*) FROM {table} WHERE {where}") or 0
            bad_vv = scalar(
                con,
                f"SELECT COUNT(*) FROM {table} WHERE {where} AND vehicle_verified <> 0",
            ) or 0
            bad_prov = scalar(
                con,
                f"SELECT COUNT(*) FROM {table} WHERE {where} "
                "AND (source IS NULL OR trim(source) = '' OR license IS NULL OR trim(license) = '')",
            ) or 0
        except sqlite3.Error as exc:
            ck.check(f"BMW index {table} query", False, str(exc))
            continue
        ck.check(
            f"WP19 BMW index {table} rows >= {minimum} (source prefixes bmw-advanced-tools/ediabasx-docs-sgbd)",
            n >= minimum,
            f"rows={n}",
        )
        ck.check(
            f"WP19 BMW index {table} provenance vehicle_verified == 0, source/license non-empty",
            bad_vv == 0 and bad_prov == 0 and n > 0,
            f"rows={n} bad_vehicle_verified={bad_vv} bad_provenance={bad_prov}",
        )
    breakdown = {}
    for table in ("ecus", "routines", "manuals"):
        try:
            adv = scalar(
                con,
                f"SELECT COUNT(*) FROM {table} WHERE "
                "source IN ('data/bmw/bmw-advanced-tools') "
                "OR source LIKE 'data/bmw/bmw-advanced-tools/%'",
            ) or 0
            docs = scalar(
                con,
                f"SELECT COUNT(*) FROM {table} WHERE "
                "source IN ('data/bmw/ediabasx-docs-sgbd') "
                "OR source LIKE 'data/bmw/ediabasx-docs-sgbd/%'",
            ) or 0
            breakdown[table] = f"advanced-tools={adv} ediabasx-docs={docs}"
        except sqlite3.Error as exc:
            breakdown[table] = f"error={exc}"
    print("  BMW index prefix breakdown: " + "; ".join(
        f"{table}({detail})" for table, detail in breakdown.items()
    ))


def verify_wp19_tr_dtc(con: sqlite3.Connection, ck: Checker) -> None:
    """WP19 lane 2: Turkish DTC glossary spread, confidence tier and text."""
    ck.section("WP19 Turkish DTC enrichment regression (auto_glossary_tr)")
    _module, module_err = _load_ingestor_module("tr_dtc_glossary")
    ck.check(
        "tools/ingestors/tr_dtc_glossary.py exists and exposes ingest()",
        module_err is None,
        module_err or "ok",
    )
    try:
        tr_desc = scalar(
            con,
            "SELECT COUNT(*) FROM dtcs WHERE length(trim(COALESCE(description_tr, ''))) > 0",
        ) or 0
        tr_auto = scalar(
            con,
            "SELECT COUNT(*) FROM translations "
            "WHERE locale='tr' AND confidence IN ('auto_glossary_tr','multi_source_confirmed')",
        ) or 0
        tr_auto_bad_vv = scalar(
            con,
            "SELECT COUNT(*) FROM translations "
            "WHERE locale='tr' AND confidence IN ('auto_glossary_tr','multi_source_confirmed') "
            "AND vehicle_verified <> 0",
        ) or 0
    except sqlite3.Error as exc:
        ck.check("WP19 TR DTC SQL queries", False, str(exc))
        return
    ck.check(
        "WP19 dtcs non-empty description_tr > 17,756 baseline and >= 25,000",
        tr_desc > 17756 and tr_desc >= 25000,
        f"rows={tr_desc} (baseline=17756)",
    )
    ck.check(
        "WP19 translations locale=tr auto_glossary_tr/multi_source_confirmed count > 0",
        tr_auto > 0,
        f"rows={tr_auto}",
    )
    ck.check(
        "WP19 TR glossary translation rows vehicle_verified == 0",
        tr_auto_bad_vv == 0,
        f"violations={tr_auto_bad_vv}",
    )
    # Sample SAE codes: Turkish text present in dtcs.description_tr.
    for code in ("P0100", "P0301", "P0420"):
        rows = con.execute(
            "SELECT brand, description_tr FROM dtcs "
            "WHERE code=? AND length(trim(COALESCE(description_tr, ''))) > 0",
            (code,),
        ).fetchall()
        turkish = [r for r in rows if _looks_turkish(r[1] or "")]
        ck.check(
            f"WP19 dtcs {code} has Turkish description_tr text",
            bool(rows) and bool(turkish),
            f"rows={len(rows)} turkish_rows={len(turkish)} sample="
            + str(turkish[0] if turkish else (rows[0] if rows else None))[:120],
        )
    # Builtin glossary spread beyond the baseline generic row / Suzuki-only rows.
    try:
        p0100_brands = sorted(
            {
                r[0]
                for r in con.execute(
                    "SELECT DISTINCT brand FROM dtcs "
                    "WHERE code='P0100' AND length(trim(COALESCE(description_tr, ''))) > 0"
                )
            }
        )
    except sqlite3.Error:
        p0100_brands = []
    non_baseline_brands = [b for b in p0100_brands if b not in ("generic", "suzuki")]
    ck.check(
        "WP19 builtin glossary spreads to matching brand row(s) outside generic/suzuki (P0100)",
        bool(p0100_brands) and bool(non_baseline_brands),
        f"brands={p0100_brands} outside_baseline={non_baseline_brands}",
    )
    # New-confidence translation values should also contain Turkish text.
    try:
        sample_values = [
            r[0]
            for r in con.execute(
                "SELECT value FROM translations "
                "WHERE locale='tr' AND confidence IN ('auto_glossary_tr','multi_source_confirmed') "
                "LIMIT 500"
            )
        ]
    except sqlite3.Error:
        sample_values = []
    ck.check(
        "WP19 auto_glossary_tr/multi_source_confirmed TR translation values contain Turkish text",
        any(_looks_turkish(v or "") for v in sample_values),
        f"sampled={len(sample_values)} turkish="
        f"{sum(1 for v in sample_values if _looks_turkish(v or ''))}",
    )


def verify_wp20_tr_sae_backfill(con: sqlite3.Connection, ck: Checker) -> None:
    """WP20 lane 1: safe generic-SAE Turkish description_tr backfill."""
    ck.section("WP20 safe generic SAE Turkish DTC backfill regression")
    total = scalar(con, "SELECT COUNT(*) FROM dtcs") or 0
    non_empty = scalar(
        con,
        "SELECT COUNT(*) FROM dtcs "
        "WHERE length(trim(COALESCE(description_tr, ''))) > 0",
    ) or 0
    backfill = scalar(
        con,
        "SELECT COUNT(*) FROM dtcs WHERE confidence='generic_sae_tr_backfill'",
    ) or 0
    backfill_blank = scalar(
        con,
        "SELECT COUNT(*) FROM dtcs WHERE confidence='generic_sae_tr_backfill' "
        "AND length(trim(COALESCE(description_tr, ''))) = 0",
    ) or 0
    backfill_bad_vv = scalar(
        con,
        "SELECT COUNT(*) FROM dtcs WHERE confidence='generic_sae_tr_backfill' "
        "AND vehicle_verified <> 0",
    ) or 0
    pct = (non_empty * 100.0 / total) if total else 0.0
    ck.check(
        "WP20 dtcs non-empty description_tr >= 62,000 and >= 20% of rows",
        non_empty >= 62000 and pct >= 20.0,
        f"rows={non_empty}/{total} ({pct:.2f}%)",
    )
    ck.check(
        "WP20 generic_sae_tr_backfill rows exist and are non-empty + vehicle_verified=0",
        backfill >= 50000 and backfill_blank == 0 and backfill_bad_vv == 0,
        f"rows={backfill} blank={backfill_blank} vehicle_verified_nonzero={backfill_bad_vv}",
    )
    # Backfilled text must exist verbatim on the matching brand='generic' row.
    generic_tr_pairs = {
        (str(code or "").strip().upper(), str(desc_tr or "").strip())
        for code, desc_tr in con.execute(
            "SELECT code, description_tr FROM dtcs "
            "WHERE brand='generic' AND length(trim(COALESCE(description_tr,''))) > 0"
        )
    }
    unmatched = sum(
        1
        for code, desc_tr in con.execute(
            "SELECT code, description_tr FROM dtcs "
            "WHERE confidence='generic_sae_tr_backfill'"
        )
        if (str(code or "").strip().upper(), str(desc_tr or "").strip())
        not in generic_tr_pairs
    )
    ck.check(
        "WP20 every backfilled description_tr matches a brand='generic' row",
        unmatched == 0,
        f"unmatched={unmatched}",
    )
    suz_p1_backfill = scalar(
        con,
        "SELECT COUNT(*) FROM dtcs WHERE brand='suzuki' AND code LIKE 'P1%' "
        "AND confidence='generic_sae_tr_backfill'",
    ) or 0
    suz_p1_tr = scalar(
        con,
        "SELECT COUNT(*) FROM dtcs WHERE brand='suzuki' AND code LIKE 'P1%' "
        "AND length(trim(COALESCE(description_tr, ''))) > 0",
    ) or 0
    ck.check(
        "WP20 Suzuki P1xxx rows never receive generic_sae_tr_backfill",
        suz_p1_backfill == 0 and suz_p1_tr == 1455,
        f"backfilled={suz_p1_backfill} existing_tr={suz_p1_tr}",
    )
    preserved_non_backfill = scalar(
        con,
        "SELECT COUNT(*) FROM dtcs "
        "WHERE confidence <> 'generic_sae_tr_backfill' "
        "AND length(trim(COALESCE(description_tr, ''))) > 0",
    ) or 0
    ck.check(
        "WP20 pre-existing non-backfill Turkish description_tr preserved (>= 34,365)",
        preserved_non_backfill >= 34365,
        f"rows={preserved_non_backfill}",
    )


def _wp19b_source_suffix(suffix: str) -> str:
    safe = suffix.replace("'", "''")
    return f"(source = '{safe}' OR source LIKE '%/{safe}' OR source LIKE '%/{safe}/%')"


def _wp19b_count_check(
    con: sqlite3.Connection,
    ck: Checker,
    label: str,
    table: str,
    where: str,
    minimum: int,
    note: str = "",
) -> int:
    try:
        n = int(scalar(con, f"SELECT COUNT(*) FROM {table} WHERE {where}") or 0)
    except sqlite3.Error as exc:
        ck.check(label, False, f"sql_error={exc}")
        return 0
    suffix = f" {note}" if note else ""
    ck.check(label, n >= minimum, f"rows={n} min={minimum}{suffix}")
    return n


def _wp19b_check_provenance(
    con: sqlite3.Connection,
    ck: Checker,
    label: str,
    checks: list[tuple[str, str]],
    *,
    require_rows: bool = True,
) -> None:
    total = 0
    bad_vv = 0
    bad_prov = 0
    errors: list[str] = []
    per_table: list[str] = []
    for table, where in checks:
        try:
            n = int(scalar(con, f"SELECT COUNT(*) FROM {table} WHERE ({where})") or 0)
            bvv = int(
                scalar(
                    con,
                    f"SELECT COUNT(*) FROM {table} WHERE ({where}) AND vehicle_verified <> 0",
                )
                or 0
            )
            bp = int(
                scalar(
                    con,
                    f"SELECT COUNT(*) FROM {table} WHERE ({where}) AND "
                    "(source IS NULL OR trim(source) = '' OR license IS NULL OR trim(license) = '')",
                )
                or 0
            )
        except sqlite3.Error as exc:
            errors.append(f"{table}: {exc}")
            continue
        total += n
        bad_vv += bvv
        bad_prov += bp
        if n:
            per_table.append(f"{table}={n}")
    ok = not errors and bad_vv == 0 and bad_prov == 0 and (total > 0 if require_rows else True)
    detail = (
        f"rows={total} bad_vehicle_verified={bad_vv} bad_provenance={bad_prov} "
        f"tables={','.join(per_table) or 'none'}"
    )
    if errors:
        detail += f" errors={errors[:2]}"
    ck.check(
        f"{label} provenance vehicle_verified == 0, source/license non-empty",
        ok,
        detail,
    )


def verify_wp19b_vag_subbrands(con: sqlite3.Connection, ck: Checker) -> None:
    """WP19-B lane 1: VAG sub-brand coding tags, Simos tables and SGO references."""
    ck.section("WP19-B VAG sub-brand coding + Simos/SGO regression")
    module, module_err = _load_ingestor_module("vag_wp19b")
    ck.check(
        "tools/ingestors/vag_wp19b.py exists and exposes ingest()",
        module_err is None,
        module_err or "ok",
    )
    vag_coding_src = (
        "("
        "(source LIKE 'data/vag/ross-tech/%' OR source = 'data/vag/ross-tech') "
        "OR (source LIKE 'data/vag/community_coding/carscanner_coding_guides.json%') "
        "OR (source LIKE 'data/vag/wp18_deep_hunt/kanaduchi-vwcoding/%' "
        "OR source = 'data/vag/wp18_deep_hunt/kanaduchi-vwcoding')"
        ")"
    )
    vag_coding_where = (
        f"LOWER(COALESCE(kind,'')) = 'vag_coding_tag' AND {vag_coding_src}"
    )
    for brand, minimum in (("audi", 50), ("skoda", 10), ("seat", 10), ("cupra", 1)):
        _wp19b_count_check(
            con,
            ck,
            f"WP19-B vag_coding_tag rows brand={brand} >= {minimum}",
            "proxi_coding",
            f"{vag_coding_where} AND LOWER(COALESCE(brand,'')) = '{brand}'",
            minimum,
        )
    try:
        for token in ("dsg", "mqb"):
            like = f"%{token}%"
            n = int(
                scalar(
                    con,
                    f"SELECT COUNT(*) FROM proxi_coding WHERE {vag_coding_where} "
                    "AND LOWER(COALESCE(extra,'')) LIKE ?",
                    (like,),
                )
                or 0
            )
            sample_row = con.execute(
                f"SELECT brand, identifier FROM proxi_coding WHERE {vag_coding_where} "
                "AND LOWER(COALESCE(extra,'')) LIKE ? LIMIT 1",
                (like,),
            ).fetchone()
            ck.check(
                f"WP19-B vag_coding_tag extra mentions {token.upper()}",
                n >= 1,
                f"rows={n} sample={sample_row}",
            )
    except sqlite3.Error as exc:
        ck.check("WP19-B vag_coding_tag DSG/MQB SQL queries", False, str(exc))

    vw_dtcs_where = (
        f"{_wp19b_source_suffix('vw-flash/data/dtcs.csv')} "
        "AND LOWER(COALESCE(brand,'')) = 'vag' "
        "AND LOWER(COALESCE(scope,'')) = 'vw_flash_simos_dtc'"
    )
    _wp19b_count_check(
        con,
        ck,
        "WP19-B VAG vw-flash dtcs.csv rows (brand=vag, scope=vw_flash_simos_dtc) >= 657",
        "dtcs",
        vw_dtcs_where,
        657,
    )
    box_where = (
        f"{_wp19b_source_suffix('vw-flash/data/box_codes.csv')} "
        "AND LOWER(COALESCE(kind,'')) = 'simos_box_code'"
    )
    _wp19b_count_check(
        con,
        ck,
        "WP19-B VAG ecus vw-flash box_codes.csv rows (kind=simos_box_code) >= 435",
        "ecus",
        box_where,
        435,
    )
    sgo_fixture_where = (
        "source LIKE 'data/vag/wp19_deep_hunt/sgo-reader/test_data/%.sgo' "
        "AND LOWER(COALESCE(kind,'')) = 'sgo_fixture'"
    )
    _wp19b_count_check(
        con,
        ck,
        "WP19-B VAG manuals sgo-reader test_data .sgo fixtures (kind=sgo_fixture) >= 5",
        "manuals",
        sgo_fixture_where,
        5,
    )
    sgo_map_where = (
        "source LIKE 'data/vag/wp19_deep_hunt/unpacksgo/%.map' "
        "AND LOWER(COALESCE(kind,'')) = 'sgo_memory_map'"
    )
    _wp19b_count_check(
        con,
        ck,
        "WP19-B VAG ecus unpacksgo .map memory maps (kind=sgo_memory_map) >= 10",
        "ecus",
        sgo_map_where,
        10,
    )
    ergiss_where = "source LIKE 'data/vag/wp19_deep_hunt/ergissvag-can-esp32/%veh.cpp'"
    _wp19b_count_check(
        con,
        ck,
        "WP19-B VAG dids_pids ergissvag veh.cpp rows >= 5",
        "dids_pids",
        ergiss_where,
        5,
    )
    dq250_where = (
        "(source = 'data/vag/wp19_deep_hunt/dq250-mqb-bench-flash' "
        "OR source LIKE 'data/vag/wp19_deep_hunt/dq250-mqb-bench-flash/%')"
    )
    _wp19b_count_check(
        con,
        ck,
        "WP19-B VAG manuals dq250-mqb-bench-flash references >= 1",
        "manuals",
        dq250_where,
        1,
    )
    _wp19b_check_provenance(
        con,
        ck,
        "WP19-B VAG ingestor rows",
        [
            ("proxi_coding", vag_coding_where),
            ("dtcs", vw_dtcs_where),
            ("ecus", f"({box_where}) OR ({sgo_map_where})"),
            ("dids_pids", ergiss_where),
            ("manuals", f"({sgo_fixture_where}) OR ({dq250_where})"),
        ],
    )

    if module is None:
        ck.check(
            "WP19-B vag_wp19b.ingest(DATA_DIR) output excludes Wal33D dtc-database",
            False,
            module_err or "module unavailable",
        )
        return
    try:
        batch = module.ingest(DATA_DIR)
        if isinstance(batch, dict):
            rows = batch.get("rows") or {}
            sources = batch.get("sources") or {}
        else:
            rows = getattr(batch, "rows", {}) or {}
            sources = getattr(batch, "sources", {}) or {}
        bad_refs: list[str] = []
        row_count = 0
        source_count = 0
        if isinstance(sources, dict):
            source_items = list(sources.items())
        else:
            source_items = list(enumerate(sources or []))
        for key, entry in source_items:
            source_count += 1
            text = str(key)
            if isinstance(entry, dict):
                text += " " + str(entry.get("path") or "")
            else:
                text += " " + str(entry)
            if "dtc-database" in text:
                bad_refs.append(text[:120])
        for table, table_rows in (rows or {}).items():
            if not isinstance(table_rows, list):
                continue
            for row in table_rows:
                if not isinstance(row, dict):
                    continue
                row_count += 1
                row_src = " ".join(
                    str(row.get(field) or "") for field in ("source", "sources")
                )
                if "dtc-database" in row_src:
                    bad_refs.append(
                        f"{table}:{row.get('identifier') or row.get('code')}:{row_src[:80]}"
                    )
        ck.check(
            "WP19-B vag_wp19b.ingest(DATA_DIR) output excludes Wal33D dtc-database rows/sources",
            row_count > 0 and not bad_refs,
            f"rows={row_count} sources={source_count} bad_refs={bad_refs[:3]}",
        )
    except Exception as exc:  # noqa: BLE001
        ck.check(
            "WP19-B vag_wp19b.ingest(DATA_DIR) output excludes Wal33D dtc-database rows/sources",
            False,
            f"{type(exc).__name__}: {exc}",
        )


def verify_wp19b_gm_fiat_tofas(con: sqlite3.Connection, ck: Checker) -> None:
    """WP19-B lane 2: GM/Opel GMW3110 PIDs, Fiat/Tofas IAW IDs and exclusion."""
    ck.section("WP19-B GM/Fiat/Tofas DID, ECU and label regression")
    _module, module_err = _load_ingestor_module("gm_fiat_wp19b")
    ck.check(
        "tools/ingestors/gm_fiat_wp19b.py exists and exposes ingest()",
        module_err is None,
        module_err or "ok",
    )
    pids = "GM-ECU-Simulator/Common/Pids"
    mode22_src = _wp19b_source_suffix(f"{pids}/Mode22Library.bin")
    mode1a_src = _wp19b_source_suffix(f"{pids}/Mode1ALibrary.bin")
    mode01_src = _wp19b_source_suffix(f"{pids}/Mode01Library.bin")
    mode22_ford_src = _wp19b_source_suffix(f"{pids}/Mode22LibraryFord.bin")
    gmw_names_src = _wp19b_source_suffix(
        "GM-ECU-Simulator/Common/Protocol/Gmw3110DidNames.cs"
    )
    mode22_where = (
        f"{mode22_src} AND LOWER(COALESCE(brand,'')) = 'gm' "
        "AND LOWER(COALESCE(scope,'')) = 'gmw3110_mode22' "
        "AND identifier GLOB '22[0-9A-F][0-9A-F][0-9A-F][0-9A-F]'"
    )
    _wp19b_count_check(
        con,
        ck,
        "WP19-B GM Mode22Library.bin PIDs (brand=gm, scope=gmw3110_mode22, 22xxxx GLOB) >= 604",
        "dids_pids",
        mode22_where,
        604,
    )
    mode1a_where = f"{mode1a_src} AND identifier GLOB '1A[0-9A-F][0-9A-F]'"
    _wp19b_count_check(
        con,
        ck,
        "WP19-B GM Mode1ALibrary.bin DIDs (1Axx GLOB) >= 37",
        "dids_pids",
        mode1a_where,
        37,
    )
    _wp19b_count_check(
        con,
        ck,
        "WP19-B GM Mode01Library.bin PIDs >= 39",
        "dids_pids",
        mode01_src,
        39,
    )
    _wp19b_count_check(
        con,
        ck,
        "WP19-B GM Mode22LibraryFord.bin Ford PIDs (brand=ford) >= 237",
        "dids_pids",
        f"{mode22_ford_src} AND LOWER(COALESCE(brand,'')) = 'ford'",
        237,
    )
    _wp19b_count_check(
        con,
        ck,
        "WP19-B GM GMW3110 DID names (Gmw3110DidNames.cs) >= 44",
        "dids_pids",
        gmw_names_src,
        44,
    )

    iaw_ecu_where = "source LIKE '%/iaw-scan-3/%ECU/iaw%.cs'"
    _wp19b_count_check(
        con,
        ck,
        "WP19-B Fiat/Tofas iaw-scan-3 ECU ISO IDs (iaw*.cs) >= 46",
        "ecus",
        iaw_ecu_where,
        46,
    )
    tofas_where = (
        f"{iaw_ecu_where} AND UPPER(COALESCE(vehicle,'')) LIKE '%TOFA%'"
    )
    _wp19b_count_check(
        con,
        ck,
        "WP19-B Fiat/Tofas iaw-scan-3 TOFAS vehicle rows >= 4",
        "ecus",
        tofas_where,
        4,
    )
    iaw_lang_src = "source LIKE '%/iaw-scan-3/%Res/lang%.resx'"
    iaw_lang_where = (
        f"{iaw_lang_src} AND UPPER(COALESCE(context,'')) = 'IAW_SCAN3_LABELS'"
    )
    _wp19b_count_check(
        con,
        ck,
        "WP19-B iaw-scan-3 lang*.resx translations (context=iaw_scan3_labels) >= 1000",
        "translations",
        iaw_lang_where,
        1000,
    )
    try:
        n_keys = int(
            scalar(
                con,
                f"SELECT COUNT(DISTINCT key) FROM translations WHERE {iaw_lang_where}",
            )
            or 0
        )
        n_err = int(
            scalar(
                con,
                f"SELECT COUNT(DISTINCT key) FROM translations WHERE {iaw_lang_where} "
                "AND key LIKE 'Err%'",
            )
            or 0
        )
        n_locales = int(
            scalar(
                con,
                f"SELECT COUNT(DISTINCT locale) FROM translations WHERE {iaw_lang_where}",
            )
            or 0
        )
    except sqlite3.Error as exc:
        ck.check("WP19-B iaw-scan-3 label distinct-count SQL queries", False, str(exc))
    else:
        # The 8 resx files contain 187 raw <data name=...> lines including
        # commented VS boilerplate templates and one ResXFileRef designer entry;
        # 184 are real localized string keys. Never count commented examples.
        ck.check(
            "WP19-B iaw-scan-3 translations distinct keys >= 184 (real resx string keys)",
            n_keys >= 184,
            f"distinct_keys={n_keys} min=184",
        )
        ck.check(
            "WP19-B iaw-scan-3 translations distinct Err* fault keys >= 58",
            n_err >= 58,
            f"distinct_err_keys={n_err} min=58",
        )
        ck.check(
            "WP19-B iaw-scan-3 translations distinct locales >= 8",
            n_locales >= 8,
            f"distinct_locales={n_locales} min=8",
        )

    opencom_where = (
        "(source LIKE '%/opencom/%' OR source LIKE '%/opencom' OR source LIKE '%/opencom/')"
    )
    _wp19b_count_check(
        con,
        ck,
        "WP19-B GM opencom reference rows in manuals >= 1",
        "manuals",
        opencom_where,
        1,
    )

    try:
        gm5_sources = int(
            scalar(
                con,
                "SELECT COUNT(*) FROM sources WHERE path LIKE '%Gm5BytePasswords%' "
                "OR source_key LIKE '%Gm5BytePasswords%' OR source LIKE '%Gm5BytePasswords%'",
            )
            or 0
        )
    except sqlite3.Error as exc:
        ck.check("WP19-B Gm5BytePasswords.bin exclusion (sources registry)", False, str(exc))
    else:
        ck.check(
            "WP19-B Gm5BytePasswords.bin excluded from sources registry",
            gm5_sources == 0,
            f"source_registry_rows={gm5_sources}",
        )
    try:
        gm5_rows = 0
        gm5_tables: list[str] = []
        for table in ALL_DATA_TABLES:
            if table == "sources":
                continue
            n = int(
                scalar(
                    con,
                    f"SELECT COUNT(*) FROM {table} WHERE source LIKE '%Gm5BytePasswords%'",
                )
                or 0
            )
            if n:
                gm5_rows += n
                gm5_tables.append(f"{table}={n}")
    except sqlite3.Error as exc:
        ck.check("WP19-B Gm5BytePasswords.bin excluded from all data tables", False, str(exc))
    else:
        ck.check(
            "WP19-B Gm5BytePasswords.bin excluded from all data tables",
            gm5_rows == 0,
            f"rows={gm5_rows} tables={','.join(gm5_tables) or 'none'}",
        )

    _wp19b_check_provenance(
        con,
        ck,
        "WP19-B GM/Fiat/Tofas ingestor rows",
        [
            ("dids_pids", "source LIKE '%/GM-ECU-Simulator/%'"),
            ("ecus", iaw_ecu_where),
            ("translations", iaw_lang_where),
            ("manuals", opencom_where),
        ],
    )


def verify_wp19b_ren_ford_nissan(con: sqlite3.Connection, ck: Checker) -> None:
    """WP19-B lane 3: ddt4all coding summaries, zoeweb, Renault Studio, openRS, Nissan."""
    ck.section("WP19-B Renault/Dacia/Ford/Nissan regression")
    _module, module_err = _load_ingestor_module("ren_ford_nissan_wp19b")
    ck.check(
        "tools/ingestors/ren_ford_nissan_wp19b.py exists and exposes ingest()",
        module_err is None,
        module_err or "ok",
    )
    ddt_src = "source LIKE 'data/ddt4all/ecu-json%'"
    ddt_where = (
        f"{ddt_src} AND LOWER(COALESCE(kind,'')) = 'ddt4all_telecodage_summary'"
    )
    _wp19b_count_check(
        con,
        ck,
        "WP19-B ddt4all/ecu-json telecodage summaries >= 5674",
        "proxi_coding",
        ddt_where,
        5674,
    )
    for brand in ("renault", "dacia", "nissan"):
        _wp19b_count_check(
            con,
            ck,
            f"WP19-B ddt4all telecodage summaries brand={brand} >= 1",
            "proxi_coding",
            f"{ddt_where} AND LOWER(COALESCE(brand,'')) = '{brand}'",
            1,
        )
    _wp19b_count_check(
        con,
        ck,
        "WP19-B ddt4all telecodage summaries write_ref_only rows >= 5000",
        "proxi_coding",
        f"{ddt_where} AND LOWER(COALESCE(extra,'')) LIKE '%write_ref_only%'",
        5000,
    )
    try:
        summary_row = con.execute(
            f"SELECT identifier, scope, extra FROM proxi_coding WHERE {ddt_src} "
            "AND identifier = 'DDT4ALL_CORPUS_SUMMARY' LIMIT 1"
        ).fetchone()
    except sqlite3.Error as exc:
        ck.check("WP19-B ddt4all corpus summary row", False, str(exc))
    else:
        extra_txt = str(summary_row[2] or "") if summary_row else ""
        ck.check(
            "WP19-B ddt4all DDT4ALL_CORPUS_SUMMARY has write_reqs=913313 evidence",
            bool(summary_row) and "913313" in extra_txt,
            f"row={summary_row[:2] if summary_row else None} "
            f"extra_has_913313={'913313' in extra_txt} extra={extra_txt[:120]}",
        )
    _wp19b_count_check(
        con,
        ck,
        "WP19-B ddt4all rows tagged with scope ddt4all_ecu_json >= 1",
        "proxi_coding",
        f"{ddt_src} AND LOWER(COALESCE(scope,'')) = 'ddt4all_ecu_json'",
        1,
    )

    zoeweb_src = (
        "(source = 'data/renault/wp19_deep_hunt/zoeweb' "
        "OR source LIKE 'data/renault/wp19_deep_hunt/zoeweb/%')"
    )
    zoeweb_where = f"{zoeweb_src} AND LOWER(COALESCE(brand,'')) = 'renault'"
    _wp19b_count_check(
        con,
        ck,
        "WP19-B zoeweb zoe/twingo UDS rows (brand=renault) >= 50000",
        "dids_pids",
        zoeweb_where,
        50000,
    )
    studio_dtc_where = (
        "source LIKE '%/Renault_Studio/%dtc_catalog.ts' "
        "AND LOWER(COALESCE(brand,'')) = 'renault'"
    )
    _wp19b_count_check(
        con,
        ck,
        "WP19-B Renault_Studio dtc_catalog.ts DTCs (brand=renault) >= 147",
        "dtcs",
        studio_dtc_where,
        147,
    )
    studio_ecu_where = "source LIKE '%/Renault_Studio/%ecu_definitions.json'"
    _wp19b_count_check(
        con,
        ck,
        "WP19-B Renault_Studio ecu_definitions.json ECUs >= 8",
        "ecus",
        studio_ecu_where,
        8,
    )

    openrs_forscan_where = (
        "source LIKE '%/openRS_/%forscan_modules.json' "
        "AND LOWER(COALESCE(brand,'')) = 'ford'"
    )
    _wp19b_count_check(
        con,
        ck,
        "WP19-B openRS_ forscan_modules.json PIDs (brand=ford) >= 1148",
        "dids_pids",
        openrs_forscan_where,
        1148,
    )
    openrs_combined_where = "source LIKE '%/openRS_/%combined_catalog.json'"
    _wp19b_count_check(
        con,
        ck,
        "WP19-B openRS_ combined_catalog.json PIDs >= 217",
        "dids_pids",
        openrs_combined_where,
        217,
    )
    openrs_dtc_where = (
        "source LIKE '%/openRS_/%dtc_database.json' "
        "AND LOWER(COALESCE(brand,'')) = 'ford'"
    )
    _wp19b_count_check(
        con,
        ck,
        "WP19-B openRS_ dtc_database.json Ford DTCs >= 873",
        "dtcs",
        openrs_dtc_where,
        873,
    )
    focus_ipc_where = "source LIKE '%/FocusIPCCtrl/can_sym.h'"
    _wp19b_count_check(
        con,
        ck,
        "WP19-B FocusIPCCtrl can_sym.h CAN messages >= 19",
        "can_messages",
        focus_ipc_where,
        19,
    )

    openconsult_src = "source LIKE '%/nissan/wp19_deep_hunt/openconsult/%'"
    openconsult_dtc_where = (
        f"{openconsult_src} AND LOWER(COALESCE(brand,'')) = 'nissan'"
    )
    _wp19b_count_check(
        con,
        ck,
        "WP19-B openconsult Consult-I fault codes (brand=nissan) >= 67",
        "dtcs",
        openconsult_dtc_where,
        67,
    )
    _wp19b_count_check(
        con,
        ck,
        "WP19-B openconsult Consult-I engine parameters >= 50",
        "dids_pids",
        openconsult_src,
        50,
    )
    piconsult_where = "source LIKE '%/PiConsult/Documentation/%.pdf'"
    _wp19b_count_check(
        con,
        ck,
        "WP19-B PiConsult Documentation PDF manuals >= 5",
        "manuals",
        piconsult_where,
        5,
    )
    qashqai_where = (
        "source LIKE '%/nissan-qashqai-can-info/README.md' "
        "AND LOWER(COALESCE(brand,'')) = 'nissan'"
    )
    _wp19b_count_check(
        con,
        ck,
        "WP19-B nissan-qashqai-can-info CAN messages (brand=nissan) >= 50",
        "can_messages",
        qashqai_where,
        50,
    )
    arduino_src = (
        "(source LIKE '%/Arduino-Nissan-Consult-Library/%' "
        "OR source LIKE '%/Arduino-Nissan-Consult-Library')"
    )
    try:
        arduino_total = 0
        arduino_tables: list[str] = []
        for table in ALL_DATA_TABLES:
            if table == "sources":
                continue
            n = int(
                scalar(con, f"SELECT COUNT(*) FROM {table} WHERE {arduino_src}") or 0
            )
            if n:
                arduino_total += n
                arduino_tables.append(f"{table}={n}")
    except sqlite3.Error as exc:
        ck.check(
            "WP19-B Arduino-Nissan-Consult-Library rows across data tables >= 1",
            False,
            str(exc),
        )
    else:
        ck.check(
            "WP19-B Arduino-Nissan-Consult-Library rows across data tables >= 1",
            arduino_total >= 1,
            f"rows={arduino_total} tables={','.join(arduino_tables) or 'none'}",
        )

    prov_checks: list[tuple[str, str]] = [
        ("proxi_coding", ddt_where),
        ("dids_pids", zoeweb_where),
        ("dtcs", studio_dtc_where),
        ("ecus", studio_ecu_where),
        ("dids_pids", f"({openrs_forscan_where}) OR ({openrs_combined_where})"),
        ("dtcs", openrs_dtc_where),
        ("can_messages", focus_ipc_where),
        ("dtcs", openconsult_dtc_where),
        ("dids_pids", openconsult_src),
        ("manuals", piconsult_where),
        ("can_messages", qashqai_where),
    ]
    for table in ALL_DATA_TABLES:
        if table == "sources":
            continue
        prov_checks.append((table, arduino_src))
    _wp19b_check_provenance(
        con,
        ck,
        "WP19-B Renault/Ford/Nissan ingestor rows",
        prov_checks,
    )


def verify_wp19b_mb_bmw_tr(con: sqlite3.Connection, ck: Checker) -> None:
    """WP19-B lane 4: Mercedes UnlockECU metadata, BMW FDL labels and TR DTCs."""
    ck.section("WP19-B Mercedes UnlockECU, BMW FDL and Turkish DTC regression")
    _module, module_err = _load_ingestor_module("mb_bmw_tr_wp19b")
    ck.check(
        "tools/ingestors/mb_bmw_tr_wp19b.py exists and exposes ingest()",
        module_err is None,
        module_err or "ok",
    )
    unlock_src = "source LIKE '%/unlockecu/UnlockECU/db.json'"
    # Multi-brand UnlockECU db.json: WP33 corrected per-provider brands
    # (honda/subaru/renault/hyundai/neta/mercedes); the Mercedes-lane total is
    # checked by kind='unlockecu_ref' so all 3,039 source entries are counted.
    unlock_seed_where = f"{unlock_src} AND kind='unlockecu_ref'"
    _wp19b_count_check(
        con,
        ck,
        "WP19-B Mercedes UnlockECU db.json seedkey_refs >= 3039",
        "seedkey_refs",
        unlock_seed_where,
        3039,
    )
    try:
        distinct_names = int(
            scalar(
                con,
                f"SELECT COUNT(DISTINCT name) FROM seedkey_refs WHERE {unlock_seed_where}",
            )
            or 0
        )
        distinct_scopes = int(
            scalar(
                con,
                f"SELECT COUNT(DISTINCT scope) FROM seedkey_refs WHERE {unlock_seed_where}",
            )
            or 0
        )
    except sqlite3.Error as exc:
        ck.check("WP19-B Mercedes UnlockECU seedkey_refs distinct name/scope", False, str(exc))
    else:
        ck.check(
            "WP19-B Mercedes UnlockECU seedkey_refs distinct ECU names >= 2237",
            distinct_names >= 2237,
            f"distinct_names={distinct_names} min=2237",
        )
        ck.check(
            "WP19-B Mercedes UnlockECU seedkey_refs distinct record scopes >= 3039",
            distinct_scopes >= 3039,
            f"distinct_scopes={distinct_scopes} min=3039",
        )
    try:
        bad_params = int(
            scalar(
                con,
                f"SELECT COUNT(*) FROM seedkey_refs WHERE {unlock_seed_where} "
                "AND (json_type(extra, '$.Parameters') IS NOT NULL "
                "OR json_type(keys, '$.Parameters') IS NOT NULL "
                "OR extra LIKE '%\"Parameters\":%' "
                "OR COALESCE(keys,'') LIKE '%\"Parameters\":%')",
            )
            or 0
        )
    except sqlite3.Error as exc:
        ck.check(
            "WP19-B Mercedes UnlockECU seedkey_refs contain no algorithm Parameters",
            False,
            str(exc),
        )
    else:
        ck.check(
            "WP19-B Mercedes UnlockECU seedkey_refs contain no algorithm Parameters",
            bad_params == 0,
            f"rows_with_parameters={bad_params}",
        )
    _wp19b_count_check(
        con,
        ck,
        "WP19-B Mercedes UnlockECU db.json ECU metadata rows >= 2237",
        "ecus",
        unlock_src,
        2237,
    )
    try:
        merc_seed_total = int(
            scalar(
                con,
                "SELECT COUNT(*) FROM seedkey_refs "
                "WHERE LOWER(COALESCE(brand,'')) = 'mercedes'",
            )
            or 0
        )
    except sqlite3.Error as exc:
        ck.check("WP19-B seedkey_refs brand=mercedes gap closed (>0 rows)", False, str(exc))
    else:
        ck.check(
            "WP19-B seedkey_refs brand=mercedes gap closed (>0 rows)",
            merc_seed_total > 0,
            f"rows={merc_seed_total}",
        )
    bmw_where = (
        "source LIKE '%/bmw/wp19_bmw_esys_cheat_sheet/BMW coding list.csv' "
        "AND LOWER(COALESCE(brand,'')) = 'bmw' "
        "AND LOWER(COALESCE(kind,'')) = 'bmw_fdl_cheatsheet'"
    )
    _wp19b_count_check(
        con,
        ck,
        "WP19-B BMW E-Sys cheat sheet FDL labels >= 1314",
        "proxi_coding",
        bmw_where,
        1314,
    )
    try:
        n_bmw_ids = int(
            scalar(
                con,
                f"SELECT COUNT(DISTINCT identifier) FROM proxi_coding WHERE {bmw_where}",
            )
            or 0
        )
        n_bmw_platforms = int(
            scalar(
                con,
                f"SELECT COUNT(DISTINCT platform) FROM proxi_coding WHERE {bmw_where}",
            )
            or 0
        )
    except sqlite3.Error as exc:
        ck.check("WP19-B BMW FDL distinct identifier/platform queries", False, str(exc))
    else:
        ck.check(
            "WP19-B BMW E-Sys cheat sheet distinct FDL identifiers >= 1314",
            n_bmw_ids >= 1314,
            f"distinct_identifiers={n_bmw_ids} min=1314",
        )
        ck.check(
            "WP19-B BMW E-Sys cheat sheet distinct platform/ECUs >= 156",
            n_bmw_platforms >= 156,
            f"distinct_platforms={n_bmw_platforms} min=156",
        )

    tr_src = _wp19b_source_suffix("wp19_deep_hunt_tr/nebigoktug/dtc_tr.tsv")
    tr_where = (
        f"{tr_src} AND LOWER(COALESCE(locale,'')) = 'tr' "
        "AND UPPER(COALESCE(context,'')) = 'DTC_GLOSSARY_NEBIGOKTUG'"
    )
    _wp19b_count_check(
        con,
        ck,
        "WP19-B nebigoktug dtc_tr.tsv translations (locale=tr, context=DTC_GLOSSARY_NEBIGOKTUG) >= 269",
        "translations",
        tr_where,
        269,
    )
    try:
        tr_values = [
            str(row[0] or "")
            for row in con.execute(
                f"SELECT value FROM translations WHERE {tr_where}"
            ).fetchall()
        ]
    except sqlite3.Error as exc:
        ck.check("WP19-B nebigoktug translations Turkish text check", False, str(exc))
    else:
        turkish_values = [v for v in tr_values if _looks_turkish(v)]
        ck.check(
            "WP19-B nebigoktug dtc_tr.tsv translation values contain Turkish text",
            bool(tr_values) and bool(turkish_values),
            f"values={len(tr_values)} turkish_values={len(turkish_values)} "
            f"sample={(turkish_values[0] if turkish_values else (tr_values[0] if tr_values else ''))[:100]!r}",
        )

    _wp19b_check_provenance(
        con,
        ck,
        "WP19-B Mercedes/BMW/TR ingestor rows",
        [
            ("seedkey_refs", unlock_seed_where),
            ("ecus", unlock_src),
            ("proxi_coding", bmw_where),
            ("translations", tr_where),
        ],
    )


WP19B_TAG_EXPECTATIONS = {
    "vag/wp19_deep_hunt": ("INTEGRATED", ("vag_wp19b.py",)),
    "gm/wp19_deep_hunt": ("INTEGRATED", ("gm_fiat_wp19b.py",)),
    "stellantis/wp19_deep_hunt": ("INTEGRATED", ("gm_fiat_wp19b.py",)),
    "renault/wp19_deep_hunt": ("INTEGRATED", ("ren_ford_nissan_wp19b.py",)),
    "ford/wp19_deep_hunt": ("INTEGRATED", ("ren_ford_nissan_wp19b.py",)),
    "nissan/wp19_deep_hunt": ("INTEGRATED", ("ren_ford_nissan_wp19b.py",)),
    "mercedes/wp19_deep_hunt": ("INTEGRATED", ("mb_bmw_tr_wp19b.py",)),
    "bmw/wp19_bmw_esys_cheat_sheet": ("INTEGRATED", ("mb_bmw_tr_wp19b.py",)),
    "global/wp19_deep_hunt_tr": ("INTEGRATED", ("tr_dtc_glossary", "mb_bmw_tr_wp19b.py")),
    "toyota/wp19_deep_hunt": ("NO_USABLE_DATA", ()),
}


def verify_wp19b_ledger_tags(ck: Checker) -> None:
    """WP19-B cross-cutting data_tags.json expectations for the 10 WP19 datasets."""
    ck.section("WP19-B data_tags ledger expectations")
    tags_path = ROOT / "tools" / "data_tags.json"
    try:
        raw = json.loads(tags_path.read_text(encoding="utf-8"))
        tags = raw.get("tags") if isinstance(raw, dict) else None
        if not isinstance(tags, dict):
            raise ValueError("missing tags object")
    except Exception as exc:  # noqa: BLE001
        ck.check(
            "WP19-B tools/data_tags.json parses",
            False,
            f"{type(exc).__name__}: {exc}",
        )
        return
    ck.check("WP19-B tools/data_tags.json parses", True, f"entries={len(tags)}")
    missing = sorted(set(WP19B_TAG_EXPECTATIONS) - set(tags))
    ck.check(
        "WP19-B data_tags.json contains all 10 WP19 dataset entries",
        not missing,
        f"missing={missing}",
    )
    unlinked = sorted(
        key
        for key, value in tags.items()
        if isinstance(value, dict) and value.get("tag") == "UNLINKED_DATA"
    )
    ck.check(
        "WP19-B data_tags.json has zero UNLINKED_DATA tags",
        not unlinked,
        f"unlinked={unlinked[:5]}",
    )
    empty_reasons = sorted(
        key
        for key, value in tags.items()
        if not isinstance(value, dict) or not str(value.get("reason") or "").strip()
    )
    ck.check(
        "WP19-B data_tags.json every entry has a non-empty reason",
        not empty_reasons,
        f"bad={empty_reasons[:5]}",
    )
    for key, (expected_tag, tokens) in WP19B_TAG_EXPECTATIONS.items():
        entry = tags.get(key) if isinstance(tags.get(key), dict) else {}
        tag = entry.get("tag")
        reason = str(entry.get("reason") or "").strip()
        missing_tokens = [token for token in tokens if token not in reason]
        ok = tag == expected_tag and bool(reason) and not missing_tokens
        ck.check(
            f"WP19-B data_tags {key} tag={expected_tag} reason names ingestor",
            ok,
            f"tag={tag!r} updated_by={entry.get('updated_by')!r} "
            f"missing_tokens={missing_tokens} reason={reason[:120]!r}",
        )


def verify_wp19_quality_audit(ck: Checker) -> None:
    """WP19 lane 5: quality_audit selftest, techstream audit and skipped report."""
    ck.section("WP19 quality_audit regression (techstream + skipped-row diagnosis)")
    script = ROOT / "tools" / "ingestors" / "quality_audit.py"
    ck.check("tools/ingestors/quality_audit.py exists", script.is_file(), str(script))
    module, module_err = _load_ingestor_module("quality_audit")
    ck.check(
        "quality_audit imports and exposes ingest() stub",
        module is not None and module_err is None,
        module_err or "ok",
    )
    if module is None:
        return
    try:
        stub = module.ingest()
        stub_counts = stub.counts() if hasattr(stub, "counts") else None
        ok_stub = (
            getattr(stub, "module", None) == "quality_audit"
            and stub_counts == {}
            and not getattr(stub, "sources", None)
            and not getattr(stub, "quarantined", None)
        )
        ck.check(
            "quality_audit.ingest() benign stub returns empty NormalizedBatch (no rows/sources)",
            ok_stub,
            f"module={getattr(stub, 'module', None)} counts={stub_counts}",
        )
    except Exception as exc:  # noqa: BLE001
        ck.check("quality_audit.ingest() stub callable", False, f"{type(exc).__name__}: {exc}")
    if script.is_file():
        try:
            proc = subprocess.run(
                [sys.executable, "-B", str(script), "--selftest"],
                cwd=str(ROOT),
                text=True,
                capture_output=True,
                timeout=120,
            )
            ck.check(
                "quality_audit.py --selftest passes",
                proc.returncode == 0 and "selftest OK" in proc.stdout,
                f"rc={proc.returncode} out={proc.stdout.strip()[-200:]} err={proc.stderr.strip()[-200:]}",
            )
        except Exception as exc:  # noqa: BLE001
            ck.check("quality_audit.py --selftest passes", False, f"{type(exc).__name__}: {exc}")
    try:
        ts = module.audit_techstream(DATA_DIR)
        evidence = ts.get("evidence") or []
        license_info = ts.get("license") or {}
        ck.check(
            "audit_techstream() structured report: files > 0, bytes > 100MB",
            ts.get("exists") is True
            and int(ts.get("file_count") or 0) > 0
            and int(ts.get("total_bytes") or 0) > 100 * 1024 * 1024,
            f"files={ts.get('file_count')} bytes={ts.get('total_bytes')}",
        )
        ck.check(
            "audit_techstream() detects MIT LICENSE file/license",
            bool(ts.get("license_detected"))
            and ts.get("license_spdx") == "MIT"
            and license_info.get("detected") is True,
            f"spdx={ts.get('license_spdx')} license={license_info}",
        )
        ck.check(
            "audit_techstream() reports clear usable_structured_data boolean + evidence",
            isinstance(ts.get("usable_structured_data"), bool)
            and ts.get("usable_structured_data") is False
            and ts.get("classification") in ("EXTERNAL_TOOL", "NO_USABLE_DATA")
            and isinstance(evidence, list)
            and len(evidence) > 0,
            f"usable={ts.get('usable_structured_data')} classification={ts.get('classification')} "
            f"evidence={len(evidence)}",
        )
    except Exception as exc:  # noqa: BLE001
        ck.check("audit_techstream() runs on data/toyota/gon7187-techstream", False, f"{type(exc).__name__}: {exc}")
    try:
        skipped = module.audit_skipped(DATA_DIR)
        baseline = skipped.get("baseline_reported") or {}
        tables = skipped.get("tables") or {}
        ck.check(
            "audit_skipped() report documents baseline keys dtcs=7/dids_pids=104/ecus=1",
            baseline.get("dtcs") == 7
            and baseline.get("dids_pids") == 104
            and baseline.get("ecus") == 1
            and all(t in tables for t in ("dtcs", "dids_pids", "ecus")),
            f"baseline={baseline} tables={sorted(tables)}",
        )
        counts_ok = True
        detail_parts = []
        for table in ("dtcs", "dids_pids", "ecus"):
            info = tables.get(table) or {}
            reproduced = info.get("reproduced_skipped")
            by_source = info.get("by_source") or []
            grouped = sum(int(g.get("count") or 0) for g in by_source)
            if not isinstance(reproduced, int) or reproduced != grouped:
                counts_ok = False
            if reproduced and not by_source:
                counts_ok = False
            if by_source and not all(str(g.get("source") or "").strip() for g in by_source):
                counts_ok = False
            detail_parts.append(f"{table}={reproduced}(baseline={info.get('baseline_reported')})")
        ck.check(
            "audit_skipped() reports consistent per-table/source counts and baseline comparison",
            counts_ok,
            ", ".join(detail_parts),
        )
        ck.check(
            "audit_skipped() reproduces documented baseline (dtcs=7, dids_pids=104, ecus=1)",
            skipped.get("matches_baseline") is True,
            f"matches_baseline={skipped.get('matches_baseline')} "
            f"total_reproduced={skipped.get('total_reproduced')}",
        )
    except Exception as exc:  # noqa: BLE001
        ck.check("audit_skipped() runs read-only on data/", False, f"{type(exc).__name__}: {exc}")


WP19_BRAND_GROUPS = (
    ("vag", {"volkswagen", "audi", "skoda", "seat", "cupra", "porsche"}, True, "P0100"),
    ("fiat", {"fiat", "alfaromeo", "alfa", "lancia", "stellantis"}, True, "P0100"),
    ("opel", {"opel", "gm", "vauxhall"}, False, "P0100"),
    ("psa", {"peugeot", "citroen", "ds", "psa"}, False, "P0100"),
    ("mb", {"mercedes", "mb"}, False, "P0100"),
    ("renault", {"renault", "dacia"}, False, "P0100"),
)


def _wp19_pick_group_code(con: sqlite3.Connection, allowed: set[str]) -> tuple[str | None, int]:
    brands = sorted(allowed)
    placeholders = ",".join("?" for _ in brands)
    row = con.execute(
        f"SELECT code, COUNT(DISTINCT brand) c, COUNT(*) n FROM dtcs "
        f"WHERE brand IN ({placeholders}) AND code IS NOT NULL "
        "AND code <> '' AND code GLOB '[A-Z0-9]*' AND code NOT GLOB '*[^A-Z0-9]*' "
        "GROUP BY code ORDER BY c DESC, n ASC, code ASC LIMIT 1",
        tuple(brands),
    ).fetchone()
    if not row:
        return None, 0
    return str(row[0]), int(row[2] or 0)


_WP19_BRAND_CANON = {
    "vw": "volkswagen",
    "vws": "volkswagen",
    "vag": "volkswagen",
    "merc": "mercedes",
    "mercedesbenz": "mercedes",
    "mb": "mercedes",
    "alfa": "alfaromeo",
    "vauxhall": "opel",
    "chevy": "chevrolet",
}


def _wp19_canon_brand(brand: str) -> str:
    low = str(brand or "").strip().lower()
    return _WP19_BRAND_CANON.get(low, low)


def verify_wp19_brand_aliases(ck: Checker) -> None:
    """WP19 lane 3: CLI search --brand alias groups return union of group brands."""
    ck.section("WP19 brand alias search regression")
    binary = _ensure_cli_binary(ck)
    ck.check("CLI binary for WP19 brand alias regression", binary is not None, str(binary))
    if binary is None:
        return
    tmp_root = Path(tempfile.mkdtemp(
        prefix="openlaunch_wp19_alias_",
        dir=_test_tmp_base(),
    ))
    tmp_data = tmp_root / "data"
    tmp_data.mkdir(parents=True)
    con = sqlite3.connect(f"file:{DB_PATH}?mode=ro", uri=True)
    try:
        for alias, allowed, require_p0100_hit, preferred_query in WP19_BRAND_GROUPS:
            # 1) Requested P0100 --brand <alias> query: any returned brands must be
            #    inside the group (empty is acceptable for groups with no P0100 row,
            #    e.g. opel/renault, hence the data-driven query below).
            try:
                p0100 = _run_cli_json(
                    binary,
                    [
                        "search", preferred_query, "--kind", "dtc",
                        "--brand", alias, "--limit", "50",
                        "--unified-db", str(DB_PATH),
                    ],
                    tmp_data,
                )
                p0100_results = p0100.get("results") or []
                p0100_brands = {
                    _wp19_canon_brand(r.get("brand")) for r in p0100_results
                }
                subset = p0100_brands <= {_wp19_canon_brand(b) for b in allowed}
                nonempty_ok = bool(p0100_results) if require_p0100_hit else True
                ck.check(
                    f"search {preferred_query} --brand {alias} returns only group brands"
                    + (" and is non-empty" if require_p0100_hit else ""),
                    subset and nonempty_ok and p0100.get("count") == len(p0100_results),
                    f"count={p0100.get('count')} brands={sorted(p0100_brands)} allowed={sorted(allowed)}",
                )
            except Exception as exc:  # noqa: BLE001
                ck.check(
                    f"search {preferred_query} --brand {alias} CLI query",
                    False,
                    f"{type(exc).__name__}: {exc}",
                )
            # 2) Data-driven exact DTC code that exists in the most brands of the
            #    group, so the alias must return the group union (not just one brand).
            selected, total_rows = _wp19_pick_group_code(con, allowed)
            if not selected:
                ck.check(
                    f"WP19 brand alias {alias}: DB has a group DTC code to exercise",
                    False,
                    f"no dtcs rows for brands {sorted(allowed)}",
                )
                continue
            limit = min(500, max(50, total_rows + 5))
            expected_brands = {
                str(r[0]).strip().lower()
                for r in con.execute(
                    f"SELECT DISTINCT brand FROM dtcs WHERE code=? AND brand IN ({','.join('?' for _ in allowed)})",
                    (selected, *sorted(allowed)),
                )
            }
            try:
                res = _run_cli_json(
                    binary,
                    [
                        "search", selected, "--kind", "dtc",
                        "--brand", alias, "--limit", str(limit),
                        "--unified-db", str(DB_PATH),
                    ],
                    tmp_data,
                )
            except Exception as exc:  # noqa: BLE001
                ck.check(
                    f"search {selected} --brand {alias} data-driven query",
                    False,
                    f"{type(exc).__name__}: {exc}",
                )
                continue
            results = res.get("results") or []
            found_brands = {
                _wp19_canon_brand(r.get("brand")) for r in results
            }
            allowed_canon = {_wp19_canon_brand(b) for b in allowed}
            expected_canon = {_wp19_canon_brand(b) for b in expected_brands}
            all_unverified = all(r.get("vehicle_verified") is False for r in results)
            expected_visible = expected_canon if total_rows <= 500 else expected_canon & found_brands
            ck.check(
                f"search {selected} --brand {alias} returns group brands {sorted(expected_brands)}",
                bool(results)
                and found_brands <= allowed_canon
                and expected_visible <= found_brands
                and all_unverified
                and res.get("count") == len(results),
                f"count={res.get('count')} found={sorted(found_brands)} "
                f"expected={sorted(expected_brands)} allowed={sorted(allowed)} "
                f"vehicle_verified_false={all_unverified}",
            )
        # 3) Unknown brand must return zero rows, not an unfiltered/fallback set.
        try:
            unknown = _run_cli_json(
                binary,
                [
                    "search", "P0100", "--kind", "dtc",
                    "--brand", "wp19_unknown_brand_xyz", "--limit", "10",
                    "--unified-db", str(DB_PATH),
                ],
                tmp_data,
            )
            ck.check(
                "search --brand unknown invalid brand returns 0 results",
                unknown.get("count") == 0 and not (unknown.get("results") or []),
                f"count={unknown.get('count')}",
            )
        except Exception as exc:  # noqa: BLE001
            ck.check("search --brand unknown invalid brand query", False, f"{type(exc).__name__}: {exc}")
    finally:
        con.close()
        shutil.rmtree(tmp_root, ignore_errors=True)


def _http_get(port: int, path: str, *, host: str, token: str | None = None) -> tuple[int, str]:
    conn = http.client.HTTPConnection("127.0.0.1", port, timeout=5)
    headers = {"Host": host}
    if token is not None:
        headers["X-OpenLaunch-Token"] = token
    try:
        conn.request("GET", path, headers=headers)
        resp = conn.getresponse()
        body = resp.read().decode("utf-8", errors="replace")
        return resp.status, body
    finally:
        conn.close()


def _free_loopback_port() -> int:
    with socket.socket(socket.AF_INET, socket.SOCK_STREAM) as sock:
        sock.bind(("127.0.0.1", 0))
        return int(sock.getsockname()[1])


def verify_wp19_web_unified_status(ck: Checker) -> None:
    """WP19 lane 4: Web GET /api/unified/status auth, Host and JSON contract."""
    ck.section("WP19 Web /api/unified/status regression")
    binary = _ensure_cli_binary(ck)
    ck.check("CLI binary for WP19 Web status regression", binary is not None, str(binary))
    if binary is None:
        return
    tmp_root = Path(tempfile.mkdtemp(
        prefix="openlaunch_wp19_web_",
        dir=_test_tmp_base(),
    ))
    tmp_data = tmp_root / "data"
    tmp_data.mkdir(parents=True)
    tmp_sessions = tmp_root / "sessions"
    tmp_sessions.mkdir()
    port = _free_loopback_port()
    origin_host = f"127.0.0.1:{port}"
    env = dict(os.environ)
    env["OPENLAUNCH_DATA_DIR"] = str(tmp_data)
    env["OPENLAUNCH_SESSION_DIR"] = str(tmp_sessions)
    proc: subprocess.Popen | None = None
    try:
        proc = subprocess.Popen(
            [
                str(binary), "web", origin_host,
                "--unified-db", str(DB_PATH),
            ],
            cwd=str(ROOT),
            env=env,
            text=True,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
        )
        ready = False
        deadline = time.monotonic() + 10.0
        while time.monotonic() < deadline:
            if proc.poll() is not None:
                break
            try:
                with socket.create_connection(("127.0.0.1", port), timeout=0.2):
                    ready = True
                break
            except OSError:
                time.sleep(0.05)
        if not ready:
            out = err = ""
            if proc.poll() is not None:
                out, err = proc.communicate(timeout=2)
            ck.check(
                "WP19 web server starts on loopback port",
                False,
                f"ready={ready} rc={proc.poll()} stdout={str(out)[:200]} stderr={str(err)[:300]}",
            )
            return
        ck.check("WP19 web server starts on loopback port", True, origin_host)

        # GET / must inject the per-launch token into the HTML.
        status, html = _http_get(port, "/", host=origin_host)
        match = re.search(r'AUTH_TOKEN\s*=\s*["\']([^"\']*)["\']', html)
        token = match.group(1) if match else ""
        ck.check(
            "GET / serves HTML with injected AUTH_TOKEN value",
            status == 200
            and bool(token)
            and token != "__OPENLAUNCH_TOKEN__"
            and len(token) >= 8,
            f"status={status} html_bytes={len(html)} token_len={len(token)}",
        )

        # Missing/wrong token -> 401.
        st_missing, body_missing = _http_get(port, "/api/unified/status", host=origin_host)
        ck.check(
            "GET /api/unified/status without token returns 401",
            st_missing == 401,
            f"status={st_missing} body={body_missing[:160]}",
        )
        st_wrong, body_wrong = _http_get(
            port, "/api/unified/status", host=origin_host, token="definitely-wrong-token"
        )
        ck.check(
            "GET /api/unified/status with wrong token returns 401",
            st_wrong == 401,
            f"status={st_wrong} body={body_wrong[:160]}",
        )
        # Non-loopback Host -> 403.
        st_host, body_host = _http_get(
            port, "/api/unified/status", host="evil.example:8080", token=token
        )
        ck.check(
            "GET /api/unified/status with non-loopback Host returns 403",
            st_host == 403,
            f"status={st_host} body={body_host[:160]}",
        )
        # Valid token + loopback Host -> 200 JSON contract.
        st_ok, body_ok = _http_get(
            port, "/api/unified/status", host=origin_host, token=token
        )
        payload: dict = {}
        try:
            payload = json.loads(body_ok) if body_ok else {}
        except Exception as exc:  # noqa: BLE001
            payload = {}
            parse_err = f"{type(exc).__name__}: {exc}"
        else:
            parse_err = ""
        ledger = payload.get("ledger") if isinstance(payload, dict) else None
        freshness = payload.get("freshness") if isinstance(payload, dict) else None
        ck.check(
            "GET /api/unified/status valid token returns 200 JSON contract",
            st_ok == 200
            and not parse_err
            and payload.get("ok") is True
            and payload.get("vehicle_verified") is False
            and isinstance(ledger, dict)
            and int(ledger.get("total") or 0) > 0
            and isinstance(freshness, dict)
            and isinstance(freshness.get("stale"), bool)
            and "stale_data_warning" in payload,
            f"status={st_ok} parse_err={parse_err} body={body_ok[:400]}",
        )
    except Exception as exc:  # noqa: BLE001
        ck.check("WP19 web /api/unified/status test execution", False, f"{type(exc).__name__}: {exc}")
    finally:
        if proc is not None:
            try:
                if proc.poll() is None:
                    proc.terminate()
                try:
                    proc.wait(timeout=3)
                except subprocess.TimeoutExpired:
                    proc.kill()
                    proc.wait(timeout=3)
            except Exception:  # noqa: BLE001
                pass
            for stream in (proc.stdout, proc.stderr):
                try:
                    if stream is not None:
                        stream.close()
                except Exception:  # noqa: BLE001
                    pass
        shutil.rmtree(tmp_root, ignore_errors=True)


def verify_live_new_dataset_regression(ck: Checker) -> None:
    """End-to-end: new folder -> Rust check_data_freshness catches it ->
    sync_data.py --index-dataset auto-sniffs into SQLite -> search finds it."""
    ck.section("WP18-B live new-dataset freshness -> auto-sniff -> search regression")
    binary = _ensure_cli_binary(ck)
    ck.check("CLI binary for live regression", binary is not None, str(binary))
    if binary is None:
        return
    tmp_root = Path(tempfile.mkdtemp(prefix="openlaunch_wp18b_live_", dir=_test_tmp_base()))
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
    # Fiat EDC16C39 manual (110 DTCs; WP20 backfill moves matching blank-TR
    # rows from oem_manual to generic_sae_tr_backfill without losing rows).
    n_edc_total = scalar(
        con,
        "SELECT COUNT(*) FROM dtcs WHERE brand='fiat' AND scope='edc16c39'",
    )
    n_edc_oem = scalar(
        con,
        "SELECT COUNT(*) FROM dtcs WHERE brand='fiat' AND scope='edc16c39' AND confidence='oem_manual'",
    )
    n_edc_backfill = scalar(
        con,
        "SELECT COUNT(*) FROM dtcs WHERE brand='fiat' AND scope='edc16c39' "
        "AND confidence='generic_sae_tr_backfill' "
        "AND length(trim(COALESCE(description_tr,''))) > 0",
    )
    ck.check(
        "Fiat EDC16C39 manual DTCs indexed (110 total; oem_manual + generic_sae_tr_backfill)",
        n_edc_total == 110
        and n_edc_oem > 0
        and n_edc_backfill > 0
        and n_edc_oem + n_edc_backfill == n_edc_total,
        f"total={n_edc_total} oem_manual={n_edc_oem} backfill={n_edc_backfill}",
    )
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
           WHERE kind='fiat_uds_pid' AND identifier='2218E4' AND brand='alfaromeo' LIMIT 1"""
    ).fetchone()
    ck.check(
        "Alfa Romeo 29-bit UDS PID 2218E4 (DPF) indexed with formula/unit",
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


WP21_EXTRACT_KINDS = {
    "x290_body_can_frame": 36,
    "x290_obd_mode01_pid": 32,
    "volvo_ddd_module": 7,
    "volvo_ddd_sensor_did": 41,
    "volvo_can_frame": 7,
    "bmw_vehicle_series_ecu": 12485,
    "bmw_opendiag_chassis": 124,
    "bmw_opendiag_module": 50,
    "bmw_idrive7_runtime_ecu": 38,
    "bmw_ccpage_error_ecu": 65,
    "esco_ev_obd_ecu": 4,
    "esco_ev_obd_did": 65,
    "esco_ev_obd_discovered_did": 22,
    "esco_ev_obd_live_pid": 6,
    "bmw_bimmerjson_param": 432,
    "dbc_message": 35,
    "vag_eup_mode22_pid": 51,
    "bmw_node_e90_tool32_id": 407,
    "bmw_node_module_diag_id": 67,
    "bmw_ibus_message": 2871,
}

WP21_TAG_EXPECTATIONS = {
    "stellantis/x290-body-can": ("INTEGRATED", "wp21_ext_mined.py"),
    "global/volvo-ddd": ("INTEGRATED", "wp21_ext_mined.py"),
    "global/volvo-can": ("INTEGRATED", "wp21_ext_mined.py"),
    "bmw/refs": ("INTEGRATED", "wp21_ext_mined.py"),
    "stellantis/esco-ev-obd-scanner": ("INTEGRATED", "wp21_ext_mined.py"),
    "bmw/bimmer-json": ("INTEGRATED", "wp21_ext_mined.py"),
    "test_tools/uds_emulators": ("INTEGRATED", "wp21_ext_mined.py"),
    "vag/vw-eup-obd-can-logs": ("INTEGRATED", "wp21_ext_mined.py"),
    "bmw/node-bmw-ref": ("INTEGRATED", "wp21_ext_mined.py"),
    "ford/van-hack-transit": ("EXTERNAL_TOOL", "0 CAN"),
    "ev/byd-dolphin-hacking": ("EXTERNAL_TOOL", "feature ID"),
    "mercedes/7226ctrl": ("EXTERNAL_TOOL", "560"),
    "toyota/gon7187-techstream": ("EXTERNAL_TOOL", "148.465"),
}


def verify_wp21_ext_mined(con: sqlite3.Connection, ck: Checker) -> None:
    """WP21 extracted legacy EXTERNAL_TOOL/NO_USABLE_DATA corpora."""
    ck.section("WP21 extracted EXTERNAL_TOOL/mislabeled corpora")
    kind_tables = (
        ("dids_pids", "x290_obd_mode01_pid"),
        ("dids_pids", "volvo_ddd_sensor_did"),
        ("dids_pids", "esco_ev_obd_did"),
        ("dids_pids", "esco_ev_obd_discovered_did"),
        ("dids_pids", "esco_ev_obd_live_pid"),
        ("dids_pids", "bmw_bimmerjson_param"),
        ("dids_pids", "vag_eup_mode22_pid"),
        ("ecus", "volvo_ddd_module"),
        ("ecus", "bmw_vehicle_series_ecu"),
        ("ecus", "bmw_opendiag_chassis"),
        ("ecus", "bmw_opendiag_module"),
        ("ecus", "bmw_idrive7_runtime_ecu"),
        ("ecus", "bmw_ccpage_error_ecu"),
        ("ecus", "esco_ev_obd_ecu"),
        ("ecus", "bmw_node_module_diag_id"),
        ("can_messages", "x290_body_can_frame"),
        ("can_messages", "volvo_can_frame"),
        ("can_messages", "dbc_message"),
        ("can_messages", "bmw_node_e90_tool32_id"),
        ("can_messages", "bmw_ibus_message"),
    )
    for table, kind in kind_tables:
        where = "kind=?" if kind != "dbc_message" else "kind=? AND scope LIKE 'ecubus_dbc:%'"
        params: tuple = (kind,) if kind != "dbc_message" else (kind,)
        n = int(scalar(con, f"SELECT COUNT(*) FROM {table} WHERE {where}", params) or 0)
        want = WP21_EXTRACT_KINDS[kind]
        ck.check(
            f"WP21 {table} {kind} rows == {want}",
            n == want,
            f"rows={n}",
        )

    # Spot checks: real frame/signal/DID/formula values, not placeholders.
    row = con.execute(
        "SELECT license, fields_json, content FROM can_messages "
        "WHERE kind='x290_body_can_frame' AND identifier='0X04214001'"
    ).fetchone()
    ok = False
    if row:
        try:
            fields = json.loads(row[1])
            ok = (
                row[0] == "CC-BY-4.0"
                and len(fields.get("signals") or []) >= 3
                and "Coolant temperature" in (row[2] or "")
                and any("b3" in s.get("bytes", "") and "40" in s.get("scaling", "") for s in fields.get("signals") or [])
            )
        except Exception:
            ok = False
    ck.check(
        "WP21 X290 frame 0X04214001 carries coolant/rpm/load signals (CC-BY-4.0)",
        ok,
        f"row={row[1][:120] if row else None}",
    )
    row = con.execute(
        "SELECT name, description, formula FROM dids_pids "
        "WHERE kind='x290_obd_mode01_pid' AND identifier='0X7A'"
    ).fetchone()
    ck.check(
        "WP21 X290 OBD PID 0x7A (DPF differential pressure) present with scaling note",
        bool(row and "DPF" in (row[0] or "") and "kPa" in str(row[1] or row[2] or "")),
        f"row={row}",
    )
    row = con.execute(
        "SELECT formula, header FROM dids_pids "
        "WHERE kind='volvo_ddd_sensor_did' AND identifier='ECM:A6:10:B8:01'"
    ).fetchone()
    ck.check(
        "WP21 Volvo DDD coolant DID A6 10 B8 01 with 0.75/48 scaling formula",
        bool(row and "0.75" in (row[0] or "") and "48" in (row[0] or "") and row[1] == "0X01200021"),
        f"row={row}",
    )
    row = con.execute(
        "SELECT fields_json FROM can_messages "
        "WHERE kind='volvo_can_frame' AND identifier='0X03003028'"
    ).fetchone()
    ok = False
    if row:
        try:
            fields = json.loads(row[0])
            ok = bool(fields.get("firmware_expressions")) and "gear" in json.dumps(fields).lower()
        except Exception:
            ok = False
    ck.check(
        "WP21 Volvo CAN frame 0X03003028 gearbox has firmware expressions + doc text",
        ok,
        f"row={row[0][:120] if row else None}",
    )
    n_series = int(scalar(
        con,
        "SELECT COUNT(*) FROM ecus WHERE kind='bmw_vehicle_series_ecu' "
        "AND keys LIKE '%\"series\":\"G20\"%' AND platform='G20'",
    ) or 0)
    n_zwg = int(scalar(
        con,
        "SELECT COUNT(*) FROM ecus WHERE kind='bmw_opendiag_module' AND name='ZGW'",
    ) or 0)
    ck.check(
        "WP21 BMW VehicleSeries has G20 diagnostic-address rows and opendiag ZGW module",
        n_series > 0 and n_zwg >= 1,
        f"g20_rows={n_series} zgw_rows={n_zwg}",
    )
    row = con.execute(
        "SELECT name, formula, header FROM dids_pids "
        "WHERE kind='esco_ev_obd_did' AND identifier='ECM:0XDD01'"
    ).fetchone()
    ck.check(
        "WP21 Esco Volvo V70 2008 ECM odometer DID 0xDD01 present",
        bool(row and "Odometer" in (row[0] or "") and row[1] == "[B4:B7]" and row[2] == "0X7E0"),
        f"row={row}",
    )
    n_req = int(scalar(
        con,
        "SELECT COUNT(DISTINCT source || '|' || json_extract(extra, '$.telegram_hex')) "
        "FROM dids_pids WHERE kind='bmw_bimmerjson_param'",
    ) or 0)
    ck.check(
        "WP21 BimmerJson 432 parameters span 90 distinct telegram requests",
        n_req == 90,
        f"requests={n_req}",
    )
    sig_total = 0
    for (fj,) in con.execute(
        "SELECT fields_json FROM can_messages WHERE kind='dbc_message' "
        "AND scope LIKE 'ecubus_dbc:%'"
    ):
        try:
            sig_total += len(json.loads(fj).get("signals") or [])
        except Exception:
            pass
    ck.check(
        "WP21 EcuBus-Pro 3 extra DBCs carry 249 signals across 35 messages",
        sig_total == 249,
        f"signals={sig_total}",
    )
    n_dbc_src = int(scalar(
        con,
        "SELECT COUNT(DISTINCT source) FROM can_messages WHERE kind='dbc_message' "
        "AND source LIKE 'data/test_tools/uds_emulators/%'",
    ) or 0)
    ck.check(
        "WP21 EcuBus-Pro DBC rows come from exactly 3 sources (Model3CAN duplicate skipped)",
        n_dbc_src == 3,
        f"sources={n_dbc_src}",
    )
    row = con.execute(
        "SELECT fields_json FROM can_messages "
        "WHERE kind='bmw_ibus_message' AND source LIKE '%fmt-bus-lib-clean.csv' "
        "AND content LIKE '%Read identity Data=\"00\"%' LIMIT 1"
    ).fetchone()
    ck.check(
        "WP21 BMW I-Bus fmt-bus-lib-clean parses src/dst/payload/description",
        bool(row and json.loads(row[0]).get("source_bytes") == "00 00"),
        f"row={row[0][:160] if row else None}",
    )
    # Every WP21 row has non-empty provenance/license and vehicle_verified=0
    bad = 0
    for table, kind in kind_tables:
        where = "kind=?" if kind != "dbc_message" else "kind=? AND scope LIKE 'ecubus_dbc:%'"
        params: tuple = (kind,) if kind != "dbc_message" else (kind,)
        bad += int(scalar(
            con,
            f"SELECT COUNT(*) FROM {table} WHERE {where} AND ("
            "source IS NULL OR trim(source)='' OR license IS NULL OR trim(license)='' "
            "OR confidence IS NULL OR vehicle_verified <> 0)",
            params,
        ) or 0)
    ck.check(
        "WP21 extracted rows keep source/license/confidence and vehicle_verified=0",
        bad == 0,
        f"violations={bad}",
    )


def verify_wp21_data_tags(con: sqlite3.Connection, ck: Checker) -> None:
    ck.section("WP21 data_tags + dataset_ledger expectations")
    try:
        raw = json.loads((ROOT / "tools" / "data_tags.json").read_text(encoding="utf-8"))
        tags = raw.get("tags") or {}
    except Exception as exc:  # noqa: BLE001
        ck.check("WP21 data_tags.json parses", False, str(exc))
        return
    for key, (tag, token) in WP21_TAG_EXPECTATIONS.items():
        e = tags.get(key) or {}
        reason = str(e.get("reason") or "")
        ck.check(
            f"WP21 data_tags {key} = {tag} ({token})",
            e.get("tag") == tag and token in reason and e.get("updated_by") == "wp21-ext-mined",
            f"tag={e.get('tag')!r} updated_by={e.get('updated_by')!r} reason={reason[:120]!r}",
        )
    for key in WP21_TAG_EXPECTATIONS:
        status = None
        try:
            row = con.execute(
                "SELECT status, sqlite_rows, ingestor FROM dataset_ledger WHERE dataset=?",
                (key,),
            ).fetchone()
            if row:
                status = row[0]
        except sqlite3.Error:
            pass
        want = "IN_SQLITE" if WP21_TAG_EXPECTATIONS[key][0] == "INTEGRATED" else "EXTERNAL_TOOL"
        ck.check(
            f"WP21 dataset_ledger {key} = {want}",
            status == want,
            f"status={status}",
        )


WP22B_KIND_COUNTS = {
    ("dids_pids", "wp22_mb_w906_did"): 50,
    ("dids_pids", "wp22_mb_w212_did"): 365,
    ("dids_pids", "wp22_mb_w447_lin_pid"): 8,
    ("dids_pids", "wp22_mb_nomad_w906_did"): 6,
    ("dids_pids", "wp22_mb_smart_profile_pid"): 5,
    ("ecus", "wp22_mb_w906_ecu"): 18,
    ("can_messages", "wp22_mb_w907_dbc_message"): 6,
    ("proxi_coding", "wp22_vag_coding_guide"): 2958,
    ("proxi_coding", "vag_pr_code"): 14275,
    ("proxi_coding", "mk60ec1_decoder_byte"): 20,
    ("manuals", "wp22_audi_q3_ads_hexmap"): 6,
    ("dids_pids", "wp22_opel_obdb_did"): 286,
    ("dids_pids", "wp22_opel_obdb_signal"): 1114,
    ("dids_pids", "wp22_gm_1a_did"): 50,
    ("proxi_coding", "proxi_community_byte"): 22,
    ("can_messages", "wp22_gmlan_header"): 217,
    ("can_messages", "wp22_opel_ehu32_mscan"): 12,
    ("can_messages", "wp22_opel_corsa_d_swc"): 1,
    ("can_messages", "wp22_opel_astra_h_opc_can"): 2,
    ("manuals", "wp22_ludem_alfa_doc"): 26,
    ("manuals", "wp22_opel_astra_j_ref"): 1,
    ("proxi_coding", "ford_asbuilt_address"): 2046,
    ("dids_pids", "wp22_ev_obd_pid"): 157,
    ("dids_pids", "wp22_prius_mode01_pid"): 86,
    ("dids_pids", "wp22_nissan_consult_register"): 19,
    ("dids_pids", "wp22_nissan_consult_command"): 8,
    ("can_messages", "wp22_nissan_consult_can"): 9,
    ("manuals", "wp22_nissan_juke_f15_doc"): 1,
}

WP22B_TAG_EXPECTATIONS = {
    "mercedes/wp22_deep_hunt": ("wp22_mb_vag.py", "365 DID"),
    "vag/wp22_deep_hunt": ("wp22_mb_vag.py", "14.275 PR-kodu"),
    "gm/wp22_deep_hunt": ("wp22_fiat_opel.py", "286 DID"),
    "stellantis/wp22_deep_hunt": ("wp22_fiat_opel.py", "22 PROXI"),
    "ford/wp22_deep_hunt": ("wp22_ford_ren_toy.py", "2.046"),
    "renault/wp22_deep_hunt": ("wp22_ford_ren_toy.py", "19 Iternio"),
    "toyota/wp22_deep_hunt": ("wp22_ford_ren_toy.py", "51 DTC"),
    "nissan/wp22_deep_hunt": ("wp22_ford_ren_toy.py", "cansult"),
}


def verify_wp22b(con: sqlite3.Connection, ck: Checker) -> None:
    """WP22-B deep-hunt ingestion: Mercedes/VAG, GM/Opel/Stellantis, Ford/Renault/Toyota/Nissan."""
    ck.section("WP22-B deep-hunt ingestion & file_ledger coverage")
    for (table, kind), want in WP22B_KIND_COUNTS.items():
        # WP24-B later contributes the same generic kinds (Fiat Tipo PROXI bytes,
        # Ford As-Built addresses); scope these to WP22 files for the WP22-B check.
        if (table, kind) in {
            ("proxi_coding", "proxi_community_byte"),
            ("proxi_coding", "ford_asbuilt_address"),
        }:
            extra_sql = (
                " AND identifier GLOB '7[0-9A-F][0-9A-F]-[0-9A-F][0-9A-F]-[0-9A-F][0-9A-F]'"
                if kind == "ford_asbuilt_address"
                else ""
            )
            n = int(scalar(
                con,
                f"SELECT COUNT(*) FROM {table} WHERE kind=? "
                "AND source LIKE 'data/%/wp22_deep_hunt/%'" + extra_sql,
                (kind,),
            ) or 0)
        else:
            n = int(scalar(con, f"SELECT COUNT(*) FROM {table} WHERE kind=?", (kind,)) or 0)
        ck.check(f"WP22-B {table} {kind} rows == {want}", n == want, f"rows={n}")

    # W212 group breakdown (365 request entries preserved across FAST/SLOW/LIVE).
    for scope, want in (
        ("w212_diesel_fast", 2),
        ("w212_diesel_slow", 14),
        ("w212_diesel_live", 349),
    ):
        n = int(scalar(
            con,
            "SELECT COUNT(*) FROM dids_pids WHERE kind='wp22_mb_w212_did' AND scope=?",
            (scope,),
        ) or 0)
        ck.check(f"WP22-B W212 {scope} rows == {want}", n == want, f"rows={n}")
    ck.check(
        "WP22-B W906 50 documented OM651 DIDs (>=47 target) include 5017",
        int(scalar(
            con,
            "SELECT COUNT(*) FROM dids_pids WHERE kind='wp22_mb_w906_did' "
            "AND brand='mercedes' AND scope='w906_om651'",
        ) or 0) >= 47
        and int(scalar(
            con,
            "SELECT COUNT(*) FROM dids_pids WHERE kind='wp22_mb_w906_did' "
            "AND identifier='5017' AND formula LIKE '%[B4:B5]/4%'",
        ) or 0) == 1,
    )
    row = con.execute(
        "SELECT header, ecu, scope FROM dids_pids WHERE kind='wp22_mb_w212_did' "
        "AND identifier='6014' AND scope LIKE 'w212_diesel_%' LIMIT 1"
    ).fetchone()
    ck.check(
        "WP22-B W212 AdBlue DID 6014 present on 7EC",
        bool(row and (row[1] or "").upper() == "7EC"),
        f"row={row}",
    )
    # W907 DBC 6 messages / 12 signals inside fields_json (signals list).
    dbc_signals = 0
    for (fj,) in con.execute(
        "SELECT fields_json FROM can_messages WHERE kind='wp22_mb_w907_dbc_message'"
    ):
        try:
            parsed = json.loads(fj)
            if isinstance(parsed, list):
                dbc_signals += len(parsed)
            elif isinstance(parsed, dict):
                dbc_signals += len(parsed.get("signals") or [])
        except Exception:
            pass
    ck.check("WP22-B W907 DBC carries 12 signals across 6 messages", dbc_signals == 12, f"signals={dbc_signals}")

    # VAG / fault / PR-code samples.
    n_vag_faults = int(scalar(
        con,
        "SELECT COUNT(*) FROM dtcs WHERE brand='vag' AND scope LIKE 'vag_coding_net:%'",
    ) or 0)
    ck.check("WP22-B VAG fault-code rows == 2075", n_vag_faults == 2075, f"rows={n_vag_faults}")
    row = con.execute(
        "SELECT extra FROM dtcs WHERE code='P0010' AND brand='vag' "
        "AND scope LIKE 'vag_coding_net:%' LIMIT 1"
    ).fetchone()
    ck.check(
        "WP22-B VAG fault-code cross-map P0010 <-> 5-digit 16394",
        bool(row and "16394" in (row[0] or "")),
        f"row={row[0][:120] if row else None}",
    )
    ck.check(
        "WP22-B VAG coding guide scopes 2327 + 631",
        int(scalar(
            con,
            "SELECT COUNT(*) FROM proxi_coding WHERE kind='wp22_vag_coding_guide' "
            "AND scope='vag-coding-net'",
        ) or 0) == 2327
        and int(scalar(
            con,
            "SELECT COUNT(*) FROM proxi_coding WHERE kind='wp22_vag_coding_guide' "
            "AND scope='vag-extras-hu'",
        ) or 0) == 631,
    )
    ck.check(
        "WP22-B PR-code sample 5AE (Velour floor covering) present",
        int(scalar(
            con,
            "SELECT COUNT(*) FROM proxi_coding WHERE kind='vag_pr_code' "
            "AND identifier='5AE' AND feature LIKE '%Velour%'",
        ) or 0) >= 1,
    )

    # Opel / Vauxhall / Stellantis samples.
    row = con.execute(
        "SELECT name, header, scope FROM dids_pids WHERE kind='wp22_opel_obdb_signal' "
        "AND identifier='22D402:CORSA_VSS' LIMIT 1"
    ).fetchone()
    ck.check(
        "WP22-B Opel OBDb Corsa signal 22D402 vehicle speed present",
        bool(row and "Vehicle speed" in (row[0] or "") and (row[1] or "") == "6A2" and row[2] == "corsa"),
        f"row={row}",
    )
    row = con.execute(
        "SELECT name, header, formula FROM dids_pids WHERE kind='wp22_gm_1a_did' "
        "AND brand='opel' AND identifier='1A90' LIMIT 1"
    ).fetchone()
    ck.check(
        "WP22-B GM/Opel 0x1A VIN DID 1A90 present",
        bool(row and "Vehicle identification" in (row[0] or "") and (row[1] or "") == "1A"),
        f"row={row}",
    )
    for brand, want in (("alfaromeo", 12), ("fiat", 10)):
        n = int(scalar(
            con,
            "SELECT COUNT(*) FROM proxi_coding WHERE kind='proxi_community_byte' AND brand=? "
            "AND source LIKE 'data/%/wp22_deep_hunt/%'",
            (brand,),
        ) or 0)
        ck.check(f"WP22-B PROXI community {brand} rows == {want}", n == want, f"rows={n}")
    row = con.execute(
        "SELECT feature, byte_index FROM proxi_coding WHERE kind='proxi_community_byte' "
        "AND brand='alfaromeo' AND byte_index=88 "
        "AND source LIKE 'data/%/wp22_deep_hunt/%' LIMIT 1"
    ).fetchone()
    ck.check(
        "WP22-B Alfa PROXI byte 88 DNA/Race mode present",
        bool(row and "DNA" in (row[0] or "")),
        f"row={row}",
    )

    # Ford FORScan As-Built + EV OBD PIDs + Toyota Prius + Nissan cansult.
    ck.check(
        "WP22-B Ford As-Built rows include 2,046 unique 7xx + expanded 6xx-xx-xx addresses (WP29 ^[67] fix)",
        int(scalar(
            con,
            "SELECT COUNT(DISTINCT identifier) FROM proxi_coding "
            "WHERE kind='ford_asbuilt_address' AND source LIKE 'data/%/wp22_deep_hunt/%' "
            "AND identifier GLOB '7[0-9A-F][0-9A-F]-[0-9A-F][0-9A-F]-[0-9A-F][0-9A-F]'",
        ) or 0) == 2046
        and int(scalar(
            con,
            "SELECT COUNT(*) FROM proxi_coding WHERE kind='ford_asbuilt_address' "
            "AND source LIKE 'data/%/wp22_deep_hunt/%' "
            "AND identifier NOT GLOB '[67][0-9A-F][0-9A-F]-[0-9A-F][0-9A-F]-[0-9A-F][0-9A-F]'",
        ) or 0) == 0
        and int(scalar(
            con,
            "SELECT COUNT(*) FROM proxi_coding WHERE kind='ford_asbuilt_address' "
            "AND source LIKE 'data/%/wp22_deep_hunt/%' AND identifier GLOB '6[0-9A-F][0-9A-F]-[0-9A-F][0-9A-F]-[0-9A-F][0-9A-F]'",
        ) or 0) > 0
        and int(scalar(
            con,
            "SELECT COUNT(*) FROM proxi_coding WHERE kind='ford_asbuilt_address' "
            "AND source LIKE 'data/%/wp22_deep_hunt/%' AND identifier='720-07-02'",
        ) or 0) == 1,
    )
    row = con.execute(
        "SELECT formula FROM dids_pids WHERE kind='wp22_ev_obd_pid' "
        "AND scope='renault/zoe' AND identifier='222002' LIMIT 1"
    ).fetchone()
    ck.check(
        "WP22-B Iternio Renault Zoe SOC 222002 formula indexed",
        bool(row and "0.02" in (row[0] or "")),
        f"row={row}",
    )
    row = con.execute(
        "SELECT title FROM dtcs WHERE code='P0A80' AND brand='toyota' "
        "AND scope='prius_zvw30' LIMIT 1"
    ).fetchone()
    ck.check(
        "WP22-B Prius DTC P0A80 present (51 DTCs total)",
        bool(row and "hybrid battery" in (row[0] or "").lower())
        and int(scalar(
            con, "SELECT COUNT(*) FROM dtcs WHERE brand='toyota' AND scope='prius_zvw30'"
        ) or 0) == 51,
        f"row={row}",
    )
    row = con.execute(
        "SELECT name FROM dids_pids WHERE kind='wp22_prius_mode01_pid' "
        "AND identifier='010C' LIMIT 1"
    ).fetchone()
    ck.check("WP22-B Prius Mode 01 PID 010C (RPM) present", bool(row and row[0]), f"row={row}")
    ck.check(
        "WP22-B Nissan cansult 0x668 frame + Juke honest PDF-index doc",
        int(scalar(
            con,
            "SELECT COUNT(*) FROM can_messages WHERE kind='wp22_nissan_consult_can' "
            "AND identifier='668'",
        ) or 0) == 1
        and int(scalar(
            con,
            "SELECT COUNT(*) FROM manuals WHERE kind='wp22_nissan_juke_f15_doc' "
            "AND content LIKE '%LAN.pdf%'",
        ) or 0) == 1,
    )

    # Provenance + vehicle_verified=0 on every WP22-B kind row.
    bad = 0
    for table, kind in WP22B_KIND_COUNTS:
        bad += int(scalar(
            con,
            f"SELECT COUNT(*) FROM {table} WHERE kind=? AND ("
            "source IS NULL OR trim(source)='' OR license IS NULL OR trim(license)='' "
            "OR confidence IS NULL OR vehicle_verified <> 0)",
            (kind,),
        ) or 0)
    ck.check("WP22-B rows keep source/license/confidence and vehicle_verified=0", bad == 0, f"violations={bad}")

    # file_ledger must mark WP22 structured sources INGESTED with rows > 0.
    wp22_files = (
        "data/mercedes/wp22_deep_hunt/wican-w906/sprinter_w906_om651.json",
        "data/mercedes/wp22_deep_hunt/sprinter-w907-2024/sprinter_w907_2024.dbc",
        "data/mercedes/wp22_deep_hunt/wican-smart-profiles/smart_eq.json",
        "data/vag/wp22_deep_hunt/vag-coding-net/coding_guides_skoda_seat_cupra_audi.json",
        "data/vag/wp22_deep_hunt/vag-coding-net/fault_codes.json",
        "data/gm/wp22_deep_hunt/OBDb-VauxhallOpel-Corsa/signalsets/v3/default.json",
        "data/stellantis/wp22_deep_hunt/proxi_community_map_wp22.json",
        "data/ford/wp22_deep_hunt/forscan_spreadsheets/fiesta_st_forscan.xlsx",
        "data/renault/wp22_deep_hunt/ev-obd-pids/renault/zoe.json",
    )
    missing_ingested = []
    for rel in wp22_files:
        row = con.execute(
            "SELECT status, sqlite_rows FROM file_ledger WHERE rel_path=?", (rel,)
        ).fetchone()
        if not row or row[0] != "INGESTED" or int(row[1] or 0) <= 0:
            missing_ingested.append((rel, row))
    ck.check(
        "WP22-B structured source files are INGESTED with sqlite_rows > 0 in file_ledger",
        not missing_ingested,
        f"bad={missing_ingested[:4]}",
    )

    # data_tags.json WP22 entries.
    try:
        tags = json.loads((ROOT / "tools" / "data_tags.json").read_text(encoding="utf-8")).get("tags", {})
    except Exception:
        tags = {}
    tag_bad = []
    for key, tokens in WP22B_TAG_EXPECTATIONS.items():
        entry = tags.get(key) or {}
        reason = str(entry.get("reason") or "")
        if (
            entry.get("tag") != "INTEGRATED"
            or entry.get("updated_by") != "wp22b-integration"
            or any(tok not in reason for tok in tokens)
        ):
            tag_bad.append((key, entry.get("tag"), entry.get("updated_by")))
    ck.check(
        "WP22-B data_tags.json 8 deep-hunt datasets INTEGRATED with ingestor evidence",
        not tag_bad,
        f"bad={tag_bad}",
    )


WP23_WP24_DTC_SCOPE_COUNTS = {
    "chrysler_sci_obd1": 232,
    "captur_bms_etech_1_2kwh": 51,
    "betsy_generic_obd": 9415,
    "hybrid_inf": 71,
    "udt_dtc_gaz-mikas": 156,
    "udt_dtc_honda-moto": 21,
    "udt_dtc_kawasaki": 29,
    "udt_dtc_ru-kwp": 84,
    "udt_dtc_ru-r83": 4,
    "udt_dtc_sae": 1032,
    "udt_dtc_sae_p2": 926,
    "udt_dtc_sae_ubc": 739,
    "udt_dtc_vag": 23,
    "gm_opel_p1xxx": 122,
    "ford_obd2_smart_gauge": 704,
    "bmw_dde_fault_codes": 105,
}

WP23_WP24_KIND_COUNTS = {
    "dids_pids": {
        "alfa_uds22_read": 71,
        "dq250_constant": 26,
        "dq250_tcu_conv_map": 98,
        "dq250_tcu_table": 216,
        "fiat_fiorino_read_command": 20,
        "vag_bap_asg_request": 210,
        "vag_bap_function": 2234,
        "vag_mqb_did_candidate": 40,
        "vag_mqb_torque_pid": 2,
        "spring_field": 16119,
        "wp23_renault_ze40_isotp_field": 360,
        "wp23_renault_ze50_bms_mode": 10,
        "wp23_byd_private_did": 3,
        "wp23_honda_fl5_signal": 111,
        "wp23_mazda3_torque_pid": 51,
        "wp23_mg_torque_pid": 372,
        "simos18_xdf_constant": 28,
        "simos18_xdf_table": 753,
        "wp24_audi_etron_gt_did": 40,
        "wp24_skoda_ea288_uds_did": 26,
        "wp24_vag_ecu_re_a2l_map": 69,
        "wp24_vag_ecu_re_cal_object": 971,
        "wp24_ampera_becm_pid": 6,
        "wp24_astra_h_gmw3110_dpid": 16,
        "wp24_corsa_e_ecmp_pid": 47,
        "wp24_fiat_edc17c69_dpf_pid": 7,
        "renault_sid305_data": 1166,
        "renault_sid305_request": 819,
        "wp24_dacia_lodgy_k9k_torque_pid": 26,
        "wp24_nissan_xlsx_isotp": 86,
        "wp24_obdb_v3_command": 301,
        "wp24_obdb_v3_signal": 376,
        "wp24_qashqai_k9k_mode01_pid": 18,
        "wp24_renault_k9k_torque_pid": 255,
        "wp24_wican_pid": 170,
        "telltale_ev_signal": 157,
        "wp24_bmw_dde_dpf_reading": 46,
        "wp24_bmw_dme_opf_petrol_did": 44,
        "wp24_bmw_hsfz_did": 21,
        "wp24_hkmc_crdi_dpf_param": 21,
        "wp24_hkmc_crdi_dpf_request": 5,
        "wp24_hkmc_nx4_dpf_cmd": 10,
        "wp24_mb_om642_dashboard_pid": 4,
        "wp24_mb_om642_kwp_record": 1,
        "wp24_mb_om642_standard_pid": 17,
    },
    "routines": {
        "kwp1281_formula": 182,
        "gds4all_actuationtest": 24779,
        "gds4all_addfunction": 7923,
    },
    "proxi_coding": {
        "psa_nac_zone": 1538,
    },
    "ecus": {
        "wp23_udt_ecu_def": 1,
        "wp23_udt_scan_address": 72,
        "bosch_ecu_pinout": 110,
        "telltale_ev_profile": 221,
    },
    "seedkey_refs": {
        "wp24_mb_edc16cp31_seedkey_ref": 1,
    },
    "can_messages": {
        "ducato_x250_wican_message": 7,
        "ducato_x250_wican_signal": 17,
        "giulia_can_message": 26,
        "giulia_can_signal": 29,
        "jeep_ods_can_id": 182,
        "xlsx_can_matrix_message": 135,
        "xlsx_can_matrix_signal": 877,
        "xlsx_kmatrix_message": 239,
        "xlsx_kmatrix_signal": 2222,
        "wp23_citroen_ami_can_frame": 59,
        "wp23_citroen_ami_dbc": 12,
        "wp23_haldex_canid_macro": 329,
        "wp23_opel_ampera_bms_dbc": 39,
        "wp23_opel_ampera_bms_trace_frame": 3,
        "wp23_opel_ampera_charger_dbc": 2,
        "wp23_opel_corsa_d_stereo_frame": 4,
        "wp23_opel_gmlan_can_id": 58,
        "wp23_opel_insignia_lin_frame": 4,
        "wp23_peugeot_207_dbc": 4,
        "wp23_psa_autowp_can_message": 2,
        "wp23_psa_dbc": 74,
        "wp23_renault_battery_can_id": 45,
        "wp23_renault_twizy_can_frame": 26,
        "wp23_renault_ze40_battery_can": 27,
        "wp23_renault_ze40_dbc": 3,
        "wp23_renault_ze40_free_frame": 76,
        "wp23_renault_ze50_can_frame": 152,
        "wp23_stellantis_ecmp_can_id": 65,
        "wp23_dbc_message": 280,
        "wp23_tss2_can_id": 26,
        "wp24_vag_ecu_re_can": 660,
        "wp24_zafira_lscan_dbc": 88,
        "wp24_infiniti_g37_dbc": 22,
        "wp24_lexus_canbus_md": 30,
        "wp24_mazda3_2g_xlsx_can": 53,
        "wp24_mazda_kcd": 223,
        "wp24_nissan_xlsx_can": 196,
        "wp24_dbc": 1216,
    },
    "manuals": {
        "oem_manual_pdf": 5,
        "oem_ssp_pdf": 13,
        "oem_xlsx_pinout": 2,
        "reference_doc": 4,
        "wp23_renault_oem_manual_pdf": 1,
        "protocol_doc": 1,
        "wp23_udt_repair_hint": 68,
        "audi_mlb_evo_lin_ref": 5,
        "bosch_ecu_pinout": 110,
        "bosch_ecu_pinout_index": 1,
        "vag_ecu_re_csv": 9212,
        "vag_ssp_modern_pdf": 29,
        "vag_tcu_unpacker_ref": 19,
        "wp24_ford_document": 2,
        "wp24_ovms_toyota_ev_ref": 12,
        "wp24_qashqai_readme_ref": 1,
        "telltale_uds_dtc_vector": 28,
        "wp24_bmw_reference": 3,
        "wp24_mb_om642_edc16cp31_ref": 2,
    },
}

WP23_WP24_TAG_EXPECTATIONS = {
    "gm/wp23_deep_hunt": ("wp23_opel_ren_psa.py", "441 satır"),
    "honda/wp23_deep_hunt": ("wp23_asian_rising.py", "127 satır"),
    "hyundai/wp23_deep_hunt": ("wp23_asian_rising.py", "3.184 satır"),
    "renault/wp23_deep_hunt": ("wp23_opel_ren_psa.py", "751 satır"),
    "rising/wp23_deep_hunt": ("wp23_asian_rising.py", "427 satır"),
    "stellantis/wp23_deep_hunt": ("wp23_vag_fiat.py + wp23_opel_ren_psa.py", "7.481 satır"),
    "toyota/wp23_deep_hunt": ("wp23_asian_rising.py", "9.747 satır"),
    "vag/wp23_deep_hunt": ("wp23_vag_fiat.py", "10.844 satır"),
    "bmw/wp24_deep_hunt": ("wp24_rising_hkmc_bmw_mb.py", "804 satır"),
    "ford/wp24_deep_hunt": ("wp24_toy_ford_ren.py", "3.995 satır"),
    "gm/wp24_deep_hunt": ("wp24_fiat_opel.py", "279 satır"),
    "hyundai/wp24_deep_hunt": ("wp24_rising_hkmc_bmw_mb.py", "133 satır"),
    "mercedes/wp24_deep_hunt": ("wp24_rising_hkmc_bmw_mb.py", "54 satır"),
    "nissan/wp24_deep_hunt": ("wp24_toy_ford_ren.py", "334 satır"),
    "renault/wp24_deep_hunt": ("wp24_toy_ford_ren.py", "2.323 dids_pids"),
    "rising/wp24_deep_hunt": ("wp24_rising_hkmc_bmw_mb.py", "911 satır"),
    "stellantis/wp24_deep_hunt": ("wp24_fiat_opel.py", "11 satır"),
    "toyota/wp24_deep_hunt": ("wp24_toy_ford_ren.py", "323 satır"),
    "vag/wp24_deep_hunt": ("wp24_vag.py", "12.101 satır"),
    "hyundai/gds4all": ("wp23_asian_rising.py", "32.702"),
    "renault/canze-plus": ("wp23_opel_ren_psa.py", "16.119"),
}


def verify_wp23_wp24(con: sqlite3.Connection, ck: Checker) -> None:
    """WP23 + WP24-B ingestors: tp20/BYO artifacts are Rust-tested; data rows live here."""
    ck.section("WP23 + WP24-B deep-hunt ingestion, file_ledger & tags")
    for scope, want in WP23_WP24_DTC_SCOPE_COUNTS.items():
        n = int(scalar(con, "SELECT COUNT(*) FROM dtcs WHERE scope=?", (scope,)) or 0)
        ck.check(f"WP23/24 dtcs scope {scope} rows == {want}", n == want, f"rows={n}")
    for table, kind_map in WP23_WP24_KIND_COUNTS.items():
        for kind, want in kind_map.items():
            n = int(scalar(con, f"SELECT COUNT(*) FROM {table} WHERE kind=?", (kind,)) or 0)
            ck.check(f"WP23/24 {table} {kind} rows == {want}", n == want, f"rows={n}")

    # Generic kinds shared with legacy loaders: assert total + scoped contributions.
    n_dbc_msg = int(scalar(con, "SELECT COUNT(*) FROM can_messages WHERE kind='dbc_message'") or 0)
    n_dbc_sig = int(scalar(con, "SELECT COUNT(*) FROM can_messages WHERE kind='dbc_signal'") or 0)
    n_dbc_msg_wp25_hunt = int(scalar(
        con,
        "SELECT COUNT(*) FROM can_messages WHERE kind='dbc_message' "
        "AND source LIKE 'data/global/wp25_deep_hunt/%'",
    ) or 0)
    # WP25 parallel hunter corpus leaves 15 auto-sniffed DBC messages
    # (Ldalvik__HondaCAN finished.dbc 7 + wip.dbc 8) in the global Auto-Sniffer;
    # the WP23-BAN contribution itself stays 27,567 + 15 = 27,582.
    ck.check(
        "WP23 WP23-BAN DBC messages/signals contributed 1,420 + 8,064 "
        "(totals 27,582 / 8,650 incl. 15 WP25-hunt auto-sniff DBC messages)",
        n_dbc_msg == 27582 and n_dbc_sig == 8650 and n_dbc_msg_wp25_hunt == 15,
        f"dbc_message={n_dbc_msg} dbc_signal={n_dbc_sig} wp25_hunt={n_dbc_msg_wp25_hunt}",
    )
    n_proxi = int(scalar(con, "SELECT COUNT(*) FROM proxi_coding WHERE kind='proxi_community_byte'") or 0)
    n_tipo = int(scalar(
        con,
        "SELECT COUNT(*) FROM proxi_coding WHERE kind='proxi_community_byte' "
        "AND identifier='COMMUNITY_FIAT_BYTE_60' AND byte_index=60 "
        "AND source='data/stellantis/wp24_deep_hunt/proxi_tipo356_wp24.json'",
    ) or 0)
    ck.check(
        "WP24 Tipo 356 adds 4 PROXI bytes to shared kind (22 + 4 = 26)",
        n_proxi == 26 and n_tipo == 1,
        f"total={n_proxi} byte60={n_tipo}",
    )
    n_ford_total = int(scalar(
        con, "SELECT COUNT(*) FROM proxi_coding WHERE kind='ford_asbuilt_address'"
    ) or 0)
    n_ford_wp24_net = int(scalar(
        con,
        "SELECT COUNT(*) FROM proxi_coding WHERE kind='ford_asbuilt_address' "
        "AND source LIKE 'data/%/wp24_deep_hunt/%'",
    ) or 0)
    n_ford_wp24_src = int(scalar(
        con,
        "SELECT COUNT(*) FROM proxi_coding WHERE kind='ford_asbuilt_address' "
        "AND sources LIKE '%/wp24_deep_hunt/%'",
    ) or 0)
    ck.check(
        "WP24 FORScan adds >=933 net-new As-Built addresses (6xx expanded total >=2,979; merged rows reference WP24)",
        n_ford_total >= 2979 and n_ford_wp24_net >= 933 and n_ford_wp24_src >= 2512,
        f"total={n_ford_total} net_new={n_ford_wp24_net} merged_wp24={n_ford_wp24_src}",
    )

    # Representative content samples across all 7 new ingestors.
    row = con.execute(
        "SELECT name, scope FROM dids_pids WHERE kind='wp23_honda_fl5_signal' "
        "AND identifier='0X2610:AC_REQUEST:32'"
    ).fetchone()
    ck.check(
        "WP23 Honda FL5 signal 0X2610:AC_REQUEST:32 present",
        bool(row and row[0] == "A/C request" and row[1] == "civic_fl5_signals"),
        f"row={row}",
    )
    ck.check(
        "WP23 GDS4ALL 9001.xml contributes actuation routines (read-only metadata)",
        int(scalar(
            con,
            "SELECT COUNT(*) FROM routines WHERE kind='gds4all_actuationtest' "
            "AND source='data/hyundai/gds4all/decrypted_xef/9001.xml'",
        ) or 0) > 0,
    )
    row = con.execute(
        "SELECT brand, title FROM dtcs WHERE code='P1B00-16' AND scope='captur_bms_etech_1_2kwh'"
    ).fetchone()
    ck.check(
        "WP23 Renault E-Tech DTC P1B00-16 present with brand renault",
        bool(row and row[0] == "renault" and "voltage" in (row[1] or "").lower()),
        f"row={row}",
    )
    row = con.execute(
        "SELECT brand, title FROM dtcs WHERE code='P1031' AND scope='gm_opel_p1xxx'"
    ).fetchone()
    ck.check(
        "WP24 Opel P1031 DTC present with brand opel",
        bool(row and row[0] == "opel" and "O2" in (row[1] or "")),
        f"row={row}",
    )
    ck.check(
        "WP24 Corsa-e 22D402 PID + Audi e-tron GT 22028C DID + Renault SID305 request/data",
        int(scalar(
            con, "SELECT COUNT(*) FROM dids_pids WHERE kind='wp24_corsa_e_ecmp_pid' AND identifier='22D402'"
        ) or 0) == 1
        and int(scalar(
            con, "SELECT COUNT(*) FROM dids_pids WHERE kind='wp24_audi_etron_gt_did' AND identifier='22028C'"
        ) or 0) == 1
        and int(scalar(
            con,
            "SELECT COUNT(*) FROM dids_pids WHERE kind='renault_sid305_request' "
            "AND scope='renault_k9k_sid305_ddt2000'",
        ) or 0) == 819,
    )
    ck.check(
        "WP23/24 vehicle_verified=0 and provenance complete on every row from new datasets",
        int(scalar(
            con,
            "SELECT COUNT(*) FROM dtcs WHERE (source LIKE 'data/%/wp23_deep_hunt/%' "
            "OR source LIKE 'data/%/wp24_deep_hunt/%' OR source LIKE 'data/hyundai/gds4all/decrypted_xef/%') "
            "AND (vehicle_verified <> 0 OR trim(source)='' OR trim(license)='' OR trim(confidence)='')",
        ) or 0) == 0,
    )

    # file_ledger: new structured sources are INGESTED with rows; zero-row GDS4ALL XML is accounted.
    new_files = (
        "data/vag/wp23_deep_hunt/vag-bap-re/data/asg_requests_mib2.json",
        "data/renault/wp23_deep_hunt/renault-etech-1.2kwh-pack/data/captur_bms_dtcs.csv",
        "data/hyundai/gds4all/decrypted_xef/9001.xml",
        "data/vag/wp24_deep_hunt/vag-ecu-re/ecus/al551/analysis/can_descriptors.csv",
        "data/stellantis/wp24_deep_hunt/proxi_tipo356_wp24.json",
        "data/ford/wp24_deep_hunt/forscan_spreadsheets/bronco_6g_community.xlsx",
        "data/rising/wp24_deep_hunt/telltale-ev-catalog/powertrain_battery_catalog.json",
    )
    bad_new_files = []
    for rel in new_files:
        row = con.execute(
            "SELECT status, sqlite_rows FROM file_ledger WHERE rel_path=?", (rel,)
        ).fetchone()
        if not row or row[0] != "INGESTED" or int(row[1] or 0) <= 0:
            bad_new_files.append((rel, row))
    ck.check(
        "WP23/24 representative sources are INGESTED with sqlite_rows > 0 in file_ledger",
        not bad_new_files,
        f"bad={bad_new_files[:4]}",
    )
    zero_row = con.execute(
        "SELECT status, reason, sqlite_rows FROM file_ledger "
        "WHERE rel_path='data/hyundai/gds4all/decrypted_xef/6001.xml'"
    ).fetchone()
    ck.check(
        "WP29 GDS4ALL formerly zero-row SystemTree XML is now INGESTED with rows",
        bool(zero_row and zero_row[0] == "INGESTED" and int(zero_row[2] if len(zero_row) > 2 else 0) > 0),
        f"row={zero_row}",
    )

    # data_tags.json + dataset_ledger for the 19 WP23/WP24 datasets (+2 shared datasets).
    try:
        tags = json.loads((ROOT / "tools" / "data_tags.json").read_text(encoding="utf-8")).get("tags", {})
    except Exception:
        tags = {}
    tag_bad = []
    ledger_bad = []
    for key, tokens in WP23_WP24_TAG_EXPECTATIONS.items():
        entry = tags.get(key) or {}
        reason = str(entry.get("reason") or "")
        if (
            entry.get("tag") != "INTEGRATED"
            or entry.get("updated_by") != "wp23-wp24-integration"
            or any(tok not in reason for tok in tokens)
        ):
            tag_bad.append((key, entry.get("tag"), entry.get("updated_by")))
        ln = con.execute(
            "SELECT status, sqlite_rows FROM dataset_ledger WHERE dataset=?", (key,)
        ).fetchone()
        if not ln or ln[0] != "IN_SQLITE" or int(ln[1] or 0) <= 0:
            ledger_bad.append((key, ln))
    ck.check(
        "WP23/24 data_tags.json 19 deep-hunt + 2 shared datasets INTEGRATED with ingestor evidence",
        not tag_bad,
        f"bad={tag_bad[:4]}",
    )
    ck.check(
        "WP23/24 dataset_ledger IN_SQLITE with sqlite_rows > 0",
        not ledger_bad,
        f"bad={ledger_bad[:4]}",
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


WP20_TR_BRAND_GROUPS = (
    ("vag", ("volkswagen", "audi", "skoda", "seat", "cupra", "porsche")),
    ("fiat", ("fiat", "alfaromeo", "alfa", "lancia", "stellantis")),
    ("opel", ("opel", "gm", "vauxhall")),
    ("renault", ("renault", "dacia")),
    # `renault` is the group keyword (expands to renault+dacia); the member
    # brand `dacia` and all other single brands filter exact-brand only.
    ("dacia", ("dacia",)),
    ("ford", ("ford",)),
    ("toyota", ("toyota",)),
    ("hyundai", ("hyundai",)),
    ("mercedes", ("mercedes", "mb")),
    ("bmw", ("bmw",)),
    ("honda", ("honda",)),
)

# Raw stored brand spellings that the Rust unified brand filter normalizes into
# a canonical group brand (see crates/openlaunch-core/src/unified_db.rs
# BRAND_ALIASES). Candidate code selection avoids codes also stored under an
# out-of-group alias so the exact-brand group assertions stay unambiguous.
_WP20_STORED_BRAND_ALIASES = (
    "vag", "vw", "vws",
    "mb", "merc", "mercedesbenz", "mercedes-benz", "mercedes benz",
    "alfa", "alfa-romeo", "alfa_romeo", "alfa romeo",
    "vauxhall", "chevy", "chevrolet",
    "land rover", "land-rover", "land_rover",
)


def _wp20_pick_brand_code(con: sqlite3.Connection, allowed: set[str]) -> str:
    """Pick a representative DTC code for a brand group from the live DB.

    Prefers codes carrying Turkish `description_tr` inside the allowed group,
    shared by multiple group brands, and present under out-of-group brands
    (so the brand filter has something real to exclude). Falls back to the
    canonical builtin P0301 when the group has no Turkish-described rows.
    """
    allowed_list = sorted(allowed)
    alias_outside = [a for a in _WP20_STORED_BRAND_ALIASES if a not in allowed]
    params: dict[str, str] = {f"b{i}": b for i, b in enumerate(allowed_list)}
    brand_ph = ",".join(f":b{i}" for i in range(len(allowed_list)))
    alias_clause = ""
    if alias_outside:
        params.update({f"a{i}": a for i, a in enumerate(alias_outside)})
        alias_ph = ",".join(f":a{i}" for i in range(len(alias_outside)))
        alias_clause = (
            "AND NOT EXISTS (SELECT 1 FROM dtcs a WHERE a.code = d.code "
            f"AND lower(a.brand) IN ({alias_ph}))"
        )
    try:
        rows = con.execute(
            f"""
            SELECT d.code, COUNT(DISTINCT d.brand) AS group_brands,
                   (SELECT COUNT(DISTINCT o.brand) FROM dtcs o
                    WHERE o.code = d.code AND lower(o.brand) NOT IN ({brand_ph})) AS outside_brands
            FROM dtcs d
            WHERE lower(d.brand) IN ({brand_ph})
              AND length(trim(COALESCE(d.description_tr, ''))) > 0
              AND d.code IS NOT NULL AND d.code <> ''
              AND d.code GLOB '[A-Z0-9]*' AND d.code NOT GLOB '*[^A-Z0-9]*'
              {alias_clause}
            GROUP BY d.code
            ORDER BY group_brands DESC, outside_brands DESC, d.code ASC
            LIMIT 80
            """,
            params,
        ).fetchall()
    except sqlite3.Error:
        return "P0301"
    qmark_ph = ",".join("?" for _ in allowed_list)
    for row in rows:
        code = row[0]
        tr_rows = con.execute(
            f"SELECT description_tr FROM dtcs WHERE code = ? "
            f"AND lower(brand) IN ({qmark_ph}) "
            "AND length(trim(COALESCE(description_tr, ''))) > 0 ORDER BY brand",
            (code, *allowed_list),
        ).fetchall()
        if any(_looks_turkish(r[0] or "") for r in tr_rows):
            return str(code)
    if rows:
        return str(rows[0][0])
    return "P0301"


def verify_wp20_tr_brand_smoke(ck: Checker) -> None:
    """WP20: end-to-end CLI + Web regression for all 11 Turkey brands.

    Covers `search --brand`, Turkish `dtc-code`, `data-status`, and the Web
    `/api/unified/search` + `/api/unified/status` endpoints. Every record is
    asserted `vehicle_verified: false`; database access is read-only.
    """
    ck.section("WP20 Turkey 11-brand CLI + Web smoke regression")
    binary = _ensure_cli_binary(ck)
    ck.check("WP20 CLI binary available for 11-brand smoke", binary is not None, str(binary))
    if binary is None:
        return
    tmp_root = Path(tempfile.mkdtemp(
        prefix="openlaunch_wp20_smoke_",
        dir=_test_tmp_base(),
    ))
    tmp_data = tmp_root / "data"
    tmp_data.mkdir(parents=True)
    tmp_sessions = tmp_root / "sessions"
    tmp_sessions.mkdir()
    proc: subprocess.Popen | None = None
    try:
        con = sqlite3.connect(f"file:{DB_PATH}?mode=ro", uri=True)
        try:
            picked: dict[str, tuple[str, set[str]]] = {}
            for alias, allowed_tuple in WP20_TR_BRAND_GROUPS:
                allowed = set(allowed_tuple)
                picked[alias] = (_wp20_pick_brand_code(con, allowed), allowed)
        finally:
            con.close()

        # 1) CLI search --kind dtc --brand <X> for all 11 brands.
        for alias, (code, allowed) in picked.items():
            try:
                res = _run_cli_json(
                    binary,
                    [
                        "search", code, "--kind", "dtc",
                        "--brand", alias, "--limit", "10",
                        "--unified-db", str(DB_PATH),
                    ],
                    tmp_data,
                )
                results = res.get("results") if isinstance(res, dict) else None
                results = results if isinstance(results, list) else []
                brands = {
                    str(r.get("brand") or "").strip().lower()
                    for r in results if isinstance(r, dict)
                }
                required = ("kind", "identifier", "brand", "confidence")
                fields_ok = all(
                    isinstance(r, dict) and all(k in r for k in required)
                    for r in results
                )
                all_unverified = all(
                    isinstance(r, dict) and r.get("vehicle_verified") is False
                    for r in results
                )
                dedup_keys = [
                    (
                        r.get("kind"), r.get("identifier"),
                        r.get("brand"), r.get("source"),
                    )
                    for r in results if isinstance(r, dict)
                ]
                dedup_ok = len(dedup_keys) == len(set(dedup_keys))
                cond = (
                    bool(results)
                    and res.get("command") == "search"
                    and res.get("count") == len(results)
                    and brands <= allowed
                    and all_unverified
                    and dedup_ok
                    and fields_ok
                    and "stale_data_warning" in res
                    and isinstance(res.get("freshness"), dict)
                )
                ck.check(
                    f"WP20 CLI search {code} --brand {alias} returns only group brands and safe fields",
                    cond,
                    f"count={res.get('count')} brands={sorted(brands)} allowed={sorted(allowed)} "
                    f"vehicle_verified_false={all_unverified} dedup={dedup_ok} fields={fields_ok} "
                    f"freshness_dict={isinstance(res.get('freshness'), dict)} "
                    f"stale_key={'stale_data_warning' in res}",
                )
            except Exception as exc:  # noqa: BLE001
                ck.check(
                    f"WP20 CLI search --brand {alias} execution",
                    False,
                    f"{type(exc).__name__}: {exc}",
                )

        # Unknown brand must not fall back to unfiltered results.
        try:
            unknown = _run_cli_json(
                binary,
                [
                    "search", "P0100", "--kind", "dtc",
                    "--brand", "wp20_unknown_brand_xyz", "--limit", "10",
                    "--unified-db", str(DB_PATH),
                ],
                tmp_data,
            )
            ck.check(
                "WP20 CLI search --brand wp20_unknown_brand_xyz returns 0 results",
                unknown.get("count") == 0 and not (unknown.get("results") or []),
                f"count={unknown.get('count')} results={len(unknown.get('results') or [])}",
            )
        except Exception as exc:  # noqa: BLE001
            ck.check(
                "WP20 CLI search unknown brand execution",
                False,
                f"{type(exc).__name__}: {exc}",
            )

        # 2) Turkish dtc-code for every group's representative code.
        for alias, (code, allowed) in picked.items():
            try:
                payload = _run_cli_json(
                    binary,
                    ["dtc-code", code, "--unified-db", str(DB_PATH)],
                    tmp_data,
                )
                desc = payload.get("description") if isinstance(payload.get("description"), str) else ""
                desc_tr = payload.get("description_tr") if isinstance(payload.get("description_tr"), str) else ""
                unified = payload.get("unified")
                unified_safe = unified is None or (
                    isinstance(unified, dict)
                    and unified.get("vehicle_verified") is False
                    and isinstance(unified.get("matches"), list)
                    and all(
                        isinstance(m, dict) and m.get("vehicle_verified") is False
                        for m in unified.get("matches") or []
                    )
                )
                contract_ok = (
                    payload.get("command") == "dtc-code"
                    and payload.get("code") == code.upper()
                    and payload.get("known") is True
                    and bool(desc.strip())
                    and bool(desc_tr.strip())
                    and _looks_turkish(desc_tr)
                    and payload.get("vehicle_verified") is False
                    and unified_safe
                    and "stale_data_warning" in payload
                )
                ck.check(
                    f"WP20 CLI dtc-code {code} --brand {alias} returns TR description and safe contract",
                    contract_ok,
                    f"code={payload.get('code')} known={payload.get('known')} "
                    f"desc={bool(desc.strip())} desc_tr={bool(desc_tr.strip())} "
                    f"turkish={_looks_turkish(desc_tr)} "
                    f"unified={type(unified).__name__} "
                    f"stale_key={'stale_data_warning' in payload}",
                )
                matches = unified.get("matches") if isinstance(unified, dict) else None
                matches = matches if isinstance(matches, list) else []
                group_tr = [
                    m for m in matches
                    if isinstance(m, dict)
                    and str(m.get("brand") or "").strip().lower() in allowed
                    and bool(str(m.get("description_tr") or "").strip())
                ]
                ck.check(
                    f"WP20 CLI dtc-code {code} --brand {alias} unified.matches has group TR description",
                    isinstance(unified, dict) and bool(group_tr),
                    f"matches={len(matches)} group_tr={[(m.get('brand'), str(m.get('description_tr') or '')[:32]) for m in group_tr[:3]]}",
                )
            except Exception as exc:  # noqa: BLE001
                ck.check(
                    f"WP20 CLI dtc-code --brand {alias} execution",
                    False,
                    f"{type(exc).__name__}: {exc}",
                )

        # 3) data-status ledger/freshness contract.
        try:
            ds = _run_cli_json(
                binary,
                ["data-status", "--unified-db", str(DB_PATH)],
                tmp_data,
            )
            ledger = ds.get("ledger") if isinstance(ds, dict) else None
            freshness = ds.get("freshness") if isinstance(ds, dict) else None
            status_ok = (
                isinstance(ds, dict)
                and ds.get("command") == "data-status"
                and ds.get("vehicle_verified") is False
                and isinstance(ledger, dict)
                and int(ledger.get("total") or 0) > 0
                and int(ledger.get("in_sqlite") or 0) > 0
                and int(ledger.get("unlinked_data") or 0) == 0
                and ledger.get("all_reconciled") is True
                and isinstance(freshness, dict)
                and isinstance(freshness.get("stale"), bool)
                and "stale_data_warning" in ds
            )
            ck.check(
                "WP20 CLI data-status ledger reconciled and freshness contract",
                status_ok,
                f"ledger_total={ledger.get('total') if isinstance(ledger, dict) else None} "
                f"in_sqlite={ledger.get('in_sqlite') if isinstance(ledger, dict) else None} "
                f"unlinked={ledger.get('unlinked_data') if isinstance(ledger, dict) else None} "
                f"all_reconciled={ledger.get('all_reconciled') if isinstance(ledger, dict) else None} "
                f"stale={freshness.get('stale') if isinstance(freshness, dict) else None} "
                f"missing={len(freshness.get('missing_datasets') or []) if isinstance(freshness, dict) else None}",
            )
        except Exception as exc:  # noqa: BLE001
            ck.check(
                "WP20 CLI data-status execution",
                False,
                f"{type(exc).__name__}: {exc}",
            )

        # 4) Web end-to-end: token, search per brand, status.
        port = _free_loopback_port()
        origin_host = f"127.0.0.1:{port}"
        env = dict(os.environ)
        env["OPENLAUNCH_DATA_DIR"] = str(tmp_data)
        env["OPENLAUNCH_SESSION_DIR"] = str(tmp_sessions)
        try:
            proc = subprocess.Popen(
                [
                    str(binary), "web", origin_host,
                    "--unified-db", str(DB_PATH),
                ],
                cwd=str(ROOT),
                env=env,
                text=True,
                stdout=subprocess.PIPE,
                stderr=subprocess.PIPE,
            )
            ready = False
            deadline = time.monotonic() + 10.0
            while time.monotonic() < deadline:
                if proc.poll() is not None:
                    break
                try:
                    with socket.create_connection(("127.0.0.1", port), timeout=0.2):
                        ready = True
                    break
                except OSError:
                    time.sleep(0.05)
            if not ready:
                out = err = ""
                if proc.poll() is not None:
                    out, err = proc.communicate(timeout=2)
                ck.check(
                    "WP20 web server starts on loopback port",
                    False,
                    f"ready={ready} rc={proc.poll()} stdout={str(out)[:200]} stderr={str(err)[:300]}",
                )
                return
            ck.check("WP20 web server starts on loopback port", True, origin_host)

            st_root, html = _http_get(port, "/", host=origin_host)
            match = re.search(r'AUTH_TOKEN\s*=\s*["\']([^"\']*)["\']', html)
            token = match.group(1) if match else ""
            ck.check(
                "WP20 web GET / injects per-launch AUTH_TOKEN",
                st_root == 200
                and bool(token)
                and token != "__OPENLAUNCH_TOKEN__"
                and len(token) >= 8,
                f"status={st_root} html_bytes={len(html)} token_len={len(token)}",
            )

            for alias, (code, allowed) in picked.items():
                try:
                    st, body = _http_get(
                        port,
                        f"/api/unified/search?q={code}&brand={alias}&kind=dtc&limit=10",
                        host=origin_host,
                        token=token,
                    )
                    payload = json.loads(body) if body else {}
                    results = payload.get("results") if isinstance(payload, dict) else None
                    results = results if isinstance(results, list) else []
                    brands = {
                        str(r.get("brand") or "").strip().lower()
                        for r in results if isinstance(r, dict)
                    }
                    all_unverified = all(
                        isinstance(r, dict) and r.get("vehicle_verified") is False
                        for r in results
                    )
                    description_tr_keys = all(
                        isinstance(r, dict) and "description_tr" in r
                        for r in results
                    )
                    web_ok = (
                        st == 200
                        and isinstance(payload, dict)
                        and payload.get("ok") is True
                        and payload.get("vehicle_verified") is False
                        and payload.get("count") == len(results)
                        and 0 < len(results) <= 10
                        and brands <= allowed
                        and all_unverified
                        and description_tr_keys
                        and "stale_data_warning" in payload
                    )
                    ck.check(
                        f"WP20 Web /api/unified/search {code} brand={alias} returns group brands and TR field",
                        web_ok,
                        f"status={st} count={payload.get('count') if isinstance(payload, dict) else None} "
                        f"brands={sorted(brands)} allowed={sorted(allowed)} "
                        f"vehicle_verified_false={all_unverified} "
                        f"description_tr_key={description_tr_keys} "
                        f"stale_key={'stale_data_warning' in payload if isinstance(payload, dict) else False}",
                    )
                except Exception as exc:  # noqa: BLE001
                    ck.check(
                        f"WP20 Web /api/unified/search brand={alias} execution",
                        False,
                        f"{type(exc).__name__}: {exc}",
                    )

            try:
                st_status, body_status = _http_get(
                    port, "/api/unified/status", host=origin_host, token=token
                )
                status_payload = json.loads(body_status) if body_status else {}
                ledger = status_payload.get("ledger") if isinstance(status_payload, dict) else None
                freshness = status_payload.get("freshness") if isinstance(status_payload, dict) else None
                status_ok = (
                    st_status == 200
                    and isinstance(status_payload, dict)
                    and status_payload.get("ok") is True
                    and status_payload.get("vehicle_verified") is False
                    and isinstance(ledger, dict)
                    and isinstance(freshness, dict)
                    and isinstance(status_payload.get("stats"), dict)
                    and "stale_data_warning" in status_payload
                )
                ck.check(
                    "WP20 Web /api/unified/status returns ledger, freshness and stats",
                    status_ok,
                    f"status={st_status} ledger={isinstance(ledger, dict)} "
                    f"freshness={isinstance(freshness, dict)} "
                    f"stats={isinstance(status_payload.get('stats'), dict) if isinstance(status_payload, dict) else False}",
                )
            except Exception as exc:  # noqa: BLE001
                ck.check(
                    "WP20 Web /api/unified/status execution",
                    False,
                    f"{type(exc).__name__}: {exc}",
                )
        except Exception as exc:  # noqa: BLE001
            ck.check(
                "WP20 web smoke test execution",
                False,
                f"{type(exc).__name__}: {exc}",
            )
    finally:
        if proc is not None:
            try:
                if proc.poll() is None:
                    proc.terminate()
                try:
                    proc.wait(timeout=3)
                except subprocess.TimeoutExpired:
                    proc.kill()
                    proc.wait(timeout=3)
            except Exception:  # noqa: BLE001
                pass
            for stream in (proc.stdout, proc.stderr):
                try:
                    if stream is not None:
                        stream.close()
                except Exception:  # noqa: BLE001
                    pass
        shutil.rmtree(tmp_root, ignore_errors=True)



def verify_wp25_ecu_topology(con: sqlite3.Connection, ck: Checker) -> None:
    """WP25 DB-driven ECU topology table: real TX/RX maps for 14 brand families."""
    ck.section("WP25 ECU topology (ecu_topology)")
    if not table_exists(con, "ecu_topology"):
        ck.check("WP25 ecu_topology table exists", False, "missing table")
        return
    required = {
        "brand",
        "ecu_name",
        "protocol",
        "tx_id",
        "rx_id",
        "addressing",
        "bus",
        "source",
        "license",
        "confidence",
        "vehicle_verified",
    }
    cols = table_columns(con, "ecu_topology")
    ck.check(
        "WP25 ecu_topology has required columns",
        required <= cols,
        f"missing={sorted(required - cols)}",
    )
    total = int(scalar(con, "SELECT COUNT(*) FROM ecu_topology") or 0)
    ck.check("WP25 ecu_topology rows >= 220", total >= 220, f"rows={total}")
    bad_vv = int(scalar(
        con, "SELECT COUNT(*) FROM ecu_topology WHERE vehicle_verified IS NULL OR vehicle_verified <> 0"
    ) or 0)
    ck.check("WP25 ecu_topology every row vehicle_verified == 0", bad_vv == 0, f"violations={bad_vv}")
    allowed_conf = ",".join(f"'{c}'" for c in sorted(ALLOWED_CONFIDENCE))
    bad_prov = int(scalar(
        con,
        "SELECT COUNT(*) FROM ecu_topology WHERE source IS NULL OR trim(source)='' "
        "OR license IS NULL OR trim(license)='' OR confidence IS NULL "
        f"OR confidence NOT IN ({allowed_conf})",
    ) or 0)
    ck.check("WP25 ecu_topology provenance/license/confidence non-empty", bad_prov == 0, f"violations={bad_prov}")
    bad_addr = int(scalar(
        con,
        "SELECT COUNT(*) FROM ecu_topology WHERE addressing NOT IN ('11bit','29bit','bmw_ext') "
        "OR (addressing='11bit' AND (tx_id < 0 OR tx_id > 2047 OR rx_id < 0 OR rx_id > 2047)) "
        "OR (addressing IN ('29bit','bmw_ext') AND (tx_id < 0 OR tx_id > 536870911 OR rx_id < 0 OR rx_id > 536870911))",
    ) or 0)
    ck.check("WP25 ecu_topology addressing/ID ranges valid", bad_addr == 0, f"violations={bad_addr}")

    brand_min = {
        "volkswagen": 90,
        "ford": 20,
        "fiat": 7,
        "alfaromeo": 7,
        "jeep": 7,
        "psa": 9,
        "opel": 10,
        "renault": 7,
        "mercedes": 21,
        "hyundai": 13,
        "kia": 6,
        "bmw": 7,
        "toyota": 5,
        "honda": 5,
        "nissan": 5,
    }
    counts = {
        brand: int(scalar(con, "SELECT COUNT(*) FROM ecu_topology WHERE brand=?", (brand,)) or 0)
        for brand in brand_min
    }
    for brand, minimum in brand_min.items():
        ck.check(
            f"WP25 ecu_topology brand {brand} >= {minimum}",
            counts[brand] >= minimum,
            f"rows={counts[brand]}",
        )
    ck.check(
        "WP25 ecu_topology covers 11bit/29bit/bmw_ext",
        all(
            int(scalar(con, "SELECT COUNT(*) FROM ecu_topology WHERE addressing=?", (a,)) or 0) > 0
            for a in ("11bit", "29bit", "bmw_ext")
        ),
    )

    def has(brand: str, tx: int, rx: int, addressing: str | None = None) -> bool:
        if addressing is None:
            n = scalar(
                con,
                "SELECT COUNT(*) FROM ecu_topology WHERE brand=? AND tx_id=? AND rx_id=?",
                (brand, tx, rx),
            )
        else:
            n = scalar(
                con,
                "SELECT COUNT(*) FROM ecu_topology WHERE brand=? AND tx_id=? AND rx_id=? AND addressing=?",
                (brand, tx, rx, addressing),
            )
        return int(n or 0) > 0

    spot_checks = [
        ("VAG Gateway 0x710/0x77A", has("volkswagen", 0x710, 0x77A)),
        ("VAG ABS 0x713/0x77D", has("volkswagen", 0x713, 0x77D)),
        ("VAG BCM 0x70E/0x778", has("volkswagen", 0x70E, 0x778)),
        ("VAG Cluster 0x714/0x77E", has("volkswagen", 0x714, 0x77E)),
        ("VAG Airbag 0x715/0x77F", has("volkswagen", 0x715, 0x77F)),
        ("VAG Engine 0x7E0/0x7E8", has("volkswagen", 0x7E0, 0x7E8)),
        ("VAG DSG 0x7E1/0x7E9", has("volkswagen", 0x7E1, 0x7E9)),
        ("Fiat 29bit Engine 18DA10F1/18DAF110", has("fiat", 0x18DA10F1, 0x18DAF110, "29bit")),
        ("Fiat 29bit BCM 18DA40F1/18DAF140", has("fiat", 0x18DA40F1, 0x18DAF140, "29bit")),
        ("Alfa 29bit Engine 18DA10F1/18DAF110", has("alfaromeo", 0x18DA10F1, 0x18DAF110, "29bit")),
        ("Jeep 29bit TPMS 18DAC7F1/18DAF1C7", has("jeep", 0x18DAC7F1, 0x18DAF1C7, "29bit")),
        ("Ford PCM 0x7E0/0x7E8", has("ford", 0x7E0, 0x7E8)),
        ("Ford BCM 0x726/0x72E", has("ford", 0x726, 0x72E)),
        ("Ford IPC 0x720/0x728", has("ford", 0x720, 0x728)),
        ("Ford APIM 0x7D0/0x7D8", has("ford", 0x7D0, 0x7D8)),
        ("Ford RCM 0x737/0x73F", has("ford", 0x737, 0x73F)),
        ("PSA BSI 0x752/0x652", has("psa", 0x752, 0x652)),
        ("PSA ABS 0x6AD/0x68D", has("psa", 0x6AD, 0x68D)),
        ("PSA Engine 0x6A8/0x688", has("psa", 0x6A8, 0x688)),
        ("PSA BMS 0x6B4/0x694", has("psa", 0x6B4, 0x694)),
        ("Renault UCH 0x745/0x765", has("renault", 0x745, 0x765)),
        ("Renault ABS 0x740/0x760", has("renault", 0x740, 0x760)),
        ("Renault Cluster 0x743/0x763", has("renault", 0x743, 0x763)),
        ("Renault Airbag 0x752/0x772", has("renault", 0x752, 0x772)),
        ("MB W212 Engine 0x7E0/0x7E8", has("mercedes", 0x7E0, 0x7E8)),
        ("MB W212 AdBlue 0x7E4/0x7EC", has("mercedes", 0x7E4, 0x7EC)),
        ("Hyundai i20 ABS 0x7D1/0x7D9", has("hyundai", 0x7D1, 0x7D9)),
        ("Hyundai i20 Airbag 0x7D2/0x7DA", has("hyundai", 0x7D2, 0x7DA)),
        ("Hyundai i20 Cluster 0x7C6/0x7CE", has("hyundai", 0x7C6, 0x7CE)),
        ("Hyundai i20 BCM 0x770/0x778", has("hyundai", 0x770, 0x778)),
        ("BMW DME 0x6F1/0x612 bmw_ext", has("bmw", 0x6F1, 0x612, "bmw_ext")),
        ("BMW KOMBI 0x6F1/0x660 bmw_ext", has("bmw", 0x6F1, 0x660, "bmw_ext")),
        ("Toyota Engine 0x7E0/0x7E8", has("toyota", 0x7E0, 0x7E8)),
        ("Honda ABS 0x7B0/0x7B8", has("honda", 0x7B0, 0x7B8)),
        ("Opel Engine 0x7E0/0x7E8", has("opel", 0x7E0, 0x7E8)),
        ("Nissan Cluster 0x7C0/0x7C8", has("nissan", 0x7C0, 0x7C8)),
    ]
    for label, ok in spot_checks:
        ck.check(f"WP25 topology {label}", ok)

    # Source paths must be real local files (existing data/ corpora).
    missing_sources = [
        src
        for (src,) in con.execute("SELECT DISTINCT source FROM ecu_topology")
        if not src or not (ROOT / str(src)).exists()
    ]
    ck.check(
        "WP25 ecu_topology sources exist on disk",
        not missing_sources,
        f"missing={missing_sources[:5]}",
    )
    # WP25 ingestor selftest.
    proc = subprocess.run(
        [sys.executable, "-B", str(ROOT / "tools" / "ingestors" / "wp25_ecu_topology.py"), "--selftest"],
        cwd=ROOT,
        capture_output=True,
        text=True,
        timeout=60,
    )
    ck.check(
        "WP25 wp25_ecu_topology.py --selftest",
        proc.returncode == 0 and "selftest OK" in proc.stdout,
        (proc.stdout + proc.stderr).strip().splitlines()[-1] if (proc.stdout + proc.stderr).strip() else "no output",
    )


def verify_wp29_extraction(con: sqlite3.Connection, ck: Checker) -> None:
    """WP29 deterministic extraction/formula/topology proof assertions."""
    ck.section("WP29 local extraction, formulas, topology & ledger proof")
    obdb_total = scalar(con, "SELECT COUNT(*) FROM dids_pids WHERE kind='obdb_signal'")
    obdb_formula = scalar(
        con,
        "SELECT COUNT(*) FROM dids_pids WHERE kind='obdb_signal' AND COALESCE(TRIM(formula),'') != ''",
    )
    ck.check(
        "WP29 OBDb formula coverage > 80%",
        obdb_total > 0 and obdb_formula > obdb_total * 0.80,
        f"{obdb_formula}/{obdb_total}",
    )
    psa_total = scalar(
        con,
        "SELECT COUNT(*) FROM dids_pids WHERE kind IN ('psa_re_did','psa_re_lid','psa_re_ioctl')",
    )
    psa_formula = scalar(
        con,
        "SELECT COUNT(*) FROM dids_pids WHERE kind IN ('psa_re_did','psa_re_lid','psa_re_ioctl') "
        "AND COALESCE(TRIM(formula),'') != ''",
    )
    ck.check(
        "WP29 PSA-RE formula coverage > 25%",
        psa_total > 0 and psa_formula > psa_total * 0.25,
        f"{psa_formula}/{psa_total}",
    )
    cbf_total = scalar(
        con,
        "SELECT COUNT(*) FROM dids_pids WHERE kind IN ('mercedes_cbf_service','mercedes_cbf_did')",
    )
    cbf_formula = scalar(
        con,
        "SELECT COUNT(*) FROM dids_pids WHERE kind IN ('mercedes_cbf_service','mercedes_cbf_did') "
        "AND COALESCE(TRIM(formula),'') != ''",
    )
    ck.check(
        "WP29 Mercedes CBF formula coverage > 40%",
        cbf_total > 0 and cbf_formula > cbf_total * 0.40,
        f"{cbf_formula}/{cbf_total}",
    )
    honda_eq = scalar(
        con,
        "SELECT COUNT(*) FROM dids_pids WHERE source LIKE '%hondascan.db%' "
        "AND COALESCE(TRIM(formula),'') != '' AND formula NOT LIKE 'converter %'",
    )
    ck.check("WP29 Honda hondascan equations > 3,000", honda_eq > 3000, f"rows={honda_eq}")
    subaru_pids = scalar(
        con,
        "SELECT COUNT(*) FROM dids_pids WHERE kind='subaru_dit_logger_pid' OR scope='subaru_dit_logger'",
    )
    ck.check("WP29 Subaru DIT logger PIDs >= 500", subaru_pids >= 500, f"rows={subaru_pids}")
    topo = scalar(con, "SELECT COUNT(*) FROM ecu_topology")
    ck.check("WP29 ecu_topology >= 2,500 TX/RX pairs", topo >= 2500, f"rows={topo}")
    banned = scalar(
        con,
        "SELECT COUNT(*) FROM file_ledger WHERE status='QUARANTINED' AND "
        "(LOWER(COALESCE(reason,'')) LIKE '%not wired%' OR LOWER(COALESCE(reason,'')) LIKE '%deferred%')",
    )
    ck.check("WP29 0 QUARANTINED rows with not wired/deferred reason", banned == 0, f"rows={banned}")
    # Synthetic placeholder tags present where expected
    synth = scalar(con, "SELECT COUNT(*) FROM routines WHERE tier='synthetic_placeholder'")
    ck.check("WP29 synthetic placeholder routines tagged", synth > 0, f"rows={synth}")
    try:
        web_total = scalar(con, "SELECT COUNT(*) FROM web_url_ledger")
        ck.check("WP29 web_url_ledger populated", web_total >= 1323, f"rows={web_total}")
    except sqlite3.Error as exc:
        ck.check("WP29 web_url_ledger populated", False, str(exc))


def verify_wp33_integration(con: sqlite3.Connection, ck: Checker) -> None:
    """WP33 brand-label fixes + staged data ingestion regression checks."""
    ck.section("WP33 brand-label fixes + staged WP33 ingestion proof")
    # Brand fixes
    honda_mercedes = scalar(
        con,
        "SELECT COUNT(*) FROM seedkey_refs WHERE source='data/mercedes/wp19_deep_hunt/unlockecu/UnlockECU/db.json' "
        "AND provider='HondaAlgo1' AND brand='honda'",
    )
    honda_bad = scalar(
        con,
        "SELECT COUNT(*) FROM seedkey_refs WHERE source='data/mercedes/wp19_deep_hunt/unlockecu/UnlockECU/db.json' "
        "AND provider='HondaAlgo1' AND brand!='honda'",
    )
    ck.check(
        "WP33 UnlockECU HondaAlgo1 seedkey rows re-tagged mercedes->honda",
        honda_mercedes == 1895 and honda_bad == 0,
        f"honda={honda_mercedes} wrong={honda_bad}",
    )
    subaru_staged = scalar(
        con,
        "SELECT COUNT(*) FROM seedkey_refs WHERE source='data/staged/seedkey_and_routines/unlock-ecu/UnlockECU/db.json' "
        "AND provider='SubaruSecurityAccess2018CY1' AND brand='subaru'",
    )
    subaru_bad = scalar(
        con,
        "SELECT COUNT(*) FROM seedkey_refs WHERE provider='SubaruSecurityAccess2018CY1' AND brand NOT IN ('subaru')",
    )
    ck.check(
        "WP33 UnlockECU SubaruSecurityAccess2018CY1 rows branded subaru",
        subaru_staged == 43 and subaru_bad == 0,
        f"staged_subaru={subaru_staged} wrong={subaru_bad}",
    )
    psa_dtc = scalar(
        con,
        "SELECT COUNT(*) FROM dtcs WHERE source='data/stellantis/psa-re-parsed/dtc/fiat.json' AND brand='fiat'",
    )
    peugeot_dtc = scalar(
        con,
        "SELECT COUNT(*) FROM dtcs WHERE source='data/stellantis/psa-re-parsed/dtc/peugeot.json' AND brand='peugeot'",
    )
    citroen_dtc = scalar(
        con,
        "SELECT COUNT(*) FROM dtcs WHERE source='data/stellantis/psa-re-parsed/dtc/citroen.json' AND brand='citroen'",
    )
    ds_dtc = scalar(
        con,
        "SELECT COUNT(*) FROM dtcs WHERE source='data/stellantis/psa-re-parsed/dtc/ds.json' AND brand='ds'",
    )
    ck.check(
        "WP33 PSA-RE per-brand DTC JSONs correctly branded (fiat/peugeot/citroen/ds)",
        psa_dtc == 1955 and peugeot_dtc == 5778 and citroen_dtc == 5778 and ds_dtc == 5778,
        f"fiat={psa_dtc} peugeot={peugeot_dtc} citroen={citroen_dtc} ds={ds_dtc}",
    )
    aee_dtc = scalar(
        con,
        "SELECT COUNT(*) FROM dtcs WHERE source='data/stellantis/psa-re-parsed/dtc/mazda.json'",
    )
    mazda_ford = scalar(
        con,
        "SELECT COUNT(*) FROM dtcs WHERE source='data/ford/dtc/mazda.json' AND brand='mazda'",
    )
    ck.check(
        "WP33 ford/dtc/mazda.json DTCs branded mazda (139 rows)",
        mazda_ford == 139,
        f"mazda={mazda_ford}",
    )
    sec_bad = scalar(
        con,
        "SELECT COUNT(*) FROM seedkey_refs WHERE kind='psa_re_security_access' AND brand='psa' "
        "AND scope IN ('FIAT.full','MMC.full','TOYOTA.full')",
    )
    sec_ok = scalar(
        con,
        "SELECT COUNT(*) FROM seedkey_refs WHERE kind='psa_re_security_access' AND "
        "((scope='FIAT.full' AND brand='fiat') OR (scope='MMC.full' AND brand='mitsubishi') OR (scope='TOYOTA.full' AND brand='toyota'))",
    )
    ck.check(
        "WP33 PSA-RE security refs per-platform brands (fiat/mitsubishi/toyota)",
        sec_ok == 82 and sec_bad == 0,
        f"ok={sec_ok} wrong={sec_bad}",
    )
    nea = scalar(
        con,
        "SELECT COUNT(*) FROM ecus WHERE source='data/stellantis/psa-re-parsed/topology.json' AND brand='psa'",
    )
    nea_bad = scalar(
        con, "SELECT COUNT(*) FROM ecus WHERE brand='nea2020full'"
    )
    ck.check("WP33 NEA2020 topology brand mapped to psa (no nea2020full slug)", nea >= 616 and nea_bad == 0, f"psa={nea} bad={nea_bad}")
    obdb_bad = scalar(
        con,
        "SELECT COUNT(*) FROM ecu_topology WHERE source LIKE '%/obdb/%' AND ("
        "(source LIKE 'data/ford/obdb/Mazda-%' AND brand!='mazda') OR "
        "(source LIKE 'data/gm/obdb/VauxhallOpel/%' AND brand!='opel') OR "
        "(source LIKE 'data/gm/obdb/Buick/%' AND brand!='buick') OR "
        "(source LIKE 'data/honda/obdb/Acura/%' AND brand!='acura') OR "
        "(source LIKE 'data/hyundai/obdb/Genesis/%' AND brand!='genesis') OR "
        "(source LIKE 'data/hyundai/obdb/Kia-Carens/%' AND brand!='kia') OR "
        "(source LIKE 'data/mercedes/obdb/smart/%' AND brand!='smart') OR "
        "(source LIKE 'data/nissan/obdb/Datsun/%' AND brand!='datsun') OR "
        "(source LIKE 'data/renault/obdb/Dacia-%' AND brand!='dacia') OR "
        "(source LIKE 'data/toyota/obdb/Daihatsu/%' AND brand!='daihatsu') OR "
        "(source LIKE 'data/toyota/obdb/Scion/%' AND brand!='scion') OR "
        "(source LIKE 'data/bmw/obdb/Rolls-Royce/%' AND brand!='rollsroyce') OR "
        "(source LIKE 'data/global/obdb/Land-Rover/%' AND brand!='landrover') OR "
        "(source = 'data/obdb/nissan-leaf.json' AND brand!='nissan') OR "
        "(brand='generic' AND source LIKE '%/obdb/%'))"
    )
    ck.check("WP33 OBDb topology brands derived from model folder (284 audit rows + residuals)", obdb_bad == 0, f"wrong={obdb_bad}")
    delphi_bad = scalar(
        con,
        "SELECT (SELECT COUNT(*) FROM dids_pids WHERE brand IN ('mitsu','stla','volvotr','ddc','rnlt')) + "
        "(SELECT COUNT(*) FROM ecus WHERE brand IN ('mitsu','stla','volvotr','ddc','rnlt')) + "
        "(SELECT COUNT(*) FROM routines WHERE brand IN ('mitsu','stla','volvotr','ddc','rnlt')) + "
        "(SELECT COUNT(*) FROM proxi_coding WHERE brand IN ('mitsu','stla','volvotr','ddc','rnlt'))",
    )
    ck.check("WP33 Delphi short slugs canonicalized (mitsu/stla/volvotr/ddc/rnlt = 0)", delphi_bad == 0, f"remaining={delphi_bad}")
    split_brand = scalar(
        con,
        "SELECT COUNT(*) FROM routines WHERE source='data/global/erdesigns-delphi-obd/catalogs/service-routines.json' "
        "AND brand LIKE '%vwaudi%'",
    )
    ck.check("WP33 service-routines.json composite brands removed", split_brand == 0, f"composite={split_brand}")
    ovms_bmw = scalar(
        con,
        "SELECT COUNT(*) FROM dids_pids WHERE source LIKE '%/vehicle_bmwi3/dev/%' AND brand='bmw'",
    )
    ovms_mini = scalar(
        con,
        "SELECT COUNT(*) FROM dids_pids WHERE source LIKE '%/vehicle_minise/dev/%' AND brand='mini'",
    )
    ck.check(
        "WP33 OVMS component tables branded bmw/mini (no generic collapse)",
        ovms_bmw == 27442 and ovms_mini >= 27000,
        f"bmwi3_bmw={ovms_bmw} minise_mini={ovms_mini}",
    )

    # Staged WP33 ingestion coverage
    checks = [
        ("HondaReflashTool ECUS_KEYS 4,749 rows", "SELECT COUNT(*) FROM seedkey_refs WHERE kind='wp33_honda_ecu_key'", 4749),
        ("Honda HDS Help.html 20,315 mnemonics", "SELECT COUNT(*) FROM manuals WHERE kind='wp33_honda_hds_mnemonic'", 20315),
        ("VehicleDiagnostic 30 params", "SELECT COUNT(*) FROM dids_pids WHERE kind='wp33_vehicle_diagnostic_param'", 30),
        ("Mazda agronick 51 PIDs", "SELECT COUNT(*) FROM dids_pids WHERE kind='wp33_mazda_agronick_pid'", 51),
        ("FreeSSM SSM1 MB rows (340)", "SELECT COUNT(*) FROM dids_pids WHERE kind='wp33_subaru_ssm1_mb'", 340),
        ("FreeSSM SSM1 SW rows (250)", "SELECT COUNT(*) FROM dids_pids WHERE kind='wp33_subaru_ssm1_sw'", 250),
        ("VolvoDiagToolkit P1 params (435)", "SELECT COUNT(*) FROM dids_pids WHERE kind='wp33_volvo_p1_param'", 435),
        ("Volvo P1 ECM DTCs (154)", "SELECT COUNT(*) FROM dtcs WHERE scope='volvo_p1_ecm_dtc'", 154),
        ("Outlander 4N14 profile params+std+roles (284)", "SELECT COUNT(*) FROM dids_pids WHERE scope='wp33_obd_profile:mitsubishi-outlander-2016-4n14'", 284),
        ("VolvoDiagToolkit CEM config rows (99 options + 23 modules + 11 identity)", "SELECT COUNT(*) FROM proxi_coding WHERE scope='volvo_p1_config_cem'", 133),
        ("DiagBox telecoding XML params (3,511)", "SELECT COUNT(*) FROM proxi_coding WHERE kind='wp33_psa_diagbox_telecoding_param'", 3511),
        ("Fiat PROXI net-new/enrichment rows (18)", "SELECT COUNT(*) FROM proxi_coding WHERE scope='wp33_fiat_proxi_remaining'", 18),
        ("BMW SGBD service hex+matrix rows (3,883)", "SELECT COUNT(*) FROM routines WHERE kind IN ('wp33_bmw_sgbd_service_hex','wp33_bmw_sgbd_matrix_row')", 3883),
        ("Toyota catalog unique DTCs (23,505)", "SELECT COUNT(*) FROM dtcs WHERE scope='wp33_toyota_catalog_dtc'", 23505),
        ("MG4 OEM DTCs (1,171)", "SELECT COUNT(*) FROM dtcs WHERE scope='mg4_eh32'", 1171),
        ("BYD ATTO3 DTCs (527)", "SELECT COUNT(*) FROM dtcs WHERE scope='byd_atto3_rhd'", 527),
        ("Chery T19C DTCs (433)", "SELECT COUNT(*) FROM dtcs WHERE scope='chery_omoda_t19c'", 433),
        ("Jaecoo J7 DTCs (657)", "SELECT COUNT(*) FROM dtcs WHERE scope='jaecoo_j7_t1ej'", 657),
        ("Renault DF chassis topology rows (5,208)", "SELECT COUNT(*) FROM ecu_topology WHERE scope LIKE 'renault_chassis:%'", 5208),
        ("HKMC canair PID rows (104)", "SELECT COUNT(*) FROM dids_pids WHERE kind='wp33_hkmc_canair_pid'", 104),
        ("HKMC canair DTC rows (377)", "SELECT COUNT(*) FROM dtcs WHERE scope LIKE 'wp33_hkmc_canair:%'", 377),
    ]
    for label, sql, expected in checks:
        n = scalar(con, sql)
        ck.check(f"WP33 {label}", n == expected, f"rows={n} expected={expected}")
    bad_vv = scalar(
        con,
        "SELECT (SELECT COUNT(*) FROM seedkey_refs WHERE kind LIKE 'wp33_%' AND vehicle_verified != 0) + "
        "(SELECT COUNT(*) FROM manuals WHERE kind LIKE 'wp33_%' AND vehicle_verified != 0) + "
        "(SELECT COUNT(*) FROM dtcs WHERE scope LIKE 'wp33_%' AND vehicle_verified != 0) + "
        "(SELECT COUNT(*) FROM proxi_coding WHERE kind LIKE 'wp33_%' AND vehicle_verified != 0) + "
        "(SELECT COUNT(*) FROM routines WHERE kind LIKE 'wp33_%' AND vehicle_verified != 0) + "
        "(SELECT COUNT(*) FROM dids_pids WHERE kind LIKE 'wp33_%' AND vehicle_verified != 0)",
    )
    ck.check("WP33 all staged rows keep vehicle_verified=0", bad_vv == 0, f"violations={bad_vv}")


def verify_wp34_integration(con: sqlite3.Connection, ck: Checker) -> None:
    """WP34 Fiat PROXI, Opel GMLAN/PSA, VAG KWP/DTC, HKMC gds4all checks."""
    ck.section("WP34 Fiat PROXI + Opel + VAG + HKMC gds4all integration")
    checks = [
        ("Fiat/Alfa/Jeep PROXI 602 rows", "SELECT COUNT(*) FROM proxi_coding WHERE kind='wp34_fiat_proxi_byte'", 602),
        ("Fiat PROXI local Apache-2.0 552", "SELECT COUNT(*) FROM proxi_coding WHERE kind='wp34_fiat_proxi_byte' AND confidence='imported_unverified' AND license='Apache-2.0'", 552),
        ("Fiat PROXI web 50", "SELECT COUNT(*) FROM proxi_coding WHERE kind='wp34_fiat_proxi_byte' AND confidence IN ('forum_reported','multi_source_confirmed')", 50),
        ("Opel GM GMLAN owner CSV 186", "SELECT COUNT(*) FROM routines WHERE kind='wp34_opel_gm_gmlan_command' AND tier='owner_csv_community'", 186),
        ("Opel Corsa E IPC 670 options", "SELECT COUNT(*) FROM proxi_coding WHERE kind='wp34_opel_corsa_e_ipc_option'", 670),
        ("Opel Corsa E IPC 742 named bits", "SELECT COALESCE(SUM(CAST(json_extract(values_json,'$.named_bits') AS INTEGER)),0) FROM proxi_coding WHERE kind='wp34_opel_corsa_e_ipc_option'", 742),
        ("Opel PyPSADiag 47 coding", "SELECT COUNT(*) FROM proxi_coding WHERE kind='wp34_opel_pypsadiag_coding'", 47),
        ("Opel PSA-RE 379 routines + 332 ioctls", "SELECT COUNT(*) FROM routines WHERE kind IN ('wp34_opel_psa_re_routine','wp34_opel_psa_re_ioctl')", 711),
        ("Opel TELEMAT EHU 38 commands", "SELECT COUNT(*) FROM routines WHERE kind='wp34_opel_telematic_ehu_command'", 38),
        ("VAG VCDS label commands 70", "SELECT COUNT(*) FROM routines WHERE kind='wp34_vag_vcds_label_command'", 70),
        ("VAG Seat/Skoda applicable labels 50", "SELECT COUNT(*) FROM routines WHERE kind='wp34_vag_vcds_label_command' AND (options LIKE '%Seat%' OR options LIKE '%Skoda%')", 50),
        ("VAG Ross-Tech procedures 36", "SELECT COUNT(*) FROM routines WHERE kind='wp34_vag_ross_tech_procedure'", 36),
        ("VAG J533 UDS 0x31 12", "SELECT COUNT(*) FROM routines WHERE kind='wp34_vag_j533_uds_routine'", 12),
        ("VAG AL551 UDS 4", "SELECT COUNT(*) FROM routines WHERE kind='wp34_vag_al551_uds_routine'", 4),
        ("VAG Scapy RID map 10", "SELECT COUNT(*) FROM routines WHERE kind='wp34_vag_scapy_uds_routine'", 10),
        ("VAG KWP1281 frames 17", "SELECT COUNT(*) FROM routines WHERE kind='wp34_vag_kwp1281_frame'", 17),
        ("VAG DPF read DIDs 8", "SELECT COUNT(*) FROM dids_pids WHERE kind='wp34_vag_dpf_read_did'", 8),
        ("VAG UDS CAN IDs 90", "SELECT COUNT(*) FROM ecu_topology WHERE scope='wp34_vag_uds_can_ids'", 90),
        ("VAG TR dictionary 10,153", "SELECT COUNT(*) FROM dtcs WHERE scope='wp34_vag_tr_dictionary'", 10153),
        ("VAG TR dictionary Turkish titles 971", "SELECT COUNT(*) FROM dtcs WHERE scope='wp34_vag_tr_dictionary' AND COALESCE(title_tr,'') != ''", 971),
        ("VAG Typhoniks CAN/U 56", "SELECT COUNT(*) FROM dtcs WHERE scope='wp34_vag_typhoniks_can_u'", 56),
        ("Smart69 unlicensed DTC rows = 0", "SELECT COUNT(*) FROM dtcs WHERE source LIKE '%smart69%' OR scope LIKE '%smart69%'", 0),
        ("Smart69 JSON files quarantined with licence reason", "SELECT COUNT(*) FROM file_ledger WHERE rel_path IN ('data/staged/wp34_vag/extracted/05_smart69_skoda_dtcs.json','data/staged/wp34_vag/extracted/06_smart69_seat_dtcs.json') AND status='QUARANTINED' AND LOWER(reason) LIKE '%all rights reserved%'", 2),
        ("HKMC gds4all addfunction total still 7923", "SELECT COUNT(*) FROM routines WHERE kind='gds4all_addfunction'", 7923),
        ("HKMC gds4all decoded matched rows 7918", "SELECT COUNT(*) FROM routines WHERE kind='gds4all_addfunction' AND options LIKE '%\"wp34_decoded\":true%'", 7918),
        ("HKMC gds4all high-value 2379", "SELECT COUNT(*) FROM routines WHERE kind='gds4all_addfunction' AND options LIKE '%\"high_value\":true%'", 2379),
        ("HKMC gds4all curated 48", "SELECT COUNT(*) FROM routines WHERE kind='gds4all_addfunction' AND options LIKE '%\"curated_service_hex\":true%'", 48),
        ("HKMC gds4all labels 393", "SELECT COUNT(*) FROM manuals WHERE kind='wp34_hkmc_gds4all_label'", 393),
        ("HKMC ACU EOL codes 18 (17 EV6 + Sorento MQ4)", "SELECT COUNT(*) FROM proxi_coding WHERE kind='wp34_hkmc_acu_eol_code'", 18),
        ("HKMC cluster TPMS EOL examples 5", "SELECT COUNT(*) FROM proxi_coding WHERE kind='wp34_hkmc_cluster_eol_example'", 5),
        ("HKMC CAN-CODER models 48", "SELECT COUNT(*) FROM manuals WHERE kind='wp34_hkmc_can_coder_model'", 48),
        ("HKMC CAN-CODER options 24", "SELECT COUNT(*) FROM manuals WHERE kind='wp34_hkmc_can_coder_option'", 24),
        ("HKMC OEM articles 5", "SELECT COUNT(*) FROM manuals WHERE kind='wp34_hkmc_oem_article'", 5),
        ("HKMC TSB documents 9", "SELECT COUNT(*) FROM manuals WHERE kind='wp34_hkmc_tsb_document'", 9),
        ("HKMC NEXPEAK functions 279", "SELECT COUNT(*) FROM manuals WHERE kind='wp34_hkmc_nexpeak_function'", 279),
        ("HKMC G-Scan items 2245", "SELECT COUNT(*) FROM manuals WHERE kind='wp34_hkmc_gscan_support_item'", 2245),
        ("HKMC read-only PIDs 93", "SELECT COUNT(*) FROM dids_pids WHERE kind='wp34_hkmc_readonly_pid'", 93),
    ]
    for label, sql, expected in checks:
        n = scalar(con, sql)
        ck.check(f"WP34 {label}", n == expected, f"rows={n} expected={expected}")

    bad_vv = scalar(
        con,
        "SELECT "
        "(SELECT COUNT(*) FROM dtcs WHERE (scope LIKE 'wp34_%' OR source LIKE 'data/staged/wp34_%') AND vehicle_verified != 0) + "
        "(SELECT COUNT(*) FROM dids_pids WHERE (kind LIKE 'wp34_%' OR scope LIKE 'wp34_%' OR source LIKE 'data/staged/wp34_%') AND vehicle_verified != 0) + "
        "(SELECT COUNT(*) FROM proxi_coding WHERE (kind LIKE 'wp34_%' OR scope LIKE 'wp34_%' OR source LIKE 'data/staged/wp34_%') AND vehicle_verified != 0) + "
        "(SELECT COUNT(*) FROM routines WHERE (kind LIKE 'wp34_%' OR scope LIKE 'wp34_%' OR source LIKE 'data/staged/wp34_%') AND vehicle_verified != 0) + "
        "(SELECT COUNT(*) FROM can_messages WHERE (kind LIKE 'wp34_%' OR scope LIKE 'wp34_%' OR source LIKE 'data/staged/wp34_%') AND vehicle_verified != 0) + "
        "(SELECT COUNT(*) FROM manuals WHERE (kind LIKE 'wp34_%' OR scope LIKE 'wp34_%' OR source LIKE 'data/staged/wp34_%') AND vehicle_verified != 0) + "
        "(SELECT COUNT(*) FROM ecu_topology WHERE (scope LIKE 'wp34_%' OR source LIKE 'data/staged/wp34_%') AND vehicle_verified != 0)",
    )
    ck.check("WP34 all imported rows keep vehicle_verified=0", bad_vv == 0, f"violations={bad_vv}")

    wp34_files = (
        "data/staged/wp34_fiat_proxi/extracted/wp34_proxi_deduped.json",
        "data/staged/wp34_opel/extracted/opel_gm_gmlan_commands.json",
        "data/staged/wp34_opel/extracted/corsa_e_ipc_coding.json",
        "data/staged/wp34_opel/extracted/pypsadiag_opel_coding.json",
        "data/staged/wp34_opel/extracted/psa_re_opel_platform_routines.json",
        "data/staged/wp34_opel/extracted/telematic_ehu_active_commands.json",
        "data/staged/wp34_vag/extracted/02_vag_uds_routines_and_ecu_ids.json",
        "data/staged/wp34_vag/extracted/03_vag_kwp_vci_and_service_commands.json",
        "data/staged/wp34_vag/extracted/04_vag_kwp1281_raw_frames.json",
        "data/staged/wp34_vag/repos/bbbb-basa-vag-ariza-sozluk/dtc_sozluk.json",
        "data/staged/wp34_vag/repos/typhoniks-can-bus-fault-codes/data/fault-codes.json",
        "data/staged/wp34_hkmc_coding/extracted/gds4all_addfunction_labels_i18n.json",
        "data/staged/wp34_hkmc_coding/extracted/gds4all_named_addfunction_index.json",
        "data/staged/wp34_hkmc_coding/extracted/gds4all_high_value_service_routines.json",
        "data/staged/wp34_hkmc_coding/extracted/hkmc_selected_service_hex.json",
        "data/staged/wp34_hkmc_coding/extracted/hkmc_eol_coding_evidence.json",
        "data/staged/wp34_hkmc_coding/extracted/hkmc_kia_support_oem_articles.json",
        "data/staged/wp34_hkmc_coding/extracted/hkmc_official_tsb_service_procedures.json",
        "data/staged/wp34_hkmc_coding/extracted/hkmc_can_coder_l2_manual_extract.json",
    )
    missing = []
    for rel in wp34_files:
        row = con.execute(
            "SELECT status, sqlite_rows FROM file_ledger WHERE rel_path=?", (rel,)
        ).fetchone()
        if not row or row[0] != "INGESTED" or int(row[1] or 0) <= 0:
            missing.append((rel, row))
    ck.check(
        "WP34 structured source files are INGESTED with sqlite_rows > 0 in file_ledger",
        not missing,
        f"bad={missing[:4]}",
    )

    tags = {}
    try:
        tags = json.loads((ROOT / "tools" / "data_tags.json").read_text(encoding="utf-8")).get("tags", {})
    except Exception:
        tags = {}
    tag_bad = []
    for ds, token in (
        ("staged/wp34_fiat_proxi", "602"),
        ("staged/wp34_opel", "186"),
        ("staged/wp34_vag", "Smart69"),
        ("staged/wp34_hkmc_coding", "7,918"),
    ):
        entry = tags.get(ds) or {}
        if entry.get("tag") != "INTEGRATED" or token not in str(entry.get("reason") or ""):
            tag_bad.append((ds, entry))
    ck.check(
        "WP34 data_tags.json 4 datasets INTEGRATED with ingestor evidence",
        not tag_bad,
        f"bad={[x[0] for x in tag_bad]}",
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
        verify_wp19_bmw_index(con, ck)
        verify_wp19_tr_dtc(con, ck)
        verify_wp20_tr_sae_backfill(con, ck)
        verify_wp19b_vag_subbrands(con, ck)
        verify_wp19b_gm_fiat_tofas(con, ck)
        verify_wp19b_ren_ford_nissan(con, ck)
        verify_wp19b_mb_bmw_tr(con, ck)
        verify_wp19b_ledger_tags(ck)
        verify_wp21_ext_mined(con, ck)
        verify_wp21_data_tags(con, ck)
        verify_wp22b(con, ck)
        verify_wp23_wp24(con, ck)
        verify_wp25_ecu_topology(con, ck)
        verify_wp29_extraction(con, ck)
        verify_wp33_integration(con, ck)
        verify_wp34_integration(con, ck)
        verify_dataset_ledger(con, ck)
        verify_file_ledger(con, ck)
        verify_fts(con, ck)
        verify_latency(con, ck)
        verify_git_status(ck)
    finally:
        con.close()
    verify_wp19_quality_audit(ck)
    verify_wp19_brand_aliases(ck)
    verify_wp19_web_unified_status(ck)
    verify_live_new_dataset_regression(ck)
    verify_wp20_tr_brand_smoke(ck)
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
