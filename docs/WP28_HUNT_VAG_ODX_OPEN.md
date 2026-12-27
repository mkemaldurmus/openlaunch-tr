# WP28 Deep Hunt Report — Open VAG `.odx` / `.pdx` / ASAM MCD-JSON, Write/Adaptation/Routine Schemas & `tools/byo_import.py` Audit

**Date:** 2026-12-27  
**Hunter:** WP28 Hunter 3 (`automotive-deep-hunt` Phases 1–4, Multi-Language `DE`/`RU`/`PL`/`CS`/`EN`/`ZH`, Multi-Channel `GitHub`/`GitLab`/`Codeberg`/`Gitee`/`Archive.org`)  
**Scope:**
1. Hunt legitimately open-source `.odx`, `.odx-d`, `.pdx`, and `mcd-extract` / ASAM MCD-JSON repositories containing real VAG UDS `0x22` DIDs, measuring values, or ECU definitions — without duplicating WP18/WP19/WP22/WP23/WP24 assets.
2. Hunt additional open-source VAG UDS `0x22` / adaptation (`0x2E`) / basic settings & routines (`0x31`) / output & actuator tests (`0x2F`) / DTC clear (`0x14`) / long-coding (`0x22`/`0x2E 0x0600`) / service-reset & OBDeleven/CarScanner open community lists.
3. Conduct a strict **read-only audit** of `tools/byo_import.py` against real `.odx`, `.odx-d`, and `.pdx` files (covering both read-only DID/DTC extraction and write/adaptation/routine/IO-control/DTC-clear/long-coding coverage).

**Policy & Guardrails:** Personal / non-commercial (`AGENTS.md` §5); all downloads strictly under gitignored `data/vag/wp28_odx_hunt/` (**5 directories, 245 files, 4.2 MB**, `lfs_stubs=0`, `crack_hits=0`); **ZERO** pirated ODIS installers, Ross-Tech `.clb`/`.rod` cracks, or paywall/login/Cloudflare bypasses; **NO edits** to `.rs`, `tools/`, `PLAN.md`, `AGENTS.md`, `openlaunch_unified.sqlite`, or git state; every imported/parsed record keeps `vehicle_verified: false` and never relaxes `--mode real` or MCP read-only safety gates.

---

## 1. Phase 1 — Local `data/` Unlinked ODX, MCD & VAG Write/Routine Asset Audit

Before downloading anything, we audited all existing `.odx`/`.odx-*`/`.pdx` files and VAG diagnostic repositories already on disk to avoid duplication:

| Local Asset Path | Exact Files / Status | Real Diagnostic Content & Unlinked Value |
|---|---|---|
| `data/vag/odx/VI_VW36X_001001.odx` | 1 `.odx` (`ODX-V` `VEHICLE-INFO-SPEC`, 7.2 KB) | Real VW36X platform logical-link topology (`LL_AllOBDSyste`, `LL_AllUDSSyste`, `LL_TelepUDS`, `LL_AllEmissRelatUDSSyste`, `CP_CanFuncReqId` `0x700`/`0x703`, `CAN1 500kBit` pins 6/14). Currently yields **0 rows** in `byo_import.py` (see §5). |
| `data/vag/mcd-diag-rs/` | Sparse checkout (`crates/mcd-flash/` only + `legacy.odx`/`modern.odx` ODX-F fixtures) | **Missing 9 of 10 crates** (`mcd-schema`, `mcd-db`, `mcd-extract`, `mcd-pbl`, `mcd-objects`, `mcd-strings`, `mcd-cli`, `mcd-pack-gui`, `mcd-diag-gui`)! Full BSD-3-Clause repo fetched into `wp28_odx_hunt/mcd-diag-rs-full/`. |
| `data/staged/seedkey_and_routines/mqb_contitool/` | Already on disk (`perkthefox/mqb_contitool`) | Contains **`src/contitool/core/dtc_j533.py`** (**782 lines** of MQB J533 Gateway 24-bit UDS DTCs → ODIS display codes + EN/RU descriptions), `workflows.py` (`0x22`/`0x2E 0x0600` long coding read/write/verify, `0x14` DTC clear, `0xF19E`/`0xF1A2` ODX variant IDs). **Not duplicated** in WP28. |
| `data/staged/seedkey_and_routines/vag-kw1281test/` | Already on disk (`gmenounos/kw1281test`) | Open C# KWP1281/KWP2000 diagnostic tool (adaptations, login, coding, measuring blocks, EDC15/16, clusters). **Not duplicated** in WP28. |
| `data/ev/iternio-ev-obd-pids/` & `data/ev/evdash/` | Already on disk (`Iternio-Planning-AB/ev-obd-pids`, `nickn17/evDash`) | Already hold ABRP EV JSON PIDs and `evDash` `CarVWID3.cpp` / e-Up! UDS `0x22` command queues. **Not duplicated** in WP28. |
| `data/vag/wp22_deep_hunt/{odxtools,odx-converter,autors-odx}/` & `data/test_tools/uds_emulators/EcuBus-Pro/test/odx/` | Existing open `.odx-d` / `.pdx` test fixtures (`somersault.pdx`, 6 `synthetic-odx/*.odx-d`, `UDS-ExampleEcu-5.2.1.pdx`, `UDS-ExampleEcu-5.2.0.odx-d`, `sample_vehicle.odx`) | Used as ground-truth empirical test suite for our read-only `tools/byo_import.py` audit (§5). |

