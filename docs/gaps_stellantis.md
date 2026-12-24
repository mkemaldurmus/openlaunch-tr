# WP4 — Fiat / Stellantis Grubu (Fiat, Alfa Romeo, Lancia, Jeep, Chrysler, Dodge, RAM, Maserati, Peugeot, Citroën, DS, Opel, Vauxhall) Derin Arama + Entegrasyon + Gap Raporu

Tarih: 2026-12-24 · Branch/worktree: `feat/stellantis` (`/home/kemal/Desktop/wt-stellantis`) ·
Kod: `crates/openlaunch-core/src/oem_stellantis.rs` (placeholder yerine tam modül) ·
Lokal veri: `data/stellantis/` (gitignored, toplam **555 dosya / 15.103.645 bayt ≈ 14,40 MiB**;
40 MB bütçesinin altında). Hiçbir paylaşılan dosya değiştirilmedi; `git add/commit/push/merge`
çalıştırılmadı.

---

## 1. Hedef vs mevcut

### 1.1 Başlangıç durumu (ölçülü)

| Alan | Durum |
| :--- | :--- |
| Fiat / Stellantis Grubu ddt4all projesi | **0** (`data/ddt4all/projects.json` 185 proje; `fiat/peugeot/citroen/alfa/jeep/opel/vauxhall/stellantis/lancia/maserati/chrysler/dodge` = 0 eşleşme). 5.674 `ecu-json` dosyasında bu marka adları yalnız 235 Renault/Dacia/Nissan/Mercedes/Lada dosyasında geçiyor; hepsi enum/atıf (ör. `Car maker` listesinde `Opel/Vauxhall/Fiat`, tedarikçi listesinde `Chrysler`) — **Stellantis ECU tanımı yok**. |
| Stellantis ECU JSON / ddt4all `ecu-json` | **0** |
| Stellantis ODX / PDX | **0** (repo içinde de yok; §2.2) |
| Automotive-9 Stellantis sözlükleri | `Fiat` **246**, `AlfaRomeo` **29**, `Chrysler` **665**, `GM` (**Opel/Vauxhall** eşlemesi) **5.323 yüklü kod** (5.325 ham anahtar; 2 elenmiş). `Peugeot/Citroen/DS/Lancia/Maserati` için sözlük **yok**. |
| PSA seed-key | `seedkey.rs` + `psa_keys.inc`: PSA/Stellantis dönüşümü ve **139 ECU application key** tablosu (mevcut; `ludwig-v/psa-seedkey-algorithm` GPL-3.0 kaynaklı). |
| Opendbc Stellantis DBC | Lokal veri yoktu (PLAN §10.3: 0). |
| Caruspex / OBDb Stellantis | Lokal veri yoktu (`data/obdb/` yalnız `nissan-leaf.json`). |
| Rehberli fonksiyon / aktüatör | 21 guided + 10 actuation + battery test + macro runner (mevcut simülatör rayları; Stellantis'e özel çıkarılmış istek kataloğu yok). |
| Generic DTC | OBDex **9.533** DTC (mevcut, `obdex.rs` + `data/obdex/`). |
| Statik marka paketleri | `brands.rs`: `fiat` ve `opel` 8–9 ECU'luk simülasyon profili (gerçek DID/rutin verisi değil). |
| DTC resolver | `dtc_resolver.rs`: `fiat` → `stellantis, psa, peugeot, citroen`; `opel` → `gm, chevrolet, oldsmobile, saturn` (mevcut). |

### 1.2 Bu iş paketiyle gelenler

- `oem_stellantis.rs` içinde **50 model ailesi** (hedef ≥20 Tier A; toplam ≥28): **30 Tier A + 20 Tier B**, **13 marka** (`fiat, alfa-romeo, lancia, jeep, chrysler, dodge, ram, maserati, peugeot, citroen, ds, opel, vauxhall`). Girdiler yalnız açıklayıcı metadata (id, marka, model, yıllar, platform, tier); hiçbir CAN ID/DID/DTC/rutin uydurulmadı.
- `scan_stellantis_dir`: `data/stellantis/` altında **9 `.dbc` (tamamı parse → 273 mesaj / 1.200 sinyal)**, **12 Caruspex dosyası**, **111 OBDb repo (16.774 komut / 28.581 sinyal)**, **37 DTC JSON**, **54 psa-ecu JSON (53 PyPSADiag ECU parse → 1.073 zone / 3.687 alan / 81 geçerli 4-hex anahtar; `DTCFailureType.json` destek tablosu parse dışı)**, **332 diğer dosya** (toplam 555 dosya).
- Kaynaklar: `commaai/opendbc` (9 DBC + LICENSE), `SenseiIssei/Caruspex` (10 CSV + ATTRIBUTION + LICENSE), OBDb org (**954 repo tarandı → 111 Stellantis repo**; 432 dosya: `default.json` + `generations.yaml` + `README.md` + `LICENSE`), `kierandrewett/obd` (8 DTC JSON + LICENSE) ve ikinci turda `Barracuda09/PyPSADiag` (29 DTC JSON + 53 PSA ECU JSON + lisans/README), `yorch/pacifica-obd` (2021 Chrysler Pacifica UDS veri seti), `EsaHub/EscoEvObdScanner` (Stellantis e-CMP EV veri seti); `parse_psa_ecu_json`/`psa_ecu_summaries` PyPSADiag ECU JSON'larını meta veri olarak parse eder.
- `stellantis_report_json`: katalog + marka/tier sayıları + opsiyonel kaynak sayıları (deterministik JSON).
- `stellantis_dtc_lookup`: Stellantis marka grubunun tamamı için `automotive9::brand_manufacturers` üzerinden `Fiat/AlfaRomeo/Chrysler/GM` sözlüklerinden tekil `(üretici, açıklama)` çiftleri.
- İkinci tur kaynakları: PyPSADiag PSA ECU JSON'ları `parse_psa_ecu_json`/`psa_ecu_summaries` ile bağlandı (53/53; 1.073 zone / 3.687 alan / 81 anahtar; meta veri özeti — CAN isteği/guided sim değil); Pacifica/Esco JSON'ları hâlâ yalnız sayılır/raporlanır (§2.2 ve §4).

### 1.3 Mevcut repo yetenekleri (Stellantis ile ilişkili)

| Yetenek | Dosya | Durum / sınır |
| :--- | :--- | :--- |
| PSA seed-key dönüşümü + 139 entry tablo | `seedkey.rs`, `psa_keys.inc` | Mevcut; PSA/Stellantis ECU application key tablosu (2 bayt big-endian, multi-key satırlar). PyPSADiag JSON'larındaki `keys` alanları `parse_psa_ecu_json` ile çıkarılır (81 geçerli 4-hex anahtar; `****` atlanır) ama `psa_keys.inc` tablosuna/seed-key çözümüne bağlanmadı. |
| OBDex generic DTC | `obdex.rs` + `data/obdex/` | **9.533** DTC başlık/neden/belirti (EN/TR builtin 1.313 dahil). |
| Automotive-9 sözlükleri | `automotive9.rs` + `data/automotive9/` | 10 üretici / 31.268 normalize kod. Stellantis: `Fiat` 246, `AlfaRomeo` 29, `Chrysler` 665, `GM` 5.323; `Peugeot/Citroen/DS` dosyası yok. `brand_manufacturers`: `fiat` → `Fiat/AlfaRomeo/Chrysler`; `alfa-romeo` → `AlfaRomeo`; `chrysler/jeep/dodge/ram/stellantis` → `Chrysler`; `opel/vauxhall/gm` → `GM`. |
| OBDb signalset parser | `obdb.rs` | `ObdbFile::parse` (komut/sinyal, Mode-$22 DID, EV SOH/batarya sinyalleri). `scan_stellantis_dir` bu parser'ı kullanır. |
| Salt-okunur DBC reader + sinyal decode | `dbc.rs` | `DbcDatabase::parse`; `NS_` içindeki `BO_TX_BU_`/`SG_MUL_VAL_` satırları atlanır; 9/9 Stellantis DBC parse edildi. |
| DTC resolver kurumsal zincir | `dtc_resolver.rs` | `fiat` → `stellantis, psa, peugeot, citroen`; `opel` → `gm, chevrolet, oldsmobile, saturn`. |
| Statik marka paketi | `brands.rs` | `fiat`, `opel` 8–9 ECU simülasyon profili (gerçek tanım değil). |
| Guided / aktüatör / simülatör | `functions.rs`, `actuation.rs`, `sim.rs`, `ddt4all_ecu.rs` | 21 guided + 10 actuation + battery test; `ImportedTransport` yalnız ddt4all `ecu-json` projeleriyle çalışır (Stellantis projesi 0 olduğundan Stellantis guided sim yok). |
| ODX/PDX parser | `odx.rs` | Mevcut; Stellantis ODX/PDX dosyası indirilemedi (0). |

### 1.4 `STELLANTIS_MODELS` katalogu (50 model ailesi = 30 Tier A + 20 Tier B)

| id | Marka | Model | Yıllar | Platform | Tier |
| :--- | :--- | :--- | :--- | :--- | :---: |
| `fiat-egea-tipo` | fiat | Egea / Tipo | 2015–2025 | SCCS / Firefly | A |
| `fiat-linea` | fiat | Linea | 2007–2018 | SCCS | A |
| `fiat-punto` | fiat | Punto (Grande Punto / Evo) | 2005–2018 | SCCS (Fiat Small) | A |
| `fiat-doblo` | fiat | Doblò | 2000–2025 | Fiat Small / Small Wide | A |
| `fiat-fiorino` | fiat | Fiorino | 2007–2025 | Fiat Small | A |
| `fiat-500-panda` | fiat | 500 / Panda | 2007–2025 | Fiat Mini (SUSW) | A |
| `fiat-600e` | fiat | 600e | 2023–2025+ | CMP | B |
| `alfa-romeo-giulietta` | alfa-romeo | Giulietta | 2010–2020 | FCA Compact | A |
| `alfa-romeo-giulia` | alfa-romeo | Giulia | 2016–2025 | GIULIA | A |
| `alfa-romeo-stelvio` | alfa-romeo | Stelvio | 2017–2025 | GIULIA | A |
| `alfa-romeo-tonale` | alfa-romeo | Tonale | 2022–2025 | Small Wide 4x4 | A |
| `alfa-romeo-junior` | alfa-romeo | Junior | 2024–2025+ | CMP | B |
| `lancia-ypsilon` | lancia | Ypsilon | 2011–2025+ | Fiat Mini / CMP | B |
| `jeep-renegade` | jeep | Renegade | 2014–2025 | Small Wide 4x4 | A |
| `jeep-compass` | jeep | Compass | 2007–2025 | Small Wide 4x4 | A |
| `jeep-avenger` | jeep | Avenger | 2022–2025+ | CMP | B |
| `jeep-grand-cherokee` | jeep | Grand Cherokee | 2010–2025+ | FCA US Wide | B |
| `chrysler-pacifica` | chrysler | Pacifica | 2016–2025 | FCA US Wide | B |
| `dodge-charger` | dodge | Charger | 2011–2023 | FCA US Wide | B |
| `dodge-hornet` | dodge | Hornet | 2023–2025+ | Small Wide 4x4 | B |
| `ram-1500` | ram | 1500 | 2018–2025+ | FCA US Wide | B |
| `maserati-ghibli` | maserati | Ghibli | 2013–2025 | Maserati M156/M157 | B |
| `maserati-grecale` | maserati | Grecale | 2022–2025+ | Giorgio | B |
| `peugeot-206` | peugeot | 206 | 1998–2012 | PF1 | A |
| `peugeot-207` | peugeot | 207 | 2006–2014 | PF1 | A |
| `peugeot-208` | peugeot | 208 | 2012–2025 | PF1 / CMP | A |
| `peugeot-301` | peugeot | 301 | 2012–2025 | PF1 / CMP | A |
| `peugeot-308` | peugeot | 308 | 2007–2025 | PF2 / EMP2 | A |
| `peugeot-2008` | peugeot | 2008 | 2013–2025 | PF1 / CMP | A |
| `peugeot-3008` | peugeot | 3008 | 2009–2025 | PF2 / EMP2 | A |
| `peugeot-5008` | peugeot | 5008 | 2009–2025 | PF2 / EMP2 | A |
| `peugeot-partner-rifter` | peugeot | Partner / Rifter | 2008–2025 | PF2 / EMP2 | A |
| `peugeot-e-208` | peugeot | e-208 | 2019–2025+ | CMP | B |
| `peugeot-e-2008` | peugeot | e-2008 | 2019–2025+ | CMP | B |
| `citroen-c3` | citroen | C3 | 2002–2025 | PF1 / CMP | A |
| `citroen-c4` | citroen | C4 | 2004–2025 | PF2 / EMP2 | A |
| `citroen-c5` | citroen | C5 / C5 X | 2001–2025 | PF2 / PF3 / EMP2 | A |
| `citroen-c-elysee` | citroen | C-Elysée | 2012–2025 | PF1 / CMP | A |
| `citroen-berlingo` | citroen | Berlingo | 2002–2025 | PF2 / EMP2 | A |
| `citroen-e-c3` | citroen | ë-C3 | 2023–2025+ | CMP | B |
| `citroen-e-c4` | citroen | ë-C4 | 2021–2025+ | CMP | B |
| `ds-3` | ds | DS 3 | 2019–2025+ | CMP | B |
| `ds-7` | ds | DS 7 | 2017–2025+ | EMP2 | B |
| `opel-corsa` | opel | Corsa (D / E / F) | 2006–2025 | Gamma / CMP | A |
| `opel-astra` | opel | Astra (H / J / K / L) | 2004–2025 | Delta / EMP2 | A |
| `opel-insignia` | opel | Insignia (A / B) | 2008–2022 | Epsilon II / EMP2 | A |
| `opel-mokka` | opel | Mokka (A / B) | 2012–2025 | Gamma / CMP | A |
| `opel-corsa-e` | opel | Corsa-e | 2019–2025+ | CMP | B |
| `opel-mokka-e` | opel | Mokka-e | 2020–2025+ | CMP | B |
| `vauxhall-astra` | vauxhall | Astra | 2004–2025 | Delta / EMP2 | B |

Marka dağılımı (ilk görülme sırası): `fiat` 7 (6A+1B), `alfa-romeo` 5 (4A+1B),
`lancia` 1 (0A+1B), `jeep` 4 (2A+2B), `chrysler` 1 (0A+1B), `dodge` 2 (0A+2B),
`ram` 1 (0A+1B), `maserati` 2 (0A+2B), `peugeot` 11 (9A+2B), `citroen` 7 (5A+2B),
`ds` 2 (0A+2B), `opel` 6 (4A+2B), `vauxhall` 1 (0A+1B).
Toplam **50 = 30 Tier A + 20 Tier B**. PLAN §10.3 hedef modellerinin tamamı
(Egea/Tipo, Linea, Punto, Doblò, Fiorino, 500/Panda; Giulietta/Giulia/Tonale/Stelvio;
206/207/208/301/308/2008/3008/5008/Partner/Rifter; C3/C4/C5/C-Elysée/Berlingo;
Renegade/Compass; Corsa/Astra/Insignia/Mokka) Tier A'da; Tier B yeni EV/niş
(600e, Junior, Ypsilon, Avenger, e-208/e-2008, ë-C3/ë-C4, DS 3/7, Corsa-e/Mokka-e,
Grecale/Ghibli, Pacifica, Charger/Hornet, RAM 1500, Grand Cherokee, Vauxhall Astra).

---

## 2. Kaynak tablosu (URL / lisans / boyut / lokal yol / gerçek sayılar)

Tüm indirmeler seçmeli yapıldı; hiçbir repo klonlanmadı, 100 MB üzeri indirme yok,
`data/stellantis/` toplamı **555 dosya / 15.103.645 B (14,40 MiB)**. Dosya URL'leri
`https://raw.githubusercontent.com/<owner>/<repo>/<commit>/<path>` biçimindedir ve
commit'e sabitlenmiştir. Lisanslar repo kökündeki `LICENSE`/`LICENSE.txt` ve API
`license.spdx_id` alanından doğrulandı; lisans dosyaları indirilen veriyle birlikte
`data/stellantis/` altına kopyalandı. Lisansı olmayan kaynaklar için proje kararı
(2026-12-24: kişisel/ticari olmayan kullanım, veri lokal ve gitignored) geçerlidir;
kapalı kaynak kod/ikili (MultiECUScan/FiatECUScan/DiagBox/AlfaOBD vb.) kullanılmadı.
Her dosyanın URL/commit/lisans/boyut kaydı §2.3'tedir.

| Kaynak | URL / commit | Lisans | İndirilen boyut / dosya (repo boyutu) | `data/stellantis/` yolu | Gerçek tarama sayıları |
| :--- | :--- | :--- | :--- | :--- | :--- |
| `commaai/opendbc` | https://github.com/commaai/opendbc · `dfc2b59919384371df3ae7fcd931f86515ea9c77` (master) | MIT (`LICENSE`) | **104.417 B / 10 dosya**: 9 `.dbc` 103.358 B + `LICENSE` 1.059 B (repo 44.043 KB; klonlanmadı) | `data/stellantis/opendbc/opendbc/dbc/` (5 DBC: `chrysler_cusw`, `chrysler_pacifica_2017_hybrid_private_fusion`, `fca_giorgio`, `psa_aee2010_r3`, `opel_omega_2001` + `generator/chrysler/` 4 DBC), `opendbc/LICENSE` | `dbc_files=9`, `dbc_messages=273`, `dbc_signals=1.200` (9/9 parse), `other_files=1`. |
| `SenseiIssei/Caruspex` | https://github.com/SenseiIssei/Caruspex · `f1643d7dd8c2cf26452d377c872a14adf5bdba1d` (main) | MIT (`LICENSE`) | **38.003 B / 12 dosya**: 5 `ecus/*.csv` + 5 `pids/*.csv` + `pids/ATTRIBUTION.md` 6.983 B + `LICENSE` 1.068 B (repo 261.981 KB; seçmeli) | `data/stellantis/caruspex/ecus/` (`fiat, chrysler, psa, opel, maserati`), `caruspex/pids/` (`alfa-giulia-stelvio-diesel/petrol, fiat-e-doblo, ram-promaster-2022, stellantis-ecmp` + `ATTRIBUTION.md`), `caruspex/LICENSE` | `caruspex_files=12`. `data/dtc/` altında yalnız `uncertain.md` var; indirilmedi. |
| `OBDb/*` (111 repo) | https://github.com/OBDb · org API 10 sayfa = **954 repo**; eşleşen 111 repo; commit'ler §2.3.7'de | CC-BY-SA-4.0 (`LICENSE` her repoda 20.145 B) | **10.011.488 B / 432 dosya**: 111 `default.json` + 99 `generations.yaml` + 111 `README.md` + 111 `LICENSE` (repo toplam ~16,5 MB; hiçbiri >2 MB dosya/atlanan repo yok). Marka-seviyesi 12 repo 4.540.150 B (11 büyük toplu + boş `Abarth`), 99 model repo 5.471.338 B | `data/stellantis/obdb/<Repo>/signalsets/v3/default.json`, `generations.yaml` (varsa), `README.md`, `LICENSE` | `obdb_repos=111`, `obdb_commands=16.774`, `obdb_signals=28.581`, `other_files=321`. 43 repo boş signalset (381 B `commands: []`); 68 repo komut içeriyor. |
| `kierandrewett/obd` | https://github.com/kierandrewett/obd · `687ad3ce83259e92373c12cc2b4c72ac44ea2fa1` (main) | MIT (`LICENSE`) | **128.753 B / 9 dosya**: 8 DTC JSON 127.682 B + `LICENSE` 1.071 B (repo 7.204 KB) | `data/stellantis/dtc/kierandrewett/` (`alfa-romeo, chrysler, citroen, dodge, fiat, jeep, opel, peugeot`.json) + `dtc/LICENSE-kierandrewett-obd` | `dtc_files=8` (+1 `other_files`). Toplam **2.392** kayıt: fiat 100, alfa-romeo 23 (İtalyanca); chrysler 315, dodge 551, jeep 310, peugeot 509, citroen 509, opel 75. |
| `Barracuda09/PyPSADiag` (2. tur) | https://github.com/Barracuda09/PyPSADiag · `99940eb` (SHA §2.3.4) | GPL-2.0 (`LICENSE.txt`) | **3.679.954 B / 85 dosya**: 29 DTC JSON 846.308 B + 53 ECU JSON 2.804.154 B + `LICENSE.txt` 18.027 B + `README.md` 6.348 B + `data/DTCFailureType.json` 5.117 B (repo 10.021 KB; i18n/ikon/kod indirilmedi) | `data/stellantis/dtc/pypsadiag/` (29 DTC) + `data/stellantis/psa-ecu/pypsadiag/` (`json/**/*.json` 53 ECU + `data/DTCFailureType.json` + `LICENSE.txt` + `README.md`) | `dtc_files=29` (+56 `other_files`). 29 DTC dosyası = **10.052** kod (İngilizce, `{"B1000":{"name":…}}`, Diagbox FDB kaynaklı); 53 ECU JSON geçerli = **1.073 zone** tanımı, tx/rx id, hepsinde `keys` alanı (aday; parser'a bağlı değil). |
| `yorch/pacifica-obd` (2. tur) | https://github.com/yorch/pacifica-obd · `defb430` (SHA §2.3.5) | MIT (`LICENSE`) | **596.293 B / 4 dosya**: `pacifica.json` 544.272 B + `docs/fca-modules.md` 43.720 B + `LICENSE` 1.070 B + `README.md` 7.231 B (repo 2.285 KB) | `data/stellantis/fca-ecu/pacifica-obd/` (`pacifica.json`, `fca-modules.md`, `LICENSE`, `README.md`) | `other_files=4`. 2021 Chrysler Pacifica (RU) veri seti: **48 modül**, **35 DID grubu** (rutin/DID tanımları), 1 adaptation, **4.000 `dtc_text`**, 3 `seed_key` notu (aday; parser'a bağlı değil). |
| `EsaHub/EscoEvObdScanner` (2. tur) | https://github.com/EsaHub/EscoEvObdScanner · `722f12c` (SHA §2.3.6) | Araç dosyaları CC-BY-4.0 (`cars/LICENSE.md`), kod MIT (`LICENSE`) | **544.737 B / 3 dosya**: `EscoEvObdScanner/cars/stellantis-ecmp.json` 542.742 B + `LICENSE-cars-CC-BY-4.0.md` 742 B + `LICENSE-code-MIT` 1.253 B (repo 3.500 KB) | `data/stellantis/ev-ecu/esco-ev-obd/` (`stellantis-ecmp.json`, `LICENSE-cars-CC-BY-4.0.md`, `LICENSE-code-MIT`) | `other_files=3`. Stellantis e-CMP (e-208/e-2008/Corsa-e/Mokka-e/ë-C4/DS 3 E-Tense) EV veri seti: **11 ECU**, live/SOH/voltage gauges, 6 blok, 6 broadcast frame, 14 kaynak notu (aday; `battery.rs`/`obdb.rs` importer'ına bağlanmadı). |
| **Automotive-9** (mevcut lokal) | GitLab `GhostTypes/dtc-codes` (WP1 kaydı) | Lisans yok (kişisel/ticari olmayan kullanım kararı 2026-12-24) | Mevcut; `data/stellantis` dışında | `data/automotive9/` (`Fiat.json` 14.377 B, `AlfaRomeo.json` 1.719 B, `Chrysler.json` 53.731 B, `GM.json` 404.451 B) | `Auto9Db::load`: toplam 31.268 kod / 31.272 ham / 10 üretici. `Fiat=246`, `AlfaRomeo=29`, `Chrysler=665`, `GM=5.323` (5.325 ham anahtar; 2 elenmiş). `stellantis_dtc_lookup("P1172")` → 4 kayıt (`Fiat, AlfaRomeo, Chrysler, GM`); `P1000` → yalnız `Chrysler`. |

Atlanan / indirilmeyen incelenmiş kaynaklar (2. tur): `plagu-fin/stellantis-config-messer`
(GPL-3.0, 568 KB: `zones.json` 960 KB, `dtc.json` 236 KB — açıklamalar Fince; README'ye göre
PyPSADiag alan haritalarından türetilmiş; indirilmedi), `abrahdev/karter` (AGPL-3.0;
`templates/data/{chrysler,dodge,jeep}/dtc.json` 87 KB toplam, kaynağı `Wal33D/dtc-database`
MIT; `fiat/peugeot/citroen` dtc.json 138–145 B boş/trivial; kierandrewett + PyPSADiag
kapsadığı için indirilmedi), `HaulLogic/obd2-core` (NOASSERTION, 870 KB: yalnız
`ram_cummins_67.yaml` + Chevy spec'leri; Stellantis için yeterli veri yok, indirilmedi),
`Libre-Diagnosctic/libre-automotive-diagnostic` (AGPL-3.0, 777 KB: VAG DTC JSON'ları var;
Fiat/PSA yok), `ludwig-v/arduino-psa-diag` (GPL-3.0, 792 KB: kod; veri değil),
`elkoled/openpilot-psa` (85 KB yalnız README), `FLOKHOME/vivaro-edc16c36-gd101`
(Opel Vivaro EDC16C36 reverse-engineering dokümanı; indirilmedi),
`Eliaxs1900/corsa-ecu-analysis` (lisanssız 1.2 MB, Opel Corsa C Y17DTL KWP2000/K-line
analiz notları; indirilmedi).

### 2.1 `scan_stellantis_dir("data/stellantis")` çıktısı (gerçek)

| Kaynak dizini | `dbc_files` | `dbc_messages` | `dbc_signals` | `caruspex_files` | `obdb_repos` | `obdb_commands` | `obdb_signals` | `dtc_files` | `psa_ecu_files` | `psa_ecu_parsed` | `psa_ecu_keys` | `psa_ecu_zones` | `psa_ecu_fields` | `other_files` |
| :--- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `caruspex` | 0 | 0 | 0 | 12 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 |
| `dtc` | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 37 | 0 | 0 | 0 | 0 | 0 | 1 |
| `ev-ecu` | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 3 |
| `fca-ecu` | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 4 |
| `obdb` | 0 | 0 | 0 | 0 | 111 | 16.774 | 28.581 | 0 | 0 | 0 | 0 | 0 | 0 | 321 |
| `opendbc` | 9 | 273 | 1.200 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 1 |
| `psa-ecu` | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 54 | 53 | 81 | 1.073 | 3.687 | 2 |
| **TOPLAM** | **9** | **273** | **1.200** | **12** | **111** | **16.774** | **28.581** | **37** | **54** | **53** | **81** | **1.073** | **3.687** | **332** |

Toplam dosya: 9 + 12 + 111 + 37 + 54 + 332 = **555**.

#### 2.1.1 DBC başına parse sonucu (9/9 başarılı)

| DBC (`data/stellantis/opendbc/` altında) | Mesaj | Sinyal | Bayt |
| :--- | ---: | ---: | ---: |
| `opendbc/dbc/chrysler_cusw.dbc` | 26 | 97 | 7.178 |
| `opendbc/dbc/chrysler_pacifica_2017_hybrid_private_fusion.dbc` | 31 | 122 | 7.263 |
| `opendbc/dbc/fca_giorgio.dbc` | 37 | 155 | 9.471 |
| `opendbc/dbc/opel_omega_2001.dbc` | 11 | 38 | 3.053 |
| `opendbc/dbc/psa_aee2010_r3.dbc` | 108 | 536 | 56.778 |
| `opendbc/dbc/generator/chrysler/_stellantis_common.dbc` | 21 | 135 | 8.626 |
| `opendbc/dbc/generator/chrysler/chrysler_pacifica_2017_hybrid.dbc` | 29 | 75 | 7.978 |
| `opendbc/dbc/generator/chrysler/chrysler_ram_dt.dbc` | 8 | 31 | 2.382 |
| `opendbc/dbc/generator/chrysler/chrysler_ram_hd.dbc` | 2 | 11 | 629 |
| **TOPLAM** | **273** | **1.200** | **103.358** |

Not: DBC'ler comma.ai araç/safety CAN tanımlarıdır (FCA CUSW, Pacifica Hybrid, Giorgio,
RAM DT/HD, PSA AEE2010, Opel Omega 2001); tanı (UDS) ECU tanımı değildir ve Türkiye
öncelikli Egea/Tipo, 208, Corsa vb. için DBC kapsamı sınırlıdır.

### 2.2 İkinci tur arama notları (GitHub code/repo search + API)

`gh api search/code` (birkaç sorguda rate limit), `search/repositories` ve repo ağacı
incelemeleri:

| Sorgu | Sonuç | Bulunanlar / not |
| :--- | ---: | :--- |
| `stellantis diagnostic` (repo) | 10 | `Barracuda09/PyPSADiag` (indirildi), `EsaHub/EscoEvObdScanner` (indirildi), `ludwig-v/arduino-psa-diag` (kod, indirilmedi), `halloworld007/PyPSADiag-VCI` (NOASSERTION 4 MB, indirilmedi), `SrAndrew5/OmniDiag` (NOASSERTION 1.6 MB, incelenmedi), `elrioesrio/AllMakes-Free`/`AllGenFree` (Dodge/RAM/Chrysler/Jeep ELM327 okuyucu; veri değil) |
| `stellantis obd` (repo) | 20 | `Barracuda09/PyPSADiag`, `plagu-fin/stellantis-config-messer`, `EsaHub/EscoEvObdScanner`, `yorch/pacifica-obd` (indirildi), `elkoled/openpilot-psa` (README), `wecanmoove/auto-diag-multimarques`, `bumin2012/obd-garaj` vb. |
| `ddt4all fiat` (code) | 38 | Yalnız doküman/README bahisleri (`awesome-reverse-engineered`, Caruspex docs, OpenLaunch-TR); ECU veri reposu yok |
| `ddt4all peugeot` / `ddt4all citroen` (code) | 36 / 21 | Aynı: doküman listeleri; veri reposu yok |
| `ddt4all opel` (code) | 56 | Dokümanlar + `FLOKHOME/vivaro-edc16c36-gd101` (Opel Vivaro 1.9 dCi EDC16C36 reverse-engineering; ECU JSON değil) |
| `extension:odx fiat` / `extension:odx peugeot` (code) | 0 / 0 | ODX bulunamadı |
| `extension:pdx fiat` (code) | 0 | PDX bulunamadı |
| `extension:pdx peugeot` (code) | rate limit | Tamamlanamadı; tekrar denenmeli (`BLOCKED-USER-SEARCH` kapsamında) |
| `peugeot dtc json in:path` (code) | 4 | `kierandrewett/obd` (indirildi), `abrahdev/karter` (boş/trivial 144 B, indirilmedi), laravelcompany forum JSON'ları (alakasız) |
| `fiat dtc json in:path` (code) | rate limit | Tamamlanamadı; `kierandrewett`, `abrahdev/karter`, `plagu-fin` repo taramasıyla kapatıldı |
| `stellantis ecu json in:path` / `psa ecu json in:path` (code) | 1 / 616 | Alakasız (resume JSON; Azure/OSS gürültüsü) |
| `fiat ecu dump`, `fiat egea diagnostic`, `alfa giulia ecu`, `jeep renegade can`, `peugeot odx`, `fiat odx` (repo) | 0 | Sonuç yok |
| `opel corsa ecu` (repo) | 1 | `Eliaxs1900/corsa-ecu-analysis` (lisanssız, 1.2 MB, Corsa C Y17DTL KWP2000/K-line notları) |
| OBDb org API (10 sayfa) | 954 repo | Marka filtresiyle **111 repo** (Abarth/Alfa Romeo/Chrysler/Citroën/DS/Dodge/FIAT/Fiat/Jeep/Maserati/Peugeot/RAM/Vauxhall-Opel); ilk 3 sayfada yalnız 29 eşleşme vardı, tam sayfalama şart |
| `Libre-Diagnosctic/libre-automotive-diagnostic`, `HaulLogic/obd2-core` (ağaç) | — | VAG/Chevy/RAM Cummins spec; Stellantis ECU/DTC verisi yok (indirilmedi) |

Sonuç: açık kaynakta **Fiat/Alfa/Lancia/Jeep/Peugeot/Citroën/DS/Opel için ddt4all ECU JSON'u,
ODX/PDX paketi, Türkiye modellerine özel DTC/guided veri tabanı bulunamadı**; bulunan
birinci sınıf adaylar PyPSADiag (PSA ECU/DTC), Pacifica (FCA UDS), Esco (e-CMP EV) ve
mevcut PSA seed-key tablosudur. Kapalı araçlar (MultiECUScan/FiatECUScan/DiagBox/AlfaOBD)
kullanılmadı. `extension:pdx peugeot` ve `fiat dtc json in:path` sorguları rate limit
nedeniyle tamamlanamadı → kullanıcı deep-search promptunda tekrar istenir.

### 2.3 Dosya bazlı indirme ledger'ı (555 dosya)

Tüm yollar `data/stellantis/` köküne göredir. URL'ler kaynak commit/branch'e sabitlenmiştir; lisanslar kaynak repo kökünden doğrulanmıştır. Toplam **555 dosya / 15.103.645 bayt (14,40 MiB)**.

#### 2.3.1 `commaai/opendbc` — MIT, commit `dfc2b59919384371df3ae7fcd931f86515ea9c77` (10 dosya / 104.417 B)

| # | Yol (`data/stellantis/` altında) | Bayt | URL |
| ---: | :--- | ---: | :--- |
| 1 | `opendbc/opendbc/dbc/chrysler_cusw.dbc` | 7178 | https://raw.githubusercontent.com/commaai/opendbc/dfc2b59919384371df3ae7fcd931f86515ea9c77/opendbc/dbc/chrysler_cusw.dbc |
| 2 | `opendbc/opendbc/dbc/chrysler_pacifica_2017_hybrid_private_fusion.dbc` | 7263 | https://raw.githubusercontent.com/commaai/opendbc/dfc2b59919384371df3ae7fcd931f86515ea9c77/opendbc/dbc/chrysler_pacifica_2017_hybrid_private_fusion.dbc |
| 3 | `opendbc/opendbc/dbc/fca_giorgio.dbc` | 9471 | https://raw.githubusercontent.com/commaai/opendbc/dfc2b59919384371df3ae7fcd931f86515ea9c77/opendbc/dbc/fca_giorgio.dbc |
| 4 | `opendbc/opendbc/dbc/generator/chrysler/_stellantis_common.dbc` | 8626 | https://raw.githubusercontent.com/commaai/opendbc/dfc2b59919384371df3ae7fcd931f86515ea9c77/opendbc/dbc/generator/chrysler/_stellantis_common.dbc |
| 5 | `opendbc/opendbc/dbc/generator/chrysler/chrysler_pacifica_2017_hybrid.dbc` | 7978 | https://raw.githubusercontent.com/commaai/opendbc/dfc2b59919384371df3ae7fcd931f86515ea9c77/opendbc/dbc/generator/chrysler/chrysler_pacifica_2017_hybrid.dbc |
| 6 | `opendbc/opendbc/dbc/generator/chrysler/chrysler_ram_dt.dbc` | 2382 | https://raw.githubusercontent.com/commaai/opendbc/dfc2b59919384371df3ae7fcd931f86515ea9c77/opendbc/dbc/generator/chrysler/chrysler_ram_dt.dbc |
| 7 | `opendbc/opendbc/dbc/generator/chrysler/chrysler_ram_hd.dbc` | 629 | https://raw.githubusercontent.com/commaai/opendbc/dfc2b59919384371df3ae7fcd931f86515ea9c77/opendbc/dbc/generator/chrysler/chrysler_ram_hd.dbc |
| 8 | `opendbc/opendbc/dbc/psa_aee2010_r3.dbc` | 56778 | https://raw.githubusercontent.com/commaai/opendbc/dfc2b59919384371df3ae7fcd931f86515ea9c77/opendbc/dbc/psa_aee2010_r3.dbc |
| 9 | `opendbc/opendbc/dbc/opel_omega_2001.dbc` | 3053 | https://raw.githubusercontent.com/commaai/opendbc/dfc2b59919384371df3ae7fcd931f86515ea9c77/opendbc/dbc/opel_omega_2001.dbc |
| 10 | `opendbc/LICENSE` | 1059 | https://raw.githubusercontent.com/commaai/opendbc/dfc2b59919384371df3ae7fcd931f86515ea9c77/LICENSE |

#### 2.3.2 `SenseiIssei/Caruspex` — MIT, commit `f1643d7dd8c2cf26452d377c872a14adf5bdba1d` (12 dosya / 38.003 B)

| # | Yol (`data/stellantis/` altında) | Kaynak yol | Bayt | URL |
| ---: | :--- | :--- | ---: | :--- |
| 1 | `caruspex/ecus/chrysler.csv` | `data/ecus/chrysler.csv` | 3580 | https://raw.githubusercontent.com/SenseiIssei/Caruspex/f1643d7dd8c2cf26452d377c872a14adf5bdba1d/data/ecus/chrysler.csv |
| 2 | `caruspex/ecus/fiat.csv` | `data/ecus/fiat.csv` | 3677 | https://raw.githubusercontent.com/SenseiIssei/Caruspex/f1643d7dd8c2cf26452d377c872a14adf5bdba1d/data/ecus/fiat.csv |
| 3 | `caruspex/ecus/maserati.csv` | `data/ecus/maserati.csv` | 951 | https://raw.githubusercontent.com/SenseiIssei/Caruspex/f1643d7dd8c2cf26452d377c872a14adf5bdba1d/data/ecus/maserati.csv |
| 4 | `caruspex/ecus/opel.csv` | `data/ecus/opel.csv` | 2018 | https://raw.githubusercontent.com/SenseiIssei/Caruspex/f1643d7dd8c2cf26452d377c872a14adf5bdba1d/data/ecus/opel.csv |
| 5 | `caruspex/ecus/psa.csv` | `data/ecus/psa.csv` | 3810 | https://raw.githubusercontent.com/SenseiIssei/Caruspex/f1643d7dd8c2cf26452d377c872a14adf5bdba1d/data/ecus/psa.csv |
| 6 | `caruspex/pids/alfa-giulia-stelvio-diesel.csv` | `data/pids/alfa-giulia-stelvio-diesel.csv` | 3625 | https://raw.githubusercontent.com/SenseiIssei/Caruspex/f1643d7dd8c2cf26452d377c872a14adf5bdba1d/data/pids/alfa-giulia-stelvio-diesel.csv |
| 7 | `caruspex/pids/alfa-giulia-stelvio-petrol.csv` | `data/pids/alfa-giulia-stelvio-petrol.csv` | 2796 | https://raw.githubusercontent.com/SenseiIssei/Caruspex/f1643d7dd8c2cf26452d377c872a14adf5bdba1d/data/pids/alfa-giulia-stelvio-petrol.csv |
| 8 | `caruspex/pids/fiat-e-doblo.csv` | `data/pids/fiat-e-doblo.csv` | 1802 | https://raw.githubusercontent.com/SenseiIssei/Caruspex/f1643d7dd8c2cf26452d377c872a14adf5bdba1d/data/pids/fiat-e-doblo.csv |
| 9 | `caruspex/pids/ram-promaster-2022.csv` | `data/pids/ram-promaster-2022.csv` | 1429 | https://raw.githubusercontent.com/SenseiIssei/Caruspex/f1643d7dd8c2cf26452d377c872a14adf5bdba1d/data/pids/ram-promaster-2022.csv |
| 10 | `caruspex/pids/stellantis-ecmp.csv` | `data/pids/stellantis-ecmp.csv` | 6264 | https://raw.githubusercontent.com/SenseiIssei/Caruspex/f1643d7dd8c2cf26452d377c872a14adf5bdba1d/data/pids/stellantis-ecmp.csv |
| 11 | `caruspex/pids/ATTRIBUTION.md` | `data/pids/ATTRIBUTION.md` | 6983 | https://raw.githubusercontent.com/SenseiIssei/Caruspex/f1643d7dd8c2cf26452d377c872a14adf5bdba1d/data/pids/ATTRIBUTION.md |
| 12 | `caruspex/LICENSE` | `LICENSE` | 1068 | https://raw.githubusercontent.com/SenseiIssei/Caruspex/f1643d7dd8c2cf26452d377c872a14adf5bdba1d/LICENSE |

#### 2.3.3 `kierandrewett/obd` — MIT, commit `687ad3ce83259e92373c12cc2b4c72ac44ea2fa1` (9 dosya / 128.753 B)

| # | Yol (`data/stellantis/` altında) | Kaynak yol | Bayt | URL |
| ---: | :--- | :--- | ---: | :--- |
| 1 | `dtc/kierandrewett/alfa-romeo.json` | `dtc_codes/alfa romeo.json` | 1321 | https://raw.githubusercontent.com/kierandrewett/obd/687ad3ce83259e92373c12cc2b4c72ac44ea2fa1/dtc_codes/alfa%20romeo.json |
| 2 | `dtc/kierandrewett/chrysler.json` | `dtc_codes/chrysler.json` | 15856 | https://raw.githubusercontent.com/kierandrewett/obd/687ad3ce83259e92373c12cc2b4c72ac44ea2fa1/dtc_codes/chrysler.json |
| 3 | `dtc/kierandrewett/citroen.json` | `dtc_codes/citroen.json` | 28548 | https://raw.githubusercontent.com/kierandrewett/obd/687ad3ce83259e92373c12cc2b4c72ac44ea2fa1/dtc_codes/citroen.json |
| 4 | `dtc/kierandrewett/dodge.json` | `dtc_codes/dodge.json` | 28286 | https://raw.githubusercontent.com/kierandrewett/obd/687ad3ce83259e92373c12cc2b4c72ac44ea2fa1/dtc_codes/dodge.json |
| 5 | `dtc/kierandrewett/fiat.json` | `dtc_codes/fiat.json` | 4427 | https://raw.githubusercontent.com/kierandrewett/obd/687ad3ce83259e92373c12cc2b4c72ac44ea2fa1/dtc_codes/fiat.json |
| 6 | `dtc/kierandrewett/jeep.json` | `dtc_codes/jeep.json` | 15607 | https://raw.githubusercontent.com/kierandrewett/obd/687ad3ce83259e92373c12cc2b4c72ac44ea2fa1/dtc_codes/jeep.json |
| 7 | `dtc/kierandrewett/opel.json` | `dtc_codes/opel.json` | 5089 | https://raw.githubusercontent.com/kierandrewett/obd/687ad3ce83259e92373c12cc2b4c72ac44ea2fa1/dtc_codes/opel.json |
| 8 | `dtc/kierandrewett/peugeot.json` | `dtc_codes/peugeot.json` | 28548 | https://raw.githubusercontent.com/kierandrewett/obd/687ad3ce83259e92373c12cc2b4c72ac44ea2fa1/dtc_codes/peugeot.json |
| 9 | `dtc/LICENSE-kierandrewett-obd` | `LICENSE` | 1071 | https://raw.githubusercontent.com/kierandrewett/obd/687ad3ce83259e92373c12cc2b4c72ac44ea2fa1/LICENSE |

#### 2.3.4 `Barracuda09/PyPSADiag` — GPL-2.0, commit `99940eb` (85 dosya / 3.679.954 B)

Commit tam SHA: `99940eb22e6ef22928965a4fa9d3780299ff2500`. Seçmeli indirme: `data/dtc/*.json` (29), `json/**/*.json` (53), `LICENSE.txt`, `README.md`, `data/DTCFailureType.json`; i18n/ikon/kaynak kod indirilmedi.

| # | Yol (`data/stellantis/` altında) | Kaynak yol | Bayt | URL |
| ---: | :--- | :--- | ---: | :--- |
| 1 | `psa-ecu/pypsadiag/LICENSE.txt` | `LICENSE.txt` | 18027 | https://raw.githubusercontent.com/Barracuda09/PyPSADiag/99940eb22e6ef22928965a4fa9d3780299ff2500/LICENSE.txt |
| 2 | `psa-ecu/pypsadiag/README.md` | `README.md` | 6348 | https://raw.githubusercontent.com/Barracuda09/PyPSADiag/99940eb22e6ef22928965a4fa9d3780299ff2500/README.md |
| 3 | `psa-ecu/pypsadiag/data/DTCFailureType.json` | `data/DTCFailureType.json` | 5117 | https://raw.githubusercontent.com/Barracuda09/PyPSADiag/99940eb22e6ef22928965a4fa9d3780299ff2500/data/DTCFailureType.json |
| 4 | `dtc/pypsadiag/AAS.json` | `data/dtc/AAS.json` | 8923 | https://raw.githubusercontent.com/Barracuda09/PyPSADiag/99940eb22e6ef22928965a4fa9d3780299ff2500/data/dtc/AAS.json |
| 5 | `dtc/pypsadiag/ABRASR.json` | `data/dtc/ABRASR.json` | 54647 | https://raw.githubusercontent.com/Barracuda09/PyPSADiag/99940eb22e6ef22928965a4fa9d3780299ff2500/data/dtc/ABRASR.json |
| 6 | `dtc/pypsadiag/AFFICHEUR_LIN.json` | `data/dtc/AFFICHEUR_LIN.json` | 1354 | https://raw.githubusercontent.com/Barracuda09/PyPSADiag/99940eb22e6ef22928965a4fa9d3780299ff2500/data/dtc/AFFICHEUR_LIN.json |
| 7 | `dtc/pypsadiag/AFFICHEUR_LVDS_BD.json` | `data/dtc/AFFICHEUR_LVDS_BD.json` | 757 | https://raw.githubusercontent.com/Barracuda09/PyPSADiag/99940eb22e6ef22928965a4fa9d3780299ff2500/data/dtc/AFFICHEUR_LVDS_BD.json |
| 8 | `dtc/pypsadiag/ARTIV.json` | `data/dtc/ARTIV.json` | 12309 | https://raw.githubusercontent.com/Barracuda09/PyPSADiag/99940eb22e6ef22928965a4fa9d3780299ff2500/data/dtc/ARTIV.json |
| 9 | `dtc/pypsadiag/AUTORADIO.json` | `data/dtc/AUTORADIO.json` | 6106 | https://raw.githubusercontent.com/Barracuda09/PyPSADiag/99940eb22e6ef22928965a4fa9d3780299ff2500/data/dtc/AUTORADIO.json |
| 10 | `dtc/pypsadiag/AVAS.json` | `data/dtc/AVAS.json` | 1824 | https://raw.githubusercontent.com/Barracuda09/PyPSADiag/99940eb22e6ef22928965a4fa9d3780299ff2500/data/dtc/AVAS.json |
| 11 | `dtc/pypsadiag/AVM.json` | `data/dtc/AVM.json` | 2361 | https://raw.githubusercontent.com/Barracuda09/PyPSADiag/99940eb22e6ef22928965a4fa9d3780299ff2500/data/dtc/AVM.json |
| 12 | `dtc/pypsadiag/BCM.json` | `data/dtc/BCM.json` | 53183 | https://raw.githubusercontent.com/Barracuda09/PyPSADiag/99940eb22e6ef22928965a4fa9d3780299ff2500/data/dtc/BCM.json |
| 13 | `dtc/pypsadiag/BECB.json` | `data/dtc/BECB.json` | 1728 | https://raw.githubusercontent.com/Barracuda09/PyPSADiag/99940eb22e6ef22928965a4fa9d3780299ff2500/data/dtc/BECB.json |
| 14 | `dtc/pypsadiag/BMF.json` | `data/dtc/BMF.json` | 152703 | https://raw.githubusercontent.com/Barracuda09/PyPSADiag/99940eb22e6ef22928965a4fa9d3780299ff2500/data/dtc/BMF.json |
| 15 | `dtc/pypsadiag/BML.json` | `data/dtc/BML.json` | 4202 | https://raw.githubusercontent.com/Barracuda09/PyPSADiag/99940eb22e6ef22928965a4fa9d3780299ff2500/data/dtc/BML.json |
| 16 | `dtc/pypsadiag/BOITEVIT.json` | `data/dtc/BOITEVIT.json` | 50923 | https://raw.githubusercontent.com/Barracuda09/PyPSADiag/99940eb22e6ef22928965a4fa9d3780299ff2500/data/dtc/BOITEVIT.json |
| 17 | `dtc/pypsadiag/BSI2010_EV_legacy.json` | `data/dtc/BSI2010_EV_legacy.json` | 110421 | https://raw.githubusercontent.com/Barracuda09/PyPSADiag/99940eb22e6ef22928965a4fa9d3780299ff2500/data/dtc/BSI2010_EV_legacy.json |
| 18 | `dtc/pypsadiag/BSRF_legacy.json` | `data/dtc/BSRF_legacy.json` | 8118 | https://raw.githubusercontent.com/Barracuda09/PyPSADiag/99940eb22e6ef22928965a4fa9d3780299ff2500/data/dtc/BSRF_legacy.json |
| 19 | `dtc/pypsadiag/COMBINE.json` | `data/dtc/COMBINE.json` | 9369 | https://raw.githubusercontent.com/Barracuda09/PyPSADiag/99940eb22e6ef22928965a4fa9d3780299ff2500/data/dtc/COMBINE.json |
| 20 | `dtc/pypsadiag/CSR.json` | `data/dtc/CSR.json` | 4580 | https://raw.githubusercontent.com/Barracuda09/PyPSADiag/99940eb22e6ef22928965a4fa9d3780299ff2500/data/dtc/CSR.json |
| 21 | `dtc/pypsadiag/CVM.json` | `data/dtc/CVM.json` | 10838 | https://raw.githubusercontent.com/Barracuda09/PyPSADiag/99940eb22e6ef22928965a4fa9d3780299ff2500/data/dtc/CVM.json |
| 22 | `dtc/pypsadiag/DIRECTN.json` | `data/dtc/DIRECTN.json` | 11324 | https://raw.githubusercontent.com/Barracuda09/PyPSADiag/99940eb22e6ef22928965a4fa9d3780299ff2500/data/dtc/DIRECTN.json |
| 23 | `dtc/pypsadiag/FMUX.json` | `data/dtc/FMUX.json` | 11951 | https://raw.githubusercontent.com/Barracuda09/PyPSADiag/99940eb22e6ef22928965a4fa9d3780299ff2500/data/dtc/FMUX.json |
| 24 | `dtc/pypsadiag/HDC.json` | `data/dtc/HDC.json` | 2447 | https://raw.githubusercontent.com/Barracuda09/PyPSADiag/99940eb22e6ef22928965a4fa9d3780299ff2500/data/dtc/HDC.json |
| 25 | `dtc/pypsadiag/INJ.json` | `data/dtc/INJ.json` | 195787 | https://raw.githubusercontent.com/Barracuda09/PyPSADiag/99940eb22e6ef22928965a4fa9d3780299ff2500/data/dtc/INJ.json |
| 26 | `dtc/pypsadiag/IVI_legacy.json` | `data/dtc/IVI_legacy.json` | 14856 | https://raw.githubusercontent.com/Barracuda09/PyPSADiag/99940eb22e6ef22928965a4fa9d3780299ff2500/data/dtc/IVI_legacy.json |
| 27 | `dtc/pypsadiag/MATT.json` | `data/dtc/MATT.json` | 1442 | https://raw.githubusercontent.com/Barracuda09/PyPSADiag/99940eb22e6ef22928965a4fa9d3780299ff2500/data/dtc/MATT.json |
| 28 | `dtc/pypsadiag/MATT2010_legacy.json` | `data/dtc/MATT2010_legacy.json` | 268 | https://raw.githubusercontent.com/Barracuda09/PyPSADiag/99940eb22e6ef22928965a4fa9d3780299ff2500/data/dtc/MATT2010_legacy.json |
| 29 | `dtc/pypsadiag/MDS.json` | `data/dtc/MDS.json` | 10976 | https://raw.githubusercontent.com/Barracuda09/PyPSADiag/99940eb22e6ef22928965a4fa9d3780299ff2500/data/dtc/MDS.json |
| 30 | `dtc/pypsadiag/TELEMAT.json` | `data/dtc/TELEMAT.json` | 16495 | https://raw.githubusercontent.com/Barracuda09/PyPSADiag/99940eb22e6ef22928965a4fa9d3780299ff2500/data/dtc/TELEMAT.json |
| 31 | `dtc/pypsadiag/VCU.json` | `data/dtc/VCU.json` | 84545 | https://raw.githubusercontent.com/Barracuda09/PyPSADiag/99940eb22e6ef22928965a4fa9d3780299ff2500/data/dtc/VCU.json |
| 32 | `dtc/pypsadiag/VTH.json` | `data/dtc/VTH.json` | 1871 | https://raw.githubusercontent.com/Barracuda09/PyPSADiag/99940eb22e6ef22928965a4fa9d3780299ff2500/data/dtc/VTH.json |
| 33 | `psa-ecu/pypsadiag/json/AAS/AAS_UDS_G5.json` | `json/AAS/AAS_UDS_G5.json` | 3519 | https://raw.githubusercontent.com/Barracuda09/PyPSADiag/99940eb22e6ef22928965a4fa9d3780299ff2500/json/AAS/AAS_UDS_G5.json |
| 34 | `psa-ecu/pypsadiag/json/AAS/AAS_UDS_G6.json` | `json/AAS/AAS_UDS_G6.json` | 7095 | https://raw.githubusercontent.com/Barracuda09/PyPSADiag/99940eb22e6ef22928965a4fa9d3780299ff2500/json/AAS/AAS_UDS_G6.json |
| 35 | `psa-ecu/pypsadiag/json/AAS/CPK_UDS_G5.json` | `json/AAS/CPK_UDS_G5.json` | 3076 | https://raw.githubusercontent.com/Barracuda09/PyPSADiag/99940eb22e6ef22928965a4fa9d3780299ff2500/json/AAS/CPK_UDS_G5.json |
| 36 | `psa-ecu/pypsadiag/json/ABRASR/ESP90.json` | `json/ABRASR/ESP90.json` | 70157 | https://raw.githubusercontent.com/Barracuda09/PyPSADiag/99940eb22e6ef22928965a4fa9d3780299ff2500/json/ABRASR/ESP90.json |
| 37 | `psa-ecu/pypsadiag/json/ABRASR/ESPMK100_UDS.json` | `json/ABRASR/ESPMK100_UDS.json` | 21459 | https://raw.githubusercontent.com/Barracuda09/PyPSADiag/99940eb22e6ef22928965a4fa9d3780299ff2500/json/ABRASR/ESPMK100_UDS.json |
| 38 | `psa-ecu/pypsadiag/json/AFFICHEUR/EMF_A_T6_17_0A_9664222280.json` | `json/AFFICHEUR/EMF_A_T6_17_0A_9664222280.json` | 18916 | https://raw.githubusercontent.com/Barracuda09/PyPSADiag/99940eb22e6ef22928965a4fa9d3780299ff2500/json/AFFICHEUR/EMF_A_T6_17_0A_9664222280.json |
| 39 | `psa-ecu/pypsadiag/json/AFFICHEUR/EMF_C_SC_T8_9800853380_00.json` | `json/AFFICHEUR/EMF_C_SC_T8_9800853380_00.json` | 30416 | https://raw.githubusercontent.com/Barracuda09/PyPSADiag/99940eb22e6ef22928965a4fa9d3780299ff2500/json/AFFICHEUR/EMF_C_SC_T8_9800853380_00.json |
| 40 | `psa-ecu/pypsadiag/json/AFFICHEUR/EMF_C_UDS_M3_M4_V4_9804494380.json` | `json/AFFICHEUR/EMF_C_UDS_M3_M4_V4_9804494380.json` | 18991 | https://raw.githubusercontent.com/Barracuda09/PyPSADiag/99940eb22e6ef22928965a4fa9d3780299ff2500/json/AFFICHEUR/EMF_C_UDS_M3_M4_V4_9804494380.json |
| 41 | `psa-ecu/pypsadiag/json/AFFICHEUR_LIN/EMF_DGT_UDS_GP.json` | `json/AFFICHEUR_LIN/EMF_DGT_UDS_GP.json` | 2304 | https://raw.githubusercontent.com/Barracuda09/PyPSADiag/99940eb22e6ef22928965a4fa9d3780299ff2500/json/AFFICHEUR_LIN/EMF_DGT_UDS_GP.json |
| 42 | `psa-ecu/pypsadiag/json/AFFICHEUR_LVDS_BD/EMF_DGT_LVDS_BD.json` | `json/AFFICHEUR_LVDS_BD/EMF_DGT_LVDS_BD.json` | 1394 | https://raw.githubusercontent.com/Barracuda09/PyPSADiag/99940eb22e6ef22928965a4fa9d3780299ff2500/json/AFFICHEUR_LVDS_BD/EMF_DGT_LVDS_BD.json |
| 43 | `psa-ecu/pypsadiag/json/AIRBAG/SAC_AUTOLIV.json` | `json/AIRBAG/SAC_AUTOLIV.json` | 23558 | https://raw.githubusercontent.com/Barracuda09/PyPSADiag/99940eb22e6ef22928965a4fa9d3780299ff2500/json/AIRBAG/SAC_AUTOLIV.json |
| 44 | `psa-ecu/pypsadiag/json/AMPLHIFI/AMPLI_AUDIO.json` | `json/AMPLHIFI/AMPLI_AUDIO.json` | 1126 | https://raw.githubusercontent.com/Barracuda09/PyPSADiag/99940eb22e6ef22928965a4fa9d3780299ff2500/json/AMPLHIFI/AMPLI_AUDIO.json |
| 45 | `psa-ecu/pypsadiag/json/ARTIV/ARTIV_UDS.json` | `json/ARTIV/ARTIV_UDS.json` | 3127 | https://raw.githubusercontent.com/Barracuda09/PyPSADiag/99940eb22e6ef22928965a4fa9d3780299ff2500/json/ARTIV/ARTIV_UDS.json |
| 46 | `psa-ecu/pypsadiag/json/ARTIV/RADAR_AV4.json` | `json/ARTIV/RADAR_AV4.json` | 1198 | https://raw.githubusercontent.com/Barracuda09/PyPSADiag/99940eb22e6ef22928965a4fa9d3780299ff2500/json/ARTIV/RADAR_AV4.json |
| 47 | `psa-ecu/pypsadiag/json/AUTORADIO/RD4.json` | `json/AUTORADIO/RD4.json` | 16833 | https://raw.githubusercontent.com/Barracuda09/PyPSADiag/99940eb22e6ef22928965a4fa9d3780299ff2500/json/AUTORADIO/RD4.json |
| 48 | `psa-ecu/pypsadiag/json/AUTORADIO/RD45.json` | `json/AUTORADIO/RD45.json` | 23729 | https://raw.githubusercontent.com/Barracuda09/PyPSADiag/99940eb22e6ef22928965a4fa9d3780299ff2500/json/AUTORADIO/RD45.json |
| 49 | `psa-ecu/pypsadiag/json/AVAS/AVAS.json` | `json/AVAS/AVAS.json` | 2627 | https://raw.githubusercontent.com/Barracuda09/PyPSADiag/99940eb22e6ef22928965a4fa9d3780299ff2500/json/AVAS/AVAS.json |
| 50 | `psa-ecu/pypsadiag/json/AVM/VP360.json` | `json/AVM/VP360.json` | 3825 | https://raw.githubusercontent.com/Barracuda09/PyPSADiag/99940eb22e6ef22928965a4fa9d3780299ff2500/json/AVM/VP360.json |
| 51 | `psa-ecu/pypsadiag/json/BCM/VERINS_MOTORISES.json` | `json/BCM/VERINS_MOTORISES.json` | 5056 | https://raw.githubusercontent.com/Barracuda09/PyPSADiag/99940eb22e6ef22928965a4fa9d3780299ff2500/json/BCM/VERINS_MOTORISES.json |
| 52 | `psa-ecu/pypsadiag/json/BECB/BECB_GEN2.json` | `json/BECB/BECB_GEN2.json` | 6577 | https://raw.githubusercontent.com/Barracuda09/PyPSADiag/99940eb22e6ef22928965a4fa9d3780299ff2500/json/BECB/BECB_GEN2.json |
| 53 | `psa-ecu/pypsadiag/json/BECB/BECB_GEN4.json` | `json/BECB/BECB_GEN4.json` | 1021 | https://raw.githubusercontent.com/Barracuda09/PyPSADiag/99940eb22e6ef22928965a4fa9d3780299ff2500/json/BECB/BECB_GEN4.json |
| 54 | `psa-ecu/pypsadiag/json/BMF/BSI2010.json` | `json/BMF/BSI2010.json` | 198226 | https://raw.githubusercontent.com/Barracuda09/PyPSADiag/99940eb22e6ef22928965a4fa9d3780299ff2500/json/BMF/BSI2010.json |
| 55 | `psa-ecu/pypsadiag/json/BML/SDCM.json` | `json/BML/SDCM.json` | 1249 | https://raw.githubusercontent.com/Barracuda09/PyPSADiag/99940eb22e6ef22928965a4fa9d3780299ff2500/json/BML/SDCM.json |
| 56 | `psa-ecu/pypsadiag/json/BOITEVIT/BVA_AM6_AT6_UDS.json` | `json/BOITEVIT/BVA_AM6_AT6_UDS.json` | 8934 | https://raw.githubusercontent.com/Barracuda09/PyPSADiag/99940eb22e6ef22928965a4fa9d3780299ff2500/json/BOITEVIT/BVA_AM6_AT6_UDS.json |
| 57 | `psa-ecu/pypsadiag/json/BOITEVIT/BVA_AxN8.json` | `json/BOITEVIT/BVA_AxN8.json` | 5784 | https://raw.githubusercontent.com/Barracuda09/PyPSADiag/99940eb22e6ef22928965a4fa9d3780299ff2500/json/BOITEVIT/BVA_AxN8.json |
| 58 | `psa-ecu/pypsadiag/json/COMBINE/CIROCCO.json` | `json/COMBINE/CIROCCO.json` | 141090 | https://raw.githubusercontent.com/Barracuda09/PyPSADiag/99940eb22e6ef22928965a4fa9d3780299ff2500/json/COMBINE/CIROCCO.json |
| 59 | `psa-ecu/pypsadiag/json/COMBINE/CIROCCO_B78.json` | `json/COMBINE/CIROCCO_B78.json` | 34871 | https://raw.githubusercontent.com/Barracuda09/PyPSADiag/99940eb22e6ef22928965a4fa9d3780299ff2500/json/COMBINE/CIROCCO_B78.json |
| 60 | `psa-ecu/pypsadiag/json/COMBINE/COMBINE.json` | `json/COMBINE/COMBINE.json` | 1171 | https://raw.githubusercontent.com/Barracuda09/PyPSADiag/99940eb22e6ef22928965a4fa9d3780299ff2500/json/COMBINE/COMBINE.json |
| 61 | `psa-ecu/pypsadiag/json/COMBINE/COMBINE_UDS.json` | `json/COMBINE/COMBINE_UDS.json` | 26953 | https://raw.githubusercontent.com/Barracuda09/PyPSADiag/99940eb22e6ef22928965a4fa9d3780299ff2500/json/COMBINE/COMBINE_UDS.json |
| 62 | `psa-ecu/pypsadiag/json/COMBINE/COMBINE_UDS_EV.json` | `json/COMBINE/COMBINE_UDS_EV.json` | 93480 | https://raw.githubusercontent.com/Barracuda09/PyPSADiag/99940eb22e6ef22928965a4fa9d3780299ff2500/json/COMBINE/COMBINE_UDS_EV.json |
| 63 | `psa-ecu/pypsadiag/json/CSR/VCI.json` | `json/CSR/VCI.json` | 7678 | https://raw.githubusercontent.com/Barracuda09/PyPSADiag/99940eb22e6ef22928965a4fa9d3780299ff2500/json/CSR/VCI.json |
| 64 | `psa-ecu/pypsadiag/json/CVM/CVM2.json` | `json/CVM/CVM2.json` | 3586 | https://raw.githubusercontent.com/Barracuda09/PyPSADiag/99940eb22e6ef22928965a4fa9d3780299ff2500/json/CVM/CVM2.json |
| 65 | `psa-ecu/pypsadiag/json/CVM/CVM3.json` | `json/CVM/CVM3.json` | 6296 | https://raw.githubusercontent.com/Barracuda09/PyPSADiag/99940eb22e6ef22928965a4fa9d3780299ff2500/json/CVM/CVM3.json |
| 66 | `psa-ecu/pypsadiag/json/DIRECTN/DAE_BVH2.json` | `json/DIRECTN/DAE_BVH2.json` | 2668 | https://raw.githubusercontent.com/Barracuda09/PyPSADiag/99940eb22e6ef22928965a4fa9d3780299ff2500/json/DIRECTN/DAE_BVH2.json |
| 67 | `psa-ecu/pypsadiag/json/DIRECTN/DAE_UDS.json` | `json/DIRECTN/DAE_UDS.json` | 5339 | https://raw.githubusercontent.com/Barracuda09/PyPSADiag/99940eb22e6ef22928965a4fa9d3780299ff2500/json/DIRECTN/DAE_UDS.json |
| 68 | `psa-ecu/pypsadiag/json/FMUX/FMUX.json` | `json/FMUX/FMUX.json` | 258542 | https://raw.githubusercontent.com/Barracuda09/PyPSADiag/99940eb22e6ef22928965a4fa9d3780299ff2500/json/FMUX/FMUX.json |
| 69 | `psa-ecu/pypsadiag/json/FMUX/FMUX_IVI.json` | `json/FMUX/FMUX_IVI.json` | 266531 | https://raw.githubusercontent.com/Barracuda09/PyPSADiag/99940eb22e6ef22928965a4fa9d3780299ff2500/json/FMUX/FMUX_IVI.json |
| 70 | `psa-ecu/pypsadiag/json/HDC/COM2008P.json` | `json/HDC/COM2008P.json` | 4686 | https://raw.githubusercontent.com/Barracuda09/PyPSADiag/99940eb22e6ef22928965a4fa9d3780299ff2500/json/HDC/COM2008P.json |
| 71 | `psa-ecu/pypsadiag/json/INJ/CMM_VD56.json` | `json/INJ/CMM_VD56.json` | 7490 | https://raw.githubusercontent.com/Barracuda09/PyPSADiag/99940eb22e6ef22928965a4fa9d3780299ff2500/json/INJ/CMM_VD56.json |
| 72 | `psa-ecu/pypsadiag/json/INJ/INJ_UDS.json` | `json/INJ/INJ_UDS.json` | 772 | https://raw.githubusercontent.com/Barracuda09/PyPSADiag/99940eb22e6ef22928965a4fa9d3780299ff2500/json/INJ/INJ_UDS.json |
| 73 | `psa-ecu/pypsadiag/json/INJ/INJ_UDS_UNI.json` | `json/INJ/INJ_UDS_UNI.json` | 7682 | https://raw.githubusercontent.com/Barracuda09/PyPSADiag/99940eb22e6ef22928965a4fa9d3780299ff2500/json/INJ/INJ_UDS_UNI.json |
| 74 | `psa-ecu/pypsadiag/json/INJ/INJ_UDS_UNI_VD46_BODYWORK_3.json` | `json/INJ/INJ_UDS_UNI_VD46_BODYWORK_3.json` | 8147 | https://raw.githubusercontent.com/Barracuda09/PyPSADiag/99940eb22e6ef22928965a4fa9d3780299ff2500/json/INJ/INJ_UDS_UNI_VD46_BODYWORK_3.json |
| 75 | `psa-ecu/pypsadiag/json/INJ/MED17_4_4.json` | `json/INJ/MED17_4_4.json` | 777 | https://raw.githubusercontent.com/Barracuda09/PyPSADiag/99940eb22e6ef22928965a4fa9d3780299ff2500/json/INJ/MED17_4_4.json |
| 76 | `psa-ecu/pypsadiag/json/MATT/MATT2004.json` | `json/MATT/MATT2004.json` | 12681 | https://raw.githubusercontent.com/Barracuda09/PyPSADiag/99940eb22e6ef22928965a4fa9d3780299ff2500/json/MATT/MATT2004.json |
| 77 | `psa-ecu/pypsadiag/json/MATT/MATT2010.json` | `json/MATT/MATT2010.json` | 29106 | https://raw.githubusercontent.com/Barracuda09/PyPSADiag/99940eb22e6ef22928965a4fa9d3780299ff2500/json/MATT/MATT2010.json |
| 78 | `psa-ecu/pypsadiag/json/MDS/BSRF.json` | `json/MDS/BSRF.json` | 34667 | https://raw.githubusercontent.com/Barracuda09/PyPSADiag/99940eb22e6ef22928965a4fa9d3780299ff2500/json/MDS/BSRF.json |
| 79 | `psa-ecu/pypsadiag/json/MDS/BTA_3S.json` | `json/MDS/BTA_3S.json` | 3340 | https://raw.githubusercontent.com/Barracuda09/PyPSADiag/99940eb22e6ef22928965a4fa9d3780299ff2500/json/MDS/BTA_3S.json |
| 80 | `psa-ecu/pypsadiag/json/MDS/RTBM.json` | `json/MDS/RTBM.json` | 12072 | https://raw.githubusercontent.com/Barracuda09/PyPSADiag/99940eb22e6ef22928965a4fa9d3780299ff2500/json/MDS/RTBM.json |
| 81 | `psa-ecu/pypsadiag/json/TELEMAT/IVI.json` | `json/TELEMAT/IVI.json` | 188054 | https://raw.githubusercontent.com/Barracuda09/PyPSADiag/99940eb22e6ef22928965a4fa9d3780299ff2500/json/TELEMAT/IVI.json |
| 82 | `psa-ecu/pypsadiag/json/TELEMAT/NAC.json` | `json/TELEMAT/NAC.json` | 708567 | https://raw.githubusercontent.com/Barracuda09/PyPSADiag/99940eb22e6ef22928965a4fa9d3780299ff2500/json/TELEMAT/NAC.json |
| 83 | `psa-ecu/pypsadiag/json/TELEMAT/RCC.json` | `json/TELEMAT/RCC.json` | 445491 | https://raw.githubusercontent.com/Barracuda09/PyPSADiag/99940eb22e6ef22928965a4fa9d3780299ff2500/json/TELEMAT/RCC.json |
| 84 | `psa-ecu/pypsadiag/json/VCU/E_VCU.json` | `json/VCU/E_VCU.json` | 1124 | https://raw.githubusercontent.com/Barracuda09/PyPSADiag/99940eb22e6ef22928965a4fa9d3780299ff2500/json/VCU/E_VCU.json |
| 85 | `psa-ecu/pypsadiag/json/VTH/VTH2010.json` | `json/VTH/VTH2010.json` | 11096 | https://raw.githubusercontent.com/Barracuda09/PyPSADiag/99940eb22e6ef22928965a4fa9d3780299ff2500/json/VTH/VTH2010.json |

#### 2.3.5 `yorch/pacifica-obd` — MIT, commit `defb430` (4 dosya / 596.293 B)

Commit tam SHA: `defb430871be570f5920fbf2ab042f45be47c7a6`.

| # | Yol (`data/stellantis/` altında) | Kaynak yol | Bayt | URL |
| ---: | :--- | :--- | ---: | :--- |
| 1 | `fca-ecu/pacifica-obd/pacifica.json` | `src/pacifica_obd/data/pacifica.json` | 544272 | https://raw.githubusercontent.com/yorch/pacifica-obd/defb430871be570f5920fbf2ab042f45be47c7a6/src/pacifica_obd/data/pacifica.json |
| 2 | `fca-ecu/pacifica-obd/fca-modules.md` | `docs/fca-modules.md` | 43720 | https://raw.githubusercontent.com/yorch/pacifica-obd/defb430871be570f5920fbf2ab042f45be47c7a6/docs/fca-modules.md |
| 3 | `fca-ecu/pacifica-obd/LICENSE` | `LICENSE` | 1070 | https://raw.githubusercontent.com/yorch/pacifica-obd/defb430871be570f5920fbf2ab042f45be47c7a6/LICENSE |
| 4 | `fca-ecu/pacifica-obd/README.md` | `README.md` | 7231 | https://raw.githubusercontent.com/yorch/pacifica-obd/defb430871be570f5920fbf2ab042f45be47c7a6/README.md |

#### 2.3.6 `EsaHub/EscoEvObdScanner` — car files CC-BY-4.0, code MIT, commit `722f12c` (3 dosya / 544.737 B)

Commit tam SHA: `722f12c203a1ff1ced0fbcff01316c5a67d22ad2`.

| # | Yol (`data/stellantis/` altında) | Kaynak yol | Bayt | URL |
| ---: | :--- | :--- | ---: | :--- |
| 1 | `ev-ecu/esco-ev-obd/stellantis-ecmp.json` | `EscoEvObdScanner/cars/stellantis-ecmp.json` | 542742 | https://raw.githubusercontent.com/EsaHub/EscoEvObdScanner/722f12c203a1ff1ced0fbcff01316c5a67d22ad2/EscoEvObdScanner/cars/stellantis-ecmp.json |
| 2 | `ev-ecu/esco-ev-obd/LICENSE-cars-CC-BY-4.0.md` | `EscoEvObdScanner/cars/LICENSE.md` | 742 | https://raw.githubusercontent.com/EsaHub/EscoEvObdScanner/722f12c203a1ff1ced0fbcff01316c5a67d22ad2/EscoEvObdScanner/cars/LICENSE.md |
| 3 | `ev-ecu/esco-ev-obd/LICENSE-code-MIT` | `LICENSE` | 1253 | https://raw.githubusercontent.com/EsaHub/EscoEvObdScanner/722f12c203a1ff1ced0fbcff01316c5a67d22ad2/LICENSE |

#### 2.3.7 OBDb (`OBDb/*`, 111 repo) — CC-BY-SA-4.0, 432 dosya / 10.011.488 B

OBDb organizasyonu 10 sayfada toplam **954 repo** olarak listelendi (`orgs/OBDb/repos?per_page=100&page=1..10`); marka eşleşmesi 111 repo (Abarth/Alfa Romeo/Chrysler/Citroën/DS/Dodge/FIAT/Fiat/Jeep/Maserati/Peugeot/RAM/Vauxhall-Opel). Her repo için `signalsets/v3/default.json`, varsa `generations.yaml`, `README.md`, `LICENSE` indirildi (hiçbiri 2 MB sınırını aşmadı; hiçbiri atlanmadı). URL tabanı = `https://raw.githubusercontent.com/OBDb/<Repo>/<commit>/`; dosya URL'si taban + dosya yolu. Lisans tüm repolarda CC-BY-SA-4.0 (`LICENSE` 20.145 B). 12 marka-seviyesi toplu repo (`generations.yaml` yok; `Fiat`, `Peugeot`, vb.) 4.540.150 B; 99 model repo 5.471.338 B.

| Repo | Commit | Dosyalar (yol=bayt) | Toplam bayt | URL tabanı |
| :--- | :--- | :--- | ---: | :--- |
| `Abarth` | `6a59856c27c29a91219ade0bd6af0e7c594693cc` | signalsets/v3/default.json=381; README.md=996; LICENSE=20145 | 21522 | `https://raw.githubusercontent.com/OBDb/Abarth/6a59856c27c29a91219ade0bd6af0e7c594693cc/` |
| `Abarth-500` | `055ead2bd14722372b4405b2c5aae7fd08be753d` | signalsets/v3/default.json=381; generations.yaml=1139; README.md=1826; LICENSE=20145 | 23491 | `https://raw.githubusercontent.com/OBDb/Abarth-500/055ead2bd14722372b4405b2c5aae7fd08be753d/` |
| `Abarth-595` | `726d5c81d4ed55174892b9f51f25475e11701b66` | signalsets/v3/default.json=381; generations.yaml=1414; README.md=993; LICENSE=20145 | 22933 | `https://raw.githubusercontent.com/OBDb/Abarth-595/726d5c81d4ed55174892b9f51f25475e11701b66/` |
| `Alfa-Romeo` | `59b3cb59189dc2411225b52d0e265d587a33ec2e` | signalsets/v3/default.json=16946; README.md=4000; LICENSE=20145 | 41091 | `https://raw.githubusercontent.com/OBDb/Alfa-Romeo/59b3cb59189dc2411225b52d0e265d587a33ec2e/` |
| `Alfa-Romeo-Giulia` | `5d969e457ebaf19210144438fab804ccf83ad9f9` | signalsets/v3/default.json=22101; generations.yaml=2096; README.md=1847; LICENSE=20145 | 46189 | `https://raw.githubusercontent.com/OBDb/Alfa-Romeo-Giulia/5d969e457ebaf19210144438fab804ccf83ad9f9/` |
| `Alfa-Romeo-Giulietta` | `b5bedcb9ba8e7cdd21c38d8727293399cb97248a` | signalsets/v3/default.json=381; generations.yaml=2671; README.md=1856; LICENSE=20145 | 25053 | `https://raw.githubusercontent.com/OBDb/Alfa-Romeo-Giulietta/b5bedcb9ba8e7cdd21c38d8727293399cb97248a/` |
| `Alfa-Romeo-MiTo` | `8f7b1a71ed0aec0e9ad397f1f4764b960aa2d246` | signalsets/v3/default.json=9473; generations.yaml=2019; README.md=1841; LICENSE=20145 | 33478 | `https://raw.githubusercontent.com/OBDb/Alfa-Romeo-MiTo/8f7b1a71ed0aec0e9ad397f1f4764b960aa2d246/` |
| `Alfa-Romeo-Stelvio` | `b02481a38ace53d300fe1b47aea96d65a0fd1f46` | signalsets/v3/default.json=22259; generations.yaml=345; README.md=1850; LICENSE=20145 | 44599 | `https://raw.githubusercontent.com/OBDb/Alfa-Romeo-Stelvio/b02481a38ace53d300fe1b47aea96d65a0fd1f46/` |
| `Alfa-Romeo-Tonale` | `025e47551d858af29befa5deb490a2e8946fef1a` | signalsets/v3/default.json=381; generations.yaml=1247; README.md=1847; LICENSE=20145 | 23620 | `https://raw.githubusercontent.com/OBDb/Alfa-Romeo-Tonale/025e47551d858af29befa5deb490a2e8946fef1a/` |
| `Chrysler` | `9da5868b58b75e1f4aad1afeb7ec82fa7d48190d` | signalsets/v3/default.json=427213; README.md=4504; LICENSE=20145 | 451862 | `https://raw.githubusercontent.com/OBDb/Chrysler/9da5868b58b75e1f4aad1afeb7ec82fa7d48190d/` |
| `Chrysler-200` | `1121a921b1477ec385a9dbfec4705813d0e146e9` | signalsets/v3/default.json=46959; generations.yaml=2548; README.md=1832; LICENSE=20145 | 71484 | `https://raw.githubusercontent.com/OBDb/Chrysler-200/1121a921b1477ec385a9dbfec4705813d0e146e9/` |
| `Chrysler-300` | `782c594ceadbb292bdd9ff4faabb32a1215cd595` | signalsets/v3/default.json=43718; generations.yaml=2999; README.md=1832; LICENSE=20145 | 68694 | `https://raw.githubusercontent.com/OBDb/Chrysler-300/782c594ceadbb292bdd9ff4faabb32a1215cd595/` |
| `Chrysler-Crossfire` | `32fe083dfbc3053dbbff6e56e440e0d87b370b5b` | signalsets/v3/default.json=381; generations.yaml=276; README.md=1850; LICENSE=20145 | 22652 | `https://raw.githubusercontent.com/OBDb/Chrysler-Crossfire/32fe083dfbc3053dbbff6e56e440e0d87b370b5b/` |
| `Chrysler-Pacifica` | `cebc00f23c0e49d08f404d618cf5b0194f94cd09` | signalsets/v3/default.json=29121; generations.yaml=3954; README.md=1847; LICENSE=20145 | 55067 | `https://raw.githubusercontent.com/OBDb/Chrysler-Pacifica/cebc00f23c0e49d08f404d618cf5b0194f94cd09/` |
| `Chrysler-Pacifica-Hybrid` | `885d385233b94518778aeebf3fc3dcd5bac99469` | signalsets/v3/default.json=24802; generations.yaml=2515; README.md=1868; LICENSE=20145 | 49330 | `https://raw.githubusercontent.com/OBDb/Chrysler-Pacifica-Hybrid/885d385233b94518778aeebf3fc3dcd5bac99469/` |
| `Chrysler-Sebring` | `4d84a0b3b391c3b15934e6cc80f6d418a46051e2` | signalsets/v3/default.json=381; generations.yaml=4099; README.md=1844; LICENSE=20145 | 26469 | `https://raw.githubusercontent.com/OBDb/Chrysler-Sebring/4d84a0b3b391c3b15934e6cc80f6d418a46051e2/` |
| `Chrysler-Town-and-Country` | `4934ca9ae8f106839a360ddfa897ede06580046d` | signalsets/v3/default.json=381; generations.yaml=618; README.md=1871; LICENSE=20145 | 23015 | `https://raw.githubusercontent.com/OBDb/Chrysler-Town-and-Country/4934ca9ae8f106839a360ddfa897ede06580046d/` |
| `Citroen` | `2182bf99f76df6882b121dfd1f5b4b88f87f2043` | signalsets/v3/default.json=424955; README.md=4216; LICENSE=20145 | 449316 | `https://raw.githubusercontent.com/OBDb/Citroen/2182bf99f76df6882b121dfd1f5b4b88f87f2043/` |
| `Citroen-Basalt` | `4cf3e4fdbbb7378de51185f2c91dfe23813176ca` | signalsets/v3/default.json=381; generations.yaml=1404; README.md=1841; LICENSE=20145 | 23771 | `https://raw.githubusercontent.com/OBDb/Citroen-Basalt/4cf3e4fdbbb7378de51185f2c91dfe23813176ca/` |
| `Citroen-Berlingo` | `553a9a88048eae4c97b7fd07f3c546a78496ee21` | signalsets/v3/default.json=381; generations.yaml=3082; README.md=1847; LICENSE=20145 | 25455 | `https://raw.githubusercontent.com/OBDb/Citroen-Berlingo/553a9a88048eae4c97b7fd07f3c546a78496ee21/` |
| `Citroen-C3` | `7eb97e65dcf246c90f90333e41dfa72bb1233126` | signalsets/v3/default.json=381; generations.yaml=4970; README.md=1829; LICENSE=20145 | 27325 | `https://raw.githubusercontent.com/OBDb/Citroen-C3/7eb97e65dcf246c90f90333e41dfa72bb1233126/` |
| `Citroen-C3-Aircross` | `c64a1390570d7adfe3874ddeed4e13db0d1ab419` | signalsets/v3/default.json=381; generations.yaml=482; README.md=1853; LICENSE=20145 | 22861 | `https://raw.githubusercontent.com/OBDb/Citroen-C3-Aircross/c64a1390570d7adfe3874ddeed4e13db0d1ab419/` |
| `Citroen-C4` | `b385807425b37b9fea043ca2c53e049b3ba18d5a` | signalsets/v3/default.json=381; generations.yaml=5009; README.md=1829; LICENSE=20145 | 27364 | `https://raw.githubusercontent.com/OBDb/Citroen-C4/b385807425b37b9fea043ca2c53e049b3ba18d5a/` |
| `Citroen-CZero` | `540672c462389f8b2c7f8da2fe96e063e5295b50` | signalsets/v3/default.json=381; generations.yaml=1496; README.md=1841; LICENSE=20145 | 23863 | `https://raw.githubusercontent.com/OBDb/Citroen-CZero/540672c462389f8b2c7f8da2fe96e063e5295b50/` |
| `Citroen-E-C4` | `7bb37600793f2b783a434212c015068e216f9dd4` | signalsets/v3/default.json=381; generations.yaml=2489; README.md=1838; LICENSE=20145 | 24853 | `https://raw.githubusercontent.com/OBDb/Citroen-E-C4/7bb37600793f2b783a434212c015068e216f9dd4/` |
| `Citroen-Jumper` | `ce434c61402f91a042c8ee288390b70eb03bddeb` | signalsets/v3/default.json=381; generations.yaml=438; README.md=1838; LICENSE=20145 | 22802 | `https://raw.githubusercontent.com/OBDb/Citroen-Jumper/ce434c61402f91a042c8ee288390b70eb03bddeb/` |
| `Citroen-eC4-X` | `a3179b236172daece1e4fb6b401e22adbeaf2d85` | signalsets/v3/default.json=46667; generations.yaml=1867; README.md=1844; LICENSE=20145 | 70523 | `https://raw.githubusercontent.com/OBDb/Citroen-eC4-X/a3179b236172daece1e4fb6b401e22adbeaf2d85/` |
| `DS` | `128f3e7b8802f0511e7844cf75d1e72cd65b8321` | signalsets/v3/default.json=416356; README.md=3498; LICENSE=20145 | 439999 | `https://raw.githubusercontent.com/OBDb/DS/128f3e7b8802f0511e7844cf75d1e72cd65b8321/` |
| `DS-7` | `619eb535dc363db1b481ba4b7ad3a88a3f37becf` | signalsets/v3/default.json=381; generations.yaml=2237; README.md=1808; LICENSE=20145 | 24571 | `https://raw.githubusercontent.com/OBDb/DS-7/619eb535dc363db1b481ba4b7ad3a88a3f37becf/` |
| `Dodge` | `8f26f24b69af980fee54b29f97e29f54f2170547` | signalsets/v3/default.json=423289; README.md=4135; LICENSE=20145 | 447569 | `https://raw.githubusercontent.com/OBDb/Dodge/8f26f24b69af980fee54b29f97e29f54f2170547/` |
| `Dodge-Caliber` | `37e7f6f3df4286ef7f334083c4219e74af83abc5` | signalsets/v3/default.json=35605; generations.yaml=284; README.md=1835; LICENSE=20145 | 57869 | `https://raw.githubusercontent.com/OBDb/Dodge-Caliber/37e7f6f3df4286ef7f334083c4219e74af83abc5/` |
| `Dodge-Challenger` | `9aff99e9465c5bea8c51dd4c03b1b4632aed3fa8` | signalsets/v3/default.json=30317; generations.yaml=2937; README.md=1844; LICENSE=20145 | 55243 | `https://raw.githubusercontent.com/OBDb/Dodge-Challenger/9aff99e9465c5bea8c51dd4c03b1b4632aed3fa8/` |
| `Dodge-Charger` | `61cd9fa6f4ae5c1c93d72a1b40086ffc76e2637a` | signalsets/v3/default.json=38388; generations.yaml=6599; README.md=1835; LICENSE=20145 | 66967 | `https://raw.githubusercontent.com/OBDb/Dodge-Charger/61cd9fa6f4ae5c1c93d72a1b40086ffc76e2637a/` |
| `Dodge-Dakota` | `8dfbd60b241400d0461ab7bc5025e05c974ca4e7` | signalsets/v3/default.json=41413; generations.yaml=2951; README.md=1832; LICENSE=20145 | 66341 | `https://raw.githubusercontent.com/OBDb/Dodge-Dakota/8dfbd60b241400d0461ab7bc5025e05c974ca4e7/` |
| `Dodge-Dart` | `02f3aea965b1088b4758bcd90e5726ce47442046` | signalsets/v3/default.json=3892; generations.yaml=351; README.md=1826; LICENSE=20145 | 26214 | `https://raw.githubusercontent.com/OBDb/Dodge-Dart/02f3aea965b1088b4758bcd90e5726ce47442046/` |
| `Dodge-Durango` | `1716b22304079754d18f7ff02407c4f0a6e98c2e` | signalsets/v3/default.json=29608; generations.yaml=2719; README.md=1835; LICENSE=20145 | 54307 | `https://raw.githubusercontent.com/OBDb/Dodge-Durango/1716b22304079754d18f7ff02407c4f0a6e98c2e/` |
| `Dodge-Grand-Caravan` | `1d442a65ae0fff924c8bcad086bf60bbcf819637` | signalsets/v3/default.json=42756; generations.yaml=4002; README.md=993; LICENSE=20145 | 67896 | `https://raw.githubusercontent.com/OBDb/Dodge-Grand-Caravan/1d442a65ae0fff924c8bcad086bf60bbcf819637/` |
| `Dodge-Hornet` | `6a5a8b8b0408d483c2d4a035181eb92aebdb3685` | signalsets/v3/default.json=13942; generations.yaml=1493; README.md=1832; LICENSE=20145 | 37412 | `https://raw.githubusercontent.com/OBDb/Dodge-Hornet/6a5a8b8b0408d483c2d4a035181eb92aebdb3685/` |
| `Dodge-Journey` | `1499d9555f5ed5ce0acee640cbcfe8cdebb7a4fa` | signalsets/v3/default.json=41575; generations.yaml=1481; README.md=993; LICENSE=20145 | 64194 | `https://raw.githubusercontent.com/OBDb/Dodge-Journey/1499d9555f5ed5ce0acee640cbcfe8cdebb7a4fa/` |
| `FIAT-124-Spider` | `e2636cffa273608d30c806fa3fcb57fe25202f68` | signalsets/v3/default.json=381; generations.yaml=285; README.md=1841; LICENSE=20145 | 22652 | `https://raw.githubusercontent.com/OBDb/FIAT-124-Spider/e2636cffa273608d30c806fa3fcb57fe25202f68/` |
| `FIAT-500` | `1d25ab15a1dc4507e32daee02f443f0d09a139ab` | signalsets/v3/default.json=19902; generations.yaml=3880; README.md=1820; LICENSE=20145 | 45747 | `https://raw.githubusercontent.com/OBDb/FIAT-500/1d25ab15a1dc4507e32daee02f443f0d09a139ab/` |
| `FIAT-500X` | `5fcef2ca110d9dc230772fa0874fbbf95177d88a` | signalsets/v3/default.json=20851; generations.yaml=2798; README.md=1823; LICENSE=20145 | 45617 | `https://raw.githubusercontent.com/OBDb/FIAT-500X/5fcef2ca110d9dc230772fa0874fbbf95177d88a/` |
| `FIAT-500e` | `d3c008524b31dde009ffad20bab160c8894f1c8c` | signalsets/v3/default.json=55182; generations.yaml=2773; README.md=1823; LICENSE=20145 | 79923 | `https://raw.githubusercontent.com/OBDb/FIAT-500e/d3c008524b31dde009ffad20bab160c8894f1c8c/` |
| `FIAT-Bravo` | `cefb82917835f741cd98083439ae5d0939e5ef0a` | signalsets/v3/default.json=8360; generations.yaml=388; README.md=1826; LICENSE=20145 | 30719 | `https://raw.githubusercontent.com/OBDb/FIAT-Bravo/cefb82917835f741cd98083439ae5d0939e5ef0a/` |
| `FIAT-Doblo` | `349301a5db6b08cef6d5ab28ab1e95153ee1ab08` | signalsets/v3/default.json=381; generations.yaml=750; README.md=1827; LICENSE=20145 | 23103 | `https://raw.githubusercontent.com/OBDb/FIAT-Doblo/349301a5db6b08cef6d5ab28ab1e95153ee1ab08/` |
| `FIAT-Fastback` | `bd4f6bb564d63435e1040da1ec13cecbfc0a60eb` | signalsets/v3/default.json=8898; generations.yaml=1690; README.md=1835; LICENSE=20145 | 32568 | `https://raw.githubusercontent.com/OBDb/FIAT-Fastback/bd4f6bb564d63435e1040da1ec13cecbfc0a60eb/` |
| `FIAT-Panda` | `7cd4073ff73d80faf41ea7f7db7276ac9be4ce8e` | signalsets/v3/default.json=17122; generations.yaml=3830; README.md=1826; LICENSE=20145 | 42923 | `https://raw.githubusercontent.com/OBDb/FIAT-Panda/7cd4073ff73d80faf41ea7f7db7276ac9be4ce8e/` |
| `FIAT-Qubo` | `bfedf1763d5ae34a8a0274b616862babcf9852e3` | signalsets/v3/default.json=5708; generations.yaml=333; README.md=1823; LICENSE=20145 | 28009 | `https://raw.githubusercontent.com/OBDb/FIAT-Qubo/bfedf1763d5ae34a8a0274b616862babcf9852e3/` |
| `FIAT-Strada` | `c31b4f50648a50972d5d27095cab3bd1300e3462` | signalsets/v3/default.json=381; generations.yaml=375; README.md=1829; LICENSE=20145 | 22730 | `https://raw.githubusercontent.com/OBDb/FIAT-Strada/c31b4f50648a50972d5d27095cab3bd1300e3462/` |
| `Fiat` | `736a52ea98d37c1d85221e80baa8c89b4dc23a20` | signalsets/v3/default.json=420716; README.md=4126; LICENSE=20145 | 444987 | `https://raw.githubusercontent.com/OBDb/Fiat/736a52ea98d37c1d85221e80baa8c89b4dc23a20/` |
| `Fiat-Grande-Punto` | `47d0207a8fdceb94935814c30c72cab8537f07f5` | signalsets/v3/default.json=381; generations.yaml=3237; README.md=1847; LICENSE=20145 | 25610 | `https://raw.githubusercontent.com/OBDb/Fiat-Grande-Punto/47d0207a8fdceb94935814c30c72cab8537f07f5/` |
| `Fiat-Punto` | `46d4ec2b7f9079ee11b9302dbbc729762433e174` | signalsets/v3/default.json=381; generations.yaml=5061; README.md=1826; LICENSE=20145 | 27413 | `https://raw.githubusercontent.com/OBDb/Fiat-Punto/46d4ec2b7f9079ee11b9302dbbc729762433e174/` |
| `Jeep` | `f3a20f3cc2c8e90ec0bf4e32513ee07126745199` | signalsets/v3/default.json=419848; README.md=3772; LICENSE=20145 | 443765 | `https://raw.githubusercontent.com/OBDb/Jeep/f3a20f3cc2c8e90ec0bf4e32513ee07126745199/` |
| `Jeep-Avenger` | `8b859dfeffc36a8265c5e07cba42e3c93517a9b4` | signalsets/v3/default.json=129510; generations.yaml=1575; README.md=1832; LICENSE=20145 | 153062 | `https://raw.githubusercontent.com/OBDb/Jeep-Avenger/8b859dfeffc36a8265c5e07cba42e3c93517a9b4/` |
| `Jeep-Cherokee` | `530757a61c37c5c50f3493edc632e5f32cab7d6e` | signalsets/v3/default.json=32858; generations.yaml=5951; README.md=1835; LICENSE=20145 | 60789 | `https://raw.githubusercontent.com/OBDb/Jeep-Cherokee/530757a61c37c5c50f3493edc632e5f32cab7d6e/` |
| `Jeep-Commander` | `b75aeeac62dc338dd8b797ba42353efdb1b2cb45` | signalsets/v3/default.json=381; generations.yaml=4399; README.md=1838; LICENSE=20145 | 26763 | `https://raw.githubusercontent.com/OBDb/Jeep-Commander/b75aeeac62dc338dd8b797ba42353efdb1b2cb45/` |
| `Jeep-Compass` | `d327d1177dcaded118bf551adf6ebd5e1e8fa287` | signalsets/v3/default.json=64506; generations.yaml=4306; README.md=1832; LICENSE=20145 | 90789 | `https://raw.githubusercontent.com/OBDb/Jeep-Compass/d327d1177dcaded118bf551adf6ebd5e1e8fa287/` |
| `Jeep-Gladiator` | `63462827c29ec4664d65bcdd14a9d7d11d6d6628` | signalsets/v3/default.json=53240; generations.yaml=3470; README.md=1838; LICENSE=20145 | 78693 | `https://raw.githubusercontent.com/OBDb/Jeep-Gladiator/63462827c29ec4664d65bcdd14a9d7d11d6d6628/` |
| `Jeep-Grand-Cherokee` | `1176cd4b863edc2a9b1daf5ad67aacaf01e6e019` | signalsets/v3/default.json=70031; generations.yaml=6334; README.md=1853; LICENSE=20145 | 98363 | `https://raw.githubusercontent.com/OBDb/Jeep-Grand-Cherokee/1176cd4b863edc2a9b1daf5ad67aacaf01e6e019/` |
| `Jeep-Grand-Wagoneer` | `a95e66d34905651e51eff727e950f6dcc2c18b20` | signalsets/v3/default.json=14796; generations.yaml=413; README.md=1853; LICENSE=20145 | 37207 | `https://raw.githubusercontent.com/OBDb/Jeep-Grand-Wagoneer/a95e66d34905651e51eff727e950f6dcc2c18b20/` |
| `Jeep-Liberty` | `cc1ac8a5907a4c8d5082d857c30e187cc76aa536` | signalsets/v3/default.json=381; generations.yaml=2953; README.md=1832; LICENSE=20145 | 25311 | `https://raw.githubusercontent.com/OBDb/Jeep-Liberty/cc1ac8a5907a4c8d5082d857c30e187cc76aa536/` |
| `Jeep-Patriot` | `7bee181abc2c9afec7608ba7272a0d5dd00079c2` | signalsets/v3/default.json=35605; generations.yaml=1957; README.md=1832; LICENSE=20145 | 59539 | `https://raw.githubusercontent.com/OBDb/Jeep-Patriot/7bee181abc2c9afec7608ba7272a0d5dd00079c2/` |
| `Jeep-Renegade` | `a3a6f8cd39d8b207c8afcc4da0cb1cc2054561d8` | signalsets/v3/default.json=23249; generations.yaml=3726; README.md=1835; LICENSE=20145 | 48955 | `https://raw.githubusercontent.com/OBDb/Jeep-Renegade/a3a6f8cd39d8b207c8afcc4da0cb1cc2054561d8/` |
| `Jeep-Wagoneer` | `47b0a711885bb0edb7171f8f876554c8ce5d058d` | signalsets/v3/default.json=381; generations.yaml=5241; README.md=1835; LICENSE=20145 | 27602 | `https://raw.githubusercontent.com/OBDb/Jeep-Wagoneer/47b0a711885bb0edb7171f8f876554c8ce5d058d/` |
| `Jeep-Wagoneer-L` | `25696a1ee6beb2bad2e02f8620697ce120b8a7e5` | signalsets/v3/default.json=13206; generations.yaml=223; README.md=1841; LICENSE=20145 | 35415 | `https://raw.githubusercontent.com/OBDb/Jeep-Wagoneer-L/25696a1ee6beb2bad2e02f8620697ce120b8a7e5/` |
| `Jeep-Wrangler` | `75ade00f0e525999c39a052c64702f8955667902` | signalsets/v3/default.json=57753; generations.yaml=5150; README.md=4352; LICENSE=20145 | 87400 | `https://raw.githubusercontent.com/OBDb/Jeep-Wrangler/75ade00f0e525999c39a052c64702f8955667902/` |
| `Jeep-Wrangler-4xe` | `545785e2035866247b3054f95e0701005e1e85a0` | signalsets/v3/default.json=36793; generations.yaml=2118; README.md=1841; LICENSE=20145 | 60897 | `https://raw.githubusercontent.com/OBDb/Jeep-Wrangler-4xe/545785e2035866247b3054f95e0701005e1e85a0/` |
| `Jeep-Wrangler-JK` | `e4aeacc9b450a4d18966b7b131b4d6a5d8b99b0f` | signalsets/v3/default.json=31096; generations.yaml=3880; README.md=1844; LICENSE=20145 | 56965 | `https://raw.githubusercontent.com/OBDb/Jeep-Wrangler-JK/e4aeacc9b450a4d18966b7b131b4d6a5d8b99b0f/` |
| `Maserati` | `6ca55bc8c1002db3ffc658f113887a011f8e6f6c` | signalsets/v3/default.json=426840; README.md=4229; LICENSE=20145 | 451214 | `https://raw.githubusercontent.com/OBDb/Maserati/6ca55bc8c1002db3ffc658f113887a011f8e6f6c/` |
| `Maserati-Ghibli` | `6f51290c2cf57e116449fa4f8f31c9f93cd5ba3e` | signalsets/v3/default.json=3861; generations.yaml=377; README.md=1841; LICENSE=20145 | 26224 | `https://raw.githubusercontent.com/OBDb/Maserati-Ghibli/6f51290c2cf57e116449fa4f8f31c9f93cd5ba3e/` |
| `Maserati-Levante` | `b43ce26306a5484eda663c68cbcd569629a4cc65` | signalsets/v3/default.json=381; generations.yaml=3632; README.md=1844; LICENSE=20145 | 26002 | `https://raw.githubusercontent.com/OBDb/Maserati-Levante/b43ce26306a5484eda663c68cbcd569629a4cc65/` |
| `Peugeot` | `8c02efdf551ec13b9fa4b3ad85f6b148e09f5a90` | signalsets/v3/default.json=424975; README.md=3800; LICENSE=20145 | 448920 | `https://raw.githubusercontent.com/OBDb/Peugeot/8c02efdf551ec13b9fa4b3ad85f6b148e09f5a90/` |
| `Peugeot-107` | `56b1405bf7fc54ee8196a7e4bf702aa75bbf14c6` | signalsets/v3/default.json=69975; generations.yaml=1780; README.md=1829; LICENSE=20145 | 93729 | `https://raw.githubusercontent.com/OBDb/Peugeot-107/56b1405bf7fc54ee8196a7e4bf702aa75bbf14c6/` |
| `Peugeot-108` | `d0978b8b3dce408c6ecd37e5b51c813d13761ac4` | signalsets/v3/default.json=381; generations.yaml=336; README.md=1829; LICENSE=20145 | 22691 | `https://raw.githubusercontent.com/OBDb/Peugeot-108/d0978b8b3dce408c6ecd37e5b51c813d13761ac4/` |
| `Peugeot-2008` | `683dbedb7a050e32e4fdbbd63bf1f2a413cea215` | signalsets/v3/default.json=153097; generations.yaml=3730; README.md=1832; LICENSE=20145 | 178804 | `https://raw.githubusercontent.com/OBDb/Peugeot-2008/683dbedb7a050e32e4fdbbd63bf1f2a413cea215/` |
| `Peugeot-205` | `f0e29541e76124ab896896449f83f03fe854b594` | signalsets/v3/default.json=381; generations.yaml=2890; README.md=1829; LICENSE=20145 | 25245 | `https://raw.githubusercontent.com/OBDb/Peugeot-205/f0e29541e76124ab896896449f83f03fe854b594/` |
| `Peugeot-206` | `e313758e21f5f620473f62d6d464e4bd012a0881` | signalsets/v3/default.json=381; generations.yaml=2180; README.md=1829; LICENSE=20145 | 24535 | `https://raw.githubusercontent.com/OBDb/Peugeot-206/e313758e21f5f620473f62d6d464e4bd012a0881/` |
| `Peugeot-207` | `f4a816b1f57fdb7f161db9604976ea542c14cedb` | signalsets/v3/default.json=86287; generations.yaml=2524; README.md=1829; LICENSE=20145 | 110785 | `https://raw.githubusercontent.com/OBDb/Peugeot-207/f4a816b1f57fdb7f161db9604976ea542c14cedb/` |
| `Peugeot-208` | `ff6314c97c32f4f8e405aee710c0f4ea070f948c` | signalsets/v3/default.json=84596; generations.yaml=3327; README.md=3376; LICENSE=20145 | 111444 | `https://raw.githubusercontent.com/OBDb/Peugeot-208/ff6314c97c32f4f8e405aee710c0f4ea070f948c/` |
| `Peugeot-3008` | `0203ad94e792e0a74186ee48237099849bb75491` | signalsets/v3/default.json=152154; generations.yaml=5152; README.md=1832; LICENSE=20145 | 179283 | `https://raw.githubusercontent.com/OBDb/Peugeot-3008/0203ad94e792e0a74186ee48237099849bb75491/` |
| `Peugeot-307` | `6e3eac8ad0854b24db7708c1ab923b64913fe707` | signalsets/v3/default.json=381; generations.yaml=2869; README.md=1829; LICENSE=20145 | 25224 | `https://raw.githubusercontent.com/OBDb/Peugeot-307/6e3eac8ad0854b24db7708c1ab923b64913fe707/` |
| `Peugeot-308` | `a990a05940118012a00f66890ab820c30811305b` | signalsets/v3/default.json=147993; generations.yaml=5983; README.md=1829; LICENSE=20145 | 175950 | `https://raw.githubusercontent.com/OBDb/Peugeot-308/a990a05940118012a00f66890ab820c30811305b/` |
| `Peugeot-308-Hybrid` | `872328354bb63b67b8e599b08ef0a22dd8ce65a5` | signalsets/v3/default.json=381; generations.yaml=2125; README.md=1850; LICENSE=20145 | 24501 | `https://raw.githubusercontent.com/OBDb/Peugeot-308-Hybrid/872328354bb63b67b8e599b08ef0a22dd8ce65a5/` |
| `Peugeot-407` | `9388a43cb79b33114e27dc08d7e9f14a8cbb20e1` | signalsets/v3/default.json=381; generations.yaml=1752; README.md=1829; LICENSE=20145 | 24107 | `https://raw.githubusercontent.com/OBDb/Peugeot-407/9388a43cb79b33114e27dc08d7e9f14a8cbb20e1/` |
| `Peugeot-408` | `1a79e79878aa107c8c9aad8d5078ae72e670cc99` | signalsets/v3/default.json=81688; generations.yaml=449; README.md=1829; LICENSE=20145 | 104111 | `https://raw.githubusercontent.com/OBDb/Peugeot-408/1a79e79878aa107c8c9aad8d5078ae72e670cc99/` |
| `Peugeot-5008` | `4741de99ab1ed94f1521a2522ff82d0787d27ced` | signalsets/v3/default.json=127464; generations.yaml=569; README.md=1832; LICENSE=20145 | 150010 | `https://raw.githubusercontent.com/OBDb/Peugeot-5008/4741de99ab1ed94f1521a2522ff82d0787d27ced/` |
| `Peugeot-505` | `2bc3defc185722faf7b245043966b3ea74d0ca99` | signalsets/v3/default.json=381; generations.yaml=2717; README.md=1829; LICENSE=20145 | 25072 | `https://raw.githubusercontent.com/OBDb/Peugeot-505/2bc3defc185722faf7b245043966b3ea74d0ca99/` |
| `Peugeot-508` | `4c6b18898b57edebc710b70605d1198910840fd3` | signalsets/v3/default.json=109659; generations.yaml=3797; README.md=1829; LICENSE=20145 | 135430 | `https://raw.githubusercontent.com/OBDb/Peugeot-508/4c6b18898b57edebc710b70605d1198910840fd3/` |
| `Peugeot-Boxer` | `acad5779deba40d3584e78a59725af8d152ed5b6` | signalsets/v3/default.json=381; generations.yaml=470; README.md=1835; LICENSE=20145 | 22831 | `https://raw.githubusercontent.com/OBDb/Peugeot-Boxer/acad5779deba40d3584e78a59725af8d152ed5b6/` |
| `Peugeot-Expert` | `976f182438843de7062dbb58e72523323f50c121` | signalsets/v3/default.json=381; generations.yaml=4933; README.md=1838; LICENSE=20145 | 27297 | `https://raw.githubusercontent.com/OBDb/Peugeot-Expert/976f182438843de7062dbb58e72523323f50c121/` |
| `Peugeot-Partner` | `cc846ad326ea197604ae2a98a8bcb143eb1018ce` | signalsets/v3/default.json=82546; generations.yaml=419; README.md=1841; LICENSE=20145 | 104951 | `https://raw.githubusercontent.com/OBDb/Peugeot-Partner/cc846ad326ea197604ae2a98a8bcb143eb1018ce/` |
| `Peugeot-RCZ` | `8441223061b52122fa7260195e10a961dfd4997f` | signalsets/v3/default.json=81402; generations.yaml=249; README.md=1829; LICENSE=20145 | 103625 | `https://raw.githubusercontent.com/OBDb/Peugeot-RCZ/8441223061b52122fa7260195e10a961dfd4997f/` |
| `Peugeot-e-208` | `965a8b58030c87d88d6d7fc8e9d6970c4f077c51` | signalsets/v3/default.json=56631; generations.yaml=3320; README.md=1835; LICENSE=20145 | 81931 | `https://raw.githubusercontent.com/OBDb/Peugeot-e-208/965a8b58030c87d88d6d7fc8e9d6970c4f077c51/` |
| `Ram` | `6073a9845aaa45d2d219dec9a61c3f6ce68a7cba` | signalsets/v3/default.json=419332; README.md=3113; LICENSE=20145 | 442590 | `https://raw.githubusercontent.com/OBDb/Ram/6073a9845aaa45d2d219dec9a61c3f6ce68a7cba/` |
| `Ram-1500` | `18235906e7c84755075175e480a4ccdd0d4a66b9` | signalsets/v3/default.json=48850; generations.yaml=4848; README.md=1820; LICENSE=20145 | 75663 | `https://raw.githubusercontent.com/OBDb/Ram-1500/18235906e7c84755075175e480a4ccdd0d4a66b9/` |
| `Ram-1500-Classic` | `fab2d7871ca357ca96fa1806f2ae7737fad5251b` | signalsets/v3/default.json=28805; generations.yaml=254; README.md=1844; LICENSE=20145 | 51048 | `https://raw.githubusercontent.com/OBDb/Ram-1500-Classic/fab2d7871ca357ca96fa1806f2ae7737fad5251b/` |
| `Ram-2500` | `96c5dc11d4d5657e4d63f88f7df1ff7f17038d8c` | signalsets/v3/default.json=92013; generations.yaml=3405; README.md=1820; LICENSE=20145 | 117383 | `https://raw.githubusercontent.com/OBDb/Ram-2500/96c5dc11d4d5657e4d63f88f7df1ff7f17038d8c/` |
| `Ram-3500` | `7e583157e61d2c648528a635d4c61bbd962b7ea5` | signalsets/v3/default.json=85894; generations.yaml=3733; README.md=1820; LICENSE=20145 | 111592 | `https://raw.githubusercontent.com/OBDb/Ram-3500/7e583157e61d2c648528a635d4c61bbd962b7ea5/` |
| `Ram-ProMaster-Cargo-Van` | `4e51acd1e351d571135b3a1a92c05404ecf0243a` | signalsets/v3/default.json=15570; generations.yaml=292; README.md=1865; LICENSE=20145 | 37872 | `https://raw.githubusercontent.com/OBDb/Ram-ProMaster-Cargo-Van/4e51acd1e351d571135b3a1a92c05404ecf0243a/` |
| `Ram-ProMaster-Window-Van` | `bf4556516503589f51cb246db6881f2b87c471a6` | signalsets/v3/default.json=10909; generations.yaml=273; README.md=1868; LICENSE=20145 | 33195 | `https://raw.githubusercontent.com/OBDb/Ram-ProMaster-Window-Van/bf4556516503589f51cb246db6881f2b87c471a6/` |
| `Vauxhall-Astra` | `66ca1336ac9bb2665139a88fae19b9573b398d32` | signalsets/v3/default.json=381; generations.yaml=8422; README.md=2113; LICENSE=20145 | 31061 | `https://raw.githubusercontent.com/OBDb/Vauxhall-Astra/66ca1336ac9bb2665139a88fae19b9573b398d32/` |
| `Vauxhall-Mokka-e` | `46a9060ee5ee67d735d823eb477821eb7061fd85` | signalsets/v3/default.json=381; generations.yaml=2693; README.md=1844; LICENSE=20145 | 25063 | `https://raw.githubusercontent.com/OBDb/Vauxhall-Mokka-e/46a9060ee5ee67d735d823eb477821eb7061fd85/` |
| `VauxhallOpel` | `4cec7bd171543a4c914f454f6668e9cf8ae1675b` | signalsets/v3/default.json=433828; README.md=3342; LICENSE=20145 | 457315 | `https://raw.githubusercontent.com/OBDb/VauxhallOpel/4cec7bd171543a4c914f454f6668e9cf8ae1675b/` |
| `VauxhallOpel-Ampera` | `d02d8873c98a95902f6542ccccf87d62aa0de590` | signalsets/v3/default.json=381; generations.yaml=4363; README.md=1856; LICENSE=20145 | 26745 | `https://raw.githubusercontent.com/OBDb/VauxhallOpel-Ampera/d02d8873c98a95902f6542ccccf87d62aa0de590/` |
| `VauxhallOpel-Astra` | `8e1eb37a613ee0baef087b463dfd4e3e6777a202` | signalsets/v3/default.json=381; generations.yaml=8327; README.md=1839; LICENSE=20145 | 30692 | `https://raw.githubusercontent.com/OBDb/VauxhallOpel-Astra/8e1eb37a613ee0baef087b463dfd4e3e6777a202/` |
| `VauxhallOpel-Corsa-e` | `75a3a9b3e473b0af56bafd732ac4b3f607deb267` | signalsets/v3/default.json=134002; generations.yaml=3212; README.md=1859; LICENSE=20145 | 159218 | `https://raw.githubusercontent.com/OBDb/VauxhallOpel-Corsa-e/75a3a9b3e473b0af56bafd732ac4b3f607deb267/` |
| `VauxhallOpel-Crossland` | `bef4ec52936111e8691c8e3fe4bff8d9ca0a8f78` | signalsets/v3/default.json=381; generations.yaml=4017; README.md=1865; LICENSE=20145 | 26408 | `https://raw.githubusercontent.com/OBDb/VauxhallOpel-Crossland/bef4ec52936111e8691c8e3fe4bff8d9ca0a8f78/` |
| `VauxhallOpel-Grandland-X` | `4d9408963adef1660b41f4904519fc5da870842e` | signalsets/v3/default.json=381; generations.yaml=5299; README.md=1857; LICENSE=20145 | 27682 | `https://raw.githubusercontent.com/OBDb/VauxhallOpel-Grandland-X/4d9408963adef1660b41f4904519fc5da870842e/` |
| `VauxhallOpel-Insignia` | `386d0414dcfb90191cee59522042bc9bb5d846b8` | signalsets/v3/default.json=381; generations.yaml=4644; README.md=1862; LICENSE=20145 | 27032 | `https://raw.githubusercontent.com/OBDb/VauxhallOpel-Insignia/386d0414dcfb90191cee59522042bc9bb5d846b8/` |
| `VauxhallOpel-Mokka` | `8a3ba48059939fe7e4baaa1959ade05e9da05a58` | signalsets/v3/default.json=135408; generations.yaml=4275; README.md=1853; LICENSE=20145 | 161681 | `https://raw.githubusercontent.com/OBDb/VauxhallOpel-Mokka/8a3ba48059939fe7e4baaa1959ade05e9da05a58/` |
| `VauxhallOpel-Zafira-B` | `36d9e3f570628cc18aa26f76e0f2bbf80b45518c` | signalsets/v3/default.json=381; generations.yaml=2178; README.md=1848; LICENSE=20145 | 24552 | `https://raw.githubusercontent.com/OBDb/VauxhallOpel-Zafira-B/36d9e3f570628cc18aa26f76e0f2bbf80b45518c/` |


---

## 3. Entegrasyon: `oem_stellantis.rs` API

Dosya: `crates/openlaunch-core/src/oem_stellantis.rs` (yalnız std + crate içi modüller;
harici crate yok).

```rust
pub enum StellantisTier { A, B }                 // as_str() -> "A" | "B"
pub struct StellantisModel {
    pub id, brand, model, years, platform: &'static str,
    pub tier: StellantisTier,
}
pub static STELLANTIS_MODELS: &[StellantisModel];  // 50 kayıt (30 A + 20 B), 13 marka, ilk-görülme sırası

pub fn tier_a_models() -> Vec<&'static StellantisModel>;
pub fn tier_b_models() -> Vec<&'static StellantisModel>;
pub fn models_by_brand(brand: &str) -> Vec<&'static StellantisModel>; // case-insensitive, trim
pub fn model_by_id(id: &str) -> Option<&'static StellantisModel>;     // case-insensitive, trim

pub struct StellantisSources {
    pub root: String,
    pub dbc_files: usize,       // keşfedilen *.dbc (uzantı case-insensitive)
    pub dbc_messages: usize,    // parse olan DBC'lerdeki BO_ toplamı
    pub dbc_signals: usize,     // parse olan DBC'lerdeki SG_ toplamı
    pub caruspex_files: usize,  // 'caruspex' bileşeni altındaki DBC-dışı dosyalar
    pub obdb_repos: usize,      // 'obdb' bileşeni altındaki default.json sayısı (repo başına 1)
    pub obdb_commands: usize,   // parse olan OBDb signalset komutları
    pub obdb_signals: usize,    // parse olan OBDb signalset sinyalleri
    pub dtc_files: usize,       // 'dtc' bileşeni altındaki *.json dosyaları
    pub other_files: usize,     // kalan her şey
}
impl StellantisSources { pub fn to_json(&self) -> Json; } // 10 alan, struct sırasıyla

pub fn scan_stellantis_dir(dir: &str) -> Result<StellantisSources>;
pub fn stellantis_report_json(sources: Option<&StellantisSources>) -> Json;
pub fn stellantis_dtc_lookup(auto9: &Auto9Db, code: &str) -> Vec<(String, String)>;
```

Davranış notları:

- `scan_stellantis_dir`: özyinelemeli `std::fs::read_dir` (yollar sıralı → deterministik);
  sembolik dosyalar izlenir, sembolik dizinler döngü önlemek için izlenmez. Eksik/ dosya
  olan `dir` → `Err(Error::Io(...))`. Boş dizin tüm sayaçlar 0 ile `Ok`.
  - `*.dbc` (case-insensitive): `dbc_files += 1`; dosya UTF-8 (geçersizse lossy UTF-8)
    okunur, `DbcDatabase::parse` başarılıysa mesaj/sinyal toplamları eklenir; bozuk veya
    okunamayan dosya hata vermez, yalnız sayılmaz.
  - `caruspex` bileşeni altındaki DBC-dışı her dosya: `caruspex_files += 1` (lisans/
    ATTRIBUTION dahil).
  - `obdb` bileşeni altında dosya adı `default.json` (case-insensitive): `obdb_repos += 1`
    (her repo 1); `ObdbFile::parse` başarılıysa komut/sinyal sayıları eklenir; bozuk dosya
    repo sayılır, 0 komut/sinyal ekler.
  - `dtc` bileşeni altındaki `*.json` (case-insensitive): `dtc_files += 1` (içerik parse
    edilmez; formatlar farklı: kierandrewett düz `kod→açıklama`, PyPSADiag
    `kod→{name}`, lisans dosyası JSON değil).
  - Kalan her dosya: `other_files += 1`.
- `stellantis_report_json(None)`: `models_total` (50), `tier_a_total` (30),
  `tier_b_total` (20), `brands` (13 nesne: `brand, models, tier_a, tier_b`; ilk görülme
  sırası), `models` (50 nesne: `id, brand, model, years, platform, tier`).
  `Some(&sources)` → `"sources": sources.to_json()` eklenir. `json::stringify` tekrarlı
  çağrıda aynıdır.
- `stellantis_dtc_lookup`: `STELLANTIS_MODELS` marka sırası üzerinden
  `automotive9::brand_manufacturers(model.brand)` çağrılır → `fiat`: `Fiat, AlfaRomeo,
  Chrysler`; `alfa-romeo`: `AlfaRomeo`; `jeep/chrysler/dodge/ram`: `Chrysler`; `opel/
  vauxhall`: `GM`; `lancia/maserati/peugeot/citroen/ds`: eşleme yok. `Auto9Db::lookup_named`
  trim/quote/uppercase normalizasyonu yapar; `(üretici, açıklama)` çiftleri ilk-görülme
  sırasında tekilleştirilir. Bilinmeyen kod / yalnız başka üreticide olan kod → boş `Vec`.
  `P1172` için gerçek veri sonucu: `Fiat`, `AlfaRomeo`, `Chrysler`, `GM` (4 kayıt; Alfa
  açıklaması `Long trem fuel trim - at idle`); `P1000` yalnız `Chrysler`.
- CLI bağlama önerisi (ana ajan `main.rs`'de yapar): ör. `stellantis-models` /
  `stellantis-report [--stellantis-dir data/stellantis]` komutu
  `stellantis_report_json(Some(&scan_stellantis_dir(dir)?))` + Automotive-9 sayıları
  (`Fiat=246, AlfaRomeo=29, Chrysler=665, GM=5.323`) ile; DTC komutunda
  `stellantis-dtc <code> [auto9_dir]` → `stellantis_dtc_lookup(&auto9, code)`. Bu iş
  paketinde `main.rs`/`lib.rs`/paylaşılan dosyalar değiştirilmedi; `lib.rs` zaten
  `pub mod oem_stellantis;` içeriyor.

---

## 4. Eksikler (gap list) ve entegrasyon uyarıları

### 4.1 Kritik içerik eksikleri

1. **ECU tanım dosyaları (ddt4all/ODX) yok:** Fiat, Alfa Romeo, Lancia, Jeep, Peugeot,
   Citroën, DS, Opel, Vauxhall için ddt4all uyumlu ECU JSON/XML, coding/adaptation,
   DID/routine/actuator tanımı **0**; `data/ddt4all/` içinde bu grup için proje yok.
   İkinci turda bulunan üçüncü taraf adaylar (henüz OpenLaunch formatına dönüştürülmedi):
   - `data/stellantis/psa-ecu/pypsadiag/json/**` — 53 PSA ECU JSON'u (1.073 zone, 3.687
     alan/parametre, tx/rx ID, `keys` alanı; GPL-2.0; PyPSADiag formatı). `oem_stellantis`
     bunları `parse_psa_ecu_json`/`psa_ecu_summaries` ile parse eder (meta veri özeti:
     protokol, tx/rx, anahtarlar, zone/alan sayısı; CAN isteği/DID/rutin üretmez, guided
     sim'e bağlamaz); ddt4all/ODX değildir.
   - `data/stellantis/fca-ecu/pacifica-obd/pacifica.json` — 2021 Chrysler Pacifica (RU)
     için 48 modül, 35 DID grubu (rutin/DID listeleri), 1 adaptation, 4.000 `dtc_text`,
     3 `seed_key` notu; ABD modeli, Türkiye öncelikli değil, MIT.
   - `data/stellantis/ev-ecu/esco-ev-obd/stellantis-ecmp.json` — e-CMP EV veri seti
     (11 ECU, canlı/SOH gauge; CC-BY-4.0); `battery.rs`/`obdb.rs` ile birleştirilmedi.
2. **ODX/PDX yok:** `extension:odx fiat` = 0, `extension:odx peugeot` = 0,
   `extension:pdx fiat` = 0; `extension:pdx peugeot` rate limit nedeniyle tamamlanamadı.
   PSA AEE2010/EMP2/CMP ve FCA Giorgio/Small Wide için ODX/PDX DiagLayer paketi yok.
3. **DTC sözlükleri sınırlı:** Automotive-9 yalnız `Fiat` (246), `AlfaRomeo` (29),
   `Chrysler` (665; Jeep/Dodge/RAM için tek sözlük), `GM` (5.323; Opel/Vauxhall) içeriyor;
   **Peugeot, Citroën, DS, Lancia, Maserati için Automotive-9 dosyası yok** ve Türkçe
   karşılıklar yalnız generic OBDex 9.533 içinde. Aday DTC JSON'ları (Auto9Db formatında
   değil): PyPSADiag 29 dosya / **10.052** kod (PSA ECU bazlı, İngilizce), kierandrewett 8
   dosya / **2.392** kod (Fiat 100 + Alfa 23 İtalyanca; Chrysler/Dodge/Jeep/Peugeot/Citroën/
   Opel İngilizce), Pacifica `dtc_text` **4.000** giriş. Bunlar `dtc_files=37` olarak
   sayılıyor ama `Auto9Db`/`stellantis_dtc_lookup` tarafından okunmuyor.
4. **DID/routine/actuator/seed-key entegrasyonu:** Mevcut PSA seed-key dönüşümü + 139
   entry tablo (`seedkey.rs`/`psa_keys.inc`) dışında Stellantis'e özel DID/routine/
   actuator kataloğu, ECU seviyesinde seed-key/level tablosu ve simülatör akışı yok.
   21 guided + 10 actuation rayı generic; Stellantis `ImportedTransport` ECU dosyası
   olmadığı için Stellantis guided sim testi 0/30 Tier A. PyPSADiag `keys`/zone verisi
   meta veri olarak parse edilir (53 dosya/1.073 zone/3.687 alan/81 anahtar; CAN ID,
   DID, rutin veya simülasyon akışı üretilmez); Pacifica DID/seed_key notları entegre
   edilmedi.
5. **Model/veri kapsamı boşlukları (Tier A):** OBDb 111 reposu birçok modeli kapsıyor ama
   Türkiye öncelikli bazı ailelerin model-seviyesi signalset'i yok (ör. Fiat Egea/Tipo,
   Linea, Fiorino; Peugeot 301; Citroën C-Elysée/C5; Opel Corsa ICE; Lancia hiç yok; DS 3
   yok) — 43 OBDb reposu zaten boş `default.json` (381 B). Opendbc DBC'leri sadece 9 dosya
   ve Türkiye modellerinin çoğu için DBC yok. Caruspex 5 ECU + 5 PID CSV'si sınırlı.
