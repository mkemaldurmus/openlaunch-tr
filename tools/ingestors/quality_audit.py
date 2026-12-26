#!/usr/bin/env python3
"""WP19 read-only data-quality audits (NOT a data ingestor).

This module is auto-discovered by ``tools/build_unified_sqlite.py`` because it
lives under ``tools/ingestors/``.  It intentionally exposes a benign
``ingest(data_root=None) -> NormalizedBatch`` stub that returns an empty
``NormalizedBatch("quality_audit")`` (zero rows, zero sources, zero
quarantine entries).  It contributes no unified SQLite rows and never writes
under ``data/``.

The useful entry points are the read-only audit functions:

* :func:`audit_skipped` — diagnoses the rows counted in
  ``RowMerger.skipped`` during a WP18-B build/sync (baseline reported:
  ``dtcs=7``, ``dids_pids=104``, ``ecus=1``).  It re-scans the exact raw
  files consumed by the skip-producing loaders without running the full
  builder or mutating any corpus bytes.
* :func:`audit_techstream` — audits ``data/toyota/gon7187-techstream`` for
  actually usable structured Techstream data (read-only; never executes any
  discovered script; parses JSON safely).  Returns a deterministic report
  with license, file/extension totals, structured artifacts, evidence and a
  clear ``usable_structured_data`` boolean.

CLI examples::

    python3 -B tools/ingestors/quality_audit.py --selftest
    python3 -B tools/ingestors/quality_audit.py --skipped-audit --json
    python3 -B tools/ingestors/quality_audit.py --techstream-audit --json

Standard library only.
"""

from __future__ import annotations

import argparse
import ast
import csv
import io
import json
import os
import re
import sys
import tempfile
import xml.etree.ElementTree as ET
from collections import Counter
from pathlib import Path
from typing import Any

try:  # package import or direct CLI execution
    from .common import NormalizedBatch, resolve_data_root
except ImportError:  # pragma: no cover - direct script execution
    sys.path.insert(0, str(Path(__file__).resolve().parent))
    from common import NormalizedBatch, resolve_data_root  # type: ignore

ROOT = Path(__file__).resolve().parents[2]
MODULE_NAME = "quality_audit"
TECHSTREAM_REL = "data/toyota/gon7187-techstream"

BASELINE_SKIPPED = {"dtcs": 7, "dids_pids": 104, "ecus": 1}

# Exact CSV specs consumed by build_unified_sqlite.load_torque_csvs().
TORQUE_CSV_SPECS = (
    "data/staged/google_sheets/volvo_p3_pids.csv",
    "data/staged/google_sheets/volvo_p3_pids__Книга_1.csv",
    "data/hyundai/elantra-cn7-pids/CN7.csv",
    "data/toyota/pids/prius-gen1-torque/nhw11.csv",
    "data/toyota/pids/prius-gen2-torque/nhw20-metric.csv",
    "data/toyota/pids/prius-gen2-torque/nhw20-us.csv",
    "data/vag/mqb-simos-logs/exportedPIDs.csv",
    "data/ev/mg-ev-obd-pid/extendedpids/MG5 EV.csv",
    "data/ev/mg-ev-obd-pid/extendedpids/MG ZS EV.csv",
    "data/ev/mg-ev-obd-pid/extendedpids/MG ZS EV (Imperial).csv",
    "data/ev/mgzsev-uk-torque-pids/MGZSEV PIDs Ver2a.csv",
    "data/ev/mgzsev-uk-torque-pids/MGZSEV PIDs Ver 3a.csv",
)

DATA_EXTENSIONS = {
    ".ddb",
    ".ct",
    ".xml",
    ".db",
    ".sqlite",
    ".sqlite3",
    ".csv",
    ".tsv",
    ".bin",
    ".dll",
    ".exe",
    ".zip",
    ".7z",
    ".rar",
    ".odx",
    ".cbf",
    ".prg",
    ".frf",
    ".json",
}
OEM_DATA_EXTENSIONS = DATA_EXTENSIONS - {".json"}

JSON_PARSE_LIMIT = 64 * 1024 * 1024


# ---------------------------------------------------------------------------
# Benign builder auto-discovery stub (NOT a data ingestor)
# ---------------------------------------------------------------------------
def ingest(data_root=None) -> NormalizedBatch:
    """Return an empty batch so the builder can auto-discover this module.

    This module is an audit/reporting tool, not a data source.  It adds no
    rows, sources or quarantine entries and deliberately ignores
    ``data_root`` (never writes anything).
    """
    return NormalizedBatch(MODULE_NAME)


# ---------------------------------------------------------------------------
# Shared read-only helpers
# ---------------------------------------------------------------------------
def _read_text(path: Path) -> str:
    try:
        return path.read_text(encoding="utf-8")
    except UnicodeDecodeError:
        return path.read_text(encoding="utf-8", errors="replace")
    except OSError:
        return ""


def _rel_data_key(path: Path, data_root: Path) -> str:
    try:
        rel = path.relative_to(data_root).as_posix()
    except ValueError:
        rel = path.name
    return "data/" + rel.lstrip("./")


def _norm_key(value: Any) -> str:
    if value is None:
        return ""
    return re.sub(r"\s+", " ", str(value).strip()).upper()


def _canonical_code(value: Any) -> str:
    s = _norm_key(value)
    if s.startswith("0X"):
        s = s[2:].strip()
    return s


def _canon_hex(value: Any) -> str:
    s = _norm_key(value)
    if s.startswith("0X"):
        s = s[2:]
    return s.replace(" ", "").replace("_", "")


def _clean_text(value: Any) -> str | None:
    if value is None:
        return None
    s = str(value).strip()
    return s if s else None


def _make_skip(
    *,
    table: str,
    loader: str,
    source: str,
    reason: str,
    disposition: str,
    recommendation: str,
    line: int | None = None,
    raw_row: str | None = None,
    key_fields: dict[str, Any] | None = None,
    quarantine_recommended: bool = False,
) -> dict[str, Any]:
    entry: dict[str, Any] = {
        "table": table,
        "loader": loader,
        "source": source,
        "reason": reason,
        "disposition": disposition,
        "quarantine_recommended": bool(quarantine_recommended),
        "recommendation": recommendation,
    }
    if line is not None:
        entry["line"] = line
    if raw_row is not None:
        entry["raw_row"] = raw_row
    if key_fields is not None:
        entry["key_fields"] = key_fields
    return entry


