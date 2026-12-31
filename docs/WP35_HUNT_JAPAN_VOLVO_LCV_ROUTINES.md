# WP35 Deep Hunt — Suzuki, Mazda, Subaru, Volvo, Iveco Daily, Isuzu D-Max/N-Series + Mitsubishi/Honda/Toyota Local Routine Check

- **Date:** 2026-12-31
- **Mode:** research-only, read-only SQLite, no `.rs` edits, no SQLite writes, no git commit/push
- **Output root:** `data/staged/wp35_jp_lcv/` (gitignored)
- **Machine-readable output:** `data/staged/wp35_jp_lcv/extracted/*.json` + `manifest.json`
- **Verification policy:** every new record carries `source`, `license`, `confidence`, `vehicle_verified: false`. **Zero** records are marked `vehicle_verified: true`; all imported/captured data still require own hardware/bench confirmation under OpenLaunch safety tiers.

---

## 1. Executive Summary

| Brand | What was found / added | Raw UDS/KWP write IDs found? | Main remaining gap |
|---|---|---|---|
| **Suzuki** | Local proprietary catalog parsed: **631 active tests, 570 utilities, 4,053 identity variants, 1,633 models**, 4 topology profiles (13-module CAN, 9-module K-Line, Grand Vitara JB419D F9Q, auto). Captured JB74 BigJimny module map + **76** captured service-0x30 command rows; G-Scan 2026.11 support list (91 matched items); JDMFSM Vitara LY DPF/oil-life/after-sales regen pages; EDC16C39 (Grand Vitara 1.9 DDiS F9Q) and EDC17C49 (SX4 S-Cross 1.6 DDiS D16AA) ECU models. | **Local OEM catalog contains candidate payloads** for KWP `21/30/3B/A5` and UDS `31/2E`, e.g. DPF regen `310D00`, oil reset `3B6A`/`30740802020000`, DPF init `30740840400000`, EPB `31011001`, ABS bleed `31011135/4C`, SAS/G cal `30160000`/`301C0000`, CVT init/bleed, injector cal `21DAFF`/`3BDA01..04`; not live-captured/verified. | Verify which variant/ECU answers each candidate payload; local catalog is proprietary and encrypted-source-derived; no standalone public `ngds2.db`/SZ Viewer DB. |
| **Mazda** | CSS UDS files for **20 models / 2,932 requests** (services `0x21`+`0x22` only; 488 oil/DPF/regen/brake-relevant); Mazda DPF logger 14 PIDs; 51+51 community PIDs; G-Scan 2022.02 support list (133 items); 8 service-manual pages; CarCoding 35 modules; M-MDS/IDS/MDARS menu mapping; oil data reset, DPF data reset, compulsory regen (normal ~34 min / long ~60 min, ECT ≥70 °C, M-MDS or test terminal), EPB maintenance TSB (IG-SW 3× only), MZR-CD pedal/test-pin procedures (2× DPF reset, 5× oil reset, injector learn). | **No public raw `0x31`/`0x2E` Mazda PCM RIDs found.** `revscope` audit corroborates public absence. Procedures are named/scan-tool/test-pin level. | Capture actual SIMK/MMDS `0x31` RIDs + `0x2E` oil/DPF/injector write payloads; verify EPB maintenance mode on applicable model. |
| **Subaru** | FreeSSM SSM2 definitions parsed: **222 MB, 172 switches, 79 Subaru DTCs, 539 OBD DTCs, 32 clear-memory entries, 21 actuator tests, 21 adjustments** (84 relevant MB, 155 relevant DTC); SSM1 XML audit (Engine 272 MB/218 SW/336 DC/3 clear; ABS 12/16/1; Cruise 5/16/49; AirConditioning malformed at line 289). Exact SSM2 Euro4 diesel oil-dilution reset frames from raig0 + RomRaider thread; SSM-over-CAN (`0x7E0/0x7E8`, ISO-TP, init `0xBF`, batch read `0xA8`) from MIT `Loren-Brown/autopi`; NHTSA CVT learning TSB procedure; CarCoding 29 modules. | Exact SSM2 raw-memory oil-dilution sequence found (`A8`/`B8` address `0x00027D`, values `0x40` then `0x00`). CVT learning is SSM4 Work Support procedure, not raw UDS. No public `0x31` raw RIDs for CVT/DPF reset. | Confirm SSM2 address `0x00027D` on target diesel ECU/ROM; capture SSM4 CVT clear/compulsory learning bytes if needed; verify terminal/connector wiring for SSM2. |
| **Volvo** | P1 VolvoDiagToolkit: 14 YAML files, 154 ECM DTCs, **95** DPF/oil/adaptation/brake-related parameters; 0x00A7 DPF temp sample `CE11E600A70E9300` → 99.96 °C; 0x00AE DPF pressure; 0x00B7 autostop-block regen flag; adaptation IDs `0x0012`–`0x001A`, `0x0030`; soot load/distance-since-regen explicitly absent on EDC16C31/DV6b; P1 D2 protocol services; write services `0xA3` start regen, `0x81` counter reset, `0xA4` drying. P3/SPA CSS: **11 models / 1,756 requests** (514 relevant); BMS/CEM `4027/4028/4029/402A/4090/417E/...`; PBM DID `2B24` normal 0/maintenance 32; ECM DPF `D9F2/D9F3/D9F9/DAC8`; 24 P3 PID-sheet rows; OpenVIDA 24 module IDs + 6 VIDA script IDs; EPB TSB TJ 27500 + tool 9513014; SRI manual pages; CarCoding 101 modules. Exact BMS reset frame captured (`726: 05 31 01 40 26 1E 00 00` → `72E: 05 71 01 40 26 10 00 00`). | **One exact public UDS `0x31` frame:** CEM BMS reset RID `0x4026 1E` (start `31 01 40 26 1E`) from qqmlab XC60/P3 capture. P1 uses proprietary service bytes (`0xA3/0x81/0xA4`). No public P3 `0x31` RID for PBM service mode, SRI reset, or DPF regen. | Capture P3 PBM service-mode routine ID and SRI reset; verify BMS reset frame on own P3; P1 proprietary protocol raw capture / read-only support; P3/SPA module addressing is 29-bit for many ECUs. |
| **Iveco Daily** | Daily 2019+ UDS topology + **40 read-only DIDs** from WiCAN issue #1131 (one 2021 70C21): 29-bit 500 kbps, tester `0xFA`, Engine `0x00`/functional `18DB33F1`, Steering `0x13`, Cluster `0x17`, HVAC `0x19`, Body `0x21` (flow-control needed). Key DIDs: `F40C` RPM, `F40D` speed, `F462/F461` torque, `5216` steer angle, `F45E` fuel, `F405` coolant, `F49B` DEF temp, `F47F` engine hours, `5401` oil change distance, `A523` DPF regen count, `A826/A827` battery, body `0169/016A/0139/013F/0140/014D/0169/2973`, HVAC, cluster `1014` DEF level. Local 2015 Daily J1939 capture: **3,034 frames, 70 unique 29-bit IDs, 9 SAs**, 9 DM1 frames; Cursor 13 EDC7UC31 J1939 250 kbps TSC1/DM1/DM2/request details; FCAR Daily v7.51 37 rows (EDC16C39 CAN explicitly DPF regeneration); FiCOM CAN type II pins/ISO14229; Obdtester 3 generation module lists; Jaltest module list; Tuckstruck pedal DPF regen + oil reset procedures. | **No public raw `0x31` write RIDs** for DPF/oil/injector. FCAR lists EDC16C39(CAN) “DPF regeneration” but no wire bytes. Pedal procedures and read-only UDS DIDs are available. | Capture raw UDS from a known Daily (preferably 2019+ 29-bit) for DPF regen, oil counter reset, injector coding; verify Tuckstruck pedal sequence; 29-bit CAN requires tool beyond stock MES A1–A6. |
| **Isuzu D-Max / N-Series** | CarCoding Isuzu 19-module 11-bit map for 2019+ (Engine `620/6A0`, TCM `621/6A1`, ABS `600/680`, SRS `603/683`, BCM `605/685`, Gateway `60F/68F`, Meter `601/681`, HVAC `607/687`, 4WD `613/693`, Diff `615/695`, IMMO `609/689`, Radars `610/690` & `611/691`, Parking `60A/68A`, IBS `604/684`, Headlamp `606/686`, Nav `618/698`, ISS `602/682`, Transfer `7E4/7EC`). D-Max page 2019+ 1.9 Ddi 150HP / 3.0 Ddi 190HP, 186 make-wide DTCs claimed, no coding modules. `ISUZU-DMAX-Can_filter` repo: 30 broadcast block IDs + speed frame `0x3E9` piecewise scaling. FCAR v5.52/v12.40 function lists: DPD forced/slow/auto regen, DPD regen data reset, oil dilution/exchange reset, injector ID read/program, MAF calibration, supply pump learning, small fuel injection quantity clear, lambda learn clear, etc. NHTSA IB14-L-001A DPF regen quick guide. | **No public raw UDS `0x31`/`0x2E` payloads found.** FCAR function names only. Local repo `0x3E9` is a CAN broadcast speed frame used by an aftermarket MITM device, not a diagnostic routine. | Capture ISUZU UDS/KWP service IDs/RIDs/DIDs on D-Max/N-Series; fix Isuzu SQLite baseline (`can_messages` rows are body-shape CSV false positives; 43 DTCs only). |
| **Mitsubishi (local check)** | `outlander-2016-4n14` profile: **75 blocks / 273 parameters**, ECM `7E0/7E8`, TCM `7E1/7E9`, **service `0x21` only**; `0x22` NRC `0x11` after 1,536-identifier sweep; 93 DPF/oil/injector-related parameter records; **20 injector learning items 78–97** across LIDs B0–B9; fuel dilution items 200/517; captured LID 0x11/0x12 frames. | No `0x31/0x2E` in profile; docs explicitly say 2E/2F/31 can change ECU state and are not sent. No EPB/BMS routine; battery items are read-only. | Actuator/routine/write IDs unknown without MUT-III SE or bench reverse engineering; keep read-only (0x21) support. |
| **Honda (local check)** | HDS `Help.html` 20,315 mnemonics, **624 relevant matches** (DPF 267, EPB 127, BMS 116, oil 16; multi-label); `hondascan.db` 18 tables, 69 targeted adjustment/EPB help rows; procedure names for DPF regeneration, DPF data reset, DPF diff-pressure sensor learn, oil dilution integrated value clear (DTC P109A/P253F), IQA injector write/learn, idle-stop starter counter clear, EPB params/DTCs; systems `CANDIE`, `CANEPB`, `EPB`, `DIE`, `PDI`, `HEVBAT`, `HEV2BAT`, `EVBAT`. | **No raw request frames/service IDs in Help.html or DB help text.** | Need service-level capture/DLL RE for Honda 0x31/0x2E/0x2F operation bytes; help file is procedure-only. |
| **Toyota (local check)** | WP33 local static-RE evidence re-audited: `gon7187/techstream` (MIT, commit `e2cec29...`) exact frames for **ABS air bleeding**, **EPB ABS32/EPB04/EPB05**, **HV battery status reset `3B 1F 01`** (HV17 hybrid battery ECU, not 12V BMS), **DPF ash clear `2E 20 14 00 00 00 00 00`**, **PM regen `31 01 11 3E ...`**, `31 03 11 3E` polling, `31 02 11 3E` stop; catalogs: plan routines JSON 985 rows / 301 unique RIDs (SQLite dedup 541), plan direct 2,663 rows / 1,342 unique frames (SQLite dedup 1,153), legacy bleed/DPF metadata 337 rows; G-Scan 2026.11 relevant items. | Static-RE wire bytes exist for targeted Toyota routines above (not vehicle-verified); catalog metadata remains names-only. | Vehicle/bench validation of static RE frames; exact 12V BMS registration not found; confirm Toyota ABS/EPB ECU addressing and session safety. |

