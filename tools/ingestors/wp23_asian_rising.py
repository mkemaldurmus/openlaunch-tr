#!/usr/bin/env python3
"""WP23 ingestor: Asian OEMs (Hyundai/Kia, Toyota, Honda, Mazda, Suzuki)
and rising TR-market brands (Chery/Jaecoo, MG/SAIC, BYD) deep-hunt corpora.

Read-only offline ingestion with Python standard library only.  No upstream
``data/`` bytes are modified, nothing is fetched from the network, no upstream
Java/Kotlin/Go/Python code is executed (sources are inspected with ``ast``/
regex/JSON/CSV/XML only), and every row goes through ``NormalizedBatch`` with
explicit ``source`` / ``license`` / ``confidence="imported_unverified"`` and
``vehicle_verified=0``.

Corpora (all under gitignored ``data/``):
  * ``hyundai/gds4all/decrypted_xef``      2,975 systemtree XMLs -> ``routines``
    (24,779 non-empty ``actuationtestnode`` + 7,923 ``addfunction``; payloads
    kept as hex reference only with ``safety_class="routine_ref_only"``;
    brand split from ``vehiclesdata_HME/KME.xml`` ecucode prefixes, matching
    the existing ``honda_hkmc.py`` rule).
  * ``rising/wp23_deep_hunt``              Jaecoo J7 DBC, MG Torque PID CSVs,
    MG EV charger DBCs, BYD DBCs and BYD Java mode-22 PIDs.
  * ``hyundai/wp23_deep_hunt``             Ioniq 5 E-GMP DBC, UDT scan table,
    Suzuki SDS JSON, 9 UDT ``.dtc`` dictionaries and repair hints JSON.
  * ``toyota/wp23_deep_hunt``              BETSY DtcMeaning/generic DTCs/
    PROTOCOL/temperature vectors, TSS2 radar CAN IDs, Mazda 6th-gen DBCs and
    Mazda 3 UDS CSV.
  * ``honda/wp23_deep_hunt``               Civic FL5 signals CSV + JSON
    metadata and Accord 2003/2007 research DBCs.

CLI::

    python3 -B tools/ingestors/wp23_asian_rising.py --selftest
    python3 -B tools/ingestors/wp23_asian_rising.py --json > /tmp/out.json
"""

from __future__ import annotations

import csv
import io
import json
import re
import sys
import time
import xml.etree.ElementTree as ET
from collections import Counter, defaultdict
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
except ImportError:  # direct script execution
    sys.path.insert(0, str(Path(__file__).resolve().parent))
    from common import (  # type: ignore
        ALLOWED_CONFIDENCE,
        NormalizedBatch,
        json_compact,
        resolve_data_root,
        selftest_cli,
    )

MODULE = "wp23_asian_rising"
CONF = "imported_unverified"

# License labels (kept consistent with existing ingestors / WP23 docs).
LIC_UNSPEC = "unspecified"  # gds4all matches honda_hkmc.py (no license file)
LIC_UNLIC_GH = "unlicensed-public-github"
LIC_UNLIC_GIST = "unlicensed-public-gist"
LIC_APACHE2 = "Apache-2.0"
LIC_GPL3 = "GPL-3.0"
LIC_AGPL3 = "AGPL-3.0"
LIC_MIT = "MIT"
LIC_CC_BY_4 = "CC-BY-4.0"
LIC_CC_BY_SA_4 = "CC-BY-SA-4.0"

# Paths below are relative to the data root (which is ``.../data``);
# source keys are produced by ``_rel`` with the leading ``data/``.
R = "rising/wp23_deep_hunt"
H = "hyundai/wp23_deep_hunt"
T = "toyota/wp23_deep_hunt"
HO = "honda/wp23_deep_hunt"


# ---------------------------------------------------------------------------
# Shared helpers
# ---------------------------------------------------------------------------
def _rel(data_root: Path, path: Path) -> str:
    """Lexical repo-relative ``data/...`` key (never resolves the symlink)."""
    try:
        return "data/" + path.relative_to(data_root).as_posix()
    except ValueError:
        try:
            rel = path.resolve().relative_to(data_root.resolve())
            return "data/" + rel.as_posix()
        except Exception:  # noqa: BLE001
            return "data/" + path.name


def _read_text(path: Path) -> str:
    try:
        return path.read_text(encoding="utf-8-sig")
    except UnicodeDecodeError:
        return path.read_text(encoding="utf-8", errors="replace")


def _register(
    batch: NormalizedBatch,
    rel: str,
    *,
    kind: str,
    title: str,
    license_name: str,
    records: int,
    notes: str | None = None,
) -> None:
    batch.add_source(
        rel,
        kind=kind,
        title=title,
        license=license_name,
        confidence=CONF,
        records=records,
        notes=notes,
    )


def _norm_col(value: Any) -> str:
    return re.sub(r"[^a-z0-9]+", "", str(value or "").strip().strip('"').lower())


def _cell(value: Any) -> str | None:
    if value is None:
        return None
    s = str(value).strip()
    if len(s) >= 2 and s[0] == s[-1] == '"':
        s = s[1:-1].strip()
    return s or None


def _canon_hex(value: str | None) -> str:
    if not value:
        return ""
    s = value.strip().upper()
    if s.startswith("0X"):
        s = s[2:]
    s = re.sub(r"[\s_]+", "", s)
    return s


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


def _json_obj(row: dict[str, Any], field: str) -> dict[str, Any]:
    value = row.get(field)
    if isinstance(value, dict):
        return value
    if not value:
        return {}
    obj = json.loads(value)
    if not isinstance(obj, dict):
        raise AssertionError(f"{field} is not a JSON object")
    return obj


# ---------------------------------------------------------------------------
# DBC parser (handles extended message names + multiplexed signals)
# ---------------------------------------------------------------------------
_DBC_BO_RE = re.compile(r"^BO_\s+(\d+)\s+(\S+)\s*:\s*(\d+)\s+(\S+)\s*$")
_DBC_SG_RE = re.compile(
    r"^\s+SG_\s+([A-Za-z0-9_]+)\s*(?:(M|m\d+M?)\s*)?:\s*"
    r"(\d+)\|(\d+)@(\d)([+-])\s*"
    r"\(([^,]+),([^)]+)\)\s*\[([^|]+)\|([^\]]+)\]\s*"
    r'"([^"]*)"\s*(.*)$'
)


def _parse_dbc(path: Path) -> list[dict[str, Any]]:
    text = _read_text(path)
    messages: list[dict[str, Any]] = []
    current: dict[str, Any] | None = None
    for raw in text.splitlines():
        line = raw.strip()
        if not line:
            continue
        if line.startswith("BO_ "):
            m = _DBC_BO_RE.match(line)
            if not m:
                raise AssertionError(f"{path.name}: unparsed BO_ line: {raw!r}")
            frame_id = int(m.group(1))
            can_id = frame_id & 0x1FFFFFFF
            current = {
                "frame_id": frame_id,
                "can_id": can_id,
                "identifier": f"{can_id:03X}",
                "name": m.group(2),
                "dlc": int(m.group(3)),
                "sender": m.group(4),
                "block": [line],
                "fields": [],
            }
            messages.append(current)
            continue
        if re.match(r"^\s*SG_\s", raw):
            if current is None:
                raise AssertionError(f"{path.name}: SG_ before BO_: {raw!r}")
            sm = _DBC_SG_RE.match(raw)
            if not sm:
                raise AssertionError(f"{path.name}: unparsed SG_ line: {raw!r}")
            name, mux, start_bit, bit_len, byte_order, sign = sm.groups()[:6]
            scale, offset, min_v, max_v, unit, receivers_raw = sm.groups()[6:]
            mux_norm: int | None = None
            mux_raw = mux
            if mux and mux.startswith("m"):
                digits = mux[1:].rstrip("M")
                mux_norm = int(digits) if digits.isdigit() else None
            receivers = [r.strip() for r in receivers_raw.split(",") if r.strip()]
            signal: dict[str, Any] = {
                "name": name,
                "start_bit": int(start_bit),
                "bit_len": int(bit_len),
                "byte_order": int(byte_order),
                "is_signed": sign == "-",
                "scale": _parse_num(scale),
                "offset": _parse_num(offset),
                "unit": unit,
                "min": _parse_num(min_v),
                "max": _parse_num(max_v),
                "receivers": receivers,
            }
            if mux_raw:
                signal["multiplexer"] = mux_raw
                if mux_norm is not None:
                    signal["multiplexer_value"] = mux_norm
            if mux_raw == "M":
                signal["is_multiplexor"] = True
            current["fields"].append(signal)
            current["block"].append(line)
    return messages


def _ingest_dbc_file(
    batch: NormalizedBatch,
    root: Path,
    rel_under_data: str,
    *,
    brand: str,
    license_name: str,
    scope: str,
    vehicle: str,
    expected_msgs: int,
    expected_sigs: int,
    model: str | None = None,
    notes: str | None = None,
    extra_meta: dict[str, Any] | None = None,
    source_kind: str = "wp23_dbc",
) -> dict[str, Any]:
    path = root / rel_under_data
    rel = _rel(root, path)
    stat: dict[str, Any] = {
        "source": rel,
        "brand": brand,
        "scope": scope,
        "vehicle": vehicle,
        "messages": 0,
        "signals": 0,
        "expected_messages": expected_msgs,
        "expected_signals": expected_sigs,
    }
    if not path.is_file():
        batch.add_quarantine(rel, "missing DBC file")
        return stat
    try:
        messages = _parse_dbc(path)
    except Exception as exc:  # noqa: BLE001
        batch.add_quarantine(rel, f"DBC parse failed: {type(exc).__name__}: {exc}")
        return stat
    sig_total = sum(len(m["fields"]) for m in messages)
    stat["messages"] = len(messages)
    stat["signals"] = sig_total
    if len(messages) != expected_msgs:
        raise AssertionError(
            f"{rel}: expected {expected_msgs} DBC messages, got {len(messages)}"
        )
    if sig_total != expected_sigs:
        raise AssertionError(
            f"{rel}: expected {expected_sigs} DBC signals, got {sig_total}"
        )
    ids = [m["identifier"] for m in messages]
    if len(set(ids)) != len(ids):
        raise AssertionError(f"{rel}: duplicate DBC message identifiers")
    for msg in messages:
        extra: dict[str, Any] = {
            "format": "dbc_message",
            "frame_id_dec": msg["frame_id"],
            "can_id": msg["can_id"],
            "sender": msg["sender"],
            "signal_count": len(msg["fields"]),
            "dataset": scope,
            "file": path.name,
        }
        if model:
            extra["model"] = model
        if notes:
            extra["license_note"] = notes
        if extra_meta:
            extra.update(extra_meta)
        row = {
            "kind": "wp23_dbc_message",
            "identifier": msg["identifier"],
            "name": msg["name"],
            "bus": "CAN",
            "dlc": str(msg["dlc"]),
            "period_ms": None,
            "content": "\n".join(msg["block"]),
            "fields_json": msg["fields"],
            "brand": brand,
            "vehicle": vehicle,
            "scope": scope,
            "extra": extra,
        }
        batch.add_row(
            "can_messages",
            row,
            source=rel,
            license=license_name,
            confidence=CONF,
        )
    _register(
        batch,
        rel,
        kind=source_kind,
        title=f"DBC {path.name}",
        license_name=license_name,
        records=len(messages),
        notes=notes
        or f"{len(messages)} messages / {sig_total} signals; brand={brand}; vehicle={vehicle}",
    )
    stat["identifiers"] = ids
    stat["signal_count_by_message"] = {
        m["identifier"]: len(m["fields"]) for m in messages
    }
    return stat


# ---------------------------------------------------------------------------
# 1) Hyundai/Kia GDS4ALL decrypted_xef systemtree XMLs -> routines
# ---------------------------------------------------------------------------
GDS_DIR_REL = "data/hyundai/gds4all/decrypted_xef"
GDS_SPECIAL_FILES = {
    "vehiclesdata_HME.xml",
    "vehiclesdata_KME.xml",
    "DTCALL-ENG.xml",
    "CarNameList.xml",
    "KindOfVehicles.xml",
    "DTC-CZE.xml",
}


def _gds_prepare_prefixes(codes: set[str]) -> tuple[str, ...]:
    return tuple(
        sorted(
            {c.strip().upper() for c in codes if c and len(c.strip()) >= 3},
            key=len,
            reverse=True,
        )
    )


def _gds_infer_brand(
    stem: str, hme_prefixes: tuple[str, ...], kme_prefixes: tuple[str, ...]
) -> str:
    """Same rule as tools/ingestors/honda_hkmc.py: Kia only when exclusive."""
    s = re.sub(r"\s*\(copy\)\s*$", "", stem, flags=re.I).strip().upper()
    mh = any(s.startswith(p) for p in hme_prefixes)
    mk = any(s.startswith(p) for p in kme_prefixes)
    if mk and not mh:
        return "kia"
    return "hyundai"


def _gds_load_ecucodes(path: Path) -> set[str]:
    root = ET.parse(path).getroot()
    return {
        (el.get("ecucode") or "").strip()
        for el in root.iter("ecuid")
        if (el.get("ecucode") or "").strip()
    }


def _gds_format_procedure(sections: dict[str, list[dict[str, str]]]) -> str:
    parts: list[str] = []
    for sec_name in ("starttest", "stoptest", "endtest"):
        cmds = []
        for item in sections.get(sec_name) or []:
            if item.get("request"):
                cmds.append(
                    f"request={item['request']} response={item.get('response') or ''}".strip()
                )
        if cmds:
            parts.append(f"{sec_name}: " + "; ".join(cmds))
    return " | ".join(parts)


