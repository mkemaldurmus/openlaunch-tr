#!/usr/bin/env python3
"""Convert the local prototux/PSA-RE diag/**/dtcs.yml corpus to local JSON.

The upstream repository (Apache-2.0) keeps diagnostic trouble-code tables as
small YAML files under ``data/stellantis/psa-re/diag/<platform>/.../dtcs.yml``.
This stdlib-only converter reads the restricted YAML subset used there
(top-level quoted DTC code, nested ``display_name`` map with a handful of
language scalars) and writes normalized ``{CODE: description}`` JSON files
under ``data/stellantis/psa-re-parsed/dtc/`` for the runtime Automotive-9
local-DTC loader.

Output stays under gitignored ``data/``; no upstream file is modified and no
data is copied into git. All records remain ``vehicle_verified: false``.

Usage:
  python3 tools/import_psa_re.py
  python3 tools/import_psa_re.py --root data/stellantis/psa-re \
      --out data/stellantis/psa-re-parsed
  python3 tools/import_psa_re.py --selftest
"""
from __future__ import annotations

import argparse
import json
import re
import sys
import tempfile
from pathlib import Path

SCHEMA = "openlaunch.psa_re_import.v1"
DEFAULT_ROOT = "data/stellantis/psa-re"
DEFAULT_OUT = "data/stellantis/psa-re-parsed"
LICENSE = "Apache-2.0"

# Platform directory -> PSA/Stellantis brand output files. AEE platforms are
# shared by Peugeot/Citroen/DS/Opel; FIAT/MMC/TOYOTA are explicit upstream
# platform trees kept separate so ownership is not mixed.
PLATFORM_BRANDS = {
    "AEE2001.full": ("peugeot", "citroen", "ds", "opel"),
    "AEE2004.ev": ("peugeot", "citroen", "ds", "opel"),
    "AEE2004.full": ("peugeot", "citroen", "ds", "opel"),
    "AEE2010.eco": ("peugeot", "citroen", "ds", "opel"),
    "AEE2010.ev": ("peugeot", "citroen", "ds", "opel"),
    "AEE2010.full": ("peugeot", "citroen", "ds", "opel"),
    "FIAT.full": ("fiat",),
    "MMC.full": ("mitsubishi",),
    "TOYOTA.full": ("toyota",),
}
BRANDS = ("peugeot", "citroen", "ds", "opel", "fiat", "mitsubishi", "toyota")
CODE_RE = re.compile(r"^[A-Z][A-Z0-9_-]{3,15}$")
LANG_LINE_RE = re.compile(r"^    ([a-zA-Z]{2}(?:-[A-Za-z]{2})?):\s*(.*)$")
LANG_PREFERENCE = ("en", "fr", "de", "es", "pl", "hu")


def _read_text(path: Path) -> str:
    data = path.read_bytes()
    for enc in ("utf-8-sig", "cp1252", "latin-1"):
        try:
            return data.decode(enc)
        except UnicodeDecodeError:
            continue
    return data.decode("utf-8", errors="replace")


def _parse_scalar(raw: str) -> str:
    value = raw.strip()
    if not value:
        return ""
    if value.startswith("'") and value.endswith("'") and len(value) >= 2:
        value = value[1:-1].replace("''", "'")
    elif value.startswith('"') and value.endswith('"') and len(value) >= 2:
        try:
            value = json.loads(value)
        except (ValueError, json.JSONDecodeError):
            value = value[1:-1]
    return value.strip()


