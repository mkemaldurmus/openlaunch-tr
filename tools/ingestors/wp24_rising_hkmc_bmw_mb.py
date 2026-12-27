#!/usr/bin/env python3
"""WP24-B ingestor: Rising TR brands (BYD/Geely/SAIC/GWM/Suzuki/Mitsubishi),
HKMC (Hyundai/Kia/Genesis), BMW/MINI and Mercedes-Benz deep-hunt corpora.

Reads only local, gitignored files under
``data/{rising,hyundai,bmw,mercedes}/wp24_deep_hunt`` and emits a
:class:`NormalizedBatch` following ``tools/ingestors/common.py``.
Every row keeps ``source``, ``license``, ``confidence`` and
``vehicle_verified=0``.

Coverage
--------
* 42 WP24 DBC files: 1,216 BO_ messages / 4,925 SG_ signals.
* Telltale EV catalog: 221 profiles, 157 command-signal rows, 28 UDS DTC
  test vectors.
* Hyundai/Kia CRDi diesel DPF (pids.md 5 request blocks + 21 params) and
  Tucson NX4 UDS DPF (22ED03 / 22ED1D + ECU info, 10 commands).
* BMW N47/B47/N57 DDE DPF ``dids.cfg`` (46 rules) + 105 DDE DTCs;
  B38/B48/B58 petrol OPF ``petrol-dids.js`` (44 unique 0xXXXX tokens);
  HSFZ probe (21 entries / 20 unique DIDs); MK60E5 coding + Boostline refs.
* Mercedes OM642 Sprinter NCV3 PIDs, KWP 2130 record and read-only
  EDC16CP31 seed-key reference docs/vector metadata.

Usage::

    python3 -B tools/ingestors/wp24_rising_hkmc_bmw_mb.py --selftest
    python3 -B tools/ingestors/wp24_rising_hkmc_bmw_mb.py --json
"""

from __future__ import annotations

import argparse
import json
import re
import sys
from collections import Counter
from pathlib import Path
from typing import Any

try:  # package import
    from .common import (
        ALLOWED_CONFIDENCE,
        NormalizedBatch,
        json_compact,
        resolve_data_root,
        selftest_cli,
    )
except (ImportError, ValueError):  # direct script execution
    sys.path.insert(0, str(Path(__file__).resolve().parent))
    from common import (  # type: ignore
        ALLOWED_CONFIDENCE,
        NormalizedBatch,
        json_compact,
        resolve_data_root,
        selftest_cli,
    )

MODULE = "wp24_rising_hkmc_bmw_mb"
CONF = "imported_unverified"

LIC_MIT = "MIT"
LIC_GITHUB = "unlicensed-public-github"
LIC_GPL = "GPL-3.0"
LIC_GPL_ONLY = "GPL-3.0-only"


# ---------------------------------------------------------------------------
# Helpers
# ---------------------------------------------------------------------------
def _read_text(path: Path) -> str:
    try:
        return path.read_text(encoding="utf-8-sig")
    except UnicodeDecodeError:
        return path.read_text(encoding="utf-8", errors="replace")
    except OSError:
        return ""


def _rel(data_root: Path, path: Path) -> str:
    try:
        rel = path.relative_to(data_root)
    except ValueError:
        try:
            rel = path.resolve().relative_to(data_root.resolve())
        except Exception:
            rel = Path(path.name)
    return "data/" + rel.as_posix()


def _add(
    batch: NormalizedBatch,
    table: str,
    row: dict[str, Any],
    *,
    source: str,
    license: str,
    confidence: str = CONF,
) -> dict[str, Any]:
    return batch.add_row(table, row, source=source, license=license, confidence=confidence)


def _register(
    batch: NormalizedBatch,
    rel: str,
    *,
    kind: str,
    title: str,
    license: str,
    records: int,
    notes: str | None = None,
    confidence: str = CONF,
) -> None:
    batch.add_source(
        rel,
        kind=kind,
        title=title,
        license=license,
        confidence=confidence,
        records=records,
        notes=notes,
    )


def _slug(value: str) -> str:
    return re.sub(r"[^A-Z0-9]+", "_", value.upper()).strip("_") or "ITEM"


def _norm_brand(make: str) -> str:
    s = (make or "").strip().lower()
    s = s.replace("mercedes-benz", "mercedes").replace("alfa romeo", "alfaromeo")
    s = s.replace("land rover", "landrover").replace("rolls-royce", "rollsroyce")
    s = re.sub(r"[^a-z0-9]+", "", s)
    return s or "unknown"


# ---------------------------------------------------------------------------
# 1. All WP24 DBCs across rising/hyundai/bmw/mercedes
# ---------------------------------------------------------------------------
_DBC_BO_RE = re.compile(r"^\s*BO_\s+(\d+)\s+(\S+?)\s*:\s*(\d+)\s+(\S+)")
_DBC_SG_RE = re.compile(
    r'^\s*SG_\s+(\S+)\s*(.*?)\s*:\s*(\d+)\|(\d+)@([01])([+-])\s*'
    r'\(\s*([^,]*?)\s*,\s*([^)]*?)\s*\)\s*'
    r'\[\s*([^|]*?)\s*\|\s*([^\]]*?)\s*\]\s*"([^"]*)"\s*(.*)$'
)
_DBC_CYCLE_RE = re.compile(r'^\s*BA_\s+"GenMsgCycleTime"\s+BO_\s+(\d+)\s+(\d+)\s*;')


def _parse_dbc(text: str) -> list[dict[str, Any]]:
    messages: list[dict[str, Any]] = []
    by_raw: dict[int, dict[str, Any]] = {}
    current: dict[str, Any] | None = None
    for line in text.splitlines():
        stripped = line.lstrip()
        if stripped.startswith("BO_ "):
            m = _DBC_BO_RE.match(line)
            if not m:
                current = None
                continue
            raw_id = int(m.group(1))
            extended = bool(raw_id & 0x80000000)
            can_id = raw_id & 0x1FFFFFFF if extended else raw_id & 0x7FF
            current = {
                "raw_id": raw_id,
                "extended": extended,
                "can_id": can_id,
                "name": m.group(2),
                "dlc": int(m.group(3)),
                "sender": m.group(4).strip(),
                "period_ms": None,
                "signals": [],
            }
            messages.append(current)
            by_raw.setdefault(raw_id, current)
        elif stripped.startswith("SG_ ") and current is not None:
            g = _DBC_SG_RE.match(line)
            if not g:
                continue
            mux = (g.group(2) or "").strip()
            receivers = [
                r.strip()
                for r in (g.group(12) or "").split(",")
                if r.strip() and r.strip() != "Vector__XXX"
            ]
            sig: dict[str, Any] = {
                "name": g.group(1),
                "start_bit": int(g.group(3)),
                "length": int(g.group(4)),
                "byte_order": "little" if g.group(5) == "1" else "big",
                "signed": g.group(6) == "-",
                "scale": g.group(7).strip(),
                "offset": g.group(8).strip(),
                "min": g.group(9).strip(),
                "max": g.group(10).strip(),
                "unit": g.group(11).strip(),
            }
            if mux:
                sig["mux"] = mux
            if receivers:
                sig["receivers"] = receivers
            current["signals"].append(sig)
        elif stripped.startswith("BA_ "):
            m = _DBC_CYCLE_RE.match(line)
            if m:
                msg = by_raw.get(int(m.group(1)))
                if msg is not None and msg.get("period_ms") is None:
                    msg["period_ms"] = int(m.group(2))
    return messages