def _ingest_gds4all_routines(batch: NormalizedBatch, root: Path) -> dict[str, Any]:
    xef_dir = root / "hyundai/gds4all/decrypted_xef"
    stats: dict[str, Any] = {
        "directory": GDS_DIR_REL,
        "xml_files_total": 0,
        "systemtree_processed": 0,
        "quarantined": 0,
        "files_by_brand": {},
        "actuationtestnode_total": 0,
        "actuationtestnode_emitted": 0,
        "actuationtestnode_skipped_no_request": 0,
        "actuation_by_brand": {},
        "addfunction_total": 0,
        "addfunction_emitted": 0,
        "addfunction_unique_pairs": 0,
        "addfunction_by_brand": {},
        "function_declared_total": 0,
        "function_unique_pairs": 0,
        "function_unique_index": 0,
        "function_unique_desc": 0,
        "safety_class": "routine_ref_only",
    }
    if not xef_dir.is_dir():
        batch.add_quarantine(GDS_DIR_REL, "missing gds4all decrypted_xef directory")
        return stats

    hme_codes: set[str] = set()
    kme_codes: set[str] = set()
    for fname, target in (("vehiclesdata_HME.xml", "hme"), ("vehiclesdata_KME.xml", "kme")):
        p = xef_dir / fname
        if not p.is_file():
            batch.add_quarantine(_rel(root, p), "missing gds4all vehiclesdata XML")
            continue
        try:
            codes = _gds_load_ecucodes(p)
        except Exception as exc:  # noqa: BLE001
            batch.add_quarantine(_rel(root, p), f"XML parse error: {exc}")
            continue
        if target == "hme":
            hme_codes = codes
        else:
            kme_codes = codes
    hme_prefixes = _gds_prepare_prefixes(hme_codes)
    kme_prefixes = _gds_prepare_prefixes(kme_codes)
    stats["hme_ecucodes"] = len(hme_codes)
    stats["kme_ecucodes"] = len(kme_codes)
    stats["hme_kme_overlap"] = len(hme_codes & kme_codes)

    all_xml = sorted(p for p in xef_dir.glob("*.xml") if p.is_file())
    stats["xml_files_total"] = len(all_xml)
    xml_files = [p for p in all_xml if p.name not in GDS_SPECIAL_FILES]

    add_unique_pairs: set[tuple[str, str]] = set()
    func_unique_pairs: set[tuple[str, str]] = set()
    func_unique_idx: set[str] = set()
    func_unique_desc: set[str] = set()
    files_by_brand: Counter[str] = Counter()
    actuation_by_brand: Counter[str] = Counter()
    add_by_brand: Counter[str] = Counter()

    for path in xml_files:
        rel = _rel(root, path)
        stem = path.stem
        brand = _gds_infer_brand(stem, hme_prefixes, kme_prefixes)

        root_tag: str | None = None
        systemid = stem
        root_attrs: dict[str, str] = {}
        act_func_attrs: dict[str, str] = {}
        current_act: dict[str, Any] | None = None
        current_section: str | None = None
        current_add: dict[str, Any] | None = None
        current_step: dict[str, Any] | None = None
        current_req: dict[str, Any] | None = None
        file_act_total = 0
        file_act_emit = 0
        file_add_emit = 0
        parse_error: Exception | None = None
        try:
            # Single streaming pass: capture attributes on start events, then
            # clear elements on end events so no 195 MB DOM is retained.
            for event, el in ET.iterparse(path, events=("start", "end")):
                tag = el.tag
                if event == "start":
                    if root_tag is None:
                        root_tag = tag
                        if tag == "systemtree":
                            root_attrs = {
                                k: v for k, v in el.attrib.items() if v not in ("", None)
                            }
                            systemid = (el.get("systemid") or stem).strip()
                        else:
                            # Unexpected root element: quarantine after parse.
                            parse_error = AssertionError(
                                f"unexpected XML root <{tag}>"
                            )
                            break
                    if tag == "actuationtest" and not act_func_attrs:
                        act_func_attrs = {
                            k: v for k, v in el.attrib.items() if v not in ("", None)
                        }
                    elif tag == "actuationtestnode":
                        file_act_total += 1
                        current_act = {
                            "attrs": {
                                k: v for k, v in el.attrib.items() if v not in ("", None)
                            },
                            "sections": {"starttest": [], "stoptest": [], "endtest": []},
                            "ordinal": file_act_total,
                        }
                        current_section = None
                    elif tag in ("starttest", "stoptest", "endtest") and current_act is not None:
                        current_section = tag
                    elif tag == "requestnode" and current_act is not None and current_section:
                        req = (el.get("request") or "").strip().upper()
                        resp = (el.get("response") or "").strip().upper()
                        if req or resp:
                            current_act["sections"][current_section].append(
                                {"request": req, "response": resp}
                            )
                    elif tag == "function":
                        fi = (el.get("index") or "").strip()
                        fd = (el.get("desc") or "").strip()
                        stats["function_declared_total"] += 1
                        func_unique_pairs.add((fi, fd))
                        func_unique_idx.add(fi)
                        func_unique_desc.add(fd)
                    elif tag == "addfunction":
                        current_add = {
                            "attrs": {
                                k: v for k, v in el.attrib.items() if v not in ("", None)
                            },
                            "fuctionindex": (el.get("fuctionindex") or "").strip(),
                            "fuctiondesc": (el.get("fuctiondesc") or "").strip(),
                            "steps": [],
                            "step_total": 0,
                        }
                    elif tag == "step" and current_add is not None:
                        current_add["step_total"] += 1
                        current_step = {
                            "attrs": {
                                k: v for k, v in el.attrib.items() if v not in ("", None)
                            }
                        }
                        if len(current_add["steps"]) < 20:
                            current_add["steps"].append(current_step)
                        else:
                            current_step = None
                        current_req = None
                    elif tag == "keystring" and current_step is not None:
                        if len(current_step.get("keystrings", [])) < 4:
                            vals = {
                                k: v
                                for k, v in el.attrib.items()
                                if k in ("type", "value", "jumpstep")
                                and v not in ("", None, "0")
                            }
                            if vals:
                                current_step.setdefault("keystrings", []).append(vals)
                    elif tag == "message" and current_step is not None:
                        if len(current_step.get("messages", [])) < 3:
                            vals = {
                                k: v
                                for k, v in el.attrib.items()
                                if k in ("messagetype", "messageindex", "messagedisplaytype")
                                and v not in ("", None, "0")
                            }
                            if vals:
                                current_step.setdefault("messages", []).append(vals)
                    elif tag == "request" and current_step is not None:
                        rattrs = {
                            k: v
                            for k, v in el.attrib.items()
                            if v not in ("", None, "0")
                        }
                        current_req = {"request": rattrs, "responses": []}
                        current_step.setdefault("_reqs", []).append(current_req)
                    elif tag == "response" and current_step is not None and current_req is not None:
                        rvals = {
                            k: v
                            for k, v in el.attrib.items()
                            if v not in ("", None, "0")
                        }
                        if rvals and len(current_req["responses"]) < 4:
                            current_req["responses"].append(rvals)
                else:  # end event
                    if tag in ("starttest", "stoptest", "endtest") and current_act is not None:
                        if current_section == tag:
                            current_section = None
                    elif tag == "actuationtestnode" and current_act is not None:
                        node = current_act
                        current_act = None
                        current_section = None
                        stats["actuationtestnode_total"] += 1
                        sections = node["sections"]
                        has_request = any(
                            item.get("request")
                            for items in sections.values()
                            for item in items
                        )
                        if not has_request:
                            stats["actuationtestnode_skipped_no_request"] += 1
                        else:
                            attrs = node["attrs"]
                            index = attrs.get("index")
                            compid = attrs.get("compid")
                            header = attrs.get("header")
                            procedure = _gds_format_procedure(sections)
                            act_ord = file_act_emit + 1
                            file_act_emit += 1
                            stats["actuationtestnode_emitted"] += 1
                            actuation_by_brand[brand] += 1
                            first_request = next(
                                (
                                    item["request"]
                                    for sec in ("starttest", "stoptest", "endtest")
                                    for item in sections[sec]
                                    if item.get("request")
                                ),
                                None,
                            )
                            extra = {
                                "format": "gds4all_actuationtestnode",
                                "safety_class": "routine_ref_only",
                                "file": path.name,
                                "source_stem": stem,
                                "systemid": systemid,
                                "node_attrs": attrs,
                                "node_ordinal": node["ordinal"],
                                "compid": compid,
                                "header": header,
                                "starttest": sections["starttest"],
                                "stoptest": sections["stoptest"],
                                "endtest": sections["endtest"],
                                "request_hex": [
                                    item["request"]
                                    for sec in ("starttest", "stoptest", "endtest")
                                    for item in sections[sec]
                                    if item.get("request")
                                ],
                                "response_hex": [
                                    item["response"]
                                    for sec in ("starttest", "stoptest", "endtest")
                                    for item in sections[sec]
                                    if item.get("response")
                                ],
                                "function_name": act_func_attrs.get("functionname"),
                            }
                            row = {
                                "kind": "gds4all_actuationtest",
                                "identifier": f"{stem}#ACT{act_ord:04d}",
                                "name": f"GDS4ALL actuation {stem} idx={index or '-':>4}",
                                "description": (
                                    f"GDS4ALL actuationtestnode {path.name}: index={index or '-'}, "
                                    f"header={header or '-'}, compid={compid or '-'}; reference-only "
                                    "hex payloads (start/stop/end requests)"
                                ),
                                "ecu": stem,
                                "routine_id": index
                                or header
                                or first_request
                                or f"{stem}#ACT{act_ord:04d}",
                                "options": json_compact(attrs),
                                "procedure": procedure,
                                "brand": brand,
                                "scope": "gds4all",
                                "extra": extra,
                            }
                            batch.add_row(
                                "routines",
                                row,
                                source=rel,
                                license=LIC_UNSPEC,
                                confidence=CONF,
                            )
                        el.clear()
                    elif tag == "addfunction" and current_add is not None:
                        add = current_add
                        current_add = None
                        current_step = None
                        current_req = None
                        stats["addfunction_total"] += 1
                        attrs = add["attrs"]
                        fidx = add["fuctionindex"]
                        fdesc = add["fuctiondesc"]
                        add_unique_pairs.add((fidx, fdesc))
                        steps = add["steps"]
                        for st in steps:
                            reqs = st.pop("_reqs", None) or []
                            cleaned = []
                            for rq in reqs:
                                if rq.get("request") or rq.get("responses"):
                                    cleaned.append(
                                        {
                                            "request": rq.get("request") or {},
                                            "responses": rq.get("responses") or [],
                                        }
                                    )
                            if cleaned:
                                st["requests"] = cleaned[:8]
                        step_count = add["step_total"]
                        add_ord = file_add_emit + 1
                        file_add_emit += 1
                        stats["addfunction_emitted"] += 1
                        add_by_brand[brand] += 1
                        extra = {
                            "format": "gds4all_addfunction",
                            "safety_class": "routine_ref_only",
                            "file": path.name,
                            "source_stem": stem,
                            "systemid": systemid,
                            "function_attrs": attrs,
                            "fuctionindex": fidx or None,
                            "fuctiondesc": fdesc or None,
                            "step_count": step_count,
                            "steps": steps,
                            "steps_truncated": step_count > len(steps),
                        }
                        row = {
                            "kind": "gds4all_addfunction",
                            "identifier": f"{stem}#ADD{add_ord:04d}",
                            "name": f"GDS4ALL addfunction {stem} {fidx or add_ord}",
                            "description": (
                                f"GDS4ALL addfunction {path.name}: fuctionindex={fidx or '-'}, "
                                f"fuctiondesc={fdesc or '-'}, steps={step_count}"
                            ),
                            "ecu": stem,
                            "routine_id": fidx or f"{stem}#ADD{add_ord:04d}",
                            "options": json_compact(attrs),
                            "procedure": f"steps={step_count}; "
                            + "; ".join(
                                f"{s.get('attrs', {}).get('stepno', i + 1)}:"
                                f"{s.get('attrs', {}).get('stepdesc', '')}"
                                for i, s in enumerate(steps)
                            ),
                            "brand": brand,
                            "scope": "gds4all",
                            "extra": extra,
                        }
                        batch.add_row(
                            "routines",
                            row,
                            source=rel,
                            license=LIC_UNSPEC,
                            confidence=CONF,
                        )
                        el.clear()
                    elif tag == "step":
                        current_step = None
                        current_req = None
                        el.clear()
                    else:
                        el.clear()
        except Exception as exc:  # noqa: BLE001
            parse_error = exc
        if parse_error is not None:
            batch.add_quarantine(rel, f"XML parse error: {parse_error}")
            stats["quarantined"] += 1
            continue
        stats["systemtree_processed"] += 1
        files_by_brand[brand] += 1
        _register(
            batch,
            rel,
            kind="wp23_gds4all_systemtree",
            title=f"GDS4ALL systemtree {path.name}",
            license_name=LIC_UNSPEC,
            records=file_act_emit + file_add_emit,
            notes=(
                f"brand={brand}; routines actuation={file_act_emit} "
                f"addfunction={file_add_emit}; safety_class=routine_ref_only"
            ),
        )

    stats["files_by_brand"] = dict(sorted(files_by_brand.items()))
    stats["actuation_by_brand"] = dict(sorted(actuation_by_brand.items()))
    stats["addfunction_by_brand"] = dict(sorted(add_by_brand.items()))
    stats["addfunction_unique_pairs"] = len(add_unique_pairs)
    stats["function_unique_pairs"] = len(func_unique_pairs)
    stats["function_unique_index"] = len(func_unique_idx)
    stats["function_unique_desc"] = len(func_unique_desc)
    stats["note"] = (
        "Non-empty actuationtestnode = at least one non-empty "
        "<starttest>/<stoptest>/<endtest><requestnode request=\"...\"/> request; "
        "73 nodes without request are counted but not emitted. "
        "<function> declarations are counted in stats (17,349) but not emitted "
        "as they are trivial function-id declarations; addfunction rows preserve "
        "all 7,923 occurrences."
    )
    return stats


# ---------------------------------------------------------------------------
# 2) Rising brands: Chery/Jaecoo, MG, BYD
# ---------------------------------------------------------------------------
MG_CSV_SPECS = [
    ("extendedpids/MG4 EV.csv", "mg4_ev", "MG4 EV", 246),
    ("extendedpids/extra/ZS_EV 104PIDS_Fixed.csv", "mg_zs_ev", "MG ZS EV", 104),
    ("extendedpids/MG5 EV.csv", "mg5_ev", "MG5 EV", 14),
    ("extendedpids/MG ZS EV (Imperial).csv", "mg_zs_ev_imperial", "MG ZS EV (Imperial)", 8),
]
MG_DOC_CLAIM_COUNTS = {
    "MG4 EV.csv": 261,
    "ZS_EV 104PIDS_Fixed.csv": 104,
    "MG5 EV.csv": 13,
    "MG ZS EV (Imperial).csv": 9,
    "total": 387,
}


def _parse_torque_csv(path: Path) -> dict[str, Any]:
    """Parse Torque CSV robustly (BOM, spaced headers, quoted fields)."""
    text = _read_text(path)
    raw_rows = list(csv.reader(io.StringIO(text), skipinitialspace=True))
    result: dict[str, Any] = {
        "header": [],
        "rows": [],
        "raw_data_lines": 0,
        "blank_lines": 0,
    }
    if not raw_rows:
        return result
    header_raw = raw_rows[0]
    norm_header = [_norm_col(h) for h in header_raw]
    result["header"] = [str(h).strip().strip('"') for h in header_raw]
    for raw in raw_rows[1:]:
        result["raw_data_lines"] += 1
        if not raw or not any(str(c).strip() for c in raw):
            result["blank_lines"] += 1
            continue
        row: dict[str, str | None] = {}
        for i, key in enumerate(norm_header):
            if not key:
                continue
            val = raw[i] if i < len(raw) else None
            row[key] = _cell(val)
        row["_raw"] = {
            (norm_header[i] or f"col{i}"): _cell(raw[i]) if i < len(raw) else None
            for i in range(len(norm_header))
        }
        result["rows"].append(row)
    return result


