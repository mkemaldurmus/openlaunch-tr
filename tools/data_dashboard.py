#!/usr/bin/env python3
"""OpenLaunch-TR Live Read-Only Data Audit Dashboard (pure Python stdlib).

Opens ``data/openlaunch_unified.sqlite`` strictly read-only (``?mode=ro``)
and combines live table/ledger counts with actual disk counts for PDFs,
images (PNG/JPG/WEBP/SVG), multilingual docs, and RE scripts.

Usage:
    python3 -B tools/data_dashboard.py --selftest
    python3 -B tools/data_dashboard.py --host 127.0.0.1 --port 8765
"""

from __future__ import annotations

import argparse
import html
import json
import os
import sqlite3
import sys
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from urllib.parse import parse_qs, urlparse

ROOT = Path(__file__).resolve().parents[1]
DATA = ROOT / "data"
DB_PATH = DATA / "openlaunch_unified.sqlite"

SKIP_DIRS = {".git", ".venv", "node_modules", "__pycache__", "target"}
EXT_GROUPS = {
    "pdf": {".pdf"},
    "image": {".png", ".jpg", ".jpeg", ".webp", ".svg"},
    "doc": {".md", ".txt", ".rst", ".html"},
    "re_code": {".py", ".cs", ".rs", ".c", ".cpp", ".h", ".kt", ".ts", ".js", ".go", ".ps1", ".sh"},
    "structured": {".json", ".csv", ".tsv", ".xml", ".yaml", ".yml", ".dbc", ".xlsx", ".lbl", ".clb", ".cbf", ".odx", ".odx-d", ".pdx", ".sqlite", ".sql"},
}


def ro_conn() -> sqlite3.Connection:
    con = sqlite3.connect(f"file:{DB_PATH}?mode=ro", uri=True)
    con.row_factory = sqlite3.Row
    return con


def scan_disk_media() -> dict:
    counts = {k: 0 for k in EXT_GROUPS}
    bytes_by = {k: 0 for k in EXT_GROUPS}
    pdf_samples: list[dict] = []
    if not DATA.is_dir():
        return {"counts": counts, "bytes": bytes_by, "pdf_samples": pdf_samples}
    for dirpath, dirnames, filenames in os.walk(DATA):
        dirnames[:] = [d for d in dirnames if d not in SKIP_DIRS]
        for fn in filenames:
            ext = Path(fn).suffix.lower()
            fp = Path(dirpath) / fn
            try:
                sz = fp.stat().st_size
            except OSError:
                continue
            for grp, exts in EXT_GROUPS.items():
                if ext in exts:
                    counts[grp] += 1
                    bytes_by[grp] += sz
                    if grp == "pdf" and len(pdf_samples) < 40:
                        pdf_samples.append({
                            "rel_path": str(fp.relative_to(ROOT)),
                            "size_mb": round(sz / (1024 * 1024), 2),
                        })
    return {"counts": counts, "bytes": bytes_by, "pdf_samples": pdf_samples}


_MEDIA_CACHE: dict | None = None


def get_media(refresh: bool = False) -> dict:
    global _MEDIA_CACHE
    if _MEDIA_CACHE is None or refresh:
        _MEDIA_CACHE = scan_disk_media()
    return _MEDIA_CACHE


