# OpenLaunch-TR — Araç Kapsama Listesi ve İlerleme Takibi

**Tarih:** 2026-12-24 · **Kaynak:** `data/ddt4all/projects.json` (lokal) + `data/ddt4all/ecu-json/` dosya adları
**Plan:** `PLAN.md` §10–§11 (OEM içerik derinliği hedefi ve marka sıralı plan) · **Yürütme kuralı:** Tier A / Tier B marka kapısı — bir markanın Türkiye ana modellerinin (Tier A) deep search + entegrasyon + simülatör/replay doğrulaması + eksik raporu bitmeden o marka tamamlanmış sayılmaz; Tier B eksikleri için 2. tur arama sonrası kullanıcıya deep-search prompt'u verilir.

## Tamamlanma rubriği (100 puan)

| Aşama | Puan | Şu an |
| :--- | :---: | :--- |
| 1. Envanter + CAN/DoIP topolojisi (`projects.json`) | 20 | ✅ 179/179 gerçek araç |
| 2. Lokal ECU tanım dosyası eşleşmesi (dosya adı kodu) | 25 | ✅ 112/179 (derin içerik araması sonraki adım) |
| 3. Marka statik paketi / alias (`renault`, `mercedes`) | 10 | ✅ 155/179 |
| 4. OEM katalog/arama entegrasyonu (`oem-search`, model kataloğu) | 15 | ⬜ 0 (WP3) |
| 5. OEM DTC kaynağı (Automotive-9 / TR resolver) | 15 | ⬜ 0 (WP2) |
| 6. Guided fonksiyon/aktüatör simülatör testi | 10 | ⬜ 0 (WP3) |
| 7. Gerçek araç/adaptör doğrulaması | 5 | ⬜ 0 (donanım gerekli) |

**Ağırlıklı ortalama (179 gerçek araç): %44.3** · Eşleşen ECU dosyası: **112/179 (%62.6)**

## Marka özeti

