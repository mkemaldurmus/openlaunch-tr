# WP35 Deep Hunt — HKMC 2014–2021, Chery Turkey Fleet, MG & BYD Gaps

**Date:** 2026-12-30 / 2026-12-31  
**Mode:** research-only. **No `.rs` edits, no `openlaunch_unified.sqlite` edits, no `git commit`/`git push`.** All staging is under gitignored `data/staged/wp35_hkmc_cn/`. Every extracted record keeps `source`, `license`, `confidence` and **`vehicle_verified: false`**.  
**Staging:** `/home/kemal/Desktop/openlaunch-tr/data/staged/wp35_hkmc_cn/` — `downloads/` 38 files / 20.4 MB, 9 cloned/inspected repos, `extracted/` 26 JSON files, `extract_wp35.py`, `manifest.json`.  
**URL ledger:** every candidate URL was checked with `python3 tools/url_ledger.py check <url...>` before fetch/clone. `url_ledger.py sync --strict` was **not** run (it writes SQLite); the implementation/parent agent must run it after review.

---

## 0. Executive Summary

| Track | Baseline gap (current DB read-only) | What this pass added | Structured JSON |
|---|---|---|---|
| **A — Hyundai/Kia 2014–2021 non-SGW UDS** | hyundai routines 27,038 (all GDS-era), kia 5,664; proxi hyundai 1 / kia 21 (mostly legacy/HMG); no public 0x2E coding bytes | **37 new Ioniq AE PIDs + 226 new Ioniq AE DTCs + 107 `0x2F` IOControl entries (45 verified / 62 unverified, per canair flags) + 2 BCM `0x31` probe results** from local canair YAML; HKMC ES95486 spec facts (DID ranges, `C0DE` EOL DID, IOControl families, routine ranges, session/security rules); **56-row Hyundai ECU map (+18 new pairs)**; **37 CarCoding coding-setting names** (CLU 17, BCM TPMS 18, TPMS read-only 2); CarScanner service-function list (bleed/AT adaptation/service reset); **51 TSB DTC rows (16 absent in DB: 2 Hyundai + 14 Kia)**; 7DCT/SAS/EPB/SGW procedures | `hkmc_local_canair_uds_assets.json`, `hkmc_carcoding_ecu_map.json`, `hkmc_carcoding_coding_settings.json`, `hkmc_carscanner_service_functions.json`, `hkmc_zakwakian_dtc_tsb_additions.json`, `hkmc_procedures_and_service_routine_refs.json`, `hkmc_local_battery_emulator_bms_uds.json` |
| **B — Chery Turkey fleet (Tiggo 7 Pro, 8 Pro, Omoda 5, Tiggo 4)** | chery dids=229, routines=0, proxi=0, topology=12 | **39-row CarCoding Chery ECU address map (+31 new TX/RX pairs)**; **11 BCM coding settings + 5 CVT25 DTC English labels**; BCM 188-bit/48-bit community coding evidence (char positions, sample codes, `config2_byte*_bit*`, CRC-8/SAE-J1850 format); **Tiggo 7 Pro CAN manual topology** (5 buses, CGW 20-pin map, DLC pins 6/14, module pins); XTOOL v9.80 **1,870 SP service functions**; FCAR v11.71 1,772 heuristic rows; eQ1 BMS/TPMS local UDS; exo-elec opendbc Chery DBC 34 msgs/124 signals + CAN fingerprints | `chery_carcoding_ecu_map.json`, `chery_carcoding_coding_and_dtc.json`, `chery_bcm_188bit_coding_evidence.json`, `chery_tiggo7pro_can_topology.json`, `chery_xtool_v9_80_functions.json`, `chery_fcar_v11_71_functions.json`, `chery_eq1_bms_tpms_uds.json`, `exo_elec_opendbc_chery_byd_mg_can.json` |
| **C — MG (ZS/HS/MG4) & BYD (Atto 3/Seal U/Dolphin/Han)** | mg dids=3,360, routines=32 (names only), topology=63; byd dids=1,654, routines=31, topology=29 | **MG 27-row ECU map (+6 new pairs)** + 1 read-only DRL coding setting; **MG OVMS GWM auth flow** (`10 03 → 27 41/42 → 27 01/02 → 31 01 AA FF 00 → 31 03 AA FF`) + 22 ECU/F194 module map; **BYD 80-row ECU map (+65 new pairs)**; **BYD Atto 3 non-token/seed-key routines**: `31 01/02 20 08` isolation-monitor disable/enable, `2E 1FFC/1FFD` SOC/Ah calibration, `27 01/02` seed-key algorithm, `19 02 09`/`14 FF FF FF`, cell-balance DIDs `0040–00BD`; **Denza Z9GT (BYD family) 68-ECU catalog + 829 public TOC DTC headings** (scope Denza, not OEM-verified) | `mg_carcoding_ecu_map.json`, `byd_carcoding_ecu_map.json`, `mg_ovms_gwm_auth_and_service.json`, `byd_local_battery_emulator_uds.json`, `denza_lab_z9gt_ecu_catalog.json`, `denza_lab_z9gt_public_dtc_index.json`, `mg_byd_carcoding_supported_and_settings.json` |

**Biggest actionable wins for the next ingest step:**
1. **HKMC (A):** ingest the local-canair *Ioniq AE EV (2016–2020 non-SGW)* additions: **37 PIDs absent from SQLite, 226 DTCs absent, 107 `0x2F` IOControl entries, 2 routine records** (`hkmc_local_canair_uds_assets.json`), plus the 18 new CarCoding Hyundai TX/RX pairs and 16 new Kia/Hyundai TSB DTCs.
2. **Chery (B):** ingest the **39-row CarCoding ECU topology (+31 new pairs)** and the **Tiggo 7 Pro CAN manual bus topology**; coding is still names/community-format only (no verified 188-bit map/bytes), so do **not** fabricate proxi_coding bytes. XTOOL/FCAR add function-name coverage and special-function names, not hex RIDs.
3. **MG/BYD (C):** ingest **MG +6** and **BYD +65** new ECU topology pairs, MG GWM auth routine metadata, and BYD Atto 3 routine/calibration metadata (clearly marked security/safety-gated, **not** enabled in `--mode real` read-only).

---

## 1. Phase 1 — Local `data/` Audit (read-only SQLite + local assets)

### 1.1 SQLite baseline (`baseline_sqlite_counts.json`)

Read-only snapshot (`mode=ro`) at hunt time; DB was never written:

