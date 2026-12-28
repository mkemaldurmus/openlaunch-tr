#!/usr/bin/env python3
"""Convert the local prototux/PSA-RE diag/** YAML corpus to JSON.

The upstream repository (Apache-2.0) keeps diagnostic trouble-code tables as
small YAML files under ``data/stellantis/psa-re/diag/<platform>/.../dtcs.yml``,
ECU metadata as ``.../ecu.yml``, and diagnostic data/control objects as
``.../{dids,lids,routines,ioctls}/*.yml``. This stdlib-only converter reads
the restricted YAML subset used there and writes normalized JSON files under
``data/stellantis/psa-re-parsed/``:

* ``dtc/{peugeot,citroen,ds,opel,fiat,mitsubishi,toyota}.json`` — per-brand
  ``{CODE: description}`` tables for the Automotive-9 local-DTC loader.
* ``ecu/<platform>.json`` — per-platform compact deterministic ECU metadata
  (node/model/display_name/protocols/cars/addressing/services/variants/
  identification/sessions/security_access/tester_present/resets/comment),
  schema ``openlaunch.psa_re_ecu_import.v1``.
* ``diag/{dids,lids,routines,ioctls}.json`` — one compact deterministic
  aggregate per diagnostic object category (platform/node/model/ECU path/code/
  name/resolved display_name en+fr/kind/access/length/control/param+result+
  value+test counts/source path), schema ``openlaunch.psa_re_diag_import.v1``.
* ``summary.json`` — DTC summary keys preserved plus ``ecu`` and ``diag``
  sections with counts, provenance, malformed-line report and output paths.

Output stays under gitignored ``data/``; no upstream file is modified and no
data is copied into git. All records remain ``vehicle_verified: false`` and
the source license is Apache-2.0.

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
from collections import Counter
from pathlib import Path

SCHEMA = "openlaunch.psa_re_import.v1"
ECU_SCHEMA = "openlaunch.psa_re_ecu_import.v1"
DIAG_SCHEMA = "openlaunch.psa_re_diag_import.v1"
DEFAULT_ROOT = "data/stellantis/psa-re"
DEFAULT_OUT = "data/stellantis/psa-re-parsed"
LICENSE = "Apache-2.0"
DIAG_CATEGORIES = ("dids", "lids", "routines", "ioctls")
DIAG_CODE_KEYS = {
    "dids": "did",
    "lids": "lid",
    "routines": "routine",
    "ioctls": "ioctl",
}
DIAG_DISPLAY_PREFERENCE = ("en", "fr", "de", "es", "pl", "hu")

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


def _convert_dtc(root: Path, out: Path):
    """Convert all dtcs.yml files under ``root``; return DTC summary dict."""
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

    return {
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


# ---------------------------------------------------------------------------
# Restricted YAML reader for diag/**/ecu.yml
# ---------------------------------------------------------------------------

ECU_TOP_KEYS = (
    "node", "model", "display_name", "protocols", "cars", "addressing",
    "services", "variants", "identification", "sessions", "security_access",
    "tester_present", "resets", "comment",
)


class _YamlError(ValueError):
    def __init__(self, line, message):
        super().__init__(f"line {line}: {message}")
        self.line = line


def _strip_yaml_comment(raw_line: str) -> str:
    """Strip a YAML comment outside quoted scalars; validate quote closure."""
    out = []
    quote = None
    i = 0
    n = len(raw_line)
    while i < n:
        ch = raw_line[i]
        if quote is not None:
            out.append(ch)
            if quote == "'":
                if ch == "'":
                    if i + 1 < n and raw_line[i + 1] == "'":
                        out.append("'")
                        i += 2
                        continue
                    quote = None
            else:
                if ch == "\\" and i + 1 < n:
                    out.append(raw_line[i + 1])
                    i += 2
                    continue
                if ch == '"':
                    quote = None
            i += 1
            continue
        if ch in ("'", '"'):
            quote = ch
            out.append(ch)
            i += 1
            continue
        if ch == "#" and (i == 0 or raw_line[i - 1].isspace()):
            break
        out.append(ch)
        i += 1
    if quote is not None:
        raise ValueError("unterminated quoted scalar")
    return "".join(out).rstrip()


def _parse_yaml_scalar(raw: str, line: int) -> str:
    value = raw.strip()
    if not value:
        return ""
    if value.startswith("'"):
        if len(value) < 2 or not value.endswith("'"):
            raise _YamlError(line, "unterminated single-quoted scalar")
        body = value[1:-1]
        out = []
        i = 0
        while i < len(body):
            ch = body[i]
            if ch == "'":
                if i + 1 < len(body) and body[i + 1] == "'":
                    out.append("'")
                    i += 2
                    continue
                raise _YamlError(line, "unescaped single quote in scalar")
            out.append(ch)
            i += 1
        return "".join(out)
    if value.startswith('"'):
        if len(value) < 2 or not value.endswith('"'):
            raise _YamlError(line, "unterminated double-quoted scalar")
        try:
            parsed = json.loads(value)
        except (ValueError, json.JSONDecodeError) as exc:
            raise _YamlError(line, f"invalid double-quoted scalar: {exc}")
        if not isinstance(parsed, str):
            raise _YamlError(line, "double-quoted scalar is not a string")
        return parsed
    if value.startswith("{") or value.startswith("}") or value.endswith("}"):
        raise _YamlError(line, "inline maps are not supported")
    if value.startswith("["):
        raise _YamlError(line, "unexpected inline list")
    return value


def _split_inline_list(raw: str, line: int) -> list[str]:
    if not (raw.startswith("[") and raw.endswith("]")):
        raise _YamlError(line, "unterminated inline list")
    body = raw[1:-1].strip()
    if not body:
        return []
    items = []
    start = 0
    quote = None
    i = 0
    n = len(body)
    while i < n:
        ch = body[i]
        if quote is not None:
            if quote == "'":
                if ch == "'":
                    if i + 1 < n and body[i + 1] == "'":
                        i += 2
                        continue
                    quote = None
            else:
                if ch == "\\" and i + 1 < n:
                    i += 2
                    continue
                if ch == '"':
                    quote = None
            i += 1
            continue
        if ch in ("'", '"'):
            quote = ch
            i += 1
            continue
        if ch == ",":
            items.append(body[start:i])
            start = i + 1
            i += 1
            continue
        i += 1
    if quote is not None:
        raise _YamlError(line, "unterminated quote in inline list")
    items.append(body[start:])
    out = []
    for item in items:
        item = item.strip()
        if not item:
            raise _YamlError(line, "empty item in inline list")
        if item.startswith("[") or item.startswith("{"):
            raise _YamlError(line, "nested inline collections are not supported")
        out.append(_parse_yaml_scalar(item, line))
    return out


def _find_mapping_colon(content: str, line: int):
    quote = None
    depth = 0
    i = 0
    n = len(content)
    while i < n:
        ch = content[i]
        if quote is not None:
            if quote == "'":
                if ch == "'":
                    if i + 1 < n and content[i + 1] == "'":
                        i += 2
                        continue
                    quote = None
            else:
                if ch == "\\" and i + 1 < n:
                    i += 2
                    continue
                if ch == '"':
                    quote = None
            i += 1
            continue
        if ch in ("'", '"'):
            quote = ch
            i += 1
            continue
        if ch == "[":
            depth += 1
            i += 1
            continue
        if ch == "]":
            depth -= 1
            i += 1
            continue
        if ch == ":" and depth == 0:
            if i + 1 == n or content[i + 1].isspace():
                return content[:i].strip(), content[i + 1:].strip()
        i += 1
    raise _YamlError(line, "expected 'key: value' mapping entry")


def _tokenize_ecu_yaml(text: str):
    tokens = []
    errors = []
    if text.startswith("\ufeff"):
        text = text[1:]
    for line_no, raw in enumerate(text.splitlines(), 1):
        raw = raw.rstrip("\r\n")
        leading = raw[:len(raw) - len(raw.lstrip(" \t"))]
        if "\t" in leading:
            errors.append({"line": line_no, "error": "tab indentation", "text": raw[:120]})
            continue
        try:
            stripped = _strip_yaml_comment(raw)
        except ValueError as exc:
            errors.append({"line": line_no, "error": str(exc), "text": raw[:120]})
            continue
        if not stripped.strip():
            continue
        indent = len(stripped) - len(stripped.lstrip(" "))
        content = stripped[indent:].rstrip()
        tokens.append({"line": line_no, "indent": indent, "content": content})
    return tokens, errors


class _EcuYamlParser:
    def __init__(self, tokens):
        self.tokens = tokens
        self.pos = 0

    def _peek(self):
        if self.pos < len(self.tokens):
            return self.tokens[self.pos]
        return None

    def parse_value_inline(self, raw: str, line: int):
        value = raw.strip()
        if value == "":
            return None
        if value.startswith("["):
            return _split_inline_list(value, line)
        return _parse_yaml_scalar(value, line)

    def parse_key_value(self, content: str, line: int):
        key_raw, value_raw = _find_mapping_colon(content, line)
        key = _parse_yaml_scalar(key_raw, line)
        if not key:
            raise _YamlError(line, "empty mapping key")
        return key, value_raw

    def parse_block(self, indent: int):
        tok = self._peek()
        if tok is None or tok["indent"] < indent:
            return None
        if tok["indent"] > indent:
            raise _YamlError(tok["line"], "unexpected indentation")
        if tok["content"].startswith("-"):
            return self.parse_list(indent)
        return self.parse_map(indent)

    def parse_map(self, indent: int):
        out = {}
        while True:
            tok = self._peek()
            if tok is None or tok["indent"] < indent:
                break
            if tok["indent"] > indent:
                raise _YamlError(tok["line"], "unexpected indentation")
            if tok["content"].startswith("-"):
                break
            self.pos += 1
            key, value_raw = self.parse_key_value(tok["content"], tok["line"])
            if key in out:
                raise _YamlError(tok["line"], f"duplicate key {key!r}")
            if value_raw == "":
                nxt = self._peek()
                if nxt is not None and nxt["indent"] > indent:
                    out[key] = self.parse_block(nxt["indent"])
                else:
                    out[key] = None
            else:
                out[key] = self.parse_value_inline(value_raw, tok["line"])
                nxt = self._peek()
                if nxt is not None and nxt["indent"] > indent:
                    raise _YamlError(nxt["line"], "unexpected indentation after value")
        nxt = self._peek()
        if nxt is not None and nxt["indent"] > indent:
            raise _YamlError(nxt["line"], "unexpected indentation")
        return out

    def parse_list(self, indent: int):
        out = []
        while True:
            tok = self._peek()
            if tok is None or tok["indent"] != indent or not tok["content"].startswith("-"):
                break
            self.pos += 1
            rest = tok["content"][1:]
            if rest and not rest.startswith(" "):
                raise _YamlError(tok["line"], "expected space after '-'")
            stripped_rest = rest.lstrip(" ")
            item_indent = indent + 1 + (len(rest) - len(stripped_rest))
            if not stripped_rest:
                nxt = self._peek()
                if nxt is not None and nxt["indent"] > indent:
                    out.append(self.parse_block(nxt["indent"]))
                else:
                    out.append(None)
                continue
            try:
                key, value_raw = self.parse_key_value(stripped_rest, tok["line"])
                is_mapping = True
            except _YamlError:
                is_mapping = False
            if is_mapping:
                item = {}
                if value_raw == "":
                    nxt = self._peek()
                    if nxt is not None and nxt["indent"] > item_indent:
                        item[key] = self.parse_block(nxt["indent"])
                    else:
                        item[key] = None
                else:
                    item[key] = self.parse_value_inline(value_raw, tok["line"])
                nxt = self._peek()
                if nxt is not None and nxt["indent"] == item_indent and not nxt["content"].startswith("-"):
                    more = self.parse_map(item_indent)
                    for k2, v2 in more.items():
                        if k2 in item:
                            raise _YamlError(tok["line"], f"duplicate key {k2!r} in list item")
                        item[k2] = v2
                out.append(item)
            else:
                out.append(self.parse_value_inline(stripped_rest, tok["line"]))
                nxt = self._peek()
                if nxt is not None and nxt["indent"] > indent:
                    raise _YamlError(nxt["line"], "unexpected indentation after list scalar")
        return out

    def parse_root(self):
        tok = self._peek()
        if tok is None:
            raise _YamlError(1, "empty document")
        if tok["indent"] != 0:
            raise _YamlError(tok["line"], "top-level mapping must start at column 0")
        value = self.parse_map(0)
        nxt = self._peek()
        if nxt is not None:
            raise _YamlError(nxt["line"], "unparsed trailing content")
        if not isinstance(value, dict):
            raise _YamlError(tok["line"], "root must be a mapping")
        return value


def parse_ecu_yaml(text: str):
    """Parse one restricted YAML ecu.yml document.

    Returns ``(data_or_none, errors)`` where each error is a dict with
    ``line``/``error``. The parser supports indentation mappings, block
    lists (scalar and mapping items), inline lists, single/double-quoted
    scalars, comments and a UTF-8 BOM; it rejects tabs, duplicate keys,
    unclosed quotes and unsupported constructs.
    """
    tokens, errors = _tokenize_ecu_yaml(text)
    if errors:
        return None, errors
    parser = _EcuYamlParser(tokens)
    try:
        data = parser.parse_root()
    except _YamlError as exc:
        return None, [{"line": exc.line, "error": str(exc)}]
    return data, []


def _localized_map(value, field: str, errors: list[str]):
    if not isinstance(value, dict):
        errors.append(f"{field}: expected a language->text mapping")
        return None
    if not value:
        errors.append(f"{field}: empty language mapping")
        return None
    out = {}
    for lang, text in value.items():
        if not isinstance(lang, str) or not lang.strip():
            errors.append(f"{field}: invalid language key {lang!r}")
            continue
        if not isinstance(text, str) or not text.strip():
            errors.append(f"{field}.{lang}: expected non-empty text")
            continue
        out[lang] = text
    if not out:
        errors.append(f"{field}: no valid localized text")
        return None
    return {key: out[key] for key in sorted(out)}


def _string_list(value, field: str, errors: list[str], allow_empty: bool = True):
    if not isinstance(value, list):
        errors.append(f"{field}: expected a list")
        return None
    out = []
    for idx, item in enumerate(value):
        if not isinstance(item, str) or not item.strip():
            errors.append(f"{field}[{idx}]: expected non-empty string")
            continue
        out.append(item.strip())
    if not out and not allow_empty:
        errors.append(f"{field}: expected at least one item")
        return None
    return out


def _nonempty_str(value, field: str, errors: list[str]):
    if not isinstance(value, str) or not value.strip():
        errors.append(f"{field}: expected non-empty string")
        return None
    return value.strip()


def _hex_sort_key(key: str):
    try:
        return (0, int(key, 16), key)
    except (TypeError, ValueError):
        return (1, 0, key)


def _named_localized_entries(value, field: str, errors: list[str]):
    if not isinstance(value, dict):
        errors.append(f"{field}: expected a mapping")
        return None
    entries = []
    for key, inner in value.items():
        if not isinstance(key, str) or not key.strip():
            errors.append(f"{field}: invalid entry key {key!r}")
            continue
        name = _localized_map(inner, f"{field}.{key}", errors)
        if name is not None:
            entries.append({"id": key.strip(), "name": name})
    entries.sort(key=lambda item: _hex_sort_key(item["id"]))
    return entries


def _normalize_ecu(raw, rel_path: str, platform: str):
    """Validate/normalize one parsed ecu.yml mapping into output schema."""
    errors: list[str] = []
    if not isinstance(raw, dict):
        return None, ["root must be a mapping"]
    unknown = sorted(str(k) for k in raw if k not in ECU_TOP_KEYS)
    if unknown:
        errors.append(f"unknown top-level key(s): {', '.join(unknown)}")
    for key in ("node", "model", "display_name", "protocols"):
        if key not in raw:
            errors.append(f"missing required top-level key '{key}'")
    if errors:
        return None, errors

    node = _nonempty_str(raw.get("node"), "node", errors)
    model = _nonempty_str(raw.get("model"), "model", errors)
    display_name = _localized_map(raw.get("display_name"), "display_name", errors)
    protocols = _string_list(raw.get("protocols"), "protocols", errors, allow_empty=False)

    cars = []
    if "cars" in raw:
        cars = _string_list(raw["cars"], "cars", errors) or []

    addressing = []
    if "addressing" in raw:
        raw_addressing = raw["addressing"]
        if not isinstance(raw_addressing, list):
            errors.append("addressing: expected a list")
        else:
            for idx, item in enumerate(raw_addressing):
                prefix = f"addressing[{idx}]"
                if not isinstance(item, dict):
                    errors.append(f"{prefix}: expected a mapping")
                    continue
                unknown = sorted(
                    str(k) for k in item
                    if k not in {"transport", "bus", "protocol", "request_id", "response_id", "comment"}
                )
                if unknown:
                    errors.append(f"{prefix}: unknown key(s): {', '.join(unknown)}")
                entry = {}
                for key in ("transport", "protocol", "request_id", "response_id"):
                    entry[key] = _nonempty_str(item.get(key), f"{prefix}.{key}", errors)
                if "bus" in item:
                    entry["bus"] = _nonempty_str(item["bus"], f"{prefix}.bus", errors)
                if "comment" in item:
                    comment = _localized_map(item["comment"], f"{prefix}.comment", errors)
                    if comment is not None:
                        entry["comment"] = comment
                addressing.append(entry)

    services = []
    if "services" in raw:
        services = _string_list(raw["services"], "services", errors) or []

    variants = {}
    if "variants" in raw:
        raw_variants = raw["variants"]
        if not isinstance(raw_variants, dict):
            errors.append("variants: expected a mapping")
        else:
            for name, item in raw_variants.items():
                if not isinstance(name, str) or not name.strip():
                    errors.append(f"variants: invalid variant name {name!r}")
                    continue
                prefix = f"variants.{name}"
                if not isinstance(item, dict):
                    errors.append(f"{prefix}: expected a mapping")
                    continue
                unknown = sorted(
                    str(k) for k in item if k not in {"parts", "cars", "comment"}
                )
                if unknown:
                    errors.append(f"{prefix}: unknown key(s): {', '.join(unknown)}")
                entry = {}
                if "parts" in item:
                    parts = _string_list(item["parts"], f"{prefix}.parts", errors)
                    if parts is not None:
                        entry["parts"] = parts
                if "cars" in item:
                    vcars = _string_list(item["cars"], f"{prefix}.cars", errors)
                    if vcars is not None:
                        entry["cars"] = vcars
                if "comment" in item:
                    comment = _localized_map(item["comment"], f"{prefix}.comment", errors)
                    if comment is not None:
                        entry["comment"] = comment
                variants[name.strip()] = entry
            variants = {key: variants[key] for key in sorted(variants)}

    identification = None
    if "identification" in raw:
        item = raw["identification"]
        if not isinstance(item, dict):
            errors.append("identification: expected a mapping")
        else:
            unknown = sorted(
                str(k) for k in item if k not in {"request", "part_number", "comment"}
            )
            if unknown:
                errors.append(f"identification: unknown key(s): {', '.join(unknown)}")
            identification = {}
            if "request" in item:
                identification["request"] = _nonempty_str(
                    item["request"], "identification.request", errors
                )
            if "part_number" in item:
                identification["part_number"] = _nonempty_str(
                    item["part_number"], "identification.part_number", errors
                )
            if "comment" in item:
                comment = _localized_map(item["comment"], "identification.comment", errors)
                if comment is not None:
                    identification["comment"] = comment

    sessions = None
    if "sessions" in raw:
        sessions = _named_localized_entries(raw["sessions"], "sessions", errors)

    security_access = None
    if "security_access" in raw:
        raw_sa = raw["security_access"]
        if not isinstance(raw_sa, list):
            errors.append("security_access: expected a list")
        else:
            security_access = []
            for idx, item in enumerate(raw_sa):
                prefix = f"security_access[{idx}]"
                if not isinstance(item, dict):
                    errors.append(f"{prefix}: expected a mapping")
                    continue
                unknown = sorted(
                    str(k) for k in item
                    if k not in {"level", "algorithm", "key", "comment"}
                )
                if unknown:
                    errors.append(f"{prefix}: unknown key(s): {', '.join(unknown)}")
                entry = {"level": _nonempty_str(item.get("level"), f"{prefix}.level", errors)}
                if "algorithm" in item:
                    entry["algorithm"] = _nonempty_str(
                        item["algorithm"], f"{prefix}.algorithm", errors
                    )
                if "key" in item:
                    entry["key"] = _nonempty_str(item["key"], f"{prefix}.key", errors)
                if "comment" in item:
                    comment = _localized_map(item["comment"], f"{prefix}.comment", errors)
                    if comment is not None:
                        entry["comment"] = comment
                security_access.append(entry)

    tester_present = None
    if "tester_present" in raw:
        item = raw["tester_present"]
        if not isinstance(item, dict):
            errors.append("tester_present: expected a mapping")
        else:
            unknown = sorted(
                str(k) for k in item if k not in {"request", "period_ms"}
            )
            if unknown:
                errors.append(f"tester_present: unknown key(s): {', '.join(unknown)}")
            request = _nonempty_str(
                item.get("request"), "tester_present.request", errors
            )
            period_raw = item.get("period_ms")
            period = None
            if isinstance(period_raw, str) and re.fullmatch(r"\d+", period_raw.strip()):
                period = int(period_raw.strip())
            elif isinstance(period_raw, int) and period_raw >= 0:
                period = period_raw
            else:
                errors.append("tester_present.period_ms: expected non-negative integer")
            tester_present = {"request": request, "period_ms": period}

    resets = None
    if "resets" in raw:
        resets = _named_localized_entries(raw["resets"], "resets", errors)

    comment = None
    if "comment" in raw:
        comment = _localized_map(raw["comment"], "comment", errors)

    if errors:
        return None, errors

    record = {
        "platform": platform,
        "path": rel_path.rsplit("/", 1)[0] if "/" in rel_path else "",
        "source_file": rel_path,
        "node": node,
        "model": model,
        "display_name": display_name,
        "protocols": protocols,
        "cars": cars,
        "addressing": addressing,
        "services": services,
        "variants": variants,
        "license": LICENSE,
        "vehicle_verified": False,
    }
    if identification is not None:
        record["identification"] = identification
    if sessions is not None:
        record["sessions"] = sessions
    if security_access is not None:
        record["security_access"] = security_access
    if tester_present is not None:
        record["tester_present"] = tester_present
    if resets is not None:
        record["resets"] = resets
    if comment is not None:
        record["comment"] = comment
    return record, []


def convert_ecus(root: Path, out: Path):
    """Convert all diag/**/ecu.yml metadata to per-platform JSON files."""
    diag = root / "diag"
    if not diag.is_dir():
        raise SystemExit(f"PSA-RE diag directory not found: {diag}")
    files = sorted(diag.rglob("ecu.yml"))
    per_platform: dict[str, list[dict]] = {}
    files_converted = 0
    files_failed = 0
    files_skipped_malformed = 0
    malformed_lines = 0
    malformed_samples: list[dict] = []
    platform_stats: dict[str, dict] = {}

    def add_error(path: str, line, error: str):
        nonlocal malformed_lines
        malformed_lines += 1
        if len(malformed_samples) < 40:
            malformed_samples.append({"path": path, "line": line, "error": error})

    for path in files:
        rel = path.relative_to(diag).as_posix()
        platform = rel.split("/", 1)[0] if "/" in rel else ""
        try:
            text = _read_text(path)
        except OSError as exc:
            files_failed += 1
            if len(malformed_samples) < 40:
                malformed_samples.append({
                    "path": f"ecu/{rel}", "line": None, "error": str(exc),
                })
            continue
        raw, parse_errors = parse_ecu_yaml(text)
        if parse_errors:
            files_skipped_malformed += 1
            for err in parse_errors:
                add_error(f"ecu/{rel}", err.get("line"), err.get("error", "parse error"))
            continue
        record, schema_errors = _normalize_ecu(raw, rel, platform)
        if schema_errors:
            files_skipped_malformed += 1
            for err in schema_errors:
                add_error(f"ecu/{rel}", None, err)
            continue
        files_converted += 1
        per_platform.setdefault(platform, []).append(record)

    ecu_out = out / "ecu"
    ecu_out.mkdir(parents=True, exist_ok=True)
    for stale in sorted(ecu_out.glob("*.json")):
        if stale.is_file():
            stale.unlink()

    outputs = []
    all_variants = 0
    all_parts = set()
    all_nodes = set()
    all_models = set()
    all_protocols = Counter()
    platform_ecus = {}
    for platform in sorted(per_platform):
        records = sorted(
            per_platform[platform],
            key=lambda r: (r["node"], r["model"], r["source_file"]),
        )
        payload = {
            "schema": ECU_SCHEMA,
            "source": "prototux/PSA-RE",
            "platform": platform,
            "license": LICENSE,
            "read_only": True,
            "vehicle_verified": False,
            "ecus": records,
        }
        out_path = ecu_out / f"{platform}.json"
        out_path.write_text(
            json.dumps(payload, ensure_ascii=False, separators=(",", ":"), sort_keys=True) + "\n",
            encoding="utf-8",
        )
        outputs.append(f"ecu/{platform}.json")

        variants_count = 0
        parts_for_platform = set()
        protocol_counts = Counter()
        for record in records:
            variants_count += len(record["variants"])
            for variant in record["variants"].values():
                parts_for_platform.update(variant.get("parts", []))
            for protocol in record["protocols"]:
                protocol_counts[protocol] += 1
        platform_ecus[platform] = len(records)
        platform_stats[platform] = {
            "ecus": len(records),
            "variants": variants_count,
            "unique_parts": len(parts_for_platform),
            "protocols": dict(sorted(protocol_counts.items())),
        }
        all_variants += variants_count
        all_parts.update(parts_for_platform)
        for record in records:
            all_nodes.add(record["node"])
            all_models.add(record["model"])
            for protocol in record["protocols"]:
                all_protocols[protocol] += 1

    return {
        "schema": ECU_SCHEMA,
        "source": "prototux/PSA-RE",
        "source_root": str(root),
        "license": LICENSE,
        "vehicle_verified": False,
        "read_only": True,
        "files_found": len(files),
        "files_converted": files_converted,
        "files_failed": files_failed,
        "files_skipped_malformed": files_skipped_malformed,
        "malformed_lines": malformed_lines,
        "malformed_samples": malformed_samples,
        "ecus": sum(platform_ecus.values()),
        "platform_ecus": dict(sorted(platform_ecus.items())),
        "platforms": platform_stats,
        "total_variants": all_variants,
        "unique_parts": len(all_parts),
        "unique_nodes": len(all_nodes),
        "unique_models": len(all_models),
        "protocols": dict(sorted(all_protocols.items())),
        "outputs": sorted(outputs),
    }


def _resolve_display_name(display, name: str, preference: tuple[str, ...]) -> str:
    """Resolve en/fr display text with deterministic fallback to ``name``."""
    if display:
        for lang in preference:
            text = display.get(lang)
            if text:
                return text
        for lang in sorted(display):
            text = display[lang]
            if text:
                return text
    return name


def _diag_param_stats(raw: dict, field: str, errors: list[str]):
    """Return ``(param_count, value_count)`` for one ``params``/``results``."""
    if field not in raw or raw[field] is None:
        return 0, 0
    value = raw[field]
    if not isinstance(value, dict):
        errors.append(f"{field}: expected a mapping")
        return 0, 0
    value_count = 0
    for entry_name, item in value.items():
        if not isinstance(item, dict):
            errors.append(f"{field}.{entry_name}: expected a mapping")
            continue
        values = item.get("values")
        if values is None:
            continue
        if isinstance(values, (dict, list)):
            value_count += len(values)
        else:
            errors.append(f"{field}.{entry_name}.values: expected a mapping")
    return len(value), value_count


def _normalize_diag_params(raw: dict, field: str) -> dict:
    """Capture every scaling/enum/bit field of params/results compactly."""
    value = raw.get(field)
    if not isinstance(value, dict):
        return {}
    out = {}
    for name, item in value.items():
        if not isinstance(item, dict):
            continue
        entry = {}
        for key in (
            "bits",
            "type",
            "factor",
            "scale",
            "offset",
            "units",
            "unit",
            "divideby",
            "div",
            "mul",
            "add",
            "format",
            "unused",
        ):
            if key in item and item[key] is not None:
                entry[key] = item[key]
        if isinstance(item.get("values"), dict):
            vals = {}
            for vk, vv in item["values"].items():
                if isinstance(vv, dict):
                    vals[str(vk)] = vv.get("en") or next((v for v in vv.values() if isinstance(v, str)), str(vv))
                else:
                    vals[str(vk)] = vv
            entry["values"] = vals
        elif isinstance(item.get("values"), list):
            entry["values"] = {str(i): v for i, v in enumerate(item["values"])}
        comment = item.get("comment")
        if isinstance(comment, dict):
            c = comment.get("en") or next((v for v in comment.values() if isinstance(v, str)), None)
            if c:
                entry["comment"] = c
        elif isinstance(comment, str) and comment:
            entry["comment"] = comment
        out[str(name)] = entry
    return out


def _normalize_diag_record(raw, rel_path: str, platform: str, category: str):
    """Validate/normalize one parsed diag object YAML into compact output."""
    errors: list[str] = []
    if not isinstance(raw, dict):
        return None, ["root must be a mapping"]
    parts = rel_path.split("/")
    if len(parts) != 5 or parts[0] != platform or parts[3] != category:
        return None, [
            "unexpected path layout (expected "
            "<platform>/<node>/<model>/<category>/<file>.yml)"
        ]
    node = parts[1].strip()
    model = parts[2].strip()
    if not node:
        errors.append("node: empty directory name")
    if not model:
        errors.append("model: empty directory name")

    code_key = DIAG_CODE_KEYS[category]
    raw_code = raw.get(code_key)
    if not isinstance(raw_code, str) or not raw_code.strip():
        errors.append(f"{code_key}: expected non-empty string")
        code = None
    else:
        code = raw_code.strip()
        if not re.fullmatch(r"0[xX][0-9A-Fa-f]+", code):
            errors.append(f"{code_key}: expected 0x-prefixed hex code, got {code!r}")

    name = _nonempty_str(raw.get("name"), "name", errors)

    display = None
    if "display_name" in raw:
        display = _localized_map(raw["display_name"], "display_name", errors)

    kind = None
    if "kind" in raw:
        kind = _nonempty_str(raw["kind"], "kind", errors)
    access = None
    if "access" in raw:
        access = _nonempty_str(raw["access"], "access", errors)

    length = None
    if "length" in raw:
        raw_length = raw["length"]
        if isinstance(raw_length, str) and re.fullmatch(r"\d+", raw_length.strip()):
            length = int(raw_length.strip())
        elif (
            isinstance(raw_length, int)
            and not isinstance(raw_length, bool)
            and raw_length >= 0
        ):
            length = raw_length
        else:
            errors.append("length: expected non-negative decimal integer")

    control = None
    if category == "routines" and "control" not in raw:
        errors.append("control: missing required list for routine")
    if "control" in raw:
        control = _string_list(raw["control"], "control", errors, allow_empty=False)

    controls = None
    if "controls" in raw:
        raw_controls = raw["controls"]
        if not isinstance(raw_controls, dict) or not raw_controls:
            errors.append("controls: expected a non-empty mapping")
        else:
            controls = {}
            for control_key, control_value in raw_controls.items():
                if not isinstance(control_key, str) or not control_key.strip():
                    errors.append(f"controls: invalid key {control_key!r}")
                    continue
                key = control_key.strip()
                if not re.fullmatch(r"0[xX][0-9A-Fa-f]+|\d+", key):
                    errors.append(f"controls.{key}: invalid control code")
                    continue
                localized = _localized_map(
                    control_value, f"controls.{key}", errors
                )
                if localized is not None:
                    controls[key] = localized
            controls = {
                key: controls[key]
                for key in sorted(controls, key=_hex_sort_key)
            }

    param_count, param_values = _diag_param_stats(raw, "params", errors)
    result_count, result_values = _diag_param_stats(raw, "results", errors)
    test_count = 0
    if "tests" in raw and raw["tests"] is not None:
        if isinstance(raw["tests"], list):
            test_count = len(raw["tests"])
        else:
            errors.append("tests: expected a list")

    if errors:
        return None, errors

    display_en = _resolve_display_name(
        display, name, DIAG_DISPLAY_PREFERENCE
    )
    display_fr = _resolve_display_name(
        display,
        name,
        ("fr",) + tuple(lang for lang in DIAG_DISPLAY_PREFERENCE if lang != "fr"),
    )
    record = {
        "platform": platform,
        "path": "/".join(parts[:3]),
        "source_file": rel_path,
        "node": node,
        "model": model,
        "code": code,
        "name": name,
        "display_name_en": display_en,
        "display_name_fr": display_fr,
        "param_count": param_count,
        "result_count": result_count,
        "value_count": param_values + result_values,
        "test_count": test_count,
        "license": LICENSE,
        "vehicle_verified": False,
    }
    if kind is not None:
        record["kind"] = kind
    if access is not None:
        record["access"] = access
    if length is not None:
        record["length"] = length
    if control is not None:
        record["control"] = control
    if controls is not None:
        record["controls"] = controls
    params_norm = _normalize_diag_params(raw, "params")
    results_norm = _normalize_diag_params(raw, "results")
    if params_norm:
        record["params"] = params_norm
    if results_norm:
        record["results"] = results_norm
    return record, []


def parse_diag_yaml(text: str):
    """Parse one restricted YAML diag object file (did/lid/routine/ioctl)."""
    return parse_ecu_yaml(text)


def convert_diag(root: Path, out: Path):
    """Convert all diag/**/{dids,lids,routines,ioctls}/*.yml files to JSON."""
    diag = root / "diag"
    if not diag.is_dir():
        raise SystemExit(f"PSA-RE diag directory not found: {diag}")

    files_by_category = {category: [] for category in DIAG_CATEGORIES}
    for path in sorted(diag.rglob("*.yml")):
        category = path.parent.name
        if category in files_by_category:
            files_by_category[category].append(path)

    diag_out = out / "diag"
    diag_out.mkdir(parents=True, exist_ok=True)
    expected_outputs = {f"{category}.json" for category in DIAG_CATEGORIES}
    for stale in sorted(diag_out.glob("*.json")):
        if stale.is_file() and stale.name not in expected_outputs:
            stale.unlink()

    category_stats = {}
    outputs = []
    malformed_total = 0
    malformed_samples: list[dict] = []

    def add_error(path: str, line, error: str):
        nonlocal malformed_total
        malformed_total += 1
        if len(malformed_samples) < 40:
            malformed_samples.append({"path": path, "line": line, "error": error})

    for category in DIAG_CATEGORIES:
        files = files_by_category[category]
        records = []
        files_converted = 0
        files_failed = 0
        files_skipped_malformed = 0
        category_malformed = 0
        platform_records: Counter = Counter()
        param_total = 0
        result_total = 0
        value_total = 0
        test_total = 0

        for path in files:
            rel = path.relative_to(diag).as_posix()
            platform = rel.split("/", 1)[0] if "/" in rel else ""
            try:
                text = _read_text(path)
            except OSError as exc:
                files_failed += 1
                category_malformed += 1
                add_error(f"diag/{rel}", None, str(exc))
                continue
            raw, parse_errors = parse_diag_yaml(text)
            if parse_errors:
                files_skipped_malformed += 1
                for err in parse_errors:
                    category_malformed += 1
                    add_error(
                        f"diag/{rel}",
                        err.get("line"),
                        err.get("error", "parse error"),
                    )
                continue
            record, schema_errors = _normalize_diag_record(
                raw, rel, platform, category
            )
            if schema_errors:
                files_skipped_malformed += 1
                for err in schema_errors:
                    category_malformed += 1
                    add_error(f"diag/{rel}", None, err)
                continue
            files_converted += 1
            platform_records[platform] += 1
            param_total += record["param_count"]
            result_total += record["result_count"]
            value_total += record["value_count"]
            test_total += record["test_count"]
            records.append(record)

        records.sort(
            key=lambda r: (
                r["platform"],
                r["node"],
                r["model"],
                _hex_sort_key(r["code"]),
                r["source_file"],
            )
        )
        payload = {
            "schema": DIAG_SCHEMA,
            "category": category,
            "source": "prototux/PSA-RE",
            "license": LICENSE,
            "read_only": True,
            "vehicle_verified": False,
            "counts_by_platform": {
                platform: platform_records[platform]
                for platform in sorted(platform_records)
            },
            "records": records,
        }
        (diag_out / f"{category}.json").write_text(
            json.dumps(payload, ensure_ascii=False, separators=(",", ":"), sort_keys=True)
            + "\n",
            encoding="utf-8",
        )
        outputs.append(f"diag/{category}.json")
        category_stats[category] = {
            "files_found": len(files),
            "files_converted": files_converted,
            "files_failed": files_failed,
            "files_skipped_malformed": files_skipped_malformed,
            "malformed_lines": category_malformed,
            "records": len(records),
            "platform_records": {
                platform: platform_records[platform]
                for platform in sorted(platform_records)
            },
            "param_count": param_total,
            "result_count": result_total,
            "value_count": value_total,
            "test_count": test_total,
            "output": f"stellantis/psa-re-parsed/diag/{category}.json",
        }

    total_records = sum(stats["records"] for stats in category_stats.values())
    return {
        "schema": DIAG_SCHEMA,
        "source": "prototux/PSA-RE",
        "source_root": str(root),
        "license": LICENSE,
        "vehicle_verified": False,
        "read_only": True,
        "files_found": sum(stats["files_found"] for stats in category_stats.values()),
        "files_converted": sum(
            stats["files_converted"] for stats in category_stats.values()
        ),
        "files_failed": sum(stats["files_failed"] for stats in category_stats.values()),
        "files_skipped_malformed": sum(
            stats["files_skipped_malformed"] for stats in category_stats.values()
        ),
        "malformed_lines": malformed_total,
        "malformed_samples": malformed_samples,
        "total_records": total_records,
        "categories": category_stats,
        "outputs": sorted(outputs),
    }


def convert(root: Path, out: Path):
    """Convert dtcs.yml, ecu.yml and diag objects; write merged summary.json."""
    summary = _convert_dtc(root, out)
    summary["ecu"] = convert_ecus(root, out)
    summary["diag"] = convert_diag(root, out)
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


SELFTEST_ECU_YAML = """# fixture ECU metadata
node: 'BSI'
model: 'BSI_KILO'
display_name:
  en: 'Body system interface (BSI)'
  fr: 'Boîtier de servitude intelligent (BSI)'
protocols: ['KWP-PSA2000', 'UDS']

addressing:
  - transport: 'can-tp'
    protocol: 'KWP-PSA2000'
    request_id: 0x752
    response_id: 0x652
    comment:
      en: 'Through the gateway'
  - transport: 'can-tp'
    bus: 'HS.IS'
    protocol: 'KWP-PSA2000'
    request_id: 0x6BC
    response_id: 0x69C

sessions:
  0x81:
    en: 'Default session / end of diagnostic'
  0xC0:
    en: 'PSA diagnostic session'

services: [0x10, 0x21, 0x27, 0x3E]

security_access:
  - level: 0x83
    algorithm: 'PSA_SEED_KEY'
    key: '0A2D'

tester_present:
  request: '3E'
  period_ms: 1000

identification:
  request: '21 80'
  part_number: '8.7-12.0'
  comment:
    en: 'Part number in bytes with ''quoted'' text'
    fr: 'Référence dans les octets 8 à 12'

resets:
  0xB0:
    en: 'Reset 0xB0'

cars:
  - 'T3'
  - 'D2'

variants:
  T3_V1:
    parts: ['9639587680']
    cars: ['T3']
  T3_V2:
    parts: ['9641390180']
    cars: ['T3']
    comment:
      en: 'Second hardware variant'

comment:
  en: 'Fixture ECU note'
"""

SELFTEST_ECU_MINIMAL_YAML = """node: 'ABS'
model: 'ABS80'
display_name:
  en: 'ABS control unit'
protocols: ['UDS']
services: [0x10, 0x22]
cars: ['X250']
variants:
  BASE_V1:
    parts: ['1234567890']
    cars: ['X250']
"""

SELFTEST_ECU_MALFORMED_YAML = """node: 'BAD'
model: 'BROKEN'
display_name:
  en: 'unterminated quote
protocols: ['UDS']
"""

SELFTEST_DID_YAML = """did: 0x0021
name: 'VEHICLE_MILEAGE'
display_name:
  en: 'Vehicle mileage'
  fr: 'Kilométrage du véhicule'
kind: 'live'
access: 'read'
length: 2
params:
  VEHICLE_MILEAGE:
    bits: '1.7-2.0'
    type: 'uint'
    values:
      0x01:
        en: 'One kilometre'
      0x02:
        en: 'Two kilometres'
"""

SELFTEST_LID_YAML = """lid: 0x80
name: 'IDENTIFICATION'
display_name:
  fr: 'Identification du calculateur'
kind: 'identification'
access: 'read'
length: 3
params:
  PART_NUMBER:
    bits: '1.7-3.0'
    type: 'bcd'
"""

SELFTEST_ROUTINE_YAML = """routine: 0xB9
name: 'ROUTINE_B9'
display_name:
  en: 'Routine B9'
control: ['start', 'stop']
comment:
  en: 'Starts or stops the routine'
params:
  CONTROL_PARAMETER:
    bits: '1.7-1.0'
    type: 'enum'
results:
  STATUS:
    bits: '1.7-1.0'
    type: 'enum'
    values:
      0x01:
        en: 'Done'
      0x02:
        en: 'Failed'
      0x03:
        en: 'Pending'
"""

SELFTEST_IOCTL_YAML = """ioctl: 0x24
name: 'AIR_CONDITIONING_RELAY'
controls:
  0x00:
    en: 'Return control to the ECU'
    fr: 'Rendre la main au calculateur'
  0x01:
    en: 'Activate relay'
params:
  CONTROL_PARAMETER:
    bits: '1.7-1.0'
    type: 'enum'
results:
  ACTUATOR_TEST:
    bits: '1.7-1.0'
    type: 'enum'
    values:
      0x01:
        en: 'Running'
      0x02:
        en: 'Stopped'
tests:
  - display_name:
      en: 'Relay test'
    max_duration_ms: 10000
"""

SELFTEST_DID_MALFORMED_YAML = """did: 0x9999
name: 'BAD'
display_name:
  en: 'unterminated quote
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
        (root / "diag" / "AEE2004.full" / "BSI" / "BSI_KILO").mkdir(parents=True)
        (root / "diag" / "AEE2004.full" / "BSI" / "BSI_KILO" / "ecu.yml").write_text(
            SELFTEST_ECU_YAML, encoding="utf-8"
        )
        (root / "diag" / "FIAT.full" / "ABS" / "ABS80").mkdir(parents=True)
        (root / "diag" / "FIAT.full" / "ABS" / "ABS80" / "ecu.yml").write_text(
            SELFTEST_ECU_MINIMAL_YAML, encoding="utf-8"
        )
        (root / "diag" / "TOYOTA.full" / "BAD" / "BROKEN").mkdir(parents=True)
        (root / "diag" / "TOYOTA.full" / "BAD" / "BROKEN" / "ecu.yml").write_text(
            SELFTEST_ECU_MALFORMED_YAML, encoding="utf-8"
        )
        diag_bsi = root / "diag" / "AEE2004.full" / "BSI" / "BSI_KILO"
        for category, filename, content in (
            ("dids", "0021.yml", SELFTEST_DID_YAML),
            ("lids", "80.yml", SELFTEST_LID_YAML),
            ("routines", "B9_LID.yml", SELFTEST_ROUTINE_YAML),
            ("ioctls", "24_LID.yml", SELFTEST_IOCTL_YAML),
        ):
            (diag_bsi / category).mkdir(parents=True)
            (diag_bsi / category / filename).write_text(content, encoding="utf-8")
        diag_bad = root / "diag" / "TOYOTA.full" / "BAD" / "BROKEN" / "dids"
        diag_bad.mkdir(parents=True)
        (diag_bad / "9999.yml").write_text(
            SELFTEST_DID_MALFORMED_YAML, encoding="utf-8"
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

        ecu = summary["ecu"]
        assert ecu["schema"] == ECU_SCHEMA, ecu
        assert ecu["license"] == "Apache-2.0", ecu
        assert ecu["vehicle_verified"] is False, ecu
        assert ecu["read_only"] is True, ecu
        assert ecu["files_found"] == 3, ecu
        assert ecu["files_converted"] == 2, ecu
        assert ecu["files_skipped_malformed"] == 1, ecu
        assert ecu["malformed_lines"] >= 1, ecu
        assert any(
            s["path"] == "ecu/TOYOTA.full/BAD/BROKEN/ecu.yml"
            for s in ecu["malformed_samples"]
        ), ecu["malformed_samples"]
        assert ecu["ecus"] == 2, ecu
        assert ecu["total_variants"] == 3, ecu
        assert ecu["unique_parts"] == 3, ecu
        assert ecu["platform_ecus"] == {"AEE2004.full": 1, "FIAT.full": 1}, ecu
        assert ecu["platforms"]["AEE2004.full"]["variants"] == 2, ecu
        assert ecu["protocols"] == {"KWP-PSA2000": 1, "UDS": 2}, ecu
        assert ecu["outputs"] == [
            "ecu/AEE2004.full.json",
            "ecu/FIAT.full.json",
        ], ecu["outputs"]
        assert not (out / "ecu" / "TOYOTA.full.json").exists()

        bsi_payload = json.loads(
            (out / "ecu" / "AEE2004.full.json").read_text(encoding="utf-8")
        )
        assert bsi_payload["schema"] == ECU_SCHEMA
        assert bsi_payload["license"] == "Apache-2.0"
        assert bsi_payload["vehicle_verified"] is False
        assert len(bsi_payload["ecus"]) == 1
        bsi = bsi_payload["ecus"][0]
        assert bsi["platform"] == "AEE2004.full", bsi
        assert bsi["source_file"] == "AEE2004.full/BSI/BSI_KILO/ecu.yml", bsi
        assert bsi["node"] == "BSI" and bsi["model"] == "BSI_KILO", bsi
        assert bsi["vehicle_verified"] is False and bsi["license"] == "Apache-2.0"
        assert bsi["display_name"]["en"] == "Body system interface (BSI)", bsi
        assert bsi["protocols"] == ["KWP-PSA2000", "UDS"], bsi
        assert bsi["cars"] == ["T3", "D2"], bsi
        assert len(bsi["addressing"]) == 2, bsi["addressing"]
        assert bsi["addressing"][1]["bus"] == "HS.IS", bsi["addressing"]
        assert bsi["addressing"][0]["comment"]["en"] == "Through the gateway"
        assert bsi["services"] == ["0x10", "0x21", "0x27", "0x3E"], bsi
        assert bsi["security_access"][0]["level"] == "0x83"
        assert bsi["security_access"][0]["algorithm"] == "PSA_SEED_KEY"
        assert bsi["security_access"][0]["key"] == "0A2D"
        assert bsi["tester_present"] == {"request": "3E", "period_ms": 1000}, bsi
        assert bsi["identification"]["request"] == "21 80"
        assert bsi["identification"]["part_number"] == "8.7-12.0"
        assert bsi["identification"]["comment"]["en"] == (
            "Part number in bytes with 'quoted' text"
        )
        assert bsi["sessions"] == [
            {"id": "0x81", "name": {"en": "Default session / end of diagnostic"}},
            {"id": "0xC0", "name": {"en": "PSA diagnostic session"}},
        ], bsi["sessions"]
        assert bsi["resets"] == [
            {"id": "0xB0", "name": {"en": "Reset 0xB0"}},
        ], bsi["resets"]
        assert bsi["variants"]["T3_V1"] == {
            "parts": ["9639587680"], "cars": ["T3"],
        }, bsi["variants"]
        assert bsi["variants"]["T3_V2"]["comment"]["en"] == "Second hardware variant"
        assert bsi["comment"]["en"] == "Fixture ECU note"

        diag = summary["diag"]
        assert diag["schema"] == DIAG_SCHEMA, diag
        assert diag["license"] == "Apache-2.0", diag
        assert diag["vehicle_verified"] is False, diag
        assert diag["read_only"] is True, diag
        assert diag["files_found"] == 5, diag
        assert diag["files_converted"] == 4, diag
        assert diag["files_failed"] == 0, diag
        assert diag["files_skipped_malformed"] == 1, diag
        assert diag["malformed_lines"] >= 1, diag
        assert diag["total_records"] == 4, diag
        assert any(
            sample["path"] == "diag/TOYOTA.full/BAD/BROKEN/dids/9999.yml"
            for sample in diag["malformed_samples"]
        ), diag["malformed_samples"]
        assert diag["outputs"] == [
            "diag/dids.json",
            "diag/ioctls.json",
            "diag/lids.json",
            "diag/routines.json",
        ], diag["outputs"]
        cats = diag["categories"]
        assert cats["dids"]["files_found"] == 2, cats["dids"]
        assert cats["dids"]["files_converted"] == 1, cats["dids"]
        assert cats["dids"]["files_skipped_malformed"] == 1, cats["dids"]
        assert cats["dids"]["param_count"] == 1, cats["dids"]
        assert cats["dids"]["value_count"] == 2, cats["dids"]
        assert cats["lids"]["records"] == 1, cats["lids"]
        assert cats["routines"]["records"] == 1, cats["routines"]
        assert cats["ioctls"]["records"] == 1, cats["ioctls"]

        dids_payload = json.loads((out / "diag" / "dids.json").read_text(encoding="utf-8"))
        assert dids_payload["schema"] == DIAG_SCHEMA
        assert dids_payload["category"] == "dids"
        assert dids_payload["license"] == "Apache-2.0"
        assert dids_payload["vehicle_verified"] is False
        assert dids_payload["read_only"] is True
        assert dids_payload["counts_by_platform"] == {"AEE2004.full": 1}
        assert len(dids_payload["records"]) == 1
        did = dids_payload["records"][0]
        assert did["platform"] == "AEE2004.full", did
        assert did["node"] == "BSI" and did["model"] == "BSI_KILO", did
        assert did["path"] == "AEE2004.full/BSI/BSI_KILO", did
        assert did["source_file"] == "AEE2004.full/BSI/BSI_KILO/dids/0021.yml", did
        assert did["code"] == "0x0021" and did["name"] == "VEHICLE_MILEAGE", did
        assert did["display_name_en"] == "Vehicle mileage", did
        assert did["display_name_fr"] == "Kilométrage du véhicule", did
        assert did["kind"] == "live" and did["access"] == "read", did
        assert did["length"] == 2, did
        assert did["param_count"] == 1 and did["value_count"] == 2, did
        assert did["result_count"] == 0 and did["test_count"] == 0, did
        assert did["license"] == "Apache-2.0" and did["vehicle_verified"] is False
        assert "control" not in did and "controls" not in did

        lids_payload = json.loads((out / "diag" / "lids.json").read_text(encoding="utf-8"))
        lid = lids_payload["records"][0]
        assert lid["code"] == "0x80" and lid["kind"] == "identification", lid
        assert lid["display_name_fr"] == "Identification du calculateur", lid
        assert lid["display_name_en"] == "Identification du calculateur", lid
        assert lid["length"] == 3 and lid["value_count"] == 0, lid

        routines_payload = json.loads(
            (out / "diag" / "routines.json").read_text(encoding="utf-8")
        )
        routine = routines_payload["records"][0]
        assert routine["code"] == "0xB9" and routine["name"] == "ROUTINE_B9"
        assert routine["control"] == ["start", "stop"], routine
        assert routine["display_name_en"] == "Routine B9", routine
        assert routine["param_count"] == 1 and routine["result_count"] == 1, routine
        assert routine["value_count"] == 3, routine
        assert "kind" not in routine and "access" not in routine

        ioctls_payload = json.loads(
            (out / "diag" / "ioctls.json").read_text(encoding="utf-8")
        )
        ioctl = ioctls_payload["records"][0]
        assert ioctl["code"] == "0x24" and ioctl["name"] == "AIR_CONDITIONING_RELAY"
        assert ioctl["display_name_en"] == "AIR_CONDITIONING_RELAY", ioctl
        assert ioctl["display_name_fr"] == "AIR_CONDITIONING_RELAY", ioctl
        assert ioctl["controls"]["0x00"]["en"] == "Return control to the ECU"
        assert ioctl["controls"]["0x00"]["fr"] == "Rendre la main au calculateur"
        assert ioctl["controls"]["0x01"]["en"] == "Activate relay"
        assert ioctl["param_count"] == 1 and ioctl["result_count"] == 1, ioctl
        assert ioctl["value_count"] == 2 and ioctl["test_count"] == 1, ioctl

        # Compact deterministic aggregate output.
        raw_diag = (out / "diag" / "dids.json").read_bytes()
        assert raw_diag.endswith(b"\n") and raw_diag.count(b"\n") == 1
        assert b'": ' not in raw_diag and b", " not in raw_diag

        # Compact deterministic output: one line per platform file, no spaces
        # around separators, and byte-identical on a second run.
        raw_payload = (out / "ecu" / "AEE2004.full.json").read_bytes()
        assert raw_payload.endswith(b"\n") and raw_payload.count(b"\n") == 1
        assert b'": ' not in raw_payload and b", " not in raw_payload
        convert(root, out)
        assert (out / "ecu" / "AEE2004.full.json").read_bytes() == raw_payload
        assert (out / "diag" / "dids.json").read_bytes() == raw_diag
        assert json.loads((out / "summary.json").read_text(encoding="utf-8"))[
            "diag"
        ]["total_records"] == 4

        # Direct parser robustness: BOM, CRLF, double quotes and inline list.
        parsed, errs = parse_ecu_yaml(
            "\ufeffnode: \"N\"\r\nmodel: 'M'\r\ndisplay_name:\r\n"
            "  en: \"Line\\nwith comma, and \\\"quote\\\"\"\r\n"
            "protocols: [\"UDS\", 'KWP-PSA2000']\r\n"
        )
        assert errs == [], errs
        assert parsed["node"] == "N"
        assert parsed["display_name"]["en"] == 'Line\nwith comma, and "quote"'
        assert parsed["protocols"] == ["UDS", "KWP-PSA2000"]

        # Parser/malformed reports: tabs, duplicate keys, bad list items.
        bad_docs = [
            "node:\n\t'model': 'X'\n",
            "a: 1\na: 2\n",
            "a: [1, ]\n",
            "a: {'x': 1}\n",
            "a: 'unterminated\n",
            "a:\n  - b: 1\n    c\n",
        ]
        for bad in bad_docs:
            parsed_bad, errors = parse_ecu_yaml(bad)
            assert parsed_bad is None and errors, bad
        assert parse_ecu_yaml("").__getitem__(1)
        # Schema validation rejects unknown keys/missing required fields.
        bad_record, schema_errors = _normalize_ecu(
            {"node": "N", "model": "M", "display_name": {"en": "x"},
             "protocols": ["UDS"], "bogus": 1},
            "p/N/M/ecu.yml", "p",
        )
        assert bad_record is None and any("unknown top-level" in e for e in schema_errors)
        bad_record, schema_errors = _normalize_ecu(
            {"node": "N", "model": "M", "display_name": {"en": "x"},
             "protocols": []},
            "p/N/M/ecu.yml", "p",
        )
        assert bad_record is None and schema_errors
        print("import_psa_re selftest: OK")
    return 0


def main(argv=None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--root", default=DEFAULT_ROOT, help="PSA-RE repo root")
    parser.add_argument("--out", default=DEFAULT_OUT, help="parsed output root")
    parser.add_argument("--selftest", action="store_true", help="run fixture self-test")
    parser.add_argument(
        "--ecus",
        action="store_true",
        help="convert ecu.yml metadata too (default; flag kept for explicitness)",
    )
    parser.add_argument(
        "--diag",
        action="store_true",
        help="convert diag {dids,lids,routines,ioctls} YAML too (default; flag kept for explicitness)",
    )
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
        ecu = summary["ecu"]
        print(
            f"PSA-RE -> {args.out}: files={summary['files_scanned']} "
            f"failed={summary['files_failed']} raw={summary['raw_codes_seen']} "
            f"unique_union={summary['unique_codes_union']} ({mans})"
        )
        print(
            f"PSA-RE ECU -> {args.out}: files={ecu['files_converted']} "
            f"ecus={ecu['ecus']} platforms={len(ecu['platforms'])} "
            f"variants={ecu['total_variants']} unique_parts={ecu['unique_parts']} "
            f"malformed_lines={ecu['malformed_lines']}"
        )
        diag = summary["diag"]
        diag_counts = " ".join(
            f"{category}={diag['categories'][category]['records']}"
            for category in DIAG_CATEGORIES
        )
        print(
            f"PSA-RE DIAG -> {args.out}: files={diag['files_converted']} "
            f"records={diag['total_records']} ({diag_counts}) "
            f"malformed_lines={diag['malformed_lines']}"
        )
        if summary["files_failed"] or ecu["files_failed"] or diag["files_failed"]:
            print("warning: some files failed to read", file=sys.stderr)
    return (
        0
        if summary["files_failed"] == 0
        and summary["ecu"]["files_failed"] == 0
        and summary["diag"]["files_failed"] == 0
        else 1
    )


if __name__ == "__main__":
    raise SystemExit(main())