| Marka grubu | Araç | ECU dosya eşleşmesi | Statik paket | Ortalama % | Not |
| :--- | ---: | ---: | :--- | ---: | :--- |
| Renault Grubu | 132 | 91/132 | renault | 47.2% | Renault/Dacia/Alpine/Rsm/Mobilize; `renault` paketi; ddt4all ana kapsamı |
| Dacia | 17 | 12/17 | renault | 47.6% | `renault` paketi; ddt4all kapsamı |
| Nissan | 20 | 7/20 | — | 28.8% | Statik paket yok; Nissan marka paketi eklenmeli |
| Mercedes-Benz (Daimler) | 6 | 2/6 | mercedes | 38.3% | Smart/Citan/w176/w205 vb.; `mercedes` paketi |
| Lada | 4 | 0/4 | — | 20.0% | Statik paket yok; ddt4all 4 proje |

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
| `AS1` | Alpine A110 | 143 | 0 | 26 | 55% | ECU dosyalarını katalogla eşle; OEM istek/fonksiyonlarını çıkar |
| `DZ110` | Alpine DZ110 | 137 | 5 | 0 | 30% | Deep search: ECU JSON eşleşmesini içerik/model adı/ECU koduyla ara; dış kaynak tara |
| `H45` | Rsm Koleos | 143 | 0 | 9 | 55% | ECU dosyalarını katalogla eşle; OEM istek/fonksiyonlarını çıkar |
| `HFEPH2` | Renault Kadjar Ph2 | 141 | 0 | 24 | 55% | ECU dosyalarını katalogla eşle; OEM istek/fonksiyonlarını çıkar |
| `HFE` | Renault Kadjar | 141 | 0 | 20 | 55% | ECU dosyalarını katalogla eşle; OEM istek/fonksiyonlarını çıkar |
| `KJA` | Rsm KJA | 143 | 0 | 0 | 30% | Deep search: ECU JSON eşleşmesini içerik/model adı/ECU koduyla ara; dış kaynak tara |
| `RM2B1` | Renault C-EV B1 | 143 | 0 | 0 | 30% | Deep search: ECU JSON eşleşmesini içerik/model adı/ECU koduyla ara; dış kaynak tara |
| `RM2H1` | Renault C-EV H1 | 143 | 0 | 0 | 30% | Deep search: ECU JSON eşleşmesini içerik/model adı/ECU koduyla ara; dış kaynak tara |
| `RM2L1` | Renault C-EV L1 | 143 | 0 | 0 | 30% | Deep search: ECU JSON eşleşmesini içerik/model adı/ECU koduyla ara; dış kaynak tara |
| `U60` | Renault Alaskan Nissan | 143 | 0 | 0 | 30% | Deep search: ECU JSON eşleşmesini içerik/model adı/ECU koduyla ara; dış kaynak tara |
| `X06` | Renault Twingo I | 143 | 0 | 10 | 55% | ECU dosyalarını katalogla eşle; OEM istek/fonksiyonlarını çıkar |
| `X07PH2` | Renault Twingo III Ph2 | 139 | 0 | 69 | 55% | ECU dosyalarını katalogla eşle; OEM istek/fonksiyonlarını çıkar |
| `X07` | Renault Twingo III | 141 | 0 | 53 | 55% | ECU dosyalarını katalogla eşle; OEM istek/fonksiyonlarını çıkar |
| `X09` | Renault Twizy | 143 | 0 | 3 | 55% | ECU dosyalarını katalogla eşle; OEM istek/fonksiyonlarını çıkar |
| `X10PH2` | Renault Zoe C1A-Neo | 137 | 0 | 27 | 55% | ECU dosyalarını katalogla eşle; OEM istek/fonksiyonlarını çıkar |
| `X10` | Renault Zoe | 143 | 0 | 16 | 55% | ECU dosyalarını katalogla eşle; OEM istek/fonksiyonlarını çıkar |
| `X1316A` | Alpine ECHO | 138 | 5 | 0 | 30% | Deep search: ECU JSON eşleşmesini içerik/model adı/ECU koduyla ara; dış kaynak tara |
| `X1316` | Renault R5 (EV) | 138 | 5 | 0 | 30% | Deep search: ECU JSON eşleşmesini içerik/model adı/ECU koduyla ara; dış kaynak tara |
| `X1317` | Renault 4Ever (EV) | 138 | 5 | 0 | 30% | Deep search: ECU JSON eşleşmesini içerik/model adı/ECU koduyla ara; dış kaynak tara |
| `X1318` | Renault New Clio | 136 | 5 | 0 | 30% | Deep search: ECU JSON eşleşmesini içerik/model adı/ECU koduyla ara; dış kaynak tara |
| `X1322` | Renault Compact EV for Nissan | 138 | 5 | 0 | 30% | Deep search: ECU JSON eşleşmesini içerik/model adı/ECU koduyla ara; dış kaynak tara |
| `X1324` | Renault Kaptur III Duster III India | 137 | 5 | 0 | 30% | Deep search: ECU JSON eşleşmesini içerik/model adı/ECU koduyla ara; dış kaynak tara |
| `X1325` | Renault Twingo IV | 138 | 4 | 0 | 30% | Deep search: ECU JSON eşleşmesini içerik/model adı/ECU koduyla ara; dış kaynak tara |
| `X1326` | Partners Twingo IV | 143 | 4 | 0 | 30% | Deep search: ECU JSON eşleşmesini içerik/model adı/ECU koduyla ara; dış kaynak tara |
| `X24` | Renault Mascott | 143 | 0 | 7 | 55% | ECU dosyalarını katalogla eşle; OEM istek/fonksiyonlarını çıkar |
| `X33` | Renault Wind | 143 | 0 | 2 | 55% | ECU dosyalarını katalogla eşle; OEM istek/fonksiyonlarını çıkar |
| `X35` | Renault Symbol / Thalia | 143 | 0 | 5 | 55% | ECU dosyalarını katalogla eşle; OEM istek/fonksiyonlarını çıkar |
| `X38` | Renault Fluence | 143 | 0 | 2 | 55% | ECU dosyalarını katalogla eşle; OEM istek/fonksiyonlarını çıkar |
| `X43` | Renault Latitude | 143 | 0 | 6 | 55% | ECU dosyalarını katalogla eşle; OEM istek/fonksiyonlarını çıkar |
| `X44PH2` | Renault Twingo II Ph2 | 143 | 0 | 13 | 55% | ECU dosyalarını katalogla eşle; OEM istek/fonksiyonlarını çıkar |
| `X44` | Renault Twingo II | 143 | 0 | 13 | 55% | ECU dosyalarını katalogla eşle; OEM istek/fonksiyonlarını çıkar |
| `X47` | Renault Laguna III Tricorps | 143 | 0 | 1 | 55% | ECU dosyalarını katalogla eşle; OEM istek/fonksiyonlarını çıkar |
| `X54` | Renault Safrane | 143 | 0 | 0 | 30% | Deep search: ECU JSON eşleşmesini içerik/model adı/ECU koduyla ara; dış kaynak tara |
| `X56` | Renault Laguna | 143 | 0 | 5 | 55% | ECU dosyalarını katalogla eşle; OEM istek/fonksiyonlarını çıkar |
| `X61PH2` | Renault Kangoo II Ph2 | 143 | 0 | 62 | 55% | ECU dosyalarını katalogla eşle; OEM istek/fonksiyonlarını çıkar |
| `X61` | Renault Kangoo II | 143 | 0 | 57 | 55% | ECU dosyalarını katalogla eşle; OEM istek/fonksiyonlarını çıkar |
| `X62PH2` | Renault Master III Ph2 | 143 | 0 | 97 | 55% | ECU dosyalarını katalogla eşle; OEM istek/fonksiyonlarını çıkar |
| `X62` | Renault Master III | 143 | 0 | 92 | 55% | ECU dosyalarını katalogla eşle; OEM istek/fonksiyonlarını çıkar |
| `X64` | Renault Scenic I | 143 | 0 | 2 | 55% | ECU dosyalarını katalogla eşle; OEM istek/fonksiyonlarını çıkar |
| `X65` | Renault Clio II | 143 | 0 | 24 | 55% | ECU dosyalarını katalogla eşle; OEM istek/fonksiyonlarını çıkar |
| `X66` | Renault Avantime | 143 | 0 | 0 | 30% | Deep search: ECU JSON eşleşmesini içerik/model adı/ECU koduyla ara; dış kaynak tara |
| `X70PH3` | Renault Master II Ph3 | 143 | 0 | 11 | 55% | ECU dosyalarını katalogla eşle; OEM istek/fonksiyonlarını çıkar |
| `X70` | Renault Master II | 143 | 0 | 10 | 55% | ECU dosyalarını katalogla eşle; OEM istek/fonksiyonlarını çıkar |
| `X73PH2` | Renault VelSatis Ph2 | 143 | 0 | 11 | 55% | ECU dosyalarını katalogla eşle; OEM istek/fonksiyonlarını çıkar |
| `X73` | Renault VelSatis | 143 | 0 | 7 | 55% | ECU dosyalarını katalogla eşle; OEM istek/fonksiyonlarını çıkar |
| `X74PH2` | Renault Laguna II Ph2 | 143 | 0 | 12 | 55% | ECU dosyalarını katalogla eşle; OEM istek/fonksiyonlarını çıkar |
| `X74` | Renault Laguna II | 143 | 0 | 6 | 55% | ECU dosyalarını katalogla eşle; OEM istek/fonksiyonlarını çıkar |
| `X76` | Renault Kangoo | 143 | 0 | 9 | 55% | ECU dosyalarını katalogla eşle; OEM istek/fonksiyonlarını çıkar |
| `X77PH2` | Renault Modus Ph2 | 143 | 0 | 3 | 55% | ECU dosyalarını katalogla eşle; OEM istek/fonksiyonlarını çıkar |
| `X77` | Renault Modus | 143 | 0 | 3 | 55% | ECU dosyalarını katalogla eşle; OEM istek/fonksiyonlarını çıkar |
| `X81PH2` | Renault Espace IV Ph2 | 143 | 0 | 4 | 55% | ECU dosyalarını katalogla eşle; OEM istek/fonksiyonlarını çıkar |
| `X81PH3` | Renault Espace IV Ph3 | 143 | 0 | 3 | 55% | ECU dosyalarını katalogla eşle; OEM istek/fonksiyonlarını çıkar |
| `X81PH4` | Renault Espace IV Ph4 | 143 | 0 | 3 | 55% | ECU dosyalarını katalogla eşle; OEM istek/fonksiyonlarını çıkar |
| `X81` | Renault Espace IV | 143 | 0 | 3 | 55% | ECU dosyalarını katalogla eşle; OEM istek/fonksiyonlarını çıkar |
| `X82PH2` | Renault Trafic III Ph2 | 135 | 0 | 40 | 55% | ECU dosyalarını katalogla eşle; OEM istek/fonksiyonlarını çıkar |
| `X82PH3` | Renault Trafic III Ph3 | 142 | 3 | 29 | 55% | ECU dosyalarını katalogla eşle; OEM istek/fonksiyonlarını çıkar |
| `X82` | Renault Trafic III | 143 | 0 | 29 | 55% | ECU dosyalarını katalogla eşle; OEM istek/fonksiyonlarını çıkar |
| `X8310` | Renault FlexEVan Sweet500 | 139 | 20 | 0 | 30% | Deep search: ECU JSON eşleşmesini içerik/model adı/ECU koduyla ara; dış kaynak tara |
| `X8311` | Renault FlexEVanII Sweet500 | 141 | 16 | 0 | 30% | Deep search: ECU JSON eşleşmesini içerik/model adı/ECU koduyla ara; dış kaynak tara |
| `X83PH2` | Renault Trafic II Ph2 | 143 | 0 | 25 | 55% | ECU dosyalarını katalogla eşle; OEM istek/fonksiyonlarını çıkar |
| `X83PH3` | Renault Trafic II Ph3 | 143 | 0 | 25 | 55% | ECU dosyalarını katalogla eşle; OEM istek/fonksiyonlarını çıkar |
| `X83` | Renault Trafic II | 143 | 0 | 25 | 55% | ECU dosyalarını katalogla eşle; OEM istek/fonksiyonlarını çıkar |
| `X84ABSONLY` | Renault Megane II ABS | 143 | 0 | 0 | 30% | Deep search: ECU JSON eşleşmesini içerik/model adı/ECU koduyla ara; dış kaynak tara |
| `X84BUGABS` | Renault Megane II noABS | 143 | 0 | 0 | 30% | Deep search: ECU JSON eşleşmesini içerik/model adı/ECU koduyla ara; dış kaynak tara |
| `X84PH2` | Renault Megane II Ph2 | 143 | 0 | 35 | 55% | ECU dosyalarını katalogla eşle; OEM istek/fonksiyonlarını çıkar |
| `X84` | Renault Megane II | 143 | 0 | 29 | 55% | ECU dosyalarını katalogla eşle; OEM istek/fonksiyonlarını çıkar |
| `X85` | Renault Clio III | 143 | 0 | 24 | 55% | ECU dosyalarını katalogla eşle; OEM istek/fonksiyonlarını çıkar |
| `X87PH2` | Renault Captur Ph2 | 143 | 0 | 27 | 55% | ECU dosyalarını katalogla eşle; OEM istek/fonksiyonlarını çıkar |
| `X87` | Renault Captur | 143 | 0 | 23 | 55% | ECU dosyalarını katalogla eşle; OEM istek/fonksiyonlarını çıkar |
| `X89` | Renault X89 | 143 | 0 | 0 | 30% | Deep search: ECU JSON eşleşmesini içerik/model adı/ECU koduyla ara; dış kaynak tara |
| `X91PH2` | Renault Laguna III Ph2 | 143 | 0 | 47 | 55% | ECU dosyalarını katalogla eşle; OEM istek/fonksiyonlarını çıkar |
| `X91PH3` | Renault Laguna III Ph3 | 143 | 0 | 47 | 55% | ECU dosyalarını katalogla eşle; OEM istek/fonksiyonlarını çıkar |
| `X91` | Renault Laguna III | 143 | 0 | 47 | 55% | ECU dosyalarını katalogla eşle; OEM istek/fonksiyonlarını çıkar |
| `X94` | Renault x94 | 143 | 0 | 0 | 30% | Deep search: ECU JSON eşleşmesini içerik/model adı/ECU koduyla ara; dış kaynak tara |
| `X95PH2` | Renault Megane III Ph2 | 143 | 0 | 40 | 55% | ECU dosyalarını katalogla eşle; OEM istek/fonksiyonlarını çıkar |
| `X95` | Renault Megane III | 143 | 0 | 40 | 55% | ECU dosyalarını katalogla eşle; OEM istek/fonksiyonlarını çıkar |
| `X96` | Renault X96 | 143 | 0 | 0 | 30% | Deep search: ECU JSON eşleşmesini içerik/model adı/ECU koduyla ara; dış kaynak tara |
| `X98PH2` | Renault Clio IV Ph2 | 143 | 0 | 28 | 55% | ECU dosyalarını katalogla eşle; OEM istek/fonksiyonlarını çıkar |
| `X98` | Renault Clio IV | 143 | 0 | 26 | 55% | ECU dosyalarını katalogla eşle; OEM istek/fonksiyonlarını çıkar |
| `XBA` | Renault Kwid | 142 | 0 | 15 | 55% | ECU dosyalarını katalogla eşle; OEM istek/fonksiyonlarını çıkar |
| `XBB` | Renault Kwid BR | 141 | 0 | 6 | 55% | ECU dosyalarını katalogla eşle; OEM istek/fonksiyonlarını çıkar |
| `XBCPH2` | Renault Triber/Kiger Ph2 India | 143 | 0 | 13 | 55% | ECU dosyalarını katalogla eşle; OEM istek/fonksiyonlarını çıkar |
| `XBC` | Renault Triber/Kiger India | 143 | 0 | 13 | 55% | ECU dosyalarını katalogla eşle; OEM istek/fonksiyonlarını çıkar |
| `XBGPH2` | Renault Kwid (EV) Sweet400 | 138 | 4 | 34 | 55% | ECU dosyalarını katalogla eşle; OEM istek/fonksiyonlarını çıkar |
| `XBG` | Renault Kwid (EV) | 142 | 2 | 34 | 55% | ECU dosyalarını katalogla eşle; OEM istek/fonksiyonlarını çıkar |
| `XCBPH2` | Renault Megane E-Tech (EV) Sweet400 | 136 | 5 | 1 | 55% | ECU dosyalarını katalogla eşle; OEM istek/fonksiyonlarını çıkar |
| `XCB` | Renault Megane E-Tech (EV) | 136 | 5 | 1 | 55% | ECU dosyalarını katalogla eşle; OEM istek/fonksiyonlarını çıkar |
| `XCC` | Renault New EV Sweet400 | 142 | 0 | 0 | 30% | Deep search: ECU JSON eşleşmesini içerik/model adı/ECU koduyla ara; dış kaynak tara |
| `XCD` | Renault New EV China Sweet400 | 143 | 0 | 0 | 30% | Deep search: ECU JSON eşleşmesini içerik/model adı/ECU koduyla ara; dış kaynak tara |
| `XDC` | Renault Master Chine | 143 | 0 | 1 | 55% | ECU dosyalarını katalogla eşle; OEM istek/fonksiyonlarını çıkar |
| `XDD` | Renault Master IV | 134 | 4 | 0 | 30% | Deep search: ECU JSON eşleşmesini içerik/model adı/ECU koduyla ara; dış kaynak tara |
| `XDE` | Renault Master IV DCabin | 134 | 4 | 0 | 30% | Deep search: ECU JSON eşleşmesini içerik/model adı/ECU koduyla ara; dış kaynak tara |
| `XDF` | Renault Master IV LATAM | 134 | 4 | 0 | 30% | Deep search: ECU JSON eşleşmesini içerik/model adı/ECU koduyla ara; dış kaynak tara |
| `XEF` | Renault Alpine A110 | 143 | 0 | 7 | 55% | ECU dosyalarını katalogla eşle; OEM istek/fonksiyonlarını çıkar |
| `XFAPH2` | Renault Scenic IV ph2 | 139 | 0 | 3 | 55% | ECU dosyalarını katalogla eşle; OEM istek/fonksiyonlarını çıkar |
| `XFA` | Renault Scenic IV | 141 | 0 | 3 | 55% | ECU dosyalarını katalogla eşle; OEM istek/fonksiyonlarını çıkar |
| `XFBPH2` | Renault Megane IV Ph2 | 133 | 0 | 40 | 55% | ECU dosyalarını katalogla eşle; OEM istek/fonksiyonlarını çıkar |
| `XFB` | Renault Megane IV | 137 | 0 | 29 | 55% | ECU dosyalarını katalogla eşle; OEM istek/fonksiyonlarını çıkar |
| `XFCPH2` | Renault Espace V Ph2 | 139 | 0 | 2 | 55% | ECU dosyalarını katalogla eşle; OEM istek/fonksiyonlarını çıkar |
| `XFC` | Renault Espace V | 140 | 0 | 2 | 55% | ECU dosyalarını katalogla eşle; OEM istek/fonksiyonlarını çıkar |
| `XFDPH2` | Renault Talisman Ph2 | 139 | 0 | 13 | 55% | ECU dosyalarını katalogla eşle; OEM istek/fonksiyonlarını çıkar |
| `XFD` | Renault Talisman | 141 | 0 | 13 | 55% | ECU dosyalarını katalogla eşle; OEM istek/fonksiyonlarını çıkar |
| `XFFPH2` | Renault Megane IV Sedan Ph2 | 139 | 0 | 13 | 55% | ECU dosyalarını katalogla eşle; OEM istek/fonksiyonlarını çıkar |
| `XFF` | Renault Megane IV Sedan | 141 | 0 | 13 | 55% | ECU dosyalarını katalogla eşle; OEM istek/fonksiyonlarını çıkar |
| `XFG` | Renault xFG | 142 | 0 | 0 | 30% | Deep search: ECU JSON eşleşmesini içerik/model adı/ECU koduyla ara; dış kaynak tara |
| `XFI` | Renault C-Hatch China C1A | 142 | 0 | 0 | 30% | Deep search: ECU JSON eşleşmesini içerik/model adı/ECU koduyla ara; dış kaynak tara |
| `XFJ` | Renault (x38_Chine) | 142 | 0 | 0 | 30% | Deep search: ECU JSON eşleşmesini içerik/model adı/ECU koduyla ara; dış kaynak tara |
| `XFK` | Renault Kangoo III | 134 | 0 | 57 | 55% | ECU dosyalarını katalogla eşle; OEM istek/fonksiyonlarını çıkar |
| `XHC` | Renault (SUV)Chine | 140 | 3 | 1 | 55% | ECU dosyalarını katalogla eşle; OEM istek/fonksiyonlarını çıkar |
| `XHNPH2` | Renault Austral/Rafale Ph2 Sweet400 | 134 | 6 | 1 | 55% | ECU dosyalarını katalogla eşle; OEM istek/fonksiyonlarını çıkar |
| `XHN` | Renault Austral/Rafale | 134 | 6 | 1 | 55% | ECU dosyalarını katalogla eşle; OEM istek/fonksiyonlarını çıkar |
| `XJAPH2` | Renault Clio C1A Ph2 | 134 | 0 | 27 | 55% | ECU dosyalarını katalogla eşle; OEM istek/fonksiyonlarını çıkar |
| `XJA` | Renault Clio C1A | 134 | 0 | 27 | 55% | ECU dosyalarını katalogla eşle; OEM istek/fonksiyonlarını çıkar |
| `XJBPH2` | Renault Captur II Ph2/Symbioz Sweet400 | 134 | 5 | 13 | 55% | ECU dosyalarını katalogla eşle; OEM istek/fonksiyonlarını çıkar |
| `XJB` | Renault Captur II C1A | 133 | 3 | 13 | 55% | ECU dosyalarını katalogla eşle; OEM istek/fonksiyonlarını çıkar |
| `XJE` | Renault Captur Chine | 140 | 1 | 0 | 30% | Deep search: ECU JSON eşleşmesini içerik/model adı/ECU koduyla ara; dış kaynak tara |
| `XJF` | Renault Logan III Renault | 137 | 0 | 1 | 55% | ECU dosyalarını katalogla eşle; OEM istek/fonksiyonlarını çıkar |
| `XJH` | Renault xJH | 140 | 0 | 0 | 30% | Deep search: ECU JSON eşleşmesini içerik/model adı/ECU koduyla ara; dış kaynak tara |
| `XJK` | Renault Docker II | 142 | 0 | 11 | 55% | ECU dosyalarını katalogla eşle; OEM istek/fonksiyonlarını çıkar |
| `XJLPH2` | Renault Arkana Ph2 | 135 | 0 | 6 | 55% | ECU dosyalarını katalogla eşle; OEM istek/fonksiyonlarını çıkar |
| `XJL` | Renault Arkana | 137 | 0 | 6 | 55% | ECU dosyalarını katalogla eşle; OEM istek/fonksiyonlarını çıkar |
| `XJP` | Renault Captur | 143 | 1 | 0 | 30% | Deep search: ECU JSON eşleşmesini içerik/model adı/ECU koduyla ara; dış kaynak tara |
| `XP10A` | Renault R5 Turbo 3E | 142 | 3 | 0 | 30% | Deep search: ECU JSON eşleşmesini içerik/model adı/ECU koduyla ara; dış kaynak tara |
| `XR210` | Mobilize Twizy II EZ1 | 140 | 6 | 0 | 30% | Deep search: ECU JSON eşleşmesini içerik/model adı/ECU koduyla ara; dış kaynak tara |
| `XZGPH2` | Renault Koleos II Ph2 | 143 | 0 | 18 | 55% | ECU dosyalarını katalogla eşle; OEM istek/fonksiyonlarını çıkar |
| `XZGPH3` | Renault Koleos II Ph3 | 143 | 0 | 18 | 55% | ECU dosyalarını katalogla eşle; OEM istek/fonksiyonlarını çıkar |
| `XZG` | Renault Koleos II | 141 | 0 | 18 | 55% | ECU dosyalarını katalogla eşle; OEM istek/fonksiyonlarını çıkar |
| `XZHPH2` | Renault Kadjar CN Ph2 | 142 | 0 | 0 | 30% | Deep search: ECU JSON eşleşmesini içerik/model adı/ECU koduyla ara; dış kaynak tara |
| `XZH` | Renault Kadjar CN | 141 | 0 | 0 | 30% | Deep search: ECU JSON eşleşmesini içerik/model adı/ECU koduyla ara; dış kaynak tara |
| `XZI` | Renault Kadjar Rus | 143 | 0 | 0 | 30% | Deep search: ECU JSON eşleşmesini içerik/model adı/ECU koduyla ara; dış kaynak tara |
| `XZJPH2` | Renault Koleos II - Chine Ph2 | 143 | 0 | 0 | 30% | Deep search: ECU JSON eşleşmesini içerik/model adı/ECU koduyla ara; dış kaynak tara |
| `XZJ` | Renault Koleos II - Chine | 142 | 0 | 0 | 30% | Deep search: ECU JSON eşleşmesini içerik/model adı/ECU koduyla ara; dış kaynak tara |

