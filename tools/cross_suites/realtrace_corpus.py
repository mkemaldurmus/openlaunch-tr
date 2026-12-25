#!/usr/bin/env python3
"""Standalone real-trace corpus cross-check (Lane D, WP11-style suite).

Runs without editing ``tools/run_cross_tests.py`` and without hardware/network:

  data/test_tools/.venv/bin/python tools/cross_suites/realtrace_corpus.py
  python3 tools/cross_suites/realtrace_corpus.py

Checks:
  * ``tools/replay_ecu.py --selftest`` (synthetic line per format,
    malformed-line tolerance, deterministic output, no temp leftovers).
  * Local real-trace corpus summaries across all supported formats:
    talking-with-cars, Fiatcan annotated, Volvo CSV, Nissan Leaf TSV,
    Dacia Spring PuTTY, BMW i3 PP2CAN, and Kia EV6 Vector ``.asc``.
  * Determinism of streaming parsers on a representative real-file subset.
  * Sanitized tracked fixtures under
    ``crates/openlaunch-core/tests/fixtures/real_traces/`` (counts, CAN IDs,
    sanitized SecurityAccess seed, no VIN-like leakage).

Integration hint for the main agent (no change made here): import this file
from ``tools/run_cross_tests.py`` and call ``run_checks(ROOT)``, recording each
returned result with the existing ``record()`` helper, or invoke this script in
a subprocess and parse its JSON summary. Missing data files yield explicit
SKIP results, never crashes. The script leaves no files behind and disables
bytecode writes before importing ``replay_ecu.py``.
"""
from __future__ import annotations

import importlib.util
import json
import re
import subprocess
import sys
import tempfile
from pathlib import Path
from typing import Any

sys.dont_write_bytecode = True

ROOT = Path(__file__).resolve().parents[2]
TOOLS = ROOT / "tools"
DATA = ROOT / "data"
FIXTURE_DIR = ROOT / "crates" / "openlaunch-core" / "tests" / "fixtures" / "real_traces"
SELFTEST_PREFIX = "replay_ecu_selftest_"
VIN_RE = re.compile(r"[A-HJ-NPR-Z0-9]{17}")


def _load_replay_module(root: Path) -> Any:
    script = root / "tools" / "replay_ecu.py"
    spec = importlib.util.spec_from_file_location("openlaunch_replay_ecu", script)
    if spec is None or spec.loader is None:
        raise RuntimeError(f"cannot load {script}")
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


def _record(results: list[dict[str, Any]], name: str, ok: bool | None, detail: str) -> None:
    status = "SKIP" if ok is None else ("PASS" if ok else "FAIL")
    results.append({"name": name, "status": status, "ok": ok, "detail": detail})
    print(f"[{status}] {name} — {detail}")


def _selftest_check(root: Path, results: list[dict[str, Any]]) -> None:
    temp_root = Path(tempfile.gettempdir())
    before = {p.name for p in temp_root.glob(f"{SELFTEST_PREFIX}*")}
    try:
        proc = subprocess.run(
            [sys.executable, str(root / "tools" / "replay_ecu.py"), "--selftest"],
            cwd=root,
            capture_output=True,
            text=True,
            timeout=30,
        )
    except Exception as exc:  # noqa: BLE001
        _record(results, "selftest", False, f"failed to run: {exc!r}")
        return
    after = {p.name for p in temp_root.glob(f"{SELFTEST_PREFIX}*")}
    leaked = sorted(after - before)
    try:
        payload = json.loads(proc.stdout)
    except Exception as exc:  # noqa: BLE001
        _record(results, "selftest", False, f"invalid json: {exc}; stderr={proc.stderr[:160]}")
        return
    ok = (
        proc.returncode == 0
        and payload.get("selftest") == "pass"
        and not payload.get("errors")
        and not leaked
    )
    detail = f"selftest={payload.get('selftest')} rc={proc.returncode} temp_leaks={len(leaked)}"
    _record(results, "selftest", ok, detail)


