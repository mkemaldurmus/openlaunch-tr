#!/usr/bin/env python3
"""OCR local image-only diagnostic PDF schematics (read-only inputs).

Outputs text + provenance JSON under gitignored
`data/staged/manuals_pipeline/`.  Uses `pdftoppm` and `tesseract` (installed
locally); only explicit local files are processed, no network access.

Usage:
  python3 tools/ocr_schematics.py
"""
from __future__ import annotations

import hashlib
import json
import os
import shutil
import subprocess
import tempfile
from datetime import datetime, timezone
from pathlib import Path

INPUTS = [
    {
        "id": "wican_obd_pro_sch_v151",
        "pdf": "data/global/meatpi-wican-fw/sch/wican_obd_pro_sch_v151.pdf",
        "source": "meatpiHQ/wican-fw (schematic PDF)",
    },
    {
        "id": "volvo_schematic",
        "pdf": "data/global/volvo-can/doc/schematic.pdf",
        "source": "volvo-can local CAN adapter schematic",
    },
]
OUT_DIR = Path("data/staged/manuals_pipeline/ocr_schematics")
PARSED = Path("data/staged/manuals_pipeline/parsed/ocr_schematics.json")


def run(args: list[str], timeout: int = 180):
    try:
        p = subprocess.run(args, stdout=subprocess.PIPE, stderr=subprocess.PIPE, timeout=timeout)
        return p.returncode, p.stdout.decode("utf-8", "replace") + p.stderr.decode("utf-8", "replace")
    except (OSError, subprocess.TimeoutExpired) as exc:
        return 1, str(exc)


def sha256(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as fh:
        for chunk in iter(lambda: fh.read(1024 * 1024), b""):
            h.update(chunk)
    return h.hexdigest()


def main() -> int:
    if not (shutil.which("pdftoppm") and shutil.which("tesseract")):
        print("pdftoppm/tesseract unavailable")
        return 2
    OUT_DIR.mkdir(parents=True, exist_ok=True)
    PARSED.parent.mkdir(parents=True, exist_ok=True)
    entries = []
    langs_out = run(["tesseract", "--list-langs"])[1]
    langs = "tur+eng" if "tur" in langs_out.split() else "eng"
    for item in INPUTS:
        pdf = Path(item["pdf"])
        entry = dict(item)
        entry.update({"retrieved_at": datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ"),
                      "ocr_lang": langs, "vehicle_verified": False, "confidence": "imported_unverified"})
        if not pdf.is_file():
            entry["error"] = "missing input PDF"
            entries.append(entry)
            continue
        info = run(["pdfinfo", str(pdf)])[1]
        pages = 1
        for line in info.splitlines():
            if line.startswith("Pages:"):
                try:
                    pages = int(line.split(":", 1)[1].strip())
                except ValueError:
                    pass
        text_parts = []
        ocr_pages = 0
        with tempfile.TemporaryDirectory(prefix="openlaunch-ocr-") as tmp:
            rc, msg = run(["pdftoppm", "-r", "200", "-png", str(pdf), str(Path(tmp) / "page")])
            if rc == 0:
                for img in sorted(Path(tmp).glob("page-*.png")):
                    rco, out = run(["tesseract", str(img), "stdout", "-l", langs])
                    if rco == 0:
                        text_parts.append(out)
                        ocr_pages += 1
        text = "\n\n".join(text_parts).strip()
        text_path = OUT_DIR / f"{item['id']}.txt"
        text_path.write_text(text + "\n", encoding="utf-8")
        entry.update({
            "sha256": sha256(pdf),
            "bytes": pdf.stat().st_size,
            "pages": pages,
            "ocr_pages": ocr_pages,
            "chars": len(text),
            "text_path": str(text_path),
        })
        entries.append(entry)
        print(f"{item['id']}: pages={pages} ocr_pages={ocr_pages} chars={len(text)} -> {text_path}")
    payload = {
        "schema": "openlaunch.ocr_schematics.v1",
        "vehicle_verified": False,
        "reference_only": True,
        "entries": entries,
    }
    PARSED.write_text(json.dumps(payload, ensure_ascii=False, indent=2, sort_keys=True) + "\n", encoding="utf-8")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
