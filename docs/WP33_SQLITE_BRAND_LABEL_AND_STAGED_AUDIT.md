# WP33 — SQLite Brand-Label Audit, Staged Repo Payload Inventory & PDF / Image / Multilingual / RE-Script Corpus Audit

- **Date:** 2026-12-28
- **Audit scope:** `data/openlaunch_unified.sqlite` + all files under `data/` (PDF, images, multilingual Markdown/TXT/HTML/RST, source-code RE scripts/libraries, and both WP33 staged directories)
- **Database:** `/home/kemal/Desktop/openlaunch-tr/data/openlaunch_unified.sqlite`
- **Read-only guarantee:** every SQLite connection used `file:...?mode=ro`; this audit wrote **only** this Markdown report. No `.rs`, `.py`, `PLAN.md`, SQLite, or upstream data file was modified by this audit.
- **Snapshot note:** the shared SQLite file was being updated concurrently by a separate process during the audit window (its mtime moved to `2026-12-28 09:08:13 +0100`). All counts below were **re-verified against the snapshot read at 2026-12-28T08:08Z UTC** (08:08 UTC = 09:08 local). Snapshot totals used throughout:

| Table | Rows (snapshot) |
|---|---:|
| `seedkey_refs` | 6,690 |
| `dtcs` | 447,043 |
| `dids_pids` | 791,701 |
| `routines` | 170,221 |
| `proxi_coding` | 104,094 |
| `ecus` | 83,343 |
| `ecu_topology` | 4,633 |
| `manuals` | 61,252 |

---

# 1. EXHAUSTIVE BRAND-LABEL AUDIT (all 8 requested tables)

## 1.1 Audit method

1. Queried every requested table in read-only mode.
2. Scanned `identifier`, `name`, `title`, `code`, `provider`, `scope`, `platform`, `vehicle`, `engine`, `part_number`, `header`, `ecu`, `protocol`, and structured `extra` / `aliases` fields for foreign-brand tokens while respecting brand groups (`vag`/VW Group, `psa`, `stellantis`, `hmr`/`hmg`, `jlr`, `renault/dacia`, `gm/opel/vauxhall`, etc.).
3. Traced every recurring mismatch back to the ingestor and exact brand-assignment line/function.
4. Ran source-path / filename / model-folder vs row-brand cross-checks for multi-brand datasets (`OBDb`, `sensei-caruspex`, `erdesigns-delphi-obd`, `ddt4all`, `psa-re-parsed`, `UnlockECU`, `eobd1260`, `OVMS`, etc.).

Comments on non-mislabeled lookalikes are included at the end so they are not mistaken for findings.

## 1.2 Master findings table (exact counts + exact predicates)

### A. `seedkey_refs` — UnlockECU multi-brand rows under `mercedes` / `generic`

**Known examples confirmed:**
- `HONDA_L1_*` / `HondaAlgo1` → `1,895` rows under `brand='mercedes'` **and** another `1,895` rows under `brand='generic'` (staged copy).
- `SUBARUSECURITYACCESS2018CY1` / `Subaru_*` → `77` rows under `brand='mercedes'` and `43` rows under `brand='generic'`.

**All UnlockECU bad brand groups (exact SQL):**

```sql
-- 1) Mercedes-copy DB: rows whose provider explicitly identifies another brand
SELECT provider, count(*)
FROM seedkey_refs
WHERE source = 'data/mercedes/wp19_deep_hunt/unlockecu/UnlockECU/db.json'
  AND brand = 'mercedes'
  AND provider IN ('HondaAlgo1','SubaruSecurityAccess2018CY1',
                   'SecurityAlgorithmRenault','RenaultRadio',
                   'HyundaiSIMKAlgo','NetaAlgo1')
GROUP BY provider;
-- HondaAlgo1 1895 (honda), SubaruSecurityAccess2018CY1 77 (subaru),
-- SecurityAlgorithmRenault 2 (renault), RenaultRadio 1 (renault),
-- HyundaiSIMKAlgo 1 (hyundai), NetaAlgo1 1 (neta)
-- TOTAL = 1,977 wrong out of 3,039 rows in this file
```

```sql
-- 2) Staged-copy seedkey_refs (kind='unlockecu_ecu'): same mislabeled providers, brand='generic'
SELECT provider, count(*)
FROM seedkey_refs
WHERE source = 'data/staged/seedkey_and_routines/unlock-ecu/UnlockECU/db.json'
  AND brand = 'generic'
  AND provider IN ('HondaAlgo1','SubaruSecurityAccess2018CY1',
                   'SecurityAlgorithmRenault','RenaultRadio',
                   'HyundaiSIMKAlgo','NetaAlgo1')
GROUP BY provider;
-- HondaAlgo1 1895 (honda), SubaruSecurityAccess2018CY1 43 (subaru),
-- SecurityAlgorithmRenault 2 (renault), RenaultRadio 1 (renault),
-- HyundaiSIMKAlgo 1 (hyundai), NetaAlgo1 1 (neta)
-- TOTAL = 1,943 wrong out of 2,634 merged unlockecu_ecu rows
```

```sql
-- 3) 43 unlockecu_algorithm rows are all brand='generic';
--    9 have explicit brand names in `name` (should be honda/subaru/renault/
--    hyundai/neta/volkswagen/mercedes)
SELECT name, count(*)
FROM seedkey_refs
WHERE kind = 'unlockecu_algorithm' AND brand = 'generic'
  AND name IN ('HondaAlgo1','SubaruSecurityAccess2018CY1','RenaultRadio',
               'HyundaiSIMKAlgo','NetaAlgo1','VolkswagenSA2',
               'DaimlerStandardSecurityAlgo',
               'DaimlerStandardSecurityAlgoMod',
               'DaimlerStandardSecurityAlgoRefG')
GROUP BY name;
-- TOTAL = 9 explicit-brand rows. (The remaining 34 generic algorithm rows include
-- likely-Mercedes instrument-cluster/KI/IC/OCM/ORC/VDO/CBF-family algorithms and
-- truly generic helpers such as XorAlgo/ArrayReverseAlgo/SecurityProvider.)
```

**Wrong-brand source file:** `tools/ingestors/mb_bmw_tr_wp19b.py`
- `_load_unlockecu()` hardcodes `"brand": "mercedes"` at **line 197** (seedkey_refs) and **line 259** (ecus catalog).
- `tools/build_unified_sqlite.py` → `load_seedkey_refs()` (starts line 5827) hardcodes `"brand": "generic"` at **lines 5866 and 5891** for all merged UnlockECU `unlockecu_ecu` and `unlockecu_algorithm` rows.

---

### B. `seedkey_refs` — PSA-RE security refs hardcoded to `psa`

```sql
SELECT scope, brand, count(*)
FROM seedkey_refs
WHERE kind = 'psa_re_security_access'
  AND brand = 'psa'
  AND scope IN ('FIAT.full','MMC.full','TOYOTA.full')
GROUP BY scope, brand;
-- FIAT.full 34 (should be fiat)
-- MMC.full 44 (should be mitsubishi)
-- TOYOTA.full 4 (should be toyota)
-- TOTAL = 82 wrong rows
```

**Wrong-brand source file:** `tools/ingestors/wp29_complete.py` → `_ingest_psa_re_security_refs()` (line 1398), which writes `"brand": "psa"` unconditionally at line 1435 for every `psa-re-parsed/ecu/*.json` platform (AEE, FIAT.full, MMC.full, TOYOTA.full).

---

### C. `dtcs` — PSA-RE per-brand DTC JSONs collapsed to `psa` by token-order bug

```sql
SELECT source, brand, count(*)
FROM dtcs
WHERE brand = 'psa'
  AND source IN ('data/stellantis/psa-re-parsed/dtc/fiat.json',
                 'data/stellantis/psa-re-parsed/dtc/peugeot.json',
                 'data/stellantis/psa-re-parsed/dtc/citroen.json',
                 'data/stellantis/psa-re-parsed/dtc/ds.json')
GROUP BY source, brand;
-- fiat.json     1,955  (should be fiat)
-- peugeot.json  5,778  (should be peugeot)
-- citroen.json  5,778  (should be citroen)
-- ds.json       5,778  (should be ds)
-- TOTAL = 19,289 wrong rows
```

`opel.json` (5,778 `opel`), `mitsubishi.json` (1,975 `mitsubishi`) and `toyota.json` (476 `toyota`) are already correct.

```sql
SELECT source, brand, count(*)
FROM dtcs
WHERE brand = 'ford' AND source = 'data/ford/dtc/mazda.json'
GROUP BY source, brand;
-- 139 rows; should be mazda
```

**Wrong-brand source file:** `tools/ingestors/wp29_complete.py` → `_brand_text()` (line 103) checks tokens in `BRAND_WORDS` order, with `"psa"` appearing **before** `fiat/peugeot/citroen` and `"ford"` before `mazda`. `_ingest_dtc_json_file()` (line 1368) calls `_brand_text(f"{path} {src}")` at line 1377, so any path containing `psa-re-parsed` wins over filename brand.

---

### D. `ecus` — UnlockECU ECU catalog mislabeled `mercedes`

```sql
SELECT count(*)
FROM ecus
WHERE source = 'data/mercedes/wp19_deep_hunt/unlockecu/UnlockECU/db.json'
  AND brand = 'mercedes'
  AND (extra LIKE '%HondaAlgo1%'
       OR extra LIKE '%SubaruSecurityAccess2018CY1%'
       OR extra LIKE '%RenaultRadio%'
       OR extra LIKE '%SecurityAlgorithmRenault%'
       OR extra LIKE '%HyundaiSIMKAlgo%'
       OR extra LIKE '%NetaAlgo1%');
-- TOTAL = 1,930 wrong rows out of 2,237 ecus catalog rows:
-- Honda 1,895; Subaru 31; RenaultRadio 1; SecurityAlgorithmRenault 1;
-- Hyundai 1; Neta 1.
```

**Wrong-brand source:** `tools/ingestors/mb_bmw_tr_wp19b.py` → `_load_unlockecu()` line 259 hardcodes `"brand": "mercedes"` for all aggregated UnlockECU ECU catalog entries.

---

### E. `ecus` — PSA-RE topology invalid brand `nea2020full`

```sql
SELECT brand, count(*)
FROM ecus
WHERE source = 'data/stellantis/psa-re-parsed/topology.json'
  AND brand = 'nea2020full'
GROUP BY brand;
-- 35 rows (platform/scope='NEA2020.full'; invalid brand slug, should map to psa/Stellantis)
```

**Wrong-brand source:** `tools/build_unified_sqlite.py` → `_psa_re_brand()` (line 4528) maps only `AEE*` + exact keys `FIAT.full`, `MMC.full`, `TOYOTA.full`; `NEA2020.full` falls through to `norm_brand(platform, "psa")` → `nea2020full`. Used by `load_psa_re_topology_nodes()` and other PSA-RE loaders.

---

### F. `dids_pids` — MG Torque CSVs have generic duplicates (and missing tokens)

```sql
SELECT source, brand, kind, count(*)
FROM dids_pids
WHERE brand = 'generic'
  AND source LIKE 'data/rising/wp23_deep_hunt/MG4-EV-OBD-PID/%'
GROUP BY source, brand, kind;
-- MG4 EV.csv 246 generic (kind torque_pid) + dedicated mg rows 246 (kind wp23_mg_torque_pid)
-- MG5 EV.csv 14 generic + 14 mg
-- extra/ZS_EV 104PIDS_Fixed.csv 104 generic + 104 mg
-- TOTAL generic mislabeled = 364 rows (should be mg)
```

**Wrong-brand source:** `tools/ingestors/global_ev_auto.py` → `brand_from_text()` (line 162) tokenizes `MG4 EV.csv` into `mg4` (not `mg`) and falls back to `generic`; the generic auto-Torque handler (`base_scope = f"auto_torque:..."`, line 2010) emits `kind='torque_pid'` rows alongside the dedicated `tools/ingestors/wp23_asian_rising.py` `wp23_mg_torque_pid` mg rows.

---

### G. `dids_pids` — Mazda3 UDS gist mislabeled `toyota`

```sql
SELECT source, brand, kind, count(*)
FROM dids_pids
WHERE source = 'data/toyota/wp23_deep_hunt/mazda3_uds_pids_gist.csv'
GROUP BY source, brand, kind;
-- brand='toyota', kind='torque_pid': 51 rows  (should be mazda)
-- brand='mazda',  kind='wp23_mazda3_torque_pid': 51 rows (dedicated loader, correct)
```

**Wrong-brand source:** `global_ev_auto.py` `brand_from_text()` sees path token `toyota` before `mazda3` (does not match `mazda3` to `mazda`) and auto-emits `torque_pid` rows with `brand='toyota'`.

---

### H. `dids_pids` — HKMC Ioniq/EV PID JSONs mislabeled `renault`

```sql
SELECT source, brand, kind, count(*)
FROM dids_pids
WHERE brand = 'renault'
  AND source IN ('data/renault/wp22_deep_hunt/ev-obd-pids/hkmc/Ioniq5.json',
                 'data/renault/wp22_deep_hunt/ev-obd-pids/hkmc/hkmc2017.json',
                 'data/renault/wp22_deep_hunt/ev-obd-pids/hkmc/hkmc2019.json')
GROUP BY source, brand, kind;
-- Ioniq5.json   17 renault ('pid_json')   (dedicated hyundai rows: 15)
-- hkmc2017.json 10 renault ('pid_json')   (dedicated hyundai rows: 10)
-- hkmc2019.json  8 renault ('pid_json')   (dedicated hyundai rows: 8)
-- TOTAL wrong = 35 rows (should be hyundai)
```

**Wrong-brand source:** `global_ev_auto.py` → `handle_json()` / `brand_for_file()` uses the parent dataset path `renault/wp22_deep_hunt/...` and emits auto `pid_json` rows as `renault`, while `wp22_fiat_opel`-lane dedicated loader emits correct `hyundai` `wp22_ev_obd_pid` rows.

---

### I. `dids_pids` — OBDb Holden files unlabelled (`generic`)

```sql
SELECT source, brand, count(*)
FROM dids_pids
WHERE brand = 'generic' AND source LIKE 'data/gm/obdb/Holden%'
GROUP BY source, brand;
-- data/gm/obdb/Holden/signalsets/v3/default.json           684
-- data/gm/obdb/Holden-Commodore/signalsets/v3/default.json 130
-- data/gm/obdb/Holden-Colorado/signalsets/v3/default.json  115
-- data/gm/obdb/Holden-Cruze/signalsets/v3/default.json     108
-- TOTAL = 1,037 rows (should be holden)
```

**Wrong-brand source:** `global_ev_auto.py` → `BRAND_TOKENS` (line 101+) has **no `holden` entry**; `brand_from_text()` returns default `generic`. (Buick/Cadillac/Chevrolet/GMC all have tokens and are correctly branded.)

---

### J. `dids_pids` — OVMS BMW i3 component tables all `generic`

```sql
SELECT count(*), count(DISTINCT source)
FROM dids_pids
WHERE brand = 'generic'
  AND source LIKE 'data/ev/ovms-vehicles/vehicle/OVMS.V3/components/vehicle_bmwi3/dev/%';
-- 27,442 rows across 21 JSON source files (should be bmw)
```

**Wrong-brand source:** `tools/ingestors/wp29_complete.py` → `_ingest_json_generic()` OVMS component-table branch uses `"brand": _brand_text(path.parent.name)` (**line 3472**); `path.parent.name` is `dev` for every `.../vehicle_bmwi3/dev/*.json`, so 27,442 rows fall to `generic`. Should derive from grandparent `vehicle_bmwi3` → `bmw`.

---

### K. `dids_pids` — Fiat-TR Alfa Romeo sources labeled `fiat`

```sql
SELECT source, brand, count(*)
FROM dids_pids
WHERE source IN ('data/stellantis/fiat_tr/parsed/fiat_fca_29bit_uds_pids.json',
                 'data/stellantis/fiat_tr/parsed/clubalfa_obd2_pids_raw.json')
GROUP BY source, brand;
-- fiat_fca_29bit_uds_pids.json: 223 rows (174 'fiat_fca_29bit_uds_pid' from
--   danardi78/Alfaromeo-Giulia-Stelvio-PIDs + 49 'fiat_dpf_monitor_pid' from
--   dixtone/GiuliaAndStelvioDPFMonitor)
-- clubalfa_obd2_pids_raw.json: 33 rows (forum.clubalfa.it Alfa Romeo forum PIDs)
-- TOTAL = 256 rows; source metadata identifies Alfa Romeo Giulia/Stelvio
-- (should be alfaromeo, or at minimum not 'fiat').
```

**Wrong-brand source:** `tools/build_unified_sqlite.py` → `load_fiat_tr_dids()` (line 3690) hardcodes `"fiat"` in all key tuples for both files.

---

### L. `dids_pids` — OBDb China multi-brand file stays `generic`

```sql
SELECT count(*)
FROM dids_pids
WHERE source = 'data/rising/pids/parhipov/obdb-china.json'
  AND brand = 'generic';
-- 315 rows
```

