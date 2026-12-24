# Renault / Dacia OEM Gap Raporu (WP4 Brand #1)

**Tarih:** 2026-12-24 · **Worktree:** `/home/kemal/Desktop/wt-renault` (`feat/renault`) · **Kaynak:** lokal `data/ddt4all/` + `data/renault/{obdb,caruspex,canze}/` + `crates/openlaunch-core/src/oem_renault.rs` gerçek test çıktıları.

## 0. Başlangıç → bitiş kapsamı

- **Başlangıç:** `crates/openlaunch-core/src/oem_renault.rs` tek satırlık placeholder idi (`//! Renault / Dacia OEM depth module ... — filled by feat/renault.`). Lokal `data/` hazırdı; yeni indirme yapılmadı, `data/ddt4all/.oem-index.cache.json` silinmedi/üzerine yazılmadı (test `cache_hit=true` ile okudu).
- **Bitiş:**
  - `crates/openlaunch-core/src/oem_renault.rs`: 78 model girdisi (23 Tier A + 55 Tier B) ile **149/149** Renault Grup + Dacia ddt4all proje kodunun tamamı tekil kapsandı; `model_coverage`, `verify_model`, `verify_tier_a`, `tier_a_report_json`, CanZE parser (`parse_canze_dir`) + DTC lookup (`canze_dtc_lookup`) ve 6 test (5 sentetik fixture + 1 opsiyonel real-data smoke) eklendi.
  - `docs/gaps_renault.md`: bu rapor.
- **Lokal `oem-stats` / katalog sayıları (real-data smoke ile doğrulandı):**
  - `projects_total=185` (1 `All` + 184 proje = **179 gerçek araç** + 5 eğitim/test); `manifest_entries=5673`, `ecus=5673`, `manifest_present=true`.
  - Renault/Dacia gerçek projeler: **149** = Renault Grubu **132** + Dacia **17**; diğerleri Nissan 20, Mercedes/Daimler 6, Lada 4 (toplam 179).
  - Manifest/ECU dosya bağlantısı: **135/149 (%92.2)** = Renault **121/132** + Dacia **14/17**; **14 unmatched** (aşağıda).
  - Rubrik (100 puan ağırlıklı): **genel %90.9**, Renault Grubu **%92.1**, Dacia **%88.8**. Formül: `50 taban (envanter 20 + entegrasyon 15 + OEM DTC 15) + 10 marka paketi + 35 × bağlı oran` (marka grubunda 25 eşleşme + 10 guided/sim); genel ortalamada marka paketi kapsaması 155/179 = 8.66 puan, bağlı oran 165/179. Örnek: Dacia `60 + 35×14/17 = 88.82 ≈ 88.8`; genel `20 + 25×165/179 + 10×155/179 + 15 + 15 + 10×165/179 = 90.92 ≈ 90.9`. Donanım olmadığı için gerçek araç aşaması 0/5 → **donanımsız tavan %95**.
- **Tier A doğrulama özeti:** 23/23 modelin `linked_files > 0`; `verify_tier_a(&catalog, 48)` → **23/23 `ok=true`** (hepsi `ImportedTransport` + `UdsClient` simülasyonunda live `0x22` ve routine `0x31` yanıtı üretti; hata yok). Rapor: `tier_a_total=23`, `tier_a_linked=23`, `tier_a_verified=23`, `tier_b_total=55`, `tier_b_unmatched=14`; `by_brand`: renault `tier_a=17, tier_b=47, linked_tier_a=17, verified_tier_a=17`, dacia `tier_a=6, tier_b=8, linked_tier_a=6, verified_tier_a=6`.

## 1. Tier A tablosu (23 aile — 55 proje kodu)

Yıllar PLAN.md §10.6'dan; `linked_files` = modelin proje kodlarına bağlı tekil ECU JSON sayısı (parantez içi = bağlı proje kodu / toplam kod); CAN/DoIP = `projects.json` `snat` / `DoIP` slot toplamı. Simülatör live = `0x22` DID okuma (yanıt `0x62`, ≥1 decode item); routine = `0x31` `Start` (yanıt `0x71`). Tüm satırlar gerçek `verify_tier_a(&catalog, 48)` çıktısındandır.

