# WP34 VAG Derin Araştırma — Seat/Skoda DTC ve VW/Audi/Seat/Skoda Rutin Boşlukları

**Tarih:** 2026-12-28  
**Durum:** Araştırma & staging tamamlandı; **hiçbir `.rs` dosyası, `data/openlaunch_unified.sqlite`, `PLAN.md`, git commit/push değiştirilmedi**  
**Staging dizini (gitignored):** `data/staged/wp34_vag/`  
**Yapılandırılmış JSON çıkarımları:** `data/staged/wp34_vag/extracted/` (9 JSON + `README.md`)  
**Ana rapor:** `docs/WP34_HUNT_VAG_ROUTINES_AND_DTC.md`

> **Dürüst özet:** İki boşluk da araştırıldı; ancak **istenen servis fonksiyonları için (DPF servis regen, EPB balata değişim modu, batarya kodlama, TBA, G85/SAS, DSG basic settings, enjektör IMA, ABS bleed) açık/kaynaklı bir ham UDS `0x31` RID'i bulunamadı.** Bunun yerine (a) Seat/Skoda'yı açıkça kapsayan yerel VCDS label dosyalarında gerçek KWP/Coding-II/adaptation/basic-setting kanal ve grup numaraları, (b) VAG UDS `0x31` RID haritaları (Scapy, J533 gateway, AL551, vagcan registry kanıtı) ve (c) Seat/Skoda marka etiketli DTC listeleri (Smart69, 1.267 + 578; ancak **all-rights-reserved ve sadece ilk 40 açıklamalı**) çıkarıldı. Tüm kayıtlar `vehicle_verified: false`.

---

## 1. Yönetici Özeti

### 1.1 Sicil / SQLite başlangıç durumu (`mode=ro`)

| Marka | `routines` toplam | `routines` türleri | `dtcs` | `dtcs` tekil kod | `dids_pids` | `proxi_coding` | `ecus` |
|---|---:|---|---:|---:|---:|---:|---:|
| `vag` | **1.064** | `uds_routine=536`, `actuator_test=340`, `kwp1281_formula=182`, `vag_ross_tech_guide=6` | **3.382** | 3.333 | 8.356 | 14.649 | 127 |
| `volkswagen` | **0** | — | **15.167** | 12.829 | **46.442** | **18.386** | 1.291 |
| `audi` | **0** | — | **129** | 129 | **27.428** | **1.565** | 81 |
| `skoda` | **0** | — | **0** | 0 | **2.766** | **1.069** | 23 |
| `seat` | **0** | — | **0** | 0 | **7.428** | **905** | 20 |
| `porsche` | **280** | `uds_routine=141`, `actuator_test=139` | **261** | 260 | **10.242** | **31** | 177 |

Not: `vag` satırındaki `1.064` rutinin tamamı gerçek marka-bazlı VAG servis rutini değildir:

- **876 satır = `data/global/erdesigns-delphi-obd/catalogs/vw.json`** (`536 uds_routine + 340 actuator_test`): WP32 tarafından **sentetik/placeholder** olarak reddedildi; gerçek araçta gönderilmemelidir.
- **182 satır = `data/vag/wp23_deep_hunt/kline-kwp1281-lib/src/KLineKWP1281Lib.cpp`**: KWP1281 ölçüm formülü çözücüleri (`kwp1281_formula`), servis rutini değil.
- **6 satır = `data/vag/ross-tech/procedures_and_coding.json`**: WP32'de eklenen Ross-Tech prosedür özetleri (`vag_ross_tech_guide`).
- **`volkswagen` / `audi` / `skoda` / `seat` altında gerçek UDS/KWP servis rutini satırı: 0.**

Böylece araştırma başlangıcındaki iki boşluk doğrulandı: **VW/Audi/Seat/Skoda `routines=0`** ve **Seat/Skoda `dtcs=0`**.

### 1.2 Bu turda bulunan net çıktılar

| Alan | Bulgular | Durum |
|---|---|---|
| **Seat/Skoda'ya uygulanabilen yerel KWP label komutları** | `03G-906-018-DT.lbl` (Seat Altea/Toledo/Leon + Skoda Octavia II): Coding-II `21295` DPF regen, `30605` G450 adaptasyonu, `A012` kül kütlesi, `A082-A085` enjektör PD adaptasyonu; `1K0-920-xxx-17.lbl` (Seat Altea 5P / Skoda Octavia 1Z): SRI `A2`, `A39`, `A40-A49`; `6K0-920-xxx.lbl` Seat Ibiza SRI `A040-A044`; `3U0-920-xxx.lbl` Skoda Superb `A002`, `A040-A047`; `022-906-032-AYL.lbl` Seat Alhambra TBA `060/062/063`. | **Gerçek, kaynaklı, fakat KWP/VCDS mantıksal kanal/grup**; ham UDS `0x31` değil. |
| **Genel VAG UDS `0x31` RID haritası** | Scapy `definitions.py`: **10 RID** (`0202, 0203, 0317, 0366, 03E7, 045A, 0544, 0594, FF00, FF01`); ancak bunlar servis fonksiyonlarına eşlenmemiş genel VAG RID'leri. | Kaynaklı; `vehicle_verified:false`; hedef servis eşlemesi yok. |
| **Gerçek J533 MQB Gateway UDS `0x31` komutları** | `mqb_contitool`: TX `0x710` → RX `0x77A`, **12 RID/komut** (`31 01 02 03`, `31 01 03 06`, `31 01 03 B0`, `31 01 04 B5`, `31 01 04 75`, `31 01 05 67`, `31 01 06 65`, `31 01 10 27`, `31 01 C0 01`, `31 01 C0 02`, `31 01 02 EF 03 10 00`, `31 01 02 02`). | En güçlü gerçek UDS `0x31` kanıtı; ancak hedeflenen servis fonksiyonları değil (gateway/EOL/BEM/LIN/FSC). |
| **AL551 TCU UDS flash rutinleri** | TX `0x7E1` → RX `0x7E9`: `31 01 0203`, `31 01 FF00`, `31 01 0202`, `31 01 FF01` (MIT). | Gerçek UDS rutin dizisi; flash/programlama, servis bakım fonksiyonu değil. |
| **vagcan (`pashokitsme/vagcan`) kanıtı** | Skoda Octavia III referans projesi `SK37X`: `RG.rod [GES]` 9.759 satır / 3.312 anahtar, 217 araç içi satır, 15 ünite; EPB `0366`, OCU `0317`/`03E7`; ODIS DTC projesi 291.346 DTC nesnesi / 717 varyant. | Veri dosyaları repo'da yok (gitignored); sadece 6 snapshot / 15 DTC satırı commitli. |
| **Seat DTC marka listesi** | Smart69: **578 tekil kod** = 40 açıklamalı top + 538 tam liste (model: Leon 324, Ateca 229, Ibiza 25). | **All rights reserved**; açıklama sadece 40 satır; tam liste kod + sistem + model slug. |
| **Skoda DTC marka listesi** | Smart69: **1.267 tekil kod** = 40 açıklamalı top + 1.227 tam liste (Fabia 251, Superb 274, Kodiaq 189, Enyaq IV 148, Rapid 148, Octavia 147, Kamiq 57, Karoq 53). | **All rights reserved**; açıklama sadece 40 satır; tam liste kod + sistem + model slug. |
| **Diğer DTC kaynakları** | Türkçe VAG sözlüğü 10.153 kod (kombine VAG, 971 Türkçe başlık); Typhoniks 56 CAN/U (22 VW Group, MIT); AutoDiag2 28.833 DTC (Seat/Skoda bağlı **0**); v-tuning Skoda 4.076 jenerik P-kodu (reddedildi); vagcan ODIS sadece 6 snapshot. | Kombine veya negatif; Seat/Skoda marka ayrımı için yeterli değil. |

### 1.3 Boşlukların gerçek durumu

1. **Rutin boşluğu (marka etiketi):** Yerel label dosyalarından Seat/Skoda'ya açıkça uygulanabilen **gerçek KWP/Coding-II/adaptation/basic-setting** kayıtları çıkarılabilir. Ancak bunlar `routines` tablosundaki mevcut `kind` değerlerine (`uds_routine`, `actuator_test`, `kwp1281_formula`, `vag_ross_tech_guide`) doğrudan uymuyor; entegrasyon için yeni bir tür/şema kararı veya `scope` eşlemesi gerekir. **Ham UDS `0x31` servis RID'leri hâlâ bloke** (public kaynakta ODX `.rod`/VCDS trace yok).
2. **Seat/Skoda DTC boşluğu (marka satırı):** Marka etiketli liste bulundu (Smart69), fakat lisans **all-rights-reserved** ve açıklamalar sadece ilk 40 kodda. Ayrıca Smart69 Skoda kodlarının 618'i, Seat kodlarının 279'u mevcut `vag`/`volkswagen`/`audi` veri setlerinde zaten var. **SQLite'a lisanssız/doğrulanmamış toplu ithal önerilmez**; üretim öncesi lisans izni veya resmi/lisanslı marka verisi gerekir.

---

## 2. Yerel SQLite Read-Only Denetimi

`01_sqlite_baseline_audit.json` çıktısındaki kesin sayımlar:

```text
routines total     = 176,360
dtcs total         = 471,550
dids_pids total    = 831,224
proxi_coding total = 107,756
ecus total         = 86,921
```

### 2.1 `routines` kaynak dağılımı (`brand='vag'`)

