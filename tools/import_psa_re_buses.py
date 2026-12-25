#!/usr/bin/env python3
"""Convert the local prototux/PSA-RE bus frames and topology corpus to JSON.

The upstream repository (Apache-2.0) stores frame definitions as small YAML
files under ``data/stellantis/psa-re/buses/<architecture>.<variant>/<bus>/``
and architecture/node/car metadata in ``architectures.yml``, ``nodes/*.yml``
and ``cars/*.yml``.  This stdlib-only converter reads the restricted YAML
subset used there and writes deterministic JSON under
``data/stellantis/psa-re-parsed/``:

* ``buses/<platform>.json`` — one compact one-line document per platform
  (``openlaunch.psa_re_buses_import.v1``): frames with platform/bus/source
  path/id/name/type/length/comment/observations/periodicity/senders/receivers/
  signals (including values/mux/alternatives and the bus-specific blocks),
  plus counts, source files and malformed accounting.
* ``buses-summary.json`` — aggregate counts across platforms/buses/types and
  provenance/malformed accounting.
* ``topology.json`` — architectures/variants/networks, nodes per platform
  and cars/versions/codes (``openlaunch.psa_re_topology_import.v1``) with
  counts, source files and malformed accounting.

The converter never modifies upstream files.  Generated output stays under
gitignored ``data/``; all records are reference-only metadata with
``vehicle_verified: false`` and Apache-2.0 provenance.

Usage:
  python3 tools/import_psa_re_buses.py
  python3 tools/import_psa_re_buses.py --root data/stellantis/psa-re \\
      --out data/stellantis/psa-re-parsed
  python3 tools/import_psa_re_buses.py --selftest
"""
from __future__ import annotations

import argparse
import json
import math
import re
import sys
import tempfile
from collections import Counter
from pathlib import Path

BUS_SCHEMA = "openlaunch.psa_re_buses_import.v1"
BUS_SUMMARY_SCHEMA = "openlaunch.psa_re_buses_summary.v1"
TOPOLOGY_SCHEMA = "openlaunch.psa_re_topology_import.v1"
DEFAULT_ROOT = "data/stellantis/psa-re"
DEFAULT_OUT = "data/stellantis/psa-re-parsed"
LICENSE = "Apache-2.0"
SOURCE = "prototux/PSA-RE"

LANG_RE = re.compile(r"^[a-z]{2}(?:-[A-Z]{2})?$")
BITS_RE = re.compile(r"^[1-9][0-9]*\.[0-7](?:-(?:[1-9][0-9]*\.[0-7]|n))?$")
PERIODICITY_RE = re.compile(r"^(?:[0-9]+ms|trigger|request)$")
VALUE_KEY_RE = re.compile(r"^(?:0x[0-9A-Fa-f]+|[0-9]+)$")
YEARS_RE = re.compile(r"^[0-9]{4}(?:-([0-9]{4})?)?$")
INT_RE = re.compile(r"^[+-]?(?:0[xX][0-9A-Fa-f]+|[0-9]+)$")
NUMBER_RE = re.compile(
    r"^[+-]?(?:(?:0[xX][0-9A-Fa-f]+)|(?:\d+(?:\.\d*)?|\.\d+)(?:[eE][+-]?\d+)?)$"
)
FRAME_TYPES = {"can", "can-tp", "van", "lin"}
SIGNAL_TYPES = {
    "uint", "sint", "bool", "enum", "bcd", "str", "bytes", "float",
    "uint8", "uint16", "uint24", "int8", "int16", "int24",
}
BYTE_ORDERS = {"big_endian", "little_endian"}
ISOTP_ADDRESSING = {"normal", "extended", "mixed"}
VAN_ACCESS = {"write", "read", "read-write"}
VAN_REPLY = {"none", "in-frame", "deferred"}
LIN_CHECKSUM = {"classic", "enhanced"}
LIN_FRAME_TYPES = {"unconditional", "event_triggered", "sporadic", "diagnostic"}
ARCH_STATUS = {"documented", "partial", "todo"}
DIAG_PROTOCOLS = {"KWP2000", "KWP-PSA2000", "UDS", "EOBD"}


# ---------------------------------------------------------------------------
# Restricted YAML reader (stdlib only, block maps/lists + inline lists)
# ---------------------------------------------------------------------------

class _YamlError(ValueError):
    def __init__(self, line, message):
        super().__init__(f"line {line}: {message}")
        self.line = line


class _SchemaError(ValueError):
    pass


def _schema_error(field: str, message: str):
    raise _SchemaError(f"{field}: {message}")


def _read_text(path: Path) -> str:
    data = path.read_bytes()
    for enc in ("utf-8-sig", "cp1252", "latin-1"):
        try:
            return data.decode(enc)
        except UnicodeDecodeError:
            continue
    return data.decode("utf-8", errors="replace")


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
    if value in ("|", ">", "|-", ">-", "|+", ">+"):
        raise _YamlError(line, "block scalars are not supported")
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


def _tokenize_yaml(text: str):
    tokens = []
    errors = []
    if text.startswith("\ufeff"):
        text = text[1:]
    for line_no, raw in enumerate(text.splitlines(), 1):
        raw = raw.rstrip("\r\n")
        leading = raw[:len(raw) - len(raw.lstrip(" \t"))]
        if "\t" in leading:
            errors.append({
                "line": line_no,
                "error": "tab indentation",
                "text": raw[:120],
            })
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


class _YamlParser:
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
                if (
                    nxt is not None
                    and nxt["indent"] == item_indent
                    and not nxt["content"].startswith("-")
                ):
                    more = self.parse_map(item_indent)
                    for k2, v2 in more.items():
                        if k2 in item:
                            raise _YamlError(
                                tok["line"], f"duplicate key {k2!r} in list item"
                            )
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


def parse_yaml(text: str):
    """Parse one restricted YAML document -> ``(data_or_none, errors)``."""
    tokens, errors = _tokenize_yaml(text)
    if errors:
        return None, errors
    parser = _YamlParser(tokens)
    try:
        data = parser.parse_root()
    except _YamlError as exc:
        return None, [{"line": exc.line, "error": str(exc)}]
    return data, []


# ---------------------------------------------------------------------------
# Scalar / schema normalization helpers
# ---------------------------------------------------------------------------

def _mapping(value, field: str) -> dict:
    if not isinstance(value, dict):
        _schema_error(field, "expected a mapping")
    return value


def _list(value, field: str) -> list:
    if not isinstance(value, list):
        _schema_error(field, "expected a list")
    return value


def _string(value, field: str) -> str:
    if not isinstance(value, str) or not value.strip():
        _schema_error(field, "expected a non-empty string")
    return value.strip()


def _optional_string(value, field: str):
    if value is None:
        return None
    return _string(value, field)


def _string_list(value, field: str, allow_empty: bool = True) -> list[str]:
    items = _list(value, field)
    out = []
    for idx, item in enumerate(items):
        out.append(_string(item, f"{field}[{idx}]"))
    if not out and not allow_empty:
        _schema_error(field, "expected at least one item")
    return out


def _bool(value, field: str) -> bool:
    if isinstance(value, bool):
        return value
    if isinstance(value, str):
        lowered = value.strip().lower()
        if lowered == "true":
            return True
        if lowered == "false":
            return False
    _schema_error(field, "expected a boolean")


def _int(value, field: str, minimum: int | None = None) -> int:
    if isinstance(value, bool):
        _schema_error(field, "expected an integer")
    if isinstance(value, int):
        number = value
    elif isinstance(value, str) and INT_RE.fullmatch(value.strip()):
        token = value.strip()
        number = int(token, 16) if token.lower().startswith(("0x", "+0x", "-0x")) else int(token, 10)
    else:
        _schema_error(field, "expected an integer")
    if minimum is not None and number < minimum:
        _schema_error(field, f"expected integer >= {minimum}")
    return number


