# WP35 Hunt Report — 363 Uncovered Local Hex + Euro Core Routines (VAG / Ford / Opel-PSA / Alfa-Jeep)

**Date:** 2026-12-31  
**Work Package:** WP35_EURO_CORE_ROUTINES_AND_363_UNCOVERED_HEX (research-only)  
**Vehicle verification:** **all records `vehicle_verified: false`** (no bench/vehicle writes or verification performed).  
**Constraints honored:** no `.rs` edits, `data/openlaunch_unified.sqlite` untouched (read-only `mode=ro` queries only; mtime `1798585146566698518`, size `2553335808`, `routines_total=177459`, `proxi_coding_total=109098`), no `git commit`/`git push`, **`tools/url_ledger.py sync --strict` NOT run** because it edits SQLite. All downloads/extracted data stay under gitignored `data/staged/wp35_euro_core/`. No paywall/login/Cloudflare/Turnstile/CAPTCHA was bypassed.

**Structured outputs:** `data/staged/wp35_euro_core/extracted/`  
**Manifest (sizes/SHA-256/sources/commits/licenses):** `data/staged/wp35_euro_core/extracted/00_manifest.json`

---

## 0. Work-State Summary

| Part | Scope | State | Output |
|---|---|---|---|
| A | All 363 uncovered audit findings — classify genuine/FP/synthetic/ambiguous | **Complete** (`UNCLASSIFIED=0`) | `01_…classified.json`, `02_…genuine_commands.json`, `03_…false_positives_and_ambiguous.json` |
| B | VAG pre-SFD1 UDS routines/DIDs + target service-function gaps | **Complete** (real gateway/flash UDS IDs + explicit gap table; target service RIDs remain `NeedsCapture`) | `04_vag_pre_sfd1_uds.json` |
| C | Ford EPB / DPF / IQA / oil / BMS / DPS6 / 6F35 | **Complete** (verified community BMS reset, module corrections, Mondeo read DIDs, manual EPB; raw target RIDs `NeedsCapture`) | `05_ford_service_hex.json` |
| D | Opel/PSA pre-SGW DPF / AdBlue / Easytronic + ESP90 | **Complete** (76 routines, 522 DPF/AdBlue/oil/injector DID rows, Easytronic blocked) | `06_opel_psa_pre_sgw.json` |
| E | Alfa Romeo / Jeep shared FCA routine + PROXI mappings | **Complete** (shared ECU family maps + PROXI rows + Compass/Giulietta/159 gaps) | `07_fca_alfa_jeep_shared_routines.json` |
| Ledger | WP29 URL checks + dead ends (sync intentionally skipped) | **Complete** | `08_url_ledger_and_dead_ends.json` |

---

## 1. Part A — 363 Uncovered Audit Findings (Deterministic Classification)

Source: `docs/LOCAL_HIDDEN_COMMANDS_AUDIT.md` regenerated snapshot (`findings_total=1422`, `covered=1059`, `uncovered=363`, 182 unique signatures, 92 files). All 363 occurrences were classified one-by-one; baseline snapshot unchanged.

| Classification | Occurrences | Notes |
|---|---:|---|
| `genuine_diagnostic_command` | **220** | deduplicated to **146** unique command records |
| `false_positive` | **140** | explicit reason per occurrence (SVG paths, ASCII/CSV padding, UI/CSS numbers, generic hex, I-Bus etc.) |
| `synthetic_test_fixture` | **1** | Mearman host-generic test fixture |
| `ambiguous_diagnostic_payload` | **2** | Toyota Techstream `30 06 ff 04/08` prefixes (kept ambiguous, not promoted to executable commands) |
| **Total** | **363** | `UNCLASSIFIED=0` |