| Kaynak | Lisans | Güven | Tür | Satır |
|---|---|---|---|---:|
| `data/global/erdesigns-delphi-obd/catalogs/vw.json` | MIT / unspecified (sentetik katalog) | imported_unverified | `uds_routine` 536 + `actuator_test` 340 | **876** |
| `data/vag/wp23_deep_hunt/kline-kwp1281-lib/src/KLineKWP1281Lib.cpp` | unspecified (proje kaynağı) | imported_unverified | `kwp1281_formula` | **182** |
| `data/vag/ross-tech/procedures_and_coding.json` | unspecified | imported_unverified | `vag_ross_tech_guide` | **6** |

- `erdesigns-delphi-obd` katalogundaki `vw.json` satırları sıralı sentetik ID'ler ve placeholder isimler içerir (`0202 reset_service_indicator` vb.); **gerçek araçta kullanılmamalıdır** (WP32 kararı).
- `KLineKWP1281Lib.cpp` satırları `getMeasurementValue` / `getMeasurementUnits` formül byte'larıdır; yazma/servis komutu değildir (`write_capable:false`).

### 2.2 `dtcs` kaynak dağılımı (ana kaynaklar)

| Marka | Kaynak | Lisans | Güven | Satır |
|---|---|---|---|---:|
| `volkswagen` | `data/automotive9/Volkswagen.json` | unspecified | imported_unverified / generic_sae_tr_backfill | 7.698 + 535 |
| `volkswagen` | `data/vag/dtc/kierandrewett-volkswagen.json` | MIT | imported_unverified / generic_sae_tr_backfill | 1.274 + 757 |
| `volkswagen` | `data/vag/ross-tech/fault_codes_full.json` | unspecified | imported_unverified / generic_sae_tr_backfill | 1.070 + 26 |
| `volkswagen` | `data/staged/seedkey_and_routines/mqb_contitool/src/contitool/core/dtc_j533.py` | unspecified | imported_unverified | 773 |
| `volkswagen` | `data/global/lucasveneno-dtc/data/processed/merged_total_v2.json` | MIT / MIT; unspecified | imported_unverified / generic_sae_tr_backfill | 710 + 296 + 37 + 26 |
| `volkswagen` | `data/vag/vw-flash/data/dtcs.csv` | BSD-2-Clause | imported_unverified | 657 |
| `volkswagen` | `data/vag/wp19_deep_hunt/dtc-database/data/source-data/volkswagen_codes.txt` | MIT | imported_unverified | 528 |
| `volkswagen` | `data/global/erdesigns-delphi-obd/catalogs/dtc-vw.json` | MIT / unspecified / Delphi-OBD Proprietary License 1.0 | imported_unverified / generic | 518 + 85 + 41 + 12 |
| `volkswagen` | `data/vag/dtc/libre-volkswagen.json` | MIT | imported_unverified | 48 |
| `volkswagen` | diğerleri (`sensei-caruspex`, `oem/vw/dtcs.json`, vb.) | karışık | imported_unverified | 41 + 22 + ... |
| `audi` | `data/global/lucasveneno-dtc/.../merged_total_v2.json` | MIT | generic_sae_tr_backfill / imported_unverified | 126 + 2 |
| `audi` | `data/staged/troublecodes_net/audi.json` | unspecified | generic_sae_tr_backfill | 1 |
| `vag` | `data/vag/wp22_deep_hunt/vag-coding-net/fault_codes.json` | public-web-reference | imported_unverified / generic_sae_tr_backfill | 1.332 + 743 |
| `vag` | `data/vag/vw-flash/data/dtcs.csv` | BSD-2-Clause | imported_unverified | 657 |
| `vag` | `data/global/sensei-caruspex/tools/dtc/brand_codes.csv` | MIT | multi_source_confirmed / auto_glossary_tr | 351 + 264 |
| `vag` | `data/hyundai/wp23_deep_hunt/universal-diagnostic-tool/internal/dtc/data/vag.dtc` | AGPL-3.0 | imported_unverified | 23 |
| `vag` | `data/global/sensei-caruspex/translations/tr` | MIT | multi_source_confirmed / auto_glossary_tr | 11 + 1 |

**Kritik:** `vag` (3.382) ve `volkswagen` (15.167) DTC verileri mevcut olmasına rağmen `seat` ve `skoda` marka etiketli satır sayısı **0**'dır. Bu, aynı platform kodlarının yok olduğu anlamına gelmez; **marka etiketiyle scope/attribution eksikliğidir**. Marka etiketi ataması yalnızca kaynakların açık marka kapsamı varsa yapılmalıdır; aksi halde yanlış marka ataması olur.

---

## 3. Yerel VAG Label / KWP Bulguları (Seat/Skoda Kapsamı Dahil)

Yerel `data/` altında **521 `.lbl` dosyası** tarandı; **101 dosyanın başlık/header bölümünde `Seat` veya `Skoda` geçiyor**. Bunların önemli bir kısmı yalnızca "redirection package" başlığıdır; aşağıdaki dosyalar doğrudan servis komutu içerir.

### 3.1 Seat/Skoda kapsamı açıkça belirtilen dosyalar ve içerikleri

| Dosya (yerel) | Kapsam (header) | Protokol / ECU | Kesin kanal / grup / değer | Kaynak satır |
|---|---|---|---|---:|
| `data/vag/vag-blocks/Labels/03G-906-018-DT.lbl` | Audi A3 8P; **Seat Altea/Toledo 5P, Seat Leon 1P; Skoda Octavia II 1Z**; VW Golf V 1K, Passat 3C, Touran 1T; J623 2.0 TDI-PPD BMN/BMR/BUY/BUZ | KWP1281/KWP2000; ECU #01 | Coding-II: `L03 21295 = Start DPF Regeneration`; `L04 30605 = Start Exhaust Pressure Sensor (G450) Adaptation`; ignition OFF ≥30 s notu; Adaptation: `A012` ash mass kalibrasyonu (DPF sonrası `0`), `A082-A085` enjektör sil.1-4 (`0` yaz + ignition OFF ≥30 s), `A007` max hız limiti (sadece düşürülebilir), `A050` immobilizer; Basic settings `B003` EGR, `B011` Charge Pressure Control; MVB `067/068/069/070/071/073/074/075` | 58, 142, 431-488, 598-606, 649-732 |
| `data/vag/vagdroid/labels/1K0-920-xxx-17.lbl` | VW Golf 1K/Touran 1T/Caddy 2K; **Seat Altea 5P; Skoda Octavia 1Z**; J285 #17, tested 1K0 920 870 F | KWP/VCDS; ECU #17 | Adaptation `A2` service reminder (`0=no service`, `1=service`, reset `0`); `A39` TOG sensor (0/1); `A40` distance from inspection (1=100 km); `A41` time; `A42` min mileage (1000 km); `A43` max mileage; `A44` max time; `A45` oil quality (0.5–2.0); `A46` total consumption; `A47` soot entry (diesel); `A48` thermal load (diesel); `A49` min time interval (`365` fixed/12 ay, `730` flexible/24 ay); **store order: `45 > 42 > 43 > 44 > 40 > 41 > 46 > 47 > 48`**; MVB `005/006` service reminder/oil | 45-114, 160-284 |
| `data/vag/vagdroid/labels/6K0-920-xxx.lbl` | **Seat Ibiza (6K)**; J285 #17 (header: Jose Carlos Fernandez / Sebastian Stange) | KWP/VCDS; ECU #17 | Adaptation `A040` mileage since service (100 km), `A041` time since service (1 gün), `A043` max mileage (1000 km), `A044` max time; **store order `43 > 44 > 40 > 41`** | 118-148 |
| `data/vag/vagdroid/labels/3U0-920-xxx.lbl` | **Skoda Superb (3U)**; J285 #17 (Sebastian Stange) | KWP/VCDS; ECU #17 | Adaptation `A002` Service Reminder (`0=Service NOT Due`, `1=Service Due`, reset `0`), `A040` mileage since service, `A041` time, `A042` min mileage, `A043` max mileage, `A044` max time, `A045` oil quality, `A047` soot entry; order `45 > 42 > 43 > 44 > 49 > 40 > 41 > 46 > 47 > 48` | 131-235 |
| `data/vag/vagdroid/labels/022-906-032-AYL.lbl` | **Seat Alhambra (7M)** / Ford Galaxy 7M / VW Sharan 7M; engine #01 AYL 2.8 V6 | KWP/VCDS; ECU #01 | Basic Setting `060` Throttle Body Adaptation (G187/G188, learn step 0..8, result ADP OK); `062` EPC Adaptation; `063` Kick-Down Adaptation (`G79` spec 70–97%, G79 learned 80–100%) | 192-216 |
| `data/vag/vagdroid/labels/02E-300-0xx.lbl` | Audi A3 8P/TT 8N; **Seat Altea/Toledo 5P; Skoda Octavia 1Z**; VW Golf IV/V, Touran 1T; transmission #02 02E DSG | KWP/VCDS; ECU #02 | Labelda measuring blocks var (ör. `019` sıcaklıkla ilgili alanlar, `011` debriyaj); **Basic Setting grup tanımı bu dosyada yok**. Ross-Tech DSG 02E prosedürü `019` ve `060/061/062/067/068/065/063/069` gruplarını kullanır (aşağıda). | 7, 204-213 |
| `data/vag/vagdroid/labels/1K0-907-379-MK60-A.lbl`, `...MK60-F.lbl`, `...MK70.lbl` | VW Caddy 2K/Golf 1K/Touran 1T; **Seat Altea/Toledo 5P; Skoda Octavia II 1Z**; J104 #03 ABS MK60 AWD/FWD / MK70 | KWP/VCDS; ECU #03 | Sadece measuring blocks + coding (ör. MVB `001-007`, `125/126`); Basic Setting tanımı bu dosyalarda yok. Ross-Tech MK60/MK70 G85 prosedürü `03`/`44` gruplarını kullanır. | 7, 35-69 |

