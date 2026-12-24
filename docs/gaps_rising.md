# WP4 — Rising / Çin EV Markaları Derin Arama + Entegrasyon + Gap Raporu

Tarih: 2026-12-24 · Branch/worktree: `feat/rising` (`/home/kemal/Desktop/wt-rising`) ·
Kod: `crates/openlaunch-core/src/oem_rising.rs` (yeni) · Lokal veri: `data/rising/`
(gitignored; toplam **198 dosya / 2.904.938 B ≈ 2,77 MiB**; 25 MB bütçesinin ve 15 MB
tercih hedefinin çok altında). Hiçbir paylaşılan dosya değiştirilmedi; `git
add/commit/push/merge/branch` yapılmadı, hiçbir repo klonlanmadı, 100 MB üzeri
indirme yapılmadı. En büyük indirilen dosya **486.884 B**
(`data/rising/caruspex/shapes/world_china.csv`); 2 MB üzeri dosya yok (skip listesi
boş). Kapsam: WP4 marka grubu **#15b — BYD, MG, Chery/Omoda/Jaecoo, Geely,
GWM/Haval/Tank/Ora, Hongqi, Rivian**.

---

## 1. Hedef vs mevcut

### 1.1 Başlangıç durumu (ölçülü)

| Alan | Durum |
| :--- | :--- |
| Bu markalara ait ddt4all projesi | **0** — lokal `data/ddt4all/projects.json` 185 proje içinde `byd`/`mg`/`chery`/`omoda`/`jaecoo`/`geely`/`gwm`/`haval`/`tank`/`ora`/`hongqi`/`rivian` adlı **0** proje ve **0** ECU kaydı |
| Bu markalara ait ECU JSON / ddt4all `ecu-json` | **0** bağlı ECU dosyası. Not: `data/ddt4all/ecu-json/` içinde 16 adet `MG1CA*.json` orphan dosyası var; hiçbiri `projects.json`'daki bir projeye bağlı değil ve MG markasıyla ilişkisi doğrulanmadı (ECU adlandırması/terminolojisi Mercedes MG1 konvansiyonuna benziyor) → kapsam sayılmadı, 2. tur notu §4.2 |
| ECU tanım dosyası (ODX/PDX/`.lbl`/`.clb`) | **0** — X431/GDS/BYD Diag gibi kapalı ticari tanı yazılımları/ikilileri kullanılmadı, indirilmedi, veri kaynağı olarak alınmadı |
| Opendbc / topluluk DBC | Başlangıçta lokal veri yoktu (`data/rising/` yoktu) |
| Caruspex CSV | Başlangıçta lokal veri yoktu |
| OBDb signalset | Başlangıçta yoktu (`data/obdb/ scaffold` yalnız `nissan-leaf.json`); OBDb org 954 repo tarandı → 34 eşleşen repo |
| Automotive-9 bu markalar | **YOK** — `data/automotive9/` 10 dosya: AlfaRomeo, BMW, Chrysler, Fiat, Ford, GM, Honda, Mitsubishi, Nissan, Volkswagen (31.268 normalize kod); `brand_manufacturers("byd"\|"mg"\|"chery"\|"geely"\|"gwm"\|"hongqi"\|"rivian")` boş |
| OBDex/TR genel DTC | 9.533 marka bağımsız kayıt; bu markalara özel değil |
| Rehberli fonksiyon / actuation | 21 guided + 10 actuation (mevcut global/ddt4all/ODX motoru); Rising/Çin EV markaları için **0** guided istek, `0` aktüatör, `0` rutin; `ImportedTransport` ile bağlı model **0** |
| Seed-key | `seedkey.rs` 16 algo (`sim`, `esp9212`, `esp-level1`, `array-reverse`, `rbtm`, `hu45`, `xor`, `vgs`, `daimler-standard`, `honda`, `hyundai-simk`, `marquardt`, `powertrain-bosch-conti-1`, `powertrain`, `psa`, `vw-sa2`); **Rising markalarına özel algo yok**, yalnız generic `xor` yardımcı algo var |
| Statik marka paketleri / VIN-WMI / DTC resolver | `brands.rs` içinde bu markalar için paket yok; `vin.rs` içinde bu markalar için WMI eşlemesi yok; `dtc_resolver.rs` içinde `corporate_family`/`family_chain` kaydı yok |
| Gerçek araç doğrulaması | Adaptör/araç yok → **BLOCKED-HARDWARE** |

### 1.2 Bu iş paketiyle gelenler

- `oem_rising.rs` içinde **46 model ailesi (26 Tier A + 20 Tier B; 7 marka)**:
  **BYD 8** (5 A + 3 B), **MG 7** (4 A + 3 B), **Chery 8** (4 A + 4 B),
  **Geely 7** (4 A + 3 B), **GWM 7** (4 A + 3 B), **Hongqi 5** (3 A + 2 B),
  **Rivian 4** (2 A + 2 B). Girdiler yalnız açıklayıcı metadata (id, marka,
  model, yıllar, platform, tier); hiçbir CAN ID/DID/DTC/rutin uydurulmadı.
  Plan hedefi ≥28 aile / ≥10 Tier A idi; katalog 46 aile / 26 Tier A ile hedefi
  aşıyor.
