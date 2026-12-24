# WP4 — Global Established Brands (Subaru, Suzuki, Volvo/Polestar, JLR, Tesla) Derin Arama + Entegrasyon + Gap Raporu

Tarih: 2026-12-24 · Branch/worktree: `feat/global` (`/home/kemal/Desktop/wt-global`) ·
Kod: `crates/openlaunch-core/src/oem_global.rs` (yeni) · Lokal veri: `data/global/`
(gitignored, toplam **372 dosya / 9.996.062 B ≈ 9,53 MiB**; 25 MB bütçesinin ve
15 MB tercih hedefinin altında). Hiçbir paylaşılan dosya değiştirilmedi;
`git add/commit/push/merge/branch` yapılmadı, hiçbir repo klonlanmadı, 100 MB
üzeri indirme yapılmadı. En büyük indirilen dosya **816.604 B**
(`data/global/opendbc/tesLAX/tesLAX_ModelSX_2021plus_VEH.dbc`); 2 MB üzeri
dosya yok (skip listesi boş). Tüm indirmeler commit-pinli
`raw.githubusercontent.com` URL'leriyle seçmeli yapıldı (`gh api` yalnız
repo/commit/tree incelemesi için kullanıldı).

---

## 1. Hedef vs mevcut

### 1.1 Başlangıç durumu (ölçülü)

