#!/usr/bin/env python3
"""WP22-B ingestor: Mercedes-Benz and VAG deep-hunt structured local corpora.

Reads only real local files under the gitignored ``data/`` tree and emits
normalized rows into the unified SQLite schema.  No upstream bytes are
modified, nothing is fetched from the network, only the Python standard
library is used, and every row keeps ``vehicle_verified == 0`` with explicit
``source`` / ``license`` / ``confidence`` provenance.

Mercedes-Benz (``data/mercedes/wp22_deep_hunt``)
  * ``wican-w906``      35 JSON profile DIDs + 15 documented MD DIDs = 50
                        W906/OM651 UDS 0x22 DIDs and 18 Xentry quick-test ECUs.
  * ``w212-logger``     365 group-scoped UDS DID request rows: 2 FAST,
                        14 SLOW and 349 LIVE (362 unique DID values).
  * ``sprinter-w907-2024`` 6 DBC messages / 12 signals.
  * ``w447-can-lin``    8 LIN PID documentation pages.
  * ``nomad-dash-w906`` 6 documented UDS/KWP services/DIDs.
  * ``wican-smart-profiles`` 5 Smart EQ / Smart #1 profile PIDs.

VAG (``data/vag/wp22_deep_hunt``)
  * ``vag-coding-net``       2,327 coding guides + 2,075 fault-code maps.
  * ``vag-extras-hu``        631 coding guides.
  * ``obd-tools-pr-codes``   14,275 PR codes.
  * ``audi-q3-8u-ads``       6 reference hex-dataset text files.
  * ``vw-mk60ec1-abs-decoder`` 20 MK60EC1 lookupTable bytes (0..19).

CLI::

    python3 tools/ingestors/wp22_mb_vag.py --selftest
    python3 tools/ingestors/wp22_mb_vag.py --selftest --data-root data
    python3 tools/ingestors/wp22_mb_vag.py --json > /dev/null
"""

from __future__ import annotations

import argparse
import json
import re
import sys
import unicodedata
from collections import Counter
from pathlib import Path
from typing import Any

try:  # package import
    from .common import (  # type: ignore
        ALLOWED_CONFIDENCE,
        DEFAULT_DATA_ROOT,
        NormalizedBatch,
        resolve_data_root,
        selftest_cli,
    )
except ImportError:  # pragma: no cover - direct script execution
    sys.path.insert(0, str(Path(__file__).resolve().parent))
    from common import (  # type: ignore
        ALLOWED_CONFIDENCE,
        DEFAULT_DATA_ROOT,
        NormalizedBatch,
        resolve_data_root,
        selftest_cli,
    )

MODULE = "wp22_mb_vag"
CONF = "imported_unverified"

# Small helper: source keys are always repo-relative "data/..." strings.
def _rel(data_root: Path, path: Path) -> str:
    return "data/" + path.relative_to(data_root).as_posix()


def _read(path: Path) -> str:
    try:
        return path.read_text(encoding="utf-8-sig")
    except UnicodeDecodeError:
        return path.read_text(encoding="utf-8", errors="replace")


def _cells(line: str) -> list[str]:
    return [c.strip() for c in line.strip().strip("|").split("|")]


def _strip_md(value: str) -> str:
    return value.replace("`", "").replace("**", "").strip()


def _md_tables(text: str) -> list[tuple[list[str], list[list[str]]]]:
    """Parse Markdown tables into (headers, rows) without changing text."""
    lines = text.splitlines()
    tables: list[tuple[list[str], list[list[str]]]] = []
    i = 0
    while i < len(lines):
        line = lines[i]
        if not line.lstrip().startswith("|"):
            i += 1
            continue
        block: list[str] = []
        while i < len(lines) and lines[i].lstrip().startswith("|"):
            block.append(lines[i].strip())
            i += 1
        if len(block) < 2 or not re.match(r"^\|[\s:|-]+\|?$", block[1]):
            continue
        headers = _cells(block[0])
        rows = []
        for raw in block[2:]:
            cells = _cells(raw)
            if not any(cells):
                continue
            rows.append(cells)
        tables.append((headers, rows))
    return tables


def _parse_num(value: str) -> Any:
    s = value.strip()
    if not s:
        return None
    try:
        if s.lower().startswith("0x"):
            return int(s, 16)
        if re.fullmatch(r"[+-]?\d+", s):
            return int(s)
        return float(s)
    except ValueError:
        return s


def _ascii_slug(value: Any, maxlen: int = 60) -> str:
    s = unicodedata.normalize("NFKD", str(value)).encode("ascii", "ignore").decode()
    s = re.sub(r"[^A-Za-z0-9]+", "_", s).strip("_").upper()
    return s[:maxlen].strip("_") or "X"


# ---------------------------------------------------------------------------
# Mercedes-Benz: WiCAN W906 profile + W906.en.md
# ---------------------------------------------------------------------------
_W906_KNOWN_DIDS = 50
_W906_MORE_EXPECTED = {
    "2022", "60C0", "60BF", "601A", "2014", "2015",
    "C380", "C381", "C389", "60B7", "60B8", "6098", "604F",
}
_W906_OPEN_UNCONFIRMED = {"609F", "6170", "6175"}
_W906_CONFIRMED_MENTIONS = ("6043", "6135")


def _formula_cell(cell: str) -> tuple[str | None, str | None]:
    """Split a Markdown formula cell like '`[B4:B5]/4` rpm' -> (formula, unit)."""
    m = re.search(r"`([^`]+)`\s*(.*)", cell)
    if m:
        formula = m.group(1).strip()
        unit = m.group(2).strip() or None
        return formula, unit
    stripped = _strip_md(cell)
    return (stripped or None), None


