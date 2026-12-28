#!/usr/bin/env python3
"""WP18-B VAG (Volkswagen Group) ingestor.

Normalizes the local VAG diagnostic corpora under ``data/vag/`` and
``data/global/tumftm-uds-decoder/`` into the shared ``NormalizedBatch``
contract (see ``tools/ingestors/common.py``).

Everything is read-only/offline, stdlib-only, preserves provenance/license
metadata and keeps ``vehicle_verified == 0`` with ``confidence ==
"imported_unverified"`` on every row.  Upstream ``data/`` bytes are never
modified.

CLI::

    python3 tools/ingestors/vag.py --selftest
"""

from __future__ import annotations

import argparse
import csv
import io
import json
import re
import sys
from pathlib import Path
from typing import Any

try:  # package import (tools.ingestors.vag) or direct Scripts-style import
    from .common import (
        ALLOWED_CONFIDENCE,
        DEFAULT_DATA_ROOT,
        NormalizedBatch,
        resolve_data_root,
        selftest_cli,
    )
except ImportError:  # pragma: no cover - direct CLI execution
    sys.path.insert(0, str(Path(__file__).resolve().parent))
    from common import (  # type: ignore
        ALLOWED_CONFIDENCE,
        DEFAULT_DATA_ROOT,
        NormalizedBatch,
        resolve_data_root,
        selftest_cli,
    )

MODULE_NAME = "vag"

# ---------------------------------------------------------------------------
# License metadata (per inspected LICENSE/README files; never empty)
# ---------------------------------------------------------------------------
LIC_VAGDROID = "VAG-COM 311.2 label distribution (vagdroid code MIT)"
LIC_UNSPECIFIED = "unspecified"
LIC_GPL3 = "GPL-3.0"
LIC_CC0 = "CC0-1.0"
LIC_BSD2 = "BSD-2-Clause"
LIC_CC_BY_NC_4 = "CC-BY-NC-4.0"
LIC_MIT = "MIT"

CONF = "imported_unverified"
BRAND = "volkswagen"
BASIC_ALIASES = ("vag", "vw")


# ---------------------------------------------------------------------------
# Small helpers
# ---------------------------------------------------------------------------
def _read_text(path: Path) -> str:
    raw = path.read_bytes()
    for enc in ("utf-8-sig", "cp1252", "latin-1"):
        try:
            return raw.decode(enc)
        except UnicodeDecodeError:
            continue
    return raw.decode("utf-8", errors="replace")


def _rel_key(data_root: Path, path: Path) -> str:
    """Repo-relative ``data/...`` source key for a path under ``data_root``."""
    root = data_root.resolve()
    try:
        rel = path.resolve().relative_to(root)
    except ValueError:
        rel = path.relative_to(data_root)
    return "data/" + rel.as_posix()


def _add_source(
    batch: NormalizedBatch,
    data_root: Path,
    path: Path,
    *,
    kind: str,
    license: str,
    title: str | None = None,
    notes: str | None = None,
    records: int = 0,
    url: str | None = None,
) -> str:
    key = _rel_key(data_root, path)
    batch.add_source(
        key,
        kind=kind,
        title=title or path.name,
        license=license,
        confidence=CONF,
        notes=notes,
        records=records,
        url=url,
    )
    return key


class _IdGen:
    """Deterministic unique identifier helper per (kind) namespace."""

    def __init__(self) -> None:
        self._seen: set[tuple[str, str, str, str]] = set()

    def make(
        self,
        table: str,
        kind: str,
        identifier: str,
        brand: str = BRAND,
        scope: str = "",
        platform: str = "",
    ) -> str:
        base = identifier.strip() or "item"
        if table == "manuals":
            key = (table, kind, base, "")
        elif table == "proxi_coding":
            key = (table, kind, base, platform)
        elif table == "can_messages":
            key = (table, kind, base, scope)
        else:
            key = (table, kind, base, brand)
        if key not in self._seen:
            self._seen.add(key)
            return base
        idx = 2
        while True:
            cand = f"{base}#{idx}"
            if table == "manuals":
                k2 = (table, kind, cand, "")
            elif table == "proxi_coding":
                k2 = (table, kind, cand, platform)
            elif table == "can_messages":
                k2 = (table, kind, cand, scope)
            else:
                k2 = (table, kind, cand, brand)
            if k2 not in self._seen:
                self._seen.add(k2)
                return cand
            idx += 1


def _aliases(*extra: Any) -> list[str]:
    out: list[str] = []
    for item in (*BASIC_ALIASES, *extra):
        if item is None:
            continue
        s = str(item).strip()
        if s and s not in out:
            out.append(s)
    return out


_RANGE_RE = re.compile(
    r"(-?\d+(?:[.,]\d+)?)\s*(?:\.\.\.|\.\.|…|to|bis|–|-)\s*"
    r"(-?\d+(?:[.,]\d+)?)\s*([%°µA-Za-z][A-Za-z0-9°%/._µ-]*)?"
)
_UNIT_RE = re.compile(
    r"(?<![A-Za-z])(RPM|rpm|km/h|°C|°KW|%|mg/Str\.?|mg/H|mg/stk|mbar|hPa|Nm|kW|Hz|bar|Volts?|Amps?|V|A|K|Ohm|Ω)(?![A-Za-z])"
)


def _extract_range(text: str) -> tuple[str | None, str | None, str | None, str | None]:
    """Best-effort extraction of (unit, min, max, formula) from a label description."""
    if not text:
        return None, None, None, None
    m = _RANGE_RE.search(text)
    if m:
        unit = (m.group(3) or "").strip(".,;") or None
        formula = m.group(0).strip()
        return unit, m.group(1), m.group(2), formula
    u = _UNIT_RE.search(text)
    unit = u.group(1) if u else None
    return unit, None, None, None


def _parse_csv_rows(path: Path, delimiter: str = ",") -> list[dict[str, str]]:
    raw = path.read_bytes().decode("utf-8-sig", errors="replace")
    return list(csv.DictReader(io.StringIO(raw), delimiter=delimiter))


# ---------------------------------------------------------------------------
# 1) VCDS .lbl/.LBL label files (521 files)
# ---------------------------------------------------------------------------
_LBL_MEAS_RE = re.compile(r"^(\d{3}),(\d+),(.*)$")
_LBL_CODE_RE = re.compile(r"^(C[0-9A-Za-z]{2}|LC),(.*)$")
_LBL_ADAPT_RE = re.compile(r"^(A\d{2,3}),(\d+),(.*)$")
_LBL_SEC_RE = re.compile(r"^S\d+,")