def build_summary(refresh: bool = False) -> dict:
    con = ro_conn()
    try:
        tables = {}
        for t in (
            "dtcs", "dids_pids", "routines", "proxi_coding", "ecus",
            "ecu_topology", "can_messages", "manuals", "seedkey_refs",
            "translations", "wmi", "sources", "dataset_ledger",
            "file_ledger", "web_url_ledger",
        ):
            try:
                tables[t] = con.execute(f"SELECT COUNT(*) FROM {t}").fetchone()[0]
            except sqlite3.Error:
                tables[t] = -1

        verified_nonzero = {}
        for t in ("dtcs", "dids_pids", "routines", "proxi_coding", "ecus", "ecu_topology"):
            try:
                verified_nonzero[t] = con.execute(
                    f"SELECT COUNT(*) FROM {t} WHERE vehicle_verified != 0"
                ).fetchone()[0]
            except sqlite3.Error:
                verified_nonzero[t] = -1

        ds_status = [
            dict(r) for r in con.execute(
                "SELECT status, COUNT(*) AS count, COALESCE(SUM(sqlite_rows),0) AS rows "
                "FROM dataset_ledger GROUP BY status ORDER BY count DESC"
            )
        ]
        file_status = [
            dict(r) for r in con.execute(
                "SELECT CASE WHEN status LIKE 'DUPLICATE_OF:%' THEN 'DUPLICATE_OF' ELSE status END AS status, "
                "COUNT(*) AS count, COALESCE(SUM(sqlite_rows),0) AS rows "
                "FROM file_ledger GROUP BY 1 ORDER BY count DESC"
            )
        ]
        url_status = [
            dict(r) for r in con.execute(
                "SELECT status, COUNT(*) AS count FROM web_url_ledger GROUP BY status ORDER BY count DESC"
            )
        ]
        formula_cov = {}
        for label, sql in (
            ("OBDb", "SELECT COUNT(*), SUM(CASE WHEN COALESCE(formula,'') != '' THEN 1 ELSE 0 END) FROM dids_pids WHERE scope LIKE '%obdb%' OR source LIKE '%/obdb/%'"),
            ("PSA-RE", "SELECT COUNT(*), SUM(CASE WHEN COALESCE(formula,'') != '' THEN 1 ELSE 0 END) FROM dids_pids WHERE source LIKE '%psa-re%'"),
            ("MB CBF", "SELECT COUNT(*), SUM(CASE WHEN COALESCE(formula,'') != '' THEN 1 ELSE 0 END) FROM dids_pids WHERE source LIKE '%cbf%'"),
            ("ALL dids_pids", "SELECT COUNT(*), SUM(CASE WHEN COALESCE(formula,'') != '' THEN 1 ELSE 0 END) FROM dids_pids"),
        ):
            tot, filled = con.execute(sql).fetchone()
            filled = filled or 0
            formula_cov[label] = {
                "total": tot,
                "with_formula": filled,
                "pct": round((100.0 * filled / tot), 1) if tot else 0.0,
            }

        brand_matrix = {}
        for col_tbl in ("dtcs", "dids_pids", "routines", "proxi_coding", "ecu_topology", "ecus", "seedkey_refs"):
            for r in con.execute(f"SELECT LOWER(COALESCE(brand,'unknown')) AS b, COUNT(*) AS c FROM {col_tbl} GROUP BY 1"):
                brand_matrix.setdefault(r["b"], {})[col_tbl] = r["c"]
        brands_sorted = sorted(
            brand_matrix.items(),
            key=lambda kv: sum(kv[1].values()),
            reverse=True,
        )[:40]

        banned_q = con.execute(
            "SELECT COUNT(*) FROM file_ledger WHERE status='QUARANTINED' "
            "AND (LOWER(reason) LIKE '%not wired%' OR LOWER(reason) LIKE '%deferred%')"
        ).fetchone()[0]
    finally:
        con.close()

    media = get_media(refresh=refresh)
    return {
        "db_path": str(DB_PATH),
        "db_mib": round(DB_PATH.stat().st_size / (1024 * 1024), 1),
        "tables": tables,
        "vehicle_verified_nonzero": verified_nonzero,
        "banned_quarantine_reasons": banned_q,
        "dataset_status": ds_status,
        "file_status": file_status,
        "url_status": url_status,
        "formula_coverage": formula_cov,
        "brands": [{"brand": b, **vals} for b, vals in brands_sorted],
        "disk_media": media["counts"],
        "disk_media_mb": {k: round(v / (1024 * 1024), 1) for k, v in media["bytes"].items()},
        "pdf_samples": media["pdf_samples"],
    }


def query_ledger(kind: str, q: str, status: str, limit: int) -> list[dict]:
    limit = max(1, min(limit, 500))
    like = f"%{q.strip()}%"
    con = ro_conn()
    try:
        if kind == "datasets":
            sql = "SELECT dataset, status, ingestor, file_count, ROUND(total_bytes/1048576.0,2) AS mb, sqlite_rows, license, reason FROM dataset_ledger WHERE 1=1"
            params: list = []
            if status:
                sql += " AND status=?"
                params.append(status)
            if q.strip():
                sql += " AND (dataset LIKE ? OR reason LIKE ? OR ingestor LIKE ?)"
                params.extend([like, like, like])
            sql += " ORDER BY sqlite_rows DESC, mb DESC LIMIT ?"
            params.append(limit)
        elif kind == "files":
            sql = "SELECT rel_path, dataset, ext, ROUND(size_bytes/1024.0,1) AS kb, status, sqlite_rows, ingestor, reason FROM file_ledger WHERE 1=1"
            params = []
            if status:
                if status == "DUPLICATE_OF":
                    sql += " AND status LIKE 'DUPLICATE_OF:%'"
                else:
                    sql += " AND status=?"
                    params.append(status)
            if q.strip():
                sql += " AND (rel_path LIKE ? OR dataset LIKE ? OR reason LIKE ?)"
                params.extend([like, like, like])
            sql += " ORDER BY sqlite_rows DESC, size_bytes DESC LIMIT ?"
            params.append(limit)
        elif kind == "urls":
            sql = "SELECT canonical_url, domain, repo_slug, status, local_path, sqlite_rows, notes FROM web_url_ledger WHERE 1=1"
            params = []
            if status:
                sql += " AND status=?"
                params.append(status)
            if q.strip():
                sql += " AND (canonical_url LIKE ? OR repo_slug LIKE ? OR notes LIKE ?)"
                params.extend([like, like, like])
            sql += " ORDER BY sqlite_rows DESC, canonical_url ASC LIMIT ?"
            params.append(limit)
        else:
            return []
        return [dict(r) for r in con.execute(sql, params)]
    finally:
        con.close()


