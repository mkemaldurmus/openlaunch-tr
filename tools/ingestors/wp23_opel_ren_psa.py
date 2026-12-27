#!/usr/bin/env python3
"""WP23 branch 4 ingestor: Opel/GM, Renault/Dacia, and PSA deep-hunt corpora.

Reads only local, gitignored files under ``data/`` (never writes upstream
``data/`` bytes, never touches the network, stdlib only) and emits a
:class:`normalized_batch`` following the shared ``tools/ingestors/common.py``
contract.  Every row keeps ``source``, ``license``, ``confidence`` (from
``ALLOWED_CONFIDENCE``) and ``vehicle_verified == 0``.

Covered corpora
---------------
GM / Opel (``data/gm/wp23_deep_hunt``)
  * damienmaguire-AmperaBattery ``Volt_BMS.dbc`` (39 messages / 112 signals,
    MIT) + ``Volt_BMS_Master.csv`` (25 CSV lines: header + 24 trace frames).
  * damienmaguire-AmperaCharger ``charger_ampera.dbc`` (2 / 6, MIT).
  * Forbes-OpenHaldex-C6 ``CANID.h`` (338 ``#define`` lines; 329 hex CAN/UDS
    macro values, plus 9 non-hex numeric/float constants) and reference
    sources for ``GM.cpp``/``Chassis.cpp``/``Haldex.cpp`` (MIT).
  * adamczykpiotr-CAN_Stereo_Adapter Corsa D stereo adapter: 4 literal
    ``frame->id`` CAN IDs + readme reference doc.
  * karlyamashita-gmlan ``GMLAN_CAN_ID.h`` / ``_V2.h``: 51 + 7 = 58 active
    hex GMLAN IDs.
  * ufnalski-insignia-climatronic: 4 LIN message IDs from ``main.c`` +
    readme reference doc (MIT).

Renault / Dacia (``data/renault/wp23_deep_hunt`` + existing CanZE+ Spring assets)
  * bodybuilder_pdfs ``Aufbaurichtlinie_MovanoB_08_2018_Movano_Teil_1-7.pdf``
    (``%PDF-1.7``, RC4-encrypted object streams; 449 pages verified with a
    pure-stdlib PDF RC4 reader) indexed into ``manuals`` as ``oem_manual``.
  * Zoe-PH1-EV-CAN-data ``ZE40.dbc`` (3 / 9, GPL-3.0) + ``CANBUS Fluence
    ZE40.ods`` parsed with stdlib zipfile/xml.etree (15 sheets, 908 XML row
    elements): Free Frames (76 CAN IDs) and Battery (27 CAN IDs) ->
    ``can_messages``; 13 ISO-TP ECU sheets -> read-only ``dids_pids``.
  * Renault-Zoe-PH2-ZE50-Canbus-LBC ``Can_frames.xlsx`` (2 sheets, 154 row
    elements: CAN0 77 + CAN1 77 -> 152 CAN IDs) and ``BMS Modes.xlsx``
    (11 rows -> 10 BMS mode entries in ``dids_pids``).
  * renault-etech-1.2kwh-pack ``captur_bms_dtcs.csv`` (51 DTCs, GPL-3.0).
  * twizy-dbc-for-torque-pro object CSV (72 parsed CSV records incl. header,
    71 object rows, 26 unique CAN IDs; the 81-looking line count is due to
    embedded newlines inside quoted CSV cells) -> 26 aggregated frames.
  * CanZE+ Spring ``*_Fields.csv`` (19 files) -> ``dids_pids`` kind
    ``spring_field`` (valid rows per the CanZE+ Rust field parser rules).
  * dalathegreat-renault-batteries Zoe Gen1/Gen2/Kangoo C++ switch cases
    (45 CAN IDs) -> ``can_messages`` (optional corpus).

Stellantis PSA (``data/stellantis/wp23_deep_hunt``; no Fiat/FCA Fiorino/
Iveco/Jeep repos are parsed here)
  * ludwig-v-psa-nac-rcc ``Configs/**/*.{nac,cmb}``: 38 files, 1,538
    ``ZONE=HEX`` pairs -> ``proxi_coding`` kind ``psa_nac_zone`` with
    ``extra.safety_class == "write_ref_only"``.
  * prototux-PSA-CAN-RE-old ``can_confort.dbc`` (66 / 40) + ``can_is.dbc``
    (8 / 61) = 74 messages / 101 signals (LGPL-3.0) + FRAMES/ECUS reference
    docs.
  * Citroen-Ami-Opel-Rocks-e-OBD DBC (5 / 9; all 5 BO_ lines incl. names
    containing ``;``) + workbook (2 sheets / 187 XML rows: 61 valid CAN-ID
    rows grouped into 59 frames, 5 malformed ID-like rows quarantined, 18
    description rows).
  * flrahe-AMI-Display DBC (7 / 15, MIT) + ``.sym`` source reference.
  * dalathegreat-ecmp-battery ``ECMP-BATTERY.cpp`` (1621 lines, 65
    ``case 0x..:`` switch labels; one is a non-CAN Main Connector State
    switch case, flagged in ``extra``).
  * ufnalski-peugeot-207-ipc ``peugeot_207.dbc`` (4 / 6, MIT).
  * autowp-psa-can 2 message docs (LGPL-3.0, optional extra).

CLI::

    python3 -B tools/ingestors/wp23_opel_ren_psa.py --selftest
    python3 -B tools/ingestors/wp23_opel_ren_psa.py --json
"""

from __future__ import annotations

import argparse
import csv
import hashlib
import io
import json
import posixpath
import re
import sys
import zipfile
import zlib
import xml.etree.ElementTree as ET
from collections import Counter
from pathlib import Path
from typing import Any

