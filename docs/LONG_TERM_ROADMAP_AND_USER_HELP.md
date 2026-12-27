# OpenLaunch-TR — Uzun Vadeli Yol Haritası, Kesin Durum & Kullanıcı Destekli Eksikler Rehberi

> **Tarih:** 2026-12-27  
> **Kural:** Abartı yok, sahte `%100` yok. Her satır canlı `data/openlaunch_unified.sqlite`, `git log` ve doğrulanan test sonuçlarına dayanır.  
> **Tüm dış/açık veriler:** `vehicle_verified: false` (gerçek araçta doğrulama gelene kadar).

---

## 1. Şu An Nerede Duruyoruz? (Anlık Gerçek Tablo)

| Katman | Durum | Gerçek Kanıt / Not |
|---|---|---|
| **WP27 (5 worktree)** | 🟡 `main`'e merge edildi (`078895c`), final doğrulama/kapanış çalışıyor | `freeze-frame-db`, `flight-recorder`, `verify-session --promote`, `inline-sgw-sfd`, `doip-hsfz-canfd` |
| **WP28 (4 izole worktree)** | 🟡 **3/4 dal commit edildi**, 1 dal (`wp28-3`) aktif bitiyor | `wp28-1` (`78d3d64`: KWP 2-byte `0x14`, UDS `clear_dtcs_group`, `PreflightProfile`, `IoControlGuard`) · `wp28-2` (`a674120`: FCA `MM10JA` + Ford `sid206`/`F111` + meşru VAG SFD `0x29 0x08`) · `wp28-4` (`9a6275b`: `byo_import.py` `CODED-CONST` bug fix + `.odx-d` + `mcd-extract` JSON) · `wp28-3` (SQLite `routines-db` + `actuation.rs` köprüsü — çalışıyor) |
| **WP29 Derin Denetim & Çok Kanallı Av** | ✅ **6/6 rapor tamamlandı** | `WP29_AUDIT_LOCAL_EURO_OEM.md`, `WP29_AUDIT_LOCAL_ASIAN_GLOBAL.md`, `WP29_HUNT_EURO_LCV_YEARS.md`, `WP29_HUNT_ASIAN_FORD_YEARS.md`, `WP28_README_TRUTH_MATRIX.md`, `WP29_FULL_INGEST_AND_README_PLAN.md` |
| **WP29 Tam Uygulama (Sıradaki)** | ⬜ `WP27` + `wp28-3` biter bitmez tek geçişte çalıştırılacak | `OBDb` 160K+ formül, `psa-re` 6K+ formül, `cbf_parsed` 17K+ formül, `ecu_topology` `401 → 3.000+`, `ddt4all` dedup `0x14/0x2E/0x2F/0x31/autoidents`, ~600 `"not wired"` dosyanın tamamının SQLite'a alınması, `web_url_ledger` (1.323 URL / 599 repo), `elm327.rs` `vLinker FS` CAN-FD false-positive düzeltmesi, `README.md` + `README.tr.md` yıl-yıl yeniden yazımı |

---

## 2. "Lokaldeki Dosyaların Hepsinden Emin miyiz?" — Dürüst Cevap

**Hayır, şu anki (`WP27`) SQLite hâlinde henüz %100 emin değiliz — ve tam olarak neyin eksik olduğunu sayısal olarak bulduk:**

