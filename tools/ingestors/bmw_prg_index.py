#!/usr/bin/env python3
"""WP19 BMW SGBD / PRG / INPA corpus metadata index (read-only).

Indexes two local, gitignored BMW corpora without executing anything and
without modifying upstream bytes:

1. ``data/bmw/bmw-advanced-tools/`` (~2.5 GB; BMW Standard Tools / INPA /
   EDIABAS / NCSExpert / WinKFP / NcsDummy installer tree)
   * ``.prg`` / ``.grp`` EDIABAS SGBD objects: one ``ecus`` row per SGBD
     identifier (deduplicated across ECU/EnglishEcu/INPA/Source copies) with
     embedded INFO metadata (ECU text, ORIGIN, REVISION, AUTHOR, COMMENT,
     PACKAGE, SPRACHE), file size, magic header and protocol hints.  Large
     binaries are only read in bounded windows (first 16 KiB + last 256 KiB)
     and decoded in memory with the known EDIABAS XOR-0xF7 string mask; they
     are never executed.
   * embedded SGBD job metadata blocks (``JOBNAME:`` / ``JOBCOMMENT:``):
     a bounded deterministic selection (first 24 unique jobs per SGBD) is
     indexed into ``routines`` with descriptions.
   * ``.ipo`` INPA scripts: grouped by script name across INPA/NFS/NCSExpert
     SGDAT directories into ``ecus`` (``kind='bmw_inpa_ipo'``) with path/size
     metadata only (binary content is not interpreted or executed).
   * ``.ini`` INPA/NCSExpert/EDIABAS configuration files and ``.ips`` INPA
     PABD script sources (header/module metadata) plus the README are indexed
     into ``manuals`` with bounded content summaries.

2. ``data/bmw/ediabasx-docs-sgbd/`` (~330 MB Markdown SGBD reference)
   * every ``docs/sgbd/*.md`` document is parsed into a ``manuals`` row
     (title, INFO fields, headings, job/table counts, keyword metadata and a
     bounded content summary; ``chars`` is the full document size) and a
     grounded ``ecus`` row (SGBD identifier, ECU text, INFO metadata,
     protocol/chassis hints).  ``.git/`` internals are never indexed.
   * the Markdown job index is also used for ``routines`` for the SGBDs that
     exist only in this documentation corpus (the binaries in
     bmw-advanced-tools supply the main binary-derived job metadata).

Provenance conventions follow ``tools/ingestors/common.py`` and
``tools/build_unified_sqlite.py``:

* source keys are the two aggregate, time-stable corpus directories
  (``data/bmw/bmw-advanced-tools`` and ``data/bmw/ediabasx-docs-sgbd``), which
  the unified builder hashes as directory manifest digests.  Every row keeps
  the exact repo-relative file path in ``manuals.path`` or ``extra.rel_path``.
* licenses are detected read-only from local LICENSE/README files (MIT for
  bmw-advanced-tools packaging; unspecified for ediabasx-docs-sgbd).
* every row is ``brand='bmw'``, ``confidence='imported_unverified'`` and
  ``vehicle_verified=0``.  Nothing is executed and no network is used.
"""

from __future__ import annotations

import argparse
import html
import json
import os
import re
import sys
from pathlib import Path
from typing import Any, Iterable

try:  # package import (tools.ingestors.bmw_prg_index) or direct CLI execution
    from .common import (
        ALLOWED_CONFIDENCE,
        DEFAULT_DATA_ROOT,
        NormalizedBatch,
        resolve_data_root,
        selftest_cli,
    )
except ImportError:  # pragma: no cover
    sys.path.insert(0, str(Path(__file__).resolve().parent))
    from common import (  # type: ignore
        ALLOWED_CONFIDENCE,
        DEFAULT_DATA_ROOT,
        NormalizedBatch,
        resolve_data_root,
        selftest_cli,
    )

MODULE_NAME = "bmw_prg_index"
BRAND = "bmw"
CONF = "imported_unverified"

ADV_REL = "bmw/bmw-advanced-tools"
ADV_SOURCE = "data/bmw/bmw-advanced-tools"
DOCS_REL = "bmw/ediabasx-docs-sgbd"
DOCS_SOURCE = "data/bmw/ediabasx-docs-sgbd"
SCOPE_ADV = "bmw_advanced_tools"
SCOPE_DOCS = "ediabasx_docs"

# Read-only binary window limits (bytes) and deterministic job selection cap.
HEAD_WINDOW = 16 * 1024
TAIL_WINDOW = 256 * 1024
MAX_BINARY_JOBS_PER_SGBD = 24
MAX_DESC_CHARS = 300
MAX_MANUAL_CONTENT = 2200
MAX_INI_CONTENT = 4000

XOR_MASK = 0xF7
XOR_TABLE = bytes(i ^ XOR_MASK for i in range(256))

_INFO_LABELS = (
    "ECU",
    "ORIGIN",
    "REVISION",
    "AUTHOR",
    "COMMENT",
    "PACKAGE",
    "SPRACHE",
    "ECUCOMMENT",
)
_STRUCT_INFO_RE = re.compile(
    rb"\x01\x10\x1d\x00\x18\x1d(..)([^\x00]{0,250})\x00.{0,80}?\x39\x81(..)([A-Z_]+)\x00",
    re.S,
)

_CHASSIS_RE = re.compile(r"\b(?:E|F|G|R)\d{2}\b")


# ---------------------------------------------------------------------------
# Small helpers
# ---------------------------------------------------------------------------
def _add_row(
    batch: NormalizedBatch,
    table: str,
    row: dict[str, Any],
    *,
    source: str,
    license: str,
) -> None:
    """Add a row without re-resolving the source key on every call."""
    row["source"] = source
    batch.add_row(table, row, license=license, confidence=CONF)


def _data_key(rel_from_data: str) -> str:
    rel = rel_from_data.replace("\\", "/").lstrip("/")
    return rel if rel.startswith("data/") else "data/" + rel


def _read_text(path: Path) -> str:
    return path.read_bytes().decode("utf-8", errors="replace")


def _clean_optional(value: Any, limit: int = 400) -> str | None:
    if value is None:
        return None
    s = " ".join(str(value).replace("\x00", " ").split()).strip()
    if not s or s.upper() in ("N/A", "NONE", "NULL", "-"):
        return None
    return s[:limit]


def _clean_inline(value: Any, limit: int = MAX_DESC_CHARS) -> str | None:
    if value is None:
        return None
    s = " ".join(str(value).split()).strip()
    if not s:
        return None
    return s[:limit]


def _extract_chassis(*texts: Any) -> str | None:
    found: set[str] = set()
    for text in texts:
        if not text:
            continue
        for m in _CHASSIS_RE.finditer(str(text)):
            found.add(m.group(0))
    if not found:
        return None
    return ",".join(sorted(found)[:8])


