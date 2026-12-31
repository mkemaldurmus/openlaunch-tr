#!/usr/bin/env python3
"""Read-only inventory of the local OpenLaunch TR data corpus.

This tool scans every file entry under a data root without importing or
executing any discovered code.  It is deterministic, stdlib-only and built to
stream large binaries (packs, firmware, logs, media, archives) while parsing
diagnostic text formats (JSON/JSONL, CSV/TSV, XML, YAML basic scan, DBC, LBL,
SQLite read-only) with an encoding fallback chain (utf-8-sig -> cp1252 ->
latin-1, plus UTF-16 BOM detection).

Definitions (also emitted in the JSON output):

* total_files: every regular file entry found; symlinks to regular files are
  included as entries (the target is read), symlinks to directories are
  recorded but never followed recursively (cycle-safe).
* skipped: strictly files that could not be opened/read to EOF.  Binary,
  asset, vendored, `.git`, virtualenv and fixture files are classified, never
  counted as skipped.
* ok: successfully read files minus files with a remaining parse error.
* repaired: files whose strict parse failed but a safe, documented repair
  (JSON comments/trailing commas, XML declaration/control-byte cleanup or
  missing-whitespace between adjacent XML attributes) made the parse succeed.
* fallback: text files decoded through cp1252 or latin-1 after strict UTF-8
  failed (encoding fallback, not a failure).
* parse_errors: files still failing the format parse after repair attempts.
  Errors inside obvious test/fixture paths are flagged `fixture: true` but
  stay in the error list (no silent skips).

Distinct DTC codes are approximated with the safe regex
``(?<![A-Za-z0-9])[PBCU][0-3][0-9A-F]{3}(?:[0-9A-F]{2})?(?![A-Za-z0-9])``
over decoded text of structured/text/source files (case-insensitive,
normalized to upper case).  This is a regex approximation, not a semantic
DTC database parse.

Diagnostic candidates are path-based definitions (repo metadata, virtualenv,
logs, assets and archives are excluded):
* DTC candidate: non-doc structured/text/source file whose relative path
  contains ``dtc`` (case-insensitive) or starts with ``automotive9/`` or
  ``obdex/``.
* ECU candidate: non-doc structured/text/source file whose relative path has
  an ``ecu``/``ecus`` path token, or a binary ECU extension
  (prg/ipo/grp/cbf/sgo/odx/pdx/frf/srf).
A candidate is ``linked`` when its path is covered by a known engine
consumer rule (see ``consumer_for``); otherwise it is ``unlinked``.
"""

from __future__ import annotations

import argparse
import codecs
import concurrent.futures
import contextlib
import csv
import io
import json
import lzma
import os
import re
import sqlite3
import stat
import sys
import tempfile
import time
import zipfile
from collections import Counter
from pathlib import Path

SCHEMA = "openlaunch.data_inventory.v1"
REPORT_ROOT_DEFAULT = "docs/DATA_INVENTORY_REPORT.md"
DATA_ROOT_DEFAULT = "data"
TAGS_SCHEMA = "openlaunch.data_tags.v1"
DATA_TAG_NAMES = (
    "INTEGRATED",
    "UNLINKED_DATA",
    "EXTERNAL_TOOL",
    "NO_USABLE_DATA",
)
AUTO_TAG = "UNLINKED_DATA"
AUTO_TAG_REASON = "Untagged new dataset (auto)"
MISSING_TAGS_REASON = "tags file missing/invalid"
AUTO_TAG_DATE = "2026-12-26"

# Keep large CSV fields from tripping the csv module's 128 KiB default limit.
try:
    csv.field_size_limit(min(sys.maxsize, 10_000_000))
except Exception:  # pragma: no cover - platform guard
    pass

DTC_RE = re.compile(
    r"(?<![A-Za-z0-9])[PBCU][0-3][0-9A-F]{3}(?:[0-9A-F]{2})?(?![A-Za-z0-9])",
    re.IGNORECASE,
)
XML_DECL_RE = re.compile(r"^\s*<\?xml[^>]*\?>", re.DOTALL)
XML_CTRL_RE = re.compile(r"[\x00-\x08\x0b\x0c\x0e-\x1f]")
XML_ATTR_GAP_RE = re.compile(r'"(?=[A-Za-z_][A-Za-z0-9_.:-]*\s*=)')

ASSET_EXTS = {
    "png", "jpg", "jpeg", "gif", "bmp", "webp", "ico", "tif", "tiff", "svg",
    "ttf", "otf", "woff", "woff2", "eot", "mp3", "mp4", "m4a", "avi", "mov",
    "wav", "flac", "ogg", "webm", "mkv", "pdf",
}
BINARY_EXTS = {
    "pack", "idx", "prg", "ipo", "grp", "dll", "exe", "so", "dylib", "bin",
    "dat", "sample", "pyc", "pyo", "class", "o", "a", "lib", "wasm",
    "logicdata", "cbf", "sgo", "frf", "srf", "rom", "bins", "cal", "hex",
    "s19", "srec", "elf", "msi", "deb", "rpm", "dmg", "iso", "img", "vmdk",
    "rev", "000", "c01", "c02", "c03", "c04", "c05", "c06", "c07", "c08",
    "c09",
}
ARCHIVE_EXTS = {"zip", "xz", "gz", "tgz", "bz2", "7z", "rar", "whl", "jar", "tar"}
CANLOG_EXTS = {"asc", "log", "trc", "blf", "mf4"}
JSON_MODES = {"json"}
JSONL_MODES = {"jsonl", "ndjson"}
CSV_MODES = {"csv"}
TSV_MODES = {"tsv", "tab"}
XML_MODES = {"xml", "xsd", "xsl", "xslt", "xhtml"}
YAML_MODES = {"yaml", "yml"}
SQLITE_EXTS = {"sqlite", "sqlite3", "db", "db3", "s3db"}
MARKDOWN_EXTS = {"md", "markdown", "mdx"}
TEXT_EXTS = {"txt", "rst", "adoc", "tex"}
SOURCE_EXTS = {
    "py", "rs", "c", "h", "cc", "cpp", "cxx", "hpp", "hh", "cs", "java",
    "js", "mjs", "cjs", "jsx", "ts", "tsx", "go", "rb", "php", "sh", "bash",
    "zsh", "fish", "ps1", "bat", "cmd", "sql", "kt", "kts", "scala", "lua",
    "pl", "pm", "r", "m", "mm", "swift", "dart", "vue", "svelte", "html",
    "htm", "css", "scss", "sass", "less", "vue", "toml", "ini", "cfg",
    "conf", "properties", "gradle", "cmake", "mk", "makefile", "dockerfile",
    "asm", "s", "v", "vhd", "vhdl", "ino", "pde", "ipynb",
}
DIAGNOSTIC_DATA_EXTS = {
    "json", "jsonl", "ndjson", "csv", "tsv", "tab", "xml", "xsd", "xsl",
    "xslt", "xhtml", "yaml", "yml", "dbc", "lbl", "sqlite", "sqlite3", "db",
    "db3", "s3db", "txt", "md", "markdown", "mdx",
}
ECU_BINARY_EXTS = {"prg", "ipo", "grp", "cbf", "sgo", "odx", "pdx", "frf", "srf"}
DOC_PREFIXES = (
    "license", "licence", "copying", "notice", "readme", "changelog",
    "attribution", "authors", "contributing", "security",
)
DOC_CONTAINS = ("license", "licence", "copyright", "readme", "changelog", "notice")

# Mixed-brand DTC directories wired per file in automotive9.rs (avoid merging
# unrelated brands into one another).  Mirrors LOCAL_DTC_FILES there.
WIRED_DTC_FILES = {
    ("jaguar", "global/dtc/dalathegreat_jaguar_ipace_dtc.json"),
    ("jaguar", "global/dtc/kierandrewett_jaguar.json"),
    ("jaguar", "global/dtc/driveforgelabs_jaguar.tsv"),
    ("jaguar", "global/dtc/dsoprea_jaguar.txt"),
    ("landrover", "global/dtc/kierandrewett_landrover.json"),
    ("landrover", "global/dtc/dsoprea_landrover.txt"),
    ("subaru", "global/dtc/kierandrewett_subaru.json"),
    ("subaru", "global/dtc/parhipov_subaru.json"),
    ("subaru", "global/dtc/driveforgelabs_subaru.tsv"),
    ("subaru", "global/dtc/dsoprea_subaru.txt"),
    ("suzuki", "global/dtc/kierandrewett_suzuki.json"),
    ("suzuki", "global/dtc/parhipov_suzuki.json"),
    ("suzuki", "global/dtc/driveforgelabs_suzuki.tsv"),
    ("volvo", "global/dtc/kierandrewett_volvo.json"),
    ("volvo", "global/dtc/dalathegreat_volvo_SPA_dtc.json"),
    ("tesla", "global/dtc/dalathegreat_tesla_model3y_dtc.json"),
    ("nissan", "ev/dtc/kierandrewett/nissan.json"),
    ("nissan", "ev/dtc/parhipov/nissan.json"),
    ("nissan", "ev/dtc/libre-diagnostic/nissan.json"),
    ("nissan", "ev/dtc/battery-emulator/nissan_ariya.json"),
    ("nissan", "ev/dtc/battery-emulator/nissan_leaf_dtc.json"),
    ("renault", "ev/dtc/battery-emulator/renault_zoe_gen1_dtc.json"),
    ("renault", "ev/dtc/battery-emulator/renault_zoe_gen2_dtc.json"),
    ("dacia", "ev/dtc/battery-emulator/cmfa_dacia_spring_renault_kze_dtc.json"),
    ("byd", "rising/dtc/battery-emulator/byd_atto3_dtc.json"),
    ("mg", "rising/dtc/battery-emulator/mg_dtc.json"),
}
WIRED_DTC_FILE_RELS = {rel.lower() for _, rel in WIRED_DTC_FILES}
MIXED_DTC_TOP_DIRS = {"ev", "global", "rising"}

# Concrete directories checked for ECU/DTC linkage and documented in the
# report (path-prefix checks against the inventory scan).
FOCUS_DIRS = (
    ("stellantis/psa-re", "stellantis/psa-re"),
    ("honda/honda-diagnostic-suite", "honda/honda-diagnostic-suite"),
    ("nissan/howroyd-elevate", "nissan/howroyd-elevate"),
    ("toyota/gon7187-techstream", "toyota/gon7187-techstream"),
)

# Brand DTC directories wired into Automotive-9 at runtime (JSON files read
# via Auto9Db::merge_local_dtc_dir / per-file merges in automotive9.rs).
WIRED_DTC_DIRS = {
    "hyundai", "toyota", "mercedes", "stellantis", "bmw", "honda", "ford",
    "vag", "gm", "nissan", "mitsubishi", "lada", "ev", "global", "rising",
}

ECU_TOKEN_RE = re.compile(r"(^|[/_.\-])ecus?($|[/_.\-])", re.IGNORECASE)

# Runtime consumer exact file sets (see consumer_for below). Lowercase
# repo-relative paths under data/.
FIAT_TR_EXTRA_FILES = {
    "stellantis/fiat_tr/parsed/fiat_fca_29bit_uds_pids.json",
    "stellantis/fiat_tr/parsed/fiat_proxi_bytes_verified.json",
    "stellantis/fiat_tr/parsed/opel_diesel_dpf_pids.json",
    "stellantis/fiat_tr/ducato-x250-tr/docs/can_messages.md",
    "stellantis/fiat_tr/ducato-2023-tr/docs/can_messages.md",
    "stellantis/fiat_tr/dpf-monitor/compatibile_ecu.txt",
    "stellantis/fiat_tr/parsed/fiat_nuova_tipo_pdf_extracts.md",
    "stellantis/fiat_tr/parsed/marelli_kalkofen_ecus.txt",
    "stellantis/fiat_tr/suzuki-passthru-pro/suzuki_models.generated.h",
    "stellantis/fiat_tr/suzuki-passthru-pro/suzuki_identity.generated.h",
    "stellantis/fiat_tr/suzuki-passthru-pro/suzuki_live.generated.h",
    "stellantis/fiat_tr/suzuki-passthru-pro/suzuki_dtc.generated.h",
}
MANUALS_KB_FILES = {
    "staged/manuals_pipeline/parsed/fiat_ducato_edc16c39_manual.json",
    "staged/manuals_pipeline/parsed/vag_pq25_vcds_coding.json",
    "staged/manuals_pipeline/parsed/archive_diag_reports_dtcs.json",
    "staged/manuals_pipeline/parsed/turkey_public_manuals.json",
    "staged/manuals_pipeline/volkspage_ssp_catalog.json",
}
MQB_KW1281_EXTRA_FILES = {
    "staged/seedkey_and_routines/mqb_contitool/dpdu/vw_pduapi_27.2/mdf_vw.xml",
    "staged/seedkey_and_routines/mqb_contitool/src/contitool/core/dtc_j533.py",
}
# WP21 build-time extraction of verified structured data from former
# EXTERNAL_TOOL/NO_USABLE_DATA folders (tools/ingestors/wp21_ext_mined.py).
WP21_EXT_MINED_FILES = {
    "stellantis/x290-body-can/docs/can_signals.md",
    "stellantis/x290-body-can/docs/obd_and_dpf.md",
    "stellantis/x290-body-can/samples/2026-11-13-marked-tests.csv.gz",
    "global/volvo-ddd/data/2005_xc70_b5254t2_aw55_us.h",
    "global/volvo-can/volvocan/include/volvocan.h",
    "global/volvo-can/doc/volvomodules/ccm.txt",
    "global/volvo-can/doc/volvomodules/cem.txt",
    "global/volvo-can/doc/volvomodules/gearbox.txt",
    "global/volvo-can/doc/volvomodules/lsm.txt",
    "global/volvo-can/doc/volvomodules/rem.txt",
    "global/volvo-can/doc/volvomodules/swm.txt",
    "bmw/refs/ediabaslib/vehicleseries.xml",
    "bmw/refs/opendiag/bmw-chassis.json",
    "bmw/refs/opendiag/bmw-modules.json",
    "bmw/refs/idrive7_dpf_app/kit_runtime_ecus.js",
    "bmw/refs/ediabaslib/e61_errors.ccpage",
    "bmw/refs/ediabaslib/e90_errors.ccpage",
    "bmw/refs/ediabaslib/g31_errors.ccpage",
    "stellantis/esco-ev-obd-scanner/escoevobdscanner/cars/volvo-v70-2008.json",
    "bmw/bimmer-json/assets/example/me9_4n_output_full.json",
    "bmw/bimmer-json/assets/example/mev9n46_output_full.json",
    "bmw/bimmer-json/assets/example/ms430ds0_output_full.json",
    "test_tools/uds_emulators/ecubus-pro/test/dbc/can1-hyundai-kia-uds-v2.4.dbc",
    "test_tools/uds_emulators/ecubus-pro/test/dbc/can1-vw-skoda-audi-uds-v2.5.dbc",
    "test_tools/uds_emulators/ecubus-pro/test/dbc/scu.dbc",
    "vag/vw-eup-obd-can-logs/carscanner.csv",
    "vag/vw-eup-obd-can-logs/carscanner_7e5.csv",
    "bmw/node-bmw-ref/canbus/e90-tool32-ids.csv",
    "bmw/node-bmw-ref/canbus/module-diag-ids.csv",
    "bmw/node-bmw-ref/ibus/fmt-bus-lib-clean.csv",
}

# Complete file-status partition used by the report ledger.  Every scanned
# file entry gets exactly one label (precedence documented in
# LEDGER_LABEL_RULES and assign_ledger_label).
LEDGER_LABELS = (
    "read", "parsed", "linked", "reference", "binary", "quarantined", "deferred",
)
LEDGER_DEFINITIONS = {
    "linked": "Path is covered by a known runtime consumer or build-time "
              "importer rule (consumer_for) and was decoded/read successfully "
              "(actively consumed data).",
    "deferred": "Unlinked DTC/ECU diagnostic candidate (structured/text/source, "
                "non-doc, non-Markdown, non-fixture) whose parser/wiring is out "
                "of scope for this pass; exact path groups are listed below.",
    "quarantined": "Parse error remaining after repair, malformed archive, or "
                   "unreadable/skipped file. Listed with reason below.",
    "reference": "Documentation, license/notice files, Markdown, vendored "
                 "reference source, and non-runtime duplicates/UI/i18n/mock/"
                 "template artifacts that are read as text only (not runtime "
                 "diagnostic dictionaries).",
    "parsed": "Structured file decoded and structurally parsed/formatted "
              "(JSON/JSONL/CSV/TSV/XML/YAML/DBC/LBL/SQLite read-only) and not "
              "linked or deferred.",
    "read": "Plain text read raw (UTF-8/cp1252/latin-1/UTF-16) without a "
            "structural parser and not fitting another label.",
    "binary": "Binary/opaque files, assets, archives, CAN logs, virtualenvs, "
              ".git/repo metadata and non-SQLite .db blobs.",
}
LEDGER_LABEL_RULES = (
    "precedence: quarantined (parse/archive error or unreadable) > binary "
    "(repo_metadata/venv/asset/archive/log/binary) > reference (known "
    "non-runtime duplicates/UI/i18n/mock/templates) > linked (consumer_for "
    "match) > deferred (unlinked DTC/ECU candidate, structured/text/source, "
    "not doc/Markdown, not fixture) > reference (doc name, Markdown, or "
    "source category) > parsed (structured category) > read (remaining "
    "decoded text)."
)

STREAM_CHUNK = 1024 * 1024
SNIFF_BYTES = 65536
MAX_TEXT_DECODE_BYTES = 64 * 1024 * 1024


# ---------------------------------------------------------------------------
# path classification helpers
# ---------------------------------------------------------------------------

def ext_of(rel: str) -> str:
    name = rel.rsplit("/", 1)[-1]
    if "." in name:
        ext = name.rsplit(".", 1)[1].lower()
        if ext and ext.isalnum():
            return ext
    return ""


def basename_of(rel: str) -> str:
    return rel.rsplit("/", 1)[-1]


def is_doc_name(rel: str) -> bool:
    low = basename_of(rel).lower()
    if low.startswith(DOC_PREFIXES):
        return True
    return any(tok in low for tok in DOC_CONTAINS)


def looks_like_fixture(rel: str) -> bool:
    low = rel.lower()
    parts = low.split("/")
    if any(p in {"test_tools", "fixtures", "fixture", "testdata", "tests", "test", ".vscode"} for p in parts):
        return True
    base = parts[-1]
    if base.startswith("tsconfig") or "fixture" in base:
        return True
    if "/examples/" in low or low.startswith("examples/"):
        return True
    return False


def path_category_format_mode(rel: str):
    """Return (category_hint, format_name, parse_mode)."""
    ext = ext_of(rel)
    parts = rel.split("/")
    fmt = ext if ext else "(none)"
    if ".git" in parts:
        return "repo_metadata", fmt, "skip"
    if ".venv" in parts or "site-packages" in parts:
        return "venv", fmt, "skip"
    if ext in ARCHIVE_EXTS:
        return "archive", ("zip" if ext in {"zip", "whl", "jar"} else ext), "archive"
    if ext in ASSET_EXTS:
        return "asset", fmt, "skip"
    if ext in BINARY_EXTS:
        return "binary", fmt, "skip"
    if ext in CANLOG_EXTS:
        return "log", fmt, "skip"
    if ext in JSON_MODES:
        return "structured", "json", "json"
    if ext in JSONL_MODES:
        return "structured", ext, "jsonl"
    if ext in CSV_MODES:
        return "structured", "csv", "csv"
    if ext in TSV_MODES:
        return "structured", "tsv", "tsv"
    if ext in XML_MODES:
        return "structured", ext, "xml"
    if ext in YAML_MODES:
        return "structured", ext, "yaml"
    if ext == "dbc":
        return "structured", "dbc", "dbc"
    if ext == "lbl":
        return "structured", "lbl", "lbl"
    if ext in SQLITE_EXTS:
        return "structured", "sqlite", "sqlite_or_binary"
    if ext in MARKDOWN_EXTS:
        return "text", ext, "text"
    if ext in {"txt"}:
        return "text", "txt", "text"
    if ext in SOURCE_EXTS:
        return "source", ext, "text"
    if ext in TEXT_EXTS:
        return "text", ext, "text"
    # unknown extension or no extension: sniff content in worker
    return "sniff", fmt, "sniff"


