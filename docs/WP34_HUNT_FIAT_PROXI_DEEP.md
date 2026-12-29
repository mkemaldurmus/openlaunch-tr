# WP34 Deep Hunt Report — Fiat / Alfa Romeo / Jeep PROXI Byte Maps

> **Date:** 2026-12-28 | **Work Package:** WP34_Fiat_Proxi_Deep_Hunt (research-only pass)
> **Vehicle verification:** **all extracted records `vehicle_verified: false`** (no bench/vehicle writes or verification performed).
> **Hard constraints honored:** `.rs` files untouched, `data/openlaunch_unified.sqlite` untouched (read-only `mode=ro` queries only), no `git commit`/`git push`, `tools/url_ledger.py check` run read-only before every direct fetch/clone. `url_ledger.py sync --strict` was intentionally **not** run because it edits SQLite (user prohibited SQLite edits). No paywall/login/Cloudflare/Turnstile/CAPTCHA was bypassed; blocked/gated sources are recorded honestly below.
> **Downloads:** strictly under gitignored `data/staged/wp34_fiat_proxi/raw/`; structured outputs under `data/staged/wp34_fiat_proxi/extracted/`.
> **Safety:** PROXI/config writes (`0x2E`, `0x31`, `0x27`, raw PROXI writes) remain reference-only; any future real use must stay behind `SafetyMode::RealWrite` + full original PROXI backup + KOEO/KOER gates; `RealReadOnly`/MCP read-only must not be weakened. SGW bypass (hardware 12+8) is required on MY2018+ FCA.

---

## 1. Exact Counts (Baseline vs Extracted)

### 1.1 Read-only SQLite baseline (`proxi_coding`)
| Brand | Total rows | Rows with `byte_index` | Distinct `byte_index` | Notes |
|---|---:|---:|---:|---|
| fiat | **188** | 53 | **44** | consistent with user baseline "188 fiat rows" |
| alfaromeo | 30 | 30 | 28 | existing WP22/WP28/WP33 rows |
| jeep | **0** | 0 | 0 | consistent with user baseline "0 jeep rows" |

### 1.2 Newly extracted staged records
| Source group | Entries | Brand breakdown | Notes |
|---|---:|---|---|
| Local `data/stellantis/psa-re` config maps (`local_psa_re_proxi_config_maps.json`) | **552** | fiat 552 | Apache-2.0, commit `b4f092cdd1f8001bb20d1d11861ddaf6c6c76ef2` |
| Web/deep-hunt byte maps (`web_proxi_findings_wp34.json`) | **50** | alfaromeo 33, fiat 12, jeep 5 | 48 `forum_reported`, 2 `multi_source_confirmed`; all `vehicle_verified:false` |
| **Combined deduplicated** (`wp34_proxi_deduped.json`) | **602** | fiat 564 (552 local + 12 web), alfaromeo 33, jeep 5 | exact duplicates removed: **0**; all 602 have `byte_index`, `source`, `license`, `confidence`, `vehicle_verified:false` |

### 1.3 Local layout breakdown (552 entries)
| Layout / record | Bytes | Access (source) | Entries | Source file |
|---|---:|---|---:|---|
| BCM DID `0x2023` — `MCV_*` | 82 | read-write | 98 | `data/stellantis/psa-re/diag/FIAT.full/BSI/BCM/dids/2023.yml#params` |
| BCM DID `0x2023` alternative — `X250FL_BCM_V2` | **250** | read | 153 | same YAML `#alternatives[0].params` |
| BCM DID `0x2023` alternative — `X250FL_BCM_V1` | 247 | read | 105 | same YAML `#alternatives[1].params` |
| BCM config DIDs `0x2947`, `0x2949`, `0x3FFF` | 1/1/2 | read-write/write/read-write | 9 (5+1+3) | `.../BCM/dids/2947.yml`, `2949.yml`, `3FFF.yml` (via `dids.json`) |
| NBC LID `0x23` config/status block | 74 | read (kind `live` in source) | 106 | `.../BSI/NBC/lids/23.yml` (via `lids.json`) |
| NBC LID `0xA1` config flags/options | 20 | read-write | 70 | `.../BSI/NBC/lids/A1.yml` |
| NBC LID `0xA2` presence block | 20 | read-write | 4 | `.../BSI/NBC/lids/A2.yml` |
| NBC LID `0x25` alarm/remote config | 1 | read-write | 5 | `.../BSI/NBC/lids/25.yml` |
| NBC LID `0x29` `CONFIG_FLAG_3` | 1 | write | 1 | `.../BSI/NBC/lids/29.yml` |
| NBC LID `0x90` VIN | 17 | read-write | 1 | `.../BSI/NBC/lids/90.yml` |
| **Total** | | | **552** | |

### 1.4 Distinct byte coverage / net-new estimate (read-only comparison)
| Brand | Extract distinct start bytes | Extract covered bytes (expands spans) | Existing SQLite distinct bytes | Combined distinct covered bytes | Net-new covered bytes vs SQLite |
|---|---:|---:|---:|---:|---:|
| fiat | **102** (range 1..250) | **104** | 44 | 116 | **72** |
| alfaromeo | 23 (31..202) | 23 | 28 | 35 | **7** |
| jeep | 4 (1, 68, 123, 133) | **6** (1..3 header + 68,123,133) | 0 | 6 | **6** |

Web-only net-new distinct byte indices (start byte not present in existing SQLite):
- **Fiat (5):** `58, 59, 76, 106, 134` (plus 7 enrichment rows on existing bytes: 42,51,107,121,123,130,136)
- **Alfa Romeo (7):** `31, 39, 114, 121, 166, 167, 177` (13 web entries on these/new bytes; others enrich existing 58,59,74,78,88,108,112,115,126,148,156,157,159,161,174,202)
- **Jeep (4):** `1, 68, 123, 133` (all 5 jeep web entries are new because jeep baseline is 0 rows)
- Local `psa-re` maps contribute **69** new distinct start byte indices / **71** new covered byte indices for fiat, and **358** local entries cover at least one new byte (`local_new_entries_start_byte_not_in_db=353`).

---

## 2. STEP 1 — Local `data/` Audit (First Pass)

### 2.1 What was found locally and extracted
- **`data/stellantis/psa-re/diag/FIAT.full/BSI/BCM/dids/2023.yml`** (Apache-2.0; commit `b4f092cdd1f8001bb20d1d11861ddaf6c6c76ef2`; sha256 `08a1798ed51cc14ec9fe698ad272e0df6d6ee10ddf40e6108ee770c2cedae9be`):
  - Previously only 4 metadata rows (`wp32_fiat_bcm_proxi_did`: 0x2023/2947/2949/3FFF) existed in SQLite; **the full 98-parameter 82-byte MCV_* map and two alternate 250-byte (`X250FL_BCM_V2`, 153 params) / 247-byte (`X250FL_BCM_V1`, 105 params) maps were unextracted**.
  - Extracted all **356** parameter entries into `local_psa_re_proxi_config_maps.json` with byte index, raw bits (`byte.bit` / range), computed bit mask, type, English comment, values map, units/factor where present.
  - Examples: bytes 1-11 `CONFIGURATION_CODE`, 22-25 production date BCD, 26/34/42 presence/factory-configured flags, 81 engine/body shape, 82 alternator class, 240/243/246/247/250 late-byte options in 250-byte layout. Full list is in JSON (not truncated).
