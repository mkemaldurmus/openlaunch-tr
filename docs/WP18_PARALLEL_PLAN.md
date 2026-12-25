# WP18 — Windows SLCAN, S3 Keepalive, Türkçe Web Arayüzü, P1 BYO Çıkarıcı Köprüleri & Kişisel/Lokal Kaynak Entegrasyonu

> **Ön koşul:** `main` HEAD `423b6c8`+ (`935` Rust testi, `82/82` çapraz test, `290/290` unified SQLite testi yeşil; `data_inventory.py --strict` `0 skipped / 0 unaccounted / 0 quarantined / 0 deferred`).
>
> **Kullanıcı kararı (2026-12-25):** Kişisel / ticari-dışı kullanım kapsamında:
> - `TUMFTM/electric-vehicle-uds-dataset` (`CC BY-NC 4.0`), `emdzej/ediabasx` (`PolyForm Noncommercial 1.0.0`) ve yerel `data/stellantis/fiat_tr/suzuki-passthru-pro/` (`Proprietary`) kaynakları **gitignored `data/` altında lokal runtime verisi / harici CLI köprüsü** olarak entegre edilir.
> - **Temiz GPL-3.0 repo sınırı korunur:** Upstream tescilli/NC kaynak kodları ve veri dosyaları **asla git reposuna kopyalanmaz/commit edilmez**; yalnızca kendi yazdığımız temiz parser/köprü kodu repoya girer, tüm çıktı kayıtları `license`, `source`, `confidence` ve **`vehicle_verified: false`** taşır.
> - **Salt-okunur güvenlik kilidi (`--mode real`, MCP, `0x10 0x02` blok)** kesinlikle gevşetilmez; yazma/flash/IMA/immobilizer komutları kapsam dışıdır.
> - `tools/data_inventory.py --strict` WP18 sonunda da **`0 skipped / 0 unaccounted / 0 quarantined / 0 deferred`** kalmalıdır.

---

## 1. Paralel 5 İzole Şerit (Sıfır Dosya Çakışması)