| # | Model (`id`) | Marka | Yıllar | Proje kodları | linked_files (proje) | CAN / DoIP | Simülatör live (dosya · istek · DID) | Simülatör routine (dosya · istek · ID) |
| ---: | :--- | :--- | :--- | :--- | ---: | ---: | :--- | :--- |
| 1 | Clio II (`renault-clio-ii`) | renault | 1998-2012 | `X65` | 65 (1) | 143 / 0 | `EMS3110_RD9_F10_V01_20110728T104445.json` · DataRead.DIDs supported in range [$EF01 - $EF20] · **0xEF00** | `ABS8_X06_X35_X65_X76_v3_20130424T153207.json` · StartRoutine - Hydraulic_test_ARD · **0x2004** |
| 2 | Clio III (`renault-clio-iii`) | renault | 2005-2014 | `X85` | 68 (1) | 143 / 0 | `BICA2A3_08_V12_20110202T134446.json` · DataRead.Battery level · **0xA501** | `ABS_X85_V3.0.json` · R-StartRBLI - BleedingProcedure Part1 · **0x0001** |
| 3 | Clio IV (`renault-clio-iv`) | renault | 2012-2019 | `X98`, `X98PH2` | 264 (2) | 286 / 0 | `ABSESC_X10527998_Version_4.3_20210827T173242.json` · DataRead.Activation ESPSwitchState · **0x4B0D** | `ABSESC_X10527998_Version_4.3_20210827T173242.json` · Routine.Erase sensor offset.start · **0x0000** |
| 4 | Clio V (`renault-clio-v`) | renault | 2019-2025 | `XJA`, `XJAPH2` | 1159 (2) | 268 / 0 | `5DH_DCDC_DELTA_S1S_S1M_v1.6_20211029T161027.json` · DataRead.applicationDataIdentification · **0xF182** | `5DH_DCDC_EXTID_V1.0_20180404T105050.json` · RoutineControl · **0x0000** |
| 5 | Megane II (`renault-megane-ii`) | renault | 2002-2009 | `X84`, `X84PH2`, `X84ABSONLY`, `X84BUGABS` | 104 (4) | 572 / 0 | `APB_-_P32M_APB_V14_20080321.json` · DataRead.Snapshot data · **0x0252** | `Abs_X84_Bosch8.0_F05_R84_V4.json` · R-StartRBLI - BleedingProcedure Part1 · **0x0001** |
| 6 | Megane III (`renault-megane-iii`) | renault | 2008-2016 | `X95`, `X95PH2` | 201 (2) | 286 / 0 | `ABS___X95_Version_1.0.3.json` · DataID - Battery voltage · **0x012F** | `ABS___X95_Version_1.0.3.json` · Routine - SwasCalibration Status · **0x0100** |
| 7 | Megane IV (`renault-megane-iv`) | renault | 2016-2024 | `XFB`, `XFBPH2`, `XFF`, `XFFPH2` | 1304 (4) | 550 / 0 | `1540___Head_Up_Display___D2_sample_20150825T161901.json` · DataRead.Status Systeme_number resets by failures · **0x2408** | `4RD_CMF1_5.0_20170531T112442.json` · StartRoutine - OscillationOfActuator · **0x0000** |
| 8 | Fluence (`renault-fluence`) | renault | 2009-2016 | `X38`, `XFJ` | 280 (2) | 285 / 0 | `ABS___X95_Version_2.3.json` · DataRead.Battery voltage · **0x012F** | `BCM95_SW10_V10_6_20090119T103802.json` · SR_BCM_OR_CID_PAIRING_REWORK · **0x0000** |
| 9 | Symbol / Taliant (`renault-symbol-taliant`) | renault | 2008-2025 | `X35`, `XJF` | 497 (2) | 280 / 0 | `4GRIP_ECU_xJI_xJF_V1_20191112T171342.json` · DataRead.diagnosticVersion · **0xF1A0** | `ABS8_X06_X35_X65_X76_v3_20130424T153207.json` · StartRoutine - Hydraulic_test_ARD · **0x2004** |
| 10 | Captur I/II (`renault-captur`) | renault | 2013-2025 | `X87`, `X87PH2`, `XJB`, `XJBPH2` | 1613 (4) | 553 / 8 | `5DH_DCDC_DELTA_S1S_S1M_v1.6_20211029T161027.json` · DataRead.applicationDataIdentification · **0xF182** | `5DH_DCDC_EXTID_V1.0_20180404T105050.json` · RoutineControl · **0x0000** |
| 11 | Kadjar (`renault-kadjar`) | renault | 2015-2022 | `HFE`, `HFEPH2` | 383 (2) | 282 / 0 | `4D30_HZG_HFE_M5Mtk_SW0120_20160321_20160322T112719.json` · DataRead.CID_1123H_AF ALPHA_B1 · **0x1123** | `CMF1_BCM_DDT_10_Immo_20160208T143838.json` · RoutineControl.BCM_TCU_COM_CODE · **0x0252** |
| 12 | Austral (`renault-austral`) | renault | 2022-2025 | `XHN`, `XHNPH2` | 866 (2) | 268 / 12 | `4RD_SUV_V1.1_20200608T081022.json` · DataRead.Rear Wheel Angle Speed · **0x0138** | `4RD_SUV_V1.1_20200608T081022.json` · StartRoutine - OscillationOfActuator · **0x0000** |
| 13 | Talisman (`renault-talisman`) | renault | 2015-2022 | `XFD`, `XFDPH2` | 820 (2) | 280 / 0 | `1540___Head_Up_Display___D2_sample_20150825T161901.json` · DataRead.Status Systeme_number resets by failures · **0x2408** | `4RD_CMF1_5.0_20170531T112442.json` · StartRoutine - OscillationOfActuator · **0x0000** |
| 14 | Kangoo II/III (`renault-kangoo`) | renault | 2008-2025 | `X61`, `X61PH2`, `XFK` | 1183 (3) | 420 / 0 | `7kW_Charger_C1R_v34_20171211T160607.json` · DataRead.bootSoftwareIdentification · **0xF180** | `ABS_ESC_X61_Phase_2_Gen9_1_Version_2.2_20180620T160828.json` · Routine.Erase sensor offset.start · **0x0000** |
| 15 | Master II-IV (`renault-master`) | renault | 1998-2025 | `X70`, `X70PH3`, `X62`, `X62PH2`, `XDD`, `XDE` | 857 (6) | 840 / 8 | `6AM_DCDC_DiagHardening_V4.0_20220121T192006.json` · DataRead.diagnosticVersion · **0xF1A0** | `A-IVI_v1.3_20171018T112226.json` · Routinecontrol.BluetoothRSSI · **0x8001** |
| 16 | Trafic II-III (`renault-trafic`) | renault | 2001-2025 | `X83`, `X83PH2`, `X83PH3`, `X82`, `X82PH2`, `X82PH3` | 780 (6) | 849 / 3 | `A-IVI_v0.6_20170124T152206.json` · DataRead.BT_HW_identifier · **0x1003** | `A-IVI_v1.3_20171018T112226.json` · Routinecontrol.BluetoothRSSI · **0x8001** |
| 17 | Zoe (`renault-zoe`) | renault | 2012-2024 | `X10`, `X10PH2` | 615 (2) | 280 / 0 | `A-IVI_Premium_Amplifier_v0.1_20170222T123813.json` · DataRead.Battery level · **0x0200** | `A-IVI_v1.3_20171018T112226.json` · Routinecontrol.BluetoothRSSI · **0x8001** |
| 18 | Duster I (`dacia-duster-i`) | dacia | 2010-2017 | `X79` | 168 (1) | 143 / 0 | `ABSESC___X79_Gen_9.0_Version_1.0_20141022T135545.json` · DataRead.Supply voltage · **0x012F** | `ABSESC___X79_Gen_9.0_Version_1.0_20141022T135545.json` · Routine.Erase sensor offset.start · **0x0000** |
| 19 | Duster II (`dacia-duster-ii`) | dacia | 2018-2024 | `X1310` | 311 (1) | 134 / 5 | `4WD_C1Axx_SW1.5_V1.0_20220323T155646.json` · DataRead.BootVersion · **0xF180** | `4WD_C1Axx_SW1.5_V1.0_20220323T155646.json` · RoutineControl.Start · **0x0000** |
| 20 | Duster III (`dacia-duster-iii`) | dacia | 2024-2025 | `XJD` | 593 (1) | 142 / 0 | `A-IVI_v0.6_20170124T152206.json` · DataRead.BT_HW_identifier · **0x1003** | `A-IVI_v1.3_20171018T112226.json` · Routinecontrol.BluetoothRSSI · **0x8001** |
| 21 | Sandero / Logan I-III (`dacia-sandero-logan`) | dacia | 2004-2025 | `X90`, `X52`, `XJI` | 1005 (3) | 420 / 0 | `4GRIP_ECU_xJI_xJF_V1_20191112T171342.json` · DataRead.diagnosticVersion · **0xF1A0** | `5DH_DCDC_EXTID_V3.1_20201110T132310.json` · RoutineControl · **0x0000** |
| 22 | Lodgy (`dacia-lodgy`) | dacia | 2012-2022 | `X92` | 312 (1) | 143 / 0 | `A-IVI_v0.6_20170124T152206.json` · DataRead.BT_HW_identifier · **0x1003** | `A-IVI_v1.3_20171018T112226.json` · Routinecontrol.BluetoothRSSI · **0x8001** |
| 23 | Dokker (`dacia-dokker`) | dacia | 2012-2021 | `X67` | 238 (1) | 143 / 0 | `ABS_ESC_X92_X67_V1.2_only_for_PfLot_20100609T094740.json` · DataRead.Real Circumference · **0x4B24** | `ABS_ESC_X92_X67_V1.2_only_for_PfLot_20100609T094740.json` · Routine.Steering wheel angle offset.start · **0x0000** |

