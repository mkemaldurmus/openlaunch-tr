#!/usr/bin/env python3
"""WP24-B ingestor: VAG modern SSPs, Škoda EA288 DIDs, Audi e-tron GT,
vag-ecu-re CSV corpus, Simos18 XDF definitions, Bosch ECU pinouts,
Audi MLB-Evo LIN and VAG TCU FRF/SGO unpacker references.

Reads only local gitignored files under ``data/vag/wp24_deep_hunt`` and
emits a :class:`NormalizedBatch` following ``tools/ingestors/common.py``.
Every row keeps ``source``, ``license``, ``confidence`` and
``vehicle_verified=0``.

Usage::

    python3 -B tools/ingestors/wp24_vag.py --selftest
    python3 -B tools/ingestors/wp24_vag.py --json
"""

from __future__ import annotations

import argparse
import csv
import json
import re
import sys
import xml.etree.ElementTree as ET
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

MODULE = "wp24_vag"
CONF = "imported_unverified"
CONF_OEM = "oem_manual"

LIC_OEM_LOCAL = "oem-manual-local"
LIC_GITHUB = "unlicensed-public-github"
LIC_CC_BY = "CC-BY-4.0"
LIC_CC_BY_SA = "CC-BY-SA-4.0"
LIC_MIT = "MIT"

BASE_REL = ("vag", "wp24_deep_hunt")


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


# ---------------------------------------------------------------------------
# 1. Modern VAG SSP manifest (29 entries -> manuals)
# ---------------------------------------------------------------------------
def _ingest_ssp_manifest(batch: NormalizedBatch, root: Path) -> None:
    base = root.joinpath(*BASE_REL, "vag-ssp-pdfs-modern")
    path = base / "manifest.json"
    if not path.is_file():
        batch.add_quarantine(_rel(root, path), "missing VAG SSP manifest.json")
        return
    rel = _rel(root, path)
    data = json.loads(_read_text(path))
    entries = data.get("entries") if isinstance(data, dict) else data
    if not isinstance(entries, list):
        entries = []
    count = 0
    for idx, entry in enumerate(entries):
        if not isinstance(entry, dict):
            continue
        ssp = str(entry.get("ssp_number") or f"ROW{idx}").strip()
        fname = str(entry.get("file") or "").strip()
        title = str(entry.get("title") or f"VAG SSP {ssp}").strip()
        topic = str(entry.get("topic") or "").strip()
        brand = str(entry.get("brand") or "volkswagen").strip().lower()
        ident = f"SSP-{ssp}".upper()
        pdf_rel = f"data/vag/wp24_deep_hunt/vag-ssp-pdfs-modern/{fname}" if fname else rel
        content = (
            f"{title}; topic={topic}; brand={brand}; "
            f"file={fname}; sha256={entry.get('sha256', '')}; "
            f"source={entry.get('source_url', data.get('source', ''))}"
        )
        keywords = {
            "ssp": ssp,
            "topic": topic,
            "brand": brand,
            "vag_group_shared": bool(entry.get("vag_group_shared", True)),
        }
        extra = {
            "format": "vag_ssp_manifest_v1",
            "ssp_number": ssp,
            "brand": brand,
            "vag_group_shared": bool(entry.get("vag_group_shared", True)),
            "topic": topic,
            "file": fname,
            "size_bytes": entry.get("size_bytes"),
            "sha256": entry.get("sha256"),
            "source_url": entry.get("source_url"),
            "manifest_source": data.get("source") if isinstance(data, dict) else None,
        }
        row = {
            "kind": "vag_ssp_modern_pdf",
            "identifier": ident,
            "title": title,
            "path": pdf_rel,
            "url": entry.get("source_url"),
            "chars": len(content),
            "keywords": keywords,
            "content": content,
            "brand": brand,
            "scope": "vag_ssp_modern",
            "extra": extra,
        }
        _add(
            batch,
            "manuals",
            row,
            source=rel,
            license=str(entry.get("license") or LIC_OEM_LOCAL),
            confidence=CONF_OEM,
        )
        count += 1
    _register(
        batch,
        rel,
        kind="vag_ssp_manifest_json",
        title="VAG modern SSP manifest (29 PDFs)",
        license=LIC_OEM_LOCAL,
        confidence=CONF_OEM,
        records=count,
        notes=f"{count} modern SSP entries (390-755); PDFs stay local under data/",
    )
    batch.stats["ssp_manifest"] = {"rows": count}


# ---------------------------------------------------------------------------
# 2. Škoda Octavia / EA288 1.6 TDI UDS 0x22 DIDs (26)
# ---------------------------------------------------------------------------
_FMT_TEXT = {
    "FMT_DIV100": "raw / 100",
    "FMT_DIV10": "raw / 10",
    "FMT_DIV10_M2731": "raw / 10 - 273.1",
    "FMT_BYTE_M40": "raw - 40",
    "FMT_BOOST_REL": "(raw * 0.25 - 1000) / 1000",
    "FMT_DIV50": "raw / 50",
    "FMT_U32_M_TO_KM": "raw / 1000",
    "FMT_U32_S_TO_MIN": "raw / 60",
    "FMT_DIV_81_92": "raw / 81.92",
    "FMT_RAW": "raw",
}
_OCTY_UNITS = {
    "Coolant": "°C",
    "Oil Temp": "°C",
    "Boost Relatif": "bar",
    "Battery": "V",
    "Fuel": "%",
    "Soot Calc": "%",
    "Soot Meas": "%",
    "DPF dP": "hPa",
    "Oil Ash": "g",
    "Dist/Regen": "km",
    "Time/Regen": "min",
    "Limit Field": "%",
    "EGT Pre": "°C",
    "EGT Post": "°C",
    "Intake Temp": "°C",
    "Main Inj": "mg",
    "Post Inj 2": "mg",
    "Post Inj 3": "mg",
    "LP-EGR": "%",
    "Gen Load": "%",
    "Fan 1": "%",
    "Fan 2": "%",
    "Odometer km": "km",
    "Aux Heat": "flag",
    "Regen Count": "count",
    "Regen Dur": "min",
}


