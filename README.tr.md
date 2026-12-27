# OpenLaunch-TR (Türkçe)

**Çok markalı araçlar için açık kaynak, std-öncelikli Rust teşhis motoru + `1.65 GiB` çevrimdışı SQLite bilgi bankası — simülatör öncelikli, gerçek araçta güvenlik kilitli (Launch X-431 / Autel / VCDS / MultiECUScan iş akışlarına yönelik).**

> **Dürüst Durum (`main` @ `a44fe14`, WP27 sonrası):** OpenLaunch-TR şu an **simülatör, loopback ve protokol düzeyinde kanıtlanmış bir motordur**; henüz gerçek araçta ticari cihazların yerini almaz. **Veritabanındaki `1.310.839` satırın tamamında `vehicle_verified = 0` (gerçek araçta doğrulanmış satır: `0`).** Bitmiş **4 `WP28` dalı** GitHub'a pushlandı (henüz `main`'e birleştirilmedi); **`WP29`** yerel formül/topoloji/`"not wired"` denetimi tamamlandı ve sırada bekliyor.

**Türkçe** · [English (README.md)](README.md) · [Uzun Vadeli Plan & Eksikler](docs/LONG_TERM_ROADMAP_AND_USER_HELP.md) · [WP29 Tam Ingest Planı](docs/WP29_FULL_INGEST_AND_README_PLAN.md) · [WP28 Planı](docs/WP28_EXECUTION_PLAN.md) · [Yaşayan Plan](PLAN.md) · [Detaylı Referans](docs/README_DETAILED.md)

---

## 1. Anlık Gerçek Durum (Sahte "%100" Yok — Doğrulanmış Sayılar)

| Alan | Durum | Gerçek Kanıt (`main` WP27 sonrası) |
|---|---|---|
| **Çekirdek Protokoller & Taşımalar** | ✅ Sim/loopback kanıtlı | UDS (ISO 14229), OBD-II J1979 (`01/02/03/04/06/07/09/0A`), ISO-TP (Klasik + CAN-FD), KWP2000 (`0x81/0xC1`), KWP1281 (sim/PTY), VW TP 2.0 salt-okunur (`--tp20`), DoIP (UDP keşif + TCP + OEM LA), BMW ENET HSFZ (`--enet`, TCP `6801` / UDP `6811`), Lawicel SLCAN (`11/29-bit`), J2534 v04.04 (mock C DLL) |
| **Güvenlik Kapıları** | ✅ Fail-closed | `--mode real` (`RealReadOnly`: `0x10 01/03` + okumalar; `0x10 02` programlama kalıcı bloklu) · `--allow-clear-dtc` (zorunlu SHA-256 ön-silme yedeği) · `--allow-write` (canlı VIN yedek + KOEO `>=11.8V / 0 RPM`) · otomatik `sessions/<tarih>_<vin>.jsonl/.candump` · token/Origin/loopback Web API · salt-okunur `POST /mcp` |
| **Atölye & DB CLI/Web (WP25–WP27)** | ✅ `main`'de | `scan --from-db`, `health --from-db`, `live-db`, `dtc-detail --from-db`, `fault-vs-live`, `flight-record`, `report-diff`, `auto-connect`, `verify-session --promote`, canlı SGW/SFD uyarısı, Topoloji Ağacı Web UI + 4–8 kanal grafik/CSV, `byo-import` |
| **WP28 (Aktif Yazma, KWP Fix, Seed-Key, ODX)** | 🟡 **4/4 dal pushlandı, `main`'e merge edilmedi** | `wp28-1-kwp-uds-preflight` (`78d3d64`) · `wp28-2-seedkey-sfd-fca` (`a674120`) · `wp28-3-db-actuation-bridge` (`2c64803`) · `wp28-4-byo-odx-fix` (`9a6275b`) |
| **WP29 (Lokal Formül/Topoloji/Karantina Kapanışı)** | 🟡 **Denetlendi (6/6 rapor), henüz uygulanmadı** | `OBDb` (`160K+`), `psa-re` (`19K`), `cbf_parsed` (`17K`), `hondascan` (`3.6K`), `subaru-dit` (`564`) düşen formülleri · `ecu_topology` `401 → 3.000+` · `ddt4all` dedup `0x14/0x2E/0x2F/0x31/autoidents` · ~600 `"not wired"` dosya · `web_url_ledger` (`1.323` URL / `599` repo) |
| **Çevrimdışı Testler & Kapılar** | ✅ Yeşil | `cargo test --workspace --offline --locked`: **`1.102 passed, 0 failed, 1 ignored`** (`core` 933 + `cli` 125 + entegrasyon 44) · `clippy -D warnings` temiz · `test_unified_sqlite.py`: **`810/810 PASS`** · `run_cross_tests.py`: **`139/139 PASS, 0 SKIP`** |
| **Gerçek Araç Donanım Doğrulaması** | 🔴 **%0** | **`0 / 1.310.839` satır** `vehicle_verified = 1`. `data/verified_overlay.sqlite` henüz yok. |