6. **Gerçek araç doğrulaması yok:** Fiziksel adaptör/araç testi `BLOCKED-HARDWARE`;
   indirilen hiçbir veri gerçek araçta OpenLaunch ile doğrulanmadı. Ayrıca `vcan0`
   replay için Stellantis CAN/ISO-TP trace/log dosyası indirilmedi (Pacifica repo'sunda
   yakalanmış log yok; yalnız doküman/test fixture'ları var).
7. **Gelecek importer işleri (bu paketin dışında):** PyPSADiag ECU JSON (metadata parser tamam; zone→DID/telecoding/rutin dönüşümü ve DTC JSON → iç şema açık),
   Pacifica `pacifica.json` → UDS DID/rutin kataloğu, Esco e-CMP → batarya/health, OBDb
   boş olmayan 68 reposun `live-obdb`/`obdb` akışına bağlanması, DTC JSON'larının
   Auto9Db'ye normalize edilmesi (lisans uyumu: GPL-2.0 veri, CC-BY-SA-4.0 atıf, MIT).

### 4.2 Kullanıcı deep-search prompt'u (PLAN §10.7)

```text
Amaç: OpenLaunch-TR (kişisel, ticari olmayan diyagnostik platform) için OEM veri
derinliğini artırmak. Aşağıdaki marka/model/ECU/veri eksiklerini deep search ile
internette ara ve bulduğun kaynakların URL'lerini, dosya türlerini ve içerik
özetlerini (mümkünse indirilebilir ham dosya/bağlantı) döndür.

Marka grubu: Fiat / Stellantis (Fiat, Alfa Romeo, Lancia, Jeep, Chrysler, Dodge, RAM,
Maserati, Peugeot, Citroën, DS, Opel, Vauxhall) — WP4 marka #3.
Öncelikli modeller (Tier A): Fiat Egea/Tipo (2015–2025), Linea (2007–2018), Punto
(2005–2018), Doblò (2000–2025), Fiorino (2007–2025), 500/Panda (2007–2025); Alfa
Giulietta/Giulia/Stelvio/Tonale (2010–2025); Peugeot 206/207/208/301/308/2008/3008/5008/
Partner/Rifter (1998–2025); Citroën C3/C4/C5/C-Elysée/Berlingo (2001–2025); Jeep
Renegade/Compass (2007–2025); Opel Corsa/Astra/Insignia/Mokka (2004–2025).
Tier B (yeni EV/niş): Fiat 600e, Alfa Junior, Lancia Ypsilon, Jeep Avenger, Peugeot
e-208/e-2008, Citroën ë-C3/ë-C4, DS 3/DS 7, Opel Corsa-e/Mokka-e, Maserati Grecale/Ghibli.

Elimizde olanlar (data/stellantis, 555 dosya / 15,1 MB):
- opendbc 9 DBC (273 mesaj/1.200 sinyal): chrysler_cusw, chrysler_pacifica_2017_hybrid(_private_fusion),
  fca_giorgio, _stellantis_common, chrysler_ram_dt/hd, psa_aee2010_r3, opel_omega_2001.
- OBDb 111 repo (16.774 komut/28.581 sinyal; 43'ü boş) — signalsets/v3/default.json +
  generations.yaml + README + LICENSE (CC-BY-SA-4.0).
- Caruspex 5 ECU + 5 PID CSV (Fiat/PSA/Opel/Chrysler/Maserati/Alfa/RAM/e-CMP).
- DTC: kierandrewett 8 marka JSON (2.392 kod), PyPSADiag 29 ECU DTC JSON (10.052 kod),
  Automotive-9 Fiat 246 / AlfaRomeo 29 / Chrysler 665 / GM 5.323, OBDex 9.533 generic.
- Aday ECU verisi: PyPSADiag 53 PSA ECU JSON (1.073 zone), Pacifica 2021 (48 modül,
  35 DID grubu, 4.000 DTC metni), Esco e-CMP (11 ECU); PSA seed-key 139 entry (mevcut).

Aranan eksikler:
1. ddt4all uyumlu ECU JSON/XML (DID, request, routine, actuator, coding) — özellikle
   Fiat Egea/Tipo, Linea, Doblò, Fiorino, 500/Panda; Alfa Giulietta/Giulia/Stelvio/Tonale;
   Peugeot 208/301/308/2008/3008/5008/Partner/Rifter; Citroën C3/C4/C5/C-Elysée/Berlingo;
   Jeep Renegade/Compass; Opel Corsa/Astra/Insignia/Mokka; Lancia Ypsilon; Maserati.
2. ODX/PDX (DiagLayer/BaseVariant, DID/DTC/routine/actuator) — PSA AEE2010/AEE2004/EMP2/
   CMP, FCA Small Wide/Giorgio/US Wide, Opel GM Gamma/Delta/Epsilon II.
3. ECU bazlı DTC listeleri + Türkçe karşılıklar (Peugeot/Citroën/DS/Lancia/Maserati ve
   Fiat/Alfa/Jeep için genişletme).
4. DID/routine/actuator/seed-key tabloları ve güvenlik erişim akışları (BSI2010, BSI,
   BCM, INJ, ABS/ESP, VCU, cluster; e-CMP batarya/VCU).
5. Gerçek araçlardan CAN/ISO-TP/UDS log-trace'leri (simülatör/replay için) ve
   modele özel DBC/CAN matrisleri (Egea/Tipo, 208, Corsa, 301, C-Elysée öncelikli).

Aranacak kaynak türleri: GitHub/GitLab repoları ve arşivleri (PyPSADiag fork'ları,
ludwig-v/arduino-psa-diag türevleri, ddt4all çatalları, Fiat/PSA/Opel forum arşivleri),
ODX/PDX paketleri, servis dokümanları/parça numaraları, seed-key/zone/routine tanımları,
DTC veri tabanları (Diagbox/AutoData kaynaklı açık listeler).

Arama ipuçları: "ddt4all Fiat Egea", "ddt4all Tipo 356", "Fiat BSI ECU json", "Alfa
Giulia UDS DID", "Jeep Renegade BCM json", "PSA BSI2010 zones json", "DiagBox XML/JSON",
"Peugeot 301 BSI", "Citroen C-Elysee BSI", "Opel Corsa F BCM", "Stellantis ODX", "PSA
ODX PDX", "AEE2010 ODX", "Giorgio ODX", "CMP e-208 battery DID". Not: kapalı araçların
(MultiECUScan/FiatECUScan/DiagBox/AlfaOBD) kodu/ikilisi değil, açık veri/doküman aranıyor.
Ayrıca GitHub code search'te rate limit nedeniyle tamamlanamayan `extension:pdx peugeot`
ve `fiat dtc json in:path` sorguları tekrarlanmalı.

Beklenen çıktı formatı: her kaynak için URL + lisans + dosya türü + boyut + ilgili
model/ECU + indirilebilir dosya listesi; bulunamayanlar için "bulunamadı" notu. 100 MB
üzeri arşiv/repo yerine seçmeli dosya bağlantısı ver.
```

Durum işaretleri: ECU JSON/ODX/PDX/DTC genişletme ve eksik modeller
**`BLOCKED-USER-SEARCH`**; gerçek araç doğrulaması **`BLOCKED-HARDWARE`**.

---

## 5. Test kanıtı

Komutlar (worktree `/home/kemal/Desktop/wt-stellantis`):

```bash
export PATH="$HOME/.cargo/bin:$PATH"
cargo test --offline --locked -p openlaunch-core oem_stellantis -- --nocapture
cargo test --workspace --offline --locked
```

Hedefli test sonucu (5 test: katalog değişmezleri, fixture taraması, rapor
determinizmi, DTC lookup fixture, gerçek veri smoke):

```text
running 5 tests
test oem_stellantis::tests::stellantis_dtc_lookup_collects_group_manufacturers_and_dedupes ... ok
test oem_stellantis::tests::scan_stellantis_dir_aggregates_dbc_caruspex_obdb_dtc_and_other_files ... ok
test oem_stellantis::tests::catalog_has_unique_ids_valid_brands_and_tiers ... ok
test oem_stellantis::tests::stellantis_report_json_is_deterministic_and_carries_sources ... ok
oem_stellantis smoke: root=../../data/stellantis dbc_files=9 dbc_messages=273 dbc_signals=1200 caruspex_files=12 obdb_repos=111 obdb_commands=16774 obdb_signals=28581 dtc_files=37 other_files=386
oem_stellantis source: caruspex dbc_files=0 dbc_messages=0 dbc_signals=0 caruspex_files=12 obdb_repos=0 obdb_commands=0 obdb_signals=0 dtc_files=0 other_files=0
oem_stellantis source: dtc dbc_files=0 dbc_messages=0 dbc_signals=0 caruspex_files=0 obdb_repos=0 obdb_commands=0 obdb_signals=0 dtc_files=37 other_files=1
oem_stellantis source: ev-ecu dbc_files=0 dbc_messages=0 dbc_signals=0 caruspex_files=0 obdb_repos=0 obdb_commands=0 obdb_signals=0 dtc_files=0 other_files=3
oem_stellantis source: fca-ecu dbc_files=0 dbc_messages=0 dbc_signals=0 caruspex_files=0 obdb_repos=0 obdb_commands=0 obdb_signals=0 dtc_files=0 other_files=4
oem_stellantis source: obdb dbc_files=0 dbc_messages=0 dbc_signals=0 caruspex_files=0 obdb_repos=111 obdb_commands=16774 obdb_signals=28581 dtc_files=0 other_files=321
oem_stellantis source: opendbc dbc_files=9 dbc_messages=273 dbc_signals=1200 caruspex_files=0 obdb_repos=0 obdb_commands=0 obdb_signals=0 dtc_files=0 other_files=1
oem_stellantis source: psa-ecu dbc_files=0 dbc_messages=0 dbc_signals=0 caruspex_files=0 obdb_repos=0 obdb_commands=0 obdb_signals=0 dtc_files=0 other_files=56
oem_stellantis auto9: dir=../../data/automotive9 total=31268 manufacturers=10 Fiat=Some(246) AlfaRomeo=Some(29) Chrysler=Some(665) GM=Some(5323)
oem_stellantis sample: code=P1172 results=[("Fiat", "Mixture 1 stength (multiplicative); Self adaptive parameter TRA; Mixture 1 stength (multiplicative)"), ("AlfaRomeo", "Long trem fuel trim - at idle"), ("Chrysler", "System Too Rich - Banks 1 and 2 (Rich Fuel Fault); Rotor Control Fault"), ("GM", "Fuel Transfer Pump Flow Insufficient")]
test oem_stellantis::tests::real_data_stellantis_smoke ... ok
test result: ok. 5 passed; 0 failed; 0 ignored; 0 measured; 286 filtered out; finished in 0.96s
```

Not: smoke testi `data/stellantis` yoksa erken döner (CI'da veri yok); cwd paket
dizini olduğu için `data/stellantis` ve `../../data/stellantis` adaylarını dener.
`Real` fixture testleri `data/` olmadan sentetik geçici dizinlerle çalışır: 3 DBC
(2 geçerli + 1 bozuk; 4 mesaj/8 sinyal), 2 Caruspex dosyası, 3 OBDb repo (2 geçerli +
1 bozuk `default.json`; 3 komut/4 sinyal), 2 DTC JSON, 8 diğer dosya; boş dizin 0;
eksik/dosya yol `Err(Error::Io)`; DTC fixture'ı `P1172` → `Fiat + AlfaRomeo` (dedupe),
`P1173` → `Chrysler`, `p1700` → `GM`, BMW-only kod → boş.

Tam workspace testi:

```text
test result: ok. 32 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s   (openlaunch-cli)
test result: ok. 291 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 6.33s  (openlaunch-core; 286 mevcut + 5 yeni)
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s    (doc-tests)
```

Dokunulan dosyalar:

- `crates/openlaunch-core/src/oem_stellantis.rs` — placeholder yerine tam modül + 5 test.
- `docs/gaps_stellantis.md` — bu rapor (yeni).
- `data/stellantis/**` — lokal, gitignored **555 dosya / 15.103.645 B** (indirme ledger'ı §2).
- Paylaşılan dosyalar (`lib.rs`, `oem.rs`, `oem_renault.rs`, `oem_vag.rs`, `ddt4all_ecu.rs`,
  `dbc.rs`, `lbl.rs`, `main.rs`, `PLAN.md`, `README*`, `VEHICLE_COVERAGE.md`, `.github/*`)
  değiştirilmedi; `git add/commit/branch/push/merge` yapılmadı.

---

## 6. Sonraki marka

**#4 Ford / Mazda** (PLAN §10.3 öncelik 4; hedef ≥12 model ailesi: Ford Fiesta
(2002–2023), Focus Mk2–Mk4 (2004–2025), Mondeo (2007–2022), Kuga (2008–2025), Puma
(2019–2025), Courier/Connect/Transit/Tourneo/Ranger (2006–2025); Mazda Mazda 3/6/CX-5/
CX-30 (2004–2025)). Aday kaynaklar: `commaai/opendbc` (`ford_*`, `mazda_*` DBC'leri — bu
arama sırasında ağaçta görüldü, indirilmedi), OBDb org (Ford-* / Mazda-* repoları — 954
repo listesinde mevcut, bu iş paketinde indirilmedi), `SenseiIssei/Caruspex`
(`data/ecus/ford.csv`, `mazda.csv`, `data/pids/mazda-6e.csv`), Automotive-9 `Ford`
(mevcut `data/automotive9/Ford.json`), `kierandrewett/obd` (`ford.json`, `mazda.json`),
`HaulLogic/obd2-core`, FORScan/As-Built arşivleri. `data/ford/` bu iş paketinde
oluşturulmadı (paralel `wt-ford` çalışmasına bırakıldı).

## Ana ajan entegrasyonu (2026-12-24, main)

- Worktree branch `feat/stellantis` (`d5c9cc4`) -> `main` merge (`54e6b92`; `lib.rs` çakışması `oem_renault` + `oem_stellantis` + `oem_ford` + `oem_vag` birlikte çözüldü). Ana ajan CLI/MCP entegrasyonu: `oem-stellantis <stellantis_dir> [dtc <code> [auto9_dir]]` (`main.rs`), MCP whitelist'e `oem-stellantis` eklendi; CI fixture smoke satırları (`.github/workflows/ci.yml`).
- Ana dal gerçek smoke:
  - `oem-stellantis data/stellantis` -> `models_total=50` (30 Tier A + 20 Tier B; 13 marka); `sources`: 9 DBC → 273 mesaj / 1.200 sinyal, 12 Caruspex, 111 OBDb repo → 16.774 komut / 28.581 sinyal, 37 DTC JSON, 386 diğer (555 dosya / 14,40 MiB).
  - `oem-stellantis data/stellantis dtc P1172 data/automotive9` -> 4 kayıt (`Fiat`, `AlfaRomeo`, `Chrysler`, `GM`).
- Toplam ana dal testleri: **296 core + 34 CLI** yeşil (Renault 6 + VAG 5 + Ford 5 + Stellantis 5 modül testi + 2 parser + 4 CLI komut testi + mevcut testler).


## Ana ajan derinleştirmesi — PyPSADiag / PSA ECU JSON parser (2026-12-24)

- `oem_stellantis.rs`: `PsaEcuSummary` + `parse_psa_ecu_json(text)` + `psa_ecu_summaries(dir)`. Parse edilen alanlar: `name`, `protocol`, `tx_id`, `rx_id`, `key_type`, geçerli 4-hex `keys` (`****` gibi yer tutucular atlanır), `tabs`, `zones` (obje değerli zone girdileri), `fields` (zone içi alan objeleri [`name`/`byte`/`mask`/`type`/`bit`/`bits`] + `params` dizi elemanları), `coding`/`errors` (bool veya "true" metni), `has_dtc_lookup`.
- `StellantisSources` yeni sayaçlar: `psa_ecu_files`, `psa_ecu_parsed`, `psa_ecu_keys`, `psa_ecu_zones`, `psa_ecu_fields`; `to_json()` 15 alan.
- CLI: `oem-stellantis <dir> psa-ecu` → `{mode:"psa-ecu", count, keys, zones, fields, protocols:[{protocol, files}], files:[PsaEcuSummary...]}` (protokoller alfabetik). `oem-stellantis <dir>` tarama modu yeni sayaçları `sources` içinde döndürür.
- Testler: `psa_ecu_json_parser_and_summaries` (özet alanları, eksik/bozuk alan toleransı, `[]`/`{}`/zones eksik hataları, `psa_ecu_summaries` sıralı dosya yolu + bozuk/destek dosyalarını atlama, tarama sayaçları); güncellenen tarama/rapor testleri; CLI testi `psa-ecu` modu + CI fixture smoke. `cargo test -p openlaunch-core oem_stellantis -- --nocapture` → 6 passed.
- Gerçek smoke:
  - `oem-stellantis data/stellantis` → `sources`: 9 DBC/273 mesaj/1.200 sinyal, 12 Caruspex, 111 OBDb repo/16.774 komut/28.581 sinyal, 37 DTC JSON, **54 psa_ecu_files → 53 parsed**, **81 keys**, **1.073 zones**, **3.687 fields**, 332 other (555 dosya).
  - `oem-stellantis data/stellantis psa-ecu` → `count=53`, `keys=81`, `zones=1073`, `fields=3687`, `protocols=[kwp_hab 9, kwp_is 1, uds 43]`; ilk kayıt `psa-ecu/pypsadiag/json/AAS/AAS_UDS_G5.json` (`AAS UDS G5`, uds, tx `75D`, rx `65D`, keys `D1F5`,`B6F0`, zones 1, fields 8).
- Sınır: bu bir metadata parser'ıdır; zone→DID/telecoding/rutin dönüşümü, CAN çerçevesi üretimi veya guided simülasyon entegrasyonu yapılmaz (`BLOCKED-USER-SEARCH`/iç şema işi olarak açık).


---

## 7. Son Deep-Search Bulguları ve Kalıcı Kaynaklar (2026-12-24)

- **Lokal (0 MB indirme, bağlanacak — `WP7`):**
  - `data/stellantis/dtc/` (38 dosya / 952 KB, PyPSADiag 29 ECU = 10.052 kod + `kierandrewett` 8 marka) ortak DTC okuyucuya bağlanacak.
  - `data/stellantis/psa-ecu/pypsadiag/` (53 ECU JSON / 1.073 zone + `keys`), `data/stellantis/fca-ecu/pacifica-obd/pacifica.json` (48 modül, 35 DID grubu, 4.000 DTC), `data/stellantis/ev-ecu/esco-ev-obd/stellantis-ecmp.json` (11 e-CMP ECU) ve `data/stellantis/caruspex/pids/` (`alfa-giulia-stelvio-*`, `fiat-e-doblo.csv`, `ram-promaster-2022.csv`, `stellantis-ecmp.csv`) parser/simülatöre bağlanacak.
- **Doğrulanmış yeni kaynaklar (indirilip `data/stellantis/` altına konuldu — `WP8`):**
  - `data/stellantis/stellantis-config-messer/` (`https://github.com/plagu-fin/stellantis-config-messer`, 1.7 MB, GPL-3.0): `zones.json` (960 KB), `bsi-mapped-params.json` (188 KB), `bsi-open-zones.json` (22 KB), `dtc.json` (236 KB).
  - `data/stellantis/arduino-psa-diag/` (`https://github.com/ludwig-v/arduino-psa-diag`, 3.5 MB, GPL-3.0): 382 `.md` dosyası (`actuators/*.md`, `dtc/*.md`) — UDS `22`/`2E`/`31`/`2F` komutları.
  - `data/stellantis/multiecuscan/supported_vehicles.json` (`https://www.multiecuscan.net/SupportedVehiclesList.aspx`, 452 KB): **520** Fiat/Alfa/Lancia/Jeep/Chrysler/Dodge/Suzuki araç + ECU + pin/kablo + PROXI/servis matrisi.
  - `data/stellantis/obdb/` altına ek `Fiat-500`, `Fiat-500e`, `Fiat-Panda`, `Opel-Corsa` OBDb signalsetleri + `data/ev/ovms-vehicles/vehicle/OVMS.V3/components/{vehicle_fiat500,vehicle_fiatedoblo}/` indirildi.
- **Kalıcı referans siteleri (`WP9`):** `https://www.multiecuscan.net/SupportedVehiclesList.aspx` (Fiat/Alfa/Jeep destek matrisi), `https://www.alfaobd.com`, `https://www.mittns.de` (PSA telecoding/zone rehberleri), `https://fcaproxitool.com` (FCA PROXI alignment), `https://www.fiatforum.com` (Fiat Tipo/Egea Uconnect CarPlay PROXI 157→160 byte prosedürü).
- **Kesin sınır (`BLOCKED-HARDWARE`):** Fiat Egea/Tipo/Doblo/Fiorino PROXI Alignment, DPF/enjektör rutinleri ve 2018+ FCA SGW kapalı akışları açık kaynakta yoktur; gerçek araçta `MultiECUScan`/`AlfaOBD` + OBD Y-splitter (veya SGW bypass) ile yakalanacaktır.
