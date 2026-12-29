# WP34 Deep Hunt — Hyundai / Kia (HKMC) Coding Gap & Turkey v1.0 Service Routines

**Date:** 2026-12-28  
**Mode:** research-only — no `.rs` edits, no `openlaunch_unified.sqlite` edits, no `git commit`/`push`; every new record/JSON keeps `vehicle_verified: false`.  
**Target models:** Hyundai i20, i30, Accent Blue, Elantra, Tucson, Kona, Santa Fe, Ioniq; Kia Rio, Ceed, Sportage, Stonic, Picanto, Cerato, Niro, EV6.  
**Evidence tier:** Verify (Tier 2): local SQLite read-only + full local `gds4all` XML extraction + multi-language web sweep with `url_ledger.py check` before every fetch/clone.  
**Staged payloads:** `/home/kemal/Desktop/openlaunch-tr/data/staged/wp34_hkmc_coding/` (gitignored) — 60 raw files, 16 extracted JSONs, 3 kept small repo subsets, 243 files / 125,000,708 bytes (`manifest.json` has per-file SHA-256/source/license).  
**Full structured extracts:** `data/staged/wp34_hkmc_coding/extracted/` (all items below are linked by filename; all have `vehicle_verified: false`).

---

## 0. Executive Summary

1. **SQLite coding gap confirmed (read-only):** `proxi_coding` rows for `hyundai = 0`, `kia = 0`, `genesis = 0`. The only HM-group coding rows are **32 `coding_block` rows under brand `hmg`** (`E100:IPM_GENERAL` … `E11F:V2L_V2G`) from the proprietary ERDesigns Delphi-OBD catalog (`data/global/erdesigns-delphi-obd/catalogs/hmg.json`, Delphi-OBD Proprietary License 1.0, own schema `verified: false`, no OEM source listed in `SOURCES.md`). They are **unverified vendor metadata**, not OEM-verified bytes; report `local_sqlite_hkmc_coverage.json` records them separately instead of mislabelling as Hyundai/Kia.
2. **Big local gap found and extracted — `gds4all/decrypted_xef/add-ENG.xml` was never decoded into labels.** All **7,923 `gds4all_addfunction` rows** (HME/KME 2004–2011 GDS XML, local only) map to **393 English labels + Turkish translations** in `ADD-ENG.xml`/`ADD-TUR.xml`. WP34 decoded **7,918 rows 1:1 to exact XML files** (5 edge rows: `addpath.xml` + 4 malformed/empty-attribute rows), producing **6,643 unique routine signatures** and **2,379 high-value detailed routines** with exact GDS request/response bytes, TX/RX CAN IDs, step messages and preconditions.
3. **Local exact KWP2000/KWP-CAN service routines recovered (not previously named/listed):** variant coding (`0x3B` writes + `0x27`/`0x30`/`0x31` steps), BCM user-option coding templates (`0x3B A0 …`), ABS/HCU air bleed (`0x30 F0/F1`), CPF/DPF service regeneration (`0x31 35 01/03/02`, `0x27 01/02`, `0x21 03/09/94/1E`), SAS calibration (`0x31 01 00 00/FF`; MANDO ESP+MDPS `0x27 01` + `0x11 01`), Delphi diesel injector writing (16/20-char placeholder), adaptive/TCU resets (`0x31 60 00 00 01`, `0x30 B0 04/E2/EC`), and ACU variant coding (`0x3B 40`/`0x3B 41`/`0x2E F101`).
4. **Modern (2018+) raw bytes are still an explicit gap:** no public GitHub/GitLab/Codeberg/Gist/forum/PDF source publishes raw UDS `0x2E`/`0x3B` coding payloads, DIDs, seed-key algorithms or `0x31` RIDs for 2018+ HKMC. 2018+ CGW/SGW/ICU gates coding (`0x2E`), routines (`0x31`) and IO control (`0x2F`) with `NRC 0x33 securityAccessDenied` unless a certified OEM session/tool is used.
5. **High-value exact modern-adjacent values found & verified in public OEM/third-party sources:**
   - **Kia EV6 (CV) 23MY ACU 4-byte ASCII EOL table — 17 rows** (official Kia Diagnostics Support article, DTC B176200; e.g., `95910-CV000 CV01 → 95910-CV050 CV81`; one incomplete source entry `CV02 → G*`).
   - **Kia Sorento (MQ4) 2023 ACU manual code `R502 → R503`** (official Kia support article).
   - **Observed cluster EOL TPMS toggle examples:** 16-bit `1C40→1840` (Kia Optima JF 2019, DAP4CS), `FF68→FB68` (Genesis G80 RG3 2020, CAN-CODER L2), `5C40→5840` (Kia Sorento MQ4 2021, CAN-CODER L2) — all `XOR 0x0400`; 32-bit `54CC0800→50CC0800` (Hyundai Tucson NX4 / Staria 2021) — `XOR 0x04000000`; Denso 2021 32-bit read bug `1C44AAAA` (meaningful `1C44`).
   - Official TSB procedures/passwords: `FR_CMR` front camera variant coding/calibration + 7 manual-mode passwords; `7DCT` DCT Learning Function + 5 TCU manual-mode passwords; cluster manual-mode password tables; SAS reset/calibration; Genesis G80 navigation variant coding applied-values table.
   - Tool coverage confirmation only (no bytes): NEXPEAK K1 Hyundai/Kia V18.3 function lists (772/900 pages; 27,895/14,146 rows) and G-Scan 2026.11 support lists (Kia 561 / Hyundai 1,684 parsed system-item pairs) confirm oil-life reset, DPF/GPF service regeneration, injector data, BMS SOC/SOH calibration, clutch learning, EPB, SAS, ABS bleed and variant coding exist in OEM-equivalent tool menus.
6. **Staged files are gitignored only.** Full redacted reports: `docs/WP34_HUNT_HYUNDAI_KIA_CODING.md`; per-file hashes in `data/staged/wp34_hkmc_coding/manifest.json`. New URLs are recorded in `extracted/hkmc_web_findings_and_dead_ends.json` for a later `python3 tools/url_ledger.py sync --strict` run by an implementation agent (not run here because it writes SQLite).

---

## 1. Phase 1 — Local Audit (read-only SQLite + local `data/`)

### 1.1 SQLite brand counts (`local_sqlite_hkmc_coverage.json`)

| Table | hyundai | kia | genesis | hmg | generic |
|---|---:|---:|---:|---:|---:|
| `dtcs` | 8,836 | 838 | 0 | 103 | 74,947 |
| `dids_pids` | 55,341 | 33,381 | 6,454 | 2,733 | 8,725 |
| `proxi_coding` | **0** | **0** | **0** | **32** | 137 |
| `ecus` | 5,222 | 1,288 | 13 | 143 | 6,025 |
| `routines` | 27,038 | 5,664 | 0 | 290 | 3,235 |
| `can_messages` | 3,396 | 403 | 44 | 0 | 30,687 |
| `seedkey_refs` | 3 | 0 | 0 | 6 | 38 |
| `ecu_topology` | 160 | 81 | 40 | 0 | 62 |
| `manuals` | 40 | 12 | 0 | 0 | 1,314 |

- `gds4all_addfunction` rows: **7,923 total** — Hyundai 6,583 + Kia 1,340? (exact per-kind: `gds4all_actuationtest` Hyundai 20,455 / Kia 4,324; `gds4all_addfunction` Hyundai 6,583 / Kia 1,340; total routines under gds4all = 32,702). **All 7,923 addfunction rows have ADD-ENG labels**; previous DB names were generic (`GDS4ALL addfunction <FILE> <index>`).
- **HMG `proxi_coding` 32 rows** identifiers: `E100:IPM_GENERAL`, `E101:DOOR_EXTENDED`, `E102:ALARM_ZONES`, `E103:MATRIX_LED_FEATURES`, `E104:PIXEL_TAILLIGHT`, `E105:ADAS_LANE_EXTENDED`, `E106:SCC_EXTENDED`, `E107:FCA_EXTENDED`, `E108:BCA_RCCA`, `E109:FATC_FEATURES`, `E10A:EV_CHARGE_FEATURES`, `E10B:N_FEATURES`, `E10C:N_EXHAUST`, `E10D:CCNC_FEATURES`, `E10E:IC_FEATURES`, `E10F:SMK_UWB`, `E110:TRAILER`, `E111:HTRAC_CHASSIS`, `E112:ERGO_MOTION`, `E113:SLIDING_DOOR`, `E114:PANORAMIC_ROOF`, `E115:HEAD_UP_DISPLAY`, `E116:WIRELESS_CHARGING`, `E117:DAW`, `E118:OTA_FEATURES`, `E119:CRYPTO`, `E11A:BLUELINK_KIA_CONNECT`, `E11B:FRUNK`, `E11C:TOW_HITCH`, `E11D:FRAGRANCE`, `E11E:FINGERPRINT_FACE`, `E11F:V2L_V2G`. Source `data/global/erdesigns-delphi-obd/catalogs/hmg.json` (commit local; upstream `erdesigns-eu/Delphi-OBD`, proprietary license). Do not treat as OEM verified.
- Local `data/hyundai` audited: `gds4all` (2,981 XML / 208 MB), `obdb`, `opendbc` (incl. `hyundai_canfd.dbc`), `caruspex`, `elantra-cn7-pids`, `ioniq5-torque-pids`, `jejusoul-hkmc-evs`, `pids`, `refs`, `wp18/wp23/wp24_deep_hunt`, `dtc`. Local `data/ev` audited: `ovms-vehicles`, `dalathegreat-ev-canlogs`, `evdash`, `iternio-ev-obd-pids`, `vcu/obd` refs; local `data/staged` WP19/22/23/24/28/29/32/33 directories audited. No additional HKMC coding/DID payloads were found beyond `gds4all` and the HMG catalog; DBC/PID corpora are read-only data, not coding/routines.

