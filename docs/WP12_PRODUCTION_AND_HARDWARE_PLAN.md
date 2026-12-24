# WP12 — Gerçek Araç Üretim Hazırlığı, Yüksek Etkili Crate'ler, Zorunlu Yedekleme ve Donanım/Kablo Backlog Planı

> **Güncel durum notu (WP13 sonrası, 2026-12-24):** Bu belge WP12 uygulama
> planıdır ve §3–§5'teki "RealReadOnly tüm gerçek yazmaları engeller" gibi
> ifadeler WP12 dönemini anlatır. WP12'nin beş şeridi birleştirildi; WP13
> ardından gerçek modlar kademelendi: varsayılan `RealReadOnly` okuma
> servisleri + `0x10 0x01/0x03` okuma oturumları (`0x10 0x02` her gerçek
> kademede bloklu), `RealClearDtc` (`--allow-clear-dtc`) yalnız DTC silme +
> zorunlu SHA-256 ön-silme JSON yedeği, `RealWrite` (`--allow-write`) açık
> yazma + `backup_guard` + PID `0x42` >= 11.8 V ve PID `0x0C` == 0 RPM KOEO
> ön kontrolü. Ayrıca otomatik oturum kara kutusu (`sessions/<tarih>_<vin>.jsonl`
> + `.candump`), markasız `auto` Auto-VIN, Web Auto butonu / `real-clear-dtc` /
> `real-write` modları ve `doctor` RealReadOnly'de `0x10 0x03` probe'u eklendi.
> Güncel doğrulama: **707 core + 31 proptest_fuzz + 62 CLI = 800 passed**
> (+1 ignored: CI `vcan_fiat29`); `tools/run_cross_tests.py` **61 PASS / 0 FAIL
> / 0 SKIP**; `tools/test_unified_sqlite.py` **277/277**; clippy `-D warnings`
> temiz, release yeşil. Gerçek araç/donanım doğrulaması yoktur
> (`vehicle_verified:false`); Windows CI bu Linux ortamında koşulmadı.
> Ayrıntı: [`PLAN.md`](../PLAN.md) §12.8–§12.9.