| Şerit / Dal | Worktree | Sahip Olduğu Dosyalar | Görev & Kapsam |
| :--- | :--- | :--- | :--- |
| **`wp18-slcan-s3`** (`feat/wp18-slcan-s3`) | `../wt-wp18-slcan-s3` | `crates/openlaunch-core/src/slcan.rs` (+ `lib.rs` 1 satır) & `crates/openlaunch-core/src/keepalive.rs` (+ `lib.rs` 1 satır) | **(1) `slcan.rs` (Lawicel ASCII CAN over USB COM):** `serialport` üstüne `S6\r`/`O\r`/`C\r`/`t<3hex><dlc><data>\r`/`T<8hex><dlc><data>\r` 11-bit + 29-bit `Transport` implementasyonu → Windows/macOS/Linux üzerinde **`CANable 2.0` / `USBtin` / `CANTact`** desteği. `Ircama/ELM327-emulator -c` SLCAN moduyla çapraz doğrulanır. **(2) `keepalive.rs` (`S3` Session Keepalive):** `ExtendedDiagnosticSession` (`0x10 0x03`) veya aktif oturumlarda son TX'ten `>= 2000 ms` geçtiyse sessiz `0x3E 0x80` (`suppressPosRspMsgIndicationBit`) üreten deterministik zamanlayıcı/sarmalayıcı (`RealReadOnly` uyumlu; `0x3E` okuma sınıfındadır; sahte saatle unit-testli). |
| **`wp18-byo-importers`** (`feat/wp18-byo-importers`) | `../wt-wp18-byo-importers` | `crates/openlaunch-core/src/byo_oem.rs` (+ `lib.rs` 1 satır) & `tools/byo_extract.py` | **P1 BYO (Bring-Your-Own OEM Dosyası) Salt-Okunur Köprüleri:** (a) **Mercedes `.cbf` → JSON:** `data/mercedes/open-vehicle-diag/SCHEMA.md` (GPL-3.0 `CBFParser` çıktısı) şemasını okuyup ECU varyant, DTC, ölçüm/DID özetleyen Rust parser + harici `CBFParser` çalıştırıcı yardımcısı; (b) **Toyota Techstream `*.ddb`:** `data/toyota/gon7187-techstream/` (`MIT`) ve `brlumen/ddb2cat` (`MIT`) formatındaki çıkarılmış JSON/katalogları okuyan salt-okunur loader (`native-operations.json` yine hariç!); (c) **VAG ODIS MCD JSON:** `bri3d/mcd-diag-rs` (`BSD-3-Clause`) `mcd-extract` düz JSON çıktısı okuyucusu; (d) **BMW `.prg`/`.grp` harici `ediabasx` köprüsü:** `PolyForm Noncommercial` kaynak kodu repoya kopyalanmadan, kullanıcının lokal kurulu `ediabasx job <file.prg> <JOB> --json` çıktısını (veya önceden üretilmiş JSON'u) salt-okunur olarak parse eden köprü (`data/bmw/bmw-advanced-tools/` içindeki `.prg` yollarını listeleyebilir, yazma job'larını reddeder). Tümünün sentetik fixture testleri yazılır. |
| **`wp18-personal-local-data`** (`feat/wp18-personal-local-data`) | `../wt-wp18-personal-local-data` | `tools/fetch_tumftm_ev_meta.py`, `tools/import_suzuki_local.py`, `crates/openlaunch-core/src/suzuki_local.rs` (+ `lib.rs` 1 satır), `crates/openlaunch-core/src/tumftm_ev.rs` (+ `lib.rs` 1 satır) | **Kişisel / Ticari-Dışı Lokal Kaynaklar (Gitignored `data/`):** (a) **`TUMFTM/electric-vehicle-uds-dataset` (`CC BY-NC 4.0`):** `tools/fetch_tumftm_ev_meta.py` (stdlib) yalnız hafif metadata/JSON dosyalarını (`value_overview.csv`, `data/json/charging_*.json`, `LICENSE`, `README.md`) gitignored `data/ev/tumftm-ev-uds-dataset/` altına indirir (**dev Git LFS `.parquet` dosyaları indirilmez!**); `tumftm_ev.rs` VW ID.3 / Cupra Born saha UDS sinyallerini salt-okunur indeksler (`license:"CC-BY-NC-4.0"`, `vehicle_verified:false`). (b) **`suzuki-passthru-pro` (`Proprietary` — zaten yerelde `data/stellantis/fiat_tr/suzuki-passthru-pro/`):** `tools/import_suzuki_local.py` (stdlib) mevcut `suzuki_{models,identity,live,dtc,computed}.generated.h` dosyalarından **yalnız salt-okunur** model/ECU/live PID/DTC kataloglarını gitignored `data/stellantis/suzuki-local-parsed/` altına JSON'a çıkarır (**C++ kodu kopyalanmaz; `suzuki_active_tests` / `suzuki_utilities` / IMA / immobilizer / yazma yolları kesinlikle hariç!**); `suzuki_local.rs` tüm Suzuki + ortak Fiat 1.3 MultiJet (`D13A`/`DDiS`/`Z13DT`) kayıtlarını hızlıca sorgular (`license:"proprietary-local-only"`, `vehicle_verified:false`). |
| **`wp18-web-i18n-tr`** (`feat/wp18-web-i18n-tr`) | `../wt-wp18-web-i18n-tr` | `crates/openlaunch-core/src/web_i18n.rs` (+ `lib.rs` 1 satır) | **Türkçe / İngilizce Web Arayüzü Çeviri Sözlüğü (`tr` / `en`):** Web GUI (`serve_web`) için tam Türkçe (`tr`, varsayılan) ve İngilizce (`en`) arayüz metinleri, buton etiketleri, güvenlik uyarıları (`Salt-Okunur`, `SGW Kilidi`, `Yedeksiz Yazma Engelli`), kablo rehberi (Fiat `A1`/`A2`/`A3`, `FCA 12+8`, `ENET`, `CANable`), durum kodları ve HTML rapor başlıkları; eksiksiz anahtar paritesi testi (`tr` == `en` anahtar kümesi). *(Not: `main.rs` içine bağlantıyı ana ajan yapar.)* |
| **`wp18-cross-slcan-tests`** (`feat/wp18-cross-slcan-tests`) | `../wt-wp18-cross-slcan-tests` | `tools/cross_suites/slcan_suite.py` | `Ircama/ELM327-emulator -c <pty>` (SLCAN Lawicel modu) ile `openlaunch-cli --slcan <pty>` çapraz testi (11-bit OBD `obd-raw 0100` / `obd-status` + UDS çerçeveleme + timeout/hata doğrulaması). |

