#!/usr/bin/env python3
"""Package portable OpenLaunch-TR Linux/Windows bundles (WP26).

Standard-library only (tarfile, gzip, zipfile, hashlib, json, pathlib). Zero
pip deps, no Rust/Cargo changes. Builds deterministic, self-contained archives
from already-built binaries (and an optional SQLite database) plus launchers,
README, MANIFEST.json and SHA256SUMS:

* Linux  : ``openlaunch-tr-<version>-linux-<arch>.tar.gz``
  contents: ``openlaunch-cli`` (0755), ``openlaunch.sh`` (0755, POSIX sh),
  ``README.txt``, ``MANIFEST.json``, ``SHA256SUMS`` and, when ``--db`` is
  given, ``data/openlaunch_unified.sqlite`` (full) or
  ``data/openlaunch_turkey_core.sqlite`` (core Turkish slice).
* Windows: ``openlaunch-tr-<version>-windows-<arch>.zip``
  contents: ``openlaunch-cli.exe``, ``openlaunch.cmd`` (CRLF line endings),
  ``openlaunch.ps1`` (CRLF), ``README.txt``, ``MANIFEST.json``,
  ``SHA256SUMS`` and the same optional DB path.

Launchers
~~~~~~~~~
Both launchers locate the binary next to the script, choose the database as
follows (unless ``OPENLAUNCH_UNIFIED_DB`` is already set by the user):
prefer ``data/openlaunch_unified.sqlite`` (full DB) when present, else fall
back to ``data/openlaunch_turkey_core.sqlite`` (Turkish core slice). They
export the chosen path as ``OPENLAUNCH_UNIFIED_DB`` (honoured by the CLI's
default DB lookup) and invoke the CLI; with no arguments they start the local
web GUI on ``127.0.0.1:${OPENLAUNCH_PORT:-8080}``. The CLI opens the database
read-only (SQLite mode=ro / query_only). Every bundled record keeps
``vehicle_verified=0`` (false): no record is verified on a real vehicle.

CLI
~~~
    python3 -B tools/package_portable.py \\
        --bin target/release/openlaunch-cli \\
        --bin target/x86_64-pc-windows-msvc/release/openlaunch-cli.exe \\
        --db data/openlaunch_turkey_core.sqlite \\
        --out-dir dist

Options:
  --bin PATH          repeatable; auto-detects linux (openlaunch-cli) vs
                      windows (openlaunch-cli.exe); a directory containing
                      those files is also accepted; explicit ``linux=PATH`` or
                      ``windows=PATH`` overrides detection.
  --db PATH           optional SQLite DB to include; read-only, never
                      modified; symlinks are refused.
  --db-kind KIND      ``core`` -> data/openlaunch_turkey_core.sqlite,
                      ``full`` -> data/openlaunch_unified.sqlite. If omitted,
                      auto-detected from the DB filename (contains "core" ->
                      core, otherwise full).
  --out-dir DIR       output directory (default: ``dist/`` under repo root).
  --version VER       package version (default: read from
                      crates/openlaunch-cli/Cargo.toml).
  --target TARGET     ``linux`` and/or ``windows`` (repeatable; default both).
  --arch ARCH         override architecture token in artifact filenames
                      (default: x86_64 for linux, x64 for windows, mapped from
                      platform.machine()).
  --name NAME         artifact base name (default: ``openlaunch-tr``).
  --selftest          build fake binaries/DB in a temp dir under /tmp/opencode,
                      inspect both archive formats, launcher behavior, manifest,
                      checksums, determinism and clean errors; touches no repo
                      files.

Inputs are validated as regular files and symlinks are rejected (both
binaries and DB). Archives are assembled in a temp file inside ``--out-dir``
and atomically renamed with ``os.replace``; source files/directories are
never written. Archive entries have fixed timestamps/ordering so repeated
runs over identical inputs produce byte-identical archives.
"""

from __future__ import annotations

import argparse
import gzip
import hashlib
import io
import json
import os
import platform
import re
import shutil
import stat
import subprocess
import sys
import tarfile
import tempfile
import zipfile
from pathlib import Path

sys.dont_write_bytecode = True

TOOLS = Path(__file__).resolve().parent
ROOT = TOOLS.parent
DEFAULT_OUT_DIR = ROOT / "dist"
DEFAULT_NAME = "openlaunch-tr"
TARGETS: tuple[str, ...] = ("linux", "windows")

DB_ARCHIVE_PATHS: dict[str, str] = {
    "full": "data/openlaunch_unified.sqlite",
    "core": "data/openlaunch_turkey_core.sqlite",
}

FIXED_TAR_MTIME = 1704067200  # 2024-01-01T00:00:00Z
ZIP_DATE_TIME = (1980, 1, 1, 0, 0, 0)
CHUNK_SIZE = 1024 * 1024
_SAFE_TOKEN = re.compile(r"^[A-Za-z0-9][A-Za-z0-9._+-]*$")


class PackError(RuntimeError):
    """Clean, user-facing packaging error."""


# ---------------------------------------------------------------------------
# Small helpers
# ---------------------------------------------------------------------------
def _sha256_file(path: Path) -> str:
    digest = hashlib.sha256()
    with open(path, "rb") as fh:
        while True:
            chunk = fh.read(CHUNK_SIZE)
            if not chunk:
                break
            digest.update(chunk)
    return digest.hexdigest()


def _validate_token(value: str, label: str) -> str:
    if not isinstance(value, str) or not _SAFE_TOKEN.match(value) or ".." in value:
        raise PackError(
            f"invalid {label} {value!r}; use letters/digits/._+- only "
            "(no path separators, spaces or '..')"
        )
    return value


def default_arch(target: str, machine: str | None = None) -> str:
    raw = (machine if machine is not None else platform.machine()) or ""
    low = raw.strip().lower()
    if target == "windows":
        mapping = {
            "x86_64": "x64",
            "amd64": "x64",
            "x64": "x64",
            "aarch64": "arm64",
            "arm64": "arm64",
            "i386": "x86",
            "i686": "x86",
            "x86": "x86",
        }
        return mapping.get(low, low.replace(" ", "_") or "x64")
    mapping = {
        "x86_64": "x86_64",
        "amd64": "x86_64",
        "x64": "x86_64",
        "aarch64": "aarch64",
        "arm64": "aarch64",
        "i386": "x86",
        "i686": "x86",
        "x86": "x86",
    }
    return mapping.get(low, low.replace(" ", "_") or "x86_64")


def read_default_version() -> str:
    cargo = ROOT / "crates" / "openlaunch-cli" / "Cargo.toml"
    if not cargo.is_file():
        raise PackError(
            f"cannot read default version: {cargo} not found; pass --version"
        )
    try:
        text = cargo.read_text(encoding="utf-8")
    except OSError as exc:
        raise PackError(f"cannot read {cargo}: {exc}") from exc
    section = None
    fallback = None
    for line in text.splitlines():
        stripped = line.strip()
        if stripped.startswith("[") and stripped.endswith("]"):
            section = stripped
            continue
        match = re.match(r'^version\s*=\s*"([^"]+)"', stripped)
        if match:
            if section == "[package]":
                return match.group(1)
            if fallback is None:
                fallback = match.group(1)
    if fallback:
        return fallback
    raise PackError(f"no version found in {cargo}; pass --version")


