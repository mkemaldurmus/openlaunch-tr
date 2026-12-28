#!/usr/bin/env python3
"""Persistent web URL / repo / clone ledger (WP29 §2.5).

Canonicalizes every URL documented in ``docs/*.md``, ``PLAN.md``,
``tools/*.py``, every manifest under ``data/**/*manifest*.json`` and every
cloned ``data/**/.git/config`` remote into the ``web_url_ledger`` SQLite table
of ``data/openlaunch_unified.sqlite``.

Usage::

    python3 tools/url_ledger.py check <url...>
    python3 tools/url_ledger.py sync [--strict]
    python3 tools/url_ledger.py summary

``check`` prints ``SKIP (already scanned: <status>, rows=<n>)`` for any URL
already recorded (or whose GitHub/GitLab/Codeberg repo slug is recorded), else
``NEW_URL``.  ``sync --strict`` rebuilds the table + docs summary and fails
(exit != 0) if any downloaded data repo with 0 SQLite rows is not explicitly
verified as ``DOWNLOADED_TOOL_OR_REF``.
"""

from __future__ import annotations

import argparse
import json
import re
import sqlite3
import sys
from datetime import datetime, timezone
from pathlib import Path
from urllib.parse import urlsplit, urlunsplit, unquote

ROOT = Path(__file__).resolve().parent.parent
DATA = ROOT / "data"
DB_PATH = DATA / "openlaunch_unified.sqlite"
SUMMARY_PATH = ROOT / "docs" / "WEB_URL_LEDGER_SUMMARY.md"
TOOL_REFS_PATH = ROOT / "tools" / "url_ledger_tool_refs.json"

REPO_HOSTS = ("github.com", "gitlab.com", "codeberg.org", "bitbucket.org")
URL_RE = re.compile(r"https?://[^\s\)\]\}\"'<>`,]+", re.IGNORECASE)
STATUSES = (
    "DOWNLOADED_INGESTED",
    "DOWNLOADED_TOOL_OR_REF",
    "CHECKED_NO_DATA",
    "REJECTED_POLICY",
    "DEAD_END_HTTP_OR_PAYWALL",
)

DDL = """
CREATE TABLE IF NOT EXISTS web_url_ledger (
    canonical_url TEXT PRIMARY KEY,
    domain TEXT NOT NULL DEFAULT '',
    repo_slug TEXT NOT NULL DEFAULT '',
    source_type TEXT NOT NULL DEFAULT '',
    status TEXT NOT NULL CHECK (status IN (
        'DOWNLOADED_INGESTED','DOWNLOADED_TOOL_OR_REF','CHECKED_NO_DATA',
        'REJECTED_POLICY','DEAD_END_HTTP_OR_PAYWALL'
    )),
    local_path TEXT,
    sqlite_rows INTEGER NOT NULL DEFAULT 0,
    first_seen_in TEXT NOT NULL DEFAULT '',
    notes TEXT NOT NULL DEFAULT '',
    updated_at TEXT NOT NULL
)
"""


def canonicalize_url(raw: str) -> str | None:
    if not raw:
        return None
    s = str(raw).strip().strip("<>\"'`").rstrip(".,;:)")
    if not s:
        return None
    # scp-like git remote: git@github.com:owner/repo.git
    m = re.match(r"^(?:[^@\s]+@)?([A-Za-z0-9.-]+\.[A-Za-z]{2,}):([^\s]+)$", s)
    if m and "://" not in s:
        host, path = m.group(1), m.group(2)
        s = f"https://{host}/{path.lstrip('/')}"
    if s.startswith("ssh://") or s.startswith("git://"):
        s = "https://" + s.split("://", 1)[1]
    if s.startswith("//"):
        s = "https:" + s
    if not re.match(r"^https?://", s, re.IGNORECASE):
        return None
    try:
        parts = urlsplit(s)
    except Exception:
        return None
    host = (parts.hostname or "").lower()
    if host.startswith("www."):
        host = host[4:]
    if not host:
        return None
    scheme = "https" if parts.scheme.lower() in ("http", "https", "ssh", "git") else parts.scheme.lower()
    # Ignore templated documentation/example URLs such as
    # ``http://127.0.0.1:{port}`` (f-string examples) rather than crashing on
    # the non-numeric port token.
    if "{" in parts.netloc or "}" in parts.netloc:
        return None
    try:
        port = parts.port
    except ValueError:
        return None
    netloc = host
    if port and port not in (80, 443):
        netloc = f"{host}:{port}"
    path = unquote(parts.path or "/")
    path = re.sub(r"/{2,}", "/", path)
    if path.endswith("/") and len(path) > 1:
        path = path.rstrip("/")
    # normalise .git suffix on repository root paths only
    path = re.sub(r"\.git$", "", path, flags=re.IGNORECASE)
    if not path:
        path = "/"
    return urlunsplit((scheme, netloc, path, "", ""))