def _ingest_octy_ea288(batch: NormalizedBatch, root: Path) -> None:
    base = root.joinpath(*BASE_REL, "can-octy-ea288")
    path = base / "vag_mfd_display" / "vag_mfd_display.ino"
    pico = base / "vag_pico_custom_query" / "vag_pico_custom_query.ino"
    if not path.is_file():
        batch.add_quarantine(_rel(root, path), "missing vag_mfd_display.ino")
        return
    rel = _rel(root, path)
    text = _read_text(path)
    pat = re.compile(
        r"\{\s*0x([0-9A-Fa-f]{4})\s*,\s*(FMT_[A-Z0-9_]+)\s*,\s*(\d+)\s*\},?\s*//\s*\d+:\s*([^\(\n]+?)(?:\s*\([^)]*\))?\s*$",
        re.MULTILINE,
    )
    entries = pat.findall(text)
    count = 0
    for did, fmt, blen, name_raw in entries:
        name = name_raw.strip()
        did_u = did.upper()
        formula = _FMT_TEXT.get(fmt, fmt)
        unit = _OCTY_UNITS.get(name)
        extra = {
            "format": "vag_mfd_ino_did",
            "did": did_u,
            "format_enum": fmt,
            "byte_length": int(blen),
            "comment_name": name,
            "vag_group_shared": True,
            "aliases": ["volkswagen", "seat", "audi"],
            "source_ecu": "EDC17C64 / EA288 1.6 TDI (MQB)",
        }
        row = {
            "kind": "wp24_skoda_ea288_uds_did",
            "identifier": f"22{did_u}",
            "name": name,
            "description": (
                f"Škoda Octavia III / MQB EA288 1.6 TDI UDS 0x22 DID 0x{did_u}; "
                f"length={blen} byte(s); scaling={formula}"
            ),
            "brand": "skoda",
            "scope": "skoda_ea288_1_6tdi_mqb",
            "header": "7E0",
            "ecu": "7E8",
            "unit": unit,
            "formula": formula,
            "aliases": ["volkswagen", "seat", "audi"],
            "extra": extra,
        }
        _add(batch, "dids_pids", row, source=rel, license=LIC_GITHUB)
        count += 1
    _register(
        batch,
        rel,
        kind="wp24_can_octy_ino",
        title="Can-Octy Škoda EA288 1.6 TDI UDS DIDs (vag_mfd_display.ino)",
        license=LIC_GITHUB,
        records=count,
        notes=f"{count} structured DidItem rows (DPF/turbo/injector/EGT)",
    )
    if pico.is_file():
        pico_rel = _rel(root, pico)
        pico_ids = {x.upper() for x in re.findall(r"0x([0-9A-Fa-f]{4})", _read_text(pico))}
        overlap = sum(1 for did, _, _, _ in entries if did.upper() in pico_ids)
        _register(
            batch,
            pico_rel,
            kind="wp24_can_octy_pico_ino",
            title="Can-Octy Pico custom query sketch (cross-check)",
            license=LIC_GITHUB,
            records=count,
            notes=f"cross-check source; {overlap}/{count} master DID hex values present in sketch",
        )
        batch.stats["octy_ea288"] = {
            "rows": count,
            "pico_overlap": overlap,
            "pico_source": pico_rel,
        }
    else:
        batch.stats["octy_ea288"] = {"rows": count}


# ---------------------------------------------------------------------------
# 3. Audi e-tron GT (J1) 40-row DID index
# ---------------------------------------------------------------------------
def _module_response(module: str) -> str:
    s = module.strip().upper()
    if re.fullmatch(r"7[0-9A-F]{2}", s):
        val = int(s, 16)
        if 0x7E0 <= val <= 0x7E7:
            return f"{val + 8:03X}"
        if 0x700 <= val <= 0x795:
            return f"{val + 0x6A:03X}"
    if re.fullmatch(r"17FC00[0-9A-F]{2}", s):
        return "17FE00" + s[-2:]
    return s