# ---------------------------------------------------------------------------
# RowMerger.skipped diagnosis (read-only raw-file re-scan)
# ---------------------------------------------------------------------------
def _scan_renault_dtcs(data_root: Path) -> list[dict[str, Any]]:
    """Mirror load_renault_dtcs() CanZE Spring *_Dtcs.csv skip conditions."""
    skips: list[dict[str, Any]] = []
    base = data_root / "renault/canze-plus/app/src/main/assets/Spring"
    if not base.is_dir():
        return skips
    for path in sorted(base.glob("*_Dtcs.csv")):
        rel = _rel_data_key(path, data_root)
        stem = path.name[: -len("_Dtcs.csv")]
        for lineno, raw in enumerate(_read_text(path).splitlines(), 1):
            line = raw.lstrip("\ufeff").strip()
            if not line or line.startswith("#"):
                continue
            content = line.split("#", 1)[0].strip()
            if not content:
                skips.append(
                    _make_skip(
                        table="dtcs",
                        loader="load_renault_dtcs",
                        source=rel,
                        line=lineno,
                        raw_row=raw.strip(),
                        reason="empty row after stripping # comment",
                        disposition="report_only",
                        recommendation=(
                            "Report skipped row; no recoverable DTC fields remain. "
                            "No SQLite row should be fabricated."
                        ),
                    )
                )
                continue
            try:
                fields = next(csv.reader([content]))
            except Exception:
                fields = content.split(",", 1)
            if len(fields) < 2:
                candidate_code = ""
                m = re.match(r"^([A-Za-z0-9/.,-]+)\s+", fields[0]) if fields else None
                if m:
                    candidate_code = _canonical_code(m.group(1))
                skips.append(
                    _make_skip(
                        table="dtcs",
                        loader="load_renault_dtcs",
                        source=rel,
                        line=lineno,
                        raw_row=raw.strip(),
                        reason=(
                            "CSV row has fewer than 2 fields (description separated by "
                            "space instead of comma); loader drops row"
                        ),
                        key_fields={
                            "code": candidate_code or None,
                            "brand": "dacia",
                            "scope": f"canze_spring:{stem}",
                        },
                        disposition="report_recoverable_candidate",
                        recommendation=(
                            "Report/quarantine the skipped raw row (not silent data loss); "
                            "it is a recoverable CanZE row split into code + description "
                            "by the first space, but the loader must not silently drop it."
                        ),
                        quarantine_recommended=True,
                    )
                )
                continue
            code = _canonical_code(fields[0])
            desc = _clean_text(fields[1])
            if not code or not desc:
                skips.append(
                    _make_skip(
                        table="dtcs",
                        loader="load_renault_dtcs",
                        source=rel,
                        line=lineno,
                        raw_row=raw.strip(),
                        reason="empty DTC code or description after CSV parse",
                        key_fields={
                            "code": code or None,
                            "brand": "dacia",
                            "scope": f"canze_spring:{stem}",
                        },
                        disposition="report_only",
                        recommendation="Report skipped malformed CanZE row; do not fabricate a description.",
                    )
                )
    return skips


def _scan_subaru_dtcs(data_root: Path) -> list[dict[str, Any]]:
    """Mirror load_subaru_dit_dtcs() <dtcode> placeholder skip conditions."""
    skips: list[dict[str, Any]] = []
    base = data_root / "global/subaru-dit-defs/logger"
    if not base.is_dir():
        return skips
    pat = re.compile(r"\b([PBCU][0-9A-F]{4})\b", re.IGNORECASE)
    for path in sorted(base.glob("*.xml")):
        rel = _rel_data_key(path, data_root)
        try:
            root = ET.parse(path).getroot()
        except (ET.ParseError, OSError):
            continue
        for el in root.iter("dtcode"):
            name = _clean_text(el.attrib.get("name")) or ""
            desc = _clean_text(el.attrib.get("desc")) or ""
            if pat.search(desc) or pat.search(name):
                continue
            attrs = {k: el.attrib.get(k) for k in ("id", "name", "desc", "tmpaddr", "memaddr", "bit")}
            raw_row = json.dumps(attrs, ensure_ascii=False, sort_keys=True)
            skips.append(
                _make_skip(
                    table="dtcs",
                    loader="load_subaru_dit_dtcs",
                    source=rel,
                    raw_row=raw_row,
                    reason=(
                        "no P/B/C/U + 4 hex DTC code in <dtcode> name/desc "
                        "(RomRaider list placeholder/end marker)"
                    ),
                    key_fields={
                        "code": el.attrib.get("id"),
                        "brand": "subaru",
                        "scope": "subaru_dit",
                    },
                    disposition="expected_marker",
                    recommendation=(
                        "Expected intentional skip (e.g. '(end of list, not a trouble code)' / "
                        "'Placeholder: never reports a code.'); document/whitelist as a "
                        "RomRaider list terminator, not missing DTC data. Do not quarantine."
                    ),
                )
            )
    return skips


def _scan_torque_csv_skips(data_root: Path) -> list[dict[str, Any]]:
    """Mirror parse_torque_csv() skip conditions for load_torque_csvs specs."""
    skips: list[dict[str, Any]] = []
    for rel in TORQUE_CSV_SPECS:
        # rel is "data/<...>"; data_root is <repo>/data or test temp root
        relative = rel[len("data/") :] if rel.startswith("data/") else rel
        path = data_root / relative
        if not path.is_file():
            continue
        text = _read_text(path).lstrip("\ufeff")
        lines = text.splitlines()
        try:
            reader = csv.DictReader(io.StringIO(text))
            fieldnames = reader.fieldnames
        except Exception:
            continue
        if not fieldnames:
            continue
        mapping: dict[str, str] = {}
        for f in fieldnames:
            cleaned = re.sub(r"\s+", "", str(f).strip().strip('"').lower())
            mapping[cleaned] = f
        name_col = mapping.get("name")
        pid_col = mapping.get("modeandpid") or mapping.get("pid")
        if not name_col or not pid_col:
            continue
        last_line = 1
        for row in reader:
            end_line = reader.line_num
            raw_line = "\n".join(lines[last_line:end_line]).strip()
            last_line = end_line
            name = _clean_text(row.get(name_col))
            pid = _canon_hex(row.get(pid_col))
            if name and pid and pid not in ("-", "NA", "N/A"):
                continue
            reasons: list[str] = []
            if not name:
                reasons.append("empty Name")
            if not pid:
                reasons.append("empty ModeAndPID/PID")
            elif pid in ("-", "NA", "N/A"):
                reasons.append(f"placeholder PID {pid!r}")
            key_fields = {
                "kind": "torque_pid",
                "identifier": pid or None,
                "name": name,
                "brand": None,  # per-spec brand; populated by caller summary
            }
            skips.append(
                _make_skip(
                    table="dids_pids",
                    loader="load_torque_csvs/parse_torque_csv",
                    source=rel,
                    line=end_line,
                    raw_row=raw_line,
                    reason="; ".join(reasons),
                    key_fields=key_fields,
                    disposition="expected_non_data_row",
                    recommendation=(
                        "Report as skipped source row (template/instruction, disabled/blank "
                        "or placeholder PID row); no usable Torque PID key exists. Do not "
                        "fabricate a PID. Quarantining the raw skipped row is optional for "
                        "auditability; aggregate reporting is sufficient."
                    ),
                    quarantine_recommended=False,
                )
            )
    return skips


