# EV Özel OEM Gap Raporu (WP4 Marka Grubu #14)

**Kapsam:** Tata Nexon EV / Nexon EV Max / Tiago EV / Punch EV, Renault Zoe Ph1/Ph2/E-Tech Electric, Nissan Leaf ZE0/ZE1 (40 kWh / 62 kWh e+) — batarya/SOH/PID/veri derinliği.
**Tarih:** 2026-12-24 · **Worktree:** `/home/kemal/Desktop/wt-ev` (`feat/ev`) · **Kaynak:** lokal `data/ev/` (yeni, gitignored), lokal `data/obdb/nissan-leaf.json`, `data/automotive9/`, `data/ddt4all/` (read-only) + `crates/openlaunch-core/src/oem_ev.rs` gerçek test çıktıları.

## 0. Başlangıç → bitiş kapsamı

- **Başlangıç durumu:**
  - `crates/openlaunch-core/src/oem_ev.rs` tek satırlık placeholder idi (`//! EV-special OEM depth module ...`); `lib.rs` içinde `pub mod oem_ev;` zaten kayıtlıydı (paylaşılan dosya değiştirilmedi).
  - `data/ev/` yoktu. Bu görevde 12 repodan 90 dosya / **2.963.070 bayt** (≈ 2,83 MiB; `du` 3,0 M) indirildi; hepsi `data/ev/` altındadır (gitignored, < 6 MB hedefi içinde). İndirme başına ≤ 100 MB kuralına uyuldu; repo klonu yapılmadı, yalnız GitHub API ağaçları + pinli commit'lerden seçmeli ham dosyalar çekildi.
  - **ddt4all Zoe/Leaf kapsamı:** lokal `data/ddt4all/projects.json` içinde Zoe `X10` + `X10PH2` (Renault Zoe / Zoe C1A-Neo) ve Leaf `PZ1A` projeleri vardır. Zoe bunları `oem_renault` modülü, Leaf ise Nissan marka grubu (`oem_nissan`, WP4 #10) kapsamında işler; bu modülde ddt4all kataloğu **kopyalanmadı**, yalnızca referans verildi.
  - **Lokal CanZE:** `data/renault/canze/` (4 araç: `ZOE`, `ZOE_Ph2`, `Twingo_3_Ph2`, `Twizy`; `gaps_renault.md` sayımı 82 ECU / 1.065 alan / 3.456 DTC, 65 dosya / 266.890 B) **kopyalanmadı**; yalnızca referans edildi. `scan_ev_dir` bu dizin ayrı verilirse sayabilir, ancak `data/ev/` kapsamına dahil edilmedi. Lokal `data/renault/caruspex/` ve `data/renault/obdb/Renault-ZOE/` de kopyalanmadı; Caruspex'in EV PID CSV'leri lisans/atıf dosyalarıyla birlikte `data/ev/caruspex/` altına ayrıca indirildi.
  - **Lokal OBDb Leaf (`data/obdb/nissan-leaf.json`):** 76.999 B, SHA-256 `004b3a4b866cf7d29dfe59685a903600d4d400be91d68d6e00f46417aa06b9e1`; bu hash, `OBDb/Nissan-Leaf` `b977d8e21dc33c448c93be751ab9a7ae7b6c6c9b` commit'indeki `signalsets/v3/default.json` ile birebir aynıdır. Read-only parse özeti: **130 komut / 309 sinyal**; `ObdbFile::battery_signals()` (SOH/HVBAT/HEALTH/CAPACITY) = **110**; `oem_ev` anahtar kelime listesi (`batt,soc,soh,cell,pack,kwh,volt,charge,range,temp`) = **149**. Dosya `data/ev/` içine kopyalanmadı; smoke testi yalnızca workspace-kökünden okuyup özet bastı.
  - **Automotive-9:** lokal `data/automotive9/` 10 marka / **31.268** normalize tekil kod (31.272 ham); `Nissan.json` **3.409** kod. **Tata ve Renault sözlüğü yok** (`manufacturer_codes("Tata")=None`, `("Renault")=None`). `brand_manufacturers`: `nissan → ["Nissan"]`, `tata`/`renault` → boş.
  - **OBDex:** jenerik DTC açıklama kaynağı; EV'ye özel değişiklik yapılmadı.
- **Bitiş:**
  - `crates/openlaunch-core/src/oem_ev.rs`: `EvTier`, `EvModel`, `EV_MODELS` (**11 model: 5 Tier A + 6 Tier B**; markalar `tata`, `renault`, `nissan`), `tier_a_models`, `tier_b_models`, `models_by_brand`, `model_by_id`, `EvSources` + `to_json`, `scan_ev_dir`, `ev_report_json`, `ev_dtc_lookup`, ek olarak `EV_BATTERY_KEYWORDS`; 6 test (5 sentetik/örnek + 1 opsiyonel real-data smoke).
  - `docs/gaps_ev.md`: bu rapor; 90 dosyanın tam ledger'ı §9'da.
  - **Yeni dosyalar:** `crates/openlaunch-core/src/oem_ev.rs`, `docs/gaps_ev.md`, lokal gitignored `data/ev/**`. Başka hiçbir kaynak/paylaşılan dosya değiştirilmedi; git işlemi yapılmadı.
  - **Doğrulama:** hedefli `oem_ev` testleri **6/6 geçti**; tam workspace **325 core + 38 CLI = 363 test, 0 hata** (doc-tests 0). Ayrıntı §8.

## 1. Model kataloğu (11 girdi: 5 Tier A + 6 Tier B)

| # | id | Marka | Model | Yıllar | Platform (açıklayıcı) | Tier |
| ---: | :--- | :--- | :--- | :--- | :--- | :---: |
| 1 | `tata-nexon-ev` | tata | Nexon EV | 2020–2025 | Kanger 2.0/3.0 | A |
| 2 | `tata-nexon-ev-max` | tata | Nexon EV Max | 2022–2025 | Nexon EV Max | B |
| 3 | `tata-tiago-ev` | tata | Tiago EV | 2022–2025 | Tiago EV | B |
| 4 | `tata-punch-ev` | tata | Punch EV | 2024–2025 | Punch EV | B |
| 5 | `renault-zoe-ph1` | renault | Zoe Ph1 | 2012–2019 | Zoe Ph1 (X10) | A |
| 6 | `renault-zoe-ph2` | renault | Zoe Ph2 | 2019–2024 | Zoe Ph2 (X10 Ph2) | A |
| 7 | `renault-zoe-e-tech` | renault | Zoe E-Tech Electric | 2020–2024 | Zoe E-Tech (ZE 50 facelift) | B |
| 8 | `nissan-leaf-ze0` | nissan | Leaf ZE0 | 2010–2017 | Leaf ZE0 | A |
| 9 | `nissan-leaf-ze1` | nissan | Leaf ZE1 | 2017–2024 | Leaf ZE1 | A |
| 10 | `nissan-leaf-40kwh` | nissan | Leaf 40 kWh | 2017–2024 | Leaf ZE1 40 kWh | B |
| 11 | `nissan-leaf-62kwh` | nissan | Leaf 62 kWh (e+) | 2017–2024 | Leaf ZE1 62 kWh (e+) | B |

**Marka dağılımı:** `tata` 4 (1 A + 3 B) · `renault` 3 (2 A + 1 B) · `nissan` 4 (2 A + 2 B) → toplam **11 (5 A / 6 B)**. Marka sırası ilk görünüm sırasıdır: `tata`, `renault`, `nissan`.

Notlar:
- Katalog yalnızca metadata taşır; **hiçbir CAN ID, DID, DTC veya rutin içermez.**
- Platform adları kaynaklara dayandırıldı: `Kanger 2.0/3.0` Nexon EV CarScanner notlarından (`data/ev/nexon/carscanner/README.md`); `X10`/`X10 Ph2` ddt4all `projects.json` Zoe kodlarından; `ZE 50 facelift` ve `Zoe E-Tech Electric` adı OBDb `Renault-ZOE/generations.yaml`'dan; `Leaf ZE0/ZE1/40 kWh/62 kWh (e+)` OBDb `Nissan-Leaf/generations.yaml`'dan. Opsiyonel `nissan-env200` için özel veri bulunmadığından eklenmedi.
- OBDb `Nissan-Leaf/generations.yaml`, 62 kWh e+ varyantının 2019'dan itibaren geldiğini söyler; tablodaki `2017–2024` aralığı WP4 #14 görev brief'ine göre korunmuştur (gap notu §5).
- Tier A = Türkiye pazarı ana EV aileleri (marka kapısı); Tier B = yeni/bölgesel/niş EV aileleri.

## 2. Gerçek veri taraması (`data/ev/`, 90 dosya / 2.963.070 B)

`scan_ev_dir("data/ev")` gerçek çıktısı (hedefli test, `--nocapture`):

```text
oem_ev smoke: root=../../data/ev dbc_files=6 dbc_messages=181 dbc_signals=1147 caruspex_files=14 obdb_files=3 obdb_commands=345 obdb_signals=676 battery_signals=428 pid_csv_files=2 pid_csv_rows=29 dtc_files=8 other_files=57
oem_ev parse: dbc_parsed=6 dbc_failed=0 obdb_parsed=3 obdb_empty=1 obdb_failed=0
```

Toplam kontrol: 6 + 14 + 3 + 2 + 8 + 57 = **90 dosya**; 2.963.070 B.

| Alt dizin | Dosya | Sınıflandırma / sayılar | Notlar |
| :--- | ---: | :--- | :--- |
| `nexon/` | 22 | `other_files=22` | NexonEV-ECU-PIDs: 5 md (`Nexon_EV_All_PIDs.md`, `DECODE_TABLES.md`, `READING_DTCS.md`, `ROUTINE_CONTROL.md`, `CELL_BALANCING.md`), `carscanner/README.md` + 6 `.csp` (Nexon EV profilleri), `data/README.md` + `corrections.json` + 8 `TDS20_*_Unified_PIDs.json`. **8 ECU / 1.181 DID** (VECU 515, BCM 232, PEPS 135, BMS 114, OBC 75, DCDC 42, IMMO 41, MCU 27). BMS JSON'da `0x3402 BMS_SOC`, `0x3403 BMS_SOH` (2 bayt, 0.1 %). Lisans yok. |
| `opendbc/leaf_can_bus_messages/` | 8 | `dbc_files=6`, `dbc_messages=181`, `dbc_signals=1147`, `other_files=2` (README + LICENSE) | 6 DBC'nin tamamı parse oldu: AV-CAN 2/16, CAR-can_AZE0 55/379, EV-can_AZE0 30/217, EV-can_ZE0 29/180, EV-can_ZE1 53/296, QC-CAN_ALL 12/59 (mesaj/sinyal). GPL-3.0. |
| `obdb/` | 12 | `obdb_files=3`, `obdb_commands=345`, `obdb_signals=676`, `battery_signals=428`, `other_files=9` | 3 repo × (default.json + generations.yaml + README + LICENSE). Nissan-Leaf: 130 komut / 309 sinyal / **149** battery; Renault-ZOE: 215 / 367 / **279**; Tata-Harrier: **0 / 0 / 0** (geçerli boş signalset, `EMPTY`). 149+279+0=428. Diğer 9 dosya yaml/README/LICENSE. CC-BY-SA-4.0. |
| `caruspex/` | 14 | `caruspex_files=14` | MIT repo LICENSE + ATTRIBUTION.md; 4 PID CSV (Leaf ZE0/AZE0 **7** satır, Zoe Ph1 **22**, Kangoo ZE **5**, Clio V **23**); 3 lisans metni (CC-BY-SA-4.0 / OVMS / evDash); 2 opendbc CSV (Leaf 7, Nissan 7) + opendbc LICENSE; 2 ECU CSV (Nissan 38, Renault 18). PID/opendbc CSV başlıkları kaynak/lisans notlarını taşır. |
| `pids/` | 12 | `pid_csv_files=2`, `pid_csv_rows=29`, `other_files=10` | İki CSV Caruspex'in EV PID CSV'lerinin aynı commit'ten `pids/` altına konan kopyasıdır (Leaf ZE0/AZE0 7 + Zoe Ph1 22 = **29** satır; `#` yorumlar ve ilk başlık satırı sayılmaz). Diğer 10: openleaf (GPL-3.0) `leaf.yaml`, `leaf_ze0.yaml`, `leaf_aze0.yaml`, `leaf_ze1.yaml`, LICENSE; iternio (Apache-2.0) `zoe.json`, `zoe2.json`, `twingo_ze.json`, README, LICENSE. `.csv` olmadıkları için `other_files`'a düşerler. |
| `dtc/` | 12 | `dtc_files=8`, `other_files=4` (4 lisans metni) | 8 DTC JSON: kierandrewett Nissan 85 kod; parhipov Nissan 142 kod (Wal33D MIT kaynak notu); Libre Nissan 32 kod; Battery-Emulator 5 dosya = Leaf 204 + Ariya 191 + Zoe Gen1 110 + Zoe Gen2 120 + Dacia Spring/KZE 7 = **632 kayıt**. Lisanslar MIT/MIT/AGPL-3.0/GPL-3.0. |
| `refs/battery-emulator/` | 10 | `other_files=10` | Battery-Emulator batarya referans kaynakları: `NISSAN-LEAF-BATTERY.cpp/.h`, `RENAULT-ZOE-GEN1-BATTERY.cpp/.h`, `RENAULT-ZOE-GEN2-BATTERY.cpp/.h`, `RENAULT-KANGOO-BATTERY.cpp/.h`, `RENAULT-TWIZY.cpp/.h` (GPL-3.0; lisans metni `dtc/battery-emulator/LICENSE` altında). |
| **Toplam** | **90** | yukarıdaki sayılar | 2.963.070 B |

**Lokal OBDb Leaf özeti (kopyalanmadı, salt okunur):**

```text
oem_ev local obdb leaf: path=../../data/obdb/nissan-leaf.json commands=130 signals=309 battery_signals=149 obdb_battery_signals=110
```

- `battery_signals=149` → `oem_ev` anahtar kelimeleri (`batt,soc,soh,cell,pack,kwh,volt,charge,range,temp`) ile id/path/name üzerinde büyük/küçük harf duyarsız alt-dize eşleşmesi.
- `obdb_battery_signals=110` → `ObdbFile::battery_signals()` (SOH/HVBAT/HEALTH/CAPACITY). İki sayının farkı beklenen tanım farkıdır; raporda ikisi de ayrı raporlanır.
- Aynı dosyanın `data/ev/obdb/Nissan-Leaf/signalsets/v3/default.json` kopyası taze indirildi ve aynı sayıları verir (130/309/149).

**Tarayıcı sınıflandırma kuralları (uygulandı):** sırasıyla `*.dbc` → DBC; `caruspex` bileşenli dizin altındaki DBC olmayan her dosya → `caruspex_files`; `obdb` bileşenli dizin altındaki `*.json` → `obdb_files` + `ObdbFile::parse` komut/sinyal + battery anahtar kelime sayımı; `pids` bileşenli dizin altındaki `*.csv` → `pid_csv_files` + satır sayımı; `dtc` bileşenli dizin altındaki `*.json` → `dtc_files`; kalan her şey → `other_files`. Bozuk/okunamayan dosyalar dosya sayılır, komut/sinyal/satır eklemez.

## 3. Kaynak ledger'ı — repo özeti

Tüm dosyaların tek tek URL/commit/lisans/bayt kaydı §9'daki 90 satırlık tablodadır. Repo özeti:

| Repo | URL | Commit SHA | Lisans | Dosya | Bayt | Lokal yol | İçerik / not |
| :--- | :--- | :--- | :--- | ---: | ---: | :--- | :--- |
| `amethyst8118/NexonEV-ECU-PIDs` | https://github.com/amethyst8118/NexonEV-ECU-PIDs | `c3d5332a8d6ac2a7f9a79494346d60c465a7893c` | **yok** (`license:null`; PLAN §10 kişisel/ticari olmayan kullanım kararı) | 22 | 1.950.241 | `data/ev/nexon/` | Flagship Nexon EV: TDS 20.0/21.0 notları, 8 ECU / 1.181 DID JSON, CarScanner profilleri, DTC/rutin dokümanları. Yeniden dağıtım için lisans yok. |
| `OBDb/Nissan-Leaf` | https://github.com/OBDb/Nissan-Leaf | `b977d8e21dc33c448c93be751ab9a7ae7b6c6c9b` | CC-BY-SA-4.0 | 4 | 104.140 | `data/ev/obdb/Nissan-Leaf/` | default.json 130 cmd/309 sig/149 battery; generations/README/LICENSE. Lokal `data/obdb/nissan-leaf.json` ile aynı içerik. |
| `OBDb/Renault-ZOE` | https://github.com/OBDb/Renault-ZOE | `a24a88646442b244e45ce13a9f78ad604a786edb` | CC-BY-SA-4.0 | 4 | 115.292 | `data/ev/obdb/Renault-ZOE/` | default.json 215 cmd/367 sig/279 battery; ZOE nesilleri (2012–2024, ZE 40, ZE 50 facelift). |
| `OBDb/Tata-Harrier` | https://github.com/OBDb/Tata-Harrier | `0fbfac9e04abe73521f8519f164c2efaa0309fb7` | CC-BY-SA-4.0 | 4 | 24.566 | `data/ev/obdb/Tata-Harrier/` | Tata marka örneği; signalset boş (0 cmd/0 sig). Nexon/Tiago/Punch OBDb repo'su yok. |
| `SenseiIssei/Caruspex` | https://github.com/SenseiIssei/Caruspex | `2f28b1a41973f5711304e7f7663133d4e21007d7` | MIT (repo) + PID paketleri CC-BY-SA-4.0 (dosya başlıkları; OVMS/evDash MIT bileşenleri) | 16 | 69.316 | `data/ev/caruspex/` + `data/ev/pids/` (2 CSV mirror) | Leaf ZE0/AZE0, Zoe Ph1, Kangoo ZE, Clio V PID CSV; opendbc/ecus CSV; ATTRIBUTION + lisans metinleri. |
| `Horizon-Digital-Engineering/openleaf` | https://github.com/Horizon-Digital-Engineering/openleaf | `bbe88156a11a551922d435799d243822d7b7d4fd` | GPL-3.0 (LICENSE metni; GitHub API `NOASSERTION`) | 5 | 72.423 | `data/ev/pids/openleaf/` | Leaf ZE0/AZE0/ZE1 YAML PID tanımları + LICENSE. ZE1 başlığı CAN erişiminin gateway arkasında olduğunu not eder. |
| `Iternio-Planning-AB/ev-obd-pids` | https://github.com/Iternio-Planning-AB/ev-obd-pids | `1cb4f34b1d50208d99de5a0d019667a5340f9f25` | Apache-2.0 | 5 | 18.916 | `data/ev/pids/iternio/` | `renault/zoe.json`, `zoe2.json`, `twingo_ze.json`, README, LICENSE. |
| `kierandrewett/obd` | https://github.com/kierandrewett/obd | `687ad3ce83259e92373c12cc2b4c72ac44ea2fa1` | MIT | 2 | 4.579 | `data/ev/dtc/kierandrewett/` | Nissan DTC JSON (85 kod) + LICENSE. |
| `parhipov/OBDScanner` | https://github.com/parhipov/OBDScanner | `af1ca44704281e1ff3e2ed84cb55bd92dd9bb996` | MIT | 2 | 20.777 | `data/ev/dtc/parhipov/` | Nissan DTC JSON (142 kod; Wal33D dtc-database MIT atıfı) + LICENSE. |
| `Libre-Diagnosctic/libre-automotive-diagnostic` | https://github.com/Libre-Diagnosctic/libre-automotive-diagnostic | `9c391ea5abf308b0691b60d647d1f30c02835235` | AGPL-3.0 | 2 | 36.163 | `data/ev/dtc/libre-diagnostic/` | Nissan DTC JSON (32 kod) + LICENSE. |
| `dalathegreat/Battery-Emulator` | https://github.com/dalathegreat/Battery-Emulator | `fa587267c16976ebf477fdbf35f504a378abf7c2` | GPL-3.0 | 16 | 304.539 | `data/ev/dtc/battery-emulator/` + `data/ev/refs/battery-emulator/` | 5 DTC JSON (632 kayıt) + LICENSE; Leaf/Zoe Gen1/Gen2/Kangoo/Twizy batarya `.cpp/.h` referansları. |
| `dalathegreat/leaf_can_bus_messages` | https://github.com/dalathegreat/leaf_can_bus_messages | `6eca0f8d2f2103412b160f241f7e14e9181fecad` | GPL-3.0 | 8 | 242.118 | `data/ev/opendbc/leaf_can_bus_messages/` | 6 DBC (181 mesaj/1.147 sinyal: Leaf CAR/EV/AZE0/ZE0/ZE1, AV, QC) + README + LICENSE. |
| **Toplam** | 12 repo | — | — | **90** | **2.963.070** | `data/ev/` | — |

**Lisans gözlemleri:** `Caruspex` repo kodu MIT'tir; ancak `nissan-leaf-ze0-aze0.csv` ve `renault-zoe-ph1.csv` dosya başlıklarında açıkça **CC BY-SA 4.0** (veri paketi) olarak lisanslanır ve OVMS/evDash MIT atıflarını taşır. `openleaf`, `leaf_can_bus_messages`, `Battery-Emulator` GPL-3.0; `Libre-Diagnosctic` AGPL-3.0; `iternio` Apache-2.0; `OBDb/*` CC-BY-SA-4.0. `NexonEV-ECU-PIDs` için LICENSE dosyası yoktur (`license:null`); PLAN §10'daki kişisel/ticari olmayan kullanım kararı geçerlidir, yeniden dağıtım öncesi kullanıcı onayı gerekir.

## 4. DTC lookup kanıtı

`ev_dtc_lookup(auto9, code)` marka zinciri sırasıyla `tata`, `renault`, `nissan` üzerinden `automotive9::brand_manufacturers` → `Auto9Db::lookup_named` çağırır; sonuçları `(manufacturer, description)` çifti olarak tekilleştirir.

| Marka id | `brand_manufacturers` | `data/automotive9` sözlüğü | Sonuç |
| :--- | :--- | :--- | :--- |
| `tata` | `[]` | yok (`Tata=None`) | her zaman boş |
| `renault` | `[]` | yok (`Renault=None`) | her zaman boş |
| `nissan` | `["Nissan"]` | `Nissan.json` 3.409 kod | Nissan kodları çözülür |

Gerçek veri smoke çıktısı:

```text
oem_ev auto9: dir=../../data/automotive9 total=31268 manufacturers=10 Nissan=Some(3409) Tata=None Renault=None
  P0300=[("Nissan", "Random/Multiple Cylinder Misfire Detected")]
  U1000=[("Nissan", "SCP (J1850) Invalid or Missing Data for Primary Id")]
  P0A0D=[]
```

- `P0300` → `Nissan` / **"Random/Multiple Cylinder Misfire Detected"** (testte birebir assert edilir).
- `U1000` → `Nissan` / **"SCP (J1850) Invalid or Missing Data for Primary Id"**; `data/ev/dtc/battery-emulator/nissan_leaf_dtc.json` (204 kod) içindeki tek Automotive-9 Nissan kesişimidir ve gerçek lookup'ta çözülür.
- `P0A0D` (Leaf HV interlock DTC; Battery-Emulator Leaf listesinde var) → Automotive-9 Nissan sözlüğünde yok, lookup boş döner; bu veri `data/ev/dtc/battery-emulator/nissan_leaf_dtc.json` altında lokaldedir.
- `P99999` → boş.
- Sentetik fixture testi: `Tata`, `Renault`, `Nissan` ve `Ford` sözlükleri birlikte yüklense bile yalnızca `Nissan` sonucu döner; `Tata`/`Renault`/`Ford` sızmaz (marka eşlemesi olmadığı için). İleride `brand_manufacturers`/sözlük eklenirse fonksiyon değişmeden çalışır.

## 5. Gap listesi

1. **ECU JSON / ODX / PDX yok (ddt4all dışında):** Nexon EV, Zoe ve Leaf için ODX/PDX veya ddt4all-dışı ECU JSON bulunamadı. Zoe (`X10`/`X10PH2`) ve Leaf (`PZ1A`) ddt4all projeleri lokaldedir; bunlar `oem_renault` ve Nissan grubu kapsamındadır, bu modülde kopyalanmadı. → **BLOCKED-USER-SEARCH**.
2. **Nexon EV makine-okunur DTC sözlüğü yok:** `data/ev/nexon/READING_DTCS.md` / `Nexon_EV_All_PIDs.md` DTC okuma akışını, 3 baytlık Tata kodlarını ve örnekleri (ör. `P3069-1C` = statik hücre gerilim farkı) anlatır; ancak `data/` altında DTC tablosunun tam makine-okunur JSON/CSV dökümü yoktur. Automotive-9'da Tata yok. → **BLOCKED-USER-SEARCH** (Tata `DTCMaster` tabloları / TDS DTC dökümü).
3. **Renault ve Tata Automotive-9 sözlüğü yok:** `data/automotive9/` yalnızca 10 marka içerir; Renault/Tata yok. Leaf (204) ve Zoe Gen1/Gen2 (110/120) DTC JSON'ları `data/ev/dtc/battery-emulator/` altında mevcut olmasına rağmen Auto9Db marka eşlemesi/sözlüğü henüz yoktur. → Renault/Tata için **BLOCKED-USER-SEARCH**; Leaf/Zoe JSON'ları için ileride marka eşlemesi/entegrasyon işi.
4. **Seed-key / security-access / rutinler:** `seedkey.rs` içinde Leaf/Zoe/Nexon'e özel algoritma yok. Nexon repo'sunda `0x31` rutinleri (`ROUTINE_CONTROL.md`), `0x2F` aktüatör testleri, hücre dengeleme komutu (`$34BC`) ve oturum açma adımları dokümante edilmiştir; ancak bunlar makine-okunur seed-key algoritması değildir. Leaf/Zoe için 0x27 seed-key/security-access tanımı bulunamadı. → **BLOCKED-USER-SEARCH**.
5. **Batarya CAN ID/DID uydurulmadı:** Katalog yalnızca model metadata'sıdır; hiçbir CAN ID, DID, DTC veya rutin koda gömülmedi. Gerçek kimlikler yalnızca indirilen kaynak dosyaların içindedir (`data/ev/nexon/data/TDS20_*.json`, `data/ev/nexon/Nexon_EV_All_PIDs.md` — ör. BMS `0x3402` SOC / `0x3403` SOH; `data/ev/opendbc/leaf_can_bus_messages/*.dbc` — Leaf EV/CAR CAN; Caruspex PID CSV'leri — Leaf `79B/7BB`, Zoe `7E4/7EC`; OBDb signalsetleri; openleaf YAML; iternio JSON; Battery-Emulator `.cpp/.h`). Bunların canlı okuma/import entegrasyonu ayrı iştir (ana CLI `obdb`/`live-obdb` altyapısını kullanabilir).
6. **CanZE kopyalanmadı:** Lokal `data/renault/canze/` (GPL/NOASSERTION; 4 araç, 82 ECU, 1.065 alan, 3.456 DTC) yalnızca referanstır; `data/ev/` içine alınmadı. Gerekirse `scan_ev_dir` ona ayrı bir dizin olarak yönlendirilebilir veya CanZE verisi lisans kararıyla ayrı bir importer'a bağlanır.
7. **Nexon lisansı yok:** `amethyst8118/NexonEV-ECU-PIDs` `license:null`; PLAN §10 kişisel/ticari olmayan kullanım kararına dayanır. Yeniden dağıtım/lisans uyumu kullanıcı kararı gerektirir. Caruspex PID paketleri CC BY-SA 4.0 (MIT kod değil), openleaf/leaf_can_bus_messages/Battery-Emulator GPL-3.0, Libre AGPL-3.0'dır; atıf/lisans metinleri `data/ev/` içinde korunmuştur.
8. **Leaf ZE1 gateway notu:** `data/ev/pids/openleaf/leaf_ze1.yaml` başlığı ZE1'de batarya CAN erişiminin OBD-II gateway tarafından engellendiğini ve arka gösterge panelinden CAN tap gerektiğini not eder. OBDb Leaf signalsetinde `79B → 7BB` / `21 61` SOH gibi komutlar vardır; gerçek araç erişimi doğrulanmalıdır.
9. **Yıl farkı:** 62 kWh Leaf e+ OBDb nesil notunda 2019+ olarak geçer; katalog WP4 brief'indeki `2017–2024` aralığını kullanır (gap olarak not edildi). Opsiyonel `nissan-env200` için özel veri yok; eklenmedi.
10. **Donanım doğrulaması yok:** Gerçek araç/adapter olmadığından tüm doğrulama offline/sentetik fixture ve gerçek veri taramasıdır. → **BLOCKED-HARDWARE**.
11. **OBDb Tata-Harrier boş:** OBDb teşkilatında Tata için yalnızca `Tata-Harrier` bulundu; `default.json` 0 komut/0 sinyal. Nexon/Tiago/Punch için OBDb signalseti yoktur.

