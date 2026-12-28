# WP33 Track 1 Deep-Hunt Raporu — Renault / Dacia: DF DTC Sözlüğü, 2018+ Şasi/ECU Kapsaması ve `0x31`/`0x2E` Yazma Referansları

> **Tarih:** 2026-12-28 | **Ajan:** WP33 Track 1 (Renault / Dacia; FR/RU/EN/TR/PL)
> **Repo:** `/home/kemal/Desktop/openlaunch-tr` | **Staging:** `data/staged/wp33_remaining_gaps/renault_dacia/`
> **Durum:** `vehicle_verified: false` — tüm veriler salt-okunur lokal SQLite/DDT4ALL madenciliği + kamuya açık web/OEM PDF doğrulamasıdır; hiçbir araç/bench testi yapılmadı, hiçbir yazma kareleri gerçek ECU'ya gönderilmedi.
> **Güvenlik:** `0x31`/`0x2E`/`0x3B` yazma referansları yalnızca dokümantasyon/referanstır; gerçek araçta `SafetyMode::RealWrite` (`--allow-write`) + canlı-VIN yedeği + `0x27` gerekiyorsa açık security access + KOEO önkoşulu arkasında tutulmalıdır. `RealReadOnly` ve MCP salt-okunur kilitleri değiştirilmedi.

---

## 1. Lokal Baz Çizgisi (Phase 1 — SQLite `mode=ro` + Lokal `data/`)

`file:/home/kemal/Desktop/openlaunch-tr/data/openlaunch_unified.sqlite?mode=ro` (uri=True) ile doğrulandı; verilen baz çizgisi birebir çıktı:

| Tablo | Renault | Dacia | Not |
|---|---:|---:|---|
| `dtcs` | **19,742** | **3,270** | Renault `DF%` satırı 103 (tekil **96**); Dacia `DF%` satırı 2 (tekil **2**, yalnız `erdesigns-delphi-obd`) |
| `dids_pids` | **153,778** | **23,562** | |
| `routines` | **30,675** | **3,562** | |
| `proxi_coding` | **970** | **276** | ddt4all özet satırları `1,245` (Renault+Dacia) |
| `ecu_topology` | **224** | **57** | 2018+ şasi başına proje addressing tabloları DB'de yok |
| `ecus` | **3,784** | **452** | ddt4all Renault `3,462` ECU JSON satırı |
| `seedkey_refs` | **56** | **1** | |
| `can_messages` | **1,390** | **22** | |
| `manuals` | **168** | **18** | |

**Lokal `data/` ilk taraması:**
- `data/ddt4all/ecu-json/` → **5,674** JSON (~3.5 GB), `data/ddt4all/projects.json` → **185** proje (modern kodlar dahil: XJA, XJB, XFBPH2, XHN, XJD, X1310, XJF, XJI, XCB, X1316, X1317, X1318, X10PH2, XBG...).
- `data/renault/` → `canze-plus` (Dacia Spring), `canze`, `caruspex`, `pyren`, `pyren-obd2`, `pyclip`, `k9k-pids`, `renault-5-e-tech-obd`, `wp19/wp22/wp23/wp24_deep_hunt` klonları.
- `data/renault/canze-plus/app/src/main/assets/Spring/*_Dtcs.csv` (18 modül CSV) içinde **DF kodları `description` sütununda gömülü** (ör. `22,DF003 BRAKE SERVO CIRCUIT LEAK`); DB bunları `code` sütunundaki sayısal/hex değerle yüklemiş, DF kodunu kanonik DTC kodu yapmamıştı. Lokal `data/renault` genel DF regex taraması **292** tekil DF kodu buldu; bunların **273**'ü Spring CSV kaynaklıydı. Bu, "gizli komut/DTC" lokal boşluğunun en büyük parçasıydı.
- `docs/LOCAL_HIDDEN_COMMANDS_AUDIT.md` **başlangıçta yoktu**; `tools/audit_local_hidden_routines.py` başlangıçta yoktu (oturum sırasında başka bir track tarafından `?? tools/audit_local_hidden_routines.py` olarak eklendi; bu ajan çalıştırmadı, yukarıdaki manuel tarama yapıldı).
- Lokal `ddt4all` JSON'larında `DF\d{3,4}` regex'i **0** sonuç verdi (DF kodları DDT2000/DDT4ALL XML'lerinde DTC etiketi olarak tutulmuyor; DTC'ler hex/numara ile tutuluyor). Bu nedenle DF sözlüğü ağırlıklı olarak web + Spring CSV'den tamamlandı.

---

## 2. `url_ledger.py check` Denetim Tablosu (WP29 Kuralı §7)

Her fetch/klon öncesi `python3 -B tools/url_ledger.py check ...` çalıştırıldı. **`url_ledger.py sync` çalıştırılmadı** (DB yazma yasağı). Aşağıdaki 40 `NEW_URL` daha sonraki entegrasyon adımında sync edilmelidir.

### 2.1 `SKIP` — Yeniden Taranmayan / Fetch Edilmeyen URL'ler

| URL | `url_ledger.py check` Sonucu | Aksiyon |
|---|---|---|
| `https://github.com/` | `SKIP (already scanned: CHECKED_NO_DATA, rows=0)` | Fetch edilmedi |
| `https://drive.google.com/file/d/1gkH252wx66UCR--M3W9KnP3fyYgiXbAi/view?usp=sharing` | `SKIP (already scanned: CHECKED_NO_DATA, rows=0)` | View sayfası fetch edilmedi; doğrudan `drive.usercontent` indirmesi kullanıldı (NEW_URL) |
| `https://github.com/cedricp/ddt4all` | `SKIP (already scanned: CHECKED_NO_DATA, rows=0)` | Repo klonlanmadı; lokal `data/ddt4all/` kullanıldı |
| `https://github.com/cedricp/ddt4all/discussions/912` | `SKIP (CHECKED_NO_DATA, rows=0)` | Fetch edilmedi |
| `https://github.com/cedricp/ddt4all/discussions/1407` | `SKIP (CHECKED_NO_DATA, rows=0)` | Fetch edilmedi |
| `https://github.com/cedricp/ddt4all/discussions/1494` | `SKIP (CHECKED_NO_DATA, rows=0)` | Fetch edilmedi |
| `https://github.com/cedricp/ddt4all/discussions/1853` | `SKIP (CHECKED_NO_DATA, rows=0)` | Fetch edilmedi |

### 2.2 `NEW_URL` — Kontrol Edilen 40 URL ve Sonuçları

