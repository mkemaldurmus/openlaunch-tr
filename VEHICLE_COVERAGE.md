# OpenLaunch-TR — Araç Kapsama Listesi ve İlerleme Takibi

**Tarih:** 2026-12-24 · **Kaynak:** `data/ddt4all/projects.json` (lokal) + `data/ddt4all/ecu-json/` + `oem-stats data/ddt4all` (WP3 cache / `.oem-index.cache.json`)
**Plan:** `PLAN.md` §10–§11 (OEM içerik derinliği hedefi ve marka sıralı plan) · **Yürütme kuralı:** Tier A / Tier B marka kapısı — bir markanın Türkiye ana modellerinin (Tier A) deep search + entegrasyon + simülatör/replay doğrulaması + eksik raporu bitmeden o marka tamamlanmış sayılmaz; Tier B eksikleri için 2. tur arama sonrası kullanıcıya deep-search prompt'u verilir.

## Tamamlanma rubriği (100 puan)

| Aşama | Puan | Şu an |
| :--- | :---: | :--- |
| 1. Envanter + CAN/DoIP topolojisi (`projects.json`) | 20 | ✅ 179/179 gerçek araç |
| 2. Lokal ECU tanım dosyası eşleşmesi (dosya adı kodu) | 25 | ✅ 112/179 (91 Renault Grubu, 12 Dacia, 7 Nissan, 2 Daimler; derin içerik araması WP4'te) |
| 3. Marka statik paketi / alias (`renault`, `mercedes`) | 10 | ✅ 155/179 (`renault` 149 + `mercedes` 6) |
| 4. OEM katalog/arama entegrasyonu (`oem-search`, model kataloğu) | 15 | ✅ 179/179 — WP3: `oem-stats`/`oem-search`/`oem-vehicle`, `brands --oem-dir`, `identify --oem-dir`, `health --oem-dir` |
| 5. OEM DTC kaynağı (Automotive-9 / TR resolver) | 15 | ✅ 179/179 — `dtc_source` resolver (WP2): builtin TR 1.313 + OBDex 9.533 + Automotive-9 31.268 (`--auto9`); Nissan OEM sözlüğü Automotive-9'da, diğer marka özel sözlükleri WP4'te |
| 6. Guided fonksiyon/aktüatör simülatör testi | 10 | ✅ 112/179 — bağlı ECU dosyalarından guided OEM rutin çıkarımı (`oem-vehicle`) + `ImportedTransport` simülatör koşu testi |
| 7. Gerçek araç/adaptör doğrulaması | 5 | ⬜ 0 (donanım/araç gerekli; donanımsız üst sınır %95) |

**Ağırlıklı ortalama (179 gerçek araç): %44.3 → %80.6** · Eşleşen ECU dosyası: **112/179 (%62.6)** · WP3 motoru: 185 proje anahtarı / 5.674 ECU dosyası / 4.137.982 istek / 9.953.323 data / 93.892 rutin / 58.733 autoidents

## Marka özeti

| Marka grubu | Araç | ECU dosya eşleşmesi | Statik paket | Ortalama % | Not |
| :--- | ---: | ---: | :--- | ---: | :--- |
| Renault Grubu | 132 | 91/132 | renault | 84.1% | Renault/Dacia/Alpine/Rsm/Mobilize; `renault` paketi; WP3 katalog+arama+guided hazır; 41 eşleşmeyen için WP4 deep search |
| Dacia | 17 | 12/17 | renault | 84.7% | `renault` paketi; WP3 katalog+arama+guided hazır; 5 eşleşmeyen için WP4 deep search |
| Nissan | 20 | 7/20 | — | 62.3% | Statik paket yok; WP3 katalog; 13 eşleşmeyen için WP4 deep search + Nissan marka paketi |
| Mercedes-Benz (Daimler) | 6 | 2/6 | mercedes | 71.7% | Smart/Citan/w176/w205 vb.; `mercedes` paketi; WP3 katalog; 4 eşleşmeyen için WP4 deep search |
| Lada | 4 | 0/4 | — | 50.0% | Statik paket yok; WP3 katalog; 4 eşleşmeyen için WP4 deep search |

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
| `AS1` | Alpine A110 | 143 | 0 | 26 | 95% | ECU bağlı (26 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `DZ110` | Alpine DZ110 | 137 | 5 | 0 | 60% | ECU dosyası eşleşmedi; WP4 deep search (içerik/model/parça kodu) + ikinci tur tarama |
| `H45` | Rsm Koleos | 143 | 0 | 9 | 95% | ECU bağlı (9 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `HFEPH2` | Renault Kadjar Ph2 | 141 | 0 | 24 | 95% | ECU bağlı (20 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `HFE` | Renault Kadjar | 141 | 0 | 20 | 95% | ECU bağlı (20 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `KJA` | Rsm KJA | 143 | 0 | 0 | 60% | ECU dosyası eşleşmedi; WP4 deep search (içerik/model/parça kodu) + ikinci tur tarama |
| `RM2B1` | Renault C-EV B1 | 143 | 0 | 0 | 60% | ECU dosyası eşleşmedi; WP4 deep search (içerik/model/parça kodu) + ikinci tur tarama |
| `RM2H1` | Renault C-EV H1 | 143 | 0 | 0 | 60% | ECU dosyası eşleşmedi; WP4 deep search (içerik/model/parça kodu) + ikinci tur tarama |
| `RM2L1` | Renault C-EV L1 | 143 | 0 | 0 | 60% | ECU dosyası eşleşmedi; WP4 deep search (içerik/model/parça kodu) + ikinci tur tarama |
| `U60` | Renault Alaskan Nissan | 143 | 0 | 0 | 60% | ECU dosyası eşleşmedi; WP4 deep search (içerik/model/parça kodu) + ikinci tur tarama |
| `X06` | Renault Twingo I | 143 | 0 | 10 | 95% | ECU bağlı (10 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `X07PH2` | Renault Twingo III Ph2 | 139 | 0 | 69 | 95% | ECU bağlı (53 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `X07` | Renault Twingo III | 141 | 0 | 53 | 95% | ECU bağlı (53 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `X09` | Renault Twizy | 143 | 0 | 3 | 95% | ECU bağlı (3 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `X10PH2` | Renault Zoe C1A-Neo | 137 | 0 | 27 | 95% | ECU bağlı (16 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `X10` | Renault Zoe | 143 | 0 | 16 | 95% | ECU bağlı (16 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `X1316A` | Alpine ECHO | 138 | 5 | 0 | 60% | ECU dosyası eşleşmedi; WP4 deep search (içerik/model/parça kodu) + ikinci tur tarama |
| `X1316` | Renault R5 (EV) | 138 | 5 | 0 | 60% | ECU dosyası eşleşmedi; WP4 deep search (içerik/model/parça kodu) + ikinci tur tarama |
| `X1317` | Renault 4Ever (EV) | 138 | 5 | 0 | 60% | ECU dosyası eşleşmedi; WP4 deep search (içerik/model/parça kodu) + ikinci tur tarama |
| `X1318` | Renault New Clio | 136 | 5 | 0 | 60% | ECU dosyası eşleşmedi; WP4 deep search (içerik/model/parça kodu) + ikinci tur tarama |
| `X1322` | Renault Compact EV for Nissan | 138 | 5 | 0 | 60% | ECU dosyası eşleşmedi; WP4 deep search (içerik/model/parça kodu) + ikinci tur tarama |
| `X1324` | Renault Kaptur III Duster III India | 137 | 5 | 0 | 60% | ECU dosyası eşleşmedi; WP4 deep search (içerik/model/parça kodu) + ikinci tur tarama |
| `X1325` | Renault Twingo IV | 138 | 4 | 0 | 60% | ECU dosyası eşleşmedi; WP4 deep search (içerik/model/parça kodu) + ikinci tur tarama |
| `X1326` | Partners Twingo IV | 143 | 4 | 0 | 60% | ECU dosyası eşleşmedi; WP4 deep search (içerik/model/parça kodu) + ikinci tur tarama |
| `X24` | Renault Mascott | 143 | 0 | 7 | 95% | ECU bağlı (7 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `X33` | Renault Wind | 143 | 0 | 2 | 95% | ECU bağlı (2 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `X35` | Renault Symbol / Thalia | 143 | 0 | 5 | 95% | ECU bağlı (5 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `X38` | Renault Fluence | 143 | 0 | 2 | 95% | ECU bağlı (2 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `X43` | Renault Latitude | 143 | 0 | 6 | 95% | ECU bağlı (6 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `X44PH2` | Renault Twingo II Ph2 | 143 | 0 | 13 | 95% | ECU bağlı (13 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `X44` | Renault Twingo II | 143 | 0 | 13 | 95% | ECU bağlı (13 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `X47` | Renault Laguna III Tricorps | 143 | 0 | 1 | 95% | ECU bağlı (1 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `X54` | Renault Safrane | 143 | 0 | 0 | 60% | ECU dosyası eşleşmedi; WP4 deep search (içerik/model/parça kodu) + ikinci tur tarama |
| `X56` | Renault Laguna | 143 | 0 | 5 | 95% | ECU bağlı (5 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `X61PH2` | Renault Kangoo II Ph2 | 143 | 0 | 62 | 95% | ECU bağlı (57 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `X61` | Renault Kangoo II | 143 | 0 | 57 | 95% | ECU bağlı (57 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `X62PH2` | Renault Master III Ph2 | 143 | 0 | 97 | 95% | ECU bağlı (92 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `X62` | Renault Master III | 143 | 0 | 92 | 95% | ECU bağlı (92 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `X64` | Renault Scenic I | 143 | 0 | 2 | 95% | ECU bağlı (2 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `X65` | Renault Clio II | 143 | 0 | 24 | 95% | ECU bağlı (24 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `X66` | Renault Avantime | 143 | 0 | 0 | 60% | ECU dosyası eşleşmedi; WP4 deep search (içerik/model/parça kodu) + ikinci tur tarama |
| `X70PH3` | Renault Master II Ph3 | 143 | 0 | 11 | 95% | ECU bağlı (10 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `X70` | Renault Master II | 143 | 0 | 10 | 95% | ECU bağlı (10 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `X73PH2` | Renault VelSatis Ph2 | 143 | 0 | 11 | 95% | ECU bağlı (7 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `X73` | Renault VelSatis | 143 | 0 | 7 | 95% | ECU bağlı (7 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `X74PH2` | Renault Laguna II Ph2 | 143 | 0 | 12 | 95% | ECU bağlı (6 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `X74` | Renault Laguna II | 143 | 0 | 6 | 95% | ECU bağlı (6 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `X76` | Renault Kangoo | 143 | 0 | 9 | 95% | ECU bağlı (9 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `X77PH2` | Renault Modus Ph2 | 143 | 0 | 3 | 95% | ECU bağlı (3 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `X77` | Renault Modus | 143 | 0 | 3 | 95% | ECU bağlı (3 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `X81PH2` | Renault Espace IV Ph2 | 143 | 0 | 4 | 95% | ECU bağlı (3 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `X81PH3` | Renault Espace IV Ph3 | 143 | 0 | 3 | 95% | ECU bağlı (3 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `X81PH4` | Renault Espace IV Ph4 | 143 | 0 | 3 | 95% | ECU bağlı (3 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `X81` | Renault Espace IV | 143 | 0 | 3 | 95% | ECU bağlı (3 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `X82PH2` | Renault Trafic III Ph2 | 135 | 0 | 40 | 95% | ECU bağlı (29 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `X82PH3` | Renault Trafic III Ph3 | 142 | 3 | 29 | 95% | ECU bağlı (29 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `X82` | Renault Trafic III | 143 | 0 | 29 | 95% | ECU bağlı (29 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `X8310` | Renault FlexEVan Sweet500 | 139 | 20 | 0 | 60% | ECU dosyası eşleşmedi; WP4 deep search (içerik/model/parça kodu) + ikinci tur tarama |
| `X8311` | Renault FlexEVanII Sweet500 | 141 | 16 | 0 | 60% | ECU dosyası eşleşmedi; WP4 deep search (içerik/model/parça kodu) + ikinci tur tarama |
| `X83PH2` | Renault Trafic II Ph2 | 143 | 0 | 25 | 95% | ECU bağlı (25 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `X83PH3` | Renault Trafic II Ph3 | 143 | 0 | 25 | 95% | ECU bağlı (25 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `X83` | Renault Trafic II | 143 | 0 | 25 | 95% | ECU bağlı (25 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `X84ABSONLY` | Renault Megane II ABS | 143 | 0 | 0 | 60% | ECU dosyası eşleşmedi; WP4 deep search (içerik/model/parça kodu) + ikinci tur tarama |
| `X84BUGABS` | Renault Megane II noABS | 143 | 0 | 0 | 60% | ECU dosyası eşleşmedi; WP4 deep search (içerik/model/parça kodu) + ikinci tur tarama |
| `X84PH2` | Renault Megane II Ph2 | 143 | 0 | 35 | 95% | ECU bağlı (29 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `X84` | Renault Megane II | 143 | 0 | 29 | 95% | ECU bağlı (29 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `X85` | Renault Clio III | 143 | 0 | 24 | 95% | ECU bağlı (24 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `X87PH2` | Renault Captur Ph2 | 143 | 0 | 27 | 95% | ECU bağlı (23 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `X87` | Renault Captur | 143 | 0 | 23 | 95% | ECU bağlı (23 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `X89` | Renault X89 | 143 | 0 | 0 | 60% | ECU dosyası eşleşmedi; WP4 deep search (içerik/model/parça kodu) + ikinci tur tarama |
| `X91PH2` | Renault Laguna III Ph2 | 143 | 0 | 47 | 95% | ECU bağlı (47 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `X91PH3` | Renault Laguna III Ph3 | 143 | 0 | 47 | 95% | ECU bağlı (47 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `X91` | Renault Laguna III | 143 | 0 | 47 | 95% | ECU bağlı (47 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `X94` | Renault x94 | 143 | 0 | 0 | 60% | ECU dosyası eşleşmedi; WP4 deep search (içerik/model/parça kodu) + ikinci tur tarama |
| `X95PH2` | Renault Megane III Ph2 | 143 | 0 | 40 | 95% | ECU bağlı (40 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `X95` | Renault Megane III | 143 | 0 | 40 | 95% | ECU bağlı (40 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `X96` | Renault X96 | 143 | 0 | 0 | 60% | ECU dosyası eşleşmedi; WP4 deep search (içerik/model/parça kodu) + ikinci tur tarama |
| `X98PH2` | Renault Clio IV Ph2 | 143 | 0 | 28 | 95% | ECU bağlı (26 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `X98` | Renault Clio IV | 143 | 0 | 26 | 95% | ECU bağlı (26 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `XBA` | Renault Kwid | 142 | 0 | 15 | 95% | ECU bağlı (15 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `XBB` | Renault Kwid BR | 141 | 0 | 6 | 95% | ECU bağlı (6 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `XBCPH2` | Renault Triber/Kiger Ph2 India | 143 | 0 | 13 | 95% | ECU bağlı (13 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `XBC` | Renault Triber/Kiger India | 143 | 0 | 13 | 95% | ECU bağlı (13 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `XBGPH2` | Renault Kwid (EV) Sweet400 | 138 | 4 | 34 | 95% | ECU bağlı (34 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `XBG` | Renault Kwid (EV) | 142 | 2 | 34 | 95% | ECU bağlı (34 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `XCBPH2` | Renault Megane E-Tech (EV) Sweet400 | 136 | 5 | 1 | 95% | ECU bağlı (1 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `XCB` | Renault Megane E-Tech (EV) | 136 | 5 | 1 | 95% | ECU bağlı (1 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `XCC` | Renault New EV Sweet400 | 142 | 0 | 0 | 60% | ECU dosyası eşleşmedi; WP4 deep search (içerik/model/parça kodu) + ikinci tur tarama |
| `XCD` | Renault New EV China Sweet400 | 143 | 0 | 0 | 60% | ECU dosyası eşleşmedi; WP4 deep search (içerik/model/parça kodu) + ikinci tur tarama |
| `XDC` | Renault Master Chine | 143 | 0 | 1 | 95% | ECU bağlı (1 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `XDD` | Renault Master IV | 134 | 4 | 0 | 60% | ECU dosyası eşleşmedi; WP4 deep search (içerik/model/parça kodu) + ikinci tur tarama |
| `XDE` | Renault Master IV DCabin | 134 | 4 | 0 | 60% | ECU dosyası eşleşmedi; WP4 deep search (içerik/model/parça kodu) + ikinci tur tarama |
| `XDF` | Renault Master IV LATAM | 134 | 4 | 0 | 60% | ECU dosyası eşleşmedi; WP4 deep search (içerik/model/parça kodu) + ikinci tur tarama |
| `XEF` | Renault Alpine A110 | 143 | 0 | 7 | 95% | ECU bağlı (7 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `XFAPH2` | Renault Scenic IV ph2 | 139 | 0 | 3 | 95% | ECU bağlı (3 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `XFA` | Renault Scenic IV | 141 | 0 | 3 | 95% | ECU bağlı (3 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `XFBPH2` | Renault Megane IV Ph2 | 133 | 0 | 40 | 95% | ECU bağlı (29 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `XFB` | Renault Megane IV | 137 | 0 | 29 | 95% | ECU bağlı (29 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `XFCPH2` | Renault Espace V Ph2 | 139 | 0 | 2 | 95% | ECU bağlı (2 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `XFC` | Renault Espace V | 140 | 0 | 2 | 95% | ECU bağlı (2 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `XFDPH2` | Renault Talisman Ph2 | 139 | 0 | 13 | 95% | ECU bağlı (13 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `XFD` | Renault Talisman | 141 | 0 | 13 | 95% | ECU bağlı (13 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `XFFPH2` | Renault Megane IV Sedan Ph2 | 139 | 0 | 13 | 95% | ECU bağlı (13 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `XFF` | Renault Megane IV Sedan | 141 | 0 | 13 | 95% | ECU bağlı (13 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `XFG` | Renault xFG | 142 | 0 | 0 | 60% | ECU dosyası eşleşmedi; WP4 deep search (içerik/model/parça kodu) + ikinci tur tarama |
| `XFI` | Renault C-Hatch China C1A | 142 | 0 | 0 | 60% | ECU dosyası eşleşmedi; WP4 deep search (içerik/model/parça kodu) + ikinci tur tarama |
| `XFJ` | Renault (x38_Chine) | 142 | 0 | 0 | 60% | ECU dosyası eşleşmedi; WP4 deep search (içerik/model/parça kodu) + ikinci tur tarama |
| `XFK` | Renault Kangoo III | 134 | 0 | 57 | 95% | ECU bağlı (57 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `XHC` | Renault (SUV)Chine | 140 | 3 | 1 | 95% | ECU bağlı (1 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `XHNPH2` | Renault Austral/Rafale Ph2 Sweet400 | 134 | 6 | 1 | 95% | ECU bağlı (1 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `XHN` | Renault Austral/Rafale | 134 | 6 | 1 | 95% | ECU bağlı (1 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `XJAPH2` | Renault Clio C1A Ph2 | 134 | 0 | 27 | 95% | ECU bağlı (27 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `XJA` | Renault Clio C1A | 134 | 0 | 27 | 95% | ECU bağlı (27 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `XJBPH2` | Renault Captur II Ph2/Symbioz Sweet400 | 134 | 5 | 13 | 95% | ECU bağlı (13 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `XJB` | Renault Captur II C1A | 133 | 3 | 13 | 95% | ECU bağlı (13 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `XJE` | Renault Captur Chine | 140 | 1 | 0 | 60% | ECU dosyası eşleşmedi; WP4 deep search (içerik/model/parça kodu) + ikinci tur tarama |
| `XJF` | Renault Logan III Renault | 137 | 0 | 1 | 95% | ECU bağlı (1 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `XJH` | Renault xJH | 140 | 0 | 0 | 60% | ECU dosyası eşleşmedi; WP4 deep search (içerik/model/parça kodu) + ikinci tur tarama |
| `XJK` | Renault Docker II | 142 | 0 | 11 | 95% | ECU bağlı (11 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `XJLPH2` | Renault Arkana Ph2 | 135 | 0 | 6 | 95% | ECU bağlı (6 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `XJL` | Renault Arkana | 137 | 0 | 6 | 95% | ECU bağlı (6 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `XJP` | Renault Captur | 143 | 1 | 0 | 60% | ECU dosyası eşleşmedi; WP4 deep search (içerik/model/parça kodu) + ikinci tur tarama |
| `XP10A` | Renault R5 Turbo 3E | 142 | 3 | 0 | 60% | ECU dosyası eşleşmedi; WP4 deep search (içerik/model/parça kodu) + ikinci tur tarama |
| `XR210` | Mobilize Twizy II EZ1 | 140 | 6 | 0 | 60% | ECU dosyası eşleşmedi; WP4 deep search (içerik/model/parça kodu) + ikinci tur tarama |
| `XZGPH2` | Renault Koleos II Ph2 | 143 | 0 | 18 | 95% | ECU bağlı (18 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `XZGPH3` | Renault Koleos II Ph3 | 143 | 0 | 18 | 95% | ECU bağlı (18 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `XZG` | Renault Koleos II | 141 | 0 | 18 | 95% | ECU bağlı (18 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `XZHPH2` | Renault Kadjar CN Ph2 | 142 | 0 | 0 | 60% | ECU dosyası eşleşmedi; WP4 deep search (içerik/model/parça kodu) + ikinci tur tarama |
| `XZH` | Renault Kadjar CN | 141 | 0 | 0 | 60% | ECU dosyası eşleşmedi; WP4 deep search (içerik/model/parça kodu) + ikinci tur tarama |
| `XZI` | Renault Kadjar Rus | 143 | 0 | 0 | 60% | ECU dosyası eşleşmedi; WP4 deep search (içerik/model/parça kodu) + ikinci tur tarama |
| `XZJPH2` | Renault Koleos II - Chine Ph2 | 143 | 0 | 0 | 60% | ECU dosyası eşleşmedi; WP4 deep search (içerik/model/parça kodu) + ikinci tur tarama |
| `XZJ` | Renault Koleos II - Chine | 142 | 0 | 0 | 60% | ECU dosyası eşleşmedi; WP4 deep search (içerik/model/parça kodu) + ikinci tur tarama |

### Dacia (17)

| Kod | Model | CAN | DoIP | ECU dosya | % | Durum / sonraki adım |
| :--- | :--- | ---: | ---: | ---: | ---: | :--- |
| `NOVA` | Dacia Nova | 143 | 0 | 0 | 60% | ECU dosyası eşleşmedi; WP4 deep search (içerik/model/parça kodu) + ikinci tur tarama |
| `X1310` | Dacia Duster II | 134 | 5 | 1 | 95% | ECU bağlı (1 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `X1312` | Dacia Kaptur II | 136 | 5 | 0 | 60% | ECU dosyası eşleşmedi; WP4 deep search (içerik/model/parça kodu) + ikinci tur tarama |
| `X1320` | Dacia C-NEO | 136 | 4 | 0 | 60% | ECU dosyası eşleşmedi; WP4 deep search (içerik/model/parça kodu) + ikinci tur tarama |
| `X1327` | Dacia Logan / Sandero | 143 | 3 | 0 | 60% | ECU dosyası eşleşmedi; WP4 deep search (içerik/model/parça kodu) + ikinci tur tarama |
| `X52` | Dacia Logan | 143 | 0 | 36 | 95% | ECU bağlı (36 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `X67` | Dacia Docker | 143 | 0 | 19 | 95% | ECU bağlı (19 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `X79PH2` | Dacia Duster Ph2 | 143 | 0 | 19 | 95% | ECU bağlı (12 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `X79` | Dacia Duster | 143 | 0 | 12 | 95% | ECU bağlı (12 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `X90` | Dacia Logan / Sandero | 143 | 0 | 12 | 95% | ECU bağlı (12 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `X92` | Dacia Lodgy | 143 | 0 | 20 | 95% | ECU bağlı (20 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `XGA` | Dacia BM Lada | 143 | 0 | 2 | 95% | ECU bağlı (2 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `XHAPH2` | Dacia Kaptur - Captur Ph2 | 142 | 0 | 18 | 95% | ECU bağlı (18 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `XHA` | Dacia Kaptur - Captur | 142 | 0 | 18 | 95% | ECU bağlı (18 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `XJC` | Dacia Arkana | 141 | 0 | 0 | 60% | ECU dosyası eşleşmedi; WP4 deep search (içerik/model/parça kodu) + ikinci tur tarama |
| `XJD` | Dacia Duster Ph3 | 142 | 0 | 6 | 95% | ECU bağlı (6 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `XJI` | Dacia Logan III | 134 | 0 | 10 | 95% | ECU bağlı (10 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |

### Nissan (20)

| Kod | Model | CAN | DoIP | ECU dosya | % | Durum / sonraki adım |
| :--- | :--- | ---: | ---: | ---: | ---: | :--- |
| `ALMERA` | Nissan Almera | 143 | 0 | 0 | 50% | ECU dosyası eşleşmedi; WP4 deep search (içerik/model/parça kodu) + ikinci tur tarama |
| `J32V` | Nissan J32V | 143 | 0 | 0 | 50% | ECU dosyası eşleşmedi; WP4 deep search (içerik/model/parça kodu) + ikinci tur tarama |
| `L21B` | Nissan Note | 143 | 0 | 25 | 85% | ECU bağlı (25 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `LZ2A` | Nissan New EV SWEET400 | 142 | 0 | 0 | 50% | ECU dosyası eşleşmedi; WP4 deep search (içerik/model/parça kodu) + ikinci tur tarama |
| `MARCH` | Nissan March-Micra | 143 | 0 | 0 | 50% | ECU dosyası eşleşmedi; WP4 deep search (içerik/model/parça kodu) + ikinci tur tarama |
| `P13C` | Nissan Captur II | 141 | 0 | 0 | 50% | ECU dosyası eşleşmedi; WP4 deep search (içerik/model/parça kodu) + ikinci tur tarama |
| `P32` | Nissan P32 | 141 | 0 | 0 | 50% | ECU dosyası eşleşmedi; WP4 deep search (içerik/model/parça kodu) + ikinci tur tarama |
| `P33A` | Nissan P33A | 143 | 0 | 21 | 85% | ECU bağlı (21 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `P33B` | Nissan P33B | 142 | 0 | 3 | 85% | ECU bağlı (3 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `P42Q` | Nissan P42Q | 143 | 0 | 3 | 85% | ECU bağlı (3 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `P42R` | Nissan P42R | 143 | 0 | 0 | 50% | ECU dosyası eşleşmedi; WP4 deep search (içerik/model/parça kodu) + ikinci tur tarama |
| `PRIMERA` | Nissan Primera | 143 | 0 | 0 | 50% | ECU dosyası eşleşmedi; WP4 deep search (içerik/model/parça kodu) + ikinci tur tarama |
| `PY1B` | Nissan PY1B | 143 | 0 | 7 | 85% | ECU bağlı (7 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `PZ1A` | Nissan Leaf | 136 | 4 | 91 | 85% | ECU bağlı (91 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `PZ1C` | Nissan PZ1C | 142 | 0 | 0 | 50% | ECU dosyası eşleşmedi; WP4 deep search (içerik/model/parça kodu) + ikinci tur tarama |
| `X02E` | Nissan Micra | 142 | 0 | 0 | 50% | ECU dosyası eşleşmedi; WP4 deep search (içerik/model/parça kodu) + ikinci tur tarama |
| `X13A` | Nissan Juke | 140 | 0 | 0 | 50% | ECU dosyası eşleşmedi; WP4 deep search (içerik/model/parça kodu) + ikinci tur tarama |
| `X21B` | Nissan Note | 142 | 0 | 0 | 50% | ECU dosyası eşleşmedi; WP4 deep search (içerik/model/parça kodu) + ikinci tur tarama |
| `X60A` | Nissan Navarra | 143 | 0 | 0 | 50% | ECU dosyası eşleşmedi; WP4 deep search (içerik/model/parça kodu) + ikinci tur tarama |
| `XNN` | Nissan PB1D | 143 | 0 | 1 | 85% | ECU bağlı (1 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |

### Mercedes-Benz (Daimler) (6)

| Kod | Model | CAN | DoIP | ECU dosya | % | Durum / sonraki adım |
| :--- | :--- | ---: | ---: | ---: | ---: | :--- |
| `EDISON` | Daimler Smart | 143 | 0 | 11 | 95% | ECU bağlı (11 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `VS10` | Daimler Citan | 143 | 0 | 13 | 95% | ECU bağlı (13 dosya); katalog/arama/guided hazır; kalan: WP4 içerik doğrulama + gerçek araç |
| `VS11` | Daimler Citan II | 134 | 0 | 0 | 60% | ECU dosyası eşleşmedi; WP4 deep search (içerik/model/parça kodu) + ikinci tur tarama |
| `W176` | Daimler w176 | 143 | 0 | 0 | 60% | ECU dosyası eşleşmedi; WP4 deep search (içerik/model/parça kodu) + ikinci tur tarama |
| `W205` | Daimler w205 | 143 | 0 | 0 | 60% | ECU dosyası eşleşmedi; WP4 deep search (içerik/model/parça kodu) + ikinci tur tarama |
| `X60B` | Daimler Andrew | 144 | 0 | 0 | 60% | ECU dosyası eşleşmedi; WP4 deep search (içerik/model/parça kodu) + ikinci tur tarama |

### Lada (4)

| Kod | Model | CAN | DoIP | ECU dosya | % | Durum / sonraki adım |
| :--- | :--- | ---: | ---: | ---: | ---: | :--- |
| `RF90` | Lada Largus | 143 | 0 | 0 | 50% | ECU dosyası eşleşmedi; WP4 deep search (içerik/model/parça kodu) + ikinci tur tarama |
| `XGF` | Lada Vesta | 143 | 0 | 0 | 50% | ECU dosyası eşleşmedi; WP4 deep search (içerik/model/parça kodu) + ikinci tur tarama |
| `XJN` | Lada XJN | 143 | 0 | 0 | 50% | ECU dosyası eşleşmedi; WP4 deep search (içerik/model/parça kodu) + ikinci tur tarama |
| `XJO` | Lada XJO | 141 | 0 | 0 | 50% | ECU dosyası eşleşmedi; WP4 deep search (içerik/model/parça kodu) + ikinci tur tarama |

## Ölçüm notları

- **WP3 OEM motoru (`oem.rs`, 272 core + 30 CLI testi yeşil):** `oem-stats data/ddt4all` 185 proje anahtarı (179 gerçek + 5 eğitim + `All`), 5.674 ECU JSON (3,70 GB, 0 atlandı; CAN 5.312, KWP2000 224, ISO8 31, protokolsüz 107), 5.666 dosyada istek, 4.137.982 request, 9.953.323 data, 93.892 rutin (0x31), 2.752.793 DID okuma (0x22), 58.733 autoidents. İlk çalıştırmada `.oem-index.cache.json` (7,3 MB) ~37 s'de kurulur, sonraki komutlar ~1,0 s (cache hit).
- **Araç bağlantısı:** 112/179 araç ECU dosyasına bağlı (Renault Grubu 91/132, Dacia 12/17, Nissan 7/20, Daimler 2/6, Lada 0/4); bağlantı dosya adı token eşleşmesidir (`X79PH2`→`X79`; `PH\d` atılır) + `<Projects>` bildirimleri. 67 araç hâlâ dosyasız (46'sı Renault/Dacia); WP4 derin içerik araması ve dış kaynak importuyla kapatılacak.
- **Katalog/arama:** `brands --oem-dir data/ddt4all` 179 araçlık kataloğu döndürür (`brand_pack`: renault 149, mercedes 6; grup: renault 132, dacia 17, nissan 20, mercedes 6, lada 4). `oem-search <dir> <query> [--kind] [--project] [--limit]` metadata (araç/ECU/auto-ident/CAN ID) + içerik (request adı/kategori/sent bytes/DID/rutin id, data adı/açıklama/birim) arar. `identify --oem-dir` parça numarası/auto-ident eşleşmesiyle bağlı aracı bulur; `health --oem-dir` JSON + HTML `oem` bölümü ekler.
- **Guided OEM fonksiyonları:** `oem-vehicle <dir> <code> [max]` bağlı ECU dosyalarını, topolojiyi ve 0x31 rutinlerini çıkarır (ör. `X52`: 36 dosya, 438 rutin; `limit` ile kesilir); rutinler `ImportedTransport` simülatöründe çalıştırılarak test edilir (`function-file` / `run-file`).
- **DTC kaynağı (WP2):** 3-katman resolver (`--dtc-table` marka → aile zinciri → Automotive-9 `--auto9` → OBDex/builtin TR 1.313). Nissan grubu Automotive-9 `Nissan` sözlüğüne (3.409 kod) sahip; Renault/Dacia/Daimler/Lada için OEM'e özel DTC sözlükleri WP4 deep search konusudur (şu an OBDex/builtin TR kapsaması vardır).
- **Puanlama:** araç başına % = 50 (envanter+OEM katalog+DTC resolver) + 10 (marka paketi: renault/dacia/mercedes) + 35 (ECU dosyası bağlı: 25 dosya + 10 guided/sim). Gerçek araç doğrulaması tüm modeller için %0 (adaptör/araç yok) → donanımsız üst sınır %95; mevcut ağırlıklı ortalama **%80.6**.
- **Sonraki adım (WP4):** Renault/Dacia öncelikli Tier A modelleri için içerik deep search + dış kaynaklar (CanZE, OBDb, Caruspex, public ddt4all/CLIP arşivleri) + simülatör/replay doğrulaması; ardından VW Grubu (`.lbl`/OPEN-Vag/PyVCDS/Caruspex/opendbc/ODX).