---

## 2. Seri Entegrasyon Fazı (Yalnızca Ana Orkestratör)

1. 5 dalı sırayla `main`'e merge et (`lib.rs` modül satırlarını koruyarak).
2. `crates/openlaunch-cli/src/main.rs` içine bağla:
   - `--slcan <port>` transport seçeneği (Windows COM / Linux PTY üzerinde `SlcanTransport` + `LoggingTransport` uyumu),
   - `--keepalive` / aktif oturum `S3` `0x3E 0x80` entegrasyonu,
   - Yeni salt-okunur CLI + MCP whitelist komutları: `byo-oem` (`cbf` | `techstream` | `mcd` | `ediabasx`), `suzuki-local` (`summary` | `dtc` | `live` | `model`), `tumftm-ev` (`summary` | `signals`),
   - Web GUI `tr`/`en` dil seçici (`web_i18n.rs`, varsayılan Türkçe, mevcut `/api/run` + CSRF/token/origin koruması aynen korunur).
3. `tools/fetch_tumftm_ev_meta.py` ve `tools/import_suzuki_local.py` çalıştır; `tools/build_unified_sqlite.py` + `tools/test_unified_sqlite.py` içine yeni salt-okunur kaynakları (lisans etiketleri + `vehicle_verified=0`) ekle ve doğrula.
4. `tools/data_inventory.py` consumer eşlemelerini güncelle ve `python3 -B tools/data_inventory.py --strict --json reports/data_inventory.json --report docs/DATA_INVENTORY_REPORT.md` çalıştır → **`skipped=0, unaccounted=0, quarantined=0, deferred=0`** zorunlu!
5. `tools/run_cross_tests.py` içine `slcan_suite` ekle ve çalıştır (`0 FAIL`).
6. Tam doğrulama:
   - `cargo test --workspace --offline --locked`
   - `cargo clippy --workspace --all-targets --offline --locked -- -D warnings`
   - `cargo build --workspace --release --offline --locked`
   - `python3 tools/test_unified_sqlite.py`
   - `data/test_tools/.venv/bin/python tools/run_cross_tests.py`
7. `PLAN.md` (§12.18 WP18 günlüğü), `docs/DEEP_RESEARCH_SOURCES.md` (entegrasyon durumu notları) ve `README.md`/`README.tr.md` güncelle; geçici `wt-wp18-*` worktree'lerini kaldır (**`git push` yapma**).

---

## 3. OpenCode için Hazır WP18 `/goal` Prompt'u

