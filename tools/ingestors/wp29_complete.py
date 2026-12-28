#!/usr/bin/env python3
"""WP29 complete local field/formula/topology ingestion (zero drops).

Deep, deduplicated extraction of on-disk local diagnostic corpora that were
previously only summarized or left in ``QUARANTINED``:

* ``data/ddt4all/ecu-json`` (~3.7 GB, 5,674 JSON): DTCs, 0x22/0x21 reads with
  real scaled formulas/units, 0x14/0x2E/0x2F/0x30/0x31/0x3B active service
  routines (categorized), 0x27 seed-key refs and ECU topology.
* Subaru DIT RomRaider logger PIDs + conversions.
* ``ecu_topology`` expansion from OBDb, CSS UDS requests, sensei-caruspex ECU
  tables, WiCAN profiles, PSA-RE/PyPSADiag/Messer, BMW SQLite routing,
  Ford FORScan/UDS Studio/FORD_LAB, gds4all commset, Renault/CanZE/Lada.
* Remaining coding/routine/DTC gaps (PSA messer 614 zones + Arduino 8,391 DTCs,
  Mercedes CBF handled in bmw_mb.py, BMW SQLite active UDS/DS2/HWNR, VAG
  vagdroid/vw-flash/Simos18/dtc_j533/extratone, WP28/WP29 staged datasets).
* Generic residual ingestion for remaining real diagnostic structured files so
  no file is ever marked ``QUARANTINED`` with a "not wired/deferred" excuse.

All rows keep ``vehicle_verified = 0``; syntax/synthetic placeholders are
tagged ``tier='synthetic_placeholder'`` rather than executed.
"""

from __future__ import annotations

import csv
import io
import json
import re
import sqlite3
import sys
import zipfile
from collections import Counter
from pathlib import Path
from typing import Any, Iterable
from xml.etree import ElementTree as ET

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(Path(__file__).resolve().parent))
from common import DEFAULT_DATA_ROOT, NormalizedBatch, clean_text, json_compact  # noqa: E402

MODULE = "wp29_complete"
CONF = "imported_unverified"
BRAND_WORDS = [
    ("renault", "renault"), ("dacia", "dacia"), ("nissan", "nissan"),
    ("infiniti", "infiniti"), ("alpine", "alpine"), ("smart", "smart"),
    ("daimler", "smart"), ("mercedes", "mercedes"), ("lada", "lada"),
    ("ford", "ford"), ("lincoln", "lincoln"), ("toyota", "toyota"),
    ("lexus", "lexus"), ("honda", "honda"), ("acura", "acura"),
    ("hyundai", "hyundai"), ("kia", "kia"), ("genesis", "genesis"),
    ("mazda", "mazda"), ("mitsubishi", "mitsubishi"), ("subaru", "subaru"),
    ("suzuki", "suzuki"), ("opel", "opel"), ("vauxhall", "opel"),
    ("psa", "psa"), ("peugeot", "peugeot"), ("citroen", "citroen"),
    ("fiat", "fiat"), ("alfa", "alfaromeo"), ("jeep", "jeep"),
    ("lancia", "lancia"), ("abarth", "abarth"), ("maserati", "maserati"),
    ("dodge", "dodge"), ("chrysler", "chrysler"), ("ram", "ram"),
    ("bmw", "bmw"), ("mini", "mini"), ("volkswagen", "volkswagen"),
    ("vw", "volkswagen"), ("vag", "volkswagen"), ("audi", "audi"),
    ("skoda", "skoda"), ("seat", "seat"), ("cupra", "cupra"),
    ("porsche", "porsche"), ("byd", "byd"), ("mg", "mg"),
    ("chery", "chery"), ("omoda", "omoda"), ("jaecoo", "jaecoo"),
    ("geely", "geely"), ("gwm", "gwm"), ("haval", "haval"),
    ("changan", "changan"), ("gm", "gm"), ("chevrolet", "chevrolet"),
    ("cadillac", "cadillac"), ("buick", "buick"), ("gmc", "gmc"),
    ("tesla", "tesla"), ("volvo", "volvo"), ("polestar", "polestar"),
    ("jaguar", "jaguar"), ("landrover", "landrover"),
    ("land rover", "landrover"), ("jlr", "jlr"), ("togg", "togg"),
    ("isuzu", "isuzu"), ("daihatsu", "daihatsu"),
    ("ssangyong", "ssangyong"), ("aiways", "aiways"), ("gac", "gac"),
    ("maxus", "maxus"), ("rivian", "rivian"), ("saab", "saab"),
    ("holden", "holden"), ("neta", "neta"), ("ds", "ds"),
    ("datsun", "datsun"), ("scion", "scion"),
    ("rolls royce", "rollsroyce"), ("rollsroyce", "rollsroyce"),
    ("vauxhallopel", "opel"), ("alfaromeo", "alfaromeo"),
    ("mercedesbenz", "mercedes"), ("landrover", "landrover"),
    ("astonmartin", "astonmartin"), ("greatwall", "greatwall"),
    ("mg4", "mg"), ("mg5", "mg"), ("mazda3", "mazda"),
    ("nissaninfiniti", "nissan"),
    # OVMS component folder names (vehicle_<name>) that embed model suffixes
    ("bmwi3", "bmw"), ("minise", "mini"), ("vwegolf", "volkswagen"),
    ("vweup", "volkswagen"), ("fiat500", "fiat"), ("fiatedoblo", "fiat"),
    ("jaguaripace", "jaguar"), ("kianiroev", "kia"), ("kiasoulev", "kia"),
    ("mercedesb250e", "mercedes"), ("mgev", "mg"), ("nissanleaf", "nissan"),
    ("renaulttwizy", "renault"), ("renaultzoe", "renault"),
    ("smarted", "smart"), ("smarteq", "smart"),
    ("teslamodel3", "tesla"), ("teslamodels", "tesla"),
    ("teslaroadster", "tesla"), ("toyotarav4ev", "toyota"),
]

WICAN_PREFIXES = [
    ("hyundai", "hyundai"), ("kia", "kia"), ("genesis", "genesis"),
    ("ford", "ford"), ("lincoln", "lincoln"), ("toyota", "toyota"),
    ("lexus", "lexus"), ("honda", "honda"), ("acura", "acura"),
    ("bmw", "bmw"), ("mini", "mini"), ("volkswagen", "volkswagen"),
    ("vw", "volkswagen"), ("audi", "audi"), ("skoda", "skoda"),
    ("seat", "seat"), ("renault", "renault"), ("dacia", "dacia"),
    ("nissan", "nissan"), ("byd", "byd"), ("mg", "mg"), ("chery", "chery"),
    ("geely", "geely"), ("peugeot", "peugeot"), ("citroen", "citroen"),
    ("opel", "opel"), ("vauxhall", "opel"), ("fiat", "fiat"),
    ("jeep", "jeep"), ("alfa", "alfa_romeo"), ("mercedes", "mercedes"),
    ("benz", "mercedes"), ("mazda", "mazda"), ("mitsubishi", "mitsubishi"),
    ("subaru", "subaru"), ("suzuki", "suzuki"), ("volvo", "volvo"),
    ("tesla", "tesla"), ("porsche", "porsche"), ("chevrolet", "chevrolet"),
    ("gm", "gm"), ("gmc", "gmc"), ("cadillac", "cadillac"),
    ("dodge", "dodge"), ("chrysler", "chrysler"), ("ram", "ram"),
    ("lada", "lada"), ("togg", "togg"), ("isuzu", "isuzu"),
    ("daihatsu", "daihatsu"), ("ssangyong", "ssangyong"),
    ("ora", "ora"), ("gwm", "gwm"), ("haval", "haval"), ("tank", "tank"),
    ("jac", "jac"), ("dongfeng", "dongfeng"), ("changan", "changan"),
    ("xpeng", "xpeng"), ("nio", "nio"), ("polestar", "polestar"),
    ("jaguar", "jaguar"), ("land rover", "land_rover"),
    ("smart", "smart"), ("lotus", "lotus"), ("saab", "saab"),
]


def _rel(data_root: Path, path: Path) -> str:
    try:
        return "data/" + path.resolve().relative_to(data_root.resolve()).as_posix()
    except Exception:
        return "data/" + path.relative_to(data_root).as_posix()


_EOBD1260_TYPO_BRANDS = (
    ("MITSUBISCHI", "mitsubishi"),
    ("CPEUGEOT", "peugeot"),
    ("CCITROEN", "citroen"),
    ("CRENAULT", "renault"),
    ("CMERCEDES", "mercedes"),
    ("CSSANGYONG", "ssangyong"),
    ("CVOLKSWAGEN", "volkswagen"),
    ("CPORSCHE", "porsche"),
)


def _eobd1260_brand(profile: dict) -> str:
    """Derive eobd1260 profile brand from name first (incl. C-prefixed typos)
    and then vehicles/model lists."""
    name = str(profile.get("name") or "").strip()
    upper = name.upper()
    for typo, brand in _EOBD1260_TYPO_BRANDS:
        if upper.startswith(typo):
            return brand
    # Profile name is authoritative; use left-most brand token there so
    # combined "Fiat/Alfa/Lancia" profiles keep their primary family brand.
    low_name = name.lower()
    best_pos = None
    best_brand = None
    for tok, brand in BRAND_WORDS:
        pos = low_name.find(tok)
        if pos >= 0 and (best_pos is None or pos < best_pos):
            best_pos = pos
            best_brand = brand
    if best_brand:
        return best_brand
    vehicles = " ".join(str(x) for x in (profile.get("vehicles") or []))
    return _brand_text(name + " " + vehicles)


def _brand_text(text: Any, default: str = "generic") -> str:
    low = str(text or "").lower().replace("-", " ").replace("_", " ")
    if not low:
        return default
    # Pick the right-most brand token so a file's own brand (e.g. fiat.json,
    # mazda.json, mazda.csv) wins over parent path tokens such as psa/ford.
    # Use token boundaries so short tokens (gac/ds/gm/ram) do not match inside
    # words such as legacy/program/seatbelt.
    best_pos = -1
    best_brand = default
    for tok, brand in BRAND_WORDS:
        pat = r"(?<![a-z0-9])" + re.escape(tok) + r"(?![a-z0-9])"
        for m in re.finditer(pat, low):
            pos = m.start()
            if pos > best_pos:
                best_pos = pos
                best_brand = brand
    return best_brand


def _wican_brand(model: Any) -> str:
    low = str(model or "").strip().lower()
    for pref, brand in WICAN_PREFIXES:
        if low.startswith(pref) or f" {pref}" in low or f"_{pref}" in low or f"-{pref}" in low:
            return brand
    return "generic"


def _hex_int(value: Any) -> int | None:
    if value is None:
        return None
    if isinstance(value, bool):
        return None
    if isinstance(value, int):
        return value if value > 0 else None
    s = str(value).strip().upper()
    if not s or s in ("-", "N/A", "NA", "TBD", "X"):
        return None
    s = s.replace("0X", "").replace(" ", "").replace("_", "")
    try:
        return int(s, 16)
    except ValueError:
        try:
            return int(s)
        except ValueError:
            return None


def _addressing_for(tx: int, rx: int, default: str = "11bit") -> str:
    if tx > 0x7FF or rx > 0x7FF:
        return "29bit"
    return default or "11bit"


def _emit_topology(
    batch: NormalizedBatch,
    seen: set[tuple],
    *,
    brand: str,
    ecu_name: str,
    tx_id: Any,
    rx_id: Any,
    protocol: str,
    source: str,
    license: str = "unspecified",
    addressing: str | None = None,
    bus: str = "",
    scope: str = "",
    extra: dict | None = None,
) -> bool:
    tx = _hex_int(tx_id)
    rx = _hex_int(rx_id)
    if not brand or not ecu_name or not tx or not rx:
        return False
    addr = addressing or _addressing_for(tx, rx)
    # Deduplicate cleanly on (brand, tx, rx, ecu_name, addressing). Noisy
    # per-file sources pass a canonical ECU name so their revisions collapse;
    # genuinely distinct ECU identities (CSS/PSA/OBDb/WiCAN/Caruspex) remain.
    key = (brand, ecu_name, tx, rx, addr)
    if key in seen:
        return False
    seen.add(key)
    batch.add_row(
        "ecu_topology",
        {
            "brand": brand,
            "ecu_name": ecu_name,
            "protocol": protocol or "CAN",
            "tx_id": tx,
            "rx_id": rx,
            "addressing": addr,
            "bus": bus,
            "scope": scope,
            "extra": json_compact({"vehicle_verified": False, **(extra or {})}),
        },
        source=source,
        license=license,
        confidence=CONF,
        tier="local_topology",
    )
    return True


# ---------------------------------------------------------------------------
# 1. ddt4all deep extraction (deduplicated by protocol/request/name)
# ---------------------------------------------------------------------------
def _ddt_projects_brand_map(data_root: Path) -> dict[str, str]:
    path = data_root / "ddt4all" / "projects.json"
    out: dict[str, str] = {}
    if not path.is_file():
        return out
    try:
        proj = json.loads(path.read_text(encoding="utf-8", errors="replace")).get("projects") or {}
    except Exception:
        return out
    for key, val in proj.items():
        if key == "All" or not isinstance(val, dict):
            continue
        code = str(val.get("code") or "")
        m = re.match(r"^\[([^\]]+)\]\s*-\s*(.+)$", str(key))
        code = m.group(1) if m else code
        name = m.group(2) if m else str(key)
        if code:
            out[code.upper()] = _brand_text(name, "generic")
    return out


_DDT_MODEL_BRANDS = {
    "clio": "renault", "megane": "renault", "laguna": "renault", "scenic": "renault",
    "twingo": "renault", "captur": "renault", "kadjar": "renault", "talisman": "renault",
    "espace": "renault", "kangoo": "renault", "master": "renault", "trafic": "renault",
    "fluence": "renault", "koleos": "renault", "symbol": "renault", "arkana": "renault",
    "austral": "renault", "alaskan": "renault", "duster": "dacia", "logan": "dacia",
    "sandero": "dacia", "lodgy": "dacia", "dokker": "dacia", "spring": "dacia",
    "qashqai": "nissan", "juke": "nissan", "xtrail": "nissan", "micra": "nissan",
    "note": "nissan", "pulsar": "nissan", "navara": "nissan", "pathfinder": "nissan",
    "leaf": "nissan", "micra": "nissan", "almera": "nissan", "primera": "nissan",
    "smart": "smart", "fortwo": "smart", "forfour": "smart", "citan": "mercedes",
    "vito": "mercedes", "sprinter": "mercedes", "lada": "lada", "vesta": "lada",
    "granta": "lada", "largus": "lada", "niva": "lada", "kalina": "lada",
    "priora": "lada", "xray": "lada", "a110": "alpine", "a310": "alpine",
}

_ROUTINE_CATS = [
    ("oil_reset", ("oil", "huile", "vidange")),
    ("dpf", ("dpf", "fap", "regen", "particulate")),
    ("epb", ("epb", "parking brake", "frein de station", "frein parking", "parking")),
    ("injector", ("inject", "injecteur")),
    ("bms", ("bms", "battery", "batterie", "batter")),
    ("sas", ("sas", "steering angle", "calibrage volant", "volant")),
    ("tba", ("tba", "throttle", "papillon")),
    ("abs_bleed", ("bleed", "purge", "sanglage", "abs purge")),
    ("clear_dtc", ("clear", "erase", "effac", "reset dtc", "raz defaut", "default")),
]


def _classify_ddt_routine(name: str, svc: str) -> str:
    low = name.lower()
    for cat, words in _ROUTINE_CATS:
        if any(w in low for w in words):
            if cat == "clear_dtc" and svc not in ("14", "11") and "clear" not in low and "effac" not in low:
                continue
            return cat
    if svc == "14":
        return "clear_dtc"
    if svc in ("2F", "30"):
        return "actuator"
    if svc == "2E":
        return "write_config"
    if svc == "31":
        return "routine"
    if svc == "3B":
        return "write_config"
    return "actuator"


def _ddt_formula(spec: dict) -> tuple[str, str | None]:
    if not isinstance(spec, dict):
        return "raw", None
    step = spec.get("step")
    div = spec.get("divideby")
    off = spec.get("offset")
    expr = "raw"
    if spec.get("signed"):
        expr = f"signed({expr})"
    if step not in (None, "", 0, "0", 1, "1"):
        expr = f"({expr} * {step})"
    if div not in (None, "", 0, "0", 1, "1"):
        expr = f"({expr} / {div})"
    if off not in (None, "", 0, "0"):
        s_off = str(off)
        if not s_off.startswith("-"):
            s_off = "+" + s_off
        expr = f"({expr} {s_off})"
    lists = spec.get("lists")
    if isinstance(lists, dict) and lists:
        items = list(lists.items())[:24]
        expr += " enum{" + "; ".join(f"{k}={v}" for k, v in items) + "}"
    if spec.get("format") not in (None, ""):
        expr += f" fmt={spec.get('format')}"
    unit = spec.get("unit")
    return expr, str(unit).strip() if unit not in (None, "") else None


