#!/usr/bin/env python3
"""Permanent local hidden-command scanner (WP32).

Scans BOTH structured data files and source/doc files under ``data/`` for
embedded active diagnostic byte patterns such as ``31 01 20 1A``,
``AE 1C 80`` or ``2E F1 90`` that sit next to a diagnostic keyword (DPF, FAP,
IMA, injector, oil, BMS, EPB, EGR, ABS, bleed, PROXI, SRI, WIV, throttle, SAS,
actuator), then cross-checks every match against the unified SQLite
``routines`` and ``proxi_coding`` tables.

Files under ``.venv``, ``test_tools`` and ``.git`` are skipped.  The audit is
stdlib-only, read-only on ``data/`` and the SQLite DB, deterministic, and
writes ``docs/LOCAL_HIDDEN_COMMANDS_AUDIT.md``.

Usage::

    python3 -B tools/audit_local_hidden_routines.py
    python3 -B tools/audit_local_hidden_routines.py --check   # fail on drift
"""

from __future__ import annotations

import argparse
import bisect
import json
import os
import re
import sqlite3
import sys
import time
from collections import Counter, defaultdict
from datetime import datetime, timezone
from pathlib import Path
from typing import Any

ROOT = Path(__file__).resolve().parent.parent
DATA = ROOT / "data"
DB_PATH = DATA / "openlaunch_unified.sqlite"
REPORT_PATH = ROOT / "docs" / "LOCAL_HIDDEN_COMMANDS_AUDIT.md"

# Required active diagnostic byte pattern (service + two hex bytes).
HEX_PATTERN = re.compile(
    rb"\b(?:31|2E|2F|30|3B|AE)\s+[0-9A-F]{2}\s+[0-9A-F]{2}\b",
    re.IGNORECASE,
)
# Same 3-byte pattern in compact/unspaced form (for SQLite coverage checks).
HEX_COMPACT_PATTERN = re.compile(
    rb"(?<![0-9A-F])(?:31|2E|2F|30|3B|AE)[0-9A-F]{4}(?![0-9A-F])",
    re.IGNORECASE,
)
KEYWORD_PATTERN = re.compile(
    rb"(?:dpf|fap|ima|injector|oil|bms|epb|egr|abs|bleed|proxi|sri|wiv|"
    rb"throttle|sas|actuator)",
    re.IGNORECASE,
)
KEYWORD_WORDS = (
    "dpf", "fap", "ima", "injector", "oil", "bms", "epb", "egr", "abs",
    "bleed", "proxi", "sri", "wiv", "throttle", "sas", "actuator",
)

# Structured-data text extensions + the explicit source/doc set.
STRUCTURED_TEXT_EXTENSIONS = {
    ".json", ".jsonl", ".ndjson", ".csv", ".tsv", ".tab", ".xml", ".yaml",
    ".yml", ".dbc", ".lbl", ".sql",
}
SOURCE_DOC_EXTENSIONS = {
    ".kt", ".py", ".c", ".cpp", ".h", ".rs", ".ts", ".js", ".md", ".txt",
}
SCAN_EXTENSIONS = STRUCTURED_TEXT_EXTENSIONS | SOURCE_DOC_EXTENSIONS
SKIP_DIR_NAMES = {".git", ".venv", "test_tools", "__pycache__"}
CONTEXT_BYTES = 400


def _rel(path: Path, data_root: Path) -> str:
    try:
        return "data/" + path.resolve().relative_to(data_root.resolve()).as_posix()
    except Exception:
        return "data/" + path.relative_to(data_root).as_posix()


def _clean_snippet(raw: bytes, limit: int = 180) -> str:
    text = raw.decode("utf-8", errors="replace")
    text = re.sub(r"\s+", " ", text).strip()
    if len(text) > limit:
        text = text[: limit - 3].rstrip() + "..."
    return text