## 6. İkinci tur arama notları

- **OBDb organizasyonu:** `gh api orgs/OBDb/repos --paginate` tarandı; Leaf/Zoe/Tata/EV anahtar kelimeleriyle eşleşenlerden bu kapsama uygun 3 repo indirildi: `Nissan-Leaf`, `Renault-ZOE`, `Tata-Harrier`. Diğer EV repoları (Hyundai/Kia/Ford/GM/Mercedes/Volvo/Polestar/Tesla/BYD/MG vb.) başka marka gruplarına aittir; bu görevde indirilmedi. `Nexon`, `Tiago`, `Punch`, `Tata-EV` OBDb repo'su **yok**.
- **GitHub code search (CSV PID):** `LEAF_HVBAT_SOH extension:csv`, `79B 7BB SOC extension:csv`, `ModeAndPID leaf extension:csv`, `zoe PIDs extension:csv`, `ZE0 battery cell voltage extension:csv`, `renault zoe 79B 7BB extension:csv`, `nexon ev pid extension:csv` sorgularında Leaf/Zoe için yalnızca `SenseiIssei/Caruspex` CSV'leri döndü; Nexon için CSV PID listesi yok (Nexon kaynağı Markdown/JSON/CarScanner `.csp`). Bu yüzden `data/ev/pids/` altına Caruspex'in Leaf + Zoe Ph1 CSV'leri (aynı commit) ve CSV olmayan açık lisanslı topluluk PID tanımları (openleaf YAML GPL-3.0, iternio JSON Apache-2.0) kondu.
- **Semantic web aramaları:** `Horizon-Digital-Engineering/openleaf` (Leaf PID YAML'leri, GPL-3.0; ZE1 gateway notu), `Iternio-Planning-AB/ev-obd-pids` (Renault Zoe/Zoe2/Twingo JSON, Apache-2.0), `dalathegreat/leaf_can_bus_messages` (Leaf DBC ailesi, GPL-3.0) bulundu ve indirildi. `ljames28/Renault-Zoe-PH2-ZE50-Canbus-LBC-Information` (lisans yok; yalnız XLSX + 10–64 MB CAN logları) ve `pjpetrov/zoeweb` (GPL-3.0; CanZE CSV'lerinin verbatim kopyası — lokal CanZE ile çakışır) indirilmedi; yalnız not edildi. `dalathegreat/Battery-Emulator` içinden Leaf/Ariya/Zoe/Kangoo/Twizy DTC ve batarya kaynakları seçildi; `dalathegreat/EV-CANlogs` gibi büyük log arşivleri indirilmedi.
- **DTC repoları:** `kierandrewett/obd` (MIT, 85 Nissan kodu), `parhipov/OBDScanner` (MIT, 142 Nissan kodu; Wal33D MIT), `Libre-Diagnosctic/libre-automotive-diagnostic` (AGPL-3.0, 32 Nissan kodu), `Battery-Emulator` (GPL-3.0; Leaf 204, Ariya 191, Zoe Gen1 110, Gen2 120, Dacia Spring/KZE 7) seçildi. `HaulLogic/obd2-core` ağacında Tata/Nissan/Leaf/Zoe/Renault veri dosyası yoktu (yalnız LICENSE-APACHE/LICENSE-MIT) → indirilmedi. Renault/Tata için başka lisanslı DTC sözlüğü bulunamadı.
- **Hâlâ eksik / ikinci tur sonucu:** Nexon EV DTC sözlüğü, Renault/Tata Automotive-9 sözlükleri, Zoe Ph2/E-Tech ve Leaf ZE1 için ddt4all dışı ECU JSON/ODX/PDX, seed-key/0x27 algoritmaları ve gerçek araç doğrulaması. Bunlar §7'deki kullanıcı promptu ile **BLOCKED-USER-SEARCH** / **BLOCKED-HARDWARE** durumundadır.