def _ingest_rising(batch: NormalizedBatch, root: Path) -> dict[str, Any]:
    stats: dict[str, Any] = {}

    # --- Jaecoo J7 DBC ------------------------------------------------
    stats["jaecoo_dbc"] = _ingest_dbc_file(
        batch,
        root,
        f"{R}/Jaecoo-J7-2026-1.6T-Openpilot/dbc/jaecoo_j7_2026.dbc",
        brand="chery",
        license_name=LIC_UNLIC_GH,
        scope="jaecoo_j7_2026",
        vehicle="Jaecoo J7 2026 1.6T (Chery)",
        model="Jaecoo J7",
        expected_msgs=13,
        expected_sigs=74,
        notes="unlicensed public GitHub repo (README follows openpilot licensing; no LICENSE file)",
    )

    # --- MG Torque PID CSVs (4 files) ---------------------------------
    mg_base = root / R / "MG4-EV-OBD-PID"
    mg_files: dict[str, Any] = {}
    mg_total = 0
    for rel_in, scope, vehicle, expected in MG_CSV_SPECS:
        path = mg_base / rel_in
        rel = _rel(root, path)
        if not path.is_file():
            batch.add_quarantine(rel, "missing MG Torque CSV")
            mg_files[rel_in] = {"error": "missing"}
            continue
        parsed = _parse_torque_csv(path)
        rows = parsed["rows"]
        emitted = 0
        pid_rows = 0
        computed_rows = 0
        seen: set[str] = set()
        for idx, row in enumerate(rows, 1):
            name = row.get("name") or row.get("shortname") or f"row_{idx}"
            short = row.get("shortname")
            mode_raw = row.get("modeandpid")
            canon = _canon_hex(mode_raw)
            if canon:
                pid_rows += 1
            else:
                computed_rows += 1
            ident = f"{canon or 'COMPUTED'}:{name}"
            if ident in seen:
                raise AssertionError(f"{rel}: duplicate MG Torque identifier {ident!r}")
            seen.add(ident)
            equation = row.get("equation")
            header = row.get("header")
            extra = {
                "format": "wp23_mg_torque_csv",
                "file": rel_in,
                "vehicle": vehicle,
                "model": vehicle,
                "mode_and_pid": mode_raw,
                "short_name": short,
                "equation": equation,
                "header": header,
                "computed": not bool(canon),
                "raw": {
                    "name": name,
                    "short_name": short,
                    "mode_and_pid": mode_raw,
                    "equation": equation,
                    "min_value": row.get("minvalue"),
                    "max_value": row.get("maxvalue"),
                    "units": row.get("units"),
                    "header": header,
                    "start_diagnostic": row.get("startdiagnostic"),
                    "stop_diagnostic": row.get("stopdiagnostic"),
                    "scale": row.get("scale"),
                    "minimum_refresh_delay_ms": row.get("minimumrefreshdelaymillis"),
                },
            }
            batch.add_row(
                "dids_pids",
                {
                    "kind": "wp23_mg_torque_pid",
                    "identifier": ident,
                    "name": name,
                    "description": (
                        f"{short + ': ' if short and short != name else ''}"
                        f"{equation or 'computed PID'}"
                    ),
                    "brand": "mg",
                    "scope": scope,
                    "header": header,
                    "ecu": header,
                    "unit": row.get("units"),
                    "formula": equation,
                    "min_value": row.get("minvalue"),
                    "max_value": row.get("maxvalue"),
                    "aliases": [short] if short and short != name else [],
                    "extra": extra,
                },
                source=rel,
                license=LIC_APACHE2,
                confidence=CONF,
            )
            emitted += 1
        if emitted != expected:
            raise AssertionError(
                f"{rel}: expected {expected} non-empty MG rows, got {emitted}"
            )
        mg_total += emitted
        mg_files[rel_in] = {
            "scope": scope,
            "vehicle": vehicle,
            "raw_data_lines": parsed["raw_data_lines"],
            "blank_lines": parsed["blank_lines"],
            "rows_emitted": emitted,
            "with_pid": pid_rows,
            "computed": computed_rows,
        }
        _register(
            batch,
            rel,
            kind="wp23_mg_torque_csv",
            title=f"MG Torque PID CSV {path.name}",
            license_name=LIC_APACHE2,
            records=emitted,
            notes=(
                f"Apache-2.0 MG4-EV-OBD-PID ({rel_in}); {emitted} non-empty rows "
                f"({pid_rows} with ModeAndPID, {computed_rows} computed); "
                f"{parsed['raw_data_lines']} raw data lines incl. "
                f"{parsed['blank_lines']} blank separator lines"
            ),
        )
    stats["mg_csv"] = {
        "files": mg_files,
        "total_rows": mg_total,
        "doc_claim_counts": MG_DOC_CLAIM_COUNTS,
        "actual_nonempty_rows": {
            "MG4 EV.csv": 246,
            "ZS_EV 104PIDS_Fixed.csv": 104,
            "MG5 EV.csv": 14,
            "MG ZS EV (Imperial).csv": 8,
            "total": 372,
        },
        "note": (
            "WP23 doc claims 387 PIDs from raw line counts; 15 rows in MG4 EV.csv "
            "and 1 in MG ZS EV (Imperial).csv are blank separator lines; MG5 EV.csv "
            "has 14 non-empty data rows (last line has no trailing newline). "
            "Only non-empty rows are emitted (372), no blank rows fabricated."
        ),
    }

    # --- MG EV charger DBCs -------------------------------------------
    stats["mg_charger_dbc"] = [
        _ingest_dbc_file(
            batch,
            root,
            f"{R}/mg-ev-charger-dbc/MGV2LCharger.dbc",
            brand="mg",
            license_name=LIC_GPL3,
            scope="mg_ev_charger_mgv2l",
            vehicle="MG EV onboard charger / V2L (MGV2LCharger)",
            expected_msgs=21,
            expected_sigs=7,
            notes="GPL-3.0 damienmaguire/MG-EV-Charger DBC",
        ),
        _ingest_dbc_file(
            batch,
            root,
            f"{R}/mg-ev-charger-dbc/Charger_dbc.dbc",
            brand="mg",
            license_name=LIC_GPL3,
            scope="mg_ev_charger_obc",
            vehicle="MG EV onboard charger (OBC 0x3B8)",
            expected_msgs=1,
            expected_sigs=4,
            notes="GPL-3.0 damienmaguire/MG-EV-Charger DBC",
        ),
    ]

    # --- BYD DBCs -----------------------------------------------------
    stats["byd_dbc"] = [
        _ingest_dbc_file(
            batch,
            root,
            f"{R}/byd-h-sma-can/byd-h-sma.dbc",
            brand="byd",
            license_name=LIC_GPL3,
            scope="byd_h_sma",
            vehicle="BYD H-SMA HV battery CAN",
            expected_msgs=15,
            expected_sigs=21,
            notes="GPL-3.0 dalathegreat/byd-h-sma-can DBC",
        ),
        _ingest_dbc_file(
            batch,
            root,
            f"{R}/byd-tang-dbc/byd_tang_phev_2015.dbc",
            brand="byd",
            license_name=LIC_MIT,
            scope="byd_tang_phev_2015",
            vehicle="BYD Tang PHEV 2015",
            expected_msgs=2,
            expected_sigs=11,
            notes="MIT opendbc-byd byd_tang_phev_2015.dbc (Copyright comma.ai)",
        ),
    ]

    # --- BYD ObdClient.java private mode-22 PIDs ----------------------
    byd_java_rel_under = f"{R}/byd-obdgauge-pids/ObdClient.java"
    byd_java = root / byd_java_rel_under
    byd_java_rel = _rel(root, byd_java)
    byd_stats: dict[str, Any] = {
        "source": byd_java_rel,
        "gauge_item_java_present": (
            root / R / "byd-obdgauge-pids/GaugeItem.java"
        ).is_file(),
        "pids": {},
    }
    if byd_java.is_file():
        text = _read_text(byd_java)
        lines = text.splitlines()
        pid_occurrences: dict[str, list[dict[str, Any]]] = defaultdict(list)
        pid_re = re.compile(r"(?<![0-9A-Fa-f])22([0-9A-Fa-f]{4})(?![0-9A-Fa-f])")
        for lineno, line in enumerate(lines, 1):
            for m in pid_re.finditer(line):
                full = "22" + m.group(1).upper()
                pid_occurrences[full].append(
                    {"line": lineno, "context": line.strip()[:220]}
                )
        expected_pids = {"220008", "220009", "221FFC"}
        found = set(pid_occurrences)
        if found != expected_pids:
            raise AssertionError(
                f"{byd_java_rel}: expected private PIDs {sorted(expected_pids)}, got {sorted(found)}"
            )
        specs = {
            "220008": {
                "did": "0008",
                "name": "Battery pack total voltage (BYD private DID 0008)",
                "description": (
                    "BYD BMS private mode-22 DID 0008: battery pack total voltage, "
                    "2-byte little-endian unsigned value, raw value in volts. "
                    "Read with functional addressing (or physical 7E7); positive "
                    "response prefix 62/61 + 0008."
                ),
                "unit": "V",
                "formula": "uint16 little-endian raw (volts)",
                "response_prefix": ["620008", "610008"],
                "header": "7E7 (physical) / default functional",
                "role": "battery_pack_voltage",
            },
            "220009": {
                "did": "0009",
                "name": "Battery pack current (BYD private DID 0009)",
                "description": (
                    "BYD BMS private mode-22 DID 0009: battery pack current, "
                    "2-byte little-endian unsigned raw; amps = (raw - 5000) / 10, "
                    "positive discharge, negative charge. Combined with DID 0008 "
                    "for pack power U*I/1000 kW."
                ),
                "unit": "A",
                "formula": "(uint16_le - 5000) / 10",
                "response_prefix": ["620009", "610009"],
                "header": "7E7 (physical) / default functional",
                "role": "battery_pack_current",
            },
            "221FFC": {
                "did": "1FFC",
                "name": "Battery state of charge (BYD private DID 1FFC)",
                "description": (
                    "BYD private mode-22 DID 1FFC (community command 221FFC): "
                    "positive response 61FFC/621FFC first data byte is SOC percent "
                    "(0..100). Fallback is standard hybrid PID 015B (100*A/256)."
                ),
                "unit": "%",
                "formula": "first data byte after 61FFC (percent)",
                "response_prefix": ["61FFC", "621FFC"],
                "header": "7DF (functional default ELM327)",
                "role": "battery_state_of_charge",
            },
        }
        for full in sorted(expected_pids):
            spec = specs[full]
            extra = {
                "format": "byd_obdgauge_java_uds22_pid",
                "request": full,
                "service": "0x22",
                "did": spec["did"],
                "response_prefix": spec["response_prefix"],
                "role": spec["role"],
                "source_file": "ObdClient.java",
                "source_repo": "zzy5156/ObdGauge (MIT)",
                "occurrences": pid_occurrences[full],
            }
            batch.add_row(
                "dids_pids",
                {
                    "kind": "wp23_byd_private_did",
                    "identifier": full,
                    "name": spec["name"],
                    "description": spec["description"],
                    "brand": "byd",
                    "scope": "byd_obdgauge",
                    "header": spec["header"],
                    "ecu": "7E7" if full != "221FFC" else None,
                    "unit": spec["unit"],
                    "formula": spec["formula"],
                    "aliases": [spec["did"], full[2:]],
                    "extra": extra,
                },
                source=byd_java_rel,
                license=LIC_MIT,
                confidence=CONF,
            )
            byd_stats["pids"][full] = {
                "did": spec["did"],
                "role": spec["role"],
                "occurrences": len(pid_occurrences[full]),
            }
        _register(
            batch,
            byd_java_rel,
            kind="wp23_byd_java_pid_source",
            title="BYD ObdGauge ObdClient.java (MIT)",
            license_name=LIC_MIT,
            records=len(expected_pids),
            notes=(
                "Statically scanned Java source for private mode-22 PIDs "
                "(220008/220009/221FFC); no code executed. GaugeItem.java is not "
                "present in the local dataset (README references it)."
            ),
        )
        if not byd_stats["gauge_item_java_present"]:
            byd_stats["caveat"] = (
                "GaugeItem.java referenced by WP23 docs/README is absent from "
                "data/rising/wp23_deep_hunt/byd-obdgauge-pids/ (only LICENSE, "
                "ObdClient.java, README.md exist); extracted all PIDs from ObdClient.java."
            )
    else:
        batch.add_quarantine(byd_java_rel, "missing ObdClient.java")
    stats["byd_java"] = byd_stats

    stats["note"] = (
        "MG CSV counts measured from non-empty rows; see mg_csv.note for the "
        "difference from WP23 doc raw-line claims (387 vs 372)."
    )
    return stats


# ---------------------------------------------------------------------------
# 3) Hyundai deep hunt: Ioniq 5 DBC + universal-diagnostic-tool (AGPL-3.0)
# ---------------------------------------------------------------------------
UDT_DTC_FILES = [
    "gaz-mikas.dtc",
    "honda-moto.dtc",
    "kawasaki.dtc",
    "ru-kwp.dtc",
    "ru-r83.dtc",
    "sae.dtc",
    "sae.p2.dtc",
    "sae.ubc.dtc",
    "vag.dtc",
]
UDT_DTC_EXPECTED = {
    "gaz-mikas.dtc": 156,
    "honda-moto.dtc": 21,
    "kawasaki.dtc": 29,
    "ru-kwp.dtc": 84,
    "ru-r83.dtc": 4,
    "sae.dtc": 1032,
    "sae.p2.dtc": 926,
    "sae.ubc.dtc": 739,
    "vag.dtc": 23,
}
UDT_DTC_BRAND = {
    "gaz-mikas.dtc": "gaz",
    "honda-moto.dtc": "honda",
    "kawasaki.dtc": "kawasaki",
    "ru-kwp.dtc": "ru",
    "ru-r83.dtc": "ru",
    "sae.dtc": "generic",
    "sae.p2.dtc": "generic",
    "sae.ubc.dtc": "generic",
    "vag.dtc": "vag",
}
UDT_SCAN_PAIR_RE = re.compile(
    r'pair\(\s*(0x[0-9A-Fa-f]+)\s*,\s*(0x[0-9A-Fa-f]+)\s*,\s*'
    r'"((?:[^"\\]|\\.)*)"\s*,\s*"((?:[^"\\]|\\.)*)"\s*\)'
)


def _dtc_system(code: str) -> str:
    c = code.strip().upper()[:1]
    return {
        "P": "Powertrain",
        "C": "Chassis",
        "B": "Body",
        "U": "Network",
    }.get(c, "Legacy/Manufacturer")