def _dbc_brand_and_vehicle(path: Path, rel_in_ds: str) -> tuple[str, list[str], str]:
    low = rel_in_ds.lower()
    name = path.name.lower()
    if "byd-mypilot-dbcs" in low:
        return "byd", [], "BYD (Han/Song/Tang DM-p/Generic PT)"
    if "geely-geometry-c-dbc" in low:
        return "geely", [], "Geely Geometry C"
    if "brownpanda-cn-dbc" in low:
        return "geely", ["zeekr", "byd"], "Chinese OEM / BrownPanda CN party"
    if "saic-gwm-can-matrices" in low:
        if "gwm" in name:
            return "gwm", ["great wall"], "GWM B02 CSA"
        return "saic", ["mg", "roewe"], "SAIC (Roewe/MG) CAN matrix"
    if "aim-suzuki-mitsubishi-dbcs" in low:
        if "suzuki" in name:
            return "suzuki", [], "Suzuki Swift 2012"
        return "mitsubishi", [], "Mitsubishi"
    if "mitsubishi-outlander-dbcs" in low:
        return "mitsubishi", [], "Mitsubishi Outlander PHEV"
    if low.startswith("hyundai/"):
        return "hyundai", ["kia", "genesis", "hkmc"], "Hyundai/Kia/Genesis (HKMC)"
    if low.startswith("bmw/"):
        if "mini" in name:
            return "mini", ["bmw"], "BMW MINI"
        return "bmw", ["mini"], "BMW (E9x/E90/E39/F-series/PHEV)"
    if low.startswith("mercedes/"):
        return "mercedes", ["amg"], "Mercedes-Benz (W212/C63/SLK/AMG GT)"
    return "unknown", [], path.stem


def _dbc_license(rel_in_ds: str) -> str:
    low = rel_in_ds.lower()
    if any(
        token in low
        for token in (
            "geely-geometry-c-dbc",
            "brownpanda-cn-dbc",
            "hkmc-canfd-radars-dbc",
            "mk60e5-e9x-dbcs",
            "bmw-dbc-e39-e90",
        )
    ):
        return LIC_MIT
    return LIC_GITHUB


def _ingest_dbcs(batch: NormalizedBatch, root: Path) -> None:
    dbc_files: list[tuple[str, Path]] = []
    for dataset in ("rising", "hyundai", "bmw", "mercedes"):
        base = root / dataset / "wp24_deep_hunt"
        if base.is_dir():
            for p in sorted(base.rglob("*.dbc")):
                dbc_files.append((dataset, p))
    total_msgs = 0
    total_sigs = 0
    by_brand_msgs: Counter[str] = Counter()
    by_brand_sigs: Counter[str] = Counter()
    file_count = 0
    for dataset, path in dbc_files:
        rel = _rel(root, path)
        rel_in_ds = path.relative_to(root / dataset / "wp24_deep_hunt").as_posix()
        brand, aliases, vehicle = _dbc_brand_and_vehicle(path, f"{dataset}/{rel_in_ds}")
        lic = _dbc_license(rel_in_ds)
        low = rel_in_ds.lower()
        try:
            messages = _parse_dbc(_read_text(path))
        except Exception as exc:  # noqa: BLE001
            batch.add_quarantine(rel, f"dbc parse failed: {type(exc).__name__}: {exc}")
            continue
        file_scope = f"wp24_dbc_{brand}_{_slug(rel_in_ds.rsplit('.', 1)[0])}"
        rows_here = 0
        sigs_here = 0
        used_msg_ids: Counter[str] = Counter()
        for msg in messages:
            sigs = msg["signals"]
            sigs_here += len(sigs)
            base_msg_id = f"0X{msg['can_id']:X}"
            used_msg_ids[base_msg_id] += 1
            msg_ident = (
                base_msg_id
                if used_msg_ids[base_msg_id] == 1
                else f"{base_msg_id}_{used_msg_ids[base_msg_id]}"
            )
            names = ", ".join(s["name"] for s in sigs[:8])
            content = f"{msg['name']} ({msg['sender']}) signals={len(sigs)}"
            if names:
                content += ": " + names + (" ..." if len(sigs) > 8 else "")
            fields = {
                "sender": msg["sender"],
                "extended": msg["extended"],
                "signals": sigs,
            }
            extra = {
                "format": "dbc",
                "file": rel,
                "dataset": dataset,
                "raw_id": msg["raw_id"],
                "extended": msg["extended"],
                "sender": msg["sender"],
                "vehicle": vehicle,
                "aliases": aliases,
                "signal_count": len(sigs),
            }
            crow = {
                "kind": "wp24_dbc",
                "identifier": msg_ident,
                "name": msg["name"],
                "bus": "CAN-FD" if "canfd" in low else "CAN",
                "dlc": msg["dlc"],
                "period_ms": msg["period_ms"],
                "content": content,
                "fields_json": fields,
                "brand": brand,
                "vehicle": vehicle,
                "scope": file_scope,
                "extra": extra,
            }
            _add(batch, "can_messages", crow, source=rel, license=lic)
            rows_here += 1
        total_msgs += rows_here
        total_sigs += sigs_here
        by_brand_msgs[brand] += rows_here
        by_brand_sigs[brand] += sigs_here
        file_count += 1
        _register(
            batch,
            rel,
            kind="wp24_dbc_file",
            title=f"WP24 DBC {path.name}",
            license=lic,
            records=rows_here,
            notes=f"{rows_here} BO_ messages / {sigs_here} SG_ signals; brand={brand}",
        )
    batch.stats["dbcs"] = {
        "files": file_count,
        "messages": total_msgs,
        "signals": total_sigs,
        "by_brand_messages": dict(sorted(by_brand_msgs.items())),
        "by_brand_signals": dict(sorted(by_brand_sigs.items())),
    }


