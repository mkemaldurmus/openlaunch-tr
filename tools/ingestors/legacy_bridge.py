#!/usr/bin/env python3
"""WP18-B supplemental ingestor for remaining structured local datasets.

Indexes the legacy/Rust-only data folders that the generic auto-sniffer does
not parse deeply (CanZE/ZoeWeb CSV sets, Alfa Giulia/Stelvio Car Scanner PIDs,
Multiecuscan vehicle list, FCA Pacifica OBD dataset, Stellantis Messer BSI
config, Tata Nexon EV PIDs/CSP, VAG community coding JSON snapshots, Ford
Powerstroke OBD2Core YAML). Every row keeps provenance (source/license/
confidence) and ``vehicle_verified=0``. Read-only; stdlib only; no network.
"""

from __future__ import annotations

import csv
import io
import json
import re
import sys
from pathlib import Path

try:
    from .common import NormalizedBatch, resolve_data_root, selftest_cli
except ImportError:  # pragma: no cover
    from common import NormalizedBatch, resolve_data_root, selftest_cli

MODULE = "legacy_bridge"
CONF = "imported_unverified"


def _read_text(path: Path) -> str:
    try:
        return path.read_text(encoding="utf-8-sig")
    except UnicodeDecodeError:
        return path.read_text(encoding="utf-8", errors="replace")


def _license_near(path: Path, default: str = "unspecified") -> str:
    """Inspect local LICENSE files near a dataset path for a license hint."""
    cur = path if path.is_dir() else path.parent
    for _ in range(4):
        for name in ("LICENSE", "LICENSE.md", "LICENSE.txt", "LICENSE-gpl.txt", "COPYING", "COPYING.md"):
            f = cur / name
            if f.is_file():
                try:
                    text = f.read_text(encoding="utf-8", errors="replace")[:6000]
                except OSError:
                    continue
                low = text.lower()
                if "apache license" in low or "apache-2.0" in low:
                    return "Apache-2.0"
                if "gnu lesser general public license" in low:
                    return "LGPL-3.0" if "version 3" in low else "LGPL-2.1"
                if "gnu general public license" in low:
                    return "GPL-3.0" if "version 3" in low else "GPL-2.0"
                if "mit license" in low or "permission is hereby granted, free of charge" in low:
                    return "MIT"
                if "this is free and unencumbered software released into the public domain" in low:
                    return "Unlicense"
        if cur.parent == cur:
            break
        cur = cur.parent
    return default


def _brand_from_text(text: str, default: str = "generic") -> str:
    low = (text or "").lower()
    aliases = [
        ("alfa romeo", "alfaromeo"), ("alfa-romeo", "alfaromeo"), ("alfaromeo", "alfaromeo"),
        ("land rover", "landrover"), ("mercedes-benz", "mercedes"), ("mercedes benz", "mercedes"),
        ("citroen", "citroen"), ("citroën", "citroen"), ("peugeot", "peugeot"),
        ("renault", "renault"), ("dacia", "dacia"), ("ford", "ford"), ("mazda", "mazda"),
        ("toyota", "toyota"), ("honda", "honda"), ("nissan", "nissan"),
        ("hyundai", "hyundai"), ("kia", "kia"), ("fiat", "fiat"), ("lancia", "lancia"),
        ("jeep", "jeep"), ("dodge", "dodge"), ("chrysler", "chrysler"), ("ram", "ram"),
        ("maserati", "maserati"), ("vw", "volkswagen"), ("volkswagen", "volkswagen"),
        ("audi", "audi"), ("seat", "seat"), ("skoda", "skoda"), ("cupra", "cupra"),
        ("bmw", "bmw"), ("mini", "mini"), ("tata", "tata"), ("mg", "mg"), ("byd", "byd"),
        ("opel", "opel"), ("vauxhall", "opel"), ("chevrolet", "chevrolet"), ("gm", "gm"),
        ("suzuki", "suzuki"), ("subaru", "subaru"), ("mitsubishi", "mitsubishi"),
        ("volvo", "volvo"), ("porsche", "porsche"), ("lexus", "lexus"), ("smart", "smart"),
    ]
    for needle, brand in aliases:
        if needle in low:
            return brand
    return default