def _line_snippet(data: bytes, start: int, end: int, limit: int = 180) -> str:
    lo = data.rfind(b"\n", 0, start)
    lo = 0 if lo < 0 else lo + 1
    hi = data.find(b"\n", end)
    hi = len(data) if hi < 0 else hi
    snippet = _clean_snippet(data[lo:hi], limit)
    if not snippet:
        snippet = _clean_snippet(data[max(0, start - 60) : min(len(data), end + 60)], limit)
    return snippet


def _keyword_from_window(window: bytes) -> str:
    m = KEYWORD_PATTERN.search(window)
    if not m:
        return ""
    return m.group(0).decode("ascii", errors="replace").lower()


def scan_files(data_root: Path = DATA) -> tuple[list[dict[str, Any]], dict[str, Any]]:
    """Scan data_root for diagnostic byte patterns paired with keywords."""
    findings: list[dict[str, Any]] = []
    scanned_files = 0
    scanned_bytes = 0
    skipped_files = 0
    errors: list[str] = []
    max_scanned_mtime_ns = 0

    paths: list[Path] = []
    for dirpath, dirnames, filenames in os.walk(data_root, followlinks=False):
        dirnames[:] = sorted(
            d for d in dirnames
            if d not in SKIP_DIR_NAMES and not os.path.islink(os.path.join(dirpath, d))
        )
        for filename in sorted(filenames):
            p = Path(dirpath) / filename
            if p.suffix.lower() not in SCAN_EXTENSIONS:
                continue
            if p.is_symlink() or not p.is_file():
                continue
            paths.append(p)

    for path in paths:
        rel = _rel(path, data_root)
        try:
            st = path.stat()
            max_scanned_mtime_ns = max(max_scanned_mtime_ns, st.st_mtime_ns)
            data = path.read_bytes()
        except OSError as exc:
            skipped_files += 1
            errors.append(f"{rel}: {exc}")
            continue
        scanned_files += 1
        scanned_bytes += len(data)
        matches = list(HEX_PATTERN.finditer(data))
        if not matches:
            continue
        newline_positions: list[int] | None = None
        for m in matches:
            start, end = m.start(), m.end()
            lo = max(0, start - CONTEXT_BYTES)
            hi = min(len(data), end + CONTEXT_BYTES)
            window = data[lo:hi]
            kw = _keyword_from_window(window)
            if not kw:
                continue
            sig_raw = re.sub(rb"\s+", b" ", m.group(0)).decode("ascii", errors="replace").upper()
            if newline_positions is None:
                newline_positions = [i for i, b in enumerate(data) if b == 10]
            line_no = bisect.bisect_right(newline_positions, start) + 1
            findings.append(
                {
                    "file": rel,
                    "line": line_no,
                    "signature": sig_raw,
                    "keyword": kw,
                    "snippet": _line_snippet(data, start, end),
                    "ext": path.suffix.lower(),
                    "fmt": "structured" if path.suffix.lower() in STRUCTURED_TEXT_EXTENSIONS else "source_doc",
                }
            )
    stats = {
        "scanned_files": scanned_files,
        "scanned_bytes": scanned_bytes,
        "skipped_files": skipped_files,
        "errors": errors,
        "max_scanned_mtime_ns": max_scanned_mtime_ns,
    }
    return findings, stats


