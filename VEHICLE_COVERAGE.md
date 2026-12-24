# OpenLaunch-TR — Araç Kapsama Listesi ve İlerleme Takibi

**Tarih:** 2026-12-24 · **Kaynak:** `data/ddt4all/projects.json` (lokal) + `data/ddt4all/ecu-json/` + `oem-stats data/ddt4all` (WP3 cache / `.oem-index.cache.json`)
**Plan:** `PLAN.md` §10–§11 (OEM içerik derinliği hedefi ve marka sıralı plan) · **Yürütme kuralı:** Tier A / Tier B marka kapısı — bir markanın Türkiye ana modellerinin (Tier A) deep search + entegrasyon + simülatör/replay doğrulaması + eksik raporu bitmeden o marka tamamlanmış sayılmaz; Tier B eksikleri için 2. tur arama sonrası kullanıcıya deep-search prompt'u verilir.

## Tamamlanma rubriği (100 puan)

| Aşama | Puan | Şu an |
| :--- | :---: | :--- |
| 1. Envanter + CAN/DoIP topolojisi (`projects.json`) | 20 | ✅ 179/179 gerçek araç |
| 2. Lokal ECU tanım dosyası eşleşmesi (`db.json` manifest + dosya adı kodu) | 25 | ✅ 165/179 (Renault Grubu 121/132, Dacia 14/17, Nissan 20/20, Daimler 6/6, Lada 4/4; kalan 14 yeni/EV proje) |
| 3. Marka statik paketi / alias (`renault`, `mercedes`) | 10 | ✅ 155/179 (`renault` 149 + `mercedes` 6) |
| 4. OEM katalog/arama entegrasyonu (`oem-search`, model kataloğu) | 15 | ✅ 179/179 — WP3: `oem-stats`/`oem-search`/`oem-vehicle`, `brands --oem-dir`, `identify --oem-dir`, `health --oem-dir` |
| 5. OEM DTC kaynağı (Automotive-9 / TR resolver) | 15 | ✅ 179/179 — `dtc_source` resolver (WP2): builtin TR 1.313 + OBDex 9.533 + Automotive-9 31.268 (`--auto9`); Nissan OEM sözlüğü Automotive-9'da, diğer marka özel sözlükleri WP4'te |
| 6. Guided fonksiyon/aktüatör simülatör testi | 10 | ✅ 165/179 — bağlı ECU dosyalarından guided OEM rutin çıkarımı (`oem-vehicle`) + `ImportedTransport` simülatör koşu testi |
| 7. Gerçek araç/adaptör doğrulaması | 5 | ⬜ 0 (donanım/araç gerekli; donanımsız üst sınır %95) |

**Ağırlıklı ortalama (179 gerçek araç): %44.3 → %90.9** · Eşleşen araç: **165/179 (%92.2)** (manifest `db.json` + dosya adı token) · WP3 motoru: 185 proje anahtarı / 5.673 ECU dosyası + 5.673 manifest kaydı / 4.137.982 istek / 9.953.323 data / 93.892 rutin / 58.733 autoidents

## Marka özeti

| Marka grubu | Araç | ECU dosya eşleşmesi | Statik paket | Ortalama % | Not |
| :--- | ---: | ---: | :--- | ---: | :--- |
| Renault Grubu | 132 | 121/132 | renault | 92.1% | Renault/Dacia/Alpine/Rsm/Mobilize; `renault` paketi; WP3 katalog+arama+guided + `db.json` manifest; 11 yeni/EV proje eşleşmedi (WP4 deep search) |
| Dacia | 17 | 14/17 | renault | 88.8% | `renault` paketi; WP3 katalog+arama+guided + `db.json` manifest; 3 yeni proje eşleşmedi (NOVA, X1320, X1327) |
| Nissan | 20 | 20/20 | — | 85.0% | `db.json` manifesti tüm 20 modeli bağladı; statik paket yok; WP4 Nissan marka paketi |
| Mercedes-Benz (Daimler) | 6 | 6/6 | mercedes | 95.0% | Smart/Citan/w176/w205 vb.; `mercedes` paketi; `db.json` manifesti tüm 6 modeli bağladı |
| Lada | 4 | 4/4 | — | 85.0% | Statik paket yok; `db.json` manifesti 4 modeli bağladı; WP4 Lada paketi |

**Eğitim/test projeleri (kapsam dışı, 5):** `XCOP_BEFORE_C1A` Contrôle Cop Contrôle COP Before C1A, `XCOP_C1AHS` Contrôle Cop Contrôle COP C1A HS, `XCOP_C1A` Contrôle Cop Contrôle COP C1A, `XPIV_C1AHS` Ddt_Training DDT-Training C1A HS, `XPIV_C1A` Ddt_Training DDT-Training C1A

## Tüm marka grupları — hedef kapsam (ddt4all dışı markalar dahil)

> **Türkiye öncelik sırası:** Renault/Dacia → Volkswagen Grubu → Fiat/Stellantis → Ford → Opel/GM → Hyundai/Kia → Toyota → Mercedes → BMW → Nissan → Honda → diğerleri.
> Baseline `0 model` = ddt4all `projects.json`'da o marka için proje yok; hedefler önce deep search + kaynak importer ile `data/` kataloğuna eklenecek.