def _validate_input_file(path: Path, label: str) -> Path:
    try:
        st = os.lstat(path)
    except FileNotFoundError as exc:
        raise PackError(f"{label} not found: {path}") from exc
    except OSError as exc:
        raise PackError(f"cannot inspect {label} {path}: {exc}") from exc
    if stat.S_ISLNK(st.st_mode):
        raise PackError(f"refusing symlink {label}: {path}")
    if not stat.S_ISREG(st.st_mode):
        raise PackError(f"{label} is not a regular file: {path}")
    return path


# ---------------------------------------------------------------------------
# Launchers and README (generated content, deterministic)
# ---------------------------------------------------------------------------
LINUX_LAUNCHER = """#!/bin/sh
# OpenLaunch-TR portable launcher (Linux).
# - Runs the openlaunch-cli binary next to this script.
# - Database selection: if OPENLAUNCH_UNIFIED_DB is not already set, prefers
#   data/openlaunch_unified.sqlite (full DB) when present, otherwise falls
#   back to data/openlaunch_turkey_core.sqlite (Turkish core slice).
#   The CLI opens the database read-only; all bundled records keep
#   vehicle_verified=0 (false) and are never claimed as real-vehicle verified.
# - With no arguments starts the local web GUI on 127.0.0.1:8080; set
#   OPENLAUNCH_PORT to choose another port (or pass any CLI command/args).
set -u
DIR=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
BIN="$DIR/openlaunch-cli"
if [ ! -x "$BIN" ]; then
  echo "openlaunch-cli not found or not executable next to openlaunch.sh: $BIN" >&2
  exit 1
fi
if [ -z "${OPENLAUNCH_UNIFIED_DB:-}" ]; then
  if [ -f "$DIR/data/openlaunch_unified.sqlite" ]; then
    OPENLAUNCH_UNIFIED_DB="$DIR/data/openlaunch_unified.sqlite"
  elif [ -f "$DIR/data/openlaunch_turkey_core.sqlite" ]; then
    OPENLAUNCH_UNIFIED_DB="$DIR/data/openlaunch_turkey_core.sqlite"
  fi
  if [ -n "${OPENLAUNCH_UNIFIED_DB:-}" ]; then
    export OPENLAUNCH_UNIFIED_DB
  fi
fi
if [ "$#" -eq 0 ]; then
  exec "$BIN" web "127.0.0.1:${OPENLAUNCH_PORT:-8080}"
fi
exec "$BIN" "$@"
"""

WINDOWS_CMD = """@echo off
rem OpenLaunch-TR portable launcher (Windows cmd.exe).
rem Runs openlaunch-cli.exe next to this script.
rem Database selection: if OPENLAUNCH_UNIFIED_DB is not already set, prefers
rem data\\openlaunch_unified.sqlite (full DB) when present, otherwise falls
rem back to data\\openlaunch_turkey_core.sqlite (Turkish core slice).
rem The CLI opens the database read-only; all bundled records keep
rem vehicle_verified=0 (false) and are never claimed as real-vehicle verified.
rem With no arguments starts the local web GUI on 127.0.0.1:8080; set
rem OPENLAUNCH_PORT to choose another port, or pass any CLI command/args.
setlocal
set "ROOT=%~dp0"
set "EXE=%ROOT%openlaunch-cli.exe"
if not exist "%EXE%" goto :missing
if defined OPENLAUNCH_UNIFIED_DB goto :db_ready
if exist "%ROOT%data\\openlaunch_unified.sqlite" set "OPENLAUNCH_UNIFIED_DB=%ROOT%data\\openlaunch_unified.sqlite"
if not defined OPENLAUNCH_UNIFIED_DB if exist "%ROOT%data\\openlaunch_turkey_core.sqlite" set "OPENLAUNCH_UNIFIED_DB=%ROOT%data\\openlaunch_turkey_core.sqlite"
:db_ready
if "%~1"=="" goto :web
"%EXE%" %*
exit /b %ERRORLEVEL%
:web
if defined OPENLAUNCH_PORT goto :web_port
"%EXE%" web 127.0.0.1:8080
exit /b %ERRORLEVEL%
:web_port
"%EXE%" web "127.0.0.1:%OPENLAUNCH_PORT%"
exit /b %ERRORLEVEL%
:missing
echo openlaunch-cli.exe not found next to openlaunch.cmd: %EXE% 1>&2
exit /b 1
"""

WINDOWS_PS1 = """# OpenLaunch-TR portable launcher (Windows PowerShell).
# Runs openlaunch-cli.exe next to this script.
# Database selection: if OPENLAUNCH_UNIFIED_DB is not already set, prefers
# data\\openlaunch_unified.sqlite (full DB) when present, otherwise falls back
# to data\\openlaunch_turkey_core.sqlite (Turkish core slice). The CLI opens
# the database read-only; every bundled record keeps vehicle_verified=0.
# With no arguments starts the local web GUI on 127.0.0.1:8080 (override with
# OPENLAUNCH_PORT), or pass any CLI command/arguments.
$ErrorActionPreference = "Stop"
$Root = Split-Path -Parent $MyInvocation.MyCommand.Path
$Exe = Join-Path $Root "openlaunch-cli.exe"
if (-not (Test-Path -LiteralPath $Exe -PathType Leaf)) {
    [Console]::Error.WriteLine("openlaunch-cli.exe not found next to openlaunch.ps1: $Exe")
    exit 1
}
if (-not $env:OPENLAUNCH_UNIFIED_DB) {
    $FullDb = Join-Path $Root "data\\openlaunch_unified.sqlite"
    $CoreDb = Join-Path $Root "data\\openlaunch_turkey_core.sqlite"
    if (Test-Path -LiteralPath $FullDb -PathType Leaf) {
        $env:OPENLAUNCH_UNIFIED_DB = $FullDb
    } elseif (Test-Path -LiteralPath $CoreDb -PathType Leaf) {
        $env:OPENLAUNCH_UNIFIED_DB = $CoreDb
    }
}
if ($args.Count -eq 0) {
    $Port = if ($env:OPENLAUNCH_PORT) { $env:OPENLAUNCH_PORT } else { "8080" }
    & $Exe web "127.0.0.1:$Port"
} else {
    & $Exe @args
}
exit $LASTEXITCODE
"""


def _to_crlf(text: str) -> bytes:
    normalized = text.replace("\r\n", "\n").replace("\r", "\n")
    return normalized.replace("\n", "\r\n").encode("ascii")


def linux_launcher_bytes() -> bytes:
    return LINUX_LAUNCHER.replace("\r\n", "\n").encode("utf-8")


def windows_cmd_bytes() -> bytes:
    return _to_crlf(WINDOWS_CMD)


def windows_ps1_bytes() -> bytes:
    return _to_crlf(WINDOWS_PS1)