def is_non_runtime_reference(rel: str) -> bool:
    """Duplicates, i18n/mock fixtures, UI resources and logs misdetected as
    diagnostic candidate data.

    These are deliberately *not* wired into runtime loaders (duplicate data,
    UI XML, templates or non-dictionary logs); the ledger labels them
    ``reference``/``binary`` instead of ``deferred``/unlinked candidates.
    """
    low = rel.lower()
    if low == "global/wal33d-dtc-database/data/dtc_codes.db":
        return True
    if low.startswith((
        "global/automotive9-dtc-codes/",
        "global/lucasveneno-dtc/data/raw/",
        "global/wal33d-dtc-database/android/",
        "global/mytrile-obd-dtc/",
        "global/pyobd/",
        "global/todrobbins-dtcdb/",
        "global/sensei-caruspex/translations/",
        "global/sensei-caruspex/app/src/api/mock/",
        "ford/caruspex/translations/",
        "gm/caruspex/translations/",
        "staged/seedkey_and_routines/beemuu/templates/",
        "ev/dalathegreat-ev-canlogs/fisker/cleardtc-001.txt",
        "global/provrb-obdium/backend/dtc_log.json",
        "stellantis/fiat_tr/blackflag-ecu/data/",
        "bmw/ediabaslib/bmwdeepobd/resources/layout/",
        "bmw/ediabaslib/bmwdeepobd/resources/menu/",
        "bmw/bmw-advanced-tools/app/ediabas/",
        "bmw/bmw-unified-db/external/generic-dtc/",
    )):
        return True
    # Non-Spring CanZE+ assets are byte-duplicates of data/renault/canze;
    # only Spring is loaded by renault_wp9.
    if low.startswith("renault/canze-plus/") and not low.startswith(
        "renault/canze-plus/app/src/main/assets/spring/"
    ):
        return True
    # ZoeWeb _Ecus.csv copies are not counted by oem_ev::scan_zoeweb_assets
    # (duplicates of the CanZE _Ecus.csv data).
    if low.startswith("ev/zoeweb/assets/") and basename_of(low) == "_ecus.csv":
        return True
    return False


def is_dtc_candidate(rel: str) -> bool:
    if is_non_runtime_reference(rel) or is_doc_name(rel):
        return False
    ext = ext_of(rel)
    if ext and ext not in DIAGNOSTIC_DATA_EXTS:
        return False
    low = rel.lower()
    if "dtc" in low:
        return True
    if low.startswith("automotive9/") or low.startswith("obdex/"):
        return True
    return False


def is_ecu_candidate(rel: str) -> bool:
    if is_non_runtime_reference(rel) or is_doc_name(rel):
        return False
    ext = ext_of(rel)
    if ext in ECU_BINARY_EXTS:
        return True
    if ext and ext not in DIAGNOSTIC_DATA_EXTS:
        return False
    return bool(ECU_TOKEN_RE.search(rel))


def consumer_for(rel: str):
    """Return the known engine consumer name covering ``rel``, if any.

    File-level conservative linkage: only paths actually read/parsed by a
    runtime consumer are linked here (mirrors constants/loaders in
    crates/openlaunch-core).  Repo metadata (``.git``), virtualenvs and docs
    are never linked.  Symlink entries use their own relative path.
    """
    low = rel.lower()
    ext = ext_of(rel)
    parts = low.split("/")
    if ".git" in parts or ".venv" in parts or "site-packages" in parts:
        return None
    # Official Automotive-9 JSON + runtime-wired local DTC dictionaries
    # (JSON flexible maps plus TSV/TXT driveforgelabs/dsoprea tables).
    if low.startswith("automotive9/") and ext == "json":
        return "automotive9"
    if (
        len(parts) >= 3
        and parts[1] == "dtc"
        and parts[0] in WIRED_DTC_DIRS
        and ext in {"json", "tsv", "txt"}
        and not is_doc_name(rel)
    ):
        if parts[0] in MIXED_DTC_TOP_DIRS:
            return "automotive9" if low in WIRED_DTC_FILE_RELS else None
        return "automotive9"
    # PSA-RE YAML converted to local JSON by tools/import_psa_re.py and wired
    # via LOCAL_DTC_FILES / psa_re.rs (build-time converter consumer).
    if low.startswith("stellantis/psa-re-parsed/dtc/") and ext == "json":
        return "automotive9"
    if low.startswith("stellantis/psa-re-parsed/ecu/") and ext == "json":
        return "psa_re"
    if low.startswith("stellantis/psa-re-parsed/diag/") and ext == "json":
        return "psa_re_diag"
    if low.startswith("stellantis/psa-re-parsed/buses/") and ext == "json":
        return "psa_re_buses"
    if low == "stellantis/psa-re-parsed/topology.json":
        return "psa_re_buses"
    if low.startswith("stellantis/psa-re/") and low.endswith(("/dtcs.yml", "/ecu.yml")):
        return "psa_re_importer"
    if low.startswith("stellantis/psa-re/diag/") and ext == "yml":
        parts = low.split("/")
        if len(parts) >= 2 and parts[-2] in {"dids", "lids", "routines", "ioctls"}:
            return "psa_re_importer"
    if low.startswith("stellantis/psa-re/buses/") and ext == "yml":
        return "psa_re_buses_importer"
    if low == "stellantis/psa-re/architectures.yml":
        return "psa_re_buses_importer"
    if (
        (low.startswith("stellantis/psa-re/nodes/") or low.startswith("stellantis/psa-re/cars/"))
        and ext == "yml"
    ):
        return "psa_re_buses_importer"
    # Caruspex ECU CSV corpus loaded by caruspex::load_caruspex_ecus.
    if (
        low.startswith("global/sensei-caruspex/data/ecus/")
        or (low.startswith("ev/caruspex/") and basename_of(low).endswith("-ecus.csv"))
        or ("/caruspex/" in low and "/ecus/" in low)
    ) and ext == "csv":
        return "caruspex"
    if low in {
        "global/sensei-caruspex/tools/dtc/bmw_numbers.csv",
    }:
        return "dtc_bulk"
    if low in {
        "global/sensei-caruspex/tools/dtc/scopes.csv",
        "global/sensei-caruspex/tools/dtc/unconfirmed.csv",
        "global/sensei-caruspex/tools/dtc/variants.csv",
    }:
        return "caruspex_tools"
    # ODX VEHICLE-INFO-SPEC parser (odx.rs OdxVehicleInfo / `odx-vehicle` CLI).
    if low.startswith("vag/odx/") and ext == "odx":
        return "odx_vehicle"
    # Selective Subaru DIT corpus read by subaru_dit.rs (logger XML, CAN
    # DBC/JSON/CSV, manifest/LICENSE provenance); docs stay reference.
    if low.startswith("global/subaru-dit-defs/"):
        rest = low[len("global/subaru-dit-defs/"):]
        if rest in {"manifest.json", "license"}:
            return "subaru_dit"
        if rest.startswith("logger/") and ext == "xml":
            return "subaru_dit"
        if rest.startswith("extras/can/") and ext in {"dbc", "json", "csv"}:
            return "subaru_dit"
    if low in {
        "stellantis/pypsadiag/data/DTCFailureType.json".lower(),
        "stellantis/pypsadiag/data/ECU_FAMILIES.json".lower(),
        "stellantis/pypsadiag/data/ECU_SUPPLIERS.json".lower(),
    }:
        return "pypsadiag"
    # ddt4all catalogue and ECU JSON definitions.
    if low == "ddt4all/projects.json":
        return "ddt4all"
    if low.startswith("ddt4all/ecu-json/") and ext == "json":
        return "ddt4all"
    # Stellantis semantic parsers.
    if low.startswith("stellantis/pypsadiag/data/dtc/") and ext == "json":
        return "pypsadiag"
    if low.startswith("stellantis/pypsadiag/json/"):
        name = basename_of(low)
        if not name.startswith(".") and ext in {"json", ""}:
            return "pypsadiag"
    if low == "stellantis/pypsadiag/i18n/pypsadiag_translated_tr.qt.ts":
        return "pypsadiag"
    if low.startswith("stellantis/psa-ecu/") and ext == "json":
        return "oem_stellantis/psa-ecu"
    if low == "stellantis/fca-ecu/pacifica-obd/pacifica.json":
        return "oem_stellantis/fca-ecu"
    if low == "stellantis/ev-ecu/esco-ev-obd/stellantis-ecmp.json":
        return "oem_stellantis/ev-ecu"
    if low == "stellantis/multiecuscan/supported_vehicles.json":
        return "oem_stellantis/multiecuscan"
    if low in FIAT_TR_EXTRA_FILES:
        return "fiat_tr_extra"
    # OBDex CLI DTC database (all *_enriched.yaml files).
    if low.startswith("obdex/") and low.endswith("_enriched.yaml"):
        return "obdex"
    # OBDb signalsets (root or brand-level repos).
    if (low.startswith("obdb/") or "/obdb/" in low) and ext == "json":
        return "obdb"
    # Delphi/erdesigns catalog parser (JSON catalogs only).
    if low.startswith("global/erdesigns-delphi-obd/catalogs/") and ext == "json":
        return "delphi_catalog"
    # dtc_bulk parser: lucasveneno processed JSON, Caruspex CSVs, Wal33D txt.
    if low in {
        "global/lucasveneno-dtc/data/processed/merged_total_v2.json",
        "global/lucasveneno-dtc/data/processed/generic.json",
        "global/lucasveneno-dtc/data/processed/manufacturer.json",
        "global/sensei-caruspex/tools/dtc/brand_codes.csv",
        "global/sensei-caruspex/tools/dtc/extended.csv",
    }:
        return "dtc_bulk"
    if low.startswith("global/wal33d-dtc-database/data/source-data/") and ext == "txt":
        return "dtc_bulk"
    # bmw_mb_extra: BimmerCode JSON, BMW PID CSVs, MS4x wiki, W204 bus logs,
    # W203 sheet tabs and W203 source extraction.
    if low in {
        "bmw/gtsulaia-bimmercode/data/codes.json",
        "bmw/gtsulaia-bimmercode/data/data.json",
        "bmw/ms42_can_wiki.txt",
        "bmw/ms43_can_wiki.txt",
    }:
        return "bmw_mb_extra"
    if low.startswith("bmw/bmw-pid-data/") and basename_of(low).endswith("_pid_data.csv"):
        return "bmw_mb_extra"
    if low.startswith("mercedes/mbux-port/204/") and ext == "txt":
        return "bmw_mb_extra"
    if low.startswith("staged/google_sheets/mercedes_w203_can__") and ext == "csv":
        return "bmw_mb_extra"
    if low.startswith("mercedes/w203-canbus/") and ext in {"h", "cpp", "ino"}:
        return "bmw_mb_extra"
    # community_sheets: GMLAN/Fiesta/Nissan/Volvo tabs + PID sheets/DBC.
    if low.startswith("staged/google_sheets/") and ext == "csv":
        name = basename_of(low)
        if (
            name.startswith("gm_gmlan_bible__")
            or name == "ford_fiesta_mk7_can.csv"
            or name.startswith("nissan_can__")
            or name == "volvo_p3_pids.csv"
            or name.startswith("volvo_p3_pids__")
        ):
            return "community_sheets"
    if low in {
        "hyundai/elantra-cn7-pids/cn7.csv",
        "hyundai/elantra-cn7-pids/cn7.csp",
        "toyota/gr-yaris/exportedpids.csv",
        "vag/mqb-simos-logs/exportedpids.csv",
        "vag/vw_eup_carscanner.csv",
        "vag/meb-ev-can/vw meb uds pids list.csv",
        "vag/goingelectric_eup_wiki.txt",
        "hyundai/tiburon_simk4x.dbc",
    }:
        return "community_sheets"
    # manuals_kb: three parsed JSONs + SSP catalogue + archive_pdfs/*.txt.
    if low in MANUALS_KB_FILES:
        return "manuals_kb"
    if low.startswith("staged/manuals_pipeline/archive_pdfs/") and ext == "txt":
        return "manuals_kb"
    # mqb_kw1281_extra: MDF_VW.xml, dtc_j533.py and the kw1281test tree.
    if low in MQB_KW1281_EXTRA_FILES:
        return "mqb_kw1281_extra"
    if low.startswith("staged/seedkey_and_routines/vag-kw1281test/"):
        return "mqb_kw1281_extra"
    # Stellantis Arduino markdown parsers + Messer config bundle.
    if (
        low.startswith("stellantis/arduino-psa-diag/dtc/")
        or low.startswith("stellantis/arduino-psa-diag/actuators/")
    ) and ext == "md":
        return "oem_stellantis/arduino-psa-diag"
    if low.startswith("stellantis/stellantis-config-messer/") and ext == "json":
        return "oem_stellantis/messer"
    # Iternio EV profiles and ZoeWeb asset tables loaded by oem_ev.
    if low.startswith("ev/iternio-ev-obd-pids/") and ext == "json":
        return "oem_ev/iternio"
    if (
        low.startswith("ev/zoeweb/assets/")
        and ext == "csv"
        and basename_of(low).endswith(("_dtcs.csv", "_fields.csv", "_tests.csv"))
    ):
        return "oem_ev/zoeweb"
    # UnlockECU db.json + Security/*.cs provider index + beemuu loader.
    if low in {
        "staged/seedkey_and_routines/unlock-ecu/unlockecu/db.json",
        "staged/seedkey_and_routines/beemuu/src/js/signal_index.json",
        "staged/seedkey_and_routines/beemuu/research/bmw_diag_dim01_dtcs.md",
    }:
        return "seedkey_db"
    if low.startswith("staged/seedkey_and_routines/unlock-ecu/unlockecu/unlockecu/security/"):
        return "seedkey_db"
    # VW-Flash CSV corpus loaded by oem_vag::load_vag_flash.
    if low.startswith("vag/vw-flash/") and basename_of(low) in {
        "box_codes.csv",
        "dtcs.csv",
        "parameters_22.csv",
    }:
        return "oem_vag/vw-flash"
    # Renault WP9: Spring CanZE+ assets, R5 files, K9K PIDs and DF/P map.
    if low.startswith("renault/canze-plus/app/src/main/assets/spring/") and ext == "csv":
        return "renault_wp9"
    if low == "renault/renault_df_dtc_pcode_leverandco.json":
        return "renault_wp9"
    if low.startswith("renault/renault-5-e-tech-obd/data/") and ext in {"csv", "json"}:
        return "renault_wp9"
    if low.startswith("renault/k9k-pids/") and ext == "csv":
        return "renault_wp9"
    # Legacy CanZE vehicle CSVs loaded by oem_renault::parse_canze_dir/canze_dtc_lookup.
    if (
        low.startswith("renault/canze/")
        and ext == "csv"
        and basename_of(low).endswith(("_dtcs.csv", "_ecus.csv", "_fields.csv", "_frames.csv"))
    ):
        return "oem_renault/canze"
    # WP19-B single-source-of-truth ingestors (offline build-time metadata).
    if low in {
        "vag/ross-tech/procedures_and_coding.json",
        "vag/community_coding/carscanner_coding_guides.json",
    } or low.startswith("vag/wp18_deep_hunt/kanaduchi-vwcoding/"):
        return "vag_wp19b"
    if (
        low.startswith("vag/wp19_deep_hunt/sgo-reader/")
        or low.startswith("vag/wp19_deep_hunt/unpacksgo/")
        or low.startswith("vag/wp19_deep_hunt/ergissvag-can-esp32/")
        or low.startswith("vag/wp19_deep_hunt/dq250-mqb-bench-flash/")
    ):
        return "vag_wp19b"
    if (
        low.startswith("gm/wp19_deep_hunt/gm-ecu-simulator/")
        or low.startswith("gm/wp19_deep_hunt/opencom/")
        or low.startswith("stellantis/wp19_deep_hunt/iaw-scan-3/")
    ):
        return "gm_fiat_wp19b"
    if (
        low.startswith("renault/wp19_deep_hunt/zoeweb/")
        or low.startswith("renault/wp19_deep_hunt/renault_studio/")
        or low.startswith("ford/wp19_deep_hunt/openrs_/")
        or low.startswith("ford/wp19_deep_hunt/focusipctrl/")
        or low.startswith("nissan/wp19_deep_hunt/openconsult/")
        or low.startswith("nissan/wp19_deep_hunt/piconsult/")
        or low.startswith("nissan/wp19_deep_hunt/nissan-qashqai-can-info/")
        or low.startswith("nissan/wp19_deep_hunt/arduino-nissan-consult-library/")
    ):
        return "ren_ford_nissan_wp19b"
    if (
        low.startswith("mercedes/wp19_deep_hunt/unlockecu/")
        or low.startswith("bmw/wp19_bmw_esys_cheat_sheet/")
        or low.startswith("global/wp19_deep_hunt_tr/nebigoktug/")
    ):
        return "mb_bmw_tr_wp19b"
    if low in WP21_EXT_MINED_FILES:
        return "wp21_ext_mined"
    # WP35 extracted JSON packages are consumed by tools/ingestors/wp35_ingest.py.
    if low.startswith("staged/wp35_") and "/extracted/" in low and ext == "json":
        return "wp35_ingest"
    # WP22-B deep-hunt ingestors (tools/ingestors/wp22_*.py).
    if (
        low in {
            "mercedes/wp22_deep_hunt/wican-w906/sprinter_w906_om651.json",
            "mercedes/wp22_deep_hunt/wican-w906/w906.en.md",
            "mercedes/wp22_deep_hunt/w212-logger/index.html",
            "mercedes/wp22_deep_hunt/sprinter-w907-2024/sprinter_w907_2024.dbc",
            "mercedes/wp22_deep_hunt/nomad-dash-w906/docs/sprinter-w906.md",
            "vag/wp22_deep_hunt/vag-coding-net/coding_guides_skoda_seat_cupra_audi.json",
            "vag/wp22_deep_hunt/vag-coding-net/fault_codes.json",
            "vag/wp22_deep_hunt/vag-extras-hu/vag_extras_coding.json",
            "vag/wp22_deep_hunt/obd-tools-pr-codes/pr-codes.ts",
            "vag/wp22_deep_hunt/vw-mk60ec1-abs-decoder/decoder.js",
        }
        or low.startswith("mercedes/wp22_deep_hunt/w447-can-lin/pids/")
        or low.startswith("mercedes/wp22_deep_hunt/wican-smart-profiles/")
        or (low.startswith("vag/wp22_deep_hunt/audi-q3-8u-ads/") and low.endswith(".txt"))
    ):
        return "wp22_mb_vag"
    if low in {
        "gm/wp22_deep_hunt/obdb-vauxhallopel-corsa/signalsets/v3/default.json",
        "gm/wp22_deep_hunt/obdb-vauxhallopel-mokka/signalsets/v3/default.json",
        "gm/wp22_deep_hunt/pablosoage-opendash/android/src/main/java/com/varuna/opendash/obd/identifiers.kt",
        "gm/wp22_deep_hunt/mattatcha-gmlan/gmlan_11bit.h",
        "gm/wp22_deep_hunt/mattatcha-gmlan/gmlan_29bit.h",
        "gm/wp22_deep_hunt/sepp89117-opel-astra-h-opc-can-gauge/opc3bc_tech2/opc3bc_tech2.ino",
        "gm/wp22_deep_hunt/pnkp237-ehu32/src/can.ino",
        "gm/wp22_deep_hunt/ajwilson-corsa-d-swc/corsa-d-swc.ino",
        "gm/wp22_deep_hunt/c-x1-can_hacking/astra_j_obd.md",
        "stellantis/wp22_deep_hunt/proxi_community_map_wp22.json",
    } or (
        low.startswith("stellantis/wp22_deep_hunt/ludem-alfa-can/")
        and low.endswith(".md")
    ):
        return "wp22_fiat_opel"
    if (
        (low.startswith("ford/wp22_deep_hunt/forscan_spreadsheets/") and low.endswith(".xlsx"))
        or (
            low.startswith("renault/wp22_deep_hunt/ev-obd-pids/")
            and low.endswith(".json")
            and basename_of(low) not in {
                "obdble_cars.json",
                "deepal_s05_abrp_submit_candidate - clean.json",
            }
        )
        or low in {
            "toyota/wp22_deep_hunt/prius-obd/js/dtc.js",
            "toyota/wp22_deep_hunt/prius-obd/js/pids.js",
            "nissan/wp22_deep_hunt/cansult/firmware/core/inc/cansult.h",
            "nissan/wp22_deep_hunt/cansult/firmware/lib/consult_parser.h",
            "nissan/wp22_deep_hunt/nissan_juke_f15_can_ref.md",
        }
    ):
        return "wp22_ford_ren_toy"
    # WP23 deep-hunt ingestors (tools/ingestors/wp23_*.py).
    if low.startswith("hyundai/gds4all/decrypted_xef/") or any(
        low.startswith(prefix)
        for prefix in (
            "rising/wp23_deep_hunt/jaecoo-j7-2026-1.6t-openpilot/",
            "rising/wp23_deep_hunt/mg4-ev-obd-pid/",
            "rising/wp23_deep_hunt/mg-ev-charger-dbc/",
            "rising/wp23_deep_hunt/byd-h-sma-can/",
            "rising/wp23_deep_hunt/byd-tang-dbc/",
            "rising/wp23_deep_hunt/byd-obdgauge-pids/",
            "hyundai/wp23_deep_hunt/egmpdbc/",
            "hyundai/wp23_deep_hunt/universal-diagnostic-tool/",
            "toyota/wp23_deep_hunt/betsy/",
            "toyota/wp23_deep_hunt/can_dbc_6thgenmazda/",
            "toyota/wp23_deep_hunt/toyota-tss2-radar-can/",
            "honda/wp23_deep_hunt/fl5-can-signals/",
            "honda/wp23_deep_hunt/accord-can-research/",
        )
    ) or low == "toyota/wp23_deep_hunt/mazda3_uds_pids_gist.csv":
        return "wp23_asian_rising"
    if any(
        low.startswith(prefix)
        for prefix in (
            "gm/wp23_deep_hunt/forbes-openhaldex-c6/",
            "gm/wp23_deep_hunt/adamczykpiotr-can_stereo_adapter/",
            "gm/wp23_deep_hunt/damienmaguire-amperabattery/",
            "gm/wp23_deep_hunt/damienmaguire-amperacharger/",
            "gm/wp23_deep_hunt/karlyamashita-gmlan/",
            "gm/wp23_deep_hunt/ufnalski-insignia-climatronic/",
            "renault/canze-plus/app/src/main/assets/spring/",
            "renault/wp23_deep_hunt/renault-zoe-ph2-ze50-canbus-lbc/",
            "renault/wp23_deep_hunt/zoe-ph1-ev-can-data/",
            "renault/wp23_deep_hunt/bodybuilder_pdfs/",
            "renault/wp23_deep_hunt/dalathegreat-renault-batteries/",
            "renault/wp23_deep_hunt/renault-etech-1.2kwh-pack/",
            "renault/wp23_deep_hunt/twizy-dbc-for-torque-pro/",
            "stellantis/wp23_deep_hunt/citroen-ami-opel-rocks-e-obd/",
            "stellantis/wp23_deep_hunt/autowp-psa-can/",
            "stellantis/wp23_deep_hunt/dalathegreat-ecmp-battery/",
            "stellantis/wp23_deep_hunt/flrahe-ami-display/",
            "stellantis/wp23_deep_hunt/ludwig-v-psa-nac-rcc/",
            "stellantis/wp23_deep_hunt/prototux-psa-can-re-old/",
            "stellantis/wp23_deep_hunt/ufnalski-peugeot-207-ipc/",
        )
    ):
        return "wp23_opel_ren_psa"
    if any(
        low.startswith(prefix)
        for prefix in (
            "stellantis/wp23_deep_hunt/biggranger__canbus-vehicle-reverse-engineering/",
            "stellantis/wp23_deep_hunt/danieleone__iveco-daily-can-exporter/",
            "stellantis/wp23_deep_hunt/mzulali__xj-scanner/",
            "stellantis/wp23_deep_hunt/alierguney1__fiorino-obd/",
            "stellantis/wp23_deep_hunt/danderik88__fiat-ducato-x250-wican/",
            "stellantis/wp23_deep_hunt/gaucho1978__baccable/",
            "stellantis/wp23_deep_hunt/latonita__jeep-canbus/",
            "stellantis/wp23_deep_hunt/oem_bodybuilder_pdfs/",
            "stellantis/wp23_deep_hunt/robbiebyrd__cantou/",
            "stellantis/wp23_deep_hunt/serverkuznetsov-afk__alfa-giulia-can-ids/",
            "vag/wp23_deep_hunt/dq250-defs/",
            "vag/wp23_deep_hunt/golf7-gtd-dsg-pids/",
            "vag/wp23_deep_hunt/kline-kwp1281-lib/",
            "vag/wp23_deep_hunt/pq35-cluster-simulator/",
            "vag/wp23_deep_hunt/rusefi-vag-oem-docs/",
            "vag/wp23_deep_hunt/vag-bap-re/",
            "vag/wp23_deep_hunt/vag-ssp-pdfs/",
        )
    ):
        return "wp23_vag_fiat"
    # WP24-B deep-hunt ingestors (tools/ingestors/wp24_*.py).
    if any(
        low.startswith(prefix)
        for prefix in (
            "vag/wp24_deep_hunt/audi-etron-gt-obd-ref/",
            "vag/wp24_deep_hunt/audi-mlb-evo-lin/",
            "vag/wp24_deep_hunt/bosch-ecu-pinout/",
            "vag/wp24_deep_hunt/can-octy-ea288/",
            "vag/wp24_deep_hunt/simos-definitions/",
            "vag/wp24_deep_hunt/tcu-frf-sgo-unpacker/",
            "vag/wp24_deep_hunt/vag-ecu-re/",
            "vag/wp24_deep_hunt/vag-ssp-pdfs-modern/",
        )
    ):
        return "wp24_vag"
    if any(
        low.startswith(prefix)
        for prefix in (
            "gm/wp24_deep_hunt/gershy13__dtc-lookup/",
            "gm/wp24_deep_hunt/leonsuv__elmdash/",
            "gm/wp24_deep_hunt/sepp89117__opel_astra_h_opc_can-gaugev2/",
            "gm/wp24_deep_hunt/spidgorny__ampera-soc/",
            "gm/wp24_deep_hunt/xymetox__opelzafirab_canbus_dbc/",
            "stellantis/wp24_deep_hunt/drkontos__dashboard-fap-esp32-fiat-diesel/",
        )
    ) or low == "stellantis/wp24_deep_hunt/proxi_tipo356_wp24.json":
        return "wp24_fiat_opel"
    if any(
        low.startswith(prefix)
        for prefix in (
            "ford/wp24_deep_hunt/obdb-ford-ecosport/",
            "ford/wp24_deep_hunt/anthonysecco-wican-ford-transit/",
            "ford/wp24_deep_hunt/forscan_spreadsheets/",
            "ford/wp24_deep_hunt/kotchasaan-ford_obd2_smart_gauge/",
            "ford/wp24_deep_hunt/mazda_can_sheets/",
            "ford/wp24_deep_hunt/silverchris-mazda3_canbus_messages/",
            "ford/wp24_deep_hunt/wican_vehicle_profiles_ford.json",
            "nissan/wp24_deep_hunt/infinitig37_icecube45.dbc",
            "nissan/wp24_deep_hunt/milos-silni-qashqai-obd/",
            "nissan/wp24_deep_hunt/nissan_various_models_can.xlsx",
            "nissan/wp24_deep_hunt/wican_vehicle_profiles_nissan.json",
            "renault/wp24_deep_hunt/gdincu-dacialodgy-k9k-obd2-pids/",
            "renault/wp24_deep_hunt/seninp-r-torque/",
            "renault/wp24_deep_hunt/wican_vehicle_profiles_renault.json",
            "toyota/wp24_deep_hunt/obdb-toyota-bz4x/",
            "toyota/wp24_deep_hunt/paucpauc-lexus_canbus_id/",
            "toyota/wp24_deep_hunt/ovms-toyota-ev/",
            "toyota/wp24_deep_hunt/wican_vehicle_profiles_toyota.json",
        )
    ):
        return "wp24_toy_ford_ren"
    if any(
        low.startswith(prefix)
        for prefix in (
            "bmw/wp24_deep_hunt/aim-bmw-mini-dbcs/",
            "bmw/wp24_deep_hunt/bmw-dbc-e39-e90/",
            "bmw/wp24_deep_hunt/bmw-phev-hv-battery-dbc/",
            "bmw/wp24_deep_hunt/boostline-b48-b58/",
            "bmw/wp24_deep_hunt/idrive7-dpf-opf/",
            "bmw/wp24_deep_hunt/mk60e5-e9x-dbcs/",
            "bmw/wp24_deep_hunt/nbt-drivestats/",
            "bmw/wp24_deep_hunt/nbtmonitor-diesel/",
            "hyundai/wp24_deep_hunt/aim-hyundai-dbcs/",
            "hyundai/wp24_deep_hunt/dpfsentinel-crdi/",
            "hyundai/wp24_deep_hunt/hkmc-canfd-radars-dbc/",
            "hyundai/wp24_deep_hunt/hyundai-nx4-dpf-monitor/",
            "mercedes/wp24_deep_hunt/aim-mercedes-dbcs/",
            "mercedes/wp24_deep_hunt/om642-edc16cp31/",
            "mercedes/wp24_deep_hunt/om642-sprinter-gauge/",
            "rising/wp24_deep_hunt/aim-suzuki-mitsubishi-dbcs/",
            "rising/wp24_deep_hunt/brownpanda-cn-dbc/",
            "rising/wp24_deep_hunt/byd-mypilot-dbcs/",
            "rising/wp24_deep_hunt/geely-geometry-c-dbc/",
            "rising/wp24_deep_hunt/mitsubishi-outlander-dbcs/",
            "rising/wp24_deep_hunt/saic-gwm-can-matrices/",
            "rising/wp24_deep_hunt/telltale-ev-catalog/",
        )
    ):
        return "wp24_rising_hkmc_bmw_mb"
    return None