- **`data/stellantis/psa-re/diag/FIAT.full/BSI/NBC/lids/{23,25,29,90,A1,A2}.yml`** (via local parsed `lids.json`):
  - Unextracted **NBC 74-byte LID 0x23 configuration/status block (106 params)** and **LID A1 (20 bytes, 70 params) / A2 (20 bytes, 4 params)** + config LIDs 25/29/90 = **187 entries**.
  - LID 0x23 includes `CONFIGURATION_CODE`, `CONFIGURATION_TOOL_CODE`, `DATE_OF_PRODUCTION`, BSI/IPC/radio/telematic/ECU/ABS presence, factory-configured flags, etc. Treated as **PROXI-like Fiat Ducato 250 config maps** with caveat that source labels LID 0x23 as `kind: live/read` and A1/A2 as `config/read-write`.
- **Local WP28 unlinked Jeep data:** `data/stellantis/wp28_proxi_hunt/proxi_wp28_net_new_map.json` entries whose models list explicitly includes **Jeep Renegade (BU)** were stored in SQLite only under `brand='fiat'`, leaving jeep at 0:
  - Byte 1 header `33 38 33` ('383' 500X/Renegade), byte 68 bit5 AHB `0x89`/`0xA9`, byte 133 bit4 AHB menu `0x42`/`0x52`.
  - Re-branded/extracted as **3 Jeep Renegade entries** in `web_proxi_findings_wp34.json` (source `local_staged_asset`, original source forumfree 500X/Renegade AHB retrofit).
- **Local Ludem Alfa Can docs:** `data/stellantis/wp22_deep_hunt/ludem-alfa-can/docs/funzioni/multiecuscan.md` + `telefono.md`:
  - Independently confirm **Alfa Giulia/Stelvio byte 166 bit 2 = HAS enable (`xxxxx1xx`)**; local HTML/README mention this was unlinked from SQLite. Extracted as multi-source corroboration for PDF byte166 bit2.

### 2.2 Local files audited with no additional unextracted byte maps
- `data/stellantis/fiat_tr/parsed/fiat_proxi_bytes_verified.json` (16 byte rows) — already represented in SQLite (`proxi_byte` rows 61414-61429); no additional unextracted bytes.
- `data/stellantis/wp22_deep_hunt/proxi_community_map_wp22.json` (12 Alfa + 10 Fiat entries) — already in SQLite.
- `data/stellantis/wp24_deep_hunt/proxi_tipo356_wp24.json` (4 bytes) — already in SQLite.
- `data/stellantis/wp28_proxi_hunt/proxi_wp28_net_new_map.json` (17 net-new + 3 cross-platform enrichments) — already in SQLite under fiat/alfa; only the 3 Jeep-relevant rows were unlinked by brand (above).
- `data/staged/wp33_remaining_gaps/fiat_remaining/proxi_wp33_net_new_fiat_alfa.json` (15 new + 3 enrichments) — already inserted in SQLite; structure notes reused in report.
- `data/stellantis/fiat_tr/forums/fkp_*.html`, `tipo_forum_de_9576.html`, `fiat500_de_carplay_p4.html`, `fkp_tipo_radio_navi_46369.html`, `fkp_tipo_drl_44280.html`, `fkp_osiowanie_proxy_p1..p12.html`: PROXI byte references are bytes 51,60,68,86,109,121,123,132,133,136,139,148,157,158,159,160,235 (already in SQLite) plus failure notes (byte 86 ETM `[102A]`, byte 68=C1 failed alignment, bytes 7-11 auto-checksum, 149/157/160/164/235 lengths). No unseen byte index found; failure/experiment notes captured in `web_proxi_findings_wp34.json -> experiment_notes`.
- `data/stellantis/fiat_tr/pdfs/fl_proxi_1.pdf/.txt` (Fiat Tipo 356 training manual): no byte map, but **authoritative local procedure text**: PROXY file ≤255 bytes; BCM master + per-module slices; Restore Proxy rewrites BCM via wiTECH; Proxy Alignment distributes slices; alignment always after restore; ORC airbag example. Captured as structure note.
- `data/stellantis/fiat_tr/fiatcan/initproxi/initproxi.c` + `FiatProtocol.py`: legacy B-CAN PROXI transport IDs `0x1E114000` (body proxi query), `0x1E114003`/`0x1E11401A` node responses, `0x1E114021` Blue&Me proxi reply, `0x0E094021#000A` boot status, `0x0E094003` keepalive -> captured in `SN-BCM-TRANSPORT`.
- `data/stellantis/wp28_proxi_hunt/fca_uds_write_routines_wp28.json`: BCM/NBC UDS TX/RX `0x18DA40F1` / `0x18DAF140` + 0x2E/0x31/0x27 flow (reference only) -> captured.
- `data/stellantis/fiat_tr/pdfs/nhtsa_proxi.pdf/.txt`: Fiat 500X IPC flash + Restore Configuration/Proxi Alignment TSB; no byte map.
- `data/stellantis/fiat_tr/docs/attivazione-aa-carplay-fiat-tipo-2015-v2.it.en.pdf/.txt`, `akhu_proxi_gist.txt`: already extracted bytes 121/123/130/148/157/158/159/160/235.
- `data/stellantis/wp28_proxi_hunt/baccable/UDS_parameters.xlsx`: DPF/live PID sheet, no PROXI map.
- `data/stellantis/multiecuscan/supported_vehicles.json`: model/ECU support only, no PROXI bytes.
- `data/stellantis/fiat_tr/parsed/fiat_fca_29bit_uds_pids.json` / `clubalfa_obd2_pids_raw.json`: PIDs, no PROXI bytes.
- `data/stellantis/wp23_deep_hunt/*` (latonita Jeep CAN, x290-body-can, etc.): CAN/DPF signal maps, not PROXI byte maps (list of audited clones); no PROXI byte maps found in `fiatcan` traces beyond protocol IDs.

### 2.3 Local files audited with old/existing values (no net-new byte maps)
- `data/automotive9/{Fiat,AlfaRomeo}.json`, `data/stellantis/obdb/*`, `data/stellantis/caruspex/*`, `data/global/erdesigns-delphi-obd/catalogs/stellantis.json` (found `witech_proxi_align` routine only, no byte map; `ERD.Coding.Stellantis.pas` documents generic Stellantis Proxi block framing `ID(2 BE) Length(1) Value` records), `data/global/css-vehicle-can-dbc-files/*` (CAN DBCs not PROXI byte maps).
- `data/stellantis/stellantis-config-messer/zones.json` / `bsi-mapped-params.json`: PSA BSI telecoding zones (already imported under brand `stellantis` as 2966 telecoding rows), not FCA PROXI byte-index maps.