---

## 2. Pre-WP35 Baseline SQLite Counts (Read-Only)

Source: `data/staged/wp35_jp_lcv/extracted/baseline_counts.json` (read-only `data/openlaunch_unified.sqlite?mode=ro`).

| Brand | ECUs | DIDs/PIDs | Routines | DTCs | Topology | CAN messages | PROXI | SeedKey |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| Suzuki | 5,744 | 9,849 | 8 | 8,327 | 26 | 159 | 2 | 0 |
| Mazda | 135 | 5,999 | 16 | 7,622 | 75 | 1,709 | 2 | 0 |
| Subaru | 123 | 4,721 | 16 | 1,033 | 61 | 936 | 3 | 121 |
| Volvo | 124 | 5,859 | 13 | 694 | 110 | 599 | 135 | 0 |
| Iveco | 55 | 484 | 14 | 22 | 0 | 4,734 | 1 | 0 |
| Isuzu | 54 | 485 | 13 | 43 | 0 | 61 | 1 | 0 |
| Mitsubishi | 185 | 5,688 | 443 | 6,502 | 172 | 420 | 2 | 44 |
| Honda | 19,398 | 37,161 | 204 | 38,300 | 79 | 2,257 | 28 | 8,542 |
| Toyota | 2,792 | 50,913 | 2,322 | 34,851 | 138 | 2,692 | 31 | 9 |

**Baseline audit notes:**
- Isuzu `can_messages = 61` are all `generic_csv_row` entries from `data/global/sensei-caruspex/data/shapes/world_isuzu.csv` (body shapes), **not CAN signals**. Isuzu also has `ecu_topology = 0` and only 43 DTC rows (19 ERDesigns + 14 OEM ERDesigns + 10 Sensei-Caruspex).
- Iveco `can_messages = 4,734` are J1939 DBC signal/message rows from `DanielLeone__iveco-daily-can-exporter/input/j1939.dbc` (3,642 `dbc_signal` + 1,092 `dbc_message`), not decoded log frames.
- Suzuki/Mazda/Subaru/Volvo/Iveco/Isuzu baseline `routines` are mostly synthetic `ERDesigns/Delphi-OBD` catalog placeholders (Suzuki 8, Mazda 16, Subaru 16, Volvo 13, Iveco 14, Isuzu 13), **not OEM captured routines**.
- Suzuki local `suzuki-passthru-pro` catalog was audited separately; DDT4all has **5,674** JSON files of which **85** are EDC16/EDC17 but **zero** are Suzuki-named.

---

## 3. Brand Details, Exact Evidence, and Gaps

### 3.1 Suzuki

**Files:** `data/staged/wp35_jp_lcv/extracted/suzuki_findings.json`