## 7. Kullanıcı deep-search prompt'u (PLAN §10.7)

```text
Amaç: OpenLaunch-TR (kişisel, ticari olmayan diyagnostik platform) için OEM veri
derinliğini artırmak. Aşağıdaki marka/model/ECU/veri eksiklerini deep search ile
internette ara ve bulduğun kaynakların URL'lerini, dosya türlerini ve içerik
özetlerini (mümkünse indirilebilir ham dosya/bağlantı ve lisans bilgisi) döndür.

Marka grubu: EV özel (#14) — Tata Nexon EV / Nexon EV Max / Tiago EV / Punch EV,
Renault Zoe Ph1 / Ph2 / E-Tech Electric, Nissan Leaf ZE0 / ZE1 (+ 40 kWh / 62 kWh e+)

Öncelikli modeller:
- Tata: Nexon EV (2020–2025), Nexon EV Max (2022–2025), Tiago EV (2022–2025), Punch EV (2024–2025)
- Renault: Zoe Ph1 (2012–2019), Zoe Ph2 (2019–2024), Zoe E-Tech Electric (2020–2024)
- Nissan: Leaf ZE0 (2010–2017), Leaf ZE1 (2017–2024), Leaf 40 kWh / 62 kWh e+ (2017–2024)

Elimizde olanlar:
- crates/openlaunch-core/src/oem_ev.rs: 11 model kataloğu (5 Tier A + 6 Tier B: tata-nexon-ev,
  tata-nexon-ev-max, tata-tiago-ev, tata-punch-ev, renault-zoe-ph1, renault-zoe-ph2,
  renault-zoe-e-tech, nissan-leaf-ze0, nissan-leaf-ze1, nissan-leaf-40kwh, nissan-leaf-62kwh),
  EvSources tarayıcı, ev_report_json, ev_dtc_lookup. Katalogda CAN ID/DID/DTC/rutin yok.
- data/ev/nexon/ (22 dosya, 2.0 MB, lisans YOK): NexonEV-ECU-PIDs; 8 ECU / 1.181 DID TDS20 JSON
  (VECU 515, BCM 232, PEPS 135, BMS 114, OBC 75, DCDC 42, IMMO 41, MCU 27), DECODE_TABLES.md,
  READING_DTCS.md, ROUTINE_CONTROL.md, CELL_BALANCING.md, CarScanner .csp profilleri.
  BMS'te 0x3402 BMS_SOC / 0x3403 BMS_SOH; örnek DTC P3069-1C.
- data/ev/obdb/ (CC-BY-SA-4.0): Nissan-Leaf 130 komut/309 sinyal/149 battery-kw,
  Renault-ZOE 215/367/279, Tata-Harrier 0/0 (boş).
- data/ev/opendbc/leaf_can_bus_messages/ (6 DBC, 181 mesaj/1.147 sinyal, GPL-3.0):
  AV-CAN, CAR-can_AZE0, EV-can_AZE0, EV-can_ZE0, EV-can_ZE1, QC-CAN_ALL.
- data/ev/caruspex/ (14 dosya): Leaf ZE0/AZE0 (7 satır), Zoe Ph1 (22), Kangoo ZE (5), Clio V (23)
  PID CSV; opendbc/nissan + ecus CSV; ATTRIBUTION + lisanslar (PID paketleri CC-BY-SA-4.0).
- data/ev/pids/: aynı Leaf+Zoe CSV'leri (29 satır), openleaf Leaf YAML'leri (GPL-3.0),
  iternio Zoe/Zoe2/Twingo JSON'ları (Apache-2.0).
- data/ev/dtc/ (8 JSON + 4 lisans): Nissan DTC — kierandrewett 85, parhipov 142, Libre 32;
  Battery-Emulator — Leaf 204, Ariya 191, Zoe Gen1 110, Gen2 120, Dacia Spring/KZE 7.
- data/ev/refs/battery-emulator/: Leaf/Zoe Gen1/Gen2/Kangoo/Twizy .cpp/.h (GPL-3.0).
- ddt4all lokal: Zoe X10/X10PH2 ve Leaf PZ1A projeleri (oem_renault / Nissan grubu kapsar;
  bu modülde kopyalanmadı). data/obdb/nissan-leaf.json = OBDb Leaf default.json (130/309/149).
- data/automotive9/: 31.268 kod / 10 marka; Nissan 3.409 kod; Tata ve Renault sözlüğü yok.
- Lokal CanZE (data/renault/canze): 4 araç / 82 ECU / 1.065 alan / 3.456 DTC — kopyalanmadı.

Aranan eksikler (BLOCKED-USER-SEARCH):
1. Tata Nexon EV (ve varsa Tiago/Punch/Nexon EV Max) makine-okunur DTC sözlüğü / DTCMaster
   tam dökümü (TDS 20.0/21.0 K2/K3 tabloları; ör. P3069-1C gibi 3 baytlık kodlar) ve varsa
   ECU JSON / ODX / PDX.
2. Renault Zoe Ph2 / E-Tech (ZE 50) ve Ph1 için ddt4all dışı ECU JSON / ODX / PDX; Zoe Ph2
   batarya (LBC) CAN ID / çerçeve dokümanı (lisanslı veya izinli kaynak; lisansı belirt).
3. Nissan Leaf ZE0/AZE0/ZE1 için ODX / PDX / ECU JSON; ZE1 gateway arkası batarya CAN erişimi
   doğrulaması; Leaf 62 kWh e+ gerçek yıllar/veri.
4. Automotive-9'a uygun lisanslı Tata ve Renault DTC sözlükleri; mevcut Leaf/Zoe DTC JSON'ları
   için marka eşleme önerileri.
5. Leaf/Zoe/Nexon için seed-key / 0x27 security-access algoritmaları; 0x31 rutin ve 0x2F
   aktüatör tanımlarının makine-okunur hâli (Nexon ROUTINE_CONTROL.md var, JSON değil).
6. Gerçek araç doğrulaması için lisanslı CAN trace / log / fixture (araç+adapter) — donanım
   olmadan BLOCKED-HARDWARE.

Aranacak kaynak türleri: GitHub/GitLab repoları (OBDb, Caruspex, openleaf, Battery-Emulator,
TDS/Tata servis dokümanları, ddt4all/PyRen arşivleri), OBDb signalsetleri, DBC/CAN veritabanları,
ODX/PDX, ECU JSON/XML, DTC JSON/CSV, PID CSV/YAML/JSON, seed-key/routine tanımları, forum ve
servis arşivleri.
Arama ipuçları: "TDS 20.0 Unified_PIDs", "tblDTCMaster_K2", "tblDTCMaster_K3", "P3069-1C",
"Kanger 2.0", "Kanger 3.0", "X10 X10PH2 ddt4all", "Zoe ZE50 LBC CAN", "LEAF_HVBAT_SOH",
"79B 7BB 2161", "P33E2", "OpenLeaf leaf_ze1", "NISSAN-LEAF-BATTERY".
Beklenen çıktı formatı: kaynak URL + lisans + commit/tarih + dosya türü + ilgili model/ECU +
indirilebilir ham dosya/bağlantı listesi; bulunamayanlar için "bulunamadı" notu.
```