---

## 2. Verified Downloaded Hits (`data/vag/wp28_odx_hunt/`, 4.2 MB, 245 files, `lfs_stubs=0`)

Every repository below is legitimately open-source / public, verified against raw bytes (non-HTML, non-LFS, zero crack/DRM code), and trimmed of non-diagnostic media/binaries.

| Local Path (`data/vag/wp28_odx_hunt/...`) | OEM / Scope | Data Type | Source URL & HEAD SHA | License | Verified Payload, Schema & Counts | Gap Filled & Recommended Path |
|---|---|---|---|---|---|---|
| `mcd-diag-rs-full/` | **VAG (VW / Audi / Škoda / SEAT — MQB/MLB/MEB UDS, TP 2.0, DoIP)** | Complete **ASAM MCD-JSON** schema (`mcd-schema`), extractor (`mcd-extract`), format spec (`crates/mcd-db/FORMATS.md`, 821 lines) & Rust UDS stack | `https://github.com/bri3d/mcd-diag-rs` (`3c4306121611`) | `BSD-3-Clause` | **1.5 MB**, 121 files across **10 crates** (`mcd-schema`, `mcd-db`, `mcd-extract`, `mcd-objects`, `mcd-pbl`, `mcd-strings`, `mcd-flash`, `mcd-cli`, `mcd-pack-gui`, `mcd-diag-gui`). Defines exact flattened JSON schemas for all 10 VAG MCD sections: `MWB_*` (`0x22`), `ADP_*` (`0x2E`), `VRC_*` (`0x0600`), `DTCDOP_*` (`0x19`), `FF_*` (`0x19 0x06`), `PAT_*` (`0xF19E`/`0xF1A2`), `BS_*` (`0x31`), `OT_*` (`0x2F`), `SVC_*` (`0x14`/`0x27`), `routing.json` (11-bit/29-bit/DoIP/TP2.0) | **Primary open ASAM MCD-JSON standard** for extending `tools/byo_import.py` to ingest user-extracted VAG MCD-JSON (`MWB`/`ADP`/`VRC`/`BS`/`OT`/`SVC`/`DTCDOP`/`routing.json`) cleanly (`NON_DATA_CODE` / schema reference). |
| `extratone-obd/` | **Audi Q8 (MLB-Evo), Škoda Superb iV (MQB), VW Passat (MQB)** | Real **OBDeleven** full-vehicle ECU/ODX/adaptation/long-coding backup logs | `https://github.com/extratone/obd` (`9eed73535dd9`) | `unlicensed-public-github` | **2.0 MB**, 15 files (**~86,000 non-duplicate lines**): `input/audi-q8.txt` (31,192 lines: **41 ECUs**, **34 ODX variant names** e.g. `EV_ACCBOSCHAU65X`, **40 adaptation blocks**, **27 long-coding dumps**), `input/skoda-superb.txt` (721 lines: **36 ECUs**, **36 ODX names** e.g. `EV_ECM14TFS01104E906024AE`, `GSG DQ400E`), `input/vw-passat.txt` (848 lines: **24 ECUs**, **24 ODX names**), `02022024-124150.txt` (38,995 lines: **12 ECUs**, **76 adaptation blocks**), `centralelectrics/OBDeleven_Log.txt` (5,303 lines) + `translated.md` (5,302 lines EN-translated MQB BCM `09` adaptations), `control/5f/OBDeleven_Log.txt` (1,926 lines), `brakes/OBDeleven_Log.txt` (675 lines), `dashboard/modified.txt` (605 lines), `eleven/history.txt` (1,844 lines) | Fills real-world **OBDeleven full adaptation channel & long-coding reference** for **Audi Q8, Škoda Superb iV, VW Passat** + 94 real `EV_*` ODX variant ↔ ECU part-number mappings (`vehicle_verified: false`). |
| `opensovd-cda-odx/` | **Cross-OEM / OpenSOVD ASAM ODX** | Open **`.odx-d`**, **`.odx-c`**, **`.odx-cs`**, and compiled **`.mdd`** diagnostic test containers | `https://github.com/eclipse-opensovd/classic-diagnostic-adapter` (`testcontainer/odx/`) | `Apache-2.0` | **452 KB**, 19 files: **4 `.odx-d`** (`UDS_Ethernet_DoIP.odx-d`, `UDS_Ethernet_DoIP_DOBT.odx-d`, `KWP2000_KLine.odx-d`, `DMC_DoIP.odx-d`), **2 `.odx-c`**, **3 `.odx-cs`**, **7 `.mdd`** (`FLXC1000.mdd`, `FLXCNG1000.mdd`, `FSNR2000.mdd`, `HOVR4000.mdd`, `JGWT5000.mdd`, `TMCC3000.mdd`, `functional_groups.mdd`) | Adds **4 Apache-2.0 protocol-layer `.odx-d`** (DoIP + KWP2000 K-Line) + **7 `.mdd`** fixtures for `byo_import.py` regression testing. |
| `obd-tools-logic/` | **VAG (OBDeleven / MIB2 / Coding)** | Open TypeScript parsers for **OBDeleven backups**, **long-coding diff**, and **MIB2 SVM XOR** | `https://github.com/itsEzz/obd-tools` (`d821b7b1d25f`, `src/lib/{logic,schemas}/`, `pr-codes.ts` excluded to avoid WP22 duplicate) | `MIT` | **92 KB**, 17 files: `backup-converter.ts` + unit tests (parses OBDeleven `.txt` backups into structured CSV), `coding-compare.ts` + tests (byte/bit diff), `svm.ts` + tests (VAG MIB2 SVM `0xC9D2` XOR calculator), `hex-to-binary.ts` | Direct MIT parser reference for ingesting OBDeleven backups (including `extratone-obd/` above) into `openlaunch_unified.sqlite` (`NON_DATA_CODE`). |
| `vag-kw1281/` | **VAG Legacy K-Line (Audi A6 2.5L TDI / PQ)** | Arduino **KWP1281** client + ECU simulator with real captured frames | `https://github.com/muki01/VAG_KW1281` (`1860b11a4c70`, trimmed of schematics/images) | `GPL-3.0` | **188 KB**, 12 files: `VAG_KW1281/{VAG_KW1281,KW1281,Functions}.ino`, `Codes.h` (real Audi A6 `4Z7907401B` 2.5L TDI KWP1281 init, live-data `0x29`/`0xE7`, DTC `0x07`, clear `0x05`, basic-setting/adaptation `0x28`, output-test `0x04` frames) + `Basic_KW1281_Simulator/` | Compact GPL-3.0 KWP1281 simulator & captured Audi A6 frame fixture for cross-testing K-Line/KWP1281 (`NON_DATA_CODE`). |