def _ingest_etron_dids(batch: NormalizedBatch, root: Path) -> None:
    path = root.joinpath(*BASE_REL, "audi-etron-gt-obd-ref", "FINDINGS.md")
    if not path.is_file():
        batch.add_quarantine(_rel(root, path), "missing FINDINGS.md")
        return
    rel = _rel(root, path)
    lines = _read_text(path).splitlines()
    start = next(
        (i for i, line in enumerate(lines) if line.startswith("## Complete DID index")),
        None,
    )
    if start is None:
        batch.add_quarantine(rel, "Complete DID index section not found")
        return
    table_lines: list[str] = []
    started = False
    for line in lines[start + 1 :]:
        if line.startswith("|"):
            started = True
            table_lines.append(line)
        elif started:
            break
    data_rows = []
    for line in table_lines:
        if re.match(r"^\|[\s:\-|]+\|$", line):
            continue
        cells = [c.strip() for c in line.strip().strip("|").split("|")]
        if len(cells) >= 5 and cells[0].lower() != "module":
            data_rows.append(cells[:5])
    seen: Counter[str] = Counter()
    count = 0
    for idx, (module_cell, did_cell, what, status, used) in enumerate(data_rows):
        module = module_cell.replace("`", "").strip()
        did_raw = did_cell.replace("`", "").strip()
        tokens = re.findall(r"\b[0-9A-Fa-f]{4}\b", did_raw)
        base_ident = f"22{tokens[0].upper()}" if tokens else f"ETRON_DID_{idx:02d}"
        seen[base_ident] += 1
        ident = base_ident
        if seen[base_ident] > 1:
            ident = f"{base_ident}_{idx:02d}"
            while seen[ident]:
                ident = f"{base_ident}_{idx:02d}_{seen[ident]}"
            seen[ident] += 1
        response = _module_response(module)
        extra = {
            "format": "audi_etron_findings_md",
            "row_index": idx,
            "module": module,
            "response_id": response,
            "did_spec": did_raw,
            "did_tokens": [t.upper() for t in tokens],
            "status": status,
            "used_for": used,
            "source_section": "Complete DID index",
            "vehicle": "Audi e-tron GT (J1) / Porsche Taycan",
        }
        row = {
            "kind": "wp24_audi_etron_gt_did",
            "identifier": ident,
            "name": what.strip() or f"e-tron GT DID {did_raw}",
            "description": f"{what.strip()} — {status}; used for: {used or 'n/a'}",
            "brand": "audi",
            "scope": "audi_etron_gt_j1",
            "header": module,
            "ecu": response,
            "formula": did_raw,
            "extra": extra,
        }
        _add(batch, "dids_pids", row, source=rel, license=LIC_CC_BY)
        count += 1
    _register(
        batch,
        rel,
        kind="wp24_audi_etron_findings_md",
        title="Audi e-tron GT OBD reference FINDINGS.md",
        license=LIC_CC_BY,
        records=count,
        notes=f"{count} DID index table rows (11-bit and 29-bit modules)",
    )
    batch.stats["etron_dids"] = {"rows": count}


# ---------------------------------------------------------------------------
# 4. vag-ecu-re 33 CSV / 9,279 data rows / 11 ECUs
# ---------------------------------------------------------------------------
_CAN_CSV_NAMES = {
    "can_descriptors.csv",
    "can_map.csv",
    "can_rx_buffers.csv",
    "can_signals.csv",
    "can_tx_buffers.csv",
    "can_rx_matrix.csv",
    "can_tx_matrix.csv",
    "can_id_vs_dbc.csv",
    "can_inventory.csv",
    "can_to_buffer.csv",
}