---

## 3. STEP 2 — Multi-Language Web Deep Hunt

### 3.1 Search matrix executed
Searched EN/IT/PL/RU/TR/DE across GitHub/GitLab/Codeberg/Gists, public forums (fiatforum, fiatklubpolska, clubtipo.eu, fiat-tipo.eu, clubalfa, alfaholicy, alfaowner, stelvioforum, giuliaforums, jeeprenegadeforum, forumfree, mhhauto, multiecuscan forum, myjeepcompass, jeep-forum.de), public PDFs/attachments, vendor procedure docs, Russian carmasters/4PDA/drive2, Turkish blogs/vendor pages.
- Queries included: model+`proxi`/`proxy`+`byte`/`bajt`/`bajty`/`байты`/`byte`/`Byte`, `OUTPUTDJIT`, `byte 166`, `byte 123`, `byte 68`, `byte 106`, `proxi map`/`mappa proxi`/`таблица`/`legenda byte`, `allineamento proxy`, `osiowanie proxy`, `proxy hizalama`, `прокси выравнивание`.
- Direct fetches performed only after `url_ledger.py check`; exact fetched/snippet/dead-end ledger in `extracted/wp34_sources_and_dead_ends.json` and §8 below.

### 3.2 Every web byte-map entry found (50 entries, deduplicated)
The table below is the complete list of 50 web entries; full values/notes/source quotes are in `web_proxi_findings_wp34.json` / `wp34_proxi_deduped.json`.

#### A. Alfa Romeo Giulia (952) / Stelvio (949) — 26 entries from `PROXICONFIG.xlsx` PDF (community compilation, 23 feature rows)
Source PDF: `https://www.giuliaforums.com/attachments/proxiconfig-pdf.135921/` — HTTP 200, 199,017 bytes, sha256 `0f2d60c6dac83b9a1fe07248669c9750c76375fc794b8858aa8d01266ccb5753`, local copy `raw/giulia_forums_proxiconfig_pdf.bin`. PDF caveat: **"NAFTA vehicles only. Probably correct in most cases for EMEA and others but not confirmed as yet."** License: no explicit license on PDF; public-forum-reference; confidence `forum_reported`; `vehicle_verified:false`.

| # | Byte.bit (mask) | Feature | Values / meaning | Ref / notes |
|---:|---|---|---|---|
| 1 | 31.6 (`0x40`) | OEM external amplifier | `x0xxxxxx` disabled; `x1xxxxxx` installed (mid-grade/HK only) | thread **audio-system-information-for-aftermarket-additions.48684** |
| 2 | 39.6 (`0x40`) | Engine sound enhancement | `x0xxxxxx` disabled; `x1xxxxxx` enabled | only models with module installed |
| 3 | 58.1 (`0x02`) | Comfort windows | `xxxxxx0x` off; `xxxxxx1x` on | later MES has menu; country code side effects |
| 4 | 59.2 (`0x04`) | Headlight washers | `xxxxx0xx` off; `xxxxx1xx` on | **conflict** with WP28 key-fob row and byte59 bit7 cornering claim |
| 5 | 74.3 (`0x08`) | Easy Entry/Exit | `xxxx0xxx` disabled; `xxxx1xxx` enabled | requires CSWM 9.0 |
| 6 | 78.6 (`0x40`) | Auto-On Comfort (seats/wheel on remote start/pushbutton) | `x0xxxxxx` off; `x1xxxxxx` on (<39°F; ETM menu MY2021+) | existing WP33 byte78 bit6 corroborated |
| 7 | 88 full | DNA Race mode addition | values cross-referenced from WP22: `0xAC` stock, `0xCC` DNA+Race, `0xEC` DNA/Sport | PDF references thread **how-to-enable-race-mode-on-non-qv-2017-2019.46258** |
| 8 | 112.5 (`0x20`) | Base / external amp audio | PDF printed disabled `xx1xxxxx`, enabled `xx0xxxxx`; note says enabled=line driver, disabled=base internal amp | **conflict** with forum experiments below; do not trust polarity blindly |
| 9 | 121.0 (`0x01`) | Compass display on IPC | `xxxxxxx0` off; `xxxxxxx1` on | only vehicles with compass module |
| 10 | 126.5 (`0x20`) | Wiper afterwipe | `xx1xxxxx` off; `xx0xxxxx` on | existing WP22/PDF wording consistent |
| 11 | 126.7 (`0x80`) | Fob panic button | `0xxxxxxx` disabled (panic nonfunctional); `1xxxxxxx` enabled | PDF columns |
| 12 | 148.5 (`0x20`) | Auto-On Comfort menu in ETM | `xx0xxxxx` off; `xx1xxxxx` on | existing WP33 byte148 bit5 corroborated |
| 13 | 156.4-5 (`0x30`) | Paddle shifter Neutral (EU) | `xx01xxxx` disabled (US); `xx00xxxx` enabled (EU neutral) | existing WP22 row |
| 14 | 159.6 (`0x40`) | Traffic Sign Recognition (TSR) enable | `x0xxxxxx` off; `x1xxxxxx` on | MY2020+, ACC+navigation |
| 15 | 159.7 (`0x80`) | TSR menu | `0xxxxxxx` off; `1xxxxxxx` on | |
| 16 | 166.0-1 (`0x03`) | Driver Attention Assist (DAA) | `00` off, `01` VP only, `10` IPC only, `11` IPC+VP | MY2020+ radar+front camera |
| 17 | 166.2 (`0x04`) | Highway Assist (HAS) | `xxxxx0xx` off; `xxxxx1xx` on | **multi_source_confirmed** with local Ludem docs (byte166 bit2) |
| 18 | 166.3 (`0x08`) | Intelligent Speed Control (ISC) | `xxxx0xxx` off; `xxxx1xxx` on | ACC+TSR activated required |
| 19 | 166.4-5 (`0x30`) | Lane Assist | `xx00xxxx` disabled (implied), `xx01xxxx` LDW, `xx10xxxx` LKA, `xx11xxxx` ALM | 0x23 observed = bits5-4 `10` |
| 20 | 166.6 (`0x40`) | Blind Spot Monitoring (BSM) | `x0xxxxxx` off; `x1xxxxxx` on | requires rear radar sensors |
| 21 | 166.7 (`0x80`) | Traffic Jam Assist (TJA) | `0xxxxxxx` off; `1xxxxxxx` on | needs steering wheel button |
| 22 | 177.6 (`0x40`) | ISC menu on display | `x0xxxxxx` off; `x1xxxxxx` on | |
| 23 | 202.0 (`0x01`) | TSR offset | `xxxxxxx0` off; `xxxxxxx1` on | MY2020+, ACC+navigation |
| 24 | 115 full (`0xFF`) | AA/ACP USB media hub code | required `0x15` | AA/ACP |
| 25 | 157.0 (`0x01`) | AA/ACP enable | bit0 `0` off / `1` on | AA/ACP |
| 26 | 161 full (`0xFF`) | AA/ACP companion code | required `0x03` | AA/ACP |

