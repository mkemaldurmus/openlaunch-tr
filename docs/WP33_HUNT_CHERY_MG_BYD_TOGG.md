# WP33 Track 6 — Chery / Omoda / Jaecoo / MG / BYD / Togg Deep-Hunt

- Date: 2026-12-28
- Agent: WP33 Track 6 (chinese_togg), research mode only
- Repo: `/home/kemal/Desktop/openlaunch-tr`
- Staging dir: `data/staged/wp33_remaining_gaps/chinese_togg/` (gitignored via `/data/`)
- Guardrails observed: no `.rs`/`.py`/`PLAN.md`/`Cargo.*` edits; no `data/openlaunch_unified.sqlite` writes; **no `url_ledger.py sync`**; no paywall/login/Cloudflare/Akamai/CAPTCHA/DRM bypass; all records `vehicle_verified: false`.

---

## 1. Executive summary

| Brand family | Gap at start | What this hunt verified | Key staged artifacts |
|---|---|---|---|
| **MG** | dtcs=0, routines=0 | **MG4 EV OEM DTC dictionary**: 1,688 DTC+FTB rows → **1,171 unique DTC** (P445 / B351 / C147 / U228), 23 modules, FTB, warning lamp, failure level, descriptions from SAIC MG4 service manuals. **32 named service routines** (SIPS names/menu paths; **no UDS hex IDs published** in manuals). 23 live-data modules. | `derived/mg4_oem_dtc.json`, `derived/mg4_routines_names_only.json`, 7 MG4 PDFs |
| **Chery / Omoda** | chery dtcs=0, routines=0, proxi=0; omoda only 1 manifest | **Chery T19C / Omoda C5 Service Manual (RU)**: 489 DTC+FTB → **435 unique base DTC** (P402 / U31 / B2; 180 OEM-specific 2nd-char≠0), 486 with RU descriptions. **Legacy Chery A21 Fora EFI DTC list**: 44 DTC (incl. P1651). Chery/Omoda FCAR function coverage: 975 parsed rows (OMODA/Tiggo/Arrizo; 467 actuation-test rows), plus v10.71 564 rows. Tiggo 7 OBD DLC pinout + P-CAN/B-CAN module lists. | `derived/chery_omoda_t19c_dtc.json`, `derived/chery_a21_fora_dtc.json`, `derived/chery_omoda_mg_fcar_functions.json`, `derived/chery_tiggo7_network_dlc.json`, T19C manual PDF |
| **Jaecoo** | dtcs=0, dids=0, topology=0 (13 CAN msgs, 13 manuals) | **Jaecoo J7 (T1EJ, SQRF4J16C + 730DHB/DHC) Service Manual RU 2023-08-28, 2,556p**: **859 DTC+FTB → 720 unique base DTC** (P454 / C133 / U60 / B10; 352 OEM-specific), 775 with RU descriptions. | `derived/jaecoo_j7_t1ej_dtc.json`, `files/chery_omoda/jaecoo_j7_T1EJ_SQRF4J16C_730DHB_DHC_2023_ru.pdf` |
| **BYD** | dtcs=27, topology=21, routines=17 | **BYD ATTO 3 Diagnostic Manual RHD (2023, 3,211p)**: **644 DTC+FTB → 527 unique base DTC** (P196 / B183 / C100 / U48; 406 OEM-specific), terminal-definition pinout tables. **BYD Seagull/Dolphin** reverse-engineering: 14 VDS procedures, 28 ECUs, 6 CAN subnets, **new TX/RX pairs 0x741/0x749 (confirmed), 0x720/0x728 (gateway), 0x747/0x74F**; 0x782/0x78A already known; OBD DLC pins 6/14 → LDCU gateway. | `derived/byd_atto3_dtc.json`, `derived/byd_seagull_service_can.json`, `repos/byd_seagull_reverse_eng/`, ATTO3 PDFs |
| **Togg** | dtcs=0, dids=0, topology=0, ecus=0; only 2 owner manuals | Publicly archived **T10F** official manuals + rescue sheets, T10X rescue sheet, **unofficial 26p T10X Arıza ve Çözümleri v0.20** (DTC-reset UI procedure, fuse references; **no numeric DTC codes/UDS/CAN IDs**). Confirmed official **Togg Technical Portal (RMI)**: 30 EUR/h, 60/day, 180/week, 480/month, 3,600/year via `rmi@togg.com.tr`, contents = Workshop Manual, Body Repair, Parts, Labour, Wiring Diagrams, TSB; login-gated. | `derived/togg_t10x_t10f_tech.json`, 8 Togg PDFs |

**Hard truth:** no public manufacturer-specific DTC hex/UDS routine IDs were found for MG/HS routines, no public Togg DTC/CAN/DID data exists (portal is login-gated/paid), and all derived records are text-extracted, unverified on vehicles.

**Net-new potential (vs hunt-start baseline):** **2,862 brand-attributed base DTCs** across MG/BYD/Chery-Omoda/Jaecoo (2,370 unique code strings, of which **1,775 OEM-specific** 2nd-char≠0; **3,637 DTC+FTB rows**), + 179 non-DTC structured records (32 MG4 routines, 14 BYD VDS procedures, 28 Seagull ECUs, 4 diagnostic ID pairs, 10 DLC pins, 46 Togg community sections, 5 RMI plans, etc.), + **1,783 heuristic FCAR function rows** (secondary).

> ⚠️ **Mid-hunt external ingest event (not performed by this agent):** at ~08:49 (DB mtime) an external ingestion process read in-progress files from `.../downloads/` and wrote into `openlaunch_unified.sqlite`: `mg` dtcs=1,179 (`mg4_dtc_merged.json` 360 + `mg4_eu_diag.txt` 819), `generic` dtcs=1,183 (`MG4_EV_UK_Guided_Fault_Finding_DTC_Support_v1.02.txt` — mis-branded generic!), 5 manuals rows, +135 can_messages. This agent did **not** modify the DB. Because of that, at end-of-hunt current DB counts differ from baseline (mg dtcs 0→1179, mg can 857→875, byd can 775→789, byd manuals 1→2, chery manuals 0→2, mg manuals 0→1). Downstream ingest should use the final curated `derived/` files, not the deleted intermediate downloads; the 1,183 `generic` MG DTC rows should be re-branded or quarantined.

---

## 2. Local-first audit (before any web fetch)

- **DB baseline queried read-only** (`file:data/openlaunch_unified.sqlite?mode=ro`) at hunt start:

| Brand | dtcs | dids_pids | routines | proxi_coding | ecu_topology | seedkey_refs | ecus | can_messages | manuals |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| chery | 0 | 229 | 0 | 0 | 12 | 0 | 3 | 37 | 0 |
| jaecoo | 0 | 0 | 0 | 0 | 0 | 0 | 1 | 13 | 13 |
| omoda | 0 | 0 | 0 | 0 | 0 | 0 | 1 | 0 | 0 |
| mg | 0 | 2,996 | 0 | 0 | 46 | 0 | 46 | 857 | 0 |
| byd | 27 | 1,615 | 17 | 3 | 21 | 0 | 67 | 775 | 1 |
| togg | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 2 |
| saic (extra) | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 42 | 0 |

- **`tools/audit_local_hidden_routines.py` did not exist at hunt start** (FileNotFound); `docs/LOCAL_HIDDEN_COMMANDS_AUDIT.md` was likewise absent at 08:10 and appeared at 08:48 from a parallel track (checked: it contains no chery/byd/jaecoo/omoda/togg/mg mentions). Manual local scan performed instead across `data/ev`, `data/rising/wp23_deep_hunt`, `data/rising/wp24_deep_hunt`, `data/global/wp25_deep_hunt`, `data/global/meatpi-wican-fw`, `data/global/erdesigns-delphi-obd`, `data/global/css-vehicle-can-dbc-files`, `data/global/sensei-caruspex`.
- **Local uningested gold already on disk (reused, no new clone):**
  - `data/ev/byd-dolphin-hacking/docs/driver-display.md` — BYD Dolphin UDS frame format, 6 CAN domains, CAN IDs **0x720/0x728**, **0x747/0x74F**, **0x782/0x78A**, UDS `3E 80`, `10 05`, CAN injection path.
  - `data/global/wp25_deep_hunt/igor-kim0__dash_t7` — Chery Tiggo 7 profiles (7 diagnostic address pairs already ingested).
  - Local clones checked and reused (not re-fetched): `data/global/meatpi-wican-fw`, `data/ev/*`, `data/rising/*`.
