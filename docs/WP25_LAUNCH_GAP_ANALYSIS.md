# OpenLaunch TR vs. Launch X431 / Autel MaxiSys / VCDS / MultiECUScan — Mühendislik Boşluk Analizi & Yol Haritası (WP26–WP28)

> **Tarih:** 2026-12-27  
> **Baz Durum (`main` + paralel WP25):** `1.65 GB` unified SQLite (`1.310.103` satır: `333K` DTC, `571K` DID/PID, `89.6K` PROXI/kodlama, `63.8K` ECU, `85.7K` routine, `55.8K` CAN mesajı, `42.6K` TR çeviri), `1.000` Rust testi, `92/92` cross testi (`0 SKIP`), `33.887` `file_ledger` (`0` unaccounted), `WP25` ile eklenen `ecu_topology`, `scan --from-db`, `live-db`.  
> **Dürüstlük Notu:** Bu belge doğrudan kaynak kod incelemesine (`crates/openlaunch-core/src/`, `crates/openlaunch-cli/src/main.rs`, `docs/WP21_HARDWARE_TEST_PLAYBOOK.md`, `docs/WP25_DB_DRIVEN_SCANNER_PLAN.md`) dayanır. Bugün itibarıyla SQLite'daki **1.310.103 kaydın tamamı `vehicle_verified: false`** durumundadır; gerçek araç/bench donanım kanıtı henüz yoktur.

---

## 0. Özet Teşhis (Brutally Honest Verdict)

OpenLaunch TR bugün **dünya standartlarında bir çevrimdışı otomotiv bilgi bankası ve güvenli protokol motoru** haline geldi. `1.65 GB` doğrulanmış envanter, `0 panic` fuzzed ISO-TP/UDS/OBD/KWP/TP2.0/DoIP/SLCAN/J2534 yığını ve katı `--mode real` güvenlik kapıları çoğu açık kaynak projede yoktur.

**Ancak Türkiye'de bir oto elektrik/mekanik servisinde veya ileri düzey kullanıcı garajında bir Launch X431 / Autel MaxiSys / VCDS / MultiECUScan'in yerini hâlâ alamaz.** Bunun 7 somut, kodla kanıtlı mühendislik sebebi var:

1. **Veri var, kök-neden korelasyonu yok:** UDS `0x19 0x04` (DTC snapshot) OEM DID'lerini SQLite'daki `571K` DID kataloğuyla çözmüyor; "arıza anındaki donuk kare vs. şu anki canlı veri" yan yana delta görünümü ve tetiklemeli uçuş kaydedici (flight recorder) yok.
2. **Servis sıfırlama / özel fonksiyonların tamamı simülatör placeholder'ı:** `functions.rs` içindeki 16 servis fonksiyonunun (`oil-reset`, `dpf-regen`, `epb-retract`, `battery-registration`, `injector-coding` vb.) tamamı `crate::sim::ROUTINE_*` sahte rutin ID'lerini kullanıyor ve gerçek araçta (`--mode real` ve hatta `--allow-write`) tamamen bloklu.
3. **Web UI hâlâ geliştirici JSON konsolu:** `main.rs` içindeki gömülü UI ham JSON döküyor; Launch/Autel'in temel iş akışı olan **renkli Çoklu-ECU Topoloji Ağacı** (HS-CAN / MS-CAN / B-CAN / DoIP / K-Line bazlı), çok kanallı canlı grafik/osiloskop ve **Ön-Tarama / Son-Tarama Türkçe Müşteri PDF/HTML Raporu** yok.
4. **2020+ araçların CAN-FD ve DoIP gerçekliği eksik:** `socketcan.rs` yalnızca Linux'ta CAN-FD yapıyor (Windows'ta `slcan.rs`, `elm327.rs`/STN22xx ve `j2534.rs` v04.04 CAN-FD desteklemiyor). `doip.rs` ise UDP araç keşfi (`0x0001`–`0x0004`), gerçek OEM mantıksal adresleri, Alive Check (`0x0007/0x0008`), DoIP v3 TLS ve BMW F/G serisi ENET **HSFZ** (TCP `6801`) protokolünden yoksun.
5. **SGW / SFD algılama tarayıcıya bağlı değil:** `adapter_doctor.rs` içinde kaliteli bir `detect_security_gate()` ve Türkçe kablo rehberi (`12+8` FCA, `16+32` Renault/Dacia, VAG SFD uyarısı) var, fakat `scan --from-db` veya `health --from-db` sırasında otomatik tetiklenmiyor.
6. **Gerçek araç kanıtını `vehicle_verified: true` yapan boru hattı yok:** `verify-session` yalnızca mevcut `.jsonl` dosyasını salt-okunur özetleyip `"vehicle_verified": false` basıyor. İlk gerçek araç bağlandığında elde edilen kanıt SQLite'a/overlay'e kalıcı olarak terfi ettirilemiyor.
7. **Garajda tek tık kurulum ve USB tak-çalıştır yok:** Windows 10/11 veya Linux'ta port/J2534 tarayıp adaptör tipini (ELM/STN vs. SLCAN vs. FTDI KKL vs. J2534) otomatik bulan, FTDI `16 ms` latency timer uyarısı veren, `SerialKwpLink` `strict_timing: true` OS-jitter tuzağını aşan ve tek tıkla tarayıcıyı açan taşınabilir paket yok.