def _ingest_vcds_labels(
    batch: NormalizedBatch, data_root: Path, ids: _IdGen
) -> dict[str, Any]:
    repos = [
        ("vagdroid", data_root / "vag/vagdroid/labels", LIC_VAGDROID),
        ("gnits-vag-labels", data_root / "vag/gnits-vag-labels", LIC_UNSPECIFIED),
        ("vag-blocks", data_root / "vag/vag-blocks/Labels", LIC_GPL3),
    ]
    totals = {
        "files": 0,
        "measurement": 0,
        "coding": 0,
        "adaptation": 0,
        "redirects": 0,
        "security_access": 0,
    }
    per_repo: dict[str, dict[str, int]] = {}
    for repo, base, lic in repos:
        if not base.is_dir():
            continue
        files = sorted(
            p
            for p in base.rglob("*")
            if p.is_file() and p.suffix.lower() == ".lbl"
        )
        repo_counts = {
            "files": len(files),
            "measurement": 0,
            "coding": 0,
            "adaptation": 0,
            "redirects": 0,
            "security_access": 0,
        }
        for path in files:
            text = _read_text(path)
            src = _rel_key(data_root, path)
            stem = path.stem
            role_names = _aliases(stem, stem.replace("-", " "), "vagdroid" if repo == "vagdroid" else repo)
            file_rows = 0
            for lineno, raw in enumerate(text.splitlines(), 1):
                line = raw.lstrip("\ufeff").strip()
                if not line or line.startswith(";"):
                    continue
                # VCDS ';' starts a comment to end of line.
                content = line.split(";", 1)[0].strip()
                if not content:
                    continue
                upper = content.upper()
                if upper.startswith("REDIRECT,"):
                    repo_counts["redirects"] += 1
                    ident = ids.make(
                        "proxi_coding",
                        "vag_lbl_redirect",
                        f"{stem}:redirect:{lineno}",
                        BRAND,
                        "vag_lbl",
                    )
                    batch.add_row(
                        "proxi_coding",
                        {
                            "kind": "vag_lbl_redirect",
                            "identifier": ident,
                            "brand": BRAND,
                            "platform": "",
                            "scope": "vag_lbl",
                            "byte_index": None,
                            "bit_mask": None,
                            "feature": f"REDIRECT {stem}",
                            "values_json": {"raw_line": content, "target": content.split(",", 1)[1].strip() if "," in content else ""},
                            "notes": content,
                            "aliases": role_names,
                            "extra": {"file": path.name, "repo": repo, "line": lineno, "raw_line": content, "redirect": True},
                        },
                        source=src,
                        license=lic,
                        confidence=CONF,
                    )
                    file_rows += 1
                    continue
                if _LBL_SEC_RE.match(content):
                    repo_counts["security_access"] += 1
                    parts = [x.strip() for x in content.split(",")]
                    ident = ids.make(
                        "seedkey_refs",
                        "vag_lbl_security_access",
                        f"{stem}:S{lineno}",
                        BRAND,
                        "vag_lbl",
                    )
                    batch.add_row(
                        "seedkey_refs",
                        {
                            "kind": "vag_lbl_security_access",
                            "identifier": ident,
                            "name": parts[2] if len(parts) > 2 and parts[2] else f"Security Access {stem} S{lineno}",
                            "provider": "vagdroid",
                            "access_level": parts[0] if parts else None,
                            "seed_length": None,
                            "key_length": None,
                            "brand": BRAND,
                            "scope": "vag_lbl",
                            "keys": json.dumps([content], ensure_ascii=False),
                            "aliases": role_names,
                            "extra": {
                                "format": "vag_lbl_security_access",
                                "file": path.name,
                                "repo": repo,
                                "line": lineno,
                                "raw_line": content,
                                "part_number": stem,
                                "vehicle_verified": False,
                            },
                        },
                        source=src,
                        license=lic,
                        confidence=CONF,
                    )
                    file_rows += 1
                    continue
                m = _LBL_MEAS_RE.match(content)
                if m:
                    block, field_s, rest = m.group(1), m.group(2), m.group(3)
                    field_idx = int(field_s)
                    parts = [p.strip() for p in rest.split(",")]
                    name = parts[0] if parts and parts[0] else f"Block {block} field {field_idx}"
                    desc = ", ".join(p for p in parts[1:] if p) or rest.strip()
                    unit, min_v, max_v, formula = _extract_range(desc)
                    ident = ids.make(
                        "dids_pids",
                        "vag_lbl_measurement",
                        f"{stem}:{block}.{field_idx}",
                        BRAND,
                        "vag_lbl",
                    )
                    batch.add_row(
                        "dids_pids",
                        {
                            "kind": "vag_lbl_measurement",
                            "identifier": ident,
                            "name": name,
                            "description": desc or name,
                            "brand": BRAND,
                            "scope": "vag_lbl",
                            "unit": unit,
                            "formula": formula,
                            "min_value": min_v,
                            "max_value": max_v,
                            "aliases": role_names,
                            "extra": {
                                "block": block,
                                "field_index": field_idx,
                                "part_number": stem,
                                "file": path.name,
                                "repo": repo,
                                "line": lineno,
                                "raw_line": content,
                            },
                        },
                        source=src,
                        license=lic,
                        confidence=CONF,
                    )
                    repo_counts["measurement"] += 1
                    file_rows += 1
                    continue
                m = _LBL_CODE_RE.match(content)
                if m:
                    token, rest = m.group(1), m.group(2)
                    parts = [p.strip() for p in rest.split(",")]
                    name = parts[0] if parts and parts[0] else token
                    desc = ", ".join(p for p in parts[1:] if p) or name
                    ident = ids.make(
                        "proxi_coding",
                        "vag_lbl_coding",
                        f"{stem}:{token}",
                        BRAND,
                        "vag_lbl",
                    )
                    batch.add_row(
                        "proxi_coding",
                        {
                            "kind": "vag_lbl_coding",
                            "identifier": ident,
                            "brand": BRAND,
                            "platform": "",
                            "scope": "vag_lbl",
                            "byte_index": None,
                            "bit_mask": None,
                            "feature": name,
                            "values_json": {"token": token, "raw_line": content},
                            "notes": desc,
                            "aliases": role_names,
                            "extra": {
                                "token": token,
                                "part_number": stem,
                                "file": path.name,
                                "repo": repo,
                                "line": lineno,
                                "raw_line": content,
                            },
                        },
                        source=src,
                        license=lic,
                        confidence=CONF,
                    )
                    repo_counts["coding"] += 1
                    file_rows += 1
                    continue
                m = _LBL_ADAPT_RE.match(content)
                if m:
                    token, field_s, rest = m.group(1), m.group(2), m.group(3)
                    field_idx = int(field_s)
                    parts = [p.strip() for p in rest.split(",")]
                    name = parts[0] if parts and parts[0] else f"{token} field {field_idx}"
                    desc = ", ".join(p for p in parts[1:] if p) or name
                    ident = ids.make(
                        "proxi_coding",
                        "vag_lbl_adaptation",
                        f"{stem}:{token}.{field_idx}",
                        BRAND,
                        "vag_lbl",
                    )
                    batch.add_row(
                        "proxi_coding",
                        {
                            "kind": "vag_lbl_adaptation",
                            "identifier": ident,
                            "brand": BRAND,
                            "platform": "",
                            "scope": "vag_lbl",
                            "byte_index": None,
                            "bit_mask": None,
                            "feature": name,
                            "values_json": {
                                "channel": token,
                                "field_index": field_idx,
                                "raw_line": content,
                            },
                            "notes": desc,
                            "aliases": role_names,
                            "extra": {
                                "channel": token,
                                "field_index": field_idx,
                                "part_number": stem,
                                "file": path.name,
                                "repo": repo,
                                "line": lineno,
                                "raw_line": content,
                            },
                        },
                        source=src,
                        license=lic,
                        confidence=CONF,
                    )
                    repo_counts["adaptation"] += 1
                    file_rows += 1
                    continue
            if file_rows == 0:
                # CP1252/comment-only/REDIRECT label files still carry useful
                # module metadata (header comments, part number); record one
                # metadata row so the file is INGESTED, never cheat-quarantined.
                comments = [ln.strip(" ;\t") for ln in text.splitlines() if ln.strip().startswith(";")]
                ident = ids.make(
                    "proxi_coding",
                    "vag_lbl_metadata",
                    f"{stem}:metadata",
                    BRAND,
                    "vag_lbl",
                )
                batch.add_row(
                    "proxi_coding",
                    {
                        "kind": "vag_lbl_metadata",
                        "identifier": ident,
                        "brand": BRAND,
                        "platform": "",
                        "scope": "vag_lbl",
                        "byte_index": None,
                        "bit_mask": None,
                        "feature": comments[0] if comments else stem,
                        "values_json": {"header": comments[:8], "part_number": stem},
                        "notes": "; ".join(comments[:8]) or f"VCDS label metadata {path.name}",
                        "aliases": role_names,
                        "extra": {"file": path.name, "repo": repo, "encoding": "cp1252/utf8", "raw_bytes": path.stat().st_size},
                    },
                    source=src,
                    license=lic,
                    confidence=CONF,
                )
                file_rows += 1
            _add_source(
                batch,
                data_root,
                path,
                kind="vag_lbl",
                license=lic,
                title=path.name,
                notes=f"VCDS label file ({repo}); read-only local corpus",
                records=file_rows,
            )
        per_repo[repo] = repo_counts
        for k in totals:
            totals[k] += repo_counts[k]
    batch.stats["vag_labels"] = {"total": totals, "per_repo": per_repo}
    return totals


# ---------------------------------------------------------------------------
# 1b) VCDS .xpl long-coding bit maps (19 files)
# ---------------------------------------------------------------------------
_XPL_RE = re.compile(r"^\s*Byte\s+(\d+)\s+Bit\s+(\d+)\s*(.*)$", re.I)


def _ingest_xpl(batch: NormalizedBatch, data_root: Path, ids: _IdGen) -> dict[str, Any]:
    base = data_root / "vag/vagdroid/labels"
    if not base.is_dir():
        return {"files": 0, "rows": 0}
    files = sorted(
        p for p in base.iterdir() if p.is_file() and p.suffix.lower() == ".xpl"
    )
    total_rows = 0
    for path in files:
        text = _read_text(path)
        src = _rel_key(data_root, path)
        stem = path.stem
        rows = 0
        for lineno, raw in enumerate(text.splitlines(), 1):
            line = raw.strip()
            if not line or line.startswith(";"):
                continue
            m = _XPL_RE.match(line)
            if not m:
                continue
            byte_idx = int(m.group(1))
            bit_idx = int(m.group(2))
            desc = m.group(3).strip() or f"Bit definition byte {byte_idx} bit {bit_idx}"
            ident = ids.make(
                "proxi_coding",
                "vag_xpl_longcoding",
                f"{stem}:B{byte_idx:02d}.bit{bit_idx}",
                BRAND,
                "vagdroid_xpl",
            )
            batch.add_row(
                "proxi_coding",
                {
                    "kind": "vag_xpl_longcoding",
                    "identifier": ident,
                    "brand": BRAND,
                    "platform": "",
                    "scope": "vagdroid_xpl",
                    "byte_index": byte_idx,
                    "bit_mask": f"0x{1 << bit_idx:02x}",
                    "feature": desc,
                    "values_json": {"byte": byte_idx, "bit": bit_idx},
                    "notes": f"XPL long-coding bit map ({path.name})",
                    "aliases": _aliases(stem, "long coding"),
                    "extra": {
                        "file": path.name,
                        "part_number": stem,
                        "byte": byte_idx,
                        "bit": bit_idx,
                        "line": lineno,
                        "raw_line": line,
                    },
                },
                source=src,
                license=LIC_VAGDROID,
                confidence=CONF,
            )
            rows += 1
        _add_source(
            batch,
            data_root,
            path,
            kind="vag_xpl",
            license=LIC_VAGDROID,
            title=path.name,
            notes="VCDS XPL long-coding bit map",
            records=rows,
        )
        total_rows += rows
    batch.stats["vag_xpl"] = {"files": len(files), "rows": total_rows}
    return {"files": len(files), "rows": total_rows}


