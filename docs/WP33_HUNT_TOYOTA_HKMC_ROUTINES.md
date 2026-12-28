# WP33 Deep Hunt — Toyota / Lexus & Hyundai / Kia: ABS Hava Alma, D-4D DPF/Enjektör, Hibrit Bakım Modu, 1.6 CRDi / T-GDi & ccNC / E-GMP Boşlukları

**Tarih:** 2026-12-28
**Kapsam:** Toyota / Lexus 2010–2026 (JA, KO, RU, EN, TR) + Hyundai / Kia 2010–2026 (KO, RU, EN, TR, PL)
**Kanıt Seviyesi:** Tüm yeni kayıtlar **`vehicle_verified: false`** (`data/staged/wp33_remaining_gaps/toyota_hkmc/manifest.json`). Hiçbir `.rs`, `.py`, `PLAN.md`, `Cargo.*` veya `data/openlaunch_unified.sqlite` değiştirilmedi; `url_ledger.py sync` çalıştırılmadı (yazma yasak).

---

## 1. Yerel Baz Durumu (`data/openlaunch_unified.sqlite`, `mode=ro`)

| Tablo | Toyota | Lexus | Hyundai | Kia | Genesis |
|---|---:|---:|---:|---:|---:|
| `dtcs` | 11 381 | 154 | 8 453 | 838 | 0 |
| `dids_pids` | 40 811 | 9 520 | 55 167 | 33 381 | 6 454 |
| `routines` | 254 | **0** | 27 038 | 5 664 | 0 |
| `proxi_coding` | 31 | 0 | 0 | 0 | 0 |
| `ecus` | 332 | 34 | 5 158 | 1 260 | 13 |
| `ecu_topology` | 139 | 20 | 161 | 62 | 22 |
| `can_messages` | 2 692 | 182 | 3 345 | 368 | 44 |