def repo_slug_from_url(url: str) -> tuple[str, str]:
    """Return (repo_slug, repo_host) for known code hosts else ("","")."""
    try:
        parts = urlsplit(url)
    except Exception:
        return "", ""
    host = (parts.hostname or "").lower()
    if host.startswith("www."):
        host = host[4:]
    if host not in REPO_HOSTS:
        return "", ""
    segs = [s for s in parts.path.split("/") if s]
    if len(segs) < 2:
        return "", ""
    owner = segs[0]
    repo = re.sub(r"\.git$", "", segs[1], flags=re.IGNORECASE)
    return f"{owner}/{repo}".lower(), host


def _add_url(store: dict, raw: str, seen_in: str) -> str | None:
    url = canonicalize_url(raw)
    if not url:
        return None
    slug, host = repo_slug_from_url(url)
    rec = store.get(url)
    if rec is None:
        rec = {
            "canonical_url": url,
            "domain": host or (urlsplit(url).hostname or ""),
            "repo_slug": slug,
            "source_type": "repo_url" if slug else "url",
            "first_seen_in": seen_in,
            "manifest_url": url,
        }
        store[url] = rec
    elif seen_in and seen_in not in rec["first_seen_in"].split(", ")[:8]:
        rec["first_seen_in"] = (rec["first_seen_in"] + ", " + seen_in)[:400]
    return url


def _walk_manifest_urls(obj, out: list[str], depth: int = 0) -> None:
    if depth > 12:
        return
    if isinstance(obj, str):
        for m in URL_RE.findall(obj):
            out.append(m)
    elif isinstance(obj, dict):
        for k, v in obj.items():
            if isinstance(k, str) and ("url" in k.lower() or "repo" in k.lower()):
                if isinstance(v, str) and v.startswith(("http://", "https://", "git@")):
                    out.append(v)
                elif isinstance(v, str) and ("github" in v or "gitlab" in v or "codeberg" in v):
                    out.append(v)
            _walk_manifest_urls(v, out, depth + 1)
    elif isinstance(obj, list):
        for v in obj:
            _walk_manifest_urls(v, out, depth + 1)


