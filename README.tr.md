# OpenLaunch-TR (Türkçe)

**Çok markalı araçlar için açık kaynak, Rust teşhis motoru + `2273.8 MiB` çevrimdışı SQLite bilgi bankası — simülatör öncelikli, gerçek araçta güvenlik kilitli (Launch X-431 / Autel / VCDS / MultiECUScan iş akışlarına yönelik).**

> **Dürüst Durum (2026-12-28, WP29 sonrası):** OpenLaunch-TR şu an **simülatör, loopback ve protokol düzeyinde kanıtlanmış bir motordur**; henüz gerçek araçta ticari cihazların yerini almaz. **Veritabanındaki `1,837,721` satırın tamamında `vehicle_verified = 0` (gerçek araçta doğrulanmış satır: `0`); `data/verified_overlay.sqlite` yoktur.** Dört `WP28` dalı (`wp28-1..4`) `main`'e merge edildi; `WP29` yerel formül/topoloji/URL-defteri kapanışı çalıştırıldı ve deterministik kapılarla doğrulandı. `vLinker FS USB` CAN-FD yanlış-pozitifi düzeltildi (`false`; yalnız `vLinker FD` / açık CAN-FD adaptörleri `true`).

**Türkçe** · [English (README.md)](README.md) · [Uzun Vadeli Plan & Eksikler](docs/LONG_TERM_ROADMAP_AND_USER_HELP.md) · [WP29 Tam Ingest Planı](docs/WP29_FULL_INGEST_AND_README_PLAN.md) · [WP28 Planı](docs/WP28_EXECUTION_PLAN.md) · [Yaşayan Plan](PLAN.md) · [Detaylı Referans](docs/README_DETAILED.md)

---

## 1. Anlık Gerçek Durum (Sahte "%100" Yok — Doğrulanmış Sayılar)

| Alan | Durum | Gerçek Kanıt (`main` WP29 sonrası) |
|---|---|---|
| **Çekirdek Protokoller & Taşımalar** | ✅ Sim/loopback kanıtlı | UDS ISO 14229, OBD-II J1979 (`01/02/03/04/06/07/09/0A`), ISO-TP Klasik + CAN-FD, KWP2000 (`0x81/0xC1` + ISO 14230-3 2-byte `0x14`), KWP1281, VW TP 2.0 salt-okunur, DoIP, BMW ENET HSFZ, Lawicel SLCAN, J2534 v04.04 mock |
| **Güvenlik Kapıları** | ✅ Fail-closed | `--mode real` (`RealReadOnly`: okuma + `0x10 01/03`; `0x10 02` kalıcı bloklu) · `--allow-clear-dtc` (SHA-256 ön-silme yedeği) · `--allow-write` (canlı VIN yedeği + `PreflightProfile` `KoeoStandard >=11.8V` / `KoeoHighVoltage >=12.5V` / `KoerStationary RPM>400, coolant>=70°C` + RAII `IoControlGuard` otomatik `0x2F 0x00`) · token/Origin/loopback Web API · salt-okunur `POST /mcp` |
| **WP28 (Merge edildi)** | ✅ 4/4 `main`'de | KWP 2-byte `0x14` + `clear-dtc --group`; UDS `NRC 0x78` + keepalive; `PreflightProfile`; `IoControlGuard`; FCA `MM10JA` `0x27` vektörü `0x90987E36→0x4CA446E7`; Ford seed-key + meşru VAG SFD `0x29 0x08`/çevrimdışı kullanıcı token; SQLite `routines`/`proxi` köprüsü (`routines-db`, `synthetic_placeholder` hariç); BYO çok-baytlı `CODED-CONST` düzeltmesi + `.odx-d` + `mcd-extract` |
| **WP29 (Uygulandı)** | ✅ Deterministik kapılar yeşil | OBDb formül **100.0%** (`260,639/260,639`); PSA-RE formül **99.0%**; Mercedes CBF formül **62.9%**; Honda hondascan denklem **29,440**; Subaru DIT PID **564**; `ecu_topology` **4,633** gerçek TX/RX çifti; `ddt4all` dedup **79,384** okuma / **49,225** rutin / **20,159** DTC / **5,674** zengin ECU; **0** `"not wired"/"deferred"` QUARANTINED; `web_url_ledger` **3,534** URL / **941** repo / **286** git klonu |
| **Çevrimdışı Testler & Kapılar** | ✅ Yeşil | `cargo test --workspace --offline --locked`, `clippy -D warnings`, `cargo build --release --offline --locked`, `test_unified_sqlite.py`, `verify_16gb_deterministic.py`, `sync_data.py --strict`, `url_ledger.py sync --strict`, `run_cross_tests.py` |
| **Gerçek Araç Donanım Doğrulaması** | 🔴 **%0** | **`0 / 1,837,721` satır** `vehicle_verified = 1`; gerçek araç oturumu promote edilmedi. |