- Local `data/stellantis/fiat_tr/suzuki-passthru-pro` (proprietary personal-evaluation license; local reference only):
  - 631 active tests; 570 utilities; 4,053 identity rows; 1,633 model rows (1,633 total model records; 120 target Suzuki variants stored).
  - Category counts — active tests: DPF/regen 1, EGR 56, idle/learn 3, injector 36, oil reset 4, TCM/CVT/AMT 2, throttle 8. Utilities: ABS bleed 9, DPF/regen 12, EGR 10, EPB 2, hybrid/BMS 11, idle/learn 18, injector 23, oil reset 11, SAS calibration 2, TCM/CVT/AMT 13, throttle 6.
  - Topology profiles: `auto` (full 13-system scan), `gv_jb419d` (Grand Vitara 1.9 DDiS F9Q), `suzuki_can` (13-module CAN: ECM/TCM/ABS/EPS/4WD/BCM/SRS/OCM/TPMS/IPC/KLS/ALC/HVAC), `suzuki_kline` (9-module K-Line).
  - Candidate payloads are stored in `local_suzuki_passthru.utilities` and `active_tests` with all bases and hex payloads. Examples:
    - KWP diesel: `DSL-06` regen `310D00` / `3BAC` (base 93); `DSL-08` oil light reset `3B6A`; `DSL-18` DPF data init `30740840400000` (base 41); `DSL-22` oil reset `30740802020000`; `DSL-35` EGR-2 init `30700820200000`; `DSL-37` throttle test `307B0880800000`; `DSL-39` EGR learn init `30700808080000`.
    - ECM utilities: `ECM-208` regen `31AE00`/`3109`; `ECM-230` replace DPF `3107`; `ECM-237` replace DPF close-coupled `3109`; `ECM-265` GPF regen `30140880800000` (base 41) / `3101C00700` (base 194); `ECM-212` injector cal codes `3BDA01..04`; `ECM-244` fuel injector cal codes register `21DAFF`.
    - Chassis/body: `ABS-31/32` EPB control/release `31011001` + `3101110D00` / `3101111502`; `ABS-42/43` brake air bleed `31011135/31011132` and `3101114C`; `ABS-101` steering angle sensor adjustment `30160000`; `ABS-102` decel G sensor `301C0000` (base 26) or `2F011C030000` (base 162).
    - TCM/TPMS/IPC: `CVT-01/02` learning init `30220880800000` / `30400880800000`; `CVT-04` e-oil pump air bleed `30530880000F00`; `TPMS-01` ID registration `30080780000000`; `IPC-03` oil reminder reset `30350880000000`.
  - ECU models: Grand Vitara 1.9 DDiS (JB419D) `F9Q` / Bosch `EDC16C39`; SX4/SX4 S-Cross 1.6 DDiS (2013–2021) `D16AA` / Bosch `EDC17C49` (4 MB full binary from Dyno-ChiptuningFiles; Caracal Tech compatibility page).
- **BigJimny JB74** (`bigjimny_ecu_can_addresses.html`): 12 module request/reply rows (KWP: ECM `7E0/7E8`, ABS/ESP `261/661`, EPS `263/663`, BCM `271/671`, IPC `274/674`, TPMS `798/7A8`, combination switch `79A/7AA`, dual-sensor brake support `778/788`; UDS: SRS `793/7A3`, 4WD `772/782`, e-call `799/7A9`, gateway `751/761`). 76 captured command rows; examples:
  - ABS wheel output test `30 00 07 04 <mask> 00 00` `70 00 07` (mask bits: `08` FR, `04` FL, `02` RR, `01` RL; valves ~0.5 s then pump ~4 s); stop `30 00 07 00 00 00 00` `70 00 07`.
  - ESP off `30 02 07 40 40 00 00` `70 02 07`; ESP on `30 02 07 40 00 00 00`.
  - EPS steering center `30 E0 07 80 80`, `30 03 08 80 80`, `30 E0 07 00 80`; cluster sweep `30 01 07 80 40 00 00` → `70 01 07` (stop refused `7F 30 22`).
- **G-Scan Suzuki support list 2026.11:** 91 matched items (DPF/オイル/再生/インジェクタ/EGR/学習/リセット/ABS/EPS/4WD/TPMS/AT/CVT/EPB etc.), function names only.
- **JDMFSM Vitara LY D16AA service pages:** DPF regeneration description, oil-life monitoring description, DPF after-sales regeneration caution (tailpipe ~600 °C / 1112 °F). Procedure text pages saved.
- **Gaps:** candidate payloads are unverified across Suzuki ECU variants; no raw UDS captures for 2017+ CAN models; public standalone Suzuki SDT-II/ngds2 DB not found. The local decrypted catalog license is proprietary; do not redistribute raw headers.

### 3.2 Mazda

**Files:** `data/staged/wp35_jp_lcv/extracted/mazda_findings.json`

- **Local CSS UDS audit (CC-BY-SA-4.0):** 20 Mazda models, 2,932 requests, only services `0x21` (KWP local IDs) and `0x22` (UDS DIDs), 488 relevant to oil/DPF/soot/regen/injector/brake. Examples: Mazda3 260 requests (services 21/22), Mazda6 283, CX-5 277, CX-30 264, CX-50 119, MX-5 74.
  - Relevant DIDs: Mazda3 `220380` DPF regen status, `2203DB` exhaust differential pressure, `22042C/42D` DPF PM accumulation/generation, `220432/434` DPF regen count/distance, `220435` oil dilution events, `220519/542/54B` oil change distance/max/remaining, `22DA01` oil pressure solenoid valve, `22F47A` DPF differential pressure; Mazda 5 `22053F` time since oil change; Mazda2/3 oil temp/pressure.
  - `mazda-dpf-logger` (MIT, BBMBB): 14 PIDs including `220380` regen active, `220434` distance since regen, `220432` regen count, `22042C/42B/42D` PM, `22F47A` DPF diff pressure.
  - Community CSV PIDs: 51 + 51 rows.
- **Service manual procedures (names/procedures, no raw frames):**
  - *Engine oil data reset [SKYACTIV-D 2.2]*: with oil maintenance monitor ON and oil replaced, reset engine oil replacement calculation/dilution data in PCM regardless of wrench lamp. Uses M-MDS `Powertrain > Data Reset > Engine oil`; if oil warning lamp is not illuminated, can also be done via tripmeter switch; alternatively test terminal short to body ground (DTC `P1905:00` may set and self-clear when ground removed).
  - *DPF data reset [SKYACTIV-D 2.2]*: M-MDS `Powertrain > Data Reset > DPF`.
  - *Compulsory DPF regeneration [SKYACTIV-D 2.2]*: PCM auto-selects normal (~34 min) or long (~60 min) mode; ECT must be ≥70 °C (158 °F), bonnet open; M-MDS menu or test terminal procedure (test terminal short may set/self-clear `P1905:00`).
  - *M-MDS/MDARS menu names:* IDS `Powertrain > Engine Checks > Learning > Injection Amount Correction`, `Powertrain > DPF > DPF Regeneration`, `Powertrain > Data Reset`, `Powertrain > Engine Oil Maintenance Monitor (Flexible) > Change setting / Remaining oil life`; MDARS `Work Support > ENGINE (SKYACTIV-D) > Initial learning of Injectors characteristics / Compulsory regenerating DPF / Resetting the learned value`, `Maintenance > Activating/deactivating flexible maintenance monitor / Displaying remaining oil life`.
  - *MZR-CD 2.0/2.2 independent shop cheat sheet (chiptuning.com.au):* test pin to chassis earth sequence — DPF reset after cleaning 2 accelerator presses (glow lamp flashes 2×), oil-change reset 5 presses (glow lamp flashes 5×), injector calibration test pin touched 5× within 5 s at full operating temp (glow lamp flashes 5×, <3 min); complete service order includes DPF regen 20–40 min, oil/filter change, oil reset, DPF reset, injector calibration.
  - *EPB maintenance mode — NHTSA Mazda TSB MC-10233563-0001 (2023 CX-50):* `IG-SW` exactly **3 times** to enter maintenance mode (**never >4**, forces EPB stop); do not cycle ignition/disconnect battery/touch DLC from first ignition switch to finish (≥10 s wait for motors). Repair: ignition OFF→ON (not ACC); hold brake, press/release EPB switch (OFF), release brake; pull EPB switch (ON); hold brake, press/release EPB switch (OFF), release brake; if EPB light flashing repeat steps 1–5, contact Technical Hotline if still flashing after two cycles.
- **G-Scan Mazda 2022.02:** 133 matched support items.
- **CarCoding Mazda:** 35 modules (e.g., PCM `7E0/7E8`, TCM `7E1/7E9`, ABS/DSC `760/768`).
- **Negative evidence:** `revscope` (Apache-2.0) public audit found no public Mazda PCM `$31` routines or `$2E` writes (oil dilution reset, throttle learning/adaptations); this matches our local/web search. **No raw `0x31` RID or `0x2E` oil/DPF write payload found.**

