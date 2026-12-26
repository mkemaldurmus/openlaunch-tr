#!/usr/bin/env python3
"""Single source of brand aliases and group filters for WP19.

This module mirrors the Rust brand normalization/group expansion used by
``crates/openlaunch-core/src/unified_db.rs`` (``normalize_brand_alias`` /
``brand_filter_from``) so Python tooling, tests and the unified query layer
agree on canonical brand strings.

Semantics
---------
* Aliases normalize case, spaces, hyphens and underscores
  (``"alfa romeo"``/``"alfa-romeo"`` -> ``"alfaromeo"``,
  ``"Mercedes-Benz"`` -> ``"mercedes"``, ``"vw"`` -> ``"volkswagen"``,
  ``"bimmer"`` -> ``"bmw"``, ``"chevy"`` -> ``"chevrolet"``,
  ``"land rover"`` -> ``"landrover"``, ``"vauxhall"`` -> ``"opel"``).
* Group trigger keywords expand to the canonical unified-DB brand set in
  ``BRAND_GROUPS``:
  - ``vag`` -> volkswagen/audi/skoda/seat/cupra/porsche (``vw`` stays the
    single-brand alias for volkswagen);
  - ``opel``/``gm``/``vauxhall`` are bidirectional and all expand to
    ``{opel, gm, vauxhall}``;
  - ``fiat`` -> ``{fiat, alfaromeo, alfa, lancia, stellantis}``;
  - ``psa`` -> ``{peugeot, citroen, ds, psa}``;
  - ``mb``/``mercedes``/``mercedes-benz``/``merc`` are bidirectional and all
    expand to ``{mercedes, mb}`` (stored ``mb`` rows included safely);
  - ``renault`` -> ``{renault, dacia}``.
* Listed non-trigger brands (``audi``, ``dacia``, ``peugeot``, ``alfa``,
  ``lancia``, ``stellantis``, ...) keep exact single-brand filter semantics;
  aliases such as ``alfa romeo`` still canonicalize to ``alfaromeo``.
* Hit rows are compared after canonicalizing both sides with
  ``canonical_brand``, so stored alias-brand rows (``vag``, ``mb``, ``alfa``,
  ``vauxhall``) match their canonical/group filter as well.

The module exposes ``ingest(data_root=None) -> NormalizedBatch`` returning an
empty batch so ``tools/build_unified_sqlite.py`` can auto-discover every
``tools/ingestors/*.py`` module without adding rows or touching ``data/``.

CLI::

    python3 tools/ingestors/brand_aliases.py --selftest
"""

from __future__ import annotations

import sys
from pathlib import Path

try:  # package import (tools.ingestors.brand_aliases) or spec_from_file_location
    from .common import NormalizedBatch
except ImportError:  # pragma: no cover - direct CLI execution
    sys.path.insert(0, str(Path(__file__).resolve().parent))
    from common import NormalizedBatch  # type: ignore

MODULE = "brand_aliases"

# Canonical unified-DB brand strings per group (mirrors BRAND_GROUP_* in
# crates/openlaunch-core/src/unified_db.rs).
BRAND_GROUPS: dict[str, frozenset[str]] = {
    "vag": frozenset(
        {"volkswagen", "audi", "skoda", "seat", "cupra", "porsche"}
    ),
    "opel": frozenset({"opel", "gm", "vauxhall"}),
    "fiat": frozenset({"fiat", "alfaromeo", "alfa", "lancia", "stellantis"}),
    "psa": frozenset({"peugeot", "citroen", "ds", "psa"}),
    "mb": frozenset({"mercedes", "mb"}),
    "renault": frozenset({"renault", "dacia"}),
}

# Compact normalized group-trigger keywords -> BRAND_GROUPS key. `->` groups
# only appear under their group keyword; `<->` groups appear under every
# member/alias that should expand bidirectionally.
GROUP_TRIGGERS: dict[str, str] = {
    "vag": "vag",
    "opel": "opel",
    "gm": "opel",
    "vauxhall": "opel",
    "fiat": "fiat",
    "psa": "psa",
    "mb": "mb",
    "mercedes": "mb",
    "mercedesbenz": "mb",
    "merc": "mb",
    "renault": "renault",
}