def _infer_protocol(text: str | bytes) -> tuple[str | None, dict[str, int]]:
    if isinstance(text, bytes):
        counts = {
            "UDS": text.count(b"UDS"),
            "KWP2000": text.count(b"KWP2000") + text.count(b"KWP 2000"),
            "DS2": text.count(b"DS2"),
            "DS1": text.count(b"DS1"),
        }
    else:
        counts = {
            "UDS": text.count("UDS"),
            "KWP2000": text.count("KWP2000") + text.count("KWP 2000"),
            "DS2": text.count("DS2"),
            "DS1": text.count("DS1"),
        }
    best = max(counts.values(), default=0)
    if best <= 0:
        return None, counts
    winners = [name for name, count in counts.items() if count == best]
    if len(winners) == 1:
        return winners[0], counts
    for name in ("UDS", "KWP2000", "DS2", "DS1"):
        if name in winners:
            return name, counts
    return None, counts


def _detect_license(corpus_dir: Path) -> str:
    """Detect a license from local LICENSE/README text (read-only)."""
    candidates = [
        "LICENSE",
        "LICENSE.md",
        "LICENSE.txt",
        "COPYING",
        "COPYING.md",
        "COPYING.txt",
        "NOTICE",
    ]
    for name in candidates:
        path = corpus_dir / name
        if not path.is_file():
            continue
        try:
            text = path.read_bytes()[:16384].decode("utf-8", errors="replace")
        except OSError:
            continue
        lic = _license_from_text(text)
        if lic:
            return lic
    readme = corpus_dir / "README.md"
    if readme.is_file():
        try:
            text = readme.read_bytes()[:32768].decode("utf-8", errors="replace")
        except OSError:
            text = ""
        lic = _license_from_text(text)
        if lic:
            return lic
    return "unspecified"


def _license_from_text(text: str) -> str | None:
    low = text.lower()
    if "mit license" in low or "permission is hereby granted, free of charge" in low:
        return "MIT"
    if "apache license" in low and ("version 2.0" in low or "2.0" in low):
        return "Apache-2.0"
    if "gnu general public license" in low:
        if "version 3" in low:
            return "GPL-3.0"
        if "version 2" in low:
            return "GPL-2.0"
    if "bsd 3-clause" in low or (
        "redistribution and use in source and binary forms" in low and "neither the name" in low
    ):
        return "BSD-3-Clause"
    if "bsd 2-clause" in low:
        return "BSD-2-Clause"
    if "cc0" in low:
        return "CC0-1.0"
    if "creative commons attribution-noncommercial" in low:
        return "CC-BY-NC-4.0"
    return None


def _iter_corpus_files(corpus_dir: Path) -> Iterable[tuple[str, Path]]:
    """Deterministically walk a corpus excluding .git and symlinks."""
    for dirpath, dirnames, filenames in os.walk(corpus_dir, followlinks=False):
        dirnames[:] = sorted(
            d
            for d in dirnames
            if d != ".git" and not os.path.islink(os.path.join(dirpath, d))
        )
        for filename in sorted(filenames):
            path = Path(dirpath) / filename
            if path.is_symlink():
                continue
            rel = os.path.relpath(path, corpus_dir).replace(os.sep, "/")
            yield rel, path


# ---------------------------------------------------------------------------
# 1) bmw-advanced-tools: EDIABAS PRG/GRP metadata + embedded jobs
# ---------------------------------------------------------------------------
def _sgbd_rank(rel: str) -> tuple[int, str]:
    low = rel.lower()
    if low.startswith("app/ediabas/ecu/"):
        rank = 0
    elif low.startswith("app/ediabas/englishEcu/".lower()):
        rank = 1
    elif low.startswith("app/ec-apps/inpa/sgdat/"):
        rank = 2
    elif low.startswith("app/ediabas/source/"):
        rank = 3
    else:
        rank = 4
    return rank, rel


def _magic_label(head: bytes) -> str:
    if head.startswith(b"@EDIABAS OBJECT"):
        return "@EDIABAS OBJECT"
    if head.startswith(b"PK\x03\x04"):
        return "ZIP"
    sample = head[:16]
    printable = sum(1 for b in sample if 32 <= b < 127 or b in (9, 10, 13))
    if sample and printable == len(sample):
        text = sample.decode("ascii", errors="replace").strip()
        if text:
            return text[:24]
    return "binary"


def _parse_structured_info(head_dec: bytes) -> dict[str, str]:
    found: dict[str, str] = {}
    for m in _STRUCT_INFO_RE.finditer(head_dec):
        label = m.group(4).decode("latin1", errors="replace")
        if label not in _INFO_LABELS or label in found:
            continue
        value = m.group(2).decode("latin1", errors="replace")
        cleaned = _clean_optional(value, 400)
        if cleaned is not None:
            found[label] = cleaned
    return found


def _parse_textblock_info(dec: bytes) -> dict[str, str]:
    found: dict[str, str] = {}
    m = re.search(rb"(?:^|[^\w])ECU:([^\r\n]{0,250})", dec)
    if m:
        value = _clean_optional(m.group(1).decode("latin1", errors="replace"))
        if value:
            found["ECU"] = value
    for label in _INFO_LABELS:
        if label == "ECU":
            continue
        m = re.search(
            rb"(?m)^" + label.encode("ascii") + rb":([^\r\n]{0,250})\r?$",
            dec,
        )
        if not m:
            continue
        value = _clean_optional(m.group(1).decode("latin1", errors="replace"))
        if value:
            found[label] = value
    return found


_JOB_BLOCK_RE = re.compile(
    rb"JOBNAME:([A-Za-z0-9_][A-Za-z0-9_.-]{0,79})[^\r\n]*\r?\n"
    rb"((?:JOBCOMMENT:[^\r\n]*(?:\r?\n|$))*)"
)


def _extract_embedded_jobs(
    dec: bytes, limit: int = MAX_BINARY_JOBS_PER_SGBD
) -> tuple[list[tuple[str, str | None]], int]:
    """Extract unique JOBNAME records and up to ``limit`` descriptions.

    Only the first ``limit`` unique jobs keep their JOBCOMMENT descriptions;
    the second return value is the total number of unique jobs seen so the
    bounded selection is reported honestly.
    """
    jobs: list[tuple[str, str | None]] = []
    seen: set[str] = set()
    total_seen = 0
    for m in _JOB_BLOCK_RE.finditer(dec):
        name = m.group(1).decode("ascii", errors="ignore")
        if not name or name in seen:
            continue
        seen.add(name)
        total_seen += 1
        if len(jobs) >= limit:
            continue
        desc: str | None = None
        block = m.group(2)
        if block:
            comments: list[str] = []
            for line in block.split(b"\n"):
                line = line.rstrip(b"\r")
                if not line.startswith(b"JOBCOMMENT:"):
                    continue
                text = _clean_inline(
                    line[len(b"JOBCOMMENT:") :].decode("latin1", errors="replace")
                )
                if text and sum(len(c) for c in comments) < MAX_DESC_CHARS:
                    comments.append(text)
            if comments:
                desc = " ".join(comments)[:MAX_DESC_CHARS]
        jobs.append((name, desc))
    return jobs, total_seen