| Brand | dtcs | dids_pids | proxi_coding | ecus | routines | can_messages | seedkey_refs | ecu_topology | manuals |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| hyundai | 8,836 | 55,434 | 1 | 5,222 | 27,038 | 3,396 | 3 | 160 | 1,904 |
| kia | 838 | 33,381 | 21 | 1,288 | 5,664 | 403 | 0 | 81 | 726 |
| genesis | 0 | 6,454 | 1 | 13 | 0 | 44 | 0 | 40 | 7 |
| **chery** | **477** | **229** | **0** | **3** | **0** | **46** | **0** | **12** | **1,546** |
| omoda | 0 | 0 | 0 | 1 | 0 | 0 | 0 | 0 | 0 |
| jaecoo | 657 | 0 | 0 | 1 | 0 | 14 | 0 | 0 | 14 |
| **mg** | **1,171** | **3,360** | **0** | **45** | **32** | **857** | **0** | **63** | **251** |
| saic | 0 | 0 | 0 | 0 | 0 | 42 | 0 | 0 | 0 |
| **byd** | **554** | **1,654** | **3** | **95** | **31** | **899** | **0** | **29** | **6** |
| togg | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 21 |

Key baseline details:
- HKMC routines are almost entirely **legacy GDS (`gds4all`, 2004–2011)** plus WP34 named/high-value extracts; no modern 2014–2021 public `0x2E/0x31/0x2F` byte set was present.
- Chery `dids_pids` are engine/DCT/ABS/TPMS read DIDs from `igor-kim0/dash_t7` profiles (`chery_dash_t7_*`, `jaecoo_j5_ev`), **routines=0, proxi=0, topology=12**.
- MG `dids_pids` are dominated by OBDb/CSS UDS reads (ZS EV, HS, MG4/5), MG4 Torque CSV (492 rows), OVMS, and 32 name-only MG4 SIPS routines; topology 63 rows from caruspex/CSS/obd/wican.
- BYD `dids_pids` include OBDb Atto 3/Sealion 6 CSS UDS reads (238 requests), ERDesigns Delphi-OBD BYD catalog (724 DIDs, 17 routines incl. unverified vendor routines), BYD Seagull VDS procedures (14), and `byd-obdgauge-pids` private DIDs (`1FFC`, `0008`, `0009`); routines=31, topology=29.

### 1.2 Local assets recovered/reused (no new clone where already scanned)

- **`data/staged/wp33_remaining_gaps/toyota_hkmc/philipkocanda__canair/`** (canair local profile clone + WP33 JSON): previously only 4 profiles were summarized as PIDs/DTCs; this pass parsed **all `iocontrol:` and `routines:` sections** and enriched the **37 new Ioniq AE PIDs** from the source YAML (`43` per-ECU definition records). Counts: **107 `0x2F` IOControl entries** (BCM 31, IGPM 29, SKM 24, HVAC 14, PSM 8, VESS 1), **2 BCM routine entries** (`12A1` NRC 0x22, `DDDD` NRC 0x13), **226 new DTCs** (of 377 total Ioniq AE profile DTCs, 226 are absent from SQLite) and **37 unique PIDs absent** from SQLite. See `hkmc_local_canair_uds_assets.json`.
- **`data/staged/wp33_remaining_gaps/toyota_hkmc/philipkocanda__canair/profiles/hyundai-ioniq-ae-ev/ecus/*.yaml`** is rich in verified actuator controls (IGPM lights/horn/trunk/rear defog, BCM parking sensors/wipers/lights/puddle lights, PSM seat movements B401–B408, SKM ACC/IGN relays B108–B10B, VESS sound F011). All are `vehicle_verified:false` in OpenLaunch records; many are body actuators, not read-only.
- **`data/ev/ovms-vehicles` (MG EV component, MIT headers)**: parsed GWM auth flow, module IDs, F194 software-version sweep, supported models and service shell commands.
- **`data/ev/battery-emulator` (GPL-3.0, local clone `fa587267c16976ebf477fdbf35f504a378abf7c2`)**: parsed HKMC BMS `0x2F F031/F032` contactor sequence and E-GMP `11 03` soft reset; parsed BYD Atto 3 `31 01/02 20 08` routine, `2E 1FFC/1FFD` write, `27 01/02` seed-key algorithm, DTC/clear services and cell-balance DID range.
- **`data/global/wp25_deep_hunt/test3210-d__Chery-eq1-bms`**: BMS voltage frames `0x541–0x557` (4×16-bit mV/cell) and TPMS UDS `0x728→0x738` (`10 03`, `27 03/04` seed-key unknown, raw `2E 34 01 …` write example).
- **`data/global/wp25_deep_hunt/igor-kim0__dash_t7` (commit `0fffdeb…`, v1.8.9)**: checked; TPMS DIDs `223404–223407`, DCT oil/clutch `220A7D/220A7B/220A7C` are already in SQLite (no new DID gap there).
- **`data/global/css-vehicle-can-dbc-files/dist/cc-by-sa-4.0/uds/*`** and local OBDb: already ingested (Hyundai/Kia/MG/BYD UDS read sets); no duplicate ingest needed. `obdlens` public pages were checked and explicitly **do not publish request commands/formulas** (metadata only).
- New unrelated/no-data clones inspected: `open-ev-data/open-ev-data-dataset` (EV specs only), `openlinko`/`j5-ev-dashboard` (cloud telemetry, no CAN/UDS IDs), `BYDMate-CN` (cloud/head-unit automation), `gry-obd-pids` (Toyota GR Yaris), `cheeseprince/obd-gauge-cluster` (GM/Toyota profiles) — logged as non-diagnostic dead ends, not counted as findings.

---

## 2. Track A — Hyundai / Kia (2014–2021 non-SGW UDS)

### 2.1 Verified/recovered sources summary