**Genuine breakdown by service:** `30`=149, `31`=24, `2E`=21, `2F`=6, `AE`=2, `3B`=18.  
**Genuine breakdown by brand/group:** BMW=164, Hyundai/Kia=14, Suzuki=11, VAZ=7, Renault=4, VAG Haldex=4, GM VIP=3, GM/Opel=2, VAG MQB=2, Toyota Camry=3, Honda=2, FCA=2, Opel Ampera=1.  
**Key parsing decisions recorded:** `bmw_sgbd_service_hex_wp33.json` lines 1094/1102/1110 map to RID `F570`, RID `F596`, DID `5FAF`; BMW SGBD markdown = 111 genuine; bimmer-bridge = 44 genuine + 3 false; node-bmw-ref = false I-Bus; VW MEB CSV = false `0x55` padding; Hyundai GDS XEF = 14 genuine `0x30/0x31/0x3B` frames + 4 ASCII false; VAG Haldex `31 BA 00 0A` genuine; GM VIP `2F 81 80 03`/`31 03 80 30` tested failed/negative; BACCAble `2F 50 11 03 FF` genuine; Opel Antara `3B 6D 80` genuine oil-life 50%; Volta GMLAN `07 AE 3B FF 01 01 01 01` genuine windows; GM simulator `AE 28 03` genuine close. Every record preserves `vehicle_verified:false`, source, license, confidence.

---

## 2. Part B — VAG Pre-SFD1 UDS Findings (`04_vag_pre_sfd1_uds.json`)

### 2.1 Real extracted pre-SFD1 UDS identifiers (gateway/flash/platform)

**J533 MQB gateway** (Continental `3Q0 907 530 xx`, `0x710 → 0x77A`; `perkthefox/mqb_contitool` commit `a1693d28…`, PolyForm NC + Additional Terms):

- **Routines (12):** `31 01 0202` CheckMemory/FBL verifier; `31 01 02 EF 03 10 00` ZDC CheckMemory (poll `31 03 02 EF`; `71 03 02 EF 02 FF FF`=CRC pass); `31 01 0203` CheckProgrammingPreconditions; `31 01 0306` native ICUS0 challenge-response unlock; `31 01 03B0`/`05C7` reset BEM battery stats/fault counters; `31 01 04B5`/`04B6` LIN slave bus test; `31 01 0475` partial networking hold-awake; `31 01 0567` KSCHUTZ CP sync (`10 40` + login 20103); `31 01 0665`/`0691` wake-up line test/forced sleep; `31 01 1027` EOL CAN/LIN transceiver test; `31 01 C001` SWaP FSC activation (strictly 4 bytes, after `2E 3C 01 <171B>`; rejected in `10 03`); `31 01 C002 <4B FeC>` delete FeC.
- **DIDs / services (19):** `2E 04FC/04FE` Production Mode; `2E 0928` Transport Mode; `2E 0600` Long Coding (30 B, preceded by `F198/F199`); `2E 04A3` installation list; `2E 3C01` FSC staging; `2E 02C5` CP container verification; `2E 00BE → 2E 00BD` slave ECU key adaptation; `2E F15A` programming fingerprint (committed to F15B inside `31 01 FF00 01 01`); `2E F1A0/F1A1/F1A4` ZDC passport; reads `22 1F07/1F19` LIN button monitor, `22 3C00` accepted SWaP, `22 3C0A` VCRN.
- **Sessions/security:** `10 40` EOLSession, `10 4F` DevelopmentSession, `27 03/04` Level 3 open login `20103` (`0x00004E87`) or Continental `0xCAFFE012`.

**Simos 8.5 (Audi Q5 3.0T 8R0907551F reference, `oscarmcnulty/vag-ecu-re`, MIT):** 19 readable/write DIDs (`0x2E0/2ED/2EE/2EF/2F9/2FF` readable; whitelist `0x2E1,0x2E2,0x310,0x319,0x444B,0x600,0x927,0x937`, ODX `F198,F19E,F1A2,F1F0,F1F1`; `2E F15A` programming fingerprint); flash routines `31 01 0203`, `31 01 FF00 01 03` (CAL block), `31 01 0202 01 03 00 04 00000000`, `31 01 FF01`; SA2 `27 11/12`; UDS reflash descriptor writes CAL+EEPROM only (no ASW/boot).

**AL551 ZF 8HP TCU (`0x7E1→0x7E9`, MIT):** sequence `10 03 → 04 → 85 02 → 28 03 01 → 10 02 → 27 11/12 SA2 → 31 01 0203 → 31 01 FF00 → 34 22 44 … → 36 → 37 → 31 01 0202 CRC → 31 01 FF01 → 11 01`; routine IDs `0203/FF00/0202/FF01`.