This is a **mixed-brand** OBDb file (`models` arrays reference MG4/ZS EV/EHS/BYD/Chery/GWM etc.), not a single-brand file. It is correctly not attributed to a single wrong brand, but per-row brand is unavailable because `global_ev_auto` falls back to `generic` for non-OBDb-v3 structure; if brand filtering matters, split by `extra.models` or leave explicitly `generic/multi-brand`.

---

### M. `ecus` — eobd1260 320 ECU profiles: `generic` where profile name/vehicle gives brand

```sql
SELECT count(*)
FROM ecus
WHERE source = 'data/staged/wp29_euro_lcv/eobd1260_protocols/ecu-profiles.json'
  AND brand = 'generic';
-- 184 generic rows out of 320 profiles
```

Of those 184, **130** contain an explicit brand token in profile name / vehicles:
`peugeot 30, opel 26, audi 24, renault 14, porsche 8, bmw 6, mercedes 6, volvo 4, ford 4, seat 2, toyota 2, chevrolet 2, honda 2` (= 130). Another 54 have typo/aliases (`MITSUBISCHIEDC15C2`, `CPEUGEOT...`, `CRENAULT_...`, `CCITROEN_...`, `VWEDC...`, `FERRARI...`, `IVECO...`, `MAN...`, `ROVER...`, `SSANGYONG...`) or are truly generic bootloader/profile rows.

```sql
-- exact class query (example: Renault; repeat for each token in name/vehicle)
SELECT count(*) FROM ecus
WHERE source = 'data/staged/wp29_euro_lcv/eobd1260_protocols/ecu-profiles.json'
  AND brand = 'generic'
  AND (upper(name) LIKE '%RENAULT%' OR upper(vehicle) LIKE '%RENAULT%');
-- 10 direct + 4 typo-prefixed (CRENAULT_...) = 14
```

**Wrong-brand source:** `tools/ingestors/wp29_complete.py` lines 2769–2799 use `"brand": _brand_text(" ".join(str(x) for x in (e.get("vehicles") or [])))`; profiles whose vehicles list omits the brand name (or only has model names like `Astra F...`, `206...`, `Clio...`) become `generic`. Deriving brand from profile `name` first and vehicles second fixes 130+ rows.

Secondary observations in the same 320-row file (not all necessarily wrong because shared platforms list multiple makes):
- 6 `skoda` rows actually contain Audi/VW model lists (`VWEDC15V`, `VWEDC15Va`, `AUDIEDC15P`, `AUDIME7.5.5`, `AUDIME755_400_800`);
- 6 `alfaromeo` rows contain Fiat/Alfa shared platforms (e.g. `FIATEDC16C8`, `FIATEDC16C9`, `FIATEDC16C39`);
- 2 `isuzu` rows are `OPELEDC15M` (Opel/Isuzu shared vehicle family).

---

### N. `ecus` — Caruspex CSV brand slugs missing from `_brand_text`

```sql
SELECT source, brand, count(*)
FROM ecus
WHERE brand = 'generic'
  AND source IN (
    'data/global/caruspex/data/ecus/jlr.csv',
    'data/global/sensei-caruspex/data/ecus/vag.csv',
    'data/global/sensei-caruspex/data/ecus/aiways.csv',
    'data/global/sensei-caruspex/data/ecus/gac.csv',
    'data/global/sensei-caruspex/data/ecus/maxus.csv',
    'data/global/sensei-caruspex/data/ecus/rivian.csv',
    'data/global/sensei-caruspex/data/ecus/saab.csv')
GROUP BY source, brand;
-- jlr.csv 44 (jlr), vag.csv 52 (volkswagen/vag), aiways.csv 2 (aiways),
-- gac.csv 4 (gac), maxus.csv 5 (maxus), rivian.csv 1 (rivian), saab.csv 11 (saab)
-- TOTAL = 119 wrong rows
```

**Wrong-brand source:** `tools/ingestors/wp29_complete.py` → `_ingest_topology_sources()` caruspex branch line 833: `brand = _brand_text(path.stem)`; `BRAND_WORDS` lacks `jlr`, `vag`, `aiways`, `gac`, `maxus`, `rivian`, `saab` (and has no `jlr` token), so they fall back to `generic`. This same branch also feeds `ecu_topology` (see below).

---

### O. `ecus` — Fiat-TR Magneti Marelli catalog hardcoded `fiat`

```sql
SELECT brand, count(*)
FROM ecus
WHERE source = 'data/stellantis/fiat_tr/parsed/marelli_kalkofen_ecus.txt'
GROUP BY brand;
-- 535 rows all brand='fiat'
```

At least **43 rows** explicitly name another make in `extra`/raw line:
`peugeot 24`, `citroen 8`, `lancia 8`, `renault 3`. Query:

```sql
SELECT count(*) FROM ecus
WHERE source = 'data/stellantis/fiat_tr/parsed/marelli_kalkofen_ecus.txt'
  AND brand = 'fiat'
  AND (upper(extra) LIKE '%PEUGEOT%' OR upper(extra) LIKE '%CITROEN%'
       OR upper(extra) LIKE '%LANCIA%' OR upper(extra) LIKE '%RENAULT%');
-- 43 explicit other-brand rows (and the full 535-line catalog is multi-make)
```

**Wrong-brand source:** `tools/build_unified_sqlite.py` → `load_fiat_ecus()` (line 5507) uses key tuple `("marelli_catalog", norm_key(line), "fiat", "magneti_marelli_kalkofen")` for every line, and the values dict omits `brand`, so the key brand (`fiat`) becomes the stored brand.

---

### P. `ecus` — Caruspex `generic` brand slug (another view)

Covered in **N** above: 119 `ecus` rows. The same root cause also affects `ecu_topology` (below).

---

### Q. `proxi_coding` / `routines` / `ecus` / `dids_pids` — non-canonical Delph-OBD `manufacturer_key` slugs

The Erdesigns/Delphi catalogs carry short keys (`MITSU`, `STLA`, `VOLVOTR`, `DDC`, `RNLT`) which `load_delphi_dids/ecus/routines/proxi` pass through `norm_brand()` unchanged. They are not canonical brand slugs and do not match `brand_aliases.py` (except `mb`/`vag`, which are accepted aliases). Exact counts:

```sql
SELECT 'dids_pids' t, brand, count(*) FROM dids_pids
 WHERE brand IN ('mitsu','stla','volvotr','ddc','rnlt') GROUP BY brand
UNION ALL
SELECT 'ecus', brand, count(*) FROM ecus
 WHERE brand IN ('mitsu','stla','volvotr','ddc','rnlt') GROUP BY brand
UNION ALL
SELECT 'routines', brand, count(*) FROM routines
 WHERE brand IN ('mitsu','stla','volvotr','ddc','rnlt') GROUP BY brand
UNION ALL
SELECT 'proxi_coding', brand, count(*) FROM proxi_coding
 WHERE brand IN ('mitsu','stla','volvotr','ddc','rnlt') GROUP BY brand;
```

| Table | `mitsu` → mitsubishi | `stla` → stellantis | `volvotr` → volvotrucks | `ddc` → detroit | `rnlt` → renault | Subtotal |
|---|---:|---:|---:|---:|---:|---:|
| `dids_pids` | 625 | 3,436 | 496 | 431 | 1,800 | 6,788 |
| `ecus` | 45 | 157 | 59 | 49 | 44 | 354 |
| `routines` | 14 | 327 | 15 | 12 | 15 | 383 |
| `proxi_coding` | 2 | 34 | 1 | 1 | 3 | 41 |
| **Total** | **686** | **3,954** | **571** | **493** | **1,862** | **7,566** |

**Source:** `tools/build_unified_sqlite.py`:
- `load_delphi_dids()` line 3821+ uses `brand = norm_brand(mk)` from `data["manufacturer_key"]`;
- `load_delphi_ecus()` line 5566+, `load_delphi_proxi()` line 5456+, and `load_delphi_dtcs()` similarly;
- source catalog `manufacturer_key` values are `MITSU`, `STLA`, `VOLVOTR`, `DDC`, `RNLT` in `data/global/erdesigns-delphi-obd/catalogs/{mitsubishi,stellantis,volvotrucks,detroit,renault}.json`;
- `mb` and `vag` aliases in the same catalogs are canonicalized by `brand_aliases.py`, so those are accepted (not counted here).

**Related composite brand bug:** `routines` source `data/global/erdesigns-delphi-obd/catalogs/service-routines.json` has 26 rows; **23** got a concatenated multi-brand slug because `norm_brand(entry.get("applicability"))` concatenates strings such as `"vw,audi,bmw,mercedes"` → `vwaudibmwmercedes`:

```sql
SELECT count(*) FROM routines
WHERE source = 'data/global/erdesigns-delphi-obd/catalogs/service-routines.json'
  AND brand NOT IN ('mercedes','generic');
-- 23 composite-brand rows (e.g. vwaudibmwmercedes, vwaudibmwmercedesford,
-- vwaudibmwmercedesfordtoyotahondagm, vwaudiseatskoda, bmwmini, audivw,
-- fordlincoln, toyotalexus, nissaninfiniti, mercedesbmwaudi,
-- vwaudibmwmercedesfordvolvo, vwaudibmwmercedesfordvolvorenault,
-- vwaudibmwmercedesfordtoyota, vwaudibmwmercedesvolvo, vwaudifordtoyota,
-- vwaudibmwmercedesfordtoyotahondahyundaikia; plus 2 mercedes + 1 generic)
```

**Source:** `tools/build_unified_sqlite.py` → `load_routines()` around line 6101 and `"brand": norm_brand(entry.get("applicability"))` at **lines 6112/6122**.

---

### R. `dtcs` — sensei-caruspex malformed generic rows (brand prefix in `code`)

```sql
SELECT source, count(*)
FROM dtcs
WHERE source LIKE 'data/global/sensei-caruspex/tools/dtc/%'
  AND brand = 'generic'
GROUP BY source;
-- scopes.csv       2  (code='MITSUBISHI', 'SUZUKI')
-- unconfirmed.csv 11  (code='FORD','GM','HONDA','HYUNDAI','MAZDA',
--                     'MERCEDES','MITSUBISHI','NISSAN','SUBARU','TOYOTA','VAG')
-- variants.csv    23  (code='CHRYSLER;C2210;...', 'FIAT;U1412;...',
--                     'GM;P1400;...', 'HONDA;C1850;...', 'MERCEDES;P3005;...',
--                     'MITSUBISHI;P1A26...', 'NISSAN;C258E;...', 'TOYOTA;...')
-- TOTAL = 36 rows whose brand is embedded in the first `;`-delimited field
```

**Source:** generic DTC CSV fallback in `wp29_complete.py` / `build_unified_sqlite.py` does not split the brand prefix from the code for these semicolon-formatted rows; `load_sensei()` in `build_unified_sqlite.py` (line 3155) handles `brand_codes.csv`/`extended.csv` only, leaving these 36 residual rows as `generic`. They should be parsed or quarantined rather than indexed as generic DTCs.

---

### S. `ecu_topology` — OBDb topology: brand derived from top-level dataset folder

**Root cause:** `tools/ingestors/wp29_complete.py` → `_ingest_topology_sources()` line 755:
```python
brand_hint = parts[0] if len(parts) > 1 and parts[0] != "obdb" else path.stem
brand = _brand_text(brand_hint)
```
`parts[0]` is the top-level dataset directory (`data/ev`, `data/global`, `data/ford`, `data/vag`, `data/hyundai`, `data/renault`, `data/toyota`, `data/gm`, `data/stellantis`, `data/rising`, `data/honda`, `data/mercedes`), not the model folder in `.../obdb/<Model>/...`. **284 of 407** OBDb topology rows are mislabeled.

| OBDb source model folder(s) | Assigned brand | Expected brand | Rows | Exact SQL predicate |
|---|---:|---:|---:|---|
| `data/ford/obdb/Mazda-{2,3,CX-30,CX-50,CX-60}` | ford | mazda | 18 | `source LIKE 'data/ford/obdb/Mazda-%' AND brand='ford'` |
| `data/gm/obdb/VauxhallOpel` | gm | opel | 23 | `source LIKE 'data/gm/obdb/VauxhallOpel/%' AND brand='gm'` |
| `data/gm/obdb/Buick` | gm | buick | 17 | `source LIKE 'data/gm/obdb/Buick/%' AND brand='gm'` |
| `data/honda/obdb/Acura` | honda | acura | 16 | `source LIKE 'data/honda/obdb/Acura/%' AND brand='honda'` |
| `data/hyundai/obdb/Genesis` | hyundai | genesis | 18 | `source LIKE 'data/hyundai/obdb/Genesis/%' AND brand='hyundai'` |
| `data/hyundai/obdb/Kia-Carens` | hyundai | kia | 1 | `source LIKE 'data/hyundai/obdb/Kia-Carens/%' AND brand='hyundai'` |
| `data/mercedes/obdb/smart` | mercedes | smart | 7 | `source LIKE 'data/mercedes/obdb/smart/%' AND brand='mercedes'` |
| `data/nissan/obdb/Datsun` | nissan | datsun | 19 | `source LIKE 'data/nissan/obdb/Datsun/%' AND brand='nissan'` |
| `data/renault/obdb/Dacia-{Dokker,Sandero,Spring}` | renault | dacia | 9 | `source LIKE 'data/renault/obdb/Dacia-%' AND brand='renault'` |
| `data/toyota/obdb/Daihatsu` | toyota | daihatsu | 30 | `source LIKE 'data/toyota/obdb/Daihatsu/%' AND brand='toyota'` |
| `data/ev/obdb/Nissan-Leaf` | generic | nissan | 10 | `source LIKE 'data/ev/obdb/%' AND brand='generic'` |
| `data/ev/obdb/Renault-ZOE` | generic | renault | 6 | `source LIKE 'data/ev/obdb/%' AND brand='generic'` |
| `data/global/obdb/Polestar` | generic | polestar | 20 | `source='data/global/obdb/Polestar/signalsets/v3/default.json' AND brand='generic'` |
| `data/global/obdb/Subaru` + `Subaru-Legacy` | generic | subaru | 12 | `source LIKE 'data/global/obdb/Subaru%' AND brand='generic'` |
| `data/global/obdb/Suzuki` | generic | suzuki | 10 | `source='data/global/obdb/Suzuki/signalsets/v3/default.json' AND brand='generic'` |
| `data/global/obdb/Volvo-V60` | generic | volvo | 4 | `source LIKE 'data/global/obdb/Volvo-V60/%' AND brand='generic'` |
| `data/global/obdb/Jaguar` + `Jaguar-F-TYPE` | generic | jaguar | 9 | `source LIKE 'data/global/obdb/Jaguar%' AND brand='generic'` |
| `data/rising/obdb/Haval` | generic | haval | 5 | `source='data/rising/obdb/Haval/signalsets/v3/default.json' AND brand='generic'` |
| `data/rising/obdb/MG` | generic | mg | 8 | `source='data/rising/obdb/MG/signalsets/v3/default.json' AND brand='generic'` |
| `data/stellantis/obdb/Alfa-Romeo` + `Alfa-Romeo-Giulia` | generic | alfaromeo | 9 | `source LIKE 'data/stellantis/obdb/Alfa-Romeo%' AND brand='generic'` |
| `data/stellantis/obdb/Chrysler` | generic | chrysler | 12 | `source='data/stellantis/obdb/Chrysler/signalsets/v3/default.json' AND brand='generic'` |
| `data/vag/obdb/Audi-{A1,A3,A3-E-Tron,A4,E-Tron,Q4-E-Tron,RS-3}` | generic | audi | 20 | `source LIKE 'data/vag/obdb/Audi-%' AND brand='generic'` |
| `data/vag/obdb/SEAT-Arona` | generic | seat | 1 | `source='data/vag/obdb/SEAT-Arona/signalsets/v3/default.json' AND brand='generic'` |
| **TOTAL wrong** | | | **284** | (plus 123 correctly branded OBDb topology rows) |

Master reusable predicate:
```sql
SELECT count(*) FROM ecu_topology
WHERE source LIKE '%/obdb/%'
  AND (
       (source LIKE 'data/ford/obdb/Mazda-%' AND brand='ford') OR
       (source LIKE 'data/gm/obdb/VauxhallOpel/%' AND brand='gm') OR
       (source LIKE 'data/gm/obdb/Buick/%' AND brand='gm') OR
       (source LIKE 'data/honda/obdb/Acura/%' AND brand='honda') OR
       (source LIKE 'data/hyundai/obdb/Genesis/%' AND brand='hyundai') OR
       (source LIKE 'data/hyundai/obdb/Kia-Carens/%' AND brand='hyundai') OR
       (source LIKE 'data/mercedes/obdb/smart/%' AND brand='mercedes') OR
       (source LIKE 'data/nissan/obdb/Datsun/%' AND brand='nissan') OR
       (source LIKE 'data/renault/obdb/Dacia-%' AND brand='renault') OR
       (source LIKE 'data/toyota/obdb/Daihatsu/%' AND brand='toyota') OR
       (brand='generic' AND source LIKE '%/obdb/%')
  );
-- 284 rows total (check: 18+23+17+16+18+1+7+19+9+30 = 158;
--              plus generic rows 10+6+20+12+10+4+9+5+8+9+12+20+1 = 126 → 158+126 = 284)
```