1. **Dosya sayısı olarak takip var:** `file_ledger` (`33.999` dosya) ve `dataset_ledger` (`282` klasör) diskte kaç dosya olduğunu biliyor (`unaccounted = 0`).
2. **İçerik/sütun doğruluğu olarak 3 gerçek açık yakalandı (WP29 kapatacak):**
   - **Formül kaybı:** `OBDb` (160.416 sinyal), `psa-re` (19.041 satır), `mercedes/cbf_parsed` (17.105 ölçek/enum), `hondascan` (3.607 denklem), `subaru-dit` (564 PID / 719 dönüşüm) dosyalarının içinde gerçek formül/birim var ama ingestor bunları `formula = NULL` bırakmış.
   - **Kısmi okuma / topoloji kaybı:** `ecu_topology` şu an sadece `401` satır; diskteki `ddt4all`, `psa-re`, `pypsadiag`, `OBDb`, `css-vehicle-can-dbc`, `sensei-caruspex`, `meatpi-wican`, `bmw.sqlite.routing`, `FORScan`, `gds4all` içinden **3.000+ gerçek TX/RX ECU çifti** daha çıkarılacak.
   - **`"not wired / deferred"` karantina kaçağı:** `QUARANTINED` içindeki `1.529` dosyanın ~`600+` tanesi gerçekten bozuk değil, önceki turda ertelenmiş gerçek teşhis dosyaları (`provrb-obdium` `4.655` DTC, `mytrile` `3.070`, `pyobd` `2.066`, `56` JejuSoul EV PID CSV, `184` Caruspex CSV, `44` OVMS JSON, `11` `.dbc`, `7` `.xlsx`, `221` VAG `.lbl`, `518` `gds4all` `SystemTree` XML). WP29'da **`"not wired"` / `"deferred"` gerekçesi yasaklanacak (`exit 1`)** ve bu dosyaların tamamı işlenecek.
   - **Sentetik / placeholder sızıntısı:** `erdesigns-delphi-obd` (`0x0301..0x0305`), `openRS_` (`CAN_0XTBD_*`), `beemuu` (`[UNVERIFIED placeholder]`), `zoeweb` (`DUMMY`), `mazda3` (`FFFFFF MZ Dummy`), `gds4all/TESTN0.xml` kayıtları `tier = 'synthetic_placeholder'` ile canlı araç akışından tamamen ayrılacak.
3. **Veri *doğruluğu* (gerçek arabada çalışıp çalışmadığı):**
   - `data/openlaunch_unified.sqlite` içindeki **1.310.831 satırın tamamı `vehicle_verified = 0`**.
   - Bunun sebebi açık kaynak/forum verisinin yalancı olması değil; **henüz gerçek bir araca takılıp `verify-session --promote` ile onaylanmamış olmasıdır**.

---

## 3. Uzun Vadeli Yol Haritası (Aşama Aşama)

| Faz | Hedef | Bitti Kriteri |
|---|---|---|
| **Faz 1 — WP27 + WP28 Kapanışı** (Hemen) | Protokol doğruluğu + aktif yazma/silme güvenliği | `KwpClient::clear_dtcs` 2-byte `0x14`, `PreflightProfile`, `IoControlGuard`, `MM10JA`/`sid206` `0x27`, `routines-db`, `byo_import.py` `CODED-CONST` fix, `elm327.rs` `vLinker FS` CAN-FD fix |
| **Faz 2 — WP29 Sıfır-Kaçak Veri & URL Defteri** (Hemen sonra) | Lokal verinin %100'ü eksiksiz + sıfır tekrar web | `OBDb`/`psa-re`/`cbf_parsed`/`hondascan`/`subaru-dit` formülleri dolu, `ecu_topology >= 2.500+`, `ddt4all` dedup `0x14/0x2E/0x2F/0x31/autoidents`, `0` `"not wired"` dosya, `web_url_ledger` (1.323 URL / 599 repo) `--strict` |
| **Faz 3 — Gerçek README & Yıl-Yıl Matris** (WP29 ile birlikte) | Dürüst dokümantasyon | `README.md` + `README.tr.md` güncel sayılar + kablo sınırları + 12 marka × 4 yıl dilimi (`<2004`, `2004–2017`, `2018–2023`, `2024–2026`) |
| **Faz 4 — İlk Saha Testleri (Donanım Gelince)** | `vehicle_verified: 0 → gerçek` | `vLinker FS USB` + `MultiECUScan 6'lı set` ile 3–5 farklı gerçek araçta önce `--mode real` (salt-okunur) + `sessions/` kara kutu kaydı → `verify-session --promote` (`data/verified_overlay.sqlite`) |
| **Faz 5 — Aktif Servis & Yazma Doğrulaması** | Launch-seviyesi atölye işlemleri | Önce eski/tezgâh (bench) ECU'da veya güvenilir referans araçta `--allow-clear-dtc` (`0x14`) → ardından `--allow-write` (yağ sıfırlama, EPB, akü kaydı, enjektör, DPF, PROXI) Delphi DS150E ile çapraz karşılaştırmalı doğrulama |
| **Faz 6 — Yeni Nesil Kablolar & BYO Veritabanları** | 2018–2026 tam erişim | Fiziksel `12+8` (FCA) + `16+32` (Renault) SGW bypass + `FT232RL KKL` (`<2004` VAG) + `ENET` (BMW DoIP) + `CAN-FD` VCI (2023+ Ford/HKMC/VAG/Honda) + kullanıcının meşru BYO OEM veritabanları |