def _ingest_vag_ecu_re(batch: NormalizedBatch, root: Path) -> None:
    ecus_dir = root.joinpath(*BASE_REL, "vag-ecu-re", "ecus")
    if not ecus_dir.is_dir():
        batch.add_quarantine(_rel(root, ecus_dir), "missing vag-ecu-re/ecus")
        return
    csv_paths = sorted(ecus_dir.rglob("*.csv"))
    total_rows = 0
    can_rows_total = 0
    cal_rows_total = 0
    csv_files = 0
    ecu_names: set[str] = set()
    for path in csv_paths:
        rel_in = path.relative_to(ecus_dir).as_posix()
        parts = rel_in.split("/")
        ecu = parts[0]
        ecu_names.add(ecu)
        stem = path.stem
        rel = _rel(root, path)
        try:
            with path.open(encoding="utf-8-sig", errors="replace", newline="") as fh:
                reader = csv.reader(fh)
                all_rows = [r for r in reader if any(c.strip() for c in r)]
        except OSError as exc:
            batch.add_quarantine(rel, f"csv read error: {exc}")
            continue
        if not all_rows:
            batch.add_quarantine(rel, "empty CSV")
            continue
        header = [h.strip() for h in all_rows[0]]
        data_rows = all_rows[1:]
        stem_slug = _slug(f"{ecu}_{stem}")
        rows_here = 0
        for ridx, row in enumerate(data_rows, 1):
            mapping: dict[str, str] = {}
            for cidx, val in enumerate(row):
                key = header[cidx] if cidx < len(header) and header[cidx] else f"col{cidx}"
                mapping[key] = val
            content = json_compact(mapping)
            ident = f"{stem_slug}_R{ridx:05d}"
            mrow = {
                "kind": "vag_ecu_re_csv",
                "identifier": ident,
                "title": f"{ecu}/{stem} row {ridx}",
                "path": rel,
                "chars": len(content),
                "keywords": {"ecu": ecu, "csv": stem, "vag_group_shared": True},
                "content": content,
                "brand": "audi",
                "scope": f"vag_ecu_re_{ecu}",
                "extra": {
                    "format": "vag_ecu_re_csv_row",
                    "ecu": ecu,
                    "csv": rel_in,
                    "row_index": ridx,
                    "header": header,
                    "row": row,
                    "vag_group_shared": True,
                },
            }
            _add(batch, "manuals", mrow, source=rel, license=LIC_GITHUB)
            rows_here += 1

            if path.name in _CAN_CSV_NAMES:
                first_vals = [v.strip() for v in row if v.strip()]
                name = next(
                    (mapping[k] for k in ("name", "dbc_message", "message", "dbc_name", "can_id_hex", "can_id", "canid") if mapping.get(k)),
                    first_vals[0] if first_vals else ident,
                )
                crow = {
                    "kind": "wp24_vag_ecu_re_can",
                    "identifier": f"CAN_{stem_slug}_R{ridx:04d}",
                    "name": str(name).strip()[:200],
                    "bus": "CAN",
                    "dlc": _safe_int_text(next((mapping[k] for k in ("dlc", "len_bits") if mapping.get(k)), None)),
                    "period_ms": None,
                    "content": content[:2000],
                    "fields_json": mapping,
                    "brand": "audi",
                    "vehicle": f"VAG {ecu}",
                    "scope": "vag_ecu_re_can",
                    "extra": {
                        "format": "vag_ecu_re_can_csv_row",
                        "ecu": ecu,
                        "csv": rel_in,
                        "row_index": ridx,
                        "vag_group_shared": True,
                    },
                }
                _add(batch, "can_messages", crow, source=rel, license=LIC_GITHUB)
                can_rows_total += 1

            if path.name == "cal_objects.csv" and "med17" in rel_in:
                addr = str(mapping.get("addr") or "").strip()
                idx_val = str(mapping.get("index") or ridx).strip()
                did_ident = f"MED17_CAL_{idx_val}"
                if not re.fullmatch(r"[A-Z0-9_]+", did_ident.upper()):
                    did_ident = f"MED17_CAL_R{ridx:04d}"
                if seen_cal_dup(batch, did_ident):
                    did_ident = f"{did_ident}_{ridx}"
                drow = {
                    "kind": "wp24_vag_ecu_re_cal_object",
                    "identifier": did_ident.upper(),
                    "name": f"MED17 calibration object {idx_val}",
                    "description": f"addr={addr} size={mapping.get('size')} file_offset={mapping.get('file_offset')}",
                    "brand": "audi",
                    "scope": "vag_ecu_re_med17_cal",
                    "header": "CAL",
                    "ecu": "MED17",
                    "formula": f"addr={addr}",
                    "extra": {
                        "format": "vag_ecu_re_cal_objects",
                        "ecu": "med17",
                        "csv": rel_in,
                        "row": mapping,
                        "vag_group_shared": True,
                    },
                }
                _add(batch, "dids_pids", drow, source=rel, license=LIC_GITHUB)
                cal_rows_total += 1

            if path.name == "a2l_catalog.csv" and "simos85" in rel_in:
                map_name = str(mapping.get("name") or f"map_{ridx}").strip()
                base_ident = f"SIMOS85_A2L_{_slug(map_name)}"
                ident_d = base_ident
                bump = 2
                while seen_did_global(batch, ident_d):
                    ident_d = f"{base_ident}_{bump}"
                    bump += 1
                drow = {
                    "kind": "wp24_vag_ecu_re_a2l_map",
                    "identifier": ident_d.upper(),
                    "name": map_name,
                    "description": f"{mapping.get('kind', '')} rows={mapping.get('rows', '')} cols={mapping.get('cols', '')} cellbits={mapping.get('cellbits', '')}",
                    "brand": "audi",
                    "scope": "vag_ecu_re_simos85_a2l",
                    "header": "A2L",
                    "ecu": "SIMOS85",
                    "formula": f"addr={mapping.get('data_addr', '')}",
                    "extra": {
                        "format": "vag_ecu_re_a2l_catalog",
                        "ecu": "simos85",
                        "csv": rel_in,
                        "row": mapping,
                        "vag_group_shared": True,
                    },
                }
                _add(batch, "dids_pids", drow, source=rel, license=LIC_GITHUB)
        total_rows += len(data_rows)
        csv_files += 1
        _register(
            batch,
            rel,
            kind="vag_ecu_re_csv",
            title=f"vag-ecu-re {rel_in}",
            license=LIC_GITHUB,
            records=len(data_rows),
            notes=f"{len(data_rows)} data rows; ecu={ecu}",
        )
    all_ecus = sorted(p.name for p in ecus_dir.iterdir() if p.is_dir())
    batch.stats["vag_ecu_re"] = {
        "csv_files": csv_files,
        "data_rows": total_rows,
        "ecus": all_ecus,
        "csv_ecus": sorted(ecu_names),
        "can_messages": can_rows_total,
        "med17_cal_objects": cal_rows_total,
    }


def _safe_int_text(value: Any) -> int | None:
    if value is None:
        return None
    try:
        return int(float(str(value).strip()))
    except (ValueError, TypeError):
        return None


def _row_exists(batch: NormalizedBatch, table: str, identifier: str) -> bool:
    return any(r.get("identifier") == identifier for r in batch.rows[table])


def seen_did_global(batch: NormalizedBatch, identifier: str) -> bool:
    return _row_exists(batch, "dids_pids", identifier)


def seen_cal_dup(batch: NormalizedBatch, identifier: str) -> bool:
    return _row_exists(batch, "dids_pids", identifier.upper())


# ---------------------------------------------------------------------------
# 5. Simos18 XDF definitions (6 files / 753 tables + 28 constants)
# ---------------------------------------------------------------------------
def _local_tag(tag: str) -> str:
    return tag.rsplit("}", 1)[-1]


def _child_text(elem: ET.Element, name: str) -> str | None:
    for child in elem:
        if _local_tag(child.tag).lower() == name.lower():
            text = "".join(child.itertext()).strip()
            if text:
                return text
    return None


