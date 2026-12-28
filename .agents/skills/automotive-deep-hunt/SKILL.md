---
name: automotive-deep-hunt
description: Exhaustive multi-language, multi-channel research methodology for hunting automotive ECU, DTC, DID, PID, PROXI, ODX, CLB, SGBD, CBF, DDB, CAN DBC, and flash/RE diagnostic datasets and parsers. Use before ever claiming an automotive dataset, format, or tool "doesn't exist", or when auditing/expanding OEM diagnostic coverage.
---

# Automotive Deep Hunt Skill

This skill defines the mandatory, exhaustive workflow for hunting automotive diagnostic data (ECUs, DTCs, UDS DIDs, OBD-II PIDs, measuring blocks, coding/adaptation tables, PROXI maps, CAN DBCs, wiring/pinout docs, and proprietary container parsers) for **OpenLaunch TR**.

---

## 0. Policy & Non-Negotiable Guardrails

1. **Personal & Non-Commercial Project (`kişisel, ticari değil`):**
   - Do **NOT** reject publicly accessible datasets or tools solely because they use `CC BY-NC`, `PolyForm Noncommercial`, or are unlicensed public GitHub repos.
   - Use them cleanly as **gitignored local runtime data** under `data/` or as **external CLI bridges** — never commit upstream third-party blobs, binaries, or copyrighted PDFs into git.
2. **Provenance & Honesty:**
   - Every imported/parsed record MUST carry `source` (URL/repo/commit or local path), `license` (or `"unlicensed-public-github"` / `"oem-manual-local"`), `confidence`, and `vehicle_verified: false`.
   - Never fabricate hardware verification. Software parsing proves framing/schema only; real-ECU behavior remains unverified until bench/vehicle tested.
3. **Hard Ethical & Safety Boundaries:**
   - **Never** bypass paywalls, logins, Cloudflare/Akamai blocks, or CAPTCHAs. Record blocked/login-gated sources honestly in the Dead-End Ledger and move on.
   - **Never** weaken `--mode real` (`SafetyMode::RealReadOnly`) or MCP read-only safety gates.
   - Unlimited broadband is available: verified diagnostic datasets of any useful size may be downloaded into gitignored `data/` after confirming real payload value (never download raw unparsed junk or LFS stubs).
4. **Never Say "Yok" Early:**
   - You may **never** conclude that a dataset, format, or extractor (e.g., VAG `.clb`/`.odx`, Fiat PROXI, BMW SGBD/`.prg`, Mercedes `.cbf`/`.smr-d`, Toyota `.ddb`, GM `.xef`, Ford `.vbf`) "doesn't exist" until you have completed **Phases 1 through 4** below.

---

## 1. Phase 1 — Mine Local `data/` Unlinked Assets FIRST

Before touching the web, check what is already sitting on disk in `/home/kemal/Desktop/openlaunch-tr/data/`.

1. **Check the Inventory Ledger:**
   - Read `docs/DATA_INVENTORY_REPORT.md` or inspect `tools/data_inventory.py` output for files marked `reference`, `binary`, `deferred`, or `quarantined` — these are often rich, unlinked assets already downloaded locally.
2. **Scan Brand & Global Folders:**
   - Inspect `data/<brand>/` (`vag`, `bmw`, `mercedes`, `stellantis`, `renault`, `ford`, `toyota`, `honda`, `nissan`, `hyundai`, `gm`, `mitsubishi`, `lada`, `ev`, `rising`) and shared folders (`data/automotive9`, `data/ddt4all`, `data/obdb`, `data/obdex`, `data/global`, `data/staged`, `data/test_tools`).
   - Look for nested archives or unparsed formats: `.dbc`, `.sym`, `.arxml`, `.odx`, `.pdx`, `.odx-d`, `.odx-f`, `.clb`, `.lbl`, `.cbf`, `.smr-d`, `.cff`, `.prg`, `.ipo`, `.grp`, `.ddb`, `.xef`, `.frf`, `.sgo`, `.vbf`, `.json`, `.xml`, `.csv`, `.tsv`, `.txt`, `.sqlite`, `.pdf`.
3. **Check Existing SQLite Coverage:**
   - Query `data/openlaunch_unified.sqlite` (read-only) to see exact current counts for the target brand/ECU/DTC/DID/PID so you hunt **real gaps**, not duplicates.
