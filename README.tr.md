# OpenLaunch-TR (Türkçe)

[![Lisans: GPL-3.0](https://img.shields.io/badge/lisans-GPL--3.0-blue.svg)](LICENSE)
![Rust](https://img.shields.io/badge/Rust-offline%20%2F%20locked-orange)
![Platformlar](https://img.shields.io/badge/platform-Linux%20%7C%20Windows-lightgrey)
![Araç doğrulaması](https://img.shields.io/badge/vehicle__verified-0%25-red)
![CI](https://github.com/mkemaldurmus/openlaunch-tr/actions/workflows/ci.yml/badge.svg)

**Çok markalı araçlar için açık kaynak, Rust teşhis motoru + çevrimdışı SQLite bilgi bankası — simülatör öncelikli, gerçek araçta güvenlik kilitli (Launch X-431 / Autel / VCDS / MultiECUScan iş akışlarına yönelik).**

> **Dürüst durum (2026-12-28):** OpenLaunch-TR şu an **simülatör, loopback ve protokol düzeyinde kanıtlanmış bir motordur**; henüz gerçek araçta ticari cihazların yerini almaz. **Veritabanındaki `1,837,721` satırın tamamında `vehicle_verified = 0` (gerçek araçta doğrulanmış satır: `0`); `data/verified_overlay.sqlite` yoktur.** WP28 dal merge'leri, WP29 yerel veri/formül/topoloji kapanışı ve WP30 SFD2/J2534-2 birleşimleri `main`'de; tüm güvenlik kapıları fail-closed kalır.

**Türkçe** · [English](README.md) · [Donanım & Kablolar](docs/HARDWARE_AND_CABLES.md) · [Doğrulama & CI](docs/VERIFICATION.md) · [Detaylı Referans](docs/README_DETAILED.md) · [Yol Haritası & Yardım](docs/LONG_TERM_ROADMAP_AND_USER_HELP.md) · [Yaşayan Plan](PLAN.md) · [Veri Envanteri](docs/DATA_INVENTORY_REPORT.md) · [URL Defteri](docs/WEB_URL_LEDGER_SUMMARY.md)

## İçindekiler

1. [OpenLaunch-TR nedir?](#1-openlaunch-tr-nedir)
2. [Mimariye bakış](#2-mimariye-bakış)
3. [Hızlı başlangıç](#3-hızlı-başlangıç)
4. [Güvenlik modeli](#4-güvenlik-modeli)
5. [Çevrimdışı veri & deterministik kanıt](#5-çevrimdışı-veri--deterministik-kanıt)
6. [Marka kapsama matrisi](#6-marka-kapsama-matrisi)
7. [Donanım & kablolar](#7-donanım--kablolar)
8. [Testler, CI & doğrulama](#8-testler-ci--doğrulama)
9. [Dokümantasyon & kaynak haritası](#9-dokümantasyon--kaynak-haritası)
10. [Lisans & dürüst sınırlar](#10-lisans--dürüst-sınırlar)

---

## 1. OpenLaunch-TR nedir?

OpenLaunch-TR, Rust ile yazılmış çok markalı bir teşhis motoru ve Python standart kütüphanesiyle çalışan yerel bir veri hattıdır:

- **Protokol motoru** ([`crates/openlaunch-core`](crates/openlaunch-core/src/)): UDS (ISO 14229), OBD-II (SAE J1979), KWP2000/KWP1281, VW TP 2.0, ISO-TP Classic + CAN-FD, DoIP, BMW ENET HSFZ, Lawicel SLCAN, ELM327/STN, Linux SocketCAN, J2534 v04.04.
- **CLI + Web GUI + salt-okunur MCP** ([`crates/openlaunch-cli/src/main.rs`](crates/openlaunch-cli/src/main.rs)): simülasyon, salt-okunur teşhis, kapılı silme/yazma/rutin, oturum loglama, DB-destekli tarama, BYO içe aktarma.
- **Çevrimdışı bilgi bankası**: `data/openlaunch_unified.sqlite` (2273.8 MiB, gitignored); yerel korpuslardan ve kendi BYO dosyalarından oluşur, her satır `source`/`license`/`confidence` ve `vehicle_verified: false` taşır.
- **Deterministik kanıt kapıları**: formül/topoloji/defter kontrolleri [`tools/verify_16gb_deterministic.py`](tools/verify_16gb_deterministic.py), [`tools/sync_data.py`](tools/sync_data.py) ve [`tools/url_ledger.py`](tools/url_ledger.py) içinde.

**Ne değildir:** Sihirli SGW/SFD2 bypass'ı, korsan OEM veritabanı veya gerçek araçta doğrulanmış ticari cihaz muadili değildir. Fiziksel gateway ve kriptografik kilitler [Donanım & Kablolar](docs/HARDWARE_AND_CABLES.md) belgesinde dürüstçe açıklanır.

## 2. Mimariye bakış

```mermaid
flowchart LR
    subgraph Entry["Giriş noktaları"]
        CLI["openlaunch-cli<br/>JSON komutlar + REPL"]
        WEB["Web GUI<br/>salt-okunur POST /mcp"]
    end
    subgraph Core["openlaunch-core"]
        SAFE["Güvenlik kapıları<br/>RealReadOnly · ClearDTC · RealWrite"]
        PROTO["Protokoller<br/>UDS · OBD-II · KWP · TP2.0<br/>ISO-TP · DoIP · HSFZ · SLCAN · J2534"]
        DB["Birleşik DB katmanı<br/>rusqlite / FTS5 · çözücüler"]
    end
    subgraph IO["Taşımalar & simülasyon"]
        ADAPT["ELM327/STN · SocketCAN · SLCAN PTY<br/>DoIP/ENET TCP · J2534"]
        SIM["Simülatörler · mock taşımalar<br/>ELM/SLCAN/DoIP loopback"]
    end
    SQL[("data/openlaunch_unified.sqlite<br/>yerel · gitignored")]
    CLI --> SAFE
    WEB --> SAFE
    SAFE --> PROTO
    PROTO --> ADAPT
    PROTO --> SIM
    PROTO --> DB
    DB --> SQL
```

Veri akışı (tamamı yerel; upstream korpuslar git'e girmez):

```mermaid
flowchart LR
    D["data/ yerel korpuslar<br/>+ BYO dosyaları"] --> I["tools/ingestors/*.py<br/>tools/import_psa_re.py<br/>tools/byo_import.py"]
    I --> S["tools/sync_data.py --strict"]
    S --> SQL[("openlaunch_unified.sqlite")]
    SQL --> V["verify_16gb_deterministic.py<br/>test_unified_sqlite.py"]
    D --> U["url_ledger.py sync --strict<br/>web_url_ledger"]
```

## 3. Hızlı başlangıç

```sh
# Çevrimdışı derle (Linux veya Windows)
cargo build --workspace --release --offline --locked

# Simülatör öncelikli keşif (donanım gerekmez)
./target/release/openlaunch-cli brands
./target/release/openlaunch-cli auto-connect
./target/release/openlaunch-cli scan vag --from-db
./target/release/openlaunch-cli health renault --from-db
./target/release/openlaunch-cli live-db fiat dpf
./target/release/openlaunch-cli routines-db fiat --category oil
./target/release/openlaunch-cli clear-dtc --group all --dry-run
./target/release/openlaunch-cli data-status

# Yerel veri kapıları (data/ mevcutken)
python3 tools/url_ledger.py check https://github.com/prototux/PSA-RE
python3 -B tools/verify_16gb_deterministic.py
```

`--from-db` `data/openlaunch_unified.sqlite` dosyasını salt-okunur okur. Gerçek taşıma için `--elm`, `--can`, `--slcan`, `--doip`, `--enet` veya `--kline` kullanın; `--mode real` yalnız okuma yapar; silme/yazma için açıkça `--allow-clear-dtc` / `--allow-write` eklenmelidir (yedek ve preflight zorunlu).

## 4. Güvenlik modeli

| Katman | Kapı / davranış |
|---|---|
| **Simülasyon** (varsayılan `--mode sim`) | Tamamen simüle yazma/silme/rutinler; çıktılar simülatör/doğrulanmamış olarak işaretlenir |
| **Gerçek salt-okunur** (`--mode real`) | Okuma sınıfı UDS + OBD-II, zararsız `0x10 01/03` oturumları; **`0x10 02` her zaman bloklu** |
| **DTC silme** (`--allow-clear-dtc`) | Yalnız DTC silme; zorunlu SHA-256 ön-silme JSON yedeği |
| **Yazma/kontrol** (`--allow-write`) | Canlı-VIN yedeği + geri alma doğrulaması + `PreflightProfile` (`KoeoStandard` / `KoeoHighVoltage` / `KoerStationary`) + RAII `IoControlGuard` temizliği |
| **Web / MCP** | Başlatma başına Web token + `Host`/`Origin`/loopback doğrulaması; MCP salt-okunur allowlist; HTML raporları `reports/` içine kısıtlı |
| **Oturum logu** | Gerçek mod TX/RX çerçeveleri `sessions/<tarih>_<vin>.jsonl` + `.candump` altına yazılır |

**Asla gevşetilmez:** `0x10 0x02` programlama oturumu, MCP salt-okunur sınırı ve gerçek mod raw bypass engelleri. Kaynak: [`uds.rs`](crates/openlaunch-core/src/uds.rs), [`write_preflight.rs`](crates/openlaunch-core/src/write_preflight.rs), [`backup_guard.rs`](crates/openlaunch-core/src/backup_guard.rs).

## 5. Çevrimdışı veri & deterministik kanıt

`data/openlaunch_unified.sqlite` — **2273.8 MiB**, **1,837,721** çekirdek satır, tümü `vehicle_verified = 0`:

| Tablo / defter | Satır | Öne çıkanlar |
|---|---:|---|
| `dtcs` | **443,065** | Dahili EN/TR sözlük + OEM/topluluk DTC sözlükleri |
| `dids_pids` | **791,507** | **708,654** satırda formül; sinyal-başına OBDb, PSA-RE, CBF, Honda, Subaru, ddt4all |
| `routines` | **169,985** | 49,225 ddt4all, 2,888 PSA-RE ioctl, 3,709 CBF, 22,761 BMW UDS servisi |
| `proxi_coding` | **103,927** | Mercedes/VAG/BMW/Ford/PSA/FCA + 614 Messer zone + WP28 PROXI |
| `ecus` | **83,314** | 5,674 ddt4all ECU + 9,043 BMW `ecu_hwnr` + diğerleri |
| `ecu_topology` | **4,633** | OBDb, CSS UDS, Caruspex, WiCAN, PSA-RE, PyPSADiag, Messer, ddt4all, BMW routing, FORScan, gds4all, Lada, Renault TX/RX çiftleri |
| `can_messages` | **130,166** | DBC + CAN kareleri + Google Sheets satırları + GMLAN debug ID'leri |
| `manuals` | **60,855** | SSP/kılavuzlar + Türkiye kamu kılavuzları + OCR şemaları + adaptör rehberleri |
| `seedkey_refs` | **6,678** | UnlockECU + CBF + PSA-RE + Ford + VAG `.lbl` + ddt4all `0x27` |
| `translations` / `wmi` | **42,678 / 913** | Türkçe Qt/Erdesigns çevirileri + WMI kodları |
| `sources` / defterler | **12,016** kaynak | `dataset_ledger` 284/284 · `file_ledger` 34,019 dosya (INGESTED 15,014, DUPLICATE_OF 14,979, NON_DATA_CODE 3,396, RAW_TRACE 446, QUARANTINED 184 yalnız boş/hollow/bozuk) |
| `web_url_ledger` | **2,842** | 670 repo slug · 286 `.git` klonu · strict OK ([özet](docs/WEB_URL_LEDGER_SUMMARY.md)) |

Deterministik doğrulayıcı (`tools/verify_16gb_deterministic.py`): **12/12 PASS** — OBDb formül **%100.0** (`260,639/260,639`), PSA-RE **%99.0**, CBF **%62.9**, Honda denklem **29,440**, Subaru DIT PID **564**, topoloji **4,633**, yasaklı `"not wired"`/`"deferred"` gerekçe **0**, `vehicle_verified != 0` **0**, `unaccounted_data_files` **0**, `ingested_zero_rows` **0**, URL defteri senkron, `git ls-files data/` **0**.

Detaylar: [Veri Envanteri](docs/DATA_INVENTORY_REPORT.md) · [URL Defteri Özeti](docs/WEB_URL_LEDGER_SUMMARY.md) · [Doğrulama](docs/VERIFICATION.md) · [PLAN §12.29](PLAN.md).

## 6. Marka kapsama matrisi

Not: `✅` protokol/sim/loopback kanıtlı (`vehicle_verified: false`) · `🟡` yerel veri hazır, gerçek araçta doğrulanmadı · `🔴` fiziksel SGW/SFD2/kapalı OEM/eksik taşıma sınırı. Sayılar `(dtcs / dids_pids / routines / proxi_coding / ecu_topology)`.

| Marka grubu | `<2004` eski | `2004–2017` CAN/UDS | `2018–2023` SGW/SFD1 | `2024–2026` SFD2/CAN-FD/DoIP |
|---|---|---|---|---|
| **Renault / Dacia** `(23,825 / 180,052 / 36,340 / 1,246 / 316)` | 🟡 KWP okuma; ✅ 2-byte `0x14` silme + KOEO preflight | ✅/🟡 UDS oku/sil + ddt4all katalog | 🟡 Okuma açık · 🔴 `16+32` SGW | 🔴 SGW + CAN-FD |
| **Fiat / Alfa / Jeep / Tofaş** `(1,591 / 12,725 / 609 / 196 / 153)` | 🟡 KWP + A1/A2 · 🔴 pre-OBD Tofaş | ✅/🟡 29-bit UDS + A3/A5/A6 + 56 PROXI indeksi | 🟡 Okuma açık · 🔴 silme/PROXI için `12+8` SGW | 🟡 Doblo K9 = PSA EMP2 · 🔴 SGW + CAN-FD |
| **VAG** `(15,569 / 98,898 / 294 / 22,081 / 293)` | 🟡 KWP1281 için FT232RL KKL şart | ✅/🟡 TP2.0 + UDS topoloji + 485 Simos18 parametresi | ✅/🟡 okuma açık · 🔴 yazma/rutin için SFD1 | 🟡 okuma açık · 🔴 SFD2 + CAN-FD/DoIP |
| **Ford** `(8,886 / 16,715 / 298 / 9,073 / 354)` | 🟡 J1850/ISO9141 + OBD `04` | ✅/🟡 HS+MS-CAN + genişletilmiş As-Built `[67]` | 🟡 Klasik CAN oku/sil · 🔴 HMAC `0x27` | 🔴 CAN-FD + GWM |
| **PSA & Opel** `(71,152 / 35,313 / 3,791 / 3,770 / 546)` | 🟡 K-Line pin 7 + WP28 2-byte `0x14` | **GM-Opel:** sadece HS-CAN (🔴 SW-CAN pin 1 yok) · **PSA:** ✅/🟡 486 ECU + 2,888 ioctl | ✅/🟡 EMP2 platform ikizleri · Movano C = Ducato X290 | 🔴 STLA Medium CAN-FD + bulut kimlik doğrulama |
| **Hyundai / Kia** `(9,291 / 95,002 / 32,702 / 0 / 245)` | 🟡 KWP + SIMK43 | ✅/🟡 HKMC CAN + gds4all 18,494 düğüm | 🟡 Klasik CAN oku + EV BMS · 🔴 ICU SGW | 🔴 ccNC CAN-FD + DoIP + SGW |
| **Toyota / Lexus** `(11,535 / 50,331 / 254 / 31 / 159)` | 🟡 ISO9141 · 🔴 M-OBD | ✅/🟡 genişletilmiş adresleme + hibrit PID · 🔴 `.ddb` kapalı | ✅/🟡 TNGA hibrit/EV · 🔴 GTS+ | 🟡 Klasik CAN · 🔴 CAN-FD/SecOC/GTS+ |
| **Mercedes / Smart** `(13,336 / 40,387 / 7,396 / 23,833 / 139)` | 🟡 Sadece Pin 7 · 🔴 38-pin | ✅/🟡 21 CBF (formül %62.9, 3,709 rutin, 88 anahtar) | 🟡 okuma + DoIP · 🔴 EZS167/ZenZefi | 🔴 DoIP v3 TLS + ZenZefi |
| **BMW / MINI** `(100,337 / 47,409 / 70,123 / 20,379 / 1,072)` | 🟡 Pin 7 · 🔴 DS2 | ✅/🟡 D-CAN + **F-serisi `--enet`** + bmw.sqlite 22,761 rutin | ✅/🟡 ENET/DoIP oku/sil · 🔴 Secure Coding 2.0 | 🟡 DoIP/ENET okuma · 🔴 NCD 2.0 |
| **Honda** `(37,153 / 38,934 / 203 / 28 / 103)` | 🟡 ISO9141 · 🔴 3-pin | ✅/🟡 29-bit `18DAxxF1` + 29,440 denklem · 🔴 HDS | ✅/🟡 29-bit e:HEV · 🔴 i-HDS | 🔴 2023+ BOSCH CAN-FD + SGW |
| **Nissan** `(9,826 / 32,345 / 11,570 / 4,433 / 197)` | 🟡 EOBD · 🔴 14-pin DDL1 | ✅/🟡 ddt4all okumaları + Leaf | 🟡 okuma · **Townstar `16+32` SGW** | 🔴 SGW + CAN-FD |
| **Chery / MG / BYD / Togg** `(127 / 8,433 / 95 / 17 / 105)` | — | — | 🟡 Chery/MG/BYD yerel DID/DTC · 🔴 P1 kapalı | 🔴 **Togg: 0 OEM DTC/DID/ECU** · CAN-FD/SGW |

## 7. Donanım & kablolar

| Donanım | Fiziksel açtığı (✅) | Sert limitler (❌) |
|---|---|---|
| **Vgate vLinker FS USB** | HS-CAN 11/29-bit ISO-TP, Ford MS-CAN (`STP53`), K-Line pin 7, J1850, FEPS 18 V | **CAN-FD yok** (klasik CAN 2.0B; yalnız `vLinker FD`), GM SW-CAN yok, DoIP/ENET yok, SGW bypass yok, ham KWP1281 yok |
| **MultiECUScan 6-parça renkli set (A1–A6)** | K-Line ABS/EPS/Airbag, FCA B-CAN/MS-CAN/C2-CAN, Alfa TPMS/EPB | SGW bypass etmez, PSA/EMP2 ikizleri için değil, CAN-FD/SW-CAN/DoIP yok |
| **Delphi DS150E** | Yalnız referans karşılaştırıcı | OpenLaunch sürücüsü yok; sentetik ID'ler karantinada |
| **Ek kablolar** | FCA `12+8`, Renault `16+32`, FT232RL KKL, BMW ENET, GM SW-CAN, CAN-FD VCI | Güvenli gateway'leri asla bypass etmez |

`doctor` platform ikizleri: **Doblo K9 = PSA EMP2** · **Movano C = Fiat Ducato X290 + `12+8` SGW** · **Corsa F / Astra L / Mokka B / Combo E = PSA** · **Transit Connect 2022+ = VW MQB + SFD** · **Townstar = Renault `16+32` SGW** · **Proace = PSA EMP2**.

Tam tablo, resmi OEM portalları ve meşru token/abonelik yolları: [`docs/HARDWARE_AND_CABLES.md`](docs/HARDWARE_AND_CABLES.md).

## 8. Testler, CI & doğrulama

| Kapı | Komut | Güncel sonuç |
|---|---|---|
| Rust testleri | `cargo test --workspace --offline --locked` | **1,166 başarılı, 0 hata, 1 ignored** |
| Lint / release | `cargo clippy --workspace --all-targets --offline --locked -- -D warnings` · `cargo build --workspace --release --offline --locked` | Temiz |
| Birleşik SQLite testleri | `python3 -B tools/test_unified_sqlite.py` | **819/819 PASS** |
| Deterministik kanıt | `python3 -B tools/verify_16gb_deterministic.py` | **12/12 PASS** |
| Cross-suite loopback | `data/test_tools/.venv/bin/python tools/run_cross_tests.py` | **139/139 PASS** |
| BYO içe aktarma testleri | `python3 -B tools/test_byo_import_wp28.py` | **10/10 OK** |
| Veri/defter uzlaştırma | `python3 -B tools/sync_data.py --strict` | OK (284/284 dataset, 34,019 dosya) |
| URL defteri | `python3 tools/url_ledger.py sync --strict` | Strict OK |
| CI | [`.github/workflows/ci.yml`](.github/workflows/ci.yml) | Linux + Windows iş akışı (test, smoke, loopback, release) |

BYO `--selftest`, `data/` olmayan temiz CI checkout'larında da çalışır; isteğe bağlı yerel `ddb2cat.py` varsa doğrulanır, yoksa "mevcut değil" olarak raporlanır ve sentetik `.ddb` katalog yolu yine çalışır. Kapı ayrıntıları ve bench kuralları: [`docs/VERIFICATION.md`](docs/VERIFICATION.md).

## 9. Dokümantasyon & kaynak haritası

| Belge | Kapsam |
|---|---|
| [`docs/README_DETAILED.md`](docs/README_DETAILED.md) | Mimari, kaynak yerleşimi, CLI haritası, güvenlik modları, SQLite şeması, BYO formatları |
| [`docs/HARDWARE_AND_CABLES.md`](docs/HARDWARE_AND_CABLES.md) | Adaptör/kablo matrisi, SGW/SFD sınırları, resmi OEM portalları |
| [`docs/VERIFICATION.md`](docs/VERIFICATION.md) | Deterministik kapılar, CI işleri, cross-test, bench doğrulama politikası |
| [`docs/LONG_TERM_ROADMAP_AND_USER_HELP.md`](docs/LONG_TERM_ROADMAP_AND_USER_HELP.md) | Yol haritası ve donanım/veri eksiklerini meşru kapatma yolları |
| [`docs/DATA_INVENTORY_REPORT.md`](docs/DATA_INVENTORY_REPORT.md) | Veri seti bazlı yerel veri defteri ve uyarılar |
| [`docs/WEB_URL_LEDGER_SUMMARY.md`](docs/WEB_URL_LEDGER_SUMMARY.md) | URL/repo/klon defteri özeti (`url_ledger.py`) |
| [`PLAN.md`](PLAN.md) | Yaşayan mühendislik planı ve tarihli değişiklik kaydı |
| [`AGENTS.md`](AGENTS.md) | Katkıcı/ajanlar için kalıcı güvenlik ve dürüstlük kuralları |

Hızlı kaynak linkleri: [`openlaunch-core`](crates/openlaunch-core/src/) · [`openlaunch-cli`](crates/openlaunch-cli/src/main.rs) · [`tools/ingestors`](tools/ingestors/) · [`tools/byo_import.py`](tools/byo_import.py) · [`tools/sync_data.py`](tools/sync_data.py) · [`tools/verify_16gb_deterministic.py`](tools/verify_16gb_deterministic.py) · [`tools/url_ledger.py`](tools/url_ledger.py) · [`tools/test_unified_sqlite.py`](tools/test_unified_sqlite.py).

## 10. Lisans & dürüst sınırlar

- **Lisans:** GPL-3.0 ([`LICENSE`](LICENSE)); kişisel, ticari olmayan proje.
- **Veri:** üçüncü taraf korpuslar yalnız gitignored `data/` altında; `git ls-files data/` **0**; `Cargo.toml`/`Cargo.lock` sabit.
- **Dürüst sınırlar:** tüm yazılım iddiaları `vehicle_verified: false`; gerçek ECU/bench doğrulaması ve OEM yetkilendirmeleri hâlâ gereklidir. Fiziksel SGW/SFD2/NCD/ZenZefi kapıları bypass edilmez.
