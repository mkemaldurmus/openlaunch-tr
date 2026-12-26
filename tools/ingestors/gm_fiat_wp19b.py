#!/usr/bin/env python3
"""WP19-B ingestor: GM/Opel/Vauxhall GMW3110 PIDs/DIDs, Fiat/Tofaş IAW ECUs + resx labels, OpenCOM reference.

Reads only local, gitignored corpora under ``data/`` (never writes upstream
``data/`` bytes, never touches the network) and emits a :class:`NormalizedBatch`
using the shared ``tools/ingestors/common.py`` contract.  Every row carries
``source``, ``license``, ``confidence="imported_unverified"`` and
``vehicle_verified=0``.

Safety note: only the four explicitly named ``Common/Pids/Mode*Library.bin``
files are decrypted via the local ``openssl`` CLI (AES-128-CBC key/IV publicly
documented in ``Common/Pids/PidLibrary.cs``).  No security/password/algorithm
binaries are opened, read, decrypted or indexed.
"""

from __future__ import annotations

import csv
import gzip
import io
import re
import subprocess
import sys
import xml.etree.ElementTree as ET
from pathlib import Path
from typing import Any

try:  # package import (e.g. ``tools.ingestors.gm_fiat_wp19b``)
    from .common import (
        NormalizedBatch,
        clean_text,
        json_compact,
        resolve_data_root,
        selftest_cli,
    )
except (ImportError, ValueError):  # direct script execution
    sys.path.insert(0, str(Path(__file__).resolve().parent))
    from common import (  # type: ignore
        NormalizedBatch,
        clean_text,
        json_compact,
        resolve_data_root,
        selftest_cli,
    )

MODULE = "gm_fiat_wp19b"
CONF = "imported_unverified"

LIC_GM = "AGPL-3.0 (personal non-commercial dual license)"
LIC_IAW = "BSD-3-Clause"
LIC_OPENCOM = "GPL-3.0"

GM_BASE = "data/gm/wp19_deep_hunt/GM-ECU-Simulator"
GM_PIDS_BASE = GM_BASE + "/Common/Pids"
GM_DID_NAMES = GM_BASE + "/Common/Protocol/Gmw3110DidNames.cs"
IAW_BASE = "data/stellantis/wp19_deep_hunt/iaw-scan-3"
IAW_ECU_BASE = IAW_BASE + "/IES_3.Core/ECU"
IAW_RES_BASE = IAW_BASE + "/IES_3.Core/Res"
OPENCOM_BASE = "data/gm/wp19_deep_hunt/opencom"
OPENCOM_README = OPENCOM_BASE + "/README.md"

AES_KEY = "6F8B3DA24C71E55DB088192C7EAA04D3"
AES_IV = "3A09C57F9164B8220EF56DAB501A47CC"

CSV_COLUMNS = (
    "did",
    "size",
    "flag",
    "a2l_kind",
    "friendly_name",
    "a2l_name",
    "a2l_desc",
    "datatype",
    "lower",
    "upper",
    "conv",
    "unit",
    "slope",
    "offset",
)
CSV_REQUIRED = set(CSV_COLUMNS)

GM_ALIASES = ["opel", "vauxhall"]

# Only these four binary libraries are ever referenced/decrypted.
LIBRARY_SPECS = (
    {
        "filename": "Mode22Library.bin",
        "kind": "pid",
        "scope": "gmw3110_mode22",
        "prefix": "22",
        "did_width": 4,
        "brand": "gm",
        "aliases": GM_ALIASES,
        "format": "gm_ecu_simulator_mode22_csv",
        "title": "GM-ECU-Simulator Mode22Library (GMW3110 $22 PIDs)",
    },
    {
        "filename": "Mode1ALibrary.bin",
        "kind": "did",
        "scope": "gmw3110_mode1a",
        "prefix": "1A",
        "did_width": 2,
        "brand": "gm",
        "aliases": GM_ALIASES,
        "format": "gm_ecu_simulator_mode1a_csv",
        "title": "GM-ECU-Simulator Mode1ALibrary (GMW3110 $1A DIDs)",
    },
    {
        "filename": "Mode01Library.bin",
        "kind": "pid",
        "scope": "gmw3110_mode01",
        "prefix": "01",
        "did_width": 2,
        "brand": "gm",
        "aliases": GM_ALIASES,
        "format": "gm_ecu_simulator_mode01_csv",
        "title": "GM-ECU-Simulator Mode01Library (OBD-II $01 PIDs)",
    },
    {
        "filename": "Mode22LibraryFord.bin",
        "kind": "pid",
        "scope": "ford_mode22",
        "prefix": "22",
        "did_width": 4,
        "brand": "ford",
        "aliases": [],
        "format": "gm_ecu_simulator_mode22_ford_csv",
        "title": "GM-ECU-Simulator Mode22LibraryFord (Ford $22 PIDs)",
    },
)