def _number(value, field: str):
    if isinstance(value, bool):
        _schema_error(field, "expected a number")
    if isinstance(value, (int, float)):
        number = float(value) if isinstance(value, float) else value
    elif isinstance(value, str) and NUMBER_RE.fullmatch(value.strip()):
        token = value.strip()
        if token.lower().startswith(("0x", "+0x", "-0x")):
            number = int(token, 16)
        elif any(ch in token for ch in ".eE"):
            number = float(token)
        else:
            number = int(token, 10)
    else:
        _schema_error(field, "expected a number")
    if isinstance(number, float) and not math.isfinite(number):
        _schema_error(field, "number must be finite")
    return number


def _hex_string(value, field: str) -> str:
    return f"0x{_int(value, field, 0):X}"


def _localized(value, field: str) -> dict:
    mapping = _mapping(value, field)
    if not mapping:
        _schema_error(field, "empty language mapping")
    out = {}
    for lang, text in mapping.items():
        if not isinstance(lang, str) or not LANG_RE.fullmatch(lang):
            _schema_error(field, f"invalid language key {lang!r}")
        out[lang] = _string(text, f"{field}.{lang}")
    return out


def _validate_unknown(mapping: dict, allowed: set[str], field: str) -> None:
    unknown = sorted(str(k) for k in mapping if k not in allowed)
    if unknown:
        _schema_error(field, f"unknown key(s): {', '.join(unknown)}")


def _periodicity(value, field: str) -> list[str]:
    items = _string_list(value, field, allow_empty=False)
    for idx, item in enumerate(items):
        if not PERIODICITY_RE.fullmatch(item):
            _schema_error(f"{field}[{idx}]", f"invalid periodicity {item!r}")
    return items


def _years(value, field: str) -> str:
    text = _string(value, field)
    if not YEARS_RE.fullmatch(text):
        _schema_error(field, f"invalid years {text!r}")
    return text


def _value_table(value, field: str) -> dict:
    mapping = _mapping(value, field)
    out = {}
    for key, entry in mapping.items():
        if not isinstance(key, str) or not VALUE_KEY_RE.fullmatch(key):
            _schema_error(field, f"invalid value table key {key!r}")
        entry_map = _mapping(entry, f"{field}.{key}")
        normalized = {}
        for k, v in entry_map.items():
            if k == "unused":
                normalized["unused"] = _bool(v, f"{field}.{key}.unused")
            elif isinstance(k, str) and LANG_RE.fullmatch(k):
                normalized[k] = _string(v, f"{field}.{key}.{k}")
            else:
                _schema_error(f"{field}.{key}", f"unsupported value entry key {k!r}")
        if not normalized:
            _schema_error(f"{field}.{key}", "empty value entry")
        if "unused" not in normalized and "en" not in normalized and not any(
            LANG_RE.fullmatch(k) for k in normalized
        ):
            _schema_error(f"{field}.{key}", "value entry needs text or unused")
        out[key] = normalized
    return out


def _invalid(value, field: str):
    if value is None:
        return None
    if isinstance(value, list):
        return [_int(item, f"{field}[{idx}]", 0) for idx, item in enumerate(value)]
    return _int(value, field, 0)


def _signal_alternative(value, field: str) -> dict:
    raw = _mapping(value, field)
    allowed = {
        "note", "bits", "unused", "comment", "type", "factor", "offset",
        "min", "max", "units", "invalid", "default", "values",
    }
    _validate_unknown(raw, allowed, field)
    if "note" not in raw:
        _schema_error(field, "missing 'note'")
    out = {"note": _localized(raw["note"], f"{field}.note")}
    if "bits" in raw:
        bits = _string(raw["bits"], f"{field}.bits")
        if not BITS_RE.fullmatch(bits):
            _schema_error(f"{field}.bits", f"invalid bit range {bits!r}")
        out["bits"] = bits
    if "unused" in raw:
        out["unused"] = _bool(raw["unused"], f"{field}.unused")
    if "comment" in raw:
        out["comment"] = _localized(raw["comment"], f"{field}.comment")
    if "type" in raw:
        signal_type = _string(raw["type"], f"{field}.type")
        if signal_type not in SIGNAL_TYPES:
            _schema_error(f"{field}.type", f"unsupported signal type {signal_type!r}")
        out["type"] = signal_type
    for key in ("factor", "offset", "min", "max"):
        if key in raw:
            out[key] = _number(raw[key], f"{field}.{key}")
    if "units" in raw:
        out["units"] = None if raw["units"] is None else _string(raw["units"], f"{field}.units")
    if "invalid" in raw:
        invalid = _invalid(raw["invalid"], f"{field}.invalid")
        if invalid is not None:
            out["invalid"] = invalid
    if "default" in raw:
        out["default"] = _int(raw["default"], f"{field}.default", 0)
    if "values" in raw:
        out["values"] = _value_table(raw["values"], f"{field}.values")
    return out


def _normalize_signal(value, field: str) -> dict:
    raw = _mapping(value, field)
    allowed = {
        "bits", "unused", "alt_names", "comment", "type", "signed",
        "factor", "resolution", "offset", "min", "max", "units", "invalid",
        "default", "values", "mux_selector", "mux", "alternatives",
        "receivers", "byte_order",
    }
    _validate_unknown(raw, allowed, field)
    if "bits" not in raw:
        _schema_error(field, "missing 'bits'")
    bits = _string(raw["bits"], f"{field}.bits")
    if not BITS_RE.fullmatch(bits):
        _schema_error(f"{field}.bits", f"invalid bit range {bits!r}")
    out = {"bits": bits}
    if "unused" in raw:
        out["unused"] = _bool(raw["unused"], f"{field}.unused")
    if "alt_names" in raw:
        out["alt_names"] = _string_list(raw["alt_names"], f"{field}.alt_names")
    if "comment" in raw:
        out["comment"] = _localized(raw["comment"], f"{field}.comment")
    if "type" in raw:
        signal_type = _string(raw["type"], f"{field}.type")
        if signal_type not in SIGNAL_TYPES:
            _schema_error(f"{field}.type", f"unsupported signal type {signal_type!r}")
        out["type"] = signal_type
    if "signed" in raw:
        out["signed"] = _bool(raw["signed"], f"{field}.signed")
    for key in ("factor", "offset", "min", "max"):
        if key in raw:
            out[key] = _number(raw[key], f"{field}.{key}")
    if "resolution" in raw:
        value = raw["resolution"]
        out["resolution"] = None if value is None else _number(value, f"{field}.resolution")
    if "units" in raw:
        out["units"] = None if raw["units"] is None else _string(raw["units"], f"{field}.units")
    if "invalid" in raw:
        invalid = _invalid(raw["invalid"], f"{field}.invalid")
        if invalid is not None:
            out["invalid"] = invalid
    if "default" in raw:
        out["default"] = _int(raw["default"], f"{field}.default", 0)
    if "values" in raw:
        out["values"] = _value_table(raw["values"], f"{field}.values")
    if "mux_selector" in raw:
        out["mux_selector"] = _bool(raw["mux_selector"], f"{field}.mux_selector")
    if "mux" in raw:
        mux_raw = _mapping(raw["mux"], f"{field}.mux")
        _validate_unknown(mux_raw, {"selector", "values"}, f"{field}.mux")
        if "selector" not in mux_raw or "values" not in mux_raw:
            _schema_error(f"{field}.mux", "requires 'selector' and 'values'")
        selector = _string(mux_raw["selector"], f"{field}.mux.selector")
        values = [
            _int(item, f"{field}.mux.values[{idx}]", 0)
            for idx, item in enumerate(
                _list(mux_raw["values"], f"{field}.mux.values")
            )
        ]
        if not values:
            _schema_error(f"{field}.mux.values", "expected at least one value")
        out["mux"] = {"selector": selector, "values": values}
    if "alternatives" in raw:
        out["alternatives"] = [
            _signal_alternative(item, f"{field}.alternatives[{idx}]")
            for idx, item in enumerate(
                _list(raw["alternatives"], f"{field}.alternatives")
            )
        ]
    if "receivers" in raw:
        out["receivers"] = _string_list(raw["receivers"], f"{field}.receivers")
    if "byte_order" in raw:
        byte_order = _string(raw["byte_order"], f"{field}.byte_order")
        if byte_order not in BYTE_ORDERS:
            _schema_error(f"{field}.byte_order", f"unsupported byte order {byte_order!r}")
        out["byte_order"] = byte_order
    return out


