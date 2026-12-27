# WP29 Yerel Veri Bütünlük Denetimi 2 — Ford, GM/Opel, Asya, Global, EV & Staged

> **Kapsam:** `data/{ford,gm,hyundai,toyota,honda,nissan,mitsubishi,lada,global,rising,ev,obdb,automotive9,staged}/` + `tools/build_unified_sqlite.py` + `tools/ingestors/*.py`  
> **Yöntem:** Sıfır-varsayım, doğrudan disk taraması ve `data/openlaunch_unified.sqlite` (`?mode=ro` salt-okunur URI) üzerinde gerçek Python sayımları. Hiçbir `.rs`, `.py`, `.json` veya SQLite dosyası değiştirilmemiştir.

---

## 1. Yönetici Özeti ve Kritik Bulgular

`file_ledger` yalnızca dosya başına `sqlite_rows > 0` koşulunu kontrol ettiği için, **69.969+ OBDb/CSS satırının formülü `NULL`**, **1.500+ gerçek ECU CAN TX/RX adresi `ecu_topology` dışında**, **45.005 satırlık `google_sheets` CSV verisi 55 özet satıra indirgenmiş**, **564 Subaru DIT PID/dönüşümü (`dids_pids=0`)**, **90 Ford `6xx-xx-xx` As-Built adresi** ve **`data/staged/wp28_write_routines/`** (12 dosya, 0 satır) tamamen veya kısmen kaçmıştır.

### Hedef Klasörler Genel SQLite Dağılımı (Salt-Okunur Sayım)