def _collect_urls() -> tuple[dict[str, dict], dict[str, dict]]:
    store: dict[str, dict] = {}
    seen_repos: dict[str, str] = {}

    # 1) documentation / plans / tool sources
    sources: list[Path] = []
    sources.extend(sorted((ROOT / "docs").rglob("*.md")))
    for extra in ("PLAN.md", "README.md", "README.tr.md", "AGENTS.md"):
        p = ROOT / extra
        if p.is_file():
            sources.append(p)
    sources.extend(sorted((ROOT / "tools").rglob("*.py")))
    skills_dir = ROOT / ".agents"
    if skills_dir.is_dir():
        sources.extend(sorted(skills_dir.rglob("*.md")))
    for path in sources:
        if not path.is_file():
            continue
        rel = path.relative_to(ROOT).as_posix()
        try:
            text = path.read_text(encoding="utf-8", errors="replace")
        except Exception:
            continue
        for m in URL_RE.finditer(text):
            u = _add_url(store, m.group(0), rel)
            if u:
                slug, _ = repo_slug_from_url(u)
                if slug:
                    seen_repos.setdefault(slug, rel)

    # 2) manifests under data/
    for path in sorted(DATA.glob("**/*manifest*.json")):
        rel = path.relative_to(ROOT).as_posix()
        try:
            if path.stat().st_size > 8_000_000:
                continue
            data = json.loads(path.read_text(encoding="utf-8", errors="replace"))
        except Exception:
            continue
        urls: list[str] = []
        _walk_manifest_urls(data, urls)
        for raw in urls:
            u = _add_url(store, raw, rel)
            if u:
                slug, _ = repo_slug_from_url(u)
                if slug:
                    seen_repos.setdefault(slug, rel)
        # manifest paths may point to local git repos without remote URLs
        if isinstance(data, dict):
            for key in ("repo", "repository", "url", "source_url", "source"):
                val = data.get(key)
                if isinstance(val, str) and ("github.com" in val or "gitlab.com" in val or "codeberg.org" in val):
                    _add_url(store, val, rel)

    # 2b) local cloned-repo README documentation (badges/source links)
    for path in sorted(DATA.glob("**/README*.md")):
        rel = path.relative_to(ROOT).as_posix()
        try:
            if path.stat().st_size > 2_000_000:
                continue
            text = path.read_text(encoding="utf-8", errors="replace")
        except Exception:
            continue
        for m in URL_RE.finditer(text):
            u = _add_url(store, m.group(0), rel)
            if u:
                slug, _ = repo_slug_from_url(u)
                if slug:
                    seen_repos.setdefault(slug, rel)

    # 3) cloned .git/config remotes
    clones: dict[str, dict] = {}
    for cfg in sorted(DATA.glob("**/.git/config")):
        rel = cfg.relative_to(ROOT).as_posix()
        try:
            text = cfg.read_text(encoding="utf-8", errors="replace")
        except Exception:
            continue
        urls = re.findall(r"^\s*url\s*=\s*(\S+)\s*$", text, flags=re.MULTILINE)
        local_path = cfg.parent.parent.relative_to(ROOT).as_posix()
        if not urls:
            clones[local_path] = {
                "local_path": local_path,
                "canonical_url": None,
                "repo_slug": "",
                "first_seen_in": rel,
            }
            continue
        # Prefer origin URL
        origin_url = None
        for m in re.finditer(r'\[remote "([^"]+)"\](.*?)(?=\n\[|\Z)', text, flags=re.S):
            if m.group(1) == "origin":
                um = re.search(r"url\s*=\s*(\S+)", m.group(2))
                if um:
                    origin_url = um.group(1)
        raw = origin_url or urls[0]
        u = _add_url(store, raw, rel)
        slug, host = repo_slug_from_url(u or "")
        if u:
            store[u]["source_type"] = "git_clone"
            store[u]["local_path"] = local_path
        clones[local_path] = {
            "local_path": local_path,
            "canonical_url": u,
            "repo_slug": slug,
            "first_seen_in": rel,
        }
        if slug:
            seen_repos.setdefault(slug, rel)
    return store, clones


def _load_ledgers(db_path: Path) -> tuple[list[dict], list[dict]]:
    con = sqlite3.connect(f"file:{db_path}?mode=ro", uri=True)
    try:
        datasets = []
        try:
            datasets = [
                {"dataset": r[0], "status": r[1], "sqlite_rows": int(r[2] or 0)}
                for r in con.execute("SELECT dataset, status, sqlite_rows FROM dataset_ledger")
            ]
        except sqlite3.Error:
            datasets = []
        files = []
        try:
            files = [
                {"rel_path": r[0], "status": r[1], "sqlite_rows": int(r[2] or 0)}
                for r in con.execute("SELECT rel_path, status, sqlite_rows FROM file_ledger")
            ]
        except sqlite3.Error:
            files = []
        return datasets, files
    finally:
        con.close()