### 3.2 Seat/Skoda ismi geçmeyen ama hedef servisler için gerçek KWP label kayıtları

| Dosya | ECU / kapsam | Kesin kanal/grup | Kaynak satır |
|---|---|---|---:|
| `data/vag/vagdroid/labels/1C0-907-37x-ABS.lbl` | Audi A3 8L / VW Golf IV / New Beetle; J104 #03 MK60 ABS | **Basic Setting group `001` = Brake Pump Bleeding** (current wheel speeds G47/G45/G46/G44 0–255 km/h) | 35-39 |
| `data/vag/vagdroid/labels/1C0-907-37x-ESP-A.lbl` / `...ESP-F.lbl` | Aynı platform, MK60 ESP-A/ESP-F | **Group `001` Brake Pump Bleeding**; **`040`** deactivation of longitudinal accel sensor G251; **`060`** zero adjustment steering angle G85; **`063`** zero lateral accel G200; **`066`** zero brake pressure G201; **`069`** zero longitudinal accel G251; **`093`** driving test; MVB `004` (G85 ±4.5°, lateral ±1.5 m/s², rotation ±2.5°/s), `005` brake pressure ±7 bar, `006` longitudinal ±1.5 m/s² | 35, 53-74 |
| `data/vag/vagdroid/labels/xxx-907-115-AXX.lbl` | VAG 1K/1T/2K/5P/1Z engine labels | **Basic Setting `060` Throttle Body Adaptation** (G187/G188, step counter, ADP runs/ADP OK/ADP ERROR); `063` Kick-Down Adaptation; `070/071/094/099` diğer basic settingler | 248-268, 287-299, 337-346 |
| `data/vag/vagdroid/labels/xxx-910-559-BKH.lbl` | VAG BKH engine label | **`060` Electronic Throttle Adaptation** (ADP RUN/ADP. O.K./ADP ERROR; spec ADP. O.K.); `063` Kick-Down Adaptation; `070/071/094/099` | 318-340, 375-385, 492-526 |
| `data/vag/vagdroid/labels/1Kx-909-14x.lbl` | J500 #44 Steering Aid | MVB `007` steering angle sensor / basic setting condition | 61-64 |

**Lisans notu:** `vag-blocks` repo kökünde `COPYING` = GPLv3; `vagdroid` altında kök `LICENSE` bulunamadı; label header'ları Ross-Tech/community yazarlarını anıyor. Her kayıt JSON'da `license` alanıyla işaretlendi; `vehicle_verified:false`.

### 3.3 Bu label bulgularının rutin boşluğuna etkisi

- `03G-906-018-DT.lbl`, `1K0-920-xxx-17.lbl`, `6K0-920-xxx.lbl`, `3U0-920-xxx.lbl`, `022-906-032-AYL.lbl`, `02E-300-0xx.lbl`, `1K0-907-379-MK60/MK70.lbl` **Seat/Skoda'yı açıkça kapsar**.
- Dolayısıyla "Seat/Skoda için hiç gerçek VAG verisi yok" iddiası yanlıştır; **KWP/Coding-II/adaptation/basic-setting seviyesinde** veri vardır. Eksik olan, bunların `routines` tablosuna marka-bazlı uygun `kind`/şema ile aktarılmamış olması ve **ham UDS `0x31` servis RID'lerinin** kamu kaynaklarında bulunmamasıdır.

---

## 4. UDS `0x31` Rutinleri, Gateway Komutları ve ECU ID Haritası

`02_vag_uds_routines_and_ecu_ids.json` içeriği.

### 4.1 Protokol uyarısı

- UDS `0x31` `RoutineControl` istek biçimi: `31 <subfunction> <RID_hi> <RID_lo> [option record]`; subfunction `01=startRoutine`, `02=stopRoutine`, `03=requestRoutineResults`.
- **ODX/VCDS mantıksal isimleri (`IDE00471`, `MAS00815`, `IDE03256` vb.) RID hex değildir.** `data/vag/wp23_deep_hunt/golf7-gtd-dsg-pids/docs/DPF_REGENERATION.md` açıkça `IDE00471`'in `31 01 04 71` olarak yorumlanmaması gerektiğini söyler; bu raporda da böyle bir eşleme yapılmadı.

### 4.2 Scapy VAG genel RID haritası (`GPL-2.0-only`)

Kaynak: `data/staged/wp34_vag/raw/scapy_vw_definitions.py:3158-3167`; sadece `UDS_RC.routineControlIdentifiers` haritasıdır, servis fonksiyonu eşlemesi yoktur.

| RID | İsim | Standart başlangıç şablonu (doğrulanmadı) | Satır |
|---|---|---|---:|
| `0x0202` | Check Memory | `31 01 02 02` | 3158 |
| `0x0203` | Check Programming Preconditions | `31 01 02 03` | 3159 |
| `0x0317` | Reset of Adaption Values | `31 01 03 17` | 3160 |
| `0x0366` | Reset of all Adaptions | `31 01 03 66` | 3161 |
| `0x03E7` | Reset to Factory Settings | `31 01 03 E7` | 3162 |
| `0x045A` | Clear user defined DTC information | `31 01 04 5A` | 3163 |
| `0x0544` | Verify partial software checksum | `31 01 05 44` | 3164 |
| `0x0594` | Check upload preconditions | `31 01 05 94` | 3165 |
| `0xFF00` | Erase Memory | `31 01 FF 00` | 3166 |
| `0xFF01` | Check Programming Dependencies | `31 01 FF 01` | 3167 |

### 4.3 J533 MQB Gateway gerçek UDS komutları (`PolyForm Noncommercial 1.0.0`)

Kaynak: `data/staged/seedkey_and_routines/mqb_contitool/docs/engineering-and-swap.en.md`; **ECU:** Continental VAG MQB Gateway J533 (`3Q0 907 530 xx`, RH850/F1L); **TX `0x710` → RX `0x77A`**, UDS on CAN 500 kbit/s. Tüm kayıtlar `vehicle_verified:false`.

| Satır | İstek hex | RID | İşlev | Session / Security | Not / poll |
|---:|---|---|---|---|---|
| 18 | `31 01 02 02` | `0x0202` | CheckMemory / FBL verifier (Uflash) | programming/FBL bağlamı | Değiştirilmiş FBL App CRC-16 ile firmware/.odx kabul eder; fabrika RSA-1024 imzası aramaz |
| 151 | `31 01 02 EF 03 10 00` | `0x02EF` | CheckMemory (ZDC dataset block) | EOL/programming upload akışı | Poll: `31 03 02 EF`; yanıt `71 03 02 EF 02 FF FF` = CRC PASS, `00 00` = CRC-32 fail |
| 174 | `31 01 02 03` | `0x0203` | CheckProgrammingPreconditions | `10 03` / `10 40` | `10 02` öncesi |
| 175 | `31 01 03 06` | `0x0306` | Native ICUS0 challenge-response unlock (Feature `0x80/0x81/0x83`) | `10 40` / `10 4F` | Engineering gate |
| 176 | `31 01 03 B0` | `0x03B0` | Reset BEM battery statistics & communication fault counters | `10 03` / `10 40` | Tablo ikinci komut `05 C7`'yi de listeler (`31 01 05 C7`); poll/ikinci reset olarak işaretlendi |
| 177 | `31 01 04 B5` | `0x04B5` | Start LIN slave bus diagnostic test | `10 03` / `10 40` | İkinci komut `31 01 04 B6` (poll/test) |
| 178 | `31 01 04 75` | `0x0475` | Hold CAN subnetworks awake (Partial Networking) | `10 03` / `10 40` | — |
| 179 | `31 01 05 67` | `0x0567` | KSCHUTZ (CP) service status synchronization | `10 40` + `27 03/04 (20103)` | Level 3 open login `20103` |
| 180 | `31 01 06 65` | `0x0665` | Physical Wake-up line test | `10 03` / `10 40` | `31 01 06 91` = forced bus sleep |
| 181 | `31 01 10 27` | `0x1027` | Factory EOL CAN/LIN transceiver self-test | `10 40` + `27 03/04 (20103)` | Level 3 open login `20103` |
| 218 | `31 01 C0 01` | `0xC001` | SWaP FSC activation | `10 40` EOLSession | Poll `31 03 C0 01`; **tam 4 byte, inline parametre yok**, FSC uzatılırsa `7F 31 13`; `10 03`'te reddedilir |
| 222 | `31 01 C0 02 <4B FeC>` | `0xC002` | Delete installed FeC | `10 40` + `27 03/04 (20103)` | 4 byte FeC payload |

**J533 diğer servisler (aynı belge):**