> **Honesty Note on Public VAG `.odx`/`.pdx` Databases:** Across all 6 languages (`DE`/`RU`/`PL`/`CS`/`EN`/`ZH`) and all channels (`GitHub`/`GitLab`/`Codeberg`/`Gitee`/`Archive.org`), **no legally open-source repository redistributes Volkswagen AG's proprietary ODIS `.odx-d`/`.pdx` ECU databases (`EV_ECM*`, `EV_BCM*`, `EV_Gatew*`)** — they remain copyrighted VW AG IP. The clean, legal, open-source architecture is: (1) use `bri3d/mcd-diag-rs` (`BSD-3-Clause`) or `kartoffelpflanze/ODIS-project-explorer` against a user's own local ODIS MCD database to emit standardized **ASAM MCD-JSON**, and (2) import user-supplied `.odx`/`.odx-d`/`.pdx`/MCD-JSON locally via `tools/byo_import.py` (`license="user-supplied-local"`, `vehicle_verified=0`).

---

## 3. Open-Source VAG Write / Adaptation / Routine / Output-Test / Long-Coding / Service-Reset Schemas

Based on `bri3d/mcd-diag-rs` (`crates/mcd-schema/src/` + `crates/mcd-db/FORMATS.md`), `perkthefox/mqb_contitool`, and `extratone/obd`, below are the exact open-source UDS service schemas for VAG write & maintenance workflows (**strictly reference metadata, `vehicle_verified: false` — never weakens `--mode real` / `SafetyMode::RealReadOnly` or MCP read-only locks**):