def make_readme(
    target: str,
    version: str,
    artifact: str,
    db_kind: str | None,
    db_arcname: str | None,
) -> bytes:
    if db_kind and db_arcname:
        bundled = (
            f"Bundled database: {db_arcname} ({db_kind}).\n"
            "Paket ile gelen veritabani: " + db_arcname + " (" + db_kind + ").\n"
        )
    else:
        bundled = (
            "Bundled database: none. Place a unified SQLite file under data/ "
            "(or set OPENLAUNCH_UNIFIED_DB / pass --unified-db).\n"
            "Paket ile veritabani gelmiyor. data/ altina koyun veya "
            "OPENLAUNCH_UNIFIED_DB / --unified-db kullanin.\n"
        )
    if target == "linux":
        quickstart = """Quick start (English)
--------------------
1. Extract:   tar -xzf {artifact}
2. Run:       ./openlaunch.sh                 (web GUI on 127.0.0.1:8080)
              ./openlaunch.sh --help          (CLI help)
              ./openlaunch.sh search --brand renault --kind dtc
   Or call the binary directly: ./openlaunch-cli --help

Hizli baslangic (Turkce)
------------------------
1. Cikartin:  tar -xzf {artifact}
2. Calistirin: ./openlaunch.sh                (web arayuzu 127.0.0.1:8080)
               ./openlaunch.sh --help         (CLI yardimi)
   Dogrudan binary: ./openlaunch-cli --help
""".format(artifact=artifact)
    else:
        quickstart = """Quick start (English)
--------------------
1. Extract the .zip to a folder.
2. Run openlaunch.cmd (or right-click openlaunch.ps1 -> Run with PowerShell)
   for the web GUI on 127.0.0.1:8080, or run:
       openlaunch.cmd --help
       openlaunch.cmd search --brand renault --kind dtc
   Or call the binary directly: openlaunch-cli.exe --help

Hizli baslangic (Turkce)
------------------------
1. .zip dosyasini bir klasore cikartin.
2. openlaunch.cmd dosyasini calistirin (veya openlaunch.ps1 -> PowerShell ile
   calistirin) veya:
       openlaunch.cmd --help
   Dogrudan binary: openlaunch-cli.exe --help
""".format(artifact=artifact)
    text = f"""OpenLaunch-TR portable package
=============================
Version : {version}
Target  : {target}
Archive : {artifact}

{quickstart}
Database selection / Veritabani secimi
--------------------------------------
- Launchers prefer data/openlaunch_unified.sqlite (full DB) if present,
  otherwise data/openlaunch_turkey_core.sqlite (Turkish core slice).
- Set OPENLAUNCH_UNIFIED_DB=/path/to/file.sqlite to choose a database
  explicitly; CLI flags such as --unified-db <path> also override it.
- {bundled.strip()}
- Default web address is 127.0.0.1:8080; set OPENLAUNCH_PORT to change port.

Safety and provenance / Guvenlik ve kaynak bilgisi
--------------------------------------------------
- The SQLite database is opened read-only (SQLite mode=ro / query_only).
- Every bundled record keeps vehicle_verified=0 (false): imported/glossary
  data is NOT verified on a real vehicle. Use the app's read-only modes and
  safety gates for any real-vehicle connection.
- Paketteki tum kayitlar vehicle_verified=0 (false) olarak kalir; gercek arac
  uzerinde dogrulanmis sayilmazlar. Veritabani salt-okunur (read-only) acilir.
- See MANIFEST.json and SHA256SUMS for file hashes and bundle metadata.
"""
    return text.encode("utf-8")


# ---------------------------------------------------------------------------
# Input resolution
# ---------------------------------------------------------------------------
def _register_binary(bins: dict[str, Path], path: Path, forced: str | None = None) -> None:
    if forced is not None:
        target = forced
    else:
        base = path.name.lower()
        if base == "openlaunch-cli.exe":
            target = "windows"
        elif base == "openlaunch-cli":
            target = "linux"
        else:
            raise PackError(
                f"cannot infer target from binary name {path.name!r}; "
                "name it openlaunch-cli / openlaunch-cli.exe, pass a directory "
                "containing them, or use linux=PATH / windows=PATH"
            )
    if target not in TARGETS:
        raise PackError(f"unknown binary target {target!r}; expected linux or windows")
    label = f"{target} binary"
    validated = _validate_input_file(path, label)
    if target in bins:
        raise PackError(
            f"duplicate {target} binary: {path} (already have {bins[target]})"
        )
    bins[target] = validated


def resolve_binaries(bin_args: list[str]) -> dict[str, Path]:
    if not bin_args:
        raise PackError(
            "no --bin supplied; pass openlaunch-cli and/or openlaunch-cli.exe "
            "(or a directory containing them)"
        )
    bins: dict[str, Path] = {}
    for raw in bin_args:
        text = str(raw)
        forced = None
        if text.startswith("linux=") or text.startswith("windows="):
            forced, _, remainder = text.partition("=")
            if not remainder:
                raise PackError(f"missing path after {forced}= in --bin")
            candidate = Path(remainder)
        else:
            candidate = Path(text)
        if forced is None:
            try:
                cst = os.lstat(candidate)
            except FileNotFoundError as exc:
                raise PackError(f"binary not found: {candidate}") from exc
            except OSError as exc:
                raise PackError(f"cannot inspect binary {candidate}: {exc}") from exc
            if stat.S_ISLNK(cst.st_mode):
                raise PackError(f"refusing symlink binary path: {candidate}")
            if stat.S_ISDIR(cst.st_mode):
                found = False
                for fname in ("openlaunch-cli", "openlaunch-cli.exe"):
                    sub = candidate / fname
                    if os.path.lexists(sub):
                        found = True
                        _register_binary(bins, sub)
                if not found:
                    raise PackError(
                        "binary directory contains neither openlaunch-cli nor "
                        f"openlaunch-cli.exe: {candidate}"
                    )
                continue
        _register_binary(bins, candidate, forced)
    return bins


def resolve_database(
    db: str | os.PathLike | None, db_kind: str | None
) -> dict | None:
    if db is None:
        if db_kind is not None:
            raise PackError("--db-kind requires --db")
        return None
    path = _validate_input_file(Path(db), "database")
    if db_kind is not None:
        if db_kind not in DB_ARCHIVE_PATHS:
            raise PackError(f"invalid --db-kind {db_kind!r}; expected core or full")
        kind = db_kind
    else:
        kind = "core" if "core" in path.name.lower() else "full"
    return {
        "kind": kind,
        "source": path,
        "arcname": DB_ARCHIVE_PATHS[kind],
        "size": path.stat().st_size,
        "sha256": _sha256_file(path),
    }


# ---------------------------------------------------------------------------
# Payload + archive writers
# ---------------------------------------------------------------------------
def _payload_bytes(arcname: str, data: bytes, mode: int) -> dict:
    return {
        "arcname": arcname,
        "mode": mode,
        "bytes": data,
        "source": None,
        "size": len(data),
        "sha256": hashlib.sha256(data).hexdigest(),
    }


def _payload_file(arcname: str, source: Path, size: int, sha256: str, mode: int) -> dict:
    return {
        "arcname": arcname,
        "mode": mode,
        "bytes": None,
        "source": source,
        "size": size,
        "sha256": sha256,
    }