### 1.2 `gds4all` decoded labels and coverage (`gds4all_*` JSONs)

| Metric | Count |
|---|---:|
| ADD-ENG addfunction labels | **393** (ADD-TUR translations merged; most TR missing so EN fallback) |
| Module XML files parsed | 2,927 (0 parse errors; `KindOfVehicles.xml` euc-kr skipped) |
| XML addfunction rows | **7,922** |
| DB `gds4all_addfunction` rows | **7,923** |
| Rows matched 1:1 to XML by file+index+desc | **7,918** (5 edge: `ADDPATH#ADD0001` from `addpath.xml` + `AM03G0#ADD0001`, `ABS1N0#ADD0001`, `ABS1G0#ADD0001`, `PAS1G0#ADD0002` malformed/empty attributes) |
| Unique routine signatures (clean systemid+index+desc) | **6,643** |
| High-value full-step records (non-copy modules) | **2,379** |
| Category counts (unique signatures) | test_actuator 2,613; other 2,009; security_key 626; injector 552; calibration_init 544; adaptive_learning 478; variant_coding 408; vin_tpms 177; abs_bleed 111; sas_steering 63; brake_abs_esp 23; dpf_cpf_regen 17; unlabeled 5; epb 4 |

Relevant label keys with zero module implementations (gaps):
`61 HCU Air Bleeding Mode` (0 rows; other HCU bleed keys 5/65/86/112 exist), `220 ASP - Decalibration` (0), `221 VCM Learning` (0), `222 SAT Learning Mode` (0), `412 Excessive Regeneration Rese` (0), `438 HCU_Inclinometer` (0), `439 Resolver Calibration` (0), `461 SAS Calibration(Inline)` (0), `463 LUK DCT AS Manual Learning` (0), `509 CUBIS Variant Coding` (0), `302000 Maintenance` (0), `313000 Maintenance Data Change` (0). **No ADD-ENG label at all for BMS/battery/hybrid/MCU** (grep `bms|battery|hybrid|drive motor|mcu` = 0).

### 1.3 Target-model mapping (`gds4all_target_model_mapping.json`, vehiclesdata 2000–2011)

| Target | ECU codes | vehicle rows | routine signatures |
|---|---:|---:|---:|
| Hyundai i20 | 15 | 122 | 137 |
| Hyundai i30 | 32 | 305 | 402 |
| Hyundai Accent Blue / Accent (LC/MC/HC/RB) | 79 | 716 | 339 |
| Hyundai Elantra (HD/MD/AD/CN7) | 84 | 816 | 467 |
| Hyundai Tucson (JM/LM/TL/NX4) | 62 | 414 | 589 |
| Hyundai Kona | 0 | 0 | 0 |
| Hyundai Santa Fe (SM/CM/DM/TM) | 83 | 690 | 844 |
| Hyundai Ioniq | 0 | 0 | 0 |
| Kia Rio (JB/FB/YB) | 37 | 406 | 155 |
| Kia Ceed (ED/JD/CD) | 28 | 300 | 347 |
| Kia Sportage (KM/SL/QL/NQ5) | 85 | 656 | 320 |
| Kia Stonic | 0 | 0 | 0 |
| Kia Picanto (SA/JA) | 25 | 212 | 157 |
| Kia Cerato (TD/LD/BD) | 58 | 281 | 372 |
| Kia Niro / EV6 | 0 | 0 | 0 |

`gds4all` covers first-generation Turkey models (i20 PB, i30 FD, Accent LC/MC, Elantra HD, Tucson JM/LM, Santa Fe SM/CM, Rio JB, Ceed ED, Sportage KM, Picanto SA, Cerato TD). Kona/Ioniq/Stonic/Niro/EV6 have no `vehiclesdata` entries (post-2011).

### 1.4 Exact local service routines (`hkmc_selected_service_hex.json` = 48 selected modules; full 2,379 in `gds4all_high_value_service_routines.json`)

Transport note: CAN KWP2000/UDS frames begin with 11-bit CAN IDs: `07D1` request / `07D9` response (ABS/ESP), `07E0`/`07E8` (ECM; some responses list `07EF`), `07E7`/`07EF` (certain diesel ECUs), `071A`/`071B` (airbag), `07D2`/`07DA` (gateway/ABS?), `07D4`/`07DC` (MDPS), `07D0`/`07D8` (SCC). K-line/KWP2000 headers `8020F1…`/`8028F1…`/`8040F1…`/`8211F1…`/`8B11F1…` use target byte after format byte and tester `F1`. **All `XXXXXXXX`, `####`, `$$`, `X1..Xn`, `CS` are placeholders from GDS XML (seed-key, VIN, 4-byte ACU code, injector code, option bytes, checksum) — never bypassed/filled.**

#### 1.4.1 Variant coding / EOL / BCM option coding — exact bytes

| Module / vehicle | TX → RX | Exact GDS requests (step: raw hex) |
|---|---|---|
| `LMABG0` Variant Coding (key 69), Hyundai Tucson/ix35 LM 2011 ESP | `0x7D1 → 0x7D9` (+ K-line fallback `80 20 F1`) | `2: 07D1021090` (`10 90`), `2: 07D1033B04FF` (`3B 04 FF`), `3/7: 07D1023E00` (`3E 00`), `5: 07D10418004000` (`18 00 40 00`), `9: 07D1021090`, `6/8: 07D103144000` (`31 44 00 00`), `10: 8020F103301E2002`, `12: 07D10120` (`01 20` = KWP stopDiagnosticSession). Expected positives `50/7B/7E/58/54/70/60`. |
| `ESP4G0` Variant Coding (69), Hyundai i20 PB 2010 | `0x7D1 → 0x7D9` | `07D1021090`, `07D1033B04FF`, `07D1023E00`, `07D1041800FF00`, `07D1021081`, `07D103144000`, `07D1023E00`, `07D10120` |
| `ESP2G0` i30 FD 2011 / `ESP7G0` Santa Fe CM 2010 / `ESP8G0` Kia Cee'd ED 2010 / `ESP1*` Elantra HD 2010 | K-line frames `80 20 F1` (target `0x20`) | `8020F1033B04FFD2`, `8020F1013ED0` (`3E D0`), `8020F102108124` (`10 81 24`), `8020F103301E2002`, `8020F10314FF00A7` |
| `AM01G0` Variant Coding (69), Sonata YF 2011; `ESP9G0` Carnival VQ 2010 | `0x7D1 → 0x7D9` | `07D1021090`, `07D1033B02FF` or `07D1033B04FF`, `07D1023E00`, `07D10418004000` (or `07D1041800FF00`), `07D1021081`, `07D103144000`/`07D10314FF00`, `07D10120` |
| `ESP3G0` Genesis BH 2010 / `ESP5G0` Equus VI 2010 — **Variant Coding STD / ACC / EPB / ACC+EPB** (keys 359/360/361/362/358) | `0x7D1 → 0x7D9` | Security: `07D1022701` (`27 01`), `07D1062702XXXXXXXX` (`27 02` + 4-byte key placeholder); Session `07D1021090`; Write: STD `07D10E3B9A020000000100000000000000`; ACC `07D10E3B9A020000000200000000030000`; EPB `07D10E3B9A010000000300000000000003`; ACC+EPB `07D10E3B9A050000000400000000030003`. `ESP5G0` adds `07D10314FF00`. Payload after `07D1 0E`: `3B 9A <variant bytes>` (KWP SID `0x3B`, LID `0x9A`). |
| `BG06G0` ACU Variant Coding (key 376), Kia Cerato/Forte TD 2010; `BG0EG0` Sorento XM 2010; `LMB1G0/LMB2G0` Tucson LM 2011; `BG0GG0/H0` Santa Fe CM 2010 | `0x71A → 0x71B`, `0x7D2 → 0x7DA` (plus K-line `8211F11A902E`) | `2/3: 8211F11A902E`; `9: 071A021090`; `10: 071A022701`; `10: 071A042702XXXX`; `11: 071A063B40########` (4-byte ACU coding code placeholder; message: code from GSW site, letters+numbers 4 bytes); `12: 071A041860FF00` + `071A041820FF00`; `13: 071A0314FF00`; `14: 071A033B4101`; `15/19: 071A0120`; `16: 07D2021090`; `30: 07D2021A8D` + `07D2021A80`; `BGU1G0/BGU2G0` Equus uses `071A072EF101########` (`2E F1 01` WriteDataByCommonIdentifier DID `F101`) and `071A042EF10301`. |
| `BG0GG0` (Santa Fe CM), `BG0EG0` etc. same template; `BG08G0` Soul AM 2010; `YNB1G0` Venga YN 2010 | same | Same requests as `BG06G0` (copy/module variant). Note message says manual fallback available if server fails, and ACU S/W must be virgin / coding can be done once. |
| **BCM User Option coding templates** (`User Option_Mobis/Omron/PB/CM F/L/Omron_IPM`, keys 121/71/371/462/511 etc.) | K-line `80 40 F1` (target `0x40`) | Read local ID: `8040F1022103D7` (`21 03 D7`); write: `8040F1093BA0X1X00000000X2XX3X` (i30 FD `BCMSG0/BCMVG0`; Elantra HD `BCMHD0/ID0/JG0/JN0`), `8040F1093BA0X1XX2X000000X3X00` (i30 FD `BCMSD0`; Elantra HD `BCMPD0/PG0/QG0/RN0/ZG0`; Cerato TD `BC0DG0/BCMWG0`), `8040F1093BA0X1XX2XX3X00000000CS` (i20 PB `BC07G0`), `8040F10A3BA0X1X00000000X2XX3XX4X` (Santa Fe CM `BC0GG0`, Elantra HD `BCMNG0/NN0/OD0`), `8040F10A3BA0X1X0000X2X00X3XX4XX5XCS` (Santa Fe CM `BC0EG0`), `8040F1093BA0X1XX2X000000X3X00` (Tucson JM ETACS `BCMCD0/CN0`), `8040F1043BA003$$CS` / `...04$$CS` / `...08$$CS` (Tucson LM 2011 `LMIPG0` Omron IPM). `X1..X5`/`$$` are option-byte values from GDS UI; exact byte choices not published in XML. |
| `MM01G0` Variant Coding Write (key 390), Equus DIS 2010 | K-line `80 D1 F1` | `9: 80D1F102213BA0`, `11: 80D1F10C3B3BXXXXXXXXXXXXXXXXXXXXCS` |