| VAG Function | UDS Service & Wire Format | Open-Source `mcd-schema` JSON File & Struct | Key Protocol & Schema Details |
|---|---|---|---|
| **Measuring Values (Live Data)** | `0x22 <DID_hi> <DID_lo>` → `0x62 <DID> <payload>` | `PIDs/MWB_{BV,EV}_*.json` → `Vec<DidDef>` | `did: u32` (u16), `long_name_id` (`MAS*`/`IDE*`), `structure` → `parameters[]` → `dop` (`IDENTICAL` / `LINEAR` formula `"(A + (x * B)) / C"` / `TEXTTABLE` / `MUX` / `END-OF-PDU-FIELD`), `units.display_name`, `bit_position` (LSB-first), `encoding` (`NONE`/`2C`/`ISO-8859-1`). |
| **Adaptations (Write / Service Reset)** | Read: `0x22 <DID_hi> <DID_lo>`<br>Write: `0x2E <DID_hi> <DID_lo> <data>` *(often requires `0x10 0x03` + `0x27` PIN e.g. `31347`/`20103`)* | `Adapts/ADP_{BV,EV}_*.json` → `Vec<DidDef>` | Exact same `DidDef` / `Structure` / `Parameter` / `Dop` schema as `MWB_*`. Includes **Service Reminder Indicator (SRI) / Oil & Inspection Reset** channels on `BV_DashBoardUDS` (`0x714`/`0x77E`) and BCM `09` (`0x710`/`0x77A` or `0x70E`) channels (also observed in real OBDeleven dumps in `extratone-obd/`). |
| **Long Coding / Variant Coding** | Read: `0x22 0x06 0x00`<br>Write: `0x2E 0x06 0x00 <coding_bytes>` | `Coding/VRC_{BV,EV}_*.json` → `Vec<DidDef>` (`did: 1536` = `0x0600`, `IDE00003 - VW Coding Value`) | Fixed-length byte array (`byte_size`, e.g. 8–30 bytes) decomposed into bit-level `Parameter` entries (`byte_position`, `bit_position`, `bit_length`, `bit_mask`, `TEXTTABLE` enum values). Confirmed in `mqb_contitool/src/contitool/can/workflows.py` (`APP_ONLY_DIDS = (0xF197, 0x0600)`, readback verification after `0x2E 0x0600`). |
| **Basic Settings / Service Routines** *(EPB caliper open/close, DPF service regen, throttle/DSG/steering calibration, reset all adaptations)* | Start: `0x31 0x01 <RID_hi> <RID_lo> [option_record]`<br>Stop: `0x31 0x02 <RID_hi> <RID_lo>`<br>Results: `0x31 0x03 <RID_hi> <RID_lo>` | `BasicSettings/BS_{BV,EV}_*.json` → `BasicSettingsFile { ev_short_name, routines: Vec<Routine> }` | Each `Routine` carries `rid: u32` (16-bit e.g. `0x0366` `"Reset of all adaptions"`), `request: Option<Structure>` (may include `CODED-CONST` `default_value` bytes like `0x400000`), and `result: Option<Structure>` (`Routine Results` + `Routine Status` `TEXTTABLE`). Merge `BS_BV_<bv>.json` (full RID table) with `BS_EV_<ev>.json` (actual request/result schemas). |
| **Output / Actuator Tests** (*Stellglieddiagnose*) | `0x2F <DID_hi> <DID_lo> <ctrlParam> [control_state]` (`0x00`=ReturnControl, `0x01`=Reset, `0x02`=Freeze, `0x03`=ShortTermAdjustment) | `OutputTests/OT_{BV,EV}_*.json` → `OutputTestsFile { ev_short_name, tests: Vec<OutputTest> }` | Each `OutputTest` carries `did: u32` (16-bit), `embeds_control_parameter: bool` (**critical VAG nuance:** when `true`, `control_data` already begins with the UDS `controlParameter` byte so caller must NOT prepend `0x03`!), and `control_data: Option<Structure>`. |
| **DTC Read & Clear** | Read: `0x19 0x02 <statusMask>` (+ `0x19 0x06 <3B_DTC> 0xFF` freeze-frame)<br>Clear: `0x14 0xFF 0xFF 0xFF` | `DTCs/DTCDOP_*.json` → `Vec<Dtc>`<br>`FreezeFrame/FF_*.json` → `Vec<FreezeFrameRecord>`<br>`Services/SVC_<bv>.json` → `DiagService` (`semantic: "FAULTCLEAR"`, `DiagnServi_ClearDiagnInfor`) | 24-bit UDS DTC → 7-char SAE J2012 (`['P','C','B','U'][(code>>22)&3] + hex(code & 0x3FFFFF)`). `ServicesFile` also distinguishes `Addressing::Physical` vs `Addressing::Functional` (`CP_RequestAddrMode`). |
| **ECU Variant Detection & Routing** | Read `0x22 0xF1 0x9E` (ODX File ID) + `0x22 0xF1 0xA2` (ODX Version) | `Patterns/PAT_*.json` → `EcuVariantPattern`<br>`Routing/<platform>/routing.json` → `RoutingTable` | Matches `(odx_file_identifier, odx_file_version)` to exact `EV_*` overlay; supports 11-bit (`0x7E0`/`0x7E8`), 29-bit (`0x17FCxxxx`/`0x17FExxxx`), DoIP, and VW TP 2.0 addressing. |