### `data/openlaunch_unified.sqlite` Kesin Tablo Sayıları (`2273.8 MiB`, tümü `vehicle_verified = 0`)

| Tablo / Defter | Satır | Dürüst Not |
|---|---:|---|
| **`dtcs`** | **443,065** | Dahili EN/TR sözlük + OEM/topluluk DTC sözlükleri (ddt4all, Arduino PSA, BMW DS2, MQB J533, openRS vb.). |
| **`dids_pids`** | **791,507** | **708,654** satırda formül dolu; sinyal-başına OBDb, PSA-RE ölçek/birim, CBF sunumları, Subaru DIT, ddt4all okumaları. |
| **`routines`** | **169,985** | `49,225` ddt4all dedup rutin, `2,888` PSA-RE ioctl aktüatör, `3,709` Mercedes CBF aktif servis, `22,761` BMW UDS servis, GDS4ALL, WP28 yazma rutinleri; `89` sentetik yer tutucu `tier='synthetic_placeholder'`. |
| **`proxi_coding`** | **103,927** | Mercedes/VAG/BMW/Ford/PSA/FCA kodlama; `614` Messer zone; `23` WP28 PROXI satırı (33→56 bayt indeksi). |
| **`ecus`** | **83,314** | `5,674` tam ddt4all ECU (`autoidents` + tam TX/RX), `9,043` BMW `ecu_hwnr` parça no. |
| **`ecu_topology`** | **4,633** | OBDb, CSS UDS, Caruspex, WiCAN, PSA-RE, PyPSADiag, Messer, ddt4all CAN/K-Line, BMW routing, Ford FORScan, gds4all commset (`85`), Lada, Renault TX/RX çiftleri. |
| **`can_messages`** | **130,166** | DBC + CAN kareleri + Google Sheets tam satırları (GM GMLAN/Nissan/Ford Fiesta dedup) + `225` GMLAN debug ID. |
| **`manuals`** | **60,855** | SSP/kılavuzlar + Türkiye kamu kullanım kılavuzları + OCR şemaları + adaptör pinout/platform köprüsü. |
| **`seedkey_refs`** | **6,678** | UnlockECU + Mercedes CBF (`88`) + PSA-RE security access + Ford UDS Studio + VAG `.lbl` S satırları + ddt4all `0x27`. |
| **`translations`** | **42,678** | Türkçe Qt/Erdesigns çevirileri. |
| **`wmi`** | **913** | Üretici WMI kodları. |
| **`sources`** | **12,016** | Dosya bazlı provenance (`source`, `license`, `confidence`, `vehicle_verified=0`). |
| **11 çekirdek veri tablosu** | **1,837,721** | `dtcs + dids_pids + routines + proxi_coding + ecus + ecu_topology + can_messages + manuals + seedkey_refs + translations + wmi`. |
| **`dataset_ledger`** | **284** | ATTACHED_SQLITE: 1 · EXTERNAL_TOOL: 34 · IN_SQLITE: 225 · NO_USABLE_DATA: 24 · **UNLINKED_DATA: 0**. |
| **`file_ledger`** | **34,019** | INGESTED: 15,014 · DUPLICATE_OF: 14,979 · NON_DATA_CODE: 3,396 · RAW_TRACE: 446 · QUARANTINED: 184; yasaklı `not wired/deferred` QUARANTINED = **0**; `unaccounted_data_files=0`, `ingested_zero_rows=0`. Kalan QUARANTINED yalnız gerçekten boş/hollow/bozuk dosyalar (164 × OBDb signalset placeholder with 0 commands/signals (hollow model metadata only); 6 × empty zero-byte CSV file (no parseable data); 5 × empty/header-only CanZE CSV (0 DTC/field rows); 3 × placeholder JSON stub `{}` (no diagnostic content; data lives in sibling TXT/wiki files); 2 × registered source canze_spring_fields_csv produced 0 SQLite rows (empty/unsupported format)). |
| **`web_url_ledger`** | **3,534** | 941 repo slug · 286 `.git` klonu · durumlar CHECKED_NO_DATA: 2,974, DOWNLOADED_INGESTED: 387, DOWNLOADED_TOOL_OR_REF: 173; `docs/WEB_URL_LEDGER_SUMMARY.md` güncel. |