IAW_CLASSES = ("iaw04k", "iaw16f", "iaw18f", "iaw18fd", "iaw8f_68")
IAW_ISO_RE = re.compile(r'\{"([0-9A-Fa-f]{12})"\s*,\s*"([^"]+)"\}')
IAW_NAME_RE = re.compile(r'public\s+const\s+string\s+name\s*=\s*"([^"]+)"')
IAW_LONG_NAME_RE = re.compile(r'public\s+const\s+string\s+longName\s*=\s*"([^"]+)"')
IAW_CLASS_RE = re.compile(r"public\s+class\s+(\w+)")

RESX_LOCALES = (
    ("lang.resx", "en"),
    ("lang.de.resx", "de"),
    ("lang.hr.resx", "hr"),
    ("lang.it.resx", "it"),
    ("lang.nl.resx", "nl"),
    ("lang.pl.resx", "pl"),
    ("lang.pt.resx", "pt"),
    ("lang.sr.resx", "sr"),
)

DID_ARM_RE = re.compile(r'\b0x([0-9A-Fa-f]{1,2})\s*=>\s*"([^"]+)"')

_FORBIDDEN_SOURCE_MARKER = "Gm5" "BytePasswords"


def _data_path(data_root: Path, rel: str) -> Path:
    if rel.startswith("data/"):
        return Path(data_root) / rel[5:]
    return Path(data_root) / rel


def _register(
    batch: NormalizedBatch,
    rel: str,
    *,
    kind: str,
    title: str,
    license: str,
    records: int = 0,
    notes: str | None = None,
    url: str | None = None,
) -> None:
    batch.add_source(
        rel,
        kind=kind,
        title=title,
        license=license,
        confidence=CONF,
        url=url,
        notes=notes,
        records=records,
    )


def _add(
    batch: NormalizedBatch,
    table: str,
    row: dict[str, Any],
    *,
    source: str,
    license: str,
) -> None:
    batch.add_row(table, row, source=source, license=license, confidence=CONF)


def _formula(csv_row: dict[str, str]) -> str | None:
    conv = (csv_row.get("conv") or "").strip()
    slope = (csv_row.get("slope") or "").strip()
    offset = (csv_row.get("offset") or "").strip()
    parts: list[str] = []
    if slope or offset:
        parts.append(f"raw*{slope or '1'}+{offset or '0'}")
    if conv:
        parts.append(f"conv={conv}")
    return "; ".join(parts) or None


def _csv_extra(csv_row: dict[str, str], fmt: str, rel: str) -> dict[str, Any]:
    extra: dict[str, Any] = {"format": fmt, "file": rel}
    for col in CSV_COLUMNS:
        extra[col] = csv_row.get(col, "")
    return extra


def _decrypt_library(
    batch: NormalizedBatch, path: Path, rel: str
) -> str | None:
    try:
        proc = subprocess.run(
            [
                "openssl",
                "enc",
                "-d",
                "-aes-128-cbc",
                "-K",
                AES_KEY,
                "-iv",
                AES_IV,
                "-in",
                str(path),
            ],
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            check=False,
            timeout=60,
        )
    except Exception as exc:  # noqa: BLE001 - quarantine instead of crashing
        batch.add_quarantine(rel, f"openssl invocation failed: {exc}")
        return None
    if proc.returncode != 0:
        msg = (proc.stderr or b"").decode("utf-8", "replace").strip()
        msg = " ".join(msg.split())[:300]
        batch.add_quarantine(
            rel, f"openssl decrypt failed (exit {proc.returncode}): {msg}"
        )
        return None
    try:
        raw = gzip.decompress(proc.stdout)
    except Exception as exc:  # noqa: BLE001
        batch.add_quarantine(rel, f"gzip decompress failed: {exc}")
        return None
    try:
        return raw.decode("utf-8-sig")
    except UnicodeDecodeError as exc:
        batch.add_quarantine(rel, f"utf-8 decode failed: {exc}")
        return None