def _scan_fiat_ecus_skips(data_root: Path) -> list[dict[str, Any]]:
    """Mirror load_fiat_ecus() compatibile_ecu.txt skip conditions."""
    skips: list[dict[str, Any]] = []
    path = data_root / "stellantis/fiat_tr/dpf-monitor/compatibile_ecu.txt"
    if not path.is_file():
        return skips
    rel = _rel_data_key(path, data_root)
    for lineno, raw in enumerate(_read_text(path).splitlines(), 1):
        line = raw.strip()
        if not line:
            continue
        if line.lower().startswith("bosch edc16c39"):
            skips.append(
                _make_skip(
                    table="ecus",
                    loader="load_fiat_ecus",
                    source=rel,
                    line=lineno,
                    raw_row=line,
                    reason="compatibility-list header line starting with 'Bosch EDC16C39'",
                    disposition="expected_marker",
                    recommendation=(
                        "Expected header skip for the EDC16C39 compatibility list; report as "
                        "documented header, not an ECU row. Do not quarantine the file."
                    ),
                )
            )
        elif "," not in line:
            skips.append(
                _make_skip(
                    table="ecus",
                    loader="load_fiat_ecus",
                    source=rel,
                    line=lineno,
                    raw_row=line,
                    reason="line has no comma delimiter required by compatibility-list loader",
                    key_fields={"kind": "edc16_compat", "identifier": _norm_key(line), "brand": None},
                    disposition="report_only",
                    recommendation=(
                        "Report malformed compatibility-list row; cannot infer brand/ECU pair "
                        "without the comma delimiter."
                    ),
                )
            )
    return skips


def _group_skips(table: str, entries: list[dict[str, Any]], baseline: int) -> dict[str, Any]:
    groups: dict[tuple[str, str], list[dict[str, Any]]] = {}
    for entry in entries:
        groups.setdefault((entry["source"], entry["loader"]), []).append(entry)
    by_source: list[dict[str, Any]] = []
    for (source, loader), items in sorted(groups.items()):
        reason_counts = Counter(item["reason"] for item in items)
        dispositions = Counter(item.get("disposition", "") for item in items)
        sample_rows = []
        for item in items[:3]:
            sample = {
                "reason": item["reason"],
                "raw_row": item.get("raw_row", ""),
            }
            if "line" in item:
                sample["line"] = item["line"]
            if "key_fields" in item:
                sample["key_fields"] = item["key_fields"]
            sample_rows.append(sample)
        by_source.append(
            {
                "source": source,
                "loader": loader,
                "count": len(items),
                "reasons": dict(sorted(reason_counts.items())),
                "dispositions": dict(sorted(dispositions.items())),
                "quarantine_recommended": any(
                    item.get("quarantine_recommended") for item in items
                ),
                "samples": sample_rows,
            }
        )
    return {
        "table": table,
        "reproduced_skipped": len(entries),
        "baseline_reported": baseline,
        "matches_baseline": len(entries) == baseline,
        "by_source": by_source,
        "recommendations": sorted({item["recommendation"] for item in entries}),
    }


def audit_skipped(data_root=None, *, include_all: bool = False) -> dict[str, Any]:
    """Reproduce and diagnose baseline RowMerger.skipped rows read-only.

    Returns a deterministic dict with per-table reproduced counts, baseline
    counts, grouped source/loader entries, reasons, representative raw rows,
    and quarantine/report recommendations.  No builder is invoked and no data
    file is modified.  ``include_all`` optionally embeds every diagnosed skip
    entry (default keeps grouped counts + representative samples).
    """
    root = resolve_data_root(data_root)
    dtcs_entries = _scan_renault_dtcs(root) + _scan_subaru_dtcs(root)
    dids_entries = _scan_torque_csv_skips(root)
    ecus_entries = _scan_fiat_ecus_skips(root)
    tables = {
        "dtcs": _group_skips("dtcs", dtcs_entries, BASELINE_SKIPPED["dtcs"]),
        "dids_pids": _group_skips("dids_pids", dids_entries, BASELINE_SKIPPED["dids_pids"]),
        "ecus": _group_skips("ecus", ecus_entries, BASELINE_SKIPPED["ecus"]),
    }
    for table, entries in (
        ("dtcs", dtcs_entries),
        ("dids_pids", dids_entries),
        ("ecus", ecus_entries),
    ):
        tables[table]["skipped_rows_total"] = len(entries)
        if include_all:
            tables[table]["entries"] = entries
    report: dict[str, Any] = {
        "audit": "wp19_skipped_rows",
        "data_root": str(root),
        "method": (
            "read-only static re-scan of the exact raw files consumed by the "
            "skip-producing built-in loaders; no full build and no ingestor "
            "batch generation"
        ),
        "baseline_reported": dict(BASELINE_SKIPPED),
        "tables": tables,
        "total_reproduced": sum(len(v) for v in (dtcs_entries, dids_entries, ecus_entries)),
        "total_baseline": sum(BASELINE_SKIPPED.values()),
        "matches_baseline": all(
            tables[t]["matches_baseline"] for t in BASELINE_SKIPPED
        ),
        "ingestor_merge_behavior": {
            "builder_function": "tools/build_unified_sqlite.py::merge_ingestor_rows",
            "counted_in_rowmerger_skipped": False,
            "note": (
                "Baseline RowMerger.skipped (dtcs=7, dids_pids=104, ecus=1) comes "
                "only from built-in loaders, not from tools/ingestors/*.py batches. "
                "merge_ingestor_rows silently `continue`s rows whose identifier/code "
                "key is empty without incrementing m.skipped; RowMerger.add itself "
                "increments skipped only when every key field is empty. New WP19 "
                "ingestors must emit non-empty key fields; this audit does not run "
                "ingestor batches."
            ),
        },
        "summary": {},
    }
    for table, info in tables.items():
        report["summary"][table] = {
            "reproduced": info["reproduced_skipped"],
            "baseline": info["baseline_reported"],
            "matches_baseline": info["matches_baseline"],
            "sources": len(info["by_source"]),
            "quarantine_recommended_sources": [
                g["source"] for g in info["by_source"] if g["quarantine_recommended"]
            ],
        }
    return report