def _parse_xdf(path: Path, rel: str) -> tuple[list[dict[str, Any]], list[dict[str, Any]]]:
    root = ET.parse(path).getroot()
    stem_slug = _slug(path.stem)
    tables: list[dict[str, Any]] = []
    constants: list[dict[str, Any]] = []
    for el in root.iter():
        tag = _local_tag(el.tag).upper()
        if tag not in ("XDFTABLE", "XDFCONSTANT"):
            continue
        title = _child_text(el, "title") or _child_text(el, "description") or "unnamed"
        description = _child_text(el, "description") or ""
        categories: list[str] = []
        axes: list[dict[str, Any]] = []
        address = None
        for sub in el.iter():
            stag = _local_tag(sub.tag).upper()
            if stag == "CATEGORYMEM":
                cat = sub.get("category")
                if cat:
                    categories.append(cat)
            elif stag == "EMBEDDEDDATA":
                addr = sub.get("mmedaddress")
                if addr and address is None:
                    address = addr
            elif stag == "XDFAXIS":
                ax: dict[str, Any] = {"id": sub.get("id")}
                for desc in sub.iter():
                    if _local_tag(desc.tag).upper() == "EMBEDDEDDATA":
                        for k in (
                            "mmedaddress",
                            "mmedelementsizebits",
                            "mmedcolcount",
                            "mmedrowcount",
                            "mmedmajorstridebits",
                            "mmedminorstridebits",
                        ):
                            if desc.get(k) is not None:
                                ax[k] = desc.get(k)
                        if desc.get("mmedaddress") and address is None:
                            address = desc.get("mmedaddress")
                    elif _local_tag(desc.tag).lower() == "math" and desc.get("equation"):
                        ax["equation"] = desc.get("equation")
                axes.append(ax)
        unit = _child_text(el, "unit")
        eq = next((a.get("equation") for a in axes if a.get("equation")), None)
        if tag == "XDFTABLE":
            idx = len(tables) + 1
            tables.append(
                {
                    "index": idx,
                    "title": title,
                    "description": description,
                    "uniqueid": el.get("uniqueid"),
                    "flags": el.get("flags"),
                    "address": address,
                    "categories": categories,
                    "unit": unit,
                    "equation": eq,
                    "axes": axes,
                    "stem_slug": stem_slug,
                    "stem": path.stem,
                }
            )
        else:
            idx = len(constants) + 1
            constants.append(
                {
                    "index": idx,
                    "title": title,
                    "description": description,
                    "uniqueid": el.get("uniqueid"),
                    "address": address,
                    "categories": categories,
                    "unit": unit,
                    "equation": eq,
                    "stem_slug": stem_slug,
                    "stem": path.stem,
                }
            )
    return tables, constants


def _ingest_simos_xdf(batch: NormalizedBatch, root: Path) -> None:
    base = root.joinpath(*BASE_REL, "simos-definitions")
    if not base.is_dir():
        batch.add_quarantine(_rel(root, base), "missing simos-definitions")
        return
    xdfs = sorted(base.glob("*.xdf"))
    total_t = total_c = 0
    for path in xdfs:
        rel = _rel(root, path)
        try:
            tables, constants = _parse_xdf(path, rel)
        except Exception as exc:  # noqa: BLE001
            batch.add_quarantine(rel, f"xdf parse error: {type(exc).__name__}: {exc}")
            continue
        for t in tables:
            extra = {
                "format": "tunerpro_xdf_table",
                "file": rel,
                "file_stem": t["stem"],
                "uniqueid": t["uniqueid"],
                "flags": t["flags"],
                "address": t["address"],
                "categories": t["categories"],
                "equation": t["equation"],
                "axes": t["axes"],
                "subsystem": "simos18",
                "vag_group_shared": True,
            }
            formula_bits = []
            if t["address"]:
                formula_bits.append(f"addr={t['address']}")
            if t["equation"]:
                formula_bits.append(f"eq={t['equation']}")
            row = {
                "kind": "simos18_xdf_table",
                "identifier": f"{t['stem_slug']}_T{t['index']:03d}",
                "name": t["title"],
                "description": t["description"] or t["title"],
                "brand": "volkswagen",
                "scope": "simos18",
                "header": "XDF",
                "ecu": "SIMOS18",
                "unit": t["unit"],
                "formula": "; ".join(formula_bits) or None,
                "extra": extra,
            }
            _add(batch, "dids_pids", row, source=rel, license=LIC_GITHUB)
        for c in constants:
            extra = {
                "format": "tunerpro_xdf_constant",
                "file": rel,
                "file_stem": c["stem"],
                "uniqueid": c["uniqueid"],
                "address": c["address"],
                "categories": c["categories"],
                "equation": c["equation"],
                "subsystem": "simos18",
                "vag_group_shared": True,
            }
            formula_bits = []
            if c["address"]:
                formula_bits.append(f"addr={c['address']}")
            if c["equation"]:
                formula_bits.append(f"eq={c['equation']}")
            row = {
                "kind": "simos18_xdf_constant",
                "identifier": f"{c['stem_slug']}_C{c['index']:03d}",
                "name": c["title"],
                "description": c["description"] or c["title"],
                "brand": "volkswagen",
                "scope": "simos18",
                "header": "XDF",
                "ecu": "SIMOS18",
                "unit": c["unit"],
                "formula": "; ".join(formula_bits) or None,
                "extra": extra,
            }
            _add(batch, "dids_pids", row, source=rel, license=LIC_GITHUB)
        total_t += len(tables)
        total_c += len(constants)
        _register(
            batch,
            rel,
            kind="simos18_xdf",
            title=f"Simos18 TunerPro definition {path.name}",
            license=LIC_GITHUB,
            records=len(tables) + len(constants),
            notes=f"{len(tables)} tables + {len(constants)} constants",
        )
    batch.stats["simos_xdf"] = {
        "files": len(xdfs),
        "tables": total_t,
        "constants": total_c,
    }