def _normalize_signals(value, field: str) -> dict:
    mapping = _mapping(value, field)
    if not mapping:
        _schema_error(field, "signal map must not be empty")
    out = {}
    for name, signal in mapping.items():
        if not isinstance(name, str) or not name.strip():
            _schema_error(field, f"invalid signal name {name!r}")
        out[name.strip()] = _normalize_signal(signal, f"{field}.{name}")
    return out


def _normalize_isotp(value, field: str) -> dict:
    raw = _mapping(value, field)
    allowed = {
        "flow_control_id", "addressing", "address", "padding", "block_size",
        "st_min", "functional",
    }
    _validate_unknown(raw, allowed, field)
    out = {}
    if "flow_control_id" in raw:
        out["flow_control_id"] = _hex_string(raw["flow_control_id"], f"{field}.flow_control_id")
    if "addressing" in raw:
        addressing = _string(raw["addressing"], f"{field}.addressing")
        if addressing not in ISOTP_ADDRESSING:
            _schema_error(f"{field}.addressing", f"unsupported addressing {addressing!r}")
        out["addressing"] = addressing
    if "address" in raw:
        out["address"] = _hex_string(raw["address"], f"{field}.address")
    if "padding" in raw:
        out["padding"] = (
            None if raw["padding"] is None
            else _int(raw["padding"], f"{field}.padding", 0)
        )
    if "block_size" in raw:
        out["block_size"] = _int(raw["block_size"], f"{field}.block_size", 0)
    if "st_min" in raw:
        out["st_min"] = _int(raw["st_min"], f"{field}.st_min", 0)
    if "functional" in raw:
        out["functional"] = _bool(raw["functional"], f"{field}.functional")
    return out


def _normalize_van(value, field: str) -> dict:
    raw = _mapping(value, field)
    allowed = {"access", "ack", "rtr", "reply", "requested_by"}
    _validate_unknown(raw, allowed, field)
    if "access" not in raw:
        _schema_error(field, "missing 'access'")
    access = _string(raw["access"], f"{field}.access")
    if access not in VAN_ACCESS:
        _schema_error(f"{field}.access", f"unsupported access {access!r}")
    out = {"access": access}
    if "ack" in raw:
        out["ack"] = _bool(raw["ack"], f"{field}.ack")
    if "rtr" in raw:
        out["rtr"] = _bool(raw["rtr"], f"{field}.rtr")
    if "reply" in raw:
        reply = _string(raw["reply"], f"{field}.reply")
        if reply not in VAN_REPLY:
            _schema_error(f"{field}.reply", f"unsupported reply {reply!r}")
        out["reply"] = reply
    if "requested_by" in raw:
        out["requested_by"] = _string_list(raw["requested_by"], f"{field}.requested_by")
    return out


def _normalize_lin(value, field: str) -> dict:
    raw = _mapping(value, field)
    allowed = {"protected_id", "checksum", "frame_type", "master"}
    _validate_unknown(raw, allowed, field)
    out = {}
    if "protected_id" in raw:
        out["protected_id"] = _hex_string(raw["protected_id"], f"{field}.protected_id")
    if "checksum" in raw:
        checksum = _string(raw["checksum"], f"{field}.checksum")
        if checksum not in LIN_CHECKSUM:
            _schema_error(f"{field}.checksum", f"unsupported checksum {checksum!r}")
        out["checksum"] = checksum
    if "frame_type" in raw:
        frame_type = _string(raw["frame_type"], f"{field}.frame_type")
        if frame_type not in LIN_FRAME_TYPES:
            _schema_error(f"{field}.frame_type", f"unsupported frame_type {frame_type!r}")
        out["frame_type"] = frame_type
    if "master" in raw:
        out["master"] = _string(raw["master"], f"{field}.master")
    return out


def _frame_alternative(value, field: str) -> dict:
    raw = _mapping(value, field)
    allowed = {
        "note", "length", "length_min", "comment", "periodicity", "senders",
        "receivers", "signals",
    }
    _validate_unknown(raw, allowed, field)
    if "note" not in raw:
        _schema_error(field, "missing 'note'")
    out = {"note": _localized(raw["note"], f"{field}.note")}
    if "length" in raw:
        out["length"] = _int(raw["length"], f"{field}.length", 0)
    if "length_min" in raw:
        out["length_min"] = _int(raw["length_min"], f"{field}.length_min", 0)
    if "comment" in raw:
        out["comment"] = _localized(raw["comment"], f"{field}.comment")
    if "periodicity" in raw:
        out["periodicity"] = _periodicity(raw["periodicity"], f"{field}.periodicity")
    if "senders" in raw:
        out["senders"] = _string_list(raw["senders"], f"{field}.senders")
    if "receivers" in raw:
        out["receivers"] = _string_list(raw["receivers"], f"{field}.receivers")
    if "signals" in raw:
        out["signals"] = _normalize_signals(raw["signals"], f"{field}.signals")
    return out


def _normalize_frame(
    raw, rel_path: str, platform: str, bus: str
) -> dict:
    value = _mapping(raw, rel_path)
    allowed = {
        "id", "name", "alt_names", "type", "extended", "length", "length_min",
        "comment", "observations", "periodicity", "senders", "receivers",
        "isotp", "van", "lin", "signals", "alternatives",
    }
    _validate_unknown(value, allowed, rel_path)
    for key in ("id", "name", "type", "signals"):
        if key not in value:
            _schema_error(rel_path, f"missing required key '{key}'")
    out = {
        "platform": platform,
        "bus": bus,
        "source_file": rel_path,
        "license": LICENSE,
        "vehicle_verified": False,
        "id": _hex_string(value["id"], f"{rel_path}.id"),
        "name": _string(value["name"], f"{rel_path}.name"),
    }
    frame_type = _string(value["type"], f"{rel_path}.type")
    if frame_type not in FRAME_TYPES:
        _schema_error(f"{rel_path}.type", f"unsupported frame type {frame_type!r}")
    out["type"] = frame_type
    if "alt_names" in value:
        out["alt_names"] = _string_list(value["alt_names"], f"{rel_path}.alt_names")
    if "extended" in value:
        out["extended"] = _bool(value["extended"], f"{rel_path}.extended")
    if "length" in value:
        out["length"] = _int(value["length"], f"{rel_path}.length", 0)
    if "length_min" in value:
        out["length_min"] = _int(value["length_min"], f"{rel_path}.length_min", 0)
    if "comment" in value:
        out["comment"] = _localized(value["comment"], f"{rel_path}.comment")
    if "observations" in value:
        out["observations"] = _localized(
            value["observations"], f"{rel_path}.observations"
        )
    if "periodicity" in value:
        out["periodicity"] = _periodicity(
            value["periodicity"], f"{rel_path}.periodicity"
        )
    if "senders" in value:
        out["senders"] = _string_list(value["senders"], f"{rel_path}.senders")
    if "receivers" in value:
        out["receivers"] = _string_list(value["receivers"], f"{rel_path}.receivers")
    if "isotp" in value:
        out["isotp"] = _normalize_isotp(value["isotp"], f"{rel_path}.isotp")
    if "van" in value:
        out["van"] = _normalize_van(value["van"], f"{rel_path}.van")
    if "lin" in value:
        out["lin"] = _normalize_lin(value["lin"], f"{rel_path}.lin")
    out["signals"] = _normalize_signals(value["signals"], f"{rel_path}.signals")
    if "alternatives" in value:
        out["alternatives"] = [
            _frame_alternative(item, f"{rel_path}.alternatives[{idx}]")
            for idx, item in enumerate(
                _list(value["alternatives"], f"{rel_path}.alternatives")
            )
        ]
    return out


# ---------------------------------------------------------------------------
# Topology normalization
# ---------------------------------------------------------------------------