def _source_rows_map(db_path: Path) -> dict[str, int]:
    """Aggregate SQLite rows by exact source path across every data table."""
    out: dict[str, int] = {}
    if not db_path.is_file():
        return out
    tables = (
        "dtcs", "dids_pids", "proxi_coding", "ecus", "seedkey_refs", "routines",
        "can_messages", "manuals", "translations", "wmi", "ecu_topology",
    )
    con = sqlite3.connect(f"file:{db_path}?mode=ro", uri=True)
    try:
        existing = {r[0] for r in con.execute("SELECT name FROM sqlite_master WHERE type='table'")}
        for tbl in tables:
            if tbl not in existing:
                continue
            try:
                for src, cnt in con.execute(f"SELECT source, COUNT(*) FROM {tbl} GROUP BY source"):
                    if src:
                        out[str(src)] = out.get(str(src), 0) + int(cnt or 0)
            except sqlite3.Error:
                continue
    finally:
        con.close()
    return out


def _rows_for_local_path(
    local_path: str, datasets: list[dict], files: list[dict], source_rows: dict[str, int] | None = None
) -> tuple[int, int, int, int]:
    """Return (rows, dataset_rows, file_rows, source_rows) for a data/... path."""
    rel_no_data = local_path[5:] if local_path.startswith("data/") else local_path
    prefix_file = local_path.rstrip("/") + "/"
    ds_rows = 0
    for d in datasets:
        ds = str(d["dataset"] or "")
        if ds == rel_no_data or ds.startswith(rel_no_data.rstrip("/") + "/"):
            ds_rows += int(d["sqlite_rows"] or 0)
    f_rows = 0
    f_count = 0
    for f in files:
        rp = str(f["rel_path"] or "")
        if rp == local_path or rp.startswith(prefix_file):
            if str(f["status"]).startswith("INGESTED") or str(f["status"]).startswith("DUPLICATE_OF:"):
                f_rows += int(f["sqlite_rows"] or 0)
                f_count += 1
    src_rows = 0
    if source_rows:
        for src, cnt in source_rows.items():
            if src == local_path or src.startswith(prefix_file):
                src_rows += cnt
    return max(ds_rows, f_rows, src_rows), ds_rows, f_rows, src_rows


def _load_tool_refs() -> tuple[set[str], set[str], dict]:
    if not TOOL_REFS_PATH.is_file():
        return set(), set(), {}
    try:
        data = json.loads(TOOL_REFS_PATH.read_text(encoding="utf-8"))
    except Exception:
        return set(), set(), {}
    paths = set()
    slugs = set()
    notes = {}
    entries = data.get("entries") if isinstance(data, dict) else data
    if isinstance(entries, list):
        for e in entries:
            if isinstance(e, dict):
                if e.get("local_path"):
                    paths.add(str(e["local_path"]))
                    notes[str(e["local_path"])] = str(e.get("reason") or "verified tool/reference repo")
                if e.get("repo_slug"):
                    slugs.add(str(e["repo_slug"]).lower())
            elif isinstance(e, str):
                paths.add(e)
    elif isinstance(data, dict):
        for k in data.get("paths") or []:
            paths.add(str(k))
        for k in data.get("repo_slugs") or []:
            slugs.add(str(k).lower())
    return paths, slugs, notes