| Tablo | Hedef Klasör Satırları | Global SQLite Toplamı | Başlıca Yapısal Eksik / Hata Özeti |
|---|---:|---:|---|
| `dtcs` | 153.715 | 333.112 | `*/dtc/` altında **70+ `QUARANTINED` JSON** (`mytrile` 3.070, `pyobd` 2.066, `tesla` 546, `ariya` 191, `mg` 150, `mazda` 139, `honda` 168 vb.) + `provrb-obdium/code-descriptions.sqlite` (**4.655** kod) atlanmış. |
| `dids_pids` | 287.772 | 572.082 | `global_ev_auto.py` OBDb ayrıştırıcısı **tüm** sinyallerde `formula=None` basıyor (~67.152 satır) ve sinyalleri komut bazında birleştiriyor; `css-vehicle-can-dbc-files` (29.837 satır, %100 `formula=NULL`); `hondascan.db` formül yerine dönüştürücü adını yazıyor (`4.527` boş); `subaru-dit-defs` 564 logger PID'i **0 satır**; `evdash` (1.280) & `ovms` (1.178) `formula=NULL`. |
| `routines` | 37.055 | 85.718 | `gds4all` (**32.702**) ve `zoeweb` (**339**) gerçek verisi sağlam; ancak `erdesigns-delphi-obd` dışındaki **tüm** Ford/GM/Toyota/Honda/Nissan/Mitsubishi/Rising aktif test & rutin kaynakları (örn. `wp28_write_routines`, `BSI_Write_Bench.csv` 477 satır) 0 satır. |
| `proxi_coding` | 6.932 | 89.633 | Ford FORScan `7xx-xx-xx` (**2.979**) tam, ancak **`6xx-xx-xx` (90 adres: `BCMC 6F0`, `DCACA 6F1`, `LDCMA 6F6`, `UCIM 6D1`, `6E3`)** `^7` regex'iyle dışlanmış. `erdesigns` dışında GM/Opel RPO/DID kodlama ve HKMC variant coding yok (`oem-cars-and-trucks.json` 26 coding_block atlanmış). |
| `ecu_topology` | 182 | 401 | **En büyük yapısal açık:** Diskte OBDb (**310** `hdr+rax` çifti), WiCAN (**166** `(model, TX, RX)`), Caruspex (`sensei-caruspex/data/ecus/*.csv`: **625** ECU satırından yalnızca **132**'si), CSS UDS (**1.025** `(make, ecu, tx, rx)`), `gds4all` (`88` `commset`), `ford_uds_studio` (**14** ECU), `lada.json` (**9** ECU) ve FORScan `Module List` / sekme başlıkları (`126` başlık) `ecu_topology` tablosuna **girmemiş**. |
| `ecus` | 23.949 | 63.851 | `wican` 90 araç `brand='generic'`; `honda` `16.331`; `gds4all` `3.097`; `erdesigns` `2.975`. |
| `can_messages` | 22.336 | 55.885 | `staged/google_sheets` (55 CSV / **45.005 satır**) yalnızca **55 özet satıra** indirgenmiş (`load_can_messages`). `honda/opendbc` 8 `.dbc` ve `ford/abraham-dbc/lincoln_mkz.dbc` karantinada. |
| `manuals` | 45.672 | 60.689 | `staged/manuals_pipeline/parsed/turkey_public_manuals.json` (**9 TR/EN kılavuz**) ve `ocr_schematics.json` (**2 şema**) `load_manuals()` içine bağlanmamış (**0 satır**). |
| `seedkey_refs` | 2.828 | 5.869 | `UnlockECU/db.json` (**3.039** girdi → 2.634 birleşik satır + 43 `.cs` algoritması) girmiş (TX/RX CAN ID diskte de yok); **`key-platforms-hmg.json` (6 girdi)** şema anahtarı uyuşmazlığından **0 satır**; `wp28_write_routines` (`ford_uds_studio`, `sid206_toolkit`, `SeedKeyAlgorithm.py`) **0 satır**. |

---

## 2. Klasör Bazlı 7 Boyutlu Denetim Tablosu (Disk vs SQLite)

### 2.1. Genel Özet Matrisi (Klasör x 7 Boyut)

| Klasör | `dtcs` (Disk / SQLite) | `dids_pids` (Disk / SQLite / Formülsüz) | `routines` (Disk / SQLite) | `proxi_coding` (Disk / SQLite) | `ecu_topology` (Disk / SQLite) | `ecus` & `manuals` (SQLite) | Kaçan / Düzeltilecek Ingestor |
|---|---:|---:|---:|---:|---:|---:|---|
| **`data/ford/`** | ~10.600+ / **11.048** (`mazda.json` 139 karantina) | `obdb` 13.926 sig + `openRS` 1.365 + `wp24` / **15.055** (**14.098** formülsüz!) | `wp28` hariç 0 / **0** | `7xx` 2.979 + **`6xx` 90** + `cyanlabs`/`asbuilt` / **6.369** | `caruspex` 65 + `obdb` 38 `hdr+rax` + FORScan 126 sekme / **0** | `ecus=192`, `manuals=51` | `global_ev_auto.py` (OBDb `formula=None`, `hdr+rax` yok); `wp22_ford_ren_toy.py` & `wp24_toy_ford_ren.py` (`6xx-xx-xx` + `Module List` atlanmış); `wp25_topology_chery.py` (`ford/caruspex` yok); `openRS_` 4 `0xTBD` placeholder; `dtc/mazda.json` + `forscan-available-pids.csv` karantina |
| **`data/gm/`** | ~6.569+ / **6.569** | `obdb` 12.919 sig + `Mode22Library` 604 + `corsa_e` + `wp22` / **14.460** (**12.247** formülsüz!) | 0 / **0** | 0 (`erdesigns` hariç) / **0** | `caruspex` 28 + `obdb` 40 `hdr+rax` + `scapy`/GMLAN / **17** | `ecus=0`, `manuals=29` | `global_ev_auto.py` (OBDb `formula=None`, `hdr+rax` yok); `gm/caruspex/ecus/opel.csv` (10) & `GMLAN/decodeData.csv` & `CANsniff.xlsx` & `CAN-analysis.xlsx` & `knownMess.xml` karantina/0 satır |
| **`data/hyundai/`** | `gds4all` + `udt` + `dtc/` (57 JSON karantina!) / **11.912** | `gds4all` **114.309** (`18.494` tekil `(idx,req,conv)`) + `obdb` 33.420 + `Lut` 579 + `Torque` / **49.594** (**5.977** formülsüz) | `gds4all` `24.779` `actuationtestnode` + `7.923` `addfunction` / **32.702** | 0 / **0** | `uds-address` 20 + `caruspex` 35 + `obdb` 19 `hdr+rax` + `gds4all` 88 `commset` / **20** | `ecus=3.231`, `manuals=83` | `honda_hkmc.py` (`currentdatanode` yalnızca `index` ile tekilleştirilmiş: **18.494 → 5.712**; `commset` `ecu_topology`'ye alınmamış); `global_ev_auto.py` (`hyundai/obdb` 5.392 satır `formula=None` ile çiftlenmiş; `hyundai/dtc/` 57 dosya karantinada; `hyundai/caruspex/hyundai.csv` 35 ECU atlanmış) |
| **`data/toyota/`** | ~20.030+ (`kierandrewett_lexus` + `libre_toyota` 85 karantina) / **20.030** | `obdb` 44.020 sig + `pids` + `etnga` / **22.413** (**18.132** formülsüz!) | 0 / **0** | 0 / **0** | `caruspex` 35 + `etnga` 7 + `opendbc` + `obdb` 31 `hdr+rax` / **39** | `ecus=0`, `manuals=53` | `global_ev_auto.py` (`toyota/obdb` 17.914 satır `formula=None`, `hdr+rax` yok); `daihatsu.csv` (3 ECU) & `dtc/` 3 dosya karantinada; `etnga-obd` `formula` alanında `TBD`/`2 bytes` metinleri |
| **`data/honda/`** | `hondascan.db` 36.000 + `dtc/` (168 karantina) / **36.286** | `hondascan.db` 25.833 sig + 3.607 conv + `obdb` 6.513 + `fl5` / **32.725** (**7.674** formülsüz!) | 0 / **0** | 0 / **0** | `caruspex` 22 + `obdb` 16 `hdr+rax` + `hondascan` `can_addresses` 118 / **23** | `ecus=16.331`, `manuals=44.803` | `honda_hkmc.py` (`hondascan.db`: `formula` olarak `converters.equation` yerine `converters.name` yazılmış, **4.527** sinyal formülsüz); `global_ev_auto.py` (`honda/obdb` 2.904 `formula=None`, `hdr+rax` yok); `honda/opendbc` 8 DBC + `accord-can-research` 37 dosya + `wican` `clarity-2018.json` + `dtc/` 4 dosya karantinada |
| **`data/nissan/`** | `dtc/` (`nissan_ariya.json` 191 karantina) + `wp19` / **455** | `obdb` 8.171 sig + `parhipov` 66 + `wp19/22/24` / **5.555** (**5.419** formülsüz!) | 0 / **0** | 0 / **0** | `caruspex` 38 + `obdb` 19 `hdr+rax` / **0** | `ecus=0`, `manuals=18` | `global_ev_auto.py` (`nissan/obdb` 5.215 & `nissan.json` 66 `formula=None`); `nissan/caruspex/nissan.csv` (**38 ECU** 0 satır); `leaf-can-bus-messages/canmsgs.xlsx` (11 sekme) & `nissan_ariya.json` (191 DTC) karantinada |
| **`data/mitsubishi/`** | `dtc/` 36 / **36** | `obdb` 3.065 sig + `libmut/requestID.xml` + `outlander` / **1.154** (**1.130** formülsüz!) | 0 / **0** | 0 / **0** | `caruspex` 23 + `obdb` 37 `hdr+rax` / **0** | `ecus=0`, `manuals=12` | `global_ev_auto.py` (`mitsubishi/obdb` 1.125 `formula=None`); `caruspex/mitsubishi.csv` (**23 ECU** 0 satır); `outlander-2016-4n14.json` & `libmut/requestID.xml` (bozuk XML tokeni) karantinada |
| **`data/lada/`** | `vaz-dtc.json` + `lada.json` / **500** | `lada.json` **4** M74CAN sinyali (`fmt` tam) / **1** (`formula=NULL`) | 0 / **0** | 0 / **0** | `lada.json` **9** ECU adresi (`740`–`79B`) / **0** | `ecus=0`, `manuals=0` | `global_ev_auto.py` (`lada.json` 4 sinyali 1 özet satıra sıkıştırmış, `formula=None`, `modules.addresses` 9 ECU'yu `ecu_topology`'ye almamış) |
| **`data/global/`** | `lucasveneno`, `sensei`, `erdesigns`, `wal33d`, `subaru`, `mytrile`, `pyobd` / **45.688** | `erdesigns` 58.351 + `css` 29.837 (`205.670` sig) + `obdb` 11.540 + `wican` 1.902 + **`subaru-dit` 564** / **99.010** (**38.212** formülsüz!) | `erdesigns` **4.013** (sentetik/şablon karışık) / **4.013** | `erdesigns` **524** (`coding_block`) + `oem-cars-and-trucks` 26 / **524** | `erdesigns` 41 + `wp25` 15 + `opendbc-car` 6 vs Disk: `sensei-caruspex` **625**, `css` **1.025**, `wican` **166**, `obdb` **61** / **62** | `ecus=3.878`, `manuals=445`, `seedkey=11`, `wmi=913`, `trans=5.890` | **Çoklu büyük kaçak:** (1) `subaru-dit-defs/logger/*.xml` **564 PID / 719 dönüşüm** + `FA20DIT_CAN.json` (`dids_pids=0`); (2) `css-vehicle-can-dbc-files` **29.837 `formula=NULL`** ve **1.025 `(make,ecu,tx,rx)` `ecu_topology=0`**; (3) `wican` **1.902 satır `brand='generic'`** & **166 TX/RX `ecu_topology=0`**; (4) `sensei-caruspex/data/` **625 ECU + 1.637 PID** karantinada; (5) `erdesigns` **58+8 JSON karantinada** (`dtc-extended-generic` 2.460, `oem-cars-and-trucks` 1.824 öğe, `wwhobd-dids` 328, `key-platforms-hmg` 6); (6) `provrb-obdium/code-descriptions.sqlite` **4.655 DTC**; (7) `mytrile` 3.070 + `pyobd` 2.066 + `tesla` 546 DTC karantinada |
| **`data/rising/`** | `dtc/` 11 (`mg_dtc.json` 150 karantina) / **11** | `obdb` 2.596 sig + `pids` + `wp23/24` / **3.084** (**1.882** formülsüz!) | 0 / **0** | 0 / **0** | `caruspex` 44 (`mg` 21, `byd` 10, `gwm` 10, `geely` 2, `chery` 1) + `obdb` 23 / **21** | `ecus=221`, `manuals=46` | `global_ev_auto.py` (`rising/obdb` 1.674 & `obdb-china.json` 208 `formula=None`); `caruspex` (`byd.csv` 10, `gwm.csv` 10, `geely.csv` 2, `chery.csv` 1, `rivian.csv` 1) `ecu_topology=0`; `mg_dtc.json` (150 DTC) & `Charger_uds.csv` (491 satır) karantinada |
| **`data/ev/`** | `zoeweb` 3.888 + `dtc/` 608 (`nissan_ariya` 191, `spring` 7 karantina) / **4.496** | `zoeweb` 39.374 + `nexon` 1.547 + `evdash` 1.280 + `ovms` 1.178 + `obdb` 676 sig + `mg` / **44.299** (**3.239** formülsüz!) | `zoeweb` **339** (`*_Tests.csv`) / **339** | 0 / **0** | `obdb` 16 `hdr+rax` + `evdash` `ATSH` (10 dosya) + `ovms` `poll_pid_t` / **0** | `ecus=82`, `manuals=2` | `global_ev_auto.py`: `evdash` (**1.280 satır `formula=NULL`**), `ovms-vehicles` (**1.178 satır `formula=NULL`** + 45 `.json` dev dosyası karantinada), `ev/obdb` (345 `formula=NULL`); `nexon/data/corrections.json` uygulanmamış; `BMW i3 SME PIDs.xlsx` & `MG ZS EV (Imperial).csv` (0 satır) karantinada |
| **`data/obdb/`** | 0 / **0** | `nissan-leaf.json` (130 cmd / 309 sig) / **130** (**130** formülsüz!) | 0 / **0** | 0 / **0** | 10 `hdr+rax` / **0** | `ecus=0`, `manuals=1` | `global_ev_auto.py` (`formula=None`, `ecu_topology=0`) |
| **`data/automotive9/`** | 10 JSON / **31.272** ham (**26.123** `source=automotive9` satırı, 0 kayıp) | 0 / **0** | 0 / **0** | 0 / **0** | 0 / **0** | 0 | **Tam (`OK`):** Tüm 10 JSON (`AlfaRomeo` 29 → `Volkswagen` 9.137) `load_automotive9` ile eksiksiz yüklenmiş. |
| **`data/staged/`** | `manuals` 150 + `beemuu` 187 + `troublecodes` 12 / **373** | `beemuu` 262 + `volvo_p3` 23 + `gists` 7 / **292** (`11` formülsüz) | `ducato` 1 / **1** (`BSI_Write_Bench.csv` 477 satır + `espmk100` 7 satır **0**!) | `vag_pq25` 39 / **39** | `ford_uds_studio/ecus.json` **14** ECU + `gmlan_bible` **180+164+25** satır / **0** | `ecus=14`, `manuals=130`, `seedkey=2.817` | **4 kritik açık:** (1) `wp28_write_routines` (12 dosya, `UNLINKED_DATA`, **0 satır**); (2) `google_sheets` (55 CSV / **45.005 satır** → `build_unified_sqlite.py:5963` yalnızca ilk 5 satırı özetleyip **55 satır** basmış; `volvo_p3_pids__Книга_1.csv` 0 DID); (3) `manuals_pipeline/parsed/turkey_public_manuals.json` (**9 kılavuz**) & `ocr_schematics.json` (**2**) `load_manuals()` içinde yok (**0 satır**); (4) `seedkey_and_routines/hmg-gkflasher` (77 dosya) 0 satır |

---

## 3. Boyutlara Göre Kök Neden Analizi (Satır & Fonksiyon Kanıtlarıyla)

### Boyut 1 — `dtcs`: Karantinadaki 70+ DTC Dosyası ve OBDium SQLite
`build_unified_sqlite.py` (`load_automotive9`, `load_lucasveneno`, `load_sensei`, `load_wal33d`, `load_subaru_dit_dtcs`) ve `honda_hkmc.py` (`hondascan.db` 36.000 + `gds4all` 8.591) ana gövdeyi iyi almış olsa da **onlarca hazır DTC JSON/SQLite dosyası `QUARANTINED` durumundadır**:
- `data/global/provrb-obdium/backend/data/code-descriptions.sqlite`: `codes` tablosunda **4.655** DTC var (`model-pids.sqlite` 127 satır alınmış ama `code-descriptions.sqlite` hiç bağlanmamış).
- `data/global/mytrile-obd-dtc/obd-trouble-codes.json`: **3.070** DTC karantinada (`file_ledger` `QUARANTINED`). (Not: `global_ev_auto.py` başka dosya üzerinden 3.071 satır alsa da `obd-trouble-codes.json` ve `.sqlite` karantinada işaretli.)
- `data/global/pyobd/pyOBD-Mobile/PyOBDMobile/Resources/dtc_codes.json`: **2.066** DTC (`QUARANTINED`, 0 satır).
- `data/global/dtc/dalathegreat_tesla_model3y_dtc.json` (**546**), `parhipov_subaru.json` (**93**), `kierandrewett_suzuki.json` (**10**) — toplam 4 dosya (~666 girdi) karantinada.
- `data/hyundai/dtc/`: `file_ledger`'da **57** dosya `diagnostic DTC/PID dataset present but not wired into unified SQLite importer` nedeniyle karantinada (örn. `battery-emulator-kia-egmp.json` 11 kod).
- `data/nissan/dtc/battery-emulator/nissan_ariya.json` (**191** DTC), `data/rising/dtc/battery-emulator/mg_dtc.json` (**150** DTC), `data/ford/dtc/mazda.json` (**139** DTC), `data/honda/dtc/` (`libre_honda.json` 74 + `parhipov_honda.json` 94 = **168**), `data/toyota/dtc/` (`kierandrewett_lexus.json` 44 + `libre_toyota.json` 41 = **85**), `data/ev/dtc/battery-emulator/cmfa_dacia_spring_renault_kze_dtc.json` (**7**).
- `data/global/erdesigns-delphi-obd/catalogs/_shared/dtc-extended-generic.json`: **2.460** `dtc_extended_data` kaydı (`QUARANTINED`, 0 satır).

### Boyut 2 — `dids_pids` (+ `formula` / `unit` / Enum Ölçekleme)
Buradaki kayıp **proje genelindeki en büyük kalite açığıdır**:

1. **OBDb Signalset'leri (`tools/ingestors/global_ev_auto.py:1124-1231`, `parse_obdb_obj`):**
   - `honda_hkmc.py:1992-2003` (`hyundai/obdb`) her `signal` için ayrı satır açıp `formula = json_compact(fmt)` yazarken (**33.420** satır, formül dolu), `global_ev_auto.py` geri kalan **tüm** 11 `obdb` klasörünü (`ford`, `gm`, `hyundai` ikinci kez, `toyota`, `honda`, `nissan`, `mitsubishi`, `rising`, `ev`, `global`, `data/obdb`) işlerken sinyalleri komut bazında tek satıra sıkıştırır ve **satır 1230'da `"formula": None` sabitler**!
   - Diskteki gerçek `fmt` (`bix`/`len`/`mul`/`div`/`add`/`signed`/`min`/`max`) ve `map` (enum) sayıları vs SQLite:
     - `data/ford/obdb`: Disk **13.926 sinyal** (`fmt=13.926`, `map=278`) → SQLite **12.708 satır (`formula=0`)**
     - `data/gm/obdb`: Disk **12.919 sinyal** (`fmt=12.919`, `map=66`) → SQLite **11.209 satır (`formula=0`)**
     - `data/hyundai/obdb`: Disk **33.420 sinyal** (`fmt=33.420`, `map=224`) → `honda_hkmc` 33.420 formüllü + `global_ev_auto` **5.392 satır (`formula=0`)**
     - `data/toyota/obdb`: Disk **44.020 sinyal** (`fmt=44.020`, `map=572`) → SQLite **17.914 satır (`formula=0`)**
     - `data/honda/obdb`: Disk **6.513 sinyal** (`fmt=6.513`, `map=18`) → SQLite **2.904 satır (`formula=0`)**
     - `data/nissan/obdb`: Disk **8.171 sinyal** (`fmt=8.171`, `map=24`) → SQLite **5.215 satır (`formula=0`)**
     - `data/mitsubishi/obdb`: Disk **3.065 sinyal** (`fmt=3.065`) → SQLite **1.125 satır (`formula=0`)**
     - `data/rising/obdb`: Disk **2.596 sinyal** (`fmt=2.596`) → SQLite **1.674 satır (`formula=0`)**
     - `data/ev/obdb`: Disk **676 sinyal** (`fmt=676`, `map=15`) → SQLite **345 satır (`formula=0`)**
     - `data/global/obdb`: Disk **11.540 sinyal** (`fmt=11.540`, `map=137`) → SQLite **7.970 satır (`formula=0`)**
     - `data/obdb/nissan-leaf.json`: Disk **309 sinyal** (`fmt=309`, `map=6`) → SQLite **130 satır (`formula=0`)**
     - **Toplam OBDb kaybı:** 11 kaynakta **67.152 `obdb_signal` satırında `formula=NULL`** ve **137.155 sinyalin ~70.000'i ayrı satır olarak çözümlenmemiş** (yalnızca `extra.signals` içine gömülü).
2. **`data/global/css-vehicle-can-dbc-files` (652 `uds-requests.json`):**
   - SQLite `dids_pids`'te **29.837** `uds_request` satırının **%100'ü (`29.837/29.837`) `formula=NULL`** (ve 9.554'ü `unit=NULL`). Sebep: `uds-requests.json` içinde `signals[]` ölçekleme bilgisi yok (`sigs_with_fmt=0`); ölçekleme/offset/bit bilgisi eşlik eden 919 `.dbc` dosyasında `can_messages` olarak tutuluyor, `dids_pids` ile birleştirilmemiş.
3. **`data/honda/wp18_deep_hunt/HondaDiagnosticSuite/hondascan/data/hondascan.db` (`honda_hkmc.py:304, 371`):**
   - `hondascan.db` içindeki `converters` tablosunda **3.607** dönüştürücü gerçek `equation` ifadeleri (`(((RAWDATA * 5 / 256) - 0.7500) / 0.00250) * 0.133`), `converter_coefficients` (**6.581**), `converter_map` (**11.947**) ve `converter_states` (**11.448**) barındırıyor.
   - Ancak `honda_hkmc.py:304, 371` `formula` sütununa gerçek `equation` yerine `c["name"]` (ör. `"DSTODO_for_CANFI"`, `"Converter 123"`) yazıyor; **4.527** `can_signal_parts` satırı ise tamamen `formula=NULL` kalmış.
4. **`data/hyundai/gds4all` (`honda_hkmc.py:1114-1297`):**
   - Diskte 2.975 XML içinde **114.309** `currentdatanode` kaydı (`with_req=112.785`, `with_convrule=114.309`) var. Bunlar **18.494** tekil `(index, requestcode, convrule)` ve **13.681** tekil `(index, requestcode)` kombinasyonu oluşturuyor.
   - `honda_hkmc.py:1116` yalnızca `index` anahtarıyla (`live_agg[idx]`) tekilleştirdiği için **5.712** satır çıkmış; **12.782** farklı ECU/protokol `requestcode` + `convrule` varyantı yalnızca ilk karşılaşılan kaydın üzerine yazılarak kaybedilmiş.
   - `gds4all/Lut/*.lut`: **579** `.lut` dosyası `hkmc_lut` olarak `dids_pids`'e girmiş (`formula=NULL`, enum değerleri `description` içinde) — ancak `currentdatanode` satırlarıyla ilişkilendirilmemiş.
5. **`data/global/subaru-dit-defs/logger/*.xml`:**
   - Diskte 5 XML dosyasında (`CB18_Logger_SUBUDS_Experimental.xml` 130 `ecuparam`/177 `conversion`, `DIT_Logger_SUBUDS.xml` 203/251, `FA20DIT_Logger.xml` 78 `parameter`/99, `FA20_Early_Logger.xml` 76/94, `FA24_Early_Logger.xml` 77/98) toplam **564 PID/DID ve 719 `<conversion>` formülü** var + `extras/can/FA20DIT_CAN.json` (1,38 MB) & `FA24_Early_CAN.json` (102 KB) & `*_CAN_RAM.csv`.
   - `build_unified_sqlite.py` (`load_subaru_dit_dtcs`, `load_subaru_dit_can`) yalnızca DTC ve `.dbc`'leri okumuş → **`dids_pids = 0` satır**!
6. **`data/global/meatpi-wican-fw/vehicle_profiles.json` (`build_unified_sqlite.py:4793-4844`):**
   - Diskteki 90 araç, 456 PID ve **1.902** parametrenin formül (`expr=1.902`) ve birimleri (`unit=1.848`) **eksiksiz girmiş**, ancak **tüm 1.902 satır `brand='generic'`** olarak kaydedilmiş (marka ayrıştırılmamış).
7. **`data/ev/evdash` (1.280 satır) & `data/ev/ovms-vehicles` (1.178 satır):**
   - `global_ev_auto.py` iki C++ kaynağından da komut/PID kimliklerini çıkarmış ancak **%100'ünde (`2.458 / 2.458`) `formula=NULL`**; C++ içindeki ölçekleme ifadeleri ayrıştırılmamış ve `ovms-vehicles` altındaki **45** `.json` bileşen tanımı karantinada.
8. **Diğer Eksik PID/Formül Kaynakları:**
   - `data/global/sensei-caruspex/data/pids/*.csv`: **36 CSV / ~1.637 satır** `QUARANTINED` (SQLite'ta yalnızca `data/*/caruspex` kopyalarından 659 satır var).
   - `data/global/erdesigns-delphi-obd/catalogs/_shared/oem-cars-and-trucks.json` (**1.475 DID, 39 live_pid**) ve `catalogs/obd2/wwhobd-dids.json` (**328 WWH-OBD DID**) `QUARANTINED` (0 satır).
   - `data/lada/dtc/parhipov/lada.json`: 4 M74CAN sinyali + tam `fmt` formülleri → 1 satır, `formula=NULL`.
   - `data/ev/nexon/data/corrections.json` (`unit_fix` 6, `unit_add` 6, `suspect` 4) uygulanmamış; `MG ZS EV (Imperial).csv` 0 satır (karantina).
   - `data/mitsubishi/refs/libmut/requestID.xml` (bozuk XML tokeni nedeniyle karantina) ve `outlander-2016-4n14.json` (karantina).

### Boyut 3 — `routines` (`0x2E`/`0x2F`/`0x31` ve Aktif Testler)
- **`data/hyundai/gds4all/decrypted_xef/`:** `wp23_asian_rising.py` tarafından eksiksiz işlenmiş — diskteki `<requestnode request="..."/>` içeren **24.779** `actuationtestnode` + **7.923** `addfunction` = **32.702** satır `routines` tablosunda (`procedure` ve `extra.request_hex` dolu, `safety_class='routine_ref_only'`).
- **`data/ev/zoeweb`:** `*_Tests.csv` dosyalarından **339** `zoeweb_test` satırı eksiksiz girmiş.
- **`data/global/erdesigns-delphi-obd`:** **4.013** satır (`uds_routine` 2.332, `actuator_test` 1.649, `service_routine` 26, `uds_generic_routine` 6) girmiş (ancak büyük kısmı şablon/sentetik tabanlı; `_shared/oem-cars-and-trucks.json` içindeki **98 routine + 123 actuator_test + 63 adaptation** ise `QUARANTINED`/0 satır).
- **Kaçan Gerçek Rutin & Yazma Referansları (`data/staged/wp28_write_routines/`):**
  - `dataset_ledger`'da **`UNLINKED_DATA`** (12 dosya, **0 satır**):
    - `psa/pypsadiag/BSI_Write_Bench.csv`: **477** PSA BSI okuma/yazma/konfigürasyon satırı (**0 satır**).
    - `psa/pypsadiag/espmk100-uds.csv`: **7** ESP Mk100 UDS satırı (**0 satır**).
    - `ford/ford_uds_studio/uds.py`, `ecu_database.py`, `ecus.json`, `SECURITY_ACCESS.md`: Ford UDS `0x10`/`0x27`/`0x22`/`0x2E`/`0x11`/`0x31` servis ve 14 ECU tanımı (**0 satır**).
- **OBDb `0x2E`/`0x2F`/`0x31` Taraması:** 11 OBDb klasöründeki 591 JSON dosyası tarandı; **`0x2E`/`0x2F`/`0x31`/`0x27` komutu = 0** (OBDb yalnızca salt-okunur `0x22`/`0x01` sinyalleri içeriyor). Toyota (`ddb2cat`, `wp23`), Honda (`wp23`), Subaru DIT dosyalarında da `0x2F`/`0x31` aktif test tablosu bulunmadı (`gon7187-techstream` dış araç kodu/boş contract).

### Boyut 4 — `proxi_coding` (Kodlama ve As-Built Blokları)
- **Ford FORScan `.xlsx` (`wp22_ford_ren_toy.py` + `wp24_toy_ford_ren.py`):**
  - Diskteki **23** FORScan çalışma kitabındaki tüm `7xx-xx-xx` adresleri (**2.979** tekil adres = WP22 `2.046` + WP24 `933`) eksiksiz `proxi_coding` tablosuna alınmış.
  - **Kaçan Veri:** Her iki ingestor da regex'i `7` ile başlattığı için (`\b7[0-9A-Fa-f]{2}-...`), çalışma kitaplarındaki **`6xx-xx-xx` modül kodlama adresleri (`BCMC • 6F0`, `DCACA • 6F1`, `LDCMA • 6F6`, `UCIM • 6D1`, `6E3`) = 90 tekil adres** tamamen atlanmış (**0 satır**).
  - `data/ford/asbuilt-explorer`: 18 `CustomCSV` dosyası (~1.656 satır) alınmış (`proxi_coding=1.656`); `Resources/definitions.db` (`CommonCodes`: 164 satır) ayrıca bağlı değil. `cyanlabs` (`1.148` proxi + `55` ecus) ve `apim-asbuilt-decode` (`565` proxi) alınmış.
- **GM/Opel & HKMC:** Diskte `erdesigns-delphi-obd` (`524` `coding_block`, artı karantinadaki `oem-cars-and-trucks.json` `26` blok) dışında yapısal GM RPO/DID veya HKMC variant coding dosyası tespit edilmedi.

### Boyut 5 — `ecu_topology` (Kritik Darboğaz: 401 Satır vs Binlerce Gerçek Adres)
`ecu_topology` tablosunda tüm projede yalnızca **401** satır var (hedef klasörlerde **182** satır). Diskte ise kanıtlanmış **2.000+** ECU CAN TX/RX çifti farklı tablolarda veya karantinada bekliyor:

| Kaynak | Diskteki Gerçek TX/RX Çifti / ECU | SQLite `ecu_topology` | Durum / Kaçan Veri |
|---|---:|---:|---|
| `data/*/obdb/` & `data/obdb/` (11 klasör) | **310** tekil `(hdr, rax)` (+109 `hdr_only`) | **1** (`Honda DA40`) | `global_ev_auto.py` yalnızca `dids_pids` yazıyor; `ecu_topology`'ye hiç yazmıyor. |
| `data/global/css-vehicle-can-dbc-files/` (652 `uds-requests.json`) | **1.025** tekil `(make, ecu, tx_id, rx_id)` | **0** | `tx_id`/`rx_id` doğrudan `uds-requests.json`'da var; `ecu_topology`'ye alınmamış. |
| `data/global/meatpi-wican-fw/vehicle_profiles.json` | **166** tekil `(car_model, TX, RX)` (`ATSH`/`ATCRA`) | **0** | `load_wican_ecus` yalnızca `ecus`'a `brand='generic'` 90 satır atıyor; TX/RX başlıkları `ecu_topology`'de yok. |
| `data/global/sensei-caruspex/data/ecus/*.csv` (35 dosya) | **625** ECU TX/RX satırı | **132** | 35 markadan yalnızca 8 dosya kısmen alınmış (`ford.csv` 47, `mazda.csv` 18, `hyundai.csv` 35, `nissan.csv` 38, `mitsubishi.csv` 23, `subaru.csv` 23, `jlr.csv` 44, `volvo.csv` 29, `byd.csv` 10, `gwm.csv` 10, `psa.csv` 17/20 eksiği, `bmw.csv` 29/36 eksiği vb. **~493 ECU** `ecu_topology` dışında). |
| `data/ford/` FORScan `.xlsx` (`Module List` + sekme başlıkları) | **126** `(modül, hex_header)` | **0** (`data/ford/*`) | `wp25_ecu_topology.py` Ford için yalnızca hardcoded 23 satırı `erdesigns/ford.json` kaynağına yazmış; `data/ford/` kaynaklı 0 satır. |
| `data/hyundai/gds4all/decrypted_xef/` `<commset>` | **88** `(protocolid, testerid, moduleid)` | **0** | `honda_hkmc.py` yalnızca `ecus.extra` içine yazmış. |
| `data/staged/wp28_write_routines/ford/ford_uds_studio/ecus.json` | **14** Ford ECU (`tx`/`rx` + security) | **0** | `UNLINKED_DATA` / karantina. |
| `data/lada/dtc/parhipov/lada.json` | **9** Lada ECU (`740`–`79B`, `rsp:+20`) | **0** | `global_ev_auto.py` yalnızca `dtcs` + 1 `dids_pids` yazmış. |
| `data/ev/evdash/src/Car*.cpp` (`ATSH`) & `ovms-vehicles` (`poll_pid_t`) | **80+** (`ATSH` header) / **100+** | **0** | `ecu_topology` tamamen boş. |
| `data/staged/google_sheets/gm_gmlan_bible__*` | `11Bit_Request_IDs` (180) + `29Bit_ECU_IDs` (25) + `29Bit_Arb` (164) | **0** | `build_unified_sqlite.py:5963` ilk 5 satırı özetleyip geçmiş. |
| `data/staged/seedkey_and_routines/unlock-ecu/UnlockECU/db.json` | **0** TX/RX CAN ID (disk doğrulandı) | **0** | **Disk doğrulaması:** 3.039 ECU girdisinin 0 tanesinde TX/RX CAN ID yok; yalnızca `seedkey_refs` verisidir (kayıp yok). |

### Boyut 6 — `ecus`, `manuals`, `can_messages` & `seedkey_refs`
- **Caruspex (`sensei-caruspex` + `data/*/caruspex`):** `sensei-caruspex` içinde **190 CSV** (`data/vehicles` 41 CSV / ~9.527 satır, `data/shapes` 41 CSV / ~8.963 satır, `data/pids` 36 CSV / ~1.637 satır, `data/ecus` 35 CSV / 625 satır, `data/opendbc` 15 CSV / ~431 satır, `tools/dtc` 6 CSV / ~15.871 satır) ve `data/*/caruspex` içinde **116 CSV** var. `sensei-caruspex/data/*` altında **127 CSV/JSON `QUARANTINED`** durumdadır.
- **`data/staged/manuals_pipeline/`:**
  - `pdfs/` (25 PDF + 25 TXT), `archive_pdfs/` (10 PDF + 10 TXT), `diag_reports_146/` (49 PDF + 49 TXT) ve `fiat_ducato_edc16c39_manual.json` (`110` DTC + `1` rutin) **alınmış** (`manuals=122`).
  - **Eksik:** `parsed/turkey_public_manuals.json` (**9 TR/EN kullanıcı el kitabı**: Fiat Tipo/Egea 2016 TR & 2018 EN, Togg T10X TR & EN, Dacia Duster/Sandero 3, Renault Clio, Hyundai i20 2024 TR, Toyota Corolla 2015 TR) ve `parsed/ocr_schematics.json` (**2 şema**: `volvo_schematic`, `wican_obd_pro_sch_v151`) `load_manuals()` tarafından **hiç okunmuyor (`manuals = 0`)**.
- **`data/staged/google_sheets/` (55 CSV / 45.005 satır):** `build_unified_sqlite.py:5963-6004` her CSV'nin yalnızca başlığını + ilk 5 satırını okuyup **55 özet satırı** (`google_sheets_csv_summary`) yazıyor:
  - `ford_fiesta_mk7_can.csv` (40.879 ham trace satırı → 1 özet)
  - `gm_gmlan_bible__*.csv` (32 dosya / **1.622** satır → 32 özet)
  - `nissan_can__*.csv` (13 dosya / **1.694** satır → 13 özet)
  - `mercedes_w203_can*.csv` (8 dosya / **915** satır → 8 özet)
  - `volvo_p3_pids__Книга_1.csv` (26 satır → `dids_pids = 0`!)
- **`data/staged/seedkey_and_routines/`:**
  - `unlock-ecu/UnlockECU/db.json` (3.039 girdi → 2.634 birleşik satır + 43 `.cs` algoritması = 2.677 `seedkey_refs`) ve `psa-seedkey-algorithm/ECU_KEYS.md` (139 `seedkey_refs`) ve `ford_seedkey_jjtech_gist.py` (1) girmiş; `beemuu` (`dids=262, dtcs=187, ecus=14`, `seedkey=0`).
  - `hmg-gkflasher` (77 gerçek dosya: SimK43/4x bellek haritaları, BSL/MTOS/RSW doküman ve Python kodları) → **0 satır**.
  - `mqb_contitool`, `vag-kw1281test`, `vag-sa2go`, `vag-sa2-seed-key` → **0 satır**.
  - `data/global/erdesigns-delphi-obd/catalogs/key-platforms-hmg.json` (6 Hyundai/Kia platformu) → `build_unified_sqlite.py:5685` `"chassis_key"` aradığı halde dosya `"platform_key"` kullandığı için **0 satır** (`QUARANTINED`).

### Boyut 7 — Sentetik / Bozuk / Placeholder Veri Denetimi
`erdesigns-delphi-obd` dışında SQLite tablolarına sızmış placeholder / test / bozuk kayıtlar doğrudan sorgularla tespit edildi:

1. **`data/ford/wp19_deep_hunt/openRS_/android/app/src/main/assets/pids/combined_catalog.json` (`dids_pids`):**
   - **4 sentetik/placeholder satır** `dids_pids` içine girmiş:
     - `CAN_0XTBD_ABSFAULT` — `"MS-CAN: placeholder for ABS fault signal (ID and bit positions TBD)"`, `formula="(raw * 0.1) + 0.0"`
     - `CAN_0XTBD_BRAKEFAULT` (`0xTBD`)
     - `CAN_0XTBD_OILPRESSURE` (`0xTBD`)
     - `CAN_0XTBD_TPMS` (`0xTBD`)
2. **`data/staged/seedkey_and_routines/beemuu/src/js/signal_index.json` (`dids_pids`):**
   - **4 satır** `OIL` — `"Oil temp [UNVERIFIED placeholder]"` (`formula="local:10"`).
3. **`data/toyota/refs/etnga-obd/ecus/*.md` (`dids_pids`):**
   - Markdown tablolarından çekilen `formula` alanında matematiksel olmayan/belirsiz metinler var: örn. `"—"`, `"2 bytes"`, `"4 bytes"`, `"Direction TBD: counts up (miles since service) or down (miles to next)."`.
4. **`data/toyota/wp23_deep_hunt/mazda3_uds_pids_gist.csv` & `data/ev/zoeweb/assets/{Twingo_3_Ph2,Twizy}/_Fields.csv` (`dids_pids`):**
   - `FFFFFF` (`"MZ Dummy T&P Monitor"`, `formula="A"`) ve `ZOEWEB:*:DUMMY` (`"dummy"`, `formula="(raw * 1) + 0"`).
5. **`data/hyundai/gds4all/decrypted_xef/TESTN0.xml` (`routines`):**
   - Test/geliştirme XML'i `TESTN0.xml` kaynaklı **15** `gds4all_actuationtest` / `addfunction` satırı `routines` içinde.
6. **`data/mitsubishi/refs/libmut/requestID.xml`:**
   - Diskte bozuk XML tokeni (`not well-formed`) nedeniyle karantinaya alınmış; SQLite'a bozuk satır sızmamış.
7. **`ecu_topology` (401 satır):**
   - Sentetik/placeholder CAN ID tespit edilmedi (`hyundai/wp18_deep_hunt/uds-address` içindeki `Unknown ECU 1 0x7B3/0x7BB` ve `Unknown ECU 2 0x7F1/0x7F9` gerçek bus taraması yanıtlarıdır).

---

## 4. Öncelikli Ingestor Düzeltme Listesi

1. **P0 — `tools/ingestors/global_ev_auto.py` (OBDb `formula` + Sinyal Ayrıştırma + `ecu_topology`):**
   - `parse_obdb_obj()` içindeki `"formula": None` kaldırılmalı; `fmt` (`bix/len/mul/div/add/signed/map`) okunabilir formül + `min_value`/`max_value` olarak üretilmeli ve her sinyal ayrı `dids_pids` satırı açmalı (`honda_hkmc.py` örüntüsüyle birleştirilip çiftleme engellenmeli).
   - OBDb komutlarındaki **310+ `(hdr, rax)`** çifti `ecu_topology`'ye eklenmeli.
   - `lada.json` gibi `parhipov` formatındaki `modules.addresses` + `commands.signals` da eksiksiz ayrıştırılmalı.
2. **P0 — `ecu_topology` Kapsam Genişletme (`tools/ingestors/wp25_topology_chery.py` / yeni WP29 ingestoru):**
   - `css-vehicle-can-dbc-files` (**1.025** `(make, ecu, tx_id, rx_id)`), `meatpi-wican-fw` (**166** `(model, TX, RX)` + marka normalizasyonu), `sensei-caruspex/data/ecus/*.csv` (eksik ~**493** ECU: Ford 47, Nissan 38, Hyundai 35, JLR 44, Volvo 29, Mitsubishi 23, Subaru 23, Mazda 18, BYD 10, GWM 10 vb.), FORScan sekme/`Module List` (**126**), `evdash` `ATSH` ve `gds4all` `commset` (**88**) `ecu_topology`'ye alınmalı.
3. **P0 — `tools/build_unified_sqlite.py` (WiCAN marka, Google Sheets, Staged WP28, Delphi & Manuals):**
   - `load_wican_dids` & `load_wican_ecus`: `brand="generic"` yerine `car_model`'den normalize marka atanmalı.
   - `load_can_messages` (`5963-6004`): `staged/google_sheets/` CSV'leri için 5 satırlık özet yerine `gm_gmlan_bible__*` (1.622 satır) ve `nissan_can__*` (1.694 satır) ve `volvo_p3_pids__Книга_1.csv` gerçek satır ayrıştırıcıları eklenmeli.
   - `load_manuals`: `turkey_public_manuals.json` (9 kılavuz) ve `ocr_schematics.json` (2 şema) bağlanmalı.
   - `load_seedkey_refs`: `key-platforms-hmg.json` için `chassis_key` yanında `platform_key` desteklenmeli (`+6` satır).
   - `staged/wp28_write_routines`: `ford_uds_studio/ecus.json` (14 ECU), `BSI_Write_Bench.csv` (477), `espmk100-uds.csv` (7) bağlanmalı (`vehicle_verified=false`, `safety_class='routine_ref_only'`).
4. **P1 — `tools/ingestors/honda_hkmc.py` (`hondascan.db` + `gds4all`):**
   - `hondascan.db`: `dids_pids.formula` içine `converters.name` yerine `converters.equation` (ve `coefficients`/`map`/`states` özeti) yazılmalı.
   - `gds4all`: `currentdatanode` yalnızca `index` yerine `(index, requestcode, convrule)` ile anahtarlanarak **5.712 → 18.494** tekil parametre/ölçekleme varyantı korunmalı.
5. **P1 — `subaru-dit-defs` + `wp22`/`wp24` FORScan `6xx` + Karantinadaki DTC/Delphi/OBDium Dosyaları:**
   - `load_subaru_dit_dids` eklenerek 5 XML'deki **564 PID / 719 dönüşüm** `dids_pids`'e alınmalı.
   - FORScan `wp22`/`wp24` regex'i `6xx-xx-xx` (**90 adres**) kapsayacak şekilde genişletilmeli.
   - `provrb-obdium/code-descriptions.sqlite` (4.655 DTC), karantinadaki `*/dtc/*.json` (`pyobd` 2.066, `tesla` 546, `ariya` 191, `mg` 150, `mazda` 139, `honda` 168, `hyundai/dtc/` 57 dosya) ve `erdesigns` `_shared/dtc-extended-generic.json` (2.460) + `wwhobd-dids.json` (328) + `_shared/oem-cars-and-trucks.json` bağlanmalı.
6. **P2 — Sentetik / Placeholder Temizliği:**
   - `openRS_/combined_catalog.json` (`CAN_0XTBD_*` 4 satır) ve `beemuu/signal_index.json` (`UNVERIFIED placeholder` 4 satır) filtrelenmeli; `etnga-obd` metinsel/TBD `formula` değerleri `description`/`notes`'a taşınmalı.