**VW_Flash local mirror (BSD-2-Clause):** routines `0203/FF00/0202/FF01`, `2E F15A`; modules Simos8/10/12/122/16/18/184/1810, DQ250MQB, DQ381, Haldex4Motion. **Scapy VAG map:** 10 generic RIDs (`0202,0203,0317,0366,03E7,045A,0544,0594,FF00,FF01`), not service-target mappings.

**Newly cloned `Switchleg1/SimosTools`** (commit `f99771ceb0442c863601a84a282c6e67e6b311a8`, GPL-3.0): Android Simos logging/calibration tool; `UDSflash.kt` exactly matches `31 01 0203`, `31 01 FF00 01 <BLOCKID>`, `2E F15A <workshopCode>`, `31 01 FF01`, plus PID logging CSVs; **no target EPB/DPF/DSG/TBA/SAS/injector/ABS-bleed routines.**

**Post-SFD1/SFD2 reference (isolated, out-of-scope):** aiduauto.com search-indexed notes mention `31 01 C004/C005/C008/C011/C012`, `C001/C002`, `2E 031D`, `31 01 0543`; not fetched/staged, unknown license, excluded from pre-SFD1 deliverable.

### 2.2 Target function gap table (all `NeedsCapture`)

| Target function | Known public evidence (not raw UDS RID/DID) | Raw RID/DID |
|---|---|---|
| EPB lining change mode | Basic Settings 007 open / 006 close / 010 test / 020 G384; UDS names “Start/End lining change mode”; MQB Login 40168 / fault 721152-C1011 | **none** |
| DPF service regen | Coding-II `21295` (PD/PPD), `10016` (V6/V8 TDI); Basic Settings “Regeneration while Standing”; Adaptation “Regeneration while Driving”=1; local labels L03 `21295`, L04 `30605`, A012 ash=0; read DIDs `1ABE,2609,1ABA,1AD4,1AC3,1AC9,11B2,10F9` | **none** |
| SRI/WIV/ESI reset | KWP channels 02/40-45, J285 A2/A40-A49; UDS `IDE00342/IDE03349/IDE03351/IDE03352` | **none** |
| Throttle Body Alignment | Group 060 (098 cable), UDS `IDE00754`; label files 060/062/063 | **none** |
| G85/SAS calibration | MQB Login 19249 + `MAS00815`; MK70/MK60/40168 Group 060 (old 001); Audi 16-Steering Wheel 40168 Group 001 | **none** |
| DSG DQ200/0AM basic setting | Group 011.1 oil temp; Group 060; success 254\|0\|0 | **none** |
| DSG DQ250/02E | Groups 019,060,061,062/067,068,065,063,069; 0BH/0BT `IDE02903`; 0B5 named basic settings | **none** |
| Injector IMA/ISA/PD | Login 27971; 1.2 TDI CFWA 20-char→hex example; V6 channels 071-076; PD label A082-A085 | **none** |
| ABS bleed / ESP resets | ESP-A/F label Basic Settings Group 001 bleed; groups 040/060/063/066/069/093 | **none** |

---

## 3. Part C — Ford Service Hex (`05_ford_service_hex.json`)

### 3.1 Module address corrections

- **ABS = `0x760 → 0x768`** (HS-CAN, present in maintainer FORScan log + `.ab`).
- **PDM = `0x741 → 0x749`** — **the existing `erdesigns` Ford `epb_*` catalog rows on `0x749` are wrong/quarantined** (`epb_*` RIDs `0x0320..0x0323`, `0x0238..0x023A`).
- **PBM (Park Brake Control Module) = `0x756 → 0x75E`** — `0x756` TX confirmed via FORScan profile part `FL34-2C496-AK` + Ford `.ab` NODEID 756; RX `0x75E` is assumed +8 (`Unverified`), bus unverified.
- Verified/community addresses also recorded for PCM `7E0/7E8`, BCM `726/72E`, IPC `720/728`, PSCM `730/738`, TCM `7E1/7E9` (unverified), etc.

### 3.2 Actual hex / read DIDs / procedures