#### 1.4.2 ABS/HCU air bleeding — exact bytes

| Module / vehicle | TX → RX | Exact requests |
|---|---|---|
| `ABH4G0` Kia Cerato TD 2010; `ABH1G0`; `LMABG0` Tucson LM 2011; `ABH3G0` i10; `ABM0G0` Accent LC | `0x7D1 → 0x7D9` | `2: 07D10630F000FF1FFF` (`30 F0 00 FF 1F FF`) + `07D10630F011FF1FFF` (`30 F0 01 1F FF 1F`? raw `30 F0 11 FF 1F FF`); message: all NC valves & pump motor activating, pump until 60 s; responses `07D970`. Then `07D1021090` (`10 90`), `07D10120` (`01 20`). Variant `ABH1` uses `07D10630F000F001FF` (different mask); `ABM0G0` uses `07D106301011558F64` and `07D106301011AA8F64`; `ESP9G0`/`ABSQ` use `07D106301011558F64`/`...AA8F64`. |
| `ABH6G0` Accent MC 2010 / Rio JB / Picanto SA / Sportage KM; `ABSK*`, `ABSM*`, `ABSN*` | K-line `80 28 F1` (target `0x28`) | `2: 8028F10630F000F019FFC7`; response expected `80F1280370F001FD` (check `01`). |
| `ABS9D0/G0/N0`, `ABS6*`, `ABS7*`, `ABS8*`, `ABSC*`, `ABSD*`, `ABSE*` (Accent LC, Santa Fe SM, etc.) | K-line `68 6A F1` | `2: 686AF1BF212728292A45` + `686AF1B10175` (some variants `...291B` + `686AF1BF21A3`). |
| `ABSLD0/G0/N0` Elantra HD 2010 / i30 FD 2011 / Santa Fe CM / Ceed ED; `ESP1*`; `AM01G0` Sonata YF 2011 | K-line `80 28 F1` / `80 20 F1` / CAN `07D1` | `ABSL*`: `8028F10830D000004000004021`, `8028F10830D000024032004055`, `8028F10830D00008403200405B`, `8028F10830D0008040320040D3`, `8028F10830D000204032004073`, `8028F10830D000004064000045` (per-valve/pump IO control). `ESP1*`: `8020F10830D000004000004019`, `...4000044D`, `...844004053`, `...08040040CB`, `...0004320000CF`, `...4004004B`, etc. `AM01G0`: `07D1083010200040000040`, `07D1021090`, etc. |
| `KS1GD0` Theves HCU bleed; `K205G0` Nisshinbo pre-bleed; `ABSHG0` Getz | K-line / raw | Theves `686AF1BE81` (expect `486BXXFE`); Nisshinbo `033B3E`; Getz full sequence `8420F121C08001F7`, `8820F130D000004000004019`, `8820F130D00002403200404D`, `8820F130D00195`, `8820F130D00004403200404F`, `8820F130D0008040320040CB`, `8820F130D00020403200406B`, `8820F130D00000406400003D`. |
| `ABSL*`/`ESP1*` — 15 more files / 100 unique modules in full JSON | — | Full list in `gds4all_high_value_service_routines.json` (category `abs_bleed`, 111 unique signatures). |

#### 1.4.3 CPF/DPF service regeneration — exact bytes

| Module / vehicle | TX → RX | Exact requests |
|---|---|---|
| **`DB01G0` CPF Service Regeneration_CAN_KW (key 149), Hyundai Tucson/ix35 LM 2010–2011 `D 2.0 TCI-R Low Power(CPF+)`** | `0x7E0 → 0x7E8` (XML also lists `07EF` responses) | `1: 07E0022701` (`27 01`) + `07E0062702XXXXXXXX` (`27 02` + 4-byte key placeholder); `3: 07E0022103` (`21 03`) + `07E0022109` (`21 09`); `6/7/9/10/11/14/15/16/17/18/19/25/26: 07E00421948001` (`21 94 80 01` status read, delay 500 ms); `8: 07E003313501` (`31 35 01`, response `71`); `9: 07E003313503` (`31 35 03`); `12/13: 07E002211E` (`21 1E`); `20/22: 07E003313502` (`31 35 02` stop) + `07E0022125` (`21 25`); preconditions message: coolant above 70 °C, selector P, engine conditions; message states CPF service data not supported on all ECM versions (`21 1A 93` ROM ID check step). |
| `DSFRG0` i30 FD 2011; `DSLED0` Grandeur TG 2010; `DSLNG0` i30 FD 2011; `DSLTG0`, `DSLSG0`, etc. | `0x7E7 → 0x7EF` (some DB01-style `0x7E0 → 0x7E8`) | Same sequence with `07E7022701`, `07E7042702XXXX`, `07E7022103`, `07E7022109`, `07E70421948001`, `07E703313501`, `07E703313503`, `07E702211E`, `07E703313502`. |
| **`EDD1G0` CPF Service Regeneration_Delphi (key 411), Hyundai i20 PB 2010 / Venga YN 2010** | `0x7E0 → 0x7E8` | `2/6/7/9/10/21..27: 07E00221C0` (`21 C0` status); `8: 07E003315701` (`31 57 01`); `3/11: 07E003325701` (`31 57 01`? raw `3 2 57 01` after header → `32 57 01`? exact string `07E003325701`); `9: 07E003335701` (`33 57 01`); message: removes soot forcibly; conditions coolant >70 °C, selector lever P, engine at idle. |
| `DB02G0`, `DSFSG0`, `DSLEG0`, `DSLRG0`, `EBD1G0`, `EDC1G0`, `LMR1G0`, `LMR2G0`, `DSL...` (22 files total) | 0x7E0/0x7E7 | Same CPF sequence per file; full raw in `gds4all_high_value_service_routines.json`. |

#### 1.4.4 Adaptive/TCU/CVT learning & reset — exact bytes

