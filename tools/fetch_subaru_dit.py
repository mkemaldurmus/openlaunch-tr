#!/usr/bin/env python3
"""Selectively fetch the public Subaru DIT diagnostic definition corpus.

Source: https://github.com/Jengacat/subaru-dit-defs (GPL-3.0, branch ``main``).
Only explicit public files are downloaded through the GitHub tree API and raw
file URLs: LICENSE, top-level README/CHANGELOG, ``logger/`` (README + XML),
``extras/`` README + ``extras/can/`` DBC/JSON/MD/CSV and ``docs/`` markdown
(docs/guide + docs/ROM_IDS.md).  The large ``definitions/`` write/tuning tree
(ECUFlash/RomRaider XML), screenshots and tool scripts are deliberately
skipped.

Everything is stored locally under gitignored
``data/global/subaru-dit-defs/`` together with ``manifest.json`` (source URLs,
SHA-256, byte counts, commit/tree SHA and license verification).  Records are
reference data only, not verified on a real vehicle.

Usage:
  python3 -B tools/fetch_subaru_dit.py
  python3 -B tools/fetch_subaru_dit.py --dest /tmp/subaru-dit-defs
  python3 -B tools/fetch_subaru_dit.py --selftest
"""
from __future__ import annotations

import argparse
import hashlib
import json
import sys
import tempfile
import time
import urllib.error
import urllib.request
from datetime import datetime, timezone
from pathlib import Path

REPO = "Jengacat/subaru-dit-defs"
BRANCH = "main"
BASE_URL = f"https://github.com/{REPO}"
API_BASE = f"https://api.github.com/repos/{REPO}"
RAW_BASE = f"https://raw.githubusercontent.com/{REPO}/{BRANCH}"
DEFAULT_DEST = Path(__file__).resolve().parent.parent / "data" / "global" / "subaru-dit-defs"
USER_AGENT = "OpenLaunch-TR local reference fetcher (subaru-dit-defs; GPL-3.0)"
EXPECTED_SPDX = "GPL-3.0"
TOP_LEVEL_FILES = ("LICENSE", "README.md", "CHANGELOG.md")
CAN_EXTENSIONS = (".dbc", ".json", ".md", ".csv")
LOGGER_EXTENSIONS = (".md", ".xml")