4. **Cold-Load Guard:**
   - Never auto-load `data/ddt4all` in default CLI `health`/`status`/MCP/CI runs (cold load > 120 s). Inspect targeted subdirectories directly when researching Renault/Dacia/Nissan.

---

## 2. Phase 2 — Multi-Language Search Matrix (10 Languages)

Automotive diagnostic knowledge is heavily fragmented by geography and OEM origin. Searching only in English misses 60–80% of real-world ECU data, coding tables, and RE repos.

### OEM-to-Language Priority Pairing
- **VAG (VW/Audi/Skoda/Seat/Porsche):** `DE`, `RU`, `EN`, `PL`, `ZH`
- **BMW / Mini:** `DE`, `EN`, `RU`, `PL`
- **Mercedes-Benz / Smart:** `DE`, `RU`, `EN`, `ZH`
- **Fiat / Alfa Romeo / Lancia / Iveco / Jeep:** `IT`, `PL`, `RU`, `TR`, `EN`
- **PSA (Peugeot / Citroën / DS / Opel):** `FR`, `RU`, `PL`, `TR`, `EN`
- **Renault / Dacia:** `FR`, `RU`, `TR`, `PL`, `EN`
- **Toyota / Lexus / Honda / Nissan / Subaru / Mazda / Mitsubishi / Suzuki:** `JA`, `RU`, `EN`, `ZH`
- **Hyundai / Kia / Genesis:** `KO`, `RU`, `EN`
- **Ford / GM / Chrysler:** `EN`, `RU`, `DE`, `PL`
- **Chinese OEMs & EVs (BYD, MG/SAIC, Chery, Geely, NIO, XPeng, Togg):** `ZH`, `EN`, `RU`, `TR`

### Concrete Search Term Matrix

| Lang | DTC / Fault Codes | Live Data / Measuring Blocks | Coding / Adaptation / PROXI | ECU / Module / Bus | Wiring / Manuals / RE |
|---|---|---|---|---|---|
| **EN** | `DTC`, `fault code`, `trouble code`, `freeze frame` | `DID`, `PID`, `UDS 0x22`, `measuring blocks`, `live data` | `coding`, `adaptation`, `PROXI alignment`, `variant coding`, `long coding` | `ECU`, `BCM`, `SGBD`, `CAN DBC`, `gateway` | `wiring diagram`, `pinout`, `SSP`, `seed-key`, `ODX`, `CBF` |
| **DE** | `Fehlercode`, `Fehlerspeicher`, `Ereignisspeicher` | `Messwertblöcke`, `Messwerte`, `Istwerte`, `Stellglieddiagnose` | `Codierung`, `Anpassung`, `Bedatung`, `Freischaltung` | `Steuergerät`, `Steuergerätebeschreibung`, `Kombiinstrument`, `CAN-Bus` | `Schaltplan`, `Stromlaufplan`, `Selbststudienprogramm`, `Labeldatei` |
| **RU** | `расшифровка кодов`, `коды ошибок`, `ошибки OBD` | `блоки измерений`, `параметры диагностики`, `группы измерений` | `кодирование`, `адаптация`, `прокси выравнивание`, `активация функций` | `блок управления`, `ЭБУ`, `шина CAN`, `приборка` | `распиновка`, `электросхема`, `дамп`, `прошивка`, `схема подключения` |
| **PL** | `kody błędów`, `kody usterek`, `pamięć błędów` | `bloki pomiarowe`, `parametry bieżące`, `wartości rzeczywiste` | `osiowanie proxy`, `kodowanie`, `adaptacja`, `konfiguracja` | `sterownik silnika`, `moduł komfortu`, `magistrala CAN` | `schemat elektryczny`, `opis pinów`, `wsad`, `diagnostyka` |
| **IT** | `codici errore`, `guasti`, `memoria errori` | `parametri`, `lettura parametri`, `valori reali` | `allineamento proxy`, `codifica`, `adattamento`, `mappa body computer` | `centralina`, `body computer`, `rete CAN`, `nodo` | `schema elettrico`, `pinout centralina`, `manuale officina` |
| **FR** | `codes défaut`, `défauts`, `lecture défauts` | `mesure paramètres`, `paramètres temps réel`, `valeurs mesurées` | `télécodage`, `apprentissage`, `codage`, `configuration BSI` | `calculateur`, `BSI`, `réseau CAN`, `boîtier` | `schéma électrique`, `revue technique`, `brochage`, `valise diagnostic` |
| **TR** | `arıza kodu`, `ariza kodu`, `hata kodu` | `ölçüm blokları`, `canlı veri`, `sensör değerleri` | `kodlama`, `adaptasyon`, `kalibrasyon`, `gizli özellik`, `proxy hizalama` | `beyin`, `motor beyni`, `can hattı`, `gövde kontrol` | `elektrik şeması`, `soket şeması`, `pin şeması`, `servis kılavuzu` |
| **JA** | `故障コード`, `ダイアグ`, `ダイアグコード` | `データモニタ`, `ライブデータ`, `アクティブテスト` | `カスタマイズ`, `コーディング`, `初期化`, `学習` | `制御ユニット`, `ECU`, `CAN通信`, `診断` | `配線図`, `整備書`, `修理書`, `端子配列` |
| **KO** | `고장코드`, `고장 진단`, `DTC 코드` | `데이터 분석`, `센서 데이터`, `강제 구동` | `코딩`, `초기화`, `학습`, `배리언트 코딩` | `제어기`, `ECU`, `CAN 통신`, `진단` | `배선도`, `정비지침서`, `회로도`, `핀배열` |
| **ZH** | `故障码`, `故障代码`, `诊断码` | `数据流`, `实时数据`, `动作测试` | `编码`, `匹配`, `刷隐藏`, `设码`, `初始化` | `控制单元`, `电脑板`, `CAN报文`, `诊断` | `电路图`, `维修手册`, `针脚定义`, `刷写` |

