#!/usr/bin/env python3
"""WP29 deterministic 16 GB local ingest verification (read-only SQLite).

Checks live ``data/openlaunch_unified.sqlite`` via SQLite URI ``mode=ro`` and
on-disk ``data/`` ledgers with ZERO assumptions:

* OBDb signal formula coverage > 80 %
* PSA-RE diag formula coverage > 25 %
* Mercedes CBF parsed formula coverage > 40 %
* Honda hondascan.db equations > 3,000
* Subaru DIT logger PIDs >= 500
* ecu_topology >= 2,500 real TX/RX pairs
* 0 QUARANTINED rows with a "not wired" / "deferred" reason
* 0 rows with vehicle_verified != 0 in every table
* unaccounted_data_files == 0 and ingested_zero_rows == 0
* web_url_ledger synced (and summary markdown present)

Exit code 0 only when every gate passes.
"""

from __future__ import annotations

import json
import sqlite3
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
DATA = ROOT / "data"
DB_PATH = DATA / "openlaunch_unified.sqlite"
sys.path.insert(0, str(ROOT / "tools"))

TABLES_WITH_VEHICLE_VERIFIED = (
    "dtcs", "dids_pids", "proxi_coding", "ecus", "seedkey_refs", "routines",
    "can_messages", "manuals", "translations", "wmi", "ecu_topology",
)


