#!/usr/bin/env python3
"""WP18-B ingestor for Honda (HDS hondascan.db) and Hyundai/Kia (GDS4ALL + deep hunt).

Exposes ``ingest(data_root: Path | str | None = None) -> NormalizedBatch`` using
the shared ``tools/ingestors/common.py`` contract.  Standard library only.

Read-only guarantees:
* ``hondascan.db`` is opened with SQLite URI ``mode=ro`` only.
* No upstream ``data/`` bytes are written or modified.
* No network access is performed.
* Safety: GDS4ALL ``actuationtestnode`` payloads are NEVER copied (only a count
  is recorded in ``batch.stats``); no executable/write/control request bytes are
  imported.
"""

from __future__ import annotations

import csv
import io
import json
import re
import sqlite3
import sys
import time
from collections import Counter, defaultdict
from pathlib import Path
from xml.etree import ElementTree as ET

try:  # package import
    from .common import (
        NormalizedBatch,
        ROOT,
        resolve_data_root,
        selftest_cli,
        json_compact,
    )
except ImportError:  # direct script execution: python3 tools/ingestors/honda_hkmc.py
    from common import (
        NormalizedBatch,
        ROOT,
        resolve_data_root,
        selftest_cli,
        json_compact,
    )

MODULE = "honda_hkmc"
CONF = "imported_unverified"
LIC_GPL3 = "GPL-3.0"
LIC_MIT = "MIT"
LIC_UNSPEC = "unspecified"
LIC_CC_BY_SA = "CC-BY-SA-4.0"


def _src(data_root: Path, path: Path) -> str:
    """Return a logical repo-relative ``data/...`` key without resolving symlinks."""
    try:
        rel = Path(path).relative_to(data_root)
        return "data/" + rel.as_posix()
    except Exception:
        pass
    p = Path(path)
    if not p.is_absolute():
        text = p.as_posix().lstrip("./")
        return text if text.startswith("data/") else "data/" + text
    # Fall back to a best-effort relative-to-ROOT view.
    try:
        return p.relative_to(ROOT).as_posix()
    except Exception:
        return p.as_posix()


def _hex_id(value: object) -> str | None:
    if value is None:
        return None
    s = str(value).strip()
    if not s:
        return None
    try:
        return f"0x{int(s, 0):X}"
    except Exception:
        return s


def _make_extra(**kwargs) -> dict:
    return {k: v for k, v in kwargs.items() if v is not None}


# ---------------------------------------------------------------------------
# Honda: hondascan.db (GPL-3.0, HDS 3.105.12 decoded tables)
# ---------------------------------------------------------------------------