| Data type | Source URL / local path | License | Verified schema & counts | Gap filled / note | Recommended path |
|---|---|---|---|---|---|
| **2016–2020 Ioniq AE EV CANair profile: PIDs, DTCs, IOControl, routines** | Local `data/staged/wp33_remaining_gaps/toyota_hkmc/philipkocanda__canair` + GitHub `philipkocanda/canair` (WP33 commit `60667d…`; docs raw fetched 2026-12-30) | MIT (code) / CC-BY-4.0 (profiles) | 37 unique PIDs absent (43 per-ECU YAML records), 226 new DTCs, 107 IOControl entries (BCM 31/IGPM 29/SKM 24/HVAC 14/PSM 8/VESS 1), 2 BCM routines | New read DIDs + DTCs + high-value `0x2F` actuator commands for **2017 Ioniq Electric (non-SGW)**; routines only NRC observations | `data/hyundai/canair_ioniq_ae/` or importer JSON; keep `vehicle_verified:false` |
| **HKMC ES95486 UDS spec findings** | raw `canair_HKMC_UDS_SPEC_FINDINGS.md` + `canair_hyundai-kia-uds-conventions.md` | spec summary (Hyundai/Kia ES95486; no redistribution license; local reference) | DID ranges, identification DIDs, `C0DE` EOL DID (refused NRC 0x31 by 23 ECUs), IOControl `F010–F0FF`, routine ranges `0200–DFFF` / `F000–FEFF`, known BCM RIDs `12A1`/`DDDD`, session/security rules | Explains why raw modern coding isn't public; gives exact DID/IOControl conventions and safe/unsafe service conditions | local ref JSON/notes only |
| **HYUNDAI GLOBAL coding settings** | `https://carcoding.app/en/supported-vehicles/platform/hyundai-global/{clu-cluster,bcm-tpms,tpms-separate}/` + model pages `tucson-tl`, `sportage-ql` | © 2026 BUBISOFT / CarCoding public pages (local reference only) | 56 Hyundai ECU addresses; 38/39 Hyundai + 27/27 Kia models have coding; **37 settings**: CLU 17 (`Dashboard variant coding (HEX)`, ECS, LDWS/LKAS, TPMS, MDPS, CUBIS, EPB, SCC, E-Call, EVP, TCU, 4WD, AFLS, PSB + 3 service interval fields), BCM TPMS 18 comfort options, TPMS separate 2 read-only (sensor IDs/wheel config) | Names/capabilities only; **no DID/byte values** published → cannot write verified coding bytes | `data/hyundai/carcoding_settings/` reference |
| **CarCoding Hyundai ECU map** | `https://carcoding.app/en/ecu/brand/hyundai/` | vendor public reference | 56 rows; **18 TX/RX pairs absent** from SQLite `ecu_topology`: SJB `771/779`, TCU/BlueLink `7C0/7C8`, Virtual Engine Sound `73E/746`, Haptic steering `757/75F`, Steering wheel/column `7A4/7AC`, EPS#2 `7A7/7AF`, Electric parking brake `7D5/7DD`, Suspension `7D3/7DB`, Surround monitor `793/79B`, Seatbelt reminder/Lighting `723/72B`, Driver seat switch `751/759`, Seat lumbar `752/75A`, Pre-safe seat belt `7C1/7C9`, Power trunk `777/77F`, HUD `776/77E`, AFS `760/768`, Active Hood `791/799`, Multi-function switch `7A6/7AE` | Topology enrichment; 38 pairs already existed in SQLite (e.g. `7E0/7E8`, `7D1/7D9`, `7C6/7CE`, `7A0/7A8`, `770/778`, `7B3/7BB`, `7D4/7DC`); treat as 2014–2021+ mixed | `data/hyundai/topology/` |
| **Car Scanner HKMC service functions** | `https://www.carscanner.info/hyundai-kia-service-functions/` | © Car Scanner public page | 5 brake-bleed model groups; 4-speed and 6-speed AT adaptation reset; ECU adaptation reset (Picanto TA); 4 service-interval settings | Proves non-token ELM327 service functions exist for Cerato YD, Sorento UM/XM, Optima JF/TF, Sportage QL/SL, Cee'd ED/JD, Soul PS/AM, etc.; **no raw bytes** | reference catalogue |
| **Zakwakian OBD2 Reader TSB DTCs** | `https://github.com/zakwakian/obd2-reader` commit `210eb14…` (`docs/CODE-SUPPORT.md`) | MIT | 51 TSB-sourced Hyundai/Kia DTC rows; **16 absent in SQLite any brand**: Hyundai `P193D`, `P193E`; Kia `P1A77`, `P1AA7`, `P1AA8`, `P1AA9`, `P1AAA`, `P1AAB`, `P1AAC`, `P1AAD`, `P1AAE`, `P1AAF`, `P1C2D`, `P1C2E`, `P1E0C`, `P1E13` | Official TSB descriptions/model ranges; overlaps WP34 TSB files but adds DTC rows | `data/hyundai/dtc/` and `data/kia/dtc/` JSON |
| **7DCT/SAS/EPB/SGW procedures** | Gears Magazine D7GF1/D7UF1, vxworks.ru 7DCT, diagwiki HiCOM EPB, hi30/kioptima SAS (search snippet) | public articles/vendor pages | 7DCT clutch learn conditions/steps (one attempt per ignition cycle, static+dynamic, 30 s off write); SAS calibration steps; HiCOM EPB pad-change mode; SGW cert authorization blocks post-2018 non-OEM special procedures | Procedure metadata only; no RID/DID bytes | `data/hyundai/procedures/` refs |
| **Local Battery-Emulator HKMC UDS** | `data/ev/battery-emulator` commit `fa587267…` | GPL-3.0 | Kia/Hyundai 64 kWh BMS `0x7E4→0x7EC`: `02 10 03` then `04 2F F0 32` / `04 2F F0 31` (negative/positive contactor off); E-GMP `0x11 03` soft reset | **CAN-FD path** in source (`setup_uds(..., true)`); safety-critical HV contactor control; reference only | `data/ev/` reference JSON |
| **Existing WP34 HKMC extracts** | `data/staged/wp34_hkmc_coding/extracted/` | local | 7,923 gds4all addfunction rows decoded; 6,643 unique routine signatures; 2,379 high-value routines; 17 EV6 ACU EOL codes; VIN/TPMS/7DCT TSB procedures | Not repeated here; still local coverage for legacy KWP/GDS (<=2011) + modern official TSB/EOL values | already staged; ingest with WP34 plan |

### 2.2 Exact HKMC `0x2F` / `0x31` / `0x2E` evidence recovered

- **`0x2F` IOControl (extended session, no security access per ES95486):**
  - IGPM (`0x770→0x778`) **29 entries**: `BC01` low beam (`2FBC0103`/`2FBC0100`), `BC02` high beam, `BC03` front fog, `BC04` tail/rear light, `BC05` interior tail lamp, `BC07` alarm horn, `BC08` rear fog, `BC09` trunk unlock, `BC0A` start inhibit relay, `BC0C` rear defogger, etc.
  - BCM (`0x7A0→0x7A8`) **31 entries**: `B003`, `B006` parking-sensor LED, `B008`/`B009` wiper slow/fast, `B019` room lamp, `B025` puddle lights, `B028`, etc. (some `verified:false`).
  - PSM (`0x7A3→0x7AB`) **8 verified seat movements**: `B401` forward, `B402` backward, `B403/B404` recline, `B405/B406` front height, `B407/B408` rear height, all `2FB4xx03` / `2FB4xx00`.
  - SKM (`0x7A5→0x7AD`) **24 entries**: `B108` ACC relay `2FB108030A0A05`, `B109` IGN1, `B10A` IGN2, `B10B` start output; plus `B101–B103` flagged ⚠ DO NOT TEST (likely ESCL/immobilizer — can corrupt state machine).
  - HVAC (`0x7B3→0x7BB`) **14 entries**: `F011–F018`, `F022–F027`; only `ReturnControlToECU (00)` confirmed for most; `F012` rejects 00, needs value bytes for 03.
  - VESS (`0x736→0x73E`) **1 entry**: `2FF011030001` plays pedestrian warning sound (~5 s); `2FF01100` off.
- **`0x31` Routines:**
  - Manufacturer range `0200–DFFF`; supplier range `F000–FEFF`.
  - BCM known IDs: **`12A1`** returned **NRC 0x22 conditionsNotCorrect** (sweep ran in SLEEP; repeat in ON/not READY), **`DDDD`** returned **NRC 0x13 incorrectMessageLengthOrInvalidFormat**.
  - ISO reflash routines `FF00` eraseMemory / `FF01` checkProgrammingDependencies; ES95486-02 adds `0200` check memory, `0210–0220` firmware bank/delta patch, `0300–0301` OTA readiness, `0400–0440` FOD, `04F0` gateway RXSWIN collection.
  - **No public successful 0x31 start/result payload (7DCT clutch learn, SAS calibration, EPB service, DPF/GPF regen) was found for 2014–2021 non-SGW HKMC.**