---

## 4. Read-Only Audit of `tools/byo_import.py` Against Real `.odx` / `.odx-d` / `.pdx` Files

We executed a read-only programmatic audit of `tools/byo_import.py` (`parse_odx_file` / `parse_pdx_file` / `_parse_odx_root`, lines 564–867) against **13 real open `.odx` / `.odx-d` / `.pdx` files** on disk (zero edits to `tools/byo_import.py` or `openlaunch_unified.sqlite`).

### 4.1 Empirical Test Matrix

| File Tested | Extension (`in SUPPORTED_EXTS`?) | ODX Layer Type | `byo_import.py` Actual Output | Expected / Ground Truth in XML |
|---|---|---|---|---|
| `data/vag/odx/VI_VW36X_001001.odx` | `.odx` (`True`) | `VEHICLE-INFO-SPEC` (`ODX-V`) | **0 rows** (`ecus=0`) | **4 `LOGICAL-LINK`s** (`LL_AllOBDSyste`, `LL_AllUDSSyste`, `LL_TelepUDS`, `LL_AllEmissRelatUDSSyste`) + `CP_CanFuncReqId` (`0x700`/`0x703`) + `CAN1` pins 6/14 |
| `data/vag/mcd-diag-rs/.../legacy.odx` & `modern.odx` | `.odx` (`True`) | `FLASH` (`ODX-F`) | **0 rows** (silent) | Flash metadata (`FLASH-DATA` / `DATA-BLOCK` — should be cleanly flagged as ODX-F flash container, not silent 0) |
| `data/vag/wp22_deep_hunt/odxtools/examples/somersault.pdx` | `.pdx` (`True`) | `DIAG-LAYER-CONTAINER` (ZIP) | `ecus=3`, `odx_service=8`, `odx_did=0`, `routines=0` | Parses basic services & 3 ECU variants; no `0x22`/`0x31` DIDs in somersault |
| `data/vag/wp22_deep_hunt/odx-converter/.../base-variant.odx-d` | **`.odx-d` (`False`!)** | `DIAG-LAYER-CONTAINER` (`ODX-D`) | `ecus=1`, `dtcs=2`, `odx_service=5`, `odx_did=0`, `routines=0` | Rejected by CLI extension filter unless inside `.pdx`; `RQ_ReadDataByIdentifier` (`0x22`) & `RQ_AllParamTypes` (`0x31`) use dynamic param DIDs |
| `data/test_tools/.../UDS-ExampleEcu-5.2.1.pdx` & `UDS-ExampleEcu-5.2.0.odx-d` | `.pdx` (`True`) / **`.odx-d` (`False`!)** | Full ASAM `ODX-D` (114 `REQUEST`s) | `ecus=2`, `dtcs=6`, **`odx_did=3`**, **`routines=0`**, **`proxi_coding=0`**, `odx_service=86` | **17** `0x22` read DIDs (**14 missed = 82% loss!**), **8** `0x2E` write DIDs (**0 classified!**), **16** `0x31` RoutineControl requests (**16 missed = 100% loss!**), **4** `0x2F` IO-Control requests (**0 classified!**), **1** `0x14` ClearDTC (**not tagged!**) |
| `wp28_odx_hunt/opensovd-cda-odx/odx/base/{UDS_Ethernet_DoIP,UDS_Ethernet_DoIP_DOBT,KWP2000_KLine,DMC_DoIP}.odx-d` | **`.odx-d` (`False`!)** | `PROTOCOL` layers (`ODX-D`) | **0 rows** on all 4 files | Protocol-layer `PROTOCOL` / `DIAG-SERVICE` definitions skipped because parser only scans `BASE-VARIANT` + `ECU-VARIANT` |
| `data/test_tools/uds_emulators/udslib/docs/examples/sample_vehicle.odx` | `.odx` (`True`) | Custom/minimal ODX | **0 rows** | 0 `REQUEST` nodes |