def _parse_library_csv(
    batch: NormalizedBatch, rel: str, text: str
) -> list[dict[str, str]]:
    reader = csv.DictReader(io.StringIO(text))
    if reader.fieldnames is None:
        batch.add_quarantine(rel, "empty CSV payload")
        return []
    fields = [str(name or "").strip() for name in reader.fieldnames]
    missing = sorted(CSV_REQUIRED - set(fields))
    if missing:
        batch.add_quarantine(
            rel, f"unexpected CSV header, missing columns: {', '.join(missing)}"
        )
        return []
    out: list[dict[str, str]] = []
    for row in reader:
        if None in row:
            continue
        cleaned = {col: (row.get(col) if row.get(col) is not None else "") for col in CSV_COLUMNS}
        out.append(cleaned)
    return out


def _did_hex(value: Any, width: int) -> str | None:
    text = str(value or "").strip()
    match = re.fullmatch(r"0[xX]([0-9A-Fa-f]+)", text)
    if match:
        digits = match.group(1)
    elif re.fullmatch(r"[0-9A-Fa-f]+", text):
        digits = text
    else:
        return None
    number = int(digits, 16)
    if number >= (1 << (width * 4)):
        return None
    return f"{number:0{width}X}"


def _ingest_gm_libraries(batch: NormalizedBatch, data_root: Path) -> dict[str, int]:
    counts: dict[str, int] = {}
    for spec in LIBRARY_SPECS:
        filename = spec["filename"]
        rel = f"{GM_PIDS_BASE}/{filename}"
        path = _data_path(data_root, rel)
        counts[spec["scope"]] = 0
        if not path.is_file():
            batch.add_quarantine(rel, "missing PID library file")
            _register(
                batch,
                rel,
                kind="gm_ecu_simulator_pid_library",
                title=spec["title"],
                license=LIC_GM,
                records=0,
                notes="PID library file not found on disk during ingest.",
            )
            continue
        text = _decrypt_library(batch, path, rel)
        if text is None:
            _register(
                batch,
                rel,
                kind="gm_ecu_simulator_pid_library",
                title=spec["title"],
                license=LIC_GM,
                records=0,
                notes="PID library quarantined (decrypt/decompress/decode failure).",
            )
            continue

        csv_rows = _parse_library_csv(batch, rel, text)
        emitted = 0
        seen_ids: set[str] = set()
        for csv_row in csv_rows:
            did_hex = _did_hex(csv_row.get("did"), int(spec["did_width"]))
            if did_hex is None:
                batch.add_quarantine(
                    rel, f"invalid DID field {csv_row.get('did')!r}; row skipped"
                )
                continue
            identifier = f"{spec['prefix']}{did_hex}"
            if identifier in seen_ids:
                continue
            seen_ids.add(identifier)

            friendly = clean_text(csv_row.get("friendly_name"))
            a2l_name = clean_text(csv_row.get("a2l_name"))
            name = friendly or a2l_name or identifier
            description = clean_text(csv_row.get("a2l_desc"))
            unit = clean_text(csv_row.get("unit"))
            row: dict[str, Any] = {
                "kind": spec["kind"],
                "identifier": identifier,
                "name": name,
                "description": description,
                "brand": spec["brand"],
                "scope": spec["scope"],
                "unit": unit,
                "formula": _formula(csv_row),
                "min_value": clean_text(csv_row.get("lower")),
                "max_value": clean_text(csv_row.get("upper")),
                "aliases": list(spec["aliases"]),
                "extra": _csv_extra(csv_row, spec["format"], rel),
            }
            _add(batch, "dids_pids", row, source=rel, license=LIC_GM)
            emitted += 1
        counts[spec["scope"]] = emitted
        _register(
            batch,
            rel,
            kind="gm_ecu_simulator_pid_library",
            title=f"{spec['title']} ({emitted} rows)",
            license=LIC_GM,
            records=emitted,
            notes=(
                "AES-128-CBC decrypted + gzip decompressed Mode*Library CSV. "
                "Read-only PID/DID metadata only; vehicle_verified=false."
            ),
        )
    return counts