### Query Construction Tips
- Combine **OEM/chassis code** + **protocol/file extension** + **native term** (e.g., `"MQB" "0x22" OR "Messwertblöcke" site:github.com`, `"Fiat" "osiowanie proxy" bajt`, `"PSA" "télécodage" BSI JSON`, `"W205" "CBF" OR "SMR-D" github`, `"Toyota" "CAN" "DBC" OR "PID" 診断`).
- Search by **raw hex DIDs/CAN IDs** (e.g., `"0x22" "F190"`, `"7E0" "7E8"`, `"22 01 00"`) — hex identifiers transcend human language barriers!

---

## 3. Phase 3 — Multi-Channel Source Sweep

Never stop after a single GitHub search. Sweep **all 5 channels**:

### Channel A — Code Forges & Snippets
- **GitHub** (repositories, code search, forks, releases, issues/discussions — often the real table is attached in an Issue comment or a fork!)
- **GitLab**, **Codeberg**, **Bitbucket**, **Gitee** (vital for Chinese OEM/EV CAN & UDS repos), **SourceForge**, **GitHub Gists**, **HuggingFace Datasets**.

### Channel B — Web Archives & Public Mirrors
- **Wayback Machine (`web.archive.org`)** for dead enthusiast wikis, old `.lbl`/`.dbc`/CSV links, and removed OEM reference tables.
- **Archive.org** collections for public service manuals, SSPs, and legacy diagnostic reference docs.

### Channel C — Public OEM PDFs, SSPs & Body-Builder Guides
- VAG **Selbststudienprogramm (SSP)** PDFs (publicly hosted mirrors).
- OEM **Body Builder / Upfitter Guides** (Ford, Mercedes Sprinter, Fiat Ducato, Iveco, Renault Master, VW Crafter, Toyota) — these are **publicly published official PDFs** that frequently contain exact CAN IDs, bit layouts, pinouts, and diagnostic connector specs!
- Public SAE/ISO excerpts, university automotive engineering theses (often include real CAN/UDS logs and DBCs), and `tools/manuals_fetch.py` / `tools/ocr_schematics.py` targets.

### Channel D — Enthusiast Wikis & Public Forums
- Publicly readable wikis and threads (never bypass login walls):
  - Ross-Tech Wiki, Drive2.ru, AlfaOwner, FiatForum, MultiECUScan public forum, BimmerFest, E90Post, MBWorld, Planète-Citroën, Forum-Peugeot, Renault/Dacia forums, IH8MUD, RomRaider/NASIOC, FORScan public forum, OpenEV/MyNissanLeaf/SpeakEV.

