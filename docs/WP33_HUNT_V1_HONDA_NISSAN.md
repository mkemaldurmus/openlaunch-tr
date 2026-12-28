# WP33 Deep Hunt Report — `v1.0` (`<= 2024`, Pre-Token/SGW) Honda / Acura & Nissan / Infiniti

- **Date:** `2026-12-28`
- **Scope:** Honda / Acura (`2004–2023`, 29-bit `18DAxxF1`) & Nissan / Infiniti (`2004–2023`, non-`ddt4all` + Consult III)
- **Safety / Provenance:** All staged artifacts live under gitignored `data/staged/wp33_v1_honda_nissan/` with `manifest.json` (SHA-256, URL, license, `vehicle_verified: false`). No `.rs`, `.py`, `PLAN.md`, or SQLite files were modified. No paywalls, logins, Cloudflare, or cracks were bypassed.

---

## 1. Existing SQLite Baseline (`data/openlaunch_unified.sqlite`, `mode=ro`)

| Table | `honda` | `acura` | `nissan` | `infiniti` | Notes |
|---|---:|---:|---:|---:|---|
| `routines` | `206` | `0` | `11,571` | `1` | Honda: only `erdesigns-delphi-obd` (`203`) + `service-routines.json` (`3`). Nissan: `11,556` `ddt4all`, only `15` non-`ddt4all` (`erdesigns-delphi-obd`). |
| `dids_pids` | `37,265` | `1,773` | `30,379` | `1,966` | Honda dominated by `hondascan.db` (`29,440`). Nissan dominated by `ddt4all` (`22,169`) + `OBDb`. |
| `proxi_coding` | `28` | `0` | `4,433` | `0` | Honda: `erdesigns-delphi-obd` only. Nissan: `4,430` `ddt4all`, `3` `erdesigns`. |
| `ecu_topology` | `79` | `24` | `182` | `15` | Honda already has 29-bit `18DAF1xx` pairs via `css-vehicle-can-dbc-files` + `caruspex` + `OBDb`. Nissan already has `727/735/74C/760/763/764/768/778/77C/79A/7E8/7E9` + `18DAF12D` + `ddt4all` (`80`). |
| `seedkey_refs` | `0` (`brand` tag!) | `0` | `12` | `0` | **Labeling gap found:** `UnlockECU/db.json` has `1,895` `HONDA_L1_*` (`HondaAlgo1`) rows mis-tagged with `brand='mercedes'`. Nissan has `12` `ddt4all` rows only. |

---

## 2. `url_ledger.py check` Matrix (`NEW_URL` vs `SKIP`)

| URL | Ledger Status | Action Taken |
|---|---|---|
| `https://github.com/bouletmarc/HondaReflashTool` | `NEW_URL` | **STAGED (high value)** — selective fetch of `ECUS_KEYS.txt`, `Class_Cypher.cs`, `BootLoaderSumBytesList.txt`, `OBD2.txt`, `GForm_Main.cs`, `frmOBD2Scan.cs`, etc. (no `.dll`/`bin/`/`obj/`). |
| `https://github.com/alexey-bass/honda-hds-help` | `NEW_URL` | **STAGED (high value)** — `Help.html` (`8.1 MB`, `20,315` unique HDS mnemonics). |
| `https://github.com/AutotronicCommunity/Honda_Keihin_KLine_Protocol` | `NEW_URL` | **STAGED (reference)** — Keihin K-Line `10400 bps` wake/init + table query trace. |
| `https://github.com/dalathegreat/Nissan-Leaf-Bruteforce-Upgrade` | `NEW_URL` | **STAGED (MIT ref)** — Leaf cluster CAN bridge firmware C source. |
| `https://github.com/kodiakbadd/VehicleDiagnostic` | `NEW_URL` | **STAGED (low-conf ref only)** — contains legacy Consult-I (`0xD0`/`0x5A`/`0xD3`/`0xC3`/`0xE1`), **not** Consult-III CAN/UDS routines. |
| `https://github.com/huhwhatbruh/HondaDiagnosticSuite` | `SKIP` (`DOWNLOADED_INGESTED`, `rows=126541`) | Skipped per ledger. |
| `https://github.com/Caldis/fl5-can-signals` | `SKIP` (`DOWNLOADED_INGESTED`, `rows=431`) | Skipped per ledger. |
| `https://github.com/irudoy/cansult` | `SKIP` (`DOWNLOADED_INGESTED`, `rows=41`) | Skipped per ledger. |
| `https://github.com/milos-silni/qashqai-obd` | `SKIP` (`DOWNLOADED_INGESTED`, `rows=19`) | Skipped per ledger. |
| `https://github.com/jglim/UnlockECU` | `SKIP` (`DOWNLOADED_INGESTED`, `rows=5276`) | Skipped per ledger. |
| `https://github.com/openvehicles/Open-Vehicle-Monitoring-System-3` | `SKIP` (`CHECKED_NO_DATA`, `rows=0`) | Skipped per ledger. |
| `https://github.com/dalathegreat/leaf_can_bus_messages` | `SKIP` (`DOWNLOADED_INGESTED`, `rows=1818`) | Skipped per ledger. |
| `https://github.com/balrog-kun/nissan-qashqai-can-info` | `SKIP` (`DOWNLOADED_INGESTED`, `rows=869`) | Skipped per ledger. |
| `https://github.com/rusefi/HondaDiagnosticSuite` | `NEW_URL` | Not cloned (excluded per prompt: outside `hondascan` / `HondaDiagnosticSuite`). |
| `https://github.com/fenugrec/nisprog` / `npkern` | `NEW_URL` | Not cloned (excluded per prompt: outside `nisprog`). |
| `https://github.com/ukoda/NissanLeafCANData` | `NEW_URL` | Not cloned (`51 MB`, raw CAN logs; `leaf_can_bus_messages` already ingested). |
| `https://github.com/kerpz/ArduinoHondaOBD` | `NEW_URL` | Not cloned (older 3-pin/OBD1 Arduino translator, not 29-bit `18DAxxF1` UDS). |
| `https://github.com/camanit/motostudio.ctar.tech` | `NEW_URL` | Not cloned (motorcycle AI remap web app, no automotive `18DAxxF1` service table). |

