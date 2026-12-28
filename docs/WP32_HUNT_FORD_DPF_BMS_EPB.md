# WP32 Deep Hunt — Ford: DPF Statik Rejenerasyon, BMS Akü Sıfırlama, EPB Bakım Modu, IQA Enjektör Kodlama & `0x27` Seed-Key

**Tarih:** 2026-12-28
**Kapsam:** Focus / Mondeo / Kuga / Transit / Custom / Courier (`TDCi` / `EcoBlue`, `SID206`/`SID208`/`SID807`/`DCM3.5`/`MD1`) + F-150/Ranger referansları
**Kanıt Seviyesi:** Tüm yeni bulgular ve indirilen repolar **`vehicle_verified: false`** (`data/staged/wp32_deep_hunt/ford/manifest.json`). Hiçbir `.rs`, `.py`, `PLAN.md` veya SQLite tablosu değiştirilmedi.

---

## 1. Mevcut `data/openlaunch_unified.sqlite` (`mode=ro`) Baz Durumu

| Tablo | Ford Satır Sayısı | Mevcut Kaynak Özeti | Tespit Edilen Boşluk / Çelişki |
|---|---:|---|---|
| `routines` | `308` | `erdesigns-delphi-obd/catalogs/ford.json` (298), `service-routines.json` (10) | **Kritik:** Mevcut rutinlerin tamamı tek kaynaktan (`erdesigns`, doğrulanmamış). `epb_*` rutinleri `0x749` adresine yazılmış; ancak gerçek Ford As-Built + FORScan kaydına göre `0x749` = **PDM (Passenger Door Module, `0x741/0x749`)**, gerçek **PBM/EPB modülü = `0x756/0x75E`** (`FL34-2C496-AK`). |
| `proxi_coding` | `9 073` | `cyanlabs/asbuilt_blocks.json` (1 148), Livnitup xlsx (F-150, Bronco, Super Duty, Explorer, Maverick, Expedition, Ranger, Mustang), `apim-asbuilt-decode`, `asbuilt-explorer` | `726-*` (BMS), `760-*` (ABS), `7E1-06-01..03` (`DID_DE05_1_Injector Quantity Adjustment Values`) ve `7E0-46-02` (DPF drive-to-clean mesafe) mevcut. |
| `seedkey_refs` | `21` | `ford_uds_studio/ecus.json` (14), `key-platforms-ford.json` (6), `ford_seedkey_jjtech_gist.py` (1) | `0x703/0x720/0x726/0x727/0x730/0x731/0x760/0x7D0` için `ford_3byte` (`0xC541A9`/`0x109028`) magic bytes mevcut; `0x7E0` (PCM) için yalnız `AV61-12B684` ve `BV61-12B684-D` var. `SID206`/`SID208`/`SID807`/`DCM3.5`/`MD1` için açık kaynak `0x27` algoritması yok. |
| `dids_pids` | `19 933` | `erdesigns` (2 509), `openRS_` (1 148 + 385), `OBDb` (EcoSport, Transit, Kuga, Mustang, F-250, Expedition, Bronco, Explorer vb.) | DPF soot (`22042C` F-250/F-350/Territory: 37 satır), `22FD8A` (son tam rejenerasyon mesafesi: 35 satır), `22054B` (Oil life remaining `%`: 56 satır), `726:224027` (12V battery age: 67 satır) zaten var. |
| `ecus` | `705` | `opendbc_ecu_year_map.json` (245), `erdesigns` (106), `asbuilt-browser` (87), `cyanlabs` (55), `caruspex` (47+18), `FORD_LAB` (15), `ford_uds_studio` (14) | `PBM 0x756/0x75E` doğrulandı (`Open-Source-OBDII-Scan-Tool` ile). |

---

## 2. `url_ledger.py check` Kayıtları (Zorunlu WP29 Kontrolü)