### Dacia (17)

| Kod | Model | CAN | DoIP | ECU dosya | % | Durum / sonraki adım |
| :--- | :--- | ---: | ---: | ---: | ---: | :--- |
| `NOVA` | Dacia Nova | 143 | 0 | 0 | 30% | Deep search: ECU JSON eşleşmesini içerik/model adı/ECU koduyla ara; dış kaynak tara |
| `X1310` | Dacia Duster II | 134 | 5 | 1 | 55% | ECU dosyalarını katalogla eşle; OEM istek/fonksiyonlarını çıkar |
| `X1312` | Dacia Kaptur II | 136 | 5 | 0 | 30% | Deep search: ECU JSON eşleşmesini içerik/model adı/ECU koduyla ara; dış kaynak tara |
| `X1320` | Dacia C-NEO | 136 | 4 | 0 | 30% | Deep search: ECU JSON eşleşmesini içerik/model adı/ECU koduyla ara; dış kaynak tara |
| `X1327` | Dacia Logan / Sandero | 143 | 3 | 0 | 30% | Deep search: ECU JSON eşleşmesini içerik/model adı/ECU koduyla ara; dış kaynak tara |
| `X52` | Dacia Logan | 143 | 0 | 36 | 55% | ECU dosyalarını katalogla eşle; OEM istek/fonksiyonlarını çıkar |
| `X67` | Dacia Docker | 143 | 0 | 19 | 55% | ECU dosyalarını katalogla eşle; OEM istek/fonksiyonlarını çıkar |
| `X79PH2` | Dacia Duster Ph2 | 143 | 0 | 19 | 55% | ECU dosyalarını katalogla eşle; OEM istek/fonksiyonlarını çıkar |
| `X79` | Dacia Duster | 143 | 0 | 12 | 55% | ECU dosyalarını katalogla eşle; OEM istek/fonksiyonlarını çıkar |
| `X90` | Dacia Logan / Sandero | 143 | 0 | 12 | 55% | ECU dosyalarını katalogla eşle; OEM istek/fonksiyonlarını çıkar |
| `X92` | Dacia Lodgy | 143 | 0 | 20 | 55% | ECU dosyalarını katalogla eşle; OEM istek/fonksiyonlarını çıkar |
| `XGA` | Dacia BM Lada | 143 | 0 | 2 | 55% | ECU dosyalarını katalogla eşle; OEM istek/fonksiyonlarını çıkar |
| `XHAPH2` | Dacia Kaptur - Captur Ph2 | 142 | 0 | 18 | 55% | ECU dosyalarını katalogla eşle; OEM istek/fonksiyonlarını çıkar |
| `XHA` | Dacia Kaptur - Captur | 142 | 0 | 18 | 55% | ECU dosyalarını katalogla eşle; OEM istek/fonksiyonlarını çıkar |
| `XJC` | Dacia Arkana | 141 | 0 | 0 | 30% | Deep search: ECU JSON eşleşmesini içerik/model adı/ECU koduyla ara; dış kaynak tara |
| `XJD` | Dacia Duster Ph3 | 142 | 0 | 6 | 55% | ECU dosyalarını katalogla eşle; OEM istek/fonksiyonlarını çıkar |
| `XJI` | Dacia Logan III | 134 | 0 | 10 | 55% | ECU dosyalarını katalogla eşle; OEM istek/fonksiyonlarını çıkar |