| Marka / grup | Şu anki model | Hedef model aileleri | Kaynak adayları (deep search + import) |
| :--- | :--- | :--- | :--- |
| **Volkswagen Grubu:** VW, Audi, Seat, Cupra, Skoda, Porsche, Bentley, Lamborghini | **0** | VW Polo (2001–2025), Golf IV–VIII (1997–2025), Passat B5–B9 (1996–2025), Jetta (2005–2018), Tiguan (2007–2025), T-Roc/Taigo (2017–2025), Caddy/Transporter T5–T7 (2003–2025), ID.3–ID.5 (2020–2025); Audi A3/A4/A6/Q2–Q7 (2000–2025); Skoda Fabia/Octavia/Superb/Kodiaq/Kamiq (2000–2025); Seat/Cupra Ibiza/Leon/Ateca/Formentor (2002–2025); Porsche (2005–2025) | `jazdw/vag-blocks` (gerçek `.lbl`), `ugtuner05-sys/OPEN-Vag`, `baconwaifu/PyVCDS`, `SenseiIssei/Caruspex`, `commaai/opendbc` (`volkswagen`), ODX/PDX + odxtools, public VCDS `.lbl/.clb`, VAG seedkey/özellikle SA2 |
| **Fiat / Stellantis:** Fiat, Alfa Romeo, Lancia, Jeep, Chrysler, Dodge, RAM, Maserati, Peugeot, Citroën, DS, Opel, Vauxhall | **0** (+Opel ayrı) | Fiat Egea/Tipo (2015–2025), Linea (2007–2018), Punto (2005–2018), Doblo (2000–2025), Fiorino (2007–2025), 500/Panda (2007–2025); Alfa Giulietta/Giulia/Tonale (2010–2025); Peugeot 206–208/301/308/2008/3008/5008/Rifter (1998–2025); Citroën C3/C4/C5/C-Elysée/Berlingo (2002–2025); Jeep Renegade/Compass (2014–2025) | Automotive-9 (`Fiat`, `AlfaRomeo`, `Chrysler`), opendbc (`chrysler`, `psa`), `ludwig-v/psa-seedkey-algorithm` (port edildi), alternatif PSA/DiagBox repoları, OBDex |
| **Ford / Mazda** | **0** | Ford Fiesta (2002–2023), Focus Mk2–Mk4 (2004–2025), Mondeo (2007–2022), Kuga (2008–2025), Puma (2019–2025), Courier/Connect/Transit/Tourneo/Ranger (2006–2025); Mazda 3/6/CX-5/CX-30 (2004–2025) | Automotive-9 (`Ford`), opendbc (`ford`, `mazda`), `HaulLogic/obd2-core`, public FORScan/As-Built verileri |
| **GM:** Opel/Vauxhall, Chevrolet, Cadillac, GMC, Buick | **0** | Opel Corsa D/E/F (2006–2025), Astra H/J/K/L (2004–2025), Insignia A/B (2008–2022), Mokka/Crossland/Grandland (2012–2025); Chevrolet Cruze/Aveo/Captiva (2006–2015) | Automotive-9 (`GM`), opendbc (`gm`, `cadillac`) |
| **BMW / MINI / Rolls-Royce** | **0** | BMW 1 Serisi E87/F20/F40 (2004–2025), 3 Serisi E90/F30/G20 (2005–2025), 5 Serisi E60/F10/G30 (2003–2025), X1/X3/X5 (2007–2025), i3/i4/iX (2013–2025); MINI Hatch/Countryman (2007–2025) | `uholeschak/ediabaslib` (GPL-3.0), `radelbro/BimmerDis`, Caruspex, opendbc (`bmw_e9x_e8x.dbc`), ODX/odxtools, Automotive-9 (`BMW`) |
| **Mercedes-Benz / Smart / Maybach** | **6** (ddt4all: Smart/Citan/w176/w205 vb.) | A-Class W176/W177 (2012–2025), B-Class W246/W247, C-Class W204/W205/W206 (2007–2025), E-Class W212/W213 (2009–2025), CLA/GLA/GLB/GLC (2013–2025), Vito/Sprinter/Citan (2010–2025), Smart 453 (2014–2024) | `rnd-ash/openStar`, ediabaslib, ODX/odxtools, ddt4all 6 proje, OBDex |
| **Hyundai / Kia / Genesis** | **0** | Hyundai i10/i20/i30 (2007–2025), Accent/Elantra (2006–2025), Bayon/Kona/Tucson/Santa Fe/IONIQ 5-6 (2015–2025); Kia Rio/Ceed/Stonic/Sportage/Niro/EV6 (2011–2025) | opendbc (`hyundai`), Caruspex, OBDex/TR DTC, public GDS/KDS verileri |
| **Toyota / Lexus / Daihatsu** | **0** | Toyota Yaris (2005–2025), Corolla E150–E210 (2007–2025), C-HR (2016–2025), RAV4 (2006–2025), Auris (2007–2018), Hilux/Proace (2005–2025); Lexus UX/NX/RX (2014–2025) | opendbc (`toyota`), Caruspex, OBDex/TR DTC, public Techstream verileri |
| **Honda / Acura** | **0** | Civic FD/FB/FC/FE (2006–2025), City (2009–2025), Jazz (2008–2025), HR-V/CR-V (2007–2025), Accord (2008–2022) | Automotive-9 (`Honda`), opendbc (`honda`) |
| **Nissan / Infiniti / Datsun** | **20** (ddt4all) | Qashqai J10/J11/J12 (2007–2025), Juke F15/F16 (2010–2025), X-Trail T31/T32/T33 (2007–2025), Micra K12–K14 (2003–2023), Note (2006–2016), Leaf ZE0/ZE1 (2010–2024), Navara D40/D23 (2005–2023) | ddt4all 20 proje, opendbc (`nissan`), Automotive-9 (`Nissan`), Caruspex |
| **Mitsubishi** | **0** | L200/Triton (2006–2025), ASX (2010–2023), Outlander (2007–2024), Eclipse Cross (2017–2025), Space Star (2013–2024) | Automotive-9 (`Mitsubishi`), OBDex, public MUT-III verileri |
| **Renault / Dacia / Alpine / RSM / Mobilize** | **149** (132+17 ddt4all) | **Renault:** Clio II–V (1998–2025), Megane II–IV (2002–2024), Fluence (2009–2016), Symbol/Taliant (2008–2025), Captur I–II (2013–2025), Kadjar (2015–2022), Austral (2022–2025), Talisman (2015–2022), Kangoo II–III (2008–2025), Master II–IV (1998–2025), Trafic II–III (2001–2025), Zoe (2012–2024) · **Dacia:** Duster I–III (2010–2025), Sandero/Logan I–III (2004–2025), Lodgy (2012–2022), Dokker (2012–2021) | ddt4all, OBDb Leaf, CanZE, OBDex/TR DTC, Caruspex |
| **Lada** | **4** (ddt4all) | Vesta (2015–2025), Granta (2011–2025), Largus (2012–2025), Niva (2006–2025), XRAY (2016–2022) | ddt4all 4 proje, public Lada verileri |
| **EV özel:** Tata Nexon EV, Renault Zoe, Nissan Leaf | Zoe (ddt4all), Leaf (OBDb) | Nexon EV (2020–2025), Renault Zoe Ph1/Ph2 (2012–2024), Nissan Leaf ZE0/ZE1 (2010–2024) batarya/SOH/BCM PID'leri | `amethyst8118/NexonEV-ECU-PIDs`, `fesch/CanZE`, OBDb/Nissan-Leaf, ddt4all Zoe/Leaf |
| **Diğer / global:** Subaru, Suzuki, Volvo/Polestar, JLR, Tesla, BYD, MG, Chery/Geely/GWM/Hongqi, Rivian | **0** | Chery Tiggo 7/8 Pro & Omoda 5 (2022–2025), MG ZS/HS/MG4 (2020–2025), BYD Atto 3/Seal/Dolphin (2023–2025), Tesla Model Y/3 (2019–2025), Volvo XC40/XC60/XC90 (2010–2025), Suzuki Vitara/Swift (2015–2025) | opendbc (`subaru`, `tesla`, `byd`, `mg`, `rivian`), Caruspex, ODX, public veriler |