### 4.2 Eight Concrete Gaps & Bugs Found in `tools/byo_import.py` (Read-Only Findings)

1. **CRITICAL BUG — 16-bit `CODED-CONST` Truncation (Causes 82% DID Loss & 100% Routine Loss!):**
   - At lines 674–684, `_parse_odx_root` reads each `<PARAM>`'s `CODED-VALUE` and executes `consts[byte_pos] = val & 0xFF`, ignoring `<BIT-LENGTH>` (which in standard ASAM ODX-D is **`16`** for 2-byte DIDs at `BYTE-POSITION=1` and 2-byte RIDs at `BYTE-POSITION=2`!).
   - Consequently, `if sid == 0x22 and 1 in consts and 2 in consts:` **fails on 14 of 17 `0x22` DIDs** in `UDS-ExampleEcu-5.2.0.odx-d` (e.g. `0xF18C` SerialNumber, `0xF189` EcuIdentification, `0x00A0` Variant_Coding, `0x0108` OdometerValue, `0x0107` Voltage), and `if sid == 0x31 and 2 in consts and 3 in consts:` **fails on all 16 of 16 `0x31` routines** (`0x0203`, `0x0202`, `0xFF00`, `0xFF01`)!
   - **Fix recommendation:** Read `<DIAG-CODED-TYPE><BIT-LENGTH>` (or check `val > 0xFF`): when `bit_length == 16` (or `val > 0xFF`), split big-endian into `consts[byte_pos] = (val >> 8) & 0xFF` and `consts[byte_pos + 1] = val & 0xFF` (and handle 24/32-bit similarly).
2. **Missing `0x2E` (WriteDataByIdentifier) & `0x0600` (VAG Long Coding) Extraction:**
   - `_parse_odx_root` has **no branch for `sid == 0x2E`**. All 8 `0x2E` write services (`RQ_Variant_Coding_Write`, `RQ_Mirror_Settings_Write`, etc.) fall through to generic `odx_service` in `dids_pids` (with truncated `request_constants_hex`), and `proxi_coding` receives **0 rows**.
   - **Fix recommendation:** Extract `sid == 0x2E` (with 16-bit DID) as `kind="odx_write_did"` (or `proxi_coding` with `kind="odx_long_coding"` when `did == "0600"` or semantic/name indicates coding/adaptation), always tagged `vehicle_verified=0`.
3. **Missing `0x2F` (InputOutputControlByIdentifier — Output / Actuator Tests) Extraction:**
   - `_parse_odx_root` has **no branch for `sid == 0x2F`**. All 4 `0x2F` services (`ReturnControl` `0x00`, `Reset` `0x01`, `Freeze` `0x02`, `ShortTermAdjustment` `0x03`) are not extracted into `routines` / `io_control`.
   - **Fix recommendation:** Extract `sid == 0x2F` into `routines` with `kind="odx_io_control"`, `identifier=did`, and `options` capturing byte 3 `controlParameter` (`0x00`/`0x01`/`0x02`/`0x03`).
4. **Missing `0x31` Sub-Function (`0x01` Start / `0x02` Stop / `0x03` RequestResults) & `0x14` (ClearDTC) Tagging:**
   - When `sid == 0x31` does match, `options` is not populated with byte 1 (`subfunction`, masking bit 7 `0x80` suppressPosRspMsgIndicationBit).
   - `sid == 0x14` (`RQ_FaultMemory_Clear`) is only emitted as a generic `odx_service` instead of an explicit `kind="odx_clear_dtc"` / `semantic="FAULTCLEAR"` entry.