def _format_check(
    replay: Any,
    results: list[dict[str, Any]],
    *,
    name: str,
    path: Path,
    summarize: Any,
    expected: dict[str, Any],
) -> dict[str, Any] | None:
    if not path.exists():
        _record(results, name, None, f"missing data path {path.relative_to(ROOT) if path.is_relative_to(ROOT) else path}")
        return None
    try:
        summary = summarize([path], sample_limit=5)
    except Exception as exc:  # noqa: BLE001
        _record(results, name, False, f"parser raised {exc!r}")
        return None
    mismatches = []
    for key, want in expected.items():
        if key == "has_id":
            if want not in summary.get("ids", []):
                mismatches.append(f"missing id {want}")
        elif key == "min_malformed":
            if summary.get("malformed_lines", 0) < want:
                mismatches.append(f"malformed_lines={summary.get('malformed_lines')} < {want}")
        elif key == "extended_count":
            if len(summary.get("extended_ids", [])) != want:
                mismatches.append(f"extended={len(summary.get('extended_ids', []))} expected {want}")
        elif summary.get(key) != want:
            mismatches.append(f"{key}={summary.get(key)} expected {want}")
    files = f"{summary.get('files_parsed')}/{summary.get('files_discovered')}"
    detail = (
        f"files={files} msgs={summary.get('messages')} ids={summary.get('unique_ids')} "
        f"ignored={summary.get('ignored_lines')} malformed={summary.get('malformed_lines')}"
    )
    if mismatches:
        detail += f" mismatches={mismatches}"
    _record(results, name, not mismatches, detail)
    return summary


def _determinism_check(replay: Any, root: Path, results: list[dict[str, Any]]) -> None:
    data = root / "data"
    subset: list[tuple[str, Any, Path]] = [
        (
            "talking_with_cars",
            replay.summarize_talking_with_cars_paths,
            data / "global" / "talking-with-cars" / "can_logs" / "test_kwp_713_seeds.log",
        ),
        (
            "fiatcan",
            replay.summarize_fiatcan_paths,
            data / "stellantis" / "fiat_tr" / "fiatcan" / "Traces" / "01-radio-unit.log",
        ),
        (
            "volvo",
            replay.summarize_volvo_csv_paths,
            data / "global" / "volvo-v50-can" / "CANLogs" / "aconoff_x3.csv",
        ),
        (
            "nissan_leaf",
            replay.summarize_nissan_leaf_paths,
            data / "ev" / "dalathegreat-ev-canlogs" / "Nissan LEAF" / "24kWh" / "AZE0w24kWhstock.log",
        ),
        (
            "dacia_spring",
            replay.summarize_dacia_putty_paths,
            data / "ev" / "dalathegreat-ev-canlogs" / "Dacia Spring V2" / "Contact.log",
        ),
        (
            "bmw_i3",
            replay.summarize_bmw_i3_paths,
            data / "ev" / "dalathegreat-ev-canlogs" / "BMW i3" / "Diagnostic Example" / "test7.log",
        ),
    ]
    missing = [str(p.relative_to(root)) for _, _, p in subset if not p.exists()]
    if missing:
        _record(results, "deterministic-subset", None, f"missing {len(missing)} file(s)")
        return
    try:
        unstable = []
        for name, fn, path in subset:
            first = json.dumps(fn([path], sample_limit=5), sort_keys=True)
            second = json.dumps(fn([path], sample_limit=5), sort_keys=True)
            if first != second:
                unstable.append(name)
    except Exception as exc:  # noqa: BLE001
        _record(results, "deterministic-subset", False, f"parser raised {exc!r}")
        return
    _record(
        results,
        "deterministic-subset",
        not unstable,
        f"formats={len(subset)} regenerated=byte-identical unstable={unstable}",
    )


def _fixtures_check(replay: Any, root: Path, results: list[dict[str, Any]]) -> None:
    fixture_dir = root / "crates" / "openlaunch-core" / "tests" / "fixtures" / "real_traces"
    names = ["fiat_abs_29bit.candump", "vw_uds_0x27.candump", "fiat_common_ids.candump"]
    paths = [fixture_dir / name for name in names]
    missing = [name for name, p in zip(names, paths) if not p.exists()]
    if missing:
        _record(results, "fixtures-sanitized", False, f"missing fixtures: {missing}")
        return
    problems: list[str] = []
    texts = {name: path.read_text(encoding="utf-8") for name, path in zip(names, paths)}
    if VIN_RE.search("\n".join(texts.values())):
        problems.append("VIN-like 17-char token found")
    vw_upper = texts["vw_uds_0x27.candump"].upper()
    if "8C5F76" in vw_upper:
        problems.append("original seed bytes leaked")
    if "066703A0000000AA" not in vw_upper:
        problems.append("sanitized seed A0 00 00 00 missing")
    try:
        summary = replay.summarize_candump_paths([fixture_dir], sample_limit=5)
    except Exception as exc:  # noqa: BLE001
        _record(results, "fixtures-sanitized", False, f"candump parser raised {exc!r}")
        return
    expected_msgs = {
        "fiat_abs_29bit.candump": 10,
        "vw_uds_0x27.candump": 4,
        "fiat_common_ids.candump": 44,
    }
    per_file = {entry["file"]: entry for entry in summary.get("per_file", [])}
    for name, want in expected_msgs.items():
        got = per_file.get(name, {}).get("messages")
        if got != want:
            problems.append(f"{name} messages={got} expected {want}")
    want_ids = ["0x18DAF128", "0x713", "0x77D", "0x7E0", "0x7E8"]
    if sorted(summary.get("ids", [])) != want_ids:
        problems.append(f"ids={summary.get('ids')} expected {want_ids}")
    if summary.get("files_failed") != 0:
        problems.append(f"files_failed={summary.get('files_failed')}")
    detail = (
        f"files={summary.get('files_parsed')}/{summary.get('files_discovered')} "
        f"msgs={summary.get('messages')} ids={summary.get('ids')}"
    )
    if problems:
        detail += f" problems={problems}"
    _record(results, "fixtures-sanitized", not problems, detail)