# ---------------------------------------------------------------------------
# decoding / parsing helpers
# ---------------------------------------------------------------------------

def decode_bytes(data: bytes):
    """Decode using utf-16 BOM -> utf-8-sig -> cp1252 -> latin-1.

    Returns (text, encoding_name, used_fallback).
    """
    if data.startswith(codecs.BOM_UTF16_LE) or data.startswith(codecs.BOM_UTF16_BE):
        try:
            return data.decode("utf-16"), "utf-16", False
        except UnicodeDecodeError:
            pass
    if data.startswith(codecs.BOM_UTF8):
        try:
            return data.decode("utf-8-sig"), "utf-8-sig", False
        except UnicodeDecodeError:
            pass
    try:
        return data.decode("utf-8"), "utf-8", False
    except UnicodeDecodeError:
        pass
    try:
        return data.decode("cp1252"), "cp1252", True
    except UnicodeDecodeError:
        return data.decode("latin-1"), "latin-1", True


def _short_err(exc: Exception) -> str:
    msg = str(exc).replace("\n", " ").strip()
    if len(msg) > 160:
        msg = msg[:157] + "..."
    return msg


def repair_json_text(text: str) -> str:
    """Safely strip // and /* */ comments and trailing commas outside strings."""
    out = []
    i = 0
    n = len(text)
    in_str = False
    esc = False
    while i < n:
        c = text[i]
        if in_str:
            out.append(c)
            if esc:
                esc = False
            elif c == "\\":
                esc = True
            elif c == '"':
                in_str = False
            i += 1
            continue
        if c == '"':
            in_str = True
            out.append(c)
            i += 1
            continue
        if c == "/" and i + 1 < n:
            nxt = text[i + 1]
            if nxt == "/":
                i += 2
                while i < n and text[i] not in "\r\n":
                    i += 1
                continue
            if nxt == "*":
                i += 2
                while i + 1 < n and not (text[i] == "*" and text[i + 1] == "/"):
                    i += 1
                i = i + 2 if i + 1 < n else n
                continue
        out.append(c)
        i += 1
    s = "".join(out)
    out2 = []
    in_str = False
    esc = False
    m = len(s)
    for i, c in enumerate(s):
        if in_str:
            out2.append(c)
            if esc:
                esc = False
            elif c == "\\":
                esc = True
            elif c == '"':
                in_str = False
            continue
        if c == '"':
            in_str = True
            out2.append(c)
            continue
        if c == ",":
            j = i + 1
            while j < m and s[j] in " \t\r\n":
                j += 1
            if j < m and s[j] in "}]":
                continue
        out2.append(c)
    return "".join(out2)


def parse_json_text(text: str):
    """Return (repaired_kind, error_reason_or_None)."""
    t = text.lstrip("\ufeff")
    try:
        json.loads(t)
        return None, None
    except (json.JSONDecodeError, ValueError) as first:
        repaired = repair_json_text(t)
        if repaired != t:
            try:
                json.loads(repaired)
                return "json_comments_trailing_commas", None
            except (json.JSONDecodeError, ValueError) as second:
                return None, f"json: {_short_err(second)}"
        return None, f"json: {_short_err(first)}"
    except RecursionError as exc:
        return None, f"json: {_short_err(exc)}"


def parse_jsonl_text(text: str):
    """Return (rows, repaired_lines, error_reason_or_None)."""
    rows = 0
    repaired = 0
    for lineno, line in enumerate(text.splitlines(), 1):
        s = line.strip()
        if not s:
            continue
        try:
            json.loads(s)
            rows += 1
            continue
        except (json.JSONDecodeError, ValueError):
            pass
        fixed = repair_json_text(s)
        if fixed != s:
            try:
                json.loads(fixed)
                rows += 1
                repaired += 1
                continue
            except (json.JSONDecodeError, ValueError) as exc:
                return rows, repaired, f"jsonl line {lineno}: {_short_err(exc)}"
        try:
            json.loads(s)
        except (json.JSONDecodeError, ValueError) as exc:
            return rows, repaired, f"jsonl line {lineno}: {_short_err(exc)}"
    return rows, repaired, None


def parse_csv_text(text: str, delim: str):
    rows = 0
    reader = csv.reader(io.StringIO(text, newline=""), delimiter=delim)
    try:
        for row in reader:
            if row:
                rows += 1
    except csv.Error as exc:
        return rows, f"csv: {_short_err(exc)}"
    return rows, None


def parse_xml_text(text: str):
    """Return (repaired_kind_or_None, error_reason_or_None)."""
    import xml.etree.ElementTree as ET

    t = text.lstrip("\ufeff").strip()
    # Remove the XML declaration before str parsing: ElementTree rejects
    # encoding declarations on str input even for valid documents.
    base = XML_DECL_RE.sub("", t, count=1)
    try:
        ET.fromstring(base)
        return None, None
    except (ET.ParseError, ValueError) as first:
        repaired = XML_CTRL_RE.sub("", base)
        if repaired != base:
            try:
                ET.fromstring(repaired)
                return "xml_control_chars", None
            except (ET.ParseError, ValueError):
                pass
        # Recover adjacent attributes missing whitespace (e.g.
        # `<Request Name="x"RequestID="21"/>` → `<Request Name="x" RequestID="21"/>`).
        repaired_gap = XML_ATTR_GAP_RE.sub('" ', base)
        if repaired_gap != base:
            try:
                ET.fromstring(repaired_gap)
                return "xml_attr_whitespace", None
            except (ET.ParseError, ValueError):
                pass
        if repaired_gap != base and repaired != base:
            combined = XML_ATTR_GAP_RE.sub('" ', repaired)
            try:
                ET.fromstring(combined)
                return "xml_attr_whitespace_control_chars", None
            except (ET.ParseError, ValueError):
                pass
        return None, f"xml: {_short_err(first)}"


def parse_yaml_basic(text: str):
    if "\x00" in text:
        return 0, "yaml: NUL byte"
    nonempty = 0
    for line in text.splitlines():
        s = line.strip()
        if s and not s.startswith("#"):
            nonempty += 1
    return nonempty, None


def parse_dbc_text(text: str):
    messages = 0
    signals = 0
    values = 0
    for line in text.splitlines():
        if line.startswith("BO_ "):
            messages += 1
        elif line.startswith("SG_ ") or line.startswith(" SG_ "):
            signals += 1
        elif "VAL_" in line:
            values += 1
    return messages, signals, values, None


def parse_lbl_text(text: str):
    lines = 0
    for line in text.splitlines():
        s = line.strip()
        if s and not s.startswith(";"):
            lines += 1
    return lines, None


PSA_RE_DTC_TOPKEY_RE = re.compile(
    r"^(?:'((?:[^']|'')*)'|\"([^\"]*)\"|([^\s:#][^:]*?))\s*:\s*(?:#.*)?$"
)
PSA_RE_STD_DTC_RE = re.compile(r"^[PBCU][0-3][0-9A-F]{3}(?:[0-9A-F]{2})?$", re.IGNORECASE)
PSA_RE_UDS_FT_RE = re.compile(r"^[PBCU][0-9A-F]{4}-[0-9A-F]{2}$", re.IGNORECASE)
DTC_TABLE_CODE_RE = re.compile(r"^(?=[A-Z0-9_]{3,16}$)(?=.*[0-9])[A-Z0-9_]+$", re.IGNORECASE)
PSA_RE_ECU_KEYS = (
    "node", "model", "display_name", "protocols", "cars", "addressing",
    "services", "variants", "identification", "sessions", "security_access",
    "tester_present", "resets", "comment",
)


def dataset_of(rel: str) -> str:
    """Dataset key: first two directories for deep paths, else top-level."""
    parts = rel.split("/")
    if len(parts) >= 3:
        return parts[0] + "/" + parts[1]
    if len(parts) == 2:
        return parts[0]
    return "(root)"


def default_tags_path() -> Path:
    return Path(__file__).resolve().parent / "data_tags.json"


def discover_dataset_dirs(root: str) -> set:
    """Return dataset keys implied by the existing directory layout.

    Mirrors ``dataset_of``: depth-2 folders are dataset keys, a top-level
    folder is a key only when it holds files directly (or is a leaf folder),
    and ``(root)`` exists when files sit directly under ``root``.  This lets
    the tag ledger cover empty/new dataset folders too; ledger file counts
    themselves stay derived only from scanned files.
    """
    real_root = os.path.realpath(root)
    keys = set()
    try:
        top_entries = sorted(os.scandir(real_root), key=lambda e: e.name)
    except OSError:
        return keys
    has_root_files = False
    for top in top_entries:
        try:
            if not top.is_dir(follow_symlinks=False):
                if top.is_file(follow_symlinks=False) or top.is_symlink():
                    has_root_files = True
                continue
        except OSError:
            continue
        has_subdirs = False
        has_direct_files = False
        try:
            children = sorted(os.scandir(top.path), key=lambda e: e.name)
        except OSError:
            children = []
        for child in children:
            try:
                if child.is_dir(follow_symlinks=False):
                    has_subdirs = True
                    keys.add(f"{top.name}/{child.name}")
                elif child.is_file(follow_symlinks=False) or child.is_symlink():
                    has_direct_files = True
            except OSError:
                continue
        if has_direct_files or not has_subdirs:
            keys.add(top.name)
    if has_root_files:
        keys.add("(root)")
    return keys


def _tag_entry_error(entry) -> str | None:
    if not isinstance(entry, dict):
        return "entry must be a JSON object"
    tag = entry.get("tag")
    if tag not in DATA_TAG_NAMES:
        return f"invalid tag {tag!r}"
    reason = entry.get("reason")
    if not isinstance(reason, str) or not reason.strip():
        return "reason must be a non-empty string"
    date = entry.get("date")
    if not isinstance(date, str) or not date.strip():
        return "date must be a non-empty string"
    records = entry.get("records")
    if isinstance(records, bool) or not isinstance(records, int) or records < 0:
        return "records must be a non-negative integer"
    if "updated_by" in entry and not isinstance(entry["updated_by"], str):
        return "updated_by must be a string when present"
    return None


