# WP19 Deep Hunt — Renault / Dacia / Ford / Toyota / Nissan

> **Tarih:** 2026-12-26  
> **Kapsam:** WP19 Hunter 3 (`AGENTS.md` §5 kişisel/ticari-dışı politika; `.agents/skills/automotive-deep-hunt/SKILL.md` 4 fazı tam uygulandı).  
> **İndirme bütçesi:** Toplam **78 MB** (`renault`: 13 MB, `ford`: 38 MB, `nissan`: 27 MB, `toyota`: 0 MB — 92 MB `carOBD` ve 6.5 MB `Coyota` ham içerik kontrolü sonrası elendi ve silindi).  
> **Güvenlik & doğrulama:** Tüm indirilen/türetilen kayıtlar gitignored `data/*/wp19_deep_hunt/` altındadır ve **`vehicle_verified: false`** taşır. `.rs`, `PLAN.md`, `AGENTS.md`, `tools/` veya `openlaunch_unified.sqlite` dosyalarına dokunulmadı; hiçbir paywall/login/CAPTCHA/Cloudflare aşılmadı.

---

## 1. Mevcut SQLite Boşlukları (Salt-Okunur Ölçüm)

| Marka | `dtcs` | `dids_pids` | `proxi_coding` | `ecus` | `routines` | `can_messages` | `manuals` |
|---|---:|---:|---:|---:|---:|---:|---:|
| `renault` | 8.109 | 50.291 | **0** | 257 | 339 | 404 | 39 |
| `dacia` | 1.035 | 1.789 | **1** | 45 | 9 | 22 | 4 |
| `ford` | 4.354 | 13.142 | 3.427 | 300 | 298 | 1.747 | 6 |
| `mazda` | 7.249 | 5.148 | 2 | 111 | 16 | 516 | 23 |
| `toyota` | **1.236** | 20.790 | **31** | 195 | 230 | 1.482 | 5 |
| `lexus` | **105** | 4.258 | 0 | 23 | 0 | 152 | 0 |
| `nissan` | 4.372 | 5.553 | **3** | 73 | 15 | 482 | 9 |
| `infiniti` | 142 | 1.351 | 0 | 9 | 0 | 58 | 0 |

---

## 2. Faz 1 — Diskteki En Büyük Bağlanmamış Yerel Varlık (Goldmine)

| OEM | Yerel Yol (gitignored) | Dosya Sayısı | Doğrulanmış Ham İçerik & Sayımlar | Kapatılan Boşluk |
|---|---|---:|---|---|
| **Renault / Dacia / Nissan** | `data/ddt4all/ecu-json/` + `data/ddt4all/projects.json` (5.2 MB) | **5.676 JSON** (5.674 parse edilebilir) | **`total_reqs=4.137.982`**, **`write_reqs(2E/3B/2D)=913.313`**, **`with_sendbyte_dataitems=871.613`**, **`read_reqs(21/22)=2.789.115`**. Örnek: `DataWrite.Config General_CombinerAngleDefaultValue`, `sentbytes: "2E010100"`, `replybytes: "6E0101"`, `sendbyte_dataitems: {"Config General_CombinerAngleDefaultValue": {"firstbyte": 4}}`. | **`proxi_coding` açığını tek başına kapatır** (`renault=0`, `dacia=1`, `nissan=3` → potansiyel yüz binlerce yapısal `télécodage`/konfigürasyon kaydı). *Not: Cold-load >120 s uyarısı nedeniyle varsayılan CLI/MCP'de yüklenmez; yalnızca çevrimdışı ingestor ile SQLite'a indekslenmelidir.* |
| **Renault (DF Kodları)** | `data/renault/renault_df_dtc_pcode_leverandco.json` & `leverandco_df_dtc_pcode.html` (677 KB) | 2 | **61** benzersiz `DFxxx` ↔ `DTC/P-code` eşlemesi (HTML taramasında ek kod yok; tam 61). | Referans doğrulaması (mevcut `data/renault/` altında). |
| **Toyota** | `data/toyota/ddb2cat/` + `data/toyota/wp18_deep_hunt/{toyota-telemetry-tools,Toyota-DDB-Info,TechstreamReader}` | WP18'den mevcut | Çalışan `.ddb` ayrıştırıcıları (Python MIT, C# MIT, C++). | Kullanıcı `.ddb` dosyası sağlarsa doğrudan çıkarım için hazır (halka açık `.ddb` arşivi bulunmadı — bkz. Dead-End Ledger). |
| **Ford** | `data/ford/{cyanlabs,asbuilt-explorer,apim-asbuilt-decode,asbuilt-browser,libretuner-mazda}/` | WP18'den mevcut | 6.665 DTC (`codes.xml`), 18 FORScan CSV (1.656 satır), 55 modül/221 blok (`cyanlabs`), 7.761 satır SYNC 3 APIM decoder. | WP18-B kapsamındadır; WP19'da `openRS_` ile Focus RS/Mk3 FORScan modül/PID kataloğu eklendi. |