---

## 4. Senin Bakabileceğin / Meşru Yoldan Bulabileceğin Eksikler (Teknik Adlarıyla)

Açık kaynakta gerçekten **olmayan**, şifreli/özel (proprietary) veya sunucu imzalı olan kalemler aşağıdadır. Bunlardan herhangi birini **meşru lisanslı/kendi verin** veya **açık teknik doküman/CAN trace** olarak sağlarsan doğrudan OpenLaunch-TR'ye bağlarız (`tools/byo_import.py`, `mcd-extract`, `ddb2cat`, kullanıcı-token SFD akışı hazır):

### A. Güvenlik Tokenları / Kriptografik Kilitler (Kırma Yok — Meşru Erişim / Donanım)
| Marka / Yıl | Teknik Adı | Ne İşe Yarar / Neden Açıkta Yok? | Senin Yapabileceğin |
|---|---|---|---|
| **VAG 2020–2023** | **SFD1** (`Schutz der Fahrzeugdiagnose`, `MAS18157–MAS18164`) | ~90 dk süreli modül yazma/rutin kilidi (asimetrik VW PKI imzası). Okuma (`0x19`/`0x22`) açık! | Yetkili **VW erWin / ODIS / VCDS SFD-Online** veya lisanslı token sağlayıcıdan alınan tekil offline token'ı OpenLaunch'a yapıştırma |
| **VAG 2024–2026** | **SFD2 / UNECE R155/R156** (`PR-NI1/NI7/NI8/NI9`, `UNECE` ODX, ISO 14229-1 `0x29`) | Her kodlama/adaptasyon paketi için VW sunucusundan tekil imza ister. `0x19` okuma & `0x14` silme açık (kaput açıkken, Gateway Firewall `IDE13754` pasif). | SFD2'de açık bypass **0**'dır; yalnızca yetkili API/ODIS erişimi gerekir |
| **FCA / Fiat / Alfa / Jeep 2018+** | **SGW (Security Gateway)** — **FCA `12+8` pin konnektörü** | Egea/Tipo 356, Doblo, Ducato 290MCA, 500X, Renegade, Giulia/Stelvio'da `0x14`/`0x2E`/`0x31` engeller | Fiziksel **`12+8` SGW Bypass kablosu** (ucuz, ~300–600 TL) veya AutoAuth hesabı |
| **Renault / Dacia / Nissan 2019–2020+** | **SGW (Security Gateway)** — **Renault `16+32` pin konnektörü** | Clio 5, Captur 2, Megane 4 Ph2, Sandero 3, Taliant, Jogger, Duster 2 Ph2, Qashqai J12 | Fiziksel **`16+32` SGW Bypass kablosu** |
| **BMW 2021–2026** | **Secure Coding 2.0 / NCD 2.0** (CAF imzası) | F/G/U serisi yeni beyinlerde offline FDL kodlama yerine BMW sunucu imzalı NCD dosyası ister | Okuma/DTC için sadece **ENET kablo** (`--enet`, HSFZ TCP `6801`) yeterli |
| **Mercedes 2018–2026** | **EZS167 Firewall / ZenZefi / Seed-Cert** (`DoIP`) | W205 facelift, W206, W213/W214, Sprinter W907 yazma/kodlama sertifika kilidi | Yetkili sertifika / Xentry / ZenZefi |
| **Hyundai / Kia 2021–2026** | **ICU / CGW SGW** (`ccNC`, CAN-FD/DoIP) | Sportage NQ5, Tucson NX4, Ioniq 5/6, EV6 — `0x14`/`0x31` `NRC 0x33` verir | Yetkili AutoAuth / KDS-GDS erişimi |