### Nissan (20)

| Kod | Model | CAN | DoIP | ECU dosya | % | Durum / sonraki adım |
| :--- | :--- | ---: | ---: | ---: | ---: | :--- |
| `ALMERA` | Nissan Almera | 143 | 0 | 0 | 20% | Deep search: ECU JSON eşleşmesini içerik/model adı/ECU koduyla ara; dış kaynak tara |
| `J32V` | Nissan J32V | 143 | 0 | 0 | 20% | Deep search: ECU JSON eşleşmesini içerik/model adı/ECU koduyla ara; dış kaynak tara |
| `L21B` | Nissan Note | 143 | 0 | 25 | 45% | Marka paketi/alias ekle; ECU dosyalarını katalogla eşle |
| `LZ2A` | Nissan New EV SWEET400 | 142 | 0 | 0 | 20% | Deep search: ECU JSON eşleşmesini içerik/model adı/ECU koduyla ara; dış kaynak tara |
| `MARCH` | Nissan March-Micra | 143 | 0 | 0 | 20% | Deep search: ECU JSON eşleşmesini içerik/model adı/ECU koduyla ara; dış kaynak tara |
| `P13C` | Nissan Captur II | 141 | 0 | 0 | 20% | Deep search: ECU JSON eşleşmesini içerik/model adı/ECU koduyla ara; dış kaynak tara |
| `P32` | Nissan P32 | 141 | 0 | 0 | 20% | Deep search: ECU JSON eşleşmesini içerik/model adı/ECU koduyla ara; dış kaynak tara |
| `P33A` | Nissan P33A | 143 | 0 | 21 | 45% | Marka paketi/alias ekle; ECU dosyalarını katalogla eşle |
| `P33B` | Nissan P33B | 142 | 0 | 3 | 45% | Marka paketi/alias ekle; ECU dosyalarını katalogla eşle |
| `P42Q` | Nissan P42Q | 143 | 0 | 3 | 45% | Marka paketi/alias ekle; ECU dosyalarını katalogla eşle |
| `P42R` | Nissan P42R | 143 | 0 | 0 | 20% | Deep search: ECU JSON eşleşmesini içerik/model adı/ECU koduyla ara; dış kaynak tara |
| `PRIMERA` | Nissan Primera | 143 | 0 | 0 | 20% | Deep search: ECU JSON eşleşmesini içerik/model adı/ECU koduyla ara; dış kaynak tara |
| `PY1B` | Nissan PY1B | 143 | 0 | 7 | 45% | Marka paketi/alias ekle; ECU dosyalarını katalogla eşle |
| `PZ1A` | Nissan Leaf | 136 | 4 | 91 | 45% | Marka paketi/alias ekle; ECU dosyalarını katalogla eşle |
| `PZ1C` | Nissan PZ1C | 142 | 0 | 0 | 20% | Deep search: ECU JSON eşleşmesini içerik/model adı/ECU koduyla ara; dış kaynak tara |
| `X02E` | Nissan Micra | 142 | 0 | 0 | 20% | Deep search: ECU JSON eşleşmesini içerik/model adı/ECU koduyla ara; dış kaynak tara |
| `X13A` | Nissan Juke | 140 | 0 | 0 | 20% | Deep search: ECU JSON eşleşmesini içerik/model adı/ECU koduyla ara; dış kaynak tara |
| `X21B` | Nissan Note | 142 | 0 | 0 | 20% | Deep search: ECU JSON eşleşmesini içerik/model adı/ECU koduyla ara; dış kaynak tara |
| `X60A` | Nissan Navarra | 143 | 0 | 0 | 20% | Deep search: ECU JSON eşleşmesini içerik/model adı/ECU koduyla ara; dış kaynak tara |
| `XNN` | Nissan PB1D | 143 | 0 | 1 | 45% | Marka paketi/alias ekle; ECU dosyalarını katalogla eşle |