### 3.3 Subaru

**Files:** `data/staged/wp35_jp_lcv/extracted/subaru_findings.json`, `subaru_freessm_ssm2_defs.json`

- **FreeSSM local (GPL-3.0):** SSM2 flag-byte tables — 222 measuring blocks, 172 switches, 79 Subaru DTCs, 539 OBD DTCs, 32 clear-memory entries, 21 actuator tests, 21 adjustment entries; 84 relevant MB and 155 relevant DTCs.
  - DPF/oil MB examples: `63-1` Oil Dilution Ratio `%` raw address `0x00027C`; `63-2` Soot Accumulation Ratio `%` `0x00027B`; `63-3` Estimated DPF temperature `°C` `0x00027A`; `63-5` DPF inlet EGT `°C` `0x000278`; `63-7` DPF differential pressure `kPa` `0x000276`; `56-6/7` mileage after injector replacement/learning; `64-5` ATF deterioration degree.
  - Actuator tests use SSM bit addresses (`29-7 0x000089` bit8..1: fuel pump relay, CPC solenoid, radiator fan relay, A/C compressor relay, EGR solenoid, air suction valve, PCV, ventilation solenoid; `29-7 0x00008A` bit8..1: FICD, pressure switching 1/2, AAI, fuel tank sensor control valve, wastegate solenoid, exhaust bypass permit, secondary air combi valve 1; `42-2 0x00018D` bit8..5 secondary air combi valve 2, secondary air pump relay, CPC 2, sub fuel pump, fuel pressure switching solenoid).
  - Adjustments list includes AT line-pressure correction, shift pressure corrections, transfer duty, center differential, AWD clutch torque (raw write addresses from FreeSSM), not DPF oil-dilution reset.
  - **SSM1 XML audit:** `Engine` 272 MB / 218 SW / 336 DC / 3 CLEARMEMORY; `ABS` 12/16/1; `CruiseControl` 5/16/49/0; `AirConditioning` XML malformed at line 289 col 13 (quarantined in audit, no data invented).
- **Euro4 diesel oil-dilution reset — exact SSM2 frames** (raig0 PDF + RomRaider thread t=11724):
  1. Init `80 10 F0 01 BF 40` (`8010F001BF40`), reply `80F01069...` (69-byte init).
  2. Read `0x00027D`: `80 10 F0 05 A8 00 00 02 7D AC` → data `00`.
  3. Write `0x00027D = 0x40`: `80 10 F0 05 B8 00 02 7D 40 FC` → OK.
  4. Verify read: reply data `40`.
  5. Write `0x00027D = 0x00`: `80 10 F0 05 B8 00 02 7D 00 BC` → OK.
  6. Verify read: data `00`; ignition OFF ≥20 s; verify oil dilution 0% and estimated distance to oil change 15,000 km.
- **SSM-over-CAN (Loren-Brown/autopi, MIT):** ISO-TP over 500 kbit/s CAN on pins 6/14, request `0x7E0`, response `0x7E8`; init `0xBF` returns `0xFF` + 5-byte ECU ID; batch read `0xA8` + 3-byte big-endian address per byte slot returns `0xE8` + one byte per slot. Read-only client (no mutating commands).
- **NHTSA Subaru CVT learning TSB 16-111-18R / MC-10155222-9999 (2019):** after TCM reprogram, SSM4 `Transmission > Work Support > Clear AT Learning Data > Execute Clear AT Learning`; ignition OFF ≥30 s then ON; AT temp light blinks 4× in 2 s. Compulsory learning prep: ATF 40–65 °C; shift to P; parking brake fully applied; raise vehicle with tires ≥30 cm off ground; ignition ON, electrical loads off; SSM4 `Transmission > Work Support > Compulsory learning mode`; AT OIL TEMP flashes at 2 Hz during learning; wait for “AT learning normally ended”.
- **CarCoding Subaru:** 29 modules.
- **Subaru DIT defs (GPL-3.0):** 5 logger XML/DBC files, petrol FA/FB DIT loggers, no diesel DPF/oil dilution/service routine addresses.
- **Gaps:** SSM2 diesel address `0x00027D` needs target ROM confirmation; no raw UDS `0x31` RIDs found for CVT/DPF resets; SSM1 AirConditioning XML malformed.

### 3.4 Volvo

**Files:** `data/staged/wp35_jp_lcv/extracted/volvo_findings.json`

- **P1 (V50 D4164T / 1.6D PSA DV6TED4, Bosch EDC16C31):**
  - `VolvoDiagToolkit` (MIT, local): 14 YAML files, 154 ECM DTCs, **95** related/adaptation/parameter entries after fixed parser.
  - Captured DPF temp `0x00A7`: encoding uint16_be scale 0.1 offset −273.14, sample `CE11E600A70E9300` → 99.96 °C (verified-against-vida in source); `0x00AE` DPF differential pressure sample `CE11E600AE000000`; `0x00B1` downstream DPF temp reads −208 °C (sensor not fitted); `0x00B7` bit4 = autostop blocked by DPF regeneration (candidate/BLOFF); soot load and distance since regen **confirmed absent** on EDC16C31/DV6b.
  - Adaptation IDs: `0x0012` differential pressure sensor adaption, `0x0013` EGR valve adaption, `0x0014` engine oil counter reset, `0x0015` intake throttle adaption, `0x0016` swirl actuator adaption, `0x0017` lambda sensor adaption, `0x0018` boost pressure actuator adaption, `0x0019` rail pressure control valve adaption, `0x001A` airsystem adaption, `0x0030` particulate trap regeneration (all candidate unless noted).
  - P1 D2 protocol: 29-bit request `0x000FFFFE`, first byte DLC/format, second ECU comm address, third service; ECM `0x11`, CEM `0x50`, DIM `0x51`, ABS `0x01`; services `A6` read 16-bit identifier, `B9` identity, `AE` read DTC, `AF` clear DTC, `B0/B1` IO control, `B2` control routine, `B4` define data, `B8/BA` write blocks. Write service bytes for regen: `0xA3` start regeneration, `0x81` counter reset, `0xA4` drying (source notes; not independently wire-verified here).
- **P3/SPA CSS UDS audit (CC-BY-SA-4.0):** 11 models, 1,756 requests, 514 relevant. P3 module pairs include ECM `7E0/7E8`, TCM `7E1/7E9`, CEM `726/72E`, BCM `760/768`, PBM `756/75E`, DIM `720/728`, PSCM `730/738`, SRS `737/73F`. 29-bit pairs also present: `1DD01630/1EC60E80`, `1DD01635/1EC6AE80`, `1DD01A01/1F402E80`, etc.
  - DIDs: CEM BMS `4027` operation days since reset, `4028` SOC, `4029` temp, `402A` voltage, `4090` charge amps, `417E` secondary battery voltage, `419C` relay, `41A5` charge balance Ah, `41A7` sensor reliable; PBM `2B14` park brake switch, `2B1A` pad, `2B20` static use count, `2B21` dynamic use count, **`2B24` parking brake normal 0 / maintenance 32**, `DD01` odometer; ECM DPF/soot `D9F2` (soot), `D9F3` (temp), `D9F9`, `DAC8` (pressure); BMS/ECM `D903/D906` (source sweep, see JSON).
  - P3 PID sheet CSV: 24 rows.
- **Exact P3 BMS reset frame (qqmlab XC60 capture):**
  - CEM request `0x726` 8-byte CAN: `05 31 01 40 26 1E 00 00` (UDS payload `31 01 40 26 1E`; ELM `ATSH726` + `310140261E`).
  - CEM positive response `0x72E`: `05 71 01 40 26 10 00 00` (`71 01 40 26 10`).
  - SOC read example `0x726` `03 22 40 28 00 00 00 00` → `04 62 40 28 61` (~97% example).