def _ingest_gm_did_names(batch: NormalizedBatch, data_root: Path) -> int:
    rel = GM_DID_NAMES
    path = _data_path(data_root, rel)
    if not path.is_file():
        batch.add_quarantine(rel, "missing GMW3110 DID names C# source")
        _register(
            batch,
            rel,
            kind="gmw3110_did_names_cs",
            title="GM-ECU-Simulator Gmw3110DidNames.cs",
            license=LIC_GM,
            records=0,
            notes="DID names source not found on disk during ingest.",
        )
        return 0
    try:
        text = path.read_text(encoding="utf-8-sig")
    except Exception as exc:  # noqa: BLE001
        batch.add_quarantine(rel, f"C# read failed: {exc}")
        _register(
            batch,
            rel,
            kind="gmw3110_did_names_cs",
            title="GM-ECU-Simulator Gmw3110DidNames.cs",
            license=LIC_GM,
            records=0,
            notes="DID names source quarantined (read failure).",
        )
        return 0

    emitted = 0
    seen_dids: set[str] = set()
    for hex_part, label in DID_ARM_RE.findall(text):
        did = _did_hex("0x" + hex_part, 2)
        if did is None or did in seen_dids:
            continue
        seen_dids.add(did)
        name = (label or "").strip()
        if not name:
            continue
        row = {
            "kind": "did",
            "identifier": f"1A{did}",
            "name": name,
            "description": "GMW3110 $1A ReadDataByIdentifier DID label (GMW3110 §8.3.2 Table 25)",
            "brand": "gm",
            "aliases": list(GM_ALIASES),
            "scope": "gmw3110_did_names",
            "extra": {
                "format": "gmw3110_did_names_cs",
                "did": f"0x{did}",
                "file": rel,
            },
        }
        _add(batch, "dids_pids", row, source=rel, license=LIC_GM)
        emitted += 1
    _register(
        batch,
        rel,
        kind="gmw3110_did_names_cs",
        title=f"GM-ECU-Simulator Gmw3110DidNames.cs ({emitted} DID labels)",
        license=LIC_GM,
        records=emitted,
        notes="Static regex parse of C# switch arms 0xNN => \"Name\"; read-only label metadata.",
    )
    return emitted


def _iaw_brand(model: str) -> str:
    low = model.strip().lower()
    if low.startswith("alfa"):
        return "alfaromeo"
    if low.startswith("lancia"):
        return "lancia"
    return "fiat"