> Not: Bazı routine ID'leri `0x0000` (örn. `Routine.Erase sensor offset.start`, `RoutineControl`) veya `0x8001` (`BluetoothRSSI`) olabilir; bunlar lokal ECU JSON'daki `SentBytes` alanından okunur, burada uydurulmadı. Bazı routine isteklerinde `items=0` (dosyada `receivebyte_dataitems` yok) ama `0x71` yanıtı ve status byte'ı alınır; `verify_model` routine için `0x71` yanıtını kabul eder, live için ayrıca ≥1 decode item şartı arar.

## 2. Tier B ve unmatched tablosu

- **Tier B:** 55 model girdisi / 94 proje kodu; 149 koddan Tier A 55 kodu sonrası kalan tüm kodlar tekil olarak kapsanır (toplam 23+55=78 model girdisi, 149 tekil kod). Tier B yılları PLAN'da açıkça yazılmadığı için `"Bilinmiyor"` (istisna: PLAN §10.6'da 2024+ denilen `X1316` → `2024-2025`); hiçbir DID/DTC/routine uydurulmadı.
- **Unmatched (14 kod; `tier_b_unmatched` çıktısıyla birebir):** `NOVA`, `RM2B1`, `RM2H1`, `RM2L1`, `X1320`, `X1324`, `X1325`, `X1326`, `X1327`, `X8310`, `X8311`, `X89`, `XDF`, `XP10A`.