def _read_sgbd_windows(path: Path) -> tuple[int, bytes, bytes, bytes]:
    """Return (size, raw_head, head_decoded, body_decoded).

    ``body_decoded`` is the whole file for small files (<= TAIL_WINDOW) and
    only the last TAIL_WINDOW bytes for larger PRG/GRP binaries.
    """
    size = path.stat().st_size
    with path.open("rb") as f:
        head = f.read(min(size, HEAD_WINDOW))
        if size <= HEAD_WINDOW:
            body = head
        elif size <= TAIL_WINDOW:
            body = head + f.read(size - len(head))
        else:
            f.seek(size - TAIL_WINDOW)
            body = f.read(TAIL_WINDOW)
    return size, head, head.translate(XOR_TABLE), body.translate(XOR_TABLE)


def _ingest_advanced_tools(batch: NormalizedBatch, data_root: Path) -> dict[str, Any]:
    corpus_dir = data_root / ADV_REL
    if not corpus_dir.is_dir():
        batch.add_quarantine(ADV_SOURCE, "corpus directory not present")
        return {"present": False}

    license_adv = _detect_license(corpus_dir)
    rows_before = sum(len(v) for v in batch.rows.values())

    prg_groups: dict[tuple[str, str], list[tuple[str, Path, int]]] = {}
    ipo_groups: dict[str, list[tuple[str, int]]] = {}
    ini_files: list[tuple[str, Path]] = []
    ips_files: list[tuple[str, Path]] = []
    total_files = 0
    total_bytes = 0

    for rel, path in _iter_corpus_files(corpus_dir):
        total_files += 1
        try:
            size = path.stat().st_size
        except OSError as exc:
            batch.add_quarantine(_data_key(f"{ADV_REL}/{rel}"), f"stat failed: {exc}")
            continue
        total_bytes += size
        suffix = path.suffix.lower()
        if suffix in (".prg", ".grp"):
            key = (suffix.lstrip("."), path.stem.upper())
            prg_groups.setdefault(key, []).append((rel, path, size))
        elif suffix == ".ipo":
            ipo_groups.setdefault(path.stem.upper(), []).append((rel, size))
        elif suffix == ".ini":
            ini_files.append((rel, path))
        elif suffix == ".ips":
            ips_files.append((rel, path))

    # ---- PRG / GRP SGBD objects -> ecus + selected jobs -> routines --------
    sgbd_ids: set[str] = set()
    adv_ecus = 0
    adv_routines = 0
    info_stats = {"header": 0, "text_block": 0, "none": 0}
    jobs_total_seen = 0
    jobs_indexed_total = 0
    seen_routine_ids: set[str] = set()

    for (kind_ext, sgbd_id), members in sorted(prg_groups.items()):
        sgbd_ids.add(sgbd_id)
        members_sorted = sorted(members, key=lambda item: _sgbd_rank(item[0]))
        primary_rel, primary_path, primary_size = members_sorted[0]
        companion_paths = [rel for rel, _, _ in members_sorted[1:]]
        total_occurrence_bytes = sum(size for _, _, size in members_sorted)

        try:
            size, raw_head, head_dec, body_dec = _read_sgbd_windows(primary_path)
        except OSError as exc:
            batch.add_quarantine(_data_key(f"{ADV_REL}/{primary_rel}"), f"read failed: {exc}")
            continue

        info = _parse_structured_info(head_dec)
        info_source = "header" if info else "none"
        if "ECU" not in info:
            tb_info = _parse_textblock_info(body_dec)
            if tb_info:
                merged = dict(tb_info)
                merged.update(info)
                info = merged
                if "ECU" in tb_info or "ORIGIN" in tb_info or "ECUCOMMENT" in tb_info:
                    info_source = "text_block"
        if info_source in info_stats:
            info_stats[info_source] += 1

        ecu_value = info.get("ECU", "").strip()
        ecu_comment = info.get("ECUCOMMENT", "").strip()
        if ecu_value and ecu_value.upper() != sgbd_id:
            name = ecu_value
        elif ecu_comment:
            name = ecu_comment
        elif ecu_value:
            name = ecu_comment or ecu_value
        else:
            name = sgbd_id
        comment = _clean_optional(info.get("COMMENT")) or _clean_optional(ecu_comment)
        chassis = _extract_chassis(name, comment, info.get("ORIGIN"))
        protocol, proto_counts = _infer_protocol(body_dec)

        selected_jobs, all_jobs_seen = _extract_embedded_jobs(
            body_dec, MAX_BINARY_JOBS_PER_SGBD
        )
        jobs_total_seen += all_jobs_seen
        jobs_indexed_total += len(selected_jobs)

        extra_info = {
            k: v
            for k, v in info.items()
            if k in _INFO_LABELS and v
        }
        extra = {
            "format": f"ediabas_sgbd_{kind_ext}",
            "sgbd": sgbd_id,
            "file_kind": kind_ext,
            "rel_path": primary_rel,
            "size": size,
            "magic": _magic_label(raw_head[:16]),
            "info": extra_info,
            "info_source": info_source,
            "comment": comment,
            "protocol_counts": proto_counts,
            "jobs_embedded_seen": all_jobs_seen,
            "jobs_indexed": len(selected_jobs),
            "jobs_limit": MAX_BINARY_JOBS_PER_SGBD,
            "jobs_truncated": all_jobs_seen > len(selected_jobs),
            "companion_paths": companion_paths,
            "file_count": len(members_sorted),
            "total_occurrence_bytes": total_occurrence_bytes,
            "analysis": "bounded_head_tail_xor_f7_strings_only; binary_never_executed",
        }
        aliases = [f"{primary_path.name}"]
        if primary_path.stem.upper() != primary_path.stem:
            aliases.append(primary_path.stem)
        if companion_paths:
            aliases.extend(sorted({Path(p).name for p in companion_paths}))
        # Dedupe aliases deterministically while preserving order.
        aliases = list(dict.fromkeys(a for a in aliases if a))

        _add_row(
            batch,
            "ecus",
            {
                "kind": f"bmw_sgbd_{kind_ext}",
                "identifier": sgbd_id,
                "name": name[:300],
                "brand": BRAND,
                "scope": SCOPE_ADV,
                "platform": chassis,
                "protocol": protocol,
                "keys": {},
                "aliases": aliases,
                "extra": extra,
            },
            source=ADV_SOURCE,
            license=license_adv,
        )
        adv_ecus += 1

        for job_name, job_desc in selected_jobs:
            job_upper = job_name.upper()
            routine_ident = f"{sgbd_id}:{job_upper}"
            if routine_ident in seen_routine_ids:
                continue
            seen_routine_ids.add(routine_ident)
            _add_row(
                batch,
                "routines",
                {
                    "kind": "bmw_sgbd_job",
                    "identifier": routine_ident,
                    "name": job_name,
                    "description": job_desc,
                    "ecu": sgbd_id,
                    "routine_id": job_name,
                    "brand": BRAND,
                    "scope": SCOPE_ADV,
                    "extra": {
                        "format": "ediabas_sgbd_embedded_job",
                        "sgbd": sgbd_id,
                        "job": job_name,
                        "rel_path": primary_rel,
                        "file_kind": kind_ext,
                        "source_metadata": "xor_f7_text_block",
                        "read_only": True,
                    },
                },
                source=ADV_SOURCE,
                license=license_adv,
            )
            adv_routines += 1

    # ---- .ipo INPA scripts -> ecus metadata rows ---------------------------
    adv_ipo = 0
    for stem_upper, occurrences in sorted(ipo_groups.items()):
        files_sorted = sorted(occurrences, key=lambda item: (len(item[0]), item[0]))
        primary_rel, primary_size = files_sorted[0]
        files_meta = [{"path": rel, "size": size} for rel, size in files_sorted]
        total_bytes_ipo = sum(size for _, size in files_sorted)
        overall = any(
            rel.lower().startswith(("app/ec-apps/inpa/sgdat/", "app/ec-apps/nfs/sgdat/", "app/ec-apps/inpa/cfgdat/"))
            for rel, _ in files_sorted
        )
        extra = {
            "format": "inpa_ipo_script",
            "script": stem_upper,
            "rel_path": primary_rel,
            "size": primary_size,
            "files": files_meta,
            "file_count": len(files_sorted),
            "total_bytes": total_bytes_ipo,
            "read_only": True,
            "analysis": "path_size_metadata_only; binary_never_executed",
        }
        if overall:
            extra["inpa_or_ncs_script_tree"] = True
        aliases = [f"{stem_upper}.ipo"]
        if stem_upper not in sgbd_ids:
            aliases.append(stem_upper)
        _add_row(
            batch,
            "ecus",
            {
                "kind": "bmw_inpa_ipo",
                "identifier": stem_upper,
                "name": stem_upper,
                "brand": BRAND,
                "scope": SCOPE_ADV,
                "keys": {},
                "aliases": aliases,
                "extra": extra,
            },
            source=ADV_SOURCE,
            license=license_adv,
        )
        adv_ipo += 1

    # ---- README manual ------------------------------------------------------
    adv_manuals = 0
    readme = corpus_dir / "README.md"
    if readme.is_file():
        try:
            text = _read_text(readme)
            headings = [
                m.group(1).strip()
                for m in re.finditer(r"(?m)^#{1,4}\s+(.+?)\s*$", text)
            ]
            content = text[:MAX_MANUAL_CONTENT]
            _add_row(
                batch,
                "manuals",
                {
                    "kind": "bmw_advanced_tools_readme",
                    "identifier": "README",
                    "title": "BMW Advanced Tools README",
                    "path": _data_key(f"{ADV_REL}/README.md"),
                    "url": None,
                    "chars": len(text),
                    "keywords": {
                        "format": "bmw_advanced_tools_readme",
                        "headings": headings[:20],
                        "heading_count": len(headings),
                    },
                    "content": content,
                    "brand": BRAND,
                    "scope": SCOPE_ADV,
                    "extra": {
                        "format": "readme_markdown",
                        "rel_path": "README.md",
                        "size": readme.stat().st_size,
                        "license_file": "LICENSE",
                    },
                },
                source=ADV_SOURCE,
                license=license_adv,
            )
            adv_manuals += 1
        except OSError as exc:
            batch.add_quarantine(_data_key(f"{ADV_REL}/README.md"), f"read failed: {exc}")

    # ---- INI configuration manuals -----------------------------------------
    adv_ini = 0
    for rel, path in sorted(ini_files):
        try:
            text = _read_text(path)
        except OSError as exc:
            batch.add_quarantine(_data_key(f"{ADV_REL}/{rel}"), f"read failed: {exc}")
            continue
        sections = [
            m.group(1).strip()
            for m in re.finditer(r"(?m)^\s*\[([^\]\r\n]+)\]\s*$", text)
        ]
        screens = sorted({s for s in sections if s.upper().startswith("SCREEN_")})
        content = text[:MAX_INI_CONTENT]
        _add_row(
            batch,
            "manuals",
            {
                "kind": "bmw_advanced_tools_ini",
                "identifier": rel,
                "title": rel,
                "path": _data_key(f"{ADV_REL}/{rel}"),
                "url": None,
                "chars": len(text),
                "keywords": {
                    "format": "inpa_ini",
                    "sections": sections[:15],
                    "section_count": len(sections),
                    "screen_count": len(screens),
                },
                "content": content,
                "brand": BRAND,
                "scope": SCOPE_ADV,
                "extra": {
                    "format": "inpa_ini",
                    "rel_path": rel,
                    "size": path.stat().st_size,
                    "section_count": len(sections),
                    "sections_sample": sections[:25],
                    "screen_count": len(screens),
                    "screens_sample": screens[:15],
                },
            },
            source=ADV_SOURCE,
            license=license_adv,
        )
        adv_ini += 1

    # ---- IPS INPA PABD script source manuals -------------------------------
    adv_ips = 0
    for rel, path in sorted(ips_files):
        try:
            text = _read_text(path)
        except OSError as exc:
            batch.add_quarantine(_data_key(f"{ADV_REL}/{rel}"), f"read failed: {exc}")
            continue
        declared: dict[str, str] = {}
        for key in ("ModulName", "Revision", "Author", "Comment", "SGFamilie"):
            m = re.search(r'(?m)^\s*string\s+' + key + r'\s*=\s*"([^"]*)"', text)
            if m and m.group(1).strip():
                declared[key] = m.group(1).strip()
        module = declared.get("ModulName")
        title = f"{module} ({Path(rel).name})" if module else Path(rel).name
        header_lines = [ln.strip() for ln in text.splitlines()[:30] if ln.strip()]
        summary = "\n".join(header_lines)[:1500]
        if declared:
            summary = (
                "PABD declarations: "
                + "; ".join(f"{k}={v}" for k, v in sorted(declared.items()))
                + "\n"
                + summary
            )
        summary = summary[:MAX_MANUAL_CONTENT]
        _add_row(
            batch,
            "manuals",
            {
                "kind": "bmw_advanced_tools_ips",
                "identifier": rel,
                "title": title,
                "path": _data_key(f"{ADV_REL}/{rel}"),
                "url": None,
                "chars": len(text),
                "keywords": {
                    "format": "inpa_pabd_ips",
                    "module": module,
                    "revision": declared.get("Revision"),
                    "sg_family": declared.get("SGFamilie"),
                },
                "content": summary,
                "brand": BRAND,
                "scope": SCOPE_ADV,
                "extra": {
                    "format": "inpa_pabd_ips",
                    "rel_path": rel,
                    "size": path.stat().st_size,
                    "declarations": declared,
                    "line_count": text.count("\n") + 1,
                },
            },
            source=ADV_SOURCE,
            license=license_adv,
        )
        adv_ips += 1

    rows_after = sum(len(v) for v in batch.rows.values())
    records = rows_after - rows_before
    batch.add_source(
        ADV_SOURCE,
        kind="bmw_advanced_tools_tree",
        title="BMW Advanced Tools (INPA/EDIABAS/NCSExpert/WinKFP/NcsDummy, SP-DATEN v67.1)",
        license=license_adv,
        notes=(
            "Local installer tree indexed read-only in bounded windows; no binary executed. "
            f"License detected from local LICENSE: {license_adv} (packaging); embedded BMW Standard "
            "Tools/SP-DATEN binaries retain their upstream BMW rights."
        ),
        records=records,
    )
    stats = {
        "present": True,
        "files_seen": total_files,
        "total_bytes": total_bytes,
        "license": license_adv,
        "sgbd_groups": len(prg_groups),
        "prg_groups": sum(1 for ext, _ in prg_groups if ext == "prg"),
        "grp_groups": sum(1 for ext, _ in prg_groups if ext == "grp"),
        "sgbd_info_sources": info_stats,
        "binary_jobs_seen": jobs_total_seen,
        "binary_jobs_indexed": jobs_indexed_total,
        "ipo_groups": len(ipo_groups),
        "ini_files": len(ini_files),
        "ips_files": len(ips_files),
        "ecus_rows": adv_ecus + adv_ipo,
        "sgbd_ecus_rows": adv_ecus,
        "ipo_ecus_rows": adv_ipo,
        "routine_rows": adv_routines,
        "manual_rows": adv_manuals + adv_ini + adv_ips,
        "ini_manual_rows": adv_ini,
        "ips_manual_rows": adv_ips,
    }
    return stats


