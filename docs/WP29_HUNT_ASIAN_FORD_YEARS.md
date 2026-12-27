# WP29 Çok Kanallı Derin Araştırma Raporu — Ajan 2: Ford Türkiye, Asya (Toyota/Lexus, Hyundai/Kia, Honda, Nissan) & Yeni Nesil Markalar (2000–2026) Model × Yıl × Kabiliyet × Kablo Matrisi

- **Tarih:** 2026-12-27
- **Kapsam:** Model × Yıl (2000–2026) × Okuma (`0x19`/`0x21`/`0x22`/OBD) × Hata Silme (`0x14`/KWP `0x14`) × Yazma/Servis/Adaptasyon (`0x2E`/`0x2F`/`0x30`/`0x31`/`0x27`) × Kablo/Donanım Uyumu (`Vgate vLinker FS USB`, `CAN-FD`, `SGW` bypass, `K-Line`) araştırması.
- **Taranan Kanallar:** GitHub, GitLab, Codeberg, Archive.org, SourceForge, PyPI, crates.io, npmjs.com, resmi üretici/donanım sayfaları (`forscan.org`, `scantool.net`, `vgatemall.com`, `obdlink.com`, `togg.com.tr/en/technical-portal`, `cyanlabs.net`), çok dilli teknik kaynaklar (`EN`/`TR`/`RU`/`JA`/`KO`/`ZH`/`DE`) ve yerel `data/` envanter çapraz denetimi (`opendbc-car`, `caruspex`, `gon7187-techstream`, `gds4all`, `cyanlabs`, `obdb`, `openlaunch_unified.sqlite`).
- **İndirilen/Derlenen Yeni Açık Veri Setleri (Gitignored):** `/home/kemal/Desktop/openlaunch-tr/data/staged/wp29_asian_ford_years/` (**68 dosya, 494.053 byte**, tam SHA-256 `manifest.json`).
- **Doğrulama & Etik Politikası:** Tüm yerel ve indirilen veriler **`vehicle_verified: false`** taşır. Hiçbir paywall, login, CAPTCHA, Cloudflare/Akamai koruması aşılmamıştır; hiçbir `.rs` veya `.py` proje dosyasına dokunulmamıştır.

---

## 1. Yönetici Özeti ve Kritik Donanım / Mimari Bulguları

### 1.1 `Vgate vLinker FS USB` Donanım Gerçeği ve Kod Tabanı Uyarısı
`scantool.net/stn2120/`, `forscan.org` (`home.html`, `changes_history.html`, `download.html`) ve `vgatemall.com` (`downloadcenter/`) üzerinden doğrulanan gerçek donanım sınırları:
1. **Gerçek Kabiliyet (`STN2120` + FTDI USB + Elektronik Switch + FEPS 18V):**
   - `vLinker FS USB`, `STN2120` komut seti üzerine kuruludur (`up to 3 Mbps` UART, 8 KB buffer, 4128 byte uzun ISO-TP çerçeve).
   - **Otomatik elektronik HS-CAN (pin 6/14, 500 kbps) ↔ MS-CAN (pin 3/11, 125 kbps)** geçişini (`STP33` / `STP53`) destekler; manuel toggle switch gerektirmez.
   - **FEPS 18V (pin 13)** programlama voltajını ve **J1850 PWM (41.6k) / VPW (10.4k) / ISO 9141-2 / ISO 14230-4 KWP2000** protokollerini destekler.
   - **Sonuç:** 2002–2020/2022 klasik CAN + MS-CAN + J1850 + K-Line Ford araçlarının **%100'ünde** (Transit V184/V347/V363, Courier B460, Connect V227/V408, Focus Mk2/Mk3/Mk4, Fiesta Mk6/Mk7/Mk8, Kuga Mk1/Mk2/Mk3, Puma 2020–2023, Ranger T6) tam fiziksel katman uyumu sağlar.