def parse_dtcs_yaml(text: str):
    """Parse one PSA-RE dtcs.yml file.

    Returns ``(codes, malformed_lines)`` where ``codes`` is a dict
    ``CODE -> description``. The parser intentionally only understands the
    documented PSA-RE shape and ignores non-code top-level sections such as
    ``failure_types``.
    """
    codes: dict[str, str] = {}
    malformed = 0
    current: str | None = None
    in_display = False
    langs: dict[str, str] = {}

    def flush() -> None:
        nonlocal current, langs
        if current is None:
            return
        description = ""
        for lang in LANG_PREFERENCE:
            if langs.get(lang):
                description = langs[lang]
                break
        if not description:
            for lang in sorted(langs):
                if langs[lang]:
                    description = langs[lang]
                    break
        if description:
            codes.setdefault(current, description)
        else:
            malformed += 1
        current = None
        langs = {}

    for raw_line in text.splitlines():
        line = raw_line.rstrip("\r\n")
        if not line.strip():
            continue
        if not line.startswith(" "):
            # Top-level line: flush previous code and start a new one only if
            # this is a single-quoted code key (not failure_types/comment).
            flush()
            in_display = False
            stripped = line.strip()
            if stripped.startswith("#"):
                continue
            m = re.match(r"^'((?:[^']|'')+)':\s*$", stripped)
            if m:
                code = m.group(1).replace("''", "'").strip().upper()
                if CODE_RE.match(code) and any(ch.isdigit() for ch in code):
                    current = code
                continue
            if re.match(r"^[A-Za-z_][A-Za-z0-9_]*:\s*$", stripped):
                continue
            malformed += 1
            continue

        if current is None:
            continue
        if line.startswith("  display_name:"):
            in_display = True
            continue
        if in_display:
            m = LANG_LINE_RE.match(line)
            if m:
                lang = m.group(1).lower()
                value = _parse_scalar(m.group(2))
                if value and lang not in langs:
                    langs[lang] = value
            elif line.startswith("    "):
                malformed += 1
            else:
                in_display = False
    flush()
    return codes, malformed


def convert(root: Path, out: Path):
    """Convert all dtcs.yml files under ``root``; return summary dict."""
    diag = root / "diag"
    if not diag.is_dir():
        raise SystemExit(f"PSA-RE diag directory not found: {diag}")
    files = sorted(diag.rglob("dtcs.yml"))
    merged: dict[str, dict[str, str]] = {brand: {} for brand in BRANDS}
    per_platform: dict[str, int] = {}
    per_brand_raw: dict[str, int] = {brand: 0 for brand in BRANDS}
    files_scanned = 0
    files_failed = 0
    files_skipped_unmapped = 0
    raw_entries = 0
    malformed_lines = 0
    malformed_files: list[dict[str, str]] = []

    for path in files:
        rel = path.relative_to(diag)
        platform = rel.parts[0] if rel.parts else ""
        if platform not in PLATFORM_BRANDS:
            files_skipped_unmapped += 1
            continue
        try:
            text = _read_text(path)
        except OSError as exc:
            files_failed += 1
            if len(malformed_files) < 40:
                malformed_files.append({"path": str(rel), "error": str(exc)})
            continue
        codes, bad = parse_dtcs_yaml(text)
        files_scanned += 1
        raw_entries += len(codes)
        malformed_lines += bad
        if bad and len(malformed_files) < 40:
            malformed_files.append({
                "path": str(rel),
                "error": f"{bad} malformed line(s)",
            })
        per_platform[platform] = per_platform.get(platform, 0) + len(codes)
        for brand in PLATFORM_BRANDS[platform]:
            target = merged[brand]
            for code, description in codes.items():
                target.setdefault(code, description)
            per_brand_raw[brand] += len(codes)

    dtc_dir = out / "dtc"
    dtc_dir.mkdir(parents=True, exist_ok=True)
    for brand, codes in merged.items():
        path = dtc_dir / f"{brand}.json"
        path.write_text(
            json.dumps(codes, ensure_ascii=False, indent=1, sort_keys=True) + "\n",
            encoding="utf-8",
        )

    summary = {
        "schema": SCHEMA,
        "source": "prototux/PSA-RE",
        "source_root": str(root),
        "license": LICENSE,
        "vehicle_verified": False,
        "read_only": True,
        "files_scanned": files_scanned,
        "files_failed": files_failed,
        "files_skipped_unmapped": files_skipped_unmapped,
        "raw_codes_seen": raw_entries,
        "malformed_lines": malformed_lines,
        "malformed_files": malformed_files,
        "platform_codes": dict(sorted(per_platform.items())),
        "manufacturers": {
            brand: {
                "codes": len(merged[brand]),
                "raw_codes_seen": per_brand_raw[brand],
                "output": f"stellantis/psa-re-parsed/dtc/{brand}.json",
            }
            for brand in BRANDS
        },
        "unique_codes_union": len({
            code for codes in merged.values() for code in codes
        }),
    }
    (out / "summary.json").write_text(
        json.dumps(summary, ensure_ascii=False, indent=2, sort_keys=True) + "\n",
        encoding="utf-8",
    )
    return summary