def _format_skipped_text(report: dict[str, Any]) -> str:
    lines = [
        "quality_audit skipped-row diagnosis (read-only)",
        f"data_root: {report['data_root']}",
    ]
    for table in ("dtcs", "dids_pids", "ecus"):
        info = report["tables"][table]
        mark = "match" if info["matches_baseline"] else "DIFFERS"
        lines.append(
            f"  {table:<10} reproduced={info['reproduced_skipped']} "
            f"baseline={info['baseline_reported']} ({mark})"
        )
        for group in info["by_source"]:
            lines.append(
                f"    - {group['source']} [{group['loader']}] count={group['count']}: "
                f"{group['reasons']}"
            )
            for sample in group["samples"][:1]:
                where = f" line {sample['line']}" if "line" in sample else ""
                lines.append(f"        e.g.{where} {sample['raw_row'][:180]}")
    lines.append(
        f"total reproduced={report['total_reproduced']} "
        f"baseline={report['total_baseline']} "
        f"matches={report['matches_baseline']}"
    )
    return "\n".join(lines)


# ---------------------------------------------------------------------------
# Techstream corpus audit (read-only; never executes scanned scripts)
# ---------------------------------------------------------------------------
def _summarize_json_document(rel: str, data: Any) -> dict[str, Any]:
    summary: dict[str, Any] = {
        "path": f"{TECHSTREAM_REL}/{rel}",
        "json_type": type(data).__name__,
    }
    if isinstance(data, dict):
        keys = sorted(str(k) for k in data.keys())
        summary["top_level_keys"] = keys
        if "schema" in data:
            summary["schema"] = data.get("schema")
        ops = data.get("operations")
        if isinstance(ops, list):
            summary["operations_count"] = len(ops)
            statuses = Counter(
                str(x.get("status"))
                for x in ops
                if isinstance(x, dict) and x.get("status") is not None
            )
            summary["operation_status_counts"] = dict(sorted(statuses.items()))
        for key in ("universe", "claims", "contracts", "files", "nodes", "links", "transactions", "ecus"):
            value = data.get(key)
            if isinstance(value, list):
                summary[f"{key}_count"] = len(value)
        if "unresolved_software" in data and isinstance(data["unresolved_software"], list):
            summary["unresolved_software_count"] = len(data["unresolved_software"])
        if "source" in data:
            summary["source"] = data.get("source")
        if "built_at_commit" in data:
            summary["built_at_commit"] = data.get("built_at_commit")
        if "source_commit" in data:
            summary["source_commit"] = data.get("source_commit")
        schema = str(data.get("schema") or "")
        if schema.startswith("techstream-native-operations"):
            summary["role"] = (
                "reverse_engineering_operation_registry (hashes/RVAs/exports/claim tracking; "
                "no DTC/PID value tables)"
            )
        elif schema.startswith("techstream-no-car-coverage"):
            summary["role"] = "coverage_matrix (open/implemented feature tracking)"
        elif "nodes" in data and "links" in data:
            summary["role"] = "generated_code_graph (navigation aid, not vehicle data)"
        elif "files" in data and "source_commit" in data:
            summary["role"] = "generated_source_manifest"
        elif schema.startswith("techstream-native-replay") and data.get("source") == "authored_synthetic":
            summary["role"] = "synthetic_replay_fixture"
        else:
            summary["role"] = "other_structured_json"
    elif isinstance(data, list):
        summary["list_length"] = len(data)
        summary["role"] = "other_json_list"
    else:
        summary["role"] = "other_json_scalar"
    return summary


def _count_ast_constant_keys(path: Path, names: tuple[str, ...]) -> dict[str, int]:
    """Statically count literal int dict keys assigned/updated into ``names``."""
    counts: dict[str, set[int]] = {n: set() for n in names}
    if not path.is_file():
        return {n: 0 for n in names}
    try:
        tree = ast.parse(_read_text(path))
    except SyntaxError:
        return {n: 0 for n in names}
    for node in ast.walk(tree):
        if isinstance(node, ast.Assign):
            for target in node.targets:
                if isinstance(target, ast.Name) and target.id in counts:
                    if isinstance(node.value, ast.Dict):
                        for k in node.value.keys:
                            if isinstance(k, ast.Constant) and isinstance(k.value, int):
                                counts[target.id].add(k.value)
        if isinstance(node, ast.Call) and isinstance(node.func, ast.Attribute):
            func = node.func
            if (
                isinstance(func.value, ast.Name)
                and func.value.id in counts
                and func.attr in ("update", "setdefault")
            ):
                for arg in node.args:
                    for sub in ast.walk(arg):
                        if isinstance(sub, ast.Dict):
                            for k in sub.keys:
                                if isinstance(k, ast.Constant) and isinstance(k.value, int):
                                    counts[func.value.id].add(k.value)
    return {n: len(v) for n, v in counts.items()}


def _read_git_commit(target: Path) -> str | None:
    git = target / ".git"
    if not git.is_dir():
        return None
    head = _read_text(git / "HEAD").strip()
    if head.startswith("ref:"):
        ref = head.split(":", 1)[1].strip()
        ref_path = git / ref
        if ref_path.is_file():
            commit = _read_text(ref_path).strip()
            if commit:
                return commit
        packed = _read_text(git / "packed-refs")
        for line in packed.splitlines():
            parts = line.split()
            if len(parts) == 2 and parts[1] == ref:
                return parts[0]
        return None
    return head or None