---

## 1. Gerçek Atölyede Launch X431 / Autel / VCDS / MultiECUScan Ne Yapıyor, OpenLaunch TR Hâlâ Ne Yapamıyor?

| Atölye Yeteneği | OpenLaunch TR (WP25 Sonrası Mevcut Durum) | Launch X431 / Autel / VCDS / MultiECUScan Gerçeği | Somut Kod Boşluğu |
|---|---|---|---|
| **1. Freeze-Frame + Canlı Veri Korelasyonu** | `obd.rs` Mode `02` (`obd-freeze`) ve `uds.rs` `0x19 0x04/0x06` okuyor; `health.rs` JSON/HTML'e ekliyor; `correlate.rs` iki offline log arasında Pearson hesaplıyor. | Arıza anındaki OEM snapshot DID'lerini (rail basıncı, DPF fark basıncı, km, tekrar sayısı, akü voltajı) anında çözümler; **Arıza Anı vs. Şu An** delta tablosu gösterir; aralıklı arızalar için 30 sn öncesi/sonrası **tetiklemeli kayıt (Flight Recorder)** tutar. | `health.rs::snapshot_json` yalnızca OBD-stili `snapshot_entries()` çözüyor, OEM DID'leri ham hex kalıyor (`571K` SQLite DID tablosuna bağlı değil). Canlı-vs-Snapshot delta ve ring-buffer tetikleyici yok. |
| **2. Servis Sıfırlama & Rehberli Bakım Sihirbazları** | `functions.rs` 16 fonksiyon listeliyor (`oil-reset`, `dpf-regen`, `epb-retract`, `epb-calibration`, `battery-registration`, `steering-angle-calibration`, `injector-coding`, `throttle-relearn`, `abs-brake-bleed`, `tpms-reset`, `gearbox-adaptation`). | Türkiye atölye gelirinin ~%70'i bu menüden gelir. Her marka için gerçek ECU adresi, gerçek DID/Routine/Adaptation dizisi, canlı ön-koşul kontrolü (KOEO, voltaj, sıcaklık, el freni) ve işlem öncesi otomatik yedekleme ile çalışır. | `functions.rs`'deki 16 fonksiyonun **tamamı `crate::sim::ROUTINE_*` sahte ID'li** ve tüm gerçek modlarda (`RealReadOnly`, `RealClearDtc`, `RealWrite`) bloklu. `uds.rs` `0x31`/`0x2F`'yi yedeksiz blokluyor; marka-gerçekli ön-koşullu sihirbaz katmanı yok. |
| **3. Çoklu-ECU Topoloji Ağacı & Canlı Grafik UI** | `main.rs` (`WEB_HTML`) tek sayfalık ham JSON çıktısı + DB arama tablosu + basit tek grafik sunuyor. WP25 ile `/api/unified/topology`, `scan --from-db` ve `live-db` butonları ekleniyor. | Gateway merkezli, hat bazlı (**HS-CAN / MS-CAN / B-CAN / DoIP / K-Line**) **renkli modül ağacı** (Yeşil=Temiz, Kırmızı=Aktif DTC, Sarı=Bekleyen DTC, Gri=Yok, Kilit=SGW/SFD). Modüle tıklayınca DTC+Snapshot+Canlı Veri açılır; 4–8 kanal canlı grafik ve **Ön/Son Tarama Müşteri Raporu** üretilir. | Görsel topoloji ağacı yok, ECU tıklamalı drill-down yok, çok kanallı canlı osiloskop (min/max/avg + CSV) yok, atölye müşteri teslimi için Ön-Tarama vs. Son-Tarama diff PDF/HTML şablonu yok. |
| **4. CAN-FD, DoIP & K-Line Gerçek Donanım Uç Durumları** | `isotp.rs` ve Linux `socketcan.rs` (`CAN_RAW_FD_FRAMES`) 64B CAN-FD destekliyor. `doip.rs` temel ISO 13400-2 v2 TCP (`0x0005/0x0006` + `0x8001/0x8002`) yapıyor. `kwp.rs`/`kline_hal.rs` KWP2000 & KWP1281 yapıyor. | 2020+ araçlar CAN-FD (GM/Ford/VAG/HKMC/Stellantis) ve DoIP/ENET (VAG MQB-Evo/MEB, BMW F/G, MB W206/W223) kullanır. Windows'ta J2534-2 veya STN22xx/CANable-FD ile çalışır. K-Line araçlarda OS zamanlama kaymasına toleranslıdır. | (a) Windows CAN-FD yok (`slcan.rs` 8B, `elm327.rs` STN22xx FD yok, `j2534.rs` yalnızca v04.04). (b) `doip.rs` UDP keşif (`0x0001`–`0x0004`), gerçek OEM mantıksal adresleri (`0x0100+i*0x10` sahte!), `0x0007/0x0008` Alive Check, DoIP v3 TLS ve **BMW HSFZ (TCP `6801`)** yok. (c) `SerialKwpLink` `FastInitConfig::default()` (`strict_timing: true`, `25±1 ms`) OS jitter'ında `0x81` göndermeden düşüyor (`WP21_HARDWARE_TEST_PLAYBOOK.md`). |
| **5. SGW / SFD / AutoAuth Gerçeği (2018+ Araçlar)** | `adapter_doctor.rs` içinde saf fonksiyon `detect_security_gate()` ve Türkçe kablo rehberi (`12+8` FCA, `16+32` Renault, VAG SFD) mevcut. | Launch/Autel ücretli bulut broker'larıyla (AutoAuth, Renault Token, VAG SFD, MB ZenZefi) açar; fiziksel bypass kablosu yoksa kullanıcıya anında neden engellendiğini ve hangi kablonun/yetkinin gerektiğini gösterir. | `detect_security_gate()` `scan --from-db` ve `health --from-db` içine entegre değil; kullanıcı ham `NRC 0x33`/timeout görüyor. FCA A1/A2/A3 renkli kablo / Ford MS-CAN geçişi akış içinde rehberli değil. |
| **6. Gerçek Araç `vehicle_verified: true` Terfi Boru Hattı** | `LoggingTransport` her gerçek oturumu `sessions/<date>_<vin>.jsonl` + `.candump` kaydediyor; `verify-session` dosyayı okuyup özet JSON dönüyor (`vehicle_verified: false`). | Ticari cihazlar saha oturumlarından doğrulanan ECU adreslerini ve PID'leri versiyonlu kataloğa işler. | `verify-session` salt-okunur özetleyicide kalıyor. Gerçek araç kanıtını SHA-256 + adaptör + ECU parça no ile kalıcı bir **kullanıcı doğrulama katmanına (`verified_overlay.sqlite`)** yazıp `sync_data.py` sonrası bile `vehicle_verified: true` tutan boru hattı yok. |
| **7. Taşınabilir Windows/Linux Paketleme & USB Otomatik Algılama** | `ports` VID/PID listeliyor, `auto` verilen tek portta VIN tarıyor; çalıştırmak için terminalden `--slcan COM4 --unified-db ...` flag'leri gerekiyor. | Windows/tablet üzerinde tek ikonla açılır, takılı USB/BT/WiFi VCI'yi otomatik tanır, VIN okuyup marka/model/motor seçer ve 15 saniyede topoloji taramasına geçer. | Tek tık Windows `.exe`/`.zip` ve Linux AppImage paketi yok; `ports` + Windows J2534 Registry + `adapter_doctor` + `auto_detect` tek bir `auto-connect` akışında birleşmemiş; `openlaunch-slice` ile oluşturulan ~200 MB **Türkiye Çekirdek DB** paketi dağıtıma bağlanmamış. |