def _ingest_udt_scan(batch: NormalizedBatch, root: Path) -> dict[str, Any]:
    rel_under = f"{H}/universal-diagnostic-tool/internal/vehicle/scan.go"
    path = root / rel_under
    rel = _rel(root, path)
    stat: dict[str, Any] = {
        "source": rel,
        "pairs": 0,
        "unique_addresses": 0,
        "all_0x7xx_tokens": 0,
    }
    if not path.is_file():
        batch.add_quarantine(rel, "missing UDT scan.go")
        return stat
    text = _read_text(path)
    pairs = UDT_SCAN_PAIR_RE.findall(text)
    stat["pairs"] = len(pairs)
    all_tokens = set(re.findall(r"\b0x7[0-9A-Fa-f]{2}\b", text))
    stat["all_0x7xx_tokens"] = len(all_tokens)
    addr_info: dict[int, dict[str, Any]] = {}
    for tx_s, rx_s, en, ru in pairs:
        tx, rx = int(tx_s, 16), int(rx_s, 16)
        pair_entry = {"tx": f"0x{tx:03X}", "rx": f"0x{rx:03X}", "name_en": en, "name_ru": ru}
        for role, addr in (("tx", tx), ("rx", rx)):
            info = addr_info.setdefault(
                addr,
                {
                    "tx_of": [],
                    "rx_of": [],
                    "pairs": [],
                    "names_en": [],
                    "names_ru": [],
                },
            )
            info[f"{role}_of"].append(pair_entry)
            info["pairs"].append(pair_entry)
            if en not in info["names_en"]:
                info["names_en"].append(en)
            if ru not in info["names_ru"]:
                info["names_ru"].append(ru)
    if len(addr_info) != len(all_tokens):
        # Every 0x7xx token in scan.go must be one of the parsed pair addresses.
        token_ints = {int(t, 16) for t in all_tokens}
        missing = token_ints - set(addr_info)
        extra = set(addr_info) - token_ints
        raise AssertionError(
            f"UDT scan.go address mismatch: parsed={len(addr_info)} "
            f"tokens={len(all_tokens)} missing={sorted(missing)} extra={sorted(extra)}"
        )
    stat["unique_addresses"] = len(addr_info)
    for addr in sorted(addr_info):
        info = addr_info[addr]
        ident = f"0x{addr:03X}"
        if info["tx_of"]:
            name = info["names_en"][0]
        else:
            tx_names = sorted({p["tx"] for p in info["pairs"]})
            name = f"Response ECU address for {', '.join(tx_names)}"
        desc_parts = []
        if info["tx_of"]:
            desc_parts.append(
                "request target: "
                + "; ".join(f"0x{addr:03X} -> {p['rx']} {p['name_en']}" for p in info["tx_of"])
            )
        if info["rx_of"]:
            desc_parts.append(
                "response source: "
                + "; ".join(f"{p['tx']} -> 0x{addr:03X} {p['name_en']}" for p in info["rx_of"])
            )
        row = {
            "kind": "wp23_udt_scan_address",
            "identifier": ident,
            "name": name,
            "brand": "generic",
            "scope": "udt_can_scan",
            "platform": "11-bit CAN diagnostic scan",
            "vehicle": "Multi-brand CAN scan table (ISO 15765-4 / Toyota / Hyundai-Kia / Ford-Mazda / VAG / Renault-Nissan / others)",
            "tx_id": ident if info["tx_of"] else None,
            "rx_id": ident if info["rx_of"] else None,
            "protocol": "UDS/KWP2000 on CAN",
            "keys": {
                "tx_pairs": info["tx_of"],
                "rx_pairs": info["rx_of"],
                "roles": [r for r in ("tx", "rx") if info[f"{r}_of"]],
            },
            "extra": {
                "format": "udt_scan_pair_address",
                "address": ident,
                "address_dec": addr,
                "names_en": info["names_en"],
                "names_ru": info["names_ru"],
                "pairs": info["pairs"],
                "roles": [r for r in ("tx", "rx") if info[f"{r}_of"]],
            },
        }
        batch.add_row(
            "ecus",
            row,
            source=rel,
            license=LIC_AGPL3,
            confidence=CONF,
        )
    _register(
        batch,
        rel,
        kind="wp23_udt_scan_go",
        title="universal-diagnostic-tool internal/vehicle/scan.go",
        license_name=LIC_AGPL3,
        records=len(addr_info),
        notes=(
            f"AGPL-3.0; {len(pairs)} pair() scan targets -> {len(addr_info)} unique "
            "0x7xx request/response addresses (2 addresses reused: 0x7B0, 0x760)"
        ),
    )
    return stat


def _ingest_udt_suzuki(batch: NormalizedBatch, root: Path) -> dict[str, Any]:
    rel_under = f"{H}/universal-diagnostic-tool/internal/ecu/defs/suzuki-sds.json"
    path = root / rel_under
    rel = _rel(root, path)
    stat: dict[str, Any] = {"source": rel, "rows": 0}
    if not path.is_file():
        batch.add_quarantine(rel, "missing suzuki-sds.json")
        return stat
    data = json.loads(_read_text(path))
    if not isinstance(data, dict) or data.get("id") != "suzuki-sds":
        raise AssertionError(f"{rel}: unexpected suzuki-sds.json structure")
    vehicles = data.get("vehicles") if isinstance(data.get("vehicles"), list) else []
    blocks = data.get("blocks") if isinstance(data.get("blocks"), list) else []
    params_count = sum(
        len(b.get("params") or []) for b in blocks if isinstance(b, dict)
    )
    row = {
        "kind": "wp23_udt_ecu_def",
        "identifier": "suzuki-sds",
        "name": data.get("name") or "Suzuki SDS",
        "brand": "suzuki",
        "scope": "udt_ecu_defs",
        "platform": data.get("protocol"),
        "protocol": data.get("protocol"),
        "vehicle": "; ".join(str(v) for v in vehicles[:3]) or None,
        "aliases": [a for a in ["suzuki", "sds", "suzuki-sds"] if a],
        "keys": {
            "link": data.get("link"),
            "match": data.get("match"),
            "keepalive": data.get("keepalive"),
            "ident": data.get("ident"),
            "dtc": data.get("dtc"),
        },
        "extra": {
            "format": "udt_ecu_definition_json",
            "id": data.get("id"),
            "vendor": data.get("vendor"),
            "profile": data.get("profile"),
            "family": data.get("family"),
            "status": data.get("status"),
            "vehicles": vehicles,
            "sources": data.get("sources"),
            "notes": data.get("notes"),
            "link": data.get("link"),
            "match": data.get("match"),
            "keepalive": data.get("keepalive"),
            "ident": data.get("ident"),
            "dtc": data.get("dtc"),
            "blocks": blocks,
            "block_count": len(blocks),
            "live_param_count": params_count,
        },
    }
    batch.add_row(
        "ecus",
        row,
        source=rel,
        license=LIC_AGPL3,
        confidence=CONF,
    )
    stat["rows"] = 1
    stat["blocks"] = len(blocks)
    stat["live_params"] = params_count
    _register(
        batch,
        rel,
        kind="wp23_udt_ecu_def",
        title="universal-diagnostic-tool suzuki-sds.json",
        license_name=LIC_AGPL3,
        records=1,
        notes=(
            f"AGPL-3.0 Suzuki SDS ECU definition ({data.get('protocol')}); "
            f"{len(blocks)} block(s), {params_count} live param(s); status={data.get('status')}"
        ),
    )
    return stat


def _ingest_udt_dtcs(batch: NormalizedBatch, root: Path) -> dict[str, Any]:
    base = root / H / "universal-diagnostic-tool/internal/dtc/data"
    stat: dict[str, Any] = {
        "directory": _rel(root, base),
        "files": {},
        "total_rows": 0,
        "total_lines": 0,
    }
    for fname in UDT_DTC_FILES:
        path = base / fname
        rel = _rel(root, path)
        if not path.is_file():
            batch.add_quarantine(rel, "missing UDT .dtc file")
            stat["files"][fname] = {"error": "missing"}
            continue
        text = _read_text(path)
        lines = text.splitlines()
        brand = UDT_DTC_BRAND[fname]
        stem = path.stem
        scope = f"udt_dtc_{stem.replace('.', '_')}"
        rows: list[dict[str, str]] = []
        malformed = 0
        for raw in lines:
            s = raw.strip()
            if not s or s.startswith("#"):
                continue
            parts = [p.strip() for p in s.split("|")]
            if len(parts) != 3 or not parts[0] or not parts[1]:
                malformed += 1
                continue
            rows.append({"code": parts[0], "en": parts[1], "ru": parts[2]})
        if malformed:
            batch.add_quarantine(rel, f"{malformed} malformed .dtc line(s)")
        if len(rows) != UDT_DTC_EXPECTED[fname]:
            raise AssertionError(
                f"{rel}: expected {UDT_DTC_EXPECTED[fname]} DTC rows, got {len(rows)}"
            )
        for r in rows:
            code = r["code"].upper()
            batch.add_row(
                "dtcs",
                {
                    "code": code,
                    "brand": brand,
                    "scope": scope,
                    "title": r["en"],
                    "description": f"{r['en']} — {r['ru']}",
                    "system": _dtc_system(code),
                    "category": f"UDT {stem}",
                    "aliases": [],
                    "related_codes": [],
                    "extra": {
                        "format": "udt_dtc_file",
                        "english": r["en"],
                        "russian": r["ru"],
                        "file": fname,
                        "family": "sae" if stem.startswith("sae") else stem,
                        "source_tool": "AristarhUcolov/universal-diagnostic-tool",
                        "license_note": "AGPL-3.0",
                    },
                },
                source=rel,
                license=LIC_AGPL3,
                confidence=CONF,
            )
        stat["files"][fname] = {
            "brand": brand,
            "scope": scope,
            "rows": len(rows),
            "lines": len(lines),
            "malformed": malformed,
        }
        stat["total_rows"] += len(rows)
        stat["total_lines"] += len(lines)
        _register(
            batch,
            rel,
            kind="wp23_udt_dtc",
            title=f"universal-diagnostic-tool {fname}",
            license_name=LIC_AGPL3,
            records=len(rows),
            notes=(
                f"AGPL-3.0; brand={brand}; {len(rows)} rows ({len(lines)} lines "
                "including comments); bilingual English/Russian"
            ),
        )
    return stat


def _ingest_udt_hints(batch: NormalizedBatch, root: Path) -> dict[str, Any]:
    rel_under = f"{H}/universal-diagnostic-tool/internal/repair/hints.json"
    path = root / rel_under
    rel = _rel(root, path)
    stat: dict[str, Any] = {"source": rel, "rows": 0, "lines": 0, "bytes": 0}
    if not path.is_file():
        batch.add_quarantine(rel, "missing UDT hints.json")
        return stat
    text = _read_text(path)
    stat["lines"] = len(text.splitlines())
    stat["bytes"] = path.stat().st_size
    hints = json.loads(text)
    if not isinstance(hints, list):
        raise AssertionError(f"{rel}: expected JSON list")
    for hint in hints:
        hid = str(hint.get("id") or "").strip()
        if not hid:
            raise AssertionError(f"{rel}: hint missing id: {hint!r}")
        severity = str(hint.get("severity") or "").strip()
        title_obj = hint.get("title") or {}
        what_obj = hint.get("what") or {}
        symptoms_obj = hint.get("symptoms") or {}
        causes = hint.get("causes") or []
        checks = hint.get("checks") or []

        def _bi(obj: Any) -> tuple[str, str]:
            if isinstance(obj, dict):
                return str(obj.get("en") or "").strip(), str(obj.get("ru") or "").strip()
            return str(obj or "").strip(), ""

        def _bi_list(items: Any) -> tuple[list[str], list[str]]:
            en_list: list[str] = []
            ru_list: list[str] = []
            for item in items if isinstance(items, list) else []:
                en, ru = _bi(item)
                en_list.append(en)
                ru_list.append(ru)
            return en_list, ru_list

        t_en, t_ru = _bi(title_obj)
        w_en, w_ru = _bi(what_obj)
        s_en, s_ru = _bi(symptoms_obj)
        c_en, c_ru = _bi_list(causes)
        k_en, k_ru = _bi_list(checks)
        content_lines = [
            f"[EN] {t_en} ({hid}, severity={severity})",
            f"What: {w_en}",
            f"Symptoms: {s_en}",
            "Causes:",
            *[f"- {x}" for x in c_en],
            "Checks:",
            *[f"- {x}" for x in k_en],
            "",
            f"[RU] {t_ru}",
            f"Что: {w_ru}",
            f"Симптомы: {s_ru}",
            "Причины:",
            *[f"- {x}" for x in c_ru],
            "Проверки:",
            *[f"- {x}" for x in k_ru],
        ]
        content = "\n".join(content_lines).strip()
        batch.add_row(
            "manuals",
            {
                "kind": "wp23_udt_repair_hint",
                "identifier": f"UDT_REPAIR_HINT:{hid.upper()}",
                "title": t_en or hid,
                "path": rel,
                "url": None,
                "chars": len(content),
                "keywords": {
                    "hint_id": hid,
                    "severity": severity,
                    "languages": ["en", "ru"],
                    "causes_count": len(c_en),
                    "checks_count": len(k_en),
                    "has_russian": bool(t_ru or w_ru),
                },
                "content": content,
                "brand": "generic",
                "scope": "udt_repair_hints",
                "extra": {
                    "format": "udt_repair_hint_json",
                    "id": hid,
                    "severity": severity,
                    "title": hint.get("title"),
                    "what": hint.get("what"),
                    "symptoms": hint.get("symptoms"),
                    "causes": causes,
                    "checks": checks,
                    "source_tool": "AristarhUcolov/universal-diagnostic-tool",
                },
            },
            source=rel,
            license=LIC_AGPL3,
            confidence=CONF,
        )
        stat["rows"] += 1
    _register(
        batch,
        rel,
        kind="wp23_udt_repair_hints",
        title="universal-diagnostic-tool internal/repair/hints.json",
        license_name=LIC_AGPL3,
        records=stat["rows"],
        notes=(
            f"AGPL-3.0; {stat['rows']} bilingual RU/EN repair hints; "
            f"{stat['lines']} lines, {stat['bytes']} bytes"
        ),
    )
    return stat


def _ingest_hyundai(batch: NormalizedBatch, root: Path) -> dict[str, Any]:
    stats: dict[str, Any] = {}
    stats["egmpdbc"] = _ingest_dbc_file(
        batch,
        root,
        f"{H}/egmpdbc/ioniq5-2022.dbc",
        brand="hyundai",
        license_name=LIC_UNLIC_GH,
        scope="ioniq5_2022_egmp",
        vehicle="Hyundai Ioniq 5 2022 (E-GMP)",
        model="Ioniq 5 (E-GMP; also Ioniq 6 / Kia EV6 / Genesis GV60)",
        expected_msgs=29,
        expected_sigs=93,
        notes="unlicensed public GitHub repo dragz/egmpdbc (no LICENSE file)",
    )
    stats["udt_scan"] = _ingest_udt_scan(batch, root)
    stats["udt_suzuki"] = _ingest_udt_suzuki(batch, root)
    stats["udt_dtc_files"] = _ingest_udt_dtcs(batch, root)
    stats["udt_hints"] = _ingest_udt_hints(batch, root)
    return stats