# ---------------------------------------------------------------------------
# 2) ediabasx-docs-sgbd: Markdown SGBD reference -> manuals + ecus
# ---------------------------------------------------------------------------
def _parse_md_info_table(block: str) -> dict[str, str]:
    info: dict[str, str] = {}
    for raw_line in block.splitlines():
        line = raw_line.strip()
        if not (line.startswith("|") and line.endswith("|")):
            continue
        cells = [c.strip() for c in line.strip("|").split("|")]
        if len(cells) < 2:
            continue
        key = cells[0].strip().upper()
        if not key or key in ("FIELD", "---") or set(key) <= {"-", ":"}:
            continue
        value = html.unescape(" | ".join(cells[1:]).strip())
        value = _clean_optional(value, 500)
        if value:
            info[key] = value
    return info


def _parse_md_job_index(text: str) -> list[tuple[str, str | None]]:
    pos = text.find("### Index")
    if pos < 0:
        return []
    end = len(text)
    for marker in ("\n### ", "\n## "):
        idx = text.find(marker, pos + len("### Index"))
        if idx >= 0:
            end = min(end, idx)
    segment = text[pos:end]
    pairs: list[tuple[str, str | None]] = []
    seen: set[str] = set()
    for m in re.finditer(
        r"(?m)^-\s*\[([^\]]+)\]\(#job-[^)]*\)(?:\s*-\s*(.*?))?\s*$", segment
    ):
        job = m.group(1).strip()
        if not job or job in seen:
            continue
        seen.add(job)
        desc = _clean_optional(html.unescape(m.group(2) or ""), MAX_DESC_CHARS)
        pairs.append((job, desc))
    return pairs