## Derin arama (deep search) protokolü — her eksik model için

1. ddt4all `ecu-json` içinde proje kodu + model adı + ECU adı/parça numarası ile içerik eşleşmesi ara (yalnız dosya adı değil, `ecuname`/`autoidents`/`requests`).
2. Marka/model için dış kaynakları tara: Automotive-9 JSON, OBDex, opendbc, Caruspex, OPEN-Vag/PyVCDS, CanZE, NexonEV, ediabaslib/BimmerDis/openStar, odxtools PDX/ODX, gerçek `.lbl` etiketleri.
3. Bulunan veriyi `data/` altına lokal indir (gitignored); importer + fixture testleri yaz; `oem-search`/`brands` kataloğunda modeli + ECU + istekleri bağla.
4. Guided/actuator/rutin isteklerini sınıflandır, simülatörde test et, DTC kaynağı ile eşle (Automotive-9/TR).
5. Tamamlanma yüzdesini güncelle: her aşama (+20/+25/+10/+15/+15/+10/+5).

## Araç listesi (179 gerçek proje, marka gruplarına göre)

### Renault Grubu (132)

| Kod | Model | CAN | DoIP | ECU dosya | % | Durum / sonraki adım |
| :--- | :--- | ---: | ---: | ---: | ---: | :--- |
| `AS1` | Alpine A110 | 143 | 0 | 26 | 95% | Manifest+ECU bağlı (130 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `DZ110` | Alpine DZ110 | 137 | 5 | 0 | 95% | Manifest+ECU bağlı (92 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `H45` | Rsm Koleos | 143 | 0 | 9 | 95% | Manifest+ECU bağlı (59 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `HFEPH2` | Renault Kadjar Ph2 | 141 | 0 | 24 | 95% | Manifest+ECU bağlı (256 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `HFE` | Renault Kadjar | 141 | 0 | 20 | 95% | Manifest+ECU bağlı (378 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `KJA` | Rsm KJA | 143 | 0 | 0 | 95% | Manifest+ECU bağlı (43 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `RM2B1` | Renault C-EV B1 | 143 | 0 | 0 | 60% | ECU dosyası yok (manifest dışı yeni/EV proje); WP4 deep search + ikinci tur / kullanıcı taraması |
| `RM2H1` | Renault C-EV H1 | 143 | 0 | 0 | 60% | ECU dosyası yok (manifest dışı yeni/EV proje); WP4 deep search + ikinci tur / kullanıcı taraması |
| `RM2L1` | Renault C-EV L1 | 143 | 0 | 0 | 60% | ECU dosyası yok (manifest dışı yeni/EV proje); WP4 deep search + ikinci tur / kullanıcı taraması |
| `U60` | Renault Alaskan Nissan | 143 | 0 | 0 | 95% | Manifest+ECU bağlı (2 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `X06` | Renault Twingo I | 143 | 0 | 10 | 95% | Manifest+ECU bağlı (23 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `X07PH2` | Renault Twingo III Ph2 | 139 | 0 | 69 | 95% | Manifest+ECU bağlı (403 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `X07` | Renault Twingo III | 141 | 0 | 53 | 95% | Manifest+ECU bağlı (341 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `X09` | Renault Twizy | 143 | 0 | 3 | 95% | Manifest+ECU bağlı (12 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `X10PH2` | Renault Zoe C1A-Neo | 137 | 0 | 27 | 95% | Manifest+ECU bağlı (515 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `X10` | Renault Zoe | 143 | 0 | 16 | 95% | Manifest+ECU bağlı (129 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `X1316A` | Alpine ECHO | 138 | 5 | 0 | 95% | Manifest+ECU bağlı (125 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `X1316` | Renault R5 (EV) | 138 | 5 | 0 | 95% | Manifest+ECU bağlı (226 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `X1317` | Renault 4Ever (EV) | 138 | 5 | 0 | 95% | Manifest+ECU bağlı (183 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `X1318` | Renault New Clio | 136 | 5 | 0 | 95% | Manifest+ECU bağlı (44 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `X1322` | Renault Compact EV for Nissan | 138 | 5 | 0 | 95% | Manifest+ECU bağlı (33 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `X1324` | Renault Kaptur III Duster III India | 137 | 5 | 0 | 60% | ECU dosyası yok (manifest dışı yeni/EV proje); WP4 deep search + ikinci tur / kullanıcı taraması |
| `X1325` | Renault Twingo IV | 138 | 4 | 0 | 60% | ECU dosyası yok (manifest dışı yeni/EV proje); WP4 deep search + ikinci tur / kullanıcı taraması |
| `X1326` | Partners Twingo IV | 143 | 4 | 0 | 60% | ECU dosyası yok (manifest dışı yeni/EV proje); WP4 deep search + ikinci tur / kullanıcı taraması |
| `X24` | Renault Mascott | 143 | 0 | 7 | 95% | Manifest+ECU bağlı (13 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `X33` | Renault Wind | 143 | 0 | 2 | 95% | Manifest+ECU bağlı (114 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `X35` | Renault Symbol / Thalia | 143 | 0 | 5 | 95% | Manifest+ECU bağlı (32 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `X38` | Renault Fluence | 143 | 0 | 2 | 95% | Manifest+ECU bağlı (176 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `X43` | Renault Latitude | 143 | 0 | 6 | 95% | Manifest+ECU bağlı (118 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `X44PH2` | Renault Twingo II Ph2 | 143 | 0 | 13 | 95% | Manifest+ECU bağlı (41 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `X44` | Renault Twingo II | 143 | 0 | 13 | 95% | Manifest+ECU bağlı (55 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `X47` | Renault Laguna III Tricorps | 143 | 0 | 1 | 95% | Manifest+ECU bağlı (60 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `X54` | Renault Safrane | 143 | 0 | 0 | 95% | Manifest+ECU bağlı (1 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `X56` | Renault Laguna | 143 | 0 | 5 | 95% | Manifest+ECU bağlı (9 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `X61PH2` | Renault Kangoo II Ph2 | 143 | 0 | 62 | 95% | Manifest+ECU bağlı (254 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `X61` | Renault Kangoo II | 143 | 0 | 57 | 95% | Manifest+ECU bağlı (215 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `X62PH2` | Renault Master III Ph2 | 143 | 0 | 97 | 95% | Manifest+ECU bağlı (364 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `X62` | Renault Master III | 143 | 0 | 92 | 95% | Manifest+ECU bağlı (325 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `X64` | Renault Scenic I | 143 | 0 | 2 | 95% | Manifest+ECU bağlı (45 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `X65` | Renault Clio II | 143 | 0 | 24 | 95% | Manifest+ECU bağlı (65 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `X66` | Renault Avantime | 143 | 0 | 0 | 95% | Manifest+ECU bağlı (12 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `X70PH3` | Renault Master II Ph3 | 143 | 0 | 11 | 95% | Manifest+ECU bağlı (26 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `X70` | Renault Master II | 143 | 0 | 10 | 95% | Manifest+ECU bağlı (21 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `X73PH2` | Renault VelSatis Ph2 | 143 | 0 | 11 | 95% | Manifest+ECU bağlı (45 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `X73` | Renault VelSatis | 143 | 0 | 7 | 95% | Manifest+ECU bağlı (40 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `X74PH2` | Renault Laguna II Ph2 | 143 | 0 | 12 | 95% | Manifest+ECU bağlı (49 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `X74` | Renault Laguna II | 143 | 0 | 6 | 95% | Manifest+ECU bağlı (40 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `X76` | Renault Kangoo | 143 | 0 | 9 | 95% | Manifest+ECU bağlı (49 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `X77PH2` | Renault Modus Ph2 | 143 | 0 | 3 | 95% | Manifest+ECU bağlı (16 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `X77` | Renault Modus | 143 | 0 | 3 | 95% | Manifest+ECU bağlı (52 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `X81PH2` | Renault Espace IV Ph2 | 143 | 0 | 4 | 95% | Manifest+ECU bağlı (48 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `X81PH3` | Renault Espace IV Ph3 | 143 | 0 | 3 | 95% | Manifest+ECU bağlı (16 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `X81PH4` | Renault Espace IV Ph4 | 143 | 0 | 3 | 95% | Manifest+ECU bağlı (16 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `X81` | Renault Espace IV | 143 | 0 | 3 | 95% | Manifest+ECU bağlı (43 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `X82PH2` | Renault Trafic III Ph2 | 135 | 0 | 40 | 95% | Manifest+ECU bağlı (480 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `X82PH3` | Renault Trafic III Ph3 | 142 | 3 | 29 | 95% | Manifest+ECU bağlı (346 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `X82` | Renault Trafic III | 143 | 0 | 29 | 95% | Manifest+ECU bağlı (346 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `X8310` | Renault FlexEVan Sweet500 | 139 | 20 | 0 | 60% | ECU dosyası yok (manifest dışı yeni/EV proje); WP4 deep search + ikinci tur / kullanıcı taraması |
| `X8311` | Renault FlexEVanII Sweet500 | 141 | 16 | 0 | 60% | ECU dosyası yok (manifest dışı yeni/EV proje); WP4 deep search + ikinci tur / kullanıcı taraması |
| `X83PH2` | Renault Trafic II Ph2 | 143 | 0 | 25 | 95% | Manifest+ECU bağlı (56 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `X83PH3` | Renault Trafic II Ph3 | 143 | 0 | 25 | 95% | Manifest+ECU bağlı (58 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `X83` | Renault Trafic II | 143 | 0 | 25 | 95% | Manifest+ECU bağlı (52 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `X84ABSONLY` | Renault Megane II ABS | 143 | 0 | 0 | 95% | Manifest+ECU bağlı (9 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `X84BUGABS` | Renault Megane II noABS | 143 | 0 | 0 | 95% | Manifest+ECU bağlı (39 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `X84PH2` | Renault Megane II Ph2 | 143 | 0 | 35 | 95% | Manifest+ECU bağlı (90 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `X84` | Renault Megane II | 143 | 0 | 29 | 95% | Manifest+ECU bağlı (75 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `X85` | Renault Clio III | 143 | 0 | 24 | 95% | Manifest+ECU bağlı (68 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `X87PH2` | Renault Captur Ph2 | 143 | 0 | 27 | 95% | Manifest+ECU bağlı (222 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `X87` | Renault Captur | 143 | 0 | 23 | 95% | Manifest+ECU bağlı (319 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `X89` | Renault X89 | 143 | 0 | 0 | 60% | ECU dosyası yok (manifest dışı yeni/EV proje); WP4 deep search + ikinci tur / kullanıcı taraması |
| `X91PH2` | Renault Laguna III Ph2 | 143 | 0 | 47 | 95% | Manifest+ECU bağlı (58 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `X91PH3` | Renault Laguna III Ph3 | 143 | 0 | 47 | 95% | Manifest+ECU bağlı (73 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `X91` | Renault Laguna III | 143 | 0 | 47 | 95% | Manifest+ECU bağlı (117 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `X94` | Renault x94 | 143 | 0 | 0 | 95% | Manifest+ECU bağlı (2 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `X95PH2` | Renault Megane III Ph2 | 143 | 0 | 40 | 95% | Manifest+ECU bağlı (127 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `X95` | Renault Megane III | 143 | 0 | 40 | 95% | Manifest+ECU bağlı (177 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `X96` | Renault X96 | 143 | 0 | 0 | 95% | Manifest+ECU bağlı (27 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `X98PH2` | Renault Clio IV Ph2 | 143 | 0 | 28 | 95% | Manifest+ECU bağlı (154 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `X98` | Renault Clio IV | 143 | 0 | 26 | 95% | Manifest+ECU bağlı (233 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `XBA` | Renault Kwid | 142 | 0 | 15 | 95% | Manifest+ECU bağlı (133 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `XBB` | Renault Kwid BR | 141 | 0 | 6 | 95% | Manifest+ECU bağlı (161 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `XBCPH2` | Renault Triber/Kiger Ph2 India | 143 | 0 | 13 | 95% | Manifest+ECU bağlı (164 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `XBC` | Renault Triber/Kiger India | 143 | 0 | 13 | 95% | Manifest+ECU bağlı (164 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `XBGPH2` | Renault Kwid (EV) Sweet400 | 138 | 4 | 34 | 95% | Manifest+ECU bağlı (180 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `XBG` | Renault Kwid (EV) | 142 | 2 | 34 | 95% | Manifest+ECU bağlı (194 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `XCBPH2` | Renault Megane E-Tech (EV) Sweet400 | 136 | 5 | 1 | 95% | Manifest+ECU bağlı (212 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `XCB` | Renault Megane E-Tech (EV) | 136 | 5 | 1 | 95% | Manifest+ECU bağlı (707 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `XCC` | Renault New EV Sweet400 | 142 | 0 | 0 | 95% | Manifest+ECU bağlı (18 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `XCD` | Renault New EV China Sweet400 | 143 | 0 | 0 | 95% | Manifest+ECU bağlı (15 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `XDC` | Renault Master Chine | 143 | 0 | 1 | 95% | Manifest+ECU bağlı (44 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `XDD` | Renault Master IV | 134 | 4 | 0 | 95% | Manifest+ECU bağlı (358 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `XDE` | Renault Master IV DCabin | 134 | 4 | 0 | 95% | Manifest+ECU bağlı (177 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `XDF` | Renault Master IV LATAM | 134 | 4 | 0 | 60% | ECU dosyası yok (manifest dışı yeni/EV proje); WP4 deep search + ikinci tur / kullanıcı taraması |
| `XEF` | Renault Alpine A110 | 143 | 0 | 7 | 95% | Manifest+ECU bağlı (47 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `XFAPH2` | Renault Scenic IV ph2 | 139 | 0 | 3 | 95% | Manifest+ECU bağlı (316 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `XFA` | Renault Scenic IV | 141 | 0 | 3 | 95% | Manifest+ECU bağlı (370 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `XFBPH2` | Renault Megane IV Ph2 | 133 | 0 | 40 | 95% | Manifest+ECU bağlı (950 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `XFB` | Renault Megane IV | 137 | 0 | 29 | 95% | Manifest+ECU bağlı (623 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `XFCPH2` | Renault Espace V Ph2 | 139 | 0 | 2 | 95% | Manifest+ECU bağlı (646 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `XFC` | Renault Espace V | 140 | 0 | 2 | 95% | Manifest+ECU bağlı (363 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `XFDPH2` | Renault Talisman Ph2 | 139 | 0 | 13 | 95% | Manifest+ECU bağlı (612 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `XFD` | Renault Talisman | 141 | 0 | 13 | 95% | Manifest+ECU bağlı (357 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `XFFPH2` | Renault Megane IV Sedan Ph2 | 139 | 0 | 13 | 95% | Manifest+ECU bağlı (343 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `XFF` | Renault Megane IV Sedan | 141 | 0 | 13 | 95% | Manifest+ECU bağlı (395 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `XFG` | Renault xFG | 142 | 0 | 0 | 95% | Manifest+ECU bağlı (145 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `XFI` | Renault C-Hatch China C1A | 142 | 0 | 0 | 95% | Manifest+ECU bağlı (104 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `XFJ` | Renault (x38_Chine) | 142 | 0 | 0 | 95% | Manifest+ECU bağlı (106 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `XFK` | Renault Kangoo III | 134 | 0 | 57 | 95% | Manifest+ECU bağlı (904 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `XHC` | Renault (SUV)Chine | 140 | 3 | 1 | 95% | Manifest+ECU bağlı (332 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `XHNPH2` | Renault Austral/Rafale Ph2 Sweet400 | 134 | 6 | 1 | 95% | Manifest+ECU bağlı (199 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `XHN` | Renault Austral/Rafale | 134 | 6 | 1 | 95% | Manifest+ECU bağlı (800 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `XJAPH2` | Renault Clio C1A Ph2 | 134 | 0 | 27 | 95% | Manifest+ECU bağlı (137 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `XJA` | Renault Clio C1A | 134 | 0 | 27 | 95% | Manifest+ECU bağlı (1137 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `XJBPH2` | Renault Captur II Ph2/Symbioz Sweet400 | 134 | 5 | 13 | 95% | Manifest+ECU bağlı (289 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `XJB` | Renault Captur II C1A | 133 | 3 | 13 | 95% | Manifest+ECU bağlı (1232 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `XJE` | Renault Captur Chine | 140 | 1 | 0 | 95% | Manifest+ECU bağlı (582 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `XJF` | Renault Logan III Renault | 137 | 0 | 1 | 95% | Manifest+ECU bağlı (466 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `XJH` | Renault xJH | 140 | 0 | 0 | 95% | Manifest+ECU bağlı (385 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `XJK` | Renault Docker II | 142 | 0 | 11 | 95% | Manifest+ECU bağlı (308 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `XJLPH2` | Renault Arkana Ph2 | 135 | 0 | 6 | 95% | Manifest+ECU bağlı (76 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `XJL` | Renault Arkana | 137 | 0 | 6 | 95% | Manifest+ECU bağlı (624 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `XJP` | Renault Captur | 143 | 1 | 0 | 95% | Manifest+ECU bağlı (10 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `XP10A` | Renault R5 Turbo 3E | 142 | 3 | 0 | 60% | ECU dosyası yok (manifest dışı yeni/EV proje); WP4 deep search + ikinci tur / kullanıcı taraması |
| `XR210` | Mobilize Twizy II EZ1 | 140 | 6 | 0 | 95% | Manifest+ECU bağlı (73 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `XZGPH2` | Renault Koleos II Ph2 | 143 | 0 | 18 | 95% | Manifest+ECU bağlı (87 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `XZGPH3` | Renault Koleos II Ph3 | 143 | 0 | 18 | 95% | Manifest+ECU bağlı (25 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `XZG` | Renault Koleos II | 141 | 0 | 18 | 95% | Manifest+ECU bağlı (299 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `XZHPH2` | Renault Kadjar CN Ph2 | 142 | 0 | 0 | 95% | Manifest+ECU bağlı (156 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `XZH` | Renault Kadjar CN | 141 | 0 | 0 | 95% | Manifest+ECU bağlı (236 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `XZI` | Renault Kadjar Rus | 143 | 0 | 0 | 95% | Manifest+ECU bağlı (10 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `XZJPH2` | Renault Koleos II - Chine Ph2 | 143 | 0 | 0 | 95% | Manifest+ECU bağlı (27 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `XZJ` | Renault Koleos II - Chine | 142 | 0 | 0 | 95% | Manifest+ECU bağlı (189 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |

### Dacia (17)

| Kod | Model | CAN | DoIP | ECU dosya | % | Durum / sonraki adım |
| :--- | :--- | ---: | ---: | ---: | ---: | :--- |
| `NOVA` | Dacia Nova | 143 | 0 | 0 | 60% | ECU dosyası yok (manifest dışı yeni/EV proje); WP4 deep search + ikinci tur / kullanıcı taraması |
| `X1310` | Dacia Duster II | 134 | 5 | 1 | 95% | Manifest+ECU bağlı (311 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `X1312` | Dacia Kaptur II | 136 | 5 | 0 | 95% | Manifest+ECU bağlı (50 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `X1320` | Dacia C-NEO | 136 | 4 | 0 | 60% | ECU dosyası yok (manifest dışı yeni/EV proje); WP4 deep search + ikinci tur / kullanıcı taraması |
| `X1327` | Dacia Logan / Sandero | 143 | 3 | 0 | 60% | ECU dosyası yok (manifest dışı yeni/EV proje); WP4 deep search + ikinci tur / kullanıcı taraması |
| `X52` | Dacia Logan | 143 | 0 | 36 | 95% | Manifest+ECU bağlı (408 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `X67` | Dacia Docker | 143 | 0 | 19 | 95% | Manifest+ECU bağlı (238 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `X79PH2` | Dacia Duster Ph2 | 143 | 0 | 19 | 95% | Manifest+ECU bağlı (234 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `X79` | Dacia Duster | 143 | 0 | 12 | 95% | Manifest+ECU bağlı (168 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `X90` | Dacia Logan / Sandero | 143 | 0 | 12 | 95% | Manifest+ECU bağlı (72 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `X92` | Dacia Lodgy | 143 | 0 | 20 | 95% | Manifest+ECU bağlı (312 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `XGA` | Dacia BM Lada | 143 | 0 | 2 | 95% | Manifest+ECU bağlı (115 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `XHAPH2` | Dacia Kaptur - Captur Ph2 | 142 | 0 | 18 | 95% | Manifest+ECU bağlı (248 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `XHA` | Dacia Kaptur - Captur | 142 | 0 | 18 | 95% | Manifest+ECU bağlı (304 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `XJC` | Dacia Arkana | 141 | 0 | 0 | 95% | Manifest+ECU bağlı (378 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `XJD` | Dacia Duster Ph3 | 142 | 0 | 6 | 95% | Manifest+ECU bağlı (593 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `XJI` | Dacia Logan III | 134 | 0 | 10 | 95% | Manifest+ECU bağlı (656 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |

### Nissan (20)

| Kod | Model | CAN | DoIP | ECU dosya | % | Durum / sonraki adım |
| :--- | :--- | ---: | ---: | ---: | ---: | :--- |
| `ALMERA` | Nissan Almera | 143 | 0 | 0 | 85% | Manifest+ECU bağlı (16 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `J32V` | Nissan J32V | 143 | 0 | 0 | 85% | Manifest+ECU bağlı (20 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `L21B` | Nissan Note | 143 | 0 | 25 | 85% | Manifest+ECU bağlı (25 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `LZ2A` | Nissan New EV SWEET400 | 142 | 0 | 0 | 85% | Manifest+ECU bağlı (8 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `MARCH` | Nissan March-Micra | 143 | 0 | 0 | 85% | Manifest+ECU bağlı (2 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `P13C` | Nissan Captur II | 141 | 0 | 0 | 85% | Manifest+ECU bağlı (6 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `P32` | Nissan P32 | 141 | 0 | 0 | 85% | Manifest+ECU bağlı (152 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `P33A` | Nissan P33A | 143 | 0 | 21 | 85% | Manifest+ECU bağlı (158 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `P33B` | Nissan P33B | 142 | 0 | 3 | 85% | Manifest+ECU bağlı (191 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `P42Q` | Nissan P42Q | 143 | 0 | 3 | 85% | Manifest+ECU bağlı (101 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `P42R` | Nissan P42R | 143 | 0 | 0 | 85% | Manifest+ECU bağlı (103 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `PRIMERA` | Nissan Primera | 143 | 0 | 0 | 85% | Manifest+ECU bağlı (8 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `PY1B` | Nissan PY1B | 143 | 0 | 7 | 85% | Manifest+ECU bağlı (76 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `PZ1A` | Nissan Leaf | 136 | 4 | 91 | 85% | Manifest+ECU bağlı (418 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `PZ1C` | Nissan PZ1C | 142 | 0 | 0 | 85% | Manifest+ECU bağlı (4 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `X02E` | Nissan Micra | 142 | 0 | 0 | 85% | Manifest+ECU bağlı (209 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `X13A` | Nissan Juke | 140 | 0 | 0 | 85% | Manifest+ECU bağlı (166 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `X21B` | Nissan Note | 142 | 0 | 0 | 85% | Manifest+ECU bağlı (184 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `X60A` | Nissan Navarra | 143 | 0 | 0 | 85% | Manifest+ECU bağlı (40 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `XNN` | Nissan PB1D | 143 | 0 | 1 | 85% | Manifest+ECU bağlı (99 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |

### Mercedes-Benz (Daimler) (6)

| Kod | Model | CAN | DoIP | ECU dosya | % | Durum / sonraki adım |
| :--- | :--- | ---: | ---: | ---: | ---: | :--- |
| `EDISON` | Daimler Smart | 143 | 0 | 11 | 95% | Manifest+ECU bağlı (28 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `VS10` | Daimler Citan | 143 | 0 | 13 | 95% | Manifest+ECU bağlı (19 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `VS11` | Daimler Citan II | 134 | 0 | 0 | 95% | Manifest+ECU bağlı (529 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `W176` | Daimler w176 | 143 | 0 | 0 | 95% | Manifest+ECU bağlı (16 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `W205` | Daimler w205 | 143 | 0 | 0 | 95% | Manifest+ECU bağlı (4 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `X60B` | Daimler Andrew | 144 | 0 | 0 | 95% | Manifest+ECU bağlı (141 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |

### Lada (4)

| Kod | Model | CAN | DoIP | ECU dosya | % | Durum / sonraki adım |
| :--- | :--- | ---: | ---: | ---: | ---: | :--- |
| `RF90` | Lada Largus | 143 | 0 | 0 | 85% | Manifest+ECU bağlı (2 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `XGF` | Lada Vesta | 143 | 0 | 0 | 85% | Manifest+ECU bağlı (13 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `XJN` | Lada XJN | 143 | 0 | 0 | 85% | Manifest+ECU bağlı (79 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `XJO` | Lada XJO | 141 | 0 | 0 | 85% | Manifest+ECU bağlı (90 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |

## Ölçüm notları

- **WP3 OEM motoru (`oem.rs`, 273 core + 30 CLI testi yeşil):** `oem-stats data/ddt4all` 185 proje anahtarı (179 gerçek + 5 eğitim + `All`), **5.673 ECU JSON** (3,69 GB, 0 atlandı; CAN 5.312, KWP2000 224, ISO8 31, protokolsüz 106) + **`db.json` manifesti (5.673 kayıt)**; 5.666 dosyada istek, 4.137.982 request, 9.953.323 data, 93.892 rutin (0x31), 2.752.793 DID okuma (0x22), 58.733 autoidents. İlk çalıştırmada `.oem-index.cache.json` (7,5 MB) ~33 s'de kurulur, sonraki komutlar ~1,1 s (cache hit). `db.json` ECU listesinden ayrı tutulur (ECU tanımı değil, proje manifestidir); fingerprint manifest boyut/mtime'ını da içerir.
- **Araç bağlantısı (`db.json` manifest + dosya adı token):** **165/179 araç** ECU dosyasına bağlı (Renault Grubu 121/132, Dacia 14/17, Nissan 20/20, Daimler 6/6, Lada 4/4); `PH3` gibi manifestte olmayan faz kodları temel koda düşer (`X82PH3`→`x82`). Kalan 14 araç: `NOVA, RM2B1, RM2H1, RM2L1, X1320, X1324, X1325, X1326, X1327, X8310, X8311, X89, XDF, XP10A` (yeni/EV/Çin varyantları; WP4 Renault/Dacia deep search + kullanıcı taraması konusu).
- **Katalog/arama:** `brands --oem-dir data/ddt4all` 179 araçlık kataloğu döndürür (`brand_pack`: renault 149, mercedes 6; grup: renault 132, dacia 17, nissan 20, mercedes 6, lada 4). `oem-search <dir> <query> [--kind] [--project] [--limit]` metadata (araç/ECU/auto-ident/CAN ID/manifest projeleri) + içerik (request adı/kategori/sent bytes/DID/rutin id, data adı/açıklama/birim) arar. `identify --oem-dir` parça numarası/auto-ident eşleşmesiyle bağlı aracı bulur; `health --oem-dir` JSON + HTML `oem` bölümü ekler.
- **Guided OEM fonksiyonları:** `oem-vehicle <dir> <code> [max]` bağlı ECU dosyalarını, topolojiyi ve 0x31 rutinlerini çıkarır (ör. `X52`: 407 dosya, binlerce istek/rutin; `limit` ile kesilir); rutinler `ImportedTransport` simülatöründe çalıştırılarak test edilir (`function-file` / `run-file`).
- **DTC kaynağı (WP2):** 3-katman resolver (`--dtc-table` marka → aile zinciri → Automotive-9 `--auto9` → OBDex/builtin TR 1.313). Nissan grubu Automotive-9 `Nissan` sözlüğüne (3.409 kod) sahip; Renault/Dacia/Daimler/Lada için OEM'e özel DTC sözlükleri WP4 deep search konusudur (şu an OBDex/builtin TR kapsaması vardır).
- **Puanlama:** araç başına % = 50 (envanter+OEM katalog+DTC resolver) + 10 (marka paketi: renault/dacia/mercedes) + 35 (ECU dosyası bağlı: 25 dosya + 10 guided/sim). Gerçek araç doğrulaması tüm modeller için %0 (adaptör/araç yok) → donanımsız üst sınır %95; mevcut ağırlıklı ortalama **%90.9**.
- **Sonraki adım (WP4):** Renault/Dacia öncelikli Tier A modelleri için içerik deep search + dış kaynaklar (CanZE, OBDb, Caruspex, public ddt4all/CLIP arşivleri) + simülatör/replay doğrulaması; ardından VW Grubu (`.lbl`/OPEN-Vag/PyVCDS/Caruspex/opendbc/ODX).
