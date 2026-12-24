# WP4 — Volkswagen Grubu (VAG) Derin Arama + Entegrasyon + Gap Raporu

Tarih: 2026-12-24 · Branch/worktree: `feat/vag` (`/home/kemal/Desktop/wt-vag`) ·
Kod: `crates/openlaunch-core/src/oem_vag.rs` (yeni) · Lokal veri: `data/vag/`
(gitignored, toplam **576 dosya / 3.389.360 bayt ≈ 3,23 MiB**; 40 MB bütçesinin
altında). Hiçbir paylaşılan dosya değiştirilmedi; `git add/commit/push/merge`
yapılmadı.

---

## 1. Hedef vs mevcut

### 1.1 Başlangıç durumu (ölçülü)

| Alan | Durum |
| :--- | :--- |
| VW Grubu ddt4all projesi | **0** (lokal `data/ddt4all/` yalnız Renault/Dacia/Nissan/Mercedes/Lada projeleri; PLAN §10.3 başlangıç: 0) |
| VW Grubu ECU JSON / ddt4all `ecu-json` | **0** |
| VW/Audi/Seat/Cupra/Skoda/Porsche ECU tanım dosyası (ddt4all/ODX/PDX) | **0** (yalnız 1 küçük VW36X araç-bilgisi ODX taslağı; ECU DiagLayer/PDX değil) |
| VCDS `.lbl` külliyatı | Önceden lokal veri yoktu (PLAN'da yalnız WP1 smoke kaydı vardı) |
| Opendbc VAG DBC | Lokal veri yoktu |
| Automotive-9 `Volkswagen` | **9.137 DTC** (mevcut `data/automotive9/Volkswagen.json`, 857.212 B) |
| Statik `vag` marka paketi | `brands.rs` içinde 8 ECU'lu simülasyon profili (gerçek DID/rutin verisi değil) |

### 1.2 Bu iş paketiyle gelenler

- `oem_vag.rs` içinde **36 model ailesi** (hedef ≥25): **28 Tier A** + **8 Tier B**,
  6 marka (`volkswagen`, `audi`, `skoda`, `seat`, `cupra`, `porsche`). Girdiler
  yalnız açıklayıcı metadata (id, marka, model, yıllar, platform, tier); hiçbir
  CAN ID/DID/DTC/rutin uydurulmadı.
- `scan_vag_dir`: `data/vag/` altında **521 `.lbl` (521 parse, 7.990 blok)**,
  **7 `.dbc` (tamamı parse → 618 mesaj / 7.274 sinyal)**, **6 Caruspex dosyası**,
  **42 diğer dosya**. (Ana ajan `dbc.rs` `BO_TX_BU_`/`SG_MUL_VAL_` düzeltmesi ve
  `lbl.rs` CP1252 lossy okuma düzeltmesinden sonra.)
- `vag_report_json`: katalog + marka/tier sayıları + opsiyonel kaynak sayıları
  (deterministik JSON).
- `vag_dtc_lookup`: `vag` marka zinciri üzerinden `Volkswagen` DTC sözlüğü
  (Automotive-9; fixture ve gerçek veri testli).
- İkinci tur GitHub aramasında bulunup eklenen kaynaklar: `ArtemDit/VAGDroid`
  (517 `.lbl`), `gnits/vag-labels` (3 `.lbl`), `speedbyte/code_composer_build`
  (1 VW ODX taslağı), `kierandrewett/obd` (VW DTC JSON), `Libre-Diagnosctic/...`
  (VW DTC JSON). Ayrıntılar §2'de.

### 1.3 Mevcut repo yetenekleri (VAG ile ilişkili)

| Yetenek | Dosya | Durum / sınır |
| :--- | :--- | :--- |
| VCDS `.lbl` parser (blok/alan/REDIRECT zinciri) | `lbl.rs` | `LblFile::parse`, `resolve_in_dir`; ana ajan düzeltmesiyle `resolve_in_dir` CP1252 dosyaları lossy UTF-8 okur (`03G 906 018 DT` çözülür) |
| Salt-okunur DBC reader + sinyal decode | `dbc.rs` | `DbcDatabase::parse`, `BO_`/`SG_`; ana ajan düzeltmesiyle `NS_` içindeki `BO_TX_BU_`/`SG_MUL_VAL_` satırları atlanır, 7/7 VW DBC parse edilir (618 mesaj / 7.274 sinyal) |
| KWP1281 (eski VAG KKL) subset + simülatör | `kwp1281.rs` | Blok codec, handshake, fault/group-read; yalnız simülatör testli |
| VW/Audi SA2 bytecode VM | `sa2.rs` | Seed/key algoritma VM'i |
| VAG SA2 seed-key | `seedkey.rs` | Algoritmalar mevcut; ECU bazlı seed/key/level veri seti yok |
| Automotive-9 DTC sözlüğü | `automotive9.rs` + `data/automotive9/` | `vag` → `Volkswagen` (9.137 kod); `vag_dtc_lookup` bunu kullanır |
| DTC resolver | `dtc_resolver.rs` | `vag` → `vw/volkswagen/audi/seat/skoda` aile zinciri → Automotive-9 |
| Statik marka paketi | `brands.rs` | `vag` 8 ECU simülasyon profili (gerçek tanım değil) |
| ODX/PDX parser | `odx.rs` | Mevcut; indirilen VW ODX yalnız araç-bilgisi taslağı (§2) |

### 1.4 `VAG_MODELS` katalogu (36 model ailesi)

| id | Marka | Model | Yıllar | Platform | Tier |
| :--- | :--- | :--- | :--- | :--- | :---: |
| `volkswagen-polo` | volkswagen | Polo | 2001–2025 | PQ25 / MQB-A0 | A |
| `volkswagen-golf` | volkswagen | Golf IV–VIII | 1997–2025 | PQ34 / PQ35 / MQB | A |
| `volkswagen-passat` | volkswagen | Passat B5–B9 | 1996–2025 | PL45 / PQ46 / MQB | A |
| `volkswagen-jetta` | volkswagen | Jetta | 2005–2018 | PQ35 | A |
| `volkswagen-tiguan` | volkswagen | Tiguan | 2007–2025 | PQ35 / MQB | A |
| `volkswagen-t-roc-taigo` | volkswagen | T-Roc / Taigo | 2017–2025 | MQB / MQB-A0 | A |
| `volkswagen-caddy-transporter` | volkswagen | Caddy / Transporter T5–T7 | 2003–2025 | PQ35 / MQB | A |
| `volkswagen-id3-id5` | volkswagen | ID.3 / ID.4 / ID.5 | 2020–2025 | MEB | A |
| `volkswagen-id7` | volkswagen | ID.7 | 2023–2025+ | MEB | B |
| `audi-a3` | audi | A3 8P / 8V / 8Y | 2003–2025 | PQ35 / MQB / MQB evo | A |
| `audi-a4` | audi | A4 B6–B9 | 2000–2025 | PL46 / MLB / MLB evo | A |
| `audi-a6` | audi | A6 C6–C8 | 2004–2025 | C6 / MLB / MLB evo | A |
| `audi-q2` | audi | Q2 | 2016–2025 | MQB | A |
| `audi-q3` | audi | Q3 | 2011–2025 | PQ35 / MQB | A |
| `audi-q5` | audi | Q5 | 2008–2025 | MLB / MLB evo | A |
| `audi-q7` | audi | Q7 | 2006–2025 | PL71 / MLB / MLB evo | A |
| `audi-q4-e-tron` | audi | Q4 e-tron | 2021–2025+ | MEB | B |
| `audi-q8-e-tron` | audi | Q8 e-tron | 2019–2025+ | MLB evo | B |
| `skoda-fabia` | skoda | Fabia | 2000–2025 | PQ24 / PQ25 / MQB-A0 | A |
| `skoda-octavia` | skoda | Octavia | 2000–2025 | PQ35 / MQB | A |
| `skoda-superb` | skoda | Superb | 2001–2025 | PQ46 / MQB | A |
| `skoda-kodiaq` | skoda | Kodiaq | 2016–2025 | MQB | A |
| `skoda-kamiq` | skoda | Kamiq | 2019–2025 | MQB-A0 | A |
| `skoda-enyaq` | skoda | Enyaq | 2021–2025+ | MEB | B |
| `seat-ibiza` | seat | Ibiza | 2002–2025 | PQ25 / MQB-A0 | A |
| `seat-leon` | seat | Leon | 2005–2025 | PQ35 / MQB / MQB evo | A |
| `seat-ateca` | seat | Ateca | 2016–2025 | MQB | A |
| `cupra-formentor` | cupra | Formentor | 2020–2025 | MQB evo | A |
| `cupra-born` | cupra | Born | 2021–2025+ | MEB | B |
| `cupra-tavascan` | cupra | Tavascan | 2024–2025+ | MEB | B |
| `porsche-911` | porsche | 911 | 2005–2025 | 997 / 991 / 992 | A |
| `porsche-cayenne` | porsche | Cayenne | 2003–2025 | PL71 / MLB evo | A |
| `porsche-macan` | porsche | Macan | 2014–2025 | MLB | A |
| `porsche-panamera` | porsche | Panamera | 2009–2025 | MSB | A |
| `porsche-taycan` | porsche | Taycan | 2019–2025+ | J1 | B |
| `porsche-macan-ev` | porsche | Macan EV | 2024–2025+ | PPE | B |

Marka dağılımı: `volkswagen` 9 (8A+1B), `audi` 9 (7A+2B), `skoda` 6 (5A+1B),
`seat` 3 (3A), `cupra` 3 (1A+2B), `porsche` 6 (4A+2B). Toplam **36 = 28 A + 8 B**.

---

## 2. Kaynak tablosu (URL / lisans / boyut / lokal yol / gerçek sayılar)

Tüm indirmeler seçmeli yapıldı; hiçbir repo klonlanmadı, 100 MB üzeri indirme
yok, `data/vag/` toplamı **3.389.360 B (3,23 MiB)**. Lisanslar repo kökündeki
dosyalardan/API'den doğrulandı; `data/vag/` altına ilgili lisans dosyaları
kopyalandı. Lisansı olmayan kaynaklar için proje kararı (2026-12-24: kişisel/
ticari olmayan kullanım, veri lokal ve gitignored) geçerlidir; kapalı kaynak
kod kopyalanmadı. Tekil dosya URL'leri
`https://raw.githubusercontent.com/<owner>/<repo>/<commit>/<path>` biçimindedir
(ör. `jazdw/vag-blocks/dd08cd0701b2b9319b40fb3c5005549bc392eda2/Labels/03G-906-018-DT.lbl`);
`ArtemDit/VAGDroid` için seçmeli tarball
`https://codeload.github.com/ArtemDit/VAGDroid/tar.gz/refs/heads/main`
(536.228 B) indirilip yalnız `app/src/main/assets/` altındaki veri dosyaları
çıkarıldı (kaynak kod veriye dahil edilmedi).

| Kaynak | URL / commit | Lisans | İndirilen boyut (repo boyutu) | `data/vag/` yolu | Gerçek tarama sayıları |
| :--- | :--- | :--- | :--- | :--- | :--- |
| `jazdw/vag-blocks` | https://github.com/jazdw/vag-blocks · `dd08cd0` | GPL-3.0 (`COPYING` dahil) | 67.530 B: 1 `.lbl` 30.982 B + `COPYING` 35.147 B + `README.md` 1.401 B (repo 473 KB) | `data/vag/vag-blocks/` (`Labels/03G-906-018-DT.lbl`, `COPYING`, `README.md`) | `label_files=1`, `labels_parsed=1`, `label_blocks=85`, `other_files=2`. Örnek PN: **03G-906-018-DT** (2.0 TDI-PPD; Audi A3 8P/Seat Altea/Leon 1P/Skoda Octavia II/VW Golf V/Passat 3C/Touran). Dosya CP1252 (0xB0 `°`); tarayıcı ve `lbl::resolve_in_dir` (ana ajan düzeltmesi) lossy UTF-8 ile parse eder. |
| `ArtemDit/VAGDroid` (2. tur) | https://github.com/ArtemDit/VAGDroid · `eaaec55` | **Lisans dosyası yok** (API `license=null`); README "orijinal VAG-COM 311.2 verisi" diyor | 2.209.801 B / 545 dosya: 517 `.lbl` 2.036.836 B + 19 `.xpl` + 8 `assets/` (autoscan.txt, scaling) + `README.md` 4.019 B; seçmeli tarball 536.228 B, yalnız `app/src/main/assets/` altı veri çıkarıldı (repo 696 KB) | `data/vag/vagdroid/` (`labels/`, `assets/`, `README.md`) | `label_files=517`, `labels_parsed=517`, `label_blocks=7.826`, `other_files=28` (19 `.xpl` + 8 asset + README). **24 `.lbl`** mevcut `LblFile::parse` tarafından reddedildi (ör. `116,,Control Status`, `2;1,Engine Speed,...`, `110.2.coolant temp`, `255\t= GPS-antenna...`). Örnekler: **038-906-016-H** 72 blok, **022-906-032-BMX** 105 blok, **8P0-959-802-MIN** 7 blok, **1K0-907-379-MK60-F** 9 blok, **7L6-920-xxx-17** 32 blok. 19 `.xpl` + `autoscan.txt` + `scaling/*` ileride importer için duruyor. |
| `gnits/vag-labels` (2. tur) | https://github.com/gnits/vag-labels · `80f3e97` | **Lisans dosyası yok** (API `license=null`) | 31.836 B: 3 `.lbl` 31.783 B + `README.md` 53 B (repo 12 KB) | `data/vag/gnits-vag-labels/` | `label_files=3`, `labels_parsed=3`, `label_blocks=79`, `other_files=1`. **070-906-016-DE** 79 blok (ilk blok başlığı `Injection Quantity`; `resolve_in_dir` ile çözüldü); `070-906-016-DD` ve `7L0-919-283-F` 0 blok (kısa stub/başlık). |
| `commaai/opendbc` | https://github.com/commaai/opendbc · `dfc2b59` | MIT (`LICENSE`) | 845.806 B: 7 `.dbc` 844.747 B + `LICENSE` 1.059 B (repo 44.043 KB; klonlanmadı) | `data/vag/opendbc/opendbc/dbc/` (vw_mlb, vw_mqb, vw_mqbevo, vw_pq) + `data/vag/opendbc/opendbc/dbc/generator/volkswagen/` (_vw_meb_common, vw_meb, vw_meb_2024) + `LICENSE` | `dbc_files=7`, `dbc_messages=618`, `dbc_signals=7.274` (tüm dosyalar parse; `dbc.rs` `BO_TX_BU_`/`SG_MUL_VAL_` düzeltmesi sonrası): `vw_mqbevo` 136/1.198, `vw_meb` 6/104, `vw_meb_2024` 6/104, `vw_mlb` 145/1.442, `vw_mqb` 113/1.348, `_vw_meb_common` 126/1.747, `vw_pq` 86/1.331. `other_files=1` (LICENSE). |
| `SenseiIssei/Caruspex` | https://github.com/SenseiIssei/Caruspex · `f1643d7` | MIT (`LICENSE`) | 21.966 B: 5 CSV + `LICENSE` 1.068 B (repo 261.100 KB; seçmeli) | `data/vag/caruspex/` | `caruspex_files=6`. Dosyalar: `vag.csv` 9.458 B (MQB/MLB VAG ECU listesi), `porsche.csv` 3.699 B, `opendbc-vw-mqb.csv` 3.046 B, `opendbc-vw-pq.csv` 2.026 B, `audi-e-tron-gt.csv` 2.669 B, `LICENSE` 1.068 B. `data/dtcs/` altında VAG CSV yok (yalnız `uncertain.md`); `shapes/` ve `vehicles/` (yüz KB'lar) diyagnostik veri olmadığı için kopyalanmadı. |
| `baconwaifu/PyVCDS` | https://github.com/baconwaifu/PyVCDS · `45c95dc` | **NOASSERTION** — `LICENSE` içeriği `[insert standard GPLv2+ here]` (belirsiz) | 7.988 B: `LICENSE` 30 B + `README.md` 6.860 B + `blocks.json` 414 B + `bus.txt` 518 B + `vwtp.txt` 166 B (repo 333 KB) | `data/vag/pyvcds/` | `other_files=5`. Gerçek `.lbl`/ODX/DTC verisi yok; README Ross-Tech label'larını ve `.clb` çözmeyi içermediğini açıkça söylüyor. `blocks.json` yalnız 0x01/0x50 menü başlıkları; `bus.txt` 2007 Passat (3C) CAN notları. |
| `ugtuner05-sys/OPEN-Vag` | https://github.com/ugtuner05-sys/OPEN-Vag · `de6b300` | **Lisans yok** | **0 B indirildi** (repo 15.078 KB: README 2.581 B + `OPEN_VAG.exe` 15.663.637 B) | — (indirilmedi) | Ağaçta yalnız Windows `.exe` (kw1281test GUI sarmalayıcı) + README var; veri dosyası yok, kapalı ikili kopyalanmadı, 15 MB yer kaplamadı. `other_files=0`. |
| `speedbyte/code_composer_build` (2. tur) | https://github.com/speedbyte/code_composer_build · `a34f54c` | **Lisans yok** | 7.233 B (1 ODX; repo 53.817 KB) | `data/vag/odx/VI_VW36X_001001.odx` | `other_files=1`. VW36X araç-bilgisi ODX'si (2011-01-18, `DRAFT`, 7.233 B; mantıksal link listesi; **ECU DiagLayer/PDX tanımı değil**). Repodaki diğer ODX'ler (telefon UDS/ISO fixture'ları) ve jar'lar indirilmedi. |
| `kierandrewett/obd` (2. tur) | https://github.com/kierandrewett/obd · `687ad3c` | MIT (`LICENSE`) | 151.005 B: `volkswagen.json` 149.934 B + `LICENSE` 1.071 B (repo 7.204 KB) | `data/vag/dtc/kierandrewett-volkswagen.json`, `LICENSE-kierandrewett-obd` | `other_files=2`. **2.031** P-kod kaydı (Almanca açıklama + 5 haneli VAG kodu ipucu). `oem_vag`/`Auto9Db` tarafından parse edilmiyor (ikinci tur DTC adayı; `data/vag/dtc` toplam 4 dosya). |
| `Libre-Diagnosctic/libre-automotive-diagnostic` (2. tur) | https://github.com/Libre-Diagnosctic/libre-automotive-diagnostic · `9c391ea` | AGPL-3.0 (`LICENSE`) | 46.195 B: `volkswagen.json` 11.672 B + `LICENSE` 34.523 B (repo 777 KB) | `data/vag/dtc/libre-volkswagen.json`, `LICENSE-libre-diagnostic` | `other_files=2`. `{"dtcs":{...}}` altında **191** kayıt. `oem_vag` tarafından parse edilmiyor (ikinci tur DTC adayı). |
| **Automotive-9 `Volkswagen`** (mevcut lokal veri) | GitLab `GhostTypes/dtc-codes` (WP1 kaydı) | Lisans yok (kişisel/ticari olmayan kullanım kararı 2026-12-24) | 857.212 B (mevcut; `data/vag` dışında) | `data/automotive9/Volkswagen.json` | **9.137 kod** (`Auto9Db::load("data/automotive9")`: toplam 31.268 kod / 10 üretici; `Volkswagen=9.137`). `P0301` → `"Cylinder 1 Misfire Detected"`; `00003` → `"Control block; Control unit"`. `vag_dtc_lookup` bu sözlüğü kullanır. |

### 2.1 `scan_vag_dir("data/vag")` çıktısı (gerçek)

| Kaynak dizini | `label_files` | `labels_parsed` | `label_blocks` | `dbc_files` | `dbc_messages` | `dbc_signals` | `caruspex_files` | `other_files` |
| :--- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `caruspex` | 0 | 0 | 0 | 0 | 0 | 0 | 6 | 0 |
| `dtc` | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 4 |
| `gnits-vag-labels` | 3 | 3 | 79 | 0 | 0 | 0 | 0 | 1 |
| `odx` | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 1 |
| `opendbc` | 0 | 0 | 0 | 7 | 618 | 7.274 | 0 | 1 |
| `pyvcds` | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 5 |
| `vag-blocks` | 1 | 1 | 85 | 0 | 0 | 0 | 0 | 2 |
| `vagdroid` | 517 | 493 | 6.906 | 0 | 0 | 0 | 0 | 28 |
| **TOPLAM** | **521** | **521** | **7.990** | **7** | **618** | **7.274** | **6** | **42** |

Not: `dbc_files=7` keşfedilen `.dbc` sayısıdır; ana ajan `dbc.rs` düzeltmesi
(`BO_TX_BU_`/`SG_MUL_VAL_` atlama) sonrası tüm 7 dosya parse edilir → 618 mesaj /
7.274 sinyal.

### 2.2 İkinci tur arama notları (GitHub code search)

`gh api search/code` (10 istek/dk sınırı; toplam ~15 sorgu) ile yapılan aramalar:

| Sorgu | Sonuç | Bulunanlar / not |
| :--- | ---: | :--- |
| `extension:lbl vw` | 271 | `ArtemDit/VAGDroid` (517 `.lbl`), `gnits/vag-labels` (3 `.lbl`); ayrıca ilgisiz LaTeX/ImageBBS dosyaları |
| `extension:lbl audi` | 259 | Ağırlıklı `ArtemDit/VAGDroid` |
| `extension:lbl "REDIRECT"` | 290 | `VAGDroid`, `gnits/vag-labels`, ilgisiz `ImageBBS` |
| `extension:odx volkswagen` | 3 | Yalnız `speedbyte/code_composer_build` `TelephoneUDS_UHV_NAR/*` (VW36X, ISO 15765-3 fixture'ları) |
| `extension:odx "Volkswagen" "UDS"` | 3 | Aynı 3 dosya |
| `extension:pdx volkswagen` | 0 | PDX bulunamadı |
| `extension:pdx audi` | 12 | Alakasız (paideia/pdxui/portland vb.) |
| `volkswagen dtc json in:path` | 5 | `Libre-Diagnosctic/...`, `kierandrewett/obd` (indirildi); `karter`, `Main-Badge-Firmware`, `InnoScripts2` (indirilmedi) |
| `ddt4all volkswagen` | 44 | Yalnız doküman/README bahisleri (openlaunch-tr, Caruspex, awesome-reverse-engineered); VW ddt4all ECU veri reposu yok |
| `ddt4all audi OR skoda OR seat` | 26 | Aynı: veri reposu yok, doküman bahisleri |
| `extension:clb vw` | 1 | Alakasız `dwn/colibri` `wfo.clb` (VAG `.clb` değil) |

Sonuç: açık kaynakta **VW Grubu ddt4all projesi/ECU JSON'u, MQB/MEB/MLB ODX/PDX
DiagLayer paketi, VAG `.clb` veya 2012+ VCDS `.lbl` arşivi bulunamadı**;
bulunanlar yukarıdaki 5 ikinci tur kaynağıdır. (`ddt4all` araması bu projenin
kendi README/PLAN dosyalarını da döndürüyor; başka VW ECU veri reposu yok.)

---

## 3. Entegrasyon: `oem_vag.rs` API

Dosya: `crates/openlaunch-core/src/oem_vag.rs` (yalnız std + crate içi
modüller; harici crate yok).

```rust
pub enum VagTier { A, B }                       // as_str() -> "A" | "B"
pub struct VagModel { pub id, brand, model, years, platform: &'static str, pub tier: VagTier }
pub static VAG_MODELS: &[VagModel];              // 36 kayıt, ilk-görülme sırası: VW, Audi, Skoda, Seat, Cupra, Porsche

pub fn tier_a_models() -> Vec<&'static VagModel>;
pub fn tier_b_models() -> Vec<&'static VagModel>;
pub fn models_by_brand(brand: &str) -> Vec<&'static VagModel>; // case-insensitive, trim
pub fn model_by_id(id: &str) -> Option<&'static VagModel>;     // case-insensitive, trim

pub struct VagSources {
    pub root: String,
    pub label_files: usize,     // keşfedilen *.lbl (uzantı case-insensitive)
    pub labels_parsed: usize,   // LblFile::parse Ok
    pub label_blocks: usize,    // parse olan dosyalardaki blok toplamı
    pub dbc_files: usize,       // keşfedilen *.dbc
    pub dbc_messages: usize,    // parse olan DBC'lerdeki mesaj toplamı
    pub dbc_signals: usize,     // parse olan DBC'lerdeki sinyal toplamı
    pub caruspex_files: usize,  // 'caruspex' dizin bileşeni altındaki lbl/dbc dışı dosyalar
    pub other_files: usize,     // kalan her şey
}
impl VagSources { pub fn to_json(&self) -> Json; } // 9 alan, struct sırasıyla

pub fn scan_vag_dir(dir: &str) -> Result<VagSources>;
pub fn vag_report_json(sources: Option<&VagSources>) -> Json;
pub fn vag_dtc_lookup(auto9: &Auto9Db, code: &str) -> Vec<(String, String)>;
```

Davranış notları:

- `scan_vag_dir`: özyinelemeli `std::fs::read_dir` (sıralı); `*.lbl` dosyaları
  UTF-8 okunur, geçersiz bayt varsa **lossy UTF-8**'e düşülür (gerçek VCDS
  dosyaları CP1252: `°` = 0xB0; blok yapısı ASCII olduğu için blok sayısı
  etkilenmez). Parse hatası veren dosya sayılır ama `labels_parsed`/bloklara
  eklenmez; okuma hatası tüm taramayı bozmaz. Aynı lossy okuma DBC'ler için de
  kullanılır. `*.dbc` dışındaki dosyalarda yolun herhangi bir üst bileşeni
  `caruspex` (case-insensitive) ise `caruspex_files`, değilse `other_files`.
  Kök dizin yoksa/dizin değilse `Err(Error::Io(...))`.
- `vag_report_json(None)` çıktısı deterministik: `models_total` (36),
  `tier_a_total` (28), `tier_b_total` (8), `brands` (ilk görülme sırası:
  `volkswagen` 9/8A/1B, `audi` 9/7A/2B, `skoda` 6/5A/1B, `seat` 3/3A/0B,
  `cupra` 3/1A/2B, `porsche` 6/4A/2B), `models` (36 nesne: `id`, `brand`,
  `model`, `years`, `platform`, `tier`). `Some(&sources)` verilirse
  `"sources": sources.to_json()` eklenir. `json::stringify` çıktısı tekrarlı
  çağrıda aynıdır.
- `vag_dtc_lookup`: `automotive9::brand_manufacturers("vag")` → `["Volkswagen"]`
  üzerinden `lookup_named` yapar; `(üretici, açıklama)` çiftleri döner, bilinmeyen
  kod için boş `Vec`. Başka üreticinin aynı kodu dönmez. `Auto9Db::load` /
  `manufacturer_codes("Volkswagen")` ile ana ajan CLI'da Automotive-9 sayısını
  (9.137) kompoze edebilir.
- CLI bağlama önerisi (ana ajan `main.rs`'de yapar): ör. `vag-models` /
  `vag-report [--vag-dir data/vag]` komutu `vag_report_json(Some(&scan_vag_dir(dir)?))`
  + `auto9.manufacturer_codes("Volkswagen")` alanı; DTC komutlarında `vag` için
  `vag_dtc_lookup` kullanılabilir. Bu iş paketinde `main.rs`/`lib.rs`/paylaşılan
  dosyalar değiştirilmedi.

---

## 4. Eksikler (gap list) ve entegrasyon uyarıları

### 4.1 Kritik içerik eksikleri

1. **ECU tanım dosyaları yok:** VW/Audi/Seat/Cupra/Skoda/Porsche için
   ddt4all uyumlu ECU JSON/XML, ODX/PDX BaseVariant/DiagLayer, coding/adaptation,
   DID/routine/actuator tanımları **0**. `data/ddt4all/` içinde VW Grubu projesi
   yok. İndirilen tek VW ODX (`VI_VW36X_001001.odx`) yalnız 7 KB'lık araç-bilgisi
   taslağıdır; ECU tanımı değildir, `odx.rs` ile VW ECU içeriği doğrulanamadı.
2. **PDX yok:** Açık aramada VW/Audi/Seat/Skoda/Porsche PDX paketi bulunamadı
   (`extension:pdx volkswagen` = 0). MQB/MQB evo/MLB/MEB/PPE/J1 UDS tanımları
   yok; SFD/SGW korumalı 2020+ araçlar için özellikle erişim katmanı yok.
3. **Gerçek `.lbl` kapsamı sınırlı ve eski ağırlıklı:** 521 dosyanın 521'i
   parse (7.990 blok; 24 dosyadaki bozuk/özel satırlar `lbl.rs` toleransıyla
   atlanır); en büyük külliyat `VAGDroid` eski VAG-COM 311.2 (PQ dönemi
   ağırlıklı, Rusça/İngilizce başlıklar). `vag-blocks` yalnız 1 dosya
   (`03G-906-018-DT`). 2012+ MQB/MEB SFD etiketleri, `.clb` (şifreli, açık
   kaynakta yok) ve güncel servis verileri eksik. 24 VAGDroid `.lbl` dosyası
   mevcut parser tarafından reddediliyor (`116,,Control Status`, `81,4`,
   `110.2.coolant temp`, `255\t= GPS-antenna...` gibi gerçek-dünya bozuk/özel
   satırlar). Ana ajan `lbl.rs` düzeltmesiyle `resolve_in_dir` CP1252 dosyaları
   lossy UTF-8 okur (03G-906-018-DT artık çözülür); 24 VAGDroid `.lbl` dosyası
   parser tarafından hâlâ reddedilir (bozuk/özel satırlar).
4. **DBC reader (paylaşılan `dbc.rs`, ana ajan tarafından düzeltildi ✅):**
   `NS_ :` bloğundaki `BO_TX_BU_` / `SG_MUL_VAL_` satırları artık `BO_`/`SG_`
   sayılmaz (`rest` boşlukla başlamıyorsa atlanır); 7/7 opendbc VW DBC parse
   edilir (**618 mesaj / 7.274 sinyal**). DBC okuma salt-okunur; TX/encoder yolu
   yok (tasarım gereği).
5. **Caruspex sınırlı:** 6 dosya (VAG/Porsche ECU listeleri, opendbc türevi MQB/PQ
   sinyal CSV'leri, Audi e-tron GT PID'leri). `data/dtc` altında VAG CSV yok;
   `shapes/`/`vehicles/` indirilmedi. ECU başına DID/routine/DTC eşlemesi yok.
6. **PyVCDS / OPEN-Vag veri sağlamıyor:** PyVCDS'te gerçek label/ODX/DTC yok,
   lisans dosyası placeholder (`[insert standard GPLv2+ here]`, NOASSERTION);
   OPEN-Vag yalnız 15,6 MB'lık imzasız Windows `.exe` (lisans yok, veri yok) —
   indirilmedi. `blocks.json` yalnız menü başlıkları, `bus.txt` 2007 Passat CAN
   notları.
7. **DTC:** Automotive-9 `Volkswagen` 9.137 kod mevcut ve `vag_dtc_lookup` ile
   bağlı; ancak model/ECU bazlı DTC eşlemesi, VAG'a özel Türkçe çeviri kapsamı ve
   `dtc_resolver` için VW Grubu marka tablosu (`audi/seat/skoda/cupra/porsche`
   ayrı dosyaları) yok. İkinci tur DTC JSON'ları (`kierandrewett` 2.031,
   `Libre` 191) indirildi ama `oem_vag`/`Auto9Db` şemasına bağlanmadı (farklı
   formatlar; ileride normalize edilebilir).
8. **Canlı sinyal / guided fonksiyon / güvenlik:** VAG için gerçek DID/ölçüm
   bloğu/aktüatör/rutin/adaptasyon verisi, SA2 seed-key level tablosu ve
   long-coding tanımları yok. `VAGDroid` `.xpl` (19 dosya), `autoscan.txt` ve
   `scaling/*` ileride importer için lokal veride duruyor; `oem_vag` şu an
   bunları saymıyor (`other_files`). `brands.rs` `vag` paketi ve `kwp1281.rs`
   simülatörü yalnız simülasyon; `sa2.rs`/`seedkey.rs` motorları gerçek veriyle
   beslenmedi.
9. **Gerçek araç doğrulaması — `BLOCKED-HARDWARE`:** Adaptör/araç olmadan VW
   Grubu ECU'larında canlı okuma, SFD unlock, seed-key, UDS rutin/aktüatör
   doğrulaması yapılamaz. Mevcut doğrulama parser/simülatör/fixture düzeyindedir.
10. **Kullanıcı deep-search — `BLOCKED-USER-SEARCH`:** §4.1'deki ECU/ODX/PDX/
    `.lbl`/DTC/seed-key eksikleri için §5 prompt'u kullanıcıya sunulur.

### 4.2 Önerilen sıradaki adımlar (küçük, izole)

- ✅ Paylaşılan `dbc.rs`: `NS_` bloğundaki `BO_TX_BU_`/`SG_MUL_VAL_` satırları
  atlanır; `scan_vag_dir` 7/7 DBC parse eder (618 mesaj/7.274 sinyal).
- ✅ Paylaşılan `lbl.rs`: `resolve_in_dir` CP1252 dosyaları lossy UTF-8 okur;
  24 VAGDroid `.lbl` satırı için parser toleransı eklendi (521/521 parse).
- VAGDroid `autoscan.txt` + `.xpl` + `scaling/*.SCL` için ayrı importer; VW
  model/ECU adres kataloğu ve long-coding yardımcıları.
- `kierandrewett/obd` ve `Libre` VW DTC JSON'larını Automotive-9 şemasına
  normalize edip çapraz doğrulama (yalnız `data/vag/dtc`'de lokal).
- Kullanıcıdan gelen ODX/PDX/ddt4all ECU JSON'ları `data/vag/` altına alınıp
  `odx.rs`/`ddt4all_ecu.rs` mevcut importer'larıyla işlenmeli.

---

## 5. Kullanıcı deep-search prompt'u — `BLOCKED-USER-SEARCH`

```text
Amaç: OpenLaunch-TR (kişisel, ticari olmayan diyagnostik platform) için OEM veri
derinliğini artırmak. Aşağıdaki Volkswagen Grubu model/ECU/veri eksiklerini deep
search ile internette ara ve bulduğun kaynakların URL'lerini, dosya türlerini ve
içerik özetlerini (mümkünse indirilebilir ham dosya/bağlantı) döndür.

Marka grubu: Volkswagen Grubu (VW, Audi, Seat, Cupra, Skoda, Porsche; opsiyonel
Bentley, Lamborghini)
Öncelikli modeller: VW Golf VIII/MQB, Passat B8, Tiguan II, Polo AW, T-Roc,
Caddy/Transporter T6.1–T7, ID.3/ID.4/ID.5 (MEB); Audi A3 8V/8Y, A4 B9, A6 C8,
Q2/Q3/Q5/Q7, Q4 e-tron; Skoda Fabia IV, Octavia III/IV, Superb III, Kodiaq,
Kamiq, Enyaq; Seat Ibiza/Leon/Ateca; Cupra Formentor/Born/Tavascan; Porsche
911 (991/992), Cayenne, Macan, Panamera, Taycan.

Elimizde olanlar:
- data/vag/: 521 VCDS .lbl (521 parse / 7.990 blok; ağırlıklı eski PQ dönemi,
  VAGDroid + vag-blocks 03G-906-018-DT + gnits 3 dosya)
- data/vag/opendbc/: 7 VW DBC (vw_mlb, vw_mqb, vw_mqbevo, vw_pq,
  _vw_meb_common, vw_meb, vw_meb_2024; ham 618 mesaj/7.274 sinyal)
- data/vag/caruspex/: 6 dosya (VAG/Porsche ECU listeleri, MQB/PQ sinyal CSV'leri,
  Audi e-tron GT PID'leri)
- data/vag/odx/VI_VW36X_001001.odx (yalnız 7 KB araç-bilgisi taslağı)
- data/vag/dtc/: kierandrewett 2.031 + Libre 191 VW DTC JSON (bağlanmadı)
- data/automotive9/Volkswagen.json: 9.137 VAG DTC
- Kod: lbl.rs, dbc.rs, odx.rs, kwp1281.rs, sa2.rs, seedkey.rs, automotive9.rs,
  dtc_resolver.rs, brands.rs (vag simülasyon paketi)

Aranan eksikler (öncelik sırasıyla):
1. VW/Audi/Seat/Cupra/Skoda/Porsche ddt4all uyumlu ECU XML/JSON projeleri
   (ecuname, requests/SentBytes, data/scaled, autoidents) — MQB, MQB evo, MLB,
   MLB evo, MEB, PPE, J1, PQ35/PQ46.
2. ODX/PDX ECU tanımları (DiagLayer/BaseVariant, DataObjectProp/DID, DTC,
   routine, actuator, coding/adaptation); özellikle 2015+ MQB/MLB ve 2020+ MEB.
3. 2012+ VCDS düz metin .lbl arşivleri (Golf 7/8, Passat B8, Tiguan II, A3 8V,
   Octavia III, Leon 5F, Formentor vb.); .clb şifreli olduğu için düz .lbl tercih.
4. UDS DID/routine/adaptation/coding tabloları, ölçüm bloğu tanımları, ECU
   adres/autoscan listeleri, parça numarası–ECU eşlemeleri.
5. SA2/seed-key level tabloları ve güvenlik erişim akışları (VAG 5./6. nesil).
6. Model/ECU bazlı DTC listeleri + Türkçe karşılıklar; SFD/SGW erişim notları.
7. Gerçek araçlardan alınmış açık CAN/ISO-TP log/trace'leri (simülatör/replay).

Aranacak kaynak türleri: GitHub/GitLab repoları ve arşivleri, ODX/PDX paketleri,
ddt4all çatalları, VCDS label arşivleri, forum/arşiv paylaşımları, servis
dokümanları/parça numaraları, seed-key/routine/actuator tanımları.

Arama ipuçları: "03G-906-018", "8P0-907-279", "MQB ODX", "MEB ODX", "MLB evo
ODX", "ddt4all Volkswagen project", "VCDS label archive", "5Q0 UDS DID",
"Golf 8 SFD UDS", "MEB DiagLayer", "PDX Volkswagen".

Beklenen çıktı formatı: her kaynak için URL + lisans + dosya türü + boyut +
ilgili model/ECU + indirilebilir dosya listesi; bulunamayanlar için
"bulunamadı" notu. 100 MB üzeri arşiv/repo yerine seçmeli dosya bağlantısı ver.
```

Durum işaretleri: ECU/ODX/PDX/lbl/DTC eksikleri **`BLOCKED-USER-SEARCH`**;
gerçek araç doğrulaması **`BLOCKED-HARDWARE`**.

---

## 6. Test kanıtı

Komutlar (worktree `/home/kemal/Desktop/wt-vag`, `cargo` PATH'e eklendi):

```bash
export PATH="$HOME/.cargo/bin:$PATH"
cargo test --offline --locked -p openlaunch-core oem_vag -- --nocapture
cargo test --workspace --offline --locked
```

Hedefli test sonucu (5 test: katalog değişmezleri, fixture taraması, rapor
determinizmi, DTC lookup fixture, gerçek veri smoke):

```text
running 5 tests
test oem_vag::tests::vag_dtc_lookup_uses_volkswagen_dictionary ... ok
test oem_vag::tests::scan_vag_dir_aggregates_lbl_dbc_caruspex_and_other_files ... ok
test oem_vag::tests::catalog_has_unique_tiers_and_all_brands ... ok
test oem_vag::tests::vag_report_json_is_deterministic_and_carries_sources ... ok
oem_vag smoke: root=../../data/vag label_files=521 labels_parsed=521 label_blocks=7990 dbc_files=7 dbc_messages=618 dbc_signals=7274 caruspex_files=6 other_files=42
oem_vag source: caruspex label_files=0 labels_parsed=0 label_blocks=0 dbc_files=0 dbc_messages=0 dbc_signals=0 caruspex_files=6 other_files=0
oem_vag source: dtc label_files=0 labels_parsed=0 label_blocks=0 dbc_files=0 dbc_messages=0 dbc_signals=0 caruspex_files=0 other_files=4
oem_vag source: gnits-vag-labels label_files=3 labels_parsed=3 label_blocks=79 dbc_files=0 dbc_messages=0 dbc_signals=0 caruspex_files=0 other_files=1
oem_vag source: odx label_files=0 labels_parsed=0 label_blocks=0 dbc_files=0 dbc_messages=0 dbc_signals=0 caruspex_files=0 other_files=1
oem_vag source: opendbc label_files=0 labels_parsed=0 label_blocks=0 dbc_files=7 dbc_messages=618 dbc_signals=7274 caruspex_files=0 other_files=1
oem_vag source: pyvcds label_files=0 labels_parsed=0 label_blocks=0 dbc_files=0 dbc_messages=0 dbc_signals=0 caruspex_files=0 other_files=5
oem_vag source: vag-blocks label_files=1 labels_parsed=1 label_blocks=85 dbc_files=0 dbc_messages=0 dbc_signals=0 caruspex_files=0 other_files=2
oem_vag source: vagdroid label_files=517 labels_parsed=493 label_blocks=6906 dbc_files=0 dbc_messages=0 dbc_signals=0 caruspex_files=0 other_files=28
oem_vag sample: pn=03G 906 018 DT file=03G-906-018-DT.lbl blocks=85 chain=1 redirected=false title=Some("Injection Quantity")
oem_vag sample: pn=070 906 016 DE file=070-906-016-DE.lbl blocks=79 chain=1 redirected=false title=Some("Injection Quantity")
oem_vag sample: pn=038 906 016 H error=Protocol("038-906-016-H.LBL: protocol error: lbl line 234: bad field number 'Vacant'")
oem_vag auto9: dir=../../data/automotive9 total=31268 manufacturers=10 Volkswagen=Some(9137)
test oem_vag::tests::real_data_smoke_vag_and_auto9 ... ok
test result: ok. 5 passed; 0 failed; 0 ignored; 0 measured; 273 filtered out; finished in 0.42s
```

Not: smoke testi `data/vag` yoksa erken döner (CI'da veri yok); cwd paket
dizini olduğu için `data/vag` ve `../../data/vag` adaylarını dener. Gerçek veri
olduğunda `Volkswagen=Some(9137)` doğrulanır ve `P0301` lookup
`("Volkswagen", "Cylinder 1 Misfire Detected")` döner. `sample` satırlarındaki
`03G 906 018 DT` CP1252 dosyası, ana ajanın `lbl.rs` lossy UTF-8 düzeltmesinden
sonra `resolve_in_dir` ile çözülür (85 blok); `038 906 016 H` dosyasındaki
gerçek `Vacant` bozuk satırı parser hatası olarak kalır (§4.1/4.2).

Tam workspace testi:

```text
test result: ok. 30 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s   (openlaunch-cli)
test result: ok. 278 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.47s  (openlaunch-core; 273 mevcut + 5 yeni)
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s    (doc-tests)
```

Dokunulan dosyalar:

- `crates/openlaunch-core/src/oem_vag.rs` — placeholder yerine tam modül + 5 test.
- `docs/gaps_vag.md` — bu rapor (yeni).
- `data/vag/**` — lokal, gitignored 576 dosya / 3.389.360 B (indirme ledger'ı §2).
- Paylaşılan dosyalar (`lib.rs`, `oem.rs`, `ddt4all_ecu.rs`, `main.rs`,
  `PLAN.md`, `README*`, `VEHICLE_COVERAGE.md`, `.github/*`) değiştirilmedi.


## 7. Ana ajan entegrasyonu (2026-12-24, main)

- Worktree branch `feat/vag` (`0379309`) -> `main` merge (`446dc55`); çakışan `lib.rs` satırı ana ajanda `oem_renault` + `oem_vag` birlikte çözüldü.
- Ana ajan ortak motor düzeltmeleri + testleri:
  - `dbc.rs`: `NS_` bloğundaki `BO_TX_BU_`/`SG_MUL_VAL_` satırları `BO_`/`SG_` sayılmaz (rest boşlukla başlamalı); yeni test `ignores_bo_tx_bu_and_sg_mul_val_statements`; gerçek tarama 7/7 DBC → **618 mesaj / 7.274 sinyal**.
  - `lbl.rs`: `resolve_in_dir` dosyaları `std::fs::read` + `String::from_utf8_lossy` ile okur; yeni test `resolve_reads_cp1252_labels_lossily`; `03G 906 018 DT` CP1252 dosyası `resolve_in_dir` ile çözülür.
- CLI/MCP entegrasyonu: `oem-vag <vag_dir> [dtc <code> [auto9_dir]]` (`main.rs`), MCP whitelist'e `oem-vag` eklendi. Ana dal release smoke:
  - `oem-vag data/vag` → 0,02 s; `models_total=36` (tier_a 28, tier_b 8; brands vw 9, audi 9, skoda 6, seat 3, cupra 3, porsche 6); `sources`: 521 `.lbl`/521 parse/7.990 blok, 7 DBC/618 mesaj/7.274 sinyal, 6 Caruspex, 42 diğer.
  - `oem-vag data/vag dtc P0301 data/automotive9` → 0,05 s; `count=1`, `Volkswagen: Cylinder 1 Misfire Detected`.
- Testler (ana dal): `cargo test --workspace --offline --locked` → **286 core + 32 CLI** yeşil (worktree 278+30 → birleşme sonrası +5 VAG zaten dahil, +2 parser, +2 CLI); CI fixture smoke satırları `.github/workflows/ci.yml` içinde (`oem-vag` + `oem-renault` + CanZE DTC).
- `data/vag/**` lokal/gitignored kaldı (3.389.360 B / 576 dosya); hiçbir veri git'e eklenmedi.


## Ana ajan derinleştirmesi — VW `.lbl` 24 satır toleransı (2026-12-24)

- `lbl.rs::LblFile::parse`: sayısal blok/alan önekli ama bozuk/eksik satırlar (`116,,Control Status`, `24,Vacant`, `81,4`, `110.2.coolant temp`, `15,0 Alarm source`, `A017,7`, `081,0*End…`, `104,Start Adaptation Value`, `126,2---`, `45,Undocumented`, `255\t= GPS-antenna not connected`, `211.4,,Act. boost?`, `4,` vb.) artık dosyayı reddetmek yerine atlanır; geçerli bloklar/redirect'ler korunur. Geçerli içerik olmadan yalnızca bozuk satır içeren dosya hâlâ `Err`, bozuk `REDIRECT` satırı hâlâ `Err` (mevcut testler korunur).
- Yeni testler: `lbl::tolerates_malformed_block_lines_in_real_world_files` (24 dosyadaki temsili bozuk satırlar + iki geçerli blok), tek-boş dosya ve bozuk REDIRECT retleri. `cargo test oem_vag` → 5 passed; `lbl::` → 6 passed.
- Gerçek smoke (`oem-vag data/vag`): **521 `.lbl` → 521 parse, 7.990 blok** (önce 497/7.070; +24 dosya, +920 blok); VAGDroid 517 dosya (7.826 blok), `jazdw/vag-blocks` 1 dosya (85 blok), `gnits` 3 dosya (79 blok).


---

## 7. Son Deep-Search Bulguları ve Kalıcı Kaynaklar (2026-12-24)

- **Lokal (0 MB indirme, bağlanacak):** `data/vag/dtc/` (4 dosya / 193 KB — `kierandrewett` + `libre` VW DTC JSON'ları ortak lokal DTC okuyucuya bağlanacak).
- **Doğrulanmış yeni kaynaklar (indirilip `data/vag/` altına konuldu — `WP8`):**
  - `data/vag/obdb/` (`https://github.com/OBDb`, **38 VAG modeli** / 8.14 MB — önce `0` idi): `Volkswagen-Golf`, `e-Golf`, `Passat`, `Polo`, `Tiguan`, `T-Roc`, `Touareg`, `Transporter`, `Caddy`, `Jetta`, `ID.4`, `e-Up`, `Audi-A1/A3/A4/A5/A6/Q2/Q3/Q4-e-tron/Q5/Q7/Q8/e-tron/e-tron-GT`, `Skoda-Octavia/Enyaq`, `SEAT-Leon/Ibiza/Ateca/Tarraco/Arona`, `Cupra-Born/Formentor`, `Porsche-Taycan/Cayenne/Macan/911`.
  - `data/vag/ross-tech/` (`https://wiki.ross-tech.com/wiki/api.php`, 1.40 MB): **1.096 VAG arıza kodu** (`fault_codes_full.json`) + **785 VAG kodlama/temel ayar/prosedür sayfası** (`procedures_and_coding.json`).
  - `data/vag/community_coding/` (200 KB): `carscanner_coding_guides.json` (`MQB`, `MLB-Evo`, `PQ26`, `Tiguan`, `Touareg`), `carscanner_posts.json`, `mrfix_vag_posts.json` (50 VAG/MIB2 yazısı).
  - `data/vag/vw-flash/` (`https://github.com/bri3d/VW_Flash`, 3.3 MB): `data/box_codes.csv` (42 KB, Simos10/12/18 parça kodu eşleme), `data/dtcs.csv` (60 KB, VAG kod + sembol), `logs/csv/parameters_22.csv`, `extractodx.py`.
  - `data/vag/mcd-diag-rs/` (`https://github.com/bri3d/mcd-diag-rs`, 24 KB, BSD-3-Clause): `crates/mcd-flash/tests/fixtures/{legacy,modern}.odx`.
  - `data/vag/vag-looker/` (`https://github.com/klosik007/VAG-Looker`, 304 KB): `.lbl`/`.clb` ayrıştırma JS referansı.
  - Ayrıca `data/ev/ovms-vehicles/vehicle/OVMS.V3/components/{vehicle_vwegolf,vehicle_vweup}/` ve `data/global/opendbc-car/opendbc/car/volkswagen/` indirildi.
  - Ek referans depolar: `https://github.com/NinjaStyle82/dtcsweep` (0.18 MB, MIT — MQB-Evo Mk8.5), `https://github.com/kartoffelpflanze/ODIS-project-explorer` (0.88 MB).
- **Kalıcı referans siteleri (`WP9`, ileride yeni modeller için):** `https://wiki.ross-tech.com`, `https://forums.ross-tech.com` (Controller Channel Maps `amap.csv`/`bmap.csv`), `https://obdeleven.com`, `https://www.carscanner.info/coding/`, `https://mr-fix.info`, `https://stemei.de`, `https://vag-coding.net`, `https://www.golfmk7.com`, `https://www.briskoda.net` (MQB Güvenlik Erişim: `09`=`31347`, `17`/`5F`/`A5`=`20103`, `44`=`19249`, `01`=`27971`/`79153`, `03`/`02`=`11966`, kilit durumu `IDE00323`).
- **Kesin sınır (`BLOCKED-HARDWARE`):** 2015–2026 fabrika ODX/PDX arşivleri, şifreli `.clb` dosyaları ve 2020+ MQB-Evo/MEB SFD kilitli yazma rutinleri açık kaynakta ücretsiz yayınlanmamaktadır; internet araması kapatılmıştır, gerçek araçta `vLinker FS` / `CANable` Y-splitter ile yakalanacaktır.