- **OpenVIDA (`davidsandberg/openvida`, no LICENSE file; README badge Research & Diagnostic):** 24 VIDA module IDs (`284101` ECM, `437601` TCM, `372302` CEM, `593102` BCM, `381101` DIM, `884701` SRS, `871101` CCM, `465901` DEM, `645902` SAS, `875401` CPM, `551401` PBM/EPB, `831701` DDM, `831703` PDM, `852601` PSM, `393901` ICM, `393204` IAM, `393202` AUD, `366901` KVM, `366902` PAM, `892901` TRM, `832901` POT, `352902` HCM, `366905` FSM, `645903` PSCM); 6 VIDA script IDs (`0900c8af85b589e4` BMS, `0900c8af84b6a229` DPF regen status, `0900c8af82afb8f5` TCM adaptation, `0900c8af83ea38c5` PBM warning DIM P1, `0900c8af834ea627` DIM lamp test, `0800c8af8007005d` XABSA501). No VIDA XML script bytes/CAN payloads.
- **Volvo VIDA DB extractor (`spnda/volvo_vida_db`):** scripts only (`carcom.py`, `d2.py`, `vin_decoder.py`, SQL PowerShell extractors); requires user-owned local VIDA 2014D SQL Server DB, none present.
- **EPB/PBM:** trade PDF (automotivetechinfo) describes PBM (4/115) and electric caliper motors, current >1 A for >5 s shutdown, rolling brake test, VIDA/bi-directional scan tool or special release tool **PN 9513014** for service position. NHTSA TSB **TJ 27500** (SB-10052107-3402, 2013-05-07): EPB car cannot enter service position; retry VIDA activation after close/lock, wait ≥1 min, unlock/open; else special EPB box 9513014. **Exact UDS `0x31` RID for PBM service mode is not public** — only DID `2B24` state is public.
- **SRI:** C70 (2006–2013) and V40 (1996–2004, 1999 applies) workshop manual SRI pages extracted; lamp can also be reset using VIDA vehicle communication. **Exact P3 UDS SRI reset bytes not found** (ipdusa article HTTP 403).
- **Volscan blog:** P1/P2/P3 platform overview; P3 UDS 11-bit pairs, P1 D2 29-bit, CCM `733/73B` LS-CAN 125 kbit/s.
- **CarCoding Volvo:** 101 modules.
- **Gaps:** P3/SPA 29-bit ECUs need 29-bit addressing; P1 proprietary protocol not UDS; PBM service-mode RID, SRI reset, DPF regen RID, and VIDA script payloads remain uncaptured. BMS reset frame is a third-party blog capture, not own-car verified.

### 3.5 Iveco Daily

**Files:** `data/staged/wp35_jp_lcv/extracted/iveco_findings.json`