# ---------------------------------------------------------------------------
# 1c) VCDS .SCL scaling tables (4 files)
# ---------------------------------------------------------------------------
def _ingest_scl(batch: NormalizedBatch, data_root: Path, ids: _IdGen) -> dict[str, Any]:
    base = data_root / "vag/vagdroid/assets/scaling"
    if not base.is_dir():
        return {"files": 0, "rows": 0}
    files = sorted(
        p for p in base.iterdir() if p.is_file() and p.suffix.lower() == ".scl"
    )
    total_rows = 0
    for path in files:
        text = path.read_bytes().decode("latin-1", errors="replace")
        src = _rel_key(data_root, path)
        stem = path.stem
        lines = [
            ln.strip()
            for ln in text.splitlines()
            if ln.strip() and not ln.strip().startswith(";")
        ]
        header = lines[0] if lines and "," in lines[0] and len(lines[0].split(",")) <= 2 else None
        data_lines = lines[1:] if header else lines
        rows = 0
        for lineno, line in enumerate(data_lines, 1):
            tokens = [t.strip() for t in line.split(",") if t.strip()]
            if len(tokens) < 2:
                continue
            try:
                row_idx = int(tokens[0])
                nums = [tokens[i] for i in range(1, len(tokens))]
            except ValueError:
                continue
            pairs: list[list[str]] = []
            for i in range(0, len(nums) - 1, 2):
                pairs.append([nums[i], nums[i + 1]])
            ident = ids.make(
                "dids_pids",
                "vag_scl_scaling",
                f"{stem}:row{row_idx}",
                BRAND,
                "vagdroid_scl",
            )
            first = pairs[0] if pairs else []
            batch.add_row(
                "dids_pids",
                {
                    "kind": "vag_scl_scaling",
                    "identifier": ident,
                    "name": f"{stem} scaling row {row_idx}",
                    "description": line,
                    "brand": BRAND,
                    "scope": "vagdroid_scl",
                    "header": header.strip(",") if header else None,
                    "unit": None,
                    "formula": ", ".join(f"{a}..{b}" for a, b in pairs) or line,
                    "min_value": first[0] if len(first) > 0 else None,
                    "max_value": first[1] if len(first) > 1 else None,
                    "aliases": _aliases(stem, "scaling"),
                    "extra": {
                        "file": path.name,
                        "header": header,
                        "row_index": row_idx,
                        "pairs": pairs,
                        "line": lineno,
                        "raw_line": line,
                    },
                },
                source=src,
                license=LIC_VAGDROID,
                confidence=CONF,
            )
            rows += 1
        _add_source(
            batch,
            data_root,
            path,
            kind="vag_scl",
            license=LIC_VAGDROID,
            title=path.name,
            notes="VCDS SCL scaling table",
            records=rows,
        )
        total_rows += rows
    batch.stats["vag_scl"] = {"files": len(files), "rows": total_rows}
    return {"files": len(files), "rows": total_rows}


# ---------------------------------------------------------------------------
# 2) TUMFTM UDS decoder ids.txt (211 MEB UDS entries)
# ---------------------------------------------------------------------------
_IDS_RE = re.compile(
    r"^\s*\[CCAN=UDS,(\d+),([^,]+),([^,]+),([^,]+),"
    r"REG=\{([^}]*)\},TYPE=\{([^}]*)\},CONV=\{([^}]*)\}"
    r"(?:,([^\]]*))?\]\s*(?:#\s*(.*))?$"
)


def _formula_conv(conv: list[str]) -> str | None:
    if len(conv) < 3:
        return None
    add, mult, div = conv[0], conv[1], conv[2]
    expr = f"(raw * {mult}) / {div}"
    if add not in ("0", "0.0", "+0"):
        expr = f"({expr}) + ({add})"
    return expr


def _ingest_tumftm_ids(batch: NormalizedBatch, data_root: Path, ids: _IdGen) -> dict[str, Any]:
    path = data_root / "global/tumftm-uds-decoder/python_can_recorder/ids.txt"
    if not path.is_file():
        return {"rows": 0}
    text = _read_text(path)
    src = _rel_key(data_root, path)
    rows = 0
    for lineno, raw in enumerate(text.splitlines(), 1):
        line = raw.strip()
        if not line or line.startswith("#"):
            continue
        m = _IDS_RE.match(line)
        if not m:
            continue
        req_id = m.group(1)
        ecu = m.group(2).strip()
        group = m.group(3).strip()
        timeout = m.group(4).strip()
        reg_s = m.group(5)
        type_s = m.group(6)
        conv_s = m.group(7)
        extra_flag = (m.group(8) or "").strip()
        comment = (m.group(9) or "").strip()
        try:
            regs = [int(x.strip(), 0) for x in reg_s.split(",") if x.strip()]
            tparts = [x.strip() for x in type_s.split(",")]
            sign_s = tparts[0] if len(tparts) > 0 else "+"
            startbit = int(tparts[1]) if len(tparts) > 1 else None
            bitlen = int(tparts[2]) if len(tparts) > 2 else None
            byteorder = tparts[3] if len(tparts) > 3 else None
            conv = [x.strip() for x in conv_s.split(",") if x.strip()]
        except ValueError:
            batch.add_quarantine(src, f"malformed CCAN=UDS line {lineno}: {line[:80]}")
            continue
        service = regs[0] if regs else None
        did = None
        if len(regs) >= 3 and service == 0x22:
            did = (regs[1] << 8) | regs[2]
        did_hex = f"0x{did:04X}" if did is not None else ""
        ident = ids.make(
            "dids_pids",
            "vag_meb_did",
            f"{ecu}:0x{service:02X}:{did_hex}:req{req_id}" if service is not None else f"{ecu}:req{req_id}",
            BRAND,
            "tumftm_meb",
        )
        name = comment or f"UDS 0x22 request {req_id} on {ecu}"
        formula = _formula_conv(conv)
        extra = {
            "request_id": int(req_id),
            "ecu_can_id": ecu,
            "group": group,
            "timeout": timeout,
            "service": f"0x{service:02X}" if service is not None else None,
            "did": did_hex or None,
            "reg": regs,
            "type_raw": type_s,
            "type": {"sign": sign_s, "start_bit": startbit, "bit_length": bitlen, "byte_order": byteorder},
            "conv_raw": conv_s,
            "scaling": {
                "add": conv[0] if len(conv) > 0 else None,
                "mult": conv[1] if len(conv) > 1 else None,
                "div": conv[2] if len(conv) > 2 else None,
            },
            "flags": extra_flag,
            "raw_line": line,
            "line": lineno,
        }
        batch.add_row(
            "dids_pids",
            {
                "kind": "vag_meb_did",
                "identifier": ident,
                "name": name,
                "description": f"{name} (ECU {ecu}, DID {did_hex})",
                "brand": BRAND,
                "scope": "tumftm_meb",
                "header": ecu,
                "ecu": ecu,
                "unit": None,
                "formula": formula,
                "aliases": _aliases(ecu, did_hex, "MEB", "UDS"),
                "extra": extra,
            },
            source=src,
            license=LIC_UNSPECIFIED,
            confidence=CONF,
        )
        rows += 1
    _add_source(
        batch,
        data_root,
        path,
        kind="vag_uds_ids",
        license=LIC_UNSPECIFIED,
        title="TUMFTM UDS decoder ids.txt",
        notes="Local TUMFTM python_can_recorder IDs; no LICENSE in repo (unlicensed public GitHub)",
        records=rows,
    )
    batch.stats["tumftm_uds_ids"] = {"rows": rows}
    return {"rows": rows}


# ---------------------------------------------------------------------------
# 3) VW MEB UDS PIDs CSV (193 rows)
# ---------------------------------------------------------------------------
def _ingest_meb_csv(batch: NormalizedBatch, data_root: Path, ids: _IdGen) -> dict[str, Any]:
    path = data_root / "vag/meb-ev-can/VW MEB UDS PIDs list.csv"
    if not path.is_file():
        return {"rows": 0}
    raw = path.read_bytes().decode("utf-8-sig", errors="replace")
    src = _rel_key(data_root, path)
    rows_all = list(csv.reader(io.StringIO(raw), delimiter=";"))
    header_idx = None
    for i, r in enumerate(rows_all):
        if r and r[0].strip() == "Status":
            header_idx = i
            break
    if header_idx is None:
        return {"rows": 0}
    header = [h.strip() for h in rows_all[header_idx]]
    rows = 0
    status_counts: dict[str, int] = {}
    for r in rows_all[header_idx + 1 :]:
        if not any(c.strip() for c in r):
            continue
        padded = r + [""] * (len(header) - len(r))
        d = {header[i]: (padded[i] if i < len(padded) else "").strip() for i in range(len(header))}
        status = d.get("Status", "")
        group = d.get("group", "")
        name = d.get("Popular name", "")
        unit = d.get("Unit") or None
        row_type = d.get("type", "")
        atcp = d.get("ATCP", "")
        atsh = d.get("ATSH", "")
        atcra = d.get("ATCRA", "")
        data_send = d.get("data send", "")
        request_pkg = d.get("Request package", "")
        response_pkg = d.get("Response package", "")
        data_recv = d.get("datareceived", "")
        calc = d.get("Calculation", "")
        info = d.get("info", "")
        did_hex = None
        for text in (data_send, request_pkg, response_pkg):
            if not text:
                continue
            m = re.search(r"\b22\s+([0-9a-fA-F]{2})\s+([0-9a-fA-F]{2})", text)
            if m:
                did_hex = f"0x{m.group(1).upper()}{m.group(2).upper()}"
                break
        hdr = f"0x{atsh}" if atsh and not atsh.lower().startswith("0x") else (atsh or None)
        base_ident = f"{atsh or 'meb'}:{did_hex or 'nodid'}:{name}"
        ident = ids.make("dids_pids", "vag_meb_pid", base_ident, BRAND, "meb_ev_can")
        formula = None if calc.lower().startswith("equation missing") else (calc or None)
        extra = {
            "status": status,
            "group": group,
            "type": row_type,
            "atcp": atcp,
            "atsh": atsh,
            "atcra": atcra,
            "request_package": request_pkg,
            "response_package": response_pkg,
            "data_send": data_send,
            "data_received": data_recv,
            "calculation": calc,
            "info": info,
            "did": did_hex,
        }
        batch.add_row(
            "dids_pids",
            {
                "kind": "vag_meb_pid",
                "identifier": ident,
                "name": name,
                "description": f"{status} · {group} · {row_type}" + (f" · {info}" if info else ""),
                "brand": BRAND,
                "scope": "meb_ev_can",
                "header": hdr,
                "ecu": hdr,
                "unit": unit,
                "formula": formula,
                "aliases": _aliases(group, did_hex, "MEB", "UDS"),
                "extra": extra,
            },
            source=src,
            license=LIC_UNSPECIFIED,
            confidence=CONF,
        )
        rows += 1
        status_counts[status] = status_counts.get(status, 0) + 1
    _add_source(
        batch,
        data_root,
        path,
        kind="vag_pid_csv",
        license=LIC_UNSPECIFIED,
        title=path.name,
        notes="VW MEB UDS PIDs community sheet; README asserts author IP/no explicit OSS license",
        records=rows,
    )
    batch.stats["meb_ev_can"] = {"rows": rows, "status_counts": status_counts}
    return {"rows": rows, "status_counts": status_counts}