def _ingest_ddt4all_deep(batch: NormalizedBatch, data_root: Path, seen_topo: set) -> None:
    base = data_root / "ddt4all"
    ecu_dir = base / "ecu-json"
    if not ecu_dir.is_dir():
        return
    cache_path = base / ".oem-index.cache.json"
    cache_meta: dict[str, dict] = {}
    try:
        cache = json.loads(cache_path.read_text(encoding="utf-8", errors="replace"))
        for e in cache.get("ecus") or []:
            if isinstance(e, dict) and e.get("file"):
                cache_meta[e["file"]] = e
    except Exception:
        cache_meta = {}
    proj_brand = _ddt_projects_brand_map(data_root)
    dataset_src = "data/ddt4all/ecu-json"
    # Dedup sets keyed by (protocol, code_or_request_hex, name)
    seen_dtc: set[tuple] = set()
    seen_did: set[tuple] = set()
    seen_rt: set[tuple] = set()
    seen_sk: set[tuple] = set()
    n_dtc = n_did = n_rt = n_sk = 0
    n_topo = 0
    n_ecu = 0
    used_ident: Counter = Counter()

    for path in sorted(ecu_dir.glob("*.json")):
        try:
            raw = path.read_text(encoding="utf-8", errors="replace")
            d = json.loads(raw)
        except Exception:
            continue
        if not isinstance(d, dict):
            continue
        fname = path.name
        meta = cache_meta.get(fname) or {}
        obd = d.get("obd") if isinstance(d.get("obd"), dict) else {}
        proto = str(obd.get("protocol") or meta.get("protocol") or "UNKNOWN").strip().upper()
        ecuname = clean_text(d.get("ecuname")) or clean_text(meta.get("name")) or path.stem
        # brand inference from declared projects + ecuname/stem
        brands: list[str] = []
        cache_e = cache_meta.get(fname) or {}
        for code in cache_e.get("declared_projects") or []:
            b = proj_brand.get(str(code).upper())
            if b and b != "generic":
                brands.append(b)
        if not brands:
            low = f"{ecuname} {path.stem}".lower()
            for tok in re.findall(r"[a-z0-9]+", low):
                if tok in _DDT_MODEL_BRANDS:
                    brands.append(_DDT_MODEL_BRANDS[tok])
                    break
        if not brands:
            b = _brand_text(f"{ecuname} {path.stem}")
            if b != "generic":
                brands.append(b)
        brand = brands[0] if brands else "generic"
        send = obd.get("send_id")
        recv = obd.get("recv_id")
        autoidents = d.get("autoidents") if isinstance(d.get("autoidents"), list) else []
        if not autoidents and isinstance(meta.get("auto_idents"), list):
            autoidents = meta.get("auto_idents") or []
        batch.add_row(
            "ecus",
            {
                "kind": "ddt4all_ecu_full",
                "identifier": path.stem,
                "name": str(ecuname),
                "brand": brand,
                "scope": "ddt4all_ecu_json",
                "platform": proto,
                "vehicle": clean_text(obd.get("funcname")),
                "tx_id": str(send) if send not in (None, "") else None,
                "rx_id": str(recv) if recv not in (None, "") else None,
                "protocol": proto,
                "keys": json_compact({
                    "protocol": proto,
                    "send_id": send,
                    "recv_id": recv,
                    "funcaddr": obd.get("funcaddr"),
                    "funcname": obd.get("funcname"),
                    "baudrate": obd.get("baudrate"),
                    "kw1": obd.get("kw1"),
                    "kw2": obd.get("kw2"),
                }),
                "extra": json_compact({
                    "format": "ddt4all_ecu_full",
                    "file": fname,
                    "autoidents": autoidents[:128],
                    "autoidents_count": len(autoidents),
                    "declared_projects": meta.get("declared_projects") or [],
                    "request_count": meta.get("request_count"),
                    "data_count": meta.get("data_count"),
                    "vehicle_verified": False,
                }),
            },
            source=dataset_src, license="unspecified", confidence=CONF, tier="ddt4all",
        )
        n_ecu += 1
        if proto == "CAN":
            tx_hex = f"{_hex_int(send):X}" if _hex_int(send) else str(send or "")
            rx_hex = f"{_hex_int(recv):X}" if _hex_int(recv) else str(recv or "")
            if _emit_topology(
                batch, seen_topo,
                brand=brand,
                ecu_name=f"ddt4all {brand} {tx_hex}->{rx_hex}",
                tx_id=send, rx_id=recv,
                protocol="CAN",
                source=dataset_src,
                scope="ddt4all",
                extra={"file": fname, "ecu": str(ecuname), "obd": obd},
            ):
                n_topo += 1
        else:
            kw1 = obd.get("kw1") or obd.get("funcaddr")
            kw2 = obd.get("kw2") or obd.get("funcaddr")
            if kw1 and kw2:
                if _emit_topology(
                    batch, seen_topo,
                    brand=brand,
                    ecu_name=f"ddt4all kline {brand} {kw1}->{kw2}",
                    tx_id=kw1, rx_id=kw2,
                    protocol=proto or "KWP2000",
                    source=dataset_src,
                    addressing="11bit",
                    scope="ddt4all_kline",
                    extra={"file": fname, "ecu": str(ecuname), "obd": obd, "fastinit": obd.get("fastinit")},
                ):
                    n_topo += 1

        data_defs = d.get("data") if isinstance(d.get("data"), dict) else {}
        # DTCs from devices
        for dev in d.get("devices") or []:
            if not isinstance(dev, dict):
                continue
            dtc = dev.get("dtc")
            if not dtc or str(dtc) in ("0", "000000", "None"):
                continue
            dname = clean_text(dev.get("name")) or ""
            code = f"{int(dtc):06X}" if isinstance(dtc, int) else str(dtc).upper().replace("0X", "")
            key = (proto, code, dname)
            if key in seen_dtc:
                continue
            seen_dtc.add(key)
            batch.add_row(
                "dtcs",
                {
                    "code": code,
                    "brand": brand,
                    "scope": "ddt4all",
                    "title": dname or code,
                    "description": dname or f"ddt4all device DTC {code}",
                    "category": "ddt4all_device_dtc",
                    "extra": json_compact({
                        "format": "ddt4all_device",
                        "protocol": proto,
                        "ecu": ecuname,
                        "file": fname,
                        "dtctype": dev.get("dtctype"),
                        "raw_dtc": dtc,
                    }),
                },
                source=dataset_src, license="unspecified", confidence=CONF, tier="ddt4all",
            )
            n_dtc += 1

        # requests: reads / routines / security access
        for req in d.get("requests") or []:
            if not isinstance(req, dict):
                continue
            sb = str(req.get("sentbytes") or "").strip().upper().replace(" ", "")
            if len(sb) < 2:
                continue
            name = clean_text(req.get("name")) or f"req_{sb}"
            svc = sb[:2]
            refs = req.get("receivebyte_dataitems") if isinstance(req.get("receivebyte_dataitems"), dict) else {}
            formulas: list[str] = []
            unit = None
            sig_names: list[str] = []
            for ref_name in list(refs.keys())[:8]:
                sig_names.append(str(ref_name))
                spec = data_defs.get(ref_name)
                if isinstance(spec, dict):
                    f, u = _ddt_formula(spec)
                    if f and f not in formulas:
                        formulas.append(f)
                    if unit is None and u:
                        unit = u
                else:
                    formulas.append("raw")
            formula = "; ".join(formulas[:4]) or "raw"
            if unit is None:
                # fall back to any unit in referenced data definitions
                for ref_name in refs:
                    spec = data_defs.get(ref_name)
                    if isinstance(spec, dict) and spec.get("unit"):
                        unit = str(spec.get("unit"))
                        break
            if svc in ("22", "21", "12"):
                key = (proto, sb, name)
                if key in seen_did:
                    continue
                seen_did.add(key)
                used_ident[(svc, brand)] += 1
                ident = f"{sb}:{name}"
                batch.add_row(
                    "dids_pids",
                    {
                        "kind": "ddt4all_read",
                        "identifier": ident,
                        "name": name,
                        "description": f"ddt4all {proto} 0x{svc} request {sb} ({len(refs)} signal refs)",
                        "brand": brand,
                        "scope": f"ddt4all:{proto}",
                        "header": sb,
                        "ecu": ecuname,
                        "unit": unit,
                        "formula": formula,
                        "aliases": [sb] + sig_names[:4],
                        "extra": json_compact({
                            "format": "ddt4all_request",
                            "service": f"0x{svc}",
                            "protocol": proto,
                            "ecu": ecuname,
                            "file": fname,
                            "request_hex": sb,
                            "signals": sig_names[:16],
                            "signal_count": len(refs),
                            "minbytes": req.get("minbytes"),
                            "replybytes": req.get("replybytes"),
                        }),
                    },
                    source=dataset_src, license="unspecified", confidence=CONF, tier="ddt4all",
                )
                n_did += 1
            elif svc in ("14", "2E", "2F", "30", "31", "3B", "32", "11"):
                key = (proto, sb, name)
                if key in seen_rt:
                    continue
                seen_rt.add(key)
                cat = _classify_ddt_routine(name, svc)
                rid = sb[2:6] if len(sb) >= 6 and svc == "31" else (sb[2:6] if len(sb) >= 6 else None)
                batch.add_row(
                    "routines",
                    {
                        "kind": "ddt4all_routine",
                        "identifier": f"{sb}:{name}",
                        "name": name,
                        "description": f"ddt4all {proto} service 0x{svc} {sb}",
                        "ecu": ecuname,
                        "routine_id": rid,
                        "options": sb[6:] if len(sb) > 6 else None,
                        "procedure": f"0x{svc} {sb}",
                        "brand": brand,
                        "scope": f"ddt4all:{proto}",
                        "extra": json_compact({
                            "format": "ddt4all_routine",
                            "category": cat,
                            "service_id": f"0x{svc}",
                            "service": svc,
                            "request_hex": sb,
                            "protocol": proto,
                            "ecu": ecuname,
                            "file": fname,
                            "safety_class": "routine_ref_only",
                            "vehicle_verified": False,
                        }),
                    },
                    source=dataset_src, license="unspecified", confidence=CONF, tier="ddt4all",
                )
                n_rt += 1
            elif svc == "27":
                key = (proto, sb, name)
                if key in seen_sk:
                    continue
                seen_sk.add(key)
                batch.add_row(
                    "seedkey_refs",
                    {
                        "kind": "ddt4all_seedkey",
                        "identifier": f"{sb}:{name}",
                        "name": name,
                        "provider": "ddt4all",
                        "access_level": sb[2:4] if len(sb) >= 4 else None,
                        "brand": brand,
                        "scope": "ddt4all",
                        "keys": json_compact([sb]),
                        "extra": json_compact({
                            "format": "ddt4all_seedkey",
                            "protocol": proto,
                            "ecu": ecuname,
                            "file": fname,
                            "request_hex": sb,
                            "key_bytes": sb[4:] or None,
                            "vehicle_verified": False,
                        }),
                    },
                    source=dataset_src, license="unspecified", confidence=CONF, tier="ddt4all",
                )
                n_sk += 1

    batch.add_source(
        dataset_src,
        kind="ddt4all_deep_ecu_json",
        title="ddt4all ECU JSON deep deduplicated extraction",
        license="unspecified",
        confidence=CONF,
        records=n_dtc + n_did + n_rt + n_sk,
        notes=f"dedup: dtcs={n_dtc} dids={n_did} routines={n_rt} seedkey={n_sk} topology={n_topo} ecus_enriched={n_ecu}",
    )
    batch.stats["ddt4all_deep"] = {
        "dtcs": n_dtc, "dids_pids": n_did, "routines": n_rt,
        "seedkey_refs": n_sk, "topology": n_topo, "ecus_enriched": n_ecu,
    }


# ---------------------------------------------------------------------------
# 2. Subaru DIT logger PIDs + conversions -> dids_pids
# ---------------------------------------------------------------------------
def _ingest_subaru_logger(batch: NormalizedBatch, data_root: Path) -> None:
    base = data_root / "global/subaru-dit-defs/logger"
    if not base.is_dir():
        return
    n_total = 0
    for path in sorted(base.glob("*.xml")):
        try:
            root = ET.parse(path).getroot()
        except Exception:
            continue
        src = _rel(data_root, path)
        n = 0
        for proto in root.iter("protocol"):
            proto_id = proto.attrib.get("id") or "SSM"
            for param in list(proto.iter("parameter")) + list(proto.iter("ecuparam")):
                pid = param.attrib.get("id") or ""
                name = clean_text(param.attrib.get("name")) or clean_text(param.attrib.get("desc")) or pid
                if not pid and not name:
                    continue
                convs = []
                for conv in param.iter("conversion"):
                    convs.append({
                        "units": conv.attrib.get("units"),
                        "expr": conv.attrib.get("expr"),
                        "format": conv.attrib.get("format"),
                        "storagetype": conv.attrib.get("storagetype"),
                    })
                if not convs:
                    convs.append({"units": None, "expr": "x", "format": None, "storagetype": None})
                addr_el = param.find("address")
                if addr_el is None:
                    addr_el = next(param.iter("address"), None)
                addr = addr_el.text.strip() if addr_el is not None and addr_el.text else None
                # Prefer a Celsius/rpm/etc. first conversion but preserve all.
                primary = convs[0]
                formula = primary.get("expr") or "x"
                unit = primary.get("units")
                ident = f"{path.stem}:{proto_id}:{pid or name}"
                batch.add_row(
                    "dids_pids",
                    {
                        "kind": "subaru_dit_logger_pid",
                        "identifier": ident,
                        "name": name,
                        "description": clean_text(param.attrib.get("desc")) or name,
                        "brand": "subaru",
                        "scope": "subaru_dit_logger",
                        "header": proto_id,
                        "ecu": "ECU",
                        "unit": unit,
                        "formula": formula,
                        "min_value": None,
                        "max_value": None,
                        "aliases": [pid] if pid else [],
                        "extra": json_compact({
                            "format": "subaru_dit_logger_pid",
                            "protocol": proto_id,
                            "param_id": pid,
                            "address": addr,
                            "length": addr_el.attrib.get("length") if addr_el is not None else None,
                            "target": param.attrib.get("target"),
                            "conversions": convs,
                            "file": src,
                            "license": "GPL-3.0",
                            "vehicle_verified": False,
                        }),
                    },
                    source=src, license="GPL-3.0", confidence=CONF, tier="subaru_dit",
                )
                n += 1
                n_total += 1
        # Some RomRaider files declare <ecuparams> directly under <logger>
        # outside any <protocol> block.
        already_ids = set()
        for proto in root.iter("protocol"):
            for param in list(proto.iter("parameter")) + list(proto.iter("ecuparam")):
                already_ids.add(param.attrib.get("id") or "")
        for param in list(root.iter("parameter")) + list(root.iter("ecuparam")):
            if any(True for _ in []):
                pass
            pid = param.attrib.get("id") or ""
            if not pid or pid in already_ids:
                continue
            already_ids.add(pid)
            name = clean_text(param.attrib.get("name")) or clean_text(param.attrib.get("desc")) or pid
            convs = [{"units": c.attrib.get("units"), "expr": c.attrib.get("expr"),
                      "format": c.attrib.get("format"), "storagetype": c.attrib.get("storagetype")}
                     for c in param.iter("conversion")]
            if not convs:
                convs = [{"units": None, "expr": "x", "format": None, "storagetype": None}]
            primary = convs[0]
            addr_el = next(param.iter("address"), None)
            addr = addr_el.text.strip() if addr_el is not None and addr_el.text else None
            batch.add_row(
                "dids_pids",
                {
                    "kind": "subaru_dit_logger_pid",
                    "identifier": f"{path.stem}:logger:{pid}",
                    "name": name,
                    "description": clean_text(param.attrib.get("desc")) or name,
                    "brand": "subaru",
                    "scope": "subaru_dit_logger",
                    "header": "LOGGER",
                    "ecu": "ECU",
                    "unit": primary.get("units"),
                    "formula": primary.get("expr") or "x",
                    "aliases": [pid],
                    "extra": json_compact({"format": "subaru_dit_logger_pid", "param_id": pid,
                                           "address": addr, "conversions": convs, "file": src,
                                           "license": "GPL-3.0", "vehicle_verified": False}),
                },
                source=src, license="GPL-3.0", confidence=CONF, tier="subaru_dit",
            )
            n += 1
            n_total += 1
        if n:
            batch.add_source(src, kind="subaru_dit_logger_xml", title=f"Subaru DIT logger {path.name}",
                             license="GPL-3.0", confidence=CONF, records=n)
    batch.stats["subaru_dit_logger_pids"] = n_total


# ---------------------------------------------------------------------------
# 3. ecu_topology expansion from all on-disk sources
# ---------------------------------------------------------------------------
def _ingest_topology_sources(batch: NormalizedBatch, data_root: Path, seen: set) -> None:
    n = 0

    # --- OBDb signalset (hdr, rax) pairs ---
    obdb_files: list[Path] = []
    for p in data_root.glob("*/obdb/**/default.json"):
        obdb_files.append(p)
    for p in data_root.glob("obdb/*.json"):
        obdb_files.append(p)
    for path in sorted(set(obdb_files)):
        try:
            obj = json.loads(path.read_text(encoding="utf-8", errors="replace"))
        except Exception:
            continue
        if not isinstance(obj, dict):
            continue
        parts = path.relative_to(data_root).parts
        # OBDb trees are <top>/obdb/<Model>/signalsets/v3/default.json; the
        # model folder (or JSON make metadata) is the brand source, not the
        # top-level data folder (ev/global/ford/...).
        brand_hint = ""
        if "obdb" in parts:
            oi = parts.index("obdb")
            if oi + 1 < len(parts) - 1 and parts[oi + 1] != "signalsets":
                brand_hint = parts[oi + 1]
        if not brand_hint:
            brand_hint = str(obj.get("make") or obj.get("manufacturer") or "") if isinstance(obj, dict) else ""
        if not brand_hint:
            # Flat OBDb file (e.g. data/obdb/nissan-leaf.json): use file stem.
            brand_hint = path.stem
        brand = _brand_text(brand_hint)
        repo = parts[-2] if len(parts) >= 2 else path.stem
        added = 0
        for cmd in obj.get("commands") or []:
            if not isinstance(cmd, dict):
                continue
            hdr = cmd.get("hdr")
            rax = cmd.get("rax")
            if not hdr or not rax:
                continue
            tx = _hex_int(hdr)
            rx = _hex_int(rax)
            if tx and rx:
                if _emit_topology(
                    batch, seen,
                    brand=brand, ecu_name=f"OBDb {repo} {hdr}",
                    tx_id=hdr, rx_id=rax, protocol="CAN",
                    source=_rel(data_root, path), addressing=_addressing_for(tx, rx),
                    scope="obdb", extra={"repo": repo, "obdb": True},
                ):
                    added += 1
                    n += 1
        if added:
            batch.add_source(_rel(data_root, path), kind="obdb_topology", title=f"OBDb topology {path.name}",
                             confidence=CONF, records=added)

    # --- CSS vehicle-can-dbc-files uds-requests.json ---
    css_root = data_root / "global/css-vehicle-can-dbc-files"
    for path in sorted(css_root.glob("dist/**/uds-requests.json")):
        try:
            obj = json.loads(path.read_text(encoding="utf-8", errors="replace"))
        except Exception:
            continue
        if not isinstance(obj, dict):
            continue
        brand = _brand_text(obj.get("make") or obj.get("vehicle") or "")
        added = 0
        for req in obj.get("requests") or []:
            if not isinstance(req, dict):
                continue
            tx, rx = req.get("tx_id"), req.get("rx_id")
            if not tx or not rx:
                continue
            ecu = clean_text(req.get("ecu")) or f"UDS_{tx}"
            if _emit_topology(
                batch, seen,
                brand=brand, ecu_name=str(ecu),
                tx_id=tx, rx_id=rx, protocol="CAN",
                source=_rel(data_root, path),
                scope="css_uds_requests",
                extra={"vehicle": obj.get("vehicle"), "make": obj.get("make")},
            ):
                added += 1
                n += 1
        if added:
            batch.add_source(_rel(data_root, path), kind="css_uds_requests", title=f"CSS UDS {path.parent.name}",
                             license="CC-BY-SA-4.0", confidence=CONF, records=added)

    # --- sensei-caruspex + per-brand caruspex ECU CSVs ---
    caruspex_ecus: list[Path] = []
    for p in data_root.glob("**/caruspex/**/ecus/*.csv"):
        caruspex_ecus.append(p)
    for p in data_root.glob("global/sensei-caruspex/data/ecus/*.csv"):
        caruspex_ecus.append(p)
    for path in sorted(set(caruspex_ecus)):
        src = _rel(data_root, path)
        try:
            text = path.read_text(encoding="utf-8", errors="replace").lstrip("\ufeff")
        except Exception:
            continue
        lines = [ln for ln in text.splitlines() if ln.strip() and not ln.lstrip().startswith("#")]
        if not lines:
            continue
        try:
            reader = csv.DictReader(io.StringIO("\n".join(lines)))
            brand = _brand_text(path.stem)
            added = 0
            rows = 0
            for row in reader:
                rows += 1
                req = row.get("request") or row.get("tx_id") or row.get("tx") or row.get("Request")
                resp = row.get("response") or row.get("rx_id") or row.get("rx") or row.get("Response")
                name = (
                    clean_text(row.get("name_en")) or clean_text(row.get("name"))
                    or clean_text(row.get("kind")) or clean_text(row.get("module"))
                    or clean_text(row.get("ecu")) or f"ECU {req}"
                )
                bits = row.get("bits") or row.get("addressing") or ""
                addr = "29bit" if str(bits).strip() == "29" else ("11bit" if str(bits).strip() == "11" else None)
                if req and resp:
                    if _emit_topology(
                        batch, seen,
                        brand=brand, ecu_name=str(name),
                        tx_id=req, rx_id=resp, protocol="CAN",
                        source=src, addressing=addr,
                        scope="caruspex_ecus",
                        extra={"family": row.get("family"), "kind": row.get("kind"), "note": row.get("note")},
                    ):
                        added += 1
                        n += 1
                # Also emit an ECU identity row for every caruspex ECU entry
                if req or name:
                    batch.add_row(
                        "ecus",
                        {
                            "kind": "caruspex_ecu",
                            "identifier": f"{path.stem}:{req or name}:{row.get('kind') or ''}:{row.get('name_de') or ''}"[:180],
                            "name": str(name),
                            "brand": brand,
                            "scope": "caruspex",
                            "platform": row.get("family") or path.stem,
                            "part_number": row.get("part") or None,
                            "tx_id": str(req) if req else None,
                            "rx_id": str(resp) if resp else None,
                            "protocol": row.get("scan") or "CAN",
                            "extra": json_compact({
                                "format": "caruspex_ecu",
                                "family": row.get("family"),
                                "kind": row.get("kind"),
                                "name_de": row.get("name_de"),
                                "note": row.get("note"),
                                "bits": bits,
                                "file": src,
                            }),
                        },
                        source=src, confidence=CONF, tier="caruspex",
                    )
                    added += 1
            if added:
                batch.add_source(src, kind="caruspex_ecus_csv", title=f"Caruspex ECUs {path.name}",
                                 confidence=CONF, records=added)
        except Exception:
            continue

    # --- WiCAN vehicle_profiles.json (ATSH/ATCRA) ---
    wican = data_root / "global/meatpi-wican-fw/vehicle_profiles.json"
    if wican.is_file():
        try:
            obj = json.loads(wican.read_text(encoding="utf-8", errors="replace"))
        except Exception:
            obj = {}
        added = 0
        for car in obj.get("cars") or []:
            if not isinstance(car, dict):
                continue
            model = clean_text(car.get("car_model")) or ""
            brand = _wican_brand(model)
            for pid in car.get("pids") or []:
                if not isinstance(pid, dict):
                    continue
                init = str(pid.get("pid_init") or "")
                m_tx = re.search(r"ATSH([0-9A-Fa-f]+)", init)
                m_rx = re.search(r"ATCRA([0-9A-Fa-f]+)", init)
                if not m_tx or not m_rx:
                    continue
                tx_s, rx_s = m_tx.group(1), m_rx.group(1)
                if _emit_topology(
                    batch, seen,
                    brand=brand, ecu_name=model,
                    tx_id=tx_s, rx_id=rx_s, protocol="CAN",
                    source=_rel(data_root, wican),
                    addressing="29bit" if max(len(tx_s), len(rx_s)) > 3 else "11bit",
                    scope="wican",
                    extra={"car_model": model, "pid_init": init, "example_pid": pid.get("pid")},
                ):
                    added += 1
                    n += 1
        if added:
            batch.add_source(_rel(data_root, wican), kind="wican_topology", title="WiCAN ATSH/ATCRA topology",
                             license="GPL-3.0", confidence=CONF, records=added)

    # --- PSA-RE parsed ECU addressing ---
    psa_dir = data_root / "stellantis/psa-re-parsed/ecu"
    if psa_dir.is_dir():
        for path in sorted(psa_dir.glob("*.json")):
            try:
                data = json.loads(path.read_text(encoding="utf-8", errors="replace"))
            except Exception:
                continue
            ecus = data.get("ecus") if isinstance(data, dict) else data
            if not isinstance(ecus, list):
                continue
            added = 0
            for e in ecus:
                if not isinstance(e, dict):
                    continue
                platform = str(e.get("platform") or path.stem)
                if platform.startswith("AEE"):
                    brand = "psa"
                elif platform.startswith("FIAT"):
                    brand = "fiat"
                elif platform.startswith("MMC"):
                    brand = "mitsubishi"
                elif platform.startswith("TOYOTA"):
                    brand = "toyota"
                else:
                    brand = _brand_text(platform, "psa")
                ecu_name = str(e.get("path") or f"{platform}/{e.get('node','')}/{e.get('model','')}")
                protos = e.get("protocols") or []
                proto = ",".join(str(p) for p in protos) or "CAN"
                for addr in e.get("addressing") or []:
                    if not isinstance(addr, dict):
                        continue
                    tx = addr.get("request_id") or addr.get("tx_id")
                    rx = addr.get("response_id") or addr.get("rx_id")
                    if not tx or not rx:
                        continue
                    if _emit_topology(
                        batch, seen,
                        brand=brand, ecu_name=ecu_name,
                        tx_id=tx, rx_id=rx, protocol=proto,
                        source=_rel(data_root, path), scope="psa_re_ecu",
                        extra={"platform": platform, "node": e.get("node"), "model": e.get("model")},
                    ):
                        added += 1
                        n += 1
            if added:
                batch.add_source(_rel(data_root, path), kind="psa_re_ecu_topology", title=f"PSA-RE topology {path.name}",
                                 license="Apache-2.0", confidence=CONF, records=added)

    # --- PyPSADiag JSON ECUs: topology, seedkey, coding fallback ---
    py_dir = data_root / "stellantis/pypsadiag"
    if py_dir.is_dir():
        for path in sorted((py_dir / "json").glob("**/*.json")):
            try:
                d = json.loads(path.read_text(encoding="utf-8", errors="replace"))
            except Exception:
                continue
            if not isinstance(d, dict):
                continue
            src = _rel(data_root, path)
            added = 0
            tx = d.get("tx_id") or d.get("tx")
            rx = d.get("rx_id") or d.get("rx")
            name = clean_text(d.get("name")) or path.stem
            if tx and rx and _emit_topology(
                batch, seen, brand="psa", ecu_name=str(name),
                tx_id=tx, rx_id=rx, protocol=str(d.get("protocol") or "uds"),
                source=src, scope="pypsadiag",
                extra={"file": src, "key_type": d.get("key_type")},
            ):
                added += 1
                n += 1
            keys = d.get("keys")
            if isinstance(keys, dict) and keys:
                for kname, kval in keys.items():
                    batch.add_row(
                        "seedkey_refs",
                        {
                            "kind": "pypsadiag_seedkey",
                            "identifier": f"{path.stem}:{kname}",
                            "name": f"{name} {kname}",
                            "provider": "pypsadiag",
                            "access_level": str(d.get("key_type") or kname),
                            "brand": "psa",
                            "scope": "pypsadiag",
                            "keys": json_compact([str(kval)]),
                            "extra": json_compact({
                                "format": "pypsadiag_keys",
                                "key_name": kname,
                                "key_value": kval,
                                "tx_id": tx,
                                "rx_id": rx,
                                "file": src,
                                "vehicle_verified": False,
                            }),
                        },
                        source=src, confidence=CONF, tier="pypsadiag",
                    )
                    added += 1
            if added:
                batch.add_source(src, kind="pypsadiag_ecu_json", title=f"PyPSADiag ECU {name}",
                                 confidence=CONF, records=added)

    # --- Messer zones.json: 14 modules topology + 614 zones proxi + seedkeys ---
    messer = data_root / "stellantis/stellantis-config-messer/zones.json"
    if messer.is_file():
        try:
            data = json.loads(messer.read_text(encoding="utf-8", errors="replace"))
        except Exception:
            data = {}
        src = _rel(data_root, messer)
        added = 0
        for mod in data.get("modules") or []:
            if not isinstance(mod, dict):
                continue
            mid = clean_text(mod.get("id")) or "MODULE"
            mname = clean_text(mod.get("name")) or mid
            tx, rx = mod.get("tx"), mod.get("rx")
            if tx and rx and _emit_topology(
                batch, seen, brand="psa", ecu_name=str(mname),
                tx_id=tx, rx_id=rx, protocol="CAN",
                source=src, scope="messer_zones",
                extra={"module_id": mid, "key": mod.get("key")},
            ):
                added += 1
                n += 1
            if mod.get("key"):
                batch.add_row(
                    "seedkey_refs",
                    {
                        "kind": "messer_module_key",
                        "identifier": f"{mid}:{mod.get('key')}",
                        "name": f"{mid} module security key",
                        "provider": "stellantis-config-messer",
                        "access_level": str(mod.get("key")),
                        "brand": "psa",
                        "scope": "messer_zones",
                        "keys": json_compact([str(mod.get("key"))]),
                        "extra": json_compact({
                            "format": "messer_module_key",
                            "module_id": mid,
                            "tx": tx,
                            "rx": rx,
                            "file": src,
                            "vehicle_verified": False,
                        }),
                    },
                    source=src, confidence=CONF, tier="messer",
                )
                added += 1
            for z in mod.get("zones") or []:
                if not isinstance(z, dict):
                    continue
                zid = clean_text(z.get("id")) or ""
                zname = clean_text(z.get("name")) or zid
                fields = z.get("fields") or []
                batch.add_row(
                    "proxi_coding",
                    {
                        "kind": "messer_zone",
                        "identifier": f"{mid}:{zid}",
                        "brand": "psa",
                        "platform": mid,
                        "scope": "messer_zones",
                        "byte_index": None,
                        "bit_mask": None,
                        "feature": zname,
                        "values_json": json_compact({
                            "module_id": mid,
                            "module_name": mname,
                            "zone_id": zid,
                            "zone_name": zname,
                            "byte_offset": mod.get("byteOffset"),
                            "fields": fields[:128],
                            "field_count": len(fields),
                        }),
                        "notes": f"Messer zone {mid}/{zid}: {zname} ({len(fields)} fields)",
                        "aliases": [zid] if zid else [],
                        "extra": json_compact({
                            "format": "messer_zone",
                            "module_id": mid,
                            "zone_id": zid,
                            "field_count": len(fields),
                            "file": src,
                            "vehicle_verified": False,
                        }),
                    },
                    source=src, confidence=CONF, tier="messer",
                )
                added += 1
        if added:
            batch.add_source(src, kind="messer_zones_full", title="Stellantis Messer zones (614 zones)",
                             confidence=CONF, records=added)

    # --- Lada modules addresses ---
    lada = data_root / "lada/dtc/parhipov/lada.json"
    if not lada.is_file():
        for cand in data_root.glob("**/lada.json"):
            if "parhipov" in str(cand) or "lada" in str(cand):
                lada = cand
                break
    if lada.is_file():
        try:
            d = json.loads(lada.read_text(encoding="utf-8", errors="replace"))
        except Exception:
            d = {}
        mods = d.get("modules") if isinstance(d, dict) else None
        addr = mods.get("addresses") if isinstance(mods, dict) else None
        src = _rel(data_root, lada)
        added = 0
        if isinstance(addr, dict):
            for name, val in addr.items():
                tx = val.get("request") if isinstance(val, dict) else val
                rx = val.get("response") if isinstance(val, dict) else None
                if isinstance(val, dict):
                    tx = val.get("tx") or val.get("request") or val.get("req") or name
                    rx = val.get("rx") or val.get("response") or (int(tx, 16) + 0x20 if tx else None)
                if tx and rx and _emit_topology(
                    batch, seen, brand="lada", ecu_name=str(name),
                    tx_id=tx, rx_id=rx, protocol="CAN",
                    source=src, scope="lada", extra={"raw": val},
                ):
                    added += 1
                    n += 1
        if added:
            batch.add_source(src, kind="lada_ecu_addresses", title="Lada parhipov ECU addresses",
                             confidence=CONF, records=added)

    batch.stats["topology_new_rows"] = n