def _ingest_honda(batch: NormalizedBatch, data_root: Path) -> None:
    db_path = (
        data_root
        / "honda/wp18_deep_hunt/HondaDiagnosticSuite/hondascan/data/hondascan.db"
    )
    src = _src(data_root, db_path)
    if not db_path.is_file():
        batch.add_quarantine(src, "missing hondascan.db")
        batch.stats["honda_db_found"] = False
        return

    batch.add_source(
        src,
        kind="honda_hds_sqlite",
        title="HondaDiagnosticSuite hondascan.db (HDS 3.105.12 decoded tables, hds-xref)",
        license=LIC_GPL3,
        confidence=CONF,
        notes="GPL-3.0 repo LICENSE; plaintext SQLite read via URI mode=ro; upstream bytes untouched",
        records=0,
    )
    conn = sqlite3.connect(f"file:{db_path.resolve()}?mode=ro", uri=True)
    conn.row_factory = sqlite3.Row
    honda_rows = 0
    stats = batch.stats
    stats["honda_db_found"] = True
    try:
        meta = {}
        try:
            for r in conn.execute("SELECT key, value FROM meta"):
                meta[str(r["key"])] = r["value"]
            stats["honda_hds_meta_source"] = meta.get("source")
        except sqlite3.Error:
            pass

        # -- systems (182) -> ecus kind honda_system -------------------------
        system_rows = []
        for r in conn.execute("SELECT name, display, family, props, type FROM systems ORDER BY name"):
            name = (r["name"] or "").strip() or "UNKNOWN"
            props_raw = (r["props"] or "").strip()
            props_val = props_raw
            if props_raw:
                try:
                    props_val = json.loads(props_raw)
                except Exception:
                    props_val = props_raw
            system_rows.append(
                {
                    "kind": "honda_system",
                    "identifier": name,
                    "name": (r["display"] or name).strip(),
                    "brand": "honda",
                    "scope": "hds",
                    "platform": (r["family"] or "").strip() or None,
                    "protocol": (str(props_val.get("PROTOCOL_TYPE")) if isinstance(props_val, dict) and props_val.get("PROTOCOL_TYPE") is not None else None),
                    "aliases": [name],
                    "extra": _make_extra(
                        system=name,
                        display=(r["display"] or "").strip() or None,
                        family=(r["family"] or "").strip() or None,
                        honda_type=(r["type"] or "").strip() or None,
                        props=props_val,
                    ),
                }
            )
        batch.add_rows("ecus", system_rows, source=src, license=LIC_GPL3, confidence=CONF)
        honda_rows += len(system_rows)
        stats["honda_system_rows"] = len(system_rows)

        # -- can_addresses (118) -> ecus kind honda_can_address --------------
        addr_rows = []
        addr_seen: Counter = Counter()
        for r in conn.execute("SELECT rowid, address, system_type, rule, db_system_hint FROM can_addresses ORDER BY rowid"):
            address = r["address"]
            if isinstance(address, int):
                addr_hex = f"0x{address:02X}"
            else:
                addr_hex = str(address)
            stype = (r["system_type"] or "").strip() or "unknown"
            key = (stype, addr_hex)
            n = addr_seen[key]
            addr_seen[key] += 1
            ident = addr_hex if n == 0 else f"{addr_hex}~{n + 1}"
            addr_rows.append(
                {
                    "kind": "honda_can_address",
                    "identifier": ident,
                    "name": f"{stype} CAN address {addr_hex}",
                    "brand": "honda",
                    "scope": stype,
                    "tx_id": addr_hex,
                    "description": (r["rule"] or "").strip() or None,
                    "aliases": [stype, addr_hex],
                    "extra": _make_extra(
                        address=address,
                        address_hex=addr_hex,
                        system_type=stype,
                        rule=(r["rule"] or "").strip() or None,
                        db_system_hint=(r["db_system_hint"] or "").strip() or None,
                        rowid=r["rowid"],
                        duplicate_index=n,
                    ),
                }
            )
        batch.add_rows("ecus", addr_rows, source=src, license=LIC_GPL3, confidence=CONF)
        honda_rows += len(addr_rows)
        stats["honda_can_address_rows"] = len(addr_rows)

        # -- dtc (36,000) -> dtcs --------------------------------------------
        dtc_rows = []
        seen_dtc: set[tuple[str, str]] = set()
        cur = conn.execute(
            "SELECT rowid, system, sae, subcode, honda_code, description, help_key, temporary, priority FROM dtc ORDER BY rowid"
        )
        for r in cur:
            system = (r["system"] or "").strip() or "UNKNOWN"
            sae = (r["sae"] or "").strip()
            sub_raw = r["subcode"]
            try:
                sub = int(sub_raw) if sub_raw is not None else 0
            except Exception:
                sub = 0
            honda_code = (r["honda_code"] or "").strip()
            desc = (r["description"] or "").strip()
            if sae:
                if len(sae) == 1:
                    base_code = f"{sae}{sub:04d}" if sub else sae
                else:
                    base_code = f"{sae}-{sub}" if sub else sae
            else:
                base_code = honda_code
            if not base_code:
                base_code = honda_code or f"ROW{r['rowid']}"
            code = base_code
            if (system, code) in seen_dtc:
                alt = f"{base_code}/{honda_code}" if honda_code and honda_code not in base_code else base_code
                code = alt
                if (system, code) in seen_dtc:
                    n = 2
                    while (system, f"{alt}~{n}") in seen_dtc:
                        n += 1
                    code = f"{alt}~{n}"
            seen_dtc.add((system, code))
            aliases = []
            for a in (honda_code, base_code):
                if a and a != code and a not in aliases:
                    aliases.append(a)
            dtc_rows.append(
                {
                    "code": code,
                    "brand": "honda",
                    "scope": system,
                    "title": desc or code,
                    "description": desc or None,
                    "system": system,
                    "category": "Honda DTC",
                    "aliases": aliases,
                    "extra": _make_extra(
                        system=system,
                        sae=sae or None,
                        subcode=sub,
                        honda_code=honda_code or None,
                        base_code=base_code,
                        help_key=(r["help_key"] or "").strip() or None,
                        priority=r["priority"],
                        temporary=r["temporary"],
                        rowid=r["rowid"],
                    ),
                }
            )
        batch.add_rows("dtcs", dtc_rows, source=src, license=LIC_GPL3, confidence=CONF)
        honda_rows += len(dtc_rows)
        stats["honda_dtc_rows"] = len(dtc_rows)

        # -- units / converters / coefficients / map / states -----------------
        unit_by_id: dict[int, str] = {}
        for r in conn.execute("SELECT id, name FROM units"):
            uid = r["id"]
            uname = (r["name"] or "").strip()
            if isinstance(uid, int):
                unit_by_id[uid] = uname

        conv_base: dict[int, dict] = {}
        for r in conn.execute("SELECT id, equation, name, out_unit FROM converters ORDER BY id"):
            cid = r["id"]
            conv_base[cid] = {
                "id": cid,
                "equation": r["equation"],
                "name": (r["name"] or "").strip(),
                "out_unit": r["out_unit"],
                "out_unit_name": unit_by_id.get(r["out_unit"], str(r["out_unit"]) if r["out_unit"] is not None else None),
                "coefficients": [],
                "map": [],
                "states": [],
            }
        for r in conn.execute("SELECT converter, idx, value FROM converter_coefficients ORDER BY converter, idx"):
            info = conv_base.get(r["converter"])
            if info is not None:
                info["coefficients"].append([r["idx"], r["value"]])
        for r in conn.execute("SELECT converter, idx, x, y FROM converter_map ORDER BY converter, idx"):
            info = conv_base.get(r["converter"])
            if info is not None:
                info["map"].append([r["idx"], r["x"], r["y"]])
        for r in conn.execute("SELECT converter, idx, low, high, text, led FROM converter_states ORDER BY converter, idx"):
            info = conv_base.get(r["converter"])
            if info is not None:
                info["states"].append([r["idx"], r["low"], r["high"], r["text"], r["led"]])

        converter_rows = []
        for cid in sorted(conv_base):
            c = conv_base[cid]
            out_unit = c["out_unit_name"]
            eq_raw = c.get("equation")
            equation = str(eq_raw).strip() if eq_raw not in (None, "") else ""
            formula = equation or c["name"] or None
            if formula is None:
                # synthesize from coefficients/map when equation is absent
                if c["coefficients"]:
                    formula = "coeffs:" + ",".join(f"{k}={v}" for k, v in c["coefficients"][:8])
                elif c["map"]:
                    formula = "map:" + ",".join(f"{x}->{y}" for _, x, y in c["map"][:8])
                elif c["states"]:
                    formula = "states:" + ",".join(f"{lo}..{hi}={txt}" for _, lo, hi, txt, _ in c["states"][:8])
            description = f"equation={c['equation']}; name={c['name']}; out_unit={out_unit}; coeffs={len(c['coefficients'])}; map={len(c['map'])}; states={len(c['states'])}"
            converter_rows.append(
                {
                    "kind": "honda_converter",
                    "identifier": str(cid),
                    "name": c["name"] or f"Converter {cid}",
                    "description": description,
                    "brand": "honda",
                    "scope": "hds",
                    "formula": formula,
                    "unit": out_unit if out_unit and out_unit != "<no units>" else None,
                    "aliases": [],
                    "extra": _make_extra(
                        converter_id=cid,
                        equation=c["equation"],
                        name=c["name"] or None,
                        out_unit_id=c["out_unit"],
                        out_unit=out_unit,
                        coefficients=c["coefficients"],
                        map=c["map"],
                        states=c["states"],
                    ),
                }
            )
        batch.add_rows("dids_pids", converter_rows, source=src, license=LIC_GPL3, confidence=CONF)
        honda_rows += len(converter_rows)
        stats["honda_converter_rows"] = len(converter_rows)

        # -- can_packets / can_signal_parts (25,833) -> dids_pids ------------
        packet_by_key: dict[tuple[str, int | None], dict] = {}
        for r in conn.execute("SELECT system, did, size, kind FROM can_packets"):
            system = (r["system"] or "").strip()
            packet_by_key[(system, r["did"])] = {
                "size": r["size"],
                "kind": r["kind"],
            }

        signal_rows = []
        seen_sig: set[tuple[str, str]] = set()
        cur = conn.execute(
            "SELECT rowid, system, did, signal, symbol, description, unit, part, offset, mask, converters FROM can_signal_parts ORDER BY rowid"
        )
        for r in cur:
            system = (r["system"] or "").strip() or "UNKNOWN"
            did = r["did"]
            signal_id = r["signal"]
            symbol = (r["symbol"] or "").strip() or "UNK"
            desc = (r["description"] or "").strip()
            part = r["part"]
            offset = r["offset"]
            mask = r["mask"]
            conv_raw = (r["converters"] or "").strip()
            conv_ids = [int(x) for x in re.findall(r"\d+", conv_raw)]
            conv_names = []
            conv_formulas = []
            first_conv_unit = None
            for cid in conv_ids:
                ci = conv_base.get(cid)
                if ci:
                    nm = ci["name"] or f"converter {cid}"
                    conv_names.append(nm)
                    eq_raw = ci.get("equation")
                    eq = str(eq_raw).strip() if eq_raw not in (None, "") else ""
                    if eq:
                        conv_formulas.append(eq)
                    elif ci["coefficients"]:
                        conv_formulas.append(
                            nm + ":coeffs:" + ",".join(f"{k}={v}" for k, v in ci["coefficients"][:8])
                        )
                    elif ci["map"]:
                        conv_formulas.append(
                            nm + ":map:" + ",".join(f"{x}->{y}" for _, x, y in ci["map"][:8])
                        )
                    elif ci["states"]:
                        conv_formulas.append(nm + ":states")
                    else:
                        conv_formulas.append(nm)
                    if first_conv_unit is None:
                        ou = ci.get("out_unit_name")
                        if ou and ou not in ("<no units>", "-1"):
                            first_conv_unit = ou
                else:
                    conv_names.append(f"converter {cid}")
                    conv_formulas.append(f"converter {cid}")
            formula = " ; ".join(dict.fromkeys(conv_formulas)) if conv_formulas else None
            if formula is None:
                # Fall back to offset/mask arithmetic when no converter exists.
                if offset not in (None, 0, "0") or mask not in (None, "", "0", 0):
                    formula = f"raw(offset={offset},mask={mask})"

            raw_unit = (r["unit"] or "").strip()
            unit_val = raw_unit
            if unit_val.isdigit() and int(unit_val) in unit_by_id:
                unit_val = unit_by_id[int(unit_val)]
            if not unit_val or unit_val in ("-1", "<no units>"):
                unit_val = first_conv_unit

            base_ident = symbol
            if (system, base_ident) in seen_sig:
                base_ident = f"{symbol}@{did}:{part}:{signal_id}"
                if (system, base_ident) in seen_sig:
                    n = 2
                    while (system, f"{base_ident}~{n}") in seen_sig:
                        n += 1
                    base_ident = f"{base_ident}~{n}"
            seen_sig.add((system, base_ident))

            packet = packet_by_key.get((system, did), {})
            did_hex = f"0x{int(did):04X}" if isinstance(did, int) else (str(did) if did is not None else None)
            aliases = [symbol] if symbol and symbol != base_ident else []
            if desc and desc != symbol and desc not in aliases and len(desc) <= 80:
                aliases.append(desc)
            signal_rows.append(
                {
                    "kind": "honda_can_signal",
                    "identifier": base_ident,
                    "name": desc or symbol,
                    "description": desc or symbol,
                    "brand": "honda",
                    "scope": system,
                    "header": did_hex,
                    "ecu": system,
                    "unit": unit_val,
                    "formula": formula,
                    "aliases": aliases,
                    "extra": _make_extra(
                        system=system,
                        did=did,
                        did_hex=did_hex,
                        signal=signal_id,
                        symbol=symbol,
                        part=part,
                        offset=offset,
                        mask=mask,
                        unit_raw=raw_unit or None,
                        converters_raw=conv_raw or None,
                        converter_ids=conv_ids,
                        converter_names=conv_names or None,
                        packet_size=packet.get("size"),
                        packet_kind=packet.get("kind"),
                        rowid=r["rowid"],
                    ),
                }
            )
        batch.add_rows("dids_pids", signal_rows, source=src, license=LIC_GPL3, confidence=CONF)
        honda_rows += len(signal_rows)
        stats["honda_can_signal_rows"] = len(signal_rows)

        # -- ecus (16,031 ID patterns) -> ecus kind honda_ecu_pattern --------
        ecu_rows = []
        seen_ecu: set[tuple[str, str]] = set()
        for r in conn.execute("SELECT rowid, system, id_pattern, name FROM ecus ORDER BY rowid"):
            system = (r["system"] or "").strip() or "UNKNOWN"
            pattern = (r["id_pattern"] or "").strip() or f"row{r['rowid']}"
            ident = pattern
            if (system, ident) in seen_ecu:
                n = 2
                while (system, f"{ident}~{n}") in seen_ecu:
                    n += 1
                ident = f"{ident}~{n}"
            seen_ecu.add((system, ident))
            ename = (r["name"] or "").strip()
            aliases = [ename] if ename and ename != ident else []
            ecu_rows.append(
                {
                    "kind": "honda_ecu_pattern",
                    "identifier": ident,
                    "name": ename or pattern,
                    "brand": "honda",
                    "scope": system,
                    "vehicle": system,
                    "aliases": aliases,
                    "extra": _make_extra(
                        system=system,
                        id_pattern=pattern,
                        raw_name=ename or None,
                        rowid=r["rowid"],
                    ),
                }
            )
        batch.add_rows("ecus", ecu_rows, source=src, license=LIC_GPL3, confidence=CONF)
        honda_rows += len(ecu_rows)
        stats["honda_ecu_pattern_rows"] = len(ecu_rows)

        # -- help + signal_help -> manuals (searchable reference text) -------
        help_rows = []
        for r in conn.execute("SELECT key, text FROM help"):
            key = (r["key"] or "").strip()
            if not key:
                continue
            text = r["text"] or ""
            help_rows.append(
                {
                    "kind": "honda_help",
                    "identifier": key,
                    "title": key,
                    "path": src,
                    "chars": len(text),
                    "content": text,
                    "brand": "honda",
                    "scope": "hds",
                    "keywords": {"table": "help"},
                    "extra": {"table": "help", "hds_source": meta.get("source")},
                }
            )
        batch.add_rows("manuals", help_rows, source=src, license=LIC_GPL3, confidence=CONF)
        honda_rows += len(help_rows)
        stats["honda_help_rows"] = len(help_rows)

        sig_help_rows = []
        for r in conn.execute("SELECT key, body, stopped FROM signal_help"):
            key = (r["key"] or "").strip()
            if not key:
                continue
            body = r["body"] or ""
            sig_help_rows.append(
                {
                    "kind": "honda_signal_help",
                    "identifier": key,
                    "title": key,
                    "path": src,
                    "chars": len(body),
                    "content": body,
                    "brand": "honda",
                    "scope": "hds",
                    "keywords": {"table": "signal_help"},
                    "extra": {"table": "signal_help", "stopped": r["stopped"]},
                }
            )
        batch.add_rows("manuals", sig_help_rows, source=src, license=LIC_GPL3, confidence=CONF)
        honda_rows += len(sig_help_rows)
        stats["honda_signal_help_rows"] = len(sig_help_rows)

        # record counts for source registry
        batch.add_source(
            src,
            kind="honda_hds_sqlite",
            title="HondaDiagnosticSuite hondascan.db (HDS 3.105.12 decoded tables, hds-xref)",
            license=LIC_GPL3,
            confidence=CONF,
            records=honda_rows,
        )
        stats["honda_total_rows"] = honda_rows
        stats["hondascan_sha256_expected"] = "a50f4e3265bfecf016421455d046d74bf5cd93bfe2ba8a978c70683e2b1d05eb"
    finally:
        conn.close()


# ---------------------------------------------------------------------------
# GDS4ALL XML parser helpers
# ---------------------------------------------------------------------------


def _prepare_prefixes(codes: set[str]) -> tuple[str, ...]:
    return tuple(sorted({c.strip().upper() for c in codes if c and len(c.strip()) >= 3}, key=len, reverse=True))


def _infer_xml_brand(stem: str, hme_prefixes: tuple[str, ...], kme_prefixes: tuple[str, ...]) -> str:
    s = re.sub(r"\s*\(copy\)\s*$", "", stem, flags=re.I).strip().upper()
    mh = any(s.startswith(p) for p in hme_prefixes)
    mk = any(s.startswith(p) for p in kme_prefixes)
    if mk and not mh:
        return "kia"
    return "hyundai"