def _build_manifest(
    name: str,
    version: str,
    target: str,
    arch: str,
    artifact: str,
    db_info: dict | None,
    payload_files: list[dict],
) -> bytes:
    files = [
        {
            "path": entry["arcname"],
            "size": entry["size"],
            "sha256": entry["sha256"],
            "mode": f"0{entry['mode']:o}",
        }
        for entry in sorted(payload_files, key=lambda e: e["arcname"])
    ]
    database = None
    if db_info is not None:
        database = {
            "kind": db_info["kind"],
            "path": db_info["arcname"],
            "bytes": db_info["size"],
            "sha256": db_info["sha256"],
        }
    manifest = {
        "schema": 1,
        "name": name,
        "version": version,
        "target": target,
        "arch": arch,
        "artifact": artifact,
        "database": database,
        "files": files,
        "notes": {
            "vehicle_verified": (
                "All bundled records keep vehicle_verified=0 (false); no record "
                "is verified on a real vehicle."
            ),
            "database_access": (
                "SQLite database is opened read-only (mode=ro / query_only)."
            ),
            "database_selection": (
                "Launchers prefer data/openlaunch_unified.sqlite (full) then "
                "data/openlaunch_turkey_core.sqlite (core); override with "
                "OPENLAUNCH_UNIFIED_DB or --unified-db."
            ),
        },
    }
    return (
        json.dumps(manifest, ensure_ascii=False, indent=2, sort_keys=True) + "\n"
    ).encode("utf-8")


def _build_sha256sums(payload_files: list[dict]) -> bytes:
    lines = [
        f"{entry['sha256']}  {entry['arcname']}\n"
        for entry in sorted(payload_files, key=lambda e: e["arcname"])
    ]
    return "".join(lines).encode("utf-8")


def _entries_for_archive(payload_files: list[dict]) -> list[dict]:
    entries: list[dict] = []
    dirs: set[str] = set()
    for entry in payload_files:
        parts = entry["arcname"].split("/")
        for i in range(1, len(parts)):
            dirs.add("/".join(parts[:i]) + "/")
    for dirname in sorted(dirs):
        entries.append(
            {"arcname": dirname, "dir": True, "mode": 0o755, "bytes": b"", "source": None, "size": 0}
        )
    for entry in payload_files:
        item = dict(entry)
        item["dir"] = False
        entries.append(item)
    entries.sort(key=lambda e: e["arcname"])
    return entries


def _tar_info(arcname: str, mode: int, size: int, is_dir: bool) -> tarfile.TarInfo:
    info = tarfile.TarInfo(arcname)
    info.uid = 0
    info.gid = 0
    info.uname = ""
    info.gname = ""
    info.mtime = FIXED_TAR_MTIME
    if is_dir:
        info.type = tarfile.DIRTYPE
        info.mode = 0o755
        info.size = 0
    else:
        info.type = tarfile.REGTYPE
        info.mode = mode
        info.size = size
    return info


def _write_tar_gz(tmp_path: Path, entries: list[dict]) -> None:
    with open(tmp_path, "wb") as raw:
        with gzip.GzipFile(
            filename="", mode="wb", fileobj=raw, mtime=0, compresslevel=9
        ) as gz:
            with tarfile.open(
                fileobj=gz, mode="w", format=tarfile.USTAR_FORMAT
            ) as tf:
                for entry in entries:
                    if entry["dir"]:
                        tf.addfile(
                            _tar_info(entry["arcname"], 0o755, 0, True)
                        )
                    elif entry["bytes"] is not None:
                        data = entry["bytes"]
                        tf.addfile(
                            _tar_info(entry["arcname"], entry["mode"], len(data), False),
                            io.BytesIO(data),
                        )
                    else:
                        with open(entry["source"], "rb") as fh:
                            tf.addfile(
                                _tar_info(
                                    entry["arcname"],
                                    entry["mode"],
                                    entry["size"],
                                    False,
                                ),
                                fh,
                            )


def _zip_info(arcname: str, mode: int, is_dir: bool) -> zipfile.ZipInfo:
    info = zipfile.ZipInfo(arcname, date_time=ZIP_DATE_TIME)
    info.create_system = 3  # Unix, so external_attr carries POSIX modes
    if is_dir:
        info.compress_type = zipfile.ZIP_STORED
        info.external_attr = ((0o40000 | 0o755) << 16) | 0x10
        info._compresslevel = 0
    else:
        info.compress_type = zipfile.ZIP_DEFLATED
        info.external_attr = (0o100000 | mode) << 16
        info._compresslevel = 9
    return info


def _write_zip(tmp_path: Path, entries: list[dict]) -> None:
    with zipfile.ZipFile(
        tmp_path,
        "w",
        compression=zipfile.ZIP_DEFLATED,
        compresslevel=9,
    ) as zf:
        for entry in entries:
            if entry["dir"]:
                zf.writestr(_zip_info(entry["arcname"], 0o755, True), b"")
            elif entry["bytes"] is not None:
                zf.writestr(
                    _zip_info(entry["arcname"], entry["mode"], False),
                    entry["bytes"],
                )
            else:
                info = _zip_info(entry["arcname"], entry["mode"], False)
                with open(entry["source"], "rb") as src, zf.open(info, "w") as dst:
                    while True:
                        chunk = src.read(CHUNK_SIZE)
                        if not chunk:
                            break
                        dst.write(chunk)


# ---------------------------------------------------------------------------
# Public packaging API
# ---------------------------------------------------------------------------
def artifact_name(name: str, version: str, target: str, arch: str) -> str:
    if target == "linux":
        return f"{name}-{version}-linux-{arch}.tar.gz"
    if target == "windows":
        return f"{name}-{version}-windows-{arch}.zip"
    raise PackError(f"unknown target {target!r}")