def sha256_bytes(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def is_selected(path: str) -> bool:
    """Whether a repository-relative path belongs to the selective corpus."""
    if not path or path.startswith("/") or "\\" in path:
        return False
    parts = path.split("/")
    if any(part in ("", ".", "..") for part in parts):
        return False
    if path in TOP_LEVEL_FILES:
        return True
    # The 320 MB ECUFlash/RomRaider write/tuning tree is never downloaded.
    if path.startswith("definitions/"):
        return False
    if path.startswith("logger/"):
        return path.lower().endswith(LOGGER_EXTENSIONS)
    if path == "extras/README.md":
        return True
    if path.startswith("extras/can/"):
        return path.lower().endswith(CAN_EXTENSIONS)
    if path.startswith("docs/"):
        # Markdown docs/guides and ROM_IDS.md only; PNG screenshots are skipped.
        return path.lower().endswith(".md")
    return False


def select_paths(tree_entries: list[dict]) -> list[str]:
    """Select blob paths from a GitHub git-tree API ``tree`` array."""
    paths = {
        entry.get("path", "")
        for entry in tree_entries
        if entry.get("type") == "blob" and is_selected(entry.get("path", ""))
    }
    return sorted(paths)


def verify_gpl3_license(text: str) -> bool:
    """Conservative check that LICENSE text is the GNU GPL v3."""
    normalized = " ".join(text.split())
    if "GNU GENERAL PUBLIC LICENSE" not in normalized:
        return False
    if "Version 3" not in normalized:
        return False
    if "29 June 2007" not in normalized:
        return False
    if "GNU GENERAL PUBLIC LICENSE Version 3, 29 June 2007" not in normalized:
        return False
    return "TERMS AND CONDITIONS" in normalized and "Free Software Foundation" in normalized


def safe_join(dest: Path, rel_path: str) -> Path:
    """Join a repository-relative path under ``dest``, rejecting escapes."""
    if not is_selected(rel_path):
        raise ValueError(f"refusing unselected path: {rel_path!r}")
    root = dest.resolve()
    target = (root / rel_path).resolve()
    if target != root and root not in target.parents:
        raise ValueError(f"path escapes destination: {rel_path!r}")
    return target


def build_manifest(
    *,
    files: list[tuple[str, bytes]],
    commit_sha: str,
    tree_sha: str,
    fetched_at: str,
) -> dict:
    """Build a deterministic manifest (except for the ``fetched_at`` field)."""
    ordered = sorted(files, key=lambda item: item[0])
    entries = []
    total_bytes = 0
    for rel_path, data in ordered:
        size = len(data)
        total_bytes += size
        entries.append(
            {
                "path": rel_path,
                "bytes": size,
                "sha256": sha256_bytes(data),
                "source_url": f"{BASE_URL}/blob/{BRANCH}/{rel_path}",
                "raw_url": f"{RAW_BASE}/{rel_path}",
            }
        )
    license_entry = next(
        (entry for entry in entries if entry["path"] == "LICENSE"), None
    )
    return {
        "schema": 1,
        "repository": BASE_URL,
        "branch": BRANCH,
        "commit": commit_sha,
        "tree_sha": tree_sha,
        "fetched_at": fetched_at,
        "license": {
            "spdx": EXPECTED_SPDX,
            "verified": license_entry is not None,
            "source_url": f"{BASE_URL}/blob/{BRANCH}/LICENSE",
            "sha256": license_entry["sha256"] if license_entry else None,
        },
        "provenance": {
            "origin": REPO,
            "license": EXPECTED_SPDX,
            "local_reference_only": True,
            "vehicle_verified": False,
            "note": (
                "Imported Subaru DIT diagnostic definitions; reference only, "
                "not verified on a real vehicle."
            ),
        },
        "selection": {
            "top_level": list(TOP_LEVEL_FILES),
            "wrappers": ["logger/ (md,xml)", "extras/README.md", "extras/can/ (dbc,json,md,csv)", "docs/ (md only)"],
            "excluded": ["definitions/", "docs/**/*.png", "docs/images/", "tools/", ".github/"],
            "files": len(entries),
            "bytes": total_bytes,
        },
        "files": entries,
    }


def fetch_bytes(url: str, timeout: int = 90, attempts: int = 3) -> bytes:
    last_error: Exception | None = None
    for attempt in range(attempts):
        request = urllib.request.Request(
            url,
            headers={
                "User-Agent": USER_AGENT,
                "Accept": "application/vnd.github+json, */*",
            },
        )
        try:
            with urllib.request.urlopen(request, timeout=timeout) as response:
                return response.read()
        except (urllib.error.URLError, TimeoutError, ConnectionError) as exc:
            last_error = exc
            if attempt + 1 < attempts:
                time.sleep(1.0 + attempt)
    raise RuntimeError(f"failed to fetch {url}: {last_error}")


def fetch_json(url: str) -> object:
    return json.loads(fetch_bytes(url).decode("utf-8"))


def run_fetch(dest: Path, *, quiet: bool = False) -> dict:
    dest = dest.resolve()
    dest.mkdir(parents=True, exist_ok=True)

    repo_meta = fetch_json(API_BASE)
    license_meta = repo_meta.get("license") or {}
    if license_meta.get("spdx_id") != EXPECTED_SPDX:
        raise RuntimeError(
            f"repository license is {license_meta.get('spdx_id')!r}, expected {EXPECTED_SPDX!r}"
        )
    ref = fetch_json(f"{API_BASE}/git/ref/heads/{BRANCH}")
    commit_sha = str((ref.get("object") or {}).get("sha") or "")
    if not commit_sha:
        raise RuntimeError("could not resolve branch commit SHA")
    tree = fetch_json(f"{API_BASE}/git/trees/{BRANCH}?recursive=1")
    if tree.get("truncated"):
        raise RuntimeError("GitHub tree response was truncated; refusing partial guess")
    selected = select_paths(tree.get("tree") or [])
    if "LICENSE" not in selected:
        raise RuntimeError("LICENSE missing from selected file list")
    if any(path.startswith("definitions/") for path in selected):
        raise RuntimeError("definitions/ must never be selected")

    license_bytes = fetch_bytes(f"{RAW_BASE}/LICENSE")
    if not verify_gpl3_license(license_bytes.decode("utf-8", errors="replace")):
        raise RuntimeError("LICENSE text does not match GNU GPL v3; aborting")

    downloaded: list[tuple[str, bytes]] = []
    for index, rel_path in enumerate(selected, start=1):
        target = safe_join(dest, rel_path)
        data = license_bytes if rel_path == "LICENSE" else fetch_bytes(f"{RAW_BASE}/{rel_path}")
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_bytes(data)
        downloaded.append((rel_path, data))
        if not quiet:
            print(f"[{index:>2}/{len(selected)}] {rel_path} ({len(data)} bytes)", flush=True)

    manifest = build_manifest(
        files=downloaded,
        commit_sha=commit_sha,
        tree_sha=str(tree.get("sha") or ""),
        fetched_at=datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ"),
    )
    manifest_path = dest / "manifest.json"
    manifest_path.write_text(
        json.dumps(manifest, indent=2, ensure_ascii=False) + "\n", encoding="utf-8"
    )
    return manifest


def selftest() -> None:
    # Selection policy: includes wanted corpus, excludes definitions/screenshots/tools.
    included = [
        "LICENSE",
        "README.md",
        "CHANGELOG.md",
        "logger/README.md",
        "logger/DIT_Logger_SUBUDS.xml",
        "extras/README.md",
        "extras/can/FA20DIT_CAN.dbc",
        "extras/can/FA20DIT_CAN.json",
        "extras/can/FA20DIT_CAN_RAM.csv",
        "extras/can/FA20_Early_CAN.md",
        "docs/README.md",
        "docs/ROM_IDS.md",
        "docs/guide/A02.md",
        "docs/guide/TABLE_REFERENCE.md",
    ]
    excluded = [
        "definitions/ecuflash/Imperial/FA20DIT_BASE_EcuFlash.xml",
        "definitions/romraider/FA20DIT_RomRaider.xml",
        "docs/guide/shots/Target_Boost.png",
        "docs/images/ecuflash_sh72544r_read_template.png",
        "tools/checksum.py",
        "logger/notes.png",
        "extras/can/image.png",
        "extras/other/file.csv",
        "../escape.md",
        "/abs/path.md",
        "logger/../LICENSE",
    ]
    for path in included:
        assert is_selected(path), path
    for path in excluded:
        assert not is_selected(path), path

    tree_entries = [
        {"type": "blob", "path": p} for p in reversed(included + excluded)
    ] + [{"type": "tree", "path": "definitions/"}]
    selected = select_paths(tree_entries)
    assert selected == sorted(included), selected

    # License verification.
    sample_gpl = """GNU GENERAL PUBLIC LICENSE
Version 3, 29 June 2007

Copyright (C) 2007 Free Software Foundation, Inc.
TERMS AND CONDITIONS
"""
    assert verify_gpl3_license(sample_gpl)
    assert not verify_gpl3_license("MIT License\nPermission is hereby granted")
    assert not verify_gpl3_license("GNU GENERAL PUBLIC LICENSE Version 2, June 1991")
    assert not verify_gpl3_license("")

    # Path traversal protection.
    with tempfile.TemporaryDirectory(prefix="subaru-dit-selftest-") as tmp:
        root = Path(tmp)
        target = safe_join(root, "logger/test.xml")
        assert target == (root.resolve() / "logger" / "test.xml")
        for bad in ["../escape.md", "definitions/ecuflash/a.xml", "/etc/passwd"]:
            try:
                safe_join(root, bad)
            except ValueError:
                pass
            else:
                raise AssertionError(f"expected rejection for {bad}")

    # Manifest build: sorted entries, sha256, byte totals, provenance markers.
    files = [
        ("README.md", b"readme\n"),
        ("LICENSE", b"GNU GENERAL PUBLIC LICENSE Version 3, 29 June 2007\n"),
        ("logger/a.xml", b"<Logger/>\n"),
    ]
    manifest = build_manifest(
        files=files,
        commit_sha="0" * 40,
        tree_sha="1" * 40,
        fetched_at="2026-12-25T00:00:00Z",
    )
    paths = [entry["path"] for entry in manifest["files"]]
    assert paths == ["LICENSE", "README.md", "logger/a.xml"], paths
    assert manifest["selection"]["files"] == 3
    assert manifest["selection"]["bytes"] == sum(len(data) for _, data in files)
    assert manifest["license"]["verified"] is True
    assert manifest["license"]["spdx"] == "GPL-3.0"
    assert manifest["license"]["sha256"] == sha256_bytes(files[1][1])
    assert manifest["provenance"]["vehicle_verified"] is False
    assert manifest["provenance"]["local_reference_only"] is True
    assert manifest["files"][0]["source_url"] == (
        "https://github.com/Jengacat/subaru-dit-defs/blob/main/LICENSE"
    )
    assert manifest["files"][0]["raw_url"] == (
        "https://raw.githubusercontent.com/Jengacat/subaru-dit-defs/main/LICENSE"
    )
    assert all(len(entry["sha256"]) == 64 for entry in manifest["files"])

    print("subaru_dit fetch selftest ok: selection/license/path/manifest checks passed")


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--dest",
        type=Path,
        default=DEFAULT_DEST,
        help="destination directory (default: data/global/subaru-dit-defs)",
    )
    parser.add_argument(
        "--selftest",
        action="store_true",
        help="run offline selection/license/manifest checks and exit",
    )
    parser.add_argument("--quiet", action="store_true", help="suppress per-file output")
    args = parser.parse_args(argv)

    if args.selftest:
        selftest()
        return 0

    try:
        manifest = run_fetch(args.dest, quiet=args.quiet)
    except Exception as exc:  # noqa: BLE001 - CLI boundary
        print(f"error: {exc}", file=sys.stderr)
        return 1
    if not args.quiet:
        print(
            f"wrote {manifest['selection']['files']} files, "
            f"{manifest['selection']['bytes']} bytes to {args.dest} "
            f"(commit {manifest['commit'][:12]})"
        )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