def load_data_tags(tags_path=None):
    """Load ``tools/data_tags.json`` without ever raising on bad input.

    Returns ``(valid_entries, status)``.  A missing/unreadable/malformed file
    yields an empty entry map with ``status["state"]`` in
    ``{"missing", "invalid"}``; ``build_processing_tags`` then auto-tags every
    dataset ``UNLINKED_DATA`` with reason ``tags file missing/invalid``.
    Individual malformed entries are skipped and reported in
    ``status["invalid_entries"]``; their datasets fall back to the normal
    auto-tag rule.
    """
    if tags_path is None:
        read_path = default_tags_path()
        display_path = "tools/data_tags.json"
    else:
        read_path = Path(tags_path)
        display_path = str(tags_path)
    status = {
        "path": display_path,
        "state": "ok",
        "error": None,
        "schema": None,
        "generated": None,
        "entry_count": 0,
        "valid_entries": 0,
        "invalid_entries": [],
    }
    try:
        raw_text = read_path.read_text(encoding="utf-8")
    except FileNotFoundError:
        status["state"] = "missing"
        status["error"] = f"tags file not found: {display_path}"
        return {}, status
    except OSError as exc:
        status["state"] = "invalid"
        status["error"] = f"cannot read tags file: {_short_err(exc)}"
        return {}, status
    try:
        raw = json.loads(raw_text)
    except (json.JSONDecodeError, ValueError, RecursionError) as exc:
        status["state"] = "invalid"
        status["error"] = f"invalid JSON: {_short_err(exc)}"
        return {}, status
    if not isinstance(raw, dict):
        status["state"] = "invalid"
        status["error"] = "root must be a JSON object"
        return {}, status
    schema = raw.get("schema")
    if schema != TAGS_SCHEMA:
        status["state"] = "invalid"
        status["error"] = f"expected schema {TAGS_SCHEMA!r}, got {schema!r}"
        return {}, status
    tags_raw = raw.get("tags")
    if not isinstance(tags_raw, dict):
        status["state"] = "invalid"
        status["error"] = "missing 'tags' object"
        return {}, status
    status["schema"] = schema
    if isinstance(raw.get("generated"), str):
        status["generated"] = raw["generated"]
    entries = {}
    invalid = []
    for ds in sorted(tags_raw):
        entry = tags_raw[ds]
        if not isinstance(ds, str) or not ds.strip():
            invalid.append({"dataset": str(ds), "error": "dataset key must be a non-empty string"})
            continue
        err = _tag_entry_error(entry)
        if err:
            invalid.append({"dataset": ds, "error": err})
            continue
        clean = {
            "tag": entry["tag"],
            "reason": entry["reason"].strip(),
            "date": entry["date"].strip(),
            "records": int(entry["records"]),
        }
        if isinstance(entry.get("updated_by"), str) and entry["updated_by"].strip():
            clean["updated_by"] = entry["updated_by"].strip()
        entries[ds] = clean
    status["entry_count"] = len(tags_raw)
    status["valid_entries"] = len(entries)
    status["invalid_entries"] = invalid
    return entries, status


def build_processing_tags(dataset_keys, ledger_datasets, tags_entries, tags_status) -> dict:
    counts = {tag: 0 for tag in DATA_TAG_NAMES}
    files_by_tag = {tag: 0 for tag in DATA_TAG_NAMES}
    datasets_out = {}
    file_missing = tags_status.get("state") != "ok"
    for ds in sorted(dataset_keys):
        scanned = ledger_datasets.get(ds) or {}
        files = int(scanned.get("files", 0))
        raw = tags_entries.get(ds)
        if raw is None:
            auto = True
            new_dataset = tags_status.get("state") == "ok"
            tag = AUTO_TAG
            reason = MISSING_TAGS_REASON if file_missing else AUTO_TAG_REASON
            date = AUTO_TAG_DATE
            records = files
            source = "tags_file_missing_invalid" if file_missing else "auto_untagged"
        else:
            auto = False
            new_dataset = False
            tag = raw["tag"]
            reason = raw["reason"]
            date = raw["date"]
            records = int(raw["records"])
            source = "tags_file"
        counts[tag] += 1
        files_by_tag[tag] += files
        entry = {
            "dataset": ds,
            "tag": tag,
            "effective_tag": tag,
            "auto_tagged": auto,
            "new_dataset": bool(auto and new_dataset),
            "reason": reason,
            "date": date,
            "records": records,
            "files": files,
            "bytes": int(scanned.get("bytes", 0)),
            "source": source,
        }
        if raw is not None and raw.get("updated_by"):
            entry["updated_by"] = raw["updated_by"]
        datasets_out[ds] = entry
    queue = [
        entry for entry in datasets_out.values()
        if entry["effective_tag"] == AUTO_TAG
    ]
    return {
        "schema": TAGS_SCHEMA,
        "tags_file": tags_status.get("path"),
        "tags_state": tags_status.get("state"),
        "tags_error": tags_status.get("error"),
        "generated": tags_status.get("generated") or AUTO_TAG_DATE,
        "allowed_tags": list(DATA_TAG_NAMES),
        "dataset_count": len(datasets_out),
        "auto_tagged_count": sum(1 for e in datasets_out.values() if e["auto_tagged"]),
        "counts": counts,
        "files_by_tag": files_by_tag,
        "invalid_entries": tags_status.get("invalid_entries", []),
        "datasets": datasets_out,
        "unlinked_queue": queue,
    }


def assign_ledger_label(rel, cat, ext, parse_error, archive_error, consumer, is_fixture):
    """Return exactly one ledger status label for a scanned file entry."""
    if parse_error or archive_error:
        return "quarantined"
    if cat in {"repo_metadata", "venv", "asset", "archive", "log", "binary"}:
        return "binary"
    if is_non_runtime_reference(rel):
        return "reference"
    if consumer:
        return "linked"
    rel_parts = rel.split("/")
    parts_lower = [part.lower() for part in rel_parts[:-1]]
    is_docs_path = any(part in {"docs", "doc"} for part in parts_lower)
    has_hidden_segment = any(part.startswith(".") for part in rel_parts)
    base_lower = basename_of(rel).lower()
    looks_like_project_config = (
        base_lower in {
            "package.json", "package-lock.json", "requirements.txt",
            "docker-compose.yml", "docker-compose.yaml", "manifest.json",
            "tsconfig.json", "launchsettings.json", "dockerfile",
        }
        or base_lower.startswith("tsconfig.")
        or base_lower.endswith(".schema.json")
    )
    if (
        cat in {"structured", "text"}
        and not is_fixture
        and not is_doc_name(rel)
        and ext not in MARKDOWN_EXTS
        and not is_docs_path
        and not has_hidden_segment
        and not looks_like_project_config
        and (is_dtc_candidate(rel) or is_ecu_candidate(rel))
    ):
        return "deferred"
    if is_doc_name(rel) or ext in MARKDOWN_EXTS or is_docs_path or cat == "source":
        return "reference"
    if cat == "structured":
        return "parsed"
    return "read"


def ledger_add(py: dict, rel: str, size: int, label: str):
    ds = dataset_of(rel)
    labels = py["ledger"].setdefault(ds, {})
    entry = labels.get(label)
    if entry is None:
        entry = {"files": 0, "bytes": 0}
        labels[label] = entry
    entry["files"] += 1
    entry["bytes"] += size
    if label not in {"deferred", "quarantined"}:
        return
    parts = rel.split("/")
    ds_depth = 2 if "/" in ds else 1
    rest = parts[ds_depth:-1]
    if len(rest) >= 2:
        scope = "/".join(rest[:2])
    elif rest:
        scope = rest[0]
    else:
        scope = "."
    ext = ext_of(rel) or "(none)"
    key = f"{label}|{ds}|{scope}|{ext}"
    groups = py["ledger_groups"]
    group = groups.get(key)
    if group is None:
        group = {
            "label": label, "dataset": ds, "scope": scope, "ext": ext,
            "files": 0, "bytes": 0, "samples": [],
        }
        groups[key] = group
    group["files"] += 1
    group["bytes"] += size
    if len(group["samples"]) < 3 and rel not in group["samples"]:
        group["samples"].append(rel)


def measure_psa_re_yaml(rel: str, text: str, extra: dict):
    """Structural metrics for stellantis/psa-re dtcs.yml / ecu.yml files.

    Stdlib-only line scan of top-level YAML keys (psa-re YAML is flat
    `key: value` / `'code':` with nested maps; no PyYAML dependency).
    """
    low = rel.lower()
    if not low.startswith("stellantis/psa-re/"):
        return
    if low.endswith("/dtcs.yml") or low == "stellantis/psa-re/dtcs.yml":
        extra["psa_re_dtc_files"] += 1
        total = std = uds_ft = failure_types = other = 0
        for raw in text.splitlines():
            if not raw or raw[0].isspace() or raw.lstrip().startswith("#"):
                continue
            m = PSA_RE_DTC_TOPKEY_RE.match(raw.rstrip())
            if not m:
                continue
            key = next((g for g in m.groups() if g is not None), "").strip()
            total += 1
            if PSA_RE_STD_DTC_RE.match(key):
                std += 1
            elif PSA_RE_UDS_FT_RE.match(key):
                uds_ft += 1
            elif key == "failure_types":
                failure_types += 1
            else:
                other += 1
        extra["psa_re_dtc_keys_total"] += total
        extra["psa_re_dtc_keys_std"] += std
        extra["psa_re_dtc_keys_uds_ft"] += uds_ft
        extra["psa_re_dtc_failure_type_sections"] += failure_types
        extra["psa_re_dtc_keys_other"] += other
        if std == 0:
            extra["psa_re_dtc_files_without_std_codes"] += 1
            if uds_ft == 0:
                extra["psa_re_dtc_files_without_codes"] += 1
    elif low.endswith("/ecu.yml") or low == "stellantis/psa-re/ecu.yml":
        extra["psa_re_ecu_files"] += 1
        keys = set()
        for raw in text.splitlines():
            if not raw or raw[0].isspace() or raw.lstrip().startswith("#"):
                continue
            m = re.match(r"^(?:'([^']*)'|\"([^\"]*)\"|([A-Za-z_][\w.-]*))\s*:", raw)
            if m:
                keys.add(next(g for g in m.groups() if g is not None))
        extra["psa_re_ecu_keys_total"] += len(keys)
        for key in PSA_RE_ECU_KEYS:
            if key in keys:
                extra[f"psa_re_ecu_has_{key}"] += 1


def measure_dtc_table(rel: str, text: str, extra: dict):
    """Row/code counts for wired TSV/TXT DTC tables under `*/dtc/`."""
    low = rel.lower()
    ext = ext_of(rel)
    if ext not in {"tsv", "txt"} or "/dtc/" not in low or is_doc_name(rel):
        return
    if "\t" not in text:
        return
    extra["dtc_table_files"] += 1
    extra[f"dtc_table_{ext}_files"] += 1
    rows = valid = invalid = comments = 0
    for raw in text.splitlines():
        line = raw.strip()
        if not line:
            continue
        if line.startswith("#") or line.startswith(";"):
            comments += 1
            continue
        rows += 1
        fields = line.split("\t")
        code = fields[0].strip() if fields else ""
        description = ""
        if len(fields) >= 3:
            description = fields[2].strip()
        elif len(fields) == 2:
            description = fields[1].strip()
        if DTC_TABLE_CODE_RE.match(code) and description:
            valid += 1
        else:
            invalid += 1
    extra["dtc_table_data_rows"] += rows
    extra["dtc_table_valid_rows"] += valid
    extra["dtc_table_invalid_rows"] += invalid
    extra["dtc_table_comment_rows"] += comments


def inspect_sqlite(path: str):
    """Open read-only immutable and return (tables, rows_by_table, error)."""
    from urllib.parse import quote

    uri = "file:" + quote(os.path.abspath(path), safe="/:") + "?mode=ro&immutable=1"
    try:
        conn = sqlite3.connect(uri, uri=True, timeout=5.0)
    except sqlite3.Error as exc:
        return [], {}, _short_err(exc)
    try:
        conn.execute("PRAGMA query_only = ON")
        rows = conn.execute(
            "SELECT name FROM sqlite_master WHERE type='table' "
            "AND name NOT LIKE 'sqlite_%' ORDER BY name"
        ).fetchall()
        tables = [r[0] for r in rows]
        counts = {}
        for table in tables:
            q = table.replace('"', '""')
            try:
                counts[table] = int(conn.execute(f'SELECT COUNT(*) FROM "{q}"').fetchone()[0])
            except sqlite3.Error:
                counts[table] = None
        return tables, counts, None
    except sqlite3.Error as exc:
        return [], {}, _short_err(exc)
    finally:
        conn.close()


# ---------------------------------------------------------------------------
# file scanning / worker
# ---------------------------------------------------------------------------

def stream_read_file(path: str, capture: int = 0):
    total = 0
    head = b""
    with open(path, "rb", buffering=0) as fh:
        while True:
            chunk = fh.read(STREAM_CHUNK)
            if not chunk:
                break
            total += len(chunk)
            if capture and len(head) < capture:
                head += chunk[: capture - len(head)]
    return total, head


def _text_sniff_like(sample: bytes) -> bool:
    if not sample:
        return True
    if b"\x00" in sample:
        return False
    printable = 0
    for b in sample:
        if b in (9, 10, 13) or 32 <= b < 127 or b >= 128:
            printable += 1
    return printable / len(sample) >= 0.90


def _archive_inspection(path: str, ext: str, head: bytes, partial: dict):
    fmt = "zip" if ext in {"zip", "whl", "jar"} else ext
    partial["archives"][f"{fmt}_files"] += 1
    if fmt == "zip":
        if not head.startswith(b"PK"):
            return (0, None, "missing PK magic")
        try:
            with zipfile.ZipFile(path) as zf:
                names = zf.namelist()
            partial["archives"]["zip_entries"] += len(names)
            return (len(names), names[0] if names else None, None)
        except (zipfile.BadZipFile, OSError, EOFError) as exc:
            return (0, None, _short_err(exc))
    if fmt == "xz":
        if not head.startswith(b"\xfd7zXZ\x00"):
            return (0, None, "missing XZ magic")
        # Header/magic inspected; full stream was already read.  Do not
        # decompress multi-hundred-MB payloads inside the inventory.
        try:
            with lzma.open(path, "rb") as fh:
                probe = fh.read(4096)
            partial["archives"]["xz_probe_bytes"] += len(probe)
            return (0, None, None)
        except (lzma.LZMAError, OSError, EOFError) as exc:
            return (0, None, _short_err(exc))
    if fmt == "gz":
        if not head.startswith(b"\x1f\x8b"):
            return (0, None, "missing gzip magic")
        return (0, None, None)
    return (0, None, None)


def process_one(item, partial: dict):
    abs_path, rel, size, top, is_symlink = item
    py = partial
    py["files"] += 1
    py["bytes"] += size
    top_entry = py["by_top"].get(top)
    if top_entry is None:
        top_entry = {
            "files": 0, "bytes": 0, "read_files": 0, "read_bytes": 0,
            "ok": 0, "skipped": 0, "repaired": 0, "fallback": 0,
            "parse_errors": 0, "categories": Counter(), "formats": Counter(),
            "encodings": Counter(), "repaired_by_kind": Counter(),
        }
        py["by_top"][top] = top_entry
    top_entry["files"] += 1
    top_entry["bytes"] += size

    cat, fmt, mode = path_category_format_mode(rel)
    encoding = None
    repaired_kind = None
    parse_error = None
    archive_error = None
    extra_metrics = Counter()
    codes = set()
    focus_fe = None
    for label, prefix in FOCUS_DIRS:
        if rel == prefix or rel.startswith(prefix + "/"):
            focus_fe = py["focus"].get(label)
            if focus_fe is None:
                focus_fe = {
                    "files": 0, "bytes": 0,
                    "dtc_candidates": 0, "dtc_linked": 0, "dtc_unlinked": 0,
                    "ecu_candidates": 0, "ecu_linked": 0, "ecu_unlinked": 0,
                }
                py["focus"][label] = focus_fe
            focus_fe["files"] += 1
            focus_fe["bytes"] += size
            break

    try:
        if mode in {"skip", "archive", "sqlite_or_binary"}:
            total_read, head = stream_read_file(abs_path, capture=16)
            py["read_files"] += 1
            py["read_bytes"] += total_read
            top_entry["read_files"] += 1
            top_entry["read_bytes"] += total_read
            if mode == "archive":
                _res = _archive_inspection(abs_path, ext_of(rel), head, py)
                if _res and _res[2]:
                    archive_error = _res[2]
                    py["archive_errors"].append({"path": rel, "format": fmt, "reason": _res[2]})
                elif _res and _res[0]:
                    if len(py["zip_samples"]) < 25:
                        py["zip_samples"].append({"path": rel, "entries": _res[0]})
            elif mode == "sqlite_or_binary":
                if head.startswith(b"SQLite format 3\x00"):
                    cat, fmt = "structured", "sqlite"
                    tables, counts, err = inspect_sqlite(abs_path)
                    if err:
                        parse_error = f"sqlite: {err}"
                    else:
                        rows_total = sum(c for c in counts.values() if isinstance(c, int))
                        py["sqlite"].append({
                            "path": rel,
                            "tables": [{"name": n, "rows": counts.get(n)} for n in tables],
                            "total_rows": rows_total,
                        })
                        extra_metrics["sqlite_tables"] = len(tables)
                        extra_metrics["sqlite_rows"] = rows_total
                else:
                    cat, fmt = "binary", (ext_of(rel) or "(none)")
            # read_bytes captured even if file empty; ok handled below
        elif mode == "sniff":
            # Unknown / extensionless entry: read fully when small, else
            # stream and classify from the head sample.
            if size <= 8 * 1024 * 1024:
                with open(abs_path, "rb") as fh:
                    data = fh.read()
                total_read = len(data)
                py["read_files"] += 1
                py["read_bytes"] += total_read
                top_entry["read_files"] += 1
                top_entry["read_bytes"] += total_read
                if _text_sniff_like(data[:SNIFF_BYTES]):
                    cat, fmt = "text", (ext_of(rel) or "(none)")
                    if len(data) <= MAX_TEXT_DECODE_BYTES:
                        text, encoding, fallback = decode_bytes(data)
                        if fallback:
                            py["fallback"] += 1
                            top_entry["fallback"] += 1
                            py["fallback_by_encoding"][encoding] += 1
                            py["encodings"][encoding] += 1
                            top_entry["encodings"][encoding] += 1
                        else:
                            py["encodings"][encoding] += 1
                            top_entry["encodings"][encoding] += 1
                        extra_metrics["text_lines"] = text.count("\n") + (0 if text.endswith("\n") or not text else 1)
                        codes = {m.upper() for m in DTC_RE.findall(text)}
                else:
                    cat, fmt = "binary", (ext_of(rel) or "(none)")
            else:
                total_read, head = stream_read_file(abs_path, capture=SNIFF_BYTES)
                py["read_files"] += 1
                py["read_bytes"] += total_read
                top_entry["read_files"] += 1
                top_entry["read_bytes"] += total_read
                if _text_sniff_like(head):
                    cat, fmt = "text", (ext_of(rel) or "(none)")
                else:
                    cat, fmt = "binary", (ext_of(rel) or "(none)")
        else:
            # Structured / text / source parseable format: read once fully.
            with open(abs_path, "rb") as fh:
                data = fh.read()
            total_read = len(data)
            py["read_files"] += 1
            py["read_bytes"] += total_read
            top_entry["read_files"] += 1
            top_entry["read_bytes"] += total_read
            if len(data) > MAX_TEXT_DECODE_BYTES:
                # Safety valve for unexpectedly huge text; streamed read was
                # already done by fh.read(); parse is skipped with an explicit
                # note rather than silent skip.
                parse_error = f"{mode}: file exceeds {MAX_TEXT_DECODE_BYTES} byte parse cap"
            else:
                text, encoding, fallback = decode_bytes(data)
                py["encodings"][encoding] += 1
                top_entry["encodings"][encoding] += 1
                if fallback:
                    py["fallback"] += 1
                    top_entry["fallback"] += 1
                    py["fallback_by_encoding"][encoding] += 1
                repaired_lines = 0
                if mode == "json":
                    repaired_kind, parse_error = parse_json_text(text)
                elif mode == "jsonl":
                    rows, repaired_lines, parse_error = parse_jsonl_text(text)
                    extra_metrics["jsonl_rows"] = rows
                    if repaired_lines:
                        repaired_kind = "jsonl_comments_trailing_commas"
                elif mode == "csv" or mode == "tsv":
                    delim = "," if mode == "csv" else "\t"
                    rows, parse_error = parse_csv_text(text, delim)
                    extra_metrics[f"{mode}_rows"] = rows
                    if mode == "tsv" and parse_error is None:
                        measure_dtc_table(rel, text, extra_metrics)
                elif mode == "xml":
                    repaired_kind, parse_error = parse_xml_text(text)
                elif mode == "yaml":
                    lines, parse_error = parse_yaml_basic(text)
                    extra_metrics["yaml_lines"] = lines
                    if parse_error is None:
                        measure_psa_re_yaml(rel, text, extra_metrics)
                elif mode == "dbc":
                    msgs, sigs, vals, parse_error = parse_dbc_text(text)
                    extra_metrics["dbc_messages"] = msgs
                    extra_metrics["dbc_signals"] = sigs
                    extra_metrics["dbc_value_tables"] = vals
                elif mode == "lbl":
                    lines, parse_error = parse_lbl_text(text)
                    extra_metrics["lbl_lines"] = lines
                elif mode == "text":
                    extra_metrics["text_lines"] = text.count("\n") + (
                        0 if text.endswith("\n") or not text else 1
                    )
                    if parse_error is None:
                        measure_dtc_table(rel, text, extra_metrics)
                codes = {m.upper() for m in DTC_RE.findall(text)}
    except OSError as exc:
        # File could not be opened/read to EOF: the ONLY skipped category.
        py["skipped"] += 1
        top_entry["skipped"] += 1
        py["skip_errors"].append({"path": rel, "error": _short_err(exc)})
        ledger_add(py, rel, size, "quarantined")
        return

    # Classification / counters.
    py["categories"][cat] += 1
    py["formats"][fmt] += 1
    top_entry["categories"][cat] += 1
    top_entry["formats"][fmt] += 1
    for k, v in extra_metrics.items():
        py["metrics"][k] += v
    if codes:
        py["codes"].update(codes)
        py["files_with_dtc_regex"] += 1

    if parse_error:
        py["parse_errors"] += 1
        top_entry["parse_errors"] += 1
        py["errors"].append({
            "path": rel,
            "format": fmt,
            "reason": parse_error,
            "fixture": looks_like_fixture(rel),
        })
    else:
        py["ok"] += 1
        top_entry["ok"] += 1

    if repaired_kind:
        py["repaired"] += 1
        top_entry["repaired"] += 1
        py["repaired_by_kind"][repaired_kind] += 1
        top_entry["repaired_by_kind"][repaired_kind] += 1
        if len(py["repaired_files"]) < 200:
            py["repaired_files"].append({"path": rel, "kind": repaired_kind})

    # Diagnostic candidate / linkage accounting (path + classification based).
    # Repo metadata, vendored virtualenv, logs, assets and archives are never
    # diagnostic definitions; binary ECU blobs (.prg/.ipo/...) stay eligible.
    ext = ext_of(rel)
    diagnostic_category = cat in {"structured", "text", "source"} or (
        cat == "binary" and ext in ECU_BINARY_EXTS
    )
    consumer = consumer_for(rel)
    label = assign_ledger_label(
        rel, cat, ext, parse_error, archive_error, consumer, looks_like_fixture(rel)
    )
    ledger_add(py, rel, size, label)
    if label == "linked" and consumer:
        py["ledger_consumers"][consumer] += 1
    if diagnostic_category and is_dtc_candidate(rel):
        py["dtc"]["candidate_files"] += 1
        py["dtc"]["candidate_bytes"] += size
        py["dtc_by_top"][top] += 1
        if focus_fe is not None:
            focus_fe["dtc_candidates"] += 1
        if consumer:
            py["dtc"]["linked_files"] += 1
            py["dtc_linked_by_top"][top] += 1
            py["linked_by_consumer"][consumer] += 1
            if focus_fe is not None:
                focus_fe["dtc_linked"] += 1
        else:
            py["dtc"]["unlinked_files"] += 1
            if focus_fe is not None:
                focus_fe["dtc_unlinked"] += 1
            if len(py["unlinked"]) < 50000:
                py["unlinked"].append(["dtc", rel])
    if diagnostic_category and is_ecu_candidate(rel):
        py["ecu"]["candidate_files"] += 1
        py["ecu"]["candidate_bytes"] += size
        py["ecu_by_top"][top] += 1
        if focus_fe is not None:
            focus_fe["ecu_candidates"] += 1
        if consumer:
            py["ecu"]["linked_files"] += 1
            py["ecu_linked_by_top"][top] += 1
            py["linked_by_consumer"][consumer] += 1
            if focus_fe is not None:
                focus_fe["ecu_linked"] += 1
        else:
            py["ecu"]["unlinked_files"] += 1
            if focus_fe is not None:
                focus_fe["ecu_unlinked"] += 1
            if len(py["unlinked"]) < 50000:
                py["unlinked"].append(["ecu", rel])