try:  # package import
    from .common import (  # type: ignore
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

MODULE = "wp23_opel_ren_psa"
CONF = "imported_unverified"
CONF_OEM = "oem_manual"

LIC_MIT = "MIT"
LIC_GPL3 = "GPL-3.0"
LIC_LGPL3 = "LGPL-3.0"
LIC_UNLICENSED = "unlicensed-public-github"
LIC_OEM = "oem-manual-local"
LIC_CANZE = "CanZE license (see LICENSE.md)"

GM_REL = "gm/wp23_deep_hunt"
REN_REL = "renault/wp23_deep_hunt"
STEL_REL = "stellantis/wp23_deep_hunt"

# ---------------------------------------------------------------------------
# Small shared helpers
# ---------------------------------------------------------------------------


def _read_text(path: Path) -> str:
    try:
        return path.read_text(encoding="utf-8-sig")
    except UnicodeDecodeError:
        return path.read_text(encoding="utf-8", errors="replace")


def _read_bytes(path: Path) -> bytes:
    return path.read_bytes()


def _rel(data_root: Path, path: Path) -> str:
    """Lexical ``data/...`` key (never writes through the symlink)."""
    try:
        rel = path.resolve().relative_to(data_root.resolve())
    except ValueError:
        rel = path.relative_to(data_root)
    return "data/" + rel.as_posix()


def _add(batch: NormalizedBatch, table: str, row: dict[str, Any], *, source: str,
         license: str, confidence: str = CONF) -> dict[str, Any]:
    return batch.add_row(table, row, source=source, license=license, confidence=confidence)


def _register(batch: NormalizedBatch, rel: str, *, kind: str, title: str,
              license: str, records: int, confidence: str = CONF,
              notes: str | None = None) -> None:
    batch.add_source(
        rel,
        kind=kind,
        title=title,
        license=license,
        confidence=confidence,
        records=records,
        notes=notes,
    )


def _is_hex_text(value: str) -> bool:
    s = value.strip().lower()
    return bool(s) and all(c in "0123456789abcdef" for c in s)


def _hex_id_identifier(raw_id: int) -> str:
    return f"0X{raw_id:X}"


def _add_reference_doc(
    batch: NormalizedBatch,
    root: Path,
    path: Path,
    *,
    identifier: str,
    brand: str,
    scope: str,
    license: str,
    title: str | None = None,
    aliases: list[str] | None = None,
    limit: int = 4000,
    keywords: dict[str, bool] | None = None,
) -> dict[str, Any] | None:
    if not path.is_file():
        return None
    rel = _rel(root, path)
    text = _read_text(path)
    content = text[:limit].strip()
    ident = identifier.upper()
    row = _add(
        batch,
        "manuals",
        {
            "kind": "reference_doc",
            "identifier": ident,
            "title": title or path.name,
            "path": rel,
            "url": None,
            "chars": len(content),
            "keywords": keywords or {"reference_doc": True},
            "content": content,
            "brand": brand,
            "scope": scope,
            "extra": {
                "format": "reference_doc",
                "source_file": rel,
                "bytes": path.stat().st_size,
                "full_chars": len(text),
                "aliases": aliases or [],
                "truncated_to": limit,
            },
        },
        source=rel,
        license=license,
    )
    _register(
        batch,
        rel,
        kind="reference_doc",
        title=path.name,
        license=license,
        records=1,
        notes=f"reference text doc indexed as manuals kind reference_doc (brand={brand}, scope={scope})",
    )
    return row


# ---------------------------------------------------------------------------
# Vector DBC parser
# ---------------------------------------------------------------------------
_DBC_BO_RE = re.compile(r"^\s*BO_\s+(\d+)\s+(.+?)\s*:\s*(\d+)\s+(\S+)\s*$")
_DBC_SG_RE = re.compile(
    r'^\s*SG_\s+(\w+)\s*(?:(M|m\d+)\s+)?:\s*(\d+)\|(\d+)@([01])([+-])\s*'
    r'\(([^,]+),([^)]+)\)\s*\[([^|]*)\|([^\]]*)\]\s*"([^"]*)"\s*(.*)$'
)
_DBC_CYCLE_RE = re.compile(r'^\s*BA_\s+"GenMsgCycleTime"\s+BO_\s+(\d+)\s+(\d+)')


def _parse_dbc(text: str) -> list[dict[str, Any]]:
    messages: list[dict[str, Any]] = []
    by_raw: dict[int, dict[str, Any]] = {}
    current: dict[str, Any] | None = None
    for raw_line in text.splitlines():
        line = raw_line.rstrip("\r")
        stripped = line.lstrip()
        if stripped.startswith("BO_ "):
            m = _DBC_BO_RE.match(line)
            if not m:
                current = None
                continue
            raw_id = int(m.group(1))
            extended = bool(raw_id & 0x80000000)
            can_id = (raw_id & 0x1FFFFFFF) if extended else (raw_id & 0x7FF)
            current = {
                "raw_id": raw_id,
                "extended": extended,
                "can_id": can_id,
                "name": m.group(2).strip(),
                "dlc": int(m.group(3)),
                "sender": m.group(4).strip(),
                "signals": [],
                "period_ms": None,
                "raw_lines": [line.strip()],
            }
            messages.append(current)
            by_raw.setdefault(raw_id, current)
            continue
        if current is not None and stripped.startswith("SG_ "):
            sig_m = _DBC_SG_RE.match(line)
            if not sig_m:
                continue
            mux = (sig_m.group(2) or "").strip()
            receivers = [
                r.strip()
                for r in (sig_m.group(12) or "").split(",")
                if r.strip() and r.strip() != "Vector__XXX"
            ]
            sig: dict[str, Any] = {
                "name": sig_m.group(1),
                "start_bit": int(sig_m.group(3)),
                "length": int(sig_m.group(4)),
                "byte_order": "little" if sig_m.group(5) == "1" else "big",
                "signed": sig_m.group(6) == "-",
                "scale": sig_m.group(7).strip(),
                "offset": sig_m.group(8).strip(),
                "min": sig_m.group(9).strip(),
                "max": sig_m.group(10).strip(),
                "unit": sig_m.group(11).strip(),
            }
            if mux:
                sig["mux"] = mux
            if receivers:
                sig["receivers"] = receivers
            current["signals"].append(sig)
            current["raw_lines"].append(line.strip())
            continue
        if stripped.startswith("BA_ "):
            cm = _DBC_CYCLE_RE.match(line)
            if cm:
                msg = by_raw.get(int(cm.group(1)))
                if msg is not None and msg.get("period_ms") is None:
                    msg["period_ms"] = int(cm.group(2))
        # blank line terminates current raw block accumulation but keep current
        # until next BO_ because SG_/CM_ lines can be interleaved in some DBCs.
    return messages


def _ingest_dbc(
    batch: NormalizedBatch,
    root: Path,
    path: Path,
    *,
    kind: str,
    scope: str,
    brand: str,
    vehicle: str,
    aliases: list[str],
    license_: str,
    expected_msgs: int,
    expected_sigs: int,
    bus: str,
    source_kind: str | None = None,
    source_title: str | None = None,
) -> int:
    rel = _rel(root, path)
    text = _read_text(path)
    messages = _parse_dbc(text)
    sig_total = sum(len(m["signals"]) for m in messages)
    if len(messages) != expected_msgs or sig_total != expected_sigs:
        raise AssertionError(
            f"{path.name}: expected {expected_msgs} BO_/{expected_sigs} SG_, "
            f"parsed {len(messages)}/{sig_total}"
        )
    for m in messages:
        ident = _hex_id_identifier(m["can_id"])
        content = "\n".join(m["raw_lines"]).strip()
        _add(
            batch,
            "can_messages",
            {
                "kind": kind,
                "identifier": ident,
                "name": m["name"][:240],
                "bus": bus,
                "dlc": m["dlc"],
                "period_ms": str(m["period_ms"]) if m.get("period_ms") is not None else None,
                "content": content[:8000],
                "fields_json": {
                    "sender": m["sender"],
                    "extended": m["extended"],
                    "raw_id": m["raw_id"],
                    "dlc": m["dlc"],
                    "signals": m["signals"],
                },
                "brand": brand,
                "vehicle": vehicle,
                "scope": scope,
                "extra": {
                    "format": "dbc",
                    "file": rel,
                    "raw_id": m["raw_id"],
                    "extended": m["extended"],
                    "sender": m["sender"],
                    "signal_count": len(m["signals"]),
                    "aliases": aliases,
                    "bus": bus,
                    "framework": "Vector DBC",
                },
            },
            source=rel,
            license=license_,
        )
    _register(
        batch,
        rel,
        kind=source_kind or kind,
        title=source_title or path.name,
        license=license_,
        records=len(messages),
        notes=f"DBC messages={len(messages)} signals={sig_total} scope={scope} brand={brand}",
    )
    return len(messages)


# ---------------------------------------------------------------------------
# Stdlib ODS / XLSX parsers
# ---------------------------------------------------------------------------
_NS_TABLE = "urn:oasis:names:tc:opendocument:xmlns:table:1.0"
_NS_TEXT = "urn:oasis:names:tc:opendocument:xmlns:text:1.0"
_T_TABLE = f"{{{_NS_TABLE}}}table"
_T_ROW = f"{{{_NS_TABLE}}}table-row"
_T_CELL = f"{{{_NS_TABLE}}}table-cell"
_T_COVERED = f"{{{_NS_TABLE}}}covered-table-cell"
_T_REPEAT_COLS = f"{{{_NS_TABLE}}}number-columns-repeated"
_X_P = f"{{{_NS_TEXT}}}p"

_NS_M = "http://schemas.openxmlformats.org/spreadsheetml/2006/main"
_M_SI = f"{{{_NS_M}}}si"
_M_T = f"{{{_NS_M}}}t"
_M_SHEETS = f"{{{_NS_M}}}sheets"
_M_SHEET = f"{{{_NS_M}}}sheet"
_M_ROW = f"{{{_NS_M}}}row"
_M_C = f"{{{_NS_M}}}c"
_M_V = f"{{{_NS_M}}}v"
_M_IS = f"{{{_NS_M}}}is"
_R_ID = "{http://schemas.openxmlformats.org/officeDocument/2006/relationships}id"


def _ods_cell_text(cell: ET.Element) -> str:
    paragraphs = cell.findall(_X_P)
    if paragraphs:
        return "\n".join("".join(p.itertext()) for p in paragraphs).strip()
    return "".join(cell.itertext()).strip()


def _read_ods(path: Path) -> list[tuple[str, list[list[str]]]]:
    with zipfile.ZipFile(path) as zf:
        root = ET.fromstring(zf.read("content.xml"))
    sheets: list[tuple[str, list[list[str]]]] = []
    for table in root.findall(f".//{_T_TABLE}"):
        name = table.get(f"{{{_NS_TABLE}}}name") or ""
        rows: list[list[str]] = []
        for row in table.findall(_T_ROW):
            vals: list[str] = []
            for cell in list(row):
                if cell.tag not in (_T_CELL, _T_COVERED):
                    continue
                rep_s = cell.get(_T_REPEAT_COLS)
                rep = int(rep_s) if rep_s and rep_s.isdigit() else 1
                text = _ods_cell_text(cell)
                if not text and rep > 50:
                    # trailing blank padding cell repeated to the sheet limit
                    rep = 1
                if rep > 200:
                    rep = 200
                vals.extend([text] * rep)
            while vals and not vals[-1]:
                vals.pop()
            rows.append(vals)
        sheets.append((name, rows))
    return sheets


def _xlsx_col_index(ref: str) -> int | None:
    m = re.match(r"([A-Z]+)", ref or "")
    if not m:
        return None
    n = 0
    for ch in m.group(1):
        n = n * 26 + (ord(ch) - 64)
    return n - 1


def _read_xlsx(path: Path) -> list[tuple[str, list[tuple[int, dict[int, str]]]]]:
    with zipfile.ZipFile(path) as zf:
        names = set(zf.namelist())
        shared: list[str] = []
        if "xl/sharedStrings.xml" in names:
            sroot = ET.fromstring(zf.read("xl/sharedStrings.xml"))
            for si in sroot.findall(_M_SI):
                shared.append("".join(t.text or "" for t in si.iter(_M_T)))
        wb = ET.fromstring(zf.read("xl/workbook.xml"))
        rels = ET.fromstring(zf.read("xl/_rels/workbook.xml.rels"))
        relmap: dict[str, str] = {}
        for rel in rels:
            rid = rel.get("Id")
            target = rel.get("Target")
            if rid and target:
                relmap[rid] = target
        sheets: list[tuple[str, list[tuple[int, dict[int, str]]]]] = []
        sheets_el = wb.find(_M_SHEETS)
        if sheets_el is None:
            return sheets
        for sh in sheets_el.findall(_M_SHEET):
            sheet_name = sh.get("name") or ""
            rid = sh.get(_R_ID) or ""
            target = relmap.get(rid, "")
            target = target.lstrip("/")
            if not target.startswith("xl/"):
                target = posixpath.normpath(posixpath.join("xl", target))
            else:
                target = posixpath.normpath(target)
            root = ET.fromstring(zf.read(target))
            rows: list[tuple[int, dict[int, str]]] = []
            for row in root.findall(f".//{_M_ROW}"):
                rno_s = row.get("r") or ""
                rno = int(rno_s) if rno_s.isdigit() else 0
                cells: dict[int, str] = {}
                for c in row.findall(_M_C):
                    ci = _xlsx_col_index(c.get("r") or "")
                    if ci is None:
                        continue
                    ctype = c.get("t")
                    v = c.find(_M_V)
                    is_el = c.find(_M_IS)
                    if ctype == "s" and v is not None and v.text is not None:
                        try:
                            idx = int(v.text)
                        except ValueError:
                            idx = -1
                        val = shared[idx] if 0 <= idx < len(shared) else ""
                    elif ctype == "inlineStr" and is_el is not None:
                        val = "".join(t.text or "" for t in is_el.iter(_M_T))
                    elif v is not None:
                        val = v.text or ""
                    else:
                        val = ""
                    cells[ci] = val
                rows.append((rno, cells))
            sheets.append((sheet_name, rows))
    return sheets


def _cells_list(cells: dict[int, str]) -> list[str]:
    if not cells:
        return []
    mx = max(cells)
    return [cells.get(i, "") for i in range(mx + 1)]


# ---------------------------------------------------------------------------
# Pure-stdlib PDF RC4 page-count verification
# ---------------------------------------------------------------------------
_PDF_PAD = bytes([
    0x28, 0xBF, 0x4E, 0x5E, 0x4E, 0x75, 0x8A, 0x41,
    0x64, 0x00, 0x4E, 0x56, 0xFF, 0xFA, 0x01, 0x08,
    0x2E, 0x2E, 0x00, 0xB6, 0xD0, 0x68, 0x3E, 0x80,
    0x2F, 0x0C, 0xA9, 0xFE, 0x64, 0x53, 0x69, 0x7A,
])


def _pdf_rc4(key: bytes, data: bytes) -> bytes:
    state = list(range(256))
    j = 0
    klen = len(key)
    for i in range(256):
        j = (j + state[i] + key[i % klen]) & 255
        state[i], state[j] = state[j], state[i]
    i = j = 0
    out = bytearray()
    for ch in data:
        i = (i + 1) & 255
        j = (j + state[i]) & 255
        state[i], state[j] = state[j], state[i]
        out.append(ch ^ state[(state[i] + state[j]) & 255])
    return bytes(out)


def _pdf_literal(data: bytes, pos: int) -> tuple[bytes, int]:
    if data[pos:pos + 1] != b"(":
        raise ValueError("not a PDF literal string")
    pos += 1
    depth = 1
    out = bytearray()
    while pos < len(data):
        c = data[pos]
        if c == 0x5C:  # backslash
            nxt = data[pos + 1]
            if 48 <= nxt <= 55:
                octs = bytes([nxt])
                pos += 1
                for _ in range(2):
                    if pos + 1 < len(data) and 48 <= data[pos + 1] <= 55:
                        pos += 1
                        octs += bytes([data[pos]])
                out.append(int(octs, 8))
                pos += 1
            else:
                mapping = {
                    ord("n"): 10, ord("r"): 13, ord("t"): 9,
                    ord("b"): 8, ord("f"): 12,
                    ord("("): 40, ord(")"): 41, ord("\\"): 92,
                }
                if nxt in mapping:
                    out.append(mapping[nxt])
                    pos += 2
                elif nxt in (10, 13):
                    pos += 2
                    if nxt == 13 and pos < len(data) and data[pos] == 10:
                        pos += 1
                else:
                    out.append(nxt)
                    pos += 2
        elif c == 0x28:
            depth += 1
            out.append(c)
            pos += 1
        elif c == 0x29:
            depth -= 1
            if depth == 0:
                return bytes(out), pos + 1
            out.append(c)
            pos += 1
        else:
            out.append(c)
            pos += 1
    raise ValueError("unterminated PDF literal string")


def _pdf_verify(path: Path) -> dict[str, Any]:
    """Return size/sha256/page count; handles standard RC4-encrypted PDFs.

    The Movano bodybuilder PDF is encrypted with the standard security
    handler R4/V2 (RC4-128, empty user password) and stores its page tree in
    compressed object streams.  We derive the key per PDF 1.7 Algorithm 2,
    decrypt the ``/ObjStm`` streams and count ``/Type /Page`` objects.
    """
    data = _read_bytes(path)
    if not data.startswith(b"%PDF-"):
        raise AssertionError(f"{path}: missing %PDF header")
    size = len(data)
    sha = hashlib.sha256(data).hexdigest()
    version_m = re.match(rb"%PDF-(\d+\.\d+)", data[:16])
    version = version_m.group(1).decode("ascii") if version_m else ""
    pages: int | None = None
    encrypted = data.find(b"/Filter /Standard") >= 0
    if not encrypted:
        pages = len(re.findall(rb"/Type\s*/Page\b", data))
    else:
        fs = data.find(b"/Filter /Standard")
        obj_start = data.rfind(b"obj", 0, fs) + 3
        obj_end = data.find(b"endobj", fs)
        enc_dict = data[obj_start:obj_end]

        def lit(key: bytes) -> bytes:
            i = enc_dict.find(key)
            if i < 0:
                raise ValueError(f"missing {key!r} in encryption dict")
            p = enc_dict.find(b"(", i)
            return _pdf_literal(enc_dict, p)[0]

        o_val = lit(b"/O")
        u_val = lit(b"/U")
        p_val = int(re.search(rb"/P\s+(-?\d+)", enc_dict).group(1))
        r_val = int(re.search(rb"/R\s+(\d+)", enc_dict).group(1))
        l_val = int(re.search(rb"/Length\s+(\d+)", enc_dict[fs - obj_start:]).group(1))
        id_m = re.search(rb"/ID\s*\[\s*<([0-9A-Fa-f]+)>", data)
        if id_m is None:
            raise ValueError("missing PDF file ID")
        fid = bytes.fromhex(id_m.group(1).decode("ascii"))
        digest = hashlib.md5(_PDF_PAD + o_val + p_val.to_bytes(4, "little", signed=True) + fid).digest()
        if r_val >= 3:
            for _ in range(50):
                digest = hashlib.md5(digest[: l_val // 8]).digest()
        key = digest[: l_val // 8]
        # Verify the user password matches (empty password).
        tmp = hashlib.md5(_PDF_PAD + fid).digest()
        check = _pdf_rc4(key, tmp)
        for i in range(1, 20):
            check = _pdf_rc4(bytes(b ^ i for b in key), check)
        if check != u_val[:16]:
            raise AssertionError(f"{path}: PDF user-password key verification failed")
        page_objs = 0
        for sm in re.finditer(rb"(\d+)\s+(\d+)\s+obj\b(.*?)stream\r?\n", data, re.S):
            obj_num = int(sm.group(1))
            gen = int(sm.group(2))
            header = sm.group(3)
            if b"/ObjStm" not in header:
                continue
            start = sm.end()
            end = data.find(b"endstream", start)
            if end < 0:
                continue
            raw = data[start:end]
            lm = re.search(rb"/Length\s+(\d+)", header)
            if lm:
                raw = raw[: int(lm.group(1))]
            obj_key = hashlib.md5(
                key + obj_num.to_bytes(3, "little") + gen.to_bytes(2, "little")
            ).digest()[: min(len(key) + 5, 16)]
            try:
                decrypted = _pdf_rc4(obj_key, raw)
                decompressed = zlib.decompress(decrypted)
            except Exception:
                continue
            page_objs += len(re.findall(rb"/Type\s*/Page\b", decompressed))
        pages = page_objs
    return {
        "bytes": size,
        "sha256": sha,
        "pdf_version": version,
        "pages": pages,
        "encrypted": encrypted,
        "page_count_method": "decrypted object streams (PDF RC4, stdlib)" if encrypted else "raw /Type /Page scan",
    }


# ---------------------------------------------------------------------------
# GM / Opel
# ---------------------------------------------------------------------------
def _ingest_ampera_battery(batch: NormalizedBatch, root: Path) -> None:
    base = root / GM_REL / "damienmaguire-AmperaBattery"
    dbc = base / "Volt_BMS.dbc"
    n = _ingest_dbc(
        batch,
        root,
        dbc,
        kind="wp23_opel_ampera_bms_dbc",
        scope="ampera_volt_bms",
        brand="opel",
        vehicle="Opel Ampera / Chevrolet Volt BMS",
        aliases=["gm", "vauxhall", "chevrolet", "volt"],
        license_=LIC_MIT,
        expected_msgs=39,
        expected_sigs=112,
        bus="Internal battery CAN 125 kbps",
        source_kind="wp23_opel_ampera_bms_dbc",
    )
    csv_path = base / "Volt_BMS_Master.csv"
    rel = _rel(root, csv_path)
    text = _read_text(csv_path)
    rows = list(csv.reader(io.StringIO(text)))
    if len(rows) != 25:
        raise AssertionError(f"Volt_BMS_Master.csv expected 25 CSV lines, got {len(rows)}")
    headers = [h.strip() for h in rows[0]]
    if headers[:2] != ["Time Stamp", "ID"]:
        raise AssertionError(f"Volt_BMS_Master.csv unexpected headers: {headers[:4]!r}")
    fixed = {"Time Stamp": 0, "ID": 1, "Extended": 2, "Dir": 3, "Bus": 4, "LEN": 5}
    col_idx = {h: i for i, h in enumerate(headers)}
    for k, idx in fixed.items():
        if col_idx.get(k) != idx:
            raise AssertionError(f"Volt_BMS_Master.csv column {k!r} expected index {idx}, got {col_idx.get(k)}")
    frames_by_id: dict[int, list[dict[str, Any]]] = {}
    data_rows = 0
    for idx, row in enumerate(rows[1:], start=2):
        if not any(c.strip() for c in row):
            continue
        data_rows += 1
        id_text = row[col_idx["ID"]].strip()
        fid = int(id_text, 16)
        payload = [row[col_idx.get(f"D{i}", 0)].strip() for i in range(1, 9) if f"D{i}" in col_idx]
        frames_by_id.setdefault(fid, []).append(
            {
                "csv_line": idx,
                "timestamp": row[col_idx["Time Stamp"]].strip(),
                "id_raw": id_text,
                "extended": row[col_idx["Extended"]].strip().lower() == "true",
                "dir": row[col_idx["Dir"]].strip(),
                "bus": row[col_idx["Bus"]].strip(),
                "len": row[col_idx["LEN"]].strip(),
                "payload": payload,
            }
        )
    if data_rows != 24 or set(frames_by_id) != {0x200, 0x300, 0x310}:
        raise AssertionError(
            f"Volt_BMS_Master.csv expected 24 data rows / IDs 200,300,310; "
            f"got rows={data_rows} ids={sorted(hex(k) for k in frames_by_id)}"
        )
    for fid, entries in sorted(frames_by_id.items()):
        sample = entries[0]
        _add(
            batch,
            "can_messages",
            {
                "kind": "wp23_opel_ampera_bms_trace_frame",
                "identifier": _hex_id_identifier(fid),
                "name": f"Observed BMS trace frame 0x{fid:X}",
                "bus": "Internal battery CAN 125 kbps",
                "dlc": sample["len"],
                "content": (
                    f"Observed {len(entries)} time(s) in Volt_BMS_Master.csv; "
                    f"sample payload {' '.join(sample['payload'])}"
                ),
                "fields_json": {
                    "trace_frames": entries,
                    "observed_ids": sorted(f"0x{k:X}" for k in frames_by_id),
                },
                "brand": "opel",
                "vehicle": "Opel Ampera / Chevrolet Volt BMS",
                "scope": "ampera_volt_bms_trace",
                "extra": {
                    "format": "csv_trace_observed_id",
                    "file": rel,
                    "csv_lines": len(rows),
                    "data_rows": data_rows,
                    "observed_count": len(entries),
                    "direction": sample["dir"],
                    "aliases": ["gm", "vauxhall", "chevrolet", "volt"],
                },
            },
            source=rel,
            license=LIC_MIT,
        )
    _register(
        batch,
        rel,
        kind="wp23_opel_ampera_bms_trace",
        title="Volt_BMS_Master.csv",
        license=LIC_MIT,
        records=25,
        notes=f"25 CSV lines (header + 24 trace rows); observed CAN IDs 0x200/0x300/0x310 -> 3 can_messages rows",
    )
    batch.stats["ampera_battery"] = {
        "dbc_messages": n,
        "dbc_signals": 112,
        "csv_lines": len(rows),
        "csv_rows": data_rows,
        "trace_ids": sorted(f"0x{k:X}" for k in frames_by_id),
    }


def _ingest_ampera_charger(batch: NormalizedBatch, root: Path) -> None:
    path = root / GM_REL / "damienmaguire-AmperaCharger" / "charger_ampera.dbc"
    n = _ingest_dbc(
        batch,
        root,
        path,
        kind="wp23_opel_ampera_charger_dbc",
        scope="ampera_charger",
        brand="opel",
        vehicle="Opel Ampera / Chevrolet Volt charger",
        aliases=["gm", "vauxhall", "chevrolet"],
        license_=LIC_MIT,
        expected_msgs=2,
        expected_sigs=6,
        bus="Charger CAN 125 kbps",
        source_kind="wp23_opel_ampera_charger_dbc",
    )
    batch.stats["ampera_charger"] = {"messages": n, "signals": 6}


# OpenHaldex CANID.h section mapping: section id -> (brand, aliases, vehicle, bus, label)
_HALDEX_SECTIONS: dict[str, tuple[str, list[str], str, str, str]] = {
    "haldex_open": ("haldex", [], "OpenHaldex C6", "Haldex / OpenHaldex CAN", "OpenHaldex own IDs + diagnostics"),
    "vag_pq": ("volkswagen", ["vag", "audi", "skoda", "seat"], "VAG PQ (Gen1/Gen2/Gen4/Gen5)", "VAG PQ CAN", "VAG PQ"),
    "vag_mqb": ("volkswagen", ["vag", "audi", "skoda", "seat"], "VAG MQB (Gen5 0CQ/VAQ)", "VAG MQB CAN", "VAG MQB"),
    "ford_focus": ("ford", [], "Ford Focus RS / Kuga Mk1", "Ford CAN", "Ford Focus RS / Kuga Mk1"),
    "ford_c1": ("ford", [], "Ford C1 platform (Focus Mk2)", "Ford C1 CAN", "Ford C1"),
    "gm_opel": ("opel", ["gm", "vauxhall"], "GM Vauxhall / Opel Insignia FDCM (Gen41)", "GM GMLAN 11-bit", "GM Vauxhall/Opel"),
    "land_rover": ("landrover", [], "Land Rover Freelander 2 / Evoque Gen4", "Land Rover CAN", "Land Rover"),
    "saab": ("saab", ["gm"], "SAAB 9-3 XWD (GM family)", "SAAB CAN", "SAAB"),
    "volvo": ("volvo", [], "Volvo P2/P1/P3/SPC Haldex", "Volvo CAN", "Volvo"),
}

_CANID_DEFINE_RE = re.compile(
    r"^\s*#define\s+(\w+)\s+\(?0x([0-9A-Fa-f]+)[uUlL]*\)?(?:\s*//\s*(.*?))?\s*$"
)
_ANY_DEFINE_RE = re.compile(r"^\s*#define\s+(\w+)\s+(.+?)\s*$")


def _parse_canid_header(text: str) -> tuple[list[dict[str, Any]], int, int]:
    section = "haldex_open"
    macros: list[dict[str, Any]] = []
    define_lines = 0
    for line_no, raw_line in enumerate(text.splitlines(), 1):
        line = raw_line.rstrip("\r")
        if line.startswith("// VAG PQ -"):
            section = "vag_pq"
        elif line.startswith("// VAG MQB -"):
            section = "vag_mqb"
        elif line.startswith("// Ford - Focus RS"):
            section = "ford_focus"
        elif line.startswith("// Ford C1 platform"):
            section = "ford_c1"
        elif line.startswith("// GM - Vauxhall / Opel"):
            section = "gm_opel"
        elif line.startswith("// Land Rover -"):
            section = "land_rover"
        elif line.startswith("// SAAB -"):
            section = "saab"
        elif line.startswith("// Volvo - P2 pre-facelift"):
            section = "volvo"
        if _ANY_DEFINE_RE.match(line):
            define_lines += 1
        m = _CANID_DEFINE_RE.match(line)
        if m:
            macros.append(
                {
                    "line": line_no,
                    "section": section,
                    "name": m.group(1),
                    "value": int(m.group(2), 16),
                    "value_hex": f"0x{m.group(2)}",
                    "comment": (m.group(3) or "").strip(),
                    "raw_line": line.strip(),
                    "expression": None,
                }
            )
            continue
        em = re.match(
            r"^\s*#define\s+(\w+)\s+\(?0x([0-9A-Fa-f]+)[uUlL]*\s*\+\s*(\w+)\)?(?:\s*//\s*(.*?))?\s*$",
            line,
        )
        if em:
            macros.append(
                {
                    "line": line_no,
                    "section": section,
                    "name": em.group(1),
                    "value": int(em.group(2), 16),
                    "value_hex": None,
                    "comment": (em.group(4) or "").strip(),
                    "raw_line": line.strip(),
                    "expression": {"base_hex": f"0x{em.group(2)}", "symbol": em.group(3)},
                }
            )
    # Resolve the single symbolic expression (KWP_TP20_SETUP_RX_ID = 0x200u + KWP_TP20_HALDEX_ADDR).
    by_name = {m["name"]: m["value"] for m in macros}
    for m in macros:
        expr = m.get("expression")
        if expr:
            sym = expr["symbol"]
            if sym not in by_name:
                raise AssertionError(f"CANID.h expression references unknown symbol {sym!r}")
            m["value"] = int(expr["base_hex"], 16) + by_name[sym]
            m["value_hex"] = f"0x{m['value']:X}"
    return macros, define_lines, define_lines - len(macros)


def _ingest_openhaldex(batch: NormalizedBatch, root: Path) -> None:
    base = root / GM_REL / "Forbes-OpenHaldex-C6"
    header_path = base / "src" / "CAN" / "CANID.h"
    rel = _rel(root, header_path)
    text = _read_text(header_path)
    macros, define_lines, non_hex = _parse_canid_header(text)
    if len(macros) != 329:
        raise AssertionError(f"CANID.h expected 329 hex #define macros, got {len(macros)}")
    if define_lines != 338:
        raise AssertionError(f"CANID.h expected 338 #define lines, got {define_lines}")
    names = [m["name"].upper() for m in macros]
    if len(set(names)) != len(names):
        raise AssertionError("CANID.h duplicate macro names after upper-casing")
    section_counts: Counter[str] = Counter()
    brand_counts: Counter[str] = Counter()
    for m in macros:
        brand, aliases, vehicle, bus, label = _HALDEX_SECTIONS[m["section"]]
        section_counts[m["section"]] += 1
        brand_counts[brand] += 1
        ident = m["name"].upper()
        val = m["value"]
        extended = val > 0x7FF
        _add(
            batch,
            "can_messages",
            {
                "kind": "wp23_haldex_canid_macro",
                "identifier": ident,
                "name": m["name"],
                "bus": bus,
                "content": m["raw_line"],
                "fields_json": {
                    "macro": m["name"],
                    "value_hex": m["value_hex"],
                    "value_int": val,
                    "extended": extended,
                    "line": m["line"],
                },
                "brand": brand,
                "vehicle": vehicle,
                "scope": "openhaldex_c6_canid",
                "extra": {
                    "format": "c_define_can_id_macro",
                    "file": rel,
                    "section": m["section"],
                    "section_label": label,
                    "frame_id": _hex_id_identifier(val),
                    "value_int": val,
                    "value_hex": m["value_hex"],
                    "extended": extended,
                    "comment": m["comment"][:1000],
                    "aliases": aliases,
                    "line": m["line"],
                },
            },
            source=rel,
            license=LIC_MIT,
        )
    _register(
        batch,
        rel,
        kind="wp23_haldex_canid_header",
        title="CANID.h",
        license=LIC_MIT,
        records=len(macros),
        notes=(
            f"338 #define lines = 329 hex CAN/UDS macro values + {non_hex} non-hex numeric/float constants; "
            "section-scoped brands (GM/Opel Insignia section -> brand opel alias gm)"
        ),
    )
    # Reference-only source registrations for the reverse-engineering siblings.
    for sub in (
        "src/CAN/Standalone/GM.cpp",
        "src/CAN/Chassis.cpp",
        "src/CAN/Haldex.cpp",
    ):
        p = base / sub
        if p.is_file():
            _register(
                batch,
                _rel(root, p),
                kind="reference_doc",
                title=p.name,
                license=LIC_MIT,
                records=1,
                notes="Haldex/GM/Chassis CAN ID reference source (read-only; values parsed from CANID.h)",
            )
    batch.stats["openhaldex_canid"] = {
        "define_lines": define_lines,
        "hex_macro_ids": len(macros),
        "non_hex_constants": non_hex,
        "sections": dict(sorted(section_counts.items())),
        "brands": dict(sorted(brand_counts.items())),
    }
    gm_count = section_counts.get("gm_opel", 0)
    batch.stats["openhaldex_canid"]["gm_opel_macros"] = gm_count


def _ingest_gmlan_karlyamashita(batch: NormalizedBatch, root: Path) -> None:
    base = root / GM_REL / "karlyamashita-gmlan"
    specs = (
        ("GMLAN_CAN_ID.h", "gmlan_karlyamashita", 51),
        ("GMLAN_CAN_ID_V2.h", "gmlan_karlyamashita_v2", 7),
    )
    total = 0
    for fname, scope, expected in specs:
        path = base / fname
        rel = _rel(root, path)
        text = _read_text(path)
        rows: list[dict[str, Any]] = []
        for line_no, raw_line in enumerate(text.splitlines(), 1):
            line = raw_line.rstrip("\r")
            m = re.match(
                r"^\s*#define\s+(\w+)\s+\(?0x([0-9A-Fa-f]+)[uUlL]*\)?(?:\s*//\s*(.*?))?\s*$",
                line,
            )
            if not m:
                continue
            val = int(m.group(2), 16)
            ident = f"{val:08X}" if val > 0x7FF else f"{val:03X}"
            rows.append(
                {
                    "identifier": ident,
                    "line": line_no,
                    "macro": m.group(1),
                    "value": val,
                    "value_hex": f"0x{m.group(2)}",
                    "comment": (m.group(3) or "").strip(),
                    "raw_line": line.strip(),
                }
            )
        if len(rows) != expected:
            raise AssertionError(f"{fname}: expected {expected} hex #defines, got {len(rows)}")
        if len({r["identifier"] for r in rows}) != len(rows):
            raise AssertionError(f"{fname}: duplicate CAN ID identifiers")
        for r in rows:
            extended = r["value"] > 0x7FF
            _add(
                batch,
                "can_messages",
                {
                    "kind": "wp23_opel_gmlan_can_id",
                    "identifier": r["identifier"],
                    "name": r["macro"],
                    "bus": "GMLAN 29-bit" if extended else "GMLAN 11-bit",
                    "content": r["raw_line"],
                    "fields_json": {
                        "macro": r["macro"],
                        "value_int": r["value"],
                        "value_hex": r["value_hex"],
                        "extended": extended,
                        "line": r["line"],
                    },
                    "brand": "opel",
                    "vehicle": "GM GMLAN (Chevrolet/Opel)",
                    "scope": scope,
                    "extra": {
                        "format": "c_define_gmlan_id",
                        "file": rel,
                        "macro": r["macro"],
                        "frame_id": _hex_id_identifier(r["value"]),
                        "value_int": r["value"],
                        "extended": extended,
                        "comment": r["comment"][:500],
                        "aliases": ["gm", "vauxhall", "chevrolet"],
                        "line": r["line"],
                    },
                },
                source=rel,
                license=LIC_UNLICENSED,
            )
        _register(
            batch,
            rel,
            kind="wp23_gmlan_can_id_header",
            title=fname,
            license=LIC_UNLICENSED,
            records=len(rows),
            notes=f"{len(rows)} active hex GMLAN #define IDs",
        )
        total += len(rows)
    batch.stats["karlyamashita_gmlan"] = {"headers": 2, "can_ids": total}


def _ingest_corsa_d_stereo(batch: NormalizedBatch, root: Path) -> None:
    base = root / GM_REL / "adamczykpiotr-CAN_Stereo_Adapter"
    specs = (
        ("Brightness.cpp", "Brightness dimmer frame", "brightness level in frame->data[1] (0x00 mapped to 0xFF)"),
        ("Buttons.cpp", "Steering wheel / panel buttons frame", "3-byte button code compared at frame->data+5"),
        ("Handbrake.cpp", "Handbrake status frame", "frame->data[1] == 0x01 means active"),
        ("Reverse.cpp", "Reverse gear status frame", "frame->data[1] == 0x01 means active"),
    )
    emitted = 0
    for fname, name, note in specs:
        path = base / fname
        rel = _rel(root, path)
        text = _read_text(path)
        ids = []
        line_text = ""
        for line_no, line in enumerate(text.splitlines(), 1):
            m = re.search(r"frame->id\s*!=\s*0x([0-9A-Fa-f]+)", line)
            if m:
                ids.append((int(m.group(1), 16), line_no, line.strip()))
                line_text = line.strip()
        if len(ids) != 1:
            raise AssertionError(f"{fname}: expected 1 literal frame->id, got {len(ids)}")
        val, line_no, raw_line = ids[0]
        fields: dict[str, Any] = {
            "handler_file": fname,
            "handler_file_source": rel,
            "line": line_no,
            "raw_line": raw_line,
            "decode_note": note,
        }
        if fname == "Buttons.cpp":
            buttons = []
            for bm in re.finditer(r"\{\s*(0x[0-9A-Fa-f]+),\s*(0x[0-9A-Fa-f]+),\s*(0x[0-9A-Fa-f]+)\s*\}\s*,?\s*//\s*(\S+)", text):
                buttons.append(
                    {"bytes": [bm.group(1), bm.group(2), bm.group(3)], "label": bm.group(4).strip()}
                )
            fields["button_codes"] = buttons
        _add(
            batch,
            "can_messages",
            {
                "kind": "wp23_opel_corsa_d_stereo_frame",
                "identifier": _hex_id_identifier(val),
                "name": name,
                "bus": "CAN 33.3 kbps (single-wire GMLAN / SW-CAN)",
                "content": raw_line,
                "fields_json": fields,
                "brand": "opel",
                "vehicle": "Opel/Vauxhall Corsa D (2006-2014)",
                "scope": "corsa_d_stereo_adapter",
                "extra": {
                    "format": "cpp_frame_id_literal",
                    "file": rel,
                    "line": line_no,
                    "handler_file": fname,
                    "decode_note": note,
                    "aliases": ["vauxhall", "gm"],
                    "license_note": "repository has no LICENSE file; unlicensed public GitHub source",
                },
            },
            source=rel,
            license=LIC_UNLICENSED,
        )
        _register(
            batch,
            rel,
            kind="wp23_opel_corsa_d_stereo_handler",
            title=fname,
            license=LIC_UNLICENSED,
            records=1,
            notes=f"Corsa D stereo adapter frame handler; literal CAN ID 0x{val:X}",
        )
        emitted += 1
    _add_reference_doc(
        batch,
        root,
        base / "readme.md",
        identifier="ADAMCZYKPIOTR_CAN_STEREO_ADAPTER_README",
        title="CAN stereo adapter (Opel/Vauxhall Corsa D)",
        brand="opel",
        scope="corsa_d_stereo_adapter",
        license=LIC_UNLICENSED,
        aliases=["vauxhall", "gm"],
        keywords={"reference_doc": True, "opel": True, "corsa": True, "can": True},
    )
    batch.stats["corsa_d_stereo_adapter"] = {"can_ids": emitted}


def _ingest_insignia_climatronic(batch: NormalizedBatch, root: Path) -> None:
    base = root / GM_REL / "ufnalski-insignia-climatronic"
    main_c = base / "Core" / "Src" / "main.c"
    rel = _rel(root, main_c)
    text = _read_text(main_c)
    rows: list[tuple[str, int, int, str, str]] = []
    for line_no, raw_line in enumerate(text.splitlines(), 1):
        line = raw_line.rstrip("\r")
        m = re.match(
            r"^\s*#define\s+(\w+_LIN_MSG_ID)\s+0x([0-9A-Fa-f]+)\s*(?://\s*(.*))?$",
            line,
        )
        if not m:
            continue
        rows.append((m.group(1), int(m.group(2), 16), line_no, (m.group(3) or "").strip(), line.strip()))
    if len(rows) != 4:
        raise AssertionError(f"insignia main.c expected 4 LIN_MSG_ID defines, got {len(rows)}")
    if len({r[1] for r in rows}) != 4:
        raise AssertionError("insignia main.c duplicate LIN message IDs")
    for macro, val, line_no, comment, raw_line in rows:
        _add(
            batch,
            "can_messages",
            {
                "kind": "wp23_opel_insignia_lin_frame",
                "identifier": _hex_id_identifier(val),
                "name": macro,
                "bus": "LIN bus (climatronic panel; SW-CAN transceiver unused in hack)",
                "content": raw_line,
                "fields_json": {
                    "macro": macro,
                    "value_int": val,
                    "line": line_no,
                    "comment": comment,
                },
                "brand": "opel",
                "vehicle": "Opel Insignia A (2015) climatronic panel",
                "scope": "insignia_a_climatronic_lin",
                "extra": {
                    "format": "c_define_lin_msg_id",
                    "file": rel,
                    "macro": macro,
                    "frame_id": _hex_id_identifier(val),
                    "comment": comment,
                    "bus_note": "LIN message header ID (not a CAN frame); panel SW-CAN path is unused in this hack",
                    "aliases": ["vauxhall", "gm"],
                    "line": line_no,
                },
            },
            source=rel,
            license=LIC_MIT,
        )
    _register(
        batch,
        rel,
        kind="wp23_opel_insignia_lin_ids",
        title="main.c",
        license=LIC_MIT,
        records=len(rows),
        notes="4 LIN_MSG_ID #defines from Insignia A climatronic panel firmware",
    )
    _add_reference_doc(
        batch,
        root,
        base / "README.md",
        identifier="UFNALSKI_INSIGNIA_CLIMATRONIC_README",
        title="Opel Insignia A (facelift 2015) climatronic panel (STM32G431KB)",
        brand="opel",
        scope="insignia_a_climatronic",
        license=LIC_MIT,
        aliases=["vauxhall", "gm"],
        keywords={"reference_doc": True, "opel": True, "insignia": True, "lin": True},
    )
    batch.stats["insignia_climatronic"] = {"lin_msg_ids": len(rows)}


# ---------------------------------------------------------------------------
# Renault / Dacia
# ---------------------------------------------------------------------------
def _ingest_movano_pdf(batch: NormalizedBatch, root: Path) -> None:
    path = root / REN_REL / "bodybuilder_pdfs" / "Aufbaurichtlinie_MovanoB_08_2018_Movano_Teil_1-7.pdf"
    rel = _rel(root, path)
    info = _pdf_verify(path)
    if info["pages"] != 449:
        raise AssertionError(f"Movano PDF expected 449 pages, verified {info['pages']}")
    if info["pages"] is None:
        raise AssertionError("Movano PDF pages not verified")
    ident = "AUFBAURICHTLINIE_MOVANOB_2018_TEIL_1_7"
    _add(
        batch,
        "manuals",
        {
            "kind": "wp23_renault_oem_manual_pdf",
            "identifier": ident,
            "title": "Aufbaurichtlinie Movano B 08/2018 (Movano Teil 1-7)",
            "path": rel,
            "url": None,
            "chars": 0,
            "keywords": {
                "movano": True,
                "bodybuilder": True,
                "aufbaurichtlinie": True,
                "opel": True,
                "renault": True,
                "pdf": True,
            },
            "content": "",
            "brand": "renault",
            "scope": "movano_b_bodybuilder_2018",
            "extra": {
                "format": "pdf",
                "pages": info["pages"],
                "page_count_verified": True,
                "sha256": info["sha256"],
                "bytes": info["bytes"],
                "pdf_version": info["pdf_version"],
                "encrypted": info["encrypted"],
                "page_count_method": info["page_count_method"],
                "aliases": ["opel", "vauxhall"],
                "title_from_filename": path.name,
                "content_note": "binary PDF indexed as metadata only; chars=0 by design",
            },
        },
        source=rel,
        license=LIC_OEM,
        confidence=CONF_OEM,
    )
    _register(
        batch,
        rel,
        kind="wp23_renault_oem_manual_pdf",
        title=path.name,
        license=LIC_OEM,
        confidence=CONF_OEM,
        records=1,
        notes=f"OEM bodybuilder PDF; {info['pages']} pages verified; sha256={info['sha256']}",
    )
    batch.stats["movano_pdf"] = info


def _ingest_renault_ze40_dbc(batch: NormalizedBatch, root: Path) -> None:
    path = root / REN_REL / "Zoe-PH1-EV-CAN-data" / "ZE40.dbc"
    n = _ingest_dbc(
        batch,
        root,
        path,
        kind="wp23_renault_ze40_dbc",
        scope="zoe_ph1_ze40_bms",
        brand="renault",
        vehicle="Renault Fluence ZE / Zoe Ph1 (ZE40 battery)",
        aliases=["zoe", "fluence"],
        license_=LIC_GPL3,
        expected_msgs=3,
        expected_sigs=9,
        bus="ZE40 battery CAN",
        source_kind="wp23_renault_ze40_dbc",
    )
    batch.stats["ze40_dbc"] = {"messages": n, "signals": 9}


def _ods_frame_rows(rows: list[list[str]]) -> list[dict[str, Any]]:
    frames: list[dict[str, Any]] = []
    bus = "Standard CAN 500 kbps (OBD pins 6/14)"
    section = "standard"
    for idx, row in enumerate(rows):
        if len(row) > 1 and any("MultiMedia" in c for c in row[:5]):
            bus = "MultiMedia CAN 500 kbps (pins 12/13)"
            section = "multimedia"
        if len(row) < 3:
            continue
        pid_raw = row[2].strip()
        if not re.fullmatch(r"0x[0-9A-Fa-f]+", pid_raw):
            continue
        val = int(pid_raw, 16)
        period_raw = row[1].strip() if len(row) > 1 else ""
        period_ms = period_raw if re.fullmatch(r"\d+", period_raw) else None
        groups: dict[str, str] = {}
        for byte_i in range(8):
            start = 3 + byte_i * 8
            if start >= len(row):
                break
            parts = [p for p in row[start:start + 8] if p.strip()]
            if parts:
                groups[f"B{byte_i}"] = " | ".join(parts)
        raw_cells = {str(ci): v for ci, v in enumerate(row) if v.strip()}
        content_parts = [f"{k}: {v}" for k, v in groups.items()]
        first_desc = next((v for v in groups.values() if v), "")
        frames.append(
            {
                "row_index": idx,
                "val": val,
                "pid_raw": pid_raw,
                "period_raw": period_raw,
                "period_ms": period_ms,
                "groups": groups,
                "raw_cells": raw_cells,
                "section": section,
                "bus": bus,
                "first_desc": first_desc,
                "content": "; ".join(content_parts),
            }
        )
    return frames


def _ingest_renault_ze40_ods(batch: NormalizedBatch, root: Path) -> None:
    path = root / REN_REL / "Zoe-PH1-EV-CAN-data" / "CANBUS Fluence ZE40.ods"
    rel = _rel(root, path)
    sheets = _read_ods(path)
    if len(sheets) != 15:
        raise AssertionError(f"ZE40 ODS expected 15 sheets, got {len(sheets)}")
    total_rows = sum(len(rows) for _, rows in sheets)
    if total_rows != 908:
        raise AssertionError(f"ZE40 ODS expected 908 raw table-row elements, got {total_rows}")
    names = [name for name, _ in sheets]
    if "Free Frames" not in names[0] or names[-1] != "Battery":
        raise AssertionError(f"ZE40 ODS unexpected sheet layout: {names}")
    # --- Free frames -> can_messages
    free_frames = _ods_frame_rows(sheets[0][1])
    if len(free_frames) != 76:
        raise AssertionError(f"ZE40 Free Frames expected 76 CAN IDs, got {len(free_frames)}")
    if len({f["val"] for f in free_frames}) != 76:
        raise AssertionError("ZE40 Free Frames duplicate CAN IDs")
    for f in free_frames:
        content = f["content"] or (
            f"PID {f['pid_raw']} period={f['period_raw'] or 'n/a'} "
            "(frame listed in sheet without byte descriptions)"
        )
        _add(
            batch,
            "can_messages",
            {
                "kind": "wp23_renault_ze40_free_frame",
                "identifier": _hex_id_identifier(f["val"]),
                "name": (f["first_desc"] or f"CAN frame {f['pid_raw']}")[:200],
                "bus": f["bus"],
                "period_ms": f["period_ms"],
                "content": content[:6000],
                "fields_json": {
                    "sheet": sheets[0][0],
                    "row_index": f["row_index"],
                    "section": f["section"],
                    "period_raw": f["period_raw"],
                    "bytes": f["groups"],
                    "raw_cells": f["raw_cells"],
                },
                "brand": "renault",
                "vehicle": "Renault Fluence ZE / Zoe Ph1 (ZE40 battery)",
                "scope": "zoe_ze40_free_frames",
                "extra": {
                    "format": "ods_free_frame_row",
                    "file": rel,
                    "sheet": sheets[0][0],
                    "row_index": f["row_index"],
                    "pid_raw": f["pid_raw"],
                    "period_raw": f["period_raw"],
                    "section": f["section"],
                    "bus": f["bus"],
                    "byte_groups_present": len(f["groups"]),
                    "aliases": ["zoe", "fluence"],
                },
            },
            source=rel,
            license=LIC_GPL3,
        )
    # --- Battery sheet -> can_messages
    battery_rows = _ods_frame_rows(sheets[-1][1])
    if len(battery_rows) != 27:
        raise AssertionError(f"ZE40 Battery sheet expected 27 CAN IDs, got {len(battery_rows)}")
    if len({f["val"] for f in battery_rows}) != 27:
        raise AssertionError("ZE40 Battery sheet duplicate CAN IDs")
    for f in battery_rows:
        content = f["content"] or (
            f"PID {f['pid_raw']} period={f['period_raw'] or 'n/a'} "
            "(frame listed in Battery sheet without byte descriptions)"
        )
        _add(
            batch,
            "can_messages",
            {
                "kind": "wp23_renault_ze40_battery_can",
                "identifier": _hex_id_identifier(f["val"]),
                "name": (f["first_desc"] or f"CAN frame {f['pid_raw']}")[:200],
                "bus": "Battery CAN 500 kbps (BMS/charger)",
                "period_ms": f["period_ms"],
                "content": content[:6000],
                "fields_json": {
                    "sheet": sheets[-1][0],
                    "row_index": f["row_index"],
                    "period_raw": f["period_raw"],
                    "bytes": f["groups"],
                    "raw_cells": f["raw_cells"],
                },
                "brand": "renault",
                "vehicle": "Renault Fluence ZE / Zoe Ph1 (ZE40 battery)",
                "scope": "zoe_ze40_battery_can",
                "extra": {
                    "format": "ods_battery_frame_row",
                    "file": rel,
                    "sheet": sheets[-1][0],
                    "row_index": f["row_index"],
                    "pid_raw": f["pid_raw"],
                    "period_raw": f["period_raw"],
                    "bus": "Battery connector CAN 500 kbps",
                    "byte_groups_present": len(f["groups"]),
                    "aliases": ["zoe", "fluence"],
                },
            },
            source=rel,
            license=LIC_GPL3,
        )
    # --- 13 ISO-TP ECU sheets -> dids_pids (read-only metadata)
    iso_specs: list[tuple[int, str, str, str, str]] = []
    for idx in range(1, 14):
        sheet_name = names[idx]
        m = re.match(r"^\d+\s*-\s*(.+)$", sheet_name)
        if not m:
            raise AssertionError(f"cannot parse ZE40 sheet title {sheet_name!r}")
        rest = m.group(1).strip()
        idm = re.search(r"(?:^|\s|-)([0-9A-Fa-f]{6})$", rest)
        if idm:
            id6 = idm.group(1)
            label = rest[: idm.start()].rstrip(" -").strip()
        else:
            id6 = ""
            label = rest.strip()
        if len(id6) == 6:
            req, resp = id6[:3].upper(), id6[3:].upper()
        else:
            # Header fallback from 'Request PID 0x079B' / 'Answer PID 0x07BB' lines
            req = resp = ""
            for row in sheets[idx][1]:
                joined = " ".join(row)
                rm = re.search(r"Request PID 0x0?([0-9A-Fa-f]{3})", joined)
                am = re.search(r"Answer PID 0x0?([0-9A-Fa-f]{3})", joined)
                if rm and not req:
                    req = rm.group(1).upper()
                if am and not resp:
                    resp = am.group(1).upper()
        if req and resp and req == resp:
            # e.g. telematic sheet has both request and response IDs embedded
            pass
        if not req or not resp:
            raise AssertionError(f"ZE40 sheet {sheet_name!r}: missing req/resp CAN IDs (got {req}/{resp})")
        key = re.sub(r"[^A-Za-z0-9]+", "_", label).strip("_").upper()
        iso_specs.append((idx, sheet_name, key, req, resp))

    def _is_byte_token(v: str) -> bool:
        return bool(re.fullmatch(r"[0-9A-Fa-f]{1,2}", v.strip()))

    did_count = 0
    per_sheet: dict[str, dict[str, Any]] = {}
    used_identifiers: set[str] = set()
    for idx, sheet_name, key, req, resp in iso_specs:
        rows = sheets[idx][1]
        header = f"{req} -> {resp}"
        in_table = False
        emitted = 0
        for row_idx, row in enumerate(rows):
            if len(row) < 2:
                continue
            if any(x.strip() in ("XX", "YY", "ZZ") for x in row[:4]) or any(
                x.strip() == "Code (Hex)" for x in row[:2]
            ):
                in_table = True
                continue
            if not in_table:
                continue
            if any(x.strip() in ("Raw", "Char", "Single frame", "Multi frame") for x in row[:3]):
                continue
            label_cell = row[0].strip() if row else ""
            codes: list[str] = []
            desc_start = 4
            non_byte_seen = False
            for ci in range(1, 4):
                v = row[ci].strip() if ci < len(row) else ""
                if _is_byte_token(v):
                    codes.append(v.upper())
                elif v == "":
                    continue
                else:
                    desc_start = ci
                    non_byte_seen = True
                    break
            if not codes:
                continue
            if not non_byte_seen:
                desc_start = 4
            if any(c in ("XX", "YY", "ZZ") for c in codes):
                continue
            desc_parts: list[str] = []
            if desc_start == 3 and len(row) > 3:
                if row[3].strip():
                    desc_parts.append(row[3].strip())
            for ci in range(max(desc_start, 4), len(row)):
                if row[ci].strip():
                    desc_parts.append(row[ci].strip())
            desc = " ".join(desc_parts).strip()
            text = f"{label_cell}: {desc}" if label_cell and desc else (label_cell or desc)
            if not text or len(text) <= 1:
                continue
            if not re.search(r"[A-Za-z]{3,}", text):
                continue
            base_ident = f"{key}_{'_'.join(codes)}".upper()
            ident = base_ident
            if ident in used_identifiers:
                ident = f"{base_ident}_R{row_idx:03d}"
            if ident in used_identifiers:
                raise AssertionError(f"ZE40 ODS duplicate did identifier {ident}")
            used_identifiers.add(ident)
            raw_row = [x for x in row if x.strip()]
            _add(
                batch,
                "dids_pids",
                {
                    "kind": "wp23_renault_ze40_isotp_field",
                    "identifier": ident,
                    "name": text[:240],
                    "description": text[:1000],
                    "brand": "renault",
                    "scope": f"zoe_ze40_isotp:{key.lower()}",
                    "header": header,
                    "ecu": label,
                    "unit": None,
                    "formula": None,
                    "extra": {
                        "format": "ods_isotp_sheet_row",
                        "file": rel,
                        "sheet": sheet_name,
                        "sheet_key": key,
                        "row_index": row_idx,
                        "request_bytes": codes,
                        "request_can_id": req,
                        "response_can_id": resp,
                        "header": header,
                        "raw_row_cells": raw_row[:30],
                        "aliases": ["zoe", "fluence"],
                    },
                },
                source=rel,
                license=LIC_GPL3,
            )
            emitted += 1
            did_count += 1
        if emitted == 0:
            raise AssertionError(f"ZE40 ODS sheet {sheet_name!r} produced 0 dids_pids rows")
        per_sheet[key] = {
            "sheet": sheet_name,
            "rows": len(rows),
            "request_can_id": req,
            "response_can_id": resp,
            "dids_rows": emitted,
        }
    _register(
        batch,
        rel,
        kind="wp23_renault_ze40_ods",
        title="CANBUS Fluence ZE40.ods",
        license=LIC_GPL3,
        records=76 + 27 + did_count,
        notes=(
            f"15 sheets / 908 raw row elements (std-lib ODS XML parser); "
            f"Free Frames={len(free_frames)} CAN IDs, Battery={len(battery_rows)} CAN IDs, "
            f"13 ISO-TP sheets={did_count} dids_pids metadata rows"
        ),
    )
    batch.stats["ze40_ods"] = {
        "sheets": len(sheets),
        "raw_row_elements": total_rows,
        "sheet_names": names,
        "free_frames": len(free_frames),
        "battery_frames": len(battery_rows),
        "isotp_sheets": len(iso_specs),
        "isotp_dids_rows": did_count,
        "per_sheet": per_sheet,
    }


def _parse_ms_interval(value: str) -> str | None:
    m = re.search(r"(\d+)\s*ms", value.strip().lower())
    return m.group(1) if m else None


def _ingest_renault_ze50_xlsx(batch: NormalizedBatch, root: Path) -> None:
    base = root / REN_REL / "Renault-Zoe-PH2-ZE50-Canbus-LBC"
    frames_path = base / "Can_frames.xlsx"
    rel_frames = _rel(root, frames_path)
    sheets = _read_xlsx(frames_path)
    if [name for name, _ in sheets] != ["CAN0", "CAN1"]:
        raise AssertionError(f"Can_frames.xlsx expected sheets CAN0/CAN1, got {[n for n, _ in sheets]}")
    if [len(rows) for _, rows in sheets] != [77, 77]:
        raise AssertionError(
            f"Can_frames.xlsx expected 77+77=154 row elements, got {[len(rows) for _, rows in sheets]}"
        )
    total_can_rows = 0
    per_sheet: dict[str, int] = {}
    for sheet_name, rows in sheets:
        if not rows:
            raise AssertionError(f"Can_frames.xlsx sheet {sheet_name} empty")
        _, header_cells = rows[0]
        headers = _cells_list(header_cells)
        headers = [h.strip() for h in headers]
        scope = f"zoe_ph2_ze50_{sheet_name.lower()}"
        emitted = 0
        for row_no, cells in rows[1:]:
            row = _cells_list(cells)
            if not row or not row[0].strip():
                continue
            raw_id = row[0].strip()
            if not re.fullmatch(r"0x[0-9A-Fa-f]+", raw_id):
                continue
            val = int(raw_id, 16)
            values = []
            for ci in sorted(cells):
                if str(cells[ci]).strip():
                    label = headers[ci] if ci < len(headers) and headers[ci] else f"col{ci}"
                    values.append({"column": ci, "header": label, "value": str(cells[ci]).strip()})
            lookup: dict[str, str] = {}
            segments: dict[str, str] = {}
            comment = ""
            comment2 = ""
            for item in values:
                h = item["header"]
                if h == "Comment" and not comment:
                    comment = item["value"]
                elif h == "Comment" and comment:
                    comment2 = item["value"]
                elif h == "Comment 2":
                    comment2 = item["value"]
                if h.startswith("Segment_"):
                    segments[h] = item["value"]
                lookup.setdefault(h, item["value"])
            interval_raw = lookup.get("Interval", "")
            sender = lookup.get("Sender", "")
            seen = lookup.get("Seen on Bus", "")
            processed = lookup.get("Processed by LBC", "")
            name = comment or comment2 or f"CAN frame 0x{val:X}"
            content_bits = [f"{k}={v}" for k, v in segments.items() if v]
            if comment:
                content_bits.insert(0, comment)
            elif comment2:
                content_bits.insert(0, comment2)
            if not content_bits:
                content_bits = [
                    f"Frame {raw_id} on {sheet_name}; interval={interval_raw or 'n/a'}; "
                    f"sender={sender or 'n/a'}; seen={seen or 'n/a'}; processed={processed or 'n/a'}"
                ]
            _add(
                batch,
                "can_messages",
                {
                    "kind": "wp23_renault_ze50_can_frame",
                    "identifier": _hex_id_identifier(val),
                    "name": name[:240],
                    "bus": f"{sheet_name} (Zoe ZE50 HEV-CAN)",
                    "period_ms": _parse_ms_interval(interval_raw),
                    "content": "; ".join(content_bits)[:4000],
                    "fields_json": {
                        "sheet": sheet_name,
                        "headers": headers,
                        "values": values,
                        "segments": segments,
                        "comment": comment,
                        "comment2": comment2,
                    },
                    "brand": "renault",
                    "vehicle": "Renault Zoe Ph2 ZE50 (LBC)",
                    "scope": scope,
                    "extra": {
                        "format": "xlsx_can_frames_row",
                        "file": rel_frames,
                        "sheet": sheet_name,
                        "row_number": row_no,
                        "frame_id_raw": raw_id,
                        "frame_id_decimal": lookup.get("Frame ID Decimal", ""),
                        "interval_raw": interval_raw,
                        "sender": sender,
                        "seen_on_bus": seen,
                        "processed_by_lbc": processed,
                        "comment": comment,
                        "comment2": comment2,
                    },
                },
                source=rel_frames,
                license=LIC_UNLICENSED,
            )
            emitted += 1
        if emitted != 76:
            raise AssertionError(
                f"Can_frames.xlsx sheet {sheet_name}: expected 76 CAN rows, got {emitted}"
            )
        per_sheet[sheet_name] = emitted
        total_can_rows += emitted
    _register(
        batch,
        rel_frames,
        kind="wp23_renault_ze50_can_frames_xlsx",
        title="Can_frames.xlsx",
        license=LIC_UNLICENSED,
        records=total_can_rows,
        notes="2 sheets CAN0/CAN1, 77+77=154 sheet row elements (2 headers + 152 CAN-ID rows)",
    )

    modes_path = base / "BMS Modes.xlsx"
    rel_modes = _rel(root, modes_path)
    mode_sheets = _read_xlsx(modes_path)
    if len(mode_sheets) != 1 or len(mode_sheets[0][1]) != 11:
        raise AssertionError(
            f"BMS Modes.xlsx expected 1 sheet with 11 row elements, got "
            f"{[(n, len(r)) for n, r in mode_sheets]}"
        )
    mode_rows = mode_sheets[0][1]
    mode_count = 0
    seen_modes: set[str] = set()
    for row_no, cells in mode_rows[1:]:
        row = _cells_list(cells)
        row += [""] * (4 - len(row))
        primary = row[0].strip()
        if not primary:
            continue
        if not re.fullmatch(r"\d+", primary):
            continue
        external = row[1].strip()
        charging = row[2].strip()
        mode_name = row[3].strip() or f"Mode {primary}"
        ident = f"BMS_MODE_{int(primary):02d}"
        if ident in seen_modes:
            raise AssertionError(f"BMS Modes.xlsx duplicate primary mode {primary}")
        seen_modes.add(ident)
        desc = (
            f"Internal BMS mode {primary}"
            + (f" -> external mode {external}" if external else " (no external mode listed)")
            + (f"; charging type {charging}" if charging else "")
            + f"; name: {mode_name}"
        )
        _add(
            batch,
            "dids_pids",
            {
                "kind": "wp23_renault_ze50_bms_mode",
                "identifier": ident,
                "name": f"BMS mode {primary}: {mode_name}"[:240],
                "description": desc,
                "brand": "renault",
                "scope": "zoe_ph2_ze50_bms_modes",
                "ecu": "LBC",
                "header": None,
                "unit": None,
                "formula": None,
                "extra": {
                    "format": "xlsx_bms_modes_row",
                    "file": rel_modes,
                    "sheet": mode_sheets[0][0],
                    "row_number": row_no,
                    "primary_mode": primary,
                    "external_mode": external or None,
                    "charging_type": charging or None,
                    "mode_name": mode_name,
                    "vehicle": "Renault Zoe Ph2 ZE50",
                },
            },
            source=rel_modes,
            license=LIC_UNLICENSED,
        )
        mode_count += 1
    if mode_count != 10:
        raise AssertionError(f"BMS Modes.xlsx expected 10 data mode rows, got {mode_count}")
    _register(
        batch,
        rel_modes,
        kind="wp23_renault_ze50_bms_modes_xlsx",
        title="BMS Modes.xlsx",
        license=LIC_UNLICENSED,
        records=mode_count,
        notes="1 sheet, 11 row elements (header + 10 BMS mode rows)",
    )
    batch.stats["ze50_xlsx"] = {
        "can_frames_sheets": {n: len(r) for n, r in sheets},
        "can_frames_sheet_rows_total": 154,
        "can_frames_emitted": total_can_rows,
        "can_frames_per_sheet": per_sheet,
        "bms_modes_sheet_rows": 11,
        "bms_modes_emitted": mode_count,
    }


def _ingest_renault_captur_dtcs(batch: NormalizedBatch, root: Path) -> None:
    path = root / REN_REL / "renault-etech-1.2kwh-pack" / "data" / "captur_bms_dtcs.csv"
    rel = _rel(root, path)
    text = _read_text(path)
    reader = csv.DictReader(io.StringIO(text))
    rows = list(reader)
    if len(rows) != 51:
        raise AssertionError(f"captur_bms_dtcs.csv expected 51 DTC rows, got {len(rows)}")
    codes: set[str] = set()
    for row in rows:
        hex_code = (row.get("DTC hex (3 bytes)") or "").strip().upper()
        code = (row.get("SAE style") or "").strip().upper()
        if not re.fullmatch(r"[0-9A-F]{6}", hex_code) or not re.fullmatch(r"[PCBU][0-9A-F]{4}-[0-9A-F]{2}", code):
            raise AssertionError(f"captur_bms_dtcs.csv malformed row: {hex_code!r}/{code!r}")
        if code in codes:
            raise AssertionError(f"captur_bms_dtcs.csv duplicate DTC code {code}")
        codes.add(code)
        component = (row.get("Component (CanZE LBC list)") or "").strip()
        ftb = (row.get("Failure type (FTB)") or "").strip()
        status_before = (row.get("Status earlier (before interlock jumper fitted)") or "").strip()
        status_now = (row.get("Status now (latest read)") or "").strip()
        _add(
            batch,
            "dtcs",
            {
                "code": code,
                "brand": "renault",
                "scope": "captur_bms_etech_1_2kwh",
                "title": f"{component}: {ftb}"[:240],
                "description": f"Renault E-Tech 1.2 kWh Captur BMS: {component} — {ftb}",
                "system": "BMS",
                "category": "Hybrid/EV battery",
                "severity": None,
                "aliases": ["dacia"],
                "related_codes": [],
                "extra": {
                    "format": "csv_renault_captur_bms_dtc",
                    "file": rel,
                    "dtc_hex_3bytes": hex_code,
                    "component_canze_lbc": component,
                    "failure_type_ftb": ftb,
                    "status_before_interlock_jumper": status_before,
                    "status_now_latest_read": status_now,
                    "vehicle": "Renault Captur / Clio / Arkana E-Tech (Dacia Jogger/Duster hybrid pack family)",
                    "aliases": ["dacia"],
                },
            },
            source=rel,
            license=LIC_GPL3,
        )
    _register(
        batch,
        rel,
        kind="wp23_renault_captur_bms_dtcs",
        title="captur_bms_dtcs.csv",
        license=LIC_GPL3,
        records=len(rows),
        notes="51 3-byte hex DTCs converted to SAE style P1Bxx-xx / U3D0x-xx with FTB descriptions",
    )
    batch.stats["captur_bms_dtcs"] = {"rows": len(rows), "first": "P1B00-16", "last": "U3D01-51"}


def _ingest_renault_twizy(batch: NormalizedBatch, root: Path) -> None:
    path = root / REN_REL / "twizy-dbc-for-torque-pro" / "Twizy CANBUS Objektverzeichnis - Objekte.csv"
    rel = _rel(root, path)
    text = _read_text(path)
    all_rows = list(csv.reader(io.StringIO(text)))
    if len(all_rows) != 72:
        raise AssertionError(f"Twizy CSV expected 72 parsed CSV records (header+71), got {len(all_rows)}")
    header = all_rows[0]
    if header[:4] != ["ID", "Periode", "Drv/Chg", "Quelle"]:
        raise AssertionError(f"Twizy CSV unexpected header: {header!r}")
    objects_by_id: dict[int, dict[str, Any]] = {}
    row_count = 0
    for csv_idx, row in enumerate(all_rows[1:], start=2):
        if not any(c.strip() for c in row):
            continue
        if len(row) < 10:
            row = row + [""] * (10 - len(row))
        id_raw = row[0].strip()
        if not re.fullmatch(r"[0-9A-Fa-f]{1,4}", id_raw):
            raise AssertionError(f"Twizy CSV row {csv_idx} bad ID {id_raw!r}")
        fid = int(id_raw, 16)
        entry = {
            "csv_row": csv_idx,
            "id_hex": id_raw.upper(),
            "period": row[1].strip(),
            "drv_chg": row[2].strip(),
            "quelle": row[3].strip(),
            "objektname": row[4].strip(),
            "laenge": row[5].strip(),
            "bytes": row[6].strip(),
            "bedeutung": row[7].strip(),
            "werte": row[8].strip(),
            "bestaetigt": row[9].strip(),
        }
        bucket = objects_by_id.setdefault(fid, {"id_hex": id_raw.upper(), "objects": []})
        bucket["objects"].append(entry)
        row_count += 1
    if row_count != 71 or len(objects_by_id) != 26:
        raise AssertionError(
            f"Twizy CSV expected 71 object rows / 26 CAN IDs, got {row_count}/{len(objects_by_id)}"
        )
    for fid, bucket in sorted(objects_by_id.items()):
        objs = bucket["objects"]
        first_name = next((o["objektname"] for o in objs if o["objektname"]), "")
        ids_summary = "; ".join(
            f"{o['objektname'] or '?'} [{o['bytes'] or '-'}] {o['bedeutung'][:120]}".strip()
            for o in objs
        )
        _add(
            batch,
            "can_messages",
            {
                "kind": "wp23_renault_twizy_can_frame",
                "identifier": _hex_id_identifier(fid),
                "name": (first_name or f"Twizy CAN frame 0x{fid:X}")[:240],
                "bus": "Renault Twizy CAN",
                "content": ids_summary[:6000],
                "fields_json": {
                    "objects": objs,
                    "object_count": len(objs),
                },
                "brand": "renault",
                "vehicle": "Renault Twizy",
                "scope": "twizy_can_objects",
                "extra": {
                    "format": "csv_twizy_objekte",
                    "file": rel,
                    "id_hex": bucket["id_hex"],
                    "object_count": len(objs),
                    "csv_parsed_records": len(all_rows),
                    "csv_object_rows": row_count,
                    "physical_lines_note": "81 newline count in shell is inflated by embedded newlines in quoted CSV cells",
                    "confirmed_count": sum(1 for o in objs if o["bestaetigt"].strip().lower() == "x"),
                },
            },
            source=rel,
            license=LIC_UNLICENSED,
        )
    _register(
        batch,
        rel,
        kind="wp23_renault_twizy_objects_csv",
        title=path.name,
        license=LIC_UNLICENSED,
        records=row_count,
        notes="72 parsed CSV records (header+71 objects) aggregated into 26 CAN IDs; no LICENSE file in repo",
    )
    batch.stats["twizy_csv"] = {
        "csv_records": len(all_rows),
        "object_rows": row_count,
        "unique_can_ids": len(objects_by_id),
        "physical_lines": len(text.splitlines()),
    }


def _ingest_canze_spring_fields(batch: NormalizedBatch, root: Path) -> None:
    base = root / "renault" / "canze-plus" / "app" / "src" / "main" / "assets" / "Spring"
    files = sorted(base.glob("*_Fields.csv"))
    if len(files) != 19:
        raise AssertionError(f"CanZE Spring expected 19 *_Fields.csv files, got {len(files)}")
    total_parsed = 0
    total_raw = 0
    per_file: dict[str, dict[str, int]] = {}
    for path in files:
        rel = _rel(root, path)
        text = _read_text(path)
        fname = path.name
        stem = fname[: -len("_Fields.csv")]
        section = stem or "base"
        parsed = 0
        skipped = 0
        non_comment_lines = 0
        for line_no, raw_line in enumerate(text.splitlines(), 1):
            line = raw_line.lstrip("\ufeff")
            if not line.strip() or line.lstrip().startswith("#"):
                continue
            non_comment_lines += 1
            try:
                fields = next(csv.reader([line]))
            except Exception:
                skipped += 1
                continue
            if (
                len(fields) < 11
                or not _is_hex_text(fields[1])
                or not re.fullmatch(r"-?\d+", fields[2].strip())
                or not re.fullmatch(r"-?\d+", fields[3].strip())
                or not fields[8].strip()
                or not fields[9].strip()
                or not _is_hex_text(fields[10])
            ):
                skipped += 1
                continue
            sid = fields[0].strip()
            frame_id = fields[1].strip().upper()
            start_bit = int(fields[2].strip())
            end_bit = int(fields[3].strip())
            resolution = fields[4].strip()
            offset = fields[5].strip()
            decimals = fields[6].strip()
            unit = fields[7].strip()
            request_id = fields[8].strip().upper()
            response_id = fields[9].strip().upper()
            options = fields[10].strip().lower()
            name = fields[11].strip() if len(fields) > 11 and fields[11].strip() else ""
            list_values = fields[12].strip() if len(fields) > 12 else ""
            if not name:
                name = f"{section} field {frame_id}.{sid or start_bit}"
            did = None
            if (
                len(request_id) == 6
                and len(response_id) == 6
                and re.fullmatch(r"[0-9A-F]{6}", request_id)
                and re.fullmatch(r"[0-9A-F]{6}", response_id)
                and request_id[:2] == "22"
                and response_id[:2] == "62"
                and request_id[2:] == response_id[2:]
            ):
                did = request_id[2:]
            ident = f"{section.upper()}:{sid.upper() or frame_id}_{start_bit}_{end_bit}_{line_no:04d}"
            _add(
                batch,
                "dids_pids",
                {
                    "kind": "spring_field",
                    "identifier": ident,
                    "name": name[:240],
                    "description": (
                        f"{section} spring field {frame_id}.{sid or start_bit}-{start_bit}:{end_bit}"
                        + (f" unit={unit}" if unit else "")
                        + (f" values={list_values}" if list_values else "")
                    )[:1000],
                    "brand": "dacia",
                    "scope": f"canze_spring:{section}",
                    "header": f"{request_id} -> {response_id}",
                    "ecu": section,
                    "unit": unit or None,
                    "formula": f"res={resolution}; offset={offset}; decimals={decimals}",
                    "extra": {
                        "format": "canze_spring_field_csv",
                        "file": rel,
                        "file_name": fname,
                        "section": section,
                        "row_index": line_no,
                        "field_id": sid,
                        "frame_id": frame_id,
                        "start_bit": start_bit,
                        "end_bit": end_bit,
                        "resolution": resolution,
                        "offset": offset,
                        "decimals": decimals,
                        "unit": unit,
                        "request_id": request_id,
                        "response_id": response_id,
                        "options": options,
                        "did": did,
                        "list_values": list_values,
                        "name": name,
                        "decoding_note": "CanZE Fields columns: resolution/offset/decimals; header notes offset applied BEFORE resolution multiplication",
                        "source_row": line,
                    },
                },
                source=rel,
                license=LIC_CANZE,
            )
            parsed += 1
        total_parsed += parsed
        total_raw += non_comment_lines
        per_file[fname] = {
            "raw_noncomment_rows": non_comment_lines,
            "parsed_rows": parsed,
            "skipped_rows": skipped,
        }
        _register(
            batch,
            rel,
            kind="canze_spring_fields_csv",
            title=fname,
            license=LIC_CANZE,
            records=parsed,
            notes=f"CanZE Spring Fields CSV: parsed={parsed} skipped={skipped} noncomment={non_comment_lines}",
        )
    if total_parsed <= 15000:
        raise AssertionError(f"CanZE Spring fields expected >15000 rows, got {total_parsed}")
    batch.stats["canze_spring_fields"] = {
        "files": len(files),
        "parsed_rows": total_parsed,
        "raw_noncomment_rows": total_raw,
        "per_file": per_file,
    }


def _ingest_dalathegreat_renault_batteries(batch: NormalizedBatch, root: Path) -> None:
    base = root / REN_REL / "dalathegreat-renault-batteries"
    specs = (
        ("RENAULT-KANGOO-BATTERY.cpp", "renault_kangoo_battery_cpp", "Renault Kangoo battery", 5),
        ("RENAULT-ZOE-GEN1-BATTERY.cpp", "renault_zoe_gen1_battery_cpp", "Renault Zoe Gen1 battery", 7),
        ("RENAULT-ZOE-GEN2-BATTERY.cpp", "renault_zoe_gen2_battery_cpp", "Renault Zoe Gen2 battery", 33),
    )
    total = 0
    for fname, scope, vehicle, expected in specs:
        path = base / fname
        rel = _rel(root, path)
        text = _read_text(path)
        cases: dict[int, dict[str, Any]] = {}
        for line_no, raw_line in enumerate(text.splitlines(), 1):
            line = raw_line.rstrip("\r")
            m = re.match(r"^\s*case\s+0x([0-9A-Fa-f]+)\s*:\s*(?://\s*(.*))?$", line)
            if not m:
                continue
            val = int(m.group(1), 16)
            if val in cases:
                continue
            cases[val] = {
                "line": line_no,
                "comment": (m.group(2) or "").strip(),
                "raw_line": line.strip(),
            }
        if len(cases) != expected:
            raise AssertionError(f"{fname}: expected {expected} CAN case IDs, got {len(cases)}")
        for val, info in sorted(cases.items()):
            _add(
                batch,
                "can_messages",
                {
                    "kind": "wp23_renault_battery_can_id",
                    "identifier": _hex_id_identifier(val),
                    "name": (info["comment"] or f"Battery CAN handler 0x{val:X}")[:240],
                    "bus": "Battery CAN",
                    "content": info["raw_line"],
                    "fields_json": {
                        "line": info["line"],
                        "comment": info["comment"],
                        "case_hex": f"0x{val:X}",
                    },
                    "brand": "renault",
                    "vehicle": vehicle,
                    "scope": scope,
                    "extra": {
                        "format": "cpp_battery_switch_case",
                        "file": rel,
                        "line": info["line"],
                        "case_hex": f"0x{val:X}",
                        "comment": info["comment"][:500],
                        "platform": vehicle,
                    },
                },
                source=rel,
                license=LIC_GPL3,
            )
        _register(
            batch,
            rel,
            kind="wp23_renault_battery_cpp_cases",
            title=fname,
            license=LIC_GPL3,
            records=len(cases),
            notes=f"dalathegreat battery emulator C++ switch cases: {len(cases)} CAN IDs (GPL-3.0 upstream project; no local LICENSE file in snapshot)",
        )
        total += len(cases)
    batch.stats["dalathegreat_renault_batteries"] = {"files": 3, "can_ids": total}


# ---------------------------------------------------------------------------
# Stellantis PSA
# ---------------------------------------------------------------------------
def _psa_nac_brand(rel_stem: str) -> str:
    up = rel_stem.upper()
    leaf = up.split("/")[-1]
    if leaf.startswith(("CORSA", "MOKKA", "ZAFIRA")):
        return "opel"
    if leaf.startswith("DS"):
        return "ds"
    if leaf.startswith(("C3", "C4", "C5", "BERLINGO")):
        return "citroen"
    if leaf.startswith(("208", "2008", "308", "3008", "508", "5008", "E2008", "PROACE")):
        return "peugeot"
    if leaf.startswith("FIAT"):
        return "fiat"
    return "peugeot"


def _ingest_ludwig_psa_nac_configs(batch: NormalizedBatch, root: Path) -> None:
    base = root / STEL_REL / "ludwig-v-psa-nac-rcc" / "Configs"
    files = sorted(list(base.rglob("*.nac")) + list(base.rglob("*.cmb")))
    if len(files) != 38:
        raise AssertionError(f"ludwig-v-psa-nac-rcc expected 38 .nac/.cmb files, got {len(files)}")
    total_zones = 0
    brand_counts: Counter[str] = Counter()
    file_stats: dict[str, dict[str, Any]] = {}
    for path in files:
        rel = _rel(root, path)
        rel_stem = path.relative_to(base).with_suffix("").as_posix()
        brand = _psa_nac_brand(rel_stem)
        text = _read_text(path)
        pairs: list[tuple[str, str]] = []
        seen_zones: set[str] = set()
        for line_no, raw_line in enumerate(text.splitlines(), 1):
            s = raw_line.strip()
            if not s:
                continue
            if "=" not in s:
                raise AssertionError(f"{rel}:{line_no}: missing '=' in config line {s!r}")
            zone, value = s.split("=", 1)
            zone = zone.strip().upper()
            value = value.strip().upper()
            if not re.fullmatch(r"[0-9A-F]+", zone) or not re.fullmatch(r"[0-9A-F]*", value):
                raise AssertionError(f"{rel}:{line_no}: invalid NAC zone/value {s!r}")
            if zone in seen_zones:
                raise AssertionError(f"{rel}:{line_no}: duplicate zone {zone}")
            seen_zones.add(zone)
            pairs.append((zone, value))
        if not pairs:
            raise AssertionError(f"{rel}: no ZONE=HEX pairs parsed")
        for zone, value in pairs:
            _add(
                batch,
                "proxi_coding",
                {
                    "kind": "psa_nac_zone",
                    "identifier": zone,
                    "brand": brand,
                    "platform": rel_stem,
                    "scope": "psa_nac_rcc_configs",
                    "byte_index": None,
                    "bit_mask": None,
                    "feature": f"NAC/RCC zone {zone}",
                    "values_json": {zone: value},
                    "notes": (
                        f"Raw PSA NAC/RCC configuration zone {zone} from {rel_stem}; "
                        "community vehicle dump, write reference only, not verified on vehicle."
                    ),
                    "aliases": [],
                    "extra": {
                        "format": "psa_nac_zone",
                        "file": rel,
                        "file_name": path.name,
                        "relative_path": path.relative_to(base).as_posix(),
                        "config_type": "cmb" if path.suffix.lower() == ".cmb" else "nac",
                        "zone": zone,
                        "value_hex": value,
                        "value_bytes": len(value) // 2,
                        "model": rel_stem,
                        "brand": brand,
                        "safety_class": "write_ref_only",
                        "source_repo": "ludwig-v-psa-nac-rcc",
                        "config_families": ["NAC", "RCC", "CIROCCO"],
                    },
                },
                source=rel,
                license=LIC_UNLICENSED,
            )
        brand_counts[brand] += len(pairs)
        total_zones += len(pairs)
        file_stats[rel_stem] = {
            "brand": brand,
            "zones": len(pairs),
            "config_type": "cmb" if path.suffix.lower() == ".cmb" else "nac",
        }
        _register(
            batch,
            rel,
            kind="psa_nac_rcc_config",
            title=path.name,
            license=LIC_UNLICENSED,
            records=len(pairs),
            notes=(
                f"PSA NAC/RCC config file ({rel_stem}); {len(pairs)} ZONE=HEX pairs; "
                "no LICENSE file in repo -> unlicensed-public-github; write_ref_only"
            ),
        )
    if total_zones != 1538:
        raise AssertionError(f"ludwig-v-psa-nac-rcc expected 1538 zone pairs, got {total_zones}")
    readme = base.parent / "README.md"
    if readme.is_file():
        _register(
            batch,
            _rel(root, readme),
            kind="reference_doc",
            title="README.md",
            license=LIC_UNLICENSED,
            records=1,
            notes="ludwig-v-psa-nac-rcc README reference (NAC/RCC/CIROCCO config scripts; no LICENSE file)",
        )
    batch.stats["ludwig_psa_nac"] = {
        "config_files": len(files),
        "zone_rows": total_zones,
        "brand_zone_counts": dict(sorted(brand_counts.items())),
        "files": file_stats,
    }


def _ingest_prototux_psa(batch: NormalizedBatch, root: Path) -> None:
    base = root / STEL_REL / "prototux-PSA-CAN-RE-old"
    n1 = _ingest_dbc(
        batch,
        root,
        base / "can_confort.dbc",
        kind="wp23_psa_dbc",
        scope="psa_can_confort",
        brand="peugeot",
        vehicle="PSA AEE2004 (Peugeot/Citroen) CAN-CONF",
        aliases=["citroen", "ds"],
        license_=LIC_LGPL3,
        expected_msgs=66,
        expected_sigs=40,
        bus="CAN-CONF (comfort)",
        source_kind="wp23_psa_can_confort_dbc",
    )
    n2 = _ingest_dbc(
        batch,
        root,
        base / "can_is.dbc",
        kind="wp23_psa_dbc",
        scope="psa_can_is",
        brand="peugeot",
        vehicle="PSA AEE2004 (Peugeot/Citroen) CAN-IS",
        aliases=["citroen", "ds"],
        license_=LIC_LGPL3,
        expected_msgs=8,
        expected_sigs=61,
        bus="CAN-IS (instrument/safety)",
        source_kind="wp23_psa_can_is_dbc",
    )
    _add_reference_doc(
        batch,
        root,
        base / "FRAMES.md",
        identifier="PROTOTUX_PSA_FRAMES_MD",
        title="PSA AEE2004 CAN frames status (prototux PSA-CAN-RE)",
        brand="peugeot",
        scope="psa_aee2004",
        license=LIC_LGPL3,
        aliases=["citroen", "ds"],
        keywords={"reference_doc": True, "peugeot": True, "citroen": True, "psa": True, "can": True},
    )
    _add_reference_doc(
        batch,
        root,
        base / "ECUS.md",
        identifier="PROTOTUX_PSA_ECUS_MD",
        title="PSA AEE2004 ECUs map (prototux PSA-CAN-RE)",
        brand="peugeot",
        scope="psa_aee2004",
        license=LIC_LGPL3,
        aliases=["citroen", "ds"],
        keywords={"reference_doc": True, "peugeot": True, "citroen": True, "psa": True, "ecu": True},
    )
    batch.stats["prototux_psa"] = {
        "can_confort": {"messages": n1, "signals": 40},
        "can_is": {"messages": n2, "signals": 61},
        "total": {"messages": n1 + n2, "signals": 101},
    }


def _ingest_citroen_ami(batch: NormalizedBatch, root: Path) -> None:
    base = root / STEL_REL / "Citroen-Ami-Opel-Rocks-e-OBD"
    # --- DBC (5 BO_ lines: names with ';' are valid Vector DBC message names)
    dbc_n = _ingest_dbc(
        batch,
        root,
        base / "Ami_Rocks-e.dbc",
        kind="wp23_citroen_ami_dbc",
        scope="ami_rocks_e_obd_dbc",
        brand="citroen",
        vehicle="Citroen Ami / Opel Rocks-e",
        aliases=["opel"],
        license_=LIC_UNLICENSED,
        expected_msgs=5,
        expected_sigs=9,
        bus="Ami/Rocks-e CAN",
        source_kind="wp23_citroen_ami_obd_dbc",
    )
    # --- Workbook: 2 sheets, 168 + 19 = 187 XML row elements
    xlsx_path = base / "Ami,Rocks-e Canbus.xlsx"
    rel = _rel(root, xlsx_path)
    sheets = _read_xlsx(xlsx_path)
    if [n for n, _ in sheets] != ["CAN ID", "Datenbeschreibung"]:
        raise AssertionError(f"Ami xlsx expected sheets CAN ID/Datenbeschreibung, got {[n for n, _ in sheets]}")
    if [len(rows) for _, rows in sheets] != [168, 19]:
        raise AssertionError(
            f"Ami xlsx expected 168+19=187 XML rows, got {[len(rows) for _, rows in sheets]}"
        )
    entries_by_id: dict[int, list[dict[str, Any]]] = {}
    valid_id_rows = 0
    malformed_rows: list[tuple[int, str]] = []
    for row_no, cells in sheets[0][1]:
        if 2 not in cells:
            continue
        raw_id = str(cells.get(2, "")).strip()
        if not raw_id:
            continue
        if re.fullmatch(r"0x[0-9A-Fa-f]+", raw_id):
            val = int(raw_id, 16)
            bytes_map = {}
            for bi in range(8):
                v = str(cells.get(4 + bi, "")).strip()
                if v:
                    bytes_map[f"B{bi}"] = v
            entry = {
                "row_number": row_no,
                "canbus": str(cells.get(0, "")).strip(),
                "sender": str(cells.get(1, "")).strip(),
                "id_raw": raw_id,
                "timing": str(cells.get(3, "")).strip(),
                "bytes": bytes_map,
                "daten": str(cells.get(12, "")).strip(),
            }
            entries_by_id.setdefault(val, []).append(entry)
            valid_id_rows += 1
        elif re.search(r"[xX]", raw_id):
            malformed_rows.append((row_no, raw_id))
    if valid_id_rows != 61 or len(entries_by_id) != 59:
        raise AssertionError(
            f"Ami xlsx expected 61 valid CAN-ID rows grouped into 59 frames, got "
            f"{valid_id_rows} rows / {len(entries_by_id)} frames"
        )
    if len(malformed_rows) != 5:
        raise AssertionError(f"Ami xlsx expected 5 malformed ID rows, got {len(malformed_rows)}")
    for row_no, raw_id in malformed_rows:
        batch.add_quarantine(rel, f"CAN ID sheet row {row_no}: malformed CAN ID token {raw_id!r} (not fabricated)")
    desc_by_id: dict[int, list[dict[str, Any]]] = {}
    desc_rows = 0
    for row_no, cells in sheets[1][1]:
        if 1 not in cells:
            continue
        raw_id = str(cells.get(1, "")).strip()
        if not re.fullmatch(r"0x[0-9A-Fa-f]+", raw_id):
            continue
        val = int(raw_id, 16)
        entry = {
            "row_number": row_no,
            "name": str(cells.get(0, "")).strip(),
            "id_raw": raw_id,
            "bytes": str(cells.get(2, "")).strip(),
            "decoding": str(cells.get(3, "")).strip(),
            "notes": str(cells.get(4, "")).strip(),
            "in_dbc": str(cells.get(8, "")).strip(),
        }
        if not any(entry[k] for k in ("name", "bytes", "decoding", "notes")):
            continue
        desc_by_id.setdefault(val, []).append(entry)
        desc_rows += 1
    if desc_rows != 18:
        raise AssertionError(f"Ami xlsx expected 18 Datenbeschreibung rows, got {desc_rows}")
    all_ids = sorted(set(entries_by_id) | set(desc_by_id))
    for val in all_ids:
        entries = entries_by_id.get(val, [])
        descs = desc_by_id.get(val, [])
        buses = sorted({e["canbus"] for e in entries if e["canbus"]})
        first_desc = ""
        for e in entries:
            if e["daten"]:
                first_desc = e["daten"]
                break
        if not first_desc:
            for d in descs:
                if d["name"]:
                    first_desc = d["name"]
                    break
        content_parts = []
        for e in entries:
            btxt = " ".join(f"{k}={v}" for k, v in e["bytes"].items())
            content_parts.append(
                f"[bus {e['canbus'] or '?'}{' sender ' + e['sender'] if e['sender'] else ''}] {btxt}".strip()
            )
        for d in descs:
            content_parts.append(
                f"{d['name']}: bytes {d['bytes']} -> {d['decoding']} {d['notes']}".strip()
            )
        _add(
            batch,
            "can_messages",
            {
                "kind": "wp23_citroen_ami_can_frame",
                "identifier": _hex_id_identifier(val),
                "name": (first_desc or f"Ami/Rocks-e frame 0x{val:X}")[:240],
                "bus": "; ".join(f"OBD CAN {b}" for b in buses) or "Ami/Rocks-e CAN",
                "content": " | ".join(p for p in content_parts if p)[:6000],
                "fields_json": {
                    "sheet_can_id_entries": entries,
                    "sheet_datenbeschreibung": descs,
                },
                "brand": "citroen",
                "vehicle": "Citroen Ami / Opel Rocks-e",
                "scope": "ami_rocks_e_canbus_xlsx",
                "extra": {
                    "format": "xlsx_ami_rocks_e_canbus",
                    "file": rel,
                    "sheet_rows_total": 187,
                    "can_id_rows": valid_id_rows,
                    "unique_frames": len(all_ids),
                    "description_rows": desc_rows,
                    "buses": buses,
                    "entry_count": len(entries),
                    "aliases": ["opel", "rocks-e"],
                },
            },
            source=rel,
            license=LIC_UNLICENSED,
        )
    _register(
        batch,
        rel,
        kind="wp23_citroen_ami_canbus_xlsx",
        title="Ami,Rocks-e Canbus.xlsx",
        license=LIC_UNLICENSED,
        records=len(all_ids),
        notes=(
            f"2 sheets / 187 XML row elements; {valid_id_rows} valid CAN-ID rows -> "
            f"{len(all_ids)} unique frames; {desc_rows} description rows merged; "
            f"{len(malformed_rows)} malformed ID rows quarantined"
        ),
    )
    batch.stats["citroen_ami"] = {
        "dbc_messages": dbc_n,
        "dbc_signals": 9,
        "xlsx_sheet_rows": [len(rows) for _, rows in sheets],
        "xlsx_sheet_rows_total": 187,
        "xlsx_valid_id_rows": valid_id_rows,
        "xlsx_unique_frames": len(all_ids),
        "xlsx_description_rows": desc_rows,
        "xlsx_quarantined_malformed_rows": len(malformed_rows),
    }

    # --- flrahe AMI Display DBC (7 messages, 15 signals) + .sym reference
    fl_base = root / STEL_REL / "flrahe-AMI-Display" / "CAN_information"
    fl_n = _ingest_dbc(
        batch,
        root,
        fl_base / "Ami_Rocks-e.dbc",
        kind="wp23_citroen_ami_dbc",
        scope="ami_rocks_e_flrahe_dbc",
        brand="citroen",
        vehicle="Citroen Ami / Opel Rocks-e",
        aliases=["opel"],
        license_=LIC_MIT,
        expected_msgs=7,
        expected_sigs=14,
        bus="Ami/Rocks-e CAN",
        source_kind="wp23_citroen_ami_flrahe_dbc",
    )
    sym_path = fl_base / "Ami_Rocks-e.sym"
    if sym_path.is_file():
        _register(
            batch,
            _rel(root, sym_path),
            kind="reference_doc",
            title="Ami_Rocks-e.sym",
            license=LIC_MIT,
            records=1,
            notes="CANdb++ symbol definitions companion to flrahe Ami_Rocks-e.dbc (reference only; IDs parsed from DBC)",
        )
    batch.stats["flrahe_ami"] = {"messages": fl_n, "signals": 14}


def _ingest_ecmp_battery(batch: NormalizedBatch, root: Path) -> None:
    path = root / STEL_REL / "dalathegreat-ecmp-battery" / "ECMP-BATTERY.cpp"
    rel = _rel(root, path)
    text = _read_text(path)
    lines = text.splitlines()
    cases: dict[int, dict[str, Any]] = {}
    for line_no, raw_line in enumerate(lines, 1):
        line = raw_line.rstrip("\r")
        m = re.match(r"^\s*case\s+0x([0-9A-Fa-f]+)\s*:\s*(.*)$", line)
        if not m:
            continue
        val = int(m.group(1), 16)
        rest = m.group(2).strip()
        comment = ""
        if "//" in rest:
            comment = rest.split("//", 1)[1].strip()
        if val in cases:
            continue
        is_main_connector_state_case = "content <<" in line and val == 0x01
        cases[val] = {
            "line": line_no,
            "comment": comment,
            "raw_line": line.strip(),
            "is_main_connector_state_case": is_main_connector_state_case,
        }
    if len(cases) != 65:
        raise AssertionError(f"ECMP-BATTERY.cpp expected 65 case 0x.. labels, got {len(cases)}")
    if any(not re.fullmatch(r"[0-9A-F]+", f"{v:X}") for v in cases):
        raise AssertionError("ECMP-BATTERY.cpp invalid case IDs")
    for val, info in sorted(cases.items()):
        _add(
            batch,
            "can_messages",
            {
                "kind": "wp23_stellantis_ecmp_can_id",
                "identifier": _hex_id_identifier(val),
                "name": (info["comment"] or f"e-CMP battery CAN handler 0x{val:X}")[:240],
                "bus": "Stellantis e-CMP battery CAN",
                "content": info["raw_line"][:4000],
                "fields_json": {
                    "line": info["line"],
                    "case_hex": f"0x{val:X}",
                    "comment": info["comment"],
                    "is_main_connector_state_case": info["is_main_connector_state_case"],
                },
                "brand": "peugeot",
                "vehicle": "Stellantis e-CMP battery (Peugeot/Citroen/Opel/DS/Fiat)",
                "scope": "ecmp_battery_cpp",
                "extra": {
                    "format": "cpp_ecmp_switch_case",
                    "file": rel,
                    "line": info["line"],
                    "case_hex": f"0x{val:X}",
                    "comment": info["comment"][:500],
                    "platform": "e-CMP",
                    "brands": ["peugeot", "citroen", "opel", "ds", "fiat"],
                    "aliases": ["citroen", "opel", "ds", "fiat", "stellantis"],
                    "is_main_connector_state_case": info["is_main_connector_state_case"],
                    "review_note": (
                        "0x01 is a Main Connector State UI switch case in show_battery_status(), not a CAN frame ID; "
                        "kept because task metadata counts 65 case 0x.. labels and flagged here"
                        if info["is_main_connector_state_case"]
                        else ""
                    ),
                },
            },
            source=rel,
            license=LIC_GPL3,
        )
    _register(
        batch,
        rel,
        kind="wp23_stellantis_ecmp_battery_cpp",
        title="ECMP-BATTERY.cpp",
        license=LIC_GPL3,
        records=len(cases),
        notes=(
            f"{len(lines)} lines, {len(cases)} 'case 0x..:' switch labels extracted as read-only CAN metadata; "
            "one non-CAN UI switch case (0x01) flagged in extra"
        ),
    )
    batch.stats["ecmp_battery"] = {
        "lines": len(lines),
        "case_ids": len(cases),
        "non_can_ui_case_0x01": any(i["is_main_connector_state_case"] for i in cases.values()),
    }


def _ingest_peugeot_207_dbc(batch: NormalizedBatch, root: Path) -> None:
    path = root / STEL_REL / "ufnalski-peugeot-207-ipc" / "Assets" / "DBC" / "peugeot_207.dbc"
    n = _ingest_dbc(
        batch,
        root,
        path,
        kind="wp23_peugeot_207_dbc",
        scope="peugeot_207_ipc_dbc",
        brand="peugeot",
        vehicle="Peugeot 207 (IPC)",
        aliases=[],
        license_=LIC_MIT,
        expected_msgs=4,
        expected_sigs=6,
        bus="Peugeot 207 CAN",
        source_kind="wp23_peugeot_207_dbc",
    )
    batch.stats["peugeot_207_dbc"] = {"messages": n, "signals": 6}


def _ingest_autowp_psa(batch: NormalizedBatch, root: Path) -> None:
    base = root / STEL_REL / "autowp-psa-can" / "messages"
    files = sorted(base.glob("*.txt"))
    if len(files) != 2:
        raise AssertionError(f"autowp-psa-can expected 2 message docs, got {len(files)}")
    for path in files:
        rel = _rel(root, path)
        text = _read_text(path)
        lines = [ln.rstrip("\r") for ln in text.splitlines()]
        m = re.search(r"^\s*ID:\s*([0-9A-Fa-f]+)\s*$", text, re.M)
        if not m:
            raise AssertionError(f"{rel}: missing ID header")
        val = int(m.group(1), 16)
        fields: dict[str, str] = {}
        for key in ("Source", "Dest", "Network"):
            km = re.search(rf"^\s*{key}:\s*(.*)$", text, re.M)
            if km:
                fields[key.lower()] = km.group(1).strip()
        body_lines = [ln for ln in lines if ln.strip() and not re.match(r"^\s*(ID|Source|Dest|Network):", ln)]
        description = body_lines[0].strip() if body_lines else ""
        _add(
            batch,
            "can_messages",
            {
                "kind": "wp23_psa_autowp_can_message",
                "identifier": _hex_id_identifier(val),
                "name": (description or f"PSA CAN message {m.group(1)}")[:240],
                "bus": fields.get("network") or "PSA CAN",
                "content": text.strip()[:6000],
                "fields_json": {
                    "id_raw": m.group(1),
                    "source": fields.get("source", ""),
                    "dest": fields.get("dest", ""),
                    "network": fields.get("network", ""),
                    "description": description,
                    "body_lines": body_lines,
                },
                "brand": "peugeot",
                "vehicle": "Peugeot 407 (2006) / Citroen C4 (2012) PSA CAN",
                "scope": "autowp_psa_can",
                "extra": {
                    "format": "autowp_text_message_doc",
                    "file": rel,
                    "id_raw": m.group(1),
                    "source_ecu": fields.get("source", ""),
                    "dest_ecu": fields.get("dest", ""),
                    "network": fields.get("network", ""),
                    "aliases": ["citroen", "ds"],
                },
            },
            source=rel,
            license=LIC_LGPL3,
        )
        _register(
            batch,
            rel,
            kind="wp23_psa_autowp_can_message",
            title=path.name,
            license=LIC_LGPL3,
            records=1,
            notes="autowp PSA CAN message description (read-only reference; optional corpus)",
        )
    batch.stats["autowp_psa_can"] = {"messages": len(files)}


# ---------------------------------------------------------------------------
# Entry point
# ---------------------------------------------------------------------------
def ingest(data_root: Path | str | None = None) -> NormalizedBatch:
    """Ingest WP23 branch-4 Opel/Renault/PSA local corpora."""
    root = resolve_data_root(data_root)
    batch = NormalizedBatch(MODULE)

    # GM / Opel
    _ingest_ampera_battery(batch, root)
    _ingest_ampera_charger(batch, root)
    _ingest_openhaldex(batch, root)
    _ingest_gmlan_karlyamashita(batch, root)
    _ingest_corsa_d_stereo(batch, root)
    _ingest_insignia_climatronic(batch, root)

    # Renault / Dacia
    _ingest_movano_pdf(batch, root)
    _ingest_renault_ze40_dbc(batch, root)
    _ingest_renault_ze40_ods(batch, root)
    _ingest_renault_ze50_xlsx(batch, root)
    _ingest_renault_captur_dtcs(batch, root)
    _ingest_renault_twizy(batch, root)
    _ingest_canze_spring_fields(batch, root)
    _ingest_dalathegreat_renault_batteries(batch, root)

    # Stellantis PSA
    _ingest_ludwig_psa_nac_configs(batch, root)
    _ingest_prototux_psa(batch, root)
    _ingest_citroen_ami(batch, root)
    _ingest_ecmp_battery(batch, root)
    _ingest_peugeot_207_dbc(batch, root)
    _ingest_autowp_psa(batch, root)

    batch.stats["expected_rows"] = dict(sorted(batch.counts().items()))
    return batch


# ---------------------------------------------------------------------------
# Selftest checks
# ---------------------------------------------------------------------------
def _by_kind(batch: NormalizedBatch, table: str, kind: str) -> list[dict[str, Any]]:
    return [r for r in batch.rows[table] if r.get("kind") == kind]


def _jx(row: dict[str, Any], field: str = "extra") -> Any:
    v = row.get(field)
    if isinstance(v, str):
        return json.loads(v)
    return v


def _index(rows: list[dict[str, Any]], ident: str) -> dict[str, Any]:
    for r in rows:
        if r.get("identifier") == ident:
            return r
    raise AssertionError(f"missing identifier {ident!r}")


def _selftest_checks(batch: NormalizedBatch, data_root: Path) -> None:
    dids = batch.rows["dids_pids"]
    can = batch.rows["can_messages"]
    proxi = batch.rows["proxi_coding"]
    dtcs = batch.rows["dtcs"]
    manuals = batch.rows["manuals"]

    # --- global provenance / key uniqueness / required fields ------------
    assert batch.sources, "no sources registered"
    for rel, src in batch.sources.items():
        assert rel.startswith("data/"), f"source not under data/: {rel}"
        assert (data_root / rel[len("data/"):]).exists(), f"registered source missing on disk: {rel}"
        assert src.get("license"), f"source missing license: {rel}"
        assert src.get("confidence") in ALLOWED_CONFIDENCE, f"bad source conf: {rel}"
        assert int(src.get("records") or 0) >= 0

    key_fields = {
        "dtcs": ("code", "brand", "scope"),
        "dids_pids": ("kind", "identifier", "brand", "scope"),
        "proxi_coding": ("kind", "identifier", "platform", "scope"),
        "can_messages": ("kind", "identifier", "scope"),
        "manuals": ("kind", "identifier"),
    }
    required = {
        "dtcs": ("code", "brand", "scope", "title", "description"),
        "dids_pids": ("kind", "identifier", "brand", "scope", "name"),
        "proxi_coding": ("kind", "identifier", "brand", "platform", "scope", "feature", "notes"),
        "can_messages": ("kind", "identifier", "brand", "scope", "name", "bus", "content"),
        "manuals": ("kind", "identifier", "title", "path", "brand", "scope"),
    }
    for table, rows in (
        ("dtcs", dtcs),
        ("dids_pids", dids),
        ("proxi_coding", proxi),
        ("can_messages", can),
        ("manuals", manuals),
    ):
        seen_keys = set()
        for r in rows:
            assert r.get("source", "").startswith("data/"), f"{table} bad source: {r.get('source')}"
            assert r["source"] in batch.sources, f"{table} unregistered source: {r['source']}"
            assert r.get("license"), f"{table} missing license"
            assert r.get("confidence") in ALLOWED_CONFIDENCE, f"{table} bad confidence"
            if r.get("kind") == "wp23_renault_oem_manual_pdf":
                assert r.get("confidence") == CONF_OEM, "OEM PDF must keep oem_manual confidence"
            else:
                assert r.get("confidence") == CONF, f"{table} row confidence != imported_unverified: {r.get('identifier')}"
            assert r.get("vehicle_verified") == 0, f"{table} vehicle_verified != 0"
            for field in required[table]:
                assert r.get(field) not in (None, ""), f"{table} empty {field}: {r.get('identifier')}"
            extra = _jx(r, "extra")
            assert isinstance(extra, dict) and extra, f"{table} empty extra: {r.get('identifier')}"
            key = tuple(str(r.get(k) or "") for k in key_fields[table])
            assert key not in seen_keys, f"{table} duplicate key {key}"
            seen_keys.add(key)
            if table in ("dids_pids", "proxi_coding", "can_messages", "manuals"):
                ident = str(r.get("identifier") or "")
                assert ident == ident.upper() and ident.strip(), f"{table} identifier not uppercase: {ident!r}"
            if table == "dtcs":
                assert r["code"] == r["code"].upper()

    # --- GM / Opel ---------------------------------------------------------
    ampera = _by_kind(batch, "can_messages", "wp23_opel_ampera_bms_dbc")
    assert len(ampera) == 39, f"Ampera BMS DBC rows={len(ampera)}"
    assert sum(len(_jx(r, "fields_json")["signals"]) for r in ampera) == 112
    assert all(r["brand"] == "opel" and r["scope"] == "ampera_volt_bms" and r["license"] == LIC_MIT for r in ampera)
    assert all("gm" in _jx(r)["aliases"] for r in ampera)
    a460 = _index(ampera, "0X460")
    assert a460["name"] == "Cells_01_to_03" and len(_jx(a460, "fields_json")["signals"]) == 3
    trace = _by_kind(batch, "can_messages", "wp23_opel_ampera_bms_trace_frame")
    assert len(trace) == 3 and {r["identifier"] for r in trace} == {"0X200", "0X300", "0X310"}
    assert batch.stats["ampera_battery"]["csv_lines"] == 25
    assert batch.stats["ampera_battery"]["csv_rows"] == 24

    charger = _by_kind(batch, "can_messages", "wp23_opel_ampera_charger_dbc")
    assert len(charger) == 2
    assert sum(len(_jx(r, "fields_json")["signals"]) for r in charger) == 6
    assert all(r["brand"] == "opel" and "gm" in _jx(r)["aliases"] for r in charger)

    haldex = _by_kind(batch, "can_messages", "wp23_haldex_canid_macro")
    assert len(haldex) == 329, f"OpenHaldex CANID rows={len(haldex)}"
    assert batch.stats["openhaldex_canid"]["define_lines"] == 338
    assert batch.stats["openhaldex_canid"]["non_hex_constants"] == 9
    assert all(r["license"] == LIC_MIT and r["scope"] == "openhaldex_c6_canid" for r in haldex)
    gm_rows = [r for r in haldex if _jx(r)["section"] == "gm_opel"]
    assert len(gm_rows) == 34, f"CANID.h GM/Opel section rows={len(gm_rows)}"
    assert all(r["brand"] == "opel" and "gm" in _jx(r)["aliases"] for r in gm_rows)
    gm_wheels = _index(haldex, "GM_DRIVEN_WHEELS_ID")
    assert _jx(gm_wheels)["frame_id"] == "0XC1" and _jx(gm_wheels)["value_int"] == 0xC1
    motor1 = _index(haldex, "MOTOR1_ID")
    assert motor1["brand"] == "volkswagen" and _jx(motor1)["value_int"] == 0x280
    assert any(k.endswith("Forbes-OpenHaldex-C6/src/CAN/Standalone/GM.cpp") for k in batch.sources)
    assert any(k.endswith("Forbes-OpenHaldex-C6/src/CAN/Haldex.cpp") for k in batch.sources)
    assert any(k.endswith("Forbes-OpenHaldex-C6/src/CAN/Chassis.cpp") for k in batch.sources)

    gmlan = _by_kind(batch, "can_messages", "wp23_opel_gmlan_can_id")
    assert len(gmlan) == 58, f"karlyamashita GMLAN rows={len(gmlan)}"
    assert batch.stats["karlyamashita_gmlan"] == {"headers": 2, "can_ids": 58}
    v2 = [r for r in gmlan if r["scope"] == "gmlan_karlyamashita_v2"]
    assert len(v2) == 7
    assert _index(v2, "10242040")["name"] == "POWER_MODE_ID"
    assert _index(gmlan, "101")["name"] == "USDT_REQ_TO_All_LS_ECUs_ID"

    corsa = _by_kind(batch, "can_messages", "wp23_opel_corsa_d_stereo_frame")
    assert len(corsa) == 4
    assert {r["identifier"] for r in corsa} == {"0X175", "0X235", "0X370", "0X7FF"}
    assert all(r["brand"] == "opel" and "vauxhall" in _jx(r)["aliases"] for r in corsa)
    buttons = _index(corsa, "0X175")
    assert len(_jx(buttons, "fields_json")["button_codes"]) == 9

    insignia = _by_kind(batch, "can_messages", "wp23_opel_insignia_lin_frame")
    assert len(insignia) == 4
    assert {r["identifier"] for r in insignia} == {"0X34", "0X35", "0X36", "0X37"}
    assert all(r["brand"] == "opel" and r["license"] == LIC_MIT for r in insignia)
    assert any(r["identifier"] == "0X37" and "BACKLIGHT" in r["name"] for r in insignia)

    # --- Renault / Dacia ---------------------------------------------------
    pdf_rows = _by_kind(batch, "manuals", "wp23_renault_oem_manual_pdf")
    assert len(pdf_rows) == 1
    pdf = pdf_rows[0]
    assert pdf["brand"] == "renault" and pdf["confidence"] == CONF_OEM
    assert pdf["license"] == LIC_OEM and pdf["chars"] == 0 and pdf["content"] == ""
    assert _jx(pdf)["pages"] == 449 and _jx(pdf)["page_count_verified"] is True
    assert "opel" in _jx(pdf)["aliases"]
    assert len(_jx(pdf)["sha256"]) == 64
    assert batch.stats["movano_pdf"]["pdf_version"] == "1.7"

    ze40_dbc = _by_kind(batch, "can_messages", "wp23_renault_ze40_dbc")
    assert len(ze40_dbc) == 3
    assert sum(len(_jx(r, "fields_json")["signals"]) for r in ze40_dbc) == 9
    assert all(r["brand"] == "renault" and r["license"] == LIC_GPL3 for r in ze40_dbc)
    z155 = _index(ze40_dbc, "0X155")
    assert _index(ze40_dbc, "0X424")["name"] == "x424"
    assert {s["name"] for s in _jx(z155, "fields_json")["signals"]} == {"Max_charge_rate", "Current_sensor", "SoC"}

    ze40_free = _by_kind(batch, "can_messages", "wp23_renault_ze40_free_frame")
    ze40_bat = _by_kind(batch, "can_messages", "wp23_renault_ze40_battery_can")
    ze40_dids = _by_kind(batch, "dids_pids", "wp23_renault_ze40_isotp_field")
    assert len(ze40_free) == 76 and len(ze40_bat) == 27
    assert len(ze40_dids) > 100, f"ZE40 dids rows={len(ze40_dids)}"
    assert batch.stats["ze40_ods"]["sheets"] == 15
    assert batch.stats["ze40_ods"]["raw_row_elements"] == 908
    assert batch.stats["ze40_ods"]["isotp_sheets"] == 13
    assert batch.stats["ze40_ods"]["isotp_dids_rows"] == len(ze40_dids)
    assert all(r["brand"] == "renault" and r["license"] == LIC_GPL3 for r in ze40_free + ze40_bat + ze40_dids)
    assert all(r["scope"].startswith("zoe_ze40_isotp:") for r in ze40_dids)
    assert all(r["header"] and "->" in r["header"] for r in ze40_dids)
    assert any(r["identifier"] == "EVC_22_20_1" for r in ze40_dids)
    f427 = _index(ze40_free, "0X427")
    assert _jx(f427)["section"] == "standard" and "B0" in _jx(f427, "fields_json")["bytes"]
    f121 = _index(ze40_free, "0X121")
    assert _jx(f121)["section"] == "multimedia"
    assert _index(ze40_bat, "0X155")["bus"].startswith("Battery CAN")

    ze50_can = _by_kind(batch, "can_messages", "wp23_renault_ze50_can_frame")
    ze50_modes = _by_kind(batch, "dids_pids", "wp23_renault_ze50_bms_mode")
    assert len(ze50_can) == 152, f"ZE50 can rows={len(ze50_can)}"
    assert len({r["identifier"] for r in ze50_can if r["scope"] == "zoe_ph2_ze50_can0"}) == 76
    assert len({r["identifier"] for r in ze50_can if r["scope"] == "zoe_ph2_ze50_can1"}) == 76
    assert batch.stats["ze50_xlsx"]["can_frames_sheet_rows_total"] == 154
    assert batch.stats["ze50_xlsx"]["bms_modes_sheet_rows"] == 11
    assert len(ze50_modes) == 10
    assert all(r["brand"] == "renault" and r["license"] == LIC_UNLICENSED for r in ze50_can + ze50_modes)
    c0_373 = _index(ze50_can, "0X373")
    assert c0_373["scope"] == "zoe_ph2_ze50_can0" and "Wakeup" in c0_373["content"]
    assert _index(ze50_can, "0X7A0")["scope"] == "zoe_ph2_ze50_can1"
    mode10 = _index(ze50_modes, "BMS_MODE_10")
    assert "Mode 10" in mode10["name"]
    assert _index(ze50_modes, "BMS_MODE_03")["description"].find("Isolated Charge") >= 0

    assert len(dtcs) == 51, f"dtcs rows={len(dtcs)}"
    assert all(d["brand"] == "renault" and d["scope"] == "captur_bms_etech_1_2kwh" for d in dtcs)
    assert all(d["license"] == LIC_GPL3 and "dacia" in _jx(d)["aliases"] for d in dtcs)
    assert all(json.loads(d["aliases"]) == ["dacia"] for d in dtcs)
    cap_first = next(d for d in dtcs if d["code"] == "P1B00-16")
    assert _jx(cap_first)["dtc_hex_3bytes"] == "1B0016"
    assert any(d["code"] == "U3D01-51" for d in dtcs)

    twizy = _by_kind(batch, "can_messages", "wp23_renault_twizy_can_frame")
    assert len(twizy) == 26, f"Twizy frames={len(twizy)}"
    assert batch.stats["twizy_csv"]["object_rows"] == 71
    assert batch.stats["twizy_csv"]["unique_can_ids"] == 26
    assert all(r["brand"] == "renault" and r["vehicle"] == "Renault Twizy" for r in twizy)
    t155 = _index(twizy, "0X155")
    assert len(_jx(t155, "fields_json")["objects"]) >= 4

    spring = [r for r in dids if r.get("kind") == "spring_field"]
    assert len(spring) > 15000, f"Spring fields rows={len(spring)}"
    assert batch.stats["canze_spring_fields"]["parsed_rows"] == len(spring) == 16119
    assert batch.stats["canze_spring_fields"]["files"] == 19
    assert all(r["brand"] == "dacia" and r["license"] == LIC_CANZE for r in spring)
    assert all(r["scope"].startswith("canze_spring:") for r in spring)
    spring_extra = _jx(_index(spring, "BASE:130.44_28_39_0002"))
    assert spring_extra["field_id"] == "130.44" and spring_extra["unit"] == "Nm"
    assert spring_extra["did"] is None
    spring_did = _jx(_index(spring, "BASE:186.16_24_39_0003"))
    assert spring_did["did"] == "2243" and spring_did["unit"] == "N·m"
    assert len([r for r in spring if r["scope"] == "canze_spring:LBC"]) > 2000

    dala_ren = _by_kind(batch, "can_messages", "wp23_renault_battery_can_id")
    assert len(dala_ren) == 45, f"dalathegreat renault battery rows={len(dala_ren)}"
    assert batch.stats["dalathegreat_renault_batteries"]["can_ids"] == 45

    # --- Stellantis PSA ----------------------------------------------------
    nac = _by_kind(batch, "proxi_coding", "psa_nac_zone")
    assert len(nac) == 1538, f"PSA NAC zone rows={len(nac)}"
    assert batch.stats["ludwig_psa_nac"]["config_files"] == 38
    assert len({_jx(r)["file"] for r in nac}) == 38
    assert all(r["license"] == LIC_UNLICENSED and _jx(r)["safety_class"] == "write_ref_only" for r in nac)
    assert all(r["platform"] in _jx(r)["model"] or _jx(r)["model"] == r["platform"] for r in nac)
    nac_corsa = [r for r in nac if r["platform"] == "CORSA-E"]
    assert len(nac_corsa) == 46 and all(r["brand"] == "opel" for r in nac_corsa)
    nac_ds7 = [r for r in nac if r["platform"] == "CIROCCO/DS7"]
    assert len(nac_ds7) == 6 and all(r["brand"] == "ds" for r in nac_ds7)
    nac_208 = [r for r in nac if r["platform"] == "208_I"]
    assert len(nac_208) == 45 and all(r["brand"] == "peugeot" for r in nac_208)
    nac_berlingo = [r for r in nac if r["platform"] == "BERLINGO_K9"]
    assert len(nac_berlingo) == 44 and all(r["brand"] == "citroen" for r in nac_berlingo)
    zone_211d = _index([r for r in nac if r["platform"] == "208_I"], "211D")
    assert _jx(zone_211d)["value_hex"] == "18"

    psa_dbc = _by_kind(batch, "can_messages", "wp23_psa_dbc")
    assert len(psa_dbc) == 74, f"prototux PSA DBC rows={len(psa_dbc)}"
    assert sum(len(_jx(r, "fields_json")["signals"]) for r in psa_dbc) == 101
    conf = [r for r in psa_dbc if r["scope"] == "psa_can_confort"]
    isbus = [r for r in psa_dbc if r["scope"] == "psa_can_is"]
    assert len(conf) == 66 and len(isbus) == 8
    assert all(r["brand"] == "peugeot" and r["license"] == LIC_LGPL3 for r in psa_dbc)
    assert "citroen" in _jx(_index(conf, "0X217"))["aliases"]
    assert batch.stats["prototux_psa"]["total"] == {"messages": 74, "signals": 101}

    ami_dbc = _by_kind(batch, "can_messages", "wp23_citroen_ami_dbc")
    assert len(ami_dbc) == 12, f"Ami DBCs rows={len(ami_dbc)} (5 Citroen-Ami-OBD + 7 flrahe)"
    ami_obd = [r for r in ami_dbc if r["scope"] == "ami_rocks_e_obd_dbc"]
    ami_fl = [r for r in ami_dbc if r["scope"] == "ami_rocks_e_flrahe_dbc"]
    assert len(ami_obd) == 5 and len(ami_fl) == 7
    assert sum(len(_jx(r, "fields_json")["signals"]) for r in ami_obd) == 9
    assert sum(len(_jx(r, "fields_json")["signals"]) for r in ami_fl) == 14
    assert all(r["brand"] == "citroen" and "opel" in _jx(r)["aliases"] for r in ami_dbc)
    assert all(r["license"] == LIC_UNLICENSED for r in ami_obd)
    assert all(r["license"] == LIC_MIT for r in ami_fl)
    assert _index(ami_obd, "0X580")["name"] == "BMS_45V_Batt_V;A;SoC"
    assert _index(ami_obd, "0X594")["name"] == "BMS_45V_Temp"
    assert _index(ami_fl, "0X713")["name"] == "Display"

    ami_xlsx = _by_kind(batch, "can_messages", "wp23_citroen_ami_can_frame")
    assert len(ami_xlsx) == 59, f"Ami xlsx frames={len(ami_xlsx)}"
    assert batch.stats["citroen_ami"]["xlsx_sheet_rows_total"] == 187
    assert batch.stats["citroen_ami"]["xlsx_valid_id_rows"] == 61
    assert batch.stats["citroen_ami"]["xlsx_quarantined_malformed_rows"] == 5
    assert len([q for q in batch.quarantined if q["path"].endswith("Ami,Rocks-e Canbus.xlsx")]) == 5
    f580 = _index(ami_xlsx, "0X580")
    assert len(_jx(f580, "fields_json")["sheet_datenbeschreibung"]) >= 2
    assert "Strom HV Batterie" in f580["content"]
    assert any(k.endswith("flrahe-AMI-Display/CAN_information/Ami_Rocks-e.sym") for k in batch.sources)

    ecmp = _by_kind(batch, "can_messages", "wp23_stellantis_ecmp_can_id")
    assert len(ecmp) == 65, f"ECMP case rows={len(ecmp)}"
    assert all(r["brand"] == "peugeot" and r["license"] == LIC_GPL3 for r in ecmp)
    assert {"citroen", "opel", "ds", "stellantis"}.issubset(set(_jx(_index(ecmp, "0X2D4"))["aliases"]))
    assert _jx(_index(ecmp, "0X6FE"))["case_hex"] == "0x6FE"
    assert _jx(_index(ecmp, "0X1"))["is_main_connector_state_case"] is True
    assert batch.stats["ecmp_battery"]["lines"] == 1621

    p207 = _by_kind(batch, "can_messages", "wp23_peugeot_207_dbc")
    assert len(p207) == 4
    assert sum(len(_jx(r, "fields_json")["signals"]) for r in p207) == 6
    assert all(r["brand"] == "peugeot" and r["license"] == LIC_MIT for r in p207)
    assert _index(p207, "0X217")["name"] == "IPC"
    assert _index(p207, "0XB6")["name"] == "ECU1"

    autowp = _by_kind(batch, "can_messages", "wp23_psa_autowp_can_message")
    assert len(autowp) == 2
    assert {r["identifier"] for r in autowp} == {"0X36", "0X30D"}

    # Reference docs sanity
    ref_docs = _by_kind(batch, "manuals", "reference_doc")
    assert len(ref_docs) == 4
    assert all(r["chars"] == len(r["content"]) and r["chars"] > 0 for r in ref_docs)
    assert all(r["brand"] in {"opel", "peugeot"} for r in ref_docs)

    # Quarantine only the documented malformed Ami workbook rows
    assert len(batch.quarantined) == 5, f"quarantined rows={len(batch.quarantined)}"


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="WP23 branch 4 Opel/Renault/PSA ingestor")
    parser.add_argument("--selftest", action="store_true", help="ingest real local corpora and assert checks")
    parser.add_argument("--json", action="store_true", help="print batch counts/sources/stats as JSON")
    parser.add_argument("--data-root", default=None, help="override data root (non-selftest)")
    args = parser.parse_args(argv)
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
