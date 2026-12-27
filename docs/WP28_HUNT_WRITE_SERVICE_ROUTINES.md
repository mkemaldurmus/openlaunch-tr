# WP28 Derin Araştırma Raporu: Aktif Teşhis, Yazma, Hata Silme & Servis Rutinleri (Bi-Directional / Service Reset / Adaptation / Coding)

- **Tarih:** 2026-12-27
- **Kapsam:** OpenLaunch TR için Launch-seviyesi aktif teşhis (`0x14`, `0x2E`, `0x2F`, `0x31`, `0x27`, KWP2000 `0x14`/`0x30`/`0x3B`) yerel envanter denetimi, çok dilli açık kaynak araştırması, marka × fonksiyon boşluk matrisi, güvenlik/önkoşul mimarisi ve WP28 uygulama yol haritası.
- **Doğrulama Politikası:** Tüm yerel ve harici veriler **`vehicle_verified: false`** olarak işaretlidir. Yalnızca byte düzeyinde incelenmiş gerçek dosyalar (`data/ddt4all`, `data/stellantis/psa-re-parsed`, `data/mercedes/cbf_parsed`, `data/hyundai/gds4all`, `data/bmw/*`, `data/staged/wp28_write_routines/`) "doğrulanmış açık kaynak / yerel OEM verisi" olarak raporlanmıştır; doğrulanmamış forum/özet tahminleri ayrı ve açıkça "kapalı/proprietary veya doğrulanmamış" olarak ayrılmıştır.

---

## 1. Yönetici Özeti ve Kritik Bulgular

1. **Diskte Zaten Duran 1.2+ Milyon Gerçek OEM Yazma/Rutin/Aktüatör Komutu İndekslenmemiş:**
   - **`data/ddt4all/ecu-json/` (5,674 Renault/Dacia/Nissan ECU):** `0x14` (**5,832**), `0x2E` (**888,488**), `0x2F` (**191,585**), `0x31` (**93,892**), KWP2000 `0x3B` (**24,825**), KWP2000 `0x30` (**21,417**) — **toplam 1,226,039 gerçek OEM yazma/rutin/aktüatör komutu** diskte mevcut, ancak `openlaunch_unified.sqlite` `routines` tablosunda **0 satır** olarak görünüyor!
   - **`data/mercedes/cbf_parsed/` (21 gerçek Mercedes CBF JSON):** `0x2E` (**1,095**), `0x2F` (**649**), `0x31` (**1,850**), `0x27` (**88**) — ASSYST yağ reset (`IC_204`), ABS hava alma (`ABR2XT`), akü değişim reset (`SAMR_231`), piezo enjektör IMA (`MED177`), gölge hata silme (`CGW_212`/`dmrl_212`) dahil **3,682 gerçek OEM komutu** `routines` tablosuna alınmamış!
   - **`data/stellantis/psa-re-parsed/diag/`:** `routines.json` (1,472 gerçek PSA/Fiat/Mitsubishi rutini) `routines` tablosunda, fakat **`ioctls.json` (2,888 gerçek `0x2F`/`0x30` aktüatör testi)** `dids_pids` tablosunda kalmış ve `actuation.rs` ile bağlı değil!
   - **`data/hyundai/gds4all/decrypted_xef/` (2,981 Hyundai/Kia XML):** `routines` tablosunda 32,702 satır var, ancak XML içindeki ham `<requestnode request="..."/>` hex çerçeveleri (örn. `07D103144000`, `07D10314FF00`, KWP `0x30` aktüatör komutları) henüz çıkarılmamış!
2. **Kritik Sentetik Veri Tuzağı (`erdesigns-delphi-obd`):**
   - `data/global/erdesigns-delphi-obd/catalogs/*.json` kaynağından `routines` tablosuna gelen `actuator_test` kayıtları (BMW, Ford, MB, Stellantis, Toyota, HMG için `0x0301` throttle, `0x0302` EGR, `0x0303` wastegate, `0x0305` fuel pump) **gerçek OEM UDS ID'leri değil, ardışık sentetik yer tutuculardır**. Gerçek araca asla gönderilmemelidir; SQLite'ta `tier='synthetic_placeholder'` ile karantinaya alınmalıdır.
3. **Rust Çekirdeğinde Kritik Protokol Hatası & Mimari Boşluklar (`crates/openlaunch-core/src/`):**
   - **`kwp.rs:301` HATA:** `KwpClient::clear_dtcs()` metodu 4 byte `[0x14, 0xFF, 0xFF, 0xFF]` (UDS ISO 14229-1) gönderiyor! Oysa **KWP2000 (ISO 14230-3)** `0x14` servisi **2 byte** `groupOfDTC` bekler (`[0x14, 0xFF, 0x00]` tüm gruplar, `[0x14, 0x00, 0x00]` VAG/Fiat KWP varyantı, `[0x14, 0x40, 0x00]` Hyundai/Kia şasi grubu). Gerçek KWP2000 ECU'su 4 byte'ı NRC `0x13` (`incorrectMessageLengthOrInvalidFormat`) ile reddeder.
   - **`uds.rs:693` (`clear_dtcs`):** `[0x14, 0xFF, 0xFF, 0xFF]` sabit kodlu; grup maskesi (`0x000000`, `0xFF0000`, `0xFFFFFF`) parametresi yok.
   - **`functions.rs` & `actuation.rs`:** Şu an tamamen simülatör sabitlerine (`crate::sim::ROUTINE_*`, `crate::sim::IO_*`) bağlı; SQLite `routines` veya yerel OEM kataloglarına bağlı değil.
   - **`write_preflight.rs`:** `RealWrite` şu an `0x2F` ve `0x31`'i tamamen engelliyor ve tüm yazmalar için `RPM == 0` (KOEO) zorunlu kılıyor. DPF zorunlu rejenerasyon ve enjektör kesme / klima kavraması gibi testler **çalışan motor (KOER)** gerektirir; EPB servis modu ise **>= 12.5 V / akü şarj cihazı uyarısı** gerektirir.