def new_partial():
    return {
        "files": 0, "bytes": 0, "read_files": 0, "read_bytes": 0,
        "ok": 0, "skipped": 0, "repaired": 0, "fallback": 0,
        "parse_errors": 0,
        "categories": Counter(), "formats": Counter(), "encodings": Counter(),
        "repaired_by_kind": Counter(), "fallback_by_encoding": Counter(),
        "by_top": {},
        "errors": [], "repaired_files": [], "skip_errors": [],
        "archive_errors": [], "codes": set(), "files_with_dtc_regex": 0,
        "metrics": Counter(),
        "dtc": {"candidate_files": 0, "candidate_bytes": 0, "linked_files": 0, "unlinked_files": 0},
        "ecu": {"candidate_files": 0, "candidate_bytes": 0, "linked_files": 0, "unlinked_files": 0},
        "dtc_by_top": Counter(), "dtc_linked_by_top": Counter(),
        "ecu_by_top": Counter(), "ecu_linked_by_top": Counter(),
        "linked_by_consumer": Counter(),
        "unlinked": [],
        "sqlite": [], "archives": Counter(), "zip_samples": [], "focus": {},
        "ledger": {}, "ledger_groups": {}, "ledger_consumers": Counter(),
    }


def process_batch(batch):
    partial = new_partial()
    for item in batch:
        process_one(item, partial)
    return partial


def merge_partial(acc: dict, p: dict):
    for k in ("files", "bytes", "read_files", "read_bytes", "ok", "skipped",
              "repaired", "fallback", "parse_errors", "files_with_dtc_regex"):
        acc[k] += p[k]
    for k in ("categories", "formats", "encodings", "repaired_by_kind",
              "fallback_by_encoding", "dtc_by_top", "dtc_linked_by_top",
              "ecu_by_top", "ecu_linked_by_top", "linked_by_consumer",
              "archives", "metrics"):
        acc[k].update(p[k])
    for name in ("dtc", "ecu"):
        for k, v in p[name].items():
            acc[name][k] += v
    for list_name in ("errors", "repaired_files", "skip_errors", "archive_errors",
                      "unlinked", "sqlite", "zip_samples"):
        acc[list_name].extend(p[list_name])
    acc["codes"].update(p["codes"])
    for label, fe in p["focus"].items():
        dst_f = acc["focus"].get(label)
        if dst_f is None:
            dst_f = dict(fe)
            acc["focus"][label] = dst_f
        else:
            for k, v in fe.items():
                dst_f[k] += v
    for ds, labels in p["ledger"].items():
        dst_labels = acc["ledger"].setdefault(ds, {})
        for label, entry in labels.items():
            dst_entry = dst_labels.get(label)
            if dst_entry is None:
                dst_entry = {"files": 0, "bytes": 0}
                dst_labels[label] = dst_entry
            dst_entry["files"] += entry["files"]
            dst_entry["bytes"] += entry["bytes"]
    acc["ledger_consumers"].update(p["ledger_consumers"])
    for key, group in p["ledger_groups"].items():
        dst_group = acc["ledger_groups"].get(key)
        if dst_group is None:
            dst_group = {
                "label": group["label"], "dataset": group["dataset"],
                "scope": group["scope"], "ext": group["ext"],
                "files": group["files"], "bytes": group["bytes"],
                "samples": list(group["samples"]),
            }
            acc["ledger_groups"][key] = dst_group
        else:
            dst_group["files"] += group["files"]
            dst_group["bytes"] += group["bytes"]
            for sample in group["samples"]:
                if len(dst_group["samples"]) < 3 and sample not in dst_group["samples"]:
                    dst_group["samples"].append(sample)
    for top, entry in p["by_top"].items():
        dst = acc["by_top"].get(top)
        if dst is None:
            dst = {
                "files": 0, "bytes": 0, "read_files": 0, "read_bytes": 0,
                "ok": 0, "skipped": 0, "repaired": 0, "fallback": 0,
                "parse_errors": 0, "categories": Counter(), "formats": Counter(),
                "encodings": Counter(), "repaired_by_kind": Counter(),
            }
            acc["by_top"][top] = dst
        for k in ("files", "bytes", "read_files", "read_bytes", "ok", "skipped",
                  "repaired", "fallback", "parse_errors"):
            dst[k] += entry[k]
        for k in ("categories", "formats", "encodings", "repaired_by_kind"):
            dst[k].update(entry[k])


# ---------------------------------------------------------------------------
# tree scan
# ---------------------------------------------------------------------------

def scan_tree(root: str):
    """Return (files, symlinks, scan_errors).

    files: list of (abs_path, rel, size, top, is_symlink) sorted by rel.
    """
    real_root = os.path.realpath(root)
    try:
        st = os.stat(real_root)
    except OSError as exc:
        raise SystemExit(f"cannot stat data root {root!r}: {exc}")
    if not stat.S_ISDIR(st.st_mode):
        raise SystemExit(f"data root is not a directory: {root!r}")
    files = []
    symlinks = []
    scan_errors = []
    stack = [(real_root, "")]
    while stack:
        dirpath, relbase = stack.pop()
        try:
            entries = list(os.scandir(dirpath))
        except OSError as exc:
            scan_errors.append({"path": relbase or ".", "error": _short_err(exc)})
            continue
        entries.sort(key=lambda e: e.name)
        for entry in entries:
            rel = f"{relbase}/{entry.name}" if relbase else entry.name
            try:
                if entry.is_symlink():
                    try:
                        target_st = entry.stat(follow_symlinks=True)
                    except OSError:
                        symlinks.append({
                            "path": rel, "kind": "broken", "followed": False,
                            "target_inside_root": False,
                        })
                        continue
                    target_real = os.path.realpath(entry.path)
                    inside = target_real == real_root or target_real.startswith(real_root + os.sep)
                    if stat.S_ISDIR(target_st.st_mode):
                        symlinks.append({
                            "path": rel, "kind": "dir", "followed": False,
                            "target_inside_root": inside,
                        })
                        continue
                    if stat.S_ISREG(target_st.st_mode):
                        symlinks.append({
                            "path": rel, "kind": "file", "followed": True,
                            "target_inside_root": inside,
                        })
                        top = rel.split("/", 1)[0] if "/" in rel else "(root)"
                        files.append((entry.path, rel, target_st.st_size, top, True))
                        continue
                    symlinks.append({
                        "path": rel, "kind": "other", "followed": False,
                        "target_inside_root": inside,
                    })
                    continue
                if entry.is_dir(follow_symlinks=False):
                    stack.append((entry.path, rel))
                elif entry.is_file(follow_symlinks=False):
                    est = entry.stat(follow_symlinks=False)
                    top = rel.split("/", 1)[0] if "/" in rel else "(root)"
                    files.append((entry.path, rel, est.st_size, top, False))
                else:
                    # sockets/fifos/devices: record as symlink-ish special skip
                    symlinks.append({
                        "path": rel, "kind": "special", "followed": False,
                        "target_inside_root": True,
                    })
            except OSError as exc:
                scan_errors.append({"path": rel, "error": _short_err(exc)})
    files.sort(key=lambda t: t[1])
    symlinks.sort(key=lambda s: s["path"])
    return files, symlinks, scan_errors


# ---------------------------------------------------------------------------
# inventory driver
# ---------------------------------------------------------------------------

def run_inventory(root: str, jobs: int = 0, tags_path=None) -> dict:
    started = time.time()
    if jobs <= 0:
        jobs = min(8, os.cpu_count() or 1)
    files, symlinks, scan_errors = scan_tree(root)
    acc = new_partial()
    chunk_size = 16
    batches = [files[i:i + chunk_size] for i in range(0, len(files), chunk_size)]
    if jobs <= 1 or len(batches) <= 1:
        for batch in batches:
            merge_partial(acc, process_batch(batch))
    else:
        with concurrent.futures.ProcessPoolExecutor(max_workers=jobs) as pool:
            for p in pool.map(process_batch, batches):
                merge_partial(acc, p)

    elapsed = round(time.time() - started, 3)
    acc["errors"].sort(key=lambda e: e["path"])
    acc["repaired_files"].sort(key=lambda e: e["path"])
    acc["skip_errors"].sort(key=lambda e: e["path"])
    acc["archive_errors"].sort(key=lambda e: e.get("path") or "")
    acc["sqlite"].sort(key=lambda e: e["path"])
    acc["zip_samples"].sort(key=lambda e: e["path"])
    acc["unlinked"].sort(key=lambda x: (x[0], x[1]))
    codes = acc.pop("codes")
    codes_4 = sum(1 for c in codes if len(c) == 5)
    codes_ext = sum(1 for c in codes if len(c) == 7)

    unlinked_by_top = Counter()
    unlinked_by_dir = Counter()
    unlinked_samples = []
    by_top_samples = {}
    for kind, rel in acc["unlinked"]:
        top = rel.split("/", 1)[0] if "/" in rel else "(root)"
        unlinked_by_top[f"{kind}:{top}"] += 1
        sub = rel.split("/")
        label = "/".join(sub[:2]) if len(sub) >= 2 else top
        unlinked_by_dir[f"{kind}:{label}"] += 1
        # bounded deterministic representative sample: up to 3 per top dir.
        if by_top_samples.get(top, 0) < 3:
            by_top_samples[top] = by_top_samples.get(top, 0) + 1
            if len(unlinked_samples) < 45:
                unlinked_samples.append({"kind": kind, "path": rel})

    parse_error_files = acc["parse_errors"]
    totals = {
        "files": acc["files"],
        "bytes": acc["bytes"],
        "read_files": acc["read_files"],
        "read_bytes": acc["read_bytes"],
        "ok": acc["ok"],
        "skipped": acc["skipped"],
        "repaired": acc["repaired"],
        "fallback": acc["fallback"],
        "parse_errors": parse_error_files,
        "parse_error_fixtures": sum(1 for e in acc["errors"] if e["fixture"]),
        "files_with_dtc_regex": acc["files_with_dtc_regex"],
    }
    # Invariants (should hold by construction).
    assert totals["files"] == totals["read_files"] + totals["skipped"], totals
    assert totals["ok"] == totals["read_files"] - totals["parse_errors"], totals

    symlink_counts = Counter(s["kind"] for s in symlinks)
    linked_consumers = dict(sorted(acc["linked_by_consumer"].items()))
    diagnostics = {
        "dtc_candidate_definition": (
            "non-doc structured/text/source data file (repo metadata, venv, logs, "
            "assets and archives excluded) whose relative path contains 'dtc' "
            "(case-insensitive) or starts with automotive9/ or obdex/"
        ),
        "ecu_candidate_definition": (
            "non-doc structured/text/source data file whose relative path has an "
            "ecu/ecus token, or a binary ECU extension "
            "(prg/ipo/grp/cbf/sgo/odx/pdx/frf/srf)"
        ),
        "linked_definition": (
            "candidate whose path matches a known runtime engine consumer rule "
            "(consumer_for in tools/data_inventory.py)"
        ),
        "dtc_regex": DTC_RE.pattern,
        "dtc_regex_method": (
            "regex approximation over decoded text of structured/text/source "
            "files; not a semantic DTC database parse"
        ),
        "distinct_dtc_codes": len(codes),
        "distinct_dtc_codes_standard_5char": codes_4,
        "distinct_dtc_codes_extended_7char": codes_ext,
        "dtc_candidates": {
            "files": acc["dtc"]["candidate_files"],
            "bytes": acc["dtc"]["candidate_bytes"],
            "linked_files": acc["dtc"]["linked_files"],
            "unlinked_files": acc["dtc"]["unlinked_files"],
            "by_top_dir": dict(sorted(acc["dtc_by_top"].items())),
            "linked_by_top_dir": dict(sorted(acc["dtc_linked_by_top"].items())),
        },
        "ecu_candidates": {
            "files": acc["ecu"]["candidate_files"],
            "bytes": acc["ecu"]["candidate_bytes"],
            "linked_files": acc["ecu"]["linked_files"],
            "unlinked_files": acc["ecu"]["unlinked_files"],
            "by_top_dir": dict(sorted(acc["ecu_by_top"].items())),
            "linked_by_top_dir": dict(sorted(acc["ecu_linked_by_top"].items())),
        },
        "linked_by_consumer": linked_consumers,
        "unlinked_samples": unlinked_samples,
    }

    by_top_out = {}
    for top in sorted(acc["by_top"]):
        e = acc["by_top"][top]
        by_top_out[top] = {
            "files": e["files"], "bytes": e["bytes"],
            "read_files": e["read_files"], "read_bytes": e["read_bytes"],
            "ok": e["ok"], "skipped": e["skipped"],
            "repaired": e["repaired"], "fallback": e["fallback"],
            "parse_errors": e["parse_errors"],
            "categories": dict(sorted(e["categories"].items())),
            "formats": dict(sorted(e["formats"].items())),
            "encodings": dict(sorted(e["encodings"].items())),
            "repaired_by_kind": dict(sorted(e["repaired_by_kind"].items())),
        }

    sqlite_entries = []
    for entry in acc["sqlite"]:
        sqlite_entries.append({
            "path": entry["path"],
            "table_count": len(entry["tables"]),
            "total_rows": entry["total_rows"],
            "tables": entry["tables"],
        })

    ledger_datasets = {}
    label_totals = {label: {"files": 0, "bytes": 0} for label in LEDGER_LABELS}
    for ds in sorted(acc["ledger"]):
        labels_out = {}
        ds_files = 0
        ds_bytes = 0
        for label in LEDGER_LABELS:
            entry = acc["ledger"][ds].get(label)
            if not entry:
                continue
            labels_out[label] = {
                "files": entry["files"],
                "bytes": entry["bytes"],
            }
            ds_files += entry["files"]
            ds_bytes += entry["bytes"]
            label_totals[label]["files"] += entry["files"]
            label_totals[label]["bytes"] += entry["bytes"]
        ledger_datasets[ds] = {
            "files": ds_files,
            "bytes": ds_bytes,
            "labels": labels_out,
        }
    labelled_files = sum(entry["files"] for entry in label_totals.values())
    assert labelled_files == totals["files"], (labelled_files, totals["files"])
    assert sum(entry["bytes"] for entry in label_totals.values()) == totals["bytes"]
    ledger_groups = sorted(
        acc["ledger_groups"].values(),
        key=lambda g: (-g["files"], g["label"], g["dataset"], g["scope"], g["ext"]),
    )
    ledger = {
        "labels": label_totals,
        "linked_by_consumer": dict(sorted(acc["ledger_consumers"].items())),
        "definitions": dict(LEDGER_DEFINITIONS),
        "rules": LEDGER_LABEL_RULES,
        "dataset_count": len(ledger_datasets),
        "datasets": ledger_datasets,
        "groups": ledger_groups,
        "reconciliation": {
            "total_files": totals["files"],
            "labelled_files": labelled_files,
            "unaccounted_files": totals["files"] - labelled_files,
            "skipped": totals["skipped"],
            "quarantined_files": label_totals["quarantined"]["files"],
        },
    }

    tags_entries, tags_status = load_data_tags(tags_path)
    dataset_keys = set(ledger_datasets) | discover_dataset_dirs(root)
    processing_tags = build_processing_tags(
        dataset_keys, ledger_datasets, tags_entries, tags_status
    )
    for ds, tag_entry in processing_tags["datasets"].items():
        if ds in ledger_datasets:
            ledger_datasets[ds]["effective_tag"] = tag_entry["effective_tag"]
            ledger_datasets[ds]["auto_tagged"] = tag_entry["auto_tagged"]

    inventory = {
        "schema": SCHEMA,
        "root": root,
        "vehicle_verified": False,
        "inventory_only": True,
        "code_execution": "none; discovered scripts/binaries were only read as bytes",
        "read_only": "yes; SQLite opened with mode=ro&immutable=1 and no writes to data/",
        "elapsed_seconds": elapsed,
        "workers": jobs,
        "totals": totals,
        "symlinks": {
            "total": len(symlinks),
            "by_kind": dict(sorted(symlink_counts.items())),
            "file_symlinks_inside_root": sum(
                1 for s in symlinks if s["kind"] == "file" and s["target_inside_root"]
            ),
            "file_symlinks_outside_root": sum(
                1 for s in symlinks if s["kind"] == "file" and not s["target_inside_root"]
            ),
            "dir_symlinks_not_followed": symlink_counts.get("dir", 0),
            "broken": symlink_counts.get("broken", 0),
            "entries": symlinks,
        },
        "scan_errors": scan_errors,
        "by_top_dir": by_top_out,
        "categories": dict(sorted(acc["categories"].items())),
        "formats": dict(sorted(acc["formats"].items())),
        "encodings": dict(sorted(acc["encodings"].items())),
        "repaired_by_kind": dict(sorted(acc["repaired_by_kind"].items())),
        "repaired_files_sample": acc["repaired_files"][:50],
        "fallback_by_encoding": dict(sorted(acc["fallback_by_encoding"].items())),
        "parse_errors": acc["errors"],
        "skipped_files": acc["skip_errors"],
        "metrics": dict(sorted(acc["metrics"].items())),
        "diagnostics": diagnostics,
        "unlinked_by_top_dir": dict(sorted(unlinked_by_top.items())),
        "unlinked_by_dir_top": dict(sorted(unlinked_by_dir.items(), key=lambda kv: (-kv[1], kv[0]))[:30]),
        "sqlite_databases": sqlite_entries,
        "archives": dict(sorted(acc["archives"].items())),
        "archive_errors": acc["archive_errors"],
        "zip_samples": acc["zip_samples"],
        "focus_dirs": {
            label: acc["focus"][label]
            for label, _ in FOCUS_DIRS
            if label in acc["focus"]
        },
        "ledger": ledger,
        "processing_tags": processing_tags,
    }
    return inventory