def _ingest_iaw_ecus(batch: NormalizedBatch, data_root: Path) -> int:
    emitted = 0
    seen_identifiers: set[str] = set()
    for stem in IAW_CLASSES:
        filename = f"{stem}.cs"
        rel = f"{IAW_ECU_BASE}/{filename}"
        path = _data_path(data_root, rel)
        file_rows = 0
        if not path.is_file():
            batch.add_quarantine(rel, "missing IAW ECU source file")
            _register(
                batch,
                rel,
                kind="iaw_scan3_ecu_cs",
                title=f"iaw-scan-3 {filename}",
                license=LIC_IAW,
                records=0,
                notes="ECU class source not found on disk during ingest.",
            )
            continue
        try:
            text = path.read_text(encoding="utf-8-sig")
        except Exception as exc:  # noqa: BLE001
            batch.add_quarantine(rel, f"ECU source read failed: {exc}")
            _register(
                batch,
                rel,
                kind="iaw_scan3_ecu_cs",
                title=f"iaw-scan-3 {filename}",
                license=LIC_IAW,
                records=0,
                notes="ECU class source quarantined (read failure).",
            )
            continue

        name_match = IAW_NAME_RE.search(text)
        const_name = (name_match.group(1).strip() if name_match else "") or stem
        long_match = IAW_LONG_NAME_RE.search(text)
        long_name = (long_match.group(1).strip() if long_match else "") or None
        class_match = IAW_CLASS_RE.search(text)
        class_name = (class_match.group(1).strip() if class_match else "") or stem

        for code, model in IAW_ISO_RE.findall(text):
            iso_code = code.upper()
            identifier = iso_code
            if identifier in seen_identifiers:
                base = f"{iso_code}_{stem}"
                identifier = base
                suffix = 2
                while identifier in seen_identifiers:
                    identifier = f"{base}_{suffix}"
                    suffix += 1
            seen_identifiers.add(identifier)
            model_text = model.strip()
            is_tofas = "TOFAS" in model_text.upper() or "TOFAŞ" in model_text.upper()
            row: dict[str, Any] = {
                "kind": "iaw_iso_ecu",
                "identifier": identifier,
                "name": f"{const_name} / {model_text}",
                "brand": _iaw_brand(model_text),
                "scope": "iaw_scan3",
                "platform": stem,
                "vehicle": model_text,
                "protocol": "legacy_kwp2000_marelli",
                "extra": {
                    "format": "iaw_scan3_ecu_cs",
                    "iso_code": iso_code,
                    "ecu_class": class_name,
                    "ecu_name": const_name,
                    "long_name": long_name,
                    "is_tofas": bool(is_tofas),
                    "file": rel,
                },
            }
            _add(batch, "ecus", row, source=rel, license=LIC_IAW)
            file_rows += 1
        emitted += file_rows
        _register(
            batch,
            rel,
            kind="iaw_scan3_ecu_cs",
            title=f"iaw-scan-3 {filename} ({file_rows} ISO ECU codes)",
            license=LIC_IAW,
            records=file_rows,
            notes="Static parse of Magneti Marelli IAW cars[,] ISO identification table.",
        )
    return emitted


def _ingest_iaw_translations(batch: NormalizedBatch, data_root: Path) -> int:
    emitted = 0
    for filename, locale in RESX_LOCALES:
        rel = f"{IAW_RES_BASE}/{filename}"
        path = _data_path(data_root, rel)
        if not path.is_file():
            batch.add_quarantine(rel, "missing IAW resx localization file")
            _register(
                batch,
                rel,
                kind="iaw_scan3_resx",
                title=f"iaw-scan-3 {filename} ({locale})",
                license=LIC_IAW,
                records=0,
                notes="resx file not found on disk during ingest.",
            )
            continue
        try:
            root = ET.parse(path).getroot()
        except Exception as exc:  # noqa: BLE001
            batch.add_quarantine(rel, f"resx XML parse failed: {exc}")
            _register(
                batch,
                rel,
                kind="iaw_scan3_resx",
                title=f"iaw-scan-3 {filename} ({locale})",
                license=LIC_IAW,
                records=0,
                notes="resx file quarantined (XML parse failure).",
            )
            continue

        file_rows = 0
        for data_el in root.findall("data"):
            name = str(data_el.attrib.get("name") or "").strip()
            if not name:
                continue
            typ = str(data_el.attrib.get("type") or "")
            if "ResXFileRef" in typ:
                continue
            value_el = data_el.find("value")
            if value_el is None:
                continue
            raw_value = value_el.text
            if raw_value is None:
                raw_value = "".join(value_el.itertext())
            value = raw_value.strip()
            if not value:
                continue
            row = {
                "locale": locale,
                "context": "iaw_scan3_labels",
                "key": name,
                "value": value,
                "scope": "legacy_kwp_marelli",
                "extra": {
                    "format": "iaw_scan3_resx",
                    "file": rel,
                    "is_fault_key": name.startswith("Err"),
                },
            }
            _add(batch, "translations", row, source=rel, license=LIC_IAW)
            file_rows += 1
        emitted += file_rows
        _register(
            batch,
            rel,
            kind="iaw_scan3_resx",
            title=f"iaw-scan-3 {filename} ({locale} labels, {file_rows} entries)",
            license=LIC_IAW,
            records=file_rows,
            notes="XML <data name>/<value> parse; ResXFileRef designer entries skipped.",
        )
    return emitted