# ---------------------------------------------------------------------------
# 4) Toyota: BETSY, TSS2 radar, Mazda 6th-gen DBCs + Mazda 3 UDS CSV
# ---------------------------------------------------------------------------
def _format_toyota_dtc(wire: int) -> str:
    """BETSY DtcDecoder.format: high nibble class + low 2 bits first digit."""
    nibble = (wire >> 12) & 0xF
    if nibble <= 0x3:
        letter = "P"
    elif nibble <= 0x7:
        letter = "C"
    elif nibble <= 0xB:
        letter = "B"
    else:
        letter = "U"
    return f"{letter}{nibble & 0x3}{wire & 0xFFF:03X}"


def _kotlin_string_expr(expr: str) -> str:
    parts = re.findall(r'"((?:[^"\\]|\\.)*)"', expr)
    joined = "".join(parts)
    joined = (
        joined.replace("\\n", "\n")
        .replace("\\t", "\t")
        .replace('\\"', '"')
        .replace("\\\\", "\\")
    )
    return " ".join(joined.split())


def _parse_betsy_dtc_meaning(text: str) -> tuple[list[dict[str, Any]], dict[str, Any]]:
    sev_advice: dict[str, str] = {}
    for m in re.finditer(r'(MINOR|SERIOUS|URGENT)\("((?:[^"\\]|\\.)*)"\)', text):
        sev_advice[m.group(1)] = _kotlin_string_expr(f'"{m.group(2)}"')
    entry_re = re.compile(r"0x([0-9A-Fa-f]+)\s+to\s+Meaning\(")
    starts = [(m.start(), m.group(1)) for m in entry_re.finditer(text)]
    func_pos = text.find("fun forWire")
    entries: list[dict[str, Any]] = []
    for i, (start, hex_code) in enumerate(starts):
        end = starts[i + 1][0] if i + 1 < len(starts) else func_pos
        block = text[start:end]
        wm = re.search(r"what\s*=\s*(.*?),\s*usually\s*=", block, re.S)
        um = re.search(r"usually\s*=\s*(.*?),\s*severity\s*=", block, re.S)
        sm = re.search(r"severity\s*=\s*Severity\.(\w+)", block)
        if not (wm and um and sm):
            raise AssertionError(f"DtcMeaning.kt: failed to parse explicit entry 0x{hex_code}")
        wire = int(hex_code, 16)
        what = _kotlin_string_expr(wm.group(1))
        usually = _kotlin_string_expr(um.group(1))
        sev = sm.group(1)
        if not what or not usually:
            raise AssertionError(f"DtcMeaning.kt: empty text for 0x{hex_code}")
        entries.append(
            {
                "wire": wire,
                "code": _format_toyota_dtc(wire),
                "what": what,
                "usually": usually,
                "severity": sev,
                "generated_block": False,
            }
        )
    # Programmatic block map: (1..20) around (0x3010 + block) -> P3011..P3024
    block_start = text.find("blockCodes")
    block_end = text.find("byWire", block_start)
    block_seg = text[block_start:block_end] if block_start >= 0 else ""
    rm = re.search(r"\(1\.\.(\d+)\)", block_seg)
    hm = re.search(r"0x([0-9A-Fa-f]+)\s*\+\s*block", block_seg)
    if not (rm and hm):
        raise AssertionError("DtcMeaning.kt: blockCodes generator pattern not found")
    block_count = int(rm.group(1))
    base = int(hm.group(1), 16)
    bwm = re.search(r"what\s*=\s*(.*?),\s*usually\s*=", block_seg, re.S)
    bum = re.search(r"usually\s*=\s*(.*?),\s*severity\s*=", block_seg, re.S)
    bsm = re.search(r"severity\s*=\s*Severity\.(\w+)", block_seg)
    if not (bwm and bum and bsm):
        raise AssertionError("DtcMeaning.kt: failed to parse blockCodes Meaning template")
    what_tpl = _kotlin_string_expr(bwm.group(1))
    usually_tpl = _kotlin_string_expr(bum.group(1))
    sev_tpl = bsm.group(1)
    blocks: list[dict[str, Any]] = []
    for block_idx in range(1, block_count + 1):
        wire = base + block_idx
        what = what_tpl.replace("${block}", str(block_idx)).replace("$block", str(block_idx))
        usually = usually_tpl.replace("${block}", str(block_idx)).replace(
            "$block", str(block_idx)
        )
        blocks.append(
            {
                "wire": wire,
                "code": _format_toyota_dtc(wire),
                "what": what,
                "usually": usually,
                "severity": sev_tpl,
                "generated_block": True,
            }
        )
    all_entries = entries + blocks
    seen_codes: set[str] = set()
    for e in all_entries:
        if e["code"] in seen_codes:
            raise AssertionError(f"DtcMeaning.kt: duplicate formatted code {e['code']}")
        seen_codes.add(e["code"])
        e["severity_advice"] = sev_advice.get(e["severity"], "")
    meta = {
        "explicit_entries": len(entries),
        "block_range": f"1..{block_count}",
        "block_base": f"0x{base:04X}",
        "block_entries": len(blocks),
        "total_entries": len(all_entries),
        "severity_advice": sev_advice,
    }
    return all_entries, meta


def _ingest_betsy(batch: NormalizedBatch, root: Path) -> dict[str, Any]:
    base_rel = f"{T}/BETSY"
    stats: dict[str, Any] = {}

    # --- DtcMeaning.kt ------------------------------------------------
    rel_under = f"{base_rel}/app/src/main/java/org/betsy/decode/DtcMeaning.kt"
    path = root / rel_under
    rel = _rel(root, path)
    dm_stats: dict[str, Any] = {"source": rel, "rows": 0}
    if not path.is_file():
        batch.add_quarantine(rel, "missing BETSY DtcMeaning.kt")
    else:
        entries, meta = _parse_betsy_dtc_meaning(_read_text(path))
        if meta["explicit_entries"] != 51:
            raise AssertionError(
                f"DtcMeaning.kt: expected 51 explicit entries, got {meta['explicit_entries']}"
            )
        if meta["block_entries"] != 20 or meta["block_base"] != "0x3010":
            raise AssertionError(f"DtcMeaning.kt: unexpected block map {meta}")
        for e in entries:
            batch.add_row(
                "dtcs",
                {
                    "code": e["code"],
                    "brand": "toyota",
                    "scope": "hybrid_inf",
                    "title": e["what"],
                    "description": f"{e['what']} Usually: {e['usually']}",
                    "system": "Hybrid",
                    "category": (
                        "Toyota hybrid block DTC (P3011-P3024)"
                        if e["generated_block"]
                        else "Toyota hybrid DTC"
                    ),
                    "aliases": [f"0x{e['wire']:04X}"],
                    "related_codes": [],
                    "extra": {
                        "format": "betsy_dtc_meaning_kt",
                        "wire_value": f"0x{e['wire']:04X}",
                        "wire_int": e["wire"],
                        "what": e["what"],
                        "usually": e["usually"],
                        "severity": e["severity"],
                        "severity_advice": e["severity_advice"],
                        "generated_block": e["generated_block"],
                        "source_file": "DtcMeaning.kt",
                    },
                },
                source=rel,
                license=LIC_MIT,
                confidence=CONF,
            )
            dm_stats["rows"] += 1
        dm_stats.update(meta)
        dm_stats["codes"] = [e["code"] for e in entries]
        dm_stats["note"] = (
            "Actual local file has 51 explicit hand-written entries + 20 generated "
            "battery-block entries (0x3011..0x3024 = P3011..P3024), total 71. "
            "WP23 doc wording of 53 / P3011..P3030 does not match the file; "
            "measured values asserted."
        )
        _register(
            batch,
            rel,
            kind="wp23_betsy_dtc_meaning",
            title="BETSY DtcMeaning.kt (Toyota hybrid DTC explanations)",
            license_name=LIC_MIT,
            records=len(entries),
            notes=(
                f"MIT; {meta['explicit_entries']} explicit + {meta['block_entries']} "
                "generated block codes = 71 dtcs rows (scope hybrid_inf)"
            ),
        )
    stats["dtc_meaning"] = dm_stats

    # --- PROTOCOL.md -> manuals (kind protocol_doc) -------------------
    rel_under = f"{base_rel}/docs/PROTOCOL.md"
    path = root / rel_under
    rel = _rel(root, path)
    proto_stats: dict[str, Any] = {"source": rel, "rows": 0}
    if not path.is_file():
        batch.add_quarantine(rel, "missing BETSY docs/PROTOCOL.md")
    else:
        text = _read_text(path)
        content = text.strip()
        batch.add_row(
            "manuals",
            {
                "kind": "protocol_doc",
                "identifier": "BETSY_PROTOCOL",
                "title": "BETSY protocol notes (Toyota/Lexus hybrid diagnostics over ELM327)",
                "path": rel,
                "url": None,
                "chars": len(content),
                "keywords": {
                    "brand": "toyota",
                    "protocols": ["ELM327", "OBD-II", "KWP2000", "UDS"],
                    "topics": ["hybrid_battery", "INF_subcode", "Prius_NHW20"],
                    "format": "markdown",
                },
                "content": content,
                "brand": "toyota",
                "scope": "hybrid_protocol",
                "extra": {
                    "format": "betsy_protocol_md",
                    "file": "docs/PROTOCOL.md",
                    "lines": len(text.splitlines()),
                    "chars_total": len(content),
                    "license_note": "MIT (BETSY)",
                },
            },
            source=rel,
            license=LIC_MIT,
            confidence=CONF,
        )
        proto_stats["rows"] = 1
        proto_stats["chars"] = len(content)
        proto_stats["lines"] = len(text.splitlines())
        _register(
            batch,
            rel,
            kind="protocol_doc",
            title="BETSY docs/PROTOCOL.md",
            license_name=LIC_MIT,
            records=1,
            notes=(
                f"MIT; Toyota/Lexus hybrid ELM327 protocol notes, {len(content)} chars "
                f"({len(text.splitlines())} lines)"
            ),
        )
    stats["protocol_md"] = proto_stats

    # --- generic_dtc.tsv -> dtcs --------------------------------------
    rel_under = (
        f"{base_rel}/app/src/main/resources/org/betsy/decode/generic_dtc.tsv"
    )
    path = root / rel_under
    rel = _rel(root, path)
    gen_stats: dict[str, Any] = {"source": rel, "rows": 0}
    if not path.is_file():
        batch.add_quarantine(rel, "missing BETSY generic_dtc.tsv")
    else:
        text = _read_text(path)
        lines = text.splitlines()
        comment_lines = 0
        rows_parsed: list[tuple[str, str]] = []
        for i, raw in enumerate(lines, 1):
            if not raw.strip():
                continue
            if raw.startswith("#"):
                comment_lines += 1
                continue
            parts = raw.split("\t")
            if len(parts) != 2 or not parts[0].strip() or not parts[1].strip():
                raise AssertionError(f"{rel}:{i}: unexpected generic_dtc.tsv line {raw!r}")
            rows_parsed.append((parts[0].strip().upper(), parts[1].strip()))
        if len(rows_parsed) != 9415 or len(set(c for c, _ in rows_parsed)) != 9415:
            raise AssertionError(
                f"{rel}: expected 9415 unique generic DTC rows, got {len(rows_parsed)}"
            )
        for code, desc in rows_parsed:
            batch.add_row(
                "dtcs",
                {
                    "code": code,
                    "brand": "generic",
                    "scope": "betsy_generic_obd",
                    "title": desc,
                    "description": desc,
                    "system": _dtc_system(code),
                    "category": "OBD-II generic DTC",
                    "aliases": [],
                    "related_codes": [],
                    "extra": {
                        "format": "betsy_generic_dtc_tsv",
                        "source_catalog": "Wal33D/dtc-database (MIT)",
                        "locale": "en",
                    },
                },
                source=rel,
                license=LIC_MIT,
                confidence=CONF,
            )
            gen_stats["rows"] += 1
        gen_stats.update(
            {
                "lines": len(lines),
                "comments": comment_lines,
                "unique_codes": len({c for c, _ in rows_parsed}),
                "note": "Source catalog Wal33D/dtc-database MIT, vendored in BETSY MIT repo.",
            }
        )
        _register(
            batch,
            rel,
            kind="wp23_betsy_generic_dtc",
            title="BETSY generic_dtc.tsv (generic OBD-II titles)",
            license_name=LIC_MIT,
            records=len(rows_parsed),
            notes=(
                f"MIT (BETSY; catalog Wal33D/dtc-database MIT); {len(rows_parsed)} "
                f"unique codes, {len(lines)} lines incl. {comment_lines} comment lines"
            ),
        )
    stats["generic_dtc"] = gen_stats

    # --- nhw20_temperature_vectors.json metadata ----------------------
    rel_under = f"{base_rel}/app/src/test/resources/nhw20_temperature_vectors.json"
    path = root / rel_under
    rel = _rel(root, path)
    vec_stats: dict[str, Any] = {"source": rel, "rows": 0}
    if not path.is_file():
        batch.add_quarantine(rel, "missing BETSY nhw20_temperature_vectors.json")
    else:
        data = json.loads(_read_text(path))
        vectors = data.get("temperature_vectors") if isinstance(data, dict) else None
        if not isinstance(vectors, list):
            raise AssertionError(f"{rel}: missing temperature_vectors list")
        captures = data.get("captures") if isinstance(data, dict) else None
        vec_stats.update(
            {
                "vectors": len(vectors),
                "captures": len(captures) if isinstance(captures, list) else None,
                "keys": sorted(data.keys()) if isinstance(data, dict) else [],
                "note": "Metadata-only: registered source + stats; no rows emitted into dids_pids/dtcs.",
            }
        )
        _register(
            batch,
            rel,
            kind="wp23_betsy_temperature_vectors",
            title="BETSY nhw20_temperature_vectors.json",
            license_name=LIC_MIT,
            records=0,
            notes=(
                f"MIT; metadata-only (0 rows); {len(vectors)} temperature vectors"
                + (
                    f", {len(captures)} captures"
                    if isinstance(captures, list)
                    else ""
                )
            ),
        )
    stats["nhw20_vectors"] = vec_stats
    return stats


TSS2_FILES = [
    "decodificador_radar.h",
    "comun.py",
    "camara.py",
    "despertar.py",
]


