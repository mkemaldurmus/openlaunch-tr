# WP4 — Toyota / Lexus / Daihatsu Derin Arama + Entegrasyon + Gap Raporu

Tarih: 2026-12-24 · Branch/worktree: `feat/toyota` (`/home/kemal/Desktop/wt-toyota`) ·
Kod: `crates/openlaunch-core/src/oem_toyota.rs` (yeni) · Lokal veri: `data/toyota/`
(gitignored, toplam **454 dosya / 14.625.301 B ≈ 13,95 MiB**; 40 MB bütçesinin
altında, 10 MiB tercih hedefinin ~3,95 MiB üzerinde — farkın ~12,3 MiB'i 92 OBDb
reposunun `default.json`/`LICENSE` dosyaları). Hiçbir paylaşılan dosya
değiştirilmedi; `git add/commit/push/merge/branch` yapılmadı, hiçbir repo
klonlanmadı, 100 MB üzeri indirme yapılmadı. En büyük indirilen dosya
**576.613 B** (`data/toyota/obdb/Daihatsu/signalsets/v3/default.json`);
2 MB üzeri dosya yok (skip listesi boş).

---

## 1. Hedef vs mevcut

### 1.1 Başlangıç durumu (ölçülü)

| Alan | Durum |
| :--- | :--- |
| Toyota/Lexus/Daihatsu ddt4all projesi | **0** — lokal `data/ddt4all/` 185 proje / 5.674 ECU JSON (PLAN baseline 179 proje; paylaşılan veri güncel) içinde `toyota`/`lexus`/`daihatsu`/`scion` adlı **0** proje/ECU JSON |
| Toyota/Lexus/Daihatsu ECU JSON / ddt4all `ecu-json` | **0** (5.674 ECU JSON yalnız Renault/Dacia/Nissan/Mercedes/Lada gruplarına ait) |
| Toyota/Lexus/Daihatsu ECU tanım dosyası (ODX/PDX/`.clb`/Techstream `.ddb`/CUW) | **0** — Techstream/GTS+ kapalı kaynak ticari yazılım; ikililer/kod kopyalanmadı, veri kaynağı olarak kullanılmadı |
| Opendbc / topluluk Toyota/Lexus DBC | Başlangıçta lokal veri yoktu |
| Caruspex Toyota/Lexus/Daihatsu CSV | Başlangıçta lokal veri yoktu |
| OBDb Toyota/Lexus/Scion/Daihatsu signalset | Başlangıçta yoktu (`data/obdb/` yalnız `nissan-leaf.json`) |
| Automotive-9 `Toyota` / `Lexus` / `Daihatsu` | **YOK** — `data/automotive9/` 10 dosya: AlfaRomeo, BMW, Chrysler, Fiat, Ford, GM, Honda, Mitsubishi, Nissan, Volkswagen (31.268 normalize kod); `brand_manufacturers("toyota"\|"lexus"\|"daihatsu")` boş |
| OBDex genel DTC | 9.533 marka bağımsız kayıt (Toyota/Lexus/Daihatsu özel sözlüğü değil) |
| Rehberli fonksiyon / actuation | 21 guided + 10 actuation yalnız simülatör/ddt4all/ODX rutinleri; Toyota/Lexus/Daihatsu rutin/aktüatör verisi yok |
| Seed-key | `seedkey.rs` 16 algo (`sim`, `esp9212`, `esp-level1`, `array-reverse`, `rbtm`, `hu45`, `xor`, `vgs`, `daimler-standard`, `honda`, `hyundai-simk`, `marquardt`, `powertrain-bosch-conti-1`, `powertrain`, `psa`, `vw-sa2`); **Toyota/Lexus/Daihatsu'ya özel algo yok**, yalnız generic `xor` yardımcı algo var; ECU başına anahtar/parametre tablosu yok |
| Statik marka paketleri | `brands.rs` içinde `toyota` 9 ECU simülasyon profili (`0x7E0/0x7E8` … `0x790/0x798`) + 2 örnek DTC (`P0171`, `P0442`); `lexus`/`daihatsu` paketi yok; gerçek DID/rutin verisi değil |
| VIN/WMI | `vin.rs`: Toyota 8 WMI (`SB1`, `SB0`, `JTD`, `JTJ`, `JTK`, `JTL`, `JTM`, `JTN`; `SB1` Toyota Türkiye/Sakarya dahil); Lexus/Daihatsu/Scion WMI eşlemesi yok |
| DTC resolver aile zinciri | `dtc_resolver.rs`: `corporate_family("toyota") = "toyota"` fakat `family_chain("toyota")` boş; Lexus/Daihatsu için kayıt yok; `--auto9` bu markalar için boş |
| OBDex/TR | 9.533 genel kayıt; Toyota/Lexus/Daihatsu özel TR açıklama yok |

### 1.2 Bu iş paketiyle gelenler

- `oem_toyota.rs` içinde **28 model ailesi (14 Tier A + 14 Tier B; 3 marka)**:
  **Toyota 16** (8 A + 8 B), **Lexus 9** (6 A + 3 B), **Daihatsu 3** (0 A + 3 B).
  Girdiler yalnız açıklayıcı metadata (id, marka, model, yıllar, platform, tier);
  hiçbir CAN ID/DID/DTC/rutin uydurulmadı.
- `scan_toyota_dir("data/toyota")` gerçek tarama: **13 `.dbc` (13/13 parse →
  368 mesaj / 2.447 sinyal)**, **10 Caruspex dosyası**, **92 OBDb repo
  (92/92 `default.json` parse; 76 dolu + 16 boş → 17.289 komut / 43.356
  sinyal)**, **5 DTC JSON**, **334 diğer dosya** (lisans/README/CSV/TSV/TXT/
  YAML/JSON notları).
- `toyota_report_json`: katalog + marka/tier sayıları + opsiyonel kaynak
  sayıları (deterministik JSON; marka sırası `toyota`, `lexus`, `daihatsu`).
- `toyota_dtc_lookup`: `toyota`, `lexus`, `daihatsu` marka kimlikleri için
  `automotive9::brand_manufacturers` → `lookup_named` (dedupe, sıra korumalı).
  Bugün üç marka için de eşleme/sözlük yok → sonuç boş; eşleme eklendiğinde
  kod değişmeden çalışır.