#### B. Alfa Romeo additional web findings (7 entries)
| Byte.mask | Feature / values | Models / platform | Source & confidence |
|---|---|---|---|
| **167.3 (`0x08`)** | Steering wheel hands sensor SWSM presence: `xxxx0xxx` absent; `xxxx1xxx` present | Giulia 952 / Stelvio 949 | giuliaforums L2 activation thread (search snippet; direct 202) — `forum_reported` |
| **114 full** | ETM audio output companion: `0x70` default; `0x72` with HK config (112=0x20,121=0xC8); `0x00` observed in base/line-driver test | Giulia/Stelvio ETM Gen1/2 | giuliaforums thread 61894 snippet — `forum_reported`, experimental |
| **112 full values** | ETM audio: `0x00` Base Mode; `0x20` OEM Amplifier (HK); `0x30` Line Driver (attempt failed ETM Gen1); `0x40` Line Driver volume 0-79 | Giulia/Stelvio ETM | giuliaforums thread 61894 snippet — `forum_reported`; **conflicts with PDF row 8** |
| **121 full values** | Speaker/amp config: `0xCA` front midbass+tweeter/rear midbass+tweeter; `0xBA` front full-range/rear full-range (tested, no effect observed); `0xC8` observed with HK (112=0x20,114=0x72) | Giulia/Stelvio ETM | giuliaforums thread 61894 snippet — `forum_reported` |
| **174.1 (`0x02`)** | Static Bending Lights (SBL) presence hypothesis (`bit1`); **conflicts** with WP28 byte174 mirroring-companion 0x00/0x02 | Giulia 952 / Stelvio 949 | giuliaforums thread 58221 snippet — `forum_reported`, conflict flagged |
| **108 full** | Remote start/fob: `0x06` EU stock off; `0x07` remote start enabled (AT) | Giulia/Stelvio | Alfa Romeo Portal thread 4790 downloaded HTML — `forum_reported`; corroborates existing WP28 |
| **59.7 (`0x80`)** | Conflicting claim: cornering lights responsibility; user says never seen bit7 active on xenon | Giulia/Stelvio | giuliaforums thread 58221 snippet — `forum_reported`, low confidence, **conflict** with PDF byte59 bit2 and WP28 |

#### C. Fiat web findings (12 entries)
| Byte.mask | Feature / values | Models / platform | Source & confidence |
|---|---|---|---|
| **42 full** | Engine type: `0x11` gasoline (factory default on tested 2.3 MJ X290); `0x51` diesel; poster says changing made no difference on X290 | Fiat Ducato 290 / X290 2017 2.3 MJ | fiatforum thread 487298 snippet (direct 403) — `forum_reported` |
| **76 full** | LED DRL headlight retrofit: position 76 -> `0xA8` | Fiat Ducato X290 2017 3.0 130kW | fiatforum thread 511536 snippet (403) — `forum_reported` |
| **134 full** | LED DRL retrofit paired: position 134 -> `0xA0` | Fiat Ducato X290 | same thread — `forum_reported` |
| **58 full** | Cornering lights enable: `0x50` | Fiat Tipo 356 / 500 family community list (attribution uncertain) | multiecuscan forum t=7227 snippet (SKIP ledger; not fetched) — `forum_reported` |
| **59 full** | Cornering lights enable: `0xD9` | Fiat Tipo 356 / 500 family community list (attribution uncertain) | same; **conflict** with Alfa byte59 meanings — `forum_reported` |
| **51 full** | Rear-view camera (RVC): `0x20` for Fiat 500 (forum reply explicitly "Fiat 500") | Fiat 500 312 | multiecuscan forum t=7227 snippet — `forum_reported`; **conflict** with legacy Grande Punto byte51 0x81 City/0x91 Sport |
| **130 full** | Startup logo: `0x01` Fiat, `0x05` Abarth, **`0x09` Dodge** | Fiat group Uconnect 7 (Tipo/500/500X etc.) | mhhauto "Byte codes and diagrams..." snippet (direct 403) — `forum_reported` |
| **107 full** | Country/market: `0x00` World, `0x05` UK | Fiat 500 312 | fiatforum thread 523677 snippet (SKIP ledger) — `forum_reported`; complements existing 0x02 USA/0x05 UK/0x07 Germany |
| **121 full** | Community table: `0x00` Disabled, `0x04` DAB, `0xC5` DAB, `0xD5` Digital radio | Fiat 500 312 | fiatforum 523677 snippet — `forum_reported`; **conflict warning** with byte123 DAB convention |
| **123 full** | DAB variant `0x95` added | Fiat Tipo 356 T-Jet GPL Lounge 2018 | clubtipo.eu t=5442 snippet (SKIP ledger) — `forum_reported` |
| **136 full** | Beats Audio startup logo: `0x00` default, `0x01` enabled | Fiat Tipo 356 | multiecuscan t=7227 + tipo-forum.de 9576 snippets — `forum_reported`; corroborates existing byte136 |
| **106 full** | 500X PROXI length byte: `0xEB` = 235 bytes reported; `0xFA` = 250 bytes (250-byte extension thread; convention); `0xC1` = 193 bytes inferred (193-byte final proxy succeeded; value not directly quoted) | Fiat 500X 334 | multiecuscan t=9671/t=9673/t=10485 snippets (SKIP ledger) — `forum_reported`; 500X enforces length check |

#### D. Jeep findings (5 entries)
| Byte.mask | Feature / values | Models / platform | Source & confidence |
|---|---|---|---|
| **1 (bytes 1..3)** | Platform ASCII prefix `33 38 33` = '383' (500X/Renegade 334/BU) | Jeep Renegade (BU) / 500X 334 | local WP28 JSON re-branded; models list explicitly includes Jeep Renegade BU — `multi_source_confirmed`; note a Renegade backup snippet starts `33 38 36...`, so verify model header |
| **68.5 (`0x20`)** | AHB: `0x89` standard high beams; `0xA9` Automatic High Beams enabled (requires camera; paired byte133) | Jeep Renegade BU / Fiat 500X 334 | local WP28 AHB enrichment re-branded (forumfree 500X/Renegade AHB retrofit) — `forum_reported` |
| **133.4 (`0x10`)** | AHB menu: `0x42` disabled; `0x52` menu+IPC indicator enabled (paired byte68=0xA9) | Jeep Renegade BU / Fiat 500X 334 | same — `forum_reported` |
| **123.1 (`0x02`)** | FM2 second FM antenna: clear bit1 to disable (`0x97` -> `0x95` clears 0x02); MES has "FM2" option; alignment fails if mismatched | Jeep Renegade BU MY2018 (Uconnect 7->8.4 upgrade) | jeeprenegade.forumfree.it t=80212717 search snippet (direct login-gated) — `forum_reported`; poster wrote "settimo bit" but bits show 0x02 cleared |
| **123.6 (`0x40`)** | NAVI REPEAT (navigation signals on cluster): `0x95` -> `0xD5` adds bit6 0x40 | Jeep Renegade BU MY2018 | same forum thread snippet — `forum_reported`; 0xD5 also quoted as DAB on Fiat mappings; platform-specific |