# ---------------------------------------------------------------------------
# CanZE / ZoeWeb CSV corpora
# ---------------------------------------------------------------------------
def _ingest_canze_tree(
    batch: NormalizedBatch,
    data_root: Path,
    rel_dir: str,
    *,
    brand_default: str,
    scope_prefix: str,
    kind_prefix: str,
    license_name: str,
) -> int:
    base = data_root / rel_dir
    if not base.is_dir():
        return 0
    rows_added = 0
    files_used = 0
    # Model dirs are immediate children which contain CSV files.
    model_dirs = [p for p in sorted(base.iterdir()) if p.is_dir() and not p.name.startswith(".")]
    if any(base.glob("*.csv")):
        model_dirs = [base] + model_dirs
    for model_dir in model_dirs:
        model = model_dir.name if model_dir != base else base.name
        brand = "dacia" if "spring" in model.lower() else brand_default
        csvs = sorted(model_dir.glob("*.csv"))
        if not csvs:
            continue
        for path in csvs:
            name = path.name
            low = name.lower()
            try:
                text = _read_text(path)
            except OSError:
                batch.add_quarantine(path.relative_to(data_root.parent).as_posix(), "read error")
                continue
            rel_src = "data/" + path.relative_to(data_root).as_posix()
            added_here = 0
            if low.endswith("_dtcs.csv") or low == "_dtcs.csv":
                ecu = name[: -len("_Dtcs.csv")] if name.endswith("_Dtcs.csv") else "ALL"
                rows = []
                for line in text.splitlines():
                    line = line.strip()
                    if not line or line.startswith("#"):
                        continue
                    parts = line.split(",", 1)
                    if len(parts) != 2:
                        continue
                    code, desc = parts[0].strip(), parts[1].strip()
                    if not code or not desc:
                        continue
                    rows.append({
                        "code": code.upper(),
                        "brand": brand,
                        "scope": f"{scope_prefix}:{model}:{ecu}",
                        "title": desc,
                        "description": desc,
                        "system": ecu,
                        "extra": {"format": f"{kind_prefix}_dtc", "file": rel_src, "ecu": ecu},
                    })
                if rows:
                    batch.add_rows("dtcs", rows, source=rel_src, license=license_name, confidence=CONF)
                    added_here += len(rows)
            elif low.endswith("_fields.csv") or low == "_fields.csv":
                rows = []
                reader = csv.reader(io.StringIO(text))
                for idx, cols in enumerate(reader):
                    if not cols:
                        continue
                    joined = ",".join(cols).strip()
                    if not joined or joined.startswith("#"):
                        continue
                    if len(cols) < 2:
                        continue
                    # Skip header row if present.
                    if cols[0].strip().lower() in ("sid", "field", "signal"):
                        continue
                    frame = cols[1].strip() if len(cols) > 1 else ""
                    start_bit = cols[2].strip() if len(cols) > 2 else ""
                    end_bit = cols[3].strip() if len(cols) > 3 else ""
                    resolution = cols[4].strip() if len(cols) > 4 else ""
                    offset = cols[5].strip() if len(cols) > 5 else ""
                    unit = cols[7].strip() if len(cols) > 7 else ""
                    sig = cols[-1].strip() if cols[-1].strip() else (cols[0].strip() or f"FIELD_{idx}")
                    if not frame and not sig:
                        continue
                    ident = f"{scope_prefix}:{model}:{sig}"
                    formula = ""
                    if resolution or offset:
                        formula = f"(raw * {resolution or '1'}) + {offset or '0'}"
                    rows.append({
                        "kind": f"{kind_prefix}_field",
                        "identifier": ident,
                        "name": sig,
                        "description": joined,
                        "brand": brand,
                        "scope": f"{scope_prefix}:{model}",
                        "header": frame,
                        "unit": unit or None,
                        "formula": formula or None,
                        "extra": {
                            "format": f"{kind_prefix}_field",
                            "file": rel_src,
                            "start_bit": start_bit,
                            "end_bit": end_bit,
                            "resolution": resolution,
                            "offset": offset,
                            "raw_columns": cols,
                        },
                    })
                if rows:
                    batch.add_rows("dids_pids", rows, source=rel_src, license=license_name, confidence=CONF)
                    added_here += len(rows)
            elif low.endswith("_frames.csv") or low == "_frames.csv":
                rows = []
                for line in text.splitlines():
                    line = line.strip()
                    if not line or line.startswith("#"):
                        continue
                    cols = [c.strip() for c in next(csv.reader([line]))]
                    if not cols or not cols[0]:
                        continue
                    frame = cols[0]
                    ecu = cols[-1] if len(cols) > 1 else ""
                    interval = cols[1] if len(cols) > 1 else ""
                    rows.append({
                        "kind": f"{kind_prefix}_frame",
                        "identifier": f"{scope_prefix}:{model}:{frame}",
                        "name": ecu or f"CAN frame {frame}",
                        "brand": brand,
                        "vehicle": model,
                        "bus": model,
                        "dlc": None,
                        "period_ms": interval or None,
                        "content": line,
                        "fields_json": {"ecu": ecu, "intervals": cols[1:-1]},
                        "scope": f"{scope_prefix}:{model}",
                        "extra": {"format": f"{kind_prefix}_frame", "file": rel_src},
                    })
                if rows:
                    batch.add_rows("can_messages", rows, source=rel_src, license=license_name, confidence=CONF)
                    added_here += len(rows)
            elif low.endswith("_ecus.csv") or low == "_ecus.csv":
                rows = []
                for line in text.splitlines():
                    line = line.strip()
                    if not line or line.startswith("#"):
                        continue
                    cols = [c.strip() for c in next(csv.reader([line]))]
                    if len(cols) < 2:
                        continue
                    ecu_name = cols[0]
                    if not ecu_name:
                        continue
                    addr = cols[1] if len(cols) > 1 else ""
                    rows.append({
                        "kind": f"{kind_prefix}_ecu",
                        "identifier": f"{scope_prefix}:{model}:{ecu_name}",
                        "name": ecu_name,
                        "brand": brand,
                        "scope": f"{scope_prefix}:{model}",
                        "platform": model,
                        "vehicle": model,
                        "tx_id": addr or None,
                        "extra": {"format": f"{kind_prefix}_ecu", "file": rel_src, "columns": cols},
                    })
                if rows:
                    batch.add_rows("ecus", rows, source=rel_src, license=license_name, confidence=CONF)
                    added_here += len(rows)
            elif low.endswith("_tests.csv") or low == "_tests.csv":
                rows = []
                for line in text.splitlines():
                    line = line.strip()
                    if not line or line.startswith("#"):
                        continue
                    cols = [c.strip() for c in next(csv.reader([line]))]
                    if not cols or not cols[0]:
                        continue
                    test_name = cols[0]
                    rows.append({
                        "kind": f"{kind_prefix}_test",
                        "identifier": f"{scope_prefix}:{model}:{test_name}",
                        "name": test_name,
                        "description": line,
                        "brand": brand,
                        "scope": f"{scope_prefix}:{model}",
                        "options": ";".join(cols[1:])[:1000] or None,
                        "procedure": "read_only_reference",
                        "extra": {"format": f"{kind_prefix}_test", "file": rel_src, "columns": cols},
                    })
                if rows:
                    batch.add_rows("routines", rows, source=rel_src, license=license_name, confidence=CONF)
                    added_here += len(rows)
            if added_here:
                batch.add_source(
                    rel_src,
                    kind=f"{kind_prefix}_csv",
                    title=f"{kind_prefix} {model}/{name}",
                    license=license_name,
                    confidence=CONF,
                    records=added_here,
                )
                files_used += 1
                rows_added += added_here
    return rows_added


def ingest_canze(batch: NormalizedBatch, data_root: Path) -> None:
    base = data_root / "renault/canze"
    if not base.is_dir():
        return
    lic = _license_near(base, "GPL-3.0")
    n = _ingest_canze_tree(
        batch, data_root, "renault/canze",
        brand_default="renault", scope_prefix="canze",
        kind_prefix="canze", license_name=lic,
    )
    if n:
        lic_file = base / "LICENSE-gpl.txt"
        rel = "data/" + lic_file.relative_to(data_root).as_posix() if lic_file.is_file() else None
        if rel:
            batch.add_source(rel, kind="license", title="CanZE GPL license", license=lic,
                             confidence=CONF, records=0)