- **BMS reset (community, BCM `0x726`):** `10 03 → 31 01 20 1A → wait 15 s → 10 01`. New fully charged battery, charger disconnected (Ford TSB), KOEO, doors closed; tool-free: KOEO, flash high beams 5× ending off within 10 s, brake pedal 3×, battery lamp flashes 3×. Does not set battery type (check As-Built `726-04-01/726-05-01`).
- **ABS read DID:** `760 22 2B00` Parking Brake state (community web reference; exact forum URL not captured/staged; unverified).
- **Mondeo Mk4 2.0 TDCi DPF read DIDs (community-verified owner logs / matches FORScan):** `FD89` avg km between regens `(A*256+B)/10`; `FD8A` km since completed regen (`62FD8A0573`=139.5 km); `FD88` km since regen attempt (`62FD880410`=104.0 km); `FD87` failed regen count; `09E2` DPF differential pressure signed16/80 kPa (scale approximate).
- **Other read PIDs:** `22 05 79` DPF soot load, `22 05 08` soot in oil, `22 04 2C` DPF soot, `22 FD 8A`, `22 05 4B` oil life remaining, BCM TPMS `726:2813-2816` (maintainer-verified 2017 F-150), `726:4027` battery age.
- **EPB maintenance mode (Ford official manual mirror `mondeoclub.ru`):** entry = KOEO, hold accelerator fully + hold EPB RELEASE (down), cycle OFF→ON within 5 s → cluster Maintenance Mode/amber lamp; exit = KOEO, hold accelerator + EPB APPLY (up), OFF→ON within 5 s.
- **FORScan fixtures confirm tool menus** (no raw frames): `PBM Enter/Exit Electric Parking Brake Maintenance Mode`, `PBM Module Reboot`, `PBM Apply and Release calibration ('Assembly Test')`; FORScan/IDS also expose DPF static regen and DPS6 Clutch Adaptive Learning (4 reported routines: TR sensor learn/verify, shift drum learn, clutch adaptive learn), plus 6F35 adaptive learning coverage. Preconditions/TSB phases documented.
- **Oil life reset:** manual tool-free accelerator+brake hold ~3 s → progress, ~25 s → complete; read PID `22 05 4B`. Unverified `erdesigns` candidates `0x020A/0x021F/0x02BB/0x0301` quarantined.
- **Raw target RIDs/DIDs:** none public for PBM EPB maintenance, PCM DPF static regen, DPS6/6F35 adaptive learning, ABS bleed, SAS calibration, IQA write (`DE05` is as-built naming only), oil reset → **all `NeedsCapture`**. Existing `erdesigns` DPF/epb/oil routines quarantined (wrong address or unverified).

---

## 4. Part D — Opel / PSA Pre-SGW (`06_opel_psa_pre_sgw.json`)

### 4.1 Platforms & scope distinction

PSA-RE (`prototux/PSA-RE`, commit `b4f092cdd1f8001bb20d1d11861ddaf6c6c76ef2`, Apache-2.0) local parsed data covers:

- **Opel AEE2010.ev:** Corsa F/Corsa-e/Mokka B (`P2`), Grandland X (`P8`), Crossland X (`A88`), Combo (`K9`), Vivaro C/Zafira Life (`K0`).
- **Opel AEE2004.ev:** EDC17C60; **AEE2010.full:** DCM62 (Opel K0/P8 mapping).
- **FIAT.full reference only (NOT Opel passenger cars):** X250/X250FL Ducato III (`DCM62_F`, `SID208`, `EDC17CP52/UDS`) and MCV Fiorino/Qubo (`HDI_8DF2/8DF3/9DF`, `BVMP_MTA`). `BVMP_MTA` is Fiat Dualogic/MTA, **not** Opel Easytronic.

### 4.2 Extracted routines — 76 records