def audit_techstream(data_root=None) -> dict[str, Any]:
    """Audit ``data/toyota/gon7187-techstream`` read-only for usable data.

    Scans file metadata, parses JSON safely (size-capped), inspects docs and
    source text statically (never imports/executes any script in the corpus)
    and returns a deterministic structured report.  The report explicitly
    states whether the repository provides usable structured data for runtime
    ingestion, or is only an external tool with authored synthetic fixtures.
    """
    root = resolve_data_root(data_root)
    target = root / "toyota/gon7187-techstream"
    report: dict[str, Any] = {
        "audit": "wp19_techstream_corpus",
        "path": TECHSTREAM_REL,
        "exists": target.is_dir(),
    }
    if not target.is_dir():
        report.update(
            {
                "classification": "MISSING",
                "usable_structured_data": False,
                "runtime_ingestion": False,
                "reason": f"directory not found: {target}",
                "evidence": [f"missing directory {TECHSTREAM_REL}"],
            }
        )
        return report

    files: list[tuple[str, int]] = []
    git_file_count = 0
    git_bytes = 0
    for dirpath, dirnames, filenames in os.walk(target, followlinks=False):
        dirnames.sort()
        rel_dir = Path(dirpath).relative_to(target).as_posix()
        if ".git" in Path(rel_dir).parts:
            continue
        for fn in sorted(filenames):
            p = Path(dirpath) / fn
            try:
                st = p.lstat()
            except OSError:
                continue
            rel = p.relative_to(target).as_posix()
            files.append((rel, st.st_size))
    # Count .git VCS metadata separately (not part of authored corpus content).
    git_dir = target / ".git"
    if git_dir.is_dir():
        for dirpath, _dirnames, filenames in os.walk(git_dir, followlinks=False):
            for fn in filenames:
                try:
                    st = (Path(dirpath) / fn).lstat()
                except OSError:
                    continue
                git_file_count += 1
                git_bytes += st.st_size
    files.sort()
    total_bytes = sum(size for _, size in files)
    ext_count: Counter[str] = Counter()
    ext_bytes: Counter[str] = Counter()
    for rel, size in files:
        ext = Path(rel).suffix.lower() or "(none)"
        ext_count[ext] += 1
        ext_bytes[ext] += size

    largest = [
        {"path": f"{TECHSTREAM_REL}/{rel}", "bytes": size}
        for rel, size in sorted(files, key=lambda item: (-item[1], item[0]))[:10]
    ]

    # License detection (LICENSE file + README mention).
    license_path = target / "LICENSE"
    license_text = _read_text(license_path)
    license_detected = False
    license_spdx = "unknown"
    license_evidence = "LICENSE file absent"
    if license_path.is_file():
        low = license_text.lower()
        if "mit license" in low and "permission is hereby granted, free of charge" in low:
            license_detected = True
            license_spdx = "MIT"
            license_evidence = (
                "LICENSE contains 'MIT License' and 'Permission is hereby granted, "
                "free of charge'"
            )
        elif "apache license" in low:
            license_detected = True
            license_spdx = "Apache-2.0"
            license_evidence = "LICENSE contains 'Apache License'"
        elif "gnu general public license" in low:
            license_detected = True
            license_spdx = "GPL"
            license_evidence = "LICENSE contains 'GNU General Public License'"
        else:
            license_detected = True
            license_spdx = "other/see LICENSE"
            license_evidence = "LICENSE file present but SPDX text not recognized"
    readme_text = _read_text(target / "README.md")
    readme_disclaimer = None
    for line in readme_text.splitlines():
        low = line.lower()
        if "does" in low and "distribute" in low and "manufacturer databases" in low:
            readme_disclaimer = line.strip()
            break
    if readme_disclaimer is None:
        for line in readme_text.splitlines():
            if "synthetic fixtures" in line.lower():
                readme_disclaimer = line.strip()
                break

    # JSON files: parse safely (size cap), summarize roles; release objects after each file.
    json_summaries: list[dict[str, Any]] = []
    json_parse_errors: list[dict[str, Any]] = []
    json_total_bytes = 0
    for rel, size in files:
        if not rel.lower().endswith(".json"):
            continue
        json_total_bytes += size
        json_path = target / rel
        if size > JSON_PARSE_LIMIT:
            json_summaries.append(
                {
                    "path": f"{TECHSTREAM_REL}/{rel}",
                    "bytes": size,
                    "parsed": False,
                    "role": "json_exceeds_size_cap",
                }
            )
            continue
        try:
            raw = json_path.read_bytes()
            data = json.loads(raw)
        except Exception as exc:  # malformed JSON is reported, never hidden
            json_parse_errors.append(
                {"path": f"{TECHSTREAM_REL}/{rel}", "error": f"{type(exc).__name__}: {exc}"}
            )
            continue
        summary = _summarize_json_document(rel, data)
        summary["bytes"] = size
        summary["parsed"] = True
        json_summaries.append(summary)
        del data, raw

    # OEM / data table files (excluding JSON summaries, which are classified separately).
    data_files = [
        {"path": f"{TECHSTREAM_REL}/{rel}", "bytes": size}
        for rel, size in files
        if Path(rel).suffix.lower() in OEM_DATA_EXTENSIONS
    ]
    artifacts_present = (target / "artifacts").exists()

    # Static evidence from specific known paths (read text only; never execute).
    external_requirements: list[dict[str, Any]] = []
    pid_catalog = target / "scripts/pid_catalog.py"
    if pid_catalog.is_file():
        text = _read_text(pid_catalog)
        if "Techstream_Data_NA/PIDGroup" in text and "artifacts/extracted/techstream-18-application" in text:
            external_requirements.append(
                {
                    "path": f"{TECHSTREAM_REL}/scripts/pid_catalog.py",
                    "evidence": (
                        "DEFAULT_ROOT points to external "
                        "artifacts/extracted/techstream-18-application/Techstream_Data_NA/PIDGroup "
                        "(.CT files); path is not bundled"
                    ),
                    "artifacts_present": artifacts_present,
                }
            )
    demo_path = target / "scripts/demo.py"
    synthetic_demo = {"path": f"{TECHSTREAM_REL}/scripts/demo.py", "present": demo_path.is_file()}
    if demo_path.is_file():
        demo_text = _read_text(demo_path)
        synthetic_demo["mentions_synthetic"] = "synthetic" in demo_text.lower()
        synthetic_demo["evidence"] = (
            "Docstring/header says it generates authored synthetic CT/DDB resources "
            "without proprietary files"
            if "synthetic" in demo_text.lower()
            else "synthetic marker not found"
        )

    embedded_code_tables: list[dict[str, Any]] = []
    diagnostics_path = target / "scripts/diagnostics.py"
    if diagnostics_path.is_file():
        counts = _count_ast_constant_keys(
            diagnostics_path, ("NUMERIC_PIDS", "COMPOUND_SIZES")
        )
        embedded_code_tables.append(
            {
                "path": f"{TECHSTREAM_REL}/scripts/diagnostics.py",
                "constants": counts,
                "standard": "SAE J1979 / OBD-II Mode 01 numeric PID scaling",
                "note": (
                    "Generic standard OBD-II scalar scaling definitions embedded in code; "
                    "not Toyota Techstream OEM PID/DTC data and already covered by OBD-II corpora."
                ),
            }
        )

    # Static DTC-like literal scan in authored .py/.md (bounded size, no large generated files).
    dtc_pat = re.compile(r"\b[PBCU][0-9A-F]{4}\b")
    dtc_hits: list[dict[str, str]] = []
    dtc_total = 0
    for rel, size in files:
        if size > 2 * 1024 * 1024:
            continue
        if Path(rel).suffix.lower() not in (".py", ".md"):
            continue
        if rel.startswith("graphify-out/"):
            continue
        text = _read_text(target / rel)
        matches = dtc_pat.findall(text)
        if not matches:
            continue
        dtc_total += len(matches)
        if len(dtc_hits) < 12:
            dtc_hits.append(
                {
                    "path": f"{TECHSTREAM_REL}/{rel}",
                    "tokens": ", ".join(sorted(set(matches))[:8]),
                }
            )

    # Decision: usable structured data only when runtime OEM/data tables exist.
    runtime_table_files = data_files
    runtime_json = [
        item
        for item in json_summaries
        if item.get("role") in ("runtime_dtc_table", "runtime_pid_table", "runtime_vehicle_table")
    ]
    usable_structured_data = bool(runtime_table_files or runtime_json)
    if usable_structured_data:
        classification = "USABLE_DATA"
    elif any(rel.endswith(".py") for rel, _ in files):
        classification = "EXTERNAL_TOOL"
    else:
        classification = "NO_USABLE_DATA"

    evidence: list[str] = [
        (
            f"content files (excluding .git): {len(files)}, {total_bytes} bytes "
            f"({total_bytes / (1024 * 1024):.2f} MiB); .git: {git_file_count} files, "
            f"{git_bytes} bytes"
        ),
        (
            "extensions: "
            + ", ".join(f"{ext}={n}" for ext, n in sorted(ext_count.items()))
        ),
        (
            f"license: {license_spdx} ({license_evidence}; file {TECHSTREAM_REL}/LICENSE)"
            if license_detected
            else "license: not detected"
        ),
        (
            "no OEM/data table files found (.ddb/.ct/.xml/.csv/.db/.sqlite/.bin/.dll/.exe/.zip/.odx/.cbf/.prg/.frf)"
            if not data_files
            else "OEM/data-like files present: "
            + ", ".join(item["path"] for item in data_files[:15])
        ),
        (
            f"artifacts/ directory {'present' if artifacts_present else 'absent'}; "
            "DDB/.CT readers expect user-supplied local data outside this repository"
        ),
        (
            f"JSON files parsed: {sum(1 for j in json_summaries if j.get('parsed'))}/"
            f"{len(json_summaries)} ({json_total_bytes} bytes); roles: "
            + ", ".join(
                f"{Path(j['path']).name}={j.get('role')}" for j in json_summaries[:12]
            )
        ),
        (
            "docs/native-operations.json is a reverse-engineering operation registry "
            "(binary SHA-256/RVA/exports/claim tracking), not DTC/PID/vehicle value tables"
            if any("native-operations" in j["path"] for j in json_summaries)
            else "native-operations registry absent"
        ),
        (
            "graphify-out is a generated AST code navigation graph/manifest, not vehicle data"
            if any("graphify-out" in j["path"] for j in json_summaries)
            else "graphify-out absent"
        ),
        (
            "examples/*.json are authored_synthetic strict replay fixtures, not recorded "
            "vehicle captures or OEM data"
            if any(j.get("role") == "synthetic_replay_fixture" for j in json_summaries)
            else "no synthetic replay JSON examples found"
        ),
        (
            f"DTC-like literals in authored .py/.md: {dtc_total} matches across "
            f"{len(dtc_hits)} sampled files; these are synthetic/demo/format examples or "
            "hex RVA false positives, not a DTC table"
        ),
    ]
    if external_requirements:
        evidence.append(external_requirements[0]["evidence"])
    if synthetic_demo.get("present"):
        evidence.append(
            f"scripts/demo.py present ({synthetic_demo.get('evidence')}); demo data is generated at runtime"
        )
    if embedded_code_tables:
        table = embedded_code_tables[0]
        evidence.append(
            f"embedded code constants: scripts/diagnostics.py NUMERIC_PIDS={table['constants']['NUMERIC_PIDS']} "
            f"COMPOUND_SIZES={table['constants']['COMPOUND_SIZES']} literal keys "
            "(standard SAE J1979 OBD-II scaling, not Toyota Techstream OEM data)"
        )
    if readme_disclaimer:
        evidence.append(f"README disclaimer: {readme_disclaimer}")

    report.update(
        {
            "file_count": len(files),
            "total_bytes": total_bytes,
            "total_mib": round(total_bytes / (1024 * 1024), 2),
            "git_file_count": git_file_count,
            "git_bytes": git_bytes,
            "total_bytes_including_git": total_bytes + git_bytes,
            "extension_counts": dict(sorted(ext_count.items())),
            "extension_bytes": {k: int(v) for k, v in sorted(ext_bytes.items())},
            "largest_files": largest,
            "license_detected": license_detected,
            "license_spdx": license_spdx,
            "license": {
                "detected": license_detected,
                "spdx": license_spdx,
                "file": f"{TECHSTREAM_REL}/LICENSE",
                "evidence": license_evidence,
            },
            "source_commit": _read_git_commit(target),
            "readme_disclaimer": readme_disclaimer,
            "json_files": json_summaries,
            "json_parse_errors": json_parse_errors,
            "oem_data_files": data_files,
            "artifacts_present": artifacts_present,
            "external_data_requirements": external_requirements,
            "synthetic_demo_generator": synthetic_demo,
            "embedded_code_tables": embedded_code_tables,
            "dtc_like_literals": {
                "total_matches": dtc_total,
                "sample_files": dtc_hits,
                "note": (
                    "Static regex matches only; demo/tests/docs use authored synthetic codes "
                    "(e.g. P0300/P0123/P0133/P0420) and B1910 in toyota_saved_ffd.py is a "
                    "hex RVA (0xB1910), not a DTC table."
                ),
            },
            "usable_structured_data": usable_structured_data,
            "runtime_ingestion": usable_structured_data,
            "classification": classification,
            "recommended_tag": "EXTERNAL_TOOL" if classification == "EXTERNAL_TOOL" else classification,
            "alternative_tag": "NO_USABLE_DATA" if classification == "EXTERNAL_TOOL" else None,
            "reason": (
                "MIT-licensed standalone Techstream-compatible Python workbench/parser; "
                "public snapshot contains authored source, docs, generated RE/code-graph "
                "metadata and synthetic fixtures only. No .ddb/.ct/OEM DTC/PID tables or "
                "recorded vehicle data are bundled; readers require user-supplied local "
                "Techstream databases under artifacts/extracted/... (absent)."
                if not usable_structured_data
                else "structured runtime data files found"
            ),
            "evidence": evidence,
        }
    )
    return report