---

## 3. Verified Net-New Findings & Exact Hex Commands / Algorithms

### A. Honda / Acura `0x27` Seed-Key (`bouletmarc/HondaReflashTool` — **outside** `hondascan`/`HondaDiagnosticSuite`/`UnlockECU`)
1. **`0x27 0x01` (16-bit seed/key — `Class_Cypher.cs` + `ECUS_KEYS.txt`):**
   - `ECUS_KEYS.txt` contains **4,749** Honda/Acura ECU part-number -> `(k0, k1, k2)` key triplet mappings (`2.5x` larger than `UnlockECU/db.json`'s `1,895` rows!).
   - Format: `PART_NUM|K0K1K2_HEX12|SUFFIX` (e.g. `1K001-R9C-A530..|122208180223|123456`).
   - Verified formula (big-endian `u16`):
     ```text
     key = (((k2 != 0 ? (seed * k1) % k2 : seed * k1) ^ (seed + k0)) & 0xFFFF)
     ```
2. **`0x27 0x41` (32-bit seed/key — `Class_Cypher.cs`):**
   - Verified formula (`u32`):
     ```text
     num6 = rotl32(KeyBytes1 + seed, r1)
     num7 = rotr32(KeyBytes2 + seed, r2)
     key  = (num6 ^ num7 ^ ((seed & 0xFFFF) * (seed >> 16))) + FinalAdder
     ```
   - Verified model constants in repo:
     - Civic `2006–2010` (`alg 0x01`): `Key1 = AE 0D 23 FF`, `Key2 = 40 65 58 B3`, `r1=2, r2=0, FinalAdder=0`
     - Ridgeline `2006–2013` (`alg 0x04`): `Key1 = 16 A4 AB B0`, `Key2 = BF E8 5A 6D`, `r1=1, r2=0, FinalAdder=0`
     - CR-V `2007–2010` (`alg 0x08`): `Key1 = 6D 75 32 AC`, `Key2 = 9D 62 3B 64`, `r1=2, r2=0, FinalAdder=0`
     - Acura RDX `2007–2012` (`alg 0x1A`, WIP): `Key1 = 67 E9 76 C1`, `Key2 = 78 3E 17 39`, `r1=2, r2=0, FinalAdder=0`
     - Honda Freed `2011–2013` (`alg 0x20`, WIP): `Key1 = 95 58 3E 2C`, `Key2 = F3 96 B5 6F`, `r1=3, r2=0, FinalAdder=0`
3. **Observed UDS service sequences in `GForm_Main.cs`:**
   - Extended session: `10 03` (allowed in `RealReadOnly`)
   - Programming session (blocked in real tiers): `10 02`
   - Routine control references: `31 01 FF 00`, `31 01 FF 01` (flash/erase — reference only, **blocked** in real tiers!)
   - Security access modes enumerated: `27 01`, `27 03` (no cypher yet), `27 05` (no cypher yet), `27 35`, `27 41`

### B. Honda HDS Mnemonic & Procedure Help Corpus (`alexey-bass/honda-hds-help/Help.html`)
- `8,127,226` bytes, SHA-256 prefix `0b88eb2dd1c108c4`, **`20,315` unique mnemonics**:
  - `ABS`: `484` | `TPMS`: `226` | `DPF`: `199` | `EPS`: `110` | `EPB`: `73` | `Oil`: `54` | `Injector`: `49` | `VSA`: `44` | `SAS`: `20` | `Maint`: `2` | `Neutral`: `1`
  - Useful for enriching HDS DTC/parameter/procedure descriptions (e.g., `4R_MET_RESET_OILATF`, `4R_HABS_SAS_WRT`, `4R_CANDIE_DEXEC_DPF_0`, `4R_CANEPB_CPS2`, `4R_PDI_INS_INJTEST`). Note: prose/HTML help only — does **not** include raw `18DAxxF1` CAN payload bytes.

### C. Honda Keihin K-Line (`AutotronicCommunity/Honda_Keihin_KLine_Protocol`)
- Wake-up & init (`10400 bps`, Tx low `70 ms` / high `120 ms`):
  - Wake: `FE 04 72 8C` -> `0E 04 72 7C`
  - Init: `72 05 00 F0 99` -> `02 04 00 FA`
  - Request ECM ID: `72 05 71 00 18` -> `02 0F 71 00 ...`
  - Query table `ZZ`: `72 05 71 ZZ CS`, checksum `CS = (0x100 - (sum & 0xFF)) & 0xFF`

### D. Nissan / Infiniti Session & Consult-III Status
- **Nissan `10 C0` / `10 81`:** Verified across community references (`askmike.how`): `10 C0` is Nissan's manufacturer/extended diagnostic session (with `3E 80` TesterPresent keep-alive), and `10 81` is standard KWP2000 diagnostic session (`50 81`).
- **CVT deterioration reset / `dCi` DPF / EPB / ABS bleed raw hex:** No new open-source raw hex payload repository beyond `ddt4all` + `OBDb` + `erdesigns-delphi-obd` was found publicly on GitHub/GitLab. Apps like `CVTz50` and `Consult III Plus` keep their exact `7E1` (`TCM`) reset payloads closed-source.
- **Nissan `0x27` seed-key outside `nisprog`:** None publicly indexed on GitHub (Hitachi `SH7055`/`SH7058`/`SH72531` and SID305/EDC16/EDC17 keys remain in closed tools or `nisprog`/`npkern`).

---

## 4. Dead-End Ledger (`2026-12-28`)

| Target / OEM | URL / Source | Channel | Status / Reason | Date |
|---|---|---|---|---|
| Honda HDS | `https://github.com/alexey-bass/honda-hds` | GitHub API | `HTTP 404 Not Found` (only `honda-hds-help` exists) | 2026-12-28 |
| Nissan `0x27` seed-key (non-`nisprog`) | GitHub code/web search (`hitachi`/`sh7058`/`sh72531`/`sid305`) | GitHub | No public open-source repo indexed outside `nisprog`/`npkern` | 2026-12-28 |
| Nissan Consult-III `CVT` deterioration reset raw hex | GitHub / `cvtz50.com` / web | Web / GitHub | Closed-source proprietary in CVTz50 / Consult III Plus; no open payload table beyond `ddt4all` | 2026-12-28 |
| Nissan `VehicleDiagnostic` | `https://github.com/kodiakbadd/VehicleDiagnostic` | GitHub | Legacy Consult-I (`0xD0`/`0x5A`/`0xD3`/`0xC3`/`0xE1`) only; no Consult-III CAN/UDS routines | 2026-12-28 |
| Honda `i-DTEC` DPF / EPB / Maintenance Minder raw `18DAxxF1` hex | GitHub / Drive2 / GitLab | Web / GitHub | Only HDS prose/mnemonics (`honda-hds-help`) & `hondascan.db` read DIDs publicly available; no open write/routine hex dump found | 2026-12-28 |

---

## 5. Recommended Next Steps (for Integration Agent)
1. **Fix `UnlockECU` brand tag bug:** Re-tag the `1,895` `HONDA_L1_*` rows in `seedkey_refs` from `brand='mercedes'` to `brand='honda'`.
2. **Ingest `HondaReflashTool/ECUS_KEYS.txt` (`4,749` rows):** Merge with `UnlockECU` in `seedkey_refs` (preserving `source`, `license="unlicensed-public-github"`, `vehicle_verified=false`) and implement `GetKey01` / `GetKey41` as read-only reference tests.
3. **Ingest `honda-hds-help/Help.html` (`20,315` unique mnemonics):** Parse into a lightweight `manuals`/glossary table or Honda HDS lookup JSON under gitignored `data/honda/`.
4. **Update `url_ledger`:** Run `python3 -B tools/url_ledger.py sync --strict` after importing the staged files.