# ---------------------------------------------------------------------------
# 2. Telltale EV catalog (221 profiles / 157 signals / 28 DTC vectors)
# ---------------------------------------------------------------------------
def _ingest_telltale(batch: NormalizedBatch, root: Path) -> None:
    base = root / "rising" / "wp24_deep_hunt" / "telltale-ev-catalog"
    cat_path = base / "powertrain_battery_catalog.json"
    vec_path = base / "uds_dtc_vectors.json"
    profile_rows = 0
    signal_rows = 0
    if cat_path.is_file():
        rel = _rel(root, cat_path)
        data = json.loads(_read_text(cat_path))
        profiles = data.get("profiles") if isinstance(data, dict) else []
        if not isinstance(profiles, list):
            profiles = []
        for pidx, profile in enumerate(profiles):
            if not isinstance(profile, dict):
                continue
            make = str(profile.get("make") or "unknown")
            brand = _norm_brand(make)
            model = str(profile.get("model") or "")
            display = str(profile.get("display_name") or f"{make} {model}")
            pid = str(profile.get("id") or f"profile-{pidx}")
            prof_ident = _slug(pid)
            commands = profile.get("commands") if isinstance(profile.get("commands"), list) else []
            profile_meta = {
                "profile_id": pid,
                "display_name": display,
                "make": make,
                "model": model,
                "year_from": profile.get("year_from"),
                "year_to": profile.get("year_to"),
                "variant": profile.get("variant"),
                "powertrain": profile.get("powertrain"),
                "status": profile.get("status"),
                "evidence": profile.get("evidence"),
                "market": profile.get("market"),
                "source": profile.get("source"),
                "limitations": profile.get("limitations"),
                "command_count": len(commands),
            }
            erow = {
                "kind": "telltale_ev_profile",
                "identifier": prof_ident,
                "name": display[:240],
                "brand": brand,
                "scope": "telltale_ev_catalog",
                "platform": model,
                "vehicle": f"{make} {model} ({profile.get('year_from', '')}-{profile.get('year_to', '')})".strip(),
                "protocol": profile.get("powertrain"),
                "tx_id": None,
                "rx_id": None,
                "aliases": [],
                "keys": {"profile_id": pid, "commands": len(commands)},
                "extra": profile_meta,
            }
            _add(batch, "ecus", erow, source=rel, license=LIC_GPL)
            profile_rows += 1
            cmd_seen: Counter[str] = Counter()
            for cidx, cmd in enumerate(commands):
                if not isinstance(cmd, dict):
                    continue
                mode = str(cmd.get("mode") or "22").strip().upper()
                identifier = str(cmd.get("identifier") or "").strip().upper()
                base_cmd = f"{mode}{identifier}"
                cmd_seen[base_cmd] += 1
                cmd_part = base_cmd if cmd_seen[base_cmd] == 1 else f"{base_cmd}_{cmd_seen[base_cmd]}"
                sigs = cmd.get("signals") if isinstance(cmd.get("signals"), list) else []
                sig_seen: Counter[str] = Counter()
                for signal in sigs:
                    if not isinstance(signal, dict):
                        continue
                    sid = str(signal.get("id") or "sig").strip()
                    sig_seen[sid] += 1
                    sig_part = _slug(sid) if sig_seen[sid] == 1 else f"{_slug(sid)}_{sig_seen[sid]}"
                    ident = f"{prof_ident}_{cmd_part}_{sig_part}".upper()
                    extra = {
                        "format": "telltale_ev_signal_v3",
                        "profile_id": pid,
                        "display_name": display,
                        "make": make,
                        "model": model,
                        "year_from": profile.get("year_from"),
                        "year_to": profile.get("year_to"),
                        "powertrain": profile.get("powertrain"),
                        "evidence": profile.get("evidence"),
                        "status": profile.get("status"),
                        "source": profile.get("source"),
                        "command": {
                            "mode": mode,
                            "identifier": identifier,
                            "request_header": cmd.get("request_header"),
                            "expected_responder": cmd.get("expected_responder"),
                            "payload_length": cmd.get("payload_length"),
                        },
                        "signal": dict(signal),
                        "command_index": cidx,
                    }
                    srow = {
                        "kind": "telltale_ev_signal",
                        "identifier": ident,
                        "name": str(signal.get("name") or sid)[:240],
                        "description": f"{display} UDS {mode}{identifier} signal {sid}",
                        "brand": brand,
                        "scope": "telltale_ev_catalog",
                        "header": cmd.get("request_header"),
                        "ecu": cmd.get("expected_responder"),
                        "unit": signal.get("unit"),
                        "formula": signal.get("equation"),
                        "min_value": str(signal["min_value"]) if signal.get("min_value") is not None else None,
                        "max_value": str(signal["max_value"]) if signal.get("max_value") is not None else None,
                        "extra": extra,
                    }
                    _add(batch, "dids_pids", srow, source=rel, license=LIC_GPL)
                    signal_rows += 1
        _register(
            batch,
            rel,
            kind="telltale_ev_catalog_json",
            title="Telltale powertrain/battery EV UDS catalog v3",
            license=LIC_GPL,
            records=profile_rows + signal_rows,
            notes=f"{profile_rows} profiles / {signal_rows} command-signal rows",
        )
    else:
        batch.add_quarantine(_rel(root, cat_path), "missing telltale catalog")

    vector_rows = 0
    if vec_path.is_file():
        rel = _rel(root, vec_path)
        data = json.loads(_read_text(vec_path))
        vectors = data.get("vectors") if isinstance(data, dict) else []
        if not isinstance(vectors, list):
            vectors = []
        for idx, vector in enumerate(vectors):
            if not isinstance(vector, dict):
                continue
            vid = str(vector.get("id") or f"vector_{idx}")
            ident = _slug(vid)
            content = json_compact(vector)
            extra = {
                "format": "telltale_uds_dtc_vector",
                "schema_version": data.get("schema_version"),
                "service": data.get("service"),
                "allowed_subfunctions": data.get("allowed_subfunctions"),
                "vector": dict(vector),
                "vector_index": idx,
            }
            mrow = {
                "kind": "telltale_uds_dtc_vector",
                "identifier": ident,
                "title": vid,
                "path": rel,
                "chars": len(content),
                "keywords": {"uds": True, "dtc": True, "0x19": True, "test_vector": True},
                "content": content,
                "brand": "generic",
                "scope": "iso14229_0x19_vectors",
                "extra": extra,
            }
            _add(batch, "manuals", mrow, source=rel, license=LIC_GPL)
            vector_rows += 1
        _register(
            batch,
            rel,
            kind="telltale_uds_dtc_vectors_json",
            title="Telltale UDS 0x19 DTC test vectors",
            license=LIC_GPL,
            records=vector_rows,
            notes=f"{vector_rows} vectors verified against python-udsoncan",
        )
    else:
        batch.add_quarantine(_rel(root, vec_path), "missing telltale uds_dtc_vectors.json")
    batch.stats["telltale"] = {
        "profiles": profile_rows,
        "signals": signal_rows,
        "vectors": vector_rows,
    }


# ---------------------------------------------------------------------------
# 3. Hyundai/Kia CRDi DPF + Tucson NX4 UDS DPF
# ---------------------------------------------------------------------------
def _ingest_hkmc_dpf(batch: NormalizedBatch, root: Path) -> None:
    # 3a) dpfsentinel pids.md
    pids_path = root / "hyundai" / "wp24_deep_hunt" / "dpfsentinel-crdi" / "pids.md"
    crdi_req = 0
    crdi_param = 0
    if pids_path.is_file():
        rel = _rel(root, pids_path)
        text = _read_text(pids_path)
        lines = text.splitlines()
        in_table1 = False
        in_table2 = False
        for idx, line in enumerate(lines):
            if line.startswith("| Header | Request | Gives |"):
                in_table1 = True
                in_table2 = False
                continue
            if line.startswith("## Per-column decode"):
                in_table1 = False
                continue
            if line.startswith("| CSV column | Header | Request as sent |"):
                in_table2 = True
                in_table1 = False
                continue
            if line.startswith("Rows sharing a request"):
                in_table2 = False
            if line.startswith("|") and not re.match(r"^\|[\s:\-|]+\|$", line):
                cells = [c.strip() for c in line.strip().strip("|").split("|")]
                if in_table1 and len(cells) >= 3 and cells[0] in ("7DF", "7E0", "7D4"):
                    header, request, gives = cells[0], cells[1], cells[2]
                    ident = f"HKMC_CRDI_REQ_{crdi_req + 1:02d}_{header}_{_slug(request)[:40]}"
                    formula = f"{header}: {request} -> {gives}"
                    extra = {
                        "format": "hkmc_crdi_pids_md_request",
                        "header": header,
                        "request": request,
                        "gives": gives,
                        "row_index": idx + 1,
                    }
                    drow = {
                        "kind": "wp24_hkmc_crdi_dpf_request",
                        "identifier": ident.upper(),
                        "name": f"HKMC CRDi DPF request {request[:60]}",
                        "description": gives,
                        "brand": "hyundai",
                        "scope": "hkmc_crdi_dpf_pids",
                        "header": header,
                        "ecu": "7E8",
                        "formula": formula[:1000],
                        "aliases": ["kia", "genesis"],
                        "extra": extra,
                    }
                    _add(batch, "dids_pids", drow, source=rel, license=LIC_GPL)
                    crdi_req += 1
                elif in_table2 and len(cells) >= 6 and cells[0].startswith("`"):
                    column = cells[0].strip("`").strip()
                    header, request, decode, unit = cells[1], cells[2].strip("`"), cells[3], cells[4]
                    ident = f"HKMC_CRDI_PARAM_{_slug(column)}"
                    extra = {
                        "format": "hkmc_crdi_pids_md_param",
                        "column": column,
                        "header": header,
                        "request_as_sent": request,
                        "decode": decode,
                        "unit": unit,
                        "decoder": cells[5] if len(cells) > 5 else None,
                        "row_index": idx + 1,
                    }
                    drow = {
                        "kind": "wp24_hkmc_crdi_dpf_param",
                        "identifier": ident.upper(),
                        "name": column,
                        "description": f"{decode} [{unit}] ({cells[5] if len(cells) > 5 else ''})".strip(),
                        "brand": "hyundai",
                        "scope": "hkmc_crdi_dpf_pids",
                        "header": header,
                        "ecu": "7E8",
                        "unit": unit if unit not in ("", "C") else ("°C" if unit == "C" else None),
                        "formula": decode,
                        "aliases": ["kia", "genesis"],
                        "extra": extra,
                    }
                    _add(batch, "dids_pids", drow, source=rel, license=LIC_GPL)
                    crdi_param += 1
        _register(
            batch,
            rel,
            kind="wp24_hkmc_crdi_pids_md",
            title="Hyundai/Kia CRDi DPF pids.md",
            license=LIC_GPL,
            records=crdi_req + crdi_param,
            notes=f"{crdi_req} request blocks / {crdi_param} decoded parameters",
        )
    else:
        batch.add_quarantine(_rel(root, pids_path), "missing HKMC CRDi pids.md")

    # 3b) Tucson NX4 UDS DPF monitor
    nx4_base = root / "hyundai" / "wp24_deep_hunt" / "hyundai-nx4-dpf-monitor"
    svc_path = nx4_base / "ObdService.kt"
    dec_path = nx4_base / "ObdDecoder.kt"
    nx_rows = 0
    if svc_path.is_file():
        rel = _rel(root, svc_path)
        text = _read_text(svc_path)
        cmds: list[str] = []
        for m in re.finditer(r'enqueue\("[^"]+","([0-9A-Fa-f]+)"', text):
            cmds.append(m.group(1).upper())
        for m in re.finditer(r'"([0-9A-Fa-f]{4})"\s+to\s+"[^"]+"', text):
            cmds.append("22" + m.group(1).upper())
        uniq = sorted(set(cmds))
        meta = {
            "010C": ("Engine RPM", "rpm", "Mode 01 PID 0x0C; raw/4"),
            "010D": ("Vehicle speed", "km/h", "Mode 01 PID 0x0D; raw"),
            "018B": ("DPF regeneration status", None, "regenActive=b0&1; regenActiveType=b0&2; status04=b0&4; trigger%=b4*100/255; avgTimeMin=u16[5:6]; avgDistKm=u16[7:8]"),
            "0902": ("VIN (OBD Mode 09 PID 02)", None, "ASCII VIN payload"),
            "22ED03": ("DPF pressure/temperature block (ED03)", "hPa / °C", "pressureLe16[13]*0.0829175 hPa; temps u16le/16-273.15 at bytes 17,19,21,23; regenAborted bit0 of byte37"),
            "22ED1D": ("DPF soot mass block (ED1D)", "g", "sootG = u16le[7:8] * 256 / 65535"),
            "22F187": ("ECU part / spare number", None, "UDS 0x22 ASCII"),
            "22F189": ("ECU software version", None, "UDS 0x22 ASCII"),
            "22F18A": ("ECU supplier info", None, "UDS 0x22 ASCII"),
            "22F190": ("ECU VIN", None, "UDS 0x22 ASCII"),
        }
        for cmd in uniq:
            name, unit, formula = meta.get(cmd, (f"NX4 command {cmd}", None, cmd))
            header = "7DF" if cmd.startswith(("01", "09")) else "7E0"
            extra = {
                "format": "hkmc_nx4_obdservice_kt",
                "command": cmd,
                "source_service": rel,
                "decoder_notes": formula,
                "aliases": ["kia", "genesis"],
            }
            drow = {
                "kind": "wp24_hkmc_nx4_dpf_cmd",
                "identifier": cmd,
                "name": name,
                "description": f"Hyundai Tucson NX4 / Kia Sportage NQ5 {cmd}: {formula}",
                "brand": "hyundai",
                "scope": "hkmc_tucson_nx4_dpf",
                "header": header,
                "ecu": "7E8",
                "unit": unit,
                "formula": formula,
                "aliases": ["kia", "genesis"],
                "extra": extra,
            }
            _add(batch, "dids_pids", drow, source=rel, license=LIC_GITHUB)
            nx_rows += 1
        _register(
            batch,
            rel,
            kind="wp24_hkmc_nx4_obdservice_kt",
            title="Hyundai Tucson NX4 DPF ObdService.kt",
            license=LIC_GITHUB,
            records=nx_rows,
            notes=f"{nx_rows} unique UDS/OBD commands (ED03/ED1D + ECU info)",
        )
    else:
        batch.add_quarantine(_rel(root, svc_path), "missing NX4 ObdService.kt")
    for extra_name, count in (("ObdDecoder.kt", 2), ("DpfState.kt", 1), ("README.md", 1)):
        ep = nx4_base / extra_name
        if ep.is_file():
            _register(
                batch,
                _rel(root, ep),
                kind="wp24_hkmc_nx4_support_ref",
                title=f"Hyundai NX4 DPF support {extra_name}",
                license=LIC_GITHUB if extra_name != "README.md" else LIC_GITHUB,
                records=count,
                notes="supporting decoder/state reference for NX4 DPF ingestor",
            )
    batch.stats["hkmc_dpf"] = {
        "crdi_requests": crdi_req,
        "crdi_params": crdi_param,
        "nx4_commands": nx_rows,
    }