- **`0x2E` / coding DIDs:**
  - `C0DE` = EOL coding number (4 or 8 bytes) in ES95486; **refused NRC 0x31 by all 23 tested Ioniq ECUs in READY**; `F010–F0FF` IOControl; record DID families IGPM `BC01–BC08`, BCM `B001–B00F`, SKM `B002–B00B`, cluster `B001–B003`; support maps start with 4-byte bitmap.
  - Public **raw 0x2E variant coding payloads for 2014–2021 non-SGW HKMC remain absent**; community tools (CAN-Hacker CAN-Coder/L2, DAP4CS EOL decoder, KDS/GDS) publish model coverage/code examples only (already in WP34). This pass did not find new public bytes.
- **`0x2F` BMS contactor control (Kia/Hyundai 64 kWh EV, CAN-FD caveat):** `10 03` → `2F F0 32` → `10 03` → `2F F0 31` (per code comments negative/positive contactor OFF). **Safety-critical; not for read-only mode.**
- **Fault types / DTC:** ES95486 condition NRCs `0x81–0x93`; HK gateway own `0xF0–0xF5` incl. certificate/access denied; J2012 failure type bytes unchanged; `B1603` B-CAN bus-off, `B160F` IAU local-CAN bus-off; `19 0A` mandatory only rev 24 (2022).

**Honest gaps for A:** no public raw `0x2E` coding bytes, no successful `0x31` routine request/response for modern 7DCT/EPB/SAS/ADAS/BMS, and 2018+ SGW certificate gating blocks non-OEM special procedures (read data remains). `0x2F` list is real for 2016–2020 Ioniq AE EV only (plus the CAN-FD BMS contactor pair) — do not generalize actuator DIDs to all HKMC models without VIN/bench checks.

---

## 3. Track B — Chery Turkey Fleet (Tiggo 7 Pro, Tiggo 8 Pro, Omoda 5, Tiggo 4)

### 3.1 Verified/recovered sources summary

| Data type | Source URL / local path | License | Verified schema & counts | Gap filled / note | Recommended path |
|---|---|---|---|---|---|
| **CarCoding Chery ECU map** | `https://carcoding.app/en/ecu/brand/chery/` | © 2026 BUBISOFT public ref | **39 module definitions**, all 11-bit; **31 TX/RX pairs absent** from SQLite (DB had 12 rows, 11 distinct pairs: `7E0/7E8`, `700/710`, `7E1/7E9`, `703/713`, `720/730`, `7E5/7ED`, `7E3/7EB`, `706/716`, `728/738`, `740/750`, `74B/75B`) | Major topology fill. New 31 include Trans#1/AWD `702/712`, SRS `646/656`, BCM `640/650` & `745/765`, EPS `724/734`, EVCC `705/715`, wireless charger `783/793`, charger `7E6/7EE`, RADAR `763/773`, corner radars `7C3/7D3`, `7C4/7D4`, parking sensors `663/673`, rain/light `682/692`, seat heat `782/792`, `7C7/7D7`, `7C9/7D9`, `7A6/7B6`, ERA `768/788`, head unit `74A/75A`, rear gate `66C/67C`, liftgate `76C/77C`, AVM `666/676`, fuel pump `701/711`, EGS/CSA `72B/73B`, FCM `72E/73E`, ICM `747/757`, T-BOX `74C/75C`, BDM `760/770`, DMC-IHU `788/798`, CCP `789/799`, CIR `7AF/7BF` | `data/global/chery/topology/` |
| **Chery coding/DTD (CarCoding)** | `carcoding.app/en/supported-vehicles/chery/*`, `.../platform/chery-tiggo7plus/ecu-740/`, `.../fault-codes/make/chery/` | public vendor ref | Tiggo 7 Pro & Tiggo 8 Pro: 1 module (`ECU 740`) + **11 settings**: BCM 188-bit config, BCM 48-bit config, mirror auto-fold (48 Bit), mirror auto-fold (188 Bit), TPMS enable/disable via BCM, drive mode normal, auto lock doors (7 Pro / 8 Pro / Tiggo 4 Pro), remote window lift, QDLink/Android Auto; **5 CVT25 DTCs**: `P1752` invalid brake pedal signal, `P1753` invalid gas pedal, `P1757` invalid rear-left speed, `P1758` invalid rear-right speed, `P1759` invalid engine coolant | Omoda 5: **0 coding modules**; names/exact English DTC labels only; no byte values | `data/global/chery/coding/` |
| **BCM 188-bit/48-bit coding evidence** | Drive2 search-index snippets (`l/643096105822720604`, `l/678277729132484186`, `l/671996768958827302`, `l/713622355041060921`; direct fetch 403) + `jcartools.ru/CheryCoding` + XTOOL SP0024/27 | public forum/tool refs | `BCM 188-bit` = 188 hex chars (4 bits/char), no signature; `BDM/1424-bit` last 2 HEX = CRC-8/SAE-J1850; community edits (unverified): char 6 TPMS `3=on/2=off`; char 50 DVR `B=on/9=off`, address `config2_byte4_bit3`; char 19 3rd workspace `8=on/1=off`; char 69 rear collision/door warning `0→1`; char 77 Android Auto; address `config2_byte3_bit1` LKA; two sample 188-char code strings; `config.speaker/plg/fcm/aqm/speedAutoLock/mirrorAutoFold/avmType/grmSwitch/steeringWheel/ihu/antenna/eipm/steeringMode` bit snippet | **Community/search-index only; not bench-verified; CarScanner read worked on Tiggo 4 Pro but write failed (2024) and was removed; CarCoding/Thinkdiag has access code** | `data/global/chery/coding/` reference with `confidence:forum_reported` |
| **Tiggo 7 Pro CAN System manual (30p)** | `https://digitalkhodro.com/manuals/JvrmK_TIGGO7PRO-CAN/view` (saved PDF; Chery service manual section 41) | © Chery Automobile Co. public mirror; local reference | **500 kbit/s**; DLC pins **6/14**; CGW `I-058` 20-pin map (1/11 Body, 2/12 Power, 3/13 Chassis, 5/15 Info, 6/16 Diagnosis, 17 LIN, 18 KL15, 19 KL30, 20 GND); **Body-CAN** 12 modules, **Power-CAN** 8 modules incl. ECU-2 `E4T15C`, ECU-K `F4J16`, TCU-7DCT `Q-524`, TCU-CVT25 `Q-005`, EPB `Q-015/Q-514`, EGS `I-041`, Airbag `I-066`; **Chassis-CAN** 9 modules incl. EPS `G-005`, Angle Sensor `Q-006/Q-504`, front radar `G-050`, LDW `G-051`, BSD `G-084`; **Info-CAN** 4; terminations 120 Ω/60 Ω | Exact module connector pins and bus membership; no UDS diagnostic IDs in this manual | `data/global/chery/chery_tiggo7pro_can.json` |
| **XTOOL Chery V9.80 function list** | `https://www.xtooltech.com/official/pack_pdf/PS_QIRUI/PS_QIRUI_V9_80_EN.pdf` (33p) | © XTOOL public PDF | **1,870 SP service functions** (`SP0000`–`SP1869`, sequential); includes BCM 48/188-bit config write, CVT25 SBW self-learning, ABS/ESP bleed/yaw calibration/EPB maintenance/caliper clamp-release, TPMS self-learn, EPS config/position sensor calibration, ICM maintenance reset, etc. | Special-function names/coverage only, no hex RIDs; older 2022 list | `data/global/chery/xtool_functions.json` |
| **FCAR Chery v11.71 diagnostic list** | `http://oss-public.fcar.com/public/car-file/a7/cf/cardb/china/chery/v11.71/esfunc.pdf` (72p) | © FCAR public PDF | Heuristic parser: **1,772 menu/checkmark rows**; includes OMODA (EMS 1.5T/1.6T, CVT18/25, 7DCT300, ABS/ESP/ONEBOX, TPMS, BCM, DMC service reset), Tiggo 7/7 PLUS/8/8 PLUS/8 PRO/8 Pro New Energy/All new Tiggo 8, service remarks (VVT self-learning, DCT config, ABS bleed/calibration, EPB service, SAS, maintenance reset) | Function-name/coverage only; **no UDS hex**; heuristic row count/attribution may include wrapped continuations; **no separate Tiggo 4 table found**; Omoda 5 has no coding data | `data/global/chery/fcar_functions.json` |
| **Chery eQ1 local BMS/TPMS UDS** | `data/global/wp25_deep_hunt/test3210-d__Chery-eq1-bms` (local clone `fad23f17…`) | unlicensed-public-github | BMS diagnostics `0x706–0x716` (text); voltage frames **`0x541–0x557`** (23 IDs, 4×uint16 BE mV/cell); TPMS `0x728→0x738`: `10 03`, `27 03` seed `84 87`, `27 04` key `EB 50` (algorithm unknown), raw `2E 34 01 …` sensor write; sketch also uses `0x318/0x46C/0x469` | Small EV, not Tiggo/Omoda; TPMS write security-gated (unknown seed-key) | `data/global/chery/eq1/` |
| **exo-elec/opendbc Chery/BYD/MG CAN** | `https://github.com/exo-elec/opendbc` commit `832099e0…` | MIT base (MG port dragonpilot restriction noted) | Chery DBC `chery_general_pt.dbc` **34 msgs/124 signals**; fingerprints for Jaecoo J7 PHEV, Omoda 5, Jaecoo 6T (Tiggo 8 Pro forced only, no capture); BYD DBCs 40/204, 18/147, 10/140, 18/82; MG `mg.dbc` 20/168 | CAN application frames/fingerprints, not UDS; adds Omoda 5/Jaecoo CAN coverage | `data/global/chery/can_dbc/` |
| **Other coverage/negative** | `vxworks`/WP33/33; Chery-club.ru old; `nexpeak CHERY_EN_V18.10` (2020 4p); `chery-tiggo-7pro.pdf` (15p TOC excerpt); fmsvega Omoda CAN manual (4p aftermarket sensor IDs); OBD Lens (commands not published) | mixed | see dead ends | no new UDS bytes | local refs |