- **Local baseline gaps confirmed real:** Chery dtcs=0/routines=0, MG dtcs=0/routines=0, Jaecoo dtcs=0/dids=0/topology=0, BYD only 21 topology rows and 27 DTCs, Togg zero technical rows.

---

## 3. URL Ledger Check (WP29 §7)

- Every candidate URL/repo/page was checked with `python3 -B tools/url_ledger.py check <url...>` **before** any fetch. All were `NEW_URL` (no `SKIP` entries matched this track's sources), so each was fetched at most once. `url_ledger.py sync` was **not** run (writes DB; forbidden for this agent).
- Full list of `NEW_URL` URLs printed by `url_ledger.py check` is in **Appendix A**.

| Channel | Checked NEW_URLs | Fetched/used | Rejected |
|---|---:|---:|---:|
| OEM public manual mirrors (siteguru.co.uk, chats.chinamobil.ru, cargeek.live, automotive-manuals.net, carmanualsclub.com, yadi.sk) | 28 | 15 PDFs staged | 12 (403/404/HTML/no-DTC/paywalled) |
| Togg official CDN + portal (togg.cloud, azurefd.net, blob.core.windows.net, togg.com.tr) | 18 | 8 PDFs + portal HTML | login-gated portal pages |
| FCAR public function lists (oss-public.fcar.com) | 3 | 3 PDFs | 0 |
| GitHub / GitLab / Gitee / Gist | 10 | `ianeli1/byd_seagull_reverse_eng` clone | 7 no-payload/login/irrelevant |
| Forums/blogs/Chinese-Russian-Turkish sites (smart69, avtoservis, otoideal, forum links) | 30 | 4 HTML pages analysed | 15 (mixed-brand/polluted, 404, generic SAE) |
| Wayback / Archive / Yandex API | 12 | 1 Wayback index (frameset only), Yandex public resource → 373 MB zip → Jaecoo T1EJ manual | wiki.defective.tech empty shell, tocnav 404 |
| Scribd / paywalled manual shops | 8 | 0 | 8 (login/paywall — not bypassed) |

---

## 4. Verified findings (exact counts, IDs, provenance, license)

### 4.1 MG — MG4 EV OEM DTC dictionary + routines names + live-data modules (NEW)

- **Source PDFs (public mirror `siteguru.co.uk/MG4/Manuals/`):**
  - `MG4 EV UK Guided Fault Finding - DTC Support v1.02.pdf` (727p, 4.7 MB)
  - `EH32-X1 EU Service Diagnosis and Measurement Manual_EN 20220715.pdf` (1,250p, 8.3 MB)
  - plus `MG4 Programming and Configuration.pdf` (43p), `MG4 EV UK Guided Fault Finding - Live Data v1.02.pdf` (64p), `VDS - Vehicle Diagnostic System User Manual.pdf` (159p), `EH32 MG4 EV Description and Operation.pdf` (106p), `EH32 MG4 EV UK Service Diagnostic and Measurement Manual Phenomena based.pdf` (271p).
- **License:** OEM copyrighted SAIC Motor Passenger Vehicle Co. service manuals; kept gitignored local reference only (policy §5 personal/non-commercial). `vehicle_verified:false`.
- **Derived `derived/mg4_oem_dtc.json`:**
  - **1,688 unique DTC+FTB rows → 1,171 unique base DTC**
  - By base letter: **P 445, B 351, U 228, C 147**
  - Modules (DTC Index lists, 23 modules): IMCU 314, IBS 305, BCM 282, BMS 139, HVAC 125, GW 93, SDM 86, FICM 76, CCU 64, EPS 31, TBOX 31, DMS 27, FDR 18, SCU 17, FLSM 17, ESCL 16, EPMCU 14, FVCM 11, SAC 5, LHRDA 5, RHRDA 5, EVCC 4, IPK 1
  - Fields: `dtc`, `ftb`, `description`, `warning_lamp`, `failure_level`, `module`, `source_manual`.
  - Example real manufacturer-specific entries: `U16DB 82` CAN Message Roll Count Fail – EPMCU; `P1C23 00` phase current out of range; `C16B4 29` Vehicle Speed Signal Invalid; `B1962 97` FVCM Camera View Blocked; `P1B17 11/12/13` Cooling Fan Short to GND/Battery/Hardware Error; `P1E73 00` Cell Under Voltage Severe; `U2262 00` Lost Ethernet Communication with GW/CCP/ICC.
  - Extraction method: `pdftotext -layout` + table parser for 23 `DTC Index` blocks of UK manual + EU manual. 19 of 1,688 descriptions are short/wrapped fragments — flagged in §7.
- **Derived `derived/mg4_routines_names_only.json`:** 32 named SIPS service routines (e.g. A/C Damper Actuator Self-learning; Steering Wheel Angle Zero Position Calibration; ESCL Anti-theft Matching; IBS Assembly Initialization / Yaw Sensor Learning / (VPC) valve body calibration; Write Battery ID; Rear/Front Drive Motor Angle Self-learning; TBOX Reprogramming; SDM Refresh). **`hex_available:false`** — the MG4 manuals publish SIPS menu paths but **no UDS 0x31 routine IDs or DID hex**.
- **Live Data:** 23 module parameter lists (qualitative, no CID/DID hex in text).
- **Gaps still open:** MG HS / MG ZS service manuals (only MG4 manuals are publicly mirrored on siteguru); real UDS hex routine/DID values; MG eHS/HS DTC list.

### 4.2 Chery / Omoda — T19C Service Manual DTC dictionary + A21 Fora DTC + FCAR coverage + Tiggo 7 network pinout (NEW)

- **Chery T19C / Omoda C5 Service Manual (RU), 2022-06-30, 2,182p, 132 MB** — `https://chats.chinamobil.ru/files/omoda-c5-club/applicationpdf/T19C+E4T15C Service Manual 20220630(ru).pdf` (public mirror). License: OEM copyrighted Chery manual (RU); local reference only.
  - **Derived `derived/chery_omoda_t19c_dtc.json`:** **489 unique DTC+FTB → 435 unique base DTC**; by letter **P 402, U 31, B 2**; **OEM-specific (2nd char ≠ 0): 180**; 486 codes with Russian descriptions; chapter/section tags (e.g. `03. СИСТЕМА УПРАВЛЕНИЯ ДВИГАТЕЛЕМ SQRE4T15C`).
  - Example entries: `P049900` EVAP purge valve short to power; `P045125` EVAP pressure sensor/rele range; `P01E424` ECT sensor 3 range; `P062F42/43` EEPROM read/write error; `P155400/P155500/P156100` throttle spring check; `U012987` lost comm with ESP; `U016487` lost comm with HVAC.
- **Chery A21 Fora Service Manual — Engine EFI DTC list** (`files/chery_omoda/chery_a21_fora_dtc.pdf`, 39p, public mirror automotive-manuals.net). **44 DTC codes**, e.g. `P0107`, `P0171`, `P0230`, `P0335`, `P1651` "Trouble light control circuit failure". Legacy 2006-era engine only; descriptions have minor column-bleed artifacts noted.
- **FCAR Diagnostic Lists** (public vendor PDFs, function coverage + actuation tests, no DTC codes):
  - `fcar_chery_v11.10_enfunc.pdf` (50p) — **OMODA** models (EMS 1.5T China VI, 1.6T, CVT18/25, 7DCT300, ABS/ESP/ONEBOX, SRS, TPMS, BCM, CLM, PEPS Gen III, EPS, DMC, IMMO, SAS, RADAR, AVM, TBOX, FCM, FRM, CGW, EGS, ERA, AIPM, EBS), **Tiggo 7/7 PLUS/8/8 PRO/8 Pro NE/8 PLUS PHEV**, **ARRIZO 8/GX** — parsed rows 975, actuation-test rows 467.
  - `fcar_chery_v10.71_enfunc.pdf` (18p) — parsed 564 rows (Tiggo 8, ARRIZO GX, FY/QQ legacy series, 295 actuation rows). Service remarks include software configuration write, DCT clutch semi-join point self-learning, IMMO matching, TPMS learning, ABS exhaust, steering-angle zero calibration.
  - `fcar_mg_v7.20_enfunc.pdf` (9p) — MG3/MG5/MG6/MG7/MG ZS/MG HS coverage; parsed 244 rows, 123 actuation rows.
  - Parsed JSON `derived/chery_omoda_mg_fcar_functions.json` (heuristic row parse; secondary evidence).
- **`derived/chery_tiggo7_network_dlc.json`** from `chery_tiggo7_electronics_guide.pdf` (84p Chery Tiggo 7 training deck, cargeek.live):
  - OBD-II DLC pinout: 16 +12V; 4/5 GND; **6 CAN1-H, 14 CAN1-L (P-CAN)**; **3 CAN2-H, 11 CAN2-L (B-CAN)**; **8 LIN1, 12 LIN2**; termination ~60 Ω.
  - P-CAN modules: BCM, PEPS, BSD, ESP, EPS, ABM, TCU, ECU, DLC. B-CAN modules: BCM, AUDIO, RADAR, A/C AUTO, AVM, A/C PANEL, ICM, DLC. TPMS GDS data stream fields (sensor ID/pressure kPa/temperature/learning status) and service functions (22-digit software configuration write, maintenance reset, AVM calibration).
- **Gaps still open:** no Chery/Jaecoo-specific English modern DTC manual for T1E/T18/T26; Omoda 5 EV/Jaecoo J5 EV service manual not public; no UDS routine hex; Chery proxi/coding bytes not public.

### 4.3 Jaecoo — J7 (T1EJ) Service Manual RU: 859 DTC+FTB / 720 base DTC (NEW)

- **Source:** Yandex Disk public file linked from jaecoo-club.ru thread: `https://disk.yandex.ru/d/eJA-5R2XZaodwg` → `T1EJ SQRF4J16C + 730DHB&730DHC 2023.8.28_RU.pdf.zip` (373,062,964 B, sha256 `2b72b6b926ddb001524b3b8c291c5603d7e49a974f88474df437c12b1f467a09`), unzipped **2,556 pages, 758,435,434 B**. License: OEM copyrighted Chery/Jaecoo service manual (RU); gitignored local reference only.
- **Derived `derived/jaecoo_j7_t1ej_dtc.json`:**
  - **859 unique DTC+FTB → 720 unique base DTC** (P 488, U 65, C 157, B 10 base); **OEM-specific (2nd char ≠ 0): 352**; **775 codes with RU descriptions** (84 codes only have code, no clean description).
  - Largest families are chassis/body/network codes (C 231 rows, B 11, U 71, P 546 code+FTB rows).
  - Example: `B1E8016`/`B1E8017` battery voltage < 8.5 V / > 16.5 V; `B1CE311` Up&Down commutator motor; `C1403xx`/`C1406xx`; `U015587` lost comm with IPC; `U021487` lost comm with PEPS.
  - Extraction: same `pdftotext -layout` + line/table heuristic as T19C. Descriptions sometimes contain layout bleed (e.g. column-mixed fragments) — flagged.
- **Note:** T1EJ is Jaecoo J7; many codes also apply to Omoda/Chery T1EJ/SHS variants; still brand-record as `jaecoo` with source note.

### 4.4 BYD — ATTO 3 Diagnostic Manual (644 DTC+FTB / 527 base) + Seagull/Dolphin CAN topology & VDS procedures (NEW)

- **BYD ATTO 3 Diagnostic Manual – RHD version**, 2023-02-13, 3,211p, 126 MB (`chats.chinamobil.ru/files/byd-atto-3-owners/applicationpdf/BYD ATTO3 Diagnostic Manual_en.pdf`; also BYD ATTO3 MPC/ACC Static Calibration PDFs 11p/12p). License: OEM copyrighted BYD; local reference only.
  - **Derived `derived/byd_atto3_dtc.json`:** **644 unique DTC+FTB → 527 unique base DTC**; base by letter **P 196, B 183, C 100, U 48**; OEM-specific base (2nd char ≠ 0) **406**. All 644 have descriptions; chapter tags (Power/Chassis/Body/Electrical/Interior and Exterior Trim).
  - Representative entries: `P1A0000` Serious Electric Leakage Fault; `P1A4100` Main Contactor Sintering; `P1A0C00` BIC1 Voltage Sampling Abnormal; `U20B100` BIC2 CAN Communication Timeout; `B1C0D12`; `C11B113`; `P2B9213` High Side Drive Open-circuited; `U014E87` Communication with Security Gateway Module Failed; `B165400` Left front impact sensor not connected; `B24D800` Handle input supply undervoltage.
  - **Terminal Definition tables** throughout the manual give CAN_H/CAN_L pins per ECU connector (e.g. chassis network CAN_H pin 5 / CAN_L pin 19; energy network CAN_H pin 25 / CAN_L pin 26; front radar DB60 CAN-H pin 3 / CAN-L pin 4, IG1 pin 5, GND pin 8; fuse refs F1/39 10A etc.). Not all extracted into JSON; PDF is authoritative.
- **BYD Seagull / Dolphin Mini reverse-engineering repo** (`github.com/ianeli1/byd_seagull_reverse_eng`, clone commit `2ecef19f8b4ce5769a26ff7d22b67c902bcb03bd`, 2026-09-16; **no LICENSE file → unlicensed-public-github**). Staged under `repos/byd_seagull_reverse_eng/`.
  - **`derived/byd_seagull_service_can.json`:** 14 VDS procedure entries (VIN reading/self-learning `[DTRM460220]`/`[DTRM461005]`, smart-key matching `[DTRM460349]`, EPS zero-position calibration `[DTRM460440]`, motor zero-position calibration `[DTRM460878]`, yaw-rate sensor calibration `[DTRM460151]`, installation/bench/final-line IPB calibrations, multipurpose camera calibration `[DTRM460864]`, domain-control secret-key replacement `[DTRM460723]`, mileage backup/write `[DTRM647114]`, inclination calibration `[DTRM460746]`, window-regulator init `[DTRM460995]`, TPMS reset from PAD screen `[DTRM460573]`), **28 ECU inventory rows**, 6 CAN subnets.
  - **Diagnostic CAN IDs (hex):** **0x741 (1857) request / 0x749 (1865) response** for PAD head-unit companion MCU (confirmed from decrypted `mcu_13_5_5.xcd`); **0x720/0x728** LDCU gateway, **0x747/0x74F** right domain controller, **0x782/0x78A** IPB integrated brake (candidates from Dolphin `BydDevelopmentTools.apk`, same DiLink 3.0 platform; verify live). **0x7DF** functional OBD broadcast. 500 kbit/s, 11-bit CAN.
  - **DLC pinout:** G03_1 lower-left instrument panel; pin 16 +12 V (fuse F2/04 10 A); pins 4/5 GND (Eg01); **pin 6 Diagnostic-CAN_H → LDCU G64(L)-15; pin 14 Diagnostic-CAN_L → LDCU G64(L)-37**; pins 1/9/10 charging-subnet CAN. DLC is **gateway-mediated** (only diagnostic net; not raw chassis/energy/body buses). Termination 120 Ω.
  - **BYD auto HAL feature-ids:** `notes/bydauto_featureids.csv` — 5,221 signal handles across 49 domains (not raw CAN arbitration IDs; e.g. `DTC_SET_FAULT_CODE_SET` 0xAA000046).
  - **Dolphin cross-ref (local `data/ev/byd-dolphin-hacking/docs/driver-display.md`):** UDS frame format `[chk_hi,chk_lo,total_pkts,pkt_num,data_len,00 03 E8,00 01,req_id_hi,req_id_lo,01,recv_id_hi,recv_id_lo,...UDS]`; commands `3E 80`, `10 05`; 6 domains (Smart Entry, Body, Energy, Chassis, ADAS, Body 2); CAN IDs same 0x720/0x728, 0x747/0x74F, 0x782/0x78A.
- **Gaps still open:** BYD Seal-specific manual (wiki.defective.tech empty shell; paid portals), Seal TX/RX pairs not enumerated separately; BYD Atto 3 existing 21 topology rows now supplemented by 3 new TX/RX pairs (0x720/0x728, 0x741/0x749, 0x747/0x74F) + 28 Seagull ECU-to-subnet rows (from 21 → 21+28 potential topology rows); Seal/Dolphin/Seagull UDS security-access algorithms remain closed.

### 4.5 Togg — official RMI portal evidence, T10F/T10X manuals & unofficial T10X fault/repair guide (NEW; still 0 public DTCs/CAN IDs)

- **Official Togg Technical Portal (RMI)**, fetched 2026-12-28 from `https://www.togg.com.tr/en/technical-portal` and `/technical-portal`:
  - Plans (EUR): **hourly 30, daily 60, weekly 180, monthly 480, yearly 3,600** (TR page: 1.000 / 2.000 / 6.000 / 16.000 / 120.000 TL).
  - Contents: Workshop Manual (Tamir Atölye Kılavuzu), Body Repair Manual (Gövde Onarım Kılavuzu), Part Catalog, Labour Time Catalog, **Wiring Diagrams (Bağlantı Şemaları)**, Technical Service Bulletins. No diagnostic software/DTC dictionary advertised.
  - Access: e-mail `rmi@togg.com.tr` with plan + company name/address/phone; credentials emailed; login at `https://toggservis.togg.com.tr/` (**login-gated; not bypassed**). Togg page does not cite EU 2018/858 Art.61 but this is the public RMI channel.
- **Official public PDFs staged (8 files):** T10X Owner's Manual TR/EN (216p), T10F Owner's Manual EN (212p), T10F Kullanıcı El Kitabı 2026 Ekim (212p), T10X Rescue Sheet EN (4p), T10X Kurtarma Kılavuzu TR (5p), T10F Rescue Sheet EN (4p), T10F Kurtarma Kılavuzu TR (4p). Older duplicate T10F TR manual, T10X catalog and T10X old EN Nov-2025 manual were verified but trimmed from staging (low diagnostic value; T10X EN/TR already in DB manuals).
- **Unofficial community doc**: `TOGG T10X ARIZALAR ve ÇÖZÜMLERİ v0.20` (04.05.2024, 26p TR, Telegram `t.me/ToggSahipleri`, Google Drive `1a59b5_EvpzQTQJlppV87a4jPcPFIR5IA`; **no explicit license**; disclaimer says unofficial). Documents: 4 categories/46 subsections; e.g. “Yüksek Voltaj Hatası”, “Vites Arızası”, “Kaplumbağa Modu”, “Batarya Arızası”; **in-car DTC reset procedure** (accessory mode → “DTC Sıfırla” → wait 10 s → “Yeniden Başlat” → wait 2–3 min → key off/on → door open/close), fuse box references (cabin fuse #2 / red 10), settings reset notes. **Contains no numeric DTC codes and no UDS/CAN IDs.**
- **Third-party dated article** (`otoideal.com/blog/togg-t10x-ariza-tespit-cihazi-ariza-kodlari`, 2026-08-31, fetched 2026-12-28): Togg T10X OBD socket (“Araç-Üstü Arıza Teşhis Soketi”) fed by **F9 fuse in cabin fuse box “Kabin Mini FB1”** block near steering column; **10 A for production up to 2024-12-31, 5 A for 2025+**; T10F manual name **“Araç-Üstü Arıza Teşhisi (OBD) CL30”**; as of Nov 2026 **no third-party scanner maker publishes Togg module-level coverage**; Togg has **not published a public DTC list**.
- **Gaps still open:** Togg DTC dictionary, ECU TX/RX pairs, UDS DIDs/routines, CAN DBC and wiring diagram remain **0 public records**; only paid portal (3,600 EUR/yr) or a Togg service/vehicle bench can supply them.

---

## 5. Staged artifacts + SHA-256 (manifest: `data/staged/wp33_remaining_gaps/chinese_togg/manifest.json`)

All files sit under gitignored `data/staged/wp33_remaining_gaps/chinese_togg/`; totals: **25 PDFs, 10 derived JSON, 1 repo clone, 1,161,622,925 bytes**. Every record/artifact is `vehicle_verified: false`.

| Staged file | Type | Size (bytes) | SHA-256 | Counts |
|---|---|---:|---|---|
| `files/mg4/EH32-X1_EU_Service_Diagnosis_and_Measurement_Manual_20220715.pdf` | PDF | 8336086 | `88c072397a3e33e9636fd342126880e37fac153ff747ce2de6adb5e1e07fbd8f` | {"unique_dtc_ftb": 525, "unique_dtc": 421} |
| `files/mg4/EH32_MG4_EV_UK_Service_Diagnostic_and_Measurement_Manual_Phenomena_based.pdf` | PDF | 1189906 | `e6656a865b931ec8363f540ccc9b56ea2203c3b16c259e073618206f8be30175` | {"usage": "symptom/diagnostic reference; DTC data derived from DTC Support + EU manual"} |
| `files/mg4/MG4_EV_UK_Guided_Fault_Finding_DTC_Support_v1.02.pdf` | PDF | 4732147 | `f08ee38da269c089054608d077c34a8569269fa547c7838de69f211b273331b7` | {"dtc_index_rows": 1688, "unique_dtc": 1171, "modules": 23} |
| `files/mg4/MG4_EV_UK_Guided_Fault_Finding_Live_Data_v1.02.pdf` | PDF | 1208597 | `d989bbb1fa3132cb23e27d2509428759893eae57186c2c8553582d27330ad45f` | {"live_data_modules": 23} |
| `files/mg4/MG4_Programming_and_Configuration.pdf` | PDF | 1340726 | `8ad2ad6738a57a90641ba5a5b9b8e641238957ee224eb69595e25c370536bcb3` | {"service_routines_named": 32} |
| `files/mg4/VDS_-_Vehicle_Diagnostic_System_User_Manual.pdf` | PDF | 20441816 | `1f7aca4d585fe13339a19c50f917760be3fc3c181c5ebb9327f16ce6a3951b57` | {"vds_manual": "159p"} |
| `files/mg4/EH32_MG4_EV_Description_and_Operation.pdf` | PDF | 6916101 | `57e195a826d124b0a34a55107223e19f94c79ab0458bbe0bb1f92fa8f046826f` | {} |
| `files/chery_omoda/T19C_E4T15C_Service_Manual_2022_ru.pdf` | PDF | 132137439 | `3dc4b77bc956da3dee56b6a0489ef4c02a2a5fcbc48029843c49a4696b0a7676` | {"unique_dtc_ftb": 489, "codes_with_description": 486, "unique_base_dtc": 435, "oem_specific_base_dtc": 180} |
| `files/chery_omoda/chery_tiggo7_electronics_guide.pdf` | PDF | 7725117 | `6a0898b4b46aac3944cf94f735364844af1504f99762e19e9a602749fedd4b49` | {"obd_dlc_pins": 10, "p_can_modules": 9, "b_can_modules": 8} |
| `files/chery_omoda/chery_a21_fora_dtc.pdf` | PDF | 198077 | `dd084c112d7dc7a846bf03458cf59660514e1449a35e163741af87af82321470` | {"unique_dtc": 44} |
| `files/chery_omoda/fcar_chery_v10.71_enfunc.pdf` | PDF | 530918 | `e2d7f6e15eceb57366cc0a0f170f6886cc0278bce195b2a095895c1f75b90f79` | {"parsed_rows": 564} |
| `files/chery_omoda/fcar_chery_v11.10_enfunc.pdf` | PDF | 532118 | `16481bd6806e51993b6ed365122694c8d57ca8f5e1602367f388cc39a18dd7f8` | {"parsed_rows": 975} |
| `files/chery_omoda/fcar_mg_v7.20_enfunc.pdf` | PDF | 132475 | `551d65898f1c1b0b1b10d136822753c9ca7b9640337ea603cdc0bbf197a2460b` | {"parsed_rows": 244} |
| `files/byd/BYD_ATTO3_Diagnostic_Manual_en.pdf` | PDF | 126321310 | `999fdcb7b6a832df08127923575a76323696b4c3eda3186ee8f714d13ccb2197` | {"unique_dtc_ftb": 644, "unique_dtc_base": 527, "terminal_definition_pages": "pinout tables present"} |
| `files/byd/BYD_ATTO3_MPC_Static_Calibration_V05.pdf` | PDF | 3431025 | `228d2f9485f5b729cf634b02469d71ecd30c2beb81d462b1280e41f0f0b9e396` | {"procedure_pages": 11} |
| `files/byd/BYD_ATTO3_ACC_Static_Calibration_V05.pdf` | PDF | 3300829 | `6e4f82f83932a60f3b90a188736d5c4ba5c7d0eaa7fe42f378c4a9a590e2700a` | {"procedure_pages": 12} |
| `files/togg/togg_t10x_owners_manual_tr_en.pdf` | PDF | 13048858 | `441f2fae76afa086b7bd74616cf5a96a91fd0da2d59be56d94f3f72c272ef571` | {} |
| `files/togg/togg_t10f_owners_manual_en.pdf` | PDF | 22466554 | `aa9f470b97f04dba54a3e16ce85ddecf450977f75a75a2c5322d4fb2e0143f08` | {} |
| `files/togg/togg_t10f_kullanici_el_kitabi_2026ekim.pdf` | PDF | 21706776 | `1ee97063635d162936e60ce400fe98582d6c823ea9aea79d712bcf92deb4ead9` | {} |
| `files/togg/togg_t10x_rescue_sheet_en.pdf` | PDF | 6919474 | `05ccb1d5cede708b53600eeff9818215d3a2a876f0adb9bc9e4f37ca5610a926` | {"pages": 4} |
| `files/togg/togg_t10x_kurtarma_kilavuzu_tr.pdf` | PDF | 8047777 | `120642359f520a33264fb5ad791d335dffbe3dd29d1331cbc0cc2a7dc27f3ae4` | {"pages": 5} |
| `files/togg/togg_t10f_rescue_sheet_en.pdf` | PDF | 8477249 | `18e6264b8c2252f3c5a8ab11bb41cd3681ef542907627b8278862621ced87ec2` | {"pages": 4} |
| `files/togg/togg_t10f_kurtarma_kilavuzu_tr.pdf` | PDF | 993607 | `55fdf210756f6091a6fb83c6fe8f40afd31433aca51f872894a2428c8484fed3` | {"pages": 4} |
| `files/togg/togg_t10x_ariza_ve_cozumleri_v0.20.pdf` | PDF | 1936762 | `94a980a28d891ba5dff614f7a78fd55381c0ff64b8820c816d8edb2ad96f4549` | {"pages": 26, "community_sections": 46} |
| `derived/byd_atto3_dtc.json` | derived | 101872 | `bde7b224a25874ec93f4294919ad25ab05a9fbc47435a43173732419551c8574` | {"records": 644, "unique_dtc_base": 527} |
| `derived/chery_omoda_t19c_dtc.json` | derived | 125941 | `580c7feeab1fe77e13e5149001f81ac9151cdec208a6b1049a2ccb15ce61afb9` | {"records": 486, "unique_dtc_ftb": 489, "unique_base_dtc": 435, "oem_specific_base_dtc": 180} |
| `derived/chery_a21_fora_dtc.json` | derived | 4732 | `60838c57bbe0ab52c32d7ab57a5b234745e09de70b670c796b260cf35b1c5c22` | {"records": 44} |
| `derived/chery_omoda_mg_fcar_functions.json` | derived | 278246 | `ef6a6a0863c76c613d0fb35787ab6c94411c1df4996b91ff91d43de443709e01` | {"chery_v10_71_rows": 564, "chery_v11_10_rows": 975, "mg_v7_20_rows": 244} |
| `derived/chery_tiggo7_network_dlc.json` | derived | 1610 | `7a8c70356a785ae9b930f89557680e62cd5dfc10fdd5f86b260810e74c298fe8` | {"dlc_pins": 10, "p_can_modules": 9, "b_can_modules": 8} |
| `derived/mg4_oem_dtc.json` | derived | 383265 | `9724d8736c0a37ec8c01e6a21fddd2c0322c9fcc1f43d274013bd5bfcce6de0d` | {"records": 1688, "unique_dtc": 1171} |
| `derived/mg4_routines_names_only.json` | derived | 4647 | `9a810b2e4d1aad774e4c700504cc03399b34d13fbfa085f9e89f90e176aa2331` | {"service_routines": 32, "hex_available": false} |
| `derived/byd_seagull_service_can.json` | derived | 12604 | `ad61066644eb7d0f7659d872ca6574edf5cc1090f3ab6c08c7484fb894e1c884` | {"vds_procedures": 14, "ecus": 28, "diagnostic_id_pairs": 4} |
| `derived/togg_t10x_t10f_tech.json` | derived | 7004 | `6d305678de9c8217204012a7ff46fb437e23c30f831b5751bf6658ac0c4a6960` | {"official_manuals": 9, "community_sections": 46, "rmi_plans": 5, "public_togg_dtc_codes": 0} |
| `repos/byd_seagull_reverse_eng` | repo | 2064026 | `(git clone; HEAD 2ecef19f8b4ce5769a26ff7d22b67c902bcb03bd)` | {"notes_files": 25, "bydauto_featureids_rows": 5221, "ecu_inventory_rows": 28, "vds_procedures": 14, "can_subnets": 6} |
| `files/chery_omoda/jaecoo_j7_T1EJ_SQRF4J16C_730DHB_DHC_2023_ru.pdf` | PDF | 758435434 | `8c27b5b11e785c7988babaaa83da711685596e6d96d306d9de5c1156b95bc6bd` | {"unique_dtc_ftb": 859, "codes_with_description": 775, "unique_base_dtc": 720, "oem_specific_base_dtc": 352} |
| `derived/jaecoo_j7_t1ej_dtc.json` | derived | 195826 | `fadc8c3df43cdca3e05f00eeeaa92148f1d15919383bbe0eb727698f3dec2d8b` | {"records": 775, "unique_dtc_ftb": 859, "codes_without_description": 84, "unique_base_dtc": 720} |

- Provenance repo entry: `repos/byd_seagull_reverse_eng` → `https://github.com/ianeli1/byd_seagull_reverse_eng`, commit `2ecef19f8b4ce5769a26ff7d22b67c902bcb03bd` (2026-09-16), license `unlicensed-public-github`.
- Source zip for Jaecoo manual: Yandex Disk public file, zip sha256 `2b72b6b926ddb001524b3b8c291c5603d7e49a974f88474df437c12b1f467a09` (verified matches Yandex Disk metadata).

---

## 6. Dead-End Ledger (2026-12-28)

| Target / OEM | URL / Source | Channel | Status / Reason | Date |
|---|---|---|---|---|
| MG4 circuit diagrams | `https://www.ifixit.com/Document/mTKq6oKppLG2MRUP/MG4-Circuit-Diagrams.pdf` | iFixit | Returned HTML (78,881 B), not PDF — rejected SPA/HTML | 2026-12-28 |
| Chery Tiggo 8 service manuals | `https://cardiagn.com/chery-tiggo-8-t1d-1-6t7dct-service-manual-2020/` (+ `cardiagn.com/chery/...`) | cardiagn.com | HTTP 403 Forbidden nginx; not bypassed | 2026-12-28 |
| Chery Tiggo 7 Pro T1E/T1EJ manuals | `https://en.chery-club.eu/manual_download.php?id=440,254,252,251,250` + `manual_download_act.php` | chery-club.eu | HTTP 403 / empty body / login-VIP registration required; not bypassed (public metadata on pages only) | 2026-12-28 |
| Chery DTC xlsx | `http://avtosfera74.ru/wp-content/uploads/2021/05/Chery.xlsx` | avtosfera74.ru | HTTP 404 (file removed); page HTML only | 2026-12-28 |
| BYD Seal manuals | `https://wiki.defective.tech/en/BYD/References`, `/references/Seal/Diagnostic_Manual/en_US/index.html`, `/references/Seal/PDFs/Seal Diagnostic Manual RHD_SMV2 2023.12.21.pdf`, Service_Manual, Circuit_Atlas | wiki.defective.tech | Every URL returns 44-byte empty HTML (`<html><head></head><body></body></html>`); PDFs return same empty HTML; Wayback has frameset index only, `tocnav.html` 404 in Wayback | 2026-12-28 |
| BYD Seal manuals | `bydrepairmanual.com`, `newzealandmotors.com`, `bydrepairdata.com`, `servicepartmanuals.com` ($80), `manuali-officina.com` (€8.99), `workshop-manuals.org` (€9.99) | paid portals | Subscription/login/paywall; not bypassed; listed in solution-first | 2026-12-28 |
| BYD ATTO3 EV RHD Circuit Diagram | `chats.chinamobil.ru/.../BYD ATTO3 EV RHD Circuit Diagram_en.pdf` | public mirror | 1.46 GB PDF; download timed out at 566 MB (partial deleted; low value vs 126 MB Diagnostic Manual) | 2026-12-28 |
| BYD ATTO3 Service Manual | `chats.chinamobil.ru/.../BYD ATTO3 Service Manual_en.pdf` | public mirror | 399 MB / 1,431p maintenance manual downloaded & checked: no DTC tables (maintenance only); trimmed from staging | 2026-12-28 |
| Chery Tiggo 8 maintenance PDFs | carmanualsclub.com files `f51b9a...pdf` (142 MB/291p RU), `3a858a...pdf` (13 MB/34p ZH) | carmanualsclub.com | Downloaded & checked: 0 DTC codes (owner/maintenance only); deleted from staging | 2026-12-28 |
| Chery/Omoda DTC | `smart69.ru/stati/kody-oshibok-chery`, `/kody-oshibok-omoda`, 15 category pages | smart69.ru | Mixed-brand generic/aggregated dictionary (category pages include Ford/Toyota/etc.); not trustworthy brand-specific; rejected as generic/ambiguous | 2026-12-28 |
| Omoda/Chery Krutilvertel chapter 10 | `krutilvertel.com/chery-tiggo-7pro-2020-glava10-diagnostika-i-proverki` | krutilvertel.com | Page is book TOC/sample text; DTC tables not in HTML (paid book); 0 codes found | 2026-12-28 |
| Chery Omoda/Jaecoo manuals | `service.omodajaecoo.com` (Marelli MaRIS) | OEM service portal | "You must be logged in to see content!" / subscription; not bypassed (FAQ lists service manual, wiring diagram, DTC search) | 2026-12-28 |
| Togg technical portal | `https://toggservis.togg.com.tr/`, `togg.com.tr/technical-portal` | Togg official | Login/paid (30 EUR/h … 3,600 EUR/yr via rmi@togg.com.tr); public pricing captured; content not accessible without account | 2026-12-28 |
| Togg fault list | `scribd.com/document/799111897/...` (T10X Arıza ve Çözümleri), `scribd.com/document/862232341/...` | Scribd | Login/paywall; not bypassed (the same T10X doc v0.20 was obtainable publicly via Google Drive from donanimhaber forum) | 2026-12-28 |
| Omoda C5 / BYD Seal / Jaecoo J7 / Tiggo 7 Pro / Dolphin docs pages | `chinamobil.ru/eng/...?view=files` | chinamobil.ru | Generic/empty pages (no `.pdf` links) except BYD Yuan Plus; no payload | 2026-12-28 |
| Chery Omoda manual | `avtoservis.online/chery/oshibki-chery` | avtoservis.online | HTTP 404 (article does not exist under that slug) | 2026-12-28 |
| Chery-club.ru docs | `chery-club.ru/doc_text.php?docid=1863...`, `carpedia.club/...` | old RU doc sites | Not fetched beyond ledger check; superseded by T19C manual (same 5-char DTC structure) | 2026-12-28 |
| Togg old EN 2025 manual / catalog / duplicate TR | trumore CDN files | Togg CDN | Verified but trimmed (superseded by newer T10F 2026 TR + T10X TR_EN staged; catalog non-technical) | 2026-12-28 |
| Jaecoo J7 RU manual mirror | en.chery-club.eu manuals for Jaecoo J7 | chery-club.eu | Blocked 403/login; **bypassed cleanly via public Yandex Disk link on jaecoo-club.ru forum** (downloaded, sha256 verified) | 2026-12-28 |
| Paid manual shops | payhip.com/b/JUF8B (€19.49), mdjc-manuals.com ($15.12), autoepcservice.com ($20), servicepartmanuals.com ($80), cars-technical.com, baochimingche.com, vwodis.com | paid shops | Paywalled; not bypassed; legal purchase options noted | 2026-12-28 |

---

## 7. Honest limits

1. **`vehicle_verified: false` everywhere.** All data is software-extracted from OEM service manuals and community docs; no claim is bench- or vehicle-verified. Real ECU behavior (DTC storage conditions, FTB semantics, routine execution) requires bench/vehicle `--mode real` read-only validation.
2. **Text extraction noise.** DTC descriptions were extracted with `pdftotext -layout` and table heuristics. Known artifacts:
   - MG4: 19 of 1,688 descriptions are short/wrapped fragments (e.g. `P0564 96` “Failure OFF”, `U0164 87` “(HVAC) OFF”); some IMCU/BCM/IBS descriptions include wrapped/merged PDF text. Module attribution may be off where a module name broke across header lines.
   - T19C Chery/Omoda: 3 of 489 DTC codes had no clean description; several descriptions merge adjacent table cells (e.g. `P218500`). 486/489 covered.
   - Jaecoo T1EJ: 84 of 859 codes lack a description; several descriptions contain column bleed (e.g. `B1E8102` “гового электродви”).
   - Chery A21: 44/44 codes, but two-column PDF crop causes truncated words and a few merged descriptions.
   - FCAR function rows: parsed heuristically from 2-column PDFs; `row_count` counts may include wrapped continuation rows; treat as coverage hints, not exact table counts.
3. **No UDS hex routines/DIDs for MG/Chery/Jaecoo/BYD.** MG4 manuals publish SIPS menu paths only (`hex_available:false`). BYD Seagull VDS procedures are menu paths, not hex. BYD Atto 3 manual has no 0x22 DID tables in text.
4. **DTC code strings reuse across brands.** “Net-new vs all existing DTC code strings” in the 162k-row global DTC DB is only 137 unique codes because generic dictionaries already hold many P0/U0/B0/C0 codes and shared manufacturer codes; the real gap fill is **brand-specific attribution + OEM descriptions + FTB/lamp/level/module** (2,862 brand-attributed base DTCs vs baseline).
5. **Mid-hunt external DB ingest.** See §1 warning: another process ingested intermediate MG files at 08:49. This agent made no DB/schema/tool/sync changes; curated final data is in `derived/`.
6. **Togg remains 0 public DTC/DID/CAN rows.** Only official manuals/rescue sheets, RMI portal pricing/contact, and an unofficial Turkish fault-resolution guide (no codes) were obtainable publicly. No public Togg DBC, CAN log, wiring diagram, service manual or DTC dictionary was found across ZH/EN/RU/TR searches.
7. **Copyright / non-commercial.** All OEM PDFs are copyrighted and remain strictly under gitignored `data/`; not committed, not redistributed; personal non-commercial use only (AGENTS §5).
8. **`tools/audit_local_hidden_routines.py` missing** in repo — manual local scan performed instead; a future WP should repair/restore that tool.

---

## 8. Solution-first next steps (legal, dated primary evidence)

1. **Togg T10X/T10F DTC + wiring + service data (legal paid RMI channel, verified 2026-12-28):**
   - E-mail `rmi@togg.com.tr` requesting **hourly 30 EUR** (best for personal one-off) or **daily 60 EUR** access; get username/password for `https://toggservis.togg.com.tr/`; portal contains **Workshop Manual, Wiring Diagrams, TSB, Body Repair, Parts & Labour Time catalogs** — the only legal source for Togg DTC meanings, ECU pinouts, TX/RX IDs and service routines. Ask specifically whether the Wiring Diagrams/Workshop Manual include CAN matrix/ECU diagnostic addresses (portal landing page mentions no diagnostic software). Alternatively book a Togg authorized service or attach a CAN logger at OBD pins 6/14 with the F9 fuse confirmed (10 A ≤2024-12-31 / 5 A 2025+).
   - For personal DIY diagnostics: OBD-II socket is under driver-side dashboard near steering column; generic ELM327 can read standard OBD-II PIDs; module-level DTCs need Togg service tool (no third-party coverage published as of Nov 2026).
2. **Chery / Omoda / Jaecoo missing coverage:**
   - `service.omodajaecoo.com` (Marelli MaRIS) — paid subscription gives **Service manual, Electrical wiring diagrams, Diagnostic procedures with DTC search, Labour times, Special tools** for Omoda/Jaecoo (English online only; no download; registration + payment). For a personal project, request a short plan and export the DTC pages for Omoda 5 EV / Jaecoo J5 EV / J7 SHS.
   - Public follow-up: `en.chery-club.eu` VIP/manual purchase (T1E Tiggo 7 Pro service manual 2,846p, 79.7 MB — registration/payment) and `Tiggo 8 T1D` service manual (2152p, $20 at autoepcservice.com) — legal purchase if needed; do not bypass 403.
3. **BYD Seal / Seagull gap:**
   - Buy BYD Seal Diagnostic Service Manual (1,770 diagnostic topics) from a legal portal (e.g. `bydrepairmanual.com` subscription, `newzealandmotors.com` $50, `manuali-officina.com` €8.99) or request access via BYD EU RMI portal (Reg. 2018/858). The staged ATTO 3 manual already unlocks 527 base DTC + pinouts for ATTO 3; Seagull/Dolphin pairs (0x741/0x749, 0x720/0x728, 0x747/0x74F) are ready for bench validation.
   - For BYD Seal TX/RX pairs specifically: capture live UDS with a CANable/PCAN at OBD pins 6/14 (gateway-mediated) using `0x7DF` functional + physical pairs discovered by scan; compare with Dolphin/Atto3 candidate pairs.
4. **MG HS / MG ZS EV DTC & routines:**
   - Public MG4 manuals give MG4 only. For MG HS/ZS, obtain SAIC MG service manual via MG dealer/RMI portal or purchase from legal manual vendors; meanwhile add MG4 DTCs (1,171) + 32 routine names to the index with explicit `model: MG4 EV (EH32)` scope so users don’t misapply HS codes.
5. **Integration order for the parent ingest agent (headless, no DB writes by me):**
   1) Ingest `derived/jaecoo_j7_t1ej_dtc.json` (720 base DTC, brand=jaecoo, scope=T1EJ/J7, license=OEM-manual-local, confidence=imported_unverified).
   2) Ingest `derived/byd_atto3_dtc.json` (527 base DTC, brand=byd, scope=ATTO3-RHD) + update BYD topology with `derived/byd_seagull_service_can.json` (3 new TX/RX pairs + 28 ECU rows; mark candidate pairs confidence=inferred).
   3) Ingest `derived/chery_omoda_t19c_dtc.json` (435 base DTC → brand=omoda/chery scope=T19C; note Omoda C5/Tiggo 7 Pro) + `chery_a21_fora_dtc.json` (44 → brand=chery scope=A21 legacy).
   4) Ingest `derived/mg4_oem_dtc.json` (1,171 base DTC, brand=mg, scope=MG4-EH32); **fix/replace** the 1,183 `generic` rows that the external ingest wrote from the raw MG4 text file; then add `mg4_routines_names_only.json` as named routines (`hex_available:false`).
   5) Ingest Togg manuals (`files/togg/*.pdf`) + `togg_t10x_t10f_tech.json` as manual reference entries; record Togg RMI portal in dead-end/solution registry.
   6) Verify with `python3 -B tools/sync_data.py --strict`, `file_ledger` coverage, and DO NOT commit `data/`.