**Expected fix:** derive brand from the model folder (`.../obdb/<Model>/...`), not `parts[0]`; or use the existing `make`/model metadata inside each signalset JSON.

---

### T. `ecu_topology` — Caruspex generic slugs

```sql
SELECT source, brand, count(*)
FROM ecu_topology
WHERE brand = 'generic'
  AND source IN (
    'data/global/caruspex/data/ecus/jlr.csv',
    'data/global/sensei-caruspex/data/ecus/vag.csv',
    'data/global/sensei-caruspex/data/ecus/aiways.csv',
    'data/global/sensei-caruspex/data/ecus/gac.csv',
    'data/global/sensei-caruspex/data/ecus/maxus.csv',
    'data/global/sensei-caruspex/data/ecus/rivian.csv',
    'data/global/sensei-caruspex/data/ecus/saab.csv')
GROUP BY source, brand;
-- jlr 44, vag 51, aiways 2, gac 4, maxus 4, rivian 1, saab 10 = 116 wrong rows
```

Same `wp29_complete.py` `_ingest_topology_sources()` caruspex branch (line 833) as **N** above.

---

### U. `ecu_topology` — Caruspex duplicate rows with wrong parent-folder brand

```sql
SELECT source, brand, count(*)
FROM ecu_topology
WHERE extra LIKE '%generic_csv_topology%'
  AND ((source LIKE '%mazda.csv' AND brand='ford')
       OR (source LIKE '%daihatsu.csv' AND brand='toyota'))
GROUP BY source, brand;
-- data/ford/caruspex/ecus/mazda.csv   brand='ford'     10 rows (should be mazda)
-- data/toyota/caruspex/ecus/daihatsu.csv brand='toyota' 1 row  (should be daihatsu)
-- TOTAL = 11 duplicate wrong-brand topology rows
```

`data/ev/caruspex/nissan-ecus.csv` (38 rows, nissan) and `renault-ecus.csv` (18 rows, renault) from the same generic-CSV loader are correctly branded; the `ford` Mazda row duplicates are in addition to the correct `mazda` rows (18) from the `wp29_complete` caruspex loader.

**Wrong-brand source:** generic CSV fallback loader in `tools/build_unified_sqlite.py` (see `_ingest_csv_generic`/`load_csv` path; source path top-level folder wins over filename/model turn).

**Secondary shared-platform note:** `wp25_topology_chery.py` explicitly labels:
- `data/gm/caruspex/ecus/gm.csv` rows `brand='opel'` (17 rows, scope `opel_gm_gmlan_csv`);
- `data/stellantis/caruspex/ecus/psa.csv` rows `brand='opel'` (3 shared PSA-EMP2 rows, scope `opel_psa_emp2_shared_csv`);
- `wp25_ecu_topology.py` labels AEE2004.ev sourced Opel CMP modules `brand='opel'` (9 rows).

These are deliberate "shared platform applied to Opel" rows, but `gm.csv` is GM GMLAN data and `psa.csv` is PSA; if strict brand provenance is desired, tag them `gm`/`psa` with an `opel_shared_platform=true` flag instead.

---

### V. `manuals` — mislabeled multi-brand / source-derived docs

```sql
-- 61 rows under data/vag/community_coding are all tagged volkswagen
SELECT source, brand, count(*) FROM manuals
WHERE source LIKE 'data/vag/community_coding/%'
GROUP BY source, brand;
-- carscanner_coding_guides.json 7 (all volkswagen)
-- carscanner_pages.json        1 (volkswagen)
-- carscanner_posts.json       11 (volkswagen)
-- mrfix_vag_posts.json        50 (volkswagen)
-- TOTAL = 69 rows under community_coding; 61 posts/pages in the two post files.
```

At least **27 rows** in those two post files have explicit non-VAG brands in title/identifier/URL:

```sql
SELECT id, source, title FROM manuals
WHERE source IN ('data/vag/community_coding/mrfix_vag_posts.json',
                 'data/vag/community_coding/carscanner_posts.json')
  AND (lower(title) LIKE '%bmw%' OR lower(title) LIKE '%volvo%'
       OR lower(title) LIKE '%ford%' OR lower(title) LIKE '%citroen%'
       OR lower(title) LIKE '%peugeot%' OR lower(title) LIKE '%mercedes%'
       OR lower(title) LIKE '%mini %' OR lower(title) LIKE '%saab%'
       OR lower(title) LIKE '%toyota%' OR lower(title) LIKE '%hyundai%'
       OR lower(title) LIKE '%kia%' OR lower(title) LIKE '%psa%')
ORDER BY source, id;
-- 27 rows (e.g. ids 50956 Toyota Prado, 50957 Hyundai&Kia,
-- 50970-50975 BMW, 50976 Citroen C4, 50977 Ford Mondeo, 50979/81/87/95/99/51005/06 Volvo,
-- 50980/94 Peugeot, 50983 PSA 2.0 diesel, 50984-86 Ford, 50990 Mercedes W211, 50993 Mini,
-- 50998 Saab 9-3, 51004 VW).
```

Other `manuals` brand leaks:
- `data/staged/manuals_pipeline/diag_reports_146/honda_crv_III_2007_diesel.pdf.pdf.txt` → `generic` (should be `honda`; `load_manuals` diag-report brand whitelist lacks `honda`). Exact SQL: `WHERE source='data/staged/manuals_pipeline/diag_reports_146/honda_crv_III_2007_diesel.pdf.pdf.txt' AND brand='generic'` = 1.
- `data/staged/manuals_pipeline/parsed/ocr_schematics.json` → `VOLVO_SCHEMATIC` row brand `generic` should be `volvo` (1 row); `wican_obd_pro_sch_v151` has no automotive make (generic acceptable).
- `data/staged/wikis_and_dbcs/ioniq_2017_canair.html` → `generic` should be `hyundai`; `leaf_obd_pids.html` → `generic` should be `nissan`; `fiesta_can_wiki.html` → `generic` should be `ford`; `staged/wikis_and_dbcs/goingelectric_obd2.html` title `VW e-Up` → `generic` should be `volkswagen` (4 rows).
- `data/global/rusefi-oem-docs/*` and its duplicate `data/vag/wp23_deep_hunt/rusefi-vag-oem-docs/*`: many generic-brand docs have explicit make titles (BMW M73 harness, Mercedes E320/E430/S430/M119, Mitsubishi 3000GT, Honda Element, Mazda Miata, Audi Allroad, Porsche Cayenne, GM models, etc.); 25+ generic rows. Lower priority because repo-level docs are generic rusEFI documentation but brand-specific pages could be tagged.
- `data/hyundai/wp23_deep_hunt/universal-diagnostic-tool/internal/repair/hints.json` 68 rows brand `generic` — generic OBD-II repair hints; **not** a brand error (despite Hyundai source path).
- `data/vag/community_coding/mrfix_vag_posts.json` also includes non-automotive posts (baking soda blasting, toy drone, Karcher Puzzi, AliExpress) under brand `volkswagen`; consider `generic`.

---

### W. `dids_pids` / `ecus` / `dtcs` / etc. — additional source-only / alias checks (not necessarily wrong)

- **OBDb `dids_pids` for all models except Holden** (295,992 rows) already get correct per-model brand from `global_ev_auto` `parse_obdb_obj` + `brand_from_text(repo...)`; `data/ev/obdb/Nissan-Leaf` → nissan, `Dacia-*` → dacia, `Genesis`/`Kia-*` → genesis/kia, `Scout` → toyota etc. Only Holden failed due missing `BRAND_TOKENS["holden"]`.
- **`dtcs` generic from `data/toyota/.../generic_dtc.tsv` (18,830 rows)** and **`data/hyundai/.../sae*.dtc` (2,691 rows)** are genuine SAE/generic code tables (their filenames/source subdir says generic/SAE); not mislabeled, despite sitting under `data/toyota` / `data/hyundai`.
- **`dtcs` generic from `data/vag/wp19_deep_hunt/dtc-database/...`** and other generic SAE catalogs are generic by design.
- **`dids_pids` `data/renault/.../ev-obd-pids/ford/MachE.json`**, `volkswagen/*.json`** are correctly branded `ford`/`volkswagen`; the parent `renault` folder is a staging/collection location, not a brand conflict.
- **`ecus` / `dids_pids` `data/ddt4all/ecu-json`**: `ddt4all` is a multi-brand corpus; 5,700 `ecus`/5,464 `dids`/2,867 `routines`/2,257 `dtcs` generic rows are mostly multi-brand/unknown/training-project rows. A subset has explicit brand evidence in name/vehicle (e.g. 73 `ecus` rows vehicle `DCM Renault`, 2 `Injection NISSAN`, 8 `FrontCamera...daimler`, ~11 `dids` identifier/name mentioning Nissan/Renault, 4 `routines` naming Nissan/Renault) and could be reduced by explicit per-file brand map; these are lower-confidence and not counted in the primary bug classes above.

---

### X. Ingestor root-cause summary (files to fix before re-ingest)

| File / function | Bug | Affected tables/classes |
|---|---|---|
| `tools/ingestors/mb_bmw_tr_wp19b.py` `_load_unlockecu()` lines 197/259 | Hardcodes `brand="mercedes"` for all UnlockECU providers/ECUs | `seedkey_refs` 1,977; `ecus` 1,930 |
| `tools/build_unified_sqlite.py` `load_seedkey_refs()` lines 5866/5891 | Hardcodes `brand="generic"` for all staged UnlockECU rows/algorithms | `seedkey_refs` 1,943 + 9 explicit algorithms (43 total generic) |
| `tools/ingestors/wp29_complete.py` `_brand_text()` line 103 + `_ingest_dtc_json_file()` line 1377 | Token-order on full path: `psa` beats `fiat/peugeot/citroen/ds`; `ford` beats `mazda` | `dtcs` 19,289 + 139 |
| `tools/ingestors/wp29_complete.py` `_ingest_psa_re_security_refs()` line 1435 | Hardcodes `brand="psa"` for FIAT.full/MMC.full/TOYOTA.full | `seedkey_refs` 82 |
| `tools/ingestors/wp29_complete.py` `_ingest_topology_sources()` lines 755 + 833 | OBDb brand from `parts[0]`; caruspex brand from `path.stem` missing tokens (`jlr/vag/aiways/gac/maxus/rivian/saab`) | `ecu_topology` 284 + 116; `ecus` 119 |
| `tools/build_unified_sqlite.py` `_psa_re_brand()` line 4528 | Missing `NEA2020.full` mapping → invalid brand `nea2020full` | `ecus` 35 |
| `tools/build_unified_sqlite.py` `load_fiat_ecus()` line 5507 | Key brand `fiat` forced for multi-make Marelli catalog | `ecus` 535 total / 43 explicit other-make |
| `tools/build_unified_sqlite.py` `load_fiat_tr_dids()` line 3690 | Hardcodes `fiat` for Alfa Romeo Giulia/Stelvio + clubalfa PIDs | `dids_pids` 256 |
| `tools/ingestors/global_ev_auto.py` `brand_from_text()` line 162 + auto handlers lines 2010/1942/1900 | Exact-token tokenizer misses `mg4/mg5/mazda3/holden`, defaults to path brand or `generic`; auto handlers duplicate dedicated rows | `dids_pids` 364 MG generic + 51 Mazda3 toyota + 35 HKMC renault + 1,037 Holden generic |
| `tools/ingestors/wp29_complete.py` `_ingest_json_generic()` line 3472 | OVMS brand uses `path.parent.name` = `dev` | `dids_pids` 27,442 |
| `tools/ingestors/wp29_complete.py` eobd1260 block lines 2769–2799 | Brand from `vehicles` only, misses profile name/typos | `ecus` 184 generic (130 explicit-brand) |
| `tools/build_unified_sqlite.py` `load_delphi_dids/ecus/routines/proxi` + `load_routines()` lines 6101–6122 | Raw `manufacturer_key`/`applicability` passed to `norm_brand()` → short slugs/composite strings | 7,566 short-slug rows + 23 composite routine rows |
| `tools/build_unified_sqlite.py` `load_manuals()` diag report prefix whitelist + community-coder loaders | Hardcoded VW for multi-brand MRFIX/CarScanner posts; brand whitelist misses Honda; generic HTML/wiki loaders | `manuals` 27 + 1 + 4 (+ generic rusEFI titles) |

---

# 2. EXACT PAYLOAD INVENTORY — WP33 STAGED REPOS

## 2.1 Staging totals & manifest verification

| Directory | Files (excl. `.git`) | Bytes | Manifest |
|---|---:|---:|---|
| `data/staged/wp33_v1_other_brands/` | 1,166 | 26,142,521 | 17 items, all paths present (manifest itself = 1 JSON file) |
| `data/staged/wp33_v1_honda_nissan/` | 92 (91 + `manifest.json`) | 9,940,842 (manifest sum 9,898,060 for 91 files) | `manifest.json`: `file_count=91`, `total_bytes=9,898,060`; **all 91 files match size and SHA-256** |

Repo-by-repo file counts and sizes:

| Repo | Files | MB |
|---|---:|---:|
| `mazda/mazda-dpf-logger` | 10 | 0.06 |
| `mazda/agronick_mazda_pids.csv` | 1 | 0.00 |
| `suzuki/Suzuki-SDL-Viewer` | 7 | 0.07 |
| `suzuki/suzui-rs` | 24 | 0.12 |
| `subaru/FreeSSM` | 243 | 4.07 |
| `subaru/LibSSM2` | 32 | 0.19 |
| `mitsubishi/obd-profile-logger` | 151 | 1.47 |
| `mitsubishi/MUT-III-SE-Reverse-Engineering` | 5 | 0.04 |
| `mitsubishi/Lancer-Scan` | 10 | 0.01 |
| `mitsubishi/ecu-explorer` | 468 | 7.60 |
| `volvo/VolvoDiagToolkit` | 149 | 1.72 |
| `volvo/volvo_vida_db` | 25 | 0.37 |
| `volvo/volvo-passthru-cem` | 9 | 8.41 |
| `jlr/sdd_engineer_code` | 5 | 0.03 |
| `jlr/ccf_parser` | 10 | 0.10 |
| `jlr/sdd_exml` | 3 | 0.04 |
| `jlr/smartgauges_exml` | 13 | 1.83 |
| `HondaReflashTool` | 12 | 0.78 |
| `Honda_Keihin_KLine_Protocol` | 3 | 0.01 |
| `Nissan-Leaf-Bruteforce-Upgrade` | 4 | 0.02 |
| `VehicleDiagnostic` | 71 | 0.95 |
| `honda-hds-help` | 1 | 8.13 |

## 2.2 Per-repo exact parseable payloads and schemas

### 2.2.1 `mazda/mazda-dpf-logger` (Rust; 10 files, 0.06 MB)
- **Files:** `Cargo.toml`, `Cargo.lock`, `README.md`, `LICENSE` (MIT), `.gitignore`, `src/{main.rs,adapter.rs,pids.rs,protocol.rs,leds.rs}`.
- **Parseable records:** `src/pids.rs` defines `pub const PIDS: &[Pid]` with **14 PID entries** (`command`, `name`, `unit`, `length`, `decode`):
  - **8** Mazda Mode `0x22` commands: `22DD01` odometer, `220380` regeneration_active, `220434` distance_since_regeneration, `220432` regeneration_count, `22042C` pm_acc, `22042B` pm_acc_dsd, `22042D` pm_gen, `22F47A` dpf_differential_pressure.
  - **6** standard Mode `01` commands: `010C`, `010D`, `0105`, `0110`, `0142`, `0178` — total **14** PID entries.
  - `EGT_NAMES` array **4** names (`exhaust_temperature_bank1` + sensors 1–4).
- **Schema:** Rust `Pid { command: &str, name: &str, unit: &str, length: usize, decode: fn(&[u8])->f64 }`.
- **Structured data files:** none (no JSON/CSV).

### 2.2.2 `mazda/agronick_mazda_pids.csv` (CSV; 1 file, 4,806 B)
- **Rows:** 51 data rows + header.
- **Columns (12):** `Name, ShortName, ModeAndPID, Equation, Min Value, Max Value, Units, Header, startDiagnostic, stopDiagnostic, scale, minimumRefreshDelayMillis`. Header tokens contain leading spaces inside quotes; strip/quoted parse required.
- **Distribution:** 47 Mode `0x22`, 2 Mode `0x0B`, 1 `0x01`, 1 `0xFF`; `Name` prefixes: 49 unprefixed, 2 `[FORD]...`; `Header` values: blank 25, `7E0` 14, `7E1` 5, `TCM` 1, `Auto` 1, `726` 1, `761` 1, `793` 1, `720` 1, `764` 1.

### 2.2.3 `suzuki/Suzuki-SDL-Viewer` (Python; 7 files, 0.07 MB)
- **Files:** `sdlview.py` (52,708 B, 1,100 lines), `README.md`, `LICENSE` MIT, `build.bat`, `.gitignore`, `assets/sdlview.ico`, `assets/sdlview.png`.
- **Parseable data:** no external data file; `sdlview.py` contains protocol constants/classes (`SDLPort`, `Link`, `GraphTab`, `App`; 53 `def`s; constants `BAUD=7812`, `ADDRS=0x30`, `CHUNK=24`, `STOP_FRAME=bytes(8)`); live CSV export is runtime-only. No hardcoded DTC/PID table (0 `DTC`/`PID` tokens; protocol is generic SDL read 0x10/0x13 + idle 0x15 C0).