# ---------------------------------------------------------------------------
# 4) VW e-Up! CarScanner CSV (34 rows)
# ---------------------------------------------------------------------------
def _ingest_eup_csv(batch: NormalizedBatch, data_root: Path, ids: _IdGen) -> dict[str, Any]:
    path = data_root / "vag/vw_eup_carscanner.csv"
    if not path.is_file():
        return {"rows": 0}
    raw = path.read_bytes().decode("utf-8-sig", errors="replace")
    src = _rel_key(data_root, path)
    reader = csv.DictReader(io.StringIO(raw), delimiter=";")
    rows = 0
    for r in reader:
        if not any((v or "").strip() for v in r.values()):
            continue
        name = (r.get("Name") or "").strip()
        short = (r.get("ShortName") or "").strip()
        mode = (r.get("ModeAndPID") or "").strip()
        equation = (r.get("Equation") or "").strip()
        min_v = (r.get("Min Value") or "").strip() or None
        max_v = (r.get("Max Value") or "").strip() or None
        unit = (r.get("Units") or "").strip() or None
        header = (r.get("Header") or "").strip()
        ident_base = f"{header}:{mode}:{short or name}"
        ident = ids.make("dids_pids", "vag_eup_pid", ident_base, BRAND, "vw_eup")
        batch.add_row(
            "dids_pids",
            {
                "kind": "vag_eup_pid",
                "identifier": ident,
                "name": name,
                "description": f"{short} · mode {mode} · header {header}",
                "brand": BRAND,
                "scope": "vw_eup",
                "header": header or None,
                "ecu": header or None,
                "unit": unit,
                "formula": equation or None,
                "min_value": min_v,
                "max_value": max_v,
                "aliases": _aliases(short, mode, "e-Up", "eup"),
                "extra": {
                    "name": name,
                    "short_name": short,
                    "mode_and_pid": mode,
                    "equation": equation,
                    "header": header,
                },
            },
            source=src,
            license=LIC_UNSPECIFIED,
            confidence=CONF,
        )
        rows += 1
    _add_source(
        batch,
        data_root,
        path,
        kind="vag_pid_csv",
        license=LIC_UNSPECIFIED,
        title=path.name,
        notes="VW e-Up! CarScanner CSV export; no license file in data/vag root",
        records=rows,
    )
    batch.stats["vw_eup"] = {"rows": rows}
    return {"rows": rows}


# ---------------------------------------------------------------------------
# 5) VW GTE ContactorBox DBC (7 messages / 13 signals)
# ---------------------------------------------------------------------------
def _parse_dbc_text(text: str) -> list[dict[str, Any]]:
    messages: list[dict[str, Any]] = []
    current: dict[str, Any] | None = None
    bo_re = re.compile(r"^BO_\s+(\d+)\s+(\w+)\s*:\s*(\d+)\s+(\w+)")
    sg_re = re.compile(
        r"^\s*SG_\s+(\w+)\s*(?:(m\d+|M)\s*)?:\s*(\d+)\|(\d+)@([01])([+-])\s*"
        r"\(([^,]+),([^)]+)\)\s*\[([^|]*)\|([^\]]*)\]\s*\"([^\"]*)\"\s*(.*)$"
    )
    for raw in text.splitlines():
        line = raw.rstrip()
        m = bo_re.match(line)
        if m:
            current = {
                "can_id": int(m.group(1)),
                "name": m.group(2),
                "dlc": int(m.group(3)),
                "sender": m.group(4),
                "raw": line.strip(),
                "signals": [],
            }
            messages.append(current)
            continue
        m = sg_re.match(line)
        if m and current is not None:
            start_bit = int(m.group(3))
            length = int(m.group(4))
            order_bit = m.group(5)
            sign_bit = m.group(6)
            factor = m.group(7).strip()
            offset = m.group(8).strip()
            vmin = m.group(9).strip()
            vmax = m.group(10).strip()
            unit = m.group(11).strip()
            receiver = m.group(12).strip()
            sig = {
                "name": m.group(1),
                "multiplexer": m.group(2),
                "start_bit": start_bit,
                "length": length,
                "byte_order": "intel" if order_bit == "1" else "motorola",
                "signed": sign_bit == "-",
                "factor": factor,
                "offset": offset,
                "min": vmin,
                "max": vmax,
                "unit": unit,
                "receiver": receiver,
                "raw": line.strip(),
            }
            current["signals"].append(sig)
    return messages


def _ingest_gte_dbc(batch: NormalizedBatch, data_root: Path, ids: _IdGen) -> dict[str, Any]:
    path = data_root / "vag/vw-gte-contactorbox/VW-ContactorBox.dbc"
    if not path.is_file():
        return {"messages": 0, "signals": 0}
    text = _read_text(path)
    src = _rel_key(data_root, path)
    messages = _parse_dbc_text(text)
    msg_rows = 0
    sig_rows = 0
    for msg in messages:
        ident = ids.make(
            "can_messages",
            "dbc_message",
            f"{msg['name']}",
            BRAND,
            "vw_gte_contactorbox",
        )
        sig_summary = [
            {
                "name": s["name"],
                "start_bit": s["start_bit"],
                "length": s["length"],
                "byte_order": s["byte_order"],
                "signed": s["signed"],
                "factor": s["factor"],
                "offset": s["offset"],
                "unit": s["unit"],
            }
            for s in msg["signals"]
        ]
        batch.add_row(
            "can_messages",
            {
                "kind": "dbc_message",
                "identifier": ident,
                "name": msg["name"],
                "bus": "CAN",
                "dlc": str(msg["dlc"]),
                "period_ms": None,
                "content": msg["raw"],
                "fields_json": {"can_id": msg["can_id"], "can_id_hex": f"0x{msg['can_id']:X}", "dlc": msg["dlc"], "sender": msg["sender"], "signals": sig_summary},
                "brand": BRAND,
                "vehicle": "VW GTE",
                "scope": "vw_gte_contactorbox",
                "extra": {
                    "can_id": msg["can_id"],
                    "can_id_hex": f"0x{msg['can_id']:X}",
                    "sender": msg["sender"],
                    "signal_count": len(msg["signals"]),
                    "file": path.name,
                },
            },
            source=src,
            license=LIC_CC0,
            confidence=CONF,
        )
        msg_rows += 1
        for sig in msg["signals"]:
            sid = ids.make(
                "can_messages",
                "dbc_signal",
                f"{msg['name']}.{sig['name']}",
                BRAND,
                "vw_gte_contactorbox",
            )
            batch.add_row(
                "can_messages",
                {
                    "kind": "dbc_signal",
                    "identifier": sid,
                    "name": sig["name"],
                    "bus": "CAN",
                    "dlc": str(msg["dlc"]),
                    "period_ms": None,
                    "content": sig["raw"],
                    "fields_json": {
                        "message": msg["name"],
                        "can_id": msg["can_id"],
                        "can_id_hex": f"0x{msg['can_id']:X}",
                        "start_bit": sig["start_bit"],
                        "length": sig["length"],
                        "byte_order": sig["byte_order"],
                        "signed": sig["signed"],
                        "factor": sig["factor"],
                        "offset": sig["offset"],
                        "min": sig["min"],
                        "max": sig["max"],
                        "unit": sig["unit"],
                        "receiver": sig["receiver"],
                    },
                    "brand": BRAND,
                    "vehicle": "VW GTE",
                    "scope": "vw_gte_contactorbox",
                    "extra": {
                        "message": msg["name"],
                        "can_id": msg["can_id"],
                        "start_bit": sig["start_bit"],
                        "length": sig["length"],
                        "unit": sig["unit"],
                        "file": path.name,
                    },
                },
                source=src,
                license=LIC_CC0,
                confidence=CONF,
            )
            sig_rows += 1
    _add_source(
        batch,
        data_root,
        path,
        kind="dbc",
        license=LIC_CC0,
        title=path.name,
        notes="VW GTE ContactorBox DBC (CC0-1.0 LICENSE)",
        records=msg_rows + sig_rows,
    )
    batch.stats["vw_gte_contactorbox"] = {"messages": msg_rows, "signals": sig_rows}
    return {"messages": msg_rows, "signals": sig_rows}