INDEX_HTML = """<!doctype html>
<html lang="tr">
<head>
<meta charset="utf-8"/>
<title>OpenLaunch-TR — Canlı Veri Denetim Panosu</title>
<style>
  body { font-family: system-ui, -apple-system, sans-serif; background:#0f172a; color:#e2e8f0; margin:0; padding:20px; }
  h1, h2 { margin:0 0 10px 0; }
  h1 { font-size:22px; color:#38bdf8; }
  h2 { font-size:16px; color:#93c5fd; margin-top:20px; }
  .sub { color:#94a3b8; font-size:13px; margin-bottom:16px; }
  .grid { display:grid; grid-template-columns:repeat(auto-fill, minmax(175px, 1fr)); gap:10px; }
  .card { background:#1e293b; border:1px solid #334155; border-radius:8px; padding:12px; }
  .k { color:#94a3b8; font-size:12px; }
  .v { font-size:22px; font-weight:700; margin-top:4px; }
  .ok { color:#4ade80; } .warn { color:#facc15; } .bad { color:#f87171; }
  table { width:100%; border-collapse:collapse; margin-top:8px; font-size:12px; background:#1e293b; }
  th, td { border:1px solid #334155; padding:6px 8px; text-align:left; vertical-align:top; }
  th { background:#0b1220; color:#bae6fd; position:sticky; top:0; }
  tr:hover td { background:#273549; }
  .bar { display:flex; gap:8px; flex-wrap:wrap; margin:10px 0; align-items:center; }
  button, select, input { background:#0b1220; color:#e2e8f0; border:1px solid #475569; border-radius:6px; padding:6px 10px; font-size:13px; }
  button { cursor:pointer; background:#0284c7; border-color:#0284c7; font-weight:600; }
  button.tab { background:#1e293b; border-color:#475569; }
  button.tab.active { background:#0284c7; border-color:#0284c7; }
  .scroll { max-height:480px; overflow:auto; border:1px solid #334155; border-radius:6px; }
  .mono { font-family: ui-monospace, monospace; font-size:11px; word-break:break-all; }
</style>
</head>
<body>
<h1>OpenLaunch-TR — Canlı Veri Denetim Panosu (Salt-Okunur)</h1>
<div class="sub" id="meta">Yükleniyor...</div>
<div class="bar">
  <button onclick="loadSummary(true)">Disk + SQLite Yenile</button>
  <button class="tab active" data-t="overview" onclick="showTab('overview')">Genel &amp; Formül</button>
  <button class="tab" data-t="brands" onclick="showTab('brands')">Marka Matrisi</button>
  <button class="tab" data-t="datasets" onclick="showTab('datasets')">Klasör Defteri (284)</button>
  <button class="tab" data-t="files" onclick="showTab('files')">Dosya Defteri (34K)</button>
  <button class="tab" data-t="urls" onclick="showTab('urls')">Web URL Defteri (3.5K)</button>
  <button class="tab" data-t="media" onclick="showTab('media')">PDF / Görsel / RE Kod</button>
</div>
<div id="view"></div>
<script>
let SUMMARY = null, TAB = 'overview';
function fmt(n){ return (n ?? 0).toLocaleString('tr-TR'); }
function esc(s){ return String(s ?? '').replace(/[&<>"]/g, c => ({'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;'}[c])); }
async function loadSummary(refresh=false){
  const r = await fetch('/api/summary' + (refresh ? '?refresh=1' : ''));
  SUMMARY = await r.json();
  document.getElementById('meta').textContent =
    `DB: ${SUMMARY.db_mib} MiB (mode=ro) · not-wired/deferred karantina: ${SUMMARY.banned_quarantine_reasons} · vehicle_verified≠0: ${Object.values(SUMMARY.vehicle_verified_nonzero).reduce((a,b)=>a+b,0)}`;
  render();
}
function showTab(t){
  TAB = t;
  document.querySelectorAll('button.tab').forEach(b => b.classList.toggle('active', b.dataset.t===t));
  render();
}
function render(){
  if(!SUMMARY) return;
  const v = document.getElementById('view');
  if(TAB==='overview'){
    const t = SUMMARY.tables;
    const cards = Object.entries(t).map(([k,val])=>`<div class="card"><div class="k">${esc(k)}</div><div class="v">${fmt(val)}</div></div>`).join('');
    const fc = Object.entries(SUMMARY.formula_coverage).map(([k,o])=>`<tr><td>${esc(k)}</td><td>${fmt(o.with_formula)} / ${fmt(o.total)}</td><td class="${o.pct>=60?'ok':o.pct>20?'warn':'bad'}">%${o.pct}</td></tr>`).join('');
    const ds = SUMMARY.dataset_status.map(r=>`<tr><td>${esc(r.status)}</td><td>${fmt(r.count)}</td><td>${fmt(r.rows)}</td></tr>`).join('');
    const fs = SUMMARY.file_status.map(r=>`<tr><td>${esc(r.status)}</td><td>${fmt(r.count)}</td><td>${fmt(r.rows)}</td></tr>`).join('');
    const us = SUMMARY.url_status.map(r=>`<tr><td>${esc(r.status)}</td><td>${fmt(r.count)}</td></tr>`).join('');
    v.innerHTML = `<div class="grid">${cards}</div>
      <h2>Formül Kapsamı (dids_pids.formula dolu oranı)</h2><table><tr><th>Kaynak</th><th>Dolu / Toplam</th><th>%</th></tr>${fc}</table>
      <h2>Klasör Defteri (dataset_ledger)</h2><table><tr><th>Durum</th><th>Klasör</th><th>SQLite Satır</th></tr>${ds}</table>
      <h2>Dosya Defteri (file_ledger)</h2><table><tr><th>Durum</th><th>Dosya</th><th>SQLite Satır</th></tr>${fs}</table>
      <h2>Web URL Defteri (web_url_ledger)</h2><table><tr><th>Durum</th><th>URL</th></tr>${us}</table>`;
  } else if(TAB==='brands'){
    const cols = ['dtcs','dids_pids','routines','proxi_coding','ecu_topology','ecus','seedkey_refs'];
    const rows = SUMMARY.brands.map(b=>`<tr><td><b>${esc(b.brand)}</b></td>${cols.map(c=>`<td>${fmt(b[c]||0)}</td>`).join('')}</tr>`).join('');
    v.innerHTML = `<h2>İlk 40 Marka × Tablo Sayıları (tamamı vehicle_verified=0)</h2><div class="scroll"><table><tr><th>Marka</th>${cols.map(c=>`<th>${c}</th>`).join('')}</tr>${rows}</table></div>`;
  } else if(TAB==='media'){
    const m = SUMMARY.disk_media, mb = SUMMARY.disk_media_mb;
    const rows = Object.keys(m).map(k=>`<tr><td><b>${esc(k)}</b></td><td>${fmt(m[k])}</td><td>${fmt(mb[k])} MB</td></tr>`).join('');
    const pdfs = SUMMARY.pdf_samples.map(p=>`<tr><td class="mono">${esc(p.rel_path)}</td><td>${p.size_mb} MB</td></tr>`).join('');
    v.innerHTML = `<h2>Diskteki Gerçek Dosya Türleri (.git/.venv/node_modules hariç)</h2>
      <table><tr><th>Tür</th><th>Adet</th><th>Toplam Boyut</th></tr>${rows}</table>
      <h2>Örnek PDF Dosyaları (ilk 40 — SQLite manuals toplam: ${fmt(SUMMARY.tables.manuals)})</h2>
      <div class="scroll"><table><tr><th>Dosya</th><th>Boyut</th></tr>${pdfs}</table></div>`;
  } else {
    const opts = TAB==='datasets' ? ['','IN_SQLITE','EXTERNAL_TOOL','NO_USABLE_DATA','ATTACHED_SQLITE']
      : TAB==='files' ? ['','INGESTED','QUARANTINED','NON_DATA_CODE','RAW_TRACE','DUPLICATE_OF']
      : ['','DOWNLOADED_INGESTED','DOWNLOADED_TOOL_OR_REF','CHECKED_NO_DATA','DEAD_END_HTTP_OR_PAYWALL','REJECTED_POLICY'];
    v.innerHTML = `<div class="bar">
      <input id="q" placeholder="Ara (ör. fiat, .kt, gds4all, ddt4all...)" size="36" onkeydown="if(event.key==='Enter')loadLedger()"/>
      <select id="st" onchange="loadLedger()">${opts.map(o=>`<option value="${o}">${o||'Tüm durumlar'}</option>`).join('')}</select>
      <button onclick="loadLedger()">Filtrele</button>
    </div><div class="scroll" id="tbl">Yükleniyor...</div>`;
    loadLedger();
  }
}
async function loadLedger(){
  const q = document.getElementById('q').value || '';
  const st = document.getElementById('st').value || '';
  const r = await fetch(`/api/ledger?kind=${TAB}&status=${encodeURIComponent(st)}&q=${encodeURIComponent(q)}&limit=200`);
  const rows = await r.json();
  const el = document.getElementById('tbl');
  if(!rows.length){ el.innerHTML = '<p style="padding:12px">Kayıt bulunamadı.</p>'; return; }
  const cols = Object.keys(rows[0]);
  el.innerHTML = `<table><tr>${cols.map(c=>`<th>${esc(c)}</th>`).join('')}</tr>` +
    rows.map(row=>`<tr>${cols.map(c=>`<td class="mono">${esc(row[c])}</td>`).join('')}</tr>`).join('') + `</table>`;
}
loadSummary(false);
</script>
</body>
</html>
"""