| URL | `url_ledger` Sonucu | İşlem |
|---|---|---|
| `https://github.com/wilcox101-maker/Open-Source-OBDII-Scan-Tool` | `NEW_URL` | Klonlandı (`--depth 1`, commit `eb5d52f2cd081baab1655a3389c2667e40c7eb49`, **GPL-3.0**) → `data/staged/wp32_deep_hunt/ford/Open-Source-OBDII-Scan-Tool` |
| `https://github.com/daftracing/vbflasher` | `NEW_URL` | Klonlandı (`--depth 1`, commit `616aa07809ca69d194836687be0582530f80e6a5`, **GPL-3.0**) → `data/staged/wp32_deep_hunt/ford/vbflasher` |
| `https://github.com/andrewraharjo/CAN-Bus-Hack_Prius_Focus` | `SKIP (already scanned: DOWNLOADED_INGESTED, rows=53)` | Tekrar indirilmedi. |
| `https://github.com/jakka351/SecurityAccess0x27` | `NEW_URL` | Klon denendi → `Repository not found` (Dead-End Ledger'a eklendi). |
| `https://github.com/shiocd/forscan-linux` | `NEW_URL` | İndirilmedi (sadece Wine/Linux wrapper, veri yok). |

---

## 3. Teknik Bulgular & Gerçek Hex Tabloları

### 3.1 Ford BMS Akü Sıfırlama (`Battery Monitoring System Reset`) — `BCM 0x726 / 0x72E`

| Alan | Değer | Kaynak / Güven |
|---|---|---|
| Modül / Bus | `BCM (BdyCM)` — TX `0x726` / RX `0x72E` (HS-CAN 500 kbps) | `Open-Source-OBDII-Scan-Tool/docs/SERVICE-PROCEDURES.md` |
| **UDS Dizisi** | `10 03` → `31 01 20 1A` → *(15 s bekle)* → `10 01` | **Community** (Ford mühendis gönderisi: `f150forum.com/f38/battery-management-system-reset-109656/`, NHTSA TSB `MC-10249755-0001.pdf`, `forum.forscan.org/viewtopic.php?p=84356`). `vehicle_verified: false`. |
| Önkoşullar | Yeni ve tam şarjlı akü; şarj cihazı **bağlı olmamalı** (Ford TSB); kontak ON, motor OFF (`KOEO`), kapılar kapalı; sıfırlama sonrası ~8 saat araç uyku/hareketsiz bırakılmalı. | Aynı |
| As-Built Notu | `31 01 20 1A` akü tipini (`Flooded`/`AGM`/`EFB`) değiştirmez; tip/kapasite değiştiyse önce `726-04-01` / `726-05-01` (mevcut `proxi_coding` tablosu) kontrol edilmeli. | Aynı |
| İlgili Okuma PID | `726:224027` (12V Battery Age), `726:2241A9` (12V SOC Low) | Mevcut SQLite (`OBDb`) |
| **Manuel Fallback (Aletsiz)** | 1) Kontak ON, motor OFF (`KOEO`). 2) 10 sn içinde uzun farı **5 kez** yak/söndür (sonunda kapalı). 3) Fren pedalına **3 kez** bas/bırak. 4) ~15 sn içinde gösterge akü lambası **3 kez** yanıp söner → sıfırlama tamam. | `f150forum.com/f118/forscan-reset-bms-code-437277/` |

---

### 3.2 Ford EPB Bakım Modu Aç/Kapa (`Electronic Parking Brake Service Mode`)