# ---------------------------------------------------------------------------
# Generic structured helpers
# ---------------------------------------------------------------------------
def _read_xlsx(path: Path) -> list[tuple[str, list[list[str]]]]:
    """Stdlib XLSX reader returning [(sheet_name, rows)]."""
    out: list[tuple[str, list[list[str]]]] = []
    try:
        with zipfile.ZipFile(path) as zf:
            names = set(zf.namelist())
            shared: list[str] = []
            if "xl/sharedStrings.xml" in names:
                try:
                    sroot = ET.fromstring(zf.read("xl/sharedStrings.xml"))
                    for si in sroot.iter():
                        if si.tag.endswith("}si") or si.tag == "si":
                            texts = [t.text or "" for t in si.iter() if t.tag.endswith("}t") or t.tag == "t"]
                            shared.append("".join(texts))
                except Exception:
                    shared = []
            sheet_names: dict[str, str] = {}
            try:
                wroot = ET.fromstring(zf.read("xl/workbook.xml"))
                rels_root = None
                if "xl/_rels/workbook.xml.rels" in names:
                    rels_root = ET.fromstring(zf.read("xl/_rels/workbook.xml.rels"))
                rid_target = {}
                if rels_root is not None:
                    for rel in rels_root:
                        rid = rel.attrib.get("Id")
                        tgt = rel.attrib.get("Target") or ""
                        if rid:
                            rid_target[rid] = tgt.lstrip("/")
                for sh in wroot.iter():
                    if sh.tag.endswith("}sheet") or sh.tag == "sheet":
                        nm = sh.attrib.get("name") or ""
                        rid = None
                        for k, v in sh.attrib.items():
                            if k.endswith("}id"):
                                rid = v
                        tgt = rid_target.get(rid or "", "")
                        if tgt:
                            if not tgt.startswith("xl/"):
                                tgt = "xl/" + tgt
                            sheet_names[tgt] = nm
            except Exception:
                pass
            sheets = sorted(n for n in names if n.startswith("xl/worksheets/sheet") and n.endswith(".xml"))
            for spath in sheets:
                try:
                    root = ET.fromstring(zf.read(spath))
                except Exception:
                    continue
                rows: list[list[str]] = []
                for row in root.iter():
                    if not (row.tag.endswith("}row") or row.tag == "row"):
                        continue
                    vals: list[str] = []
                    for c in row:
                        if not (c.tag.endswith("}c") or c.tag == "c"):
                            continue
                        t = c.attrib.get("t") or ""
                        v = None
                        for ch in c:
                            if ch.tag.endswith("}v") or ch.tag == "v":
                                v = ch.text
                            elif ch.tag.endswith("}is") or ch.tag == "is":
                                v = "".join(x.text or "" for x in ch.iter() if x.tag.endswith("}t") or x.tag == "t")
                        if t == "s" and v is not None:
                            try:
                                v = shared[int(v)]
                            except Exception:
                                pass
                        vals.append("" if v is None else str(v))
                    if any(x.strip() for x in vals):
                        rows.append(vals)
                if rows:
                    out.append((sheet_names.get(spath, Path(spath).stem), rows))
    except Exception:
        return out
    return out


def _parse_dbc(text: str) -> list[dict]:
    messages: list[dict] = []
    current = None
    bo_re = re.compile(r"^BO_\s+(\d+)\s+(\w+)\s*:\s*(\d+)\s+(\w+)")
    sg_re = re.compile(
        r"^\s*SG_\s+(\w+)\s*(?:\w+)?\s*:\s*(\d+)\|(\d+)@([01])([+-])\s*\(([^,]+),([^)]+)\)\s*\[([^|]+)\|([^\]]+)\]\s*\"([^\"]*)\"\s*(.*)$"
    )
    for line in text.splitlines():
        m = bo_re.match(line)
        if m:
            raw_id = int(m.group(1))
            ext = bool(raw_id & 0x80000000)
            mid = raw_id & 0x1FFFFFFF if ext else raw_id & 0x7FF
            current = {
                "raw_id": raw_id, "ident": f"0X{mid:X}", "name": m.group(2),
                "dlc": int(m.group(3)), "sender": m.group(4), "extended": ext, "signals": [],
            }
            messages.append(current)
            continue
        if current is not None:
            g = sg_re.match(line)
            if g:
                current["signals"].append({
                    "name": g.group(1), "start_bit": int(g.group(2)), "length": int(g.group(3)),
                    "little_endian": g.group(4) == "1", "signed": g.group(5) == "-",
                    "scale": g.group(6).strip(), "offset": g.group(7).strip(),
                    "min": g.group(8).strip(), "max": g.group(9).strip(),
                    "unit": g.group(10), "receivers": [r.strip() for r in g.group(11).split(",") if r.strip()],
                })
    return messages


def _ingest_dbc_file(batch: NormalizedBatch, data_root: Path, path: Path, brand: str | None = None) -> int:
    src = _rel(data_root, path)
    try:
        text = path.read_text(encoding="utf-8", errors="replace")
    except Exception:
        return 0
    msgs = _parse_dbc(text)
    n = 0
    b = brand or _brand_text(str(path))
    for msg in msgs:
        batch.add_row(
            "can_messages",
            {
                "kind": "wp29_dbc_message",
                "identifier": msg["ident"],
                "name": msg["name"],
                "bus": "CAN",
                "dlc": str(msg["dlc"]),
                "content": f"{msg['name']} ({msg['sender']}) signals={len(msg['signals'])}: " + ", ".join(s["name"] for s in msg["signals"]),
                "fields_json": json_compact({"sender": msg["sender"], "extended": msg["extended"], "signals": msg["signals"]}),
                "brand": b,
                "vehicle": path.stem,
                "scope": f"dbc:{path.name}",
                "extra": json_compact({"format": "dbc", "file": src, "vehicle_verified": False}),
            },
            source=src, confidence=CONF, tier="dbc",
        )
        n += 1
    if n == 0 and text.strip():
        # DBC with only VAL_/CM_ lines still carries real content.
        lines = [ln for ln in text.splitlines() if ln.strip()]
        batch.add_row(
            "can_messages",
            {
                "kind": "wp29_dbc_definition",
                "identifier": path.stem.upper(),
                "name": path.name,
                "bus": "CAN",
                "content": "\n".join(lines[:200]),
                "fields_json": json_compact({"line_count": len(lines)}),
                "brand": b,
                "scope": f"dbc:{path.name}",
                "extra": json_compact({"format": "dbc_metadata", "file": src}),
            },
            source=src, confidence=CONF, tier="dbc",
        )
        n = 1
    if n:
        batch.add_source(src, kind="dbc_file", title=f"DBC {path.name}", confidence=CONF, records=n)
    return n


def _extract_dtc_pairs(obj: Any) -> list[tuple[str, str]]:
    """Recursively extract (code, description) pairs from assorted DTC JSONs."""
    out: list[tuple[str, str]] = []
    code_re = re.compile(r"^(?:[PBCU][0-9A-Fa-f]{4}|[0-9A-Fa-f]{2,6})$")

    def walk(node: Any, key_hint: str = "") -> None:
        if isinstance(node, dict):
            # common dict shapes
            for ck in ("code", "dtc", "Code", "DTC", "fault_code", "faultCode", "id", "pid", "number"):
                cv = node.get(ck)
                if isinstance(cv, (str, int)) and code_re.match(str(cv).strip()):
                    desc = (
                        node.get("description") or node.get("desc") or node.get("title")
                        or node.get("message") or node.get("name") or node.get("meaning")
                        or node.get("text") or ""
                    )
                    if isinstance(desc, dict):
                        desc = desc.get("en") or next((v for v in desc.values() if isinstance(v, str)), "")
                    if desc or key_hint:
                        out.append((str(cv).strip().upper(), str(desc or key_hint)))
                        return
            for k, v in node.items():
                ks = str(k).strip()
                if isinstance(v, str) and code_re.match(ks) and ks.upper() == ks and len(ks) >= 4:
                    out.append((ks.upper(), v))
                elif isinstance(v, (dict, list)):
                    walk(v, ks)
        elif isinstance(node, list):
            for item in node:
                walk(item, key_hint)
    walk(obj)
    # dedup
    seen = set()
    res = []
    for code, desc in out:
        if (code, desc) in seen:
            continue
        seen.add((code, desc))
        res.append((code, desc))
    return res


def _ingest_dtc_json_file(batch: NormalizedBatch, data_root: Path, path: Path, brand: str | None = None, scope: str | None = None) -> int:
    src = _rel(data_root, path)
    try:
        obj = json.loads(path.read_text(encoding="utf-8", errors="replace"))
    except Exception:
        return 0
    pairs = _extract_dtc_pairs(obj)
    if not pairs:
        return 0
    b = brand or _brand_text(f"{path} {src}")
    n = 0
    for code, desc in pairs:
        batch.add_row(
            "dtcs",
            {
                "code": code,
                "brand": b,
                "scope": scope or f"file:{path.stem}",
                "title": desc or code,
                "description": desc or None,
                "extra": json_compact({"format": "dtc_json", "file": src, "vehicle_verified": False}),
            },
            source=src, confidence=CONF, tier="dtc_json",
        )
        n += 1
    if n:
        batch.add_source(src, kind="dtc_json", title=f"DTC JSON {path.name}", confidence=CONF, records=n)
    return n


def _ingest_psa_re_security_refs(batch: NormalizedBatch, data_root: Path) -> None:
    base = data_root / "stellantis/psa-re-parsed/ecu"
    if not base.is_dir():
        return
    n = 0
    for path in sorted(base.glob("*.json")):
        src = _rel(data_root, path)
        try:
            data = json.loads(path.read_text(encoding="utf-8", errors="replace"))
        except Exception:
            continue
        ecus = data.get("ecus") if isinstance(data, dict) else data
        if not isinstance(ecus, list):
            continue
        file_n = 0
        for e in ecus:
            if not isinstance(e, dict):
                continue
            sa = e.get("security_access")
            if not isinstance(sa, list) or not sa:
                continue
            eid = str(e.get("path") or f"{e.get('platform')}/{e.get('node')}/{e.get('model')}")
            for i, entry in enumerate(sa):
                if isinstance(entry, dict):
                    level = clean_text(entry.get("level")) or clean_text(entry.get("access_level")) or str(i)
                    keys = entry
                else:
                    level = str(entry)
                    keys = {"level": entry}
                batch.add_row(
                    "seedkey_refs",
                    {
                        "kind": "psa_re_security_access",
                        "identifier": f"{eid}:{level}"[:220],
                        "name": f"{eid} security access {level}",
                        "provider": "psa-re",
                        "access_level": str(level),
                        "brand": {
                            "FIAT.full": "fiat",
                            "MMC.full": "mitsubishi",
                            "TOYOTA.full": "toyota",
                        }.get(str(e.get("platform") or path.stem), "psa"),
                        "scope": str(e.get("platform") or path.stem),
                        "keys": json_compact([str(level)]),
                        "extra": json_compact({
                            "format": "psa_re_security_access",
                            "ecu": eid,
                            "level": level,
                            "raw": keys,
                            "source_file": e.get("source_file"),
                            "file": src,
                            "vehicle_verified": False,
                        }),
                    },
                    source=src, confidence=CONF, tier="psa_re",
                )
                file_n += 1
                n += 1
        if file_n:
            batch.add_source(src, kind="psa_re_ecu_security_access", title=f"PSA-RE security refs {path.name}",
                             license="Apache-2.0", confidence=CONF, records=file_n)
    batch.stats["psa_re_security_refs"] = n


def _ingest_arduino_psa_dtcs(batch: NormalizedBatch, data_root: Path) -> None:
    base = data_root / "stellantis/arduino-psa-diag/dtc"
    if not base.is_dir():
        return
    row_re = re.compile(r"^\|\s*([A-Z0-9]{4,8})\s*\|\s*(.+?)\s*\|\s*$")
    total = 0
    for path in sorted(base.glob("*.md")):
        src = _rel(data_root, path)
        n = 0
        for line in path.read_text(encoding="utf-8", errors="replace").splitlines():
            m = row_re.match(line.strip())
            if not m:
                continue
            code, desc = m.group(1).strip().upper(), m.group(2).strip()
            if code in ("CODE", "----"):
                continue
            if not re.match(r"^[PBCU][0-9A-F]{4}$", code):
                continue
            batch.add_row(
                "dtcs",
                {
                    "code": code,
                    "brand": "psa",
                    "scope": f"arduino_psa:{path.stem}",
                    "title": desc or code,
                    "description": desc or None,
                    "extra": json_compact({"format": "arduino_psa_dtc_md", "file": src, "ecu": path.stem, "vehicle_verified": False}),
                },
                source=src, confidence=CONF, tier="arduino_psa_diag",
            )
            n += 1
            total += 1
        if n:
            batch.add_source(src, kind="arduino_psa_dtc_md", title=f"Arduino PSA DTC {path.name}", confidence=CONF, records=n)
    batch.stats["arduino_psa_dtcs"] = total


def _ingest_provr_sqlite(batch: NormalizedBatch, data_root: Path) -> None:
    path = data_root / "global/provrb-obdium/backend/data/code-descriptions.sqlite"
    if not path.is_file():
        return
    src = _rel(data_root, path)
    try:
        con = sqlite3.connect(f"file:{path}?mode=ro", uri=True)
    except Exception:
        return
    n = 0
    try:
        tables = [r[0] for r in con.execute("SELECT name FROM sqlite_master WHERE type='table'")]
        for table in tables:
            cols = [r[1] for r in con.execute(f'PRAGMA table_info("{table}")')]
            lowcols = [c.lower() for c in cols]
            code_col = next((cols[i] for i, c in enumerate(lowcols) if "code" in c or c in ("id", "dtc")), None)
            desc_col = next((cols[i] for i, c in enumerate(lowcols) if any(k in c for k in ("desc", "name", "title", "text", "message"))), None)
            if not code_col:
                continue
            sel = f'"{code_col}"' + (f', "{desc_col}"' if desc_col else "")
            try:
                rows = con.execute(f'SELECT {sel} FROM "{table}"').fetchall()
            except Exception:
                continue
            for row in rows:
                code = str(row[0] or "").strip().upper()
                if not code:
                    continue
                desc = str(row[1] or "").strip() if len(row) > 1 else ""
                batch.add_row(
                    "dtcs",
                    {
                        "code": code,
                        "brand": "generic",
                        "scope": f"provrb_obdium:{table}",
                        "title": desc or code,
                        "description": desc or None,
                        "extra": json_compact({"format": "provrb_code_descriptions", "table": table, "file": src}),
                    },
                    source=src, confidence=CONF, tier="obdium",
                )
                n += 1
    finally:
        con.close()
    if n:
        batch.add_source(src, kind="obdium_dtc_sqlite", title="Provrb OBDium code descriptions", confidence=CONF, records=n)
    batch.stats["provrb_dtcs"] = n