def _ingest_opencom(batch: NormalizedBatch, data_root: Path) -> int:
    rel = OPENCOM_README
    path = _data_path(data_root, rel)
    if not path.is_file():
        batch.add_quarantine(rel, "missing OpenCOM README.md")
        _register(
            batch,
            rel,
            kind="opencom_readme",
            title="TimKritikos/opencom README",
            license=LIC_OPENCOM,
            records=0,
            notes="OpenCOM README not found on disk during ingest.",
        )
        return 0
    try:
        readme = path.read_text(encoding="utf-8", errors="replace")
    except Exception as exc:  # noqa: BLE001
        batch.add_quarantine(rel, f"README read failed: {exc}")
        _register(
            batch,
            rel,
            kind="opencom_readme",
            title="TimKritikos/opencom README",
            license=LIC_OPENCOM,
            records=0,
            notes="OpenCOM README quarantined (read failure).",
        )
        return 0

    summary = (
        "OpenCOM (TimKritikos/opencom) — OP-COM/VauxCom USB-serial protocol reference for "
        "Opel/Vauxhall (Astra G 1.4). Reference only: no bulk DTC or DID tables are imported, "
        "and there are 0 write actions. KWP2000 initialization request: 81 11 F1 81 "
        "(framed [0x06,0x00,0x02,0x81,0x11,0xF1,0x81,0x04,0x10]). Live data: Mode 0x21 0x01 "
        "(framed [0x07,0x00,0x01,0x82,0x11,0xF1,0x21,0x01,0xA6,0x54]) decodes 9 engine "
        "live-data parameters (throttle position %, throttle voltage, battery voltage, "
        "air/fuel ratio, idle air control valve %, injection pulse timing ms, O2 block learn "
        "cell, RPM, coolant temperature C). Contains 0 write actions and no DTC clear, coding "
        "or security payloads; OpelDiag and GMLAN repositories are not ingested."
    )
    row = {
        "kind": "opel_opcom_protocol_ref",
        "identifier": "opencom_readme",
        "title": "OpenCOM — Opel/Vauxhall OP-COM USB serial protocol reference (README)",
        "path": rel,
        "url": "https://github.com/TimKritikos/opencom",
        "chars": len(summary),
        "keywords": [
            "opel",
            "vauxhall",
            "gm",
            "opcom",
            "op-com",
            "vauxcom",
            "kwp2000",
            "protocol",
            "astra g",
        ],
        "content": summary,
        "brand": "opel",
        "scope": "opel_opcom",
        "extra": {
            "format": "opencom_protocol_reference",
            "aliases": ["gm", "vauxhall", "opel"],
            "readme": rel,
            "readme_chars": len(readme),
            "reference_only": True,
            "bulk_dtc_rows": 0,
            "bulk_did_rows": 0,
            "write_actions": 0,
            "protocol": "KWP2000",
            "init_request": "81 11 F1 81",
            "live_data_command": "21 01",
        },
    }
    _add(batch, "manuals", row, source=rel, license=LIC_OPENCOM)
    _register(
        batch,
        rel,
        kind="opencom_readme",
        title="TimKritikos/opencom README (OP-COM protocol reference)",
        license=LIC_OPENCOM,
        records=1,
        url="https://github.com/TimKritikos/opencom",
        notes=(
            "Concise protocol reference summary only (KWP2000 init / Mode 0x21 0x01 live data); "
            "no bulk DTC/DID rows and no write actions."
        ),
    )
    return 1