# ---------------------------------------------------------------------------
# 6. Bosch ECU pinout catalog (110 ECU READMEs + 1 index = 111)
# ---------------------------------------------------------------------------
_PINOUT_BRAND_MAP = {
    "volkswagen": "volkswagen",
    "vokswagen": "volkswagen",
    "vw": "volkswagen",
    "audi": "audi",
    "skoda": "skoda",
    "seat": "seat",
    "porsche": "porsche",
    "bmw": "bmw",
    "mini": "mini",
    "mercedes benz": "mercedes",
    "amg": "mercedes",
    "maybach": "mercedes",
    "opel": "opel",
    "vauxhall": "opel",
    "holden": "holden",
    "chevrolet": "chevrolet",
    "fiat": "fiat",
    "alfa romeo": "alfaromeo",
    "lancia": "lancia",
    "jeep": "jeep",
    "citroen": "citroen",
    "peugeot": "peugeot",
    "renault": "renault",
    "volvo": "volvo",
    "ford": "ford",
    "honda": "honda",
    "toyota": "toyota",
    "hyundai": "hyundai",
    "kia": "kia",
    "mitsubishi": "mitsubishi",
    "nissan": "nissan",
    "suzuki": "suzuki",
    "mazda": "mazda",
    "land rover": "landrover",
    "range rover": "landrover",
    "jaguar": "jaguar",
    "iveco": "iveco",
    "daf": "daf",
    "man": "man",
    "ktm": "ktm",
    "chrysler": "chrysler",
    "mclaren": "mclaren",
    "mc laren": "mclaren",
    "penta": "volvo",
}


def _pinout_brand(folder_name: str) -> str:
    m = re.search(r"\(([^()]+)\)\s*$", folder_name)
    if not m:
        return "bosch"
    brand_raw = m.group(1).strip().lower()
    if brand_raw in _PINOUT_BRAND_MAP:
        return _PINOUT_BRAND_MAP[brand_raw]
    for key, val in _PINOUT_BRAND_MAP.items():
        if key in brand_raw:
            return val
    return re.sub(r"[^a-z0-9]+", "", brand_raw) or "bosch"


def _ingest_bosch_pinout(batch: NormalizedBatch, root: Path) -> None:
    base = root.joinpath(*BASE_REL, "bosch-ecu-pinout")
    if not base.is_dir():
        batch.add_quarantine(_rel(root, base), "missing bosch-ecu-pinout")
        return
    index = base / "README.md"
    manual_count = 0
    ecu_count = 0
    used_ids: Counter[str] = Counter()
    if index.is_file():
        rel = _rel(root, index)
        content = _read_text(index)[:100000]
        row = {
            "kind": "bosch_ecu_pinout_index",
            "identifier": "BOSCH_ECU_PINOUT_INDEX",
            "title": "Bosch ECU Pinout catalog index",
            "path": rel,
            "chars": len(content),
            "keywords": {"pinout": True, "bosch": True, "index": True},
            "content": content,
            "brand": "bosch",
            "scope": "bosch_ecu_pinout",
            "extra": {"format": "ecu_pinout_index", "folder": "bosch-ecu-pinout"},
        }
        _add(batch, "manuals", row, source=rel, license=LIC_GITHUB)
        _register(
            batch,
            rel,
            kind="bosch_ecu_pinout_index",
            title="Bosch ECU pinout catalog index",
            license=LIC_GITHUB,
            records=1,
        )
        manual_count += 1

    for folder in sorted(p for p in base.iterdir() if p.is_dir()):
        readme = folder / "README.md"
        if not readme.is_file():
            continue
        rel = _rel(root, readme)
        folder_name = folder.name
        base_ident = _slug(folder_name)
        used_ids[base_ident] += 1
        ident = base_ident
        if used_ids[base_ident] > 1:
            ident = f"{base_ident}_{used_ids[base_ident]}"
        text = _read_text(readme)
        title = next((ln.lstrip("# ").strip() for ln in text.splitlines() if ln.startswith("# ")), folder_name)
        brand = _pinout_brand(folder_name)
        content = text[:100000]
        m = re.match(r"^(Bosch\s+.+?)(?:\s+pinout.*)?$", title)
        ecu_name = m.group(1).strip() if m else folder_name
        extra = {
            "format": "bosch_ecu_pinout_md",
            "folder": folder_name,
            "ecu_name": ecu_name,
            "brand": brand,
            "aliases": ["vauxhall"] if brand == "opel" else [],
            "vag_group_shared": brand in ("volkswagen", "audi", "skoda", "seat", "porsche"),
        }
        manual_row = {
            "kind": "bosch_ecu_pinout",
            "identifier": ident,
            "title": title,
            "path": rel,
            "chars": len(content),
            "keywords": {"pinout": True, "bosch": True, "ecu": ecu_name},
            "content": content,
            "brand": brand,
            "scope": "bosch_ecu_pinout",
            "extra": extra,
        }
        _add(batch, "manuals", manual_row, source=rel, license=LIC_GITHUB)
        ecu_row = {
            "kind": "bosch_ecu_pinout",
            "identifier": ident,
            "name": ecu_name,
            "brand": brand,
            "scope": "bosch_ecu_pinout",
            "platform": folder_name,
            "protocol": "bench/connector pinout",
            "aliases": ["vauxhall"] if brand == "opel" else [],
            "keys": {"connector": "README.md"},
            "extra": extra,
        }
        _add(batch, "ecus", ecu_row, source=rel, license=LIC_GITHUB)
        _register(
            batch,
            rel,
            kind="bosch_ecu_pinout_md",
            title=f"Bosch ECU pinout {folder_name}",
            license=LIC_GITHUB,
            records=2,
            notes="ECU connector pinout README (manuals + ecus reference rows)",
        )
        manual_count += 1
        ecu_count += 1
    batch.stats["bosch_pinout"] = {
        "manuals_rows": manual_count,
        "ecu_rows": ecu_count,
        "pinout_folders": ecu_count,
    }