---

## 2. Hızlı Başlangıç (Simülatör / Çevrimdışı — Donanım Gerekmez)

```sh
cargo build --workspace --release --offline --locked
./target/release/openlaunch-cli brands
./target/release/openlaunch-cli auto-connect
./target/release/openlaunch-cli scan vag --from-db
./target/release/openlaunch-cli health renault --from-db
./target/release/openlaunch-cli live-db fiat dpf
./target/release/openlaunch-cli routines-db fiat --category oil
./target/release/openlaunch-cli clear-dtc --group all --dry-run
./target/release/openlaunch-cli data-status
./target/release/openlaunch-cli doctor fiat
./target/release/openlaunch-cli doctor opel
python3 tools/url_ledger.py check https://github.com/prototux/PSA-RE
python3 tools/verify_16gb_deterministic.py
```

---

## 3. Satın Alınan Donanım Yetenek & Limit Matrisi

| Donanım | Fiziksel Olarak Açtığı (`✅`) | Sert Limitler (`❌`) |
|---|---|---|
| **Vgate vLinker FS USB** *(STN2120 sınıfı)* | HS-CAN `6/14` (11/29-bit ISO-TP), Ford MS-CAN `3/11` (`STP53`), K-Line Pin `7`, J1850 PWM/VPW, FEPS `18V` Pin `13` | **CAN-FD YOK** (Klasik CAN 2.0B; `elm327.rs::stn_adapter_supports_can_fd` artık `false` — yalnız `vLinker FD` / açık CAN-FD adaptörleri `true`) · GM SW-CAN Pin `1` YOK · DoIP/ENET YOK · SGW bypass YOK · ham VAG KWP1281 YOK |
| **MultiECUScan 6-Parça Renkli Set (`A1–A6`)** | `A1` Yeşil K-Line ABS/EPS/Xenon · `A2` Kırmızı eski K-Line Airbag · `A3` Sarı FCA B-CAN 50k gövde/gösterge/PROXI · `A4` Mor Alfa 159/Brera/Delta TPMS & Thesis EPB · `A5` Mavi ikincil MS/BH-CAN (Giulia/Stelvio/500X/Renegade/Tipo-Egea/Ducato MCA) · `A6` Gri ikincil HS-CAN C2-CAN (Giulia/Stelvio/500X/Renegade/Ducato 290MCA ABS/Tonale) | 2018+ FCA `12+8` SGW'yi **bypass etmez** · PSA/Opel için değil (`Doblo K9`/`Combo E` dahil) · CAN-FD/SW-CAN/DoIP eklemez |
| **Delphi DS150E** *(referans karşılaştırıcı)* | Bağımsız Windows kıyaslama cihazı | OpenLaunch sürücüsü YOK (tescilli STM32 çerçeveleme); yerel `erdesigns` kataloğundaki sentetik ID'ler `tier='synthetic_placeholder'` |
| **Ek gerekli kablolar** | FCA `12+8` SGW; Renault/Dacia `16+32` SGW; FTDI `FT232RL` KKL 409.1 (`<2004` VAG KWP1281); BMW ENET (`--enet`); GM SW-CAN adaptörü; CAN-FD adaptörü (`vLinker FD`/CANable 2.0 FD) | — |

`doctor fiat` / `doctor opel` / `doctor ford` / `doctor toyota` / `doctor renault` WP29 pinout ve platform ikizlerini bağlar: **Doblo K9 = PSA EMP2**; **Movano C = Fiat Ducato X290 + FCA `12+8` SGW**; **Corsa F / Astra L / Mokka B / Combo E = PSA**; **Transit Connect 2022+ = VW MQB + SFD**; **Townstar = Renault `16+32` SGW**; **Proace = PSA**.