class Handler(BaseHTTPRequestHandler):
    def log_message(self, fmt: str, *args) -> None:
        return

    def _send(self, code: int, body: bytes, ctype: str) -> None:
        self.send_response(code)
        self.send_header("Content-Type", ctype)
        self.send_header("Cache-Control", "no-store")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def do_GET(self) -> None:
        u = urlparse(self.path)
        qs = parse_qs(u.query)
        if u.path == "/":
            self._send(200, INDEX_HTML.encode("utf-8"), "text/html; charset=utf-8")
        elif u.path == "/api/summary":
            refresh = qs.get("refresh", ["0"])[0] == "1"
            data = build_summary(refresh=refresh)
            self._send(200, json.dumps(data, ensure_ascii=False).encode("utf-8"), "application/json; charset=utf-8")
        elif u.path == "/api/ledger":
            kind = qs.get("kind", ["datasets"])[0]
            q = qs.get("q", [""])[0]
            st = qs.get("status", [""])[0]
            lim = int(qs.get("limit", ["200"])[0])
            rows = query_ledger(kind, q, st, lim)
            self._send(200, json.dumps(rows, ensure_ascii=False).encode("utf-8"), "application/json; charset=utf-8")
        else:
            self._send(404, b"not found", "text/plain")


def selftest() -> int:
    s = build_summary(refresh=False)
    assert s["tables"]["dtcs"] > 0, "dtcs empty"
    assert s["tables"]["file_ledger"] > 0, "file_ledger empty"
    assert s["tables"]["web_url_ledger"] > 0, "web_url_ledger empty"
    assert s["banned_quarantine_reasons"] == 0, f"banned={s['banned_quarantine_reasons']}"
    print(
        f"data_dashboard selftest OK: db={s['db_mib']} MiB "
        f"dtcs={s['tables']['dtcs']} dids={s['tables']['dids_pids']} "
        f"routines={s['tables']['routines']} topo={s['tables']['ecu_topology']} "
        f"urls={s['tables']['web_url_ledger']} disk_media={s['disk_media']}"
    )
    return 0


def main() -> int:
    ap = argparse.ArgumentParser(description="OpenLaunch-TR read-only live data audit dashboard")
    ap.add_argument("--host", default="127.0.0.1")
    ap.add_argument("--port", type=int, default=8765)
    ap.add_argument("--selftest", action="store_true")
    args = ap.parse_args()
    if args.selftest:
        return selftest()
    srv = ThreadingHTTPServer((args.host, args.port), Handler)
    print(f"OpenLaunch-TR Data Dashboard (read-only): http://{args.host}:{args.port}/")
    try:
        srv.serve_forever()
    except KeyboardInterrupt:
        pass
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