- Seçmeli indirilen kaynaklar (ledger §3): commaai/opendbc 13 DBC; Caruspex 9
  CSV + LICENSE; OBDb 92 repo (363 dosya; 5 repo'da `generations.yaml` yok);
  6 DTC kaynağı (5 JSON + 2 TSV + 2 TXT + lisanslar); topluluk PID/Torque
  CSV/JSON/TOML koleksiyonları (Prius NHW11/NHW20, RAV4 XA50 telemetry,
  obd2-logger, obdruid) ve kezarjg/etnga-obd referans dokümanları.

### 1.3 `TOYOTA_MODELS` kataloğu (28 model ailesi)

| id | Marka | Model | Yıllar | Platform | Tier |
| :--- | :--- | :--- | :--- | :--- | :---: |
| `toyota-yaris` | toyota | Yaris | 2005–2025 | XP90 / XP130 / XP210 (TNGA-B) | A |
| `toyota-corolla` | toyota | Corolla E150–E210 | 2007–2025 | E150 / E160 / E170 / E180 / E210 (TNGA-C) | A |
| `toyota-c-hr` | toyota | C-HR | 2016–2025 | NGX10 / NGX50 / AX20 (TNGA-C) | A |
| `toyota-rav4` | toyota | RAV4 | 2006–2025 | XA30 / XA40 / XA50 (TNGA-K) | A |
| `toyota-auris` | toyota | Auris | 2007–2018 | E150 / E170 / E180 | A |
| `toyota-camry` | toyota | Camry | 2006–2025 | XV40 / XV50 / XV70 / XV80 (TNGA-K) | A |
| `toyota-hilux-proace` | toyota | Hilux / Proace | 2005–2025 | AN10 / AN120 / AN130 (Hilux) / EMP2 (Proace) | A |
| `toyota-land-cruiser-prado` | toyota | Land Cruiser / Prado | 2005–2025 | J120 / J150 / J200 / J250 (TNGA-F) | A |
| `toyota-bz4x` | toyota | bZ4X | 2022–2025 | e-TNGA (bZ4X) | B |
| `toyota-bz3` | toyota | bZ3 | 2023–2025 | e-TNGA (bZ3 sedan) | B |
| `toyota-prius-phev` | toyota | Prius PHEV / Prius Prime | 2012–2025 | XW30 / XW50 / XW60 (Prius PHEV) | B |
| `toyota-yaris-cross` | toyota | Yaris Cross | 2020–2025 | XP210 / TNGA-B (Yaris Cross) | B |
| `toyota-corolla-cross` | toyota | Corolla Cross | 2020–2025 | XG10 / TNGA-C (Corolla Cross) | B |
| `toyota-crown` | toyota | Crown | 2018–2025 | TNGA-N / TNGA-K (Crown series) | B |
| `toyota-mirai` | toyota | Mirai | 2014–2025 | JPD10 / JPD20 (Mirai FCEV) | B |
| `toyota-gr-yaris` | toyota | GR Yaris | 2020–2025 | XP210 (GR-Four) | B |
| `lexus-ux` | lexus | UX | 2018–2025 | GA-C (TNGA-C) | A |
| `lexus-nx` | lexus | NX | 2014–2025 | AZ10 / AZ20 (TNGA-K) | A |
| `lexus-rx` | lexus | RX | 2015–2025 | TNGA-K (RX) | A |
| `lexus-es` | lexus | ES | 2018–2025 | GA-K (ES) | A |
| `lexus-is` | lexus | IS | 2013–2025 | N / GA-L (IS) | A |
| `lexus-ls` | lexus | LS | 2017–2025 | GA-L (LS) | A |
| `lexus-rz` | lexus | RZ | 2023–2025 | e-TNGA (RZ) | B |
| `lexus-lbx` | lexus | LBX | 2023–2025 | TNGA-B (LBX) | B |
| `lexus-lx600` | lexus | LX 600 / LX 700h | 2021–2025 | GA-F / TNGA-F (LX) | B |
| `daihatsu-hijet` | daihatsu | Hijet | 2005–2025 | S320 / S321 / S500 / S510 (DNGA) | B |
| `daihatsu-terios` | daihatsu | Terios | 2006–2025 | J200 / J300 / D670 (DNGA) | B |
| `daihatsu-move` | daihatsu | Move | 2005–2025 | L150 / L175 / L185 / LA150 (DNGA) | B |

Marka dağılımı: `toyota` 16 (8 A + 8 B), `lexus` 9 (6 A + 3 B), `daihatsu` 3
(0 A + 3 B). Toplam **28 = 14 Tier A + 14 Tier B**. PLAN §10.3 Toyota/Lexus/
Daihatsu satırındaki tüm hedef aileler Tier A kapsamındadır: Toyota Yaris,
Corolla E150–E210, C-HR, RAV4, Auris, Camry, Hilux/Proace, Land Cruiser/Prado
(8); Lexus UX/NX/RX/ES/IS/LS (6). Prompt'taki Tier B "EV/niche/new" aileleri
Toyota bZ4X/bZ3/Prius PHEV/Yaris Cross/Corolla Cross/Crown/Mirai/GR Yaris,
Lexus RZ/LBX/LX600 ve opsiyonel Daihatsu Hijet/Terios/Move olarak eklenmiştir.
Scion ve Perodua ayrı marka kimliği olarak eklenmedi (izin verilen marka
kimlikleri `toyota`, `lexus`, `daihatsu`); OBDb'deki Scion ve Perodua-Bezza
repo'ları Toyota/Daihatsu bağlantılı olduğu için veri ağacında yer alır.

Platform adları yalnız açıklayıcıdır (ör. `XP210`, `E210/TNGA-C`, `GA-K`,
`GA-L`, `e-TNGA`, `DNGA`, `TNGA-F`); hiçbir CAN ID/DID/DTC/rutin/platform
içeriği iddiası olarak kullanılmaz. Yıllar PLAN §10.3 hedef penceresine göre
geniş tutulmuştur (Lexus bireysel aile başlangıçları modelin gerçek çıkış
yılına göre daraltılmıştır: UX 2018, NX 2014, RX 2015, ES 2018, IS 2013, LS
2017).

### 1.4 Mevcut repo yetenekleri (Toyota/Lexus/Daihatsu ile ilişkili)

| Yetenek | Dosya | Durum / sınır |
| :--- | :--- | :--- |
| Salt-okunur DBC reader + sinyal decode | `dbc.rs` | `DbcDatabase::parse`, `BO_`/`SG_`; `NS_` içindeki `BO_TX_BU_`/`SG_MUL_VAL_` atlanır; **13/13** Toyota DBC parse (368 mesaj / 2.447 sinyal) |
| OBDb Mode-$22/$21 importer | `obdb.rs` | `ObdbFile::parse`; **92/92** `default.json` parse (17.289 komut / 43.356 sinyal; 16 repo boş) |
| Automotive-9 DTC sözlüğü | `automotive9.rs` + `data/automotive9/` | 10 marka / 31.268 normalize kod; **Toyota/Lexus/Daihatsu dosyası ve `brand_manufacturers` eşlemesi yok** |
| DTC resolver | `dtc_resolver.rs` | `corporate_family("toyota")="toyota"`, `family_chain("toyota")` boş; `--auto9` bu markalar için boş; tier-2 aile tabloları lokal veri yok |
| OBDex genel DTC | `obdex.rs` | 9.533 kayıt (7 YAML); marka bağımsız, Toyota/Lexus/Daihatsu özel açıklama/çeviri değil |
| Statik marka paketleri | `brands.rs` | `toyota` 9 ECU simülasyon profili + 2 örnek DTC; `lexus`/`daihatsu` yok; gerçek tanım değil |
| VIN/WMI | `vin.rs` | Toyota 8 WMI; Lexus/Daihatsu/Scion yok |
| Seed-key | `seedkey.rs` | Toyota/Lexus/Daihatsu algo yok; generic `xor` mevcut; Prius/Aqua araştırma scriptleri (bkz. §5) ECU/kalibrasyona özel, entegre edilmedi |
| ODX/PDX parser | `odx.rs` | Mevcut; Toyota/Lexus/Daihatsu ODX/PDX dosyası yok |
| Rehberli fonksiyon / actuation | `functions.rs`, `actuation.rs` | 21 guided + 10 actuation simülatör rayı; Toyota/Lexus/Daihatsu rutin/aktüatör verisi yok |
| Modül tarayıcı / health | `health.rs` | `--bus auto` HS/MS-CAN sweep + STP53; Toyota/Lexus/Daihatsu adlandırılmış OEM modül profili yok |

---

## 2. Gerçek tarama sayıları (özet)

`oem_toyota::scan_toyota_dir("data/toyota")` (test `real_data_toyota_smoke`,
`--nocapture`):

```text
root=../../data/toyota dbc_files=13 dbc_messages=368 dbc_signals=2447
caruspex_files=10 obdb_repos=92 obdb_commands=17289 obdb_signals=43356
dtc_files=5 other_files=334
```

Alt dizin dağılımı:

| Alt dizin | Dosya | Boyut (B) | Tarayıcı sınıfı / sayı |
| :--- | ---: | ---: | :--- |
| `data/toyota/opendbc` | 14 | 158.386 | 13 `.dbc` → 368 mesaj / 2.447 sinyal; 1 LICENSE → `other_files` |
| `data/toyota/caruspex` | 10 | 665.597 | `caruspex_files=10` (9 CSV + LICENSE) |
| `data/toyota/obdb` | 363 | 12.884.334 | 92 `default.json` → `obdb_repos=92` (17.289 komut / 43.356 sinyal); 271 diğer dosya → `other_files` |
| `data/toyota/dtc` | 16 | 160.914 | 5 `.json` → `dtc_files=5`; 11 TSV/TXT/lisans → `other_files` |
| `data/toyota/pids` | 20 | 536.498 | `other_files` |
| `data/toyota/refs` | 31 | 219.572 | `other_files` |
| **Toplam** | **454** | **14.625.301 (≈13,95 MiB)** | **13 DBC / 10 Caruspex / 92 OBDb / 5 DTC JSON / 334 diğer** |

Parse doğrulaması: `dbc_parsed=13 dbc_failed=0 obdb_parsed=92
obdb_empty=16 obdb_failed=0`. 16 boş OBDb signalset (0 komut / 0 sinyal;
lisans/README'leri yine indi): `Lexus-GS-300`, `Lexus-LC-500`, `Lexus-LX-470`,
`Lexus-RX-350L`, `Perodua-Bezza`, `Toyota-Alphard`, `Toyota-Celica`,
`Toyota-Corolla-iM`, `Toyota-Crown-Signia`, `Toyota-Innova`, `Toyota-Ist`,
`Toyota-MR2`, `Toyota-Proace`, `Toyota-Rush`, `Toyota-T100`, `Toyota-iQ`.

---

## 3. Kaynak tablosu (URL / commit / lisans / boyut / lokal yol / sayılar)

Tüm indirmeler seçmeli ve **commit-pinli** `raw.githubusercontent.com`
URL'leriyle yapıldı (`https://raw.githubusercontent.com/<owner>/<repo>/<commit>/<path>`);
hiçbir repo klonlanmadı, API rate limit'i (`gh api`) aşılmadı. Lisans dosyaları
her kaynağın altına kopyalandı. Lisansı belirsiz/eksik topluluk kaynaklarında
(tag: **lisanssız/topluluk**) proje kararı (2026-12-24: kişisel/ticari olmayan
kullanım, veri lokal ve gitignored) geçerlidir ve aşağıda açıkça işaretlendi.
Techstream/GTS+ gibi kapalı kaynak ikililer kopyalanmadı.

### 3.1 `commaai/opendbc` — MIT · commit `dfc2b59919384371df3ae7fcd931f86515ea9c77` (master)

Lokal kök: `data/toyota/opendbc/` (düz dosya adları + `LICENSE` 1.059 B).
Toplam **14 dosya / 158.386 B**; 13/13 DBC parse → **368 mesaj / 2.447 sinyal**.

| Upstream path | Lokal yol | Boyut (B) | Parse (mesaj / sinyal) |
| :--- | :--- | ---: | ---: |
| `opendbc/dbc/generator/toyota/_community.dbc` | `data/toyota/opendbc/_community.dbc` | 2.192 | 5 / 21 |
| `opendbc/dbc/generator/toyota/_toyota_2017.dbc` | `data/toyota/opendbc/_toyota_2017.dbc` | 27.735 | 50 / 310 |
| `opendbc/dbc/generator/toyota/_toyota_adas_standard.dbc` | `data/toyota/opendbc/_toyota_adas_standard.dbc` | 3.011 | 5 / 36 |
| `opendbc/dbc/generator/toyota/toyota_new_mc_pt.dbc` | `data/toyota/opendbc/toyota_new_mc_pt.dbc` | 739 | 3 / 7 |
| `opendbc/dbc/generator/toyota/toyota_nodsu_pt.dbc` | `data/toyota/opendbc/toyota_nodsu_pt.dbc` | 4.941 | 5 / 34 |
| `opendbc/dbc/generator/toyota/toyota_secoc_pt.dbc` | `data/toyota/opendbc/toyota_secoc_pt.dbc` | 8.006 | 16 / 91 |
| `opendbc/dbc/generator/toyota/toyota_tnga_k_pt.dbc` | `data/toyota/opendbc/toyota_tnga_k_pt.dbc` | 812 | 2 / 7 |
| `opendbc/dbc/toyota_2017_ref_pt.dbc` | `data/toyota/opendbc/toyota_2017_ref_pt.dbc` | 68.172 | 143 / 1.315 |
| `opendbc/dbc/toyota_adas.dbc` | `data/toyota/opendbc/toyota_adas.dbc` | 10.178 | 33 / 179 |
| `opendbc/dbc/toyota_iQ_2009_can.dbc` | `data/toyota/opendbc/toyota_iQ_2009_can.dbc` | 7.268 | 26 / 72 |
| `opendbc/dbc/toyota_prius_2010_pt.dbc` | `data/toyota/opendbc/toyota_prius_2010_pt.dbc` | 7.330 | 26 / 78 |
| `opendbc/dbc/toyota_radar_dsu_tssp.dbc` | `data/toyota/opendbc/toyota_radar_dsu_tssp.dbc` | 6.517 | 19 / 114 |
| `opendbc/dbc/toyota_tss2_adas.dbc` | `data/toyota/opendbc/toyota_tss2_adas.dbc` | 10.426 | 35 / 183 |
| `LICENSE` | `data/toyota/opendbc/LICENSE` | 1.059 | — (MIT) |

Not: `opendbc/car/toyota/*.py`, `opendbc/safety/modes/toyota.h` ve test
dosyaları kod olduğu için indirilmedi; `lexus_*.dbc` veya `daihatsu_*.dbc`
upstream tree'de yok (Lexus/Daihatsu Toyota DBC'lerini paylaşır).

### 3.2 `SenseiIssei/Caruspex` — MIT · commit `2f28b1a41973f5711304e7f7663133d4e21007d7` (main)

Lokal kök: `data/toyota/caruspex/`. Toplam **10 dosya / 665.597 B**;
`caruspex_files=10` (9 CSV + `LICENSE`).

| Upstream path | Lokal yol | Boyut (B) | İçerik / satır |
| :--- | :--- | ---: | :--- |
| `data/ecus/toyota.csv` | `data/toyota/caruspex/ecus/toyota.csv` | 4.910 | Toyota/Lexus ECU aileleri, 56 satır (yorum dahil) |
| `data/ecus/daihatsu.csv` | `data/toyota/caruspex/ecus/daihatsu.csv` | 1.039 | Daihatsu ECU aileleri, 15 satır |
| `data/opendbc/opendbc-toyota.csv` | `data/toyota/caruspex/opendbc/opendbc-toyota.csv` | 2.748 | OBDb/opendbc Toyota & Lexus 2016+ dinleme PID'leri, 47 satır |
| `data/vehicles/world_toyota.csv` | `data/toyota/caruspex/vehicles/world_toyota.csv` | 77.280 | Toyota araç/nesil eşleşmeleri, 372 satır |
| `data/vehicles/jp_toyota_honda_nissan.csv` | `data/toyota/caruspex/vehicles/jp_toyota_honda_nissan.csv` | 23.872 | JP pazarı Toyota/Honda/Nissan, 427 satır |
| `data/vehicles/world_perodua.csv` | `data/toyota/caruspex/vehicles/world_perodua.csv` | 4.164 | Perodua (Daihatsu tabanlı) araçlar, 21 satır |
| `data/shapes/world_toyota.csv` | `data/toyota/caruspex/shapes/world_toyota.csv` | 254.687 | Toyota gövde/nesil şekilleri, 387 satır |
| `data/shapes/jp_toyota_honda_nissan.csv` | `data/toyota/caruspex/shapes/jp_toyota_honda_nissan.csv` | 291.340 | JP pazarı şekilleri, 439 satır |
| `data/shapes/world_perodua.csv` | `data/toyota/caruspex/shapes/world_perodua.csv` | 4.489 | Perodua şekilleri, 20 satır |
| `LICENSE` | `data/toyota/caruspex/LICENSE` | 1.068 | MIT |

Not: Caruspex `data/pids/` (46 dosya + lisanslar) içinde Toyota/Lexus/
Daihatsu PID CSV'si **yoktur**; `data/dtc/` yalnız `uncertain.md` içerir.

### 3.3 OBDb (`github.com/OBDb/*`, CC-BY-SA-4.0) — 92 repo · 363 dosya · 12.884.334 B

Lokal kök: `data/toyota/obdb/<Repo>/` (`signalsets/v3/default.json`,
`generations.yaml`, `README.md`, `LICENSE`). 92 repo commit-pinli indirildi
(her repo için commit SHA ve `default.json` boyutu Ek A'da). 4 dosya türü:
`default.json` 92 dosya / 10.511.351 B; `generations.yaml` 87 dosya / 349.286 B
(5 repo'da yok: `Toyota`, `Lexus`, `Scion`, `Daihatsu`, `Lexus-RX-350L`);
`README.md` 92 dosya / 170.357 B; `LICENSE` 92 dosya / 1.853.340 B (20.145 B
CC-BY-SA-4.0 metni ×92).

| Grup | Repo sayısı | Örnek repolar | `default.json` parse |
| :--- | ---: | :--- | :--- |
| Toyota (`Toyota` + `Toyota-*`) | 62 | `Toyota`, `Toyota-Yaris`, `Toyota-Corolla`, `Toyota-C-HR`, `Toyota-RAV4`, `Toyota-Auris`, `Toyota-Camry`, `Toyota-Hilux`, `Toyota-Proace`, `Toyota-Land-Cruiser-Prado`, `Toyota-bZ4X`, `Toyota-Prius-Prime`, `Toyota-Yaris-Cross`, `Toyota-Corolla-Cross` | 62/62 parse; 11 boş, 51 dolu |
| Lexus (`Lexus` + `Lexus-*`) | 21 | `Lexus`, `Lexus-UX`, `Lexus-NX`, `Lexus-RX`, `Lexus-ES`, `Lexus-IS`, `Lexus-LS`, `Lexus-RZ-450e`, `Lexus-LX-470` (upstream'de `Lexus-LBX` repo'su yok), `Lexus-LS-600h-L` | 21/21 parse; 4 boş, 17 dolu |
| Scion (`Scion` + `Scion-*`) | 5 | `Scion`, `Scion-FR-S`, `Scion-iQ`, `Scion-tC`, `Scion-xB` | 5/5 parse; 0 boş |
| Daihatsu (`Daihatsu` + `Daihatsu-*`) | 3 | `Daihatsu`, `Daihatsu-Hijet`, `Daihatsu-Terios` | 3/3 parse; 0 boş |
| Perodua (`Perodua-Bezza`) | 1 | `Perodua-Bezza` (Daihatsu tabanlı) | 1/1 parse; 1 boş |
| **Toplam** | **92** | | **92/92 parse; 16 boş; 17.289 komut / 43.356 sinyal** |

En büyük 5 signalset: `Daihatsu` 576.613 B, `Lexus` 570.732 B, `Scion`
559.375 B, `Toyota` 367.983 B, `Toyota-Corolla` 256.269 B. Hiçbir dosya 2 MB
sınırını aşmadı; 92 repo'nun tamamı indirildi (prompt "skip >2MB" kuralı
tetiklenmedi). Not: `Lexus-LBX` için OBDb repo'su yok (katalogda Tier B model
olarak vardır; veri yok).

### 3.4 DTC kaynakları — 16 dosya / 160.914 B (`dtc_files=5`, diğer 11)

| Kaynak / commit | Lisans | Upstream path → lokal yol | Boyut (B) | Kayıt |
| :--- | :--- | :--- | ---: | ---: |
| `kierandrewett/obd` · `687ad3ce83259e92373c12cc2b4c72ac44ea2fa1` | MIT | `dtc_codes/toyota.json` → `data/toyota/dtc/kierandrewett_toyota.json` | 50.863 | 844 |
| aynı | MIT | `dtc_codes/lexus.json` → `data/toyota/dtc/kierandrewett_lexus.json` | 2.596 | 44 |
| aynı | MIT | `LICENSE` → `data/toyota/dtc/kierandrewett_LICENSE.txt` | 1.071 | — |
| `parhipov/OBDScanner` · `af1ca44704281e1ff3e2ed84cb55bd92dd9bb996` | MIT | `core/data/dtc/toyota.json` → `data/toyota/dtc/parhipov_toyota.json` | 8.919 | 59 (kaynak: Wal33D dtc-database MIT) |
| aynı | MIT | `core/data/cars/toyota.json` → `data/toyota/pids/parhipov_cars_toyota.json` (PIDs/dialect spec; `pids/` altında) | 61.260 | 10 komut / dialect |
| aynı | MIT | `core/data/licenses/dtc-database-mit.txt`, `LICENSE` → `parhipov_dtc_LICENSE.txt`, `parhipov_LICENSE.txt` | 1.078 + 1.071 | — |
| `Libre-Diagnosctic/libre-automotive-diagnostic` · `9c391ea5abf308b0691b60d647d1f30c02835235` | AGPL-3.0 | `assets/manufacturer_specific_dtc/toyota.json` → `data/toyota/dtc/libre_toyota.json` | 2.159 | 41 |
| aynı | AGPL-3.0 | `LICENSE` → `data/toyota/dtc/libre_LICENSE.txt` | 34.523 | — |
| `abasheer-rion/opendiag` · `479c92d5ddaf66e2f9647ca628bef0e772474566` | Apache-2.0 | `packages/core/data/dtc-maker/toyota.json` → `data/toyota/dtc/opendiag_toyota.json` | 15.435 | 90 (dosyada `confidence:"low"`, `reviewed:false`) |
| aynı | Apache-2.0 | `LICENSE` → `data/toyota/dtc/opendiag_LICENSE.txt` | 11.358 | — |
| `driveforgelabs/vehicle-db` · `f8900a7ec7f29a33d25a4d0fadb6d3a37e4760f7` | MIT | `data/dtc/toyota.tsv` → `data/toyota/dtc/driveforgelabs_toyota.tsv` | 3.852 | 45 (non-JSON → `other_files`) |
| aynı | MIT | `data/dtc/lexus.tsv` → `data/toyota/dtc/driveforgelabs_lexus.tsv` | 4.473 | 49 (non-JSON → `other_files`) |
| aynı | MIT | `LICENSE` → `data/toyota/dtc/driveforgelabs_LICENSE.txt` | 1.085 | — |
| `dsoprea/DtcLookup` · `450f48cf61729ef143ce5483f6f6ff0fe891a74e` | GPL-2.0 | `dtc/resource/lists/codes-Toyota.txt` → `data/toyota/dtc/dsoprea_toyota.txt` | 1.691 | 41 (non-JSON → `other_files`) |
| aynı | GPL-2.0 | `dtc/resource/lists/codes-Lexus.txt` → `data/toyota/dtc/dsoprea_lexus.txt` | 2.647 | 53 (non-JSON → `other_files`) |
| aynı | GPL-2.0 | `LICENSE` → `data/toyota/dtc/dsoprea_LICENSE.txt` | 18.093 | — |
| `dalathegreat/Battery-Emulator` · `fa587267c16976ebf477fdbf35f504a378abf7c2` | GPL-3.0 | `web_data/dtc/*` (24 JSON: BMW, Bolt, BYD, Ford, Kia, MG, Nissan, Renault, Stellantis, Tesla, VAG, Volvo, Fisker…) içinde Toyota/Lexus/Daihatsu **yok** | 0 indirildi | 0 |
| `HaulLogic/obd2-core` · `8470fdc625f94b503b8db6d989bd89df8ca91c49` | NOASSERTION (LICENSE-MIT + LICENSE-APACHE) | Tree tarandı; Toyota/Lexus/Daihatsu DTC/PID verisi **yok** (kod + GM/Ford/RAM spec fixture'ları) | 0 indirildi | 0 |

Toplam ham DTC kaydı: **1.078 JSON kaydı** (844 + 44 + 59 + 41 + 90) +
**188 TSV/TXT kaydı** (45 + 49 + 41 + 53) = **1.266 ham kayıt** (dedupe
edilmedi; kaynaklar arasında tekrar olabilir; hiçbiri Automotive-9/`obd.rs`
sözlüğüne işlenmedi). Lisanslar: MIT, AGPL-3.0, Apache-2.0, GPL-2.0 (karışık;
veri lokal/gitignored, lisans dosyaları yanında).

### 3.5 Topluluk PID / Torque / telemetry kaynakları — 20 dosya / 536.498 B (`pids/`)

| Kaynak / commit | Lisans | Upstream path → lokal yol | Boyut (B) | İçerik |
| :--- | :--- | :--- | ---: | :--- |
| `kutasg/Prius-gen1-torque-PIDs` · `bea705802094b59f0d7a094e919d01206c74511a` | **lisanssız/topluluk** | `nhw11.csv`, `README.md` → `data/toyota/pids/prius-gen1-torque/` | 9.959 + 1.846 | Prius NHW11 Torque Pro CSV, 146 satır (145 PID) |
| `gerdbremer/Prius-gen2-torque-PIDs` · `0f4b56532f3d13a6f17478124194df0853070b64` | **lisanssız/topluluk** | `nhw20-metric.csv`, `nhw20-us.csv`, `README.md` → `data/toyota/pids/prius-gen2-torque/` | 10.506 + 12.085 + 217 | Prius NHW20 Torque Pro CSV (metrik 124 satır / US 137 satır) |
| `4piu/toyota-telemetry-XA50` · `35815aaf249f3e932b985eddfaec698825af1cd9` | **lisanssız/topluluk** | `signals.csv`, `PROTOCOL.md`, `README.md` → `data/toyota/pids/toyota-telemetry-xa50/` | 336.955 + 7.926 + 5.143 | RAV4 Hybrid XA50: 2.792 sinyal / 27 modül (CSV 2.793 satır başlık dahil), DID/bit/formül/okuma protokolü |
| `NathanNam/obd2-logger` · `f93d7a0afb1cfb8aff9681a7db33db46d55804a2` | Apache-2.0 | `LICENSE`, `community-profiles/toyota-{camry,camry-hybrid,rav4,rav4-hybrid}-*.json`, `src/profiles/builtin/{generic-toyota-hybrid,lexus-rx450hl-2020}.json`, `examples/README.md`, `examples/2026-05-03T07-55-45Z__2z6wg3dj.csv` → `data/toyota/pids/obd2-logger/` | 47.702 (10 dosya) | Camry 2018+ (1 PID), Camry Hybrid 2018+ (11), RAV4 2019+ (1), RAV4 Hybrid 2019+ (12), generic-toyota-hybrid (7), Lexus RX450hL 2020 (8) profilleri + örnek CSV |
| `spidero/obdruid` · `ca6ecf5570174ab2ab7fd6b2ec6a2b8fd26144f9` | GPL-2.0 repo; dosya başlığı **CC-BY-SA-4.0** (OBDb türevi) | `src/obdruid/core/pidsets/toyota.toml`, `LICENSE` → `data/toyota/pids/obdruid/` | 24.915 + 17.984 | 40 OBDb reposundan birleştirilmiş Toyota motor/şanzıman PID seti (Mode 21/22, formüller, WMI eşleşmesi) |
| `parhipov/OBDScanner` (yukarıda §3.4) | MIT | `core/data/cars/toyota.json` → `data/toyota/pids/parhipov_cars_toyota.json` | 61.260 | Toyota/Lexus dialect + modül/komut ailesi |

Toplam `pids/` = **20 dosya / 536.498 B**. Lisanssız/topluluk kaynakları
(`Prius-gen1`, `Prius-gen2`, `4piu/toyota-telemetry-XA50`) yalnız lokal
gitignored veri olarak tutuldu; ledger'da açıkça işaretlendi, üçüncü tarafa
yeniden dağıtım için lisans netleştirilmesi gerekir. `JejuSoul` tarzı
Hyundai/Kia repo'su Toyota için bulunamadı; PriusChat/RAV4World gibi forum
eklerindeki CSV'ler (ör. Corolla TS hybrid `corollaPIDs.txt`, RAV4 Hybrid
`Rav4H(Metric).csv.txt`) lisanssız forum eki olduğu ve indirilebilir kalıcı
commit URL'si olmadığı için kopyalanmadı (bkz. §6).

### 3.6 Referans dokümanlar — 31 dosya / 219.572 B (`refs/`)

| Kaynak / commit | Lisans | Upstream → lokal | Boyut | İçerik |
| :--- | :--- | :--- | ---: | :--- |
| `kezarjg/etnga-obd` · `817da3ec8ab83bf31f000b0d1c85716280ccd843` | Doküman **CC-BY-4.0**; `bin/` kod MIT (LICENSE 2.807 B) | `LICENSE`, `README.md`, `CONTRIBUTING.md`, `docs/*.md` (5), `ecus/*.md` (16), `messages/**/*.md` (8) → `data/toyota/refs/etnga-obd/` | 31 dosya / 219.572 B | Toyota eTNGA BEV (bZ4X/Subaru Solterra/Lexus RZ) ECU ve mesaj dokümanları (0x750/0x7D2/0x7DA vb. adresler, modül açıklamaları) + `docs/techstream-research.md` araştırma notları; **ikili/kapalı yazılım yok**, sadece doküman; `other_files` sayılır, parse edilmez |

---

## 4. Entegrasyon ve API özeti

Dosya: `crates/openlaunch-core/src/oem_toyota.rs` (yalnız bu dosya + bu rapor
+ gitignored `data/toyota/` eklendi/değiştirildi; `lib.rs` zaten
`pub mod oem_toyota;` içeriyordu, dokunulmadı). Yeni harici crate bağımlılığı
yok (std-only, offline testler).

| Öğe | İmza / davranış |
| :--- | :--- |
| `ToyotaTier` | `#[derive(Clone, Copy, Debug, PartialEq, Eq)] pub enum ToyotaTier { A, B }`; `as_str() -> &'static str` (`"A"`/`"B"`) |
| `ToyotaModel` | `#[derive(Clone, Copy, Debug, PartialEq, Eq)]`; alanlar `id`, `brand`, `model`, `years`, `platform`, `tier` (`&'static str` / `ToyotaTier`) |
| `TOYOTA_MODELS` | `pub static &[ToyotaModel]`: 28 kayıt; marka sırası `toyota`, `lexus`, `daihatsu`; id'ler tekil lowercase-kebab ve marka önekli (`toyota-`, `lexus-`, `daihatsu-`) |
| `tier_a_models()` / `tier_b_models()` | `Vec<&'static ToyotaModel>`; sırasıyla 14 / 14 |
| `models_by_brand(brand)` | Case-insensitive, trim; bilinmeyen/boş marka → boş `Vec` |
| `model_by_id(id)` | Case-insensitive, trim; bulunamazsa `None` |
| `ToyotaSources` | `#[derive(Clone, Debug, PartialEq)]`; alanlar `root`, `dbc_files`, `dbc_messages`, `dbc_signals`, `caruspex_files`, `obdb_repos`, `obdb_commands`, `obdb_signals`, `dtc_files`, `other_files` (hepsi `usize`/`String`); `to_json() -> Json` aynı 10 alan |
| `scan_toyota_dir(dir: &str) -> Result<ToyotaSources>` | Özyinelemeli, sıralı tarama. `*.dbc` (case-insensitive) → `DbcDatabase::parse` (dosya her durumda sayılır; parse başarısızsa mesaj/sinyal eklemez). `caruspex` yol bileşeni altındaki DBC olmayan dosyalar → `caruspex_files`. `obdb` bileşeni altındaki `default.json` → `obdb_repos` + `ObdbFile::parse` komut/sinyal (bozuk/okunamazsa repo sayılır, 0 ekler). `dtc` bileşeni altındaki `*.json` → `dtc_files` (parse edilmez). Kalan her şey → `other_files`. Eksik/okunamayan/dizin olmayan yol → `Err(Error::Io)` |
| `toyota_report_json(Option<&ToyotaSources>) -> Json` | Determinstik nesne: `models_total`, `tier_a_total`, `tier_b_total`, `brands` (`[{brand, models, tier_a, tier_b}]`, ilk görülme sırası `toyota`, `lexus`, `daihatsu`), `models` (`[{id, brand, model, years, platform, tier}]`), opsiyonel `sources` (`ToyotaSources::to_json()`) |
| `toyota_dtc_lookup(&Auto9Db, code: &str) -> Vec<(String, String)>` | `["toyota","lexus","daihatsu"]` → `automotive9::brand_manufacturers` → `lookup_named`; çift bazında dedupe, sıra korumalı. Bugün üç marka için de `brand_manufacturers` boş → daima boş `Vec`; ileride eklenecek eşleme/sözlük otomatik çalışır |

CLI entegrasyon notu (ana agent için): paylaşılan `crates/openlaunch-cli/src/main.rs`
bu worktree'de değiştirilmedi. Ana agent `oem-toyota` alt komutunu
`openlaunch-core::oem_toyota::{toyota_report_json, scan_toyota_dir,
toyota_dtc_lookup, TOYOTA_MODELS, tier_a_models, tier_b_models,
models_by_brand, model_by_id}` çağrılarıyla bağlayabilir; JSON raporu
`toyota_report_json(sources.as_ref())` doğrudan `json::stringify` ile
serileştirilebilir. `data/toyota` gitignored ve symlink `data -> ...` üzerinden
çalışır; smoke testi `data/toyota` ve `../../data/toyota` yollarını dener, veri
yoksa erken döner (CI'da veri bağımlılığı yoktur).

---

## 5. Test kanıtları

Çalıştırılan komutlar (worktree `/home/kemal/Desktop/wt-toyota`,
`export PATH="$HOME/.cargo/bin:$PATH"`):

```text
cargo test --offline --locked -p openlaunch-core oem_toyota -- --nocapture
  → running 5 tests
    oem_toyota::tests::catalog_has_unique_ids_valid_brands_and_tiers ... ok
    oem_toyota::tests::scan_toyota_dir_aggregates_dbc_caruspex_obdb_dtc_and_other_files ... ok
    oem_toyota::tests::toyota_report_json_is_deterministic_and_carries_sources ... ok
    oem_toyota::tests::toyota_dtc_lookup_respects_brand_mapping_and_ignores_other_manufacturers ... ok
    oem_toyota::tests::real_data_toyota_smoke ... ok
  → test result: ok. 5 passed; 0 failed; 0 ignored; 0 measured; 306 filtered out; finished in 1.78s

cargo test --workspace --offline --locked
  → openlaunch-cli: test result: ok. 36 passed; 0 failed; 0 ignored
  → openlaunch-core: test result: ok. 311 passed; 0 failed; 0 ignored; 0 measured; finished in 11.09s
  → bin/doc-test hedefleri: 0 passed; 0 failed
```

Smoke çıktısı (özet):

```text
oem_toyota smoke: root=../../data/toyota dbc_files=13 dbc_messages=368 dbc_signals=2447 caruspex_files=10 obdb_repos=92 obdb_commands=17289 obdb_signals=43356 dtc_files=5 other_files=334
oem_toyota source: caruspex ... caruspex_files=10
oem_toyota source: dtc ... dtc_files=5 other_files=11
oem_toyota source: obdb ... obdb_repos=92 obdb_commands=17289 obdb_signals=43356 other_files=271
oem_toyota source: opendbc ... dbc_files=13 dbc_messages=368 dbc_signals=2447 other_files=1
oem_toyota source: pids ... other_files=20
oem_toyota source: refs ... other_files=31
oem_toyota obdb: 16 repo EMPTY commands=0 signals=0 (yukarıda listelendi)
oem_toyota parse: dbc_parsed=13 dbc_failed=0 obdb_parsed=92 obdb_empty=16 obdb_failed=0
oem_toyota auto9: dir=../../data/automotive9 total=31268 manufacturers=10 Toyota=None Lexus=None Daihatsu=None
```

Testlerde sentetik `TempTree` fixture'ları kullanılır (DBC 2 mesaj/4 sinyal
×2 + 1 bozuk; 3 OBDb repo: 2 geçerli + 1 bozuk; 2 Caruspex, 2 DTC JSON, 9
diğer dosya). Gerçek veri testi `data/toyota` yoksa erken döner; normal
birim testleri `data/` ağacından bağımsızdır. DTC lookup testi, `Toyota`,
`Lexus`, `Daihatsu`, `Ford` fixture sözlükleriyle dolu bir `Auto9Db` kurar ve
mevcut `brand_manufacturers` eşlemesi boş olduğu için sonucun boş döndüğünü,
Ford'un sızmadığını doğrular; eşleme eklendiğinde test dallanıp beklenen
eşlenmiş sonucu kontrol eder.

---

## 6. Gap listesi ve engeller

| # | Eksik | Durum | Etki / not |
| :---: | :--- | :--- | :--- |
| 1 | Toyota/Lexus/Daihatsu ECU JSON / ddt4all projesi | **0** — `BLOCKED-USER-SEARCH` | `data/ddt4all/` 185 proje / 5.674 ECU JSON içinde Toyota/Lexus/Daihatsu yok; ddt4all topluluğunda Toyota projesi yok. ECU DID/rutin/aktüatör tanımı yok; `ecu-json` / `oem-search` bu markalar için boş. |
| 2 | ODX/PDX / Techstream `.ddb` / CUW/CUWPlus | **0** — `BLOCKED-USER-SEARCH` | Toyota Techstream/GTS+ kapalı kaynak ticari yazılım; `.ddb`/CUW formatları özel. Kapalı ikililer/kod kopyalanmadı, kullanılmadı. Kamuya açık lisanslı ODX/PDX bulunamadı. |
| 3 | DTC sözlüğü (Automotive-9 / resolver / TR) | **YOK** — kısmi ham veri var | Automotive-9'da Toyota/Lexus/Daihatsu dosyası/*mapping* yok; `toyota_dtc_lookup` boş. Yerelde 5 DTC JSON + 2 TSV + 2 TXT (1.266 ham kayıt, §3.4) var; hiçbiri `dtc_resolver`/`automotive9` sözlüğüne işlenmedi (paylaşılan dosyalar bu iş paketinde yasak), dedupe/TR çevirisi yok. OBDex 9.533 genel kayıt marka bağımsız. |
| 4 | DID / rutin / aktüatör / seed-key | **0** (yapılandırılmış) | `seedkey.rs`'de Toyota/Lexus/Daihatsu algo yok; `functions.rs`/`actuation.rs` 21 guided + 10 actuation simülatör rayı genel marka paketleriyle sınırlı; Toyota'ya özel DID/rutin/aktüatör verisi yok. `refs/etnga-obd` yalnız doküman; `pids/toyota-telemetry-xa50` PID/DID okuma listesi içerir ama parser'larımıza bağlanmadı. |
| 5 | CAN/DBC kapsamı | Kısmi | 13 opendbc DBC (368 mesaj / 2.447 sinyal) parse edilir; ancak ddt4all/powertrain body ECU tanımları yok; DBC'ler sinyal decode içindir, UDS/DID/rutin tanımı değildir. |
| 6 | Gerçek araç doğrulaması | **BLOCKED-HARDWARE** | Gerçek adaptör/araç koşusu yok; simülatör ve parse testleriyle sınırlı (donanım olmadan üst sınır ~%95). |
| 7 | Lisans / köken riski | Dikkat | OBDb CC-BY-SA-4.0 (atıf/zorunlu paylaşım); AGPL-3.0 (Libre), GPL-2.0 (DtcLookup, obdruid), Apache-2.0 (opendiag, obd2-logger), MIT (opendbc, Caruspex, kierandrewett, parhipov, driveforgelabs); lisanssız topluluk kaynakları (Prius Torque CSV'leri, 4piu XA50) lokal/gitignored ve ledger'da işaretli; kamu dağıtımından önce lisans netleştirilmeli. |
| 8 | Scion / Perodua katalog kimliği | Kapsam dışı bırakıldı | Prompt izin verilen marka kimlikleri `toyota`, `lexus`, `daihatsu`; OBDb Scion (5 repo) ve Perodua-Bezza (1 repo) verisi indirildi ama katalogda ayrı marka açılmadı (gerekirse sonraki turda `scion`/`perodua` eklenebilir). |
| 9 | Lexus LBX OBDb verisi | Yok | Upstream OBDb'de `Lexus-LBX` repo'su yok; katalogda Tier B model var, veri yok (Toyota Yaris Cross platformuyla ilişkili). |
| 10 | EV/şarj verisi (bZ4X/bZ3/RZ) | Kısmi | OBDb `Toyota-bZ4X` 1 repo var; bZ3, RZ için OBDb repo yok; `refs/etnga-obd` bZ4X/RZ dokümantasyonu içerir; şarj/BMS DID/aktüatör tanımı yok. |

---

## 7. 2. tur arama notları (eksik ECU JSON / ODX / PDX / DTC / seed-key)

İkinci turda GitHub code/repo aramaları (`gh search code/repos`, web search)
ve doğrudan tree incelemeleri yapıldı; bulunan adaylar ve neden kullanılmadığı:

### 7.1 DTC adayları (lisanssız veya lisans/dosya boyutu uygun değil)

| Repo / commit | Bulgu | Neden kopyalanmadı |
| :--- | :--- | :--- |
| `petrpatek/obd2-mcp-server` · `03d351e7cc33c0985ca816716273804d9bb24bfc` | `dtc_db/toyota/{codes,index,submodels,procedures}.json` (~205 KB) + aynı Lexus dosyaları (~69 KB); kod/açıklama + prosedür metinleri | Repo lisansı **yok**; 274 KB veri lisanssız çoğaltma riski nedeniyle ledger'da not edildi, indirilmedi |
| `peyo/dtc-and-vin-data` · `91c6aaa952b5806b00cd5e1aeecfb5099ba1d2a8` | `dtc/p/toyota.json` 3.530 B + `dtc/p/per_manufacturer/toyota.json` 4.186 B | Lisans **yok**; küçük ve kaynak belirsiz, indirilmedi |
| `eron93br/carOBD` · `bf09e1c00f8443212fdbf4b09e8b2a468badd775` | Toyota Etios 2014 OBD-II veri tabanı; `obdiidata/drive*.csv` + `idle*.csv` (toplam ~14 MB ham log), `firmware/toyotaEthios.txt` | Lisans **yok**, veriler ham sürüş logu; indirilmedi |
| `alexqem/chrtweaker` · `22e8543975766f094c1c5eb74e51fb649b62f4f5` | Toyota C-HR NGX10 için `mycar/data/toyota_dtc.json` 604.276 B + telemetri kodu | Lisans **yok**; indirilmedi |
| `erdesigns-eu/Delphi-OBD` · `99222f6c17c665c1fbe33e26b4a7c0486231ce53` | `catalogs/dtc-toyota.json` 21.544 B, `catalogs/toyota.json` 952.031 B; `catalogs/oem/toyota/{pids,dids}.json` **boş seed** (0 PID/0 DID), `dtcs.json` 1.682 B | Lisans "Delphi-OBD Proprietary License" (kod MIT + docs CC-BY-4.0 değil; doküman/veri özel); veri kopyalanmadı; PIDs/DIDs dosyaları zaten boş |
| `kaikozlov/toyota-diagnostics` · `6df0e24d5e696a33d5dd3acd27234ec26e12cb56` | `catalog/catalog.sqlite` Git LFS pointer: **344.793.088 B (344,8 MB)**; Go CLI + `internal/catalog/catalogtest/schema.sql` 69 KB | **100 MB kuralı** nedeniyle indirilemez; repo lisansı **yok**; katalog Techstream DDB türevi olabileceği için köken/lisans riski yüksek |
| `kaikozlov/ghidra_rh850` | `docs/tooling/techstream.md` + `techstream-ddb-pipeline.md`: Techstream V18.00.003/GTS+ `.ddb` ve CUW analiz dokümantasyonu (ör. 54 DTC, 12 supported-PID, 111 freeze-frame kaydı; kapalı Techstream ikilileri ignore) | Kapalı Techstream kaynaklı türev veri; dokümanlar yalnız araştırma notu olarak anıldı, veri/ikili indirilmedi |
| `gon7187/techstream` (MIT) · `e2cec29fd86af4427a9f7ba06a61df8ad9368fb8` | Bağımsız Linux Techstream çalışma tezgahı; doküman + sentetik fixture'lar, OEM veri dağıtmıyor | Gerçek Toyota/Lexus veri dosyası yok; 468 dosya/kod; veri olmadığı için kopyalanmadı |

### 7.2 Seed-key / SecOC / ECU araştırmaları

| Repo / commit | Bulgu | Durum |
| :--- | :--- | :--- |
| `shutingrz/aqua-engine-ecu-hack` (lisans yok) · `0c320853897dd24285aa75bdccc784d661e3b780` | Toyota Aqua (Prius C) NHP-10 ECM `89661-52U90`; SecurityAccess 4-byte XOR araştırması, `security_algo_params` kullanıcı tarafından girilen `xorkey`'e bağlı; `seed_log/` 200K+ satır örnek log | ECU/kalibrasyona özel, sabit genel algo değil; lisans yok; `seedkey.rs` değiştirilmedi, veri kopyalanmadı |
| `andrewraharjo/CAN-Bus-Hack_Prius_Focus` (MIT) · `b2a73dfb4a3762d8439acd64d2e1b5d729988b2e` | 2010 Prius ECU listesi + `config.py` sabitleri (`PriusEffectiveKey=0x00606000`, `PriusABSKey=0x00252500`), `security.py` SJB/PCM 32-bit bit-mixing seed-key kodu | Eski Prius (2010) araştırma kodu; tek ECU'ya özel sabitler; generic algoritma değil; kopyalanmadı |
| `I-CAN-hack/secoc` (lisans yok) · `4ce19cc31ff560b697bcd59cc3db55711f50b7b3` | 2021+ RAV4 Prime / Sienna EPS SecOC anahtar çıkarma exploit'i; `SEED_KEY_SECRET` sabit AES anahtarı, payload/shellcode; donanım (comma panda) ve araç içi kod çalıştırma gerektirir; profil dışı | Güvenlik/etik ve donanım gereksinimi nedeniyle kapsam dışı; yalnız not |
| `optskug/docs` (web araması) | Toyota TSK/SecOC anahtar çıkarma araştırmaları; 2022+ modellerde HSM/TSK nedeniyle genellikle başarısız | Yalnız araştırma notu; veri yok |

Sonuç: Toyota/Lexus/Daihatsu için **kamuya açık, lisanslı, genel geçer bir
UDS seed-key algoritması veya ECU DID/rutin veri tabanı bulunamadı**; mevcut
araştırmalar ECU/kalibrasyon/donanım bağımlı.

### 7.3 PID / telemetry / DTC faydalı forum & web ipuçları (kopyalanmadı)

- PriusChat: "Custom PIDs for Torque Android app" (usbseawolf2000, 2011) —
  Prius v/Gen3 CSV ekleri; "Gen IV Prius Custom PIDs" (2016); "Corolla TS
  hybrid custom Torque PIDs" (`corollaPIDs.txt`, 12.5 KB, 2025) — forum eki,
  kalıcı commit URL'si ve lisans yok.
- RAV4World: "Rav4 Hybrid Torque Pro PIDs" (`Rav4H(Metric).csv.txt` 13.3 KB,
  `Rav4H(Metric)-HVB.csv.txt` 4.8 KB, `Rav4H(Metric)-set.csv.txt` 1.9 KB,
  2022) — forum eki, lisans yok.
- PriusChat "Reverse engineering PIDs", Techstream snapshot karşılaştırma
  yöntemi — yöntem notu; veri değil.
- Yukarıdaki OBDb/opendbc dışı topluluk PID kaynaklarından lisanslı olanlar
  (`NathanNam/obd2-logger` Apache-2.0, `spidero/obdruid` CC-BY-SA-4.0 dosya
  başlığı) §3.5'te indirildi; lisanssız Torque CSV'leri (Prius gen1/gen2,
  4piu XA50) yalnız lokal/gitignored olarak işaretlendi.

---

## 8. Kullanıcı deep-search prompt'u (PLAN §10.7)

```text
Amaç: OpenLaunch-TR (kişisel, ticari olmayan diyagnostik platform) için OEM veri
derinliğini artırmak. Aşağıdaki marka/model/ECU/veri eksiklerini deep search ile
internette ara ve bulduğun kaynakların URL'lerini, dosya türlerini ve içerik
özetlerini (mümkünse indirilebilir ham dosya/bağlantı; lisans bilgisiyle) döndür.

Marka grubu: Toyota / Lexus / Daihatsu (WP4 marka #7)
Öncelikli modeller:
- Toyota: Yaris (2005–2025), Corolla E150–E210 (2007–2025), C-HR (2016–2025),
  RAV4 (2006–2025), Auris (2007–2018), Camry (2006–2025), Hilux/Proace
  (2005–2025), Land Cruiser/Prado (2005–2025); Tier B: bZ4X (2022–2025),
  bZ3 (2023–2025), Prius PHEV/Prime (2012–2025), Yaris Cross (2020–2025),
  Corolla Cross (2020–2025), Crown (2018–2025), Mirai (2014–2025), GR Yaris
  (2020–2025)
- Lexus: UX (2018–2025), NX (2014–2025), RX (2015–2025), ES (2018–2025),
  IS (2013–2025), LS (2017–2025); Tier B: RZ (2023–2025), LBX (2023–2025),
  LX 600/LX 700h (2021–2025)
- Daihatsu: Hijet (2005–2025), Terios (2006–2025), Move (2005–2025)
Elimizde olanlar:
- data/toyota/opendbc: 13 DBC (commaai/opendbc MIT, 368 mesaj / 2.447 sinyal)
- data/toyota/obdb: 92 OBDb repo (CC-BY-SA-4.0; 92 default.json parse, 17.289
  komut / 43.356 sinyal; 76 dolu, 16 boş; Scion/Perodua dahil)
- data/toyota/caruspex: 10 Caruspex CSV/LICENSE (MIT; ECU/araç/şekil listeleri)
- data/toyota/dtc: 5 DTC JSON + 2 TSV + 2 TXT (1.266 ham kayıt; MIT, AGPL-3.0,
  Apache-2.0, GPL-2.0 karışık; dedupe/entegrasyon yok)
- data/toyota/pids: Prius NHW11/NHW20 Torque CSV, RAV4 XA50 telemetry (2.792
  sinyal), obd2-logger profilleri, obdruid toyota.toml, parhipov Toyota ailesi
- data/toyota/refs/etnga-obd: bZ4X/Solterra/RZ ECU & mesaj dokümanları +
  Techstream araştırma notları (CC-BY-4.0 doküman)
- data/automotive9: 10 marka / 31.268 kod; Toyota/Lexus/Daihatsu YOK
- data/ddt4all: 185 proje / 5.674 ECU JSON; Toyota/Lexus/Daihatsu YOK
Aranan eksikler (BLOCKED-USER-SEARCH):
1. Toyota/Lexus/Daihatsu ECU tanım dosyaları: ddt4all uyumlu ECU JSON/XML,
   DID listeleri (0x22 okuma), rutin kontrolleri (0x31), aktüatör testleri
   (0x2F/0x31), güvenlik erişimi (0x27) tanımları — özellikle Tier A
   modeller (Yaris, Corolla E150–E210, C-HR, RAV4, Auris, Camry, Hilux/Proace,
   Land Cruiser/Prado; Lexus UX/NX/RX/ES/IS/LS) ve Tier B EV'ler (bZ4X, bZ3,
   RZ, LBX, LX600).
2. ODX/PDX veya Techstream .ddb/CUW/CUWPlus tabanlı açık lisanslı veri
   setleri (kapalı Techstream ikilileri/kod kopyalanmamalı; yalnız yasal ve
   lisansa uygun kamu kaynakları).
3. Toyota/Lexus/Daihatsu DTC sözlüğü: marka/model bazlı DTC JSON/CSV/TSV,
   description + sistem + model/yıl eşleşmesi; mümkünse Türkçe açıklamalar
   (Automotive-9 veya OBDex formatında); mevcut 1.266 ham kaydın dedupe/
   doğrulama kaynakları.
4. Seed-key / SecurityAccess: Toyota/Lexus/Daihatsu ECU'ları için açık
   lisanslı, ECU bağımsız veya parametrik seed-key algoritması; Prius/Aqua/
   RAV4 Prime araştırmalarında kullanılan parametre tabloları (yasal,
   donanım exploit'i olmayan doküman/kod).
5. Topluluk PID/Torque/telemetry setleri: özellikle Prius gen3/gen4/Prime,
   Corolla Hybrid, Camry Hybrid, RAV4 Hybrid, C-HR Hybrid, Yaris Hybrid,
   Lexus NX/RX/UX/ES hybrid ve bZ4X/RZ EV batarya/şarj PID'leri
   (lisanslı, commit-pinli CSV/JSON; lisanssız olanlar işaretlenmeli).
Aranacak kaynak türleri: GitHub/GitLab repoları (code search: toyota pid csv,
prius torrent/pids, lexus pids, toyota dtc json, toyota ecu json, toyota odx,
toyota pdx, toyota seed key, toyota security access, toyota did list),
ddt4all/OpenVehicleDiag/Caruspex tarzı topluluk veri tabanları, OBDb yeni
repo'ları, forum ekleri (PriusChat, RAV4World, LexusOwnersClub vb. — kalıcı
URL + lisans notu ile), servis dokümanları/parça numaraları, OBDex/TR
kaynakları, açık lisanslı tez/araştırma raporları.
Arama ipuçları: "toyota" "did" "routine" json; "lexus" "0x27" seed key;
"toyota" "ecu" "ddt4all"; "toyota" "odx"/"pdx"; "Toyota" "Techstream" "ddb"
parser; "Prius" "Torque" CSV; "RAV4" "PID" CSV; "bZ4X" diagnostic; "e-TNGA"
OBD; "89661" (Toyota ECM parça numarası formatı) + dump/firmware; "Lexus"
"RX450h" PID; "Toyota" "DTC" json github. Kapalı kaynak Techstream/GTS+
kurulum dosyaları, lisans anahtarları veya izinsiz OEM veri tabanı
kopyalarını önerme.
Beklenen çıktı formatı: her kaynak için URL + commit/tarih + lisans + dosya
türü + ilgili model/ECU + bayt boyutu + içerik özeti + indirilebilir ham
dosya/bağlantı; bulunamayanlar için "bulunamadı" notu; lisansı belirsiz
kaynaklar açıkça "lisanssız/izin gerekli" olarak işaretlenmeli.
```

---

## 9. Sıradaki marka

Sıradaki WP4 markası **#8 Mercedes-Benz / Smart / Maybach** (`wt-mercedes`).
Bu iş paketinde `data/mercedes` ve Mercedes ile ilgili hiçbir dosyaya
dokunulmadı; paralel worktree yalnız `data/mercedes` altında çalışır.

---

## Ek A — OBDb repo commit pinleri (92 repo)

Biçim: `Repo  commit  default.json bayt  durum` (`EMPTY` = parse edildi, 0
komut/0 sinyal; `ok` = dolu). Tüm repo'lar `https://raw.githubusercontent.com/OBDb/<Repo>/<commit>/...`
URL'siyle indirildi; lisans CC-BY-SA-4.0 (`LICENSE` her repo altında).

```text
Repo	commit	default.json	parse
Daihatsu	3fb284dcca5d762401e1c2ca59b6d3642581b35c	576613	ok
Daihatsu-Hijet	869042cdeaf6657be3d90288bc836b9bc5b20c12	66712	ok
Daihatsu-Terios	2c33e1922272718841c6427b582d4bb106592041	66148	ok
Lexus	466789e986aa6d91ea17a259c3ead7c9958842b1	570732	ok
Lexus-CT-200h	04330415f37c918d8fdbc5e75e1c960cfd249b6f	153418	ok
Daihatsu	3fb284dcca5d762401e1c2ca59b6d3642581b35c	576613	ok
Daihatsu-Hijet	869042cdeaf6657be3d90288bc836b9bc5b20c12	66712	ok
Daihatsu-Terios	2c33e1922272718841c6427b582d4bb106592041	66148	ok
Lexus	466789e986aa6d91ea17a259c3ead7c9958842b1	570732	ok
Lexus-CT-200h	04330415f37c918d8fdbc5e75e1c960cfd249b6f	153418	ok
Lexus-ES	729c65e816967e03decea0f8fad479d607503065	60211	ok
Lexus-ES-300h	6bd6c3da4a6cef031b8a88b952f7a66dc9b5bb88	186643	ok
Lexus-GS-300	8b6d3c6a73ef55e8e89411e96523cd28fa61dfee	381	EMPTY
Lexus-GS-350	6c910f148d37255a007cc9de2b20b970f807c5e2	62921	ok
Lexus-GX	991da296157df2956819dc393e86e3c72a70993f	141629	ok
Lexus-GX-460	0c3e02225d5e76619b9e06684e73b5d5e95c177d	149027	ok
Lexus-GX-470	06a5fa13139702ad3cd9ef64059ace873a8111bd	61274	ok
Lexus-IS	75c6623604070a9d9fc74ced1bf1fde5160e6a29	132526	ok
Lexus-LC-500	92cda6e7a8ada8e922cdfff4a8ddd4bfddab74ab	381	EMPTY
Lexus-LS	6f9680313479ba10c9cdb9b24a2997dcee159a23	53262	ok
Lexus-LS-600h-L	78e7dff899d2257fa765cc3b9a170877f9bc35da	51003	ok
Lexus-LX-470	bb594ab7a45c0616eb97f24a20d5f2cb8a3642a0	381	EMPTY
Lexus-NX	0b1d11494323282fff4277a3e3774cb72acabe08	71374	ok
Lexus-NX-350h	40c7c8f15d1047a43f581c28ec5313134e3b4710	65524	ok
Lexus-RC	9abee492f4ad8456f54c15eed6504c43220ba91b	104983	ok
Lexus-RX	82d862fcf11c836958f200fa12da13db783a0d15	102493	ok
Lexus-RX-350L	0cc45ae4a76dc7a5c15009300c24ff42672dbcbd	381	EMPTY
Lexus-RZ-450e	1f692dce6ca521e29de57d969d28407fa136025e	27440	ok
Lexus-UX	d31d9e2ceeb177799fcd7396ae1ee99b88c941f7	169015	ok
Perodua-Bezza	1db54ccd2138f1841e84f5398d2940ed23fd1b42	381	EMPTY
Scion	7d21e635f6867b412269d03b888bd23e06235c78	559375	ok
Scion-FR-S	422e5265d8585b6c2f41f52b45b88bb0432b61d7	33336	ok
Scion-iQ	ef41177c368f01b7674431b1b80d124bfe63acc4	124289	ok
Scion-tC	329cd16e80cd4ddbc19bccaf82e18fbce70758eb	132226	ok
Scion-xB	bb5f86f64c8cb08cfe70c30ffe84733b83f1938e	123081	ok
Toyota	768c987b0b50348d9b6206bb7f106be8fba0a880	367983	ok
Toyota-4Runner	d80d3db599144f7ef74ce0d39326693adbafbef9	111144	ok
Toyota-Allion	e305cab17a3bf046e34b40bfbd270f4ac0a53edb	47512	ok
Toyota-Alphard	4297c8fc50355568e73d2beb81cd4f3dd82d07a7	381	EMPTY
Toyota-Aqua	80b89d0dab826017891392d12fa6319107945150	136734	ok
Toyota-Auris	0b1c65911862082d861344fb48ff3a90da38b770	86053	ok
Toyota-Avalon	9095b8596eb82bdff1ba24b68b7b04b6bb4e04cb	73293	ok
Toyota-Avalon-Hybrid	5ec87291cdcdfc704128a55f8436386c1dff2728	159820	ok
Toyota-Aygo	013999375a19fc481be2cc611590f3bdc0f61329	71707	ok
Toyota-C-HR	7874bf809b289bc6a8634aeb5ed4b10328ed30dc	161301	ok
Toyota-Camry	3b27c87ba8da85c0ca0310e19ada474a9aa5f5c6	142848	ok
Toyota-Camry-Hybrid	ea76039fba16abff136ccda4d30c7fb738c03d2d	212627	ok
Toyota-Celica	566fa57351b9964b52fce6545f341b3d79463dde	381	EMPTY
Toyota-Corolla	a154d5e7fce27f5ad63744641b42b533b8b1d617	256269	ok
Toyota-Corolla-Cross	18af61c28f386b7a48b50f8d892088f83f8b46e4	115310	ok
Toyota-Corolla-Hybrid	46740102be12ac40a1861d40ef2d50fcdbacc6c0	84290	ok
Toyota-Corolla-iM	ac85e90f415057843bbac29594ef259c86cae691	381	EMPTY
Toyota-Crown	8f349928ebe2eb0c8203d2d8fdf66b90b96682ab	155001	ok
Toyota-Crown-Signia	da9ba66addd4438112b3f826074575bbed3f7f7c	381	EMPTY
Toyota-FJ-Cruiser	e77911ab6de3a5f79598130fc61c59b2b6308f7d	70772	ok
Toyota-Fortuner	78c746194ebdaaeef10d5c4a9fa9a0265e51bc7b	118764	ok
Toyota-GR-Corolla	d6fdbbbde2da8ab00e2910391590aacc4e4652e4	80388	ok
Toyota-GR-Supra	46a37b3494f00ef13ab9f7af9ea8547a2ef0a5bf	221271	ok
Toyota-GR-Yaris	82abcfd74066b0de3af6849599ef829eeba89d3c	27385	ok
Toyota-GR86	1189c41b86c0753b641bef1ff230349e70a050e6	39782	ok
Toyota-GT86	19bea755754ef43fb4d26614428afdd3e144b7cc	30131	ok
Toyota-Grand-Highlander	6d3f1388eb083f5e2723fcd436d32582923da5e0	145225	ok
Toyota-Grand-Highlander-Hybrid	0973a0684fa0be359c0877f0fda14ca1f3b21c45	84648	ok
Toyota-Hiace	02c694a43bdcde2b549234b3e8d7f878622622d1	62007	ok
Toyota-Highlander	a564193fbd4853f74396ffc975cd052cb8e98198	154160	ok
Toyota-Hilux	d2d3719c1d695d5444b3b0db8110ebbb5a823bb4	119365	ok
Toyota-Innova	573f2029138de54a38582aed90cf9e26465b180f	381	EMPTY
Toyota-Ist	d5d17f6c494ce9c85cd2a2af5d83225612d1e5fa	381	EMPTY
Toyota-Land-Cruiser	dcdfecfea4d5b4338fb9d215d67a7837983b0767	222502	ok
Toyota-Land-Cruiser-Hybrid	f6596da095fb1465c245acd6a07ea01387c72388	206916	ok
Toyota-Land-Cruiser-Prado	454bf2f962351bfe4fa6687bc7d8a5dc9e60c984	107621	ok
Toyota-MR2	a766a77809f9495e3355ff8a016634a4179ab7c6	21	EMPTY
Toyota-Matrix	1069c568fc1fd10c98ba6bec37384483aab11601	123836	ok
Toyota-Mirai	eeb40df7167b045aa58fc3a1d2f0ef479354b0da	40070	ok
Toyota-Prius	50145e41d43860f5cac4314925c4183531f584fa	219592	ok
Toyota-Prius-Prime	befe855e414111bf5b1c012d475c9e2be88eea5d	127192	ok
Toyota-Prius-v	63440628a3b92c9df45d9dacd5435b3814a7c968	196539	ok
Toyota-Proace	267301f08460ab84b740e9eb6046f85c3efd445f	381	EMPTY
Toyota-RAV4	0bbbfc0e0c3a3a9947ce830f129af3d228c9a79a	146024	ok
Toyota-RAV4-Hybrid	0cceade39b08f6b7e06b03766c3f46672e45f240	242313	ok
Toyota-RAV4-Prime	d4de47a9c12eb174d57372b1a476d7687387cf21	106457	ok
Toyota-Rush	7d3f24f6614946b93a67ee05ddbf9e37dd2b4717	381	EMPTY
Toyota-Sequoia	bc485189df6d600cc92e97a01e57a8e317734490	152346	ok
Toyota-Sienna	341091253e1c956761cd2bb918f1bb76f30e92a0	149830	ok
Toyota-Sienna-Hybrid	4884ed081951d604433241845a1db25bb000a37f	92867	ok
Toyota-T100	290495d4fac2b3eb3eff88245c762cb358272484	381	EMPTY
Toyota-Tacoma	183c1fec5b3b921bf18a002d218f7b5fce9647ab	144853	ok
Toyota-Tundra	f0d38be25cb21807b9e9a0dc7e11ea950d39137c	157257	ok
Toyota-Veloz	359605e6e59d246fd960c07236b6e0f27de1e06b	66268	ok
Toyota-Venza	c948e6d3b5913b4506d2f9ea6ba0826cb552dd74	116454	ok
Toyota-Venza-Hybrid	2f674b42603d5a381248ff44e7d5c80bc6ab6135	236845	ok
Toyota-Vios	7393eb665cc90d0f68083a2db2ee97cf5b25bef9	59564	ok
Toyota-Yaris	56f333f47963305748cb97db40d8a9c8e439aa15	176699	ok
Toyota-Yaris-Cross	bc192acc0abd28b4a462217cf7461168cb94c8fe	167476	ok
Toyota-Yaris-iA	f2dd805532a75599d394fefbd35e6ae1d5278101	20138	ok
Toyota-bZ4X	90d8a2ed393ef500b49f5fc4daafdd0fd03550ad	44911	ok
Toyota-iQ	a7ef5b2b60a1e5f104e4c58181c238906b7aca35	381	EMPTY
```


## Ana ajan entegrasyonu (2026-12-24, main)

- Worktree branch `feat/toyota` -> `main` merge (temiz; `lib.rs` `pub mod oem_toyota;` eklendi); ana ajan CLI/MCP entegrasyonu: `oem-toyota <toyota_dir> [dtc <code> [auto9_dir]]` (`main.rs`), MCP whitelist'e `oem-toyota` eklendi; CI fixture smoke satırları (`.github/workflows/ci.yml`).
- Ana dal gerçek smoke:
  - `oem-toyota data/toyota` -> `models_total=28` (14 Tier A + 14 Tier B; Toyota 16, Lexus 9, Daihatsu 3); `sources`: 13 DBC -> 368 mesaj / 2.447 sinyal, 10 Caruspex, 92 OBDb repo -> 17.289 komut / 43.356 sinyal, 5 DTC JSON, 334 diğer (454 dosya / 13,95 MiB).
  - `oem-toyota data/toyota dtc P0301 data/automotive9` -> `count=0` (Automotive-9'da Toyota/Lexus/Daihatsu sözlüğü yok; `brand_manufacturers` eşlemesi eklenince otomatik).
- Toplam ana dal testleri: **311 core + 37 CLI** yeşil.


---

## 7. Son Deep-Search Bulguları ve Kalıcı Kaynaklar (2026-12-24)

- **Lokal (0 MB indirme, bağlanacak — `WP7`):**
  - `data/toyota/dtc/` (16 dosya / 157 KB — `kierandrewett_{toyota,lexus}.json`, `parhipov_toyota.json`, `libre_toyota.json`, `opendiag_toyota.json`) ortak DTC okuyucuya bağlanacak (Automotive-9'da 0 olan Toyota/Lexus DTC kapsamını açar).
  - `data/toyota/pids/` (20 dosya / 524 KB — `nhw11.csv`, `nhw20-metric.csv`, `toyota-telemetry-xa50/signals.csv`, `obd2-logger/*.json`) `pid-csv` / `equation.rs` üzerinden bağlanacak.
- **Kalıcı referans siteleri (`WP9`):** `https://priuschat.com` & Hybrid Assistant (Toyota/Lexus Mode `0x21`/`0x22` hibrit batarya PID'leri). *(Not: `gon7187/techstream` 19.18 MB incelendi — Toyota araç PID/DID verisi değil Techstream DLL analiz çıktısı olduğu için elendi.)*
- **Kesin sınır (`BLOCKED-HARDWARE`):** Techstream `.ddb`/CUW kapalı ECU rutinleri ve aktif testler fiziksel araçta Y-splitter ile yakalanacaktır.