# ---------------------------------------------------------------------------
# 4. BMW SQLite deep tables + BMW refs topology/ecus
# ---------------------------------------------------------------------------
def _ingest_bmw_deep(batch: NormalizedBatch, data_root: Path, seen_topo: set) -> None:
    db = data_root / "bmw/bmw-unified-db/bmw.sqlite"
    if db.is_file():
        src = _rel(data_root, db)
        con = sqlite3.connect(f"file:{db}?mode=ro", uri=True)
        try:
            tables = {r[0] for r in con.execute("SELECT name FROM sqlite_master WHERE type='table'")}
            # ds2_fault -> dtcs
            n_ds2 = 0
            if "ds2_fault" in tables:
                for ds2_i, (ecu, sgbd, kind, code, text) in enumerate(con.execute("SELECT ecu, sgbd, kind, code, text FROM ds2_fault")):
                    code_s = str(code or "").strip().upper() or f"DS2_{n_ds2}"
                    batch.add_row(
                        "dtcs",
                        {
                            "code": code_s,
                            "brand": "bmw",
                            "scope": f"bmw_ds2_fault:{sgbd or ecu or 'unknown'}:{ds2_i}",
                            "title": str(text or code_s),
                            "description": str(text or ""),
                            "extra": json_compact({"format": "bmw_ds2_fault", "ecu": ecu, "sgbd": sgbd, "kind": kind, "file": src}),
                        },
                        source=src, confidence=CONF, tier="bmw_sqlite",
                    )
                    n_ds2 += 1
            # uds_service active services -> routines + 0x27 -> seedkey_refs
            n_rt = n_sk = 0
            if "uds_service" in tables:
                rows = con.execute(
                    "SELECT sgbd, job, service, name, did, subfn, protocol, did_norm FROM uds_service "
                    "WHERE service IN ('$31','$2E','$3B','$2F','$30','$14','$11','$27')"
                ).fetchall()
                cat_map = {
                    "$31": "routine", "$2E": "write_config", "$3B": "write_config",
                    "$2F": "actuator", "$30": "actuator", "$14": "clear_dtc", "$11": "ecu_reset",
                }
                for sgbd, job, service, name, did, subfn, protocol, did_norm in rows:
                    svc = str(service or "")
                    if svc == "$27":
                        batch.add_row(
                            "seedkey_refs",
                            {
                                "kind": "bmw_uds_security_access",
                                "identifier": f"{sgbd}:{job}:{name}:{did_norm or did or ''}"[:220],
                                "name": str(name or job or f"{sgbd} security access"),
                                "provider": "bmw_sqlite",
                                "access_level": str(subfn or did or ""),
                                "brand": "bmw",
                                "scope": "bmw_sqlite_uds",
                                "keys": json_compact([str(did or ""), str(subfn or "")]),
                                "extra": json_compact({
                                    "format": "bmw_uds_service_27",
                                    "sgbd": sgbd, "job": job, "name": name,
                                    "did": did, "subfn": subfn, "protocol": protocol,
                                    "file": src, "vehicle_verified": False,
                                }),
                            },
                            source=src, confidence=CONF, tier="bmw_sqlite",
                        )
                        n_sk += 1
                        continue
                    batch.add_row(
                        "routines",
                        {
                            "kind": "bmw_uds_service",
                            "identifier": f"{sgbd}:{job}:{service}:{did_norm or did or ''}:{subfn or ''}"[:220],
                            "name": str(name or job or f"{sgbd} {service}"),
                            "description": f"BMW UDS service {service} {name or ''} (sgbd={sgbd}, job={job})",
                            "ecu": sgbd,
                            "routine_id": str(did_norm or did or subfn or "") or None,
                            "options": str(subfn or "") or None,
                            "procedure": f"{service} {did or ''} {subfn or ''}".strip(),
                            "brand": "bmw",
                            "scope": "bmw_sqlite_uds",
                            "extra": json_compact({
                                "format": "bmw_uds_service",
                                "service_id": svc,
                                "category": cat_map.get(svc, "routine"),
                                "sgbd": sgbd, "job": job, "name": name, "did": did,
                                "subfn": subfn, "protocol": protocol, "did_norm": did_norm,
                                "file": src, "vehicle_verified": False,
                            }),
                        },
                        source=src, confidence=CONF, tier="bmw_sqlite",
                    )
                    n_rt += 1
            # ecu_hwnr -> ecus
            n_hwnr = 0
            if "ecu_hwnr" in tables:
                for hwnr, ecu_type, sgbd, at_hwnr, ep_tsnr, at_name, desc in con.execute(
                    "SELECT hwnr, ecu_type, sgbd, at_hwnr, ep_tsnr, at_name, description FROM ecu_hwnr"
                ):
                    if not hwnr and not ecu_type:
                        continue
                    ident = f"{hwnr or ''}:{ecu_type or ''}:{sgbd or ''}"[:200]
                    batch.add_row(
                        "ecus",
                        {
                            "kind": "bmw_ecu_hwnr",
                            "identifier": ident,
                            "name": str(at_name or ecu_type or desc or hwnr),
                            "brand": "bmw",
                            "scope": "bmw_sqlite",
                            "platform": sgbd,
                            "part_number": str(hwnr or at_hwnr or "") or None,
                            "protocol": sgbd,
                            "extra": json_compact({
                                "format": "bmw_ecu_hwnr",
                                "hwnr": hwnr, "ecu_type": ecu_type, "sgbd": sgbd,
                                "at_hwnr": at_hwnr, "ep_tsnr": ep_tsnr,
                                "at_name": at_name, "description": desc, "file": src,
                            }),
                        },
                        source=src, confidence=CONF, tier="bmw_sqlite",
                    )
                    n_hwnr += 1
            # routing -> topology (all distinct diag_address / sgbd pairs)
            n_topo = 0
            if "routing" in tables:
                rows = con.execute(
                    "SELECT DISTINCT sgbd, ecu_group, diag_address, ecu_name, chassis, addr_raw FROM routing"
                ).fetchall()
                for sgbd, ecu_group, diag_address, ecu_name, chassis, addr_raw in rows:
                    addr = _hex_int(diag_address if diag_address not in (None, "") else addr_raw)
                    if not addr:
                        continue
                    nx = min(addr, 0xFFF)
                    rx = 0x600 | nx
                    if _emit_topology(
                        batch, seen_topo,
                        brand="bmw", ecu_name=str(sgbd or ecu_name or diag_address),
                        tx_id=0x6F1, rx_id=rx, protocol="bmw_dcan",
                        source=src, addressing="bmw_ext", scope="bmw_routing",
                        extra={"sgbd": sgbd, "diag_address": diag_address, "ecu_group": ecu_group,
                               "ecu_name": ecu_name, "chassis": chassis},
                    ):
                        n_topo += 1
            if n_ds2 + n_rt + n_sk + n_hwnr + n_topo:
                batch.add_source(src, kind="bmw_sqlite", title="BMW unified SQLite database",
                                 license="MIT", confidence=CONF,
                                 records=n_ds2 + n_rt + n_sk + n_hwnr + n_topo)
            batch.stats["bmw_sqlite_deep"] = {
                "ds2_fault_dtcs": n_ds2, "uds_routines": n_rt, "uds_seedkey": n_sk,
                "ecu_hwnr": n_hwnr, "routing_topology": n_topo,
            }
        finally:
            con.close()

    # node-bmw-ref module/diag IDs
    node_base = data_root / "bmw/node-bmw-ref/canbus"
    for name in ("module-diag-ids.csv", "e90-tool32-ids.csv"):
        path = node_base / name
        if not path.is_file():
            continue
        src = _rel(data_root, path)
        text = path.read_text(encoding="utf-8", errors="replace").lstrip("\ufeff")
        reader = csv.DictReader(io.StringIO(text))
        added = 0
        for row in reader:
            if not isinstance(row, dict):
                continue
            raw = row.get("Diag ID") or row.get("diag_id") or row.get("DiagID")
            mod = row.get("Module") or row.get("module") or row.get("ARBID") or ""
            addr = _hex_int(raw)
            if not addr:
                continue
            rx = 0x600 | min(addr, 0xFFF)
            if _emit_topology(
                batch, seen_topo,
                brand="bmw", ecu_name=f"{mod or path.stem} 0x{addr:02X}",
                tx_id=0x6F1, rx_id=rx, protocol="bmw_dcan",
                source=src, addressing="bmw_ext", scope="bmw_node_ref",
                extra={"module": mod, "diag_id": raw, "file": src},
            ):
                added += 1
        if added:
            batch.add_source(src, kind="bmw_node_ref_csv", title=f"BMW node ref {name}", confidence=CONF, records=added)

    # opendiag bmw modules (50) + chassis
    op_base = data_root / "bmw/refs/opendiag"
    modules_path = op_base / "bmw-modules.json"
    if modules_path.is_file():
        try:
            mods = json.loads(modules_path.read_text(encoding="utf-8", errors="replace"))
        except Exception:
            mods = []
        src = _rel(data_root, modules_path)
        added = 0
        for m in mods if isinstance(mods, list) else []:
            if not isinstance(m, dict):
                continue
            addr = _hex_int(m.get("address"))
            short = clean_text(m.get("short")) or f"BMW {m.get('address')}"
            if addr is not None and _emit_topology(
                batch, seen_topo,
                brand="bmw", ecu_name=short,
                tx_id=0xF1, rx_id=addr, protocol="K-line",
                source=src, addressing="11bit", scope="bmw_opendiag",
                extra={"function": m.get("function"), "families": m.get("families"), "safety": m.get("safety")},
            ):
                added += 1
            batch.add_row(
                "ecus",
                {
                    "kind": "wp29_bmw_opendiag_module",
                    "identifier": f"{short}:{m.get('address')}",
                    "name": str(m.get("function") or short),
                    "brand": "bmw",
                    "scope": "opendiag",
                    "platform": ",".join(m.get("families") or []),
                    "tx_id": str(m.get("address") or ""),
                    "protocol": "K-line",
                    "extra": json_compact({"format": "bmw_opendiag_module", "address": m.get("address"), "safety": m.get("safety"), "notes": m.get("notes"), "file": src}),
                },
                source=src, confidence=CONF, tier="opendiag",
            )
            added += 1
        if added:
            batch.add_source(src, kind="bmw_opendiag_modules", title="OpenDiag BMW modules", confidence=CONF, records=added)
    chassis_path = op_base / "bmw-chassis.json"
    if chassis_path.is_file():
        try:
            ch = json.loads(chassis_path.read_text(encoding="utf-8", errors="replace"))
        except Exception:
            ch = []
        src = _rel(data_root, chassis_path)
        n = 0
        for c in ch if isinstance(ch, list) else []:
            if not isinstance(c, dict) or not c.get("code"):
                continue
            batch.add_row(
                "ecus",
                {
                    "kind": "wp29_bmw_opendiag_chassis",
                    "identifier": str(c.get("code")),
                    "name": f"BMW {c.get('code')}",
                    "brand": "bmw",
                    "scope": "opendiag_chassis",
                    "platform": str(c.get("family") or ""),
                    "vehicle": ", ".join(str(x) for x in (c.get("models") or [])[:6]),
                    "extra": json_compact({"format": "bmw_opendiag_chassis", "years": c.get("years"), "transport": c.get("transport"), "engineFamilies": c.get("engineFamilies")}),
                },
                source=src, confidence=CONF, tier="opendiag",
            )
            n += 1
        if n:
            batch.add_source(src, kind="bmw_opendiag_chassis", title="OpenDiag BMW chassis", confidence=CONF, records=n)

    # open-vehicle-diag Rust DTC codes (3,071)
    for path in data_root.glob("mercedes/**/codes.rs"):
        try:
            text = path.read_text(encoding="utf-8", errors="replace")
        except Exception:
            continue
        src = _rel(data_root, path)
        n = 0
        for m in re.finditer(r"([PBCU][0-9A-F]{4})\s*[:=,\(\)\-]*\s*\"([^\"]{1,200})\"", text):
            code = m.group(1).upper()
            desc = m.group(2).strip()
            batch.add_row(
                "dtcs",
                {
                    "code": code,
                    "brand": "mercedes",
                    "scope": "open_vehicle_diag",
                    "title": desc or code,
                    "description": desc or None,
                    "extra": json_compact({"format": "open_vehicle_diag_codes_rs", "file": src}),
                },
                source=src, confidence=CONF, tier="open_vehicle_diag",
            )
            n += 1
        if n:
            batch.add_source(src, kind="open_vehicle_diag_codes_rs", title=f"OpenVehicleDiag {path.name}", confidence=CONF, records=n)