5. **Standalone `.odx-d` (and `.odx-v` / `.odx-c`) Excluded from `SUPPORTED_EXTS`:**
   - Line 57: `SUPPORTED_EXTS = (".odx", ".pdx", ".cbf", ".ddb", ".lbl")` — omits `.odx-d` (the canonical ASAM ODX-D extension!) even though `parse_pdx_file` explicitly searches for `.odx-d` inside `.pdx` ZIPs!
6. **`ODX-V` (`VEHICLE-INFO-SPEC`) & `PROTOCOL` / `FUNCTIONAL-GROUP` Layers Ignored:**
   - `VI_VW36X_001001.odx` (`VEHICLE-INFO-SPEC`) returns 0 rows because `_parse_odx_root` never parses `<LOGICAL-LINK>` / `<LINK-COMPARAM-REF>` (`CP_CanPhysReqId`, `CP_CanRespUSDTId`, `CP_CanFuncReqId`).
   - OpenSOVD CDA's 4 protocol `.odx-d` files return 0 rows because `<PROTOCOL>` and `<FUNCTIONAL-GROUP>` layers are not scanned alongside `BASE-VARIANT` / `ECU-VARIANT`.
   - `ODX-F` (`<FLASH>`) files silently return 0 rows instead of reporting a clean informational/quarantine note (`odx_f_flash_container_no_diag_services`).
7. **Zero `DOP` / `COMPU-METHOD` / `UNIT` / `TEXTTABLE` / `TABLE-ROW` Scaling Extraction:**
   - `_parse_odx_root` never inspects `<POS-RESPONSE>`, `<DATA-OBJECT-PROP>`, `<COMPU-METHOD>` (`LINEAR` / `TEXTTABLE`), `<UNIT>`, or `<TABLE-ROW>` (the primary mechanism VAG ODX-D uses to encode measuring-value formulas and adaptation/basic-settings tables). As a result, `unit` and `formula` are always `NULL` on every `odx_did` row.
8. **No `mcd-extract` ASAM MCD-JSON Bridge (`bri3d/mcd-diag-rs` Format):**
   - `byo_import.py` supports OVD JSON for Mercedes `.cbf`, but has **no JSON importer** for `mcd-extract`'s flat JSON sections (`MWB_*.json`, `ADP_*.json`, `VRC_*.json`, `BS_*.json`, `OT_*.json`, `SVC_*.json`, `DTCDOP_*.json`, `routing.json`). Adding an `mcd_json` bridge in a future WP will unlock 100% of VAG's `0x22`, `0x2E`, `0x31`, `0x2F`, `0x14`, `0x19`, and `0x0600` definitions from any user-supplied local MCD export without needing a full XML ODX reference-graph solver!

---

## 5. Dead-End & Duplicate Ledger (2026-12-27)