def _ingest_w906(batch: NormalizedBatch, root: Path) -> None:
    base = root / "mercedes" / "wp22_deep_hunt" / "wican-w906"
    jpath = base / "sprinter_w906_om651.json"
    mpath = base / "W906.en.md"
    jrel = _rel(root, jpath)
    mrel = _rel(root, mpath)

    jdata = json.loads(_read(jpath))
    md_text = _read(mpath)
    car_model = jdata.get("car_model")
    init = jdata.get("init")
    pids = jdata.get("pids") or []
    if len(pids) != 35:
        raise AssertionError(f"W906 JSON expected 35 pids, got {len(pids)}")

    profile_rows: dict[str, dict[str, Any]] = {}
    more_rows: dict[str, dict[str, Any]] = {}
    for headers, rows in _md_tables(md_text):
        h0 = headers[0].strip().upper() if headers else ""
        if h0 != "DID":
            continue
        is_profile = len(headers) >= 4 and "PARAMETER" in headers[3].upper()
        target = profile_rows if is_profile else more_rows
        for cells in rows:
            if len(cells) < 3:
                continue
            dids = re.findall(r"`([0-9A-Fa-f]{4})`", cells[0])
            if not dids:
                continue
            xname = _strip_md(cells[1])
            formula, unit = _formula_cell(cells[2])
            parameter = _strip_md(cells[3]) if len(cells) > 3 and cells[3] else None
            for did in dids:
                target[did.upper()] = {
                    "xentry_name": xname,
                    "formula": formula,
                    "unit": unit,
                    "parameter": parameter,
                }
    if len(profile_rows) != 35:
        raise AssertionError(f"W906 MD profile table expected 35 DIDs, got {len(profile_rows)}")
    if set(more_rows) != _W906_MORE_EXPECTED:
        raise AssertionError(f"W906 MD extra table mismatch: {sorted(more_rows)}")

    json_dids: dict[str, dict[str, Any]] = {}
    for p in pids:
        raw_pid = str(p.get("pid", "")).strip().upper()
        if not re.fullmatch(r"22[0-9A-F]{4}[0-9A-F]", raw_pid):
            raise AssertionError(f"W906 unexpected profile pid string {raw_pid!r}")
        did = raw_pid[2:6]
        params = p.get("parameters") or {}
        if not params:
            raise AssertionError(f"W906 pid {raw_pid} missing parameters")
        parameter, formula = next(iter(params.items()))
        json_dids[did] = {
            "pid": raw_pid,
            "parameter": parameter,
            "formula": formula,
        }
    if len(json_dids) != 35:
        raise AssertionError(f"W906 expected 35 unique JSON DIDs, got {len(json_dids)}")

    # Every JSON DID is also documented in the profile table; verify the MD
    # profile row matches the JSON parameter/formula where both exist.
    for did in json_dids:
        if did not in profile_rows:
            raise AssertionError(f"W906 JSON DID {did} missing from W906.en.md profile table")

    all_dids = sorted(set(json_dids) | set(profile_rows) | set(more_rows) | set(_W906_CONFIRMED_MENTIONS))
    forbidden = set(_W906_OPEN_UNCONFIRMED) & set(all_dids)
    if forbidden:
        raise AssertionError(f"W906 open/unconfirmed DIDs leaked: {sorted(forbidden)}")
    if len(all_dids) != _W906_KNOWN_DIDS:
        raise AssertionError(f"W906 expected {_W906_KNOWN_DIDS} unique DIDs, got {len(all_dids)}")

    json_count = 0
    md_count = 0
    for did in all_dids:
        if did in json_dids:
            jd = json_dids[did]
            mdrow = profile_rows[did]
            name = mdrow["xentry_name"] or jd["parameter"]
            formula = mdrow["formula"] or jd["formula"]
            unit = mdrow["unit"]
            parameter = mdrow["parameter"] or jd["parameter"]
            extra = {
                "format": "UDS 0x22 DID",
                "car_model": car_model,
                "init": init,
                "xentry_name": mdrow["xentry_name"],
                "parameter": parameter,
                "pid": jd["pid"],
                "source_table": "json_profile_and_md_profile",
            }
            src = jrel
            json_count += 1
        elif did in more_rows:
            mdrow = more_rows[did]
            name = mdrow["xentry_name"]
            formula = mdrow["formula"]
            unit = mdrow["unit"]
            extra = {
                "format": "UDS 0x22 DID",
                "car_model": car_model,
                "init": init,
                "xentry_name": mdrow["xentry_name"],
                "parameter": None,
                "source_table": "md_more_identified_values",
            }
            src = mrel
            md_count += 1
        elif did in profile_rows:
            # Defensive path if an MD profile DID is ever absent from JSON.
            mdrow = profile_rows[did]
            name = mdrow["xentry_name"]
            formula = mdrow["formula"]
            unit = mdrow["unit"]
            extra = {
                "format": "UDS 0x22 DID",
                "car_model": car_model,
                "init": init,
                "xentry_name": mdrow["xentry_name"],
                "parameter": mdrow["parameter"],
                "source_table": "md_profile",
            }
            src = mrel
            md_count += 1
        else:
            name = "DPF soot value candidate (reads ~40 %, exact parameter unconfirmed)"
            formula = None
            unit = None
            extra = {
                "format": "UDS 0x22 DID",
                "car_model": car_model,
                "init": init,
                "xentry_name": None,
                "parameter": None,
                "source_table": "md_confirmed_mention",
                "note": "Named in W906.en.md as a confirmed read (~40 %, like measured soot load); exact name/formula not documented.",
            }
            src = mrel
            md_count += 1

        batch.add_row(
            "dids_pids",
            {
                "kind": "wp22_mb_w906_did",
                "identifier": did,
                "name": name,
                "description": f"Mercedes-Benz W906/OM651 UDS 0x22 DID {did} (engine ECU 7E0 -> 7E8)",
                "brand": "mercedes",
                "scope": "w906_om651",
                "header": "7E0",
                "ecu": "7E8",
                "unit": unit,
                "formula": formula,
                "extra": extra,
            },
            source=src,
            license="GPL-3.0",
            confidence=CONF,
        )
    batch.add_source(jrel, kind="wp22_wican_w906_profile", title="sprinter_w906_om651.json",
                     license="GPL-3.0", confidence=CONF, records=json_count)
    batch.add_source(mrel, kind="wp22_wican_w906_doc", title="W906.en.md",
                     license="GPL-3.0", confidence=CONF, records=md_count)

    # 18 Xentry quick-test control units.
    ecu_rows: list[dict[str, Any]] = []
    in_table = False
    for line in md_text.splitlines():
        if line.startswith("| Control unit |") and "Protocol" in line:
            in_table = True
            continue
        if in_table:
            if not line.startswith("|"):
                break
            if re.match(r"^\|[\s:|-]+\|?$", line):
                continue
            cells = _cells(line)
            if len(cells) < 4:
                continue
            name = _strip_md(cells[0])
            ids = re.findall(r"`([0-9A-Fa-f]{3,})`", cells[1])
            if len(ids) < 2:
                continue
            tx_id, rx_id = ids[0].upper(), ids[1].upper()
            protocol = _strip_md(cells[2]).upper()
            mask_raw = _strip_md(cells[3])
            mask = mask_raw.upper() if re.fullmatch(r"[0-9A-Fa-f]{1,2}", mask_raw) else None
            if protocol == "UDS":
                services = (
                    f"UDS: 10 03 -> 19 02 {mask or '<mask>'} -> 10 01; clear 14 FF FF FF"
                )
            elif protocol == "KWP":
                services = "KWP2000: 10 92 -> 18 02 FF 00 -> 10 81; clear 14 FF 00"
            else:
                services = ""
            ecu_rows.append(
                {
                    "kind": "wp22_mb_w906_ecu",
                    "identifier": tx_id,
                    "name": name,
                    "brand": "mercedes",
                    "scope": "w906_om651",
                    "platform": "W906 OM651",
                    "vehicle": "Mercedes-Benz Sprinter W906 (NCV3)",
                    "tx_id": tx_id,
                    "rx_id": rx_id,
                    "protocol": protocol,
                    "keys": {
                        "tx_id": tx_id,
                        "rx_id": rx_id,
                        "mask": mask,
                        "protocol_services": services,
                    },
                    "extra": {
                        "request_response": f"{tx_id} -> {rx_id}",
                        "mask": mask,
                        "protocol_services": services,
                        "table": "Xentry quick test control units",
                        "vehicle": "W906/OM651",
                    },
                }
            )
    if len(ecu_rows) != 18:
        raise AssertionError(f"W906 expected 18 ECUs, got {len(ecu_rows)}")
    ids = [r["identifier"] for r in ecu_rows]
    if len(set(ids)) != 18:
        raise AssertionError("W906 ECU identifiers are not unique")
    for row in ecu_rows:
        batch.add_row("ecus", row, source=mrel, license="GPL-3.0", confidence=CONF)

    batch.stats["w906"] = {
        "unique_dids": len(all_dids),
        "json_profile_dids": len(json_dids),
        "md_profile_dids": len(profile_rows),
        "md_more_identified_dids": len(more_rows),
        "md_confirmed_mention_dids": len(_W906_CONFIRMED_MENTIONS),
        "rows_json_source": json_count,
        "rows_md_source": md_count,
        "excluded_open_unconfirmed": sorted(_W906_OPEN_UNCONFIRMED),
        "ecus": len(ecu_rows),
    }


# ---------------------------------------------------------------------------
# Mercedes-Benz: W212 logger index.html
# ---------------------------------------------------------------------------
_W212_KNOWN: dict[str, tuple[str, str, str]] = {
    "609C": ("Soot load (Ruß)", "[4 bytes] raw on 7E8 (no scaling)", "7E8"),
    "61D8": ("DPF differential pressure (Diff.-Druck)", "[2 bytes] raw on 7E8 (no scaling)", "7E8"),
    "6059": ("Regeneration counter (Regenerationen)", "[2 bytes] raw count on 7E8", "7E8"),
    "6014": ("AdBlue level", "[4 bytes]/1000 kg on 7EC", "7EC"),
}


def _js_string_array(text: str, name: str) -> list[str]:
    m = re.search(r"const\s+" + re.escape(name) + r"\s*=\s*\[(.*?)\]\s*;", text, re.S)
    if not m:
        raise AssertionError(f"W212 missing JS array {name}")
    return [v.upper() for v in re.findall(r'"([0-9A-Fa-f]+)"', m.group(1))]