def _normalize_bus_def(value, field: str) -> dict:
    raw = _mapping(value, field)
    _validate_unknown(raw, {"protocol", "bitrate", "display_name", "comment"}, field)
    if "protocol" not in raw:
        _schema_error(field, "missing 'protocol'")
    out = {"protocol": _string(raw["protocol"], f"{field}.protocol")}
    if "bitrate" in raw:
        out["bitrate"] = _number(raw["bitrate"], f"{field}.bitrate")
    if "display_name" in raw:
        out["display_name"] = _localized(raw["display_name"], f"{field}.display_name")
    if "comment" in raw:
        out["comment"] = _localized(raw["comment"], f"{field}.comment")
    return out


def _normalize_architectures(raw, path: str) -> dict:
    root = _mapping(raw, path)
    out = {}
    for arch, variants in root.items():
        arch_name = _string(arch, f"{path} key")
        variants_map = _mapping(variants, f"{path}.{arch_name}")
        out_variants = {}
        for variant, body in variants_map.items():
            variant_name = _string(variant, f"{path}.{arch_name} key")
            field = f"{path}.{arch_name}.{variant_name}"
            variant_map = _mapping(body, field)
            allowed = {
                "comment", "display_name", "parent", "years", "status",
                "networks", "protocols",
            }
            _validate_unknown(variant_map, allowed, field)
            if "comment" not in variant_map:
                _schema_error(field, "missing required key 'comment'")
            norm = {"comment": _localized(variant_map["comment"], f"{field}.comment")}
            if "display_name" in variant_map:
                norm["display_name"] = _localized(
                    variant_map["display_name"], f"{field}.display_name"
                )
            if "parent" in variant_map:
                norm["parent"] = _string(variant_map["parent"], f"{field}.parent")
            if "years" in variant_map:
                norm["years"] = _years(variant_map["years"], f"{field}.years")
            if "status" in variant_map:
                status = _string(variant_map["status"], f"{field}.status")
                if status not in ARCH_STATUS:
                    _schema_error(f"{field}.status", f"unsupported status {status!r}")
                norm["status"] = status
            if "protocols" in variant_map:
                norm["protocols"] = _string_list(
                    variant_map["protocols"], f"{field}.protocols"
                )
            if "networks" in variant_map:
                networks_raw = _mapping(variant_map["networks"], f"{field}.networks")
                networks = {}
                for net_name, buses in networks_raw.items():
                    net = _string(net_name, f"{field}.networks key")
                    buses_map = _mapping(buses, f"{field}.networks.{net}")
                    norm_buses = {}
                    for bus_name, bus_def in buses_map.items():
                        bus = _string(bus_name, f"{field}.networks.{net} key")
                        norm_buses[bus] = _normalize_bus_def(
                            bus_def, f"{field}.networks.{net}.{bus}"
                        )
                    networks[net] = norm_buses
                norm["networks"] = networks
            out_variants[variant_name] = norm
        out[arch_name] = out_variants
    return out


def _normalize_diag(value, field: str) -> dict:
    raw = _mapping(value, field)
    allowed = {
        "protocols", "bus", "request_id", "response_id", "kline_address",
        "obd_request_id", "obd_response_id",
    }
    _validate_unknown(raw, allowed, field)
    out = {}
    if "protocols" in raw:
        protocols = _string_list(raw["protocols"], f"{field}.protocols")
        for idx, protocol in enumerate(protocols):
            if protocol not in DIAG_PROTOCOLS:
                _schema_error(
                    f"{field}.protocols[{idx}]",
                    f"unsupported diag protocol {protocol!r}",
                )
        out["protocols"] = protocols
    if "bus" in raw:
        out["bus"] = _string(raw["bus"], f"{field}.bus")
    for key in (
        "request_id", "response_id", "kline_address",
        "obd_request_id", "obd_response_id",
    ):
        if key in raw:
            out[key] = _hex_string(raw[key], f"{field}.{key}")
    return out


def _normalize_nodes(raw, platform: str, rel_path: str) -> dict:
    root = _mapping(raw, rel_path)
    out = {}
    for node_name, body in root.items():
        name = _string(node_name, f"{rel_path} key")
        field = f"{rel_path}.{name}"
        node_map = _mapping(body, field)
        allowed = {
            "bus", "id", "alt", "name", "comment", "released", "diag",
            "diag_services", "diag_sessions", "diag_reset",
        }
        _validate_unknown(node_map, allowed, field)
        for key in ("bus", "name"):
            if key not in node_map:
                _schema_error(field, f"missing required key '{key}'")
        norm = {
            "platform": platform,
            "name": _localized(node_map["name"], f"{field}.name"),
            "bus": _string_list(node_map["bus"], f"{field}.bus", allow_empty=False),
        }
        if "id" in node_map:
            ids_raw = _mapping(node_map["id"], f"{field}.id")
            ids = {}
            for network, value in ids_raw.items():
                net = _string(network, f"{field}.id key")
                ids[net] = _hex_string(value, f"{field}.id.{net}")
            norm["id"] = ids
        if "alt" in node_map:
            norm["alt"] = _string_list(node_map["alt"], f"{field}.alt")
        if "comment" in node_map:
            norm["comment"] = _localized(node_map["comment"], f"{field}.comment")
        if "released" in node_map:
            norm["released"] = _bool(node_map["released"], f"{field}.released")
        if "diag" in node_map:
            norm["diag"] = _normalize_diag(node_map["diag"], f"{field}.diag")
        if "diag_services" in node_map:
            norm["diag_services"] = _string_list(
                node_map["diag_services"], f"{field}.diag_services"
            )
        if "diag_sessions" in node_map:
            norm["diag_sessions"] = _mapping(
                node_map["diag_sessions"], f"{field}.diag_sessions"
            )
        if "diag_reset" in node_map:
            norm["diag_reset"] = _mapping(
                node_map["diag_reset"], f"{field}.diag_reset"
            )
        out[name] = norm
    return out


def _code_names(value, field: str):
    if isinstance(value, str):
        return _string(value, field)
    items = _string_list(value, field, allow_empty=False)
    return items


def _normalize_car_version(value, field: str) -> dict:
    raw = _mapping(value, field)
    allowed = {
        "architecture", "years", "codes", "comment", "nodes",
        "optional_nodes", "buses", "ecu_models",
    }
    _validate_unknown(raw, allowed, field)
    out = {}
    if "architecture" in raw:
        out["architecture"] = _string(raw["architecture"], f"{field}.architecture")
    if "years" in raw:
        out["years"] = _years(raw["years"], f"{field}.years")
    if "codes" in raw:
        out["codes"] = _string_list(raw["codes"], f"{field}.codes")
    if "comment" in raw:
        out["comment"] = _localized(raw["comment"], f"{field}.comment")
    if "nodes" in raw:
        nodes_raw = _mapping(raw["nodes"], f"{field}.nodes")
        nodes = {}
        for network, names in nodes_raw.items():
            net = _string(network, f"{field}.nodes key")
            nodes[net] = _string_list(names, f"{field}.nodes.{net}")
        out["nodes"] = nodes
    if "optional_nodes" in raw:
        out["optional_nodes"] = _string_list(
            raw["optional_nodes"], f"{field}.optional_nodes"
        )
    if "buses" in raw:
        out["buses"] = _string_list(raw["buses"], f"{field}.buses")
    if "ecu_models" in raw:
        models_raw = _mapping(raw["ecu_models"], f"{field}.ecu_models")
        models = {}
        for node, model_list in models_raw.items():
            node_name = _string(node, f"{field}.ecu_models key")
            models[node_name] = _string_list(
                model_list, f"{field}.ecu_models.{node_name}"
            )
        out["ecu_models"] = models
    return out


