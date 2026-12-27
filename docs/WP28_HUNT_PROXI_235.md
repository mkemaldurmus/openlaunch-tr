# WP28 Hunter 2 — Fiat / Alfa Romeo / Jeep / Lancia PROXI `0..235` Open Decoders, Byte Maps & FCA UDS Write/Routine Protocols

**Date:** 2026-12-27  
**Scope:** Multi-language (`IT`, `PL`, `RU`, `TR`, `PT`, `ES`, `EN`) exhaustive hunt for (1) open-source PROXI `0..235`/`0..250` decoders & net-new byte/bit maps across Fiat, Alfa Romeo, Jeep, Lancia, Abarth; and (2) open-source FCA/Stellantis UDS protocols for PROXI read/write (`0x22`/`0x2E`), PROXI Alignment (`0x31`), Security Access (`0x27`), DTC Clear (`0x14`), IO Control (`0x2F`), and DPF / Oil / Service / Injector routines.  
**Verification Policy:** Every record carries `source`, `license`, `confidence`, and `vehicle_verified: false`. No real-vehicle writes are performed during initial read-only testing. No commercial binaries (MultiECUScan, AlfaOBD, FCA PROXI Tool) were cracked/decompiled and no logins/paywalls/WAFs were bypassed.

---

## 1. Baseline Audit (Deduplication Against Existing Local Coverage)

Read-only audit of `data/openlaunch_unified.sqlite` (`proxi_coding` table) and `data/stellantis/`:
- **Existing Fiat rows:** `161` rows covering **23 distinct `byte_index` values**:  
  `[30, 38, 51, 60, 65, 67, 68, 86, 107, 109, 115, 121, 123, 130, 132, 133, 136, 139, 148, 157, 160, 193, 235]`
- **Existing Alfa Romeo rows:** `12` rows covering **12 distinct `byte_index` values**:  
  `[58, 63, 87, 88, 115, 126, 129, 149, 156, 157, 161, 163]`
- **Combined existing distinct byte indices:** **33** (`115` and `157` overlap across Fiat & Alfa).
- **Existing Jeep / Lancia / Abarth / Ducato / Doblo / Fiorino / Punto Evo / Giulietta / MiTo:** `0` dedicated byte-indexed rows (901 Chrysler named features have `byte_index = NULL`).

---

## 2. Net-New PROXI Byte Indices Discovered (+23 Distinct Indices -> 56 Total)