def build_rows(db_path: Path = DB_PATH) -> tuple[list[dict], list[str], dict]:
    store, clones = _collect_urls()
    datasets, files = _load_ledgers(db_path)
    source_rows = _source_rows_map(db_path)
    tool_paths, tool_slugs, tool_notes = _load_tool_refs()
    now = datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")
    problems: list[str] = []

    # clone status map keyed by repo_slug and local_path
    clone_by_slug: dict[str, dict] = {}
    for lp, c in clones.items():
        rows, ds_rows, f_rows, src_rows = _rows_for_local_path(lp, datasets, files, source_rows)
        c["sqlite_rows"] = rows
        c["dataset_rows"] = ds_rows
        c["file_rows"] = f_rows
        c["source_rows"] = src_rows
        if rows > 0:
            c["status"] = "DOWNLOADED_INGESTED"
            c["notes"] = f"downloaded clone ingested ({rows} SQLite rows; dataset={ds_rows}, files={f_rows}, sources={src_rows})"
        elif lp in tool_paths or (c.get("repo_slug") and c["repo_slug"] in tool_slugs):
            c["status"] = "DOWNLOADED_TOOL_OR_REF"
            c["notes"] = tool_notes.get(lp) or tool_notes.get(c.get("repo_slug") or "") or "explicitly verified tool/reference-only repo (no diagnostic SQLite rows)"
        else:
            c["status"] = "CHECKED_NO_DATA"
            c["notes"] = "downloaded repo has 0 SQLite rows and is not in verified tool/reference allowlist"
            problems.append(f"downloaded repo with 0 rows not verified as tool/ref: {lp} ({c.get('repo_slug') or 'no-remote'})")
        # Representative clone per repo slug prefers ingested, then most rows.
        rep = clone_by_slug.get(c.get("repo_slug") or "")
        rank = (1 if c["status"] == "DOWNLOADED_INGESTED" else 0, rows)
        if c.get("repo_slug"):
            if rep is None or rank > (1 if rep["status"] == "DOWNLOADED_INGESTED" else 0, rep.get("sqlite_rows", 0)):
                clone_by_slug[c["repo_slug"]] = c
        c["_rank"] = rank
    attached_urls: set[str] = set()
    for slug, rep in clone_by_slug.items():
        cu = rep.get("canonical_url")
        if cu and cu in store and cu not in attached_urls:
            attached_urls.add(cu)
            rep["_attached"] = True
            store[cu]["local_path"] = rep["local_path"]
            store[cu]["sqlite_rows"] = rep["sqlite_rows"]
            store[cu]["status"] = rep["status"]
            store[cu]["notes"] = rep["notes"]
            store[cu]["source_type"] = "git_clone"
    extra_clone_rows: list[dict] = []
    for lp, c in clones.items():
        if c.get("_attached"):
            continue
        base = c.get("canonical_url") or ""
        cu = f"{base}#clone={lp}" if base else f"file://local/{lp}"
        extra_clone_rows.append({
            "canonical_url": cu,
            "domain": urlsplit(base).hostname if base else "local",
            "repo_slug": c.get("repo_slug") or "",
            "source_type": "git_clone",
            "status": c["status"],
            "local_path": lp,
            "sqlite_rows": int(c.get("sqlite_rows") or 0),
            "first_seen_in": c.get("first_seen_in") or "",
            "notes": f"additional clone of {base or c.get('repo_slug') or lp}: {c['notes']}"[:800],
            "updated_at": now,
        })

    rows_out: list[dict] = []
    for url, rec in sorted(store.items()):
        slug = rec.get("repo_slug") or ""
        clone = clone_by_slug.get(slug) if slug else None
        if rec.get("local_path"):
            local_path = rec["local_path"]
            status = rec.get("status") or "CHECKED_NO_DATA"
            rows = int(rec.get("sqlite_rows") or 0)
            notes = rec.get("notes") or ""
            source_type = rec.get("source_type") or "git_clone"
        elif clone is not None:
            local_path = clone["local_path"]
            status = clone["status"]
            rows = int(clone["sqlite_rows"] or 0)
            notes = f"repo link mapped to local clone {local_path}: {clone['notes']}"
            source_type = "repo_url"
        else:
            local_path = None
            rows = 0
            status = "CHECKED_NO_DATA"
            source_type = rec.get("source_type") or ("repo_url" if slug else "url")
            notes = (
                "documented repository reference; no local clone under data/"
                if slug
                else "documented reference URL; no local downloaded data clone"
            )
        if status == "DOWNLOADED_INGESTED" and rows <= 0:
            problems.append(f"DOWNLOADED_INGESTED row with 0 sqlite_rows: {url}")
        if status not in STATUSES:
            problems.append(f"invalid status {status!r} for {url}")
        rows_out.append({
            "canonical_url": url,
            "domain": rec.get("domain") or (urlsplit(url).hostname or ""),
            "repo_slug": slug,
            "source_type": source_type,
            "status": status,
            "local_path": local_path,
            "sqlite_rows": rows,
            "first_seen_in": rec.get("first_seen_in") or "",
            "notes": notes[:800],
            "updated_at": now,
        })

    # Additional clones of the same remote (or clones without remote) get their
    # own row keyed with a #clone= suffix so all 286 .git folders are tracked.
    existing_urls = {r["canonical_url"] for r in rows_out}
    for extra in extra_clone_rows:
        cu = extra["canonical_url"]
        n = 2
        while cu in existing_urls:
            cu = f"{extra['canonical_url']}~{n}"
            n += 1
        extra["canonical_url"] = cu
        existing_urls.add(cu)
        rows_out.append(extra)
        if extra["status"] == "DOWNLOADED_INGESTED" and extra["sqlite_rows"] <= 0:
            problems.append(f"DOWNLOADED_INGESTED row with 0 sqlite_rows: {cu}")
        if extra["status"] not in STATUSES:
            problems.append(f"invalid status {extra['status']!r} for {cu}")

    # clone sanity: every clone must be represented in rows_out
    seen_local = {r["local_path"] for r in rows_out if r.get("local_path")}
    for lp, c in clones.items():
        if lp not in seen_local:
            problems.append(f"git clone missing from web_url_ledger: {lp}")

    stats = {
        "total_urls": len(rows_out),
        "unique_repo_slugs": len({r["repo_slug"] for r in rows_out if r["repo_slug"]}),
        "git_clones": len(clones),
        "status_counts": {},
        "domain_counts": {},
        "source_type_counts": {},
    }
    for r in rows_out:
        stats["status_counts"][r["status"]] = stats["status_counts"].get(r["status"], 0) + 1
        stats["domain_counts"][r["domain"]] = stats["domain_counts"].get(r["domain"], 0) + 1
        stats["source_type_counts"][r["source_type"]] = stats["source_type_counts"].get(r["source_type"], 0) + 1

    # Duplicate clone-conflict checks are informational; strict fails only on
    # unverified zero-row downloaded repos.
    return rows_out, problems, stats