def _format_techstream_text(report: dict[str, Any]) -> str:
    if not report.get("exists"):
        return f"quality_audit techstream: MISSING {report.get('path')} ({report.get('reason')})"
    lines = [
        "quality_audit techstream corpus (read-only)",
        f"path: {report['path']}",
        f"files: {report['file_count']} ({report['total_bytes']} bytes, {report['total_mib']} MiB; excluding .git)",
        f"license: {report['license_spdx']} (detected={report['license_detected']})",
        f"classification: {report['classification']} usable_structured_data={report['usable_structured_data']}",
        f"recommended_tag: {report['recommended_tag']}",
        f"reason: {report['reason']}",
        "evidence:",
    ]
    for item in report["evidence"]:
        lines.append(f"  - {item}")
    return "\n".join(lines)


# ---------------------------------------------------------------------------
# Self-test (fast; synthetic fixtures only)
# ---------------------------------------------------------------------------
def _tmp_dir() -> tempfile.TemporaryDirectory:
    base = "/tmp/opencode" if Path("/tmp/opencode").is_dir() else None
    return tempfile.TemporaryDirectory(prefix="quality_audit_selftest_", dir=base)


def _selftest() -> int:
    # 1) Benign builder stub contract: empty batch, no rows/sources/quarantine.
    batch = ingest()
    if not isinstance(batch, NormalizedBatch):
        raise AssertionError("ingest() must return NormalizedBatch")
    if batch.module != MODULE_NAME:
        raise AssertionError(f"bad stub module: {batch.module!r}")
    if batch.counts() or batch.sources or batch.quarantined:
        raise AssertionError("quality_audit.ingest() stub must stay empty")

    # 2) Synthetic RowMerger semantics: all-empty key increments skipped, valid key adds.
    import importlib.util

    builder_path = ROOT / "tools" / "build_unified_sqlite.py"
    spec = importlib.util.spec_from_file_location("_qa_builder_selftest", builder_path)
    if spec is None or spec.loader is None:
        raise AssertionError("cannot load builder for RowMerger selftest")
    builder = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(builder)
    m = builder.RowMerger("dtcs", ("code", "brand", "scope"), ("title",))
    m.add(("", "", ""), {"title": "dropped"}, source="data/example", confidence="imported_unverified")
    m.add(("P0100", "generic", ""), {"title": "ok"}, source="data/example", confidence="imported_unverified")
    if m.skipped != 1 or len(m.rows) != 1:
        raise AssertionError(f"RowMerger synthetic semantics mismatch: skipped={m.skipped} rows={len(m.rows)}")

    # 3) Synthetic techstream fixture: MIT license, synthetic JSON, no OEM data.
    with _tmp_dir() as td:
        data_root = Path(td)
        ts = data_root / "toyota/gon7187-techstream"
        (ts / "scripts").mkdir(parents=True)
        (ts / "examples").mkdir()
        (ts / "LICENSE").write_text(
            "MIT License\n\nCopyright (c) 2026\n\nPermission is hereby granted, free of charge, "
            "to any person obtaining a copy of this software...\n",
            encoding="utf-8",
        )
        (ts / "README.md").write_text(
            "Synthetic fixtures only; this project does not distribute manufacturer databases.\n",
            encoding="utf-8",
        )
        (ts / "scripts/demo.py").write_text(
            '"""Generate authored synthetic demo resources."""\nDEMO_DTC = "P0300"\n',
            encoding="utf-8",
        )
        (ts / "examples/diagnostic-session.json").write_text(
            json.dumps(
                {
                    "schema": "techstream-native-replay-v1",
                    "source": "authored_synthetic",
                    "ecus": ["engine"],
                    "transactions": [
                        {"ecu": "engine", "request": "0100", "response": "4100"}
                    ],
                }
            ),
            encoding="utf-8",
        )
        report = audit_techstream(data_root)
        if not report.get("exists") or report.get("file_count") != 4:
            raise AssertionError(f"synthetic techstream file count mismatch: {report.get('file_count')}")
        if report.get("license_spdx") != "MIT" or not report.get("license_detected"):
            raise AssertionError("synthetic techstream MIT license not detected")
        if report.get("usable_structured_data") is not False:
            raise AssertionError("synthetic no-data techstream should not be usable_structured_data")
        if report.get("classification") not in ("EXTERNAL_TOOL", "NO_USABLE_DATA"):
            raise AssertionError(f"unexpected classification: {report.get('classification')}")
        if not report.get("evidence"):
            raise AssertionError("techstream audit evidence empty")
        if len(report.get("json_files") or []) != 1:
            raise AssertionError("synthetic techstream JSON not parsed")
        missing = audit_techstream(Path(td) / "no-such-root")
        if missing.get("exists") is not False or missing.get("usable_structured_data") is not False:
            raise AssertionError("missing techstream audit should report exists=False")
        # An actual .ddb file toggles runtime data evidence in the classifier.
        with_data = Path(td) / "withdata"
        (with_data / "toyota/gon7187-techstream").mkdir(parents=True)
        (with_data / "toyota/gon7187-techstream/Demo.ddb").write_bytes(b"DDBCONTENT")
        ddb_report = audit_techstream(with_data)
        if ddb_report.get("usable_structured_data") is not True:
            raise AssertionError("data-like file should be detected by techstream audit")

    # 4) Synthetic skipped-row fixture (exact raw-file scanner rules).
    with _tmp_dir() as td:
        data_root = Path(td)
        spring = data_root / "renault/canze-plus/app/src/main/assets/Spring"
        spring.mkdir(parents=True)
        (spring / "ESP_Dtcs.csv").write_text(
            "P0100,MAF circuit malfunction\n"
            "E101 Lost communication with add. Display on vehicle CAN\n",
            encoding="utf-8",
        )
        sub = data_root / "global/subaru-dit-defs/logger"
        sub.mkdir(parents=True)
        (sub / "Demo.xml").write_text(
            "<dtcodes>"
            '<dtcode id="D1" name="P0100 Misfire" desc="P0100 Misfire"/>'
            '<dtcode id="D2" name="(end of list, not a trouble code)" '
            'desc="Placeholder: never reports a code."/>'
            "</dtcodes>",
            encoding="utf-8",
        )
        torque = data_root / "staged/google_sheets"
        torque.mkdir(parents=True)
        (torque / "volvo_p3_pids.csv").write_text(
            '"Name","ShortName","ModeAndPID","Equation","Min Value","Max Value","Units","Header"\n'
            '"Engine RPM","RPM","010C","(A*256+B)/4",0,8000,"rpm","7E0"\n'
            '"Blank PID","BLANK","","A",0,1,"x","7E0"\n'
            '"Rear Torque","RT","-","A",0,1,"x","7E0"\n',
            encoding="utf-8",
        )
        fiat_dir = data_root / "stellantis/fiat_tr/dpf-monitor"
        fiat_dir.mkdir(parents=True)
        (fiat_dir / "compatibile_ecu.txt").write_text(
            "Bosch EDC16C39 CF4/EOBD (engine 1.9/2.4)\nFiat,1.3 MultiJet\n",
            encoding="utf-8",
        )
        skipped = audit_skipped(data_root)
        if skipped["tables"]["dtcs"]["reproduced_skipped"] != 2:
            raise AssertionError(f"synthetic dtcs skipped={skipped['tables']['dtcs']['reproduced_skipped']}")
        if skipped["tables"]["dids_pids"]["reproduced_skipped"] != 2:
            raise AssertionError(
                f"synthetic dids_pids skipped={skipped['tables']['dids_pids']['reproduced_skipped']}"
            )
        if skipped["tables"]["ecus"]["reproduced_skipped"] != 1:
            raise AssertionError(f"synthetic ecus skipped={skipped['tables']['ecus']['reproduced_skipped']}")
        if skipped["baseline_reported"] != BASELINE_SKIPPED:
            raise AssertionError("baseline_reported changed")
        for table in ("dtcs", "dids_pids", "ecus"):
            info = skipped["tables"][table]
            grouped = sum(g["count"] for g in info["by_source"])
            if grouped != info["reproduced_skipped"]:
                raise AssertionError(f"{table}: grouped counts != reproduced count")
            if info["reproduced_skipped"] and not info["by_source"][0]["samples"]:
                raise AssertionError(f"{table}: missing representative samples")
        if skipped["matches_baseline"]:
            raise AssertionError("synthetic fixture should not claim to match real baseline")
    print(
        "quality_audit.selftest OK: stub=empty, rowmerger=checked, "
        "techstream_fixture=detected, skipped_fixture=validated"
    )
    return 0