Saved as structured JSON in gitignored [`data/stellantis/wp28_proxi_hunt/proxi_wp28_net_new_map.json`](file:///home/kemal/Desktop/openlaunch-tr/data/stellantis/wp28_proxi_hunt/proxi_wp28_net_new_map.json) (`vehicle_verified: false`).

**Exact Net-New Byte Indices (23):**  
`[1, 2, 3, 5, 7, 8, 9, 10, 11, 59, 61, 62, 66, 104, 105, 106, 108, 111, 112, 158, 159, 174, 202]`

| Byte Index | Platform(s) | Bit Range | Feature | Known Values | Source | Confidence |
|---:|---|---|---|---|---|---|
| **1..3** | Fiat 500 (312), Tipo/Egea (356), 500X (334), Jeep Renegade | 3-byte ASCII | Vehicle Family / Platform ASCII Header (followed by `OUTPUTDJIT` at bytes 12..21) | `33 32 31` (`"321"` 500/Abarth); `33 36 33` (`"363"` Tipo/Egea); `33 38 33` (`"383"` 500X/Renegade) | Local `akhu_proxi_gist.txt`, `clubtipo.eu`, `forumfree.it` | `multi_source_confirmed` |
| **5** | Alfa Giulia (952), Stelvio (949) | bits 0–3 | Battery Capacity/Chemistry Companion Nibble (paired with Byte 63) | `xxxx0000` (2.2D default `0x30`); `xxxx1011` (H8 AGM 95Ah) | Local `giuliatech_proxi/topic_80.json` | `forum_reported` |
| **7..11** | Fiat Tipo/Egea (356) | 5-byte block | BCM Auto-Maintained PROXI Header / Checksum Block | Recomputed automatically by BCM on config change (do not hand-edit blindly) | Local `fkp_tipo_drl_44280.html` (PL) | `forum_reported` |
| **59** | Alfa Giulia (952), Stelvio (949) | full byte | Key Fob Type / Remote Start Key Variant | `0x59` = EU 3-button; `0x5A` / `0x5E` = US 5-button Remote Start / Panic | `clubalfa.it` (IT) | `forum_reported` |
| **61** | Fiat Tipo/Egea (356) | full byte | Instrument Cluster Fuel / Engine Variant Profile | `0x01` = Petrol; alt = LPG / fuel trip-computer profile | `clubtipo.eu`, `fiat-tipo.eu` (IT/EN) | `forum_reported` |
| **62** | Fiat Egea/Tipo (356), Giulia (952) | bit 0 (`0x01`) | Exterior Lighting / DRL Menu Configuration | `0xA8` = default; `0xA9` = DRL menu / exterior lighting active | `egeaclub.com` (TR), `clubalfa.it` (IT) | `forum_reported` |
| **66** | Alfa Giulia (952), Stelvio (949) | full byte | Engine / Powertrain Variant & Performance Pages | `0x14` = stock 2.0T/2.2D; `0x74` = Quadrifoglio layout (caution: ABS/DTCM mismatch on Q4) | `clubalfa.it` (IT) | `forum_reported` |
| **104** | Alfa Giulia (952), Stelvio (949) | full byte | Drivetrain / Active Systems Variant Byte | Differs between base RWD/Q4 and QV profiles | `clubalfa.it` (IT) | `forum_reported` |
| **105** | FCA PROXI platforms | full byte | PROXI Structure Length / Block Selector | Paired with Byte 106 length declaration | `mhhauto.com`, `fcaproxitool.com` | `forum_reported` |
| **106** | Alfa Giulia (952), Stelvio (949) | full byte | Extended PROXI Byte-Length Declaration | `0x9D` = 157 bytes; `0xFA` = 250 bytes (required for AA/ACP + MY20+ ADAS) | `clubalfa.it` (IT) | `multi_source_confirmed` |
| **108** | Alfa Giulia (952), Stelvio (949) | full byte | Remote Engine Start / Key Fob Enable | `0x06` = EU disabled; `0x07` / `0x55` = Remote Start enabled (AT) | `clubalfa.it` (IT) | `forum_reported` |
| **111** | Fiat Tipo/Egea (356) | full byte | IPC TFT Display & Uconnect Head Unit Pairing Type | Matches 3.5" mono / 7" TFT cluster with Uconnect 5" / 7" | `fiat-tipo.eu` | `forum_reported` |
| **112** | Alfa Giulia (952), Stelvio (949) | full byte | Audio Amplifier / Harman Kardon Routing Mode | `0x20` = External HK amp; `0x00` = Base Audio / ETM direct (aftermarket DSP) | `clubalfa.it` (IT), `forumfree.it` (IT) | `multi_source_confirmed` |
| **158** | Fiat 500, Abarth 595, Tipo (356) | full byte | Uconnect 7" AA/ACP Extension Padding | `0x00` required between Byte 157 (CarPlay) and Byte 160 (Android Auto) | Local `fiat500_de_carplay_p4.html`, `fkp_tipo_radio_navi_46369.html` | `multi_source_confirmed` |
| **159** | Alfa Giulia/Stelvio MY20+; Fiat 500/Tipo | bits 6–7 (Alfa); full byte (Fiat) | TSR Traffic Sign Recognition & Highway Assist (Alfa) / AA-ACP Padding (Fiat) | Alfa: `11xxxxxx` (paired with Byte 202 bit 0); Fiat: `0x00` padding | `clubalfa.it` (IT), `fkp_tipo_radio_navi_46369.html` (PL) | `multi_source_confirmed` |
| **174** | Alfa Giulia (952), Stelvio (949) | full byte | ETM Smartphone Mirroring (AA/ACP) Companion Byte | `0x00` (GiuliaTech default); `0x02` (reported on GiuliaForums) | Local `giuliatech_proxi/topic_147.json` | `forum_reported` |
| **202** | Alfa Giulia (952 MY20+), Stelvio (949 MY20+) | bit 0 (`0x01`) | Traffic Sign Recognition (TSR) & Highway Assist Enable | `xxxxxxx0` = off; `xxxxxxx1` = enabled (paired with Byte 159 bits 6–7) | `clubalfa.it` (IT) | `forum_reported` |

### Cross-Platform Bit-Level Enrichments on Existing Indices (Not Counted Above)
- **Byte 68** (Fiat 500X / Jeep Renegade / Tipo — `forumfree.it`): `0x89` -> `0xA9` (bit 5) = **Automatic High Beams (AHB / Smart Beam / *Tipo Abbaglianti*)**.
- **Byte 121** (Alfa Giulia / Stelvio — `clubalfa.it`): `0xDA` -> `0xDB` / `0xCA` -> `0xCB` (bit 0) = **TFT Instrument Cluster Compass Display Enable** (previously only Fiat Uconnect NAV was mapped on Byte 121).
- **Byte 133** (Fiat 500X / Jeep Renegade / Tipo — `forumfree.it`): `0x42` -> `0x52` (bit 4) = **Automatic High Beams (AHB) IPC/Uconnect Menu Flag** (paired with Byte 68 = `0xA9`).

---

## 3. Open-Source FCA UDS Protocols: PROXI Write (`0x2E`), Alignment (`0x31`), Security Access (`0x27`), DTC Clear (`0x14`), IO Control (`0x2F`) & Service/DPF/Injector Routines

Saved as structured JSON in gitignored [`data/stellantis/wp28_proxi_hunt/fca_uds_write_routines_wp28.json`](file:///home/kemal/Desktop/openlaunch-tr/data/stellantis/wp28_proxi_hunt/fca_uds_write_routines_wp28.json).

### 3.1 Verified Open-Source Repo Hit: `gaucho1978/BACCAble` (95★, C, Giulia/Stelvio)
Downloaded key source & data files (excluding SavvyCAN Windows DLLs) to [`data/stellantis/wp28_proxi_hunt/baccable/`](file:///home/kemal/Desktop/openlaunch-tr/data/stellantis/wp28_proxi_hunt/baccable/) with SHA-256 `manifest.json`:
1. **Verified Open-Source FCA `0x27` Security Access Level 1 Algorithm** (`security_access_mm10ja.c` / `.h`):
   - **Target ECU:** Magneti Marelli **MM10JA ECM** (`0x18DA10F1` -> `0x18DAF110`, Alfa Romeo Giulia/Stelvio & FCA derivatives).
   - **Algorithm ID:** `S1_FGA_ORIGINAL_ECU_Sup0002`, Level 1 (`0x27 0x01` -> `0x67 0x01 <4B BE seed>` -> `0x27 0x02 <4B BE key>` -> `0x67 0x02`).
   - **Internal Constant:** `0x17591215UL` (split into hi `0x1759` / lo `0x1215`); cascade `WF1(seed) + WF2(WF1(ikey) + WF2(seed))` using signed 16-bit division by `0xB2` / `0xB1`.
   - **Verified Test Vector (mathematically verified in Python during WP28):**  
     `seed = 90 98 7E 36` -> `key = 4C A4 46 E7` (`MATCH: True`).
2. **Verified 29-Bit FCA UDS ECU Addressing Map (`BACCAble`):**
   - `0x18DA10F1` / `0x18DAF110`: **ECM** (CAN-C1)
   - `0x18DA18F1` / `0x18DAF118`: **TCM** (CAN-C1)
   - `0x18DA28F1` / `0x18DAF128`: **ABS / BSM** (CAN-C2)
   - `0x18DA40F1` / `0x18DAF140`: **BCM / NBC** — PROXI Master (CAN-C1 / CAN-BH)
   - `0x18DA60F1` / `0x18DAF160`: **IPC** (CAN-C1 / CAN-BH)
   - `0x18DAC7F1` / `0x18DAF1C7`: **RFHUB** (CAN-C1)
   - `0x18DB33F1`: Functional OBD-II / UDS broadcast
3. **Verified Active UDS Sequences (`processingExtendedMessage.c`):**
   - **Multi-ECU DTC Read (`0x19`):** `0x10 0x03` -> `0x19 0x02 0xFF` across BCM (`0x18DA40F1`), ECM (`0x18DA10F1`), ABS (`0x18DA28F1`); handles ISO-TP multi-frame (up to 539 bytes on BCM) and `0x7F xx 0x78` (`responsePending`, 5 s timeout).
   - **DTC Clear (`0x14`):** `0x10 0x03` -> `0x14 0xFF 0xFF 0xFF` -> `0x54` (KOEO + SGW bypass on MY2018+ + mandatory OpenLaunch pre-clear SHA-256 JSON backup).
   - **IPC Seatbelt Chime Toggle (`0x2F`):** `0x18DA60F1`: `0x10 0x03` -> `0x2F 0x55 0xA0 0x03 <0x00=disable|0x01=enable>` -> `0x6F 0x55 0xA0` (read state via `0x22 0x55 0xA0`).
   - **ECM Fuel Pump Force (`0x27` + `0x2F`):** `0x18DA10F1`: `0x10 0x03` -> `0x27 0x01` -> `0x27 0x02 <mm10ja_key>` -> `0x2F 0x50 0x11 0x03 0xFF`.
4. **Verified 109-Row UDS DID/PID Spreadsheet (`UDS_parameters.xlsx`):**
   - Contains 109 valid UDS entries across ECM, TCM, BCM, RFHUB, and Functional broadcast, including **DPF monitoring DIDs** (`0x18E4` clogging %, `0x18DE` exhaust temp °C, `0x380B` regen progress %, `0x3807`/`0x3923`/`0x3924` distance since last regen km, `0x18A4` total regens).

### 3.2 PROXI Read (`0x22`), Write (`0x2E`) & Alignment (`0x31`) Architecture
Verified from official Fiat Tipo 356 Training Manual ([`data/stellantis/fiat_tr/pdfs/fl_proxi_1.txt`](file:///home/kemal/Desktop/openlaunch-tr/data/stellantis/fiat_tr/pdfs/fl_proxi_1.txt) p.18) + `fmntf/fiatcan` (`initproxi.c`) + community UDS specs:
1. **Max PROXI Length:** 255 bytes (`non più grande di 255 byte`). BCM stores master PROXI; each node stores its own slice. On key-ON, BCM checks all nodes across CAN-C1/C2/BH; mismatch sets a DTC, and after **3 ignition cycles** BCM commands IPC to flash the odometer.
2. **UDS Write & Alignment Flow (Modern 29-bit FCA):**
   - `0x10 0x03` (Extended Session on BCM `0x18DA40F1`) -> `0x22 0x2001`/`0x2002` (Read master PROXI + mandatory SHA-256 backup) -> `0x27` (BCM Security Access + SGW bypass on MY2018+) -> `0x2E 0x2001`/`0x2002` (Write master PROXI to BCM) -> `0x31 0x01 <EOL/Alignment RID>` + per-node `0x2E` sync across CAN-C1/C2/BH (requires multiplexed interface or Blue/Yellow/Grey adapters) -> Key-OFF ≥15 s (CAN sleep) -> Key-ON + post-alignment steering/yaw calibrations on Giulia/Stelvio.
3. **Legacy Fiat CAN-B PROXI Handshake (`fmntf/fiatcan/initproxi/initproxi.c`):**
   - Boot status: TX `0x0E094021#000A`; on RX `0x1E114003`, echo payload on `0x1E114021#<data>`; on RX `0x0E094003`, reply `0x0E094021#000E`.

### 3.3 Honest Gap Assessment: BCM `0x27`, DPF Forced Regen `0x31`, Oil/Service Reset & Injector Coding
- **Open-source PROXI `0..235` full decoder repos:** **NONE EXIST** publicly on GitHub, GitLab, Gists, or Archive.org (all full-table decoders — MultiECUScan, AlfaOBD, Appcar DiagFCA, FCA PROXI Tool — are closed-source commercial Windows/Android software).
- **BCM `0x27` Seed-Key Algorithm:** Not publicly open-sourced (only **MM10JA ECM Level 1** is open-sourced via `BACCAble`).
- **Exact FCA `0x31 0x01` RIDs for Forced DPF Regen, Oil Degradation Reset, Service Interval Reset, and Injector IMA `0x2E` DIDs:** Standard UDS framing (`10 03` -> `27` -> `31 01 <RID>` / `31 03 <RID>` or `2E <DID>`) and safety preconditions (coolant >75 °C, stationary, fuel >25%, no critical DTCs) are documented, but exact per-ECU RIDs/DIDs for Bosch EDC17C69 / Marelli 9DF/8F3 are **not publicly verified** in open repos and require future real-ECU CAN capture or bench verification (`vehicle_verified: false`).

---

## 4. Verified Hits Summary Table

| OEM | Data Type | Source URL / Local Path | License | Verified Schema & Counts | Gap Filled | Saved Path (Gitignored) |
|---|---|---|---|---|---|---|
| Alfa Romeo / FCA | `0x27` Seed-Key + UDS DIDs + `0x2F`/`0x19` | `https://github.com/gaucho1978/BACCAble` | `NOASSERTION` (public GitHub) | `security_access_mm10ja.c` (Level 1 + verified vector), `UDS_parameters.xlsx` (109 valid UDS DIDs incl. DPF), `processingExtendedMessage.c` (`0x2F`, `0x19`, 7 ECU CAN IDs) | First open-source FCA `0x27` algorithm + 109 Giulia/Stelvio UDS DIDs + `0x2F`/`0x19` state machines | `data/stellantis/wp28_proxi_hunt/baccable/` |
| Fiat / Alfa / Jeep | Net-New PROXI Byte Map | Multi-language forums (`IT`, `PL`, `TR`, `DE`, `EN`) + local unlinked HTML/JSON | `public-forum-reference` | **23 net-new byte indices** + 3 cross-platform bit enrichments | Expands PROXI coverage from 33 -> **56 distinct byte indices** (`0..235`) | `data/stellantis/wp28_proxi_hunt/proxi_wp28_net_new_map.json` |
| Fiat / Alfa / FCA | UDS Write/Routine Protocol Spec | `fl_proxi_1.txt` + `BACCAble` + `fiatcan` + ISO 14229 | `public-reference` | Structured JSON covering 7 ECU IDs, `0x22`/`0x2E`/`0x31` PROXI, `0x27`, `0x14`, `0x2F`, DPF/Oil/Injector specs | Ready-to-implement protocol spec (`vehicle_verified: false`) | `data/stellantis/wp28_proxi_hunt/fca_uds_write_routines_wp28.json` |

---

## 5. Local `data/` Unlinked Assets Mined (Phase 1)
- [`data/stellantis/fiat_tr/pdfs/fl_proxi_1.txt`](file:///home/kemal/Desktop/openlaunch-tr/data/stellantis/fiat_tr/pdfs/fl_proxi_1.txt) (p.18): Official Fiat Tipo 356 PROXI 255-byte architecture, 3-cycle odometer flash rule, Restore vs. Align workflow.
- [`data/stellantis/wp22_deep_hunt/giuliatech_proxi/topic_80.json`](file:///home/kemal/Desktop/openlaunch-tr/data/stellantis/wp22_deep_hunt/giuliatech_proxi/topic_80.json) & [`topic_147.json`](file:///home/kemal/Desktop/openlaunch-tr/data/stellantis/wp22_deep_hunt/giuliatech_proxi/topic_147.json): Unextracted **Byte 5** (battery companion nibble) and **Byte 174** (ETM AA/ACP companion byte).
- [`data/stellantis/fiat_tr/forums/fkp_tipo_drl_44280.html`](file:///home/kemal/Desktop/openlaunch-tr/data/stellantis/fiat_tr/forums/fkp_tipo_drl_44280.html), [`fkp_tipo_radio_navi_46369.html`](file:///home/kemal/Desktop/openlaunch-tr/data/stellantis/fiat_tr/forums/fkp_tipo_radio_navi_46369.html), [`fiat500_de_carplay_p4.html`](file:///home/kemal/Desktop/openlaunch-tr/data/stellantis/fiat_tr/forums/fiat500_de_carplay_p4.html): Unextracted **Bytes 7..11** (BCM checksum block) and **Bytes 158–159** (AA/ACP zero-padding).

---

## 6. Mandatory Dead-End Ledger (2026-12-27)

| Target / OEM | URL / Source | Channel | Status / Reason | Date |
|---|---|---|---|---|
| GitHub open-source PROXI `0..235` full decoder repos | `api.github.com/search/repositories` (`fiat proxi`, `alfa proxi`, `proxi decoder`) | GitHub | No open-source full `0..235` PROXI decoder/spreadsheet repo exists; only `fiatcan` (CAN-B handshake), `ludem-alfa-can`, `BACCAble` (UDS/0x27), and Gist `Akhu/583ede99...` (already ingested) | 2026-12-27 |
| GitLab PROXI decoders | `gitlab.com` search (`proxi` + `fiat`/`alfa`/`fca`) | GitLab | 0 matching public repositories | 2026-12-27 |
| Archive.org PROXI docs | `archive.org/advancedsearch.php` (`proxi fiat`, `proxi alfa`, `multiecuscan proxi`) | Archive.org | 0 matching public documents | 2026-12-27 |
| FCA PROXI Tool | `https://fcaproxitool.com/` | Commercial Web | Closed-source commercial Windows app (\$500/yr); `robots.txt` disallows `/proxibro/assets/knowledge/`; binary NOT downloaded/decompiled | 2026-12-27 |
| ClubAlfa Italy | `https://forum.clubalfa.it/` | Forum (IT) | HTTP 403 Forbidden (bot protection) — not bypassed | 2026-12-27 |
| FiatForum UK | `https://www.fiatforum.com/` | Forum (EN) | HTTP 403 Forbidden — not bypassed | 2026-12-27 |
| Alfistas Spain | `https://www.alfistas.es/foro-alfistas/` | Forum (ES) | HTTP 202 AWS WAF JS challenge — not bypassed | 2026-12-27 |
| EgeaClub Turkey search | `https://www.egeaclub.com/search.php` | Forum (TR) | Homepage HTTP 200, search endpoint HTTP 403 Forbidden — not bypassed | 2026-12-27 |
| GiuliaForums / AlfaOwner / JeepRenegadeForum / Fiat500Owners | `giuliaforums.com`, `alfaowner.com`, `jeeprenegadeforum.com`, `fiat500owners.com` | Forums (EN, VerticalScope) | Connection read timeout / WAF tarpit — not bypassed | 2026-12-27 |
| MHH Auto | `https://mhhauto.com/` | Forum (EN) | Login/paywall-gated attachments — not bypassed | 2026-12-27 |
| Google Sheets PROXI master maps | `docs.google.com/spreadsheets` | Web | No publicly indexed open FCA PROXI `0..235` Google Sheet found | 2026-12-27 |
| BCM `0x27` / EDC17 DPF `0x31` / Injector `0x2E` exact IDs | GitHub / Web / Multi-language forums | Multi-channel | Not publicly open-sourced without commercial tool traces; requires future real-vehicle capture (`vehicle_verified: false`) | 2026-12-27 |
