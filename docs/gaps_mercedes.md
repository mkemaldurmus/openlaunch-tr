# Mercedes-Benz / Smart / Maybach Derin Arama + Entegrasyon + Gap Raporu (WP4 Marka #8)

**Tarih:** 2026-12-24 · **Branch/worktree:** `feat/mercedes` (`/home/kemal/Desktop/wt-mercedes`) ·
**Kod:** `crates/openlaunch-core/src/oem_mercedes.rs` (dolduruldu) · **Lokal veri:** `data/mercedes/`
(gitignored, **221 dosya / 1.717.111 B ≈ 1,64 MiB**; 30 MB bütçesinin ve 10 MB tercih hedefinin çok altında).
Hiçbir paylaşılan dosya değiştirilmedi; `git add/commit/push/merge` yapılmadı, hiçbir repo klonlanmadı,
100 MB üzeri indirme yapılmadı, en büyük tek dosya **35.149 B** (`data/mercedes/mblink/LICENSE`); en büyük
veri dosyası 30.149 B (`data/mercedes/dtc/parhipov/mercedes.json`). `data/ddt4all/.oem-index.cache.json` yalnız okundu
(`cache_hit=true`, `cache_written=false`).

---

## 1. Hedef vs mevcut

### 1.1 Başlangıç durumu (ölçülü)