### Mercedes-Benz (Daimler) (6)

| Kod | Model | CAN | DoIP | ECU dosya | % | Durum / sonraki adım |
| :--- | :--- | ---: | ---: | ---: | ---: | :--- |
| `EDISON` | Daimler Smart | 143 | 0 | 11 | 55% | ECU dosyalarını katalogla eşle; OEM istek/fonksiyonlarını çıkar |
| `VS10` | Daimler Citan | 143 | 0 | 13 | 55% | ECU dosyalarını katalogla eşle; OEM istek/fonksiyonlarını çıkar |
| `VS11` | Daimler Citan II | 134 | 0 | 0 | 30% | Deep search: ECU JSON eşleşmesini içerik/model adı/ECU koduyla ara; dış kaynak tara |
| `W176` | Daimler w176 | 143 | 0 | 0 | 30% | Deep search: ECU JSON eşleşmesini içerik/model adı/ECU koduyla ara; dış kaynak tara |
| `W205` | Daimler w205 | 143 | 0 | 0 | 30% | Deep search: ECU JSON eşleşmesini içerik/model adı/ECU koduyla ara; dış kaynak tara |
| `X60B` | Daimler Andrew | 144 | 0 | 0 | 30% | Deep search: ECU JSON eşleşmesini içerik/model adı/ECU koduyla ara; dış kaynak tara |

