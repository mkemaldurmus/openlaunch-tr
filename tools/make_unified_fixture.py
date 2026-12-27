#!/usr/bin/env python3
"""Build the deterministic mini unified SQLite fixture (WP15).

Standard-library only. Reuses the schema/FTS definitions from
tools/build_unified_sqlite.py so the fixture matches what
UnifiedDb::open_read_only validates, without needing data/ or the full
146 MB corpus.

Output: crates/openlaunch-core/tests/fixtures/unified_mini.sqlite
Every row carries provenance fields and vehicle_verified = 0.
"""

from __future__ import annotations

import json
import sqlite3
import sys
from pathlib import Path

sys.dont_write_bytecode = True

TOOLS = Path(__file__).resolve().parent
ROOT = TOOLS.parent
FIXTURE = ROOT / "crates" / "openlaunch-core" / "tests" / "fixtures" / "unified_mini.sqlite"

sys.path.insert(0, str(TOOLS))
import build_unified_sqlite as unified  # noqa: E402

SOURCE_KEY = "crates/openlaunch-core/tests/fixtures/unified_mini.sqlite"
SOURCES_JSON = json.dumps([SOURCE_KEY], separators=(",", ":"))
LICENSE = "CC0-1.0"
TIER = "fixture"
CONFIDENCE = "imported_unverified"


def insert_rows(con: sqlite3.Connection) -> None:
    con.execute(
        """INSERT INTO dtcs
           (code, brand, scope, title, title_tr, description, description_tr,
            source, sources, license, tier, confidence, vehicle_verified)
           VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, 0)""",
        (
            "P0100",
            "renault",
            "",
            "Mass or Volume Air Flow Sensor A Circuit",
            "Hava akış ölçer devresi arızası",
            "Mass air flow sensor circuit malfunction (synthetic mini fixture)",
            "Hava kütle ölçer devresi arızası",
            SOURCE_KEY,
            SOURCES_JSON,
            LICENSE,
            TIER,
            CONFIDENCE,
        ),
    )
    con.execute(
        """INSERT INTO dids_pids
           (kind, identifier, name, description, brand, scope, unit, formula,
            source, sources, license, tier, confidence, vehicle_verified)
           VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, 0)""",
        (
            "obd_pid",
            "010C",
            "Engine speed",
            "Engine RPM from OBD-II PID 0C (synthetic mini fixture)",
            "renault",
            "",
            "rpm",
            "((A*256)+B)/4",
            SOURCE_KEY,
            SOURCES_JSON,
            LICENSE,
            TIER,
            CONFIDENCE,
        ),
    )
    con.execute(
        """INSERT INTO wmi
           (kind, code, name, scope,
            source, sources, license, tier, confidence, vehicle_verified)
           VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, 0)""",
        (
            "wmi",
            "VF1",
            "Renault",
            "",
            SOURCE_KEY,
            SOURCES_JSON,
            LICENSE,
            TIER,
            CONFIDENCE,
        ),
    )
    con.execute(
        """INSERT INTO ecus
           (kind, identifier, name, brand, scope, platform, part_number, engine,
            vehicle, tx_id, rx_id, protocol,
            source, sources, license, tier, confidence, vehicle_verified)
           VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, 0)""",
        (
            "fixture_ecu",
            "EMS_VF1",
            "EMS_VF1",
            "renault",
            "",
            "X82",
            "8200123456",
            "K9K",
            "Clio",
            "7E0",
            "7E8",
            "uds",
            SOURCE_KEY,
            SOURCES_JSON,
            LICENSE,
            TIER,
            CONFIDENCE,
        ),
    )
    con.execute(
        """INSERT INTO sources
           (source_key, path, title, kind, license, tier, confidence,
            vehicle_verified, sha256, bytes, records, url, notes, source, sources)
           VALUES (?, ?, ?, ?, ?, ?, ?, 0, ?, ?, ?, ?, ?, ?, ?)""",
        (
            SOURCE_KEY,
            SOURCE_KEY,
            "OpenLaunch unified mini fixture",
            "generated_fixture",
            LICENSE,
            TIER,
            CONFIDENCE,
            None,
            None,
            4,
            None,
            "Synthetic fixture for offline tests; no record is vehicle-verified",
            SOURCE_KEY,
            SOURCES_JSON,
        ),
    )