### 2.2.4 `suzuki/suzui-rs` (Rust; 24 files, 0.12 MB)
- **Files:** `Cargo.toml/lock`, `Cross.toml`, `.cargo/config.toml`, `LICENSE` MIT, `README.md`, `CHANGELOG.md`, `.github/workflows/ci.yml`, `script.sh`, `src/{lib.rs,main.rs,sdl.rs,strings.rs,toggle_detector.rs}`, `src/widgets/{airflow,electrical,engine,flags,fuel_ignition,temperature,throttle,vehicle}.rs`.
- **Parseable data:** `src/sdl.rs` (30,809 B, 861 lines) defines enums `ObdAddress`, `ScanToolParameter` and structs `ScanToolParameterValue`, `EngineContext`, `SuzukiSdlViewer`; embedded parameter table is Rust code rather than separate CSV/JSON. No external data records.

### 2.2.5 `subaru/FreeSSM` (C++/Qt + XML defs; 243 files, 4.07 MB)
- **Files:** 57 `.cpp`, 59 `.h`, 49 `.png` (mostly icons/background), 32 `.ui`, 13 `.txt`, 6 `.html`, 6 `.ico`, 5 `.xml`, 4 `.ttf`, 3 `.ts`, 3 `.svg`, `FreeSSM.pro`, `README.txt`, LICENSE files.
- **XML definitions (4 SSM1 + 1 J2534 config):**
  - `definitions/SSM1defs_ABS.xml` — valid XML: **12 `<MB>`** measurement blocks, **16 `<SW>`**, **2 `<SWBLOCK>`**, 9 `<ADDRESS>`, 8 `<BIT>`, 1 `<YEAR>`, 4 `<SYSTEMDESCRIPTION>`; no `<DC>`/`<CODE>` nodes.
  - `definitions/SSM1defs_AirConditioning.xml` — **raw XML is not well-formed**: unescaped `&F` inside `<FORMULA>&F</FORMULA>` at line 289 (parser error at line 289 col 13). After escaping `&`→`&amp;`: **51 `<MB>`**, 1 `<DCBLOCK>`, 27 `<ADDRESS>`, 2 `<YEAR>`, 2 `<SYSTEMDESCRIPTION>`, 2 `<MODELNAME>`; no `<SW>`/`<DC>`/`<CODE>` nodes.
  - `definitions/SSM1defs_CruiseControl.xml` — **5 `<MB>`**, **16 `<SW>`**, 2 `<SWBLOCK>`, **49 `<DC>`**, 2 `<DCBLOCK>`, **23 `<CODE>`**, 7 `<ADDRESS>`, 1 `<YEAR>`, 2 `<SYSTEMDESCRIPTION>`, 2 `<MODEL>`, 26 `<VALUE>`, 10 `<BIT>`.
  - `definitions/SSM1defs_Engine.xml` — **272 `<MB>`**, **218 `<SW>`**, 73 `<SWBLOCK>`, **336 `<DC>`**, 49 `<DCBLOCK>`, **44 `<CODE>`**, 405 `<ADDRESS>`, 8 `<YEAR>`, 9 `<SYSTEMDESCRIPTION>`, 3 `<MODEL>`, 6 `<MODELNAME>`, 3 `<VALUE>`, 479 `<BIT>`.
  - `definitions/J2534libs.xml` — 1 `J2534LIB` (`name="Unknown J2534 interface"`, `api="04.04"`, `path="./libj2534.so"`) with 3 `PROTOCOL` entries.
  - **Totals across 4 SSM1 XML defs:** **340 `<MB>` nodes** (= measurement blocks, *not* megabytes), 250 `SW`, 77 `SWBLOCK`, 385 `DC`, 52 `DCBLOCK`, 67 `CODE`, 448 `ADDRESS`, 497 `BIT`; plus 512 `TITLE`, 209 `UNIT`, 74 `FORMULA`, 74 `PRECISION`, 30 `VALUE`, 12 `YEAR`, 17 `SYSTEMDESCRIPTION`, 6 `MODEL`, 8 `MODELNAME`.
- **Xml schema:** `<FSSM_SSM1_DEFINITIONS version=... format_version=...>` → `<DEFINITIONS><ID_BYTE1 value=...>` / `<YEAR>` / `<SYSTEMDESCRIPTION>` / `<MODEL>`; `<DATA_COMMON><MB id=...>` (measurement block carrying `UNIT`, `FORMULA`, `PRECISION`, `TITLE lang=en/de/tr`), `<SW id=...>` (switch/test), `<SWBLOCK>`, `<DCBLOCK><DC id=...>` with `<CODE>`/`<VALUE>`.
- **Other parseable language files:** translations `doc/help_{de,en,tr}.html`, `resources/changelog_{de,en,tr}.txt`, C++ localized strings `SSMFlagbyteDefinitions_{de,en,tr}.cpp`; `LICENSE.txt`, `README.txt`.
- **Structured data records:** 4 XML definitions (1 malformed) + 1 J2534 config; source code is the rest.

### 2.2.6 `subaru/LibSSM2` (C#; 32 files, 0.19 MB)
- **Files:** 22 `.cs`, 2 `.csproj`, 1 `.sln`, 4 `.txt`, 2 `.sh`.
- **Parseable data:** none structured; `SSM2_Protocol.txt` (35,627 B) specification prose, `README.txt` 11,582 B, `COPYING.txt` GPL-3.0, `TODO.txt`.
- **Library schema:** C# classes `Ssm2Packet`, `Ssm2InitRequest/Response`, `Ssm2ReadAddressesRequest/Response`, `Ssm2ReadBlockRequest/Response`, `Ssm2WriteAddressRequest/Response` under `LibSSM2/` + tests. 0 SQLite-injectable records.

### 2.2.7 `mitsubishi/obd-profile-logger` (Swift app + JSON profiles; 151 files, 1.47 MB)
- **Files:** 107 `.swift` (App/Core/Link/Probe/Tests), 14 `.md`, 12 `.png` (app icons), 4 `.json`, 5 `.sh`, 2 `.py`, 2 `.yml`, 3 `.plist`, etc.
- **Parseable JSON data files:**
  1. `profiles/mitsubishi/outlander-2016-4n14.json` (89,804 B) — top keys: `schemaVersion=1`, `id="mitsubishi-outlander-2016-4n14"`, `manufacturer="Mitsubishi"`, `model="Outlander"`, `year=2016`, `engine="4N14 2.2 DiD"`, `market="AU"`, `calibrationIDs=["1860C97201"]`, `vinPrefixes=["JMFXLGF6W"]`, `identity` (`probeLIDs` 3, `discriminators` 2, `plausibility` 1), `roles` **22** (highlights list 17, injectorLearningItems list 20, etc.), `service` (`readByLocalIdentifier:"21"`, `readByIdentifier:null`), `transport` (`elmProtocol:"6"`, `modules` 2: ECM 7E0/7E8, TCM 7E1/7E9), `standard` **10** OBD-II PIDs, `notes` 3, `blocks` **75** (LIDs from `01`…`C0`) containing **273 parameters**.
     - **Parameter schema:** `{itemNumber:int, name:string, byte:int, length:int, factor:float, offset:float, unit?:string, observed?:{raw:int,value:float}, unavailableRaw?:...}`.
     - **Block schema:** `{lid:"XX", parameters:[...]}`; each block has one LID → params itemNumber mapping.
  2. `profiles/generic/iso15765-can.json` (2,467 B) — `schemaVersion=1`, `id="generic-iso15765-can"`, manufacturer Generic, `standard` 12 PIDs, `blocks` **0**, transport 1 module ECM 7E0/7E8, notes 4.
  3. `App/Resources/Assets.xcassets/{Contents,AppIcon.appiconset/Contents}.json` — asset catalogs (not diagnostic data).
- **Scripts:** `Research/decrypt_exdf.py` (1,379 B, decrypts Mitsubishi .exdf), `tools/generate_profile.py` (11,614 B, generates profile from decrypted EXDF + optional probe).
- **Source references:** `Core/Sources/OBDCore/MUT21.swift`, `VehicleSpec.swift`, `ProfileResolver.swift`, etc.; no local session recordings (only `sessions/README.md`).

### 2.2.8 `mitsubishi/MUT-III-SE-Reverse-Engineering` (Python; 5 files, 0.04 MB)
- **Files:** `LICENSE.md` CC-BY-SA-4.0, `README.md`, `part-1/decrypt_exdf.py` (4,650 B, 162 lines; functions `reverse_bits`, `decrypt_exdf`, `pretty_print_xml`, `decrypt_exdf_file`, `main`), `part-1/decompile_assemblies.py` (4,353 B, 129 lines; `decompile_assembly`, argparse/subprocess), `part-2/exploring-commondb.py` (10,735 B, 261 lines; `find_vin_search_file`, `lookup_vin`, `vehicle_config`, `select_configuration`, `canbus_spec`, `engine_name`, `transmission_name`, `model_name`, `destination_name`, `maker_name`).
- **Parseable data records:** **0 local data files**; RE scripts target external `.exdf` / XML commondb / .NET assemblies. No `.exdf` sample is in repo (raw `.exdf` handled in `obd-profile-logger/Research`).

### 2.2.9 `mitsubishi/Lancer-Scan` (C; 10 files, 0.01 MB)
- **Files:** `main.c` (148 lines), `libftdimut.c` (76 lines), `libftdimut.h`, `test.c` (53 lines), `Makefile`, `NOTES` (38 lines), `README.md`, `libftdimut-credits.md`, `LICENSE` MIT, `.gitignore`.
- **Parseable records:** 0; no tables. MUT-III over FTDI constants (`FT_SetBaudRate 15625`), GUI scan skeleton, `mutScan()`. `NOTES` only URLs/links (MUT requests/DTC references; not embedded).

### 2.2.10 `mitsubishi/ecu-explorer` (TypeScript monorepo; 468 files, 7.60 MB)
- **Files:** 287 `.ts`, 77 `.md`, 53 `.json` (mostly package/tsconfig/vscode configs), 15 `.js`, 12 `.svelte`, 5 `.png`, 2 `.xml` (1 valid fixture, 1 malformed fixture), etc.
- **Compiled diagnostic tables in TypeScript (parseable via TS/AST or regex):**
  - `packages/device/protocols/mut3/src/mode23-parameters.ts`: **25** `RAW_MODE23_PARAMETERS` entries (address, size, name, unit, optional decode/min/max), 1 research profile (status `"unavailable"`).
  - `packages/device/protocols/mut3/src/rax-parameters.ts`: **8** RAX blocks (`A`–`H`) with **33** bit-level parameters total (`C4, D4, B5, E4, F4, G4, A4, H4`), schema `RaxBlockDef {blockId, description, requestId, blockSize, parameters:[{name,unit,bitOffset,bitLength,convert,category,minValue,maxValue,signed}]}`; helper `extractRaxParameter`.
  - `packages/device/protocols/mut3/src/golden-usdm-v3.ts`: **39** direct Mode23 channel tuples (`2-Byte RPM`…`Cruise Light`), 1 experimental live profile.
  - `packages/device/protocols/mut3/src/mutiii-can-profile.ts`: **33** built-in EvoX CAN-MUT-III channels (`channelKey`+`request {bank,slot,raw}`+`decode {eval,metricEval,unit,responseBytes,signed}`), plus `MUTIII_CAN_PID_DESCRIPTORS`.
  - `packages/device/protocols/mut3/src/logging-profiles.ts`: **0 built-in profiles**; parses EvoScan logging-profile XML (`parseEvoScanLoggingProfilesXml`) into profiles/channels.
  - `packages/device/protocols/subaru/src/sst-parameters.ts`: **6** SST blocks with **32** parameters total (`TRANS 5, PRES 5, SLIP 6, SOL 4, STATE 7, CALC 5`); schema `{name,unit,bitOffset,bitLength,convert,category,minValue,maxValue,pid}`; `SST_PARAM_BY_PID`.
  - `packages/device/protocols/uds/src/services.ts`: **13** `UDS_SERVICES`, **3** session types, **18** NRC entries (plus `UDS_NEGATIVE_RESPONSE=0x7f`).
  - `packages/core/src/checksum/algorithms.ts`: **9** checksum families / 19 exported functions (CRC32, sum, XOR, Mitsucan, Subaru Denso, SSM, Nissan Std/Alt2, NCS).
  - `packages/device/protocols/mut3/src/evoscan-runtime.ts` parser for EvoScan XML; `packages/definitions/ecuflash/src/index.ts` (44 KB XML definition parser); `packages/definitions/ecuflash/test/fixtures/{valid-xml/sample-definition.xml,invalid-xml/malformed.xml}` only synthetic fixture (`ROMExtension` 2011 USDM Evo X with fingerprints/tables).
  - `packages/device/protocols/subaru/src/sst-decoder.ts`, `packages/device/protocols/mut3/src/security.ts`, `packages/core/src/checksum/algorithms.ts`, etc. — protocol code; **no ROM binaries/data dumps** in repo.

### 2.2.11 `volvo/VolvoDiagToolkit` (Python/C++ + YAML; 149 files, 1.72 MB)
- **Files:** 64 `.py`, 21 `.ps1`, 17 `.md`, 16 `.yaml`, 8 `.cpp`, 4 `.txt`, 4 `.h`, 3 `.png`, 3 `.sh`, CMake lists, etc.
- **YAML definitions:** 14 files under `definitions/volvo/p1/` (plus `compatibility.yaml` and `definitions/simulator/fake.yaml`):
  - `abs.yaml`: 1 ECU, **93 parameters**; `abs-extra.yaml`: **13** params.
  - `bpm-extra.yaml`: **1** param; `cem.yaml`: 1 ECU, **69** params; `cem-extra.yaml`: **13** params.
  - `d4164t.yaml`: 1 ECU, **40** params; `d4164t-extra.yaml`: **95** params.
  - `dim.yaml`: 1 ECU, **41** params; `dim-extra.yaml`: **17** params; `icm-extra.yaml`: **53** params.
  - `cabin-modules.yaml`: 2 ECUs (ICM/BPM on 125 kbit/s bus 3).
  - `dtc-ecm.yaml`: `count: 154`, **154 DTC code→text entries** (4-hex Volvo IDs, 16-bit).
  - `config-cem.yaml`: `identity.fields` **34** bitfields, `car_config.options` **99** byte options, `installed_modules.modules` **23** module bit positions; `vehicle.yaml`: 2 buses + configuration metadata.
  - **Total parameters across `p1`: 435**; total ECUs declared across YAML: 6 (ABS, ICM, BPM, CEM, ECM, DIM).
- **Schema:** YAML top-level `ecus: {NAME: {tx,rx,protocol,volvo_group,bus,baudrate,description}}`, `parameters: {key: {name,ecu,protocol,group,identifier,encoding:{type,scale,offset,byte_offset},unit,status,source,...}}`; `dtc-ecm.yaml` `codes: {"XXXX": "text"}`; `config-cem.yaml` `identity.fields`, `car_config.options` (`byte`, `name`, `values: {code: label}`), `installed_modules.modules` (`offset_bits`, `name`).
- **Python/C++ code:** CLI/analysis/transport/protocol modules (`python/volvo_diag/*.py`, 64 files), proxy/J2534 C++ (`proxy/`, `fake-j2534/`, `test-client/`), scripts (21 `.ps1` carcom extractors), tests; no raw CAN logs/database dumps local.

### 2.2.12 `volvo/volvo_vida_db` (Python/PowerShell extractors; 25 files, 0.37 MB)
- **Files:** 11 `.py` (`scripts/{__init__,build_database,carcom,d2,evaluate_conversion,filter_scripts,find_vehicle_profiles,read_csv,vin_decoder}.py`), 7 `.ps1` (`sql/extract_{documents,images,procedures,scripts,services}.ps1`, `generate_csv.ps1`, `sql_server.ps1`), `.bat`, `requirements.txt` (98,260 B), `.python-version`, `pyproject.toml`, `uv.lock`, README 6,709 B, tests.
- **Parseable records:** **0 local data records** — extractor scripts only; `carcom.py` 692 lines/108 SQL references, `d2.py` 346/24, etc.; expects local VIDA 2014D SQL Server database. No `.sqlite/.db/.sql` data file.

### 2.2.13 `volvo/volvo-passthru-cem` (binary reference; 9 files, 8.41 MB)
- **Files:** `volvo_diag_server.exe` **7,539,712 B** (never execute), `LICENSE.md`, `README.md` (17,192 B), `.gitignore`, 5 PNG screenshots (`docs/screenshots/01_diagnostics_scan.png`, `02_live_telemetry.png`, `03_service_calibrations.png`, `04_car_configuration_cem.png`, `dashboard.png`).
- **Parseable data:** 0 structured records; binary-only reference. 5 useful UI screenshots have no OCR text extraction.