### 3.2 Correction to brief hypotheses (honest)
- The public docs found **do not name `7DCT380`, `Bosch MED17`, or `Bosch ESP9`** for the Turkey fleet. What is actually visible:
  - `ECU-2 (E4T15C)` 1.5T and `ECU-K (F4J16)` 1.6T on Power-CAN (manual); FCAR labels EMS China VI 1.5T / 1.6T / 2.0T; 1.6T pairs with **7DCT300** in FCAR; 1.5T pairs with **CVT25/CVT18**; ABS units are described as **ABS/ESP/ONEBOX** and "Bosch ABS/ESP" vs "Continental ESP", not specifically ESP9.
  - Tiggo 7 Pro manual lists `TCU-7DCT Q-524` and `TCU-CVT25 Q-005` (both on Power-CAN), without naming 7DCT380.
  - Treat 7DCT380/MED17/ESP9 as **unverified hypotheses**, not facts, until a vehicle/ECU label/ODX confirms them.
- Omoda 5 (ICE) has **0 CarCoding coding modules**; only Tiggo 7 Pro/8 Pro have 11 BCM settings in CarCoding. Omoda 5 EV/Omoda E5 codes exist in Jaecoo J5 EV local profile (already in SQLite).
- Tiggo 4 had a 2024 community report of CarScanner BCM 188-bit read working / write failing; no separate public Tiggo 4 ECU map/routine hex was found.

**Honest gaps for B:** still **0 public raw `0x31` routine IDs, 0 public `0x2E` write payloads, 0 verified full BCM 188-bit bit map**. CarCoding/app settings names, XTOOL/FCAR function names, and Drive2 community char edits are unlocked reference evidence only; BCM 188-bit data should not be ingested as verified `proxi_coding` bytes until independently decoded/bench-tested.

---

## 4. Track C — MG (ZS, HS, MG4) & BYD (Atto 3, Seal U, Dolphin, Han)

### 4.1 Verified/recovered sources summary