| Routine / module / vehicle | TX → RX | Exact requests |
|---|---|---|
| `CE02D0` Resetting Adaptive Values (key 2), Kia Rio JB 2010 | `0x7E7 → 0x7EF` | `3: 07E7053160000001` (`31 60 00 00 01`, response `71`); condition IG on, engine off; 288 high-value rows total (`07E0`/`07E7` patterns: `07E7053160000001`, `07E0053160000001`, `07E0021090` + `07E00330B004`, `07E003305004`, `07E00211FA`). |
| `EB10G0` Elantra HD 2010; `HDB*` | `0x7E0 → 0x7E8` | `07E0053160000001` (`31 60 00 00 01`). `ES*/ESM*` (Sonata YF, Cerato TD, Santa Fe CM, Tucson LM) use `07E0021090` + `07E00330B004` (SID `30` LID `B0` data `04`) or `07E003305004` (`30 50 04`). |
| `TM12D0` `[N] Position The Adaptive` (key 174), H-1 TQ 2010 AT | `0x7E1 → 0x7E9` | `3: 07E10330EC00` (`30 EC 00`); conditions IG on, engine stop/park. |
| `CT01D0` Resetting Auto T/A Values (key 4), Kia Picanto SA 2007 | `0x7E1 → 0x7E9` | `3: 07E10330E200` (`30 E2 00`); condition IG on, transaxle P, vehicle stopped. 143 rows / 103 rows pattern family; other variants `07E10330E600`, `8218F1302FEA`, `8318F130F000AC`, `8218F1BF2F79`. |
| `KA65N0` Init Of TCU Learning (key 36), Kia Carnival GQ 2006 | K-line `82 18 F1` | `8218F1BF2F79`; resets TCU learning data. |
| `HT01D0` CVT Learning Mode (key 175) | `0x7E2 → 0x7EA` | `3: 07E2021A80`; `4/10/12: 07E204302E07FF`; `5..9/10/12/14: 07E204302F01FF`; `14: 07E204302F07FF`; condition CVT oil temp 30–70 °C, brake on, A/C off, engine idle. |
| Missing / explicit gaps | — | `LUK DCT AS Manual Learning (463)` = 0 rows; `VCM Learning (221)`, `SAT Learning Mode (222)` = 0 rows. Modern 7DCT (D7UF1/D7GF1) clutch relearn bytes not in gds4all. |

#### 1.4.5 SAS / steering / EPB — exact bytes

| Routine / module / vehicle | TX → RX | Exact requests |
|---|---|---|
| `ABH4G0` Steering Angle Sensor (key 67), Kia Cerato/Forte TD 2010 ESP | `0x7D1 → 0x7D9` | `3: 07D1021090` + `07D10431010000` (`31 01 00 00`); `6/8: 07D1023E00`; `7: 07D104310100FF` (`31 01 00 FF`); `9: 07D1022101` (`21 01`); `38: 07D103144000`; `12: 07D10120`. Conditions: front tires straight, steering wheel centred, IG on, engine stopped. |
| `LMABG0` **MANDO ESP CAN SAS (key 218), Hyundai Tucson LM 2011** | ESP `0x7D1→0x7D9`; MDPS `0x7D4→0x7DC` | ESP: `07D1021090`, `07D10431010000`, `07D104310100FF`, `07D10314FF00` (x3), `07D10120`, `07D1021081`, `07D103144000`. MDPS: `07D4021090` (x3), `07D4022701`, `07D4042702XXXX`, `07D4021101` (`11 01` ECUReset), `07D403144000` (x3). This is the only target-model modern-ish steering routine with explicit MDPS `27 01` + reset. |
| `ESP3G0/ESP5G0` Steering Angle Sensor_Continental(BH) (key 372) | `0x7D1 → 0x7D9` | `07D1021090`, `07D1023111`, `07D1023E00`, `07D1023113`, `07D1033112FF`, `07D10120`, `07D103144000` (ESP5 adds `07D10314FF00`). |
| `SCC0G0` Resetting Steering Correction Value (key 357), Equus/G80 SCC | `0x7D0 → 0x7D8` | `07D0021085`, `07D00227FD`, `07D00627FEXXXXXXXX`, `07D0083B11000003E70000`. |
| `EPB` | — | No EPB pad-service/calibration addfunction in gds4all. Only **Variant Coding EPB (361)** / **ACC+EPB (362)** on `ESP3G0`/`ESP5G0` (above). |

#### 1.4.6 Injector coding — exact bytes

| Routine / module / vehicle | TX → RX | Exact requests |
|---|---|---|
| **`EDD1G0` Injector Writing_Delphi_Diesel_CAN (key 122), Hyundai i20 PB 2010 / Venga YN 2010; `HED4*`/`HED5G0`** | `0x7E0 → 0x7E8` | `2: 07E00321DA01`; `3: 07E00321DA02`; `4: 07E00321DA03`; `5: 07E00321DA04`; `6: 07E00321DAFF`; `9: 07E0173BDA01XXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXX`; `15/16/17: 07E0173BDA02/03/04` + 20 X's; `18: 07E0033BDA00`; messages: 20-letter/character injector data from injector body; erase all data option (`21 DA FF`). |
| `HED1D0` Injector Writing_Delphi_Diesel (key 1), Terracan HP 2006; `HED1G0/2G0/3G0/KN07G0` | K-line `83 11 F1` / `8B 11 F1` | `2: 8311F121DA0181`; `3: 8311F121DA0282`; `4: 8311F121DA0383`; `5: 8311F121DA0484`; `6: 8311F121DAFF7F`; `9/15/16/17: 8B11F13BDA01..04XXXXXXXXXXXXXXXXCS` (16-letter codes); `18: 8311F13BDA009A`. |
| `DB01G0` Injector Specific Data_Euro4_Kline_CAN (key 93), Tucson LM 2011 | `0x7E0 → 0x7E8` | `1: 07E0022701` + `07E0062702XXXXXXXX`; `4: 07E002210C` (`21 0C` read); `6: 07E0333B01FFXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXFFB10020F8000000FFB10020F8000000` (`33` bytes `3B 01 FF …` + 32 X + calibration template + `FF`); `9: 07E0021A93`; `10: 07E0033183FF` (clear DTC `31 83 FF`). |
| `DSFDD0`/`DSFDG0` Accent MC 2010; `D3FDG0` i10 2010; `DSFFD0` Getz 2010 | `0x7E7→0x7EF` or K-line `82 11 F1`/`B3 11 F1` | `07E7022701`, `07E7042702XXXX`, `07E702210C`, `07E7333B01FFXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXFFB10020F8000000FFB10020F8000000`; K-line `8211F12701AC`, `8411F12702XXXXCS`, `8211F1210CB1`, `B311F13B01FFXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXFFB10020F8000000FFB10020F8000000FFB10020F8000000CS`. |
| Other injector functions | — | `Injector Test` 200 rows, `Injector Fuel Test` 25, `LPI Injector Leak Test` 7; full JSON. |

#### 1.4.7 Other local findings

- `Version Configuration` (key 3): 193 files; e.g., `BKE0G0` `07E0021090` + `07E00430900800` + `07E00430910800` + `07E00430420800`; K-line `8411F130400800FE`, `8411F130410800FF`, `8411F13042080000`. Purpose: configure ECU functionality/activate modules when ECM replaced.
- VIN writes: `Write VIN_Can` 104 rows, `Tpms Vin Write` 80 rows, `Write VIN_Melco/Siemens/Bosch` 21/22/7 rows; full JSON.
- `Code Saving` 25 rows (`8040F1033BA10191`, `8040F1033BA10292`, `8040F1033BA10393` etc.), smart key/password routines 300+ rows.
- **BMS/EV battery service** = no labels/routines in gds4all (2010-prior KWP era).
- **Oil/service interval reset** = labels exist (`Maintenance`, `Maintenance Data Change`) but 0 module rows; no bytes.
- **7DCT clutch learn** = label `LUK DCT AS Manual Learning` exists but 0 module rows; no bytes.
- **EPB service (pad change/calibration)** = only variant coding labels; no actuator/service routine bytes.

---

## 2. Phase 2–3 — Multi-Language Web Deep Hunt (EN, KO, RU, DE, PL, TR, FR, JA portals)

**Channels swept:** GitHub (repos, code, gists), GitLab, Codeberg, public OEM support/TSB portals, NHTSA PDFs, scan-tool vendor function lists, public forums/blogs, G-Scan support PDFs; `url_ledger.py check` was run on every URL before fetch/clone. All new URLs and statuses are in `hkmc_web_findings_and_dead_ends.json`.

### 2.1 Verified hits summary (Skill §5 format)

