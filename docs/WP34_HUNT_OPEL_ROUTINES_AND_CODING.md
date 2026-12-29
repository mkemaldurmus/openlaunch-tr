# WP34 — Opel / Vauxhall Aktif Diagnostic Routine (`0xAE`, `0x3B`, `0x31`, `0x2F`, `0x2E`, `0x30`) ve Variant/BCM/IPC/EHU/PROXI Coding Derin Avı

**Tarih:** 2026-12-28  
**Track:** Opel / Vauxhall (GM GMLAN dönemi + PSA/Stellantis dönemi)  
**Mod:** Salt araştırma — `.rs` kaynağı, `data/openlaunch_unified.sqlite` ve git geçmişi **değiştirilmedi**; `git commit`/`git push` yok; `url_ledger.py sync --strict` **çalıştırılmadı** (SQLite yazıyor).  
**Staging (gitignored):** [`data/staged/wp34_opel/`](file:///home/kemal/Desktop/openlaunch-tr/data/staged/wp34_opel/)  
**Extract JSON:** [`data/staged/wp34_opel/extracted/`](file:///home/kemal/Desktop/openlaunch-tr/data/staged/wp34_opel/extracted/) (9 JSON dosyası + manifest)  
**Manifest:** [`data/staged/wp34_opel/manifest.json`](file:///home/kemal/Desktop/openlaunch-tr/data/staged/wp34_opel/manifest.json)  
**Tüm yeni kayıtlar:** `vehicle_verified: false` — yazılım/şema doğrulaması gerçek ECU/araç doğrulaması değildir.

---

## 1. Yerel Baseline (`data/openlaunch_unified.sqlite` read-only)

### 1.1 Tablo toplamları

| Tablo | Toplam |
|---|---:|
| `routines` | 176.360 |
| `proxi_coding` | 107.756 |
| `dids_pids` | 831.224 |
| `ecus` | 86.921 |
| `dtcs` | 471.550 |
| `seedkey_refs` | 11.446 |
| `can_messages` | 130.424 |
| `manuals` | 83.685 |
| `translations` | 42.678 |
| `wmi` | 913 |
| `sources` | 12.165 |
| `ecu_topology` | 10.533 |

### 1.2 Opel ile ilişkili marka sayımları (exact)

| Tablo | `opel` | `gm` | `saab` | `psa` | `stellantis` | Not |
|---|---:|---:|---:|---:|---:|---|
| `routines` | **1** | **39** | **120** | **3.793** | **327** | `gm` ve `stellantis` tamamen `data/global/erdesigns-delphi-obd/catalogs/{gm,stellantis}.json` sentetik/placeholder; `opel=1` gerçek GDS2 capture; `saab=120` gerçek MIT openLAN suite ama Saab 9-3 etiketiyle |
| `proxi_coding` | **190** | **6** | **163** | **2.836** | **3.000** | `gm=6` sentetik; `opel=190` = sadece 4 PSA NAC config (`CORSA 48`, `MOKKA 48`, `ZAFIRA_LIFE 48`, `CORSA-E 46`); `saab=163` gerçek MIT openLAN `$3B` |
| `dids_pids` | 2.573 | 2.777 | (yok/0 görünür) | 15.403 | 3.444 | `vauxhall=6.834` ayrı etiket; PSA-Opel did'leri ağırlıkla `psa`/`stellantis` altında çapraz etiketli |
| `ecus` | 76 | 79 | 13 | 1.024 | 210 | |
| `dtcs` | 6.052 | 7.925 | 101 | 44.790 | 10.417 | |

### 1.3 Kaynak kırılımı (audit)

- `routines opel=1`: `PabloSoage-opendash/.../ActuatorsTest.kt` — EGR CPID `0x1C`, `AE 1C 80 vv 00 00 00`, TX `0x7E0` / RX `0x7E8`, 50%→`0x7F`, 95%→`0xF2`, `vehicle_verified=false`.
- `routines gm=39`: 28 `uds_routine` + 11 `actuator_test`, sadece `erdesigns-delphi-obd/catalogs/gm.json` (sentetik örnekler; gerçek GM/Opel hex'i değil).
- `routines stellantis=327`: 159 `uds_routine` + 168 `actuator_test`, sadece `erdesigns-delphi-obd/catalogs/stellantis.json` (sentetik).
- `routines psa=3.793`: 1.105 `psa_re_routine` + 2.202 `psa_re_ioctl_routine` + 477 `psa_bsi_write_bench` + 7 `psa_espmk100_uds` + 2 WP33 NEA2020 OTA/write ref.
- `routines saab=120`: `openECU 22`, `openREC 22`, `openEUC 20`, `openACC 19`, `openTCM 15`, `openBCM 10`, `openMIU 8`, `openTCS 3`, `openAHL 1` — hepsi `data/staged/wp32_deep_hunt/opel_vw/...` MIT, `vehicle_verified=0`.
- `proxi_coding saab=163`: `openMIU 67`, `openACM 52`, `openBCM 20`, `openEUC 13`, `openAHL 4`, `openREC 4`, `openECU 1`, `openACC 1`, `openTCM 1`.
- `proxi_coding opel=190`: sadece `ludwig-v-psa-nac-rcc/Configs/{CORSA,MOKKA,ZAFIRA_LIFE,CORSA-E}.nac` (PSA NAC/RCC config zone'ları).
- `proxi_coding stellantis=3.000`: PyPSADiag `telecoding_field` (NAC 737, IVI 366, RCC 366, CIROCCO 283, BSI2010 177, …) + sentetik 34 `coding_block`; Opel seçenekleri bu tabloda `brand=stellantis` altında duruyor, `opel` altında değil.

**Sonuç:** Opel için DB'de gerçek aktif routine neredeyse yok (`1` EGR kaydı); GM-era Opel `$AE` tabloları `saab` altında, PSA-era Opel coding değerleri `stellantis`/`psa` altında çapraz etiketli. WP34 bu boşluğu extract JSON'ları ile belgeliyor; DB'ye yazmadı.

---

## 2. En Önemli Yeni Bulgu — GM-Era Opel GMLAN `$AE` / `$3B` Aktif Komut Tabloları (Owner-shared CSV)

### 2.1 Kaynak ve kapsam

- **Kaynak makale 1:** [`Siogun — Как запустить принудительный прожиг с ELM327. И не только.`](https://www.drive2.ru/l/585713693480721515/) (Drive2, 2021-04-04, Opel Zafira Tourer 2015 1.6 dizel **B16DTH** MT). Makale, halka açık Google Drive klasörü [`164SRDwwiFrSLTBBlfy185gAI2WAZ9vre`](https://drive.google.com/drive/folders/164SRDwwiFrSLTBBlfy185gAI2WAZ9vre) içindeki CSV komut setlerine bağlanıyor.
- **Kaynak makale 2:** [`Siogun — Сервисные операции с помощью elm`](https://www.drive2.ru/l/595975160624844190/) (Drive2, 2021-08-12, aynı B16DTH araç): yakıt basınç regülatörü öğrenme, zorunlu DPF rejenerasyonu, fan/yakıt pompası/ısıtıcı testleri, rölanti düzeltmesi.
- **Kaynak makale 3:** [`Candro77 — Сброс счетчика ресурса масла на дизельной Антаре 2,2 рестайлинг`](https://www.drive2.ru/l/558864719042054878/) (Drive2, 2020-04-30, Opel Antara 2013 **A22DM** 2.2 dizel AT 4WD): `3B6DFF` / `3b6d80` yağ ömrü sıfırlama, `1A6D` okuma.
- **Google Drive'dan indirilen (public share, login/paywall yok):**
  - `COM_RESET_LEARN.csv` — 28 satır (SHA-256 manifestte)
  - `COMMANDS_B16DTH_PID.csv` — 158 satır
  - `B16DTH_PID_Torque.csv` 241 satır, `B16DTH_PID_CarScanner.csv` 235 satır (salt-okunur PID)
  - `PID_ABS_BCM_STEER_Torque.csv` 73 satır, `PID_ABS_BCM_STEER_CarScanner.csv` 69 satır (salt-okunur PID + header eşlemesi)
  - `TesterPresent.csv` 1 satır (`3E` header `7E0`)
- **Lisans:** Drive2 yazısı/Google Drive klasöründe açık lisans dosyası yok; kamuya açık paylaşılmış owner CSV'si. Gitignored lokal araştırma verisi; commit edilmedi. `license: "No explicit license ..."` extract JSON'da kayıtlı.
- **Doğrulama:** Paylaşan kullanıcı bazı komutları aracında denediğini belirtiyor; ancak ham CAN trace/ECU cevap baytları yok; makale kendisi "komutların çoğu tarafımca test edilmedi" uyarısı veriyor. **Tüm satırlar `vehicle_verified=false`.**

### 2.2 Extract sayımları (`opel_gm_gmlan_commands.json`)

- Toplam CSV komut satırı: **186** (28 + 158)
- Servis kırılımı: `0xAE = 174`, `0x3B = 4`, `0x04 = 5`, `0x3E = 3`
- Aktif servis satırı (`AE`+`3B`+`04`): **183**
- Header kırılımı: `7E0 = 109`, `241 = 60`, `254 = 5`, `243 = 10`, `242 = 1`, boş = 1
- Header→ECU eşlemesi (CSV PID prefix'lerinden türetilmiş):
  - `0x7E0` / `0x7E8` → Engine ECM
  - `0x7E1` / `0x7E9` → TCM
  - `0x241` / `0x641` → BCM
  - `0x243` / `0x643` → ABS/ESP
  - `0x242` / `0x642` → Steering/EPS
  - `0x254` / `0x654` → Electric parking brake (EPB)
- `ModeAndPID` sütunu ELM327 hex payload'ıdır (ör. `AE24C000000000` = `$AE`, CPID `0x24`, data `C0 00 00 00 00`). ELM327/ISO-TP wire framing (ör. 0x7E0 üzerinde `07` PCI baytı) adaptör tarafından üretilir; CSV'de yok.
- `startDiagnostic` / `stopDiagnostic`: BCM/ABS/EPB satırlarında `ATCRA641` / `ATCRA643` / `ATCRA654` / `ATCRA7E8` gibi ELM AT filtre komutları; reset/learn satırlarında `stopDiagnostic=AE288000000000` (öğrenme/sıfırlamayı bitirme/commit komutu). CSV'de ayrıca "COM Команда по завершению обучения/сброса" satırı `AE 28 80 00 00 00 00` olarak var.

### 2.3 Kritik komutlar (exact)

#### Motor — yağ ömrü / DPF / AdBlue / öğrenme (`0x7E0 → 0x7E8`)

| İşlev | Payload (ELM hex) | Header | Not |
|---|---|---|---|
| **Engine oil life reset → 100%** | `3B 6D FF` | `7E0` (CSV); Antara yazısında header açıkça yazılmamış | `3B` GMLAN WriteDataByIdentifier, DID `0x6D`, değer `0xFF` = %100. Antara 2013 A22DM'de kullanıcı raporu; `vehicle_verified=false`. |
| **Engine oil life reset → 50%** | `3B 6D 80` | `7E0` (CSV `3B6DFF`; Antara yazısı `3b6d80`) | `0x80` = %50. |
| **Engine oil life read** | `1A 6D` | `7E0` | CSV formulü `A*100/255` (CarScanner) / `B*100/255` (Torque); article `A*100/255`. `$1A` GMLAN ReadDataByIdentifier. |
| **Idle correction write +10 / +20 / 0** | `3B 46 89` / `3B 46 8D` / `3B 46 7F` | `7E0` | DID `0x46`; makale "rölanti düzeltmesi" olarak açıklıyor. |
| **DPF forced regeneration** | `AE 24 C0 00 00 00 00` | `7E0` | CPID `0x24`, param `C0 00 00 00 00`; zorunlu/statik DPF rejenerasyonu. |
| **A20DTH (2.0 CDTi) DPF regeneration** | `AE 0F 00 00 30 00 00` | `7E0` | CPID `0x0F`; Astra J / Insignia A 2.0 CDTi. |
| **DPF reset (replacement)** | `AE 24 00 80 00 00 00` + stop `AE 28 80 00 00 00 00` | `7E0` | DPf değişimi/sıfırlama; finish komutu `AE288000000000`. |
| **Differential pressure sensor reset** | `AE 24 00 10 00 00 00` + `AE 28 80 00 00 00 00` | `7E0` | |
| **Exhaust temperature sensor reset** | `AE 24 00 08 00 00 00` + finish | `7E0` | |
| **Catalyst reset** | `AE 24 00 40 00 00 00` + finish | `7E0` | |
| **NOx catalyst reset** | `AE 24 00 00 80 00 00` + finish | `7E0` | |
| **AdBlue data reset** | `AE 24 00 00 40 00 00` + finish | `7E0` | |
| **AdBlue level reset** | `AE 24 00 00 10 00 00` + finish | `7E0` | |
| **Crankshaft sensor learn** | `AE 24 00 01 00 00 00` + finish | `7E0` | |
| **Reset learned values** | `AE 19 01 00 00 00 00` | `7E0` | |
| **Idle speed regulator reset** | `AE 14 10 00 00 00 00` + finish | `7E0` | |
| **Small injection quantity learning (IMA/IQA-style)** | `AE 1B 80 00 00 00 00` | `7E0` | "Обучение малого кол. впрыска топлива"; gerçek injector kodlama değeri/byte'ı değil, adaptasyon öğrenme komutu. |
| **Neutral gear learning** | `AE 20 00 00 00 02 00` | `7E0` | "Обучение нейтральной передачи (выбрать нейтраль)". |
| **Clutch pedal learning** | `AE 20 00 00 00 00 00` | `7E0` | "Обучение педали сцепления (нажать и держать)". |
| **Fuel pressure regulator learn** | `AE 1A 00 80 00 00 00` | `7E0` | |
| **Release all actuator control** | `AE 00` | `7E0` | `$AE` CPID `0x00`. |

#### EPB (`0x254 → 0x654`) ve ABS/ESP (`0x243 → 0x643`) ve BCM (`0x241 → 0x641`)

| ECU | İşlev | Payload | Header |
|---|---|---|---|
| EPB | EPB calibration | `AE 01 20` | `254` |
| EPB | EPB cable replacement procedure | `AE 01 02` | `254` |
| EPB | EPB service apply | `AE 01 08` | `254` |
| EPB | EPB service release | `AE 01 10` | `254` |
| EPB | TesterPresent | `3E` | `254` |
| ABS/ESP | Automatic brake bleeding | `AE 01 03 00 C0 00 FF` | `243` |
| ABS/ESP | Steering wheel zero position learn | `AE 02 40 40 00 00 00` | `243` |
| ABS/ESP | Brake pedal position learn | `AE 02 08 08 00 00 00` | `243` |
| ABS/ESP | Accelerometer learn | `AE 02 20 20 00 00 00` | `243` |
| ABS/ESP | Booster pump motor on / off | `AE 02 00 00 03 00 00` / `AE 02 00 00 01 00 00` | `243` |
| ABS/ESP | ABS motor command 12 / 6 / 0 | `AE 01 02 00 00 00 B4` / `AE 01 02 00 00 00 5A` / `AE 01 02 00 00 00 00` | `243` |
| BCM | Battery data reset (BMS/battery adaptation reset) | `AE 3A 02 02 00 00 00` | `241` |
| BCM | Battery data reset off | `AE 3A 02 00 00 00 00` | `241` |
| BCM | Brake pedal learning | `AE 05 01 01 00 00 00` | `241` |

#### Motor aktüatör testleri (B16DTH/B20DTH; `0x7E0`)

CSV'de 100+ `$AE` aktif testi var; öne çıkanlar (tam liste extract JSON'da):

- **EGR CPID `0x1C`:** 0% `AE 1C 80 00 00 00 00`; 10% `AE 1C 80 19 00 00 00`; 25% `AE 1C 80 40 00 00 00`; 50% `AE 1C 80 7F 00 00 00`. Bu, DB'deki mevcut `opel` EGR kaydının (`AE 1C 80 vv 00 00 00`, 50%→`0x7F`) bağımsız ikinci kaynağıdır.
- **Throttle CPID `0x1F`:** motor throttle close/open `AE 1F 80 E3 00 00 00` / `AE 1F 80 1D 00 00 00`; throttle positions 11%/50%/89% `AE 1F 40 00 1D 00 00` / `...80...` / `...E3...`.
- **Swirl flap CPID `0x15`:** 10%–90% `AE 15 80 xx 00 00 00` (`0x19/0x33/0x4C/0x66/0x7F/0xE5`).
- **Turbo vane CPID `0x11`:** 10% `AE 11 10 00 00 00 19`, 20% `...33`, 30% `...4C`, 90% `...E5`; vane actuator CPID `0x12`: `AE 11 20 00 00 19 00` … `...B2 00`.
- **Glow plugs CPID `0x1B`:** plug 1–4 `AE 1B 30 80/40/20/10 00 00 00`; off `AE 1B 20 F0 00 00 00`.
- **Injector power balance CPID `0x18`:** off `AE 18 00 00 00 00 00`; cylinder 1/2/3/4 `AE 18 80 80/10/40/20 00 00 00`.
- **Engine speed CPID `0x14`:** 900/1000/1100/1200/1300/1400/1500/2000 rpm → `AE 14 40 00 70/7D/89/96/A2/AF/BB/FA 00 00` (`rpm/8` ölçeği ile uyumlu).
- **AdBlue CPID `0x24`:** tank heater on/off `AE 24 00 00 0C/08 00 00`; line heater on/off `AE 24 00 00 03/02 00 00`; pump CW/CCW/stop `AE 24 00 02 00 00 7F` / `...20` / `...00`; leak check on/off `AE 24 00 00 30/20 00`; relays 1&2 on/off `AE 24 00 00 03/02 00`; injector on/off `AE 24 00 00 C0/80 00`.
- **Diğer:** fan speeds CPID `0x20`, MIL indicator `AE 20 C0...` / `AE 20 80...`, piston cooling valve CPID `0x10`, oil pressure regulating valve CPID `0x10`, fuel pump CPID `0x18`, fuel heater CPID `0x1B`, A/C clutch CPID `0x20`, generator L terminal `AE 20 0C...` / `AE 20 08...`, rail pressure CPID `0x1A`.

#### BCM aktif çıkışlar (`0x241 → 0x641`)

60 satır BCM `$AE` komutu var: wipers (high/low/stop/park), rear wiper/washer, windshield washer, headlamp washer, front/rear fog, left/right headlamp, turn indicators, position lamps, interior/boot/instrument/accent lighting, hazard switch illumination, alarm/start-stop/window-lock indicators, cigar lighter, ignition/accessory relays, battery power-management relay, center brake lamp, high-beam shutters. Tam liste `opel_gm_gmlan_commands.json` içinde.

---

## 3. Corsa E IPC — Tam Konfigürasyon Kataloğu ve GMLAN Protokolü

**Kaynaklar:**
- [`breakgimme/CorsaEIPC`](https://github.com/breakgimme/CorsaEIPC), commit `d064f74617a96cbe654cb020517c441a071710dd`, **lisans dosyası yok (`unlicensed-public-github`)**, C/C++/JS/Python. README: kendi bench cluster'ında test edilmiş, VIN swap sonrası araçta çalışmış; ancak yine de bağımsız doğrulama yok.
- [`r00li/CarCluster`](https://github.com/r00li/CarCluster), commit `4d26bd9fee3c428100d1c28391d5f56b83b72019`, **GPL-3.0**, `CarCluster/src/Clusters/Opel_CorsaE/OpelCorsaECluster.cpp` + `Misc/README_WIRING_OPEL_CORSA_E.md`.

### 3.1 Fiziksel/protokol

- **Bus:** GMLAN single-wire CAN (SWCAN), **33.3 kbps**, 11-bit standard ID, ISO-TP.
- **TX = `0x24C`, RX = `0x64C`** (standard request/response).
- **Corsa E IPC pinout:** pin 3 = GMLAN (CAN H; CAN L → GND), pin 7 = +12 V permanent, pin 8 = +12 V ignition, pin 19 = GND; pin 9/14 opsiyonel DIC switch (600 Ω up / 1'800 Ω down / 3'300 Ω set-clear).
- **UDS/GMLAN servisleri:**
  - Read: `1A <DID>` → `5A <DID> <data>`
  - Write: `3B <DID> <data>` → `7B` (veya `7B <DID>`); `$27` unlock gerekir; yazma sonrası readback zorunlu.
  - Clear DTC: `04` → `44`
  - Reboot: `AE FD 40` → `EE FD`
  - VIN finalize: `AE 30` → `EE 30`; `AE 28 80` → `EE 28`; ayrıca `DID A7 = 00` yazımı
  - Session (opsiyonel): `3E`→`7E` tester present; `10 02`→`50 02`; `28`→`68`
- **Security Access:** `27 01` seed → `27 02 <key_hi> <key_lo>`; **algorithm 108 (0x6C)**:
  ```
  swap16(x) = ((x << 8) | (x >> 8)) & 0xFFFF
  v = (swap16(seed) - 0x8F53) & 0xFFFF
  v = (swap16(v) + 0x933E) & 0xFFFF
  key = ((v >> 7) | (v << 9)) & 0xFFFF
  ```
  Kaynak `Key108.h`; repo `check_compile.py` 65,536 key'i doğruluyor; bağımsız donanım doğrulaması yok. `seed=0000` → zaten unlocked; key gönderilmez.
- **CarCluster `$AE` diagnostic testleri (0x24C):**
  - Needle sweep: `03 AE 01 01 00 00 00 00` (payload `AE 01 01`)
  - All indicators/warnings: `03 AE 0C 02 00 00 00 00` (`AE 0C 02`)
  - White display: `03 AE 0C 01 00 00 00 00` (`AE 0C 01`)
  - Exit/release: `00 00 00 00 00 00 00 00`
  - Keepalive `0x100` DLC 0; wake/init `0x101` = `FD 02 10 04 00 00 00 00`
  - Dil broadcast extended ID `0x10730080` DLC1: `00` English, `01` German, `02` Italian, `03` Swedish, `04` French, `05` Spanish, `06` Dutch.
  - **Dokunmayın:** extended ID `0x10EC8040` (VIN/odometre ile bağlı; CarCluster "odometer shows dashes" uyarısı).

### 3.2 Konfigürasyon DID'leri ve 670 seçenek / 742 bit

| DID | Byte | Grup | Named option | Unknown bit |
|---|---:|---|---:|---:|
| `0x02` | 32 | Messages and warnings | 214 | 42 |
| `0x03` | 32 | DEF and extended warnings | 91 | 165 |
| `0xA1` | 20 | HUD, navigation and menus | 80 | 79 |
| `0xA2` | 12 | DTC reporting mask | 32 | 64 |
| `0xA3` | 8 | Display and menus | 62 | 2 |
| `0xA4` | 11 | Vehicle features | 42 | 40 |
| `0xA5` | 32 | System configuration | 74 | 130 |
| `0xA6` | 12 | Indicators | 69 | 27 |
| `0xA8` | 5 | Units and gauges | 6 | 21 |
| **Toplam** | | **9 config DID** | **670** | **570** |
| `0x90` | 17 | VIN (ASCII, I/O/Q yok) | — | — |

- **742 named bit** (`670` control; multi-bit field'ların popcount toplamı); `OptionCatalogue.h` + `Options.h` senkron; bilinmeyen 570 bit korunuyor (`OptionEdit.h`).
- Extract `corsa_e_ipc_coding.json` içinde her seçenek: `did`, `byte`, `mask` (`0xNN`), `mask_binary`, `bit`, `bit_positions`, `named_bits`, `name`, `tags`, `kind`. Tam 670 kayıt.
- Örnek isimler (yetişkin gözüyle önemli olanlar): DID `0x02` byte 22 mask `0x02` "Service Diesel Particulate Filter Enable"; DID `0xA6` byte 0 mask `0x02` "Particulate Filter Indicator", mask `0x04` "Oil Change Indicator"; DID `0xA4` byte 7 mask `0x0F` "DOD Total Cylinders"; DID `0xA5` byte 31 mask `0xE0` "ECO Index Vehicle Type". Full liste JSON'da.

---

## 4. PyPSADiag — Opel/Vauxhall Coding Option Bytes (PSA-era)

**Kaynak:** `data/stellantis/pypsadiag/json/` (GPL-2.0, `LICENSE.txt`), read-only local clone; 7 dosya:
`ABRASR/ESP90.json`, `ABRASR/ESPMK100_UDS.json`, `BMF/BSI2010.json`, `TELEMAT/NAC.json`, `TELEMAT/RCC.json`, `TELEMAT/IVI.json`, `COMBINE/COMBINE_UDS.json`.

**Extract:** `pypsadiag_opel_coding.json` — **47 kayıt** = 46 keyword-match (Opel/Vauxhall/Corsa/Mokka/Grandland/Zafira/Combo/Astra/Crossland/Frontera vb.) + 1 explicit `840E` P2Q0 (Mokka B eşlemesi `psa-re/cars/P2.yml`'den türetildi). Dosya kırılımı: ESP90 19, ESPMK100 1, BSI2010 2, NAC 8, RCC 3, IVI 13, COMBINE 1.

**Not:** Bu kayıtlar DB'de `brand=stellantis` (`telecoding_field`) / `brand=psa` altında; `brand=opel` altındaki 190 satır sadece 4 NAC config. WP34 extract'i Opel seçeneklerini exact zone/field/byte/mask değeriyle görünür kılar.

### 4.1 Öne çıkan exact değerler

| ECU | TX/RX | Zone / Field | Byte / mask | Opel/Vauxhall seçenek değeri |
|---|---|---|---|---|
| **ESP90** | `6AD`/`68D` | zone 2101 `CFG_000_FREIN_UDS_CPR` (byte 7, 48-bit) | `byte 7` | `Citroen Berlingo SWB (K9) / Opel Combo SWB (K9)` = `FFFFF7FFFFFF`; `Opel Grandland X (P1UO)` = `FFFFFFFDFFFF` |
| **ESP90** | `6AD`/`68D` | zone 2101 `CFG_000_FREIN_UDS_CPR-38` (byte 9, 80-bit) | `byte 9` | `Opel Grandland X ICE / Corsa F` = `FFFFFFFFFDFFFFFFFFFF`; `Grandland X 4x2 PHEV / C3 electric / Frontera electric` = `7FFFFFFFFFFFFFFFFFFF`; `Grandland X 4x4 PHEV / Grandland / Frontera 7 seats` = `BFFFFFFFFFFFFFFFFFFF`; `Corsa-e (P2JO)` = `FFFFFFFFFFBFFFFFFFFF`; `Astra SW GSE / C3 Aircross A88` = `FFFFFFFFFFFFFFFFFFFD`; `Mokka` = `FFFFFFFFFFFFFEFFFFFF`; `Astra sedan` = `FFFFFFFFFFFFFFFFFBFF`; `Astra sedan PHEV` = `FFFFFFFFFFFFFFFFBFFF` |
| **ESPMK100_UDS** | `6AD`/`68D` | zone 2101 `CFG_000_FREIN_UDS_CPR` (byte 5, 32-bit) | `byte 5` | `Opel Mokka (P2JO) Restyle` = `FFFDFFFF` |
| **BSI2010** | `752`/`652` | zone 2350 `CFG_AWS_BSI_TABLE_JAUGE_HUILE_000` (Type of car) | `byte 0`, 16-bit mask | `810D` = `Corsa P2JO - Berlines 5 Porte`; `840E` = `P2Q0` (P2Q0 = Opel Mokka B / Mokka-e in `psa-re/cars/P2.yml`) |
| **NAC** | `764`/`664` | zone 2108 params: `Manufacturer's brand` | `byte 2`, mask `11100000` | `Opel` = `10000000`; `Vauxhall` = `10100000` |
| **NAC** | `764`/`664` | zone 2108 `Vehicle model` | `byte 6`, mask `11111111` | `0x06` = Corsa F; `0x07` = Corsa F; `0x08` = Mokka; `0x09` = Mokka; `0x10` = Grandland |
| **NAC / RCC** | `764`/`664` | zone 2112 `Type of steering-mounted controls` | `byte 0`, mask `11110000` | `State 12 - Opel - AEE2010` = `10110000` |
| **RCC** | `764`/`664` | zone 2108 `Manufacturer's brand` | `byte 2`, mask `11100000` | `Opel` = `10000000`; `Vauxhall` = `10100000` |
| **IVI** | `764`/`664` | zone 210B `Car model` | `byte 28`, mask `11111110` | `00000000` Astra sedan / Zafira Vivaro Life / Vivaro; `00000010` Astra SW / DS4 Crossback; `00000100` Corsa F; `00000110` Mokka; `00001000` Mokka (GSE); `00010010` Combo Life S; `00010100` Combo Life M; `00010110` Zafira Vivaro Life M / Vivaro M |
| **IVI** | `764`/`664` | zone 210B `Manufacturer's brand` | `byte 31` ve `byte 32`, mask `11111000` | `Opel` = `00100000`; `Vauxhall` = `00101000` (her iki byte için) |
| **COMBINE_UDS** | `75F`/`65F` | zone 2100 `CFG_DQY_CMB_DAT_DG_BRAND_CFG_001` | `byte 11`, mask `01110000` | `Opel` = `01000000` |

Tam 47 kayıt (tüm kombinasyon etiketleri, zoneLength, field_id, source_file) `pypsadiag_opel_coding.json` içinde.

---

## 5. PSA-RE — Opel Platformu Aktif Routine ve IOCTL'leri (UDS `0x31` / `0x2F`)

**Kaynak:** `data/stellantis/psa-re-parsed/diag/{routines,ioctls}.json` (Apache-2.0, `prototux/PSA-RE` commit `b4f092cd…`), `data/stellantis/psa-re/cars/*.yml`.

**Opel platform araç eşlemesi:**

| Car kodu | Opel modeller | Mimari | Diag |
|---|---|---|---|
| `A88` | Crossland X | `AEE2010.ev` | var (49 ECU modeli) |
| `K0` | Vivaro C / Zafira Life | `AEE2010.ev` (+electric) | var (53 model) |
| `K9` | Combo Life / Combo Cargo | `AEE2010.ev` (+electric) | var (41 model) |
| `P2` | Corsa F / Corsa-e / Mokka B / Mokka-e | `AEE2010.ev` (+electric) | var (63 model) |
| `P8` | Grandland X | `AEE2010.ev` (+electric) | var (82 model) |
| `CC24` | Frontera | `AEE2010.full` (+electric) | `ecu_models` yok; AEE2010.full 216 routine / 406 ioctl Opel'e atfedilmedi |
| `P5` | Astra L | `NEA2020.full` | **diag verisi yok** |
| `P64` | Grandland II | `NEA2020.full` | **diag verisi yok** |
| `O2` | Rocks-e | `none` | yok |

**Extract sayımları (`psa_re_opel_platform_routines.json`):**
- AEE2010.ev toplam: **389 routine**, **384 ioctl**
- Opel platformu ECU modelleri (A88/K0/K9/P2/P8): **130 model**
- Filtrelenmiş: **379 routine + 332 ioctl = 711 kayıt** (her kayıtta `opel_car_files_with_model`, `source_file`, `params`, `results`, `vehicle_verified=false`)
- `uds_request_candidate`: `31 01 <RID_HI> <RID_LO>` (standart UDS start türetimi; ham capture değil).

### 5.1 ESP90 kritik routine'leri (18)

| Routine | İşlev | Not / Parametre |
|---|---|---|
| `0x02` / `0x03` / `0xDF00` | **Steering wheel angle sensor calibration (SAS)** | `0x02/0x03` parametre `ROUTINE_IDENTIFIER` bits `1.7-2.0`; `0xDF00` `ACTIVATIONTYPE` default `0xFF`; sonuç `0x02` calibrated, `0x03` error, `0x04` stopped |
| `0xDF05` | **Brake bleeding** | `ACTIVATIONTYPE1` bits `1.7-2.0`, default `0x101`; max süre 25.000 ms; sonuç açıklamaları arka sol teker bleed screw dahil |
| `0xDF01` | Longitudinal acceleration sensor calibration | `ACTIVATIONTYPE` |
| `0xDF16` | Recirculation pump | `ACTIVATIONTYPE` + `BYTE_6_DF16` bits `2.7-2.0` |
| `0x0600` | Defragmenting ESP ECU memory | parametresiz |
| `0x0401` / `0xDF06` | **Reactivation of automatic application of EPB** | `ACTIVATIONTYPE`, `ACTIVATIONTYPE1` |
| `0xDF09` | Application of motorised calipers | |
| `0xDF0E` | Release of motorised calipers | |
| `0xDF13` | First activation of electric parking brake | |
| `0xDF14` / `0xDF15` | Replacement of rear right / left motorised brake caliper | |
| `0xDF20` / `0xDF21` | Replacement of EPB right-hand / left-hand actuator | |
| `0xDF23` / `0xDF25` | `ROUTINE_DF23` / `ROUTINE_DF25` placeholder | isim yok |
| ABSMK100_UDS | `0x01/0x02/0x03` Recirculation pump | |
| ESPMK100_UDS | `0x01` Application of motorised calipers; `0x02/0x03` Recirculation pump | |

**Kritik boşluk (PSA-era):** AEE2010.ev `CMM_DCM71` (1.5/1.6 BlueHDi) 11 routine, `CMM_MD1CS003` 10 routine ve `CMM_MG1CS042` 40 routine içinde **isimli DPF zorunlu rejenerasyon / AdBlue reset / enjektör kodlama routine'i yok** (DFxx placeholder). `MG1CS042` `0xDFE8` "Motorised throttle housing" var; DPF/SCR reset gerçek isim/hex eşlemesi hâlâ açık.

---

## 6. OpenLAN Cross-Label (`saab` 120 `$AE` + 163 `$3B`)

**Kaynak:** `data/staged/wp32_deep_hunt/opel_vw/openlan93ng/*` + `jbsanderson92-openECU`, MIT, WP32'de staged ve DB'ye `brand=saab` olarak işlenmiş. **Extract:** `openlan_opel_family_crosslabel.json` — 120 routine + 163 proxi_coding tam kayıt.

- **Hedef:** Saab 9-3 9440 (2003–2011), GM Epsilon; Opel Vectra C / Signum / Astra H / Zafira B ile paylaşılan GM Epsilon elektrik ailesi. **Opel'e özel doğrulanmış byte değil.**
- **Repo kırılımı:** routines `openECU 22`, `openREC 22`, `openEUC 20`, `openACC 19`, `openTCM 15`, `openBCM 10`, `openMIU 8`, `openTCS 3`, `openAHL 1`; proxi `openMIU 67`, `openACM 52`, `openBCM 20`, `openEUC 13`, `openAHL 4`, `openREC 4`, `openECU 1`, `openACC 1`, `openTCM 1`.
- **Öne çıkan routine:** TCM `03 AE 08 33 00 00 00 00` → `02 EE 08` (**486-byte shift adaptation reset**, `$27 01/$27 02` opaque algorithm `0x032F`; `0x7E1→0x7E9` veya `0x7E2→0x7EA`), TCS `AE C0/C3`, ECM `AE 16` reset, openACC/openBCM/openMIU tabloları.
- Bu kayıtlar gerçek MIT temiz-oda spec'i; fakat Saab 9-3'e ait. Opel Vectra C/Astra H'da aynı CPID/DID karşılığı olduğu **kanıtlanmadı**; `vehicle_verified=false`.

---

## 7. PSA EHU Aktif Test Komutları (TELEMAT NAC/RCC/SMEG/AIO/MRN)

**Kaynak:** `data/stellantis/arduino-psa-diag/actuators/TELEMAT.md` (GPL-3.0, upstream `ludwig-v/arduino-psa-diag`). **Extract:** `telematic_ehu_active_commands.json` — **38 satır** (NAC/RCC/CN 19 + SMEG/AIO/MRN 19). DB `routines` içinde `TELEMAT.md` kaynaklı satır ve tam `3101DF07` komut string'i **0 hit** (not: genel `0xDF07` RID'i PSA-RE `BSI2010_EV`/`BECH`/`BVA` placeholder routine'lerinde ayrıca bulunur; NAC tactile test ile aynı anlam doğrulanmadı).

**NAC/RCC (PSA-era Opel platform ikizleri için aday; Opel'e özel doğrulama yok):**

| Komut (hex) | İşlev |
|---|---|
| `31 01 DF 07` | Tactile touch screen test (UDS RoutineControl start RID `0xDF07`) |
| `2F D6 00 03 00` | Black screen |
| `2F D6 00 00` | Restore screen |
| `2F D6 60 00` / `2F D6 60 03` | Stop / start camera display control |
| `2F D6 70 03 30 / 40 / 50` | 180° camera display: Standard / Zoom / Lateral view |
| `2F D6 20 00` | Stop sound test |
| `2F D6 20 03 01 08` / `...01 0A` | Sound test front right |
| `2F D6 20 03 02 08` / `...02 0A` | Sound test front left |
| `2F D6 20 03 03 08` / `...03 0A` | Sound test back right |
| `2F D6 20 03 03 08` / `...03 0A` | Sound test back left — **kaynak tabloda aynı byte'lar tekrar ediyor; olası kaynak typo, olduğu gibi korundu** |

**SMEG/AIO/MRN (legacy PSA EHU; Opel PSA-era araçlarda AIO/SMEG görülebilir):** `30 83 00/01/02/11` black screen+keepalive/stop/abort; `30 82 00/01/02/11` blank screen; `30 87 00/01/02/11` camera display; `30 85 00 01/02/03/04 00 64 19` sound tests front-right/front-left/rear-right/rear-left; `30 85 01/02/11` keepalive/stop/abort.

**Not:** `TELEMAT.md` session/security ön koşullarını yazmıyor; `tx/rx` tabloda yok, PyPSADiag NAC/RCC/IVI `0x764/0x664` ipucu olarak ayrı alandan eklendi. Tümü `vehicle_verified=false`; `applies_to_psa_opel_platform_twins` sadece NAC/RCC satırlarında `true`.

---

## 8. Dead-End / İncelenmiş URL Kayıtları (url_ledger.py sync çalıştırılmadı)

Her fetch/clone öncesi `python3 tools/url_ledger.py check <url>` çalıştırıldı. Aşağıdaki `NEW_URL`'ler SQLite'a sync edilmedi; raporda ve `dead_ends.json`'da kayıtlı.

### 8.1 Kullanılan / yeni veri getiren kaynaklar

| URL | Sonuç | Kullanım |
|---|---|---|
| `https://github.com/breakgimme/CorsaEIPC` | HTTP 200, clone `d064f74` | **Ana yeni kaynak:** Corsa E IPC 670 option / 9 DID + GMLAN komutları + algo 108 |
| `https://github.com/r00li/CarCluster` | HTTP 200, clone `4d26bd9` | Corsa E IPC `$AE` test komutları, pinout, 0x10EC8040 uyarısı |
| `https://www.drive2.ru/l/585713693480721515/` | HTTP 200 | B16DTH ELM/Torque komut makalesi; Google Drive linki |
| `https://www.drive2.ru/l/595975160624844190/` | HTTP 200 | B16DTH servis operasyonları; Torque dashboard/komutlar |
| `https://www.drive2.ru/l/558864719042054878/` | HTTP 200 | Antara A22DM yağ ömrü reset `3B6DFF` / `3b6d80`; `1A6D` read |
| `https://drive.google.com/drive/folders/164SRDwwiFrSLTBBlfy185gAI2WAZ9vre` | HTTP 200 | Public folder; 7 CSV indirildi (`COM_RESET_LEARN.csv`, `COMMANDS_B16DTH_PID.csv`, PID dosyaları, TesterPresent) |
| `https://elm3.ru/wp-content/uploads/PIDs/Opel_Astra_K_1.6_2016.csv` | HTTP 200 | Salt-okunur Astra K 1.6 2016 PID (DPF/oil life `1A6D`); aktif routine/coding yok |
| `https://xymetox.github.io/` | HTTP 200 | Zafira B/Astra H/Vectra C/Corsa D/Antara pasif CAN log tabloları; aktif hex/coding bulunmadı |
| `https://github.com/UDSNexus/arduino-psa-diag` | HTTP 200, clone `c1409e60` | Yerel `data/stellantis/arduino-psa-diag` ile aynı (sadece `.git` farkı); duplicate |
| `https://github.com/lvalen91/gminfo_resources` | HTTP 200, clone `896ffee` | GM Global A/B `GM_CAN_UDS_REFERENCE.md`; Opel aktif routine/coding yok; referans |
| `https://github.com/HASwitchPlate/openHASP/discussions/442` | HTTP 200 | GM enhanced PID `AA 0129/012A` DPF read-only; aktif routine/coding yok |
| `https://forum.macchina.cc/t/help-gmlan-request-ids-2017/1156` | HTTP 200 | GMLAN request ID tartışması; aktif Opel routine hex yok |
| `https://hidplanet.lv/ru/useful-information/diagnostics/op-com-coding` | HTTP 200 | OP-COM coding menü yolları (17 örnek); ham hex yok; kapsam referansı |
| `https://github.com/op-com-opel` | HTTP 200 | Org sayfası; kullanılabilir repo yok; tekil `opcom-software` 404 |

### 8.2 Dead-end / erişilemeyen / veri yok

| URL / kaynak | Sonuç | Neden |
|---|---|---|
| `https://github.com/op-com-opel/opcom-software` | HTTP 404 | Repo yok |
| `https://github.com/gm-gds2lite/gm-gds2lite` | HTTP 404 | Repo yok |
| `https://mhhauto.com/Thread-Coding-BSI-Opel-Corsa-F` | HTTP 403 | Login/anti-bot; bypass edilmedi |
| `https://torque-bhp.com/.../vauxhall-opel-gm-dpf-pid/paged/10/` | HTTP 500, 0 B | curl 500; erişilemedi |
| `https://torque-bhp.com/.../vauxhall-opel-gm-dpf-pid/paged/16/` | HTTP 500, 0 B | curl 500 |
| `https://torque-bhp.com/.../vauxhall-opel-gm-dpf-pid/paged/19/` | HTTP 500, 0 B | curl 500 |
| `https://gist.github.com/4b781b3c2b49382173ac258e5d6de32f` | HTTP 200 | Easytronic makalesinin SEO spam kopyası; hex yok |
| `https://github.com/breakgimme/AstraKIPC` | HTTP 404 | Repo yok |
| `https://github.com/breakgimme/InsigniaIPC` | HTTP 404 | Repo yok |
| `https://github.com/breakgimme/CorsaDIPC` | HTTP 404 | Repo yok |
| `https://www.vauxhallownersnetwork.co.uk/threads/vauxhall-corsa-e-instrument-cluster-pinout.905496/` | HTTP 202, 5 KB shell | Challenge/boş içerik; kullanılamadı |
| `https://github.com/YozlenAliev/Opel-Delphi-BCM-Manager` | MIT clone `090640e` | Sadece 93C86 EEPROM VIN/PIN decoder; diagnostic routine/coding hex yok; güvenlik gereği kullanılmadı |
| `https://github.com/v-cu/DPFMonitor` | clone `9bd4665` | VAG-only DPF monitor; Opel'e ilgisiz |
| `https://github.com/Mearman/obd` | MIT clone `0639a2b5` | Sadece read-only PSA UDS/KWP profilleri; coding/adaptive/routine kapsamıyor |
| `https://github.com/tabookot/smo_decode` | MIT clone `4604269d` | ScanMyOpel log decoder; örnek log/protokol tablosu yok |
| `https://github.com/max1666/OpelCan` | clone `51e8192f` | STM32 CAN sniffer donanımı; diagnostic veri yok |
| `https://github.com/op-com-opel/opcom-software` | 404 | (yukarıda) |

**Ek arama notu:** Çok dilli sorgular (RU/DE/EN) son turda `drive2.ru` Antara/Zafira Tourer owner CSV'lerini ve `elm3.ru` read-only PID'lerini ortaya çıkardı. TR/PL/IT/FR dillerinde ek yeni Opel ham hex bulunmadı; daha önceki turda `websearch` bazı sorgularda HTTP 429 verdi (rate-limit), bu turda ilgili sorgular tekrarlandı.

---

## 9. Kalan Boşluklar — Dürüst Blocked Listesi

| Konu | Durum | Neden / Gerekli |
|---|---|---|
| **GM-era Opel DPF zorunlu rejenerasyon** | **Kısmen kapandı:** B16DTH `AE 24 C0 00 00 00 00` (7E0); A20DTH `AE 0F 00 00 30 00 00` | Owner CSV, `vehicle_verified=false`; Astra J/Insignia A/B/Astra K farklı ECU'da doğrulanmalı |
| **Oil life reset** | **Kapandı (GM-era):** `3B 6D FF` (100%), `3B 6D 80` (50%); read `1A 6D` | Antara A22DM kullanıcı raporu + B16DTH CSV; yine de gerçek araç doğrulaması gerekli |
| **EPB service / cable / calibration** | **Kapandı (GM-era aday):** `AE 01 20`, `AE 01 02`, `AE 01 08`, `AE 01 10` header 254; PSA-era ESP90 `0x0401/0xDF06/0xDF09/0xDF0E/0xDF13/0xDF14/0xDF15/0xDF20/0xDF21` | GM komutları owner CSV, PSA routine'leri PSA-RE; ikisi de `vehicle_verified=false` |
| **ABS bleed / SAS / accelerometer learn** | **Kapandı (GM-era aday):** `AE 01 03 00 C0 00 FF` (bleed), `AE 02 40 40 00 00 00` (SAS zero), `AE 02 08 08 00 00 00` (brake pedal), `AE 02 20 20 00 00 00` (accel), header 243; PSA-era ESP90 `0xDF05`, `0xDF00`, `0xDF01` | Gerçek araç doğrulaması yok |
| **BMS / battery reset** | **Kapandı (GM-era aday):** `AE 3A 02 02 00 00 00` (+off `AE 3A 02 00 00 00 00`) header 241 | Sadece CSV; BMS ECU'sunda doğrulanmalı |
| **BCM brake pedal learn / BCM active outputs** | **Kapandı (GM-era aday):** `AE 05 01 01 00 00 00` header 241 + 60 BCM `$AE` çıkış komutu | Owner CSV; donanım doğrulaması yok |
| **Throttle relearn** | Kısmi: B16DTH `AE 1F...` pozisyon/aktüatör testleri var; PSA-era `MG1CS042 0xDFE8` "Motorised throttle housing" var | Gerçek "throttle learn/reset" adımlı sekansı ve kalıcı öğrenme komutu doğrulanmadı |
| **Injector coding (IMA/IQA)** | Kısmi: `AE 1B 80 00 00 00 00` "small injection quantity learning"; gerçek injector kodlama byte/klasörü yok | IMA/IQA kod değerleri ve cylinder bazlı yazma komutları bulunamadı |
| **Easytronic / MTA clutch & gear adaptation** | **Hex yok:** sadece OP-COM/Tech2 menü prosedürleri (Touch Point Adaptation, Learn Gearbox Parameters, Bleed Clutch Hydraulic, Clutch Test, hydraulic fill) | `diagnostdata.com` Meriva A, `car-auto-repair.com`, Drive2 RU ve `motor-talk.de`; ham `$AE`/`$31` hex yok; canlı Tech2/OP-COM CAN trace gerekir |
| **Otomatik şanzıman (AT) adaptation** | Opel'e özel ham hex yok; sadece Saab 9-3 TCM `AE 08 33` shift adaptation reset (openLAN MIT) | Opel AW55/AF40 TCM'de aynı CPID doğrulanmadı; live capture gerekir |
| **GM-era BCM/IPC variant coding bytes (Astra H/J/K, Insignia A/B, Corsa D/E, Mokka A, Vectra C, Zafira B/C, Meriva A/B)** | **Yok:** Opel `proxi_coding=190` sadece 4 PSA NAC config; openLAN 163 `$3B` Saab 9-3; BCM `$AE` komutları aktif çıkış, variant coding değil | GDS2/OP-COM SPS/variant coding ham byte dump'ı halka açık değil; canlı GDS2/OP-COM trace veya SPS `.bin`/ARX dosyası gerekir |
| **PSA-era (2017+) DPF/AdBlue/SCR forced regen, injector coding** | **İsimli routine yok:** PSA-RE DCM71/MD1CS003 DFxx placeholder; DPF/SCR read PID'leri var (B16DTH ve DCM71/MD1CS003 did'leri) | Şimdilik `vehicle_verified=false`; canlı DiagBox/PSA-RE inverse veya OEM trace gerekli |
| **NEA2020 (Astra L, Grandland II / P5, P64)** | **Diag verisi yok** (PSA-RE'de diag klasörü yok) | WP33 OTA bulguları ayrı; aktif routine/coding hâlâ açık |
| **K-Line / CAN-FD / DoIP Opel** | Bu turda yeni aktif routine/coding bulunamadı | Ayrı derin av gerekir; DoIP/ISO-13400 NEA2020 için OEM portal/erişim gerekli |
| **Gerçek araç doğrulaması** | **Yok** | Tüm yeni kayıtlar `vehicle_verified=false`; yazılım/şema doğrulaması ECU firmware/bench doğrulaması değildir; `SafetyMode::RealWrite` dışında kullanılmamalı |

---

## 10. Üretilen Extract Dosyaları ve Önerilen Entegrasyon (kod değişikliği yapılmadı)

`data/staged/wp34_opel/extracted/`:

1. `baseline_counts.json` — SQLite read-only baseline + kaynak kırılımı.
2. `corsa_e_ipc_coding.json` — 670 option / 9 config DID / VIN `0x90` / security 108 meta.
3. `corsa_e_gmlan_commands.json` — Corsa E IPC/CarCluster exact `$AE` ve bus frame'leri.
4. `pypsadiag_opel_coding.json` — 47 Opel/Vauxhall/P2 option baytı (zone/byte/mask/değer).
5. `psa_re_opel_platform_routines.json` — 711 Opel-platform routine/ioctl + ESP90 18 kritik routine + araç eşlemesi.
6. `openlan_opel_family_crosslabel.json` — `saab` etiketli 120 `$AE` + 163 `$3B` GM Epsilon kayıtları.
7. `telematic_ehu_active_commands.json` — 38 PSA EHU test komutu.
8. `opel_gm_gmlan_commands.json` — 186 owner CSV `$AE/$3B/$04/$3E` satırı + Antara oil-life kanıtı + header→ECU eşlemesi.
9. `dead_ends.json` — dead-end / inspected URL ledger.
10. `manifest.json` — tüm dosya SHA-256, URL, commit, lisans, sayım, `vehicle_verified:false`.

**Öneri (yalnızca öneri, uygulanmadı):**
1. `opel_gm_gmlan_commands.json` içindeki `$AE/$3B` satırları ileride bir importer ile `routines`/`proxi_coding` tablolarına `brand='opel'` ve `kind='gmlan_ae_device_control'` / `'gmlan_3b_config'` olarak eklenebilir; `tier='owner_csv_community'`, `confidence='imported_unverified'`, `vehicle_verified=false`, tüm yazma sınıfı `SafetyMode::RealWrite` altında.
2. `pypsadiag_opel_coding.json` kayıtları `proxi_coding`'e `brand='opel'` ile eklenebilir (mevcut `stellantis` kayıtlarıyla duplicate kontrolü yapılarak); `zone/byte/mask/value` birebir korunmalı.
3. `corsa_e_ipc_coding.json` 670 option için ayrı `options` tablosu/JSON import'u; `unknown` bitlerin korunması zorunlu; IPC yazma `$3B` öncesi `$27` algo 108 ve readback doğrulaması; `0x10EC8040` blacklist.
4. `psa_re_opel_platform_routines.json` ESP90 EPB/SAS/bleed routine'leri `routines`'a `brand='opel'`/PSA-erken dönem ayrımıyla; `code` iki byte RID olarak `31 01` start/stop/results mapping.
5. `openlan` `saab` 120/163 kayıtları Opel'e `brand` olarak kopyalanmamalı; sadece `cross_reference`/`platform_family` ilişkisi olarak tutulmalı.
6. `url_ledger.py sync --strict` ayrı bir onaylı oturumda çalıştırılıp bu rapordaki tüm `NEW_URL`'ler ledger'a işlenmeli (bu görevde DB yazımı yasak olduğu için çalıştırılmadı).