def _ingest_tss2(batch: NormalizedBatch, root: Path) -> dict[str, Any]:
    base = root / T / "toyota-tss2-radar-can"
    stat: dict[str, Any] = {
        "directory": _rel(root, base),
        "files": {},
        "unique_ids": 0,
        "rows": 0,
    }
    occ_by_id: dict[int, list[dict[str, Any]]] = defaultdict(list)
    ids_by_file: dict[str, list[int]] = {}
    token_re = re.compile(r"\b0x([0-9A-Fa-f]{3})\b")
    for fname in TSS2_FILES:
        path = base / fname
        rel = _rel(root, path)
        if not path.is_file():
            batch.add_quarantine(rel, "missing TSS2 source file")
            stat["files"][fname] = {"error": "missing"}
            continue
        text = _read_text(path)
        file_ids: set[int] = set()
        for lineno, line in enumerate(text.splitlines(), 1):
            for m in token_re.finditer(line):
                val = int(m.group(1), 16)
                if 0x100 <= val <= 0x7FF:
                    file_ids.add(val)
                    occ_by_id[val].append(
                        {
                            "file": rel,
                            "line": lineno,
                            "context": line.strip()[:220],
                        }
                    )
        ids_by_file[fname] = sorted(file_ids)
        stat["files"][fname] = {
            "source": rel,
            "ids": [f"0x{v:03X}" for v in sorted(file_ids)],
            "id_count": len(file_ids),
        }
        _register(
            batch,
            rel,
            kind="wp23_tss2_source",
            title=f"toyota-tss2-radar-can {fname}",
            license_name=LIC_MIT,
            records=len(file_ids),
            notes=(
                f"MIT; regex-extracted {len(file_ids)} literal 0x100-0x7FF CAN IDs "
                "from source/header comments"
            ),
        )
    if len(occ_by_id) != 26:
        raise AssertionError(
            f"TSS2 literal CAN ID set changed: expected 26 unique, got {len(occ_by_id)}"
        )
    known_labels = {
        0x123: "Radar status message (ID_ESTADO/RADAR_ID_ESTADO)",
        0x19F: "Last radar B-track message / cycle end (RADAR_ID_FIN_CICLO)",
        0x180: "Radar track block start (TSS2 A-track 0x180-0x18F)",
        0x190: "Radar track block start (TSS2 B-track 0x190-0x19F)",
        0x210: "Radar track block start (TSS-P A-track 0x210-0x21F)",
        0x220: "Radar track block start (TSS-P B-track 0x220-0x22F)",
        0x22F: "Radar track block end (TSS-P B-track last ID)",
        0x1A0: "Exclusive range bound after TSS2 B-track (range(0x190, 0x1A0))",
        0x230: "Exclusive range bound after TSS-P B-track (range(0x220, 0x230))",
        0x343: "ACC control ID (ID_ACC_CONTROL, TSS-P wake-up)",
        0x440: "Camera emulation CAN message 0x440",
        0x441: "Camera emulation CAN message 0x441",
    }
    for val in sorted(occ_by_id):
        occs = occ_by_id[val]
        primary_rel = occs[0]["file"]
        # Prefer a context where the id is defined, not a mirrored comment.
        name = known_labels.get(val)
        if not name:
            if 0x240 <= val <= 0x249:
                name = f"Camera emulation frame 0x{val:03X}"
            elif 0x128 <= val <= 0x161 or val in (0x141, 0x283, 0x344, 0x365, 0x366, 0x4CB):
                name = f"TSS2/TSS-P camera or wake-up template 0x{val:03X}"
            else:
                name = f"Toyota TSS2 CAN ID 0x{val:03X}"
        primary_ctx = occs[0]["context"]
        files_seen = list(dict.fromkeys(o["file"] for o in occs))
        batch.add_row(
            "can_messages",
            {
                "kind": "wp23_tss2_can_id",
                "identifier": f"{val:03X}",
                "name": name,
                "bus": "Toyota TSS2 private/ADAS CAN",
                "dlc": None,
                "period_ms": None,
                "content": primary_ctx,
                "fields_json": {},
                "brand": "toyota",
                "vehicle": "Toyota TSS2 radar (Denso 88210-33120) / camera CAN",
                "scope": "toyota_tss2_radar",
                "extra": {
                    "format": "toyota_tss2_can_id_regex",
                    "hex": f"0x{val:03X}",
                    "value": val,
                    "primary_context": primary_ctx,
                    "occurrences": occs,
                    "source_files": files_seen,
                    "range_boundary_only": val in (0x1A0, 0x230),
                    "note": (
                        "Extracted by regex from MIT toyota-tss2-radar-can "
                        "source files; 0x1A0/0x230 are exclusive range() bounds."
                    ),
                },
            },
            source=primary_rel,
            license=LIC_MIT,
            confidence=CONF,
        )
        stat["rows"] += 1
    stat["unique_ids"] = len(occ_by_id)
    stat["ids"] = [f"0x{v:03X}" for v in sorted(occ_by_id)]
    return stat


def _ingest_mazda(batch: NormalizedBatch, root: Path) -> dict[str, Any]:
    stats: dict[str, Any] = {}
    stats["hscan"] = _ingest_dbc_file(
        batch,
        root,
        f"{T}/CAN_DBC_6thGenMazda/MX5ND_6thGenMazda_HSCAN.dbc",
        brand="mazda",
        license_name=LIC_CC_BY_4,
        scope="mx5nd_6thgen_hscan",
        vehicle="Mazda MX-5 ND / 6th-gen Mazda HS-CAN",
        expected_msgs=148,
        expected_sigs=145,
        notes="CC-BY-4.0 berumiya/CAN_DBC_6thGenMazda (attribution: berumiya 990S labo)",
    )
    stats["mscan"] = _ingest_dbc_file(
        batch,
        root,
        f"{T}/CAN_DBC_6thGenMazda/MX5ND_6thGenMazda_MSCAN.dbc",
        brand="mazda",
        license_name=LIC_CC_BY_4,
        scope="mx5nd_6thgen_mscan",
        vehicle="Mazda MX-5 ND / 6th-gen Mazda MS-CAN",
        expected_msgs=35,
        expected_sigs=10,
        notes="CC-BY-4.0 berumiya/CAN_DBC_6thGenMazda (attribution: berumiya 990S labo)",
    )
    # Mazda 3 UDS PIDs CSV (Gist)
    rel_under = f"{T}/mazda3_uds_pids_gist.csv"
    path = root / rel_under
    rel = _rel(root, path)
    csv_stats: dict[str, Any] = {"source": rel, "rows": 0}
    if not path.is_file():
        batch.add_quarantine(rel, "missing mazda3_uds_pids_gist.csv")
    else:
        parsed = _parse_torque_csv(path)
        rows = parsed["rows"]
        if len(rows) != 51:
            raise AssertionError(f"{rel}: expected 51 Mazda PIDs, got {len(rows)}")
        seen: set[str] = set()
        for idx, row in enumerate(rows, 1):
            name = row.get("name") or row.get("shortname") or f"row_{idx}"
            short = row.get("shortname")
            mode_raw = row.get("modeandpid")
            canon = _canon_hex(mode_raw)
            ident = f"{canon or 'COMPUTED'}:{name}"
            if ident in seen:
                raise AssertionError(f"{rel}: duplicate Mazda identifier {ident!r}")
            seen.add(ident)
            equation = row.get("equation")
            header = row.get("header")
            batch.add_row(
                "dids_pids",
                {
                    "kind": "wp23_mazda3_torque_pid",
                    "identifier": ident,
                    "name": name,
                    "description": (
                        f"{short + ': ' if short and short != name else ''}"
                        f"{equation or 'computed PID'}"
                    ),
                    "brand": "mazda",
                    "scope": "mazda3_uds_pids",
                    "header": header,
                    "ecu": header,
                    "unit": row.get("units"),
                    "formula": equation,
                    "min_value": row.get("minvalue"),
                    "max_value": row.get("maxvalue"),
                    "aliases": [short] if short and short != name else [],
                    "extra": {
                        "format": "mazda3_uds_pids_gist_csv",
                        "file": "mazda3_uds_pids_gist.csv",
                        "vehicle": "Mazda 3",
                        "short_name": short,
                        "mode_and_pid": mode_raw,
                        "equation": equation,
                        "header": header,
                        "scale": row.get("scale"),
                        "minimum_refresh_delay_ms": row.get("minimumrefreshdelaymillis"),
                        "raw": row.get("_raw"),
                    },
                },
                source=rel,
                license=LIC_UNLIC_GIST,
                confidence=CONF,
            )
            csv_stats["rows"] += 1
        csv_stats.update(
            {
                "raw_data_lines": parsed["raw_data_lines"],
                "blank_lines": parsed["blank_lines"],
            }
        )
        _register(
            batch,
            rel,
            kind="wp23_mazda_torque_csv",
            title="Mazda 3 UDS PIDs Gist CSV",
            license_name=LIC_UNLIC_GIST,
            records=len(rows),
            notes=(
                "unlicensed public GitHub Gist (agronick); 51 Mazda 3 UDS 0x22 "
                "Torque PIDs with scaling formulas"
            ),
        )
    stats["uds_csv"] = csv_stats
    return stats


def _ingest_toyota(batch: NormalizedBatch, root: Path) -> dict[str, Any]:
    stats: dict[str, Any] = {}
    stats["betsy"] = _ingest_betsy(batch, root)
    stats["tss2"] = _ingest_tss2(batch, root)
    stats["mazda"] = _ingest_mazda(batch, root)
    return stats


# ---------------------------------------------------------------------------
# 5) Honda: Civic FL5 signals CSV/JSON metadata + Accord research DBCs
# ---------------------------------------------------------------------------
def _ingest_honda(batch: NormalizedBatch, root: Path) -> dict[str, Any]:
    stats: dict[str, Any] = {}
    base = root / HO / "fl5-can-signals"
    csv_rel_under = f"{HO}/fl5-can-signals/data/signals.csv"
    csv_path = root / csv_rel_under
    csv_rel = _rel(root, csv_path)
    fl5_stats: dict[str, Any] = {
        "csv_source": csv_rel,
        "rows": 0,
        "json_metadata": {},
        "default_json_metadata": {},
    }

    # --- signals.json + signalsets/v3/default.json metadata ------------
    json_path = base / "data" / "signals.json"
    json_rel = _rel(root, json_path)
    json_meta: dict[str, Any] = {}
    if json_path.is_file():
        data = json.loads(_read_text(json_path))
        counts = data.get("counts") if isinstance(data, dict) else None
        signals = data.get("signals") if isinstance(data, dict) else None
        json_meta = {
            "schema": data.get("schema") if isinstance(data, dict) else None,
            "document_title": ((data.get("document") or {}).get("title") if isinstance(data, dict) else None),
            "document_license": ((data.get("document") or {}).get("license") if isinstance(data, dict) else None),
            "counts": counts,
            "signals_list_len": len(signals) if isinstance(signals, list) else None,
            "data_version": data.get("data_version") if isinstance(data, dict) else None,
            "vehicle_scope": ((data.get("vehicle") or {}).get("scope") if isinstance(data, dict) else None),
        }
        fl5_stats["json_metadata"] = json_meta
        _register(
            batch,
            json_rel,
            kind="wp23_fl5_signals_json_metadata",
            title="Civic FL5 signals.json metadata",
            license_name=LIC_CC_BY_SA_4,
            records=0,
            notes=(
                "Metadata-only companion to signals.csv (no duplicate rows emitted); "
                f"schema={json_meta.get('schema')}, counts={counts}, "
                f"signals={json_meta.get('signals_list_len')}, "
                "documentation/data CC-BY-SA-4.0, code MIT"
            ),
        )
    else:
        batch.add_quarantine(json_rel, "missing fl5 signals.json")

    default_path = base / "signalsets" / "v3" / "default.json"
    default_rel = _rel(root, default_path)
    default_meta: dict[str, Any] = {}
    if default_path.is_file():
        data2 = json.loads(_read_text(default_path))
        commands = data2.get("commands") if isinstance(data2, dict) else None
        sig_count = 0
        if isinstance(commands, list):
            for cmd in commands:
                if isinstance(cmd, dict) and isinstance(cmd.get("signals"), list):
                    sig_count += len(cmd["signals"])
        default_meta = {
            "commands": len(commands) if isinstance(commands, list) else None,
            "signals_referenced": sig_count,
            "keys": sorted(data2.keys()) if isinstance(data2, dict) else [],
        }
        fl5_stats["default_json_metadata"] = default_meta
        _register(
            batch,
            default_rel,
            kind="wp23_fl5_signalset_metadata",
            title="Civic FL5 signalsets/v3/default.json metadata",
            license_name=LIC_CC_BY_SA_4,
            records=0,
            notes=(
                "Metadata-only OBDb v3 signal-set commands; no rows emitted to "
                f"avoid duplicating signals.csv; commands={default_meta.get('commands')}, "
                f"signals_referenced={sig_count}"
            ),
        )
    else:
        batch.add_quarantine(default_rel, "missing fl5 signalsets/v3/default.json")

    # --- signals.csv -> 111 dids_pids rows -----------------------------
    if not csv_path.is_file():
        batch.add_quarantine(csv_rel, "missing fl5 signals.csv")
    else:
        text = _read_text(csv_path)
        rows = list(csv.DictReader(io.StringIO(text)))
        if len(rows) != 111:
            raise AssertionError(f"{csv_rel}: expected 111 signal rows, got {len(rows)}")
        seen: set[str] = set()
        for i, row in enumerate(rows, 1):
            did = (row.get("did") or "").strip()
            name = (row.get("name") or "").strip() or f"signal_{i}"
            offset = (row.get("offset") or "").strip()
            module_addr = (row.get("module_address") or "").strip()
            ident = f"{did}:{name}:{offset}"
            if ident in seen:
                raise AssertionError(f"{csv_rel}: duplicate FL5 identifier {ident!r}")
            seen.add(ident)
            name_en = (row.get("name_en") or "").strip()
            name_zh = (row.get("name_zh") or "").strip()
            module = (row.get("module") or "").strip()
            aliases = []
            for a in (name, name_en, name_zh):
                if a and a != (name_en or name) and a not in aliases:
                    aliases.append(a)
            scale = (row.get("scale") or "").strip()
            add = (row.get("add") or "").strip()
            bit_length = (row.get("bit_length") or "").strip()
            endian = (row.get("endian") or "").strip()
            signed = (row.get("signed") or "").strip()
            formula = (
                f"raw * {scale or '1'} + ({add or '0'}) "
                f"[{bit_length or '?'}-bit {endian or '?'}"
                f"{', signed' if signed.lower() == 'true' else ''}]"
            )
            desc = (
                f"{name_en or name}"
                + (f" / {name_zh}" if name_zh else "")
                + f" — {module} DID {did} byte offset {offset} "
                f"({row.get('size_bytes') or '?'} byte(s), {endian or '?'})"
            )
            batch.add_row(
                "dids_pids",
                {
                    "kind": "wp23_honda_fl5_signal",
                    "identifier": ident,
                    "name": name_en or name,
                    "description": desc,
                    "brand": "honda",
                    "scope": "civic_fl5_signals",
                    "header": module_addr,
                    "ecu": module or None,
                    "unit": (row.get("unit") or "").strip() or None,
                    "formula": formula,
                    "min_value": (row.get("value_min") or "").strip() or None,
                    "max_value": (row.get("value_max") or "").strip() or None,
                    "aliases": aliases,
                    "extra": {
                        "format": "fl5_signals_csv",
                        "file": "data/signals.csv",
                        "json_metadata_source": json_rel,
                        "signal_key": name,
                        "confidence_label": (row.get("confidence") or "").strip() or None,
                        "raw": {k: (v.strip() if isinstance(v, str) else v) for k, v in row.items()},
                    },
                },
                source=csv_rel,
                license=LIC_CC_BY_SA_4,
                confidence=CONF,
            )
            fl5_stats["rows"] += 1
        _register(
            batch,
            csv_rel,
            kind="wp23_fl5_signals_csv",
            title="Honda Civic FL5 signals.csv (111 decoded signals)",
            license_name=LIC_CC_BY_SA_4,
            records=fl5_stats["rows"],
            notes=(
                "CC-BY-SA-4.0 Caldis/fl5-can-signals; 111 decoded UDS DID/CAN "
                "signals (documentation and data CC BY-SA 4.0, code MIT); "
                "metadata-only JSON companions registered without duplicate rows"
            ),
        )
        fl5_stats["json_signals_match"] = json_meta.get("signals_list_len") in (None, 111)
    stats["fl5"] = fl5_stats

    # --- Accord research DBCs ------------------------------------------
    stats["accord_dbc"] = [
        _ingest_dbc_file(
            batch,
            root,
            f"{HO}/accord-can-research/dbc/accord_2003_research.dbc",
            brand="honda",
            license_name=LIC_UNLIC_GH,
            scope="accord_2003_research",
            vehicle="Honda Accord 2003 (F-CAN research DBC)",
            expected_msgs=6,
            expected_sigs=66,
            notes=(
                "unlicensed-public-github; explicit no-license notice in "
                "LICENSING.md (no reuse license applied), local research only"
            ),
        ),
        _ingest_dbc_file(
            batch,
            root,
            f"{HO}/accord-can-research/dbc/accord_2007_research.dbc",
            brand="honda",
            license_name=LIC_UNLIC_GH,
            scope="accord_2007_research",
            vehicle="Honda Accord 2007 (F-CAN research DBC)",
            expected_msgs=10,
            expected_sigs=130,
            notes=(
                "unlicensed-public-github; explicit no-license notice in "
                "LICENSING.md (no reuse license applied), local research only"
            ),
        ),
    ]
    return stats