| Data type | Source URL / local path | License | Verified schema & counts | Gap filled / note | Recommended path |
|---|---|---|---|---|---|
| **MG CarCoding ECU map** | `https://carcoding.app/en/ecu/brand/mg/` | public vendor ref | **27 module definitions**, all 11-bit; **6 TX/RX pairs absent** from SQLite: gear selector `771/779`, SRS `730/738`, ESCL `742/74A`, inverter `782/78A`, rear cross traffic `732/73A`, Powertrain/OBD `7E7/7EF` (21 pairs already in DB) | Complements 21-row caruspex MG map already in DB | `data/rising/mg_topology/` |
| **BYD CarCoding ECU map** | `https://carcoding.app/en/ecu/brand/byd/` | public vendor ref | **80 module definitions**, all 11-bit; **65 TX/RX pairs absent** from SQLite (e.g. SRS `7F1/7F9`, BPCM `700/708`, IPA `701/709`, EPB `710/718`, TCM `7E1/7E9`, rear MCU `785/78D`, gear position actuator `787/78F`, gateway `792/79A`, AC compressor `7BB/7C3`, plus many `70x/71x/72x/73x/74x/75x/76x/77x/79x/7Ax/7Bx/7Cx/7Dx` aux nodes; existing 15 pairs include IPB `782/78A`, EPS `783/78B`, MPC `704/70C`, FMRR `7F2/7FA`, CDU `797/79F`, VCU `743/74B`, `7E0/7E8`, `7E2/7EA`, `7E3/7EB`, `7E7/7EF`) | Major BYD topology expansion; includes auxiliary body/lighting/door ECUs | `data/rising/byd_topology/` |
| **MG EV OVMS GWM auth + module map** | Local `data/ev/ovms-vehicles/.../vehicle_mgev` + `docs/index.rst` (MIT headers; upstream OVMS cited commits in caruspex) | MIT | GWM 0x710/0x718 auth (`10 03`, `27 41` seed1, `27 42` key1, `27 01` seed2, `27 02` key2, `31 01 AA FF 00`, `31 03 AA FF`); module IDs 22 ECUs; F194 software version query; supported models ZS EV 2019-2021 (UK/EU no GWM auth, TH/AU yes), ZS EV 2022-, MG5 EV 2020-2023, MG4 2023-; shell commands `softver`, `drl`, `auth`, `polls` | Explains MG gateway auth gate (seed/key, not online token); GWM auth routine ID `AAFF`; alarm caveat polling BCM on ZS EV | `data/ev/` reference JSON; ingest routine ref metadata only |
| **MG coding/support** | `carcoding.app/en/supported-vehicles/mg/...` | public vendor ref | 7 MG models, 3 with coding; **1 read-only setting** "Daytime running lights (DRL)" on MG4 EV / MG5 EV / ZS EV; other 4 models no coding data; 0 manufacturer fault codes | Names-only; no bytes | `data/rising/mg_coding_ref.json` |
| **BYD Atto 3 Battery-Emulator UDS** | Local `data/ev/battery-emulator/.../BYD-ATTO-3-BATTERY.*` commit `fa587267…` | GPL-3.0 | **`31 01/02 20 08`** isolation-monitor disable/enable; **`2E 1FFC`** target SOC/Ah calibration (example `07 2E 1F FC 10 27 98 3A`; DM packs `1FFD`), requires `10 03 + 27 01/02`; public seed-key `byd_generate_key(seed,keyK)` with keyK `0x63`/`0xBD`; **`19 02 09`** DTC read / **`14 FF FF FF`** clear; cell balance DID range **`0x0040–0x00BD`** (base `0x003F`), polled DIDs `0004–0012`, `002A–0032`, `1FFC`, `0005/08/09/0A/0E` | Real non-token-after-seed-key routines for Atto 3/Seal/Dolphin family; safety/security-gated (do not run in read-only real mode) | `data/ev/battery-emulator` ref JSON |
| **Denza-Lab Z9GT (BYD Denza) 68-ECU catalog** | `https://github.com/xor777/denza-lab` commit `db555b03…` | MIT | **68 ECU records** (groups, abbreviation, RU name, TX hex/reply +8, supplier, F194 snapshot code, identity basis, DTC format, child IDs, own DIDs `F294`/`F295` at `0x5E7`); read-only whitelist: 0x22 only `F190/F193/F194/F195/F18A/F197/F294/F295` + child DIDs, 0x19 DTC; blocks 0x2E/0x2F/0x31/0x27/0x28; identification DIDs and 0x5E7 own DIDs documented | Scope **Denza Z9GT PHEV 2024**, not Atto 3/Seal/Dolphin; valuable BYD-family ECU/IDD conventions | `data/byd/denza_z9gt/` |
| **Denza Z9GT public DTC TOC** | `denza-lab/research/vehicle-diagnostics/oem-dtc-public-index-20261020.json` + `-ru` (source `dongcheyun.com/p/23710`) | MIT repo; public third-party TOC headings (not OEM manual body; source marks `eligibleForProductDictionary:false`) | **829 code+heading rows** across `engine_ecm`, `battery_management`, `front_drive`, `generator`, `rear_left`, `rear_right`; Chinese headings + machine RU translations | Public heading candidates only; not Atto 3/Seal codes; unverified OEM applicability | `data/byd/denza_z9gt/` reference (do not flood brand `byd` DTCs without scope) |
| **BYD/MG CarCoding support** | `carcoding.app/en/supported-vehicles/byd/` | public vendor ref | BYD 4 models (Atto 3/Yuan Plus, Dolphin, Han EV, Seal): **0 coding modules, 0 manufacturer fault codes** | negative evidence | JSON |
| **exo-elec opendbc BYD/MG DBCs** | `exo-elec/opendbc` commit `832099e0…` | MIT base (MG dragonpilot restriction noted) | BYD `byd_general_pt.dbc` 40 msgs/204 signals; `byd_han_dmev_2020.dbc` 18/147; `byd_radar_fd.dbc` 10/140; `byd_radar_seal6_fd.dbc` 18/82; MG `mg.dbc` 20 msgs/168 signals; models ATTO3/M6/SEAL/SEALION7/SEAL6/SHARK/SONG_PLUS_DMI_21 (BYD), MG_ZS forced only | Complements local DBCs; Omoda/Jaecoo/BYD/MG CAN fingerprints | `data/ev/`/`data/rising/` CAN refs |
| **Other negative/coverage** | MG ZS service manual (35p maintenance only), BYD seal/Dolphin manuals paid/empty (WP33), BYD/Dolphin local `data/ev/byd-dolphin-hacking` (already scanned) | mixed | no new UDS hex beyond above | see dead ends | refs |

**Honest gaps for C:** no public MG 0x31 service routines beyond GWM auth routine `AAFF`; no public MG 0x2E coding bytes; BYD routine `2008` / `2E 1FFC` are public simulator-derived (GPL) but require `0x27` seed-key and are safety-critical; BYD Seal/U/Han specifically still lack public DID/DTC manuals; Denza Z9GT catalog is adjacent BYD-family data, not Atto 3/Seal/Dolphin. MG/BYD local CSS OBDb UDS read tables were already ingested; no duplicate re-ingest needed for those.

---

## 5. Multi-Language / Channel Sweep Summary

- **Languages used in searches:** EN, RU, ZH, KO, TR, DE/PL (via search snippets); sources included GitHub/GitLab/Codeberg/Gists/Gitee, public OEM manuals/TSBs (NHTSA, Chery, MG), OEM mirror portals, vendor function-list PDFs (FCAR, XTOOL, Nexpeak, Car Scanner), public web reference apps (CarCoding, OBD Lens), public forums (Drive2 via search index only; vxworks; Gears Magazine; diagwiki; hi30), archives/paid listings (recorded dead ends).
- **Queries included:** `Hyundai Kia UDS 0x22 0x2E 0x31 variant coding BCM cluster 2015-2018`, `7DCT D7UF1 clutch learning 0x31`, Korean `현대 기아 UDS DID 0x22 0x2E 코딩 0x31`, `"C0DE" Hyundai Kia UDS DID EOL coding`, `"12A1" OR "DDDD" Hyundai Kia BCM routine`, `"F011" Hyundai HVAC IOControl 0x2F`, `Chery Tiggo 7 Pro/8 Pro/Omoda 5 PID CSV Torque CarScanner`, `奇瑞 瑞虎 8 Pro 诊断 UDS DID 22 2E`, `Chery Tiggo 8 Pro oil reset EPB SAS UDS routine 0x31`, `Chery BCM 188 bit 48 bit coding layout`, `Chery CVT25 7DCT380 adaptation`, `BYD Atto 3 Seal Dolphin Han UDS DID 0x22`, `BYD 2008 routine 1FFC calibration SOC`, `MG ZS EV HS MG4 UDS DID service routine 0x31`, `SAIC MG GWM AA FF seed key 0x27`.
- **Artifacts / ledger:** `extracted/web_findings_and_dead_ends.json` lists fetched NEW_URLs, checked-not-fetched URLs, SKIP list and 25 dead-end entries. `manifest.json` has all 38 downloaded files with SHA-256/source, 9 repos with commits/license/notes, and 26 extracted JSONs with SHA-256/schema.