```text
/goal WP18 paketini (Windows/Linux SLCAN CANable, otomatik S3 keepalive, Türkçe/İngilizce Web UI, P1 BYO OEM çıkarıcı köprüleri ve kullanıcı onaylı kişisel/ticari-dışı lokal kaynaklar) docs/WP18_PARALLEL_PLAN.md ve AGENTS.md kurallarına göre tamamla.

Ön koşul: `git status` temiz ve `cargo test --workspace --offline --locked` yeşil olmalı; değilse dur ve bildir.

Güvenlik ve lisans kuralları (KESİN):
- Gerçek araç modunda (`--mode real`) ve MCP üzerinde salt-okunur güvenlik kilidi ASLA gevşetilmez; `0x10 0x02` her gerçek kademede bloklu; yazma/flash/IMA/immobilizer/active_tests komutları kapsam dışı.
- Upstream tescilli/NC veri ve kodlar (`TUMFTM/electric-vehicle-uds-dataset`, `emdzej/ediabasx`, `suzuki-passthru-pro`) ASLA git reposuna kopyalanmaz/commit edilmez; yalnız gitignored `data/` altında lokal runtime verisi veya harici CLI köprüsü olarak okunur. Tüm yeni kayıtlar `source`, `license` (`CC-BY-NC-4.0` / `proprietary-local-only` / `MIT` / `GPL-3.0` / `BSD-3-Clause`), `confidence` ve `vehicle_verified: false` taşır.
- Yeni harici crate ekleme (`Cargo.toml` ve `Cargo.lock` değişmez; `--offline --locked` korunur). Mobil veri kuralı: `git push` yapma; `TUMFTM` indirmesinde yalnız hafif CSV/JSON/LICENSE dosyalarını çek (Git LFS `.parquet` dosyalarını ASLA indirme).

Paralel çalıştırma (5 izole git worktree):
- `docs/WP18_PARALLEL_PLAN.md` §1'deki 5 şeridi (wp18-slcan-s3, wp18-byo-importers, wp18-personal-local-data, wp18-web-i18n-tr, wp18-cross-slcan-tests) ayrı `git worktree` ve ayrı dallarda subagent'lara paralel ver.
- Her worktree'de `ln -s /home/kemal/Desktop/openlaunch-tr/data data` oluştur; `CARGO_TARGET_DIR` paylaşma.
- Subagent'lar yalnız §1'de kendilerine atanan dosyaları (ve Rust şeritleri `lib.rs` 1 satır `pub mod`) yazar; `main.rs`, `tools/build_unified_sqlite.py`, `tools/data_inventory.py`, `tools/run_cross_tests.py`, `PLAN.md`, `AGENTS.md` dosyalarına subagent'lar DOKUNMAZ.

Seri entegrasyon (ana ajan):
1. 5 dalı `main`'e merge et (`lib.rs` satırlarını koruyarak).
2. `crates/openlaunch-cli/src/main.rs` içine `--slcan <port>`, S3 keepalive, `byo-oem`, `suzuki-local`, `tumftm-ev` (read-only + MCP whitelist) ve Web GUI `tr`/`en` (varsayılan `tr`, mevcut token/Origin/loopback koruması korunur) desteğini bağla.
3. `python3 tools/fetch_tumftm_ev_meta.py` ve `python3 tools/import_suzuki_local.py` çalıştır; çıktıları `tools/build_unified_sqlite.py` + `tools/test_unified_sqlite.py` içine ekle (tüm satırlar `vehicle_verified=0` + doğru lisans etiketi).
4. `tools/data_inventory.py` consumer eşlemelerini güncelle ve `python3 -B tools/data_inventory.py --strict --json reports/data_inventory.json --report docs/DATA_INVENTORY_REPORT.md` ile `skipped=0, unaccounted=0, quarantined=0, deferred=0` doğrula.
5. `tools/run_cross_tests.py` içine `slcan_suite` bağla ve `data/test_tools/.venv/bin/python tools/run_cross_tests.py` (0 FAIL) doğrula.
6. `cargo test --workspace --offline --locked`, `cargo clippy --workspace --all-targets --offline --locked -- -D warnings`, `cargo build --workspace --release --offline --locked`, `python3 tools/test_unified_sqlite.py` ve tüm `--selftest` betiklerini yeşil yap.
7. `PLAN.md` (§12.18), `docs/DEEP_RESEARCH_SOURCES.md` (mevcut hiçbir satırı silmeden uygulama notu ekle) ve `README.md`/`README.tr.md` güncelle; geçici `wt-wp18-*` worktree'lerini kaldır; dürüst özet ve test sayılarını raporla (`git push` yapma).
```