# ---------------------------------------------------------------------------
# 7. Audi MLB-Evo LIN + TCU FRF/SGO unpacker references
# ---------------------------------------------------------------------------
def _add_ref_doc(
    batch: NormalizedBatch,
    root: Path,
    path: Path,
    *,
    kind: str,
    identifier: str,
    brand: str,
    scope: str,
    license: str,
    keywords: dict[str, Any],
    source_kind: str,
    max_chars: int = 100000,
) -> bool:
    if not path.is_file():
        return False
    rel = _rel(root, path)
    text = _read_text(path)
    content = text[:max_chars]
    row = {
        "kind": kind,
        "identifier": identifier.upper(),
        "title": path.name,
        "path": rel,
        "chars": len(content),
        "keywords": keywords,
        "content": content,
        "brand": brand,
        "scope": scope,
        "extra": {
            "format": "reference_text",
            "rel_path": rel,
            "full_chars": len(text),
            "truncated": len(text) > max_chars,
        },
    }
    _add(batch, "manuals", row, source=rel, license=license)
    _register(
        batch,
        rel,
        kind=source_kind,
        title=path.name,
        license=license,
        records=1,
        notes=f"reference text indexed ({len(content)} chars)",
    )
    return True


def _ingest_reference_repos(batch: NormalizedBatch, root: Path) -> None:
    # Audi MLB-Evo LIN
    lin_base = root.joinpath(*BASE_REL, "audi-mlb-evo-lin")
    lin_files = [
        lin_base / "README.md",
        lin_base / "e791-switch-panel" / "README.md",
        lin_base / "e791-switch-panel" / "connection.md",
        lin_base / "e791-switch-panel" / "protocol.md",
        lin_base / "e791-switch-panel" / "rolling-counter.md",
    ]
    lin_count = 0
    for path in lin_files:
        if _add_ref_doc(
            batch,
            root,
            path,
            kind="audi_mlb_evo_lin_ref",
            identifier=_slug(path.relative_to(lin_base).as_posix().replace(".md", "")),
            brand="audi",
            scope="audi_mlb_evo_b9_lin",
            license=LIC_CC_BY_SA,
            keywords={"lin": True, "e791": True, "mlb_evo": True, "j519": True},
            source_kind="audi_mlb_evo_lin_md",
        ):
            lin_count += 1
    batch.stats["audi_mlb_evo_lin"] = {"docs": lin_count}

    # VAG TCU FRF/SGO unpacker
    tcu_base = root.joinpath(*BASE_REL, "tcu-frf-sgo-unpacker")
    tcu_count = 0
    if tcu_base.is_dir():
        text_files = []
        for p in sorted(tcu_base.rglob("*")):
            if not p.is_file() or any(part in (".git", "__pycache__") for part in p.parts):
                continue
            if p.suffix.lower() in (".py", ".c", ".md"):
                text_files.append(p)
        for path in text_files:
            if _add_ref_doc(
                batch,
                root,
                path,
                kind="vag_tcu_unpacker_ref",
                identifier="TCU_UNPACKER_" + _slug(path.relative_to(tcu_base).as_posix().rsplit(".", 1)[0]),
                brand="volkswagen",
                scope="vag_tcu_frf_sgo",
                license=LIC_MIT,
                keywords={"tcu": True, "frf": True, "sgo": True, "dsg": True},
                source_kind="vag_tcu_unpacker_text",
            ):
                tcu_count += 1
    batch.stats["tcu_frf_sgo_unpacker"] = {"files": tcu_count}