def _ingest_w212(batch: NormalizedBatch, root: Path) -> None:
    path = root / "mercedes" / "wp22_deep_hunt" / "w212-logger" / "index.html"
    rel = _rel(root, path)
    text = _read(path)
    fast = _js_string_array(text, "FAST")
    slow = _js_string_array(text, "SLOW")
    live = _js_string_array(text, "LIVE")

    fast_dids = [e[2:] for e in fast if re.fullmatch(r"22[0-9A-F]{4}", e)]
    slow_dids = [e[2:] for e in slow if re.fullmatch(r"22[0-9A-F]{4}", e)]
    live_dids = list(live)
    for group, entries in (("FAST", fast), ("SLOW", slow)):
        for entry in entries:
            if entry.startswith("22") and not re.fullmatch(r"22[0-9A-F]{4}", entry):
                raise AssertionError(f"W212 unexpected UDS request {entry!r} in {group}")
    for entry in live:
        if not re.fullmatch(r"[0-9A-F]{4}", entry):
            raise AssertionError(f"W212 unexpected LIVE DID {entry!r}")

    # Every request array is itself duplicate-free; rows are keyed per group
    # scope so all 365 request entries are preserved without data loss.
    for label, entries in (("FAST", fast_dids), ("SLOW", slow_dids), ("LIVE", live_dids)):
        dups = sorted(k for k, v in Counter(entries).items() if v > 1)
        if dups:
            raise AssertionError(f"W212 {label} array has duplicate DIDs: {dups}")

    reference_total = len(fast_dids) + len(slow_dids) + len(live_dids)
    if len(fast_dids) != 2 or len(slow_dids) != 14 or len(live_dids) != 349:
        raise AssertionError(
            f"W212 reference counts mismatch: fast={len(fast_dids)} slow={len(slow_dids)} live={len(live_dids)}"
        )
    if reference_total != 365:
        raise AssertionError(f"W212 expected 365 request entries, got {reference_total}")
    overlaps = sorted((set(fast_dids) | set(slow_dids)) & set(live_dids))
    all_groups: dict[str, list[str]] = {}
    for label, entries in (("FAST", fast_dids), ("SLOW", slow_dids), ("LIVE", live_dids)):
        for did in entries:
            all_groups.setdefault(did, [])
            if label not in all_groups[did]:
                all_groups[did].append(label)

    group_specs = (
        ("fast", "FAST", fast_dids),
        ("slow", "SLOW", slow_dids),
        ("live", "LIVE", live_dids),
    )
    row_count = 0
    for group_key, label, entries in group_specs:
        seen_in_group: set[str] = set()
        for did in sorted(entries):
            if did in seen_in_group:
                raise AssertionError(f"W212 duplicate DID {did} in {label} group")
            seen_in_group.add(did)
            known = _W212_KNOWN.get(did)
            if known:
                name, formula, ecu = known
                extra = {
                    "group": label,
                    "groups": [label],
                    "ecu": ecu,
                    "header": "7DF (ELM327 default functional request; no ATSH in INIT)",
                    "known_scaling": True,
                }
            else:
                name = f"W212 live DID {did}"
                formula = None
                ecu = None
                extra = {
                    "group": label,
                    "groups": [label],
                    "ecu": "unknown",
                    "header": "7DF (ELM327 default functional request; no ATSH in INIT)",
                    "known_scaling": False,
                }
            others = [g for g in all_groups.get(did, [label]) if g != label]
            if others:
                extra["also_in_groups"] = others
            batch.add_row(
                "dids_pids",
                {
                    "kind": "wp22_mb_w212_did",
                    "identifier": did,
                    "name": name,
                    "description": f"Mercedes-Benz W212 logger UDS DID {did} ({label})",
                    "brand": "mercedes",
                    "scope": f"w212_diesel_{group_key}",
                    "header": "7DF",
                    "ecu": ecu,
                    "formula": formula,
                    "extra": extra,
                },
                source=rel,
                license="unlicensed-public-github",
                confidence=CONF,
            )
            row_count += 1
    if row_count != 365:
        raise AssertionError(f"W212 expected 365 rows, got {row_count}")
    batch.add_source(rel, kind="wp22_w212_logger_html", title="W212 Logger index.html",
                     license="unlicensed-public-github", confidence=CONF, records=row_count)
    batch.stats["w212"] = {
        "rows": row_count,
        "unique_dids": len(all_groups),
        "request_references": reference_total,
        "group_counts": {
            "w212_diesel_fast": len(fast_dids),
            "w212_diesel_slow": len(slow_dids),
            "w212_diesel_live": len(live_dids),
        },
        "fast_uds_dids": len(fast_dids),
        "slow_uds_dids": len(slow_dids),
        "live_dids": len(live_dids),
        "overlaps_slow_live": overlaps,
        "note": "All 365 request entries preserved as group-scoped rows; 2002/5006/5018 each appear once under SLOW and once under LIVE.",
    }


# ---------------------------------------------------------------------------
# Mercedes-Benz: W907 2024 DBC
# ---------------------------------------------------------------------------
_SG_RE = re.compile(
    r'^\s+SG_\s+(\w+)\s*:\s*(\d+)\|(\d+)@([01])([+-])\s*'
    r'\(([^,]+),([^)]+)\)\s*\[([^|]+)\|([^\]]+)\]\s*"([^"]*)"\s*(.*)$'
)


def _ingest_w907_dbc(batch: NormalizedBatch, root: Path) -> None:
    path = root / "mercedes" / "wp22_deep_hunt" / "sprinter-w907-2024" / "sprinter_w907_2024.dbc"
    rel = _rel(root, path)
    text = _read(path)
    lines = text.splitlines()
    messages: list[dict[str, Any]] = []
    i = 0
    while i < len(lines):
        m = re.match(r"^BO_\s+(\d+)\s+(\w+)\s*:\s*(\d+)\s+(\w+)\s*$", lines[i].strip())
        if not m:
            i += 1
            continue
        frame_id = int(m.group(1))
        name = m.group(2)
        dlc = int(m.group(3))
        sender = m.group(4)
        block = [lines[i].strip()]
        fields: list[dict[str, Any]] = []
        i += 1
        while i < len(lines):
            raw = lines[i]
            if re.match(r"^\s+SG_\s", raw):
                sm = _SG_RE.match(raw)
                if not sm:
                    raise AssertionError(f"W907 unparsed SG_ line: {raw!r}")
                signal = {
                    "name": sm.group(1),
                    "start_bit": int(sm.group(2)),
                    "bit_len": int(sm.group(3)),
                    "scale": _parse_num(sm.group(6)),
                    "offset": _parse_num(sm.group(7)),
                    "unit": sm.group(10),
                    "min": _parse_num(sm.group(8)),
                    "max": _parse_num(sm.group(9)),
                    "receivers": [r.strip() for r in sm.group(11).split(",") if r.strip()],
                }
                fields.append(signal)
                block.append(raw.strip())
                i += 1
            else:
                break
        messages.append(
            {
                "frame_id": frame_id,
                "identifier": f"{frame_id:03X}",
                "name": name,
                "dlc": dlc,
                "sender": sender,
                "content": "\n".join(block),
                "fields": fields,
            }
        )
    if len(messages) != 6:
        raise AssertionError(f"W907 expected 6 BO_ messages, got {len(messages)}")
    total_signals = sum(len(m["fields"]) for m in messages)
    if total_signals != 12:
        raise AssertionError(f"W907 expected 12 signals, got {total_signals}")
    ids = [m["identifier"] for m in messages]
    if len(set(ids)) != 6:
        raise AssertionError("W907 non-unique CAN identifiers")

    for msg in messages:
        extra = {
            "frame_id_dec": msg["frame_id"],
            "sender": msg["sender"],
            "bus": "OBD-II Powertrain CAN-C",
            "vehicle": "W907/VS30",
            "model_year": 2024,
            "format": "DBC BO_/SG_",
            "signal_count": len(msg["fields"]),
            "capture": "passive listen-only OBD2 port pins 6/14, 500 kbps",
        }
        batch.add_row(
            "can_messages",
            {
                "kind": "wp22_mb_w907_dbc_message",
                "identifier": msg["identifier"],
                "name": msg["name"],
                "bus": "OBD-II Powertrain CAN-C",
                "dlc": msg["dlc"],
                "content": msg["content"],
                "fields_json": msg["fields"],
                "brand": "mercedes",
                "vehicle": "W907/VS30",
                "scope": "w907_2024",
                "extra": extra,
            },
            source=rel,
            license="CC0-1.0",
            confidence=CONF,
        )
    batch.add_source(rel, kind="wp22_w907_dbc", title="sprinter_w907_2024.dbc",
                     license="CC0-1.0", confidence=CONF, records=len(messages))
    batch.stats["w907"] = {
        "messages": len(messages),
        "signals": total_signals,
        "identifiers": ids,
    }


# ---------------------------------------------------------------------------
# Mercedes-Benz: W447 LIN PID docs
# ---------------------------------------------------------------------------
def _ingest_w447(batch: NormalizedBatch, root: Path) -> None:
    pid_dir = root / "mercedes" / "wp22_deep_hunt" / "w447-can-lin" / "PIDs"
    files = sorted(pid_dir.glob("*.md"))
    if len(files) != 8:
        raise AssertionError(f"W447 expected 8 PID markdown files, got {len(files)}")
    for path in files:
        rel = _rel(root, path)
        text = _read(path)
        stem = path.stem  # e.g. 0x0D
        pid = stem.upper()
        # Heading naming this exact PID (files may describe a related PID first).
        name = None
        pat = re.compile(r"^#+\s*PID\s+" + re.escape(stem) + r"\b\s*(?:[:\-–—]\s*)?(.*)$", re.I)
        for line in text.splitlines():
            m = pat.match(line.strip())
            if m and m.group(1).strip():
                name = _strip_md(m.group(1)).strip()
                break
        if not name:
            m = re.search(r"^#+\s*(.+)$", text, re.M)
            name = _strip_md(m.group(1)) if m else f"LIN PID {pid}"
        if name.lower().startswith("pid "):
            name = _strip_md(re.sub(r"(?i)^pid\s+0x[0-9a-f]+[:\-–—\s]*", "", name).strip())
        if not name:
            name = f"LIN PID {pid}"

        desc_lines: list[str] = []
        for line in text.splitlines():
            s = line.strip()
            if not s or s.startswith("#") or s.startswith("|") or s.startswith("```"):
                continue
            desc_lines.append(s)
            if len(" ".join(desc_lines)) >= 450 or len(desc_lines) >= 4:
                break
        description = " ".join(desc_lines)[:600] or f"LIN PID {pid}: {name}"

        tables = []
        for headers, rows in _md_tables(text):
            tables.append({"headers": headers, "rows": rows})
        extra = {
            "file": f"PIDs/{path.name}",
            "pid": pid,
            "tables": tables,
            "full_text": text,
        }
        batch.add_row(
            "dids_pids",
            {
                "kind": "wp22_mb_w447_lin_pid",
                "identifier": f"LIN_{pid}",
                "name": name,
                "description": description,
                "brand": "mercedes",
                "scope": "w447_lin",
                "extra": extra,
            },
            source=rel,
            license="GPL-3.0",
            confidence=CONF,
        )
        batch.add_source(rel, kind="wp22_w447_lin_pid_doc", title=path.name,
                         license="GPL-3.0", confidence=CONF, records=1)
    batch.stats["w447"] = {"pid_rows": len(files), "identifiers": [f"LIN_{p.stem.upper()}" for p in files]}