### 2.2.14 `jlr/sdd_engineer_code` (Python/JS; 5 files, 0.03 MB)
- **Files:** `sdd_key.py` (13,875 B, 322 lines; function `generate_random_seed`, algorithm constants), `scripts/sddPasswordCalculator.js` (9,967 B), `scripts/sddUI.js` (2,457 B), `sdd_key.html`, `README.md`.
- **Parseable records:** 0 external data files; JLR SDD seed/key calculator implementations.

### 2.2.15 `jlr/ccf_parser` (Python; 10 files, 0.10 MB)
- **Files:** `ccfparser.py` (21,983 B), `modules/{__init__,cansearch,ccfdataload,ccfdatatext,cdconv,vinload}.py` (7 Python files total), `README.md` (5,701 B), `LICENSE` GPL-3.0, `.gitignore`.
- **Parseable records:** 0 bundled CCF/SDD XML data; parser requires external `--xdir` SDD XML + CCF hex/dump input. CLI supports `--ccfhex`, `--ccf`, `--dump` (`cd` candump / `st` hex), `--can_id` 401/402/400/404/405, `--lang`, `--xml`, `--json`, `--export`, `--vin`, `--rebuild`; CCF `401` crypt CAN parser.

### 2.2.16 `jlr/sdd_exml` (Python; 3 files, 0.04 MB)
- **Files:** `sdd_exml.py` (3,870 B), `README.md` (557 B), `LICENSE` GPL-3.0.
- **Parseable records:** 0 data; 3DES ECB encrypt/decrypt SDD EXML/XML using hardcoded key `YmZwZlQrQ3V4dVltNTArWE9s` (parity-adjusted, 3DES).

### 2.2.17 `jlr/smartgauges_exml` (C++/binary; 13 files, 1.83 MB)
- **Files:** `exml/main.cpp` (4,276 B — 3DES encrypt/decrypt file routine, same magic key), `hack/main.cpp` (1,614 B), `hack/detours.h`, `hack/detours.lib`, `Bin/x86/exml.exe` (783,872 B), `Bin/x86/hack.dll` (452,608 B), `.sln`, `.vcxproj*`, `README.md`.
- **Parseable data:** 0 structured records; binary/source reference only (never execute).

### 2.2.18 `HondaReflashTool` (C# + text tables; 12 files, 0.78 MB)
- **Files:** 8 `.cs` (`Class_Checksums.cs`, `Class_Cypher.cs`, `Class_ECUS.cs`, `Class_ODB.cs`, `Class_RWD.cs`, `GForm_Main.cs`, `GForm_PlatformSelect.cs`, `frmOBD2Scan.cs`), 3 `.txt`, `README.md`.
- **`ECUS_KEYS.txt`** — **4,749 lines/rows**, **4,707 unique lines**, **4,658 unique part numbers**, all 3 pipe columns `part|key12hex|suffix`; key always 12 hex chars. Example `1K001-R9C-A530..|122208180223|123456`.
- **`BootLoaderSumBytesList.txt`** — **958 rows**, **892 unique rows**, 2 columns `part|sum_decimal` (e.g. `37805-RRB-A140|174`).
- **`OBD2.txt`** — **1,445 rows**, **1,445 unique P-code keys**, `code,description`; **13 rows contain extra commas** in descriptions (`1,432` rows have exactly 1 comma, `10` have 2, `2` have 5, `1` has 3) → parse with `split(',', 1)` not CSV naive field count.
- **C# algorithms:** `Class_Cypher.cs` — `GetKey01` (16-bit `(((k2? (seed*k1)%k2 : seed*k1) ^ (seed+k0)) & 0xFFFF)`), `GetKey41` (32-bit rotate/xor/add), `Class_RWD.cs` — RWD load/compress/decompress/encrypt/decrypt/checksum helpers (`ConvertBIN2RWD_EncryptedFirmware`, `DecryptRWD`, `GetBootloaderSum`, etc.); `GForm_PlatformSelect.cs` 270 lines with platform models (`SH7055/7058/7059`, manual/auto/CVT, etc.); `GForm_Main.cs` UDS service sequences `10 02/03`, `27 01/03/05/35/41`, `31 01 FF00/FF01`; `frmOBD2Scan.cs` 293 KB scan UI.

### 2.2.19 `honda-hds-help/Help.html` (HTML; 1 file, 8.13 MB)
- **Size:** 8,127,226 B (~8.13 MB), 470,885 HTML tags.
- **Parseable records:** **20,315** unique `<p class="mnemonic">...</p>` blocks (all unique), 15,790 `DTC` mentions, 20 `<table>` elements, 304 `<a>` links. Prefixes: `4R` 17,001; `TCPF` 429; `PARSP` 342; `TMPHLP` 139; `ABIPA` 132; etc. Mnemonic-name keyword counts: `ABS` 484, `TPMS` 226, `DPF` 199, `EPS` 110, `EPB` 73, `Oil` 54, `VSA` 44, `SAS` 20, `Injector` 2 (prose content includes more; no raw CAN hex payloads).
- **Schema:** HTML fragments per mnemonic with `<h3>` (e.g. Information/Procedure/DTC), prose and HTML tables; parseable via BeautifulSoup/HTML parser; no JSON/CSV.

### 2.2.20 `Honda_Keihin_KLine_Protocol` (reference; 3 files, 0.01 MB)
- **Files:** `README.md` 1,758 B, `REQUEST - RESPONSE ECU HONDA K25 901.txt` 3,337 B (76 lines), `CIRCUIT UART KLINE.png` 8,195 B.
- **TXT parse:** **38 `Request :` lines + 37 `Response :` lines**, byte arrays `[fe, 04, 72, 8c]`, etc.; schema request/response frame lists (Keihin K-Line 10400 bps, 72/0F/74 table query); exact trace + README.
- **Image:** 1 schematic/circuit PNG, no OCR sidecar.

### 2.2.21 `Nissan-Leaf-Bruteforce-Upgrade` (C; 4 files, 0.02 MB)
- **Files:** `can-bridge-firmware.c` 19,443 B / 644 lines, `README.md` 3,381 B, `LICENSE` MIT, `.github/FUNDING.yml`.
- **Parseable records:** 0 structured data; firmware contains 6 hex CAN ID literals, functions/interrupt vectors (`TCC0_OVF_vect`, `PORTD_INT0_vect`, etc.); Leaf cluster CAN bridge reference logic. No CSV/JSON.

### 2.2.22 `VehicleDiagnostic` (React Native/JS; 71 files, 0.95 MB)
- **Files:** 15 `.js`, 10 `.png` (10 launcher/mipmap), 8 `.md`, 6 `.json`, 4 `.xml`, 2 `.tsx`, Android/iOS project files, docs (`EVALUATION_REPORT.md`, `PRE_VEHICLE_TEST_EVALUATION.md`, etc.).
- **Parseable JS/TS data/logic:**
  - `parameterDatabase.js` (12,051 B, 434 lines): `ParameterDatabase` class; **30 parameter entries**: `vw` 13 (`engine` 5, `transmission` 3, `abs` 2, `instrument` 3), `nissan` 7 (`engine` 4, `transmission` 2, `abs` 1), `standard` 10 (`engine` 10). Parameter schema `{id/hex: {name, description, unit, dataType, min, max, default, values?, safety, requiresSecurity?, warning?}}`.
  - `manufacturerProtocols.js` (8,879 B, 390 lines): `ManufacturerProtocols`, `VWProtocol` 182 lines, `NissanProtocol` 179 lines — VW/Audi KWP2000/TP2.0 and Nissan Consult-I (legacy; manifest role `consult_1_legacy_protocol_ref_only_NO_consult3_uds`).
  - `security.js` (3,806 B, 161 lines): `SecurityAccess` simplified seed-key methods (`calculateVWSeedKey`, `calculateNissanSeedKey`, `calculateKey`, `calculateGenericSeedKey`, attempt lockout).
  - `isotp.js` (4,346 B, 184 lines), `uds.js` (10,446 B, 430 lines), `backupRestore.js` (8,809 B, 337 lines), `main.js` (30,113 B, 1,046 lines; 16 functions incl `detectECUs`, `sendCommand`, `parseRPM`, `parseDTC`, etc.), `preload.js` (70 lines).
- **Worth noting:** no raw Nissan Consult-III UDS routine payload tables; legacy Consult-I reference only.

---

## 2.3 Staged assets summary (what is immediately parseable vs reference-only)

| Repo | Structured/parseable data | Count / record summary |
|---|---|---:|
| `mazda/mazda-dpf-logger` | Rust `PIDS` + `EGT_NAMES` | 14 PIDs + 4 EGT names |
| `mazda/agronick_mazda_pids.csv` | CSV 12 cols | 51 rows |
| `suzuki/Suzuki-SDL-Viewer` | Python SDL decoder | 0 external data rows (1,100 LOC) |
| `suzuki/suzui-rs` | Rust SDL decoder/table in code | 0 external rows (861-line `sdl.rs`) |
| `subaru/FreeSSM` | 4 SSM1 XML + 1 J2534 XML | 340 `<MB>` / 250 SW / 385 DC / 67 CODE / 448 ADDRESS across defs; AirCond XML needs `&` escaping |
| `subaru/LibSSM2` | SSM2 C# library + protocol spec | 0 data rows (35.6 KB spec) |
| `mitsubishi/obd-profile-logger` | 2 JSON profiles | Outlander: 75 blocks / 273 params / 22 roles / 10 std; generic: 0 blocks / 12 std |
| `mitsubishi/MUT-III-SE-Reverse-Engineering` | 3 Python RE scripts | 0 local data rows |
| `mitsubishi/Lancer-Scan` | C MUT3 FTDI tool | 0 data rows |
| `mitsubishi/ecu-explorer` | TS tables + 2 XML fixtures | 25 Mode23 + 33 RAX (8 blocks) + 39 Golden + 33 CAN-MUT3 + 32 SST (6 blocks) + 13 UDS services/18 NRC + 9 checksum families |
| `volvo/VolvoDiagToolkit` | 14 YAML P1 + 2 YAML helper | 435 params, 154 DTCs, 99 config options, 34 identity fields, 23 modules, 6 ECUs |
| `volvo/volvo_vida_db` | 11 py + 7 ps1 extractors | 0 local data rows |
| `volvo/volvo-passthru-cem` | `.exe` binary + 5 screenshots | 0 parseable rows (never execute) |
| `jlr/sdd_engineer_code` | Python/JS seed-key code | 0 data rows |
| `jlr/ccf_parser` | Python CCF parser | 0 local data rows (requires external SDD XML) |
| `jlr/sdd_exml` | Python 3DES EXML codec | 0 data rows |
| `jlr/smartgauges_exml` | C++/EXE/DLL EXML 3DES | 0 data rows (never execute) |
| `HondaReflashTool` | 3 TXT tables + 8 C# sources | 4,749 ECU keys + 958 bootloader sums + 1,445 OBD2 codes |
| `honda-hds-help` | `Help.html` | 20,315 unique mnemonic blocks |
| `Honda_Keihin_KLine_Protocol` | 1 trace TXT + 1 PNG | 38 request / 37 response frames |
| `Nissan-Leaf-Bruteforce-Upgrade` | C firmware + README | 0 structured rows |
| `VehicleDiagnostic` | JS/TS app data | 30 params (VW 13 / Nissan 7 / std 10) + 2 legacy protocols |

---

# 3. PDF / GÖRSEL / ÇOK DİLLİ RE ENVANTERİ (PDF / Image / Multilingual Docs / RE-Script Corpus Inventory)

## 3.1 PDF inventory under `data/`

**Exact file count:** **334 PDFs** (including all staged dirs, excluding `.git`/`node_modules`/`.venv`), **2,398,981,697 bytes** (2.40 GB / 2.234 GiB / 2,287.85 MiB), **40,796 pages** (parsed with PyMuPDF 1.28.2; 0 page-parse exceptions; MuPDF emitted two non-fatal decoder warnings).

### 3.1.1 Extraction status vs `manuals` table

| Status | Count | Notes |
|---|---:|---|
| PDFs with any embedded text (`chars > 0`) | **307** | 303 have >100 chars; 4 have 1–100 chars |
| PDFs with **zero embedded text** (image-only) | **27** | 620 pages, 92.34 MB; 2 already OCR'd, **25 await OCR** |
| PDFs with `.pdf.txt` sidecar | **84** | 49 `diag_reports_146` + 25 `manuals_pipeline/pdfs` + 10 `archive_pdfs` |
| Disk PDFs mapped to `manuals` row with nonempty content | **139 / 334** | 84 text-sidecars + 55 direct PDF-text ingestions |
| Disk PDFs mapped to `manuals` row with **empty** content | **1** | `renault/wp23_deep_hunt/bodybuilder_pdfs/Aufbaurichtlinie_MovanoB_08_2018_Movano_Teil_1-7.pdf` (id 61164, `wp23_renault_oem_manual_pdf`; PDF itself has 530,004 embedded chars over 449 pages but DB content=empty) |
| Disk PDFs with **no `manuals` row** | **194** | Includes 25 Togg/Chery/MG OEM manuals, 65 rusEFI OEM docs, 9 Turkey-public PDFs, etc. |