| OEM / target | Data type | Source URL | License | Verified schema & counts | Gap filled / note | Recommended path |
|---|---|---|---|---|---|---|
| Hyundai/Kia GDS 2004–2011 (local `gds4all`) | KWP2000/KWP-CAN routines+labels | `local data/hyundai/gds4all` (upstream `github.com/OpenGK-org/gds4all`, already scanned) | parser repo license; OEM XML local reference | 393 labels; 7,918/7,923 DB rows matched; 6,643 unique; 2,379 high-value details | **Fills local routine naming + exact bytes for variant coding, BCM options, ABS bleed, CPF regen, SAS, injector, adaptive/TCU** | import-mapping only; keep local/ref; `vehicle_verified:false` |
| HKMC (ERDesigns) | 32 coding blocks | `data/global/erdesigns-delphi-obd/catalogs/hmg.json` (upstream `erdesigns-eu/Delphi-OBD`, already scanned) | Delphi-OBD Proprietary 1.0 | 32 `coding_block` under brand `hmg`; schema `verified:false` | not OEM-verified; not hyundai/kia brand; do not count as closed OEM gap | keep as unverified vendor metadata |
| HKMC cluster EOL (Kia/Hyundai) | EOL codes / option list | `https://dap4cs.com/eol_decoder` + 3 PNGs | public vendor page/images | 16-bit 4-digit code; 16 option checkboxes; example `1C40→1840` (Optima JF 2019) | exact observed TPMS toggle & option list | local reference JSON `hkmc_eol_coding_evidence.json` |
| HKMC EOL (2012–2022) | 16/32-bit EOL options/code examples/model list | `https://eobd.ru/f/rukovodstvo_polzovatelya_can-coder_l2_20221212_1.pdf` (`canhacker.ru/download/6356/` same SHA) | vendor manual local ref | 48 supported models; 23 options; 32/16-bit examples `54CC0800→50CC0800`, `FF68→FB68`, `5C40→5840`; BCM/IPS/MFC tabs | fills modern EOL model coverage + bit-toggle examples | local ref; CSV/JSON staging not redistributed |
| Kia EV6 23MY ACU | 4-byte ASCII EOL codes | `https://support-kia.gitauto.com/hc/en-us/articles/65667253881241-...` (and KO mirror) | OEM public support article | **17 rows** ACU PN→code; DTC B176200; KDS NNK/NCK vs NSK/NTK | **exact modern Kia coding values** | local reference JSON |
| Kia Sorento MQ4 2023 ACU | 4-byte manual code | `https://support-kia.gitauto.com/hc/ko/articles/65672290054297-...` | OEM public support article | `R502 → R503`; only affected alternate-supplier ACUs | exact modern Kia code pair | local ref JSON |
| Kia ADAS/ABS coding notes | DTC/coding interaction | `https://support-kia.gitauto.com/hc/ko/articles/65672170263193-...`; Kia/GIT FAQ | OEM public support | K4 2025 ABS coding DTC check ADAS_PRK/FR_RADAR/FR_CMR/C_RADAR; FAQ says coding codes confidential (대외비) | negative evidence for public code availability | local ref JSON |
| Hyundai/Kia TSBs (9 PDFs) | official procedures/passwords | `static.nhtsa.gov/odi/tsbs/...` (2026 BE-009H, 2021 AT-014H, 2021 ELE246, 2019 01-031H, 2018 PS547, 2017 ELE106, 2017 BE-002-G, recall 22V-353, 2022 MC-10209455) | public OEM/NHTSA PDFs local ref | 9 PDFs; exact manual-mode passwords: 7 FR_CMR, 5 DCT, 10 cluster; variant coding procedures/fields; BDC coding value snippet | fills procedure/password evidence; no raw UDS bytes | local ref; JSON extracted |
| NEXPEAK K1 Hyundai V18.3 | function coverage | `https://nexpeaktech.com/upload/HYUNDAI_EN_V18.3.pdf` | public scan-tool PDF local ref | 772 pages; 156 function codes; 27,895 rows; target counts i20 990/i30 1543/Accent 1615/Elantra 1987/Tucson 2472/Kona 61/Santa Fe 1993/Ioniq 88 | verifies which target models expose bleed/DPF/injector/DCT/EPB/VIN functions in tool | local ref JSON `nexpeak_hyundai_v18_3_function_coverage.json` |
| NEXPEAK K1 Kia V18.3 | function coverage | `https://nexpeaktech.com/upload/KIA_EN_V18.3.pdf` | public scan-tool PDF local ref | 900 pages; 123 function codes; 14,146 rows; Rio 1050/Ceed 900/Sportage 2065/Picanto 482/Cerato 1058/Niro 22/Stonic 0/EV6 0 | verifies Kia target coverage | local ref JSON `nexpeak_kia_v18_3_function_coverage.json` |
| G-Scan Kia/Hyundai 2026.11 | function coverage | `https://g-scan.jp/wp-content/uploads/system/kia-sup.pdf`, `hyundai-sup.pdf` | public support-list PDFs local ref | parsed ~561 Kia / 1,684 Hyundai system-item pairs; confirms oil life reset, DPF/GPF service regen, BMS SOC/SOH, clutch learning, EPB apply/release, SAS, HCU bleed, variant coding | independent 2026 tool coverage confirmation (no bytes/model mapping) | local ref JSON `gscan_kia_hyundai_support_lists_2026_11.json` |
| HKMC read-only DIDs | 93 PIDs / 16 DIDs / module IDs | `https://github.com/navyansh1/CAR-OBD-Dashboard-AI` | MIT | 93 PID entries, 16 unique DIDs; all already in DB by name/pattern; module address map with reply=req+8 | read-only reference; safety note unknown DID probe on chassis modules can set DTCs | local ref JSON `hkmc_car_obd_readonly_dids.json` |
| HKMC 2018+ SGW architecture | negative/architecture | `https://github.com/laralbir/hyundai-kia-gen5w-navi-firmware` (docs) | repo LICENSE (all rights reserved) | docs say 0x2E/0x31/0x2F -> NRC 0x33 without OEM cert; KOFFEE CVE-2020-8539 M-CAN only; MFC/FR_CMR variant coding via KDS/GScan/Autel MaxiADAS | explains why public modern raw bytes are absent | local ref; do not weaken safety gates |
| Public forums/blogs | procedure/negative | diag.net 3 threads; Launch TR 2 pages; diagwiki; kia-forums brake PDF; naver blogs; binunlock/diagprog5 listing; mdflasher/ecutools/armhex | mixed public local ref | 200-OK texts parsed; no raw DID/byte data except observed descriptions | dead-end/context evidence | report + JSON |

### 2.2 Exact modern/high-value EOL codes & TSB values

#### Kia EV6 (CV) 23MY ACU 4-byte ASCII EOL table (`hkmc_eol_coding_evidence.json`, `hkmc_kia_support_oem_articles.json`)

Official Kia support article (`DTC B176200`, 2023MY EV6 CV, affected Feb–Mar 2023 collision-sensor supply change; disconnect internet, manually code revised code; code not listed → `Unknown Coding Code`; source row `CV02→G*` is incomplete):

| Airbag system | Original ACU P/N | Original code | Revised ACU P/N | Revised code |
|---|---|---|---|---|
| ADVANCED | `95910-CV000` | `CV01` | `95910-CV050` | `CV81` |
| ADVANCED | `95910-CV000` | `CV05` | `95910-CV050` | `CV85` |
| ADVANCED | `95910-CV100` | `CV02` | `95910-CV150` | `G*` (incomplete in source) |
| DEPOWERED | `95910-CV200` | `CV03` | `95910-CV250` | `CV83` |
| DEPOWERED | `95910-CV200` | `CV06` | `95910-CV250` | `CV86` |
| DEPOWERED | `95910-CV200` | `CV08` | `95910-CV250` | `CV88` |
| DEPOWERED | `95910-CV200` | `CV09` | `95910-CV250` | `CV89` |
| DEPOWERED | `95910-CV200` | `CV14` | `95910-CV250` | `CV94` |
| DEPOWERED | `95910-CV200` | `CV15` | `95910-CV250` | `CV95` |
| DEPOWERED | `95910-CV300` | `CV04` | `95910-CV350` | `CV84` |
| DEPOWERED | `95910-CV300` | `CV07` | `95910-CV350` | `CV87` |
| DEPOWERED | `95910-CV300` | `CV10` | `95910-CV350` | `CV90` |
| DEPOWERED | `95910-CV300` | `CV11` | `95910-CV350` | `CV91` |
| DEPOWERED | `95910-CV300` | `CV12` | `95910-CV350` | `CV92` |
| DEPOWERED | `95910-CV300` | `CV13` | `95910-CV350` | `CV93` |
| DEPOWERED | `95910-CV400` | `CV16` | `95910-CV400` | `CV16` |
| DEPOWERED | `95910-CV400` | `CV17` | `95910-CV400` | `CV17` |

Additional search-index-only OEM notes (direct URLs returned 404; recorded in JSON, not treated as bench-verified): `95910-CV350` + Unknown Coding → use `CV90` (English article); EV6 23MY affected → `CV83` (Japanese article). Kia Sorento MQ4 2023: `R502 → R503` (official Korean article fetched 200).

#### Observed cluster EOL code toggle examples