# ---------------------------------------------------------------------------
# 5b) vw-flash box codes + DTCs, and Ross-Tech extracts
# ---------------------------------------------------------------------------
def _ingest_vw_flash(batch: NormalizedBatch, data_root: Path, ids: _IdGen) -> dict[str, Any]:
    out: dict[str, Any] = {"box_codes": 0, "dtcs": 0}
    box_path = data_root / "vag/vw-flash/data/box_codes.csv"
    if box_path.is_file():
        src = _rel_key(data_root, box_path)
        rows = 0
        for r in _parse_csv_rows(box_path):
            box_code = (r.get("box_code") or "").strip()
            if not box_code:
                continue
            box_version = (r.get("box_version") or "").strip()
            ident = ids.make(
                "ecus",
                "vag_box_code",
                f"{box_code}:{box_version or 'unknown'}",
                BRAND,
                "vw_flash",
            )
            batch.add_row(
                "ecus",
                {
                    "kind": "vag_box_code",
                    "identifier": ident,
                    "name": f"{box_code} {box_version}".strip(),
                    "brand": BRAND,
                    "scope": "vw_flash",
                    "platform": "MQB",
                    "part_number": box_code,
                    "engine": (r.get("engine_name") or "").strip() or None,
                    "vehicle": None,
                    "tx_id": None,
                    "rx_id": None,
                    "protocol": "UDS",
                    "keys": {},
                    "aliases": _aliases(box_code, box_version, (r.get("engine_name") or "").strip()),
                    "extra": {k: (v or "").strip() for k, v in r.items()},
                },
                source=src,
                license=LIC_BSD2,
                confidence=CONF,
            )
            rows += 1
        _add_source(
            batch,
            data_root,
            box_path,
            kind="vag_csv",
            license=LIC_BSD2,
            title=box_path.name,
            notes="vw-flash Simos box_codes.csv (BSD-2-Clause LICENSE)",
            records=rows,
        )
        out["box_codes"] = rows
    dtc_path = data_root / "vag/vw-flash/data/dtcs.csv"
    if dtc_path.is_file():
        src = _rel_key(data_root, dtc_path)
        rows = 0
        for r in _parse_csv_rows(dtc_path):
            internal = (r.get("code") or "").strip()
            pcode = (r.get("pcode") or "").strip()
            name = (r.get("name") or "").strip()
            symbol = (r.get("symbol") or "").strip()
            if not internal and not pcode:
                continue
            code = internal or pcode
            code = ids.make("dtcs", "dtc", code, BRAND, "vw_flash")
            batch.add_row(
                "dtcs",
                {
                    "code": code,
                    "brand": BRAND,
                    "scope": "vw_flash",
                    "title": name or pcode or code,
                    "description": f"{internal} / {pcode} — {name}" + (f" ({symbol})" if symbol else ""),
                    "system": "VW Flash (Simos)",
                    "category": "manufacturer",
                    "aliases": _aliases(pcode, internal, symbol),
                    "extra": {
                        "internal_code": internal,
                        "pcode": pcode,
                        "name": name,
                        "symbol": symbol,
                    },
                },
                source=src,
                license=LIC_BSD2,
                confidence=CONF,
            )
            rows += 1
        _add_source(
            batch,
            data_root,
            dtc_path,
            kind="vag_csv",
            license=LIC_BSD2,
            title=dtc_path.name,
            notes="vw-flash VAG internal <-> P-code DTC map (BSD-2-Clause LICENSE)",
            records=rows,
        )
        out["dtcs"] = rows
    batch.stats["vw_flash"] = out
    return out


def _ingest_ross_tech(batch: NormalizedBatch, data_root: Path, ids: _IdGen) -> dict[str, Any]:
    out: dict[str, Any] = {"fault_codes": 0, "procedures": 0}
    fc_path = data_root / "vag/ross-tech/fault_codes_full.json"
    if fc_path.is_file():
        src = _rel_key(data_root, fc_path)
        try:
            root = json.loads(_read_text(fc_path))
        except Exception:
            root = {}
        items = root.get("codes", []) if isinstance(root, dict) else []
        rows = 0
        for item in items:
            if not isinstance(item, dict):
                continue
            title = str(item.get("title") or "").strip()
            if not title:
                continue
            base_code = title.split(" - ", 1)[0].strip() or title
            code = ids.make("dtcs", "dtc", base_code, BRAND, "ross_tech")
            batch.add_row(
                "dtcs",
                {
                    "code": code,
                    "brand": BRAND,
                    "scope": "ross_tech",
                    "title": title,
                    "description": str(item.get("summary") or "").strip(),
                    "system": "VAG (Ross-Tech wiki)",
                    "category": "manufacturer",
                    "aliases": _aliases(base_code, title),
                    "extra": {
                        "source_url": root.get("source") if isinstance(root, dict) else None,
                        "json_index": rows,
                    },
                },
                source=src,
                license=LIC_UNSPECIFIED,
                confidence=CONF,
            )
            rows += 1
        _add_source(
            batch,
            data_root,
            fc_path,
            kind="vag_json",
            license=LIC_UNSPECIFIED,
            title=fc_path.name,
            notes="Ross-Tech wiki fault-code extract (no explicit OSS license; local personal use)",
            records=rows,
        )
        out["fault_codes"] = rows
    proc_path = data_root / "vag/ross-tech/procedures_and_coding.json"
    if proc_path.is_file():
        src = _rel_key(data_root, proc_path)
        try:
            root = json.loads(_read_text(proc_path))
        except Exception:
            root = {}
        items = root.get("pages", []) if isinstance(root, dict) else []
        rows = 0
        for item in items:
            if not isinstance(item, dict):
                continue
            title = str(item.get("title") or "").strip()
            if not title:
                continue
            content = str(item.get("summary") or "").strip()
            ident = ids.make(
                "manuals",
                "vag_ross_tech_procedure",
                f"ross-tech:{title}",
            )
            batch.add_row(
                "manuals",
                {
                    "kind": "vag_ross_tech_procedure",
                    "identifier": ident,
                    "title": title,
                    "path": src,
                    "url": root.get("source") if isinstance(root, dict) else None,
                    "chars": len(content),
                    "keywords": {"source": "ross-tech-wiki", "title": title},
                    "content": content,
                    "brand": BRAND,
                    "scope": "ross_tech",
                    "extra": {"json_index": rows},
                },
                source=src,
                license=LIC_UNSPECIFIED,
                confidence=CONF,
            )
            rows += 1
        _add_source(
            batch,
            data_root,
            proc_path,
            kind="vag_json",
            license=LIC_UNSPECIFIED,
            title=proc_path.name,
            notes="Ross-Tech wiki procedures/coding extract (no explicit OSS license; local personal use)",
            records=rows,
        )
        out["procedures"] = rows
    batch.stats["ross_tech"] = out
    return out


# ---------------------------------------------------------------------------
# 6a) vag-uds-ids readme.md (90 ODIS LL_*UDS ECU links)
# ---------------------------------------------------------------------------
def _ingest_vag_uds_ids(batch: NormalizedBatch, data_root: Path, ids: _IdGen) -> dict[str, Any]:
    path = data_root / "vag/wp18_deep_hunt/vag-uds-ids/readme.md"
    if not path.is_file():
        return {"rows": 0}
    text = _read_text(path)
    src = _rel_key(data_root, path)
    rows = 0
    for raw in text.splitlines():
        line = raw.strip()
        if not (line.startswith("|") and line.endswith("|")):
            continue
        cells = [c.strip() for c in line.strip("|").split("|")]
        if len(cells) < 3:
            continue
        component, req, resp = cells[0], cells[1], cells[2]
        if not component.startswith("LL_"):
            continue
        req_ids = [x.strip() for x in req.split("/") if x.strip()]
        resp_ids = [x.strip() for x in resp.split("/") if x.strip()]
        ident = ids.make("ecus", "vag_uds_ecu", component, BRAND, "vag_uds_ids")
        name = component.replace("LL_", "").replace("UDS", "") or component
        batch.add_row(
            "ecus",
            {
                "kind": "vag_uds_ecu",
                "identifier": ident,
                "name": name,
                "brand": BRAND,
                "scope": "vag_uds_ids",
                "platform": None,
                "part_number": None,
                "engine": None,
                "vehicle": None,
                "tx_id": "/".join(req_ids) or req,
                "rx_id": "/".join(resp_ids) or resp,
                "protocol": "UDS",
                "keys": {},
                "aliases": _aliases(component, req, resp),
                "extra": {
                    "component": component,
                    "request_ids": req_ids,
                    "response_ids": resp_ids,
                    "request_raw": req,
                    "response_raw": resp,
                },
            },
            source=src,
            license=LIC_UNSPECIFIED,
            confidence=CONF,
        )
        rows += 1
    _add_source(
        batch,
        data_root,
        path,
        kind="vag_md",
        license=LIC_UNSPECIFIED,
        title=path.name,
        notes="Canvas vag-uds-ids ODIS ECU logical-link table (unlicensed public GitHub)",
        records=rows,
    )
    batch.stats["vag_uds_ids"] = {"rows": rows}
    return {"rows": rows}


# ---------------------------------------------------------------------------
# 6b) kanaduchi-vwcoding 205 Markdown guides
# ---------------------------------------------------------------------------
_PLATFORM_DIRS = ("MQB-Evo", "MLB-Evo", "MQB", "PQ26", "PQ35", "MEB")


def _ingest_kanaduchi(batch: NormalizedBatch, data_root: Path, ids: _IdGen) -> dict[str, Any]:
    base = data_root / "vag/wp18_deep_hunt/kanaduchi-vwcoding"
    if not base.is_dir():
        return {"files": 0, "rows": 0}
    files = sorted(
        p for p in base.rglob("*") if p.is_file() and p.suffix.lower() == ".md"
    )
    rows = 0
    platform_counts: dict[str, int] = {}
    for path in files:
        rel = path.relative_to(base)
        parts = rel.parts
        platform = None
        for part in parts:
            if part in _PLATFORM_DIRS:
                platform = part
                break
        if platform is None:
            if parts and parts[0] == "docs" and len(parts) >= 2:
                if parts[1] == "utils":
                    platform = "utils"
                else:
                    platform = "general"
            elif parts and parts[0] == "docs":
                platform = "general"
            else:
                platform = "general"
        text = _read_text(path)
        src = _rel_key(data_root, path)
        title = None
        for ln in text.splitlines():
            s = ln.strip()
            if s.startswith("#"):
                title = s.lstrip("#").strip()
                if title:
                    break
        if not title:
            title = path.stem
        lang = "en" if path.name.lower().endswith(".en.md") else "ru"
        ident = ids.make(
            "manuals",
            "vag_coding_guide",
            f"kanaduchi-vwcoding/{rel.as_posix()}",
        )
        batch.add_row(
            "manuals",
            {
                "kind": "vag_coding_guide",
                "identifier": ident,
                "title": title,
                "path": src,
                "url": None,
                "chars": len(text),
                "keywords": {
                    "platform": platform,
                    "lang": lang,
                    "repo": "kanaduchi-vwcoding",
                    "file": rel.as_posix(),
                },
                "content": text,
                "brand": BRAND,
                "scope": platform,
                "extra": {
                    "platform": platform,
                    "lang": lang,
                    "rel_path": rel.as_posix(),
                },
            },
            source=src,
            license=LIC_UNSPECIFIED,
            confidence=CONF,
        )
        rows += 1
        platform_counts[platform] = platform_counts.get(platform, 0) + 1
        _add_source(
            batch,
            data_root,
            path,
            kind="vag_md",
            license=LIC_UNSPECIFIED,
            title=rel.as_posix(),
            notes=f"kanaduchi-vwcoding coding/adaptation guide ({platform}, {lang})",
            records=1,
        )
    batch.stats["kanaduchi_vwcoding"] = {
        "files": len(files),
        "rows": rows,
        "platforms": platform_counts,
    }
    return {"files": len(files), "rows": rows, "platforms": platform_counts}


