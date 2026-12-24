# Nissan / Infiniti / Datsun Derin Arama + Entegrasyon + Gap Raporu (WP4 Marka #10)

**Tarih:** 2026-12-24 · **Worktree:** `/home/kemal/Desktop/wt-nissan` (`feat/nissan`) ·
**Kod:** `crates/openlaunch-core/src/oem_nissan.rs` (placeholder → tam modül + 8 test) ·
**Lokal veri:** `data/nissan/` (gitignored, **200 dosya / 3.377.172 B ≈ 3,22 MiB**; 30 MB bütçesinin ve
12 MB tercih hedefinin çok altında).

Hiçbir paylaşılan dosya değiştirilmedi (`lib.rs`, `oem.rs`, `oem_*.rs`, `ddt4all_ecu.rs`, `dbc.rs`, `lbl.rs`,
`main.rs`, `PLAN.md`, `README*`, `VEHICLE_COVERAGE.md`, `.github/*`). `git add/commit/branch/push/merge`
çalıştırılmadı, repo klonlanmadı, 100 MB üzeri indirme yapılmadı. `data/ddt4all/.oem-index.cache.json`
yalnız okundu (`cache_hit=true`, `cache_written=false`). En büyük tek dosya **231.231 B**
(`data/nissan/obdb/INFINITI/signalsets/v3/default.json`); 2 MB sınırını aşan dosya yoktur (atlanan 0).

---

## 1. Hedef vs mevcut

### 1.1 Başlangıç durumu (ölçülü)

| Alan | Başlangıç durumu |
| :--- | :--- |
| Nissan/Infiniti/Datsun ddt4all projeleri | `projects.json` 185 anahtar (`All` + 184 proje = 179 gerçek araç + 5 eğitim/test): **20 proje `OemGroup::Nissan`** + **2 Renault grubu ortak proje** başlığında Nissan geçen (`[U60] - Renault Alaskan Nissan`, `[X1322] - Renault Compact EV for Nissan`) = **22 ilgili proje kodu** |
| Bağlantı (manifest/ECU JSON) | 20/20 Nissan grubu proje bağlı (1.986 atama → **1.208 tekil** ECU JSON dosyası); U60 2 dosya, X1322 33 dosya (toplam 22/22 kodun bağlı dosyası var); `manifest_entries=5673`, `ecus=5673`, `manifest_present=true` |
| Proje başına bağlı dosya | `ALMERA` 16, `J32V` 20, `L21B` 25, `LZ2A` 8, `MARCH` 2, `P13C` 6, `P32` 152, `P33A` 158, `P33B` 191, `P42Q` 101, `P42R` 103, `PRIMERA` 8, `PY1B` 76, `PZ1A` 418, `PZ1C` 4, `X02E` 209, `X13A` 166, `X21B` 184, `X60A` 40, `XNN` 99; `U60` 2, `X1322` 33 |
| CAN / DoIP slotları | 20 Nissan grubu proje: çoğu 140–143 `snat`; `PZ1A` 136 CAN + **4 DoIP**; `P13C` 141, `P32` 141; `X1322` 138 CAN + **5 DoIP**; U60 143 CAN; kalan tüm projelerde DoIP 0 |
| Eksik model ECU JSON / ODX / PDX | Qashqai J10/J11/J12, X-Trail T31/T32/T33, Pulsar/Tiida, Pathfinder/Terrano, GT-R, 370Z, Murano, Patrol, Kicks, Ariya, Townstar, Sakura, Teana, Infiniti Q30/Q50/QX30/QX50/QX60/QX55/QX80, Datsun on-DO/GO/mi-DO için **0** (27 model) |
| Automotive-9 | `data/automotive9/Nissan.json` **3.409 kod** mevcut; `brand_manufacturers("nissan"\|"infiniti"\|"datsun") → ["Nissan"]`; `data/automotive9/` 10 marka toplam 31.268 normalize kod |
| OBDex genel DTC | Marka bağımsız genel OBDex külliyatı (9.533 kayıt, `data/obdex/*.yaml`); Nissan OEM sözlüğü değildir |
| Rehberli fonksiyon / actuation | 21 guided + 10 actuation jenerik simülatör yolu (paylaşılan `functions.rs`/`actuation.rs`); Nissan'a özel çıkarım yok, ddt4all rutinleri `--ecu-file` simülatöründe çalışır |
| Seed-key | `seedkey.rs` içinde 16 algoritma (`sim, esp9212, esp-level1, array-reverse, rbtm, hu45, xor, vgs, daimler-standard, honda, hyundai-simk, marquardt, powertrain-bosch-conti-1, powertrain, psa, vw-sa2`); **Nissan/Infiniti/Consult algoritması yok** |
| Statik marka paketi / VIN | `brands.rs` içinde `nissan`/`infiniti`/`datsun` statik paketi yok; `vin.rs` içinde Nissan/Infiniti WMI eşlemesi yok |
| Harici kaynak külliyatı | Başlangıçta `data/nissan/` yoktu (0 dosya); paylaşılan `data/obdb/nissan-leaf.json` (76.999 B, WP2) vardı, dokunulmadı |

**Kritik keşif (ana ajan düzeltmesi):** `projects.json` içinde `nissan` geçen anahtar sayısı 20 değil **22**'dir;
`U60` ve `X1322` projelerinin başlığı "Renault ... Nissan" olduğu için `OemGroup::Renault` sınıflanırlar.
Talimat gereği ikisi de `NISSAN_MODELS` içinde kendi grounded Tier B girdileriyle **tam birer kez** sahiplenildi
(`nissan-renault-alaskan`, `nissan-renault-compact-ev-x1322`). `oem_renault.rs` de aynı kodları kendi
kataloğunda taşımaktadır; modül içi tekillik `NISSAN_MODELS` kapsamındadır ve `model_coverage` /
`verify_model` `catalog.project_by_code` ile grup bağımsız çalışır.

### 1.2 Bu iş paketiyle gelenler

- `crates/openlaunch-core/src/oem_nissan.rs`:
  - `NissanTier { A, B }` + `as_str()` (`"A"`/`"B"`).
  - `NissanModel { id, brand, model, years, platform, project_codes, tier }`; `NISSAN_MODELS`:
    **47 model = 15 Tier A + 32 Tier B** (`nissan` 37 [15 A + 22 B], `infiniti` 7 [7 B], `datsun` 3 [3 B]).
    Tüm **22 gerçek ddt4all kodu tam olarak birer kez**; kod sahibi 20 model; kodsuz 27 model dürüstçe boş
    `project_codes` ile gap olarak bırakıldı. Katalogda hiçbir CAN ID/DID/DTC/rutin gömülü değildir.
  - `tier_a_models`, `tier_b_models`, `models_by_brand`, `model_by_id`, `model_for_query` (id veya ddt4all
    kodu, case-insensitive/trim).
  - `NissanCoverage { model_id, brand, model, years, platform, tier, project_codes, linked_projects,
    linked_files, can_slots, doip_slots, missing_codes }` + `to_json()` (`missing_codes` yalnız boş değilse).
  - `SimCheck { file, ecu_name, request_name, did, routine_id, items, response_len }` + `to_json()`
    (`did`/`routine_id` `"0x2001"`/`"0x0201"` hex string ya da `null`).
  - `ModelVerification { model_id, brand, model, tier, linked_files, probes, live, routine, error, ok }`
    + `to_json()`; `verify_model(catalog, model, max_probe_files)`; `verify_tier_a(catalog, max_probe_files)`.
  - `NissanSources { root, dbc_files, dbc_messages, dbc_signals, caruspex_files, obdb_repos, obdb_commands,
    obdb_signals, dtc_files, other_files }` + `to_json()`; `scan_nissan_dir(dir)`.
  - `nissan_report_json(catalog, max_probe_files, sources)` deterministik rapor.
  - `nissan_dtc_lookup(auto9, code)` — `nissan`/`infiniti`/`datsun` → `Nissan` süzgeci, dedupe.
- **Motor güvenlik önlemi (`request_fields_sim_safe` / `live_request_sim_safe` / `routine_request_sim_safe`):**
  Paylaşılan `ddt4all_ecu.rs::synth_field`, 8 bayttan uzun ve `bytesascii` olmayan received alanlarda `u64`
  shift overflow (panic) üretir. Ayrıca simulator `0x22`/`0x31` yanıtını **DID/routine ID'ye göre ilk istekten**
  çözer; aynı routine ID'yi paylaşan sonraki bir `_Status` varyantı güvenli görünse bile ilk istek unsafe
  alan taşıyabilir. Bu yüzden hem seçilen isteğin hem de simulatorün çözeceği ilk isteğin received alanları
  kontrol edilir; güvenli değilse istek atlanır (çökme yok, sahte yanıt yok). Gerçek veride bu koruma
  `ClimBoxGen3-v4.2_20151119T142126.json` içindeki `SupportCheckHighByte` routine'ini (32 bayt
  `SupportCheckResponse`) atladı; Micra doğrulaması aynı ailenin güvenli `v5.2` dosyasındaki
  `RoutineControl.HVACLINActuatorsCheck` (`0x0C06`) ile tamamlandı (aşağıda §4.1, §6.1).
- Seçmeli indirilen kaynaklar (ledger §2): opendbc 4 DBC + LICENSE, Caruspex 4 CSV + LICENSE, OBDb 45 repo
  (175 dosya), 4 sağlayıcıdan 7 DTC JSON + 4 LICENSE, Shindan topluluk Consult-II referansı 4 dosya.

### 1.3 `NISSAN_MODELS` kataloğu (47 model ailesi = 15 Tier A + 32 Tier B)

Yıllar PLAN §10.3 pencere/başlıklarına göre geniş tutuldu; platform adları açıklayıcıdır. Belirsiz proje
kodlarının yılları `"Bilinmiyor"` bırakıldı, model adı proje başlığından aynen alındı (uydurma yok).