---

## 3. Faz 2–4 — Doğrulanmış Yeni Kaynaklar (`wp19_deep_hunt/`)

| OEM | Veri Tipi | Kaynak URL | Commit | Lisans | Boyut | Doğrulanmış Şema & Sayımlar | Kapatılan Boşluk | Yerel Yol (gitignored) |
|---|---|---|---|---|---:|---|---|---|
| **Renault / Dacia** | UDS CSV (DID / DTC / ECU field) | `https://github.com/pjpetrov/zoeweb` | `eb8bc28` | `GPL-3.0` | 10 MB | **169 CSV, 67.842 satır** (`ZOE_Ph2`: 44.646, `ZOE`: 12.140, `Twingo_3_Ph2`: 11.009, `Twizy`: 47). `*_Fields.csv` = **58.236 satır**: `read(21/22)=55.829`, `dtc(19)=1.640`, `write(2E/3B/2D)=0`. Şema: `name,tx_id,first_bit,last_bit,factor,offset,unit,...,req,res,mask,field`. | Renault EV/Twingo UDS `0x22` & `0x19` alan tanımları (CanZE/DDT2000 türevli). | `data/renault/wp19_deep_hunt/zoeweb/` |
| **Renault / Dacia** | DTC / ECU / Wizard / DDT2000 TS referans | `https://github.com/sierraelectromotor-dev/Renault_Studio` | `7eead00` | `unlicensed-public-github` | 2,4 MB | 90 dosya: `dtc_catalog.ts` + `dtc_translator.ts` (**147** benzersiz `P/B/C/U` kodu, 0 `DFxxx`), `ecu_definitions.json` (`schema`, `brandPackage`, `supportedVehicles`, `ecus`), `ecu_capabilities.json`, `ddt2000_parser.ts` (28 KB), `actuators.ts` (51 KB), `security_access.ts`, 6 wizard (`airbag`, `cluster_uch`, `edc17_routines`, `eps`, `injectors_dpf`, `uch_keys`). | Renault/Dacia `P/B/C/U` DTC kataloğu + ECU yetenek & wizard referansı. | `data/renault/wp19_deep_hunt/Renault_Studio/` |
| **Ford** | FORScan PID Catalog + DTC JSON | `https://github.com/klexical/openRS_` | `cf6f2d5` | `MIT` | 38 MB (çoğu `.bin` firmware) | `forscan_modules.json` (**189 KB**, **20 modül**, **1.148 `total_pids`**, **33 `monitored_pids`**), `combined_catalog.json` (**217 PID**), `forscan-available-pids.csv` (**1.147 satır**), `dtc_database.json` (**873 Ford DTC**), `pid-reference.md`. | Focus RS / Mk3 FORScan modül bazlı PID haritası ve 873 DTC (WP18'de yoktu). | `data/ford/wp19_deep_hunt/openRS_/` |
| **Ford** | IPC CAN Simülasyon | `https://github.com/bigunclemax/FocusIPCCtrl` | `e0d6d39` | `GPL-3.0` | 304 KB | `can_sym.h` (214 satır — Focus Mk3 IPC CAN frame kodlaması, ör. `0x320` FuelLevel) + ELS27 controller referansı. | Focus Mk3 gösterge paneli CAN frame referansı. | `data/ford/wp19_deep_hunt/FocusIPCCtrl/` |
| **Nissan** | Consult-I Fault Codes + Params | `https://github.com/jonsim/openconsult` | `031b533` | `GPL-3.0` | 476 KB | `consult_fault_codes.cpp` (376 satır — enum tabanlı Nissan Consult-I arıza kodları), `consult_engine_parameters.cpp` (461 satır, **54 hex** motor parametresi). | Legacy Nissan Consult arıza kodu & canlı veri register referansı. | `data/nissan/wp19_deep_hunt/openconsult/` |
| **Nissan** | Consult PDFs + Python Protokol | `https://github.com/swestastic/PiConsult` | `216a75b` | `unlicensed-public-github` | 26 MB | **5 PDF**: `1996 and Newer Consult Specifics.pdf`, `Consult Cable Schematic.pdf`, `Consult Protocalls.pdf`, `Consult Registers.pdf`, `PLMS Consult Interface.pdf` + `registers.py`, `modes/{dtc,data_stream,active_test,settings}/protocol.py`. | Nissan Consult register/protokol/DTC dokümantasyonu (`manuals` & `routines`). | `data/nissan/wp19_deep_hunt/PiConsult/` |
| **Nissan** | Qashqai / Juke CAN & Seed-Key | `https://github.com/balrog-kun/nissan-qashqai-can-info` | `b1ffbe2` | `unlicensed-public-github` | 616 KB | `README.md` (85 KB CAN frame notları), `parse.h`, `calc_key.py`, `keydata0.py` (204 KB), `keydata1.py` (69 KB), `key.md`. | Qashqai / Juke / X-Trail CAN ID + NATS/key araştırma referansı (`seedkey_refs`, `vehicle_verified: false`). | `data/nissan/wp19_deep_hunt/nissan-qashqai-can-info/` |
| **Nissan** | Arduino Consult-I Referans | `https://github.com/Crim/Arduino-Nissan-Consult-Library` | `0aa5707` | `GPL-2.0` (header) | 188 KB | `Consult.cpp`, `ConsultErrorCode.cpp` (53 satır), `ConsultRegister.cpp`, `ConsultConversionFunctions.cpp`. | Ek Consult-I hata kodu/dönüşüm doğrulama referansı. | `data/nissan/wp19_deep_hunt/Arduino-Nissan-Consult-Library/` |

---

## 4. Çok Dilli Dead-End Ledger (2026-12-26)

| Hedef / OEM | URL / Kaynak | Kanal | Durum / Neden | Tarih |
|---|---|---|---|---|
| **Toyota** | `https://github.com/antiburen/CUWEditor.git` | GitHub (`git ls-remote`) | **404 / Repository not found** | 2026-12-26 |
| **Ford** | `https://github.com/Open-Source-OBDII-Scan-Tool/Open-Source-OBDII-Scan-Tool.git` | GitHub (`git ls-remote`) | **404 / Repository not found** | 2026-12-26 |
| **Toyota** | `https://github.com/Atoyoc/Coyota` | GitHub (klonlandı & silindi) | **Hollow hit**: yalnızca ekran görüntüleri & doküman (6.5 MB); DTC/DID/kodlama verisi yok. | 2026-12-26 |
| **Toyota** | `https://github.com/eron93br/carOBD` | GitHub (klonlandı & silindi) | **Pruned / >bütçe**: 92 MB ham Toyota Etios sürüş CSV logları; yapısal DTC/DID/kodlama tablosu yok. | 2026-12-26 |
| **Tüm OEM'ler** | `https://api.github.com/search/repositories` | GitHub REST API | **HTTP 403 rate limit exceeded** (anonim ortak IP kotası; `git ls-remote` ve `git clone --depth 1` ile aşıldı). | 2026-12-26 |
| **Renault / Dacia** | Çok dilli (`FR`/`RU`/`TR`/`PL`/`EN`) bağımsız `DFxxx` JSON/CSV sözlük araması (GitHub, GitLab, Archive.org, Gist) | Web / Kod forges | **Tescilli / dağınık**: DF kodları ECU'ya bağımlıdır (aynı `DF002` motor vs. ABS'de farklı anlam taşır). Bağımsız açık CSV/JSON bulunamadı; gerçek kaynak Renault CLIP/DDT2000 XML/JSON (`data/ddt4all/` & `data/renault/pyren/`)'dir. Forum siteleri (`konseyozelservis.com`, `club-renault.ru`) yalnızca dağınık HTML blog makaleleri içerir. | 2026-12-26 |
| **Toyota / Lexus** | Halka açık Techstream `.ddb` dosyası & C-BEST (`JA`/`EN`/`RU`: `カスタマイズ`, `C-Best`, `ddb`) araması | GitHub / GitLab / Codeberg / Archive.org | **Bulunamadı (tescilli)**: Açık kaynak yalnızca `.ddb` parser'larını (`ddb2cat`, `TisDatabase.cs`, `Toyota-DDB-Info`) barındırır; ham `.ddb` dosyaları Toyota TIS paywall/ticari lisans altındadır (`techinfo.toyota.com`). | 2026-12-26 |
| **Ford** | `Focus`/`Fiesta`/`Transit`/`Kuga`/`Courier` FORScan spreadsheet (`EN`/`RU`/`TR`: Drive2.ru, FORScan forum) | Forum / Google Sheets | **Dağınık Google Sheets / forum ekleri**: GitHub üzerinde toplu JSON/CSV değil, model bazlı Google Sheets ve `forscan.org/forum` başlıkları olarak dağıtılır (mevcut `data/ford/wp18_deep_hunt/forscan_spreadsheets_index.md` içinde indekslidir). | 2026-12-26 |
| **Nissan** | `site:github.com` `nissan consult dtc qashqai juke` + Gist araması | Web / Gist | Gist tarafında yapısal eşleşme yok; modern Qashqai/Juke (`J10/J11/F15`) için açık kaynak kodlama/diagnostik ana kaynağı `ddt4all` (yerel diskte mevcut). | 2026-12-26 |