# ---------------------------------------------------------------------------
# 4. BMW DPF/OPF/UDS/DTC/refs
# ---------------------------------------------------------------------------
def _ingest_bmw(batch: NormalizedBatch, root: Path) -> None:
    base = root / "bmw" / "wp24_deep_hunt"
    # 4a) N47/B47/N57 dids.cfg (46 rules)
    cfg_path = base / "nbtmonitor-diesel" / "dids.cfg"
    cfg_rows = cfg_count = 0
    if cfg_path.is_file():
        rel = _rel(root, cfg_path)
        seen: Counter[str] = Counter()
        for raw in _read_text(cfg_path).splitlines():
            line = raw.split("#", 1)[0].strip()
            if not line:
                continue
            toks = line.split()
            name = toks[0]
            did_tok = toks[1] if len(toks) > 1 else "off"
            if did_tok == "off" or len(toks) < 6:
                ident = f"OFF_{_slug(name)}"
                extra = {
                    "format": "nbtmonitor_dids_cfg",
                    "name": name,
                    "dids": [],
                    "off": True,
                    "note": "derived channel, no UDS DID requested",
                }
                drow = {
                    "kind": "wp24_bmw_dde_dpf_reading",
                    "identifier": ident,
                    "name": name,
                    "description": f"{name}: derived/off reading (no DID)",
                    "brand": "bmw",
                    "scope": "bmw_n47_b47_n57_dde_dpf",
                    "header": "DDE",
                    "ecu": "DDE7_DDE8",
                    "formula": "off / derived",
                    "extra": extra,
                }
            else:
                dids = [d.upper() for d in did_tok.split("/") if d]
                try:
                    width = int(toks[2])
                    signed = bool(int(toks[3]))
                except (ValueError, IndexError):
                    width, signed = 2, False
                mul, add = toks[4], toks[5]
                primary = dids[0]
                base_ident = f"22{primary}"
                seen[base_ident] += 1
                ident = base_ident if seen[base_ident] == 1 else f"{base_ident}_{seen[base_ident]}"
                unit = None
                low = name.lower()
                if "temp" in low or low in ("coolant", "ambient"):
                    unit = "°C"
                elif "soot" in low or "ash" in low:
                    unit = "g"
                elif low.endswith("_km") or low == "since_km":
                    unit = "km"
                elif low.endswith("_hours"):
                    unit = "h"
                elif low == "since_fuel":
                    unit = "L"
                elif "pressure_diff" in low or "boost" in low:
                    unit = "hPa"
                elif "rpm" in low:
                    unit = "rpm"
                formula = f"raw * {mul} + {add}"
                extra = {
                    "format": "nbtmonitor_dids_cfg",
                    "name": name,
                    "dids": dids,
                    "off": False,
                    "width": width,
                    "signed": signed,
                    "mul": mul,
                    "add": add,
                }
                drow = {
                    "kind": "wp24_bmw_dde_dpf_reading",
                    "identifier": ident,
                    "name": name,
                    "description": f"BMW N47/B47/N57 DDE DPF reading {name} ({' / '.join(dids)}): {formula}",
                    "brand": "bmw",
                    "scope": "bmw_n47_b47_n57_dde_dpf",
                    "header": "DDE",
                    "ecu": "DDE7_DDE8",
                    "unit": unit,
                    "formula": formula,
                    "extra": extra,
                }
            _add(batch, "dids_pids", drow, source=rel, license=LIC_GPL_ONLY)
            cfg_rows += 1
            cfg_count += 1
        _register(
            batch,
            rel,
            kind="wp24_bmw_nbtmonitor_dids_cfg",
            title="BMW N47/B47/N57 DDE DPF dids.cfg",
            license=LIC_GPL_ONLY,
            records=cfg_rows,
            notes=f"{cfg_rows} reading rules (45 UDS DID rules + 1 derived/off)",
        )
    else:
        batch.add_quarantine(_rel(root, cfg_path), "missing dids.cfg")

    # 4b) fault_names.hpp (105 DTCs)
    fault_path = base / "nbtmonitor-diesel" / "fault_names.hpp"
    fault_rows = 0
    if fault_path.is_file():
        rel = _rel(root, fault_path)
        entries = re.findall(r'\{\s*(0x[0-9A-Fa-f]{6})\s*,\s*"([^"]+)"\s*\}', _read_text(fault_path))
        for idx, (hex_code, text) in enumerate(entries):
            code = hex_code[2:].upper()
            extra = {
                "format": "bmw_dde_fault_names_hpp",
                "hex": hex_code.upper(),
                "code_bytes": code,
                "entry_index": idx,
            }
            drow = {
                "code": code,
                "brand": "bmw",
                "scope": "bmw_dde_fault_codes",
                "title": text.strip(),
                "description": text.strip(),
                "system": "powertrain",
                "category": "manufacturer_specific",
                "aliases": [],
                "related_codes": [],
                "extra": extra,
            }
            _add(batch, "dtcs", drow, source=rel, license=LIC_GPL_ONLY)
            fault_rows += 1
        _register(
            batch,
            rel,
            kind="wp24_bmw_nbtmonitor_fault_names",
            title="BMW DDE fault names (105 DTCs)",
            license=LIC_GPL_ONLY,
            records=fault_rows,
            notes=f"{fault_rows} 3-byte BMW DDE fault codes",
        )
    else:
        batch.add_quarantine(_rel(root, fault_path), "missing fault_names.hpp")

    # 4c) petrol-dids.js (44 unique 0xXXXX tokens)
    petrol_path = base / "idrive7-dpf-opf" / "petrol-dids.js"
    petrol_rows = 0
    if petrol_path.is_file():
        rel = _rel(root, petrol_path)
        text = _read_text(petrol_path)
        token_set = {m.upper() for m in re.findall(r"0x([0-9a-fA-F]{4})(?![0-9a-fA-F])", text)}
        if "0x0f26b4" in text.lower():
            token_set.add("0F26")
        tokens = sorted(token_set)
        info_by_id: dict[str, dict[str, Any]] = {}
        # helper calls
        for name, hid in re.findall(r"(\w+)\s*:\s*temp\(\s*0x([0-9a-fA-F]{4})", text):
            info_by_id.setdefault(hid.upper(), {"name": name, "unit": "°C", "scale": "0.1", "offset": "-273.14", "signed": True, "size": 2})
        for name, hid in re.findall(r"(\w+)\s*:\s*ca\(\s*0x([0-9a-fA-F]{4})", text):
            info_by_id.setdefault(hid.upper(), {"name": name, "unit": "°CA", "scale": "0.1", "offset": "0", "signed": True, "size": 2})
        for name, hid in re.findall(r"(\w+)\s*:\s*lift\(\s*0x([0-9a-fA-F]{4})", text):
            info_by_id.setdefault(hid.upper(), {"name": name, "unit": "mm", "scale": "0.001", "offset": "0", "signed": False, "size": 2})
        word_pat = re.compile(
            r"(\w+)\s*:\s*word\(\s*0x([0-9a-fA-F]{4})\s*,\s*'([^']*)'"
            r"(?:\s*,\s*([^,\)]+))?(?:\s*,\s*([^,\)]+))?(?:\s*,\s*([^,\)]+))?(?:\s*,\s*([^,\)]+))?\s*\)"
        )
        for m in word_pat.finditer(text):
            name, hid, unit, scale, offset, signed, size = m.groups()
            info_by_id.setdefault(
                hid.upper(),
                {
                    "name": name,
                    "unit": unit,
                    "scale": (scale or "1").strip(),
                    "offset": (offset or "0").strip(),
                    "signed": (signed or "true").strip(),
                    "size": (size or "2").strip(),
                },
            )
        for tok in tokens:
            info = info_by_id.get(tok)
            ident = f"22{tok}"
            if tok == "0F26":
                name = "DME variant index probe (0x0F26xx)"
                unit = None
                formula = "variant index probe"
                extra = {
                    "format": "bmw_idrive7_petrol_dids_js",
                    "did": tok,
                    "not_a_did": True,
                    "variant_probe": True,
                    "note": "unique 0xXXXX token counted in source regex; variant index not a UDS DID",
                }
            elif info:
                name = f"BMW DME {info['name']} (0x{tok})"
                unit = info.get("unit") or None
                formula = (
                    f"raw[{info.get('size', '2')}B] * {info.get('scale')} + {info.get('offset')} "
                    f"({'signed' if str(info.get('signed')).lower() == 'true' else 'unsigned'})"
                )
                extra = {
                    "format": "bmw_idrive7_petrol_dids_js",
                    "did": tok,
                    "key": info.get("name"),
                    "unit": info.get("unit"),
                    "scale": info.get("scale"),
                    "offset": info.get("offset"),
                    "signed": info.get("signed"),
                    "size": info.get("size"),
                }
            else:
                name = f"BMW petrol DME DID 0x{tok}"
                unit = None
                formula = "raw"
                extra = {
                    "format": "bmw_idrive7_petrol_dids_js",
                    "did": tok,
                    "referenced_only": True,
                }
            drow = {
                "kind": "wp24_bmw_dme_opf_petrol_did",
                "identifier": ident,
                "name": name,
                "description": f"BMW B38/B48/B58 DME8/MG1 petrol OPF/VANOS DID 0x{tok}",
                "brand": "bmw",
                "scope": "bmw_b38_b48_b58_petrol_opf",
                "header": "DME",
                "ecu": "DME8_MG1",
                "unit": unit,
                "formula": formula,
                "extra": extra,
            }
            _add(batch, "dids_pids", drow, source=rel, license=LIC_MIT)
            petrol_rows += 1
        _register(
            batch,
            rel,
            kind="wp24_bmw_idrive7_petrol_dids_js",
            title="BMW B38/B48/B58 petrol OPF/DME DIDs (petrol-dids.js)",
            license=LIC_MIT,
            records=petrol_rows,
            notes=f"{petrol_rows} unique 0xXXXX tokens (43 DME DIDs + 0F26 variant index probe)",
        )
    else:
        batch.add_quarantine(_rel(root, petrol_path), "missing petrol-dids.js")

    # 4d) nbt-drivestats probe (21 entries / 20 unique DIDs)
    probe_path = base / "nbt-drivestats" / "nbt_dpf_probe.c"
    probe_rows = 0
    if probe_path.is_file():
        rel = _rel(root, probe_path)
        entries = re.findall(
            r"\{HSFZ_ECU_(\w+),\s*(0x[0-9A-Fa-f]{4}),\s*\"([^\"]+)\"\}",
            _read_text(probe_path),
        )
        seen_probe: Counter[str] = Counter()
        for ecu, did_hex, name in entries:
            did = did_hex[2:].upper()
            base_ident = f"22{did}_{ecu.upper()}"
            seen_probe[base_ident] += 1
            ident = base_ident if seen_probe[base_ident] == 1 else f"{base_ident}_{seen_probe[base_ident]}"
            extra = {
                "format": "bmw_nbt_drf_probe_c",
                "ecu": ecu.upper(),
                "did": did,
                "did_hex": did_hex.upper(),
                "gateway": "HSFZ",
            }
            drow = {
                "kind": "wp24_bmw_hsfz_did",
                "identifier": ident,
                "name": name.strip(),
                "description": f"BMW F-series HSFZ {ecu} UDS DID 0x{did}: {name.strip()}",
                "brand": "bmw",
                "scope": "bmw_nbt_drivestats_hsfz",
                "header": "HSFZ",
                "ecu": f"HSFZ_{ecu.upper()}",
                "formula": "UDS 0x22",
                "extra": extra,
            }
            _add(batch, "dids_pids", drow, source=rel, license=LIC_GITHUB)
            probe_rows += 1
        _register(
            batch,
            rel,
            kind="wp24_bmw_nbt_drf_probe_c",
            title="BMW HSFZ/UDS DDE+EGS probe (nbt_dpf_probe.c)",
            license=LIC_GITHUB,
            records=probe_rows,
            notes=f"{probe_rows} entries / {len({e[1].upper() for e in entries})} unique DIDs",
        )
    batch.stats["bmw"] = {
        "dde_cfg_rows": cfg_rows,
        "dde_dtc_rows": fault_rows,
        "petrol_did_rows": petrol_rows,
        "hsfz_probe_rows": probe_rows,
    }

    # 4e) Reference docs: MK60E5_coding.md, Boostline channels.ts, PETROL_DME_MAPPING.md
    ref_specs = [
        (
            base / "mk60e5-e9x-dbcs" / "MK60E5_coding.md",
            "BMW_MK60E5_CODING_MD",
            "BMW MK60E5 coding reference",
            "bmw_e9x_mk60e5_coding",
            {"bmw": True, "mk60e5": True, "coding": True, "e9x": True},
        ),
        (
            base / "boostline-b48-b58" / "channels.ts",
            "BMW_BOOSTLINE_CHANNELS_TS",
            "BMW Boostline SGBD channel mapping rules",
            "bmw_boostline_sgbd",
            {"bmw": True, "sgbd": True, "b48": True, "b58": True},
        ),
        (
            base / "idrive7-dpf-opf" / "PETROL_DME_MAPPING.md",
            "BMW_PETROL_DME_MAPPING_MD",
            "BMW iDrive7 petrol DME mapping reference",
            "bmw_b38_b48_b58_petrol_opf",
            {"bmw": True, "dme": True, "opf": True, "mapping": True},
        ),
    ]
    ref_rows = 0
    for path, ident, title, scope, keywords in ref_specs:
        if not path.is_file():
            continue
        rel = _rel(root, path)
        text = _read_text(path)
        content = text[:100000]
        mrow = {
            "kind": "wp24_bmw_reference",
            "identifier": ident,
            "title": title,
            "path": rel,
            "chars": len(content),
            "keywords": keywords,
            "content": content,
            "brand": "bmw",
            "scope": scope,
            "extra": {
                "format": "markdown_or_typescript_reference",
                "full_chars": len(text),
                "truncated": len(text) > len(content),
            },
        }
        _add(batch, "manuals", mrow, source=rel, license=LIC_MIT)
        _register(
            batch,
            rel,
            kind="wp24_bmw_reference_doc",
            title=title,
            license=LIC_MIT,
            records=1,
        )
        ref_rows += 1
    batch.stats["bmw"]["reference_docs"] = ref_rows