# Compact normalized alias -> canonical brand (mirrors normalize_brand_alias).
BRAND_ALIASES: dict[str, str] = {
    "vw": "volkswagen",
    "vws": "volkswagen",
    "vag": "volkswagen",
    "merc": "mercedes",
    "mercedes": "mercedes",
    "mercedesbenz": "mercedes",
    "mb": "mercedes",
    "alfa": "alfaromeo",
    "alfaromeo": "alfaromeo",
    "bimmer": "bmw",
    "chevy": "chevrolet",
    "vauxhall": "opel",
    "landrover": "landrover",
}


def _key(raw: object) -> str:
    """Lowercase, convert -/_ to spaces and collapse whitespace."""
    if raw is None:
        return ""
    text = str(raw).strip().lower().replace("-", " ").replace("_", " ")
    return " ".join(text.split())


def _compact(raw: object) -> str:
    return _key(raw).replace(" ", "")


def canonical_brand(raw: object) -> str:
    """Canonical single brand string for alias matching (blank -> ``""``)."""
    compact = _compact(raw)
    if not compact:
        return ""
    return BRAND_ALIASES.get(compact, compact)


def expand_brand_filter(raw: object) -> set[str]:
    """Expand a raw brand filter into the canonical brand set it matches.

    Group keywords return the full canonical set from ``BRAND_GROUPS``;
    single brands/aliases return a one-element set with their canonical
    brand. Blank input returns an empty set (meaning no brand filter in the
    Rust query layer).
    """
    compact = _compact(raw)
    if not compact:
        return set()
    group = GROUP_TRIGGERS.get(compact)
    if group is not None:
        return set(BRAND_GROUPS[group])
    return {canonical_brand(raw)}


def brand_matches_filter(raw_filter: object, hit_brand: object) -> bool:
    """True when a hit brand belongs to the expanded filter set.

    Hit brands are canonicalized with ``canonical_brand`` just like the Rust
    query layer, so stored ``vag``/``mb``/``alfa``/``vauxhall`` rows match.
    """
    expanded = expand_brand_filter(raw_filter)
    if not expanded:
        return True
    return canonical_brand(hit_brand) in expanded


def ingest(data_root: Path | str | None = None) -> NormalizedBatch:
    """Return an empty batch; brand alias metadata adds no SQLite rows.

    ``data_root`` is accepted for the shared ingestor contract and ignored.
    """
    del data_root
    batch = NormalizedBatch(MODULE)
    batch.stats = {
        "groups": len(BRAND_GROUPS),
        "aliases": len(BRAND_ALIASES),
        "rows": 0,
    }
    return batch