2. **Kritik Sınır (`CAN-FD` YOKTUR) ve Kod Tabanı Bulgusu:**
   - `STN2120` çipi **donanımsal CAN-FD (ISO 11898-1 FD) ve DoIP desteklemez** (yalnızca klasik CAN 2.0A/B 250/500 kbps, MS-CAN 125k, GM SW-CAN 33.3k, J1850, K-Line).
   - **Dikkat (`crates/openlaunch-core/src/elm327.rs:1356`):** Mevcut testte `stn_adapter_supports_can_fd("STN2120 v5.1.0", "vLinker FS")` çağrısının `true` döndürmesi **yanlış pozitiftir (donanım gerçeğiyle çelişir)**! (Bu görev kapsamında `.rs` düzenlenmemiştir; uygulama ajanının `vLinker FS` + `STN2120`'yi klasik CAN+MS-CAN olarak ayırıp gerçek CAN-FD için J2534 CAN-FD / CANable-FD `slcan_fd` / SocketCAN istemesi önerilir.)
   - **2021–2026 Ford Geçişi:** `FORScan` changelog ve `opendbc` (`FORD_ESCAPE_MK4_5`, `FORD_RANGER_MK2`, `FORD_MUSTANG_MACH_E_MK1`, `FORD_F_150_MK14`) üzerinde **2023+ Kuga Hybrid/PHEV Mk3.5, 2023/2024+ Ranger P703 (Mk2), 2024+ Transit Custom V710, 2024+ Transit Courier V769, 2024+ Puma facelift** platformları **FD-CAN (CAN-FD) + GWM/SGW** mimarisine geçmiştir. OBD-II portunda GWM üzerinden 500k HS-CAN ile bazı temel/legacy sorgular yanıt verse bile doğrudan CAN-FD alt ağlarındaki modüllere (`IPMA`, `CMR`, `SYNC4`, bazı `BCM`/`ABS` kanalları) `vLinker FS USB` ile erişilemez.
3. **Platform Ortaklığı Tuzakları (Yanlış Marka/Protokol Seçimini Önleme):**
   - **Ford Transit / Tourneo Connect 2022–2026 (3. Nesil):** Rebadged **Volkswagen Caddy Mk5 (VAG MQB)** platformudur! Ford `726`/`720`/`MS-CAN` değil, VAG `01/03/09/17/19` + ODX/SFD mimarisi kullanır (`FORScan` desteklemez).
   - **Toyota Proace (2013–2026) & Proace City (2019–2026):** Rebadged **Stellantis/PSA EMP2 (Expert/Jumpy)** ve **CMP (Partner/Berlingo/Rifter)** platformudur! Toyota `7E0`/`7B0`/`0x750` değil, PSA UDS/KWP (`752:652` BSI, `764:664` telematik, PSA seed-key) kullanır (`data/stellantis/psa-re-parsed/` doğrudan geçerlidir).
   - **Nissan Townstar (2021+):** Rebadged **Renault Kangoo III / Alliance CMF-C** (`16+32` SGW + `ddt4all`/Renault UDS mimarisi).

---

## 2. Faz 1 — Yerel `data/` ve SQLite Mevcut Durum Denetimi

Salt-okunur `data/openlaunch_unified.sqlite` (2026-12-27) ve yerel repo denetimi:

| Marka | `dtcs` | `dids_pids` | `ecus` | `proxi_coding` | `routines` | `can_messages` | `manuals` | Yerel Güçlü Varlıklar & Gerçek Boşluk |
|---|---:|---:|---:|---:|---:|---:|---:|---|
| **ford** | 7.921 | 15.694 | 312 | 6.406 | 298 | 2.761 | 56 | `cyanlabs/asbuilt_blocks.json` (**55 modül, 8.214 blok**), 22 FORScan `.xlsx`, `OBDb`, `opendbc`. **Boşluk:** 298 `routines` satırı `erdesigns` sentetik yer tutucular içeriyor; gerçek açık kaynak `0x31`/`0x2E`/`0x2F` rutin hex'leri (DPF statik regen, BMS reset, EPB, IQA) yok. |
| **toyota / lexus** | 10.820 / 154 | 21.311 / 4.265 | 222 / 34 | 31 / 0 | 230 / 0 | 2.110 / 182 | 63 / 0 | `gon7187-techstream` (`active-tests.md`, `utility-ex-ty-*.md`, `cuw-legacy-addresses.md`), `BETSY` (INF alt-kodları), `parhipov_cars_toyota.json` (`$13`/`$18`/`$19` DTC lehçeleri), `OBDb`, `opendbc`. **Boşluk:** D-4D (`1ND-TV`/`1AD-FTV`/`2AD-FTV`) özel PID CSV + `7E3` `30 81` fan testi + `7B0` fren hava alma ham hex eşlemesi, Proace/PSA yönlendirmesi. |
| **hyundai / kia / genesis** | 8.453 / 838 / 0 | 28.840 / 18.944 / 3.714 | 2.543 / 737 / 12 | 0 / 0 / 0 | 27.038 / 5.664 / 0 | 3.146 / 368 / 44 | 33 / 8 / 0 | `gds4all/decrypted_xef/` (2.981 XML, 2011 öncesi altın madeni), `dpfsentinel-crdi`, `hyundai-nx4-dpf-monitor` (`22ED03`/`22ED1D`), `jejusoul`, `opendbc` (`CAN-FD` dahil 103 CarDocs girişi). **Boşluk:** 2021+ ICU/SGW & 2023/2024+ ccNC/CAN-FD (pin 6/14 vs 12/13 & Ethernet) kesim tablosu. |
| **honda / acura** | 36.762 / 317 | 34.480 / 754 | 16.465 / 13 | 28 / 0 | 203 / 0 | 1.179 / 410 | 44.833 / 6 | `honda/caruspex/data/ecus/honda.csv` (22 tam 29-bit çift), `fl5-can-signals`, `opendbc` (`18DAxxF1` + `BOSCH_CANFD`). **Boşluk:** 2022/2023+ SGW ve CAN-FD kesim yılları (Civic 11G, CR-V 6G, HR-V 3G, ZR-V). |
| **nissan / infiniti** | 4.498 / 201 | 5.806 / 1.351 | 76 / 9 | 4.433 / 0 | 15 / 0 | 1.780 / 102 | 35 / 0 | `ddt4all` (ortak Renault/Nissan ECU'ları), `nisprog` (K-Line 2000–2007), `caruspex/nissan.csv` (`+0x20` RX offset), `opendbc` (`18DAD0F1` gateway). **Boşluk:** 2020/2021+ `16+32` SGW bypass (Qashqai J12, Juke F16, X-Trail T33, Ariya, Townstar). |
| **chery / omoda / jaecoo** | 0 / 0 / 0 | 229 / 0 / 0 | 2 / 1 / 1 | 0 / 0 / 0 | 0 / 0 / 0 | 37 / 0 / 13 | 0 / 0 / 13 | WP25 `dash_t7` (87 DID, 7 ECU TX/RX `+0x08`/`+0x10`), `jaecoo-j5-wican` (40 DID), `Jaecoo-J7-2026` DBC. **Boşluk:** Kapalı `P1/B1/C1/U1` OEM DTC ve 2025+ SGW sınırları. |
| **byd** | 27 | 1.580 | 51 | 3 | 17 | 775 | 1 | `OBDb/BYD-Atto-3`, `byd-mypilot-dbcs`, `byd-obdgauge-pids` (`220008`/`220009`/`221FFC`), `telltale`. **Boşluk:** OTA ile kapatılan BMS CAN akışı & Seal U / Dolphin / Atto 3 2024+ SGW/DoIP sınırları. |
| **mg / saic** | 0 | 2.328 | 19 | 0 | 0 | 149 | 0 | `MG4-EV-OBD-PID` (`MG4-Mods`, 261+104+13 PID), `caruspex/mg.csv` (21 ECU), `SAIC_SK83`/`ESCL_6930` DBC. **Boşluk:** SAIC RMI kapalı DTC sözlüğü & MG4/HS CAN-FD/SGW sınırları. |
| **togg** | **0** | **0** | **0** | **0** | **0** | **0** | **0** | **Yeni Bulgu:** `togg.com.tr/en/technical-portal` ücretli RMI portalı doğrulandı (30 EUR/saat .. 3600 EUR/yıl, login-gated; `T10X`, `T10F`). Açık kaynak sıfır. |

*(Not: Upstream `commaai/opendbc` `master` dalı ile yerel `data/global/opendbc-car/opendbc/car/{ford,toyota,hyundai,honda,nissan,byd,mg}/values.py` satır satır karşılaştırılmış ve %100 güncel/özdeş olduğu doğrulanmıştır.)*

---

## 3. Çok Kanallı İndirilen & Derlenen Yeni Açık Veri Setleri (`data/staged/wp29_asian_ford_years/`)

Tüm dosyalar gitignored `/home/kemal/Desktop/openlaunch-tr/data/staged/wp29_asian_ford_years/` altında toplanmış ve 68 dosya / 494.053 byte için SHA-256 `manifest.json` üretilmiştir (`vehicle_verified: false`):

| # | Veri Seti / Paket | Kanal & Kaynak URL (Commit / Sürüm) | Lisans | Doğrulanmış İçerik & Sayım | Doldurduğu Boşluk |
|---|---|---|---|---|---|
| 1 | **`opendbc_ecu_year_map.json`** | Yerel + Upstream GitHub `commaai/opendbc` (`master` özdeşliği doğrulandı) | `MIT` | **7 marka**, **245 `CarDocs` model×yıl girişi** (Ford 16, Toyota 72, Hyundai/Kia/Genesis 103, Honda/Acura 48, Nissan 4, BYD 1, MG 1) + `CAN-FD` bayrakları + `36` fingerprint ECU + `17` extra ECU adresi (`TX`/`sub_addr`). | Model×Yıl×CAN-FD kesim yılları ve `fw_query` UDS/KWP (`22 F188`, `22 F100`, `22 DE00+x`, `1A 88 01`, `21 83`) doğruluk kaynağı. |
| 2 | **`mondeo-mk4-tdci-obd`** | GitHub: `https://github.com/BorisYurinov/mondeo-mk4-tdci-obd` (`5cb52dfd...`) | `MIT` | Ford Mondeo Mk4 2.0 TDCi (`QXBA`, Euro IV) `7E0→7E8` doğrulanmış DPF UDS `0x22` DID'leri (`22FD89` ADBR, `22FD8A` DSLCR, `22FD88` DSLRT, `22FD87` NOFRE, `2209E2` DP_DPF + ham `62FD8A0573` vb. yanıtlar) + **`780` satır `dpf.csv`**, **`2.051` satır `rezim01.csv`**, **`7` satır `did.csv`** + salt-okunur `obd_readonly.py`. | Gerçek araçtan yakalanmış Ford Euro 4 TDCi DPF DID formülleri (`19 02 FF` DTC okuma notu dahil). |
| 3 | **`FORD_LAB`** | GitHub: `https://github.com/khalifarajhi/FORD_LAB` (`98c57ae0...`) | `MIT` | `ford_modules.json`: **15 Ford modülü** (`PCM`..`ACM`) + `bus` (`hsCan500k`/`msCan125k`) + `asBuiltBlocks` + `11` `LivePid` + UDS/ISO-TP + fail-closed `SecurityAccessRegistry` (`0x27` sınırı). | Ford HS-CAN vs MS-CAN modül profil şeması ve güvenlik sınır modeli. |
| 4 | **`forscan_tools`** | GitHub: `https://github.com/johnsirmon/forscan_tools` (`29fcacef...`) | `MIT` | `.abt` (eski vs `v2.3.23+` yeni As-Built dosya formatı) ayrıştırıcı + `community_intelligence_2026-02-21.md` (FORScan forum kuralları, `U2100/U2101` uyarısı, write-once bit riskleri). | Güvenli `.abt` yedekleme/doğrulama ve As-Built risk sınıflandırması. |
| 5 | **`ford-f150-ipc-securityaccess`** | GitHub: `https://github.com/Ol-Swamp-Donkey/ford-f150-ipc-securityaccess` (`212a6502...`) | `unlicensed-public-github` | Ford IPC (`720`) UDS `0x27` L1/L3 güvenlik erişimi, LFSR anahtar üretimi ve EEPROM/JTAG RE dokümantasyonu (`README.md`). | Ford `0x27` seviye ayrımı (L1 vs L3) ve seed-key referans notu. |
| 6 | **`vbf-parser-1.4.0`** | **PyPI:** `https://pypi.org/project/vbf-parser/1.4.0/` (`SHA256: 8e5369b6...`) | `MIT` | Ford/Volvo `.vbf` (Versatile Binary Format) başlık/blok ayrıştırıcı Python modülü + örnek `file.vbf`. | Ford `.vbf` flash/kalibrasyon konteyneri ayrıştırma desteği (salt-okunur metadata analizi). |

---

## 4. Marka × Model × Yıl × Kabiliyet × Kablo Matrisi (2000–2026)

> **Kabiliyet Kodları:**
> - **Okuma:** `0x19` / `0x18` / `0x13` DTC + `0x22` / `0x21` / OBD-II Mode `01/03/09`
> - **Hata Silme:** UDS `14 FF FF FF` veya KWP2000 `14 FF 00` / `14 00 00`
> - **Yazma / Servis:** `0x2E` As-Built/DID, `0x2F`/`0x30` Aktüatör, `0x31` RoutineControl, `0x27` SecurityAccess
> - **Güvenlik Durumu:** Tüm açık kaynak/topluluk kayıtları `vehicle_verified: false` taşır; `--mode real` varsayılanı salt-okunurdur.

### 4.1 Ford Türkiye Binek & Ticari (2002–2026) + `Vgate vLinker FS USB` Uyumu

**Açık Kaynak Ford `0x31`/`0x2E`/`0x2F` Servis Rutini Gerçeği:**
- **As-Built (`0x2E` / `0x22`):** `7xx-xx-xx` blokları açık kaynakta çok zengindir (`cyanlabs/asbuilt_blocks.json`: 8.214 blok; WP22+WP24 22 FORScan `.xlsx`: 4.000+ benzersiz `7xx-xx-xx` adresi; `opendbc` `0x22 DE00..DE14` blok okuma). Yazma öncesi `0x27` gerekir; bazı sabitler tek yazımlıktır ve modül değişimi/yazma sonrası `U2100/U2101` başlangıç yapılandırma hatası temizlemek için modül başlatma (`Initialize`) gerekir.
- **`0x31` / `0x2F` Servis Rutinleri (DPF statik regen, BMS reset, EPB bakım modu, Yağ sıfırlama, Enjektör IQA):**
  - Çok kanallı taramada (GitHub, GitLab, SourceForge, PyPI, crates.io, FORScan forumları) **ücretsiz/açık kaynak ham Ford `0x31 RID` / IQA `0x2E DID` kataloğu yayınlanmamıştır** (`FORD_LAB` dahil tüm açık projeler jenerik UDS motoru sağlar; `erdesigns-delphi-obd` içindeki `0x0301..` kodları sentetik yer tutucudur ve WP28'de karantinaya alınmıştır).
  - **Sadece BMS & DPF izleme/okuma:** BMS akü tipi/kapasite yapılandırması `BCM 726-04-01` As-Built bloğundadır (`vehicle_verified: false`), ancak **BMS Sıfırlama / DPF Statik Rejenerasyon / EPB Bakım Modu / Enjektör IQA Kodlama (`0x31` / `0x2E`)** ham hex RID'leri kapalı Ford IDS/FDRS/FORScan veritabanlarındadır.
  - **Doğrulanmış Yeni Okuma Verisi (`mondeo-mk4-tdci-obd`):** Euro IV `QXBA` 2.0 TDCi için `7E0` `22FD89`, `22FD8A`, `22FD88`, `22FD87`, `2209E2` + `19 02 FF` DTC okuma doğrulanmıştır (Euro 5 `DW10C` ve Euro 6 EcoBlue `SID212` DID'leri farklıdır).

| Model (TR) | Nesil / Kod | Yıl Aralığı | Fiziksel Katman & Bus | `vLinker FS USB` Uyumu | Okuma (`DTC`/`DID`) | Hata Silme (`0x14`) | Yazma / Servis (`0x2E`/`0x31`/`0x27`) | Sınırlar & Notlar |
|---|---|---|---|---|---|---|---|---|
| **Transit** | V184 | 2000–2006 | J1850 PWM (41.6k) + bazı ISO9141/KWP | **Tam** (J1850 PWM + K-Line) | Kısmi (J1850/OBD; tam Ford SCP) | J1850/SCP | **Açık hex yok** (PATS/PCM kapalı) | Klasik SCP/PWM dönemi; UDS yoktur. |
| **Transit** | V347 / V348 | 2006–2013 | HS-CAN (500k, 6/14) + MS-CAN (125k, 3/11) | **Tam** (`STP33` / `STP53` + FEPS) | **Evet** (`7E0`/`726`/`720` + OBDb/Mondeo DID) | **Evet** (`0x14 FF FF FF`) | As-Built `726`/`720` açık; IQA/DPF/pump learn `0x31` kapalı | `vLinker FS` için ideal dönem; DPF/enjektör kodlama FORScan/IDS ister. |
| **Transit** | V363 | 2014–2019 | HS-CAN + MS-CAN (CGEA 1.2/1.3) | **Tam** | **Evet** (`WiCAN-Ford-Transit` 30 DID + CyanLabs) | **Evet** | As-Built açık (`BCM`/`IPC`); `0x31` DPF/AdBlue kapalı | 2.0 EcoBlue `SID212` yazma rutinleri kapalıdır. |
| **Transit** | V363 Makyaj | 2020–2023 | HS-CAN + MS-CAN + GWM (`716`) | **Tam** (GWM arka ağına kadar) | **Evet** (`2021-Ford-Transit` WiCAN + CyanLabs) | **Evet** | As-Built açık (bazı bloklar GWM korumalı); `0x31` kapalı | `2021+` modellerde GWM (`716/71E`) araya girer. |
| **Transit** | V363 Güncel | 2024–2026 | HS-CAN + **FD-CAN** + GWM/SGW | **Kısmi (Sadece HS/MS-CAN)** — CAN-FD YOK | Kısmi (HS-CAN modüller) | Kısmi (SGW korumalı modüllerde `0x33` riski) | **Sınırlı/Kapalı** (CAN-FD + yeni SGW) | Tam tarama için CAN-FD destekli VCI/J2534 gerekir. |
| **Transit Custom** | Mk1 (V362) | 2012–2023 | HS-CAN + MS-CAN | **Tam** | **Evet** | **Evet** | As-Built `726`/`720`/`7D0` açık; `0x31` DPF/AdBlue kapalı | Türkiye'de en yaygın ticari; `vLinker FS` tam uyumlu. |
| **Transit Custom** | Mk2 (**V710**) | 2023/2024–2026 | **FD-CAN (CAN-FD)** + HS-CAN + GWM/SGW | **Kısmi** (CAN-FD alt modülleri göremez) | Kısmi (GWM köprüsü + OBD-II) | Kısmi (SGW kısıtı) | **Kapalı / CAN-FD + FDRS SGW** | FORScan 2024 V710'u ekledi; ancak `vLinker FS` CAN-FD desteklemez. |
| **Transit / Tourneo Courier** | **B460** | 2014–2023 | HS-CAN + MS-CAN (Fiesta/B2E mimarisi) | **Tam** | **Evet** (`7E0`/`760`/`726`/`720`/`7D0`) | **Evet** | As-Built açık; RCM/ABS kalibrasyon `0x31` kapalı | Türkiye üretim `B460`: `vLinker FS USB` %100 uyumlu. |
| **Transit / Tourneo Courier** | **V769** | 2023/2024–2026 | **FD-CAN (CAN-FD)** + HS-CAN + GWM/SGW | **Kısmi** (CAN-FD modülleri eksik kalır) | Kısmi | Kısmi (SGW) | **Kapalı / CAN-FD + SGW** | FORScan 2024+ Courier destekler; tam erişim CAN-FD arayüz ister. |
| **Transit / Tourneo Connect** | V227 | 2002–2013 | J1850 PWM (2002–09) / HS+MS-CAN (2009–13) | **Tam** | **Evet** (2009+ tam CAN) | **Evet** | Sınırlı | 2002–2008 Focus Mk1/PWM tabanlıdır. |
| **Transit / Tourneo Connect** | V408 | 2013–2022 | HS-CAN + MS-CAN (Focus Mk3 C346) | **Tam** | **Evet** (`Focus`/`C-Max` PID/As-Built) | **Evet** | As-Built açık (`726`/`720`/`7D0`); `0x31` kapalı | `vLinker FS USB` ile tam uyumlu. |
| **Transit / Tourneo Connect** | Mk3 (**VW Caddy 5**) | 2022–2026 | **VAG MQB** (HS-CAN 500k + DoIP + **VAG SFD**) | **Kısmi** (Sadece 500k CAN; MS-CAN yok) | **VAG ODX** gerekli (`01/03/09/17/19`) | VAG UDS (`SFD` kilidi hariç) | **VAG SFD token + ODX** (FORScan çalışmaz!) | **Kritik Tuzak:** Ford değil VAG Caddy 5 olarak taranmalıdır. |
| **Focus** | Mk2 / Mk2.5 | 2004–2011 | HS-CAN (500k) + MS-CAN (125k) | **Tam** | **Evet** (`ELMConfig`/`OBDb`) | **Evet** | As-Built/ELMConfig açık (`HEC`/`GEM`); DPF `0x31` kapalı | İlk tam HS+MS-CAN yaygın platform; `vLinker FS` mükemmel. |
| **Focus** | Mk3 / Mk3.5 | 2011–2018 | HS-CAN + MS-CAN (C1CMA) | **Tam** | **Evet** (`openRS` + `OBDb` + `CyanLabs`) | **Evet** | As-Built açık (`726`/`720`/`7D0`); `0x31` EPB/DPF kapalı | `2015+` SYNC2/3 dahil `vLinker FS` tam uyumlu. |
| **Focus** | Mk4 / Mk4.5 | 2018–2025 | HS-CAN + MS-CAN + GWM (Mk4.5 SYNC4 kısmi FD-CAN) | **Tam** (2018–22); **Kısmi** (2023+ FD-CAN modüller) | **Evet** (`opendbc` + `OBDb` + `CyanLabs`) | **Evet** (2023+ SGW uyarısı) | As-Built SYNC3/4 açık; `0x31` kapalı | `opendbc` `FORD_FOCUS_MK4` `canfd=False` (2018–22). |
| **Fiesta** | Mk5 / Mk6 | 2002–2008 | J1850 PWM / erken HS-CAN (makyaj) | **Tam** | Kısmi (OBD + temel modüller) | Evet | Sınırlı | 2005 öncesi PWM; 2006+ CAN geçişi. |
| **Fiesta** | Mk7 / Mk8 | 2008–2023 | HS-CAN + MS-CAN | **Tam** | **Evet** (`fiesta-mk5-ms-can` + `OBDb` + `.xlsx`) | **Evet** | As-Built açık (`726`/`720`/`7D0`); `0x31` kapalı | Mk8 (2017–23) dahil `vLinker FS` tam uyumlu. |
| **Kuga** | Mk1 / Mk2 / Mk3 | 2008–2023 | HS-CAN + MS-CAN | **Tam** | **Evet** (`opendbc` `FORD_ESCAPE_MK4` + `OBDb`) | **Evet** | As-Built açık; `0x31` kapalı | `2020–23` Kuga Mk3 `canfd=False`. |
| **Kuga** | Mk3.5 (Makyaj) | 2024–2026 | **FD-CAN (CAN-FD)** + HS-CAN + GWM/SGW | **Kısmi** (CAN-FD yok) | Kısmi (`7E0` / OBD-II) | Kısmi (SGW) | **Kapalı / CAN-FD** | `opendbc` `FORD_ESCAPE_MK4_5` (`Kuga Hybrid/PHEV 2024` `canfd=True`). |
| **Puma** | Mk2 | 2020–2023 | HS-CAN + MS-CAN | **Tam** | **Evet** (`OBDb/Ford-Puma`) | **Evet** | As-Built açık (`726`/`720`/`7D0`) | Fiesta Mk8 mimarisi. |
| **Puma** | Mk2 Makyaj | 2024–2026 | **FD-CAN (CAN-FD)** + SYNC4 + GWM/SGW | **Kısmi** (CAN-FD yok) | Kısmi | Kısmi (SGW) | **Kapalı / CAN-FD** | FORScan 2024 Puma güncellemesi CAN-FD/SYNC4 gerektirir. |
| **Ranger** | T6 (P375) | 2012–2022 | HS-CAN + MS-CAN | **Tam** | **Evet** (`OBDb` + `kotchasaan` + `.xlsx`) | **Evet** | As-Built açık; `0x31` DPF/AdBlue kapalı | 2.2/3.2/2.0 EcoBlue `vLinker FS` tam uyumlu. |
| **Ranger** | **P703 (T6.2)** | 2023–2026 | **FD-CAN (CAN-FD)** + GWM/SGW | **Kısmi** (CAN-FD modüller eksik) | Kısmi | Kısmi (SGW) | **Kapalı / CAN-FD + SGW** | `opendbc` `FORD_RANGER_MK2` `canfd=True` + WP22 `ranger_6g_2024` `.xlsx`. |

---

### 4.2 Toyota / Lexus (2002–2026)

**Açık Kaynak KWP `0x21` / UDS `0x22` / `0x14` / `0x30` Hibrit Fan & Fren Hava Alma Gerçekleri:**
1. **Protokol & ECU Adresleme (`opendbc`, `caruspex`, `gon7187-techstream`, `parhipov`):**
   - **2002–2005 (E120 ilk yıl / XP10 / T220 / XA20):** K-Line ISO 9141-2 / ISO 14230-4 (KWP2000), `0x13`/`0x18` DTC okuma lehçeleri mevcut (`parhipov_cars_toyota.json` bazı eski Toyota/Daihatsu ECU'larının `$19` ve `$18`'i `NRC 11` ile reddedip `$13` istediğini kanıtlıyor!).
   - **2005–2026 (E150/E170/E210, Auris, Yaris XP90+, C-HR, RAV4, Hilux AN10+):** Klasik 11-bit **500 kbps CAN** (`canfd=False` — `opendbc` 2025/2026 modellerinde bile Toyota CAN-FD geçişi görülmemektedir!). Standart fiziksel adresler `RX = TX + 0x08` (`7E0/7E8` veya TNGA `700/708` ECM, `7E1/7E9` veya `701/709` TCM, `7E2/7EA` veya TNGA `7D2/7DA` Hybrid, `7E3/7EB` veya TNGA `747/74F` HV Battery, `7B0/7B8` ABS/VSC/ECB, `780/788` SRS, `7A1/7A9` EPS, `7C0/7C8` Cluster).
   - **Gateway Alt-ECU'lar (`0x750` ISO-TP Extended Addressing):** `0x750` TX / `0x758` RX + 1. payload byte'ı alt adres (`0x0F` Radar, `0x2A` TPMS, `0x2C` EPB, `0x40` Main Body/BCM, `0x5F` CGW, `0x6D` Kamera, `0xC7` DCM).
   - **Hibrit Hata Alt-Kodları (`INF`):** `BETSY/docs/PROTOCOL.md` (`MIT`, diskte mevcut) `7E2`/`7E3` üzerinden `0x21` ve freeze-frame sayfalarından Toyota Techstream seviyesi **INF detay alt kodlarını** açıklar.
2. **Hibrit Batarya Fan Testi (`0x30`) & Fren Hava Alma (`7B0`):**
   - **Prius / Auris / Corolla Hybrid HV Batarya Fan Testi (KWP/Toyota `0x30`):** Rus/topluluk kaynaklarında (`prius74.ru`, `forumsdrom.ru`) doğrulanan komut **`7E3` (`7EB`)** adresine **`30 81 00 01` .. `30 81 00 06`** (Hız 1–6 zorlama; durdurmak için otomatik moda dönüş veya oturum kesme; canlı doğrulama için periyodik gönderim gerekir, **`vehicle_verified: false`**).
   - **Fren Hava Alma / ECB Lineer Valf Öğrenme (`7B0` ABS/VSC) & Bakım Modu:** `gon7187-techstream/docs/utility-ex-ty-chassis.md` (`ABS31`, `ABS32`, `ABS41`, `ABS47`, `ABS48`, `EPB04/05`) ve `utility-ex-ty-body.md` (`RID 160c`, `1504`, `5000`, `1105`, `110e`) Techstream'in çalışma sırasını ve session/destek bit doğrulama mantığını belgeler, ancak `Toyota.ddb` binary'si şifreli/ticari olduğu için **tüm araçlara genel geçer açık kaynak ham `7B0` fren hava alma hex tablosu yoktur** (yalnızca sınırlı rutin ID'leri `techstream` belgelerinde görülmüştür).
   - **D-4D Dizel (`1ND-TV`, `1AD-FTV`, `2AD-FTV`, `1GD-FTV`):** `7E0` üzerinde Mode `21` (eski Euro 4/5) ve Mode `22` (`22114D` DPF soot, `221149`/`22125B` ash/oil dilution — topluluk/Drive2 `vehicle_verified: false`); zorunlu DPF rejenerasyon / enjektör pilot öğrenme Techstream/DDB gerektirir.

| Model (TR) | Nesil / Motor | Yıl | Protokol & Kablo | Okuma (`DTC`/`DID`) | Hata Silme (`0x14`) | Aktüatör / Servis (`0x30`/`0x31`) | Notlar |
|---|---|---|---|---|---|---|---|
| **Corolla** | E120 (Benzin / 1.4 D-4D `1ND-TV`) | 2002–2007 | ISO 9141-2 / KWP2000 (K-Line) — `vLinker FS` uyumlu | Kısmi (`$13`/`$18` KWP DTC + OBD-II; `21xx` kısıtlı) | KWP `14 FF 00` / OBD `04` | Kapalı (Techstream `.ddb`) | K-Line döneminde `$19` başarısız olabilir (`$13` fallback şart). |
| **Corolla / Auris** | E150 / E180 (Benzin / D-4D / 1.8 Hybrid) | 2007–2018 | 11-bit CAN 500k (`7E0`, `7E2`, `7E3`, `7B0`, `750+ext`) — `vLinker FS` uyumlu | **Evet** (`OBDb` + `wican` E170 + `prius-gen2` `21C3/CE/CF`) | **Evet** (`14 FF FF FF` / `14 FF 00`) | **Hibrit Fan Testi (`7E3` `30 81 00 01..06`, unverified)**; D-4D DPF/fren hava alma kapalı | Auris Hybrid `7E2/7E3` Prius XW30 ile büyük ölçüde ortaktır. |
| **Corolla** | E170 (1.6 / 1.4 D-4D) | 2013–2019 | 11-bit CAN 500k — `vLinker FS` uyumlu | **Evet** (`wican` `Corolla 2014-2019` profili diskte) | **Evet** | D-4D DPF/enjektör rutinleri kapalı | `22114D` D-4D soot topluluk referansı (`vehicle_verified: false`). |
| **Corolla / Corolla Cross** | **E210 / TNGA** (1.5 / 1.8 Hybrid) | 2019–2026 | 11-bit CAN 500k (`700/708`, `7D2/7DA`, `747/74F`, `750+ext`) — `vLinker FS` uyumlu | **Evet** (`opendbc` + `OBDb` + `toyota-tss2-radar-can`) | **Evet** | Bakım modu/fren hava alma/ADAS kalibrasyon kapalı (`Techstream` + olası 2023+ SGW/SecOC) | `opendbc` `TOYOTA_COROLLA_TSS2` `canfd=False` (2026 Tayvan dahil). |
| **Yaris / Yaris Cross** | XP10 → XP90 → XP130 → XP210 | 2002–2026 | XP10 K-Line; XP90+ 11-bit CAN 500k — `vLinker FS` uyumlu | **Evet** (`yaris-xp90-repair`, `OBDb`, `opendbc`) | **Evet** | XP210 Hybrid `7D2/747`; servis rutinleri kapalı | `XP210` TNGA-B mimarisi (`canfd=False`). |
| **C-HR / RAV4** | AX10/AX20 (2016–2026), XA30/XA40/XA50 | 2006–2026 | 11-bit CAN 500k — `vLinker FS` uyumlu | **Evet** (`xa50` 336 KB signals.csv + `OBDb` + `wican`) | **Evet** | Hibrit bakım/fren hava alma kapalı (`Techstream`) | `XA50` RAV4 `opendbc` `2023-25` dahil `canfd=False`. |
| **Hilux** | AN10 (2004–15), AN120 (2015–26) | 2004–2026 | AN10 K-Line/erken CAN; AN120 11-bit CAN 500k — `vLinker FS` uyumlu | **Evet** (`wican` `Hilux` + `OBDb` + `22114D` `1GD-FTV`) | **Evet** | DPF statik regen / enjektör kodlama kapalı | `1GD-FTV` DPF PID'leri topluluk kaynaklı (`vehicle_verified: false`). |
| **Proace / Proace City** | EMP2 / CMP (**PSA Ortaklığı**) | 2013–2026 | **PSA CAN 500k** (`752:652`, `764:664`, `7E0` vs PSA) — `vLinker FS` uyumlu (2020+ SGW hariç) | **PSA-RE kullanılmalı** (`data/stellantis/psa-re-parsed/`) | **PSA UDS `0x14`** | **PSA `routines.json` (1.472) + `ioctls.json` (2.888)** + PSA `0x27` | **Toyota modülüyle taranmaz!** Peugeot Expert/Partner eşdeğeri seçilmelidir. |

---

### 4.3 Hyundai / Kia (2004–2026), Honda (2004–2026) & Nissan (2004–2026)

| Marka & Model (TR) | Yıl / Kesim Aralığı | Protokol, Adresleme & SGW | Kablo (`vLinker FS USB` vs Ek Donanım) | Okuma & Silme | Yazma / Rutin Durumu |
|---|---|---|---|---|---|
| **Hyundai / Kia (Eski)** (`Getz`, `Accent Era/Blue`, `i20 PB`, `i30 FD`, `Rio JB`, `Ceed ED`, `Tucson JM`) | **2004–2011** | K-Line ISO 14230-4 (KWP2000) + erken 11-bit CAN (`7E0/7E8`) | `vLinker FS USB` **Tam** | **Evet** (`gds4all` `2.981` XML: `14 FF 00` / `14 40 00` KWP) | **Zengin Açık Veri:** `gds4all` içinde **24.779** `<actuationtestnode>` + **7.923** `<addfunction>` (henüz hex ayrıştırıcı yazılacak) |
| **Hyundai / Kia (Klasik CAN)** (`i20 GB`, `i30 GD/PD`, `Elantra MD/AD`, `Tucson TL`, `Sportage SL/QL`, `Kona OS`, `Ioniq AE`, `Niro DE`) | **2012–2020** | 11-bit CAN 500k (`7E0..7E4` + `7C4` kamera, `7D0` radar, `7D1` ABS, `7D4` EPS, `7B3` HVAC), **SGW yok** | `vLinker FS USB` **Tam** | **Evet** (`OBDb` + `dpfsentinel` CRDi `2101/2103/211B` + `jejusoul` EV PID'leri) | Aktüatör/kodlama kısmi (resmi `ACU`/`CLU` variant kodlama GDS-Smart sunucu tabanlı) |
| **Hyundai / Kia (SGW & İlk CAN-FD)** (`i20 BC3`, `Bayon BC3`, `Elantra CN7`, `Tucson NX4`, `Sportage NQ5`, `Sorento MQ4`, `Ioniq 5/6`, `EV6`) | **2021–2023** | **ICU/CGW Güvenlik Kapısı (SGW)** + **CAN-FD (500k/2M)** (`opendbc`: `Sportage 2023+`, `Sorento 2021+`, `Ioniq 5/6`, `EV6`, `Niro 2023+` `canfd=True`; `Elantra CN7`, `Kona OS` `canfd=False`) | **SGW okuma kısıtlı; CAN-FD araçlarda `vLinker FS` YETERSİZ** (CAN-FD destekli VCI gerekir) | **Okuma Evet** (`0x22` okuma SGW arkasında genelde açık: `NX4` `22ED03/22ED1D`, `CN7` 93 PID, `Ioniq5/EV6` `jejusoul`/`telltale`); **Silme (`0x14`) SGW `NRC 0x33` ile bloklanabilir!** | **Yazma/Rutin Kapalı** (OEM sunucu tabanlı SGW sertifikası olmadan `0x31`/`0x2E`/`0x2F` reddedilir) |
| **Hyundai / Kia (ccNC)** (`Kona SX2`, `Tucson NX4 FL`, `Santa Fe MX5`, `EV9`, `EV3`, `i20/i30 2024+`) | **2024–2026** | **ccNC + CAN-FD (pin 6/14 veya pin 12/13 alt ağ) + Ethernet/DoIP + SGW** | **CAN-FD / DoIP VCI şart** (`vLinker FS` uyumsuz) | Sadece jenerik OBD + bazı izinli `0x22` EV PID'leri | **Kapalı** (GDS-Smart / VCI-2/3 + OEM online auth) |
| **Honda** (`Civic FD/FB/FC/FK`, `Jazz GD/GE/GK`, `CR-V II–V`, `HR-V II`, `Accord VII–X`) | **2004–2022** | 2004–06 K-Line/erken CAN; **2007–2022 tam 29-bit ISO 15765-4** (`18DA<TA>F1` / `18DAF1<TA>`, broadcast `18DB33F1`, 500k CAN; nadir 2007–17 `7E0/7E8` 11-bit) | `vLinker FS USB` **Tam** (29-bit UDS destekli) | **Evet** (`caruspex/honda.csv` 22 adet 29-bit modül + `OBDb` + `opendbc`) | `0x14` silme çalışır; aktif rutinler/HDS kalibrasyonları kapalı (`Honda` `.hds` özel) |
| **Honda** (`Civic FL1/FL5 11G`, `HR-V III`, `ZR-V`, `CR-V VI 6G`, `Accord XI 11G`) | **2022–2026** | 29-bit `18DAxxF1` + **BOSCH_CANFD** (`CR-V 6G 2023+`, `Accord 11G 2023+`, `Pilot 4G` `canfd=True`; `Civic 2022-26`, `HR-V 2023+` `canfd=False`) + **SGW** | `Civic FL` / `HR-V`: `vLinker FS` okur; `CR-V 6G`/`Accord 11G`: **CAN-FD VCI gerekir** | **Okuma Evet** (`fl5-can-signals` 111 sinyal + `OBDb`); **Silme/Yazma SGW** | Aktif test/kodlama SGW & OEM sertifikası ister |
| **Nissan** (`Micra K12`, `Note E11`, `Qashqai J10`, `X-Trail T30/T31`, `Navara D40`) | **2004–2013** | Consult-2 K-Line (2004–07) + Consult-3 11-bit CAN (`7E0/7E8`, `+0x20` RX offset: `740/760`, `742/762`, `743/763`, `744/764`) | `vLinker FS USB` **Tam** | **Evet** (`nisprog` + `ddt4all` + `caruspex/nissan.csv`) | `ddt4all` XML komutları kısmen uyumlu; Consult kalibrasyonları sınırlı |
| **Nissan** (`Qashqai J11`, `Juke F15`, `X-Trail T32`, `Micra K13/K14`, `Leaf ZE0/ZE1`, `Navara D23`) | **2013–2020** | 11-bit CAN (`+0x20` RX offset) + `ddt4all` (Renault/Nissan CMF-C/D paylaşımlı ECU'lar), **SGW yok** (2019/2020 öncesi) | `vLinker FS USB` **Tam** | **Evet** (`ddt4all` + `Leaf` `79B/7BB`, `797/79A` + `WiCAN` + `OBDb`) | `ddt4all` üzerinden birçok adaptasyon/yazma verisi diskte mevcut (`vehicle_verified: false`) |
| **Nissan** (`Qashqai J12`, `Juke F16`, `X-Trail T33`, `Ariya FE0`, `Townstar`) | **2020/2021–2026** | **Alliance SGW (`16+32` pin gateway)** + `29-bit` (`18DAD0F1` gateway, `Ariya` `18DADBF1` HV batarya) | `vLinker FS USB` + **`16+32` SGW Bypass Kablosu** (fiziksel bypass ile) | Bypass olmadan sadece okuma/OBD; **16+32 bypass ile tam okuma + `0x14` silme** | Bypass ile `ddt4all`/UDS rutinleri erişilebilir (Townstar = Kangoo III; Ariya `WiCAN` profili diskte) |

---

### 4.4 Türkiye Yeni Nesil Markalar (Togg, Chery / Omoda / Jaecoo, MG / SAIC, BYD)

| Marka & Model (TR) | Yıl | Mimari, Protokol & Gateway Gerçeği | Kablo Uyumu | Okuma / Silme / Yazma Açık Kaynak Durumu |
|---|---|---|---|---|
| **Togg T10X** (ve **T10F**) | **2023–2026** | **Tamamen Kapalı OEM / RMI:** `togg.com.tr/en/technical-portal` ücretli portal (**30 EUR/saat, 60 EUR/gün, 180 EUR/hafta, 480 EUR/ay, 3600 EUR/yıl**; login-gated) üzerinden atölye/şema/TSB verir. | Bilinen açık kablo/pinout yok (muhtemel CAN-FD + DoIP + SGW) | **Okuma/Silme/Yazma: 0 açık veri** (sadece genel OBD/J1979 varsa yanıtlar; hiçbir açık DBC, UDS DID veya DTC sözlüğü yok). |
| **Chery** (`Tiggo 7 Pro`, `Tiggo 8 Pro`, `Omoda 5`, `Jaecoo 7`) | **2023–2026** | 11-bit UDS/CAN (`7E0/7E8`, `7E1/7E9`, `7E5/7ED` EV BMS, `+0x08` ve `+0x10` RX offsetleri: `706/716`, `728/738`); **2025+ modellerde SGW / CAN-FD sıkılaşması**. | 2023–24 ICE/DCT: `vLinker FS` 500k CAN okuyabilir; 2025+ CAN-FD/SGW sınırına takılır. | **Okuma:** WP25 `dash_t7` (87 `0x22` DID, 7 ECU), `jaecoo-j5-wican` (40 DID), `Jaecoo-J7` DBC. **DTC Sözlüğü & `0x31` Yazma:** 0 açık `P1/B1/C1/U1` tablosu (kapalı). |
| **MG / SAIC** (`MG4 EV`, `MG ZS EV`, `MG HS`, `MG5`) | **2019–2026** | 11-bit UDS/CAN (`caruspex/mg.csv` **21 ECU**: `710/718` Gateway, `7E5/7ED` BMS, `7E3/7EB` VCU, `720/728` ABS, `740/748` BCM) + `MG4` / yeni SAIC platformlarında CAN-FD / SGW. | 2019–23 klasik CAN: `vLinker FS` okur; CAN-FD alt ağlarda CAN-FD VCI gerekir. | **Okuma:** `MG4-EV-OBD-PID` (**387** PID, `MG4-Mods` dalı), `telltale`, `SAIC_SK83` DBC. **DTC & Yazma:** 0 açık SAIC OEM DTC/rutin tablosu (SAIC RMI paywall). |
| **BYD** (`Atto 3`, `Dolphin`, `Seal`, `Seal U`) | **2022–2026** | `7E0/7E8`, `7E7/7EF` BMS, `7E2/7EA` VCU, `781/789` hücre + **e-Platform 3.0 CAN-FD / DoIP + SGW**; **2024+ OTA firmware güncellemeleri** üçüncü parti OBD `0x22` BMS akışlarını ve aktif komutları kısıtlayabilmektedir. | Klasik CAN modüllerde `vLinker FS` okur; yeni CAN-FD/DoIP modüllerde CAN-FD/DoIP VCI gerekir. | **Okuma:** `OBDb/BYD-Atto-3`, `byd-mypilot-dbcs` (6 DBC), `byd-obdgauge-pids` (`220008/0009/1FFC`). **Silme/Yazma:** SGW + kapalı VDS2100. |

---

## 5. Çok Dilli & Çok Kanallı Dead-End Ledger (2026-12-27)

| Hedef / OEM | Kaynak / URL / Sorgu | Kanal | Durum / Sebep | Tarih |
|---|---|---|---|---|
| **Togg T10X / T10F** | `https://www.togg.com.tr/en/technical-portal` (`rmi@togg.com.tr`) | Resmi OEM RMI Portalı | **Ücretli & Login-Gated:** 30 EUR/saat .. 3600 EUR/yıl kurumsal RMI erişimi; halka açık ücretsiz DBC/DID/DTC yok (aşılmadı). | 2026-12-27 |
| **Togg (`teknik-portal`)** | `https://www.togg.com.tr/teknik-portal` & `https://technical.togg.com.tr/` | Resmi Web | **404 / DNS Yok:** Türkçe URL 404 dönüyor, alt alan adı çözümlenmiyor. | 2026-12-27 |
| **Ford `0x31`/`0x2E` Servis RID Kataloğu** (DPF regen, BMS reset, EPB, IQA) | GitHub (`ford 31 01`), GitLab (`ford uds`), PyPI (`forscan-tools`, `pyforscan`, `vbf-parser`), crates.io (`automotive_diag`), SourceForge (`ecus/wiki/canbus`) | Çok Kanallı | **Açık toplu hex RID/IQA kataloğu yok:** `forscan-tools`/`pyforscan` PyPI'da `404`; `johnsirmon/forscan_tools` yalnızca `.abt` ayrıştırır; `FORD_LAB` & `erdesigns` jenerik/sentetiktir. Gerçek `0x31` RID'leri kapalı FORScan/FDRS içindedir. | 2026-12-27 |
| **vLinker FS USB `CAN-FD` Desteği** | `https://www.scantool.net/stn2120/`, `forscan.org/changes_history.html`, `vgatemall.com/downloadcenter/` | Resmi Donanım Spec | **DONANIM SINIRI DOĞRULANDI:** `STN2120` çipi yalnızca klasik CAN (500k HS + 125k MS), SW-CAN, J1850 ve K-Line destekler; **CAN-FD yoktur** (yapay zeka arama özetlerindeki "STN destekler" genellemesi yanlıştır). | 2026-12-27 |
| **Codeberg API (10 sorgu)** | `https://codeberg.org/api/v1/repos/search?q=...` | Codeberg | **HTTP 429 Too Many Requests:** Anonim API hız sınırı nedeniyle sonuç alınamadı. | 2026-12-27 |
| **GitLab API (10 sorgu)** | `https://gitlab.com/api/v4/projects?search=...` (`forscan`, `ford uds`, `toyota obd`, `toyota prius`, `hyundai can`, `nissan consult`, `chery`, `byd can`, `mg4`, `togg`) | GitLab | **0 yapılandırılmış OEM teşhis veri seti:** `spezifisch/magiscan` (USB sürücü C++), `dragonro/mg4control` (Android Automotive UI), `mychalwhorn1234-bit/Free` (üçüncü parti binary mirror — reddedildi). | 2026-12-27 |
| **PyPI (`forscan-tools`, `pyforscan`, `toyota-obd`, `hybrid-assistant`, `elm327`)** | `https://pypi.org/pypi/<pkg>/json` | PyPI | **HTTP 404 Not Found:** Paketler mevcut değil (`uds` ve `pyobd` ilgisiz paketlerdir; yalnızca `vbf-parser` 1.4.0 gerçek Ford/Volvo `.vbf` ayrıştırıcısıdır). | 2026-12-27 |
| **Toyota Fren Hava Alma (`7B0`) Toplu Açık Hex** | `gon7187-techstream`, `priuschat`, `ih8mud`, GitHub/GitLab | RE / Forum | `gon7187-techstream` çalışma akışını ve birkaç RID'i (`160c`, `1504`, `5000`, `1105`, `110e`) belgeler; ancak tam `7B0` solenoid/linear-valve dizileri şifreli `Toyota.ddb` içindedir. | 2026-12-27 |

---

## 6. Sonraki Uygulama / Planlama Adımları İçin Öneriler (Kod Değişikliği Yapılmadan)

1. **`elm327.rs:1356` Düzeltmesi (Gelecek Rust Görevi İçin Not):** `stn_adapter_supports_can_fd("STN2120 v5.1.0", "vLinker FS")` test beklentisi donanım gerçeğiyle çelişmektedir (`STN2120` CAN-FD desteklemez). `vLinker FS USB` HS-CAN + MS-CAN + FEPS için birincil kablo olarak kalmalı, `CAN-FD` bayrağı yalnızca `STN223x/225x`-FD? (hayır, gerçek CAN-FD yalnızca `SLCAN-FD` / `SocketCAN` / `J2534-FD` / `OBDLink` yeni nesil FD donanımlarında) doğrulanmalıdır.
2. **Platform Yönlendirme Kuralları (`auto_detect.rs` / `brands.rs`):**
   - `Toyota Proace` / `Proace City` VIN/seçiminde kullanıcıyı **Stellantis EMP2/CMP** (`data/stellantis/psa-re-parsed/`) hattına yönlendir.
   - `Ford Transit/Tourneo Connect (2022+)` seçiminde kullanıcıyı **VAG MQB (Caddy 5)** profiline yönlendir.
   - `Nissan (2020/2021+ J12/F16/T33)` için `16+32` SGW bypass kablosu uyarısını `adapter_doctor.rs` içine ekle.
3. **WP29 Staged İçe Aktarım:** `data/staged/wp29_asian_ford_years/{mondeo-mk4-tdci-obd,FORD_LAB,opendbc_ecu_year_map.json}` verilerini Python stdlib ingestor ile `openlaunch_unified.sqlite` (`dids_pids`, `ecus`) içine alıp `tools/data_inventory.py --strict` ve `tools/sync_data.py --strict` kapılarından geçirmek.