| Alan | Değer | Kaynak / Güven |
|---|---|---|
| **Gerçek Modül Adresi** | `PBM` (`Park Brake Control Module`) — TX **`0x756`** / RX **`0x75E`** *(RX +8 varsayımı)* | `Open-Source-OBDII-Scan-Tool/docs/ENHANCED-UDS.md` (`FL34-2C496-AK`, FORScan profil + Ford `.ab` `NODEID 756` eşleşmesi). |
| **Mevcut Katalog Uyarısı** | `data/global/erdesigns-delphi-obd/catalogs/ford.json` içindeki `epb_*` (`0x0320..0x0323`, `0x0238..0x023A`) kayıtları **`0x749`** adresine bağlı; oysa `0x741/0x749` F-150'de **PDM (Passenger Door Module)**. Kullanmadan önce araçta/bench'te doğrulanmalıdır! | `Open-Source-OBDII-Scan-Tool/docs/REAL-DATA-FINDINGS.md` |
| UDS Servis Çerçevesi | `0x31 01 <RID>` (RoutineControl) veya `0x2F <DID> 03 <state>` (InputOutputControl). Kamuya açık doğrulanmış `PBM 0x756` EPB bakım modu RID'i bulunamadı (`NeedsCapture`). | — |
| **Manuel Fallback — Bakım Moduna Giriş** | 1) Kontak ON, motor OFF. 2) Gaz pedalına tam bas ve tut + EPB anahtarını **RELEASE (aşağı)** basılı tut. 3) İkisini de bırakmadan kontağı OFF → 5 sn içinde ON yap. 4) Gösterge ekranında *Maintenance Mode* / sarı EPB ışığı yanar → kontağı OFF yap. | `mondeoclub.ru`, çok dilli DE/EN/RU teyitli (`vehicle_verified: false`). |
| **Manuel Fallback — Bakım Modundan Çıkış** | 1) Kontak ON, motor OFF. 2) Gaz pedalına tam bas ve tut + EPB anahtarını **APPLY (yukarı)** çekili tut. 3) Kontağı OFF → 5 sn içinde ON yap. 4) Motor kalibrasyonu/hava boşluğu ayarını tamamlar, sarı ışık söner. | Aynı |

---

### 3.3 Ford DPF Statik Zorunlu Rejenerasyon & Okuma PID'leri (`TDCi` / `EcoBlue`, `SID206`/`SID208`/`SID807`/`DCM3.5`/`MD1`)

| Parametre / Rutin | TX / RX | Komut / DID | Açıklama / Kaynak | Güven |
|---|---|---|---|---|
| **Mevcut SQLite Rutinleri** | `0x7E0 / 0x7E8` | `0x0308` (`pcm_dpf_regen`), `0x0309` (`DPF Forced Regeneration`), `0x0217`, `0x0218` (`pcm_dpf_replacement`), `0x02AF`, `0x0F02` | `erdesigns-delphi-obd` kataloğunda mevcut; **doğrulanmış gerçek araç frame logu yoktur** (`vehicle_verified: false`). | Düşük (unverified catalog) |
| **EcoBlue / TDCi DPF Soot Load** | `0x7E0 / 0x7E8` | `22 05 79` (`DPF_SOOT_LOAD`, `%`) | CSS Electronics Ford Transit/EcoBlue referansı | Community |
| **Oil Dilution / Soot in Oil** | `0x7E0 / 0x7E8` | `22 05 08` (`CALC_SOOT_OIL`) | CSS Electronics Ford Transit/EcoBlue referansı | Community |
| **EGR Cooler Temps** | `0x7E0 / 0x7E8` | `22 05 5D` / `22 05 69` | CSS Electronics | Community |
| **Mevcut SQLite F-250/F-350/Territory DPF** | `0x7E0 / 0x7E8` | `22 04 2C` (Soot `%`), `22 FD 8A` (son tam rejenerasyon mesafesi km) | Mevcut SQLite (`OBDb`) | Community |
| **Statik Rejenerasyon `KOER` Önkoşulları** | — | Park / El freni çekili, N veya P; motor çalışma sıcaklığı; yakıt seviyesi ≥ 1/4; aktif kritik DPF/EGR/sensör DTC'si yok; açık havada / egzoz tahliyesinde (500–600 °C+). PCM devri ~2 000–3 000 RPM'e çıkarır (15–50 dk); pedallara dokunulmamalı. | FORScan / Ford Service bilgi notları | Doc |