| Model | Count | Key routine content |
|---|---:|---|
| `CMM_DCM71` (Opel AEE2010.ev K0/P8) | 11 | `01-03` low-pressure pump tests; `DF03/DF05/DFAD/DFDC/DFDE` unnamed actuator tests; `DF77/DF78` diesel injector return test (engine running); `DFAE` steering wheel angle sensor calibration |
| `CMM_MD1CS003` (A88/K0/K9/P2/P8) | 10 | `01-03` low-pressure pump tests; `DF03/DF05/DFAD/DFDC/DFDE`; `DF24` stop; `DFAE` SAS calibration |
| `EDC17C60` (A88/K0/K9/P8) | 8 | `01-03` LP pump; `B3` SAS calibration (result text explicitly steering wheel angle sensor calibrated); `DF03/DF05/DFAC/DFAE` |
| `DCM62` (AEE2010.full; Opel K0/P8 shared) | 12 | `01` fuel flow regulator test; `02/03` injector 1 control test; `B3` SAS calibration; `DD02`, `DF03`, `DF05`, `DF24` zero reset, `DF51` EGR/air hose test, `DFAC`, `DFAE`, `DFFA` |
| `DCM62_F` (FIAT.full X250FL Ducato ref) | 5 | **`0x01` Particle filter regeneration**; `02/03` diesel injector control; `0824`, `F001` unnamed status |
| `ESP90` (Opel AEE2010.ev) | 18 | `02/03/DF00` SAS calibration; `0401/DF06` EPB auto-apply reactivation; `DF01` longitudinal accel calibration; `DF05` brake bleeding; `DF09` apply/`DF0E` release motorized calipers; `DF13` EPB first activation; `DF14/DF15/DF20/DF21/DF23/DF25` caliper/EPB replacement; `DF16` recirculation pump; `0600` ESP memory defrag |
| `ESP90_F` (FIAT.full MCV/X250FL ref) | 4 | `0206/0208/0212/0214` unnamed |
| `BVMP_MTA` (FIAT.full MCV ref) | 8 | `0201-0205`, `0208`, `0210`, `0212` unnamed actuator/operation routines |

### 4.3 DPF / AdBlue / oil / injector read DIDs — 522 records

Full parsed records in `dpf_adblue_read_dids` and `dcm62_f_injector_ima_codes` / `dcm62_injector_code_dids`. Counts: DCM62_F=51, DCM62=62, CMM_DCM71=62, CMM_MD1CS003=100, EDC17C60=66, plus Fiat reference rows EDC17CP52_UDS=34, HDI_8DF2=30, HDI_8DF3=33, HDI_9DF=36, SID208=48.

Representative identifiers: DCM62 `D501-D504` injector code 1-4 read-write, `D513/D517` urea distance/volume, `D518/D519/D520/D521/D526` DPF offset/distance/status/soot; DCM71/MD1CS003 `D513-D568` analogous DPF/SCR/oil DIDs; EDC17C60 `D501-D504` injectors, `D513-D543` urea/DPF/SCR/oil; DCM62_F `0x0200-0204` injector/data records, `0x0213-0249` DPF/urea/oil/injector; FIAT/SID208/HDI rows include `18E4` soot load, `18DE` upstream temp, `3807` distance since regen, `3829-382C` IMA codes.

### 4.4 Easytronic (MTA) — blocked

Only **procedure names** reported (OP-COM/Tech2; diagnostdata.com Meriva A, car-auto-repair.com, Drive2 RU, motor-talk.de): `Bleed Clutch Hydraulic`, `Touch Point Adaptation`, `Learn Gearbox Parameters`, `Clutch Test`, hydraulic fill; reported DTCs `P1734/P1735` (generic SQLite DTC meanings belong to other brands/systems and are **not** confirmed Easytronic meanings). No raw `$AE`/`$31`/`$2F` hex. Local `data/gm/wp19_deep_hunt/opencom` has no MTA/Easytronic commands; `chrismin13/opcom-linux` was `NEW_URL` but not cloned. **Status: NeedsCapture (live Tech2/OP-COM trace).**

---

## 5. Part E — Alfa Romeo / Jeep Shared FCA Routines + PROXI (`07_fca_alfa_jeep_shared_routines.json`)

### 5.1 Local baseline & model/ECU matrix