---

## 5. WP19-B Entegrasyon / Ingestor Talimatları (Adım Adım)

> **Önemli:** Tüm yeni ingestor'lar `tools/ingestors/` altında Python stdlib ile yazılmalı, `vehicle_verified: false` + `source` + `license` + `confidence` korumalı ve **salt-okunur** `proxi_coding`/`dids_pids`/`dtcs`/`manuals` referans satırları üretmelidir. `--mode real` / MCP kilitlerine asla dokunulmaz.

1. **En Yüksek ROI — `tools/ingestors/ddt4all_coding.py` (`data/ddt4all/ecu-json/` → `proxi_coding`)**
   - `data/ddt4all/ecu-json/*.json` dosyalarını **tek geçişte streaming** okuyarak (5.674 dosya, ~45 s):
     - `sentbytes` alanı `2E`, `3B` veya `2D` ile başlayan ve `sendbyte_dataitems` boş olmayan `requests` girişlerini çıkar (**871.613** aday; tekrarları `(ecu_name, did_or_cmd, item_name)` bazında tekilleştir).
     - `data[item_name]` içinden `bitscount`, `firstbyte`, `bitoffset`, `lists` (enum açıklamaları), `step`/`offset`/`unit` ve `comment` alanlarını normalize et.
     - `projects.json` + dosya/ECU adı üzerinden `brand` etiketini `renault`, `dacia` veya `nissan` olarak ayır.
     - `proxi_coding` tablosuna `confidence: "ddt4all_local"`, `vehicle_verified: 0`, `safety_class: "write_ref_only"` olarak ekle.
     - **Cold-load koruması:** Varsayılan CLI/MCP/CI testleri `data/ddt4all/`'ü taramaz; sadece `tools/build_unified_sqlite.py` (çevrimdışı) çalıştırır.