| Target / OEM | URL / Source | Channel | Status / Reason | Date |
|---|---|---|---|---|
| Rust ODX/PDX Web Viewer (`odx-rs`) | `https://github.com/YutaroNakagama/pdx-web-viewer` | GitHub | **HTTP 404** — repository deleted or renamed. | 2026-12-27 |
| CANExplorer (ODX/CDD) | `https://github.com/CANExplorer/CANExplorer` | GitHub | **HTTP 404** — repository not found at this path. | 2026-12-27 |
| VAG K-Line GUI Wrapper | `https://github.com/ugtuner05-sys/OPEN-Vag` | GitHub | **REJECTED (30 MB compiled `.exe` only)** — repo contains only `README.md` + `OPEN_VAG.exe`; zero source code or diagnostic data. | 2026-12-27 |
| Generic OBD-II Tool | `https://github.com/autodiag2/autodiag` | GitHub | **REJECTED (generic SAE J1979 C tool, 36 MB)** — no VAG-specific UDS DID/ODX/coding datasets. | 2026-12-27 |
| Mercedes ODX Viewer | `https://github.com/mercedes-benz/odex.viewer` | GitHub | **DUPLICATE (not saved)** — bundled ODX fixtures (`somersault.pdx`, `UDSOnCAN_CPS.odx-c`, `ISO_*.odx-cs`) are 100% duplicates of `data/vag/wp22_deep_hunt/odxtools/examples/`. | 2026-12-27 |
| VW MEB ID.Light Script (`ZH`) | `https://github.com/qdlrc/idLight-Charging-Battery-Display` | GitHub | **Out of scope (head-unit HTTP smartlight shell scripts)** — talks to internal IPv6 HTTP `smartlight` / `ChargingManagementCore` daemon, not CAN/UDS diagnostic DIDs. | 2026-12-27 |
| VAG EU Data Act Dashboards | `https://github.com/muanton/vw-eu-data-act-dashboard`, `https://github.com/TommiG1/HA_VAG-EU-Data-Act` | GitHub | **Out of scope (cloud telematics JSON viewers)** — parse VW EU Data Act portal exports, not OBD/UDS `0x22` diagnostic DIDs. | 2026-12-27 |
| Open VAG ODIS `.odx`/`.pdx` on Archive.org / GitLab / Codeberg / Gitee | `archive.org`, `gitlab.com`, `codeberg.org`, `gitee.com` | Multi-Channel | **0 legitimate open-source VAG ODIS `.odx`/`.pdx` archives found** — ODIS `EV_*` ODX databases remain proprietary VW AG IP. Use user-supplied local BYO import (`byo_import.py` + `mcd-diag-rs` `mcd-extract`). | 2026-12-27 |
| Already-Local VAG/EV Repos | `Iternio-Planning-AB/ev-obd-pids`, `nickn17/evDash`, `perkthefox/mqb_contitool`, `gmenounos/kw1281test` | GitHub (Local Dedup) | **Already present** under `data/ev/` and `data/staged/seedkey_and_routines/` — skipped to prevent duplicates. | 2026-12-27 |

---

## 6. Post-Import Integration & `file_ledger` Compliance Checklist (For Implementation Agent)

1. **Fix `tools/byo_import.py` ODX/PDX & Add `mcd-extract` JSON Bridge (Future WP):**
   - Fix 16-bit `CODED-CONST` splitting (`BIT-LENGTH=16` / `val > 0xFF`) for `0x22`, `0x2E`, `0x2F`, `0x31`.
   - Add `.odx-d` (and `.odx-v`) to `SUPPORTED_EXTS`, add `0x2E` / `0x0600` (`proxi_coding`), `0x2F` (`odx_io_control`), `0x31` subfunction parsing, `0x14` (`odx_clear_dtc`), `ODX-V` `LOGICAL-LINK` extraction, and `DOP`/`COMPU-METHOD`/`UNIT` decoding.
   - Add a `mcd_json` bridge following `data/vag/wp28_odx_hunt/mcd-diag-rs-full/crates/mcd-schema/src/` (`MWB_*`, `ADP_*`, `VRC_*`, `BS_*`, `OT_*`, `SVC_*`, `DTCDOP_*`, `routing.json`), keeping `license="user-supplied-local"` and `vehicle_verified=0`.
2. **Ingest `extratone-obd/` OBDeleven Logs & `mqb_contitool/dtc_j533.py`:**
   - Parse `data/vag/wp28_odx_hunt/extratone-obd/` (Audi Q8, Škoda Superb iV, VW Passat, BCM `09` translated adaptations) into `ecus` (94 `EV_*` ODX variant mappings) & `proxi_coding` (`vehicle_verified=0`, `confidence="community_coding_guide"`).
   - Index `data/staged/seedkey_and_routines/mqb_contitool/src/contitool/core/dtc_j533.py` (MQB J533 Gateway 24-bit UDS DTCs) into `dtcs` (`brand="vag"`, `vehicle_verified=0`).
3. **Strict `file_ledger` & `data_inventory.py` Compliance (`AGENTS.md` §6):**
   - Register `data/vag/wp28_odx_hunt/`:
     - `extratone-obd/` → `INGESTED` (once parsed) or `reference`
     - `opensovd-cda-odx/odx/base/*.odx-d` → `reference` / `test_fixture` (after `byo_import.py` update)
     - `mcd-diag-rs-full/`, `obd-tools-logic/`, `vag-kw1281/` → `NON_DATA_CODE` / `reference`
   - Verify `python3 -B tools/data_inventory.py --strict` (`skipped=0, unaccounted=0`) and `python3 -B tools/sync_data.py --strict` (`unaccounted_data_files=0`).
   - Never commit `data/vag/wp28_odx_hunt/`, never weaken `--mode real` or MCP read-only safety locks, and keep `vehicle_verified: false` on every imported record.