def package_portable(
    *,
    bin_args: list[str],
    db: str | os.PathLike | None = None,
    db_kind: str | None = None,
    out_dir: str | os.PathLike | None = None,
    version: str | None = None,
    targets: list[str] | None = None,
    arch: str | None = None,
    name: str = DEFAULT_NAME,
) -> list[dict]:
    if targets is None or not targets:
        target_list = list(TARGETS)
    else:
        target_list = []
        for target in targets:
            if target not in TARGETS:
                raise PackError(
                    f"invalid target {target!r}; expected linux and/or windows"
                )
            if target not in target_list:
                target_list.append(target)

    _validate_token(name, "name")
    resolved_version = _validate_token(
        version if version is not None else read_default_version(), "version"
    )
    if arch is not None:
        _validate_token(arch, "arch")

    bins = resolve_binaries(bin_args)
    missing = [t for t in target_list if t not in bins]
    if missing:
        raise PackError(
            "missing binary for target(s): "
            + ", ".join(missing)
            + " (pass --bin path/to/openlaunch-cli"
            + (" / openlaunch-cli.exe" if len(missing) > 1 or "windows" in missing else "")
            + " or restrict --target)"
        )
    db_info = resolve_database(db, db_kind)

    out_path = Path(out_dir) if out_dir is not None else DEFAULT_OUT_DIR
    if out_path.exists() and not out_path.is_dir():
        raise PackError(f"--out-dir exists and is not a directory: {out_path}")
    try:
        out_path.mkdir(parents=True, exist_ok=True)
    except OSError as exc:
        raise PackError(f"cannot create --out-dir {out_path}: {exc}") from exc

    results: list[dict] = []
    for target in target_list:
        target_arch = _validate_token(arch or default_arch(target), "arch")
        artifact = artifact_name(name, resolved_version, target, target_arch)
        payload: list[dict] = []

        if target == "linux":
            bin_arc = "openlaunch-cli"
            binary = bins["linux"]
            payload.append(
                _payload_file(
                    bin_arc,
                    binary,
                    binary.stat().st_size,
                    _sha256_file(binary),
                    0o755,
                )
            )
            payload.append(
                _payload_bytes("openlaunch.sh", linux_launcher_bytes(), 0o755)
            )
        else:
            bin_arc = "openlaunch-cli.exe"
            binary = bins["windows"]
            payload.append(
                _payload_file(
                    bin_arc,
                    binary,
                    binary.stat().st_size,
                    _sha256_file(binary),
                    0o755,
                )
            )
            payload.append(
                _payload_bytes("openlaunch.cmd", windows_cmd_bytes(), 0o644)
            )
            payload.append(
                _payload_bytes("openlaunch.ps1", windows_ps1_bytes(), 0o644)
            )

        if db_info is not None:
            payload.append(
                _payload_file(
                    db_info["arcname"],
                    db_info["source"],
                    db_info["size"],
                    db_info["sha256"],
                    0o644,
                )
            )

        readme = make_readme(
            target,
            resolved_version,
            artifact,
            db_info["kind"] if db_info else None,
            db_info["arcname"] if db_info else None,
        )
        payload.append(_payload_bytes("README.txt", readme, 0o644))

        manifest_bytes = _build_manifest(
            name,
            resolved_version,
            target,
            target_arch,
            artifact,
            db_info,
            payload,
        )
        sums_bytes = _build_sha256sums(payload)
        payload.append(_payload_bytes("MANIFEST.json", manifest_bytes, 0o644))
        payload.append(_payload_bytes("SHA256SUMS", sums_bytes, 0o644))

        entries = _entries_for_archive(payload)
        final_path = out_path / artifact
        inputs = [("binary", binary)]
        if db_info is not None:
            inputs.append(("database", db_info["source"]))
        for input_label, input_path in inputs:
            try:
                if final_path.resolve() == input_path.resolve():
                    raise PackError(
                        f"refusing to overwrite source {input_label} with archive: {final_path}"
                    )
            except OSError:
                pass
        fd, tmp_name = tempfile.mkstemp(prefix=f".{artifact}.tmp.", dir=str(out_path))
        os.close(fd)
        tmp_path = Path(tmp_name)
        try:
            if target == "linux":
                _write_tar_gz(tmp_path, entries)
            else:
                _write_zip(tmp_path, entries)
            os.chmod(tmp_path, 0o644)
            with open(tmp_path, "rb") as fh:
                os.fsync(fh.fileno())
            archive_size = tmp_path.stat().st_size
            archive_sha = _sha256_file(tmp_path)
            os.replace(tmp_path, final_path)
        except Exception:
            try:
                tmp_path.unlink()
            except OSError:
                pass
            raise

        results.append(
            {
                "target": target,
                "arch": target_arch,
                "artifact": artifact,
                "path": str(final_path),
                "bytes": archive_size,
                "mib": round(archive_size / 1048576.0, 3),
                "sha256": archive_sha,
                "db_kind": db_info["kind"] if db_info else None,
                "db_arcname": db_info["arcname"] if db_info else None,
                "version": resolved_version,
                "name": name,
            }
        )
    return results


# ---------------------------------------------------------------------------
# Selftest
# ---------------------------------------------------------------------------
def _tmp_root() -> str | None:
    preferred = Path("/tmp/opencode")
    if preferred.is_dir():
        return str(preferred)
    return None


def _expect_pack_error(fn, fragment: str, label: str) -> str:
    try:
        fn()
    except PackError as exc:
        message = str(exc)
        if fragment.lower() not in message.lower():
            raise AssertionError(
                f"{label}: expected error containing {fragment!r}, got {message!r}"
            )
        return message
    raise AssertionError(f"{label}: expected PackError, none raised")


def _check_readme(text: str, label: str) -> None:
    assert "vehicle_verified" in text, f"{label}: README missing vehicle_verified"
    low = text.lower()
    assert "read-only" in low or "read only" in low, f"{label}: README missing read-only note"
    assert "data/openlaunch_unified.sqlite" in text, f"{label}: README missing full DB path"
    assert "data/openlaunch_turkey_core.sqlite" in text, f"{label}: README missing core DB path"
    assert "OPENLAUNCH_UNIFIED_DB" in text, f"{label}: README missing env override note"


def _verify_manifest_and_sums(
    files: dict[str, bytes],
    modes: dict[str, int],
    *,
    target: str,
    arch: str,
    version: str,
    expected_db_path: str | None,
    label: str,
) -> dict:
    assert "MANIFEST.json" in files and "SHA256SUMS" in files, f"{label}: metadata missing"
    manifest = json.loads(files["MANIFEST.json"].decode("utf-8"))
    assert manifest["target"] == target, f"{label}: manifest target"
    assert manifest["arch"] == arch, f"{label}: manifest arch"
    assert manifest["version"] == version, f"{label}: manifest version"
    payload_names = set(files) - {"MANIFEST.json", "SHA256SUMS"}
    listed = {entry["path"]: entry for entry in manifest["files"]}
    assert set(listed) == payload_names, (
        f"{label}: manifest files mismatch: {set(listed) ^ payload_names}"
    )
    for path, data in files.items():
        if path in ("MANIFEST.json", "SHA256SUMS"):
            continue
        digest = hashlib.sha256(data).hexdigest()
        assert listed[path]["size"] == len(data), f"{label}: size mismatch {path}"
        assert listed[path]["sha256"] == digest, f"{label}: sha mismatch {path}"
        assert int(listed[path]["mode"], 8) == modes[path], (
            f"{label}: manifest mode mismatch {path}: "
            f"{listed[path]['mode']} vs {oct(modes[path])}"
        )

    sums: dict[str, str] = {}
    for line in files["SHA256SUMS"].decode("utf-8").splitlines():
        assert "  " in line, f"{label}: malformed SHA256SUMS line {line!r}"
        sha, path = line.split("  ", 1)
        sums[path] = sha
    assert set(sums) == payload_names, f"{label}: SHA256SUMS file set mismatch"
    for path in payload_names:
        assert sums[path] == hashlib.sha256(files[path]).hexdigest(), (
            f"{label}: SHA256SUMS digest mismatch {path}"
        )

    db_entry = manifest["database"]
    if expected_db_path is None:
        assert db_entry is None, f"{label}: expected no database in manifest"
    else:
        assert db_entry is not None and db_entry["path"] == expected_db_path, (
            f"{label}: manifest database path mismatch: {db_entry}"
        )
        assert db_entry["sha256"] == hashlib.sha256(files[expected_db_path]).hexdigest()
        assert db_entry["bytes"] == len(files[expected_db_path])
    notes = manifest["notes"]
    assert "vehicle_verified" in notes["vehicle_verified"]
    assert "read-only" in notes["database_access"].lower()
    return manifest