def load_sqlite_coverage(db_path: Path = DB_PATH) -> tuple[set[str], dict[str, Any]]:
    """Extract spaced 3-byte diagnostic signatures present in routines/proxi_coding."""
    if not db_path.is_file():
        raise FileNotFoundError(f"unified sqlite DB missing: {db_path}")
    con = sqlite3.connect(f"file:{db_path}?mode=ro", uri=True)
    covered: set[str] = set()
    snapshot: dict[str, Any] = {}
    try:
        snapshot["db_mtime_ns"] = db_path.stat().st_mtime_ns
        snapshot["db_size_bytes"] = db_path.stat().st_size
        snapshot["routines_total"] = con.execute("SELECT COUNT(*) FROM routines").fetchone()[0]
        snapshot["proxi_coding_total"] = con.execute("SELECT COUNT(*) FROM proxi_coding").fetchone()[0]
        try:
            rc = con.execute(
                "SELECT COUNT(*), COALESCE(SUM(id),0), COALESCE(MAX(id),0) FROM routines"
            ).fetchone()
            pc = con.execute(
                "SELECT COUNT(*), COALESCE(SUM(id),0), COALESCE(MAX(id),0) FROM proxi_coding"
            ).fetchone()
            snapshot["routines_signature"] = f"{rc[0]}:{rc[1]}:{rc[2]}"
            snapshot["proxi_coding_signature"] = f"{pc[0]}:{pc[1]}:{pc[2]}"
        except sqlite3.Error:
            snapshot["routines_signature"] = ""
            snapshot["proxi_coding_signature"] = ""
        try:
            snapshot["routines_wp32"] = con.execute(
                "SELECT COUNT(*) FROM routines WHERE kind IN "
                "('wp32_fiat_dpf_service_routine','wp32_ford_bms_reset','gmlan_ae_device_control','vag_ross_tech_guide')"
            ).fetchone()[0]
            snapshot["proxi_wp32"] = con.execute(
                "SELECT COUNT(*) FROM proxi_coding WHERE kind IN "
                "('wp32_fiat_bcm_proxi_did','gmlan_3b_config')"
            ).fetchone()[0]
        except sqlite3.Error:
            snapshot["routines_wp32"] = 0
            snapshot["proxi_wp32"] = 0

        def consume(text: str) -> None:
            if not text:
                return
            raw = text.encode("utf-8", errors="replace")
            for m in HEX_PATTERN.finditer(raw):
                covered.add(re.sub(rb"\s+", b" ", m.group(0)).decode("ascii", errors="replace").upper())
            for m in HEX_COMPACT_PATTERN.finditer(raw):
                compact = m.group(0).decode("ascii", errors="replace").upper()
                sig = f"{compact[0:2]} {compact[2:4]} {compact[4:6]}"
                covered.add(sig)

        for row in con.execute(
            "SELECT COALESCE(identifier,''), COALESCE(name,''), COALESCE(description,''), "
            "COALESCE(ecu,''), COALESCE(routine_id,''), COALESCE(options,''), "
            "COALESCE(procedure,''), COALESCE(extra,'') FROM routines"
        ):
            for value in row:
                consume(str(value or ""))
        for row in con.execute(
            "SELECT COALESCE(identifier,''), COALESCE(platform,''), COALESCE(scope,''), "
            "COALESCE(bit_mask,''), COALESCE(feature,''), COALESCE(values_json,''), "
            "COALESCE(notes,''), COALESCE(extra,'') FROM proxi_coding"
        ):
            for value in row:
                consume(str(value or ""))
    finally:
        con.close()
    return covered, snapshot


def _covered(signature: str, covered: set[str]) -> bool:
    return signature.upper() in covered