**Mevcut rutin kaynakları (tespit edilen boşluklar):**
- **Toyota `routines=254`:** 104 `actuator_test` + 124 `uds_routine` (`data/global/erdesigns-delphi-obd/catalogs/toyota.json` — tek kaynak, doğrulanmamış katalog; `0x7B0 abs_*_bleed` RID'leri `0x0228..0x022B` burada var ama gerçek hex/araç kaydı yok) + 24 `psa_re_ioctl_routine` + 2 `psa_re_routine` (`data/stellantis/psa-re-parsed/diag/*.json`). **Lexus `routines=0`.**
- **Hyundai/Kia `routines`:** tamamı `gds4all_actuationtest` / `gds4all_addfunction` (Hyundai 27 038, Kia 5 664; 2 457 XML dosyasından). DB'de `name LIKE '%dpf%' / '%clutch%' / '%dct%' / '%learning%' / '%regen%' / '%injector%' = 0` (GDS4all isimleri jenerik `GDS4ALL actuation <FILE> idx=<N>`).
- **Yerel mevcut varlıklar:** `data/toyota/gon7187-techstream` (144 MB, MIT, commit `e2cec29f`, Techstream native modül RE; bu raporun ABS/dizel/hibrit hex kaynağı), `data/toyota/ddb2cat`, `data/toyota/obdb`, `data/toyota/opendbc`, `data/toyota/refs/etnga-obd`, `data/toyota/wp18/wp23/wp24_deep_hunt`, `data/hyundai/gds4all` (208 MB; 2 981 XML), `data/hyundai/obdb` (IONIQ-5 529 DID, EV9 600 DID vb. zaten DB'de), `data/hyundai/jejusoul-hkmc-evs`, `data/hyundai/opendbc`, `data/hyundai/wp18/wp23/wp24_deep_hunt`.
- `tools/audit_local_hidden_routines.py` ve `docs/LOCAL_HIDDEN_COMMANDS_AUDIT.md` repoda **yok** (arama yapıldı); bunun yerine yerel metin/kod taraması (`rg` ile `30 81`, `31 01`, `7E3`, `7B0`, `bleed` vb.) + SQLite sorguları yapıldı ve `gon7187-techstream` içindeki gizli `0x30/0x31/0x2E/0x3B` komutları çıkarıldı.

---

## 2. `url_ledger.py check` Kayıtları (WP29)

Her fetch/klon öncesi çalıştırıldı. `SKIP` olanlar **tekrar taranmadı/indirilmedi**.

| URL | Sonuç | İşlem |
|---|---|---|
| `https://github.com/kaikozlov/ghidra_rh850` (+ `.../blob/main/docs/tooling/techstream.md`) | `NEW_URL` | Klonlandı (commit `d736c28c17318cda46f598a7cf9d1b36ebf9325d`, **MIT**); 2.9 GB'dan docs + `data/techstream` + `data/external` + `data/steering_diagnostic_corpus.json` + LICENSE subset'i stage'e alındı (20 MB). |
| `https://github.com/kaikozlov/toyota-diagnostics` | `NEW_URL` | Klonlandı (commit `6df0e24d5e696a33d5dd3acd27234ec26e12cb56`, **unlicensed-public-github**, LICENSE dosyası yok). `catalog/catalog.sqlite` Git LFS pointer'dı; `media.githubusercontent.com` URL'si ayrıca `NEW_URL` çıktı ve **344 793 088 bayt, SHA-256 `ff09ef63…1091`** (README'deki hash ile birebir) indirildi. |
| `https://github.com/philipkocanda/canair` (+ `philipkocanda.github.io/canair/concepts/safety`) | `NEW_URL` | Klonlandı (commit `60667d7533b47b1960c552d19f56c638903e1fa8`, **MIT**; `profiles/` **CC BY 4.0**); 4 HKMC profili (`hyundai-ioniq-ae-ev`, `hyundai-ioniq-5-ne-ev`, `hyundai-kona-os-ev`, `kia-niro-de-ev`) + LICENSE + docs subset'i stage'e alındı (1.3 MB). |
| `https://g-scan.jp/wp-content/uploads/system/toyota-sup.pdf` | `NEW_URL` | İndirildi (191 217 B, 25 sayfa, `ver 2026.11`, PDF oluşturma 2026-10-09 / değiştirme 2026-11-28) + `pdftotext` çıktısı stage'e alındı. |
| `https://priuschat.com/threads/my-duinomite-mega-canview-v4-equivalent-project.112429/page-6` | `NEW_URL` | Fetch edildi (2012 gönderisi: `7E3 04 30 81 06 0n` / `7EB 02 70 81`). |
| `https://priuschat.com/threads/gen2-hv-battery-fan-active-test-30-81-06-0n-drops-to-0-for-10-s-despite-accepted-commands-%E2%80%93-anyon.261580` | `NEW_URL` | Fetch edildi (2026-10-18 gönderisi: timing + fan davranışı). |
| `https://cargeek.org/can/hyundai-canfd` | `NEW_URL` | Fetch edildi; commaai/opendbc rev `6b1645c362` aynası olduğu, 88 upstream + 64 Palisade 2023 mesajının yerel dosyalarla birebir aynı olduğu doğrulandı. |
| `https://github.com/sunnypilot/opendbc` | `NEW_URL` | Sparse klon (commit `9f06a399733e0532778ba18fa7b9e34360f95d9f`) — DBC'ler yerelle aynı (sadece `VAL_ 53 GEAR` farkı), tanılama tablosu yok → **stage edilmedi**, silindi. |
| `https://github.com/kjwamlex/Hyundai_Kia_ccNC_Emulator` | `NEW_URL` | Klonlandı (commit `df270fb8…`); QEMU ccNC kullanıcı-alanı emülatörü, firmware/tanılama tablosu yok → **stage edilmedi**, silindi. |
| `https://github.com/Hyundai-Kia-Connect/kia_uvo` | `NEW_URL` | Klonlandı (commit `102be870…`); bulut API istemcisi, UDS/DID/DTC verisi yok → **stage edilmedi**, silindi. |
| `https://github.com/royjr/opendbc` (+ raw DBC) | `NEW_URL` | Check edildi, **fetch edilmedi** (commaai/opendbc fork'u; parent zaten ledger'da SKIP). |
| `https://github.com/commaai/opendbc` (+ PR #2124) | `SKIP` (`CHECKED_NO_DATA`, rows=0) | Fetch edilmedi. |
| `https://ioactive.com/wp-content/uploads/pdfs/IOActive_Adventures_in_Automotive_Networks_and_Control_Units.pdf` | `SKIP` (`CHECKED_NO_DATA`, rows=0) | Fetch edilmedi (Dead-End). |
| `https://aftermarket.astemo.com/...GUIDE_10000_TOYOTA_MAINTENANCEMODE_25-09-12.pdf` | `NEW_URL` | `curl` DNS hatası (exit 6) → Dead-End. |
| `https://github.com/OpenGK-org`, `https://github.com/OpenGK-org/OpenGK` | `NEW_URL` | Check edildi, fetch edilmedi (gds4all zaten taranmış; aday veri işareti yok). |
| `https://github.com/kaikozlov`, `small-hack-huggingface/obd-intelligence`, `miskibin/obd2-dashboard`, `flowdriveai/opendbc`, `carcoding.app`, `cargeek.org/vehicles/toyota/pids`, `gist.github.com/MaxwellDPS/...`, `tuning.wales`, `softechpro-solutions.com`, `canlogger.csselectronics.com` | `NEW_URL` | Sadece ledger check; fetch edilmedi (öncelikli veri yolu değil / arama snippet'i yeterli). |

**Tüm `NEW_URL` URL'leri:** tam liste `manifest.json.new_urls` (34 URL) ve rapor sonundaki `TRACK_STATS` içindedir.

---

## 3. Toyota / Lexus Doğrulanmış Bulgular

### 3.1 `kaikozlov/toyota-diagnostics` — Techstream/GTS+ 2026.03 DDB Kataloğu (NET-NEW)

- **Dosya:** `kaikozlov__toyota_diagnostics/catalog/catalog.sqlite` — **344 793 088 bayt**, SHA-256 `ff09ef63a171bf7c8386435bf9f83c4a7b84af28aa605733423244060eee1091`, release `2026.03.002.02`, schema `toyota-diagnostics-bundle-v4`, bölgeler **EU / JP / NA**, **201 tablo**.
- **Kaynak/Lisans:** `https://github.com/kaikozlov/toyota-diagnostics` commit `6df0e24d5e696a33d5dd3acd27234ec26e12cb56`; LICENSE dosyası yok → `unlicensed-public-github` (gitignored `data/` altında saklandı).
- **Katalog boyutları:** `ecus=6 408`, `vehicle_definitions=10 789`, `search_records=681 732`, `dtc_entries=132 186`, `diagnostic_codes=38 473`, `decoded_data_id=107 263`, `decoded_monitor=174 772`, `data_list_rows=72 551`, `plan_routine=985`, `plan_direct=2 663`, `legacy_operation_defs=6 466`, `decoded_rob_signal=22 392`.
- **DB ile kaba örtüşme (ekstraksiyon anında hesaplandı):**
  - Katalogda `0xXXXX` formatlı **4 978 distinct DID**; DB token kümesinde bulunan **775** → **≈4 203 net-new DID**.
  - Katalogda **23 505 distinct DTC kodu**; DB'de bulunan **7 991** → **≈15 514 net-new DTC kodu**.
  - `vehicle_definitions` 10 789, `ecus` 6 408 (lexus isimli araç satırı katalogda yok — Toyota-only araç tablosu; Lexus için DDB kategorileri ortak kabul edilip doğrulanmalı).
- **Çıkarılan dosyalar:**
  - `extracted/toyota_catalog_plan_routines.json` — **985 `plan_routine` satırı → 543 unique (name, RID, start/stop/result frame), 301 unique RID** (service `0x31`, positive `0x71`). Not: katalogda tüm `plan_routine` satırları `plan_only`; frame'ler `plan_static_frame.f_materialized_static_request` statik şablonlarıdır ve runtime RID/DID destek kapılarına tabidir.
  - `extracted/toyota_catalog_plan_direct.json` — **2 663 `plan_direct` satırı → 1 342 unique** (service `0x2F`, positive `0x6F`, DID bazlı; `plan_formula_frame.f_materialized_prefix` önekleri).
  - `extracted/toyota_catalog_legacy_bleed_dpf_metadata.json` — `legacy-active-test` içinden **337 satır / 28 kategori** (P3/P4 dönemi `metadata_only`; isim/ECU kanıtı var, wire frame yok).

**Öne çıkan `plan_routine` (0x31) RID/frame örnekleri (tamamı `toyota_catalog_plan_routines.json` içinde):**

| İsim | RID | Start / Stop / Result |
|---|---|---|
| Control the Injection Way / Injection Mode (D-4S) | `0x1105` | `31 01 11 05` / `31 02 11 05` / `31 03 11 05` |
| Hybrid/EV Battery Charge | `0x1107` | `31 01 11 07` / `31 02 11 07` / `31 03 11 07` |
| Hybrid/EV Battery Refrigerant Cooling Valve | `0x1117` | `31 01 11 17` / `31 02 11 17` / `31 03 11 17` |
| Hybrid/EV Battery Refrigerant Cooling Control | `0x1118` | `31 01 11 18` / `31 02 11 18` / `31 03 11 18` |
| Hybrid/EV Battery Water Cooling System | `0x1124` | `31 01 11 24` / `31 02 11 24` / `31 03 11 24` |
| K0 Learning Promotion | `0x1149` | `31 01 11 49` / `31 02 11 49` / `31 03 11 49` |
| AIR PUMP: OFF/ON + ASV B1/B2 (0..5) | `0x1136` | `31 01 11 36 00..05` / `31 02 11 36` / `31 03 11 36` |
| AIR PUMP: OFF/ON + ASV (0..2) | `0x1151` | `31 01 11 51 00..02` / `31 02 11 51` / `31 03 11 51` |
| Stop&Start Permit Cond (Engine/Battery/ABS/A/C) | `0x1101/0x1102/0x1104/0x1105` | `31 01 11 01/02/04/05` |
| Oil Pump / Electromagnetic Oil Pump / Trans Oil Pump Motor | `0x110B / 0x110C / 0x1150` | `31 01 11 0B / 11 0C / 11 50` |
| Check/Control Cylinder Compression/Fuel Cut (çok varyant) | `0x1107/0x1119/0x111A/0x1138/0x113C` | örn. `31 01 11 07 0F 5A 5A`, `31 01 11 1A 3F 5A 5A` |
| PCS Collision Avoidance Assist | `0x1604` | `31 01 16 04` / `31 02 16 04` / `31 03 16 04` |
| PCS Reminder Buzzer / Warning Buzzer | `0x1605 / 0x1601` | `31 01 16 05 / 16 01` |
| LTA Steering Vibration | `0x1588` | `31 01 15 88` / `31 02 15 88` / `31 03 15 88` |
| Brake Ejector VSV Inspection | `0x113B / 0x114B` | `31 01 11 3B / 11 4B` |
| ABS Solenoid / ECB Solenoid / VSC Solenoid (legacy P4 plan) | `0xFFFF` | `31 01 FF FF` (RID 0xFFFF placeholder; gerçek Techstream P4'te alt testlerle kullanılır) |

**Öne çıkan `plan_direct` (0x2F DID) — dizel / hibrit / fren:**

| İsim | DID | Start / Stop (2F) |
|---|---|---|
| DPR Related Memory Reset (dizel DPF) | `0x2826` | `2F 28 26 03` / `2F 28 26 00` |
| DEF SCR Related Memory Reset | `0x2830` | `2F 28 30 03` / `2F 28 30 00` |
| Pilot Injection Volume (+ Select Cylinder/Value) | `0x284A`, `0x2856` | `2F 28 4A 03` / `2F 28 4A 00`; `2F 28 56 03` / `00` |
| Injection Timing (+ Select Cylinder/Value) | `0x284C`, `0x2857` | `2F 28 4C 03` / `2F 28 4C 00`; `2F 28 57 03` / `00` |
| Injector Injection Stopped (Cylinder 1..6) | `0x2841`..`0x2846` | `2F 28 41 03`..`2F 28 46 03` / `...00` |
| Control the Injection Volume / for A/F Sensor | `0x2811` | `2F 28 11 03` / `2F 28 11 00` |
| Control the Target Fuel Pressure Offset | `0x2810` | `2F 28 10 03` / `2F 28 10 00` |
| Diesel Throttle Target Angle Bank 1 | `0x2835` | `2F 28 35 03` / `2F 28 35 00` |
| Test the Turbo Charger Step Motor Bank 1 / VN Turbo Open | `0x2838` | `2F 28 38 03` / `2F 28 38 00` |
| Control VN Turbo 2 Position / VN Turbo 2 Open | `0x2859` | `2F 28 59 03` / `2F 28 59 00` |
| Activate EGR Valve Close Bank 1 / EGR Step Position Bank 1 | `0x2832` | `2F 28 32 03` / `2F 28 32 00` |
| Control the EGR Step Position | `0x2807` | `2F 28 07 03` / `2F 28 07 00` |
| Control Hybrid/EV Battery Cooling Fan | `0x2802` | `2F 28 02 03` / `2F 28 02 00` |
| Activate Hybrid/EV Battery Water Pump | `0x2819` (ve `0x2822`) | `2F 28 19 03` / `2F 28 19 00` |
| Hybrid/EV Battery Heater Relay | `0x2806` | `2F 28 06 03` / `2F 28 06 00` |
| Activate Inverter Water Pump | `0x2801` | `2F 28 01 03` / `2F 28 01 00` |
| Inverter Cooling Fan / Rear Inverter Cooling Fan | `0x281A` / `0x2805` | `2F 28 1A 03` / `00`; `2F 28 05 03` / `00` |
| Charger Cooling Fan / DC-DC Cooling Fan / 48V Battery Cooling Fan | `0x280D` / `0x281B` / `0x2901` | `2F 28 0D 03` / `00`; `2F 28 1B 03` / `00`; `2F 29 01 03` / `00` |
| ABS Solenoid / VSC Solenoid / ABS Motor Relay | `0x2801`, `0x2802`, `0x2804` | `2F 28 01 03` / `00`; `2F 28 02 03` / `00`; `2F 28 04 03` / `00` |
| Brake Booster Motor | `0x2804` | `2F 28 04 03` / `2F 28 04 00` |

**Legacy (P3/P4) isim kanıtı — `metadata_only`, frame yok** (`toyota_catalog_legacy_bleed_dpf_metadata.json`):
- ABS/brake kategorileri (8, 105, 425, 509, 525, 573, 627): `Air Bleed`, `Power Supply Air Bleeding Pattern1/2`, `Actuator Air Bleeding Pattern`, `Drain System Air Bleeding Pattern`, `RR Wheel Air Bleeding Pattern`, `RL Wheel Air Bleeding Pattern`, `Pilot Chamber Air Bleeding Pattern`, `High Pressure Tube Air Bleeding`, `3rd/2nd Sys. Air Bleeding`, `Pressure Bleeding`, `Activate the VSV for Air Bleed Control`, `Activate the Release Cylinder Air bleeding`, `Air-bleeding for fuel return less`.
- Dizel motor kategorileri (61, 64, 234, 235, 302, 372, 373…): `Activate the DPF Rejuvenate (S)`, `Activate the DPF Rejuvenate (PM)`, `Pilot Injection Volume (+Value/Select Cylinder)`, `Injection Timing`, `Injector Cut #1..#4`, `Control the Injection Volume`, `A/F Control`.

### 3.2 Toyota `7B0` ABS Hava Alma / Fren Bleed `0x30` & `0x31` Komutları (gon7187/techstream, MIT)

Kaynak: `data/toyota/gon7187-techstream` commit `e2cec29fd86af4427a9f7ba06a61df8ad9368fb8` — Techstream native modül DLL'lerinin statik RE'si (araç logu değil; **wire bytes modül kodundan birebir**). `scripts/utility_ex_chassis.py`, `scripts/utility_ex_ty_chassis.py`.

| Modül / Op | Wire komutları (hex) | Zamanlama / Not | Satır |
|---|---|---|---|
| **ABS40** `VSCLine_AirBleeding` | `30 22 02 03 03`, `30 22 02 0F 0F`, `30 21 01 FF FF`, `30 21 02 FF 00`, `30 22 00 0C 00`, `30 22 00 0F 00` | Stage 1..25; her stage: cmd0 → cmd1 (1.5 s keepalive) → 5× (cmd2 → 1000 ms → cmd3) [ilk turda 3000 ms aralık] → cmd4 → cmd0 → 1500 ms → cmd0 → 1500 ms → cmd5 → 22000 ms. Support cache type 2 sub `0x21` mask `FF FF`, sub `0x22` mask `0F 0F`. Hata bitmask → `1100+errors`. | `_bleed40` L2891 |
| **ABS01** `Conf_typeof_AirBleeding` | `21 08` (reply[1]=08, reply[2] **07** = air-bleeding type) sonra A8 support sub `0x21`/`0x22` | Ön/arka maske doğrulaması (`0xA`/`0xC` bitleri) ve padding sayıları | `_flow01` L1414 |
| **ABS01** `Bleed_The_Air` | Ön (`0x226`): `30 21 00 02 02` + NN×`00`; Ön (`0x227`): `30 21 00 08 08` + NN×`00`; Arka (`0x228/0x229`): `30 22 00 0C 0C` + NN×`00` | NN = A8 support'tan gelen sıfır padding sayısı (ön counts[0:4] ≤255; arka counts[4:8] ≤0x101B) | `_flow01` L1414 |
| **ABS01** `BeginSolenoidDrive` | `0x226`: `30 21 02 02`; `0x227`: `30 21 08 08`; diğer: `30 22 0C 0C` | 2000 ms tekrar; pozitif yanıt 2 bayt `70 21/22` | `_abs01_start` L648 |
| **ABS15** `StartAirBleeding(pattern 0..4)` | p0 `30 2E 00 08 08`; p1 `30 2E 00 10 10`; p2 `30 2E 00 20 20`; p3 `30 2D 00 40 40`; p4 `30 2D 00 00 10 10` (+ destek sayısı kadar `00` padding; `2D` için +2) | Padding A8 mask sayısından (≤253) | `_pattern15` L1089 |
| **ABS15** `ExecuteAirBleeding` | p1 → `21 BF` poll (1503=busy, 1000 ms, max 15 s) → p2 → poll → `30` stop | `21 BF → 61 BF <flag>` (bit0=busy) | `_execute15` L1185 |
| **ABS15** `EndActiveTest / ShiftTestMode / ShiftNormalMode` | `30` / `10 40` / `10 01` | — | `_abs15` L1206 |
| **ABS22** solenoid/bleed sekansı | `30 21 02 FF 55`, `30 21 02 FF FF`, `30 21 02 FF FF`, `30 21 02 FF 55`, `30 21 00 FF 00` (release) | 2 tur; ilk 4 komut arası 1000 ms, release sonrası 3000 ms; sonra `30 03 05 02 02`, 7000 ms, `30` | `_abs22` L1291 |
| **ABS25** `ForcedActuatorRefresh` | `30 2E 00 00 00 08 08` | Hata olursa `30` stop; `ConfirmActivatingFlg` `21 BF` 1000 ms | `_abs25` L1343 |
| **ABS36** ECB/ZeroDown/Dealer/Motor | `31 01 11 35` (stop `31 02 11 35`); `31 01 11 32` (stop `31 02 11 32`, hata sonrası 3000 ms); `31 01 11 0C 01` (normal `31 01 11 0C 00`); `StopRoutine`: 20000 ms → `31 02 11 32` → `10 01`; `Motor_Deactivate`: `22 20 02` → `2E 20 02 <payload>` byte4=`80` → 1000 ms → `22 20 02` bit6 | Support `22 20 02` reply[3]&0x40 | `_abs36` L723 |
| **ABS37** `ForcedActuatorRefresh` | `31 01 11 38` (start) / `31 03 11 38` (poll, reply[4] 0/1=busy, 2=done) / `31 02 11 38` (stop) | 1000 ms poll | `_refresh37` L794 |
| **ABS38** ECB / Accumulator / Vacuum | `31 01 11 35` (stop `31 02 11 35`); `31 01 11 32` (stop `31 02 11 32`, 3000 ms); `VacuumFillingFlg`: `31 02 11 35` → 1000 ms → `2E 20 02 <cache>` byte3=`E0`(kind1)/`C0`(kind2), byte4=`40` → 1000 ms → `22 20 02` (reply[4]&0x80==0 olmalı) | Support: `22 01 01` reply[7]&80; `22 20 00` reply[3]&40; `22 20 02` reply[3]&E0/C0; `31 01 10 01` reply[6]&40; `31 01 11 00` reply[10]&48 | `_abs38` L904 |
| **ABS48** (TY chassis) `StartRearAirBleedingDrive` | **`31 01 11 69`** (stop `31 02 11 69`, hata yolunda 3000 ms) | `StartECBProhibitionControl`: `31 01 11 35` / `31 02 11 35`; dealer: `31 01 11 0C 01` / `31 01 11 0C 00`; `VacuumFillingIncomplete`: `22 20 02` → `2E 20 02 <payload[0]> 80 <payload[2:]>` → 1000 ms → `22 20 02` | `_abs48` L1153 |
| **ABS50** (GTS current) `RearAirBleeding` | `31 01 11 69` (başarılıysa oturum korunur `0x125D`; değilse `31 02 11 69`); `Next_2`: 20000+1000 ms → `31 01 11 69` (`0x125F`), başarısızsa `31 02 11 69`; timeout `31 02 11 69` | `ECBProhibitionControl`: 1000 ms → `31 01 11 35` / `31 02 11 35`; `SLM2Refresh`: `31 01 11 66 02` → `22 10 2D` 1000 ms poll (reply[16]&40==0), hata `31 02 11 66`; `VacuumFillingIncompleteFlagReset`: `22 20 02` (reply[3]&80) → `2E 20 02 <cached>` → 1000 ms → `22 20 02` | `_abs50` L2721 |

> **Uyarı:** Bu komutlar `0x7B0/0x7B8` ABS/EPB ECU'suna yönelik kabul edilir (Toyota konvansiyonu; `data/toyota/refs/etnga-obd/ecus/brake.md` 0x7B0'ı Brake/EPB olarak doğrular; ancak bZ4X'te gözlenen servisler yalnız `10/19/22/3E`'dir). Gerçek araçta `0x30/0x31/0x2E` yazma sınıfıdır; OpenLaunch `--mode real` (RealReadOnly) bunları bloklar. Bench/araç testi olmadan çalıştırılmamalıdır (`vehicle_verified:false`).

### 3.3 D-4D Dizel DPF / Enjektör Kodlama & Servis Rutinleri (gon7187, MIT)

Kaynak: `scripts/utility_ex_powertrain.py` ve `scripts/utility_ex_ty_powertrain.py` (statik RE; wire bytes birebir).

| Modül / Op | Wire komutları (hex) | Not / Satır |
|---|---|---|
| **ECD** `Ex2ECD_57_DPFAshValueClear` | `3B 00` (6-bayt reply; reply[4]&0x01 ise) → `3B 18` + 14×`00`; değilse `3B 27` + 5×`00` | DPF kül değeri sıfırlama; reply[1]==request[1]. `_crank_or_ash` L790 |
| **ECD** `Ex2ECD_11_InitCrankTimeValue` | `3B 11` + 18×(`80 00`) + `00` (39 B) → `3B 00` (reply[5]&0x10) → `3B 1C` + 18×(`80 00`) + `00` | Krank zamanı init. L790 |
| **TY ECD** `ECD55 reset` / `ECD57 DPFAshValueClear` | `2E 20 17 00 00 00 00` / **`2E 20 14 00 00 00 00 00`** | Session `10 01`→`10 03`; sonra `10 01` restore; reply[1:3]==request[1:3]. `_ecd_reset` L2012 |
| **ECD** `Ex2ECD_25_ClearLearningValues` | her silindir için (bitmap bit 0..7): `3B 10 <cyl 1..8>` + 16×`00` (19 B) | 100 ms bekleme; ilk hatada dur. `_clear_learning` L870 |
| **ECD** `Ex2ECD_22_ClearZFCLearningValues` | her silindir: `3B 19 00 <cyl>` + 7×`00` (11 B) | 100 ms bekleme. L870 |
| **ECD** `Ex2ECD_12_InitAFSensorLearn` | `3B <selector> 00 00 00 00` | selector = arg low byte. L790 |
| **ECD** `Ex2ECD_31_ReadCode` / support / preset | `A9 00`, `A9 20`; `A9 02/06/07<cyl>/09/0E/0F/12/15`; `A9 5A`; `3B 5A <val>`; `3B 00`; `3B 06 01`; `3B 19 00 <cyl>` | `_read_ec31` L895 / `_preset` L829 |
| **TY EFI** `EFI28 learning reset` | `3B 1E 5A` → 1000 ms → `04` → 2000 ms | `_efi_learning_reset` L1470 |
| **TY EFI** `EFI58 PM regeneration` | start `31 01 11 3E <reason-1>`; poll `31 03 11 3E` (200 ms; reply[4]=2 done); result DID `22 12 1A`; stop `31 02 11 3E`; support/read `22 11 75` / `22 11 76` | Dizel PM filtresi rejenerasyonu. `_pm_start` L1890 / `_pm_result` L1941 / `_pm_read` L1973 |
| **TY EFI** `EFI59 ten-record routine` | seçili kayıt (0..9): `31 01 11 4A <record byte>`; poll `31 03 11 4A` (10-bayt sonuç); stop `31 02 11 4A` | 200 ms poll; session `10 01`→`10 03`. `_efi59_routine` L1157 |
| **TY EFI** `EFI53 routine` | start `31 01 11 40 <selector 02|00> 65`; poll `31 03 11 40` (byte1: 1 pending, 2 done); stop `31 02 11 40` | 200 ms poll. `_efi53_routine` L1294 |
| **TY EFI** `EFI54 throttle learning` | `31 01 11 93` | `_efi_throttle` L1429 |
| **TY HNSCR** (dizel SCR) `HNSCR01 reset` / `HNSCR02` | `31 01 12 01` (reset); `31 <1|2|3> 11 <low>` + payload; okuma `21 <high> <low>` | `_hnscr_read` L567 / `_hnscr_routine` L580 / `_hnscr_reset` L720 |

**Tarihli birincil/üçüncü taraf kanıt:** Jiseki **G-Scan Toyota/Lexus 作業サポート項目一覧 ver 2026.11** (PDF oluşturma 2026-10-09, değiştirme 2026-11-28; 25 sayfa; 191 217 B) — dizel TCCS için `Ａ／Ｆセンサー学習値初期化 (dizel)`, `触媒熱劣化学習値初期化 (dizel)`, `広域気筒間補正学習値初期化`, `ＤＰＦ堆積量初期化`, `ＤＰＮＲ劣化記録初期化`, `ＤＰＲ強制再生`, `Ｓ被毒回復制御`, `ＤＰＮＲ強制再生（ＰＭ）`, `ＤＰＮＲ強制再生（Ｓ）`, `微小噴射量通常学習 (dizel; motor/enjektör değişimi)`, `微小噴射量詳細学習`, `微小噴射量学習初期化`, `サプライポンプ学習値初期化`; fren ABS_VSC_電動PKB için `エア抜き`, `ブレーキラインエア抜き`, `ブレーキシステムエア抜き`, `減圧系エア抜き`, `吸入系エア抜き`, `一括学習`, `ＥＰＢ初期化`, `整備モード移行` vb. (217 eşleşen satır `extracted/toyota_gscan_2026_11_relevant_items.json`).

### 3.4 Toyota / Lexus Hibrit Bakım Modu `0x31` / `0x30` (mevcut `7E3 30 81` ötesi)

1. **Hibrit check/maintenance-mode state machine — RID `0x1002`** (`kaikozlov/ghidra_rh850`, MIT, `docs/tooling/techstream.md:2349-2352`):
   - Kategori **397 (`HV_P5.ddb`, Hybrid Control)**; yalnız Hybrid397 `ConfCheckModeP5_DT.dll` (rol `0x17`) ve `ChangeCheckModeP5_DT.dll` (rol `0x18`) bağlar; Brake435/FRC498 bağlamaz.
   - **Start:** `31 01 10 02` — **Stop:** `31 02 10 02` — **Result:** `31 03 10 02` (pozitif sonuç kontrolü **`71 03 10 02 01`**). UDS `10 01`/`10 03` DiagnosticSessionControl'den bağımsız çalışır.
2. **Hybrid P5 diğer wire öğeleri** (`docs/tooling/techstream.md:2280-2490`):
   - Session `10 01` → `10 03`; keepalive/session okuma **`22 F1 86`** (reply `62 F1 86 xx`; byte3 = session).
   - Direct Active Test örneği: **Activate the Inverter Water Pump** (`test 0x0001`, DID `0x2801`, bit15): read probe `22 28 01` → `62`; `N=2` varsayımıyla OFF `2F 28 01 03 00 00 00 00`, ON `2F 28 01 03 00 01 00 01`, STOP `2F 28 01 00 00 00 01`. Kategori 397'de 29 direct (type68) + 10 routine (type71) adayı, 1 464 monitor satırı (1 411'i Active-Test üyesi).
   - `FRC_P5` PCS Collision Avoidance Assist: Active Test `0xA411`, RID `0x1604` → start `31 01 16 04`, stop `31 02 16 04`, result `31 03 16 04` (`techstream-ddb-pipeline.md:722`).
   - `FRC_P5` LTA Steering Vibration: `0xA429`, RID `0x1588` → `31 01 15 88`, `31 02 15 88`, `31 03 15 88` (`techstream.md:2467`).
3. **Katalog hibrit routine/direct testleri** (`plan_routine` / `plan_direct`, 2026.03):
   - RID'ler: `31 01 11 07` Hybrid/EV Battery Charge; `31 01 11 17` Battery Refrigerant Cooling Valve; `31 01 11 18` Refrigerant Cooling Control; `31 01 11 24` Battery Water Cooling System (stop `31 02 ...`, result `31 03 ...`).
   - DID'ler: `2F 28 02 03/00` Hybrid/EV Battery Cooling Fan; `2F 28 19 03/00` Battery Water Pump; `2F 28 06 03/00` Battery Heater Relay; `2F 28 01 03/00` Inverter Water Pump; `2F 28 1A 03/00` Inverter Cooling Fan; `2F 28 05 03/00` Rear Inverter Cooling Fan; `2F 28 1B 03/00` DC/DC Cooling Fan; `2F 28 0D 03/00` Charger Cooling Fan.
4. **gon7187 TY HV/ECT (hibrit) native modül hex'leri** (MIT):
   - **HV15/HV17 reset:** `3B 31 01` (HV fuse load history reset) / `3B 1F 01` (battery status info reset); **HV11:** `3B 21 01` (HV service); **HV13:** 10 000 ms bekle → `3B 23 01` (READY-ON prohibition cancel).
   - **HV18/HV19:** `3B 41 <mask> <mask>` (mask `0x10` HV18, `0x08` HV19) + veri; readback `21 B0` (beklenen `10 68` / clear `00 00`); **HV21/HV22:** `3B 44 08 …` (payload 11:13), readback `21 B0`; **HV20:** `A9 44`; **HV14:** `22 81` (16 big-endian sıcaklık min) / `22 87` (blok gerilim ortalamaları); **HV10/HV12:** `21 93`, `21 92`, `3B 1F 01` + `0x19` DTC okuma.
   - **ECT01/02/03/09/10/12/14 routine'leri:** RID `0x118B, 0x1196, 0x119B, 0x119F, 0x1197, 0x11A2, 0x1195` → start `31 01 11 xx`, poll `31 03 11 xx` (200 ms; reply[4]≤1 pending, 2 done), stop `31 02 11 xx`; session `10 01`→`10 03`.
   - **FCHV (Mirai):** `31 01 11 1A 01` (FC stack inspection mode), FCHV routine `0x111B`, `0x1188`.
5. **Mevcut `7E3 30 81` doğrulaması + yeni 2026 kanıtı** (PriusChat, Gen2 Prius 2004–2009):
   - CAN `7E3`: **`04 30 81 06 0n`** (ISO-TP payload `30 81 06 0n`; `n=1..6` fan hızı, `0`=normal mod) → yanıt CAN **`7EB`: `02 70 81`**.
   - 2026-10-18 PriusChat thread: komut ~2.4 s aralıkla tekrarlanıyor; ECU son kabul edilen komuttan **~6.1–6.6 s** sonra fan aktif testini iptal ediyor; `21 CF` fan hızı/VMF, `21 CE` akım/SOC veriyor; hız 3–4'te nadiren 0'a düşüp 1→2→3 rampalıyor (VMF 8.6 V → 10.8 V). Kalıcı "set speed" komutu bilinmiyor; Techstream aynı testi kullanıyor.

### 3.5 Lexus Boşluğu
- DB'de **Lexus `routines=0`**; `toyota-diagnostics` kataloğu Toyota-only araç tablosu içerir (Lexus isimli `vehicle_definitions` = 0). Bununla birlikte Techstream DDB kategori yapısı Toyota/Lexus ortaktır (HV/Brake/Engine); Lexus için RID/DID eşlemesi bu katalogla **doğrulanamaz** → `EXPLICIT_GAP`.

---

## 4. Hyundai / Kia Doğrulanmış Bulgular

### 4.1 GDS4all Kapsam Analizi (net-new değil, boşluk tespiti)
- `data/hyundai/gds4all/README.md`: *"Command line GDS parser for **2010 and prior** Hyundai vehicles"*; `vehiclesdata_KME.xml` en yüksek model yılı **2006**, `vehiclesdata_HME.xml` **2011**.
- 2 981 XML / 2 457'si `routines` kaynağı; 524 XML routine kaynağı değil (dil paketleri `ADD-*.xml`, `vehiclesdata`, `add-ENG.xml`, `keyvalue.xml` vb.).
- Anahtar kelime taraması: `D4FB` yalnız 1 dosyada (vehiclesdata_KME'de motor etiketi `U 1.6L VGT DIESEL(D4FB)`), `D4FC=0`, `G4LD=0`, `T-GDi=0`, `ccNC=0`; `DCT` yalnız `keyvalue.xml`/`add-ENG.xml` metinlerinde (**DCT Learning Function**, function `41400`; `LUK DCT AS Manual Learning`, `463`) — gövde/addfunction XML'i bu repoda yok.
- DB `routines` içinde `31 86 02 01/00` **22 satır** zaten var (DB01G0/DB02G0/DSLUG0 gibi dosyalardan, `gds4all_actuationtest`); ancak `dpf/clutch/dct/learning/regen/injector` isimli rutin **0** (jenerik isimlendirme + `add-ENG.xml` okunmamış).
- **Sonuç:** 1.6 CRDi (D4FB/D4FC) ve 1.0–1.4 T-GDi (G4LD/G4LA) DPF/oil reset/DCT clutch/EPB gerçek `0x31`/`0x2E` hex'leri GDS4all kapsamı dışında; kamuya açık kaynaklarda bulunamadı → **EXPLICIT_GAP**.

### 4.2 `philipkocanda/canair` — Hyundai Ioniq AE EV Gerçek-Araç Profili (NET-NEW DIDs + DTCs)
Kaynak: `https://github.com/philipkocanda/canair` commit `60667d7533b47b1960c552d19f56c638903e1fa8`; kod MIT, `profiles/` **CC BY 4.0**. Profil kendi beyanına göre Ioniq AE'de tüm alt sistemlerde doğrulanmış; OpenLaunch'e aktarımda yine `vehicle_verified:false`.

- **30 ECU, 71 PID/DID, 377 DTC.**
- **DB'de olmayan 37 DID** (tam liste `extracted/hkmc_canair_ioniq_ae_and_egmp_profiles.json`):
  `2201A2, 2201A6, 2212A0, 224710, 22B004, 22B005, 22B006, 22B007, 22B00A, 22B00B, 22B00D, 22B00F, 22BC02, 22BCFD, 22BCFF, 22C001, 22C003, 22C004, 22C005, 22C007, 22C008, 22C009, 22C00A, 22C010, 22C011, 22C012, 22C013, 22C014, 22C350, 22CC01, 22F101, 22F103, 22FA00, 22FA01, 22FA02, 22FA06, 22FA07`.
- **DB'de olmayan 226 DTC** (377'nin 151'i DB'de vardı): örnek `B2915, B2916, B2919, B291A, B291B, B2920, B2921, B1603, B1609, B168A, C1663, C170A, C170C, C170D, C182B, C182C, P0B3B, P0B40, P0B45, P0B4A, P0B4F, P0B54, P0B59, P0B5E, P0B63, P0B68, P0DE6, P0DE7, B2211…` (kod + açıklama + ECU + TX ID extract JSON'da).
- `actions.yaml`: `10 D1` functional Sleep Mode Start Request; IGPM `2F BC 44 03` (IG3 röle kapat) → 3 s bekle → oku → `2F BC 44 00` release; `0x587` TMU11 broadcast frame (mask `10 00 00 00 00 00 00 0F`, counter byte7 low nibble) — gerçek araç davranışı/profil eylemleri.

### 4.3 E-GMP / Ioniq 5 (NE) CAN-FD Profili (CC BY 4.0)
- **14 ECU / TX ID:** ICU `0x770`, BMU `0x7E4`, ICCU `0x7E5`, VCMS `0x744`, VCU `0x7E2`, MCU `0x7E3`, IEB `0x7D1`, MDPS `0x7D4`, IBU `0x7A0`, HVAC `0x7B3`, CLU `0x7C6`, MFC `0x7C4`, RDR `0x7D0`, Unknown-730 `0x730`.
- **CAN-FD segmentleri:** `P-CAN`, `C-CAN`, `G-CAN`, `E-CAN` (CAN FD); **klasik:** `B-CAN`, `M-CAN`, `D-CAN`, `I-CAN`; OBD-II portu `D-CAN` üzerinden **ISO 15765-4 11-bit 500 kbit/s**; ICU (`0x770`) gateway. ISO-TP padding: **tx `0x55`, rx `0xAA`** (ES95486).
- 22 PID'in **tamamı** DB'de zaten var (OBDb Hyundai-IONIQ-5); DTC yok. Katkı: net-new **E-GMP CAN-FD bus ayrımı + ECU adres/rol tablosu** (`extracted/hkmc_canair_ioniq_ae_and_egmp_profiles.json` → `egmp_ioniq5_canfd`).
- Kona OS EV (9 ECU / 11 PID) DB'de tamamen mevcut; Kia Niro DE EV profilinde PID tanımı yok (24 ECU iskeleti).

### 4.4 ccNC / CAN-FD DBC Kontrolü
- Yerel `data/hyundai/opendbc/hyundai_canfd.dbc` **51 mesaj** + `_hyundai_canfd_common.dbc` **37 mesaj** = **88** (CCNC_0x161/0x162 dahil); `commaai/opendbc` upstream (CarGeek rev `6b1645c362` "88 messages") ile **birebir aynı**.
- `sunnypilot/opendbc` (commit `9f06a399…`, 2026-12-26) aynı 51+37; tek fark `VAL_ 53 GEAR` satırında `4 "S"` eklenmesi; `_hyundai_canfd_common.dbc` SHA-256 aynı. `interface.py` ccNC fingerprint mantığı içerir ama DID/DTC tablosu yok.
- CarGeek sayfasındaki **152 mesaj** = 88 upstream + 64 `hyundai_palisade_2023.dbc` (yerel `data/hyundai/opendbc/hyundai_palisade_2023.dbc` 64 mesaj) → **net-new mesaj yok**.
- `commaai/opendbc#4286` (2026-12-27) `CRUISE_BUTTONS_ALT` `0x1AA` ADAS sinyalleri ekliyor (tanılama DID/DTC değil; not).

### 4.5 HKMC Boşluk Özeti
- **1.6 CRDi / 1.0–1.4 T-GDi DPF / oil reset / EPB / DCT clutch adaptation gerçek `0x31`/`0x2E` hex'i:** açık kaynakta yok (GDS4all 2010-öncesi; GDS/GDS-Mobile tescilli; EN/KO/RU/TR/PL aramaları sadece prosedür/manuel veriyor) → **NeedsCapture**.
- **2021+ ccNC UDS DID/DTC tabloları:** OBDb E-GMP PID'leri DB'de zaten var; ccNC'ye özel DID/DTC tablosu kamuya açık değil → **NeedsCapture** (ccNC CAN-FD DBC'si zaten yerel).
- **Not:** canair Ioniq AE 37 DID + 226 DTC net-new olarak stage edildi ve hemen import edilebilir.

---

## 5. Stage Edilen Doğrulanmış Dosyalar (Gitignored)

Klasör: `/home/kemal/Desktop/openlaunch-tr/data/staged/wp33_remaining_gaps/toyota_hkmc/` — toplam **353 MB / 445 dosya**; `manifest.json` (per-file SHA-256, URL/repo, commit, lisans, counts, `vehicle_verified:false`).

| Dosya | Boyut | SHA-256 | Kaynak / Lisans | Sayım |
|---|---:|---|---|---|
| `extracted/toyota_gon7187_abs_bleed_routines.json` | 12 448 | `e9bc5330901d3ce4b388a69bc35b0cb02a8f820a3772d86024b01a8b89b1fc27` | gon7187/techstream `e2cec29f` · MIT | 14 modül/op bloğu |
| `extracted/toyota_gon7187_diesel_hybrid_routines.json` | 14 939 | `f9266343adf50d07c1ccfd1eef5b3b835bf02a39e6f5e973033f4069c6cf1740` | gon7187/techstream · MIT | 13 dizel + 6 hibrit blok |
| `extracted/toyota_ghidra_hybrid_checkmode.json` | 2 321 | `c558185f5c94741d6b3284238d3ebc04a34b2826f4a4bc6d145983e59f2c393b` | kaikozlov/ghidra_rh850 `d736c28c` · MIT | RID 0x1002 / 0x1604 / 0x1588 |
| `extracted/toyota_catalog_plan_routines.json` | 136 488 | `104e365038e4eb391bb9e6bfa3c58ba3764ea627c16c1c9f5637a5c67269b815` | kaikozlov/toyota-diagnostics `6df0e24d` · unlicensed-public-github | **985 satır → 543 unique, 301 RID** |
| `extracted/toyota_catalog_plan_direct.json` | 369 449 | `549b72e06d937a96c00ad66d93f6e93bb20c55c4022ad9a4115a97c6363c0211` | kaikozlov/toyota-diagnostics · unlicensed-public-github | **2 663 satır → 1 342 unique** |
| `extracted/toyota_catalog_legacy_bleed_dpf_metadata.json` | 64 227 | `577a6432c4388e9224788a33255632aa8ffe9531a0b893e7809bc360e59c0c90` | kaikozlov/toyota-diagnostics · unlicensed-public-github | **337 satır / 28 kategori** |
| `extracted/hkmc_canair_ioniq_ae_and_egmp_profiles.json` | 120 525 | `454549e741cfef73b4966a1c96bf38e5df3434bd38860e4a8b2df01044bfec7b` | philipkocanda/canair `60667d75` · CC BY 4.0 / MIT | Ioniq AE 30 ECU/71 PID/377 DTC (37 DID + 226 DTC yeni); Ioniq 5 NE 14 ECU/22 PID |
| `extracted/toyota_gscan_2026_11_relevant_items.json` | 25 871 | `e760cf3a63d01585ea669ef477fb4c3ccaf9358e2f11a4933778796903695298` | g-scan.jp PDF (ver 2026.11) | 217 eşleşen iş destek satırı |
| `gscan_toyota_sup_ver2026.11.pdf` | 191 217 | `b50c013e24a96cc8a2e4c2383069d8ce890be257ef961e530a2507a9c96c943d` | `https://g-scan.jp/wp-content/uploads/system/toyota-sup.pdf` · public PDF (copyrighted; gitignored) | 25 sayfa |
| `gscan_toyota_sup_ver2026.11.payload.txt` | 57 855 | `0b255b0c851b08011145bb8f85b04a6ab3de27ebd080b227aa33b26f070d2abc` | aynı PDF `pdftotext` | 1 579 satır |

**Repo snapshot'ları (manifest.repositories):**
- `kaikozlov__toyota_diagnostics/` — commit `6df0e24d5e696a33d5dd3acd27234ec26e12cb56`; `catalog/catalog.sqlite` **344 793 088 B**, SHA-256 `ff09ef63a171bf7c8386435bf9f83c4a7b84af28aa605733423244060eee1091`; 184 dosya / 345 909 099 B; lisans `unlicensed-public-github`.
- `kaikozlov__ghidra_rh850/` — commit `d736c28c17318cda46f598a7cf9d1b36ebf9325d`; MIT; subset 143 dosya / 20 118 743 B (`docs/tooling/techstream.md` SHA `4ffb4a02…`, `techstream-ddb-pipeline.md` SHA `c4417c62…`, `data/steering_diagnostic_corpus.json` SHA `48158bbc…`).
- `philipkocanda__canair/` — commit `60667d7533b47b1960c552d19f56c638903e1fa8`; MIT + CC BY 4.0; subset 107 dosya / 1 329 279 B (4 HKMC profili).

> **Yeni hex/DTC sayımı:** `1 664` distinct katalog hex frame (routine/direct) + `154` distinct RE hex string'i + `226` yeni DTC = **2 044**.

---

## 6. Ölü-Uç Defteri (Dead-End Ledger, 2026-12-28)

| Hedef / Kaynak | URL | Kanal | Durum / Sebep | Tarih |
|---|---|---|---|---|
| `sunnypilot/opendbc` | `https://github.com/sunnypilot/opendbc` | GitHub | Klonlandı; DBC'ler yerelle aynı (sadece `VAL_ 53 GEAR` `4 "S"` farkı), tanılama DID/DTC tablosu yok → **DUPLICATE_NOT_STAGED** | 2026-12-28 |
| Hyundai/Kia ccNC Emulator | `https://github.com/kjwamlex/Hyundai_Kia_ccNC_Emulator` | GitHub | QEMU head-unit emülatörü; firmware yok, CAN/DID/DTC tanılama tablosu yok | 2026-12-28 |
| Hyundai-Kia-Connect/kia_uvo | `https://github.com/Hyundai-Kia-Connect/kia_uvo` | GitHub | Bulut API istemcisi; UDS/DID/DTC verisi yok | 2026-12-28 |
| `royjr/opendbc` | `https://github.com/royjr/opendbc` | GitHub | `NEW_URL` check; fetch edilmedi (commaai/opendbc fork'u, parent SKIP) | 2026-12-28 |
| CarGeek Hyundai CAN FD | `https://cargeek.org/can/hyundai-canfd` | Web | commaai/opendbc rev `6b1645c362` aynası; 152 = 88 (yerel) + 64 Palisade (yerel) → net-new yok | 2026-12-28 |
| Astemo Toyota maintenance-mode PDF | `https://aftermarket.astemo.com/...GUIDE_10000_TOYOTA_MAINTENANCEMODE_25-09-12.pdf` | Web | `curl` DNS hatası (exit 6) — ulaşılamadı | 2026-12-28 |
| IOActive Adventures in Automotive Networks PDF | `https://ioactive.com/wp-content/uploads/pdfs/IOActive_Adventures_in_Automotive_Networks_and_Control_Units.pdf` | Web | `url_ledger`: `SKIP` (`CHECKED_NO_DATA`, rows=0); tekrar fetch edilmedi | 2026-12-28 |
| `commaai/opendbc` + PR #2124 | `https://github.com/commaai/opendbc` | GitHub | `url_ledger`: `SKIP` (`CHECKED_NO_DATA`, rows=0); tekrar fetch edilmedi (yerel `data/hyundai/opendbc` + wp23 `egmpdbc` kullanıldı) | 2026-12-28 |
| mhhauto GDS thread | `https://mhhauto.com/` | Forum | Login/registration-gated; erişilmedi (policy) | 2026-12-28 |
| HKMC 1.6 CRDi / T-GDi DPF/oil reset, DCT clutch, EPB hex | GDS4all (2010-öncesi) / GDS-Mobile tescilli; EN/KO/RU/TR/PL aramaları | Web/GitHub | Ham `0x31`/`0x2E` hex yok; yalnız prosedür/manuel → **EXPLICIT_GAP / NeedsCapture** | 2026-12-28 |
| HKMC 2021+ ccNC DID/DTC tabloları | OBDb E-GMP PID'leri DB'de; ccNC'ye özel DID/DTC kamuya açık değil | Web/GitHub | **EXPLICIT_GAP / NeedsCapture** | 2026-12-28 |
| Lexus routines | DB `routines=0`; katalog Toyota-only araç listesi | Yerel/SQLite | **EXPLICIT_GAP**; Lexus DDB eşlemesi doğrulanmalı | 2026-12-28 |

---

## 7. Dürüst Sınırlar
- Tüm kayıtlar `vehicle_verified: false`. `gon7187` ve `ghidra_rh850` byte'ları Techstream/GTS+ **native modül kodu statik RE'sinden** gelir; protokol framing/komut yapısını kanıtlar, gerçek ECU davranışını (destek maskeleri, NRC, araç durumu) kanıtlamaz.
- `toyota-diagnostics` `plan_routine`/`plan_direct` satırları katalogda `plan_only`'dir; malzemeleştirilmiş statik frame'ler support gate/parametre maskesi olmadan doğrudan çalıştırılmamalıdır. Direct testler `2F <DID> 03` başlangıç önekidir; gerçek değer/control maskesi eklenmelidir.
- `canair` Ioniq AE profili upstream'de gerçek araç doğrulamalıdır; ancak OpenLaunch'e aktarımda `confidence`/`vehicle_verified:false` korunmalıdır. Ioniq 5 NE profili upstream'de "seed" (sadece odometre doğrulanmış) statüsündedir.
- `new_records_est ≈ 89 000` kaba bir üst-sınır tahminidir: ≈4 203 DID + ≈15 514 DTC kodu (DB token/ kod örtüşmesine göre) + katalog tabloları (10 789 araç, 6 408 ECU, 11 679 active-test öğesi, 36 634 data-list, 985 routine planı, 2 663 direct) + canair 263; gerçek net-new import sırasında tekrar-dedup ile değişir.
- `url_ledger.py sync` çalıştırılmadı (yazma yasak); implementasyon ajanı `manifest.json.new_urls` ve `manifest.json.dead_ends` kayıtlarını ledger'a işlemelidir.
- 2.9 GB'lık `ghidra_rh850` klonunun yalnız docs + yapısal veri alt kümesi stage'de tutuldu (firmware/decompilation çıkarıldı); `toyota-diagnostics` klonunun `catalog.sqlite` LFS dosyası gerçek içerikle değiştirildi.

---

## 8. Solution-First Sonraki Adım (Uygulanabilir)
1. **Hemen import edilebilir (implementation agent):**
   - `catalog.sqlite`'tan Toyota/Lexus DID/DTC/routine/active-test tablolarını `source="kaikozlov/toyota-diagnostics@6df0e24d"`, `license="unlicensed-public-github"`, `confidence="oem_ddb_catalog"`, `vehicle_verified:false` ile `tools/sync_data.py --strict` + `tools/test_unified_sqlite.py` sürecine ekle; `manifest.json` + `url_ledger.py sync --strict` (yetkili ajan) güncelle.
   - `extracted/hkmc_canair_ioniq_ae_and_egmp_profiles.json` içindeki **37 yeni DID + 226 yeni DTC + E-GMP CAN-FD bus/ECU tablosunu** `hyundai`/`kia` kapsamına `license="CC-BY-4.0"`, `source="philipkocanda/canair@60667d75"`, `vehicle_verified:false` ile ekle.
   - `extracted/toyota_gon7187_*` + `toyota_ghidra_hybrid_checkmode.json` kayıtlarını `routines`/`reference metadata` olarak `confidence="oem_sw_static_re"`, `vehicle_verified:false` ekle; `RealReadOnly` dışında otomatik çalıştırma yok.
2. **Bench/araç doğrulama (NeedsCapture):**
   - ABS hava alma: önce `22`/`21` read-only destek taraması (`22 01 01`, `22 20 02`, `21 08`, `21 BF`), sonra yalnız `--allow-write` + VIN/voltaj/RPM ön koşulları ve yedekle `30 21/22/2E` veya `31 01 11 69` adımlarını bench ABS (0x7B0/0x7B8) üzerinde doğrula; `0x30`/`0x31` sonrası normal oturum `10 01` ile geri dön.
   - Hibrit: `HV_P5` RID `0x1002` (`31 01 10 02` / `31 02 10 02` / `31 03 10 02 -> 71 03 10 02 01`) ve `31 01 11 07/17/18/24` için bench/araç logu; `7E3 30 81 06 0n` için 2.4 s periyot ve ~6.3 s timeout'u doğrula.
   - Dizel: 1KD/2KD/1AD/2AD/2GD araçta `3B` (`3B 18`/`3B 27`, `3B 10`, `3B 19`), `2E 20 14`/`2E 20 17`, `31 01 11 3E`/`11 4A`/`11 93` adımlarını gerçek ECU ile logla; `G-Scan 2026.11` iş destek adlarıyla eşleştir.
3. **HKMC modern boşluk (yasal kanal):** Hyundai/Kia **GDS/GDS-Mobile** lisanslı abonelik veya EU Reg. 2018/858 RMI PassThru portalı ile 1.6 CRDi (`D4FB/D4FC`) ve 1.0–1.4 T-GDi (`G4LD/G4LA`) DPF/oil reset/DCT clutch (`D7UF1/D7GF1`) / EPB rutinlerini `0x31`/`0x2E` olarak capture et; ccNC UDS DID/DTC tablosu için yetkili servis/araç logu al. Alternatif olarak kendi aracında `--mode real` read-only (10/22/19) + kontrollü `--allow-write` bench ile topla; lisanssız/kırılmış GDS kullanma.

---

## 9. `TRACK_STATS`

```json
TRACK_STATS {"track":"toyota_hkmc","files_downloaded":13,"new_records_est":89000,"verified_hex_or_dtc":2044,"dead_ends":12,"report":"docs/WP33_HUNT_TOYOTA_HKMC_ROUTINES.md","new_urls":["https://github.com/kaikozlov/ghidra_rh850","https://github.com/kaikozlov/ghidra_rh850/blob/main/docs/tooling/techstream.md","https://github.com/small-hack-huggingface/obd-intelligence","https://github.com/small-hack-huggingface/obd-intelligence/blob/main/data_consideration/toyota_pid_definitions.md","https://github.com/miskibin/obd2-dashboard","https://github.com/flowdriveai/opendbc","https://github.com/sunnypilot/opendbc","https://priuschat.com/threads/my-duinomite-mega-canview-v4-equivalent-project.112429/page-6","https://priuschat.com/posts/1589186","https://priuschat.com/threads/gen2-hv-battery-fan-active-test-30-81-06-0n-drops-to-0-for-10-s-despite-accepted-commands-%E2%80%93-anyon.261580","https://carcoding.app/en/ecu/brand/toyota","https://cargeek.org/vehicles/toyota/pids","https://gist.github.com/MaxwellDPS/57c2acff5f6a3d2440b75cbf795da6cf","https://philipkocanda.github.io/canair/concepts/safety","https://g-scan.jp/wp-content/uploads/system/toyota-sup.pdf","https://aftermarket.astemo.com/japan/ja/automotive/assets/docs/GUIDE_10000_TOYOTA_MAINTENANCEMODE_25-09-12.pdf","https://www.aftermarket.astemo.com/japan/ja/automotive/assets/docs/GUIDE_10000_TOYOTA_MAINTENANCEMODE_25-09-12.pdf","https://ryokai-life.com/maintenanance-mode-trc-off","https://kaise.com/car-info/hv3.html","https://github.com/philipkocanda/canair","https://github.com/kaikozlov","https://github.com/kaikozlov/toyota-diagnostics","https://github.com/kjwamlex/Hyundai_Kia_ccNC_Emulator","https://github.com/Hyundai-Kia-Connect/kia_uvo","https://github.com/royjr/opendbc","https://media.githubusercontent.com/media/kaikozlov/toyota-diagnostics/main/catalog/catalog.sqlite","https://github.com/kaikozlov/toyota-diagnostics/raw/main/catalog/catalog.sqlite","https://cargeek.org/can/hyundai-canfd","https://tuning.wales/wiki/a/hyundai-kia-and-genesis-can-bus-systems-and-can-ids","https://softechpro-solutions.com/can/hyundai-kia.html","https://canlogger.csselectronics.com/tools/vehicle-dbc","https://raw.githubusercontent.com/royjr/opendbc/master/opendbc/dbc/generator/hyundai/hyundai_canfd.dbc","https://github.com/OpenGK-org","https://github.com/OpenGK-org/OpenGK"]}
```
