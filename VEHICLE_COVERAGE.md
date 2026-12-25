# OpenLaunch-TR — Araç Kapsama Listesi ve İlerleme Takibi

**Tarih:** 2026-12-24 · **Kaynak:** `data/ddt4all/projects.json` + `data/ddt4all/ecu-json/` + `db.json` manifest + `oem-stats data/ddt4all` + `oem-renault data/ddt4all all data/renault` (WP4; cache `.oem-index.cache.json`)
**Plan:** `PLAN.md` §10–§11 (OEM içerik derinliği hedefi ve marka sıralı plan) · **Yürütme kuralı:** Tier A / Tier B marka kapısı — bir markanın Türkiye ana modellerinin (Tier A) deep search + entegrasyon + simülatör/replay doğrulaması + eksik raporu bitmeden o marka tamamlanmış sayılmaz; Tier B eksikleri için 2. tur arama sonrası kullanıcıya deep-search prompt'u verilir.

## Tamamlanma rubriği (100 puan)

| Aşama | Puan | Şu an |
| :--- | :---: | :--- |
| 1. Envanter + CAN/DoIP topolojisi (`projects.json`) | 20 | ✅ 179/179 gerçek araç |
| 2. Lokal ECU tanım dosyası eşleşmesi (`db.json` manifest + dosya adı kodu) | 25 | ✅ 165/179 (Renault Grubu 121/132, Dacia 14/17, Nissan 20/20, Daimler 6/6, Lada 4/4; kalan 14 yeni/EV proje) |
| 3. Marka statik paketi / alias (`renault`, `mercedes`) | 10 | ✅ 155/179 (`renault` 149 + `mercedes` 6) |
| 4. OEM katalog/arama entegrasyonu (`oem-search`, model kataloğu) | 15 | ✅ 179/179 — WP3: `oem-stats`/`oem-search`/`oem-vehicle`, `brands --oem-dir`, `identify --oem-dir`, `health --oem-dir` |
| 5. OEM DTC kaynağı (Automotive-9 / TR resolver) | 15 | ✅ 179/179 — `dtc_source` resolver (WP2): builtin TR 9.536 (tüm OBDex 9.533 + 3 yerel) + OBDex 9.533 + Automotive-9 31.268 (`--auto9`); Nissan OEM sözlüğü Automotive-9'da, diğer marka özel sözlükleri WP4'te |
| 6. Guided fonksiyon/aktüatör simülatör testi | 10 | ✅ 165/179 — bağlı ECU dosyalarından guided OEM rutin çıkarımı (`oem-vehicle`) + `ImportedTransport` simülatör koşu testi; **Renault/Dacia Tier A 23/23 model doğrulandı** (canlı `0x22` + rutin `0x31`) |
| 7. Gerçek araç/adaptör doğrulaması | 5 | ⬜ 0 (donanım/araç gerekli; donanımsız üst sınır %95) |

**Ağırlıklı ortalama (179 gerçek araç): %44.3 → %90.9** · Eşleşen araç: **165/179 (%92.2)** (manifest `db.json` + dosya adı token) · WP3 motoru: 185 proje anahtarı / 5.673 ECU dosyası + 5.673 manifest kaydı / 4.137.982 istek / 9.953.323 data / 93.892 rutin / 58.733 autoidents

## Marka özeti

| Marka grubu | Araç | ECU dosya eşleşmesi | Statik paket | Ortalama % | Not |
| :--- | ---: | ---: | :--- | ---: | :--- |
| Renault Grubu | 132 | 121/132 | renault | 92.1% | Tier A 17/17 model simülatörde doğrulandı (`oem-renault`); 11 yeni/EV proje eşleşmedi → Tier B `BLOCKED-USER-SEARCH` (`docs/gaps_renault.md`) |
| Dacia | 17 | 14/17 | renault | 88.8% | Tier A 6/6 model simülatörde doğrulandı; 3 yeni proje eşleşmedi (NOVA, X1320, X1327) → Tier B `BLOCKED-USER-SEARCH` |
| Nissan | 20 | 20/20 | — | 85.0% | `db.json` manifesti tüm 20 modeli bağladı; statik paket yok; WP4 Nissan marka paketi |
| Mercedes-Benz (Daimler) | 6 | 6/6 | mercedes | 95.0% | Smart/Citan/w176/w205 vb.; `mercedes` paketi; `db.json` manifesti tüm 6 modeli bağladı |
| Lada | 4 | 4/4 | — | 85.0% | Statik paket yok; `db.json` manifesti 4 modeli bağladı; WP4 Lada paketi |

**Eğitim/test projeleri (kapsam dışı, 5):** `XCOP_BEFORE_C1A` Contrôle Cop Contrôle COP Before C1A, `XCOP_C1AHS` Contrôle Cop Contrôle COP C1A HS, `XCOP_C1A` Contrôle Cop Contrôle COP C1A, `XPIV_C1AHS` Ddt_Training DDT-Training C1A HS, `XPIV_C1A` Ddt_Training DDT-Training C1A

## WP4 marka kapanış durumu (2026-12-24)

### Marka #1 — Renault / Dacia / Alpine / RSM / Mobilize (Tier A ✅)

| Alan | Sonuç |
| :--- | :--- |
| Tier A model ailesi | **23/23** model (Renault 17 + Dacia 6; 55 proje kodu): Clio II–V, Megane II–IV, Fluence, Symbol/Taliant, Captur I/II, Kadjar, Austral, Talisman, Kangoo II/III, Master II–IV, Trafic II–III, Zoe; Duster I–III, Sandero/Logan I–III, Lodgy, Dokker |
| ECU bağlantısı | 149 projenin **135'i bağlı** (Renault 121/132, Dacia 14/17; 149/149 kod Tier A/B kataloğunda tekil) |
| Simülatör doğrulaması | **23/23 ok=true** — `ImportedTransport` + `UdsClient` ile her modelde canlı `0x22` okuma (`0x62`, ≥1 item) ve `0x31` `Start` rutini (`0x71`) koşuldu (`oem-renault data/ddt4all all`, 1,6 s) |
| Harici kaynaklar (`data/renault/`, ~1,0 MB) | OBDb 6 repo (ZOE 215 cmd/367 sinyal/190 converted; Clio 746/1.238/655; Megane E-Tech 22/34/12; Kadjar 1/1/1; Symbol & Kwid 0); CanZE 4 araç (82 ECU / 1.065 alan / 3.456 DTC; `canze_dtc_lookup`); Caruspex 4 CSV + LICENSE (MIT/CC BY-SA notlu); upstream `cedricp/ddt4all` projects.json sha256 aynı |
| Kalan / eksik | 14 unmatched proje (NOVA, RM2B1, RM2H1, RM2L1, X1320, X1324, X1325, X1326, X1327, X8310, X8311, X89, XDF, XP10A) → **BLOCKED-USER-SEARCH**; Renault/Dacia ICE OEM DTC sözlüğü yok (CanZE sadece EV); gerçek araç doğrulaması **BLOCKED-HARDWARE** |
| Rapor | `docs/gaps_renault.md` (Tier A tablosu, Tier B, kaynak ledger, deep-search prompt) |

### Marka #2 — Volkswagen Grubu (VW, Audi, Skoda, Seat, Cupra, Porsche)

| Alan | Sonuç |
| :--- | :--- |
| Model kataloğu | **36 model ailesi** (28 Tier A + 8 Tier B; 6 marka): VW 9, Audi 9, Skoda 6, Seat 3, Cupra 3, Porsche 6 |
| Lokal veri (`data/vag/`, 3,23 MiB / 576 dosya) | **521 `.lbl`** (521 parse, 7.990 blok; VAGDroid 517 + `jazdw/vag-blocks` 1 CP1252 + gnits 3), **7 DBC** (618 mesaj / 7.274 sinyal; opendbc MIT), **6 Caruspex** CSV (MIT), VW DTC JSON'ları (kierandrewett 2.031 + Libre 191; lisanslar MIT/AGPL), 1 VW ODX taslağı, PyVCDS 5 küçük dosya |
| DTC | Automotive-9 `Volkswagen` **9.137 kod** (`vag_dtc_lookup`; `dtc_resolver` `vag` aile zinciri); ek VW DTC JSON'ları ileride normalize edilecek |
| Ortak motor düzeltmeleri | `dbc.rs` `BO_TX_BU_`/`SG_MUL_VAL_` atlama (7/7 DBC parse; yeni test); `lbl.rs` CP1252 lossy okuma (`03G 906 018 DT` çözülür; yeni test) |
| Kalan / eksik | VW/Audi/Seat/Skoda/Porsche **ECU JSON/ODX/PDX tanımı 0**; gerçek DID/routine/seed-key/adaptasyon verisi yok; bozuk VAGDroid `.lbl` satırları tolere edilir (521/521 parse); gerçek araç **BLOCKED-HARDWARE**; ECU/ODX/PDX deep search → **BLOCKED-USER-SEARCH** (`docs/gaps_vag.md` prompt) |

### Marka #14 — EV özel (Tata Nexon EV / Renault Zoe / Nissan Leaf)

| Alan | Sonuç |
| :--- | :--- |
| Model kataloğu | **11 model ailesi** (5 Tier A + 6 Tier B; Tata 4, Renault 3, Nissan 4): Tata Nexon EV, Nexon EV Max, Tiago EV, Punch EV; Renault Zoe Ph1, Zoe Ph2, Zoe E-Tech Electric; Nissan Leaf ZE0, Leaf ZE1, Leaf 40 kWh, Leaf 62 kWh (e+) |
| Lokal veri (`data/ev/`, 2,83 MiB / 90 dosya) | **6 DBC** → 181 mesaj / 1.147 sinyal (Leaf DBC + Nexon/EV topluluk; MIT/GPL-3.0/lisanssız topluluk), **3 OBDb dosyası** → 345 komut / 676 sinyal / **428 batarya-SOH sinyali** (Leaf 130/309/149; Zoe 215/367/279; Tata-Harrier boş; CC BY-SA 4.0), 14 Caruspex dosyası, **2 PID CSV** (29 satır: Leaf ZE0/AZE0 7 + Zoe Ph1 22), **8 DTC JSON** (Battery-Emulator 632 kayıt dahil; 8 dosya), Nexon EV 8 ECU / 1.181 DID (`0x3402` SOC, `0x3403` SOH; `data/ev/nexon/`) |
| Lokal `data/obdb/nissan-leaf.json` | 76.999 B; OBDb/Nissan-Leaf `b977d8e2…` `default.json` ile aynı SHA-256; 130 komut / 309 sinyal; `ObdbFile::battery_signals()` = 110, `oem_ev` keyword = 149; kopyalanmadı, raporlandı |
| DTC | Automotive-9 `Nissan` **3.409 kod** (`oem-ev data/ev dtc P0300 data/automotive9` → Nissan "Random/Multiple Cylinder Misfire Detected"; U1000 → SCP J1850); Tata/Renault eşlemesi yok (`ev_dtc_lookup` forward-compatible); `P0A0D` → 0 |
| Kalan / eksik | Nexon EV/Zoe/Leaf dışı **ECU JSON/ODX/PDX tanımı 0**; Nexon DTC sözlüğü yok; battery/SOH PID CSV'leri ayrı importer'a bağlanmadı; gerçek DID/routine/actuator/seed-key verisi yok; gerçek araç **BLOCKED-HARDWARE**; ECU/ODX/PDX + DTC deep search → **BLOCKED-USER-SEARCH** (`docs/gaps_ev.md`) |

### Marka #15b — Rising brands (BYD / MG / Chery / Geely / GWM / Hongqi / Rivian)

| Alan | Sonuç |
| :--- | :--- |
| Model kataloğu | **46 model ailesi** (26 Tier A + 20 Tier B): BYD 8 (Atto 3, Seal, Dolphin, Han, Tang, Seagull/Mini, Seal U, Song Plus), MG 7 (MG4, ZS/ZS EV, HS, Marvel R, MG5, Cyberster, EHS), Chery 8 (Tiggo 7 Pro, Tiggo 8 Pro, Omoda 5, Tiggo 4, Tiggo 2/3x, Arrizo 8, Jaecoo 7, Omoda 9), Geely 7 (Coolray, Emgrand, Okavango, Tugella, Monjaro, Geometry C, Galaxy/Starray), GWM 7 (Haval Jolion, Haval H6, Tank 300, Tank 500, Ora 03, Ora 07, Haval H9), Hongqi 5 (HS5, H9, E-HS9, H5, HS3), Rivian 4 (R1T, R1S, EDV, R2/R3) |
| Lokal veri (`data/rising/`, 2,77 MiB / 198 dosya) | **7 DBC** → 163 mesaj / 1.064 sinyal (opendbc MIT + shemps radar DBC; 7/7 parse), **34 OBDb repo** → 1.674 komut / 2.596 sinyal (CC BY-SA 4.0; 19 dolu, 15 boş), 18 Caruspex dosyası (MIT/CC BY-SA), **2 DTC JSON** (Battery-Emulator BYD 934 + MG 150 kayıt; GPL-3.0), MG EV PID CSV'leri (Apache-2.0), GWM/Geely/Jaecoo topluluk notları (MIT) |
| DTC | Automotive-9'da **bu 7 marka için sözlük yok**; `rising_dtc_lookup` marka eşlemeleri eklendiğinde otomatik çalışır; Battery-Emulator JSON'ları (`[{dtc,l_dsc}]`) ayrı adaptör ister |
| Kalan / eksik | **ECU JSON/ODX/PDX tanımı 0**; 15 boş OBDb repo; gerçek DID/routine/actuator/seed-key verisi yok; gerçek araç **BLOCKED-HARDWARE**; ECU/ODX/PDX + DTC deep search → **BLOCKED-USER-SEARCH** (`docs/gaps_rising.md`) |

### Marka #15a — Global established brands (Subaru / Suzuki / Volvo / Polestar / Land Rover / Jaguar / Tesla)

| Alan | Sonuç |
| :--- | :--- |
| Model kataloğu | **49 model ailesi** (37 Tier A + 12 Tier B): Subaru 10 (Forester, XV/Crosstrek, Impreza, Outback, Legacy, WRX, BRZ, Ascent, Solterra, Levorg), Suzuki 10 (Swift, Vitara, S-Cross, Jimny, Vitara Brezza, Baleno, Ignis, SX4, Celerio, Across/Swace), Volvo 8 (XC40/XC60/XC90/S60/V40/S90-V90/EX30/EX90), Polestar 3 (2/3/4), Land Rover 8 (Range Rover, RR Sport, Evoque, Velar, Discovery, Discovery Sport, Defender, Freelander), Jaguar 5 (F-Pace, XE, XF, I-Pace, E-Pace), Tesla 5 (Model 3/Y/S/X, Cybertruck) |
| Lokal veri (`data/global/`, 9,53 MiB / 372 dosya) | **25 DBC** → 1.672 mesaj / 37.603 sinyal (opendbc, model3dbc, ssm-logger, tesLAX DBCs; MIT/CC BY-SA; 25/25 parse), **72 OBDb repo** → 7.192 komut / 10.540 sinyal (CC BY-SA 4.0; 49 dolu, 23 boş), 29 Caruspex dosyası (MIT), **10 DTC JSON** (kierandrewett/parhipov/Battery-Emulator/vehicle-db/DtcLookup; MIT/GPL-3.0/GPL-2.0), ev-obd-pids (Apache-2.0) |
| DTC | Automotive-9'da **bu 7 marka için sözlük yok**; `global_dtc_lookup` marka eşlemeleri eklendiğinde otomatik çalışır; DTC JSON adayları sözlüklere bağlanmadı |
| Kalan / eksik | **ECU JSON/ODX/PDX tanımı 0**; Tesla OBDb repoları boş (23 boş repo); gerçek DID/routine/actuator/seed-key verisi yok; gerçek araç **BLOCKED-HARDWARE**; ECU/ODX/PDX + DTC deep search → **BLOCKED-USER-SEARCH** (`docs/gaps_global.md`); #15b rising (BYD/MG/Chery/Geely/GWM/Hongqi/Rivian) ayrı modül |