def ingest_zoeweb(batch: NormalizedBatch, data_root: Path) -> None:
    base = data_root / "ev/zoeweb"
    assets = base / "assets"
    if not assets.is_dir():
        return
    lic = _license_near(base, "GPL-3.0")
    n = _ingest_canze_tree(
        batch, data_root, "ev/zoeweb/assets",
        brand_default="renault", scope_prefix="zoeweb",
        kind_prefix="zoeweb", license_name=lic,
    )
    if n:
        lic_file = base / "LICENSE"
        if lic_file.is_file():
            rel = "data/" + lic_file.relative_to(data_root).as_posix()
            batch.add_source(rel, kind="license", title="ZoeWeb license", license=lic,
                             confidence=CONF, records=0)


# ---------------------------------------------------------------------------
# Alfa Romeo Giulia / Stelvio Car Scanner PIDs
# ---------------------------------------------------------------------------
def ingest_alfa_pids(batch: NormalizedBatch, data_root: Path) -> None:
    base = data_root / "stellantis/alfa-giulia-stelvio-pids"
    if not base.is_dir():
        return
    lic = _license_near(base, "unspecified")
    total = 0
    csv_path = base / "custompids.csv"
    if csv_path.is_file():
        text = _read_text(csv_path)
        rel = "data/" + csv_path.relative_to(data_root).as_posix()
        rows = []
        reader = csv.reader(io.StringIO(text), delimiter=";")
        header = None
        for idx, cols in enumerate(reader):
            if not cols or not any(c.strip() for c in cols):
                continue
            if header is None and "command id" in ",".join(cols).lower():
                header = [c.strip().lower() for c in cols]
                continue
            if len(cols) < 4:
                continue
            long_desc = cols[0].strip()
            short = cols[1].strip() if len(cols) > 1 else ""
            hdr = cols[2].strip() if len(cols) > 2 else ""
            pid = cols[3].strip() if len(cols) > 3 else ""
            formula = cols[4].strip() if len(cols) > 4 else ""
            unit = cols[5].strip() if len(cols) > 5 else ""
            maxv = cols[6].strip() if len(cols) > 6 else ""
            minv = cols[7].strip() if len(cols) > 7 else ""
            if not pid:
                continue
            rows.append({
                "kind": "alfa_carscanner_pid",
                "identifier": f"{hdr}:{pid}:{idx}",
                "name": long_desc or short or pid,
                "description": short or long_desc,
                "brand": "alfaromeo",
                "scope": "alfa_giulia_stelvio",
                "header": hdr or None,
                "unit": unit or None,
                "formula": formula or None,
                "min_value": minv or None,
                "max_value": maxv or None,
                "extra": {
                    "format": "carscanner_custompids_csv",
                    "pid": pid,
                    "short_name": short,
                    "file": rel,
                },
            })
        if rows:
            batch.add_rows("dids_pids", rows, source=rel, license=lic, confidence=CONF)
            batch.add_source(rel, kind="carscanner_custompids_csv",
                             title="Alfa Romeo Giulia/Stelvio Car Scanner PIDs",
                             license=lic, confidence=CONF, records=len(rows))
            total += len(rows)
    csp_path = base / "custompids.csp"
    if csp_path.is_file():
        rel = "data/" + csp_path.relative_to(data_root).as_posix()
        rows = []
        try:
            data = json.loads(_read_text(csp_path))
            if isinstance(data, list):
                for idx, item in enumerate(data):
                    if not isinstance(item, dict):
                        continue
                    cmd = str(item.get("CMD") or "").strip()
                    if not cmd:
                        continue
                    hdr = str(item.get("HDR") or "").strip()
                    name = str(item.get("NM") or item.get("SNM") or cmd).strip()
                    rows.append({
                        "kind": "alfa_carscanner_pid",
                        "identifier": f"{hdr}:{cmd}:{idx}",
                        "name": name,
                        "description": str(item.get("SNM") or name),
                        "brand": "alfaromeo",
                        "scope": "alfa_giulia_stelvio",
                        "header": hdr or None,
                        "formula": str(item.get("FR") or "") or None,
                        "unit": str(item.get("UN")) if item.get("UN") is not None else None,
                        "min_value": str(item.get("MIN")) if item.get("MIN") is not None else None,
                        "max_value": str(item.get("MAX")) if item.get("MAX") is not None else None,
                        "extra": {"format": "carscanner_csp", "cmd": cmd, "file": rel},
                    })
        except Exception:
            batch.add_quarantine(rel, "custompids.csp parse error")
        if rows:
            batch.add_rows("dids_pids", rows, source=rel, license=lic, confidence=CONF)
            batch.add_source(rel, kind="carscanner_csp",
                             title="Alfa Romeo Giulia/Stelvio Car Scanner CSP",
                             license=lic, confidence=CONF, records=len(rows))
            total += len(rows)
    if total == 0:
        for f in sorted(base.glob("*.md")):
            rel = "data/" + f.relative_to(data_root).as_posix()
            text = _read_text(f)
            row = {
                "kind": "alfa_pids_readme",
                "identifier": f"ALFA_PIDS:{f.stem}",
                "title": "Alfa Romeo Giulia/Stelvio PIDs README",
                "path": rel,
                "chars": len(text),
                "content": text[:100000],
                "brand": "alfaromeo",
                "scope": "alfa_giulia_stelvio",
                "extra": {"format": "readme", "file": rel},
            }
            batch.add_row("manuals", row, source=rel, license=lic, confidence=CONF)
            batch.add_source(rel, kind="readme", title=row["title"], license=lic,
                             confidence=CONF, records=1)