def _parse_systemtree_xml(
    path: Path,
    brand: str,
    dtc_agg: dict,
    live_agg: dict,
    stats: dict,
) -> dict:
    """Stream one GDS4ALL systemtree XML; never stores actuation payload bytes."""
    info = {
        "root_tag": None,
        "root_attrs": {},
        "protocol": None,
        "protocols": [],
        "moduleid": None,
        "testerid": None,
        "vsschannel": None,
        "init_addresses": [],
        "dtc_items": 0,
        "currentdata_items": 0,
        "actuationtestnode_count": 0,
        "commset_count": 0,
        "helper_dtclist": 0,
        "helper_keyvalue": 0,
    }
    cur_live_idx: str | None = None
    local_dtc: set[str] = set()
    local_live: set[str] = set()
    fname = path.name

    for event, el in ET.iterparse(path, events=("start", "end")):
        if event == "start":
            tag = el.tag
            if info["root_tag"] is None:
                info["root_tag"] = tag
                info["root_attrs"] = dict(el.attrib)
            if tag == "commset":
                info["commset_count"] += 1
                proto = (el.get("protocolid") or "").strip()
                if proto:
                    if proto not in info["protocols"]:
                        info["protocols"].append(proto)
                    if info["protocol"] is None:
                        info["protocol"] = proto
                for attr in ("moduleid", "testerid", "vsschannel"):
                    val = (el.get(attr) or "").strip()
                    if val and info[attr] is None:
                        info[attr] = val
            elif tag == "initaddressvalue":
                addr = (el.get("address") or "").strip()
                if addr and addr not in info["init_addresses"] and len(info["init_addresses"]) < 32:
                    info["init_addresses"].append(addr)
            elif tag == "dtcitemtree":
                info["dtc_items"] += 1
                idx = (el.get("index") or "").strip()
                comm = (el.get("commcode") or "").strip()
                mask = (el.get("maskingvalue") or "").strip()
                hdr = (el.get("header") or "").strip()
                if not idx:
                    stats["gds4all_dtcitemtree_empty_index"] = stats.get("gds4all_dtcitemtree_empty_index", 0) + 1
                else:
                    rec = dtc_agg.get(idx)
                    if rec is None:
                        rec = {
                            "occurrences": 0,
                            "files": 0,
                            "brands": set(),
                            "commcodes": set(),
                            "maskingvalues": set(),
                            "headers": set(),
                            "files_sample": [],
                        }
                        dtc_agg[idx] = rec
                    rec["occurrences"] += 1
                    if comm:
                        rec["commcodes"].add(comm)
                    if mask:
                        rec["maskingvalues"].add(mask)
                    if hdr:
                        rec["headers"].add(hdr)
                    if idx not in local_dtc:
                        local_dtc.add(idx)
                        rec["files"] += 1
                        rec["brands"].add(brand)
                        if len(rec["files_sample"]) < 3:
                            rec["files_sample"].append(fname)
            elif tag == "currentdatanode":
                info["currentdata_items"] += 1
                idx = (el.get("index") or "").strip()
                cur_live_idx = idx or None
                if not idx:
                    stats["gds4all_currentdata_empty_index"] = stats.get("gds4all_currentdata_empty_index", 0) + 1
                else:
                    req = (el.get("requestcode") or "").strip()
                    temp_key = f"{idx}|{req}"
                    cur_live_idx = temp_key
                    rec = live_agg.get(temp_key)
                    if rec is None:
                        rec = {
                            "index": idx,
                            "requestcode": req,
                            "key": temp_key,
                            "occurrences": 0,
                            "files": 0,
                            "brands": set(),
                            "attrs": dict(el.attrib),
                            "convrule": None,
                            "protocols": set(),
                            "requestcodes": set(),
                            "responses": set(),
                            "units": set(),
                            "files_sample": [],
                        }
                        live_agg[temp_key] = rec
                    rec["occurrences"] += 1
                    if req:
                        rec["requestcodes"].add(req)
                    resp = (el.get("response") or "").strip()
                    if resp:
                        rec["responses"].add(resp)
                    unit = (el.get("unit") or "").strip()
                    if unit:
                        rec["units"].add(unit)
                    if info["protocol"]:
                        rec["protocols"].add(info["protocol"])
                    local_key = temp_key
                    if local_key not in local_live:
                        local_live.add(local_key)
                        rec["files"] += 1
                        rec["brands"].add(brand)
                        if len(rec["files_sample"]) < 3:
                            rec["files_sample"].append(fname)
            elif tag == "convrule":
                if cur_live_idx is not None:
                    rec = live_agg.get(cur_live_idx)
                    if rec is not None and rec.get("convrule") is None:
                        rec["convrule"] = dict(el.attrib)
                        # Re-key on (index, requestcode, convrule) so parameter
                        # variants sharing an index are never overwritten.
                        sig = "&".join(f"{k}={rec['convrule'][k]}" for k in sorted(rec["convrule"]))
                        full_key = f"{rec['index']}|{rec['requestcode']}|{sig}"
                        if full_key != cur_live_idx:
                            live_agg.pop(cur_live_idx, None)
                            existing = live_agg.get(full_key)
                            if existing is None:
                                rec["key"] = full_key
                                live_agg[full_key] = rec
                            else:
                                existing["occurrences"] += rec["occurrences"]
                                existing["files"] += rec["files"]
                                existing["brands"].update(rec["brands"])
                                existing["protocols"].update(rec["protocols"])
                                existing["requestcodes"].update(rec["requestcodes"])
                                existing["responses"].update(rec["responses"])
                                existing["units"].update(rec["units"])
                                for sfile in rec["files_sample"]:
                                    if len(existing["files_sample"]) < 3 and sfile not in existing["files_sample"]:
                                        existing["files_sample"].append(sfile)
                            cur_live_idx = full_key
            elif tag == "actuationtestnode":
                # Safety: only count metadata nodes; never read/store request/response bytes.
                info["actuationtestnode_count"] += 1
            elif tag == "dtclist":
                info["helper_dtclist"] += 1
            elif tag == "keyvalue":
                info["helper_keyvalue"] += 1
        else:
            if el.tag == "currentdatanode":
                cur_live_idx = None
            el.clear()
    return info