---

### Servis Fonksiyonları Güvenlik Matrisi (Neyin Güvenli, Neyin Riskli Olduğu)

Gerçek araçta `--mode real` (`SafetyMode::RealReadOnly`) varsayılan ve kutsal kalmalıdır. Özel servis fonksiyonları asla ham `0x31`/`0x2F` kapısını herkese açarak değil, **üç katmanlı risk sınıflandırması** ve ayrı bir `--allow-service` yetki katmanıyla ele alınmalıdır (`0x10 0x02` bootloader/programlama her katmanda kalıcı olarak yasak kalır):

| Risk Katmanı | Servis Fonksiyonları | Fiziksel / ECU Riski | Gerekli Güvenlik Kilidi |
|---|---|---|---|
| **Tier A — Düşük Riskli Bakım (İlk Hedef)** | Yağ Servis Sıfırlama (Oil Reset), Periyodik Bakım Sıfırlama, Akü BMS Kaydı (Ah/tip/seri), TPMS Sensör Okuma & Öğretme, Boğaz Kelebeği Adaptasyonu (Throttle Relearn) | Geri alınabilir adaptasyon/sayaç yazımı; yanlış parametre sürüş güvenliğini doğrudan tehlikeye atmaz. | KOEO (`RPM == 0`), Akü `>= 11.8 V`, işlem öncesi mevcut DID/adaptasyon değerinin **SHA-256 JSON yedeği**, marka/ECU doğrulaması, açık `--allow-service` onayı. |
| **Tier B — Orta Riskli Mekanik / Enjektör (İkinci Hedef)** | EPB Servis Modu (Kaliper Aç/Kapat/Kalibre), Direksiyon Açı Sensörü (SAS) Sıfırlama, Dizel Enjektör IMA/IQA Kodlama, DPF Değişim Sayaç Sıfırlama | EPB yanlış zamanda açılırsa araç kayabilir; enjektör kodu bozulursa motor düzensiz çalışır / çalışmaz. | Tier A kilitleri + **canlı ön-koşul doğrulaması** (EPB için `>= 12.2 V`, vites P/N, araç hızı `0 km/h`; Enjektör için önce tüm silindirlerin mevcut kodlarını okuyup SHA-256 yedekleme zorunluluğu). |
| **Tier C — Yüksek Riskli Termal / Güvenlik (Bench & Saha Kanıtı Olmadan Yasak)** | Duran Araçta Zorunlu DPF Rejenerasyonu (`600+ °C` egzoz!), ABS Hidrolik Hava Alma, Şanzıman/DSG Temel Ayar, Airbag/Crash Reset, İmmobilizer/Anahtar | Yangın riski (DPF), fren kaybı (ABS), araç yürüyemez hale gelme (DSG/Immo), yasal sorumluluk (Airbag). | Gerçek araç/bench doğrulaması (`vehicle_verified: true`) ve canlı acil-durdurma (abort) izlemesi olmadan **kesinlikle açılmamalıdır**. |

