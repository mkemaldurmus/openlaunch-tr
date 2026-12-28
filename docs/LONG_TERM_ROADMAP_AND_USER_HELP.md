# OpenLaunch-TR — Yol Haritası, Dürüst Durum ve Kullanıcı Rehberi

> **Tarih:** 2026-12-28 · **Kural:** Abartı yok, sahte `%100` yok. Tüm dış/yerel veriler `vehicle_verified: false` kalır; gerçek araç/bench doğrulaması ayrıca yapılmalıdır.

[← README](../README.md) · [Türkçe README](../README.tr.md) · [Donanım & Kablolar](HARDWARE_AND_CABLES.md) · [Doğrulama](VERIFICATION.md) · [Detaylı Referans](README_DETAILED.md)

## 1. Şu an nerede?

| Katman | Durum | Kanıt |
|---|---|---|
| **Protokoller & CLI** | ✅ Sim/loopback kanıtlı | UDS, OBD-II, ISO-TP (Classic + CAN-FD), KWP2000/KWP1281, VW TP2.0, DoIP, BMW ENET HSFZ, Lawicel SLCAN, J2534 v04.04 mock; WP28/WP29/WP30 dal merge'leri `main`'de |
| **Güvenlik kapıları** | ✅ Fail-closed | `--mode real` salt-okunur; `0x10 02` her gerçek modda bloklu; `--allow-clear-dtc` SHA-256 yedekli; `--allow-write` VIN yedeği + `PreflightProfile` + `IoControlGuard`; MCP salt-okunur; Web API token/Origin/loopback |
| **Birleşik SQLite** | ✅ 2273.8 MiB | 11 çekirdek tablo toplamı **1,837,721 satır** (`vehicle_verified=0`); `ecu_topology` **4,633**; `file_ledger` 34,019 dosya, `unaccounted=0`, `ingested_zero_rows=0`, yasaklı `not wired/deferred` gerekçe **0** |
| **Formül kapsamı** | ✅ Deterministik kapı | OBDb **%100**, PSA-RE **%99.0**, CBF **%62.9**, Honda **29,440** denklem, Subaru DIT **564** PID |
| **URL kanıt defteri** | ✅ `--strict` | `web_url_ledger` + `docs/WEB_URL_LEDGER_SUMMARY.md`; her web aramasından önce `url_ledger.py check` |
| **Gerçek araç doğrulaması** | 🔴 **%0** | `0 / 1,837,721` satır `vehicle_verified=1`; `data/verified_overlay.sqlite` yok; bench donanımı bağlı değil |

## 2. Yol haritası

| Faz | Hedef | Bitti kriteri |
|---|---|---|
| **Faz 1 — Tamamlandı** | WP28 + WP29 + WP30 birleşimi | Tüm birim/entegrasyon/cross testleri yeşil; deterministik veri kapıları yeşil; CI Linux + Windows yeşil |
| **Faz 2 — Gerçek bench** | İlk fiziksel ECU testi | Clio IV X98 / EMS3140 veya eşdeğeri bench'te `--mode real` + oturum kaydı; sanitize fixture + `bench_check.py` kanıtı |
| **Faz 3 — Araç doğrulaması** | `vehicle_verified: 0 → gerçek` | Gerçek VIN'li oturumdan `verify-session --promote`; `data/verified_overlay.sqlite` runtime overlay |
| **Faz 4 — Aktif servis** | Bakım/yazma rutinleri | Bench/araçta `--allow-clear-dtc` → `--allow-write`; Delphi DS150E/referans çihazla karşılaştırmalı kanıt |
| **Faz 5 — Yeni nesil erişim** | 2020–2026 araçlar | Kullanıcının meşru token/abonelikleriyle SFD1/SFD2, SGW adaptörleri, ENET/DoIP, CAN-FD; asla bypass yok |
| **Faz 6 — İsteğe bağlı** | WP31 telemetri / pasif dinleme | Planlanan `WP31` çalışması; mevcut güvenlik kapıları değişmeden |

## 3. Meşru yoldan kapatabileceğin eksikler

### A. Kullanıcı token'ı / resmi erişim gerektiren kilitler

| Platform | Kilit | Meşru çözüm |
|---|---|---|
| VAG 2020–2023 | SFD1 (`0x29 0x08`) | Yetkili VW portalı / kullanıcı offline token'ı (OpenLaunch `sfd.rs` akışı) |
| VAG 2024+ | SFD2 (`ISO 14229-1 0x29`) | Yetkili token/portal; okuma açık, yazma yalnız yetkili akış |
| FCA 2018+ | `12+8` SGW | Fiziksel SGW adaptörü / AutoAuth / yetkili erişim |
| Renault/Dacia 2019+ | `16+32` SGW | Fiziksel adaptör / yetkili erişim |
| BMW 2021+ | NCD 2.0 / Secure Coding 2.0 | BMW yetkili erişim; okuma ENET üzerinden |
| Mercedes 2018+ | EZS167 / ZenZefi | Yetkili Mercedes erişimi |
| HKMC 2021+ | ICU/CGW SGW | Yetkili OEM erişimi |

Resmî OEM portalları ve kablo tablosu: [`HARDWARE_AND_CABLES.md`](HARDWARE_AND_CABLES.md).

### B. BYO (kendi dosyanı içe aktar) ile eklenebilecek veriler

| Kaynak | Format | Araç |
|---|---|---|
| VAG ODIS | `.odx-d`, `.pdx`, ASAM MCD-JSON | `tools/byo_import.py`, `mcd-extract` |
| Toyota Techstream | `.ddb` (Techstream klasör yapısı) | `tools/byo_import.py` (`ddb2cat.py` varsa) |
| Mercedes | `.cbf`, `.smr-d`, ön-parse OVD JSON | `tools/byo_import.py` |
| VCDS | `.lbl` | `tools/byo_import.py` |
| Kendi araç kayıtların | CAN/UDS log → sanitize fixture | `sessions/` + `verify-session --promote` |

### C. Gerçek araçtan yasal olarak toplanabilecek kanıtlar

- `--mode real` ile salt-okunur VIN, DID, DTC, freeze-frame ve canlı veri kayıtları.
- `sessions/` altında oturum logları (VIN'i paylaşmadan sanitize et).
- Kendi aracında `candump` / pasif dinleme ile CAN sinyalleri; forum/paywall/DRM aşmadan.
- Resmi RMI abonelikleri (VW erWin, BMW AOS, Mercedes B2B, Renault ASOS, Fiat/Peugeot, Ford, Hyundai, Toyota) — hesap/ücret gerektirenlerde bypass yok.

## 4. Dürüst sınırlar

- Yazılım kapıları gerçek ECU firmware'ini doğrulamaz; forum/topluluk verileri `vehicle_verified: false` kalır.
- `data/` git dışında tutulur; veri lisansları `source`/`license`/`confidence` alanlarında saklanır.
- `0x10 0x02` programlama oturumu, MCP salt-okunur, Web API token/Origin/loopback kontrolleri kapatılamaz.
- Silinen eski WP araştırma raporları git geçmişinde durur; güncel yol haritası bu dosya + `PLAN.md` §12.30'dur.