- SQLite: `alfaromeo` routines **0**, proxi **63** (all Giulia 952/Stelvio 949 rows); `jeep` routines **0**, proxi **5** (Renegade BU); `fiat` routines **746**, proxi **752**; `stellantis` routines **327**, proxi **3000**.
- MES `supported_vehicles.json` confirms target systems:
  - **Giulietta 1.6/2.0 JTDm:** EDC16C39 / EDC17C49 / EDC17C69, Urea/AdBlue dosing module Continental, DDCT CFC8TDF/CFC8TDW, Continental MK100EC/MK60EC ABS, Marelli Body Computer 940, PROXI Alignment.
  - **MiTo 1.3 JTD:** Marelli 6F3 / 8DF / 8F3 / 9DF, Bosch ABS 8 ESP, Delphi Body Computer 955, PROXI Alignment. MiTo TwinAir/MultiAir: IAW 8GSF/8GSW, 5SF9, 8GMF/8GMK/9GF, Me7.9.10/Me17.3.0.
  - **159:** EDC16C39 CF4/CF5, MeD17.3.1/MeD7.6.1/MeD7.6.2, AISIN AF40-6, CFC300 Selespeed, TRW Lucas ABS/ESP, Body Computer Marelli 939, PROXI Alignment.
  - **Renegade BU:** EDC17C69, Urea dosing Continental, CFC8TDW, ZF 9HP48, **TRW ABS/ESP/EPB**, TRW EPS, Aptiv/Marelli BCM, PROXI (Aptiv/BU).
  - **Compass MP:** EDC17C69 CF6+, Urea dosing Continental, CFC8TDW, ZF 9HP48/948TE, **Continental ABS/ESP/EPB**, TRW EPS, Marelli BCM, PROXI (MP).

### 5.2 Shared routine family mappings (all `vehicle_verified:false`)

- **EDC16C39 (Alfa 159 1.9/2.0/2.4 JTDm + Giulietta 1.6/2.0 JTDm; Fiat X250 reference):** 9 PSA-RE routines (`0x04,09,0C,0D,0E,0F,10,11,19`, mostly `ROUTINE_xx` placeholders), IMA LID `B2-B5` 7-byte per injector + `B7` 28-byte block, DPF/oil read LIDs `CF,D4,DF,E1,E5,EE`. Confidence: same ECU family/protocol (KWP2000 `0x21/0x3B`), model-specific calibration unverified.
- **Marelli 8DF/8F3/9DF family (MiTo 1.3 JTD; 500X/Tipo 1.3; MCV HDI_8DF2/8DF3/9DF reference):** 39 routine records (`0204-0209,0213-0219,0225,0227,0235,0240,0260,0266,0267` mostly placeholders); IMA read/write DIDs `3829-382C` (9 bytes) + `382F` 36 bytes (9DF); DPF reads `18DE/18DF/18E2/18E3/18E4/18E5/3806/3807/3809`, oil `380C/380E/3810/3811/3813`. Family naming match only; exact ECU part/SW equivalence unproven. Named forced regen `0x4059` exists only on FIAT SID208 (Ducato), **do not** apply to 9DF/MiTo.
- **EDC17C69 (Giulietta 1.6/2.0 JTDm; Renegade 1.6/2.0 MJT; Compass 1.6/2.0 MJT):** **no local routine/DID extracts** (MES support only). Needs live/OEM trace.
- **FCA 29-bit UDS reference (Giulia/Stelvio MM10JA/BACCAble):** ECM `18DA10F1/18DAF110`, TCM `18DA18F1/18DAF118`, ABS `18DA28F1/18DAF128`, BCM `18DA40F1/18DAF140`, IPC `18DA60F1/18DAF160`, RFHUB `18DAC7F1/18DAF1C7`; read DIDs `22 18E4` DPF clogging %, `22 18DE` DPF EGT, `22 380B` regen progress, `22 3807/3923/3924` distance since regen, `22 18A4` total regens, `22 3813` oil degradation; IPC seatbelt chime `2F 55A0 03 <state>`; ECM fuel pump force `2F 50 11 03 FF` after MM10JA `27` Level 1 (test vector seed `90987E36`→key `4CA446E7`; not applicable to EDC17C69). Generic/community, model-specific verification required.
- **ABS/ESP/EPB, DDCT CFC8TDW/TDF, ZF 9HP48/948TE, IAW 8GMK/9GF/GPEC:** tool coverage lists only; no raw public routine bytes in local corpus.

### 5.3 PROXI mappings