def _normalize_car(raw, car_id: str, rel_path: str) -> dict:
    field = rel_path
    car_map = _mapping(raw, field)
    allowed = {"codes", "brand", "names", "platform", "years", "comment", "versions"}
    _validate_unknown(car_map, allowed, field)
    for key in ("codes", "versions"):
        if key not in car_map:
            _schema_error(field, f"missing required key '{key}'")
    codes_raw = _mapping(car_map["codes"], f"{field}.codes")
    codes = {}
    for code, name in codes_raw.items():
        code_key = _string(code, f"{field}.codes key")
        codes[code_key] = _code_names(name, f"{field}.codes.{code_key}")
    out = {"id": car_id, "source_file": rel_path, "codes": codes}
    if "brand" in car_map:
        out["brand"] = _string_list(car_map["brand"], f"{field}.brand")
    if "names" in car_map:
        out["names"] = _string_list(car_map["names"], f"{field}.names")
    if "platform" in car_map:
        out["platform"] = _string(car_map["platform"], f"{field}.platform")
    if "years" in car_map:
        out["years"] = _years(car_map["years"], f"{field}.years")
    if "comment" in car_map:
        out["comment"] = _localized(car_map["comment"], f"{field}.comment")
    versions_raw = _mapping(car_map["versions"], f"{field}.versions")
    versions = {}
    for version_name, body in versions_raw.items():
        name = _string(version_name, f"{field}.versions key")
        versions[name] = _normalize_car_version(
            body, f"{field}.versions.{name}"
        )
    out["versions"] = versions
    return out


# ---------------------------------------------------------------------------
# Converters
# ---------------------------------------------------------------------------

def _write_compact(path: Path, payload) -> None:
    path.write_text(
        json.dumps(payload, ensure_ascii=True, separators=(",", ":"), sort_keys=True)
        + "\n",
        encoding="utf-8",
    )


def _id_sort_key(frame: dict):
    return (frame["bus"], int(frame["id"], 16), frame["name"], frame["source_file"])


def _count_signal_extras(frames: list[dict]) -> tuple[int, int]:
    signal_alternatives = 0
    frame_alternatives = 0
    for frame in frames:
        frame_alternatives += len(frame.get("alternatives") or [])
        for signal in frame["signals"].values():
            signal_alternatives += len(signal.get("alternatives") or [])
        for alternative in frame.get("alternatives") or []:
            for signal in (alternative.get("signals") or {}).values():
                signal_alternatives += len(signal.get("alternatives") or [])
    return frame_alternatives, signal_alternatives


def convert_buses(root: Path, out: Path) -> dict:
    buses_root = root / "buses"
    if not buses_root.is_dir():
        raise SystemExit(f"PSA-RE buses directory not found: {buses_root}")
    files = sorted(buses_root.rglob("*.yml"), key=lambda p: p.relative_to(buses_root).as_posix())
    files_found = len(files)
    files_converted = 0
    files_failed = 0
    files_skipped_malformed = 0
    malformed_lines = 0
    malformed_samples: list[dict] = []
    parsed_by_platform: dict[str, list[dict]] = {}
    source_by_platform: dict[str, list[str]] = {}
    malformed_by_platform: dict[str, dict] = {}

    def add_error(platform: str, path: str | None, line, error: str):
        nonlocal malformed_lines
        malformed_lines += 1
        entry = {"path": path, "line": line, "error": error}
        if len(malformed_samples) < 40:
            malformed_samples.append(entry)
        stats = malformed_by_platform.setdefault(
            platform, {"files": 0, "lines": 0, "samples": []}
        )
        stats["lines"] += 1
        if len(stats["samples"]) < 10:
            stats["samples"].append(entry)

    for path in files:
        rel_path = path.relative_to(buses_root).as_posix()
        parts = rel_path.split("/")
        platform = parts[0] if parts else ""
        bus = "/".join(parts[1:-1]) if len(parts) > 2 else ""
        source_by_platform.setdefault(platform, []).append(rel_path)
        try:
            text = _read_text(path)
        except OSError as exc:
            files_failed += 1
            add_error(platform, f"buses/{rel_path}", None, f"read failed: {exc}")
            malformed_by_platform.setdefault(
                platform, {"files": 0, "lines": 0, "samples": []}
            )["files"] += 1
            continue
        raw, parse_errors = parse_yaml(text)
        if parse_errors:
            files_skipped_malformed += 1
            malformed_by_platform.setdefault(
                platform, {"files": 0, "lines": 0, "samples": []}
            )["files"] += 1
            for err in parse_errors:
                add_error(
                    platform,
                    f"buses/{rel_path}",
                    err.get("line"),
                    err.get("error", "parse error"),
                )
            continue
        try:
            frame = _normalize_frame(raw, rel_path, platform, bus)
        except _SchemaError as exc:
            files_skipped_malformed += 1
            malformed_by_platform.setdefault(
                platform, {"files": 0, "lines": 0, "samples": []}
            )["files"] += 1
            add_error(platform, f"buses/{rel_path}", None, f"schema: {exc}")
            continue
        files_converted += 1
        parsed_by_platform.setdefault(platform, []).append(frame)

    buses_out = out / "buses"
    buses_out.mkdir(parents=True, exist_ok=True)
    for stale in sorted(buses_out.glob("*.json")):
        if stale.is_file():
            stale.unlink()

    outputs = []
    platform_summary = {}
    platform_stats = {}
    total_frames = 0
    total_signals = 0
    total_frame_alternatives = 0
    total_signal_alternatives = 0
    type_counts: Counter = Counter()
    distinct_buses = set()
    for platform in sorted(parsed_by_platform):
        frames = sorted(parsed_by_platform[platform], key=_id_sort_key)
        bus_names = sorted({frame["bus"] for frame in frames})
        distinct_buses.update((platform, bus) for bus in bus_names)
        signal_count = sum(len(frame["signals"]) for frame in frames)
        frame_alts, signal_alts = _count_signal_extras(frames)
        error_stats = malformed_by_platform.get(
            platform, {"files": 0, "lines": 0, "samples": []}
        )
        payload = {
            "schema": BUS_SCHEMA,
            "source": SOURCE,
            "license": LICENSE,
            "vehicle_verified": False,
            "read_only": True,
            "platform": platform,
            "counts": {
                "files": len(frames),
                "buses": len(bus_names),
                "frames": len(frames),
                "signals": signal_count,
                "frame_alternatives": frame_alts,
                "signal_alternatives": signal_alts,
                "malformed_files": error_stats["files"],
                "malformed_lines": error_stats["lines"],
            },
            "source_files": sorted(source_by_platform.get(platform, [])),
            "malformed": error_stats,
            "frames": frames,
        }
        out_path = buses_out / f"{platform}.json"
        _write_compact(out_path, payload)
        outputs.append(f"buses/{platform}.json")
        platform_summary[platform] = {
            "files": len(frames),
            "buses": len(bus_names),
            "frames": len(frames),
            "signals": signal_count,
            "frame_alternatives": frame_alts,
            "signal_alternatives": signal_alts,
            "malformed_files": error_stats["files"],
            "malformed_lines": error_stats["lines"],
        }
        platform_stats[platform] = len(frames)
        total_frames += len(frames)
        total_signals += signal_count
        total_frame_alternatives += frame_alts
        total_signal_alternatives += signal_alts
        for frame in frames:
            type_counts[frame["type"]] += 1

    summary = {
        "schema": BUS_SUMMARY_SCHEMA,
        "source": SOURCE,
        "source_root": str(root),
        "license": LICENSE,
        "vehicle_verified": False,
        "read_only": True,
        "files_found": files_found,
        "files_converted": files_converted,
        "files_failed": files_failed,
        "files_skipped_malformed": files_skipped_malformed,
        "malformed_lines": malformed_lines,
        "malformed_samples": malformed_samples,
        "frames": total_frames,
        "signals": total_signals,
        "frame_alternatives": total_frame_alternatives,
        "signal_alternatives": total_signal_alternatives,
        "platform_count": len(platform_summary),
        "bus_count": len(distinct_buses),
        "types": dict(sorted(type_counts.items())),
        "platforms": platform_summary,
        "outputs": sorted(outputs),
    }
    (out / "buses-summary.json").write_text(
        json.dumps(summary, ensure_ascii=False, indent=2, sort_keys=True) + "\n",
        encoding="utf-8",
    )
    return summary