def _ingest_gds4all(batch: NormalizedBatch, data_root: Path) -> None:
    gds_root = data_root / "hyundai/gds4all"
    xef_dir = gds_root / "decrypted_xef"
    src = _src(data_root, xef_dir)
    stats = batch.stats
    if not xef_dir.is_dir():
        batch.add_quarantine(src, "missing gds4all decrypted_xef directory")
        stats["gds4all_found"] = False
        return
    stats["gds4all_found"] = True
    batch.add_source(
        src,
        kind="gds4all_xml",
        title="OpenGK-org/gds4all decrypted_xef XML definitions (GDS4ALL)",
        license=LIC_UNSPEC,
        confidence=CONF,
        notes="unlicensed public community repo (no license specified); read-only XML/LUT corpus",
        records=0,
    )

    # -- vehiclesdata_HME/KME: 47 Hyundai + 33 Kia = 80 models -> ecus -------
    hme_codes: set[str] = set()
    kme_codes: set[str] = set()
    vehicle_rows = []
    veh_seen: set[tuple[str, str]] = set()
    for fname, brand in (("vehiclesdata_HME.xml", "hyundai"), ("vehiclesdata_KME.xml", "kia")):
        p = xef_dir / fname
        if not p.is_file():
            batch.add_quarantine(_src(data_root, p), "missing vehiclesdata XML")
            continue
        try:
            vroot = ET.parse(p).getroot()
        except Exception as e:  # noqa: BLE001
            batch.add_quarantine(_src(data_root, p), f"XML parse error: {e}")
            stats["gds4all_xml_quarantined"] = stats.get("gds4all_xml_quarantined", 0) + 1
            continue
        ecodes = {(e.get("ecucode") or "").strip() for e in vroot.iter("ecuid") if (e.get("ecucode") or "").strip()}
        if brand == "hyundai":
            hme_codes = ecodes
        else:
            kme_codes = ecodes
        for m in vroot.iter("model"):
            md = (m.get("modeldesc") or "").strip() or "UNKNOWN"
            modelvins = [dict(mv.attrib) for mv in m.findall("modelvin")]
            modelcodes = sorted({(mv.get("modelcode") or "").strip() for mv in m.findall("modelvin") if (mv.get("modelcode") or "").strip()})
            years = sorted({(my.get("modelyr") or "").strip() for my in m.iter("modelyr") if (my.get("modelyr") or "").strip()})
            engines = []
            eng_seen = set()
            for eng in m.iter("engine"):
                key = ((eng.get("enginecode") or "").strip(), (eng.get("enginedesc") or "").strip())
                if key not in eng_seen:
                    eng_seen.add(key)
                    engines.append(
                        {
                            "code": key[0] or None,
                            "desc": key[1] or None,
                            "type": (eng.get("enginetype") or "").strip() or None,
                            "vin": (eng.get("enginevincode") or "").strip() or None,
                        }
                    )
            ecucodes = sorted({(e.get("ecucode") or "").strip() for e in m.iter("ecuid") if (e.get("ecucode") or "").strip()})
            sysitems = sorted({((si.get("sysitemdesc") or si.get("sysitemtype") or "").strip()) for si in m.iter("sysitem") if (si.get("sysitemdesc") or si.get("sysitemtype") or "").strip()})
            ident = md
            if (brand, ident) in veh_seen:
                n = 2
                while (brand, f"{md}~{n}") in veh_seen:
                    n += 1
                ident = f"{md}~{n}"
            veh_seen.add((brand, ident))
            aliases = []
            for a in [md] + modelcodes + [mv.get("modelsubvincode") for mv in modelvins][:6]:
                if a and a not in aliases:
                    aliases.append(a)
            eng_short = [e["desc"] or e["code"] for e in engines if e.get("desc") or e.get("code")]
            vehicle_rows.append(
                {
                    "kind": "hkmc_vehicle",
                    "identifier": ident,
                    "name": md,
                    "brand": brand,
                    "scope": "gds4all",
                    "platform": ", ".join(modelcodes[:6]) or None,
                    "engine": ", ".join(eng_short[:12]) or None,
                    "vehicle": md,
                    "aliases": aliases,
                    "extra": _make_extra(
                        file=fname,
                        model=md,
                        model_codes=modelcodes,
                        modelvins=modelvins,
                        years=years,
                        engines=engines,
                        ecucodes=ecucodes,
                        ecucode_count=len(ecucodes),
                        sysitems=sysitems,
                    ),
                }
            )
    stats["gds4all_vehicle_rows"] = len(vehicle_rows)
    stats["gds4all_hme_ecucodes"] = len(hme_codes)
    stats["gds4all_kme_ecucodes"] = len(kme_codes)

    # -- dictionaries used for descriptions/units ---------------------------
    eng_dtc_map: dict[str, str] = {}
    try:
        er = ET.parse(xef_dir / "dtc-ENG.xml").getroot()
        for d in er.iter("dtclist"):
            k = (d.get("key") or "").strip()
            v = (d.get("desc") or "").strip()
            if k and v and k not in eng_dtc_map:
                eng_dtc_map[k] = v
    except Exception as e:  # noqa: BLE001
        stats["dtc_eng_map_error"] = str(e)

    unit_map: dict[str, str] = {}
    try:
        kr = ET.parse(xef_dir / "keyvalue.xml").getroot()
        for kv in kr.iter("keyvalue"):
            if kv.get("attr") == "unit":
                k = (kv.get("key") or "").strip()
                d = (kv.get("desc") or "").strip()
                if k and d and k not in unit_map:
                    unit_map[k] = d
    except Exception as e:  # noqa: BLE001
        stats["keyvalue_unit_map_error"] = str(e)

    # -- DTCALL-ENG.xml (2,892 entries -> unique codes) ----------------------
    dtcall_by_code: dict[str, dict] = {}
    dtcall_desc: dict[str, str] = {}
    dtcall_entries = 0
    dtcall_path = xef_dir / "DTCALL-ENG.xml"
    if dtcall_path.is_file():
        try:
            dr = ET.parse(dtcall_path).getroot()
            for c in dr.iter("code"):
                code = (c.get("dtc") or "").strip()
                desc = (c.get("desc") or "").strip()
                abbr = (c.get("abbreviation") or "").strip()
                if not code:
                    continue
                dtcall_entries += 1
                ent = dtcall_by_code.setdefault(code, {"descs": [], "abbrs": set(), "count": 0})
                ent["count"] += 1
                if desc and desc not in ent["descs"]:
                    ent["descs"].append(desc)
                if abbr:
                    ent["abbrs"].add(abbr)
                if desc and code not in dtcall_desc:
                    dtcall_desc[code] = desc
        except Exception as e:  # noqa: BLE001
            batch.add_quarantine(_src(data_root, dtcall_path), f"XML parse error: {e}")
            stats["gds4all_xml_quarantined"] = stats.get("gds4all_xml_quarantined", 0) + 1
    stats["gds4all_dtcall_entries"] = dtcall_entries

    dtcall_rows = []
    for code in sorted(dtcall_by_code):
        ent = dtcall_by_code[code]
        descs = ent["descs"]
        primary = descs[0] if descs else None
        full_desc = " | ".join(descs) if len(descs) > 1 else primary
        dtcall_rows.append(
            {
                "code": code,
                "brand": "hyundai",
                "scope": "gds_dtc_eng",
                "title": primary or code,
                "description": full_desc,
                "system": "OBD-II / HKMC",
                "category": "HKMC GDS DTC English",
                "aliases": ["hyundai", "kia"],
                "extra": _make_extra(
                    abbreviation=sorted(ent["abbrs"]) or None,
                    occurrences=ent["count"],
                    variant_descriptions=descs if len(descs) > 1 else None,
                    source_file="DTCALL-ENG.xml",
                ),
            }
        )
    stats["gds4all_dtcall_rows"] = len(dtcall_rows)

    # -- DTC-CZE.xml: invalid XML character reference -> quarantine ----------
    dtc_cze = xef_dir / "DTC-CZE.xml"
    if dtc_cze.is_file():
        try:
            ET.parse(dtc_cze)
            stats["dtc_cze_quarantined"] = False
        except Exception as e:  # noqa: BLE001
            batch.add_quarantine(_src(data_root, dtc_cze), f"invalid XML character reference / parse error: {e}")
            stats["dtc_cze_quarantined"] = True
            stats["gds4all_xml_quarantined"] = stats.get("gds4all_xml_quarantined", 0) + 1

    # -- KindOfVehicles.xml: EUC-KR decode + parse -> ecus -------------------
    kind_rows = []
    kv_path = xef_dir / "KindOfVehicles.xml"
    if kv_path.is_file():
        try:
            raw = kv_path.read_bytes()
            text = None
            enc_used = None
            for enc in ("euc-kr", "cp949"):
                try:
                    text = raw.decode(enc)
                    enc_used = enc
                    break
                except Exception:
                    continue
            if text is None:
                raise ValueError("unable to decode EUC-KR/CP949")
            kr = ET.fromstring(text)
            seen_kind: set[tuple[str, str, str, str]] = set()
            for v in kr.iter("vehicle"):
                md = (v.get("modeldesc") or "").strip() or "UNKNOWN"
                yr = (v.get("modelyr") or "").strip()
                mid = (v.get("modelid") or "").strip()
                mfrcode = (v.get("mfrcode") or "").strip()
                mfrdesc = (v.get("mfrdesc") or "").strip()
                brand = "kia" if ("KIA" in mfrdesc.upper() or mfrcode.upper() == "KM") else "hyundai"
                base = f"{md}:{yr or '?'}:{mid or '?'}"
                ident = base
                n = 2
                while (brand, "gds4all", ident) in seen_kind:
                    ident = f"{base}~{n}"
                    n += 1
                seen_kind.add((brand, "gds4all", ident))
                aliases = [a for a in dict.fromkeys([md, mid, yr]) if a]
                kind_rows.append(
                    {
                        "kind": "hkmc_kind_vehicle",
                        "identifier": ident,
                        "name": md,
                        "brand": brand,
                        "scope": "gds4all",
                        "platform": mid or None,
                        "vehicle": md,
                        "aliases": aliases,
                        "extra": _make_extra(
                            file="KindOfVehicles.xml",
                            encoding=enc_used,
                            modelid=mid or None,
                            modelyr=yr or None,
                            vehsgmlid=(v.get("vehsgmlid") or "").strip() or None,
                            countrycode=(v.get("countrycode") or "").strip() or None,
                            vehtypenbr=(v.get("vehtypenbr") or "").strip() or None,
                            mfrcode=mfrcode or None,
                            mfrdesc=mfrdesc or None,
                            lpup=(v.get("lpup") or "").strip() or None,
                            provideinfo=(v.get("provideinfo") or "").strip() or None,
                        ),
                    }
                )
            stats["kind_of_vehicles_decoded"] = True
            stats["kind_of_vehicles_encoding"] = enc_used
            stats["kind_of_vehicles_rows"] = len(kind_rows)
        except Exception as e:  # noqa: BLE001
            batch.add_quarantine(_src(data_root, kv_path), f"KindOfVehicles EUC-KR decode/parse error: {e}")
            stats["kind_of_vehicles_decoded"] = False
            stats["kind_of_vehicles_rows"] = 0
    else:
        stats["kind_of_vehicles_decoded"] = False

    # -- systemtree XMLs: 2,975 parsed files --------------------------------
    hme_prefixes = _prepare_prefixes(hme_codes)
    kme_prefixes = _prepare_prefixes(kme_codes)
    special_names = {
        "vehiclesdata_HME.xml",
        "vehiclesdata_KME.xml",
        "DTCALL-ENG.xml",
        "CarNameList.xml",
        "KindOfVehicles.xml",
        "DTC-CZE.xml",
    }
    dtc_agg: dict[str, dict] = {}
    live_agg: dict[str, dict] = {}
    xml_ecu_rows = []
    processed = 0
    quarantined = 0
    act_total = 0
    dtc_items_total = 0
    cur_items_total = 0
    xml_brand_counts: Counter = Counter()
    xml_files = sorted(p for p in xef_dir.glob("*.xml") if p.is_file())
    stats["gds4all_xml_files_total"] = len(xml_files)
    for path in xml_files:
        if path.name in special_names:
            continue
        brand = _infer_xml_brand(path.stem, hme_prefixes, kme_prefixes)
        try:
            info = _parse_systemtree_xml(path, brand, dtc_agg, live_agg, stats)
            if info["root_tag"] != "systemtree":
                batch.add_quarantine(_src(data_root, path), f"unexpected XML root <{info['root_tag']}>")
                quarantined += 1
                stats["gds4all_xml_quarantined"] = stats.get("gds4all_xml_quarantined", 0) + 1
                continue
        except Exception as e:  # noqa: BLE001
            batch.add_quarantine(_src(data_root, path), f"XML parse error: {e}")
            quarantined += 1
            stats["gds4all_xml_quarantined"] = stats.get("gds4all_xml_quarantined", 0) + 1
            continue
        processed += 1
        xml_brand_counts[brand] += 1
        act_total += info["actuationtestnode_count"]
        dtc_items_total += info["dtc_items"]
        cur_items_total += info["currentdata_items"]
        stem = path.stem
        systemid = (info["root_attrs"].get("systemid") or "").strip()
        is_helper = bool(
            info["helper_dtclist"] or info["helper_keyvalue"] or info["commset_count"] == 0
        )
        aliases = []
        for a in (systemid, "kia" if brand == "hyundai" else "hyundai"):
            if a and a != stem and a not in aliases:
                aliases.append(a)
        xml_ecu_rows.append(
            {
                "kind": "hkmc_ecu",
                "identifier": stem,
                "name": systemid or stem,
                "brand": brand,
                "scope": "gds4all",
                "platform": info["protocol"],
                "protocol": info["protocol"],
                "aliases": aliases,
                "extra": _make_extra(
                    file=path.name,
                    root_tag=info["root_tag"],
                    systemid=systemid or None,
                    mmcid=(info["root_attrs"].get("mmcid") or "").strip() or None,
                    version=(info["root_attrs"].get("version") or "").strip() or None,
                    date=(info["root_attrs"].get("date") or "").strip() or None,
                    author=(info["root_attrs"].get("author") or "").strip() or None,
                    protocol=info["protocol"],
                    protocolids=info["protocols"] or None,
                    moduleid=info["moduleid"],
                    testerid=info["testerid"],
                    vsschannel=info["vsschannel"],
                    init_addresses=info["init_addresses"] or None,
                    commset_count=info["commset_count"],
                    dtcitemtree_count=info["dtc_items"],
                    currentdatanode_count=info["currentdata_items"],
                    actuationtestnode_count=info["actuationtestnode_count"],
                    helper_dtclist_count=info["helper_dtclist"],
                    helper_keyvalue_count=info["helper_keyvalue"],
                    is_helper_reference=is_helper,
                ),
            }
        )

    stats["gds4all_xml_systemtree_processed"] = processed
    stats["gds4all_xml_quarantined"] = stats.get("gds4all_xml_quarantined", 0)
    stats["gds4all_ecu_rows"] = len(xml_ecu_rows)
    stats["gds4all_xml_brand_counts"] = dict(xml_brand_counts)
    stats["gds4all_dtcitemtree_entries"] = dtc_items_total
    stats["gds4all_currentdatanode_entries"] = cur_items_total
    stats["gds4all_actuationtestnode_metadata_count"] = act_total
    stats["gds4all_actuationtestnode_payload_stored"] = False

    # -- systemtree DTCs: deduped by code (5,705 non-empty unique codes) -----
    dtc_rows = []
    dtc_brand_counts: Counter = Counter()
    for code in sorted(dtc_agg):
        rec = dtc_agg[code]
        brands = rec["brands"]
        brand = "kia" if brands == {"kia"} else "hyundai"
        dtc_brand_counts[brand] += 1
        commcodes = sorted(rec["commcodes"])
        desc = None
        desc_src = None
        if code in dtcall_desc:
            desc = dtcall_desc[code]
            desc_src = "DTCALL-ENG"
        elif code in eng_dtc_map:
            desc = eng_dtc_map[code]
            desc_src = "dtc-ENG"
        else:
            for c in commcodes:
                lookup_keys = [c, c.upper(), c.lstrip("0") or "0"]
                found = None
                for k in lookup_keys:
                    if k in eng_dtc_map:
                        found = eng_dtc_map[k]
                        break
                if found:
                    desc = found
                    desc_src = "dtc-ENG(commcode)"
                    break
        masks = sorted(rec["maskingvalues"])
        headers = sorted(rec["headers"])
        aliases = ["hyundai", "kia"]
        for a in commcodes:
            if a and a not in aliases:
                aliases.append(a)
        dtc_rows.append(
            {
                "code": code,
                "brand": brand,
                "scope": "gds4all",
                "title": desc or code,
                "description": desc,
                "system": "GDS4ALL",
                "category": "HKMC GDS DTC",
                "aliases": aliases,
                "extra": _make_extra(
                    occurrences=rec["occurrences"],
                    files=rec["files"],
                    files_sample=rec["files_sample"],
                    brands_seen=sorted(brands),
                    commcodes=commcodes or None,
                    maskingvalues=masks[:64] if masks else None,
                    maskingvalue_count=len(masks),
                    headers=headers[:64] if headers else None,
                    header_count=len(headers),
                    description_source=desc_src,
                    source_file="systemtree XMLs",
                ),
            }
        )
    stats["gds4all_dtc_rows"] = len(dtc_rows)
    stats["gds4all_dtc_unique_codes"] = len(dtc_agg)
    stats["gds4all_dtc_brand_counts"] = dict(dtc_brand_counts)
    stats["gds4all_dtc_occurrences"] = sum(v["occurrences"] for v in dtc_agg.values())

    # -- currentdatanode: deduped by non-empty index (5,715 unique) ----------
    live_rows = []
    seen_live_ids: set[str] = set()
    for agg_key in sorted(live_agg):
        rec = live_agg[agg_key]
        idx = rec["index"]
        brands = rec["brands"]
        brand = "kia" if brands == {"kia"} else "hyundai"
        attrs = rec["attrs"]
        raw_unit = attrs.get("unit")
        unit_name = None
        if raw_unit not in (None, ""):
            unit_name = unit_map.get(str(raw_unit), str(raw_unit))
        conv = rec.get("convrule")
        formula = None
        if conv:
            parts = [f"convtype={conv.get('convtype', '')}"]
            for k in ("A", "B", "C", "D", "E", "F"):
                v = conv.get(k)
                if v not in (None, ""):
                    parts.append(f"{k}={v}")
                elif k in conv:
                    parts.append(f"{k}=")
            formula = " ".join(parts)
        command = attrs.get("requestcode")
        response = attrs.get("response")
        desc_bits = [f"GDS4ALL live data node {idx}"]
        if command:
            desc_bits.append(f"command {command}")
        if response:
            desc_bits.append(f"response {response}")
        if unit_name:
            desc_bits.append(f"unit {unit_name}")
        if formula:
            desc_bits.append(f"formula {formula}")
        base_live = str(rec["key"])
        live_ident = base_live
        n_live_dup = 2
        while live_ident.upper() in seen_live_ids:
            live_ident = f"{base_live}#{n_live_dup}"
            n_live_dup += 1
        seen_live_ids.add(live_ident.upper())
        live_rows.append(
            {
                "kind": "hkmc_live_data",
                "identifier": live_ident,
                "name": f"GDS currentdata {idx}" + (f" {rec.get('requestcode') or ''}" if rec.get("convrule") else ""),
                "description": "; ".join(desc_bits),
                "brand": brand,
                "scope": "gds4all",
                "header": attrs.get("header") or None,
                "formula": formula,
                "unit": unit_name,
                "aliases": [f"currentdata:{idx}"] + ([f"requestcode:{rec.get('requestcode')}"] if rec.get("requestcode") else []),
                "extra": _make_extra(
                    occurrences=rec["occurrences"],
                    files=rec["files"],
                    files_sample=rec["files_sample"],
                    brands_seen=sorted(brands),
                    protocols=sorted(rec["protocols"]) or None,
                    command=command or None,
                    requestcodes=sorted(rec["requestcodes"]) or None,
                    response=response or None,
                    responses=sorted(rec["responses"]) or None,
                    startpos=attrs.get("startpos"),
                    realpos=attrs.get("realpos"),
                    datasize=attrs.get("datasize"),
                    datatype=attrs.get("datatype"),
                    minvalue=attrs.get("minvalue"),
                    maxvalue=attrs.get("maxvalue"),
                    floatrange=attrs.get("floatrange"),
                    compid=attrs.get("compid"),
                    freeze=attrs.get("freeze"),
                    unit_id=raw_unit,
                    unit_name=unit_name,
                    convrule=conv,
                    attrs=attrs,
                    source_file="systemtree XMLs",
                ),
            }
        )
    stats["gds4all_live_rows"] = len(live_rows)
    stats["gds4all_live_unique_titles"] = len(live_agg)

    # -- emit GDS rows ------------------------------------------------------
    all_ecu_rows = vehicle_rows + kind_rows + xml_ecu_rows
    batch.add_rows("ecus", all_ecu_rows, source=src, license=LIC_UNSPEC, confidence=CONF)
    batch.add_rows("dtcs", dtc_rows, source=src, license=LIC_UNSPEC, confidence=CONF)
    batch.add_rows("dtcs", dtcall_rows, source=src, license=LIC_UNSPEC, confidence=CONF)
    batch.add_rows("dids_pids", live_rows, source=src, license=LIC_UNSPEC, confidence=CONF)
    gds_rows = len(all_ecu_rows) + len(dtc_rows) + len(dtcall_rows) + len(live_rows)
    stats["gds4all_total_rows"] = gds_rows
    batch.add_source(
        src,
        kind="gds4all_xml",
        title="OpenGK-org/gds4all decrypted_xef XML definitions (GDS4ALL)",
        license=LIC_UNSPEC,
        confidence=CONF,
        records=gds_rows,
    )

    # CarNameList.xml (no dedicated table requirement; parse stats only)
    cn_path = xef_dir / "CarNameList.xml"
    if cn_path.is_file():
        try:
            cn_root = ET.parse(cn_path).getroot()
            stats["gds4all_carnamelist_children"] = len(list(cn_root))
        except Exception as e:  # noqa: BLE001
            batch.add_quarantine(_src(data_root, cn_path), f"XML parse error: {e}")