def ensure_table(con: sqlite3.Connection) -> None:
    con.execute(DDL)
    con.execute("CREATE INDEX IF NOT EXISTS idx_web_url_repo ON web_url_ledger(repo_slug)")
    con.execute("CREATE INDEX IF NOT EXISTS idx_web_url_domain ON web_url_ledger(domain)")
    con.execute("CREATE INDEX IF NOT EXISTS idx_web_url_status ON web_url_ledger(status)")


def write_summary(rows: list[dict], stats: dict, problems: list[str]) -> None:
    lines = [
        "# Web URL / Repo / Clone Ledger Summary (WP29)",
        "",
        f"- generated: {datetime.now(timezone.utc).strftime('%Y-%m-%dT%H:%M:%SZ')}",
        f"- unique canonical URLs: **{stats['total_urls']}** (target >= 1,323)",
        f"- unique GitHub/GitLab/Codeberg repo slugs: **{stats['unique_repo_slugs']}** (target >= 599)",
        f"- cloned `.git` folders: **{stats['git_clones']}** (target >= 286)",
        f"- strict problems: **{len(problems)}**",
        "",
        "## Status counts",
        "",
    ]
    for k in sorted(stats["status_counts"]):
        lines.append(f"- `{k}`: {stats['status_counts'][k]}")
    lines += ["", "## Source types", ""]
    for k in sorted(stats["source_type_counts"]):
        lines.append(f"- `{k}`: {stats['source_type_counts'][k]}")
    lines += ["", "## Top domains", ""]
    for dom, cnt in sorted(stats["domain_counts"].items(), key=lambda kv: (-kv[1], kv[0]))[:40]:
        lines.append(f"- `{dom}`: {cnt}")
    lines += [
        "",
        "## Policy",
        "",
        "Every web URL/repo is checked with `python3 tools/url_ledger.py check <url>` before any web fetch.",
        "Downloaded clones with 0 SQLite rows are only accepted as `DOWNLOADED_TOOL_OR_REF` when explicitly verified",
        "in `tools/url_ledger_tool_refs.json`; anything else fails `python3 tools/url_ledger.py sync --strict`.",
        "",
    ]
    if problems:
        lines += ["## Strict problems", ""]
        for p in problems[:200]:
            lines.append(f"- {p}")
        lines.append("")
    SUMMARY_PATH.write_text("\n".join(lines), encoding="utf-8")