def convert_topology(root: Path, out: Path) -> dict:
    arch_path = root / "architectures.yml"
    nodes_dir = root / "nodes"
    cars_dir = root / "cars"
    if not arch_path.is_file():
        raise SystemExit(f"PSA-RE architectures.yml not found: {arch_path}")
    if not nodes_dir.is_dir():
        raise SystemExit(f"PSA-RE nodes directory not found: {nodes_dir}")
    if not cars_dir.is_dir():
        raise SystemExit(f"PSA-RE cars directory not found: {cars_dir}")

    files_found = 0
    files_converted = 0
    files_failed = 0
    files_skipped_malformed = 0
    malformed_lines = 0
    malformed_samples: list[dict] = []
    source_files: list[str] = []
    ignored_files: list[str] = []

    def add_error(path: str | None, line, error: str):
        nonlocal malformed_lines
        malformed_lines += 1
        if len(malformed_samples) < 40:
            malformed_samples.append({"path": path, "line": line, "error": error})

    def load_file(path: Path, rel: str):
        nonlocal files_found, files_converted, files_failed
        nonlocal files_skipped_malformed
        files_found += 1
        source_files.append(rel)
        try:
            text = _read_text(path)
        except OSError as exc:
            files_failed += 1
            add_error(rel, None, f"read failed: {exc}")
            return None
        raw, parse_errors = parse_yaml(text)
        if parse_errors:
            files_skipped_malformed += 1
            for err in parse_errors:
                add_error(rel, err.get("line"), err.get("error", "parse error"))
            return None
        files_converted += 1
        return raw

    architectures = {}
    raw_arch = load_file(arch_path, "architectures.yml")
    if raw_arch is not None:
        try:
            architectures = _normalize_architectures(raw_arch, "architectures.yml")
        except _SchemaError as exc:
            files_converted -= 1
            files_skipped_malformed += 1
            add_error("architectures.yml", None, f"schema: {exc}")

    nodes: dict[str, dict] = {}
    node_paths = sorted(nodes_dir.glob("*.yml"), key=lambda p: p.name)
    for path in node_paths:
        rel = f"nodes/{path.name}"
        raw = load_file(path, rel)
        if raw is None:
            continue
        platform = path.stem
        try:
            nodes[platform] = _normalize_nodes(raw, platform, rel)
        except _SchemaError as exc:
            files_converted -= 1
            files_skipped_malformed += 1
            add_error(rel, None, f"schema: {exc}")

    cars: dict[str, dict] = {}
    car_paths = sorted(cars_dir.glob("*.yml"), key=lambda p: p.name)
    for path in car_paths:
        rel = f"cars/{path.name}"
        raw = load_file(path, rel)
        if raw is None:
            continue
        car_id = path.stem
        try:
            cars[car_id] = _normalize_car(raw, car_id, rel)
        except _SchemaError as exc:
            files_converted -= 1
            files_skipped_malformed += 1
            add_error(rel, None, f"schema: {exc}")

    for directory, prefix in ((nodes_dir, "nodes"), (cars_dir, "cars")):
        for path in sorted(directory.iterdir(), key=lambda p: p.name):
            if path.is_file() and path.suffix != ".yml":
                ignored_files.append(f"{prefix}/{path.name}")

    architectures_sorted = {
        arch: {variant: architectures[arch][variant] for variant in sorted(architectures[arch])}
        for arch in sorted(architectures)
    }
    nodes_sorted = {
        platform: {node: nodes[platform][node] for node in sorted(nodes[platform])}
        for platform in sorted(nodes)
    }
    cars_sorted = {car_id: cars[car_id] for car_id in sorted(cars)}
    for car_id in cars_sorted:
        versions = cars_sorted[car_id]["versions"]
        cars_sorted[car_id]["versions"] = {
            name: versions[name] for name in sorted(versions)
        }

    variant_count = sum(len(variants) for variants in architectures_sorted.values())
    node_count = sum(len(items) for items in nodes_sorted.values())
    car_count = len(cars_sorted)
    arch_bus_count = sum(
        len(buses)
        for variants in architectures_sorted.values()
        for variant in variants.values()
        for buses in (variant.get("networks") or {}).values()
    )

    payload = {
        "schema": TOPOLOGY_SCHEMA,
        "source": SOURCE,
        "source_root": str(root),
        "license": LICENSE,
        "vehicle_verified": False,
        "read_only": True,
        "counts": {
            "architectures": len(architectures_sorted),
            "architecture_variants": variant_count,
            "architecture_buses": arch_bus_count,
            "node_files": len(nodes_sorted),
            "nodes": node_count,
            "car_files": len(car_paths),
            "cars": car_count,
            "files_found": files_found,
            "files_converted": files_converted,
            "files_skipped_malformed": files_skipped_malformed,
            "malformed_lines": malformed_lines,
        },
        "malformed": {
            "files": files_failed + files_skipped_malformed,
            "lines": malformed_lines,
            "samples": malformed_samples,
        },
        "source_files": sorted(source_files),
        "ignored_files": sorted(ignored_files),
        "architectures": architectures_sorted,
        "nodes": nodes_sorted,
        "cars": cars_sorted,
    }
    _write_compact(out / "topology.json", payload)
    summary = {
        "schema": TOPOLOGY_SCHEMA,
        "source": SOURCE,
        "source_root": str(root),
        "license": LICENSE,
        "vehicle_verified": False,
        "read_only": True,
        "files_found": files_found,
        "files_converted": files_converted,
        "files_failed": files_failed,
        "files_skipped_malformed": files_skipped_malformed,
        "malformed_lines": malformed_lines,
        "malformed_samples": malformed_samples,
        "architectures": len(architectures_sorted),
        "architecture_variants": variant_count,
        "architecture_buses": arch_bus_count,
        "node_files": len(nodes_sorted),
        "nodes": node_count,
        "car_files": len(car_paths),
        "cars": car_count,
        "ignored_files": sorted(ignored_files),
        "output": "topology.json",
    }
    return summary


def convert(root: Path, out: Path) -> tuple[dict, dict]:
    """Convert buses and topology; return ``(buses_summary, topology_summary)``."""
    out.mkdir(parents=True, exist_ok=True)
    buses_summary = convert_buses(root, out)
    topology_summary = convert_topology(root, out)
    return buses_summary, topology_summary


# ---------------------------------------------------------------------------
# Self-test
# ---------------------------------------------------------------------------

SELFTEST_FRAME_YAML = """id: 0x10C
name: 'GAS_ECU_VERSION'
type: 'can'
length: 8
comment:
  en: 'Fixture frame comment'
periodicity: ['trigger']
senders: ['CGPL', 'GAS']
receivers: ['BSI']
signals:
  SYSTEM_VERSION:
    bits: '1.7-1.0'
    comment:
      en: 'System version.'
    type: 'uint'
    min: 0
    max: 255
    values:
      0x00:
        unused: true
      0x01:
        en: 'Version one'
  MODE:
    bits: 2.7
    type: 'enum'
    mux_selector: true
    values:
      0x00:
        en: 'Off'
      0x01:
        en: 'On'
"""

SELFTEST_VAN_YAML = """id: 0x460
name: 'ADDITIVE_SYSTEM_VEHICLE_INFO'
type: 'van'
length: 7
periodicity: ['100ms', 'trigger']
senders: ['BSI']
receivers: ['ADDGO']
van:
  access: 'write'
  ack: true
  rtr: false
  reply: 'none'
alternatives:
  - note:
      en: 'Also seen with a 1000ms period'
    periodicity: ['1000ms', 'trigger']
signals:
  VEHICLE_SPEED:
    bits: '3.7-4.0'
    type: 'uint'
    factor: 0.01
    min: 0
    max: 655.34
    units: 'km/h'
    invalid: 0xFFFF
    default: 0x00
    byte_order: 'little_endian'
    mux:
      selector: 'MODE'
      values: [0x01]
    alternatives:
      - note:
          en: 'Also observed at other bits'
        bits: '2.2-2.0'
"""

SELFTEST_LIN_YAML = """id: 0x01
name: 'BSI_RAPID_COMMAND'
type: 'lin'
length: 2
periodicity: ['trigger']
senders: ['BSI']
receivers: ['ESV']
lin:
  master: 'BSI'
signals:
  MANUAL_WIPING_REQUEST:
    bits: '1.5'
    type: 'bool'
    unused: false
    values:
      0x00:
        en: 'No request'
      0x01:
        en: 'Requested'
"""

