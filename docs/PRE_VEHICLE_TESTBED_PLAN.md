# WP11 — Kapsamlı Araç-Öncesi Test Ortamı, Bug Düzeltme ve Çapraz Doğrulama Planı

> **Amaç:** Gerçek bir araca ilk kez takmadan önce **sıfır gereksiz risk** almak için:
> 1. İlk bağımsız çapraz testte yakalanan **3 gerçek ISO uyumluluk hatasını** (`obd.rs`, `doip.rs`) düzeltmek,
> 2. `crates/openlaunch-core/src/` içindeki **tüm 69 modülün** protokol, parser, `seed-key` ve `SafetyMode::RealReadOnly` güvenlik kapılarını **bağımsız** simülatörler, uyumluluk test vektörleri, gerçek log tekrarları ve hata enjeksiyonuyla (`fault-injection`/fuzz) sınamak,
> 3. **Linux + Windows** CI eşliğini sağlamak ve **"İlk Gerçek Araç (Read-Only) Kontrol Kapısı"** kriterlerini netleştirmek.
>
> **Ön koşul:** WP10 (`docs/WP10_PARALLEL_PLAN.md`, `59f84f7` + `wt-wp10-unified-sqlite`) `main` üzerinde merge edilip yeşil olmalı.  
> **Kalıcı kurallar:** [`AGENTS.md`](../AGENTS.md) (`std-only` core, `vehicle_verified: false`, tek seferde eksiksiz tarama, `push` yok).

> **Güncel durum notu (WP13 sonrası, 2026-12-24):** Bu belge WP11 dönemine ait
> tarihsel plan ve sonuç kaydıdır; §1–§8'deki "std-only", test sayıları ve
> yalnız `RealReadOnly` güvenlik kapısı ifadeleri o dönemin durumunu anlatır.
> WP12 kontrollü crate politikasını (`rusqlite`, `serialport`, `aes`/`cmac`/
> `sha2`, dev `proptest`) getirdi. WP13 ise gerçek modları kademelendirdi:
> varsayılan `RealReadOnly` artık okuma servislerine ek olarak `0x10 0x01/0x03`
> okuma oturumlarına izin verir (`0x10 0x02` her gerçek kademede bloklu);
> `RealClearDtc` (`--allow-clear-dtc`) yalnız DTC siler ve zorunlu SHA-256
> ön-silme JSON yedeği yazar; `RealWrite` (`--allow-write`) read-before-write
> yedek kalkanı + PID `0x42` >= 11.8 V ve PID `0x0C` == 0 RPM (KOEO) ön
> kontrolü ister. `raw`/`obd-raw`/`macro` üzerinden `0x2E`/`0x14`/`04`
> bypass'ları blokludur. Gerçek moddaki her bağlantı otomatik kara kutu
> (`sessions/<tarih>_<vin>.jsonl` + `.candump`) yazar; markasız `auto` Auto-VIN
> (11/29-bit 500k → 250k/K-Line + 913 WMI + 398.670 VDS kuralı) ve Web/MCP
> desteği eklidir; `doctor` RealReadOnly'de `0x22` + `0x10 0x03` probe eder.
> Güncel doğrulama: `cargo test --workspace --offline --locked` **707 core +
> 31 proptest_fuzz + 62 CLI = 800 passed** (+1 ignored: CI `vcan_fiat29`);
> `tools/run_cross_tests.py` **61 PASS / 0 FAIL / 0 SKIP**;
> `tools/test_unified_sqlite.py` **277/277**; clippy `-D warnings` temiz,
> release build yeşil. Gerçek araç/donanım doğrulaması yoktur
> (`vehicle_verified:false`); Windows CI bu Linux ortamında koşulmadı. Ayrıntı:
> [`PLAN.md`](../PLAN.md) §12.8–§12.9.

---

## 1. İlk Canlı Çapraz Testte Yakalanan 3 Gerçek Protokol Hatası (ÖNCELİK 0)

`data/test_tools/run_cross_tests.py` çalıştırıldığında (**19 PASS, 3 FAIL**) kendi `MockTransport`'umuzun aylardır kaçırdığı **3 gerçek ISO hatası** ilk 10 saniyede yakalandı:

| # | Dosya / Satır | Hata | Neden Kendi Testlerimiz Kaçırdı? | Gerçek Arabadaki Etki |
| :-: | :--- | :--- | :--- | :--- |
| **1** | `crates/openlaunch-core/src/obd.rs:1028-1039` (`decode_dtc_list`) | Mode `0x03`/`0x07`/`0x0A` yanıtlarında **ISO 15765-4 / SAE J1979 CAN sayı byte'ı** (`[SID+0x40][count][DTC...]`, örn. **`7E8 02 43 00`**) desteklenmiyor. *(Oysa `obd.rs:1041` Mode `0x09` `split_info_records` bunu zaten destekliyor!)* | Kendi `MockTransport`'umuz sayı byte'ı göndermiyordu. `Ircama/ELM327-emulator` (`obd_message.py:114-133`) gerçek ECU gibi `43 00` dönünce `obd-dtc` patladı. | **0 DTC'li gerçek bir arabada** `obd-dtc` `"OBD DTC list has odd byte count (1)"` hatasıyla **çöküyor**; dolu DTC listelerinde de yanlış ayrıştırma riski var. |
| **2** | `crates/openlaunch-core/src/doip.rs:171-201` (istemci) & `406-410` (sunucu) | `RoutingActivationResponse` (`0x0006`) ISO 13400-2 Table 24'teki **9/13 byte** (`tester_la[0..2]` + `entity_la[2..4]` + `code[4]` + `reserved[5..9]` [+ `oem[9..13]`]) yerine standart dışı **7 byte** (`code = payload[2]`, 2-byte `entity LA` eksik!) gönderiyor/okuyor. Ayrıca istemci `activation_type = 0x01` (WWH-OBD) yolluyor (`0x00` default olmalı). | Hem istemcimiz hem sunucumuz aynı hatalı 7-byte formatta anlaşıyordu; `doipclient 1.3.0` `"unpack_from requires a buffer of at least 13 bytes ... actual buffer size is 7"` ile patladı. | **Gerçek BMW ENET / VAG / Volvo DoIP araçlarında** bağlantı anında reddedilir/hata verir. |
| **3** | `crates/openlaunch-core/src/doip.rs:388-392` (`serve_doip_one`) | TCP bağlantısı açılır açılmaz UDP 13400'e ait **`MSG_VEHICLE_ANNOUNCEMENT`** gönderiyor. | Kendi istemcimiz bunu sessizce atlıyordu; bağımsız `doipclient 1.3.0` `"Received unexpected DoIP message type <VehicleIdentificationRequest>. Ignoring"` uyarısı bastı. | Standart DoIP istemcileriyle uyumsuzluk / beklenmedik çerçeve. |

---

## 2. Çift Kontrol Sonrası Mevcut CI & Test Kör Noktaları

`.github/workflows/ci.yml` + `crates/openlaunch-core/src/` (69 `.rs` dosyası) denetimi:

1. **Kendi kendimize test:** `openlaunch-sim`, `openlaunch-can-sim`, `openlaunch-doip-sim` yalnız kendi `MockTransport`'umuza bağlı.
2. **Tek marka kapsama:** Linux `ci.yml` yalnız `renault` çalıştırıyor; diğer 9 marka (`fiat`, `ford`, `vag`, `hyundai`, `kia`, `toyota`, `opel`, `bmw`, `mercedes` — `dacia` ayrı marka ID değil) canlı `vcan0` / TCP testine girmiyor.
3. **29-bit extended ID (`18DA10F1` Fiat TR) & `0x7DF` çoklu-ECU & CAN-FD:** `elm327.rs` ve `socketcan.rs` içinde birim test var ama `ci.yml`'de 29-bit `vcan0` döngü testi veya çoklu-ECU yanıt/arbiter testi yok.
4. **Windows CI eşitsizliği (`build-windows`):**
   - Yalnız `brands`, `scan renault`, `seedkey sim 12345678` çalışıyor.
   - `openlaunch-sim.exe` (ELM327 TCP), `openlaunch-doip-sim.exe` (DoIP TCP), Web GUI loopback, `j2534.rs` (DLL mock) ve sanal COM (`com0com`) **hiç test edilmiyor**.
   - `openlaunch-can-sim.exe` derlenip Release'e konuyor ama SocketCAN Linux-only olduğu için Windows'ta çıkış kodu `2` ile sonlanıyor.