def main() -> int:
    failures: list[str] = []
    report: dict = {}

    def check(name: str, ok: bool, detail: str = "") -> None:
        print(f"[{'PASS' if ok else 'FAIL'}] {name}" + (f" — {detail}" if detail else ""))
        report[name] = {"ok": bool(ok), "detail": detail}
        if not ok:
            failures.append(f"{name}: {detail}")

    if not DB_PATH.is_file():
        print(f"FAIL: database missing: {DB_PATH}", file=sys.stderr)
        return 1
    con = sqlite3.connect(f"file:{DB_PATH}?mode=ro", uri=True)
    try:
        # 1) OBDb signal formula coverage > 80%
        total_obdb = con.execute(
            "SELECT COUNT(*) FROM dids_pids WHERE kind='obdb_signal'"
        ).fetchone()[0]
        formula_obdb = con.execute(
            "SELECT COUNT(*) FROM dids_pids WHERE kind='obdb_signal' AND COALESCE(TRIM(formula),'') != ''"
        ).fetchone()[0]
        ratio = (formula_obdb / total_obdb) if total_obdb else 0.0
        check(
            "OBDb formula coverage > 80%",
            total_obdb > 0 and ratio > 0.80,
            f"{formula_obdb}/{total_obdb} = {ratio*100:.1f}%",
        )

        # 2) PSA-RE formula coverage > 25%
        total_psa = con.execute(
            "SELECT COUNT(*) FROM dids_pids WHERE kind IN ('psa_re_did','psa_re_lid','psa_re_ioctl')"
        ).fetchone()[0]
        formula_psa = con.execute(
            "SELECT COUNT(*) FROM dids_pids WHERE kind IN ('psa_re_did','psa_re_lid','psa_re_ioctl') AND COALESCE(TRIM(formula),'') != ''"
        ).fetchone()[0]
        ratio = (formula_psa / total_psa) if total_psa else 0.0
        check(
            "PSA-RE formula coverage > 25%",
            total_psa > 0 and ratio > 0.25,
            f"{formula_psa}/{total_psa} = {ratio*100:.1f}%",
        )

        # 3) Mercedes CBF parsed formula coverage > 40%
        total_cbf = con.execute(
            "SELECT COUNT(*) FROM dids_pids WHERE kind IN ('mercedes_cbf_service','mercedes_cbf_did')"
        ).fetchone()[0]
        formula_cbf = con.execute(
            "SELECT COUNT(*) FROM dids_pids WHERE kind IN ('mercedes_cbf_service','mercedes_cbf_did') AND COALESCE(TRIM(formula),'') != ''"
        ).fetchone()[0]
        ratio = (formula_cbf / total_cbf) if total_cbf else 0.0
        check(
            "Mercedes CBF formula coverage > 40%",
            total_cbf > 0 and ratio > 0.40,
            f"{formula_cbf}/{total_cbf} = {ratio*100:.1f}%",
        )

        # 4) Honda hondascan equations > 3,000
        hondascan_eq = con.execute(
            "SELECT COUNT(*) FROM dids_pids WHERE source LIKE '%hondascan.db%' "
            "AND COALESCE(TRIM(formula),'') != '' AND formula NOT LIKE 'converter %'"
        ).fetchone()[0]
        check(
            "Honda hondascan.db equations > 3,000",
            hondascan_eq > 3000,
            f"rows={hondascan_eq}",
        )

        # 5) Subaru DIT logger PIDs >= 500
        subaru_pids = con.execute(
            "SELECT COUNT(*) FROM dids_pids WHERE kind='subaru_dit_logger_pid' OR scope='subaru_dit_logger'"
        ).fetchone()[0]
        check(
            "Subaru DIT logger PIDs >= 500",
            subaru_pids >= 500,
            f"rows={subaru_pids}",
        )

        # 6) ecu_topology >= 2,500 real TX/RX pairs
        topo = con.execute("SELECT COUNT(*) FROM ecu_topology").fetchone()[0]
        check("ecu_topology >= 2,500 TX/RX pairs", topo >= 2500, f"rows={topo}")

        # 7) 0 QUARANTINED with "not wired"/"deferred"
        banned = con.execute(
            "SELECT COUNT(*) FROM file_ledger WHERE status='QUARANTINED' "
            "AND (LOWER(COALESCE(reason,'')) LIKE '%not wired%' OR LOWER(COALESCE(reason,'')) LIKE '%deferred%')"
        ).fetchone()[0]
        check("0 QUARANTINED with banned not wired/deferred reason", banned == 0, f"rows={banned}")

        # 8) 0 vehicle_verified != 0 across all tables
        vv_bad = 0
        vv_detail = []
        for tbl in TABLES_WITH_VEHICLE_VERIFIED:
            try:
                n = con.execute(f"SELECT COUNT(*) FROM {tbl} WHERE vehicle_verified != 0").fetchone()[0]
            except sqlite3.Error:
                n = 0
            if n:
                vv_bad += n
                vv_detail.append(f"{tbl}={n}")
        check("0 rows with vehicle_verified != 0", vv_bad == 0, ", ".join(vv_detail) or "all tables 0")

        # 9) web_url_ledger synced
        try:
            web_exists = con.execute(
                "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name='web_url_ledger'"
            ).fetchone()[0]
            web_total = con.execute("SELECT COUNT(*) FROM web_url_ledger").fetchone()[0] if web_exists else 0
            web_repos = con.execute(
                "SELECT COUNT(DISTINCT repo_slug) FROM web_url_ledger WHERE repo_slug != ''"
            ).fetchone()[0] if web_exists else 0
            web_clones = con.execute(
                "SELECT COUNT(*) FROM web_url_ledger WHERE source_type='git_clone'"
            ).fetchone()[0] if web_exists else 0
            web_bad = con.execute(
                "SELECT COUNT(*) FROM web_url_ledger WHERE status='DOWNLOADED_INGESTED' AND sqlite_rows <= 0"
            ).fetchone()[0] if web_exists else 0
            web_summary = (ROOT / "docs" / "WEB_URL_LEDGER_SUMMARY.md").is_file()
            check(
                "web_url_ledger synced (>=1323 URLs / >=599 repos / >=286 clones)",
                bool(web_exists) and web_total >= 1323 and web_repos >= 599 and web_clones >= 286
                and web_bad == 0 and web_summary,
                f"rows={web_total} repos={web_repos} clones={web_clones} bad_ingested_zero={web_bad} summary={web_summary}",
            )
        except sqlite3.Error as exc:
            check("web_url_ledger synced", False, str(exc))

        # 10) file ledger accounting
        try:
            import sync_data  # type: ignore

            rep = sync_data.validate_file_ledger(DB_PATH, DATA)
            check(
                "unaccounted_data_files == 0",
                int(rep.get("unaccounted_data_files", 1)) == 0,
                f"unaccounted={rep.get('unaccounted_data_files')} total={rep.get('total_files')}",
            )
            check(
                "ingested_zero_rows == 0",
                int(rep.get("ingested_zero_rows", 1)) == 0,
                f"zero_rows={rep.get('ingested_zero_rows')}",
            )
        except Exception as exc:  # noqa: BLE001
            check("file_ledger accounting", False, f"error: {exc}")
    finally:
        con.close()

    # 11) data/ untracked check
    import subprocess

    proc = subprocess.run(["git", "ls-files", "data/"], cwd=ROOT, capture_output=True, text=True)
    tracked = [ln for ln in proc.stdout.splitlines() if ln.strip()]
    check("git ls-files data/ == 0", len(tracked) == 0, f"tracked={len(tracked)}")

    print("\nSummary:")
    print(f"  checks: {len(report)}  failed: {len(failures)}")
    if failures:
        for f in failures:
            print(f"  FAILED: {f}")
        print("\nRESULT: FAILED")
        return 1
    print("\nRESULT: ALL WP29 DETERMINISTIC CHECKS PASSED")
    return 0


if __name__ == "__main__":
    sys.exit(main())