SELFTEST_ISOTP_YAML = """id: 0x647
name: 'DIAG_RESPONSE'
type: 'can-tp'
periodicity: ['request']
senders: ['BSI']
isotp:
  flow_control_id: 0x657
  addressing: 'normal'
signals:
  DIAGNOSTIC_DATA:
    bits: '1.7-n'
    type: 'bytes'
"""

SELFTEST_MALFORMED_YAML = """id: 0x100
\tname: 'TAB_INDENTED'
"""

SELFTEST_BAD_SCHEMA_YAML = """id: 0x101
name: 'MISSING_SIGNALS'
type: 'can'
length: 8
"""

SELFTEST_ARCH_YAML = """TEST:
  full:
    comment:
      en: 'Fixture architecture'
    years: '2004-2012'
    status: 'partial'
    protocols: ['CAN', 'CAN-TP']
    networks:
      HS:
        IS:
          protocol: 'CAN'
          bitrate: 500
          display_name:
            en: 'Inter-systems'
          comment:
            en: 'Fixture CAN bus'
  ev:
    parent: 'full'
    comment:
      en: 'Evolution fixture'
    years: '2007-2018'
    status: 'partial'
"""

SELFTEST_NODE_YAML = """BSI:
  bus: ['HS.IS', 'VAN.CAR']
  id:
    HS: 0x12
  alt: ['VSM', 'BCM']
  name:
    en: 'Body control module'
  comment:
    en: 'Central body computer'
  diag:
    request_id: 0x752
    response_id: 0x652
  released: true
ABS:
  bus: ['HS.IS']
  name:
    en: 'ABS/ESP brake control unit'
"""

SELFTEST_CAR_YAML = """codes:
  T0: 'peugeot fixture'
  T1: ['citroen fixture', 'ds fixture']
brand: ['peugeot']
platform: 'PF1'
years: '2005-2009'
comment:
  en: 'Fixture car'
versions:
  van:
    architecture: 'TEST.full'
    years: '2005-2006'
    codes: ['T0']
    nodes:
      HS: ['BSI', 'ABS']
    optional_nodes: ['ABS']
    buses: ['HS.IS']
    ecu_models:
      BSI: ['BSI', 'BSI_UDS']
    comment:
      en: 'Fixture variant'
"""