| Hex istek | Session / Security | İşlev |
|---|---|---|
| `10 40` / `27 03` / `27 04 <Seed + 0x00004E87>` / `2E F1 98` / `2E F1 99` | EOL; login `20103`; `0xCAFFE012` alternatif | Auth + workshop fingerprint (6-byte tester ID, UTC BCD tarih) |
| `34 00 44 <Addr_BE32> <Len_BE32>` → `74 20 04 00`; `36 <seq> <data>` (1022-byte blok); `37` → `77` | Programming/EOL | ZDC dataset download; 240-byte kısa blok `7F 36 31` alır |
| `2E F1 A0` / `2E F1 A1` / `2E F1 A4`; `2E 06 00`; `11 02` | EOL / programming | Dataset passport, 30-byte long coding, gateway reset |
| `2E 04 FC` / `2E 04 FE`; `2E 09 28`; `2E 06 00` / `2E 04 A3`; `22 1F 07` / `22 1F 19`; `22 3C 00`; `22 3C 0A` | `10 40` + `20103` / `10 03` | Production mode, Transport mode, Long Coding/installation list, LIN frame monitor, SWaP accepted features/VCRN |
| `27 03` → `27 04 <Seed + 0x00004E87>` (login `20103`) veya `27 04 CA FF E0 12` | Level 3 | Açık VAG login; `27 01/27 02` J533'te yok (`7F 27 12`) |

### 4.4 AL551 TCU UDS flash rutinleri (`MIT`)

Kaynak: `data/vag/wp24_deep_hunt/vag-ecu-re/ecus/al551/flash/flash_cal.py`; **ECU:** Audi AL551 (ZF 8HP) TCU; **TX `0x7E1` → RX `0x7E9`**.

| RID | İstek | İşlev | Satır |
|---|---|---|---:|
| `0x0203` | `31 01 02 03` | checkProgrammingPreconditions | 14 |
| `0xFF00` | `31 01 FF 00 <range>` | eraseMemory (DB_4 calibration) | 15 |
| `0x0202` | `31 01 02 02 <CRC32>` | checkMemory (block CRC32, big-endian) | 20 |
| `0xFF01` | `31 01 FF 01` | checkProgrammingDependencies | 21 |

Akış ayrıca `10 03`, `04`, `85 02`, `28 03 01`, `10 02`, `27 11/27 12` SA2, `34 DFI 44...`, `36`, `37`, `11 01` içerir; parametrelerin AL551'de araç üstü/ODX+firmware ile doğrulandığı belgede iddia edilir, tarafımızdan araçta doğrulanmadı.

### 4.5 vagcan (`pashokitsme/vagcan`) registry kanıtı (`PolyForm Noncommercial 1.0.0`)

Kaynak: `data/staged/wp34_vag/repos/pashokitsme-vagcan/research/vcds-registry/README.md:430-480`; referans araç **Skoda Octavia III `SK37X`**, 15 ünite.

- `RA.rod [ADP]`: 82.361 satır, 7.425 anahtar; adaptation okuma `0x22`.
- `RG.rod [GES]`: 9.759 satır, 3.312 anahtar; f1 = rutin ID (`0x31 01 <RID>`); ODIS routine-result RID eşleşmesi; 217 araç içi satır.
- `RS.rod [SOT]`: 11.165 satır, 1.868 anahtar; output test `0x2F <DID>`.
- Tespit edilen RID'ler:
  - **EPB `0x0366`**: TEA listesinin ilk satırı kayıp; tam isim/option record kurtarılamadı.
  - **OCU `0x0317`** (ODIS metin ID `IDE00498`) ve **`0x03E7`** (`IDE02325`): ilk satır kaybı/eksik kayıt; ham çerçeve yayınlanmadı.
- `.rod` / lisanslı VCDS dosyaları **repo'da yok** (gitignored); sadece araştırma dokümanı ve 6 araç snapshot'ı var. Bu nedenle hedef servis RID'leri buradan çıkarılamadı.

### 4.6 DPF izleme DIDs (read-only)

Kaynak: `data/vag/wp23_deep_hunt/golf7-gtd-dsg-pids/docs/DPF_REGENERATION.md:12-25`; ECU `0x7E0 → 0x7E8` (Golf 7 GTD EA288 referansı); routine değildir, `0x22` okuma:

`22 1A BE` (soot mass measured), `22 26 09` (calculated), `22 1A BA` (distance since regen), `22 1A D4` (regen status), `22 1A C3` (time since regen), `22 1A C9` (interrupted regens), `22 11 B2` (DPF inlet temp), `22 10 F9` (DPF outlet temp). Opsiyonel session-gated: `10 03; 22 11 4E; 22 11 4F; 22 10 44; 22 14 F5; 22 11 56`.

### 4.7 VAG UDS CAN ID haritası (`TX`/`RX`)

İki bağımsız community tablosu (`ddieseljohnny/Remote-Diag/VAG UDS IDs`, `ConnorHowell/vag-uds-ids/readme.md`) ayrıştırıldı; her biri **90 satır**, birleşim **90 benzersiz (component, TX, RX)**. Öne çıkanlar:

| Bileşen | TX | RX |
|---|---|---|
| Engine control module 1 (`LL_EnginContrModul1UDS`) | `0x7E0` | `0x7E8` |
| Transmission (`LL_TransContrModulUDS`) / Engine 2 / Drive Motor | `0x7E1` / `0x7E2` / `0x7E6` | `0x7E9` / `0x7EA` / `0x7EE` |
| Brake 1 (`LL_Brake1UDS`) | `0x713` | `0x77D` |
| Steering Assist (`LL_SteerAssisUDS`) | `0x712` | `0x77C` |
| Dashboard / instrument cluster (`LL_DashBoardUDS`) | `0x714` | `0x77E` |
| Gateway (`LL_GatewUDS`) | `0x710` | `0x77A` |
| Steering angle sensor (`LL_SteerAngleSendeUDS`) | `0x751` | `0x7BB` |
| Parking brake (`LL_ParkiBrakeUDS`) | `0x752` | `0x7BC` |
| Battery regulation (`LL_BatteRegulUDS`) | `0x728` | `0x792` |
| Airbag (`LL_AirbaUDS`) | `0x715` | `0x77F` |
| Immobilizer (`LL_ImmobUDS`) | `0x711` | `0x77B` |
| All-wheel drive (`LL_AllWheelContrUDS`) | `0x70F / 0x71D` | `0x779 / 0x787` |

Tam 90 satır `02_vag_uds_routines_and_ecu_ids.json` içindedir. Her iki repoda LICENSE dosyası yok (lisans `unspecified`); kayıtlar `imported_unverified`.

---

## 5. Hedef Servis Fonksiyonları — Kanallar, Gruplar, Hex ve Prosedürler

Bu bölüm `03_vag_kwp_vci_and_service_commands.json` ve `04_vag_kwp1281_raw_frames.json` içeriğinin özetidir. **`raw_hex_available` alanı yalnızca kaynak gerçek hex çerçevesi veriyorsa `true`'dur.** Ross-Tech/VAG Coding sayfaları ham KWP/UDS çerçevesi yayınlamaz; `vehicle_verified:false`.

### 5.1 DPF / partikül filtresi

| Prosedür | Modül / TX-RX | Kesin tanımlayıcı | Not / kaynak |
|---|---|---|---|
| PD/PPD-TDI Coding-II emergency regen | 01-Engine (`0x7E0/0x7E8` referans) | `Coding-II -11 = 21295`; MVB `070/075`, `002.4` coolant | 30–60 km/h, 1500–2500 rpm, 15–20 dk, EGT before turbo >700°C; `ross-tech_dpf_regen.html` |
| CR-TDI CAN regen while standing | 01-Engine | Security Access VCDS'in gösterdiği kod; **Basic Settings `04` isimli blok `Regeneration while Standing`**; MVB `099/108` veya `241` | Soot 30–40 g; 40–45 g'da sadece driving; 30 dk'ya kadar; raw RID yok |
| CR-TDI CAN regen while driving | 01-Engine | Security Access VCDS kodu; **Adaptation `10` kanal `Regeneration while Driving` = `1`**; MVB `099/108`/`241` | >60 km/h, 2000–2500 rpm, 10–15 dk |
| UDS/ODX service regen while standing | 01-Engine | **Basic Settings drop-down `Service regeneration of particle filter`** | UDS'de tipik security yok; fallback `Adaptation Service regeneration of particulate filter while driving`; **raw RID yok** |
| 3.0 V6 / 4.2 V8 TDI | 01-Engine | **`Coding-II -11 = 10016`** | 3.0l V6 (BKS/BMK/BUN) / 4.2l V8 (BMC/BTR/BVN) |
| Yerel label DPF | 01-Engine J623 (Seat Altea/Toledo/Leon/Skoda Octavia II) | **`L03 21295`**, **`L04 30605`** (G450 adaptasyonu, ignition OFF ≥30 s); **`A012` = ash mass `0`**; MVB `067/068/069/070/071/073/074/075` | `03G-906-018-DT.lbl`; 069/070 status bitleri: bit0 normal thermal, bit1 forced thermal; 070.3 başarısız regen max 4 |
| DPF izleme | 01-Engine `0x7E0/0x7E8` | `22 1A BE`, `22 26 09`, `22 1A BA`, `22 1A D4`, `22 1A C3`, `22 1A C9`, `22 11 B2`, `22 10 F9` | read-only; DPF_REGENERATION.md |

### 5.2 Yağ / servis aralığı (SRI / WIV / ESI)