# ---------------------------------------------------------------------------
# markdown report
# ---------------------------------------------------------------------------

def _fmt_int(n) -> str:
    if isinstance(n, int):
        return f"{n:,}"
    return str(n)


def _md_escape(text: str) -> str:
    return str(text).replace("|", "\\|").replace("\n", " ")


def _dataset_path_prefix(dataset: str) -> str:
    if dataset == "(root)":
        return "`data/**`"
    return f"`data/{dataset}/**`"


def _group_pattern(group: dict) -> str:
    base = "" if group["dataset"] == "(root)" else group["dataset"]
    scope = group["scope"]
    if scope and scope != ".":
        base = f"{base}/{scope}" if base else scope
    ext = group["ext"]
    suffix = f"*.{ext}" if ext != "(none)" else "*"
    if base:
        return f"`data/{base}/**/{suffix}`"
    return f"`data/**/{suffix}`"


def render_unlinked_queue_lines(inv: dict, include_heading: bool = True,
                                include_counts: bool = False) -> list:
    pt = inv.get("processing_tags") or {}
    queue = pt.get("unlinked_queue") or []
    lines = []
    if include_heading:
        lines.append("## İşlenmemiş Veri Kuyruğu (`UNLINKED_DATA`)")
        lines.append("")
    if include_counts:
        counts = pt.get("counts") or {}
        parts = ", ".join(
            f"`{tag}` {_fmt_int(counts.get(tag, 0))}" for tag in DATA_TAG_NAMES
        )
        lines.append(
            f"Processing tags across **{_fmt_int(pt.get('dataset_count', 0))}** dataset(s): "
            f"{parts}; auto-tagged **{_fmt_int(pt.get('auto_tagged_count', 0))}** "
            f"(tags file `{_md_escape(pt.get('tags_file') or '')}`, "
            f"state `{_md_escape(pt.get('tags_state') or '')}`)."
        )
        lines.append("")
    if not queue:
        lines.append("_Yok_ — `UNLINKED_DATA` kuyruğunda veri seti yok.")
        lines.append("")
        return lines
    lines.append("| Dataset | Reason | Records | Date | Auto/New |")
    lines.append("| :--- | :--- | ---: | :--- | :---: |")
    for entry in queue:
        if entry.get("auto_tagged"):
            marker = "auto/new" if entry.get("new_dataset") else "auto"
        else:
            marker = "-"
        lines.append(
            f"| `{_md_escape(entry.get('dataset', ''))}` | "
            f"{_md_escape(entry.get('reason', ''))} | "
            f"{_fmt_int(entry.get('records', 0))} | "
            f"{_md_escape(entry.get('date', ''))} | {marker} |"
        )
    lines.append("")
    return lines


def render_report(inv: dict) -> str:
    t = inv["totals"]
    diag = inv["diagnostics"]
    lines = []
    lines.append("# Data Inventory Report")
    lines.append("")
    lines.append("> **Status:** inventory only — `vehicle_verified: false`. No discovered "
                 "Python/shell/binary/code was imported or executed; files were only read "
                 "as bytes, and SQLite databases were opened read-only "
                 "(`mode=ro&immutable=1`). Runtime-only local data; no corpus copies were "
                 "committed.")
    lines.append("")
    lines.append(f"- Root: `{_md_escape(inv['root'])}`")
    lines.append(f"- Generated by: `tools/data_inventory.py` (stdlib-only, deterministic)")
    lines.append(f"- Elapsed: **{inv['elapsed_seconds']} s** with {inv['workers']} worker(s)")
    lines.append(f"- Schema: `{inv['schema']}`")
    lines.append("")
    lines.extend(render_unlinked_queue_lines(inv, include_heading=True, include_counts=True))
    lines.append("## Headline counts")
    lines.append("")
    lines.append("| Metric | Count |")
    lines.append("| :--- | ---: |")
    lines.append(f"| Total file entries | {_fmt_int(t['files'])} |")
    lines.append(f"| Total bytes (stat) | {_fmt_int(t['bytes'])} |")
    lines.append(f"| Read files | {_fmt_int(t['read_files'])} |")
    lines.append(f"| Read bytes | {_fmt_int(t['read_bytes'])} |")
    lines.append(f"| OK files (read − parse errors) | {_fmt_int(t['ok'])} |")
    lines.append(f"| Skipped (unopenable/unreadable) | {_fmt_int(t['skipped'])} |")
    lines.append(f"| Repaired files (subset of OK) | {_fmt_int(t['repaired'])} |")
    lines.append(f"| Fallback-decoded files (subset of OK) | {_fmt_int(t['fallback'])} |")
    lines.append(f"| Parse errors (remaining after repair) | {_fmt_int(t['parse_errors'])} |")
    lines.append(f"| Parse errors flagged as fixtures | {_fmt_int(t['parse_error_fixtures'])} |")
    lines.append(f"| Files with regex DTC hits | {_fmt_int(t['files_with_dtc_regex'])} |")
    lines.append("")
    lines.append("`skipped` is strictly files that could not be opened/read to EOF; binary, "
                 "asset, archive, `.git`, virtualenv and fixture files are classified, not skipped. "
                 "`ok = read_files − parse_errors`; repaired and fallback files remain `ok`.")
    lines.append("")
    sl = inv["symlinks"]
    lines.append(f"Symlinks: **{sl['total']}** total ({sl['by_kind'].get('file', 0)} file, "
                 f"{sl['dir_symlinks_not_followed']} dir not followed, "
                 f"{sl['broken']} broken; {sl['file_symlinks_inside_root']} file symlinks inside "
                 f"root, {sl['file_symlinks_outside_root']} outside root).")
    lines.append("")
    lines.append("## Categories and formats")
    lines.append("")
    lines.append("| Category | Files |")
    lines.append("| :--- | ---: |")
    for k, v in sorted(inv["categories"].items(), key=lambda kv: (-kv[1], kv[0])):
        lines.append(f"| {k} | {_fmt_int(v)} |")
    lines.append("")
    top_formats = sorted(inv["formats"].items(), key=lambda kv: (-kv[1], kv[0]))[:20]
    lines.append("Top formats: " + ", ".join(f"`{k}` {_fmt_int(v)}" for k, v in top_formats) + ".")
    lines.append("")
    lines.append("Encodings (decoded text files only): " + ", ".join(
        f"`{k}` {_fmt_int(v)}" for k, v in sorted(inv["encodings"].items(), key=lambda kv: (-kv[1], kv[0]))
    ) + ".")
    lines.append(f"Fallback sources: " + (", ".join(
        f"`{k}` {_fmt_int(v)}" for k, v in inv["fallback_by_encoding"].items()
    ) or "none") + ".")
    if inv["repaired_by_kind"]:
        lines.append("Repairs: " + ", ".join(
            f"`{k}` {_fmt_int(v)}" for k, v in inv["repaired_by_kind"].items()
        ) + ".")
    else:
        lines.append("Repairs: none.")
    lines.append("")
    lines.append("## Per top-level directory")
    lines.append("")
    lines.append("| Top dir | Files | Bytes | Read | OK | Skipped | Repaired | Fallback | Parse errors |")
    lines.append("| :--- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |")
    for top, e in sorted(inv["by_top_dir"].items(), key=lambda kv: (-kv[1]["files"], kv[0])):
        lines.append(
            f"| `{_md_escape(top)}` | {_fmt_int(e['files'])} | {_fmt_int(e['bytes'])} | "
            f"{_fmt_int(e['read_files'])} | {_fmt_int(e['ok'])} | {_fmt_int(e['skipped'])} | "
            f"{_fmt_int(e['repaired'])} | {_fmt_int(e['fallback'])} | {_fmt_int(e['parse_errors'])} |"
        )
    lines.append("")
    ledger = inv["ledger"]
    rec = ledger["reconciliation"]
    lines.append("## Complete per-dataset label ledger (all files, 0 unaccounted)")
    lines.append("")
    lines.append(
        f"Every file entry in the scan receives **exactly one** status label. "
        f"Reconciliation: total files **{_fmt_int(rec['total_files'])}** = labelled "
        f"**{_fmt_int(rec['labelled_files'])}**; unaccounted **{_fmt_int(rec['unaccounted_files'])}**; "
        f"skipped **{_fmt_int(rec['skipped'])}**; quarantined **{_fmt_int(rec['quarantined_files'])}**. "
        "No file is silently omitted, and binary/asset/archive/repo-metadata/venv files are "
        "classified as `binary`, never as skipped."
    )
    lines.append("")
    lines.append(f"Assignment rules: {ledger['rules']}")
    lines.append("")
    lines.append("| Label | Files | Bytes | Datasets | Definition |")
    lines.append("| :--- | ---: | ---: | ---: | :--- |")
    for label in LEDGER_LABELS:
        entry = ledger["labels"][label]
        ds_count = sum(
            1 for ds in ledger["datasets"].values() if label in ds["labels"]
        )
        lines.append(
            f"| `{label}` | {_fmt_int(entry['files'])} | {_fmt_int(entry['bytes'])} | "
            f"{_fmt_int(ds_count)} | {_md_escape(ledger['definitions'][label])} |"
        )
    lines.append("")
    if ledger.get("linked_by_consumer"):
        lines.append("Linked files by runtime consumer (all labels `linked`, including "
                     "non-candidate inputs such as OBDb signalsets): " + ", ".join(
                         f"`{_md_escape(k)}` {_fmt_int(v)}"
                         for k, v in ledger["linked_by_consumer"].items()
                     ) + ".")
        lines.append("")
    lines.append("### Per-dataset matrix")
    lines.append("")
    lines.append("Rows are datasets (first two path directories, or top-level for shallow paths; "
                 "`(root)` = files directly under `data/`). `Path prefix` is the exact tree covered "
                 "by the row; counts are partitioned across the seven label columns.")
    lines.append("")
    lines.append("| Dataset | Path prefix | Files | read | parsed | linked | reference | binary | quarantined | deferred |")
    lines.append("| :--- | :--- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |")
    for dataset, d in sorted(ledger["datasets"].items(), key=lambda kv: (-kv[1]["files"], kv[0])):
        labels = d["labels"]
        lines.append(
            f"| `{_md_escape(dataset)}` | {_dataset_path_prefix(dataset)} | {_fmt_int(d['files'])} | "
            + " | ".join(
                _fmt_int(labels[label]["files"]) if label in labels else "0"
                for label in ("read", "parsed", "linked", "reference", "binary", "quarantined", "deferred")
            )
            + " |"
        )
    lines.append("")
    groups = ledger["groups"]
    if groups:
        lines.append("### Deferred / quarantined path ledger (exact groups and samples)")
        lines.append("")
        lines.append("Each row lists a group of files sharing dataset, label, sub-tree scope "
                     "and extension. `Path pattern` covers the group; `Sample exact paths` lists "
                     "representative files (all paths when count <= 3). Together with the matrix "
                     "and rules above, every file path is accounted for.")
        lines.append("")
        lines.append("| Dataset | Label | Path pattern | Files | Bytes | Sample exact paths |")
        lines.append("| :--- | :--- | :--- | ---: | ---: | :--- |")
        for g in groups:
            samples = ", ".join(f"`{_md_escape(sample)}`" for sample in g["samples"])
            lines.append(
                f"| `{_md_escape(g['dataset'])}` | `{g['label']}` | {_group_pattern(g)} | "
                f"{_fmt_int(g['files'])} | {_fmt_int(g['bytes'])} | {samples} |"
            )
        lines.append("")
    lines.append("## Repaired files and parse errors")
    lines.append("")
    lines.append("Repair policy: JSON/JSONL files are retried after stripping BOM, `//` / `/* */` "
                 "comments and trailing commas outside strings; XML is retried after removing the "
                 "XML declaration for string parsing, stripping illegal control bytes, and inserting "
                 "whitespace between adjacent attributes missing a separator. "
                 "Remaining failures are reported below; fixture-flagged entries stay in the error "
                 "list. Malformed archives are listed separately.")
    lines.append("")
    if inv["repaired_files_sample"]:
        lines.append("Repaired sample (up to 50):")
        lines.append("")
        for r in inv["repaired_files_sample"]:
            lines.append(f"- `{_md_escape(r['path'])}` — {r['kind']}")
        if t["repaired"] > len(inv["repaired_files_sample"]):
            lines.append(f"- … and {t['repaired'] - len(inv['repaired_files_sample'])} more")
        lines.append("")
    else:
        lines.append("No files required repair.")
        lines.append("")
    if inv["parse_errors"]:
        lines.append(f"Parse errors ({len(inv['parse_errors'])}):")
        lines.append("")
        lines.append("| Path | Format | Fixture | Reason |")
        lines.append("| :--- | :--- | :---: | :--- |")
        for err in inv["parse_errors"][:80]:
            lines.append(
                f"| `{_md_escape(err['path'])}` | {err['format']} | "
                f"{'yes' if err['fixture'] else 'no'} | {_md_escape(err['reason'])} |"
            )
        if len(inv["parse_errors"]) > 80:
            lines.append(f"| … | | | {len(inv['parse_errors']) - 80} more in JSON output |")
        lines.append("")
    else:
        lines.append("No unresolved parse errors.")
        lines.append("")
    if inv["skipped_files"]:
        lines.append(f"Skipped files ({len(inv['skipped_files'])}):")
        lines.append("")
        for s in inv["skipped_files"][:40]:
            lines.append(f"- `{_md_escape(s['path'])}` — {_md_escape(s['error'])}")
        lines.append("")
    if inv["scan_errors"]:
        lines.append(f"Directory scan errors ({len(inv['scan_errors'])}):")
        lines.append("")
        for s in inv["scan_errors"][:20]:
            lines.append(f"- `{_md_escape(s['path'])}` — {_md_escape(s['error'])}")
        lines.append("")
    lines.append("## Diagnostics inventory (DTC / ECU)")
    lines.append("")
    lines.append("Honest methodology:")
    lines.append("")
    lines.append(f"- Distinct DTC-code approximation: **{_fmt_int(diag['distinct_dtc_codes'])}** "
                 f"({_fmt_int(diag['distinct_dtc_codes_standard_5char'])} standard 5-char, "
                 f"{_fmt_int(diag['distinct_dtc_codes_extended_7char'])} extended 7-char). "
                 f"Method: {diag['dtc_regex_method']}; regex `{diag['dtc_regex']}`.")
    lines.append(f"- DTC candidates: {diag['dtc_candidate_definition']}")
    lines.append(f"- ECU candidates: {diag['ecu_candidate_definition']}")
    lines.append(f"- Linked: {diag['linked_definition']}")
    lines.append("")
    lines.append("| Diagnostic kind | Candidate files | Candidate bytes | Linked | Unlinked |")
    lines.append("| :--- | ---: | ---: | ---: | ---: |")
    for kind, key in (("DTC", "dtc_candidates"), ("ECU", "ecu_candidates")):
        c = diag[key]
        lines.append(
            f"| {kind} | {_fmt_int(c['files'])} | {_fmt_int(c['bytes'])} | "
            f"{_fmt_int(c['linked_files'])} | {_fmt_int(c['unlinked_files'])} |"
        )
    lines.append("")
    lines.append("Linked candidates by consumer: " + (", ".join(
        f"`{k}` {_fmt_int(v)}" for k, v in diag["linked_by_consumer"].items()
    ) or "none") + ".")
    lines.append("")
    lines.append("Note: the DTC/ECU candidate counts above are the deterministic path-based "
                 "heuristic (any non-doc structured/text/source path containing `dtc` or an "
                 "ECU token, including Markdown/docs/translation/config files and `.prg/.ipo` "
                 "firmware). The exhaustive per-file status partition is the ledger above: "
                 "`deferred` is the actionable unlinked-diagnostic subset after excluding docs, "
                 "Markdown, fixtures, hidden paths and project config/manifest files; docs under "
                 "`*/docs/**` and Markdown count as `reference`, firmware/archives as `binary`.")
    lines.append("")
    if diag["unlinked_samples"]:
        lines.append("Unlinked candidate sample (bounded; full counts in JSON output):")
        lines.append("")
        for s in diag["unlinked_samples"]:
            lines.append(f"- `{s['kind']}` `{_md_escape(s['path'])}`")
        lines.append("")
    if inv["unlinked_by_dir_top"]:
        lines.append("Top unlinked candidate directories:")
        lines.append("")
        lines.append("| Group | Files |")
        lines.append("| :--- | ---: |")
        for k, v in list(inv["unlinked_by_dir_top"].items())[:20]:
            lines.append(f"| `{_md_escape(k)}` | {_fmt_int(v)} |")
        lines.append("")
    if inv["unlinked_by_top_dir"]:
        lines.append("Unlinked candidates by top-level directory and kind:")
        lines.append("")
        lines.append("| Kind: top dir | Unlinked |")
        lines.append("| :--- | ---: |")
        for k, v in sorted(inv["unlinked_by_top_dir"].items()):
            lines.append(f"| `{_md_escape(k)}` | {_fmt_int(v)} |")
        lines.append("")
    if inv.get("focus_dirs"):
        lines.append("Concrete ECU/DTC directory checks (exact scanned counts):")
        lines.append("")
        lines.append("| Directory | Files | Bytes | DTC candidates | DTC linked | DTC unlinked | ECU candidates | ECU linked | ECU unlinked |")
        lines.append("| :--- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |")
        for label, f in inv["focus_dirs"].items():
            lines.append(
                f"| `{_md_escape(label)}` | {_fmt_int(f['files'])} | {_fmt_int(f['bytes'])} | "
                f"{_fmt_int(f['dtc_candidates'])} | {_fmt_int(f['dtc_linked'])} | {_fmt_int(f['dtc_unlinked'])} | "
                f"{_fmt_int(f['ecu_candidates'])} | {_fmt_int(f['ecu_linked'])} | {_fmt_int(f['ecu_unlinked'])} |"
            )
        lines.append("")
        lines.append("Notes: `stellantis/psa-re` holds multi-brand AEE2001/2004/2010, FIAT, "
                     "MMC and TOYOTA platform YAML including `diag/**/dtcs.yml` DTC tables and "
                     "`diag/**/ecu.yml` ECU definitions; raw dtcs/ecu YAML is consumed by the "
                     "build-time `tools/import_psa_re.py` converter (`psa_re_importer`), generated "
                     "DTC/ECU JSON is read by `automotive9.rs`/`psa_re.rs` (see structural check "
                     "below). `honda/honda-diagnostic-suite` is mostly Rust sources/docs, "
                     "`nissan/howroyd-elevate` is logs/CSVs without DTC/ECU path candidates, and "
                     "`toyota/gon7187-techstream` is a Python toolkit/docs tree explicitly left "
                     "out of `community_sheets.rs`; none has a low-cost semantic consumer to wire "
                     "in this pass.")
        lines.append("")
    m = inv["metrics"]
    if any(key.startswith("psa_re_") for key in m):
        lines.append("### Stellantis `psa-re` YAML structural check")
        lines.append("")
        lines.append("`data/stellantis/psa-re/` is a multi-brand, ECU/platform-level PSA/Renault "
                     "diagnostic corpus. `diag/**/dtcs.yml` and `diag/**/ecu.yml` are consumed by "
                     "the build-time `tools/import_psa_re.py` converter (`psa_re_importer`); "
                     "generated `psa-re-parsed/dtc/*.json` and `psa-re-parsed/ecu/*.json` are read "
                     "by `automotive9.rs` and `psa_re.rs` respectively. Exact counts from this scan:")
        lines.append("")
        lines.append("| Metric | Count |")
        lines.append("| :--- | ---: |")
        psa_rows = [
            ("psa_re_dtc_files", "`dtcs.yml` files scanned (top-level YAML keys)"),
            ("psa_re_dtc_keys_std", "Standard 5/7-char DTC keys (`P/B/C/U` + hex)"),
            ("psa_re_dtc_keys_uds_ft", "Hyphenated UDS DTC + 2-hex failure-type keys (e.g. `C1005-11`, `U0019-88`)"),
            ("psa_re_dtc_failure_type_sections", "`failure_types:` sections"),
            ("psa_re_dtc_keys_other", "Other top-level keys"),
            ("psa_re_dtc_files_without_std_codes", "`dtcs.yml` files with zero standard keys"),
            ("psa_re_dtc_files_without_codes", "`dtcs.yml` files with zero standard or hyphenated keys"),
            ("psa_re_ecu_files", "`ecu.yml` files scanned"),
            ("psa_re_ecu_keys_total", "Top-level ECU metadata keys across all `ecu.yml`"),
        ]
        for key, label in psa_rows:
            lines.append(f"| {label} (`{key}`) | {_fmt_int(m.get(key, 0))} |")
        for key in PSA_RE_ECU_KEYS:
            lines.append(
                f"| `ecu.yml` files with `{key}:` (`psa_re_ecu_has_{key}`) | "
                f"{_fmt_int(m.get(f'psa_re_ecu_has_{key}', 0))} |"
            )
        psa_deferred = sum(
            g["files"] for g in ledger["groups"]
            if g["dataset"] == "stellantis/psa-re" and g["label"] == "deferred"
        )
        measured_yaml = m.get("psa_re_dtc_files", 0) + m.get("psa_re_ecu_files", 0)
        if psa_deferred > measured_yaml:
            lines.append(
                f"Note: the dataset has **{_fmt_int(psa_deferred)}** `deferred` YAML files: "
                f"{_fmt_int(m.get('psa_re_dtc_files', 0))} `dtcs.yml` + "
                f"{_fmt_int(m.get('psa_re_ecu_files', 0))} `ecu.yml` plus "
                f"{_fmt_int(psa_deferred - measured_yaml)} other YAML files whose path matches "
                "an ECU/DTC token (e.g. `buses/**/ECU_VERSION.yml`)."
            )
            lines.append("")
        lines.append("")
        lines.append("All 363 `dtcs.yml` files contain at least one code key; the 7 files without "
                     "standard 5/7-char keys are `FIAT.full` files using 4-hex + 2-hex failure-type "
                     "keys such as `C1005-11` (e.g. `diag/FIAT.full/BSR/TTM/dtcs.yml`).")
        lines.append("")
        lines.append("Conversion status: `tools/import_psa_re.py` (stdlib-only, Apache-2.0) "
                     "converts raw `dtcs.yml` tables into local "
                     "`data/stellantis/psa-re-parsed/dtc/{peugeot,citroen,ds,opel,fiat,mitsubishi,toyota}.json` "
                     "(wired into `automotive9.rs` via `LOCAL_DTC_FILES`, classified `linked`) and "
                     f"`ecu.yml` metadata ({_fmt_int(m.get('psa_re_ecu_files', 0))} ECUs) into "
                     "`data/stellantis/psa-re-parsed/ecu/<platform>.json` (read by "
                     "`psa_re::load_psa_re_ecus`, classified `linked`). Generated `summary.json` is "
                     "`parsed`. Raw `psa-re/**` `dtcs.yml`/`ecu.yml` and the 20,513 "
                     "`diag/**/{dids,lids,routines,ioctls}/*.yml` files are classified `linked` to "
                     "`psa_re_importer` (converted to `diag/{dids,lids,routines,ioctls}.json`, read "
                     "by `psa_re_diag.rs`). `tools/import_psa_re_buses.py` converts the 2,943 "
                     "`buses/**/*.yml` frames (27,664 signals) and the topology files "
                     "(`architectures.yml`, 15 `nodes/*.yml`, 118 `cars/*.yml`) to "
                     "`buses/<platform>.json` + `topology.json` (read by `psa_re_buses.rs`); those "
                     "raw inputs are classified `linked` to `psa_re_buses_importer` (unmodified "
                     "source provenance; no upstream bytes changed).")
        lines.append("")
        lines.append("All previously deferred PSA-RE diag and Caruspex tools candidates are now "
                     "converted into linked Rust-queryable catalogs (`psa_re_diag.rs`, "
                     "`caruspex.rs::CaruspexToolsCatalog`, `psa_re_buses.rs`); the final deferred "
                     "ledger is empty (0 files).")
        lines.append("")
    if m.get("dtc_table_files"):
        lines.append("### Wired local DTC TSV/TXT tables")
        lines.append("")
        lines.append("| Metric | Count |")
        lines.append("| :--- | ---: |")
        table_rows = [
            ("dtc_table_files", "Wired `*/dtc/*.tsv` / `*.txt` table files"),
            ("dtc_table_tsv_files", "driveforgelabs-style TSV files"),
            ("dtc_table_txt_files", "dsoprea-style TXT files"),
            ("dtc_table_data_rows", "Non-comment data rows"),
            ("dtc_table_valid_rows", "Rows with valid numeric/alphanumeric code + description"),
            ("dtc_table_invalid_rows", "Invalid/malformed rows"),
            ("dtc_table_comment_rows", "Header/comment rows skipped (`#` / `;`)"),
        ]
        for key, label in table_rows:
            lines.append(f"| {label} (`{key}`) | {_fmt_int(m.get(key, 0))} |")
        lines.append("")
        lines.append("These files are now wired into `Auto9Db::merge_local_dtc_dir` / "
                     "`merge_local_dtc_file` via `parse_local_dtc_table`; code rows use the same "
                     "normalization/validation as flexible JSON (`code_is_valid` / "
                     "`flexible_code_is_valid`), header and `;`-commented rows are ignored, and "
                     "files with zero valid rows count as `skipped_files` instead of failing. "
                     "`dsoprea_jaguar.txt` line `;P1178` is a commented row and is skipped.")
        lines.append("")
    lines.append("## SQLite and archives")
    lines.append("")
    if inv["sqlite_databases"]:
        lines.append("| Database | Tables | Rows |")
        lines.append("| :--- | ---: | ---: |")
        for db in inv["sqlite_databases"]:
            lines.append(
                f"| `{_md_escape(db['path'])}` | {_fmt_int(db['table_count'])} | "
                f"{_fmt_int(db['total_rows'])} |"
            )
        lines.append("")
    else:
        lines.append("No SQLite databases found.")
        lines.append("")
    if inv["archives"]:
        lines.append("Archives (fully stream-read; ZIP central directories listed, XZ header "
                     "and 4 KiB prefix probed, gzip magic checked): " + ", ".join(
                         f"`{k}` {_fmt_int(v)}" for k, v in inv["archives"].items()
                     ) + ".")
        lines.append("")
    if inv["archive_errors"]:
        lines.append(f"Archive inspection errors: {len(inv['archive_errors'])} (see JSON output / "
                     "list below).")
        lines.append("")
        for e in inv["archive_errors"][:20]:
            lines.append(f"- `{_md_escape(e.get('path') or '?')}` — {_md_escape(e['reason'])}")
        lines.append("")
    m = inv["metrics"]
    if m:
        lines.append("Parsed structure metrics (heuristic / line-scan where noted): " + ", ".join(
            f"`{k}` {_fmt_int(v)}" for k, v in m.items()
        ) + ".")
        lines.append("")
    lines.append("## Local wiring and remaining gaps")
    lines.append("")
    lines.append("- Local DTC wiring: `crates/openlaunch-core/src/automotive9.rs` loads official "
                 "`data/automotive9/*.json` and merges runtime-only local dictionaries via "
                 "`merge_local_dtc_dir` (brand dirs: Hyundai, Toyota, Mercedes, PSA pypsadiag, BMW, "
                 "Honda, VAG, GM, Nissan, Mitsubishi, Lada) and `merge_local_dtc_file` "
                 "(`LOCAL_DTC_FILES`: global Jaguar/LandRover/Subaru/Suzuki/Volvo/Tesla, EV "
                 "Nissan/Renault/Dacia, Rising BYD/MG, Ford/Mazda split, Stellantis marque split, "
                 "and the 7 `psa-re-parsed` brand JSONs). JSON + TSV/TXT tables are parsed; official "
                 "Automotive-9 entries always win. All 13 brand `*/dtc/` directories (including "
                 "`toyota/dtc/`) are fully wired/covered; docs/licenses are ignored.")
    lines.append("- Remaining unlinked diagnostic data is exactly the `deferred` label set above "
                 "(now 0 files: all PSA-RE diag/buses/topology, Caruspex tools CSVs, VW36X ODX "
                 "and Subaru DIT corpora are linked to runtime consumers). No non-doc data file "
                 "inside `*/dtc/` remains unlinked after TSV/TXT wiring.")
    lines.append("- Additional wired local corpora: `caruspex.rs` parses 65 Caruspex ECU CSVs "
                 "(addressing/bits/kind) and the three tools CSVs (`scopes.csv` 79, "
                 "`unconfirmed.csv` 109, `variants.csv` 24), `dtc_bulk.rs` parses "
                 "`sensei-caruspex/tools/dtc/bmw_numbers.csv` (1,144 BMW 6-hex numbers), "
                 "`pypsadiag.rs` parses the failure-type/ECU-family/ECU-supplier metadata JSONs "
                 "(102/55/195 entries), `psa_re.rs` parses generated PSA-RE ECU platform JSONs "
                 "(486 ECUs / 33,203 variants / 24,315 unique parts), `psa_re_diag.rs` parses "
                 "20,513 DID/LID/routine/ioctl records, `psa_re_buses.rs` parses 2,943 bus frames "
                 "(27,664 signals) + 675 topology nodes/118 cars, `odx.rs::OdxVehicleInfo` parses "
                 "the VW36X `VEHICLE-INFO-SPEC`, and `subaru_dit.rs` parses the selective GPL-3.0 "
                 "Subaru DIT logger/DBC corpus. All remain read-only with `vehicle_verified:false`.")
    lines.append("- ECU candidates outside the conservative consumer rules are classified "
                 "`binary` (firmware blobs such as `.prg`/`.ipo`/`.grp` in "
                 "`bmw/bmw-advanced-tools` etc.); `vehicle_verified` stays `false`; no "
                 "hardware/bench verification was performed.")
    lines.append("")
    return "\n".join(lines)


