#!/usr/bin/env python3
"""Fetch public, no-login OEM owner's manuals for Turkey-market vehicles.

Only explicit public official PDF URLs are listed here (no paywall/login/
Cloudflare bypass, no crawling).  Downloaded PDFs and extracted text stay in
gitignored `data/staged/manuals_pipeline/turkey_public/`.  The script uses
`pdftotext` when available and falls back to `pdftoppm` + `tesseract` OCR for
image-only pages (recorded in the manifest).  Every record is reference
material with `vehicle_verified: false`; copyrighted manuals are not copied
into git.

Usage:
  python3 tools/manuals_fetch.py
  python3 tools/manuals_fetch.py --force
  python3 tools/manuals_fetch.py --only fiat_tipo_tr,togg_t10x_tr
"""
from __future__ import annotations

import argparse
import hashlib
import json
import os
import shutil
import subprocess
import sys
import tempfile
import urllib.parse
import urllib.request
from datetime import datetime, timezone
from pathlib import Path

ROOT_DEFAULT = Path("data/staged/manuals_pipeline/turkey_public")
PARSED_JSON_DEFAULT = Path("data/staged/manuals_pipeline/parsed/turkey_public_manuals.json")
USER_AGENT = "Mozilla/5.0 (X11; Linux x86_64) OpenLaunch-TR local manual archive"
LICENSE_NOTE = (
    "OEM owner's manual, public official PDF; local reference only, "
    "copyright belongs to the manufacturer, not redistributed"
)

MANUALS = [
    {
        "id": "fiat_tipo_tr",
        "brand": "Fiat",
        "model": "Tipo / Egea (356)",
        "language": "tr",
        "title": "Fiat Tipo / Egea Kullanım ve Bakım Kılavuzu (2016, TR)",
        "url": "https://aftersales.fiat.com/eLumData/TR/00/356_TIPO/00_356_TIPO_603.99.973_TR_01_04.16_L_LG/00_356_TIPO_603.99.973_TR_01_04.16_L_LG.pdf",
        "landing": "https://www.fiat.com.tr/satis-sonrasi/kullanim-kilavuzlari",
    },
    {
        "id": "fiat_tipo_en",
        "brand": "Fiat",
        "model": "Tipo / Egea (356)",
        "language": "en",
        "title": "Fiat Tipo Owner's Handbook (2018, EN)",
        "url": "https://aftersales.fiat.com/eLumData/EN/00/356_TIPO/00_356_TIPO_603.91.682_EN_01_06.18_L_LG/00_356_TIPO_603.91.682_EN_01_06.18_L_LG.pdf",
        "landing": "https://www.fiat.com.tr/satis-sonrasi/kullanim-kilavuzlari",
    },
    {
        "id": "togg_t10x_tr",
        "brand": "Togg",
        "model": "T10X",
        "language": "tr",
        "title": "Togg T10X Kullanıcı El Kitabı (TR)",
        "url": "https://trumore-cdn.togg.cloud/T10X_Kullanici_El_Kitabi_TR_TR.pdf",
        "landing": "https://www.togg.com.tr/digital-user-manual",
    },
    {
        "id": "togg_t10x_en",
        "brand": "Togg",
        "model": "T10X",
        "language": "en",
        "title": "Togg T10X Owner's Manual (EU, EN, Nov 2025)",
        "url": "https://trumore-cdn.togg.cloud/eu_web/T10X_Owner%27s%20Manual_EU_EN_Nov2025.pdf",
        "landing": "https://www.togg.com.tr/digital-user-manual",
    },
    {
        "id": "dacia_duster_tr",
        "brand": "Dacia",
        "model": "Duster (P1310)",
        "language": "tr",
        "title": "Dacia Duster Kullanım Kılavuzu (TR)",
        "url": "https://www.user-manual.dacia.com/sites/dacia/files/GUI_NU_DAC_P1310_1520_5_0_LHD-RHD_PRNT-tr-TR.pdf",
        "landing": "https://www.user-manual.dacia.com/tr/notice/4161/pdf",
    },
    {
        "id": "dacia_sandero_3_tr",
        "brand": "Dacia",
        "model": "Sandero III (BJI)",
        "language": "tr",
        "title": "Dacia Sandero 3 Kullanım Kılavuzu (TR)",
        "url": "https://www.user-manual.dacia.com/sites/dacia/files/GUI_NU_DAC_BJI_1449_9_0_LHD-RHD_PRNT-tr-TR.pdf",
        "landing": "https://www.user-manual.dacia.com/tr/notice/1607/pdf",
    },
    {
        "id": "renault_clio_tr",
        "brand": "Renault",
        "model": "Clio V (B1318)",
        "language": "tr",
        "title": "Renault Clio Kullanım Kılavuzu (TR)",
        "url": "https://www.user-manual.renault.com/sites/renault/files/GUI_NU_REN_B1318_1614_3_0_LHD-RHD_PRNT-tr-TR.pdf",
        "landing": "https://www.user-manual.renault.com/tr/notice/35163/pdf",
    },
    {
        "id": "hyundai_i20_2024_tr",
        "brand": "Hyundai",
        "model": "i20 (2024, Benzinli)",
        "language": "tr",
        "title": "Hyundai i20 Benzinli Kullanım Kılavuzu (2024, TR)",
        "url": "https://www.hyundai.com/content/dam/hyundai/tr/tr/data/marketing/manual/yeni-i20/2024/i20-Benzinli-Kullanim-Kilavuzu.pdf",
        "landing": "https://www.hyundai.com/tr/tr/satis-sonrasi/kullanim-kilavuzlari",
    },
    {
        "id": "toyota_corolla_tr",
        "brand": "Toyota",
        "model": "Corolla (E160/E170, OM12F04T)",
        "language": "tr",
        "title": "Toyota Corolla Kullanım Kılavuzu (TR, 2015)",
        "url": "http://turkiye.toyota.com.tr/Files/KILAVUZ/COROLLA/COROLLA_OM12F04T_05-15.pdf",
        "landing": "https://www.toyota.com.tr/satis-sonrasi-hizmetler/kullanici-el-kitaplari",
    },
]