| Prosedür | Modül | Kesin kanal / IDE | Kaynak |
|---|---|---|---|
| KWP2000 SRI | 17-Instruments | Adaptation kanalları: `02` reset=`0`, `40` km since service ×100, `41` gün, `42` min km, `43` max km, `45` yağ kalitesi | Ross-Tech `SRI_KWP2000_17_CHANNELS`; raw hex yok |
| KWP2000 SRI — VW/Seat/Skoda platformu | 17-Instruments J285 | `A2` service reminder (`0/1`, reset `0`), `A40-A49` (yukarıda), `A39` TOG; MVB `005/006` | `1K0-920-xxx-17.lbl` |
| Seat Ibiza SRI | 17-Instruments J285 | `A040`, `A041`, `A043`, `A044`; store order `43 > 44 > 40 > 41` | `6K0-920-xxx.lbl` |
| Skoda Superb SRI | 17-Instruments J285 | `A002` reset=`0`; `A040-A045`, `A047`; order `45 > 42 > 43 > 44 > 49 > 40 > 41 > 46 > 47 > 48` | `3U0-920-xxx.lbl` |
| UDS WIV/ESI | 17-Instruments `0x714/0x77E` | `IDE00342` (ESI: Resetting ESI → Reset), `IDE03349` (max distance), `IDE03351`/`IDE03352` (distance/time since last inspection) | `data/openlaunch_unified.sqlite#routines:WIV_ESI_UDS_17_IDE`; ham `2E/31` DID yok |

### 5.3 EPB (elektronik park freni)