def run_checks(root: Path = ROOT) -> list[dict[str, Any]]:
    results: list[dict[str, Any]] = []
    root = Path(root)
    data = root / "data"
    replay = _load_replay_module(root)

    _selftest_check(root, results)

    _format_check(
        replay,
        results,
        name="talking-with-cars",
        path=data / "global" / "talking-with-cars" / "can_logs",
        summarize=replay.summarize_talking_with_cars_paths,
        expected={
            "files_discovered": 17,
            "files_parsed": 17,
            "files_failed": 0,
            "messages": 19195,
            "unique_ids": 367,
            "has_id": "0x18DAF128",
        },
    )
    _format_check(
        replay,
        results,
        name="fiatcan-annotated",
        path=data / "stellantis" / "fiat_tr" / "fiatcan" / "Traces",
        summarize=replay.summarize_fiatcan_paths,
        expected={
            "files_discovered": 6,
            "files_parsed": 6,
            "files_failed": 0,
            "messages": 133118,
            "unique_ids": 40,
            "extended_count": 40,
        },
    )
    _format_check(
        replay,
        results,
        name="volvo-csv",
        path=data / "global" / "volvo-v50-can" / "CANLogs",
        summarize=replay.summarize_volvo_csv_paths,
        expected={
            "files_discovered": 16,
            "files_parsed": 16,
            "files_failed": 0,
            "messages": 948597,
            "unique_ids": 22,
            "extended_count": 22,
        },
    )
    _format_check(
        replay,
        results,
        name="nissan-leaf-tsv",
        path=data / "ev" / "dalathegreat-ev-canlogs" / "Nissan LEAF",
        summarize=replay.summarize_nissan_leaf_paths,
        expected={
            "files_discovered": 17,
            "files_parsed": 17,
            "files_failed": 0,
            "messages": 991691,
            "unique_ids": 57,
        },
    )
    _format_check(
        replay,
        results,
        name="dacia-spring-putty",
        path=data / "ev" / "dalathegreat-ev-canlogs" / "Dacia Spring V2",
        summarize=replay.summarize_dacia_putty_paths,
        expected={
            "files_discovered": 5,
            "files_parsed": 5,
            "files_failed": 0,
            "messages": 432152,
            "unique_ids": 84,
            "extended_count": 4,
            "min_malformed": 1,
        },
    )
    _format_check(
        replay,
        results,
        name="bmw-i3-pp2can",
        path=data / "ev" / "dalathegreat-ev-canlogs" / "BMW i3",
        summarize=replay.summarize_bmw_i3_paths,
        expected={
            "files_discovered": 3,
            "files_parsed": 3,
            "files_failed": 0,
            "messages": 278943,
            "unique_ids": 81,
            "min_malformed": 1,
        },
    )
    _format_check(
        replay,
        results,
        name="kia-ev6-asc",
        path=data / "ev" / "dalathegreat-ev-canlogs" / "Kia EV6",
        summarize=replay.summarize_asc_paths,
        expected={
            "files_discovered": 3,
            "files_parsed": 3,
            "files_failed": 0,
            "messages": 886368,
            "unique_ids": 191,
            "extended_count": 0,
        },
    )
    _determinism_check(replay, root, results)
    _fixtures_check(replay, root, results)
    return results


def main(argv: list[str] | None = None) -> int:
    del argv
    results = run_checks(ROOT)
    passed = sum(1 for r in results if r["status"] == "PASS")
    failed = sum(1 for r in results if r["status"] == "FAIL")
    skipped = sum(1 for r in results if r["status"] == "SKIP")
    out = {
        "suite": "RealTrace-Corpus",
        "status": "pass" if failed == 0 else "fail",
        "passed": passed,
        "failed": failed,
        "skipped": skipped,
        "results": results,
    }
    print(json.dumps(out, indent=2, sort_keys=True))
    return 0 if failed == 0 else 1


if __name__ == "__main__":
    sys.exit(main())