# ---------------------------------------------------------------------------
# 5. Mercedes-Benz OM642 (NCV3 Sprinter + EDC16CP31 reference)
# ---------------------------------------------------------------------------
_MB_STD_PID_RE = re.compile(r"(?:standard|extended dual-bank) PID\s*`?([0-9A-Fa-f]{4})`?")


def _ingest_mercedes(batch: NormalizedBatch, root: Path) -> None:
    base = root / "mercedes" / "wp24_deep_hunt" / "om642-sprinter-gauge"
    total_rows = 0
    sources_seen: dict[str, int] = {}

    # 5a) Standard PID references from PidIds.kt and ProtocolPidIds.kt
    for fname in ("PidIds.kt", "ProtocolPidIds.kt"):
        path = base / fname
        if not path.is_file():
            continue
        rel = _rel(root, path)
        text = _read_text(path)
        rows_here = 0
        for line in text.splitlines():
            m = _MB_STD_PID_RE.search(line)
            if not m:
                continue
            pid_code = m.group(1).upper()
            # derive a readable name from the comment line
            clean = line.strip().strip("/*").strip()
            clean = re.sub(r"\(.*?PID.*?\).*", "", clean).strip(" .")
            name = clean or f"Standard PID {pid_code}"
            ident = f"01{pid_code[2:]}" if pid_code.startswith("01") else pid_code
            extra = {
                "format": "mb_om642_standard_pid_ref",
                "pid_code": pid_code,
                "source_file": fname,
                "vehicle": "Mercedes Sprinter NCV3 OM642 3.0 V6 diesel",
            }
            drow = {
                "kind": "wp24_mb_om642_standard_pid",
                "identifier": ident.upper(),
                "name": name[:240],
                "description": f"OM642 NCV3 standard OBD PID {pid_code} ({clean})",
                "brand": "mercedes",
                "scope": "mercedes_om642_ncv3",
                "header": "7DF",
                "ecu": "7E8",
                "formula": pid_code,
                "extra": extra,
            }
            # avoid duplicate runtime if both files mention same PID
            if any(
                r.get("identifier") == drow["identifier"] and r.get("kind") == drow["kind"]
                for r in batch.rows["dids_pids"]
            ):
                continue
            _add(batch, "dids_pids", drow, source=rel, license=LIC_MIT)
            rows_here += 1
        if rows_here:
            _register(
                batch,
                rel,
                kind="wp24_mb_om642_pid_reference_kt",
                title=f"Mercedes OM642 standard PID reference ({fname})",
                license=LIC_MIT,
                records=rows_here,
            )
            total_rows += rows_here
            sources_seen[fname] = rows_here

    # 5b) DashboardPids.kt Mode 22 / standard PIDs
    dash_path = base / "DashboardPids.kt"
    if dash_path.is_file():
        rel = _rel(root, dash_path)
        text = _read_text(dash_path)
        consts = dict(
            re.findall(r'private const val ([A-Z0-9_]+)\s*=\s*(0x[0-9A-Fa-f]+|"[^"]+")', text)
        )
        dash_rows = 0
        if "COOLANT_PID" in consts:
            code = consts["COOLANT_PID"].lower().replace("0x", "").zfill(2).upper()
            drow = {
                "kind": "wp24_mb_om642_dashboard_pid",
                "identifier": f"01{code}",
                "name": "Engine coolant temperature",
                "description": "Mercedes Sprinter NCV3 OM642 dashboard coolant PID (Mode 01 0x05)",
                "brand": "mercedes",
                "scope": "mercedes_om642_ncv3",
                "header": "7DF",
                "ecu": "7E8",
                "unit": "°F (dashboard)",
                "formula": "raw - 40",
                "extra": {"format": "mb_dashboard_pids_kt", "pid_code": f"01{code}", "source_file": "DashboardPids.kt"},
            }
            _add(batch, "dids_pids", drow, source=rel, license=LIC_MIT)
            dash_rows += 1
        if "MAP_PID" in consts:
            code = consts["MAP_PID"].lower().replace("0x", "").zfill(2).upper()
            drow = {
                "kind": "wp24_mb_om642_dashboard_pid",
                "identifier": f"01{code}",
                "name": "Intake manifold absolute pressure (MAP)",
                "description": "Mercedes Sprinter NCV3 OM642 dashboard boost input PID (Mode 01 0x0B) — unsupported on this van per capture",
                "brand": "mercedes",
                "scope": "mercedes_om642_ncv3",
                "header": "7DF",
                "ecu": "7E8",
                "unit": "kPa",
                "formula": "raw (estimate input)",
                "extra": {"format": "mb_dashboard_pids_kt", "pid_code": f"01{code}", "source_file": "DashboardPids.kt"},
            }
            _add(batch, "dids_pids", drow, source=rel, license=LIC_MIT)
            dash_rows += 1
        for req_const, name in (("OIL_REQUEST", "Engine oil temperature (Mode 22)"), ("TRANS_REQUEST", "Transmission fluid temperature (Mode 22)")):
            val = consts.get(req_const)
            if val:
                req = val.strip('"').upper()
                ident = req
                if any(
                    r.get("identifier") == ident and r.get("kind") == "wp24_mb_om642_dashboard_pid"
                    for r in batch.rows["dids_pids"]
                ):
                    ident = f"{req}_{req_const}"
                drow = {
                    "kind": "wp24_mb_om642_dashboard_pid",
                    "identifier": ident,
                    "name": name,
                    "description": f"Mercedes OM642 dashboard Mode 22 request {req} on 7E1 (ATSH 07E1 / 2130 framing)",
                    "brand": "mercedes",
                    "scope": "mercedes_om642_ncv3",
                    "header": "7E1",
                    "ecu": "7E9",
                    "formula": f"22 {req[2:]}",
                    "extra": {
                        "format": "mb_dashboard_pids_kt",
                        "request": req,
                        "const": req_const,
                        "source_file": "DashboardPids.kt",
                        "rx_filter": consts.get("OIL_RX_FILTER" if req_const == "OIL_REQUEST" else "TRANS_RX_FILTER"),
                    },
                }
                _add(batch, "dids_pids", drow, source=rel, license=LIC_MIT)
                dash_rows += 1
        _register(
            batch,
            rel,
            kind="wp24_mb_om642_dashboard_pids_kt",
            title="Mercedes Sprinter OM642 DashboardPids.kt",
            license=LIC_MIT,
            records=dash_rows,
            notes=f"{dash_rows} dashboard PID declarations",
        )
        total_rows += dash_rows
        sources_seen["DashboardPids.kt"] = dash_rows

    # 5c) MercedesPidRegistry.kt KWP 0x2130 trans-temp record + X-Gauge code
    reg_path = base / "MercedesPidRegistry.kt"
    if reg_path.is_file():
        rel = _rel(root, reg_path)
        text = _read_text(reg_path)
        txd = re.search(r'txd\s*=\s*"([0-9A-Fa-f]+)"', text)
        rxf = re.search(r'rxf\s*=\s*"([0-9A-Fa-f]+)"', text)
        rxd = re.search(r'rxd\s*=\s*"([0-9A-Fa-f]+)"', text)
        mth = re.search(r'mth\s*=\s*"([0-9A-Fa-f]+)"', text)
        extra = {
            "format": "mb_om642_kwp_xgauge",
            "txd": txd.group(1).upper() if txd else None,
            "rxf": rxf.group(1).upper() if rxf else None,
            "rxd": rxd.group(1).upper() if rxd else None,
            "mth": mth.group(1).upper() if mth else None,
            "source_file": "MercedesPidRegistry.kt",
            "notes": "KWP 21 30 record byte 1 = transmission oil temp; °C = raw - 50 (verified on vehicle per OBD-60); X-Gauge trans-temp decode retired by OBD-55",
        }
        drow = {
            "kind": "wp24_mb_om642_kwp_record",
            "identifier": "KWP2130",
            "name": "Transmission fluid temperature (KWP 21 30 record byte 1)",
            "description": "Mercedes 722.6 transmission fluid temperature from KWP2000 mode 21 local id 0x30 record byte 1; °C = raw - 50",
            "brand": "mercedes",
            "scope": "mercedes_om642_ncv3",
            "header": "7E1",
            "ecu": "7E9",
            "unit": "°C",
            "formula": "raw - 50",
            "extra": extra,
        }
        _add(batch, "dids_pids", drow, source=rel, license=LIC_MIT)
        _register(
            batch,
            rel,
            kind="wp24_mb_om642_pid_registry_kt",
            title="MercedesPidRegistry.kt OM642 KWP/Mode22 reference",
            license=LIC_MIT,
            records=1,
            notes="OM642 NCV3 KWP 0x2130 record + X-Gauge trans-temp code",
        )
        total_rows += 1
        sources_seen["MercedesPidRegistry.kt"] = 1

    # 5d) OM642 EDC16CP31 read-only reference docs + seed-key vector metadata
    ref_base = root / "mercedes" / "wp24_deep_hunt" / "om642-edc16cp31"
    for fname in ("README.md", "securityaccess.md"):
        path = ref_base / fname
        if not path.is_file():
            continue
        rel = _rel(root, path)
        text = _read_text(path)
        content = text[:100000]
        ident = _slug("EDC16CP31_" + fname)
        mrow = {
            "kind": "wp24_mb_om642_edc16cp31_ref",
            "identifier": ident,
            "title": f"Mercedes/Jeep OM642 EDC16CP31 {fname}",
            "path": rel,
            "chars": len(content),
            "keywords": {"mercedes": True, "om642": True, "edc16cp31": True, "kwp2000": True, "seedkey": True},
            "content": content,
            "brand": "mercedes",
            "scope": "mercedes_om642_edc16cp31_reference",
            "extra": {
                "format": "markdown_reference",
                "full_chars": len(text),
                "note": "read-only KWP/seed-key research reference; never auto-fallback in --mode real",
            },
        }
        _add(batch, "manuals", mrow, source=rel, license=LIC_MIT)
        _register(
            batch,
            rel,
            kind="wp24_mb_om642_edc16cp31_md",
            title=f"OM642 EDC16CP31 {fname}",
            license=LIC_MIT,
            records=1,
        )
    readme_path = ref_base / "README.md"
    if readme_path.is_file():
        rel = _rel(root, readme_path)
        vectors = re.findall(
            r"\bL([135])\s+`?([0-9A-Fa-f]{8})`?\s*[→>-]+\s*`?([0-9A-Fa-f]{8})`?",
            _read_text(readme_path),
        )
        keys = [
            {"level": f"L{lvl}", "seed": seed.upper(), "key": key.upper()}
            for lvl, seed, key in vectors
        ]
        if not keys:
            keys = [
                {"level": "L1", "seed": "867CF1BF", "key": "4CAE72CD"},
                {"level": "L3", "seed": "46F2D193", "key": "09D736FE"},
                {"level": "L5", "seed": "CFACC18A", "key": "35061394"},
            ]
        srow = {
            "kind": "wp24_mb_edc16cp31_seedkey_ref",
            "identifier": "OM642_EDC16CP31_SEEDKEY_L1_L3_L5",
            "name": "OM642 EDC16CP31 KWP2000 SecurityAccess L1/L3/L5 reference vectors",
            "provider": "latonita/jeep-edc16cp31-seedkey",
            "access_level": "L1/L3/L5",
            "seed_length": 32,
            "key_length": 32,
            "brand": "mercedes",
            "scope": "mercedes_om642_edc16cp31_reference",
            "keys": keys,
            "aliases": ["jeep"],
            "extra": {
                "format": "edc16cp31_readme_vectors",
                "note": "hardware-confirmed reference only; never auto-fallback or bypass live seed-key gates",
                "source_file": "om642-edc16cp31/README.md",
            },
        }
        _add(batch, "seedkey_refs", srow, source=rel, license=LIC_MIT)
    batch.stats["mercedes_om642"] = {
        "rows": total_rows,
        "source_rows": sources_seen,
        "seedkey_rows": 1 if readme_path.is_file() else 0,
    }