## 8. Test kanıtı

**Komut 1 (hedefli, `--nocapture`):**

```bash
export PATH="$HOME/.cargo/bin:$PATH"
cargo test --offline --locked -p openlaunch-core oem_ev -- --nocapture
```

**Sonuç:** `test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 319 filtered out; finished in 0.56s`
(derleme 14.58 s). Testler:
- `oem_ev::tests::catalog_invariants`
- `oem_ev::tests::scan_ev_dir_aggregates_dbc_caruspex_obdb_pids_dtc_and_other_files`
- `oem_ev::tests::pid_csv_row_counting_skips_comments_header_and_blanks`
- `oem_ev::tests::ev_report_json_is_deterministic_and_carries_sources`
- `oem_ev::tests::ev_dtc_lookup_respects_brand_mapping_and_ignores_other_manufacturers`
- `oem_ev::tests::real_data_ev_smoke` (data/ev yoksa erken döner; burada gerçek veriyle koştu)

**Gerçek smoke satırları (özet):**

```text
oem_ev smoke: root=../../data/ev dbc_files=6 dbc_messages=181 dbc_signals=1147 caruspex_files=14 obdb_files=3 obdb_commands=345 obdb_signals=676 battery_signals=428 pid_csv_files=2 pid_csv_rows=29 dtc_files=8 other_files=57
oem_ev source: caruspex caruspex_files=14
oem_ev source: dtc dtc_files=8 other_files=4
oem_ev source: nexon other_files=22
oem_ev source: obdb obdb_files=3 obdb_commands=345 obdb_signals=676 battery_signals=428 other_files=9
oem_ev source: opendbc dbc_files=6 dbc_messages=181 dbc_signals=1147 other_files=2
oem_ev source: pids pid_csv_files=2 pid_csv_rows=29 other_files=10
oem_ev source: refs other_files=10
oem_ev parse: dbc_parsed=6 dbc_failed=0 obdb_parsed=3 obdb_empty=1 obdb_failed=0
oem_ev local obdb leaf: path=../../data/obdb/nissan-leaf.json commands=130 signals=309 battery_signals=149 obdb_battery_signals=110
oem_ev auto9: dir=../../data/automotive9 total=31268 manufacturers=10 Nissan=Some(3409) Tata=None Renault=None P0300=[("Nissan", "Random/Multiple Cylinder Misfire Detected")] U1000=[("Nissan", "SCP (J1850) Invalid or Missing Data for Primary Id")] P0A0D=[]
```

**Komut 2 (tam workspace):**

```bash
export PATH="$HOME/.cargo/bin:$PATH"
cargo test --workspace --offline --locked
```

**Sonuç:** `openlaunch-core` **325 passed; 0 failed** (10.53 s) · `openlaunch-cli` **38 passed; 0 failed** · `openlaunch-can-sim`/`openlaunch-doip-sim`/`openlaunch-sim` 0 test · doc-tests 0. Toplam **363 test, 0 hata**. Loglar: `/tmp/opencode/ev_test_targeted.log`, `/tmp/opencode/ev_test_workspace.log`.

**Değişen dosyalar:** `crates/openlaunch-core/src/oem_ev.rs` (yeni modül), `docs/gaps_ev.md` (bu rapor), lokal gitignored `data/ev/**` (90 dosya / 2.963.070 B). Paylaşılan dosyalara dokunulmadı; git komutu çalıştırılmadı.

**Ana CLI entegrasyon API notları (`oem_ev`):**
- `EvTier { A, B }`, `EvTier::as_str() -> &'static str`
- `EvModel { id, brand, model, years, platform, tier }`
- `EV_MODELS: &[EvModel]` (11 kayıt; marka sırası tata, renault, nissan)
- `tier_a_models() -> Vec<&'static EvModel>`, `tier_b_models() -> Vec<&'static EvModel>`, `models_by_brand(brand: &str) -> Vec<&'static EvModel>` (case-insensitive/trim), `model_by_id(id: &str) -> Option<&'static EvModel>` (case-insensitive/trim)
- `EvSources { root, dbc_files, dbc_messages, dbc_signals, caruspex_files, obdb_files, obdb_commands, obdb_signals, battery_signals, pid_csv_files, pid_csv_rows, dtc_files, other_files }`, `EvSources::to_json() -> Json`
- `scan_ev_dir(dir: &str) -> Result<EvSources>` (eksik/okunamayan/dizin olmayan yol → `Error::Io`)
- `ev_report_json(sources: Option<&EvSources>) -> Json` (`models_total`, `tier_a_total`, `tier_b_total`, `brands[{brand,models,tier_a,tier_b}]`, `models[{id,brand,model,years,platform,tier}]`, opsiyonel `sources`)
- `ev_dtc_lookup(auto9: &Auto9Db, code: &str) -> Vec<(String, String)>` (`tata`→`renault`→`nissan` sırası, tekilleştirilmiş)
- Ek sabit: `EV_BATTERY_KEYWORDS: [&str; 10] = ["batt","soc","soh","cell","pack","kwh","volt","charge","range","temp"]`