# ---------------------------------------------------------------------------
# Multiecuscan supported vehicles
# ---------------------------------------------------------------------------
def ingest_multiecuscan(batch: NormalizedBatch, data_root: Path) -> None:
    base = data_root / "stellantis/multiecuscan"
    path = base / "supported_vehicles.json"
    if not path.is_file():
        return
    rel = "data/" + path.relative_to(data_root).as_posix()
    lic = _license_near(base, "unspecified")
    try:
        data = json.loads(_read_text(path))
    except Exception:
        batch.add_quarantine(rel, "supported_vehicles.json parse error")
        return
    vehicles = data.get("vehicles") if isinstance(data, dict) else data
    if not isinstance(vehicles, list):
        return
    rows = []
    for idx, item in enumerate(vehicles):
        if not isinstance(item, dict):
            continue
        name = str(item.get("vehicle") or "").strip()
        if not name or name.lower() in ("home", "forum"):
            continue
        ecus_raw = str(item.get("ecus_raw") or "")
        brand = _brand_from_text(name)
        rows.append({
            "kind": "multiecuscan_vehicle",
            "identifier": f"MES:{name}:{idx}",
            "name": name,
            "brand": brand,
            "scope": "multiecuscan",
            "vehicle": name,
            "extra": {"format": "multiecuscan_supported_vehicles", "ecus_raw": ecus_raw, "file": rel},
        })
    if rows:
        batch.add_rows("ecus", rows, source=rel, license=lic, confidence=CONF)
        batch.add_source(rel, kind="multiecuscan_supported_vehicles",
                         title="Multiecuscan supported vehicles list",
                         license=lic, confidence=CONF, records=len(rows))


# ---------------------------------------------------------------------------
# FCA Pacifica OBD dataset
# ---------------------------------------------------------------------------
def ingest_fca_pacifica(batch: NormalizedBatch, data_root: Path) -> None:
    base = data_root / "stellantis/fca-ecu"
    path = base / "pacifica-obd/pacifica.json"
    if not path.is_file():
        return
    rel = "data/" + path.relative_to(data_root).as_posix()
    lic = _license_near(path.parent, "unspecified")
    try:
        data = json.loads(_read_text(path))
    except Exception:
        batch.add_quarantine(rel, "pacifica.json parse error")
        return
    if not isinstance(data, dict):
        return
    platform = str(data.get("platform") or "pacifica")
    scope = "pacifica"
    counts = {"ecus": 0, "dids_pids": 0, "dtcs": 0, "proxi_coding": 0, "seedkey_refs": 0}

    # Modules -> ecus
    modules = data.get("modules") or []
    rows = []
    seen = set()
    for idx, mod in enumerate(modules if isinstance(modules, list) else []):
        if not isinstance(mod, dict):
            continue
        name = str(mod.get("name") or mod.get("ecu") or f"module_{idx}").strip()
        ident = str(mod.get("ecu") or name)
        key = (ident, idx)
        rows.append({
            "kind": "fca_pacifica_module",
            "identifier": f"{scope}:{ident}:{idx}",
            "name": name,
            "brand": "chrysler",
            "scope": scope,
            "platform": platform,
            "vehicle": "Pacifica",
            "tx_id": str(mod.get("request")) if mod.get("request") not in (None, "") else None,
            "rx_id": str(mod.get("response")) if mod.get("response") not in (None, "") else None,
            "protocol": str(mod.get("bus") or mod.get("inittype") or "") or None,
            "extra": {"format": "fca_pacifica_module", "module": mod, "file": rel},
        })
    if rows:
        batch.add_rows("ecus", rows, source=rel, license=lic, confidence=CONF)
        counts["ecus"] += len(rows)

    # DID/parameter lists -> dids_pids
    dids = data.get("dids") or {}
    rows = []
    if isinstance(dids, dict):
        for ecu, entries in dids.items():
            if not isinstance(entries, list):
                continue
            for idx, entry in enumerate(entries):
                if not isinstance(entry, dict):
                    continue
                nm = str(entry.get("name") or f"{ecu}_{idx}").strip()
                rows.append({
                    "kind": "fca_pacifica_did",
                    "identifier": f"{scope}:{ecu}:{idx}",
                    "name": nm,
                    "description": f"{ecu} {entry.get('kind') or 'did'}: {nm}",
                    "brand": "chrysler",
                    "scope": f"{scope}:{ecu}",
                    "ecu": ecu,
                    "unit": str(entry.get("unit")) if entry.get("unit") is not None else None,
                    "extra": {"format": "fca_pacifica_did", "entry": entry, "file": rel},
                })
    if rows:
        batch.add_rows("dids_pids", rows, source=rel, license=lic, confidence=CONF)
        counts["dids_pids"] += len(rows)

    # Adaptation bitfields -> proxi_coding
    adaptations = data.get("adaptations") or {}
    rows = []
    if isinstance(adaptations, dict):
        for group, entries in adaptations.items():
            if not isinstance(entries, list):
                continue
            for idx, entry in enumerate(entries):
                if not isinstance(entry, dict):
                    continue
                nm = str(entry.get("name") or f"adapt_{idx}").strip()
                rows.append({
                    "kind": "fca_pacifica_adaptation",
                    "identifier": f"{scope}:{group}:{idx}",
                    "brand": "chrysler",
                    "platform": platform,
                    "scope": scope,
                    "byte_index": None,
                    "bit_mask": str(entry.get("bit")) if entry.get("bit") is not None else None,
                    "feature": nm,
                    "values_json": {
                        "request": entry.get("request"),
                        "bit": entry.get("bit"),
                        "size": entry.get("size"),
                        "group": entry.get("group") or group,
                        "array": entry.get("array"),
                        "values": entry.get("values"),
                    },
                    "notes": f"{group}: {nm} (bit {entry.get('bit')}, size {entry.get('size')})",
                    "extra": {"format": "fca_pacifica_adaptation", "file": rel, "entry": entry},
                })
    if rows:
        batch.add_rows("proxi_coding", rows, source=rel, license=lic, confidence=CONF)
        counts["proxi_coding"] += len(rows)

    # DTC text dictionary -> dtcs
    dtc_text = data.get("dtc_text") or {}
    rows = []
    if isinstance(dtc_text, dict):
        for code, desc in dtc_text.items():
            code_s = str(code).strip().upper()
            desc_s = str(desc).strip()
            if not code_s:
                continue
            rows.append({
                "code": code_s,
                "brand": "chrysler",
                "scope": scope,
                "title": desc_s or code_s,
                "description": desc_s or code_s,
                "extra": {"format": "fca_pacifica_dtc_text", "file": rel},
            })
    if rows:
        batch.add_rows("dtcs", rows, source=rel, license=lic, confidence=CONF)
        counts["dtcs"] += len(rows)

    # Seed key metadata -> seedkey_refs (reference only)
    seed_key = data.get("seed_key")
    if isinstance(seed_key, dict) and seed_key:
        row = {
            "kind": "fca_pacifica_seed_key_ref",
            "identifier": "PACIFICA_SEED_KEY",
            "name": "FCA Pacifica seed-key reference metadata",
            "provider": "pacifica-obd",
            "brand": "chrysler",
            "scope": scope,
            "keys": [],
            "extra": {"format": "fca_pacifica_seed_key", "seed_key": seed_key, "file": rel},
        }
        batch.add_row("seedkey_refs", row, source=rel, license=lic, confidence=CONF)
        counts["seedkey_refs"] += 1

    total = sum(counts.values())
    if total:
        batch.add_source(rel, kind="fca_pacifica_obd_dataset",
                         title="FCA Pacifica OBD dataset (modules/DIDs/adaptations/DTCs)",
                         license=lic, confidence=CONF, records=total)