def sync(strict: bool = False, db_path: Path = DB_PATH) -> int:
    rows, problems, stats = build_rows(db_path)
    con = sqlite3.connect(str(db_path))
    try:
        ensure_table(con)
        con.execute("DELETE FROM web_url_ledger")
        con.executemany(
            """INSERT OR REPLACE INTO web_url_ledger
               (canonical_url, domain, repo_slug, source_type, status, local_path,
                sqlite_rows, first_seen_in, notes, updated_at)
               VALUES (?,?,?,?,?,?,?,?,?,?)""",
            [
                (
                    r["canonical_url"], r["domain"], r["repo_slug"], r["source_type"],
                    r["status"], r["local_path"], r["sqlite_rows"], r["first_seen_in"],
                    r["notes"], r["updated_at"],
                )
                for r in rows
            ],
        )
        con.commit()
    finally:
        con.close()
    write_summary(rows, stats, problems)
    print(
        f"url_ledger: urls={stats['total_urls']} repos={stats['unique_repo_slugs']} "
        f"git_clones={stats['git_clones']} "
        + " ".join(f"{k}={v}" for k, v in sorted(stats["status_counts"].items()))
    )
    if problems:
        for p in problems[:25]:
            print(f"url_ledger: problem: {p}", file=sys.stderr)
        print(f"url_ledger: {len(problems)} strict problem(s)", file=sys.stderr)
        if strict:
            return 1
    else:
        print("url_ledger: strict OK (all downloaded data repos accounted for)")
    return 0


def check_urls(urls: list[str], db_path: Path = DB_PATH) -> int:
    if not db_path.is_file():
        for u in urls:
            print(f"NEW_URL {canonicalize_url(u) or u}")
        return 0
    con = sqlite3.connect(f"file:{db_path}?mode=ro", uri=True)
    try:
        has_table = con.execute(
            "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name='web_url_ledger'"
        ).fetchone()[0]
        for raw in urls:
            cu = canonicalize_url(raw) or raw
            row = None
            slug, _ = repo_slug_from_url(cu)
            if has_table:
                row = con.execute(
                    "SELECT status, sqlite_rows, local_path FROM web_url_ledger WHERE canonical_url=?",
                    (cu,),
                ).fetchone()
                if row is None and slug:
                    row = con.execute(
                        "SELECT status, sqlite_rows, local_path FROM web_url_ledger WHERE repo_slug=? ORDER BY sqlite_rows DESC LIMIT 1",
                        (slug,),
                    ).fetchone()
            if row:
                status, rows, lp = row
                print(f"SKIP (already scanned: {status}, rows={int(rows or 0)}) {cu}")
            else:
                print(f"NEW_URL {cu}")
    finally:
        con.close()
    return 0


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="WP29 web URL/repo/clone ledger")
    sub = parser.add_subparsers(dest="cmd")
    p_check = sub.add_parser("check", help="check URLs against web_url_ledger")
    p_check.add_argument("urls", nargs="+")
    p_sync = sub.add_parser("sync", help="rebuild web_url_ledger + summary")
    p_sync.add_argument("--strict", action="store_true")
    p_sync.add_argument("--db", default=str(DB_PATH))
    sub.add_parser("summary", help="print ledger summary from DB")
    args = parser.parse_args(argv)
    if args.cmd == "check":
        return check_urls(args.urls)
    if args.cmd == "summary":
        if not DB_PATH.is_file():
            print("no database", file=sys.stderr)
            return 1
        con = sqlite3.connect(f"file:{DB_PATH}?mode=ro", uri=True)
        try:
            n = con.execute("SELECT COUNT(*) FROM web_url_ledger").fetchone()[0]
            print(f"web_url_ledger rows={n}")
            for st, cnt in con.execute("SELECT status, COUNT(*) FROM web_url_ledger GROUP BY status ORDER BY status"):
                print(f"  {st}: {cnt}")
        finally:
            con.close()
        return 0
    return sync(strict=getattr(args, "strict", False), db_path=Path(getattr(args, "db", str(DB_PATH))))


if __name__ == "__main__":
    sys.exit(main())