### Marka #13 — Lada / VAZ

| Alan | Sonuç |
| :--- | :--- |
| Model kataloğu | **19 model ailesi** (10 Tier A + 9 Tier B): Vesta, Granta, Largus, Niva/Legend, XRAY, Kalina, Priora, 4x4 Urban, Largus Cross, Samara (10 Tier A); Tier B: e-Largus, e-Niva, Aura/Azimut, Iskra, XJN, XJO, BM Lada XGA, Granta FL, Niva Travel |
| ddt4all projeleri (`data/ddt4all/`) | **5/5 proje bağlı** (RF90 Largus 2, XGA Dacia BM Lada 115, XGF Vesta 13, XJN 79, XJO 90; toplam 299 atama / 208 tekil ECU dosyası); **4/5 bağlı model simülatörde doğrulandı** (Vesta XGF live `0x8005` routine `0x0000`; BM Lada XGA live `0x7001` routine `0x8001`; XJN live `0xF180` routine `0x0000`; XJO live `0x20CB` routine `0x021E`); Largus RF90 yalnız 2 CAN ağ dosyası → doğrulanamadı |
| Harici veri (`data/lada/`, 0,23 MiB / 8 dosya) | **2 DTC JSON** (parhipov lada.json 20 KB; CarLab VAZ türevi `vaz-dtc.json` 500 tekil kod / 545 birincil / 971 toplam kayıt; MIT), CarLab `vaz-powertrain.ts`/`vaz-body-chassis.ts` referansları + SOURCES.md (toplam `other_files=6`); 0 DBC / 0 OBDb / 0 Caruspex |
| DTC | Automotive-9'da **Lada/VAZ sözlüğü yok**; `lada_dtc_lookup` marka eşlemesi eklendiğinde otomatik çalışır; CarLab/parhipov DTC adayları sözlüklere bağlanmadı |
| Kalan / eksik | Lada/VAZ **ECU JSON/ODX/PDX tanımı 0** (ddt4all 5 proje dışında); DTC sözlüğü yok; Largus RF90 için ECU JSON fixture yok; gerçek DID/routine/actuator/seed-key verisi yok; gerçek araç **BLOCKED-HARDWARE**; ECU/ODX/PDX + DTC deep search → **BLOCKED-USER-SEARCH** (`docs/gaps_lada.md`) |

### Marka #12 — Mitsubishi

