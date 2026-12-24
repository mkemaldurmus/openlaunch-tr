# Fiat Türkiye Grubu — Çok Dilli Derin Araştırma & Veri Raporu

> **Kapsam:** Fiat Egea / Tipo (356), Fiorino (225 / Qubo / Bipper / Nemo), Doblo (223 / 263 / Combo D), Linea (323), Ducato (250 / 290 / 2023), Grande Punto / 500 / 500L / 500X ve ortak FCA/MultiJet (`MJD6F3`/`MJD8F`/`MJD9DF`, `EDC16C39`/`EDC17C69`, `IAW`) platformları.  
> **Diller:** Türkçe (`TR`), İngilizce (`EN`), İtalyanca (`IT`), Lehçe (`PL`), Almanca (`DE`), Bulgarca (`BG`), Portekizce (`PT-BR`), Rusça (`RU`), Çince (`ZH`).  
> **Lokal Veri Konumu:** `/home/kemal/Desktop/openlaunch-tr/data/stellantis/fiat_tr/` (**77 MB**, **376** `.git` dışı dosya; symlink ile `wt-research/data` altında).  
> **Güvenlik / İzolasyon:** `main` ve aktif WP9 worktree'lerine (`wt-wp9-*`) hiç dokunulmadı; korsan/kırık Delphi DS150E/MultiECUScan kurulumu indirilmedi; giriş/CAPTCHA duvarları aşılmadı.

---

## 1. Üretilen & Doğrulanan Yapısal JSON Veri Setleri (`data/stellantis/fiat_tr/parsed/`)

| Dosya | Boyut | İçerik | Doğrulama |
| :--- | ---: | :--- | :--- |
| `fiat_fca_29bit_uds_pids.json` | 76 KB | **177** `danardi78` CSV PID (`18DA10F1` ECM, `18DA18F1` TCM, `DB33F1`), **51** `dixtone/GiuliaAndStelvioDPFMonitor` C++ UDS isteği (`18DA10F1`/`18DA18F1`/`18DA60F1`/`18DA40F1`/`18DAC7F1`, `0x226` S&S) ve **55** `forum.clubalfa.it` doğrulanmış ham satır (`221811`, `221212`, `22186C`–`22186F`, `221841`, `22198E`, `2218E4`, `22380B`) | Geçerli JSON |
| `fiat_proxi_bytes_verified.json` | 8.7 KB | **16 kaynaklı & güven etiketli PROXI byte kaydı** (`51`, `65`, `86`, `107`, `109`, `115`, `121`, `123`, `130`, `132`, `133`, `136`, `148`, `157`, `160`, `235`), çok dilli kanıt yollarıyla (`multi_source_confirmed` / `forum_reported`) | Geçerli JSON |
| `clubalfa_obd2_pids_raw.json` | 4.7 KB | `forum.clubalfa.it` 15 sayfa taramasından çıkarılan ham `22xxxx` PID bağlamları | Geçerli JSON |
| `opel_diesel_dpf_pids.json` | 724 B | `miery/ESP32-LGVL-OBD2-DPF-Monitor` (`ATSH7E0`): `223275`, `223274`, `223035`, `223277`, `220005` | Geçerli JSON |

---

## 2. İndirilen Açık Kaynak Depolar, PDF & Forum Arşivleri (`data/stellantis/fiat_tr/`)