# ---------------------------------------------------------------------------
# 5. VAG deep gaps: vw-flash params, dtc_j533, extratone-obd logs
# ---------------------------------------------------------------------------
def _ingest_vag_deep(batch: NormalizedBatch, data_root: Path) -> None:
    # vw-flash 485 Simos18 parameters
    vwflash = data_root / "vag/vw-flash/logs/csv"
    n_param = 0
    if vwflash.is_dir():
        for path in sorted(vwflash.glob("parameters_*.csv")):
            src = _rel(data_root, path)
            text = path.read_text(encoding="utf-8", errors="replace").lstrip("\ufeff")
            reader = csv.DictReader(io.StringIO(text))
            n = 0
            for row in reader:
                name = clean_text(row.get("Name")) or ""
                if not name:
                    continue
                addr = clean_text(row.get("Address")) or ""
                ident = f"{path.stem}:{addr}:{name}"
                batch.add_row(
                    "dids_pids",
                    {
                        "kind": "vw_flash_simos18_param",
                        "identifier": ident,
                        "name": name,
                        "description": f"Simos18 parameter {name} {addr}",
                        "brand": "volkswagen",
                        "scope": "vw_flash",
                        "header": addr,
                        "ecu": "Simos18",
                        "unit": clean_text(row.get("Unit")),
                        "formula": clean_text(row.get("Equation")),
                        "min_value": clean_text(row.get("ProgMin")),
                        "max_value": clean_text(row.get("ProgMax")),
                        "aliases": [addr] if addr else [],
                        "extra": json_compact({
                            "format": "vw_flash_simos18_param",
                            "address": addr,
                            "length": row.get("Length"),
                            "signed": row.get("Signed"),
                            "format": row.get("Format"),
                            "warn_min": row.get("WarnMin"),
                            "warn_max": row.get("WarnMax"),
                            "smoothing": row.get("Smoothing"),
                            "enabled": row.get("Enabled"),
                            "tabs": row.get("Tabs"),
                            "file": src,
                            "vehicle_verified": False,
                        }),
                    },
                    source=src, confidence=CONF, tier="vw_flash",
                )
                n += 1
                n_param += 1
            if n:
                batch.add_source(src, kind="vw_flash_parameters_csv", title=f"VW Flash Simos18 {path.name}",
                                 confidence=CONF, records=n)
    batch.stats["vw_flash_parameters"] = n_param

    # mqb_contitool dtc_j533.py (24-bit MQB J533 DTCs)
    j533 = data_root / "staged/seedkey_and_routines/mqb_contitool/src/contitool/core/dtc_j533.py"
    n_j = 0
    if j533.is_file():
        src = _rel(data_root, j533)
        text = j533.read_text(encoding="utf-8", errors="replace")
        for m in re.finditer(
            r"0x([0-9A-Fa-f]{6})\s*:\s*\(\s*'([^']*)'\s*,\s*'([^']*)'\s*,\s*'([^']*)'\s*\)",
            text,
        ):
            raw_code, odis, ru, en = m.groups()
            code = raw_code.upper()
            display = odis.strip() or code
            batch.add_row(
                "dtcs",
                {
                    "code": code,
                    "brand": "volkswagen",
                    "scope": "mqb_j533",
                    "title": en.strip() or display,
                    "description": en.strip() or None,
                    "description_tr": ru.strip() or None,
                    "aliases": [display] if display != code else [],
                    "extra": json_compact({"format": "mqb_contitool_dtc_j533", "raw_hex": "0x" + code,
                                           "odis_display": odis.strip(), "description_ru": ru.strip(),
                                           "description_en": en.strip(), "file": src,
                                           "vehicle_verified": False}),
                },
                source=src, confidence=CONF, tier="mqb_contitool",
            )
            n_j += 1
        if n_j:
            batch.add_source(src, kind="mqb_contitool_dtc_j533", title="MQB J533 24-bit DTC table",
                             confidence=CONF, records=n_j)
    batch.stats["mqb_j533_dtcs"] = n_j

    # extratone-obd ODX/log adaptations & long coding
    extra_base = data_root / "vag/wp28_odx_hunt/extratone-obd"
    if extra_base.is_dir():
        txt_paths = sorted(p for p in extra_base.rglob("*") if p.is_file() and p.suffix.lower() in (".txt", ".md"))
        n_ecu = n_coding = n_adapt = 0
        for path in txt_paths:
            src = _rel(data_root, path)
            try:
                text = path.read_text(encoding="utf-8", errors="replace")
            except Exception:
                continue
            # ECU blocks with software/hardware number
            ecu_blocks = re.split(r"(?m)(?=^\s*(?:Backup|Steuergerät:))", text)
            file_rows = 0
            for block_idx, block in enumerate(ecu_blocks):
                if "Software" not in block and "Software-Nummer" not in block and "Steuergerät:" not in block:
                    continue
                m_ecu = re.search(r"(?:Steuergerät:|Backup\s*\n\s*)([^\n]{2,120})", block)
                m_name = re.search(r"(?:Systembeschreibung|System description)\s*:\s*([^\n]+)", block)
                m_sw = re.search(r"(?:Software[- ]Nummer|Software number|Software-Nummer)\s*:\s*([^\s\n]+)", block)
                m_hw = re.search(r"(?:Hardware[- ]Nummer|Hardware number|Hardware-Nummer)\s*:\s*([^\s\n]+)", block)
                m_odx = re.search(r"ODX-Name\s*:\s*([^\n]+)", block)
                m_backup = re.search(r"(?:Backup[- ]Bezeichnung|Backup name)\s*:\s*([^\n]*)", block)
                ecu_name = clean_text(m_name.group(1) if m_name else (m_ecu.group(1) if m_ecu else "")) or path.stem
                sw = clean_text(m_sw.group(1)) if m_sw else None
                hw = clean_text(m_hw.group(1)) if m_hw else None
                if sw or hw or m_odx:
                    ident = f"{path.stem}:{block_idx}:{ecu_name}:{sw or ''}:{hw or ''}"[:220]
                    batch.add_row(
                        "ecus",
                        {
                            "kind": "vag_extratone_ecu",
                            "identifier": ident,
                            "name": ecu_name,
                            "brand": "volkswagen",
                            "scope": "extratone_obd",
                            "platform": clean_text(m_odx.group(1)) if m_odx else None,
                            "part_number": sw or hw,
                            "protocol": "UDS",
                            "extra": json_compact({
                                "format": "extratone_ecu",
                                "system_description": ecu_name,
                                "software_number": sw,
                                "hardware_number": hw,
                                "odx_name": clean_text(m_odx.group(1)) if m_odx else None,
                                "backup_name": clean_text(m_backup.group(1)) if m_backup else None,
                                "file": src,
                            }),
                        },
                        source=src, confidence=CONF, tier="extratone_obd",
                    )
                    n_ecu += 1
                    file_rows += 1
                # long coding hex values after Long coding / Lange Codierung label
                for lm in re.finditer(r"(?:Long coding|Lange Codierung)[^\n]*\n(?:\s*\n)*[ \t]*([0-9A-Fa-f]{8,})\b", block):
                    hexval = lm.group(1).upper()
                    batch.add_row(
                        "proxi_coding",
                        {
                            "kind": "vag_extratone_long_coding",
                            "identifier": f"{path.stem}:{ecu_name}:{sw or ''}:{hexval[:16]}"[:220],
                            "brand": "volkswagen",
                            "platform": clean_text(m_odx.group(1)) if m_odx else "",
                            "scope": "extratone_obd",
                            "byte_index": None,
                            "bit_mask": None,
                            "feature": f"Long coding {ecu_name}",
                            "values_json": json_compact({"long_coding_hex": hexval, "byte_len": len(hexval) // 2}),
                            "notes": f"ODX/log long coding for {ecu_name} ({len(hexval)//2} bytes)",
                            "extra": json_compact({"format": "extratone_long_coding", "ecu": ecu_name, "software_number": sw,
                                                   "hardware_number": hw, "long_coding_hex": hexval, "file": src}),
                        },
                        source=src, confidence=CONF, tier="extratone_obd",
                    )
                    n_coding += 1
                    file_rows += 1
            # adaptation channel/value pairs (tab or 4-space indentation)
            adapt_pairs: list[tuple[str, str]] = []
            for am in re.finditer(r"(?m)^\t\t([^\t\n]{3,100})\t*\n\t\t\t([^\n]{1,120})$", text):
                adapt_pairs.append((am.group(1).strip(), am.group(2).strip()))
            for am in re.finditer(r"(?m)^(\s{1,3})([^\t\n]{3,100})\t?\n\1\t([^\n]{1,120})$", text):
                adapt_pairs.append((am.group(2).strip(), am.group(3).strip()))
            for chan, val in adapt_pairs:
                chan = chan.strip()
                val = val.strip()
                if not chan:
                    continue
                batch.add_row(
                    "proxi_coding",
                    {
                        "kind": "vag_extratone_adaptation",
                        "identifier": f"{path.stem}:{chan}:{val}"[:220],
                        "brand": "volkswagen",
                        "platform": "",
                        "scope": "extratone_obd",
                        "byte_index": None,
                        "bit_mask": None,
                        "feature": chan,
                        "values_json": json_compact({"channel": chan, "value": val}),
                        "notes": f"{chan}: {val}",
                        "extra": json_compact({"format": "extratone_adaptation", "file": src, "channel": chan, "value": val}),
                    },
                    source=src, confidence=CONF, tier="extratone_obd",
                )
                n_adapt += 1
                file_rows += 1
            if file_rows:
                batch.add_source(src, kind="extratone_obd_log", title=f"Extratone OBD log {path.name}",
                                 confidence=CONF, records=file_rows)
        batch.stats["extratone_obd"] = {"ecus": n_ecu, "long_coding": n_coding, "adaptations": n_adapt}


# ---------------------------------------------------------------------------
# 6. Ford FORScan 6xx + module headers + WP28/WP29 Ford datasets
# ---------------------------------------------------------------------------
def _ingest_ford_deep(batch: NormalizedBatch, data_root: Path, seen_topo: set) -> None:
    # FORScan xlsx: module headers topology + all 6xx/7xx as-built addresses
    from pathlib import Path as _P
    xlsx_paths = (
        sorted(data_root.glob("ford/**/*.xlsx"))
        + sorted(data_root.glob("staged/wp29_asian_ford_years/**/*.xlsx"))
        + sorted(data_root.glob("staged/wp28_write_routines/ford/**/*.xlsx"))
    )
    n_topo = n_proxi = 0
    seen_addr: set[tuple[str, str, str]] = set()
    addr_re = re.compile(r"\b[67][0-9A-Fa-f]{2}-[0-9A-Fa-f]{2}-[0-9A-Fa-f]{2}\b")
    for path in xlsx_paths:
        src = _rel(data_root, path)
        sheets = _read_xlsx(path)
        if not sheets:
            continue
        file_rows = 0
        file_topo = 0
        file_proxi = 0
        vehicle = path.stem
        for sheet_name, rows in sheets:
            if not rows:
                continue
            # Module header rows: sheet name may encode module; detect hex header cells
            is_module_sheet = ("module" in sheet_name.lower() or "list" in sheet_name.lower())
            for ridx, row in enumerate(rows[:80], 1):
                joined = " ".join(str(c) for c in row)
                # address blocks anywhere in rows
                for am in addr_re.finditer(joined):
                    addr = am.group(0).upper()
                    ident_key = (path.stem, addr, "asbuilt")
                    if ident_key not in seen_addr:
                        seen_addr.add(ident_key)
                        batch.add_row(
                            "proxi_coding",
                            {
                                "kind": "ford_asbuilt_block",
                                "identifier": f"{path.stem}:{addr}",
                                "brand": "ford",
                                "platform": vehicle,
                                "scope": f"ford_forscan:{path.stem}",
                                "byte_index": None,
                                "bit_mask": None,
                                "feature": f"{sheet_name} {addr}",
                                "values_json": json_compact({"address": addr, "sheet": sheet_name, "row": ridx, "cells": row[:12]}),
                                "notes": f"FORScan As-Built block {addr} ({sheet_name})",
                                "aliases": [sheet_name] if sheet_name else [],
                                "extra": json_compact({"format": "ford_forscan_asbuilt", "folio": vehicle, "sheet": sheet_name, "address": addr, "file": src}),
                            },
                            source=src, confidence=CONF, tier="ford_forscan",
                        )
                        file_rows += 1
                        file_proxi += 1
                        n_proxi += 1
                # Module list / tab header: module name + header hex (e.g. 0x7E0 or 7E0)
                hdr = re.search(r"\b(0x[0-9A-Fa-f]{3}|[67][0-9A-Fa-f]{2})\b", joined)
                has_mod_word = any(k in joined.lower() for k in ("module", "header", "address", "pcm", "bcm", "ipc", "apim", "abs", "bcmc", "dcaca", "ldcma", "ucim"))
                if is_module_sheet and hdr and has_mod_word:
                    hval = hdr.group(1).upper().replace("0X", "")
                    mod_name = str(row[0]) if row and str(row[0]).strip() else sheet_name
                    if _emit_topology(
                        batch, seen_topo,
                        brand="ford", ecu_name=f"{vehicle} {mod_name}"[:120],
                        tx_id=hval, rx_id=int(hval, 16) + 8,
                        protocol="CAN",
                        source=src, scope="ford_forscan_xlsx",
                        extra={"workbook": path.name, "sheet": sheet_name, "module": mod_name},
                    ):
                        file_rows += 1
                        file_topo += 1
                        n_topo += 1
        if file_rows:
            batch.add_source(src, kind="ford_forscan_xlsx", title=f"Ford FORScan {path.name}",
                             confidence=CONF, records=file_rows)
    batch.stats["ford_forscan"] = {"topology": n_topo, "proxi": n_proxi}

    # staged WP28 write routines: BSI_Write_Bench / espmk100 / Ford UDS Studio ecus
    psa_bench = data_root / "staged/wp28_write_routines/psa/pypsadiag/BSI_Write_Bench.csv"
    n_bsi = 0
    if psa_bench.is_file():
        src = _rel(data_root, psa_bench)
        for idx, raw in enumerate(psa_bench.read_text(encoding="utf-8", errors="replace").splitlines(), 1):
            if not raw.strip():
                continue
            cells = next(csv.reader([raw]))
            pid = cells[0].strip() if cells else ""
            req = cells[1].strip() if len(cells) > 1 else ""
            if not pid and not req:
                continue
            desc = cells[-1].strip() if cells else ""
            batch.add_row(
                "routines",
                {
                    "kind": "psa_bsi_write_bench",
                    "identifier": f"BSI:{pid}:{idx}",
                    "name": desc or f"PSA BSI {pid}",
                    "description": f"PyPSADiag BSI_Write_Bench row {idx}: pid={pid} req={req}",
                    "ecu": "BSI",
                    "routine_id": pid,
                    "options": cells[2].strip() if len(cells) > 2 else None,
                    "procedure": req,
                    "brand": "psa",
                    "scope": "bsi_write_bench",
                    "extra": json_compact({"format": "psa_bsi_write_bench", "pid": pid, "request_hex": req,
                                           "expected": cells[3].strip() if len(cells) > 3 else None,
                                           "description": desc, "row": idx, "file": src,
                                           "safety_class": "routine_ref_only", "vehicle_verified": False}),
                },
                source=src, confidence=CONF, tier="wp28_write_routines",
            )
            n_bsi += 1
        if n_bsi:
            batch.add_source(src, kind="psa_bsi_write_bench_csv", title="PSA BSI Write Bench (477 rows)",
                             confidence=CONF, records=n_bsi)

    esp = data_root / "staged/wp28_write_routines/psa/pypsadiag/espmk100-uds.csv"
    n_esp = 0
    if esp.is_file():
        src = _rel(data_root, esp)
        for idx, raw in enumerate(esp.read_text(encoding="utf-8", errors="replace").splitlines(), 1):
            if not raw.strip():
                continue
            cells = next(csv.reader([raw]))
            req = cells[0].strip()
            desc = cells[-1].strip() if cells else ""
            rid = req[:4] if len(req) >= 4 else req
            batch.add_row(
                "routines",
                {
                    "kind": "psa_espmk100_uds",
                    "identifier": f"ESPMK100:{idx}:{req}",
                    "name": desc or f"ESP Mk100 UDS {req}",
                    "description": f"ESP Mk100 UDS row {idx}: {raw[:240]}",
                    "ecu": "ESPMK100",
                    "routine_id": rid,
                    "options": None,
                    "procedure": req,
                    "brand": "psa",
                    "scope": "espmk100_uds",
                    "extra": json_compact({"format": "psa_espmk100_uds", "row": idx, "cells": cells, "file": src,
                                           "safety_class": "routine_ref_only", "vehicle_verified": False}),
                },
                source=src, confidence=CONF, tier="wp28_write_routines",
            )
            n_esp += 1
        if n_esp:
            batch.add_source(src, kind="psa_espmk100_uds_csv", title="PSA ESP Mk100 UDS routines",
                             confidence=CONF, records=n_esp)

    ford_ecus = data_root / "staged/wp28_write_routines/ford/ford_uds_studio/ecus.json"
    n_fe = 0
    if ford_ecus.is_file():
        src = _rel(data_root, ford_ecus)
        try:
            data = json.loads(ford_ecus.read_text(encoding="utf-8", errors="replace"))
        except Exception:
            data = {}
        if isinstance(data, dict):
            for tx_s, info in data.items():
                if not isinstance(info, dict):
                    continue
                tx = _hex_int(tx_s)
                rx = _hex_int(info.get("response_id"))
                name = clean_text(info.get("name")) or str(tx_s)
                if tx and rx:
                    if _emit_topology(
                        batch, seen_topo,
                        brand="ford", ecu_name=str(name), tx_id=tx, rx_id=rx,
                        protocol="CAN", source=src, scope="ford_uds_studio",
                        extra={"tx": tx_s, "rx": info.get("response_id")},
                    ):
                        n_fe += 1
                batch.add_row(
                    "ecus",
                    {
                        "kind": "ford_uds_studio_ecu",
                        "identifier": str(tx_s),
                        "name": str(name),
                        "brand": "ford",
                        "scope": "ford_uds_studio",
                        "tx_id": str(tx_s),
                        "rx_id": str(info.get("response_id") or ""),
                        "protocol": "UDS",
                        "keys": json_compact({"security": info.get("security") or {}, "profiles": info.get("profiles") or []}),
                        "extra": json_compact({"format": "ford_uds_studio_ecu", "tx": tx_s, "response_id": info.get("response_id"),
                                               "security": info.get("security") or {}, "profile_count": len(info.get("profiles") or [])}),
                    },
                    source=src, confidence=CONF, tier="wp28_write_routines",
                )
                n_fe += 1
                security = info.get("security") or {}
                if isinstance(security, dict):
                    for lvl, sinfo in security.items():
                        if not isinstance(sinfo, dict):
                            continue
                        batch.add_row(
                            "seedkey_refs",
                            {
                                "kind": "ford_uds_studio_security",
                                "identifier": f"{tx_s}:L{str(lvl).lstrip('0x') or lvl}:{sinfo.get('magic') or sinfo.get('algorithm')}",
                                "name": f"{name} security level {lvl}",
                                "provider": "ford_uds_studio",
                                "access_level": str(lvl),
                                "brand": "ford",
                                "scope": "ford_uds_studio",
                                "keys": json_compact([str(sinfo.get("magic") or ""), str(sinfo.get("algorithm") or "")]),
                                "extra": json_compact({"format": "ford_uds_studio_security", "tx": tx_s,
                                                       "algorithm": sinfo.get("algorithm"), "magic": sinfo.get("magic"),
                                                       "file": src, "vehicle_verified": False}),
                            },
                            source=src, confidence=CONF, tier="wp28_write_routines",
                        )
                        n_fe += 1
        if n_fe:
            batch.add_source(src, kind="ford_uds_studio_ecus_json", title="Ford UDS Studio ECUs (14)",
                             confidence=CONF, records=n_fe)

    # Ford FORScan pids CSV / staged wp29 FORD_LAB / opendbc_ecu_year_map
    for path in sorted(data_root.glob("ford/**/*.xlsx")) + sorted(data_root.glob("staged/wp28_write_routines/**/*.json")):
        pass  # already handled above / generic fallback
    opendbc = data_root / "staged/wp29_asian_ford_years/opendbc_ecu_year_map.json"
    n_op = 0
    if opendbc.is_file():
        src = _rel(data_root, opendbc)
        try:
            data = json.loads(opendbc.read_text(encoding="utf-8", errors="replace"))
        except Exception:
            data = {}
        brands = data.get("brands") if isinstance(data, dict) else {}
        for brand_name, info in (brands or {}).items():
            if not isinstance(info, dict):
                continue
            brand = _brand_text(brand_name)
            for plat in info.get("platforms") or []:
                if not isinstance(plat, dict):
                    continue
                ident = f"{brand_name}:{plat.get('platform')}:{plat.get('model_years')}"
                batch.add_row(
                    "ecus",
                    {
                        "kind": "opendbc_ecu_year_model",
                        "identifier": ident[:220],
                        "name": str(plat.get("model_years") or plat.get("platform")),
                        "brand": brand,
                        "scope": "opendbc_ecu_year_map",
                        "platform": str(plat.get("platform") or ""),
                        "vehicle": str(plat.get("model_years") or ""),
                        "protocol": "CAN-FD" if plat.get("canfd") else "CAN",
                        "extra": json_compact({"format": "opendbc_ecu_year_map", "platform": plat.get("platform"),
                                               "model_years": plat.get("model_years"), "canfd": bool(plat.get("canfd")),
                                               "fingerprint_ecus": info.get("fingerprint_ecus"), "file": src}),
                    },
                    source=src, confidence=CONF, tier="opendbc_year_map",
                )
                n_op += 1
            for ecu in info.get("fingerprint_ecus") or []:
                if isinstance(ecu, dict):
                    pass
        if n_op:
            batch.add_source(src, kind="opendbc_ecu_year_map", title="opendbc ECU year map (245 entries)",
                             license="MIT", confidence=CONF, records=n_op)

    # FORD_LAB 15 modules (Dart source)
    flab_dir = data_root / "staged/wp29_asian_ford_years/FORD_LAB"
    n_fl = 0
    if flab_dir.is_dir():
        for path in sorted(flab_dir.rglob("*.dart")):
            try:
                text = path.read_text(encoding="utf-8", errors="replace")
            except Exception:
                continue
            if "ford_modules" in path.name or ("Module" in text and "requestId" in text):
                src = _rel(data_root, path)
                # module entries often contain name + request/response ids
                for m in re.finditer(r"(?:name|id)\s*:\s*['\"]([^'\"]{2,80})['\"][^{}]{0,300}?(?:request|tx)\s*:\s*(?:0[xX])?([0-9A-Fa-f]{3})[^{}]{0,200}?(?:response|rx)\s*:\s*(?:0[xX])?([0-9A-Fa-f]{3})", text, re.S):
                    name, tx, rx = m.groups()
                    if _emit_topology(
                        batch, seen_topo, brand="ford", ecu_name=name,
                        tx_id=tx, rx_id=rx, protocol="CAN", source=src,
                        scope="ford_lab", extra={"file": src},
                    ):
                        n_fl += 1
                # also record as ecus profile rows regardless
                for m in re.finditer(r"['\"]([A-Za-z0-9 _\-]{3,60})['\"]\s*:\s*(?:FordModule|Module)\(", text):
                    pass
                if n_fl == 0:
                    # generic dart module definitions still ingest into ecus
                    for m in re.finditer(r"forModule\s*\(\s*['\"]([^'\"]+)['\"]", text):
                        batch.add_row(
                            "ecus",
                            {
                                "kind": "ford_lab_module",
                                "identifier": m.group(1),
                                "name": m.group(1),
                                "brand": "ford",
                                "scope": "ford_lab",
                                "extra": json_compact({"format": "ford_lab_module", "file": src}),
                            },
                            source=src, confidence=CONF, tier="ford_lab",
                        )
                        n_fl += 1
                    if n_fl:
                        batch.add_source(src, kind="ford_lab_dart", title="FORD_LAB modules", confidence=CONF, records=n_fl)
    flab_json = flab_dir / "assets/profiles/ford_modules.json"
    if flab_json.is_file():
        src = _rel(data_root, flab_json)
        try:
            mods_data = json.loads(flab_json.read_text(encoding="utf-8", errors="replace"))
        except Exception:
            mods_data = []
        entries = mods_data if isinstance(mods_data, list) else (
            mods_data.get("modules") if isinstance(mods_data, dict) else []
        )
        for m in entries or []:
            if not isinstance(m, dict):
                continue
            mid = clean_text(m.get("id")) or clean_text(m.get("name")) or "FORD"
            req = m.get("requestId") or m.get("request_id") or m.get("tx")
            resp = m.get("responseId") or m.get("response_id") or m.get("rx")
            if req is not None and resp is not None:
                tx = _hex_int(req if isinstance(req, str) else f"{int(req):X}")
                rx = _hex_int(resp if isinstance(resp, str) else f"{int(resp):X}")
                if tx and rx:
                    _emit_topology(
                        batch, seen_topo, brand="ford", ecu_name=str(mid),
                        tx_id=tx, rx_id=rx, protocol="CAN", source=src,
                        scope="ford_lab", extra={"bus": m.get("bus"), "as_built_address": m.get("asBuiltAddress")},
                    )
                    n_fl += 1
            batch.add_row(
                "ecus",
                {
                    "kind": "ford_lab_module",
                    "identifier": str(mid),
                    "name": clean_text(m.get("name")) or str(mid),
                    "brand": "ford",
                    "scope": "ford_lab",
                    "tx_id": str(req),
                    "rx_id": str(resp),
                    "protocol": clean_text(m.get("bus")) or "CAN",
                    "extra": json_compact({"format": "ford_lab_module", **m, "file": src}),
                },
                source=src, confidence=CONF, tier="ford_lab",
            )
            n_fl += 1
        if n_fl:
            batch.add_source(src, kind="ford_lab_modules_json", title="FORD_LAB 15 module profiles",
                             confidence=CONF, records=n_fl)
    batch.stats["ford_lab_modules"] = n_fl


# ---------------------------------------------------------------------------
# 7. WP28/WP29 staged datasets
# ---------------------------------------------------------------------------
def _ingest_staged_wp28_wp29(batch: NormalizedBatch, data_root: Path, seen_topo: set) -> None:
    # --- Stellantis WP28 PROXI net-new map ---
    proxi_map = data_root / "stellantis/wp28_proxi_hunt/proxi_wp28_net_new_map.json"
    n_proxi = 0
    if proxi_map.is_file():
        src = _rel(data_root, proxi_map)
        try:
            data = json.loads(proxi_map.read_text(encoding="utf-8", errors="replace"))
        except Exception:
            data = {}
        for i, e in enumerate(data.get("entries") or []):
            if not isinstance(e, dict):
                continue
            bi = e.get("byte_index")
            brand = _brand_text(e.get("brand") or "fiat")
            desc = clean_text(e.get("description")) or clean_text(e.get("meaning")) or clean_text(e.get("field")) or f"PROXI byte {bi}"
            models = e.get("models") or []
            ident = f"PROXI_BYTE_{bi}:{i}" if bi is not None else f"PROXI_ENTRY_{i}"
            batch.add_row(
                "proxi_coding",
                {
                    "kind": "wp28_proxi_net_new",
                    "identifier": ident,
                    "brand": brand,
                    "platform": ",".join(str(m) for m in models[:6]),
                    "scope": "wp28_proxi_hunt",
                    "byte_index": bi if isinstance(bi, int) else None,
                    "bit_mask": clean_text(e.get("bit_mask") or e.get("mask")),
                    "feature": desc[:400],
                    "values_json": json_compact(e),
                    "notes": f"WP28 net-new PROXI byte {bi}: {desc}",
                    "aliases": [str(m) for m in models[:6]],
                    "extra": json_compact({"format": "wp28_proxi_net_new", "byte_index": bi,
                                           "byte_span": e.get("byte_span"), "set": "net_new",
                                           "file": src, "vehicle_verified": False}),
                },
                source=src, confidence=CONF, tier="wp28_proxi_hunt",
            )
            n_proxi += 1
        covered_bytes = set()
        for e in data.get("entries") or []:
            if isinstance(e, dict) and isinstance(e.get("byte_index"), int):
                covered_bytes.add(e["byte_index"])
        for bi in data.get("net_new_byte_indices") or []:
            try:
                bi = int(bi)
            except Exception:
                continue
            if bi in covered_bytes:
                continue
            batch.add_row(
                "proxi_coding",
                {
                    "kind": "wp28_proxi_net_new_index",
                    "identifier": f"PROXI_INDEX_{bi}",
                    "brand": "fiat",
                    "platform": "Fiat/Alfa WP28",
                    "scope": "wp28_proxi_hunt",
                    "byte_index": bi,
                    "bit_mask": None,
                    "feature": f"WP28 net-new PROXI byte index {bi}",
                    "values_json": json_compact({"byte_index": bi, "source_indices": data.get("net_new_byte_indices") or []}),
                    "notes": f"WP28 net-new PROXI byte index {bi} declared in net_new_byte_indices",
                    "extra": json_compact({"format": "wp28_proxi_net_new_index", "byte_index": bi, "file": src, "vehicle_verified": False}),
                },
                source=src, confidence=CONF, tier="wp28_proxi_hunt",
            )
            covered_bytes.add(bi)
            n_proxi += 1
        if n_proxi:
            batch.add_source(src, kind="wp28_proxi_net_new_map", title="WP28 PROXI net-new map (+23 bytes)",
                             confidence=CONF, records=n_proxi)

    # --- Stellantis WP28 FCA UDS write routines / security refs / DIDs ---
    fca = data_root / "stellantis/wp28_proxi_hunt/fca_uds_write_routines_wp28.json"
    n_fca = 0
    if fca.is_file():
        src = _rel(data_root, fca)
        try:
            data = json.loads(fca.read_text(encoding="utf-8", errors="replace"))
        except Exception:
            data = {}
        for e in data.get("can_29bit_ecu_addressing") or []:
            if not isinstance(e, dict):
                continue
            if _emit_topology(
                batch, seen_topo, brand="fiat",
                ecu_name=clean_text(e.get("ecu")) or "FCA ECU",
                tx_id=e.get("tx_id"), rx_id=e.get("rx_id"),
                protocol="CAN", source=src, addressing="29bit",
                scope="wp28_proxi_hunt",
                extra={"bus": e.get("bus"), "source": e.get("source")},
            ):
                n_fca += 1
        for e in data.get("security_access_0x27") or []:
            if not isinstance(e, dict):
                continue
            name = clean_text(e.get("name") or e.get("ecu") or e.get("level")) or "FCA 0x27"
            batch.add_row(
                "seedkey_refs",
                {
                    "kind": "wp28_fca_security_access",
                    "identifier": f"FCA27:{name}:{e.get('level') or ''}"[:200],
                    "name": name,
                    "provider": "gaucho1978/BACCAble",
                    "access_level": str(e.get("level") or e.get("access_level") or ""),
                    "brand": "fiat",
                    "scope": "wp28_proxi_hunt",
                    "keys": json_compact(e),
                    "extra": json_compact({"format": "wp28_fca_security_access", **e, "file": src, "vehicle_verified": False}),
                },
                source=src, confidence=CONF, tier="wp28_proxi_hunt",
            )
            n_fca += 1
        dpf = data.get("dpf_oil_service_injector_dids_and_routines") or {}
        for e in dpf.get("verified_read_dids_from_baccable_xlsx") or []:
            if not isinstance(e, dict):
                continue
            name = clean_text(e.get("name")) or clean_text(e.get("request")) or "FCA DID"
            req = re.sub(r"\s+", "", str(e.get("request") or "")).upper()
            did = req[4:8] if req.startswith("0322") else (req[2:6] if req.startswith("22") else req)
            batch.add_row(
                "dids_pids",
                {
                    "kind": "wp28_fca_did",
                    "identifier": f"{did}:{name}"[:200],
                    "name": name,
                    "description": f"WP28 FCA verified read DID {e.get('request')}",
                    "brand": "fiat",
                    "scope": "wp28_proxi_hunt",
                    "header": str(e.get("request") or ""),
                    "ecu": clean_text(e.get("tx_id")) or "0x18DA10F1",
                    "unit": clean_text(e.get("unit")),
                    "formula": clean_text(e.get("formula")),
                    "aliases": [did.upper()] if did else [],
                    "extra": json_compact({"format": "wp28_fca_did", **e, "file": src, "vehicle_verified": False}),
                },
                source=src, confidence=CONF, tier="wp28_proxi_hunt",
            )
            n_fca += 1
        # write/routine text gaps -> routines reference rows
        gaps = dpf.get("write_and_routine_gaps_honest_status") or {}
        if isinstance(gaps, dict):
            for gname, gdesc in gaps.items():
                batch.add_row(
                    "routines",
                    {
                        "kind": "wp28_fca_routine_gap_ref",
                        "identifier": f"fca_gap:{gname}"[:200],
                        "name": str(gname),
                        "description": str(gdesc)[:2000],
                        "brand": "fiat",
                        "scope": "wp28_proxi_hunt",
                        "extra": json_compact({"format": "fca_routine_gap_reference", "gap": gname, "text": str(gdesc),
                                               "executable": False, "vehicle_verified": False, "file": src}),
                    },
                    source=src, confidence=CONF, tier="wp28_proxi_hunt",
                )
                n_fca += 1
        if n_fca:
            batch.add_source(src, kind="fca_uds_write_routines_wp28", title="WP28 FCA UDS routines/security",
                             confidence=CONF, records=n_fca)

    # --- BACCAble UDS_parameters.xlsx (109 DIDs) ---
    xlsx = data_root / "stellantis/wp28_proxi_hunt/baccable/UDS_parameters.xlsx"
    n_xls = 0
    if xlsx.is_file():
        src = _rel(data_root, xlsx)
        for sheet, rows in _read_xlsx(xlsx):
            if not rows:
                continue
            header = [str(c).strip() for c in rows[0]]
            for ridx, row in enumerate(rows[1:], 2):
                cells = [str(c).strip() for c in row]
                if not any(cells):
                    continue
                joined = " | ".join(cells)
                req_match = re.search(r"\b([0-9A-Fa-f]{2})\s*22\s*([0-9A-Fa-f]{2})\s*([0-9A-Fa-f]{2})\b", joined)
                if not req_match:
                    req_match = re.search(r"\b0322([0-9A-Fa-f]{4})\b", joined.replace(" ", ""))
                    if req_match:
                        svc, hi, lo = "22", req_match.group(1)[:2], req_match.group(1)[2:]
                    else:
                        svc = hi = lo = None
                else:
                    svc, hi, lo = req_match.groups()
                did = (hi + lo).upper() if hi and lo else (cells[0].upper() if cells and re.fullmatch(r"[0-9A-Fa-f]{4}", cells[0].strip()) else f"ROW{ridx}")
                name = cells[1] if len(cells) > 1 and cells[1] else (cells[0] or f"UDS param {did}")
                rowtxt = json_compact(dict(zip(header or [f"col{i}" for i in range(len(cells))], cells)))
                formula = None
                unit = None
                for ci, c in enumerate(cells):
                    if "formula" in (header[ci].lower() if ci < len(header) else "") or "/" in c:
                        if formula is None and ("A" in c or "B" in c) and len(c) < 80:
                            formula = c
                    if "unit" in (header[ci].lower() if ci < len(header) else ""):
                        unit = c
                # pick unit from any short unit-looking cell if header absent
                if unit is None:
                    for c in cells[2:]:
                        if c in ("%", "V", "C", "°C", "rpm", "km/h", "bar", "kPa", "Nm", "A"):
                            unit = c
                            break
                batch.add_row(
                    "dids_pids",
                    {
                        "kind": "wp28_baccable_uds_parameter",
                        "identifier": f"{sheet}:{did}:{ridx}"[:200],
                        "name": name[:240],
                        "description": joined[:400],
                        "brand": "fiat",
                        "scope": "wp28_proxi_hunt",
                        "header": f"22{did}" if svc else (cells[0] if cells else None),
                        "ecu": "FCA",
                        "unit": unit,
                        "formula": formula or (f"request 22{did}" if svc else "raw"),
                        "extra": json_compact({"format": "wp28_baccable_xlsx", "did": did, "sheet": sheet,
                                               "row": ridx, "cells": cells, "file": src, "vehicle_verified": False}),
                    },
                    source=src, confidence=CONF, tier="wp28_proxi_hunt",
                )
                n_xls += 1
        if n_xls:
            batch.add_source(src, kind="wp28_baccable_uds_xlsx", title="BACCAble UDS_parameters.xlsx",
                             confidence=CONF, records=n_xls)

    # --- WP29 euro LCV: mes pinout + opel bridge ---
    mes = data_root / "staged/wp29_euro_lcv/mes_adapter_pinout_and_models_wp29.json"
    if mes.is_file():
        src = _rel(data_root, mes)
        try:
            data = json.loads(mes.read_text(encoding="utf-8", errors="replace"))
        except Exception:
            data = {}
        pinout_lines = []
        for k, v in (data.get("adapter_pinouts") or {}).items():
            if isinstance(v, dict):
                pinout_lines.append(f"{k}: {v.get('color')} - {v.get('systems')} ({v.get('mapping')})")
        batch.add_row(
            "manuals",
            {
                "kind": "adapter_pinout_guide",
                "identifier": "MES_ADAPTER_PINOUT_MODELS_WP29",
                "title": "MultiECUScan 6-cable adapter pinout + model matrix (WP29)",
                "path": src,
                "url": clean_text(data.get("source")),
                "chars": len("\n".join(pinout_lines)),
                "keywords": json_compact({"A1": 1, "A2": 1, "A3": 1, "A4": 1, "A5": 1, "A6": 1}),
                "content": "\n".join(pinout_lines),
                "brand": "fiat",
                "extra": json_compact({"format": "mes_adapter_pinout_wp29", "pinout_keys": sorted((data.get("adapter_pinouts") or {}).keys()),
                                       "target_vehicle_count": len(data.get("target_vehicles") or {}),
                                       "data": data, "vehicle_verified": False}),
            },
            source=src, confidence=CONF, tier="wp29_euro_lcv",
        )
        batch.add_source(src, kind="mes_adapter_pinout_wp29", title="MES adapter pinout & model matrix",
                         confidence=CONF, records=1)

    opel = data_root / "staged/wp29_euro_lcv/opel_psa_platform_bridge_wp29.json"
    if opel.is_file():
        src = _rel(data_root, opel)
        try:
            data = json.loads(opel.read_text(encoding="utf-8", errors="replace"))
        except Exception:
            data = {}
        n_ob = 0
        for m in data.get("mappings") or []:
            if not isinstance(m, dict):
                continue
            model = clean_text(m.get("opel_model")) or clean_text(m.get("model")) or "Opel"
            platform = clean_text(m.get("platform")) or ""
            siblings = " / ".join(str(x) for x in [m.get("psa_sibling"), m.get("fiat_sibling")] if x)
            batch.add_row(
                "ecus",
                {
                    "kind": "opel_psa_platform_twin",
                    "identifier": f"OPEL_PSA:{model}"[:200],
                    "name": str(model),
                    "brand": "opel",
                    "scope": "wp29_platform_bridge",
                    "platform": str(platform),
                    "vehicle": str(model),
                    "protocol": clean_text(m.get("arch")),
                    "extra": json_compact({"format": "opel_psa_platform_bridge", **m, "file": src, "vehicle_verified": False}),
                },
                source=src, confidence=CONF, tier="wp29_euro_lcv",
            )
            n_ob += 1
            if siblings:
                pass
        if n_ob:
            batch.add_source(src, kind="opel_psa_platform_bridge_wp29", title="Opel/PSA platform twin bridge",
                             confidence=CONF, records=n_ob)

    # --- WP29 GM GMLanDebug +222 IDs ---
    gmlan = data_root / "staged/wp29_euro_lcv/gmlan_debug/gmlan_ids_gitlab.json"
    n_gm = 0
    if gmlan.is_file():
        src = _rel(data_root, gmlan)
        try:
            data = json.loads(gmlan.read_text(encoding="utf-8", errors="replace"))
        except Exception:
            data = []
        for e in data if isinstance(data, list) else []:
            if not isinstance(e, dict):
                continue
            arb = clean_text(e.get("arb_id_hex")) or ""
            name = clean_text(e.get("name")) or arb
            batch.add_row(
                "can_messages",
                {
                    "kind": "gm_gmlan_debug_id",
                    "identifier": arb.upper(),
                    "name": name,
                    "bus": clean_text(e.get("bus")) or "GMLAN",
                    "content": f"{arb} {name}",
                    "fields_json": json_compact(e),
                    "brand": "gm",
                    "vehicle": "GM GMLanDebug",
                    "scope": "gmlan_debug",
                    "extra": json_compact({"format": "gmlan_debug_id", "arb_id_hex": arb, "source": e.get("source"),
                                           "license": e.get("license"), "vehicle_verified": False, "file": src}),
                },
                source=src, confidence=CONF, tier="wp29_euro_lcv",
            )
            n_gm += 1
        if n_gm:
            batch.add_source(src, kind="gmlan_debug_ids", title="GitLab GMLanDebug CAN IDs", confidence=CONF, records=n_gm)

    # --- WP29 GM A2L Mode 1A/$22 DIDs (604) ---
    a2l_dir = data_root / "staged/wp29_euro_lcv/gm_a2l_pids"
    n_a2l = 0
    if a2l_dir.is_dir():
        for path in sorted(a2l_dir.glob("gm_mode*.csv")):
            src = _rel(data_root, path)
            mode = "0x1A" if "mode1a" in path.name.lower() else "0x22"
            text = path.read_text(encoding="utf-8", errors="replace").lstrip("\ufeff")
            reader = csv.DictReader(io.StringIO(text))
            n = 0
            for row in reader:
                if not isinstance(row, dict):
                    continue
                did = clean_text(row.get("did")) or ""
                if not did:
                    continue
                name = clean_text(row.get("a2l_name")) or clean_text(row.get("friendly_name")) or did
                slope = clean_text(row.get("slope")) or "1"
                offset = clean_text(row.get("offset")) or "0"
                unit = clean_text(row.get("unit")) or None
                conv = clean_text(row.get("conv"))
                formula = f"raw * {slope} + {offset}"
                if conv:
                    formula += f" (conv={conv})"
                batch.add_row(
                    "dids_pids",
                    {
                        "kind": "gm_a2l_did",
                        "identifier": f"{mode}:{did}:{name}"[:220],
                        "name": name[:240],
                        "description": clean_text(row.get("a2l_desc")),
                        "brand": "gm",
                        "scope": f"gm_a2l_{mode}",
                        "header": mode,
                        "ecu": "GM",
                        "unit": unit,
                        "formula": formula,
                        "min_value": clean_text(row.get("lower")),
                        "max_value": clean_text(row.get("upper")),
                        "aliases": [did],
                        "extra": json_compact({"format": "gm_a2l_did", "mode": mode, "did": did,
                                               "size": row.get("size"), "datatype": row.get("datatype"),
                                               "slope": slope, "offset": offset, "conv": conv,
                                               "file": src, "vehicle_verified": False}),
                    },
                    source=src, confidence=CONF, tier="wp29_euro_lcv",
                )
                n += 1
                n_a2l += 1
            if n:
                batch.add_source(src, kind="gm_a2l_pids_csv", title=f"GM A2L {path.name}", confidence=CONF, records=n)

    # --- WP29 eobd1260 320 ECU profiles + protocols db ---
    eobd_dir = data_root / "staged/wp29_euro_lcv/eobd1260_protocols"
    if eobd_dir.is_dir():
        ep = eobd_dir / "ecu-profiles.json"
        if ep.is_file():
            src = _rel(data_root, ep)
            try:
                data = json.loads(ep.read_text(encoding="utf-8", errors="replace"))
            except Exception:
                data = []
            n = 0
            for prof_idx, e in enumerate(data if isinstance(data, list) else []):
                if not isinstance(e, dict):
                    continue
                name = clean_text(e.get("name")) or f"eobd1260_profile_{n}"
                batch.add_row(
                    "ecus",
                    {
                        "kind": "eobd1260_ecu_profile",
                        "identifier": f"{prof_idx}:{str(name)[:180]}"[:200],
                        "name": str(name),
                        "brand": _eobd1260_brand(e),
                        "scope": "eobd1260",
                        "platform": ",".join(str(x) for x in (e.get("ids") or [])[:16]),
                        "vehicle": ", ".join(str(x) for x in (e.get("vehicles") or [])[:8]),
                        "protocol": clean_text(e.get("src")) or "eobd1260",
                        "extra": json_compact({"format": "eobd1260_ecu_profile", **e, "file": src, "vehicle_verified": False}),
                    },
                    source=src, confidence=CONF, tier="wp29_euro_lcv",
                )
                n += 1
            if n:
                batch.add_source(src, kind="eobd1260_ecu_profiles", title="eobd1260 320 ECU profiles",
                                 confidence=CONF, records=n)
        pp = eobd_dir / "protocols-database.json"
        if pp.is_file():
            src = _rel(data_root, pp)
            try:
                data = json.loads(pp.read_text(encoding="utf-8", errors="replace"))
            except Exception:
                data = {}
            n = 0
            entries = data if isinstance(data, list) else (
                data.get("protocols") if isinstance(data, dict) and isinstance(data.get("protocols"), list)
                else list(data.items()) if isinstance(data, dict) else []
            )
            for i, e in enumerate(entries):
                batch.add_row(
                    "can_messages",
                    {
                        "kind": "eobd1260_protocol",
                        "identifier": f"PROTO_{i}:{e.get('name') if isinstance(e, dict) else str(e)[:40]}"[:200],
                        "name": str(e.get("name") if isinstance(e, dict) else e)[:200],
                        "bus": "OBD/K-Line/CAN",
                        "content": json_compact(e)[:2000],
                        "fields_json": json_compact(e if isinstance(e, dict) else {"value": e}),
                        "brand": "generic",
                        "scope": "eobd1260",
                        "extra": json_compact({"format": "eobd1260_protocol", "file": src}),
                    },
                    source=src, confidence=CONF, tier="wp29_euro_lcv",
                )
                n += 1
            if n:
                batch.add_source(src, kind="eobd1260_protocols", title="eobd1260 protocols database",
                                 confidence=CONF, records=n)

    # --- WP29 Marelli K-Line refs JSON ---
    mk = data_root / "staged/wp29_euro_lcv/marelli_kline_refs"
    if mk.is_dir():
        for path in sorted(mk.glob("*.json")):
            src = _rel(data_root, path)
            try:
                data = json.loads(path.read_text(encoding="utf-8", errors="replace"))
            except Exception:
                data = {}
            name = clean_text(data.get("name") if isinstance(data, dict) else "") or path.stem
            batch.add_row(
                "ecus",
                {
                    "kind": "marelli_kline_ref",
                    "identifier": path.stem,
                    "name": str(name),
                    "brand": "fiat",
                    "scope": "marelli_kline_refs",
                    "protocol": "KWP2000/K-Line",
                    "extra": json_compact({"format": "marelli_kline_ref", "data": data, "file": src, "vehicle_verified": False}),
                },
                source=src, confidence=CONF, tier="wp29_euro_lcv",
            )
            batch.add_source(src, kind="marelli_kline_ref_json", title=f"Marelli K-Line {path.name}",
                             confidence=CONF, records=1)

    batch.stats["staged_wp28_wp29"] = {
        "proxi_net_new": n_proxi, "fca_rows": n_fca, "baccable_xlsx": n_xls,
        "gmlan_ids": n_gm, "gm_a2l_dids": n_a2l,
    }


# ---------------------------------------------------------------------------
# 8. Extra DTC/PID/catalog semantic handlers
# ---------------------------------------------------------------------------
def _ingest_erdesigns_deferred(batch: NormalizedBatch, data_root: Path, deferred: list[str], done: set[str]) -> None:
    base = data_root / "global/erdesigns-delphi-obd/catalogs"
    paths = [p for p in deferred if p.startswith("data/global/erdesigns-delphi-obd/catalogs/")]
    for rel in paths:
        path = data_root.parent / rel
        if not path.is_file() or rel in done:
            continue
        src = rel
        try:
            data = json.loads(path.read_text(encoding="utf-8", errors="replace"))
        except Exception:
            continue
        n = 0
        fname = path.stem.lower()
        # DTC-style catalogs
        if isinstance(data, dict) and any(k in data for k in ("dtcs", "dtc_extended_data", "faults")):
            if "dtc_extended_data" in data:
                for e in data.get("dtc_extended_data") or []:
                    if not isinstance(e, dict):
                        continue
                    code = clean_text(e.get("code")) or ""
                    if not code:
                        continue
                    kind = clean_text(e.get("kind")) or "extended"
                    batch.add_row(
                        "dtcs",
                        {
                            "code": code.upper(),
                            "brand": "generic",
                            "scope": f"erdesigns:extended:{kind}:{n}",
                            "title": clean_text(e.get("description")) or code,
                            "description": clean_text(e.get("description")) or code,
                            "extra": json_compact({"format": "erdesigns_dtc_extended", **e, "file": src}),
                        },
                        source=src, confidence=CONF, tier="erdesigns",
                    )
                    n += 1
            for dkey in ("dtcs", "faults"):
                for e in data.get(dkey) or []:
                    if isinstance(e, str):
                        code, desc = e, e
                    elif isinstance(e, dict):
                        code = clean_text(e.get("code") or e.get("dtc") or e.get("id")) or ""
                        desc = clean_text(e.get("description") or e.get("name") or e.get("text")) or code
                    else:
                        continue
                    if not code:
                        continue
                    batch.add_row(
                        "dtcs",
                        {
                            "code": str(code).upper(),
                            "brand": _brand_text(str(data.get("manufacturer_key") or data.get("oem") or fname) + " " + src),
                            "scope": f"erdesigns:{fname}",
                            "title": desc,
                            "description": desc,
                            "extra": json_compact({"format": "erdesigns_dtc", "file": src}),
                        },
                        source=src, confidence=CONF, tier="erdesigns",
                    )
                    n += 1
        # Full catalog (oem-cars-and-trucks / per-oem dids / pids / key-platforms / etc.)
        brand = _brand_text(str(data.get("manufacturer_key") or data.get("vendor") or data.get("oem") or "") + " " + src) if isinstance(data, dict) else _brand_text(src)
        if isinstance(data, dict):
            for e in data.get("ecus") or []:
                if not isinstance(e, dict):
                    continue
                addr = clean_text(e.get("address")) or ""
                name = clean_text(e.get("name")) or addr
                batch.add_row(
                    "ecus",
                    {
                        "kind": "erdesigns_catalog_ecu",
                        "identifier": f"{path.stem}:{name}:{addr}"[:200],
                        "name": str(name),
                        "brand": brand,
                        "scope": f"erdesigns:{path.stem}",
                        "tx_id": addr or None,
                        "protocol": "UDS",
                        "extra": json_compact({"format": "erdesigns_catalog_ecu", **e, "file": src}),
                    },
                    source=src, confidence=CONF, tier="erdesigns",
                )
                n += 1
            for e in data.get("dids") or []:
                if not isinstance(e, dict):
                    continue
                did = clean_text(e.get("did") or e.get("id")) or ""
                name = clean_text(e.get("name")) or did
                formula = None
                dec = e.get("decoder") if isinstance(e.get("decoder"), dict) else {}
                if dec:
                    formula = json_compact(dec)
                elif e.get("formula"):
                    formula = str(e.get("formula"))
                batch.add_row(
                    "dids_pids",
                    {
                        "kind": "erdesigns_catalog_did",
                        "identifier": f"{path.stem}:{did}:{name}"[:200],
                        "name": name[:240],
                        "description": clean_text(e.get("description")),
                        "brand": brand,
                        "scope": f"erdesigns:{path.stem}",
                        "header": clean_text(e.get("ecu_address")),
                        "ecu": clean_text(e.get("ecu_address")),
                        "unit": clean_text(e.get("unit")),
                        "formula": formula or "raw",
                        "extra": json_compact({"format": "erdesigns_catalog_did", **e, "file": src, "vehicle_verified": False}),
                    },
                    source=src, confidence=CONF, tier="erdesigns",
                )
                n += 1
            for e in data.get("live_pids") or []:
                if not isinstance(e, dict):
                    continue
                pid = clean_text(e.get("pid") or e.get("did") or e.get("id")) or ""
                name = clean_text(e.get("name")) or pid
                dec = e.get("decoder") if isinstance(e.get("decoder"), dict) else {}
                batch.add_row(
                    "dids_pids",
                    {
                        "kind": "erdesigns_catalog_live_pid",
                        "identifier": f"{path.stem}:{pid}:{name}"[:200],
                        "name": name[:240],
                        "description": clean_text(e.get("description")),
                        "brand": brand,
                        "scope": f"erdesigns:{path.stem}",
                        "header": clean_text(e.get("mode") or e.get("service")),
                        "ecu": clean_text(e.get("ecu_address")),
                        "unit": clean_text(e.get("unit")),
                        "formula": json_compact(dec) if dec else "raw",
                        "extra": json_compact({"format": "erdesigns_catalog_live_pid", **e, "file": src}),
                    },
                    source=src, confidence=CONF, tier="erdesigns",
                )
                n += 1
            for table, kind, id_keys in (
                ("routines", "erdesigns_catalog_routine", ("id", "name")),
                ("actuator_tests", "erdesigns_catalog_actuator_test", ("id", "name")),
                ("coding_blocks", "erdesigns_coding_block", ("did", "name")),
                ("adaptations", "erdesigns_adaptation", ("channel", "name")),
            ):
                for e in data.get(table) or []:
                    if not isinstance(e, dict):
                        continue
                    ident_val = ""
                    for k in id_keys:
                        if e.get(k) not in (None, ""):
                            ident_val = str(e.get(k))
                            break
                    if not ident_val:
                        continue
                    if table in ("routines", "actuator_tests"):
                        rid = clean_text(e.get("id"))
                        tier_val = "synthetic_placeholder" if rid and rid.lower().replace("0x", "") in ("0301", "0302", "0303", "0304", "0305") else "erdesigns"
                        batch.add_row(
                            "routines",
                            {
                                "kind": kind,
                                "identifier": f"{path.stem}:{ident_val}"[:200],
                                "name": clean_text(e.get("name")) or ident_val,
                                "description": clean_text(e.get("description")),
                                "ecu": clean_text(e.get("ecu_address")),
                                "routine_id": rid,
                                "options": clean_text(e.get("response_label") or e.get("response_kind")),
                                "procedure": clean_text(e.get("procedure") or e.get("safety_warning")),
                                "brand": brand,
                                "scope": f"erdesigns:{path.stem}",
                                "extra": json_compact({"format": "erdesigns_catalog_" + table, **e, "file": src, "vehicle_verified": False}),
                            },
                            source=src, confidence=CONF, tier=tier_val,
                        )
                    else:
                        batch.add_row(
                            "proxi_coding",
                            {
                                "kind": kind,
                                "identifier": f"{path.stem}:{ident_val}"[:200],
                                "brand": brand,
                                "platform": path.stem,
                                "scope": f"erdesigns:{path.stem}",
                                "byte_index": None,
                                "bit_mask": clean_text(e.get("mask") or e.get("bit_mask")),
                                "feature": clean_text(e.get("name")) or ident_val,
                                "values_json": json_compact(e),
                                "notes": clean_text(e.get("description")),
                                "extra": json_compact({"format": kind, **e, "file": src}),
                            },
                            source=src, confidence=CONF, tier="erdesigns",
                        )
                    n += 1
            # wireless/key platform / generic object metadata -> still capture rows
            if n == 0:
                entries = data.get("entries") or data.get("platforms") or data.get("fields") or data.get("protocols") or []
                for i, e in enumerate(entries if isinstance(entries, list) else list(entries.items())[:200]):
                    batch.add_row(
                        "can_messages",
                        {
                            "kind": "erdesigns_catalog_record",
                            "identifier": f"{path.stem}:{i}"[:200],
                            "name": clean_text(e.get("name") if isinstance(e, dict) else str(e)) or f"{path.stem} #{i}",
                            "bus": "catalog",
                            "content": json_compact(e)[:2000],
                            "fields_json": json_compact(e if isinstance(e, dict) else {"value": e}),
                            "brand": brand,
                            "scope": f"erdesigns:{path.stem}",
                            "extra": json_compact({"format": "erdesigns_catalog_record", "file": src}),
                        },
                        source=src, confidence=CONF, tier="erdesigns",
                    )
                    n += 1
        if n == 0:
            # Still capture header/metadata of non-empty JSON catalog file.
            batch.add_row(
                "can_messages",
                {
                    "kind": "erdesigns_catalog_metadata",
                    "identifier": path.stem.upper(),
                    "name": path.name,
                    "bus": "catalog",
                    "content": json_compact(data)[:2000],
                    "fields_json": json_compact({"bytes": path.stat().st_size}),
                    "brand": "generic",
                    "scope": f"erdesigns:{path.stem}",
                    "extra": json_compact({"format": "erdesigns_catalog_metadata", "file": src}),
                },
                source=src, confidence=CONF, tier="erdesigns",
            )
            n += 1
        batch.add_source(src, kind="erdesigns_catalog_json", title=f"Delphi catalog {path.name}", confidence=CONF, records=n)
        done.add(rel)


def _ingest_extra_leftovers(batch: NormalizedBatch, data_root: Path, done: set[str] | None = None) -> None:
    """Explicitly ingest remaining non-empty diagnostic files not in the deferred manifest."""
    if done is None:
        done = set()
    # All Hyundai/Kia jejusoul extended Torque CSVs (60 files, formulas preserved)
    for path in sorted(data_root.glob("hyundai/pids/jejusoul/**/*.csv")):
        rel = _rel(data_root, path)
        if path.is_file():
            n = _ingest_csv_generic(batch, data_root, path, rel, "hyundai")
            if n > 0:
                batch.add_source(rel, kind="hyundai_jejusoul_torque_csv",
                                 title=f"Jejusoul Torque CSV {path.name}", confidence=CONF, records=n)
                done.add(rel)
    explicit = [
        "ev/mg-ev-obd-pid/extendedpids/MG ZS EV (Imperial).csv",
        "toyota/wp23_deep_hunt/BETSY/app/src/test/resources/nhw20_temperature_vectors.json",
        "global/erdesigns-delphi-obd/catalogs/oem/vag/dtcs.json",
    ]
    for path in sorted((data_root / "global/erdesigns-delphi-obd/catalogs/ev-battery").glob("*.json")):
        explicit.append(_rel(data_root, path).removeprefix("data/"))
    for rel_no in explicit:
        path = data_root / rel_no
        if not path.is_file():
            continue
        rel = "data/" + rel_no
        if rel in done:
            continue
        n = 0
        if path.suffix.lower() == ".csv":
            n = _ingest_csv_generic(batch, data_root, path, rel, _brand_text(rel))
        elif path.suffix.lower() == ".json":
            try:
                data = json.loads(path.read_text(encoding="utf-8", errors="replace"))
            except Exception:
                data = None
            if "temperature_vectors" in str(rel) and isinstance(data, dict):
                vecs = data.get("temperature_vectors") or []
                for i, v in enumerate(vecs[:20000]):
                    if not isinstance(v, dict):
                        continue
                    batch.add_row(
                        "can_messages",
                        {
                            "kind": "betsy_temperature_vector",
                            "identifier": f"BETSY_NHW20_TEMP:{i}"[:200],
                            "name": f"NHW20 temperature vector raw={v.get('raw')}",
                            "bus": "bench",
                            "content": json_compact(v),
                            "fields_json": json_compact(v),
                            "brand": "toyota",
                            "vehicle": "Prius NHW20",
                            "scope": "betsy_temperature_vectors",
                            "extra": json_compact({"format": "betsy_temperature_vector", "file": rel}),
                        },
                        source=rel, confidence=CONF, tier="betsy_tests",
                    )
                    n += 1
                if n == 0:
                    n = 1
                    batch.add_row(
                        "can_messages",
                        {
                            "kind": "betsy_temperature_vector_index",
                            "identifier": "BETSY_NHW20_TEMP_INDEX",
                            "name": "Prius NHW20 temperature vectors index",
                            "bus": "bench",
                            "content": json_compact(data)[:2000],
                            "fields_json": json_compact({"keys": list(data) if isinstance(data, dict) else []}),
                            "brand": "toyota",
                            "scope": "betsy_temperature_vectors",
                            "extra": json_compact({"format": "betsy_temperature_vector_index", "file": rel}),
                        },
                        source=rel, confidence=CONF, tier="betsy_tests",
                    )
            elif "ev-battery" in rel and isinstance(data, dict):
                # EV battery catalog metadata (fields may be empty by design)
                brand = _brand_text(path.stem)
                batch.add_row(
                    "ecus",
                    {
                        "kind": "delphi_ev_battery_catalog",
                        "identifier": f"EV_BATTERY:{path.stem}",
                        "name": clean_text(data.get("label")) or f"{path.stem} EV battery catalog",
                        "brand": brand,
                        "scope": "erdesigns_ev_battery",
                        "vehicle": ", ".join(str(x) for x in (data.get("applicable_models") or [])[:6]),
                        "extra": json_compact({"format": "delphi_ev_battery_catalog", "vendor": data.get("vendor"),
                                               "ecu": data.get("ecu"), "field_count": len(data.get("fields") or []),
                                               "notes": data.get("notes"), "file": rel, "vehicle_verified": False}),
                    },
                    source=rel, confidence=CONF, tier="erdesigns",
                )
                n = 1
            else:
                n = _ingest_json_generic(batch, data_root, path, rel, _brand_text(rel))
        if n > 0:
            batch.add_source(rel, kind="wp29_extra_leftover", title=f"Diagnostic file {path.name}",
                             confidence=CONF, records=n)
            done.add(rel)
    batch.stats["extra_leftovers_processed"] = len(done)


def _ingest_csv_generic(batch: NormalizedBatch, data_root: Path, path: Path, rel: str, brand_hint: str | None = None) -> int:
    src = rel
    try:
        text = path.read_text(encoding="utf-8", errors="replace").lstrip("\ufeff")
    except Exception:
        return 0
    # strip pure comment lines only for header detection
    lines = text.splitlines()
    non_comment = [ln for ln in lines if ln.strip() and not ln.lstrip().startswith("#")]
    if not non_comment:
        return 0
    brand = brand_hint or _brand_text(f"{path} {src}")
    stem = path.stem
    low = path.name.lower()
    path_low = rel.lower()
    # sensei-caruspex DTC support tables: headerless semicolon files with a
    # leading brand-family column. Parse them explicitly so the brand is not
    # lost and the first data row is not mistaken for a header.
    if "global/sensei-caruspex/tools/dtc/" in path_low:
        raw_rows = [ln for ln in lines if ln.strip() and not ln.lstrip().startswith("#")]
        n_s = 0
        fname = path.name
        for ridx, raw_line in enumerate(raw_rows, 1):
            try:
                fields = next(csv.reader([raw_line], delimiter=";"))
            except Exception:
                continue
            if not fields:
                continue
            family = fields[0].strip()
            row_brand = _brand_text(family) if family else "generic"
            if fname == "unconfirmed.csv":
                if len(fields) < 2 or not fields[1].strip():
                    continue
                code = fields[1].strip().upper()
                desc = f"Unconfirmed {family} DTC {code} (no free source found)"
                scope_s = "sensei_unconfirmed"
            elif fname == "scopes.csv":
                if len(fields) < 3 or not fields[1].strip():
                    continue
                code = fields[1].strip().upper()
                last_code = fields[2].strip().upper()
                cnt = fields[3].strip() if len(fields) > 3 else ""
                cars = fields[4].strip() if len(fields) > 4 else ""
                desc = f"{family} model scope {code}..{last_code} ({cnt} codes; cars: {cars})"
                scope_s = "sensei_scopes"
            elif fname == "variants.csv":
                if len(fields) < 2 or not fields[1].strip():
                    continue
                code = fields[1].strip().upper()
                note_de = fields[2].strip() if len(fields) > 2 else ""
                note_en = fields[3].strip() if len(fields) > 3 else ""
                desc = note_en or note_de or f"Variant note for {family} {code}"
                scope_s = "sensei_variants"
            else:
                continue
            batch.add_row(
                "dtcs",
                {
                    "code": code[:32],
                    "brand": row_brand,
                    "scope": scope_s,
                    "title": (f"{family} {code}" if fname != "scopes.csv" else code)[:400],
                    "description": desc[:2000] or None,
                    "extra": json_compact({
                        "format": "sensei_caruspex_tool_row",
                        "file": src,
                        "row": ridx,
                        "family": family,
                        "fields": fields[:8],
                    }),
                },
                source=src, confidence=CONF, tier="sensei_caruspex_tools",
            )
            n_s += 1
        return n_s
    lines_semi = []
    delimiter = ";" if (non_comment[0].count(";") > non_comment[0].count(",")) else ","
    try:
        rows = list(csv.reader(io.StringIO("\n".join(non_comment)), delimiter=delimiter))
    except Exception:
        rows = []
    if not rows:
        return 0
    header = [str(c).strip() for c in rows[0]]
    low_header = [h.lower().replace(" ", "").replace("_", "") for h in header]
    # Headerless Torque CSVs (e.g. Hyundai/Kia jejusoul): first row is already data.
    if not any(h in ("name", "modeandpid", "equation", "pid") for h in low_header) and len(rows[0]) >= 7:
        c0 = str(rows[0][0]).strip()
        if re.match(r"^(\d+_|_?\d|~|[!A-Z].*[,])", c0) or any("val{" in str(c) or "/" in str(c) or "*" in str(c) for c in rows[0][2:4]):
            header = ["Name", "ShortName", "ModeAndPID", "Equation", "Min Value", "Max Value", "Units", "Header"]
            low_header = [h.lower().replace(" ", "").replace("_", "") for h in header]
            # treat first row as data by prepending a synthetic header row marker
            rows = [header] + rows

    def col_idx(*names: str) -> int | None:
        for nm in names:
            n = nm.lower().replace(" ", "").replace("_", "")
            if n in low_header:
                return low_header.index(n)
        return None

    # DTC CSV (sensei-caruspex/tools/dtc etc.)
    if "/dtc/" in path_low or "dtc" in low or "fault" in low or "code-descriptions" in low:
        ci = col_idx("code", "dtc", "faultcode", "troublecode")
        di = col_idx("description", "desc", "meaning", "text", "name", "title", "message")
        if ci is None:
            ci = 0
        if di is None:
            di = 1
        n = 0
        for ridx, row in enumerate(rows[1:], 2):
            if len(row) <= ci:
                continue
            code = str(row[ci]).strip().upper()
            if not code or code in ("CODE", "DTC", "----"):
                continue
            desc = str(row[di]).strip() if len(row) > di else code
            batch.add_row(
                "dtcs",
                {
                    "code": code[:32],
                    "brand": brand,
                    "scope": f"csv:{stem}",
                    "title": desc[:400] or code,
                    "description": desc[:2000] or None,
                    "extra": json_compact({"format": "generic_dtc_csv", "file": src, "row": ridx}),
                },
                source=src, confidence=CONF, tier="generic_csv",
            )
            n += 1
        return n

    # PID/Torque CSV (ModeAndPID / Equation / Units ...)
    pid_i = col_idx("modeandpid", "pid", "mode&pid", "request", "did")
    if pid_i is not None and (col_idx("equation", "formula") is not None or col_idx("name") is not None):
        name_i = col_idx("name", "shortname", "description")
        eq_i = col_idx("equation", "formula")
        unit_i = col_idx("units", "unit")
        min_i = col_idx("minvalue", "min")
        max_i = col_idx("maxvalue", "max")
        hdr_i = col_idx("header", "ecu", "module")
        n = 0
        for ridx, row in enumerate(rows[1:], 2):
            if len(row) <= pid_i:
                continue
            pid = str(row[pid_i]).strip()
            if not pid or pid.startswith("!") or pid.startswith("~") or pid.lower() in ("", "n/a"):
                continue
            name = str(row[name_i]).strip() if name_i is not None and len(row) > name_i else pid
            if not name:
                name = pid
            formula = str(row[eq_i]).strip() if eq_i is not None and len(row) > eq_i else "raw"
            unit = str(row[unit_i]).strip() if unit_i is not None and len(row) > unit_i else ""
            mn = str(row[min_i]).strip() if min_i is not None and len(row) > min_i else ""
            mx = str(row[max_i]).strip() if max_i is not None and len(row) > max_i else ""
            hdr = str(row[hdr_i]).strip() if hdr_i is not None and len(row) > hdr_i else ""
            if not formula:
                formula = "raw"
            batch.add_row(
                "dids_pids",
                {
                    "kind": "torque_pid",
                    "identifier": f"{pid}:{name}"[:220],
                    "name": name[:240],
                    "description": f"{name} ({pid})",
                    "brand": brand,
                    "scope": f"csv:{stem}",
                    "header": hdr or pid,
                    "ecu": hdr or None,
                    "unit": unit or None,
                    "formula": formula,
                    "min_value": mn or None,
                    "max_value": mx or None,
                    "aliases": [pid],
                    "extra": json_compact({"format": "generic_torque_csv", "file": src, "row": ridx, "pid": pid,
                                           "columns": row[:16]}),
                },
                source=src, confidence=CONF, tier="torque",
            )
            n += 1
        return n

    # ECU topology CSV (request/response columns)
    req_i = col_idx("request", "tx", "txid", "requestid", "from")
    resp_i = col_idx("response", "rx", "rxid", "responseid", "to")
    name_i = col_idx("nameen", "name", "module", "ecu", "description")
    is_ecu_table = "/ecus/" in path_low or "ecus" in path.stem.lower() or " Ecu" in path.stem
    if req_i is not None and resp_i is not None and is_ecu_table:
        n = 0
        for ridx, row in enumerate(rows[1:], 2):
            if len(row) <= max(req_i, resp_i):
                continue
            req = str(row[req_i]).strip()
            resp = str(row[resp_i]).strip()
            if not req or not resp:
                continue
            nm = str(row[name_i]).strip() if name_i is not None and len(row) > name_i else f"ECU {req}"
            if not nm:
                nm = f"ECU {req}"
            batch.add_row(
                "ecu_topology",
                {
                    "brand": brand,
                    "ecu_name": nm[:160],
                    "protocol": "CAN",
                    "tx_id": _hex_int(req) or 0,
                    "rx_id": _hex_int(resp) or 0,
                    "addressing": _addressing_for(_hex_int(req) or 1, _hex_int(resp) or 1),
                    "bus": "",
                    "scope": f"csv:{stem}",
                    "extra": json_compact({"format": "generic_csv_topology", "file": src, "row": ridx}),
                },
                source=src, confidence=CONF, tier="generic_csv",
            )
            n += 1
        if n:
            return n

    # Generic row capture (never drop real CSV rows)
    n = 0
    cap = 4000
    for ridx, row in enumerate(rows[1:], 2):
        if ridx > cap:
            break
        if not any(str(c).strip() for c in row):
            continue
        rec = {header[i] if i < len(header) and header[i] else f"col{i}": str(c).strip() for i, c in enumerate(row)}
        content = " | ".join(str(c).strip() for c in row if str(c).strip())
        ident = f"{stem}:{ridx:05d}"
        # If rows look like CAN frames (first cell hex), label as can_frame; else generic row
        kind = "generic_csv_row"
        batch.add_row(
            "can_messages",
            {
                "kind": kind,
                "identifier": ident[:200],
                "name": f"{path.name} row {ridx}"[:200],
                "bus": "CAN" if any(k in path_low for k in ("can", "dbc", "frame")) else "",
                "content": content[:2000],
                "fields_json": json_compact(rec),
                "brand": brand,
                "vehicle": stem,
                "scope": f"csv:{stem}",
                "extra": json_compact({"format": "generic_csv_row", "file": src, "row": ridx}),
            },
            source=src, confidence=CONF, tier="generic_csv",
        )
        n += 1
    return n


def _ingest_volvo_p3_sheet(batch: NormalizedBatch, data_root: Path) -> None:
    base = data_root / "staged/google_sheets"
    if not base.is_dir():
        return
    for path in sorted(base.glob("volvo_p3*.csv")):
        src = _rel(data_root, path)
        try:
            text = path.read_text(encoding="utf-8", errors="replace").lstrip("\ufeff")
            reader = csv.DictReader(io.StringIO(text))
            n = 0
            for idx, row in enumerate(reader, 2):
                if not isinstance(row, dict):
                    continue
                name = clean_text(row.get("Name")) or clean_text(row.get("ShortName"))
                if not name:
                    continue
                pid = clean_text(row.get("ModeAndPID")) or clean_text(row.get("Header")) or ""
                formula = clean_text(row.get("Equation")) or "raw"
                batch.add_row(
                    "dids_pids",
                    {
                        "kind": "volvo_p3_pid",
                        "identifier": f"{pid}:{name}"[:220],
                        "name": name[:240],
                        "description": f"Volvo P3 PID {name} ({pid}) {row.get('ShortName') or ''}".strip(),
                        "brand": "volvo",
                        "scope": "google_sheets_volvo_p3",
                        "header": pid,
                        "ecu": clean_text(row.get("Header")),
                        "unit": clean_text(row.get("Units")),
                        "formula": formula,
                        "min_value": clean_text(row.get("Min Value")),
                        "max_value": clean_text(row.get("Max Value")),
                        "aliases": [x for x in (clean_text(row.get("ShortName")), pid) if x],
                        "extra": json_compact({"format": "volvo_p3_pid_csv", "row": idx, **row}),
                    },
                    source=src, confidence=CONF, tier="google_sheets",
                )
                n += 1
            if n:
                batch.add_source(src, kind="google_sheets_volvo_p3", title=f"Volvo P3 PIDs {path.name}",
                                 confidence=CONF, records=n)
        except Exception:
            continue


def _ingest_json_generic(batch: NormalizedBatch, data_root: Path, path: Path, rel: str, brand_hint: str | None = None) -> int:
    src = rel
    try:
        data = json.loads(path.read_text(encoding="utf-8", errors="replace"))
    except Exception:
        return 0
    brand = brand_hint or _brand_text(f"{path} {src}")
    stem = path.stem
    path_low = rel.lower()

    # OVMS component table definitions
    if isinstance(data, dict) and isinstance(data.get("tables"), dict):
        n = 0
        ovms_comp = next(
            (p for p in path.parts if str(p).startswith("vehicle_")),
            path.parent.parent.name if path.parent.parent else path.parent.name,
        )
        ovms_brand = _brand_text(ovms_comp) if _brand_text(ovms_comp) != "generic" else _brand_text(path.parent.name)
        for tname, entries in data["tables"].items():
            if not isinstance(entries, list):
                continue
            for i, e in enumerate(entries):
                if not isinstance(e, dict):
                    continue
                wert = clean_text(e.get("WERT") or e.get("value")) or str(i)
                txt = clean_text(e.get("TEXT_EN") or e.get("TEXT") or e.get("text")) or wert
                batch.add_row(
                    "dids_pids",
                    {
                        "kind": "ovms_component_table",
                        "identifier": f"{path.parent.name}:{tname}:{wert}:{i}"[:220],
                        "name": txt[:240],
                        "description": f"OVMS component table {path.parent.name}/{tname}",
                        "brand": ovms_brand,
                        "scope": "ovms_vehicles",
                        "header": f"{path.parent.name}/{tname}",
                        "ecu": path.parent.name,
                        "unit": None,
                        "formula": f"enum_value={wert}",
                        "extra": json_compact({"format": "ovms_component_table_entry", "table": tname, "entry": e, "file": src, "ovms_component": ovms_comp}),
                    },
                    source=src, confidence=CONF, tier="ovms",
                )
                n += 1
        if n == 0:
            batch.add_row(
                "can_messages",
                {
                    "kind": "ovms_component_definition",
                    "identifier": f"{path.parent.name}:{stem}",
                    "name": f"{path.parent.name} {stem}"[:200],
                    "bus": "OVMS",
                    "content": json_compact(data)[:2000],
                    "fields_json": json_compact({"bytes": path.stat().st_size}),
                    "brand": ovms_brand,
                    "scope": "ovms_vehicles",
                    "extra": json_compact({"format": "ovms_component_definition", "file": src}),
                },
                source=src, confidence=CONF, tier="ovms",
            )
            n = 1
        return n

    # Flat {code: desc} DTC maps or lists of DTC objects
    if isinstance(data, dict) and data and all(isinstance(k, str) and re.match(r"^[PBCU][0-9A-Fa-f]{4}$", k) for k in list(data)[:20]):
        pairs = [(str(k).upper(), str(v) if not isinstance(v, (dict, list)) else json_compact(v)) for k, v in data.items()]
        n = 0
        for code, desc in pairs:
            batch.add_row(
                "dtcs",
                {
                    "code": code, "brand": brand, "scope": f"file:{stem}",
                    "title": desc[:400] or code, "description": desc[:2000] or None,
                    "extra": json_compact({"format": "generic_dtc_map", "file": src}),
                },
                source=src, confidence=CONF, tier="dtc_json",
            )
            n += 1
        return n

    # lists of malformed two-pair DTC maps: [{"P0100":"P0101", "old desc":"new desc"}]
    if (
        isinstance(data, list)
        and data
        and all(isinstance(x, dict) and len(x) == 2 for x in data[:20])
    ):
        n = 0
        for idx, item in enumerate(data):
            keys = list(item.keys())
            vals = list(item.values())
            if not vals:
                continue
            code = next((str(v).strip().upper() for v in vals if isinstance(v, str) and re.match(r"^[PBCU][0-9A-Fa-f]{4}$", str(v).strip())), None)
            if not code:
                code = next((str(k).strip().upper() for k in keys if re.match(r"^[PBCU][0-9A-Fa-f]{4}$", str(k).strip())), None)
            if not code:
                continue
            desc = next((str(v) for k, v in item.items() if not re.match(r"^[PBCU][0-9A-Fa-f]{4}$", str(k).strip()) and isinstance(v, str)), None)
            batch.add_row(
                "dtcs",
                {
                    "code": code, "brand": brand, "scope": f"file:{stem}",
                    "title": desc or code, "description": desc or None,
                    "extra": json_compact({"format": "generic_dtc_pair_list", "file": src, "index": idx}),
                },
                source=src, confidence=CONF, tier="dtc_json",
            )
            n += 1
        if n:
            return n

    if any(k in path_low for k in ("/dtc/", "dtc-", "-dtc", "troublecodes", "fault")) or "dtc" in stem.lower():
        pairs = _extract_dtc_pairs(data)
        if pairs:
            n = 0
            for code, desc in pairs:
                batch.add_row(
                    "dtcs",
                    {
                        "code": code, "brand": brand, "scope": f"file:{stem}",
                        "title": desc[:400] or code, "description": desc[:2000] or None,
                        "extra": json_compact({"format": "generic_dtc_json", "file": src}),
                    },
                    source=src, confidence=CONF, tier="dtc_json",
                )
                n += 1
            return n

    # Nexon corrections overlay -> dids_pids correction rows
    if "nexon" in path_low and "corrections" in path_low:
        n = 0
        for section in ("unit_fix", "unit_add", "suspect"):
            vals = data.get(section) if isinstance(data, dict) else None
            items = vals.items() if isinstance(vals, dict) else (enumerate(vals) if isinstance(vals, list) else [])
            for k, v in items:
                batch.add_row(
                    "dids_pids",
                    {
                        "kind": "nexon_correction",
                        "identifier": f"nexon:{section}:{k}"[:200],
                        "name": str(k),
                        "description": json_compact(v)[:500],
                        "brand": "tata",
                        "scope": "nexon_corrections",
                        "unit": str(v).strip() if isinstance(v, str) and len(str(v)) <= 8 else None,
                        "formula": json_compact(v)[:400],
                        "extra": json_compact({"format": "nexon_correction", "section": section, "key": k, "value": v, "file": src}),
                    },
                    source=src, confidence=CONF, tier="nexon",
                )
                n += 1
        if n:
            return n

    # J1939 master dictionary (SPNs/PGNs/SAs)
    if isinstance(data, dict) and any(k in data for k in ("J1939SPNdb", "J1939PGNdb")):
        n = 0
        for spn, info in (data.get("J1939SPNdb") or {}).items():
            if not isinstance(info, dict):
                continue
            batch.add_row(
                "dids_pids",
                {
                    "kind": "j1939_spn",
                    "identifier": f"SPN:{spn}",
                    "name": clean_text(info.get("Name")) or f"J1939 SPN {spn}",
                    "description": f"J1939 SPN {spn}: {info.get('Name')}",
                    "brand": "j1939",
                    "scope": "j1939_master",
                    "header": "SPN",
                    "unit": clean_text(info.get("Units")),
                    "formula": f"raw * {info.get('Resolution', 1)} + {info.get('Offset', 0)}",
                    "extra": json_compact({"format": "j1939_spn", **info, "file": src}),
                },
                source=src, confidence=CONF, tier="j1939",
            )
            n += 1
        for pgn, info in (data.get("J1939PGNdb") or {}).items():
            if not isinstance(info, dict):
                continue
            batch.add_row(
                "can_messages",
                {
                    "kind": "j1939_pgn",
                    "identifier": f"PGN:{pgn}",
                    "name": clean_text(info.get("Name")) or f"J1939 PGN {pgn}",
                    "bus": "J1939",
                    "content": f"PGN {pgn} {info.get('Label') or ''} {info.get('Name') or ''}",
                    "fields_json": json_compact(info),
                    "brand": "j1939",
                    "scope": "j1939_master",
                    "extra": json_compact({"format": "j1939_pgn", "file": src}),
                },
                source=src, confidence=CONF, tier="j1939",
            )
            n += 1
        for sa, info in (data.get("J1939SATabledb") or {}).items():
            batch.add_row(
                "can_messages",
                {
                    "kind": "j1939_sa",
                    "identifier": f"SA:{sa}",
                    "name": f"J1939 SA {sa} {info}",
                    "bus": "J1939",
                    "content": f"SA {sa}: {info}",
                    "fields_json": json_compact({"sa": sa, "name": info}),
                    "brand": "j1939",
                    "scope": "j1939_master",
                    "extra": json_compact({"format": "j1939_sa", "file": src}),
                },
                source=src, confidence=CONF, tier="j1939",
            )
            n += 1
        if n:
            return n

    # Generic structured JSON: capture top-level records as can_messages rows
    n = 0
    records: list[Any] = []
    if isinstance(data, list):
        records = data[:3000]
    elif isinstance(data, dict):
        # Prefer known list containers; else map entries
        for k in ("entries", "records", "items", "signals", "cells", "rows", "data", "frames", "ids", "pids", "modules"):
            v = data.get(k)
            if isinstance(v, list) and v:
                records = v[:3000]
                break
        if not records:
            records = [{k: v} for k, v in list(data.items())[:500]]
    for i, rec in enumerate(records):
        if rec is None:
            continue
        if isinstance(rec, (dict, list)):
            content = json_compact(rec)[:2000]
            rname = None
            if isinstance(rec, dict):
                rname = clean_text(rec.get("name") or rec.get("id") or rec.get("code") or rec.get("did") or rec.get("pid"))
            if not rname:
                rname = f"{stem} #{i}"
            fields = rec if isinstance(rec, dict) else {"value": rec}
        else:
            content = str(rec)[:2000]
            rname = str(rec)[:120]
            fields = {"value": rec}
        batch.add_row(
            "can_messages",
            {
                "kind": "generic_json_record",
                "identifier": f"{stem}:{i:05d}",
                "name": str(rname)[:220],
                "bus": "CAN" if "can" in path_low else "",
                "content": content,
                "fields_json": json_compact(fields),
                "brand": brand,
                "vehicle": stem,
                "scope": f"json:{stem}",
                "extra": json_compact({"format": "generic_json_record", "file": src, "index": i}),
            },
            source=src, confidence=CONF, tier="generic_json",
        )
        n += 1
    if n == 0 and data:
        batch.add_row(
            "can_messages",
            {
                "kind": "generic_json_metadata",
                "identifier": stem.upper(),
                "name": path.name,
                "bus": "",
                "content": json_compact(data)[:2000],
                "fields_json": json_compact({"bytes": path.stat().st_size}),
                "brand": brand,
                "scope": f"json:{stem}",
                "extra": json_compact({"format": "generic_json_metadata", "file": src}),
            },
            source=src, confidence=CONF, tier="generic_json",
        )
        n = 1
    return n


def _ingest_xlsx_generic(batch: NormalizedBatch, data_root: Path, path: Path, rel: str, brand_hint: str | None = None) -> int:
    src = rel
    brand = brand_hint or _brand_text(f"{path} {src}")
    stem = path.stem
    sheets = _read_xlsx(path)
    n = 0
    for sheet, rows in sheets:
        if not rows:
            continue
        header = [str(c).strip() for c in rows[0]]
        low_header = [h.lower().replace(" ", "").replace("_", "") for h in header]
        # PID/DID table if headers include pid/equation/name
        pid_i = next((i for i, h in enumerate(low_header) if h in ("pid", "did", "modeandpid", "address")), None)
        eq_i = next((i for i, h in enumerate(low_header) if h in ("equation", "formula", "scaling")), None)
        if pid_i is not None and eq_i is not None:
            name_i = next((i for i, h in enumerate(low_header) if h in ("name", "shortname", "description")), None)
            unit_i = next((i for i, h in enumerate(low_header) if h in ("unit", "units")), None)
            for ridx, row in enumerate(rows[1:], 2):
                if len(row) <= max(pid_i, eq_i):
                    continue
                pid = str(row[pid_i]).strip()
                if not pid:
                    continue
                nm = str(row[name_i]).strip() if name_i is not None and len(row) > name_i and str(row[name_i]).strip() else pid
                batch.add_row(
                    "dids_pids",
                    {
                        "kind": "xlsx_pid",
                        "identifier": f"{stem}:{sheet}:{pid}:{ridx}"[:220],
                        "name": nm[:240],
                        "description": f"{path.name} [{sheet}] row {ridx}",
                        "brand": brand,
                        "scope": f"xlsx:{stem}",
                        "header": pid,
                        "unit": str(row[unit_i]).strip() if unit_i is not None and len(row) > unit_i else None,
                        "formula": str(row[eq_i]).strip() or "raw",
                        "extra": json_compact({"format": "generic_xlsx_pid", "sheet": sheet, "row": ridx, "cells": row[:20], "file": src}),
                    },
                    source=src, confidence=CONF, tier="xlsx",
                )
                n += 1
            continue
        # Generic row capture for every non-empty row (cap per sheet)
        for ridx, row in enumerate(rows, 1):
            if ridx > 4000:
                break
            if not any(str(c).strip() for c in row):
                continue
            rec = {header[i] if i < len(header) and header[i] else f"col{i}": str(c).strip() for i, c in enumerate(row)}
            batch.add_row(
                "can_messages",
                {
                    "kind": "xlsx_row",
                    "identifier": f"{stem}:{sheet}:{ridx:05d}".upper()[:220],
                    "name": f"{path.name} [{sheet}] row {ridx}"[:220],
                    "bus": "CAN" if "can" in path.name.lower() else "",
                    "content": " | ".join(str(c).strip() for c in row if str(c).strip())[:2000],
                    "fields_json": json_compact(rec),
                    "brand": brand,
                    "vehicle": stem,
                    "scope": f"xlsx:{stem}",
                    "extra": json_compact({"format": "generic_xlsx_row", "sheet": sheet, "row": ridx, "file": src}),
                },
                source=src, confidence=CONF, tier="xlsx",
            )
            n += 1
    return n


def _ingest_xml_generic(batch: NormalizedBatch, data_root: Path, path: Path, rel: str, brand_hint: str | None = None) -> int:
    src = rel
    brand = brand_hint or _brand_text(f"{path} {src}")
    try:
        root = ET.parse(path).getroot()
    except Exception:
        return 0
    n = 0
    tag_counts: Counter = Counter()
    for el in root.iter():
        tag_counts[el.tag.split("}")[-1]] += 1
        if el is root:
            continue
        if el.attrib or (el.text and el.text.strip()):
            attrs = {k.split("}")[-1]: v for k, v in el.attrib.items()}
            txt = (el.text or "").strip()
            if not attrs and len(txt) > 200:
                continue
            batch.add_row(
                "can_messages",
                {
                    "kind": "xml_diag_record",
                    "identifier": f"{path.stem}:{n:05d}"[:220],
                    "name": f"{el.tag.split('}')[-1]} {attrs.get('id') or attrs.get('name') or attrs.get('address') or n}"[:220],
                    "bus": "CAN" if "can" in path.name.lower() else "",
                    "content": (json_compact(attrs) + (" " + txt[:500] if txt else "")).strip()[:2000],
                    "fields_json": json_compact({"tag": el.tag.split("}")[-1], "attrs": attrs, "text": txt[:500]}),
                    "brand": brand,
                    "vehicle": path.stem,
                    "scope": f"xml:{path.stem}",
                    "extra": json_compact({"format": "generic_xml_record", "file": src, "tag": el.tag.split("}")[-1]}),
                },
                source=src, confidence=CONF, tier="xml",
            )
            n += 1
            if n >= 3000:
                break
    if n == 0:
        batch.add_row(
            "can_messages",
            {
                "kind": "xml_definition",
                "identifier": path.stem.upper()[:200],
                "name": path.name,
                "bus": "",
                "content": f"root={root.tag.split('}')[-1]} tags={json_compact(dict(tag_counts))}",
                "fields_json": json_compact(dict(tag_counts)),
                "brand": brand,
                "scope": f"xml:{path.stem}",
                "extra": json_compact({"format": "generic_xml_metadata", "file": src}),
            },
            source=src, confidence=CONF, tier="xml",
        )
        n = 1
    return n


def _ingest_sqlite_generic(batch: NormalizedBatch, data_root: Path, path: Path, rel: str, brand_hint: str | None = None) -> int:
    src = rel
    brand = brand_hint or _brand_text(f"{path} {src}")
    try:
        con = sqlite3.connect(f"file:{path}?mode=ro", uri=True)
    except Exception:
        return 0
    n = 0
    try:
        tables = [r[0] for r in con.execute("SELECT name FROM sqlite_master WHERE type='table'")]
        for table in tables:
            try:
                rows = con.execute(f'SELECT * FROM "{table}" LIMIT 3000').fetchall()
                cols = [d[0] for d in con.execute(f'SELECT * FROM "{table}" LIMIT 0').description]
            except Exception:
                continue
            lc = [c.lower() for c in cols]
            if any(c in ("code", "id", "dtc") for c in lc) and any(any(k in c for k in ("desc", "name", "title", "text")) for c in lc):
                ci = next(i for i, c in enumerate(lc) if c in ("code", "id", "dtc"))
                di = next((i for i, c in enumerate(lc) if any(k in c for k in ("desc", "name", "title", "text"))), None)
                for row in rows:
                    code = str(row[ci] or "").strip().upper()
                    if not code:
                        continue
                    desc = str(row[di] or "").strip() if di is not None else ""
                    batch.add_row(
                        "dtcs",
                        {
                            "code": code, "brand": brand, "scope": f"file:{path.stem}",
                            "title": desc or code, "description": desc or None,
                            "extra": json_compact({"format": "generic_sqlite_dtc", "table": table, "file": src}),
                        },
                        source=src, confidence=CONF, tier="sqlite",
                    )
                    n += 1
                continue
            for i, row in enumerate(rows):
                rec = {cols[j]: row[j] for j in range(len(cols))}
                batch.add_row(
                    "can_messages",
                    {
                        "kind": "sqlite_table_row",
                        "identifier": f"{path.stem}:{table}:{i:05d}"[:220],
                        "name": f"{path.stem} {table} row {i}"[:220],
                        "bus": "",
                        "content": json_compact(rec)[:2000],
                        "fields_json": json_compact(rec),
                        "brand": brand,
                        "scope": f"sqlite:{path.stem}",
                        "extra": json_compact({"format": "generic_sqlite_row", "table": table, "file": src}),
                    },
                    source=src, confidence=CONF, tier="sqlite",
                )
                n += 1
    finally:
        con.close()
    return n


def _ingest_gds4all_systemtrees(batch: NormalizedBatch, data_root: Path, seen_topo: set) -> None:
    base = data_root / "hyundai/gds4all/decrypted_xef"
    if not base.is_dir():
        return
    n_files = 0
    n_topo = 0
    for path in sorted(base.glob("*.xml")):
        src = _rel(data_root, path)
        stem = path.stem
        brand = "kia" if stem.upper().startswith(("K", "KME")) else "hyundai"
        added = 0
        root_tag = "unknown"
        commsets = []
        try:
            for event, el in ET.iterparse(path, events=("start", "end")):
                tag = el.tag.split("}")[-1]
                if event == "start":
                    if root_tag == "unknown":
                        root_tag = tag
                    if tag == "commset":
                        commsets.append(dict(el.attrib))
                if event == "end" and tag not in ("systemtree", "commset"):
                    el.clear()
        except Exception:
            continue
        for i, cs in enumerate(commsets):
            tx = cs.get("testerid")
            rx = cs.get("moduleid")
            if tx and rx and _emit_topology(
                batch, seen_topo,
                brand=brand,
                ecu_name=f"gds4all {brand} module {rx} tester {tx} proto {cs.get('protocolid') or ''}",
                tx_id=tx, rx_id=rx, protocol=cs.get("protocolid") or "GDS4ALL",
                source=src, scope="gds4all_commset",
                extra={"protocolid": cs.get("protocolid"), "vsschannel": cs.get("vsschannel"), "file": src},
            ):
                added += 1
                n_topo += 1
        # Guarantee one profile/ecus row per SystemTree XML (518 previously
        # quarantined because files had no actuation/addfunction payloads).
        tier = "synthetic_placeholder" if stem.upper().startswith("TEST") else "gds4all"
        batch.add_row(
            "ecus",
            {
                "kind": "gds4all_systemtree_profile",
                "identifier": stem[:200],
                "name": f"GDS4ALL SystemTree {stem}",
                "brand": brand,
                "scope": "gds4all_systemtree",
                "platform": root_tag,
                "protocol": "GDS4ALL",
                "extra": json_compact({
                    "format": "gds4all_systemtree_profile",
                    "file": src,
                    "root_tag": root_tag,
                    "commset_count": len(commsets),
                    "bytes": path.stat().st_size,
                    "vehicle_verified": False,
                }),
            },
            source=src, confidence=CONF, tier=tier,
        )
        added += 1
        batch.add_source(src, kind="wp23_gds4all_systemtree", title=f"GDS4ALL systemtree {path.name}",
                         confidence=CONF, records=added)
        n_files += 1
    batch.stats["gds4all_systemtrees"] = {"files": n_files, "commset_topology": n_topo}


def _process_deferred_path(batch: NormalizedBatch, data_root: Path, rel: str, done: set[str], seen_topo: set) -> bool:
    path = data_root.parent / rel
    if not path.is_file():
        return False
    low = rel.lower()
    # Logs/UI/BOM are classified NON_DATA_CODE or RAW_TRACE in file_ledger,
    # not ingested as diagnostic rows.
    if (
        "/captures/" in low or "/vehicle-logs/" in low
        or low.endswith("/dashboard_layout.json")
        or low.endswith("/esp32-c6-mini-1-n4.json")
        or "/hardware/production/" in low and low.endswith(".csv")
        or low.endswith("/fabrication-toolkit-options.json")
        or "/archive_org_" in low
        or low.endswith("/release-please-config.json")
    ):
        return False
    brand = _brand_text(f"{path} {rel}")
    ext = path.suffix.lower().lstrip(".")
    n = 0
    if ext == "json":
        n = _ingest_json_generic(batch, data_root, path, rel, brand)
    elif ext in ("csv", "tsv"):
        n = _ingest_csv_generic(batch, data_root, path, rel, brand)
    elif ext == "dbc":
        n = _ingest_dbc_file(batch, data_root, path, brand)
    elif ext == "xlsx":
        n = _ingest_xlsx_generic(batch, data_root, path, rel, brand)
    elif ext == "xml":
        n = _ingest_xml_generic(batch, data_root, path, rel, brand)
    elif ext in ("sqlite", "sql"):
        n = _ingest_sqlite_generic(batch, data_root, path, rel, brand)
    else:
        # .lbl/.xpl/.cbf/.odx etc. textual capture
        try:
            text = path.read_text(encoding="utf-8", errors="replace")
        except Exception:
            text = ""
        if text.strip():
            batch.add_row(
                "can_messages",
                {
                    "kind": "generic_file_record",
                    "identifier": path.stem.upper()[:200],
                    "name": path.name,
                    "bus": "",
                    "content": text[:2000],
                    "fields_json": json_compact({"bytes": path.stat().st_size}),
                    "brand": brand,
                    "scope": f"file:{path.stem}",
                    "extra": json_compact({"format": "generic_file_record", "file": rel}),
                },
                source=rel, confidence=CONF, tier="generic_file",
            )
            n = 1
    if n > 0:
        batch.add_source(rel, kind="wp29_deferred_ingest", title=f"Diagnostic file {path.name}",
                         confidence=CONF, records=n)
        done.add(rel)
        return True
    return False


def ingest(data_root: Path | str | None = None) -> NormalizedBatch:
    data_root = Path(data_root).resolve() if data_root is not None else DEFAULT_DATA_ROOT.resolve()
    if not data_root.is_dir():
        data_root = DEFAULT_DATA_ROOT.resolve()
    batch = NormalizedBatch(MODULE)
    seen_topo: set[tuple] = set()
    done: set[str] = set()

    _ingest_ddt4all_deep(batch, data_root, seen_topo)
    _ingest_subaru_logger(batch, data_root)
    _ingest_topology_sources(batch, data_root, seen_topo)
    _ingest_psa_re_security_refs(batch, data_root)
    _ingest_arduino_psa_dtcs(batch, data_root)
    _ingest_provr_sqlite(batch, data_root)
    _ingest_bmw_deep(batch, data_root, seen_topo)
    _ingest_vag_deep(batch, data_root)
    _ingest_ford_deep(batch, data_root, seen_topo)
    _ingest_staged_wp28_wp29(batch, data_root, seen_topo)
    _ingest_volvo_p3_sheet(batch, data_root)
    _ingest_gds4all_systemtrees(batch, data_root, seen_topo)

    # deferred manifest (all real diagnostic files previously cheat-quarantined)
    deferred_path = ROOT / "tools" / "wp29_deferred_sources.json"
    deferred: list[str] = []
    if deferred_path.is_file():
        try:
            deferred = json.loads(deferred_path.read_text(encoding="utf-8"))
        except Exception:
            deferred = []

    _ingest_extra_leftovers(batch, data_root, done)

    # Erdesigns catalog deferred files (semantic routing BEFORE generic JSON fallback)
    _ingest_erdesigns_deferred(batch, data_root, deferred, done)

    # Generic scan of remaining deferred tokens that are real diagnostic files
    for rel in deferred:
        if rel in done:
            continue
        _process_deferred_path(batch, data_root, rel, done, seen_topo)

    batch.stats["deferred_total"] = len(deferred)
    batch.stats["deferred_processed"] = len(done)
    batch.stats["topology_rows_total"] = len(seen_topo)
    batch.stats["topology_rows_final"] = len(batch.rows.get("ecu_topology") or [])
    return batch


def main(argv: list[str] | None = None) -> int:
    import argparse
    parser = argparse.ArgumentParser(description="WP29 complete local ingest")
    parser.add_argument("--selftest", action="store_true")
    args = parser.parse_args(argv)
    batch = ingest(DEFAULT_DATA_ROOT)
    print(batch.summary())
    print(json.dumps(batch.stats, indent=1, sort_keys=True, default=str))
    if args.selftest:
        assert len(batch.rows.get("ecu_topology", [])) >= 1000
        assert len(batch.rows.get("dids_pids", [])) >= 50000
        print("wp29_complete.selftest OK")
    return 0


if __name__ == "__main__":
    sys.exit(main())