def selftest() -> None:
    tmp = Path(tempfile.mkdtemp(prefix="wp26-package-selftest-", dir=_tmp_root()))
    try:
        src = tmp / "src"
        src.mkdir()
        out = tmp / "out"
        out2 = tmp / "out2"
        out_nodb = tmp / "out_nodb"
        out_full = tmp / "out_full"
        out_override = tmp / "out_override"
        out_cli = tmp / "out_cli"

        linux_bin = src / "openlaunch-cli"
        linux_bin.write_text(
            "#!/bin/sh\n"
            "printf 'DB=%s\\n' \"${OPENLAUNCH_UNIFIED_DB:-}\"\n"
            "printf 'ARGS='\n"
            "for a in \"$@\"; do printf '[%s]' \"$a\"; done\n"
            "printf '\\n'\n",
            encoding="utf-8",
        )
        os.chmod(linux_bin, 0o700)
        win_bin = src / "openlaunch-cli.exe"
        win_bin.write_bytes(b"MZ" + b"\x00" * 62 + b"fake windows exe payload")
        core_db = src / "openlaunch_turkey_core.sqlite"
        core_db.write_bytes(b"SQLite format 3\x00" + b"core-db-payload-" * 128)
        full_db = src / "openlaunch_unified.sqlite"
        full_db.write_bytes(b"SQLite format 3\x00" + b"full-db-payload-" * 96)

        def snapshot() -> tuple:
            return (
                sorted(p.name for p in src.iterdir()),
                {
                    p.name: (
                        p.stat().st_size,
                        p.stat().st_mtime_ns,
                        hashlib.sha256(p.read_bytes()).hexdigest(),
                    )
                    for p in (linux_bin, win_bin, core_db, full_db)
                },
            )

        before = snapshot()
        assert read_default_version(), "default Cargo.toml version should be non-empty"

        # --- package both targets with core DB (auto-detected by filename) --
        res = package_portable(
            bin_args=[str(linux_bin), str(win_bin)],
            db=str(core_db),
            out_dir=out,
            version="1.2.3",
            targets=["linux", "windows"],
        )
        assert len(res) == 2
        linux_res = next(r for r in res if r["target"] == "linux")
        win_res = next(r for r in res if r["target"] == "windows")
        lin_arch = default_arch("linux")
        win_arch = default_arch("windows")
        assert linux_res["artifact"] == f"openlaunch-tr-1.2.3-linux-{lin_arch}.tar.gz"
        assert win_res["artifact"] == f"openlaunch-tr-1.2.3-windows-{win_arch}.zip"
        assert linux_res["db_kind"] == "core" and win_res["db_kind"] == "core"
        assert Path(linux_res["path"]).is_file() and Path(win_res["path"]).is_file()

        # --- inspect Linux tarball ---------------------------------------
        with tarfile.open(linux_res["path"], "r:gz") as tf:
            members = {m.name: m for m in tf.getmembers()}
            expected_linux = {
                "MANIFEST.json",
                "README.txt",
                "SHA256SUMS",
                "openlaunch-cli",
                "openlaunch.sh",
                "data",
                "data/openlaunch_turkey_core.sqlite",
            }
            assert set(members) == expected_linux, set(members)
            assert members["openlaunch-cli"].mode == 0o755
            assert members["openlaunch.sh"].mode == 0o755
            assert members["README.txt"].mode == 0o644
            assert members["MANIFEST.json"].mode == 0o644
            assert members["SHA256SUMS"].mode == 0o644
            assert members["data"].isdir() and members["data"].mode == 0o755
            assert members["data/openlaunch_turkey_core.sqlite"].mode == 0o644
            lin_files = {
                name: tf.extractfile(m).read()
                for name, m in members.items()
                if m.isfile()
            }
            lin_modes = {name: m.mode for name, m in members.items() if m.isfile()}
        assert lin_files["openlaunch-cli"] == linux_bin.read_bytes()
        assert lin_files["openlaunch.sh"] == linux_launcher_bytes()
        assert lin_files["data/openlaunch_turkey_core.sqlite"] == core_db.read_bytes()
        sh_text = lin_files["openlaunch.sh"].decode("utf-8")
        assert sh_text.startswith("#!/bin/sh\n") and "\r" not in sh_text
        assert "openlaunch-cli" in sh_text and "OPENLAUNCH_UNIFIED_DB" in sh_text
        assert sh_text.index("openlaunch_unified.sqlite") < sh_text.index(
            "openlaunch_turkey_core.sqlite"
        ), "launcher should prefer full DB before core DB"
        _check_readme(lin_files["README.txt"].decode("utf-8"), "linux")
        _verify_manifest_and_sums(
            lin_files,
            lin_modes,
            target="linux",
            arch=lin_arch,
            version="1.2.3",
            expected_db_path="data/openlaunch_turkey_core.sqlite",
            label="linux-core",
        )

        # --- inspect Windows zip ------------------------------------------
        with zipfile.ZipFile(win_res["path"], "r") as zf:
            infos = {zi.filename: zi for zi in zf.infolist()}
            expected_win = {
                "MANIFEST.json",
                "README.txt",
                "SHA256SUMS",
                "openlaunch-cli.exe",
                "openlaunch.cmd",
                "openlaunch.ps1",
                "data/",
                "data/openlaunch_turkey_core.sqlite",
            }
            assert set(infos) == expected_win, set(infos)
            win_files = {
                name: zf.read(name) for name in infos if not name.endswith("/")
            }
            win_modes = {
                name: (infos[name].external_attr >> 16) & 0o777
                for name in infos
                if not name.endswith("/")
            }
        assert win_files["openlaunch-cli.exe"] == win_bin.read_bytes()
        assert win_files["data/openlaunch_turkey_core.sqlite"] == core_db.read_bytes()
        assert win_modes["openlaunch-cli.exe"] == 0o755
        assert win_modes["README.txt"] == 0o644
        assert win_modes["openlaunch.cmd"] == 0o644
        assert win_modes["openlaunch.ps1"] == 0o644
        assert win_modes["data/openlaunch_turkey_core.sqlite"] == 0o644
        cmd_bytes = win_files["openlaunch.cmd"]
        assert b"\r\n" in cmd_bytes
        assert cmd_bytes.replace(b"\r\n", b"").count(b"\n") == 0, "cmd has bare LF"
        assert cmd_bytes.replace(b"\r\n", b"").count(b"\r") == 0, "cmd has bare CR"
        cmd_text = cmd_bytes.decode("ascii")
        assert "openlaunch-cli.exe" in cmd_text
        assert "OPENLAUNCH_UNIFIED_DB" in cmd_text
        assert "data\\openlaunch_unified.sqlite" in cmd_text
        assert "data\\openlaunch_turkey_core.sqlite" in cmd_text
        assert cmd_text.index("openlaunch_unified.sqlite") < cmd_text.index(
            "openlaunch_turkey_core.sqlite"
        ), "cmd launcher should prefer full DB before core DB"
        ps1_bytes = win_files["openlaunch.ps1"]
        assert ps1_bytes.replace(b"\r\n", b"").count(b"\n") == 0, "ps1 has bare LF"
        assert b"openlaunch-cli.exe" in ps1_bytes
        _check_readme(win_files["README.txt"].decode("utf-8"), "windows")
        win_manifest = _verify_manifest_and_sums(
            win_files,
            win_modes,
            target="windows",
            arch=win_arch,
            version="1.2.3",
            expected_db_path="data/openlaunch_turkey_core.sqlite",
            label="windows-core",
        )
        assert win_manifest["database"]["kind"] == "core"

        # --- determinism: second run yields byte-identical archives --------
        res2 = package_portable(
            bin_args=[str(linux_bin), str(win_bin)],
            db=str(core_db),
            out_dir=out2,
            version="1.2.3",
            targets=["linux", "windows"],
        )
        for first, second in zip(res, res2):
            assert first["artifact"] == second["artifact"]
            assert first["sha256"] == second["sha256"], (
                f"non-deterministic archive for {first['target']}"
            )
            assert Path(first["path"]).read_bytes() == Path(second["path"]).read_bytes()

        # --- no DB: data/ omitted from both archives ----------------------
        res_nodb = package_portable(
            bin_args=[str(linux_bin), str(win_bin)],
            db=None,
            out_dir=out_nodb,
            version="1.2.3",
            targets=["linux", "windows"],
        )
        assert len(res_nodb) == 2
        ln = next(r for r in res_nodb if r["target"] == "linux")
        wn = next(r for r in res_nodb if r["target"] == "windows")
        with tarfile.open(ln["path"], "r:gz") as tf:
            ln_names = {m.name for m in tf.getmembers()}
            ln_files = {
                m.name: tf.extractfile(m).read() for m in tf.getmembers() if m.isfile()
            }
            ln_modes = {m.name: m.mode for m in tf.getmembers() if m.isfile()}
        assert not any(n.startswith("data/") or n.endswith(".sqlite") for n in ln_names), ln_names
        assert {"openlaunch-cli", "openlaunch.sh", "README.txt", "MANIFEST.json", "SHA256SUMS"} == ln_names
        _check_readme(ln_files["README.txt"].decode("utf-8"), "linux-nodb")
        _verify_manifest_and_sums(
            ln_files, ln_modes, target="linux", arch=lin_arch, version="1.2.3",
            expected_db_path=None, label="linux-nodb",
        )
        with zipfile.ZipFile(wn["path"], "r") as zf:
            wn_names = set(zf.namelist())
            wn_files = {n: zf.read(n) for n in wn_names if not n.endswith("/")}
            wn_modes = {
                zi.filename: (zi.external_attr >> 16) & 0o777
                for zi in zf.infolist() if not zi.filename.endswith("/")
            }
        assert not any(n.startswith("data/") or n.endswith(".sqlite") for n in wn_names), wn_names
        _verify_manifest_and_sums(
            wn_files, wn_modes, target="windows", arch=win_arch, version="1.2.3",
            expected_db_path=None, label="windows-nodb",
        )

        # --- auto-detect full DB filename + explicit --db-kind override ---
        res_full = package_portable(
            bin_args=[str(linux_bin)],
            db=str(full_db),
            out_dir=out_full,
            version="1.2.3",
            targets=["linux"],
        )
        assert res_full[0]["db_kind"] == "full"
        with tarfile.open(res_full[0]["path"], "r:gz") as tf:
            full_names = {m.name for m in tf.getmembers()}
            full_files = {
                m.name: tf.extractfile(m).read() for m in tf.getmembers() if m.isfile()
            }
            full_modes = {m.name: m.mode for m in tf.getmembers() if m.isfile()}
        assert "data/openlaunch_unified.sqlite" in full_names
        assert "data/openlaunch_turkey_core.sqlite" not in full_names
        assert full_files["data/openlaunch_unified.sqlite"] == full_db.read_bytes()
        _verify_manifest_and_sums(
            full_files, full_modes, target="linux", arch=lin_arch, version="1.2.3",
            expected_db_path="data/openlaunch_unified.sqlite", label="linux-full",
        )
        res_override = package_portable(
            bin_args=[str(win_bin)],
            db=str(full_db),
            db_kind="core",
            out_dir=out_override,
            version="1.2.3",
            targets=["windows"],
        )
        assert res_override[0]["db_kind"] == "core"
        with zipfile.ZipFile(res_override[0]["path"], "r") as zf:
            ov_names = set(zf.namelist())
        assert "data/openlaunch_turkey_core.sqlite" in ov_names
        assert "data/openlaunch_unified.sqlite" not in ov_names

        # --- directory --bin discovery + CLI main -------------------------
        res_dir = package_portable(
            bin_args=[str(src)],
            db=None,
            out_dir=tmp / "out_dirbins",
            version="1.2.3",
            targets=["windows"],
        )
        assert res_dir[0]["target"] == "windows"
        buf = io.StringIO()
        old_stdout = sys.stdout
        try:
            sys.stdout = buf
            rc = main([
                "--bin", str(linux_bin),
                "--db", str(core_db),
                "--out-dir", str(out_cli),
                "--version", "1.2.3",
                "--target", "linux",
            ])
        finally:
            sys.stdout = old_stdout
        assert rc == 0, rc
        assert "openlaunch-tr-1.2.3-linux-" in buf.getvalue()
        assert any(p.name.startswith("openlaunch-tr-1.2.3-linux-") for p in out_cli.iterdir())

        # --- launcher runtime behavior on Linux ---------------------------
        if os.name == "posix":
            extract = tmp / "extract"
            extract.mkdir()
            with tarfile.open(linux_res["path"], "r:gz") as tf:
                for member in tf.getmembers():
                    dest = extract / member.name
                    if member.isdir():
                        dest.mkdir(parents=True, exist_ok=True)
                        os.chmod(dest, 0o755)
                    else:
                        dest.parent.mkdir(parents=True, exist_ok=True)
                        with open(dest, "wb") as fh:
                            fh.write(tf.extractfile(member).read())
                        os.chmod(dest, member.mode)
            base_env = {
                k: v
                for k, v in os.environ.items()
                if k not in ("OPENLAUNCH_UNIFIED_DB", "OPENLAUNCH_PORT")
            }

            def run_launcher(args: list[str] | None = None, extra_env: dict | None = None):
                env = dict(base_env)
                if extra_env:
                    env.update(extra_env)
                proc = subprocess.run(
                    [str(extract / "openlaunch.sh"), *(args or [])],
                    cwd=str(extract),
                    env=env,
                    capture_output=True,
                    text=True,
                    timeout=20,
                )
                assert proc.returncode == 0, proc.stderr
                lines = dict(
                    line.split("=", 1) for line in proc.stdout.splitlines() if "=" in line
                )
                return lines

            out_core = run_launcher()
            assert out_core["DB"] == str(extract / "data" / "openlaunch_turkey_core.sqlite"), out_core
            assert out_core["ARGS"] == "[web][127.0.0.1:8080]", out_core
            out_port = run_launcher(extra_env={"OPENLAUNCH_PORT": "9090"})
            assert out_port["ARGS"] == "[web][127.0.0.1:9090]", out_port
            (extract / "data" / "openlaunch_unified.sqlite").write_bytes(b"full")
            out_full_run = run_launcher(["status", "--json"])
            assert out_full_run["DB"] == str(extract / "data" / "openlaunch_unified.sqlite"), out_full_run
            assert out_full_run["ARGS"] == "[status][--json]", out_full_run
            out_env = run_launcher(["brands"], extra_env={"OPENLAUNCH_UNIFIED_DB": "/custom/db.sqlite"})
            assert out_env["DB"] == "/custom/db.sqlite", out_env

        # --- clean errors: missing binary/DB, wrong target, symlink -------
        _expect_pack_error(
            lambda: package_portable(
                bin_args=[str(src / "missing-cli")], out_dir=tmp / "err1", targets=["linux"],
            ),
            "not found", "missing binary",
        )
        _expect_pack_error(
            lambda: package_portable(
                bin_args=[str(linux_bin)], db=str(src / "missing.sqlite"),
                out_dir=tmp / "err2", targets=["linux"],
            ),
            "not found", "missing database",
        )
        _expect_pack_error(
            lambda: package_portable(
                bin_args=[str(linux_bin)], out_dir=tmp / "err3", targets=["windows"],
            ),
            "missing binary", "missing windows binary",
        )
        _expect_pack_error(
            lambda: package_portable(
                bin_args=[], out_dir=tmp / "err4", targets=["linux"],
            ),
            "no --bin", "no bin argument",
        )
        link_bin = src / "symlink-cli"
        link_db = src / "symlink-db.sqlite"
        symlink_ok = True
        try:
            os.symlink(linux_bin, link_bin)
            os.symlink(core_db, link_db)
        except OSError:
            symlink_ok = False
        if symlink_ok:
            _expect_pack_error(
                lambda: package_portable(
                    bin_args=[f"linux={link_bin}"], out_dir=tmp / "err5", targets=["linux"],
                ),
                "symlink", "symlink binary",
            )
            _expect_pack_error(
                lambda: package_portable(
                    bin_args=[str(linux_bin)], db=str(link_db),
                    out_dir=tmp / "err6", targets=["linux"],
                ),
                "symlink", "symlink database",
            )
            link_bin.unlink()
            link_db.unlink()
        err = io.StringIO()
        old_stderr = sys.stderr
        try:
            sys.stderr = err
            rc = main(["--bin", str(src / "missing-cli"), "--out-dir", str(tmp / "err7")])
        finally:
            sys.stderr = old_stderr
        assert rc == 1 and "error" in err.getvalue().lower()

        # --- source directory/files untouched ------------------------------
        assert snapshot() == before, "source files or directory changed"
        assert _sha256_file(core_db) == before[1][core_db.name][2]
        assert not any(p.name.startswith(".") and p.name.endswith(".tmp") for p in out.iterdir())

        print(
            "selftest OK: package_portable — linux tar.gz + windows zip built "
            f"(modes 0755 launcher/binary, CRLF cmd/ps1, DB included/omitted, "
            f"full/core auto-detect + override), manifest/SHA256SUMS verified, "
            f"{linux_res['artifact']} and {win_res['artifact']} deterministic, "
            "launcher DB precedence + port/args verified, clean errors + "
            "symlink rejection verified, source untouched"
        )
    finally:
        shutil.rmtree(tmp, ignore_errors=True)