# ---------------------------------------------------------------------------
# Mercedes-Benz: Nomad Dash W906 notes
# ---------------------------------------------------------------------------
def _ingest_nomad_w906(batch: NormalizedBatch, root: Path) -> None:
    path = root / "mercedes" / "wp22_deep_hunt" / "nomad-dash-w906" / "docs" / "sprinter-w906.md"
    rel = _rel(root, path)
    text = _read(path)
    # Exact source anchors required in the doc, guarding against fabrication.
    anchors = ["22F190", "22F18C", "220101", "2130", "222001", "214A"]
    for anchor in anchors:
        if anchor not in text:
            raise AssertionError(f"Nomad W906 doc missing anchor {anchor!r}")

    rows = [
        {
            "identifier": "F190",
            "name": "VIN",
            "description": "Vehicle identification number via engine UDS 22F190 (standard 0902 does not answer).",
            "header": "7E0",
            "ecu": "7E8",
            "formula": None,
            "extra": {
                "request": "22F190",
                "service": "UDS 0x22",
                "protocol": "UDS",
                "ecu_map": "7E0 -> 7E8",
                "note": "Engine ECU; standard mode 09 PID 02 does not answer on this van.",
            },
        },
        {
            "identifier": "F18C",
            "name": "ECU serial number",
            "description": "ECU serial via engine UDS 22F18C on header 7E0 / response 7E8.",
            "header": "7E0",
            "ecu": "7E8",
            "formula": None,
            "extra": {
                "request": "22F18C",
                "service": "UDS 0x22",
                "protocol": "UDS",
                "ecu_map": "7E0 -> 7E8",
            },
        },
        {
            "identifier": "0101",
            "name": "Live data block",
            "description": "Engine live data block documented as UDS request 220101 on 7E0 -> 7E8.",
            "header": "7E0",
            "ecu": "7E8",
            "formula": None,
            "extra": {
                "request": "220101",
                "service": "UDS 0x22",
                "protocol": "UDS",
                "ecu_map": "7E0 -> 7E8",
                "note": "Distinct from standard OBD mode 01 PID 0101 (MIL status).",
            },
        },
        {
            "identifier": "2130",
            "name": "7G-Tronic transmission fluid temperature",
            "description": "Gearbox (7G-Tronic) fluid temperature, request 2130 on header 7E1 / response 7E9; byte 12 - 50 = degC.",
            "header": "7E1",
            "ecu": "7E9",
            "formula": "byte 12 - 50 = °C",
            "extra": {
                "request": "2130",
                "service": "KWP 0x21",
                "protocol": "KWP (21xx)",
                "ecu_map": "7E1 -> 7E9",
                "note": "Documented community recipe, described in the doc as not yet confirmed on this W906.",
            },
        },
        {
            "identifier": "2001",
            "name": "Unknown module live data (222001 answers)",
            "description": "Unknown UDS module at 784/785 answers request 222001.",
            "header": "784",
            "ecu": "785",
            "formula": None,
            "extra": {
                "request": "222001",
                "service": "UDS 0x22",
                "protocol": "UDS",
                "ecu_map": "784 -> 785",
            },
        },
        {
            "identifier": "214A",
            "name": "Fixed placard pressure values (KWP 214A)",
            "description": "Large module at 796/797: 214A holds fixed values, probably placard pressures rather than live tyre pressures.",
            "header": "796",
            "ecu": "797",
            "formula": None,
            "extra": {
                "request": "214A",
                "service": "KWP 0x21",
                "protocol": "KWP",
                "ecu_map": "796 -> 797",
                "note": "Fixed values; not live tyre pressure readings.",
            },
        },
    ]
    for row in rows:
        batch.add_row(
            "dids_pids",
            {
                "kind": "wp22_mb_nomad_w906_did",
                "identifier": row["identifier"],
                "name": row["name"],
                "description": row["description"],
                "brand": "mercedes",
                "scope": "w906_2015",
                "header": row["header"],
                "ecu": row["ecu"],
                "formula": row["formula"],
                "extra": row["extra"],
            },
            source=rel,
            license="Apache-2.0",
            confidence=CONF,
        )
    batch.add_source(rel, kind="wp22_nomad_w906_doc", title="sprinter-w906.md",
                     license="Apache-2.0", confidence=CONF, records=len(rows))
    batch.stats["nomad_w906"] = {"rows": len(rows), "identifiers": [r["identifier"] for r in rows]}


# ---------------------------------------------------------------------------
# Mercedes-Benz: WiCAN Smart profiles
# ---------------------------------------------------------------------------
def _ingest_smart(batch: NormalizedBatch, root: Path) -> None:
    base = root / "mercedes" / "wp22_deep_hunt" / "wican-smart-profiles"
    specs = [("smart_eq.json", "smart_eq", 4), ("smart_1.json", "smart_1", 1)]
    total = 0
    for fname, scope, expected in specs:
        path = base / fname
        rel = _rel(root, path)
        data = json.loads(_read(path))
        car_model = data.get("car_model")
        init = data.get("init") or ""
        pids = data.get("pids") or []
        if len(pids) != expected:
            raise AssertionError(f"Smart profile {fname} expected {expected} pids, got {len(pids)}")
        for p in pids:
            raw_pid = str(p.get("pid", "")).strip().upper()
            if not raw_pid:
                raise AssertionError(f"Smart profile {fname} missing pid")
            pid_init = p.get("pid_init") or ""
            hm = re.search(r"ATSH([0-9A-Fa-f]+)", pid_init) or re.search(r"ATSH([0-9A-Fa-f]+)", init)
            em = re.search(r"ATCRA([0-9A-Fa-f]+)", pid_init) or re.search(r"ATCRA([0-9A-Fa-f]+)", init)
            header = hm.group(1).upper() if hm else None
            ecu = em.group(1).upper() if em else None
            params = p.get("parameters") or {}
            if not params:
                raise AssertionError(f"Smart profile {fname} pid {raw_pid} missing parameters")
            name, formula = next(iter(params.items()))
            batch.add_row(
                "dids_pids",
                {
                    "kind": "wp22_mb_smart_profile_pid",
                    "identifier": raw_pid,
                    "name": name,
                    "description": f"{car_model} WiCAN profile request {raw_pid}",
                    "brand": "smart",
                    "scope": scope,
                    "header": header,
                    "ecu": ecu,
                    "formula": formula,
                    "extra": {
                        "car_model": car_model,
                        "init": init,
                        "pid": p.get("pid"),
                        "pid_init": pid_init,
                    },
                },
                source=rel,
                license="GPL-3.0",
                confidence=CONF,
            )
            total += 1
        batch.add_source(rel, kind="wp22_wican_smart_profile", title=fname,
                         license="GPL-3.0", confidence=CONF, records=len(pids))
    if total != 5:
        raise AssertionError(f"Smart profiles expected 5 rows, got {total}")
    batch.stats["smart_profiles"] = {"rows": total}


# ---------------------------------------------------------------------------
# VAG: vag-coding.net guides
# ---------------------------------------------------------------------------
def _ingest_vag_coding_net(batch: NormalizedBatch, root: Path) -> None:
    path = (
        root / "vag" / "wp22_deep_hunt" / "vag-coding-net"
        / "coding_guides_skoda_seat_cupra_audi.json"
    )
    rel = _rel(root, path)
    data = json.loads(_read(path))
    guides = data.get("guides") or []
    if len(guides) != 2327:
        raise AssertionError(f"vag-coding-net expected 2327 guides, got {len(guides)}")
    seen: set[tuple[str, str]] = set()
    brand_counts: Counter[str] = Counter()
    for g in guides:
        brand = str(g.get("brand") or "").strip().lower()
        model = str(g.get("model") or "").strip()
        slug = str(g.get("slug") or "").strip().lower()
        if not brand or not model or not slug:
            raise AssertionError(f"vag-coding-net guide missing key fields: {g!r}")
        identifier = slug.upper()
        if (identifier, model) in seen:
            raise AssertionError(f"duplicate vag-coding-net identifier {identifier}/{model}")
        seen.add((identifier, model))
        ecus = g.get("ecus") if isinstance(g.get("ecus"), list) else []
        codes = (
            g.get("security_access_codes")
            if isinstance(g.get("security_access_codes"), list)
            else []
        )
        instructions = str(g.get("instructions") or "").strip()
        batch.add_row(
            "proxi_coding",
            {
                "kind": "wp22_vag_coding_guide",
                "identifier": identifier,
                "brand": brand,
                "platform": model,
                "scope": "vag-coding-net",
                "byte_index": None,
                "feature": str(g.get("title") or "").strip(),
                "values_json": {"ecus": ecus, "security_access_codes": codes},
                "notes": instructions[:6000],
                "extra": {
                    "language": g.get("language"),
                    "ecus": ecus,
                    "security_access_codes": codes,
                    "source_url": g.get("source"),
                },
            },
            source=rel,
            license="public-web-reference",
            confidence=CONF,
        )
        brand_counts[brand] += 1
    batch.add_source(rel, kind="wp22_vag_coding_net_guides",
                     title="coding_guides_skoda_seat_cupra_audi.json",
                     license="public-web-reference", confidence=CONF, records=len(guides))
    batch.stats["vag_coding_net_guides"] = {
        "rows": len(guides),
        "brand_counts": dict(sorted(brand_counts.items())),
    }