| Alan | Durum |
| :--- | :--- |
| Global markalar ddt4all projesi | **0** — lokal `data/ddt4all/projects.json` 185 proje girdisi (`projects` sözlüğü) içinde `subaru`/`suzuki`/`volvo`/`polestar`/`land-rover`/`jaguar`/`tesla` eşleşmesi **0**; `data/ddt4all/ecu-json/` 5.674 ECU JSON içinde marka adlı dosya **0**. (118 Renault/Dacia medya dosyasında içerikte rastgele "Tesla" vb. kelime geçer; bunlar bu markaların ECU tanımı değildir.) |
| Global markalar ECU JSON / ddt4all `ecu-json` | **0** (ECU DID/rutin/aktüatör tanımı yok) |
| ODX/PDX / kapalı OEM tanı yazılımları | **0** — JLR Pathfinder / SDD, Volvo VIDA, Suzuki SDT, Subaru SSM-III/Select Monitor, Tesla Toolbox kapalı kaynak ticari yazılımlar; ikililer/kod kopyalanmadı, veri kaynağı olarak kullanılmadı |
| Opendbc / topluluk DBC | Başlangıçta lokal veri yoktu (commaai/opendbc'te Subaru/Tesla/Volvo DBC'leri mevcuttu) |
| Caruspex CSV | Başlangıçta lokal veri yoktu (upstream'de 29 eşleşen dosya mevcuttu) |
| OBDb signalset | Başlangıçta yoktu (`data/obdb/` yalnız `nissan-leaf.json`); OBDb org 954 repo tarandı → **72 eşleşen repo** |
| Automotive-9 | **0 sözlük / 0 eşleme** — `data/automotive9/` 10 dosya / **31.268 normalize kod**: AlfaRomeo, BMW, Chrysler, Fiat, Ford, GM, Honda, Mitsubishi, Nissan, Volkswagen. `brand_manufacturers` yedi marka kimliğinin hiçbiri için boş liste döner (`subaru`, `suzuki`, `volvo`, `polestar`, `land-rover`, `jaguar`, `tesla`) |
| OBDex genel DTC | 9.533 marka bağımsız kayıt (7 YAML; bu markalara özel sözlük değil) |
| Rehberli fonksiyon / actuation | **21 guided** (`SERVICE_FUNCTIONS`) + **10 actuation** (`ACTUATORS`) yalnız simülatör/ddt4all/ODX rutinleri; bu markalara özel rutin/aktüatör verisi yok |
| Seed-key | `seedkey.rs` **16** algo (sim, ESP9212, ESP level1, array-reverse, RBTM, HU45, xor, VGS, Daimler, Honda, Hyundai SIMK, Marquardt, Bosch/Conti powertrain, powertrain matrix, PSA, VW SA2); bu markalara özel algo **yok**; yalnız genel `xor` / `array-reverse` yardımcıları mevcut, ECU başına parametre tablosu yok; bu modül algo/parametre eklemez |
| Statik marka paketleri | `brands.rs` içinde bu markalar için simülasyon profili **yok** |
| VIN/WMI | `vin.rs` WMI eşlemesinde bu markalar **yok** |
| DTC resolver aile zinciri | `dtc_resolver.rs` içinde bu markaların aile kaydı **yok** (`--auto9` doğrudan `automotive9` üzerinden çalışır) |
| EV/şarj özel modülü | Bu markalar için yapılandırılmış BMS/şarj DID/aktüatör verisi yok; yalnız lokal PID/DTC/DBC referansları (aşağıda) |

### 1.2 Bu iş paketiyle gelenler

- `oem_global.rs` içinde **49 model ailesi (37 Tier A + 12 Tier B; 7 marka)**:
  **Subaru 10** (7 A + 3 B), **Suzuki 10** (9 A + 1 B), **Volvo 8** (6 A + 2 B),
  **Polestar 3** (1 A + 2 B), **Land Rover 8** (7 A + 1 B), **Jaguar 5**
  (3 A + 2 B), **Tesla 5** (4 A + 1 B). Girdiler yalnız açıklayıcı metadata
  (id, marka, model, yıllar, platform, tier); hiçbir CAN ID/DID/DTC/rutin
  uydurulmadı; platform adları yalnız tanımlayıcıdır.
- `scan_global_dir("data/global")` gerçek tarama: **25 `.dbc` (25/25 parse →
  1.672 mesaj / 37.603 sinyal)**, **29 Caruspex dosyası**, **72 OBDb repo
  (72/72 `default.json` parse; 49 dolu + 23 boş → 7.192 komut / 10.540
  sinyal)**, **10 DTC JSON**, **236 diğer dosya** (lisans/README/YAML/CSV/TSV/
  TXT/JSON notları).
- `global_report_json`: katalog + marka/tier sayıları + opsiyonel kaynak
  sayıları (deterministik JSON; marka sırası `subaru`, `suzuki`, `volvo`,
  `polestar`, `land-rover`, `jaguar`, `tesla`).
- `global_dtc_lookup`: yedi marka kimliği için `automotive9::brand_manufacturers`
  → `lookup_named` (çift bazında dedupe, sıra korumalı). Bugün hiçbir marka
  eşlenmediği için daima boş döner; eşleme/sözlük eklenince kod değişmeden
  çalışır (GM fixture ve marka adlı fixture sözlükleriyle test edilir).
- Seçmeli indirilen kaynaklar (§3): commaai/opendbc 13 DBC + LICENSE; 3
  topluluk DBC kaynağı (model3dbc, ssm-logger, tesLAX-DBCs) 12 DBC + lisans/
  README; Caruspex 29 dosya; OBDb 72 repo (280 dosya); 5 lisanslı DTC kaynağı
  (10 DTC JSON + 3 TSV + 3 TXT + 6 lisans = 22 dosya); 3 PID/ECU kaynağı
  (parhipov araç tanımları + OBDb artefaktları, Iternio Jaguar I-Pace,
  ssm-logger log config/README = 11 dosya).

### 1.3 `GLOBAL_MODELS` kataloğu (49 model ailesi)

| id | Marka | Model | Yıllar | Platform | Tier |
| :--- | :--- | :--- | :--- | :--- | :--- |
| `subaru-forester` | subaru | Forester | 2008–2025 | SH / SJ / SK (Forester) | A |
| `subaru-xv-crosstrek` | subaru | XV / Crosstrek | 2012–2025 | GP / GT / GU (XV / Crosstrek) | A |
| `subaru-impreza` | subaru | Impreza | 2007–2025 | GE/GH / GJ / GK/GT (Impreza) | A |
| `subaru-outback` | subaru | Outback | 2009–2025 | BR / BS / BT (Outback) | A |
| `subaru-legacy` | subaru | Legacy | 2009–2024 | BM/BR / BN / BW (Legacy) | A |
| `subaru-wrx` | subaru | WRX | 2014–2025 | VA / VB (WRX) | A |
| `subaru-brz` | subaru | BRZ | 2012–2025 | ZC6 / ZD8 (BRZ) | A |
| `subaru-ascent` | subaru | Ascent | 2018–2025 | WM (Ascent; US-market SUV) | B |
| `subaru-solterra` | subaru | Solterra | 2022–2025 | e-TNGA (Solterra BEV; bZ4X twin) | B |
| `subaru-levorg` | subaru | Levorg | 2014–2025 | VM / VN (Levorg) | B |
| `suzuki-swift` | suzuki | Swift | 2010–2025 | ZC72S / ZC82S / ZC33S (Swift) | A |
| `suzuki-vitara` | suzuki | Vitara | 2015–2025 | LY (Vitara) | A |
| `suzuki-s-cross` | suzuki | S-Cross | 2013–2025 | JY / YD (S-Cross) | A |
| `suzuki-jimny` | suzuki | Jimny | 2018–2025 | JB74 (Jimny) | A |
| `suzuki-vitara-brezza` | suzuki | Vitara Brezza | 2016–2025 | YF (Vitara Brezza) | A |
| `suzuki-baleno` | suzuki | Baleno | 2015–2025 | WB / EW (Baleno) | A |
| `suzuki-ignis` | suzuki | Ignis | 2016–2024 | FF (Ignis) | A |
| `suzuki-sx4` | suzuki | SX4 | 2006–2014 | GY / EY (SX4) | A |
| `suzuki-celerio` | suzuki | Celerio | 2014–2023 | LF (Celerio) | A |
| `suzuki-across` | suzuki | Across / Swace | 2020–2025 | GA-K (Across; RAV4 twin) / E210 (Swace; Corolla twin) | B |
| `volvo-xc40` | volvo | XC40 | 2017–2025 | CMA (XC40) | A |
| `volvo-xc60` | volvo | XC60 | 2008–2025 | Y20 / SPA (XC60) | A |
| `volvo-xc90` | volvo | XC90 | 2002–2025 | P2 / SPA (XC90) | A |
| `volvo-s60` | volvo | S60 | 2010–2025 | Y20 / SPA (S60) | A |
| `volvo-v40` | volvo | V40 | 2012–2019 | Compact hatchback platform (V40) | A |
| `volvo-s90-v90` | volvo | S90 / V90 | 2016–2025 | SPA (S90 / V90) | A |
| `volvo-ex30` | volvo | EX30 | 2024–2025 | SEA (EX30 BEV) | B |
| `volvo-ex90` | volvo | EX90 | 2024–2025 | SPA2 (EX90 BEV) | B |
| `polestar-2` | polestar | Polestar 2 | 2020–2025 | CMA (Polestar 2 BEV) | A |
| `polestar-3` | polestar | Polestar 3 | 2023–2025 | SPA2 (Polestar 3 BEV) | B |
| `polestar-4` | polestar | Polestar 4 | 2024–2025 | SEA (Polestar 4 BEV) | B |
| `land-rover-range-rover` | land-rover | Range Rover | 2012–2025 | L405 / L460 (Range Rover) | A |
| `land-rover-range-rover-sport` | land-rover | Range Rover Sport | 2013–2025 | L494 / L461 (Range Rover Sport) | A |
| `land-rover-evoque` | land-rover | Evoque | 2011–2025 | L538 / L551 (Evoque) | A |
| `land-rover-velar` | land-rover | Range Rover Velar | 2017–2025 | L560 (Range Rover Velar) | A |
| `land-rover-discovery` | land-rover | Discovery | 2017–2025 | L462 (Discovery) | A |
| `land-rover-discovery-sport` | land-rover | Discovery Sport | 2014–2025 | L550 (Discovery Sport) | A |
| `land-rover-defender` | land-rover | Defender | 2020–2025 | L663 (Defender) | A |
| `land-rover-freelander` | land-rover | Freelander | 2010–2015 | L359 (Freelander 2 / LR2) | B |
| `jaguar-f-pace` | jaguar | F-Pace | 2016–2025 | X761 (F-Pace) | A |
| `jaguar-xe` | jaguar | XE | 2015–2024 | X760 (XE) | A |
| `jaguar-xf` | jaguar | XF | 2015–2025 | X260 (XF) | A |
| `jaguar-i-pace` | jaguar | I-Pace | 2018–2024 | X590 (I-Pace BEV) | B |
| `jaguar-e-pace` | jaguar | E-Pace | 2017–2024 | X540 (E-Pace) | B |
| `tesla-model-3` | tesla | Model 3 | 2017–2025 | Tesla compact EV platform (Model 3) | A |
| `tesla-model-y` | tesla | Model Y | 2020–2025 | Tesla compact EV platform (Model Y) | A |
| `tesla-model-s` | tesla | Model S | 2012–2025 | Tesla full-size EV platform (Model S) | A |
| `tesla-model-x` | tesla | Model X | 2015–2025 | Tesla full-size EV platform (Model X) | A |
| `tesla-cybertruck` | tesla | Cybertruck | 2024–2025 | Tesla stainless-steel pickup platform (Cybertruck) | B |

Marka dağılımı: `subaru` 10 (7 A + 3 B), `suzuki` 10 (9 A + 1 B), `volvo` 8
(6 A + 2 B), `polestar` 3 (1 A + 2 B), `land-rover` 8 (7 A + 1 B), `jaguar` 5
(3 A + 2 B), `tesla` 5 (4 A + 1 B). Toplam **49 = 37 Tier A + 12 Tier B**
(hedef ≥30 toplam / ≥12 Tier A karşılanır). PLAN §10.3 satır 15'teki hedef
aileler kapsanmıştır: Türkiye'de yükselen Tesla Model Y/3, Volvo XC40/XC60/XC90,
Suzuki Vitara/Swift; ayrıca Subaru, Polestar, JLR (Land Rover/Jaguar) tüm
istenen aileler.

Platform/yıl notları: yıllar PLAN hedef penceresine göre geniş tutulmuştur
(Volvo XC90 2002–2025, Suzuki SX4 2006–2014, Subaru Legacy 2009–2024, Volvo
V40 2012–2019, Land Rover Freelander 2010–2015). Platform adları yalnız
açıklayıcıdır: Subaru `SH/SJ/SK`, `GP/GT/GU`, `GE/GH/GJ/GK/GT`, `BR/BS/BT`,
`BM/BR/BN/BW`, `VA/VB`, `ZC6/ZD8`, `WM`, `e-TNGA`, `VM/VN`; Suzuki
`ZC72S/ZC82S/ZC33S`, `LY`, `JY/YD`, `JB74`, `YF`, `WB/EW`, `FF`, `GY/EY`,
`LF`, `GA-K/E210`; Volvo/Polestar `CMA`, `Y20/SPA`, `P2/SPA`, `SPA`, `SEA`,
`SPA2`; JLR `L405/L460`, `L494/L461`, `L538/L551`, `L560`, `L462`, `L550`,
`L663`, `L359`, `X761`, `X760`, `X260`, `X590`, `X540`; Tesla için resmi
platform kodu olmadığından genel tanımlayıcılar (`Tesla compact EV platform`
vb.) kullanıldı; uydurma kod yoktur.

### 1.4 Mevcut repo yetenekleri (global markalarla ilişkili)

| Yetenek | Dosya | Durum / sınır |
| :--- | :--- | :--- |
| Salt-okunur DBC reader + sinyal decode | `dbc.rs` | `DbcDatabase::parse`, `BO_`/`SG_`; **25/25** global DBC parse (1.672 mesaj / 37.603 sinyal; 0 fail) |
| OBDb Mode-$22/$21 importer | `obdb.rs` | `ObdbFile::parse`; **72/72** `default.json` parse (7.192 komut / 10.540 sinyal; 23 repo boş) |
| Automotive-9 DTC sözlüğü | `automotive9.rs` + `data/automotive9/` | 10 marka / 31.268 normalize kod; **yedi global marka için 0 sözlük**; `brand_manufacturers` hepsi boş |
| DTC resolver | `dtc_resolver.rs` | Global marka aile zinciri kaydı yok; `--auto9` bu markalarda boş |
| OBDex genel DTC | `obdex.rs` | 9.533 kayıt (7 YAML); marka bağımsız, bu markalara özel açıklama/çeviri değil |
| Statik marka paketleri | `brands.rs` | Global marka paketi yok; gerçek tanım değil |
| VIN/WMI | `vin.rs` | Subaru/Suzuki/Volvo/Polestar/Land Rover/Jaguar/Tesla WMI yok |
| Seed-key | `seedkey.rs` | 16 algo; global markalara özel algo yok; yalnız genel `xor` / `array-reverse` |
| ODX/PDX parser | `odx.rs` | Mevcut; bu markalara ait ODX/PDX dosyası yok |
| Rehberli fonksiyon / actuation | `functions.rs`, `actuation.rs` | 21 guided + 10 actuation simülatör rayı; bu markalara özel rutin/aktüatör yok |
| Modül tarayıcı / health | `health.rs` | Bu markalar için adlandırılmış OEM modül profili yok |

---

## 2. Gerçek tarama sayıları (özet)

`oem_global::scan_global_dir("data/global")` (test `real_data_global_smoke`,
`--nocapture`):

```text
root=../../data/global dbc_files=25 dbc_messages=1672 dbc_signals=37603
caruspex_files=29 obdb_repos=72 obdb_commands=7192 obdb_signals=10540
dtc_files=10 other_files=236
```

Alt dizin dağılımı:

| Alt dizin | Dosya | Boyut (B) | Tarayıcı sınıfı / sayı |
| :--- | ---: | ---: | :--- |
| `data/global/opendbc` | 30 | 4.479.560 | 25 `.dbc` → 1.672 mesaj / 37.603 sinyal; 5 lisans/README → `other_files` |
| `data/global/caruspex` | 29 | 352.342 | `caruspex_files=29` (26 CSV + ATTRIBUTION.md + 2 lisans) |
| `data/global/obdb` | 280 | 4.670.062 | 72 `default.json` → `obdb_repos=72` (7.192 komut / 10.540 sinyal); 208 diğer dosya → `other_files` |
| `data/global/dtc` | 22 | 279.258 | 10 `.json` → `dtc_files=10`; 3 TSV + 3 TXT + 6 lisans → `other_files=12` |
| `data/global/pids` | 11 | 214.840 | `other_files=11` |
| **Toplam** | **372** | **9.996.062 (≈9,53 MiB)** | **25 DBC / 29 Caruspex / 72 OBDb / 10 DTC JSON / 236 diğer** |

Parse doğrulaması: `dbc_parsed=25 dbc_failed=0 obdb_parsed=72
obdb_empty=23 obdb_failed=0`. DBC dosyalarının tamamı parse edilir (mesaj/sinyal
dağılımı §3.1–§3.2'de). OBDb'de 23 repo boş signalset (0 komut / 0 sinyal;
lisans/README/generations dosyaları yine indi): `Land-Rover-LR3`, `Landrover`,
`Maruti-Suzuki-Fronx-Delta`, `Polestar-3`, `Subaru-Baja`, `Subaru-WRX-STI`,
`Suzuki-Alto`, `Suzuki-Dzire`, `Suzuki-Grand-Vitara`, `Suzuki-Ignis`, `Tesla`,
`Tesla-Cybertruck`, `Tesla-Model-3`, `Tesla-Model-S`, `Tesla-Model-X`,
`Tesla-Model-Y`, `Volvo-C30`, `Volvo-EX30`, `Volvo-S70`, `Volvo-V70`,
`Volvo-V90-Cross-Country`, `Volvo-V90CC`, `Volvo-XC40-T4-Recharge`. Öne çıkan
gözlem: **Tesla OBDb repolarının 6/6'sı boş**; Tesla verisi ağırlıklı DBC
katmanından gelir.

---

## 3. Kaynak tablosu (URL / commit / lisans / boyut / lokal yol / sayılar)

Tüm indirmeler seçmeli ve **commit-pinli** `raw.githubusercontent.com`
URL'leriyle yapıldı. URL biçimi her kaynak için
`https://raw.githubusercontent.com/<owner>/<repo>/<commit>/<upstream path>`;
aşağıdaki tablolarda `Upstream path` + bölüm başındaki commit ile birlikte her
dosyanın **kesin final URL'si** belirlenir. Lisans dosyaları her kaynağın
altına kopyalandı. `gh api` ile repo/commit/tree incelemesi yapıldı; OBDb org
10 sayfa (`per_page=100`) tarandı: **954 repo** içinden 72 eşleşen repo
bulundu. Lisanssız/uygunsuz adaylar kopyalanmadı ve §7/§8'de işaretlendi.

### 3.1 `commaai/opendbc` — MIT · commit `dfc2b59919384371df3ae7fcd931f86515ea9c77` (master)

Lokal kök: `data/global/opendbc/` (üst seviye DBC düz dosya adıyla + `LICENSE`
1.059 B). Toplam **14 dosya / 174.634 B**; 13/13 DBC parse → **244 mesaj /
1.856 sinyal** (Subaru 7 DBC: 68 mesaj / 425 sinyal; Tesla 4 DBC: 84 / 1.119;
Volvo 2 DBC: 92 / 312; aşağıdaki tabloda tek tek sayılar vardır).

| Upstream path | Lokal yol | Boyut (B) | Mesaj / sinyal |
| :--- | :--- | :--- | :--- |
| `opendbc/dbc/generator/subaru/_subaru_global.dbc` | `opendbc/_subaru_global.dbc` | 12739 | 27 / 189 |
| `opendbc/dbc/generator/subaru/_subaru_preglobal_2015.dbc` | `opendbc/_subaru_preglobal_2015.dbc` | 8811 | 26 / 132 |
| `opendbc/dbc/generator/subaru/subaru_forester_2017.dbc` | `opendbc/subaru_forester_2017.dbc` | 776 | 2 / 13 |
| `opendbc/dbc/generator/subaru/subaru_global_2017.dbc` | `opendbc/subaru_global_2017.dbc` | 2873 | 5 / 42 |
| `opendbc/dbc/generator/subaru/subaru_global_2020_hybrid.dbc` | `opendbc/subaru_global_2020_hybrid.dbc` | 502 | 4 / 7 |
| `opendbc/dbc/generator/subaru/subaru_outback_2015.dbc` | `opendbc/subaru_outback_2015.dbc` | 1344 | 2 / 21 |
| `opendbc/dbc/generator/subaru/subaru_outback_2019.dbc` | `opendbc/subaru_outback_2019.dbc` | 1345 | 2 / 21 |
| `opendbc/dbc/tesla_can.dbc` | `opendbc/tesla_can.dbc` | 54247 | 44 / 572 |
| `opendbc/dbc/tesla_model3_party.dbc` | `opendbc/tesla_model3_party.dbc` | 35263 | 23 / 264 |
| `opendbc/dbc/tesla_model3_vehicle.dbc` | `opendbc/tesla_model3_vehicle.dbc` | 24328 | 11 / 209 |
| `opendbc/dbc/tesla_powertrain.dbc` | `opendbc/tesla_powertrain.dbc` | 7716 | 6 / 74 |
| `opendbc/dbc/volvo_v40_2017_pt.dbc` | `opendbc/volvo_v40_2017_pt.dbc` | 13069 | 51 / 165 |
| `opendbc/dbc/volvo_v60_2015_pt.dbc` | `opendbc/volvo_v60_2015_pt.dbc` | 10562 | 41 / 147 |

Not: `opendbc/car/{subaru,tesla}/*.py`, `safety/modes/*.h`, testler ve
generator scriptleri kod olduğu için indirilmedi. `volvo_v40_2017_pt.dbc` ve
`volvo_v60_2015_pt.dbc` commaai/opendbc'teki tek Volvo DBC'leridir (Volvo'nun
tam SPA/CMA kapsaması yoktur).

### 3.2 Topluluk DBC kaynakları — 12 DBC + 4 lisans/README = 16 dosya · 4.304.926 B

| Kaynak / commit | Lisans | Dosya | Lokal yol | Boyut (B) | Not |
| :--- | :--- | :--- | :--- | ---: | :--- |
| `joshwardell/model3dbc` · `c56c113c353d09b1a5dd57677461f02fe8b7c6ca` | MIT | `Model3CAN.dbc`, `LICENSE` | `opendbc/model3dbc_Model3CAN.dbc`, `opendbc/model3dbc_LICENSE` | 322.430 + 1.069 | Model 3 CAN DBC; 159 mesaj / 2.752 sinyal |
| `kieranwood/ssm-logger` · `7413739ab99d5c7468a10b674edb5b63261965e4` | MIT | `can/forester-2012.dbc`, `LICENSE` | `opendbc/ssm-logger_forester-2012.dbc`, `opendbc/ssm-logger_LICENSE` | 13.510 + 1.068 | Subaru Forester 2012 SSM/CAN DBC; 18 mesaj / 46 sinyal |
| `tesLAXApp/tesLAX-DBCs` · `9ad39da0abdaf43907048b4a25972a57c8fdefe8` | CC-BY-SA-4.0 | 10 DBC + `LICENSE.md` (18.624) + `README.md` (3.041) | `opendbc/tesLAX/*` | 3.945.184 (+18.624 + 3.041) | Tesla Model 3 + Model S/X (2021+ ve pre-2021) DBC seti; 10/10 parse |

Toplam: model3dbc 2 dosya / 323.499 B (1 DBC 322.430 + LICENSE 1.069);
ssm-logger (opendbc kısmı) 2 dosya / 14.578 B (1 DBC 13.510 + LICENSE 1.068);
tesLAX 12 dosya / 3.966.849 B (10 DBC 3.945.184 + LICENSE.md 18.624 +
README.md 3.041). Topluluk DBC toplamı **16 dosya / 4.304.926 B** (12 DBC +
4 lisans/README); sadece DBC toplamı **12 dosya / 4.281.124 B = 1.428 mesaj /
35.747 sinyal**. commaai 13 DBC (244 mesaj / 1.856 sinyal) + topluluk 12 DBC
(1.428 / 35.747) = **25 DBC / 1.672 mesaj / 37.603 sinyal**.

| Repo | Upstream path | Lokal yol | Boyut (B) | Mesaj / sinyal |
| :--- | :--- | :--- | :--- | :--- |
| `joshwardell/model3dbc` | `Model3CAN.dbc` | `opendbc/model3dbc_Model3CAN.dbc` | 322430 | 159 / 2752 |
| `kieranwood/ssm-logger` | `can/forester-2012.dbc` | `opendbc/ssm-logger_forester-2012.dbc` | 13510 | 18 / 46 |
| `tesLAXApp/tesLAX-DBCs` | `DBCs/tesLAX_Model3_CH.dbc` | `opendbc/tesLAX/tesLAX_Model3_CH.dbc` | 363131 | 77 / 3368 |
| `tesLAXApp/tesLAX-DBCs` | `DBCs/tesLAX_Model3_VEH.dbc` | `opendbc/tesLAX/tesLAX_Model3_VEH.dbc` | 753797 | 213 / 6066 |
| `tesLAXApp/tesLAX-DBCs` | `DBCs/tesLAX_Model3_shared.dbc` | `opendbc/tesLAX/tesLAX_Model3_shared.dbc` | 209126 | 48 / 1481 |
| `tesLAXApp/tesLAX-DBCs` | `DBCs/tesLAX_ModelSX_2021plus_CH.dbc` | `opendbc/tesLAX/tesLAX_ModelSX_2021plus_CH.dbc` | 334161 | 101 / 2738 |
| `tesLAXApp/tesLAX-DBCs` | `DBCs/tesLAX_ModelSX_2021plus_PT.dbc` | `opendbc/tesLAX/tesLAX_ModelSX_2021plus_PT.dbc` | 4083 | 3 / 21 |
| `tesLAXApp/tesLAX-DBCs` | `DBCs/tesLAX_ModelSX_2021plus_VEH.dbc` | `opendbc/tesLAX/tesLAX_ModelSX_2021plus_VEH.dbc` | 816604 | 290 / 6844 |
| `tesLAXApp/tesLAX-DBCs` | `DBCs/tesLAX_ModelSX_2021plus_shared.dbc` | `opendbc/tesLAX/tesLAX_ModelSX_2021plus_shared.dbc` | 250187 | 55 / 1826 |
| `tesLAXApp/tesLAX-DBCs` | `DBCs/tesLAX_ModelSX_pre2021_CH.dbc` | `opendbc/tesLAX/tesLAX_ModelSX_pre2021_CH.dbc` | 292823 | 127 / 2330 |
| `tesLAXApp/tesLAX-DBCs` | `DBCs/tesLAX_ModelSX_pre2021_PT.dbc` | `opendbc/tesLAX/tesLAX_ModelSX_pre2021_PT.dbc` | 794430 | 291 / 6969 |
| `tesLAXApp/tesLAX-DBCs` | `DBCs/tesLAX_ModelSX_pre2021_shared.dbc` | `opendbc/tesLAX/tesLAX_ModelSX_pre2021_shared.dbc` | 126842 | 46 / 1306 |

`opendbc/` altındaki DBC dışı dosyalar (5 dosya):

| Repo | Commit | Lisans | Upstream path | Lokal yol | Boyut (B) |
| :--- | :--- | :--- | :--- | :--- | :--- |
| `commaai/opendbc` | `dfc2b59919384371df3ae7fcd931f86515ea9c77` | MIT | `LICENSE` | `opendbc/LICENSE` | 1059 |
| `joshwardell/model3dbc` | `c56c113c353d09b1a5dd57677461f02fe8b7c6ca` | MIT | `LICENSE` | `opendbc/model3dbc_LICENSE` | 1069 |
| `kieranwood/ssm-logger` | `7413739ab99d5c7468a10b674edb5b63261965e4` | MIT | `LICENSE` | `opendbc/ssm-logger_LICENSE` | 1068 |
| `tesLAXApp/tesLAX-DBCs` | `9ad39da0abdaf43907048b4a25972a57c8fdefe8` | CC-BY-SA-4.0 | `LICENSE.md` | `opendbc/tesLAX/LICENSE.md` | 18624 |
| `tesLAXApp/tesLAX-DBCs` | `9ad39da0abdaf43907048b4a25972a57c8fdefe8` | CC-BY-SA-4.0 | `README.md` | `opendbc/tesLAX/README.md` | 3041 |

`tesLAX_ModelSX_2021plus_PT.dbc` (3 mesaj / 21 sinyal) ve birkaç dosya
DbcDatabase'in `BO_`/`SG_` kapsamıyla uyumludur; 10 DBC'nin tamamı parse
edilir. Tesla Model 3/Y için `tesLAX` Model 3 seti + `model3dbc` + commaai
`tesla_model3_*`; Model S/X için `tesLAX` Model S/X setleri + commaai
`tesla_can` kullanılabilir. DBC'ler CAN sinyal decode içindir, UDS/DID/rutin
tanımı değildir.

### 3.3 `SenseiIssei/Caruspex` — MIT · commit `2f28b1a41973f5711304e7f7663133d4e21007d7` (main)

Lokal kök: `data/global/caruspex/`. Toplam **29 dosya / 352.342 B**;
`caruspex_files=29` (26 CSV + ATTRIBUTION.md + 2 lisans). Upstream ağaçta bu
markalarla ilgili tüm `data/ecus`, `data/opendbc`, `data/pids`, `data/tesla`,
`data/shapes/world_*`, `data/vehicles/world_*` dosyaları seçildi. Not:
`data/ecus/*.csv` dosyaları ECU/request adres tablolarıdır (CAN ID içerir);
bu modül bunları çalışma zamanında saymaz/okumaz, yalnız tarama sayısına
dahil eder. Hiçbir CAN ID/DID bu raporda veya Rust modülünde uydurulmaz.

| Upstream path | Lokal yol | Boyut (B) | Satır | İçerik |
| :--- | :--- | :--- | :--- | :--- |
| `LICENSE` | `caruspex/LICENSE` | 1068 | — | Caruspex MIT lisans kökü |
| `data/ecus/jlr.csv` | `caruspex/data/ecus/jlr.csv` | 4789 | 66 | JLR CAN ECU/request tablosu (66 satır; 11-bit +8 yanıt düzeni; OVMS/OBDb kaynak notları) |
| `data/ecus/subaru.csv` | `caruspex/data/ecus/subaru.csv` | 3631 | 49 | Subaru CAN ECU/request tablosu (49 satır; 11-bit +8; 2022+ 7A2/7A3 notu) |
| `data/ecus/suzuki.csv` | `caruspex/data/ecus/suzuki.csv` | 1144 | 18 | Suzuki CAN ECU/request tablosu (18 satır; ~2007+ OBD üniteleri) |
| `data/ecus/tesla.csv` | `caruspex/data/ecus/tesla.csv` | 779 | 13 | Tesla 11-bit +8 ECU/request tablosu (13 satır) |
| `data/ecus/volvo.csv` | `caruspex/data/ecus/volvo.csv` | 4070 | 52 | Volvo üç şema ECU/request tablosu (52 satır; P3 11-bit, SPA 29-bit 1DD0xxxx, ilk XC90 18DAxxF1) |
| `data/opendbc/opendbc-subaru-preglobal.csv` | `caruspex/data/opendbc/opendbc-subaru-preglobal.csv` | 1791 | 24 | opendbc Subaru pre-global (≈2015 öncesi) CAN sinyal listesi (24 satır) |
| `data/opendbc/opendbc-subaru.csv` | `caruspex/data/opendbc/opendbc-subaru.csv` | 1708 | 26 | opendbc Subaru global CAN sinyal listesi (26 satır) |
| `data/opendbc/opendbc-tesla-model-x-hw4.csv` | `caruspex/data/opendbc/opendbc-tesla-model-x-hw4.csv` | 1229 | 17 | opendbc Tesla Model X HW4 CAN sinyal listesi (17 satır) |
| `data/opendbc/opendbc-tesla-s-x.csv` | `caruspex/data/opendbc/opendbc-tesla-s-x.csv` | 1467 | 20 | opendbc Tesla Model S/X CAN sinyal listesi (20 satır) |
| `data/pids/ATTRIBUTION.md` | `caruspex/data/pids/ATTRIBUTION.md` | 6983 | 124 | PID paketlerinin kaynak/lisans atıf dosyası (124 satır; Wikipedia CC BY-SA 4.0 vb.) |
| `data/pids/LICENSE-subaru-obd2-gauge` | `caruspex/data/pids/LICENSE-subaru-obd2-gauge` | 1070 | 21 | Subaru obd2-gauge PID paketi MIT lisansı |
| `data/pids/jaguar-i-pace.csv` | `caruspex/data/pids/jaguar-i-pace.csv` | 3514 | 46 | Jaguar I-Pace BECM batarya PID paketi (46 satır; Iternio/OVMS türevi) |
| `data/pids/subaru-solterra-cells.csv` | `caruspex/data/pids/subaru-solterra-cells.csv` | 1414 | 26 | Subaru Solterra 2022–2024 hücre/termal PID paketi (26 satır; 96 hücre) |
| `data/pids/subaru-solterra-more.csv` | `caruspex/data/pids/subaru-solterra-more.csv` | 3291 | 40 | Subaru Solterra ek batarya/şarj/12V PID paketi (40 satır) |
| `data/pids/subaru-solterra.csv` | `caruspex/data/pids/subaru-solterra.csv` | 1532 | 25 | Subaru Solterra durum PID paketi (25 satır; OBDb dışı sayısal durumlar) |
| `data/pids/subaru-xv-2016.csv` | `caruspex/data/pids/subaru-xv-2016.csv` | 2098 | 31 | Subaru XV/Crosstrek 2016 2.0i (FB20/TR580) şanzıman PID paketi (31 satır) |
| `data/pids/tesla-model3-y.csv` | `caruspex/data/pids/tesla-model3-y.csv` | 3798 | 51 | Tesla Model 3/Y CAN broadcast değerleri PID paketi (51 satır; ücretsiz OBD-II yanıtı yok notu) |
| `data/shapes/world_jlr.csv` | `caruspex/data/shapes/world_jlr.csv` | 114668 | 239 | JLR (+Lotus) gövde/nesil şekil tablosu (239 satır) |
| `data/shapes/world_subaru.csv` | `caruspex/data/shapes/world_subaru.csv` | 17431 | 50 | Subaru gövde/nesil şekil tablosu (50 satır) |
| `data/shapes/world_suzuki.csv` | `caruspex/data/shapes/world_suzuki.csv` | 63262 | 127 | Suzuki gövde/nesil şekil tablosu (127 satır) |
| `data/shapes/world_tesla.csv` | `caruspex/data/shapes/world_tesla.csv` | 1705 | 6 | Tesla gövde/nesil şekil tablosu (6 satır) |
| `data/shapes/world_volvo.csv` | `caruspex/data/shapes/world_volvo.csv` | 21992 | 91 | Volvo gövde/nesil şekil tablosu (91 satır) |
| `data/tesla/LICENSE-model3dbc` | `caruspex/data/tesla/LICENSE-model3dbc` | 1069 | 21 | joshwardell/model3dbc MIT lisans kopyası |
| `data/vehicles/world_jlr.csv` | `caruspex/data/vehicles/world_jlr.csv` | 38935 | 242 | JLR (+Lotus) araç/nesil eşleşmeleri (242 satır; Wikipedia CC BY-SA 4.0 satır kaynaklı) |
| `data/vehicles/world_subaru.csv` | `caruspex/data/vehicles/world_subaru.csv` | 11233 | 53 | Subaru araç/nesil eşleşmeleri (53 satır) |
| `data/vehicles/world_suzuki.csv` | `caruspex/data/vehicles/world_suzuki.csv` | 16504 | 128 | Suzuki araç/nesil eşleşmeleri (128 satır) |
| `data/vehicles/world_tesla.csv` | `caruspex/data/vehicles/world_tesla.csv` | 2923 | 8 | Tesla araç/nesil eşleşmeleri (8 satır) |
| `data/vehicles/world_volvo.csv` | `caruspex/data/vehicles/world_volvo.csv` | 17244 | 96 | Volvo araç/nesil eşleşmeleri (96 satır) |

Not: Caruspex'te `data/dtc/` yalnız `uncertain.md` içerir; bu markalara özel
DTC CSV'si yoktur. `data/pids/ATTRIBUTION.md` kaynak/lisans atıflarını listeler
(Wikipedia CC BY-SA 4.0, OVMS, Iternio, joshwardell/model3dbc vb.);
`jaguar-i-pace.csv` Iternio/OVMS türevidir, `subaru-xv-2016.csv` ve
`tesla-model3-y.csv` topluluk kaynaklarına dayanır. `shapes/world_jlr.csv`
Lotus satırlarını da içerir (JLR grubu şablonu).

### 3.4 OBDb (`github.com/OBDb/*`, CC-BY-SA-4.0) — 72 repo · 280 dosya · 4.670.062 B

Lokal kök: `data/global/obdb/<Repo>/` (`signalsets/v3/default.json`,
`generations.yaml`, `README.md`, `LICENSE`). 72 repo commit-pinli indirildi
(her repo için tam commit SHA, `default.json` baytı, komut/sinyal, durum ve
diğer dosya baytları **Ek A**'da). Dosya türü dağılımı: `default.json` 72
dosya / 2.847.815 B; `generations.yaml` 64 dosya / 239.573 B (8 temel repoda
yok: `Jaguar`, `Land-Rover`, `Landrover`, `Polestar`, `Subaru`, `Suzuki`,
`Tesla`, `Volvo`); `README.md` 72 dosya / 132.234 B; `LICENSE` 72 dosya /
1.450.440 B (20.145 B CC-BY-SA-4.0 metni ×72). Hiçbir dosya 2 MB sınırını
aşmadı (skip listesi boş); en büyük signalset `Suzuki` 374.677 B.

| Grup | Repo | Dolu | Boş | Komut | Sinyal | Boş repolar |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| Subaru | 13 | 11 | 2 | 1816 | 2171 | `Subaru-Baja`, `Subaru-WRX-STI` |
| Suzuki | 13 | 8 | 5 | 611 | 2375 | `Maruti-Suzuki-Fronx-Delta`, `Suzuki-Alto`, `Suzuki-Dzire`, `Suzuki-Grand-Vitara`, `Suzuki-Ignis` |
| Volvo | 20 | 13 | 7 | 2345 | 2823 | `Volvo-C30`, `Volvo-EX30`, `Volvo-S70`, `Volvo-V70`, `Volvo-V90-Cross-Country`, `Volvo-V90CC`, `Volvo-XC40-T4-Recharge` |
| Polestar | 4 | 3 | 1 | 604 | 918 | `Polestar-3` |
| Land Rover | 9 | 7 | 2 | 1156 | 1425 | `Land-Rover-LR3`, `Landrover` |
| Jaguar | 7 | 7 | 0 | 660 | 828 | — |
| Tesla | 6 | 0 | 6 | 0 | 0 | `Tesla`, `Tesla-Cybertruck`, `Tesla-Model-3`, `Tesla-Model-S`, `Tesla-Model-X`, `Tesla-Model-Y` |
| **Toplam** | 72 | 49 | 23 | 7192 | 10540 | 23 boş repo |

Notlar: `Volvo` (189.769 B, 509/808) ve `Polestar` (192.063 B, 509/808)
jenerik repoları neredeyse aynı signalset'i paylaşır. `Tesla` + `Tesla-*`
repolarının tamamı boş (0 komut) olduğundan Tesla OBDb katkısı yoktur;
`Polestar-4` yalnız 1 komut / 1 sinyal içerir; `Polestar-3` boştur. Katalogda
ayrı aile açılmayan ama OBDb'de bulunan repolar: `Subaru-Baja`,
`Subaru-Tribeca`, `Maruti-Suzuki-Fronx-Delta`, `Suzuki-Dzire`,
`Suzuki-Grand-Vitara`, `Suzuki-Splash`, `Suzuki-XL7`, `Volvo-C30`, `Volvo-S40`,
`Volvo-S70`, `Volvo-S80`, `Volvo-V50`, `Volvo-V60`, `Volvo-V70`, `Volvo-V90CC`,
`Land-Rover-LR3`, `Land-Rover-LR4`, `Jaguar-F-TYPE`, `Jaguar-XK` — veri
ağaçta durur, `obdb_repos`/`obdb_commands`/`obdb_signals` sayılır. OBDb'de
özel repo bulunmayan hedef aileler: Suzuki S-Cross, Celerio, Across/Swace;
Volvo EX90; Jaguar XE; Subaru Levorg; Tesla (repolar var ama boş).

### 3.5 DTC kaynakları — 22 dosya / 279.258 B (`dtc_files=10`, diğer 12)

Base URL: `https://raw.githubusercontent.com/<repo>/<commit>/<upstream path>`.

| Kaynak / commit | Lisans | Upstream path → lokal yol | Boyut (B) | Kayıt |
| :--- | :--- | :--- | ---: | ---: |
| `kierandrewett/obd` · `687ad3ce83259e92373c12cc2b4c72ac44ea2fa1` | MIT | `dtc_codes/jaguar.json` → `dtc/kierandrewett_jaguar.json` | 15.050 | 272 |
| aynı | MIT | `dtc_codes/land rover.json` → `dtc/kierandrewett_landrover.json` | 2.877 | 54 |
| aynı | MIT | `dtc_codes/subaru.json` → `dtc/kierandrewett_subaru.json` | 11.203 | 202 |
| aynı | MIT | `dtc_codes/suzuki.json` → `dtc/kierandrewett_suzuki.json` | 535 | 10 |
| aynı | MIT | `dtc_codes/volvo.json` → `dtc/kierandrewett_volvo.json` | 24.423 | 416 |
| aynı | MIT | `LICENSE` → `dtc/kierandrewett_LICENSE.txt` | 1.071 | — |
| `parhipov/OBDScanner` · `af1ca44704281e1ff3e2ed84cb55bd92dd9bb996` | MIT | `core/data/dtc/subaru.json` → `dtc/parhipov_subaru.json` | 16.420 | 93 kod (`set`/`source`/`codes`; Wal33D türevi) |
| aynı | MIT | `core/data/dtc/suzuki.json` → `dtc/parhipov_suzuki.json` | 2.852 | 17 kod |
| aynı | MIT | `LICENSE` → `dtc/parhipov_LICENSE.txt` | 1.071 | — |
| aynı | MIT | `core/data/licenses/dtc-database-mit.txt` → `dtc/parhipov_dtc_LICENSE.txt` | 1.078 | — |
| `dalathegreat/Battery-Emulator` · `fa587267c16976ebf477fdbf35f504a378abf7c2` | GPL-3.0 | `web_data/dtc/jaguar_ipace_dtc.json` → `dtc/dalathegreat_jaguar_ipace_dtc.json` | 4.030 | 47 (liste) |
| aynı | GPL-3.0 | `web_data/dtc/tesla_model3y_dtc.json` → `dtc/dalathegreat_tesla_model3y_dtc.json` | 71.586 | 546 (liste) |
| aynı | GPL-3.0 | `web_data/dtc/volvo_SPA_dtc.json` → `dtc/dalathegreat_volvo_SPA_dtc.json` | 2.780 | 22 (liste) |
| aynı | GPL-3.0 | `LICENSE` → `dtc/dalathegreat_LICENSE.txt` | 35.149 | — |
| `driveforgelabs/vehicle-db` · `f8900a7ec7f29a33d25a4d0fadb6d3a37e4760f7` | MIT | `data/dtc/jaguar.tsv` → `dtc/driveforgelabs_jaguar.tsv` | 14.014 | 163 veri satırı (non-JSON) |
| aynı | MIT | `data/dtc/subaru.tsv` → `dtc/driveforgelabs_subaru.tsv` | 9.101 | 93 veri satırı (non-JSON) |
| aynı | MIT | `data/dtc/suzuki.tsv` → `dtc/driveforgelabs_suzuki.tsv` | 1.562 | 17 veri satırı (non-JSON) |
| aynı | MIT | `LICENSE` → `dtc/driveforgelabs_LICENSE.txt` | 1.085 | — |
| `dsoprea/DtcLookup` · `450f48cf61729ef143ce5483f6f6ff0fe891a74e` | GPL-2.0 | `dtc/resource/lists/codes-Jaguar.txt` → `dtc/dsoprea_jaguar.txt` | 32.557 | 672 kod satırı (non-JSON) |
| aynı | GPL-2.0 | `dtc/resource/lists/codes-Landrover.txt` → `dtc/dsoprea_landrover.txt` | 7.719 | 151 kod satırı (non-JSON) |
| aynı | GPL-2.0 | `dtc/resource/lists/codes-Subaru.txt` → `dtc/dsoprea_subaru.txt` | 5.002 | 92 kod satırı (non-JSON) |
| aynı | GPL-2.0 | `LICENSE` → `dtc/dsoprea_LICENSE.txt` | 18.093 | — |
| `Libre-Diagnosctic/libre-automotive-diagnostic` · `9c391ea5abf308b0691b60d647d1f30c02835235` | AGPL-3.0 | 179 blob tarandı; `assets/manufacturer_specific_dtc/` yalnız audi/bmw/ford/honda/hyundai/kia/mazda/nissan/toyota/volkswagen → **bu markalar için dosya yok** | 0 indirildi | 0 |
| `HaulLogic/obd2-core` · `8470fdc625f94b503b8db6d989bd89df8ca91c49` | NOASSERTION (MIT + Apache-2.0) | 138 blob tarandı; bu markalara ait veri yolu **yok** | 0 indirildi | 0 |

Toplam ham DTC kaydı: **1.679 JSON kaydı** (954 + 110 + 615; dedupe edilmedi,
kaynaklar arasında tekrar olabilir) + **non-JSON 273 TSV veri satırı + 915
TXT kod satırı** (672 + 151 + 92 = 915). Hiçbiri Automotive-9/`obd.rs`
sözlüğüne işlenmedi (paylaşılan dosyalar bu iş paketinde yasak) ve Türkçe
çeviri/dedupe yapılmadı. Lisanslar: MIT, GPL-3.0, GPL-2.0 (karışık; veri
lokal/gitignored, lisans dosyaları yanında).

### 3.6 Topluluk PID / ECU kaynakları — 11 dosya / 214.840 B (`pids/`)

| Repo | Commit | Lisans | Upstream path | Lokal yol | Boyut (B) | İçerik |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| `Iternio-Planning-AB/ev-obd-pids` | `1cb4f34b1d50208d99de5a0d019667a5340f9f25` | Apache-2.0 | `LICENSE` | `pids/ev-obd-pids/LICENSE` | 11357 | Apache-2.0 lisans metni |
| `Iternio-Planning-AB/ev-obd-pids` | `1cb4f34b1d50208d99de5a0d019667a5340f9f25` | Apache-2.0 | `jaguar/README.md` | `pids/ev-obd-pids/jaguar/README.md` | 219 | Iternio Jaguar I-Pace PID paketi kaynak notu |
| `Iternio-Planning-AB/ev-obd-pids` | `1cb4f34b1d50208d99de5a0d019667a5340f9f25` | Apache-2.0 | `jaguar/ipace2019.json` | `pids/ev-obd-pids/jaguar/ipace2019.json` | 2289 | Iternio Jaguar I-Pace 2019 batarya/şarj PID JSON (14 üst anahtar) |
| `Iternio-Planning-AB/ev-obd-pids` | `1cb4f34b1d50208d99de5a0d019667a5340f9f25` | Apache-2.0 | `jaguar/ipace2021.json` | `pids/ev-obd-pids/jaguar/ipace2021.json` | 2743 | Iternio Jaguar I-Pace 2021 batarya/şarj PID JSON (14 üst anahtar) |
| `parhipov/OBDScanner` | `af1ca44704281e1ff3e2ed84cb55bd92dd9bb996` | MIT | `core/data/cars/subaru.json` | `pids/parhipov_cars_subaru.json` | 37785 | parhipov Subaru araç tanımı (`core/data/cars/subaru.json`): 11 model, 18 komut, 3 özellik (dialect/araç tanımı) |
| `parhipov/OBDScanner` | `af1ca44704281e1ff3e2ed84cb55bd92dd9bb996` | MIT | `core/data/cars/suzuki.json` | `pids/parhipov_cars_suzuki.json` | 7377 | parhipov Suzuki araç tanımı: 6 model, 0 komut, 3 özellik |
| `parhipov/OBDScanner` | `af1ca44704281e1ff3e2ed84cb55bd92dd9bb996` | MIT | `core/data/cars/obdb/subaru.json` | `pids/parhipov_obdb_subaru.json` | 132133 | parhipov OBDb→araç dönüşüm artefaktı (`obdb/subaru.json`): 217 komut (OBDb Subaru-Outback kaynaklı) |
| `parhipov/OBDScanner` | `af1ca44704281e1ff3e2ed84cb55bd92dd9bb996` | MIT | `core/data/cars/obdb/suzuki.json` | `pids/parhipov_obdb_suzuki.json` | 142 | parhipov OBDb→araç artefaktı (`obdb/suzuki.json`): 0 komut (boş) |
| `kieranwood/ssm-logger` | `7413739ab99d5c7468a10b674edb5b63261965e4` | MIT | `LICENSE` | `pids/ssm-logger/LICENSE` | 1068 | kieranwood/ssm-logger MIT lisansı |
| `kieranwood/ssm-logger` | `7413739ab99d5c7468a10b674edb5b63261965e4` | MIT | `README.md` | `pids/ssm-logger/README.md` | 17236 | ssm-logger README (SSM protokol/PID notları, 17.236 B) |
| `kieranwood/ssm-logger` | `7413739ab99d5c7468a10b674edb5b63261965e4` | MIT | `sdcard/logcfg.txt` | `pids/ssm-logger/logcfg.txt` | 2491 | ssm-logger SSM log yapılandırması (2.491 B) |

Not: `parhipov/OBDScanner` araç tanımlarındaki Subaru 18 komutu (ör. CVT sıcaklığı
gibi OBDb/forum kaynaklı PID'ler) ve `core/data/cars/obdb/subaru.json`
217 komutu OBDb türevidir; Suzuki araç tanımında komut yoktur. Iternio
`jaguar/ipace2019.json` + `ipace2021.json` Jaguar I-Pace batarya/şarj
PID'leridir (Apache-2.0). `kieranwood/ssm-logger` `logcfg.txt` + README SSM
protokol/PID notlarıdır; Python kodu indirilmedi. Caruspex
`data/pids/jaguar-i-pace.csv` Iternio/OVMS türevi, `subaru-solterra*.csv` ve
`tesla-model3-y.csv` topluluk kaynaklı PID paketleridir (bkz. §3.3).

---

## 4. Entegrasyon ve API özeti

Dosya: `crates/openlaunch-core/src/oem_global.rs` (yalnız bu dosya + bu rapor
+ gitignored `data/global/` eklendi/değiştirildi; `lib.rs` zaten
`pub mod oem_global;` içeriyordu, dokunulmadı). Yeni harici crate bağımlılığı
yok (std-only, offline testler).

| Öğe | İmza / davranış |
| :--- | :--- |
| `GlobalTier` | `#[derive(Clone, Copy, Debug, PartialEq, Eq)] pub enum GlobalTier { A, B }`; `as_str() -> &'static str` (`"A"`/`"B"`) |
| `GlobalModel` | `#[derive(Clone, Copy, Debug, PartialEq, Eq)]`; alanlar `id`, `brand`, `model`, `years`, `platform`, `tier` (`&'static str` / `GlobalTier`) |
| `GLOBAL_MODELS` | `pub static &[GlobalModel]`: 49 kayıt (37 A + 12 B); marka sırası `subaru`, `suzuki`, `volvo`, `polestar`, `land-rover`, `jaguar`, `tesla`; id'ler tekil lowercase-kebab ve marka önekli (`subaru-`, `suzuki-`, `volvo-`, `polestar-`, `land-rover-`, `jaguar-`, `tesla-`) |
| `GLOBAL_BRANDS` | `pub const &[&str]`: yedi kanonik marka kimliği (DTC lookup ve rapor sırası) |
| `tier_a_models()` / `tier_b_models()` | `Vec<&'static GlobalModel>`; sırasıyla 37 / 12 |
| `models_by_brand(brand)` | Case-insensitive, trim; bilinmeyen/boş marka → boş `Vec` |
| `model_by_id(id)` | Case-insensitive, trim; bulunamazsa `None` |
| `GlobalSources` | `#[derive(Clone, Debug, PartialEq)]`; alanlar `root`, `dbc_files`, `dbc_messages`, `dbc_signals`, `caruspex_files`, `obdb_repos`, `obdb_commands`, `obdb_signals`, `dtc_files`, `other_files` (hepsi `usize`/`String`); `to_json() -> Json` aynı 10 alan |
| `scan_global_dir(dir: &str) -> Result<GlobalSources>` | Özyinelemeli, sıralı tarama. `*.dbc` (case-insensitive) → `DbcDatabase::parse` (dosya her durumda sayılır; parse başarısızsa mesaj/sinyal eklemez). `caruspex` yol bileşeni altındaki DBC olmayan dosyalar → `caruspex_files`. `obdb` bileşeni altındaki `default.json` → `obdb_repos` + `ObdbFile::parse` komut/sinyal (bozuk/okunamazsa repo sayılır, 0 ekler). `dtc` bileşeni altındaki `*.json` → `dtc_files` (parse edilmez). Kalan her şey → `other_files`. Eksik/okunamayan/dizin olmayan yol → `Err(Error::Io)` |
| `global_report_json(Option<&GlobalSources>) -> Json` | Deterministik nesne: `models_total`, `tier_a_total`, `tier_b_total`, `brands` (`[{brand, models, tier_a, tier_b}]`, ilk görülme sırası yukarıdaki 7 marka), `models` (`[{id, brand, model, years, platform, tier}]`), opsiyonel `sources` (`GlobalSources::to_json()`) |
| `global_dtc_lookup(&Auto9Db, code: &str) -> Vec<(String, String)>` | `GLOBAL_BRANDS` → `automotive9::brand_manufacturers` → `lookup_named`; çift bazında dedupe, sıra korumalı. Bugün yedi marka da eşlenmediği için her zaman boş; ileride eşleme/sözlük eklenirse otomatik çalışır |

CLI entegrasyon notu (ana agent için): paylaşılan
`crates/openlaunch-cli/src/main.rs` bu worktree'de değiştirilmedi. Ana agent
`oem-global` alt komutunu
`openlaunch-core::oem_global::{global_report_json, scan_global_dir,
global_dtc_lookup, GLOBAL_MODELS, GLOBAL_BRANDS, GlobalTier, GlobalModel,
GlobalSources, tier_a_models, tier_b_models, models_by_brand, model_by_id}`
çağrılarıyla bağlayabilir; JSON raporu `global_report_json(sources.as_ref())`
doğrudan `json::stringify` ile serileştirilebilir. `data/global` gitignored ve
symlink `data -> ...` üzerinden çalışır; smoke testi `data/global` ve
`../../data/global` yollarını dener, veri yoksa erken döner (CI'da veri
bağımlılığı yoktur). Öneri: `oem-global <dir> [dtc <code> [auto9_dir]]`
(SELECT çıktısı `count=0` bugün; eşleme eklenince otomatik dolar).

---

## 5. DTC lookup kanıtı

`global_dtc_lookup(&auto9, code)` gerçek `data/automotive9/` yüklemesiyle
(`Auto9Db::load`, 10 marka / 31.268 normalize kod):

| Kod | Girdi | Sonuç | Açıklama |
| :--- | :--- | :--- | :--- |
| `P0300` | `"P0300"`, `" p0300 "` | `[]` | Yedi marka da `brand_manufacturers`'da yok; GM/Honda vb. sözlükleri sızmaz |
| `P99999` | `"P99999"` | `[]` | Bilinmeyen kod |

`data/automotive9/` marka listesi: AlfaRomeo, BMW, Chrysler, Fiat, Ford, GM,
Honda, Mitsubishi, Nissan, Volkswagen (10). `Subaru`, `Suzuki`, `Volvo`,
`Polestar`, `Land Rover`, `Jaguar`, `Tesla` için `manufacturer_codes` →
`None`. Sentetik test `Auto9Db` fixture'ı GM + yedi marka adlı sözlükler
(Subaru/Suzuki/Volvo/Polestar/Land Rover/Jaguar/Tesla) kurar; bugün
`brand_manufacturers` yedisi için boş olduğundan lookup `[]` döner, GM-only
sözlük asla sızmaz; eşleme eklenirse testin koşullu dalı beklenen çiftleri
doğrular. Lokaldeki 10 DTC JSON (1.679 ham kayıt) ve non-JSON 1.188 satır
(273 TSV + 915 TXT) yalnız `data/global/dtc/` altında referans olarak durur;
`dtc_resolver.rs`/Automotive-9/`obd.rs` paylaşılan dosyaları bu iş paketinde
değiştirilmediği için sözlüklere işlenmedi.

---

## 6. Test kanıtları

Çalıştırılan komutlar (worktree `/home/kemal/Desktop/wt-global`,
`export PATH="$HOME/.cargo/bin:$PATH"`):

```text
cargo test --offline --locked -p openlaunch-core oem_global -- --nocapture
  → running 5 tests
    oem_global::tests::catalog_has_unique_ids_valid_brands_and_tiers ... ok
    oem_global::tests::scan_global_dir_aggregates_dbc_caruspex_obdb_dtc_and_other_files ... ok
    oem_global::tests::global_report_json_is_deterministic_and_carries_sources ... ok
    oem_global::tests::global_dtc_lookup_respects_brand_mapping_and_ignores_other_manufacturers ... ok
    oem_global::tests::real_data_global_smoke ... ok
  → test result: ok. 5 passed; 0 failed; 0 ignored; 0 measured; 329 filtered out; finished in 1.28s

cargo test --workspace --offline --locked
  → openlaunch-cli (main.rs): 40 passed; 0 failed
  → openlaunch-core: 334 passed; 0 failed; 0 ignored; finished in 13.11s
  → bin/doc-test hedefleri: 0 passed; 0 failed
```

Smoke çıktısı (özet):

```text
oem_global smoke: root=../../data/global dbc_files=25 dbc_messages=1672 dbc_signals=37603 caruspex_files=29 obdb_repos=72 obdb_commands=7192 obdb_signals=10540 dtc_files=10 other_files=236
oem_global source: caruspex caruspex_files=29
oem_global source: dtc dtc_files=10 other_files=12
oem_global source: obdb obdb_repos=72 obdb_commands=7192 obdb_signals=10540 other_files=208
oem_global source: opendbc dbc_files=25 dbc_messages=1672 dbc_signals=37603 other_files=5
oem_global source: pids other_files=11
oem_global obdb: 23 repo EMPTY commands=0 signals=0 (yukarıda listelendi)
oem_global parse: dbc_parsed=25 dbc_failed=0 obdb_parsed=72 obdb_empty=23 obdb_failed=0
oem_global auto9: dir=../../data/automotive9 total=31268 manufacturers=10 Subaru=None Suzuki=None Volvo=None Polestar=None LandRover=None Jaguar=None Tesla=None
```

Testlerde sentetik `TempTree` fixture'ları kullanılır (DBC 2 mesaj/4 sinyal
×2 + 1 bozuk; 3 OBDb repo: 2 geçerli + 1 bozuk; 2 Caruspex, 2 DTC JSON, 8
diğer dosya). Gerçek veri testi `data/global` yoksa erken döner; normal birim
testleri `data/` ağacından bağımsızdır. DTC lookup testi GM + yedi marka adlı
fixture sözlükleriyle dolu bir `Auto9Db` kurar; bugünkü eşlemesiz durumu ve
GM sızmamasını doğrular. `scan_global_dir` testi eksik yol ve dosya yolunun
`Error::Io` döndürdüğünü, boş dizinin sıfır sayaç döndürdüğünü doğrular.

Değişen/eklenen dosyalar: `crates/openlaunch-core/src/oem_global.rs` (yeni
içerik), `docs/gaps_global.md` (yeni), `data/global/**` (gitignored, 372 dosya
/ 9.996.062 B). Paylaşılan dosya değiştirilmedi.

---

## 7. Gap listesi ve engeller

| # | Eksik | Durum | Etki / not |
| :---: | :--- | :--- | :--- |
| 1 | Global markalar ECU JSON / ddt4all projesi | **0** — `BLOCKED-USER-SEARCH` | `data/ddt4all/` 185 proje girdisi / 5.674 ECU JSON içinde bu markalar yok; ECU DID/rutin/aktüatör tanımı yok; `ecu-json` / `oem-search` bu markalar için boş |
| 2 | ODX/PDX / OEM kapalı tanı yazılımları | **0** — `BLOCKED-USER-SEARCH` | JLR Pathfinder/SDD, Volvo VIDA, Suzuki SDT, Subaru SSM-III/Select Monitor, Tesla Toolbox kapalı kaynak ticari yazılımlar; ikililer/kod kopyalanmadı, kullanılmadı. Kamuya açık lisanslı ODX/PDX bulunamadı |
| 3 | Automotive-9 DTC sözlüğü (7 marka) | **0** — `BLOCKED-USER-SEARCH` | Automotive-9'da yedi marka için sözlük/eşleme yok (`brand_manufacturers` boş); `global_dtc_lookup` daima boş. Yerelde 10 DTC JSON (1.679 ham kayıt) + 273 TSV + 915 TXT var; hiçbiri `dtc_resolver`/paylaşılan sözlüğe işlenmedi (paylaşılan dosyalar yasak), dedupe/TR çevirisi yok |
| 4 | DID / rutin / aktüatör / seed-key parametreleri | **0** (yapılandırılmış) | `seedkey.rs` 16 algo; bu markalara özel algo yok (`xor`/`array-reverse` genel yardımcılar); ECU başına parametre tablosu yok. `functions.rs`/`actuation.rs` 21 guided + 10 actuation simülatör rayı; bu markalara özel rutin/aktüatör verisi yok |
| 5 | CAN/DBC kapsamı | Kısmi (Tesla güçlü) | 25 DBC parse (1.672 mesaj / 37.603 sinyal): Tesla 4 commaai + 1 model3dbc + 10 tesLAX (Model 3 + Model S/X), Subaru 7 commaai + 1 ssm-logger, Volvo 2 commaai. **Suzuki, Jaguar, Land Rover, Polestar için DBC yok**; Volvo SPA/CMA DBC kapsaması yok; DBC'ler sinyal decode içindir, UDS/DID/rutin tanımı değildir |
| 6 | OBDb model kapsaması | Kısmi | 72 repo (49 dolu, 23 boş). **Tesla 6/6 boş**; `Polestar-3` boş, `Polestar-4` 1 komut; Suzuki 5 boş; Volvo 7 boş; `Land-Rover-LR3`/`Landrover` boş. S-Cross/Celerio/Across/EX90/XE/Levorg için özel repo yok; 8 temel repoda `generations.yaml` eksik |
| 7 | EV/şarj/batarya verisi | Kısmi | Solterra/I-Pace/Tesla/Polestar/EX30-EX90 için PID/DTC/DBC parçaları var (Caruspex `subaru-solterra*.csv`, `tesla-model3-y.csv`, `jaguar-i-pace.csv`; Iternio I-Pace JSON; Battery-Emulator DTC JSON). Battery-Emulator'ın Tesla/Volvo SPA/Jaguar I-Pace BMS C++ kodları (CAN çerçeve tanımları) veri dosyası olmadığından alınmadı; yapılandırılmış BMS DID/şarj rutini yok |
| 8 | Gerçek araç doğrulaması | **BLOCKED-HARDWARE** | Gerçek adaptör/araç koşusu yok; simülatör ve parse testleriyle sınırlı; hiçbir DID/rutin/aktüatör/CAN ID'si bu raporda iddia edilmedi |
| 9 | Lisans / köken riski | Dikkat | OBDb CC-BY-SA-4.0; tesLAX CC-BY-SA-4.0; Battery-Emulator GPL-3.0; dsoprea GPL-2.0; Iternio Apache-2.0; MIT (commaai, Caruspex, model3dbc, ssm-logger, kierandrewett, parhipov, driveforgelabs); Caruspex shapes/vehicles dosyaları Wikipedia CC BY-SA 4.0 atıflı. Veri lokal/gitignored, lisans dosyaları yanında; kamu dağıtımından önce lisans uyumu netleştirilmeli |
| 10 | Katalog vs veri eşlemesi | Bilinçli | OBDb'deki bazı repolar katalogda ayrı aile değil (§3.4); Tesla OBDb boş olduğu için Tesla model aileleri DBC/DTC/PID katmanıyla örtülür; katalog 49 hedef aileye odaklıdır |

---

## 8. 2. tur arama notları (eksik ECU JSON / ODX / PDX / DTC / seed-key)

İkinci turda GitHub repo/tree aramaları ve doğrudan tree incelemeleri yapıldı
(`gh api search/repositories`, `gh api repos/.../git/trees`); bulunan adaylar
ve neden kullanılmadığı:

| Repo / commit | Bulgu | Neden kopyalanmadı |
| :--- | :--- | :--- |
| `petrpatek/obd2-mcp-server` · `03d351e7cc33c0985ca816716273804d9bb24bfc` | `src/obd2_mcp/dtc_db/subaru/{codes,index,procedures,submodels}.json` (Subaru ~52 KB) | Repo lisansı **yok**; lisanssız çoğaltma riski nedeniyle indirilmedi |
| `openvehicles/Open-Vehicle-Monitoring-System-3` · `85e306ae1d4972de5b075fb13dba9ca764da4d81` | `vehicle_jaguaripace/.../ipace_obd_pids.h` (6.196 B), `vehicle_subaru_solterra/*`, `vehicle_teslamodel3/*`, `vehicle_teslamodels/*` | Lisans **NOASSERTION**; Caruspex `jaguar-i-pace.csv` ve `subaru-solterra*.csv` MIT kapsamında OVMS/Iternio türevlerini zaten içeriyor; orijinal kod alınmadı |
| `wal33d/dtc-database` · `57d1e94e08f762d0d53eec8c78305b46fdee9d49` | MIT; `data/source-data/{jaguar,subaru,suzuki}_codes.txt` (7.137 + 5.164 + 817 B) | Kaynak MIT; aynı veri `driveforgelabs` TSV + `parhipov` JSON türevleriyle zaten alındı; orijinal ek olarak indirilmedi (not) |
| `Sebastian-Gebus/volvo-p3-dashboard` · `a1e510ee484c3d95ccb277ad45866cb0c5ede9bb` | MIT; 139 KB repo, yalnız kod + LICENSE | Veri dosyası yok (CAN tanımları kaynak kod içinde); kopyalanmadı |
| `ifmeidan/ex-30-driver-display` · `c42ae4071330cef48cb38a4393b6fd0b1092ec02` | MIT; EX30 ekran projesi, veri dosyası yok (font lisansı hariç) | Veri dosyası yok; kod alınmadı |
| `lostconsequently/Suzuki-SDL-Viewer` · `fcba84e18f0ae674967dd7f9488866f4d313d890` | MIT; Suzuki SDL görüntüleyici, yalnız kod + LICENSE | Veri dosyası yok; kod alınmadı |
| `aster94/Keyword-Protocol-2000` · (GPL-3.0) | Suzuki KWP2000 Arduino kodu | Kod; veri dosyası yok; alınmadı |
| `mcirish/TeslaModelS_RefreshCAN.dbc` | 2 KB repo; Tesla Model S refresh DBC | Lisans **yok**; indirilmedi |
| `amund7/CANBUS-Analyzer`, `HakugyoMyon/Model3-CAN-Bus-Simulation`, `abdullahalhamidi/Tesla-Can-Communication` | Tesla CAN analiz/simülasyon repoları | Lisans **yok / NOASSERTION**; indirilmedi |
| `EinsPommes/tesla-can-decoder` · `432c1aa2760a2389b4360d2c3c87ae34cc9b24ca` | MIT; Python CAN decoder kodu, DBC verisi yok | Kod; veri dosyası yok |
| `vtl/volvo-cem-cracker` · (GPL-3.0) | Volvo CEM açma kodu | Kod/firmware aracı; diyagnostik veri değil, alınmadı |
| `rpkish/Subduino-SSM`, `src0x/LibSSM2`, `surtaeff/subaru-ssm-dashboard` | Subaru SSM kodu (GPL-2.0 / GPL-3.0) | Kod ağırlıklı, veri dosyası yok; alınmadı |
| `dalathegreat/Battery-Emulator` (yukarıda §3.5) | GPL-3.0; `web_data/dtc/*.json` alındı; `Software/src/battery/{JAGUAR-IPACE,TESLA,VOLVO-SPA}*.cpp/.h` ve test CAN logları (866/566 B) | C++ BMS/CAN kodu ve log; veri seti kapsamı dışında bırakıldı, yalnız DTC JSON'ları alındı |
| `peyo/dtc-and-vin-data` · `91c6aaa952b5806b00cd5e1aeecfb5099ba1d2a8` | Lisans yok; bu markalara ait yol bulunamadı | İndirilmedi |
| `Libre-Diagnosctic/libre-automotive-diagnostic` · `9c391ea5abf308b0691b60d647d1f30c02835235` | AGPL-3.0; manufacturer_specific_dtc içinde bu markalar yok | 0 indirildi |
| `HaulLogic/obd2-core` · `8470fdc625f94b503b8db6d989bd89df8ca91c49` | NOASSERTION; bu markalar için DTC verisi yok | 0 indirildi |
| `Iternio-Planning-AB/ev-obd-pids` · `1cb4f34b1d50208d99de5a0d019667a5340f9f25` | Apache-2.0; yalnız `jaguar/ipace2019.json` + `ipace2021.json` eşleşti (Subaru/Tesla/Polestar/Volvo yok) | Eşleşen Jaguar dosyaları alındı (§3.6) |

Sonuç: bu markalar için **kamuya açık, lisanslı, genel geçer bir UDS ECU
DID/rutin/aktüatör veri tabanı veya ODX/PDX bulunamadı**; `seedkey.rs`'de bu
markalara özel algo yok ve açık lisanslı yeni bir seed-key parametre tablosu
bulunamadı. Bulunan lisanssız DTC kümeleri (petrpatek Subaru) ve NOASSERTION
OVMS kodu bilinçli olarak dışarıda bırakıldı. Tesla için ``tesLAX-DBCs`` ve
``model3dbc`` gibi lisanslı DBC kaynakları alındı; Service/Diagnostics
(Mode 0x22/0x31/0x2F) tanımları yoktur.

---

## 9. Kullanıcı deep-search prompt'u (PLAN §10.7)

```text
Amaç: OpenLaunch-TR (kişisel, ticari olmayan diyagnostik platform) için OEM veri
derinliğini artırmak. Aşağıdaki marka/model/ECU/veri eksiklerini deep search ile
internette ara ve bulduğun kaynakların URL'lerini, dosya türlerini ve içerik
özetlerini (mümkünse indirilebilir ham dosya/bağlantı; lisans bilgisiyle) döndür.

Marka grubu: Global Established Brands — Subaru, Suzuki, Volvo/Polestar,
Land Rover/Jaguar (JLR), Tesla (WP4 marka #15a)
Öncelikli modeller:
  - subaru: Forester (2008–2025)
  - subaru: XV / Crosstrek (2012–2025)
  - subaru: Impreza (2007–2025)
  - subaru: Outback (2009–2025)
  - subaru: Legacy (2009–2024)
  - subaru: WRX (2014–2025)
  - subaru: BRZ (2012–2025)
  - suzuki: Swift (2010–2025)
  - suzuki: Vitara (2015–2025)
  - suzuki: S-Cross (2013–2025)
  - suzuki: Jimny (2018–2025)
  - suzuki: Vitara Brezza (2016–2025)
  - suzuki: Baleno (2015–2025)
  - suzuki: Ignis (2016–2024)
  - suzuki: SX4 (2006–2014)
  - suzuki: Celerio (2014–2023)
  - volvo: XC40 (2017–2025)
  - volvo: XC60 (2008–2025)
  - volvo: XC90 (2002–2025)
  - volvo: S60 (2010–2025)
  - volvo: V40 (2012–2019)
  - volvo: S90 / V90 (2016–2025)
  - polestar: Polestar 2 (2020–2025)
  - land-rover: Range Rover (2012–2025)
  - land-rover: Range Rover Sport (2013–2025)
  - land-rover: Evoque (2011–2025)
  - land-rover: Range Rover Velar (2017–2025)
  - land-rover: Discovery (2017–2025)
  - land-rover: Discovery Sport (2014–2025)
  - land-rover: Defender (2020–2025)
  - jaguar: F-Pace (2016–2025)
  - jaguar: XE (2015–2024)
  - jaguar: XF (2015–2025)
  - tesla: Model 3 (2017–2025)
  - tesla: Model Y (2020–2025)
  - tesla: Model S (2012–2025)
  - tesla: Model X (2015–2025)
Tier A toplam 37 aile; Tier B:
  - subaru: Ascent (2018–2025)
  - subaru: Solterra (2022–2025)
  - subaru: Levorg (2014–2025)
  - suzuki: Across / Swace (2020–2025)
  - volvo: EX30 (2024–2025)
  - volvo: EX90 (2024–2025)
  - polestar: Polestar 3 (2023–2025)
  - polestar: Polestar 4 (2024–2025)
  - land-rover: Freelander (2010–2015)
  - jaguar: I-Pace (2018–2024)
  - jaguar: E-Pace (2017–2024)
  - tesla: Cybertruck (2024–2025)
Elimizde olanlar:
- data/global/opendbc: 25 DBC (25/25 parse → 1.672 mesaj / 37.603 sinyal) +
  5 lisans/README: commaai/opendbc (MIT; Subaru 7 + Tesla 4 + Volvo 2 DBC),
  joshwardell/model3dbc (MIT; Model 3), kieranwood/ssm-logger (MIT; Forester
  2012), tesLAXApp/tesLAX-DBCs (CC-BY-SA-4.0; Model 3 + Model S/X 10 DBC)
- data/global/caruspex: 29 dosya (MIT; ecu/opendbc/pids/shapes/vehicles CSV +
  ATTRIBUTION; `ecus/*` dosyaları adres/request tabloları, PID paketleri
  Solterra/XV/Tesla Model 3-Y/I-Pace)
- data/global/obdb: 72 repo / 280 dosya (CC-BY-SA-4.0; 72 default.json parse;
  49 dolu + 23 boş → 7.192 komut / 10.540 sinyal; Tesla 6/6 boş; Subaru 13,
  Suzuki 13, Volvo 20, Polestar 4, Land Rover 9, Jaguar 7, Tesla 6 repo)
- data/global/dtc: 10 DTC JSON + 3 TSV + 3 TXT + 6 lisans (kierandrewett/obd
  MIT: Jaguar 272, Land Rover 54, Subaru 202, Suzuki 10, Volvo 416;
  parhipov/OBDScanner MIT: Subaru 93, Suzuki 17; dalathegreat/Battery-Emulator
  GPL-3.0: I-Pace 47, Tesla Model 3/Y 546, Volvo SPA 22; driveforgelabs MIT
  TSV 273 satır; dsoprea GPL-2.0 TXT 915 satır; toplam 1.679 JSON kaydı)
- data/global/pids: parhipov Subaru/Suzuki araç tanımları (Subaru 18 komut +
  OBDb artefaktı 217 komut; Suzuki 0 komut), Iternio ev-obd-pids Jaguar I-Pace
  2019/2021 (Apache-2.0), ssm-logger logcfg/README (MIT)
- data/automotive9: 10 marka / 31.268 kod; Subaru/Suzuki/Volvo/Polestar/
  Land Rover/Jaguar/Tesla sözlüğü YOK, brand_manufacturers eşlemesi YOK
- data/ddt4all: 185 proje girdisi / 5.674 ECU JSON; bu markalar YOK
Aranan eksikler (BLOCKED-USER-SEARCH):
1. Bu markalar için ECU tanım dosyaları: ddt4all uyumlu ECU JSON/XML, DID
   listeleri (0x22 okuma), rutin kontrolleri (0x31), aktüatör testleri
   (0x2F/0x31), güvenlik erişimi (0x27) tanımları — özellikle Tier A modeller
   ve Tier B (Solterra, EX30/EX90, Polestar 3/4, Freelander, I-Pace/E-Pace,
   Cybertruck).
2. ODX/PDX veya açık lisanslı ECU veri setleri (JLR Pathfinder/SDD, Volvo VIDA,
   Suzuki SDT, Subaru SSM-III, Tesla Toolbox ikilileri/lisans anahtarları/
   kapalı veri tabanları kopyalanmamalı; yalnız yasal ve lisansa uygun kamu
   kaynakları).
3. Marka/model bazlı DTC sözlükleri: JSON/CSV/TSV, description + sistem +
   model/yıl; özellikle Suzuki, Polestar, Land Rover, Jaguar, Tesla; mevcut
   1.679 ham kaydın dedupe/doğrulama kaynakları; mümkünse Türkçe açıklamalar
   (Automotive-9 veya OBDex formatında).
4. Seed-key / SecurityAccess: Subaru SSM/CAN, Suzuki, Volvo/Polestar SPA/CMA,
   JLR, Tesla için açık lisanslı algoritma ve ECU başına parametre tabloları
   (lisanssız/tersine mühendislik kısıtı olmayan kaynaklar).
5. Topluluk PID/Torque/telemetry setleri: Subaru FB/FA motor + CVT + EyeSight,
   Solterra batarya; Suzuki K14C/K14D/Celerio; Volvo SPA/CMA (XC40/XC60/XC90,
   S60/S90, V60/V90), Polestar 2/3/4; JLR I-Pace/E-Pace/F-Pace/Defender/Velar;
   Tesla Model 3/Y/S/X BMS/şarj (commit-pinli, lisanslı CSV/JSON; lisanssız
   olanlar işaretlenmeli).
6. Daha fazla DBC: Suzuki (Vitara/Swift/Jimny), Volvo SPA/CMA, JLR (I-Pace,
   Defender, Velar, Evoque), Polestar 2/3/4, Subaru 2020+ CAN FD, Tesla
   Cybertruck — MIT/CC-BY lisanslı topluluk DBC'leri.
Aranacak kaynak türleri: GitHub/GitLab repoları (code search: subaru ssm did,
subaru ssm pid, suzuki obd pid, suzuki sdt, volvo spa did, volvo obd pid,
polestar can dbc, jaguar ipace pid, land rover obd, jlr did json, tesla can
dbc, tesla model 3 pid, tesla model s dbc, tesla toolbox, subaru odx, volvo
odx), ddt4all/OpenVehicleDiag/Caruspex tarzı topluluk veri tabanları, OBDb yeni
repoları, forum ekleri (SubaruOutback.org, Forester.org, VolvoXC.com,
JaguarForums, I-PaceForums, TeslaMotorsClub vb. — kalıcı URL + lisans notu),
servis dokümanları/parça numaraları, OBDex/TR kaynakları, açık lisanslı
tez/araştırma raporları.
Arama ipuçları: "subaru" "did" "0x22"; "subaru" "ssm" "pid" csv; "suzuki" "did"
"can"; "volvo" "spa" "did"; "polestar" "obd" pid; "jaguar" "i-pace" "pid";
"land rover" "did" json; "tesla" "model 3" "dbc"; "tesla" "model s" "can dbc";
"tesla" "dtc" json; "subaru" "solterra" "battery" pid; "volvo" "ex30" can;
"jlr" "odx"/"pdx". Kapalı kaynak JLR Pathfinder/SDD, Volvo VIDA, Suzuki SDT,
Subaru SSM-III, Tesla Toolbox kurulum dosyaları, lisans anahtarları veya
izinsiz OEM veri tabanı kopyalarını önerme.
Beklenen çıktı formatı: her kaynak için URL + commit/tarih + lisans + dosya
türü + ilgili model/ECU + bayt boyutu + içerik özeti + indirilebilir ham
dosya/bağlantı; bulunamayanlar için "bulunamadı" notu; lisansı belirsiz
kaynaklar açıkça "lisanssız/izin gerekli" olarak işaretlenmeli.
```

---

## 10. Sıradaki marka

Sıradaki WP4 marka grubu **#15b — Yükselen global markalar: BYD, MG, Chery,
Geely/GWM, Hongqi, Rivian** (`wt-rising` worktree). Bu iş paketinde
`data/rising` ve yükselen markalarla ilgili hiçbir dosyaya dokunulmadı; paralel
worktree yalnız `data/rising` altında çalışır. Global established verisi
`data/global/` altında izole tutuldu; `data/bmw`, `data/toyota` gibi diğer
worktree dizinlerine yazılmadı. Not: commaai/opendbc'te `byd_atto3.dbc`,
`gwm_haval_h6_phev_2024.dbc`, `mg.dbc`, `hongqi_hs5.dbc`, `rivian_*` DBC'leri
mevcut (bu iş paketinde indirilmedi; #15b kapsamı).

---

## Ek A — OBDb repo commit pinleri (72 repo / 280 dosya / 4.670.062 B)

Biçim: `Repo | Commit | default.json bayt | komut / sinyal | parse |
generations.yaml bayt | README.md bayt | LICENSE bayt`. Tüm dosyalar
`https://raw.githubusercontent.com/OBDb/<Repo>/<commit>/<path>` URL'siyle
indirildi (`path`: `signalsets/v3/default.json`, `generations.yaml`,
`README.md`, `LICENSE`); lisans CC-BY-SA-4.0 (LICENSE 20.145 B ×72).
`EMPTY` = parse edildi, 0 komut / 0 sinyal; `ok` = dolu; `yok` =
generations.yaml upstream'de yok (8 temel repo).

| Repo | Commit | default.json (B) | Komut / sinyal | Parse | generations.yaml (B) | README.md (B) | LICENSE (B) |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| `Jaguar` | `8b708ab0dd914c0474caf5cf7604b97b05c40479` | 80692 | 217 / 289 | ok | yok | 4064 | 20145 |
| `Jaguar-E-PACE` | `0e2004a18ddaf4a61f6229c76e5b44cc1ac456fe` | 45567 | 144 / 156 | ok | 2569 | 1831 | 20145 |
| `Jaguar-F-PACE` | `271e6025ea9d98c67dd328f923caabf563306898` | 31983 | 102 / 130 | ok | 3091 | 1835 | 20145 |
| `Jaguar-F-TYPE` | `0aaeea9aaacf9db7bcff6f6ea4ae9e219fa22803` | 22416 | 66 / 94 | ok | 3553 | 1835 | 20145 |
| `Jaguar-I-PACE` | `afb73234072c2294c1302c5225e5c6f4ffb508f6` | 8421 | 26 / 26 | ok | 1909 | 2009 | 20145 |
| `Jaguar-XF` | `d1bc9f774b75d8cdbcc6eea2a78e6a4bcb4537da` | 11043 | 41 / 41 | ok | 511 | 1823 | 20145 |
| `Jaguar-XK` | `5adb03644e3aefb4eec3c7b079f48bc73f87f495` | 27452 | 64 / 92 | ok | 355 | 1823 | 20145 |
| `Land-Rover` | `8aea5250852dbdeccdafd914354a733a5f01fb63` | 81052 | 217 / 288 | ok | yok | 4273 | 20145 |
| `Land-Rover-Defender` | `406c136f62fe581e55189e7c5572b93e8c7d6809` | 64116 | 166 / 205 | ok | 6152 | 1853 | 20145 |
| `Land-Rover-Discovery` | `f0cba4c95d4581154957dba55848db6d7eb322d5` | 29816 | 99 / 109 | ok | 842 | 1856 | 20145 |
| `Land-Rover-LR3` | `a59a2673759a419b32b24878f4f76d5132965ae7` | 381 | 0 / 0 | EMPTY | 1746 | 993 | 20145 |
| `Land-Rover-LR4` | `f5716aaf6a387cee9f954a553d5a8093c7ef88e0` | 40840 | 103 / 132 | ok | 550 | 993 | 20145 |
| `Land-Rover-Range-Rover` | `fdfa1ecd60e8bf8b3a660321cad742b43551618a` | 67774 | 160 / 199 | ok | 3027 | 2085 | 20145 |
| `Land-Rover-Range-Rover-Evoque` | `2e5e4890e1608b0fb9b1a8824310721e9bfd94ce` | 70490 | 196 / 235 | ok | 562 | 1883 | 20145 |
| `Land-Rover-Range-Rover-Velar` | `892f967734b32ffb8e31ddeaeeba112de0def8a3` | 77103 | 215 / 257 | ok | 743 | 1847 | 20145 |
| `Landrover` | `c96a019727a404358b6cb769353d123a8472b1cb` | 21 | 0 / 0 | EMPTY | yok | 996 | 20145 |
| `Maruti-Suzuki-Fronx-Delta` | `cf5d86d411896dda3da32ea2b3299f95b01b21a6` | 381 | 0 / 0 | EMPTY | 1578 | 1871 | 20145 |
| `Polestar` | `578d3249c6272d23057dd80e63cfbc7df7a20669` | 192063 | 509 / 808 | ok | yok | 996 | 20145 |
| `Polestar-2` | `800f984d11f13a085eb860e0596ca411bd9a1524` | 36045 | 94 / 109 | ok | 3064 | 1826 | 20145 |
| `Polestar-3` | `c95bc72e5398a5c09dae10aebdcdab35ddbc6f5a` | 381 | 0 / 0 | EMPTY | 2105 | 1826 | 20145 |
| `Polestar-4` | `0fa697f00d9444ded7e67d6670ec4eaa1e3310a0` | 722 | 1 / 1 | ok | 1472 | 1826 | 20145 |
| `Subaru` | `bc49a4f9f2879b2d7078c928b9862b1066e9c701` | 99779 | 297 / 374 | ok | yok | 4399 | 20145 |
| `Subaru-Ascent` | `2960223376f257ba203c762466c13838df218857` | 58036 | 176 / 206 | ok | 2407 | 993 | 20145 |
| `Subaru-BRZ` | `6542c6f71f984ef934d10d9b937cbc3431cf698f` | 41664 | 122 / 148 | ok | 4805 | 1826 | 20145 |
| `Subaru-Baja` | `e92868129d37c6f9bdb81146d67dda6f5521e147` | 381 | 0 / 0 | EMPTY | 978 | 1829 | 20145 |
| `Subaru-Crosstrek` | `77f0f2c268f7ed381359bf931d8a8122f873cd37` | 56323 | 161 / 191 | ok | 6444 | 1844 | 20145 |
| `Subaru-Forester` | `00601e5f1c27dd8b731da893b0e3562031fba991` | 59588 | 181 / 203 | ok | 12158 | 1841 | 20145 |
| `Subaru-Impreza` | `cd3541fd94ad5916ce883153943396b675053456` | 69143 | 210 / 232 | ok | 10856 | 1838 | 20145 |
| `Subaru-Legacy` | `0ded765a7c79d9aa6f6cf63704b8d6d267d5a00c` | 58904 | 181 / 211 | ok | 12888 | 1835 | 20145 |
| `Subaru-Outback` | `f15079de61c0b7c5d413cda5d7cdc4e4c4ecf04c` | 60682 | 177 / 207 | ok | 14039 | 1838 | 20145 |
| `Subaru-Solterra` | `ccd1a6a35a35d49447a8c4a715403674a2311a7d` | 31129 | 71 / 103 | ok | 3580 | 1841 | 20145 |
| `Subaru-Tribeca` | `2c61c57ee9ac50f23da7543213828a34af3a1dfc` | 18868 | 56 / 70 | ok | 3820 | 1838 | 20145 |
| `Subaru-WRX` | `5a35eca415ec73021aeb66a05a3c2db78a8f4cf0` | 63992 | 184 / 226 | ok | 10024 | 1826 | 20145 |
| `Subaru-WRX-STI` | `c794c77988ae77686aaada233aa2d385e9b60e69` | 381 | 0 / 0 | EMPTY | 8238 | 1838 | 20145 |
| `Suzuki` | `93747370ee639e0585b4ff624904edc3899e7afb` | 374677 | 532 / 1585 | ok | yok | 989 | 20145 |
| `Suzuki-Alto` | `1f07cfa700ce1365c4db998c1616599fb1150ea4` | 381 | 0 / 0 | EMPTY | 5552 | 1829 | 20145 |
| `Suzuki-Baleno` | `a54edfe02a41e9d61f141270b0fb3ddc901c5377` | 28492 | 14 / 128 | ok | 4346 | 1835 | 20145 |
| `Suzuki-Dzire` | `05dca118df6b459bbd60e2862a92d11c2ea714e0` | 381 | 0 / 0 | EMPTY | 773 | 1832 | 20145 |
| `Suzuki-Grand-Vitara` | `5b0f8f97022ef5ced59c39a6c64751152dd17e54` | 381 | 0 / 0 | EMPTY | 625 | 1853 | 20145 |
| `Suzuki-Ignis` | `9365f603a9494cdfec8dc7d87d3c27815ebba1a7` | 381 | 0 / 0 | EMPTY | 2257 | 1832 | 20145 |
| `Suzuki-Jimny` | `8215ac1557a29e04899dc70b133a870782e5e992` | 28530 | 14 / 128 | ok | 7867 | 1832 | 20145 |
| `Suzuki-SX4` | `20109e7bb55e3482f61cb66ff7030954e63a5089` | 6999 | 3 / 32 | ok | 5202 | 1826 | 20145 |
| `Suzuki-Splash` | `72079403b1ce3aa6ad535b249b424bc30e1ca921` | 33525 | 15 / 153 | ok | 726 | 1835 | 20145 |
| `Suzuki-Swift` | `a4168387fa825434b0bcac6ad3dc8ef19c41b436` | 9336 | 4 / 41 | ok | 13721 | 1832 | 20145 |
| `Suzuki-Vitara` | `c775e21751ba3615c6a315c5b5bb515e2bde5eb3` | 46516 | 15 / 180 | ok | 7849 | 1835 | 20145 |
| `Suzuki-XL7` | `7d9097fb0e3b7aa026e8dd2fe00d599301521979` | 28108 | 14 / 128 | ok | 406 | 1826 | 20145 |
| `Tesla` | `b1177dc6d5b9325d4419ddfc63d0e263f4aa45d3` | 381 | 0 / 0 | EMPTY | yok | 996 | 20145 |
| `Tesla-Cybertruck` | `971026d22f8fb425a3b70721fbc6e8c235daeb05` | 381 | 0 / 0 | EMPTY | 1724 | 1844 | 20145 |
| `Tesla-Model-3` | `70758a04da01aa3c4627f1781b0a816668ab9c81` | 381 | 0 / 0 | EMPTY | 3919 | 1835 | 20145 |
| `Tesla-Model-S` | `dbcaaf2d04776c165df2fcd009ae44ee6dda34c3` | 381 | 0 / 0 | EMPTY | 6274 | 1835 | 20145 |
| `Tesla-Model-X` | `fec4216b964d3342b886dd49a42330eb39360247` | 381 | 0 / 0 | EMPTY | 4516 | 1835 | 20145 |
| `Tesla-Model-Y` | `88db86a953ca9d48fae0ed64c9ce95ebd5e8eaa6` | 381 | 0 / 0 | EMPTY | 2308 | 1835 | 20145 |
| `Volvo` | `1ecb27b205bae8e2a121901491beed7b94a56735` | 189769 | 509 / 808 | ok | yok | 996 | 20145 |
| `Volvo-C30` | `b843c7ec66f61f25460ddb57bd4ecec2b32b602f` | 381 | 0 / 0 | EMPTY | 1915 | 1823 | 20145 |
| `Volvo-EX30` | `9941c9107a33d58175eeb6d2f6b04659d8446d3c` | 381 | 0 / 0 | EMPTY | 1922 | 1826 | 20145 |
| `Volvo-S40` | `d8e05e3c3de6b7b08a12da0b1432ce5b2698c5ee` | 1571 | 4 / 4 | ok | 2735 | 1823 | 20145 |
| `Volvo-S60` | `a16e7ba994267de6baacc1b2c8359d0bbdde690d` | 41286 | 113 / 128 | ok | 4170 | 1823 | 20145 |
| `Volvo-S70` | `71b59f4f84549ed4c34ceaedafee61709e1ab501` | 381 | 0 / 0 | EMPTY | 1437 | 1823 | 20145 |
| `Volvo-S80` | `82b44e3e323f9f67fbc295044fe78783ee710e74` | 36315 | 119 / 127 | ok | 228 | 1823 | 20145 |
| `Volvo-S90` | `dc64f4531d0c0b0153418ea5613aaf392678d2fd` | 59054 | 194 / 210 | ok | 2327 | 1823 | 20145 |
| `Volvo-V40` | `5199eb9266a3c800dda30edc4ecdea807f197eb3` | 77441 | 284 / 308 | ok | 331 | 1823 | 20145 |
| `Volvo-V50` | `665621b14cce7a710eb7e56276693600c48351a9` | 1571 | 4 / 4 | ok | 2193 | 1823 | 20145 |
| `Volvo-V60` | `7aa4c2e305a37d1ea1d748ff5ba1ebfbde056f86` | 87008 | 279 / 307 | ok | 3991 | 1823 | 20145 |
| `Volvo-V70` | `f36c2ba9adaf3c92120aadfc288c5e331d175582` | 381 | 0 / 0 | EMPTY | 4299 | 993 | 20145 |
| `Volvo-V90` | `0e2e2f3e123367e9a0b5ae5619935fce58b593b9` | 27724 | 78 / 87 | ok | 773 | 1823 | 20145 |
| `Volvo-V90-Cross-Country` | `62424a435ca1b11217db1d35e7b22e4988e11a16` | 381 | 0 / 0 | EMPTY | 2785 | 1865 | 20145 |
| `Volvo-V90CC` | `cb2c2aea0faaf4d44d26026db1ba7b5a85621e0a` | 381 | 0 / 0 | EMPTY | 2512 | 1865 | 20145 |
| `Volvo-XC40` | `f32eaf3d934d54671f7b0d65f9cef061df3e2c37` | 30938 | 80 / 89 | ok | 2659 | 1826 | 20145 |
| `Volvo-XC40-Recharge` | `ee03d4e411e25f0c5cb24e2d2638c5141b4d1141` | 34279 | 96 / 111 | ok | 1929 | 1853 | 20145 |
| `Volvo-XC40-T4-Recharge` | `be9c72fe325b2e8fdc807c686231745d004a0499` | 381 | 0 / 0 | EMPTY | 1565 | 1862 | 20145 |
| `Volvo-XC60` | `48519dd34abf30327b343847df52aa1f7f50701c` | 127127 | 400 / 440 | ok | 2454 | 1826 | 20145 |
| `Volvo-XC90` | `01e0aff717958e356ac76e2b2756983d9e99f027` | 63443 | 185 / 200 | ok | 7217 | 1826 | 20145 |

## Ana ajan entegrasyonu (2026-12-24, main)

- Worktree branch `feat/global` -> `main` merge (`lib.rs` çakışması `oem_mitsubishi` + `oem_nissan` + `oem_lada` + `oem_global` birlikte çözüldü); ana ajan CLI/MCP entegrasyonu: `oem-global <dir> [dtc <code> [auto9_dir]]` (`main.rs`), MCP whitelist'e `oem-global` eklendi; CI fixture smoke satırları (`.github/workflows/ci.yml`).
- Ana dal gerçek smoke:
  - `oem-global data/global` -> `models_total=49` (37 Tier A + 12 Tier B; subaru 10 [7 A + 3 B], suzuki 10 [9 A + 1 B], volvo 8 [6 A + 2 B], polestar 3 [1 A + 2 B], land-rover 8 [7 A + 1 B], jaguar 5 [3 A + 2 B], tesla 5 [4 A + 1 B]); `sources`: 25 DBC -> 1.672 mesaj / 37.603 sinyal, 29 Caruspex, 72 OBDb repo -> 7.192 komut / 10.540 sinyal, 10 DTC JSON, 236 diğer (372 dosya / 9,53 MiB).
  - `oem-global data/global dtc P0301 data/automotive9` -> `count=0` (Automotive-9'da bu 7 marka için sözlük yok; `global_dtc_lookup` eşleme eklenince otomatik).
- Toplam ana dal testleri: **355 core + 44 CLI** yeşil.