- **Renegade/500X/Tipo family (pre-SGW candidate 2015-2017 Renegade; 2018+ may be SGW-gated):** byte 1 header `33 38 33` ‘383’; byte 68 bit5 AHB `0x89→0xA9`; byte 133 bit4 AHB menu `0x42→0x52`; byte 123 bit1 FM2 `0x97→0x95` (MY2018 Renegade, snippet/login-gated source), bit6 NAVI REPEAT `0x95→0xD5`; byte 107 market `02 USA/05 UK/07 EU`; byte 115 USB hub `02/10/15`. 5 WP34 `jeep` rows + 2 shared Fiat rows applicable to Renegade (6 distinct byte indices).
- **MiTo:** only legacy byte 51 City/Sport (`0x81`/`0x91`, Grande Punto/Abarth/MiTo) — partial, conflict with Fiat 500 RVC byte51 `0x20`.
- **Compass MP:** **0** public byte-offset entries; only MES alignment procedure support. **Giulietta:** **0** byte-offset entries (MES A3 CAN Setup / PROXI Alignment). **159:** **0** entries (MES Marelli 939 PROXI Alignment).
- **Giulia 952 / Stelvio 949 reference (33 WP34 rows):** FCA PROXI architecture reference only (late 2018+ SGW-gated), not pre-SGW target; includes byte 58 comfort windows, 74 easy entry/coupons, 88 DNA, 112/114/121 audio, 159/202 TSR, 166 HAS/lane assist etc. (full values in WP34 deduped JSON).
- **PROXI flow:** BCM `18DA40F1/18DAF140`, `10 03` → `22 2001/2002` read master array → `27` security (SGW required on 2018+, BCM seed-key not open) → `2E 2001/2002` write → `31 01 <alignment RID>` + per-node sync (alignment RID **NeedsCapture**). Legacy B-CAN handshake from `initproxi.c`: `0x0E094021#000A` boot status, `0x1E114003` poll, `0x1E114021#<payload>` echo, `0x0E094003` keepalive. `erdesigns` `witech_proxi_align` `0x0F02` is quarantined/unverified.

---

## 6. Part B–E Blocked Gaps (Honest `NeedsCapture` / Blocked List)

| Area | Missing raw data | Reason / next step |
|---|---|---|
| VAG pre-SFD1 target functions | EPB, DPF regen, SRI/WIV, TBA, G85/SAS, DSG DQ200/DQ250, injector IMA, ABS bleed `31`/`2E` IDs | Public sources give VCDS labels/groups/logins only; need ODIS/OBDeleven/VCDS CAN capture or licensed ODX/ROD |
| Ford | PBM EPB maintenance RID, PCM DPF static regen RID, DPS6/6F35 adaptive frames, IQA/oil reset verified capture, ABS bleed/SAS | FORScan/IDS menu coverage only; PBM RX 0x75E unverified; need bench capture |
| Opel/PSA | DCM71/MD1CS003/EDC17C60/DCM62 named DPF forced regen / AdBlue service routines; Easytronic MTA raw hex; DCM71/MD1CS003 injector coding | PSA-RE names are placeholders or absent; Easytronic only OP-COM/Tech2 procedure names; need live Tech2/DiagBox trace |
| Alfa/Jeep | EDC17C69/9DF/8DF target routine/DID maps; Compass byte PROXI map; Giulietta/159 full PROXI; BCM alignment RID/seed-key | Only Fiat Ducato/Fiorino reference maps and MES coverage exist; 2018+ SGW requires authorized authentication, never bypass |

---

## 7. URL Ledger & Dead-End Summary (`08_url_ledger_and_dead_ends.json`)

- **New URL checked & cloned:** `https://github.com/Switchleg1/SimosTools` → commit `f99771ce…`, GPL-3.0, saved under `data/staged/wp35_euro_core/downloads/SimosTools`.
- **New URLs — clone failed (dead end):** `https://github.com/dspl1236/VAG-CP-Docs` and `https://github.com/dspl1236/vag-tcu-tools` (`Repository not found`).
- **New URLs — not fetched:** `airbagi/ODIS_REBUILD` (tool-only), `chrismin13/opcom-linux`, `CAZE7/CAZE7.github.io` (VAG not FCA).
- **SKIP (already scanned/local, no re-fetch):** `dflow81/vag-diag` (`CHECKED_NO_DATA`), `ConnorHowell/vag-uds-ids`, `oscarmcnulty/vag-ecu-re`, `perkthefox/mqb_contitool`, `SaulGoodman1337/Golf7_GTD_Torque_Custom_PIDS`, `bri3d/VW_Flash`, `bri3d/mcd-diag-rs`, `TimKritikos/opencom`, `ghostdev137/ford-pscm-re` (`CHECKED_NO_DATA`), `BorisYurinov/mondeo-mk4-tdci-obd`.
- **References cited in local corpus (not re-fetched):** `wilcox101-maker/Open-Source-OBDII-Scan-Tool`, `prototux/PSA-RE`, `gaucho1978/BACCAble`, Ford TSB/forum URLs from `SERVICE-PROCEDURES.md`, WP34 Giulia/Renegade/Tipo PROXI URLs, `mondeoclub.ru` manual mirror (exact PDF URL not stored), aiduauto.com post-SFD1 (search snippet only).
- **Gated/rejected:** forumfree login/Turnstile and mhhauto/login/403 pages were not bypassed; only indexed snippets/local copies reused.
- **`url_ledger.py sync` NOT run** (SQLite writes forbidden). Next approved pass must add the 6 NEW_URL rows and register `SimosTools` as `DOWNLOADED_TOOL_OR_REF` (0 SQLite rows expected) in `tools/url_ledger_tool_refs.json`.