6. **Bench validation (when hardware available):** BYD Atto 3/Seagull 0x741/0x749 and 0x720/0x728 UDS read-only (`0x22 F190` VIN, `0x19 02` DTC read) via CANable at OBD 6/14; MG4 23-module DTC read via `0x19`; record raw frames under `sessions/` (gitignored) and flip specific records to verified only then.


### Appendix A — Full `NEW_URL` list from `url_ledger.py check` (all checked NEW_URL; no SKIP matched)
```
https://oss-public.fcar.com/public/car-file/a7/cf/cardb/china/chery/v10.71/enfunc.pdf
https://siteguru.co.uk/MG4/Manuals/EH32-X1 EU Service Diagnosis and Measurement Manual_EN 20220715.pdf
https://siteguru.co.uk/MG4/Manuals/EH32 MG4 EV UK Service Diagnostic and Measurement Manual Phenomena based.pdf
https://ifixit.com/Document/mTKq6oKppLG2MRUP/MG4-Circuit-Diagrams.pdf
https://cargeek.live/docs/chery_tiggo7_Electronics_Guide_VAJUSWU.pdf
https://chinamobil.ru/eng/byd/yuan-plus
https://toggprodcdn.blob.core.windows.net/trumore/T10F_Kullanici_El_Kitabi_2026Ekim.pdf
https://trumore-cdn.togg.cloud/T10X_Kurtarma_Kilavuzu.pdf
https://trumore-cdn.togg.cloud/T10X_Rescue_Sheet.pdf
https://trumore-cdn.togg.cloud/eu_web/ToggT10FKurtarmaKılavuzu_TR.pdf
https://togg-prd-cdn-ebcuc9ayg8fgegc8.z01.azurefd.net/trumore/T10F_Rescue_Sheet.pdf
https://togg-prd-cdn-ebcuc9ayg8fgegc8.z01.azurefd.net/trumore/T10F_Owners_Manual_TR_EN.pdf
https://togg-prd-cdn-ebcuc9ayg8fgegc8.z01.azurefd.net/trumore/T10F_Kullanici_El_Kitabi_TR_TR.pdf
https://trumore-cdn.togg.cloud/T10X_Owners_Manual_TR_EN.pdf
https://trumore-cdn.togg.cloud/ToggT10XKatalog.pdf
https://togg.com.tr/technical-portal
https://togg.com.tr/en/technical-portal
https://cardiagn.com/byd/byd-atto-3
https://cardiagn.com/chery-tiggo-8-t1d-1-6t7dct-service-manual-2020
https://mgevs.com/threads/mg-software-and-manual-downloads-site.14150
https://chinamobil.ru/files/byd-atto-3-owners/applicationpdf/BYD ATTO3 Diagnostic Manual_en.pdf
https://chinamobil.ru/files/byd-atto-3-owners/applicationpdf/BYD ATTO3 Service Manual_en.pdf
https://chinamobil.ru/files/byd-atto-3-owners/applicationpdf/BYD ATTO3 EV RHD Circuit Diagram_en.pdf
https://chinamobil.ru/files/byd-atto-3-owners/applicationpdf/BYD ATTO3 Body Repair Manual_en.pdf
https://chinamobil.ru/files/byd-atto-3-owners/applicationpdf/BYD ATTO3 MPC Static Calibration V05.pdf
https://chinamobil.ru/files/byd-atto-3-owners/applicationpdf/BYD ATTO3 ACC Static Calibration V05.pdf
https://chinamobil.ru/eng/chery/tiggo-7
https://chinamobil.ru/eng/chery/tiggo-8
https://chinamobil.ru/eng/chery/omoda-5
https://chinamobil.ru/eng/mg
https://chats.chinamobil.ru/files/byd-atto-3-owners/applicationpdf/BYD ATTO3 Diagnostic Manual_en.pdf
https://chats.chinamobil.ru/files/byd-atto-3-owners/applicationpdf/BYD ATTO3 Service Manual_en.pdf
https://chats.chinamobil.ru/files/byd-atto-3-owners/applicationpdf/BYD ATTO3 EV RHD Circuit Diagram_en.pdf
https://chats.chinamobil.ru/files/byd-atto-3-owners/applicationpdf/BYD ATTO3 MPC Static Calibration V05.pdf
https://chats.chinamobil.ru/files/byd-atto-3-owners/applicationpdf/BYD ATTO3 ACC Static Calibration V05.pdf
https://chats.chinamobil.ru/files/byd-atto-3-owners/applicationpdf/BYD ATTO3 Body Repair Manual_en.pdf
https://siteguru.co.uk/MG4/Manuals
https://siteguru.co.uk/MG4
https://siteguru.co.uk/MG4/Manuals/MG4 EV UK Guided Fault Finding DTC Support v1.02.pdf
https://siteguru.co.uk/MG4/Manuals/MG4 EV UK Guided Fault Finding Live Data v1.02.pdf
https://siteguru.co.uk/MG4/Manuals/MG4 Programming and Configuration.pdf
https://siteguru.co.uk/MG4/Manuals/VDS - Vehicle Diagnostic System User Manual.pdf
https://siteguru.co.uk/MG4/Manuals/EH32 MG4 EV Description and Operation.pdf
https://siteguru.co.uk/MG4/Manuals/EH32 MG4 EV UK Service Circuit Diagrams.pdf
https://siteguru.co.uk/MG4/Manuals/MG4 Circuit Diagrams.pdf
https://siteguru.co.uk/MG4/Manuals/Wiring diagrams.pdf
https://siteguru.co.uk/MG4/Manuals/MG4 Body Repair Manual.pdf
https://oss-public.fcar.com/public/car-file/a7/cf/cardb/china/mg/v7.20/enfunc.pdf
https://oss-public.fcar.com/public/car-file/a7/cf/cardb/china/chery/v11.10/enfunc.pdf
https://drive.google.com/file/d/1a59b5_EvpzQTQJlppV87a4jPcPFIR5IA/view
https://forum.donanimhaber.com/yerli-otomobil-togg-ana-konu--141391586-193
https://frmtr.com/motorlu-araclar-kronik-sorunlar/9100326-togg-t10x-kronik-sorunlari-ve-arizalari-togg-t10x-ariza.html
https://manualslib.com/manual/4615837/Togg-T10x.html
https://drive.google.com/uc
https://en.chery-club.eu/manuals.php
https://automotive-manuals.net/jaecoo
https://automotive-manuals.net/chery
https://automotive-manuals.net/mg
https://automotive-manuals.net/togg
https://automotive-manuals.net/byd
https://automotive-manuals.net/app/download/15668210022/Chery+A21+Fora+Fault+Codes+DTC.pdf
https://automotive-manuals.net/app/download/12655436922/Chery+Fora-A21-Service+manual.pdf
https://en.chery-club.eu/manual_download.php
https://en.chery-club.eu/manual_download_act.php
https://smart69.ru/stati/kody-oshibok-chery
https://smart69.ru/stati/kody-oshibok-omoda
https://avtoservis.online/omoda/oshibki-omoda
https://krutilvertel.com/chery-tiggo-7pro-2020-glava10-diagnostika-i-proverki
https://chery-club.ru/doc_text.php
https://carpedia.club/Diagnostika-neispravnostej-elektrooborudovaniia-Chery-Tiggo
https://aboutthecars.com/omoda/obd2-on-the-omoda
https://smart69.ru/stati/kody-oshibok-gibridnykh-i-ehlektro
https://smart69.ru/stati/kody-oshibok-shiny-can-i-svyazi
https://smart69.ru/stati/kody-oshibok-blokov-upravleniya-i-pitaniya
https://smart69.ru/stati/kody-oshibok-toplivnoj-sistemy
https://smart69.ru/stati/kody-oshibok-ehmissii-katalizator-egr-evap
https://smart69.ru/stati/kody-oshibok-vpuska-i-drosselya
https://smart69.ru/stati/kody-oshibok-akpp-i-transmissii
https://smart69.ru/stati/kody-oshibok-turbonadduva
https://smart69.ru/stati/kody-oshibok-srs-podushki-bezopasnosti
https://smart69.ru/stati/kody-oshibok-zazhiganiya-i-propuskov
https://smart69.ru/stati/kody-oshibok-abs-i-tormozov
https://smart69.ru/stati/kody-oshibok-okhlazhdeniya
https://smart69.ru/stati/kody-oshibok-zapuska-i-immobilajzera
https://smart69.ru/stati/kody-oshibok-podveski-rulevogo-i-privoda
https://smart69.ru/stati/kody-oshibok-esc-esp-i-datchikov-dinamiki
https://otoideal.com/blog/togg-t10x-ariza-tespit-cihazi-ariza-kodlari
https://to-gg.com/wp-content/uploads/2024/04/Togg-T10X-HA±zlAı-Klavuz.pdf
https://toggservis.togg.com.tr/
https://github.com/eruman34/ha-trumore-connect
https://github.com/mn-su/togg_t10x_dokumantasyon
https://chats.chinamobil.ru/files/omoda-c5-club/applicationpdf/T19C+E4T15C Service Manual 20220630(ru).pdf
https://github.com/ianeli1/byd_seagull_reverse_eng
https://service.omodajaecoo.com/technical-information/chery/tiggo-7-csh/left-hand/tiggo-7-pro-phev
https://service.omodajaecoo.com/
https://carmanualsclub.com/files/f51b9a09c38dec7b156793f550f324721691e0bdd20fcbfe62799d450e55d555.pdf
https://carmanualsclub.com/files/3a858aa9487081b61b3af7a1d26257fcffbffc8a8d49fc0224ae96dde52e3a1a.pdf
https://carmanualsclub.com/chery-tiggo-8-maintenance-and-owners-manuals-pdf
https://chinamobil.ru/eng/chery/omoda-c5
https://chinamobil.ru/eng/byd/seal
https://chinamobil.ru/eng/chery/jaecoo-j7
https://chinamobil.ru/eng/chery/tiggo-7-pro
https://chinamobil.ru/eng/byd/dolphin
https://avtosfera74.ru/wp-content/uploads/2021/05/Chery.xlsx
https://avtosfera74.ru/kody-oshibok-obd2-chery
https://avtoservis.online/chery
https://avtoservis.online/jaecoo/rasprostranennye-oshibki-jaecoo-polnyj-gid
https://avtoservis.online/chery/oshibki-chery
https://avtoservis.online/chery/diagnosticheskij-razem-chery
https://wiki.defective.tech/en/BYD/References
https://wiki.defective.tech/references/Seal/PDFs/Seal Diagnostic Manual RHD_SMV2 2023.12.21.pdf
https://wiki.defective.tech/references/Seal/Diagnostic_Manual/en_US/index.html
https://wiki.defective.tech/references/Seal/Service_Manual/en_US/index.html
https://wiki.defective.tech/references/Seal/Circuit_Atlas/en_US/index.html
https://web.archive.org/web/2026/https:/wiki.defective.tech/references/Seal/Diagnostic_Manual/en_US/index.html
https://disk.yandex.ru/d/eJA-5R2XZaodwg
https://archive.org/wayback/available
https://web.archive.org/cdx/search/cdx
http://web.archive.org/web/20250718201404/https:/wiki.defective.tech/references/Seal/Diagnostic_Manual/en_US/index.html
http://web.archive.org/web/20250718201404/https:/wiki.defective.tech/references/Seal/Diagnostic_Manual/en_US/tocnav.html
https://cloud-api.yandex.net/v1/disk/public/resources
https://cloud-api.yandex.net/v1/disk/public/resources/download
https://downloader.disk.yandex.ru/disk/2eaab64605d15f9a5ad53bac279fb4e35f975beddc46f846cfb3e90a107a6907/6b324daa/imTtfq576XkV0hPD0-kUsghmynFLlpr8RDgEhM7V_7lzdIV5l8MHsg0VKOyBirGpK35wC79lVpbKGo3Z_OW8zg==
```

