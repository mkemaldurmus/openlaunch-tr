"""Modular WP18-B data ingestors (Single Source of Truth pipeline).

Each module exposes ``ingest(data_root=None) -> NormalizedBatch`` and a
``--selftest`` CLI entry point. See ``common.py`` for the shared contract.
"""