### Sert Tescilli / Kriptografik Limitler (Bypass Yok)
- FCA `12+8` SGW (2018+), Renault/Dacia `16+32` SGW (2019/2020+), VAG SFD1/SFD2 (VW HSM PKI — yalnız kullanıcının meşru token'ı), BMW NCD 2.0 (2022+), Mercedes EZS167/ZenZefi, HKMC ICU/CGW SGW, kapalı OEM veritabanları (Fiat MJD/EDC17, Ford `0x31`, Toyota `.ddb`, BMW `.prg`, Togg sıfır OEM verisi).
- Tüm yazılım kanıtları `vehicle_verified: false`; gerçek ECU/bench doğrulaması hâlâ gereklidir.

---

## 4. 12 Marka × 4 Dönem Dürüst Kabiliyet Matrisi

> Rozetler: `✅` protokol/sim/çapraz-test kanıtlı (`vehicle_verified: false`) · `🟡` yerel veri hazır/gerçek araçta doğrulanmadı · `🔴` fiziksel SGW/SFD2/kapalı OEM/eksik taşıma.
> Marka grubu SQLite sayıları `(dtcs / dids_pids / routines / proxi_coding / ecu_topology)`.

| Marka Grubu | `<2004` (K-Line / Legacy) | `2004–2017` (CAN / UDS) | `2018–2023` (SGW / SFD1) | `2024–2026` (SFD2 / CAN-FD / DoIP) |
|---|---|---|---|---|
| **Renault / Dacia** `(23,825 / 180,052 / 36,340 / 1,246 / 316)` | 🟡 KWP okuma · ✅ 2B `0x14` silme düzeltildi (WP28) + KOEO preflight | ✅/🟡 UDS oku/sil + ddt4all okuma/rutin indeksli | 🟡 Okuma açık · 🔴 silme/yazma için **`16+32` SGW** | 🔴 SGW + CAN-FD (`vLinker FS` uyumsuz) |
| **Fiat / Alfa / Jeep / Tofaş** `(1,591 / 12,725 / 609 / 196 / 153)` | 🟡 KWP + `A1/A2` · 🔴 pre-OBD Tofaş | ✅/🟡 29-bit UDS + `A3/A5/A6` + 56 PROXI indeksi · 🔴 MJD/EDC17 `0x31` kapalı | 🟡 Okuma açık · 🔴 silme/PROXI için **`12+8` SGW** | 🟡 **Doblo K9 = PSA EMP2** (`A3` yok) · 🔴 Tonale/600 SGW + CAN-FD |
| **VAG (VW/Audi/Škoda/SEAT)** `(15,569 / 98,898 / 294 / 22,081 / 293)` | 🟡 KWP1281 (`FT232RL KKL` şart, `vLinker FS` olmaz) | ✅/🟡 TP2.0 okuma + UDS topoloji + 485 Simos18 parametresi | ✅/🟡 `0x19`/`0x22` açık (kaput açık) · 🟡 `0x14` · 🔴 `0x2E`/`0x31` için **SFD1** | 🟡 Okuma açık · 🔴 **SFD2** + CAN-FD/DoIP |
| **Ford** `(8,886 / 16,715 / 298 / 9,073 / 354)` | 🟡 J1850/ISO9141 + OBD `04` | ✅/🟡 HS+MS-CAN (`vLinker FS`) + As-Built `[67]xx` genişledi + 6xx blokları | 🟡 Klasik CAN oku/sil · **Transit Connect 2022+ = VW MQB + SFD** · 🔴 HMAC `0x27` | 🔴 CAN-FD + GWM (`vLinker FS` uyumsuz) |
| **PSA & Opel** `(71,152 / 35,313 / 3,791 / 3,770 / 546)` | 🟡 K-Line Pin 7 + WP28 2B `0x14` | **GM-Opel:** sadece HS-CAN (🔴 SW-CAN Pin 1 yok) · **PSA:** ✅/🟡 486 ECU + 2,888 ioctl rutini + formül/birim geri geldi | ✅/🟡 **Corsa F/Astra L/Mokka B/Combo E = PSA EMP2** · **Movano C = Fiat Ducato X290 (`12+8`)** | 🔴 STLA Medium CAN-FD + bulut kimlik doğrulama |
| **Hyundai / Kia** `(9,291 / 95,002 / 32,702 / 0 / 245)` | 🟡 KWP + SIMK43 | ✅/🟡 HKMC CAN + gds4all `18,494` canlı düğüm / rutin | 🟡 Klasik CAN oku + EV BMS · 🔴 2021+ ICU SGW / CAN-FD | 🔴 ccNC CAN-FD + DoIP + SGW |
| **Toyota / Lexus** `(11,535 / 50,331 / 254 / 31 / 159)` | 🟡 ISO9141 · 🔴 M-OBD | ✅/🟡 genişletilmiş adresleme + hibrit PID · **Proace = PSA EMP2** · 🔴 `.ddb` kapalı | ✅/🟡 TNGA hibrit/EV · 🔴 GTS+ kapalı | 🟡 Klasik CAN · 🔴 CAN-FD / SecOC / GTS+ |
| **Mercedes / Smart** `(13,336 / 40,387 / 7,396 / 23,833 / 139)` | 🟡 Sadece Pin 7 · 🔴 38-pin/çoklu-K | ✅/🟡 21 CBF (formül **62.9%**, `3,709` rutin, `88` anahtar) + IC204 | 🟡 Okuma + DoIP · 🔴 EZS167/ZenZefi | 🔴 DoIP v3 TLS + ZenZefi |
| **BMW / MINI** `(100,337 / 47,409 / 70,123 / 20,379 / 1,072)` | 🟡 Pin 7 OBD · 🔴 DS2 / Pin 7+8 | ✅/🟡 E-ser D-CAN + **F-ser `--enet`** + bmw.sqlite (`22,761` UDS rutin, `9,043` HWNR) | ✅/🟡 ENET/DoIP oku/sil · 🔴 Secure Coding 2.0 (2022+) | 🟡 DoIP/ENET okuma · 🔴 NCD 2.0 |
| **Honda** `(37,153 / 38,934 / 203 / 28 / 103)` | 🟡 ISO9141 · 🔴 3-pin | ✅/🟡 29-bit `18DAxxF1` + `29,440` dönüşüm denklemi · 🔴 HDS kapalı | ✅/🟡 29-bit e:HEV · 🔴 i-HDS kapalı | 🔴 2023+ BOSCH CAN-FD + SGW |
| **Nissan** `(9,826 / 32,345 / 11,570 / 4,433 / 197)` | 🟡 EOBD · 🔴 14-pin DDL1 | ✅/🟡 ddt4all okumaları + Leaf | 🟡 Okuma · **2020+/Townstar = `16+32` SGW** | 🔴 SGW + CAN-FD |
| **Chery / MG / BYD / Togg** `(127 / 8,433 / 95 / 17 / 105)` | — | — | 🟡 Chery/MG/BYD yerel DID/DTC · 🔴 P1 DTC/yazma kapalı | 🔴 **Togg T10X/T10F: `0` OEM DTC/DID/ECU** (ücretli RMI) · CAN-FD/SGW |

---

## 5. Kalan Dürüst Eksikler & Doğrulama Kapıları

1. **Gerçek araç doğrulaması %0** (her yerde `vehicle_verified = 0`; promote edilmiş `verified_overlay.sqlite` yok).
2. **Fiziksel/kriptografik kapılar** yazılımla kaldırılamaz; `--mode real` (`RealReadOnly`), MCP salt-okunur ve kalıcı `0x10 0x02` bloğu bilinçli olarak değişmedi.
3. **Deterministik yerel kanıt kapıları** (her veri değişiminden sonra):
   ```sh
   python3 -B tools/sync_data.py --strict
   python3 tools/url_ledger.py sync --strict
   python3 -B tools/verify_16gb_deterministic.py
   python3 -B tools/test_unified_sqlite.py
   cargo test --workspace --offline --locked
   cargo clippy --workspace --all-targets --offline --locked -- -D warnings
   cargo build --workspace --release --offline --locked
   data/test_tools/.venv/bin/python tools/run_cross_tests.py
   ```
4. **Sahte "%100" yok**: tüm ithal satırlar `source`, `license`, `confidence`, `vehicle_verified: false` taşır; sentetik yer tutucular `tier='synthetic_placeholder'` ile etiketlidir ve canlı çalıştırmadan hariç tutulur.

## 6. Dokümantasyon Haritası & Lisans

- [README.md](README.md) — İngilizce eş · [docs/LONG_TERM_ROADMAP_AND_USER_HELP.md](docs/LONG_TERM_ROADMAP_AND_USER_HELP.md) · [PLAN.md](PLAN.md) · [docs/WP29_FULL_INGEST_AND_README_PLAN.md](docs/WP29_FULL_INGEST_AND_README_PLAN.md) · [docs/WP28_README_TRUTH_MATRIX.md](docs/WP28_README_TRUTH_MATRIX.md) · [docs/WEB_URL_LEDGER_SUMMARY.md](docs/WEB_URL_LEDGER_SUMMARY.md) · [docs/DATA_INVENTORY_REPORT.md](docs/DATA_INVENTORY_REPORT.md)
- Kişisel, ticari olmayan proje, **GPL-3.0**. Üçüncü taraf veriler yalnız gitignored `data/` altında (`git ls-files data/` == `0`); `Cargo.toml`/`Cargo.lock` sabit.
