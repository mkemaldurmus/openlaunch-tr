# WP32 Derin Araştırma Raporu 3 — Opel (GM GMLAN & Stellantis EMP2) + VW/VAG: Servis Sıfırlama & Aktüatör Çıkış Testleri

**Tarih:** 2026-12-28  
**Durum:** Araştırma & staging tamamlandı (`.rs` / `.py` / `PLAN.md` / SQLite değiştirilmedi)  
**Staging Dizini (gitignored):** [`data/staged/wp32_deep_hunt/opel_vw/`](file:///home/kemal/Desktop/openlaunch-tr/data/staged/wp32_deep_hunt/opel_vw/)  
**Manifest:** [`manifest.json`](file:///home/kemal/Desktop/openlaunch-tr/data/staged/wp32_deep_hunt/opel_vw/manifest.json) (15 kayıt, SHA-256, URL, lisans, commit, `vehicle_verified: false`)

---

## 1. Özet & Yerel SQLite Başlangıç Durumu (`mode=ro`)

`data/openlaunch_unified.sqlite` (`routines` tablosu, toplam `169.985` satır) üzerinde salt-okunur baz ölçüm:

| Marka / Filtre | Toplam Satır | Kaynak Dağılımı & Gerçeklik Notu |
|---|---:|---|
| `gm` (`%gm%`: `41`, `opel`: `0`, `vauxhall`: `0`) | **39** | `28` `uds_routine` + `11` `actuator_test` (`erdesigns-delphi-obd/catalogs/gm.json` — sentetik/placeholder adlar: `watts_to_freedom_demo`, `crab_walk_demo`, `corvette_front_lift`!), + `2` `service_routine`. **Gerçek GMLAN `$AE`/`$3B` sayısı: `0`.** |
| `vag` (`%vw%`: `17`, `%audi%`: `18`, `%skoda%`: `3`, `%seat%`: `3`) | **1.058** | `536` `uds_routine` + `340` `actuator_test` (`erdesigns-delphi-obd/catalogs/vw.json` — sıralı `0F50`/`0F51`/`0F52` sentetik katalog!) + `182` `kwp1281_formula`. **Gerçek CAN-trace/açık-kaynak doğrulanmış UDS `0x2E`/`0x2F`/`0x31` rutin sayısı: `0`.** |
| `psa` / `stla` | **3.791 / 327** | `2.202` `psa_re_ioctl_routine` (`psa-re-parsed/diag/ioctls.json`), `1.105` `psa_re_routine` (`routines.json`), `477` `psa_bsi_write_bench`, `7` `psa_espmk100_uds`, + `327` `erdesigns-delphi-obd/catalogs/stellantis.json`. |

> [!WARNING]
> `erdesigns-delphi-obd` (`gm.json`, `vw.json`, `stellantis.json`) içindeki sıralı ID'ler (`0301`–`030A`, `03B0`–`03B9`, `0F50`–`0F59`) ve demo isimleri gerçek donanımda **kesinlikle gönderilmemelidir**. Tüm ithal edilen yeni komutlar `vehicle_verified: false` kalmalıdır.

---

## 2. Zorunlu `url_ledger.py check` Sonuçları (WP29)

Web'den veri/repo çekmeden önce tüm aday URL'ler kontrol edildi:

| URL | Durum | Aksiyon |
|---|---|---|
| `https://github.com/jbsanderson92/openECU` | `NEW_URL` | Shallow clone → `opel_vw/jbsanderson92-openECU` |
| `https://github.com/jbsanderson92/openLAN93ng` | `NEW_URL` | Shallow clone → `opel_vw/openlan93ng/openLAN93ng` |
| `https://github.com/jbsanderson92/openTCS` | `NEW_URL` | Shallow clone → `opel_vw/openlan93ng/openTCS` |
| `https://github.com/jbsanderson92/openEHPS` | `NEW_URL` | Shallow clone → `opel_vw/openlan93ng/openEHPS` |
| `https://github.com/jbsanderson92/openAHL` | `NEW_URL` | Shallow clone → `opel_vw/openlan93ng/openAHL` |
| `https://github.com/jbsanderson92/openBCM` | `NEW_URL` | Shallow clone → `opel_vw/openlan93ng/openBCM` |
| `https://github.com/jbsanderson92/openMIU` | `NEW_URL` | Shallow clone → `opel_vw/openlan93ng/openMIU` |
| `https://github.com/jbsanderson92/openEUC` | `NEW_URL` | Shallow clone → `opel_vw/openlan93ng/openEUC` |
| `https://github.com/jbsanderson92/openREC` | `NEW_URL` | Shallow clone → `opel_vw/openlan93ng/openREC` |
| `https://github.com/jbsanderson92/openACC` | `NEW_URL` | Shallow clone → `opel_vw/openlan93ng/openACC` |
| `https://github.com/jbsanderson92/openTCM` | `NEW_URL` | Shallow clone → `opel_vw/openlan93ng/openTCM` |
| `https://github.com/jbsanderson92/openACM` | `NEW_URL` | Shallow clone → `opel_vw/openlan93ng/openACM` |
| `https://github.com/roffe/gocan` | `NEW_URL` | Shallow clone → `opel_vw/roffe-gocan` |
| `https://github.com/AKJ7/CANExplorer` | `NEW_URL` | Shallow clone → `opel_vw/AKJ7-CANExplorer` |
| `https://raw.githubusercontent.com/secdev/scapy/master/scapy/contrib/automotive/gm/gmlan.py` | `NEW_URL` | Tek dosya indirildi → `opel_vw/scapy_gmlan.py` |
| `https://github.com/roffe/hcd` | `NEW_URL` | Yalnız keşfedildi (indirilmedi) |
| `https://github.com/secdev/scapy` | `NEW_URL` | Yalnız `gmlan.py` tek dosyası alındı |
| `https://github.com/gmenounos/kw1281test` | `SKIP` (`DOWNLOADED_TOOL_OR_REF`) | Tekrar taranmadı |
| `https://github.com/EliasTuning/KWP2000-CAN` | `SKIP` (`DOWNLOADED_TOOL_OR_REF`) | Tekrar taranmadı |
| `https://github.com/perkthefox/mqb_contitool` | `SKIP` (`DOWNLOADED_INGESTED`, rows=773) | Tekrar taranmadı |
| `https://github.com/bri3d/VW_Flash` | `SKIP` (`CHECKED_NO_DATA`, rows=0) | Tekrar taranmadı |
| `https://github.com/erdesigns-eu/Delphi-OBD` | `SKIP` (`DOWNLOADED_INGESTED`, rows=95825) | Tekrar taranmadı (sentetik notu eklendi) |
| `https://github.com/PabloSoage/opendash` | `SKIP` (`DOWNLOADED_INGESTED`, rows=52) | Yerel kopya incelendi! |
| `https://github.com/hjtrbo/GM-ECU-Simulator` | `SKIP` (`DOWNLOADED_INGESTED`, rows=962) | Tekrar taranmadı |
| `https://github.com/zombieCraig/uds-server` | `SKIP` (`DOWNLOADED_TOOL_OR_REF`, rows=0) | Tekrar taranmadı |

*(Not: Görev kuralı gereği SQLite'a dokunulmadığı için `url_ledger.py sync --strict` çalıştırılmadı; bir sonraki entegrasyon WP'sinde yukarıdaki 15 `NEW_URL` kaydı işlenmelidir.)*

---

## 3. GM-Opel (`2004–2019`): YENİ Gerçek GMLAN `$AE` (`DeviceControl`) & `$3B` Bulguları

### 3.1 Büyük Keşif: `openLAN93ng` Temiz-Oda Spesifikasyon Suite'i (`MIT`, 12 Repo Staged)
GM Epsilon / GMLAN mimarisi (**Saab 9-3 9440 / Opel Vectra C / Signum / Astra H / Zafira B** ile paylaşılan protokol ve modül ailesi) için **MIT lisanslı** gerçek `$AE` (`DeviceControl`) ve `$3B` (`WriteDataByIdentifier` / `THALIS`) tabloları indirildi:

| Repo | Modül | Commit | Lisans | `$AE` Satır Sayısı (otomatik tablo tarama) | `$3B` Satır Sayısı | Not |
|---|---|---|---|---:|---:|---|
| `jbsanderson92-openECU` | ECM (Trionic 8, `0x7E0`/`0x7E8`) | `c79cf626` | `MIT` | **29** (22 aktüatör + `$AE 16` reset) | **1** | `0x3B 0x04` ECM Market, 36 `$1A`/Mode `$01` PID |
| `openTCS` | ABS/TCS/ESP (`0x243`) | `46667288` | `MIT` | **4** (3 gerçek CPID) | 0 | `0xC0` pump/solenoid, `0xC3` yaw zero cal (`$27` gated) |
| `openMIU` | IPC / Cluster (`0x24C` / I-Bus) | `334555fd` | `MIT` | **9** (8 CPID) | **67** | Gösterge & odometer/yakıt config |
| `openBCM` | BCM (I + P Bus) | `f7c7adec` | `MIT` | **11** | **20** | Active-low `0xFF` `$AE` release |
| `openEUC` (`openUEC`) | UEC (Ön Elektrik Merkezi) | `284503d0` | `MIT` | **21** (20 CPID + `$AE F0` reset) | **13** | Ön aydınlatma/röle |
| `openREC` | REC (Arka Elektrik Merkezi) | `242b1615` | `MIT` | **23** (22 CPID + `$AE F0` reset) | **4** | Arka aydınlatma/PROFET PWM |
| `openTCM` | TCM (`AW55-50SN`/`AF40`) | `820ac2d9` | `MIT` | **16** | **1** | Şanzıman |
| `openAHL` | AFL Bi-Xenon (`0x249`) | `3d0bcf2e` | `MIT` | **2** | **4** | `CPID 0x01` (`0x0102` release) |
| `openACC` | Klima (I-Bus) | `ef6837dc` | `MIT` | *(bölüm başlığı farklı; README'de 63 girişli `$AE` tablosu belirtiliyor)* | **14** | Manuel parser ile 63 satır çekilmeli |
| `openACM` | Airbag/SDM (`0x257`) | `0f3bfddc` | `MIT` | 0 | **52** | `THALIS` squib/config |
| `openEHPS` | EHPS (`0x244`) | `ee8c634c` | `MIT` | 0 | 0 | 15 `$1A` DID |
| `openLAN93ng` | Master Mimari | `8d74b226` | `MIT` | 0 | 0 | Topoloji, `$27` akışı, GMLAN zamanlama |

### 3.2 Doğrudan Hex Örnekleri — `openECU` (`0x7E0` → `0x7E8`, `MIT`, `vehicle_verified: false`)

| CPID | Aktüatör / Fonksiyon | `param_len` | Aktifleştir | Bırak | Session | `$27` | `0x3E` Keep-Alive |
| :---: | :--- | :---: | :---: | :---: | :---: | :---: | :---: |
| `0x01` | Charge Air Bypass Solenoid Valve | `1` | `0x01` | `0x00` | `0x10:0x02` | Hayır | `2000 ms` |
| `0x04` | EVAP Canister Close / Vent Valve | `1` | `0x01` | `0x00` | `0x10:0x02` | Hayır | `2000 ms` |
| `0x05` | EVAP Canister Purge Valve (50%) | `2` | `0x01F4` | `0x0000` | `0x10:0x02` | Hayır | `2000 ms` |
| `0x06` | MIL Check Engine Telltale | `1` | `0x01` | `0x00` | `0x10:0x02` | Hayır | `2000 ms` |
| `0x07` | Fuel Pump Relay Prime Override | `2` | `0x03E8` | `0x0000` | `0x10:0x02` | Hayır | `2000 ms` |
| `0x08` | Upstream O2 Sensor 1 Heater (50%) | `2` | `0x0032` | `0x0000` | `0x10:0x02` | Hayır | `2000 ms` |
| `0x09` | Downstream O2 Sensor 2 Heater (50%) | `2` | `0x0032` | `0x0000` | `0x10:0x02` | Hayır | `2000 ms` |
| `0x0A` | A/C Compressor Clutch Relay | `1` | `0x01` | `0x00` | `0x10:0x02` | Hayır | `2000 ms` |
| `0x0B` | Turbo Boost Control APC Valve (50%) | `2` | `0x01F4` | `0x0000` | `0x10:0x02` | Hayır | `2000 ms` |
| `0x0C` | Radiator Cooling Fan Stage 1 / Stage 2 | `1` | `0x01` / `0x02` | `0x00` | `0x10:0x02` | Hayır | `2000 ms` |
| `0x0E` | Electronic Throttle Blade Sweep | `1` | `0x01` | `0x00` | `0x10:0x02` | Hayır | `2000 ms` |
| `0x10` | Fuel Injector Cyl 1 / 2 / 3 / 4 | `1` | `0x01`/`0x02`/`0x04`/`0x08` | `0x00` | `0x10:0x02` | Hayır | `2000 ms` |
| `0x11` | Ignition Coil Cyl 1 / 2 / 3 / 4 | `1` | `0x01`/`0x02`/`0x04`/`0x08` | `0x00` | `0x10:0x02` | Hayır | `2000 ms` |
| `0x13` | Reset Fuel Trim Adaptations | `0` | — | — | `0x10:0x02` | Hayır | `2000 ms` |
| `0x14` | Reset Misfire & Knock Counters | `0` | — | — | `0x10:0x02` | Hayır | `2000 ms` |
| `0x16` | Post-Flash ECU Reset (`02 AE 16`) | `0` | — | — | Programming | Evet | — |

### 3.3 Doğrudan Hex Örnekleri — `openTCS` ABS/ESP (`0x243`, `MIT`, `vehicle_verified: false`)

| CPID | Fonksiyon | `param_len` | Aktifleştir | Bırak | `$27` |
| :---: | :--- | :---: | :---: | :---: | :---: |
| `0xC0` | TCS/ESP Hydraulic Pump Motor Relay Test | `2` | `0x0202` | `0x0000` | Hayır |
| `0xC0` | TCS/ESP Solenoid Valve Relay Test | `2` | `0x0101` | `0x0000` | Hayır |
| `0xC3` | TCS/ESP Yaw & Lateral Sensor Zero Cal | `1` | `0x08` | `0x00` | **Evet** |

### 3.4 Yerel `data/gm/` İçinden Bulunan Ek Altın Kayıtlar
- **`PabloSoage-opendash/android/src/test/java/com/varuna/opendash/obd/ActuatorsTest.kt` (GDS2 Capture!):**
  - Opel/GM ECM (`0x7E0`) **EGR Valve**: `AE 1C 80 vv 00 00 00` (`0..100%`, scale `0.3922 %/count`; doğrulanmış GDS2 baytları: `50% -> 0x7F`, `95% -> 0xF2`).
- **`mattatcha-gmlan/GMLAN_29bit.h` & `GhostTypes-GMLanDebug/util/translation/LsLan.cs`:**
  - `GMLAN_ARBID_ENG_TRANS_OIL_LIFE_RESET_REQ = 0x9A` (29-bit GMLAN ID `0x101340`).
- **GMW3110 Corporate `CPID $FE`:** Theft Deterrent Relearn (`Byte 1 Bit 7`), Theft Deterrent EEPROM Access (`Byte 1 Bit 6`).
- **GMLAN Protokol Referansları (staged):**
  - `roffe-gocan/gmlan/gmlan.go` (`MIT`): `DeviceControl ($AE)`, `DeviceControlWithCode`, `0x10 0x03` (`enableDTCsDuringDeviceControl`), `0x3B` write.
  - `AKJ7-CANExplorer` (`MIT`): `can_explorer/gui/gmlan.py` (`0x3B` / `0x1A` GUI) + `docs/user-guide/kwp2000-tp20.md`.
  - `scapy_gmlan.py` (`GPL-2.0-only`): `GMLAN_DC` (`0xAE` → `0xEE` positive response) paket dissector'ü.

> **Eksik Kalan GM-Opel Kalemleri:** Astra J/K & Insignia A/B için GDS2'den yakalanmış **DPF zorunlu rejenerasyon**, **EPB servis modu**, **ABS otomatik hava alma** ve **Oil Life Reset `$3B`/`$AE` spesifik DID/CPID** hex dizileri herkese açık repolarda bulunamadı (canlı GDS2/OP-COM CAN trace gerekir).

---

## 4. Stellantis-Opel (`2017–2026`: Corsa F, Astra L, Mokka B, Combo E, Crossland, Grandland)

- Yerel `data/stellantis/psa-re-parsed/diag/` altında `dids.json`, `ioctls.json`, `lids.json`, `routines.json` mevcut (`routines` tablosunda `2.202` IOCTL + `1.105` rutin + `477` `BSI_Write_Bench.csv`).
- Web aramalarında (`FR`/`EN`: `"remise à zéro"`, `"vidange"`, `"FAP"`, `"AdBlue"`, `"31 01"`, `"2E"`, `"2F"`) mevcut `psa-re-parsed` dışında **yeni açık hex tablosu** bulunmadı. 1.5 BlueHDi AdBlue/SCR ve FAP sıfırlama rutinleri son kullanıcı forumlarında yalnızca menü adımları olarak geçmektedir; ham `0x31 01 xx xx` hexleri için canlı DiagBox/CAN yakalaması gereklidir.

---

## 5. VW / Audi / Škoda / SEAT (KWP1281, KWP2000/TP2.0, UDS `PQ35`/`MQB`/`MQB-Evo`)

### 5.1 Yerel `data/vag/` Taraması
- `data/vag/ross-tech/procedures_and_coding.json` (`785` sayfa) içinde **28 doğrudan eşleşen prosedür sayfası** var (`SRI Reset Procedure`, `Throttle Body Alignment (TBA)`, `VW Passat (3C) Parking Brake`, `Diesel Particle Filter Emergency Regeneration`, `Battery Replacement` vb.) — ancak bunlar SQLite `routines` tablosuna aktarılmamış ve çoğu ham hex çerçeve yerine VCDS kanal/grup numaraları içeriyor.
- `data/vag/wp23_deep_hunt/kwp1281-vwtp20-converter/KWP1281-VWTP2.0_converter_ESP32/responses.h` KWP1281 ↔ VWTP2.0 `0101` (basic settings), `0102` (fixed output tests), `0107` (selective output tests) eşleşmelerini doğruluyor.

### 5.2 Doğrulanmış Protokol & Kanal Eşleşmeleri (SFD Öncesi / SFD'siz)

| Sistem | Protokol | Modül / CAN ID | Kanal / `IDE` / Prosedür | Not |
|---|---|---|---|---|
| **SRI / Yağ Sıfırlama** | KWP2000 | `17-Instruments` | Kanal **`02`** (Reset=`0`), **`40`** (km since service ×100), **`41`** (days since service), **`42`** (min km), **`43`** (max km), **`45`** (oil quality) | Ross-Tech doğrulamalı; ham KWP hex çerçevesi ODIS/VCDS trace ile doğrulanmalı |
| **WIV / ESI Sıfırlama** | UDS | `17-Instruments` (`0x714` / `0x77E`) | **`IDE00342`** (`ESI: Resetting ESI` → `Reset`), **`IDE03349`** (`FIX: Max distance until next mileage-related inspection`), **`IDE03351`/`IDE03352`** (distance/time since last) | Ham `0x2E`/`0x31` 2-bayt DID eşleşmesi açık GitHub'da **yok** (ODX/VCDS trace gerekli) |
| **EPB Fren Balata Değişimi** | UDS | `03-ABS Brakes` (`0x713` / `0x77D`) | Security Access `40168` → Basic Settings: `Start lining change mode` / `End lining change mode` → arıza kodu `C1011` | MQB Golf 7/Octavia'da `53-EPB` yerine `03-ABS` içinde! |
| **Çıkış Testleri (`Stellglieddiagnose`)** | UDS | Tüm modüller | `0x2F` (`0x00` returnControlToEcu, `0x01` resetToDefault, `0x03` shortTermAdjustment) & `0x31` (`0x01` Start, `0x02` Stop, `0x03` Results) | VAG'a özel `0x2F`/`0x31` gerçek DID/RID listeleri açık kaynakta dağınık; sentetik `vw.json` kullanılmamalı |

---

## 6. Ölü-Uç Defteri (Dead-End Ledger — 2026-12-28)

| Hedef / OEM | URL / Sorgu | Kanal | Durum / Sebep | Tarih |
|---|---|---|---|---|
| GM/Opel & VAG (`0x2F`/`0xAE`/`0x31`) | `site:gitlab.com OR site:codeberg.org ...` | Web Search | `0` sonuç — indekslenmiş açık repo yok | 2026-12-28 |
| GM/Opel GMLAN `0x3B`/`0xAE` | `site:github.com "GMLAN" "3B" OR "AE" ...` | Web Search | Tool error (`no summary returned`) | 2026-12-28 |
| VAG `2E F1 90` / `2F` gists | `site:github.com OR site:gist.github.com ...` | Web Search | Tool error (`no summary returned`) | 2026-12-28 |
| VAG KWP2000 `0x30`/`0x31`/`0x3B` | `site:github.com "kwp2000" "0x30" OR "0x31" ...` | Web Search | Tool error (`no summary returned`) | 2026-12-28 |
| `pcmhacking.net` `$AE` / `CPID` | `site:pcmhacking.net "AE" "CPID" ...` | Web Search | Yanlış eşleşme (`AE` = Acceleration Enrichment, `CPID` = BCM EEPROM bloğu) | 2026-12-28 |
| `erdesigns-eu/Delphi-OBD` (`gm.json`, `vw.json`) | Yerel SQLite `routines` | Local Audit | Sentetik/placeholder ID'ler (`03B0..`, `0F50..`, `watts_to_freedom_demo`) — gerçek araçta **kullanılamaz** | 2026-12-28 |
| Opel Astra J/K / Insignia DPF & EPB ham hex | Açık GitHub / forumlar | Web Search | Açık kaynakta GDS2/OP-COM CAN trace dump yok; canlı yakalama gerekir | 2026-12-28 |
| PSA-Opel 1.5 BlueHDi AdBlue/FAP yeni `31 01` hex | FR/EN web araması | Web Search | `psa-re-parsed` dışında yeni açık hex tablosu bulunmadı | 2026-12-28 |
| VW MQB `IDE00342` / `Start lining change mode` ham hex | Açık GitHub | Web Search | Sadece VCDS/ODIS mantıksal adları ve prosedürleri mevcut; ham `2E`/`31` DID hexleri yok | 2026-12-28 |

---

## 7. Sonraki Entegrasyon Önerisi (Uygulama WP'si İçin)

1. **`tools/import_openlan93ng.py` yaz:** Staged `jbsanderson92-openECU` + `openlan93ng/*` (özellikle `openACC`'nin 63 satırlık `$AE` tablosu dahil!) `README.md` tablolarını parse edip `routines` (`kind='gmlan_ae_device_control'`) ve `proxi_coding` (`kind='gmlan_3b_config'`) tablolarına `license='MIT'`, `vehicle_verified=false` ile ekle.
2. **`PabloSoage-opendash` GDS2 EGR komutunu ekle:** `AE 1C 80 vv 00 00 00` (`0x7E0`).
3. **`data/vag/ross-tech/procedures_and_coding.json` (28 servis/aktüatör sayfası):** İstenirse referans prosedür olarak (`ham hex yok` etiketiyle) indeksle.
4. **URL Ledger senkronizasyonu:** Bölüm 2'deki 15 `NEW_URL` kaydını `tools/url_ledger_tool_refs.json` / ingestor'a bağlayıp `python3 -B tools/url_ledger.py sync --strict` çalıştır.