## 9. Ek: dosya bazlı indirme ledger'ı (90 dosya)

| # | Kaynak repo | Commit SHA | Ham URL | Lokal `data/ev/` yolu | Lisans | Bayt |
| ---: | :--- | :--- | :--- | :--- | :--- | ---: |
| 1 | `amethyst8118/NexonEV-ECU-PIDs` | `c3d5332a8d6ac2a7f9a79494346d60c465a7893c` | https://raw.githubusercontent.com/amethyst8118/NexonEV-ECU-PIDs/c3d5332a8d6ac2a7f9a79494346d60c465a7893c/CELL_BALANCING.md | `data/ev/nexon/CELL_BALANCING.md` | yok (license:null; PLAN §10 kişisel/ticari olmayan kullanım) | 9,555 |
| 2 | `amethyst8118/NexonEV-ECU-PIDs` | `c3d5332a8d6ac2a7f9a79494346d60c465a7893c` | https://raw.githubusercontent.com/amethyst8118/NexonEV-ECU-PIDs/c3d5332a8d6ac2a7f9a79494346d60c465a7893c/DECODE_TABLES.md | `data/ev/nexon/DECODE_TABLES.md` | yok (license:null; PLAN §10 kişisel/ticari olmayan kullanım) | 135,349 |
| 3 | `amethyst8118/NexonEV-ECU-PIDs` | `c3d5332a8d6ac2a7f9a79494346d60c465a7893c` | https://raw.githubusercontent.com/amethyst8118/NexonEV-ECU-PIDs/c3d5332a8d6ac2a7f9a79494346d60c465a7893c/Nexon_EV_All_PIDs.md | `data/ev/nexon/Nexon_EV_All_PIDs.md` | yok (license:null; PLAN §10 kişisel/ticari olmayan kullanım) | 63,174 |
| 4 | `amethyst8118/NexonEV-ECU-PIDs` | `c3d5332a8d6ac2a7f9a79494346d60c465a7893c` | https://raw.githubusercontent.com/amethyst8118/NexonEV-ECU-PIDs/c3d5332a8d6ac2a7f9a79494346d60c465a7893c/READING_DTCS.md | `data/ev/nexon/READING_DTCS.md` | yok (license:null; PLAN §10 kişisel/ticari olmayan kullanım) | 5,781 |
| 5 | `amethyst8118/NexonEV-ECU-PIDs` | `c3d5332a8d6ac2a7f9a79494346d60c465a7893c` | https://raw.githubusercontent.com/amethyst8118/NexonEV-ECU-PIDs/c3d5332a8d6ac2a7f9a79494346d60c465a7893c/ROUTINE_CONTROL.md | `data/ev/nexon/ROUTINE_CONTROL.md` | yok (license:null; PLAN §10 kişisel/ticari olmayan kullanım) | 18,259 |
| 6 | `amethyst8118/NexonEV-ECU-PIDs` | `c3d5332a8d6ac2a7f9a79494346d60c465a7893c` | https://raw.githubusercontent.com/amethyst8118/NexonEV-ECU-PIDs/c3d5332a8d6ac2a7f9a79494346d60c465a7893c/carscanner/README.md | `data/ev/nexon/carscanner/README.md` | yok (license:null; PLAN §10 kişisel/ticari olmayan kullanım) | 6,632 |
| 7 | `amethyst8118/NexonEV-ECU-PIDs` | `c3d5332a8d6ac2a7f9a79494346d60c465a7893c` | https://raw.githubusercontent.com/amethyst8118/NexonEV-ECU-PIDs/c3d5332a8d6ac2a7f9a79494346d60c465a7893c/carscanner/nexon-ev/BMS.csp | `data/ev/nexon/carscanner/nexon-ev/BMS.csp` | yok (license:null; PLAN §10 kişisel/ticari olmayan kullanım) | 14,821 |
| 8 | `amethyst8118/NexonEV-ECU-PIDs` | `c3d5332a8d6ac2a7f9a79494346d60c465a7893c` | https://raw.githubusercontent.com/amethyst8118/NexonEV-ECU-PIDs/c3d5332a8d6ac2a7f9a79494346d60c465a7893c/carscanner/nexon-ev/DCDC.csp | `data/ev/nexon/carscanner/nexon-ev/DCDC.csp` | yok (license:null; PLAN §10 kişisel/ticari olmayan kullanım) | 7,088 |
| 9 | `amethyst8118/NexonEV-ECU-PIDs` | `c3d5332a8d6ac2a7f9a79494346d60c465a7893c` | https://raw.githubusercontent.com/amethyst8118/NexonEV-ECU-PIDs/c3d5332a8d6ac2a7f9a79494346d60c465a7893c/carscanner/nexon-ev/MCU.csp | `data/ev/nexon/carscanner/nexon-ev/MCU.csp` | yok (license:null; PLAN §10 kişisel/ticari olmayan kullanım) | 5,538 |
| 10 | `amethyst8118/NexonEV-ECU-PIDs` | `c3d5332a8d6ac2a7f9a79494346d60c465a7893c` | https://raw.githubusercontent.com/amethyst8118/NexonEV-ECU-PIDs/c3d5332a8d6ac2a7f9a79494346d60c465a7893c/carscanner/nexon-ev/OBC.csp | `data/ev/nexon/carscanner/nexon-ev/OBC.csp` | yok (license:null; PLAN §10 kişisel/ticari olmayan kullanım) | 10,175 |
| 11 | `amethyst8118/NexonEV-ECU-PIDs` | `c3d5332a8d6ac2a7f9a79494346d60c465a7893c` | https://raw.githubusercontent.com/amethyst8118/NexonEV-ECU-PIDs/c3d5332a8d6ac2a7f9a79494346d60c465a7893c/carscanner/nexon-ev/VECU-battery.csp | `data/ev/nexon/carscanner/nexon-ev/VECU-battery.csp` | yok (license:null; PLAN §10 kişisel/ticari olmayan kullanım) | 9,009 |
| 12 | `amethyst8118/NexonEV-ECU-PIDs` | `c3d5332a8d6ac2a7f9a79494346d60c465a7893c` | https://raw.githubusercontent.com/amethyst8118/NexonEV-ECU-PIDs/c3d5332a8d6ac2a7f9a79494346d60c465a7893c/carscanner/nexon-ev/VECU.csp | `data/ev/nexon/carscanner/nexon-ev/VECU.csp` | yok (license:null; PLAN §10 kişisel/ticari olmayan kullanım) | 84,725 |
| 13 | `amethyst8118/NexonEV-ECU-PIDs` | `c3d5332a8d6ac2a7f9a79494346d60c465a7893c` | https://raw.githubusercontent.com/amethyst8118/NexonEV-ECU-PIDs/c3d5332a8d6ac2a7f9a79494346d60c465a7893c/data/README.md | `data/ev/nexon/data/README.md` | yok (license:null; PLAN §10 kişisel/ticari olmayan kullanım) | 6,706 |
| 14 | `amethyst8118/NexonEV-ECU-PIDs` | `c3d5332a8d6ac2a7f9a79494346d60c465a7893c` | https://raw.githubusercontent.com/amethyst8118/NexonEV-ECU-PIDs/c3d5332a8d6ac2a7f9a79494346d60c465a7893c/data/corrections.json | `data/ev/nexon/data/corrections.json` | yok (license:null; PLAN §10 kişisel/ticari olmayan kullanım) | 2,672 |
| 15 | `amethyst8118/NexonEV-ECU-PIDs` | `c3d5332a8d6ac2a7f9a79494346d60c465a7893c` | https://raw.githubusercontent.com/amethyst8118/NexonEV-ECU-PIDs/c3d5332a8d6ac2a7f9a79494346d60c465a7893c/data/TDS20_BCM_Unified_PIDs.json | `data/ev/nexon/data/TDS20_BCM_Unified_PIDs.json` | yok (license:null; PLAN §10 kişisel/ticari olmayan kullanım) | 450,227 |
| 16 | `amethyst8118/NexonEV-ECU-PIDs` | `c3d5332a8d6ac2a7f9a79494346d60c465a7893c` | https://raw.githubusercontent.com/amethyst8118/NexonEV-ECU-PIDs/c3d5332a8d6ac2a7f9a79494346d60c465a7893c/data/TDS20_BMS_Unified_PIDs.json | `data/ev/nexon/data/TDS20_BMS_Unified_PIDs.json` | yok (license:null; PLAN §10 kişisel/ticari olmayan kullanım) | 100,345 |
| 17 | `amethyst8118/NexonEV-ECU-PIDs` | `c3d5332a8d6ac2a7f9a79494346d60c465a7893c` | https://raw.githubusercontent.com/amethyst8118/NexonEV-ECU-PIDs/c3d5332a8d6ac2a7f9a79494346d60c465a7893c/data/TDS20_DCDC_Unified_PIDs.json | `data/ev/nexon/data/TDS20_DCDC_Unified_PIDs.json` | yok (license:null; PLAN §10 kişisel/ticari olmayan kullanım) | 37,366 |
| 18 | `amethyst8118/NexonEV-ECU-PIDs` | `c3d5332a8d6ac2a7f9a79494346d60c465a7893c` | https://raw.githubusercontent.com/amethyst8118/NexonEV-ECU-PIDs/c3d5332a8d6ac2a7f9a79494346d60c465a7893c/data/TDS20_IMMO_Unified_PIDs.json | `data/ev/nexon/data/TDS20_IMMO_Unified_PIDs.json` | yok (license:null; PLAN §10 kişisel/ticari olmayan kullanım) | 40,225 |
| 19 | `amethyst8118/NexonEV-ECU-PIDs` | `c3d5332a8d6ac2a7f9a79494346d60c465a7893c` | https://raw.githubusercontent.com/amethyst8118/NexonEV-ECU-PIDs/c3d5332a8d6ac2a7f9a79494346d60c465a7893c/data/TDS20_MCU_Unified_PIDs.json | `data/ev/nexon/data/TDS20_MCU_Unified_PIDs.json` | yok (license:null; PLAN §10 kişisel/ticari olmayan kullanım) | 26,529 |
| 20 | `amethyst8118/NexonEV-ECU-PIDs` | `c3d5332a8d6ac2a7f9a79494346d60c465a7893c` | https://raw.githubusercontent.com/amethyst8118/NexonEV-ECU-PIDs/c3d5332a8d6ac2a7f9a79494346d60c465a7893c/data/TDS20_OBC_Unified_PIDs.json | `data/ev/nexon/data/TDS20_OBC_Unified_PIDs.json` | yok (license:null; PLAN §10 kişisel/ticari olmayan kullanım) | 120,887 |
| 21 | `amethyst8118/NexonEV-ECU-PIDs` | `c3d5332a8d6ac2a7f9a79494346d60c465a7893c` | https://raw.githubusercontent.com/amethyst8118/NexonEV-ECU-PIDs/c3d5332a8d6ac2a7f9a79494346d60c465a7893c/data/TDS20_PEPS_Unified_PIDs.json | `data/ev/nexon/data/TDS20_PEPS_Unified_PIDs.json` | yok (license:null; PLAN §10 kişisel/ticari olmayan kullanım) | 183,536 |
| 22 | `amethyst8118/NexonEV-ECU-PIDs` | `c3d5332a8d6ac2a7f9a79494346d60c465a7893c` | https://raw.githubusercontent.com/amethyst8118/NexonEV-ECU-PIDs/c3d5332a8d6ac2a7f9a79494346d60c465a7893c/data/TDS20_VECU_Unified_PIDs.json | `data/ev/nexon/data/TDS20_VECU_Unified_PIDs.json` | yok (license:null; PLAN §10 kişisel/ticari olmayan kullanım) | 611,642 |
| 23 | `OBDb/Nissan-Leaf` | `b977d8e21dc33c448c93be751ab9a7ae7b6c6c9b` | https://raw.githubusercontent.com/OBDb/Nissan-Leaf/b977d8e21dc33c448c93be751ab9a7ae7b6c6c9b/signalsets/v3/default.json | `data/ev/obdb/Nissan-Leaf/signalsets/v3/default.json` | CC-BY-SA-4.0 | 76,999 |
| 24 | `OBDb/Nissan-Leaf` | `b977d8e21dc33c448c93be751ab9a7ae7b6c6c9b` | https://raw.githubusercontent.com/OBDb/Nissan-Leaf/b977d8e21dc33c448c93be751ab9a7ae7b6c6c9b/generations.yaml | `data/ev/obdb/Nissan-Leaf/generations.yaml` | CC-BY-SA-4.0 | 5,167 |
| 25 | `OBDb/Nissan-Leaf` | `b977d8e21dc33c448c93be751ab9a7ae7b6c6c9b` | https://raw.githubusercontent.com/OBDb/Nissan-Leaf/b977d8e21dc33c448c93be751ab9a7ae7b6c6c9b/README.md | `data/ev/obdb/Nissan-Leaf/README.md` | CC-BY-SA-4.0 | 1,829 |
| 26 | `OBDb/Nissan-Leaf` | `b977d8e21dc33c448c93be751ab9a7ae7b6c6c9b` | https://raw.githubusercontent.com/OBDb/Nissan-Leaf/b977d8e21dc33c448c93be751ab9a7ae7b6c6c9b/LICENSE | `data/ev/obdb/Nissan-Leaf/LICENSE` | CC-BY-SA-4.0 | 20,145 |
| 27 | `OBDb/Renault-ZOE` | `a24a88646442b244e45ce13a9f78ad604a786edb` | https://raw.githubusercontent.com/OBDb/Renault-ZOE/a24a88646442b244e45ce13a9f78ad604a786edb/signalsets/v3/default.json | `data/ev/obdb/Renault-ZOE/signalsets/v3/default.json` | CC-BY-SA-4.0 | 90,854 |
| 28 | `OBDb/Renault-ZOE` | `a24a88646442b244e45ce13a9f78ad604a786edb` | https://raw.githubusercontent.com/OBDb/Renault-ZOE/a24a88646442b244e45ce13a9f78ad604a786edb/generations.yaml | `data/ev/obdb/Renault-ZOE/generations.yaml` | CC-BY-SA-4.0 | 2,464 |
| 29 | `OBDb/Renault-ZOE` | `a24a88646442b244e45ce13a9f78ad604a786edb` | https://raw.githubusercontent.com/OBDb/Renault-ZOE/a24a88646442b244e45ce13a9f78ad604a786edb/README.md | `data/ev/obdb/Renault-ZOE/README.md` | CC-BY-SA-4.0 | 1,829 |
| 30 | `OBDb/Renault-ZOE` | `a24a88646442b244e45ce13a9f78ad604a786edb` | https://raw.githubusercontent.com/OBDb/Renault-ZOE/a24a88646442b244e45ce13a9f78ad604a786edb/LICENSE | `data/ev/obdb/Renault-ZOE/LICENSE` | CC-BY-SA-4.0 | 20,145 |
| 31 | `OBDb/Tata-Harrier` | `0fbfac9e04abe73521f8519f164c2efaa0309fb7` | https://raw.githubusercontent.com/OBDb/Tata-Harrier/0fbfac9e04abe73521f8519f164c2efaa0309fb7/signalsets/v3/default.json | `data/ev/obdb/Tata-Harrier/signalsets/v3/default.json` | CC-BY-SA-4.0 | 381 |
| 32 | `OBDb/Tata-Harrier` | `0fbfac9e04abe73521f8519f164c2efaa0309fb7` | https://raw.githubusercontent.com/OBDb/Tata-Harrier/0fbfac9e04abe73521f8519f164c2efaa0309fb7/generations.yaml | `data/ev/obdb/Tata-Harrier/generations.yaml` | CC-BY-SA-4.0 | 2,208 |
| 33 | `OBDb/Tata-Harrier` | `0fbfac9e04abe73521f8519f164c2efaa0309fb7` | https://raw.githubusercontent.com/OBDb/Tata-Harrier/0fbfac9e04abe73521f8519f164c2efaa0309fb7/README.md | `data/ev/obdb/Tata-Harrier/README.md` | CC-BY-SA-4.0 | 1,832 |
| 34 | `OBDb/Tata-Harrier` | `0fbfac9e04abe73521f8519f164c2efaa0309fb7` | https://raw.githubusercontent.com/OBDb/Tata-Harrier/0fbfac9e04abe73521f8519f164c2efaa0309fb7/LICENSE | `data/ev/obdb/Tata-Harrier/LICENSE` | CC-BY-SA-4.0 | 20,145 |
| 35 | `SenseiIssei/Caruspex` | `2f28b1a41973f5711304e7f7663133d4e21007d7` | https://raw.githubusercontent.com/SenseiIssei/Caruspex/2f28b1a41973f5711304e7f7663133d4e21007d7/LICENSE | `data/ev/caruspex/LICENSE` | MIT | 1,068 |
| 36 | `SenseiIssei/Caruspex` | `2f28b1a41973f5711304e7f7663133d4e21007d7` | https://raw.githubusercontent.com/SenseiIssei/Caruspex/2f28b1a41973f5711304e7f7663133d4e21007d7/data/pids/ATTRIBUTION.md | `data/ev/caruspex/ATTRIBUTION.md` | MIT (repo; başlıkta OVMS/opendbc MIT + OBDb atıfı) | 6,983 |
| 37 | `SenseiIssei/Caruspex` | `2f28b1a41973f5711304e7f7663133d4e21007d7` | https://raw.githubusercontent.com/SenseiIssei/Caruspex/2f28b1a41973f5711304e7f7663133d4e21007d7/data/pids/nissan-leaf-ze0-aze0.csv | `data/ev/caruspex/nissan-leaf-ze0-aze0.csv` | CC-BY-SA-4.0 (veri paketi; dosya başlığı) | 3,246 |
| 38 | `SenseiIssei/Caruspex` | `2f28b1a41973f5711304e7f7663133d4e21007d7` | https://raw.githubusercontent.com/SenseiIssei/Caruspex/2f28b1a41973f5711304e7f7663133d4e21007d7/data/pids/renault-zoe-ph1.csv | `data/ev/caruspex/renault-zoe-ph1.csv` | CC-BY-SA-4.0 (veri paketi; dosya başlığı) | 5,395 |
| 39 | `SenseiIssei/Caruspex` | `2f28b1a41973f5711304e7f7663133d4e21007d7` | https://raw.githubusercontent.com/SenseiIssei/Caruspex/2f28b1a41973f5711304e7f7663133d4e21007d7/data/pids/renault-kangoo-ze.csv | `data/ev/caruspex/renault-kangoo-ze.csv` | MIT (repo; başlıkta OVMS/opendbc MIT + OBDb atıfı) | 1,536 |
| 40 | `SenseiIssei/Caruspex` | `2f28b1a41973f5711304e7f7663133d4e21007d7` | https://raw.githubusercontent.com/SenseiIssei/Caruspex/2f28b1a41973f5711304e7f7663133d4e21007d7/data/pids/renault-clio-5.csv | `data/ev/caruspex/renault-clio-5.csv` | MIT (repo; başlıkta OVMS/opendbc MIT + OBDb atıfı) | 5,840 |
| 41 | `SenseiIssei/Caruspex` | `2f28b1a41973f5711304e7f7663133d4e21007d7` | https://raw.githubusercontent.com/SenseiIssei/Caruspex/2f28b1a41973f5711304e7f7663133d4e21007d7/data/pids/LICENSE-CC-BY-SA-4.0 | `data/ev/caruspex/LICENSE-CC-BY-SA-4.0` | CC-BY-SA-4.0 (metin) | 20,145 |
| 42 | `SenseiIssei/Caruspex` | `2f28b1a41973f5711304e7f7663133d4e21007d7` | https://raw.githubusercontent.com/SenseiIssei/Caruspex/2f28b1a41973f5711304e7f7663133d4e21007d7/data/pids/LICENSE-OVMS | `data/ev/caruspex/LICENSE-OVMS` | MIT (metin) | 3,085 |
| 43 | `SenseiIssei/Caruspex` | `2f28b1a41973f5711304e7f7663133d4e21007d7` | https://raw.githubusercontent.com/SenseiIssei/Caruspex/2f28b1a41973f5711304e7f7663133d4e21007d7/data/pids/LICENSE-evDash | `data/ev/caruspex/LICENSE-evDash` | MIT (metin) | 1,065 |
| 44 | `SenseiIssei/Caruspex` | `2f28b1a41973f5711304e7f7663133d4e21007d7` | https://raw.githubusercontent.com/SenseiIssei/Caruspex/2f28b1a41973f5711304e7f7663133d4e21007d7/data/opendbc/opendbc-nissan-leaf.csv | `data/ev/caruspex/opendbc-nissan-leaf.csv` | MIT (opendbc) | 1,290 |
| 45 | `SenseiIssei/Caruspex` | `2f28b1a41973f5711304e7f7663133d4e21007d7` | https://raw.githubusercontent.com/SenseiIssei/Caruspex/2f28b1a41973f5711304e7f7663133d4e21007d7/data/opendbc/opendbc-nissan.csv | `data/ev/caruspex/opendbc-nissan.csv` | MIT (opendbc) | 1,387 |
| 46 | `SenseiIssei/Caruspex` | `2f28b1a41973f5711304e7f7663133d4e21007d7` | https://raw.githubusercontent.com/SenseiIssei/Caruspex/2f28b1a41973f5711304e7f7663133d4e21007d7/data/opendbc/LICENSE | `data/ev/caruspex/opendbc-LICENSE` | MIT (opendbc) | 1,059 |
| 47 | `SenseiIssei/Caruspex` | `2f28b1a41973f5711304e7f7663133d4e21007d7` | https://raw.githubusercontent.com/SenseiIssei/Caruspex/2f28b1a41973f5711304e7f7663133d4e21007d7/data/ecus/nissan.csv | `data/ev/caruspex/nissan-ecus.csv` | MIT (repo; başlıkta OVMS/opendbc MIT + OBDb atıfı) | 5,168 |
| 48 | `SenseiIssei/Caruspex` | `2f28b1a41973f5711304e7f7663133d4e21007d7` | https://raw.githubusercontent.com/SenseiIssei/Caruspex/2f28b1a41973f5711304e7f7663133d4e21007d7/data/ecus/renault.csv | `data/ev/caruspex/renault-ecus.csv` | MIT (repo; başlıkta OVMS/opendbc MIT + OBDb atıfı) | 3,408 |
| 49 | `SenseiIssei/Caruspex` | `2f28b1a41973f5711304e7f7663133d4e21007d7` | https://raw.githubusercontent.com/SenseiIssei/Caruspex/2f28b1a41973f5711304e7f7663133d4e21007d7/data/pids/nissan-leaf-ze0-aze0.csv | `data/ev/pids/nissan-leaf-ze0-aze0.csv` | CC-BY-SA-4.0 (veri paketi; dosya başlığı) | 3,246 |
| 50 | `SenseiIssei/Caruspex` | `2f28b1a41973f5711304e7f7663133d4e21007d7` | https://raw.githubusercontent.com/SenseiIssei/Caruspex/2f28b1a41973f5711304e7f7663133d4e21007d7/data/pids/renault-zoe-ph1.csv | `data/ev/pids/renault-zoe-ph1.csv` | CC-BY-SA-4.0 (veri paketi; dosya başlığı) | 5,395 |
| 51 | `Horizon-Digital-Engineering/openleaf` | `bbe88156a11a551922d435799d243822d7b7d4fd` | https://raw.githubusercontent.com/Horizon-Digital-Engineering/openleaf/bbe88156a11a551922d435799d243822d7b7d4fd/LICENSE | `data/ev/pids/openleaf/LICENSE` | GPL-3.0 (LICENSE; GitHub NOASSERTION) | 35,765 |
| 52 | `Horizon-Digital-Engineering/openleaf` | `bbe88156a11a551922d435799d243822d7b7d4fd` | https://raw.githubusercontent.com/Horizon-Digital-Engineering/openleaf/bbe88156a11a551922d435799d243822d7b7d4fd/pids/leaf.yaml | `data/ev/pids/openleaf/leaf.yaml` | GPL-3.0 (LICENSE; GitHub NOASSERTION) | 864 |
| 53 | `Horizon-Digital-Engineering/openleaf` | `bbe88156a11a551922d435799d243822d7b7d4fd` | https://raw.githubusercontent.com/Horizon-Digital-Engineering/openleaf/bbe88156a11a551922d435799d243822d7b7d4fd/pids/leaf_aze0.yaml | `data/ev/pids/openleaf/leaf_aze0.yaml` | GPL-3.0 (LICENSE; GitHub NOASSERTION) | 12,659 |
| 54 | `Horizon-Digital-Engineering/openleaf` | `bbe88156a11a551922d435799d243822d7b7d4fd` | https://raw.githubusercontent.com/Horizon-Digital-Engineering/openleaf/bbe88156a11a551922d435799d243822d7b7d4fd/pids/leaf_ze0.yaml | `data/ev/pids/openleaf/leaf_ze0.yaml` | GPL-3.0 (LICENSE; GitHub NOASSERTION) | 10,876 |
| 55 | `Horizon-Digital-Engineering/openleaf` | `bbe88156a11a551922d435799d243822d7b7d4fd` | https://raw.githubusercontent.com/Horizon-Digital-Engineering/openleaf/bbe88156a11a551922d435799d243822d7b7d4fd/pids/leaf_ze1.yaml | `data/ev/pids/openleaf/leaf_ze1.yaml` | GPL-3.0 (LICENSE; GitHub NOASSERTION) | 12,259 |
| 56 | `Iternio-Planning-AB/ev-obd-pids` | `1cb4f34b1d50208d99de5a0d019667a5340f9f25` | https://raw.githubusercontent.com/Iternio-Planning-AB/ev-obd-pids/1cb4f34b1d50208d99de5a0d019667a5340f9f25/LICENSE | `data/ev/pids/iternio/LICENSE` | Apache-2.0 | 11,357 |
| 57 | `Iternio-Planning-AB/ev-obd-pids` | `1cb4f34b1d50208d99de5a0d019667a5340f9f25` | https://raw.githubusercontent.com/Iternio-Planning-AB/ev-obd-pids/1cb4f34b1d50208d99de5a0d019667a5340f9f25/README.md | `data/ev/pids/iternio/README.md` | Apache-2.0 | 2,778 |
| 58 | `Iternio-Planning-AB/ev-obd-pids` | `1cb4f34b1d50208d99de5a0d019667a5340f9f25` | https://raw.githubusercontent.com/Iternio-Planning-AB/ev-obd-pids/1cb4f34b1d50208d99de5a0d019667a5340f9f25/renault/zoe.json | `data/ev/pids/iternio/renault/zoe.json` | Apache-2.0 | 1,386 |
| 59 | `Iternio-Planning-AB/ev-obd-pids` | `1cb4f34b1d50208d99de5a0d019667a5340f9f25` | https://raw.githubusercontent.com/Iternio-Planning-AB/ev-obd-pids/1cb4f34b1d50208d99de5a0d019667a5340f9f25/renault/zoe2.json | `data/ev/pids/iternio/renault/zoe2.json` | Apache-2.0 | 1,835 |
| 60 | `Iternio-Planning-AB/ev-obd-pids` | `1cb4f34b1d50208d99de5a0d019667a5340f9f25` | https://raw.githubusercontent.com/Iternio-Planning-AB/ev-obd-pids/1cb4f34b1d50208d99de5a0d019667a5340f9f25/renault/twingo_ze.json | `data/ev/pids/iternio/renault/twingo_ze.json` | Apache-2.0 | 1,560 |
| 61 | `kierandrewett/obd` | `687ad3ce83259e92373c12cc2b4c72ac44ea2fa1` | https://raw.githubusercontent.com/kierandrewett/obd/687ad3ce83259e92373c12cc2b4c72ac44ea2fa1/LICENSE | `data/ev/dtc/kierandrewett/LICENSE` | MIT | 1,071 |
| 62 | `kierandrewett/obd` | `687ad3ce83259e92373c12cc2b4c72ac44ea2fa1` | https://raw.githubusercontent.com/kierandrewett/obd/687ad3ce83259e92373c12cc2b4c72ac44ea2fa1/dtc_codes/nissan.json | `data/ev/dtc/kierandrewett/nissan.json` | MIT | 3,508 |
| 63 | `parhipov/OBDScanner` | `af1ca44704281e1ff3e2ed84cb55bd92dd9bb996` | https://raw.githubusercontent.com/parhipov/OBDScanner/af1ca44704281e1ff3e2ed84cb55bd92dd9bb996/LICENSE | `data/ev/dtc/parhipov/LICENSE` | MIT | 1,071 |
| 64 | `parhipov/OBDScanner` | `af1ca44704281e1ff3e2ed84cb55bd92dd9bb996` | https://raw.githubusercontent.com/parhipov/OBDScanner/af1ca44704281e1ff3e2ed84cb55bd92dd9bb996/core/data/dtc/nissan.json | `data/ev/dtc/parhipov/nissan.json` | MIT | 19,706 |
| 65 | `Libre-Diagnosctic/libre-automotive-diagnostic` | `9c391ea5abf308b0691b60d647d1f30c02835235` | https://raw.githubusercontent.com/Libre-Diagnosctic/libre-automotive-diagnostic/9c391ea5abf308b0691b60d647d1f30c02835235/LICENSE | `data/ev/dtc/libre-diagnostic/LICENSE` | AGPL-3.0 | 34,523 |
| 66 | `Libre-Diagnosctic/libre-automotive-diagnostic` | `9c391ea5abf308b0691b60d647d1f30c02835235` | https://raw.githubusercontent.com/Libre-Diagnosctic/libre-automotive-diagnostic/9c391ea5abf308b0691b60d647d1f30c02835235/assets/manufacturer_specific_dtc/nissan.json | `data/ev/dtc/libre-diagnostic/nissan.json` | AGPL-3.0 | 1,640 |
| 67 | `dalathegreat/Battery-Emulator` | `fa587267c16976ebf477fdbf35f504a378abf7c2` | https://raw.githubusercontent.com/dalathegreat/Battery-Emulator/fa587267c16976ebf477fdbf35f504a378abf7c2/LICENSE | `data/ev/dtc/battery-emulator/LICENSE` | GPL-3.0 | 35,149 |
| 68 | `dalathegreat/Battery-Emulator` | `fa587267c16976ebf477fdbf35f504a378abf7c2` | https://raw.githubusercontent.com/dalathegreat/Battery-Emulator/fa587267c16976ebf477fdbf35f504a378abf7c2/web_data/dtc/nissan_leaf_dtc.json | `data/ev/dtc/battery-emulator/nissan_leaf_dtc.json` | GPL-3.0 | 19,441 |
| 69 | `dalathegreat/Battery-Emulator` | `fa587267c16976ebf477fdbf35f504a378abf7c2` | https://raw.githubusercontent.com/dalathegreat/Battery-Emulator/fa587267c16976ebf477fdbf35f504a378abf7c2/web_data/dtc/nissan_ariya.json | `data/ev/dtc/battery-emulator/nissan_ariya.json` | GPL-3.0 | 19,861 |
| 70 | `dalathegreat/Battery-Emulator` | `fa587267c16976ebf477fdbf35f504a378abf7c2` | https://raw.githubusercontent.com/dalathegreat/Battery-Emulator/fa587267c16976ebf477fdbf35f504a378abf7c2/web_data/dtc/renault_zoe_gen1_dtc.json | `data/ev/dtc/battery-emulator/renault_zoe_gen1_dtc.json` | GPL-3.0 | 8,118 |
| 71 | `dalathegreat/Battery-Emulator` | `fa587267c16976ebf477fdbf35f504a378abf7c2` | https://raw.githubusercontent.com/dalathegreat/Battery-Emulator/fa587267c16976ebf477fdbf35f504a378abf7c2/web_data/dtc/renault_zoe_gen2_dtc.json | `data/ev/dtc/battery-emulator/renault_zoe_gen2_dtc.json` | GPL-3.0 | 8,504 |
| 72 | `dalathegreat/Battery-Emulator` | `fa587267c16976ebf477fdbf35f504a378abf7c2` | https://raw.githubusercontent.com/dalathegreat/Battery-Emulator/fa587267c16976ebf477fdbf35f504a378abf7c2/web_data/dtc/cmfa_dacia_spring_renault_kze_dtc.json | `data/ev/dtc/battery-emulator/cmfa_dacia_spring_renault_kze_dtc.json` | GPL-3.0 | 481 |
| 73 | `dalathegreat/Battery-Emulator` | `fa587267c16976ebf477fdbf35f504a378abf7c2` | https://raw.githubusercontent.com/dalathegreat/Battery-Emulator/fa587267c16976ebf477fdbf35f504a378abf7c2/Software/src/battery/NISSAN-LEAF-BATTERY.cpp | `data/ev/refs/battery-emulator/NISSAN-LEAF-BATTERY.cpp` | GPL-3.0 | 96,764 |
| 74 | `dalathegreat/Battery-Emulator` | `fa587267c16976ebf477fdbf35f504a378abf7c2` | https://raw.githubusercontent.com/dalathegreat/Battery-Emulator/fa587267c16976ebf477fdbf35f504a378abf7c2/Software/src/battery/NISSAN-LEAF-BATTERY.h | `data/ev/refs/battery-emulator/NISSAN-LEAF-BATTERY.h` | GPL-3.0 | 34,058 |
| 75 | `dalathegreat/Battery-Emulator` | `fa587267c16976ebf477fdbf35f504a378abf7c2` | https://raw.githubusercontent.com/dalathegreat/Battery-Emulator/fa587267c16976ebf477fdbf35f504a378abf7c2/Software/src/battery/RENAULT-ZOE-GEN1-BATTERY.cpp | `data/ev/refs/battery-emulator/RENAULT-ZOE-GEN1-BATTERY.cpp` | GPL-3.0 | 12,808 |
| 76 | `dalathegreat/Battery-Emulator` | `fa587267c16976ebf477fdbf35f504a378abf7c2` | https://raw.githubusercontent.com/dalathegreat/Battery-Emulator/fa587267c16976ebf477fdbf35f504a378abf7c2/Software/src/battery/RENAULT-ZOE-GEN1-BATTERY.h | `data/ev/refs/battery-emulator/RENAULT-ZOE-GEN1-BATTERY.h` | GPL-3.0 | 5,215 |
| 77 | `dalathegreat/Battery-Emulator` | `fa587267c16976ebf477fdbf35f504a378abf7c2` | https://raw.githubusercontent.com/dalathegreat/Battery-Emulator/fa587267c16976ebf477fdbf35f504a378abf7c2/Software/src/battery/RENAULT-ZOE-GEN2-BATTERY.cpp | `data/ev/refs/battery-emulator/RENAULT-ZOE-GEN2-BATTERY.cpp` | GPL-3.0 | 28,458 |
| 78 | `dalathegreat/Battery-Emulator` | `fa587267c16976ebf477fdbf35f504a378abf7c2` | https://raw.githubusercontent.com/dalathegreat/Battery-Emulator/fa587267c16976ebf477fdbf35f504a378abf7c2/Software/src/battery/RENAULT-ZOE-GEN2-BATTERY.h | `data/ev/refs/battery-emulator/RENAULT-ZOE-GEN2-BATTERY.h` | GPL-3.0 | 14,371 |
| 79 | `dalathegreat/Battery-Emulator` | `fa587267c16976ebf477fdbf35f504a378abf7c2` | https://raw.githubusercontent.com/dalathegreat/Battery-Emulator/fa587267c16976ebf477fdbf35f504a378abf7c2/Software/src/battery/RENAULT-KANGOO-BATTERY.cpp | `data/ev/refs/battery-emulator/RENAULT-KANGOO-BATTERY.cpp` | GPL-3.0 | 10,563 |
| 80 | `dalathegreat/Battery-Emulator` | `fa587267c16976ebf477fdbf35f504a378abf7c2` | https://raw.githubusercontent.com/dalathegreat/Battery-Emulator/fa587267c16976ebf477fdbf35f504a378abf7c2/Software/src/battery/RENAULT-KANGOO-BATTERY.h | `data/ev/refs/battery-emulator/RENAULT-KANGOO-BATTERY.h` | GPL-3.0 | 3,414 |
| 81 | `dalathegreat/Battery-Emulator` | `fa587267c16976ebf477fdbf35f504a378abf7c2` | https://raw.githubusercontent.com/dalathegreat/Battery-Emulator/fa587267c16976ebf477fdbf35f504a378abf7c2/Software/src/battery/RENAULT-TWIZY.cpp | `data/ev/refs/battery-emulator/RENAULT-TWIZY.cpp` | GPL-3.0 | 6,160 |
| 82 | `dalathegreat/Battery-Emulator` | `fa587267c16976ebf477fdbf35f504a378abf7c2` | https://raw.githubusercontent.com/dalathegreat/Battery-Emulator/fa587267c16976ebf477fdbf35f504a378abf7c2/Software/src/battery/RENAULT-TWIZY.h | `data/ev/refs/battery-emulator/RENAULT-TWIZY.h` | GPL-3.0 | 1,174 |
| 83 | `dalathegreat/leaf_can_bus_messages` | `6eca0f8d2f2103412b160f241f7e14e9181fecad` | https://raw.githubusercontent.com/dalathegreat/leaf_can_bus_messages/6eca0f8d2f2103412b160f241f7e14e9181fecad/LICENSE | `data/ev/opendbc/leaf_can_bus_messages/LICENSE` | GPL-3.0 | 35,149 |
| 84 | `dalathegreat/leaf_can_bus_messages` | `6eca0f8d2f2103412b160f241f7e14e9181fecad` | https://raw.githubusercontent.com/dalathegreat/leaf_can_bus_messages/6eca0f8d2f2103412b160f241f7e14e9181fecad/README.md | `data/ev/opendbc/leaf_can_bus_messages/README.md` | GPL-3.0 | 3,695 |
| 85 | `dalathegreat/leaf_can_bus_messages` | `6eca0f8d2f2103412b160f241f7e14e9181fecad` | https://raw.githubusercontent.com/dalathegreat/leaf_can_bus_messages/6eca0f8d2f2103412b160f241f7e14e9181fecad/AV-CAN.dbc | `data/ev/opendbc/leaf_can_bus_messages/AV-CAN.dbc` | GPL-3.0 | 3,389 |
| 86 | `dalathegreat/leaf_can_bus_messages` | `6eca0f8d2f2103412b160f241f7e14e9181fecad` | https://raw.githubusercontent.com/dalathegreat/leaf_can_bus_messages/6eca0f8d2f2103412b160f241f7e14e9181fecad/CAR-can_AZE0.dbc | `data/ev/opendbc/leaf_can_bus_messages/CAR-can_AZE0.dbc` | GPL-3.0 | 41,040 |
| 87 | `dalathegreat/leaf_can_bus_messages` | `6eca0f8d2f2103412b160f241f7e14e9181fecad` | https://raw.githubusercontent.com/dalathegreat/leaf_can_bus_messages/6eca0f8d2f2103412b160f241f7e14e9181fecad/EV-can_AZE0.dbc | `data/ev/opendbc/leaf_can_bus_messages/EV-can_AZE0.dbc` | GPL-3.0 | 44,218 |
| 88 | `dalathegreat/leaf_can_bus_messages` | `6eca0f8d2f2103412b160f241f7e14e9181fecad` | https://raw.githubusercontent.com/dalathegreat/leaf_can_bus_messages/6eca0f8d2f2103412b160f241f7e14e9181fecad/EV-can_ZE0.dbc | `data/ev/opendbc/leaf_can_bus_messages/EV-can_ZE0.dbc` | GPL-3.0 | 36,441 |
| 89 | `dalathegreat/leaf_can_bus_messages` | `6eca0f8d2f2103412b160f241f7e14e9181fecad` | https://raw.githubusercontent.com/dalathegreat/leaf_can_bus_messages/6eca0f8d2f2103412b160f241f7e14e9181fecad/EV-can_ZE1.dbc | `data/ev/opendbc/leaf_can_bus_messages/EV-can_ZE1.dbc` | GPL-3.0 | 58,375 |
| 90 | `dalathegreat/leaf_can_bus_messages` | `6eca0f8d2f2103412b160f241f7e14e9181fecad` | https://raw.githubusercontent.com/dalathegreat/leaf_can_bus_messages/6eca0f8d2f2103412b160f241f7e14e9181fecad/QC-CAN_ALL.dbc | `data/ev/opendbc/leaf_can_bus_messages/QC-CAN_ALL.dbc` | GPL-3.0 | 19,811 |