> **Dürüst Boşluk Notu:** `SID206`/`SID208`/`SID807`/`DCM3.5`/`MD1` için herkese açık, araç üzerinde yakalanmış (raw CAN dump) **`31 01 <RID>` DPF statik rejenerasyon / diferansiyel basınç sensörü sıfırlama / kül sıfırlama** komutları **açık kaynakta yayınlanmamıştır** (`NeedsCapture`). Mevcut `erdesigns` RID'leri (`0x0308`/`0x0309`/`0x0217`/`0x0218`/`0x02AF`/`0x0F02`) bench/gerçek araç logu olmadan üretimde çalıştırılmamalıdır.

---

### 3.4 Ford Enjektör IQA / Düzeltme Kodu Yazma & Yağ Ömrü Sıfırlama (`Oil Life Reset`)

| Konu | Modül | Bulgu | Güven |
|---|---|---|---|
| **IQA / IMA Enjektör Kodlama** | `PCM 0x7E0` / `TCM 0x7E1` | Mevcut SQLite `proxi_coding` içinde Super Duty için `7E1-06-01..03` → `DID_DE05_1_Injector Quantity Adjustment Values` (`DIDDEIQAV`) mevcut. `SID208`/`SID807` (Transit/Ranger 2.2 TDCi) için genel UDS akışı: `10 03` → `27` (varsa) → `31 01` (öğrenilmiş değerleri temizle) → `2E` (IQA hex yaz). **Doğrulanmış açık kaynak `SID208` `2E`/`31` DID/RID byte'ları bulunamadı (`NeedsCapture`).** | Community / NeedsCapture |
| **Oil Life Read PID** | `PCM 0x7E0` | `22 05 4B` (`PCM_ENG_OIL_LIFE_REM`, `%`, `clamp(A, max=100)`) — mevcut SQLite (`OBDb`, 56 satır). | Community |
| **Oil Life Reset (UDS)** | `BCM 0x726` / `PCM 0x7E0` / `IPC 0x720` | Mevcut `erdesigns`: `0x020A` (`726`), `0x021F` (`7E0`), `0x02BB` (`726`), `0x0301` (`service-routines`). Doğrulanmamış. | Düşük (unverified catalog) |
| **Oil Life Reset (Manuel Aletsiz)** | — | 1) Kontak ON, motor OFF (`KOEO`). 2) Gaz + fren pedalına **aynı anda tam basılı tut**. 3) ~3 sn sonra *"Service: Oil reset in prog."* görünür. 4) ~25 sn tut → *"Service: Oil reset complete"*. 5) Pedalları bırak, kontağı OFF yap. | Ford Owner's Manual (`fordservicecontent.com`) |

---

### 3.5 Ford `0x27` Seed-Key (`daftracing/vbflasher` & `Open-Source-OBDII-Scan-Tool`)

`daftracing/vbflasher` (`ford/uds.py`, GPL-3.0, commit `616aa07809ca69d194836687be0582530f80e6a5`), mevcut `ford_uds_studio/ecus.json` içindeki `ford_3byte` algoritmasının **orijinal upstream kaynağı** olarak doğrulandı:

- **Algoritma:** 24-bit Galois LFSR, başlangıç `temp1 = 0xC541A9`, geri besleme polinomu `0x109028`, 64 bit iterasyon (`5-byte fixed + 3-byte seed`).
- **Sabit `fixedbytes` (`vbflasher/ford/uds.py:209-216`):**
  - `0x703`: `L01 = 0xFA5FC0`, `L03 = 0x92C13B`
  - `0x726` (`BCM`): `L01 = 0xFAA8BD`, `L11 = 0x128665`
  - `0x727` (`ACM`): `L03 = 0x4AD0FB`
  - `0x730` (`PSCM`): `L01 = 0x9B2533`
  - `0x731`: `L01 = 0x672A70`, `L11 = 0x462A71`
  - `0x760` (`ABS`): `L01 = 0x582613`, `L03 = 0x76807F`, `L11 = 0x06316B`