**Jeep Compass (MP):** no public byte-offset map found; AlfaOBD log snippet exposes named parameters only (see §4). This is recorded honestly as a gap, with 0 Compass byte rows.

---

## 4. Local Ducato Byte Maps (summary of 552 entries; full list in JSON)
The local Apache-2.0 maps add the largest coverage for **Fiat Ducato 250 / 290 / X250FL / MCV** families. Because the full byte-by-byte parameter list is large (552 entries), every parameter is present in `extracted/local_psa_re_proxi_config_maps.json` and `extracted/wp34_proxi_deduped.json`. Structure:

- **BCM DID `0x2023` MCV_* (82 bytes, 98 params):** bytes 1-11 `CONFIGURATION_CODE`; 12-21 `CONFIGURATION_TOOL_CODE`; 22-25 `DATE_OF_PRODUCTION`; 26 presence flags (BSI, engine management ECU, instrument panel, radio, ABS/ESP); 27 BVMP/steering angle/longitudinal accel; 29 parking/Airbags; 30 telematic/additional heating; 34/35/37/38 factory-configured flags; 42 Stop&Start/central locking/RHD/front foglamps; 43 headlamp wash/rear wiper; 44 authorisation park mode/manual A/C/rear fog lamps/+IGN origin; 45-47 tyre size/vehicle brand; 47+ emergency stop signal; 49-90 body/engine/gearbox/alternator/brand/load/wheelbase/tropical/speed limiter/oil vapor/gearbox ratio/selective locking/horn; 115-134 wiring/headlamps/etc; 250 `AUTOMATIC_RELOCKING_DOORS` final parameter (see JSON for all).
- **BCM DID `0x2023` X250FL_BCM_V2 (250 bytes, 153 params):** same header/presence block + body/engine/brand/load/wheelbase/horn/windscreen/doors/lamp diagnostics at bytes 240/243/246/247; 250 bytes matches 250-byte PROXI-length family; `access: read` in source.
- **BCM DID `0x2023` X250FL_BCM_V1 (247 bytes, 105 params):** alternate earlier 247-byte layout.
- **BCM config DIDs:** `0x2947` (5 params: alarm presence, HF remote, alarm trigger, deadlocking, alarm country type), `0x2949` (logistic mode), `0x3FFF` (rear fog/DRL diagnostics + reserved).
- **NBC LID `0x23` (74 bytes, 106 params):** older KWP2000 Fiat Ducato 250 body configuration/status block with `CONFIGURATION_CODE`, `CONFIGURATION_TOOL_CODE`, production date, presence/factory-configured flags, options. **NBC LID `0xA1` (20 bytes, 70 flags `CDEAFF..`), `0xA2` (20 bytes, 4 presence params), `0x25` (alarm/remote 5 params), `0x29` (`CONFIG_FLAG_3`), `0x90` VIN.**
- All local entries carry `source_local_path`, `source_url` (PSA-RE commit), `license:"Apache-2.0"`, `confidence:"imported_unverified"`, `vehicle_verified:false`.
- **Note on PROXI semantics:** source labels these BCM/NBC records as vehicle `config` / `live` / `LID` records, not explicitly the `PROXI` byte array; they are highly overlapping vehicle configuration maps for Ducato and are staged as **PROXI-like config maps** with this caveat.

---

## 5. PROXI Structure, Length, BCM TX/RX and Sequence Notes

### 5.1 Observed PROXI byte lengths by model/platform
| Model / platform | Observed lengths | Evidence |
|---|---|---|
| Fiat 500 (312) | **85** (early), **157** (later), **250** (latest) | fiatforum "Fiat 500 Byte Lists" thread snippet; 85-byte Abarth 595 sample |
| Fiat Tipo/Egea (356) | **149**, **157**, **160**, **235** (byte235=0x80 terminator); MES may shrink to 164 after alignment | local fkp pages + `fiatforum.bg` PDF (downloaded 200) + gist |
| Fiat 500X (334) | **157**, **193** (worked), **235** (failed without length change), **250** (extended); enforces length check; byte106 must match | multiecuscan t=9671/9673/10485 snippets |
| Alfa Giulietta (940) | **152**, **157**, **250**; byte106 set `0xFA` for 250 | alfaholicy thread 175502 snippet; sample 2011-2012 dumps ~120-140 bytes |
| Alfa Giulia (952)/Stelvio (949) | **157**, **250**; byte106 `0x9D`=157, `0xFA`=250 | WP28 + giuliaforums page15/PDF |
| Fiat Ducato X250FL BCM 0x2023 alt | **250** (`X250FL_BCM_V2`), **247** (`X250FL_BCM_V1`) | local YAML |
| General training manual | PROXY file **≤255 bytes** | local Fiat Tipo training manual `fl_proxi_1.txt` |
| Jeep Compass MP (AlfaOBD) | **149** (named "Proxi File Length") | myjeepcompass snippet |
| Jeep Renegade BU MY2018 | sample 171-byte table shown in forumfree snippet; AlfaOBD backup string in jeeprenegadeforum snippet (header `33 38 36 31...`) | snippets only |

**Length byte `106`:** observed/confirmed: Alfa/Giulia `0x9D`=157, `0xFA`=250; 500X `0xEB`=235 reported; Giulietta `0xFA`=250 confirmed; Fiat 500X length check requires updating length value. (0xEB=235 decimal, 0xFA=250, 0x9D=157.)
**Byte `235`:** Fiat Tipo/500 extended length terminator `0x80` (pad bytes 161/158..234 with 0x00).
**Byte `107`:** Country/market code (Fiat values: 0x00 World, 0x02 USA, 0x05 UK, 0x07 Germany/Europe; Alfa Giulia list says byte 107 Country).