| Araç / modül | Kesin grup/eylem | Kaynak |
|---|---|---|
| Genel EPB | `53-Parking Brake` (MQB'de `03-ABS`); `Basic Settings -04` araç-özel grup/drop-down; caliper açma/kapama, function test; 30 s bekleme | `ross-tech_epb.html` |
| Audi A5 8T / A4 8K / Q5 8R | **`Group 007`** aç, **`Group 006`** kapat, **`Group 010`** Function Test, **`Group 020`** G384 inclination sensor | `epb_audi_a5_8t.html` |
| Audi A4 8R/8K EPB-4 | UDS named **`Start lining change mode`** / **`End lining change mode`**; `53-Parking Brake`; no numeric group/RID | `epb_audi_a4_8r_8k.html` |
| VW Passat 3C | `Group 007` aç, `Group 006` kapat, `Group 010` test, `Group 020` G251; MVB `012.2` Open/Closed; coding `0000010/11/12/13`; 03-ABS MVB `004.4` ±2.5 m/s² | `epb_passat_3c.html` |
| VW Tiguan 5N | `Group 007/006/010`; MVB `007.4`; coding `0000056/57` | `epb_tiguan_5n.html` |
| VW Sharan 7N | `Group 007/006/010` | `epb_sharan_7n.html` |
| Audi A6 4F / A8 4E | `Group 010` Function Test, `Group 020` G251; A8 4E Adaptation **`Channel 006` pad thickness 3–14 mm** | Ros-Tech local summary; open/close grubu cache'te yok |
| Golf VII MQB 03-ABS (0x713/0x77D) | UDS **`Start lining change mode`** / **`End lining change mode`**; fault `721152`/`C1011` normal; G201 **`IDE03650-ENG114972`** + Security `40168`; ESP sensor unit G200/G251 **`IDE05146-ENG114972`** + `40168` | `abs_golf7_5g.html` |

### 5.4 Batarya kodlama

| Yöntem | Modül | Kesin kanal / değer | Kaynak |
|---|---|---|---|
| 61 Battery Regulation | `61-Battery Regulation` | `Coding -07` Battery Coding: Part Number 10/11 hane, Serial 10 hane, Vendor; bazı araçlarda `61` sanal modül → `19` Adaptation `Channel 004` | `ross-tech_battery_replacement.html` |
| 19 CAN Gateway KWP/CAN | `19-CAN Gateway` (J533) | `Long Adaptation -0A Channel 004`; format `NNNNNNNNNNN XXX ZZZZZZZZZZ` (part 11 + vendor 3 + serial 10; toplam 26 karakter, boşluklar dahil); MVB `017/018/019/020` | `ross-tech_battery_replacement.html` |
| 19 CAN Gateway UDS/ODX | `19-CAN Gateway` (J533) `0x710/0x77A` | `Adaptation -10` **`IDE03256`**: `MAS04490`/`MAS06105` (size/capacity), `MAS03159`/`MAS06107` (manufacturer), `IDE00010`/`MAS06108` (serial), `MAS06106` (technology: Fleece/AGM, EFB, Wet/SLA) | `ross-tech_battery_replacement.html`; raw DID yok |

### 5.5 TBA (Throttle Body Alignment)

| Varyant | Modül | Kesin grup / IDE | Kaynak |
|---|---|---|---|
| Cable throttle | 01-Engine | **`Group 098`** (bazı SIMOS/Marelli ADY/AEE: **`Group 001`**) | `ross-tech_tba.html` |
| DBW KWP1281 | 01-Engine | **`Group 060`** | `ross-tech_tba.html` |
| DBW KWP2000/CAN | 01-Engine | **`Group 060`**, Basic Settings ON/OFF/Next | `ross-tech_tba.html` |
| DBW UDS/ODX | 01-Engine `0x7E0/0x7E8` | **`IDE00754`** (bazı kaynaklarda `IDE0754`) `Checking throttle valve adaptation` | `ross-tech_tba.html` |
| Yerel label | 01-Engine | `xxx-907-115-AXX.lbl`: **`060`** Throttle Body Adaptation, **`063`** Kick-Down; `xxx-910-559-BKH.lbl`: **`060`** Electronic Throttle Adaptation; Seat Alhambra `022-906-032-AYL.lbl`: **`060`, `062`, `063`** | yerel label'lar |

### 5.6 G85 / direksiyon açı sensörü (SAS)

| Platform / modül | Security | Basic Setting | MVB / doğrulama | Kaynak |
|---|---|---|---|---|
| MQB, `44-Steering Assist` (J500; `0x712/0x77C`) | `Security Access 16 = 19249` | **`MAS00815`** steering angle sensor | Direksiyonu sola 5 s, sağa 5 s, ortala; Running/Finished; ignition off 10 s | `vag-coding_g85.html`; Seat Leon 5F / Skoda Octavia 3 dahil |
| MK70, `44-Power Steering` | `Access 11 = 40168` | **`Group 060`** | MVB `007` field 1 -1.5..+1.5° | `vag-coding_g85.html`; Seat Leon 1P/Skoda Octavia 2 dahil |
| MK60/MK60EC, `03-ABS` (J104) | `Access 11 = 40168` | **`Group 060`** (eski Passat B5/Audi A4-A6-A8 pre-2005: **`Group 001`**) | Önce MVB `004` field 1 -1.5..+1.5°; araç <20 km/h düz; sonra basic setting | `vag-coding_g85.html` |
| Audi front 2017, `16-Steering Wheel` | `Access 16 = 40168` | **`Group 001`** | MVB `033` field 3 0±1.5°; MVB `032` status; J500 limit stop için sağ/sol 5–10 s | `vag-coding_g85.html` |
| Yerel ESP-A/F label | — | **`060`** G85 zero; `063` G200; `066` G201; `069` G251; `040` G251 deactivation; `093` Driving Test | MVB `004` G85 ±4.5°, lateral ±1.5 m/s², rotation ±2.5°/s; `005` ±7 bar; `006` ±1.5 m/s² | `1C0-907-37x-ESP-A/F.lbl` |

### 5.7 Enjektör IMA / ISA / PD adaptasyonu

| Varyant | Security | Kanal / kod | Kaynak |
|---|---|---|---|
| 1.6/2.0 TDI CR (VW Golf 6/7, Polo, Audi A3, **Seat Leon/Ibiza, Skoda**) | **`Security Access 16 = 27971`** | `Adaptation -10` injector correction value 1–4 (isimli kanallar; kesin kanal numarası bu sayfada yok) | `vag-coding_ima.html` |
| 1.2 TDI CR CFWA (Polo 5, **Seat Ibiza, Skoda Fabia/Roomster 5J**) | `27971` | Adaptation `Injector 1/2/3 correction value`; 20 karakterlik kod hex'e çevrilir; örnek `8P0XWAR2A5YZGPPUY0YY` → `08 17 00 1D 1C 0A 18 02 0A 05 1E 1F 10 17 17 1B 1E 00 1E 1E` | `vag-coding_ima.html` |
| 2.7/3.0 V6 TDI CR (Audi A4 B8/A5 8T/Q5/Q7) | EDC ECU'ya göre değişir | `Adaptation -10` **Channels `071–076`** IMA-ISA Cylinder 1–6 | `vag-coding_ima.html` |
| 2.0 TDI-PPD PD (Seat Altea/Toledo/Leon, Skoda Octavia II) | — | **`A082–A085`** (Cyl 1–4): yeni enjektör sonrası `0` yaz, ignition OFF **≥30 s** | `03G-906-018-DT.lbl` |

### 5.8 ABS bleed / ESP sensör sıfırlamaları

| Modül | Grup | Kapsam / alan | Kaynak |
|---|---|---|---|
| J104 #03 ESP-A / ESP-F | **`001`** | **Basic Setting: Brake Pump Bleeding**; current wheel speeds G47/G45/G46/G44 0–255 km/h | `1C0-907-37x-ESP-A/F.lbl:35` |
| J104 #03 ABS (MK60) | `001` | Wheel speeds (label'da "Basic Setting" etiketi yok; bleed grubu ESP label'ında açık) | `1C0-907-37x-ABS.lbl:35` |
| J104 #03 ESP-A/F | `040 / 060 / 063 / 066 / 069 / 093` | G251 deactivation / G85 zero / G200 zero / G201 zero / G251 zero / Driving Test | `1C0-907-37x-ESP-A/F.lbl:64-74` |

### 5.9 DSG / şanzıman basic settings (Ross-Tech)

| Şanzıman | Protokol / modül | Kesin grup / IDE | Ön koşul / beklenen | Kaynak |
|---|---|---|---|---|
| **02E** 6-speed wet DSG | KWP2000, `02-Transmission` | **`Group 019`** sıvı sıcaklığı 30–100°C; **`Group 061`** engaged calibration; **`Group 060`** synch point; **`062`** clutch adaptation (SW <0800) veya **`067`** (SW ≥0800); **`068`** clutch safety; **`065`** pressure adaptation; **`063`** steering paddle reset; **`069`** isimsiz reset adımı | P, ignition ON, engine idling ≥1 dk, brake basılı, gaz yok, cruise OFF; sonra test sürüşü | `dsg_02e.html` |
| **0AM** 7-speed dry DSG | KWP2000, `02-Transmission` | **`Group 011.1`** yağ sıcaklığı 30–60°C; **`Group 060`** | P, ignition ON engine OFF, park freni, brake basılı; canlı veri `4|0|0` → motor çalıştır; başarı `254|0|0`; `255|0|0` fail | `dsg_0am.html` |
| **0BH/0BT (DQ500/DQ380/DQ381)** | UDS/ODX, `02-Transmission` | **`IDE02903`** Basic setting of transmission | Sıcaklık >15°C, P, rölanti, park+ayak freni; `Finished correctly`; sonra ignition off/on; fault `P175F` | `dsg_0bh_0bt.html` |
| **0B5** 7-speed S-Tronic | UDS/ODX, `02-Auto Trans` | **Basic Settings -04**: `Erase counter for start and stop processes`; `Clutch valve calibration`; `Distance sensor calibration` | Yağ 40–100°C (bazı rapor <60°C), P, key on engine off; sırayla; ignition off 10 s; test sürüşü | `dsg_0b5.html` |

### 5.10 KWP1281 ham çerçeveleri (`GPL-3.0`, `Codes.h`)

Kaynak: `data/vag/wp28_odx_hunt/vag-kw1281/VAG_KW1281/Codes.h`; block biçimi `[length][counter][title][data...][0x03]`, her byte (son hariç) complement ACK. Aşağıdaki hex'ler birebir kaynak yorum/sabitleridir; `vehicle_verified:false`.

| Satır | Başlık | Yön | Hex | Anlam |
|---:|---|---|---|---|
| 1 | ECU identification request | Tester→ECU | `00 03` | Connect/ident |
| 4 | Live data request (basic) | Tester→ECU | `12 03` | `0x12` group reading 0 |
| 5 | Measuring group 01 | Tester→ECU | `29 01 03` | Tam blok `04 0B 29 01 03` |
| 8 | Read DTCs | Tester→ECU | `07 03` | `0x07` |
| 9 | Clear DTCs | Tester→ECU | `05 03` | `0x05` |
| 11 | Basic setting group 03 | Tester→ECU | `28 03 03` | Tam blok `04 B0 28 03 03`; EGR yanıtı `0F CD E7 01 74 00 25 00 1A 31 9D FF 17 65 FF 03` |
| 12 | Basic setting group 04 | Tester→ECU | `28 04 03` | Tam blok `04 0C 28 04 03`; injection timing yanıtı `0F 0D E7 01 74 00 25 00 86 1B 14 80 17 65 00 03` |
| 13 | Basic setting group 0B | Tester→ECU | `28 0B 03` | Tam blok `04 50 28 0B 03`; boost yanıtı `0F 51 E7 01 74 00 25 00 88 12 FF 60 17 65 00 03` |
| 15 | Output test control | Tester→ECU | `04 00 03` | Tam blok ör. `04 C4 04 00 03` |
| 127 | Output test: glow pin relay | Tester→ECU | `04 C4 04 00 03` | Yanıt `05 C5 F5 04 F2 03` |
| 131 | Output test: glow time lamp | Tester→ECU | `04 12 04 00 03` | Yanıt `05 13 F5 02 72 03` |
| 135 | Output test: cooling fan after-cooling | Tester→ECU | `04 5E 04 00 03` | Yanıt `05 5F F5 06 96 03` |
| 139 | Output test: power stage low heat | Tester→ECU | `04 D2 04 00 03` | Yanıt `05 D3 F5 04 A9 03` |
| 143 | Output test: power stage high heat | Tester→ECU | `04 C2 04 00 03` | Yanıt `05 C3 F5 04 AA 03` |
| 151 | Login / Activate CCS | Tester→ECU | `08 78 2B 2C C7 00 00 BA 03` | `0x2B` login; ACK `09` / refuse `0A` |
| 152 | Login / Deactivate CCS | Tester→ECU | `08 38 2B 3F 27 00 00 BA 03` | `0x2B` login |
| 155 | Code ECU PIN 1234 | Tester→ECU | `07 A0 10 09 A4 00 BA 03` | PIN 1111 için alternate `07 A0 10 08 AE 00 BA 03` |

KWP1281 başlık/komut haritası (`td` tabloda): `0x28` Basic setting, `0x11` Basic setting 0, `0x21` adaptation read, `0x22` adaptation test, `0x2A` adaptation save, `0x29` group read, `0x12` group read 0, `0x04` output test, `0x2B` login, `0x07` read DTC, `0x05` clear DTC; yanıtlar `0xE6` adaptation, `0xE7` group read, `0xF4` basic setting, `0xF6` ASCII identification, `0xFC` DTC.

---

## 6. DTC Bulguları — Seat / Skoda Marka Listeleri

### 6.1 Smart69 marka sayfaları (tek bulunan marka etiketli liste)

| Alan | Skoda | Seat |
|---|---:|---:|
| Kaynak URL | `https://smart69.ru/stati/kody-oshibok-skoda` | `https://smart69.ru/stati/kody-oshibok-seat` |
| Yerel HTML | `data/staged/wp34_vag/raw/web/smart69_skoda.html` (275.280 B) | `data/staged/wp34_vag/raw/web/smart69_seat.html` (234.806 B) |
| SHA-256 | `d17bf8f19fe217b5614cf299d71f8965abd2951eabc55f27426d61b2dd15ae4a` | `07e6b0333544781f9c3fcb13deb5017e59c4892371dbef77f693c4ab60bdab1c` |
| Sayfa iddiası / meta | 1.267 kod | 578 kod |
| Çıkarılan tekil kod | **1.267** | **578** |
| Top-40 açıklamalı satır | 40 | 40 |
| Tam liste (açıklamasız) | 1.227 | 538 |
| Top + full çakışma | 0 | 0 |
| Açıklama (RU) olan satır | 40 | 40 |
| Kategori tablosu toplamı | 1.267 | 578 |
| Tam liste başlık toplamı | 1.227 | 538 |
| Model dağılımı | `fabia=251, superb=274, kodiaq=189, enyaq-iv=148, rapid=148, octavia=147, kamiq=57, karoq=53` | `leon=324, ateca=229, ibiza=25` |
| Lisans | © Smart69 2007–2026, **all rights reserved** | aynı |
| Güven / doğrulama | `public_web_reference_unverified`, `vehicle_verified:false` | aynı |
| Mevcut VAG ailesiyle kesişim | 618 / 1.267 (vag 465, VW 579, Audi 49 — çoklu etiket olabilir) | 279 / 578 (vag 203, VW 271, Audi 15) |
| Mevcut ailede olmayan kod string'i | 649 | 299 |

**Seat 578/578 uyumu:** Önceki kaba ayrıştırmada 577 görünmesi, top tablonun 39 sanılmasından kaynaklanmıştı; HTML'in `Самые частые коды Seat` tablosunda 40 tekil kod vardır; 40 + 538 = **578** ve sayfa iddiası ile tam uyumludur.

**Kategori dağılımları (tam liste + top, Rusça başlık):**

| Kategori (RU) | Skoda | Seat |
|---|---:|---:|
| Блоки управления и электропитание | 427 | 221 |
| АКПП и трансмиссия | 170 | 49 |
| Системы снижения токсичности | 141 | 76 |
| Гибридные и электрические силовые установки | 122 | 0 |
| Дизельные системы: DPF, SCR, свечи накаливания | 83 | 0 |
| Шина данных CAN и связь блоков | 74 | 83 |
| Топливная система и коррекции смеси | 73 | 50 |
| Впуск, дроссель и измерение воздуха | 56 | 28 |
| Зажигание и пропуски воспламенения | 31 | 10 |
| Турбонаддув и промежуточное охлаждение | 28 | 25 |
| ABS и тормозная система | 21 | 9 |
| Пассивная безопасность SRS | 15 | 14 |
| Охлаждение двигателя | 11 | 5 |
| ESC/ESP и датчики динамики | 9 | 3 |
| Подвеска, рулевое управление и полный привод | 3 | 4 |
| Запуск, иммобилайзер и зажигание | 3 | 1 |
| **Toplam** | **1.267** | **578** |

**Uyarılar:**
- Smart69 sayfası marka etiketli olsa da kodların önemli kısmı jenerik SAE P/B/C/U kodlarıdır; tam liste yalnızca kod + sistem + model slug verir, **açıklama yoktur**. Top-40 dışındaki 1.227/538 kodun anlamı bu HTML'den alınamaz; tek tek detay sayfası çekmek gerekir (bu turda yapılmadı).
- Telif: sayfa meta `© Smart69, 2007–2026. Все права защищены.`; **açık lisans yok**. Bu nedenle yalnızca gitignored staging'de araştırma referansı olarak tutuldu; SQLite'a ithal edilmedi.
- Model ataması detay URL slug'ına dayanır (`-skoda-<model>`, `-seat-<model>`); araç donanım/yazılım doğrulaması değildir.

### 6.2 Diğer DTC kaynakları — kombinasyon / negatif sonuç

| Kaynak | Kayıt / kapsam | Lisans | Neden kullanılamadı / durum |
|---|---:|---|---|
| `bbbb-basa/vag-ariza-sozluk` (`dtc_sozluk.json`, 777.321 B) | **10.153 kod**, 971 Türkçe başlık, sürüm 6; 9.533 CC0 (OBDex) + 528 VW P1xxx MIT + 92 B3Axx MIT | Kök LICENSE yok; README kaynak lisanslarını listeler (CC0/MIT) | **Kombine VAG**; Seat/Skoda marka ayrımı yok; doğrudan marka satırı üretilemez |
| `typhoniks/can-bus-fault-codes` | 56 CAN/U kodu: Generic 28, **VW Group 22**, Toyota 3, Mercedes 3 | MIT | Kombine VW Group; sadece 22 VW Group kodu ortak alias olarak kullanılabilir |
| `autodiag2/database` release SQLite (`ad_database.sqlite`, 10.649.600 B) | 28.833 `ad_dtc`, 192 manufacturer, 1.108 ECU; `Audi` ECU model 625, `Volkswagen` ECU model 333; **Seat bağlı 0, Skoda bağlı 0**; 635 `Seat` metin eşleşmesi power-seat bileşen kodları (`B1802` vb.) | ODbL-1.0 DB / DbCL-1.0 içerik / GPL-3.0+ kod | Seat/Skoda DTC'si yok; 204MB clone, 18.290.323 B worktree / 48.439 dosya; DTC'ler generic/Bosch/Siemens/PSA/Delphi/Magneti |
| `v-tuning.de/dtc-codes/Skoda` | 4.076 jenerik SAE P-kodu (sayfa "General Error") | © 2026 V-Tuning all rights reserved | Marka-özel değil; duplicate; reddedildi |
| `pashokitsme/vagcan` ODIS araştırması | README: **291.346 DTC nesnesi**, 696 DOP tablosu, 717 varyant (621 fault table), 282.621 kod; commitli `reference-survey.jsonl`: **6 snapshot / 15 DTC satırı** | PolyForm Noncommercial 1.0.0 | Gerçek ODIS projesi/DB repo'da yok; sadece 6 araç snapshot'ı (ör. `70C unit16 dtc047120`, `713 unit03 00004B/00005B/000129`, `70A unit10 D01721...`, `712 unit44 004F04/004D04`, `70E unit09 000107...`, `710 unit19 010405`) |
| `opendtc.net/brands` | Zaman aşımı; sayfa Seat/Skoda için VW verisi kullanır diyor | — | Dead end |
| `diagobd.com/en/dtc-codes/seat` | Sadece 1 çapraz referans `B201A00` | — | Yetersiz |
| `blafusel.de/obd/vag_codes.php` | 19.869 birleşik VAG DTC iddiası; toplu dump yok, arama formu | — | Toplu çıkarım yok |
| `tuning.wales/technical/dtc_codes/{skoda,seat}` | HTTP 403 | — | Erişilemedi; bypass edilmedi |

---

## 7. URL Ledger ve Dead-End Kayıtları (WP29)

- Web'e çıkmadan önce aday URL'ler `python3 tools/url_ledger.py check ...` ile kontrol edildi. `grep.app/api/search`, `api.github.com/search/repositories`, `sourcegraph.com/.api/search/stream` daha önce `CHECKED_NO_DATA` olduğu için **tekrar taranmadı**.
- **`url_ledger.py sync --strict` çalıştırılmadı** (SQLite yazar; bu turda yasak). Bir sonraki entegrasyonda `08_new_urls_and_dead_ends.json` içindeki 31 yeni URL işlenmeli; 0 SQLite satırı olan repolar `tools/url_ledger_tool_refs.json` içinde `DOWNLOADED_TOOL_OR_REF` olarak işaretlenmelidir.
- Tam liste: `data/staged/wp34_vag/extracted/08_new_urls_and_dead_ends.json`.

### 7.1 Yeni URL'ler (özet)

- **GitHub repoları:** `bbbb-basa/vag-ariza-sozluk`, `ddieseljohnny/Remote-Diag`, `ConnorHowell/vag-uds-ids`, `typhoniks/can-bus-fault-codes`, `autodiag2/database`, `pashokitsme/vagcan`, `riz4d/OpenVAG`; Scapy `secdev/scapy` zaten ledger'da `CHECKED_NO_DATA` idi, raw `definitions.py` + `__init__.py` indirildi; PyVCDS kaynak dosyaları (`baconwaifu/PyVCDS` / lokal `data/vag/pyvcds` aynası, GPL-2.0+).
- **Release:** `https://github.com/autodiag2/database/releases/latest/download/ad_database.sqlite`.
- **Marka/web:** `smart69.ru/stati/kody-oshibok-skoda`, `smart69.ru/stati/kody-oshibok-seat`; `v-tuning.de/dtc-codes/Skoda`; `vag-coding.net/.../vcds-coding-tdi-common-rail-injectors-ima-code` ve `.../vcds-basic-setting-of-g85-steering-angle-sensor`; Ross-Tech wiki sayfaları: `Battery_Replacement`, `Diesel_Particle_Filter_Emergency_Regeneration`, `Throttle_Body_Alignment_(TBA)`, `Working_on_the_Electro-Mechanical_Parking_Brake_(EPB)`, `6-Speed_Direct_Shift_Gearbox_(DSG/02E)`, `7-Speed_Direct_Shift_Gearbox_(DSG/0AM)`, `7-Speed_Direct_Shift_Gearbox_(DSG/0BH/0BT)`, `7-Speed_S-Tronic_Direct-Shift_Gearbox_(DSG/0B5)`, `VW_Passat_(3C)_Parking_Brake`, `VW_Tiguan_(5N)_Parking_Brake`, `VW_Sharan_(7N)_Parking_Brake`, `Audi_A4_(8R/8K)_Parking_Brake_EPB-4`, `Audi_A5_(8T)_Parking_Brake`, `VW_Golf_VII_(5G/AU)_ABS_Brakes`.

### 7.2 Dead-end / ret kayıtları

| URL | Sonuç | Aksiyon |
|---|---|---|
| `https://tuning.wales/technical/dtc_codes/skoda` | HTTP 403 | Bypass edilmedi |
| `https://tuning.wales/technical/dtc_codes/seat` | HTTP 403 | Bypass edilmedi |
| `https://opendtc.net/brands` | Fetch timeout | Dead end |
| `https://blafusel.de/obd/vag_codes.php` | Sadece arama formu; toplu dump yok | Reddedildi |
| `https://diagobd.com/en/dtc-codes/seat` | Sadece `B201A00` çapraz referansı | Yetersiz |
| `https://github.com/riz4d/OpenVAG/releases` | Release/asset yok | Repo code-only; DB yok |
| `https://github.com/dflow81/vag-diag` | Clone fail: Repository not found | Dead end (stale/private) |
| `https://github.com/dspl1236/vagflasher` | Clone fail: Repository not found | Dead end |
| `https://grep.app/api/search` | Ledger'da `CHECKED_NO_DATA` | Kural gereği skip |
| `https://api.github.com/search/repositories` | `CHECKED_NO_DATA` | Skip |
| `https://sourcegraph.com/.api/search/stream` | `CHECKED_NO_DATA` | Skip |
| `https://searchcode.com/?q=seat+skoda+vag+dtc` | Sadece ana sayfa / yararlı sonuç yok | Dead end |
| `https://www.v-tuning.de/dtc-codes/Skoda` | 4.076 jenerik P-kodu | Reddedildi |
| `https://smart69.ru/stati/kody-oshibok-skoda` / `...seat` | Başarılı ama all-rights-reserved, sadece top-40 açıklama | Referans olarak staged; SQLite'a alınmadı |
| `https://github.com/autodiag2/database` | 0 Seat/Skoda bağlı DTC | Negatif sonuç |
| `https://github.com/pashokitsme/vagcan` | Gerçek `.rod`/ODIS DB yok; 6 snapshot / 15 DTC | Kısmi |

---

## 8. Bayt / Satır / Commit / Hash Kanıtları

### 8.1 Üretilen JSON çıkarımları (`data/staged/wp34_vag/extracted/`)

| Dosya | Boyut (B) | Kayıt / kapsam |
|---|---:|---|
| `00_staged_manifest_and_hashes.json` | 13.528 | 34 raw dosya + 7 repo özeti |
| `01_sqlite_baseline_audit.json` | 11.335 | marka bazlı SQLite baseline + kaynak dağılımı |
| `02_vag_uds_routines_and_ecu_ids.json` | 150.561 | 10 Scapy RID + 12 J533 rutin + 3 J533 diğer + 4 vagcan + 12 AL551/DPF + 2×90 UDS ID |
| `03_vag_kwp_vci_and_service_commands.json` | 97.404 | **70 label kaydı + 36 prosedür kaydı** |
| `04_vag_kwp1281_raw_frames.json` | 23.364 | **17 ham çerçeve + 19 başlık** |
| `05_smart69_skoda_dtcs.json` | 1.045.649 | **1.267 DTC kaydı** (40 top + 1.227 full) |
| `06_smart69_seat_dtcs.json` | 472.354 | **578 DTC kaydı** (40 top + 538 full) |
| `07_other_dtc_sources_audit.json` | 28.740 | diğer DTC kaynak denetimleri |
| `08_new_urls_and_dead_ends.json` | 8.970 | 31 yeni URL + dead-end listesi |
| `README.md` | 3.480 | özet ve uyarılar |

### 8.2 Repolar (git commit, worktree boyutu, lisans)

| Repo | URL | Commit | Tarih | Worktree B / dosya (`.git` hariç) | Lisans |
|---|---|---|---|---:|---|
| `autodiag2-database` | `https://github.com/autodiag2/database` | `11e73fd6d105a071fa472f426d23225344921a19` | 2026-08-19 | 18.290.323 / 48.439 | ODbL-1.0 / DbCL-1.0 / GPL-3.0+ |
| `bbbb-basa-vag-ariza-sozluk` | `https://github.com/bbbb-basa/vag-ariza-sozluk` | `40105a71f597268f90ae5153218df117934d45a3` | 2026-12-27 | 792.432 / 6 | kök LICENSE yok; README CC0+MIT kaynak |
| `ddieseljohnny-Remote-Diag` | `https://github.com/ddieseljohnny/Remote-Diag` | `572dcde23c4f34c5dca128cb6a8aadea7cbfb4a0` | 2026-05-29 | 77.967 / 6 | kök LICENSE yok (unspecified) |
| `ConnorHowell-vag-uds-ids` | `https://github.com/ConnorHowell/vag-uds-ids` | `d36abb39254fd81db05d1b6b181b2457d135c629` | 2025-01-27 | 8.356 / 1 | kök LICENSE yok (unspecified) |
| `pashokitsme-vagcan` | `https://github.com/pashokitsme/vagcan` | `81893f6c3d492ff670f7d0c9c7418cb46dfb4455` | 2026-12-07 | 14.348.350 / 585 | PolyForm Noncommercial 1.0.0 |
| `riz4d-OpenVAG` | `https://github.com/riz4d/OpenVAG` | `407d5e042cf46d55087ed4ae4e056605f2b04f08` | 2026-06-27 | 220.282 / 34 | MIT |
| `typhoniks-can-bus-fault-codes` | `https://github.com/typhoniks/can-bus-fault-codes` | `2673c3a50739921253716381f9f5978e07de75d5` | 2026-12-22 | 35.765 / 4 | MIT |

Toplam repo worktree: **33.773.475 B / 49.075 dosya** (`.git` hariç). Raw indirilenler: **14.489.436 B / 34 dosya** (`.txt` yardımcı metin çıkarımları dahil). `data/staged/wp34_vag/` disk kullanımı `.git` dahil **~243 MB**.

### 8.3 Doğrudan indirilen ham dosyalar (SHA-256)

| Dosya | Bayt | SHA-256 |
|---|---:|---|
| `raw/scapy_vw_definitions.py` | 272.648 | `cfb3e5fdce09deb7797eb1aa8aa81c13b490e17c4a8999ad6f4923557d6e7c92` |
| `raw/scapy_vw_init.py` | 284 | `62412f8b7504815b5df59d340f6a36f4b3c3f68bf71067dba0cfd9ff35169757` |
| `raw/PyVCDS_kwp.py` | 13.520 | `6786f9c483687e2f75510ab68acf3e7907b06233aa356071bf6cf167bc4d5051` |
| `raw/PyVCDS_vw.py` | 19.269 | `db21eaa4c1f69bdb4ac80366977ca0d45bd307927088e634e6e62d08373748f7` |
| `raw/autodiag2_ad_database.sqlite` | 10.649.600 | `61f9398f479d2d59a8b44c05da72cb5d519232e915bc7dcdf43f4bb5265baaf3` |
| `raw/web/smart69_skoda.html` | 275.280 | `d17bf8f19fe217b5614cf299d71f8965abd2951eabc55f27426d61b2dd15ae4a` |
| `raw/web/smart69_seat.html` | 234.806 | `07e6b0333544781f9c3fcb13deb5017e59c4892371dbef77f693c4ab60bdab1c` |
| `raw/web/v-tuning_skoda.html` | 2.127.602 | `15ecdb262690bffd7102ecc38fd0ddc47468b6f5bb98cb8b47ad189244dbba2d` |
| `raw/web/vag-coding_ima.html` | 249.100 | `4ffc9ed614b5386b108ac43d0a98a627cf1cc3ab0c99d7b30d7987c93b36119b` |
| `raw/web/vag-coding_g85.html` | 243.313 | `b8d7b95a09f13e36c83bbcda60066ad18a360ae8c312db3cffcbbb03beb93c2d` |
| `raw/web/ross-tech_dpf_regen.html` | 29.140 | `19f24e57e735ff800324ccf23f0af764985b0fc5c3c436ce3edd1187f6fe6a9e` |
| `raw/web/ross-tech_battery_replacement.html` | 33.018 | `85e71043e86829fc5492775baa826f1ca53223a0b309eeb8aa5f4e94b426a31a` |
| `raw/web/ross-tech_tba.html` | 26.788 | `b356ec6bd8ec66e7424e8bcef8515e6f450a73ada3ed0ce8586dc6b99fae9f89` |
| `raw/web/ross-tech_epb.html` | 27.966 | `9539b105544b98d79d8eefa44c9772bda57fc8d886ed91f07b642577ac31d5d4` |

Tüm 34 raw dosyanın SHA-256 listesi `extracted/00_staged_manifest_and_hashes.json` içindedir (Ross-Tech DSG/EPB alt sayfaları dahil).

---

## 9. Sınırlamalar ve Dürüstlük Notları

- **Hiçbir gerçek araç/bench testi yapılmadı**; tüm kayıtlar `vehicle_verified:false`. Yazılım/kaynak uyumu testi bile bu turda yapılmadı (araştırma-only).
- **Ham UDS `0x31` RID'leri hedef servis fonksiyonları için yoktur.** Scapy RID'leri genel VAG haritası, J533/AL551 RID'leri farklı işlevlerdir; bunları DPF/EPB/DSG/TBA/SAS/enjektör/ABS bleed ile eşlemek spekülasyon olur.
- **ODX `IDE...` / `MAS...` isimleri RID değildir**; özellikle `IDE00471 ≠ 31 01 04 71`.
- **Smart69 verisi all-rights-reserved**; sadece top-40 açıklama içerir; tam liste açıklamasızdır ve modeller URL slug'ından türetilmiştir. SQLite'a lisanssız ithal edilmemelidir.
- **VCDS label dosyaları** VAG-COM/VCDS mantıksal kanal/grup tanımlarıdır; ham KWP/UDS çerçevesi değildir. `vagdroid` altında kök lisans dosyası bulunamadı.
- **Ross-Tech içerikleri** Ross-Tech LLC telifli; `vag-coding.net` sayfalarında açık lisans bulunamadı; yerel araştırma referansı olarak staged.
- **`data/staged/wp34_vag/repos/autodiag2-database`** 48.439 dosya / 18,3 MB worktree (git hariç) ve 204 MB clone; `ad_database.sqlite` release'ten ayrıca indirildi.
- **`url_ledger.py sync` yapılmadı**; SQLite'a dokunulmadı (`mtime` 2026-12-28 12:58:36 +0100 olarak korunuyor; bu tur 14:xx).

---

## 10. Sonraki Entegrasyon İçin Öneriler

1. **URL ledger:** `extracted/08_new_urls_and_dead_ends.json` içindeki 31 yeni URL'yi `url_ledger`'a kaydet; `sync --strict` öncesi 0 satırlı repoları `tools/url_ledger_tool_refs.json` içinde `DOWNLOADED_TOOL_OR_REF` olarak ekle.
2. **Rutinler:** Önce yerel VCDS label tabanlı KWP/Coding-II/adaptation/basic-setting kayıtlarını (`03G...`, `1K0...`, `6K0...`, `3U0...`, `022...`, `1C0-ESP...`) uygun yeni `kind`/scope ile marka-bazlı (Seat/Skoda/VW/Audi) ekle; `vehicle_verified:false`, kaynak lisansı ve satır numarası korunmalı. **`erdesigns` sentetik 876 satırı kullanma.** Ham UDS `0x31` için OBDeleven/VCDS/ODIS trace veya lisanslı ODX/`.rod` erişimi olmadan ekleme yapma.
3. **DTC:** `smart69` yalnızca lisans izni alınırsa veya açık lisanslı kaynak bulunursa ithal edilmeli; şimdilik araştırma referansı. Açıklama için top-40 dışındaki detay sayfaları ayrı çekilmeli (yine telif kontrolü ile). Lisans-clean marka ayrımı için resmi/lisanslı Seat/Skoda DTC kaynağı veya VAG kaynaklarında marka kapsamı belgelendirilmiş alt kümeler aranmalı. `autodiag2`, `v-tuning`, `OpenVAG`, `blafusel`, `tuning.wales` bu boşluk için kapalı/negatif.
4. **Türkçe VAG sözlüğü** (`bbbb-basa`) kombinе VAG olduğu için yalnızca `vag` genel kapsamına katkı olarak düşünülebilir; Seat/Skoda marka satırı için doğrudan kopyalanmamalı.
5. **Doküman/hafıza:** Bu rapor ve JSON çıkarımları gitignored staged altında; `PLAN.md` / codebase-memory ADR güncellemesi entegrasyon turunda yapılmalı.