---

## 2. Yerel Repo & `openlaunch_unified.sqlite` Mevcut Durum Denetimi

### 2.1 SQLite Tablo Özetleri (`data/openlaunch_unified.sqlite`)

| Tablo | Satır Sayısı | WP28 Açısından Durum |
|---|---:|---|
| `routines` | 85,718 | %55 BMW SGBD job adları (46,995), %38 Hyundai/Kia GDS4ALL (32,702, hex çıkarılmamış), %1.7 PSA-RE (1,472 gerçek), %1.9 `erdesigns-delphi-obd` (sentetik yer tutucu!), **0 Renault DDT4ALL**, **0 Mercedes CBF** |
| `proxi_coding` | 89,633 | Mercedes (23,832), BMW (20,377), VAG/VW/Audi/Skoda/Seat (25,721), Ford (6,406), Nissan (4,433), Stellantis/PSA/Fiat/Opel (6,113), Renault/Dacia (1,246) |
| `dids_pids` | 572,082 | `psa-re-parsed/diag/ioctls.json` içindeki **2,888 gerçek `0x2F`/`0x30` aktüatör testi** yanlışlıkla sadece burada tutuluyor |
| `seedkey_refs` | 5,869 | Mercedes (3,040), Generic (2,677), PSA (139), Ford (7), Toyota (5), Chrysler (1) |

### 2.2 Rust Çekirdek Servis Envanteri (`crates/openlaunch-core/src/`)

| Servis / Modül | Dosya & Satır | Mevcut Durum | WP28 Eksiği |
|---|---|---|---|
| UDS `0x14` ClearDTC | `uds.rs:693` | `[0x14, 0xFF, 0xFF, 0xFF]` sabit | 3-byte grup maskesi (`clear_dtcs_group`), Mercedes gölge stack (`31 01 FF 02/04`) desteği |
| KWP `0x14` ClearDTC | `kwp.rs:300` | **HATALI:** `[0x14, 0xFF, 0xFF, 0xFF]` (4 byte) | ISO 14230-3 **2-byte** `groupOfDTC` (`FF 00` / `00 00` / `40 00`) düzeltmesi şart |
| UDS `0x2E` WriteDID | `uds.rs:560` | Tam framing + `RealWrite` backup-guard + KOEO | Çoklu-DID atomik yazma / doğrulama (`read-back verify`) & ASCII/hex IMA şablonları |
| UDS `0x2F` IOControl | `uds.rs:712`, `actuation.rs` | Framing tam; katalog 10 adet simülatör DID'i | Gerçek OEM katalog bağlama + **`Drop` tabanlı otomatik `0x00 ReturnControlToECU`** güvenlik sarmalayıcısı |
| UDS `0x31` RoutineControl | `uds.rs:637`, `functions.rs` | `01/02/03` framing tam; katalog simülatör sabitli | `0x78 ResponsePending` uzun poll döngüsü + `0x3E TesterPresent` keepalive + `RealService` kademesi |
| UDS `0x27` SecurityAccess | `uds.rs:576`, `crypto_seedkey.rs`, `sa2.rs`, `psa_keys.inc` | Fail-closed (gerçek modda simülatör key yasak) | Ford legacy LFSR + F111 prefix eşleştirme (`Ford-UDS-Studio-MAC`), SGW/SFD NRC ayrıştırması |
| Yazma Önkoşul Kapısı | `write_preflight.rs` | Yalnızca KOEO (`RPM == 0`, `V >= 11.8 V`) | KOEO / KOER / EPB-Charger önkoşul profilleri + soğutma suyu sıcaklığı (`PID 0x05`) + araç hızı (`PID 0x0D == 0`) |

---

## 3. 8 Kritik Fonksiyonun Protokol, Hex & Önkoşul Derin Analizi