# ---------------------------------------------------------------------------
# GDS4ALL LUT case-insensitive lookup tables (579 files)
# ---------------------------------------------------------------------------


def _ingest_luts(batch: NormalizedBatch, data_root: Path) -> None:
    lut_dir = data_root / "hyundai/gds4all/Lut"
    src = _src(data_root, lut_dir)
    stats = batch.stats
    if not lut_dir.is_dir():
        batch.add_quarantine(src, "missing gds4all Lut directory")
        stats["gds4all_lut_processed"] = 0
        return
    batch.add_source(
        src,
        kind="gds4all_lut",
        title="OpenGK-org/gds4all Lut case-insensitive lookup tables",
        license=LIC_UNSPEC,
        confidence=CONF,
        notes="579 .lut/.LUT/.luT enum tables; decoded utf-8-sig with cp949 fallback",
        records=0,
    )
    files = sorted(f for f in lut_dir.iterdir() if f.is_file() and f.suffix.lower() == ".lut")
    stats["gds4all_lut_files"] = len(files)
    rows = []
    ok = 0
    failed = 0
    enc_counts: Counter = Counter()
    for f in files:
        fsrc = _src(data_root, f)
        try:
            raw = f.read_bytes()
            text = None
            enc_used = None
            for enc in ("utf-8-sig", "cp949", "euc-kr", "latin-1"):
                try:
                    text = raw.decode(enc)
                    enc_used = enc
                    break
                except Exception:
                    continue
            if text is None:
                raise ValueError("unable to decode LUT text")
            lines = [ln.strip() for ln in text.replace("\r\n", "\n").replace("\r", "\n").split("\n") if ln.strip()]
            tokens = []
            for ln in lines:
                if "$" in ln:
                    tokens.extend(p.strip() for p in ln.split("$") if p.strip())
                else:
                    tokens.append(ln)
            desc = " / ".join(tokens)
            if len(desc) > 20000:
                desc = desc[:20000]
            rows.append(
                {
                    "kind": "hkmc_lut",
                    "identifier": f.stem,
                    "name": f"GDS LUT {f.stem}",
                    "description": desc or None,
                    "brand": "hyundai",
                    "scope": "lut",
                    "aliases": ["hyundai", "kia", f.name],
                    "extra": _make_extra(
                        file=f.name,
                        encoding=enc_used,
                        bytes=len(raw),
                        line_count=len(lines),
                        token_count=len(tokens),
                        value_sample=tokens[:30],
                    ),
                }
            )
            ok += 1
            enc_counts[enc_used] += 1
        except Exception as e:  # noqa: BLE001
            batch.add_quarantine(fsrc, f"LUT read/decode error: {e}")
            failed += 1
    stats["gds4all_lut_processed"] = ok
    stats["gds4all_lut_failed"] = failed
    stats["gds4all_lut_rows"] = len(rows)
    stats["gds4all_lut_encodings"] = dict(enc_counts)
    batch.add_rows("dids_pids", rows, source=src, license=LIC_UNSPEC, confidence=CONF)
    batch.add_source(
        src,
        kind="gds4all_lut",
        title="OpenGK-org/gds4all Lut case-insensitive lookup tables",
        license=LIC_UNSPEC,
        confidence=CONF,
        records=len(rows),
    )


# ---------------------------------------------------------------------------
# HKMC deep hunt: uds-address, kona-ev-dbc, wican-profiles, jejusoul, obdb
# ---------------------------------------------------------------------------


def _scan_can_addressing(text: str) -> dict[str, dict]:
    """Parse CanAddressingInformation(...) assignments without importing py-uds."""
    out: dict[str, dict] = {}
    pat = re.compile(r"(?m)^([A-Za-z_][A-Za-z0-9_]*)\s*=\s*CanAddressingInformation\(")
    for m in pat.finditer(text):
        var = m.group(1)
        i = m.end()
        depth = 1
        while i < len(text) and depth > 0:
            ch = text[i]
            if ch == "(":
                depth += 1
            elif ch == ")":
                depth -= 1
            i += 1
        if depth != 0:
            continue
        body = text[m.end() : i - 1]
        j = i
        while j < len(text) and text[j] in " \t\r\n":
            j += 1
        doc = ""
        if text.startswith('"""', j):
            k = text.find('"""', j + 3)
            if k != -1:
                doc = text[j + 3 : k]
        data: dict = {"doc": doc, "variable": var}
        for field in ("tx_physical_params", "rx_physical_params", "tx_functional_params", "rx_functional_params"):
            fm = re.search(rf"{field}\s*=\s*\{{[^}}]*['\"]can_id['\"]\s*:\s*(0x[0-9A-Fa-f]+|\d+)", body)
            data[field] = _hex_id(fm.group(1)) if fm else None
        out[var] = data
    return out