---

## 6. Dead-End Ledger (2026-12-30 / 31)

| Target / OEM | URL / Source | Channel | Status / Reason | Date |
|---|---|---|---|---|
| Chery ECU map (Kia) | `https://carcoding.app/en/ecu/brand/kia/` | CarCoding | HTTP 404 (with and without trailing slash) | 2026-12-30 |
| Chery CVT25 manual page | `https://digitalkhodro.net/manuals/vZ94g_TIGGO7PRO-CVT25/view` | digitalkhodro | HTTP 404; CVT25 self-learning steps only from search-index snippet | 2026-12-30 |
| Chery BCM coding threads | `drive2.ru/l/643096105822720604`, `l/678277729132484186`, `l/671996768958827302/`, `l/713622355041060921` | Drive2 | HTTP 403 direct fetch (not bypassed); search-index snippets used (forum_reported) | 2026-12-30 |
| CarCoding direct curl | `https://carcoding.app/...` | Website | Cloudflare challenge served to curl (saved HTML in `downloads/dead_ends/`); public pages accessed via webfetch/render only; no bypass | 2026-12-30 |
| OBD Lens PID request tables | `obdlens.com/vehicles/profiles/...`, `/pids/enhanced/...` | OBD Lens | Explicitly states request commands/decoding formulas are not published; metadata only (no DID/PID extraction) | 2026-12-30 |
| HKMC variant coding library | `ghanidiag.com/product/kia-hyundai-variant-coding-library-oem-module-adas-guide` | Paid product | Paid PDF library listing (filenames reveal TSBs: Sorento UMa LDWS/AEB/MFC, Soul PS FCW, Niro DE IBAU, Soul SK3 BCW, K900/KH head unit, BD Forte, CK Stinger, DE Niro EV/PHEV, YP Sedona); not purchased/fetched | 2026-12-30 |
| Chery T1E full manual | `en.chery-club.eu/manual_download.php?id=254` | Chery-club.eu | Carried from WP33: 2,846p T1E manual is login/VIP-gated (403); not bypassed | 2026-12-30 |
| HKMC forums | `mhhauto.com/Thread-kia-siltos-BCM-variant-coding`, `mhhauto.com/Thread-HYUNDAI-AND-KIA-diesel-injector-coding`, `cartechnology.co.uk/showthread.php?tid=110635`, `hyundai-forums.com/threads/variant-code.617034/` | Forums | Carried from WP34: Cloudflare / anti-bot proof-of-work; not bypassed | 2026-12-30 |
| HKMC MDPS SAS page | `hi30.net/hyundai_i_30_mdps_motor-677.html` | Manual site | Fetched page is generic manual landing; SAS steps only in search-index snippet; no hex bytes | 2026-12-30 |
| MG ZS service manual | `cdn.mgmotor.eu/manuals/2.-ZS_Service-Manual_ENG.pdf` | OEM public PDF | Fetched 35p maintenance schedule only; no DTC/UDS/topology tables | 2026-12-30 |
| Chery old function list | `nexpeaktech.com/upload/CHERY_EN_V18.10.pdf` | Vendor PDF | Fetched 4p old 2020 Chery list; lacks Tiggo 7 Pro/8 Pro/Omoda 5; low value vs FCAR v11.71 | 2026-12-30 |
| Tiggo 7 Pro RU manual | `xn--h1afceeb4a.xn--j1amh/wp-content/uploads/2023/07/chery-tiggo-7pro.pdf` | Public mirror PDF | Fetched 15p only (TOC/excerpt), not full manual; no DTC/CAN tables | 2026-12-30 |
| Chery Omoda CAN manual | `sftp.fmsvega.com/.../Chery_Omoda_2022-_CAN-manual_v1.0.pdf` | Aftermarket vendor | Fetched 4p; sensor IDs `2800–2976`, CAN1/CAN2 500 kbit/s only; no arbitration IDs/UDS | 2026-12-30 |
| Chery/BYD/MG unrelated repos | `github.com/open-ev-data/open-ev-data-dataset`, `GodrezJr2/openlinko`, `GodrezJr2/j5-ev-dashboard`, `serein-morii/BYDMate-CN`, `2m/gry-obd-pids`, `cheeseprince/obd-gauge-cluster` | GitHub | Cloned/inspected; no target diagnostic CAN/UDS DID/DTC data | 2026-12-30 |
| BYD make-wide OBDb dashboard | `cargeek.org/vehicles/byd/pids` | Web | Fetched; OBDb make-wide PID page duplicates local OBDb BYD set; no new DIDs | 2026-12-30 |
| Previously scanned / SKIP | `miskibin/obd2-dashboard`, `cxalem/scainner`, `dalathegreat/Battery-Emulator`, `loryanstrant/BYD-PID-list`, `typhoniks/uds-obd2-reference`, `gist MaxwellDPS/57c2ac...`, `carscanner.info/custompids`, `wheregoes/byd-dolphin-hacking` | Various | `url_ledger.py check` returned SKIP (already scanned; no re-fetch); local clones reused where applicable | 2026-12-30 |
| WP33/WP34 dead ends not re-searched | BYD Seal wiki.defective.tech empty shell, bydrepairmanual/paid portals, Chery-club.eu 403, manual shops, `support-kia.gitauto.com` 404 articles, `support-kia`/KDS codes confidential, `device.report` 403, Drive2 403 etc. | Carried forward | Already recorded in `docs/WP33_HUNT_CHERY_MG_BYD_TOGG.md` and `docs/WP34_HUNT_HYUNDAI_KIA_CODING.md`; not re-fetched per URL ledger | 2026-12-30 |

---

## 7. Honest Limits & Verification Status

1. **`vehicle_verified: false` everywhere.** All data is public/local-reference extraction; no bench/vehicle validation was possible in this research-only pass. Software parsing proves schema/framing only.
2. **No fabricated bytes / no security bypass.**
   - HKMC `C0DE` was refused by the test car (NRC 0x31); no working 2014–2021 `0x2E` payloads found.
   - Chery BCM 188-bit character/bit edits are **community/search-index** evidence; CarScanner write failed on Tiggo 4 Pro in 2024 and was removed. Do not treat as verified `proxi_coding`.
   - MG GWM auth and BYD Atto seed-key algorithms are public in MIT/GPL code, but they are **security access** flows; OpenLaunch `--mode real` read-only safety gates must not be weakened, and no routine/write should run without explicit future policy.
   - BYD `31 01/02 20 08` + `2E 1FFC/1FFD` and HKMC BMS `2F F031/F032` are safety-critical HV/contactor/calibration operations. Record as metadata only.