### Channel E — Flash / RE / Proprietary Container Extractors
When raw open JSON/CSV tables are scarce, search for **open-source container parsers & RE extractors** that can read local user-supplied or publicly archived OEM diagnostic files:

| OEM / Family | Native Diagnostic / Flash Formats | Known Open-Source / RE Ecosystems to Search |
|---|---|---|
| **VAG** | `.clb`, `.lbl` (VCDS), `.odx`, `.pdx`, `.odx-d`, `.odx-f` (ODIS/ASAM), `.frf`, `.sgo` | `odxtools`, `frf`, `sgo_extract`, `vag-blocks`, `VW_Flash`, `Bri3d`, `jilleb`, `clb` parsers |
| **Fiat / Alfa / Stellantis** | PROXI byte maps, MES/AlfaOBD tables, PSA DiagBox/BSI XML/JSON | `psa-re` (`import_psa_re.py`), `arduino-psa-diag`, `fiat-proxi`, `multiecuscan` public byte maps |
| **BMW / Mini** | `.prg` (SGBD), `.ipo`, `.grp`, `.b2d`, FA/VO/CAFD | `ediabaslib`, `deep-obd`, `bimmercode` public cheat sheets, `esys` public CAFD/NCD maps, `BimmerUtility` public refs |
| **Mercedes-Benz** | `.cbf`, `.smr-d`, `.cff`, `.vsb`, `.smr-f` | `caesar-suite`, `Diogenes`, `open-smr-d`, `rnd-ash/ultimate-nag52`, `Vediamo`/`DTS` public RE parsers |
| **Toyota / Lexus** | `.ddb`, Techstream/TIS PIDs, `.cuw` | `commaai/opendbc`, `OBDb`, `toyota-obd2`, `Techstream` public PID CSVs, `prius-can` |
| **Ford / Mazda** | `.vbf`, AS-BUILT hex blocks, FORScan PIDs | `vbf` extractors, `FORScan` public spreadsheets, `OBDb`, `commaai/opendbc` |
| **Renault / Dacia / Nissan** | DDT2000 XML/JSON (`ddt4all`), Consult | `ddt4all`, `pyren`, `pyclip`, `nissan-consult`, `OBDb` |
| **GM / Opel** | `.xef`, `.bin`, GMLAN / Global-A/B DIDs | `gm-lan`, `opendbc`, `OBDb`, `vxdiag`/`dps` public archives |
| **Subaru / Honda / Hyundai / Kia / EV** | RomRaider XML, SSM, `.hds`, BMS UDS DIDs | `subaru-dit-defs`, `RomRaider`, `OBDb`, `JejuSoul/OBD-PIDs-for-HKMC-EVs`, `EVNotify`, `CanZE` |

---

## 4. Phase 4 — Strict Verification, Filtering & Dead-End Ledger

Every candidate source MUST pass strict verification before being reported as "found" or integrated.

### 1. Reject Fake / Hollow Hits Immediately
Inspect the actual raw bytes / response before trusting any URL or file:
- **HTML SPA shell** (`<!DOCTYPE html>`, React/Next/Vue empty root div, JS redirect) -> **REJECT**
- **HTTP 403 / 404 / 429 / 503** or **Cloudflare / Akamai / Turnstile** challenge -> **REJECT** (log in Dead-End Ledger; never bypass)
- **Git LFS pointer** (`version https://git-lfs.github.com/spec/v1`) without actual binary content -> **REJECT**
- **Login / paywall gated** -> **REJECT** (log in Dead-End Ledger; never bypass)
- **Generic SAE J2012 P0xxx copy-paste** disguised as "OEM database" -> **REJECT** as duplicate

### 2. Inspect Real Payload & Schema
For every accepted source, verify and record:
- Exact file types, schema/columns, encoding, and **actual row/ECU/DTC/DID/PID counts**.
- Whether values are human-readable descriptions, scaling formulas (`offset`, `factor`, `unit`, `bitmask`), or raw hex only.
- Commit hash / release tag / download date and SHA-256 (for downloaded files).