# ---------------------------------------------------------------------------
# 6c) Simos18 high-speed-logger YAML parameters (46 + 117 = 163)
# ---------------------------------------------------------------------------
def _parse_simple_yaml_entries(text: str) -> list[dict[str, str]]:
    entries: list[dict[str, str]] = []
    current: dict[str, str] | None = None
    for raw in text.splitlines():
        line = raw.rstrip()
        if not line.strip() or line.lstrip().startswith("#"):
            continue
        if not line.startswith((" ", "\t")) and ":" in line:
            key, _, rest = line.partition(":")
            key = key.strip().strip("\"'")
            if not key:
                current = None
                continue
            current = {"__name__": key}
            val = rest.strip()
            if val:
                current["__value__"] = val.strip("\"'")
            entries.append(current)
        elif current is not None and ":" in line:
            key, _, rest = line.strip().partition(":")
            key = key.strip().strip("\"'")
            val = rest.strip()
            if len(val) >= 2 and val[0] == val[-1] and val[0] in "\"'":
                val = val[1:-1]
            current[key] = val
    return entries


def _ingest_simos(batch: NormalizedBatch, data_root: Path, ids: _IdGen) -> dict[str, Any]:
    base = data_root / "vag/wp18_deep_hunt/simos-high-speed-logger"
    files = [base / "parameters.yaml", base / "tapp_parameters.yaml"]
    total = 0
    per_file: dict[str, int] = {}
    for path in files:
        if not path.is_file():
            continue
        text = _read_text(path)
        src = _rel_key(data_root, path)
        entries = _parse_simple_yaml_entries(text)
        rows = 0
        for entry in entries:
            name = entry.get("__name__", "").strip()
            if not name:
                continue
            ident = ids.make(
                "dids_pids",
                "simos18_parameter",
                name,
                BRAND,
                "simos18",
            )
            if path.name == "parameters.yaml":
                unit = entry.get("units") or None
                formula = entry.get("function") or None
                address = entry.get("location") or None
                length = entry.get("length") or None
                signed = entry.get("signed")
            else:
                unit = entry.get("units") or None
                factor = entry.get("factor")
                formula = f"factor={factor}" if factor not in (None, "") else None
                address = entry.get("memoryLocation") or None
                length = entry.get("length") or None
                signed = None
            extra = {k: v for k, v in entry.items() if not k.startswith("__")}
            extra["file"] = path.name
            batch.add_row(
                "dids_pids",
                {
                    "kind": "simos18_parameter",
                    "identifier": ident,
                    "name": name,
                    "description": (
                        f"Simos18 {path.name}: {name}"
                        + (f" @ {address}" if address else "")
                        + (f" [{unit}]" if unit else "")
                    ),
                    "brand": BRAND,
                    "scope": "simos18",
                    "header": address,
                    "ecu": "Simos18",
                    "unit": unit,
                    "formula": formula,
                    "aliases": _aliases(name, "Simos18", "Simos"),
                    "extra": extra,
                },
                source=src,
                license=LIC_UNSPECIFIED,
                confidence=CONF,
            )
            rows += 1
        _add_source(
            batch,
            data_root,
            path,
            kind="vag_yaml",
            license=LIC_UNSPECIFIED,
            title=path.name,
            notes="SimosHighSpeedLogger parameter YAML (unlicensed public GitHub)",
            records=rows,
        )
        per_file[path.name] = rows
        total += rows
    batch.stats["simos18"] = {"rows": total, "files": per_file}
    return {"rows": total, "files": per_file}


# ---------------------------------------------------------------------------
# 6d) MK60EC1 long-coding bit maps + presets (mk60ec1-longcode + builder)
# ---------------------------------------------------------------------------
def _extract_js_const_array(text: str, name: str) -> list[Any] | None:
    m = re.search(rf"const\s+{re.escape(name)}\s*=\s*(\[.*?\]);", text, re.S)
    if not m:
        return None
    raw = m.group(1)
    raw = re.sub(r",\s*([\]\}])", r"\1", raw)
    try:
        val = json.loads(raw)
        return val if isinstance(val, list) else None
    except Exception:
        return None