3. **Canair profile data scope:** Ioniq AE EV is a 2017 28 kWh car (non-SGW); 37 PIDs/226 DTCs/107 IOControls are profile-derived, some marked `verified:false` by canair itself, and several IOControl commands have unknown effects (explicitly flagged by source). Do not assume all 2014–2021 HKMC models share them.
4. **FCAR/XTOOL parse quality:** XTOOL table parse is clean SP0000–SP1869; FCAR v11.71 row/target counts are heuristic (`1,772` rows captured; wrapped continuations may inflate some model counts; models `All new Tiggo 8` etc.). Treat FCAR JSON as coverage/function-name evidence, re-parse/verify before import. No hex RIDs either file.
5. **CarCoding pages:** direct curl was Cloudflare-challenged; public pages were read through webfetch/search-index only, no bypass. Pages publish setting/ECU names only, not byte values; the 56/39/27/80-row maps are vendor scan-map metadata (`imported_unverified`).
6. **Denza Z9GT public DTC index:** 829 public third-party TOC headings (Chinese + machine Russian) with source status `unqualified_public_heading_candidates` and `eligibleForProductDictionary:false`; not OEM manual definitions and not applicable to Atto 3/Seal/Dolphin without verification.
7. **No local SQLite/URL ledger sync:** because this pass is research-only, `web_url_ledger` is not updated and no data was ingested. Parent agent must run `tools/url_ledger.py sync --strict` after reviewing, and re-run strict data gates before any push.

---

## 8. Recommended Integration Steps (for implementation agent, not done here)

1. **Record new URLs:** review `extracted/web_findings_and_dead_ends.json`, then run `python3 tools/url_ledger.py sync --strict`; add `DOWNLOADED_TOOL_OR_REF` entries in `tools/url_ledger_tool_refs.json` for cloned repos with 0 SQLite rows (`exo-elec/opendbc`, `denza-lab`, `zakwakian/obd2-reader`, etc.).
2. **Highest-priority ingest (new real rows):**
   - HKMC: `hkmc_local_canair_uds_assets.json` (37 PIDs, 226 DTCs, 107 IOControl metadata, 2 routine probes), `hkmc_carcoding_ecu_map.json` new pairs (18), `hkmc_zakwakian_dtc_tsb_additions.json` new 16 DTCs; keep source/license/confidence/`vehicle_verified:false`.
   - Chery: `chery_carcoding_ecu_map.json` new pairs (31) and `chery_tiggo7pro_can_topology.json` (manual bus/pin metadata); XTOOL/FCAR function names as reference/routine-name metadata only (`hex_available:false`). Keep BCM 188-bit evidence as `forum_reported` reference, **not** as verified coding bytes.
   - MG/BYD: `mg_carcoding_ecu_map.json` (+6), `byd_carcoding_ecu_map.json` (+65), `mg_ovms_gwm_auth_and_service.json` auth/routine metadata, `byd_local_battery_emulator_uds.json` routine/calibration metadata (safety/security gated), `denza_lab_z9gt_ecu_catalog.json` scoped Denza; do not bulk-load Denza public DTC TOC into `byd` dtcs without scope/quarantine flag.
3. **Safety review before any write/routine support:** keep these out of default real read-only mode: HKMC IOControl actuators (BCM/IGPM/SKM/PSM/HVAC/VESS), HKMC BMS `2F F031/F032`, BYD `31 20 08` / `2E 1FFC/1FFD`, MG GWM auth `31 AAFF`, all 0x27 flows. Any future write feature needs explicit session/security/backup policy per AGENTS.md §2.
4. **Post-import checks:** `python3 -B tools/sync_data.py --strict` (`unaccounted_data_files=0`), `url_ledger.py sync --strict`, `verify_16gb_deterministic.py` (`banned_quarantine_reasons=0`), `test_unified_sqlite.py`, `cargo test --workspace --offline --locked`, `cargo clippy --workspace --all-targets --offline --locked -- -D warnings`. Ensure staging stays gitignored (`data/`).
5. **Bench validation targets when hardware exists:** 2017 Ioniq AE EV (verify canair IOControl/PIDs/DTCs, check BCM routine `12A1` in ON without READY); Chery Tiggo 7 Pro/8 Pro (read BCM 188-bit via ELM327/CarCoding, verify ECU map addresses, test safe read-only DIDs); MG ZS EV TH/AU or MG4 (GWM auth + F194 sweep); BYD Atto 3 (read-only `22 1FFC`/`22 0040` etc, no routine).

---

## Appendix — Staging Artifacts

- **Staging root:** `data/staged/wp35_hkmc_cn/` (gitignored)
  - `downloads/`: 38 files (PDFs/HTML/MD/JSON) + `dead_ends/`; per-file SHA-256/source in `manifest.json`.
  - `repos/`: 9 clones/inspected checkouts (`exo-elec-opendbc`, `denza-lab`, `zakwakian-obd2-reader`, `cheeseprince-obd-gauge-cluster`, `open-ev-data-dataset`, `openlinko`, `j5-ev-dashboard`, `bydmate-cn`, `gry-obd-pids`).
  - `extracted/` (26 JSONs): `baseline_sqlite_counts.json`, `hkmc_local_canair_uds_assets.json`, `hkmc_carcoding_ecu_map.json`, `hkmc_carcoding_coding_settings.json`, `hkmc_carscanner_service_functions.json`, `hkmc_zakwakian_dtc_tsb_additions.json`, `hkmc_procedures_and_service_routine_refs.json`, `hkmc_local_battery_emulator_bms_uds.json`, `chery_carcoding_ecu_map.json`, `chery_carcoding_coding_and_dtc.json`, `chery_bcm_188bit_coding_evidence.json`, `chery_tiggo7pro_can_topology.json`, `chery_xtool_v9_80_functions.json`, `chery_fcar_v11_71_functions.json`, `chery_eq1_bms_tpms_uds.json`, `exo_elec_opendbc_chery_byd_mg_can.json`, `mg_carcoding_ecu_map.json`, `byd_carcoding_ecu_map.json`, `mg_ovms_gwm_auth_and_service.json`, `byd_local_battery_emulator_uds.json`, `mg_byd_carcoding_supported_and_settings.json`, `mg_byd_source_notes_and_dead_ends.json`, `denza_lab_z9gt_ecu_catalog.json`, `denza_lab_z9gt_public_dtc_index.json`, `web_findings_and_dead_ends.json`, `extraction_summary.json`.
  - `extract_wp35.py`: reproducible stdlib-only extractor (read-only SQLite; writes only staging JSONs).
  - `manifest.json`: per-file provenance/hashes/repo commits + extracted JSON schemas.