### 3. 5-Filter Evaluation (Personal / Non-Commercial Edition)
Evaluate each candidate across all 5 filters:
1. **Real data / working parser:** Verified non-empty payload and parseable schema.
2. **License & provenance:** Record exact license (`MIT`, `Apache-2.0`, `GPL-3.0`, `CC BY-NC`, `PolyForm Noncommercial`, `unlicensed-public-github`, etc.). Non-commercial / unlicensed public repos are **accepted** for gitignored `data/` or external CLI bridges — never committed to git.
3. **Deduplication / gap-fill value:** Quantify what new OEMs, ECUs, DTCs, DIDs, PIDs, or bitmaps it adds over `openlaunch_unified.sqlite`.
4. **Read-only safety compatibility:** Must map cleanly to read-only diagnostics (`0x19`, `0x22`, OBD-II, passive CAN) or clearly tagged reference metadata with `vehicle_verified: false`. Never relaxes `--mode real` or MCP locks.
5. **Integration cost:** Direct loader vs. Python stdlib importer under `tools/` vs. external CLI bridge.

### 4. Mandatory Dead-End Ledger
Always log every negative or blocked result so future agents **never** waste a turn re-searching it:

```markdown
### Dead-End Ledger (YYYY-MM-DD)
| Target / OEM | URL / Source | Channel | Status / Reason | Date |
|---|---|---|---|---|
| Example OEM | https://... | Forum / GitHub / PDF | HTTP 403 Akamai / Login-gated / LFS pointer only / Proprietary encrypted | YYYY-MM-DD |
```

---

## 5. Output & Integration Checklist

When reporting findings from an `automotive-deep-hunt` pass:
1. **Summary table of verified hits** with: `OEM`, `Data Type` (DTC/DID/PID/PROXI/DBC/Parser), `Source URL`, `License`, `Verified Schema & Counts`, `Gap Filled`, `Recommended Path` (`data/<brand>/...` gitignored or CLI bridge).
2. **Local `data/` unlinked assets found** (if any).
3. **Dead-End Ledger** with exact URLs and failure reasons.
4. **Post-import verification reminders** (when an implementation agent actually imports the data):
   - Keep raw/derived files under gitignored `data/`.
   - Preserve `source`, `license`, `confidence`, `vehicle_verified: false`.
   - Update `tools/data_inventory.py` and verify `python3 tools/data_inventory.py --strict` reports `skipped=0`, `unaccounted=0`.
   - Rebuild/test `openlaunch_unified.sqlite` via `tools/build_unified_sqlite.py` and `tools/test_unified_sqlite.py`.

## Mandatory URL Ledger Check (WP29)

Before ANY web search/fetch/download (including GitHub/GitLab/Codeberg pages,
raw files, manifests or datasets), run:

```bash
python3 tools/url_ledger.py check <url...>
```

* `SKIP (already scanned: <status>, rows=<n>)` → do **not** re-scan or re-fetch
  the URL/repo; reuse the recorded local clone or mark the dead end in notes.
* `NEW_URL` → allowed to fetch once, then record it via
  `python3 tools/url_ledger.py sync --strict` (which also regenerates
  `docs/WEB_URL_LEDGER_SUMMARY.md`).
* Never fetch paywalled/403/Akamai/Cloudflare/login-gated URLs; record them as
  `REJECTED_POLICY`/`DEAD_END_HTTP_OR_PAYWALL` instead.
* Every downloaded repo with `0` SQLite rows must be explicitly verified in
  `tools/url_ledger_tool_refs.json` as `DOWNLOADED_TOOL_OR_REF`; otherwise
  `url_ledger.py sync --strict` fails.

## Solution-First & Dated Primary-Evidence Rule (WP30)

* Never conflate "no offline/pirated crack exists" with "the problem cannot be solved". Always verify current dated official vendor/OEM channels (licensed cloud integrations like OBDeleven SFD/SFD2, `VCTool`-style `SFD2 Writer` challenge+payload token bridges, EU Reg. 2018/858 RMI hourly/daily OEM PassThru portals, `SAE J2534-2` `J1962_PINS` single-box pin multiplexing, and JLCPCB DDP custom PCBA) and return an actionable legal engineering solution with verified prices.
* Never claim local `data/` ingestion is complete until `tools/verify_16gb_deterministic.py` (`banned_quarantine_reasons == 0` — `"not wired"` / `"deferred"` excuses are banned!) and `tools/test_unified_sqlite.py` pass 100%.