**`manuals` table PDF-linked row counts (322 `.pdf`-named rows + 2 OCR rows):**
- `diag_report_index`: 146 rows, 0 content (archive metadata index of 146 remote report entries — **not** local PDFs; don't count as failed extraction).
- `vw_ssp`: 63 rows, 25 with content / **38 empty catalog entries** with identifiers `SSP_201`, `SSP_203`, ... and paths `ssp/SSP_*.pdf` (not present in local 334 PDFs; catalog placeholders).
- `diag_report`: 49 rows, 49 content.
- `vag_ssp_modern_pdf`: 29 rows, 29 content.
- `oem_ssp_pdf`: 13 rows, 13 content.
- `archive_manual`: 10 rows, 10 content.
- `consult_manual_pdf`: 5 rows, 5 content.
- `oem_manual_pdf`: 5 rows, 5 content.
- `wp23_renault_oem_manual_pdf`: 1 row, 0 content (the empty-content Renault Movano above).
- `wp24_ford_document`: 2 rows total — 1 PDF (`Master List of Ford DTC Codes.pdf`, 49 chars content) + 1 Markdown (`Ford_PID_Reference_2009.md`, not counted among PDF rows).
- `ocr_schematic`: 2 rows, 2 content (from PDF schematics, not image files).
- **Total PDF-linked row count:** 322 `.pdf` path/identifier rows + 2 `ocr_schematic` = 324 rows; content-bearing rows = 139 matching 139 disk PDFs.

### 3.1.2 The 27 zero-text PDFs (OCR queue; 2 done, 25 remaining)

Already OCR'd into `data/staged/manuals_pipeline/ocr_schematics/{wican_obd_pro_sch_v151,volvo_schematic}.txt` and `ocr_schematic` manuals rows (2):
1. `global/meatpi-wican-fw/sch/wican_obd_pro_sch_v151.pdf` (1 page, 382 KB)
2. `global/volvo-can/doc/schematic.pdf` (1 page, 44 KB)

**Remaining 25 zero-text PDFs awaiting OCR (no text layer, no sidecar, no manuals content):**
- `stellantis/wp23_deep_hunt/gaucho1978__BACCAble/hardware/canable/MKS CANable Pro-V1.0/MKS CANABLE PRO PCB.pdf` (4p)
- `stellantis/wp23_deep_hunt/gaucho1978__BACCAble/hardware/canable/MKS CANable-V1.0/MKS CANABLE PCB.pdf` (4p)
- `stellantis/wp23_deep_hunt/servicemensch__TopolinoInfoDisplay/info/hardware/v2-1.28_round_TFT/LM2596S_DC-DC_Netzteil_Adapter_Step_down_Modul_Pinout.pdf` (1p)
- `stellantis/wp23_deep_hunt/servicemensch__TopolinoInfoDisplay/info/hardware/v2-1.28_round_TFT/MCP2515_CAN_Bus_Modul_Pinout.pdf` (1p)
- `vag/wp23_deep_hunt/rusefi-vag-oem-docs/OEM-Docs/VAG/14GolfTdiECUConnector.pdf` (7p)
- `vag/wp23_deep_hunt/rusefi-vag-oem-docs/OEM-Docs/VAG/14GolfTdiECUwiring.pdf` (6p)
- `vag/wp23_deep_hunt/rusefi-vag-oem-docs/OEM-Docs/VAG/2004-cayenne-3.2-1.pdf` (1p)
- `vag/wp23_deep_hunt/rusefi-vag-oem-docs/OEM-Docs/VAG/2004-cayenne-3.2-2.pdf` (1p)
- `vag/wp23_deep_hunt/rusefi-vag-oem-docs/OEM-Docs/VAG/2004-cayenne-3.2-3.pdf` (1p)
- `vag/wp23_deep_hunt/rusefi-vag-oem-docs/OEM-Docs/VAG/2004-cayenne-3.2-4.pdf` (1p)
- `vag/wp23_deep_hunt/rusefi-vag-oem-docs/OEM-Docs/VAG/2005-touareg.3.2.vr6.pdf` (4p)
- `vag/wp23_deep_hunt/rusefi-vag-oem-docs/OEM-Docs/VAG/2013 vw jeeta 26 ecu diagram.pdf` (5p)
- `vag/wp23_deep_hunt/rusefi-vag-oem-docs/OEM-Docs/VAG/2016-audi-r8.pdf` (511p, 71 MB)
- `vag/wp23_deep_hunt/rusefi-vag-oem-docs/OEM-Docs/VAG/2017 Audi Q5 20t ECU Diagram.pdf` (7p)
- `vag/wp23_deep_hunt/rusefi-vag-oem-docs/OEM-Docs/VAG/2017 Porsche Macan 20t ECU Diagram.pdf` (7p)
- `vag/wp23_deep_hunt/rusefi-vag-oem-docs/OEM-Docs/VAG/2018 Audi Q5 20t ECU Diagram.pdf` (10p)
- `vag/wp23_deep_hunt/rusefi-vag-oem-docs/OEM-Docs/VAG/2018 VW GTI ECU Diagram.pdf` (9p)
- `vag/wp23_deep_hunt/rusefi-vag-oem-docs/OEM-Docs/VAG/2020 VW GTI 20t ECU Diagram.pdf` (9p)
- `vag/wp23_deep_hunt/rusefi-vag-oem-docs/OEM-Docs/VAG/healights/2020-audi-a5-headlight-diagram.pdf` (7p)
- `vag/wp23_deep_hunt/rusefi-vag-oem-docs/OEM-Docs/VAG/healights/2020-audi-a5-headlight.pdf` (7p)
- `vag/wp23_deep_hunt/rusefi-vag-oem-docs/OEM-Docs/VAG/healights/2020-passat-headlight.pdf` (3p)
- `vag/wp23_deep_hunt/rusefi-vag-oem-docs/OEM-Docs/VAG/healights/2021-arteon-headlight.pdf` (3p)
- `vag/wp23_deep_hunt/rusefi-vag-oem-docs/OEM-Docs/VAG/healights/2021-atlas-headlight.pdf` (3p)
- `vag/wp23_deep_hunt/rusefi-vag-oem-docs/OEM-Docs/VAG/healights/2021-jetta-headlight.pdf` (3p)
- `vag/wp23_deep_hunt/rusefi-vag-oem-docs/OEM-Docs/VAG/healights/2021-passat-headlight.pdf` (3p)

*(Count check: 2 OCR'd + 2 CANable PCB + 2 Topolino pinouts + 21 rusEFI VAG diagrams = 27 zero-text PDFs; 21 of the 25 remaining are in `rusefi-vag-oem-docs`.)*

Per-directory PDF breakdown:

| Directory (relative to `data/`) | PDFs | MB | Text layer >0 | Zero-text | Mapped content | No manuals content |
|---|---:|---:|---:|---:|---:|---:|
| `staged/wp33_remaining_gaps/chinese_togg` | 25 | 1,160.51 | 25 | 0 | 0 | 25 |
| `vag/wp24_deep_hunt/vag-ssp-pdfs-modern` | 29 | 490.94 | 29 | 0 | 29 | 0 |
| `vag/wp23_deep_hunt/rusefi-vag-oem-docs` (OEM-Docs) | 65 | 367.09 | 44 | 21 | 0 | 65 |
| `staged/manuals_pipeline/turkey_public/pdfs` | 9 | 136.32 | 9 | 0 | 0 | 9 |
| `staged/manuals_pipeline/pdfs` | 25 | 55.68 | 25 | 0 | 25 | 0 |
| `staged/manuals_pipeline/archive_pdfs` | 10 | 35.47 | 10 | 0 | 10 | 0 |
| `vag/wp23_deep_hunt/vag-ssp-pdfs` | 13 | 27.36 | 13 | 0 | 13 | 0 |
| `global/talking-with-cars/docs` | 11 | 23.05 | 11 | 0 | 0 | 11 |
| `stellantis/wp23_deep_hunt/gaucho1978__BACCAble` | 20 | 19.77 | 18 | 2 | 0 | 20 |
| `stellantis/fiat_tr/pdfs` | 3 | 17.09 | 3 | 0 | 0 | 3 |
| `stellantis/wp23_deep_hunt/servicemensch__TopolinoInfoDisplay` | 5 | 4.07 | 3 | 2 | 0 | 5 |
| `bmw/bmw-advanced-tools/app` | 5 | 2.92 | 5 | 0 | 0 | 5 |
| `global/lucasveneno-dtc/data` | 6 | 2.90 | 6 | 0 | 0 | 6 |
| `stellantis/wp23_deep_hunt/oem_bodybuilder_pdfs` | 5 | 2.82 | 5 | 0 | 5 | 0 |
| `staged/wp32_deep_hunt/opel_vw` | 5 | 2.79 | 5 | 0 | 0 | 5 |
| `global/knio-carhack/OBD2` | 2 | 2.64 | 2 | 0 | 0 | 2 |
| `staged/wp33_remaining_gaps/renault_dacia` | 4 | 2.58 | 4 | 0 | 0 | 4 |
| `stellantis/wp23_deep_hunt/morcibacsi-PSAVanCanBridge` | 3 | 2.21 | 3 | 0 | 0 | 3 |
| `renault/wp23_deep_hunt/renault-cananalyze` | 2 | 1.46 | 2 | 0 | 0 | 2 |
| `staged/manuals_pipeline/diag_reports_146` | 49 | 1.04 | 49 | 0 | 49 | 0 |
| `nissan/wp22_deep_hunt/cansult` | 5 | 0.87 | 5 | 0 | 0 | 5 |
| `bmw/bmw-e65-canbus` | 2 | 0.80 | 2 | 0 | 0 | 2 |
| `gm/wp19_deep_hunt/GM-ECU-Simulator` | 2 | 0.62 | 2 | 0 | 0 | 2 |
| `nissan/wp19_deep_hunt/PiConsult` | 5 | 0.56 | 5 | 0 | 5 | 0 |
| `global/knio-carhack/CANUSB` | 4 | 0.51 | 4 | 0 | 0 | 4 |
| `staged/wp33_remaining_gaps/toyota_hkmc` | 4 | 0.47 | 4 | 0 | 0 | 4 |
| 16 single-PDF directories (`renault/wp23_deep_hunt/bodybuilder_pdfs` [mapped-empty Movano], `ev/evdash/docs`, `vag/mqb-steering-controller/docs`, `test_tools/elm_kline_doip/chipsoft-doip`, `bmw/ediabaslib/docs`, `stellantis/fiat_tr/docs`, `renault/cansee/doc`, `gm/wp22_deep_hunt/PNKP237-EHU32`, `global/meatpi-wican-fw/sch` [OCR], `ford/wp24_deep_hunt/kotchasaan-Ford_OBD2_Smart_Gauge`, `stellantis/fiat_tr/dpf-monitor`, `ev/ovms-vehicles/vehicle`, `toyota/wp24_deep_hunt/andrewraharjo-CAN-Bus-Hack_Prius_Focus`, `global/volvo-can/doc` [OCR], `gm/wp23_deep_hunt/Forbes-OpenHaldex-C6`, `vag/wp23_deep_hunt/openhaldex-c6`) | 16 | 36.44 | 14 | 2 | 3 | 13 |
| **TOTAL** | **334** | **2,398.98** | **307** | **27** | **139** | **195** |

*Note: "Mapped content" = PDFs with nonempty `manuals` content = 137 direct matches + 2 OCR-schematic PDFs. "No manuals content" = 194 PDFs with no `manuals` row + the 1 Renault Movano PDF whose `manuals` row (id 61164) has empty content = 195. 139 + 195 = 334.*

### 3.1.3 Important un-ingested PDFs (text already extractable, no OCR needed)
- **25 `staged/wp33_remaining_gaps/chinese_togg/files` OEM PDFs (1.16 GB)** — all have text layers; none has a `manuals` row:
  - BYD: `BYD_ATTO3_Diagnostic_Manual_en.pdf` (3,211p, 126 MB), `BYD_ATTO3_ACC_Static_Calibration_V05.pdf`, `BYD_ATTO3_MPC_Static_Calibration_V05.pdf`.
  - Chery/Omoda: `T19C_E4T15C_Service_Manual_2022_ru.pdf` (2,182p, 132 MB), `chery_a21_fora_dtc.pdf`, `chery_tiggo7_electronics_guide.pdf`, `fcar_chery_v10.71_enfunc.pdf`, `fcar_chery_v11.10_enfunc.pdf`, `fcar_mg_v7.20_enfunc.pdf`, `jaecoo_j7_..._2023_ru.pdf` (2,556p, 758 MB).
  - MG: `EH32-X1_EU_Service_Diagnosis_and_Measurement_Manual_20220715.pdf` (1,250p), `EH32_MG4_EV_Description_and_Operation.pdf`, `EH32_MG4_EV_UK_Service_Diagnostic_and_Measurement_Manual_Phenomena_based.pdf`, `MG4_EV_UK_Guided_Fault_Finding_DTC_Support_v1.02.pdf` (727p), `MG4_EV_UK_Guided_Fault_Finding_Live_Data_v1.02.pdf`, `MG4_Programming_and_Configuration.pdf`, `VDS_-_Vehicle_Diagnostic_System_User_Manual.pdf`.
  - Togg: `togg_t10f_kullanici_el_kitabi_2026ekim.pdf`, `togg_t10f_kurtarma_kilavuzu_tr.pdf`, `togg_t10f_owners_manual_en.pdf`, `togg_t10f_rescue_sheet_en.pdf`, `togg_t10x_ariza_ve_cozumleri_v0.20.pdf`, `togg_t10x_kurtarma_kilavuzu_tr.pdf`, `togg_t10x_owners_manual_tr_en.pdf`, `togg_t10x_rescue_sheet_en.pdf`.
- **9 `staged/manuals_pipeline/turkey_public/pdfs` Turkish/English owner manuals** (136 MB; text layer available; separate `turkey_public_manuals.json` manifest exists but PDFs themselves are not in `manuals` rows): `dacia_duster_tr.pdf`, `dacia_sandero_3_tr.pdf`, `fiat_tipo_{en,tr}.pdf`, `hyundai_i20_2024_tr.pdf`, `renault_clio_tr.pdf`, `togg_t10x_{en,tr}.pdf`, `toyota_corolla_tr.pdf`.
- **65 `vag/wp23_deep_hunt/rusefi-vag-oem-docs/OEM-Docs`** (367 MB) — 44 text-layer PDFs + 21 zero-text; OEM wiring/ECU/headlight diagrams; mostly still unindexed.
- **11 `global/talking-with-cars/docs`** (23 MB) — CAN/OBD standards & VW SSP PDFs, text available, not in `manuals`.
- **6 `global/lucasveneno-dtc/data`** DTC PDFs; **5 `staged/wp32_deep_hunt/opel_vw/roffe-gocan/docs`** (J2534/ELM/canUSB guides); **3 `stellantis/fiat_tr/pdfs`**; etc.

**High-value OCR-needed PDFs:** the 25 zero-text PDFs above include VAG ECU connector/wiring diagrams (14GolfTdi, 2004 Cayenne, 2005 Touareg, 2013 Jetta, 2016 Audi R8 511-page, 2017–2020 VW/Audi/Porsche diagrams, 2020–2021 headlight diagrams), MCP2515/LM2596S pinout diagrams, and MKS CANable PCB schematics. Two schematics already OCR'd (`wican` adapter, `volvo` CAN schematic). Low-text visual-only candidates (`1–100` embedded chars): `Toyota_B_Rev_A_Camry.pdf` (41), `Toyota_B_Rev_B_Corolla_proposal.pdf` (48), `BACCABLE_PCBA_3D_VIEWS.pdf` (52), `ram_promaster_vf_power_conn_2015.pdf` (76). The third Toyota harness (`Toyota_B_Harness.pdf`) has 666 chars.

---

## 3.2 Image / schematic / screenshot inventory

**Exact counts from read-only walk (excluding `.git`, `node_modules`, `.venv`, `venv`, `__pycache__`, `target`):**
- **Total images:** **3,985 files**, **536,291,928 bytes** (~536.3 MB / 511.5 MiB)
- **By extension:** `.png` 3,271; `.jpg` 461; `.svg` 128; `.webp` 55; `.gif` 46; `.jpeg` 17; `.bmp` 7.

### 3.2.1 Classification (relative-path heuristic)

| Class | Count | Description |
|---|---:|---|
| `ui_icon` | **575** | App/UI/installer assets: `mipmap`, drawables, launcher icons, IDE palette assets, etc. |
| `schematic_pinout_diagram` | **435** | Wiring, pinout, board/PCB, harness, die/JTAG overlays, schematic/circuit images |
| `screenshot_photo` | **371** | Dashboard/app screenshots, device photos, UI previews |
| `doc_image` | **926** | Images under docs/images/README/help directories |
| `other_asset` | **1,678** | Remaining assets (vendor UI packs, design-time assets, etc.) |

*(The classifier is a transparent path-keyword heuristic: UI/icon path patterns are excluded from the diagnostic counts; some `assets/` folders include both icons and real screenshots, so the raw groups above are useful as inventory buckets rather than proof of OCR value.)*

### 3.2.2 OCR/text-extraction coverage
- **Images with raw OCR/text sidecar (`.txt`/`.ocr.txt`/`.ocr` same-stem):** **0**
- **Images referenced by `manuals` OCR rows:** **0** — the only 2 `ocr_schematic` rows are PDFs:
  - `data/global/meatpi-wican-fw/sch/wican_obd_pro_sch_v151.pdf` → `staged/manuals_pipeline/ocr_schematics/wican_obd_pro_sch_v151.txt`
  - `data/global/volvo-can/doc/schematic.pdf` → `staged/manuals_pipeline/ocr_schematics/volvo_schematic.txt`
- **Therefore every PNG/JPG/WEBP/SVG image with embedded text lacks OCR/text extraction in the corpus.** Priority sets:

**A. Highest-value missing OCR (pinout / wiring / schematic / board diagrams — 435 candidates, 0 OCR):**
- `vag/wp24_deep_hunt/bosch-ecu-pinout/` — **205 images** (ECU pinout, internal CAN, PCB layout per Bosch EDC17 family; e.g. `Bosch EDC 17C06 - DDE 70 (BMW)/530px-BMW_EDC17C06_Intern_CAN.jpg`, `.../800px-Hyundai_EDC_17C08_Pin_Layout.jpg`, `.../ECU ... Layout` images; plus `ecu-pinouts-banner.png`).
- `staged/wp32_deep_hunt/opel_vw/` — 18 schematic/wiring images in this class (123 total images): `opel_vw/jbsanderson92-openECU/images/PBusDiagram.png`, `ng93_bus_architecture.jpg`; `AKJ7-CANExplorer/can_explorer/...` icons are UI.
- `vag/wp23_deep_hunt/rusefi-vag-oem-docs/OEM-Docs/VAG/` — `Bosch_0280750009_pinout.jpg`, `2002_Passat/2002_passat_ecu_wiring.png`, plus images in `OEM-Docs` (many PDF diagrams).
- `staged/wp23_deep_hunt` / `stellantis` board images: `mercedes/7226ctrl/schematics.png`; `vag/mqb-steering-controller/Images/{PCBJumpers,PCBOverview,PCBPinout}.png`; `vag/wp23_deep_hunt/openhaldex-c6/{Images/BoardTop,BoardBottom,BoardOverview,Gen4_Gen5_Y_Branch_Harness,openhaldex-harness-*}.png`; `vag/wp23_deep_hunt/vagbit-mibridge/.../wiring.png`; `vag/wp24_deep_hunt/vag-ecu-re/ecus/esp8/.../b1m_die_overlay*.svg`, `center_die_dotted.jpg`, `left_die_dotted.jpg`; `stellantis/wp23_deep_hunt/gaucho1978__BACCAble` schematics; `bmw/ediabaslib/docs` 22 diagram images; `stellantis/wp23_deep_hunt/morcibacsi-PSAVanCanBridge` 16.
- `staged/wp33_v1_honda_nissan/Honda_Keihin_KLine_Protocol/CIRCUIT UART KLINE.png` — **1** circuit schematic (8 KB).
- `staged/wp33_remaining_gaps/toyota_hkmc/kaikozlov__ghidra_rh850/docs/reference/harnesses/toyota-b/*.svg` — **3** Toyota B harness SVGs. SVG is XML text, so labels may be extractable without image OCR, but no sidecar/extraction exists yet.
- `vag/wp23_deep_hunt/openhaldex-c6` / `vag/wp24_deep_hunt` etc; listed in top-dir table above.

**B. Screenshots / dashboards / UI photos (371 candidates, 0 OCR):**
- `staged/wp32_deep_hunt/opel_vw` 59 screenshots, `global/wp25_deep_hunt/igor-kim0__dash_t7` 43, `vag/wp23_deep_hunt/openhaldex-c6` 26, `stellantis/wp19_deep_hunt/iaw-scan-3` 26, `global/sensei-caruspex/docs` 24, `renault/canze-plus/fastlane` 15, `staged/seedkey_and_routines/mqb_contitool` 14, `ford/asbuilt-explorer/Resources` 13, `ford/wp19_deep_hunt/openRS_` 13, `global/provrb-obdium/examples` 11, `hyundai/jejusoul-hkmc-evs/Kia Niro HEV` 10, `vag/mqb-steering-controller/Images` 9, `mercedes/open-vehicle-diag/app_rust` 9, `ev/evdash/screenshots` 7, `staged/wp33_v1_other_brands/volvo` 4 (3 `VolvoDiagToolkit/docs/images/dashboard*.png` + 5 `volvo-passthru-cem/docs/screenshots/*`), etc. These are useful for UI/protocol verification but lower textual value.

**C. Staged WP33 image counts specifically:**
- `staged/wp33_v1_other_brands`: **82 images** — mostly `subaru/FreeSSM/resources/icons` (49 icon assets), `volvo/volvo-passthru-cem/docs/screenshots` (5), `volvo/VolvoDiagToolkit/docs/images` (3), `mitsubishi/ecu-explorer/apps/vscode/assets` (monorepo screenshots `1.png`, `3.png`, `4.png`, `5.jpg`, `6.png`), `mitsubishi/obd-profile-logger` AppIcon assets, `subaru/FreeSSM/background.png`/`doc/bg.jpg`; **0 OCR sidecars**.
- `staged/wp33_v1_honda_nissan`: **11 images** — 10 Android `mipmap-*` launcher icons + **1 schematic** `Honda_Keihin_KLine_Protocol/CIRCUIT UART KLINE.png`; **0 OCR**.
- `staged/wp33_remaining_gaps`: **47 images** — 3 Toyota harness SVGs (useful), 2 BYD favicon/icon assets, 40+ DDT4All installer/icon assets; **0 OCR**.

**D. UI/icon assets excluded from diagnostic OCR priority:** 575 path-keyword UI/icon assets (plus many in `other_asset`): `global/erdesigns-delphi-obd/assets` IDE palette/design-time assets; `test_tools/j2534_seedkey_win/TOSUN-TSMaster` vendor UI/media; `test_tools/uds_emulators/EcuBus-Pro` images (238 doc_image + 74 other_asset); Android/iOS launcher icons, `.ico`, toolbar/checkbox/menu SVG icons, installer wizard BMPs. These were not counted as OCR candidates.

---

## 3.3 Multilingual Markdown / TXT / HTML / RST document inventory

**Corpus totals (read-only walk, excluding `.git`/`node_modules`/`.venv`/`venv`/`__pycache__`/`target`):**
- **11,019 text documents**, **~499.9 MB**
- Extensions: `.md` **9,273**, `.txt` **1,033**, `.html` **605**, `.rst` **99**, `.htm` **9** (total 11,019; earlier find showed 9,272 md because of exclude pruning; Python `os.walk` count including all = 11,019: md 9,273).

**Language detection methodology:** deterministic script detection for Cyrillic/CJK (RU/UK, JA/KO/ZH) + weighted stopword detection for Latin languages, with explicit path-language tags (`docs/site/content/<lang>`, `docs/wiki/<lang>`, `README.<lang>`) taking priority; 11,019 files scanned. This is a heuristic classifier (mixed/English-dominant docs are counted as `en`/`other`), not a human translation audit.

| Language (target) | Documents | MB | Docs with RE/protocol keywords | Docs with Markdown/HTML tables | Docs with seed-key/security terms |
|---|---:|---:|---:|---:|---:|
| **DE** German | **2,059** | 298.06 | 1,973 | 1,958 | 1,388 |
| **RU** Russian | **247** | 3.14 | 211 | 96 | 188 |
| **PL** Polish | **92** | 2.82 | 43 | 39 | 0 |
| **IT** Italian | **109** | 2.45 | 73 | 66 | 0 |
| **FR** French | **95** | 0.91 | 77 | 58 | 0 |
| **TR** Turkish | **89** | 5.74 | 40 | 44 | 0 |
| **JA** Japanese | **73** | 0.33 | 31 | 39 | 0 |
| **KO** Korean | **71** | 0.23 | 31 | 38 | 0 |
| **ZH** Chinese | **170** | 0.68 | 142 | 68 | 16 |
| *UK Ukrainian (bonus Cyrillic)* | *74* | *0.33* | *56* | *38* | *49* |
| English (`en`) | 5,883 | 88.21 | 3,885 | 2,078 | 428 |
| Other/mixed (undetected `other`) | 1,524 | 93.45 | 792 | 594 | 39 |
| Non-target languages (`pt` 100, `es` 77, `nl` 71, `ar` 71, `cs` 71, `hi` 71, `id` 71, `fi` 1) | 533 | — | — | — | — |

**FR correction:** the 49 files under `staged/manuals_pipeline/diag_reports_146/` are French diagnostic-report text sidecars (French prose; filename/language heuristic classified some into mixed/other buckets, not included in the 95 `fr` above). Treat them as **+49 French docs** for integration (total French-language corpus ~144 docs).

### 3.3.1 High-value multilingual RE / protocol / pinout / seed-key content

**German (DE) — 2,059 docs:**
- `bmw/ediabasx-docs-sgbd/docs/sgbd/*.md` — **1,914** German SGBD job/table reference docs (e.g. `BDC_G05.md` 1.33 MB / 435 table rows, `bdc.md` 511 rows, `BDC_G11.md` 566, `gkehy23.md` 934, `gsb233.md` 474, `fem_20.md` 581; contain UDS job names, DID/ID tables, security access/key jobs — 1,388 with seed/security terms). These are the largest structured German RE text corpus.
- `global/sensei-caruspex/docs` 73 + `changelog` 29; `bmw/bmw-advanced-tools/app` 12; `mercedes/w203-canbus/DAT_TRANSLATOR/DECODED/*GERMAN.txt` 4 CAN descriptor dumps; `vag/wp28_odx_hunt/extratone-obd` 3; `staged/manuals_pipeline/pdfs` 4 (VW SSP PDF text).
- Examples: `mercedes/wp22_deep_hunt/wican-w906/W906.md`, `gm/wp19_deep_hunt/opel-astra-h-odb2-display/README.md`, `stellantis/wp23_deep_hunt/Moormerlander__ESPHome-BLE-OBD/docs/ducato-obd-erkenntnisse.md`.

**Russian (RU) — 247 docs (+74 Ukrainian):**
- `vag/wp18_deep_hunt/kanaduchi-vwcoding` **95** RU coding/protocol docs (MQB/PQ35/MEB/SFD history/support/security; MQB codingLights 24.8 KB with 153 table rows, security.md, SFD.md, etc.).
- `global/sensei-caruspex/docs` 70; `hyundai/wp23_deep_hunt/universal-diagnostic-tool` 11 (`README.md` 56 KB, `docs/ADAPTERS.md` 33.8 KB/268 table rows, `docs/PROTOCOLS.md` 33.6 KB/74 rows); `global/wp25_deep_hunt/igor-kim0__dash_t7` 11; `staged/seedkey_and_routines/mqb_contitool` 11 (`README.md`, `docs/can-read-write.md` 62.5 KB, `engineering-and-swap.md`, `component-protection.md`, `frf`/ODX/SGO/SA2 protection and seed-key docs); `toyota/gon7187-techstream/docs` 10 (`verification.md` 41.8 KB/101 rows); `stellantis/wp23_deep_hunt/highscrren-dotcom__Iveco-Cursor-13-Bosch-EDC7UC31` 9 (`README.md`/`VCM_Iveco_Manual.md` 68 KB/219 rows); `gm/wp19_deep_hunt/OpelDiag` 6 (`CAR-SCANNER-FEATURES.md` 31 KB/145 rows); `renault/pyren` `README_RU.txt`; `vag/vagdroid/README.md`.
- `uk` bonus: `global/sensei-caruspex/docs` 70 + `wp25 Chery-eq1-bms` 3 (Ukrainian Cyrillic; `README.uk.md`).

**Polish (PL) — 92 docs:** `global/sensei-caruspex/docs` 70 localized wiki/site pages (`README.pl.md`, `Glossary.md`, `Faults-and-what-to-do.md`); `stellantis/fiat_tr/forums` 14 (`fkp_osiewanie_proxy_p*.html`, Tipo/Ducato forum threads); `bmw/bmw-advanced-tools/app` 2; `global/lucasveneno-dtc/data` 2; `staged/wp29...mondeo-mk4-tdci-obd/README.md`; `hyundai/.../universal-diagnostic-tool` 1; `test_tools/uds_emulators/EcuBus-Pro` 1; `staged/wp33_remaining_gaps` docs.

**Italian (IT) — 109 docs:** `global/sensei-caruspex/docs` 70; `stellantis/wp22_deep_hunt/ludem-alfa-can` 22 (`README.md`, `docs/funzioni/{telefono,android-auto,multiecuscan,diagnosi,impostazioni,...}.md`, `docs/guida/*`, 13–23 KB each, PID/function tables); `stellantis/wp19_deep_hunt/iaw-scan-3` 7 (`README.it.md`, `docs/coupe/*`, `docs/desktop/guida-utente.md`); `stellantis/fiat_tr/forums` 3 (`clubalfa_obd2_p*.html` — the same Alfa forum used for `clubalfa_obd2_pids_raw.json`); `stellantis/wp24_deep_hunt/drkontos__Dashboard-fap-esp32-FIAT-DIESEL` 2; `vag/wp18_deep_hunt/bosch-mk60ec1-builder/README-ITALIAN.md`; `iaw-scan-3` localization etc.

**French (FR) — 95 docs (+49 diag report sidecars):**
- `renault/renault-5-e-tech-obd/docs/fr` **17** docs — high-value reverse engineering with huge PID tables: `pids/ecu-da-supervisor.md` (160 KB, 327 table rows), `pids/ecu-db-bms.md` (97 KB/278), `pids/ecu-df-inverter.md` (64 KB/669), `04-findings.md` (40 KB/201), `pids/ecu-2d-brake.md` (36 KB/210), `pids/ecu-dd-charger-dcdc.md` (23 KB/139), `05-test-protocol.md`, `02-ecus.md`, etc.
- `global/sensei-caruspex/docs` 70; `staged/manuals_pipeline/diag_reports_146/*.pdf.txt` 49 French diagnostic reports (e.g. Dacia/Peugeot/Renault/Honda report text; one Honda report is mislabeled brand `generic`); `renault/renault-5-e-tech-obd/{README.fr.md,CONTRIBUTING.fr.md,tools/analysis/README.fr.md}`; `staged/wp33_remaining_gaps/renault_dacia` 1; `nissan/wp22...nissan_juke_f15_can_ref.md`.

**Turkish (TR) — 89 docs (+9 Turkey-public PDFs):**
- `global/sensei-caruspex/docs` 70; `staged/manuals_pipeline/turkey_public` 6 (metadata/OCR/text sidecars; 9 PDFs with text); `staged/wp33_v1_other_brands/subaru/FreeSSM` 3 (`doc/help_tr.html`, `resources/changelog_tr.txt`, `SSMFlagbyteDefinitions_tr.cpp`); `vag/wp24_deep_hunt/can-octy-ea288` 2 (`README.md` 7.9 KB, `CHANGELOG.md`); `stellantis/wp23_deep_hunt/alierguney1__fiorino-obd` 2 (`README.md` 10.8 KB, `fiorino/static/index.html`); `stellantis/fiat_tr/ducato-x250-tr/docs/KURULUM_TR.md`, `ducato-2023-tr/docs/KURULUM_TR.md`, `tnsozcan__ducato-2023/250-can-dashboard/docs/KURULUM_TR.md`; `global/sensei-caruspex/README.tr.md` etc.
- `staged/wp33_remaining_gaps/renault_dacia` 2 (Turkish DDT4All/OEM docs).

**Japanese (JA) — 73 docs:** `global/sensei-caruspex/docs` 70 (`site/content/ja/*.md`, `wiki/ja/*.md`: protocol/DoIP/ENET/ELM/J2534/KLL pages + tables); `toyota/wp23_deep_hunt/CAN_DBC_6thGenMazda/README.ja.md`; `global/sensei-caruspex/README.ja.md`; `staged/wp33_remaining_gaps/toyota_hkmc` 1.

**Korean (KO) — 71 docs:** `global/sensei-caruspex/docs` 70 (`site/content/ko/*.md`, `wiki/ko/*.md`) + `README.ko.md`.

**Chinese (ZH) — 170 docs (16 with seed-key/security terms):**
- `test_tools/uds_emulators/EcuBus-Pro` **95** docs (`docs/zh/um/{doip,uds,xcp,hardware,...}.md`, `resources/examples/nxp_bootloader/readme.zh.md`, `uds_0x29/readme.zh.md`, `docs/zh/dev/plugin.md`; includes TLS/DoIP/UDS security/seed-key examples; 16 seed-key/security hits).
- `global/sensei-caruspex/docs` 70 + `README.zh.md`; `honda/wp23_deep_hunt/fl5-can-signals/README.zh-CN.md` (84.7 KB / 307 table rows — CAN signal tables); `ev/byd-dolphin-hacking/docs/nfc-activation-email-zh.md`; `rising/wp23_deep_hunt/byd-obdgauge-pids/README.md`; `test_tools/j2534_seedkey_win/TOSUN-TSMaster/TSMaster_features_cn.md` (19 KB); `staged/wp33_remaining_gaps/chinese_togg` 1.

**Other languages present (not requested but counted):** English 5,883; Spanish 77; Portuguese 100; Dutch 71; Arabic 71; Czech 71; Hindi 71; Indonesian 71; Finnish 1; plus mixed/other 1,524.

---

## 3.4 Encrypted-OEM-format RE script / library inventory

Scanned **18,854 source files** under `data/` (excluding `.git`, `node_modules`, `.venv`, `venv`, `__pycache__`, `target`; counted by extension):
`C# 4,858; Python 4,343; C headers .h 2,395; TypeScript 1,610; Rust 1,099; Kotlin 1,041; C++ .cpp 1,027; C 1,012; Go 702; C++ headers .hpp 258; Shell 230; TSX 222; PowerShell 57`.

**Raw OEM container samples present on disk (all under `data/`):**
`.prg` **3,648 files** (2,294.79 MB); `.cbf` **21** (27.95 MB); `.odx` **7** + `.odx-d` **11** (1.16 MB combined for `.odx-d`; `.odx` 0.04 MB); `.pdx` **8** (0.42 MB); `.sgo` **5** (1.92 MB); `.frf` **2** (0.01 MB); `.vbf` **1**. **No** `.xef`, `.smr-d`, `.exdf`, `.ddb`, `.ccf`, or `.exml` sample files exist locally.

### 3.4.1 Format-by-format parser/decryptor matrix

| Format | Primary parser / decryptor files (language) | Secondary/reference files | Local raw samples | Notes / gaps |
|---|---|---|---:|---|
| **`.exdf`** (Mitsubishi MUT-III SE) | `staged/wp33_v1_other_brands/mitsubishi/MUT-III-SE-Reverse-Engineering/part-1/decrypt_exdf.py` (Python; `decrypt_exdf`, `reverse_bits`, `pretty_print_xml`); `staged/wp33_v1_other_brands/mitsubishi/obd-profile-logger/Research/decrypt_exdf.py` (Python; MUT-III SE .exdf decryptor) | `.../MUT-III-SE.../part-2/exploring-commondb.py` (Python commondb/XML explorer); `.../obd-profile-logger/tools/generate_profile.py` (Python consumes decrypted exdf); `data/mitsubishi/refs/imiev-hacking-tools/MUT3/exploring-commondb.py` (Python) | 0 | 5 source hits; decrypt path is implemented; no local .exdf sample |
| **`.ddb`** (Toyota Techstream) | `data/toyota/gon7187-techstream/scripts/diagnostic_db.py` (Python; `parse_database`, DDB reader), `data/toyota/gon7187-techstream/scripts/toyota.py` (Python; `DDB variable section` decoder), `data/toyota/ddb2cat/ddb2cat.py` (Python; `String table (M_English.ddb)`) | `data/toyota/wp18_deep_hunt/Toyota-DDB-Info/ddb_info/ddb_info.cpp` (C++; DDB header printer); `data/staged/wp33_remaining_gaps/toyota_hkmc/kaikozlov__toyota_diagnostics/internal/catalog/source_coverage_test.go` (Go; test coverage only, no parser); ~40 Python test/script references | 0 | 55 grep hits across 53 files; parser implemented in Python/C++ |
| **`.cbf`** (Mercedes CBF/CFF) | `data/mercedes/wp18_deep_hunt/mercedes-mcp/packages/cbf-core/src/{container.ts,ctf.ts,coding.ts,binary-reader.ts,cff-header.ts,ecu-variant.ts,...}.ts` (TypeScript; `parseCbf`); `data/mercedes/open-vehicle-diag/CBFParser/src/{main.rs,ctf/mod.rs,diag/presentation.rs}` (Rust; CBF parser) | `data/mercedes/caesar-suite/Caesar/{Caesar,Diogenes}/...` (C# WinForms CBF editor/parser); `data/mercedes/wp22_deep_hunt/cff-flash-file-tools/cffflashcontainer.{cpp,h}` (C++ CFF/CBF container); `data/mercedes/open-vehicle-diag/CBFParser/translate_cbf_strings.py` (Python helper); 45 TS files in `mercedes-mcp` package incl tests/config | 21 | Multiple full parsers across TS/Rust/C#/C++; no plain "mercedes" hardcoded in CBFParser (generic CBF format) |
| **`.smr-d`** | **None found** (0 parsers in 18,854 source files) | Only incidental string `"SMR Durumu"` in `data/stellantis/fiat_tr/suzuki-passthru-pro/suzuki_live.generated.h` (Turkish SMR display label, not the Mercedes `.smr-d` format) | 0 | **Cannot parse locally** with current corpus; needs external parser or local sample |
| **`.prg`** (BMW EDIABAS SGBD) | `data/bmw/wp18_deep_hunt/klartext/crates/sgbd/src/{lib.rs,prg.rs}` (Rust; EDIABAS SGBD `.prg/.grp` container), `.../klartext/crates/best/src/{engine.rs,exec.rs}` (Rust execution); `.../klartext/crates/semantic/src/{catalog.rs,identity.rs,snapshot.rs,...}` (Rust); `data/bmw/wp18_deep_hunt/nbtevo-diag/nbtevo_diag/sgbd.py` (Python; `sgbd` UDS-22 catalog reader); `data/bmw/ediabaslib/EdiabasLib/EdiabasLib/EdiabasNet.cs` (C# EDIABAS interpreter) | `staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/reference/engine/Core/SgbdFile.cs` (C#), `.../EdiabasService.cs`; `.../reference/harness/census/OpcodeCensus.cs`; `tools/sgbd-sweep.ts`, `server/src/*.ts` (TS wrappers/sweepers); `data/bmw/wp18_deep_hunt/klartext/**` tests | 3,648 | 97 files; core decoders in Rust/C#/Python; 3,648 real `.prg` files are local (2.29 GB) |
| **`.odx` / `.odx-d` / `.pdx`** | `data/vag/wp22_deep_hunt/odxtools/odxtools/{loadfile.py,database.py,writepdxfile.py,diaglayers/*.py,compumethods/*.py,...}` (Python; full odxtools stack, 68 files); `data/vag/wp22_deep_hunt/odx-converter/converter/src/main/kotlin/{Converter.kt,ODXCollection.kt,ChunkBuilder.kt,...}.kt` (Kotlin/JVM ODX→MDD converter) | `data/vag/wp28_odx_hunt/mcd-diag-rs-full/crates/...` (Rust); `data/vag/vw-flash/extractodx.py` (Python; decrypt/decompress Simos ODX flash blocks); `data/vag/vw-flash/lib/{constants.py,extract_flash.py}`; `data/vag/wp24_deep_hunt/vag-ecu-re/core/odx/{frf_parse.py,odx_extract.py}` & `al551_codec.py` (Python); `data/staged/wp32_deep_hunt/opel_vw/AKJ7-CANExplorer/can_explorer/core/diagnostics/odx.py` (Python); `data/test_tools/uds_emulators/EcuBus-Pro/resources/odx/odxparse.py` + `src/main/ipc/odx.ts`; `staged/seedkey_and_routines/mqb_contitool/src/contitool/core/{frf.py,crypto.py}` | 7 `.odx` + 11 `.odx-d` + 8 `.pdx` | 203 source hits; full Python/Kotlin/Rust parsers; ODX-F/FRF extraction chain also present |
| **`.frf`** (VAG flash container) | `data/vag/vw-flash/frf/decryptfrf.py` (Python; recursive XOR → ZIP of SGO/ODX); `data/vag/vw-flash/lib/extract_flash.py`, `VW_Flash.py`, `extract_software_info.py` (Python); `data/vag/wp24_deep_hunt/tcu-frf-sgo-unpacker/{sgo_frf.py,frf_family.py,sgo_restore.py,sgo_fast.c}` (Python/C); `data/vag/wp24_deep_hunt/vag-ecu-re/core/odx/frf_parse.py`, `odx_extract.py` (Python); `staged/seedkey_and_routines/mqb_contitool/src/contitool/core/{frf.py,frf_key.py}` (Python; XOR keystream) | `data/vag/wp19_deep_hunt/vag-frf-extractor/Form1.cs` (C# GUI); `data/vag/wp28_odx_hunt/mcd-diag-rs-full/crates/mcd-diag-gui/src/tabs/flash.rs` (Rust GUI); `data/vag/wp24_deep_hunt/vag-ecu-re/ecus/epb/extract.sh` | 2 | 33 hits; 2 raw `.frf` local |
| **`.sgo`** (VAG flashware) | `data/vag/wp19_deep_hunt/unpacksgo/sgounpack.py` (Python); `data/vag/wp24_deep_hunt/tcu-frf-sgo-unpacker/{sgo_unpack.py,sgo_fast.py,sgo_fast.c,sgo_frf.py,sgo_image.py,sgo_tables.py,sgo_legacy.py,sgo_index.py,sgo_restore.py,sgo_hex.py}` (Python/C); `data/vag/wp24_deep_hunt/vag-ecu-re/ecus/dynsteer/extract_sgo.py`, `data/vag/wp24_deep_hunt/vag-ecu-re/ecus/gateway/tools/sgo_gw_decode.py` (Python) | `.../ecus/esp8/.../bench/{sa2_unlock.py,fbl_sa2.py,emu_unlock.py,fbl_probe.py}` (SA2 extraction from SGO blobs); `data/vag/vw-flash/frf/decryptfrf.py` (comment/container); `data/vag/wp28_odx_hunt/mcd-diag-rs-full/crates/.../flash.rs` | 5 | 29 hits; 5 raw `.sgo` local |
| **`.vbf`** (Ford/Volvo/JLR firmware) | `data/staged/wp29_asian_ford_years/vbf-parser-1.4.0/vbf_parser/__init__.py` (Python); `data/staged/wp32_deep_hunt/ford/vbflasher/ford/{vbf.py,vbf_parser.py,vbfextract.py,vbfmake.py,vbflasher.py}` (Python) | `data/staged/wp32_deep_hunt/ford/Open-Source-OBDII-Scan-Tool/src/ObdLink.Core/Flash/{FlashImage.cs,FlashEngine.cs,FlashPlan.cs,FlashSet.cs}` (C#; VbfReader/VbfWriter); `staged/wp28_write_routines/ford/ford_uds_studio/ecu_database.py` (VBF-specific profile); Toyota `gon7187` scripts reference `.vbf` metadata names only | 1 | 55 hits; parsers in Python/C#; 1 raw `.vbf` sample |
| **`.xef`** (Hyundai/Kia GDS encrypted) | **No `.xef` decryptor/parser found in local source files** | `data/hyundai/gds4all/gds4all.py`, `scan_dtcs.py`, `selection.py` only load **pre-decrypted XML** from `data/hyundai/gds4all/decrypted_xef/`; `data/hyundai/gds4all` has 5,000+ decrypted XML files (not the encrypted container) | 0 | 0 real `.xef` parser; `.xef` patterns in naive regex were false positives (e.g. `\xef` UTF-8 BOM bytes); needs external extractor/tool |
| **`.ccf`** (JLR/Ford/Volvo CCF) | `data/staged/wp33_v1_other_brands/jlr/ccf_parser/{ccfparser.py,modules/ccfdataload.py,ccfdatatext.py,cdconv.py,vinload.py,cansearch.py}` (Python; `ccf_to_bytes`, CCF CAN 401/402/400/404/405 decode, VIN extraction, XML `CCF_DATA`) | `data/gm/wp23_deep_hunt/Forbes-OpenHaldex-C6/src/CAN/Standalone/LandRover.cpp`, `data/vag/wp23_deep_hunt/openhaldex-c6/src/CAN/...` — CAN frame consumers for Land Rover CCF (0x400/0x405), **not** file parsers; `test_tools/can-utils/{asc2log.c,log2asc.c}` variable `ccf` is unrelated CAN frame pointer | 0 | 17 hits; parser requires external `CCF_DATA` SDD XML + CCF hex/dump |
| **`.exml`** (JLR SDD EXML) | `data/staged/wp33_v1_other_brands/jlr/sdd_exml/sdd_exml.py` (Python; 3DES ECB encrypt/decrypt EXML/XML, key `YmZwZlQrQ3V4dVltNTArWE9s`) | `data/staged/wp33_v1_other_brands/jlr/smartgauges_exml/exml/main.cpp` (C++; 3DES file encrypt/decrypt using same magic key; `Bin/x86/exml.exe` + `hack.dll` binary reference only); `ccf_parser/modules/ccfdatatext.py` only a comment mentioning decrypted exml | 0 | 2+1 source hits; codec implemented in Python and C++ |
| **`.rwd`** (Honda RWD bonus) | `data/staged/wp33_v1_honda_nissan/HondaReflashTool/{Class_RWD.cs,GForm_Main.cs}` (C#; `ConvertBIN2RWD_EncryptedFirmware`, `DecryptRWD`, `LoadRWD`, `GetBootloaderSum`, checksums); `UnlockECU` `HondaAlgo1.cs` documents key block in `.rwd.gz` | `data/bmw/wp18_deep_hunt/nbtevo-diag/...` mentions RWD/AWD mode unrelated | 0 | 6 matches; C# RWD codec implemented |

**Summary of encrypted-format coverage:** `.exdf`, `.ddb`, `.cbf`, `.prg`, `.odx/.pdx`, `.frf`, `.sgo`, `.vbf`, `.ccf`, `.exml` all have at least one local parser/decryptor; **`.smr-d` and `.xef` have no local parser/decryptor** in the scanned source corpus (only pre-decrypted `hyundai/gds4all/decrypted_xef/` XML exists). Raw sample coverage is strong for `.prg` (3,648) and `.cbf` (21) but sparse for `.odx/.odx-d/.pdx` (18 + 8), `.sgo` (5), `.frf` (2), `.vbf` (1); `.exdf/.ddb/.ccf/.exml` have scripts but no local raw samples.

---

# 4. PRIORITIZED REMEDIATION CHECKLIST (AUDIT FINDINGS ONLY — NOT EXECUTED)

**P0 — Brand-label fixes (must fix before relying on brand filters / counts):**
1. `UnlockECU`: replace hardcoded `mercedes`/`generic` in `mb_bmw_tr_wp19b.py` / `build_unified_sqlite.py` with provider/brand mapping; add regression queries for exactly `1,977 + 1,943 + 1,930` rows and 9 explicit algorithm rows.
2. `PSA-RE`: fix `_brand_text` token order (`psa` vs Fiat/Peugeot/Citroen/DS; `ford` vs Mazda) and `_ingest_psa_re_security_refs` per-file platform brand; fix `NEA2020.full` mapping. Regression: `19,289 + 139 + 82 + 35`.
3. `OBDb topology`: derive brand from `.../obdb/<Model>` (or JSON `make`), fix 284 rows; fix caruspex `_brand_text(path.stem)` token list for 119 ecus + 116 topology rows; fix generic CSV duplicate topology brands (10 + 1). Fix `wp25_topology_chery` GM/PSA Opel shared rows if strict provenance required.
4. Multi-brand auto loaders: add `holden` to `BRAND_TOKENS`; match `mg4/mg5/mazda3` model tokens; make HKMC JSON use the dedicated hyundai loader or derive brand from vehicle; remove/repair duplicate auto rows for MG/Mazda3/HKMC. Regression: 364 + 51 + 35 + 1,037 + 35.
5. OVMS `_ingest_json_generic`: use `vehicle_bmwi3` (grandparent) for brand → 27,442 `generic` rows become `bmw`.
6. eobd1260: derive brand from profile `name` + vehicles + typo normalization → 130+ rows; fix multi-brand shared profiles deliberately.
7. Fiat-TR: stop forcing `fiat` on Alfa Giulia/Stelvio (`fiat_fca_29bit_uds_pids.json`, `clubalfa_obd2_pids_raw.json`) and Marelli multi-make catalog; decide `alfaromeo`/`fiat`/`generic` per row.
8. Canonicalize Delph short slugs (`mitsu→mitsubishi`, `stla→stellantis`, `volvotr→volvotrucks`, `ddc→detroit`, `rnlt→renault`) and fix 23 composite `service-routines.json` brand strings. Fix 36 sensei malformed generic DTC rows.
9. Manuals: tag MRFIX/CarScanner multi-brand posts per-row or `generic` (27 non-VAG titles); fix Honda diag report/Volvo OCR/4 wiki docs; consider brand tags for rusEFI make-specific pages.

**P1 — Staged WP33 extraction targets (read-only inventory completed; integration next):**
- Highest-value structured payloads: `outlander-2016-4n14.json` (75 blocks/273 params), `VolvoDiagToolkit` 14 YAML (435 params/154 DTCs/99 config options/34 identity fields/23 modules), `FreeSSM` 4 SSM1 XML (340 `<MB>`/250 SW/385 DC/67 CODE — fix `&F` entity first), `agronick_mazda_pids.csv` (51 rows), `HondaReflashTool` (4,749 ECU keys + 958 bootloader sums + 1,445 OBD2 codes; split on first comma), `honda-hds-help/Help.html` (20,315 mnemonics), `ecu-explorer` TS tables (25+33+39+33+32), `VehicleDiagnostic` 30 params.
- Reference-only / no structured data (do not force ingest): `MUT-III-SE-RevEng`, `Lancer-Scan`, `LibSSM2`, `volvo_vida_db`, `volvo-passthru-cem`, `sdd_engineer_code`, `ccf_parser`, `sdd_exml`, `smartgauges_exml`, `Nissan-Leaf-Bruteforce-Upgrade`, `Suzuki-SDL-Viewer`, `suzui-rs`, `mazda-dpf-logger` (code constants only).

**P2 — Corpus extraction / OCR / multilingual / RE work:**
1. OCR the **25 zero-text PDFs** (prioritize VAG ECU/wiring/headlight diagrams, VAG 2016 Audi R8, MKS CANable PCB, MCP2515/LM2596S pinouts); 2 schematics already OCR'd. Also consider OCR for 435 pinout/diagram + 371 screenshot images — **0 image files have OCR text** today.
2. Extract 25 Chinese/Togg OEM PDFs (1.16 GB) and 9 Turkey-public PDFs (136 MB) into `manuals` (both have text layers; no OCR needed), and index 65 rusEFI + 11 talking-with-cars PDFs as available.
3. Fix `manuals` empty-content row for Renault Movano PDF (id 61164) and 38 `vw_ssp` catalog placeholders consistent with local availability.
4. Add `.xef` and `.smr-d` extractors/parsers or document them as blocked external-tool gaps; keep the existing `.prg/.cbf/.odx/.pdx/.frf/.sgo/.vbf/.ccf/.exml/.exdf/.ddb` parser matrix as reference for integration.
5. Index multilingual RE docs by language: DE SGBD docs 1,914; RU/UK kanaduchi/mqb_contitool/UDT/Iveco; FR Renault 5 E-Tech 17 docs + 49 diagnostic reports; IT ludem-alfa/iaw-scan; TR WP33/FreeSSM/turkey docs; JA/KO/ZH sensei/Renault/EcuBus-Pro/FL5 etc. All are currently **not** language-tagged in SQLite (`manuals` has no language column).

---

## Appendix A — Key evidence commands / verification notes

- SQLite opened read-only with `sqlite3 "file:/home/kemal/Desktop/openlaunch-tr/data/openlaunch_unified.sqlite?mode=ro"` and Python `sqlite3.connect(..., uri=True)`.
- Snapshot row totals at final verification: `seedkey_refs=6,690`, `dtcs=447,043`, `dids_pids=791,701`, `routines=170,221`, `proxi_coding=104,094`, `ecus=83,343`, `ecu_topology=4,633`, `manuals=61,252`.
- Manifest verification: `wp33_v1_honda_nissan/manifest.json` 91/91 files matched size + SHA-256 (9,898,060 bytes); `wp33_v1_other_brands/manifest.json` 17/17 item paths present.
- Staged file inventory excludes `.git`, `node_modules`, `.venv`, `venv`, `__pycache__`, `target`; manifests and non-data files counted separately where noted.
- PDF scan: 334 files, 2,398,981,697 bytes, 40,796 pages; PyMuPDF text extraction 0 errors; 303 >100 chars, 4 low-text, 27 zero-text; 84 sidecars.
- Image scan: 3,985 files, 536,291,928 bytes; 0 same-stem OCR sidecars.
- Language scan: 11,019 docs (`.md` 9,273, `.txt` 1,033, `.html` 605, `.rst` 99, `.htm` 9), ~499.9 MB; heuristic classifier with script detection + weighted stopwords + path-language tags.
- Source-format scan: 18,854 source files across listed extensions; format hits and parser paths tabulated in §3.4.1.
- Raw format scan: `.prg` 3,648 (2,294.79 MB); `.cbf` 21 (27.95 MB); `.odx` 7 (0.04 MB) + `.odx-d` 11 (1.16 MB); `.pdx` 8 (0.42 MB); `.sgo` 5 (1.92 MB); `.frf` 2 (0.01 MB); `.vbf` 1; zero `.exdf`, `.ddb`, `.xef`, `.smr-d`, `.exml`, `.ccf`.