### B. Şifreli / Kapalı OEM Veritabanı Dosyaları (BYO — Senin Elinde Varsa İçe Aktarılır)
| Marka | Teknik Dosya Formatı / Adı | Bizde Ne Eksik? | Bizdeki İçe Aktarıcı |
|---|---|---|---|
| **VAG (VW/Audi/Škoda/SEAT)** | **ODIS `.odx-d` / `.pdx` / ASAM `MCD` havuzu** (`EV_ECM*`, `EV_BCM*`) | Gerçek `0x22` DID, `0x2E` adaptasyon, `0x31` Basic Settings, `0x2F` Output Tests ham hex'leri | `tools/byo_import.py` + `mcd-extract` (`wp28-4` ile tam düzeltildi) |
| **Toyota / Lexus** | **Techstream `Toyota.ddb` / `EU/*.ddb`** (şifreli DDB) | `ABS31/32/41/47/48` fren hava alma, `7B0` rutin hex'leri, enjektör/DPF `0x31` RID'leri | `data/toyota/ddb2cat/` (BYO dönüştürücü hazır) |
| **BMW / MINI** | **ISTA `DiagDocDb.sqlite` / `.prg` SGBD (BEST2 bytecode)** | `0x31`/`0x2F` iş parametreleri ve canlı test dönüş byte'ları | `data/bmw/bmw-unified-db/bmw.sqlite` (`ATTACH` hazır; ham `.prg` metadata indeksli) |
| **Mercedes-Benz** | **`.cbf` (Caesar Binary) / `.smr-d` (ODX tabanlı)** | W205/W212/W213/W906/W907 kalan yüzlerce beyin (şu an diskte sadece **21** `.cbf` JSON var) | `data/mercedes/caesar-suite/` + `bmw_mb.py` |
| **Fiat / Alfa / Jeep** | **`MJD 6F3/8F3/9DF` & `EDC17C69` ham `0x31`/`0x2E` hex + BCM `0x27` algoritması + PROXI `0..235` tam harita** | DPF zorunlu rejenerasyon, yağ/servis sıfırlama, enjektör **IMA** yazma ve `56 → 235` kalan PROXI byte'ları (MultiECUScan / AlfaOBD içinde kapalı) | **Delphi DS150E + gerçek araç CAN sniff (`candump`)** ile yasal olarak kendi aracından yakalayabiliriz! |
| **Ford** | **FORScan / FDRS `0x31` RID'leri** (DPF statik regen, BMS reset, EPB bakım, IQA enjektör) | As-Built (`7xx`/`6xx`) bizde tam, ama ham `0x31` servis rutin hex'leri açıkta yok | Gerçek araçta **`candump` / `sessions/` kaydı** |
| **GM / Opel (2004–2019)** | **GMLAN `$AE` / `$3B` servis & DPF/Yağ sıfırlama hex'leri** | `GMLanDebug` + `A2L` ile `604` `$22` + `37` `$1A` + `225` CAN ID geldi; aktif `$AE` komutları eksik | Gerçek araçta OP-COM/GDS2 oturum kaydı |
| **Togg T10X / T10F** | **`togg.com.tr/en/technical-portal` RMI** (ücretli: 30 €/saat – 3.600 €/yıl) | Açık kaynakta `0` DTC / `0` DID / `0` ECU topolojisi (yalnızca 2 kamu kullanım kılavuzu var) | Standart OBD-II/UDS (`auto`) dışında resmi RMI aboneliği gerekir |
| **Chery / Jaecoo / MG / BYD** | **Üreticiye özel `P1xxx`/`B1xxx`/`C1xxx`/`U1xxx` DTC sözlükleri** | Okuma/CAN DBC'ler var ama OEM arıza kodu açıklamaları kapalı | Kendi araçlarından okunan trace/DTC logları |

### C. Eksik Fiziksel Donanımlar (İhtiyaca Göre Backlog)
1. **Satın alınanlar (Hazır):** `Vgate vLinker FS USB` (HS-CAN + MS-CAN + K-Line Pin 7 + FEPS 18V) + `MultiECUScan 6'lı Renkli Adaptör Seti (A1–A6)` + referans `Delphi DS150E`.
2. **İhtiyaç duyulacak ucuz ek kablolar (araca göre):**
   - `FCA 12+8 SGW Bypass` (2018+ Fiat Egea/Doblo/Ducato/Jeep/Alfa yazma & silme)
   - `Renault 16+32 SGW Bypass` (2019+ Clio 5 / Megane 4 Ph2 / Duster 2 Ph2 / Nissan Townstar)
   - `FT232RL KKL 409.1` (`<2004` VAG `KWP1281` için — `vLinker FS` KWP1281 konuşamaz)
   - `BMW ENET Kablo` (F/G serisi BMW DoIP/HSFZ — oldukça ucuz)
   - `GM SW-CAN Pin 1` destekli adaptör (`vLinker MC+`/`MS` veya `OP-COM` — 2004–2019 Opel gövde/IPC/klima için)
   - `CAN-FD` destekli J2534 VCI (2023/2024+ yeni Ford V710/V769/P703, HKMC ccNC, Honda 2023+, Renault Duster 3)