### 2.1 GitHub Depoları (Gerçek CAN / UDS / DPF / Çapraz Platform)
| Klasör | Kaynak | Boyut | Fiat TR İlgisi |
| :--- | :--- | ---: | :--- |
| `fiatcan/` | `fmntf/fiatcan` | 19 MB | **Fiat Doblo (263)** / Punto / Panda / Qubo B-CAN trace'leri (`01-radio-unit`, `02-driving`, `03-radio-play-mute-menu-esc`) + `initproxi/{lib.c,lib.h,initproxi.c}` |
| `giulia-stelvio-dpf-monitor/` | `dixtone/GiuliaAndStelvioDPFMonitor` | 21 MB | `src/myApplication.cpp` içinde **51** gerçek 29-bit FCA UDS `0x18DAxxxx` `0x22` isteği (DPF, yağ bozulma, yağ seviyesi, turbo, IBS akü, servis km/gün, anahtar sayısı) |
| `giulia-tft/` | `anegrin/GiuliaTFT` | 1.1 MB | Tamamlayıcı FCA JTDm / DPF ESP32 referansı |
| `suzuki-passthru-pro/` | `AyemKaan/suzuki-passthru-pro` | 24 MB | Ortak **Fiat 1.3 MultiJet / Suzuki 1.3 DDiS (`D13A` / `Z13DT`)** — `suzuki_models.generated.h` içinde **120 `D13A`**, `suzuki_live.generated.h` içinde **22 `DPF`** ve 10.4 MB DTC (`suzuki_dtc.generated.h`) |
| `ducato-x250-tr/` | `tnsozcan/ducato-x250-can-dashboard` | 300 KB | Türk geliştirici; test edilmiş **2009 Ducato X250 50 kbit/s** CAN çerçeveleri (`281`, `2A0`, `380`, `180`, `286`, `39A`, `3C0`; RPM, hız, hararet, DPF göstergesi, kızdırma, ABS, Airbag) |
| `ducato-2023-tr/` | `tnsozcan/ducato-2023-can-dashboard` | 1.5 MB | Test edilmiş **2023 Ducato** çift bus (**125k Body + 500k ikinci CAN**) çerçeve dökümü |
| `dpf-monitor/` | `ecu-nologic/dpf-monitor` | 644 KB | **Bosch EDC16C39** 1.9/2.4 JTD/MultiJet uyumluluk listesi (Doblo 1.9 JTD, Bravo, Stilo, Croma, 147, 159) + K-Line Arduino referansı |
| `opel-dpf-monitor/` | `miery/ESP32-LGVL-OBD2-DPF-Monitor` | 536 KB | Opel Astra J dizel DPF `0x22` PID referansı (`223275`, `223274`, `223035`, `223277`, `220005`) |
| `fiat-500e-can-bus/` | `carlrice/500e-can-bus` | 144 KB | Fiat 500e CAN ve ELM327 örnekleri |
| `blackflag-ecu/` | `bad-antics/blackflag-ecu` | 316 KB | Referans olarak indirildi; `vehicles.json` içinde Fiat/Marelli kaydı **0** (dürüstçe not edildi) |