| Alan | Sonuç |
| :--- | :--- |
| Model kataloğu | **18 model ailesi** (11 Tier A + 7 Tier B): L200/Triton, ASX, Outlander, Eclipse Cross, Space Star/Mirage, Attrage, Pajero/Montero, Pajero Sport, Lancer, Grandis, Colt (11 Tier A); Outlander PHEV, Xpander, Xforce, Destinator, eK X EV/eK Wagon, Minicab MiEV, i-MiEV (7 Tier B) |
| Lokal veri (`data/mitsubishi/`, 1,78 MiB / 175 dosya) | **5 DBC** → 120 mesaj / 454 sinyal (opendbc/Caruspex topluluk i-MiEV + Colt/Evo X DBC'leri; CC0/MIT/GPL-3.0/lisanssız topluluk), **15 OBDb repo** → 898 komut / 2.420 sinyal (CC BY-SA 4.0; 4 boş), 5 Caruspex dosyası (MIT), **2 DTC JSON** (kierandrewett/parhipov; MIT), i-MiEV/PHEV topluluk referansları (GPL-3.0/MIT/CC0/Non-Commercial) |
| DTC | Automotive-9 `Mitsubishi` **3.998 kod** (`oem-mitsubishi data/mitsubishi dtc B1000 data/automotive9` → Mitsubishi "Inside temp.sensor performance"; P1100 → MAF/induction açıklaması); DTC JSON adayları sözlüklere bağlanmadı |
| Kalan / eksik | Mitsubishi **ECU JSON/ODX/PDX tanımı 0**; MUT-III/closed veriler kullanılmadı; büyük CAN log CSV'leri indirilmedi; gerçek DID/routine/actuator/seed-key verisi yok; gerçek araç **BLOCKED-HARDWARE**; ECU/ODX/PDX deep search → **BLOCKED-USER-SEARCH** (`docs/gaps_mitsubishi.md`) |

### Marka #11 — Honda / Acura

| Alan | Sonuç |
| :--- | :--- |
| Model kataloğu | **26 model ailesi** (12 Tier A + 14 Tier B; Honda 20 [8 A + 12 B], Acura 6 [4 A + 2 B]): Honda Civic FD/FB/FC/FE, City, Jazz/Fit, HR-V, CR-V, Accord, Insight, ZR-V; Acura Integra, TLX, MDX, RDX; Tier B: Civic Type R, e, e:Ny1/e:NP1, Prologue, CR-Z, S660, BR-V, Brio/Amaze, Pilot, Odyssey, Ridgeline, Clarity, Acura ZDX/NSX |
| Lokal veri (`data/honda/`, 3,16 MiB / 217 dosya) | **32 DBC** → 119 mesaj / 684 sinyal (opendbc, MIT; 32/32 parse, 24 dolu, 8 IMPORT-only), **40 OBDb repo** → 2.679 komut / 5.822 sinyal (Acura 11 + Honda 29; CC BY-SA 4.0; 6 boş), 8 Caruspex dosyası (MIT), **4 DTC JSON** (374 ham kayıt) + TXT/TSV (315 satır), ev-obd-pids e:Ny1 JSON (Apache-2.0) |
| DTC | Automotive-9 `Honda` **365 normalize kod** (367 ham → 2 bozuk anahtar atlanır; `oem-honda data/honda dtc P1253 data/automotive9` → Honda "VTEC System Circuit Fault"; P0300 → "Random Misfire"); Acura için ayrı sözlük yok, `acura → Honda` eşlemesi + dedupe; DTC JSON/TSV'ler sözlüklere bağlanmadı |
| Kalan / eksik | Honda/Acura **ECU JSON/ODX/PDX tanımı 0**; HDS türevi/closed veriler kullanılmadı; gerçek DID/routine/actuator/seed-key verisi yok; gerçek araç **BLOCKED-HARDWARE**; ECU/ODX/PDX deep search → **BLOCKED-USER-SEARCH** (`docs/gaps_honda.md`) |

### Marka #10 — Nissan / Infiniti / Datsun

| Alan | Sonuç |
| :--- | :--- |
| Model kataloğu | **47 model ailesi** (15 Tier A + 32 Tier B; Nissan 37 [15 A + 22 B], Infiniti 7 B, Datsun 3 B): Qashqai J10/J11/J12, Juke F15/F16, X-Trail T31/T32/T33, Micra K12–K14, Note, Leaf ZE0/ZE1, Navara D40/D23, Almera, Primera + grounded ddt4all project entries; Infiniti Q30/Q50/QX30/QX50/QX60 vb., Datsun on-DO/go |
| ddt4all projeleri (`data/ddt4all/`) | **22 kod → 20 bağlı model** (20 Nissan grubu + U60/X1322; 1.208 tekil ECU dosyası / 1.986 atama, 20/20 proje bağlı); **18/20 bağlı model simülatörde doğrulandı** (`ImportedTransport`, canlı `0x22` + rutin `0x31`; sim-safe istek filtresi); başarısız: `nissan-primera` (8 dosya 3-byte `0x31` → NRC 0x13) ve `nissan-ddt4all-pz1c` (`0x31` rutini yok); `oem-nissan data/ddt4all X13A` → Juke F15/F16, 166 dosya, live `0x6133`, routine `0x0220` |
| Harici veri (`data/nissan/`, 3,22 MiB / 200 dosya) | **4 DBC** → 45 mesaj / 210 sinyal (opendbc/Caruspex; MIT), **45 OBDb repo** → 4.896 komut / 7.571 sinyal (CC BY-SA 4.0; 4 boş), 5 Caruspex dosyası (MIT), **7 DTC JSON** (kierandrewett/parhipov/Libre/Battery-Emulator; MIT/AGPL/GPL), Shindan topluluk notları (MIT) |
| DTC | Automotive-9 `Nissan` **3.409 kod** (`oem-nissan data/ddt4all dtc B1200 data/automotive9` → Nissan "Climate Control Pushbutton Circuit Failure"); `nissan_dtc_lookup` nissan/infiniti/datsun → Nissan sözlüğü, dedupe; DTC JSON adayları sözlüklere bağlanmadı |
| Kalan / eksik | Nissan/Infiniti/Datsun **ECU JSON/ODX/PDX tanımı 0** (ddt4all dışındaki 27 model + 2 doğrulanamayan model); Primera/PZ1C için routinesiz fixture eksik; gerçek DID/routine/actuator/seed-key verisi yok; gerçek araç **BLOCKED-HARDWARE**; ECU/ODX/PDX deep search → **BLOCKED-USER-SEARCH** (`docs/gaps_nissan.md`) |

### Marka #9 — BMW / MINI / Rolls-Royce

| Alan | Sonuç |
| :--- | :--- |
| Model kataloğu | **28 model ailesi** (15 Tier A + 13 Tier B; BMW 19 [13 A + 6 B], MINI 5 [2 A + 3 B], Rolls-Royce 4 [4 B]): BMW 1/2/3/5/7 Series, X1/X3/X5/X6, Z4, i3/i4/i5/i7/i8/iX/iX1/iX3, XM; MINI Hatch/Countryman/Clubman/Aceman/Cooper SE; Rolls-Royce Ghost/Phantom/Cullinan/Spectre |
| Lokal veri (`data/bmw/`, 10,89 MiB / 274 dosya) | **1 DBC** → 326 mesaj / 165 sinyal (opendbc `bmw_e9x_e8x`, MIT), **58 OBDb repo** → 18.144 komut / 24.626 sinyal (49 BMW + 8 MINI + 1 Rolls-Royce; CC BY-SA 4.0; 15 boş repo), 8 Caruspex dosyası (MIT), **8 DTC JSON** (989 ham kayıt) + 2 TXT/TSV (500 satır); ediabaslib seçmeli referans dosyaları (11 dosya, GPL-3.0), idrive7_dpf_app (MIT) |
| DTC | Automotive-9 `BMW` **4.781 kod** (`oem-bmw data/bmw dtc P0301 data/automotive9` → BMW "Cylinder 1 Misfire Detected"); `bmw_dtc_lookup` bmw/mini/rolls-royce → BMW sözlüğü; DTC JSON/TXT adayları sözlüklere bağlanmadı |
| Kalan / eksik | BMW/MINI/Rolls-Royce **ECU JSON/ODX/PDX tanımı 0**; ediabaslib/BimmerDis `.prg`/`.b1v` binaryleri kullanılmadı; gerçek DID/routine/actuator/seed-key verisi yok; gerçek araç **BLOCKED-HARDWARE**; ECU/ODX/PDX deep search → **BLOCKED-USER-SEARCH** (`docs/gaps_bmw.md`) |

### Marka #8 — Mercedes-Benz / Smart / Maybach

| Alan | Sonuç |
| :--- | :--- |
| Model kataloğu | **22 model ailesi** (11 Tier A + 11 Tier B; mercedes-benz 19, smart 1, maybach 2): A-Class W176/W177, B-Class W246/W247, C-Class W204/W205/W206, E-Class W212/W213, CLA C117/C118, GLA X156/H247, GLB X247, GLC X253/X254, Vito/Sprinter, Citan/Citan II, Smart 453/ForFour; Tier B: EQA/EQB/EQC/EQE/EQS/EQV, G-Class, V-Class, Daimler X60B/Andrew, Maybach S-Class/GLS |
| ddt4all projeleri (`data/ddt4all/`) | **6/6 proje bağlı** (EDISON 28, VS10 19, VS11 529, W176 16, W205 4, X60B 141; toplam **737 atama / 724 tekil ECU dosyası**); **5/5 bağlı model simülatörde doğrulandı** (canlı `0x22` + rutin `0x31`, `ImportedTransport`): A-Class W176, C-Class W205, Citan/Citan II VS10+VS11, Smart 453 EDISON, X60B/Andrew; ddt4all fixture'ı olmayan 7 Tier A model (B-Class, E-Class, CLA, GLA, GLB, GLC, Vito/Sprinter) gap |
| Harici veri (`data/mercedes/`, 1,64 MiB / 221 dosya) | **1 DBC** → 16 mesaj / 97 sinyal (opendbc, MIT), **48 OBDb repo** → 699 komut / 1.461 sinyal (CC BY-SA 4.0), 3 Caruspex dosyası (MIT; 2 CSV + LICENSE), **4 DTC JSON** (kierandrewett/parhipov; MIT), açık topluluk notları (openStar, MBLink, W246 B180 CDI 92 DID, Sprinter) |
| DTC | Automotive-9'da **Mercedes/Smart/Maybach sözlüğü yok**; `mercedes_dtc_lookup` marka eşlemesi eklendiğinde otomatik çalışır; DTC JSON adayları parser'a bağlanmadı |
| Kalan / eksik | Mercedes/Smart/Maybach **ECU JSON/ODX/PDX tanımı 0** (eksik 7 Tier A aile + W177/W206/W212/W213/GLA/GLB/GLC/Vito/Sprinter/Smart/Maybach); DTC sözlüğü yok; gerçek DID/routine/actuator/seed-key verisi yok; gerçek araç **BLOCKED-HARDWARE**; ECU/ODX/PDX + DTC deep search → **BLOCKED-USER-SEARCH** (`docs/gaps_mercedes.md`) |

### Marka #7 — Toyota / Lexus / Daihatsu

| Alan | Sonuç |
| :--- | :--- |
| Model kataloğu | **28 model ailesi** (14 Tier A + 14 Tier B; Toyota 16, Lexus 9, Daihatsu 3): Toyota Yaris, Corolla E150–E210, C-HR, RAV4, Auris, Camry, Hilux/Proace, Land Cruiser/Prado; Lexus UX/NX/RX/ES/IS/LS; Tier B: bZ4X, bZ3, Prius PHEV, Yaris Cross, Corolla Cross, Crown, Mirai, GR Yaris, Lexus RZ/LBX/LX600, Daihatsu Hijet/Terios/Move |
| Lokal veri (`data/toyota/`, 13,95 MiB / 454 dosya) | **13 DBC** → 368 mesaj / 2.447 sinyal (opendbc, MIT), **92 OBDb repo** → 17.289 komut / 43.356 sinyal (CC BY-SA 4.0; 92/92 parse, 76 dolu, 16 boş), 10 Caruspex CSV (MIT), **5 DTC JSON** (kierandrewett/parhipov/Libre/opendiag/vehicle-db/DtcLookup; MIT/AGPL/Apache/GPL), Prius/RAV4/Corolla PID CSV'leri ve DTC TSV/TXT'leri (toplam `other_files=334`) |
| DTC | Automotive-9'da **Toyota/Lexus/Daihatsu sözlüğü yok**; `toyota_dtc_lookup` marka eşlemesi eklendiğinde otomatik çalışır; DTC JSON/TSV adayları parser'a bağlanmadı |
| Kalan / eksik | Toyota/Lexus/Daihatsu **ECU JSON/ODX/PDX tanımı 0**; DTC sözlüğü yok; PID CSV'leri importers'a bağlanmadı; gerçek DID/routine/actuator/seed-key verisi yok; gerçek araç **BLOCKED-HARDWARE**; ECU/ODX/PDX + DTC deep search → **BLOCKED-USER-SEARCH** (`docs/gaps_toyota.md`) |

### Marka #6 — Hyundai / Kia / Genesis

| Alan | Sonuç |
| :--- | :--- |
| Model kataloğu | **37 model ailesi** (22 Tier A + 15 Tier B; Hyundai 16, Kia 13, Genesis 8): Hyundai i10/i20/i30, Accent/Elantra, Bayon/Kona/Tucson/Santa Fe/IONIQ 5/IONIQ 6; Kia Rio/Ceed/Stonic/Sportage/Niro/EV6/EV9; Genesis G70/G80/GV70/GV80/GV90/GV60 |
| Lokal veri (`data/hyundai/`, 10,37 MiB / 415 dosya) | **15 DBC** → 856 mesaj / 6.427 sinyal (opendbc, kona-ev-dbc, egmpdbc, ioniq5-can; MIT/lisanssız topluluk), **72 OBDb repo** → 5.392 komut / 33.420 sinyal (CC BY-SA 4.0), 15 Caruspex CSV (MIT), **6 DTC JSON** (kierandrewett/parhipov/Libre/Battery-Emulator; MIT/AGPL/GPL), **60+ PID CSV** (JejuSoul HKMC-EV, Elantra CN7, IONIQ 5, Kia e-Niro/EV; çeşitli lisanslar) |
| DTC | Automotive-9'da **Hyundai/Kia/Genesis sözlüğü yok**; `hyundai_dtc_lookup` marka eşlemesi eklendiğinde otomatik çalışır; DTC JSON adayları (6 dosya) parser'a bağlanmadı; mevcut seedkey Hyundai/Kia algoritmaları çekirdekte incelendi (gaps raporunda) |
| Kalan / eksik | Hyundai/Kia/Genesis **ECU JSON/ODX/PDX tanımı 0**; DTC sözlüğü yok; PID CSV'leri importers'a bağlanmadı; gerçek DID/routine/actuator/seed-key verisi yok; gerçek araç **BLOCKED-HARDWARE**; ECU/ODX/PDX + DTC deep search → **BLOCKED-USER-SEARCH** (`docs/gaps_hyundai.md`) |

### Marka #5 — GM / Opel (Opel, Vauxhall, Chevrolet, Cadillac, GMC, Buick)

| Alan | Sonuç |
| :--- | :--- |
| Model kataloğu | **30 model ailesi** (11 Tier A + 19 Tier B): Opel Corsa D/E/F, Astra H/J/K/L, Insignia A/B, Mokka/Crossland/Grandland, Zafira, Vivaro/Combo; Chevrolet Aveo/Cruze/Captiva + Camaro/Corvette/Bolt EV/Equinox EV/Blazer EV/Silverado EV; Cadillac CT5/Lyriq; GMC Hummer EV/Sierra EV; Buick Enclave/Encore |
| Lokal veri (`data/gm/`, 6,09 MiB / 289 dosya) | **12 DBC** → 855 mesaj / 6.894 sinyal (GM Global A/Cadillac/Opel; MIT), **65 OBDb repo** → 11.209 komut / 12.919 sinyal (CC BY-SA 4.0), 8 Caruspex CSV (MIT), **6 DTC JSON** (6.488 kayıt; kierandrewett/parhipov/Battery-Emulator; MIT/GPL-3.0) |
| DTC | Automotive-9 `GM` **5.323 kod** (opel/vauxhall/chevrolet/cadillac/gmc/buick eşlemesi); `oem-gm data/gm dtc P1172 data/automotive9` → GM; mevcut `dtc_resolver` aile zinciri `opel → gm → chevrolet → oldsmobile → saturn` |
| Kalan / eksik | GM **ECU JSON/ODX/PDX tanımı 0**; DTC JSON'ları (kierandrewett/parhipov/Battery-Emulator) parser'a bağlanmadı; gerçek DID/routine/seed-key/kalibrasyon verisi yok; gerçek araç **BLOCKED-HARDWARE**; ECU/ODX/PDX deep search → **BLOCKED-USER-SEARCH** (`docs/gaps_gm.md`) |

### Marka #3 — Fiat / Stellantis (Fiat, Alfa Romeo, Lancia, Jeep, Chrysler, Dodge, RAM, Maserati, Peugeot, Citroën, DS, Opel, Vauxhall)

| Alan | Sonuç |
| :--- | :--- |
| Model kataloğu | **50 model ailesi** (30 Tier A + 20 Tier B; 13 marka): Fiat Egea/Tipo, Linea, Punto, Doblò, Fiorino, 500/Panda; Alfa Giulietta/Giulia/Stelvio/Tonale; Peugeot 206–208/301/308/2008/3008/5008/Partner/Rifter; Citroën C3/C4/C5/C-Elysée/Berlingo; Jeep Renegade/Compass; Opel Corsa/Astra/Insignia/Mokka; Tier B EV/niş (600e, Junior, e-208, ë-C3, Avenger, Corsa-e, Ypsilon, Grecale…) |
| Lokal veri (`data/stellantis/`, 14,40 MiB / 555 dosya) | **9 DBC** → 273 mesaj / 1.200 sinyal (opendbc MIT), **111 OBDb repo** → 16.774 komut / 28.581 sinyal (CC BY-SA 4.0), 12 Caruspex CSV (MIT), **37 DTC JSON** (kierandrewett 8 + PyPSADiag 29; MIT/GPL-2.0), **54 psa-ecu JSON → 53 PyPSADiag ECU parse** (1.073 zone, 3.687 alan, 81 geçerli anahtar; protokoller uds 43/kwp_hab 9/kwp_is 1; `oem-stellantis ... psa-ecu`; DTCFailureType destek tablosu parse dışı), Pacifica 48 modül + Esco e-CMP 11 ECU (parser'a henüz bağlanmadı) |
| DTC | Automotive-9 `Fiat` 246 / `AlfaRomeo` 29 / `Chrysler` 665 / `GM` (Opel/Vauxhall) 5.323 kod; `oem-stellantis data/stellantis dtc P1172 data/automotive9` → 4 üretici; Peugeot/Citroën/DS/Lancia/Maserati sözlüğü yok (PyPSADiag 10.052 PSA kodu aday) |
| Kalan / eksik | Stellantis **ddt4all ECU JSON/ODX/PDX tanımı 0** (SFD/SGW dahil); PyPSADiag PSA ECU JSON metadata parser'ı bağlandı (CAN/guided sim değil); Pacifica/Esco JSON'ları modüle bağlanmadı; gerçek DID/routine/seed-key/adaptasyon doğrulaması yok (PSA 139-entry seed-key tablosu çekirdekte); gerçek araç **BLOCKED-HARDWARE**; ECU/ODX/PDX + SFD deep search → **BLOCKED-USER-SEARCH** (`docs/gaps_stellantis.md`) |

### Marka #4 — Ford / Mazda

| Alan | Sonuç |
| :--- | :--- |
| Model kataloğu | **22 model ailesi** (12 Tier A + 10 Tier B; Ford 13, Mazda 9): Ford Fiesta, Focus Mk2–Mk4, Mondeo, Kuga, Puma, Courier/Connect/Transit/Tourneo/Ranger; Mazda 3/6/CX-5/CX-30; Tier B EV (Mustang Mach-E, Explorer EV, F-150 Lightning, CX-60/80/90, MX-30) |
| Lokal veri (`data/ford/`, 4,03 MiB / 124 dosya) | **11 DBC** → 993 mesaj / 7.954 sinyal (opendbc MIT), **22 OBDb repo** → 5.016 komut / 5.477 sinyal (CC BY-SA 4.0), 9 Caruspex CSV (MIT), 7 DTC JSON (MIT/GPL/AGPL kaynakları), `obd2-core` Ford PowerStroke YAML (NOASSERTION→Apache/MIT) |
| DTC | Automotive-9 `Ford` **3.315 kod** (`ford_dtc_lookup`; `oem-ford data/ford dtc P0301 data/automotive9` → `Cylinder #1 Misfire Detected`); Mazda sözlüğü yok |
| Kalan / eksik | Ford/Mazda **ECU JSON/ODX/PDX tanımı 0**; gerçek DID/routine/seed-key/As-Built verisi yok; FORScan kapalı kaynak (kullanılmadı); gerçek araç **BLOCKED-HARDWARE**; ECU/ODX/PDX + Mazda DTC deep search → **BLOCKED-USER-SEARCH** (`docs/gaps_ford.md` prompt) |

## Tüm marka grupları — hedef kapsam (ddt4all dışı markalar dahil)

> **Türkiye öncelik sırası:** Renault/Dacia → Volkswagen Grubu → Fiat/Stellantis → Ford → Opel/GM → Hyundai/Kia → Toyota → Mercedes → BMW → Nissan → Honda → diğerleri.
> Baseline `0 model` = ddt4all `projects.json`'da o marka için proje yok; hedefler önce deep search + kaynak importer ile `data/` kataloğuna eklenecek.

| Marka / grup | Şu anki model | Hedef model aileleri | Kaynak adayları (deep search + import) |
| :--- | :--- | :--- | :--- |
| **Volkswagen Grubu:** VW, Audi, Seat, Cupra, Skoda, Porsche, Bentley, Lamborghini | **36 model kataloğu** (28 Tier A; 6 marka; 521 `.lbl`/7 DBC/9.137 VW DTC; ECU JSON/ODX 0) | VW Polo (2001–2025), Golf IV–VIII (1997–2025), Passat B5–B9 (1996–2025), Jetta (2005–2018), Tiguan (2007–2025), T-Roc/Taigo (2017–2025), Caddy/Transporter T5–T7 (2003–2025), ID.3–ID.5 (2020–2025); Audi A3/A4/A6/Q2–Q7 (2000–2025); Skoda Fabia/Octavia/Superb/Kodiaq/Kamiq (2000–2025); Seat/Cupra Ibiza/Leon/Ateca/Formentor (2002–2025); Porsche (2005–2025) | `jazdw/vag-blocks` (gerçek `.lbl`), `ugtuner05-sys/OPEN-Vag`, `baconwaifu/PyVCDS`, `SenseiIssei/Caruspex`, `commaai/opendbc` (`volkswagen`), ODX/PDX + odxtools, public VCDS `.lbl/.clb`, VAG seedkey/özellikle SA2 |
| **Fiat / Stellantis:** Fiat, Alfa Romeo, Lancia, Jeep, Chrysler, Dodge, RAM, Maserati, Peugeot, Citroën, DS, Opel, Vauxhall | **50 model kataloğu** (30 Tier A + 20 Tier B; 13 marka; 9 DBC/111 OBDb repo/37 DTC JSON; ECU JSON/ODX 0) | Fiat Egea/Tipo (2015–2025), Linea (2007–2018), Punto (2005–2018), Doblo (2000–2025), Fiorino (2007–2025), 500/Panda (2007–2025); Alfa Giulietta/Giulia/Tonale (2010–2025); Peugeot 206–208/301/308/2008/3008/5008/Rifter (1998–2025); Citroën C3/C4/C5/C-Elysée/Berlingo (2002–2025); Jeep Renegade/Compass (2014–2025) | Automotive-9 (`Fiat`, `AlfaRomeo`, `Chrysler`), opendbc (`chrysler`, `psa`), `ludwig-v/psa-seedkey-algorithm` (port edildi), alternatif PSA/DiagBox repoları, OBDex |
| **Ford / Mazda** | **22 model kataloğu** (12 Tier A; 11 DBC/993 mesaj/7.954 sinyal, 22 OBDb repo/5.016 komut, 3.315 Ford DTC; ECU JSON/ODX 0) | Ford Fiesta (2002–2023), Focus Mk2–Mk4 (2004–2025), Mondeo (2007–2022), Kuga (2008–2025), Puma (2019–2025), Courier/Connect/Transit/Tourneo/Ranger (2006–2025); Mazda 3/6/CX-5/CX-30 (2004–2025) | Automotive-9 (`Ford`), opendbc (`ford`, `mazda`), `HaulLogic/obd2-core`, public FORScan/As-Built verileri |
| **GM:** Opel/Vauxhall, Chevrolet, Cadillac, GMC, Buick | **30 model kataloğu** (11 Tier A; 12 DBC/65 OBDb/6 DTC JSON; ECU JSON/ODX 0) | Opel Corsa D/E/F (2006–2025), Astra H/J/K/L (2004–2025), Insignia A/B (2008–2022), Mokka/Crossland/Grandland (2012–2025); Chevrolet Cruze/Aveo/Captiva (2006–2015) | Automotive-9 (`GM`), opendbc (`gm`, `cadillac`) |
| **BMW / MINI / Rolls-Royce** | **28 model kataloğu** (15 Tier A + 13 Tier B; 1 DBC/58 OBDb/8 DTC JSON; Automotive-9 BMW 4.781 DTC; ECU JSON/ODX 0) | BMW 1 Serisi E87/F20/F40 (2004–2025), 3 Serisi E90/F30/G20 (2005–2025), 5 Serisi E60/F10/G30 (2003–2025), 7 Serisi E65/F01/G11 (2002–2025), X1/X3/X5/X6 (2000–2025), i3/i4/iX (2013–2025); MINI Hatch/Countryman (2007–2025); Rolls-Royce Ghost/Phantom/Cullinan/Spectre | Automotive-9 (`BMW`), `uholeschak/ediabaslib` (GPL-3.0), Caruspex, opendbc (`bmw_e9x_e8x.dbc`), OBDb 58 repo, DTC JSON'ları, ODX/odxtools |
| **Mercedes-Benz / Smart / Maybach** | **22 model kataloğu** (11 Tier A + 11 Tier B; 6/6 ddt4all proje bağlı, 5/5 bağlı model sim doğrulandı; 1 DBC/48 OBDb/4 DTC JSON; ECU JSON/ODX 0) | A-Class W176/W177 (2012–2025), B-Class W246/W247 (2011–2025), C-Class W204/W205/W206 (2007–2025), E-Class W212/W213 (2009–2025), CLA/GLA/GLB/GLC (2013–2025), Vito/Sprinter/Citan (2010–2025), Smart 453 (2014–2024) | ddt4all 6 proje, `rnd-ash/openStar`, MBLink, Caruspex, OBDb 48 repo, W246/Sprinter notları, ediabaslib, ODX/odxtools, OBDex |
| **Hyundai / Kia / Genesis** | **37 model kataloğu** (22 Tier A; 15 DBC/72 OBDb/6 DTC JSON + PID CSV; ECU JSON/ODX 0) | Hyundai i10/i20/i30 (2007–2025), Accent/Elantra (2006–2025), Bayon/Kona/Tucson/Santa Fe/IONIQ 5-6 (2015–2025); Kia Rio/Ceed/Stonic/Sportage/Niro/EV6 (2011–2025) | opendbc (`hyundai`), Caruspex, OBDb 72 repo, JejuSoul/OBD-PIDs-for-HKMC-EVs, DTC JSON'ları |
| **Toyota / Lexus / Daihatsu** | **28 model kataloğu** (14 Tier A + 14 Tier B; 13 DBC/92 OBDb/5 DTC JSON + PID CSV; ECU JSON/ODX 0) | Toyota Yaris (2005–2025), Corolla E150–E210 (2007–2025), C-HR (2016–2025), RAV4 (2006–2025), Auris (2007–2018), Camry (2006–2025), Hilux/Proace (2005–2025), Land Cruiser/Prado (2005–2025), bZ4X (2022–2025); Lexus UX/NX/RX/ES/IS/LS (2013–2025) | opendbc (`toyota`), Caruspex, OBDb 92 repo, Prius/RAV4 PID CSV'leri, DTC JSON'ları, public Techstream verileri |
| **Honda / Acura** | **26 model kataloğu** (12 Tier A + 14 Tier B; 32 DBC/40 OBDb/4 DTC JSON; Automotive-9 Honda 365 DTC; ECU JSON/ODX 0) | Civic FD/FB/FC/FE (2006–2025), City (2009–2025), Jazz/Fit (2008–2025), HR-V/CR-V (2007–2025), Accord (2008–2022), Insight (2009–2022), ZR-V (2022–2025); Acura Integra/TLX/MDX/RDX | Automotive-9 (`Honda`), opendbc (`honda`), Caruspex, OBDb 40 repo, DTC JSON'ları, ev-obd-pids |
| **Nissan / Infiniti / Datsun** | **47 model kataloğu** (15 Tier A + 32 Tier B; 22 ddt4all kodu, 18/20 bağlı model sim doğrulandı; 4 DBC/45 OBDb/7 DTC JSON; Automotive-9 Nissan 3.409 DTC) | Qashqai J10/J11/J12 (2007–2025), Juke F15/F16 (2010–2025), X-Trail T31/T32/T33 (2007–2025), Micra K12–K14 (2003–2023), Note (2006–2016), Leaf ZE0/ZE1 (2010–2024), Navara D40/D23 (2005–2023), Almera, Primera; Infiniti; Datsun | ddt4all 22 proje, opendbc (`nissan`), Automotive-9 (`Nissan`), Caruspex, OBDb 45 repo, Shindan notları |
| **Mitsubishi** | **18 model kataloğu** (11 Tier A + 7 Tier B; 5 DBC/15 OBDb/2 DTC JSON; Automotive-9 Mitsubishi 3.998 DTC; ECU JSON/ODX 0) | L200/Triton (2006–2025), ASX (2010–2023), Outlander (2007–2024), Eclipse Cross (2017–2025), Space Star/Mirage (2013–2024), Attrage (2013–2023), Pajero/Montero (2006–2021), Pajero Sport (2008–2025), Lancer (2005–2019), Colt (2023–2025), i-MiEV (2009–2021) | Automotive-9 (`Mitsubishi`), i-MiEV DBC/PID topluluk verileri, Caruspex, OBDb 15 repo, DTC JSON'ları |
| **Renault / Dacia / Alpine / RSM / Mobilize** | **149** (135/149 ECU bağlı; Tier A 23/23 sim doğrulandı; 14 `BLOCKED-USER-SEARCH`) | **Renault:** Clio II–V (1998–2025), Megane II–IV (2002–2024), Fluence (2009–2016), Symbol/Taliant (2008–2025), Captur I–II (2013–2025), Kadjar (2015–2022), Austral (2022–2025), Talisman (2015–2022), Kangoo II–III (2008–2025), Master II–IV (1998–2025), Trafic II–III (2001–2025), Zoe (2012–2024) · **Dacia:** Duster I–III (2010–2025), Sandero/Logan I–III (2004–2025), Lodgy (2012–2022), Dokker (2012–2021) | ddt4all, OBDb Leaf, CanZE, OBDex/TR DTC, Caruspex |
| **Lada / VAZ** | **19 model kataloğu** (10 Tier A + 9 Tier B; 5/5 ddt4all proje bağlı, 4/5 bağlı model sim doğrulandı; 2 DTC JSON/CarLab 500 VAZ kodu) | Vesta (2015–2025), Granta (2011–2025), Largus (2012–2025), Niva/Legend (2006–2025), XRAY (2016–2022), Kalina, Priora, 4x4 Urban, Largus Cross, Samara; e-Largus/e-Niva/Aura/Azimut/Iskra Tier B | ddt4all 5 proje, CarLab/parhipov Lada DTC, public Lada verileri |
| **EV özel:** Tata Nexon EV, Renault Zoe, Nissan Leaf | **11 model kataloğu** (5 Tier A + 6 Tier B; 6 DBC/3 OBDb dosyası [428 batarya sinyali]/2 PID CSV/8 DTC JSON; Automotive-9 Nissan 3.409 DTC) | Nexon EV (2020–2025), Zoe Ph1/Ph2/E-Tech (2012–2024), Leaf ZE0/ZE1/40 kWh/62 kWh (2010–2024) batarya/SOH/BCM PID'leri | NexonEV-ECU-PIDs, openleaf, OBDb Leaf/ZOE, Battery-Emulator, leaf_can_bus_messages, CanZE, Automotive-9 Nissan |
| **Diğer / global:** Subaru, Suzuki, Volvo/Polestar, JLR, Tesla, BYD, MG, Chery/Geely/GWM/Hongqi, Rivian | **#15a 49 model kataloğu** (37 Tier A + 12 Tier B; 25 DBC/72 OBDb/10 DTC JSON) + **#15b 46 model kataloğu** (26 Tier A + 20 Tier B; 7 DBC/34 OBDb/2 DTC JSON); ECU JSON/ODX 0 | Chery Tiggo 7/8 Pro & Omoda 5 (2022–2025), MG ZS/HS/MG4 (2020–2025), BYD Atto 3/Seal/Dolphin (2023–2025), Tesla Model Y/3 (2019–2025), Volvo XC40/XC60/XC90 (2010–2025), Suzuki Vitara/Swift (2015–2025) | opendbc (`subaru`, `tesla`, `byd`, `mg`, `rivian`), Caruspex, OBDb 106 repo, DTC JSON'ları, public veriler |

## Derin arama (deep search) protokolü — her eksik model için

1. ddt4all `ecu-json` içinde proje kodu + model adı + ECU adı/parça numarası ile içerik eşleşmesi ara (yalnız dosya adı değil, `ecuname`/`autoidents`/`requests`).
2. Marka/model için dış kaynakları tara: Automotive-9 JSON, OBDex, opendbc, Caruspex, OPEN-Vag/PyVCDS, CanZE, NexonEV, ediabaslib/BimmerDis/openStar, odxtools PDX/ODX, gerçek `.lbl` etiketleri.
3. Bulunan veriyi `data/` altına lokal indir (gitignored); importer + fixture testleri yaz; `oem-search`/`brands` kataloğunda modeli + ECU + istekleri bağla.
4. Guided/actuator/rutin isteklerini sınıflandır, simülatörde test et, DTC kaynağı ile eşle (Automotive-9/TR).
5. Tamamlanma yüzdesini güncelle: her aşama (+20/+25/+10/+15/+15/+10/+5).

## Araç listesi (179 gerçek proje, marka gruplarına göre)

### Renault Grubu (132)

| Kod | Model | Yıllar | Tier | CAN | DoIP | ECU dosya | % | Durum / sonraki adım |
| :--- | :--- | :--- | :---: | ---: | ---: | ---: | ---: | :--- |
| `AS1` | Alpine A110 | Bilinmiyor | B | 143 | 0 | 130 | 95% | Tier B · manifest bağlı (130 dosya); katalog/guided hazır; kalan: gerçek araç doğrulaması |
| `DZ110` | Alpine DZ110 | Bilinmiyor | B | 137 | 5 | 92 | 95% | Tier B · manifest bağlı (92 dosya); katalog/guided hazır; kalan: gerçek araç doğrulaması |
| `H45` | Rsm Koleos | Bilinmiyor | B | 143 | 0 | 59 | 95% | Tier B · manifest bağlı (59 dosya); katalog/guided hazır; kalan: gerçek araç doğrulaması |
| `HFEPH2` | Renault Kadjar Ph2 | 2015-2022 | A | 141 | 0 | 256 | 95% | Tier A · simülatörde doğrulandı (canlı 0x22 + rutin 0x31, ImportedTransport); kalan: gerçek araç |
| `HFE` | Renault Kadjar | 2015-2022 | A | 141 | 0 | 378 | 95% | Tier A · simülatörde doğrulandı (canlı 0x22 + rutin 0x31, ImportedTransport); kalan: gerçek araç |
| `KJA` | Rsm KJA | Bilinmiyor | B | 143 | 0 | 43 | 95% | Tier B · manifest bağlı (43 dosya); katalog/guided hazır; kalan: gerçek araç doğrulaması |
| `RM2B1` | Renault C-EV B1 | Bilinmiyor | B | 143 | 0 | 0 | 60% | Tier B · ECU dosyası yok; BLOCKED-USER-SEARCH (`docs/gaps_renault.md` prompt) |
| `RM2H1` | Renault C-EV H1 | Bilinmiyor | B | 143 | 0 | 0 | 60% | Tier B · ECU dosyası yok; BLOCKED-USER-SEARCH (`docs/gaps_renault.md` prompt) |
| `RM2L1` | Renault C-EV L1 | Bilinmiyor | B | 143 | 0 | 0 | 60% | Tier B · ECU dosyası yok; BLOCKED-USER-SEARCH (`docs/gaps_renault.md` prompt) |
| `U60` | Renault Alaskan Nissan | Bilinmiyor | B | 143 | 0 | 2 | 95% | Tier B · manifest bağlı (2 dosya); katalog/guided hazır; kalan: gerçek araç doğrulaması |
| `X06` | Renault Twingo I | Bilinmiyor | B | 143 | 0 | 23 | 95% | Tier B · manifest bağlı (23 dosya); katalog/guided hazır; kalan: gerçek araç doğrulaması |
| `X07PH2` | Renault Twingo III Ph2 | Bilinmiyor | B | 139 | 0 | 403 | 95% | Tier B · manifest bağlı (403 dosya); katalog/guided hazır; kalan: gerçek araç doğrulaması |
| `X07` | Renault Twingo III | Bilinmiyor | B | 141 | 0 | 341 | 95% | Tier B · manifest bağlı (341 dosya); katalog/guided hazır; kalan: gerçek araç doğrulaması |
| `X09` | Renault Twizy | Bilinmiyor | B | 143 | 0 | 12 | 95% | Tier B · manifest bağlı (12 dosya); katalog/guided hazır; kalan: gerçek araç doğrulaması |
| `X10PH2` | Renault Zoe C1A-Neo | 2012-2024 | A | 137 | 0 | 515 | 95% | Tier A · simülatörde doğrulandı (canlı 0x22 + rutin 0x31, ImportedTransport); kalan: gerçek araç |
| `X10` | Renault Zoe | 2012-2024 | A | 143 | 0 | 129 | 95% | Tier A · simülatörde doğrulandı (canlı 0x22 + rutin 0x31, ImportedTransport); kalan: gerçek araç |
| `X1316A` | Alpine ECHO | Bilinmiyor | B | 138 | 5 | 125 | 95% | Tier B · manifest bağlı (125 dosya); katalog/guided hazır; kalan: gerçek araç doğrulaması |
| `X1316` | Renault R5 (EV) | 2024-2025 | B | 138 | 5 | 226 | 95% | Tier B · manifest bağlı (226 dosya); katalog/guided hazır; kalan: gerçek araç doğrulaması |
| `X1317` | Renault 4Ever (EV) | Bilinmiyor | B | 138 | 5 | 183 | 95% | Tier B · manifest bağlı (183 dosya); katalog/guided hazır; kalan: gerçek araç doğrulaması |
| `X1318` | Renault New Clio | Bilinmiyor | B | 136 | 5 | 44 | 95% | Tier B · manifest bağlı (44 dosya); katalog/guided hazır; kalan: gerçek araç doğrulaması |
| `X1322` | Renault Compact EV for Nissan | Bilinmiyor | B | 138 | 5 | 33 | 95% | Tier B · manifest bağlı (33 dosya); katalog/guided hazır; kalan: gerçek araç doğrulaması |
| `X1324` | Renault Kaptur III Duster III India | Bilinmiyor | B | 137 | 5 | 0 | 60% | Tier B · ECU dosyası yok; BLOCKED-USER-SEARCH (`docs/gaps_renault.md` prompt) |
| `X1325` | Renault Twingo IV | Bilinmiyor | B | 138 | 4 | 0 | 60% | Tier B · ECU dosyası yok; BLOCKED-USER-SEARCH (`docs/gaps_renault.md` prompt) |
| `X1326` | Partners Twingo IV | Bilinmiyor | B | 143 | 4 | 0 | 60% | Tier B · ECU dosyası yok; BLOCKED-USER-SEARCH (`docs/gaps_renault.md` prompt) |
| `X24` | Renault Mascott | Bilinmiyor | B | 143 | 0 | 13 | 95% | Tier B · manifest bağlı (13 dosya); katalog/guided hazır; kalan: gerçek araç doğrulaması |
| `X33` | Renault Wind | Bilinmiyor | B | 143 | 0 | 114 | 95% | Tier B · manifest bağlı (114 dosya); katalog/guided hazır; kalan: gerçek araç doğrulaması |
| `X35` | Renault Symbol / Thalia | 2008-2025 | A | 143 | 0 | 32 | 95% | Tier A · simülatörde doğrulandı (canlı 0x22 + rutin 0x31, ImportedTransport); kalan: gerçek araç |
| `X38` | Renault Fluence | 2009-2016 | A | 143 | 0 | 176 | 95% | Tier A · simülatörde doğrulandı (canlı 0x22 + rutin 0x31, ImportedTransport); kalan: gerçek araç |
| `X43` | Renault Latitude | Bilinmiyor | B | 143 | 0 | 118 | 95% | Tier B · manifest bağlı (118 dosya); katalog/guided hazır; kalan: gerçek araç doğrulaması |
| `X44PH2` | Renault Twingo II Ph2 | Bilinmiyor | B | 143 | 0 | 41 | 95% | Tier B · manifest bağlı (41 dosya); katalog/guided hazır; kalan: gerçek araç doğrulaması |
| `X44` | Renault Twingo II | Bilinmiyor | B | 143 | 0 | 55 | 95% | Tier B · manifest bağlı (55 dosya); katalog/guided hazır; kalan: gerçek araç doğrulaması |
| `X47` | Renault Laguna III Tricorps | Bilinmiyor | B | 143 | 0 | 60 | 95% | Tier B · manifest bağlı (60 dosya); katalog/guided hazır; kalan: gerçek araç doğrulaması |
| `X54` | Renault Safrane | Bilinmiyor | B | 143 | 0 | 1 | 95% | Tier B · manifest bağlı (1 dosya); katalog/guided hazır; kalan: gerçek araç doğrulaması |
| `X56` | Renault Laguna | Bilinmiyor | B | 143 | 0 | 9 | 95% | Tier B · manifest bağlı (9 dosya); katalog/guided hazır; kalan: gerçek araç doğrulaması |
| `X61PH2` | Renault Kangoo II Ph2 | 2008-2025 | A | 143 | 0 | 254 | 95% | Tier A · simülatörde doğrulandı (canlı 0x22 + rutin 0x31, ImportedTransport); kalan: gerçek araç |
| `X61` | Renault Kangoo II | 2008-2025 | A | 143 | 0 | 215 | 95% | Tier A · simülatörde doğrulandı (canlı 0x22 + rutin 0x31, ImportedTransport); kalan: gerçek araç |
| `X62PH2` | Renault Master III Ph2 | 1998-2025 | A | 143 | 0 | 364 | 95% | Tier A · simülatörde doğrulandı (canlı 0x22 + rutin 0x31, ImportedTransport); kalan: gerçek araç |
| `X62` | Renault Master III | 1998-2025 | A | 143 | 0 | 325 | 95% | Tier A · simülatörde doğrulandı (canlı 0x22 + rutin 0x31, ImportedTransport); kalan: gerçek araç |
| `X64` | Renault Scenic I | Bilinmiyor | B | 143 | 0 | 45 | 95% | Tier B · manifest bağlı (45 dosya); katalog/guided hazır; kalan: gerçek araç doğrulaması |
| `X65` | Renault Clio II | 1998-2012 | A | 143 | 0 | 65 | 95% | Tier A · simülatörde doğrulandı (canlı 0x22 + rutin 0x31, ImportedTransport); kalan: gerçek araç |
| `X66` | Renault Avantime | Bilinmiyor | B | 143 | 0 | 12 | 95% | Tier B · manifest bağlı (12 dosya); katalog/guided hazır; kalan: gerçek araç doğrulaması |
| `X70PH3` | Renault Master II Ph3 | 1998-2025 | A | 143 | 0 | 26 | 95% | Tier A · simülatörde doğrulandı (canlı 0x22 + rutin 0x31, ImportedTransport); kalan: gerçek araç |
| `X70` | Renault Master II | 1998-2025 | A | 143 | 0 | 21 | 95% | Tier A · simülatörde doğrulandı (canlı 0x22 + rutin 0x31, ImportedTransport); kalan: gerçek araç |
| `X73PH2` | Renault VelSatis Ph2 | Bilinmiyor | B | 143 | 0 | 45 | 95% | Tier B · manifest bağlı (45 dosya); katalog/guided hazır; kalan: gerçek araç doğrulaması |
| `X73` | Renault VelSatis | Bilinmiyor | B | 143 | 0 | 40 | 95% | Tier B · manifest bağlı (40 dosya); katalog/guided hazır; kalan: gerçek araç doğrulaması |
| `X74PH2` | Renault Laguna II Ph2 | Bilinmiyor | B | 143 | 0 | 49 | 95% | Tier B · manifest bağlı (49 dosya); katalog/guided hazır; kalan: gerçek araç doğrulaması |
| `X74` | Renault Laguna II | Bilinmiyor | B | 143 | 0 | 40 | 95% | Tier B · manifest bağlı (40 dosya); katalog/guided hazır; kalan: gerçek araç doğrulaması |
| `X76` | Renault Kangoo | Bilinmiyor | B | 143 | 0 | 49 | 95% | Tier B · manifest bağlı (49 dosya); katalog/guided hazır; kalan: gerçek araç doğrulaması |
| `X77PH2` | Renault Modus Ph2 | Bilinmiyor | B | 143 | 0 | 16 | 95% | Tier B · manifest bağlı (16 dosya); katalog/guided hazır; kalan: gerçek araç doğrulaması |
| `X77` | Renault Modus | Bilinmiyor | B | 143 | 0 | 52 | 95% | Tier B · manifest bağlı (52 dosya); katalog/guided hazır; kalan: gerçek araç doğrulaması |
| `X81PH2` | Renault Espace IV Ph2 | Bilinmiyor | B | 143 | 0 | 48 | 95% | Tier B · manifest bağlı (48 dosya); katalog/guided hazır; kalan: gerçek araç doğrulaması |
| `X81PH3` | Renault Espace IV Ph3 | Bilinmiyor | B | 143 | 0 | 16 | 95% | Tier B · manifest bağlı (16 dosya); katalog/guided hazır; kalan: gerçek araç doğrulaması |
| `X81PH4` | Renault Espace IV Ph4 | Bilinmiyor | B | 143 | 0 | 16 | 95% | Tier B · manifest bağlı (16 dosya); katalog/guided hazır; kalan: gerçek araç doğrulaması |
| `X81` | Renault Espace IV | Bilinmiyor | B | 143 | 0 | 43 | 95% | Tier B · manifest bağlı (43 dosya); katalog/guided hazır; kalan: gerçek araç doğrulaması |
| `X82PH2` | Renault Trafic III Ph2 | 2001-2025 | A | 135 | 0 | 480 | 95% | Tier A · simülatörde doğrulandı (canlı 0x22 + rutin 0x31, ImportedTransport); kalan: gerçek araç |
| `X82PH3` | Renault Trafic III Ph3 | 2001-2025 | A | 142 | 3 | 346 | 95% | Tier A · simülatörde doğrulandı (canlı 0x22 + rutin 0x31, ImportedTransport); kalan: gerçek araç |
| `X82` | Renault Trafic III | 2001-2025 | A | 143 | 0 | 346 | 95% | Tier A · simülatörde doğrulandı (canlı 0x22 + rutin 0x31, ImportedTransport); kalan: gerçek araç |
| `X8310` | Renault FlexEVan Sweet500 | Bilinmiyor | B | 139 | 20 | 0 | 60% | Tier B · ECU dosyası yok; BLOCKED-USER-SEARCH (`docs/gaps_renault.md` prompt) |
| `X8311` | Renault FlexEVanII Sweet500 | Bilinmiyor | B | 141 | 16 | 0 | 60% | Tier B · ECU dosyası yok; BLOCKED-USER-SEARCH (`docs/gaps_renault.md` prompt) |
| `X83PH2` | Renault Trafic II Ph2 | 2001-2025 | A | 143 | 0 | 56 | 95% | Tier A · simülatörde doğrulandı (canlı 0x22 + rutin 0x31, ImportedTransport); kalan: gerçek araç |
| `X83PH3` | Renault Trafic II Ph3 | 2001-2025 | A | 143 | 0 | 58 | 95% | Tier A · simülatörde doğrulandı (canlı 0x22 + rutin 0x31, ImportedTransport); kalan: gerçek araç |
| `X83` | Renault Trafic II | 2001-2025 | A | 143 | 0 | 52 | 95% | Tier A · simülatörde doğrulandı (canlı 0x22 + rutin 0x31, ImportedTransport); kalan: gerçek araç |
| `X84ABSONLY` | Renault Megane II ABS | 2002-2009 | A | 143 | 0 | 9 | 95% | Tier A · simülatörde doğrulandı (canlı 0x22 + rutin 0x31, ImportedTransport); kalan: gerçek araç |
| `X84BUGABS` | Renault Megane II noABS | 2002-2009 | A | 143 | 0 | 39 | 95% | Tier A · simülatörde doğrulandı (canlı 0x22 + rutin 0x31, ImportedTransport); kalan: gerçek araç |
| `X84PH2` | Renault Megane II Ph2 | 2002-2009 | A | 143 | 0 | 90 | 95% | Tier A · simülatörde doğrulandı (canlı 0x22 + rutin 0x31, ImportedTransport); kalan: gerçek araç |
| `X84` | Renault Megane II | 2002-2009 | A | 143 | 0 | 75 | 95% | Tier A · simülatörde doğrulandı (canlı 0x22 + rutin 0x31, ImportedTransport); kalan: gerçek araç |
| `X85` | Renault Clio III | 2005-2014 | A | 143 | 0 | 68 | 95% | Tier A · simülatörde doğrulandı (canlı 0x22 + rutin 0x31, ImportedTransport); kalan: gerçek araç |
| `X87PH2` | Renault Captur Ph2 | 2013-2025 | A | 143 | 0 | 222 | 95% | Tier A · simülatörde doğrulandı (canlı 0x22 + rutin 0x31, ImportedTransport); kalan: gerçek araç |
| `X87` | Renault Captur | 2013-2025 | A | 143 | 0 | 319 | 95% | Tier A · simülatörde doğrulandı (canlı 0x22 + rutin 0x31, ImportedTransport); kalan: gerçek araç |
| `X89` | Renault X89 | Bilinmiyor | B | 143 | 0 | 0 | 60% | Tier B · ECU dosyası yok; BLOCKED-USER-SEARCH (`docs/gaps_renault.md` prompt) |
| `X91PH2` | Renault Laguna III Ph2 | Bilinmiyor | B | 143 | 0 | 58 | 95% | Tier B · manifest bağlı (58 dosya); katalog/guided hazır; kalan: gerçek araç doğrulaması |
| `X91PH3` | Renault Laguna III Ph3 | Bilinmiyor | B | 143 | 0 | 73 | 95% | Tier B · manifest bağlı (73 dosya); katalog/guided hazır; kalan: gerçek araç doğrulaması |
| `X91` | Renault Laguna III | Bilinmiyor | B | 143 | 0 | 117 | 95% | Tier B · manifest bağlı (117 dosya); katalog/guided hazır; kalan: gerçek araç doğrulaması |
| `X94` | Renault x94 | Bilinmiyor | B | 143 | 0 | 2 | 95% | Tier B · manifest bağlı (2 dosya); katalog/guided hazır; kalan: gerçek araç doğrulaması |
| `X95PH2` | Renault Megane III Ph2 | 2008-2016 | A | 143 | 0 | 127 | 95% | Tier A · simülatörde doğrulandı (canlı 0x22 + rutin 0x31, ImportedTransport); kalan: gerçek araç |
| `X95` | Renault Megane III | 2008-2016 | A | 143 | 0 | 177 | 95% | Tier A · simülatörde doğrulandı (canlı 0x22 + rutin 0x31, ImportedTransport); kalan: gerçek araç |
| `X96` | Renault X96 | Bilinmiyor | B | 143 | 0 | 27 | 95% | Tier B · manifest bağlı (27 dosya); katalog/guided hazır; kalan: gerçek araç doğrulaması |
| `X98PH2` | Renault Clio IV Ph2 | 2012-2019 | A | 143 | 0 | 154 | 95% | Tier A · simülatörde doğrulandı (canlı 0x22 + rutin 0x31, ImportedTransport); kalan: gerçek araç |
| `X98` | Renault Clio IV | 2012-2019 | A | 143 | 0 | 233 | 95% | Tier A · simülatörde doğrulandı (canlı 0x22 + rutin 0x31, ImportedTransport); kalan: gerçek araç |
| `XBA` | Renault Kwid | Bilinmiyor | B | 142 | 0 | 133 | 95% | Tier B · manifest bağlı (133 dosya); katalog/guided hazır; kalan: gerçek araç doğrulaması |
| `XBB` | Renault Kwid BR | Bilinmiyor | B | 141 | 0 | 161 | 95% | Tier B · manifest bağlı (161 dosya); katalog/guided hazır; kalan: gerçek araç doğrulaması |
| `XBCPH2` | Renault Triber/Kiger Ph2 India | Bilinmiyor | B | 143 | 0 | 164 | 95% | Tier B · manifest bağlı (164 dosya); katalog/guided hazır; kalan: gerçek araç doğrulaması |
| `XBC` | Renault Triber/Kiger India | Bilinmiyor | B | 143 | 0 | 164 | 95% | Tier B · manifest bağlı (164 dosya); katalog/guided hazır; kalan: gerçek araç doğrulaması |
| `XBGPH2` | Renault Kwid (EV) Sweet400 | Bilinmiyor | B | 138 | 4 | 180 | 95% | Tier B · manifest bağlı (180 dosya); katalog/guided hazır; kalan: gerçek araç doğrulaması |
| `XBG` | Renault Kwid (EV) | Bilinmiyor | B | 142 | 2 | 194 | 95% | Tier B · manifest bağlı (194 dosya); katalog/guided hazır; kalan: gerçek araç doğrulaması |
| `XCBPH2` | Renault Megane E-Tech (EV) Sweet400 | Bilinmiyor | B | 136 | 5 | 212 | 95% | Tier B · manifest bağlı (212 dosya); katalog/guided hazır; kalan: gerçek araç doğrulaması |
| `XCB` | Renault Megane E-Tech (EV) | Bilinmiyor | B | 136 | 5 | 707 | 95% | Tier B · manifest bağlı (707 dosya); katalog/guided hazır; kalan: gerçek araç doğrulaması |
| `XCC` | Renault New EV Sweet400 | Bilinmiyor | B | 142 | 0 | 18 | 95% | Tier B · manifest bağlı (18 dosya); katalog/guided hazır; kalan: gerçek araç doğrulaması |
| `XCD` | Renault New EV China Sweet400 | Bilinmiyor | B | 143 | 0 | 15 | 95% | Tier B · manifest bağlı (15 dosya); katalog/guided hazır; kalan: gerçek araç doğrulaması |
| `XDC` | Renault Master Chine | Bilinmiyor | B | 143 | 0 | 44 | 95% | Tier B · manifest bağlı (44 dosya); katalog/guided hazır; kalan: gerçek araç doğrulaması |
| `XDD` | Renault Master IV | 1998-2025 | A | 134 | 4 | 358 | 95% | Tier A · simülatörde doğrulandı (canlı 0x22 + rutin 0x31, ImportedTransport); kalan: gerçek araç |
| `XDE` | Renault Master IV DCabin | 1998-2025 | A | 134 | 4 | 177 | 95% | Tier A · simülatörde doğrulandı (canlı 0x22 + rutin 0x31, ImportedTransport); kalan: gerçek araç |
| `XDF` | Renault Master IV LATAM | Bilinmiyor | B | 134 | 4 | 0 | 60% | Tier B · ECU dosyası yok; BLOCKED-USER-SEARCH (`docs/gaps_renault.md` prompt) |
| `XEF` | Renault Alpine A110 | Bilinmiyor | B | 143 | 0 | 47 | 95% | Tier B · manifest bağlı (47 dosya); katalog/guided hazır; kalan: gerçek araç doğrulaması |
| `XFAPH2` | Renault Scenic IV ph2 | Bilinmiyor | B | 139 | 0 | 316 | 95% | Tier B · manifest bağlı (316 dosya); katalog/guided hazır; kalan: gerçek araç doğrulaması |
| `XFA` | Renault Scenic IV | Bilinmiyor | B | 141 | 0 | 370 | 95% | Tier B · manifest bağlı (370 dosya); katalog/guided hazır; kalan: gerçek araç doğrulaması |
| `XFBPH2` | Renault Megane IV Ph2 | 2016-2024 | A | 133 | 0 | 950 | 95% | Tier A · simülatörde doğrulandı (canlı 0x22 + rutin 0x31, ImportedTransport); kalan: gerçek araç |
| `XFB` | Renault Megane IV | 2016-2024 | A | 137 | 0 | 623 | 95% | Tier A · simülatörde doğrulandı (canlı 0x22 + rutin 0x31, ImportedTransport); kalan: gerçek araç |
| `XFCPH2` | Renault Espace V Ph2 | Bilinmiyor | B | 139 | 0 | 646 | 95% | Tier B · manifest bağlı (646 dosya); katalog/guided hazır; kalan: gerçek araç doğrulaması |
| `XFC` | Renault Espace V | Bilinmiyor | B | 140 | 0 | 363 | 95% | Tier B · manifest bağlı (363 dosya); katalog/guided hazır; kalan: gerçek araç doğrulaması |
| `XFDPH2` | Renault Talisman Ph2 | 2015-2022 | A | 139 | 0 | 612 | 95% | Tier A · simülatörde doğrulandı (canlı 0x22 + rutin 0x31, ImportedTransport); kalan: gerçek araç |
| `XFD` | Renault Talisman | 2015-2022 | A | 141 | 0 | 357 | 95% | Tier A · simülatörde doğrulandı (canlı 0x22 + rutin 0x31, ImportedTransport); kalan: gerçek araç |
| `XFFPH2` | Renault Megane IV Sedan Ph2 | 2016-2024 | A | 139 | 0 | 343 | 95% | Tier A · simülatörde doğrulandı (canlı 0x22 + rutin 0x31, ImportedTransport); kalan: gerçek araç |
| `XFF` | Renault Megane IV Sedan | 2016-2024 | A | 141 | 0 | 395 | 95% | Tier A · simülatörde doğrulandı (canlı 0x22 + rutin 0x31, ImportedTransport); kalan: gerçek araç |
| `XFG` | Renault xFG | Bilinmiyor | B | 142 | 0 | 145 | 95% | Tier B · manifest bağlı (145 dosya); katalog/guided hazır; kalan: gerçek araç doğrulaması |
| `XFI` | Renault C-Hatch China C1A | Bilinmiyor | B | 142 | 0 | 104 | 95% | Tier B · manifest bağlı (104 dosya); katalog/guided hazır; kalan: gerçek araç doğrulaması |
| `XFJ` | Renault (x38_Chine) | 2009-2016 | A | 142 | 0 | 106 | 95% | Tier A · simülatörde doğrulandı (canlı 0x22 + rutin 0x31, ImportedTransport); kalan: gerçek araç |
| `XFK` | Renault Kangoo III | 2008-2025 | A | 134 | 0 | 904 | 95% | Tier A · simülatörde doğrulandı (canlı 0x22 + rutin 0x31, ImportedTransport); kalan: gerçek araç |
| `XHC` | Renault (SUV)Chine | Bilinmiyor | B | 140 | 3 | 332 | 95% | Tier B · manifest bağlı (332 dosya); katalog/guided hazır; kalan: gerçek araç doğrulaması |
| `XHNPH2` | Renault Austral/Rafale Ph2 Sweet400 | 2022-2025 | A | 134 | 6 | 199 | 95% | Tier A · simülatörde doğrulandı (canlı 0x22 + rutin 0x31, ImportedTransport); kalan: gerçek araç |
| `XHN` | Renault Austral/Rafale | 2022-2025 | A | 134 | 6 | 800 | 95% | Tier A · simülatörde doğrulandı (canlı 0x22 + rutin 0x31, ImportedTransport); kalan: gerçek araç |
| `XJAPH2` | Renault Clio C1A Ph2 | 2019-2025 | A | 134 | 0 | 137 | 95% | Tier A · simülatörde doğrulandı (canlı 0x22 + rutin 0x31, ImportedTransport); kalan: gerçek araç |
| `XJA` | Renault Clio C1A | 2019-2025 | A | 134 | 0 | 1137 | 95% | Tier A · simülatörde doğrulandı (canlı 0x22 + rutin 0x31, ImportedTransport); kalan: gerçek araç |
| `XJBPH2` | Renault Captur II Ph2/Symbioz Sweet400 | 2013-2025 | A | 134 | 5 | 289 | 95% | Tier A · simülatörde doğrulandı (canlı 0x22 + rutin 0x31, ImportedTransport); kalan: gerçek araç |
| `XJB` | Renault Captur II C1A | 2013-2025 | A | 133 | 3 | 1232 | 95% | Tier A · simülatörde doğrulandı (canlı 0x22 + rutin 0x31, ImportedTransport); kalan: gerçek araç |
| `XJE` | Renault Captur Chine | Bilinmiyor | B | 140 | 1 | 582 | 95% | Tier B · manifest bağlı (582 dosya); katalog/guided hazır; kalan: gerçek araç doğrulaması |
| `XJF` | Renault Logan III Renault | 2008-2025 | A | 137 | 0 | 466 | 95% | Tier A · simülatörde doğrulandı (canlı 0x22 + rutin 0x31, ImportedTransport); kalan: gerçek araç |
| `XJH` | Renault xJH | Bilinmiyor | B | 140 | 0 | 385 | 95% | Tier B · manifest bağlı (385 dosya); katalog/guided hazır; kalan: gerçek araç doğrulaması |
| `XJK` | Renault Docker II | Bilinmiyor | B | 142 | 0 | 308 | 95% | Tier B · manifest bağlı (308 dosya); katalog/guided hazır; kalan: gerçek araç doğrulaması |
| `XJLPH2` | Renault Arkana Ph2 | Bilinmiyor | B | 135 | 0 | 76 | 95% | Tier B · manifest bağlı (76 dosya); katalog/guided hazır; kalan: gerçek araç doğrulaması |
| `XJL` | Renault Arkana | Bilinmiyor | B | 137 | 0 | 624 | 95% | Tier B · manifest bağlı (624 dosya); katalog/guided hazır; kalan: gerçek araç doğrulaması |
| `XJP` | Renault Captur | Bilinmiyor | B | 143 | 1 | 10 | 95% | Tier B · manifest bağlı (10 dosya); katalog/guided hazır; kalan: gerçek araç doğrulaması |
| `XP10A` | Renault R5 Turbo 3E | Bilinmiyor | B | 142 | 3 | 0 | 60% | Tier B · ECU dosyası yok; BLOCKED-USER-SEARCH (`docs/gaps_renault.md` prompt) |
| `XR210` | Mobilize Twizy II EZ1 | Bilinmiyor | B | 140 | 6 | 73 | 95% | Tier B · manifest bağlı (73 dosya); katalog/guided hazır; kalan: gerçek araç doğrulaması |
| `XZGPH2` | Renault Koleos II Ph2 | Bilinmiyor | B | 143 | 0 | 87 | 95% | Tier B · manifest bağlı (87 dosya); katalog/guided hazır; kalan: gerçek araç doğrulaması |
| `XZGPH3` | Renault Koleos II Ph3 | Bilinmiyor | B | 143 | 0 | 25 | 95% | Tier B · manifest bağlı (25 dosya); katalog/guided hazır; kalan: gerçek araç doğrulaması |
| `XZG` | Renault Koleos II | Bilinmiyor | B | 141 | 0 | 299 | 95% | Tier B · manifest bağlı (299 dosya); katalog/guided hazır; kalan: gerçek araç doğrulaması |
| `XZHPH2` | Renault Kadjar CN Ph2 | Bilinmiyor | B | 142 | 0 | 156 | 95% | Tier B · manifest bağlı (156 dosya); katalog/guided hazır; kalan: gerçek araç doğrulaması |
| `XZH` | Renault Kadjar CN | Bilinmiyor | B | 141 | 0 | 236 | 95% | Tier B · manifest bağlı (236 dosya); katalog/guided hazır; kalan: gerçek araç doğrulaması |
| `XZI` | Renault Kadjar Rus | Bilinmiyor | B | 143 | 0 | 10 | 95% | Tier B · manifest bağlı (10 dosya); katalog/guided hazır; kalan: gerçek araç doğrulaması |
| `XZJPH2` | Renault Koleos II - Chine Ph2 | Bilinmiyor | B | 143 | 0 | 27 | 95% | Tier B · manifest bağlı (27 dosya); katalog/guided hazır; kalan: gerçek araç doğrulaması |
| `XZJ` | Renault Koleos II - Chine | Bilinmiyor | B | 142 | 0 | 189 | 95% | Tier B · manifest bağlı (189 dosya); katalog/guided hazır; kalan: gerçek araç doğrulaması |

### Dacia (17)

| Kod | Model | Yıllar | Tier | CAN | DoIP | ECU dosya | % | Durum / sonraki adım |
| :--- | :--- | :--- | :---: | ---: | ---: | ---: | ---: | :--- |
| `NOVA` | Dacia Nova | Bilinmiyor | B | 143 | 0 | 0 | 60% | Tier B · ECU dosyası yok; BLOCKED-USER-SEARCH (`docs/gaps_renault.md` prompt) |
| `X1310` | Dacia Duster II | 2018-2024 | A | 134 | 5 | 311 | 95% | Tier A · simülatörde doğrulandı (canlı 0x22 + rutin 0x31, ImportedTransport); kalan: gerçek araç |
| `X1312` | Dacia Kaptur II | Bilinmiyor | B | 136 | 5 | 50 | 95% | Tier B · manifest bağlı (50 dosya); katalog/guided hazır; kalan: gerçek araç doğrulaması |
| `X1320` | Dacia C-NEO | Bilinmiyor | B | 136 | 4 | 0 | 60% | Tier B · ECU dosyası yok; BLOCKED-USER-SEARCH (`docs/gaps_renault.md` prompt) |
| `X1327` | Dacia Logan / Sandero | Bilinmiyor | B | 143 | 3 | 0 | 60% | Tier B · ECU dosyası yok; BLOCKED-USER-SEARCH (`docs/gaps_renault.md` prompt) |
| `X52` | Dacia Logan | 2004-2025 | A | 143 | 0 | 408 | 95% | Tier A · simülatörde doğrulandı (canlı 0x22 + rutin 0x31, ImportedTransport); kalan: gerçek araç |
| `X67` | Dacia Docker | 2012-2021 | A | 143 | 0 | 238 | 95% | Tier A · simülatörde doğrulandı (canlı 0x22 + rutin 0x31, ImportedTransport); kalan: gerçek araç |
| `X79PH2` | Dacia Duster Ph2 | Bilinmiyor | B | 143 | 0 | 234 | 95% | Tier B · manifest bağlı (234 dosya); katalog/guided hazır; kalan: gerçek araç doğrulaması |
| `X79` | Dacia Duster | 2010-2017 | A | 143 | 0 | 168 | 95% | Tier A · simülatörde doğrulandı (canlı 0x22 + rutin 0x31, ImportedTransport); kalan: gerçek araç |
| `X90` | Dacia Logan / Sandero | 2004-2025 | A | 143 | 0 | 72 | 95% | Tier A · simülatörde doğrulandı (canlı 0x22 + rutin 0x31, ImportedTransport); kalan: gerçek araç |
| `X92` | Dacia Lodgy | 2012-2022 | A | 143 | 0 | 312 | 95% | Tier A · simülatörde doğrulandı (canlı 0x22 + rutin 0x31, ImportedTransport); kalan: gerçek araç |
| `XGA` | Dacia BM Lada | Bilinmiyor | B | 143 | 0 | 115 | 95% | Tier B · manifest bağlı (115 dosya); katalog/guided hazır; kalan: gerçek araç doğrulaması |
| `XHAPH2` | Dacia Kaptur - Captur Ph2 | Bilinmiyor | B | 142 | 0 | 248 | 95% | Tier B · manifest bağlı (248 dosya); katalog/guided hazır; kalan: gerçek araç doğrulaması |
| `XHA` | Dacia Kaptur - Captur | Bilinmiyor | B | 142 | 0 | 304 | 95% | Tier B · manifest bağlı (304 dosya); katalog/guided hazır; kalan: gerçek araç doğrulaması |
| `XJC` | Dacia Arkana | Bilinmiyor | B | 141 | 0 | 378 | 95% | Tier B · manifest bağlı (378 dosya); katalog/guided hazır; kalan: gerçek araç doğrulaması |
| `XJD` | Dacia Duster Ph3 | 2024-2025 | A | 142 | 0 | 593 | 95% | Tier A · simülatörde doğrulandı (canlı 0x22 + rutin 0x31, ImportedTransport); kalan: gerçek araç |
| `XJI` | Dacia Logan III | 2004-2025 | A | 134 | 0 | 656 | 95% | Tier A · simülatörde doğrulandı (canlı 0x22 + rutin 0x31, ImportedTransport); kalan: gerçek araç |

### Nissan (20)

| Kod | Model | CAN | DoIP | ECU dosya | % | Durum / sonraki adım |
| :--- | :--- | ---: | ---: | ---: | ---: | :--- |
| `ALMERA` | Nissan Almera | 143 | 0 | 16 | 85% | Manifest+ECU bağlı (16 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `J32V` | Nissan J32V | 143 | 0 | 20 | 85% | Manifest+ECU bağlı (20 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `L21B` | Nissan Note | 143 | 0 | 25 | 85% | Manifest+ECU bağlı (25 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `LZ2A` | Nissan New EV SWEET400 | 142 | 0 | 8 | 85% | Manifest+ECU bağlı (8 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `MARCH` | Nissan March-Micra | 143 | 0 | 2 | 85% | Manifest+ECU bağlı (2 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `P13C` | Nissan Captur II | 141 | 0 | 6 | 85% | Manifest+ECU bağlı (6 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `P32` | Nissan P32 | 141 | 0 | 152 | 85% | Manifest+ECU bağlı (152 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `P33A` | Nissan P33A | 143 | 0 | 158 | 85% | Manifest+ECU bağlı (158 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `P33B` | Nissan P33B | 142 | 0 | 191 | 85% | Manifest+ECU bağlı (191 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `P42Q` | Nissan P42Q | 143 | 0 | 101 | 85% | Manifest+ECU bağlı (101 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `P42R` | Nissan P42R | 143 | 0 | 103 | 85% | Manifest+ECU bağlı (103 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `PRIMERA` | Nissan Primera | 143 | 0 | 8 | 85% | Manifest+ECU bağlı (8 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `PY1B` | Nissan PY1B | 143 | 0 | 76 | 85% | Manifest+ECU bağlı (76 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `PZ1A` | Nissan Leaf | 136 | 4 | 418 | 85% | Manifest+ECU bağlı (418 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `PZ1C` | Nissan PZ1C | 142 | 0 | 4 | 85% | Manifest+ECU bağlı (4 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `X02E` | Nissan Micra | 142 | 0 | 209 | 85% | Manifest+ECU bağlı (209 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `X13A` | Nissan Juke | 140 | 0 | 166 | 85% | Manifest+ECU bağlı (166 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `X21B` | Nissan Note | 142 | 0 | 184 | 85% | Manifest+ECU bağlı (184 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `X60A` | Nissan Navarra | 143 | 0 | 40 | 85% | Manifest+ECU bağlı (40 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `XNN` | Nissan PB1D | 143 | 0 | 99 | 85% | Manifest+ECU bağlı (99 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |

### Mercedes-Benz (Daimler) (6)

| Kod | Model | CAN | DoIP | ECU dosya | % | Durum / sonraki adım |
| :--- | :--- | ---: | ---: | ---: | ---: | :--- |
| `EDISON` | Daimler Smart | 143 | 0 | 28 | 95% | Manifest+ECU bağlı (28 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `VS10` | Daimler Citan | 143 | 0 | 19 | 95% | Manifest+ECU bağlı (19 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `VS11` | Daimler Citan II | 134 | 0 | 529 | 95% | Manifest+ECU bağlı (529 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `W176` | Daimler w176 | 143 | 0 | 16 | 95% | Manifest+ECU bağlı (16 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `W205` | Daimler w205 | 143 | 0 | 4 | 95% | Manifest+ECU bağlı (4 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `X60B` | Daimler Andrew | 144 | 0 | 141 | 95% | Manifest+ECU bağlı (141 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |

### Lada (4)

| Kod | Model | CAN | DoIP | ECU dosya | % | Durum / sonraki adım |
| :--- | :--- | ---: | ---: | ---: | ---: | :--- |
| `RF90` | Lada Largus | 143 | 0 | 2 | 85% | Manifest+ECU bağlı (2 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `XGF` | Lada Vesta | 143 | 0 | 13 | 85% | Manifest+ECU bağlı (13 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `XJN` | Lada XJN | 143 | 0 | 79 | 85% | Manifest+ECU bağlı (79 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `XJO` | Lada XJO | 141 | 0 | 90 | 85% | Manifest+ECU bağlı (90 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |

## Ölçüm notları

- **WP3 OEM motoru (`oem.rs`, 273 core + 30 CLI testi yeşil):** `oem-stats data/ddt4all` 185 proje anahtarı (179 gerçek + 5 eğitim + `All`), **5.673 ECU JSON** (3,69 GB, 0 atlandı; CAN 5.312, KWP2000 224, ISO8 31, protokolsüz 106) + **`db.json` manifesti (5.673 kayıt)**; 5.666 dosyada istek, 4.137.982 request, 9.953.323 data, 93.892 rutin (0x31), 2.752.793 DID okuma (0x22), 58.733 autoidents. İlk çalıştırmada `.oem-index.cache.json` (7,5 MB) ~33 s'de kurulur, sonraki komutlar ~1,1 s (cache hit). `db.json` ECU listesinden ayrı tutulur (ECU tanımı değil, proje manifestidir); fingerprint manifest boyut/mtime'ını da içerir.
- **Araç bağlantısı (`db.json` manifest + dosya adı token):** **165/179 araç** ECU dosyasına bağlı (Renault Grubu 121/132, Dacia 14/17, Nissan 20/20, Daimler 6/6, Lada 4/4); `PH3` gibi manifestte olmayan faz kodları temel koda düşer (`X82PH3`→`x82`). Kalan 14 araç: `NOVA, RM2B1, RM2H1, RM2L1, X1320, X1324, X1325, X1326, X1327, X8310, X8311, X89, XDF, XP10A` (yeni/EV/Çin varyantları; WP4 Renault/Dacia deep search + kullanıcı taraması konusu).
- **Katalog/arama:** `brands --oem-dir data/ddt4all` 179 araçlık kataloğu döndürür (`brand_pack`: renault 149, mercedes 6; grup: renault 132, dacia 17, nissan 20, mercedes 6, lada 4). `oem-search <dir> <query> [--kind] [--project] [--limit]` metadata (araç/ECU/auto-ident/CAN ID/manifest projeleri) + içerik (request adı/kategori/sent bytes/DID/rutin id, data adı/açıklama/birim) arar. `identify --oem-dir` parça numarası/auto-ident eşleşmesiyle bağlı aracı bulur; `health --oem-dir` JSON + HTML `oem` bölümü ekler.
- **Guided OEM fonksiyonları:** `oem-vehicle <dir> <code> [max]` bağlı ECU dosyalarını, topolojiyi ve 0x31 rutinlerini çıkarır (ör. `X52`: 407 dosya, binlerce istek/rutin; `limit` ile kesilir); rutinler `ImportedTransport` simülatöründe çalıştırılarak test edilir (`function-file` / `run-file`).
- **DTC kaynağı (WP2):** 3-katman resolver (`--dtc-table` marka → aile zinciri → Automotive-9 `--auto9` → OBDex/builtin TR 9.536 (tüm OBDex 9.533 + 3 yerel)). Nissan grubu Automotive-9 `Nissan` sözlüğüne (3.409 kod) sahip; Renault/Dacia/Daimler/Lada için OEM'e özel DTC sözlükleri WP4 deep search konusudur (şu an OBDex/builtin TR kapsaması vardır).
- **Puanlama:** araç başına % = 50 (envanter+OEM katalog+DTC resolver) + 10 (marka paketi: renault/dacia/mercedes) + 35 (ECU dosyası bağlı: 25 dosya + 10 guided/sim). Gerçek araç doğrulaması tüm modeller için %0 (adaptör/araç yok) → donanımsız üst sınır %95; mevcut ağırlıklı ortalama **%90.9**.
- **WP4 Renault/Dacia (2026-12-24):** `oem_renault.rs` 78 model girdisi (23 Tier A + 55 Tier B, 149/149 kod tekil); `oem-renault data/ddt4all all [data/renault]` **23/23 Tier A `ok=true`** (canlı `0x22` + rutin `0x31`, ImportedTransport); CanZE `parse_canze_dir` 4 araç/82 ECU/1.065 alan/3.456 DTC; `oem-renault dtc 33E2 data/renault/canze` → ZOE `LBC_Dtcs.csv`; Tier B 14 unmatched `BLOCKED-USER-SEARCH` (`docs/gaps_renault.md`).
- **WP4 VW Grubu (2026-12-24):** `oem_vag.rs` 36 model (28 Tier A + 8 Tier B, 6 marka); `oem-vag data/vag` 521 `.lbl` (521 parse/7.990 blok), 7 DBC (618 mesaj/7.274 sinyal), 6 Caruspex, 42 diğer; `oem-vag data/vag dtc P0301 data/automotive9` → `Volkswagen: Cylinder 1 Misfire Detected`; `dbc.rs`/`lbl.rs` düzeltmeleri + testler; ECU JSON/ODX 0 → `BLOCKED-USER-SEARCH` (`docs/gaps_vag.md`).
- **WP4 Ford/Mazda (2026-12-24):** `oem_ford.rs` 22 model (12 Tier A + 10 Tier B; Ford 13, Mazda 9); `oem-ford data/ford` → 11 DBC/993 mesaj/7.954 sinyal, 22 OBDb repo/5.016 komut/5.477 sinyal, 9 Caruspex, 7 DTC JSON, 75 diğer (124 dosya/4,03 MiB); `oem-ford data/ford dtc P0301 data/automotive9` → `Ford: Cylinder #1 Misfire Detected`; ECU JSON/ODX 0 → `BLOCKED-USER-SEARCH` (`docs/gaps_ford.md`).
- **WP4 Fiat/Stellantis (2026-12-24):** `oem_stellantis.rs` 50 model (30 Tier A + 20 Tier B; 13 marka); `oem-stellantis data/stellantis` → 555 dosya/14,40 MiB: 9 DBC/273 mesaj/1.200 sinyal, 111 OBDb repo/16.774 komut/28.581 sinyal, 12 Caruspex, 37 DTC JSON, 386 diğer; `oem-stellantis data/stellantis dtc P1172 data/automotive9` → Fiat, AlfaRomeo, Chrysler, GM (4 kayıt); ECU JSON/ODX 0 → `BLOCKED-USER-SEARCH` (`docs/gaps_stellantis.md`).
- **WP4 GM/Opel (2026-12-24):** `oem_gm.rs` 30 model (11 Tier A + 19 Tier B; Opel/Vauxhall/Chevrolet/Cadillac/GMC/Buick); `oem-gm data/gm` → 289 dosya/6,09 MiB: 12 DBC/855 mesaj/6.894 sinyal, 65 OBDb repo/11.209 komut/12.919 sinyal, 8 Caruspex, 6 DTC JSON (6.488 kayıt); `oem-gm data/gm dtc P1172 data/automotive9` → GM; ECU JSON/ODX 0 → `BLOCKED-USER-SEARCH` (`docs/gaps_gm.md`).
- **WP4 Toyota/Lexus/Daihatsu (2026-12-24):** `oem_toyota.rs` 28 model (14 Tier A + 14 Tier B; Toyota 16, Lexus 9, Daihatsu 3); `oem-toyota data/toyota` → 454 dosya/13,95 MiB: 13 DBC/368 mesaj/2.447 sinyal, 92 OBDb repo/17.289 komut/43.356 sinyal, 10 Caruspex, 5 DTC JSON (Prius/RAV4 PID CSV'leri, DTC TSV/TXT); `oem-toyota data/toyota dtc P0301 data/automotive9` → 0 (Automotive-9 sözlüğü yok); ECU JSON/ODX 0 → `BLOCKED-USER-SEARCH` (`docs/gaps_toyota.md`).
- **WP4 Mercedes-Benz/Smart/Maybach (2026-12-24):** `oem_mercedes.rs` 22 model (11 Tier A + 11 Tier B; mercedes-benz 19, smart 1, maybach 2); `oem-mercedes data/ddt4all all data/mercedes` → ddt4all 6/6 proje bağlı (737 atama/724 tekil dosya), **5/5 bağlı model simülatörde doğrulandı** (A-Class W176, C-Class W205, Citan/Citan II, Smart 453, X60B/Andrew), 7 Tier A model fixture yok; `data/mercedes` 221 dosya/1,64 MiB: 1 DBC/16 mesaj/97 sinyal, 48 OBDb repo/699 komut/1.461 sinyal, 3 Caruspex, 4 DTC JSON; `oem-mercedes data/ddt4all dtc P0301 data/automotive9` → 0 (Automotive-9 sözlüğü yok); ECU JSON/ODX 0 → `BLOCKED-USER-SEARCH` (`docs/gaps_mercedes.md`).
- **WP4 BMW/MINI/Rolls-Royce (2026-12-24):** `oem_bmw.rs` 28 model (15 Tier A + 13 Tier B; BMW 19, MINI 5, Rolls-Royce 4); `oem-bmw data/bmw` → 274 dosya/10,89 MiB: 1 DBC/326 mesaj/165 sinyal, 58 OBDb repo/18.144 komut/24.626 sinyal, 8 Caruspex, 8 DTC JSON; `oem-bmw data/bmw dtc P0301 data/automotive9` → BMW 4.781 DTC sözlüğü, "Cylinder 1 Misfire Detected"; ECU JSON/ODX 0 → `BLOCKED-USER-SEARCH` (`docs/gaps_bmw.md`).
- **WP4 Honda/Acura (2026-12-24):** `oem_honda.rs` 26 model (12 Tier A + 14 Tier B; Honda 20, Acura 6); `oem-honda data/honda` → 217 dosya/3,16 MiB: 32 DBC/119 mesaj/684 sinyal, 40 OBDb repo/2.679 komut/5.822 sinyal, 8 Caruspex, 4 DTC JSON; `oem-honda data/honda dtc P1253 data/automotive9` → Honda 365 DTC sözlüğü, "VTEC System Circuit Fault"; ECU JSON/ODX 0 → `BLOCKED-USER-SEARCH` (`docs/gaps_honda.md`).
- **WP4 Mitsubishi (2026-12-24):** `oem_mitsubishi.rs` 18 model (11 Tier A + 7 Tier B); `oem-mitsubishi data/mitsubishi` → 175 dosya/1,78 MiB: 5 DBC/120 mesaj/454 sinyal, 15 OBDb repo/898 komut/2.420 sinyal, 5 Caruspex, 2 DTC JSON; `oem-mitsubishi data/mitsubishi dtc B1000 data/automotive9` → Mitsubishi 3.998 DTC sözlüğü, "Inside temp.sensor performance"; ECU JSON/ODX 0 → `BLOCKED-USER-SEARCH` (`docs/gaps_mitsubishi.md`).
- **WP4 Nissan/Infiniti/Datsun (2026-12-24):** `oem_nissan.rs` 47 model (15 Tier A + 32 Tier B; Nissan 37, Infiniti 7, Datsun 3); `oem-nissan data/ddt4all all data/nissan` → 22 ddt4all kodu → 20 bağlı model (1.208 tekil dosya/1.986 atama), **18/20 bağlı model simülatörde doğrulandı** (Primera/PZ1C routinesiz); 200 dosya/3,22 MiB: 4 DBC/45 mesaj/210 sinyal, 45 OBDb repo/4.896 komut/7.571 sinyal, 5 Caruspex, 7 DTC JSON; `oem-nissan data/ddt4all dtc B1200 data/automotive9` → Nissan 3.409 DTC sözlüğü, "Climate Control Pushbutton Circuit Failure"; ECU JSON/ODX 0 → `BLOCKED-USER-SEARCH` (`docs/gaps_nissan.md`).
- **WP4 Lada/VAZ (2026-12-24):** `oem_lada.rs` 19 model (10 Tier A + 9 Tier B); `oem-lada data/ddt4all all data/lada` → 5/5 ddt4all projesi bağlı (299 atama/208 tekil dosya), **4/5 bağlı model simülatörde doğrulandı** (Vesta, BM Lada XGA, XJN, XJO; Largus yalnız ağ dosyası); `data/lada` 8 dosya/0,23 MiB: 2 DTC JSON (CarLab VAZ 500 tekil kod) + 6 diğer; `oem-lada data/ddt4all dtc P0301 data/automotive9` → 0 (Automotive-9 sözlüğü yok); ECU JSON yalnız ddt4all, ODX 0 → `BLOCKED-USER-SEARCH` (`docs/gaps_lada.md`).
- **WP4 Global #15a (2026-12-24):** `oem_global.rs` 49 model (37 Tier A + 12 Tier B; Subaru 10, Suzuki 10, Volvo 8, Polestar 3, Land Rover 8, Jaguar 5, Tesla 5); `oem-global data/global` → 372 dosya/9,53 MiB: 25 DBC/1.672 mesaj/37.603 sinyal, 72 OBDb repo/7.192 komut/10.540 sinyal, 29 Caruspex, 10 DTC JSON; `oem-global data/global dtc P0301 data/automotive9` → 0 (Automotive-9 sözlüğü yok); ECU JSON/ODX 0 → `BLOCKED-USER-SEARCH` (`docs/gaps_global.md`).
- **WP4 Rising #15b (2026-12-24):** `oem_rising.rs` 46 model (26 Tier A + 20 Tier B; BYD 8, MG 7, Chery 8, Geely 7, GWM 7, Hongqi 5, Rivian 4); `oem-rising data/rising` → 198 dosya/2,77 MiB: 7 DBC/163 mesaj/1.064 sinyal, 34 OBDb repo/1.674 komut/2.596 sinyal, 18 Caruspex, 2 DTC JSON (BYD 934 + MG 150 kayıt); `oem-rising data/rising dtc P0301 data/automotive9` → 0 (Automotive-9 sözlüğü yok); ECU JSON/ODX 0 → `BLOCKED-USER-SEARCH` (`docs/gaps_rising.md`).
- **WP4 EV özel #14 (2026-12-24):** `oem_ev.rs` 11 model (5 Tier A + 6 Tier B; Tata 4, Renault 3, Nissan 4); `oem-ev data/ev` → 90 dosya/2,83 MiB: 6 DBC/181 mesaj/1.147 sinyal, 3 OBDb dosyası/345 komut/676 sinyal/**428 batarya sinyali**, 2 PID CSV/29 satır, 14 Caruspex, 8 DTC JSON; `oem-ev data/ev dtc P0300 data/automotive9` → Nissan 3.409 DTC sözlüğü, "Random/Multiple Cylinder Misfire Detected"; ECU JSON/ODX 0 → `BLOCKED-USER-SEARCH` (`docs/gaps_ev.md`).
- **WP14 — P0 gerçek-bus + fail-closed RealWrite + Web sertleştirme + ELM/K-Line (2026-12-24):** ISO-TP tester Flow Control, yanıt-ID filtreleme + per-id reassembly + stale drain; RealWrite yalnız backup-guard'lı `0x2E` + açık `0x27` (unbacked `0x11/0x28/0x2F/0x31/0x85` bloklu), canlı-VIN yedek + rollback VIN doğrulama, sessiz sim-key fallback kaldırıldı, imported write yolları bloklu; Web `/api/run` token + Origin/Content-Type/loopback, istemci mod yükseltmesi yok, `html_file` `reports/` sınırı; ELM `ATSP3/4/5/6/7/8/9` düzeltmesi + fake-ELM testleri. Suite **732 core + 31 proptest_fuzz + 68 CLI** (+1 ignored); gerçek donanım doğrulaması yoktur (`vehicle_verified:false`).
- **WP13 — Kademeli gerçek modlar + kara kutu + Auto-VIN (2026-12-24):** `SafetyMode` `RealReadOnly` (0x10 01/03 okuma oturumu, 0x10 02 blok) / `RealClearDtc` (`--allow-clear-dtc`, silmeden önce SHA-256 JSON DTC yedeği; UDS 0x14, OBD 04, KWP 0x14, KWP1281 0x05) / `RealWrite` (`--allow-write`, backup_guard + PID 0x42 >=11.8 V ve PID 0x0C == 0 RPM KOEO ön kontrolü); `LoggingTransport` gerçek oturumlarda `sessions/<tarih>_<vin>.jsonl` + `.candump` (VIN sniff/rename, `replay_ecu.py` uyumlu); markasız `auto` Auto-VIN 11-bit/29-bit 500k → 250k/K-Line + 913 WMI + 24.158 şema/398.670 VDS kuralı → marka/model/ECU listesi (CLI + Web Auto butonu + MCP); adapter doctor RealReadOnly 0x10 03 okuma oturumunu da probe eder. Suite **707 core + 31 proptest_fuzz + 62 CLI** (+1 ignored). Gerçek araç/donanım doğrulaması yoktur (`vehicle_verified:false`).
- **WP12 — Üretim hazırlığı + kontrollü crate'ler + yedekleme + adapter doctor (2026-12-24):** Kontrollü bağımlılık politikası (`rusqlite` bundled/FTS5, `serialport` libudev'siz, `aes`/`cmac`/`sha2`, dev `proptest`) ve `Cargo.lock`; `unified_db.rs` (177.963 satır SQLite/FTS5 read-only, P0100 release median ~71 µs; CLI/Web `/api/unified/search`/MCP `unified_search`), `serial.rs` + `kline_hal.rs` (timeout/DTR/RTS/break/10400 baud/list ports, 25 ms fast-init + 5-baud KWP1281), `backup_guard.rs` (zorunlu 0x22 read-before-write, atomik SHA-256 JSON yedek, 0x22 readback, `rollback_from_file`, RealReadOnly sıfır trafik), `adapter_doctor.rs` (STN/vLinker/ELM/clone sınıfları, STP53/29-bit, SGW/SFD tespiti, Türkçe kablo rehberi), `crypto_seedkey.rs` (NIST/RFC AES-CBC/CMAC/SHA-256/HMAC vektörleri) + 31 proptest 0-panic testi; tüm blob'larda `vehicle_verified:false`. Gerçek donanım/araç doğrulaması yoktur. Suite **687 core + 31 proptest_fuzz + 58 CLI** (+1 ignored).
- **WP11 — Araç-öncesi doğrulama + 3 ISO bug + çapraz pipeline (2026-12-24):** `obd.rs` ISO 15765-4 DTC count byte, `doip.rs` Table 24 9/13-byte + `activation_type=0x00` + TCP announcement kaldırma; `fault_sim.rs` 45 test (malformed ISO-TP/NRC/S3/29-bit/`0x7DF`/`RealReadOnly` bypass); `conformance_vectors.rs` Zephyr **18/18 aktif** (2 timeout enjekte saatle), HyundaiSIMK 6/6, SA2 4/4, **IC204 16/16** (`seedkey.rs` portu), EDC15 Lvl41 40/40, EDC15 checksum 12/12 (`edc15.rs`), KWP2000 addressing 4/4 + stale-byte 1/1 + SensorValue tüm satırlar, Marelli/VDO SKC + VdoKeyFinder 3/3 + 244 unlock code + DumpMixedContent 10/10 + FindAndParsePartNumber 5/5 (`vag_cluster.rs`), parser 7/7; `socketcan.rs` küçük çerçevelerde klasik CAN uyumu; `tools/run_cross_tests.py` + `tools/replay_ecu.py` **61 PASS/0 FAIL/0 SKIP** (opsiyonel araçlar kuruluysa); CI Linux 10 marka vcan + 29-bit Fiat + CAN-FD + PTY, Windows TCP loopback. Suite **599 core + 57 CLI** (+1 ignored).
- **WP10 — Fiat TR / seed-key DB / manuels KB / MQB-KW1281 + Unified SQLite (2026-12-24):** 4 Rust modülü (`fiat_tr_extra` 177 UDS PID + 16 PROXI byte + 111 Ducato CAN satırı + 541 Marelli + Suzuki D13A; `seedkey_db` 3.039 UnlockECU + 139 PSA + 235 Beemuu sinyal/213 DTC; `manuals_kb` 110 EDC16 DTC + 39 PQ25 kuralı + 49 rapor/56 kod + 61 SSP; `mqb_kw1281_extra` 528 MDF tanımı + 773 J533 DTC + 121 kw1281test dosyası) ve CLI `fiat-tr|seedkey-db|manuals-kb|mqb-extra`; tüm kayıtlarda `source/license/confidence/vehicle_verified:false`. Python stdlib SQLite/FTS5 indeksi: 177.963 satır (`dtcs` 86.989, `dids_pids` 64.948, `proxi_coding` 3.627, `ecus` 3.729, `seedkey_refs` 2.828, `routines` 4.014, `translations` 10.109, `wmi` 913, `manuals` 127, `can_messages` 82, `sources` 597); güven: imported_unverified 176.139 / multi_source_confirmed 986 / forum_reported 610 / oem_manual 228; 277 test kontrolü, ~0.005–0.05 ms sorgular. Suite **492 core + 57 CLI**.
- **WP9 — Paralel veri entegrasyonu (2026-12-24):** 7 izole modül main'e merge edildi (Delphi 81 marka/75.442 kayıt + 12.864 DTC + 914 WMI `verified:false`; dtc-bulk 94.577→28.492; WiCAN 90 araç/456 PID/1.902 parametre; PyPSADiag 10.052 DTC/54 ECU/1.077 zone/9.889 TR; BMW-Mercedes 9.950 BimmerCode/1.996 PID/23 MS4x/645 W203/1.005 W204 frame; Renault Spring 984 DTC/K9K 885/R5 2.761 PID/DF 61; sheets GMLAN 1.403/Fiesta 40.879/Nissan 1.591/MEB 193). CLI `delphi`, `dtc-bulk`, `wican`, `pypsadiag`, `bmw-extra`, `renault-wp9`, `community-sheets` + read-only MCP whitelist; `dtc_resolver::resolve_with_fallbacks` düşük öncelikli pypsadiag→bimmercode→dtc-bulk. Suite **451 core + 56 CLI**.
- **WP8.5 — EV & çoklu marka (`data/ev`, `data/global`, `data/bmw`, 2026-12-24):** OVMS 44 bileşen/52 kaynak, 1.125 poll satırı (22→1.047, 21→46; fiatedoblo 14, mgev 267, byd_atto3 6, hyundai_ioniq5 29, kianiroev 23, renaultzoe 10, renaultzoe_ph2 334, vweup 56, bmwi3 47) + vwegolf 21 DID; Iternio 20 profil/170 PID/178 veri komutu + 33 araç haritası; opendbc-car 206 dosya/196 py, 31 UDS DID, 1.037 parmak izi, 64 adres, 5.556 firmware literal’i, 41 istek; BimmerJson 6 dosya/174 istek/858 job/68 `0x22` isteği. CLI `oem-ev <dir> ovms|iternio`, `oem-global <dir> opendbc`, `oem-bmw <dir> bimmer`. Suite **385 core + 54 CLI**.
- **WP8.4 — Ford/Mazda CyanLabs AsBuilt + LibreTuner (2026-12-24):** CyanLabs `asbuilt_blocks.json` 55 modül/8.214 blok/333 tekil `7xx-xx-xx` adres (arama + adres lookup); LibreTuner Mazda `codes.xml` 6.665 DTC + 50 tanım JSON (48 `mx5_nc` + 2 `mazdaspeed6`) = 44.867 tablo/26.210 eksen/48 identifier/1 checksum (kod/tablo arama + lookup). CLI `oem-ford <dir> cyanlabs|libretuner [filter] [limit]`. Suite **381 core + 53 CLI**.
- **WP8.3 — Stellantis ek kaynaklar (2026-12-24):** Messer config: `zones.json` 14 modül/614 zone/3.692 alan (8.800 seçenek, 2 seedkey), BSI mapped 26 zone/1.658 parametre/1.593 değer, BSI open 1 platform/6 zone/113 alan, `dtc.json` 3.872 kod; Arduino PSA: 380 `.md` dosya (1 aktüatör/379 DTC), 38 aktüatör komutu + 43.026 DTC satırı; MultiECUScan: 520 araç/7.203 ECU + bayrak/adaptör matrisi; OBDb 112 repo (yeni FIAT-500 65/70, FIAT-500e 43/280, FIAT-Panda 53/58, Opel-Corsa 325/557) + Corsa DID `0xD402` simülatör smoke; ortak `obdb::load_obdb_repo_index`. CLI `oem-stellantis <dir> obdb|config-messer|arduino|multiecuscan`. Suite **379 core + 52 CLI**.
- **WP8.2 — Renault/Dacia OBDb 19 model (2026-12-24):** `oem_renault::load_renault_obdb` `signalsets/v3/default.json` + kök `default.json` tarar: 19 repo/5.252 komut/7.482 sinyal; yeni 9 Türkiye modeli (Megane, Captur, Trafic, Scenic, Twingo, Duster, Sandero, Spring, Dokker) 2.908 komut/3.688 sinyal; CLI `oem-renault <dir> obdb [renault_data_dir] [filter]` + dış özet; simülatör smoke Megane DID `0x0100` / Duster DID `0x3001`. Suite **375 core + 51 CLI**.
- **WP8.1 — VAG yeni kaynaklar (`data/vag/`, 2026-12-24):** `oem_vag`: OBDb 90 repo (52.218 komut/58.373 sinyal) `default.json` taraması + `load_vag_obdb_index`; Ross-Tech 1.096 arıza kodu + 785 prosedür (`load_ross_tech`, arama); topluluk kodlama 4 dosya/7 rehber/62 yazı (69 kayıt); VW-Flash `box_codes.csv` 435, `dtcs.csv` 657, `parameters_22.csv` 53 (48 geçerli adres), 6 `parameters_3e_*.csv`, MCD ODX 2 (`legacy`/`modern`). CLI `oem-vag <dir> obdb|ross-tech|community|flash [filter]`; paylaşımlı `equation::split_csv_line`. Suite **374 core + 51 CLI**.
- **WP7.3 — Stellantis Pacifica/e-CMP + EV Nexon/ZoeWeb/CanZE parser'ları (2026-12-24):** `oem_stellantis`: `parse_pacifica_json`/`load_pacifica_dataset` (48 modül, 35 DID grubu, 960 giriş [347 PID + 613 rutin], 901 adaptasyon, 4.000 DTC metni) ve `parse_ecmp_json`/`load_ecmp_dataset` (11 ECU, 176 DID, 41 live, 6 blok); CLI `pacifica`/`ecmp` modları. `oem_ev`: Nexon TDS20 (8 ECU, 1.181 PID, 1.106 DID, 980+2.756 parametre), ZoeWeb (4 araç, 3.889 DTC, 58.249 alan, 4.860 test satırı), CanZE wrapper (4 araç/82 ECU/1.065 alan/3.456 DTC); CLI `nexon`/`zoeweb`/`canze` modları. `ddt4all_ecu::simulate_read_did` + `ImportedTransport` smoke: Pacifica `0x47E/0x47F`, e-CMP BMS `0x6B4/0x694` DID `0xD410`, Nexon BMS DID `0x3402` yanıtları. Suite **373 core + 50 CLI**.
- **WP7.2 — Torque/Caruspex PID CSV okuyucu + `pid-csv` CLI (2026-12-24):** `equation::TorquePid`, `parse_torque_pid_csv`, `scan_torque_pid_dir`; `pid-csv <file|dir> [filter]` + `pid-csv <file> eval <pid> <bytes>` (`obd-eval` köprüsü) + MCP whitelist. Gerçek smoke: toyota 1.299, hyundai 3.021, stellantis/caruspex 75, ev 29, rising 201, jejusoul 1.947 → **6.572 PID satırı** (0 bozuk dosya); `eval vlt FF` → 20 V (`obd-eval` aynı). Suite **371 core + 48 CLI**.
- **WP7.1 — Yerel DTC JSON birleştirme (2026-12-24):** `automotive9::parse_flexible_json` + `Auto9Db::merge_local_dtc_dir` (`LocalDtcStats`) 6 yerel şemayı tek parser'da çözer; `brand_manufacturers` 15 marka için genişletildi; CLI `load_auto9_for_brand` ile 15 `oem-* dtc` komutu `data/<slug>/dtc` altını Automotive-9 ile birleştirir. Testler `flexible_json_parser_handles_all_local_schemas` (6 şema), `merge_local_dtc_dir_merges_sorted_and_tolerates_bad_files` (gerçek `data/toyota/dtc` smoke: 5/5 dosya, 1.078 ham → 929 yeni kod), `oem_local_dtc_merge_cli`; suite **370 core + 47 CLI**.
- **Goal tur 1 (2026-12-25):** `docs/DATA_INVENTORY_REPORT.md` ara durum **102.779 dosya / 0 skipped / 0 unaccounted / 0 quarantined** (51 deferred, 11 onarım); K-Line `0x81/C1 8F 8F` + echo strip, UDS truncated DTC reddi + UDsoncan/ISO-TP vektörleri; Caruspex 65 CSV / BMW 1.144 6-hex / PyPSADiag metadata / PSA-RE 486 ECU; 7 format real-trace replay + 3 sanitize fixture; cross suite **80/80 PASS** (ELM327 K-Line PTY, RealWrite wire gate, realtrace-corpus); 9 resmi TR kılavuz + 2 OCR şema; clean-checkout CI güvenliği. Suite **903 geçen test** (791 core + 31 proptest + 77 CLI + 3 real_trace + 1 local_dtc; +1 ignored; Goal tur 2'de 935'e yükseldi).
- **Goal round 2 (2026-12-25):** kalan 51 deferred aday kapatıldı: PSA-RE DID/LID/ioctl/routine (20.513 kayıt) + Caruspex tools CSV (79/109/24) + PSA-RE buses/topology (2.943 frame dosyası / 27.664 sinyal / 675 node) + ODX VEHICLE-INFO-SPEC (VW36X); `Jengacat/subaru-dit-defs` GPL-3.0 seçmeli import (59 dosya / 3,65 MB; 5 profil / 1.216 DTC / 3 DBC 77 msaj 460 sinyal); VW TP2.0 codec + retry/RNR/keep-alive (12 birim + 5 CSV vektör testi); Windows J2534 mock DLL + 166 kontrol Linux host self-test + Windows CI smoke (Rust FFI 04.04 ABI düzeltmesi); unified SQLite 204,7 MiB / 203.163 satır (290/290 kontrol), cross pipeline 82/82 (`j2534-mock` dahil). `docs/DATA_INVENTORY_REPORT.md` son: **102.856 dosya / 11.737.745.656 bayt / 0 skipped / 0 unaccounted / 0 quarantined / 0 deferred** (linked 32.732, parsed 5.441, reference 37.788, binary 23.940, read 2.955). Windows CI run **51723886911** tamamen yeşil (MSVC J2534 mock DLL build + `read-vin`/`obd-status --j2534` smoke dahil). Cargo test **935 geçen** (817 core + 31 proptest_fuzz + 77 CLI + 5 tp20_vectors + 3 real_trace + 1 odx_local_file + 1 local_dtc; +1 ignored).
- **WP4 marka sıralı dalga tamamlandı (15/15 grup).** Sonraki adım: mevcut tüm grupların ECU JSON/ODX/PDX + DTC sözlükleri derin eksikleri için kullanıcı deep-search promptları (`BLOCKED-USER-SEARCH`, `docs/gaps_*.md`); donanım sağlanınca gerçek araç doğrulaması (`BLOCKED-HARDWARE`). Testler: **366 core + 46 CLI** yeşil.

## WP15–WP17 güncellemesi (2026-12-25)

- **WP15:** K-Line seri HAL + KWP1281/KWP2000, imported CAN ID override bayrakları (`--request-id/--response-id/--ecu/--ecu-index/--kline`), `--version`, `status/selfcheck`, kullanıcıya özel `0700/0600` session dizini + `sessions list/show/replay`, unified mini fixture ve genişletilmiş cross-test CI.
- **WP16:** Renault Clio IV X98 EMS3140 simülasyon dilimi (`model_slice.rs`, `openlaunch-slice`, provenance/SHA-256); `tools/bench_check.py` runbook + selftest 9/9; gerçek bench **BLOCKED** (donanım yok, `vehicle_verified:false`).
- **WP17:** `docs/DATA_INVENTORY_REPORT.md` tüm `data/` ağacını 7 etiketli defterle belgeliyor (Goal turu 2 sonu **102.856 dosya / 11.737.745.656 bayt, 0 skipped, 0 unaccounted, 0 karantina, 0 deferred**); yerel DTC bağlama 15+ marka/13 dizin + 16 TSV/TXT tablosu + numerik/PSA kodları; `tools/import_psa_re.py` 363 YAML → 7.630 tekil kod + 486 ECU metadata; `health --auto9/--dtc-table` DTC açıklama/kaynak/kademe zenginleştirmesi; `identify --ecu-dir data/ddt4all` recursive + PyPSADiag ECU JSON indeksi; Caruspex/BMW numbers/PyPSADiag metadata/PSA-RE ECU parser'ları; Goal turu 2'de PSA-RE diag/buses/topology, Caruspex tools, ODX VEHICLE-INFO-SPEC, Subaru DIT, TP2.0 ve J2534 mock eklendi; 0 deferred aday; gerçek araç doğrulaması yoktur (`vehicle_verified:false`).