def _ingest_docs_corpus(batch: NormalizedBatch, data_root: Path) -> dict[str, Any]:
    corpus_dir = data_root / DOCS_REL
    if not corpus_dir.is_dir():
        batch.add_quarantine(DOCS_SOURCE, "corpus directory not present")
        return {"present": False}

    license_docs = _detect_license(corpus_dir)
    rows_before = sum(len(v) for v in batch.rows.values())
    sgbd_dir = corpus_dir / "docs" / "sgbd"
    doc_files = (
        sorted(
            p
            for p in sgbd_dir.iterdir()
            if p.is_file() and p.suffix.lower() == ".md" and not p.is_symlink()
        )
        if sgbd_dir.is_dir()
        else []
    )

    total_chars = 0
    total_jobs = 0
    total_tables = 0
    docs_stems: set[str] = set()

    # First pass collects documented SGBD ids; we need the docs-only subset to
    # decide which Markdown job indexes feed routines (binary jobs cover the rest).
    parsed_docs: list[dict[str, Any]] = []
    for path in doc_files:
        rel = path.relative_to(corpus_dir).as_posix()
        try:
            text = _read_text(path)
        except OSError as exc:
            batch.add_quarantine(_data_key(f"{DOCS_REL}/{rel}"), f"read failed: {exc}")
            continue
        chars = len(text)
        total_chars += chars
        stem_upper = path.stem.upper()
        docs_stems.add(stem_upper)

        title_match = re.match(r"(?m)^\s*#\s+(.+?)\s*$", text)
        doc_title = title_match.group(1).strip() if title_match else path.stem

        info: dict[str, str] = {}
        info_match = re.search(r"(?m)^## INFO\s*\n(.*?)(?=^## |\Z)", text, re.S)
        if info_match:
            info = _parse_md_info_table(info_match.group(1))

        job_hdr = re.search(r"(?m)^-\s*Jobs:\s*\[(\d+)\]", text)
        table_hdr = re.search(r"(?m)^-\s*Tables:\s*\[(\d+)\]", text)
        job_pairs = _parse_md_job_index(text)
        job_count = int(job_hdr.group(1)) if job_hdr else len(job_pairs)
        table_count = int(table_hdr.group(1)) if table_hdr else 0
        total_jobs += job_count
        total_tables += table_count

        headings = [
            m.group(1).strip()
            for m in re.finditer(r"(?m)^#{1,3}\s+(.+?)\s*$", text)
        ]
        # Protocol inference from job index segment when present, else first
        # slice of the document (never inspecting or running binaries).
        idx_pos = text.find("### Index")
        if idx_pos >= 0:
            proto_segment = text[idx_pos : idx_pos + 60000]
        else:
            proto_segment = text[:20000]
        protocol, proto_counts = _infer_protocol(proto_segment)

        parsed_docs.append(
            {
                "path": path,
                "rel": rel,
                "chars": chars,
                "stem": stem_upper,
                "doc_title": doc_title,
                "info": info,
                "job_pairs": job_pairs,
                "job_count": job_count,
                "table_count": table_count,
                "headings": headings,
                "protocol": protocol,
                "proto_counts": proto_counts,
            }
        )

    # Rows are populated by _populate_docs_rows once the binary SGBD id set is
    # known (so the Markdown job index only feeds routines for docs-only ids).
    return {
        "present": True,
        "license": license_docs,
        "parsed_docs": parsed_docs,
        "rows_before": rows_before,
        "docs_stems": docs_stems,
        "total_chars": total_chars,
        "total_jobs": total_jobs,
        "total_tables": total_tables,
    }