- **Daily 2019+ UDS (from `meatpiHQ/wican-fw` issue #1131 API JSON; issue page URL was ledger SKIP so API endpoints were used):** one 2021 Daily 70C21, 3.0 F1C diesel.
  - Protocol: ISO 15765-4 29-bit CAN **500 kbit/s** (`ATSP7`), tester address `0xFA`, physical request `18DA<ECU>FA`, response `18DAFA<ECU>`, functional engine request `18DB33F1`; single-frame requests carry response count 1 (`22F40C1`), multi-frame `22F47F` no count; body ECU `0x21` requires `ATFCSH18DA21FA;ATFCSD300000;ATFCSM1;`; values read only with ignition on; body answers ~3 min after ignition off.
  - ECU map: Engine `0x00` (functional `18DB33F1`; standard DIDs `F4xx/5401/F47F` functional; some manufacturer DIDs physical only), Steering `0x13`, Cluster `0x17`, HVAC `0x19`, Body computer `0x21`.
  - 40 read-only DIDs (`UDS 0x22`): `F40C` RPM `[B4:B5]/4`, `F40D` speed `B4`, `F462` torque `B4-125 %`, `F461` demand torque, `F45E` fuel L/h `[B4:B5]/20`, `F45A` accel `%`, `F404` load, `F405` coolant `B4-40 °C`, `F42F` fuel level, `F49B` DEF temp `B6-40`, `F47F` engine hours `(B6*2^24+B7*2^16+[B9:B10])/3600`, `5401` oil change distance `B4*500 km`, `A826/A827` 12 V battery V/A, `010F` park brake, `A523` DPF regen count; steering `5216` angle `[S4:S5]/10`; cluster `1014` DEF level `B4*2/5 %`; body `0169/016A` doors, `0139` light switch, `013F/0140` beams, `014D` hazards, `5203` outside temp, `2973` odometer `(B4*2^24+B5*2^16+[B6:B7])/200 km`; HVAC `5204/5205/5206/5207/520A/5121/026B/026C/026E/026F/0270/0271/0272/027A`.
  - User-captured single-vehicle values; `vehicle_verified: false` per project policy.
- **Local 2015 Daily J1939 capture (`DanielLeone/iveco-daily-can-exporter/input/can.log` + `j1939.dbc`):** 3,034 frames, 70 unique 29-bit IDs, 500 kbit/s; observed SA summary: `0x00` 717 frames/23 PGNs (engine), `0x01` 336/4, `0x03` 602/13 (trans/retarder), `0x06` 469/2, `0x0B` 352/9 (brakes/ABS), `0x0C` 231/2, `0x21` 168/8 (body), `0x72` 44/1, `0xEE` 115/3. DM1 frames: `18FECA0B C3FF00000000FFFF`, `18FECA03 00FF00000000FFFF`, `18FECA00 03FF00000000FFFF` (repeated 3× each; zero/padded DTC bytes, no SPN invented).
- **Cursor 13 / Bosch EDC7UC31 (highscrren-dotcom repo):** J1939 **250 kbit/s**, engine SA `0x00`, VCM TSC1 SA preset `0x27`, TSC1 CAN ID `0x0C0000{SA}` / PGN 0; DM1 `FECA`, DM2 `FECB`; request PGN `59904/0xEA00` CAN ID `0x18EA{DA}{SA}`; identity PGNs `FEEB/FEDA/EE00/FDC5/FEEC`. Bench/test info, no diagnostic routines.
- **FCAR Daily v7.51 (37 rows):** includes `BOSCH EDC 16C39(CAN)` Special Function = **DPF regeneration**; `BOSCH EDC 17C49(CAN)` Special Function; `BOSCH EDC 16C39(KL)` Special Function; `ABS 8.0`/`ABS 9`/`ABS9/ASR9/ESP9-BSM` special functions; `CLIMATRONIC(CAN)` special function; etc. FCAR support article path: 2006 > Diesel > Bosch EDC 16 C39 > Particle Filter Regeneration (source list).
- **FiCOM manual (section 3.3–3.5):** OBD-II CAN type II is standard OBD2 connector for ISO14229 UDS (EP ECUs), Iveco Daily 2006- and some Maserati; pins: 1 FT CAN-H, 9 FT CAN-L, 3/7/8/11/12/13 K-Line, 4 GND, 5 signal GND, 6 HS CAN-H, 14 HS CAN-L, 15 L-Line, 16 +12 V. Type III (2015+ Chrysler/Fiat) adds MS CAN 3/11, AUX CAN 12/13 (pre-2016 FiCOM not fully capable). Structured pinout saved in `iveco_findings.json`.
- **Obdtester FiCOM ECU lists:** three generations — Daily 2006–2011 (IV), 2012–2014 (V), 2014–2026 (VI) module inventories saved (engine EDC16C39/EDC17C49/EDC17CP52/EDC17C55/EDC17C69/EDC17CP49, ASV1/ESV1 Agile, ZF 8HP, ABS8/9/ESP9, DCU17PC43, body BSI, Continental IPC, SGW Bosch/Denso, etc.).
- **Jaltest 2012–2014 modules:** TELMA retarder, ABS9/ASR9/ESP9, BC body computer, EM Light expansion, CAB Climate Marelli, EDC17 engine, ESV1 Agile, IC instrument, Service 4.0, Airbag 1.0 SRS, ECAS 4×2 S2000, etc.
- **Tuckstruck Daily 4×4 owner procedures:**
  - On-demand DPF regen: flat ground, neutral, parking brake, engine off, ignition on; press brake+accelerator fully; wait DPF warning flashes/message “Cleaning DPF start the engine and keep the vehicle stationary”; release pedals; start engine without pressing pedals; DPF light flashes during regeneration and goes out on success (or stays lit on failure); reset oil counter afterwards.
  - Oil counter reset: ignition on, wait cluster check, press accelerator and start timer; after 15 s press brake 10× without releasing throttle; ignition off; release throttle; after 30–40 s start engine; oil-can warning should be off.
- **MES/A1–A6 constraint:** `supported_vehicles.json` has **0 Iveco** and **0 Isuzu** entries; it has Suzuki SX4 1.9/2.0 DDiS with Bosch EDC16C39 CF4/CF5 (INFO/DTC/DTC EX/PRM/ACT/ADJ, KL ELM) plus modules. MES pinout: A1 green 7→1/7/9/12; A2 red 7→3; A3 yellow 6/14→1/9 and 7→12; A4 purple 7→7/8/11/13; A5 blue 6/14→3/11; A6 gray 6/14→12/13. Vgate vLinker FS USB can reach standard HS-CAN 6/14 and K-Line 7 without adapters, but 29-bit Iveco UDS/Isuzu CAN modules and secondary-pin modules require proper 29-bit/J2534 tooling or pin-switched adapters.
- **Gaps:** no public raw `0x31` write RIDs for DPF regen/oil reset/injector coding; 2019+ UDS DIDs are one vehicle capture; local J1939 log is broadcast traffic only, no UDS request/response capture.

### 3.6 Isuzu D-Max / N-Series / ELF

**Files:** `data/staged/wp35_jp_lcv/extracted/isuzu_findings.json`

- **CarCoding Isuzu 2019+ module map — 19 modules (11-bit request/response):**

| Module | Request | Response | Priority |
|---|---:|---:|---:|
| Engine (2019-) | 620 | 6A0 | 1 |
| Transmission (2019-) | 621 | 6A1 | 2 |
| ABS (2019-) safety-critical | 600 | 680 | 3 |
| SRS safety-critical | 603 | 683 | 4 |
| Body Control Module (2019-) | 605 | 685 | 5 |
| Central Gateway (2019-) | 60F | 68F | 6 |
| Meter (2019-) | 601 | 681 | 7 |
| HVAC (2019-) | 607 | 687 | 8 |
| 4WD (2019-) | 613 | 693 | 9 |
| Differential lock (2019-) | 615 | 695 | 10 |
| Immobilizer (2019-) | 609 | 689 | 11 |
| Radar Left (2019-) | 610 | 690 | 12 |
| Radar Right (2019-) | 611 | 691 | 13 |
| Parking Aid (2019-) | 60A | 68A | 14 |
| Intelligent Battery System (2019-) | 604 | 684 | 15 |
| Headlamp (2019-) | 606 | 686 | 16 |
| Navigation (2019-) | 618 | 698 | 17 |
| Idling Stop System (2019-) | 602 | 682 | 18 |
| Transfer case (2019-) | 7E4 | 7EC | 19 |

- **D-Max page (CarCoding):** 2019+, engines 1.9 Ddi 150HP and 3.0 Ddi 190HP; 186 manufacturer fault-code descriptions claimed for make group; **no coding modules defined** for D-Max; ELM327 BLE OBD2 only.
- **`louisfrederic/ISUZU-DMAX-Can_filter` (no LICENSE; commit `f26cd8b638fb2eb3c4bd816d3732a58835718f2e`):** STM32 dual-CAN MITM speedometer correction. `blockIDs[30]` candidate broadcast IDs: `000, 191, 1C3, 378, 0C1, 0C5, 0C9, 199, 1E5, 379, 1C7, 1A1, 362, 1E9, 2D1, 369, 380, 1F5, 2F9, 1CD, 3E9, 308, 4D5, 130, 1F1, 410, 373, 3D1, 4C9, 4C1`. Speed frame **`0x3E9`** 2-byte value: `00 00`=0, `01 00`=1.5, `02 00`=3, `02 7F`=7.5, `03 00`=9, `04 00`=12, `05 00`=21, `06 00`=25.2, `07 00`=29.4, `1E 00`=126 km/h; piecewise bands: byte0 ≤3 pass-through; 3<byte0<7 add half-step (`byte1+0x7F`, carry); byte0≥7 add 1 full step (`byte0+1`, ~4.2 km/h). **Not a diagnostic routine**; aftermarket MITM only.
- **FCAR Isuzu v5.52 (7 pages) / v12.40 (398 pages) function findings (names only, no bytes):**
  - D-Max 4JJ1-TC (Delphi): DPD Forced, DPD Slowly Forced, DPD Regeneration Data Reset, Injector ID Code Read, Injector programming (lines 50–55).
  - ELF/NPR/NQR/VFR/NL 3.0L 4JJ1-TC (Delphi): DPD Forced, DPD data reset, Injector data, MAF calibration data service mode, Clear learned supply pump data (74–78).
  - New D-MAX RZ4E-TC 1.9 DDI: injector ID read/programming, Supply Pump Initialization, DPD slow/forced/auto, auto reset, DPD data reset, clear DPD data (exchange filter), clear learned fuel pressure regulator/fuel mass adaptation, reset oil dilution, lambda sensor learn clear, exhaust throttle learning (112–159). New D-MAX 4JK1-TC 2.5 and 4JJ1-TC 3.0 include DPD modes, small fuel injection quantity clear, injector programming, lambda learn clear, reset oil dilution, reset aging factor of DOC for NO2.
  - 4JJ3: small fuel injection quantity clear, injector learning, DPD forced/slow/auto/data reset.
  - 2022 TF 4JJ3 Australia (v12.40 lines 4228/4251/4258/4265): **Dilution; DPD Regeneration Data Reset**.
  - 2021–2023 N-series/TF 4JZ1 MYY (Poland/Portugal/Australia/SA): DPD regen data reset, engine oil exchange reset, EDU learning, DPD dry, DPD differential pressure check, EEPROM, ISS learning clear/ECU lock.
  - 4HK1-TC variants: DPD Forced/Data reset (v12.40 4HK1-TC Euro2/3, 4JJ1-TC Euro2/3/4/5/commonrail PNLT).
  - Transmissions: AT clear learning value; 6SP adaptive pressure reset (v5.52 line 346); transfer case range actuator learn; HSA/CFS clutch learn; ABS steering center register.
- **NHTSA Isuzu TSB IB14-L-001A (Feb 2022, MC-10221386-0001):** 2011-current N-Series with DPF; DPF cleaning every 100,000 mi or 3,000 h (whichever first; more often for sweepers/extended idle/stop-go). Modes: Automatic; Emergency Running (>30 mph / 50 km/h ~20 min); Emergency Switched (parking brake, P/N, press DPF switch, idle ~20 min); Selectable (operating temp, running in P, parking brake, press/hold DPF button, CHECKING PM LEVEL then REGEN IN PROGRESS, ~20 min; interrupted by accelerator/gear shift/clutch -> SEL REGEN REQUIRED flashing/reduced power); Limp Home (IDSS-induced regen fast/slow, slow ~2 h).
- **Baseline gaps:** SQLite Isuzu `can_messages` 61 rows are body-shape CSV; no `ecu_topology`; only 43 DTC rows; 13 synthetic routines from ERDesigns. No public raw UDS/KWP routine/write IDs found; CarCoding D-Max explicitly says no coding modules.

### 3.7 Mitsubishi / Honda / Toyota Local Check

**Files:** `data/staged/wp35_jp_lcv/extracted/mitsubishi_honda_toyota_local_check.json`

- **Mitsubishi outlander-2016-4n14 (MIT `NaleenB/obd-profile-logger`, commit `b828f92b...`):**
  - Identity: Mitsubishi Outlander MY2016, engine 4N14, calibration ID `1860C97201`, generated from decrypted MUT-III SE data + on-car capture.
  - Transport: ISO 15765-4 CAN 11/500, ECM `7E0/7E8`, TCM `7E1/7E9`; service **`0x21` ReadDataByLocalIdentifier** only. Notes: service `0x22` returns NRC `0x11` (not supported; 1,536-ID sweep proved absence); byte offsets absolute counting service byte 0x61 + LID.
  - **75 blocks / 273 parameters**; 93 DPF/oil/injector-related parameter records; 20 small-injection learning items `78–97` across LIDs B0–B9 (#1–#5 pressure x 4 cylinders); fuel dilution calculated by ECU items 200/517; oil level/consumption 198/199/515/516; injector cleaning odometer 563; small qt injection number 53 / learning count 534.
  - Captured frames: `6111141F34061D` (LID 0x11: soot by accumulation 2.6 g/L, soot by pressure diff 0.3 g/L); `6112B1E6007B00E60000000000` (LID 0x12: regen count 123, regen requested no). No `0x31/0x2E/0x2F`; no EPB/BMS reset; docs say those services can change ECU state and are not sent.
- **Honda HDS local (`honda-hds-help/Help.html` + `hondascan.db`):**
  - 20,315 mnemonic sections; 624 relevant matches (DPF 267, EPB 127, BMS 116, oil 16; multi-label). 18 tables in `hondascan.db` (e.g., `dtc` 36,000 rows, `dids`/converters 3,607, `help` 35,397, `signal_help` 9,373, `ecus` 16,031).
  - Relevant systems: `CANDIE` (Diesel VCAN, CAN system identifier 1), `DIE`/`PDI` (Diesel Honda), `CANEPB` (Electric Parking Brake VCAN, CAN system 255), `EPB` (Electric Parking Brake Honda), `HEVBAT/HEV2BAT/EVBAT` (HV battery VCAN), `SMART_PARKING`.
  - Procedure names found: `4R_CANDIE_ADJ_DPF` DPF Regeneration Mode, `4R_CANDIE_ADJ_DPFRES` DPF calculated PM reset (only when DPF replaced), `4R_CANDIE_ADJ_DPFS` DPF diff-pressure sensor learn (then DPF regen), `4R_CANDIE_ADJ_OILDILVALCLR` Oil Dilution Estimate Integrated Value Clear (DTC P109A/P253F), IQA write/learn (`4R_CANDIE_ADJ_WRITE`), A/F, ISV, MAF, intake pressure control valve, EGR DPS, idle-stop starter counter clear/forced write, `4R_MET_RESET_OIL/OILATF` oil life reset, `4R_CANEPB_*` parameters (motor battery V left/right, apply counters left/right, DTCs), `4R_CANDIE_DPF_*` / `DPFRJC_*` regeneration phase/error help, `4R_CANDIE_DPF_RES_*` reset steps. 69 adjustment/EPB help rows exported.
  - No raw request bytes/service IDs/RIDs/CAN frames in Help.html or help table; only scan-tool procedure-level gap targets.
- **Toyota local (`gon7187/techstream`, MIT, commit `e2cec29...`):**
  - Re-used WP33 extracted static-RE JSONs and re-checked scripts/docs. Exact frames:
    - ABS/EPB **ABS32** SupportCheck: `22 01 01`, `22 10 00`, `31 01 10 01`, `31 01 11 00` with reply bit masks. EPBFullReleaseAndCheck: session 10 01 → 10 03, `31 01 11 15 02`, wait 10,000 ms, read `22 10 45`, require bytes[3:5] = `05 05`.
    - **EPB05** action 1: session 10 03 → `31 01 11 0C 01`, wait 4000 ms, `22 10 2D`, require byte12 bit3 (mask 0x08). **EPB04/ABS44:** `31 01 11 1E`, wait 500 ms, restore normal session 10 01.
    - **HV battery status reset (hybrid HV ECU, not 12V BMS):** `HV17_BatteryStatusInfoReset` = `3B 1F 01` (reply exactly 2 bytes, reply[1]=0x1F), sessions 10 01→10 03; `HV15_HiVltFsAccLdHstRst` = `3B 31 01`; `HV11` service `3B 21 01`; `HV13` ready-on prohibition cancel wait 10,000 ms then `3B 23 01`.
    - **Diesel DPF ash clear:** `2E 20 14 00 00 00 00 00` (ECD57 DPFAshValueClear); ECD55 reset `2E 20 17 00 00 00 00`; sessions 10 01→10 03 then restore 10 01.
    - **PM regeneration (EFI58):** start `31 01 11 3E <reason 1..N>`; poll `31 03 11 3E` every 200 ms (reply[4] 2 done, 1 pending, else 1001); result DID `22 12 1A`; stop `31 02 11 3E`; support/read `22 11 75/76`.
    - **ABS air bleeding:** ABS01 `Conf_typeof_AirBleeding` `21 08` (reply[1]=0x08, reply[2]=0x07), support snapshots `22`; `Bleed_The_Air` frames `30 21 00 02 02 + padding`, `30 21 00 08 08 + padding`, `30 22 00 0C 0C + padding`, BeginSolenoidDrive `30 21 02 02`, `30 21 08 08`, `30 22 0C 0C` repeated every 2 s; ABS15 StartAirBleeding patterns 0–4; ABS40 VSC line bleeding, ABS48 rear air bleeding, ABS33/34 memory clear etc. (14 commands in extracted JSON).
  - Catalogs: plan routine JSON 985 rows / 543 unique name/RID frames / 301 unique RIDs (SQLite dedup 541); direct tests 2,663 rows / 1,342 unique name/DID frames (SQLite dedup 1,153); legacy bleed/DPF metadata 337 rows across 28 categories. Names-only catalog examples: `11:148 Activate the DPF Rejuvenate (PM)` (EU category 61), `11:19 2nd Sys. Air Bleeding`, etc. Direct active-test examples: `2F 29 21 03/00` Diesel Particulate Filter Warning, `2F 29 41 03/00` EPB Auto OFF Indicator, HV battery water pump `2F 28 19 03/00`.
  - G-Scan Toyota 2026.11 relevant items saved; WP33 Ghidra hybrid check-mode JSON saved.
  - **Gap:** static RE frames are not vehicle-verified; no 12V BMS registration/reset found; catalog metadata lacks frames for every ECU variant.

---

## 4. Wi-Fi/OBD Hardware Constraint (Vgate vLinker FS USB + MES A1–A6)

- **MES adapter pin maps (from `data/staged/wp29_euro_lcv/mes_adapter_pinout_and_models_wp29.json`):**

| Adapter | Colour | Tool pins → vehicle pins | Intended systems |
|---|---|---|---|
| A1 | Green | 7 → 1, 7, 9, 12 | ABS, EPS, Xenon, some engine/climate/gearbox |
| A2 | Red | 7 → 3 | Legacy K-Line airbag |
| A3 | Yellow | 6→1, 14→9, 7→12 | B-CAN 50 kbps body/IPC/climate/Blue&Me/PROXI/Xenon |
| A4 | Purple | 7 → 7, 8, 11, 13 | Alfa Spider hood, Lancia Thesis EPB/CDC, Alfa/Fiat TPMS etc. |
| A5 | Blue | 6→3, 14→11 | Secondary MS/BH-CAN (Giulia/Stelvio/500X/Renegade/Tipo Uconnect/HVAC/blind spot etc.) |
| A6 | Gray | 6→12, 14→13 | Secondary HS-CAN (C2-CAN, ABS 9.3 etc.) |

- **Reachability:** standard OBD-II HS-CAN 500 kbit/s uses pins 6/14, K-Line pin 7 — reachable with vLinker FS USB directly. **29-bit CAN (Iveco Daily 2019+ UDS, some Volvo P3/SPA ECUs, Iveco/Isuzu heavy J1939) and secondary-pin MES modules require a tool/interface that supports 29-bit/ISO-TP and pin-switching; A1–A6 adapters alone do not solve 29-bit addressing.** MES local `supported_vehicles.json` has no Iveco/Isuzu entries, only Suzuki SX4 1.9/2.0 DDiS (Bosch EDC16C39 CF4/CF5, INFO/DTC/DTC EX/PRM/ACT/ADJ, KL ELM). All current records remain read-only candidates until bench/own-car validation.

---

## 5. Dead Ends / Blocked Sources

All HTTP failures were logged after `tools/url_ledger.py check`; no paywall/login/Cloudflare/Akamai/CAPTCHA/rate-limit bypass was attempted. Full structured list: `data/staged/wp35_jp_lcv/extracted/dead_ends.json` (20 entries).

| URL / source | Result | Handling |
|---|---|---|
| `tuning.wales/wiki/a/suzuki-can-bus-systems-and-can-ids` | HTTP 403 | not fetched |
| `tuning.wales/wiki/a/suzuki-diagnostic-systems` | HTTP 403 | not fetched |
| `tuning.wales/wiki/a/volvo-can-bus-systems-and-can-ids` | HTTP 403 | not fetched |
| `tuning.wales/wiki/a/obd-ii-and-uds-diagnostic-can-ids` | HTTP 403 | not fetched |
| `tuning.wales/wiki/a/mazda-can-bus-systems-and-can-ids` | HTTP 403 | not fetched |
| `tuning.wales/wiki/a/subaru-can-bus-systems-and-can-ids` | HTTP 403 | not fetched |
| `forum.autosportlabs.com/viewtopic.php?t=5936` | HTTP 403 | not fetched |
| `project-car.net/wp-content/uploads/2020/03/tech-reference-ssm3-diagnostic-systems.pdf` | HTTP 403 | not fetched |
| `ivecoforums.com/oil-change-ecu-reset-t8675.html` | HTTP 403 | not fetched |
| `ivecoforums.com/daily-dpf-oil-level-raising-t6919.html` | HTTP 403 | not fetched |
| `ipdusa.com/Articles/674/Ipd-Volvo-Service-Light-Reset-Procedure-P3-S60-V60-V70-S80-XC60-XC70` | HTTP 403 | not fetched |
| `aftermarket.astemo.com/japan/ja/automotive/assets/docs/9000_mazda_function221025.pdf` | DNS failure (000) | host resolve failed |
| `mazdas247.com/forum/threads/how-to-reset-the-i-stop-system-eg-after-battery-replacement.123859564/` | HTTP 429 | not bypassed |
| `mazdas247.com/forum/attachments/engine-oil-data-reset-is-necessary-on-vehicles-equipped-with-new-engine-oil-replacement-strategy-pdf.220611` | HTTP 429 | not bypassed |
| `mazda6club.com/threads/notes-on-dpf-regen-procedure.449852` | HTTP 409 | not bypassed |
| `carcoding.app/en/ecu/brand/iveco` | HTTP 404 | no Iveco CarCoding map |
| `mcx30.com/.../engine-oil-data-reset-skyactiv-d-1-8` | HTTP 404 | used CX-30 Skyactiv-D 1.8 combined procedure page instead |
| Suzuki SDT-II / `ngds2.db` / SZ Viewer | proprietary/paid/forum-distributed; no public standalone ngds2 repo found | Malykh blog status inspected; no download |
| `github.com/meatpiHQ/wican-fw/issues/1131` | ledger SKIP (`DOWNLOADED_INGESTED`, rows=2058) | did not re-fetch page; fetched NEW GitHub API issue JSON endpoints instead |
| `data/openlaunch_unified.sqlite` write / `url_ledger.py sync --strict` | intentionally not run | research-only constraint; all DB access `mode=ro` |

Notes: `obdtester.com/.../[iv]` lines in the fetch log were curl globbing failures, then the three HTML pages were fetched successfully with escaped brackets and saved as raw files; not dead ends.

---

## 6. Output Artifacts and Validation

All outputs under `data/staged/wp35_jp_lcv/extracted/` (hashes/sizes/raw-file hashes/repo commits in `manifest.json`):

| File | Purpose / key counts |
|---|---|
| `manifest.json` | Index of 10 extracted JSONs, 63 raw files, 4 cloned repos, 16 local reference inputs, 43 source URLs, 20 dead ends; every record `vehicle_verified: false` |
| `baseline_counts.json` | Read-only SQLite brand/table baselines + Isuzu CAN false-positive audit + local inventory |
| `suzuki_findings.json` | 631 active tests, 570 utilities, 4,053 identities, 1,633 models, 4 topology profiles, BigJimny 12 modules/76 captured commands, G-Scan list, JDMFSM pages |
| `mazda_findings.json` | 20 CSS models/2,932 requests (488 relevant), 14 logger PIDs, 51+51 CSV PIDs, 133 G-Scan items, 8 manual pages, EPB TSB, 35 modules, revscope gap audit |
| `subaru_findings.json` | FreeSSM SSM2/SSM1 audits, 7-step oil dilution frame sequence, CVT TSB procedure, SSM-over-CAN, DIT defs audit, 29-module map |
| `subaru_freessm_ssm2_defs.json` | Full parsed SSM2 tables: 222 MB, 172 SW, 79+539 DTC, 32 clear, 21 actuators, 21 adjustments |
| `volvo_findings.json` | P1 YAML 95 related entries, DTC/captured DPF values, P1 protocol, P3/SPA CSS UDS, exact BMS reset frame, PBM/EPB/SRI evidence, OpenVIDA IDs, 101 modules |
| `iveco_findings.json` | 40 Daily 2019+ DIDs/topology, J1939 3,034-frame audit, Cursor 13 J1939 details, FCAR/FiCOM/Obdtester/Jaltest/Tuckstruck evidence, MES pinout |
| `isuzu_findings.json` | 19-module map, D-Max page, CAN filter 30 IDs/0x3E9 scaling, FCAR v5.52/v12.40 function catalogs, NHTSA TSB, baseline gap |
| `mitsubishi_honda_toyota_local_check.json` | Mitsubishi 75 blocks/273 params/20 injector items/no 0x31; Honda 20,315 mnemonics/624 relevant + 69 DB rows; Toyota exact static-RE ABS/EPB/DPF/HV frames + catalog counts |
| `dead_ends.json` | 20 blocked/negative/policy entries |

**Validation performed:**
- Every JSON file parses with Python `json`.
- All **list-item dicts** across all 10 extracted JSONs were checked for `source`, `license`, `confidence`, `vehicle_verified`: **0 missing fields** (total checked list records: baseline 199, dead_ends 20, isuzu 9,761, iveco 279, mazda 1,618, mitsubishi/honda/toyota 893, subaru 372, subaru SSM2 1,086, suzuki 1,592, volvo 1,554).
- Global scan for `vehicle_verified: true`: **0 hits** in all extracted JSONs.
- No `.rs` files edited, no `data/openlaunch_unified.sqlite` writes, no git commit/push, no `url_ledger.py sync --strict`.
- `data/` remains gitignored; raw files/PDFs/repos/clones remain only under `data/staged/wp35_jp_lcv/`.

**Honest confidence statement:** these findings are source extraction, public captures, static reverse engineering, and procedure/name catalogs. They are useful for read-only planning and for designing bench tests, but they do **not** establish protocol conformance or safe write behavior on a real vehicle. Every candidate routine/write/CAN frame must remain `vehicle_verified: false` until validated against an independent emulator/bench ECU and then the target vehicle under OpenLaunch's read-only/safety gates.