---

## 8. Output Files (Sizes / SHA-256)

| File (`data/staged/wp35_euro_core/extracted/`) | Bytes | SHA-256 |
|---|---:|---|
| `00_manifest.json` | 13,754 | (manifest; self-hash omitted) |
| `01_uncovered_363_classified.json` | 197,428 | `de9d7155e66e72563045f45baa97c097452387f68f82f62f37eeebbf51e93f99` |
| `02_uncovered_genuine_commands.json` | 199,380 | `2626e39d712a88246c68bbb557246637523cbfe5b3375852ce3e02fabb77704b` |
| `03_uncovered_false_positives_and_ambiguous.json` | 79,149 | `406e828b9dfa5e73014e320020699b7c6ecf869892e058d9981264a7628016a9` |
| `04_vag_pre_sfd1_uds.json` | 71,904 | `235b3de6d2a385664ebe638f4bd0e3a28ef69507bb9ead00c01d2c358bd503b2` |
| `05_ford_service_hex.json` | 27,434 | `fbaa9fecb732c2bf9065fd99bea11a1d074e77dbbb4769a89283da816fd57017` |
| `06_opel_psa_pre_sgw.json` | 606,039 | `2df40b00b12ca72ad8d2ff260312ba6746f8ff8c805b89682f28583001756990` |
| `07_fca_alfa_jeep_shared_routines.json` | 142,218 | `9ac4c568c3790220026ab71d16b2faebcf18fb5a101ca9004bced4f50b670169` |
| `08_url_ledger_and_dead_ends.json` | 21,117 | `5cac21042d3483017b44891ad4e1f73d109a00ba2056ca559321c2d64ca9ebc5` |

---

## 9. Next Import / Integration Checklist (Not Performed)

1. Review and (if approved) import Part A genuine commands (`02_…`) into `routines` with provenance/license/confidence and `vehicle_verified=false`; keep false/ambiguous out of diagnostic tables.
2. Import selected high-confidence records: Ford BMS reset (`BCM 0x726: 10 03 → 31 01 20 1A → 15 s → 10 01`), PBM address correction/quarantine, Mondeo Mk4 DPF read DIDs; FCA shared PROXI rows and Renegade rows; PSA-RE routines/DIDs with placeholders clearly marked; VAG J533/Simos/AL551 gateway/flash IDs as flash/gateway routines, not service-function claims.
3. Add `08_url_ledger_and_dead_ends.json` rows to `web_url_ledger`, mark `SimosTools` `DOWNLOADED_TOOL_OR_REF`, then run `python3 tools/url_ledger.py sync --strict`.
4. Run `tools/data_inventory.py --strict`, `tools/sync_data.py --strict`, `tools/test_unified_sqlite.py`, `cargo test/clippy` in an approved implementation pass (not this research-only pass).
5. Hardware/bench verification remains mandatory for every routine/PROXI write; never weaken `SafetyMode::RealReadOnly`/MCP read-only or bypass SGW/paywall/login gates.

**Honesty note:** This pass adds real extracted identifiers only where a concrete local/public source existed. All target-service-function gaps above are explicitly recorded as `NeedsCapture`/blocked rather than guessed. Software/schema consistency is not ECU firmware or real-vehicle verification; all records remain `vehicle_verified: false`.