def _ingest_uds_address(batch: NormalizedBatch, data_root: Path) -> None:
    repo = data_root / "hyundai/wp18_deep_hunt/uds-address"
    src = _src(data_root, repo)
    stats = batch.stats
    if not repo.is_dir():
        batch.add_quarantine(src, "missing uds-address repo")
        stats["hkmc_uds_i20_rows"] = 0
        return
    batch.add_source(
        src,
        kind="hkmc_uds_address",
        title="mdabrowski1990/uds-address (Hyundai i20 2021 UDS ECU addresses)",
        license=LIC_MIT,
        confidence=CONF,
        notes="MIT LICENSE; parsed source text only (no external uds package import)",
        records=0,
    )
    ecu_file = repo / "uds_address/ecu/can/obd2.py"
    i20_file = repo / "uds_address/hyundai/i20/year_2021/can_obd2.py"
    defs: dict[str, dict] = {}
    alias_by_var: dict[str, list[str]] = defaultdict(list)
    if ecu_file.is_file():
        defs.update(_scan_can_addressing(ecu_file.read_text(encoding="utf-8", errors="replace")))
    if i20_file.is_file():
        t2 = i20_file.read_text(encoding="utf-8", errors="replace")
        defs.update(_scan_can_addressing(t2))
        # Map canonical labels (ABS_PUMP = ECU_58910_Q0200) from the i20 module.
        for m in re.finditer(r"(?m)^([A-Z][A-Z0-9_]*)\s*=\s*(ECU_[A-Za-z0-9_]+)\s*$", t2):
            alias_by_var[m.group(2)].append(m.group(1))

    rows = []
    seen_ident: set[str] = set()
    for var in sorted(defs):
        d = defs[var]
        doc = (d.get("doc") or "").strip()
        doc_lines = [ln.strip() for ln in doc.splitlines() if ln.strip()]
        name = doc_lines[0].rstrip(".") if doc_lines else var
        pm = re.search(r"SPARE PART NUMBER:\s*([^\s]+)", doc)
        part_number = pm.group(1).strip() if pm else None
        if not part_number and var.startswith("ECU_"):
            rest = var[4:]
            if "_" in rest:
                a, b = rest.split("_", 1)
                part_number = f"{a}-{b}"
        aliases = []
        for a in alias_by_var.get(var, []) + [var]:
            if a and a not in aliases:
                aliases.append(a)
        ident = part_number or aliases[0] if aliases else var
        if ident in seen_ident:
            ident = f"{ident}:{var}"
        seen_ident.add(ident)
        rows.append(
            {
                "kind": "hkmc_uds_ecu",
                "identifier": ident,
                "name": name,
                "description": " ".join(doc_lines) if doc_lines else name,
                "brand": "hyundai",
                "scope": "i20_2021",
                "part_number": part_number,
                "vehicle": "Hyundai i20 (2021)",
                "tx_id": d.get("tx_physical_params"),
                "rx_id": d.get("rx_physical_params"),
                "protocol": "UDS on CAN (ISO 15765-4, 11-bit)",
                "aliases": aliases,
                "extra": _make_extra(
                    variable=var,
                    tx_functional=d.get("tx_functional_params"),
                    rx_functional=d.get("rx_functional_params"),
                    source_file="uds_address/ecu/can/obd2.py + hyundai/i20/year_2021/can_obd2.py",
                    doc=doc or None,
                ),
            }
        )
    # merge known alias labels even if not matched from one file
    stats["hkmc_uds_i20_rows"] = len(rows)
    stats["hkmc_uds_i20_variables"] = len(defs)
    batch.add_rows("ecus", rows, source=src, license=LIC_MIT, confidence=CONF)
    batch.add_source(
        src,
        kind="hkmc_uds_address",
        title="mdabrowski1990/uds-address (Hyundai i20 2021 UDS ECU addresses)",
        license=LIC_MIT,
        confidence=CONF,
        records=len(rows),
    )


def _ingest_kona_dbc(batch: NormalizedBatch, data_root: Path) -> None:
    repo = data_root / "hyundai/wp18_deep_hunt/kona-ev-dbc"
    src = _src(data_root, repo)
    stats = batch.stats
    if not repo.is_dir():
        batch.add_quarantine(src, "missing kona-ev-dbc repo")
        stats["kona_uds_ecu_rows"] = 0
        stats["kona_dbc_message_rows"] = 0
        stats["kona_dbc_signal_rows"] = 0
        return
    batch.add_source(
        src,
        kind="kona_ev_dbc",
        title="projectgus/kona-ev-dbc (Kona EV diagnostics IDs + 4 DBCs)",
        license=LIC_MIT,
        confidence=CONF,
        notes="MIT-style LICENSE (Angus Gratton); Diagnostics.md + pcan/bcan/ccan/comp_can DBCs",
        records=0,
    )
    uds_rows = []
    diag_path = repo / "Diagnostics.md"
    if diag_path.is_file():
        try:
            text = diag_path.read_text(encoding="utf-8", errors="replace")
            seen_ids: set[str] = set()
            for line in text.splitlines():
                m = re.match(
                    r"^\|\s*(0x[0-9A-Fa-f]+)\s*\|\s*(0x[0-9A-Fa-f]+)\s*\|\s*([^|]*)\|\s*([^|]*)\|",
                    line,
                )
                if not m:
                    continue
                rx = _hex_id(m.group(1))
                tx = _hex_id(m.group(2))
                module = m.group(3).strip()
                notes = m.group(4).strip()
                if not rx or rx in seen_ids:
                    continue
                seen_ids.add(rx)
                unknown = (not module) or module == "?" or module.startswith("?")
                name = f"Kona EV UDS module {rx}" if unknown else module
                desc = notes if notes else (module if not unknown else None)
                aliases = []
                if module and module != "?" and module != name:
                    aliases.append(module)
                aliases.append(rx)
                uds_rows.append(
                    {
                        "kind": "hkmc_uds_ecu",
                        "identifier": rx,
                        "name": name,
                        "description": desc,
                        "brand": "hyundai",
                        "scope": "kona_ev",
                        "vehicle": "Hyundai Kona EV",
                        "tx_id": tx,
                        "rx_id": rx,
                        "protocol": "UDS on CAN (ISO 15765-4, 11-bit)",
                        "part_number": None,
                        "aliases": aliases,
                        "extra": _make_extra(
                            module_raw=module or None,
                            notes=notes or None,
                            source_file="Diagnostics.md",
                            rx_id=rx,
                            tx_id=tx,
                        ),
                    }
                )
        except Exception as e:  # noqa: BLE001
            batch.add_quarantine(_src(data_root, diag_path), f"Diagnostics.md parse error: {e}")
    stats["kona_uds_ecu_rows"] = len(uds_rows)

    message_rows = []
    signal_rows = []
    seen_msg: set[str] = set()
    seen_sig: set[str] = set()
    for dbc_path in sorted(repo.glob("*.dbc")):
        stem = dbc_path.stem
        try:
            text = dbc_path.read_text(encoding="utf-8", errors="replace")
        except Exception as e:  # noqa: BLE001
            batch.add_quarantine(_src(data_root, dbc_path), f"DBC read error: {e}")
            continue
        # Parse BO_/SG_ lines into structured messages for this DBC.
        cur_msg = None
        parsed = []
        for line in text.splitlines():
            bm = re.match(r"^BO_\s+(\d+)\s+(\S+)\s*:\s*(\d+)\s+(\S+)", line)
            if bm:
                cur_msg = {
                    "frame_id": int(bm.group(1)),
                    "hex_id": f"0x{int(bm.group(1)):X}",
                    "name": bm.group(2),
                    "dlc": bm.group(3),
                    "transmitter": bm.group(4),
                    "signals": [],
                }
                parsed.append(cur_msg)
                continue
            sm = re.match(
                r'^\s+SG_\s+(\S+)\s*(?:[Mm]\d*)?\s*:\s*(\d+)\|(\d+)@([01])([+-])\s*\(([^,]+),([^)]+)\)\s*\[([^|]*)\|([^\]]*)\]\s*"([^"]*)"\s*(.*)$',
                line,
            )
            if sm and cur_msg is not None:
                cur_msg["signals"].append(
                    {
                        "name": sm.group(1),
                        "start_bit": int(sm.group(2)),
                        "length": int(sm.group(3)),
                        "byte_order": "little" if sm.group(4) == "1" else "big",
                        "signed": sm.group(5) == "-",
                        "scale": sm.group(6).strip(),
                        "offset": sm.group(7).strip(),
                        "min": sm.group(8).strip(),
                        "max": sm.group(9).strip(),
                        "unit": sm.group(10).strip(),
                        "receivers": sm.group(11).strip() or None,
                    }
                )
        file_sig_count = 0
        for msg in parsed:
            frame_id = msg["frame_id"]
            base_msg = f"{stem}:{frame_id}"
            ident = base_msg
            if ident in seen_msg:
                n = 2
                while f"{base_msg}~{n}" in seen_msg:
                    n += 1
                ident = f"{base_msg}~{n}"
            seen_msg.add(ident)
            message_rows.append(
                {
                    "kind": "dbc_message",
                    "identifier": ident,
                    "name": msg["name"],
                    "bus": stem,
                    "dlc": msg["dlc"],
                    "content": msg["transmitter"],
                    "fields_json": {
                        "frame_id": frame_id,
                        "frame_id_hex": msg["hex_id"],
                        "transmitter": msg["transmitter"],
                        "dlc": msg["dlc"],
                        "signals": msg["signals"],
                    },
                    "brand": "hyundai",
                    "vehicle": "Hyundai Kona EV",
                    "scope": "kona_ev",
                    "extra": _make_extra(
                        dbc=stem,
                        file=dbc_path.name,
                        frame_id=frame_id,
                        frame_id_hex=msg["hex_id"],
                        transmitter=msg["transmitter"],
                        signal_count=len(msg["signals"]),
                    ),
                }
            )
            for sig in msg["signals"]:
                base_sig = f"{stem}:{frame_id}:{sig['name']}"
                sident = base_sig
                if sident in seen_sig:
                    n = 2
                    while f"{base_sig}~{n}" in seen_sig:
                        n += 1
                    sident = f"{base_sig}~{n}"
                seen_sig.add(sident)
                file_sig_count += 1
                signal_rows.append(
                    {
                        "kind": "dbc_signal",
                        "identifier": sident,
                        "name": sig["name"],
                        "bus": stem,
                        "dlc": msg["dlc"],
                        "content": msg["name"],
                        "fields_json": {
                            "message": msg["name"],
                            "frame_id": frame_id,
                            "frame_id_hex": msg["hex_id"],
                            **sig,
                        },
                        "brand": "hyundai",
                        "vehicle": "Hyundai Kona EV",
                        "scope": "kona_ev",
                        "extra": _make_extra(
                            dbc=stem,
                            file=dbc_path.name,
                            message=msg["name"],
                            frame_id=frame_id,
                            frame_id_hex=msg["hex_id"],
                        ),
                    }
                )
        stats[f"kona_dbc_{stem}_messages"] = len(parsed)
        stats[f"kona_dbc_{stem}_signals"] = file_sig_count
    stats["kona_dbc_message_rows"] = len(message_rows)
    stats["kona_dbc_signal_rows"] = len(signal_rows)
    stats["kona_dbc_files"] = len(list(repo.glob("*.dbc")))

    batch.add_rows("ecus", uds_rows, source=src, license=LIC_MIT, confidence=CONF)
    batch.add_rows("can_messages", message_rows + signal_rows, source=src, license=LIC_MIT, confidence=CONF)
    batch.add_source(
        src,
        kind="kona_ev_dbc",
        title="projectgus/kona-ev-dbc (Kona EV diagnostics IDs + 4 DBCs)",
        license=LIC_MIT,
        confidence=CONF,
        records=len(uds_rows) + len(message_rows) + len(signal_rows),
    )