# ---------------------------------------------------------------------------
# Stellantis Config Messer BSI zones/params
# ---------------------------------------------------------------------------
def ingest_messer(batch: NormalizedBatch, data_root: Path) -> None:
    base = data_root / "stellantis/stellantis-config-messer"
    if not base.is_dir():
        return
    lic = _license_near(base, "unspecified")
    total = 0
    # bsi-mapped-params.json
    mapped = base / "bsi-mapped-params.json"
    if mapped.is_file():
        rel = "data/" + mapped.relative_to(data_root).as_posix()
        try:
            data = json.loads(_read_text(mapped))
        except Exception:
            batch.add_quarantine(rel, "bsi-mapped-params.json parse error")
            data = None
        rows = []
        if isinstance(data, dict):
            zones = data.get("zones") or {}
            if isinstance(zones, dict):
                for zkey, entries in zones.items():
                    if not isinstance(entries, list):
                        continue
                    for entry in entries:
                        if not isinstance(entry, dict):
                            continue
                        idx = entry.get("index")
                        label = str(entry.get("label") or f"zone {zkey} index {idx}").strip()
                        rows.append({
                            "kind": "psa_bsi_mapped_param",
                            "identifier": f"MESSER:{zkey}:{idx}:{label}",
                            "brand": "psa",
                            "platform": "BSI",
                            "scope": f"messer:zone:{zkey}",
                            "byte_index": idx if isinstance(idx, int) and 0 <= idx <= 255 else None,
                            "bit_mask": str(entry.get("type") or "") or None,
                            "feature": label,
                            "values_json": entry,
                            "notes": f"PSA-RE BSI mapped param zone {zkey} index {idx} len {entry.get('len')}",
                            "extra": {"format": "messer_bsi_mapped_param", "zone": zkey, "file": rel},
                        })
        if rows:
            batch.add_rows("proxi_coding", rows, source=rel, license=lic, confidence=CONF)
            batch.add_source(rel, kind="messer_bsi_mapped_params",
                             title="Stellantis Config Messer BSI mapped params",
                             license=lic, confidence=CONF, records=len(rows))
            total += len(rows)
    # bsi-open-zones.json
    open_zones = base / "bsi-open-zones.json"
    if open_zones.is_file():
        rel = "data/" + open_zones.relative_to(data_root).as_posix()
        try:
            data = json.loads(_read_text(open_zones))
        except Exception:
            batch.add_quarantine(rel, "bsi-open-zones.json parse error")
            data = None
        rows = []
        if isinstance(data, dict):
            platforms = data.get("platforms") or {}
            if isinstance(platforms, dict):
                for pkey, pinfo in platforms.items():
                    if not isinstance(pinfo, dict):
                        continue
                    for zone in pinfo.get("zones") or []:
                        if not isinstance(zone, dict):
                            continue
                        zid = str(zone.get("id") or "").strip()
                        zname = str(zone.get("name") or zid).strip()
                        rows.append({
                            "kind": "psa_bsi_open_zone",
                            "identifier": f"MESSER:{pkey}:{zid}",
                            "brand": "psa",
                            "platform": "BSI",
                            "scope": f"messer:platform:{pkey}",
                            "feature": zname,
                            "values_json": zone,
                            "notes": f"PSA-RE open telecoding zone {zid}: {zname}",
                            "extra": {"format": "messer_bsi_open_zone", "platform": pkey, "file": rel},
                        })
        if rows:
            batch.add_rows("proxi_coding", rows, source=rel, license=lic, confidence=CONF)
            batch.add_source(rel, kind="messer_bsi_open_zones",
                             title="Stellantis Config Messer BSI open zones",
                             license=lic, confidence=CONF, records=len(rows))
            total += len(rows)
    # Optional dtc.json / zones.json
    for fname, kind in (("dtc.json", "dtc"), ("zones.json", "zones")):
        p = base / fname
        if not p.is_file():
            continue
        rel = "data/" + p.relative_to(data_root).as_posix()
        try:
            data = json.loads(_read_text(p))
        except Exception:
            batch.add_quarantine(rel, f"{fname} parse error")
            continue
        if fname == "dtc.json" and isinstance(data, dict):
            rows = []
            for code, desc in data.items():
                if not isinstance(code, str):
                    continue
                rows.append({
                    "code": code.upper(),
                    "brand": "psa",
                    "scope": "messer_bsi",
                    "title": str(desc)[:240],
                    "description": str(desc),
                    "extra": {"format": "messer_bsi_dtc", "file": rel},
                })
            if rows:
                batch.add_rows("dtcs", rows, source=rel, license=lic, confidence=CONF)
                batch.add_source(rel, kind="messer_bsi_dtc", title="Stellantis Messer BSI DTCs",
                                 license=lic, confidence=CONF, records=len(rows))
                total += len(rows)
        elif fname == "zones.json" and isinstance(data, (dict, list)):
            # Store a compact zone inventory row in manuals only if no other representation.
            rows = []
            items = data.items() if isinstance(data, dict) else enumerate(data)
            for k, v in items:
                values_json = v if isinstance(v, (dict, list)) else {"value": v}
                rows.append({
                    "kind": "messer_zones_manifest",
                    "identifier": f"MESSER:ZONES:{k}",
                    "brand": "psa",
                    "platform": "BSI",
                    "scope": "messer:zones",
                    "feature": str(k),
                    "values_json": values_json,
                    "notes": f"Stellantis Messer zones.json entry {k}",
                    "extra": {"format": "messer_zones_manifest", "file": rel},
                })
            if rows:
                batch.add_rows("proxi_coding", rows, source=rel, license=lic, confidence=CONF)
                batch.add_source(rel, kind="messer_zones", title="Stellantis Messer zones",
                                 license=lic, confidence=CONF, records=len(rows))
                total += len(rows)