| Model / source | EOL width | TPMS ON | TPMS OFF | XOR | Cluster P/N / note |
|---|---|---|---|---|---|
| Kia Optima JF 2019 — DAP4CS public page/OCR | 16-bit (4 hex) | `1C40` | `1840` | `0x0400` | illustrative screenshot; option checkboxes listed |
| Genesis G80 RG3 2020 — CAN-CODER L2 manual Ex.2 | 16-bit | `FF68` | `FB68` | `0x0400` | `94013-T1130`, ICU `91950-T1191`; manual log also `FB680000` |
| Kia Sorento MQ4 2021 — CAN-CODER L2 manual Ex.3 | 16-bit | `5C40` | `5840` | `0x0400` | `94003-P2060`, `94013-P2070`, `94013-P4220` |
| Hyundai Tucson NX4 / Staria 2021 — CAN-CODER L2 manual Ex.1 | 32-bit | `54CC0800` | `50CC0800` | `0x04000000` | `94013-N9010` (Tucson), `94013-CG020` (Staria); Denso RH850 |
| Denso 2021 32-bit read bug — manual note | 32-bit read returns 16-bit + `AAAA` | `1C44AAAA` | — | — | meaningful `1C44`; observed i20 2021 Supervision / Carnival 2021 |

CAN-CODER L2 EOL option names (16-bit/32-bit): `SCC`, `EPB`, `Active Hood/CUBIS`, `MDPS`, `ESC+ABS`, `TPMS`, `LDWS/LKAS`, `ECS`, `ABS/ESC`, `A/BAG`, `PSB`, `AFLS`, `4WD`, `TCU (AT)`, `EVP`, `SOS (eCall)`, `Trip info/Cruise`, `Hybrid ?`, `Mi/Km`, `Diesel/Gasoline`, `FCW/AEB`, `Illumination`, `Language`, plus undefined `?-24, ?-25, ?-26, ?-28, ?-29, ?-31`. 16-bit applies to Continental/Denso Fujitsu/Mobis/Yazaki/others <2020; 32-bit to Denso DNKR 2020+/Visteon 2021+; writing 32-bit to a 16-bit cluster only writes first 2 bytes.

#### Other exact OEM variant coding/passwords (all in `hkmc_official_tsb_service_procedures.json`)

- **Hyundai TSB 26-BE-009H (2025 Ioniq 5 NEA):** BDC Variant Coding via GDS `BDC-BCM → Variant Coding → input coding value (BDC PIN from Hyundai Service site > Search > Variant Coding > Unit Assy I.B.U.) → OK`; web-index snippet shows example current coding value `001C05CC200C0101` (16 hex chars; local OCR of PDF page 16 did not confidently extract it). Also IAU Learning, TPMS Learning. Local PDF OCR confirmed procedure screens.
- **Genesis TSB 17-BE-002-G (G80 standard navigation):** variant coding fields exact values: `VEHICLE VARIANT DH PE`, `COUNTRY VARIANT NORTH AMERICA`, `NAVIGATION ENABLE`, `MODEM ENABLE`, `MOST AMP DISABLE`, `REAR SEAT ENTERTAINMENT DISABLE`, `RADIO REGION CODE 10k/200k`, `STEERING WHEEL LHD`, `LIMOUSINE SEDAN`, `AMP VARIANT ACTUNE`, `PARKING ASSIST Front/Rear Camera`, `ADVANCED CLUSTER DISABLE`, `HUD DISABLE`, `REAR SEAT USB DISABLE`, `REAR CONTROLLER DISABLE`, `CDC DISABLE`, `REAR MIC DISABLE`, `DVD REGION CODE WORLDWIDE`, `DVD MENU LANGUAGE 00`, then `PGS` selection.
- **Kia TSB ELE246 (FR_CMR front camera):** manual-mode passwords: `99211-S9100` ON `0019`; `99211-G5000` DE HEV `0005`; `99211-F1000` QL1 `0001`; `99211-F1500` QL2 `0051`; `99211-K0000` SK3-1 `1129`; `99211-K0100` SK3-2 `0010`; `99211-Q5100` SP2 `0015`. Record prior variant coding, apply code from removed camera, flash, then Variant Coding & Calibration.
- **Hyundai TSB 21-AT-014H (7DCT):** DCT Learning Function, DCT Clutch Judder Measurement, DCT Manual Input Function; manual-mode passwords: LFa `95441-2D001=1002`, `95441-2D002=1202`, `95441-2D040=0402`; TL `95440-2D720=0272`, `95440-2D721=1272`. Clutch actuator rod factory-zero 71.5–72.5 mm (Kia TRA085/Gears Magazine context); learning only once per ignition cycle; static+dynamic learn; ignition off 30 s required.
- **Kia TSB ELE106 (2017 cluster):** record 4-digit EOL code before removal; manual-mode cluster passwords (e.g., YP SEG 9021, OLED 9111, TFT 9020; YDM SEG 0320, MONO 0330, TFT 0340; UMa 6210/6220/6211/6230 — full table in JSON).
- **SAS procedures:** Hyundai 19-01-031H: SAS Reset then SAS Calibration; Kia PS547: `EPS Type Recognition → area → ignition OFF 20 s → ON → SAS Calibration → verify ±5°`.
- **Cluster replacement/procedure:** Kia 2022 MC-10209455 & 2017 ELE106 + Hyundai recall 22V-353/TSB 22-01-058H (CLU variant coding + odometer setting; recording of old EOL code required; 20 mile limit).
- **CAN-CODER L2 manual** also documents **BCM tab** (auto-lock/unlock; cars since 2018 without ICU; no certification), **IPS tab** (one-touch turn signal, SmartKey trunk option, transport mode; requires ICU certification), **MFC tab** (variant coding MANDO/TRW cameras pre-2019; certification required with ICU e.g., Ceed CD 2018-19, Stinger 2018), **service intervals** (`Service distance`, `Service period`, `Service: Dealer/Client`, `Service interval reset`), `Get Idents`, `Get DTC`, `Clear DTC`, `Lamp test`, `Reset type Soft 03`; EEPROM/ODO functions; warnings about backup EEPROM/EOL first.

### 2.3 Target-model coverage verification (tool menus only; no raw bytes)

- **NEXPEAK Hyundai V18.3** target model rows: i20 990, i30 1,543, Accent 1,615, Elantra 1,987, Tucson 2,472, Kona 61, Santa Fe 1,993, Ioniq 88. Key functions claimed: HCU Air Bleeding Mode many rows (i20 67, i30 77, Accent 147, Elantra 156, Tucson 115, Kona 3, Santa Fe 90), DPF Service Regeneration (i20 5), EPB Variant Coding (i30 53, Elantra 9, Santa Fe 38), VARIANT CODING (i30 6), Clutch Learning Read/Reset (Tucson 107/107, Santa Fe 39/39, Kona 1/1), Injection/Injector functions (individually), Ioniq BSD variant coding 6 / SOC Calibration 2 / Break Pad Change Mode 3.
- **NEXPEAK Kia V18.3** target rows: Rio 1,050, Ceed 900, Sportage 2,065, Picanto 482, Cerato 1,058, Niro 22; Stonic 0, EV6 0 in this list. Key functions claimed: HCU Air Bleeding Mode (Rio 90, Ceed 58, Sportage 125, Picanto 45, Cerato 76), DPF Service Regeneration (Rio 3), DCT Learning Function (Ceed 3); EPB Variant Coding (Ceed 25); Clutch Learning Read/Reset (Sportage 84/84); LDWS Reference Point Calibration (Ceed 17); BMS SOC Calibration (Niro 1); Write VIN many.
- **G-Scan 2026.11** brand-wide function list confirms exact menu names including (Kia) `Reset Engine Oil Life(When Changing Engine Oil)`, `Backup and input of engine oil life (when replacing ECU)`, `DPF Service Generation`, `DPF+LNT Service Regeneration`, `Injector Specific Data`, `BMS(...) SOC Calibration`, `BMS(...) SOH Reset`, `BMS(...) 12V Battery SOC Correction Function`, `Clutch Learning Reset`, `Transmission learning`, `EPB Brake Pad Change Mode`, `Steering Angle Sensor(SAS) Calibration`, `HCU Air Bleeding Mode`, `Variant Coding`; (Hyundai) additionally `GPF Service Regeneration`, `DPF replacement`, `Injector Replacement`, `Injector Data Input`, `BMS(...) ECU Initialization`, `EPB Apply/Release Function`, `Clutch Learning Read/Write`, `Reset Engine Oil Life`, `Oil Data Initialization`, `SAS Calibration`.
- **CAN-CODER L2 model list** relevant target models: Hyundai Accent RB 2018–2021 `16-bit EOL`, i20 BC3 2021 `ICU cert + 32-bit EOL`, Elantra CN7 2021 `ICU cert + 16-bit EOL`, Kona 2021 `ICU cert + 32-bit EOL`, Santa Fe TM 2019 Denso `ICU cert + 16-bit`, TM 2021 Denso Convenience / Mobis Supervision `16-bit`, Tucson TL 2016–2020 `16-bit`, NX4 2021 `ICU cert + 32-bit`; Kia Ceed CD 2018–2020 `ICU cert + 16-bit`, Ceed JD 2012–2018 `16-bit`, Cerato BD 2021 `ICU cert + 16-bit`, Rio FB 2018–2022 `16-bit`, Sportage QL4 2016–2021 Continental Convenience/Yazaki Supervision `16-bit`, NQ5 2022 `ICU cert + 32-bit`, SL3 2010–2015 `EEPROM/ODO only with Old CLU addon`. **Kia Niro DE 2021 explicitly unsupported for variant coding/ODO/EEPROM.** Picanto/Stonic/i30 not listed; EV6 not in 2022 manual (modern EV6 ACU codes covered by Kia support article).
- **Read-only DID reference (CAR-OBD MIT):** 93 PID entries, 16 unique DIDs already present in DB brand `dids_pids`; module addresses: `7E0` ECM, `7E1` TCU, `7E2` VCU, `7E4` BMS, `7D1` ABS/ESC, `7D2` SRS, `7D4` MDPS/airbag, `7C6` cluster, `7A0` BCM/TPMS, `770` IGPM, `7A5` SMK, `7A6` TPMS RX, `7B3` FATC, `7C4` front camera, `7D0` SCC radar, `7C7` AVN, `7D6` SPAS, `7B7` power seat/tailgate; reply ID = request + 8; UDS `F187..F1A0/F100`, KWP `87..9B`; known extra DIDs for `7C6`, `7A0`, `770`, `7E0`; warns unknown DID probes on chassis/safety modules can set DTCs (ESC C1555, lane-assist).