2. **`tools/ingestors/renault_wp19.py` (`zoeweb` + `Renault_Studio`)**
   - `zoeweb/assets/**/*_Fields.csv` (`GPL-3.0`): `req` prefix `21`/`22` olan 55.829 satırı `dids_pids` tablosuna (`source: "pjpetrov/zoeweb@eb8bc28"`), `19` olan 1.640 satırı `dtcs`/`dids_pids` referansına ekle.
   - `Renault_Studio/packages/core-uds/{dtc_catalog.ts,dtc_translator.ts}` (`unlicensed-public-github`): regex ile 147 `P/B/C/U` kodu + açıklamalarını `dtcs` tablosuna (`brand: "renault"`, `vehicle_verified: 0`) aktar; `ecu_definitions.json` dosyasını `ecus` tablosuna ekle.

3. **`tools/ingestors/ford_openrs.py` (`openRS_` + `FocusIPCCtrl`)**
   - `openRS_/android/app/src/main/assets/pids/forscan_modules.json` (`MIT`): 20 modül, 1.148 PID → `dids_pids` (`brand: "ford"`, `ecu_name: <module>`).
   - `openRS_/android/app/src/main/assets/pids/combined_catalog.json` (`MIT`): 217 PID → `dids_pids` (dedup).
   - `openRS_/android/app/src/main/res/raw/dtc_database.json` (`MIT`): 873 DTC → `dtcs` (`brand: "ford"`).
   - *Opsiyonel:* `openRS_/firmware/` altındaki `.bin` dosyaları `data_inventory.py`'de `binary` / `reference` olarak işaretlenebilir (indeksleme dışı).
   - `FocusIPCCtrl/can_sym.h` (`GPL-3.0`): `package_XXX_*` fonksiyon başlıklarını `can_messages` (`brand: "ford"`, `model: "Focus Mk3"`) olarak indeksle.