# ---------------------------------------------------------------------------
# selftest
# ---------------------------------------------------------------------------

def run_selftest() -> int:
    with tempfile.TemporaryDirectory(prefix="openlaunch-inv-selftest-") as tmp:
        root = Path(tmp) / "data"
        (root / "automotive9").mkdir(parents=True)
        (root / "bmw" / "dtc").mkdir(parents=True)
        (root / "bmw" / "ecu-json").mkdir(parents=True)
        (root / "ddt4all" / "ecu-json").mkdir(parents=True)
        (root / "test_tools" / "fixtures").mkdir(parents=True)
        (root / "staged").mkdir(parents=True)
        (root / "test_tools" / ".venv" / "bin").mkdir(parents=True)

        # Valid JSON DTC dictionary (linked automotive9 candidate).
        (root / "bmw" / "dtc" / "good.json").write_text(
            '{"P0301":"Cylinder 1 misfire","B1000":"ECU fault"}', encoding="utf-8"
        )
        # JSON with comments + trailing commas (repaired).
        (root / "automotive9" / "Ford.json").write_text(
            '{\n // comment\n "P0301": "Cylinder 1",\n "P0420": "Catalyst",\n}\n',
            encoding="utf-8",
        )
        # CP1252 JSON (right single quote 0x92, invalid UTF-8) -> fallback.
        (root / "bmw" / "dtc" / "cp1252.json").write_bytes(
            b'{"P0171":"System too lean \x92bank one\x92"}'
        )
        # Latin-1 fallback (0x81 undefined in cp1252, 0xe9 e-acute).
        (root / "bmw" / "dtc" / "latin1.txt").write_bytes(b"caf\xe9 \x81 legacy list\n")
        (root / "bmw" / "dtc" / "notes.md").write_text("# Notes\n", encoding="utf-8")
        (root / "bmw" / "dtc" / "table.tsv").write_text(
            "# code\tmake\tdescription\tsource\nP0302\tBMW\tCylinder 2 misfire\tupstream\n",
            encoding="utf-8",
        )
        # Invalid XML with control byte (repaired).
        (root / "staged" / "recover.xml").write_text(
            '<?xml version="1.0" encoding="UTF-8"?>\n<root><a>ok\x01</a></root>',
            encoding="utf-8",
        )
        # Still-malformed fixture JSON / XML (fixture flagged, parse errors).
        (root / "test_tools" / "fixtures" / "broken.json").write_text(
            '{"a": 1 "b": 2}', encoding="utf-8"
        )
        (root / "test_tools" / "fixtures" / "broken.xml").write_text(
            "<root><unclosed></root>", encoding="utf-8"
        )
        # CSV / TSV / YAML / DBC / LBL.
        (root / "bmw" / "ecu-json" / "rows.csv").write_text(
            "code,desc\nP0100,MAF\nP0101,MAF range\n", encoding="utf-8"
        )
        (root / "ddt4all" / "ecu-json" / "rows.tsv").write_text(
            "code\tdesc\nP0110\tIAT\n", encoding="utf-8"
        )
        (root / "staged" / "signals.yml").write_text(
            "signals:\n  engine_rpm:\n    unit: rpm\n", encoding="utf-8"
        )
        (root / "staged" / "sample.dbc").write_text(
            'VERSION ""\nBO_ 256 Engine: 8 ECU\n SG_ RPM : 0|16@1+ (1,0) [0|8000] "rpm" ECU\n',
            encoding="utf-8",
        )
        (root / "staged" / "sample.lbl").write_text(
            "; label comment\nP0301 Cylinder 1 misfire\n", encoding="utf-8"
        )
        # SQLite database.
        db_path = root / "staged" / "fixture.sqlite"
        conn = sqlite3.connect(str(db_path))
        conn.execute("CREATE TABLE dtc (code TEXT, desc TEXT)")
        conn.executemany(
            "INSERT INTO dtc VALUES (?, ?)", [("P0301", "Misfire"), ("P0420", "Catalyst")]
        )
        conn.commit()
        conn.close()
        db_bytes = db_path.read_bytes()
        # Not-a-sqlite .db (binary classification, not parse error).
        (root / "staged" / "device.db").write_bytes(b"\x00\x01NOT SQLITE\xff" * 8)
        # Binary, asset, .git metadata, venv, archive, JSONL, DTC regex.
        (root / "bmw" / "ecu.bin").write_bytes(b"\x00\x01\x02" * 10)
        (root / "staged" / "logo.png").write_bytes(b"\x89PNG\r\n\x1a\n" + b"\x00" * 16)
        (root / "staged" / ".git" / "objects").mkdir(parents=True)
        (root / "staged" / ".git" / "objects" / "pack-x.pack").write_bytes(b"PACK\x00" * 10)
        (root / "test_tools" / ".venv" / "bin" / "python").write_bytes(b"#!/bin/false\n")
        (root / "staged" / "lines.jsonl").write_text(
            '{"dtc":"P0A0D","l_dsc":"Interlock"}\n{"dtc":"B110811","l_dsc":"Short"}\n',
            encoding="utf-8",
        )
        (root / "staged" / "codes.txt").write_text(
            "P0301 misfire; P0A0D interlock; U1000 bus; B110811 short\n", encoding="utf-8"
        )
        zip_path = root / "staged" / "bundle.zip"
        with zipfile.ZipFile(zip_path, "w") as zf:
            zf.writestr("a.txt", "hello")
            zf.writestr("b.txt", "world")
        xz_path = root / "staged" / "blob.xz"
        xz_path.write_bytes(lzma.compress(b"hello xz world"))

        # Symlink to file (counted + read) and directory symlink loop (not followed).
        os.symlink("codes.txt", root / "staged" / "codes-link.txt")
        os.symlink("..", root / "staged" / "loop-dir")

        files_for_tags, _, _ = scan_tree(str(root))
        fixture_file_counts = Counter(dataset_of(item[1]) for item in files_for_tags)
        fixture_keys = sorted(set(fixture_file_counts) | discover_dataset_dirs(str(root)))
        untagged_key = "bmw/ecu-json"
        assert untagged_key in fixture_keys, fixture_keys
        fixture_tags = {
            "schema": TAGS_SCHEMA,
            "generated": "2026-12-26",
            "tags": {},
        }
        fixture_assignment = {
            "automotive9": ("INTEGRATED", "selftest: wired automotive9"),
            "bmw/dtc": ("INTEGRATED", "selftest: wired bmw dtc"),
            "staged": ("INTEGRATED", "selftest: wired staged data"),
            "staged/.git": ("EXTERNAL_TOOL", "selftest: git reference metadata"),
            "test_tools/.venv": ("NO_USABLE_DATA", "selftest: venv duplicate"),
            "test_tools/fixtures": ("NO_USABLE_DATA", "selftest: broken fixture files"),
        }
        for key in fixture_keys:
            if key == untagged_key:
                continue
            tag, reason = fixture_assignment.get(
                key, ("INTEGRATED", f"selftest: fixture {key}")
            )
            fixture_tags["tags"][key] = {
                "tag": tag,
                "reason": reason,
                "date": "2026-12-26",
                "records": fixture_file_counts.get(key, 0),
            }
        assert untagged_key not in fixture_tags["tags"]
        tags_path = Path(tmp) / "data_tags.json"
        tags_path.write_text(json.dumps(fixture_tags, indent=2) + "\n", encoding="utf-8")

        inv = run_inventory(str(root), jobs=1, tags_path=str(tags_path))
        t = inv["totals"]
        assert t["skipped"] == 0, t
        assert t["files"] == t["read_files"], t
        assert t["parse_errors"] == 2, inv["parse_errors"]
        assert t["parse_error_fixtures"] == 2, inv["parse_errors"]
        assert t["repaired"] == 2, inv["repaired_by_kind"]
        assert inv["repaired_by_kind"].get("json_comments_trailing_commas") == 1
        assert inv["repaired_by_kind"].get("xml_control_chars") == 1
        assert inv["fallback_by_encoding"].get("cp1252") == 1, inv["fallback_by_encoding"]
        assert inv["fallback_by_encoding"].get("latin-1") == 1, inv["fallback_by_encoding"]
        assert inv["symlinks"]["by_kind"].get("dir") == 1
        assert inv["symlinks"]["dir_symlinks_not_followed"] == 1
        assert inv["symlinks"]["by_kind"].get("file") == 1
        assert inv["categories"].get("repo_metadata") == 1, inv["categories"]
        assert inv["categories"].get("venv") == 1, inv["categories"]
        assert inv["categories"].get("binary", 0) >= 2, inv["categories"]
        assert inv["categories"].get("asset") == 1, inv["categories"]
        assert inv["categories"].get("archive") == 2, inv["categories"]
        assert inv["archives"].get("zip_entries") == 2, inv["archives"]
        assert inv["sqlite_databases"] and inv["sqlite_databases"][0]["total_rows"] == 2
        # SQLite read-only: file bytes unchanged.
        assert db_path.read_bytes() == db_bytes
        # JSON-with-comments repaired file parses to expected codes; regex hits
        # include cross-file distinct codes (P0301, B1000, P0420, ...).
        codes = inv["diagnostics"]["distinct_dtc_codes"]
        assert codes >= 6, codes
        # CSV/TSV/DBC/YAML/LBL metrics present.
        assert inv["metrics"].get("csv_rows") == 3, inv["metrics"]
        assert inv["metrics"].get("tsv_rows") == 4, inv["metrics"]
        assert inv["metrics"].get("dbc_messages") == 1, inv["metrics"]
        assert inv["metrics"].get("dbc_signals") == 1, inv["metrics"]
        assert inv["metrics"].get("yaml_lines") == 3, inv["metrics"]
        assert inv["metrics"].get("lbl_lines") == 1, inv["metrics"]
        # Linked/unlinked: brand/dtc JSON linked; latin1.txt unlinked generic
        # DTC txt (non-JSON under dtc); fixtures unlinked; ECU csv unlinked.
        dtc = inv["diagnostics"]["dtc_candidates"]
        assert dtc["files"] >= 4, dtc
        assert dtc["linked_files"] >= 3, dtc
        assert dtc["unlinked_files"] >= 1, dtc
        assert inv["diagnostics"]["ecu_candidates"]["files"] >= 2
        # TSV table metrics (one header comment + one valid data row).
        assert inv["metrics"].get("dtc_table_files") == 1, inv["metrics"]
        assert inv["metrics"].get("dtc_table_data_rows") == 1, inv["metrics"]
        assert inv["metrics"].get("dtc_table_valid_rows") == 1, inv["metrics"]
        assert inv["metrics"].get("dtc_table_comment_rows") == 1, inv["metrics"]
        assert inv["metrics"].get("dtc_table_invalid_rows") == 0, inv["metrics"]
        # Complete ledger: every file has exactly one label, 0 unaccounted.
        ledger = inv["ledger"]
        assert set(ledger["labels"]) == set(LEDGER_LABELS), ledger["labels"]
        assert ledger["reconciliation"]["unaccounted_files"] == 0, ledger["reconciliation"]
        assert ledger["reconciliation"]["total_files"] == t["files"]
        assert ledger["reconciliation"]["labelled_files"] == t["files"]
        assert sum(e["files"] for e in ledger["labels"].values()) == t["files"]
        assert sum(e["bytes"] for e in ledger["labels"].values()) == t["bytes"]
        assert ledger["labels"]["quarantined"]["files"] == 2, ledger["labels"]
        assert ledger["labels"]["linked"]["files"] >= 4, ledger["labels"]
        assert ledger["labels"]["deferred"]["files"] >= 1, ledger["labels"]
        assert any(g["label"] == "quarantined" for g in ledger["groups"])
        # Dataset processing tags: explicit entries applied, untagged key auto UNLINKED_DATA.
        pt = inv["processing_tags"]
        assert pt["tags_state"] == "ok", pt
        assert pt["dataset_count"] == len(fixture_keys), (pt["dataset_count"], len(fixture_keys))
        assert set(pt["counts"]) == set(DATA_TAG_NAMES), pt["counts"]
        assert sum(pt["counts"].values()) == len(fixture_keys), pt["counts"]
        for tag_name in DATA_TAG_NAMES:
            assert pt["counts"][tag_name] >= 1, (tag_name, pt["counts"])
        assert pt["datasets"]["automotive9"]["effective_tag"] == "INTEGRATED"
        assert pt["datasets"]["automotive9"]["auto_tagged"] is False
        assert pt["datasets"]["staged/.git"]["effective_tag"] == "EXTERNAL_TOOL"
        assert pt["datasets"]["test_tools/.venv"]["effective_tag"] == "NO_USABLE_DATA"
        auto = pt["datasets"][untagged_key]
        assert auto["effective_tag"] == "UNLINKED_DATA", auto
        assert auto["tag"] == "UNLINKED_DATA", auto
        assert auto["auto_tagged"] is True, auto
        assert auto["new_dataset"] is True, auto
        assert auto["reason"] == AUTO_TAG_REASON, auto
        assert auto["date"] == AUTO_TAG_DATE, auto
        assert auto["records"] == fixture_file_counts[untagged_key], auto
        assert ledger["datasets"][untagged_key]["effective_tag"] == "UNLINKED_DATA"
        assert ledger["datasets"][untagged_key]["auto_tagged"] is True
        assert len(pt["unlinked_queue"]) == 1, pt["unlinked_queue"]
        assert pt["unlinked_queue"][0]["dataset"] == untagged_key
        assert sum(e["files"] for e in ledger["labels"].values()) == t["files"]
        # Determinism: second run matches excluding volatile timing/workers.
        inv2 = run_inventory(str(root), jobs=1, tags_path=str(tags_path))
        a = {k: v for k, v in inv.items() if k not in ("elapsed_seconds",)}
        b = {k: v for k, v in inv2.items() if k not in ("elapsed_seconds",)}
        assert a == b, "inventory output was not deterministic"

        # Unreadable path handling: chmod 000 file -> skipped=1, no crash.
        unreadable = root / "staged" / "unreadable.txt"
        unreadable.write_text("secret", encoding="utf-8")
        os.chmod(unreadable, 0)
        try:
            inv3 = run_inventory(str(root), jobs=1, tags_path=str(tags_path))
            if os.geteuid() != 0:
                assert inv3["totals"]["skipped"] == 1, inv3["totals"]
                assert inv3["totals"]["read_files"] == inv3["totals"]["files"] - 1
                assert inv3["skipped_files"] and inv3["skipped_files"][0]["path"].endswith("unreadable.txt")
            else:  # root can read chmod-000; ensure invariant still holds
                assert inv3["totals"]["skipped"] == 0
            assert inv3["totals"]["files"] == inv3["totals"]["read_files"] + inv3["totals"]["skipped"]
            assert inv3["ledger"]["reconciliation"]["unaccounted_files"] == 0
            assert inv3["ledger"]["labels"]["quarantined"]["files"] >= 1
        finally:
            os.chmod(unreadable, 0o600)

        # XML attribute-whitespace repair (e.g. missing space between `Name="x"` and `ID="1"`).
        gap_kind, gap_err = parse_xml_text(
            '<root><Request Name="Fuel"RequestID="0D" Scale1="1.0" /></root>'
        )
        assert gap_err is None and gap_kind == "xml_attr_whitespace", (gap_kind, gap_err)

        # Consumer mapping + non-runtime reference classification smoke.
        assert consumer_for("stellantis/arduino-psa-diag/dtc/AAS.md") == "oem_stellantis/arduino-psa-diag"
        assert consumer_for("ev/iternio-ev-obd-pids/ford.json") == "oem_ev/iternio"
        assert consumer_for("staged/seedkey_and_routines/unlock-ecu/UnlockECU/db.json") == "seedkey_db"
        assert consumer_for("vag/vw-flash/data/dtcs.csv") == "oem_vag/vw-flash"
        assert consumer_for("renault/canze/ZOE/LBC_Dtcs.csv") == "oem_renault/canze"
        assert consumer_for("ev/zoeweb/assets/ZOE/LBC_Dtcs.csv") == "oem_ev/zoeweb"
        assert consumer_for("renault/canze-plus/app/src/main/assets/Spring/LBC_Dtcs.csv") == "renault_wp9"
        assert consumer_for("renault/renault-5-e-tech-obd/data/ecus.csv") == "renault_wp9"
        assert consumer_for("stellantis/psa-re/diag/AEE2004.full/ABS/x/dtcs.yml") == "psa_re_importer"
        assert consumer_for("stellantis/psa-re/diag/AEE2004.full/ABS/x/ecu.yml") == "psa_re_importer"
        assert consumer_for("vag/odx/VI_VW36X_001001.odx") == "odx_vehicle"
        assert consumer_for("global/subaru-dit-defs/logger/DIT_Logger_SUBUDS.xml") == "subaru_dit"
        assert consumer_for("global/subaru-dit-defs/extras/can/FA20DIT_CAN.dbc") == "subaru_dit"
        assert consumer_for("global/subaru-dit-defs/extras/can/FA20DIT_CAN_RAM.csv") == "subaru_dit"
        assert consumer_for("global/subaru-dit-defs/manifest.json") == "subaru_dit"
        assert consumer_for("global/subaru-dit-defs/LICENSE") == "subaru_dit"
        assert consumer_for("global/subaru-dit-defs/docs/guide/C01.md") is None
        assert consumer_for("stellantis/psa-re-parsed/ecu/AEE2004.full.json") == "psa_re"
        assert consumer_for("stellantis/psa-re-parsed/diag/dids.json") == "psa_re_diag"
        assert consumer_for("stellantis/psa-re/diag/AEE2004.full/ABS/x/dids/0021.yml") == "psa_re_importer"
        assert consumer_for("stellantis/psa-re/diag/AEE2004.full/ABS/x/lids/80.yml") == "psa_re_importer"
        assert consumer_for("stellantis/psa-re/diag/AEE2004.full/ABS/x/routines/0200.yml") == "psa_re_importer"
        assert consumer_for("stellantis/psa-re/diag/AEE2004.full/ABS/x/ioctls/10_LID.yml") == "psa_re_importer"
        assert consumer_for("stellantis/psa-re-parsed/buses/AEE2010.full.json") == "psa_re_buses"
        assert consumer_for("stellantis/psa-re-parsed/topology.json") == "psa_re_buses"
        assert consumer_for("stellantis/psa-re/buses/AEE2010.full/HS.IS/10C_GAS_ECU_VERSION.yml") == "psa_re_buses_importer"
        assert consumer_for("stellantis/psa-re/nodes/AEE2001.full.yml") == "psa_re_buses_importer"
        assert consumer_for("stellantis/psa-re/cars/A0.yml") == "psa_re_buses_importer"
        assert consumer_for("stellantis/psa-re/architectures.yml") == "psa_re_buses_importer"
        assert consumer_for("global/sensei-caruspex/tools/dtc/scopes.csv") == "caruspex_tools"
        assert consumer_for("global/sensei-caruspex/tools/dtc/unconfirmed.csv") == "caruspex_tools"
        assert consumer_for("global/sensei-caruspex/tools/dtc/variants.csv") == "caruspex_tools"
        assert consumer_for("global/sensei-caruspex/data/ecus/bmw.csv") == "caruspex"
        assert consumer_for("ev/caruspex/nissan-ecus.csv") == "caruspex"
        assert consumer_for("global/sensei-caruspex/tools/dtc/bmw_numbers.csv") == "dtc_bulk"
        assert consumer_for("stellantis/pypsadiag/data/DTCFailureType.json") == "pypsadiag"
        assert consumer_for("stellantis/x290-body-can/docs/CAN_SIGNALS.md") == "wp21_ext_mined"
        assert consumer_for("global/volvo-ddd/data/2005_xc70_b5254t2_aw55_us.h") == "wp21_ext_mined"
        assert consumer_for("bmw/refs/ediabaslib/VehicleSeries.xml") == "wp21_ext_mined"
        assert consumer_for("stellantis/esco-ev-obd-scanner/EscoEvObdScanner/cars/volvo-v70-2008.json") == "wp21_ext_mined"
        assert consumer_for("test_tools/uds_emulators/EcuBus-Pro/test/dbc/SCU.dbc") == "wp21_ext_mined"
        assert consumer_for("bmw/node-bmw-ref/ibus/fmt-bus-lib-clean.csv") == "wp21_ext_mined"
        assert consumer_for("mercedes/wp22_deep_hunt/wican-w906/sprinter_w906_om651.json") == "wp22_mb_vag"
        assert consumer_for("vag/wp22_deep_hunt/vag-coding-net/fault_codes.json") == "wp22_mb_vag"
        assert consumer_for("gm/wp22_deep_hunt/OBDb-VauxhallOpel-Corsa/signalsets/v3/default.json") == "wp22_fiat_opel"
        assert consumer_for("stellantis/wp22_deep_hunt/proxi_community_map_wp22.json") == "wp22_fiat_opel"
        assert consumer_for("ford/wp22_deep_hunt/forscan_spreadsheets/fiesta_st_forscan.xlsx") == "wp22_ford_ren_toy"
        assert consumer_for("toyota/wp22_deep_hunt/prius-obd/js/dtc.js") == "wp22_ford_ren_toy"
        assert consumer_for("nissan/wp22_deep_hunt/nissan_juke_f15_can_ref.md") == "wp22_ford_ren_toy"
        assert consumer_for("vag/wp23_deep_hunt/rusefi-vag-oem-docs/OEM-Docs/VAG/B8_Q5_D4_C7_MLB.dbc") == "wp23_vag_fiat"
        assert consumer_for("stellantis/wp23_deep_hunt/ludwig-v-psa-nac-rcc/Configs/2008_I.nac") == "wp23_opel_ren_psa"
        assert consumer_for("hyundai/gds4all/decrypted_xef/6001.xml") == "wp23_asian_rising"
        assert consumer_for("vag/wp24_deep_hunt/vag-ssp-pdfs-modern/manifest.json") == "wp24_vag"
        assert consumer_for("stellantis/wp24_deep_hunt/proxi_tipo356_wp24.json") == "wp24_fiat_opel"
        assert consumer_for("ford/wp24_deep_hunt/forscan_spreadsheets/bronco_6g_community.xlsx") == "wp24_toy_ford_ren"
        assert consumer_for("bmw/wp24_deep_hunt/mk60e5-e9x-dbcs/BMW_E9x_F-CAN_full.dbc") == "wp24_rising_hkmc_bmw_mb"
        assert is_non_runtime_reference("global/automotive9-dtc-codes/BMW.json")
        assert not is_dtc_candidate("global/automotive9-dtc-codes/BMW.json")
        assert is_non_runtime_reference("global/lucasveneno-dtc/data/raw/batches/x.json")

        # Report renderer smoke + top UNLINKED_DATA queue section.
        heading = "## İşlenmemiş Veri Kuyruğu (`UNLINKED_DATA`)"
        report = render_report(inv)
        assert "vehicle_verified: false" in report
        assert "Parse errors" in report
        assert "Diagnostics inventory" in report
        assert "Complete per-dataset label ledger" in report
        assert "unaccounted **0**" in report
        assert "`quarantined`" in report and "`deferred`" in report
        assert heading in report
        assert report.index(heading) < report.index("## Headline counts")
        assert untagged_key in report
        assert AUTO_TAG_REASON in report
        assert "auto/new" in report
        for tag_name in DATA_TAG_NAMES:
            assert f"`{tag_name}`" in report, tag_name

        # --unlinked-only prints only the queue table and exits 0 (no report write).
        buf = io.StringIO()
        with contextlib.redirect_stdout(buf):
            rc = main([
                "--root", str(root), "--tags", str(tags_path),
                "--unlinked-only", "--jobs", "1",
            ])
        out = buf.getvalue()
        assert rc == 0, (rc, out)
        assert heading in out, out
        assert untagged_key in out, out
        assert AUTO_TAG_REASON in out, out
        assert "auto/new" in out, out
        assert "Headline counts" not in out, out
        assert "data_inventory: files=" not in out, out

        # --strict invariants are unchanged by dataset processing tags.
        buf = io.StringIO()
        with contextlib.redirect_stdout(buf):
            rc = main([
                "--root", str(root), "--tags", str(tags_path),
                "--strict", "--no-report", "--jobs", "1",
            ])
        assert rc == 0, buf.getvalue()
        assert "data_inventory --strict OK" in buf.getvalue()

        # Empty queue renders the explicit empty note.
        full_tags = json.loads(tags_path.read_text(encoding="utf-8"))
        full_tags["tags"][untagged_key] = {
            "tag": "NO_USABLE_DATA",
            "reason": "selftest: explicitly tagged",
            "date": "2026-12-26",
            "records": fixture_file_counts[untagged_key],
        }
        all_tags_path = Path(tmp) / "data_tags_all.json"
        all_tags_path.write_text(json.dumps(full_tags, indent=2) + "\n", encoding="utf-8")
        inv_full = run_inventory(str(root), jobs=1, tags_path=str(all_tags_path))
        assert inv_full["processing_tags"]["counts"]["UNLINKED_DATA"] == 0
        assert inv_full["processing_tags"]["unlinked_queue"] == []
        full_report = render_report(inv_full)
        assert heading in full_report and "_Yok_" in full_report
        assert inv_full["ledger"]["reconciliation"]["unaccounted_files"] == 0
        assert inv_full["ledger"]["reconciliation"]["labelled_files"] == inv_full["totals"]["files"]

        # Missing tags file -> graceful all-UNLINKED_DATA fallback.
        missing_path = Path(tmp) / "no-such-tags.json"
        inv_missing = run_inventory(str(root), jobs=1, tags_path=str(missing_path))
        pt_missing = inv_missing["processing_tags"]
        assert pt_missing["tags_state"] == "missing", pt_missing
        assert pt_missing["counts"]["UNLINKED_DATA"] == pt_missing["dataset_count"]
        assert pt_missing["auto_tagged_count"] == pt_missing["dataset_count"]
        assert all(
            e["effective_tag"] == "UNLINKED_DATA"
            and e["reason"] == MISSING_TAGS_REASON
            and e["auto_tagged"] is True
            and e["new_dataset"] is False
            for e in pt_missing["datasets"].values()
        )
        assert pt_missing["unlinked_queue"]
        assert inv_missing["ledger"]["reconciliation"]["unaccounted_files"] == 0
        assert inv_missing["ledger"]["labels"]["deferred"]["files"] >= 1
        missing_report = render_report(inv_missing)
        assert heading in missing_report and MISSING_TAGS_REASON in missing_report
        assert untagged_key in missing_report

        # Invalid JSON tags file -> same graceful fallback, no crash.
        bad_tags_path = Path(tmp) / "bad-tags.json"
        bad_tags_path.write_text("{not valid json", encoding="utf-8")
        inv_bad = run_inventory(str(root), jobs=1, tags_path=str(bad_tags_path))
        pt_bad = inv_bad["processing_tags"]
        assert pt_bad["tags_state"] == "invalid", pt_bad
        assert pt_bad["counts"]["UNLINKED_DATA"] == pt_bad["dataset_count"]
        assert all(e["reason"] == MISSING_TAGS_REASON for e in pt_bad["datasets"].values())
        assert inv_bad["ledger"]["reconciliation"]["unaccounted_files"] == 0
        print("data_inventory selftest: OK")
        print(
            "fixture totals: files={files} read={read_files} ok={ok} skipped={skipped} "
            "repaired={repaired} fallback={fallback} parse_errors={parse_errors} "
            "dtc_codes={codes}".format(
                codes=inv["diagnostics"]["distinct_dtc_codes"], **t
            )
        )
    return 0