### 2.4 Dead-End Ledger (2026-12-28)

| Target / OEM | URL / Source | Channel | Status / Reason |
|---|---|---|---|
| HKMC cluster variant codes | `https://hyundai-forums.com/threads/variant-code.617034/page-10` | Forum | HTTP 202 anti-bot proof-of-work page (`window.POW_CHALLENGE_DATA`); not bypassed; same-host page-7 not fetched |
| HKMC cluster variant codes | `https://hyundai-forums.com/threads/variant-code.617034/page-7` | Forum | Same host anti-bot challenge; search-index snippets (1E40/1840/1C40) unverified |
| Hyundai/Mobis variant/BCM/injector | `https://mhhauto.com/Thread-kia-siltos-BCM-variant-coding`, `.../Thread-HYUNDAI-AND-KIA-diesel-injector-coding` | Forum | HTTP 403 Cloudflare `Just a moment...`; not bypassed |
| Santa Fe cluster coding list | `https://mhhauto.com/Thread-hyundai-santafe-variant-code` | Forum | Search shows attachment `cluster coding list.zip`; host Cloudflare-challenged (other mhhauto 403); not fetched |
| Hyundai CLU variant code | `https://cartechnology.co.uk/showthread.php?tid=110635` | Forum | HTTP 403 Cloudflare |
| Drive2 Sorento MQ4 table / Ceed JD | `https://www.drive2.ru/l/721555331435474554/`, `https://www.drive2.ru/l/743940288665378383/` | RU forum | HTTP 403 |
| Device.report NEXPEAK function PDF | `https://device.report/m/5bce34fd4e0ca31e3203c32d1df8280927bd14bacb8f661c25244446bf40ae7e.pdf` | PDF mirror | HTTP 403 HTML not PDF |
| DavinciDeluxe HKMC ECU/7DCT gist | `https://gist.github.com/DavinciDeluxe/a42446dbc1471e429d8615a14d6a61f6` | GitHub Gist | HTTP 404 |
| Old CAN-Hacker Ceed article URL | `https://canhacker.ru/kia-ceed-2015-...encoded.../` | Vendor site | HTTP 404; canonical `/kia-ceed-2015/` fetched 200 |
| Kia ACU variant failure guide | `https://support-kia.gitauto.com/hc/ko/articles/61584375681817-...` | OEM support | HTTP 404 direct |
| Kia CCU ABS variant guide | `https://support-kia.gitauto.com/hc/ko/articles/61584223311769-...` | OEM support | HTTP 404 direct (search-index note: GPS date/certificate check) |
| Kia EV6 ACU `CV90` note | `https://support-kia.gitauto.com/hc/en-001/articles/61584353292825-...` | OEM support | HTTP 404 direct (search-index note) |
| Kia EV6 23MY JA note | `https://support-kia.gitauto.com/hc/ja/articles/61584267796249-...` | OEM support | HTTP 404 direct (search-index note `CV83`) |
| Kia/Hyundai variant coding PDF library | `https://binunlock.com/r/kia-hyundai-variant-coding-library-oem-module-adas-guide.284/` | Forum resource | Public listing page; PDF downloads login/cart/resources gated; not bypassed; no PDFs downloaded |
| Same PDF library mirror | `https://diagprog5.blogspot.com/2025/09/kia-hyundai-variant-coding-library.html` | Blog | HTTP 200 listing only, no download links (only YouTube) |
| Korean cluster code blog | `https://m.blog.naver.com/hahn1004/223342301554` | Blog | HTTP 200 only YouTube embed `2KbGez5-vg8`; no text table |
| Other Korean/YouTube pointers | `https://youtu.be/2KbGez5-vg8...` and search-result YouTube tutorials | Video | Not fetched/transcribed; video-only pointers |

**Exact dead-end URLs (18 entries; also in `extracted/hkmc_web_findings_and_dead_ends.json`):**

- `https://hyundai-forums.com/threads/variant-code.617034/page-10` — HTTP 202 anti-bot POW challenge; not bypassed
- `https://hyundai-forums.com/threads/variant-code.617034/page-7` — same host challenge; not fetched
- `https://cartechnology.co.uk/showthread.php?tid=110635` — HTTP 403 Cloudflare
- `https://mhhauto.com/Thread-kia-siltos-BCM-variant-coding` — HTTP 403 Cloudflare
- `https://mhhauto.com/Thread-HYUNDAI-AND-KIA-diesel-injector-coding` — HTTP 403 Cloudflare
- `https://mhhauto.com/Thread-hyundai-santafe-variant-code` — Cloudflare-challenged host; not fetched
- `https://device.report/m/5bce34fd4e0ca31e3203c32d1df8280927bd14bacb8f661c25244446bf40ae7e.pdf` — HTTP 403 HTML not PDF
- `https://gist.github.com/DavinciDeluxe/a42446dbc1471e429d8615a14d6a61f6` — HTTP 404
- `https://www.drive2.ru/l/721555331435474554/` — HTTP 403
- `https://www.drive2.ru/l/743940288665378383/` — HTTP 403
- `https://canhacker.ru/kia-ceed-2015-%D0%B2%D0%B0%D1%80%D0%B8%D0%B0%D0%BD%D1%82%D0%BD%D0%BE%D0%B5-%D0%BA%D0%BE%D0%B4%D0%B8%D1%80%D0%BE%D0%B2%D0%B0%D0%BD%D0%B8%D0%B5-eol-%D0%B0%D0%BA%D1%82%D0%B8%D0%B2%D0%B0%D1%86%D0%B8%D1%8F/` — HTTP 404 old URL
- `https://support-kia.gitauto.com/hc/ko/articles/61584375681817-ACU-Variant-coding-%EC%8B%A4%ED%8C%A8-%ED%95%B4%EA%B2%B0%EC%B1%85` — HTTP 404
- `https://support-kia.gitauto.com/hc/ko/articles/61584223311769--KDS-2-0-%EB%B6%80%EA%B0%80%EA%B8%B0%EB%8A%A5-CCU-%EC%9E%A5%EC%B0%A9-%EC%B0%A8%EB%9F%89%EC%9D%98-ABS-ESP-EBD-%EB%B0%B0%EB%A6%AC%EC%96%B8%ED%8A%B8-%EC%BD%94%EB%94%A9-%EC%A7%80%EC%86%8D-%EC%8B%A4%ED%8C%A8-%EC%A1%B0%EC%B9%98-%EA%B0%80%EC%9D%B4%EB%93%9C` — HTTP 404
- `https://support-kia.gitauto.com/hc/en-001/articles/61584353292825-ACU-Variant-Coding-cannot-be-completed` — HTTP 404
- `https://support-kia.gitauto.com/hc/ja/articles/61584267796249--EV6-23MY-ACU%E3%83%90%E3%83%AA%E3%82%A2%E3%83%B3%E3%83%88%E3%82%B3%E3%83%BC%E3%83%87%E3%82%A3%E3%83%B3%E3%82%B0%E5%A4%B1%E6%95%97` — HTTP 404
- `https://binunlock.com/r/kia-hyundai-variant-coding-library-oem-module-adas-guide.284/` — login/cart-gated PDF resources; not bypassed
- `https://diagprog5.blogspot.com/2025/09/kia-hyundai-variant-coding-library.html` — HTTP 200 listing only; no PDF links
- `https://m.blog.naver.com/hahn1004/223342301554` — HTTP 200 YouTube embed only; no text table