def render_report(
    findings: list[dict[str, Any]],
    scan_stats: dict[str, Any],
    covered_set: set[str],
    snapshot: dict[str, Any],
    *,
    generated_at: str,
    elapsed_s: float,
) -> str:
    enriched: list[dict[str, Any]] = []
    for f in findings:
        item = dict(f)
        item["covered"] = _covered(f["signature"], covered_set)
        enriched.append(item)

    by_sig: dict[str, list[dict[str, Any]]] = defaultdict(list)
    by_file: Counter[str] = Counter()
    for f in enriched:
        by_sig[f["signature"]].append(f)
        by_file[f["file"]] += 1

    covered_rows = [f for f in enriched if f["covered"]]
    uncovered_rows = [f for f in enriched if not f["covered"]]
    unique_sigs = sorted(by_sig, key=lambda s: (-len(by_sig[s]), s))
    wp32_findings = [f for f in enriched if f["file"].startswith("data/staged/wp32_deep_hunt/")]
    wp32_uncovered = [f for f in wp32_findings if not f["covered"]]

    lines: list[str] = []
    lines.append("# Local Hidden Commands Audit (WP32 permanent scanner)")
    lines.append("")
    lines.append("Read-only audit of embedded active diagnostic byte patterns in local `data/`")
    lines.append("structured + source/doc files, cross-checked against `routines` and `proxi_coding`")
    lines.append("in `data/openlaunch_unified.sqlite`.")
    lines.append("")
    lines.append("## Machine-readable snapshot")
    lines.append("")
    lines.append(f"- generated_at: {generated_at}")
    lines.append(f"- generated_at_epoch: {int(datetime.fromisoformat(generated_at.replace('Z', '+00:00')).timestamp())}")
    lines.append(f"- db_path: data/openlaunch_unified.sqlite")
    lines.append(f"- db_mtime_ns: {int(snapshot.get('db_mtime_ns', 0))}")
    lines.append(f"- db_size_bytes: {int(snapshot.get('db_size_bytes', 0))}")
    lines.append(f"- routines_total: {int(snapshot.get('routines_total', 0))}")
    lines.append(f"- proxi_coding_total: {int(snapshot.get('proxi_coding_total', 0))}")
    lines.append(f"- routines_signature: {snapshot.get('routines_signature', '')}")
    lines.append(f"- proxi_coding_signature: {snapshot.get('proxi_coding_signature', '')}")
    lines.append(f"- routines_wp32: {int(snapshot.get('routines_wp32', 0))}")
    lines.append(f"- proxi_wp32: {int(snapshot.get('proxi_wp32', 0))}")
    lines.append(f"- scanned_files: {int(scan_stats.get('scanned_files', 0))}")
    lines.append(f"- scanned_bytes: {int(scan_stats.get('scanned_bytes', 0))}")
    lines.append(f"- scanned_extensions: {', '.join(sorted(SCAN_EXTENSIONS))}")
    lines.append(f"- skipped_files: {int(scan_stats.get('skipped_files', 0))}")
    lines.append(f"- max_scanned_mtime_ns: {int(scan_stats.get('max_scanned_mtime_ns', 0))}")
    lines.append(f"- pattern: {HEX_PATTERN.pattern.decode('ascii')}")
    lines.append("- keyword_filter: dpf|fap|ima|injector|oil|bms|epb|egr|abs|bleed|proxi|sri|wiv|throttle|sas|actuator")
    lines.append(f"- files_with_findings: {len(by_file)}")
    lines.append(f"- findings_total: {len(enriched)}")
    lines.append(f"- unique_signatures: {len(by_sig)}")
    lines.append(f"- covered_findings: {len(covered_rows)}")
    lines.append(f"- uncovered_findings: {len(uncovered_rows)}")
    lines.append(f"- wp32_findings: {len(wp32_findings)}")
    lines.append(f"- wp32_uncovered_findings: {len(wp32_uncovered)}")
    lines.append(f"- audit_ok: {'true' if not uncovered_rows else 'false'}")
    lines.append(f"- elapsed_s: {elapsed_s:.2f}")
    lines.append("")
    lines.append("## Scope & method")
    lines.append("")
    lines.append("- Structured data files (`.json`, `.jsonl`, `.ndjson`, `.csv`, `.tsv`, `.tab`, `.xml`, `.yaml`, `.yml`, `.dbc`, `.lbl`, `.sql`).")
    lines.append("- Source/doc files (`.kt`, `.py`, `.c`, `.cpp`, `.h`, `.rs`, `.ts`, `.js`, `.md`, `.txt`).")
    lines.append("- Excluded directories: `.venv`, `test_tools`, `.git`, `__pycache__`; no symlinks; no network access.")
    lines.append("- A finding requires the 3-byte active diagnostic pattern (service `31|2E|2F|30|3B|AE` + two hex bytes) within ±400 bytes of a diagnostic keyword.")
    lines.append("- Coverage cross-check searches `routines` (identifier/name/description/ecu/routine_id/options/procedure/extra) and `proxi_coding` (identifier/platform/scope/bit_mask/feature/values_json/notes/extra) for the same spaced sequence or compact 6-hex form.")
    lines.append("")
    lines.append("## Findings by signature")
    lines.append("")
    if not unique_sigs:
        lines.append("No embedded active diagnostic byte patterns matched the scanner filter.")
        lines.append("")
    else:
        lines.append("| Signature | Keywords | Occurrences | Covered | Sample location |")
        lines.append("|---|---|---:|---|---|")
        for sig in unique_sigs:
            rows = by_sig[sig]
            kws = ", ".join(sorted({r["keyword"] for r in rows}))
            sample = rows[0]
            lines.append(
                f"| `{sig}` | {kws} | {len(rows)} | {'yes' if all(r['covered'] for r in rows) else 'NO'} | "
                f"`{sample['file']}:{sample['line']}` |"
            )
        lines.append("")
    lines.append("## Uncovered findings")
    lines.append("")
    if not uncovered_rows:
        lines.append("All matched embedded diagnostic commands are represented in `routines` / `proxi_coding` (0 uncovered).")
        lines.append("")
    else:
        lines.append("| File | Line | Signature | Keyword | Snippet |")
        lines.append("|---|---:|---|---|---|")
        for f in uncovered_rows[:300]:
            snippet = f["snippet"].replace("|", "\\|")
            lines.append(
                f"| `{f['file']}` | {f['line']} | `{f['signature']}` | {f['keyword']} | `{snippet}` |"
            )
        if len(uncovered_rows) > 300:
            lines.append("")
            lines.append(f"*… {len(uncovered_rows) - 300} additional uncovered rows omitted from this table.*")
        lines.append("")
    lines.append("## WP32 deep-hunt subset")
    lines.append("")
    if not wp32_findings:
        lines.append("No pattern+keyword matches inside `data/staged/wp32_deep_hunt/`.")
    else:
        lines.append("| File | Line | Signature | Keyword | Covered | Snippet |")
        lines.append("|---|---:|---|---|---|---|")
        for f in wp32_findings[:200]:
            snippet = f["snippet"].replace("|", "\\|")
            lines.append(
                f"| `{f['file']}` | {f['line']} | `{f['signature']}` | {f['keyword']} | "
                f"{'yes' if f['covered'] else 'NO'} | `{snippet}` |"
            )
        if len(wp32_findings) > 200:
            lines.append("")
            lines.append(f"*… {len(wp32_findings) - 200} additional WP32 rows omitted.*")
    lines.append("")
    lines.append("## Top files by finding count")
    lines.append("")
    if not by_file:
        lines.append("None.")
    else:
        lines.append("| File | Findings |")
        lines.append("|---|---:|")
        for path, count in by_file.most_common(40):
            lines.append(f"| `{path}` | {count} |")
    lines.append("")
    lines.append("## SQLite cross-check snapshot")
    lines.append("")
    lines.append(f"- `routines` rows scanned: **{snapshot.get('routines_total', 0)}** (`wp32` kinds: {snapshot.get('routines_wp32', 0)})")
    lines.append(f"- `proxi_coding` rows scanned: **{snapshot.get('proxi_coding_total', 0)}** (`wp32` kinds: {snapshot.get('proxi_wp32', 0)})")
    lines.append(f"- Distinct diagnostic 3-byte signatures found in SQLite: **{len(covered_set)}**")
    lines.append("")
    lines.append("## Freshness & verification")
    lines.append("")
    lines.append("- Regenerate after every data/schema rebuild: `python3 -B tools/audit_local_hidden_routines.py`.")
    lines.append("- `tools/verify_16gb_deterministic.py` checks this report exists, its `db_mtime_ns` matches the live DB, and the report is newer than the DB.")
    if scan_stats.get("errors"):
        lines.append("")
        lines.append("## Scan warnings")
        lines.append("")
        for err in scan_stats["errors"][:30]:
            lines.append(f"- {err}")
    lines.append("")
    return "\n".join(lines)