# ---------------------------------------------------------------------------
# CLI
# ---------------------------------------------------------------------------
def parse_args(argv: list[str] | None = None) -> argparse.Namespace:
    parser = argparse.ArgumentParser(
        description=(
            "Package portable OpenLaunch-TR Linux tarball and Windows zip "
            "bundles with launchers, README, manifest and SHA256SUMS."
        )
    )
    parser.add_argument(
        "--bin",
        action="append",
        default=[],
        metavar="[linux=|windows=]PATH",
        help=(
            "Binary path (repeatable); openlaunch-cli -> linux, "
            "openlaunch-cli.exe -> windows, a directory containing them is "
            "also accepted, or force with linux=PATH / windows=PATH."
        ),
    )
    parser.add_argument(
        "--db",
        default=None,
        metavar="SQLITE",
        help="Optional unified SQLite DB to bundle (read-only; symlinks refused).",
    )
    parser.add_argument(
        "--db-kind",
        choices=("core", "full"),
        default=None,
        help=(
            "DB kind: core -> data/openlaunch_turkey_core.sqlite, full -> "
            "data/openlaunch_unified.sqlite (default: auto from filename: "
            "'core' in name -> core, else full)."
        ),
    )
    parser.add_argument(
        "--out-dir",
        default=None,
        help="Output directory (default: dist/ under repo root).",
    )
    parser.add_argument(
        "--version",
        default=None,
        help="Package version (default: read crates/openlaunch-cli/Cargo.toml).",
    )
    parser.add_argument(
        "--target",
        action="append",
        choices=TARGETS,
        default=None,
        help="Target os (repeatable: linux, windows; default: both).",
    )
    parser.add_argument(
        "--arch",
        default=None,
        help="Architecture token override (default: x86_64 linux, x64 windows).",
    )
    parser.add_argument(
        "--name",
        default=DEFAULT_NAME,
        help=f"Artifact base name (default: {DEFAULT_NAME}).",
    )
    parser.add_argument(
        "--selftest",
        action="store_true",
        help="Run the temporary packaging selftest (touches no repo/data files).",
    )
    return parser.parse_args(argv)


def main(argv: list[str] | None = None) -> int:
    args = parse_args(argv)
    if args.selftest:
        try:
            selftest()
        except Exception as exc:  # noqa: BLE001
            print(f"package_portable: selftest FAILED: {exc}", file=sys.stderr)
            return 1
        return 0
    try:
        results = package_portable(
            bin_args=args.bin,
            db=args.db,
            db_kind=args.db_kind,
            out_dir=args.out_dir,
            version=args.version,
            targets=args.target,
            arch=args.arch,
            name=args.name,
        )
    except PackError as exc:
        print(f"package_portable: error: {exc}", file=sys.stderr)
        return 1
    except (OSError, zipfile.BadZipFile, tarfile.TarError) as exc:
        print(f"package_portable: error: {exc}", file=sys.stderr)
        return 1
    for result in results:
        db_note = (
            f" db={result['db_kind']} ({result['db_arcname']})"
            if result["db_kind"]
            else " db=none"
        )
        print(
            f"Packaged {result['target']} ({result['arch']}): {result['path']} "
            f"({result['bytes']} bytes, {result['mib']:.2f} MiB){db_note} "
            f"sha256={result['sha256']}"
        )
    return 0


if __name__ == "__main__":
    sys.exit(main())