def _selftest() -> int:
    assert set(BRAND_GROUPS) == {"vag", "opel", "fiat", "psa", "mb", "renault"}

    # Alias normalization coverage (matches Rust normalize_brand_alias tests).
    alias_cases = {
        "  VW ": "volkswagen",
        "vag": "volkswagen",
        "VWS": "volkswagen",
        "Mercedes-Benz": "mercedes",
        "mercedes_benz": "mercedes",
        "mercedes benz": "mercedes",
        "MERC": "mercedes",
        "mb": "mercedes",
        "alfa": "alfaromeo",
        "alfa romeo": "alfaromeo",
        "alfa-romeo": "alfaromeo",
        "Alfa_Romeo": "alfaromeo",
        "alfaromeo": "alfaromeo",
        "bimmer": "bmw",
        "chevy": "chevrolet",
        "vauxhall": "opel",
        "land rover": "landrover",
        "land-rover": "landrover",
        "LandRover": "landrover",
        "FIAT": "fiat",
        "   ": "",
        "": "",
    }
    for raw, expected in alias_cases.items():
        assert canonical_brand(raw) == expected, (raw, canonical_brand(raw), expected)

    # Group expansion coverage.
    assert expand_brand_filter("vag") == {
        "volkswagen",
        "audi",
        "skoda",
        "seat",
        "cupra",
        "porsche",
    }
    for raw in (" VAG ", "Vag"):
        assert expand_brand_filter(raw) == expand_brand_filter("vag")
    assert expand_brand_filter("vw") == {"volkswagen"}, "vw is an alias, not a group"

    opel = {"opel", "gm", "vauxhall"}
    for raw in ("opel", "OPEL", "gm", "GM", "vauxhall", "Vauxhall"):
        assert expand_brand_filter(raw) == opel, raw

    assert expand_brand_filter("fiat") == {
        "fiat",
        "alfaromeo",
        "alfa",
        "lancia",
        "stellantis",
    }
    for raw in ("alfa", "alfa romeo", "alfa-romeo", "Alfa_Romeo", "alfaromeo"):
        assert canonical_brand(raw) == "alfaromeo", raw
        assert expand_brand_filter(raw) == {"alfaromeo"}, raw
    assert expand_brand_filter("lancia") == {"lancia"}
    assert expand_brand_filter("stellantis") == {"stellantis"}

    assert expand_brand_filter("psa") == {"peugeot", "citroen", "ds", "psa"}
    assert expand_brand_filter("peugeot") == {"peugeot"}
    assert expand_brand_filter("citroen") == {"citroen"}
    assert expand_brand_filter("ds") == {"ds"}

    mb = {"mercedes", "mb"}
    for raw in ("mb", "MB", "mercedes", "Mercedes-Benz", "mercedes_benz", "merc"):
        assert expand_brand_filter(raw) == mb, raw

    assert expand_brand_filter("renault") == {"renault", "dacia"}
    assert expand_brand_filter("dacia") == {"dacia"}

    assert expand_brand_filter("   ") == set()
    assert expand_brand_filter("aston martin") == {"astonmartin"}

    # Hit matching includes stored alias-brand rows.
    assert brand_matches_filter("vag", "vag")
    assert brand_matches_filter("vag", "audi")
    assert not brand_matches_filter("vag", "bmw")
    assert brand_matches_filter("fiat", "alfa")
    assert brand_matches_filter("fiat", "stellantis")
    assert not brand_matches_filter("lancia", "stellantis")
    assert brand_matches_filter("opel", "vauxhall")
    assert brand_matches_filter("gm", "opel")
    assert brand_matches_filter("mb", "mb")
    assert brand_matches_filter("mercedes-benz", "mb")
    assert not brand_matches_filter("vw", "audi")
    assert brand_matches_filter("renault", "dacia")
    assert not brand_matches_filter("dacia", "renault")

    # All canonical group members have known canonical_brand values.
    for group, members in BRAND_GROUPS.items():
        assert members, f"empty group {group}"
        for member in members:
            assert canonical_brand(member) in {
                canonical_brand(m) for m in members
            }, f"{group}:{member}"
            assert expand_brand_filter(group) >= {canonical_brand(member)}, (
                group,
                member,
            )
        assert expand_brand_filter(group) == set(members), group

    batch = ingest()
    assert isinstance(batch, NormalizedBatch)
    assert batch.module == MODULE
    assert all(len(rows) == 0 for rows in batch.rows.values())
    assert batch.sources == {}
    assert batch.counts() == {}
    print(
        f"brand_aliases.selftest OK: groups={len(BRAND_GROUPS)} "
        f"aliases={len(BRAND_ALIASES)} rows=0"
    )
    return 0


def main(argv: list[str] | None = None) -> int:
    args = list(sys.argv[1:] if argv is None else argv)
    if "--selftest" in args:
        return _selftest()
    batch = ingest()
    print(batch.summary())
    print("brand_aliases: metadata-only module; use --selftest")
    return 0


if __name__ == "__main__":
    sys.exit(main())