- `scan_rising_dir("data/rising")` gerçek tarama: **7 `.dbc` (7/7 parse → 163
  mesaj / 1.064 sinyal; 6'sı opendbc + 1'i shemps topluluk radar DBC'si)**,
  **18 Caruspex dosyası**, **34 OBDb repo (34/34 `default.json` parse; 19 dolu +
  15 boş → 1.674 komut / 2.596 sinyal)**, **2 DTC JSON**, **137 diğer dosya**
  (lisans/README/CSV/JSON/Python/markdown notları).
- `rising_report_json`: katalog + marka/tier sayıları + opsiyonel kaynak
  sayıları (deterministik JSON; marka sırası `byd`, `mg`, `chery`, `geely`,
  `gwm`, `hongqi`, `rivian`).
- `rising_dtc_lookup`: `byd`, `mg`, `chery`, `geely`, `gwm`, `hongqi`, `rivian`
  marka kimlikleri için `automotive9::brand_manufacturers` → `lookup_named`
  (dedupe, sıra korumalı). Bugün yedi marka için de eşleme/sözlük yok → sonuç
  boş; eşleme eklendiğinde kod değişmeden çalışır (GM fixture ile forward-compat
  test edildi).
- Seçmeli indirilen kaynaklar (ledger §3): commaai/opendbc 6 DBC + LICENSE;
  Caruspex 13 CSV + LICENSE + 4 ATTRIBUTION/lisans dosyası; OBDb 34 repo (130
  dosya); Battery-Emulator 2 DTC JSON + README/LICENSE + 4 batarya header'ı;
  parhipov/OBDScanner 2 JSON + LICENSE; peternixon/MG-EV-OBD-PID 4 CSV +
  README/LICENSE; aciseau Geely EX5 4 referans dosyası; shemps BYD Atto 3
  OpenPilot portu 1 DBC + 4 referans; DymOK93 GWM-CAN-Tools 5 dosya; bndrv
  gwm-eng-menu 2 dosya; TechTinkerer101 Jaecoo J5 WiCAN 5 dosya.

### 1.3 Marka özeti

| Marka | Toplam | Tier A | Tier B |
| :--- | ---: | ---: | ---: |
| `byd` | 8 | 5 | 3 |
| `mg` | 7 | 4 | 3 |
| `chery` | 8 | 4 | 4 |
| `geely` | 7 | 4 | 3 |
| `gwm` | 7 | 4 | 3 |
| `hongqi` | 5 | 3 | 2 |
| `rivian` | 4 | 2 | 2 |
| **Toplam** | **46** | **26** | **20** |

---

## 2. Model kataloğu (`RISING_MODELS`, 46 aile — 26 Tier A + 20 Tier B)

Tier A = Türkiye pazarında ana akım / marka kapanışı için öncelikli aileler;
Tier B = niş / bölgesel / yeni EV aileleri. Platform adları açıklayıcıdır;
güvenli biçimde doğrulanamayan platform kodlarında generic nesil tanımı
kullanıldı. `rivian-r2-r3` için görev girdisindeki "2025+" ifadesi katalogun
`YYYY–YYYY` biçimine `2025–2026` olarak yazıldı (R2/R3 duyuru/üretim penceresi;
yıl sonu üst sınırı testte 2026 kabul edilir). Hiçbir satırda CAN ID/DID/DTC/
rutin yoktur.

| id | Marka | Model | Yıllar | Platform (açıklayıcı) | Tier |
| :--- | :--- | :--- | :--- | :--- | :---: |
| `byd-atto-3` | byd | Atto 3 | 2022–2025 | e-Platform 3.0 (Atto 3) | A |
| `byd-seal` | byd | Seal | 2023–2025 | e-Platform 3.0 (Seal) | A |
| `byd-dolphin` | byd | Dolphin | 2023–2025 | e-Platform 3.0 (Dolphin) | A |
| `byd-han` | byd | Han | 2021–2025 | BYD e-Platform (Han) | A |
| `byd-tang` | byd | Tang | 2021–2025 | BYD e-Platform (Tang) | A |
| `byd-seagull-mini` | byd | Seagull / Mini | 2023–2025 | e-Platform 3.0 (Seagull) | B |
| `byd-seal-u` | byd | Seal U | 2023–2025 | e-Platform 3.0 (Seal U) | B |
| `byd-song-plus` | byd | Song Plus | 2021–2025 | BYD DM-i / e-Platform (Song Plus) | B |
| `mg-mg4` | mg | MG4 | 2022–2025 | SAIC MSP / Nebula (MG4 EV) | A |
| `mg-zs` | mg | ZS / ZS EV | 2017–2025 | SAIC ZS / SAIC EV (ZS EV) | A |
| `mg-hs` | mg | HS | 2018–2025 | SAIC HS (HS) | A |
| `mg-marvel-r` | mg | Marvel R | 2021–2025 | SAIC EV (Marvel R) | A |
| `mg-mg5` | mg | MG5 | 2021–2025 | SAIC MG5 (MG5) | B |
| `mg-cyberster` | mg | Cyberster | 2023–2025 | SAIC MSP (Cyberster EV) | B |
| `mg-ehs` | mg | EHS | 2020–2025 | SAIC HS PHEV (EHS) | B |
| `chery-tiggo-7-pro` | chery | Tiggo 7 Pro | 2020–2025 | Chery T1X (Tiggo 7 Pro) | A |
| `chery-tiggo-8-pro` | chery | Tiggo 8 Pro | 2021–2025 | Chery T1X (Tiggo 8 Pro) | A |
| `chery-omoda-5` | chery | Omoda 5 | 2022–2025 | Chery T1X (Omoda 5) | A |
| `chery-tiggo-4` | chery | Tiggo 4 | 2019–2025 | Chery T1X (Tiggo 4) | A |
| `chery-tiggo-2-3x` | chery | Tiggo 2 / 3x | 2018–2025 | Chery small SUV platform (Tiggo 2 / 3x) | B |
| `chery-arrizo-8` | chery | Arrizo 8 | 2022–2025 | Chery sedan platform (Arrizo 8) | B |
| `chery-jaecoo-7` | chery | Jaecoo 7 | 2023–2025 | Chery T1X (Jaecoo 7) | B |
| `chery-omoda-9` | chery | Omoda 9 | 2024–2025 | Chery PHEV SUV platform (Omoda 9) | B |
| `geely-coolray` | geely | Coolray | 2019–2025 | Geely BMA (Coolray) | A |
| `geely-emgrand` | geely | Emgrand | 2022–2025 | Geely BMA (Emgrand) | A |
| `geely-okavango` | geely | Okavango | 2022–2025 | Geely CMA (Okavango) | A |
| `geely-tugella` | geely | Tugella | 2020–2025 | Geely CMA (Tugella) | A |
| `geely-monjaro` | geely | Monjaro | 2023–2025 | Geely CMA (Monjaro) | B |
| `geely-geometry-c` | geely | Geometry C | 2020–2025 | Geely EV platform (Geometry C) | B |
| `geely-galaxy-starray` | geely | Galaxy / Starray | 2023–2025 | Geely e-CMA (Galaxy L7 / Starray) | B |
| `gwm-haval-jolion` | gwm | Haval Jolion | 2020–2025 | GWM Lemon (Haval Jolion) | A |
| `gwm-haval-h6` | gwm | Haval H6 | 2021–2025 | GWM Lemon (Haval H6) | A |
| `gwm-tank-300` | gwm | Tank 300 | 2021–2025 | GWM Tank (Tank 300) | A |
| `gwm-tank-500` | gwm | Tank 500 | 2022–2025 | GWM Tank (Tank 500) | A |
| `gwm-ora-03` | gwm | Ora 03 / Funky Cat | 2022–2025 | GWM Lemon EV (Ora 03) | B |
| `gwm-ora-07` | gwm | Ora 07 | 2024–2025 | GWM Lemon EV (Ora 07) | B |
| `gwm-haval-h9` | gwm | Haval H9 | 2020–2025 | GWM ladder-frame SUV platform (Haval H9) | B |
| `hongqi-hs5` | hongqi | HS5 | 2019–2025 | FAW Hongqi SUV platform (HS5) | A |
| `hongqi-h9` | hongqi | H9 | 2020–2025 | FAW Hongqi sedan platform (H9) | A |
| `hongqi-e-hs9` | hongqi | E-HS9 | 2020–2025 | FAW Hongqi EV platform (E-HS9) | A |
| `hongqi-h5` | hongqi | H5 | 2018–2025 | FAW Hongqi sedan platform (H5) | B |
| `hongqi-hs3` | hongqi | HS3 | 2023–2025 | FAW Hongqi SUV platform (HS3) | B |
| `rivian-r1t` | rivian | R1T | 2021–2025 | Rivian Skateboard (R1T) | A |
| `rivian-r1s` | rivian | R1S | 2022–2025 | Rivian Skateboard (R1S) | A |
| `rivian-edv` | rivian | EDV | 2021–2025 | Rivian Skateboard (EDV) | B |
| `rivian-r2-r3` | rivian | R2 / R3 | 2025–2026 | Rivian Skateboard (R2 / R3) | B |

---

## 3. Kaynak ledger'ı

Tüm dosyalar GitHub raw üzerinden pinlenmiş commit SHA ile indirildi
(`https://raw.githubusercontent.com/<owner>/<repo>/<commit>/<path>`); OBDb
repoları için repo başına commit SHA §3.1 tablosundadır. `data/rising/` toplamı
**198 dosya / 2.904.938 B (2,77 MiB)**.

| Kaynak | Repo / URL | Commit SHA | Lisans | İndirilen boyut / dosya | Lokal yol | Gerçek tarama katkısı |
| :--- | :--- | :--- | :--- | ---: | :--- | :--- |
| commaai/opendbc | https://github.com/commaai/opendbc | `dfc2b59919384371df3ae7fcd931f86515ea9c77` | MIT (`LICENSE`) | 123.941 B / 7 dosya (6 DBC + LICENSE) | `data/rising/opendbc/` | **6 DBC → 144 mesaj / 890 sinyal** (hepsi parse) |
| commaai/opendbc (referans) | aynı repo, `opendbc/car/byd/*`, `opendbc/car/rivian/*` | `dfc2b599…` | MIT | 7.393 B / 4 dosya | `data/rising/refs/opendbc/` | `other_files` (fingerprints/values notları) |
| SenseiIssei/Caruspex | https://github.com/SenseiIssei/Caruspex | `2f28b1a41973f5711304e7f7663133d4e21007d7` | MIT (kod/ECU CSV) + **CC BY-SA 4.0** (`world_*` CSV'leri ve OBDb türevi PID'ler; `ATTRIBUTION.md`/`LICENSE-CC-BY-SA-4.0`) | 760.276 B / 18 dosya | `data/rising/caruspex/` | **18 Caruspex dosyası** (13 veri + LICENSE + 3 ATTRIBUTION + CC-BY-SA lisansı) |
| OBDb (34 repo) | https://github.com/OBDb (`signalsets/v3/default.json`, `generations.yaml`, `README.md`, `LICENSE`) | repo başına SHA §3.1 | CC BY-SA 4.0 | 1.453.504 B / 130 dosya | `data/rising/obdb/<Repo>/` | **34 repo → 1.674 komut / 2.596 sinyal** (19 dolu + 15 boş placeholder; 34/34 parse) |
| dalathegreat/Battery-Emulator (DTC) | https://github.com/dalathegreat/Battery-Emulator | `fa587267c16976ebf477fdbf35f504a378abf7c2` | GPL-3.0 (`LICENSE`) | 129.028 B / 4 dosya (`byd_atto3_dtc.json`, `mg_dtc.json`, `README.md`, `LICENSE`) | `data/rising/dtc/battery-emulator/` | **2 DTC JSON** (`dtc_files=2`; BYD Atto 3 934 kayıt, MG 150 kayıt; `[{dtc,l_dsc}]` listesi) |
| dalathegreat/Battery-Emulator (refs) | aynı commit, `Software/src/battery/{BYD-ATTO-3,MG-5,GEELY-GEOMETRY-C,RIVIAN}-BATTERY.h` | `fa587267…` | GPL-3.0 | 96.803 B / 5 dosya (4 header + LICENSE) | `data/rising/refs/battery-emulator/` | `other_files` (batarya CAN/voltage referansı; koda gömülmedi) |
| parhipov/OBDScanner | https://github.com/parhipov/OBDScanner | `af1ca44704281e1ff3e2ed84cb55bd92dd9bb996` | MIT | 154.394 B / 3 dosya (`china.json`, `obdb-china.json`, `LICENSE`) | `data/rising/pids/parhipov/` | `other_files` (Çin marka profili: 9 marka/27 model/WMI; OBDb-Çin 208 komut) — DTC sözlüğü değil |
| peternixon/MG-EV-OBD-PID | https://github.com/peternixon/MG-EV-OBD-PID | `2f485fcbffa2259d9e1db92d14483c1bef55dcca` | Apache-2.0 (`LICENSE`) | 37.666 B / 6 dosya (4 CSV + README + LICENSE) | `data/rising/pids/mg-ev-pid/` | `other_files` (MG ZS EV / MG5 EV Torque PID CSV'leri) |
| aciseau/geely-ex5-obd-mqtt-gateway | https://github.com/aciseau/geely-ex5-obd-mqtt-gateway | `d66cb931c2ed45a3cfce35ee2a215aae10fa0e5c` | MIT | 31.227 B / 4 dosya | `data/rising/refs/geely-ex5/` | `other_files` (Geely EX5 read-only UDS 0x22 referansı + protocol notları) |
| shemps/byd-atto3-openpilot-port | https://github.com/shemps/byd-atto3-openpilot-port | `fa4a7ee7242f4a92e9ad06214dd4b28eadcf2c09` | MIT | 41.606 B / 5 dosya (`byd_radar_fd.dbc`, fingerprints.py, 2 README, LICENSE) | `data/rising/refs/byd-atto3-openpilot-port/` | **+1 DBC → 19 mesaj / 174 sinyal** (`refs` altında; toplam DBC 7/163/1.064) + 4 ref |
| DymOK93/GWM-CAN-Tools | https://github.com/DymOK93/GWM-CAN-Tools | `fc18670c756fe1403af9a9609c48baefd3b55066` | MIT | 19.123 B / 5 dosya (`README`, `can.ini`, `uds.py`, `replay.py`, `LICENSE`) | `data/rising/refs/gwm-can-tools/` | `other_files` (GWM UDS/CAN referansı) |
| bndrv/gwm-eng-menu | https://github.com/bndrv/gwm-eng-menu | `26312d60737e68c68d2c44c34feee41efca782fc` | MIT | 3.448 B / 2 dosya (`README`, `LICENSE`) | `data/rising/refs/gwm-eng-menu/` | `other_files` (`hut_factory_logs.tar.gz` indirilmedi) |
| TechTinkerer101/jaecoo-j5-wican | https://github.com/TechTinkerer101/jaecoo-j5-wican | `26c8db332e4344c1ab94e04368a51f297c639bc0` | MIT | 46.529 B / 5 dosya (2 WiCAN JSON + README + mapping.md + LICENSE) | `data/rising/refs/jaecoo-j5-wican/` | `other_files` (Jaecoo J5 EV WiCAN/CAN referansı) |

**İndirilmeyen / eşleşmeyen kaynaklar (dürüst skip listesi):**

| Kaynak | Lisans | Neden indirilmedi |
| :--- | :--- | :--- |
| kierandrewett/obd | MIT | `dtc_codes/` içinde 40+ marka var; BYD/MG/Chery/Geely/GWM/Hongqi/Rivian sözlüğü **yok** (0 eşleşme) |
| Libre-Diagnosctic/libre-automotive-diagnostic | AGPL-3.0 | `assets/manufacturer_specific_dtc/` içinde bu markalar **yok** (0 eşleşme) |
| HaulLogic/obd2-core | NOASSERTION | Generic OBD2/CAN kütüphanesi; Çin markası verisi **yok** |
| loryanstrant/BYD-PID-list | **NONE** | Lisans yok → indirilmedi (2. tur notu) |
| rpanachi/byd-obd-bridge | **NONE** | Lisans yok → indirilmedi (2. tur notu) |
| davidegalbersanini/MG4_OBD_app | **NONE** | Lisans yok → indirilmedi (2. tur notu) |
| wheregoes/byd-dolphin-hacking, wheregoes/byd-apps | **NONE** | Lisans yok → indirilmedi (2. tur notu) |
| SunshadeCorp/can-service | GPL-3.0 | Genel CAN servis yardımcıları; marka verisi yok |
| OBDb / diğer repolar | — | 954 OBDb reposu tarandı; 34 eşleşme dışındakiler kapsam dışı; 2 MB üzeri dosya yok; hiçbir repo klonlanmadı |

**Caruspex dosya listesi (18):** `ecus/{byd,chery,geely,gwm,mg,rivian}.csv`
(sırasıyla ~11/2/3/11/22/2 veri satırı), `opendbc/opendbc-byd-atto3.csv` (~18),
`pids/mg-mg4.csv` (~32), `pids/mg-mg5.csv` (~91), `shapes/world_china.csv`
(933 satır), `shapes/world_mg.csv` (60), `vehicles/world_china.csv` (1.059),
`vehicles/world_mg.csv` (63), `LICENSE` (MIT), `pids/LICENSE-CC-BY-SA-4.0`,
`vehicles/ATTRIBUTION.md`, `pids/ATTRIBUTION.md`, `obdb/ATTRIBUTION.md`.
`world_*` CSV'leri ve `pids/mg-*.csv` CC BY-SA 4.0'tır (kaynak/wiki atfı
`ATTRIBUTION.md` içinde); diğer Caruspex dosyaları MIT'tir.

**DBC dosya kırılımı (7 dosya → 163 mesaj / 1.064 sinyal):**

| Dosya | Kaynak | Mesaj | Sinyal |
| :--- | :--- | ---: | ---: |
| `opendbc/byd_atto3.dbc` | commaai/opendbc | 14 | 103 |
| `opendbc/gwm_haval_h6_phev_2024.dbc` | commaai/opendbc | 27 | 135 |
| `opendbc/hongqi_hs5.dbc` | commaai/opendbc | 16 | 79 |
| `opendbc/mg.dbc` | commaai/opendbc | 18 | 169 |
| `opendbc/rivian_park_assist_can.dbc` | commaai/opendbc | 2 | 12 |
| `opendbc/rivian_primary_actuator.dbc` | commaai/opendbc | 67 | 392 |
| `refs/byd-atto3-openpilot-port/byd_radar_fd.dbc` | shemps (MIT fork) | 19 | 174 |

### 3.1 OBDb repo ledger'ı (34 repo / 130 dosya / 1.453.504 B)

Her repo için `signalsets/v3/default.json`, varsa `generations.yaml`, `README.md`
ve `LICENSE` indirildi. 6 make-level repoda (`BYD`, `Chery`, `Haval`, `MG`,
`Omoda`, `Rivian`) `generations.yaml` yoktur (3 dosya); diğer 28 repoda 4 dosya
vardır. `BYD-Dolphin-Mini`, `Chery*`, `Haval-H9`, `Jaecoo-J7`, `MG-Comet`,
`MG-Hector`, `MG-MG6`, `Omoda*`, `Rivian*` repolarındaki `default.json`
boş placeholder'dır (15 boş repo); dolu 19 repo komut/sinyal üretir.

| OBDb repo | Commit SHA | Dosya | Bayt | Komut | Sinyal |
| :--- | :--- | ---: | ---: | ---: | ---: |
| `BYD` | `13ba3e4590eb74419530b505aaf20378f60e75a4` | 3 | 86681 | 238 | 247 |
| `BYD-Atto-3` | `dc29fe4c633f72fac2019d076e253db4c7414100` | 4 | 65056 | 133 | 142 |
| `BYD-Dolphin-Mini` | `81e33228428e171ac9772ace537e320dcbcca340` | 4 | 24904 | 0 | 0 |
| `BYD-Sealion-6` | `bde05e186e02d8816d18163df7575a3de1adfb72` | 4 | 70621 | 169 | 174 |
| `Chery` | `a8799f6c68e02516a215775945482359d81711de` | 3 | 21522 | 0 | 0 |
| `Chery-Tiggo-7` | `36193ce2f057265fc3632737015379af37324a5a` | 4 | 23278 | 0 | 0 |
| `Chery-Tiggo-7-Pro` | `ff358d16c7f161c6625db484129d341d7847e61e` | 4 | 25513 | 0 | 0 |
| `Chery-Tiggo-8` | `b2b23166b1bf58fc5c5d762a05eef6143031fa86` | 4 | 25746 | 0 | 0 |
| `Haval` | `a16e5b343769e74cb5aa4732955db2b44395d6ce` | 3 | 69576 | 106 | 224 |
| `Haval-H6-HEV` | `087f2618a7e9b47f7a5359d02e85b638f33b9e33` | 4 | 61639 | 69 | 175 |
| `Haval-H9` | `2413f03e6ff3b225375777c91aef922a9a53cdd2` | 4 | 22753 | 0 | 0 |
| `Haval-Jolion` | `522e9d9ef33c5fcd6d8086436afb82bf2cc1de33` | 4 | 52843 | 89 | 96 |
| `Haval-Jolion-HEV` | `f614920f9b7d9eda495aabf782f673b94777c8db` | 4 | 54598 | 99 | 103 |
| `Jaecoo-J7` | `c62fc9fb6178cd40d88307a9965875324885c6b0` | 4 | 23670 | 0 | 0 |
| `MG` | `4cce670097f7b960a98be577a5bce8818a4dc936` | 3 | 118872 | 208 | 405 |
| `MG-Comet` | `258d57d5f653856e33761c9f42d3438d067ba6b9` | 4 | 23014 | 0 | 0 |
| `MG-EHS` | `3d28c515c8b5a144402a7d6e8c3d8cf6494b8b23` | 4 | 56798 | 56 | 141 |
| `MG-HS` | `7015df03ac660ecc1a7fa4d00489dd399dd8d3a9` | 4 | 64315 | 85 | 147 |
| `MG-Hector` | `c078eaa3a2eeaafcaeed958f632972d70d24358c` | 4 | 26362 | 0 | 0 |
| `MG-MG-GT` | `0fc6c6bee21bf94c6341164f8208f7f3ffb9970a` | 4 | 26039 | 12 | 12 |
| `MG-MG3` | `cb3b5137f397282e6be65e42be2671244616b1b7` | 4 | 36684 | 48 | 51 |
| `MG-MG4` | `e8c4ca622beb41e0a61726811525fec1a4121565` | 4 | 52031 | 43 | 115 |
| `MG-MG5` | `fa927ff2f1a131738f44827dad72890c1bc7c05d` | 4 | 51914 | 48 | 120 |
| `MG-MG6` | `69a306597887fc3576c7af5b4570def4212f1388` | 4 | 22785 | 0 | 0 |
| `MG-MG7` | `e3cef29531cec74a6b7d15835d0968472b2af01a` | 4 | 32874 | 38 | 38 |
| `MG-One` | `88a7b19494e85b697214b0bcc4a3247adc2b9f28` | 4 | 27436 | 12 | 12 |
| `MG-RX9` | `6898b72beb63cc97ef022e0ba4ea210fbb69e786` | 4 | 39574 | 61 | 61 |
| `MG-ZS` | `538022c04adc9e2d7602bf7853c331ceda8a91a5` | 4 | 60481 | 62 | 144 |
| `MG-ZS-EV` | `35e16ef9524186dd67de0bb15dc8fdf9d4ca8072` | 4 | 70642 | 98 | 189 |
| `Omoda` | `d578bef0f3726eaae42a30bbbfbcf4b2e33ec480` | 3 | 21162 | 0 | 0 |
| `Omoda-Omoda-5-EV` | `bd6442be933a9cdc4ea0c06406a6e3872e76b601` | 4 | 23979 | 0 | 0 |
| `Rivian` | `d2419ebf1fa2cc36eea5a83d94abd5f5f2e971ad` | 3 | 21162 | 0 | 0 |
| `Rivian-R1S` | `4ec1b03c38f2725a0fc12a4f7e5b2bc315818471` | 4 | 24569 | 0 | 0 |
| `Rivian-R1T` | `a26a3599f9540be0a4a36c00ea57783771ab2a70` | 4 | 24411 | 0 | 0 |
| **Toplam** | 34 repo | **130** | **1.453.504** | **1.674** | **2.596** |

### 3.2 Gerçek tarama özeti (`scan_rising_dir("data/rising")`)

| Alan | Değer |
| :--- | ---: |
| `dbc_files` | 7 |
| `dbc_messages` | 163 |
| `dbc_signals` | 1.064 |
| `caruspex_files` | 18 |
| `obdb_repos` | 34 |
| `obdb_commands` | 1.674 |
| `obdb_signals` | 2.596 |
| `dtc_files` | 2 |
| `other_files` | 137 |
| Toplam dosya / bayt | 198 / 2.904.938 (≈2,77 MiB) |

Alt dizin kırılımı: `opendbc` 6 DBC/144/890 + 1 LICENSE; `caruspex` 18 dosya;
`obdb` 34 repo/1.674/2.596 + 96 diğer dosya; `dtc` 2 JSON + 2 diğer; `pids` 9
diğer dosya; `refs` 1 DBC/19/174 + 29 diğer dosya.

---

## 4. Gap listesi

### 4.1 Kapanış rubriği ve eksikler

| Aşama | Durum | Not |
| :--- | :--- | :--- |
| 1. Envanter + CAN/DoIP topolojisi | Kısmi | 7 DBC + 34 OBDb signalset (19 dolu) + Caruspex/ref notları var; ddt4all projesi/ECU topolojisi 0; DoIP/`snat/dnat` yok |
| 2. Lokal ECU tanım dosyası | **0** | ECU JSON/ddt4all `ecu-json` 0; ODX/PDX/`.lbl`/`.clb` 0; X431/GDS/BYD Diag gibi kapalı kaynaklar kullanılmadı |
| 3. Marka statik paketi / alias | **0** | `brands.rs` değiştirilmedi (paylaşılan dosya); `vin.rs` WMI eşlemesi yok (parhipov profilindeki WMI'lar yalnız veri olarak `data/rising/` altında) |
| 4. OEM katalog/arama entegrasyonu | **Hazır (core)** | `oem_rising.rs` katalog + rapor + tarama; CLI (`oem-stats`/`oem-search`/`oem-vehicle` benzeri) bağlaması ana oturumun işi (paylaşılan `main.rs` bu iş paketinde değiştirilmedi) |
| 5. OEM DTC kaynağı | **0 (forward-compat)** | Automotive-9'da 7 marka için sözlük/eşleme yok → `rising_dtc_lookup` boş; Battery-Emulator JSON'ları (BYD 934, MG 150) Auto9Db formatında değil ve resolver'a bağlanmadı |
| 6. Guided/aktüatör sim testi | **0** | Rising markaları için guided istek/aktüatör/rutin yok; mevcut 21 guided + 10 actuation global/ddt4all/ODX kaynaklı; simulator doğrulaması 0/46 |
| 7. Gerçek araç doğrulaması | **BLOCKED-HARDWARE** | Fiziksel araç/adaptör yok; gerçek ECU NRC/SGW davranışı doğrulanamaz |

**Detaylı eksikler:**

- **ECU JSON / ddt4all / ODX / PDX:** 7 markanın hiçbiri için lokal ECU tanım
  dosyası yok; `oem.rs`/`ImportedTransport` bu markalarda çalıştırılamaz.
  Görev kuralı gereği hiçbir DID/rutin/aktüatör/seed-key/CAN ID uydurulmadı;
  `oem_rising.rs` kataloğu yalnız metadata içerir.
- **DID / rutin / aktüatör / seed-key:** Hiçbiri koda eklenmedi. `seedkey.rs`
  içinde bu markalara özel algoritma yok (generic `xor` dışında). OBDb
  signalset'leri ve Caruspex CSV'leri 0x22 tarzı okuma komutları içerir; ancak
  bunlar yalnız veri dosyası olarak `data/rising/` altındadır, motora importer
  bağlanmadı.
- **DTC:** Automotive-9'da BYD/MG/Chery/Geely/GWM/Hongqi/Rivian sözlüğü ve
  `brand_manufacturers` eşlemesi yok; `rising_dtc_lookup` bugün daima boş.
  Battery-Emulator'un `byd_atto3_dtc.json` (934) ve `mg_dtc.json` (150) dosyaları
  model-özel DTC listeleri `[{dtc, l_dsc}]` biçiminde; `Auto9Db` `{kod: açıklama}`
  beklediği için doğrudan yüklenemez. Chery/Omoda/Jaecoo, Geely, GWM/Haval/Tank/
  Ora, Hongqi, Rivian için açık lisanslı DTC sözlüğü bulunamadı.
- **OBDb boş repolar (15/34):** `BYD-Dolphin-Mini`, tüm `Chery*` (4), `Haval-H9`,
  `Jaecoo-J7`, `MG-Comet`, `MG-Hector`, `MG-MG6`, `Omoda*` (2), `Rivian*` (3)
  yalnız placeholder `default.json` içeriyor. Dolu veri ağırlıklı olarak MG (15
  repo → 12 dolu), BYD (4 → 3 dolu), Haval (5 → 4 dolu) ve `MG`/`BYD` make-level
  repolarda.
- **DBC kapsamı:** Chery/Omoda/Jaecoo, Geely, Ora, Tank için DBC yok; GWM yalnız
  `gwm_haval_h6_phev_2024.dbc`, Hongqi yalnız `hongqi_hs5.dbc`, BYD yalnız
  `byd_atto3.dbc` (+ shemps radar DBC), MG tek `mg.dbc`, Rivian iki DBC (park
  assist + primary actuator). Seal/Dolphin/Han/Tang, Tiggo 7/8 Pro, Omoda 5,
  Coolray/Emgrand/Okavango/Tugella, Tank 300/500, HS5/H9/E-HS9, R1T/R1S için
  model-özel DBC yok (R1T/R1S için yalnız actuator/park assist DBC'leri var).
- **Topluluk PID/ECU:** MG için peternixon ZS EV/MG5 EV CSV'leri + Caruspex
  MG4/MG5; BYD için açık lisanslı PID reposu yok (lisanssız `BYD-PID-list`,
  `byd-obd-bridge`, `byd-dolphin-hacking` indirilmedi; shemps MIT portu yalnız
  referans + radar DBC); Rivian için PID CSV yok; Geely için aciseau EX5 UDS
  referansı; Chery/Jaecoo için TechTinkerer101 Jaecoo J5 WiCAN JSON'ları; GWM
  için DymOK93/bndrv referansları.
- **`MG1CA*.json` orphan dosyaları:** `data/ddt4all/ecu-json/` içinde 16 dosya
  var; `projects.json` 185 proje içinde hiçbirine bağlı değil, `ecuname`
  `MG1CA…` Mercedes MG1 konvansiyonuna benziyor; MG markası kanıtı yok. Kapsam
  dışı bırakıldı; 2. turda kaynak kimliği araştırılmalı.
- **Gerçek araç:** BLOCKED-HARDWARE. Simülatörde Rising Tier A doğrulaması
  yapılamadı (ECU JSON/ODX yok); mevcut `openlaunch-sim`/`openlaunch-can-sim`/
  `ImportedTransport` altyapısı hazır ancak veri yok.

### 4.2 İkinci tur notları

- **OBDb taraması:** `orgs/OBDb/repos` 954 repo (47 sayfa) tarandı; regex
  `byd|atto|seal|dolphin|mg|mg4|zs|chery|tiggo|omoda|jaecoo|geely|okavango|
  coolray|gwm|haval|tank|ora|hongqi|rivian` ile 34 repo eşleşti (BYD 4, Chery 4,
  Haval 5, Jaecoo 1, MG 15, Omoda 2, Rivian 3). Geely/GWM/Hongqi/Tank/Ora adlı
  OBDb reposu yok. Tüm eşleşen repolarda `generations.yaml` 6 make-level repoda
  yok; 15 repo boş placeholder.
- **DTC taraması:** `kierandrewett/obd` (MIT) 40+ marka sözlüğü içeriyor ancak
  Çin markaları yok; `parhipov/OBDScanner` `core/data/dtc/` altında yalnız
  bmw/ford/ftb/generic/gm/gm_hand/honda/hyundai/mazda/mercedes/mitsubishi/
  nissan/subaru/suzuki/toyota/vag var, Çin markası yok; `Libre-Diagnosctic`
  (AGPL-3.0) manufacturer_specific_dtc içinde Çin markası yok; `HaulLogic/
  obd2-core` generic. GitHub repo aramalarında (`byd dtc`, `mg dtc`, `chery dtc`,
  `rivian dtc`) açık lisanslı ek sözlük çıkmadı.
- **Lisanssız ama ilginç repolar (indirilmedi, 2. turda lisans teyidi gerek):**
  `loryanstrant/BYD-PID-list` (BYD PID listesi, lisans NONE),
  `rpanachi/byd-obd-bridge` (BYD OBD köprüsü, NONE),
  `davidegalbersanini/MG4_OBD_app` (MG4 OBD uygulaması, NONE),
  `wheregoes/byd-dolphin-hacking` / `wheregoes/byd-apps` (BYD Dolphin, NONE).
- **Parhipov china profili:** `pids/parhipov/china.json` 9 marka (Chery, Omoda,
  Jaecoo, Exeed, Haval, Great Wall, Geely, Changan, MG) + WMI listeleri ve 27
  model (Tiggo 4 Pro/Tiggo 7 Pro/Tiggo 7 Pro Max/Tiggo 8 Pro/Tiggo 8 Pro Max/
  Omoda C5/Jaecoo J7/Exeed TXL/VX/Haval Jolion/F7/F7x vb.) içeriyor; ileride
  `vin.rs` WMI eşlemesi ve model yılı doğrulaması için kullanılabilir (paylaşılan
  dosya değiştirilmedi).
- **Parhipov obdb-china:** OBDb'den dönüştürülmüş 208 komutluk Çin profili;
  Caruspex `ecus/*.csv` ve OBDb signalset'leriyle çapraz doğrulama adayı.
- **Caruspex atıfları:** `ecus/*.csv` kaynakları OBDb (CC BY-SA 4.0), opendbc
  (MIT), `shemps/byd-atto3-openpilot-port` (MIT), `DymOK93/GWM-CAN-Tools` (MIT),
  `bndrv/gwm-eng-menu` (MIT), `aciseau/geely-ex5-obd-mqtt-gateway` (MIT),
  `TechTinkerer101/jaecoo-j5-wican` (MIT) ve OVMS/Open-Vehicle-Monitoring-System-3
  (MIT). Bu repoların seçili küçük dosyaları `refs/` altına alındı; lisans
  metinleri yanlarında.
- **Battery-Emulator batarya header'ları:** BYD Atto 3, MG5, Geely Geometry C,
  Rivian batarya CAN çerçeve referansları GPL-3.0; yalnız `refs/` altında
  referans olarak duruyor, koda gömülmedi. Gelecekte GPL uyumu gözetilerek
  değerlendirilmeli.
- **Jaecoo J5 / Geely EX5 / GWM:** Katalogda Jaecoo J5 ve Geely EX5 ayrı aile
  olarak yok (Jaecoo 7 ve Geely Galaxy/Starray kapsamda); bu referanslar ikinci
  turda yeni aile/ECU eşlemesi için kaynak olabilir.
- **2. tur arama önerileri:** Çince/Rusça forum ve dosya arşivleri (ör. "比亚迪
  CAN DBC", "奇瑞 Tiggo 7 Pro UDS DID", "MG4 SIPS ECU json", "Rivian R1T CAN
  database", "Haval H6 diagnostics dbc"), açık lisanslı OBDb test-case YAML'ları
  (34 repoda `tests/test_cases/` mevcut; bu iş paketinde yalnız default.json/
  README/LICENSE/generations alındı), X431/GDS/BYD Diag kapalı olduğu için
  kullanılmayacak.

---

## 5. Kullanıcı deep-search prompt'u (PLAN §10.7)

```text
Amaç: OpenLaunch-TR (kişisel, ticari olmayan diyagnostik platform) için OEM veri
derinliğini artırmak. Aşağıdaki marka/model/ECU/veri eksiklerini deep search ile
internette ara ve bulduğun kaynakların URL'lerini, dosya türlerini ve içerik
özetlerini (mümkünse indirilebilir ham dosya/bağlantı) döndür.

Marka grubu: Rising / Çin EV markaları (#15b) — BYD, MG, Chery/Omoda/Jaecoo,
Geely, GWM/Haval/Tank/Ora, Hongqi, Rivian
Öncelikli modeller (Tier A): BYD Atto 3/Seal/Dolphin/Han/Tang (2021–2025),
MG MG4/ZS/ZS EV/HS/Marvel R (2017–2025), Chery Tiggo 7 Pro/Tiggo 8 Pro/Omoda 5/
Tiggo 4 (2019–2025), Geely Coolray/Emgrand/Okavango/Tugella (2019–2025),
GWM Haval Jolion/Haval H6/Tank 300/Tank 500 (2020–2025), Hongqi HS5/H9/E-HS9
(2019–2025), Rivian R1T/R1S (2021–2025).
Tier B: BYD Seagull/Mini, Seal U, Song Plus; MG MG5, Cyberster, EHS; Chery
Tiggo 2/3x, Arrizo 8, Jaecoo 7, Omoda 9; Geely Monjaro, Geometry C, Galaxy/
Starray; GWM Ora 03/Funky Cat, Ora 07, Haval H9; Hongqi H5, HS3; Rivian EDV,
R2/R3.
Elimizde olanlar: 46 model ailesi kataloğu (oem_rising.rs); 7 DBC (commaai/
opendbc: byd_atto3, mg, gwm_haval_h6_phev_2024, hongqi_hs5, rivian_park_assist_can,
rivian_primary_actuator + shemps byd_radar_fd), 18 Caruspex dosyası, 34 OBDb
reposu (19 dolu: BYD Atto 3/Sealion 6/BYD, MG HS/ZS/ZS EV/MG4/MG5/EHS/MG3/MG-GT/
MG7/One/RX9/MG, Haval/Jolion/Jolion-HEV/H6-HEV), Battery-Emulator BYD Atto 3 +
MG DTC JSON'ları, parhipov china profili, MG ZS EV/MG5 EV PID CSV'leri, Geely
EX5 / Jaecoo J5 / GWM referans notları.
Aranan eksikler:
- Bu markalar için ddt4all uyumlu ECU JSON/XML veya ODX/PDX/.lbl/.clb ECU tanım
  dosyaları (özellikle Tier A modeller; ör. BYD Atto 3/Seal/Dolphin, MG4/ZS EV/HS,
  Tiggo 7/8 Pro, Omoda 5, Coolray/Emgrand/Okavango/Tugella, Haval Jolion/H6,
  Tank 300/500, HS5/H9/E-HS9, R1T/R1S).
- ECU başına UDS DID listeleri (0x22), rutin kontrol (0x31), aktüatör test
  (0x2F/0x31), SecurityAccess (0x27) seed-key algoritmaları ve parametreleri.
- Model bazlı CAN DBC/ARXML/CAN matrisi (Seal, Dolphin, Han, Tang, Tiggo 7/8 Pro,
  Omoda 5, Coolray, Emgrand, Okavango, Tugella, Tank 300/500, HS5/H9/E-HS9,
  R1T/R1S, EDV, Ora 03/07).
- Açık lisanslı DTC sözlükleri (Automotive-9 formatına uygun kod→açıklama):
  BYD, MG (tam sözlük), Chery/Omoda/Jaecoo, Geely, GWM/Haval/Tank/Ora, Hongqi,
  Rivian.
- Açık lisanslı PID/ECU CSV/JSON repoları (BYD tüm modeller, Rivian, Chery,
  Geely, GWM) — lisansı (MIT/Apache/CC-BY/CC-BY-SA) belli olanlar.
Aranacak kaynak türleri: GitHub/GitLab repoları, OBDb test-case/YAML arşivleri,
opendbc/Caruspex fork'ları, Torque/Car Scanner PID CSV'leri, WiCAN/CANable
konfigürasyonları, servis dokümanları/parça numaraları, forum/arşiv linkleri.
Arama ipuçları: "BYD Atto 3 UDS DID", "BYD Seal DBC CAN", "MG4 SAIC UDS 0x22",
"Chery Tiggo 7 Pro ddt4all ECU json", "Omoda 5 CAN DBC", "Geely Coolray
diagnostics json", "GWM Haval H6 ECU JSON", "Tank 300 CAN DBC", "Hongqi HS5 UDS
DID", "Rivian R1T CAN database", "Rivian R1S UDS ECU", "BYD DTC list json",
"MG ZS EV DTC json".
Beklenen çıktı formatı: kaynak URL + lisans + dosya türü + ilgili model/ECU +
bulunan dosyaların listesi (ve mümkünse ham indirme bağlantısı/commit SHA);
bulunamayanlar için "bulunamadı" notu. Kapalı ticari yazılım ikilileri (X431/GDS/
BYD Diag) istenmiyor; lisanssız repolar için lisans bilgisi belirtilmeli.
```

---

## 6. Companion grup #15a — Diğer global

Bu iş paketi yalnız **#15b Rising / Çin EV** markalarını kapsar (BYD, MG,
Chery/Omoda/Jaecoo, Geely, GWM/Haval/Tank/Ora, Hongqi, Rivian). PLAN §10.3
satırındaki diğer global markalar — **Subaru, Suzuki, Volvo/Polestar, JLR,
Tesla** — ayrı **#15a** iş paketidir (`wt-global` worktree'si, `data/global/`).
Tesla bu modüle dahil edilmedi; `data/rising/` ile `data/global/` çakışmaz.
Bu raporda #15a dosyalarına/verilerine dokunulmadı.

---

## 7. Test kanıtı

- **Odak testi:** `export PATH="$HOME/.cargo/bin:$PATH"; cargo test --offline
  --locked -p openlaunch-core oem_rising -- --nocapture` → **5 passed; 0
  failed; 329 filtered out** (0.35–0.37 s).
  - `catalog_has_unique_ids_valid_brands_and_tiers`
  - `scan_rising_dir_aggregates_dbc_caruspex_obdb_dtc_and_other_files`
  - `rising_report_json_is_deterministic_and_carries_sources`
  - `rising_dtc_lookup_respects_brand_mapping_and_ignores_other_manufacturers`
  - `real_data_rising_smoke` (lokal `data/rising` ve `data/automotive9` ile
    çalıştı; CI'da veri yoksa erken döner)
- **Smoke çıktısı (özet):** `dbc_files=7 dbc_messages=163 dbc_signals=1064
  caruspex_files=18 obdb_repos=34 obdb_commands=1674 obdb_signals=2596
  dtc_files=2 other_files=137`; parse: `dbc_parsed=7 dbc_failed=0
  obdb_parsed=34 obdb_empty=15 obdb_failed=0`; auto9: `total=31268
  manufacturers=10`, yedi marka `None`, `rising_dtc_lookup` boş.
- **Tam workspace:** `cargo test --workspace --offline --locked` → exit 0;
  `openlaunch-core` **334 passed / 0 failed**, `openlaunch-cli` **40 passed /
  0 failed**, doc-tests ve diğer bin'ler 0; toplam **374 passed, 0 failed**.
- **Not:** `rustfmt` bileşeni bu toolchain'de kurulu değil (`rustfmt is not
  installed`), bu yüzden `cargo fmt --check` çalıştırılamadı; dosya Toyota/Honda
  modülleriyle aynı stilde elle biçimlendirildi. Testler dışında hiçbir
  paylaşılan dosya değiştirilmedi; `data/rising/` gitignored'dur.

## Ana ajan entegrasyonu (2026-12-24, main)

- Worktree branch `feat/rising` -> `main` merge (`lib.rs` çakışması `oem_mitsubishi` + `oem_nissan` + `oem_lada` + `oem_global` + `oem_rising` birlikte çözüldü); ana ajan CLI/MCP entegrasyonu: `oem-rising <dir> [dtc <code> [auto9_dir]]` (`main.rs`), MCP whitelist'e `oem-rising` eklendi; CI fixture smoke satırları (`.github/workflows/ci.yml`).
- Ana dal gerçek smoke:
  - `oem-rising data/rising` -> `models_total=46` (26 Tier A + 20 Tier B; byd 8 [5 A + 3 B], mg 7 [4 A + 3 B], chery 8 [4 A + 4 B], geely 7 [4 A + 3 B], gwm 7 [4 A + 3 B], hongqi 5 [3 A + 2 B], rivian 4 [2 A + 2 B]); `sources`: 7 DBC -> 163 mesaj / 1.064 sinyal, 18 Caruspex, 34 OBDb repo -> 1.674 komut / 2.596 sinyal, 2 DTC JSON, 137 diğer (198 dosya / 2,77 MiB).
  - `oem-rising data/rising dtc P0301 data/automotive9` -> `count=0` (Automotive-9'da bu 7 marka için sözlük yok; `rising_dtc_lookup` eşleme eklenince otomatik).
- Toplam ana dal testleri: **360 core + 45 CLI** yeşil.