def run_audit(
    data_root: Path = DATA,
    db_path: Path = DB_PATH,
    out_path: Path = REPORT_PATH,
    *,
    quiet: bool = False,
) -> dict[str, Any]:
    start = time.perf_counter()
    findings, scan_stats = scan_files(data_root)
    covered_set, snapshot = load_sqlite_coverage(db_path)
    generated_at = datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")
    elapsed = time.perf_counter() - start
    report = render_report(
        findings,
        scan_stats,
        covered_set,
        snapshot,
        generated_at=generated_at,
        elapsed_s=elapsed,
    )
    out_path.parent.mkdir(parents=True, exist_ok=True)
    out_path.write_text(report, encoding="utf-8")
    covered_rows = [f for f in findings if _covered(f["signature"], covered_set)]
    summary = {
        "report": str(out_path),
        "generated_at": generated_at,
        "scanned_files": scan_stats["scanned_files"],
        "scanned_bytes": scan_stats["scanned_bytes"],
        "findings_total": len(findings),
        "covered_findings": len(covered_rows),
        "uncovered_findings": len(findings) - len(covered_rows),
        "unique_signatures": len({f["signature"] for f in findings}),
        "db_mtime_ns": snapshot.get("db_mtime_ns"),
        "routines_total": snapshot.get("routines_total"),
        "proxi_coding_total": snapshot.get("proxi_coding_total"),
        "elapsed_s": round(elapsed, 2),
    }
    if not quiet:
        print(json.dumps(summary, ensure_ascii=False, sort_keys=True))
    return summary