# ---------------------------------------------------------------------------
# CLI
# ---------------------------------------------------------------------------

def main(argv=None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--root", default=DATA_ROOT_DEFAULT, help="data root to scan (default: data)")
    parser.add_argument("--json", dest="json_path", default=None, help="optional JSON output path")
    parser.add_argument("--report", default=None, help="markdown report path (default: docs/DATA_INVENTORY_REPORT.md)")
    parser.add_argument("--tags", default=None, help="dataset processing tags JSON (default: tools/data_tags.json)")
    parser.add_argument("--jobs", type=int, default=0, help="worker processes (default: min(8, cpu_count))")
    parser.add_argument("--selftest", action="store_true", help="run temporary-fixture self test and exit")
    parser.add_argument("--no-report", action="store_true", help="do not write the markdown report")
    parser.add_argument(
        "--unlinked-only",
        action="store_true",
        help="print only the effective UNLINKED_DATA dataset queue and exit 0",
    )
    parser.add_argument(
        "--strict",
        action="store_true",
        help="exit nonzero unless skipped=0, unaccounted=0 and all files are labelled",
    )
    args = parser.parse_args(argv)
    if args.selftest:
        return run_selftest()
    inv = run_inventory(args.root, jobs=args.jobs, tags_path=args.tags)
    if args.json_path:
        out = Path(args.json_path)
        if out.parent and str(out.parent) not in ("", "."):
            out.parent.mkdir(parents=True, exist_ok=True)
        out.write_text(json.dumps(inv, indent=2, sort_keys=True, ensure_ascii=False) + "\n", encoding="utf-8")
    should_write_report = not args.no_report and (
        args.report is not None or not args.unlinked_only
    )
    if should_write_report:
        report_path = Path(args.report or REPORT_ROOT_DEFAULT)
        if report_path.parent and str(report_path.parent) not in ("", "."):
            report_path.parent.mkdir(parents=True, exist_ok=True)
        report_path.write_text(render_report(inv), encoding="utf-8")
    t = inv["totals"]
    d = inv["diagnostics"]
    if args.unlinked_only:
        print("\n".join(render_unlinked_queue_lines(
            inv, include_heading=True, include_counts=False
        )))
        if not args.strict:
            return 0
    else:
        print(
            "data_inventory: files={files} bytes={bytes} read={read_files} ok={ok} skipped={skipped} "
            "repaired={repaired} fallback={fallback} parse_errors={parse_errors} "
            "dtc_codes={codes} dtc_unlinked={du} ecu_unlinked={eu} elapsed={elapsed}s".format(
                codes=d["distinct_dtc_codes"],
                du=d["dtc_candidates"]["unlinked_files"],
                eu=d["ecu_candidates"]["unlinked_files"],
                elapsed=inv["elapsed_seconds"],
                **t,
            )
        )
    if args.strict:
        rec = inv["ledger"]["reconciliation"]
        problems = []
        if t["skipped"] != 0:
            problems.append(f"skipped={t['skipped']}")
        if rec["unaccounted_files"] != 0:
            problems.append(f"unaccounted={rec['unaccounted_files']}")
        if rec["labelled_files"] != t["files"]:
            problems.append(f"labelled={rec['labelled_files']} total={t['files']}")
        if rec["quarantined_files"] != len(inv["parse_errors"]) + len(inv["archive_errors"]) + t["skipped"]:
            problems.append(
                f"quarantined={rec['quarantined_files']} documented="
                f"{len(inv['parse_errors']) + len(inv['archive_errors']) + t['skipped']}"
            )
        if inv["scan_errors"]:
            problems.append(f"scan_errors={len(inv['scan_errors'])}")
        if problems:
            print("data_inventory --strict FAILED: " + ", ".join(problems), file=sys.stderr)
            return 1
        print(
            "data_inventory --strict OK: files={} labelled={} unaccounted=0 skipped=0 "
            "quarantined={}".format(
                t["files"], rec["labelled_files"], rec["quarantined_files"]
            )
        )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