# ---------------------------------------------------------------------------
# Tata Nexon EV TDS20 JSON + Car Scanner CSP
# ---------------------------------------------------------------------------
def ingest_nexon(batch: NormalizedBatch, data_root: Path) -> None:
    base = data_root / "ev/nexon"
    if not base.is_dir():
        return
    lic = _license_near(base, "unspecified")
    total = 0
    data_dir = base / "data"
    for path in sorted(data_dir.glob("TDS20_*_Unified_PIDs.json")) if data_dir.is_dir() else []:
        rel = "data/" + path.relative_to(data_root).as_posix()
        ecu = path.name.split("_")[1] if "_" in path.name else "ECU"
        try:
            data = json.loads(_read_text(path))
        except Exception:
            batch.add_quarantine(rel, f"{path.name} parse error")
            continue
        rows = []
        if isinstance(data, list):
            for idx, item in enumerate(data):
                if not isinstance(item, dict):
                    continue
                did = str(item.get("DidHex") or "").strip()
                pid = item.get("ParameterID")
                pname = str(item.get("ParameterName") or did or f"PID_{pid}").strip()
                vparams = item.get("ValueParameters") or []
                formula = None
                unit = None
                if isinstance(vparams, list) and vparams and isinstance(vparams[0], dict):
                    vp = vparams[0]
                    if vp.get("FormulaDescription"):
                        formula = str(vp.get("FormulaDescription"))
                    if vp.get("Units") and str(vp.get("Units")).upper() != "NA":
                        unit = str(vp.get("Units"))
                    if unit is None and len(vparams) > 1:
                        pass
                rows.append({
                    "kind": "nexon_ev_pid",
                    "identifier": f"NEXON:{ecu}:{did}:{pid}",
                    "name": pname,
                    "description": f"{item.get('ServiceName') or ''} {pname}".strip(),
                    "brand": "tata",
                    "scope": f"nexon_ev:{ecu}",
                    "header": str(item.get("ServiceId") or "") or None,
                    "ecu": ecu,
                    "unit": unit,
                    "formula": formula,
                    "extra": {
                        "format": "tata_tds20_pid",
                        "did": did,
                        "parameter_id": pid,
                        "language_code": item.get("LanguageCode"),
                        "total_byte_length": item.get("TotalByteLength"),
                        "value_parameters": len(vparams) if isinstance(vparams, list) else 0,
                        "byte_parameters": len(item.get("ByteParameters") or []),
                        "file": rel,
                    },
                })
        if rows:
            batch.add_rows("dids_pids", rows, source=rel, license=lic, confidence=CONF)
            batch.add_source(rel, kind="tata_tds20_pid", title=f"Tata Nexon EV {ecu} TDS20 PIDs",
                             license=lic, confidence=CONF, records=len(rows))
            total += len(rows)
    cs_dir = base / "carscanner/nexon-ev"
    for path in sorted(cs_dir.glob("*.csp")) if cs_dir.is_dir() else []:
        rel = "data/" + path.relative_to(data_root).as_posix()
        ecu = path.stem
        try:
            data = json.loads(_read_text(path))
        except Exception:
            batch.add_quarantine(rel, f"{path.name} parse error")
            continue
        rows = []
        if isinstance(data, list):
            for idx, item in enumerate(data):
                if not isinstance(item, dict):
                    continue
                cmd = str(item.get("CMD") or "").strip()
                if not cmd:
                    continue
                hdr = str(item.get("HDR") or "").strip()
                nm = str(item.get("NM") or item.get("SNM") or cmd).strip()
                rows.append({
                    "kind": "nexon_carscanner_pid",
                    "identifier": f"NEXON_CS:{ecu}:{hdr}:{cmd}:{idx}",
                    "name": nm,
                    "description": str(item.get("SNM") or nm),
                    "brand": "tata",
                    "scope": f"nexon_ev:{ecu}",
                    "header": hdr or None,
                    "formula": str(item.get("FR") or "") or None,
                    "unit": str(item.get("UN")) if item.get("UN") is not None else None,
                    "min_value": str(item.get("MIN")) if item.get("MIN") is not None else None,
                    "max_value": str(item.get("MAX")) if item.get("MAX") is not None else None,
                    "extra": {"format": "nexon_carscanner_csp", "cmd": cmd, "file": rel},
                })
        if rows:
            batch.add_rows("dids_pids", rows, source=rel, license=lic, confidence=CONF)
            batch.add_source(rel, kind="tata_nexon_csp", title=f"Tata Nexon EV {ecu} Car Scanner CSP",
                             license=lic, confidence=CONF, records=len(rows))
            total += len(rows)


# ---------------------------------------------------------------------------
# VAG community coding JSON snapshots
# ---------------------------------------------------------------------------
_COMMUNITY_BRAND_TOKENS = (
    ("bmw", "bmw"), ("mini", "mini"), ("mercedes-benz", "mercedes"),
    ("mercedes", "mercedes"), ("volvo", "volvo"), ("ford", "ford"),
    ("citroen", "citroen"), ("peugeot", "peugeot"), ("saab", "saab"),
    ("toyota", "toyota"), ("lexus", "lexus"), ("hyundai", "hyundai"),
    ("kia", "kia"), ("audi", "audi"), ("skoda", "skoda"), ("seat", "seat"),
    ("porsche", "porsche"), ("volkswagen", "volkswagen"), ("vw", "volkswagen"),
    ("fiat", "fiat"), ("alfa", "alfaromeo"), ("lancia", "lancia"),
    ("opel", "opel"), ("vauxhall", "opel"), ("honda", "honda"),
    ("nissan", "nissan"), ("mazda", "mazda"), ("subaru", "subaru"),
    ("mitsubishi", "mitsubishi"), ("suzuki", "suzuki"), ("jaguar", "jaguar"),
    ("land rover", "landrover"), ("dacia", "dacia"), ("renault", "renault"),
    ("psa", "psa"), ("dodge", "dodge"), ("chrysler", "chrysler"), ("jeep", "jeep"),
    ("ram", "ram"), ("tesla", "tesla"), ("byd", "byd"), ("mg", "mg"),
    ("chery", "chery"), ("geely", "geely"), ("gwm", "gwm"), ("haval", "haval"),
    ("togg", "togg"),
)
_NON_AUTOMOTIVE_COMMUNITY_RE = re.compile(
    r"baking soda|sodium bicarbonate|blasting car parts|toy drone|karcher|puzzi|"
    r"aliexpress|prof?i auto show|new year resolutions|phone apps|hud, lane assist",
    re.IGNORECASE,
)