### 3.1 Hata Silme (`0x14` ClearDiagnosticInformation)
- **UDS (ISO 14229-1):** 4 byte istek: `14 <group_hi> <group_mid> <group_lo>` -> Pozitif yanıt `54` (1 byte).
  - `14 FF FF FF`: Tüm DTC grupları (standart UDS).
  - `14 00 00 00`: Yalnızca emisyon/OBD grubu (bazı motor ECU'ları).
  - `14 FF 00 00` / `14 40 00 00`: Güç aktarma / şasi alt grupları (ECU'ya özel).
  - **Önkoşul:** Çoğu modern VAG/BMW/Mercedes/PSA ECU'su `10 03` (Extended Session) + KOEO (`RPM == 0`, hız `0 km/h`) ister; motor çalışırken `7F 14 22` (Conditions Not Correct) döner. EEPROM silme sırasında `7F 14 78` (Response Pending) yaygındır.
- **KWP2000 (ISO 14230-3):** **3 byte** istek: `14 <group_hi> <group_lo>` -> Pozitif yanıt `54 <group_hi> <group_lo>` (veya `54`).
  - `14 FF 00`: Tüm DTC'ler (ISO 14230-3 standart; Hyundai/Kia `ABM0G0.xml` `07D1 03 14 FF 00` ve Renault DDT4ALL KWP ECU'larında doğrulandı).
  - `14 40 00`: Şasi/ABS grubu (Hyundai/Kia `ABH1.xml`, `ABSQG0.xml` `07D1 03 14 40 00` doğrulandı).
  - `14 00 00`: Bazı eski VAG/Fiat/PSA KWP2000 ECU'ları.
- **Marka Özel Farklar:**
  - **Mercedes-Benz:** Standart `14 FF FF FF` ana hata belleğini siler; ayrıca **Gölge/Tarihsel Hata Belleği (Schattenfehlerspeicher / Historical Error Stack)** için `31 01 FF 02` (`ABR2XT`, `CGW_212`, `dmrl_212`, `dmrr_212`) ve tüm yığınlar için `31 01 FF 04` (`CGW_212`) kullanılır (yerel `cbf_parsed` ile doğrulandı).
  - **Fiat/Stellantis (2018+ SGW) & Renault (2019+ SGW):** SGW (Security Gateway) arkasındaki ECU'larda `0x14` bile engellenebilir (`7F 14 33` veya yanıtsızlık) — bypass kablosu veya yetkili ağ geçidi kilidi gerekir.
  - **KWP1281 (Eski VAG 1995–2005):** Blok tipi `0x05` (Clear Faults) kullanılır (`kwp1281.rs` mevcut).

### 3.2 Yağ / Bakım Servis Sıfırlama (Oil & Inspection Reset)
- **Renault / Dacia (`data/ddt4all/ecu-json/`, 1,344 doğrulanmış kayıt):**
  - Gösterge paneli (`AMD_Cluster_v1.0` vb.): `31 01 50 02 00` (`RoutineControl.OilDrainReset_V2` Start), `31 02 50 02 00` (Stop), `31 03 50 02 00` (Results).
  - Eski KWP2000/UDS göstergelerde `2E` / `3B` ile `DistanceUntilNextOilChange` / `TimeUntilNextOilChange` DID yazımı.
- **Mercedes-Benz (`data/mercedes/cbf_parsed/IC_204.json`, 2,046 ASSYST kaydı):**
  - `IC_204` (Kombiinstrument): `2E 02 08` (Öldaten konstante Werte ASSYST), `2E 02 09` (Öldaten variable Werte), `2E 02 0A` / `2E 02 0B` (Wartungsdatensatz Teil 1 & 2 ASSYST PLUS), `2E 02 0C` (Grundparameter), `2E 05 00` (Interne ASSYST PLUS Daten), `2E 06 00..04` (Zwischenwerte / Ölresettabelle / Restlaufstrecke).
- **VAG (MQB / PQ, `17-Instruments`):**
  - ODX tabanlı adaptasyon (`0x2E`): `IDE00342` (ESI: Resetting ESI), `IDE00545` (SRI reset), WIV mesafe/zaman kanalları (`FIX`/`SIE`). Ham 2-byte DID'ler yazılım sürümüne göre ODX konteynerinden değişir (halka açık sabit tek DID yoktur).
- **BMW (`KOMBI` / `BDC` / `DME`, `data/bmw/ediabasx-docs-sgbd`):**
  - SGBD job'ı `CBS_RESET` (doğrulandı: `D62VM02A`, `D83BX7C0` vb.) + `CBS_DATEN_LESEN` / `CBS_RESET_DATEN_LESEN`. Ham UDS hex `0x31`/`0x2E` katmanı `.prg` BEST2 bytecode'undan yürütülür.
- **Fiat / Alfa / Jeep (`EDC17C69`, `MJD 6F3/8F3/9DF`):**
  - Dizel Multijet araçlarda **iki ayrı sıfırlama** gerekir: (1) Gösterge paneli (IPC) bakım kilometresi, (2) Motor beyni (ECM) **Oil Degradation / Yağ Degradasyon Sayacı** (sıfırlanmazsa yağ lambası yanıp söner ve `P119F`/`P1541` oluşur). Ham hex ID'ler MultiECUScan/AlfaOBD içinde kapalıdır.
- **PSA / Opel & Ford & Toyota & Hyundai/Kia:**
  - Çoğu PSA/Ford/Toyota modelinde yağ bakımı gösterge tuş kombinasyonu + BSI/PCM `0x2E`/`0x31` ile yapılır; `psa-re` içinde `BSM_2010` `0xDF01` yağ seviye sensörü ölçümü doğrulanmıştır; Ford/Toyota/Hyundai ham servis sıfırlama DID/RID'leri açık kaynakta yayınlanmamıştır.

### 3.3 DPF Zorunlu Rejenerasyon & Kül/Kömür Sayacı Sıfırlama
- **PSA Peugeot/Citroën/Opel + Fiat (Ducato/Scudo) (`data/stellantis/psa-re-parsed/diag/routines.json`, doğrulanmış OEM hex):**
  - `CMM/SID208` (Fiat Ducato / PSA Boxer-Jumper): **`31 01 40 59`** (`Forced regeneration of the particle filter, vehicle stationary`, start/stop/results).
  - `CMM/EDC17CP42`: **`31 01 B7`** (KWP/PSA short RID: `Forced regeneration vehicle stationary`).
  - `CMM/EDC17CP11`: **`31 01 B7`** (`Forced regeneration vehicle moving`).
  - `CMM/DCM62_F`: **`31 01 01`** (`Particle filter regeneration`).
- **Renault / Dacia (`data/ddt4all/ecu-json/`, 4,923 doğrulanmış kayıt):**
  - `5D00_AS1_M5Pt_EU6D`: `2E 30 D6` (Driven distance since last regen), `2E 30 D7` (Ash loading factor buffer), `2E 30 D9` (Engine on time since last regen), `31 01 03 26` (GPF service regeneration reset routine).
  - `AMD_Cluster`: `2E 01 27 00` (`DPFManualRegenMMI_CF`).
- **BMW (`N47`/`B47` DDE, `data/bmw/ediabasx-docs-sgbd`):**
  - SGBD job'ları `STATUS_REGENERATION_CSF`, `STEUERN_REGENERATION` (doğrulandı). Önemli: DDE yalnızca rejenerasyon isteği bayrağını aktif eder; gerçek yanma için sürüş/koşul matrisi (soğutma suyu `> 75°C`, yakıt `> 1/4`, aktif DPF sensör hatası olmaması) gerekir.
- **VAG (`01-Engine` EA288/EDC17/MD1):**
  - ODX tabanlı `0x31` rutin (`IDE00430` Service Regeneration of Particle Filter), `0x27` Security Access (yaygın olarak `27971` login kodu forumlarda raporlanır — `vehicle_verified: false`).
- **Zorunlu Güvenlik Önkoşulları (KOER Profili):**
  - Motor **çalışır durumda** (rölanti), araç hızı `0 km/h` (duran rejenerasyon), el freni çekili, şanzıman `P`/`N`, soğutma suyu `>= 70–75°C`, yakıt `>= %25`, açık alan (egzoz gazı `> 600°C` yangın riski!), sürekli `0x3E TesterPresent` + `0x31 03` durum izleme.

### 3.4 EPB (Elektronik Park Freni) Servis Modu Aç/Kapa & Kalibrasyon
- **Renault / Dacia (`data/ddt4all/ecu-json/ABSESCAPB_XEF_1.3_*.json`, 80 doğrulanmış kayıt):**
  - Bakım Modu Aç (Piston Geri Çek): **`31 11 00`** (`Routine.APB.Enter Maintenance Mode.start`), durum: **`31 11 01`**.
  - Bakım Modu Kapa (Kalibre Et): **`31 12 00`** (`Routine.APB.Exit Maintenance Mode.start`).
- **VAG (`53-Parking Brake` PQ35/PQ46 veya `03-ABS` MQB):**
  - **KWP2000 (Eski PQ):** Basic Settings (`04`) -> **Group 007** (Open/Retract), **Group 006** (Close), **Group 010** (Function/Calibration Test) — Ross-Tech Wiki doğrulandı.
  - **UDS (MQB):** `03-ABS` içinde `0x31` rutinleri: **`IDE03331`** (Start lining change mode) ve **`IDE03330`** (End lining change mode).
- **PSA / Opel (`data/stellantis/psa-re-parsed/diag/routines.json`):**
  - `APPLICATION_MOTORISED_CALIPERS` vb. motorize kaliper rutinleri mevcut.
- **BMW (`EMF`), Ford (`ABS 0x760`), Fiat (`EPB`), Toyota (`ECB`/`EPB`), Hyundai (`EPB0G0.xml`):**
  - Hyundai `EPB0G0.xml` yerel GDS4ALL arşivinde mevcut (`0x07D5`, `10 90`, `3E 00` çerçeveleri doğrulandı); BMW `EMF` SGBD job'ları (`STEUERN_WERKSTATTMODUS`) `ediabasx-docs-sgbd` içinde; Ford/Fiat/Toyota ham EPB hex RID'leri kapalı OEM veritabanlarındadır.
- **Kritik Önkoşul:** **Harici akü şarj cihazı / destek gücü (>= 12.5 V) ŞART**, park freni **serbest (OFF)** olmalı, kaliperler sökülüyken kapatma komutu ASLA gönderilmemeli!

### 3.5 Enjektör Kodlama (IMA / ISA / C2I QR Yazma `0x2E` / `0x31`)
- **Renault / Dacia (`data/ddt4all/ecu-json/`, 1,342 doğrulanmış kayıt):**
  - `CR61_470_*`: **`2E C1 13 <payload>`** (`DataWrite.IMA ISA init CRS14 write`) ve dCi ECU'larda silindir bazlı `3B` / `2E` C2I kod yazma komutları.
- **Mercedes-Benz (`data/mercedes/cbf_parsed/MED177.json`):**
  - **`2E C1 10 <payload>`** (`EEPROM Ablage der Hubkorrektur für Piezo Injektoren`).
- **PSA / Fiat (`data/stellantis/psa-re-parsed/diag/routines.json`):**
  - Enjektör test ve geri dönüş akış rutinleri doğrulanmış (`CMM/SID208` `0x0206` Injector 1 test, `CMM/DCM34` `0xA8` Injector return flow check, `CMM/DCM62_F` `0x02`/`0x03`); IMA yazımı `2E` DID'leri üzerinden yapılır.
- **VAG TDI, Fiat MJD/EDC17, Ford TDCi, Toyota Denso:**
  - Her silindir için 6–30 karakterlik alfanümerik IMA/C2I/QR kodu ASCII veya sıkıştırılmış hex olarak `0x2E` (veya KWP `0x3B`) ile yazılır, ardından doğrulama için `0x22` ile geri okunur (read-back verify) ve bazı Denso/Bosch ECU'larda `0x31` EEPROM commit rutini çalıştırılır. Önkoşul: **KOEO (`RPM == 0`), `10 03`, `0x27` Security Access**.

### 3.6 BMS Akü Kaydı (Battery Registration `0x2E` / `0x31`)
- **Mercedes-Benz (`data/mercedes/cbf_parsed/`, doğrulanmış OEM hex):**
  - `SAMR_231.json`: **`2E 05 62 00`** (`Index Ladungsbilanz Batteriewechsel zurücksetzen`).
  - `MED177.json`: **`2E C2 01 <2B>`** (`Durch Tester ermittelte bzw. Default-Kapazität der Batterie`).
- **Renault / Dacia (`data/ddt4all/ecu-json/`, 518 doğrulanmış kayıt):**
  - `BMS1_SED_SW510` / `BMS1_SW600`: **`31 01 B0 05 00`** (`RoutineControl_BatteryCellChangeUpdateCommand`).
- **BMW (`DME`/`DDE`/`BDC`, `data/bmw/ediabasx-docs-sgbd`):**
  - SGBD job'ı **`STEUERN_BATTERIETAUSCH_REGISTRIEREN`** (doğrulandı: `D62VM02A`, `D83BX7C0` vb.). Akü kapasitesi (Ah) veya tipi (AGM/EFB) değiştiyse önce VO/FA kodlaması (`CAS`/`FRM`/`BDC`), ardından kayıt rutini gerekir.
- **VAG (`19-CAN Gateway` MQB / `61-Battery Regulation` PQ):**
  - `0x2E` adaptasyon kanalı **`IDE01835`** (Rated battery capacity Ah, Technology AGM/EFB/Fleece, Manufacturer 3-harf, Serial Number 10-karakter).
- **Ford (`BCM 0x726`):** `0x31` BMS reset rutini (ham RID FORScan/FDRS içinde kapalı).

### 3.7 Direksiyon Açı Sensörü (SAS) Kalibrasyonu & Gaz Kelebeği Adaptasyonu (TBA)
- **Renault / Dacia (`data/ddt4all/ecu-json/`):**
  - **SAS (690 kayıt):** `ABSESCAPB_XEF_1.3`: **`31 02 00 00`** (Start calibration), **`31 02 01`** (Status), **`31 02 00 FF`** (Calibration to 0°).
  - **TBA (4,977 kayıt):** `5D00_AS1_M5Pt_EU6D`: **`31 01 03 04`** (Start), **`31 02 03 04`** (Stop), **`31 03 03 04`** (Status) — *Initialization of full closed learning value of accelerator & throttle position sensor*; `DCM34`: `2E 24 25..27` (Inlet throttle valve offset).
- **PSA (`data/stellantis/psa-re-parsed/diag/routines.json`):**
  - `CALIBRATION_STEERING_WHEEL_ANGLE_SENSOR` (11 doğrulanmış kayıt).
- **Mercedes-Benz (`data/mercedes/cbf_parsed/ars310.json`):**
  - **`2E 00 30 <10B>`** (`Lernwerte Lenkwinkel`).
- **VAG (`03-ABS` / `16-Steering` G85 & `01-Engine` TBA):**
  - Eski KWP2000: `01-Engine` Basic Settings **Group 060** (drive-by-wire TBA), `03-ABS` Security Access `40168` -> Basic Settings **Group 060** (G85). UDS MQB: `0x31` rutinleri (ODX tabanlı).
- **BMW:** SGBD job'ı `ABGLEICH_LENKWINKEL` (`SZL`/`DSC`).

### 3.8 Aktüatör / Çift Yönlü Çıkış Testleri (`0x2F` InputOutputControlByIdentifier & KWP `0x30`)
- **Protokol Standardı:**
  - **UDS `0x2F`:** `2F <DID_hi> <DID_lo> <ctrlParam> [controlState...]`
    - `0x00`: `returnControlToECU` (**ZORUNLU temizlik komutu!**)
    - `0x01`: `resetToDefault`
    - `0x02`: `freezeCurrentState`
    - `0x03`: `shortTermAdjustment` (aktüatörü sür: fan %, röle on/off, EGR %, ABS valf/pompa)
  - **KWP2000 `0x30`:** `30 <LID> <ctrlParam> [state...]` (Renault, eski Fiat/PSA, Toyota Techstream, Hyundai/Kia).
- **Yerel Doğrulanmış Gerçek OEM Aktüatör Havuzları:**
  - **Renault / Dacia (`data/ddt4all/ecu-json/`):** **191,585** UDS `0x2F` + **21,417** KWP `0x30` komutu! Örn. ABS hava alma: `ABSESC_X10527998`: **`30 01 20 FF FF`**, **`30 01 20 99 FF`**, **`30 01 20 99 BF`** (`OutputControl.Repair bleeding.ABS.3.01..03`).
  - **PSA / Opel / Fiat (`data/stellantis/psa-re-parsed/diag/ioctls.json`):** **2,888** gerçek `0x2F`/`0x30` aktüatör testi (klima rölesi `0x24`, yakıt pompası, fan, EGR, enjektör kesme, ABS valfleri) + `routines.json` `0xD9` (`Bleeding of the hydraulic circuit`).
  - **Mercedes-Benz (`data/mercedes/cbf_parsed/`):** **649** gerçek `0x2F` testi (örn. `pts_212` `2F FE 01 03 00` / `2F FE 01 00`) + `ABR2XT` ABS hava alma **`31 01 30 02 00`** (`Nacharbeitsentlueftung: Start` / `31 02 30 02` Stop / `31 03 30 02` Results).
  - **Hyundai / Kia (`data/hyundai/gds4all/decrypted_xef/`):** **24,779** `ActuationTest` kaydı, XML içinde ham KWP/CAN `<requestnode>` hex çerçeveleri mevcut.

---

## 4. Marka × Fonksiyon Boşluk Matrisi (Türkiye Ana Pazarı)

> **Durum Kodları:**
> - **YEREL-HEX:** Diskte doğrulanmış gerçek OEM hex mevcut (SQLite/Rust entegrasyonu bekliyor).
> - **YEREL-JOB:** Diskte doğrulanmış OEM job/IDE adı mevcut (ham hex için container/interpreter gerekir).
> - **KISMI:** Bazı ECU/platformlar var, diğerleri kapalı OEM veritabanında.
> - **KAPALI:** Açık kaynakta doğrulanmış ham hex yok (ticari/şifreli OEM aracı: ODIS/MES/FORScan/Techstream).

| Marka | `0x14` DTC Silme | Yağ / Servis Reset | DPF Regen & Reset | EPB Servis Modu | Enjektör IMA/C2I | BMS Akü Kaydı | SAS & TBA | `0x2F`/`0x30` Aktüatör & ABS Bleed | SGW / SFD / `0x27` Notu |
|---|---|---|---|---|---|---|---|---|---|
| **Renault / Dacia** | **YEREL-HEX** (`ddt4all`: 5,832) | **YEREL-HEX** (`31 01 50 02 00` vb., 1,344) | **YEREL-HEX** (`2E 30 D6..D9` vb., 4,923) | **YEREL-HEX** (`31 11 00`/`31 12 00`, 80) | **YEREL-HEX** (`2E C1 13` vb., 1,342) | **YEREL-HEX** (`31 01 B0 05 00`, 518) | **YEREL-HEX** (SAS `31 02 00 00`, TBA `31 01 03 04`) | **YEREL-HEX** (`2F`: 191k, `30`: 21k, ABS `30 01 20..`) | 2019+ Clio V / Captur II **SGW** kilitli |
| **PSA / Opel** | **YEREL-HEX** (`14 FF FF FF` + KWP) | **KISMI** (`psa-re` `0xDF01`, BSI `2E`) | **YEREL-HEX** (`psa-re` `0x4059`, `0xB7`, `0x01`) | **YEREL-HEX** (`psa-re` motorised calipers) | **KISMI** (testler `psa-re`, IMA `2E` sınırlı) | **KAPALI** (BSI/BECB `2E` kısmi) | **YEREL-HEX** (`psa-re` SAS 11 kayıt) | **YEREL-HEX** (`ioctls.json`: 2,888 + `0xD9` bleed) | `0x27` PSA 16-bit key (`psa_keys.inc` + `PyPSADiag` mevcut) |
| **Mercedes-Benz** | **YEREL-HEX** (`14 FF FF FF` + `31 01 FF 02/04`) | **YEREL-HEX** (`IC_204` ASSYST `2E 02 08..0C`, `2E 06 00..04`) | **KAPALI** (`CRD3` CBF yerel değil) | **KAPALI** (`ESP`/`ABR` EPB kısmi) | **YEREL-HEX** (`MED177` `2E C1 10`) | **YEREL-HEX** (`SAMR_231` `2E 05 62 00`, `MED177` `2E C2 01`) | **YEREL-HEX** (`ars310` `2E 00 30`) | **YEREL-HEX** (`cbf_parsed` `2F`: 649, `ABR2XT` bleed `31 01 30 02 00`) | `mbseedkey` (`seedkey_refs`: 3,040) mevcut |
| **BMW / Mini** | **YEREL-JOB** (`14 FF FF FF` + SGBD) | **YEREL-JOB** (`CBS_RESET`) | **YEREL-JOB** (`STATUS_REGENERATION_CSF`) | **YEREL-JOB** (`EMF` `STEUERN_WERKSTATTMODUS`) | **YEREL-JOB** (`ediabasx` 1,654 kayıt) | **YEREL-JOB** (`STEUERN_BATTERIETAUSCH_REGISTRIEREN`) | **YEREL-JOB** (`ABGLEICH_LENKWINKEL`) | **YEREL-JOB** (46,995 SGBD job) | Ham UDS hex için `.prg` interpreter (`ediabaslib`/`ediabasx` bridge) gerekir |
| **Hyundai / Kia** | **YEREL-HEX** (`14 FF 00` / `14 40 00` XML) | **KAPALI** (gösterge/OEM) | **YEREL-HEX** (GDS4ALL XML içinde) | **YEREL-HEX** (`EPB0G0.xml`) | **YEREL-HEX** (GDS4ALL XML içinde) | **KAPALI** | **YEREL-HEX** (GDS4ALL XML içinde) | **YEREL-HEX** (GDS4ALL 24,779 `ActuationTest` XML) | XML `<requestnode>` çıkarıcı yazılmalı |
| **VAG (VW/Audi/Skoda/Seat)** | **YEREL-HEX** (`14 FF FF FF` / KWP `14 00 00` / KWP1281 `0x05`) | **YEREL-JOB** (`IDE00342` / `IDE00545` ODX) | **YEREL-JOB** (`IDE00430` ODX) | **YEREL-JOB** (UDS `IDE03331/30`; KWP Grp `007/006/010`) | **KAPALI** (ODX) | **YEREL-JOB** (`19-GW` `IDE01835`) | **YEREL-JOB** (KWP Grp `060`, UDS ODX) | **KAPALI** (ODX `0x2F` Stellglied) | 2020+ MQB Evo **SFD/SFD2** token gerektirir; kullanıcı ODX parser (`odx.rs`) genişletilebilir |
| **Fiat / Alfa / Jeep** | **YEREL-HEX** (`14 FF FF FF` / KWP `14 FF 00`) | **KAPALI** (MES/AlfaOBD kapalı) | **KISMI** (Ducato `SID208` `0x4059` `psa-re`; `EDC17C69`/`MJD` kapalı) | **KAPALI** | **KAPALI** (`EDC17C69`/`MJD` kapalı) | **KAPALI** | **KAPALI** | **KISMI** (PSA-ortak modeller `psa-re`) | **2018+ FCA SGW** donanımsal bypass veya AutoAuth gerektirir |
| **Ford** | **YEREL-HEX** (`14 FF FF FF`) | **KAPALI** (FORScan/FDRS kapalı) | **KAPALI** | **KAPALI** | **KAPALI** | **KAPALI** | **KAPALI** | **KAPALI** | Legacy 3-byte LFSR `0x27` (`Ford-UDS-Studio-MAC` + `sid206-toolkit` indirildi); 2018+ HMAC-SHA1 |
| **Toyota / Lexus** | **YEREL-HEX** (`14 FF FF FF` / KWP `14 FF 00`) | **KAPALI** | **KAPALI** | **KAPALI** | **KAPALI** | **KAPALI** | **KAPALI** (Tc-CG pin / Techstream) | **KAPALI** (Techstream `.ddb` şifreli) | `.ddb` parser (`ddb2cat`) yerel mevcut; veri dosyaları kullanıcıya ait |

---

## 5. İndirilen & Doğrulanan Açık Kaynak Dosyalar (`data/staged/wp28_write_routines/`)

Tüm dosyalar gitignored `data/staged/wp28_write_routines/` altına `manifest.json` (URL + SHA-256 + lisans + `vehicle_verified: false`) ile kaydedildi:

| Kaynak Repo | Lisans | İndirilen Dosyalar | WP28 Değeri |
|---|---|---|---|
| `https://github.com/Radzio442/Ford-UDS-Studio-MAC` | `GPL-3.0` | `LICENSE`, `ecus.json`, `SECURITY_ACCESS.md`, `ecu_database.py`, `uds.py` | Ford `0x27` legacy 3-byte LFSR seçim sırası (DID `F111` prefix eşleştirme + doğrulanmış L1 anahtarları `IPC 0x720`, `ACM 0x727`, `APIM 0x7D0`) ve UDS istemci referansı |
| `https://github.com/barisuraz/sid206-toolkit` | `MIT` | `LICENSE`, `seedkey.py` | Ford/PSA Siemens SID206 `0x27` seed-key algoritması (MIT lisanslı, doğrudan Rust'a port edilebilir) |
| `https://github.com/Ol-Swamp-Donkey/ford-f150-ipc-securityaccess` | `unlicensed-public-github` | `README.md` | Ford 2019 IPC/RCM `0x27` L1 vs L3 güvenlik mimarisi & LFSR analizi |
| `https://github.com/Barracuda09/PyPSADiag` | `unlicensed-public-github` | `BSI_Write_Bench.csv`, `espmk100-uds.csv`, `SeedKeyAlgorithm.py` | PSA BSI yazma benchmark zonları, ESP MK100 UDS zonları ve PSA `0x27` seed-key algoritması |

---

## 6. Dead-End Ledger (Negatif / Kapalı / Engelli Sonuçlar — 2026-12-27)

| Hedef / OEM | URL / Kaynak | Kanal | Durum / Neden | Tarih |
|---|---|---|---|---|
| GitHub REST Search API (2. dalga) | `api.github.com/search/repositories` | API | HTTP 403 unauthenticated rate limit (10 req/min); `raw.githubusercontent.com` ve `search_web` ile devam edildi | 2026-12-27 |
| Fiat `EDC17C69` / `MJD 6F3/8F3/9DF` ham `0x31`/`0x2E` tabloları | MultiECUScan / AlfaOBD | Forum / Web | Şifreli/kapalı ticari veritabanı; açık kaynakta doğrulanmış ham hex tablo yok (yalnızca PSA-ortak Ducato/Scudo `SID208`/`DCM62` `psa-re` içinde mevcut) | 2026-12-27 |
| Ford `0x31` DPF / EPB / BMS ham RID tabloları | FORScan / Ford IDS-FDRS | Web / GitHub | Kapalı ticari/OEM veritabanı; açık kaynakta yalnızca `0x27` legacy LFSR ve UDS framing repoları var | 2026-12-27 |
| VAG MQB/PQ ham ODX `0x31`/`0x2E`/`0x2F` hex haritaları | ODIS / VCDS `.clb` / VW-erWin | Web / Wiki | `.clb` şifreli, ODX-D konteynerleri proprietary; yalnızca IDE/ENG adları (`IDE03331/30`, `IDE00342`, `IDE01835`, `IDE00430`) ve KWP2000 grup numaraları (`006/007/010/060`) halka açık | 2026-12-27 |
| Toyota Techstream Active Test (`0x30`/`0x2F`) & Utility (`0x31`) | Techstream `.ddb` / GTS+ | Yerel / GitHub | `.ddb` veritabanları ticari/şifreli; `ddb2cat` sadece parser sağlar | 2026-12-27 |
| `erdesigns-delphi-obd` aktüatör ID'leri | `data/global/erdesigns-delphi-obd/catalogs/*.json` | Yerel SQLite | `0x0301..0x0305` tüm markalarda özdeş ardışık sentetik yer tutucular — gerçek araçta KULLANILMAMALI | 2026-12-27 |
| `Barracuda09/PyPSADiag/LICENSE` | `raw.githubusercontent.com/.../LICENSE` | GitHub | HTTP 404 (lisans dosyası yok -> `unlicensed-public-github` olarak işaretlendi) | 2026-12-27 |

---

## 7. WP28 Uygulama Paketi İçin Net Rust / SQLite / Python Önerileri

Aşağıdaki 6 iş paketi doğrudan mevcut yerel verileri ve Rust çekirdeğini Launch seviyesine taşır (hiçbiri `RealReadOnly` varsayılanını zayıflatmaz):

1. **WP28-A — KWP2000 & UDS `0x14` Düzeltmesi (`crates/openlaunch-core/src/kwp.rs`, `uds.rs`):**
   - `KwpClient::clear_dtcs()` -> 2-byte `groupOfDTC` (`clear_dtcs_group(&mut self, group: [u8; 2])`, varsayılan `[0xFF, 0x00]`, VAG/Fiat için `[0x00, 0x00]`, Hyundai şasi için `[0x40, 0x00]`).
   - `UdsClient::clear_dtcs_group(&mut self, request_id: u32, group: [u8; 3])` ekle; `clear_dtcs()` bunu `[0xFF, 0xFF, 0xFF]` ile çağırsın.
   - KWP2000 & UDS `0x14` için `0x78 ResponsePending` + `clear_backup.rs` SHA-256 pre-clear yedekleme garantisi testlerle doğrulansın.
2. **WP28-B — Yerel OEM Rutin & Aktüatör İndeksleme (`tools/build_unified_sqlite.py`):**
   - **`data/ddt4all/ecu-json/`** (5,674 ECU): Seçici/akışlı (streaming) Python indeksleyici ile yalnızca `0x14`, `0x2E` (servis/kalibrasyon etiketli), `0x2F`, `0x30`, `0x31` rutin/aktüatör kayıtlarını `routines` tablosuna aktar (~100k+ gerçek Renault/Dacia/Nissan komutu; cold-load etkilemez çünkü SQLite indeksli!).
   - **`data/mercedes/cbf_parsed/`** (21 ECU): 3,682 gerçek Mercedes `0x2E`/`0x2F`/`0x31` servisini `routines` tablosuna aktar.
   - **`data/stellantis/psa-re-parsed/diag/ioctls.json`**: 2,888 gerçek PSA/Fiat/Opel `0x2F`/`0x30` aktüatör testini `routines` (`kind='psa_re_ioctl'`) altında da erişilebilir yap.
   - **`data/hyundai/gds4all/decrypted_xef/`**: XML `<actuationtest>` ve `<addfunction>` içindeki ham `<requestnode request="..."/>` hex çerçevelerini `routines.extra` içine çıkar.
   - **`erdesigns-delphi-obd`** sentetik `0x0301..0x0305` kayıtlarını `tier='synthetic_placeholder'` ile işaretle ve gerçek araç seçiminden hariç tut.
3. **WP28-C — Güvenli `RealService` / `RealWrite` Önkoşul Profilleri (`write_preflight.rs`, `transport.rs`):**
   - `RealReadOnly` varsayılan ve dokunulmaz kalır.
   - `PreflightProfile` enum'u ekle:
     - `KoeoStandard` (`V >= 11.8 V`, `RPM == 0`, `speed == 0`): `0x2E` yazma, yağ reset, IMA kodlama, BMS kayıt, SAS/TBA.
     - `KoeoHighVoltage` (`V >= 12.5 V` + akü şarj cihazı uyarısı, `RPM == 0`, `speed == 0`): EPB bakım modu aç/kapa & kalibrasyon.
     - `KoerStationary` (`RPM > 400`, `speed == 0`, `coolant >= 70°C`, açık alan/el freni onayı): DPF zorunlu rejenerasyon, enjektör kesme, çalışan motor aktüatör testleri.
   - `0x2F` için RAII **`IoControlGuard` (`Drop`)**: Test bitiminde, zaman aşımında veya Ctrl+C/hata anında otomatik `2F <DID> 0x00` (`ReturnControlToECU`) gönderir.
   - `0x31` uzun rutinler (DPF regen, ABS bleed, EPB) için `0x3E 0x80` (TesterPresent suppressPosRsp) + `0x31 0x03` (RequestRoutineResults) döngüsü.
4. **WP28-D — `functions.rs` & `actuation.rs` Gerçek OEM Katalog Bağlantısı:**
   - Simülatör sabitlerine ek olarak SQLite `routines` tablosundan `(brand, ecu, category)` sorgusuyla gerçek OEM rutin/aktüatör listeleme, önkoşul/güvenlik/SGW bilgisini CLI ve Web GUI'de gösterme; her kayıtta `vehicle_verified: false` rozeti.
5. **WP28-E — Ford & PSA `0x27` Seed-Key Genişletmesi (`crypto_seedkey.rs`, `seedkey_db.rs`):**
   - MIT lisanslı `sid206-toolkit/seedkey.py` + `Ford-UDS-Studio-MAC` DID `F111` prefix seçici mantığını (vektör testleriyle) Rust'a ekle; `vehicle_verified: false`.
6. **WP28-F — SGW / SFD Algılama & Kullanıcı Rehberi:**
   - FCA/Stellantis SGW (2018+), Renault SGW (2019+), VAG SFD/SFD2 (2020+) için NRC `0x33`/`0x35`/`0x7E` veya gateway DID imzası algılandığında net Türkçe/İngilizce uyarı ver (kırma/bypass girişimi asla yapma).

---

*Not: Bu rapor tamamen araştırma ve planlama kapsamındadır; hiçbir `.rs` dosyası düzenlenmemiştir ve tüm dış/yerel OEM verileri `vehicle_verified: false` olarak korunmuştur.*