BLOCKED_SOURCES = [
    {
        "brand": "Opel",
        "landing": "https://www.opel.com.tr/opel-sahipleri/kullanici-el-kitaplari.html",
        "reason": "HTTP Access Denied (Akamai) on 2026-12-25; no bypass attempted",
    },
    {
        "brand": "Fiat",
        "landing": "https://www.fiat.com.tr/satis-sonrasi/kullanim-kilavuzlari",
        "reason": "HTTP Access Denied (Akamai) on landing page; direct official aftersales PDF URLs work",
    },
]


def sha256_file(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as fh:
        for chunk in iter(lambda: fh.read(1024 * 1024), b""):
            h.update(chunk)
    return h.hexdigest()


def run_tool(args: list[str], timeout: int = 180) -> tuple[int, str]:
    try:
        proc = subprocess.run(
            args,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            timeout=timeout,
            text=True,
            errors="replace",
        )
        return proc.returncode, proc.stdout + proc.stderr
    except FileNotFoundError:
        return 127, f"missing tool: {args[0]}"
    except subprocess.TimeoutExpired:
        return 124, f"timeout: {' '.join(args[:2])}"


def download(url: str, dest: Path, timeout: int = 120) -> None:
    parsed = urllib.parse.urlsplit(url)
    safe_url = urllib.parse.urlunsplit(parsed)
    req = urllib.request.Request(safe_url, headers={"User-Agent": USER_AGENT, "Accept": "application/pdf,*/*"})
    tmp = dest.with_suffix(dest.suffix + ".part")
    with urllib.request.urlopen(req, timeout=timeout) as resp:
        ctype = resp.headers.get("Content-Type", "")
        if "pdf" not in ctype.lower() and "octet-stream" not in ctype.lower():
            raise RuntimeError(f"unexpected content-type {ctype!r}")
        with tmp.open("wb") as fh:
            while True:
                chunk = resp.read(1024 * 1024)
                if not chunk:
                    break
                fh.write(chunk)
    if tmp.stat().st_size < 10_000 or tmp.read_bytes()[:5] != b"%PDF-":
        tmp.unlink(missing_ok=True)
        raise RuntimeError("response is not a PDF")
    os.replace(tmp, dest)


def extract_pdf(pdf: Path, text_path: Path, ocr_text_path: Path) -> dict:
    rc, info = run_tool(["pdfinfo", str(pdf)])
    pages = None
    if rc == 0:
        for line in info.splitlines():
            if line.startswith("Pages:"):
                try:
                    pages = int(line.split(":", 1)[1].strip())
                except ValueError:
                    pass
    text_path.parent.mkdir(parents=True, exist_ok=True)
    rc_txt, msg = run_tool(["pdftotext", "-layout", "-enc", "UTF-8", str(pdf), str(text_path)])
    text = ""
    if rc_txt == 0 and text_path.exists():
        text = text_path.read_text(encoding="utf-8", errors="replace")
    chars = len(text.strip())
    ocr_pages = 0
    ocr_used = False
    ratio = (chars / pages) if pages else (chars or 0)
    if rc_txt != 0 or (pages and ratio < 100):
        if shutil.which("pdftoppm") and shutil.which("tesseract"):
            ocr_parts = []
            n = max(1, min(int(pages or 1), 4))
            with tempfile.TemporaryDirectory(prefix="openlaunch-ocr-") as tmp:
                prefix = Path(tmp) / "page"
                rcx, _ = run_tool(
                    ["pdftoppm", "-r", "150", "-png", "-f", "1", "-l", str(n), str(pdf), str(prefix)],
                    timeout=120,
                )
                if rcx == 0:
                    langs = ["eng"]
                    langs_out = run_tool(["tesseract", "--list-langs"])[1]
                    if "tur" in langs_out.split():
                        langs = ["tur", "eng"]
                    for img in sorted(Path(tmp).glob("page-*.png")):
                        rco, out = run_tool(
                            ["tesseract", str(img), "stdout", "-l", "+".join(langs)],
                            timeout=120,
                        )
                        if rco == 0:
                            ocr_parts.append(out)
                            ocr_pages += 1
            if ocr_parts:
                ocr_text_path.parent.mkdir(parents=True, exist_ok=True)
                ocr_text_path.write_text("\n\n".join(ocr_parts), encoding="utf-8")
                ocr_used = True
    return {
        "pages": pages,
        "chars": chars,
        "extract_rc": rc_txt,
        "extract_error": None if rc_txt == 0 else msg[:200],
        "ocr_used": ocr_used,
        "ocr_pages": ocr_pages,
    }


def main(argv=None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--root", default=str(ROOT_DEFAULT))
    parser.add_argument("--parsed-json", default=str(PARSED_JSON_DEFAULT))
    parser.add_argument("--force", action="store_true", help="re-download even if PDF exists")
    parser.add_argument("--only", default="", help="comma-separated manual ids")
    args = parser.parse_args(argv)

    root = Path(args.root)
    pdf_dir = root / "pdfs"
    text_dir = root / "text"
    ocr_dir = root / "ocr"
    for d in (pdf_dir, text_dir, ocr_dir, Path(args.parsed_json).parent):
        d.mkdir(parents=True, exist_ok=True)
    wanted = {x.strip() for x in args.only.split(",") if x.strip()}
    entries = []
    errors = []
    for item in MANUALS:
        if wanted and item["id"] not in wanted:
            continue
        pdf_path = pdf_dir / f"{item['id']}.pdf"
        text_path = text_dir / f"{item['id']}.txt"
        ocr_path = ocr_dir / f"{item['id']}.ocr.txt"
        entry = dict(item)
        entry.update({
            "local_pdf": str(pdf_path),
            "text_path": str(text_path),
            "license": LICENSE_NOTE,
            "confidence": "oem_manual",
            "vehicle_verified": False,
            "retrieved_at": datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ"),
        })
        try:
            if args.force or not pdf_path.is_file() or pdf_path.stat().st_size < 10_000:
                print(f"[fetch] {item['id']} <- {item['url']}", flush=True)
                download(item["url"], pdf_path)
            else:
                print(f"[cached] {item['id']} ({pdf_path.stat().st_size} bytes)", flush=True)
            entry["bytes"] = pdf_path.stat().st_size
            entry["sha256"] = sha256_file(pdf_path)
            info = extract_pdf(pdf_path, text_path, ocr_path)
            entry.update(info)
            if entry["ocr_used"]:
                entry["ocr_text_path"] = str(ocr_path)
            entries.append(entry)
            print(
                f"[ok] {item['id']} bytes={entry['bytes']} pages={entry['pages']} "
                f"chars={entry['chars']} ocr={entry['ocr_used']}",
                flush=True,
            )
        except Exception as exc:
            msg = f"{item['id']}: {type(exc).__name__}: {exc}"
            errors.append(msg)
            entry["error"] = str(exc)
            entries.append(entry)
            print(f"[error] {msg}", file=sys.stderr, flush=True)

    manifest = {
        "schema": "openlaunch.turkey_public_manuals.v1",
        "generated_at": datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ"),
        "vehicle_verified": False,
        "reference_only": True,
        "local_only": True,
        "license_note": LICENSE_NOTE,
        "manuals": entries,
        "blocked_sources": BLOCKED_SOURCES,
        "errors": errors,
    }
    payload = json.dumps(manifest, ensure_ascii=False, indent=2, sort_keys=True) + "\n"
    (root / "manifest.json").write_text(payload, encoding="utf-8")
    Path(args.parsed_json).write_text(payload, encoding="utf-8")
    print(f"manuals: {len(entries)} entries, errors={len(errors)} -> {args.parsed_json}")
    return 1 if errors else 0


if __name__ == "__main__":
    raise SystemExit(main())