def _community_coding_brand(title: str, url: str) -> str:
    text = f"{title} {url}".lower()
    for tok, brand in _COMMUNITY_BRAND_TOKENS:
        if tok in text:
            return brand
    if _NON_AUTOMOTIVE_COMMUNITY_RE.search(title or "") or _NON_AUTOMOTIVE_COMMUNITY_RE.search(url or ""):
        return "generic"
    return "volkswagen"


def ingest_vag_community_coding(batch: NormalizedBatch, data_root: Path) -> None:
    base = data_root / "vag/community_coding"
    if not base.is_dir():
        return
    for path in sorted(base.glob("*.json")):
        rel = "data/" + path.relative_to(data_root).as_posix()
        try:
            data = json.loads(_read_text(path))
        except Exception:
            batch.add_quarantine(rel, "community coding JSON parse error")
            continue
        if not isinstance(data, dict):
            continue
        items = data.get("pages") or data.get("posts") or []
        rows = []
        if isinstance(items, list):
            for idx, item in enumerate(items):
                if not isinstance(item, dict):
                    continue
                title = str(item.get("title") or item.get("slug") or item.get("url") or f"item {idx}").strip()
                text = str(item.get("text") or "")
                if not text.strip():
                    continue
                slug = str(item.get("slug") or title)
                rows.append({
                    "kind": "vag_community_coding",
                    "identifier": f"COMMUNITY_CODING:{path.stem}:{slug}:{idx}",
                    "title": title,
                    "path": rel,
                    "url": str(item.get("url") or "") or None,
                    "chars": len(text),
                    "keywords": {"source_file": path.name, "url": item.get("url")},
                    "content": text,
                    "brand": _community_coding_brand(title, str(item.get("url") or "")),
                    "scope": f"community_coding:{path.stem}",
                    "extra": {"format": "vag_community_coding_json", "file": rel, "source_json": data.get("source")},
                })
        if rows:
            batch.add_rows("manuals", rows, source=rel, license="unspecified", confidence=CONF)
            batch.add_source(rel, kind="vag_community_coding_json",
                             title=f"VAG community coding snapshot {path.name}",
                             license="unspecified", confidence=CONF, records=len(rows))


# ---------------------------------------------------------------------------
# Ford OBD2Core YAML (standard OBD-II polling groups)
# ---------------------------------------------------------------------------
def ingest_ford_obd2core(batch: NormalizedBatch, data_root: Path) -> None:
    base = data_root / "ford/obd2core"
    if not base.is_dir():
        return
    known = {
        "05": "Engine coolant temperature",
        "0C": "Engine speed",
        "0D": "Vehicle speed",
        "04": "Calculated engine load",
        "0F": "Intake air temperature",
        "10": "Mass air flow rate",
        "11": "Throttle position",
        "1C": "OBD standards",
        "2F": "Fuel level input",
        "33": "Absolute barometric pressure",
        "42": "Control module voltage",
        "46": "Ambient air temperature",
        "49": "Accelerator pedal position D",
        "4A": "Accelerator pedal position E",
        "51": "Fuel type",
        "5C": "Engine oil temperature",
    }
    lic = _license_near(base, "MIT OR Apache-2.0")
    for path in sorted(base.glob("*.yaml")):
        rel = "data/" + path.relative_to(data_root).as_posix()
        text = _read_text(path)
        scope = path.stem
        rows = []
        # enhanced_pids list entries
        for m in re.finditer(r"enhanced_pids:\s*(.*?)(?=\n\w|\Z)", text, re.S):
            block = m.group(1)
            for item in re.finditer(r"\{\s*(.*?)\}", block, re.S):
                body = item.group(1)
                pid_m = re.search(r"(?:pid|mode_pid|command)\s*:\s*[\"']?([0-9A-Fa-fx]+)", body)
                mode_m = re.search(r"mode\s*:\s*[\"']?([0-9A-Fa-fx]+)", body)
                name_m = re.search(r"(?:name|label)\s*:\s*[\"']?([^\"',}]+)", body)
                if not pid_m:
                    continue
                pid = pid_m.group(1)
                rows.append((pid, name_m.group(1).strip() if name_m else f"Enhanced PID {pid}"))
        # standard_pids lists
        for m in re.finditer(r"(?:standard_pids|enhanced_pids)\s*:\s*\[([^\]]*)\]", text):
            for pid in re.findall(r"0x([0-9A-Fa-f]{2})", m.group(1)):
                rows.append((pid, known.get(pid.upper(), f"OBD standard PID 0x{pid.upper()}")))
        # polling group standard_pids with mode 01
        seen = set()
        out = []
        for pid, name in rows:
            p = pid.strip()
            if p.lower().startswith("0x"):
                p = p[2:]
            p = p.upper()
            if not re.fullmatch(r"[0-9A-F]{2}", p):
                continue
            key = p
            if key in seen:
                continue
            seen.add(key)
            out.append({
                "kind": "obd2core_standard_pid",
                "identifier": f"OBD2CORE:{scope}:{p}",
                "name": name,
                "description": f"{name} (standard OBD-II Mode 01 PID 0x{p})",
                "brand": "ford",
                "scope": scope,
                "header": "7DF",
                "unit": None,
                "formula": None,
                "extra": {"format": "ford_obd2core_yaml", "pid": p, "file": rel},
            })
        if out:
            batch.add_rows("dids_pids", out, source=rel, license=lic, confidence=CONF)
            batch.add_source(rel, kind="obd2core_yaml",
                             title=f"Ford OBD2Core profile {path.name}",
                             license=lic, confidence=CONF, records=len(out))