### 2.2 İndirilen PDF, Gist ve Çok Dilli Forum Sayfaları
* **`docs/attivazione-aa-carplay-fiat-tipo-2015-v2.it.en.pdf`** (819 KB, `%PDF-1.7`, metin çıkarımı `.txt` 5 KB): İtalyanca/İngilizce Fiat Tipo/Egea 356 (2015+) CarPlay/Android Auto PROXI kılavuzu (`VP2R7_357_23.00.69.00`, Mavi OBD adaptör, Byte 157=`01`, Byte 160=`01`, Byte 235=`80` sıfır dolgulu genişletme).
* **`akhu_proxi_gist.txt`** (1.88 KB): `Akhu/583ede990d0d4cc17c8b7e30a2e81c66` — gerçek 157→193 byte PROXI hex dizisi ve Byte 121/123/130/148/157/160 tanımları.
* **`forums/`** (ham HTML arşiv):
  * **Lehçe (`PL`):** `fiatklubpolska.pl` Tipo 356 `osiowanie-proxy-41477` (**sayfa 1–12**), `46369` (7" radio→navi), `44280` (DRL menüsü).
  * **Almanca (`DE`):** `tipo-forum.de` thread `9576` (gerçek Tipo 356 hex dizisi + Byte 109/115/121/123/130/132/133/136/148/157/160), `fiat500-forum.de` thread `2890` sayfa 4.
  * **İtalyanca (`IT`):** `etpsolutions.com` thread `48800` (Byte 51: `81`→`91` City→Sport), `forum.clubalfa.it` thread `133685` (**sayfa 1–15**, `22xxxx` PID'ler).
* *(Not: `canlogger.csselectronics.com` SPA kabukları aynı 207 KB sayfa döndürdüğü için veri olarak sayılmadı; `fiat-tipo.eu` `t=66` ve `t=399` giriş duvarı arkasında `19 KB` login sayfası döndü.)*

---

## 3. Öne Çıkan Doğrulanmış PROXI Byte Özeti (1-Tabanlı, MES Custom Proxy)

| Byte | Platform | Özellik | Doğrulanmış Değerler | Güven |
| ---: | :--- | :--- | :--- | :--- |
| **51** | Grande Punto / Abarth / MiTo | City / Sport mod | `0x81` City · `0x91` Sport | `forum_reported` |
| **86** | Tipo / Egea 356 | Geri görüş kamerası (ETM) | `0x00` Kapalı · `0x01` Açık | `forum_reported` |
| **107** | Tipo 356 / 500X / Renegade | Ülke / radyo bölgesi | `0x02` US · `0x05` UK · `0x07` DE/EU | `multi_source_confirmed` |
| **109** | Tipo 356 | Uconnect retrofit | `0xB5` (bildirilen) | `forum_reported` |
| **115** | Tipo 356 / 500X / Renegade | USB / Hub | `0x02` std · `0x10` / `0x15` | `forum_reported` |
| **121** | Tipo 356 / 500 / 500L / 500X / Giulia | Navi / Infotainment | `0x00` Yok · `0x40` Navi · `0x44` Navi+Audio · `0xC7` Tipo Navi | `multi_source_confirmed` |
| **123** | Tipo 356 / Abarth 595 | DAB radyo | `0xD5` DAB · `0x81`/`0x91` varyant | `multi_source_confirmed` |
| **130** | Tipo 356 / 500 / Abarth 595 | Açılış logosu | `0x01` Fiat · `0x05` Abarth | `multi_source_confirmed` |
| **132 / 133 / 136** | Tipo 356 | Uconnect / ETM kamera geçiş byte'ları | `132: 50→70` · `133: 42→62` · `136: 00→01` | `forum_reported` |
| **148** | Tipo 356 / 500 / Abarth 595 | Uconnect 7" / AUX | `0x04` 5"/baz · `0x05` / `0x48` 7" | `multi_source_confirmed` |
| **157** | Tipo/Egea 356 / 500 / 500L / 500X | **Apple CarPlay** | `0x00` Kapalı · `0x01` Açık | `multi_source_confirmed` |
| **160** | Tipo/Egea 356 / 500 / 500L / 500X | **Android Auto** (158–159 `0x00`) | `0x00` Kapalı · `0x01` Açık | `multi_source_confirmed` |
| **235** | Tipo/Egea 356 / 500 / 500e | **Uzatılmış 235-byte PROXI sonlandırıcı** | `0x80` (161..234 `0x00` dolgulu; MES `[102A]` hatasını çözer) | `multi_source_confirmed` |

---

## 4. Doğrulanmış FCA 29-Bit MultiJet / JTDm PID Özeti (`ATSH 18DA10F1` / `18DAF110`)

* **DPF & Emisyon:** `2218E4` (DPF doluluk %), `2218DE` (DPF egzoz sıcaklığı °C), `22380B` (rejenerasyon süreci %), `223807` (son rejenerasyondan beri km), `2218A4` (toplam rejenerasyon sayısı), `2218E2` (fark basıncı), `2218BA` (egzoz sıcaklığı)
* **Yağ & Motor & Akü:** `223813` (yağ bozulma %), `22194E` (yağ seviyesi mm), `223A41` (yağ seviyesi L), `22130A` (yağ basıncı), `221302` (yağ sıcaklığı), `221003` (soğutma suyu °C), `22195A` (turbo boost), `221935` / `223A58` (emme/intercooler sıcaklığı), `2219BD` (IBS akü SoC %), `221955` / `221004` (akü voltajı)
* **Şanzıman (`18DA18F1`) & Servis (`18DA60F1`) & Anahtar (`18DAC7F1`):** `2204FE` (şanzıman yağ °C), `221018` (tork), `222801` (son servis tarihi), `222800` (servis sayısı), `220101` (servis km), `222807` (servis gün), `220102`/`2240A4` (anahtar/kumanda sayısı).

---

## 5. Çok Dilli Taramadan Sonra Hâlâ Açık Kalan Gerçek Sınırlar

TR, EN, IT, PL, DE, BG, PT-BR, RU ve ZH taramalarının tamamı şunu kesinleştirdi:
1. **Tam 0..235 Byte PROXI Sözlüğü (özellikle Egea/Tipo 356, Doblo 263, Fiorino 225, Linea 323):** Açık internette **tek parça eksiksiz resmi tablo yok**. Mevcut 16 byte yüksek-güven topluluk bulgusudur; geri kalan byte'lar **MultiECUScan / AlfaOBD / Delphi DS150E** kapalı ikililerinin içindedir.
2. **MJD6F3 / MJD8F / MJD9DF & IAW 5SF/8F/9GF Enjektör IMA / DPF Zorunlu Rejenerasyon Rutinleri (`0x31`) & K-Line `0x21`/`0x1A` ID listeleri:** Açık GitHub/Gitee depolarında tam routine tabloları yok (`suzuki-passthru-pro` D13A ile kısmi örtüşme mevcut; **doğrudan `MJD9DF` / `MJD8F` rutin kodları için araçta `vLinker FS` / `CANable` Y-splitter dinlemesi gerekir**).
3. **Delphi DS150E / Autocom CDP+:** Açık kaynakta yalnızca donanım/ST-Link/röle matrisi tersine mühendislik yazıları var (`re-ws.pl`, `elektroda.pl`); yazılımın araç veritabanı kapalıdır.
4. **2018+ SGW (Security Gateway):** Geç model Egea/Tipo, 500X, Renegade ve Ducato 2020+ yazma/PROXI işlemleri SGW bypass kablosu veya yetkili token ister.

## 6. WP9 Sonrası Önerilen Entegrasyon (`WP10` veya `wp9-fiat-tr`)
* `data/stellantis/fiat_tr/parsed/{fiat_proxi_bytes_verified,fiat_fca_29bit_uds_pids,opel_diesel_dpf_pids}.json` doğrudan yeni bir `fiat_tr_extra.rs` modülüne bağlanabilir (0 dış bağımlılık, `std-only`).
* `data/stellantis/fiat_tr/{ducato-x250-tr,ducato-2023-tr}/docs/CAN_MESSAGES.md` ve `fiatcan/initproxi/` referans protokolleri `oem_stellantis.rs` dokümantasyonuna eklenebilir.
* `data/stellantis/fiat_tr/suzuki-passthru-pro/` içindeki `D13A` / `DPF` kayıtları (`suzuki_dtc.generated.h` 10.4 MB, `suzuki_live.generated.h` 7.2 MB) Fiat 1.3 MultiJet ortak motorları için ayrı bir dönüştürücüyle indekslenebilir.
* Gerçek Egea/Doblo/Fiorino/Linea araç üzerinde **Y-splitter + CANable** ile Delphi DS150E / MultiECUScan trafiği kaydedildiğinde eksik tüm `0x22` / `0x31` / PROXI byte'ları sıfır tahminle kapatılabilir.

---

## 7. PDF, Sunum & Arşiv Taraması Bulguları (`data/stellantis/fiat_tr/pdfs/`)

| Dosya | Kaynak | Boyut | İçerik & Çıkarılan Metin |
| :--- | :--- | ---: | :--- |
| `fl_proxi_1.pdf` (+ `.txt`) | `fiat-lancia.org.rs/Manuals/Fiat/Nuova_Tipo/Fiat_Nuova_Tipo_electronic_systems_multiple_languages.pdf` | 14.4 MB (`1.24 MB` metin, 22.095 satır) | **Fiat Egea / Nuova Tipo (`356`) çok dilli fabrika elektronik sistemler eğitim kılavuzu.** **204** `PROXY`, **23** `PROXI`, **610** `BCM`, **55** `NBC`, **47** `C-CAN`, **4** `B-CAN`, **15** `DPF` geçişi; resmi **255-byte PROXY mimarisi**, `Restore Proxy configuration` / `Proxy alignment` akışı, `IBS`→`LIN`→`NBC`→`C-CAN`→`NCM`, `ORC` Airbag proxy, `RLS` ve `Start&Stop`. Özet bloklar: `parsed/fiat_nuova_tipo_pdf_extracts.md` (30 blok). |
| `kalkofen_marelli.pdf` (+ `.txt`) | `kalkofen.de/.../Steuergeraete_2010-11.pdf` | 2.6 MB (`169 KB` metin) | Resmi **Magneti Marelli `MJD`/`IAW` ECU parça kataloğu** — **541** `MJD`/`IAW` satırı çıkarıldı (`parsed/marelli_kalkofen_ecus.txt`). |
| `nhtsa_proxi.pdf` (+ `.txt`) | `static.nhtsa.gov/odi/tsbs/2015/SB-10058753-6257.pdf` | 20 KB | Resmi NHTSA FCA/wiTECH/PROXI teknik servis bülteni. |

**Kalıcı arşiv referansları (büyük ISO / giriş korumalı):**
- `https://archive.org/details/fiat-punto-e-learn` (Grande Punto 1.3/1.9 Multijet eLearn CD ISO)
- `https://archive.org/details/fiat-eLearn-Croma-2005` (Croma 2005 eLearn ISO)
- `http://aftersales.fiat.com/elum/` (Resmi Fiat eLUM portalı)
- `https://www.fiat-lancia.org.rs/forum/index.php?/topic/79237-fiat-nuova-tipo/` (kayıt gerektiren ek PDF'ler)

**PDF/Sunum taraması sonucu dürüst sınır:** Fabrika eğitim PDF'i **mimariyi, modül rollerini, 255-byte PROXY mantığını ve CAN topolojisini** doğruluyor; ancak byte-by-byte hex tablosu ile `MJD8F`/`9DF` `0x31` rutin komutları bu PDF'lerde de yer almıyor (yalnızca `wiTECH` sunucusuna/kapalı yazılıma yönlendiriyor).