- **VBF Flashing UDS Rutinleri (`vbflasher/ford/uds.py:196-208` & `FLASHING.md`):**
  - SBL call: `31 01 03 01 <addr_4byte>`
  - Commit: `31 01 03 04`
  - Erase: `31 01 FF 00 <addr_4byte> <size_4byte>` *(OpenLaunch gerçek araç modunda bloklu)*
  - Check: `31 01 FF 01`
- **Mevcut Boşluk:** `SID206` / `SID208` / `SID807` / `DCM3.5` / `MD1` motor beyinleri için (`0x7E0` `AV61`/`BV61` ve `JJTech0130` gist'i ötesinde) açık kaynak `0x27` key/secret **bulunamadı**.

---

## 4. İndirilen Doğrulanmış Dosyalar (Gitignored)

Klasör: `/home/kemal/Desktop/openlaunch-tr/data/staged/wp32_deep_hunt/ford/`
Manifest: `manifest.json` (SHA-256, URL, lisans `GPL-3.0`, commit hash, `vehicle_verified: false`).

- `Open-Source-OBDII-Scan-Tool` (`eb5d52f2cd081baab1655a3389c2667e40c7eb49`, GPL-3.0)
- `vbflasher` (`616aa07809ca69d194836687be0582530f80e6a5`, GPL-3.0)

> **Entegrasyon Notu:** İlerideki uygulama adımında `tools/url_ledger.py sync --strict` ve `tools/url_ledger_tool_refs.json` güncellenmeli; `bcm-bms-reset` (`0x726: 10 03 -> 31 01 20 1A -> wait 15s -> 10 01`), `PBM 0x756/0x75E` adres düzeltmesi ve `TPMS 0x726:2813..2816` (`(((256*A)+B)/3 + 22/3)` kPa) ayrı bir import/patch ile eklenmelidir (`vehicle_verified: false`).

---

## 5. Ölü-Uç Defteri (Dead-End Ledger, 2026-12-28)

| Hedef | URL / Kaynak | Kanal | Durum / Sebep | Tarih |
|---|---|---|---|---|
| Ford `0x27` SocketCAN tool | `https://github.com/jakka351/SecurityAccess0x27` | GitHub | `git clone` → `Repository not found` (silinmiş / gizli / yeniden adlandırılmış) | 2026-12-28 |
| Ford Focus/Prius CAN hack | `https://github.com/andrewraharjo/CAN-Bus-Hack_Prius_Focus` | GitHub | `url_ledger.py`: `SKIP` (`DOWNLOADED_INGESTED`, rows=53) — tekrar taranmadı | 2026-12-28 |
| Ford `SID208`/`SID807`/`DCM3.5`/`MD1` DPF `31 01` RID & `IQA` `2E` DID | GitHub / FORScan / Drive2 / DE/PL forumlar | Web | Açık kaynak ham CAN capture/hex tablosu yok; tescilli/FORScan içi (`NeedsCapture`) | 2026-12-28 |
| Ford `PBM 0x756` EPB Bakım Modu `31 01` RID | GitHub / FORScan / Drive2 / DE/PL forumlar | Web | Açık kaynak ham CAN RID yok; yalnız manuel pedal/anahtar prosedürü doğrulandı (`NeedsCapture`) | 2026-12-28 |
| Ford `SID206`/`SID208`/`SID807`/`DCM3.5`/`MD1` `0x27` Seed-Key | GitHub / GitLab / Codeberg | Web | `ford_uds_studio` (`vbflasher`) + `JJTech0130` ötesinde açık kaynak algoritma/secret bulunamadı | 2026-12-28 |