SELFTEST_YAML = """'P0100':
  raw: '0100'
  display_name:
    en: 'Fault : air flowmeter signals'
    fr: 'Défaut : signaux débitmètres d''air'
    es: 'Defecto : señales caudalímetros de aire'
  failure_types:
    0x10:
      en: 'SC+'
'U1700-87':
  raw: 'D087'
  display_name:
    fr: 'Défaut de communication'
    en: 'Bus communication fault'
'B2E12':
  raw: '2E12'
  display_name:
    en: 'Button jammed'
'bad-no-description':
  raw: '1'
"""


def run_selftest() -> int:
    with tempfile.TemporaryDirectory(prefix="openlaunch-psa-re-selftest-") as tmp:
        root = Path(tmp) / "psa-re"
        out = Path(tmp) / "parsed"
        (root / "diag" / "AEE2004.full" / "BSI").mkdir(parents=True)
        (root / "diag" / "AEE2004.full" / "BSI" / "dtcs.yml").write_text(
            SELFTEST_YAML, encoding="utf-8"
        )
        (root / "diag" / "FIAT.full" / "ABS").mkdir(parents=True)
        (root / "diag" / "FIAT.full" / "ABS" / "dtcs.yml").write_text(
            "'C1035':\n  display_name:\n    en: 'ABS relay fault'\n",
            encoding="utf-8",
        )
        summary = convert(root, out)
        assert summary["files_scanned"] == 2, summary
        assert summary["files_failed"] == 0, summary
        assert summary["manufacturers"]["peugeot"]["codes"] == 3, summary
        assert summary["manufacturers"]["fiat"]["codes"] == 1, summary
        assert summary["manufacturers"]["mitsubishi"]["codes"] == 0, summary
        p = json.loads((out / "dtc" / "peugeot.json").read_text(encoding="utf-8"))
        assert p["P0100"] == "Fault : air flowmeter signals", p
        assert p["U1700-87"] == "Bus communication fault", p
        assert p["B2E12"] == "Button jammed", p
        assert "bad-no-description" not in p, p
        f = json.loads((out / "dtc" / "fiat.json").read_text(encoding="utf-8"))
        assert f == {"C1035": "ABS relay fault"}, f
        assert summary["vehicle_verified"] is False
        print("import_psa_re selftest: OK")
    return 0


def main(argv=None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--root", default=DEFAULT_ROOT, help="PSA-RE repo root")
    parser.add_argument("--out", default=DEFAULT_OUT, help="parsed output root")
    parser.add_argument("--selftest", action="store_true", help="run fixture self-test")
    parser.add_argument("--quiet", action="store_true", help="only errors")
    args = parser.parse_args(argv)
    if args.selftest:
        return run_selftest()
    summary = convert(Path(args.root), Path(args.out))
    if not args.quiet:
        mans = ", ".join(
            f"{brand}={info['codes']}"
            for brand, info in summary["manufacturers"].items()
        )
        print(
            f"PSA-RE -> {args.out}: files={summary['files_scanned']} "
            f"failed={summary['files_failed']} raw={summary['raw_codes_seen']} "
            f"unique_union={summary['unique_codes_union']} ({mans})"
        )
        if summary["files_failed"]:
            print("warning: some files failed to read", file=sys.stderr)
    return 0 if summary["files_failed"] == 0 else 1


if __name__ == "__main__":
    raise SystemExit(main())