### 5.2 Header/layout notes
- Alfa Giulia/Stelvio PROXI: bytes 1-11 numeric digit sequence (varies by car, unknown purpose); 12-21 static ASCII `OUTPUT-SIT`; 22-25 production date (22=first two year digits e.g. 20; 23=last two; 24-25 continuation; WP33 notes BCD YYYYMMDD); 26-57 EOL tables (presence/status; do not edit); 58-250 feature settings; byte 106 length; byte 107 country.
- Fiat Tipo/500/500X/Ducato samples: bytes 1-3 platform ASCII or vehicle digits; 12-21 `OUTPUTDJIT` / `OUTPUTDIT` / `OUTPUT-SIT` static ASCII; e.g., Fiat Tipo sample starts `33 36 33... OUTPUTDJIT`, 500 `33 32 31... OUTPUTDJIT`, 500X/Renegade `33 38 33... OUTPUT-SIT`.
- Fiat Tipo bytes 7-11 behave as auto-maintained checksum/header block per Polish forum; do not hand-edit without BCM sync.

### 5.3 BCM TX/RX and PROXI alignment sequence (`0x2E`/`0x31`/`0x27` notes)
From local WP28 JSON `fca_uds_write_routines_wp28.json`, local `fiatcan`, and snippets:
- **29-bit UDS addressing (CAN-C1 500 kbps / CAN-BH):**
  - BCM/NBC (PROXI master): TX **`0x18DA40F1`**, RX **`0x18DAF140`**
  - ECM: `0x18DA10F1` / `0x18DAF110`; TCM `0x18DA18F1` / `0x18DAF118`; ABS/BSM `0x18DA28F1` / `0x18DAF128`; IPC `0x18DA60F1` / `0x18DAF160`; RFHUB `0x18DAC7F1` / `0x18DAF1C7`; functional broadcast `0x18DB33F1` / `0x18DAF1xx`.
- **Documented flow (reference only; `vehicle_verified:false`):**
  1. `0x10 0x03` Extended Diagnostic Session to BCM `0x18DA40F1`.
  2. `0x22 <PROXI DID>` read current master PROXI byte array (ISO-TP multi-frame up to 255 bytes) and save SHA-256 backup. WP28 notes DID varies by BCM family (cites 0x2001/0x2002); local FIAT.full BCM config DID is **`0x2023`** (MCV_*/X250FL layouts).
  3. `0x27` Security Access — **BCM seed-key algorithm is NOT open-sourced** in public sources found; only MM10JA ECM Level 1 algorithm (S1_FGA_ORIGINAL_ECU_Sup0002, key constant `0x17591215`) is open; SGW bypass required MY2018+.
  4. `0x2E <DID> <PROXI bytes>` write modified PROXI/config to BCM (Restore Proxy Configuration).
  5. `0x31 0x01 <EOL/Alignment RID>` + per-node `0x2E` sync to distributes slices to IPC/ETM/ORC/ABS/HVAC/RFHUB etc; alignment always after restore.
  6. Key OFF ≥15 s (CAN sleep) → Key ON; verify no flashing odometer and no B10AA/U1700 PROXI mismatch DTCs; calibrate steering/yaw on Giulia/Stelvio as needed.
- **Legacy Fiat B-CAN PROXI handshake** (local `initproxi.c` + Medium fmntf snippet): `0x1E114000` query "nodes, what's your proxi value?"; node replies `0x1E11401A` / `0x1E114003` e.g. `36 26 30 04 58 80`; Blue&Me proxi reply `0x1E114021`; boot status `0x0E094021#000A`; keepalive `0x0E094003` -> `0x0E094021#000E`.
- **Stellantis Proxi block framing** (`ERD.Coding.Stellantis.pas`): records `ID(2 BE) Length(1) Value` back-to-back; host reads parameter list, edits, writes back via UDS WriteDataByIdentifier; length must match existing entry.
- **Connection/cable notes:** BCM/PROXI requires MS-CAN/IHS-capable adapter (STN1170/STN2120, vLinker MS, OBDLink MX/EX) or colored adapters (A3 Yellow / A5 Blue / A6 Grey); older Fiat models use Yellow, 500/Tipo Uconnect ETM steps may ask Blue; Egea/Tipo/Fiorino/Doblo/Linea/Punto/Giulietta pre-2018 mostly no SGW; 2018+ FCA has SGW (12+8 bypass hardware, not software). MES iOS has standard PROXI but not Custom PROXI; Windows MES required for byte editing.

---

## 6. Compass MP / Model Coverage Gaps & Named Parameters (no byte offsets)
- **Jeep Compass MP (2017-2022) named config observed (AlfaOBD log snippet, myjeepcompass.com thread 42167 page 15):**
  - `Vehicle Line Configuration: 552/MP`
  - `Proxi File Length: 149`
  - `Country Code: MARKET 2 // United States of America`
  - `External Media Ports Configuration: AUX + USB + extra USB`
  - `Compass Display: present on IPC and VP`; `Navigation: Absent`
  - `Speaker Configuration: Front Tweeter MidRange and Midwoofer Rear Tweeter and Midwoofer Centerfill SubWoofer`
  - `Model year: 2018`
  - No byte/bit offsets shown -> stored in `named_parameter_catalog`, **not** fabricated as byte rows.
- **No complete public byte maps found for Doblo 263, Fiorino/Qubo 225, Linea 323, Grande Punto/Punto Evo 199, Panda 312, Jeep Compass MP** in this pass (EN/IT/PL/RU/TR/DE searched). Shared Fiat 500/500X/Tipo platform values may partially apply but are not confirmed for those models; do not copy blindly.
- **Carcoding.app** public pages list **420 codeable setting names** for `FIAT GLOBAL BCM BODY 29BIT` (26 vehicles incl. 500 312, Fiorino/Qubo 225, Grande Punto/Punto Evo 199, Linea 323, Panda 312, Tipo 356, 500X 334, Doblo II 263, Ducato 250/290) and 6 for `INSTRUMENT CLUSTER 29BIT`, but HTML exposes only names with `—` descriptions, **no byte offsets/masks/values**. Saved raw HTML; reference only.
- **Fiat 500 / Panda / Tipo / 500X/500L platform byte lists** already in SQLite; web adds only the values/conflicts listed above.
- **Conflicts to resolve before any import/write:**
  - Alfa byte `59`: PDF bit2 headlight washers vs WP28 key-fob row vs bit7 cornering claim.
  - Alfa byte `112`: PDF disabled/enabled polarity vs forum-tested 0x00/0x20/0x30/0x40.
  - Alfa byte `121`: bit0 Compass vs speaker/amp config low/high bits; Fiat 500 community table lists DAB under 121 conflicting with byte123.
  - Alfa byte `174`: WP28 mirroring companion 0x00/0x02 vs forum SBL bit1 hypothesis.
  - Fiat byte `51`: Fiat 500 RVC 0x20 vs Grande Punto/Abarth/MiTo 0x81/0x91 City/Sport.
  - Fiat standalone byte `58`/`59` cornering values (0x50/0xD9) vs Alfa byte59 headlight washers; model attribution uncertain.
  - Fiat `byte 42` Ducato X290 engine type `0x11/0x51` reported as no functional effect on newer clusters; local BCM 2023 MCV layout also has bits at byte42 (Stop&Start/central locking/RHD/front fog), so platform/BCM differences matter.