---

## 2. En Yüksek Yatırım Getirili (ROI) İlk 6 Mühendislik Yükseltmesi (`WP26`–`WP28`)

Sıralama kriteri: **Türkiye Atölye / Kullanıcı Etkisi × Yetkili Servis Sunucusu Olmadan Yapılabilirlik × Güvenlik (`--mode real` koruması)**.

| Sıra | Paket | Yükseltme | Atölye Etkisi | Yapılabilirlik | Güvenlik Riski | Neden Bu Sırada? |
|---|---|---|---|---|---|---|
| **1** | **WP26-A** | **Renkli Çoklu-ECU Topoloji Ağacı UI + Çok Kanallı Canlı Grafik + Ön/Son Tarama Türkçe Müşteri Raporu** | ★★★★★ | ★★★★★ | Sıfır (Salt-okunur) | WP25'in `scan --from-db` ve `live-db` motorunu doğrudan Launch/Autel deneyimine dönüştürür. Kullanıcıya anında somut değer verir; sıfır crate veya harici sunucu gerektirir. |
| **2** | **WP26-B** | **Tek Tık USB/J2534 `auto-connect` + Taşınabilir Windows/Linux Paketi + Türkiye Slim DB (`~200 MB`) + K-Line Jitter Düzeltmesi** | ★★★★★ | ★★★★★ | Sıfır (Salt-okunur) | Garajdaki dizüstü bilgisayarda terminal/flag bariyerini yıkar. `ports` + Windows J2534 Registry + `adapter_doctor` (FTDI 16 ms uyarısı) + `auto_detect` tek akışta birleşir; `SerialKwpLink` non-strict timing açılır. |
| **3** | **WP27-A** | **SQLite DID Çözümlemeli UDS `0x19 0x04/0x06` Freeze-Frame + "Arıza Anı vs. Canlı Veri" Delta & Tetiklemeli Flight Recorder** | ★★★★☆ | ★★★★★ | Sıfır (Salt-okunur) | `571K` DID kataloğunu sadece arama tablosu olmaktan çıkarıp gerçek arıza kök-neden teşhis motoruna dönüştürür. Aralıklı turbo/DPF/enjektör arızalarında mekanikçinin en çok aradığı araçtır. |
| **4** | **WP27-B** | **`verify-session --promote` Gerçek Araç Kanıt Terfi Boru Hattı (`verified_overlay.sqlite`) + Canlı SGW/SFD Tarama Entegrasyonu** | ★★★★☆ | ★★★★★ | Sıfır (Salt-okunur) | `0 / 1.31M` doğrulanmış kayıt duvarını aşmanın tek temiz yoludur. İlk gerçek araç oturumlarından itibaren doğrulanmış ECU/DID/DTC'ler `sync_data.py` sonrası silinmeden `vehicle_verified: true` olur; tarama sırasında SGW/SFD otomatik uyarır. |
| **5** | **WP28-A** | **Gerçek Dünya DoIP (UDP Keşif + Gerçek OEM Mantıksal Adresler + Alive Check) + BMW ENET (`HSFZ`) + Windows CAN-FD (STN22xx / J2534-2 / SLCAN-FD)** | ★★★★☆ | ★★★★☆ | Sıfır (Salt-okunur) | 2018–2025 VAG/BMW/Mercedes/Ford/HKMC/Stellantis araçlarını Windows ve Linux'ta gerçekten okuyabilmek için zorunlu taşıyıcı yükseltmesidir. |
| **6** | **WP28-B** | **Güvenlik Korumalı Tier-A/B Rehberli Servis Sihirbazları (`--allow-service`: Oil Reset, BMS, TPMS, Throttle, SAS, Yedekli EPB/Enjektör)** | ★★★★★ | ★★★☆☆ | Kontrollü (Yazma + Yedek + Ön-Koşul) | Atölye değeri en yüksek fakat en dikkatli yapılması gereken adımdır. Önce WP26–WP27 ile gerçek araç okumaları (`vehicle_verified: true`) toplanmalı; sonra her marka için yedekli/ön-koşullu gerçek diziler tek tek eklenmelidir. |