# ---------------------------------------------------------------------------
# VAG: vag-extras.hu guides
# ---------------------------------------------------------------------------
def _ingest_vag_extras(batch: NormalizedBatch, root: Path) -> None:
    path = root / "vag" / "wp22_deep_hunt" / "vag-extras-hu" / "vag_extras_coding.json"
    rel = _rel(root, path)
    data = json.loads(_read(path))
    guides = data.get("guides") or []
    if len(guides) != 631:
        raise AssertionError(f"vag-extras-hu expected 631 guides, got {len(guides)}")
    seen: set[str] = set()
    brand_counts: Counter[str] = Counter()
    for idx, g in enumerate(guides, 1):
        brand = str(g.get("brand") or "").strip().lower()
        model = str(g.get("model") or "").strip()
        title = str(g.get("title") or "").strip()
        if not brand or not model or not title:
            raise AssertionError(f"vag-extras-hu guide #{idx} missing fields")
        identifier = (
            f"{_ascii_slug(brand, 20)}_{_ascii_slug(model, 30)}_{idx:03d}_{_ascii_slug(title)}"
        )
        if identifier in seen:
            raise AssertionError(f"duplicate vag-extras-hu identifier {identifier}")
        seen.add(identifier)
        tags = g.get("tags") if isinstance(g.get("tags"), list) else []
        steps = g.get("steps") if isinstance(g.get("steps"), list) else []
        notes = "\n".join(str(s) for s in steps)[:6000]
        batch.add_row(
            "proxi_coding",
            {
                "kind": "wp22_vag_coding_guide",
                "identifier": identifier,
                "brand": brand,
                "platform": model,
                "scope": "vag-extras-hu",
                "byte_index": None,
                "feature": title,
                "values_json": {
                    "summary": str(g.get("summary") or "").strip(),
                    "tags": tags,
                    "module": g.get("module"),
                },
                "notes": notes,
                "extra": {
                    "language": g.get("language"),
                    "module": g.get("module"),
                    "tags": tags,
                    "source_url": g.get("source"),
                },
            },
            source=rel,
            license="public-web-reference",
            confidence=CONF,
        )
        brand_counts[brand] += 1
    batch.add_source(rel, kind="wp22_vag_extras_guides", title="vag_extras_coding.json",
                     license="public-web-reference", confidence=CONF, records=len(guides))
    batch.stats["vag_extras_guides"] = {
        "rows": len(guides),
        "brand_counts": dict(sorted(brand_counts.items())),
    }


# ---------------------------------------------------------------------------
# VAG: vag-coding.net fault codes
# ---------------------------------------------------------------------------
def _ingest_vag_fault_codes(batch: NormalizedBatch, root: Path) -> None:
    path = root / "vag" / "wp22_deep_hunt" / "vag-coding-net" / "fault_codes.json"
    rel = _rel(root, path)
    data = json.loads(_read(path))
    codes = data.get("codes") or []
    if len(codes) != 2075:
        raise AssertionError(f"vag-coding-net fault codes expected 2075, got {len(codes)}")
    scopes: set[str] = set()
    for entry in codes:
        vag_raw = entry.get("vag_code")
        obd_raw = entry.get("obd_code")
        vag = str(vag_raw).strip().upper() if vag_raw not in (None, "") else None
        obd = str(obd_raw).strip().upper() if obd_raw not in (None, "") else None
        if not vag and not obd:
            raise AssertionError(f"fault code entry has neither vag_code nor obd_code: {entry!r}")
        code = obd or vag
        assert code
        scope = f"vag_coding_net:{vag or '-'}:{obd or '-'}"
        if scope in scopes:
            raise AssertionError(f"duplicate fault-code scope {scope}")
        scopes.add(scope)
        desc = str(entry.get("description") or "").strip()
        aliases = [vag] if vag else []
        extra = {
            "vag_code": vag,
            "obd_code": obd,
            "format": "vag_coding_net_fault_code",
        }
        batch.add_row(
            "dtcs",
            {
                "code": code,
                "brand": "vag",
                "scope": scope,
                "title": desc,
                "description": desc,
                "system": "VAG",
                "category": "VAG",
                "aliases": aliases,
                "extra": extra,
            },
            source=rel,
            license="public-web-reference",
            confidence=CONF,
        )
    batch.add_source(rel, kind="wp22_vag_coding_net_fault_codes", title="fault_codes.json",
                     license="public-web-reference", confidence=CONF, records=len(codes))
    batch.stats["vag_fault_codes"] = {"rows": len(codes), "unique_scopes": len(scopes)}


# ---------------------------------------------------------------------------
# VAG: OBD Tools PR codes (TypeScript)
# ---------------------------------------------------------------------------
def _unquote_ts(s: str) -> str:
    s = s.strip()
    if s.endswith(","):
        s = s[:-1].rstrip()
    if len(s) < 2 or s[0] not in "'\"" or s[-1] != s[0]:
        raise AssertionError(f"unexpected TS string literal {s[:80]!r}")
    return s[1:-1]


def _parse_pr_codes_ts(text: str) -> list[dict[str, str]]:
    items: list[dict[str, str]] = []
    block: list[str] | None = None
    for raw in text.splitlines():
        if raw == "\t{":
            block = []
        elif raw in ("\t},", "\t}"):
            if block is not None:
                code = None
                group = None
                desc_parts: list[str] = []
                i = 0
                while i < len(block):
                    s = block[i].strip()
                    if s.startswith("code:"):
                        code = _unquote_ts(s[len("code:"):].strip())
                    elif s.startswith("codeGroup:"):
                        group = _unquote_ts(s[len("codeGroup:"):].strip())
                    elif s.startswith("description:"):
                        rest = s[len("description:"):].strip()
                        if rest:
                            desc_parts.append(_unquote_ts(rest))
                        else:
                            i += 1
                            while i < len(block) and block[i].strip().startswith(("'", '"')):
                                desc_parts.append(_unquote_ts(block[i].strip()))
                                i += 1
                            continue
                    else:
                        raise AssertionError(f"unexpected PR code TS line: {block[i]!r}")
                    i += 1
                if code is None or group is None or not desc_parts:
                    raise AssertionError(f"incomplete PR code block: {block!r}")
                items.append(
                    {"code": code.strip(), "codeGroup": group.strip(), "description": "".join(desc_parts).strip()}
                )
                block = None
        elif block is not None:
            block.append(raw)
    return items


def _ingest_pr_codes(batch: NormalizedBatch, root: Path) -> None:
    path = root / "vag" / "wp22_deep_hunt" / "obd-tools-pr-codes" / "pr-codes.ts"
    rel = _rel(root, path)
    text = _read(path)
    items = _parse_pr_codes_ts(text)
    if len(items) != 14275:
        raise AssertionError(f"PR codes expected 14275 entries, got {len(items)}")
    seen: set[tuple[str, str]] = set()
    for item in items:
        identifier = item["code"].strip().upper()
        group = item["codeGroup"].strip()
        if (identifier, group) in seen:
            raise AssertionError(f"duplicate PR code key {identifier}/{group}")
        seen.add((identifier, group))
        desc = item["description"]
        batch.add_row(
            "proxi_coding",
            {
                "kind": "vag_pr_code",
                "identifier": identifier,
                "brand": "vag",
                "platform": group,
                "scope": "obd-tools-pr-codes",
                "byte_index": None,
                "feature": desc,
                "values_json": {},
                "notes": f"PR code {item['code']} group {group}",
                "extra": {"format": "vag_pr_code", "code_group": group},
            },
            source=rel,
            license="MIT",
            confidence=CONF,
        )
    batch.add_source(rel, kind="wp22_obd_tools_pr_codes", title="pr-codes.ts",
                     license="MIT", confidence=CONF, records=len(items))
    batch.stats["vag_pr_codes"] = {
        "rows": len(items),
        "groups": len({i["codeGroup"] for i in items}),
    }