---

## 7. Fetched Sources, Hashes and Licenses
All downloaded files are in `data/staged/wp34_fiat_proxi/raw/`; hashes/statuses are in `extracted/wp34_sources_and_dead_ends.json`.

| Source | HTTP | Local file / size | SHA-256 / license / use |
|---|---:|---|---|
| giuliaforums PROXICONFIG PDF | 200 | `raw/giulia_forums_proxiconfig_pdf.bin` 199,017 B | `0f2d60c6...ccb5753`; public-forum-reference (no explicit license); **26 Alfa byte entries** |
| fiatforum.bg Tipo AA/CarPlay PDF | 200 | `raw/fiatforum_bg_tipo_mod.pdf` 399,495 B | `544b07c7...ca633dc`; public guide no explicit license; corroborates 157/160/235 |
| Alfa Romeo Portal remote start thread | 200 | `raw/alfa_portal_remote_start.html` 180,175 B | `d6d6c1f3...0aac80c2`; public forum; byte108 confirmation |
| carcoding.app platform + 5 model pages | 200 (6) | 6 HTML files ~16-50 KB | no byte maps; 420/426 named settings only; reference |
| diagwiki Fiat Proxi Alignment | 200 | `raw/diagwiki_fiat_proxi.html` 6,473 B | procedure/5-function reference only |
| FCA PROXI Tool Fast Parameters | 200 | `raw/fcaproxitool_fast_parameters.html` 12,891 B | marketing; no database |
| Yakup ELM327 Turkish blog (Egea/Fiorino/Linea) | 200 | `raw/yakup_elm327_mod.html` 405,332 B | public blog; feature categories only, no byte numbers |
| Fiat-Tipo.eu t=66 | 200 | `raw/fiat_tipo_eu_t66.html` 19,245 B | **login page** (`Přihlásit se`), dead end |
| Jeep Renegade forumfree t=80212717 | 200 | `raw/jeep_renegade_forumfree_80212717.html` 31,556 B | **ForumFree login/Turnstile page**, dead end; snippet used |
| JeepRenegadeForum threads (2) | 202 | `raw/jeeprenegadeforum_*.html` ~5 KB | anti-bot PoW challenge; snippets only |
| FiatForum threads (5) | 403 | `raw/fiatforum_*.html` ~5 KB | Cloudflare "Just a moment..."; snippets only |
| MHH AUTO threads (2) | 403 | `raw/mhhauto_*.html` ~5 KB | Cloudflare; snippets only |
| ClubAlfa MES guide page2 | 403 | `raw/clubalfa_mes_guide_p2.html` 5,600 B | Cloudflare; snippets only |
| Medium fmntf Fiat infotainment CAN | 403 | `raw/medium_fiat_infotainment_can.html` 5,353 B | Cloudflare; snippet only |
| GiuliaForums page 15 / L2 page 4 | 202 | `raw/giulia_forums_*.html` 5,034 B | anti-bot challenge; snippets only |

Local source hashes: BCM `2023.yml` `08a1798e...a7be`, NBC `23.yml` `79185273...da26`, `A1.yml` `38fb90d1...a7945d`, `A2.yml` `f59e2767...c6b6`.

---

## 8. Dead-End Ledger (2026-12-28)
| Target | URL | Channel | Status / Reason | Date |
|---|---|---|---|---|
| FiatForum Ducato X290 DRL thread | `https://www.fiatforum.com/threads/x290-ducato-replacing-classic-lights-drl.511536` | Forum | HTTP 403 Cloudflare `Just a moment...`; snippet only (bytes 76/134) | 2026-12-28 |
| FiatForum Ducato X290 gasoline/diesel thread | `https://www.fiatforum.com/threads/multiecuscan-detecting-diesel-ducato-as-gasoline.487298` | Forum | HTTP 403 Cloudflare; snippet only (byte42) | 2026-12-28 |
| FiatForum Ducato Gen3 proxy issue | `https://www.fiatforum.com/threads/proxy-issue.505387` | Forum | HTTP 403 Cloudflare; no new byte map | 2026-12-28 |
| FiatForum Ducato 8 LED DRL coding | `https://www.fiatforum.com/threads/led-tagfahrlicht-codieren.525734` | Forum | HTTP 403 Cloudflare; raw 250-byte vector in snippet, no byte meanings | 2026-12-28 |
| FiatForum Tipo trip computer proxy | `https://www.fiatforum.com/threads/i-urgently-need-a-proxy-for-the-trip-computer-keys.522339` | Forum | HTTP 403 Cloudflare; byte123 note only | 2026-12-28 |
| FiatForum Fiat 500 Byte Lists | `https://fiatforum.com/threads/fiat-500-byte-lists.523677` | Forum | `url_ledger check`: SKIP already scanned `CHECKED_NO_DATA, rows=0`; not re-fetched; snippet only | 2026-12-28 |
| MHH AUTO Giulietta alarm | `https://mhhauto.com/Thread-Alfa-Romeo-Giulietta-BCM-custom-proxi-for-alarm-enable` | Forum | HTTP 403 Cloudflare; snippet/ClubAlfa includes bytes 53/54 | 2026-12-28 |
| MHH AUTO 500X/L proxy info | `https://mhhauto.com/Thread-500X-L-Proxy-info` | Forum | HTTP 403 Cloudflare; only known bytes referenced | 2026-12-28 |
| ClubAlfa MES guide page 2 | `https://forum.clubalfa.it/threads/guida-utilizzo-mes-istruzioni-di-sicurezza-per-evitare-al-massimo-i-rischi.133750/page-2` | Forum | HTTP 403 Cloudflare | 2026-12-28 |
| Medium fmntf Fiat CAN | `https://medium.com/@fmntf/fiat-infotainment-can-messages-67591a22ed2f` | Blog | HTTP 403 Cloudflare; PROXI handshake from snippet | 2026-12-28 |
| Jeep Renegade forumfree MY18 upgrade | `https://jeeprenegade.forumfree.it/?t=80212717` | ForumFree | HTTP 200 but redirected to ForumFree login/Turnstile page; login-gated; snippet only (byte123 bits) | 2026-12-28 |
| JeepRenegadeForum AlfaOBD guides | `https://www.jeeprenegadeforum.com/threads/alfaobd-user-guides.111512` | Forum | HTTP 202 JS PoW anti-bot challenge; snippet only | 2026-12-28 |
| JeepRenegadeForum PROXI Alignment | `https://www.jeeprenegadeforum.com/threads/proxi-alignment.111531` | Forum | HTTP 202 anti-bot challenge; snippet only | 2026-12-28 |
| GiuliaForums desirable proxi page 15 | `https://giuliaforums.com/threads/desirable-proxi-configurations.59285/page-15` | Forum | HTTP 202 anti-bot challenge; snippets only (PDF attachment separately HTTP 200) | 2026-12-28 |
| GiuliaForums L2 activation page 4 | `https://giuliaforums.com/threads/level-2-autonomous-driving-activation.58215/page-4` | Forum | HTTP 202 anti-bot challenge; snippets only | 2026-12-28 |
| Fiat-Tipo.eu Custom PROXI t=66 | `https://www.fiat-tipo.eu/viewtopic.php?t=66` | Forum | HTTP 200 login/registration page (`Přihlásit se`), login-gated; not bypassed | 2026-12-28 |
| GitHub yyilmazonur/Fiat-Tipo-Can-Analyzing | `https://github.com/yyilmazonur/Fiat-Tipo-Can-Analyzing` | GitHub | `url_ledger check`: SKIP already scanned `CHECKED_NO_DATA rows=0`, no local clone; snippet says README mentions Custom PROXI byte arrays for cornering/DRL/logo but no byte tables in snippet | 2026-12-28 |
| MultiEcuScan forum threads | `https://multiecuscan.net/forum/viewtopic.php` (canonical) | Forum | `url_ledger check`: SKIP already scanned `CHECKED_NO_DATA rows=0` for t=6441/7607/10399/9671/9673; not re-fetched; snippets only | 2026-12-28 |
| ClubTipo.eu topics | `https://clubtipo.eu/viewtopic.php` (canonical) | Forum | `url_ledger check`: SKIP already scanned `CHECKED_NO_DATA rows=0`; snippets only | 2026-12-28 |
| GiuliaForums thread 60107 | `https://giuliaforums.com/threads/proxy-alignment-changes-using-mes-to-add-features.60107` | Forum | `url_ledger check`: SKIP already scanned `CHECKED_NO_DATA rows=0`; snippet used from WP33 | 2026-12-28 |
| StelvioForum SGW thread page 3 | `https://stelvioforum.com/threads/sgw-bypass-patch-harness-solution-for-stelvio-giulia.12904/page-3` | Forum | `url_ledger check`: SKIP already scanned `CHECKED_NO_DATA rows=0`; snippets only | 2026-12-28 |
| 500X forumfree threads | `https://500x.forumfree.it/?t=80311050`, `?t=80330226` | ForumFree | `url_ledger check`: SKIP already scanned `CHECKED_NO_DATA rows=0` (canonical root); snippets only | 2026-12-28 |
| Carcoding Fiat Global BCM 420 settings | `https://carcoding.app/en/supported-vehicles/platform/fiat-global/bcm-body-29bit` | Commercial app reference | HTTP 200 but only setting names, no byte offsets/masks/values; database not accessed | 2026-12-28 |
| FCA PROXI Tool parameter database | `https://fcaproxitool.com/fast-parameters.html` | Commercial tool | HTTP 200 marketing only; parameter map not public; binary not downloaded/reverse-engineered | 2026-12-28 |
| Web search rate limit | final 3 queries (Panda/Linea/Grande Punto/Doblo byte strings) | Search API | HTTP 429 rate limited; no extra URLs fetched | 2026-12-28 |