### Paket Bazlı Kısa Teknik Kapsam

- **WP26 (`WP26-A` + `WP26-B` — Atölye Arayüzü & Tak-Çalıştır):**
  - `WEB_HTML` (sıfır npm/Electron, gömülü vanilla JS/SVG): Gateway merkezli **SVG/CSS Topoloji Ağacı** (bus grubu, renkli DTC rozeti, SGW kilit simgesi, tıklayınca ECU detay çekmecesi), 4–8 kanallı canlı grafik (Canvas/SVG + CSV indirme), **Ön-Tarama / Son-Tarama Karşılaştırma & Yazdırılabilir Türkçe Atölye Raporu** (`reports/` altında sınırlı).
  - `openlaunch-cli auto-connect`: `ports` + Windows J2534 Registry + ELM/STN/SLCAN/KKL otomatik algılama → `adapter_doctor` (klon uyarısı + FTDI `latency_timer` kontrolü) → `auto_detect` VIN → marka/topoloji seçimi.
  - `tools/package_portable.py`: Windows x64 `.zip` + Linux tarball/AppImage (`openlaunch-cli`, tek tık başlatıcı, `openlaunch-slice` ile üretilen opsiyonel ~200 MB **Türkiye Çekirdek DB** veya tam `1.65 GB` DB seçimi).
  - `kwp.rs`: `SerialKwpLink` için `FastInitConfig { strict_timing: false, .. }` saha bayrağı (OS sleep jitter yüzünden `0x81` öncesi düşmeyi engeller).