5. **Kötü niyetli / fault-injection / fuzz ECU yok:** Kopan `FlowControl`, kısa `CF`, `NRC 0x22/0x31/0x33/0x35/0x36/0x37/0x78` fırtınası, `S3` timeout, yazma ortasında kopma, bozuk `JSON`/`XML`/`ODX`/`DBC`/`.lbl` parser fuzz testleri yok.
6. **`SafetyMode::RealReadOnly` bypass denetimi eksik:** `uds.rs`, `kwp.rs`, `kwp1281.rs` üzerinde kapılar var; ancak `macro_runner.rs`, ham `obd-raw`, `doip.rs`, `socketcan.rs`, `j2534.rs`, `actuation.rs` üzerinden **hiçbir yazma (`0x2E`/`0x14`/`0x31`/`0x2F`/`0x04`)** komutunun gerçek salt-okunur modda sızmadığını kanıtlayan uçtan uca negatif test paketi yok.
7. **Lokaldeki hazır test vektörleri bağlı değil:**
   - **Zephyr ISO-TP conformance (18 `ZTEST` vakası):** `data/test_tools/conformance/zephyr-isotp-conformance/tests/subsys/canbus/isotp/conformance/src/main.c` (`test_send_sf`, `test_receive_sf`, `*_ext`, `*_fixed`, `*_data_blocks`, `*_timeouts`, `test_stmin`, `test_receiver_fc_errors`, `test_sender_fc_errors`, `test_canfd_mandatory_padding`, `test_canfd_rx_dl_validation`, `test_receive_cf_too_short`).
   - **`UnlockECUTests`:** `IC204Tests.cs` (16 çift) + `HyundaiSIMKTests.cs` (6 çift).
   - **VAG SA2 vektörleri:** `data/staged/seedkey_and_routines/vag-sa2-seed-key/tests/test_sa2_seed_key.py` + `vag-sa2go/sa2_test.go`.
   - **VAG KWP1281 / KWP2000 / EDC15 testleri:** `data/staged/seedkey_and_routines/vag-kw1281test/Tests/` (12 C# dosyası: `MarelliClusterTests.cs`, `VdoClusterTests.cs`, `Edc15ChecksumTests.cs`, `Lvl41AuthTests.cs`, `Kwp2000AddressingTests.cs`, `Kwp2000StaleBytesTests.cs`, `SensorValueTests.cs`).
8. **Gerçek log tekrarı (`replay`) henüz tek yönlü:** `vw-eup-obd-can-logs/*.asc` (22 dosya), `ford/abraham-dbc/data/*.candump` (3 dosya), `can-replay` (+ içindeki **`enet-replay`** ve **`tcp_replay`**!) henüz canlı test sunucusu olarak bağlanmadı.

---

## 3. Lokal İndirilen & Doğrulanan Test Pipeline Envanteri

### 3.1 Açık Kaynak Araçlar (`data/test_tools/`, gitignored, **`484 MB`**, **30/30 OK**)

| Klasör | İndirilen Repolar | Rolü / Kullanımı |
| :--- | :--- | :--- |
| `conformance/` | `zephyr-isotp-conformance` (13M sparse), `isotp-c` (212K) | **18 ISO 15765-2 `ZTEST` vakası** (`SF`/`FF`/`CF`/`FC`, 29-bit, CAN-FD `TX_DL` 32/64, padding, timeout) |
| `uds_emulators/` | `EcuBus-Pro` (341M), `python-udsoncan` (1.7M), `python-can-isotp` (976K), `xaloqi-testlab-core` (1.7M), `godocan` (1.2M), `udslib` (3.8M — `iso14229_server` + `run_integration_test.sh`), `iso14229` (7.3M) | Bağımsız UDS istemci↔sunucu çapraz testi (`vcan0` ve C/Python) |
| `elm_kline_doip/` | `ELM327-emulator` (1.5M), `obd-simulator` (224K), `Keyword-Protocol-2000` (1.3M), `KWP2000-CAN` (848K — **VW TP 2.0**), `pq-flasher` (208K), `doip-simulator` (228K — `0x3000`/`0x3010`/`0x3300`/`0x3301`), `python-doipclient` (348K), `chipsoft-doip` (19M), `pydiabas` (7.5M) | ELM327 TCP/PTY/BT RFCOMM/SLCAN/K-Line, KWP2000, VW TP 2.0, **çift yönlü DoIP**, BMW `.PRG` |
| `fuzz_replay/` | `gallia` (2.6M), `uds-server` (276K), `UDSim` (1.3M), `caringcaribou` (736K), `UDS-SHELL` (364K), `can-replay` (292K — **`can-replay` + `enet-replay` + `tcp_replay`**) | Kötü niyetli/bozuk ECU, UDS state-machine fuzzing, gerçek `candump`/ENET replay |
| `j2534_seedkey_win/` | `J2534-Sim` (332K), `Jester` (1.6M), `MVCI-J2534` (320K), `SecurityAccessQuery` (1.9M), `TOSUN-TSMaster` (22M), `FulcrumShim` (3.5M) | Windows J2534 mock DLL, 32/64-bit DLL testi, `GenerateKeyEx`, TSMaster belgeleri |

- **İzole Python 3.14.7 venv (`data/test_tools/.venv`):** `ELM327-emulator 4.0.0`, `python-can 4.7.0`, `can-isotp 2.0.7`, `udsoncan 1.26.1`, `doipclient 1.3.0`, `cantools 46.0.0`, `pyserial 3.5`, `pytest 9.2.0`, `obd 0.7.3`.
- **Host araçları:** `socat`, `node`/`npm`, `gcc`, `cmake`, `python3-venv`, `cargo`/`rustc`, **`vcan` / `can_raw` / `can` / `can_dev` kernel modülleri yüklü** (`360G` boş alan). Opsiyonel tek sistem paketi: `sudo pacman -S can-utils` (`candump`/`canplayer`).

### 3.2 Ticari / Freemium / Ücretsiz-Katman Ortamlar & Kapalı Sınırlar
- **`TSMaster` (TOSUN Technology — Windows, ücretsiz standart lisans):** En iyi ücretsiz Windows donanımsız ortam (Virtual Channels CAN/CAN-FD, RBS `.dbc`/`.arxml`, Python/C, sanal UDS sunucusu).
- **`PEAK-System PCAN-Virtual` (`https://www.peak-system.com/quick/DL-Driver-E` — Windows, sürücü ücretsiz):** Software-only sanal CAN kanalları (`PCAN-Explorer`/`PCAN-UDS` ücretli/trial).
- **`ZCANPRO` (ZLG — Windows, ücretsiz):** Çevrimdışı DBC/teşhis analizi.
- **`Vector CANoe` Demo Mode (Windows, kayıtlı ücretsiz):** Yalnız hazır örnek ağlar (`Vector Virtual`); özel proje ücretli.
- **`ECUmulator Studio` (`cansole.dev`):** **€499 ücretli** (indirilmedi).
- **`VCTool` (`vctool.app`), `UCAN Studio` (Alefbits), `CanEasy`:** Ticari (Windows).
- **Tekrar aranmayacak kapalı sonuçlar:**
  - Tarayıcı/OEM demo modları (`MultiECUScan Ctrl+F10`, `AlfaOBD Demo` 15 dk, `FORScan Demo`, `Delphi DS150E Help→DEMO`, `Launch X431 DEMO`) **dışarıya sanal COM/CAN portu açmaz** (`openlaunch-cli` bağlanamaz).
  - Kurumsal SIL (`dSPACE VEOS`, `Synopsys Silver`, `ETAS COSYM`, `ecu.test`, `Softing DTS`, `Vehicle Spy`) halka açık ücretsiz deneme sunmaz.
  - PowerPC (`EDC16`) ve kapalı **Magneti Marelli** (`MJD6F3/8F/9DF`) için açık QEMU/Renode imajı yoktur *(TriCore Simos18/EDC17 için `bri3d/qemu` & `EFS-OpenSource/qemu-tricore-patches` vardır)*.

### 3.3 `run_cross_tests.py` Çalıştırma Özetleri (`last_cross_test_report.json`)
- **İlk çalıştırma (WP11 öncesi, 19 PASS / 3 FAIL):** **10/10 marka** `openlaunch-sim` + `read-vin` (`renault, fiat, ford, vag, hyundai, kia, toyota, opel, bmw, mercedes`), `ELM327-emulator` TCP (`obd-status`, `obd-info` `WP0ZZZ99ZTS390000`, `obd-raw 010C`), `ELM327-emulator` PTY (`/dev/pts/12`: `obd-raw 0100`), VW e-Up! (`22` `.asc`, örneklenen `50.000` mesaj, `21` ext ID) & Ford (`3` `.candump`, `242` mesaj). Kalan 3 FAIL §1'deki `obd.rs` (1) ve `doip.rs` (2) hatalarıydı.
- **WP11 sonrası (repo içi `tools/run_cross_tests.py`, 2026-12-24):** **61 PASS, 0 FAIL, 0 SKIP (61 checks), exit 0** (opsiyonel araçlar yerel `data/test_tools` altına kurulu; eksiklerse otomatik `SKIP`). 10 marka `read-vin`+`obd-status`; `ELM327-emulator 4.0.0` TCP+PTY hem 0-DTC (`43 00`) hem dolu DTC (`P0143/P0196/P0234/P0420` stored, `P0300` pending, `P0420` permanent + multi-frame); çift yönlü DoIP (`doipclient 1.3.0` ↔ `openlaunch-doip-sim` Table 24 9-byte/activation `0x00`/announcement uyarısı yok VE `openlaunch-cli --doip` ↔ `doip-simulator`); `tools/replay_ecu.py` VW e-Up `.asc` 22 dosya (11 gerçek + 11 Git-LFS pointer, 463.321 mesaj/73 ID), Ford `.candump` 3/3 (242 mesaj), Fiat TR 29-bit (`0x18DA10F1`/`0x18DAF110`, 154 DID) deterministik + `--selftest`. **Opsiyonel araç cross-test'leri (artık SKIP değil, PASS):** `xaloqi-tester 1.7.0` UdsTester ↔ `openlaunch-can-sim` via `vcan0` (VIN + TesterPresent), `udslib iso14229_server` ↔ `openlaunch-cli raw` (3E00→7E00, 22F190→NRC 0x11), `gallia 2.2.0` DoIP VIN ↔ `openlaunch-doip-sim`, `can-replay` ↔ `openlaunch-cli raw`, `can-utils candump/canplayer` (yakalama+replay). `vcan0` testleri `unshare -Urn` ile root'suz koşar; taze ortamda araç yoksa `SKIP` yazılır.

---

## 4. Dürüst Güven Matrisi (Testler Yeşil Olduğunda Ne Kadar Eminiz?)

| Katman | WP11 Sonrası Gerçek Güven | Gerçek Araca Bağlanmadan Önce Şart |
| :--- | :---: | :--- |
| Kendi protokol & güvenlik kodumuz (`ELM327`, `ISO-TP`, 11/29-bit, `CAN-FD`, `UDS`, `DoIP`, `KWP`, `J2534`, `SafetyMode::RealReadOnly`) | **~%95–99** | 3 gerçek bug kapalı + tüm `run_cross_tests.py` (çift yönlü) yeşil + fault-injection/bypass testleri yeşil |
| Test vektörü olan `0x27` Seed→Key (`IC204`, `HyundaiSIMK`, `VAG SA2`, `EDC15 Lvl41`) | **~%99–100** *(o SW sürümü için)* | Tüm vektör testleri bit-for-bit yeşil — **sağlandı:** IC204 16/16, HyundaiSIMK 6/6, SA2 4/4, EDC15 Lvl41 40/40 |
| Salt-okunur DTC / DBC / resmi OEM kılavuz verileri | **~%80–95** *(araç riski: **%0**)* | `RealReadOnly` kapısı doğrulanmış |
| Forum / topluluk kaynaklı **yazma/kodlama** byte'ları (`Fiat PROXI`, `PQ25`, `MJD`) | **~%40–70** | **Yazmadan önce** bench ECU veya gerçek araçta tam `read-before-write` yedek zorunlu (`vehicle_verified: false` kalır!) |
| Kapalı / SGW / SFD / olmayan veriler (`Egea 356` tam 0..235 PROXI, `MJD` `0x31`, Chery/TOGG) | **%0** | Yalnız gerçek donanım / Y-splitter loglamasıyla eklenir |

---

## 5. "İlk Gerçek Araca Bağlanmaya Hazırız" Kontrol Kapısı (4 Zorunlu Şart)

1. **Öncelik 0 bug'lar kapalı:** `obd.rs` (0-DTC ve dolu-DTC `count` byte), `doip.rs` (`RoutingActivationResponse` 9/13 byte + `activation_type=0x00` + TCP unsolicited announcement yok).
2. **Çift yönlü bağımsız çapraz testler yeşil:**
   - `openlaunch-cli` ↔ `ELM327-emulator` TCP + PTY (**hem 0-DTC hem enjekte edilmiş dolu DTC** `['0143','0196','0234']` + multi-frame!)
   - `doipclient 1.3.0` ↔ `openlaunch-doip-sim` **VE** `openlaunch-cli --doip` ↔ `TonsenWei/doip-simulator`!
   - Linux `vcan0`: **10 marka** + **29-bit Fiat (`18DA10F1`/`18DAF110`)** + CAN-FD (`mtu 72`).
   - Windows CI: `openlaunch-sim.exe` (ELM327 TCP) + `openlaunch-doip-sim.exe` (DoIP TCP) + `openlaunch-can-sim.exe` Linux-only düzeltmesi.
3. **Negatif / Güvenlik Kapısı %100 yeşil:** `SafetyMode::RealReadOnly` altındayken `uds`, `kwp`, `kwp1281`, `macro_runner`, `obd-raw`, `doip`, `actuation` üzerinden **tek bir yazma (`0x2E`/`0x14`/`0x31`/`0x2F`/`0x04`)** çerçevesi bile hatta çıkmaz; `fault_sim` altında uygulama **çökmez (`panic` = 0)** ve zaman aşımında güvenli kapanır.
4. **İlk gerçek araç protokolü:** İlk bağlantı **HER ZAMAN `SafetyMode::RealReadOnly`** + kayıt (`logging`) ile yapılır; yazma/PROXI/rutin denemesi yalnız yedek (`read-before-write`) + düşük riskli masaüstü (bench) ECU veya bilinçli onaylı test aracında yapılır.

---

## 6. WP11 Paralel Uygulama Planı (4 İzole Şerit + Seri Entegrasyon)

| Şerit / Dal | Sahip Olduğu Dosyalar | Görev |
| :--- | :--- | :--- |
| `wp11-proto-fixes` *(Öncelik 0)* | `crates/openlaunch-core/src/obd.rs`, `crates/openlaunch-core/src/doip.rs` | §1'deki **3 gerçek ISO hatasını** düzelt (`obd.rs` CAN DTC count byte — 0/1/N DTC + multi-frame, `doip.rs` 9/13 byte Table 24 + `activation_type=0x00` + unsolicited TCP announcement kaldır) + birim regresyon testleri. |
| `wp11-fault-sim` | `crates/openlaunch-core/src/fault_sim.rs` (+ `lib.rs` 1 satır) | Malformed ISO-TP, kısa `CF`, düşen `FlowControl`, `NRC 0x22/0x31/0x33/0x35/0x36/0x37/0x78` fırtınası, `S3` timeout, yazma ortasında kopma, **29-bit Fiat (`18DA10F1`/`18DAF110`)**, **`0x7DF` çoklu-ECU yanıtı**, **`SafetyMode::RealReadOnly` bypass negatif testleri** (`macro_runner`/`obd-raw`/`doip`/`actuation`/`kwp`/`kwp1281`). |
| `wp11-vectors` | `crates/openlaunch-core/src/conformance_vectors.rs` (+ `lib.rs` 1 satır) | **Zephyr'in 18 ISO 15765-2 `ZTEST` vakasından** çekilen vektörler (`isotp.rs` doğrulaması: SF/FF/CF/FC, 29-bit fixed, ext, BS/STmin, CAN-FD `TX_DL` 32/64 + padding + `RX_DL`, kısa CF) + **`UnlockECUTests`** (`IC204` 16 + `HyundaiSIMK` 6) + **`vag-sa2` vektörleri** + **`vag-kw1281test` (EDC15/KWP2000)** + parser sınır/malformed regresyon testleri (`odx`, `dbc`, `ddt4all_ecu`, `lbl`, `xml`, `json`). |
| `wp11-cross-pipeline` | `tools/run_cross_tests.py` + `tools/replay_ecu.py` | `data/test_tools/run_cross_tests.py`'yi repo içine temiz şekilde taşıyıp genişlet: (a) 10 marka `openlaunch-sim`, (b) `ELM327-emulator` TCP + PTY (**hem 0-DTC hem enjekte edilmiş `DTC_STORED`/`DTC_PENDING`/`DTC_PERMANENT`!**), (c) **çift yönlü DoIP** (`doipclient 1.3.0` ↔ `openlaunch-doip-sim` VE `openlaunch-cli --doip` ↔ `doip-simulator`), (d) **`replay_ecu.py`** (`vw-eup .asc` + `ford .candump` + `fiat_tr` 29-bit JSON profili), (e) opsiyonel `xaloqi`/`udslib`/`gallia`/`can-replay` kancaları (kurulu değilse açıkça `SKIP`). |
| *Seri (Ana Ajan)* | `.github/workflows/ci.yml`, `PLAN.md`, `README.md` | 4 dalı merge et; **Linux CI** (`10 marka` + `29-bit Fiat` `vcan0` + `CAN-FD` + `socat` PTY) + **Windows CI** (`openlaunch-sim.exe` ELM327 TCP + `openlaunch-doip-sim.exe` DoIP TCP loopback + `openlaunch-can-sim.exe` Linux-only notu/düzeltmesi) ekle; `cargo test --workspace --offline --locked`, `clippy -D warnings`, `release` build ve `tools/run_cross_tests.py` yeşil yap. |

---

## 7. OpenCode için Hazır WP11 `/goal` Prompt'u

```text
/goal WP11 araç-öncesi doğrulama, 3 gerçek ISO bug düzeltmesi ve çapraz test pipeline'ını docs/PRE_VEHICLE_TESTBED_PLAN.md ve AGENTS.md kurallarına göre tamamla.

Ön koşul: WP10 main üzerinde tamamlanmış (`7690a9d`+, 492 core + 57 CLI + `tools/test_unified_sqlite.py` yeşil), `git status` temiz ve `cargo test --workspace --offline --locked` yeşil olmalı; değilse dur ve bildir.

Paralel çalıştırma kuralları:
- `docs/PRE_VEHICLE_TESTBED_PLAN.md` §6'daki 4 izole şeridi (wp11-proto-fixes, wp11-fault-sim, wp11-vectors, wp11-cross-pipeline) ayrı `git worktree` ve ayrı dallarda subagent'lara paralel ver.
- Her worktree'de `ln -s /home/kemal/Desktop/openlaunch-tr/data data` oluştur; `CARGO_TARGET_DIR` paylaşma.
- `openlaunch-core` `std-only` kalır; yeni crate ekleme, ağ indirmesi yapma, `git push` yapma.
- `data/test_tools/` altında 30 açık kaynak repo (`484 MB`) ve `data/test_tools/.venv` (ELM327-emulator 4.0.0, python-can 4.7.0, can-isotp 2.0.7, udsoncan 1.26.1, doipclient 1.3.0, cantools 46.0.0, pyserial, pytest) hazırdır.
- Dosya sahipliği:
  - `wp11-proto-fixes`: YALNIZ `crates/openlaunch-core/src/obd.rs` ve `crates/openlaunch-core/src/doip.rs`.
    1) `obd.rs` (`decode_dtc_list`): ISO 15765-4 CAN Mode 0x03/0x07/0x0A sayı byte'ını (`7E8 02 43 00` → 0 DTC, `count + 2*N`) destekle (sayı bytesız legacy biçimi de koru; 0/1/N DTC ve multi-frame testleri ekle).
    2) `doip.rs`: `RoutingActivationResponse` (`0x0006`) paketini hem istemci hem sunucuda ISO 13400-2 Table 24'e uygun 9/13 byte yap (`tester_la[0..2]` + `entity_la[2..4]` + `code[4]` + `reserved[5..9]` [+ optional `oem[9..13]`]); istemci `activation_type`'ı `0x00` gönder.
    3) `doip.rs` (`serve_doip_one`): TCP connect üzerinde unsolicited `MSG_VEHICLE_ANNOUNCEMENT` (UDP 13400'e ait) gönderme.
  - `wp11-fault-sim`: YALNIZ `crates/openlaunch-core/src/fault_sim.rs` (+ `lib.rs` 1 satır `pub mod fault_sim;`). Malformed ISO-TP, kısa CF, düşen FC, NRC fırtınası, S3 timeout, yazma ortasında kopma, 29-bit Fiat (`18DA10F1`/`18DAF110`), `0x7DF` çoklu-ECU ve `SafetyMode::RealReadOnly` bypass negatif testleri (`uds`/`kwp`/`kwp1281`/`macro_runner`/`obd-raw`/`doip`/`actuation`).
  - `wp11-vectors`: YALNIZ `crates/openlaunch-core/src/conformance_vectors.rs` (+ `lib.rs` 1 satır `pub mod conformance_vectors;`). Zephyr ISO-TP `main.c` 18 `ZTEST` vakasından vektörler + `UnlockECUTests` (`IC204` 16, `HyundaiSIMK` 6) + `vag-sa2` + `vag-kw1281test` (EDC15/KWP2000) + parser boundary/malformed testleri (`odx`, `dbc`, `ddt4all_ecu`, `lbl`, `xml`, `json`).
  - `wp11-cross-pipeline`: YALNIZ `tools/run_cross_tests.py` ve `tools/replay_ecu.py` (Python). 10 marka `openlaunch-sim`, `ELM327-emulator` TCP + PTY (**0-DTC VE dolu DTC senaryosu**!), çift yönlü DoIP (`doipclient 1.3.0` ↔ `openlaunch-doip-sim` VE `openlaunch-cli --doip` ↔ `data/test_tools/elm_kline_doip/doip-simulator`), `.asc`/`.candump` + `fiat_tr` 29-bit replay.
- `main.rs`, `.github/workflows/ci.yml`, `PLAN.md`, `AGENTS.md` dosyalarına subagent'lar DOKUNMAZ.

Entegrasyon (seri, ana ajan):
1. 4 dalı `main`'e merge et (`lib.rs` satırlarını koruyarak).
2. `cargo test --workspace --offline --locked`, `cargo clippy --workspace --offline --locked --all-targets -- -D warnings` ve `cargo build --workspace --release --offline --locked` yeşil yap.
3. `data/test_tools/.venv/bin/python tools/run_cross_tests.py` çalıştır (0 FAIL olmalı; SKIP olan opsiyonel dış araçları açıkça yaz).
4. `.github/workflows/ci.yml` güncelle: Linux'a 10 marka + 29-bit Fiat `vcan0` + CAN-FD + `socat` PTY smoke; Windows'a `openlaunch-sim.exe` (ELM327 TCP) + `openlaunch-doip-sim.exe` (DoIP TCP) loopback ekle ve `openlaunch-can-sim.exe`'nin Windows'ta Linux-only olduğunu dokümante et/düzelt.
5. `PLAN.md` ve `docs/PRE_VEHICLE_TESTBED_PLAN.md` güncelle; geçici `wt-wp11-*` worktree'lerini kaldır; commit özetini, düzeltilen 3 bug'ı, geçen/kalan/SKIP test sayılarını ve dürüst güven matrisini raporla (`vehicle_verified: false` korunur; `git push` yapma).
```


---

## 8. WP11 Sonuç Kaydı (2026-12-24 — ✅ tamamlandı)

4 izole şerit ayrı `git worktree` + dallarda tamamlanıp `main`'e merge edildi, geçici `wt-wp11-*` worktree'leri kaldırıldı (`git push` yapılmadı):

| Şerit | Commit | Sonuç |
| :--- | :---: | :--- |
| `wp11-proto-fixes` | `24b91b8` | 3 gerçek ISO hatası kapandı: `obd.rs` count-byte (0/1/N + multi-frame + legacy), `doip.rs` Table 24 9/13-byte + `activation_type=0x00` + TCP announcement kaldırıldı; 9 regresyon testi. |
| `wp11-fault-sim` | `2c4cfdc` | `fault_sim.rs`: 45 offline test (malformed ISO-TP, kısa CF, FC hataları, NRC fırtınası, S3 timeout, yazma ortasında kopma, 29-bit Fiat, `0x7DF` çoklu-ECU, `RealReadOnly` bypass negatifleri). |
| `wp11-vectors` | `7ffcfcd` → `3a127e0` | Zephyr **18/18 aktif** (16 vektör + 2 timeout `TimedSender`/`TimedReassembler` enjekte ms saatiyle); HyundaiSIMK 6/6; SA2 4/4; **IC204 portu + 16/16 bit-for-bit**; EDC15 Lvl41 40/40; EDC15 checksum 12/12 (C166 decoder + shared-tail); KWP2000 addressing 4/4 + stale-byte 1/1 + `SensorValue` tüm satırlar; parser 7/7. |
| `wp11-cross-pipeline` | `c7767b7` + hook tamamlama | `tools/run_cross_tests.py` + `tools/replay_ecu.py`: **61 PASS / 0 FAIL / 0 SKIP** (yerel); 10 marka, ELM327-emulator TCP+PTY (0-DTC + dolu DTC + multi-frame), çift yönlü DoIP, `.asc`/`.candump`/Fiat 29-bit replay + 6 opsiyonel araç gerçek cross-test. |
| Seri entegrasyon | current `main` | `.github/workflows/ci.yml`: Linux 10 marka `vcan0` + CAN-FD + 29-bit Fiat `vcan_fiat29` testi + `socat` PTY; Windows ELM327/DoIP TCP loopback + `openlaunch-can-sim.exe` Linux-only doğrulaması. |

**Kanıtlanan doğrulama:**
- `cargo test --workspace --offline --locked` → **599 core + 57 CLI passed, 0 failed** (+1 CLI ignored CI `vcan0` testi).
- `cargo clippy --workspace --offline --locked --all-targets -- -D warnings` → temiz; `cargo build --workspace --release --offline --locked` → yeşil.
- `data/test_tools/.venv/bin/python tools/run_cross_tests.py` → **61 PASS, 0 FAIL, 0 SKIP (61 checks)**.
- `python3 tools/replay_ecu.py --selftest` ve deterministik replay çıktısı doğrulandı (`replay-deterministic` sha eşit).

**Dürüst güven matrisi — WP11 sonrası durum:**
- Protokol/ISO (3 bug + cross pipeline): **yüksek güven** — bağımsız `ELM327-emulator` TCP+PTY ve `doipclient 1.3.0` çift yönlü testler yeşil; gerçek araçta hâlâ `vehicle_verified: false`.
- Güvenlik (`RealReadOnly`): **yüksek güven** — `fault_sim` 45 testiyle 256 SID + tüm yardımcı yollar hatta yazma çerçevesi çıkarmadı.
- Seed-key & KWP1281: **IC204 16/16, HyundaiSIMK 6/6, SA2 4/4, EDC15 Lvl41 40/40** bit-for-bit yeşil; Zephyr 18/18 aktif (2 timeout enjekte saatle); KWP2000 addressing/stale + SensorValue tüm satırlar + EDC15 checksum 12/12; `vag_cluster.rs` ile Marelli/VDO SKC, VDO key-finder 3/3 + 244 unlock code, `DumpMixedContent` 10/10, `FindAndParsePartNumber` 5/5. Kalan tek eksik: late-PD checksum sürücüsü.
- OEM/forum verisi: `vehicle_verified: false` korunur; PROXI/Marelli/forum kaynaklı yazma byte'ları **~%40–70** güven, yedeksiz yazma yok.
- Kalan açık sınır: late-PD checksum sürücüsü (golden vektör yok); opsiyonel araç hook'ları taze ortamda araç yoksa SKIP; Windows CI adımlarının gerçek CI koşusu; fiziksel araç/donanım doğrulaması yok (`vehicle_verified: false`).