### `data/openlaunch_unified.sqlite` Kesin Tablo Sayıları (`1.646,8 MiB`)

| Tablo / Defter | Satır | `vehicle_verified = 1` | Dürüst Not |
|---|---:|---:|---|
| **`dtcs`** | **333.112** | **0** | `description_tr`: `109.067` (**%32,7**); `title_tr`: `34.365` (**%10,3**). Dahili `dtc.rs`: `9.536` EN/TR çifti. |
| **`dids_pids`** | **572.082** | **0** | **Bilinen WP29 açığı:** `OBDb` / `psa-re` / `cbf_parsed` / `hondascan` formülleri `NULL` kalmış; `2.888` PSA-RE IOCTL `routines` yerine burada. |
| **`routines`** | **85.718** | **0** | `46.995` BMW SGBD job adı, `32.702` Hyundai/Kia GDS4ALL metadatası, `1.472` PSA-RE gerçek rutin, `3.978` doğrulanmamış (**`erdesigns` `0x0301..0x0305` sentetik yer tutucular içerir — WP28/WP29'da karantinada**). Diskteki `ddt4all` (`1,22M`) & `cbf_parsed` (`3.682`) komutları WP29'da bağlanacak. |
| **`proxi_coding`** | **89.633** | **0** | Mercedes `23.873`, VAG `25.875`, BMW `20.383`, Ford `6.406`, PSA/Opel/Fiat `7.236` (`33` PROXI baytı; `+23` WP28 adayı -> `56`). |
| **`ecus`** | **63.851** | **0** | ECU metadatası ve parça referansları. |
| **`ecu_topology`** | **401** | **0** | 17 markada gerçek TX/RX çiftleri (**WP29 ile `3.000+` olacak**). |
| **`can_messages`** | **55.885** | **0** | Salt-okunur DBC / CAN çerçeve tanımları. |
| **`manuals`** | **60.697** | **0** | SSP manifestleri, onarım notları, kamu TR kılavuzları. |
| **`seedkey_refs`** | **5.869** | **0** | Mercedes `3.040`, Generic `2.677`, PSA `139`, Ford `7`, Toyota `5`, Chrysler `1`. |
| **`translations`** | **42.678** | **0** | `41.248` Türkçe (`tr`) kayıt. |
| **`wmi`** | **913** | **0** | Üretici WMI kodları. |
| **`sources`** | **11.407** | **0** | Dosya bazlı kaynak/provenance defteri. |
| **`bmw.sqlite` (salt-okunur ATTACH)** | **112.306** *(indeksli)* | **0** | `653 MiB` yan DB (`6,15M` FTS-dışı satır). |
| **`dataset_ledger`** | **284 / 284** | — | `IN_SQLITE: 219` · `ATTACHED_SQLITE: 1` · `EXTERNAL_TOOL: 39` · `NO_USABLE_DATA: 25` · **`UNLINKED_DATA: 0`**. |
| **`file_ledger`** | **34.019** | — | `INGESTED: 13.683` · `DUPLICATE_OF: 14.986` · `NON_DATA_CODE: 3.390` · `RAW_TRACE: 413` · `QUARANTINED: 1.547` *(~600 `"not wired"` dosya WP29'da kapanacak)*. |

---

## 2. Hızlı Başlangıç (Simülatör / Çevrimdışı — Donanım Gerekmez)

```sh
cargo build --workspace --release --offline --locked
./target/release/openlaunch-cli brands
./target/release/openlaunch-cli auto-connect                  # vLinker FS USB / OBDLink EX öncelikli
./target/release/openlaunch-cli scan vag --from-db            # salt-okunur DB topoloji taraması (sim)
./target/release/openlaunch-cli health renault --from-db      # JSON + yazdırılabilir HTML rapor
./target/release/openlaunch-cli live-db fiat dpf              # SQLite'tan gerçek OEM DID arama/okuma
./target/release/openlaunch-cli search P0100 --brand bmw --kind dtc --limit 5
./target/release/openlaunch-cli data-status                   # defter & güncellik kontrolü
./target/release/openlaunch-cli doctor fiat                   # SGW/SFD + renkli kablo rehberi
./target/release/openlaunch-cli web 127.0.0.1:8080            # Web GUI (http://127.0.0.1:8080/)
```

---

## 3. Geriye Ne Kaldı? (Dürüst Yazılım & Donanım Listesi)

### Yazılım Eksikleri (`wp28-*` & `WP29`'da Hazır)
1. **`wp28-1..4` dallarını `main`'e birleştirme:**
   - `KwpClient::clear_dtcs()` düzeltmesi (4B `[0x14, 0xFF, 0xFF, 0xFF]` yerine ISO 14230-3 2B `[0x14, 0xFF, 0x00]`).
   - `functions.rs` / `actuation.rs` simülatör sabitlerinden çıkarılıp SQLite `routines`'e bağlanacak (`routines-db`, `clear-dtc --group`, `PreflightProfile` `KOEO`/`>=12.5V`/`KOER`, RAII `IoControlGuard`).
   - FCA `MM10JA` + Ford `sid206`/`F111` `0x27` seed-key + meşru VAG SFD `0x29 0x08` / kullanıcı token akışı.
   - `tools/byo_import.py` 16-bit `CODED-CONST` kesme hatası fix + `.odx-d` + `mcd-extract` ASAM MCD-JSON köprüsü.
2. **`WP29` tam veri kapanışı (`docs/WP29_FULL_INGEST_AND_README_PLAN.md`):**
   - Düşen formüllerin kurtarılması (`OBDb` 160K+, `psa-re` 19K, `cbf_parsed` 17K, `hondascan` 3.6K, `subaru-dit` 564).
   - `ecu_topology` `401 → 3.000+` gerçek TX/RX çifti.
   - `ddt4all` dedup (`0x14`/`0x2E`/`0x2F`/`0x31`/`autoidents`).
   - `sync_data.py --strict` içinde `"not wired"` / `"deferred"` `QUARANTINED` gerekçesinin yasaklanması (~600 gerçek dosya).
   - `web_url_ledger` (`1.323` tekil taranmış URL / `599` repo) — hiçbir ajan aynı URL'ye tekrar bakmasın.
   - `elm327.rs::stn_adapter_supports_can_fd` yanlış pozitif düzeltmesi (`Vgate vLinker FS USB` klasik CAN 2.0B'dir, **CAN-FD değildir**).
   - Sentetik placeholder karantinası (`erdesigns` `0x0301..0x0305`, `openRS_` `CAN_0XTBD_*`, `beemuu`, `zoeweb` `DUMMY`, `mazda3` `DUMMY`).

### Donanım Yetenek Matrisi (Satın Alınan Kit vs. Ek Kablolar)

| Donanım | Fiziksel Olarak Açtığı (`✅`) | Açamadığı (`❌`) |
|---|---|---|
| **Vgate vLinker FS USB** *(satın alındı)* | HS-CAN `6/14` (11/29-bit tam ISO-TP tampon) · Ford MS-CAN `3/11` (oto `STP53`) · K-Line Pim `7` (`ATSP3/4/5`) · J1850 PWM/VPW · FEPS `18V` Pim `13` | **CAN-FD YOK** (2023+ Ford V710/V769/P703, HKMC ccNC, Honda 2023+, Duster III) · **GM SW-CAN Pim `1` YOK** (2004–2019 Opel gövde/IPC) · **DoIP / BMW ENET YOK** · **VAG KWP1281 YOK** · **SGW bypass YOK** |
| **MultiECUScan 6'lı Renkli Adaptör Seti (`A1–A6`)** *(satın alındı)* | `A1` Yeşil (K-Line ABS/EPS) · `A2` Kırmızı (K-Line Airbag) · **`A3` Sarı (FCA B-CAN 50k BCM/IPC/PROXI)** · `A4` Mor (tente) · **`A5` Mavi (Egea/Tipo/Ducato MCA/Giulia CAN-C2/ADAS)** · **`A6` Gri (Ducato MCA/500X/Renegade şasi/EPS/ABS)** | **2018+ FCA `12+8` SGW'yi AÇMAZ** · **PSA/Opel'de kullanılmaz** (Doblo K9 / Combo E dahil) |
| **Delphi DS150E** *(mevcut)* | Windows'ta bağımsız referans/kıyaslama cihazı | **OpenLaunch TR sürücüsü YOK** (özel STM32 Autocom protokolü) |
| **İhtiyaç Halinde Ek Kablolar** | `FCA 12+8` SGW · `Renault 16+32` SGW · `FTDI FT232RL KKL 409.1` (`<2004` VAG KWP1281) · `BMW ENET` (`--enet`) · `GM SW-CAN` (`vLinker MC+`/`MS` veya `OP-COM`) · `CAN-FD` VCI | — |

### Kapalı OEM / Kriptografik Sınırlar (Bypass Yok — Yalnız Meşru Erişim)
Tüm teknik adları ve senin sağlayabileceğin BYO/token detayları: **[docs/LONG_TERM_ROADMAP_AND_USER_HELP.md](docs/LONG_TERM_ROADMAP_AND_USER_HELP.md)**
- **VAG SFD1 (2020–2023) & SFD2 (2024+ UNECE R155/R156):** `0x19` okuma ve `0x14` silme açık (kaput açıkken); `0x2E`/`0x31` için VW imzalı PKI token (`0x29`) şart.
- **FCA `12+8` SGW (2018+) & Renault/Nissan `16+32` SGW (2019/2020+):** Silme/yazma için fiziksel bypass kablo veya OEM yetki gerekir.
- **BMW NCD 2.0 (2021+), Mercedes EZS167/ZenZefi (2018+), HKMC ICU/CGW SGW (2021+):** Sunucu imzalı yazmalar.
- **Kapalı OEM Veritabanları (BYO hazır):** VAG ODIS `.odx-d`/`.pdx`, Toyota Techstream `*.ddb`, BMW ISTA `.prg` BEST2, Mercedes `.cbf`/`.smr-d`, Fiat `MJD 6F3/8F3/9DF` & `EDC17C69` `0x31` hex, Ford `0x31` RID, Opel `$AE`/`$3B`, **Togg T10X/T10F** (`0` OEM DTC/DID/topoloji — yalnız ücretli RMI).

---

## 4. Yıllara Göre × 12 Ana Marka Grubu Dürüst Kabiliyet Matrisi

> `✅` = Protokol sim/çapraz-test kanıtlı (`vehicle_verified: false`) · `🟡` = Veri lokalde hazır / araçta doğrulanmadı veya `WP28`/`WP29` bekliyor · `🔴` = Fiziksel SGW / SFD / eksik kablo / kapalı OEM sınırı

| Marka Grubu | `<2004` (K-Line / Eski) | `2004–2017` (CAN / UDS) | `2018–2023` (SGW / SFD1) | `2024–2026` (SFD2 / CAN-FD / DoIP) |
|---|---|---|---|---|
| **Renault / Dacia** | 🟡 KWP okuma · 🔴 2B `0x14` (`wp28-1`) | ✅/🟡 UDS oku/sil + `137K` DID + `1,22M` `ddt4all` (`WP29`) | 🟡 Okuma açık · 🔴 **`16+32` SGW** | 🔴 SGW + CAN-FD (`vLinker FS` yok) |
| **Fiat / Alfa / Jeep / Tofaş** | 🟡 KWP + `A1/A2` · 🔴 OBD'siz Tofaş | ✅/🟡 29-bit UDS + `A3/A5/A6` · 🟡 `33→56` PROXI (`WP29`) · 🔴 `MJD`/`EDC17` `0x31` kapalı | 🟡 Okuma açık · 🔴 **`12+8` SGW** | 🟡 **Doblo K9 = PSA EMP2** (`A3` yok!) · 🔴 Tonale/600 SGW + CAN-FD |
| **VAG (VW/Audi/Škoda/SEAT)** | 🟡 KWP1281 (`FT232RL KKL` şart, `vLinker FS` olmaz) | ✅/🟡 TP2.0 okuma (`--slcan`/`--can`) + UDS `92` topo · 🔴 ODX kapalı (BYO) | ✅/🟡 **`0x19`/`0x22` açık (kaput açık)** · 🟡 `0x14` · 🔴 **SFD1** | 🟡 Okuma açık (kaput açık) · 🔴 **SFD2** + CAN-FD/DoIP |
| **Ford** | 🟡 J1850/ISO9141 + OBD `04` | ✅/🟡 **HS+MS-CAN (`vLinker FS` tam uyumlu!)** + `2.979` As-Built · 🔴 `0x31` kapalı | 🟡 Klasik CAN oku/sil · **Connect `2022+` = VW MQB + SFD** · 🔴 HMAC `0x27` | 🔴 **CAN-FD + GWM** (`V710`/`V769`/`P703` — `vLinker FS` yok) |
| **PSA & Opel** | 🟡 K-Line Pim 7 (`wp28-1` 2B `0x14`) | **GM-Opel:** yalnız HS-CAN (🔴 `vLinker FS`'te SW-CAN Pim 1 yok) · **PSA:** ✅/🟡 `486` ECU + `139` anahtar + `2.888` IOCTL | ✅/🟡 **Corsa F/Astra L/Mokka B/Combo E = PSA EMP2** · **Movano C = Fiat Ducato X290 (`12+8`)** | 🔴 STLA Medium CAN-FD + bulut |
| **Hyundai / Kia** | 🟡 KWP + `SIMK43` | ✅/🟡 `i20`/HKMC CAN + `32,7K` `gds4all` rutini | 🟡 Klasik CAN + EV BMS · 🔴 `2021+` ICU SGW / CAN-FD | 🔴 **ccNC CAN-FD + DoIP + SGW** |
| **Toyota / Lexus** | 🟡 ISO9141 (`%90,8` TR DTC) · 🔴 M-OBD | ✅/🟡 `0x750` ext-addr + Hibrit PID · **Proace = PSA EMP2** · 🔴 `.ddb` kapalı | ✅/🟡 TNGA Hibrit/EV · 🔴 GTS+ kapalı | 🟡 Klasik CAN · 🔴 CAN-FD / SecOC / GTS+ |
| **Mercedes / Smart** | 🟡 Yalnız Pim 7 · 🔴 38-pin / çoklu K | ✅/🟡 `21` `.cbf` (`3.682` komut -> `WP29`) + `IC204` `0x27` | 🟡 Okuma + DoIP (`--doip`) · 🔴 EZS167/ZenZefi | 🔴 DoIP v3 TLS + ZenZefi |
| **BMW / MINI** | 🟡 Pim 7 OBD · 🔴 DS2 / Pim 7+8 | ✅/🟡 E-ser D-CAN + **F-ser `--enet`** + `653 MiB` `bmw.sqlite` | ✅/🟡 **ENET/DoIP** oku/sil · 🔴 Secure Coding 2.0 (~`2022+`) | 🟡 DoIP/ENET okuma · 🔴 **NCD 2.0** |
| **Honda** | 🟡 ISO9141 · 🔴 3-pin | ✅/🟡 29-bit `18DAxxF1` + `37K` DTC · 🔴 HDS kapalı | ✅/🟡 29-bit e:HEV · 🔴 i-HDS kapalı | 🔴 `2023+` BOSCH CAN-FD + SGW |
| **Nissan** | 🟡 EOBD · 🔴 14-pin DDL1 | ✅/🟡 `20/22` `ddt4all` projesi + Leaf | 🟡 Okuma · **`2020+`/Townstar = `16+32` SGW** | 🔴 SGW + CAN-FD |
| **Chery / MG / BYD / Togg** | — | — | 🟡 Chery (`229` DID) / MG (`21` topo, `2.3K` DID) / BYD (`1.58K` DID) · 🔴 `P1` DTC ve yazmalar kapalı | 🔴 **Togg T10X/T10F: `0` DTC/DID/ECU** (yalnız ücretli RMI) · CAN-FD/SGW |

> Tüm 12 marka × 4 yıl diliminin ayrıntılı SQLite sayıları ve notları: **[docs/WP28_README_TRUTH_MATRIX.md](docs/WP28_README_TRUTH_MATRIX.md)**

---

## 5. Dokümantasyon Haritası

- **[README.md](README.md)** — İngilizce sürüm
- **[docs/LONG_TERM_ROADMAP_AND_USER_HELP.md](docs/LONG_TERM_ROADMAP_AND_USER_HELP.md)** — Aşamalı yol haritası, dürüstlük özeti ve senin meşru yoldan sağlayabileceğin token/BYO eksikler
- **[docs/WP29_FULL_INGEST_AND_README_PLAN.md](docs/WP29_FULL_INGEST_AND_README_PLAN.md)** — Sıradaki uygulama planı (formül kurtarma, `ecu_topology` `401→3.000+`, `"not wired"` yasağı, `web_url_ledger`)
- **[docs/WP28_EXECUTION_PLAN.md](docs/WP28_EXECUTION_PLAN.md)** — Aktif yazma/servis/rutin/preflight/ODX mimarisi (`wp28-1..4`)
- **[docs/WP28_README_TRUTH_MATRIX.md](docs/WP28_README_TRUTH_MATRIX.md)** — Detaylı EN + TR marka×yıl matrisi
- **[docs/WP29_AUDIT_LOCAL_EURO_OEM.md](docs/WP29_AUDIT_LOCAL_EURO_OEM.md)** & **[docs/WP29_AUDIT_LOCAL_ASIAN_GLOBAL.md](docs/WP29_AUDIT_LOCAL_ASIAN_GLOBAL.md)** — Sıfır-varsayım 7 boyutlu lokal veri denetimleri
- **[docs/WP29_HUNT_EURO_LCV_YEARS.md](docs/WP29_HUNT_EURO_LCV_YEARS.md)** & **[docs/WP29_HUNT_ASIAN_FORD_YEARS.md](docs/WP29_HUNT_ASIAN_FORD_YEARS.md)** — Çok kanallı yıl-yıl Avrupa/Ticari/Ford/Asya/EV araştırmaları
- **[PLAN.md](PLAN.md)** — Yaşayan mühendislik defteri · **[VEHICLE_COVERAGE.md](VEHICLE_COVERAGE.md)** — Araç takip listesi · **[docs/README_DETAILED.md](docs/README_DETAILED.md)** — Eski tam CLI referansı

## 6. Lisans & Veri Politikası

OpenLaunch-TR **kişisel, ticari olmayan** bir projedir ve **GPL-3.0** ([LICENSE](LICENSE)) lisanslıdır. Üçüncü taraf veriler yalnızca gitignore'lu `data/` altında tutulur (`git ls-files data/` = `0`), `source`/`license`/`confidence` ve `vehicle_verified: false` metadata'sı korunur.