| # | id | Marka | Model | Yıllar | Platform | ddt4all kodları | Tier |
| ---: | :--- | :--- | :--- | :--- | :--- | :--- | :---: |
| 1 | `nissan-qashqai-j10` | nissan | Qashqai (J10) | 2007-2013 | J10 | — | A |
| 2 | `nissan-qashqai-j11` | nissan | Qashqai (J11) | 2013-2021 | J11 | — | A |
| 3 | `nissan-qashqai-j12` | nissan | Qashqai (J12) | 2021-2025 | J12 | — | A |
| 4 | `nissan-juke-f15-f16` | nissan | Juke (F15/F16) | 2010-2025 | F15 / F16 | `X13A` | A |
| 5 | `nissan-x-trail-t31` | nissan | X-Trail (T31) | 2007-2013 | T31 | — | A |
| 6 | `nissan-x-trail-t32` | nissan | X-Trail (T32) | 2013-2022 | T32 | — | A |
| 7 | `nissan-x-trail-t33` | nissan | X-Trail (T33) | 2022-2025 | T33 | — | A |
| 8 | `nissan-micra-k12-k14` | nissan | Micra / March (K12/K13/K14) | 2003-2023 | K12 / K13 / K14 | `MARCH`, `X02E` | A |
| 9 | `nissan-note` | nissan | Note (E11/E12) | 2006-2021 | E11 / E12 | `L21B`, `X21B` | A |
| 10 | `nissan-leaf-ze0-ze1` | nissan | Leaf (ZE0/ZE1) | 2010-2024 | ZE0 / ZE1 | `PZ1A` | A |
| 11 | `nissan-navara-d40-d23` | nissan | Navara / NP300 (D40/D23) | 2005-2023 | D40 / D23 | `X60A` | A |
| 12 | `nissan-almera` | nissan | Almera | 2000-2018 | N16 / N17 / G11 | `ALMERA` | A |
| 13 | `nissan-primera` | nissan | Primera | 1996-2008 | P11 / P12 | `PRIMERA` | A |
| 14 | `nissan-pulsar-tiida` | nissan | Pulsar / Tiida | 2004-2018 | C11 / C13 | — | A |
| 15 | `nissan-pathfinder-terrano` | nissan | Pathfinder / Terrano | 2005-2022 | R51 / R52 / D10 | — | A |
| 16 | `nissan-ddt4all-j32v` | nissan | Nissan J32V | Bilinmiyor | J32V | `J32V` | B |
| 17 | `nissan-new-ev-sweet400` | nissan | Nissan New EV (SWEET400) | Bilinmiyor | SWEET400 | `LZ2A` | B |
| 18 | `nissan-captur-ii-p13c` | nissan | Nissan Captur II | Bilinmiyor | P13C | `P13C` | B |
| 19 | `nissan-ddt4all-p32` | nissan | Nissan P32 | Bilinmiyor | P32 | `P32` | B |
| 20 | `nissan-ddt4all-p33a` | nissan | Nissan P33A | Bilinmiyor | P33A | `P33A` | B |
| 21 | `nissan-ddt4all-p33b` | nissan | Nissan P33B | Bilinmiyor | P33B | `P33B` | B |
| 22 | `nissan-ddt4all-p42q` | nissan | Nissan P42Q | Bilinmiyor | P42Q | `P42Q` | B |
| 23 | `nissan-ddt4all-p42r` | nissan | Nissan P42R | Bilinmiyor | P42R | `P42R` | B |
| 24 | `nissan-ddt4all-py1b` | nissan | Nissan PY1B | Bilinmiyor | PY1B | `PY1B` | B |
| 25 | `nissan-ddt4all-pz1c` | nissan | Nissan PZ1C | Bilinmiyor | PZ1C | `PZ1C` | B |
| 26 | `nissan-renault-alaskan` | nissan | Renault Alaskan (Nissan) | Bilinmiyor | U60 | `U60` | B |
| 27 | `nissan-renault-compact-ev-x1322` | nissan | Renault Compact EV for Nissan | Bilinmiyor | X1322 | `X1322` | B |
| 28 | `nissan-pb1d` | nissan | Nissan PB1D | Bilinmiyor | XNN | `XNN` | B |
| 29 | `nissan-gt-r` | nissan | GT-R (R35) | 2007-2025 | R35 | — | B |
| 30 | `nissan-370z` | nissan | 370Z | 2009-2020 | Z34 | — | B |
| 31 | `nissan-murano` | nissan | Murano | 2008-2024 | Z51 / Z52 | — | B |
| 32 | `nissan-patrol` | nissan | Patrol | 2010-2025 | Y62 | — | B |
| 33 | `nissan-kicks` | nissan | Kicks | 2016-2025 | P15 / D15 | — | B |
| 34 | `nissan-ariya` | nissan | Ariya | 2022-2025 | CMF-EV | — | B |
| 35 | `nissan-townstar` | nissan | Townstar | 2022-2025 | XFK | — | B |
| 36 | `nissan-sakura` | nissan | Sakura | 2022-2025 | Kei EV | — | B |
| 37 | `nissan-teana` | nissan | Teana | 2008-2018 | J32 / L33 | — | B |
| 38 | `infiniti-q30` | infiniti | Q30 | 2015-2019 | Q30 | — | B |
| 39 | `infiniti-q50` | infiniti | Q50 | 2013-2024 | V37 | — | B |
| 40 | `infiniti-qx30` | infiniti | QX30 | 2016-2019 | QX30 | — | B |
| 41 | `infiniti-qx50` | infiniti | QX50 | 2013-2025 | J50 / J55 | — | B |
| 42 | `infiniti-qx60` | infiniti | QX60 | 2013-2025 | L50 | — | B |
| 43 | `infiniti-qx55` | infiniti | QX55 | 2022-2025 | J55 | — | B |
| 44 | `infiniti-qx80` | infiniti | QX80 | 2022-2025 | Z62 | — | B |
| 45 | `datsun-on-do` | datsun | on-DO | 2014-2020 | on-DO | — | B |
| 46 | `datsun-go` | datsun | GO | 2014-2020 | GO | — | B |
| 47 | `datsun-mi-do` | datsun | mi-DO | 2014-2020 | mi-DO | — | B |

Marka dağılımı: `nissan` **37** (15 A + 22 B), `infiniti` **7** (7 B), `datsun` **3** (3 B).
Tier A 15 model PLAN §10.3 hedef listesini (Qashqai J10/J11/J12, Juke F15/F16, X-Trail T31/T32/T33,
Micra K12–K14, Note, Leaf ZE0/ZE1, Navara D40/D23, Almera, Primera, Pulsar/Tiida, Pathfinder/Terrano)
kapsar; Infiniti ve Datsun Türkiye pazarında niş/küçük hacimli olduğundan Tier B'de tutuldu (7+3 B).
Kod sahibi 20 model: Tier A 7 (`juke`, `micra`, `note`, `leaf`, `navara`, `almera`, `primera`) +
Tier B 13 (`j32v`, `new-ev-sweet400`, `captur-ii-p13c`, `p32`, `p33a`, `p33b`, `p42q`, `p42r`, `py1b`,
`pz1c`, `renault-alaskan`, `renault-compact-ev-x1322`, `pb1d`).

---

## 2. Kaynak tablosu (URL / commit / lisans / boyut / lokal yol / gerçek sayılar)

Tüm indirmeler seçmeli ve **commit-pinli** `raw.githubusercontent.com` URL'leriyle yapıldı; repo klonlanmadı,
100 MB üzeri indirme yok, 2 MB üzeri dosya yok. Lisans dosyaları her kaynağın altına kopyalandı.
`data/nissan/` toplamı: **200 dosya / 3.377.172 B (≈3,22 MiB)**.

### 2.0 Özet ledger