Live 200 sources with no raw bytes (accepted as context/negative evidence): `mdflasher.info/license027_3_hyundai_kia_eol.html` (proprietary MB91F061/062/067 EOL module, bit-list UI, no layout), `ecutools.eu/odometrs/s-tool/st011-hyundai-kia/` (ST011 option list, red-display Kia Rio unsupported, airbag always on), `launchtr.com` TR guides, `diagwiki.com` CRDi 7-char injector code, `kia-forums` brake bleed PDF, `diag.net` 3 threads (Kia 2021 Forte camera high security; 2022 Sportage camera variant/calibration; 2019+ OEM tablets consensus), `naver woopsie` (EOL code via Hi-DS BCM-CLU), `armhex` (commercial contact only), `gitauto_diag_faq` (coding code confidential).

---

## 3. Explicit Gaps / Needs Capture (Turkey v1.0 priority)

1. **Modern HKMC UDS coding/routine payloads (2018+):** raw `0x2E`/`0x3B` coding blocks/DIDs, seed-key algorithm/levels, `0x31` RIDs for DPF/GPF service regen, oil-life reset/backup, BMS SOC/SOH calibration, 7DCT clutch learn, EPB pad/service, SAS calibration, injector data write formats — **not public**; SGW/CCU certificate blocks aftermarket OBD coding on many 2018+ models. Public sources only expose EOL code values, option names, tool procedures, or old 2004–2011 KWP bytes.
2. **Modern model cluster/BCM/ADAS EOL bit tables:** only sparse exact values (EV6 ACU 17-row table; Sorento MQ4 R503; observed TPMS bit toggles; CAN-CODER manual examples; DAP4CS example). Full 16/32-bit bit-position maps by model/year/firmware/part number are not public (Kia/GIT FAQ explicitly says variant coding codes are confidential `대외비`).
3. **Kia Niro DE 2021** variant coding/ODO/EEPROM explicitly unsupported in CAN-CODER L2 manual; **Stonic/EV6** absent from NEXPEAK V18.3 and CAN-CODER 2022 model lists; **EV6** only ACU coding table found. **Kona/Ioniq/Niro/EV6/Stonic** absent from local `gds4all` vehiclesdata (<=2011).
4. **BMS/EV battery service routines** have no old local bytes; G-Scan/Launch confirm menu names (`SOC Calibration`, `SOH Reset`, `12V Battery SOC Correction`, `ECU Initialization`, `Battery Inspection`) but not RIDs/DIDs.
5. **7DCT clutch relearn** has old label `LUK DCT AS Manual Learning` with 0 module rows; modern procedure exists only as TSB menus/passwords (21-AT-014H) and aftermarket tool coverage (Launch `0023/0024/0028` Hyundai, `0019/0020/0024` Kia; G-Scan `Clutch Learning Reset` / `Transmission learning`) — no public `0x31` bytes.
6. **Oil/service reset** local labels `Maintenance`/`Maintenance Data Change` have 0 rows; G-Scan confirms `Reset Engine Oil Life` / backup-input functions; CAN-CODER L2 has cluster service-interval functions; no raw DID/RID bytes.
7. **EPB service mode/pad change** not in local `gds4all` (only variant coding EPB); G-Scan confirms `EPB Apply/Release`, `Brake Pad Change Mode`, `G sensor calibration`; no bytes.
8. **Safety/legal capture plan (no bypass):** capture with licensed OEM GDS/GDS-Mobile/GDS Smart/KDS 2.0, G-Scan, or Autel MaxiADAS on Turkey v1 target VINs; use EU Reg. 2018/858 RMI PassThru portal or own-vehicle `--mode real` read-only capture with explicit bench/owned car authorization; log raw requests/responses into local gitignored files; never weaken `--mode real`/MCP read-only gates; keep `vehicle_verified:false` until real ECU/bench confirmation.

---

## 4. Staged Files & Counts (`data/staged/wp34_hkmc_coding/`)

`manifest.json`: **243 files / 125,000,708 bytes** — raw 60 files, extracted 16 JSONs, kept repo files 167 (processed after pruning irrelevant clones). Per-file SHA-256 + URL/license/commit in manifest.

| Extracted JSON | Key counts |
|---|---|
| `local_sqlite_hkmc_coverage.json` | exact SQLite brand counts; 32 HMG rows + provenance warning |
| `gds4all_addfunction_labels_i18n.json` | 393 labels (EN + available TR); per-label rows/modules/categories |
| `gds4all_named_addfunction_index.json` | 6,643 unique signatures; all requests; 7,923 DB total / 7,922 XML rows / 7,918 matched |
| `gds4all_high_value_service_routines.json` | 2,379 full-step records (all requests/responses/messages/vehicles) |
| `hkmc_selected_service_hex.json` | 48 curated modules across 9 categories + missing/absent capability notes |
| `gds4all_target_model_mapping.json` | 15 target model mappings; per-model matched routines + vehiclesdata entries |
| `gds4all_category_summary.json` | category counts listed in §1.2 |
| `hkmc_can_coder_l2_manual_extract.json` | 48 supported models, 23 options, 4 manual examples, tabs/notes |
| `hkmc_eol_coding_evidence.json` | DAP4CS + CAN-CODER + joint EOL evidence & bit-toggle notes |
| `hkmc_kia_support_oem_articles.json` | EV6 17-row table, Sorento MQ4 R503, ADAS/ABS DTC note, FAQ, search-index-only notes |
| `hkmc_official_tsb_service_procedures.json` | 9 NHTSA/TSB docs, passwords, DC procedures |
| `nexpeak_hyundai_v18_3_function_coverage.json` | 156 functions / 27,895 rows / target summaries |
| `nexpeak_kia_v18_3_function_coverage.json` | 123 functions / 14,146 rows / target summaries |
| `gscan_kia_hyundai_support_lists_2026_11.json` | Kia 561 / Hyundai 1,684 parsed system-item pairs; high-value categories |
| `hkmc_car_obd_readonly_dids.json` | 93 PIDs, 16 DIDs, module map, safety notes |
| `hkmc_web_findings_and_dead_ends.json` | 47 fetched/cloned source records + 18 dead ends + search/channel summary |

Kept repo snapshots (no `.git`): `CAR-OBD-Dashboard-AI` (MIT, commit `2364cc7f…`), `hyundaiGenesis` (unlicensed-public-github, commit `8165ab1b…`), `hyundai-kia-gen5w-navi-firmware` (repo LICENSE all rights reserved, commit `aeaa5ee4…`). Pruned after inspection (no coding/routine payload): `opengk-simk` (308 MB, `f100be2f…`), `hmg_nemesis` (117 MB, `83ffc52b…`), `ecu-reverse-engineering` (69 MB, `a9c1f62f…`), `GSR_Viewer` (`5a9f8a40…`), `serotonin-obd` (`c0d17eaa…`).

---

## 5. Post-Import / Follow-Up Notes (for implementation agent — not executed in this research-only pass)

1. **No SQLite write:** `data/openlaunch_unified.sqlite` untouched; `hyundai`/`kia` `proxi_coding` remain 0 until import. Proposed mapping (after review): import old `gds4all` named addfunction routines into `routines` with real labels/bytes; optionally import selected EOL evidence under a new kind `hkmc_eol_code` / `hkmc_bcm_option_template`; never mark `vehicle_verified:true`; preserve `source`, `license`, `confidence`; do not relabel proprietary ERDesigns `hmg` rows as OEM verified.
2. **URL ledger:** 100+ newly checked URLs are `NEW_URL` (check run only, no `sync` because sync writes SQLite/docs); run `python3 tools/url_ledger.py sync --strict` and update `tools/url_ledger_tool_refs.json` for any repo with 0 SQLite rows (e.g., CAR-OBD/gen5w/hyundaiGenesis if cloned refs are recorded) after review.
3. **Data inventory:** any future import/derived files under gitignored `data/` must be added to `tools/data_inventory.py`/`DATA_INVENTORY_REPORT.md` and `tools/sync_data.py --strict` gates; keep raw OEM/third-party PDFs/manuals out of git; keep `vehicle_verified:false` on all imported records.
4. **No git commit/push made.** `docs/WP34_HUNT_HYUNDAI_KIA_CODING.md` is the only tracked report file added; all downloads/JSON/raw/repos live under gitignored `data/staged/wp34_hkmc_coding/`.