| # | URL | Ledger | Aksiyon / Sonuç |
|---:|---|---|---|
| 1 | `https://drive.usercontent.google.com/download?id=1gkH252wx66UCR--M3W9KnP3fyYgiXbAi&export=download&confirm=t` | `NEW_URL` | İndirildi (ilk deneme curl 56 reset; `-C -` ile tamamlandı): `DDT2000data.zip`, **355,127,851 B**, SHA-256 `5ff1abc7...2ef705`, zip testi OK |
| 2 | `https://carcoding.app/en/fault-codes/make/renault/df` | `NEW_URL` | HTTP 200, 36,417 B HTML; **187** tekil DF |
| 3 | `https://dot.report/dtc/DF0` | `NEW_URL` | **HTTP 403** — Ölü-Uç (fetch edilen 14,771 B engel sayfası silindi) |
| 4 | `https://dot.report/dtc/DF004` | `NEW_URL` | Fetch edilmedi (aynı domain DF0'da 403) |
| 5 | `https://eobdcode.com/en/magazine-en/list-of-renault-fault-codes-df-complete-guide` | `NEW_URL` | HTTP 200, 39,684 B; **82** DF |
| 6 | `https://eobdcode.com/en/magazine-en/the-renault-fault-code-list-in-df` | `NEW_URL` | HTTP 200, 40,945 B; **110** DF (aralık dışı olanlar dahil) |
| 7 | `https://eobdcode.com/en/magazine-en/renault-df-fault-code-list-manufacturer-fault` | `NEW_URL` | HTTP 200, 30,888 B; **95** DF |
| 8 | `https://eobdcode.com/faq/la-liste-code-de-defaut-renault-en-df` | `NEW_URL` | HTTP 200, 97,988 B; **514** ham tekil DF (FR/EN tablo) |
| 9 | `https://eobdcode.com/faq/renault-en-df-fault-code-list-manufacturer-fault` | `NEW_URL` | HTTP 200, 27,202 B; **95** DF |
| 10 | `https://eobdcode.com/code-de-defaut/liste-des-codes-de-defaut-renault-df-guide-complet` | `NEW_URL` | HTTP 200, 80,280 B; **210** DF |
| 11 | `https://firstdiag.com/blog/renault-can-clip-error-codes` | `NEW_URL` | HTTP 200, 193,428 B; 11 DF (düşük güvenilirlik, tek kaynak; birincil açıklama seçilmedi) |
| 12 | `https://gowtuning.com/renault-df-codes-list` | `NEW_URL` | HTTP 200, 251,348 B; **95** DF + P-kodu eşlemesi |
| 13 | `https://renaultforums.co.uk/threads/renaul-df-code-list.405562` | `NEW_URL` | **HTTP 202 anti-bot challenge** (5,037 B) — Ölü-Uç, bypass yok |
| 14 | `https://www.renaultforums.co.uk/attachments/df-to-p0-codes-pdf.106833/` | `NEW_URL` | Fetch edilmedi (aynı domain anti-bot 202) |
| 15 | `https://obd.avto.pro/makers/renault/df001/` | `NEW_URL` | Fetch edilmedi (tek kod sayfası; sözlüğe katkısı yok) |
| 16 | `https://kodobd.ru/oshibki-renault` | `NEW_URL` | HTTP 200, 452,347 B; **46** DF (RU) |
| 17 | `https://carscode.ru/obd2/zavodskie-kody-oshibok-renault` | `NEW_URL` | HTTP 200, 144,628 B; **191** DF (RU) |
| 18 | `https://obd2.su/trouble_codes/renault/df001` | `NEW_URL` | Fetch edilmedi (tek kod sayfası) |
| 19 | `https://motorcarsoft.com/viewtopic.php?t=14292` | `NEW_URL` | Fetch edilmedi (forum; eobd/carscode ile aynı 61 DF çekirdek liste) |
| 20 | `https://drive2.ru/l/478692454313230839` | `NEW_URL` | HTTP 200, 133,067 B; **40** DF (RU, DF001–DF096 motor ECU) |
| 21 | `https://drive2.com/l/478692454313230839/` | `NEW_URL` | Fetch edilmedi (drive2 aynası) |
| 22 | `https://sans-detour.com/tous-les-codes-defaut-renault` | `NEW_URL` | HTTP 200, 319,707 B; **350** DF (FR) |
| 23 | `https://obd2-codes.ru/renault` | `NEW_URL` | HTTP 200, 214,943 B; **191** DF (RU) |
| 24 | `https://loja.webautomotivo.com.br/renault-dtc-protocolo-p` | `NEW_URL` | HTTP 200, 482,878 B; **45** DF (PT) |
| 25 | `https://img1.wsimg.com/blobby/go/9f11cc6f-a645-4f71-bee4-e3848f35abf2/downloads/wategesikow.pdf` | `NEW_URL` | Fetch edilmedi (SEO/spam PDF şüpheli; yapılandırılmış HTML kaynakları yeterli) |
| 26 | `https://autodiag-france.com/en/blogs/infos/la-liste-complete-des-codes-defaut-renault-comprendre-et-diagnostiquer-efficacement` | `NEW_URL` | HTTP 200, 405,145 B; **157** DF (EN) |
| 27 | `https://autodiag-france.com/blogs/infos/la-liste-complete-des-codes-defaut-renault-comprendre-et-diagnostiquer-efficacement` | `NEW_URL` | HTTP 200, 437,609 B; **157** DF (FR) |
| 28 | `https://aractrafik.com.tr/renault-df-ariza-kodlari-nelerdir` | `NEW_URL` | **curl HTTP 000 / bağlantı başarısız** — Ölü-Uç |
| 29 | `https://arizakodu.org/renault-df-ariza-kodlari` | `NEW_URL` | HTTP 200, 53,922 B; 14 DF (TR) |
| 30 | `https://carcoding.app/ariza-kodu/marka/renault/df` | `NEW_URL` | HTTP 200, 36,524 B; **187** DF (TR) |
| 31 | `https://objectifmeca.fr/diagnostic-pannes/liste-code-defaut-renault-dtc` | `NEW_URL` | HTTP 200, 60,676 B; 18 DF (FR) |
| 32 | `https://a5o.public.asdh.aws.renault.com/documents/2022_EURO5-VEH_LIST_V2.pdf` | `NEW_URL` | HTTP 200, **505,508 B**, 2 sayfa PDF (OEM Renault ASDH, 2022-01-18) |
| 33 | `https://a5o.public.asdh.aws.renault.com/documents/2025_EURO5-VEH_LIST_V5.3.pdf` | `NEW_URL` | HTTP 200, **328,489 B**, 5 sayfa PDF (OEM Renault ASDH, 2026-01-16) |
| 34 | `https://a5o.public.asdh.aws.renault.com/documents/2023_EURO5-VEH_LIST_V3.pdf` | `NEW_URL` | Fetch edilmedi (2022 V2 + 2025 V5.3 yeterli) |
| 35 | `https://obdtester.com/da/rencom-eculist/renault/taliant_ph1_[2020_2022]` | `NEW_URL` | HTTP 200 (31,865 B) fetch edildi; Taliant ECU listesi çelişkili (EV ECU'ları görünüyor), güvenilir bulunmadı ve staging'den çıkarıldı |
| 36 | `https://renaultfans.info/daten/entwicklungscodes` | `NEW_URL` | HTTP 200 (55,842 B) fetch edildi; düşük katma değer, staging'den çıkarıldı |
| 37 | `http://rhombomania.online.fr/ressources/codes/4_codes-XAA/codes_XAA.htm` | `NEW_URL` | HTTP 200, 159,167 B; **Taliant = LJF Logan III** eşlemesi için saklandı |
| 38 | `https://github.com/alexccastelo/renault_dacia_ddt4all` | `NEW_URL` | Shallow clone; commit `4fe72b0128d1...` (2026-05-07), 43 MB, GPL-3.0, tool-only |
| 39 | `https://github.com/KarelSvo/ddt4all-5.6.0` | `NEW_URL` | Shallow clone; commit `fcca5f3fda97...` (2025-08-04), 2.2 MB, unlicensed-public-github, tool-only |
| 40 | `https://tuning.wales/wiki/a/ddt4all-and-community-renault-diagnostic-parameter-tools` | `NEW_URL` | Fetch edilmedi (wiki referansı; veri tablosu yok) |

---

## 3. Doğrulanmış Yeni Bulgular

### 3.1 DF DTC Sözlüğü — 533 tekil DF kodu (532'si DF001..DF1500 içinde), 438'ü DB'de yok

**Staged dosyalar:**
- `data/staged/wp33_remaining_gaps/renault_dacia/derived/df_dictionary_merged.json` (3,161,010 B; SHA-256 `69e0801692b6c86288cbad1dd8a4c94a27fcc9dfa0d0ea49d89acf74b88dc425`)
- `data/staged/wp33_remaining_gaps/renault_dacia/derived/df_dictionary_merged.csv` (63,427 B; SHA-256 `95153c43e7bd3488f2a82a6f41faad4ea425b8f5afcca356d12ed0af74b25ec1`)

**Kaynak başına tekil DF sayısı (ham regex; staging HTML'de doğrulandı):**

| Kaynak (dil) | Tekil DF | Lisans / Provenance |
|---|---:|---|
| `eobdcode.com/faq/la-liste...` (FR/EN) | **514** (460 açıklamalı) | Public webpage, açık lisans yok — kişisel kullanım |
| `sans-detour.com` (FR) | **350** | Public webpage, açık lisans yok |
| `canze-plus/.../Spring/*_Dtcs.csv` (EN, lokal) | **273** | Lokal CANZE Spring CSV'leri (proje klonu; kişisel kullanım) |
| `carscode.ru` (RU) | **191** | Public webpage |
| `obd2-codes.ru` (RU) | **191** | Public webpage |
| `carcoding.app/en` (EN) | **187** | Public webpage |
| `carcoding.app/tr` (TR) | **187** | Public webpage |
| `autodiag-france.com` EN/FR | **157** | Public webpage (2025-04-18) |
| `eobdcode.com` thelist / manufacturer / complete | 110 / 95 / 82 | Public webpage |
| `gowtuning.com` (EN + P-kodu) | **95** | Public webpage (2025-08-25) |
| `eobdcode.com/faq/...` EN | **95** | Public webpage |
| `leverandco` Quickshift JSON (lokal) | **61** | Lokal `data/renault/renault_df_dtc_pcode_leverandco.json` |
| `kodobd.ru` (RU) | **46** | Public webpage |
| `webautomotivo.com.br` (PT) | **45** | Public webpage |
| `drive2.ru` (RU) | **40** | Public webpage (forum makalesi) |
| `eobdcode.com` fr guide | **210** | Public webpage (2025-02-13) |
| `objectifmeca.fr` (FR) / `arizakodu.org` (TR) / `firstdiag` (EN) | 18 / 14 / 11 | Public webpage (firstdiag düşük güven) |

**Birleşik sözlük özeti (doğrudan JSON `summary`):**

| Metrik | Değer |
|---|---:|
| Tekil DF kodu (toplam) | **533** |
| DF001..DF1500 içinde | **532** |
| En az bir açıklamalı | **498** |
| 2+ bağımsız kaynakta açıklamalı (`multi_source_unverified`) | **445** |
| OBD P-kodu eşlemesi çıkarılabilen | **153** |
| `openlaunch_unified.sqlite` `dtcs` tablosunda zaten DF kodu olarak var | **95** |
| **DB'de olmayan net-yeni DF satırı** | **438** (532 içinde 437; +1 `DF1681` aralık işaretçisi; 403'ü açıklamalı) |
| DF001..DF1500 sayısal boşluk (gözlenmeyen slot) | **968 / 1500** (yoğunluk %35,5) |
| Aralık dışı işaretçi | **DF1681** (yalnız `drive2.ru` başlığında "DF987..DF1681" aralığı olarak geçiyor; açıklama yok, 1..1500 sayımına dahil edilmedi) |

**Örnek yüksek değerli kayıtlar (gerçek P-kodu / açıklama):**

| DF | P-kodu | Açıklama (birincil) | Kaynak(lar) |
|---|---|---|---|
| `DF001` | `0115` / P0115 | Injection – Coolant temperature sensor circuit / Circuit capteur température d'eau | 21 kaynak, 14+ açıklama |
| `DF004` | `012A` / P012A | Circuit capteur pression suralimentation | 18 kaynak |
| `DF026` | `0201` / P0201 | Cylinder 1 injector control circuit | eobd / gowtuning |
| `DF297` | P2002 | Particulate filter (DPF) | gowtuning / eobd |
| `DF293` | P2264 | Water-in-diesel detector | gowtuning / eobd |
| `DF1001` | `1545` / P1545 | Température amont filtre à particules (upstream DPF temperature control) | eobd FR/EN + gowtuning |
| `DF1020` | `253F` | Engine oil dilution / Dilution d'huile moteur | eobd FR/EN + gowtuning |
| `DF1068` | `0530` / P0530 | Tension capteur pression fluide réfrigérant (A/C pressure sensor voltage) | eobd FR/EN + gowtuning |
| `DF1195` | `047A` | Circuit capt. pression relative filtre à particules | eobd FR faq + guide |
| `DF1252` | `1632` | Circuit électrovanne injecteur filtre particules | eobd FR faq + guide |

**Kalite / çatışma notları:**
- Aynı DF kodu farklı kaynaklarda farklı sistem/alt sistem açıklaması taşıyabiliyor (ör. `DF003`: Spring'te "BRAKE SERVO CIRCUIT LEAK", eobd FR listesinde "Transmission – Alimentation capteur analogique / Phares..." çoklu-sistem satırı, carscode.ru'da "Датчик температуры всасываемого воздуха"). JSON her kaynağın ham açıklamasını `descriptions_by_source` altında saklar; `primary_description` yalnız kısa/okunabilir ilk temiz kaynaktır, çatışma `source_count_with_text` ve çoklu kayıtla görünür. Hiçbiri OEM doğrulaması değildir (`vehicle_verified:false`).
- **Reddedilenler:** Generic SAE P0/P1 kopyaları sözlüğe alınmadı; yalnız DF kodları işlendi. `dot.report` 403, `renaultforums` 202, `aractrafik` 000, Scribd login/paywall ve auto-epc pirated installer paylaşımları alınmadı.
- **"DF001..DF1500 tamamı" iddiası dürüstçe yapılamaz:** açık kaynaklarda gözlenen 532 kod, 1500 sayısal slotun %35,5'idir; DF numaraları OEM'de kesintisiz değildir. Kalan 968 slot ya OEM'de hiç atanmamış ya da kamu dışı CLIP/ASOS verisindedir. Elimizdeki **533 tekil DF + 438 net-yeni DB satırı** bu turda kamu kaynaklarından çıkarılabilen en geniş konsolide kümedir.

### 3.2 2018–2026 Şasi / ECU / DID / Routine Kapsaması — Ne Var, Ne Eksik?

Lokal `data/ddt4all` + DB `ecus.extra.declared_projects` üzerinden hesaplandı (`derived/modern_chassis_coverage.json`, SHA-256 `3cb977fd...ba3707`; `derived/chassis_addressing_2018plus.json`, SHA-256 `f8044c55...47d9a`).

| Model (hedef) | DDT Proje Kodu | ddt4all ECU dosyası | Toplam istek | Data item | DB `dids_pids` satırı | DB `routines` satırı | DB `proxi` satırı |
|---|---|---:|---:|---:|---:|---:|---:|
| **Clio 5** | `XJA` (C1A) | 750 | 1,066,629 | 2,382,984 | 6,394 | 5,297 | 93 |
| Clio 5 Ph2 / C1A Ph2 | `XJAPH2` | 80 | 51,995 | 154,362 | 187 | 322 | 20 |
| **Captur 2** | `XJB` (C1A) | 788 | 790,931 | 1,780,741 | 6,925 | 5,112 | 94 |
| Captur II Ph2 / Symbioz Sweet400 | `XJBPH2` | 175 | 104,088 | 278,714 | 1,454 | 1,067 | 27 |
| **Megane 4 Ph2** | `XFBPH2` | 659 | 898,601 | 2,043,645 | 2,318 | 2,331 | 55 |
| **Austral / Rafale** | `XHN` | 499 | 236,582 | 666,335 | 8,025 | 3,683 | 34 |
| Austral / Rafale Ph2 Sweet400 | `XHNPH2` | 114 | 55,432 | 144,752 | 497 | 324 | 8 |
| **Duster 2** | `X1310` | 226 | 194,303 | 439,784 | 2,675 | 1,592 | 37 |
| Duster ph3 (Duster II Ph3, CLIP) | `XJD` | 398 | 768,279 | 1,642,681 | 5,311 | 3,019 | 84 |
| **Duster 3** (2024+, ADT) | **`P1310` / `HJD`** | **0** | 0 | 0 | 0 | 0 | 0 |
| **Taliant** (Renault Logan III) | **`XJF` / `XJI` ailesi** (ayrı kod yok) | 291 + 408 = **699** | 244,163 + 580,018 | 594,447 + 1,389,731 | 2,594 + 2,707 | 1,778 + 2,133 | 53 + 59 |
| **Sandero 3** | `XJI` (Logan III/Sandero III) | 408 | 580,018 | 1,389,731 | 2,707 | 2,133 | 59 |
| Zoe (C1A-Neo) | `X10PH2` | 356 | 241,720 | 582,436 | 2,016 | 2,043 | 57 |
| Dacia Spring / City K-ZE | `XBG` / `XBGPH2` | 142 / 78 | 52,547 / 46,460 | 116,266 / 136,631 | 1,564 / 669 | 814 / 520 | 15 / 22 |
| **Megane E-Tech (EV)** | `XCB` / `XCBPH2` | 294 / 83 | 102,418 / 39,196 | 340,257 / 108,720 | 3,276 / 358 | 2,727 / 321 | 37 / 13 |
| **R5 (EV)** | `X1316` | 129 | 74,209 | 259,574 | 519 | 603 | 32 |
| **R4 (EV)** | `X1317` | 100 | 47,225 | 162,803 | 331 | 320 | 27 |
| Clio VI (2026) | `X1318` | 20 | 15,633 | 43,321 | 286 | 188 | 10 |
| Arkana | `XJL` / `XJLPH2` | 363 / 54 | 365,423 / 42,915 | 797,770 / 97,789 | 1,817 / 85 | 1,748 / 185 | 68 / 12 |

**Resmî OEM PDF birincil kanıtı (tarihli):**
- `oem_pdf/renault_2022_EURO5_VEH_LIST_V2.pdf` (Renault ASDH, 2022-01-18, 2 sayfa): XJD = DUSTER ph3, XJA = CLIO V, XJB = CAPTUR II / Ph2, XJF = SANDERO III, XJI = LOGAN III / SANDERO III, XCB = MEGANE eTECH ELECTRIC, XHN = AUSTRAL, X1316/X1317 vb.
- `oem_pdf/renault_2025_EURO5_VEH_LIST_V5.3.pdf` (Renault ASDH, üretim tarihi **2026-01-16**, 5 sayfa): ADT platformunda `DJB SYMBIOZ`, `HCB SCENIC E-TECH`, `HJB CAPTUR II PH2`, `P1310 DUSTER III`, `R1310 BIGSTER`, `RHN ESPACE VI`, `X1316 R5/A290`, `X1317 R4`, `X1318 CLIO VI`, `X1325 TWINGO IV`; CLIP BORNEO3 tarafında `XJD DUSTER ph3`, `XJF SANDERO III`, `XJI LOGAN III / SANDERO III`.
- Taliant eşlemesi: Rhombomania proje kodları sayfası `LJF LOGAN ... TALIANT: Nom de la Logan III de Renault sur certains marchés`; Renault kullanıcı kılavuzu Taliant bölümleri `LJF`/`XJI` kodlarıyla. Yani **Taliant için ayrı bir DDT proje kodu yok**; kapsama `XJF` (Renault Sandero/Logan III, 291 ECU) + `XJI` (Dacia Logan/Sandero III, 408 ECU) üzerinden temsil ediliyor. Bu eşleme `vehicle_verified:false`'dir.

**Lokal DDT4ALL/CLIP'te HİÇ olmayan (0 ECU dosyası) 2025–2026 / ADT projeleri:**
`DJB` (Symbioz), `HCB` (Scenic E-Tech), `HJB` (Captur II Ph2), `P1310` (Duster III), `R1310` (Bigster), `RHN` (Espace VI), `X1325` (Twingo IV), `X1326` (Partner Twingo IV), `X1327` (Dacia Logan/Sandero yeni), `X1320` (Dacia C-NEO), `X1324` (Kaptur III/Duster III India), `X82PH3` (Trafic III Ph3), `XDF` (Master IV LATAM) — toplam **13 kod**, hepsi `projects.json` içinde var olsa bile 0 ECU dosyasına sahip / çoğu proje listesinde yok. Bu, 2024+ araçların **ADT / DoIP / cloud** teşhis platformuna kaydığı resmî PDF ile doğrulanıyor (CLIP/DDT4ALL XML kapsaması dışında).

**Türetilmiş şasi addressing/topology (`chassis_addressing_2018plus.json`):**
- 21 modern şasi (XJA/XJAPH2/XJB/XJBPH2/XFBPH2/XHN/XHNPH2/XJD/X1310/XJF/XJI/XCB/XCBPH2/X1316/X1317/X1318/X10PH2/XBG/XBGPH2/XJL/XJLPH2) × `projects.json` `addressing` + `snat/dnat/snat_ext/dnat_ext` → **5,208 satır** (11-bit + 29-bit TX/RX çiftleri; ECU adı + `addr_hex`).
- DB `ecu_topology` ile `(tx_id,rx_id)` çifti karşılaştırması: **2,759 satır** mevcut DB çiftleriyle eşleşmiyor (net-yeni şasi-scope satırı); tekil çift olarak 217 çiftin **119**'u yeni. Kaynak `data/ddt4all/projects.json` SHA-256 manifestte; `vehicle_verified:false`.

### 3.3 Açık Kaynak `0x31` / `0x2E` Yazma Referansları (dCi DPF / Enjektör / Yağ Sıfırlama / EPB)

**Staged:** `derived/write_validations_2018plus.json` (71,129 B; SHA-256 `d6c7d921...7e569d`).
**Kaynak:** lokal `data/ddt4all/ecu-json` (WP29'da `openlaunch_unified.sqlite.routines`'a alınmış ddt4all satırları; bu turda 2018+ şasi dosyaları için süzülüp gerçek `request_hex` ile doğrulandı).
**Sayımlar:** **99 kayıt / 86 tekil `request_hex` karesi** — `oil_reset` 48, `dpf` 20, `injector` 14, `epb` 10, `routine` 7; servis dağılımı `0x2E` 59, `0x31` 40. Tamamı DB'de zaten var (`net_new_db_rows: 0`); bu dosya 2018+ güvenlik referansı için küratörlü alt kümedir.

| Kategori | Temsili gerçek hex (request_hex) | Etiket / ECU | Kapsanan şasiler |
|---|---|---|---|
| **DPF/FAP `0x31`** | **`3101020D`** (Start), `3102020D` (Stop), `3103020D` (Status) | `FAP Regeneration Start/Stop/Status` — MD1CS006_7A00_5P0_V1.0 | XJA, XJB, XJD, XJF |
| DPF/FAP `0x31` | **`31010325`** / `31020325` / `31030325` | HJBPh2 GPF service regeneration start/stop/status, `C1AHSEVO_HR16...HJBPh2_...P1310_S400` | X1310, XJB, XJBPH2 |
| DPF/FAP `0x31` | **`31010325`** | `R_AFS_Routine_START_PARTICLE FILTER REGENERATION` — MD1CS016_7C00_700_29b_V1.0 | XFBPH2, XJA, XJD, XJI |
| DPF/FAP `0x31` | **`31013007`** / `31023007` / `31033007` | Aftersale GPF regeneration start/stop/status — MG1CS180 / EMS3250 | X1310, XJA, XJB, XJI, XHN |
| DPF/FAP `0x31` | **`31010329`** / `31020329` / `31030329` | GasolineFAPRegeneration start/stop/status — EMS3141_0C01_440_29b_V1.0 | X1310, XJBPH2 |
| DPF/FAP `0x31` | **`31010411`** | GPF regeneration start (MMC_HECM_20191218) | XHN |
| DPF config `0x2E` | **`2E012700`** (`DPFManualRegenMMI_CF`), **`2E24960000`** (`CSF - Particulate filter soot mass`) | AMD_Cluster_v1.0 (X1310/XJB/XJF/XJI) / DCM34-P4Dxx (XJD) | X1310, XJB, XJF, XJI, XJD |
| **Yağ sıfırlama `0x31`** | **`31010102`** (Start), `31020102` (Stop), `31030102` (Status) | `RoutineControl.Oil drain reset_*` — Cluster C1A_CMFB_15-40ph2_V2.7 | XFBPH2, XJA, XJB |
| Yağ sıfırlama `0x31` | **`3101500200`** / `3102500200` / `3103500200` | `Oil drain reset_V2` — Cluster C1AHS_DB_V4.01 (XCB/XHN) ve AMD_Cluster_v1.0 (X1310/XJB/XJF/XJI) | XCB, XHN, X1310, XJB, XJF, XJI |
| Yağ sıfırlama `0x31` | **`31015002`** (`OilDrainReset_V2` Start), `31025002` (Stop), `31035002` (Status) | AMD_Cluster_v2.10 / Cluster_10EV_C1A_RUN1 / C1A_RUN2_V1.2 | XJA, XJB, XFBPH2, XJL, X1316, X1317 |
| Servis reset `0x31` | **`3101500500`** / `3102500500` / `3103500500`, `31015005` / `31015005` | `RoutineControl.Service reset_Start` / `ServiceReset_V2` | XCB, XHN, X1310, XJB, XJF, XJI, XJA |
| Yağ config `0x2E` | **`2E012C0000`**, **`2E012C000F`** (`MSCOilChgWarningThresholdKM_CF`), **`2E012B00`** (`OilLevelPresent_CF`) | Cluster C1AHS_DB_V4.15 (XCB/XHN), AMD_Cluster_v1.0 (X1310/XJB/XJF/XJI), Cluster_L1_L2_v5.05 (XJD) | XCB, XHN, X1310, XJB, XJF, XJI, XJD |
| Yağ config `0x2E` | **`2EFD1600`** | `DataWrite.Reset the amount of fuel inside the engine oil` — EMS3161_0902_430_V1.1 | XFBPH2, XJA, XJB, XJD, XJL |
| Yağ/DPF config `0x2E` | **`2E001200`** (`E_B_OilPressureFailureInhibition`), **`2E010484`** (`E_U_RegenVolt_low_thd`) | USM_C1A_3.5 | XJA, XJB |
| **Enjektör kodu `0x2E`** | **`2EFD0D0000000000000000`** … **`2EFD100000000000000000`** (silindir 1–4, 10 sıfır payload placeholder) | `DataWrite.Factory correction of the injector - cylinder 1..4` — DCM34-P4Dxx_J92_X52_X67_X98_X87_X79ph2_XJD_V01 | XJD (Duster ph3) |
| Enjektör kodu `0x2E` | **`2EFD2100...`** … **`2EFD2400...`** (uzun sıfır placeholder) | `DataWrite.Injector recalage - cylinder 1..4` — DCM34 | XJD |
| Enjektör `0x2E` | **`2EFD6500`** / `2EFD6501` | `DataWrite.Injector parasitic resistance reset` — INE-RSA00_9000_321/340_11b | XJA, XJB, XJD |
| Enjektör `0x2E` | **`2E20190000`**, `2E20300000`, `2E203F0000`, `2E20410000` | Adaptasyon faktörleri (injection time offset/factor) — EMS3250 / MG1CS180 | XHN, X1310, XJA, XJB, XJI |
| Enjektör toplu | `3BAD00...` (`WriteData.InjectorCode.All`, servis `0x3B`) | DCM34-P4Dxx ... XJD (istenen `0x31`/`0x2E` dışı, not olarak) | XJD |
| **EPB `0x2E`** | **`2E4D2D00`** (`EPB_SwitchOnLed`), **`2E4D2E00`** (`EPB_ApplyBothActuator`), **`2E4D2F00`** (`EPB_ReleaseBothActuator`) | ESC_CMFB_C1A-UDS_EPBi_V1.8 | XFBPH2, XJA, XJB |
| EPB config `0x2E` | **`2E02200000`** (`EPB.ConfigurationMode`), **`2E021300000000000000`** (`EPB.VehicleConfiguration`) | APB_C1A_V1.31 / ESC_CMFB_C1A-UDS_EPBi_V1.1 | XJA, XJB |
| EPB config `0x2E` | **`2E010A00`** (`ParkingBrakeType_CF`), **`2E021400`** (`EPB.Studies_CAN_Frames`) | AMD_Cluster_v1.0; ESC_CMFB_C1A-UDS_EPBi_V1.1 | X1310, XJB, XJF, XJI, XJA |

- **EPB `0x31` servis rutini bulunamadı:** modern ddt4all kategorilerinde EPB için `0x31` satırı 0; lokal veride EPB service/retract işlemleri `0x2E` `IOCTRL`/config DID'leriyle temsil ediliyor. Forumlarda (RenaultSportClub, 2024-05-30) Clio 5/Captur 2/Megane 4 vb. için pedallar + EPB butonuyla manuel service modu tarifi var, ancak yayınlanmış bir `0x31 0x01 <RID>` hex karesi yok — Ölü-Uç/eksik olarak işaretlendi.
- **PyRen senaryoları:** lokal `data/renault/pyren/pyren/scen_ecri_fap5.py` (DPF), `scen_ecri_calinj1.py` / `scen_ecri_paraminj1.py` (enjektör kalibrasyon), `scen_ecri_generique2.py` mevcut; SHA-256'ları `write_validations_2018plus.json.meta.pyren_scenario_refs` içinde. Bu dosyalar sabit hex içermez; çalışma anında CLIP `Scenarium` XML parametrelerini okur (bu yüzden tek başına hex doğrulaması sayılmadı).
- **Enjektör payload uyarısı:** `2EFD0D..`/`2EFD2100..` gibi DID'lerde DID adresi gerçektir; sondaki `00` baytları kullanıcının gireceği 6/12/16 haneli enjektör kodunun placeholder'ıdır. Sabit bir kod değeri olarak yorumlanmamalıdır; yazmadan önce `0x22` ile mevcut kod okunup SHA-256 yedek alınmalıdır.

### 3.4 DDT2000data.zip, Klonlar ve Diğer Bulgular

- **`DDT2000data.zip`** (Google Drive, 355,127,851 B): 9,210 dosya; 4,323 XML; **3,085 ECU XML**; `vehicles/` altında 4,555 dosya / 174 şasi klasörü. En yeni ECU XML tarihi **2022-10-25**; lokal `data/ddt4all` (5,674 JSON, 2023+ dosyalar dahil) ile karşılaştırmada yalnız **10** ECU basename'i lokal korpusta yok (eski `UCH_-_M2S_v9.0_et_+`, `X54_Bosch_5.3...`, `X64_Bosch5.3...`, `eculist` vb.). Zip içinde `failures/*` altında **0 DF kodu** var; modern ADT projeleri (P1310/HCB/HJB/X1325...) yok. Net katkı: doğrulama/referans arşivi; ana veri lokal ddt4all'da zaten daha yeni.
- **`alexccastelo/renault_dacia_ddt4all`** (commit `4fe72b0128d17486d02ef0a8b90c721acbed6518`, 2026-05-07, GPL-3.0, 237 dosya): ddt4all v3.0.8 dönemi fork; 116 py, 14 `.po`/`.mo`, 2 PDF; **ECU XML veritabanı içermiyor** — tool/reference only.
- **`KarelSvo/ddt4all-5.6.0`** (commit `fcca5f3fda971c12d71926ca6826be2799452bbc`, 2025-08-04, lisans dosyası yok = `unlicensed-public-github`, 99 dosya): Python2 ddt4all 5.6.0 fork; yalnız kod/çeviri — tool/reference only.
- Resmî Renault ASDH PDF'leri (2022 V2 ve 2026-01-16 tarihli 2025 V5.3) 2018–2026 şasi kodları ve yeni ADT projeleri için tarihli birincil kanıt sağladı; DID/routine tablosu içermiyor.

---

## 4. Staging Dosyaları ve SHA-256

Kök: `/home/kemal/Desktop/openlaunch-tr/data/staged/wp33_remaining_gaps/renault_dacia/` (gitignored; `git check-ignore` doğrulandı).
Manifest: `manifest.json` (tüm dosyalar `vehicle_verified:false`, `url/repo`, `commit`, `license`, `counts` ile).

| Dosya | Boyut (B) | SHA-256 |
|---|---:|---|
| `web/arizakodu_tr.html` | 53,922 | `0be8368c0e97baf48990cf2a776f4ebdb8216ebb5975d6ec80fc8bc3ba8f7bba` |
| `web/autodiag_en.html` | 405,145 | `3ef542be3574e6a26d3a57f403378c623a53fa96deb4ba72d15f662e78d2a996` |
| `web/autodiag_fr.html` | 437,609 | `0091ae69ffb8e7a36342c9889616ddb2f2569155e82f487a5a09e7478bb41002` |
| `web/carcoding_df.html` | 36,417 | `e9723d27c9a3efdf3cd5ffd43e139fa6421620c2f21bdd34e7da6aacd698e67e` |
| `web/carcoding_tr.html` | 36,524 | `2a39d857b70b46e82928b2cff8e4f3ac4dd15623e407208ea1082b60b84c7829` |
| `web/carscode_ru.html` | 144,628 | `36909b4df99b59423b13bd6f6f3ed3e3ddf3f3c019692a239cdf564a4dce6a02` |
| `web/drive2_ru.html` | 133,067 | `7a563df413a04d7782b65e28f13382fee5b2a9cbf70c39d7adbf71bc4dd5ee27` |
| `web/eobd_complete.html` | 39,684 | `6af29307b56a521fd3fc2a663e51a2de7b120b952faa7964bcdf487e8570f0f6` |
| `web/eobd_en_faq.html` | 27,202 | `3074441e0229bc55ba6c9ccac8814632c840563bdaf816d9e15b782061eece4f` |
| `web/eobd_fr_faq.html` | 97,988 | `a461375039cc8d32f60e95d60fbe7130bb6d3ec10c95348a9bf4148b996dca4b` |
| `web/eobd_fr_guide.html` | 80,280 | `900a11b0b1b94d05264b1ad4bf25d957f4b6decea8bce08a28994e507db6036a` |
| `web/eobd_manufacturer.html` | 30,888 | `935dda4580c630f8c22dd9ea1c2b706d288cd872910fdfe41bd8ba15c707cdb8` |
| `web/eobd_thelist.html` | 40,945 | `15279363f8dd8063c8d7dd243f0f78f34d327037baf54e77c7bd62ddb4c41432` |
| `web/firstdiag.html` | 193,428 | `fcf09762d4d61a304af45956e56a3fc1ee4cf2aefff61fd75115fa46eb506e0e` |
| `web/gowtuning.html` | 251,348 | `819af524433f44b25ca1fb5a2d3eccecc230970bb3c3ee64ece8925dcf1185ca` |
| `web/kodobd_ru.html` | 452,347 | `7233e62a2d99295fa9630aa02822d38859241bd906a4430a13ad42bba68503d5` |
| `web/obd2codes_ru.html` | 214,943 | `4af0765cdfd08863421039b9402f07c8d804e64da5fd2598e82a505c0d31fd0f` |
| `web/objectifmeca.html` | 60,676 | `765289d9969ffb42b53be2dfa8622c6f5a564c3457b47b6e48275cf5ee88d8a7` |
| `web/rhombomania_codes.html` | 159,167 | `5d99b689cbee309f776ee639e60672a27fa10da62c4fdabfb61ee58358c16425` |
| `web/sansdetour.html` | 319,707 | `822339529e43d38b17cef11d9bca9d10094c3152438d38b26e5439805f9f2763` |
| `web/webautomotivo.html` | 482,878 | `fd0e2b70addb9070d7f04653fcca19486207d31806b1c9610d164f06f0a1e3ac` |
| `oem_pdf/renault_2022_EURO5_VEH_LIST_V2.pdf` | 505,508 | `cdde32e77eb4c6521d359f9757301c0298fa13a56b7a0e267ab9f2980380e003` |
| `oem_pdf/renault_2025_EURO5_VEH_LIST_V5.3.pdf` | 328,489 | `c1a8e21a60787a987f20105d7bf26711c5fa0bf22b5bde6454cf56a3b9b9da94` |
| `ddt2000/DDT2000data.zip` | 355,127,851 | `5ff1abc7fb59c131981bc2b9e8689c750edad6eb7dc204704dd29ad0482ef705` |
| `derived/df_dictionary_merged.json` | 3,161,010 | `69e0801692b6c86288cbad1dd8a4c94a27fcc9dfa0d0ea49d89acf74b88dc425` |
| `derived/df_dictionary_merged.csv` | 63,427 | `95153c43e7bd3488f2a82a6f41faad4ea425b8f5afcca356d12ed0af74b25ec1` |
| `derived/write_validations_2018plus.json` | 71,129 | `d6c7d921769517e253f01c5b97428cf4db0a230742eddcbf323cc5d9e097569d` |
| `derived/chassis_addressing_2018plus.json` | 1,963,108 | `f8044c557208086b89875d7800cf2148707e72b2230dde2db5d8bdb16ad47d9a` |
| `derived/modern_chassis_coverage.json` | 5,460 | `3cb977fd9fa2afd4c4e983292bcd534ace84fe7f5a17abf2439bfb7e05ba3707` |

**Git klonları (manifest `repositories`):**

| Dizin | Repo / Commit | Lisans | Boyut (git dahil) | Not |
|---|---|---|---:|---|
| `repos/renault_dacia_ddt4all` | `https://github.com/alexccastelo/renault_dacia_ddt4all` @ `4fe72b0128d17486d02ef0a8b90c721acbed6518` | GPL-3.0 (`license.txt`) | 43,019,317 B | 237 dosya; tool-only, ECU DB yok |
| `repos/ddt4all-5.6.0` | `https://github.com/KarelSvo/ddt4all-5.6.0` @ `fcca5f3fda971c12d71926ca6826be2799452bbc` | unlicensed-public-github | 2,230,691 B | 99 dosya; tool-only, ECU DB yok |

> Toplam staging ~410 MB (355 MB'ı DDT2000data.zip). Manifest `files` 29 dosya (24 indirilen + 5 türetilmiş), `repositories` 2; **indirilen artefakt = 26** (21 HTML + 2 PDF + 1 ZIP + 2 repo), türetilmiş = 5.

---

## 5. Ölü-Uç Defteri (Dead-End Ledger — 2026-12-28)

| Hedef / OEM | URL / Kaynak | Kanal | Durum / Sebep | Tarih |
|---|---|---|---|---|
| Renault DF listesi | `https://dot.report/dtc/DF0` | Web (dot.report) | **HTTP 403** engel sayfası (14,771 B HTML); bypass edilmedi | 2026-12-28 |
| Renault DF listesi | `https://renaultforums.co.uk/threads/renaul-df-code-list.405562` | Forum | **HTTP 202 anti-bot challenge** (5,037 B); bypass edilmedi; aynı domaindeki attachment PDF de denenmedi | 2026-12-28 |
| Renault DF listesi (TR) | `https://aractrafik.com.tr/renault-df-ariza-kodlari-nelerdir` | Web (TR) | **curl HTTP 000 / bağlantı başarısız** (0 B) | 2026-12-28 |
| Renault DF PDF'leri | `https://www.scribd.com/document/912354216/Renault-Df-Codes` (ve diğer Scribd kopyaları) | Scribd | **Login/paywall gated**; fetch edilmedi (politika) | 2026-12-28 |
| DDT2000 yazılım/database arşivi | `http://www.auto-epc.org/showthread.php?tid=10479` | Forum (warez) | **Korsan/paywall DDT2000 installer paylaşımı**; politika gereği fetch edilmedi | 2026-12-28 |
| Renault 2024+ ADT projeleri (P1310, HCB, HJB, DJB, RHN, R1310, X1325...) DID/routine XML'i | GitHub / DDT4ALL / ddt2000data / forums (çok dilli tarama) | GitHub + FR/RU/TR/PL forum + Drive | Kamuya açık **ECU XML/DID/routine veri tabanı yok**; yalnız resmî PDF'te şasi kodu var; DDT2000data.zip 2022-10-25'te duruyor | 2026-12-28 |
| Renault/Dacia EPB `0x31` servis rutini hex karesi | RenaultSportClub / diag forumları / ddt4all modern kategorileri | Forum + lokal DB | Lokal `0x31` EPB kategorisi **0 satır**; forumlarda yalnız manuel pedal/buton prosedürü var, hex yok | 2026-12-28 |
| Kalan DF001..DF1500 slotları (968 sayısal boşluk) | Kamu DF listeleri (9+ kaynak) | Web + lokal | Kamu kaynaklarında gözlenmeyen slotlar için açık OEM tablosu yok; CLIP/ASOS lisanslı veri gerekli | 2026-12-28 |

---

## 6. Dürüst Sınırlar (`vehicle_verified: false`)

1. **Hiçbir araç/bench doğrulaması yok:** Tüm DF açıklamaları, P-kodu eşlemeleri, TX/RX addressing tabloları ve `0x31`/`0x2E` hex kareleri yalnız yazılım/XML/web parse kanıtıdır (`vehicle_verified:false`). Gerçek ECU davranışı, `0x27` security access, NRC'ler ve yazma kabulü test edilmedi.
2. **DF sözlüğü "tam DF001..DF1500" değildir:** 533 tekil kod (532'si 1..1500) vardır; 968 sayısal slot gözlenmedi. Açıklamalı 498 koddan yalnız 445'i 2+ kaynaklı; 153'ünde P-kodu var; 35 kod açıklamasız. Bazı kamu sayfaları SEO/AI üretimi olabilir (özellikle `firstdiag`, `objectifmeca`, `arizakodu` tek-kaynak kayıtlar); çatışmalar JSON'da açıkça korunmuştur. `DF1681` yalnız bir makale başlığındaki aralık işaretçisidir (gerçek kod açıklaması değildir).
3. **Spring CSV normalizasyonu:** Dacia Spring CSV'lerindeki 273 DF kodunun bir kısmı DB'de sayısal DTC kodu altında, DF metni `description` içinde duruyor; bu turda kanonik DF sözlüğe taşındı ancak `vehicle_verified:false` ve tek-kaynak (İngilizce kısa açıklamalar) olarak işaretlendi.
4. **2018+ kapsama boşluğu:** Lokal DDT4ALL'da Clio 5 (XJA 750), Captur 2 (XJB 788), Megane 4 Ph2 (XFBPH2 659), Austral (XHN 499), Duster II (X1310 226) / Duster ph3 (XJD 398), Sandero 3 (XJI 408) + Taliant'ı temsil eden XJF 291, Megane E-Tech (XCB 294), R5 (X1316 129), R4 (X1317 100), Zoe (X10PH2 356), Spring (XBG 142) geniş kapsanıyor; ancak **Duster III P1310 (0), Scenic E-Tech HCB (0), Captur II Ph2 HJB (0), Symbioz DJB (0), Bigster R1310 (0), Espace VI RHN (0), Twingo IV X1325 (0), X1326/X1327/X1320/X1324/X82PH3/XDF (0)** lokal DDT4ALL'da yok. Resmî 2025 V5.3 PDF bunların ADT platformuna taşındığını doğruluyor; DID/routine tabloları kamuya açık değil.
5. **Taliant kod belirsizliği:** Taliant için ayrı DDT proje kodu yok; Rhombomania + Renault kullanıcı kılavuzu `LJF`/`XJF`/`XJI` ailesine işaret ediyor. Bu bir korelasyon kanıtıdır, ECU liste eşlemesi araç VIN/bench ile doğrulanmalıdır. `obdtester` Taliant sayfası çelişkili EV ECU sonuçları verdiği için staging'e alınmadı.
6. **Yazma referansları:** 99 kayıt zaten `openlaunch_unified.sqlite.routines` içinde (WP29 ddt4all); bu turda net-yeni DB satırı değildir ve hiçbiri `0x27`/güvenlik erişimi veya araç durumu açısından doğrulanmadı. Enjektör `0x2E` DID'lerindeki sıfır payload placeholder'dır; gerçek enjektör kodu kullanıcı tarafından girilmelidir.
7. **DDT2000data.zip:** 2022-10-25 öncesi ECU XML'leri içeriyor; lokal `data/ddt4all` ile karşılaştırmada yalnız 10 eski basename yeni; DF kodu içermiyor (`failures/*` 0 DF). Modern ADT projeleri için faydası yok; lisansı açık değil (kişisel/ticari olmayan gitignored kullanım).
8. **Klonlar:** İki ddt4all fork'u yalnız araç/kod içeriyor, ECU XML veritabanı taşımıyor; `KarelSvo/ddt4all-5.6.0` lisans dosyası içermiyor.
9. **Lokal URL ledger:** Bu ajan `url_ledger.py sync` çalıştırmadı; `manifest.json` içindeki 40 `NEW_URL` ve 7 `SKIP` URL entegrasyon adımında işlenmelidir. İki reponun `tools/url_ledger_tool_refs.json`'a `DOWNLOADED_TOOL_OR_REF` olarak eklenmesi gerekir (aksi hâlde `--strict` sync hata verir).

---

## 7. Çözüm-Öncelikli Sonraki Adım (WP30 Kuralı §8)

1. **Lokal entegrasyon (ayrı uygulama ajanı):**
   - `derived/df_dictionary_merged.json` / `.csv` içindeki **438 net-yeni DF kodunu** (`vehicle_verified:false`, `confidence:community_multi_source_unverified`, kaynak URL'leri `sources`/`extra` ile) `openlaunch_unified.sqlite.dtcs`'e aktar; `DF1681`'i açıklamasız aralık işaretçisi olarak filtrele veya `scope="range_marker"` ile işaretle. Dacia Spring CSV'lerinden gelen 273 DF kodunu kanonik code olarak ekle.
   - `derived/chassis_addressing_2018plus.json` içindeki **2,759 net-yeni şasi-scope `ecu_topology` satırını** (21 şasi; 11-bit+29-bit TX/RX) yükle; 119 tekil yeni çift olduğunu, satırların şasi kapsamına göre çoğaldığını `extra.chassis` ile belgele. `vehicle_verified:false`.
   - `derived/write_validations_2018plus.json` içindeki 99 kaydı (86 tekil hex) yalnız referans kütüphanesi/`RealWrite` arka planı için kullan; otomatik gönderim yok.
   - `tools/url_ledger_tool_refs.json`'a `alexccastelo/renault_dacia_ddt4all` ve `KarelSvo/ddt4all-5.6.0` için `DOWNLOADED_TOOL_OR_REF` ekle; ardından `url_ledger.py sync --strict` ile 40 NEW_URL'i ledger'a işle.
2. **Gerçek araç/bench doğrulaması (yasal, öncelik sırası):**
   - Kendi aracında/atölye bench'inde `SafetyMode::RealWrite` + canlı-VIN yedeği + SHA-256 pre-write log ile önce **okuma** (`0x22` ile enjektör kodları, DPF soot mass, oil dilution) al; ardından yalnız onaylı servis prosedüründe `3101020D`/`31010102`/`31015002`/`2E4D2E00`/`2E4D2F00` gibi kareleri test et. `0x27` seed/key (Renault/Dacia) doğrulanmadan yazma yapma.
   - `0x31`/`0x2E` EPB service rutini ve Duster III/Scenic E-Tech/HJB gibi ADT projeleri için **yasal kanal:** Renault ASOS / RMI (EU Reg. 2018/858) aboneliği üzerinden CLIP/ADT erişimi; ADT `DoIP` / `J2534` kullanımı; resmî `a5o.public.asdh.aws.renault.com` dokümanlarıyla şasi-tool eşlemesini tarihli doğrula. Kamuya açık DDT2000/DDT4ALL XML kopyaları 2022 sonrası ADT araçlarını kapsamıyor; korsan/paywall DDT2000 paylaşımları kullanılmayacak.
   - Pasif/aktif kendi araç loglarını `WP31_DEBUG_TELEMETRY_AND_DELPHI_SNIFF_PLAN.md` kapsamında topla (J2534/DoIP veya OBD-II pasif CAN sniff) ve `replay_ecu.py` ile sanitize fixture üret; yeni ADT projelerinin DID/routine tablolarını bu yasal loglardan çıkar.
3. **DF sözlüğünü OEM seviyesine çıkarmak:** Kalan 968 sayısal slot için lisanslı Renault CLIP/ASOS DTC tablosu (RMI aboneliği) veya yetkili servis erişimi gerekir; açık kaynaklarda bu boşluk kapatılamaz. Elde edilen 532 kodu `dtcs` aramasında DF kodu + P-kodu alias'ı ile kullanıma aç; her DF kaydında `source`, `license`, `confidence`, `vehicle_verified:false` koru.
4. **Test/doğrulama kapıları:** Entegrasyon sonrası `python3 -B tools/sync_data.py --strict`, `python3 -B tools/url_ledger.py sync --strict`, `python3 -B tools/test_unified_sqlite.py` ve `verify_16gb_deterministic.py` çalıştırılmalı; yeni staged dosyalar `file_ledger`/`data_tags` ile `INGESTED`/`EXTERNAL_TOOL` olarak işaretlenmeli; `data/` dışına blob çıkmamalı.

---

## 8. TRACK_STATS

TRACK_STATS {"track":"renault_dacia","files_downloaded":26,"new_records_est":3197,"verified_hex_or_dtc":618,"dead_ends":5,"report":"docs/WP33_HUNT_RENAULT_DF_2018PLUS.md","new_urls":["https://drive.usercontent.google.com/download?id=1gkH252wx66UCR--M3W9KnP3fyYgiXbAi&export=download&confirm=t","https://carcoding.app/en/fault-codes/make/renault/df","https://dot.report/dtc/DF0","https://dot.report/dtc/DF004","https://eobdcode.com/en/magazine-en/list-of-renault-fault-codes-df-complete-guide","https://eobdcode.com/en/magazine-en/the-renault-fault-code-list-in-df","https://eobdcode.com/en/magazine-en/renault-df-fault-code-list-manufacturer-fault","https://eobdcode.com/faq/la-liste-code-de-defaut-renault-en-df","https://eobdcode.com/faq/renault-en-df-fault-code-list-manufacturer-fault","https://eobdcode.com/code-de-defaut/liste-des-codes-de-defaut-renault-df-guide-complet","https://firstdiag.com/blog/renault-can-clip-error-codes","https://gowtuning.com/renault-df-codes-list","https://renaultforums.co.uk/threads/renaul-df-code-list.405562","https://www.renaultforums.co.uk/attachments/df-to-p0-codes-pdf.106833/","https://obd.avto.pro/makers/renault/df001/","https://kodobd.ru/oshibki-renault","https://carscode.ru/obd2/zavodskie-kody-oshibok-renault","https://obd2.su/trouble_codes/renault/df001","https://motorcarsoft.com/viewtopic.php?t=14292","https://drive2.ru/l/478692454313230839","https://drive2.com/l/478692454313230839/","https://sans-detour.com/tous-les-codes-defaut-renault","https://obd2-codes.ru/renault","https://loja.webautomotivo.com.br/renault-dtc-protocolo-p","https://img1.wsimg.com/blobby/go/9f11cc6f-a645-4f71-bee4-e3848f35abf2/downloads/wategesikow.pdf","https://autodiag-france.com/en/blogs/infos/la-liste-complete-des-codes-defaut-renault-comprendre-et-diagnostiquer-efficacement","https://autodiag-france.com/blogs/infos/la-liste-complete-des-codes-defaut-renault-comprendre-et-diagnostiquer-efficacement","https://aractrafik.com.tr/renault-df-ariza-kodlari-nelerdir","https://arizakodu.org/renault-df-ariza-kodlari","https://carcoding.app/ariza-kodu/marka/renault/df","https://objectifmeca.fr/diagnostic-pannes/liste-code-defaut-renault-dtc","https://a5o.public.asdh.aws.renault.com/documents/2022_EURO5-VEH_LIST_V2.pdf","https://a5o.public.asdh.aws.renault.com/documents/2025_EURO5-VEH_LIST_V5.3.pdf","https://a5o.public.asdh.aws.renault.com/documents/2023_EURO5-VEH_LIST_V3.pdf","https://obdtester.com/da/rencom-eculist/renault/taliant_ph1_[2020_2022]","https://renaultfans.info/daten/entwicklungscodes","http://rhombomania.online.fr/ressources/codes/4_codes-XAA/codes_XAA.htm","https://github.com/alexccastelo/renault_dacia_ddt4all","https://github.com/KarelSvo/ddt4all-5.6.0","https://tuning.wales/wiki/a/ddt4all-and-community-renault-diagnostic-parameter-tools"]}