| Kaynak / URL | Commit | Lisans | Boyut / dosya | Lokal yol | Gerçek sayı / tarama katkısı |
| :--- | :--- | :--- | ---: | :--- | :--- |
| [`commaai/opendbc`](https://github.com/commaai/opendbc) | `dfc2b59919384371df3ae7fcd931f86515ea9c77` | MIT | 14.737 B / 5 | `data/nissan/opendbc/` | 4 DBC → **45 mesaj / 210 sinyal**; `dbc_files=4` |
| [`SenseiIssei/Caruspex`](https://github.com/SenseiIssei/Caruspex) | `2f28b1a41973f5711304e7f7663133d4e21007d7` | MIT | 12.159 B / 5 | `data/nissan/caruspex/` | 4 CSV + LICENSE; `caruspex_files=5` |
| [`OBDb`](https://github.com/OBDb) (45 repo) | her repo `main` (§2.3) | CC-BY-SA-4.0 | 3.040.860 B / 175 | `data/nissan/obdb/<Repo>/` | 45 `default.json` → **4.896 komut / 7.571 sinyal**; 4 boş repo; `obdb_repos=45` |
| [`kierandrewett/obd`](https://github.com/kierandrewett/obd) | `687ad3ce83259e92373c12cc2b4c72ac44ea2fa1` | MIT | 4.579 B / 2 | `data/nissan/dtc/kierandrewett/` | `nissan.json` **85 DTC** |
| [`parhipov/OBDScanner`](https://github.com/parhipov/OBDScanner) | `af1ca44704281e1ff3e2ed84cb55bd92dd9bb996` | MIT | 122.256 B / 4 | `data/nissan/dtc/parhipov/` | `cars/nissan.json` 8 komut/16 model; `obdb/nissan.json` 59 komut; `dtc/nissan.json` **142 DTC** |
| [`Libre-Diagnosctic/libre-automotive-diagnostic`](https://github.com/Libre-Diagnosctic/libre-automotive-diagnostic) | `9c391ea5abf308b0691b60d647d1f30c02835235` | AGPL-3.0 | 36.163 B / 2 | `data/nissan/dtc/libre-diagnostic/` | `nissan.json` **32 DTC** |
| [`dalathegreat/Battery-Emulator`](https://github.com/dalathegreat/Battery-Emulator) | `fa587267c16976ebf477fdbf35f504a378abf7c2` | GPL-3.0 | 74.451 B / 3 | `data/nissan/dtc/battery-emulator/` | `nissan_ariya.json` **191** + `nissan_leaf_dtc.json` **204** DTC |
| [`ivan-zhuravlev/Shindan`](https://github.com/ivan-zhuravlev/Shindan) | `4591a37630d237a3918a2543827005c481fcda94` | MIT | 71.967 B / 4 | `data/nissan/community/shindan/` | Consult-II 2002–2008 referansı (Rust PID/Consult kaynağı + README); veri parse edilmez → `other_files` |
| **Toplam** | | | **3.377.172 B / 200** | `data/nissan/` | `dbc_files=4`, `caruspex_files=5`, `obdb_repos=45`, `dtc_files=7`, `other_files=139` |

İncelenip **indirilmeyen** adaylar: `HaulLogic/obd2-core` (main `8470fdc625f94b503b8db6d989bd89df8ca91c49`;
`LICENSE-APACHE`/`LICENSE-MIT`; ağaçta Nissan/Infiniti/Datsun dosyası yok → 0 dosya), `matiasmenares/Nissboard`
(master `a4ac4e9662f2769d988b919ea6db257a5c64d842`; lisans yok; `Database.db` 106 KB → lisanssız, alınmadı),
`kream0/qdiag` (main; lisans yok), `milos-silni/qashqai-obd` (main; lisans yok), `rossi9380/qashqai-obd-gauge`
(main; `NOASSERTION`), `openvehicles/Open-Vehicle-Monitoring-System-3` ve `open-ariya` (Caruspex PID başlık
yorumlarında kaynak olarak geçiyor; büyük repo → ikinci tur notu).

### 2.1 `commaai/opendbc` — MIT · `dfc2b59919384371df3ae7fcd931f86515ea9c77`

Ağaç taramasında `opendbc/dbc/` altında yalnız `nissan_xterra_2011.dbc`, `opendbc/dbc/generator/nissan/`
altında `_nissan_common.dbc`, `nissan_leaf_2018.dbc`, `nissan_x_trail_2017.dbc` bulundu; Python araç kodu
(`opendbc/car/nissan/*`) veri olmadığı için alınmadı. Lokal: `data/nissan/opendbc/`.

| Upstream path | Final URL | Lisans | Boyut (B) | Parse (mesaj / sinyal) |
| :--- | :--- | :--- | ---: | ---: |
| `opendbc/dbc/generator/nissan/_nissan_common.dbc` | https://raw.githubusercontent.com/commaai/opendbc/dfc2b59919384371df3ae7fcd931f86515ea9c77/opendbc/dbc/generator/nissan/_nissan_common.dbc | MIT | 6.519 | ortak sinyal/mesaj bloğu |
| `opendbc/dbc/generator/nissan/nissan_leaf_2018.dbc` | https://raw.githubusercontent.com/commaai/opendbc/dfc2b59919384371df3ae7fcd931f86515ea9c77/opendbc/dbc/generator/nissan/nissan_leaf_2018.dbc | MIT | 2.263 | Leaf 2018 sinyalleri |
| `opendbc/dbc/generator/nissan/nissan_x_trail_2017.dbc` | https://raw.githubusercontent.com/commaai/opendbc/dfc2b59919384371df3ae7fcd931f86515ea9c77/opendbc/dbc/generator/nissan/nissan_x_trail_2017.dbc | MIT | 2.620 | X-Trail 2017 sinyalleri |
| `opendbc/dbc/nissan_xterra_2011.dbc` | https://raw.githubusercontent.com/commaai/opendbc/dfc2b59919384371df3ae7fcd931f86515ea9c77/opendbc/dbc/nissan_xterra_2011.dbc | MIT | 2.276 | Xterra 2011 sinyalleri |
| `LICENSE` | https://raw.githubusercontent.com/commaai/opendbc/dfc2b59919384371df3ae7fcd931f86515ea9c77/LICENSE | MIT | 1.059 | — |
| **Toplam** | | | **14.737** | **4 DBC → 45 mesaj / 210 sinyal** (`DbcDatabase::parse`) |

### 2.2 `SenseiIssei/Caruspex` — MIT · `2f28b1a41973f5711304e7f7663133d4e21007d7`

Ağaç taraması `data/ecus/nissan.csv`, `data/pids/nissan-leaf-ze0-aze0.csv`, `data/opendbc/opendbc-nissan*.csv`
eşleşmelerini buldu; `data/dtc/` altında yalnız `uncertain.md` var (CSV yok). `data/shapes/world_nissan.csv`
(144.005 B) ve `data/vehicles/world_nissan.csv` (86.385 B) istenen `ecus/pids/dtc` kapsamı dışında olduğu için
indirilmedi (not). Not: `nissan-leaf-ze0-aze0.csv` başlığı OBDb sinyal tanımlarından uyarlandığını ve
**CC BY-SA 4.0** altında lisanslandığını, OVMS parçalarının MIT olduğunu belirtir; `LICENSE` MIT (SenseiIssei).

| Upstream path | Final URL | Lisans | Boyut (B) | İçerik / satır |
| :--- | :--- | :--- | ---: | :--- |
| `data/ecus/nissan.csv` | https://raw.githubusercontent.com/SenseiIssei/Caruspex/2f28b1a41973f5711304e7f7663133d4e21007d7/data/ecus/nissan.csv | MIT | 5.168 | Nissan/Infiniti CAN ECU adres listesi (2007+) |
| `data/pids/nissan-leaf-ze0-aze0.csv` | https://raw.githubusercontent.com/SenseiIssei/Caruspex/2f28b1a41973f5711304e7f7663133d4e21007d7/data/pids/nissan-leaf-ze0-aze0.csv | MIT + CC-BY-SA-4.0 (türev notu) | 3.246 | Leaf ZE0/AZE0 (2011–2017) LBC 79B→7BB PID/alan tanımı |
| `data/opendbc/opendbc-nissan-leaf.csv` | https://raw.githubusercontent.com/SenseiIssei/Caruspex/2f28b1a41973f5711304e7f7663133d4e21007d7/data/opendbc/opendbc-nissan-leaf.csv | MIT | 1.290 | Leaf opendbc referans adres/sinyal notu |
| `data/opendbc/opendbc-nissan.csv` | https://raw.githubusercontent.com/SenseiIssei/Caruspex/2f28b1a41973f5711304e7f7663133d4e21007d7/data/opendbc/opendbc-nissan.csv | MIT | 1.387 | Nissan opendbc referans adres/sinyal notu |
| `LICENSE` | https://raw.githubusercontent.com/SenseiIssei/Caruspex/2f28b1a41973f5711304e7f7663133d4e21007d7/LICENSE | MIT | 1.068 | — |
| **Toplam** | | | **12.159** | **4 CSV + LICENSE → `caruspex_files=5`** |

### 2.3 OBDb organizasyonu — CC-BY-SA-4.0 · 45 repo · 175 dosya / 3.040.860 B

`orgs/OBDb/repos?per_page=100&page=1..10` (954 repo) tarandı; Nissan/Infiniti/Datsun eşleşen **45 repo**
indirildi. Her repoda `signalsets/v3/default.json`, `README.md`, `LICENSE` (20.145 B CC-BY-SA 4.0) ve varsa
`generations.yaml` alındı. Ham URL biçimi her satır için:
`https://raw.githubusercontent.com/OBDb/<Repo>/<Commit>/<dosya>` (`<dosya>` ∈ `signalsets/v3/default.json`,
`generations.yaml`, `README.md`, `LICENSE`). 45 repodan 4'ü **boş signalset** (`{"notice":…,"commands":[]}`,
381 B): `INFINITI-G35`, `INFINITI-Q45`, `INFINITI-Q70`, `Nissan-NP300`; 41 repo **4.896 komut / 7.571 sinyal**.
Toplam `default.json` 1.923.939 B, `generations.yaml` 127.148 B (40 dosya; 5 repoda yok), README 83.248 B,
LICENSE 906.525 B. En büyük dosya 231.231 B (`INFINITI/default.json`); 2 MB sınırı aşılmadı. Lokal kök:
`data/nissan/obdb/<Repo>/`.

| Repo (upstream: `https://github.com/OBDb/<Repo>`) | Commit (`main`) | `default.json` B | `generations.yaml` B | `README.md` B | `LICENSE` B | Toplam B |
| :--- | :--- | ---: | ---: | ---: | ---: | ---: |
| [`Datsun`](https://github.com/OBDb/Datsun) | `705ead110feba7e5a825d19b1e9db90cda607628` | 228.760 | — | 4.391 | 20.145 | 253.296 |
| [`INFINITI`](https://github.com/OBDb/INFINITI) | `33efa9f11ceac2632f2cef0f6c86d86c15b2f555` | 231.231 | — | 4.172 | 20.145 | 255.548 |
| [`INFINITI-G35`](https://github.com/OBDb/INFINITI-G35) | `20fc0551e95bcf7ea66883cb93b94f1dbdb24370` | 381 | 3.011 | 1.832 | 20.145 | 25.369 |
| [`INFINITI-G37`](https://github.com/OBDb/INFINITI-G37) | `8a466e370e10163a49498939beaad898fb348c39` | 15.119 | 2.745 | 14 | 20.145 | 38.023 |
| [`INFINITI-G-Sedan`](https://github.com/OBDb/INFINITI-G-Sedan) | `faeadd56ae8e16b1a13c999fcd80367438ebd018` | 14.824 | 4.740 | 999 | 20.145 | 40.708 |
| [`INFINITI-Q45`](https://github.com/OBDb/INFINITI-Q45) | `1df8851f84830a12613d789c6789bd9303423260` | 381 | 3.883 | 1.832 | 20.145 | 26.241 |
| [`INFINITI-Q50`](https://github.com/OBDb/INFINITI-Q50) | `041f6b1e414bf89399ddcb78438fc06d6f8d93b5` | 30.782 | 1.994 | 1.832 | 20.145 | 54.753 |
| [`INFINITI-Q60`](https://github.com/OBDb/INFINITI-Q60) | `b3e7791a935039ceef79081107b50a28b92805bd` | 21.523 | 419 | 1.832 | 20.145 | 43.919 |
| [`INFINITI-Q70`](https://github.com/OBDb/INFINITI-Q70) | `d097bd358908a7fcf9048808bf66b43e87b83aac` | 381 | 2.797 | 1.832 | 20.145 | 25.155 |
| [`INFINITI-QX50`](https://github.com/OBDb/INFINITI-QX50) | `150a385bef04403295240b7d2a3359a24ec8aead` | 41.486 | 595 | 1.835 | 20.145 | 64.061 |
| [`INFINITI-QX55`](https://github.com/OBDb/INFINITI-QX55) | `e6a91c628b1b492302ceccc7073c1a1df4b0aee5` | 10.522 | 1.767 | 1.835 | 20.145 | 34.269 |
| [`INFINITI-QX60`](https://github.com/OBDb/INFINITI-QX60) | `6f2ab37de2719225a351ee3bea0c4ec93a1647e8` | 21.717 | 534 | 1.835 | 20.145 | 44.231 |
| [`INFINITI-QX70`](https://github.com/OBDb/INFINITI-QX70) | `5b23ad8b5ffd95d9cc230c92d8e9a559d33a4d6b` | 31.250 | 2.987 | 1.835 | 20.145 | 56.217 |
| [`INFINITI-QX80`](https://github.com/OBDb/INFINITI-QX80) | `6230edd322acedc40c67e412acde55c9b8c630ed` | 29.734 | 574 | 1.295 | 20.145 | 51.748 |
| [`Nissan`](https://github.com/OBDb/Nissan) | `60023a5be15aa6771c3693734e79bdd1ce50d546` | 228.760 | — | 4.175 | 20.145 | 253.080 |
| [`Nissan-350Z`](https://github.com/OBDb/Nissan-350Z) | `5011e97139d5d74d773eeb897c41c50549c482a3` | 8.992 | 212 | 1.829 | 20.145 | 31.178 |
| [`Nissan-370Z`](https://github.com/OBDb/Nissan-370Z) | `05282005f1c929b7358e7af5de87f8fd5fec82a6` | 18.303 | 257 | 1.829 | 20.145 | 40.534 |
| [`Nissan-Altima`](https://github.com/OBDb/Nissan-Altima) | `6883f2ca00bedf9f83dc9241975a6508acaf6d15` | 12.160 | 7.860 | 1.835 | 20.145 | 42.000 |
| [`Nissan-ARIYA`](https://github.com/OBDb/Nissan-ARIYA) | `b1b532a4b0a8589d16369718afb683072d4a4b10` | 86.337 | 2.570 | 1.832 | 20.145 | 110.884 |
| [`Nissan-Armada`](https://github.com/OBDb/Nissan-Armada) | `f745a495382a78f0e27c6026cd20c1c430153a7c` | 36.293 | 2.026 | 1.835 | 20.145 | 60.299 |
| [`Nissan-Frontier`](https://github.com/OBDb/Nissan-Frontier) | `89de58c9bfa14494925db9fd1f0c0fb97611a1c2` | 29.356 | 7.793 | 1.841 | 20.145 | 59.135 |
| [`NissanInfiniti`](https://github.com/OBDb/NissanInfiniti) | `9fb54b4d3b20e0b9b1f5fbc7098a9fcbf4f6252c` | 16.830 | — | 1.022 | 20.145 | 37.997 |
| [`Nissan-Juke`](https://github.com/OBDb/Nissan-Juke) | `4ec4ccab8515a094eedb58ec40345b1b746d7049` | 75.418 | 3.428 | 1.829 | 20.145 | 100.820 |
| [`Nissan-Kicks`](https://github.com/OBDb/Nissan-Kicks) | `c73df88540c488888f8717660f7ddfdfdbc0f978` | 53.582 | 4.606 | 1.832 | 20.145 | 80.165 |
| [`Nissan-Leaf`](https://github.com/OBDb/Nissan-Leaf) | `b977d8e21dc33c448c93be751ab9a7ae7b6c6c9b` | 76.999 | 5.167 | 1.829 | 20.145 | 104.140 |
| [`Nissan-Maxima`](https://github.com/OBDb/Nissan-Maxima) | `42a7499b5a4ef2c5890c22d4d8042d89539dcdb6` | 50.490 | 6.047 | 1.835 | 20.145 | 78.517 |
| [`Nissan-Micra`](https://github.com/OBDb/Nissan-Micra) | `22754ddd39239e07cd7ef3765c4832631f0f2751` | 12.611 | 665 | 1.832 | 20.145 | 35.253 |
| [`Nissan-Murano`](https://github.com/OBDb/Nissan-Murano) | `84db37bf02b33f21945299a061d46d505692b969` | 51.711 | 5.468 | 1.835 | 20.145 | 79.159 |
| [`Nissan-Navara`](https://github.com/OBDb/Nissan-Navara) | `64122cf53c11a76f67bad59fc8debf531e3bfb91` | 5.367 | 3.848 | 1.838 | 20.145 | 31.198 |
| [`Nissan-NP300`](https://github.com/OBDb/Nissan-NP300) | `06b3f966268e67d813db39a95a760b9bad167ee8` | 381 | — | 993 | 20.145 | 21.519 |
| [`Nissan-NV200`](https://github.com/OBDb/Nissan-NV200) | `a1e940a29dc5a95d533878a712414af1c5da2759` | 11.439 | 421 | 1.832 | 20.145 | 33.837 |
| [`Nissan-NV-Passenger`](https://github.com/OBDb/Nissan-NV-Passenger) | `9cd79113bf3f89d0868cb5bb28ffb2514e1d1cb1` | 6.926 | 260 | 1.853 | 20.145 | 29.184 |
| [`Nissan-Pathfinder`](https://github.com/OBDb/Nissan-Pathfinder) | `dd20fc510013a464608091b9ed73af33a1e765ea` | 40.912 | 6.401 | 993 | 20.145 | 68.451 |
| [`Nissan-Patrol`](https://github.com/OBDb/Nissan-Patrol) | `e275c90eb2fae65ee6579f56f73150f82212b143` | 12.686 | 2.825 | 1.835 | 20.145 | 37.491 |
| [`Nissan-Pulsar`](https://github.com/OBDb/Nissan-Pulsar) | `375ebca34bfa89ceeb15fb9858143d9bf5caf0e0` | 4.542 | 5.380 | 1.835 | 20.145 | 31.902 |
| [`Nissan-Qashqai`](https://github.com/OBDb/Nissan-Qashqai) | `a18660c02689485962144620cd91f6990056a38b` | 101.637 | 5.173 | 1.838 | 20.145 | 128.793 |
| [`Nissan-Rogue`](https://github.com/OBDb/Nissan-Rogue) | `5db426f3c72c3b013751be0532127c1e5a26540f` | 61.436 | 4.862 | 1.832 | 20.145 | 88.275 |
| [`Nissan-Rogue-Sport`](https://github.com/OBDb/Nissan-Rogue-Sport) | `68b3b5a3aa1e58a942d20ad4840922556910b03a` | 31.307 | 2.482 | 1.850 | 20.145 | 55.784 |
| [`Nissan-Sentra`](https://github.com/OBDb/Nissan-Sentra) | `e3c95ca6806c3b032c72a2f64a3b1e35f68cf9b2` | 7.832 | 8.338 | 1.835 | 20.145 | 38.150 |
| [`Nissan-Titan`](https://github.com/OBDb/Nissan-Titan) | `c24ed694ed1f17e3650f98d0a0b34253434b4434` | 33.042 | 1.042 | 1.832 | 20.145 | 56.061 |
| [`Nissan-Titan-XD`](https://github.com/OBDb/Nissan-Titan-XD) | `191c05ee211d05c56eedfe0f27b563395de8c7a3` | 9.306 | 264 | 1.841 | 20.145 | 31.556 |
| [`Nissan-Versa`](https://github.com/OBDb/Nissan-Versa) | `c9b2fc1314110dca5fe9dcab740c0e2e98453a04` | 53.488 | 4.409 | 1.832 | 20.145 | 79.874 |
| [`Nissan-Xterra`](https://github.com/OBDb/Nissan-Xterra) | `2f2fda1f55b898fbe2fdfc22de21746f491ec102` | 27.483 | 3.283 | 1.835 | 20.145 | 52.746 |
| [`Nissan-X-Trail`](https://github.com/OBDb/Nissan-X-Trail) | `1bbd5c7599f1eb525967ad2ce943efca4b19a842` | 58.726 | 5.767 | 993 | 20.145 | 85.631 |
| [`Nissan-Z`](https://github.com/OBDb/Nissan-Z) | `b31cf5d06ef3fa8fe184509a0eb0b98df563e622` | 21.496 | 248 | 1.820 | 20.145 | 43.709 |
| **Toplam (45 repo)** | | **1.923.939** | **127.148** | **83.248** | **906.525** | **3.040.860** |

### 2.4 DTC JSON sağlayıcıları (4 repo · 7 JSON + 4 LICENSE = 11 dosya / 237.449 B)

| Sağlayıcı / repo | Commit | Lisans | Final URL | Lokal dosya (B) | İçerik / sayı |
| :--- | :--- | :--- | :--- | :--- | :--- |
| [`kierandrewett/obd`](https://github.com/kierandrewett/obd) | `687ad3ce83259e92373c12cc2b4c72ac44ea2fa1` | MIT | https://raw.githubusercontent.com/kierandrewett/obd/687ad3ce83259e92373c12cc2b4c72ac44ea2fa1/dtc_codes/nissan.json · https://raw.githubusercontent.com/kierandrewett/obd/687ad3ce83259e92373c12cc2b4c72ac44ea2fa1/LICENSE | `dtc/kierandrewett/nissan.json` (3.508); `dtc/kierandrewett/LICENSE` (1.071) | Düz `{kod: açıklama}` sözlüğü **85 DTC** (P1335, P1032, P1211, …) |
| [`parhipov/OBDScanner`](https://github.com/parhipov/OBDScanner) | `af1ca44704281e1ff3e2ed84cb55bd92dd9bb996` | MIT | https://raw.githubusercontent.com/parhipov/OBDScanner/af1ca44704281e1ff3e2ed84cb55bd92dd9bb996/core/data/cars/nissan.json · https://raw.githubusercontent.com/parhipov/OBDScanner/af1ca44704281e1ff3e2ed84cb55bd92dd9bb996/core/data/cars/obdb/nissan.json · https://raw.githubusercontent.com/parhipov/OBDScanner/af1ca44704281e1ff3e2ed84cb55bd92dd9bb996/core/data/dtc/nissan.json · https://raw.githubusercontent.com/parhipov/OBDScanner/af1ca44704281e1ff3e2ed84cb55bd92dd9bb996/LICENSE | `dtc/parhipov/cars/nissan.json` (36.288); `dtc/parhipov/obdb/nissan.json` (65.191); `dtc/parhipov/dtc/nissan.json` (19.706); `dtc/parhipov/LICENSE` (1.071) | `cars/` 16 model / 8 komut; `obdb/` 59 komut; `dtc/` **142 DTC** kodu (`set=nissan`) |
| [`Libre-Diagnosctic/libre-automotive-diagnostic`](https://github.com/Libre-Diagnosctic/libre-automotive-diagnostic) | `9c391ea5abf308b0691b60d647d1f30c02835235` | AGPL-3.0 | https://raw.githubusercontent.com/Libre-Diagnosctic/libre-automotive-diagnostic/9c391ea5abf308b0691b60d647d1f30c02835235/assets/manufacturer_specific_dtc/nissan.json · https://raw.githubusercontent.com/Libre-Diagnosctic/libre-automotive-diagnostic/9c391ea5abf308b0691b60d647d1f30c02835235/LICENSE | `dtc/libre-diagnostic/nissan.json` (1.640); `dtc/libre-diagnostic/LICENSE` (34.523) | `{"dtcs": {...}}` **32 DTC** (P1105, P1126, P1130, P1148, P1211, …) |
| [`dalathegreat/Battery-Emulator`](https://github.com/dalathegreat/Battery-Emulator) | `fa587267c16976ebf477fdbf35f504a378abf7c2` | GPL-3.0 | https://raw.githubusercontent.com/dalathegreat/Battery-Emulator/fa587267c16976ebf477fdbf35f504a378abf7c2/web_data/dtc/nissan_ariya.json · https://raw.githubusercontent.com/dalathegreat/Battery-Emulator/fa587267c16976ebf477fdbf35f504a378abf7c2/web_data/dtc/nissan_leaf_dtc.json · https://raw.githubusercontent.com/dalathegreat/Battery-Emulator/fa587267c16976ebf477fdbf35f504a378abf7c2/LICENSE | `dtc/battery-emulator/nissan_ariya.json` (19.861); `dtc/battery-emulator/nissan_leaf_dtc.json` (19.441); `dtc/battery-emulator/LICENSE` (35.149) | JSON listeler: Ariya **191** DTC, Leaf **204** DTC (`{dtc, s_dsc, l_dsc}`) |
| **Toplam** | | | | **237.449 B / 11 dosya** | **7 JSON → `dtc_files=7`**; 4 LICENSE `other_files` |

Not: `dalathegreat/Battery-Emulator` içindeki `Software/src/battery/NISSAN-LEAF-BATTERY.cpp` (96.764 B) ve
`.h` (34.058 B) ile `test/battery/NissanLeafTest.cpp` (115.518 B) batarya CAN/SOH referansı olarak ikinci tur
adayıdır; bu turda DTC JSON'ları yeterli olduğu için indirilmedi. `HaulLogic/obd2-core` ağacında Nissan dosyası
yoktur (0 dosya). Kaynak dosyaların tamamı yalnız lokal envanterdir; `oem_nissan.rs` içine gömülmemiştir.

### 2.5 Topluluk referansı `ivan-zhuravlev/Shindan` — MIT · `4591a37630d237a3918a2543827005c481fcda94`

Nissan/Infiniti 2002–2008 K-line/Consult-II teşhis aracı (MIT). Yalnız küçük referans dosyaları alındı;
çalıştırılabilir bağımlılık değildir, `oem_nissan.rs` içine veri gömülmedi. Lokal: `data/nissan/community/shindan/`.

| Upstream path | Final URL | Lisans | Boyut (B) | İçerik |
| :--- | :--- | :--- | ---: | :--- |
| `LICENSE` | https://raw.githubusercontent.com/ivan-zhuravlev/Shindan/4591a37630d237a3918a2543827005c481fcda94/LICENSE | MIT | 1.071 | — |
| `README.en.md` | https://raw.githubusercontent.com/ivan-zhuravlev/Shindan/4591a37630d237a3918a2543827005c481fcda94/README.en.md | MIT | 8.694 | Consult-II kapsam/araç notları |
| `crates/obd/src/pids.rs` | https://raw.githubusercontent.com/ivan-zhuravlev/Shindan/4591a37630d237a3918a2543827005c481fcda94/crates/obd/src/pids.rs | MIT | 15.309 | Consult-II PID tanımları (referans) |
| `crates/obd/src/consult.rs` | https://raw.githubusercontent.com/ivan-zhuravlev/Shindan/4591a37630d237a3918a2543827005c481fcda94/crates/obd/src/consult.rs | MIT | 46.893 | Consult-II çerçeve/okuma kodu (referans) |
| **Toplam** | | | **71.967** | `other_files` |

### 2.6 `scan_nissan_dir("../../data/nissan")` gerçek çıktısı

```json
{"root":"../../data/nissan","dbc_files":4,"dbc_messages":45,"dbc_signals":210,"caruspex_files":5,"obdb_repos":45,"obdb_commands":4896,"obdb_signals":7571,"dtc_files":7,"other_files":139}
```

Kırılım (200 dosya):
- `dbc_files=4`, `dbc_messages=45`, `dbc_signals=210`: `opendbc/` altındaki 4 DBC (ortak + Leaf + X-Trail + Xterra).
- `caruspex_files=5`: `caruspex/LICENSE` + `data/ecus/nissan.csv` + `data/pids/nissan-leaf-ze0-aze0.csv` +
  `data/opendbc/opendbc-nissan{,-leaf}.csv`.
- `obdb_repos=45`: 45 `default.json`; 4 boş; toplam 4.896 komut / 7.571 sinyal.
- `dtc_files=7`: `battery-emulator/{nissan_ariya,nissan_leaf_dtc}.json`, `kierandrewett/nissan.json`,
  `libre-diagnostic/nissan.json`, `parhipov/{cars/nissan,dtc/nissan,obdb/nissan}.json`.
- `other_files=139`: OBDb README 45 + LICENSE 45 + `generations.yaml` 40 (=130); opendbc LICENSE 1;
  DTC LICENSE 4; Shindan 4 → 130+1+4+4 = **139**. Toplam 4+5+45+7+139 = **200**.

### 2.7 İkinci tur arama notları

- `gh api search/repositories?q=nissan+leaf+pid`, `q=leaf+spy+csv`, `q=nissan+qashqai+obd`,
  `q=nissan+consult+ii+codes` tarandı; ayrıca `OBDb` org 954 repo tarandı (45 eşleşme indirildi).
- `matiasmenares/Nissboard` (master `a4ac4e9662f2769d988b919ea6db257a5c64d842`, lisans yok, `Database.db`
  106.496 B + Python dashboard) — lisans yok; indirilmedi, ikinci tur adayı.
- `kream0/qdiag` (lisans yok, Qashqai+2 2.0 dCi M9R Android), `milos-silni/qashqai-obd` (lisans yok),
  `rossi9380/qashqai-obd-gauge` (`NOASSERTION`, ESP32 Qashqai J11 gauge) — lisans belirsizliği nedeniyle
  indirilmedi; PID/DBC içerikleri ikinci turda lisans netleşirse alınabilir.
- `ivan-zhuravlev/Shindan` (MIT) → §2.5'teki 4 dosya alındı (Consult-II 2002–2008).
- `matiasmenares/Nissboard` dışındaki LeafSpy benzeri kapalı uygulamalar ve `openvehicles/OVMS` /
  `natwilson/open-ariya` (Caruspex PID başlıklarında atıf) büyük repolar olduğu için yalnız not edildi;
  OBDb `Nissan-Leaf` (76.999 B default.json) ve Caruspex Leaf CSV'si mevcut Leaf verisini kapsıyor.
- `dalathegreat/Battery-Emulator` batarya kaynak dosyaları (Leaf/Ariya batarya CAN/SOH) ikinci tur adayı.
- Upstream `cedricp/ddt4all` listesinde ek Nissan/Infiniti/Datsun projesi yok; lokal `projects.json` 185
  anahtarın tamamı tarandı, 22 ilgili kodun tamamı katalogda. kapalı Consult-III+ ikilileri kullanılmadı.

---

## 3. Entegrasyon: `oem_nissan.rs` API

### 3.1 Katalog ve sorgulama

- `NissanTier::{A, B}` + `as_str()` (`"A"`/`"B"`).
- `NissanModel { id, brand, model, years, platform, project_codes, tier }`; `NISSAN_MODELS` (47).
- `tier_a_models() -> Vec<&'static NissanModel>` (15), `tier_b_models()` (32),
  `models_by_brand(brand)` (`nissan` 37, `infiniti` 7, `datsun` 3; case-insensitive),
  `model_by_id(id)`, `model_for_query(q)` (id veya ddt4all kodu; `X13A`→Juke, `MARCH`/`X02E`→Micra,
  `L21B`/`X21B`→Note, `PZ1A`→Leaf, `X60A`→Navara, `ALMERA`→Almera, `PRIMERA`→Primera, `XNN`→PB1D,
  `U60`→Renault Alaskan, `X1322`→Renault Compact EV; case-insensitive/trim).

### 3.2 Coverage ve simülatör doğrulama

- `NissanCoverage { model_id, brand, model, years, platform, tier, project_codes, linked_projects,
  linked_files, can_slots, doip_slots, missing_codes }` + `to_json()`: `missing_codes` yalnız boş değilse
  yazılır; `linked_files` modelin tüm proje kodlarına bağlı **tekil** dosyaların katalog (`catalog.ecus`)
  sırasındaki sayısı; `linked_projects` dosyası olan proje kodu sayısı; `can_slots`/`doip_slots`
  `project.can`/`project.doip` toplamı.
- `model_coverage(&OemCatalog, &NissanModel) -> NissanCoverage`.
- `SimCheck { file, ecu_name, request_name, did, routine_id, items, response_len }` + `to_json()`:
  `did`/`routine_id` `"0x2001"` / `"0x0201"` hex string veya `null`.
- `ModelVerification { model_id, brand, model, tier, linked_files, probes, live, routine, error, ok }` +
  `to_json()`.
- `verify_model(catalog, model, max_probe_files)`:
  - Proje kodları katalog sırasıyla tekil bağlı dosyalara açılır; `max_probe_files.max(1)` dosya problanır.
  - `EcuDatabase::parse_json`: `first_live_request()` → `ImportedTransport` + `UdsClient(Simulation)` +
    `run_service_request(Template)` (`request_id = db.meta.send_id.unwrap_or(0x7E0)`); yanıt `0x62` ile
    başlar ve `items` boş değilse live kabul edilir.
  - Routine: `db.service_requests()` içinde önce `routine_id.is_some()` olan güvenli istek, yoksa ilk güvenli
    istek; `ServiceAction::Start`; yanıt `0x71` ile başlarsa routine kabul edilir.
  - İkisi de bulununca erken durur; eksikse kısa hata: `"no linked ECU files for model"` veya
    `"no live 0x22 or routine 0x31 response verified in N probed file(s) of M linked"` (tek eksikte
    `"no routine 0x31 …"` / `"no live 0x22 …"`). `ok = live.is_some() && routine.is_some() && error.is_none()`.
  - `request_fields_sim_safe` + `live_request_sim_safe` + `routine_request_sim_safe`: 8 bayttan uzun
    non-ASCII received alanlı istekler ve simulatorün DID/routine ID ile çözeceği ilk istek unsafe ise
    istek atlanır (panik yok, sahte yanıt yok; §6.1).
- `verify_tier_a(catalog, max_probe_files)`: 15 Tier A modeli Tier A sırasıyla doğrular.

### 3.3 Harici kaynak tarayıcı ve rapor

- `NissanSources { root, dbc_files, dbc_messages, dbc_signals, caruspex_files, obdb_repos, obdb_commands,
  obdb_signals, dtc_files, other_files }` + `to_json()`.
- `scan_nissan_dir(dir)`: Mercedes/Ford/GM ile aynı kurallar — `*.dbc` → `DbcDatabase::parse` (bozuk dosya
  dosya sayılır, mesaj/sinyal eklemez); `caruspex` dizin bileşeni altındaki diğer dosyalar →
  `caruspex_files`; `obdb` altındaki `default.json` → `obdb_repos` + `ObdbFile::parse` komut/sinyal;
  `dtc` altındaki `*.json` → `dtc_files`; kalanlar → `other_files`. Symlink'li dosyalar izlenir, symlink'li
  dizinler izlenmez. Eksik, okunamayan veya dosya olan `dir` → `Error::Io`.
- `nissan_report_json(catalog, max_probe_files, sources: Option<&NissanSources>) -> Json`:
  `{ "models_total", "tier_a_total", "tier_b_total", "linked_models", "verified_models",
  "brands": [{"brand","models","tier_a","tier_b","linked","verified"}...], "models": [coverage + "verification"], "sources": optional }`.
  Marka sırası: `nissan`, `infiniti`, `datsun`.
- `nissan_dtc_lookup(auto9, code)`: `["nissan", "infiniti", "datsun"]` → `brand_manufacturers` →
  `lookup_named`; `(manufacturer, description)` çifti dedupe. Bugün üçü de `Nissan` sözlüğüne gider.

### 3.4 Ana ajan CLI entegrasyonu (`oem-nissan`)

Önerilen akış (`main.rs` sizin tarafınızda; biz değiştirmedik):
```text
oem-nissan <oem_dir> [all|model_id|code] [nissan_dir]
dtc <code> [auto9_dir]   (mevcut CLI DTC komutu; Auto9Db::from_dir + nissan_dtc_lookup)
```
- `OemCatalog::load(oem_dir, cache)`; `query == "all"` → `nissan_report_json(&catalog, 48, sources.as_ref())`;
  aksi halde `model_for_query(query)` → `model_coverage(&catalog, model)` + `verify_model(&catalog, model, 48)`
  (bulunamazsa hata). `nissan_dir` verilmişse `scan_nissan_dir(dir)` ile `sources` üret (eksik/verilmemişse
  `None`; `Error::Io` mesajını CLI'da göster).
- `nissan_report_json` tüm 47 modeli gezer; kodsuz 27 model için `verify_model` anında
  `"no linked ECU files for model"` döner (dosya okumaz). `max_probe_files` için **48** önerilir.
- Gerçek smoke: `oem-nissan data/ddt4all all data/nissan` → `models_total=47` (15 A + 32 B; nissan 37,
  infiniti 7, datsun 3), `linked_models=20`, `verified_models=18`; `sources` §2.6.
- DTC: `Auto9Db::from_dir("data/automotive9")` + `nissan_dtc_lookup(&auto9, code)` → `B1200` için
  `[("Nissan", "Climate Control Pushbutton Circuit Failure")]`.

### 3.5 Gerçek coverage + doğrulama tablosu (20/22 kod sahibi model bağlı; 18/20 doğrulandı)

**Proje bazında (20 `OemGroup::Nissan` + 2 Renault grubu ortak proje):**

| Proje | Kod | Grup | CAN / DoIP | Bağlı dosya |
| :--- | :--- | :--- | ---: | ---: |
| `[ALMERA] - Nissan Almera` | `ALMERA` | Nissan | 143 / 0 | 16 |
| `[J32V] - Nissan J32V` | `J32V` | Nissan | 143 / 0 | 20 |
| `[L21B] - Nissan Note` | `L21B` | Nissan | 143 / 0 | 25 |
| `[LZ2A] - Nissan New EV SWEET400` | `LZ2A` | Nissan | 142 / 0 | 8 |
| `[MARCH] - Nissan March-Micra` | `MARCH` | Nissan | 143 / 0 | 2 |
| `[P13C] - Nissan Captur II` | `P13C` | Nissan | 141 / 0 | 6 |
| `[P32] - Nissan P32` | `P32` | Nissan | 141 / 0 | 152 |
| `[P33A] - Nissan P33A` | `P33A` | Nissan | 143 / 0 | 158 |
| `[P33B] - Nissan P33B` | `P33B` | Nissan | 142 / 0 | 191 |
| `[P42Q] - Nissan P42Q` | `P42Q` | Nissan | 143 / 0 | 101 |
| `[P42R] - Nissan P42R` | `P42R` | Nissan | 143 / 0 | 103 |
| `[PRIMERA] - Nissan Primera` | `PRIMERA` | Nissan | 143 / 0 | 8 |
| `[PY1B] - Nissan PY1B` | `PY1B` | Nissan | 143 / 0 | 76 |
| `[PZ1A] - Nissan Leaf` | `PZ1A` | Nissan | 136 / **4** | 418 |
| `[PZ1C] - Nissan PZ1C` | `PZ1C` | Nissan | 142 / 0 | 4 |
| `[X02E] - Nissan Micra` | `X02E` | Nissan | 142 / 0 | 209 |
| `[X13A] - Nissan Juke` | `X13A` | Nissan | 140 / 0 | 166 |
| `[X21B] - Nissan Note` | `X21B` | Nissan | 142 / 0 | 184 |
| `[X60A] - Nissan Navarra` | `X60A` | Nissan | 143 / 0 | 40 |
| `[XNN] - Nissan PB1D` | `XNN` | Nissan | 143 / 0 | 99 |
| `[U60] - Renault Alaskan Nissan` | `U60` | Renault (ortak) | 143 / 0 | 2 |
| `[X1322] - Renault Compact EV for Nissan` | `X1322` | Renault (ortak) | 138 / **5** | 33 |
| **Toplam** | 22 kod | | | 1.986 atama (20 Nissan projesi) → **1.208 tekil**; U60 2 + X1322 33 dosya |

**Kod sahibi modeller — `verify_model(&catalog, model, 48)` (Tier A 7/7 bağlı, 6/7 doğrulandı; Tier B 13/13 bağlı, 12/13 doğrulandı):**

| Model (`id`) | Tier | Kodlar | linked_projects | linked_files | CAN / DoIP | Prob | Live kanıtı (dosya · istek · DID) | Routine kanıtı (dosya · istek · ID) | ok |
| :--- | :---: | :--- | ---: | ---: | ---: | ---: | :--- | :--- | :---: |
| Juke (`nissan-juke-f15-f16`) | A | `X13A` | 1 | 166 | 140 / 0 | 1 | `C1A_HFM3_DDT_8_1_20200130T172330.json` · `DataRead.ABSOLUTETIME` · **0x6133** | `C1A_HFM3_DDT_8_1_20200130T172330.json` · `RoutineControl.LOCKING_EXTENDED_MEMORY` · **0x0220** | ✅ |
| Micra/March (`nissan-micra-k12-k14`) | A | `MARCH`, `X02E` | 2 | 210 | 285 / 0 | 4 | `ClimBoxGen3-v4.2_20151119T142126.json` · `DataRead.CH_CompPulleyRatio` · **0x421C** | `ClimBoxGen3-v5.2_20160122T154904.json` · `RoutineControl.HVACLINActuatorsCheck` · **0x0C06** | ✅ |
| Note (`nissan-note`) | A | `L21B`, `X21B` | 2 | 191 | 285 / 0 | 2 | `C1A_HFM3_DDT_8_1_20200130T172330.json` · `DataRead.ABSOLUTETIME` · **0x6133** | `C1A_HFM3_DDT_8_1_20200130T172330.json` · `RoutineControl.LOCKING_EXTENDED_MEMORY` · **0x0220** | ✅ |
| Leaf (`nissan-leaf-ze0-ze1`) | A | `PZ1A` | 1 | 418 | 136 / **4** | 7 | `6AM_DCDC_EXTID_V1.8_20191120T090019.json` · `DataRead.diagnosticVersion` · **0xF1A0** | `BCM_C1A_B3_DDT_10-FD_20191017T154938.json` · `RoutineControl.AUTHORISE_ECM_PAIRING_AFTER_SALES` · **0x021E** | ✅ |
| Navara (`nissan-navara-d40-d23`) | A | `X60A` | 1 | 40 | 143 / 0 | 3 | `DCU17PC42_V330_V4_20170317T122917.json` · `DataRead.Relative Urea Pump Module Pressure` · **0x1649** | `DCU17PC42_V330_V4_20170317T122917.json` · `StartRoutineByID_$0304` · **0x0304** | ✅ |
| Almera (`nissan-almera`) | A | `ALMERA` | 1 | 16 | 143 / 0 | 4 | `EMS312X_RDC_xxx_RDE_320_470_590_600_730_820_V02_20160930T150316.json` · `DataRead.DIDs supported in range [$EF01 - $EF20]` · **0xEF00** | `DDCR_-_BEA7_-_v5.0.json` · `StartRoutine Test OBD End Of Line` · **0x0000** | ✅ |
| Primera (`nissan-primera`) | A | `PRIMERA` | 1 | 8 | 143 / 0 | 8 | `EDC17C84_7200_120_V01_20150119T132532.json` · `DataRead.DIDs supported in range [$2001 - $2020]` · **0x2000** | — (8 dosyada da 3 baytlık `0x31` şablonları; `routine_id` yok, simulator NRC 0x13) | ❌ |
| Nissan J32V (`nissan-ddt4all-j32v`) | B | `J32V` | 1 | 20 | 143 / 0 | 1 | `BCM_SWEET400_DDT_PISW4B_3_4_V2_20211028T115840.json` · `DataRead.AAM_FIRST_MOUNT_CF` · **0x0583** | `BCM_SWEET400_DDT_PISW4B_3_4_V2_20211028T115840.json` · `RoutineControl.AUTHORISE_ECM_PAIRING_AFTER_SALES` · **0x021E** | ✅ |
| New EV SWEET400 (`nissan-new-ev-sweet400`) | B | `LZ2A` | 1 | 8 | 142 / 0 | 6 | `6AM_DCDC_EXTID_V2.0_20200212T155156.json` · `DataRead.diagnosticVersion` · **0xF1A0** | `BCM_SWEET400_DDT_PISW4_V2_20210908T094047.json` · `RoutineControl.AUTHORISE_ECM_PAIRING_AFTER_SALES` · **0x021E** | ✅ |
| Captur II (`nissan-captur-ii-p13c`) | B | `P13C` | 1 | 6 | 141 / 0 | 1 | `DW23_C1AHSevo_V1.0_20221104T104436.json` · `DataRead.sds_sump_oil_temp_hi_if` · **0x2318** | `DW23_C1AHSevo_V1.0_20221104T104436.json` · `RoutineControl.Start Reference shift drum position` · **0x0401** | ✅ |
| Nissan P32 (`nissan-ddt4all-p32`) | B | `P32` | 1 | 152 | 141 / 0 | 4 | `A-IVI_v0.6_20170124T152206.json` · `DataRead.BT_HW_identifier` · **0x1003** | `A-IVI_v1.3_20171018T112226.json` · `Routinecontrol.BluetoothRSSI` · **0x8001** | ✅ |
| Nissan P33A (`nissan-ddt4all-p33a`) | B | `P33A` | 1 | 158 | 143 / 0 | 1 | `BMS12V_SW63_V1_20201106T101723.json` · `DataRead.diagnosticVersion` · **0xF1A0** | `BMS12V_SW63_V1_20201106T101723.json` · `RoutineControl.Start_0550_startRoutine_Config_Initialize` · **0x0301** | ✅ |
| Nissan P33B (`nissan-ddt4all-p33b`) | B | `P33B` | 1 | 191 | 142 / 0 | 1 | `BMS12V_SW63_V1_20201106T101723.json` · `DataRead.diagnosticVersion` · **0xF1A0** | `BMS12V_SW63_V1_20201106T101723.json` · `RoutineControl.Start_0550_startRoutine_Config_Initialize` · **0x0301** | ✅ |
| Nissan P42Q (`nissan-ddt4all-p42q`) | B | `P42Q` | 1 | 101 | 143 / 0 | 1 | `C1AHS_Side_Radar_Rear_Left_v3.0_20191112T145401.json` · `DataRead.Mileage` · **0xF0D0** | `C1AHS_Side_Radar_Rear_Left_v3.0_20191112T145401.json` · `RoutineControl.Routine Alignment Factory.Start` · **0x2107** | ✅ |
| Nissan P42R (`nissan-ddt4all-p42r`) | B | `P42R` | 1 | 103 | 143 / 0 | 1 | `C1AHS_Side_Radar_Rear_Left_v3.0_20191112T145401.json` · `DataRead.Mileage` · **0xF0D0** | `C1AHS_Side_Radar_Rear_Left_v3.0_20191112T145401.json` · `RoutineControl.Routine Alignment Factory.Start` · **0x2107** | ✅ |
| Nissan PY1B (`nissan-ddt4all-py1b`) | B | `PY1B` | 1 | 76 | 143 / 0 | 2 | `ABSESC_X10527998_Version_4.3_20210827T173242.json` · `DataRead.Activation ESPSwitchState` · **0x4B0D** | `ABSESC_X10527998_Version_4.3_20210827T173242.json` · `Routine.Erase sensor offset.start` · **0x0000** | ✅ |
| Nissan PZ1C (`nissan-ddt4all-pz1c`) | B | `PZ1C` | 1 | 4 | 142 / 0 | 4 | `6AM_DCDC_EXTID_V3.1_20201112T163246.json` · `DataRead.diagnosticVersion` · **0xF1A0** | — (4 dosyada `0x31` isteği yok) | ❌ |
| Renault Alaskan (`nissan-renault-alaskan`) | B | `U60` | 1 | 2 | 143 / 0 | 1 | `DCU17PC42_V330_V4_20170317T122917.json` · `DataRead.Relative Urea Pump Module Pressure` · **0x1649** | `DCU17PC42_V330_V4_20170317T122917.json` · `StartRoutineByID_$0304` · **0x0304** | ✅ |
| Renault Compact EV (`nissan-renault-compact-ev-x1322`) | B | `X1322` | 1 | 33 | 138 / **5** | 2 | `C1AHSEVO_HPCU_UDS_20231101_20231109T142705.json` · `DataRead.diagnosticVersion` · **0xF1A0** | `C1AHS_Evo_Side_Radar_Rear_Left_v1.7.1_20230817T113646.json` · `RoutineControl.Routine Alignment Factory.Start` · **0x2107** | ✅ |
| Nissan PB1D (`nissan-pb1d`) | B | `XNN` | 1 | 99 | 143 / 0 | 2 | `ABSESC_X10527998_Version_4.3_20210827T173242.json` · `DataRead.Activation ESPSwitchState` · **0x4B0D** | `ABSESC_X10527998_Version_4.3_20210827T173242.json` · `Routine.Erase sensor offset.start` · **0x0000** | ✅ |

> Not: Tablodaki tüm dosya/istek/DID/routine değerleri lokal ddt4all ECU JSON'larından çalışma anında
> okunmuştur; katalogda/raporda gömülü değildir. `ok=false` iki model gerçek veri sınırıdır:
> (1) `nissan-primera`: 8 dosyadaki `0x31` istekleri 3 baytlık şablon (`310100`, `310000`) olduğu için
> `routine_id_of` (4 bayt şartı) `None` döner; simulator `payload.len() < 4` → NRC `0x13` verir, `0x71` yok.
> (2) `nissan-ddt4all-pz1c`: 4 `6AM_DCDC_EXTID_V3.x` dosyasında hiç `0x31` rutini yoktur (yalnız live).
> Micra doğrulamasında `ClimBoxGen3-v4.2` dosyasının `SupportCheckHighByte` rutini `routine_request_sim_safe`
> tarafından atlandı; aynı serinin `v5.2` dosyası güvenli `HVACLINActuatorsCheck` (`0x0C06`) rutinini sağladı.

**ddt4all projesi olmayan 27 model (kapsama gap'i, `linked_files=0`, `missing_codes=[]`):**

| Grup | Modeller |
| :--- | :--- |
| Tier A (8) | `nissan-qashqai-j10`, `nissan-qashqai-j11`, `nissan-qashqai-j12`, `nissan-x-trail-t31`, `nissan-x-trail-t32`, `nissan-x-trail-t33`, `nissan-pulsar-tiida`, `nissan-pathfinder-terrano` |
| Tier B Nissan (9) | `nissan-gt-r`, `nissan-370z`, `nissan-murano`, `nissan-patrol`, `nissan-kicks`, `nissan-ariya`, `nissan-townstar`, `nissan-sakura`, `nissan-teana` |
| Tier B Infiniti (7) | `infiniti-q30`, `infiniti-q50`, `infiniti-qx30`, `infiniti-qx50`, `infiniti-qx60`, `infiniti-qx55`, `infiniti-qx80` |
| Tier B Datsun (3) | `datsun-on-do`, `datsun-go`, `datsun-mi-do` |

(8 + 9 + 7 + 3 = 27; Tier A 8 kodsuz + Tier B 19 kodsuz.) Bu modeller için topluluk verisi kısmen mevcut:
Qashqai/Juke/Leaf/ARIYA/X-Trail/Navara/Micra/Pulsar/Pathfinder/Murano/Patrol/Kicks/370Z/GT-R/Infiniti/Datsun
için OBDb signalset'leri §2.3'te; ancak ddt4all uyumlu ECU JSON/ODX/PDX yoktur.

---

## 4. DTC lookup kanıtı

`oem_nissan::nissan_dtc_lookup(&auto9, code)` marka zinciri:
```rust
const BRANDS: [&str; 3] = ["nissan", "infiniti", "datsun"];
for brand in BRANDS {
    for manufacturer in automotive9::brand_manufacturers(brand) { // hepsi ["Nissan"]
        if let Some((name, description)) = auto9.lookup_named(manufacturer, code) { ... dedupe ... }
    }
}
```
Gerçek `data/automotive9/Nissan.json` (3.409 kod) ile `real_data_nissan_smoke` çıktısı:

| Kod | Sonuç | Kaynak |
| :--- | :--- | :--- |
| `B1200` | `[("Nissan", "Climate Control Pushbutton Circuit Failure")]` | `data/automotive9/Nissan.json` |
| `P0301` | `[("Nissan", "Cylinder 1 Misfire Detected")]` | aynı sözlük (gerçek smoke dışı doğrulama) |
| `P0171` | `[("Nissan", "System Too Lean (Bank 1)")]` | aynı sözlük |
| `C1101` | `[("Nissan", "ABS Hydraulic Valve Circuit Failure")]` | aynı sözlük |
| `ZZZZZ999` / bilinmeyen | `[]` | — |

Birim testleri ayrıca sentetik `Auto9Db` fixture'ı ile `Nissan` + `BMW` + `Honda` sözlüklerini karıştırıp
`B1200`/`p0301` için yalnız `Nissan` çiftinin döndüğünü, `nissan`/`infiniti`/`datsun` üçlüsünün tek çiftte
dedupe edildiğini, `renault`/`mercedes` gibi eşlenmemiş markaların boş döndüğünü doğrular.
Not: `data/automotive9/` içinde yalnız `Nissan.json` vardır; ayrı `Infiniti.json` / `Datsun.json` yoktur
(üç marka da Nissan sözlüğünü paylaşır). Yerel `data/nissan/dtc/` altındaki 7 topluluk JSON'u (85 + 142 + 32 +
191 + 204 + parhipov obdb/cars) Automotive-9'a bağlı değildir, yalnız lokal envanterdir.

---

## 5. Eksikler (gap listesi) ve entegrasyon uyarıları

### 5.1 Kritik içerik eksikleri

- **ECU JSON / ODX / PDX yokluğu (27/47 model, `BLOCKED-USER-SEARCH`):** Qashqai J10/J11/J12, X-Trail
  T31/T32/T33, Pulsar/Tiida, Pathfinder/Terrano, GT-R R35, 370Z, Murano, Patrol, Kicks, Ariya, Townstar,
  Sakura, Teana, tüm Infiniti (Q30/Q50/QX30/QX50/QX60/QX55/QX80) ve Datsun (on-DO/GO/mi-DO) için ddt4all
  uyumlu ECU JSON/XML ve ODX/PDX yoktur. Mevcut 20 kod sahibi modelin de tüm motor/ECU varyantları ve
  ODX/PDX'i eksiktir; kod adı belirsiz 13 proje (`J32V`, `LZ2A`, `P13C`, `P32`, `P33A`, `P33B`, `P42Q`,
  `P42R`, `PY1B`, `PZ1C`, `U60`, `X1322`, `XNN`) Tier B'de proje başlığıyla temsil edilir, gerçek model
  kimliği doğrulanmamıştır.
- **Doğrulanamayan 2 kod sahibi model (gerçek veri sınırı):** `nissan-primera` 8 dosyasında `0x31` şablonları
  3 bayt (`310100`/`310000`) olduğundan simulator routine kabul etmiyor; `nissan-ddt4all-pz1c` 4 dosyasında
  hiç `0x31` rutini yok. Gerçek araçta bu rutinlerin doğru 4 baytlık gövdeleri (routine ID + parametre)
  üretici/servis verisiyle doğrulanmalıdır; uydurulmadı.
- **Seed-key tabloları yokluğu:** `seedkey.rs` içinde Nissan/Infiniti/Consult SecurityAccess algoritması
  yoktur (16 mevcut algoritma başka markalar + `daimler-standard`/`honda`/`hyundai-simk`). ECU başına
  seed-key parametreleri ve Consult-II/III+ güvenlik erişimi belgelenmemiştir; kapalı ikililer kullanılmadı.
- **Marka paketi / VIN yokluğu:** `brands.rs` içinde `nissan`/`infiniti`/`datsun` statik simülasyon paketi,
  `vin.rs` içinde Nissan/Infiniti WMI eşlemesi yoktur (bu modül katalog/coverage sağlar, simülasyon profili
  eklemez).
- **Otomotiv DTC kapsamı:** Automotive-9 `Nissan` 3.409 kod ile iyi durumdadır; ancak Infiniti/Datsun ayrı
  sözlüğü ve yeni EV'ler (Ariya/Leaf ZE1) özel kodları yoktur. Topluluk DTC JSON'ları (Battery-Emulator Ariya
  191 / Leaf 204, parhipov 142, kierandrewett 85, libre 32) ayrı formatlarda ve bağlanmamıştır.
- **Gerçek araç doğrulaması (`BLOCKED-HARDWARE`):** Fiziksel adaptör/araç olmadığı için canlı CAN/DoIP/K-line
  doğrulaması yapılamadı; tüm doğrulama `ImportedTransport` + `UdsClient` simülatöründedir (rubrik tavanı %95).
- **Paylaşılan motor bug'ı (bu modülde workaround):** `ddt4all_ecu.rs::synth_field`, `bytescount > 8` ve
  `bytesascii=false` alanlarda shift overflow panic'i üretiyor. `request_fields_sim_safe` +
  `live_request_sim_safe` + `routine_request_sim_safe` bu istekleri atlar; ayrıca simulatorün aynı
  DID/routine ID'de ilk isteği çözmesi nedeniyle yalnız seçilen isteği değil çözülen ilk isteği de kontrol
  eder. Kalıcı çözüm paylaşılan `ddt4all_ecu.rs`'de güvenli sentez (örn. >8 bayt alanlar için sıfır/kesme
  veya u128) olmalıdır. Gerçek veride tetiklendi: `ClimBoxGen3-v4.2` `SupportCheckHighByte` (32 bayt
  `SupportCheckResponse`) atlandı; regresyon testi `DUP_ROUTINE` ile aynı ID'li alias senaryosunu kapsar.
- **Harici kaynak sınırları:** OBDb 45 repo (41 dolu; 4 boş); Caruspex yalnız 4 CSV (Leaf ZE0/AZE0 ağırlıklı);
  opendbc 4 DBC; DTC 4 sağlayıcı; Shindan yalnız Consult-II (2002–2008) referansı. Toplam 3,22 MiB, plan
  bütçesinin çok altında. OBDb `Nissan-Leaf` default.json paylaşılan `data/obdb/nissan-leaf.json` (WP2) ile
  aynı içeriktedir, ayrı kopya `data/nissan/obdb/Nissan-Leaf/` altındadır.

### 5.2 Önerilen sıradaki adımlar (küçük, izole)

1. Paylaşılan `ddt4all_ecu.rs::synth_field` güvenli geniş alan sentezi (ana ajan/ilgili oturum).
2. Qashqai J11/J12, X-Trail T32/T33, Ariya, Micra K14, Note, Infiniti Q50/QX50/QX60 ve Datsun için topluluk
   ddt4all ECU JSON/ODX/PDX verisinin kullanıcı deep-search (§7) ile toplanması; `OemCatalog` otomatik bağlar.
3. Primera/PZ1C rutin şablonlarının gerçek 4 baytlık gövdelerinin doğrulanması (servis/arşiv verisi).
4. Infiniti/Datsun DTC sözlükleri veya Nissan sözlüğüne ek EV kodları; topluluk DTC JSON'larının tek şemaya
   normalize edilip `data/nissan/dtc/` altında tutulması (Automotive-9'a bağlamak ayrı karar).
5. Nissan Consult-II/III seed-key algoritma ve parametrelerinin açık kaynak kaynaklardan doğrulanması.
6. Gerçek araç/adaptör ile canlı doğrulama (`BLOCKED-HARDWARE`).

---

## 6. Kullanıcı deep-search prompt'u — `BLOCKED-USER-SEARCH` (PLAN §10.7)

```text
Amaç: OpenLaunch-TR (kişisel, ticari olmayan diyagnostik platform) için OEM veri
derinliğini artırmak. Aşağıdaki marka/model/ECU/veri eksiklerini deep search ile
internette ara ve bulduğun kaynakların URL'lerini, lisanslarını, dosya türlerini ve
içerik özetlerini (mümkünse indirilebilir ham dosya/bağlantı) döndür.

Marka grubu: Nissan / Infiniti / Datsun
Öncelikli modeller: Qashqai J10/J11/J12 (2007-2025), Juke F15/F16 (2010-2025),
X-Trail T31/T32/T33 (2007-2025), Micra K12/K13/K14 (2003-2023), Note E11/E12
(2006-2021), Leaf ZE0/ZE1 (2010-2024), Navara D40/D23 (2005-2023), Almera,
Primera, Pulsar/Tiida, Pathfinder/Terrano; ikincil: GT-R R35, 370Z, Murano,
Patrol Y62, Kicks, Teana, Ariya, Townstar, Sakura; Infiniti Q30/Q50/QX30/QX50/
QX60/QX55/QX80; Datsun on-DO/GO/mi-DO.
Elimizde olanlar:
- ddt4all 22 kod (20 Nissan grubu + Renault grubu ortak U60/X1322), 22/22 bağlı;
  20 kod sahibi model, 1.208 tekil ECU JSON (20 Nissan projesi); 18/20 model
  simulatorle doğrulandı (Primera: 3 baytlık 0x31 şablonları; PZ1C: 0x31 yok).
  Proje kodları: ALMERA, J32V, L21B, LZ2A, MARCH, P13C, P32, P33A, P33B, P42Q,
  P42R, PRIMERA, PY1B, PZ1A, PZ1C, U60, X02E, X1322, X13A, X21B, X60A, XNN.
- data/nissan (3,22 MiB / 200 dosya): opendbc 4 DBC (45 mesaj/210 sinyal),
  Caruspex 4 CSV, OBDb 45 repo (175 dosya; 4.896 komut/7.571 sinyal; 4 boş),
  7 DTC JSON (Battery-Emulator Ariya 191 + Leaf 204, parhipov 142, kierandrewett 85,
  libre 32, parhipov obdb 59 komut/cars 16 model), Shindan Consult-II referansı.
- Automotive-9 Nissan sözlüğü 3.409 kod (nissan/infiniti/datsun → Nissan);
  seedkey.rs'de Nissan algoritması yok; brands.rs/VIN'de Nissan yok.
Aranan eksikler:
- Qashqai J11/J12, X-Trail T32/T33, Pulsar/Tiida, Pathfinder/Terrano, GT-R, 370Z,
  Murano, Patrol, Kicks, Ariya, Townstar, Sakura, Teana, Infiniti Q30/Q50/QX30/
  QX50/QX60/QX55/QX80, Datsun on-DO/GO/mi-DO için ddt4all uyumlu ECU JSON/XML
  ve ODX/PDX; mevcut 20 modelin eksik motor/ECU varyantları.
- Primera ve PZ1C için gerçek 4 baytlık 0x31 routine şablonları/ID'leri; Leaf/
  Ariya/Qashqai/Juke/X-Trail için CAN DBC/sinyal tanımları, DID/PID tabloları,
  servis rutin/actuator tanımları.
- Infiniti/Datsun DTC sözlükleri, Leaf ZE1/Ariya EV DTC kodları, Nissan Consult-II/
  III seed-key algoritma ve parametreleri, WMI/VIN listeleri, marka simülasyon
  profili için ECU DID/rutin katalogları.
Aranacak kaynak türleri: GitHub/GitLab repoları, ddt4all uyumlu ECU JSON/XML,
ODX/PDX, DBC, DTC JSON/CSV, PID/DID/sinyal tabloları, seed-key dokümanları,
servis dokümanları/parça numaraları, forum/arşiv linkleri, routine/actuator
tanımları.
Arama ipuçları: "Qashqai J11 ddt4all", "X-Trail T32 ecu json", "Nissan Leaf ZE1
DID", "Ariya CAN dbc", "Infiniti Q50 ECU json", "Datsun on-DO OBD", "Nissan
Consult III seed key", "Nissan 0x31 routine", "Nissan Leaf PIDs", "Qashqai J12
DBC". Kapalı Consult-III+ ikilileri kullanmayın; lisansı belirsiz dosyaları
lisans notuyla bildirin.
Beklenen çıktı formatı: kaynak URL + commit + lisans + dosya türü + ilgili
model/ECU + bulunan dosyaların listesi; bulunamayanlar için "bulunamadı" notu.
```

---

## 7. Test kanıtı

### 7.1 Komutlar ve sonuçlar

```bash
export PATH="$HOME/.cargo/bin:$PATH"
cargo test --offline --locked -p openlaunch-core oem_nissan -- --nocapture
# running 8 tests
# test result: ok. 8 passed; 0 failed; 0 ignored; 0 measured; 319 filtered out; finished in 7.36s

cargo test --workspace --offline --locked
# openlaunch-cli (main.rs): 38 passed; 0 failed
# bin sim'ler (can/doip/sim): 0 passed
# openlaunch-core: 327 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 10.99s
# Doc-tests openlaunch_core: 0 passed; 0 failed
```

### 7.2 `oem_nissan` testleri (8/8)

| Test | Kapsam |
| :--- | :--- |
| `static_catalog_invariants` | 47 model = 15 A + 32 B; ≥10 Tier A, ≥25 toplam; unique lowercase-kebab, marka önekleri; 22 ddt4all kodu (`ALMERA, J32V, L21B, LZ2A, MARCH, P13C, P32, P33A, P33B, P42Q, P42R, PRIMERA, PY1B, PZ1A, PZ1C, U60, X02E, X1322, X13A, X21B, X60A, XNN`) tam birer kez; Infiniti/Datsun Tier B; kod→model eşlemeleri; kodsuz aileler |
| `lookup_helpers_and_tier_filters` | `model_by_id`, `model_for_query` (id/kod, case-insensitive/trim), `models_by_brand` (37/7/3), `tier_a_models`/`tier_b_models` (15/32) |
| `synthetic_coverage_verification_and_report` | Sentetik `OemCatalog` fixture (`projects.json` 6 proje + `db.json` + 5 ECU JSON): Almera (live `0x2001`+routine `0x0201`), Navara (X60A 2 dosya: live-only + routine-only, `send_id=7E1`, routine `0x0202`), Leaf (PZ1A 2 CAN+1 DoIP, DID `0x2002`, routine `0x0203`), Juke (live-only → `no routine 0x31` hatası), Micra (`missing_codes=["MARCH","X02E"]`), Captur II (P13C proje var dosya yok, CAN/DoIP=1/1, `no linked ECU files for model`), P33A missing, Qashqai J12 kodsuz; `verify_tier_a` 15 sonuç 3 ok; rapor deterministik, marka/alan sayıları, opsiyonel `sources`, JSON string kontrolleri |
| `probe_cap_and_partial_failure` | `ALMERA_00_EMPTY` + `ALMERA_EMS`, cap 1 → probes 1 hata; cap 2 → ok probes 2; sadece routine içeren `P33B_ROUTINE` → `no live 0x22` hatası |
| `large_non_ascii_fields_are_skipped_without_panicking` | 12 bayt non-ASCII alanlı istekler atlanır (çökme yok); güvenli dosya varsa ondan alınır; aynı routine ID'li unsafe taban + güvenli `_Status` alias (`DUP_ROUTINE`) → alias da atlanır, panik yok |
| `scan_nissan_dir_aggregates_dbc_caruspex_obdb_dtc_and_other_files` | Sentetik ağaç: 3 DBC (2 geçerli + 1 bozuk) → 4 mesaj/8 sinyal; 2 caruspex; 3 OBDb repo (2 geçerli + 1 bozuk) → 3 komut/4 sinyal; 2 DTC JSON; 8 diğer; `to_json` 10 alan; boş dizin sıfır; eksik/dosya yolu `Error::Io` |
| `nissan_dtc_lookup_maps_brands_dedupes_and_ignores_other_manufacturers` | `nissan`/`infiniti`/`datsun` → `["Nissan"]`; sentetik Nissan+BMW+Honda fixture: `B1200`/`p0301` yalnız Nissan, dedupe, bilinmeyen kod boş, BMW-only boş, `renault`/`mercedes` eşlemesiz, boş DB boş |
| `real_data_nissan_smoke` | Gerçek `data/ddt4all` (`cache_hit=true`, `manifest_entries=5673`, `ecus=5673`, `projects_total=185`): 20 `OemGroup::Nissan` proje 20/20 bağlı, 1.208 tekil dosya; U60/X1322 `OemGroup::Renault` + başlıkta Nissan + bağlı; 22 kod = katalog; 20 kod sahibi model bağlı; `verify_model` 48 → **18/20 ok** (Primera/PZ1C hata); `verify_tier_a` 15/7 bağlı/6 ok; rapor `47/15/32/20/18`; `data/automotive9/Nissan.json` 3.409 kod `B1200` → `Nissan`; `data/nissan` taraması §2.6; veri yoksa erken `return` |

### 7.3 Değiştirilen / eklenen dosyalar

- `crates/openlaunch-core/src/oem_nissan.rs` (placeholder → tam modül + 8 test; ~2.618 satır).
- `docs/gaps_nissan.md` (bu rapor).
- `data/nissan/**` (gitignored, 200 dosya / 3.377.172 B; kaynak ledger §2).
- Paylaşılan dosyalara dokunulmadı; `cargo`/`curl`/`gh api` dışında git komutu çalıştırılmadı.

---

## 8. Sonraki marka

PLAN §10.3 sırasına göre sıradaki marka **#11 Honda / Acura**:
- Mevcut: Automotive-9 `Honda.json` **367 DTC**, `brand_manufacturers("honda"|"acura") → ["Honda"]`;
  `seedkey.rs` içinde `honda` algoritması; ddt4all'da Honda projesi yok (baseline 0); statik `honda` paketi yok.
- Aday kaynaklar: `SenseiIssei/Caruspex`, OBDb Honda/Acura repoları, opendbc Honda DBC'leri, DTC JSON sağlayıcıları
  (`kierandrewett/obd`, `parhipov/OBDScanner`, `Libre-Diagnosctic`), Honda/Acura ODX/ECU JSON deep search.
- Bu worktree'de Honda/Acura dosyalarına dokunulmadı; sıradaki oturum `oem_honda.rs` + `docs/gaps_honda.md`
  + `data/honda/` üretmelidir.

## Ana ajan entegrasyonu (2026-12-24, main)

- Worktree branch `feat/nissan` -> `main` merge (`lib.rs` çakışması `oem_bmw` + `oem_honda` + `oem_mitsubishi` + `oem_nissan` birlikte çözüldü); ana ajan CLI/MCP entegrasyonu: `oem-nissan <oem_dir> [all|model_id|code] [nissan_dir]` (+ `dtc <code> [auto9_dir]`) (`main.rs`), MCP whitelist'e `oem-nissan` eklendi; CI fixture smoke satırları (`.github/workflows/ci.yml`).
- Ana dal gerçek smoke:
  - `oem-nissan data/ddt4all all data/nissan` -> `models_total=47` (15 Tier A + 32 Tier B; nissan 37 [15 A + 22 B], infiniti 7 B, datsun 3 B), `linked_models=20`, `verified_models=18`; 22 ddt4all kodu (20 Nissan grubu + U60/X1322) 20 kodu olan 20 modele bağlı; 18/20 model simülatörde doğrulandı (Primera 3-byte `0x31` + pz1c routinesiz nedeniyle başarısız); `oem-nissan data/ddt4all X13A` -> Juke F15/F16, linked_files=166, ok=true, live `0x6133`, routine `0x0220`.
  - `sources`: 4 DBC -> 45 mesaj / 210 sinyal, 5 Caruspex, 45 OBDb repo -> 4.896 komut / 7.571 sinyal, 7 DTC JSON, 139 diğer (200 dosya / 3,22 MiB).
  - `oem-nissan data/ddt4all dtc B1200 data/automotive9` -> `count=1`, `manufacturer=Nissan`, `description="Climate Control Pushbutton Circuit Failure"` (Automotive-9 Nissan 3.409 kod).
- Toplam ana dal testleri: **342 core + 42 CLI** yeşil.


---

## 7. Son Deep-Search Bulguları ve Kalıcı Kaynaklar (2026-12-24)

- **Lokal (0 MB indirme, bağlanacak — `WP7`):** `data/nissan/dtc/` (11 dosya / 232 KB) ve `data/nissan/community/` (4 dosya / 70 KB) ortak parser'a bağlanacak.
- **Doğrulanmış yeni GitHub kaynakları (`WP8`):**
  - `https://github.com/fenugrec/nisprog` (0.33 MB, GPL-3.0): Nissan ECU haberleşme ve okuma referansı.
- **Kalıcı referans siteleri (`WP9`):** `https://www.romraider.com` (eski Nissan/Subaru XML logger tanımları).
- **Kesin sınır (`BLOCKED-HARDWARE`):** Nissan Consult-III+ kapalı aktif testler/kalibrasyonlar fiziksel araçta Y-splitter ile yakalanacaktır.