def parse_report_metadata(path: Path = REPORT_PATH) -> dict[str, str]:
    """Parse the ``- key: value`` snapshot lines from the generated report."""
    meta: dict[str, str] = {}
    if not path.is_file():
        return meta
    for line in path.read_text(encoding="utf-8", errors="replace").splitlines():
        m = re.match(r"^- ([a-zA-Z0-9_]+): (.*)$", line.strip())
        if m:
            meta[m.group(1)] = m.group(2).strip()
    return meta


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="Audit hidden local diagnostic routines")
    parser.add_argument("--data-root", default=str(DATA))
    parser.add_argument("--db", default=str(DB_PATH))
    parser.add_argument("--out", default=str(REPORT_PATH))
    parser.add_argument(
        "--check",
        action="store_true",
        help="exit non-zero when report metadata is stale or uncovered findings remain",
    )
    parser.add_argument("--json", action="store_true")
    args = parser.parse_args(argv)
    if args.check:
        meta = parse_report_metadata(Path(args.out))
        db = Path(args.db)
        problems: list[str] = []
        if not meta:
            problems.append(f"report missing or unparseable: {args.out}")
        else:
            if db.is_file():
                if str(db.stat().st_mtime_ns) != meta.get("db_mtime_ns"):
                    problems.append(
                        f"stale db_mtime_ns report={meta.get('db_mtime_ns')} live={db.stat().st_mtime_ns}"
                    )
            if int(meta.get("uncovered_findings", "1") or 1) != 0:
                problems.append(f"uncovered_findings={meta.get('uncovered_findings')}")
        if problems:
            for p in problems:
                print(f"audit_local_hidden_routines: problem: {p}", file=sys.stderr)
            return 1
        print("audit_local_hidden_routines: report fresh and 0 uncovered findings")
        return 0
    summary = run_audit(Path(args.data_root), Path(args.db), Path(args.out))
    if args.json:
        print(json.dumps(summary, indent=2, sort_keys=True))
    return 0


if __name__ == "__main__":
    sys.exit(main())