# ---------------------------------------------------------------------------
# Entry point
# ---------------------------------------------------------------------------
def ingest(data_root: Path | str | None = None) -> NormalizedBatch:
    start = time.perf_counter()
    root = resolve_data_root(data_root)
    batch = NormalizedBatch(MODULE)
    stats: dict[str, Any] = {}
    timings: dict[str, float] = {}
    for key, fn in (
        ("gds4all", _ingest_gds4all_routines),
        ("rising", _ingest_rising),
        ("hyundai", _ingest_hyundai),
        ("toyota", _ingest_toyota),
        ("honda", _ingest_honda),
    ):
        tick = time.perf_counter()
        stats[key] = fn(batch, root)
        timings[key] = round(time.perf_counter() - tick, 3)
    stats["counts"] = batch.counts()
    stats["source_count"] = len(batch.sources)
    stats["timing_s"] = timings
    stats["elapsed_s"] = round(time.perf_counter() - start, 3)
    batch.stats = stats
    return batch


# ---------------------------------------------------------------------------
# Selftest assertions
# ---------------------------------------------------------------------------
def _selftest_checks(batch: NormalizedBatch, data_root: Path) -> None:
    rows = batch.rows
    stats = batch.stats
    counts = batch.counts()

    # ---- global table counts -------------------------------------------
    expected_counts = {
        "dtcs": 12500,
        "dids_pids": 537,
        "ecus": 73,
        "routines": 32702,
        "can_messages": 306,
        "manuals": 69,
    }
    assert counts == expected_counts, f"table counts {counts} != {expected_counts}"
    assert len(batch.sources) == 3014, f"sources {len(batch.sources)} != 3014"
    assert not batch.quarantined, f"unexpected quarantine: {batch.quarantined[:5]}"

    allowed_licenses = {
        LIC_UNSPEC,
        LIC_UNLIC_GH,
        LIC_UNLIC_GIST,
        LIC_APACHE2,
        LIC_GPL3,
        LIC_AGPL3,
        LIC_MIT,
        LIC_CC_BY_4,
        LIC_CC_BY_SA_4,
    }
    metadata_only_sources = {
        f"data/{T}/BETSY/app/src/test/resources/nhw20_temperature_vectors.json",
        f"data/{HO}/fl5-can-signals/data/signals.json",
        f"data/{HO}/fl5-can-signals/signalsets/v3/default.json",
    }
    allowed_prefixes = (
        "data/hyundai/gds4all/decrypted_xef/",
        f"data/{R}/",
        f"data/{H}/",
        f"data/{T}/",
        f"data/{HO}/",
    )
    for key, entry in batch.sources.items():
        assert any(key.startswith(p) for p in allowed_prefixes), f"unexpected source {key!r}"
        assert entry.get("license") in allowed_licenses, (
            f"source {key} license {entry.get('license')!r}"
        )
        if key not in metadata_only_sources:
            if entry.get("kind") == "wp23_gds4all_systemtree":
                # Some systemtree XMLs contain only DTC/current-data definitions
                # and no actuationtestnode/addfunction routine rows.
                assert entry.get("records", 0) >= 0
            else:
                assert entry.get("records", 0) > 0, (
                    f"source {key} has records={entry.get('records')}"
                )
        else:
            assert entry.get("records") == 0, f"metadata source {key} records != 0"
        disk = data_root / key[len("data/") :]
        assert disk.is_file(), f"registered source missing on disk: {key}"

    # ---- global provenance / required fields ----------------------------
    for table, table_rows in rows.items():
        seen: set[tuple[Any, ...]] = set()
        for row in table_rows:
            assert row.get("vehicle_verified") == 0, f"{table} row vehicle_verified != 0"
            src = row.get("source")
            assert isinstance(src, str) and src.startswith("data/"), (
                f"{table} row bad source {src!r}"
            )
            assert src in batch.sources, f"{table} row source not registered: {src!r}"
            assert row.get("license") in allowed_licenses, (
                f"{table} row bad license {row.get('license')!r}"
            )
            assert row.get("confidence") == CONF, (
                f"{table} row confidence {row.get('confidence')!r} != {CONF}"
            )
            assert row.get("confidence") in ALLOWED_CONFIDENCE
            if table == "dtcs":
                assert row.get("code") and row.get("brand") and row.get("scope")
                k = (row["code"], row["brand"], row["scope"])
            elif table == "ecus":
                assert row.get("identifier") and row.get("brand") and row.get("scope")
                k = (row["kind"], row["identifier"], row["brand"], row["scope"])
            elif table == "dids_pids":
                assert row.get("identifier") and row.get("brand") and row.get("scope")
                k = (row["kind"], row["identifier"], row["brand"], row["scope"])
            elif table == "routines":
                assert row.get("identifier") and row.get("brand") and row.get("scope")
                k = (row["kind"], row["identifier"], row["brand"], row["scope"])
            elif table == "can_messages":
                assert row.get("identifier") and row.get("brand") and row.get("scope")
                k = (row["kind"], row["identifier"], row["scope"])
            elif table == "manuals":
                assert row.get("identifier")
                k = (row["kind"], row["identifier"])
            else:
                k = None
            if k is not None:
                assert k not in seen, f"{table} duplicate key {k!r}"
                seen.add(k)

    # ---- 1) GDS4ALL routines -------------------------------------------
    gds = stats["gds4all"]
    routines = rows["routines"]
    act_rows = [r for r in routines if r["kind"] == "gds4all_actuationtest"]
    add_rows = [r for r in routines if r["kind"] == "gds4all_addfunction"]
    assert len(act_rows) >= 24779, f"gds actuation rows {len(act_rows)} < 24779"
    assert len(add_rows) >= 7923, f"gds addfunction rows {len(add_rows)} < 7923"
    assert len(act_rows) == gds["actuationtestnode_emitted"] == 24779, (
        f"gds actuation emitted mismatch: rows={len(act_rows)} "
        f"stat={gds['actuationtestnode_emitted']}"
    )
    assert len(add_rows) == gds["addfunction_emitted"] == 7923
    assert gds["actuationtestnode_total"] == 24852, gds["actuationtestnode_total"]
    assert gds["actuationtestnode_skipped_no_request"] == 73
    assert gds["addfunction_total"] == 7923
    assert gds["addfunction_unique_pairs"] == 626, gds["addfunction_unique_pairs"]
    assert gds["function_declared_total"] == 17349, gds["function_declared_total"]
    assert gds["systemtree_processed"] == 2975, gds["systemtree_processed"]
    assert gds["quarantined"] == 0, gds["quarantined"]
    assert gds["xml_files_total"] == 2981
    assert gds["files_by_brand"] == {"hyundai": 2372, "kia": 603}, gds["files_by_brand"]
    assert set(gds["actuation_by_brand"]) == {"hyundai", "kia"}
    assert set(gds["addfunction_by_brand"]) == {"hyundai", "kia"}
    assert sum(gds["actuation_by_brand"].values()) == len(act_rows)
    assert sum(gds["addfunction_by_brand"].values()) == len(add_rows)
    assert gds["actuation_by_brand"]["hyundai"] > 0
    assert gds["actuation_by_brand"]["kia"] > 0
    for row in act_rows + add_rows:
        assert row["license"] == LIC_UNSPEC
        assert row["scope"] == "gds4all"
        assert row["brand"] in ("hyundai", "kia")
        assert row["source"].startswith("data/hyundai/gds4all/decrypted_xef/")
        extra = _json_obj(row, "extra")
        assert extra.get("safety_class") == "routine_ref_only", extra.get("safety_class")
        assert row.get("routine_id") is not None
        assert row.get("procedure")
    sample_act = next(
        (
            r
            for r in act_rows
            if r["identifier"].startswith("9003G0#ACT")
            and "8098F1033001FF3C" in (r.get("procedure") or "")
        ),
        None,
    )
    assert sample_act is not None, "sample GDS actuation 9003G0 payload missing"
    sample_act_extra = _json_obj(sample_act, "extra")
    assert "8098F1033001FF3C" in sample_act_extra["request_hex"]
    assert sample_act_extra["node_attrs"].get("index") == "124"
    assert sample_act["routine_id"] == "124"
    sample_add = next(
        (
            r
            for r in add_rows
            if r["identifier"].startswith("ABC0G0#ADD")
            and r.get("routine_id") == "12800"
        ),
        None,
    )
    assert sample_add is not None, "sample GDS addfunction 12800 missing"
    sample_add_extra = _json_obj(sample_add, "extra")
    assert sample_add_extra.get("fuctiondesc") == "5"
    assert sample_add_extra.get("step_count") == 2
    assert len(sample_add_extra.get("steps") or []) == 2

    # ---- 2) Rising ------------------------------------------------------
    rising = stats["rising"]
    assert rising["jaecoo_dbc"]["messages"] == 13
    assert rising["jaecoo_dbc"]["signals"] == 74
    jae_rows = [r for r in rows["can_messages"] if r["scope"] == "jaecoo_j7_2026"]
    assert len(jae_rows) == 13
    assert all(r["brand"] == "chery" and r["license"] == LIC_UNLIC_GH for r in jae_rows)
    assert all("Jaecoo J7" in (r.get("vehicle") or "") for r in jae_rows)
    jae_signal_total = 0
    for r in jae_rows:
        fields = r.get("fields_json")
        parsed_fields = json.loads(fields) if isinstance(fields, str) else fields
        assert isinstance(parsed_fields, list)
        jae_signal_total += len(parsed_fields)
    assert jae_signal_total == 74

    mg = rising["mg_csv"]
    assert mg["total_rows"] == 372
    assert mg["actual_nonempty_rows"]["total"] == 372
    assert mg["doc_claim_counts"]["total"] == 387
    mg_expected = {
        "mg4_ev": 246,
        "mg_zs_ev": 104,
        "mg5_ev": 14,
        "mg_zs_ev_imperial": 8,
    }
    for scope, want in mg_expected.items():
        got = [r for r in rows["dids_pids"] if r["scope"] == scope]
        assert len(got) == want, f"MG scope {scope}: {len(got)} != {want}"
        assert all(r["brand"] == "mg" and r["license"] == LIC_APACHE2 for r in got)
        assert all(r.get("name") and _json_obj(r, "extra").get("format") == "wp23_mg_torque_csv" for r in got)
    mg4_files = mg["files"]
    assert mg4_files["extendedpids/MG4 EV.csv"]["raw_data_lines"] == 261
    assert mg4_files["extendedpids/MG4 EV.csv"]["blank_lines"] == 15
    assert mg4_files["extendedpids/MG ZS EV (Imperial).csv"]["raw_data_lines"] == 9
    assert mg4_files["extendedpids/MG ZS EV (Imperial).csv"]["blank_lines"] == 1
    assert mg4_files["extendedpids/MG5 EV.csv"]["raw_data_lines"] == 14
    mg_dc = next(
        r for r in rows["dids_pids"] if r["scope"] == "mg4_ev" and r["name"] == "MG DC Bus Voltage"
    )
    assert mg_dc["identifier"] == "22B041:MG DC Bus Voltage"
    assert mg_dc["header"] == "781"
    assert mg_dc["formula"] == "INT16(A:B) * 0.25"
    assert mg_dc["unit"] == "V"
    mg_computed = next(
        r for r in rows["dids_pids"] if r["scope"] == "mg4_ev" and r["name"] == "SocDiff"
    )
    assert mg_computed["identifier"].startswith("COMPUTED:")

    mg_dbc = rising["mg_charger_dbc"]
    assert [x["messages"] for x in mg_dbc] == [21, 1]
    assert [x["signals"] for x in mg_dbc] == [7, 4]
    mg_can = [r for r in rows["can_messages"] if r["brand"] == "mg"]
    assert len(mg_can) == 22
    assert all(r["license"] == LIC_GPL3 for r in mg_can)

    byd_dbc = rising["byd_dbc"]
    assert [x["messages"] for x in byd_dbc] == [15, 2]
    assert [x["signals"] for x in byd_dbc] == [21, 11]
    byd_can = [r for r in rows["can_messages"] if r["brand"] == "byd"]
    assert len(byd_can) == 17
    assert sum(1 for r in byd_can if r["scope"] == "byd_h_sma" and r["license"] == LIC_GPL3) == 15
    assert sum(1 for r in byd_can if r["scope"] == "byd_tang_phev_2015" and r["license"] == LIC_MIT) == 2
    byd_pid_rows = [r for r in rows["dids_pids"] if r["brand"] == "byd"]
    assert {r["identifier"] for r in byd_pid_rows} == {"220008", "220009", "221FFC"}
    assert all(r["license"] == LIC_MIT and r["scope"] == "byd_obdgauge" for r in byd_pid_rows)
    assert rising["byd_java"]["gauge_item_java_present"] is False
    assert "GaugeItem.java" in rising["byd_java"].get("caveat", "")
    byd_volt = next(r for r in byd_pid_rows if r["identifier"] == "220008")
    assert byd_volt["unit"] == "V"
    assert "little-endian" in byd_volt["formula"]
    byd_soc = next(r for r in byd_pid_rows if r["identifier"] == "221FFC")
    assert byd_soc["unit"] == "%"

    # ---- 3) Hyundai -----------------------------------------------------
    hyundai = stats["hyundai"]
    assert hyundai["egmpdbc"]["messages"] == 29
    assert hyundai["egmpdbc"]["signals"] == 93
    ioniq_rows = [r for r in rows["can_messages"] if r["scope"] == "ioniq5_2022_egmp"]
    assert len(ioniq_rows) == 29
    assert all(r["brand"] == "hyundai" and r["license"] == LIC_UNLIC_GH for r in ioniq_rows)
    ioniq_sigs = sum(
        len(json.loads(r["fields_json"]) if isinstance(r["fields_json"], str) else r["fields_json"])
        for r in ioniq_rows
    )
    assert ioniq_sigs == 93

    scan_stats = hyundai["udt_scan"]
    assert scan_stats["pairs"] == 37
    assert scan_stats["unique_addresses"] == 72
    assert scan_stats["all_0x7xx_tokens"] == 72
    scan_rows = [r for r in rows["ecus"] if r["kind"] == "wp23_udt_scan_address"]
    assert len(scan_rows) == 72
    assert len({r["identifier"] for r in scan_rows}) == 72
    assert all(r["license"] == LIC_AGPL3 and r["scope"] == "udt_can_scan" for r in scan_rows)
    assert {"0x7E0", "0x7E8", "0x7B0", "0x760", "0x7C6"} <= {r["identifier"] for r in scan_rows}
    reused = next(r for r in scan_rows if r["identifier"] == "0x7B0")
    reused_extra = _json_obj(reused, "extra")
    assert set(reused_extra["roles"]) == {"tx", "rx"}
    assert hyundai["udt_suzuki"]["rows"] == 1
    suz = next(r for r in rows["ecus"] if r["kind"] == "wp23_udt_ecu_def")
    assert suz["identifier"] == "suzuki-sds" and suz["brand"] == "suzuki"
    assert suz["protocol"] == "kwp2000" and suz["license"] == LIC_AGPL3
    suz_extra = _json_obj(suz, "extra")
    assert suz_extra.get("block_count") == 1 and suz_extra.get("live_param_count") == 8

    udt_dtcs = hyundai["udt_dtc_files"]
    assert len(udt_dtcs["files"]) == 9
    assert udt_dtcs["total_rows"] == 3014
    assert udt_dtcs["total_lines"] == 3068
    for fname, want in UDT_DTC_EXPECTED.items():
        assert udt_dtcs["files"][fname]["rows"] == want, f"{fname}: {udt_dtcs['files'][fname]}"
    udt_dtc_rows = [r for r in rows["dtcs"] if r["scope"].startswith("udt_dtc_")]
    assert len(udt_dtc_rows) == 3014
    assert all(r["license"] == LIC_AGPL3 for r in udt_dtc_rows)
    assert {r["brand"] for r in udt_dtc_rows} == {"gaz", "honda", "kawasaki", "ru", "generic", "vag"}
    sample_udt = next(
        r for r in udt_dtc_rows if r["brand"] == "honda" and r["code"] == "1-1"
    )
    sample_udt_extra = _json_obj(sample_udt, "extra")
    assert sample_udt_extra.get("russian")
    assert sample_udt_extra.get("english")

    hints_stats = hyundai["udt_hints"]
    assert hints_stats["rows"] == 68
    assert hints_stats["lines"] == 3310
    assert hints_stats["bytes"] == 208871
    hint_rows = [r for r in rows["manuals"] if r["kind"] == "wp23_udt_repair_hint"]
    assert len(hint_rows) == 68
    assert all(r["license"] == LIC_AGPL3 and r["brand"] == "generic" for r in hint_rows)
    o2_hint = next(r for r in hint_rows if r["identifier"] == "UDT_REPAIR_HINT:O2")
    assert "Oxygen sensor" in (o2_hint.get("title") or "")
    assert "Датчик кислорода" in (o2_hint.get("content") or "")
    assert _json_obj(o2_hint, "extra").get("severity") == "soon"
    assert len(o2_hint.get("content") or "") == o2_hint["chars"]

    # ---- 4) Toyota ------------------------------------------------------
    toyota = stats["toyota"]
    dm = toyota["betsy"]["dtc_meaning"]
    assert dm["rows"] == 71
    assert dm["explicit_entries"] == 51
    assert dm["block_entries"] == 20
    assert dm["block_base"] == "0x3010" and dm["block_range"] == "1..20"
    hybrid_rows = [r for r in rows["dtcs"] if r["scope"] == "hybrid_inf"]
    assert len(hybrid_rows) == 71
    assert all(r["brand"] == "toyota" and r["license"] == LIC_MIT for r in hybrid_rows)
    hybrid_codes = {r["code"] for r in hybrid_rows}
    assert "P0A80" in hybrid_codes and "U0293" in hybrid_codes
    assert "P0571" in hybrid_codes and "B2799" in hybrid_codes and "P3226" in hybrid_codes
    for n in range(11, 25):
        assert f"P30{n}" in hybrid_codes, f"missing block code P30{n}"
    assert len(hybrid_codes) == 71
    h80 = next(r for r in hybrid_rows if r["code"] == "P0A80")
    assert h80["title"].startswith("The car has decided the high-voltage battery")
    h80_extra = _json_obj(h80, "extra")
    assert h80_extra["generated_block"] is False
    assert h80_extra["severity"] == "SERIOUS"
    assert h80_extra["severity_advice"]
    block31 = next(r for r in hybrid_rows if r["code"] == "P3011")
    assert "block 1" in block31["title"]
    assert _json_obj(block31, "extra")["generated_block"] is True

    proto = toyota["betsy"]["protocol_md"]
    assert proto["rows"] == 1 and proto["chars"] == 43188
    proto_rows = [r for r in rows["manuals"] if r["kind"] == "protocol_doc"]
    assert len(proto_rows) == 1
    assert proto_rows[0]["brand"] == "toyota" and proto_rows[0]["license"] == LIC_MIT
    assert proto_rows[0]["content"].startswith("# BETSY protocol notes")
    assert "ELM327" in proto_rows[0]["content"]

    gen = toyota["betsy"]["generic_dtc"]
    assert gen["rows"] == 9415
    assert gen["lines"] == 9419 and gen["comments"] == 4
    gen_rows = [r for r in rows["dtcs"] if r["scope"] == "betsy_generic_obd"]
    assert len(gen_rows) == 9415
    assert all(r["brand"] == "generic" and r["license"] == LIC_MIT for r in gen_rows)
    assert {r["code"] for r in gen_rows} >= {"B0001", "P0001", "U3576"}
    b0001 = next(r for r in gen_rows if r["code"] == "B0001")
    assert b0001["title"] == "Driver Frontal Stage 1 Deployment Control"

    vec = toyota["betsy"]["nhw20_vectors"]
    assert vec["vectors"] == 136
    assert f"data/{T}/BETSY/app/src/test/resources/nhw20_temperature_vectors.json" in batch.sources

    tss2 = toyota["tss2"]
    assert tss2["rows"] == 26 and tss2["unique_ids"] == 26
    tss2_rows = [r for r in rows["can_messages"] if r["scope"] == "toyota_tss2_radar"]
    assert len(tss2_rows) == 26
    assert all(r["brand"] == "toyota" and r["license"] == LIC_MIT for r in tss2_rows)
    tss2_ids = {r["identifier"] for r in tss2_rows}
    assert {"123", "128", "160", "161", "180", "19F", "210", "22F", "240", "343", "440", "441", "4CB"} <= tss2_ids
    status_row = next(r for r in tss2_rows if r["identifier"] == "123")
    assert "Radar status" in (status_row.get("name") or "")
    assert any(
        _json_obj(r, "extra").get("range_boundary_only")
        for r in tss2_rows
        if r["identifier"] in ("1A0", "230")
    )

    mazda = toyota["mazda"]
    assert mazda["hscan"]["messages"] == 148 and mazda["hscan"]["signals"] == 145
    assert mazda["mscan"]["messages"] == 35 and mazda["mscan"]["signals"] == 10
    mazda_can = [r for r in rows["can_messages"] if r["brand"] == "mazda"]
    assert len(mazda_can) == 183
    assert all(r["license"] == LIC_CC_BY_4 for r in mazda_can)
    mazda_sig_total = 0
    for r in mazda_can:
        fields = json.loads(r["fields_json"]) if isinstance(r["fields_json"], str) else r["fields_json"]
        mazda_sig_total += len(fields)
    assert mazda_sig_total == 155
    mux_sig = next(
        f
        for r in mazda_can
        if r["scope"] == "mx5nd_6thgen_hscan"
        for f in (json.loads(r["fields_json"]) if isinstance(r["fields_json"], str) else r["fields_json"])
        if f["name"] == "C000_TOTAL_TIME"
    )
    assert mux_sig.get("multiplexer") == "m49152M"
    assert mux_sig.get("multiplexer_value") == 49152
    hyphen_msg = next(
        r for r in mazda_can if r["scope"] == "mx5nd_6thgen_hscan" and r["name"] == "HS_PCM_w_i-ELOOP"
    )
    assert hyphen_msg["identifier"] == "20A"

    mazda_csv = mazda["uds_csv"]
    assert mazda_csv["rows"] == 51
    mazda_pid_rows = [r for r in rows["dids_pids"] if r["scope"] == "mazda3_uds_pids"]
    assert len(mazda_pid_rows) == 51
    assert all(r["brand"] == "mazda" and r["license"] == LIC_UNLIC_GIST for r in mazda_pid_rows)
    boost = next(r for r in mazda_pid_rows if r["name"] == "Boost Pressure")
    assert "22F470" in boost["identifier"] and boost["header"] == "7E0"
    assert boost["formula"] == "((D*256+E)/32-[33])/100"

    # ---- 5) Honda -------------------------------------------------------
    honda = stats["honda"]
    fl5 = honda["fl5"]
    assert fl5["rows"] == 111
    fl5_rows = [r for r in rows["dids_pids"] if r["scope"] == "civic_fl5_signals"]
    assert len(fl5_rows) == 111
    assert all(r["brand"] == "honda" and r["license"] == LIC_CC_BY_SA_4 for r in fl5_rows)
    assert len({r["identifier"] for r in fl5_rows}) == 111
    assert fl5["json_metadata"]["counts"]["signals"] == 111
    assert fl5["json_metadata"]["signals_list_len"] == 111
    assert fl5["default_json_metadata"]["commands"] == 21
    assert f"data/{HO}/fl5-can-signals/data/signals.json" in batch.sources
    assert f"data/{HO}/fl5-can-signals/signalsets/v3/default.json" in batch.sources
    rpm = next(r for r in fl5_rows if r["identifier"].startswith("0x2610:ENGINE_RPM:"))
    assert rpm["header"] == "0x10" and rpm["name"] == "Engine RPM"
    assert rpm["unit"] == "rpm" and rpm["formula"] == "raw * 0.25 + (0) [16-bit big]"
    dup_speed = [
        r
        for r in fl5_rows
        if _json_obj(r, "extra").get("signal_key") == "VEHICLE_SPEED_COPY"
    ]
    assert len(dup_speed) == 2, f"duplicate-name FL5 rows collapsed: {len(dup_speed)}"
    assert all("raw" in _json_obj(r, "extra") for r in fl5_rows)

    acc = honda["accord_dbc"]
    assert [x["messages"] for x in acc] == [6, 10]
    assert [x["signals"] for x in acc] == [66, 130]
    acc_can = [r for r in rows["can_messages"] if r["license"] == LIC_UNLIC_GH and r["brand"] == "honda"]
    assert len(acc_can) == 16
    assert {r["scope"] for r in acc_can} == {"accord_2003_research", "accord_2007_research"}
    acc_sig_total = sum(
        len(json.loads(r["fields_json"]) if isinstance(r["fields_json"], str) else r["fields_json"])
        for r in acc_can
    )
    assert acc_sig_total == 196
    assert all("no-license" in _json_obj(r, "extra").get("license_note", "") for r in acc_can)

    # ---- DBC aggregate sanity ------------------------------------------
    dbc_stats = [
        rising["jaecoo_dbc"],
        *rising["mg_charger_dbc"],
        *rising["byd_dbc"],
        hyundai["egmpdbc"],
        toyota["mazda"]["hscan"],
        toyota["mazda"]["mscan"],
        *honda["accord_dbc"],
    ]
    assert sum(x["messages"] for x in dbc_stats) == 280
    assert sum(x["signals"] for x in dbc_stats) == 561
    assert len(rows["can_messages"]) == 306  # 280 DBC + 26 TSS2

    print(
        "wp23_asian_rising detail: "
        + json.dumps(
            {
                "table_counts": counts,
                "sources": len(batch.sources),
                "gds4all": {
                    "systemtree_files": gds["systemtree_processed"],
                    "actuation_rows": len(act_rows),
                    "actuation_total_nodes": gds["actuationtestnode_total"],
                    "actuation_skipped_no_request": gds["actuationtestnode_skipped_no_request"],
                    "actuation_by_brand": gds["actuation_by_brand"],
                    "addfunction_rows": len(add_rows),
                    "addfunction_unique_pairs": gds["addfunction_unique_pairs"],
                    "addfunction_by_brand": gds["addfunction_by_brand"],
                    "function_declared_total": gds["function_declared_total"],
                    "files_by_brand": gds["files_by_brand"],
                },
                "mg_csv": {
                    "rows": mg["total_rows"],
                    "per_file": {
                        spec[2]: mg["files"][spec[0]]["rows_emitted"]
                        for spec in MG_CSV_SPECS
                    },
                    "doc_claim_total": 387,
                },
                "dbc_messages": sum(x["messages"] for x in dbc_stats),
                "dbc_signals": sum(x["signals"] for x in dbc_stats),
                "tss2_ids": tss2["rows"],
                "udt_scan_addresses": scan_stats["unique_addresses"],
                "udt_dtc_rows": udt_dtcs["total_rows"],
                "udt_hints": hints_stats["rows"],
                "betsy_hybrid_dtcs": dm["rows"],
                "betsy_generic_dtcs": gen["rows"],
                "mazda_can": len(mazda_can),
                "fl5_signals": len(fl5_rows),
                "accord_can": len(acc_can),
            },
            ensure_ascii=False,
            separators=(",", ":"),
        )
    )


def _main(argv: list[str] | None = None) -> int:
    args = list(sys.argv[1:] if argv is None else argv)
    data_root = None
    if "--data-root" in args:
        i = args.index("--data-root")
        if i + 1 >= len(args):
            print("--data-root requires a path", file=sys.stderr)
            return 2
        data_root = args[i + 1]
    if "--selftest" in args:
        return selftest_cli(ingest, MODULE, _selftest_checks)
    if "--json" in args:
        batch = ingest(data_root)
        print(
            json.dumps(
                batch.to_dict(),
                ensure_ascii=False,
                separators=(",", ":"),
            )
        )
        return 0
    print(
        f"usage: {Path(__file__).name} --selftest | --json [--data-root PATH]",
        file=sys.stderr,
    )
    return 2


if __name__ == "__main__":
    raise SystemExit(_main())