## Ana ajan entegrasyonu (2026-12-24, main)

- Worktree branch `feat/ev` -> `main` merge (`lib.rs` çakışması `oem_bmw` + `oem_honda` + `oem_mitsubishi` + `oem_nissan` + `oem_lada` + `oem_global` + `oem_rising` + `oem_ev` birlikte çözüldü); ana ajan CLI/MCP entegrasyonu: `oem-ev <dir> [dtc <code> [auto9_dir]]` (`main.rs`), MCP whitelist'e `oem-ev` eklendi; CI fixture smoke satırları (`.github/workflows/ci.yml`).
- Ana dal gerçek smoke:
  - `oem-ev data/ev` -> `models_total=11` (5 Tier A + 6 Tier B; tata 4 [1 A + 3 B], renault 3 [2 A + 1 B], nissan 4 [2 A + 2 B]); `sources`: 6 DBC -> 181 mesaj / 1.147 sinyal, 14 Caruspex, 3 OBDb dosyası -> 345 komut / 676 sinyal / **428 battery sinyali**, 2 PID CSV -> 29 satır, 8 DTC JSON, 57 diğer (90 dosya / 2,83 MiB).
  - `oem-ev data/ev dtc P0300 data/automotive9` -> `count=1`, `manufacturer=Nissan`, `description="Random/Multiple Cylinder Misfire Detected"` (Automotive-9 Nissan 3.409 kod; Tata/Renault eşlemesi yok).