4. **`tools/ingestors/nissan_consult.py` (`openconsult` + `PiConsult` + `nissan-qashqai-can-info`)**
   - `openconsult/openconsult/src/consult_fault_codes.cpp` + `consult_engine_parameters.cpp` (`GPL-3.0`): Consult-I arıza kodlarını `dtcs` ve 54 parametreyi `dids_pids` (`brand: "nissan"`, `protocol: "consult1"`) olarak ekle.
   - `PiConsult/Documentation/*.pdf` (5 PDF): yalnızca dosya metadata/başlıklarını `manuals` tablosuna indeksle.
   - `nissan-qashqai-can-info/README.md`: CAN ID referanslarını `can_messages` (`brand: "nissan"`, `model: "Qashqai"`) olarak ekle.

5. **İçe Aktarım Sonrası Doğrulama Checklist'i**
   - `python3 -B tools/data_inventory.py --strict` (`skipped=0`, `unaccounted=0`).
   - `python3 -B tools/build_unified_sqlite.py` (yeni satır sayılarını raporla: özellikle `proxi_coding` içinde `renault`/`dacia`/`nissan` artışı).
   - `python3 -B tools/test_unified_sqlite.py` ve `python3 -B tools/sync_data.py --strict` (`UNLINKED_DATA == 0`).
   - `data/*/wp19_deep_hunt/` klasörlerinin `.gitignore` kapsamında kaldığını `git status` ile doğrula.