| Alan | Başlangıç durumu |
| :--- | :--- |
| Mercedes/Daimler ddt4all projeleri | **6 gerçek proje** (`projects.json` 185 anahtar = `All` + 184 proje = 179 gerçek araç + 5 eğitim/test): `[EDISON] - Daimler Smart` (`EDISON`), `[VS10] - Daimler Citan` (`VS10`), `[VS11] - Daimler Citan II` (`VS11`), `[W176] - Daimler w176` (`W176`), `[W205] - Daimler w205` (`W205`), `[X60B] - Daimler Andrew` (`X60B`) |
| Bağlantı (manifest/ECU JSON) | **6/6 bağlı**; `manifest_entries=5673`, `ecus=5673`, `manifest_present=true`; toplam atama **737**, **724 tekil** bağlı ECU JSON dosyası (9 dosya birden fazla projeye bağlı; 13 fazla atama) |
| Proje başına bağlı dosya | `EDISON` 28 (17 manifest + 11 dosya adı token'ı), `VS10` 19 (6 + 13), `VS11` 529, `W176` 16, `W205` 4, `X60B` 141 |
| CAN / DoIP slotları | Proje `snat` toplamı 850 (`EDISON` 143, `VS10` 143, `VS11` 134, `W176` 143, `W205` 143, `X60B` 144); **DoIP 0** (6 projenin tümünde `DoIP={}`) |
| Eksik model ECU JSON / ODX / PDX | W177, W246/W247, W206, W212/W213, GLA X156/H247, GLB X247, GLC X253/X254, Vito/Sprinter W447/W906/W907 için **0**; Smart 453 yalnız `EDISON` projesiyle 28 dosya (tam varyant/ODX yok) |
| Automotive-9 | **YOK** — `data/automotive9/` 10 dosya: AlfaRomeo 29, BMW 4.781, Chrysler 665, Fiat 246, Ford 3.315, GM 5.325, Honda 367, Mitsubishi 3.998, Nissan 3.409, Volkswagen 9.137 (toplam 31.268 normalize kod); `brand_manufacturers("mercedes"\|"mercedes-benz"\|"smart"\|"maybach")` boş |
| OBDex genel DTC | 9.533 marka bağımsız kayıt; Mercedes/Smart/Maybach özel sözlüğü değil |
| Rehberli fonksiyon / actuation | 21 guided + 10 actuation jenerik simülatör yolu; Mercedes'e özel çıkarılmış rutin/actuator yok (ddt4all rutinleri `--ecu-file` ile simülatörde çalışır) |
| Seed-key | `seedkey.rs` içinde **`daimler-standard`** (`DaimlerStandardSecurityAlgo`, LCG + XOR K) algoritması mevcut; ECU başına seed-key parametre tablosu ve diğer Daimler varyantları yok |
| Statik marka paketi / VIN | `brands.rs` içinde `mercedes` simülasyon paketi var (gerçek DID/rutin değil); `vin.rs` Mercedes-Benz WMI: `WDD/WDB/WDC/WDF/W1K/W1N`; Smart/Maybach WMI eşlemesi yok |
| DTC resolver | `dtc_resolver.rs`: `"mercedes" => "mercedes"` ailesi; Automotive-9'da karşılığı olmadığı için `--auto9` boş |
| Harici kaynak külliyatı | Başlangıçta `data/mercedes/` yoktu (0 dosya) |

### 1.2 Bu iş paketiyle gelenler

- `crates/openlaunch-core/src/oem_mercedes.rs`:
  - `MercedesTier`, `MercedesModel`, `MERCEDES_MODELS`: **22 model ailesi = 11 Tier A + 11 Tier B**
    (`mercedes-benz` 19 [10 A + 9 B], `smart` 1 A, `maybach` 2 B). Tüm 6 gerçek ddt4all kodu
    (`EDISON`, `VS10`, `VS11`, `W176`, `W205`, `X60B`) **tam olarak birer kez** sahiplenildi;
    lokal ddt4all projesi olmayan aileler boş `project_codes` ile dürüstçe boş bırakıldı.
  - `tier_a_models`, `tier_b_models`, `models_by_brand`, `model_by_id`, `model_for_query`.
  - `MercedesCoverage` + `model_coverage` (katalog sırasında tekil bağlı dosya sayımı, CAN/DoIP toplamı,
    `missing_codes` yalnız boş değilse JSON'a eklenir).
  - `SimCheck`, `ModelVerification`, `verify_model`, `verify_tier_a`: `ImportedTransport` + `UdsClient`
    simülasyonunda `0x22` live (yanıt `0x62`, ≥1 decode item) ve `0x31` routine (`Start`, yanıt `0x71`)
    probu; `max_probe_files.max(1)` dosya sınırı; katalog sırası; hata mesajları kısa ve nedensel.
  - `MercedesSources`, `scan_mercedes_dir`: `data/mercedes/` ağacında DBC/Caruspex/OBDb/DTC JSON/diğer
    dosya sayımı (Hyundai/Ford/GM tarayıcı semantiğiyle aynı; eksik/dosya yolu → `Error::Io`).
  - `mercedes_report_json`: deterministik rapor (`models_total`, `tier_a_total`, `tier_b_total`,
    `linked_models`, `verified_models`, `brands` [brand/models/tier_a/tier_b/linked/verified],
    `models` [coverage + verification], opsiyonel `sources`).
  - `mercedes_dtc_lookup`: `mercedes`, `mercedes-benz`, `smart`, `maybach` marka zincirleri üzerinden
    `brand_manufacturers` → `Auto9Db::lookup_named` (dedupe, sıra korumalı); bugün eşleme/sözlük
    olmadığı için boş, eşleme eklendiğinde kod değişmeden çalışır.
  - Gerçek veri smoke testi: 6/6 proje, 724 tekil dosya, 5/5 kod sahibi model simülatörde doğrulandı
    (`ok=true`), Tier A 11 modelden 4'ü bağlı ve 4/4 doğrulandı; `data/mercedes` taraması gerçek sayıları verdi.
- **Motor uyumu notu:** Paylaşılan `ddt4all_ecu.rs` içindeki `ImportedTransport::synth_field`, 8 bayttan
  uzun ve `bytesascii` olmayan alanlarda `u64` shift overflow (panic) üretiyor (örn. `EDISON` içindeki
  `HU453_00.00.75.ddt` ilk routine isteği `Smart ECNR Parameter Hash Check Start` → `configuration hash.r`
  20 bayt; `X60B`/`VS11` dosyalarında da bu tipte alanlar var). Paylaşılan dosya değiştirilemediği için
  `oem_mercedes.rs` içinde `request_sim_safe` ön kontrolü eklendi: bu tür istekler prob hedefi olarak
  atlanır (çökme yok, sahte yanıt yok); bir sonraki güvenli istek/dosya denenir. Bu bir motor gap'idir,
  aşağıda §4.1'de kayıtlıdır.
- Seçmeli indirilen kaynaklar (ledger §2): opendbc 1 DBC, Caruspex 2 CSV, OBDb 48 repo × 4 dosya,
  openStar 5 referans dosyası, 2 sağlayıcıdan 4 DTC JSON, W246 92 DID + 2 doküman, Sprinter W906
  notları + PID registry, MBLink DID/sinyal katalogları; tümü lisans dosyalarıyla birlikte.

### 1.3 `MERCEDES_MODELS` katalogu (22 model ailesi = 11 Tier A + 11 Tier B)

Yıllar PLAN §10.3 hedef penceresine göre geniş tutulmuştur; platform adları yalnız açıklayıcıdır.
Hiçbir CAN ID/DID/DTC/rutin katalogda gömülü değildir; tüm problar çalışma anında lokal ddt4all ECU
JSON'larından okunur.

| # | id | Marka | Model | Yıllar | Platform | ddt4all kodları | Tier |
| ---: | :--- | :--- | :--- | :--- | :--- | :--- | :---: |
| 1 | `mercedes-benz-a-class` | mercedes-benz | A-Class (W176/W177) | 2012-2025 | W176 / W177 | `W176` | A |
| 2 | `mercedes-benz-b-class` | mercedes-benz | B-Class (W246/W247) | 2011-2025 | W246 / W247 | — | A |
| 3 | `mercedes-benz-c-class` | mercedes-benz | C-Class (W204/W205/W206) | 2007-2025 | W204 / W205 / W206 | `W205` | A |
| 4 | `mercedes-benz-e-class` | mercedes-benz | E-Class (W212/W213) | 2009-2025 | W212 / W213 | — | A |
| 5 | `mercedes-benz-cla` | mercedes-benz | CLA (C117/C118) | 2013-2025 | C117 / C118 | — | A |
| 6 | `mercedes-benz-gla` | mercedes-benz | GLA (X156/H247) | 2013-2025 | X156 / H247 | — | A |
| 7 | `mercedes-benz-glb` | mercedes-benz | GLB (X247) | 2019-2025 | X247 | — | A |
| 8 | `mercedes-benz-glc` | mercedes-benz | GLC (X253/X254) | 2015-2025 | X253 / X254 | — | A |
| 9 | `mercedes-benz-vito-sprinter` | mercedes-benz | Vito / Sprinter | 2010-2025 | W639 / W447 / W906 / W907 | — | A |
| 10 | `mercedes-benz-citan` | mercedes-benz | Citan / Citan II | 2012-2025 | W415 / W420 (VS10 / VS11) | `VS10`, `VS11` | A |
| 11 | `smart-453` | smart | Smart 453 / ForFour | 2014-2024 | C453 / A453 (EDISON) | `EDISON` | A |
| 12 | `mercedes-benz-eqa` | mercedes-benz | EQA | 2021-2025 | H243 | — | B |
| 13 | `mercedes-benz-eqb` | mercedes-benz | EQB | 2021-2025 | X243 | — | B |
| 14 | `mercedes-benz-eqc` | mercedes-benz | EQC | 2019-2024 | N293 | — | B |
| 15 | `mercedes-benz-eqe` | mercedes-benz | EQE | 2022-2025 | V295 / X294 | — | B |
| 16 | `mercedes-benz-eqs` | mercedes-benz | EQS | 2021-2025 | V297 / X296 | — | B |
| 17 | `mercedes-benz-eqv` | mercedes-benz | EQV | 2020-2025 | W447 EV | — | B |
| 18 | `mercedes-benz-g-class` | mercedes-benz | G-Class | 2018-2025 | W463 / W465 | — | B |
| 19 | `mercedes-benz-v-class` | mercedes-benz | V-Class | 2014-2025 | W447 | — | B |
| 20 | `mercedes-benz-x60b-andrew` | mercedes-benz | Daimler X60B / Andrew | Bilinmiyor | X60B | `X60B` | B |
| 21 | `maybach-s-class` | maybach | Maybach S-Class | 2015-2025 | X222 / Z223 | — | B |
| 22 | `maybach-gls` | maybach | Maybach GLS | 2019-2025 | X167 | — | B |

Marka dağılımı: `mercedes-benz` **19** (10 A + 9 B), `smart` **1** (1 A), `maybach` **2** (2 B).
PLAN §10.3 Tier A hedefleri: A-Class, B-Class, C-Class, E-Class, CLA, GLA, GLB, GLC, Vito/Sprinter/Citan
(9 ve 10. satırlar olarak ikiye ayrıldı) ve Smart 453/ForFour — toplam **11 Tier A** (hedef ≥10).
`X60B` proje adı ("Daimler Andrew") üretim modeli ailesini kesinleştirmediği için bilinçli olarak
**Tier B**'de tutuldu; 141 bağlı ECU dosyası vardır ve simülatörde doğrulanır.

### 1.4 Başlangıçta mevcut repo yetenekleri (Mercedes/Smart/Maybach ile ilişkili)

| Yetenek | Dosya | Durum / sınır |
| :--- | :--- | :--- |
| ddt4all proje/ECU motoru | `oem.rs`, `ddt4all_ecu.rs` | 6 Mercedes/Daimler projesi `OemGroup::Mercedes`; 724 tekil bağlı ECU JSON; `ImportedTransport` + `UdsClient` simülatörü |
| Statik marka paketi | `brands.rs` | `mercedes` paketi mevcut (simülasyon profili; gerçek DID/rutin değil); `smart`/`maybach` paketi yok |
| VIN / WMI | `vin.rs` | Mercedes-Benz `WDD/WDB/WDC/WDF/W1K/W1N`; Smart/Maybach WMI yok |
| Seed-key | `seedkey.rs` | `daimler-standard` (`DaimlerStandardSecurityAlgo`) mevcut; ECU başına parametre tablosu/diğer varyantlar yok |
| DTC çözümleme | `automotive9.rs`, `dtc_resolver.rs`, `obdex.rs` | Automotive-9'da Mercedes/Smart/Maybach dosyası/eşlemesi yok; resolver `mercedes` ailesi boş; OBDex 9.533 genel kayıt |
| ODX/PDX, DBC, OBDb parser'ları | `odx.rs`, `dbc.rs`, `obdb.rs` | Parser'lar hazır; lokal Mercedes ODX/PDX yok; 1 DBC (16 mesaj/97 sinyal) ve 48 OBDb signalset (699 komut/1.461 sinyal) bu iş paketiyle geldi |
| Rehberli fonksiyon / actuation | `functions.rs`, `actuation.rs` | 21 guided + 10 actuation jenerik sim yolu; Mercedes'e özel çıkarım yok |

---

## 2. Kaynak tablosu (URL / commit / lisans / boyut / lokal yol / gerçek sayılar)

Tüm indirmeler seçmeli ve **commit-pinli** `raw.githubusercontent.com` URL'leriyle yapıldı; repo klonlanmadı,
100 MB üzeri indirme yok, en büyük tek dosya 35.149 B. `data/mercedes/` toplamı **221 dosya / 1.717.111 B
(≈1,64 MiB)**. Lisans dosyaları her kaynağın altına kopyalandı; lisansı olmayan tek kaynak `rnd-ash/openStar`
(5 referans dosyası, lisans dosyası yok; yalnız lokal referans, kod bağımlılığı değil).

### 2.0 Özet ledger

| Kaynak / URL | Commit | Lisans | Boyut / dosya | Lokal yol | Gerçek sayı / tarama katkısı |
| :--- | :--- | :--- | ---: | :--- | :--- |
| [`commaai/opendbc`](https://github.com/commaai/opendbc) | `dfc2b59919384371df3ae7fcd931f86515ea9c77` | MIT | 7.031 B / 2 | `data/mercedes/opendbc/` | 1 DBC → **16 mesaj / 97 sinyal**; `dbc_files=1` |
| [`SenseiIssei/Caruspex`](https://github.com/SenseiIssei/Caruspex) | `2f28b1a41973f5711304e7f7663133d4e21007d7` | MIT | 5.744 B / 3 | `data/mercedes/caruspex/` | 2 CSV (16 ECU satırı, 2 PID satırı) + LICENSE; `caruspex_files=3` |
| [`OBDb`](https://github.com/OBDb) (48 repo) | her repo `main` (tablo §2.3) | CC-BY-SA-4.0 | 1.477.822 B / 190 | `data/mercedes/obdb/<Repo>/` | 48 `default.json` → **699 komut / 1.461 sinyal**; 20 boş signalset; `obdb_repos=48` |
| [`rnd-ash/openStar`](https://github.com/rnd-ash/openStar) | `32f3c7935a501648446ba6058040be49cc4db4b5` | Lisans yok (repo'da LICENSE yok) | 17.700 B / 5 | `data/mercedes/openstar/` | Referans notları + Rust kaynak parçaları; parse edilen veri yok → `other_files` |
| [`kierandrewett/obd`](https://github.com/kierandrewett/obd) | `687ad3ce83259e92373c12cc2b4c72ac44ea2fa1` | MIT | 19.000 B / 2 | `data/mercedes/dtc/kierandrewett/` | `mercedes-benz.json` **325 DTC** |
| [`parhipov/OBDScanner`](https://github.com/parhipov/OBDScanner) | `af1ca44704281e1ff3e2ed84cb55bd92dd9bb996` | MIT | 42.559 B / 4 | `data/mercedes/dtc/parhipov/` | 3 JSON: 14 araç modeli / 10 OBDb komutu / 32 DTC |
| [`vicoMaz/w246-b180cdi-obd`](https://github.com/vicoMaz/w246-b180cdi-obd) | `e0acfe489b3e5cb791bae6f8316ba5e969520c64` | MIT (LICENSE içi; GitHub API `NOASSERTION`) | 36.457 B / 5 | `data/mercedes/w246/` | W246 B 180 CDI (OM607/K9K, SID307/SID310) **92 DID** + 85 Torque Pro satırı + 2 doküman |
| [`Fosinator/nomad-dash`](https://github.com/Fosinator/nomad-dash) | `baff971030fa6dbd0c2d3129384d46c7d7024b16` | Apache-2.0 | 16.002 B / 3 | `data/mercedes/sprinter/nomad-dash/` | `docs/sprinter-w906.md` (W906/NCV3 2015 test vanı notları) + LICENSE/NOTICE |
| [`ttarlov/sprinter-obd-gauge`](https://github.com/ttarlov/sprinter-obd-gauge) | `1d98ae9b6f7a434814b055830e9583a81559cb66` | MIT | 14.656 B / 2 | `data/mercedes/sprinter/ttarlov-gauge/` | `MercedesPidRegistry.kt` (13.587 B; W906 7G-Tronic PID/KWP2000 registry) + LICENSE |
| [`Infiltrator-Projects/MBLink`](https://github.com/Infiltrator-Projects/MBLink) | `da29ee679d1267de581402262b963b437679ea58` | GPL-3.0 | 80.140 B / 5 | `data/mercedes/mblink/` | `did-lab.json` 36 giriş, `mbsdk-signal-catalog.json` 32 giriş, `public-github-sources.json` 15 repo + 1 doküman + LICENSE |
| **Toplam** | | | **1.717.111 B / 221** | `data/mercedes/` | `dbc_files=1`, `caruspex_files=3`, `obdb_repos=48`, `dtc_files=4`, `other_files=165` |

İncelenip **indirilmeyen** adaylar: `dalathegreat/Battery-Emulator` (GPL-3.0, main `fa587267c16976ebf477fdbf35f504a378abf7c2`; yalnız `CMP-SMART-CAR-BATTERY.*` = Stellantis CMP Smart Car bataryası, Smart markası değil → atlandı), `HaulLogic/obd2-core` (main `8470fdc625f94b503b8db6d989bd89df8ca91c49`; API `NOASSERTION`, repoda `LICENSE-APACHE` + `LICENSE-MIT`; ağaçta Mercedes/Smart dosyası yok, yalnız Chevy/Ford/RAM/generic spec'ler), `Libre-Diagnosctic/libre-automotive-diagnostic` (AGPL-3.0, main `9c391ea5abf308b0691b60d647d1f30c02835235`; `HardwareSocketCAN` C kodu + Android uygulaması, Mercedes veri dosyası yok). Bu üç kaynaktan dosya alınmadı (`0 B`).

### 2.1 `commaai/opendbc` — MIT · `dfc2b59919384371df3ae7fcd931f86515ea9c77`

Ağaç taramasında Mercedes/Smart/Daimler adlı tek DBC bulundu; `opendbc/car/mercedes/*` Python kaynakları veri
değil kod olduğu için indirilmedi. Lokal: `data/mercedes/opendbc/{mercedes_benz_e350_2010.dbc,LICENSE}`.

| Upstream path | Lokal yol | Boyut (B) | Parse (mesaj / sinyal) |
| :--- | :--- | ---: | ---: |
| `opendbc/dbc/mercedes_benz_e350_2010.dbc` | `data/mercedes/opendbc/mercedes_benz_e350_2010.dbc` | 5.972 | 16 / 97 |
| `LICENSE` | `data/mercedes/opendbc/LICENSE` | 1.059 | — (MIT) |

### 2.2 `SenseiIssei/Caruspex` — MIT · `2f28b1a41973f5711304e7f7663133d4e21007d7`

`data/ecus/*`, `data/pids/*`, `data/dtc/*` ağaç taramasında Mercedes/Smart/Daimler/Maybach eşleşmeleri:
`data/ecus/mercedes.csv`, `data/pids/mercedes-sprinter-w906.csv`; `data/dtc/` altında yalnız `uncertain.md`
(CSV yok). `data/shapes/world_mercedes.csv` (48.661 B) ve `data/vehicles/world_mercedes.csv` (28.022 B)
upstream'de var; istenen `ecus/pids/dtc` kapsamı dışında olduğu için indirilmedi (not olarak kayıtlı).

| Upstream path | Lokal yol | Boyut (B) | Veri satırı |
| :--- | :--- | ---: | ---: |
| `LICENSE` | `data/mercedes/caruspex/LICENSE` | 1.068 | — |
| `data/ecus/mercedes.csv` | `data/mercedes/caruspex/data/ecus/mercedes.csv` | 3.079 | 16 (yorumlar hariç; Mercedes + smart kontrol ünitesi adres listesi) |
| `data/pids/mercedes-sprinter-w906.csv` | `data/mercedes/caruspex/data/pids/mercedes-sprinter-w906.csv` | 1.597 | 2 (yorumlar hariç; W906 7G-Tronic yağ sıcaklığı kaydı) |

### 2.3 OBDb organizasyonu — CC-BY-SA-4.0 · 48 repo · 190 dosya / 1.477.822 B

`orgs/OBDb/repos?per_page=100&page=1..10` (954 repo) tarandı; Mercedes/Benz/Smart/Daimler/Maybach eşleşen
**48 repo** indirildi. Her repoda `signalsets/v3/default.json`, `README.md`, `LICENSE` (20.145 B CC-BY-SA 4.0)
ve varsa `generations.yaml` alındı; `Mercedes-Benz` ve `smart` kök repolarında `generations.yaml` yoktur
(46 dosya). 20 repo **boş signalset** (`{"notice":…,"commands":[]}`, 381 B) içeriyor; kalan 28 repo
699 komut / 1.461 sinyal veriyor. Hiçbir dosya 2 MB sınırını aşmadı (en büyük `smart` signalset 86.045 B).
Lokal kök: `data/mercedes/obdb/<Repo>/`. Tam SHA'lar aşağıdaki tabloda; URL biçimi
`https://raw.githubusercontent.com/OBDb/<Repo>/<sha>/<path>`.

| Repo (upstream URL: `https://github.com/OBDb/<Repo>`) | Commit (`main`) | Toplam B | `default.json` B | `generations.yaml` B | Komut / sinyal |
| :--- | :--- | ---: | ---: | ---: | ---: |
| [`Mercedes-Benz-EQS-Class-Sedan`](https://github.com/OBDb/Mercedes-Benz-EQS-Class-Sedan) | `68314387aaafd3354afa23d46b00452629a7ae83` | 25.367 | 381 | 2.958 | 0 / 0 |
| [`Mercedes-Benz-S-Class`](https://github.com/OBDb/Mercedes-Benz-S-Class) | `40990210895fad3ae9b3c998f9db7899ddf8b152` | 32.264 | 9.572 | 1.668 | 25 / 36 |
| [`Smart-Smart-1`](https://github.com/OBDb/Smart-Smart-1) | `1aaa38f50b1a075bcf7c4eb10975c9850aef2434` | 23.765 | 381 | 1.419 | 0 / 0 |
| [`Mercedes-Benz-E180`](https://github.com/OBDb/Mercedes-Benz-E180) | `0c22de704f29ed7756e8e71fa595551928da33c0` | 23.200 | 381 | 824 | 0 / 0 |
| [`Mercedes-Benz-GLA250`](https://github.com/OBDb/Mercedes-Benz-GLA250) | `aba1c412d7e468bfc4f33d233782bf187dccab0e` | 24.330 | 381 | 1.945 | 0 / 0 |
| [`smart-fortwo`](https://github.com/OBDb/smart-fortwo) | `8c81dab69903b269f26e14a9030d5c8f09350a3b` | 93.731 | 65.631 | 6.123 | 84 / 333 |
| [`Mercedes-Benz-C-Class`](https://github.com/OBDb/Mercedes-Benz-C-Class) | `e99980ed005d96eba3e2d44537dbbe24e8f6f95f` | 31.140 | 8.960 | 1.031 | 18 / 30 |
| [`Mercedes-Benz-C200d`](https://github.com/OBDb/Mercedes-Benz-C200d) | `93a48676beb45bf6347330924ffa871d86ff1880` | 23.421 | 381 | 1.042 | 0 / 0 |
| [`Mercedes-Benz-G-Class`](https://github.com/OBDb/Mercedes-Benz-G-Class) | `88bd821fdd2fca0eef640d5b7d79c5f72bbd7e04` | 41.811 | 10.986 | 8.836 | 26 / 40 |
| [`Mercedes-Benz-GLB-250`](https://github.com/OBDb/Mercedes-Benz-GLB-250) | `f937c57492124a4ddd3320c5a6f7e5e6c5e5b447` | 33.601 | 10.386 | 1.211 | 28 / 39 |
| [`Mercedes-Benz-CLA-Class`](https://github.com/OBDb/Mercedes-Benz-CLA-Class) | `9d91c3d893a1c7bdefb31b67c4cd6749dfb76885` | 23.802 | 381 | 1.411 | 0 / 0 |
| [`Mercedes-Benz-E-Class`](https://github.com/OBDb/Mercedes-Benz-E-Class) | `7aab5c5f6dc7831d22e2e7970386986f836cf3a9` | 33.672 | 9.307 | 2.361 | 19 / 31 |
| [`Mercedes-Benz-A-200`](https://github.com/OBDb/Mercedes-Benz-A-200) | `064d1731b75b68b8905fbceddb56a09c2f44fbdb` | 35.896 | 10.692 | 3.206 | 28 / 39 |
| [`Mercedes-Benz-C-180`](https://github.com/OBDb/Mercedes-Benz-C-180) | `9d28900a7a2960da020a52410db638a73376b69a` | 23.966 | 381 | 1.590 | 0 / 0 |
| [`Mercedes-Benz-AMG-GT`](https://github.com/OBDb/Mercedes-Benz-AMG-GT) | `742f9d173fb1f2b2da265f5328608ad64362cec8` | 24.819 | 381 | 2.437 | 0 / 0 |
| [`Mercedes-Benz-AMG-A-45`](https://github.com/OBDb/Mercedes-Benz-AMG-A-45) | `11e771ff88f09c7d292783775b8efaa12b5d3a65` | 33.822 | 10.419 | 1.399 | 28 / 39 |
| [`Mercedes-Benz-A-220`](https://github.com/OBDb/Mercedes-Benz-A-220) | `0ccf8dfd89d54fb9f2632e3d558dc819905d9bc3` | 23.405 | 381 | 784 | 0 / 0 |
| [`Mercedes-Benz-Ml63`](https://github.com/OBDb/Mercedes-Benz-Ml63) | `d84eea0ae9121a689cf40b1e811ababad070eb95` | 24.033 | 381 | 1.480 | 0 / 0 |
| [`Mercedes-Benz-A-180`](https://github.com/OBDb/Mercedes-Benz-A-180) | `c86ced2cfe0aed66c65a3a35938eced8ea4f26ca` | 29.380 | 5.269 | 1.851 | 14 / 18 |
| [`Mercedes-Benz-CLS`](https://github.com/OBDb/Mercedes-Benz-CLS) | `8d77ff155c5b25ed1443426554737a0f1effc724` | 23.672 | 381 | 1.299 | 0 / 0 |
| [`Mercedes-Benz-CLA-200`](https://github.com/OBDb/Mercedes-Benz-CLA-200) | `f19a76336040ed339b95404d105806064729336c` | 34.807 | 10.720 | 2.083 | 28 / 39 |
| [`Mercedes-Benz-GLC-Class`](https://github.com/OBDb/Mercedes-Benz-GLC-Class) | `ff2a22cf03fe2b822c53ba01e2680dce2ff25e23` | 31.515 | 8.217 | 1.288 | 17 / 29 |
| [`Mercedes-Benz-EQB`](https://github.com/OBDb/Mercedes-Benz-EQB) | `1a0742d2b0115c197c6bbc45bc9a3eaf05b3bbcb` | 36.933 | 14.338 | 603 | 37 / 55 |
| [`Mercedes-Benz-EQE`](https://github.com/OBDb/Mercedes-Benz-EQE) | `e7436499279f3a0ac51bfb06379a4c234977415a` | 22.974 | 381 | 601 | 0 / 0 |
| [`Mercedes-Benz`](https://github.com/OBDb/Mercedes-Benz) | `371e2ee10f900cf0aa9183e107c1c204343957cc` | 31.349 | 6.919 | — | 11 / 27 |
| [`smart`](https://github.com/OBDb/smart) | `8c29a817230f33f17f5f319c402f1e76075a7fdc` | 110.249 | 86.045 | — | 122 / 418 |
| [`Mercedes-Benz-EQS`](https://github.com/OBDb/Mercedes-Benz-EQS) | `296fdd110ba7e1c8493387a4e9083ef6f2f1b30b` | 23.829 | 381 | 1.456 | 0 / 0 |
| [`Mercedes-Benz-EQA`](https://github.com/OBDb/Mercedes-Benz-EQA) | `277b4d3a192097c8302e75a245cfbb1cb8707f9b` | 35.199 | 11.537 | 1.316 | 32 / 43 |
| [`Mercedes-Benz-CLK-Class`](https://github.com/OBDb/Mercedes-Benz-CLK-Class) | `4736675c2f4448e708b0531adce1623403d5a43c` | 29.758 | 7.336 | 412 | 14 / 26 |
| [`Mercedes-Benz-M-Class`](https://github.com/OBDb/Mercedes-Benz-M-Class) | `6525e52a4a4ee26de428444d805baa94ad187453` | 27.371 | 4.852 | 515 | 12 / 16 |
| [`Mercedes-Benz-SLC-Class`](https://github.com/OBDb/Mercedes-Benz-SLC-Class) | `b7538abcb858724d946b73ff683c947535d8079f` | 27.127 | 4.868 | 249 | 12 / 16 |
| [`Mercedes-Benz-GLA-Class`](https://github.com/OBDb/Mercedes-Benz-GLA-Class) | `d37f566782b78a8f34686ab837211dca585880eb` | 27.268 | 4.868 | 390 | 12 / 16 |
| [`Mercedes-Benz-SLK-Class`](https://github.com/OBDb/Mercedes-Benz-SLK-Class) | `73e44b02806a3fc7379d9118ebc6c0f56b77fc13` | 27.265 | 4.677 | 578 | 12 / 16 |
| [`Mercedes-Benz-B-Class`](https://github.com/OBDb/Mercedes-Benz-B-Class) | `537b5d0359f008a27649f0ef15e9092a2afbe930` | 27.243 | 4.665 | 574 | 12 / 16 |
| [`Mercedes-Benz-Viano`](https://github.com/OBDb/Mercedes-Benz-Viano) | `ba8c3e9d6bf59041b50f9417f752c85c4bffe241` | 26.892 | 4.649 | 245 | 12 / 16 |
| [`Mercedes-Benz-SL-Class`](https://github.com/OBDb/Mercedes-Benz-SL-Class) | `1abdda339fdd7f3facd5a1c0e19c0dfbe2eaf82d` | 27.096 | 4.601 | 488 | 12 / 16 |
| [`Mercedes-Benz-GLK-Class`](https://github.com/OBDb/Mercedes-Benz-GLK-Class) | `8e76a11125ab13f76a6238a119184d7307815a10` | 27.016 | 4.778 | 228 | 12 / 16 |
| [`smart-forfour`](https://github.com/OBDb/smart-forfour) | `53fb8d02fa07de4d534131aea8ca2ae3264dcf97` | 22.746 | 381 | 385 | 0 / 0 |
| [`Mercedes-Benz-EQV`](https://github.com/OBDb/Mercedes-Benz-EQV) | `9e6f6cb9ecceec3d615383d07ae54c6d14a5cb98` | 27.942 | 5.741 | 209 | 20 / 20 |
| [`Mercedes-Benz-ML-350`](https://github.com/OBDb/Mercedes-Benz-ML-350) | `f2c6fe5133769a1a1ab4ea8682e5adb2c3fb734d` | 27.006 | 4.649 | 356 | 12 / 16 |
| [`Mercedes-Benz-CL-Class`](https://github.com/OBDb/Mercedes-Benz-CL-Class) | `eb1a9f08219f004d738676f4595fffc42a765ae6` | 26.831 | 4.601 | 223 | 12 / 16 |
| [`Mercedes-Benz-GLE-Class`](https://github.com/OBDb/Mercedes-Benz-GLE-Class) | `0b13f36c8c0cd88b08837f39f40c09bdbda09c39` | 33.658 | 11.085 | 563 | 28 / 39 |
| [`Mercedes-Benz-Sprinter`](https://github.com/OBDb/Mercedes-Benz-Sprinter) | `1971f4b4f8a2e55d8d6aab790199f35c84504288` | 22.900 | 381 | 512 | 0 / 0 |
| [`Mercedes-Benz-Vito`](https://github.com/OBDb/Mercedes-Benz-Vito) | `cb88636df602c1e6d8d2355cfa03b47eb58d7a3b` | 22.845 | 381 | 469 | 0 / 0 |
| [`Mercedes-Benz-GL-Class`](https://github.com/OBDb/Mercedes-Benz-GL-Class) | `d51d1ada466da040c9c0afb8e02d7227d054a0bb` | 22.825 | 381 | 437 | 0 / 0 |
| [`smart-1`](https://github.com/OBDb/smart-1) | `2d98dd4a14f8755e26058483b490a249fa4b732a` | 22.595 | 381 | 251 | 0 / 0 |
| [`Mercedes-Benz-GLS-Class`](https://github.com/OBDb/Mercedes-Benz-GLS-Class) | `86543cfe85c7e7e0c2527f0e0d6bd7c63a77455c` | 22.867 | 381 | 476 | 0 / 0 |
| [`smart-5`](https://github.com/OBDb/smart-5) | `f9959525a2d48510c21c08008a62d65b02308543` | 22.619 | 381 | 273 | 0 / 0 |

Toplam: 48 repo, 190 dosya, **1.477.822 B**; `default.json` toplamı 357.988 B; `LICENSE` 48×20.145 = 966.960 B;
`README.md` 92.819 B; `generations.yaml` 60.055 B. En yoğun signalset `smart` (122 komut / 418 sinyal) ve
`smart-fortwo` (84 / 333); 20 repo boş: `Mercedes-Benz-EQS-Class-Sedan`, `Smart-Smart-1`, `Mercedes-Benz-E180`,
`Mercedes-Benz-GLA250`, `Mercedes-Benz-C200d`, `Mercedes-Benz-CLA-Class`, `Mercedes-Benz-C-180`,
`Mercedes-Benz-AMG-GT`, `Mercedes-Benz-A-220`, `Mercedes-Benz-Ml63`, `Mercedes-Benz-CLS`,
`Mercedes-Benz-EQE`, `Mercedes-Benz-EQS`, `smart-forfour`, `Mercedes-Benz-Sprinter`, `Mercedes-Benz-Vito`,
`Mercedes-Benz-GL-Class`, `smart-1`, `Mercedes-Benz-GLS-Class`, `smart-5`. Boş signalsetler
`ObdbFile::parse` ile 0 komut/0 sinyal olarak sayılır.

### 2.4 `rnd-ash/openStar` — lisans yok · commit `32f3c7935a501648446ba6058040be49cc4db4b5`

Repo kökünde LICENSE yoktur (GitHub API lisansı boş; README "Xentry/DAS dosyaları yeniden dağıtılmaz" diyor).
Yalnız küçük referans dosyaları alındı; çalıştırılabilir kod bağımlılığı değildir, DAS/Xentry ikilileri
indirilmedi. Lokal: `data/mercedes/openstar/` (5 dosya / 17.700 B) — scanner'da `other_files`.

| Upstream path | Lokal yol | Boyut (B) |
| :--- | :--- | ---: |
| `README.md` | `data/mercedes/openstar/README.md` | 2.241 |
| `DaimlerBugs.md` | `data/mercedes/openstar/DaimlerBugs.md` | 1.286 |
| `diagnostics/src/ecu_suppliers.rs` | `data/mercedes/openstar/diagnostics/src/ecu_suppliers.rs` | 7.536 |
| `filehandler/src/DAS/thesaur.rs` | `data/mercedes/openstar/filehandler/src/DAS/thesaur.rs` | 5.871 |
| `filehandler/src/ini.rs` | `data/mercedes/openstar/filehandler/src/ini.rs` | 766 |

### 2.5 DTC JSON sağlayıcıları + topluluk PID/DID dosyaları

| Sağlayıcı / repo | Commit | Lisans | Lokal dosyalar (B) | İçerik / sayı |
| :--- | :--- | :--- | :--- | :--- |
| [`kierandrewett/obd`](https://github.com/kierandrewett/obd) | `687ad3ce83259e92373c12cc2b4c72ac44ea2fa1` | MIT | `dtc/kierandrewett/mercedes-benz.json` 17.929; `LICENSE` 1.071 | **325** DTC kodu (B1000, B1004, B1056, …) düz `{code: description}`; "Mercedes-Benz" sözlüğü |
| [`parhipov/OBDScanner`](https://github.com/parhipov/OBDScanner) | `af1ca44704281e1ff3e2ed84cb55bd92dd9bb996` | MIT | `dtc/parhipov/mercedes.json` 30.149; `mercedes-obdb.json` 6.911; `mercedes-dtc.json` 4.428; `LICENSE` 1.071 | `cars/mercedes.json`: 14 model, 1 komut, 5 özellik; `obdb/mercedes.json`: 10 komut; `dtc/mercedes.json`: 32 kod (`set=mercedes`, kaynak Wal33D dtc-database MIT) |
| [`vicoMaz/w246-b180cdi-obd`](https://github.com/vicoMaz/w246-b180cdi-obd) | `e0acfe489b3e5cb791bae6f8316ba5e969520c64` | MIT | `w246/LICENSE` 2.430; `data/dids.csv` 9.389; `data/torque_pro_w246.csv` 8.367; `docs/fault-codes.md` 2.087; `docs/sensor-map.md` 14.184 | **92 DID** satırı (formül/birim/güven), 85 Torque Pro satırı; W246 B 180 CDI OM607/K9K SID307/SID310; DID `2001` vb. dokümanlarda; kodda gömülü değil |
| [`Fosinator/nomad-dash`](https://github.com/Fosinator/nomad-dash) | `baff971030fa6dbd0c2d3129384d46c7d7024b16` | Apache-2.0 | `sprinter/nomad-dash/LICENSE` 11.358; `NOTICE` 873; `docs/sprinter-w906.md` 3.771 | W906/NCV3 2015 test vanı OBD portu notları (7E0/7E1/7E2 vb. cevap veren birimler, 21 30 vb.); referans |
| [`ttarlov/sprinter-obd-gauge`](https://github.com/ttarlov/sprinter-obd-gauge) | `1d98ae9b6f7a434814b055830e9583a81559cb66` | MIT | `sprinter/ttarlov-gauge/LICENSE` 1.069; `core/protocol/.../MercedesPidRegistry.kt` 13.587 | W906 7G-Tronic sıcaklık PID/KWP2000 kaydı (Kotlin registry; derlenmez, veri referansı) |
| [`Infiltrator-Projects/MBLink`](https://github.com/Infiltrator-Projects/MBLink) | `da29ee679d1267de581402262b963b437679ea58` | GPL-3.0 | `mblink/LICENSE` 35.149; `data/mercedes/did-lab.json` 15.280; `mbsdk-signal-catalog.json` 13.447; `public-github-sources.json` 5.588; `docs/MERCEDES-ME-DATA-IDS.md` 10.676 | `did-lab.json` 36 DID adayı (örn. `mercedes.om651.electrical.battery_voltage`, DID `0x2007`); `mbsdk-signal-catalog.json` 32 giriş (kaynak `mercedes-benz/MBSDK-CarKit-iOS`, backend semantiği; UDS DID değil uyarısı); `public-github-sources.json` 15 repo + lisansları; doküman |

Not: MBLink dosyaları GPL-3.0 repo altında lokal araştırma verisidir; MBLink'in `mbsdk-signal-catalog.json`
içeriği ilk taraf `mercedes-benz/MBSDK-CarKit-iOS` (public GitHub) semantik anahtarlarına dayanır ve
"backend keys are not UDS DIDs" politikası taşır. Hiçbiri koda gömülmedi; yalnız yerel kaynak envanteri.

### 2.6 `scan_mercedes_dir("../../data/mercedes")` gerçek çıktısı

```json
{"root":"../../data/mercedes","dbc_files":1,"dbc_messages":16,"dbc_signals":97,"caruspex_files":3,"obdb_repos":48,"obdb_commands":699,"obdb_signals":1461,"dtc_files":4,"other_files":165}
```

Kırılım (221 dosya):
- `dbc_files=1`: `opendbc/mercedes_benz_e350_2010.dbc` → 16 mesaj / 97 sinyal.
- `caruspex_files=3`: Caruspex altındaki 3 dosya (LICENSE + 2 CSV; LICENSE de caruspex sayacına girer).
- `obdb_repos=48`: 48 `default.json`; 20 boş; toplam 699 komut / 1.461 sinyal.
- `dtc_files=4`: `dtc/kierandrewett/mercedes-benz.json` + `dtc/parhipov/{mercedes,mercedes-obdb,mercedes-dtc}.json`.
- `other_files=165`: OBDb README 48 + LICENSE 48 + generations.yaml 46 (=142); opendbc LICENSE 1; DTC LICENSE 2;
  openstar 5; w246 5; sprinter 5 (nomad-dash 3 + ttarlov 2); mblink 5 → 142+1+2+5+5+5+5 = **165**.

### 2.7 İkinci tur arama notları

- `gh api search/repositories?q=mercedes+obd` ve `q=mercedes+dtc` taramaları yapıldı; adaylar:
  - `vicoMaz/w246-b180cdi-obd` (MIT, 307 KB) → §2.5'teki 5 dosya alındı (W246 B-Class için tek somut DID kaynağı).
  - `Fosinator/nomad-dash` (Apache-2.0, 553 KB) ve `ttarlov/sprinter-obd-gauge` (MIT, 6.8 MB) → Sprinter W906
    veri/notları seçmeli alındı (Caruspex `mercedes-sprinter-w906.csv` notlarında zaten referans).
  - `Infiltrator-Projects/MBLink` (GPL-3.0, 9.2 MB) → `data/mercedes/did-lab.json`, `mbsdk-signal-catalog.json`,
    `public-github-sources.json` seçmeli alındı; repo'nun geri kalanı (uygulama/derleme) indirilmedi.
  - `Xplatforms/mbseedkey` (GPL-3.0, 77 KB, commit `4b2cefec4f2f7fdc7bb8549767779f79eb298f36`) — C++/QML seed-key
    hesaplayıcı; **indirilmedi**, seed-key gap'i için gelecek tur adayı (algoritma kodu; tablo değil).
  - `rnd-ash/mercedes-hacking-docs` (lisans yok, commit `305e836c210e6971bff9752de0045e6fcd54a46e`) — markdown
    bölümleri + büyük görseller; lisans belirsizliği ve boyut nedeniyle indirilmedi; doküman adayı.
  - `Wal33D/Teensy40_OBDII_simulator` (MIT, 2.3 MB), `WrenchTime/WiCAN_W906` (GPL-3.0, 15 MB),
    `Infiltrator-Projects/MBLink` dışı `maxhayim/OMOBD` (NOASSERTION/preOBD noncommercial),
    `lepotane/T-CAN485-CANLogger` (lisans yok, 37 KB), `edonjsh/w212-logger` (lisans yok, 6 KB) — veri
    çıkarımı sınırlı/lisans riskli; indirilmedi, not olarak kayıtlı.
  - `ReneNulschDE/mbapi2020`, `xraver/mercedes_me_api`, `ngocjohn/vehicle-info-card` — bulut/Home Assistant
    entegrasyonları; OBD/UDS verisi yok → kapsam dışı.
- Upstream ddt4all (`cedricp/ddt4all`) proje listesinde başka Mercedes/Smart kodu yok; lokal `projects.json`
  185 anahtarın tamamı tarandı, Mercedes/Daimler grubu yalnız 6 proje (EDISON, VS10, VS11, W176, W205, X60B).
- Xentry/DAS kapalı kaynak ikilileri ve `ediabaslib` (GPL-3.0, 144 MB) bu turda indirilmedi; ODX/PDX,
  ddt4all uyumlu ECU JSON ve DTC sözlüğü için kullanıcı deep-search promptu §5'te.

---

## 3. Entegrasyon: `oem_mercedes.rs` API

### 3.1 Katalog ve sorgulama

- `MercedesTier::{A,B}` + `as_str()` (`"A"`/`"B"`).
- `MercedesModel { id, brand, model, years, platform, project_codes, tier }`; `MERCEDES_MODELS` (22).
- `tier_a_models() -> Vec<&'static MercedesModel>` (11), `tier_b_models()` (11),
  `models_by_brand(brand)` (`mercedes-benz` 19, `smart` 1, `maybach` 2; case-insensitive),
  `model_by_id(id)`, `model_for_query(q)` (id veya ddt4all kodu; `W176`→A-Class, `W205`→C-Class,
  `VS10`/`VS11`→Citan, `EDISON`→Smart 453, `X60B`→X60B/Andrew; case-insensitive/trim).

### 3.2 Coverage ve simülatör doğrulama

- `MercedesCoverage { model_id, brand, model, years, platform, tier, project_codes, linked_projects,
  linked_files, can_slots, doip_slots, missing_codes }` + `to_json()`:
  `missing_codes` yalnız boş değilse yazılır; `linked_files` modelin tüm proje kodlarına bağlı **tekil**
  dosyaların katalog (`catalog.ecus`) sırasındaki sayısıdır; `linked_projects` dosyası olan proje kodu sayısı;
  `can_slots`/`doip_slots` `project.can`/`project.doip` toplamı.
- `model_coverage(&OemCatalog, &MercedesModel) -> MercedesCoverage`.
- `SimCheck { file, ecu_name, request_name, did: Option<u16>, routine_id: Option<u16>, items, response_len }`
  + `to_json()`: `did`/`routine_id` `"0x2001"` / `"0x0201"` hex string veya `null`.
- `ModelVerification { model_id, brand, model, tier, linked_files, probes, live, routine, error, ok }` + `to_json()`.
- `verify_model(catalog, model, max_probe_files)`:
  - Proje kodları katalog sırasıyla tekil bağlı dosyalara açılır; `max_probe_files.max(1)` dosya problanır.
  - Her dosyada `EcuDatabase::parse_json`: `first_live_request()` → `ImportedTransport` + `UdsClient(Simulation)`
    + `run_service_request(Template)` (`request_id = db.meta.send_id.unwrap_or(0x7E0)`); yanıt `0x62` ile
    başlar ve `items` boş değilse live kabul edilir.
  - Routine: `db.service_requests()` içinde önce `routine_id.is_some()` olan (ve simülatörde güvenle
    sentezlenebilen) istek, yoksa ilk güvenli istek seçilir; `ServiceAction::Start` çalıştırılır; yanıt `0x71`
    ile başlarsa routine kabul edilir.
  - İkisi de bulununca erken durur; eksikse kısa hata: `"no linked ECU files for model"` veya
    `"no live 0x22 or routine 0x31 response verified in N probed file(s) of M linked"` (tek eksikte
    `"no routine 0x31 …"` / `"no live 0x22 …"`). `ok = live.is_some() && routine.is_some() && error.is_none()`.
  - `request_sim_safe`: paylaşılan `ImportedTransport::synth_field`'in 8 bayttan uzun non-ASCII alanda
    panic üretmesini önlemek için bu tür received item'lı istekler atlanır (bkz. §1.2, §4.1).
- `verify_tier_a(catalog, max_probe_files)`: 11 Tier A modeli Tier A sırasıyla doğrular.

### 3.3 Harici kaynak tarayıcı ve rapor

- `MercedesSources { root, dbc_files, dbc_messages, dbc_signals, caruspex_files, obdb_repos, obdb_commands,
  obdb_signals, dtc_files, other_files }` + `to_json()`.
- `scan_mercedes_dir(dir)`: Hyundai/Ford/GM ile aynı kurallar — `*.dbc` → `DbcDatabase::parse` (bozuk dosya
  dosya sayılır, mesaj/sinyal eklemez); `caruspex` dizin bileşeni altındaki diğer dosyalar → `caruspex_files`;
  `obdb` altındaki `default.json` → `obdb_repos` + `ObdbFile::parse` komut/sinyal; `dtc` altındaki `*.json` →
  `dtc_files`; kalanlar → `other_files`. Symlink'li dosyalar izlenir, symlink'li dizinler izlenmez. Eksik,
  okunamayan veya dosya olan `dir` → `Error::Io`.
- `mercedes_report_json(catalog, max_probe_files, sources: Option<&MercedesSources>) -> Json`:
  ```json
  {"models_total":22,"tier_a_total":11,"tier_b_total":11,"linked_models":5,"verified_models":5,
   "brands":[{"brand":"mercedes-benz","models":19,"tier_a":10,"tier_b":9,"linked":4,"verified":4},
             {"brand":"smart","models":1,"tier_a":1,"tier_b":0,"linked":1,"verified":1},
             {"brand":"maybach","models":2,"tier_a":0,"tier_b":2,"linked":0,"verified":0}],
   "models":[{"model_id":"mercedes-benz-a-class","brand":"mercedes-benz", "...":"...",
              "verification":{"model_id":"...","tier":"A","linked_files":16,"probes":3,
              "live":{"file":"...","did":"0x2000"},"routine":{"routine_id":"0x0000"},"error":null,"ok":true}}],
   "sources":{...}}
  ```
  (Örnek kısaltılmıştır; gerçek smoke değerleri §3.4/§3.5'tedir.)
- `mercedes_dtc_lookup(auto9, code)`: `["mercedes","mercedes-benz","smart","maybach"]` → `brand_manufacturers`
  → `lookup_named`; çift `(manufacturer, description)` dedupe; bugün boş.

### 3.4 Gerçek smoke çıktısı (özet)

`real_data_mercedes_smoke`: `cache_hit=true manifest_present=true manifest_entries=5673 ecus=5673
projects_total=185`; 6 Mercedes/Daimler projesi 6/6 bağlı; 724 tekil dosya; harness:
`tier_a: total=11 linked=4 verified=4`; `real verify ok models=5 of 5 code-owning models`;
`report: models_total=22 tier_a_total=11 tier_b_total=11 linked_models=5 verified_models=5`;
`sources: {"root":"../../data/mercedes","dbc_files":1,"dbc_messages":16,"dbc_signals":97,"caruspex_files":3,
"obdb_repos":48,"obdb_commands":699,"obdb_signals":1461,"dtc_files":4,"other_files":165}`.

### 3.5 Ana ajan CLI entegrasyonu (`oem-mercedes`)

Önerilen akış (`main.rs` sizin tarafınızda; biz değiştirmedik):
```text
oem-mercedes <oem_dir> [all|model_id|code] [mercedes_data_dir]
```
- `OemCatalog::load(oem_dir, cache)` yükle; `query == "all"` → `mercedes_report_json(&catalog, 48, sources.as_ref())`;
  aksi halde `model_for_query(query)` → `model_coverage(&catalog, model)` + `verify_model(&catalog, model, 48)`
  (veya `model_for_query` başarısızsa hata); `mercedes_data_dir` verilmişse `scan_mercedes_dir(dir)` ile
  `sources` üret (eksik/verilmemişse `None`; `Error::Io` mesajını CLI'da kullanıcıya göster).
- `mercedes_report_json` tüm 22 modeli gezer; kod sahibi olmayan 17 model için `verify_model` anında
  `"no linked ECU files for model"` döner (dosya okumaz). `max_probe_files` için 48 önerilir (gerçek smoke ile aynı).
- DTC lookup için `Auto9Db::from_dir("data/automotive9")` + `mercedes_dtc_lookup(&auto9, code)` (bugün boş).

### 3.6 Gerçek coverage + doğrulama tablosu (6/6 proje, 5/5 kod sahibi model `ok=true`)

**Proje bazında (ham):**

| Proje | Kod | Grup | CAN / DoIP | Bağlı dosya | Manifest |
| :--- | :--- | :--- | ---: | ---: | :--- |
| `[EDISON] - Daimler Smart` | `EDISON` | Mercedes | 143 / 0 | 28 | 17 + 11 token |
| `[VS10] - Daimler Citan` | `VS10` | Mercedes | 143 / 0 | 19 | 6 + 13 token |
| `[VS11] - Daimler Citan II` | `VS11` | Mercedes | 134 / 0 | 529 | 529 |
| `[W176] - Daimler w176` | `W176` | Mercedes | 143 / 0 | 16 | 16 |
| `[W205] - Daimler w205` | `W205` | Mercedes | 143 / 0 | 4 | 4 |
| `[X60B] - Daimler Andrew` | `X60B` | Mercedes | 144 / 0 | 141 | 141 |
| **Toplam** | 6 kod | | 850 / 0 | **737 atama / 724 tekil** | 713 manifest + token |

**Kod sahibi modeller (kapsama + simülatör, `verify_model(&catalog, model, 48)`):**

| Model (`id`) | Tier | Kodlar | linked_projects | linked_files | CAN / DoIP | Prob | Live kanıtı (dosya · istek · DID) | Routine kanıtı (dosya · istek · ID) | ok |
| :--- | :---: | :--- | ---: | ---: | ---: | ---: | :--- | :--- | :---: |
| A-Class (`mercedes-benz-a-class`) | A | `W176` | 1 | 16 | 143 / 0 | 3 | `SID307_00FD_A00_V01_20140522T150659.json` · DataRead.DIDs supported in range [$2001 - $2020] · **0x2000** | `SID307_00FD_A00_V01_20140522T150659.json` · RoutineControl · **0x0000** | ✅ |
| C-Class (`mercedes-benz-c-class`) | A | `W205` | 1 | 4 | 143 / 0 | 2 | `EDC17C42_1711_100_v01_20110427T120231.json` · DataRead.DIDs supported in range [$2C21 - $2C40] · **0x2C20** | `EDC17C42_1711_100_v01_20110427T120231.json` · RoutineControl · **0x0000** | ✅ |
| Citan / Citan II (`mercedes-benz-citan`) | A | `VS10`, `VS11` | 2 | 548 | 277 / 0 | 10 | `AAM_Gen2_V1.6_20210112T142102.json` · DataRead.diagnosticVersion · **0xF1A0** | `ADAS_ECU_C1A_SW4.0_SW5.3_20210316T161119.json` · RoutineControl.Status_FOTA_Reset · **0x055F** | ✅ |
| Smart 453 / ForFour (`smart-453`) | A | `EDISON` | 1 | 28 | 143 / 0 | 16 | `Cluster_X07ph2_EV_V1.4_20210126T155457_20210202T184400.json` · DataRead.L2Displayed1_CF · **0x0314** | `HU453_00.00.75.ddt_20210614T175836.json` · TestPictureRVC Start · **0x0301** | ✅ |
| Daimler X60B / Andrew (`mercedes-benz-x60b-andrew`) | B | `X60B` | 1 | 141 | 144 / 0 | 4 | `ASBMDB470_Variant_Diag_000001_1.0.2.ddt_20170301T120707.json` · DataRead.Active Diagnostic Information Read · **0xF100** | `CPC_NG470_00.01.14_NG470_Appl_001.ddt_20170718T145113.json` · PNM_BSBFltReset · **0x0350** | ✅ |

Not: Yukarıdaki tüm dosya/istek/DID/routine değerleri lokal ddt4all ECU JSON'larından çalışma anında
okunmuştur; katalogda/raporda gömülü değildir. `smart-453` routine'i `HU453_00.00.75.ddt` içindeki ilk
routine isteği (`Smart ECNR Parameter Hash Check Start`, 20 baytlık `configuration hash.r`) motor panic'i
nedeniyle atlanınca aynı dosyadaki bir sonraki güvenli routine isteği `TestPictureRVC Start` (ID `0x0301`)
seçilmiştir; `probes=16` bu atlamalar dahil dosya prob sayısıdır. `X60B` için 141 dosya içinden 4 probda
çözülmüştür.

**ddt4all projesi olmayan / bağlı dosyası olmayan modeller (17 model — kapsama gap'i):**

| Model (`id`) | Tier | Kodlar | linked_files | Durum |
| :--- | :---: | :--- | ---: | :--- |
| `mercedes-benz-b-class` | A | — | 0 | ECU JSON/ODX/PDX yok; W246 için topluluk DID kaynağı `data/mercedes/w246/` (92 DID) var |
| `mercedes-benz-e-class` | A | — | 0 | ECU JSON/ODX/PDX yok; OBDb 31 sinyal (19 komut) var |
| `mercedes-benz-cla` | A | — | 0 | ECU JSON/ODX/PDX yok; OBDb CLA-Class boş, CLA-200 39 sinyal |
| `mercedes-benz-gla` | A | — | 0 | ECU JSON/ODX/PDX yok; OBDb GLA-Class 16 sinyal |
| `mercedes-benz-glb` | A | — | 0 | ECU JSON/ODX/PDX yok; OBDb GLB-250 39 sinyal |
| `mercedes-benz-glc` | A | — | 0 | ECU JSON/ODX/PDX yok; OBDb GLC-Class 29 sinyal |
| `mercedes-benz-vito-sprinter` | A | — | 0 | ECU JSON/ODX/PDX yok; W906 Sprinter notları/PID registry var; OBDb Sprinter/Vito boş |
| `mercedes-benz-eqa` | B | — | 0 | ECU JSON/ODX/PDX yok; OBDb 43 sinyal |
| `mercedes-benz-eqb` | B | — | 0 | ECU JSON/ODX/PDX yok; OBDb 55 sinyal |
| `mercedes-benz-eqc` | B | — | 0 | ECU JSON/ODX/PDX yok; OBDb yok |
| `mercedes-benz-eqe` | B | — | 0 | ECU JSON/ODX/PDX yok; OBDb boş |
| `mercedes-benz-eqs` | B | — | 0 | ECU JSON/ODX/PDX yok; OBDb boş |
| `mercedes-benz-eqv` | B | — | 0 | ECU JSON/ODX/PDX yok; OBDb 20 sinyal |
| `mercedes-benz-g-class` | B | — | 0 | ECU JSON/ODX/PDX yok; OBDb 40 sinyal |
| `mercedes-benz-v-class` | B | — | 0 | ECU JSON/ODX/PDX yok; OBDb yok |
| `maybach-s-class` | B | — | 0 | ECU JSON/ODX/PDX yok; OBDb S-Class 36 sinyal (Maybach özel değil) |
| `maybach-gls` | B | — | 0 | ECU JSON/ODX/PDX yok; OBDb GLS boş |

---

## 4. Eksikler (gap list) ve entegrasyon uyarıları

### 4.1 Kritik içerik eksikleri

- **ECU JSON / ODX / PDX yokluğu (17/22 model, `BLOCKED-USER-SEARCH`):** W177 (A-Class yeni nesil ayrı proje
  yok; W176 projesi A-Class'ı temsil ediyor), W246/W247 B-Class, W206 C-Class, W212/W213 E-Class, CLA C117/C118,
  GLA X156/H247, GLB X247, GLC X253/X254, Vito/Sprinter W447/W906/W907, EQA/EQB/EQC/EQE/EQS/EQV, G-Class
  W463/W465, V-Class W447, Maybach S-Class/GLS için ddt4all uyumlu ECU JSON/XML ve ODX/PDX yok. Smart 453
  `EDISON` projesiyle 28 dosya ile temsil ediliyor; ancak Smart 453/ForFour'un tüm motor/EV varyantları ve
  ODX/PDX'i yoktur. `X60B` projesi "Daimler Andrew" adıyla Tier B'de; gerçek model kimliği belirsiz.
- **DTC sözlüğü yokluğu (`BLOCKED-USER-SEARCH`):** `data/automotive9/` içinde Mercedes-Benz/Smart/Maybach
  dosyası yok, `brand_manufacturers` eşlemesi yok; `mercedes_dtc_lookup` bugün daima boş. Yerel topluluk DTC
  JSON'ları (kierandrewett 325, parhipov 32) yalnız `data/mercedes/dtc/` altında; Automotive-9'a bağlı değil.
  OBDex 9.533 genel kayıt marka bağımsız.
- **Seed-key tabloları yokluğu:** `seedkey.rs` içinde `daimler-standard` algoritması var; ancak ECU başına
  seed-key başlangıç değerleri/parametre tablosu ve diğer Daimler varyantları yok. `Xplatforms/mbseedkey`
  (GPL-3.0) ikinci tur adayı; indirilmedi.
- **Gerçek araç doğrulaması (`BLOCKED-HARDWARE`):** Fiziksel adaptör/araç olmadığı için gerçek CAN/DoIP
  doğrulaması yapılamadı; tüm doğrulama `ImportedTransport` + `UdsClient` simülatöründedir (rubrik üst sınırı %95).
- **Paylaşılan motor bug'ı (bu modülde workaround):** `ddt4all_ecu.rs::synth_field`, `bytescount > 8` ve
  `bytesascii=false` alanlarda `1u64 << (8*(n-1))` / `raw >> shift` overflow panic'i üretiyor. `verify_model`
  içindeki `request_sim_safe` bu istekleri atlar; kalıcı çözüm paylaşılan `ddt4all_ecu.rs`'de güvenli
  sentez (örn. >8 baytlık non-ASCII alanlar için sıfır/kesme veya u128) olmalıdır.
- **Kapsama istatistikleri:** Tier A 11 modelden yalnız 4'ü bağlı (A, C, Citan, Smart 453); Tier B 11 modelden
  yalnız X60B bağlı; toplam 5/22 bağlı ve 5/5 doğrulanmış. 6 ddt4all projesinin tamamı bağlı (6/6) ve
  proje bazında dosya kapsaması %100'dür.
- **Harici kaynak sınırları:** opendbc 1 DBC; Caruspex 2 CSV + LICENSE (DTC CSV yok); OBDb 48 repo ama
  20'si boş (699 komut/1.461 sinyal); openStar lisanssız ve veri değil referans; MBLink GPL-3.0 araştırma
  kataloğu; W246 kaynağı tek motor (OM607/K9K) kapsıyor; Sprinter kaynakları W906/NCV3 odaklı.

### 4.2 Önerilen sıradaki adımlar (küçük, izole)

1. `ddt4all_ecu.rs::synth_field` güvenli geniş alan sentezi (paylaşılan dosya — ana ajan/ilgili oturum).
2. W246/W247, W212/W213, W205/W206, W177, GLC/GLE/GLS için topluluk ddt4all ECU JSON'ları veya ODX/PDX
   dosyalarının kullanıcı deep-search (§5) ile toplanması; `OemCatalog` otomatik bağlayacaktır.
3. Mercedes-Benz/Smart/Maybach DTC sözlüğünün `data/automotive9/MercedesBenz.json` benzeri dosya +
   `brand_manufacturers` eşlemesiyle eklenmesi; `mercedes_dtc_lookup` kod değişmeden dolar.
4. `Xplatforms/mbseedkey` ve Daimler seed-key tablolarının incelenmesi (GPL-3.0 uyumu ile); `daimler-standard`
   dışındaki varyantların `seedkey.rs`'e eklenmesi.
5. Gerçek araç/adaptör ile `verify_model` çıktılarının canlı UDS oturumunda doğrulanması (`BLOCKED-HARDWARE`).

---

## 5. Kullanıcı deep-search prompt'u — `BLOCKED-USER-SEARCH` (PLAN §10.7)

```text
Amaç: OpenLaunch-TR (kişisel, ticari olmayan diyagnostik platform) için OEM veri
derinliğini artırmak. Aşağıdaki marka/model/ECU/veri eksiklerini deep search ile
internette ara ve bulduğun kaynakların URL'lerini, dosya türlerini ve içerik
özetlerini (mümkünse indirilebilir ham dosya/bağlantı) döndür.

Marka grubu: Mercedes-Benz / Smart / Maybach (Daimler)
Öncelikli modeller: A-Class W176/W177 (2012-2025), B-Class W246/W247 (2011-2025),
C-Class W204/W205/W206 (2007-2025), E-Class W212/W213 (2009-2025), CLA C117/C118,
GLA X156/H247, GLB X247, GLC X253/X254 (2013-2025), Vito/Sprinter W906/W447/W907
(2010-2025), Citan W415/W420, Smart 453/ForFour (2014-2024); ikincil: EQA/EQB/EQC/
EQE/EQS/EQV, G-Class W463/W465, V-Class W447, Maybach S-Class/GLS, Daimler X60B/Andrew.
Elimizde olanlar:
- ddt4all 6 proje (6/6 bağlı, 724 tekil ECU JSON): EDISON 28 (Smart 453), VS10 19 ve
  VS11 529 (Citan/Citan II), W176 16 (A-Class), W205 4 (C-Class), X60B 141 (Tier B);
  proje kodları: EDISON, VS10, VS11, W176, W205, X60B; DoIP slotu 0.
- data/mercedes (1,64 MiB / 221 dosya): opendbc 1 DBC (16 mesaj/97 sinyal), Caruspex
  2 CSV, OBDb 48 repo (699 komut/1.461 sinyal; 20 boş), 4 DTC JSON (kierandrewett 325,
  parhipov 32 + 10 OBDb komutu), openStar notları, W246 92 DID, W906 Sprinter notları +
  PID registry, MBLink DID/sinyal katalogları.
- Automotive-9'da Mercedes-Benz/Smart/Maybach sözlüğü ve brand_manufacturers eşlemesi
  YOK; OBDex 9.533 genel kayıt; seedkey.rs'de yalnız daimler-standard algoritması var,
  ECU başına seed-key tablosu yok.
Aranan eksikler:
- W177 A-Class, W246/W247 B-Class (tüm motor/ECU varyantları; B 180 CDI dışı), W206
  C-Class, W212/W213 E-Class, C117/C118 CLA, X156/H247 GLA, X247 GLB, X253/X254 GLC,
  Vito/Sprinter W447/W906/W907 (tam ECU JSON/ODX), Citan W415/W420 tam kapsam, Smart
  453/ForFour eksik varyantlar, EQA/EQB/EQC/EQE/EQS/EQV, G-Class, V-Class, Maybach,
  X60B kimliği için ddt4all uyumlu ECU JSON/XML ve ODX/PDX.
- Mercedes-Benz/Smart/Maybach DTC sözlüğü (Automotive-9/OBDex uyumlu JSON), ECU başına
  seed-key parametre tabloları/algoritmaları, service 0x31 routine/actuator tanımları,
  CAN DBC/sinyal tanımları, WMI/VIN örnekleri.
Aranacak kaynak türleri: GitHub/GitLab repoları, ddt4all uyumlu ECU JSON/XML, ODX/PDX,
DBC, DTC JSON/CSV, PID/DID/sinyal tabloları, seed-key dokümanları, servis dokümanları/
parça numaraları, forum/arşiv linkleri, routine/actuator tanımları.
Arama ipuçları: "W177 ddt4all", "W205 ecu json", "W206 ddt4all", "W246 DID",
"W212 ODX", "Mercedes ODX", "X60B Daimler", "SID307 DID", "HU453 ddt", "EDISON
ddt4all", "VS11 Citan", "W906 Sprinter 21 30", "Mercedes seed key", "Mercedes DTC
json", "Mercedes routine 0x31". Kapalı kaynak Xentry/DAS ikilileri kullanmayın;
lisansı belirsiz dosyaları lisans notuyla bildirin.
Beklenen çıktı formatı: kaynak URL + lisans + dosya türü + ilgili model/ECU + bulunan
dosyaların listesi; bulunamayanlar için "bulunamadı" notu.
```

---

## 6. Test kanıtı

### 6.1 Komutlar ve sonuçlar

```bash
export PATH="$HOME/.cargo/bin:$PATH"
cargo test --offline --locked -p openlaunch-core oem_mercedes -- --nocapture
# test result: ok. 8 passed; 0 failed; 0 ignored; 0 measured; 306 filtered out; finished in 4.21s

cargo test --workspace --offline --locked
# openlaunch-cli: 36 passed; 0 failed
# bin sim'ler: 0 passed
# openlaunch-core: 314 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 6.99s
# Doc-tests openlaunch_core: 0 passed; 0 failed
```

### 6.2 `oem_mercedes` testleri (8/8)

| Test | Kapsam |
| :--- | :--- |
| `static_catalog_invariants` | 22 model = 11 A + 11 B; ≥10 Tier A; unique lowercase-kebab id; marka önekleri (`mercedes-benz-`, `smart-`, `maybach-`); 6 ddt4all kodu (`EDISON, VS10, VS11, W176, W205, X60B`) tam birer kez; `X60B` Tier B; kod sahipleri (A/C/Citan/Smart/X60B); boş kodlu aileler |
| `lookup_helpers_and_tier_filters` | `model_by_id`, `model_for_query` (id/kod, case-insensitive, trim), `models_by_brand` (19/1/2), `tier_a_models`/`tier_b_models` |
| `synthetic_coverage_verification_and_report` | Sentetik `OemCatalog` fixture (projects.json + db.json manifest + 4 ECU JSON): A-Class (live+routine, DID `0x2001`, routine `0x0201`), Citan (VS10 live + VS11 routine, CAN/DoIP=1, `send_id=7E1`), Smart (live-only hata `no routine 0x31`), C-Class/X60B missing_codes, B-Class kodsuz; `verify_tier_a` 11 sonuç; `mercedes_report_json` deterministik, brand/alan sayıları, opsiyonel sources, JSON string kontrolleri |
| `probe_cap_and_partial_failure` | `W176_00_EMPTY` + `W176_EMS`, cap 1 → probes 1 hata, cap 2 → ok probes 2; sadece routine içeren dosya → `no live 0x22` hatası |
| `large_non_ascii_fields_are_skipped_without_panicking` | 12 bayt non-ASCII alanlı istekler panic üretmeden atlanır; güvenli dosya varsa problar oradan alınır |
| `scan_mercedes_dir_aggregates_dbc_caruspex_obdb_dtc_and_other_files` | Sentetik ağaç: 3 DBC (2 geçerli + 1 bozuk) → 4 mesaj/8 sinyal; 2 caruspex; 3 OBDb repo (2 geçerli + 1 bozuk) → 3 komut/4 sinyal; 2 DTC JSON; 8 diğer; `to_json` 10 alan; boş dizin zero; eksik/dosya yolu `Error::Io` |
| `mercedes_dtc_lookup_respects_brand_mapping_and_ignores_other_manufacturers` | Mercedes-Benz/Smart/Maybach/BMW fixture; bugün eşleme yok → boş; eşleme eklenirse beklenen dedupe sonuç; BMW-only asla dönmez; boş DB boş; `brand_manufacturers` durumu doğrulanır |
| `real_data_mercedes_smoke` | Gerçek `data/ddt4all` (`cache_hit=true`) + `data/mercedes`: 6 proje/6 bağlı, 724 tekil dosya, kapsama sayıları (16/4/548/28/141), 5/5 kod sahibi model simülatörde ok, Tier A 11/4 bağlı/4 ok, rapor sayıları, tarama sayıları (`other_files=165` dahil); veri yoksa erken `return` |

### 6.3 Değiştirilen / eklenen dosyalar

- `crates/openlaunch-core/src/oem_mercedes.rs` (placeholder → tam modül + 8 test; ~2.180 satır).
- `docs/gaps_mercedes.md` (bu rapor).
- `data/mercedes/**` (gitignored, 221 dosya / 1.717.111 B; kaynak ledger §2).
- Paylaşılan dosyalara (lib.rs, oem.rs, oem_*.rs, ddt4all_ecu.rs, dbc.rs, lbl.rs, main.rs, PLAN.md,
  README*, VEHICLE_COVERAGE.md, .github/*) **dokunulmadı**. `cargo` / curl dışında git komutu çalıştırılmadı.

---

## 7. Sonraki marka

PLAN §10.3 sırasına göre sıradaki marka **#9 BMW / MINI / Rolls-Royce**:
- Mevcut: Automotive-9 `BMW` **4.781 DTC** (`data/automotive9/BMW.json`), `brand_manufacturers("bmw"|"mini"|"rolls-royce") → ["BMW"]`,
  statik `bmw` paketi, `seedkey.rs` içinde BMW ilgili algoritmalar; ddt4all'da BMW projesi yok (baseline 0).
- Aday kaynaklar (PLAN §10.3): `uholeschak/ediabaslib` (GPL-3.0, 144 MB; seçmeli), `radelbro/BimmerDis`
  (lisanssız, 1.7 MB), `SenseiIssei/Caruspex`, `commaai/opendbc` `bmw_e9x_e8x.dbc`, ODX.
- Bu worktree'de BMW/MINI dosyalarına dokunulmadı; sıradaki oturum `feat/bmw` benzeri worktree'de
  `oem_bmw.rs` + `docs/gaps_bmw.md` + `data/bmw/` üretmelidir.

## Ana ajan entegrasyonu (2026-12-24, main)

- Worktree branch `feat/mercedes` -> `main` merge (`lib.rs` çakışması `oem_toyota` + `oem_mercedes` birlikte çözüldü); ana ajan CLI/MCP entegrasyonu: `oem-mercedes <oem_dir> [all|model_id|dtc_code] [mercedes_dir]` (`main.rs`; `dtc <code> [auto9_dir]` ayrı mod), MCP whitelist'e `oem-mercedes` eklendi; CI fixture smoke satırları (`.github/workflows/ci.yml`).
- Ana dal gerçek smoke:
  - `oem-mercedes data/ddt4all all data/mercedes` -> `models_total=22` (11 Tier A + 11 Tier B; mercedes-benz 19, smart 1, maybach 2), `linked_models=5`, `verified_models=5`; `sources`: 1 DBC -> 16 mesaj / 97 sinyal, 3 Caruspex, 48 OBDb repo -> 699 komut / 1.461 sinyal, 4 DTC JSON, 165 diğer (221 dosya / 1,64 MiB).
  - Bağlı 5 model simülatörde doğrulandı: A-Class W176 (16 dosya), C-Class W205 (4 dosya; `oem-mercedes data/ddt4all W205` -> live `0x2C20`, routine `0x0000`), Citan/Citan II VS10+VS11 (548 dosya), Smart 453 EDISON (28 dosya), X60B/Andrew (141 dosya); ddt4all dosyası olmayan 7 Tier A model (B-Class, E-Class, CLA, GLA, GLB, GLC, Vito/Sprinter) gap olarak raporlanıyor (`BLOCKED-USER-SEARCH`).
  - `oem-mercedes data/ddt4all dtc P0301 data/automotive9` -> `count=0` (Automotive-9'da Mercedes/Smart/Maybach sözlüğü yok; `mercedes_dtc_lookup` eşleme eklenince otomatik çalışır).
- Toplam ana dal testleri: **319 core + 38 CLI** yeşil.


---

## 7. Son Deep-Search Bulguları ve Kalıcı Kaynaklar (2026-12-24)

- **Lokal (0 MB indirme, bağlanacak — `WP7`):** `data/mercedes/dtc/` (6 dosya / 60 KB), `mblink/`, `openstar/`, `sprinter/`, `w246/` ortak parser'a bağlanacak.
- **Doğrulanmış yeni GitHub kaynakları (`WP8`):**
  - `https://github.com/rnd-ash/OpenVehicleDiag` (2.73 MB, GPL-3.0): Rust `CBFParser` + J2534/SocketCAN referansı.
  - `https://github.com/rnd-ash/mercedes-hacking-docs` (12.30 MB): Mercedes-Benz veri yolu ve diyagnostik protokol dokümantasyonu.
  - `https://github.com/rnd-ash/ecu_diagnostics` (0.73 MB, GPL-3.0): Rust UDS/KWP kütüphane referansı.
- **Kalıcı referans siteleri (`WP9`):** `https://mbworld.org` (Vediamo / DTS Monaco / CBF teknik notları).
- **Kesin sınır (`BLOCKED-HARDWARE`):** Xentry `.cbf`/`.smr-d` kapalı OEM veritabanı kopyalanmaz; eksik W177/W206/W212/W213/Vito/Sprinter canlı rutinleri fiziksel araçta Y-splitter ile yakalanacaktır.