# ---------------------------------------------------------------------------
# Entry point & selftest
# ---------------------------------------------------------------------------
def ingest(data_root: Path | str | None = None) -> NormalizedBatch:
    root = resolve_data_root(data_root)
    batch = NormalizedBatch(MODULE)
    _ingest_ssp_manifest(batch, root)
    _ingest_octy_ea288(batch, root)
    _ingest_etron_dids(batch, root)
    _ingest_vag_ecu_re(batch, root)
    _ingest_simos_xdf(batch, root)
    _ingest_bosch_pinout(batch, root)
    _ingest_reference_repos(batch, root)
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
    manuals = rows["manuals"]
    dids = rows["dids_pids"]
    can = rows["can_messages"]
    ecus = rows["ecus"]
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

    # VAG modern SSP manifest
    ssp = [r for r in manuals if r["kind"] == "vag_ssp_modern_pdf"]
    assert len(ssp) == 29, f"SSP rows {len(ssp)} != 29"
    assert len({r["identifier"] for r in ssp}) == 29
    assert all(r["confidence"] == "oem_manual" for r in ssp)
    s390 = next(r for r in ssp if r["identifier"] == "SSP-390")
    assert "DQ200" in s390["title"]
    assert s390["path"].endswith("ssp_390_en.pdf")
    assert (data_root / s390["path"][len("data/") :]).is_file()

    # Škoda EA288 DIDs
    octy = [r for r in dids if r["kind"] == "wp24_skoda_ea288_uds_did"]
    assert len(octy) == 26, f"Octy DIDs {len(octy)} != 26"
    assert len({r["identifier"] for r in octy}) == 26
    assert all(r["brand"] == "skoda" and r["header"] == "7E0" and r["ecu"] == "7E8" for r in octy)
    o_soot = next(r for r in octy if r["identifier"] == "22114F")
    assert o_soot["name"] == "Soot Calc" and o_soot["formula"] == "raw / 100"
    o_dp = next(r for r in octy if r["identifier"] == "2214F5")
    assert o_dp["name"] == "DPF dP" and o_dp["formula"] == "raw / 10"
    o_boost = next(r for r in octy if r["identifier"] == "22181A")
    assert "0.25" in o_boost["formula"]
    assert batch.stats["octy_ea288"]["rows"] == 26
    assert batch.stats["octy_ea288"]["pico_overlap"] >= 20

    # Audi e-tron GT
    etron = [r for r in dids if r["kind"] == "wp24_audi_etron_gt_did"]
    assert len(etron) == 40, f"e-tron DIDs {len(etron)} != 40"
    assert len({r["identifier"] for r in etron}) == 40
    assert all(r["brand"] == "audi" for r in etron)
    e_115b = next(r for r in etron if r["identifier"] == "22115B")
    assert e_115b["name"] == "Vehicle speed"
    assert e_115b["header"] == "7E0" and e_115b["ecu"] == "7E8"
    e_susp = next(r for r in etron if r["header"] == "17FC0080")
    assert e_susp["ecu"] == "17FE0080"

    # vag-ecu-re
    ecu_re_sources = [k for k, v in batch.sources.items() if v.get("kind") == "vag_ecu_re_csv"]
    assert len(ecu_re_sources) == 33, f"vag-ecu-re CSV sources {len(ecu_re_sources)} != 33"
    st = batch.stats["vag_ecu_re"]
    assert st["csv_files"] == 33 and st["data_rows"] == 9279, st
    assert len(st["ecus"]) == 11, st
    ecu_manual = [r for r in manuals if r["kind"] == "vag_ecu_re_csv"]
    assert len(ecu_manual) == 9279, f"vag-ecu-re manual rows {len(ecu_manual)} != 9279"
    assert st["can_messages"] > 500, st
    assert st["med17_cal_objects"] == 971, st
    vag_can = [r for r in can if r["kind"] == "wp24_vag_ecu_re_can"]
    assert len(vag_can) == st["can_messages"]
    cal_rows = [r for r in dids if r["kind"] == "wp24_vag_ecu_re_cal_object"]
    assert len(cal_rows) == 971
    a2l_rows = [r for r in dids if r["kind"] == "wp24_vag_ecu_re_a2l_map"]
    assert len(a2l_rows) == 69

    # Simos18 XDF
    xdf_sources = [k for k, v in batch.sources.items() if v.get("kind") == "simos18_xdf"]
    assert len(xdf_sources) == 6, f"XDF sources {len(xdf_sources)} != 6"
    st_xdf = batch.stats["simos_xdf"]
    assert st_xdf == {"files": 6, "tables": 753, "constants": 28}, st_xdf
    xdf_tables = [r for r in dids if r["kind"] == "simos18_xdf_table"]
    xdf_const = [r for r in dids if r["kind"] == "simos18_xdf_constant"]
    assert len(xdf_tables) == 753 and len(xdf_const) == 28
    assert all(r["brand"] == "volkswagen" and r["scope"] == "simos18" for r in xdf_tables + xdf_const)

    # Bosch pinout
    pinout_manuals = [r for r in manuals if r["kind"] == "bosch_ecu_pinout"]
    pinout_index = [r for r in manuals if r["kind"] == "bosch_ecu_pinout_index"]
    pinout_ecus = [r for r in ecus if r["kind"] == "bosch_ecu_pinout"]
    assert len(pinout_manuals) == 110, f"pinout manual rows {len(pinout_manuals)} != 110"
    assert len(pinout_index) == 1
    assert len(pinout_manuals) + len(pinout_index) == 111
    assert len(pinout_ecus) == 110
    assert len({r["identifier"] for r in pinout_ecus}) == 110
    vag_brands = {"volkswagen", "audi", "skoda", "seat", "porsche"}
    vag_pin = [r for r in pinout_ecus if r["brand"] in vag_brands]
    assert len(vag_pin) >= 30, f"VAG pinout rows {len(vag_pin)}"
    assert any(r["brand"] == "skoda" for r in pinout_ecus)
    assert any(r["brand"] == "opel" for r in pinout_ecus)

    # Reference repos
    lin = [r for r in manuals if r["kind"] == "audi_mlb_evo_lin_ref"]
    assert len(lin) == 5, f"LIN docs {len(lin)} != 5"
    assert any(r["identifier"] == "E791_SWITCH_PANEL_PROTOCOL" for r in lin)
    tcu = [r for r in manuals if r["kind"] == "vag_tcu_unpacker_ref"]
    assert len(tcu) >= 20, f"TCU docs {len(tcu)}"
    assert any(r["identifier"].endswith("SGO_UNPACK") for r in tcu)
    assert all(r["license"] == LIC_MIT for r in tcu)

    # Expected source count: 1 manifest + 2 ino + 1 etron + 33 csv + 6 xdf
    # + 111 pinout readmes + 5 lin docs + tcu text files
    expected_min = 1 + 2 + 1 + 33 + 6 + 111 + 5 + 20
    assert len(batch.sources) >= expected_min, f"sources {len(batch.sources)} < {expected_min}"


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