def _populate_docs_rows(
    batch: NormalizedBatch,
    data_root: Path,
    parsed: dict[str, Any],
    binary_sgbd_ids: set[str],
    license_docs: str,
) -> dict[str, Any]:
    corpus_dir = data_root / DOCS_REL
    docs_ecus = 0
    docs_routines = 0
    docs_manuals = 0
    docs_meta_manuals = 0
    seen_routine_ids: set[str] = set()

    for doc in parsed["parsed_docs"]:
        path: Path = doc["path"]
        stem = doc["stem"]
        info = doc["info"]
        job_pairs = doc["job_pairs"]
        doc_title = doc["doc_title"]
        headings = doc["headings"]
        rel = doc["rel"]

        ecu_text = _clean_optional(info.get("ECU"), 300)
        name = ecu_text or doc_title or stem
        comment = _clean_optional(info.get("COMMENT"))
        chassis = _extract_chassis(ecu_text, comment, info.get("ORIGIN"))
        full_path_key = _data_key(f"{DOCS_REL}/{rel}")

        title = doc_title
        if ecu_text and ecu_text not in doc_title:
            title = f"{doc_title} — {ecu_text}"
        title = title[:240]

        info_clean = {
            k: v
            for k, v in info.items()
            if k in _INFO_LABELS and v
        }
        extra = {
            "format": "ediabasx_sgbd_doc",
            "rel_path": rel,
            "doc_title": doc_title,
            "info": info_clean,
            "job_count": doc["job_count"],
            "parsed_job_index_entries": len(job_pairs),
            "table_count": doc["table_count"],
            "doc_chars": doc["chars"],
            "protocol_counts": doc["proto_counts"],
            "heading_count": len(headings),
            "headings_sample": headings[:12],
        }
        aliases = list(dict.fromkeys([path.name, path.stem.lower()]))
        _add_row(
            batch,
            "ecus",
            {
                "kind": "bmw_sgbd_doc",
                "identifier": stem,
                "name": name[:300],
                "brand": BRAND,
                "scope": SCOPE_DOCS,
                "platform": chassis,
                "protocol": doc["protocol"],
                "keys": {},
                "aliases": aliases,
                "extra": extra,
            },
            source=DOCS_SOURCE,
            license=license_docs,
        )
        docs_ecus += 1

        keywords = {
            "format": "ediabasx_sgbd_doc",
            "headings": headings[:12],
            "heading_count": len(headings),
            "job_count": doc["job_count"],
            "table_count": doc["table_count"],
            "protocol": doc["protocol"],
            "language": info.get("SPRACHE"),
            "ecu": ecu_text,
        }
        summary_parts = [title]
        if info_clean:
            summary_parts.append(
                "INFO: "
                + "; ".join(f"{k}={v}" for k, v in sorted(info_clean.items()))
            )
        if headings:
            summary_parts.append("Headings: " + ", ".join(headings[:14]))
        if job_pairs:
            job_bits = []
            for job_name, job_desc in job_pairs[:8]:
                job_bits.append(f"{job_name} - {job_desc}" if job_desc else job_name)
            summary_parts.append(
                f"Jobs ({doc['job_count']}): " + "; ".join(job_bits)
            )
        content = "\n".join(summary_parts)
        if len(content) > MAX_MANUAL_CONTENT:
            content = content[:MAX_MANUAL_CONTENT].rstrip() + "..."

        _add_row(
            batch,
            "manuals",
            {
                "kind": "bmw_sgbd_doc",
                "identifier": stem,
                "title": title,
                "path": full_path_key,
                "url": None,
                "chars": doc["chars"],
                "keywords": keywords,
                "content": content,
                "brand": BRAND,
                "scope": SCOPE_DOCS,
                "extra": {
                    "format": "ediabasx_sgbd_markdown",
                    "rel_path": rel,
                    "size": path.stat().st_size,
                    "heading_count": len(headings),
                    "headings_sample": headings[:12],
                },
            },
            source=DOCS_SOURCE,
            license=license_docs,
        )
        docs_manuals += 1

        # Markdown job index -> routines only for SGBDs absent from the binary
        # corpus (avoids duplicating the binary-derived job metadata).
        if stem not in binary_sgbd_ids:
            for job_name, job_desc in job_pairs:
                ident = f"{stem}:{job_name.upper()}"
                if ident in seen_routine_ids:
                    continue
                seen_routine_ids.add(ident)
                _add_row(
                    batch,
                    "routines",
                    {
                        "kind": "bmw_sgbd_doc_job",
                        "identifier": ident,
                        "name": job_name,
                        "description": job_desc,
                        "ecu": stem,
                        "routine_id": job_name,
                        "brand": BRAND,
                        "scope": SCOPE_DOCS,
                        "extra": {
                            "format": "ediabasx_sgbd_doc_job",
                            "sgbd": stem,
                            "job": job_name,
                            "doc_rel_path": rel,
                        },
                    },
                    source=DOCS_SOURCE,
                    license=license_docs,
                )
                docs_routines += 1

    # ---- top-level / meta Markdown documentation rows -----------------------
    meta_docs = [
        ("docs/index.md", "SGBD documentation index"),
        ("docs/about.md", "What is SGBD?"),
        ("docs/summary.md", "SGBD compatibility summary"),
        ("README.md", "ediabasx-docs-sgbd README"),
        ("mkdocs.yml", "MkDocs site configuration"),
    ]
    for rel_file, default_title in meta_docs:
        path = corpus_dir / rel_file
        if not path.is_file() or path.is_symlink():
            continue
        try:
            text = _read_text(path)
        except OSError as exc:
            batch.add_quarantine(_data_key(f"{DOCS_REL}/{rel_file}"), f"read failed: {exc}")
            continue
        heading = re.search(r"(?m)^#{1,2}\s+(.+?)\s*$", text)
        title = heading.group(1).strip() if heading else default_title
        headings = [
            m.group(1).strip()
            for m in re.finditer(r"(?m)^#{1,3}\s+(.+?)\s*$", text)
        ]
        content = text[:MAX_MANUAL_CONTENT]
        _add_row(
            batch,
            "manuals",
            {
                "kind": "bmw_sgbd_docs_meta",
                "identifier": rel_file,
                "title": title,
                "path": _data_key(f"{DOCS_REL}/{rel_file}"),
                "url": None,
                "chars": len(text),
                "keywords": {
                    "format": "ediabasx_meta_doc",
                    "headings": headings[:15],
                    "heading_count": len(headings),
                },
                "content": content,
                "brand": BRAND,
                "scope": SCOPE_DOCS,
                "extra": {
                    "format": "ediabasx_meta_doc",
                    "rel_path": rel_file,
                    "size": path.stat().st_size,
                    "heading_count": len(headings),
                },
            },
            source=DOCS_SOURCE,
            license=license_docs,
        )
        docs_meta_manuals += 1

    rows_after = sum(len(v) for v in batch.rows.values())
    records = rows_after - parsed["rows_before"]
    batch.add_source(
        DOCS_SOURCE,
        kind="ediabasx_sgbd_docs_tree",
        title="EdiabasX SGBD Reference documentation (EdiabasX SGBD docs)",
        license=license_docs,
        notes=(
            "Local Markdown SGBD reference docs indexed read-only; .git excluded. "
            f"No LICENSE file/grant found -> license={license_docs}. Markdown job index used "
            "for routines for SGBDs not present in bmw-advanced-tools."
        ),
        records=records,
    )
    stats = {
        "present": True,
        "license": license_docs,
        "sgbd_doc_files": len(parsed["parsed_docs"]),
        "total_chars": parsed["total_chars"],
        "total_jobs_listed": parsed["total_jobs"],
        "total_tables_listed": parsed["total_tables"],
        "ecus_rows": docs_ecus,
        "routine_rows": docs_routines,
        "manual_rows": docs_manuals + docs_meta_manuals,
        "sgbd_manual_rows": docs_manuals,
        "meta_manual_rows": docs_meta_manuals,
        "docs_only_sgbds": sum(1 for stem in parsed["docs_stems"] if stem not in binary_sgbd_ids),
    }
    return stats