> **Amaç:** WP10 (177.963 kayıtlık birleşik veri tabanı) ve WP11 (3 gerçek ISO hatası düzeltmesi + bağımsız çapraz test pipeline'ı) tamamlandıktan sonra, **ilk gerçek araca bağlanmadan önceki son yazılım ve donanım boşluklarını** eksiksiz kapatmak:
> 1. `std-only` kısıtını **kontrollü, yüksek etkili ve denetlenmiş crate'lerle** (`rusqlite`, `serialport`, `proptest`, `aes`/`cmac`/`sha2`) gevşetmek,
> 2. `146 MB` `data/openlaunch_unified.sqlite` veritabanını **Python bağımlılığı olmadan doğrudan Rust CLI ve Web GUI'ye (`<1 ms` FTS5)** bağlamak,
> 3. `serial.rs` içindeki `stty` / sonsuz-bloklama / `10400` baud kısıtlarını **`serialport`** ile çözüp gerçek USB adaptör otomatik bulma + K-Line (`ISO 9141-2` / `KWP2000` / `KWP1281` 5-baud/fast-init) donanım katmanını kurmak,
> 4. Hiçbir yazma komutunun yedeksiz çalışmaması için **zorunlu `Read-Before-Write` atomik JSON yedek + tek komut `rollback`** kilidini eklemek,
> 5. **`adapter-doctor` (`SGW` / `SFD` güvenlik duvarı, adaptör kalite sınıfı ve Fiat renkli ara kablo / `12+8` yönlendirmesi)** ve **`proptest` (`0 panic` garantisi)** katmanlarını eklemek,
> 6. Fiziksel **Donanım & Kablo Tedarik Backlog'unu** kalıcı olarak `PLAN.md` içine işlemek.
>
> **Ön koşul:** WP11 `main` üzerinde merge edilmiş, `git status` temiz ve tüm WP11 testleri (`cargo test` + `tools/run_cross_tests.py`) yeşil olmalı.

---

## 1. Güncellenen Bağımlılık Politikası (`std-only` → Kontrollü Yüksek Etkili Crate'ler)

Gereksiz şişkinlik yapan bağımlılıklar yine yasaktır; ancak doğrudan **gerçek donanım engelini çözen veya güvenliği kanıtlayan** şu crate'lere izin verilir (`Cargo.lock` WiFi açıkken kilitlenir ve `--locked` derlemeler korunur):

| Crate | Kapsam | Neden Eklendi / Çözdüğü Gerçek Engel |
| :--- | :--- | :--- |
| `rusqlite` (`features = ["bundled", "fts5"]`) | `openlaunch-core` | 146 MB `openlaunch_unified.sqlite` (177.963 kayıt) veritabanını Linux ve Windows'ta Python kurmadan tek binary içinden `<0.1 ms` FTS5 ile sorgular. |
| `serialport` | `openlaunch-core` | `serial.rs`'deki `stty` yarış hatasını ve Unix okuma timeout eksikliğini çözer; **`10400` özel baud**, **`set_break`/`clear_break`**, **`DTR`/`RTS`** (gerçek FTDI KKL K-Line) ve **USB VID/PID otomatik port keşfi** (`available_ports`) sağlar. |
| `aes`, `cmac`, `sha2` (`RustCrypto`) | `openlaunch-core` | Yeni nesil Bosch/Continental ECU'ların `0x27` SecurityAccess (`AES-128-CMAC` / `SHA-256`) algoritmalarını hatasız ve denetlenmiş kriptoyla çalıştırır. |
| `proptest` | `[dev-dependencies]` | Üretim binary'sini hiç büyütmeden ISO-TP, sinyal ölçekleme ve tüm parser'ları (`json`, `xml`, `odx`, `dbc`, `lbl`, `ddt4all_ecu`, `x431`, `elm327`, `doip`, `kwp`, `kwp1281`) binlerce rastgele/bozuk girdiyle sınar (**`0 panic`** garantisi). |
| `btleplug` *(opsiyonel, Faz 2 / `--features ble`)* | İleride opsiyonel | Klasik COM port açmayan BLE 4.0 adaptörler (`vLinker MC+ BLE`, `OBDLink CX`, `Vgate iCar Pro BLE`) gerekirse ayrı feature bayrağıyla eklenir *(kablolu USB set alındığında zorunlu değildir)*. |

---

## 2. Fiziksel Donanım & Kablo Tedarik Backlog'u (`PLAN.md`'ye İşlenecek)

Ucuz klon ELM327 v1.5 adaptörler (7 byte üstü UDS kesilmesi, `STP53` MS-CAN ve 29-bit hataları) yerine Türkiye araç parkının tamamını hem **Linux** hem **Windows** üzerinde güvenle kapsayan donanım seti:

### 2.1 Önerilen Ana Set ("Tam Kapsamlı TR Kiti" — Toplam ~\$95–150)

| Öncelik | Donanım / Kablo | Yaklaşık Fiyat | Eşleştiği Modül | Kapsadığı Araç / Neden Şart? |
| :-: | :--- | :---: | :--- | :--- |
| **H1** | **`OBDLink EX` (USB)** *veya* **`Vgate vLinker FS` (USB)** | \$55–65 / \$35–45 | `elm327.rs`, `serial.rs` | Ana kablolu adaptör. Büyük UDS tamponu (4 KB+), sıfır kablosuz kopma riski, **HS-CAN ↔ Ford MS-CAN (`STP53`) otomatik elektronik geçiş**, Fiat 29-bit (`18DA10F1`), Renault, VAG, Toyota, Hyundai/Kia. *(Opel/GM tek telli `SW-CAN` 33.3 kbps Pin 1 + Bluetooth da istenirse: **`OBDLink MX+`** ~\$115 veya **`vLinker MC+`** ~\$60.)* |
| **H2** | **`CANable 2.0 Pro` (İzoleli, STM32G4, `candleLight`/`gs_usb`)** + **OBD2 Y-Splitter Kablo** | \$25–35 + \$8 | `socketcan.rs` | Linux'ta sürücüsüz doğrudan **`can0` (`SocketCAN` + `CAN-FD`)**. Hem maksimum hızda doğrudan UDS konuşur hem de kapalı OEM rutinlerini (Fiat PROXI / Marelli `0x31`) başka bir cihazdan Y-splitter ile **1 kez dinleyip** veritabanımıza eklemeyi sağlar. |
| **H3** | **Fiat MultiECUScan Renkli Ara Kablo Seti (`A1` Yeşil, `A2` Kırmızı, `A3` Sarı — veya `A1–A6` tam set)** | \$15–20 | `oem_stellantis.rs`, `fiat_tr_extra.rs` | Fiat Egea/Tipo/Doblo/Fiorino/Linea/Punto düşük hızlı **B-CAN gövde/gösterge (`A3` Sarı)**, ABS/direksiyon (`A1` Yeşil) ve Airbag (`A2` Kırmızı) pin yönlendirmesi. |
| **H4** | **FCA `12+8` SGW Bypass Kablosu** *(+ opsiyonel Renault `16+32` SGW kablosu)* | \$10–15 | `adapter_doctor.rs`, `fiat_tr_extra.rs` | **2018+ Fiat Egea / Tipo / Doblo** araçlarda OBD soketinin arkasındaki SGW güvenlik duvarını fiziksel olarak bypass eder; arıza silme, servis sıfırlama ve PROXI erişimini açar *(hiçbir OBD adaptörü bunu tek başına soketten aşamaz)*. |
| **H5** | **BMW `ENET` Kablosu (OBD2 → RJ45 Ethernet)** | \$8–12 | `doip.rs`, `oem_bmw.rs` | Laptop Ethernet portundan doğrudan BMW F/G serisi ve yeni nesil VAG / Volvo / Mercedes **DoIP (ISO 13400)** bağlantısı. |
| **H6** | **Orijinal `FTDI FT232RL` Çipli VAG KKL 409.1 USB Kablo** *(Opsiyonel)* | \$10–12 | `kwp.rs`, `kwp1281.rs`, `kline_hal.rs` | 2004 öncesi eski VAG / Fiat K-Line (`10400` baud, 5-baud `KWP1281` bit-bang). *(`CH340` klon alınmamalı; gerçek `FT232RL` olmalı.)* |

### 2.2 Opsiyonel Profesyonel Atölye Alternatifi (Windows J2534)
- **Orijinal `Scanmatik 2 Pro` (`SM2 Pro`, ~\$350–450):** Windows **`j2534.rs`** + dahili elektronik pin multiplexer + **CAN + CAN-FD + DoIP + K-Line/L-Line**; ODIS/Xentry/Techstream/PCMflash ile aynı kablodan çalışır. *(Not: Eski **`Tactrix OpenPort 2.0` alınmamalıdır** — CAN-FD ve DoIP desteği yoktur.)*
- **Masaüstü (Bench) İlk Yazma Doğrulama Seti (Opsiyonel, ~\$30–60):** 12V akım sınırlı güç kaynağı + GODIAG GT100 / OBD2 breakout kutusu + ucuz bir çıkma ECU (ilk gerçek `0x2E` yazma/rollback testini araca takmadan kanıtlamak için).

---

## 3. WP12 Yazılım Mimarisi — 5 İzole Paralel Şerit

| Şerit / Dal | Worktree | Sahip Olduğu Dosyalar | Görev & Çıktı |
| :--- | :--- | :--- | :--- |
| `wp12-native-sqlite` (`feat/wp12-native-sqlite`) | `../wt-wp12-native-sqlite` | `crates/openlaunch-core/src/unified_db.rs` | `rusqlite` (`bundled` + `fts5`) ile `data/openlaunch_unified.sqlite` (177.963 kayıt) okuyucu: `UnifiedDb::open_read_only`, `lookup_dtc(code, brand)`, `search_fts(query, limit)` (`<1 ms`), `vehicle_summary(brand)`, `proxi_bytes()`, `routines_for(brand)`, `seedkeys_for(ecu)`, `wmi_lookup(vin)`. Her kayıtta `source`, `confidence` ve `vehicle_verified` (`false`) korunur; SQLite dosyası yoksa hata/panic yerine temiz `Option::None` / fallback döner. |
| `wp12-real-serial-kline` (`feat/wp12-real-serial-kline`) | `../wt-wp12-real-serial-kline` | `crates/openlaunch-core/src/serial.rs`, `crates/openlaunch-core/src/kline_hal.rs` | `serial.rs` içindeki `stty` + sonsuz-bloklu `File::read` yapısını **`serialport`** crate'i ile yenile (mevcut `SerialPort::open(path, baud)` imzasını koru + `open_with_timeout`, `set_dtr`, `set_rts`, `set_break`, `clear_break`, **`10400` baud** ve `list_diagnostic_ports()` USB VID/PID tarayıcı ekle). `kline_hal.rs` içinde K-Line **25 ms fast-init** (`KWP2000`) ve **5-baud (200 ms/bit) `KWP1281` init + `0x55` sync + keyword complement** donanım zamanlama katmanını ve mock/loopback birim testlerini yaz. |
| `wp12-write-backup-guard` (`feat/wp12-write-backup-guard`) | `../wt-wp12-write-backup-guard` | `crates/openlaunch-core/src/backup_guard.rs` | **Zorunlu `Read-Before-Write` Yedekleme & Geri Yükleme (`Rollback`) Kalkanı:** Herhangi bir `0x2E` (`WriteDataByIdentifier`) yazmasından önce hedef DID'i `0x22` ile okur, atomik JSON yedek dosyası (`<backup_dir>/<vin_or_brand>_ecu<idx>_did<hex>_<ts>.json`: önceki hex, yeni hex, FNV/SHA-256 özeti, marka, ECU ID, zaman damgası) yazar ve **ön-okuma veya disk yazımı başarısızsa tek bir `0x2E` byte'ı bile hatta göndermeden işlemi iptal eder!** Yazma sonrası `0x22` doğrulama (`verify_after_write`) ve yedek dosyasından tek komutla eski veriyi geri yükleyen `rollback_from_file` fonksiyonunu içerir. |
| `wp12-adapter-doctor` (`feat/wp12-adapter-doctor`) | `../wt-wp12-adapter-doctor` | `crates/openlaunch-core/src/adapter_doctor.rs` | **Bağlantı, Adaptör Sınıfı & `SGW`/`SFD`/Ara-Kablo Teşhis Motoru:** (1) Adaptör kimliği ve yetenek testi (`ATI`/`STI`/`STDI`, yanıt gecikmesi, >7 byte multi-frame tamponu, `STP53` Ford MS-CAN, `ATSP7`/`ATCP` Fiat 29-bit → `StnObdLink` / `VLinker` / `StandardElm` / `RestrictedClone` sınıflandırması), (2) **Güvenlik Duvarı (`SGW`/`SFD`) algılama** (`0x22` okuma çalışırken `0x10 0x03` / `0x27` / `0x14` / `0x31` isteklerinin `NRC 0x33` / `0x7F` / sessiz düşüş vermesi → FCA `12+8` SGW kablosu, Renault `16+32` SGW veya VAG `SFD` Türkçe rehber mesajı), (3) Marka/modül bazlı **fiziksel kablo rehberi** (Fiat B-CAN → Sarı `A3`, ABS → Yeşil `A1`, Airbag → Kırmızı `A2`, BMW F/G → `ENET`, eski VAG → `FTDI KKL`). |
| `wp12-proptest-crypto` (`feat/wp12-proptest-crypto`) | `../wt-wp12-proptest-crypto` | `crates/openlaunch-core/src/crypto_seedkey.rs`, `crates/openlaunch-core/tests/proptest_fuzz.rs` | (1) `crypto_seedkey.rs`: `aes` + `cmac` + `sha2` ile modern ECU `0x27` algoritmaları için NIST/RFC vektörleriyle doğrulanmış `aes128_ecb`, `aes128_cbc`, `aes128_cmac` ve `sha256_seed_key` yardımcıları. (2) `tests/proptest_fuzz.rs`: `proptest` ile `isotp` (klasik `0..4095` + CAN-FD `0..64` + rastgele parçalanma), `dbc`/`equation`/`wican_profiles` ölçekleme, `backup_guard` round-trip ve **tüm parser'lar** (`json`, `xml`, `odx`, `dbc`, `lbl`, `ddt4all_ecu`, `x431`, `elm327`, `doip`, `kwp`, `kwp1281`) üzerinde rastgele/bozuk girdiyle **`0 panic`** kanıtı. |

---

## 4. Seri Entegrasyon Fazı (Ana Orkestratör)

1. **Ön hazırlık (Ana Ajan, شeritler açılmadan önce `main`'de 1 kez):**
   - `crates/openlaunch-core/Cargo.toml` içine `rusqlite = { version = "0.32", features = ["bundled", "fts5"] }`, `serialport = "4"`, `aes = "0.8"`, `cmac = "0.7"`, `sha2 = "0.10"` ve `[dev-dependencies]` altına `proptest = "1"` ekle; `cargo test --workspace --locked` ile `Cargo.lock` dosyasını bir kez üretip commit et (böylece 5 paralel worktree **offline `--locked`** olarak çakışmasız derlenir!).
2. 5 paralel worktree dalını sırayla `main`'e merge et (`lib.rs` modül satırlarını koruyarak).
3. `crates/openlaunch-cli/src/main.rs` ve Web GUI entegrasyonunu yap:
   - `openlaunch-cli unified <sqlite_path> stats | search <q> [limit] | dtc <code> [brand] | vehicle <brand> | proxi | routines [brand] | seedkey <ecu>`
   - `dtc-code` ve `health` komutları (varsayılan `data/openlaunch_unified.sqlite` mevcutsa otomatik olarak, yoksa mevcut tablolarla) birleşik FTS5 açıklamasını + Türkçe çevirisini + `vehicle_verified: false` etiketini dönsün; Web GUI'ye `/api/unified/search?q=...` uç noktası eklensin (MCP salt-okunur whitelist dahil).
   - `openlaunch-cli ports` (takılı USB teşhis kablolarını VID/PID ile listeler) ve `openlaunch-cli doctor [brand]` (adaptör testi + `SGW`/`SFD` + renkli ara kablo rehberi).
   - `write-did` komutuna `--backup-dir <dir>` (varsayılan `backups/`) üzerinden `backup_guard` bağlansın ve `openlaunch-cli rollback <backup.json>` komutu eklensin (`SafetyMode::RealReadOnly` yine varsayılan olarak tüm gerçek yazmaları engellemeye devam eder!).
4. Doğrulama:
   - `cargo test --workspace --locked` (**`proptest`** dahil tüm birim + entegrasyon testleri yeşil)
   - `cargo clippy --workspace --locked --all-targets -- -D warnings` (0 uyarı)
   - `cargo build --workspace --release --locked`
   - Gerçek `data/openlaunch_unified.sqlite` üzerinde `openlaunch-cli unified` smoke testi (`<5 ms` yanıt) + `data/test_tools/.venv/bin/python tools/run_cross_tests.py` (**0 FAIL**).
5. Dokümantasyon & CI güncellemesi:
   - `AGENTS.md` §3 (`std-only` → kontrollü yüksek etkili crate politikası + `--locked` kuralı),
   - `PLAN.md` (§6 Donanım & Kablo Tedarik Backlog tablosu + §12.8 WP12 uygulama günlüğü),
   - `.github/workflows/ci.yml` (Linux için `libudev-dev` / `pkg-config` gerekiyorsa ekle veya `serialport` default-features=false ile udev'siz temiz derle — **Windows + Linux her iki OS derlemesi kesinlikle kırılmamalı!**),
   - `README.md` / `README.tr.md` güncelle; geçici `wt-wp12-*` worktree'lerini kaldır (`git push` yapma).

---

## 5. OpenCode için Hazır WP12 `/goal` Prompt'u (WP11 Bittikten Sonra Yapıştırılır)

```text
/goal WP12 gerçek araç üretim hazırlığı, yüksek etkili crate entegrasyonu (rusqlite, serialport, proptest, RustCrypto), zorunlu read-before-write yedekleme, adapter-doctor ve donanım/kablo backlog güncellemesini docs/WP12_PRODUCTION_AND_HARDWARE_PLAN.md planına göre tamamla.

Ön koşul: WP11 main üzerinde tamamlanmış, `git status` temiz ve hem `cargo test --workspace --locked` hem `data/test_tools/.venv/bin/python tools/run_cross_tests.py` yeşil olmalı; değilse dur ve bildir.

ADIM 0 — Bağımlılık kilitleme (seri, ana ajan `main` üzerinde, worktree açmadan önce):
- `crates/openlaunch-core/Cargo.toml` içine `docs/WP12_PRODUCTION_AND_HARDWARE_PLAN.md` §1 ve §4.1'deki bağımlılıkları ekle (`rusqlite` `bundled`+`fts5`, `serialport` — Linux CI'da `libudev` sistem paketi gerektirmemesi için `default-features = false` değerlendir ve USB VID/PID okumasını Linux `/sys/class/tty` + Windows `serialport` ile veya temiz derlenen ayarlarla çöz, `aes`, `cmac`, `sha2`; `[dev-dependencies]` altına `proptest`).
- `cargo test --workspace --locked` (ilk seferde `Cargo.lock` güncelleyerek `cargo test --workspace`) çalıştırıp tüm bağımlılıkların sorunsuz derlendiğini doğrula ve bu `Cargo.toml` + `Cargo.lock` temelini `main`'e commit et.

ADIM 1 — Paralel 5 izole şerit (ayrı `git worktree` ve ayrı dallarda subagent'lara paralel ver):
- Her worktree'de `ln -s /home/kemal/Desktop/openlaunch-tr/data data` oluştur; `CARGO_TARGET_DIR` paylaşma; tüm subagent'lar `--offline --locked` ile derlesin (yeni crate eklemesin).
- Dosya sahipliği (`docs/WP12_PRODUCTION_AND_HARDWARE_PLAN.md` §3):
  1) `wp12-native-sqlite` → YALNIZ `crates/openlaunch-core/src/unified_db.rs` (+ `lib.rs` 1 satır). `data/openlaunch_unified.sqlite` (177.963 kayıt) üzerinde `rusqlite` FTS5 `<1 ms` arama, DTC/DID/PROXI/rutin/seedkey/WMI sorguları, `source`+`confidence`+`vehicle_verified: false` koruma, dosya yoksa güvenli fallback.
  2) `wp12-real-serial-kline` → YALNIZ `crates/openlaunch-core/src/serial.rs` ve `crates/openlaunch-core/src/kline_hal.rs` (+ `lib.rs` 1 satır). `serialport` tabanlı timeout'lu seri port, `DTR`/`RTS`, `set_break`/`clear_break`, `10400` baud, otomatik USB port keşfi ve K-Line 25 ms fast-init (`KWP2000`) + 5-baud `KWP1281` init zamanlama katmanı (PTY/`ELM327-emulator` ile kırılmadığını doğrula).
  3) `wp12-write-backup-guard` → YALNIZ `crates/openlaunch-core/src/backup_guard.rs` (+ `lib.rs` 1 satır). Zorunlu `0x22` read-before-write atomik JSON yedek, ön-okuma başarısızsa `0x2E` iptali, yazma sonrası `0x22` readback doğrulaması ve `rollback_from_file`.
  4) `wp12-adapter-doctor` → YALNIZ `crates/openlaunch-core/src/adapter_doctor.rs` (+ `lib.rs` 1 satır). Adaptör sınıfı (`OBDLink/STN`, `vLinker`, `StandardElm`, `RestrictedClone`), `STP53` MS-CAN & 29-bit yetenek testi, `SGW`/`SFD` kilit tespiti ve Türkçe fiziksel kablo rehberi (FCA `12+8`, Fiat `A1`/`A2`/`A3` renkli kablolar, BMW `ENET`, `FTDI KKL`).
  5) `wp12-proptest-crypto` → YALNIZ `crates/openlaunch-core/src/crypto_seedkey.rs` (+ `lib.rs` 1 satır) ve `crates/openlaunch-core/tests/proptest_fuzz.rs`. RFC/NIST vektörlü `AES-128-ECB/CBC/CMAC` + `SHA-256` seed-key yardımcıları ve `isotp` + ölçekleme + tüm parser'lar için `proptest` `0 panic` test paketi.
- `main.rs`, `.github/workflows/ci.yml`, `PLAN.md`, `AGENTS.md`, `README*.md` dosyalarına subagent'lar DOKUNMAZ.

ADIM 2 — Seri entegrasyon ve doğrulama (ana ajan):
1. 5 dalı `main`'e merge et.
2. `crates/openlaunch-cli/src/main.rs` içine `unified`, `ports`, `doctor`, `rollback` alt komutlarını, `write-did --backup-dir` kalkanını, `dtc-code`/`health` otomatik SQLite zenginleştirmesini ve Web GUI `/api/unified/search` + MCP salt-okunur desteğini ekle (`SafetyMode::RealReadOnly` gerçek modda tüm yazmaları bloklamaya devam etsin!).
3. Doğrula:
   - `cargo test --workspace --offline --locked` (tüm birim + `proptest` testleri yeşil)
   - `cargo clippy --workspace --offline --locked --all-targets -- -D warnings` (0 uyarı)
   - `cargo build --workspace --release --offline --locked`
   - Gerçek `data/openlaunch_unified.sqlite` üzerinde `openlaunch-cli unified` smoke testleri + `data/test_tools/.venv/bin/python tools/run_cross_tests.py` (0 FAIL).
4. `AGENTS.md` (§3 yeni kontrollü crate kuralı), `PLAN.md` (`docs/WP12_PRODUCTION_AND_HARDWARE_PLAN.md` §2'deki Donanım & Kablo Tedarik Backlog tablosu + §12.8 WP12 uygulama günlüğü), `.github/workflows/ci.yml` (Linux + Windows derleme uyumluluğu ve yeni smoke testler; `--offline` olmayan CI ortamında `--locked` korunur) ve `README.md`/`README.tr.md` dosyalarını güncelle.
5. Geçici `wt-wp12-*` worktree'lerini kaldır ve tam özeti raporla (`git push` yapma).
```