### Lada (4)

| Kod | Model | CAN | DoIP | ECU dosya | % | Durum / sonraki adım |
| :--- | :--- | ---: | ---: | ---: | ---: | :--- |
| `RF90` | Lada Largus | 143 | 0 | 0 | 20% | Deep search: ECU JSON eşleşmesini içerik/model adı/ECU koduyla ara; dış kaynak tara |
| `XGF` | Lada Vesta | 143 | 0 | 0 | 20% | Deep search: ECU JSON eşleşmesini içerik/model adı/ECU koduyla ara; dış kaynak tara |
| `XJN` | Lada XJN | 143 | 0 | 0 | 20% | Deep search: ECU JSON eşleşmesini içerik/model adı/ECU koduyla ara; dış kaynak tara |
| `XJO` | Lada XJO | 141 | 0 | 0 | 20% | Deep search: ECU JSON eşleşmesini içerik/model adı/ECU koduyla ara; dış kaynak tara |

## Ölçüm notları

- ECU dosya eşleşmesi şu an **dosya adı token eşleşmesidir** (`code` ve `PH\d` son eki atılmış hali); 72 gerçek projede eşleşme yok ve içerik tabanlı deep search ile artırılabilir.
- `oem-search`/katalog entegrasyonu, Automotive-9 DTC resolver ve guided fonksiyon testleri henüz uygulanmadı; bunlar yapıldıkça yüzdeler yükselecek.
- Gerçek araç doğrulaması tüm modeller için %0 (adaptör/araç yok).