def _ingest_wican_profiles(batch: NormalizedBatch, data_root: Path) -> None:
    repo = data_root / "hyundai/wp18_deep_hunt/wican-profiles"
    base = repo / "vehicle_profiles"
    src = _src(data_root, repo)
    stats = batch.stats
    if not base.is_dir():
        batch.add_quarantine(_src(data_root, base), "missing HKMC wican-profiles")
        stats["wican_profiles_processed"] = 0
        stats["wican_pid_rows"] = 0
        return
    batch.add_source(
        src,
        kind="wican_vehicle_profiles",
        title="meatpiHQ/wican-fw HKMC/Genesis vehicle profiles",
        license=LIC_GPL3,
        confidence=CONF,
        notes="GPL-3.0 LICENSE; 14 Hyundai/Kia/Genesis JSON profiles (extends-only files carry no direct pids)",
        records=0,
    )
    rows = []
    profiles = 0
    extends_only = 0
    seen: dict[tuple[str, str, str], int] = defaultdict(int)
    for brand in ("hyundai", "kia", "genesis"):
        bdir = base / brand
        if not bdir.is_dir():
            continue
        for f in sorted(bdir.glob("*.json")):
            fsrc = _src(data_root, f)
            try:
                j = json.loads(f.read_text(encoding="utf-8-sig", errors="replace"))
            except Exception as e:  # noqa: BLE001
                batch.add_quarantine(fsrc, f"JSON parse error: {e}")
                continue
            profiles += 1
            pids = j.get("pids")
            if not isinstance(pids, list):
                if j.get("extends"):
                    extends_only += 1
                continue
            scope = f.stem
            car_model = j.get("car_model")
            init = j.get("init")
            for p in pids:
                if not isinstance(p, dict):
                    continue
                pid = str(p.get("pid") or "").strip()
                pid_init = str(p.get("pid_init") or init or "").strip()
                params = p.get("parameters")
                items: list[tuple[str, object]]
                if isinstance(params, dict):
                    items = list(params.items())
                elif isinstance(params, list):
                    items = []
                    for q in params:
                        if isinstance(q, dict):
                            items.append((str(q.get("name") or q.get("id") or "param"), q.get("expression") or q))
                else:
                    continue
                for pname, pval in items:
                    pname = str(pname).strip()
                    if isinstance(pval, dict):
                        expr = pval.get("expression") or pval.get("formula") or json_compact(pval)
                        pval_unit = pval.get("unit")
                    else:
                        expr = str(pval)
                        pval_unit = None
                    key = (brand, scope, f"{pid}:{pname}")
                    n = seen[key]
                    seen[key] += 1
                    ident = f"{pid}:{pname}" if pid else pname
                    if n:
                        ident = f"{ident}#{n + 1}"
                    rows.append(
                        {
                            "kind": "hkmc_wican_pid",
                            "identifier": ident,
                            "name": pname,
                            "description": expr,
                            "brand": brand,
                            "scope": scope,
                            "header": pid_init or None,
                            "formula": expr,
                            "unit": str(pval_unit) if pval_unit else None,
                            "aliases": [pid] if pid else [],
                            "extra": _make_extra(
                                profile=f.name,
                                profile_stem=f.stem,
                                car_model=car_model,
                                init=init,
                                pid=pid,
                                pid_init=pid_init,
                                parameter=pname,
                                expression=expr,
                                parameter_index=len(rows),
                            ),
                        }
                    )
    stats["wican_profiles_processed"] = profiles
    stats["wican_extends_only_profiles"] = extends_only
    stats["wican_pid_rows"] = len(rows)
    batch.add_rows("dids_pids", rows, source=src, license=LIC_GPL3, confidence=CONF)
    batch.add_source(
        src,
        kind="wican_vehicle_profiles",
        title="meatpiHQ/wican-fw HKMC/Genesis vehicle profiles",
        license=LIC_GPL3,
        confidence=CONF,
        records=len(rows),
    )


def _slug(value: str) -> str:
    return re.sub(r"[^a-z0-9]+", "-", value.lower()).strip("-") or "default"


def _ingest_jejusoul(batch: NormalizedBatch, data_root: Path) -> None:
    repo = data_root / "hyundai/jejusoul-hkmc-evs"
    src = _src(data_root, repo)
    stats = batch.stats
    if not repo.is_dir():
        batch.add_quarantine(src, "missing jejusoul-hkmc-evs repo")
        stats["jejusoul_pid_rows"] = 0
        stats["jejusoul_ecu_rows"] = 0
        return
    batch.add_source(
        src,
        kind="jejusoul_hkmc_evs",
        title="jejusoul/hkmc-evs extended PID CSV / dashboard data",
        license=LIC_UNSPEC,
        confidence=CONF,
        notes="community Hyundai/Kia EV Torque extended PID CSVs; license unspecified",
        records=0,
    )
    pid_rows = []
    csv_files = 0
    seen: dict[tuple[str, str, str], int] = defaultdict(int)
    ecu_meta: dict[tuple[str, str, str], dict] = {}
    for f in sorted(repo.rglob("*.csv")):
        rel = f.relative_to(repo)
        vehicle = rel.parts[0] if rel.parts else f.parent.name
        low = vehicle.lower()
        brand = "kia" if ("kia" in low and "hyundai" not in low) else "hyundai"
        scope = "jejusoul:" + _slug(vehicle)
        fsrc = _src(data_root, f)
        try:
            raw = f.read_bytes()
            text = None
            for enc in ("utf-8-sig", "cp1252", "latin-1"):
                try:
                    text = raw.decode(enc)
                    break
                except Exception:
                    continue
            if text is None:
                raise ValueError("unable to decode CSV")
            rows_csv = list(csv.reader(io.StringIO(text)))
        except Exception as e:  # noqa: BLE001
            batch.add_quarantine(fsrc, f"CSV read/parse error: {e}")
            continue
        csv_files += 1
        for ridx, r in enumerate(rows_csv):
            if not r or not any(str(c).strip() for c in r):
                continue
            first = r[0].strip()
            if first.startswith("~") or first.lower() in ("name",):
                continue
            short = r[1].strip() if len(r) > 1 else ""
            pid = r[2].strip() if len(r) > 2 else ""
            eq = r[3].strip() if len(r) > 3 else ""
            minv = r[4].strip() if len(r) > 4 else ""
            maxv = r[5].strip() if len(r) > 5 else ""
            units = r[6].strip() if len(r) > 6 else ""
            header = r[7].strip() if len(r) > 7 else ""
            if not first or (not pid and not eq):
                continue
            base = f"{pid or 'calc'}:{first}"
            key = (brand, scope, base)
            n = seen[key]
            seen[key] += 1
            ident = base if not n else f"{base}#{n + 1}"
            aliases = [a for a in dict.fromkeys([first, short]) if a and a != ident]
            pid_rows.append(
                {
                    "kind": "hkmc_jeju_pid",
                    "identifier": ident,
                    "name": short or first,
                    "description": first,
                    "brand": brand,
                    "scope": scope,
                    "header": header or None,
                    "unit": units or None,
                    "formula": eq or None,
                    "min_value": minv or None,
                    "max_value": maxv or None,
                    "aliases": aliases,
                    "extra": _make_extra(
                        vehicle=vehicle,
                        file=rel.as_posix(),
                        row_index=ridx,
                        mode_and_pid=pid or None,
                        equation=eq or None,
                        min_value=minv or None,
                        max_value=maxv or None,
                        units=units or None,
                        header=header or None,
                    ),
                }
            )
            if header:
                hkey = (brand, scope, header.upper())
                mm = ecu_meta.setdefault(
                    hkey,
                    {
                        "vehicle": vehicle,
                        "brand": brand,
                        "scope": scope,
                        "header": header.upper(),
                        "files": set(),
                        "pids": set(),
                    },
                )
                mm["files"].add(rel.as_posix())
                if pid:
                    mm["pids"].add(pid)
                elif first:
                    mm["pids"].add(first)

    ecu_rows = []
    for hkey in sorted(ecu_meta):
        brand, scope, header = hkey
        mm = ecu_meta[hkey]
        tx = header if header.lower().startswith("0x") else f"0x{header}"
        vehicle = mm["vehicle"]
        ecu_rows.append(
            {
                "kind": "hkmc_jeju_ecu",
                "identifier": header,
                "name": f"{vehicle} module {header}",
                "description": f"Jejusoul/Torque CSV header {header} for {vehicle}",
                "brand": brand,
                "scope": scope,
                "vehicle": vehicle,
                "tx_id": tx,
                "protocol": "UDS/OBD-II on CAN (Torque header)",
                "aliases": [vehicle, header, tx],
                "extra": _make_extra(
                    vehicle=vehicle,
                    header=header,
                    csv_files=sorted(mm["files"]),
                    csv_file_count=len(mm["files"]),
                    pid_count=len(mm["pids"]),
                    pids_sample=sorted(mm["pids"])[:32],
                ),
            }
        )
    stats["jejusoul_csv_files"] = csv_files
    stats["jejusoul_pid_rows"] = len(pid_rows)
    stats["jejusoul_ecu_rows"] = len(ecu_rows)
    batch.add_rows("dids_pids", pid_rows, source=src, license=LIC_UNSPEC, confidence=CONF)
    batch.add_rows("ecus", ecu_rows, source=src, license=LIC_UNSPEC, confidence=CONF)
    batch.add_source(
        src,
        kind="jejusoul_hkmc_evs",
        title="jejusoul/hkmc-evs extended PID CSV / dashboard data",
        license=LIC_UNSPEC,
        confidence=CONF,
        records=len(pid_rows) + len(ecu_rows),
    )