def _ingest_mk60(batch: NormalizedBatch, data_root: Path, ids: _IdGen) -> dict[str, Any]:
    out: dict[str, int] = {"mk60_fields": 0, "mk60_presets": 0, "bosch_options": 0, "bosch_presets": 0}
    platform = "PQ35/PQ46"

    # -- mk60ec1-longcode/index.html (LBL_FIELDS JSON + FIELD_NAMES) --------
    mk_index = data_root / "vag/wp18_deep_hunt/mk60ec1-longcode/index.html"
    if mk_index.is_file():
        text = _read_text(mk_index)
        src = _rel_key(data_root, mk_index)
        fields = _extract_js_const_array(text, "LBL_FIELDS") or []
        field_names: dict[str, str] = {}
        fm = re.search(r"const\s+FIELD_NAMES\s*=\s*\{(.*?)\};", text, re.S)
        if fm:
            for k, v in re.findall(r"'([^']+)'\s*:\s*'([^']*)'", fm.group(1)):
                field_names[k] = v
        for idx, field in enumerate(fields):
            if not isinstance(field, dict):
                continue
            byte = field.get("byte")
            mask = field.get("mask")
            bits = field.get("bits")
            ftype = field.get("type")
            options = field.get("options")
            try:
                byte_i = int(byte)
                mask_i = int(mask)
            except Exception:
                continue
            key_name = f"{byte_i}:{mask_i}"
            feature = field_names.get(key_name) or f"MK60EC1 byte {byte_i} bits {bits} ({ftype})"
            ident = ids.make(
                "proxi_coding",
                "mk60ec1_longcoding",
                f"mk60ec1:byte{byte_i}:mask0x{mask_i:02x}",
                BRAND,
                "mk60ec1_longcode",
                platform,
            )
            batch.add_row(
                "proxi_coding",
                {
                    "kind": "mk60ec1_longcoding",
                    "identifier": ident,
                    "brand": BRAND,
                    "platform": platform,
                    "scope": "mk60ec1_longcode",
                    "byte_index": byte_i,
                    "bit_mask": f"0x{mask_i:02x}",
                    "feature": feature,
                    "values_json": {
                        "bits": bits,
                        "type": ftype,
                        "options": options,
                        "field_index": idx,
                    },
                    "notes": "MK60EC1 ABS/ESP offline long-coding field map (read-only informational; coding is VIN/hardware bound)",
                    "aliases": _aliases("MK60EC1", "ABS", "ESP", "byte", bits),
                    "extra": {
                        "byte": byte_i,
                        "mask": mask_i,
                        "bits": bits,
                        "type": ftype,
                        "field_name": field_names.get(key_name),
                        "source_file": "index.html",
                    },
                },
                source=src,
                license=LIC_MIT,
                confidence=CONF,
            )
            out["mk60_fields"] += 1
        _add_source(
            batch,
            data_root,
            mk_index,
            kind="vag_html",
            license=LIC_MIT,
            title=mk_index.name,
            notes="MK60EC1 Coding Studio bit map (README declares MIT; index.html inline LBL_FIELDS)",
            records=out["mk60_fields"],
        )

    # -- mk60ec1-longcode/docs/PRESETS.md preset table ----------------------
    presets_md = data_root / "vag/wp18_deep_hunt/mk60ec1-longcode/docs/PRESETS.md"
    if presets_md.is_file():
        text = _read_text(presets_md)
        src = _rel_key(data_root, presets_md)
        header_cols: list[str] | None = None
        preset_data: dict[str, dict[str, str]] = {}
        for raw in text.splitlines():
            line = raw.strip()
            if not line.startswith("|"):
                if header_cols is not None and preset_data:
                    break
                continue
            cells = [c.strip() for c in line.strip("|").split("|")]
            if len(cells) < 2:
                continue
            if header_cols is None:
                header_cols = cells
                for col in cells[1:]:
                    if col and not set(col) <= {"-", ":", " "}:
                        preset_data.setdefault(col, {})
                continue
            if all(set(c) <= {"-", ":", " "} for c in cells):
                continue
            field_name = cells[0]
            for i, col in enumerate(header_cols[1:], start=1):
                if col in preset_data and i < len(cells):
                    preset_data[col][field_name] = cells[i]
        for preset_name, values in preset_data.items():
            if not values:
                continue
            ident = ids.make(
                "proxi_coding",
                "mk60ec1_longcoding",
                f"mk60ec1:preset:{preset_name}",
                BRAND,
                "mk60ec1_longcode",
                platform,
            )
            batch.add_row(
                "proxi_coding",
                {
                    "kind": "mk60ec1_longcoding",
                    "identifier": ident,
                    "brand": BRAND,
                    "platform": platform,
                    "scope": "mk60ec1_longcode",
                    "byte_index": None,
                    "bit_mask": None,
                    "feature": f"MK60EC1 preset: {preset_name}",
                    "values_json": values,
                    "notes": "MK60EC1 editable preset base from PRESETS.md (not factory coding; read-only informational)",
                    "aliases": _aliases("MK60EC1", "preset", preset_name),
                    "extra": {"preset": preset_name, "source_file": "docs/PRESETS.md"},
                },
                source=src,
                license=LIC_MIT,
                confidence=CONF,
            )
            out["mk60_presets"] += 1
        _add_source(
            batch,
            data_root,
            presets_md,
            kind="vag_md",
            license=LIC_MIT,
            title=presets_md.name,
            notes="MK60EC1 preset definitions (README declares MIT)",
            records=out["mk60_presets"],
        )

    # -- bosch-mk60ec1-builder/index.html byte/bit option tables + presets ---
    bosch = data_root / "vag/wp18_deep_hunt/bosch-mk60ec1-builder/index.html"
    if bosch.is_file():
        text = _read_text(bosch)
        src = _rel_key(data_root, bosch)
        table_map = [
            ("B0_RAW", "b0", 0, "0xFF", "Byte 0 platform/brakes"),
            ("B2", "b2", 2, "0xFF", "Byte 2 rear brakes"),
            ("B4", "b4", 4, "0xFF", "Byte 4 suspension/G85"),
            ("B6", "b6", 6, "0xFF", "Byte 6 drivetrain/ABS"),
            ("TORQUE", "torque", 15, "0x07", "Byte 15 torque class"),
            ("DRIVE", "drive", 15, "0xC0", "Byte 15 steering side"),
            ("BTN", "btn", 16, "0x18", "Byte 16 TCS/ASR button"),
            ("ACC", "acc", 16, "0x20", "Byte 16/17 ACC"),
            ("ESPTYPE", "esptype", 16, "0x80", "Byte 16 ESP type"),
            ("TPMS", "tpms", 16, "0x03", "Byte 16/19 TPMS"),
            ("SENS", "sens", 18, "0x0F", "Byte 18 wheel speed sensors"),
            ("ESCBTN", "escBtn", 19, "0xF0", "Byte 19 ESC button"),
        ]
        # NOYES is reused at several concrete byte/bit locations.
        noyes_rows = _extract_js_const_array(text, "NOYES") or [["0", "No", "No"], ["1", "Sì", "Yes"]]
        for field, byte_i, mask_s, feature in [
            ("escLong", 6, "0x80", "Byte 6 bit 7 ESC off long press"),
            ("cbc", 15, "0x10", "Byte 15 bit 4 CBC"),
            ("hhc", 16, "0x01", "Byte 16 bit 0 Hill Hold Control"),
            ("pla", 17, "0x01", "Byte 17 bit 0 PLA"),
            ("xds", 17, "0x08", "Byte 17 bit 3 XDS"),
            ("bsd", 19, "0x08", "Byte 19 bit 3 BSD"),
        ]:
            for row in noyes_rows:
                if not isinstance(row, list) or len(row) < 3:
                    continue
                value, label_en = str(row[0]), str(row[2] if len(row) > 2 else row[1])
                ident = ids.make(
                    "proxi_coding",
                    "mk60ec1_longcoding",
                    f"bosch:{field}:{value}",
                    BRAND,
                    "bosch_mk60ec1",
                    platform,
                )
                batch.add_row(
                    "proxi_coding",
                    {
                        "kind": "mk60ec1_longcoding",
                        "identifier": ident,
                        "brand": BRAND,
                        "platform": platform,
                        "scope": "bosch_mk60ec1",
                        "byte_index": byte_i,
                        "bit_mask": mask_s,
                        "feature": feature,
                        "values_json": {
                            "field": field,
                            "value": value,
                            "label_it": str(row[1]),
                            "label_en": label_en,
                            "table": "NOYES",
                        },
                        "notes": "Bosch MK60EC1 long-coding builder option table (GPL-3.0; read-only informational)",
                        "aliases": _aliases("MK60EC1", "Bosch", field, feature),
                        "extra": {"table": "NOYES", "field": field, "byte": byte_i, "mask": mask_s},
                    },
                    source=src,
                    license=LIC_GPL3,
                    confidence=CONF,
                )
                out["bosch_options"] += 1
        for table_name, field, byte_i, mask_s, feature_base in table_map:
            rows_tbl = _extract_js_const_array(text, table_name)
            if not rows_tbl:
                continue
            for row in rows_tbl:
                if not isinstance(row, list) or len(row) < 3:
                    continue
                value = str(row[0])
                label_it = str(row[1])
                label_en = str(row[2])
                ident = ids.make(
                    "proxi_coding",
                    "mk60ec1_longcoding",
                    f"bosch:{field}:{value}",
                    BRAND,
                    "bosch_mk60ec1",
                    platform,
                )
                batch.add_row(
                    "proxi_coding",
                    {
                        "kind": "mk60ec1_longcoding",
                        "identifier": ident,
                        "brand": BRAND,
                        "platform": platform,
                        "scope": "bosch_mk60ec1",
                        "byte_index": byte_i,
                        "bit_mask": mask_s,
                        "feature": f"{feature_base}: {label_en}",
                        "values_json": {
                            "field": field,
                            "value": value,
                            "label_it": label_it,
                            "label_en": label_en,
                            "table": table_name,
                        },
                        "notes": "Bosch MK60EC1 long-coding builder option table (GPL-3.0; read-only informational)",
                        "aliases": _aliases("MK60EC1", "Bosch", field, value),
                        "extra": {
                            "table": table_name,
                            "field": field,
                            "byte": byte_i,
                            "mask": mask_s,
                            "label_it": label_it,
                            "label_en": label_en,
                        },
                    },
                    source=src,
                    license=LIC_GPL3,
                    confidence=CONF,
                )
                out["bosch_options"] += 1
        # PRESETS in bosch builder (JS object literals; parse id/verified/it/en)
        pm = re.search(r"const\s+PRESETS\s*=\s*\[(.*?)\n\];", text, re.S)
        if pm:
            for m in re.finditer(
                r'\{\s*id:\s*"([^"]+)",\s*verified:\s*(true|false),\s*'
                r'it:\s*"([^"]*)",\s*en:\s*"([^"]*)"',
                pm.group(1),
                re.S,
            ):
                pid, verified, it_txt, en_txt = m.group(1), m.group(2) == "true", m.group(3), m.group(4)
                ident = ids.make(
                    "proxi_coding",
                    "mk60ec1_longcoding",
                    f"bosch:preset:{pid}",
                    BRAND,
                    "bosch_mk60ec1",
                    platform,
                )
                batch.add_row(
                    "proxi_coding",
                    {
                        "kind": "mk60ec1_longcoding",
                        "identifier": ident,
                        "brand": BRAND,
                        "platform": platform,
                        "scope": "bosch_mk60ec1",
                        "byte_index": None,
                        "bit_mask": None,
                        "feature": f"Bosch MK60EC1 preset: {pid}",
                        "values_json": {
                            "preset": pid,
                            "verified_on_car": verified,
                            "label_it": it_txt,
                            "label_en": en_txt,
                        },
                        "notes": "Bosch MK60EC1 builder preset (GPL-3.0; verify against vehicle hardware before use)",
                        "aliases": _aliases("MK60EC1", "Bosch", "preset", pid),
                        "extra": {"preset": pid, "verified": verified},
                    },
                    source=src,
                    license=LIC_GPL3,
                    confidence=CONF,
                )
                out["bosch_presets"] += 1
        _add_source(
            batch,
            data_root,
            bosch,
            kind="vag_html",
            license=LIC_GPL3,
            title=bosch.name,
            notes="Bosch MK60EC1 long-coding builder tables/presets (GPL-3.0 LICENSE)",
            records=out["bosch_options"] + out["bosch_presets"],
        )
    total = sum(out.values())
    batch.stats["mk60ec1"] = {"rows": total, **out}
    return {"rows": total, **out}


# ---------------------------------------------------------------------------
# 6e) TUMFTM EV UDS dataset value_overview.csv (29 MEB variables)
# ---------------------------------------------------------------------------
def _ingest_tumftm_value_overview(
    batch: NormalizedBatch, data_root: Path, ids: _IdGen
) -> dict[str, Any]:
    path = data_root / "vag/wp18_deep_hunt/tumftm-ev-uds-dataset/data/value_overview.csv"
    if not path.is_file():
        return {"rows": 0}
    src = _rel_key(data_root, path)
    rows = 0
    for r in _parse_csv_rows(path):
        vid = (r.get("value_id") or "").strip()
        var = (r.get("variable_name") or "").strip()
        name_en = (r.get("name_en") or "").strip()
        name_de = (r.get("name_de") or "").strip()
        if not (vid or var):
            continue
        ident = ids.make(
            "dids_pids",
            "meb_value_overview",
            f"{vid}:{var}" if vid else var,
            BRAND,
            "tumftm_ev_uds",
        )
        batch.add_row(
            "dids_pids",
            {
                "kind": "meb_value_overview",
                "identifier": ident,
                "name": name_en or name_de or var,
                "description": " / ".join(x for x in (name_de, name_en, var) if x),
                "brand": BRAND,
                "scope": "tumftm_ev_uds",
                "unit": (r.get("unit") or "").strip() or None,
                "formula": None,
                "min_value": (r.get("min_val") or "").strip() or None,
                "max_value": (r.get("max_val") or "").strip() or None,
                "aliases": _aliases(var, name_de, name_en, "MEB"),
                "extra": {k: (v or "").strip() for k, v in r.items()},
            },
            source=src,
            license=LIC_CC_BY_NC_4,
            confidence=CONF,
        )
        rows += 1
    _add_source(
        batch,
        data_root,
        path,
        kind="vag_csv",
        license=LIC_CC_BY_NC_4,
        title=path.name,
        notes="TUMFTM electric-vehicle-uds-dataset value_overview.csv (CC-BY-NC-4.0 LICENSE; custom academic)",
        records=rows,
    )
    batch.stats["tumftm_ev_uds"] = {"rows": rows}
    return {"rows": rows}