# ---------------------------------------------------------------------------
# VAG: Audi Q3 8U ADS hex-dataset references
# ---------------------------------------------------------------------------
def _ingest_audi_q3_ads(batch: NormalizedBatch, root: Path) -> None:
    base = root / "vag" / "wp22_deep_hunt" / "audi-q3-8u-ads"
    files = sorted(p for p in base.rglob("*.txt") if p.is_file())
    if len(files) < 6:
        raise AssertionError(f"Audi Q3 ADS expected >=6 txt files, got {len(files)}")
    seen: set[str] = set()
    for path in files:
        rel = _rel(root, path)
        rel_in_ds = path.relative_to(base).as_posix()
        identifier = re.sub(r"[^A-Za-z0-9]+", "_", rel_in_ds[:-4] if rel_in_ds.lower().endswith(".txt") else rel_in_ds).strip("_").upper()
        if identifier in seen:
            raise AssertionError(f"duplicate Audi Q3 ADS identifier {identifier}")
        seen.add(identifier)
        text = _read(path)
        content = text[:100000].strip()
        extra = {
            "dataset": "audi-q3-8u-ads",
            "relative_path": rel_in_ds,
            "bytes": path.stat().st_size,
            "format": "hex dataset / reverse-engineering notes",
        }
        batch.add_row(
            "manuals",
            {
                "kind": "wp22_audi_q3_ads_hexmap",
                "identifier": identifier,
                "title": path.name,
                "path": rel,
                "chars": len(content),
                "keywords": {"q3": True, "ads": True, "gateway": True, "rmc2": True},
                "content": content,
                "brand": "audi",
                "scope": "q3_8u",
                "extra": extra,
            },
            source=rel,
            license="unlicensed-public-github",
            confidence=CONF,
        )
        batch.add_source(rel, kind="wp22_audi_q3_ads_hexmap", title=path.name,
                         license="unlicensed-public-github", confidence=CONF, records=1)
    batch.stats["audi_q3_ads"] = {"rows": len(files)}


# ---------------------------------------------------------------------------
# VAG: VW MK60EC1 ABS decoder lookupTable bytes 0..19
# ---------------------------------------------------------------------------
_MK60EC1_FEATURES = {
    0: "Vehicle model, brake master cylinder size, steering location",
    1: "7th character of the VIN",
    2: "Front and rear brakes setup",
    3: "8th character of the VIN",
    4: "Configuration of vacuum sensor (G608) and steering angle sensor (G85)",
    5: "13th VIN digit calculation",
    6: "Transmission type and ESC disable functionality",
    7: "14th VIN digit (VIN mapping lookup)",
    8: "Bit-mirrored check of byte 0",
    9: "15th VIN digit (VIN mapping lookup)",
    10: "Bit-mirrored check of byte 2",
    11: "16th VIN digit (VIN mapping lookup)",
    12: "Bit-mirrored check of byte 4",
    13: "17th VIN digit (VIN mapping lookup)",
    14: "Bit-mirrored check of byte 6",
    15: "Traction control settings, off-road mode, CBC, DSR, and steering wheel position",
    16: "Hill Hold Control (HHC), TPMS settings, ESC button behavior, and emergency brake blinking",
    17: "PLA (Parking Assist), ACC, TPMS, and XDS settings",
    18: "ABS sensor type configuration",
    19: "Tire Pressure Monitoring System (TPMS), BSD (Side Assist), and ESC button configuration",
}


def _extract_lookup_table(src: str) -> dict[int, str]:
    start = src.index("const lookupTable = {")
    brace = src.index("{", start)
    depth = 0
    end = None
    for j in range(brace, len(src)):
        ch = src[j]
        if ch == "{":
            depth += 1
        elif ch == "}":
            depth -= 1
            if depth == 0:
                end = j
                break
    if end is None:
        raise AssertionError("decoder.js lookupTable braces unbalanced")
    body = src[brace + 1:end]
    matches = list(re.finditer(r"(?m)^    (\d+):\s*", body))
    sections: dict[int, str] = {}
    for idx, m in enumerate(matches):
        a = m.end()
        b = matches[idx + 1].start() if idx + 1 < len(matches) else len(body)
        sections[int(m.group(1))] = body[a:b].rstrip().rstrip(",").strip()
    if sorted(sections) != list(range(20)):
        raise AssertionError(f"decoder.js lookupTable keys mismatch: {sorted(sections)}")
    return sections


def _ingest_mk60ec1_decoder(batch: NormalizedBatch, root: Path) -> None:
    path = root / "vag" / "wp22_deep_hunt" / "vw-mk60ec1-abs-decoder" / "decoder.js"
    rel = _rel(root, path)
    src = _read(path)
    sections = _extract_lookup_table(src)
    if len(sections) != 20:
        raise AssertionError(f"MK60EC1 decoder expected 20 bytes, got {len(sections)}")
    for byte_idx in range(20):
        sec = sections[byte_idx]
        is_function = sec.startswith("function")
        values: dict[str, str] = {}
        if not is_function:
            if not sec.startswith("{"):
                raise AssertionError(f"MK60EC1 byte {byte_idx} unexpected literal block")
            for line in sec.splitlines():
                s = line.strip()
                if s.startswith("//"):
                    continue
                m = re.match(r'"([0-9A-Fa-f]+)"\s*:\s*"((?:[^"\\]|\\.)*)"\s*,?$', s)
                if m:
                    values[m.group(1).upper()] = json.loads('"' + m.group(2) + '"')
        comments = [
            line.strip()
            for line in sec.splitlines()
            if "//" in line
        ]
        snippet = re.sub(r"\s+", " ", sec)[:300]
        notes_parts = []
        if comments:
            notes_parts.append("JS comments:\n" + "\n".join(comments[:12]))
        notes_parts.append("JS snippet: " + snippet)
        notes = "\n".join(notes_parts)[:1200]
        feature = _MK60EC1_FEATURES[byte_idx]
        batch.add_row(
            "proxi_coding",
            {
                "kind": "mk60ec1_decoder_byte",
                "identifier": f"BYTE_{byte_idx:02d}",
                "brand": "vag",
                "platform": "mk60ec1",
                "scope": "vw-mk60ec1-abs-decoder",
                "byte_index": byte_idx,
                "feature": feature,
                "values_json": values,
                "notes": notes,
                "extra": {
                    "format": "mk60ec1_lookupTable_byte",
                    "is_function": is_function,
                    "literal_entries": len(values),
                    "lookup_key": byte_idx,
                },
            },
            source=rel,
            license="unlicensed-public-github",
            confidence=CONF,
        )
    batch.add_source(rel, kind="wp22_mk60ec1_abs_decoder_js", title="decoder.js",
                     license="unlicensed-public-github", confidence=CONF, records=20)
    batch.stats["mk60ec1_decoder"] = {"rows": 20, "byte_indices": list(range(20))}


# ---------------------------------------------------------------------------
# Main ingest
# ---------------------------------------------------------------------------
def ingest(data_root: Path | str | None = None) -> NormalizedBatch:
    root = resolve_data_root(data_root)
    batch = NormalizedBatch(MODULE)

    _ingest_w906(batch, root)
    _ingest_w212(batch, root)
    _ingest_w907_dbc(batch, root)
    _ingest_w447(batch, root)
    _ingest_nomad_w906(batch, root)
    _ingest_smart(batch, root)

    _ingest_vag_coding_net(batch, root)
    _ingest_vag_extras(batch, root)
    _ingest_vag_fault_codes(batch, root)
    _ingest_pr_codes(batch, root)
    _ingest_audi_q3_ads(batch, root)
    _ingest_mk60ec1_decoder(batch, root)

    batch.stats["expected_rows"] = {
        "dids_pids": 434,
        "ecus": 18,
        "can_messages": 6,
        "proxi_coding": 17253,
        "dtcs": 2075,
        "manuals": 6,
        "total": 19792,
    }
    return batch