def _ingest_obdb(batch: NormalizedBatch, data_root: Path) -> None:
    repo = data_root / "hyundai/obdb"
    src = _src(data_root, repo)
    stats = batch.stats
    if not repo.is_dir():
        stats["obdb_json_files"] = 0
        stats["obdb_signal_rows"] = 0
        return
    batch.add_source(
        src,
        kind="hkmc_obdb_signalsets",
        title="OBDb Hyundai/Kia/Genesis JSON signalsets (72 models)",
        license=LIC_CC_BY_SA,
        confidence=CONF,
        notes="OBDb data licensed CC BY-SA 4.0 per embedded notice; generic v3 signalset parser",
        records=0,
    )
    rows = []
    json_files = 0
    seen: dict[tuple[str, str, str], int] = defaultdict(int)
    for f in sorted(repo.rglob("*.json")):
        rel = f.relative_to(repo)
        model_dir = rel.parts[0] if rel.parts else f.parent.name
        low = model_dir.lower()
        if low.startswith("genesis"):
            brand = "genesis"
        elif low.startswith("kia"):
            brand = "kia"
        else:
            brand = "hyundai"
        scope = _slug(model_dir)
        fsrc = _src(data_root, f)
        try:
            j = json.loads(f.read_text(encoding="utf-8-sig", errors="replace"))
        except Exception as e:  # noqa: BLE001
            batch.add_quarantine(fsrc, f"JSON parse error: {e}")
            continue
        if not isinstance(j, dict):
            continue
        json_files += 1
        commands = j.get("commands") or []
        if not isinstance(commands, list):
            continue
        for cidx, cmd in enumerate(commands):
            if not isinstance(cmd, dict):
                continue
            hdr = str(cmd.get("hdr") or "").strip()
            rax = str(cmd.get("rax") or "").strip()
            cmd_obj = cmd.get("cmd")
            if isinstance(cmd_obj, dict):
                cmd_str = ";".join(f"{k}:{v}" for k, v in sorted(cmd_obj.items(), key=lambda kv: str(kv[0])))
            elif cmd_obj is not None:
                cmd_str = str(cmd_obj)
            else:
                cmd_str = ""
            freq = cmd.get("freq")
            signals = cmd.get("signals") or []
            if not isinstance(signals, list):
                continue
            for sig in signals:
                if not isinstance(sig, dict):
                    continue
                sid = str(sig.get("id") or sig.get("name") or f"signal_{cidx}").strip()
                sname = str(sig.get("name") or sid).strip()
                spath = str(sig.get("path") or "").strip()
                fmt = sig.get("fmt") if isinstance(sig.get("fmt"), dict) else {}
                unit = fmt.get("unit") if isinstance(fmt, dict) else None
                base = f"{cmd_str}:{sid}" if cmd_str else sid
                key = (brand, scope, base)
                n = seen[key]
                seen[key] += 1
                ident = base if not n else f"{base}#{n + 1}"
                formula = json_compact(fmt) if fmt else None
                rows.append(
                    {
                        "kind": "hkmc_obdb_signal",
                        "identifier": ident,
                        "name": sname,
                        "description": spath or (str(sig.get("description")) if sig.get("description") else None),
                        "brand": brand,
                        "scope": scope,
                        "header": hdr or None,
                        "formula": formula,
                        "unit": str(unit) if unit else None,
                        "aliases": [sid] if sid and sid != ident else [],
                        "extra": _make_extra(
                            model_dir=model_dir,
                            file=rel.as_posix(),
                            command=cmd_str or None,
                            hdr=hdr or None,
                            rax=rax or None,
                            freq=freq,
                            path=spath or None,
                            fmt=fmt or None,
                            notice=j.get("notice"),
                        ),
                    }
                )
    stats["obdb_json_files"] = json_files
    stats["obdb_signal_rows"] = len(rows)
    batch.add_rows("dids_pids", rows, source=src, license=LIC_CC_BY_SA, confidence=CONF)
    batch.add_source(
        src,
        kind="hkmc_obdb_signalsets",
        title="OBDb Hyundai/Kia/Genesis JSON signalsets (72 models)",
        license=LIC_CC_BY_SA,
        confidence=CONF,
        records=len(rows),
    )


# ---------------------------------------------------------------------------
# Public API
# ---------------------------------------------------------------------------


def ingest(data_root: Path | str | None = None) -> NormalizedBatch:
    root = resolve_data_root(data_root)
    batch = NormalizedBatch(MODULE)
    t0 = time.time()
    _ingest_honda(batch, root)
    _ingest_gds4all(batch, root)
    _ingest_luts(batch, root)
    _ingest_uds_address(batch, root)
    _ingest_kona_dbc(batch, root)
    _ingest_wican_profiles(batch, root)
    _ingest_jejusoul(batch, root)
    _ingest_obdb(batch, root)
    batch.stats["elapsed_sec"] = round(time.time() - t0, 3)
    return batch


def _selftest_checks(batch: NormalizedBatch, data_root: Path) -> None:
    rows = batch.rows
    stats = batch.stats
    dtcs = rows["dtcs"]
    dids = rows["dids_pids"]
    ecus = rows["ecus"]
    can = rows["can_messages"]

    honda_dtcs = [r for r in dtcs if r.get("brand") == "honda"]
    honda_sig = [r for r in dids if r.get("kind") == "honda_can_signal"]
    honda_sys = [r for r in ecus if r.get("kind") == "honda_system"]
    honda_addr = [r for r in ecus if r.get("kind") == "honda_can_address"]
    honda_pat = [r for r in ecus if r.get("kind") == "honda_ecu_pattern"]
    honda_conv = [r for r in dids if r.get("kind") == "honda_converter"]
    assert len(honda_dtcs) >= 36000, f"honda dtcs {len(honda_dtcs)} < 36000"
    assert len(honda_sig) >= 25833, f"honda signals {len(honda_sig)} < 25833"
    assert len(honda_sys) >= 182, f"honda systems {len(honda_sys)} < 182"
    assert len(honda_addr) >= 118, f"honda can addresses {len(honda_addr)} < 118"
    assert len(honda_pat) >= 16031, f"honda ecu patterns {len(honda_pat)} < 16031"
    assert len(honda_conv) >= 3607, f"honda converters {len(honda_conv)} < 3607"
    assert len({(r["code"], r["brand"], r["scope"]) for r in honda_dtcs}) == len(honda_dtcs), "honda dtc keys not unique"
    assert len({(r["kind"], r["identifier"], r["brand"], r["scope"]) for r in honda_sig}) == len(honda_sig), "honda signal keys not unique"
    assert len({(r["kind"], r["identifier"], r["brand"], r["scope"]) for r in honda_pat}) == len(honda_pat), "honda ecu pattern keys not unique"

    gds_ecu = [r for r in ecus if r.get("kind") == "hkmc_ecu"]
    gds_veh = [r for r in ecus if r.get("kind") == "hkmc_vehicle"]
    gds_kind = [r for r in ecus if r.get("kind") == "hkmc_kind_vehicle"]
    gds_dtc = [r for r in dtcs if r.get("scope") == "gds4all"]
    gds_dtcall = [r for r in dtcs if r.get("scope") == "gds_dtc_eng"]
    gds_live = [r for r in dids if r.get("kind") == "hkmc_live_data"]
    luts = [r for r in dids if r.get("kind") == "hkmc_lut"]
    assert len(gds_ecu) >= 2975, f"gds hkmc_ecu {len(gds_ecu)} < 2975"
    assert stats.get("gds4all_xml_systemtree_processed") == 2975, "systemtree processed != 2975"
    assert len(gds_veh) >= 80, f"gds vehicles {len(gds_veh)} < 80"
    assert len(gds_kind) >= 42, f"gds KindOfVehicles rows {len(gds_kind)} < 42"
    assert len(gds_dtc) >= 5705, f"gds unique dtcs {len(gds_dtc)} < 5705"
    assert len({r["code"] for r in gds_dtc}) == len(gds_dtc) >= 5705, "gds dtc codes not unique"
    assert len(gds_dtcall) >= 2880, f"dtcall rows {len(gds_dtcall)}"
    assert len(gds_live) >= 5715, f"gds live data {len(gds_live)} < 5715"
    assert len({r["identifier"] for r in gds_live}) == len(gds_live), "gds live identifiers not unique"
    assert len(luts) == 579, f"lut rows {len(luts)} != 579"
    assert stats.get("gds4all_lut_processed") == 579, "lut processed != 579"
    assert stats.get("dtc_cze_quarantined") is True, "DTC-CZE.xml was not quarantined"
    qpaths = {q["path"] for q in batch.quarantined}
    assert any(p.endswith("DTC-CZE.xml") for p in qpaths), "DTC-CZE quarantine path missing"
    assert stats.get("kind_of_vehicles_decoded") is True, "KindOfVehicles EUC-KR not decoded"
    assert stats.get("gds4all_actuationtestnode_metadata_count", 0) >= 24852, "actuationtestnode metadata count mismatch"
    assert stats.get("gds4all_actuationtestnode_payload_stored") is False, "actuation payload must not be stored"

    # Turkey-popular models must be present (normalize apostrophes/punctuation)
    veh_names = re.sub(r"[^a-z0-9]+", "", " ".join((r.get("name") or "").lower() for r in gds_veh))
    for token in ("i10", "i20", "i30", "tucson", "elantra", "accent", "getz", "sportage", "ceed", "rio", "cerato"):
        assert token in veh_names, f"Turkey-popular model missing: {token}"

    i20_uds = [r for r in ecus if r.get("kind") == "hkmc_uds_ecu" and r.get("scope") == "i20_2021"]
    kona_uds = [r for r in ecus if r.get("kind") == "hkmc_uds_ecu" and r.get("scope") == "kona_ev"]
    assert len(i20_uds) >= 13, f"i20 UDS ECUs {len(i20_uds)} < 13"
    assert len(kona_uds) >= 16, f"kona UDS ECUs {len(kona_uds)} < 16"
    kona_msg = [r for r in can if r.get("kind") == "dbc_message" and r.get("scope") == "kona_ev"]
    kona_sig = [r for r in can if r.get("kind") == "dbc_signal" and r.get("scope") == "kona_ev"]
    assert len(kona_msg) > 0, "kona DBC messages missing"
    assert len(kona_sig) > 0, "kona DBC signals missing"
    assert len(kona_msg) >= 121 and len(kona_sig) >= 462, f"kona DBC counts {len(kona_msg)}/{len(kona_sig)}"

    wican = [r for r in dids if r.get("kind") == "hkmc_wican_pid"]
    assert len(wican) >= 386, f"wican rows {len(wican)} < 386"
    assert stats.get("wican_profiles_processed") == 14, f"wican profiles {stats.get('wican_profiles_processed')} != 14"
    jeju = [r for r in dids if r.get("kind") == "hkmc_jeju_pid"]
    assert len(jeju) > 0, "jejusoul rows missing"
    obdb = [r for r in dids if r.get("kind") == "hkmc_obdb_signal"]
    assert stats.get("obdb_json_files") == 72, f"obdb json files {stats.get('obdb_json_files')} != 72"
    assert len(obdb) > 0, "obdb rows missing"


def _main(argv: list[str] | None = None) -> int:
    args = list(sys.argv[1:] if argv is None else argv)
    if "--selftest" in args:
        return selftest_cli(ingest, MODULE, _selftest_checks)
    print(f"usage: {Path(__file__).name} --selftest")
    return 2


if __name__ == "__main__":
    raise SystemExit(_main())