# ---------------------------------------------------------------------------
# Public API
# ---------------------------------------------------------------------------
def ingest(data_root: Path | str | None = None) -> NormalizedBatch:
    root = resolve_data_root(data_root) if data_root is not None else DEFAULT_DATA_ROOT
    batch = NormalizedBatch(MODULE_NAME)

    adv_stats = _ingest_advanced_tools(batch, root)
    binary_sgbd_ids: set[str] = set()
    # Collect PRG/GRP SGBD ids from the rows just produced (avoids rescanning).
    for row in batch.rows["ecus"]:
        if row.get("kind") in ("bmw_sgbd_prg", "bmw_sgbd_grp"):
            binary_sgbd_ids.add(str(row.get("identifier", "")))

    parsed_docs = _ingest_docs_corpus(batch, root)
    if parsed_docs.get("present"):
        docs_stats = _populate_docs_rows(
            batch,
            root,
            parsed_docs,
            binary_sgbd_ids,
            str(parsed_docs["license"]),
        )
    else:
        docs_stats = {"present": False}

    batch.stats["advanced_tools"] = adv_stats
    batch.stats["ediabasx_docs"] = docs_stats
    batch.stats["row_total"] = sum(batch.counts().values())
    return batch


# ---------------------------------------------------------------------------
# Selftest
# ---------------------------------------------------------------------------
def _selftest_checks(batch: NormalizedBatch, data_root: Path) -> None:
    rows = batch.rows
    counts = batch.counts()
    stats = batch.stats
    ecus = rows["ecus"]
    routines = rows["routines"]
    manuals = rows["manuals"]

    def kind_count(table_rows: list[dict], kind: str, source: str | None = None) -> int:
        return sum(
            1
            for r in table_rows
            if r.get("kind") == kind and (source is None or r.get("source") == source)
        )

    adv_ecus = sum(1 for r in ecus if r.get("source") == ADV_SOURCE)
    docs_ecus = sum(1 for r in ecus if r.get("source") == DOCS_SOURCE)
    adv_routines = sum(1 for r in routines if r.get("source") == ADV_SOURCE)
    docs_routines = sum(1 for r in routines if r.get("source") == DOCS_SOURCE)
    adv_manuals = sum(1 for r in manuals if r.get("source") == ADV_SOURCE)
    docs_manuals = sum(1 for r in manuals if r.get("source") == DOCS_SOURCE)

    sgbd_prg = kind_count(ecus, "bmw_sgbd_prg", ADV_SOURCE)
    sgbd_grp = kind_count(ecus, "bmw_sgbd_grp", ADV_SOURCE)
    inpa_ipo = kind_count(ecus, "bmw_inpa_ipo", ADV_SOURCE)
    sgbd_jobs = kind_count(routines, "bmw_sgbd_job", ADV_SOURCE)
    docs_only_jobs = kind_count(routines, "bmw_sgbd_doc_job", DOCS_SOURCE)
    ini_manuals = kind_count(manuals, "bmw_advanced_tools_ini", ADV_SOURCE)
    ips_manuals = kind_count(manuals, "bmw_advanced_tools_ips", ADV_SOURCE)
    doc_sgbd_manuals = kind_count(manuals, "bmw_sgbd_doc", DOCS_SOURCE)
    doc_meta_manuals = kind_count(manuals, "bmw_sgbd_docs_meta", DOCS_SOURCE)

    print("BMW PRG/SGBD index selftest breakdown:")
    print(
        f"  counts: ecus={counts.get('ecus', 0)} routines={counts.get('routines', 0)} "
        f"manuals={counts.get('manuals', 0)} sources={len(batch.sources)}"
    )
    print(
        f"  advanced-tools: ecus={adv_ecus} (prg={sgbd_prg} grp={sgbd_grp} ipo={inpa_ipo}) "
        f"routines={adv_routines} (embedded_jobs={sgbd_jobs}) manuals={adv_manuals} "
        f"(ini={ini_manuals} ips={ips_manuals})"
    )
    print(
        f"  ediabasx-docs: ecus={docs_ecus} routines={docs_routines} "
        f"(docs_only_jobs={docs_only_jobs}) manuals={docs_manuals} "
        f"(sgbd_docs={doc_sgbd_manuals} meta={doc_meta_manuals})"
    )
    print(
        f"  advanced stats: sgbd_groups={stats.get('advanced_tools', {}).get('sgbd_groups')} "
        f"info_sources={stats.get('advanced_tools', {}).get('sgbd_info_sources')} "
        f"binary_jobs_seen={stats.get('advanced_tools', {}).get('binary_jobs_seen')}"
    )
    print(
        f"  docs stats: files={stats.get('ediabasx_docs', {}).get('sgbd_doc_files')} "
        f"jobs_listed={stats.get('ediabasx_docs', {}).get('total_jobs_listed')} "
        f"tables_listed={stats.get('ediabasx_docs', {}).get('total_tables_listed')}"
    )

    # ---- nonzero coverage in all requested tables + both corpora -----------
    assert counts.get("ecus", 0) > 0, "ecus table is empty"
    assert counts.get("routines", 0) > 0, "routines table is empty"
    assert counts.get("manuals", 0) > 0, "manuals table is empty"
    assert adv_ecus > 0 and adv_routines > 0 and adv_manuals > 0, (
        f"advanced-tools corpus incomplete: ecus={adv_ecus} routines={adv_routines} manuals={adv_manuals}"
    )
    assert docs_ecus > 0 and docs_routines > 0 and docs_manuals > 0, (
        f"ediabasx-docs corpus incomplete: ecus={docs_ecus} routines={docs_routines} manuals={docs_manuals}"
    )
    assert sgbd_prg >= 1700, f"sgbd prg ecus {sgbd_prg} < 1700"
    assert sgbd_grp >= 400, f"sgbd grp ecus {sgbd_grp} < 400"
    assert inpa_ipo >= 1700, f"inpa ipo ecus {inpa_ipo} < 1700"
    assert sgbd_jobs >= 20000, f"advanced embedded job routines {sgbd_jobs} < 20000"
    assert docs_only_jobs >= 5000, f"docs-only job routines {docs_only_jobs} < 5000"
    assert ini_manuals >= 500, f"ini manuals {ini_manuals} < 500"
    assert ips_manuals >= 80, f"ips manuals {ips_manuals} < 80"
    assert doc_sgbd_manuals >= 2400, f"sgbd doc manuals {doc_sgbd_manuals} < 2400"
    assert doc_meta_manuals >= 4, f"docs meta manuals {doc_meta_manuals} < 4"
    assert counts.get("ecus", 0) >= 6000, f"ecus total {counts.get('ecus', 0)} < 6000"
    assert counts.get("routines", 0) >= 40000, f"routines total {counts.get('routines', 0)} < 40000"
    assert counts.get("manuals", 0) >= 3000, f"manuals total {counts.get('manuals', 0)} < 3000"

    # ---- provenance + source registry invariants ----------------------------
    expected_sources = {ADV_SOURCE, DOCS_SOURCE}
    assert set(batch.sources) == expected_sources, f"unexpected sources: {sorted(batch.sources)}"
    for key in sorted(expected_sources):
        entry = batch.sources[key]
        assert entry["path"] == key, f"source path mismatch {entry['path']!r} != {key!r}"
        assert (Path(data_root) / key[len("data/") :]).is_dir(), f"source dir missing: {key}"
        assert entry["records"] > 0, f"source {key} records == 0"
    assert batch.sources[ADV_SOURCE]["license"] == "MIT", (
        f"advanced-tools license {batch.sources[ADV_SOURCE]['license']!r} != 'MIT'"
    )
    assert batch.sources[DOCS_SOURCE]["license"] == "unspecified", (
        f"ediabasx docs license {batch.sources[DOCS_SOURCE]['license']!r} != 'unspecified'"
    )
    expected_license = {
        ADV_SOURCE: batch.sources[ADV_SOURCE]["license"],
        DOCS_SOURCE: batch.sources[DOCS_SOURCE]["license"],
    }
    for table, table_rows in rows.items():
        for row in table_rows:
            src = row.get("source")
            assert src in expected_sources, f"{table} unregistered source {src!r}"
            assert str(src).startswith("data/"), f"{table} non-repo-relative source {src!r}"
            assert row.get("brand") == BRAND, f"{table} brand {row.get('brand')!r} != 'bmw'"
            assert row.get("license") == expected_license[str(src)], (
                f"{table} unexpected license {row.get('license')!r} for source {src}"
            )
            assert row.get("confidence") in ALLOWED_CONFIDENCE, f"{table} bad confidence"
            assert row.get("confidence") == CONF, f"{table} confidence {row.get('confidence')!r}"
            assert row.get("vehicle_verified") == 0, f"{table} vehicle_verified != 0"
            assert ".git/" not in str(row.get("path") or ""), f"{table} leaked .git path"
    for row in manuals:
        rel = str(row.get("path") or "")
        assert rel.startswith("data/"), f"manual missing repo-relative path: {rel!r}"
        assert (Path(data_root) / rel[len("data/") :]).is_file(), f"manual path missing: {rel}"

    # ---- sensible metadata examples -----------------------------------------
    ecu_by_key = {
        (r.get("kind"), r.get("identifier"), r.get("scope")): r for r in ecus
    }
    adv_example = ecu_by_key.get(("bmw_sgbd_prg", "00CBX36_10", SCOPE_ADV))
    assert adv_example is not None, "missing advanced-tools example 00CBX36_10"
    adv_extra = json.loads(adv_example["extra"])
    assert "Spezial SGBD" in str(adv_example.get("name")), (
        f"unexpected 00CBX36_10 name: {adv_example.get('name')!r}"
    )
    assert adv_extra.get("info", {}).get("REVISION") == "2.15", (
        f"00CBX36_10 revision: {adv_extra.get('info')}"
    )
    assert adv_extra.get("size", 0) > 300000, "00CBX36_10 size metadata missing"
    assert adv_extra.get("magic") == "@EDIABAS OBJECT", (
        f"00CBX36_10 magic: {adv_extra.get('magic')!r}"
    )
    assert adv_extra.get("jobs_indexed", 0) > 0, "00CBX36_10 jobs not indexed"
    adv_routine = next(
        (r for r in routines if r.get("identifier") == "00CBX36_10:INFO"),
        None,
    )
    assert adv_routine is not None, "missing 00CBX36_10:INFO routine"
    assert adv_routine.get("routine_id") == "INFO", "routine_id mismatch"
    assert adv_routine.get("description"), "00CBX36_10:INFO description missing"
    ipos = [
        r for r in ecus
        if r.get("kind") == "bmw_inpa_ipo" and r.get("identifier") == "001MVD1722"
    ]
    assert ipos, "missing INPA .ipo metadata example 001MVD1722"
    ipo_extra = json.loads(ipos[0]["extra"])
    assert ipo_extra.get("file_count", 0) >= 1 and ipo_extra.get("total_bytes", 0) > 0, (
        "001MVD1722 .ipo path metadata missing"
    )

    doc_example = ecu_by_key.get(("bmw_sgbd_doc", "DME8FF_R", SCOPE_DOCS))
    assert doc_example is not None, "missing docs example DME8FF_R"
    doc_extra = json.loads(doc_example["extra"])
    assert doc_extra.get("info", {}).get("ECU") == "Motorelektronik DME8xx", (
        f"DME8FF_R ECU: {doc_extra.get('info')}"
    )
    assert doc_extra.get("info", {}).get("REVISION") == "55.000", (
        f"DME8FF_R revision: {doc_extra.get('info')}"
    )
    assert doc_extra.get("job_count") == 193, f"DME8FF_R job_count: {doc_extra.get('job_count')}"
    assert doc_extra.get("table_count") == 725, f"DME8FF_R table_count: {doc_extra.get('table_count')}"
    doc_manual = next(
        (
            r for r in manuals
            if r.get("kind") == "bmw_sgbd_doc"
            and r.get("identifier") == "DME8FF_R"
        ),
        None,
    )
    assert doc_manual is not None, "missing DME8FF_R manual row"
    assert str(doc_manual.get("path")).endswith("/docs/sgbd/dme8ff_r.md"), (
        f"DME8FF_R manual path: {doc_manual.get('path')}"
    )
    assert int(doc_manual.get("chars", 0)) > 1000000, "DME8FF_R manual chars too small"
    doc_keywords = json.loads(doc_manual["keywords"])
    assert doc_keywords.get("job_count") == 193, f"DME8FF_R keywords: {doc_keywords}"
    assert doc_keywords.get("headings"), "DME8FF_R headings not indexed"
    assert "Motorelektronik DME8xx" in str(doc_manual.get("content")), (
        "DME8FF_R content summary lacks INFO ECU"
    )
    meta_manual = next(
        (
            r for r in manuals
            if r.get("kind") == "bmw_sgbd_docs_meta"
            and str(r.get("path")).endswith("/docs/index.md")
        ),
        None,
    )
    assert meta_manual is not None, "missing docs/index.md meta manual"
    assert int(meta_manual.get("chars", 0)) > 100000, "docs/index.md chars too small"
    ini_example = next(
        (
            r for r in manuals
            if r.get("kind") == "bmw_advanced_tools_ini"
            and str(r.get("path")).endswith("/INPA/SGDAT/ABGAS.ini")
        ),
        None,
    )
    assert ini_example is not None, "missing INPA ABGAS.ini manual"
    assert "SCREEN_s_info" in str(ini_example.get("content")), (
        "ABGAS.ini content metadata missing screen sections"
    )
    assert doc_example.get("protocol") in ("UDS", "KWP2000", "DS2", "DS1", None), (
        f"unexpected protocol for DME8FF_R: {doc_example.get('protocol')!r}"
    )
    print("bmw_prg_index.selftest assertions OK")


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="WP19 BMW PRG/SGBD read-only index ingestor")
    parser.add_argument("--selftest", action="store_true", help="ingest real local corpora and assert checks")
    parser.add_argument("--json", action="store_true", help="print batch counts/stats as JSON")
    parser.add_argument("--data-root", default=None, help="override data root (non-selftest)")
    args = parser.parse_args(argv)
    if args.selftest:
        return selftest_cli(ingest, MODULE_NAME, _selftest_checks)
    root = resolve_data_root(args.data_root) if args.data_root else DEFAULT_DATA_ROOT
    batch = ingest(root)
    if args.json:
        print(
            json.dumps(
                {
                    "module": MODULE_NAME,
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
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