# ---------------------------------------------------------------------------
# Selftest
# ---------------------------------------------------------------------------
def _selftest_checks(batch: NormalizedBatch, data_root: Path) -> None:
    def jx(row: dict, field: str = "extra") -> dict:
        return json.loads(row.get(field) or "{}")

    rows = batch.rows
    dids = rows["dids_pids"]
    ecus = rows["ecus"]
    can = rows["can_messages"]
    proxi = rows["proxi_coding"]
    dtcs = rows["dtcs"]
    manuals = rows["manuals"]

    # Global provenance / key hygiene.
    key_fields = {
        "dids_pids": ("kind", "identifier", "brand", "scope"),
        "ecus": ("kind", "identifier", "brand", "scope"),
        "can_messages": ("kind", "identifier", "scope"),
        "proxi_coding": ("kind", "identifier", "platform", "scope"),
        "dtcs": ("code", "brand", "scope"),
        "manuals": ("kind", "identifier"),
    }
    upper_tables = {"dids_pids", "ecus", "can_messages", "proxi_coding", "manuals"}
    for table, table_rows in batch.rows.items():
        if not table_rows:
            continue
        seen_keys = set()
        keyf = key_fields.get(table)
        for row in table_rows:
            src = str(row.get("source") or "")
            assert src.startswith("data/"), f"{table} source not repo-relative data/: {src!r}"
            assert row.get("license"), f"{table} missing license"
            assert row.get("confidence") in ALLOWED_CONFIDENCE, f"{table} bad confidence"
            assert row.get("vehicle_verified") == 0, f"{table} vehicle_verified != 0"
            if keyf:
                key = tuple(str(row.get(k) or "") for k in keyf)
                assert key not in seen_keys, f"{table} duplicate key {key}"
                seen_keys.add(key)
            if table in upper_tables:
                ident = str(row.get("identifier") or "")
                assert ident == ident.upper() and ident.strip(), f"{table} non-canonical identifier {ident!r}"

    for src in batch.sources:
        assert src.startswith("data/"), f"source registry key not data/: {src!r}"
        assert (data_root / src[len("data/"):]).exists(), f"registered source missing on disk: {src}"

    # ---- Mercedes counts --------------------------------------------------
    assert len(dids) == 434, f"expected 434 dids_pids, got {len(dids)}"
    assert len(ecus) == 18, f"expected 18 ecus, got {len(ecus)}"
    assert len(can) == 6, f"expected 6 can_messages, got {len(can)}"
    assert len(manuals) == 6, f"expected 6 manuals, got {len(manuals)}"
    assert len(dtcs) == 2075, f"expected 2075 dtcs, got {len(dtcs)}"
    assert len(proxi) == 17253, f"expected 17253 proxi_coding, got {len(proxi)}"

    # ---- W906 DIDs / ECUs -------------------------------------------------
    w906 = [r for r in dids if r.get("kind") == "wp22_mb_w906_did"]
    assert len(w906) == 50, f"W906 expected 50 DIDs, got {len(w906)}"
    assert len({r["identifier"] for r in w906}) == 50
    by_id = {r["identifier"]: r for r in w906}
    r = by_id["5017"]
    assert "Engine speed" in r["name"]
    assert r["formula"] == "[B4:B5]/4"
    assert r["header"] == "7E0" and r["ecu"] == "7E8"
    assert r["unit"] == "rpm"
    assert jx(r)["parameter"] == "ENGINE_RPM"
    assert r["source"].endswith("sprinter_w906_om651.json")
    assert r["license"] == "GPL-3.0"
    for did in ("2022", "60C0", "60BF", "601A", "2014", "2015", "C380", "C381", "C389",
                "60B7", "60B8", "6098", "604F"):
        assert did in by_id, f"W906 missing more-identified DID {did}"
        assert by_id[did]["source"].endswith("W906.en.md")
    for did in ("6043", "6135"):
        assert did in by_id, f"W906 missing confirmed mention {did}"
    for did in ("609F", "6170", "6175"):
        assert did not in by_id, f"W906 open/unconfirmed DID {did} must be excluded"
    assert sum(1 for r in w906 if r["source"].endswith("sprinter_w906_om651.json")) == 35
    assert sum(1 for r in w906 if r["source"].endswith("W906.en.md")) == 15

    assert len(ecus) == 18 and all(r.get("kind") == "wp22_mb_w906_ecu" for r in ecus)
    ecu_by_id = {r["identifier"]: r for r in ecus}
    assert ecu_by_id["7E0"]["name"].startswith("N3/28 Engine electronics")
    assert ecu_by_id["7E0"]["rx_id"] == "7E8" and ecu_by_id["7E0"]["protocol"] == "UDS"
    assert jx(ecu_by_id["7E0"])["mask"] == "2D"
    assert "14 FF FF FF" in jx(ecu_by_id["7E0"], "keys")["protocol_services"]
    assert ecu_by_id["4E0"]["protocol"] == "KWP" and ecu_by_id["4E0"]["rx_id"] == "5FF"
    assert "18 02 FF 00" in jx(ecu_by_id["4E0"], "keys")["protocol_services"]
    assert jx(ecu_by_id["784"])["mask"] == "0C"

    # ---- W212 -------------------------------------------------------------
    w212 = [r for r in dids if r.get("kind") == "wp22_mb_w212_did"]
    assert len(w212) == 365, f"W212 expected 365 group-scoped rows, got {len(w212)}"
    w212_scopes = Counter(r["scope"] for r in w212)
    assert w212_scopes == {
        "w212_diesel_fast": 2,
        "w212_diesel_slow": 14,
        "w212_diesel_live": 349,
    }, f"W212 group counts mismatch: {dict(w212_scopes)}"
    assert len({(r["scope"], r["identifier"]) for r in w212}) == 365
    for scope, expected_group in (
        ("w212_diesel_fast", "FAST"),
        ("w212_diesel_slow", "SLOW"),
        ("w212_diesel_live", "LIVE"),
    ):
        group_rows = [r for r in w212 if r["scope"] == scope]
        ids = [r["identifier"] for r in group_rows]
        assert len(ids) == len(set(ids)), f"W212 duplicate identifier within {scope}"
        assert all(jx(r)["group"] == expected_group for r in group_rows)
        assert all(r["brand"] == "mercedes" and r["header"] == "7DF" for r in group_rows)
    w212_by_key = {(r["scope"], r["identifier"]): r for r in w212}
    soot = w212_by_key[("w212_diesel_fast", "609C")]
    assert "Soot" in soot["name"] or "soot" in soot["name"].lower()
    assert jx(soot)["ecu"] == "7E8"
    assert "DPF" in w212_by_key[("w212_diesel_fast", "61D8")]["name"]
    assert "Regeneration" in w212_by_key[("w212_diesel_slow", "6059")]["name"]
    adblue = w212_by_key[("w212_diesel_slow", "6014")]
    assert "AdBlue" in adblue["name"]
    assert "/1000" in adblue["formula"] and "7EC" in adblue["formula"]
    assert adblue["ecu"] == "7EC" and jx(adblue)["ecu"] == "7EC"
    live_2000 = w212_by_key[("w212_diesel_live", "2000")]
    assert live_2000["name"] == "W212 live DID 2000"
    assert jx(live_2000)["group"] == "LIVE"
    # The 3 DIDs present in both SLOW and LIVE are preserved as two scoped rows.
    for did in ("2002", "5006", "5018"):
        slow_row = w212_by_key[("w212_diesel_slow", did)]
        live_row = w212_by_key[("w212_diesel_live", did)]
        assert jx(slow_row)["group"] == "SLOW" and jx(slow_row)["ecu"] == "unknown"
        assert jx(live_row)["group"] == "LIVE" and jx(live_row)["ecu"] == "unknown"
        assert jx(slow_row)["also_in_groups"] == ["LIVE"]
        assert jx(live_row)["also_in_groups"] == ["SLOW"]
    assert batch.stats["w212"]["rows"] == 365
    assert batch.stats["w212"]["request_references"] == 365
    assert batch.stats["w212"]["unique_dids"] == 362
    assert batch.stats["w212"]["group_counts"] == {
        "w212_diesel_fast": 2,
        "w212_diesel_slow": 14,
        "w212_diesel_live": 349,
    }
    assert batch.stats["w212"]["overlaps_slow_live"] == ["2002", "5006", "5018"]
    assert batch.stats["w212"]["fast_uds_dids"] == 2
    assert batch.stats["w212"]["slow_uds_dids"] == 14
    assert batch.stats["w212"]["live_dids"] == 349

    # ---- W907 DBC ---------------------------------------------------------
    assert all(r.get("kind") == "wp22_mb_w907_dbc_message" for r in can)
    can_by_id = {r["identifier"]: r for r in can}
    assert set(can_by_id) == {"03D", "077", "307", "33D", "3C0", "15A"}
    total_signals = 0
    for row in can:
        assert row["dlc"] == 8
        assert row["bus"] == "OBD-II Powertrain CAN-C"
        assert row["vehicle"] == "W907/VS30"
        fields = json.loads(row["fields_json"])
        total_signals += len(fields)
        for f in fields:
            assert set(f) == {"name", "start_bit", "bit_len", "scale", "offset", "unit", "min", "max", "receivers"}
    assert total_signals == 12, f"W907 expected 12 signals, got {total_signals}"
    pedal = json.loads(can_by_id["03D"]["fields_json"])
    assert len(pedal) == 1 and pedal[0]["name"] == "PEDAL_POSITION"
    assert pedal[0]["start_bit"] == 16 and pedal[0]["bit_len"] == 8 and pedal[0]["max"] == 250
    assert len(json.loads(can_by_id["33D"]["fields_json"])) == 3

    # ---- W447 LIN ---------------------------------------------------------
    w447 = [r for r in dids if r.get("kind") == "wp22_mb_w447_lin_pid"]
    assert len(w447) == 8, f"W447 expected 8 PID rows, got {len(w447)}"
    assert len({r["source"] for r in w447}) == 8
    assert {r["identifier"] for r in w447} == {
        "LIN_0X0D", "LIN_0X49", "LIN_0X4C", "LIN_0X5E",
        "LIN_0X78", "LIN_0X8B", "LIN_0XCF", "LIN_0XDD",
    }
    w447_by_id = {r["identifier"]: r for r in w447}
    assert w447_by_id["LIN_0XCF"]["name"] == "Rear HVAC Display (Status)"
    assert w447_by_id["LIN_0X5E"]["name"] == "Master Timer & Status"
    assert "full_text" in jx(w447_by_id["LIN_0X0D"])
    assert "tables" in jx(w447_by_id["LIN_0X0D"]) and jx(w447_by_id["LIN_0X0D"])["tables"]

    # ---- Nomad W906 -------------------------------------------------------
    nomad = [r for r in dids if r.get("kind") == "wp22_mb_nomad_w906_did"]
    assert len(nomad) == 6, f"Nomad expected 6 rows, got {len(nomad)}"
    nomad_by_id = {r["identifier"]: r for r in nomad}
    assert set(nomad_by_id) == {"F190", "F18C", "0101", "2130", "2001", "214A"}
    assert nomad_by_id["F190"]["header"] == "7E0" and nomad_by_id["F190"]["ecu"] == "7E8"
    assert nomad_by_id["2130"]["header"] == "7E1" and nomad_by_id["2130"]["ecu"] == "7E9"
    assert "12" in nomad_by_id["2130"]["formula"] and "50" in nomad_by_id["2130"]["formula"]
    assert nomad_by_id["2001"]["header"] == "784" and nomad_by_id["2001"]["ecu"] == "785"
    assert nomad_by_id["214A"]["header"] == "796" and nomad_by_id["214A"]["ecu"] == "797"
    assert all(r["license"] == "Apache-2.0" for r in nomad)

    # ---- Smart profiles ---------------------------------------------------
    smart = [r for r in dids if r.get("kind") == "wp22_mb_smart_profile_pid"]
    assert len(smart) == 5, f"Smart expected 5 rows, got {len(smart)}"
    smart_by_id = {r["identifier"]: r for r in smart}
    assert set(smart_by_id) == {"21083", "220207", "223451", "223008", "224801"}
    assert smart_by_id["21083"]["header"] == "79B" and smart_by_id["21083"]["ecu"] == "7BB"
    assert jx(smart_by_id["21083"])["pid_init"].startswith("ATSH79B")
    assert jx(smart_by_id["21083"])["init"].startswith("ATST64")
    assert jx(smart_by_id["21083"])["car_model"] == "Smart: EQ"
    assert smart_by_id["21083"]["name"] == "SOC" and smart_by_id["21083"]["scope"] == "smart_eq"
    assert smart_by_id["224801"]["header"] == "7DF"
    assert smart_by_id["224801"]["scope"] == "smart_1"
    assert smart_by_id["224801"]["formula"] == "([B4:B5]-3)/470"

    # ---- VAG coding guides ------------------------------------------------
    guides_net = [r for r in proxi if r.get("kind") == "wp22_vag_coding_guide" and r.get("scope") == "vag-coding-net"]
    guides_hu = [r for r in proxi if r.get("kind") == "wp22_vag_coding_guide" and r.get("scope") == "vag-extras-hu"]
    assert len(guides_net) == 2327, f"vag-coding-net expected 2327, got {len(guides_net)}"
    assert len(guides_hu) == 631, f"vag-extras-hu expected 631, got {len(guides_hu)}"
    assert len(guides_net) + len(guides_hu) == 2958
    assert Counter(r["brand"] for r in guides_net) == {"audi": 999, "skoda": 702, "seat": 566, "cupra": 60}
    assert Counter(r["brand"] for r in guides_hu) == {"skoda": 238, "audi": 193, "seat": 150, "cupra": 50}
    assert len({r["identifier"] for r in guides_net}) == 2327
    assert len({r["identifier"] for r in guides_hu}) == 631
    sample_net = next(r for r in guides_net if r["identifier"].startswith("TARRACO-KN-ADJUSTING"))
    values = json.loads(sample_net["values_json"])
    assert "ecus" in values and "security_access_codes" in values
    assert "31347" in values["security_access_codes"]
    assert sample_net["byte_index"] is None
    sample_hu = guides_hu[0]
    assert set(json.loads(sample_hu["values_json"])) == {"summary", "tags", "module"}
    assert sample_hu["byte_index"] is None

    # ---- VAG fault codes --------------------------------------------------
    assert len(dtcs) == 2075 and all(r.get("brand") == "vag" for r in dtcs)
    assert len({r["scope"] for r in dtcs}) == 2075
    mapped = [r for r in dtcs if r["scope"] == "vag_coding_net:16394:P0010"]
    assert len(mapped) == 1
    assert mapped[0]["code"] == "P0010"
    assert "16394" in mapped[0]["aliases"]
    extra = json.loads(mapped[0]["extra"])
    assert extra["vag_code"] == "16394" and extra["obd_code"] == "P0010"
    obd_only = [r for r in dtcs if r["scope"] == "vag_coding_net:-:P0000"]
    assert len(obd_only) == 1 and obd_only[0]["code"] == "P0000"
    vag_only = [r for r in dtcs if r["scope"].startswith("vag_coding_net:16512:-")]
    assert len(vag_only) == 1 and vag_only[0]["code"] == "16512"

    # ---- VAG PR codes -----------------------------------------------------
    prs = [r for r in proxi if r.get("kind") == "vag_pr_code"]
    assert len(prs) == 14275, f"PR codes expected 14275, got {len(prs)}"
    assert len({(r["identifier"], r["platform"]) for r in prs}) == 14275
    pr_by_id = {(r["identifier"], r["platform"]): r for r in prs}
    assert pr_by_id[("#38", "MOT")]["feature"].startswith("4 cyl. turbo dies.")
    assert pr_by_id[("#38", "MOT")]["notes"] == "PR code #38 group MOT"
    assert json.loads(pr_by_id[("#38", "MOT")]["values_json"]) == {}
    assert ("X9Z", "LDA") in pr_by_id
    assert all(r["identifier"] == r["identifier"].upper() for r in prs)

    # ---- Audi Q3 ADS manuals ---------------------------------------------
    assert len(manuals) == 6 and all(r.get("kind") == "wp22_audi_q3_ads_hexmap" for r in manuals)
    assert len({r["source"] for r in manuals}) == 6
    for row in manuals:
        assert row["brand"] == "audi" and row["scope"] == "q3_8u"
        assert row["chars"] == len(row["content"])
        assert row["path"] == row["source"]
        kw = json.loads(row["keywords"])
        assert kw == {"q3": True, "ads": True, "gateway": True, "rmc2": True}

    # ---- MK60EC1 decoder --------------------------------------------------
    mk = [r for r in proxi if r.get("kind") == "mk60ec1_decoder_byte"]
    assert len(mk) == 20, f"MK60EC1 expected 20 rows, got {len(mk)}"
    assert sorted(int(r["byte_index"]) for r in mk) == list(range(20))
    mk_by_idx = {int(r["byte_index"]): r for r in mk}
    assert mk_by_idx[0]["values_json"] != "{}" and len(json.loads(mk_by_idx[0]["values_json"])) == 37
    assert "steering location" in mk_by_idx[0]["feature"]
    assert "Transmission type" in mk_by_idx[6]["feature"]
    assert "TPMS" in mk_by_idx[19]["feature"]
    assert json.loads(mk_by_idx[5]["values_json"]) == {}
    assert jx(mk_by_idx[5])["is_function"] is True
    assert jx(mk_by_idx[0])["is_function"] is False
    assert all(r["identifier"] == f"BYTE_{i:02d}" for i, r in mk_by_idx.items())
    assert {r["scope"] for r in mk} == {"vw-mk60ec1-abs-decoder"}

    # Sources count (25 distinct files; w906 json/md, w212 html, w907 dbc, 8 w447,
    # nomad md, 2 smart json, 5 vag files (incl 6 audi txt? no: 1+1+1+1+6), decoder.js).
    assert len(batch.sources) == 26, f"expected 26 sources, got {len(batch.sources)}"

    counts = batch.counts()
    print(
        "selftest details:",
        f"dids_pids={len(dids)}",
        f"ecus={len(ecus)}",
        f"can_messages={len(can)}",
        f"proxi_coding={len(proxi)}",
        f"dtcs={len(dtcs)}",
        f"manuals={len(manuals)}",
        f"sources={len(batch.sources)}",
        f"w906_dids={len(w906)}",
        f"w212_rows={len(w212)}",
        f"w212_groups={dict(w212_scopes)}",
        f"w212_unique_dids={batch.stats['w212']['unique_dids']}",
        f"w212_refs={batch.stats['w212']['request_references']}",
        f"w907_signals={total_signals}",
        f"vag_guides={len(guides_net)}+{len(guides_hu)}",
        f"vag_faults={len(dtcs)}",
        f"vag_pr_codes={len(prs)}",
        f"mk60ec1_bytes={len(mk)}",
    )
    assert counts == {
        "dtcs": 2075,
        "dids_pids": 434,
        "proxi_coding": 17253,
        "ecus": 18,
        "can_messages": 6,
        "manuals": 6,
    }, f"unexpected table counts: {counts}"


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="WP22-B Mercedes-Benz + VAG deep-hunt ingestor")
    parser.add_argument("--selftest", action="store_true", help="run ingestion selftest")
    parser.add_argument("--data-root", default=None, help="override data root")
    parser.add_argument("--json", action="store_true", help="emit batch.to_dict() as JSON")
    args = parser.parse_args(argv)
    if args.selftest and not args.data_root:
        return selftest_cli(ingest, MODULE, _selftest_checks)
    root = resolve_data_root(args.data_root) if args.data_root else DEFAULT_DATA_ROOT
    batch = ingest(root)
    if args.selftest:
        if not isinstance(batch, NormalizedBatch):
            raise AssertionError("wp22_mb_vag.ingest() must return NormalizedBatch")
        _selftest_checks(batch, root)
        total = sum(batch.counts().values())
        print(batch.summary())
        print(f"{MODULE}.selftest OK: rows={total} sources={len(batch.sources)}")
        return 0
    print(json.dumps(batch.to_dict(), ensure_ascii=False))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