| Kod | Model / proje adı (lokal veri) | Neden bağsız / durum |
| :--- | :--- | :--- |
| `NOVA` | Dacia Nova | Eski/niş Dacia projesi; `db.json` manifest kaydı ve ECU JSON dosyası yok (Dacia 3 unmatched'tan biri) — **BLOCKED-USER-SEARCH** |
| `RM2B1` | Renault C-EV B1 | Yeni C-EV EV/prototip kod adı; manifest/ECU dosyası yok — **BLOCKED-USER-SEARCH** |
| `RM2H1` | Renault C-EV H1 | Yeni C-EV EV/prototip kod adı; manifest/ECU dosyası yok — **BLOCKED-USER-SEARCH** |
| `RM2L1` | Renault C-EV L1 | Yeni C-EV EV/prototip kod adı; manifest/ECU dosyası yok — **BLOCKED-USER-SEARCH** |
| `X1320` | Dacia C-NEO | Yeni EV/konsept kod adı; manifest/ECU dosyası yok (Dacia 3 unmatched'tan biri) — **BLOCKED-USER-SEARCH** |
| `X1324` | Renault Kaptur III Duster III India | Hindistan yeni model/EV; manifest/ECU dosyası yok — **BLOCKED-USER-SEARCH** |
| `X1325` | Renault Twingo IV | Yeni EV; manifest/ECU dosyası yok — **BLOCKED-USER-SEARCH** |
| `X1326` | Partners Twingo IV | Yeni EV; manifest/ECU dosyası yok — **BLOCKED-USER-SEARCH** |
| `X1327` | Dacia Logan / Sandero | Yeni/regional Dacia projesi; manifest/ECU dosyası yok (Dacia 3 unmatched'tan biri) — **BLOCKED-USER-SEARCH** |
| `X8310` | Renault FlexEVan Sweet500 | Ticari EV; manifest/ECU dosyası yok — **BLOCKED-USER-SEARCH** |
| `X8311` | Renault FlexEVanII Sweet500 | Ticari EV; manifest/ECU dosyası yok — **BLOCKED-USER-SEARCH** |
| `X89` | Renault X89 | Bölgesel/kod adı belirsiz proje; manifest/ECU dosyası yok — **BLOCKED-USER-SEARCH** |
| `XDF` | Renault Master IV LATAM | LATAM bölgesel Master; manifest/ECU dosyası yok — **BLOCKED-USER-SEARCH** |
| `XP10A` | Renault R5 Turbo 3E | Yeni performans EV; manifest/ECU dosyası yok — **BLOCKED-USER-SEARCH** |

**İkinci tur arama notu:** 14 kodun her biri için lokal `data/ddt4all/ecu-json/` (dosya adı + `db.json` manifest) tarandı; bağlı dosya 0. Upstream `cedricp/ddt4all` `projects.json` boyutu lokal dosyayla aynı (5,211,846 bayt); GitHub/web ikinci tur aramasında bu kodlar için yalnız forum/liste kaynaklı proje-kod adları bulundu, indirilebilir/parse edilebilir ECU JSON tanımı yok. Bu nedenle 14 kalem **BLOCKED-USER-SEARCH** durumundadır (aşağıdaki kullanıcı promptu).

## 3. Harici kaynak envanteri (lokal `data/renault/`, toplam 823,903 bayt)

Tüm kaynaklar lokaldedir; hiçbir indirme yapılmamıştır. Lisans/boyut/sayılar dosyalardan ve parser testinden alınmıştır.

### 3.1 OBDb (6 repo; CC BY-SA 4.0)

- **URL:** `https://github.com/OBDb/{Renault-ZOE,Renault-Clio,Renault-Kadjar,Renault-Kwid,Renault-Megane-E-Tech,Renault-Symbol}` (lokal `data/renault/obdb/<Repo>/`; her repoda `default.json`, `generations.yaml`, `README.md`, `LICENSE` 20,145 B). Lisans dosyası CRC: CC BY-SA 4.0 (20,145 B her repoda). Toplam dizin 539,766 B, `default.json` toplamı 387,579 B.
- Sayımlar `obdb::ObdbFile::parse` mantığıyla (komut / mode22 / sinyal / `to_signal_defs` converted / batarya-SOH sinyalleri):

| Repo | `default.json` bayt | Komut | Mode 0x22 | Sinyal | Converted | Batarya/SOH sinyali | Bulgular |
| :--- | ---: | ---: | ---: | ---: | ---: | ---: | :--- |
| `Renault-ZOE` | 90,854 | 215 | 199 | 367 | 190 | 1 | `ZOE_SOH` DID **0x9003**; batarya/SOH sinyali var |
| `Renault-Clio` | 286,960 | 746 | 682 | 1,238 | 655 | 98 | `CLIO_DC_BAT_ST_HEALTH` DID **0x9003**, `CLIO_SOH_CELL_96..` DID **0x927A** vb. |
| `Renault-Megane-E-Tech` | 8,759 | 22 | 16 | 34 | 12 | 0 | EV sinyalleri var, SOH anahtarı yok |
| `Renault-Kadjar` | 244 | 1 | 1 | 1 | 1 | 0 | Tek komut/sinyal |
| `Renault-Symbol` | 381 | 0 | 0 | 0 | 0 | 0 | Boş signalset (komut yok) |
| `Renault-Kwid` | 381 | 0 | 0 | 0 | 0 | 0 | Boş signalset (komut yok) |
| **Toplam** | **387,579** | **984** | **898** | **1,640** | **858** | **99** | 6 repo; 2'si boş, 2'sinde SOH DID'i var |

Not: OBDb `Renault-Clio` converted sayısı 655 (komut 746, sinyal 1,238); `Renault-ZOE` 190 (215/367); Megane E-Tech 12 (22/34); Kadjar 1 (1/1); Symbol/Kwid 0. Veriler `obdb` CLI/`ObdbFile` ile doğrudan uyumludur; `oem_renault` bu dosyaları parse etmez (ana agent `obdb`/`live-obdb` entegrasyonunu kullanır).

### 3.2 Caruspex (4 CSV; MIT, bir dosyada OBDb CC BY-SA 4.0 türevi notu)

- **URL:** `https://github.com/SenseiIssei/Caruspex` (lokal `data/renault/caruspex/`); `LICENSE` 1,068 B **MIT** (Copyright (c) 2026 SenseiIssei). Toplam dizin 17,247 B; CSV toplamı 16,179 B.
- **Önemli lisans notu:** `renault-zoe-ph1.csv` başlık yorumu bu paketin OBDb sinyal tanımlarından uyarlandığını ve **CC BY-SA 4.0** altında lisanslandığını söyler (OVMS/evDash parçaları MIT); diğer CSV'ler MIT kaynak notları taşır. Yeniden dağıtımda attribution şart.

| Dosya | Bayt | Yorum dışı satır (başlık dahil) | PID/veri satırı (başlık hariç) | Kaynak/notlardan bulgular |
| :--- | ---: | ---: | ---: | :--- |
| `renault.csv` | 3,408 | 19 | 18 | CAN/Dacia genel adres listesi (~2005+); alliance cevabı çoğunlukla istek+0x20; kaynak notları ISO/OVMS/evDash/OBDb |
| `renault-clio-5.csv` | 5,840 | 24 | 23 | Clio V (2019+): iklim 744→764, BCM 745→765, enerji 74D→76D; denklemler Zoe'den, araçta doğrulanmamış |
| `renault-kangoo-ze.csv` | 1,536 | 6 | 5 | Kangoo Z.E. (2011-2021): araç kontrolü 7E4→7EC, batarya 79B→7BB |
| `renault-zoe-ph1.csv` | 5,395 | 23 | 22 | Zoe Ph1 (2013-2019): EVC 7E4→7EC (servis 0x22), LBC 79B→7BB (servis 0x21, alliance +0x20) |
| **Toplam** | **16,179** | **72** | **68** | 4 CSV; başlık yorumlarında kaynak/commit/lisans zinciri var |

### 3.3 CanZE (4 araç; GPL-3.0 metni, upstream notu GPL/NOASSERTION)

- **URL:** `https://github.com/fesch/CanZE` (lokal `data/renault/canze/`); `LICENSE-gpl.txt` 35,147 B (GPLv3 metni); `data/renault/canze/` toplam 65 dosya / 266,890 B. `_FieldsAlt.csv` parser tarafından okunmaz (sadece `_Fields.csv`).
- `parse_canze_dir("data/renault/canze")` gerçek çıktısı:

| Araç | `_Ecus.csv` (ECU) | `_Fields.csv` (geçerli alan) | `*_Dtcs.csv` (tekil DTC) | `_Frames.csv` (frame) |
| :--- | ---: | ---: | ---: | ---: |
| `Twingo_3_Ph2` | 29 | 246 | 603 | 29 |
| `Twizy` | 3 | 38 | 0 | 3 |
| `ZOE` | 21 | 324 | 736 | 100 |
| `ZOE_Ph2` | 29 | 457 | 2,117 | 28 |
| **Toplam** | **82** | **1,065** | **3,456** | **160** |

- **DTC lookup kanıtı:** `canze_dtc_lookup("data/renault/canze", "33E2")` → `[("ZOE", "LBC_Dtcs.csv", "[P33E2]Battery High Temperature Diagnosis")]` (aynı sonuç `p33e2`, `P33E2`, `0x33E2` normalizasyonuyla da alınır; birim testleri `P`/`0X`/küçük harf ve `[P9999]` bracket eşleşmesini doğrular). CanZE kapsamı yalnız Zoe/Zoe Ph2/Twingo III Ph2/Twizy EV'dir; Twizy'de DTC dosyası yoktur (0).

### 3.4 Automotive-9 ve upstream ddt4all

- **Automotive-9:** `data/automotive9/` içinde 10 marka JSON'u var (`AlfaRomeo, BMW, Chrysler, Fiat, Ford, GM, Honda, Mitsubishi, Nissan, Volkswagen`); **Renault/Dacia sözlüğü yok** (gap; marka özel ICE DTC sözlüğü için kullanıcı deep-search gerekli).
- **Upstream ddt4all:** lokal `data/ddt4all/projects.json` 5,211,846 bayt; upstream `cedricp/ddt4all` proje listesi aynı boyutta (5,211,846 bayt). 149 Renault/Dacia kodu bu dosyadan gelir; 14 unmatched için upstream'de de ECU JSON tanımı yoktur.
- **Lokal veri toplamı:** `data/renault = 823,903 B` (OBDb 539,766 + Caruspex 17,247 + CanZE 266,890; symlink `data` → `/home/kemal/Desktop/openlaunch-tr/data`).

## 4. Kod entegrasyonu (`oem_renault.rs`) ve main agent notları

**Bu worktree'de sağlanan public API (hepsi `openlaunch_core::oem_renault`):**

- `Tier { A, B }` (`as_str()`), `RenaultModel { id, brand, model, years, platform, project_codes, tier }`, `static RENAULT_MODELS: &[RenaultModel]` (23 Tier A + 55 Tier B = 78 girdi; 149 tekil proje kodu).
- `tier_a_models()`, `tier_b_models()`, `models_for_code(code)` (case-insensitive), `model_by_id(id)`, `model_for_query(query)` (id veya proje kodu, case-insensitive).
- `ModelCoverage { model_id, brand, model, years, platform, tier, project_codes, linked_projects, linked_files, can_slots, doip_slots, missing_codes }` + `to_json()`; `model_coverage(&OemCatalog, &RenaultModel) -> ModelCoverage`.
  - **Not:** Zorunlu alan listesine ek olarak `pub missing_codes: Vec<String>` alanı vardır (katalogda hiç bulunmayan proje kodları); `to_json()` bu alanı yalnızca boş değilse `"missing_codes"` anahtarıyla yazar. `linked_projects` = katalogda bulunan ve ≥1 ECU dosyası bağlı proje kodu sayısı; `linked_files` = `catalog.ecus` sırasındaki tekil dosya sayısı.
- `SimCheck { file, ecu_name, request_name, did, routine_id, items, response_len }` + `to_json()`; `ModelVerification { model_id, brand, model, tier, linked_files, probes, live, routine, error, ok }` + `to_json()`; `verify_model(&OemCatalog, &RenaultModel, max_probe_files)`; `verify_tier_a(&OemCatalog, max_probe_files)`; `tier_a_report_json(&OemCatalog, max_probe_files)`.
  - `max_probe_files=0` → 1 kabul edilir; dosya yoksa `ok=false, error=Some("no linked ECU files for model")`; canlı `0x22` yanıtı `0x62` + ≥1 item, routine `0x31` `Start` yanıtı `0x71` kabul edilir; iki probe da bulununca erken durur. Önerilen cap: **48** (real-data 23/23 başarılı; en fazla 37 probe kullanıldı).
  - `tier_a_report_json` çıktı anahtarları: `tier_a_total`, `tier_a_linked`, `tier_a_verified`, `models[]` (coverage alanları + `verification` objesi), `tier_b_total`, `tier_b_unmatched` (Tier B kodlarından dosya bağlantısı 0 olanlar; sıralı 14 kod), `by_brand[]` (`renault`, `dacia` sırasıyla: `brand, tier_a, tier_b, linked_tier_a, verified_tier_a`).
- `CanzeVehicle { name, ecus, fields, dtcs, frames }` + `to_json()`; `CanzeSummary { root, vehicles, total_ecus, total_fields, total_dtcs }` + `to_json()`; `parse_canze_dir(dir) -> Result<CanzeSummary>`; `canze_dtc_lookup(dir, code) -> Result<Vec<(String, String, String)>>` (`(araç, csv_dosya, açıklama)`; kök yoksa `Error::Io`).

**Main agent'ın bağlayacağı işler (bu worktree'de dokunulmadı):** `crates/openlaunch-cli/src/main.rs` içine `oem-renault` komutu (öneri: `tier_a_report_json(&catalog, 48)` veya `verify_tier_a`/`parse_canze_dir`/`canze_dtc_lookup` çıktılarını JSON/text yazdır; `OemCatalog::load` mevcut `oem` komutlarındaki gibi çalışır). `lib.rs`, `oem.rs`, `ddt4all_ecu.rs`, `PLAN.md`, `README*`, `VEHICLE_COVERAGE.md` değiştirilmedi. `oem_renault` testleri `data/` olmasa da yeşil kalır; `real_data_tier_a_smoke` crate cwd'sinden `data/ddt4all/projects.json` yoksa (CI) erken döner, varsa `../../data/ddt4all/.oem-index.cache.json` cache'ini read-only kullanır.

**Test sayıları:** `oem_renault` içinde 6 test: `static_catalog_invariants`, `lookup_helpers_and_tier_filters`, `synthetic_coverage_verification_and_report`, `probe_cap_and_partial_failure`, `canze_parser_and_dtc_lookup`, `real_data_tier_a_smoke`. Sentetik fixture'lar `std::env::temp_dir()` altında `projects.json` + `ecu-json/` + `db.json` oluşturur; `data/` bağımlılığı yoktur (yalnız real smoke opsiyonel).

## 5. Eksikler (gap listesi)

1. **Renault/Dacia ICE OEM DTC sözlüğü yok:** `data/automotive9/` içinde Renault/Dacia dosyası yok; CanZE yalnız Zoe/Zoe Ph2/Twingo III Ph2/Twizy EV kapsar (ICE modeller için DTC açıklama kaynağı yok). Çözüm: kullanıcı deep-search promptu (aşağıda) + bulunan OEM DTC listelerinin `data/renault/` altına alınması.
2. **14 unmatched proje ECU verisi yok:** `NOVA, RM2B1, RM2H1, RM2L1, X1320, X1324, X1325, X1326, X1327, X8310, X8311, X89, XDF, XP10A` — manifest/ECU JSON yok; ikinci tur aramada yalnız forum/kod listeleri bulundu, ECU tanımı yok → **BLOCKED-USER-SEARCH**.
3. **OBDb Symbol/Kwid boş:** iki repoda 0 komut/0 sinyal (yalnız metadata); `Renault-Kadjar` 1 komut; Megane E-Tech 22 komut; asıl derinlik Clio (746 komut/1,238 sinyal) ve Zoe (215/367) repolarında.
4. **Caruspex sınırlı:** 4 CSV / 68 PID satırı; çoğu "araçta test edilmemiş" notlu; Zoe Ph1 CC BY-SA 4.0 türevi lisans notu ile ayrık.
5. **CanZE EV kapsamı:** sadece 4 EV modeli; ICE Renault/Dacia DTC/field kapsamı yok; Twizy DTC 0.
6. **Gerçek araç doğrulaması:** **BLOCKED-HARDWARE** — adaptör/araç yok, simülatör/replay ile %95 tavan; kalan %5 donanım gerektirir.
7. **Ayrıştırma/atama belirsizliği:** Tier B kod adları (X89/X94/X96/xFG/XJH/XJP, XFI, XHC vb.) proje adlarından türetildi; ticari/model yılı doğrulaması için OEM/pazarlama kaynağı gerekli (yıllar `"Bilinmiyor"` bırakıldı, uydurulmadı).

## 6. Kullanıcı deep-search promptu (PLAN §10.7 — `BLOCKED-USER-SEARCH`)

```text
Amaç: OpenLaunch-TR (kişisel, ticari olmayan diyagnostik platform) için OEM veri
derinliğini artırmak. Renault/Dacia için aşağıdaki eksikleri deep search ile
internette ara ve bulduğun kaynakların URL'lerini, dosya türlerini ve içerik
özetlerini (mümkünse indirilebilir ham dosya/bağlantı) döndür.

Marka grubu: Renault / Dacia / Alpine / RSM / Mobilize
Öncelikli modeller (Tier A): Clio II-V, Megane II-IV, Fluence, Symbol/Taliant,
Captur I-II, Kadjar, Austral, Talisman, Kangoo II-III, Master II-IV, Trafic II-III,
Zoe; Dacia Duster I-III, Sandero/Logan I-III, Lodgy, Dokker.
Elimizde olanlar: data/ddt4all (149 Renault/Dacia projesi, 135/149 manifest+ECU
bağlı, 5.673 ECU JSON'u); data/renault/obdb (6 repo: ZOE, Clio, Kadjar, Kwid,
Megane-E-Tech, Symbol; CC BY-SA 4.0); data/renault/caruspex (4 CSV; MIT +
Zoe Ph1 CC BY-SA 4.0 notu); data/renault/canze (Zoe/Zoe Ph2/Twingo III Ph2/Twizy;
GPL, 82 ECU/1.065 alan/3.456 DTC).
Aranan eksikler:
  1) 14 unmatched proje için ECU JSON/ddt4all tanımları (canlı 0x22 DID,
     routine 0x31, data tanımları): NOVA, RM2B1, RM2H1, RM2L1, X1320, X1324,
     X1325, X1326, X1327, X8310, X8311, X89, XDF, XP10A.
     (Özellikle yeni EV/Çin/Hindistan/LATAM: C-EV B1/H1/L1, Twingo IV,
     Kaptur III/Duster III India, FlexEVan Sweet500/II, R5 Turbo 3E, C-NEO,
     Master IV LATAM, Dacia Nova/Logan-Sandero yeni.)
  2) Renault/Dacia ICE (Clio/Megane/Fluence/Symbol/Captur/Kadjar/Austral/
     Talisman/Kangoo/Master/Trafic/Duster/Sandero/Lodgy/Dokker) OEM DTC
     açıklama sözlükleri (marka-özel kodlar P/0x...; Automotive-9'da yok).
  3) Varsa public Renault CLIP/PyRen/ddt4all arşivleri, RF/CLIP ECU JSON,
     seed-key/routine/actuator tanımları (yalnız belgelenmiş/lisanslı kaynak).
Aranacak kaynak türleri: GitHub/GitLab repoları, ddt4all uyumlu ECU XML/JSON,
OBDb/OBDex/Automotive-9, CanZE/OVMS/evDash, forum/arşiv linkleri, servis
dokümanları/parça numaraları, seed-key/routine tanımları.
Arama ipuçları: "RM2B1 ddt4all", "X1325 ECU json", "X1316 R5 EV UDS DID",
"X1324 Duster III India diagnostics", "NOVA Dacia ECU", "CanZE DTC Clio",
"Renault CLIP DTC list", "Dacia Logan III UDS", "X8310 FlexEVan".
Beklenen çıktı formatı: kaynak URL + lisans + dosya türü + ilgili model/ECU +
bulunan dosyaların listesi; bulunamayanlar için "bulunamadı" notu.
```

## 7. Test kanıtı

Worktree: `/home/kemal/Desktop/wt-renault` (branch `feat/renault`). Tüm komutlar `export PATH="$HOME/.cargo/bin:$PATH";` ile çalıştırıldı; git komutu kullanılmadı.

```text
$ cd /home/kemal/Desktop/wt-renault
$ export PATH="$HOME/.cargo/bin:$PATH"
$ cargo test --offline --locked -p openlaunch-core oem_renault
   Compiling openlaunch-core v0.1.0 (.../wt-renault/crates/openlaunch-core)
    Finished `test` profile [unoptimized + debuginfo] target(s)
     Running unittests src/lib.rs (.../openlaunch-core)
running 6 tests
test oem_renault::tests::lookup_helpers_and_tier_filters ... ok
test oem_renault::tests::canze_parser_and_dtc_lookup ... ok
test oem_renault::tests::probe_cap_and_partial_failure ... ok
test oem_renault::tests::static_catalog_invariants ... ok
test oem_renault::tests::synthetic_coverage_verification_and_report ... ok
test oem_renault::tests::real_data_tier_a_smoke ... ok
test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 273 filtered out; finished in 6.31s

$ cargo test --workspace --offline --locked
   Compiling openlaunch-core v0.1.0 (.../wt-renault/crates/openlaunch-core)
   Compiling openlaunch-cli v0.1.0 (.../wt-renault/crates/openlaunch-cli)
    Finished `test` profile [unoptimized + debuginfo] target(s)
running 0 tests
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
running 30 tests
test result: ok. 30 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s
running 279 tests
test result: ok. 279 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 6.68s
```

- `real_data_tier_a_smoke` çıktısı (özet): `catalog: cache_hit=true manifest_present=true manifest_entries=5673 ecus=5673 projects_total=185`; `real projects: total=149 renault=132 (linked 121) dacia=17 (linked 14) linked_total=135`; 23/23 Tier A `ok=true`; `tier_b_unmatched` 14 kod; `canze: total_ecus=82 total_fields=1065 total_dtcs=3456`; `obdb repos: 6`.
- **Dokunulan dosyalar (worktree):** `crates/openlaunch-core/src/oem_renault.rs` (tek üretim kodu), `docs/gaps_renault.md` (bu rapor). Başka hiçbir kaynak/paylaşılan dosya değiştirilmedi; `data/` altına yazılmadı.

## 8. Ana ajan entegrasyonu (2026-12-24, main)

- Worktree branch `feat/renault` (`5b375da`) -> `main` fast-forward; ardından ana ajan CLI/MCP entegrasyonu (`bdad154`):
  `oem-renault <oem_dir> [all|model_id|code] [renault_data_dir]`, `oem-renault <oem_dir> dtc <code> [canze_dir]`; MCP whitelist'e `oem-renault` eklendi (cache yazmaz). `SimCheck::to_json` `did`/`routine_id` alanları repo standardına uygun hex string (`"0x2001"`, `"0x0201"`) olarak değiştirildi ve modül testi güncellendi.
- Ana dal gerçek smoke (release binary):
  - `./target/release/openlaunch-cli oem-renault data/ddt4all all data/renault` → 1,63 s; `tier_a_total=23`, `tier_a_linked=23`, `tier_a_verified=23`, `tier_b_total=55`, `tier_b_unmatched` 14; `external.canze` 82 ECU / 1.065 alan / 3.456 DTC; `external.obdb` 6 repo (Clio 746/1.238/655, ZOE 215/367/190, Megane E-Tech 22/34/12, Kadjar 1/1/1, Symbol 0, Kwid 0); `external.caruspex_files=5` (4 CSV + LICENSE).
  - `oem-renault data/ddt4all X52` → 1,18 s; `dacia-sandero-logan` 1.005 dosya, `ok=true`, live `DataRead.diagnosticVersion` DID `0xF1A0` (`4GRIP_ECU_xJI_xJF_V1_20191112T171342.json`), routine `RoutineControl` `0x0000` (`5DH_DCDC_EXTID_V3.1_20201110T132310.json`).
  - `oem-renault data/ddt4all dtc 33E2 data/renault/canze` → `ZOE / LBC_Dtcs.csv / [P33E2]Battery High Temperature Diagnosis`.
- `VEHICLE_COVERAGE.md` 149 Renault/Dacia satırı yıllar + Tier + sim doğrulama durumu ile güncellendi (Tier A 23 model `sim doğrulandı`, Tier B bağlı dosyalar `manifest bağlı`, 14 unmatched `BLOCKED-USER-SEARCH`); `docs/gaps_renault.md` lead olarak ana dal testleri: **286 core + 32 CLI** (worktree 279 core + CLI 30 + birleşme sonrası 5 VAG + 2 parser + 2 CLI testi).


---

## 9. Son Deep-Search Bulguları ve Kalıcı Kaynaklar (2026-12-24)

- **Eklenen yeni OBDb Türkiye modelleri (`data/renault/obdb/` — 6 → 15 model):**
  `Renault-Megane` (108 cmd), `Renault-Captur` (969 cmd), `Renault-Trafic` (294 cmd), `Renault-Scenic` (316 cmd), `Renault-Twingo` (297 cmd), `Dacia-Duster` (109 cmd), `Dacia-Sandero` (329 cmd), `Dacia-Spring` (217 cmd), `Dacia-Dokker` (269 cmd) indirildi (`CC BY-SA 4.0`).
- **OVMS & OpenDBC (`data/ev/ovms-vehicles/`, `data/global/opendbc-car/`):** Renault Zoe PH1/PH2 & Twizy C++ polling tabloları da eklendi.
- **Kalıcı referans (`ecu.zip` güncellemeleri için):** `https://github.com/cedricp/ddt4all/discussions/912`, `#1494`, `#1853` (güncel Duster III / Clio 5 Ph2 topluluk `ecu.zip` paylaşımları için tartışma bağlantıları).