- Lokal `data/obdb/nissan-leaf.json` (76.999 B, 130 komut / 309 sinyal; `oem_ev` battery keyword sayımı 149) ayrıca doğrulandı; kopyalanmadı.
- Toplam ana dal testleri: **366 core + 46 CLI** yeşil.


---

## 7. Son Deep-Search Bulguları ve Kalıcı Kaynaklar (2026-12-24)

- **Lokal (0 MB indirme, bağlanacak — `WP7`):**
  - `data/ev/dtc/` (12 dosya / 150 KB — Renault Zoe Gen1/Gen2, Dacia Spring, Nissan Leaf/Ariya) ortak DTC okuyucuya bağlanacak.
  - `data/ev/nexon/data/TDS20_*.json` (8 Tata Nexon EV ECU: BCM, BMS, DCDC, IMMO, MCU, OBC, PEPS, VECU), `data/ev/pids/` (`nissan-leaf-ze0-aze0.csv`, `renault-zoe-ph1.csv`) ve `data/renault/canze/` (82 ECU / 1.065 alan / 3.456 DTC) simülatör/CLI'ya bağlanacak.
- **Doğrulanmış yeni kaynaklar (indirilip `data/ev/` altına konuldu — `WP8`):**
  - `data/ev/ovms-vehicles/` (`https://github.com/openvehicles/Open-Vehicle-Monitoring-System-3`, 72.55 MB sparse): **52 OVMS v3 araç modülü** (`vehicle_renaultzoe*`, `vehicle_fiat500`, `vehicle_fiatedoblo`, `vehicle_hyundai_ioniq5`, `vehicle_kianiroev`, `vehicle_mgev`, `vehicle_byd_atto3`, `vehicle_vwegolf`, `vehicle_vweup`, `vehicle_bmwi3`, `vehicle_smarteq`, `vehicle_toyota_bz4x`, `vehicle_nissanleaf`, `vehicle_teslamodel3` vb. — gerçek UDS/ISO-TP polling tabloları).
  - `data/global/opendbc-car/` (`https://github.com/commaai/opendbc`, 1.26 MB sparse): 206 dosya (Toyota, Hyundai/Kia, VAG, Ford, Honda, Nissan, Chrysler, GM, Mazda UDS FW query adresleri).
  - `data/ev/iternio-ev-obd-pids/` (`https://github.com/Iternio-Planning-AB/ev-obd-pids`, 164 KB, Apache-2.0): **21 `.json`** ABRP topluluk EV PID listesi (Mini Cooper SE, Ford Mach-E, Opel/GM Bolt vb.).
  - `data/ev/zoeweb/` (`https://github.com/pjpetrov/zoeweb`, 7.8 MB, GPL-3.0): `assets/{Twingo_3_Ph2,Twizy,ZOE,ZOE_Ph2}/*_{Dtcs,Fields,Tests}.csv`.