# ---------------------------------------------------------------------------
# Optional: ultimate-pq35-upgrades Markdown compatibility guides
# ---------------------------------------------------------------------------
def _ingest_ultimate_pq35(batch: NormalizedBatch, data_root: Path, ids: _IdGen) -> dict[str, Any]:
    base = data_root / "vag/wp18_deep_hunt/ultimate-pq35-upgrades"
    if not base.is_dir():
        return {"rows": 0}
    files = sorted(p for p in base.rglob("*") if p.is_file() and p.suffix.lower() == ".md")
    rows = 0
    for path in files:
        text = _read_text(path)
        rel = path.relative_to(base).as_posix()
        title = path.stem
        for ln in text.splitlines():
            s = ln.strip()
            if s.startswith("#"):
                t = s.lstrip("#").strip()
                if t:
                    title = t
                    break
        src = _rel_key(data_root, path)
        ident = ids.make("manuals", "vag_pq35_upgrade_guide", f"ultimate-pq35/{rel}")
        batch.add_row(
            "manuals",
            {
                "kind": "vag_pq35_upgrade_guide",
                "identifier": ident,
                "title": title,
                "path": src,
                "url": None,
                "chars": len(text),
                "keywords": {"platform": "PQ35", "repo": "ultimate-pq35-upgrades", "file": rel},
                "content": text,
                "brand": BRAND,
                "scope": "pq35_upgrades",
                "extra": {"platform": "PQ35", "rel_path": rel},
            },
            source=src,
            license=LIC_UNSPECIFIED,
            confidence=CONF,
        )
        rows += 1
        _add_source(
            batch,
            data_root,
            path,
            kind="vag_md",
            license=LIC_UNSPECIFIED,
            title=rel,
            notes="Ultimate-PQ35-Upgrades compatibility Markdown (unlicensed public GitHub)",
            records=1,
        )
    batch.stats["ultimate_pq35"] = {"rows": rows, "files": len(files)}
    return {"rows": rows}


# ---------------------------------------------------------------------------
# Main ingest entry point
# ---------------------------------------------------------------------------
def ingest(data_root: Path | str | None = None) -> NormalizedBatch:
    """Ingest all local VAG corpora into a normalized batch."""
    root = resolve_data_root(data_root)
    batch = NormalizedBatch(MODULE_NAME)
    ids = _IdGen()
    lbl = _ingest_vcds_labels(batch, root, ids)
    xpl = _ingest_xpl(batch, root, ids)
    scl = _ingest_scl(batch, root, ids)
    tumftm_ids = _ingest_tumftm_ids(batch, root, ids)
    meb = _ingest_meb_csv(batch, root, ids)
    eup = _ingest_eup_csv(batch, root, ids)
    gte = _ingest_gte_dbc(batch, root, ids)
    vw_flash = _ingest_vw_flash(batch, root, ids)
    ross = _ingest_ross_tech(batch, root, ids)
    uds_ids = _ingest_vag_uds_ids(batch, root, ids)
    kanaduchi = _ingest_kanaduchi(batch, root, ids)
    simos = _ingest_simos(batch, root, ids)
    mk60 = _ingest_mk60(batch, root, ids)
    overview = _ingest_tumftm_value_overview(batch, root, ids)
    pq35 = _ingest_ultimate_pq35(batch, root, ids)
    batch.stats["source_files"] = len(batch.sources)
    batch.stats["row_total"] = sum(batch.counts().values())
    return batch


# ---------------------------------------------------------------------------
# Selftest
# ---------------------------------------------------------------------------
def _selftest_checks(batch: NormalizedBatch, data_root: Path) -> None:
    counts = batch.counts()
    stats = batch.stats
    total = sum(counts.values())
    assert total > 0, "ingest returned zero rows"

    def table_rows(table: str, kind: str | None = None) -> int:
        rows = batch.rows.get(table, [])
        if kind is None:
            return len(rows)
        return sum(1 for r in rows if r.get("kind") == kind)

    # 1. VCDS labels / xpl / scl
    lbl = stats.get("vag_labels", {})
    lbl_total = lbl.get("total", {})
    assert lbl_total.get("files", 0) >= 521, f"label files {lbl_total.get('files')} < 521"
    vagdroid_files = lbl.get("per_repo", {}).get("vagdroid", {}).get("files", 0)
    assert vagdroid_files >= 517, f"vagdroid label files {vagdroid_files} < 517"
    meas = table_rows("dids_pids", "vag_lbl_measurement")
    assert meas >= 17000, f"measurement rows {meas} < 17000"
    coding = table_rows("proxi_coding", "vag_lbl_coding")
    adaptation = table_rows("proxi_coding", "vag_lbl_adaptation")
    assert coding + adaptation >= 4000, f"coding+adaptation {coding + adaptation} < 4000"
    xpl_rows = table_rows("proxi_coding", "vag_xpl_longcoding")
    assert stats.get("vag_xpl", {}).get("files", 0) >= 19, "xpl files < 19"
    assert xpl_rows >= 19, f"xpl rows {xpl_rows} < 19"
    scl_rows = table_rows("dids_pids", "vag_scl_scaling")
    assert stats.get("vag_scl", {}).get("files", 0) >= 4, "scl files < 4"
    assert scl_rows > 0, "scl rows == 0"

    # 2-4. MEB/EV sources
    ids_rows = table_rows("dids_pids", "vag_meb_did")
    assert ids_rows >= 211, f"tumftm ids rows {ids_rows} < 211"
    meb_rows = table_rows("dids_pids", "vag_meb_pid")
    assert meb_rows >= 193, f"meb csv rows {meb_rows} < 193"
    eup_rows = table_rows("dids_pids", "vag_eup_pid")
    assert eup_rows >= 34, f"eup rows {eup_rows} < 34"

    # 5. GTE DBC + vw-flash + ross-tech
    assert table_rows("can_messages", "dbc_message") >= 7, "dbc messages < 7"
    assert table_rows("can_messages", "dbc_signal") >= 13, "dbc signals < 13"
    assert table_rows("ecus", "vag_box_code") >= 1, "vw-flash box codes missing"
    assert table_rows("dtcs") >= 1, "dtcs missing"

    # 6. wp18 deep hunt
    assert table_rows("ecus", "vag_uds_ecu") >= 90, f"vag-uds-ids ecus {table_rows('ecus', 'vag_uds_ecu')} < 90"
    guides = table_rows("manuals", "vag_coding_guide")
    assert guides >= 205, f"kanaduchi guides {guides} < 205"
    simos = table_rows("dids_pids", "simos18_parameter")
    assert simos >= 163, f"simos params {simos} < 163"
    mk60 = table_rows("proxi_coding", "mk60ec1_longcoding")
    assert mk60 > 0, "mk60ec1 rows == 0"
    overview = table_rows("dids_pids", "meb_value_overview")
    assert overview >= 29, f"value_overview rows {overview} < 29"

    # Provenance invariants
    for table, rows in batch.rows.items():
        for row in rows:
            assert row.get("source"), f"{table} row missing source"
            assert row.get("license"), f"{table} row missing license"
            assert row.get("confidence") in ALLOWED_CONFIDENCE, f"{table} bad confidence"
            assert row.get("vehicle_verified") == 0, f"{table} vehicle_verified != 0"


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="WP18-B VAG ingestor")
    parser.add_argument("--selftest", action="store_true", help="run ingestion selftest")
    parser.add_argument("--data-root", default=None, help="override data root")
    args = parser.parse_args(argv)
    if args.selftest:
        root = resolve_data_root(args.data_root) if args.data_root else DEFAULT_DATA_ROOT
        # Exercise the same ingest() API the shared contract exposes.
        batch = ingest(root)
        checks_ok = True
        try:
            _selftest_checks(batch, root)
        except AssertionError as exc:
            checks_ok = False
            print(f"vag.selftest FAILED: {exc}", file=sys.stderr)
        summary = batch.summary()
        print(summary)
        details = {
            "vag_labels": batch.stats.get("vag_labels", {}).get("total"),
            "vag_labels_per_repo": batch.stats.get("vag_labels", {}).get("per_repo"),
            "vag_xpl": batch.stats.get("vag_xpl"),
            "vag_scl": batch.stats.get("vag_scl"),
            "tumftm_uds_ids": batch.stats.get("tumftm_uds_ids"),
            "meb_ev_can": batch.stats.get("meb_ev_can"),
            "vw_eup": batch.stats.get("vw_eup"),
            "vw_gte_contactorbox": batch.stats.get("vw_gte_contactorbox"),
            "vw_flash": batch.stats.get("vw_flash"),
            "ross_tech": batch.stats.get("ross_tech"),
            "vag_uds_ids": batch.stats.get("vag_uds_ids"),
            "kanaduchi_vwcoding": batch.stats.get("kanaduchi_vwcoding"),
            "simos18": batch.stats.get("simos18"),
            "mk60ec1": batch.stats.get("mk60ec1"),
            "tumftm_ev_uds": batch.stats.get("tumftm_ev_uds"),
            "ultimate_pq35": batch.stats.get("ultimate_pq35"),
        }
        print("stats=" + json.dumps(details, ensure_ascii=False, sort_keys=True))
        if not checks_ok:
            return 1
        total = sum(batch.counts().values())
        print(f"vag.selftest OK: rows={total} sources={len(batch.sources)}")
        return 0
    # Default: emit machine-readable JSON envelope for orchestration.
    batch = ingest(resolve_data_root(args.data_root) if args.data_root else DEFAULT_DATA_ROOT)
    print(json.dumps(batch.to_dict(), ensure_ascii=False))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