# ---------------------------------------------------------------------------
# Top-level direct files (data/bmw, data/hyundai)
# ---------------------------------------------------------------------------
def ingest_top_level_files(batch: NormalizedBatch, data_root: Path) -> None:
    # BMW MS42/MS43 CAN wiki TXT pages (the JSON companions are 2-byte stubs).
    for rel_name, title in (
        ("bmw/ms42_can_wiki.txt", "BMW MS42 CAN bus wiki"),
        ("bmw/ms43_can_wiki.txt", "BMW MS43 CAN bus wiki"),
    ):
        path = data_root / rel_name
        if not path.is_file():
            continue
        rel = "data/" + rel_name
        text = _read_text(path)
        row = {
            "kind": "bmw_can_wiki",
            "identifier": f"BMW_WIKI:{path.stem}",
            "title": title,
            "path": rel,
            "chars": len(text),
            "keywords": {"file": rel_name},
            "content": text,
            "brand": "bmw",
            "scope": "ms42_ms43",
            "extra": {"format": "bmw_ms4x_can_wiki", "file": rel},
        }
        batch.add_row("manuals", row, source=rel, license="unspecified", confidence=CONF)
        batch.add_source(rel, kind="bmw_can_wiki_txt", title=title,
                         license="unspecified", confidence=CONF, records=1)

    # Hyundai Tiburon SIMK4x DBC + OpenGK wiki.
    dbc = data_root / "hyundai/Tiburon_SIMK4x.dbc"
    if dbc.is_file():
        rel = "data/hyundai/Tiburon_SIMK4x.dbc"
        text = _read_text(dbc)
        current = None
        msgs = []
        sigs = []
        for line in text.splitlines():
            m = re.match(r"\s*BO_\s+(\d+)\s+(\w+)\s*:\s*(\d+)\s+(\w+)", line)
            if m:
                msg_id = f"{int(m.group(1)):X}"
                msg_name = m.group(2)
                current = (msg_id, msg_name, m.group(3), m.group(4))
                msgs.append({
                    "kind": "dbc_message",
                    "identifier": f"TIBURON:{msg_id}",
                    "name": msg_name,
                    "brand": "hyundai",
                    "vehicle": "Tiburon",
                    "scope": "tiburon_simk4x",
                    "dlc": m.group(3),
                    "content": line.strip(),
                    "fields_json": {"sender": m.group(4), "frame_id": msg_id},
                    "extra": {"format": "dbc_message", "file": rel},
                })
                continue
            sm = re.match(r"\s*SG_\s+(\w+)\s*:\s*(.*)", line)
            if sm and current is not None:
                sigs.append({
                    "kind": "dbc_signal",
                    "identifier": f"TIBURON:{current[0]}:{sm.group(1)}",
                    "name": sm.group(1),
                    "brand": "hyundai",
                    "vehicle": "Tiburon",
                    "scope": "tiburon_simk4x",
                    "content": line.strip(),
                    "fields_json": {"message": current[1], "definition": sm.group(2).strip()},
                    "extra": {"format": "dbc_signal", "file": rel},
                })
        rows = msgs + sigs
        if rows:
            batch.add_rows("can_messages", rows, source=rel, license="unspecified", confidence=CONF)
            batch.add_source(rel, kind="dbc_file", title="Hyundai Tiburon SIMK4x DBC",
                             license="unspecified", confidence=CONF, records=len(rows))

    wiki = data_root / "hyundai/opengk_simk43_wiki.txt"
    if wiki.is_file():
        rel = "data/hyundai/opengk_simk43_wiki.txt"
        text = _read_text(wiki)
        row = {
            "kind": "hyundai_can_wiki",
            "identifier": "HYUNDAI_OPENGK_SIMK43_WIKI",
            "title": "Hyundai/Kia OpenGK SIMK43 CAN wiki",
            "path": rel,
            "chars": len(text),
            "keywords": {"file": rel},
            "content": text,
            "brand": "hyundai",
            "scope": "opengk_simk43",
            "extra": {"format": "opengk_simk43_wiki", "file": rel},
        }
        batch.add_row("manuals", row, source=rel, license="unspecified", confidence=CONF)
        batch.add_source(rel, kind="hyundai_can_wiki_txt",
                         title="Hyundai/Kia OpenGK SIMK43 CAN wiki",
                         license="unspecified", confidence=CONF, records=1)


# ---------------------------------------------------------------------------
# Legacy tags / entry point
# ---------------------------------------------------------------------------
# Datasets that remain explicitly non-in-SQLite (raw logs / duplicates /
# reference workspaces) are classified in tools/data_tags.json, not here.

def ingest(data_root: Path | str | None = None) -> NormalizedBatch:
    root = resolve_data_root(data_root)
    batch = NormalizedBatch(MODULE)
    ingest_canze(batch, root)
    ingest_zoeweb(batch, root)
    ingest_alfa_pids(batch, root)
    ingest_multiecuscan(batch, root)
    ingest_fca_pacifica(batch, root)
    ingest_messer(batch, root)
    ingest_nexon(batch, root)
    ingest_vag_community_coding(batch, root)
    ingest_ford_obd2core(batch, root)
    ingest_top_level_files(batch, root)
    return batch


def _selftest(batch: NormalizedBatch, data_root: Path) -> None:
    counts = batch.counts()
    assert counts.get("dtcs", 0) > 0, "no dtcs rows"
    assert counts.get("dids_pids", 0) > 0, "no dids_pids rows"
    assert counts.get("ecus", 0) > 0, "no ecus rows"
    assert counts.get("proxi_coding", 0) > 0, "no proxi_coding rows"
    assert counts.get("manuals", 0) > 0, "no manuals rows"
    # Required dataset coverage smoke checks via source prefix.
    def has_prefix(prefix: str) -> bool:
        return any(
            str(row.get("source", "")).startswith(prefix)
            for rows in batch.rows.values()
            for row in rows
        )
    for prefix in (
        "data/renault/canze/",
        "data/ev/zoeweb/",
        "data/stellantis/alfa-giulia-stelvio-pids/",
        "data/stellantis/multiecuscan/",
        "data/stellantis/fca-ecu/",
        "data/stellantis/stellantis-config-messer/",
        "data/ev/nexon/",
        "data/vag/community_coding/",
        "data/ford/obd2core/",
        "data/bmw/",
        "data/hyundai/",
    ):
        assert has_prefix(prefix), f"missing rows from {prefix}"
    print("  legacy_bridge datasets: " + ", ".join(f"{k}={v}" for k, v in sorted(counts.items())))


if __name__ == "__main__":
    if "--selftest" in sys.argv:
        sys.exit(selftest_cli(ingest, MODULE, _selftest))
    print("legacy_bridge: use --selftest")