def ingest(data_root: Path | str | None = None) -> NormalizedBatch:
    """Ingest WP19-B GM/Fiat/Opel/Tofaş sources from local ``data/``."""
    root = resolve_data_root(data_root)
    batch = NormalizedBatch(MODULE)

    gm_library_counts = _ingest_gm_libraries(batch, root)
    gm_did_name_rows = _ingest_gm_did_names(batch, root)
    iaw_ecu_rows = _ingest_iaw_ecus(batch, root)
    iaw_translation_rows = _ingest_iaw_translations(batch, root)
    opencom_rows = _ingest_opencom(batch, root)

    translations = batch.rows.get("translations") or []
    trans_keys = {r.get("key") for r in translations if r.get("key")}
    err_keys = {k for k in trans_keys if k.startswith("Err")}
    locales = sorted({r.get("locale") for r in translations if r.get("locale")})

    batch.stats.update(
        {
            "gm_library_rows": gm_library_counts,
            "gm_did_names_rows": gm_did_name_rows,
            "iaw_ecu_rows": iaw_ecu_rows,
            "iaw_ecu_tofas_rows": sum(
                1
                for r in batch.rows.get("ecus", [])
                if isinstance(r.get("extra"), str)
                and '"is_tofas":true' in r["extra"]
            ),
            "iaw_translation_rows": iaw_translation_rows,
            "iaw_translation_distinct_keys": len(trans_keys),
            "iaw_translation_err_keys": len(err_keys),
            "iaw_translation_locales": locales,
            "opencom_reference_rows": opencom_rows,
        }
    )
    return batch