- **WP27 (`WP27-A` + `WP27-B` — Derin Teşhis & Gerçek Araç Kanıt Döngüsü):**
  - `health.rs` + `uds.rs`: `0x19 0x04` snapshot içindeki 2-bayt OEM DID kayıtlarını `UnifiedDb` (`dids_pids`) ile otomatik çöz; `obd-freeze` + canlı `0x22`/`0x01` değerlerini **Arıza Anı vs. Şu An (Delta)** JSON/UI görünümünde eşleştir.
  - `flight-record <brand> <pids...> --trigger-dtc|--trigger-gt`: Bellek içi dairesel tampon (son 30 sn + tetik sonrası 30 sn) ile aralıklı arızaları yakalayıp `sessions/` altına kaydet.
  - `verify-session <path.jsonl> --promote`: Yalnızca `--mode real` gerçek taşıyıcı oturumlarını (sim hariç, geçerli 17 karakter VIN, pozitif `0x62`/`0x59`/`0x41` yanıtı) doğrular; SHA-256 + adaptör + OS + ECU parça no + (isteğe bağlı anonimleştirilmiş WMI) ile **`data/verified_overlay.sqlite`** dosyasına yazar. `UnifiedDb` sorguları bu overlay ile birleşerek doğrulanmış kayıtları `vehicle_verified: true` döndürür (`sync_data.py` yeniden derlemelerinde asla silinmez).
  - `scan --from-db` / `health --from-db`: `NRC 0x33`/`0x7F`/timeout örüntüsünü canlı olarak `adapter_doctor::detect_security_gate()` fonksiyonundan geçirip JSON ve UI'da Türkçe SGW/SFD + kablo uyarısı (FCA 12+8, Renault 16+32, VAG SFD) gösterir.

- **WP28 (`WP28-A` + `WP28-B` — 2020+ Taşıyıcılar & Güvenli Servis Sihirbazları):**
  - `doip.rs`: UDP `13400` araç keşfi (`0x0001`–`0x0004`), `ecu_topology`'den gerçek OEM mantıksal adresleri, `0x0007/0x0008` Alive Check yanıtlayıcı; yeni `hsfz.rs` ile BMW F/G ENET (UDP `6811` keşif + TCP `6801` HSFZ çerçeveleme).
  - CAN-FD Windows/USB desteği: `j2534.rs` için J2534-2 `CAN_FD_PS`/`ISO15765_FD_PS`, `elm327.rs` için STN22xx/vLinker FD, `slcan.rs` için CANable 2.0 FD komutları.
  - `functions.rs` + yeni `SafetyMode::RealService` (`--allow-service`): Sahte `sim::ROUTINE_*` yerine ilk etapta Türkiye'nin en yaygın 5 platformunda (**Fiat Egea/Doblo, Renault Clio/Megane/Dacia, VAG MQB, Ford Focus/Transit, PSA 1.5/1.6 BlueHDi**) **Tier-A bakım sihirbazları** (Oil Reset, BMS Registration, Throttle Relearn, TPMS) + yedekli **Tier-B** (EPB Service Mode, SAS Calibration, Injector IMA Coding). Her adımda canlı KOEO/voltaj ön-koşul kontrolü + SHA-256 öncesi/sonrası yedekleme zorunlu; `0x10 0x02` kalıcı olarak bloklu.

---

## 3. Dürüst "Zaman Harcama" Listesi (Düşük ROI veya İmkânsız Tuzaklar)

Aşağıdaki kalemler kâğıt üzerinde etkileyici görünür ama ya **yetkili üretici sunucusu/HSM anahtarı** gerektirir, ya **ciddi güvenlik/hukuk riski** taşır, ya da mevcut mimaride marjinal getirisi sıfıra yakındır:

1. **VAG SFD / SFD2, FCA AutoAuth, Renault Token veya Mercedes ZenZefi Kilidini Kırmaya / Tersine Mühendislikle Atlamaya Çalışmak:**  
   Bunlar çevrimiçi PKI/HSM imzalı sertifikalardır; yazılımla "bypass" edilemez ve proje kurallarına aykırıdır. **Doğru strateji:** Kilitli modülü canlı algıla (`WP27-B`), fiziksel bypass kablosunu rehberle (FCA 12+8, Renault 16+32), kullanıcının kendi yasal erWin/SFD token'ı varsa yalnızca manuel yapıştırma alanı sun.
2. **İmmobilizer, Anahtar Kodlama, Kilometre (Odometer), Airbag Crash-Data Silme ve ECU Yazılım/Chiptuning (`0x10 0x02` Flashing):**  
   Tek bir yanlış bayt aracı yürüyemez hale getirir (ECU brick) veya ciddi hukuki/can güvenliği sorumluluğu doğurur. Bu alan Flex/Autotuner/Kess3 gibi özel bench donanımlarının işidir ve OpenLaunch TR'nin kalıcı `0x10 0x02` güvenlik kilidine aykırıdır.
3. **1.65 GB / 1.31M Satırın Üstüne Daha Fazla Doğrulanmamış Veri Seti Kovalamak:**  
   Bugün `333K` DTC ve `571K` DID'imiz var ama **0 gerçek araç kaydımız** var. Bir öğleden sonra gerçek bir **Fiat Egea + Renault Clio + VW Golf** üzerinden alınacak salt-okunur oturum kaydı (`sessions/*.jsonl`), kazınacak yeni bir `500 MB` doğrulanmamış CSV arşivinden 10 kat daha değerlidir.
4. **Electron / React / Tauri veya Sıfırdan iOS/Android Mobil Uygulama Yazmak:**  
   `Cargo.lock` / `--offline --locked` sadeliğini bozar, yüzlerce MB bağımlılık ve bakım yükü getirir. Gömülü Rust HTTP sunucusu + modern vanilla HTML/SVG/Canvas UI hem Windows/Linux dizüstünde hem de yerel ağdaki tablet/telefonda sıfır kurulumla çalışır.
5. **150 TL'lik Klon ELM327 v2.1 Adaptörlerini Desteklemek İçin Hack Yazmak:**  
   Sahte ELM327 v2.1 klonları çok çerçeveli ISO-TP paketlerini düşürür, `ATCAF0`/`ATSH` komutlarını bozar ve 29-bit/MS-CAN/CAN-FD'de çöker. `adapter_doctor.rs` bunları zaten yakalayıp uyarıyor; mühendislik zamanını gerçek donanıma (**OBDLink EX / vLinker FS, CANable 2.0, FT232RL KKL, BMW ENET, J2534**) harcamak gerekir.
6. **Canlı Sensör & Freeze-Frame Kanıtı Olmadan "Yapay Zekâ Arıza Tahmin / Parça Değiştir" Ekranı Yapmak:**  
   Yalnızca DTC koduna bakarak parça öneren sihirbazlar atölyede gereksiz parça değişimine ("parts cannon") yol açar. Önce ölçüm ve korelasyon katmanını (`WP27-A`) sağlamlaştırmadan tanı otomasyonu yapılmamalıdır.

---

## 4. Önerilen Uygulama Sırası (Özet)

1. **Hemen (WP25 biter bitmez):** **WP26** — Renkli Topoloji Ağacı UI + Canlı Grafik + Türkçe Ön/Son Tarama Raporu + Tek Tık `auto-connect` + Windows/Linux Taşınabilir Paket + K-Line `strict_timing` düzeltmesi.
2. **Hemen ardından (ilk gerçek araç bağlantısıyla birlikte):** **WP27** — SQLite DID çözümlemeli Freeze-Frame/Delta + Flight Recorder + `verify-session --promote` (`verified_overlay.sqlite`) + canlı SGW/SFD tarama entegrasyonu.
3. **Saha kanıtı oluştuktan sonra:** **WP28** — Gerçek DoIP + BMW ENET (`HSFZ`) + Windows CAN-FD + güvenlik kilitli (`--allow-service`) Tier-A/B rehberli servis sihirbazları.
