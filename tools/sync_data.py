#!/usr/bin/env python3
"""WP18-B Single Source of Truth orchestrator.

Runs the modular ingestors (``tools/ingestors/*.py``) + auto-sniffer and the
unified SQLite builder, then reconciles every ``data/<top>/<dataset>`` folder
against the SQLite ``dataset_ledger`` table.

Usage::

    python3 tools/sync_data.py [--strict] [--check-only]

``--strict`` exits non-zero when any invariant fails:
* disk dataset folders == dataset_ledger rows (exact reconciliation),
* ``UNLINKED_DATA == 0``,
* every ``IN_SQLITE`` row has ``sqlite_rows > 0``,
* every non-``IN_SQLITE`` row has a non-empty ``reason``.

Standard-library only; never modifies upstream ``data/`` bytes.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import sqlite3
import sys
import time
from datetime import datetime, timezone
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
DATA = ROOT / "data"
DB_PATH = DATA / "openlaunch_unified.sqlite"

# WP32 permanent integration: build_unified_sqlite.py auto-discovers every
# tools/ingestors/*.py module, and wp32_ingest is also explicitly listed in its
# INGESTOR_MODULES order; keep the name here so the sync gate verifies the
# ingestor file is present before a full rebuild runs.
WP32_INGESTOR_MODULE = "wp32_ingest"
WP32_INGESTOR_PATH = ROOT / "tools" / "ingestors" / f"{WP32_INGESTOR_MODULE}.py"

sys.path.insert(0, str(Path(__file__).resolve().parent))
import build_unified_sqlite as builder  # noqa: E402


def read_ledger(db_path: Path = DB_PATH) -> list[dict]:
    uri = f"file:{db_path}?mode=ro"
    con = sqlite3.connect(uri, uri=True)
    try:
        exists = con.execute(
            "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name='dataset_ledger'"
        ).fetchone()[0]
        if not exists:
            return []
        cols = [
            "dataset",
            "status",
            "ingestor",
            "file_count",
            "total_bytes",
            "latest_mtime_ns",
            "sqlite_rows",
            "license",
            "reason",
            "synced_at",
        ]
        rows = con.execute(
            f"SELECT {','.join(cols)} FROM dataset_ledger ORDER BY dataset"
        ).fetchall()
        return [dict(zip(cols, row)) for row in rows]
    finally:
        con.close()


def read_file_ledger(db_path: Path = DB_PATH) -> list[dict] | None:
    """Read file_ledger rows; return None when the table is missing."""
    uri = f"file:{db_path}?mode=ro"
    con = sqlite3.connect(uri, uri=True)
    try:
        exists = con.execute(
            "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name='file_ledger'"
        ).fetchone()[0]
        if not exists:
            return None
        cols = [
            "rel_path",
            "dataset",
            "ext",
            "size_bytes",
            "status",
            "sqlite_rows",
            "ingestor",
            "reason",
            "synced_at",
        ]
        rows = con.execute(
            f"SELECT {','.join(cols)} FROM file_ledger ORDER BY rel_path"
        ).fetchall()
        return [dict(zip(cols, row)) for row in rows]
    finally:
        con.close()


def _ensure_file_ledger_schema(con: sqlite3.Connection) -> None:
    ddl = builder.SCHEMA["file_ledger"].replace(
        "CREATE TABLE file_ledger", "CREATE TABLE IF NOT EXISTS file_ledger", 1
    )
    con.execute(ddl)
    for idx in (
        "CREATE INDEX IF NOT EXISTS idx_file_ledger_dataset ON file_ledger(dataset)",
        "CREATE INDEX IF NOT EXISTS idx_file_ledger_status ON file_ledger(status)",
        "CREATE INDEX IF NOT EXISTS idx_file_ledger_ext ON file_ledger(ext)",
    ):
        con.execute(idx)


def _dataset_key_for_dir(dataset_dir: Path, data_root: Path) -> str:
    rel = dataset_dir.resolve().relative_to(data_root.resolve())
    parts = rel.parts
    if len(parts) >= 2:
        return f"{parts[0]}/{parts[1]}"
    return parts[0] if parts else "(root)"


def _sources_maps_from_db(
    con: sqlite3.Connection, data_root: Path
) -> tuple[dict[str, dict], dict[str, dict]]:
    """Build file/dir source maps from the DB sources table for classification."""
    file_map: dict[str, dict] = {}
    dir_map: dict[str, dict] = {}
    try:
        rows = con.execute("SELECT path, kind, records FROM sources").fetchall()
    except sqlite3.Error:
        return file_map, dir_map
    for path, kind, records in rows:
        if not path:
            continue
        rel = str(path).replace("\\", "/")
        while rel.startswith("./"):
            rel = rel[2:]
        if not rel.startswith("data/"):
            continue
        info = {"kind": kind or "source", "records": int(records or 0)}
        resolved = data_root / rel[len("data/") :]
        if resolved.is_dir():
            dir_map[rel] = info
        else:
            file_map[rel] = info
    return file_map, dir_map


def index_dataset_incremental(
    dataset_dir: Path,
    data_root: Path,
    db_path: Path,
) -> dict:
    """Single-command Auto-Sniffer indexing of one new dataset into an existing DB.

    Used for the WP18-B live "new folder added -> freshness catches it ->
    one command indexes it -> search finds it" regression. The target DB is
    the one passed via --db; production builds still use a full sync.
    """
    ingestors_dir = ROOT / "tools" / "ingestors"
    sys.path.insert(0, str(ingestors_dir))
    import importlib.util

    spec = importlib.util.spec_from_file_location(
        "openlaunch_global_ev_auto_incremental",
        ingestors_dir / "global_ev_auto.py",
    )
    if spec is None or spec.loader is None:
        raise RuntimeError("cannot load tools/ingestors/global_ev_auto.py")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    batch = module.auto_sniff_dataset(dataset_dir, data_root)
    if hasattr(batch, "to_dict"):
        payload = batch.to_dict()
    else:
        payload = batch
    rows_by_table = payload.get("rows") or {}
    sources = payload.get("sources") or []
    total_rows = sum(len(v) for v in rows_by_table.values())
    if total_rows <= 0:
        raise RuntimeError(f"auto-sniffer produced 0 rows for {dataset_dir}")

    con = sqlite3.connect(str(db_path))
    inserted_total = 0
    try:
        # Register the new source files first (sha256 + bytes of the new files).
        for entry in sources:
            rel = str(entry.get("path") or "").replace("\\", "/")
            if not rel:
                continue
            rel_under_root = rel[5:] if rel.startswith("data/") else rel
            real_path = data_root / rel_under_root
            sha = None
            size = None
            try:
                if real_path.is_dir():
                    sha, size = builder.dir_manifest_digest(real_path)
                else:
                    raw = real_path.read_bytes()
                    sha = hashlib.sha256(raw).hexdigest()
                    size = len(raw)
            except Exception:
                pass
            con.execute(
                """INSERT OR REPLACE INTO sources
                   (source_key, path, title, kind, license, tier, confidence,
                    vehicle_verified, sha256, bytes, records, url, notes, source, sources)
                   VALUES (?,?,?,?,?,?,?,0,?,?,?,?,?,?,?)""",
                (
                    rel,
                    rel,
                    entry.get("title") or Path(rel).name,
                    entry.get("kind") or "auto_sniff_source",
                    entry.get("license") or "unspecified",
                    entry.get("tier"),
                    entry.get("confidence") or "imported_unverified",
                    sha,
                    size,
                    int(entry.get("records") or 0),
                    entry.get("url"),
                    entry.get("notes"),
                    rel,
                    json.dumps([rel], separators=(",", ":")),
                ),
            )
        touched_tables: set[str] = set()
        for table, rows in rows_by_table.items():
            if not rows or table not in builder.TABLE_COLUMNS:
                continue
            cols = builder.TABLE_COLUMNS[table]
            placeholders = ",".join("?" for _ in cols)
            sql = f"INSERT OR IGNORE INTO {table} ({','.join(cols)}) VALUES ({placeholders})"
            ident_col = builder.UPPERCASE_IDENTIFIER_TABLES.get(table)
            for row in rows:
                vals = dict(row)
                src = str(vals.get("source") or "")
                if not src:
                    continue
                if ident_col:
                    vals[ident_col] = str(vals.get(ident_col) or "").strip().upper()
                if table == "dtcs":
                    vals["code"] = builder.canonical_code(vals.get("code"))
                if "brand" in cols:
                    vals["brand"] = builder.norm_brand(vals.get("brand"))
                vals.setdefault("confidence", "imported_unverified")
                if vals["confidence"] not in builder.CONF_RANK:
                    vals["confidence"] = "imported_unverified"
                vals.setdefault("license", "unspecified")
                vals["vehicle_verified"] = 0
                vals.setdefault("source", src)
                vals.setdefault("sources", json.dumps([src], separators=(",", ":")))
                vals.setdefault("tier", None)
                for field, default in (
                    ("aliases", "[]"),
                    ("related_codes", "[]"),
                    ("conflicts", "[]"),
                    ("extra", "{}"),
                    ("keys", "{}"),
                    ("values_json", "{}"),
                    ("keywords", "{}"),
                    ("fields_json", "{}"),
                ):
                    if field in cols:
                        value = vals.get(field)
                        if value is None:
                            vals[field] = default
                        elif isinstance(value, (dict, list)):
                            vals[field] = json.dumps(value, ensure_ascii=False, sort_keys=True, separators=(",", ":"))
                        else:
                            vals[field] = str(value)
                if "sources" in cols:
                    value = vals.get("sources")
                    if isinstance(value, str):
                        try:
                            parsed = json.loads(value)
                            if isinstance(parsed, list):
                                vals["sources"] = json.dumps(sorted(set(parsed)), separators=(",", ":"))
                        except Exception:
                            pass
                    else:
                        vals["sources"] = json.dumps([src], separators=(",", ":"))
                cur = con.execute(sql, [vals.get(c) for c in cols])
                if cur.rowcount > 0:
                    inserted_total += cur.rowcount
            touched_tables.add(table)
        for fts_name, base, _ in builder.FTS_SPECS:
            if base in touched_tables:
                con.execute(f"INSERT INTO {fts_name}({fts_name}) VALUES('rebuild')")
        key = _dataset_key_for_dir(dataset_dir, data_root)
        file_count, total_bytes, latest = builder.scan_dataset_meta(data_root, key)
        license_name = "unspecified"
        for rows in rows_by_table.values():
            for row in rows:
                lic = str(row.get("license") or "").strip()
                if lic and lic != "unspecified":
                    license_name = lic
                    break
            if license_name != "unspecified":
                break
        synced_at = datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")
        con.execute(
            """INSERT OR REPLACE INTO dataset_ledger
               (dataset, status, ingestor, file_count, total_bytes, latest_mtime_ns,
                sqlite_rows, license, reason, synced_at)
               VALUES (?,?,?,?,?,?,?,?,?,?)""",
            (
                key,
                "IN_SQLITE",
                "auto_sniff",
                file_count,
                total_bytes,
                latest,
                inserted_total,
                license_name,
                f"Incremental Auto-Sniffer index for new dataset {key}",
                synced_at,
            ),
        )
        # Best-effort file_ledger reconciliation for the newly indexed files
        # using the same reusable builder classifier (so --strict passes).
        try:
            _ensure_file_ledger_schema(con)
            src_map, dir_map = _sources_maps_from_db(con, data_root)
            try:
                dataset_rel = dataset_dir.resolve().relative_to(data_root.resolve()).as_posix().rstrip("/")
            except ValueError:
                dataset_rel = str(key)
            prefix = f"data/{dataset_rel}/"
            for rel, _full in builder.iter_structured_data_files(data_root):
                if not rel.startswith(prefix):
                    continue
                row = builder.file_ledger_row_for_path(
                    rel,
                    src_map,
                    dir_map,
                    root=data_root.parent,
                    data_root=data_root,
                    synced_at=synced_at,
                )
                if row is None:
                    continue
                con.execute(
                    """INSERT OR REPLACE INTO file_ledger
                       (rel_path, dataset, ext, size_bytes, status, sqlite_rows,
                        ingestor, reason, synced_at)
                       VALUES (?,?,?,?,?,?,?,?,?)""",
                    (
                        row["rel_path"],
                        row["dataset"],
                        row["ext"],
                        row["size_bytes"],
                        row["status"],
                        row["sqlite_rows"],
                        row["ingestor"],
                        row["reason"],
                        row["synced_at"],
                    ),
                )
        except Exception as exc:  # noqa: BLE001 - best-effort only
            print(f"sync_data: file_ledger incremental update warning: {exc}", file=sys.stderr)
        con.commit()
    finally:
        con.close()
    return {
        "dataset": key,
        "rows_inserted": inserted_total,
        "sources": len(sources),
        "db": str(db_path),
        "data_root": str(data_root),
    }


def validate_file_ledger(db_path: Path = DB_PATH, data_root: Path = DATA) -> dict:
    """Disk-vs-file_ledger reconciliation report (WP22-B file-level gate)."""
    # `verified_overlay.sqlite` (+ -wal/-shm/-journal) is runtime real-vehicle
    # verification state, not a dataset input; never treat it as unaccounted
    # and never delete/rebuild it here.
    disk_files = [
        (rel, full)
        for rel, full in builder.iter_structured_data_files(data_root, refresh=True)
        if not builder.is_runtime_overlay_filename(rel)
    ]
    total_files = len(disk_files)
    rows = read_file_ledger(db_path)
    file_problems: list[str] = []
    if rows is None:
        file_problems.append("file_ledger table missing")
        return {
            "total_files": total_files,
            "ingested": 0,
            "duplicate": 0,
            "non_data_code": 0,
            "raw_trace": 0,
            "quarantined": 0,
            "unaccounted_data_files": total_files,
            "ingested_zero_rows": 0,
            "invalid_statuses": 0,
            "missing_reason": 0,
            "problems": file_problems,
            "all_accounted": False,
        }
    ingested = duplicate = non_data_code = raw_trace = quarantined = 0
    zero_rows: list[str] = []
    invalid: list[str] = []
    missing_reason: list[str] = []
    banned_reason: list[str] = []
    ledger_keys: set[str] = set()
    for row in rows:
        rel = str(row.get("rel_path") or "")
        ledger_keys.add(rel)
        status = str(row.get("status") or "")
        reason = str(row.get("reason") or "").strip()
        if status == "INGESTED":
            ingested += 1
            if int(row.get("sqlite_rows") or 0) <= 0:
                zero_rows.append(rel)
        elif status.startswith("DUPLICATE_OF:"):
            duplicate += 1
            if len(status) <= len("DUPLICATE_OF:"):
                invalid.append(f"{rel} ({status})")
        elif status == "NON_DATA_CODE":
            non_data_code += 1
        elif status == "RAW_TRACE":
            raw_trace += 1
        elif status == "QUARANTINED":
            quarantined += 1
            low_reason = reason.lower()
            if "not wired" in low_reason or "deferred" in low_reason:
                banned_reason.append(rel)
        else:
            invalid.append(f"{rel} ({status})")
        if status != "INGESTED" and not reason:
            missing_reason.append(rel)
    unaccounted_paths = sorted(
        rel for rel, _ in disk_files if rel not in ledger_keys
    )
    if unaccounted_paths:
        file_problems.append(
            f"file_ledger unaccounted_data_files={len(unaccounted_paths)}: "
            + ", ".join(unaccounted_paths[:10])
        )
    if zero_rows:
        file_problems.append(
            f"file_ledger INGESTED rows with sqlite_rows<=0 ({len(zero_rows)}): "
            + ", ".join(zero_rows[:10])
        )
    if invalid:
        file_problems.append(
            f"file_ledger invalid statuses ({len(invalid)}): "
            + ", ".join(invalid[:10])
        )
    if missing_reason:
        file_problems.append(
            f"file_ledger non-INGESTED rows with empty reason ({len(missing_reason)}): "
            + ", ".join(missing_reason[:10])
        )
    if banned_reason:
        file_problems.append(
            f"file_ledger QUARANTINED rows with banned 'not wired'/'deferred' reason "
            f"({len(banned_reason)}): " + ", ".join(banned_reason[:10])
        )
    all_accounted = (not file_problems) and total_files > 0
    return {
        "total_files": total_files,
        "ingested": ingested,
        "duplicate": duplicate,
        "non_data_code": non_data_code,
        "raw_trace": raw_trace,
        "quarantined": quarantined,
        "unaccounted_data_files": len(unaccounted_paths),
        "ingested_zero_rows": len(zero_rows),
        "invalid_statuses": len(invalid),
        "missing_reason": len(missing_reason),
        "banned_quarantine_reasons": len(banned_reason),
        "problems": file_problems,
        "all_accounted": all_accounted,
    }


def validate_ledger(db_path: Path = DB_PATH, data_root: Path = DATA) -> dict:
    """Return reconciliation report dict (problems list empty when valid)."""
    disk_keys = builder.discover_dataset_keys(data_root)
    ledger = read_ledger(db_path)
    ledger_keys = {row["dataset"] for row in ledger}
    counts = {
        "IN_SQLITE": 0,
        "ATTACHED_SQLITE": 0,
        "EXTERNAL_TOOL": 0,
        "NO_USABLE_DATA": 0,
        "UNLINKED_DATA": 0,
    }
    for row in ledger:
        status = row["status"]
        counts[status] = counts.get(status, 0) + 1
    unlinked = [row for row in ledger if row["status"] == "UNLINKED_DATA"]
    zero_rows = [
        row["dataset"]
        for row in ledger
        if row["status"] == "IN_SQLITE" and int(row["sqlite_rows"] or 0) <= 0
    ]
    missing_reason = [
        row["dataset"]
        for row in ledger
        if row["status"] != "IN_SQLITE"
        and not str(row["reason"] or "").strip()
    ]
    disk_not_ledger = sorted(disk_keys - ledger_keys)
    ledger_not_disk = sorted(ledger_keys - disk_keys)
    file_ledger = validate_file_ledger(db_path, data_root)
    problems: list[str] = []
    if not ledger:
        problems.append("dataset_ledger table missing or empty")
    if disk_not_ledger:
        problems.append(
            f"UNLINKED_DATA: {len(disk_not_ledger)} disk dataset(s) missing from ledger: "
            + ", ".join(disk_not_ledger[:10])
        )
    if ledger_not_disk:
        problems.append(
            f"ledger has {len(ledger_not_disk)} dataset(s) not on disk: "
            + ", ".join(ledger_not_disk[:10])
        )
    if unlinked:
        problems.append(
            f"UNLINKED_DATA={len(unlinked)}: "
            + ", ".join(f"{r['dataset']} ({r['reason']})" for r in unlinked[:10])
        )
    if zero_rows:
        problems.append(
            f"IN_SQLITE rows with sqlite_rows<=0: " + ", ".join(zero_rows[:10])
        )
    if missing_reason:
        problems.append(
            f"non-IN_SQLITE rows with empty reason: " + ", ".join(missing_reason[:10])
        )
    problems.extend(file_ledger["problems"])
    return {
        "db": str(db_path),
        "disk_dataset_count": len(disk_keys),
        "ledger_dataset_count": len(ledger),
        "status_counts": counts,
        "unlinked_datasets": [r["dataset"] for r in unlinked],
        "zero_row_in_sqlite": zero_rows,
        "missing_reason": missing_reason,
        "disk_not_ledger": disk_not_ledger,
        "ledger_not_disk": ledger_not_disk,
        "file_ledger": file_ledger,
        "total_files": file_ledger["total_files"],
        "ingested": file_ledger["ingested"],
        "duplicate": file_ledger["duplicate"],
        "non_data_code": file_ledger["non_data_code"],
        "raw_trace": file_ledger["raw_trace"],
        "quarantined": file_ledger["quarantined"],
        "unaccounted_data_files": file_ledger["unaccounted_data_files"],
        "ingested_zero_rows": file_ledger["ingested_zero_rows"],
        "banned_quarantine_reasons": file_ledger.get("banned_quarantine_reasons", 0),
        "invalid_statuses": file_ledger["invalid_statuses"],
        "all_accounted": file_ledger["all_accounted"],
        "reconciled": not problems,
        "problems": problems,
        "rows": ledger,
    }


def sync(
    strict: bool = False,
    check_only: bool = False,
    db_path: Path | None = None,
    data_root: Path | None = None,
) -> tuple[int, dict]:
    start = time.perf_counter()
    if not check_only:
        if not WP32_INGESTOR_PATH.is_file():
            print(
                f"sync_data: build error: WP32 ingestor missing: {WP32_INGESTOR_PATH}",
                file=sys.stderr,
            )
            return 1, {"error": f"missing ingestor {WP32_INGESTOR_PATH}"}
        try:
            builder.build()
        except builder.BuildError as exc:
            print(f"sync_data: build error: {exc}", file=sys.stderr)
            return 1, {"error": str(exc)}
        except Exception as exc:  # noqa: BLE001
            print(f"sync_data: unexpected build error: {exc}", file=sys.stderr)
            return 1, {"error": str(exc)}
        # Rebuild the persistent web_url_ledger right after every full build so
        # openlaunch-cli data-status and verify_16gb_deterministic.py see it.
        try:
            import url_ledger  # type: ignore

            url_ledger.sync(strict=False)
        except Exception as exc:  # noqa: BLE001
            print(f"sync_data: url_ledger sync warning: {exc}", file=sys.stderr)
    report = validate_ledger(
        db_path if db_path is not None else DB_PATH,
        data_root if data_root is not None else DATA,
    )
    sc = report["status_counts"]
    summary = (
        f"sync_data: disk_datasets={report['disk_dataset_count']} "
        f"ledger_rows={report['ledger_dataset_count']} "
        + " ".join(f"{k}={v}" for k, v in sorted(sc.items()))
    )
    print(summary)
    fl = report["file_ledger"]
    print(
        "file_ledger: "
        f"total_files={fl['total_files']} ingested={fl['ingested']} "
        f"duplicate={fl['duplicate']} non_data_code={fl['non_data_code']} "
        f"raw_trace={fl['raw_trace']} quarantined={fl['quarantined']} "
        f"unaccounted_data_files={fl['unaccounted_data_files']} "
        f"ingested_zero_rows={fl['ingested_zero_rows']} "
        f"invalid_statuses={fl['invalid_statuses']} "
        f"missing_reason={fl['missing_reason']} "
        f"banned_quarantine_reasons={fl.get('banned_quarantine_reasons', 0)} "
        f"all_accounted={str(fl['all_accounted']).lower()}"
    )
    for row in report["rows"]:
        if row["status"] == "UNLINKED_DATA":
            print(
                f"  UNLINKED_DATA: {row['dataset']} rows={row['sqlite_rows']} "
                f"reason={row['reason']}",
                file=sys.stderr,
            )
    if report["problems"]:
        for problem in report["problems"]:
            print(f"sync_data: problem: {problem}", file=sys.stderr)
        if strict:
            print(
                f"sync_data --strict FAILED ({len(report['problems'])} problem(s))",
                file=sys.stderr,
            )
            return 1, report
        print(
            "sync_data: warnings present (use --strict to fail on them)",
            file=sys.stderr,
        )
    else:
        print(
            "sync_data --strict OK: dataset_ledger reconciled "
            f"{report['ledger_dataset_count']}/{report['disk_dataset_count']} "
            f"UNLINKED_DATA=0 "
            f"file_ledger unaccounted_data_files=0 ingested_zero_rows=0 "
            f"({time.perf_counter() - start:.2f}s)"
        )
    report["elapsed_s"] = round(time.perf_counter() - start, 3)
    return 0, report


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="WP18-B data sync + ledger reconciliation")
    parser.add_argument("--strict", action="store_true", help="fail on any ledger invariant violation")
    parser.add_argument("--check-only", action="store_true", help="validate existing DB without rebuilding")
    parser.add_argument("--json", action="store_true", help="print JSON reconciliation report")
    parser.add_argument("--index-dataset", default=None,
                        help="single-command Auto-Sniffer indexing of one new dataset folder into --db")
    parser.add_argument("--data-root", default=str(DATA), help="data root for --index-dataset/--check-only")
    parser.add_argument("--db", default=str(DB_PATH), help="unified SQLite DB path for --index-dataset")
    args = parser.parse_args(argv)
    if args.index_dataset:
        try:
            result = index_dataset_incremental(
                Path(args.index_dataset),
                Path(args.data_root),
                Path(args.db),
            )
        except Exception as exc:  # noqa: BLE001
            print(f"sync_data: index-dataset failed: {exc}", file=sys.stderr)
            return 1
        if args.strict:
            report = validate_ledger(Path(args.db), Path(args.data_root))
            result["strict_ok"] = report["reconciled"]
            if not report["reconciled"]:
                print(json.dumps(result, indent=2, sort_keys=True))
                for problem in report["problems"]:
                    print(f"sync_data: problem: {problem}", file=sys.stderr)
                return 1
        print(json.dumps(result, indent=2, sort_keys=True))
        return 0
    if args.check_only:
        code, report = sync(
            strict=args.strict,
            check_only=True,
            db_path=Path(args.db),
            data_root=Path(args.data_root),
        )
    else:
        code, report = sync(strict=args.strict, check_only=False)
    if args.json:
        printable = {k: v for k, v in report.items() if k != "rows"}
        print(json.dumps(printable, indent=2, sort_keys=True))
    return code


if __name__ == "__main__":
    sys.exit(main())