**Already-scanned ledger SKIPs (not re-fetched):** `github.com/yyilmazonur/Fiat-Tipo-Can-Analyzing` (`CHECKED_NO_DATA rows=0`), `fiatforum.com/threads/fiat-500-byte-lists.523677` (`CHECKED_NO_DATA rows=0`), `github.com/gaucho1978/BACCAble` (`DOWNLOADED_INGESTED rows=76`), `multiecuscan.net/forum/viewtopic.php` (`CHECKED_NO_DATA rows=0`), `clubtipo.eu/viewtopic.php` (`CHECKED_NO_DATA rows=0`), `giuliaforums.com/threads/proxy-alignment-changes-using-mes-to-add-features.60107` (`CHECKED_NO_DATA rows=0`), `stelvioforum.com/threads/sgw-bypass-patch-harness-solution-for-stelvio-giulia.12904/page-3` (`CHECKED_NO_DATA rows=0`), `500x.forumfree.it/` (`CHECKED_NO_DATA rows=0`). `giuliatech.com/t/multiecuscan-mes-settings-for-alfa-romeo-giulia-stelvio-popular-tweaks-list/80` checked `NEW_URL` but local copy already exists and was reused without fetch.

---

## 9. Outputs (machine-readable)
Under `data/staged/wp34_fiat_proxi/`:
- `extracted/local_psa_re_proxi_config_maps.json` — 552 local Apache-2.0 entries, 10 layouts; full byte/bit/type/values/source/license/confidence/vehicle_verified.
- `extracted/web_proxi_findings_wp34.json` — 50 web byte maps + structure notes + named parameter catalog + experiment notes + negatives/conflicts.
- `extracted/wp34_proxi_deduped.json` — **602** deduplicated combined records (0 exact duplicates), annotated with `existing_sqlite_byte_index_overlap`, baseline counts, net-new estimates, structure notes.
- `extracted/wp34_sources_and_dead_ends.json` — fetched sources with HTTP status/size/SHA-256, search-snippet sources, dead-end ledger, url_ledger checks.
- `extracted/wp34_manifest.json` — file manifest/SHA-256, counts, licenses, safety note.
- `raw/` — 27 downloaded HTML/PDF files (all gitignored).

Every record in all extracted JSON files has `source`, `license`, `confidence`, and `vehicle_verified: false` (verified programmatically: 602/602 entries valid).

## 10. Post-Import Checklist (for a future implementation agent; NOT done in this research pass)
1. Import staged JSON into `proxi_coding` under a separate work package only after review; keep **brand + platform/model + layout variant scoped keys** so conflicting byte meanings (byte51, byte59, byte112, byte121, byte174, byte104/106/107 etc.) never overwrite each other.
2. Preserve `source`/`license`/`confidence`/`vehicle_verified:false`; map `imported_unverified` (local `psa-re`) and `forum_reported`/`multi_source_confirmed` (web) into allowed confidence values; add `extra.layout_variant`, `source_quote`, `source_sha256`.
3. Do not claim real-vehicle conformance: local `psa-re` maps are OEM-derived database parses, and web maps are community/forum reports (NAFTA PDF caveat, platform/year dependency, conflicts documented).
4. If SQLite import is later approved, rebuild via `tools/build_unified_sqlite.py` and run `tools/test_unified_sqlite.py`, `tools/data_inventory.py --strict`, `tools/sync_data.py --strict`, `cargo test --workspace --offline --locked`, `cargo clippy --workspace --all-targets --offline --locked -- -D warnings`; record URL sources and update ledger via `url_ledger.py sync --strict` at that time (this pass deliberately did not edit SQLite).
5. Future real validation: capture full original PROXI backup with MES `Ctrl+Alt+C`/AlfaOBD Proxy Backup, record SHA-256, then bench/vehicle-test one bit at a time; SGW bypass required on 2018+; never bypass safety gates.