def run_selftest() -> int:
    with tempfile.TemporaryDirectory(prefix="openlaunch-psa-re-buses-selftest-") as tmp:
        root = Path(tmp) / "psa-re"
        out = Path(tmp) / "parsed"
        buses = root / "buses" / "TEST.full" / "HS.IS"
        buses.mkdir(parents=True)
        (buses / "10C.yml").write_text(SELFTEST_FRAME_YAML, encoding="utf-8")
        (buses / "101.yml").write_text(SELFTEST_BAD_SCHEMA_YAML, encoding="utf-8")
        van_dir = root / "buses" / "TEST.full" / "VAN.CAR"
        van_dir.mkdir(parents=True)
        (van_dir / "460.yml").write_text(SELFTEST_VAN_YAML, encoding="utf-8")
        (root / "buses" / "TEST.ev" / "LIN.LIN1").mkdir(parents=True)
        (root / "buses" / "TEST.ev" / "LIN.LIN1" / "01.yml").write_text(
            SELFTEST_LIN_YAML, encoding="utf-8"
        )
        (root / "buses" / "TEST.ev" / "HS.IS").mkdir(parents=True)
        (root / "buses" / "TEST.ev" / "HS.IS" / "647.yml").write_text(
            SELFTEST_ISOTP_YAML, encoding="utf-8"
        )
        (root / "buses" / "TEST.ev" / "HS.IS" / "100.yml").write_text(
            SELFTEST_MALFORMED_YAML, encoding="utf-8"
        )
        (root / "architectures.yml").write_text(
            SELFTEST_ARCH_YAML, encoding="utf-8"
        )
        (root / "nodes").mkdir()
        (root / "nodes" / "TEST.full.yml").write_text(
            SELFTEST_NODE_YAML, encoding="utf-8"
        )
        (root / "cars").mkdir()
        (root / "cars" / "T0.yml").write_text(SELFTEST_CAR_YAML, encoding="utf-8")
        (root / "cars" / "README.md").write_text("# ignored\n", encoding="utf-8")

        # Pre-existing stale output is removed by the converter.
        (out / "buses").mkdir(parents=True)
        (out / "buses" / "STALE.json").write_text("{}\n", encoding="utf-8")

        summary, topology = convert(root, out)
        assert summary["schema"] == BUS_SUMMARY_SCHEMA, summary
        assert summary["license"] == "Apache-2.0", summary
        assert summary["vehicle_verified"] is False, summary
        assert summary["read_only"] is True, summary
        assert summary["files_found"] == 6, summary
        assert summary["files_converted"] == 4, summary
        assert summary["files_failed"] == 0, summary
        assert summary["files_skipped_malformed"] == 2, summary
        assert summary["malformed_lines"] == 2, summary
        assert len(summary["malformed_samples"]) == 2, summary
        assert any(
            sample["error"] == "tab indentation"
            for sample in summary["malformed_samples"]
        ), summary["malformed_samples"]
        assert any(
            "unknown key" in sample["error"] or "missing required key" in sample["error"]
            for sample in summary["malformed_samples"]
        ), summary["malformed_samples"]
        assert summary["frames"] == 4, summary
        assert summary["signals"] == 5, summary
        assert summary["platform_count"] == 2, summary
        assert summary["bus_count"] == 4, summary
        assert summary["types"] == {
            "can": 1, "can-tp": 1, "lin": 1, "van": 1,
        }, summary
        assert summary["frame_alternatives"] == 1, summary
        assert summary["signal_alternatives"] == 1, summary
        assert summary["platforms"]["TEST.full"]["frames"] == 2, summary
        assert summary["platforms"]["TEST.full"]["buses"] == 2, summary
        assert summary["platforms"]["TEST.full"]["malformed_files"] == 1, summary
        assert summary["platforms"]["TEST.ev"]["malformed_files"] == 1, summary
        assert summary["outputs"] == [
            "buses/TEST.ev.json",
            "buses/TEST.full.json",
        ], summary
        assert not (out / "buses" / "STALE.json").exists()

        full = json.loads((out / "buses" / "TEST.full.json").read_text(encoding="utf-8"))
        assert full["schema"] == BUS_SCHEMA, full
        assert full["license"] == "Apache-2.0"
        assert full["vehicle_verified"] is False
        assert full["read_only"] is True
        assert full["platform"] == "TEST.full"
        assert full["counts"]["files"] == 2, full["counts"]
        assert full["counts"]["buses"] == 2, full["counts"]
        assert full["counts"]["frames"] == 2, full["counts"]
        assert full["counts"]["signals"] == 3, full["counts"]
        assert full["counts"]["malformed_files"] == 1, full["counts"]
        assert full["counts"]["malformed_lines"] == 1, full["counts"]
        assert full["source_files"] == [
            "TEST.full/HS.IS/101.yml",
            "TEST.full/HS.IS/10C.yml",
            "TEST.full/VAN.CAR/460.yml",
        ], full["source_files"]
        assert len(full["frames"]) == 2
        can_frame = full["frames"][0]
        van_frame = full["frames"][1]
        assert can_frame["id"] == "0x10C", can_frame
        assert can_frame["name"] == "GAS_ECU_VERSION"
        assert can_frame["bus"] == "HS.IS"
        assert can_frame["type"] == "can"
        assert can_frame["length"] == 8
        assert can_frame["source_file"] == "TEST.full/HS.IS/10C.yml"
        assert can_frame["license"] == "Apache-2.0"
        assert can_frame["vehicle_verified"] is False
        assert can_frame["periodicity"] == ["trigger"]
        assert can_frame["senders"] == ["CGPL", "GAS"]
        assert can_frame["receivers"] == ["BSI"]
        assert can_frame["comment"] == {"en": "Fixture frame comment"}
        sig = can_frame["signals"]["SYSTEM_VERSION"]
        assert sig["bits"] == "1.7-1.0", sig
        assert sig["type"] == "uint"
        assert sig["min"] == 0 and sig["max"] == 255, sig
        assert sig["values"] == {
            "0x00": {"unused": True},
            "0x01": {"en": "Version one"},
        }, sig
        assert can_frame["signals"]["MODE"]["mux_selector"] is True
        assert can_frame["signals"]["MODE"]["bits"] == "2.7"
        assert van_frame["id"] == "0x460", van_frame
        assert van_frame["van"] == {
            "access": "write", "ack": True, "rtr": False, "reply": "none",
        }, van_frame["van"]
        assert van_frame["periodicity"] == ["100ms", "trigger"]
        assert van_frame["alternatives"] == [{
            "note": {"en": "Also seen with a 1000ms period"},
            "periodicity": ["1000ms", "trigger"],
        }], van_frame["alternatives"]
        vsig = van_frame["signals"]["VEHICLE_SPEED"]
        assert vsig["factor"] == 0.01, vsig
        assert vsig["max"] == 655.34, vsig
        assert vsig["units"] == "km/h", vsig
        assert vsig["invalid"] == 0xFFFF, vsig
        assert vsig["default"] == 0, vsig
        assert vsig["byte_order"] == "little_endian", vsig
        assert vsig["mux"] == {"selector": "MODE", "values": [1]}, vsig
        assert vsig["alternatives"] == [{
            "note": {"en": "Also observed at other bits"},
            "bits": "2.2-2.0",
        }], vsig["alternatives"]
        assert full["malformed"]["files"] == 1
        assert full["malformed"]["lines"] == 1
        assert full["malformed"]["samples"][0]["path"] == "buses/TEST.full/HS.IS/101.yml"

        ev = json.loads((out / "buses" / "TEST.ev.json").read_text(encoding="utf-8"))
        assert ev["counts"]["frames"] == 2, ev["counts"]
        lin = next(f for f in ev["frames"] if f["type"] == "lin")
        assert lin["id"] == "0x1", lin
        assert lin["lin"] == {"master": "BSI"}, lin
        assert lin["signals"]["MANUAL_WIPING_REQUEST"]["unused"] is False
        isotp = next(f for f in ev["frames"] if f["type"] == "can-tp")
        assert isotp["id"] == "0x647", isotp
        assert isotp["isotp"] == {
            "flow_control_id": "0x657", "addressing": "normal",
        }, isotp
        assert isotp["signals"]["DIAGNOSTIC_DATA"]["bits"] == "1.7-n"
        assert "length" not in isotp

        # Compact deterministic one-line output.
        raw_full = (out / "buses" / "TEST.full.json").read_bytes()
        assert raw_full.endswith(b"\n") and raw_full.count(b"\n") == 1
        assert b'": ' not in raw_full and b", " not in raw_full
        convert(root, out)
        assert (out / "buses" / "TEST.full.json").read_bytes() == raw_full

        # Topology assertions.
        assert topology["schema"] == TOPOLOGY_SCHEMA, topology
        assert topology["license"] == "Apache-2.0"
        assert topology["vehicle_verified"] is False
        assert topology["architectures"] == 1, topology
        assert topology["architecture_variants"] == 2, topology
        assert topology["nodes"] == 2, topology
        assert topology["cars"] == 1, topology
        assert topology["files_found"] == 3, topology
        assert topology["files_converted"] == 3, topology
        assert topology["malformed_lines"] == 0, topology
        assert topology["ignored_files"] == ["cars/README.md"], topology
        topo = json.loads((out / "topology.json").read_text(encoding="utf-8"))
        assert topo["schema"] == TOPOLOGY_SCHEMA
        assert topo["license"] == "Apache-2.0"
        assert topo["vehicle_verified"] is False
        assert topo["read_only"] is True
        assert topo["counts"]["architectures"] == 1
        assert topo["counts"]["architecture_variants"] == 2
        assert topo["counts"]["architecture_buses"] == 1
        assert topo["counts"]["nodes"] == 2
        assert topo["counts"]["cars"] == 1
        assert topo["ignored_files"] == ["cars/README.md"]
        arch = topo["architectures"]["TEST"]["full"]
        assert arch["years"] == "2004-2012"
        assert arch["comment"] == {"en": "Fixture architecture"}
        assert arch["networks"]["HS"]["IS"]["protocol"] == "CAN"
        assert arch["networks"]["HS"]["IS"]["bitrate"] == 500
        assert topo["architectures"]["TEST"]["ev"]["parent"] == "full"
        bsi = topo["nodes"]["TEST.full"]["BSI"]
        assert bsi["platform"] == "TEST.full"
        assert bsi["bus"] == ["HS.IS", "VAN.CAR"]
        assert bsi["id"] == {"HS": "0x12"}
        assert bsi["alt"] == ["VSM", "BCM"]
        assert bsi["name"] == {"en": "Body control module"}
        assert bsi["comment"] == {"en": "Central body computer"}
        assert bsi["diag"] == {"request_id": "0x752", "response_id": "0x652"}
        assert bsi["released"] is True
        car = topo["cars"]["T0"]
        assert car["id"] == "T0"
        assert car["source_file"] == "cars/T0.yml"
        assert car["codes"] == {"T0": "peugeot fixture", "T1": ["citroen fixture", "ds fixture"]}
        assert car["brand"] == ["peugeot"]
        assert car["platform"] == "PF1"
        assert car["years"] == "2005-2009"
        assert car["comment"] == {"en": "Fixture car"}
        version = car["versions"]["van"]
        assert version["architecture"] == "TEST.full"
        assert version["nodes"] == {"HS": ["BSI", "ABS"]}
        assert version["optional_nodes"] == ["ABS"]
        assert version["buses"] == ["HS.IS"]
        assert version["ecu_models"] == {"BSI": ["BSI", "BSI_UDS"]}
        assert version["comment"] == {"en": "Fixture variant"}

        # Direct parser robustness.
        parsed, errs = parse_yaml(
            "\ufeffa: \"Line\\nwith comma, and \\\"quote\\\"\"\r\n"
            "b: ['X', 'Y']\r\nc: 0x10\r\n"
        )
        assert errs == [], errs
        assert parsed == {
            "a": 'Line\nwith comma, and "quote"',
            "b": ["X", "Y"],
            "c": "0x10",
        }, parsed
        parsed, errs = parse_yaml(
            "comment:\n  en: 'It''s quoted'\nlist:\n  - one\n  - two\n"
        )
        assert errs == [], errs
        assert parsed == {
            "comment": {"en": "It's quoted"},
            "list": ["one", "two"],
        }, parsed
        bad_docs = [
            "a:\n\t'b': 'X'\n",
            "a: 1\na: 2\n",
            "a: [1, ]\n",
            "a: {'x': 1}\n",
            "a: 'unterminated\n",
            "a: |\n  block\n",
            "a:\n  - b: 1\n    c\n",
            "",
        ]
        for bad in bad_docs:
            parsed_bad, errors = parse_yaml(bad)
            assert parsed_bad is None and errors, bad
        print("import_psa_re_buses selftest: OK")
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
    buses, topology = convert(Path(args.root), Path(args.out))
    if not args.quiet:
        print(
            f"PSA-RE buses -> {args.out}: files={buses['files_converted']}/"
            f"{buses['files_found']} frames={buses['frames']} "
            f"signals={buses['signals']} platforms={buses['platform_count']} "
            f"buses={buses['bus_count']} malformed_lines={buses['malformed_lines']}"
        )
        print(
            f"PSA-RE topology -> {args.out}: architectures={topology['architectures']} "
            f"variants={topology['architecture_variants']} "
            f"nodes={topology['nodes']} cars={topology['cars']} "
            f"files={topology['files_converted']}/{topology['files_found']} "
            f"malformed_lines={topology['malformed_lines']}"
        )
    ok = buses["files_failed"] == 0 and topology["files_failed"] == 0
    return 0 if ok else 1


if __name__ == "__main__":
    raise SystemExit(main())