def insert_topology_rows(con: sqlite3.Connection) -> None:
    rows = [
        ("volkswagen", "Gateway", "UDS", 0x710, 0x77A, "11bit", "CAN", "fixture"),
        ("renault", "Engine", "UDS", 0x7E0, 0x7E8, "11bit", "CAN", "fixture"),
        ("renault", "UCH", "UDS", 0x745, 0x765, "11bit", "CAN", "fixture"),
        ("fiat", "Engine", "UDS", 0x18DA10F1, 0x18DAF110, "29bit", "CAN", "fixture"),
        ("alfaromeo", "Engine", "UDS", 0x18DA10F1, 0x18DAF110, "29bit", "CAN", "fixture"),
        ("bmw", "DME", "UDS", 0x6F1, 0x612, "bmw_ext", "D-CAN", "fixture"),
    ]
    for brand, name, protocol, tx, rx, addressing, bus, scope in rows:
        con.execute(
            """INSERT INTO ecu_topology
               (brand, ecu_name, protocol, tx_id, rx_id, addressing, bus, scope,
                extra, source, sources, license, tier, confidence, vehicle_verified)
               VALUES (?, ?, ?, ?, ?, ?, ?, ?, '{}', ?, ?, ?, ?, ?, 0)""",
            (
                brand, name, protocol, tx, rx, addressing, bus, scope,
                SOURCE_KEY, SOURCES_JSON, LICENSE, TIER, CONFIDENCE,
            ),
        )


def build_fts(con: sqlite3.Connection) -> None:
    for fts_name, base, cols in unified.FTS_SPECS:
        if fts_name == "dids_pids_fts":
            cols = "identifier, name, description, aliases, brand, formula, header, ecu, unit"
        con.execute(
            f"CREATE VIRTUAL TABLE {fts_name} USING fts5("
            f"{cols}, content='{base}', content_rowid='id', "
            f"tokenize='unicode61 remove_diacritics 2')"
        )
        con.execute(f"INSERT INTO {fts_name}({fts_name}) VALUES('rebuild')")


def build() -> dict[str, int]:
    FIXTURE.parent.mkdir(parents=True, exist_ok=True)
    FIXTURE.unlink(missing_ok=True)
    con = sqlite3.connect(str(FIXTURE))
    try:
        con.execute("PRAGMA page_size = 4096")
        con.execute("PRAGMA journal_mode = DELETE")
        con.execute("PRAGMA synchronous = OFF")
        con.execute("PRAGMA temp_store = MEMORY")
        unified.create_schema(con)
        insert_rows(con)
        insert_topology_rows(con)
        for ddl in unified.INDEXES:
            con.execute(ddl)
        build_fts(con)
        con.commit()
        integrity = con.execute("PRAGMA integrity_check").fetchone()
        if not integrity or integrity[0] != "ok":
            raise RuntimeError(f"integrity_check failed: {integrity}")
        counts = {
            table: con.execute(f"SELECT COUNT(*) FROM {table}").fetchone()[0]
            for table in (*unified.TABLE_COLUMNS, "sources")
        }
        bad_verified = sum(
            con.execute(
                f"SELECT COUNT(*) FROM {table} WHERE vehicle_verified <> 0 OR vehicle_verified IS NULL"
            ).fetchone()[0]
            for table in unified.TABLE_COLUMNS
        )
        bad_verified += con.execute(
            "SELECT COUNT(*) FROM sources WHERE vehicle_verified <> 0 OR vehicle_verified IS NULL"
        ).fetchone()[0]
        if bad_verified:
            raise RuntimeError(f"vehicle_verified invariant violated: {bad_verified} rows")
    finally:
        con.close()
    return counts


def main() -> int:
    try:
        counts = build()
    except Exception as exc:  # noqa: BLE001
        print(f"make_unified_fixture: error: {exc}", file=sys.stderr)
        return 1
    size = FIXTURE.stat().st_size
    print(f"Built {FIXTURE.relative_to(ROOT)} ({size} bytes)")
    for table, count in counts.items():
        print(f"  {table:<14} {count}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