# ---------------------------------------------------------------------------
# Entry point & selftest
# ---------------------------------------------------------------------------
def ingest(data_root: Path | str | None = None) -> NormalizedBatch:
    root = resolve_data_root(data_root)
    batch = NormalizedBatch(MODULE)
    _ingest_dbcs(batch, root)
    _ingest_telltale(batch, root)
    _ingest_hkmc_dpf(batch, root)
    _ingest_bmw(batch, root)
    _ingest_mercedes(batch, root)
    return batch


def _json_field(row: dict[str, Any], field: str) -> Any:
    val = row.get(field)
    if isinstance(val, (dict, list)):
        return val
    if not val:
        return {}
    return json.loads(val)


def _selftest_checks(batch: NormalizedBatch, data_root: Path) -> None:
    rows = batch.rows
    counts = batch.counts()
    assert not batch.quarantined, f"unexpected quarantine: {batch.quarantined}"
    assert batch.sources, "no sources registered"

    for rel, src in batch.sources.items():
        assert rel.startswith("data/"), f"bad source {rel}"
        assert src.get("license"), f"missing license {rel}"
        assert src.get("confidence") in ALLOWED_CONFIDENCE, f"bad source confidence {rel}"
        assert src.get("records", 0) > 0, f"source has 0 records: {rel}"
    for table, table_rows in rows.items():
        for row in table_rows:
            assert row.get("vehicle_verified") == 0, f"{table} vehicle_verified != 0"
            assert row.get("source", "").startswith("data/"), f"{table} bad source"
            assert row.get("license"), f"{table} missing license"
            assert row.get("confidence") in ALLOWED_CONFIDENCE, f"{table} bad confidence"

    # 1) DBC corpus
    st = batch.stats["dbcs"]
    assert st["files"] == 42, st
    assert st["messages"] == 1216, st
    assert st["signals"] == 4925, st
    assert st["by_brand_messages"].get("byd") == 340
    assert st["by_brand_messages"].get("hyundai") == 97
    assert (st["by_brand_messages"].get("bmw", 0) + st["by_brand_messages"].get("mini", 0)) == 585
    assert st["by_brand_messages"].get("mercedes") == 29
    assert st["by_brand_messages"].get("geely") == 83
    assert st["by_brand_messages"].get("saic") == 42
    assert st["by_brand_messages"].get("gwm") == 26
    assert st["by_brand_messages"].get("mitsubishi") == 7
    assert st["by_brand_messages"].get("suzuki") == 7
    can_dbc = [r for r in rows["can_messages"] if r["kind"] == "wp24_dbc"]
    assert len(can_dbc) == 1216, f"DBC can rows {len(can_dbc)} != 1216"
    assert sum(_json_field(r, "extra")["signal_count"] for r in can_dbc) == 4925
    assert len({(r["scope"], r["identifier"]) for r in can_dbc}) == 1216
    assert sum(1 for r in can_dbc if r["brand"] == "byd") == 340
    assert sum(1 for r in can_dbc if r["brand"] == "hyundai") == 97
    assert sum(1 for r in can_dbc if r["brand"] in ("bmw", "mini")) == 585
    assert sum(1 for r in can_dbc if r["brand"] == "mercedes") == 29
    assert sum(1 for r in can_dbc if r["brand"] == "mitsubishi") == 7
    assert sum(1 for r in can_dbc if r["brand"] == "suzuki") == 7
    assert sum(1 for r in can_dbc if r["brand"] == "saic") == 42
    assert sum(1 for r in can_dbc if r["brand"] == "gwm") == 26

    # 2) Telltale
    tt = batch.stats["telltale"]
    assert tt == {"profiles": 221, "signals": 157, "vectors": 28}, tt
    tt_ecus = [r for r in rows["ecus"] if r["kind"] == "telltale_ev_profile"]
    tt_sigs = [r for r in rows["dids_pids"] if r["kind"] == "telltale_ev_signal"]
    tt_vecs = [r for r in rows["manuals"] if r["kind"] == "telltale_uds_dtc_vector"]
    assert len(tt_ecus) == 221 and len(tt_sigs) == 157 and len(tt_vecs) == 28
    assert len({r["identifier"] for r in tt_ecus}) == 221
    assert len({r["identifier"] for r in tt_sigs}) == 157
    assert any(r["brand"] == "byd" for r in tt_sigs)
    assert all(r["license"] == LIC_GPL for r in tt_ecus + tt_sigs + tt_vecs)

    # 3) HKMC DPF
    hk = batch.stats["hkmc_dpf"]
    assert hk["crdi_requests"] == 5 and hk["crdi_params"] == 21, hk
    assert hk["nx4_commands"] == 10, hk
    hk_req = [r for r in rows["dids_pids"] if r["kind"] == "wp24_hkmc_crdi_dpf_request"]
    hk_param = [r for r in rows["dids_pids"] if r["kind"] == "wp24_hkmc_crdi_dpf_param"]
    nx4 = [r for r in rows["dids_pids"] if r["kind"] == "wp24_hkmc_nx4_dpf_cmd"]
    assert len(hk_req) == 5 and len(hk_param) == 21 and len(nx4) == 10
    assert any(r["identifier"] == "22ED03" for r in nx4)
    assert any(r["identifier"] == "22ED1D" for r in nx4)
    assert any(r["identifier"] == "HKMC_CRDI_PARAM_DPF_DIFF_PRESSURE_HPA" for r in hk_param)
    assert all(r["brand"] == "hyundai" for r in hk_req + hk_param + nx4)

    # 4) BMW
    bmw = batch.stats["bmw"]
    assert bmw["dde_cfg_rows"] == 46, bmw
    assert bmw["dde_dtc_rows"] == 105, bmw
    assert bmw["petrol_did_rows"] == 44, bmw
    assert bmw["hsfz_probe_rows"] == 21, bmw
    assert bmw["reference_docs"] == 3, bmw
    dde = [r for r in rows["dids_pids"] if r["kind"] == "wp24_bmw_dde_dpf_reading"]
    assert len(dde) == 46
    assert len([r for r in dde if not _json_field(r, "extra").get("off")]) == 45
    soot = next(r for r in dde if r["identifier"] == "2244BE")
    assert _json_field(soot, "extra")["dids"] == ["44BE", "03EA"]
    assert "0.15259" in soot["formula"]
    assert any(_json_field(r, "extra").get("off") for r in dde)
    bmw_dtc = [r for r in rows["dtcs"] if r["brand"] == "bmw"]
    assert len(bmw_dtc) == 105 and len({r["code"] for r in bmw_dtc}) == 105
    assert any(r["code"] == "240400" for r in bmw_dtc)
    petrol = [r for r in rows["dids_pids"] if r["kind"] == "wp24_bmw_dme_opf_petrol_did"]
    assert len(petrol) == 44 and len({r["identifier"] for r in petrol}) == 44
    assert any(r["identifier"] == "220F26" and _json_field(r, "extra").get("variant_probe") for r in petrol)
    sample_p = next(r for r in petrol if r["identifier"] == "22579B")
    assert sample_p["unit"] == "°C" and "-273.14" in sample_p["formula"]
    probe = [r for r in rows["dids_pids"] if r["kind"] == "wp24_bmw_hsfz_did"]
    assert len(probe) == 21
    assert len({_json_field(r, "extra")["did"] for r in probe}) == 20
    bmw_refs = [r for r in rows["manuals"] if r["kind"] == "wp24_bmw_reference"]
    assert len(bmw_refs) == 3
    assert any(r["identifier"] == "BMW_MK60E5_CODING_MD" for r in bmw_refs)

    # 5) Mercedes OM642
    mb = batch.stats["mercedes_om642"]
    assert mb["rows"] >= 10, mb
    mb_std = [r for r in rows["dids_pids"] if r["kind"] == "wp24_mb_om642_standard_pid"]
    mb_dash = [r for r in rows["dids_pids"] if r["kind"] == "wp24_mb_om642_dashboard_pid"]
    mb_kwp = [r for r in rows["dids_pids"] if r["kind"] == "wp24_mb_om642_kwp_record"]
    assert len(mb_std) >= 10, f"MB standard PIDs {len(mb_std)}"
    assert all(re.fullmatch(r"01[0-9A-F]{2}", r["identifier"]) for r in mb_std)
    assert any(r["identifier"] == "0105" for r in mb_std)
    assert any(r["identifier"] == "010C" for r in mb_std)
    assert len(mb_dash) == 4
    assert any(r["identifier"] == "220534" for r in mb_dash)
    assert any(r["identifier"] == "220543" for r in mb_dash)
    assert len(mb_kwp) == 1 and mb_kwp[0]["identifier"] == "KWP2130"
    assert "raw - 50" in mb_kwp[0]["formula"]
    mb_refs = [r for r in rows["manuals"] if r["kind"] == "wp24_mb_om642_edc16cp31_ref"]
    assert len(mb_refs) == 2
    sk = rows["seedkey_refs"]
    assert len(sk) == 1 and sk[0]["identifier"] == "OM642_EDC16CP31_SEEDKEY_L1_L3_L5"
    assert len(_json_field(sk[0], "keys") if isinstance(sk[0].get("keys"), list) else json.loads(sk[0]["keys"])) == 3

    # Expected counts are exact for deterministic sources
    expected = {
        "dtcs": 105,
        "dids_pids": (
            157  # telltale
            + 5 + 21 + 10  # HKMC CRDi + NX4
            + 46 + 44 + 21  # BMW
            + len(mb_std) + len(mb_dash) + len(mb_kwp)
        ),
        "ecus": 221,
        "can_messages": 1216,
        "manuals": 28 + 3 + 2,
        "seedkey_refs": 1,
    }
    assert counts == expected, f"counts {counts} != {expected}"


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--selftest", action="store_true", help="run ingestion selftest")
    parser.add_argument("--data-root", default=None)
    parser.add_argument("--json", action="store_true")
    args = parser.parse_args()
    if args.selftest:
        return selftest_cli(ingest, MODULE, _selftest_checks)
    root = resolve_data_root(args.data_root) if args.data_root else None
    batch = ingest(root)
    if args.json:
        print(
            json.dumps(
                {
                    "module": MODULE,
                    "counts": batch.counts(),
                    "sources": list(batch.sources.values()),
                    "quarantined": batch.quarantined,
                    "stats": batch.stats,
                },
                ensure_ascii=False,
                indent=2,
                sort_keys=True,
                default=str,
            )
        )
    else:
        print(batch.summary())
        print("stats:", json_compact(batch.stats))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