def _selftest_checks(batch: NormalizedBatch, data_root: Path) -> None:
    rows = batch.rows
    dids = rows.get("dids_pids") or []
    ecus = rows.get("ecus") or []
    translations = rows.get("translations") or []
    manuals = rows.get("manuals") or []

    def scoped(scope: str, kind: str | None = None) -> list[dict]:
        out = [r for r in dids if r.get("scope") == scope]
        if kind is not None:
            out = [r for r in out if r.get("kind") == kind]
        return out

    mode22 = scoped("gmw3110_mode22")
    assert len(mode22) == 604, f"Mode22 rows {len(mode22)} != 604"
    assert len({r["identifier"] for r in mode22}) == 604, "Mode22 identifiers not unique"
    assert all(re.fullmatch(r"22[0-9A-F]{4}", r["identifier"]) for r in mode22), "bad Mode22 identifier"

    mode1a = scoped("gmw3110_mode1a")
    assert len(mode1a) == 37, f"Mode1A rows {len(mode1a)} != 37"
    assert len({r["identifier"] for r in mode1a}) == 37, "Mode1A identifiers not unique"
    assert all(re.fullmatch(r"1A[0-9A-F]{2}", r["identifier"]) for r in mode1a), "bad Mode1A identifier"

    mode01 = scoped("gmw3110_mode01")
    assert len(mode01) == 39, f"Mode01 rows {len(mode01)} != 39"
    assert len({r["identifier"] for r in mode01}) == 39, "Mode01 identifiers not unique"
    assert all(re.fullmatch(r"01[0-9A-F]{2}", r["identifier"]) for r in mode01), "bad Mode01 identifier"

    ford = scoped("ford_mode22", "pid")
    assert len(ford) == 237, f"Ford Mode22 rows {len(ford)} != 237"
    assert len({r["identifier"] for r in ford}) == 237, "Ford identifiers not unique"
    assert all(r.get("brand") == "ford" for r in ford), "Ford rows not branded ford"

    did_names = scoped("gmw3110_did_names", "did")
    # Source file currently has 45 switch arms; WP19 report said ~44.
    assert len(did_names) == 45, f"DidNames rows {len(did_names)} != 45"
    assert len({r["identifier"] for r in did_names}) == 45, "DidNames identifiers not unique"
    assert all(re.fullmatch(r"1A[0-9A-F]{2}", r["identifier"]) for r in did_names), "bad DidNames identifier"

    gm_rows = mode22 + mode1a + mode01 + did_names
    assert all(r.get("brand") == "gm" for r in gm_rows), "GM rows not branded gm"
    assert all("opel" in (r.get("aliases") or "") and "vauxhall" in (r.get("aliases") or "") for r in gm_rows), "GM aliases missing"

    iaw_ecus = [r for r in ecus if r.get("scope") == "iaw_scan3"]
    assert len(iaw_ecus) == 46, f"IAW ecu rows {len(iaw_ecus)} != 46"
    assert len({r["identifier"] for r in iaw_ecus}) == 46, "IAW ECU identifiers not unique"
    assert all(r.get("kind") == "iaw_iso_ecu" for r in iaw_ecus), "bad IAW kind"
    assert all(re.fullmatch(r"[0-9A-F]{12}", r["identifier"]) for r in iaw_ecus), "bad IAW ISO identifier"
    tofas_rows = [
        r for r in iaw_ecus if "TOFAS" in (r.get("vehicle") or "").upper() or "TOFAŞ" in (r.get("vehicle") or "").upper()
    ]
    assert len(tofas_rows) >= 4, f"TOFAS IAW rows {len(tofas_rows)} < 4"
    assert all(r.get("brand") in ("fiat", "alfaromeo", "lancia") for r in iaw_ecus), "bad IAW brand"
    assert all(r.get("protocol") == "legacy_kwp2000_marelli" for r in iaw_ecus), "bad IAW protocol"

    locales = {r.get("locale") for r in translations}
    assert locales == {"en", "de", "hr", "it", "nl", "pl", "pt", "sr"}, f"translation locales={sorted(locales)}"
    trans_keys = {r.get("key") for r in translations if r.get("key")}
    err_keys = {k for k in trans_keys if k.startswith("Err")}
    assert len(translations) >= 1400, f"translation rows {len(translations)} < 1400"
    # Valid XML <data> entries yield 184 distinct keys (the 187/188 raw count
    # includes the 4 Visual Studio resx comment-template examples per file).
    assert len(trans_keys) >= 184, f"translation distinct keys {len(trans_keys)} < 184"
    assert len(err_keys) >= 58, f"translation Err* keys {len(err_keys)} < 58"
    assert all(r.get("scope") == "legacy_kwp_marelli" for r in translations), "bad translation scope"
    assert all(r.get("context") == "iaw_scan3_labels" for r in translations), "bad translation context"

    opencom = [
        r for r in manuals if r.get("kind") == "opel_opcom_protocol_ref"
    ]
    assert len(opencom) >= 1, "missing OpenCOM protocol reference manual row"
    assert all(r.get("brand") == "opel" and r.get("scope") == "opel_opcom" for r in opencom), "bad OpenCOM brand/scope"
    assert any(
        str(r.get("path") or "").endswith("opencom/README.md")
        and str(r.get("source") or "").endswith("opencom/README.md")
        for r in opencom
    ), "OpenCOM README path/source missing"
    assert any(
        "81 11 F1 81" in (r.get("content") or "")
        and "0x21 0x01" in (r.get("content") or "")
        and "0 write actions" in (r.get("content") or "")
        and '"gm"' in (r.get("extra") or "")
        and '"vauxhall"' in (r.get("extra") or "")
        for r in opencom
    ), "OpenCOM content/aliases incomplete"

    # Security exclusion: no source row or registered source may point at the
    # forbidden password/algorithm binary.
    for src in batch.sources:
        assert _FORBIDDEN_SOURCE_MARKER not in str(src), f"forbidden source path: {src}"
    for table_rows in rows.values():
        for row in table_rows:
            src = str(row.get("source") or "")
            assert _FORBIDDEN_SOURCE_MARKER not in src, f"forbidden row source: {src}"
    assert not batch.quarantined, f"unexpected quarantine: {batch.quarantined}"

    print(
        "gm_fiat_wp19b counts: "
        f"Mode22={len(mode22)} Mode1A={len(mode1a)} Mode01={len(mode01)} "
        f"Ford={len(ford)} DidNames={len(did_names)} IAW_ecus={len(iaw_ecus)} "
        f"TOFAS={len(tofas_rows)} translations={len(translations)} "
        f"translation_keys={len(trans_keys)} err_keys={len(err_keys)} "
        f"locales={','.join(sorted(locales))} opencom_refs={len(opencom)} "
        f"sources={len(batch.sources)}"
    )


def main(argv: list[str] | None = None) -> int:
    args = list(sys.argv[1:] if argv is None else argv)
    if "--selftest" in args:
        return selftest_cli(ingest, MODULE, _selftest_checks)
    batch = ingest()
    print(batch.summary())
    print(json_compact(batch.stats))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