# ---------------------------------------------------------------------------
# CLI
# ---------------------------------------------------------------------------
def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(
        description=(
            "WP19 read-only data-quality audits (skipped-row diagnosis + "
            "toyota/gon7187-techstream corpus audit). Not a data ingestor."
        )
    )
    parser.add_argument("--selftest", action="store_true", help="run fast synthetic self-tests")
    parser.add_argument("--skipped-audit", action="store_true", help="diagnose RowMerger.skipped rows")
    parser.add_argument("--techstream-audit", action="store_true", help="audit toyota/gon7187-techstream")
    parser.add_argument("--json", action="store_true", help="print JSON output")
    parser.add_argument("--data-root", default=None, help="override data root (default repo data/)")
    parser.add_argument(
        "--include-all-skips",
        action="store_true",
        help="embed every diagnosed skipped entry in skipped audit JSON",
    )
    args = parser.parse_args(argv)
    if args.selftest:
        try:
            return _selftest()
        except AssertionError as exc:
            print(f"quality_audit.selftest FAILED: {exc}", file=sys.stderr)
            return 1
    if not args.skipped_audit and not args.techstream_audit:
        parser.print_help()
        return 2
    data_root = resolve_data_root(args.data_root)
    result: dict[str, Any] = {}
    try:
        if args.techstream_audit:
            ts = audit_techstream(data_root)
            if args.skipped_audit:
                result["techstream"] = ts
            elif args.json:
                print(json.dumps(ts, indent=2, sort_keys=True, ensure_ascii=False))
                return 0
            else:
                print(_format_techstream_text(ts))
        if args.skipped_audit:
            sk = audit_skipped(data_root, include_all=args.include_all_skips)
            if args.techstream_audit:
                result["skipped"] = sk
            elif args.json:
                print(json.dumps(sk, indent=2, sort_keys=True, ensure_ascii=False))
                return 0
            else:
                print(_format_skipped_text(sk))
    except Exception as exc:  # noqa: BLE001 - report audit errors cleanly
        print(f"quality_audit: error: {exc}", file=sys.stderr)
        return 1
    if result:
        print(json.dumps(result, indent=2, sort_keys=True, ensure_ascii=False))
    return 0


if __name__ == "__main__":
    sys.exit(main())
