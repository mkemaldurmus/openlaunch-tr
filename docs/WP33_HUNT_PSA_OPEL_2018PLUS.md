# WP33 Track 3 — PSA / Stellantis–Opel 2018–2026 Derin Araştırma Raporu (FR/RU/PL/TR/EN)

**Tarih:** 2026-12-28  
**Track:** `psa_opel` (PSA / Stellantis-Opel 2018–2026)  
**Mod:** Salt araştırma (`.rs`, `.py`, `PLAN.md`, `Cargo.*`, `data/openlaunch_unified.sqlite` **değiştirilmedi**; `url_ledger.py sync` çalıştırılmadı)  
**Staging (gitignored):** [`data/staged/wp33_remaining_gaps/psa_opel/`](file:///home/kemal/Desktop/openlaunch-tr/data/staged/wp33_remaining_gaps/psa_opel/)  
**Manifest:** [`data/staged/wp33_remaining_gaps/psa_opel/manifest.json`](file:///home/kemal/Desktop/openlaunch-tr/data/staged/wp33_remaining_gaps/psa_opel/manifest.json) (16 dosya kaydı; SHA-256, repo, commit, lisans, sayımlar, `vehicle_verified: false`)  
**Tüm yeni kayıtlar:** `vehicle_verified: false` (yazılım/şema doğrulaması ≠ gerçek ECU doğrulaması).

---

## 1. Yerel Baseline (`data/openlaunch_unified.sqlite` read-only + `data/stellantis/`)

### 1.1 SQLite marka sayımları

| Tablo | psa | opel | stla / stellantis | fiat | peugeot / citroen / ds / vauxhall | Not |
|---|---:|---:|---:|---:|---:|---|
| `dtcs` | **64.079** | **6.052** | stellantis **10.417** | 747 | 512 / 509 / — / — | Toplam 443.065 |
| `dids_pids` | **15.139** | **2.566** | stla **3.436** | 5.748 | 6.999 / — / ds var / 6.834 | Toplam 791.507 |
| `routines` | **3.791** | **0** | stla **327** | 609 | 0 | Toplam 169.985 |
| `ecus` | **966** | **44** | stla 157 + stellantis 53 | 1.041 | 23 / 12 / — / — | Toplam 83.314 |
| `ecu_topology` | **469** | **59** | — | 99 | 17 / — / — / — | Toplam 4.633 |
| `proxi_coding` | **2.281** | **190** | stellantis **2.966** | 174 | 772 / 335 / 192 / — | Toplam 103.927 |
| `seedkey_refs` | **669** | 0 | — | 1 | — | Toplam 6.678 |
| `can_messages` | **4.661** | **5.455** | stellantis 108 | 370 | 192 / — / — / — | Toplam 130.166 |

> Marka dağılımı parçalı: PSA verisi `psa` yanında `stla`, `stellantis`, `peugeot`, `citroen`, `ds`, `vauxhall`, `fiat` altında da duruyor. Opel 2018+ PSA tabanlı araçların bir kısmı `opel` altında, bir kısmı `psa`/`stellantis` altında.

### 1.2 `psa-re-parsed` (Apache-2.0, `prototux/PSA-RE` commit `b4f092cd`, 10 Ara 2026) — tamamı DB'ye işlenmiş

| Veri | Toplam | Platform kırılımı | DB karşılığı |
|---|---:|---|---|
| UDS DIDs | **11.938** | AEE2010.ev 5.779; AEE2010.full 3.164; FIAT.full 1.725; AEE2004.ev 729; AEE2010.eco 307; AEE2004.full 233; AEE2001.full 1 | `dids_pids` (psa 10.213 + fiat 1.725) |
| KWP LIDs | **4.215** | AEE2004.full 1.222; MMC 966; AEE2004.ev 884; FIAT 490; AEE2010.ev 197; AEE2010.full 165; AEE2001.full 146; AEE2010.eco 110; TOYOTA 35 | `dids_pids`/`lids` (psa 2.724 + fiat 490 + mitsu 966 + toyota 35) |
| IOCTL / actuator | **2.888** | AEE2004.full 758; AEE2004.ev 550; FIAT 419; AEE2010.full 406; AEE2010.ev 384; MMC 243; AEE2001.full 59; AEE2010.eco 45; TOYOTA 24 | `routines` (psa 2.202 + fiat 419 + mitsu 243 + toyota 24) |
| Routines (0x31) | **1.472** | AEE2010.ev 389; AEE2004.ev 245; AEE2010.full 216; AEE2004.full 200; MMC 186; FIAT 179; AEE2010.eco 32; AEE2001.full 23; TOYOTA 2 | `routines` (psa 1.105 + fiat 179 + mitsu 186 + toyota 2) |
| ECUs | **486** model / 123 node / 24.315 parça / 33.203 varyant | KWP 297, UDS 244 | `ecus` psa 966 + fiat 1.041 vb. |
| DTC | union **7.630** kod (40.752 raw) | citroen/peugeot/opel/ds 5.778; fiat 2.451; mitsubishi 1.975; toyota 476 | `dtcs` psa 64.079 vb. |

`routines` brand=psa 3.791 = 1.105 (`routines.json`) + 2.202 (`ioctls.json`) + 477 (`wp28_write_routines/psa/pypsadiag/BSI_Write_Bench.csv`) + 7 (`espmk100-uds.csv`). `routines` brand=stla 327 = `erdesigns-delphi-obd/catalogs/stellantis.json` (sentetik/placeholder, gerçek donanımda gönderilmemeli). `dids_pids` brand=psa 15.139 = 10.213 (dids.json) + 2.724 (lids.json) + 2.202 (ioctls.json); yani PSA-RE'nin tamamı DB'de, yeni PSA-RE taraması gereksiz.

### 1.3 Gerçek kapsam boşlukları (hedef platformlar)

| Platform / model | PSA-RE car mapping | Diag durumu | DB'deki durum / eksik |
|---|---|---|---|
| **Doblo K9 / Combo E / Berlingo III / Partner III / Rifter / Proace City** | `cars/K9.yml` → **AEE2010.ev** (2018+) | 119 model var; K9'un istediği 41 modelden **38'i var** | Eksik: `EDC17C60` (yalnızca AEE2004.ev'de diag var), `V46_21` (AEE2004.ev'de var), `EMF_C_UDS` |
| **Corsa F / Corsa-e / Mokka B (P2J0/P2Q0, 208 II/e-208, 2008 II)** | `cars/P2.yml` → **CMP / AEE2010.ev** | 63 modelden **60'ı var** | Eksik: `BTEL/AIO`, `BVA/DCT_6DCT200`, `CMM/V46_21` |
| **Astra L / Astra L ST (OV51/OV52) / 308 III / 408 II** | `cars/P5.yml` → **NEA2020.full** | **NEA2020 diag klasörü yok: 0 ECU / 0 DID / 0 routine** | DB'de Astra L adına yalnızca 1 satır (`wp29_platform_bridge`); `ecus` platform `NEA2020` yok |
| **P8 (3008 II / 5008 II / DS7 crossback vb.)** | `cars/P8.yml` → AEE2010.ev | 82 modelden 70'i var | Eksik 12: `AFS/LADCT`, `BPGA/BPGA2010`, `BSM/BSM_2010`, `BTA/BTA_2`, `CMM/DCM62`, `EDC17C60`, `MEVD17_4_4`, `VD46`, `VD46_RUMBLE`, `DMTR/DMTC`, `EMF_C_UDS`, `RBG/RBG_UDS` |
| **NEA2020 referans eden diğer car dosyaları** | `CR3` (C5 Aircross II), `D41` (DS4 II), `D85` (DS N8), `E43`, `P64` (3008 III / **Opel Grandland II OV64**), `P74` (5008 III) | Hepsi **diag'sız** | NEA2020/VSM/DoIP kuşağı büyük veri boşluğu |

Yerel `ecus` hedefli arama: `Corsa F` 1, `Astra L` 1, `Doblo` 39, `Combo` 24 satır (markalar karışık); `ecu_topology` opel 59 satır (ağırlıkla GM/Corsa-e/PSA bridge).

### 1.4 DB'de mevcut DPF/SCR/throttle verisi (yeni sayılmaz, baseline)

- **CMM_DCM71 (AEE2010.ev, 1.5/1.6 BlueHDi):** 11 routine — `0x01..0x03` LP yakıt pompası testi, `0xDF03`, `0xDF05`, `0xDF77/DF78` enjektör dönüş testi, `0xDFAD`, `0xDFAE`, `0xDFDC`, `0xDFDE` (isimleri placeholder `ROUTINE_DFxx`). DID'ler: `D513` üre dolum mesafesi, `D517` üre hacmi, `D519` son rejenerasyondan mesafe, `D521` partikül filtresi rejenerasyon durumu, `D526` kurum kütlesi, `D528` rejenerasyon izni, `D53E` üre basıncı, `D540` deNOx çalışma durumu, `D543` deNOx sıcaklığı, `D54A/D54B` açık/kapalı çevrim kurum yükü, `D552/D553` EGR alt/üst limit, `D557` bleed, `D568` enjekte üre miktarı, `D56D` üre deposu sıcaklığı, `D580` ısıtılmış hat gücü.
- **CMM_MD1CS003 (AEE2010.ev, 1.5 BlueHDi Euro6d):** 10 routine — `0x01..0x03`, `0xDF03`, `0xDF05`, `0xDF24`, `0xDFAD`, `0xDFAE`, `0xDFDC`, `0xDFDE`; 90 keyword DID: `D42B/D512/D516/D517/D51E/D529/D535/D53C/D53E/D550/D558/D568/D56B/D56D` üre; `D53D/D53F/D55B/D55C/D576` NOx; `D540/D541/D543/D557/D55D` deNOx; `D519/D521/D525/D526/D528/D54A-D54D` DPF; `D561/D562` NOx sensör sıcaklığı.
- **CMM_VD56 / CMM_V56 (AEE2010.ev, PureTech/benzin):** 6 routine (01 yakıt devresi tahliyesi, 02/03 ateşleme bobini, `DFAC`, `DFAE`, `DFC8`); `D624` motorlu gaz kelebeği stop programlama durumu, `D630-D633` limp-home/track limit değerleri, `D64D` DPF rejenerasyon durumu (VD56), `D66C/D66D` kurum %/hacim. **Throttle relearn için ayrı servis routine yok** (yalnızca `DFE8` MG1CS042'de).
- **CMM_MG1CS042 / _PHEV (AEE2010.ev):** 40 routine — `0xDFE8` **Motorised throttle housing** (start/stop/results), `DFAD/DFAE/DFC8`, `DFCC` kontrollü hava girişi, `DF41` turbo, `DF4F` değişken valf kaldırma, `DF81` buhar kaçağı; DID `D40F/D45A/D480/D64F` gaz kelebeği, `D624/D630-D633`, `D64D/D66C/D66D`, `D643-D645` VVL.
- **Diğer DPF routine'leri:** `AEE2004.ev/CMM/EDC17CP42` `0xB7` **"Forced regeneration vehicle stationary"**; `FIAT.full/CMM/DCM62_F` `0x01` **"Particle filter regeneration"**; `FIAT.full/CMM/SID208` `0x4059` **"Forced regeneration of the particle filter, vehicle stationary"**; `FIAT.full/CMM/HDI_8DF3/HDI_9DF` DID `0x18EC` STATE_REGENERATION_DPF, `0x380B` PERCENT_PROGRESS_REGEN_DPF, `0x3912` toplam başarılı rejenerasyon.
- **Kritik boşluk:** DCM71/MD1CS003 gibi 1.5/2.0 BlueHDi ECU'larında DPF zorunlu rejenerasyon, AdBlue/SCR reset ve PureTech gaz kelebeği öğrenme routine'lerinin **gerçek isim/hex eşlemesi yok**; PSA-RE'deki DFxx routine'leri isimsiz placeholder. `0x27` seed-key: `psa-seedkey-algorithm/ECU_KEYS.md` + PyPSADiag JSON'ları DB'de (669 psa seedkey satırı; `MD1CS003` 1948/4454, `CMM_DCM71` 1501/8A9C, `CMM_VD56` 9395, `EDC17C60` 3102, `V46_21` 1712, `BSI_2010_EV` B4E0, `VSM` C6E2, `ESPMK100_UDS` 7884, `MG1CS042_PHEV` 2508). Astra L/Corsa F/Combo E/Doblo K9 özelinde ek yeni seed-key bulunamadı.

### 1.5 Yerel "hidden command" denetimi (script yok — manuel eşdeğer)

`tools/audit_local_hidden_routines.py` ve `docs/LOCAL_HIDDEN_COMMANDS_AUDIT.md` repoda **mevcut değil**; bu nedenle `data/stellantis` + `data/staged` altında hedef terimlerle (`DPF/FAP/SCR/AdBlue/throttle/0x31/0x27/NEA2020/K9/P2JO/OV51`) tam metin taraması yapıldı. DB'ye bağlanmamış yerel bulgular:

1. `data/stellantis/arduino-psa-diag/OTA_UPDATE.md` → **NEA2020 VSM OTA**: `31 01 06 10 01` ("Start OTA update") → beklenen `71 01 06 10 02 00`; VSM unlock `27 03`/`27 04`, key **C6E2** (752/652); BSRF (yeni BTA) 77C/67C, key **B7A9**; DID `22 DB57` (OTA current mode); `22 F021..F024` (WiFi AP/Internet, download, installation); `2E F020` WiFi ayar örneği. DB'de **psa routine 0x0610 yok, `DB57`/`F021-F024` DID'leri yok** (aile: VSM=C6E2 ve BSRF=B7A9 seedkey satırları var).
2. `data/stellantis/arduino-psa-diag/zones/BMF.md` → BSI2010_EV zone/LID kataloğu: **199 satır / 198 tekil ID** (çift `0x231C`), `0x232D` DPF type (FAP), `0x23D0` SCR presence; DB `dids_pids` brand=psa içinde 198 ID zaten var, yalnızca **`0x2377` "Sunshine probe type" yok**. Etiketler insan-okunur TR/EN karşılığı olarak değerli.
3. `data/stellantis/psa-re/cars/K9.yml` ve `P2.yml` / `P5.yml` — hedef araç eşlemeleri (yukarıda §1.3); `psa-re-parsed` platform kırılımında K9 için eksik modeller DB'de yok.

---

## 2. Zorunlu URL Ledger Check (WP29) & Multi-Channel Sweep

Her web fetch/clone öncesi `python3 -B tools/url_ledger.py check` çalıştırıldı. `SKIP` çıkan kaynaklar yeniden taranmadı; `NEW_URL` olanlar bir kez çekildi. `url_ledger.py sync` **çalıştırılmadı** (DB yazımı yasak).

### 2.1 Önemli ledger kontrolleri

| URL | Sonuç | Aksiyon |
|---|---|---|
| `github.com/Barracuda09/PyPSADiag` (issue #110 + discussions #159) | `SKIP` (`DOWNLOADED_INGESTED`, 26.349) | Yeniden çekilmedi; yerel klon kullanıldı |
| `github.com/ludwig-v/psa-seedkey-algorithm` (ECU_KEYS.md) | `SKIP` (`DOWNLOADED_INGESTED`, 139) | Yerel `ECU_KEYS.md` kullanıldı |
| `github.com/prototux/PSA-RE` | `SKIP` (`DOWNLOADED_TOOL_OR_REF`, yerel `data/stellantis/psa-re`) | Klon reuse (commit `b4f092cd`, 10 Ara 2026) |
| `github.com/ludwig-v/arduino-psa-diag` | `CHECKED_NO_DATA` (yerel kopya `data/stellantis/arduino-psa-diag` mevcut) | Yerel dosyalar kullanıldı |
| `github.com/meatpiHQ/wican-fw/.../opel/astra.json` | `SKIP` (`DOWNLOADED_INGESTED`, 2.058) | Yeniden çekilmedi |
| `github.com/openvehicles/Open-Vehicle-Monitoring-System-3/issues/1283` | `SKIP` (`CHECKED_NO_DATA`) | Yeniden çekilmedi |
| `github.com/halloworld007/PyPSADiag-Enhanced` | `NEW_URL` | Shallow clone → yalnız `data/diagbox` (10 XML + BSI.INI) staging'e alındı |
| `raw.githubusercontent.com/cxalem/scainner/HEAD/packages/uds-map/data/uds-map.json` | `NEW_URL` | İndirildi (472.493 B) → staging |
| `github.com/jyseojys/diag-server` | `NEW_URL` | Klonlandı (149 MB) → PBD1 şifreli `.dat`; kırılmadı, silindi (dead-end) |
| `gist.github.com/DavinciDeluxe/3813743...` | `NEW_URL` | HTTP 404 (silinmiş/gizli) — dead-end |
| `gist.github.com/softechpro-solutions/0239...` | `NEW_URL` | HTTP 404 — dead-end |
| `github.com/etil2jz/OpenDiagbox` | `NEW_URL` | Klon: yalnız LICENSE (boş depo) — rejected |
| `github.com/wardy-uk1/PSA-Scan` | `NEW_URL` | Klon: veri PSA-RE `b4f092cd`'den türetilmiş + generic SAE/P0; duplicate — rejected |
| `github.com/lucahttp/OpenTroenCLI` | `NEW_URL` | Klon: kaynaksız/çelişkili built-in routine ID'leri (ör. SCR reset DF2B); rejected |
| `github.com/artur-heise/PSA-Arduino-NAC-RCC-v2` | `NEW_URL` | Klon: NAC/RCC telecoding (51 zone/338 param) — PyPSADiag NAC (95 zone) alt kümesi; rejected |
| `github.com/w9060728-create/psa-exam` | `NEW_URL` | Klon: HTML quiz — veri yok; rejected |
| `grep.app/api/search` | `NEW_URL` | HTTP 429 rate-limit — dead-end |
| `api.github.com/repos/ludwig-v/psa-seedkey-algorithm/forks` vb. (4 repo + compare API'leri) | `NEW_URL` | Fork taraması: `psa-seedkey` fork'ları yalnız CI dosyası; `PyPSADiag` `drzamajka` fork'u UI/theme (`csv/AAS_G6_Bench.csv` 6 satır silme); `PSA-RE` fork'ları upstream ile aynı (`hartrusion` = identical); `arduino-psa-diag` `sabsteef` fork'u 2 doküman (kablo PDF'i) — veri yok |
| `api.github.com/search/repositories?q=...` (diagbox/peugeot uds/citroen diagnostic/psa telecoding vb.) | `NEW_URL` | 6 yeni aday repo keşfedildi (yukarıda değerlendirildi); `doblo k9`, `astra l uds`, `opel corsa f uds` = 0 sonuç |
| `gitlab.com/api/v4/projects?search=diagbox` / `psa diagnostic` | `NEW_URL` | `[]` boş — dead-end |

### 2.2 Tüm `NEW_URL` URL'leri (ledger'ın döndürdüğü kanonik biçim)

**Veri için çekilen/klonlanan NEW_URL'ler:**
- `https://gist.github.com/DavinciDeluxe/3813743ed84fd60afe779089ff46af78` (404)
- `https://github.com/cxalem/scainner` + `https://raw.githubusercontent.com/cxalem/scainner/HEAD/packages/uds-map/data/uds-map.json` (staged)
- `https://api.github.com/repos/cxalem/scainner/commits/main` (commit SHA için; `9c848f7c...`)
- `https://github.com/halloworld007/PyPSADiag-Enhanced` (staged diagbox XML)
- `https://github.com/jyseojys/diag-server` (rejected, silindi)
- `https://github.com/etil2jz/OpenDiagbox`, `https://github.com/wardy-uk1/PSA-Scan`, `https://github.com/lucahttp/OpenTroenCLI`, `https://github.com/artur-heise/PSA-Arduino-NAC-RCC-v2`, `https://github.com/w9060728-create/psa-exam`, `https://github.com/SmartArray/LionCAN` (incelendi/rejected)

**Dead-end / erişilemeyen NEW_URL'ler:**
- `https://github.com/dragouf/PSA-Arduino-NAC-RCC` (NAC/RCC, hedef dışı; PyPSADiag/ECU_KEYS kopyası)
- `https://github.com/sabsteef/psa-uds-nac` (NAC config + algoritma; eski/duplicate, hedef dışı)
- `https://github.com/psa-diagbox`, `https://github.com/psa-diagbox/diagbox-ecu-programming` (404/SEO docs)
- `https://github.com/RetroGameSets/PSA-DIAG` (installer; veri yok)
- `https://forum.icarsoft-france.fr/t/apprentissage-boitier-papillon/937` (Renault Laguna 3 konusu; PSA verisi yok)
- `https://motorcarsoft.com/viewtopic.php` (403)
- `https://drive2.ru/l/673644112255141333` (Kia Sportage/CarScanner; hedef dışı), `https://drive2.com/l/696138470891994520` (çekilmedi, hedef dışı)
- `https://github.com/miskibin/obd2-dashboard` + `raw.../docs/research-multibrand-extended-pids.md` (PSA combustion boş; OBDb/Corsa-e zaten DB'de)
- `https://gist.github.com/softechpro-solutions/0239f9858803c033711f11c4f15a957e` (404)
- `https://scandoc.online/last/0/57/38/1`, `https://scandoc.online/` (Cloudflare "Checking your browser" — bypass yok)
- `https://scandoc.info/citroen` (ledger NEW; sadece tarayıcı özeti, veri çekilmedi)
- `https://peugeotforums.com/threads/how-to-use-diagbox-to-perfrom-dpf-regeneration.367645`, `https://peugeotforums.com/threads/how-to-reset-the-adblue-system.366851` (HTTP 402 tollbit paywall)
- `https://elektroda.pl/rtvforum/topic4181955.html`, `https://elektroda.pl/rtvforum/topic3896371.html` (timeout)
- `https://peugeot.auto.com.pl/forum/viewtopic.php` (403), `https://frenchcarforum.co.uk/forum/viewtopic.php` (403)
- `https://sdprog.com/monitorowanie-dpf-citroen-peugeot` (jenerik pazarlama; ID/hex yok)
- `https://psa-diag.fr/forum/viewtopic.php` (login-gated: "Vous devez être inscrit et connecté")
- `https://forum-peugeot.com/Forum/threads/tuto-télécodage-et-calibration-dun-nac-rcc-cirocco-cmb_num-sans-diagbox-via-arduino.121767/page-105` (NAC/RCC, hedef dışı, çekilmedi)
- `https://grep.app/api/search` (429)
- `https://github.com/infizer91/psa-seedkey-algorithm` (fork; yeni key yok)
- API tarama URL'leri: `https://api.github.com/repos/ludwig-v/psa-seedkey-algorithm/forks`, `.../Barracuda09/PyPSADiag/forks`, `.../prototux/PSA-RE/forks`, `.../ludwig-v/arduino-psa-diag/forks`, `https://api.github.com/repos/ludwig-v/psa-seedkey-algorithm/compare/main...{otokronik54,prometey1982,Martvse,16D}:main`, `https://api.github.com/repos/Barracuda09/PyPSADiag/compare/main...{drzamajka,foblas,semitop7,V6HDi,morcibacsi,artur-heise}:main`, `https://api.github.com/repos/prototux/PSA-RE/compare/master...{hartrusion,artur-heise}:master`, `https://api.github.com/repos/ludwig-v/arduino-psa-diag/compare/master...{sabsteef,UDSNexus}:master`, `https://api.github.com/repos/ludwig-v/arduino-psa-diag/commits`, `https://api.github.com/search/repositories` (q=diagbox psa / peugeot uds / citroen diagnostic / psa telecoding / doblo k9 diagnostic / astra l uds / psa seed key / opel corsa f uds / stellantis uds / doblo obd can / corsa f obd / astra l stellantis / p2jo / fiat doblo can / stellantis emp2 can / combo e obd / peugeot k9 can / opel corsa f can dbc / astra l dbc), `https://gitlab.com/api/v4/projects` (search=diagbox / psa diagnostic)

*(Aynı URL birden çok sorguda tekrar `NEW_URL` döndüyse tek kez listelendi.)*

---

## 3. Doğrulanmış Net-New Bulgular

### 3.1 Bulgu A — DiagBox TPM Telecoding XML seti (10 XML + BSI.INI)

- **Kaynak:** `https://github.com/halloworld007/PyPSADiag-Enhanced`, commit `3cdf151f4fe85d5564caeb2d7c5a27292ff64bdb` (fork of `Barracuda09/PyPSADiag`), **GPL-2.0**, `data/diagbox/xml/*.xml` + `data/diagbox/BSI.INI`.
- **Neden net-new:** Yerel upstream `data/stellantis/pypsadiag` klonunda `data/diagbox` **yok**; bu fork'un `json/` klasörü upstream'in eski/eksik kopyası (24 vs 53 JSON) ancak `data/diagbox/` yalnız burada var. DiagBox XML'leri gerçek OEM telecoding arayüz tanımları (`TPM` şeması; `RDBLID`/`WDBLID` read/write alt-servisleri, `TlcdParameter`, `TlcdParameterDef`, `DiscretValue/ConfigurationValue`).
- **Kapsam (yaş):** A51 = Citroën C3 II; A55 = Citroën/DS DS3; A58 = Citroën C3 Picasso; B5 = Citroën C4 I; **B9 = Citroën Berlingo II / Peugeot Partner II** (K9'un selefi); T6 = Peugeot 307. 2010–2018 kuşağı ağırlıklı; K9 / P2JO / NEA2020 **doğrudan kapsanmıyor** ancak FAP/SCR telecoding alan adlarını ve DiagBox XML şemasını kanıtlıyor.
- **Doğrulanmış sayımlar:** 10 XML, **411 Screen**, **733 tekil `TlcdParameter` adı** (1.782 `TlcdParameterGroup` read/write çifti; **72 model-subservice eşi**), **738 tekil `TlcdParameterDef`** (dosya bazında 3–602), 2.6 MB. DB `proxi_coding` (psa/peugeot/citroen/ds/opel/stellantis/fiat) ile karşılaştırma: **657 tekil parametre adı net-new** (SQL `LIKE` `_` wildcard'ı ile 656 sayım; exact case-insensitive substring 657).
- **FAP/SCR bayrakları (tüm 6 BSI modelinde mevcut):**
  - `CFG_A7E_BSI_FAP_000` → 2 değer (`LIDB2_69_1`, `LIDB2_69_0`) — BSI zone **B2** LID 0x69
  - `CFG_A7L_BSI_FILTRAGFAP_000` → 2 değer (`LIDB2_106_1`, `LIDB2_106_0`) — B2 LID 0x106
  - `CFG_AT2_BSI_TYPE_FAP_000` → **4 değer** (`LIDB2_236_00..03`) — B2 LID 0xEC (236 dec) FAP tipi (0..3)
  - `CFG_DCF_BSI_OPT_SCR_AE2004_000` → 2 değer (`LIDB9_192_0/1`) — B9 LID 0xC0 (192 dec) SCR opsiyonu (AE2004)
  - (Not: XML'lerde byte/bit offset yok; yukarıdaki LID numaraları `TlcdParameterDef`/`DiscretValue` adlarından gelir; gerçek byte konumu `BSI.INI`/DiagBox içinde ayrıca kodlanır — `vehicle_verified:false`.)
- **Staging:** `data/staged/wp33_remaining_gaps/psa_opel/diagbox_telecoding_xml/` (XML'ler + `BSI.INI` + `LICENSE` + türetilmiş `diagbox_xml_extract.json`).

### 3.2 Bulgu B — `cxalem/scainner` `uds-map.json` PSA / Opel-PSA katmanı

- **Kaynak:** `https://raw.githubusercontent.com/cxalem/scainner/HEAD/packages/uds-map/data/uds-map.json`, repo commit `9c848f7c9aa7a5b3a09307a34e5d7d786ae4f294` (2026-09-19), dosya `version 10`, `generated 2026-09-02`, 472.493 B. **Lisans:** repo `LICENSE` "Proprietary and confidential — all rights reserved"; dosya içi her kayıt kendi kaynağını/lisansını taşıyor (MIT proje capture'ları, GPL-3.0 ludwig-v/arduino-psa-diag + meatpiHQ/wican-fw, unlicensed jyseojys/diag-server hipotez katmanı). Kişisel/non-commercial proje için gitignored local data olarak kullanılabilir; upstream blob commit edilmez.
- **İçerik:** İki hedef marka girdisi:
  - **PSA / Stellantis Europe:** 23 modül (`6A8/688`, `6AD/68D`, `752/652`, `6B5/695`, `6B4/694`, `744/644`, `764/664`, `76D/66D`, `6C1/601` FAP additive/Eolys, `6A1/681` SCR/AdBlue vb.), **33 `known_dids`**, **11 `did_bands`**, 10 identity DID.
  - **Opel/Vauxhall 2017+ (PSA platform, WMI `W0V`/`VXK`/`VXE`):** 6 modül, 3 `known_dids` (D410/D860/D815 HV battery), 4 `did_bands`.
  - **`ecu_families`:** 3 aile — `cont_esp_mk100_psa` (**12 decode**, 6AD/68D), `dae_uds2_psa` (**4 decode**, 6B5/695), `cvm3_psa` (0 decode, 74A/64A); hepsi PSA C4 III'te tek araçta capture/vehicle-verified evidence (vehicle_verified false olarak alınır).
- **DB ile karşılaştırma (net-new):**
  - Global DID kimliği DB'de olmayan: **1** (`F08F` ABS/ESC system name string, 6AD/68D).
  - Modül-bağlı tanımı DB'de o modülde bulunmayan: **6** (`D4B1` latched battery voltage 6A8; `D402` BSI user-visibility values 752; `2101` BSI gauging group values; `2103` BSI maintenance group values; `F08F`; `D619` ABS/ESC software identifier string).
  - Yeni fonksiyonel gateway: **1** (`79B` functional gateway, Stellantis-era).
  - Aile decode overlay: **16** (`12 + 4`); örnek formüller: `D400-D403` teker hızı `raw*0.01 km/h` (2B BE), `D405` ABS besleme `raw*0.1 V`, `D40C` fren basıncı `raw bar`, `D41F` direksiyon açısı `raw*0.1 - 1250 °`, `D42E` debriyaj `raw*0.5 %`, `D46D` geri dönüş bayrağı, `D479` fren servo vakumu `raw*5 hPa`, `D412` TPMS reset'ten mesafe `raw km`, `D40D` EPS direksiyon `raw*0.1 °`, `D40E` pinyon `raw*0.1 - 18.1 °`, `D40F/D411` EPS tork/akım adayları.
  - **Önemli çapraz kapsam:** C4 III ve Corsa F/Mokka B aynı `ESPMK100_UDS`/`ABSMK100_UDS` ve `DAE_UDS` ailesini paylaşır (`psa-re/cars/P2.yml`); bu nedenle C4 III'te doğrulanmış ESP MK100/DAE DID ölçekleri P2JO (Corsa F) için de aday tanımdır (ama Corsa F'te `vehicle_verified:false`).
  - Kalan 30 modül-bağlı DID ve 22 modül PSA-RE/OBDb/pypsadiag ile örtüşüyor (duplicate sayıldı).
- **Staging:** `uds_maps/scainner_uds-map.json`.

### 3.3 Bulgu C — NEA2020 VSM/BSRF OTA komutları (yerel unlinked asset)

- **Kaynak:** `data/stellantis/arduino-psa-diag/OTA_UPDATE.md` (ludwig-v/arduino-psa-diag, GPL-3.0; upstream commit göstergesi `0ca5957dcde37419e69685fcc3be66d48164e8cb`). DB'ye işlenmemiş.
- **Net-new hex/ID'ler (DB'de psa için yok):**
  - Routine `0x31 0x01` **RID 0x0610** "Start OTA update" (option `0x01`): istek `3101061001`, beklenen cevap `710106100200` → **1 routine**.
  - DID **`0xDB57`** "OTA current mode" (VSM 752/652) → **1 DID**.
  - DID **`0xF021`** WiFi AP connection state, **`0xF022`** WiFi Internet connection state, **`0xF023`** OTA Download status, **`0xF024`** OTA Installation status → **4 DID**.
  - Adresleme: **VSM 0x752/0x652** (NEA2020 BSI/gateway) ve **BSRF (yeni BTA) 0x77C/0x67C** → **2 ECU/gateway** (DB'de 79B gateway de yok).
  - Seed-key (DB'de mevcut, referans): VSM UDS level 0x03 **C6E2**; BSRF level 0x03 **B7A9**.
  - Yazma örneği (read-only değil, dokümantasyon): `2E F020` + ASCII payload (varsayılan Diagbox AP SSID/şifre).
  - Pinout notu: NEA2020 orijinal OBD-II pinout (CAN-DIAG 6/14; DoIP orijinal pinler), AEE2010 3/8 ayrık CAN.
- **Staging:** `local_extracts/arduino_psa_diag_ota_update_nea2020.json`.

### 3.4 Bulgu D — BSI2010_EV zone/LID kataloğu (yerel unlinked asset)

- **Kaynak:** `data/stellantis/arduino-psa-diag/zones/BMF.md` (GPL-3.0). 199 tablo satırı, 198 tekil ID (`0x231C` çift: Engine type / Direct Under inflation presence).
- **DB karşılaştırması:** 198 ID `dids_pids` brand=psa içinde mevcut; **yalnız `0x2377` (Sunshine probe type) DB'de yok** (DB'de aynı ID başka markada 1 satır var; psa'da 0). `0x232D` DPF type (FAP) ve `0x23D0` SCR presence her ikisi DB'de var (2 satır). 199 etiket insan-okunur isim olarak net-new/enrichment.
- **Staging:** `local_extracts/bmf_bsi2010_ev_zones.json`.

### 3.5 Diğer adayların reddi (özet)

- **lucahttp/OpenTroenCLI:** `crates/psadiag-db/src/builtins_ops.rs` içinde `scr-reset-df2b`, `scr-reset-dd1e`, `dpf-regen-request` (`DF10`), `throttle-relearn` (`DF21`) gibi ID'ler kaynaksız ve PSA-RE gerçek verisiyle çelişiyor (ör. EDC17CP42 forced regen LID `0xB7`; DCM71 routine'leri DF03/DF05/DFAD/DFAE/DFDC/DFDE). **Yanlış/halüsinasyonlu veri** olarak reddedildi, staging'e alınmadı.
- **wardy-uk1/PSA-Scan:** tüm araç verisi PSA-RE commit `b4f092cd`'den scriptle üretilmiş; o commit zaten yerel `psa-re` klonu ve `psa-re-parsed`'te işlenmiş. Generic P0/SAE DTC + C4 Picasso B78 live presets ek değer değil. Reddedildi.
- **jyseojys/diag-server:** 149 MB; `ecu_groups_dat` 4.622 `.dat`, `core_dats/**` (gitignore'a göre) tümü **`PBD1` magic'li şifreli** binary; `dtc_groups_lightweight` 2.814 JSON yalnız DTC kodu→hash (master DTC DB şifreli), `i18n/en.json` UI etiketleri. DRM/şifre çözme denenmedi; anlamlı yeni veri yok; klon silindi.
- **etil2jz/OpenDiagbox:** yalnız LICENSE (boş repo).
- **artur-heise/PSA-Arduino-NAC-RCC-v2:** `nac.json` 51 zone/338 param; PyPSADiag `json/TELEMAT/NAC.json` 95 zone/338+ param zaten DB'de; telecoding NAC/RCC hedef kapsam (DPF/SCR/routine/seedkey) dışında. Reddedildi.
- **w9060728-create/psa-exam:** HTML quiz (Tailwind), veri yok.
- **api.github.com fork taraması:** 47 `psa-seedkey-algorithm` fork'u → sadece CI; 47 `PyPSADiag` fork'u → yalnız UI/theme; 27 `PSA-RE` fork'u → upstream ile aynı; 53 `arduino-psa-diag` fork'u → yalnız 2 doküman/PDF. Yeni veri yok.

---

## 4. Staging Dosyaları ve SHA-256

Staging dizini: `data/staged/wp33_remaining_gaps/psa_opel/` (4.1 MB, gitignored). Manifest 16 kayıt: **12 indirilen net-new veri dosyası** (10 XML + BSI.INI + uds-map.json) + **3 türetilmiş/yerel extract** + 1 lisans dosyası.

| Dosya (staging'e göre) | Boyut | SHA-256 | Lisans | Sayımlar |
|---|---:|---|---|---|
| `diagbox_telecoding_xml/xml/A51_AUTORADIO.xml` | 75.559 | `8b6da5644abd8a4beba43180087d3e73b0444c3abd4cd7f32eac446dace85be0` | GPL-2.0 | 28 screen; 307 param occurrence / 46 unique / 29 net-new; 45 def |
| `diagbox_telecoding_xml/xml/A51_BSI.xml` | 385.948 | `0f60418b8509c703e6a35ab310003c1141ecd914ab31bf72e9b1096ecfe4900e` | GPL-2.0 | 44 screen; 711 / 557 / 512 net-new; 586 def |
| `diagbox_telecoding_xml/xml/A51_COMBINE.xml` | 4.916 | `2bf084b4413ea27e6622d3dc1699ffb32a1d40c9696a3abb41f4496b1638444f` | GPL-2.0 | 4 screen; 10 / 3 / 3 net-new |
| `diagbox_telecoding_xml/xml/A51_EDC16C3.xml` | 104.423 | `8c657fb37624dcd1e3228c02ff9f7b285c38faaeb1465941b46ae64c665045c0` | GPL-2.0 | 28 screen; 672 / 65 / 65 net-new |
| `diagbox_telecoding_xml/xml/A51_EMF_A.xml` | 32.905 | `82916c0f7fbd03a5fc6f16d7375e185c48118435f08e6e0346101c703d9a0b23` | GPL-2.0 | 11 screen; 71 / 41 / 29 net-new |
| `diagbox_telecoding_xml/xml/A55_BSI.xml` | 373.607 | `2ce6bc017c52c6bf12cef24012849932c86c9e47d3152fdbfa137cb5863da37f` | GPL-2.0 | 34 screen; 682 / 558 / 513 net-new; 587 def |
| `diagbox_telecoding_xml/xml/A58_BSI.xml` | 406.589 | `1273b0b6d240feb4fa0b99ab41440ad9c1bb24a447fe41e0e7325261d9d20cfa` | GPL-2.0 | 54 screen; 772 / 556 / 511 net-new; 587 def |
| `diagbox_telecoding_xml/xml/B5_BSI.xml` | 465.692 | `48ec8759b411a424a62d47b67cf64917e00b5913489b17520e9fbe2d5b2000ef` | GPL-2.0 | 88 screen; 948 / 571 / 524 net-new; 602 def |
| `diagbox_telecoding_xml/xml/B9_BSI.xml` | 421.495 | `2079d75b5cf56e94c5cf4f87e0ba0630c0cd08910d90f5ff88f67a5a41b6f5bf` | GPL-2.0 | 66 screen; 812 / 555 / 510 net-new; 602 def |
| `diagbox_telecoding_xml/xml/T6_BSI.xml` | 405.482 | `754013566777ffeecb4ce0ca24052ae3022c3205f601c6b7646424b278cf7502` | GPL-2.0 | 54 screen; 767 / 559 / 512 net-new; 602 def |
| `diagbox_telecoding_xml/BSI.INI` | 15.667 | `bea5168212446ad9d8596fa2e1aa62ac8b1594a208053c9ab5e3e56af3c0c0e5` | GPL-2.0 | 2.544 satır; 38 section |
| `diagbox_telecoding_xml/LICENSE` | 18.027 | `a45d0bb572ed792ed34627a72621834b3ba92aab6e2cc4e04301dee7a728d753` | GPL-2.0 | lisans dosyası |
| `diagbox_telecoding_xml/diagbox_xml_extract.json` | 1.037.718 | `961b1f8553d52daedd29f5af2d2601afc05099343f354122b1efa0c170dad793` | GPL-2.0 (türetilmiş) | 10 dosya; 411 screen; 733 param / **657 net-new**; 72 model-subservice |
| `uds_maps/scainner_uds-map.json` | 472.493 | `6f7b0a434c30ad696ae03e8162a4927327940ed21028663745842268db1a7e42` | Proprietary repo LICENSE; per-entry kaynak MIT/GPL-3.0 | v10; PSA 23 mod/33 DID/11 band/10 identity; Opel-PSA 6 mod/3 DID/4 band; 3 family/16 decode; 1 yeni DID, 6 yeni modül-bağlı tanım, 1 gateway |
| `local_extracts/arduino_psa_diag_ota_update_nea2020.json` | 3.013 | `c0143e3d1b24a3b8d0eb14ca8044d10fd1465fd1b409524e0729b8993e6aaf82` | GPL-3.0 (yerel asset) | 11 kayıt; 1 yeni routine (0x0610); 5 yeni DID; 2 ECU adresleme; 2 mevcut seedkey |
| `local_extracts/bmf_bsi2010_ev_zones.json` | 24.041 | `8d2a7e9f5f3dca802277bb8c1b4304b6244aa8f09b29e715a9a6b9c625971cd2` | GPL-3.0 (yerel asset) | 199 satır; 198 ID; 1 DB'de eksik (`0x2377`) |

Manifest özeti: `net_new_records_est = 676` (657 DiagBox param + 10 UDS-map + 8 NEA2020 + 1 BMF zone); `verified_hex_or_dtc = 9` (yeni hex ID'ler: `F08F`, `79B`, `0610`, `DB57`, `F021`, `F022`, `F023`, `F024`, `2377`).

---

## 5. Dead-End Ledger (2026-12-28)

| Hedef / OEM | URL / Kaynak | Kanal | Durum / Neden | Tarih |
|---|---|---|---|---|
| PSA BlueHDi/PureTech (gist) | `gist.github.com/DavinciDeluxe/3813743ed84fd60afe779089ff46af78` | GitHub Gist | HTTP 404 (silinmiş/gizli; arama snippet'i doğrulanamadı) | 2026-12-28 |
| PSA MD1/MG1 matris gist | `gist.github.com/softechpro-solutions/0239f9858803c033711f11c4f15a957e` | GitHub Gist | HTTP 404 | 2026-12-28 |
| PSA forum | `forum.icarsoft-france.fr/t/apprentissage-boitier-papillon/937` | Forum FR | Renault Laguna 3 konusu; PSA verisi yok | 2026-12-28 |
| PSA FAP rehberi | `motorcarsoft.com/viewtopic.php?t=12021` | Forum FR | HTTP 403 | 2026-12-28 |
| BlueHDi drive2 | `drive2.ru/l/673644112255141333` | Forum RU | Kia Sportage/CarScanner içeriği (PSA değil) | 2026-12-28 |
| Scandoc PSA | `scandoc.online/last/0/57/38/1`, `scandoc.online/` | OEM-benzeri scanner DB | Cloudflare "Checking your browser" challenge; bypass yok | 2026-12-28 |
| Scandoc karşılaştırma | `scandoc.info/citroen` | Satıcı sayfası | Tarayıcı özeti; veri dosyası yok | 2026-12-28 |
| PeugeotForums DPF/AdBlue | `peugeotforums.com/threads/...367645`, `...366851` | Forum EN | HTTP 402 (tollbit paywall) | 2026-12-28 |
| Elektroda | `elektroda.pl/rtvforum/topic4181955.html`, `topic3896371.html` | Forum PL | Timeout (bot/erişim engeli olabilir) | 2026-12-28 |
| Peugeot PL forum | `peugeot.auto.com.pl/forum/viewtopic.php?t=264602` | Forum PL | HTTP 403 | 2026-12-28 |
| FrenchCarForum | `frenchcarforum.co.uk/forum/viewtopic.php?t=68888` | Forum EN | HTTP 403 | 2026-12-28 |
| SDPROG DPF | `sdprog.com/monitorowanie-dpf-citroen-peugeot` | Blog PL | Jenerik pazarlama; hex/DID/routine yok | 2026-12-28 |
| psa-diag.fr forum | `psa-diag.fr/forum/viewtopic.php?t=676` | Forum FR | Login/registration zorunlu; bypass yok | 2026-12-28 |
| Forum-Peugeot NAC | `forum-peugeot.com/...121767/page-105` | Forum FR | NAC/RCC telecoding; hedef dışı (çekilmedi) | 2026-12-28 |
| diag-server | `github.com/jyseojys/diag-server` | GitHub | 149 MB; `PBD1` şifreli `.dat` (4.622 ECU grubu + core_dats); DTC hash/UI i18n only; decrypt denenmedi; silindi | 2026-12-28 |
| OpenDiagbox | `github.com/etil2jz/OpenDiagbox` | GitHub | Boş repo (yalnız LICENSE) | 2026-12-28 |
| PSA-Scan | `github.com/wardy-uk1/PSA-Scan` | GitHub | PSA-RE `b4f092cd` türevi + generic SAE; duplicate | 2026-12-28 |
| OpenTroenCLI | `github.com/lucahttp/OpenTroenCLI` | GitHub | Kaynaksız/çelişkili built-in routine ID'leri; reddedildi | 2026-12-28 |
| PSA-NAC-RCC-v2 | `github.com/artur-heise/PSA-Arduino-NAC-RCC-v2` | GitHub | NAC/RCC 51 zone; PyPSADiag NAC 95 zone alt kümesi | 2026-12-28 |
| psa-exam | `github.com/w9060728-create/psa-exam` | GitHub | HTML quiz, veri yok | 2026-12-28 |
| PSA diagbox org | `github.com/psa-diagbox`, `.../diagbox-ecu-programming` | GitHub | 404 / SEO doküman | 2026-12-28 |
| PSA-DIAG installer | `github.com/RetroGameSets/PSA-DIAG` | GitHub | Installer/config; veri yok | 2026-12-28 |
| NAC config | `github.com/sabsteef/psa-uds-nac`, `github.com/dragouf/PSA-Arduino-NAC-RCC` | GitHub | NAC/RCC + seedkey kopyası; hedef dışı | 2026-12-28 |
| GitHub code search | `grep.app/api/search` | grep.app | HTTP 429 rate-limit | 2026-12-28 |
| GitLab | `gitlab.com/api/v4/projects?search=diagbox`, `...search=psa diagnostic` | GitLab API | `[]` (0 sonuç) | 2026-12-28 |
| Fork taraması | `api.github.com/repos/.../forks` + compare (psa-seedkey/PyPSADiag/PSA-RE/arduino-psa-diag) | GitHub API | Yeni veri yok (CI/UI/doküman değişiklikleri) | 2026-12-28 |
| Model arama | `api.github.com/search/repositories?q=doblo k9 diagnostic|astra l uds|opel corsa f uds|doblo obd can|combo e obd|stellantis emp2 can|astra l dbc` | GitHub API | 0 sonuç (hedef modeller için public UDS repo yok) | 2026-12-28 |

---

## 6. Dürüst Limitler (`vehicle_verified: false`)

1. **Hiçbir yeni kayıt gerçek araçta test edilmedi.** DiagBox XML'leri OEM telecoding arayüz tanımıdır; parametre adları/zone ilişkileri software-doğrulanmıştır, ECU yanıtı değil. `LIDB2_236_00..03` gibi değer adları XML `DiscretValue` adlarıdır (gerçek FR/EN çeviri metni bu XML'lerde yok, yalnız POLUXDATA referansları).
2. **DiagBox XML seti eski kuşak:** A51/A55/A58/B5/B9/T6 (C3 II, DS3, C3 Picasso, C4 I, Berlingo II, 307); **K9/P2JO/NEA2020 (Astra L) diag XML'i yok**. FAP/SCR alan adları FAP tipi/SCR varlığı config bayraklarıdır; **DPF zorunlu rejenerasyon veya AdBlue reset routine hex'i değildir**.
3. **C4 III `uds-map.json`:** tek araç (C4 III) capture'ı + topluluk overlay'leri; `D40C`/`D412` gibi bazı decode'lar `research_candidate`/DiagBox-derived (jyseojys/diag-server unlicensed hipotez); lisans repo düzeyinde proprietary, bu nedenle yalnız gitignored local data; `vehicle_verified:false`. `D400-D479` gibi ID'ler DB'de başka ECU/scope'larda var; net-new sayımı modül-bağlı tanımlar içindir.
4. **NEA2020 OTA extract:** `OTA_UPDATE.md` bir topluluk dokümanıdır; `31 01 0610 01` OTA güncellemesi **write/OTA servisidir**, read-only tier'da gönderilemez. `2E F020` örneği default Diagbox WiFi bilgisi içerir; sadece dokümantasyon. VSM/C6E2 ve BSRF/B7A9 DB'de zaten vardı; yeni değil.
5. **Astra L / Corsa F / Combo E / Doblo K9 hedefli `0x31` routine listesi ve `0x27` yeni seed-key bulunamadı.** Public kaynaklarda bu araçlar için UDS routine/seedkey dökümü yok; `Corsa F`/`Doblo K9` için GitHub repo aramaları 0 sonuç. Bu bir "yok" iddiası değil; yalnız bu taramada erişilebilen public kanallarda bulunamadı (login/paywall/Cloudflare engelleri §5'te).
6. **`erdesigns-delphi-obd/catalogs/stellantis.json`** DB'de zaten 327 routine sağlıyor; sentetik/placeholder olduğu için bu raporda yeni veri sayılmadı.
7. `url_ledger.py sync --strict` çalıştırılmadı (DB yazımı yasak); yeni URL'lerin ledger'a işlenmesi entegrasyon adımına bırakıldı. `url_ledger_tool_refs.json` güncellenmedi.

---

## 7. Solution-First Sonraki Adım (uygulama değil, öneri)

1. **Hemen entegrasyon (sonraki WP):** `data/staged/wp33_remaining_gaps/psa_opel/manifest.json` ile (a) DiagBox XML extract → `proxi_coding` (657 net-new param, platform A51/A55/A58/B5/B9/T6, `confidence=diagbox_xml`, `vehicle_verified:false`), (b) NEA2020 extract → `routines` (`0x0610`, `kind=psa_neumann_ota`/`diagbox_ota`) + `dids_pids` (`F021-F024`, `DB57`), (c) uds-map C4 III ESP MK100/DAE decode'ları → `dids_pids`/`ecu_topology` adayları (P2JO Corsa F ESPMK100_UDS ile çapraz etiketle), (d) BMF `0x2377` + 199 label zenginleştirmesi. Tümü gitignored local data.
2. **Gerçek doğrulama (bench/araç):** `SocketCAN + ISO-TP` ile:
   - BlueHDi DCM71/MD1CS003: `10 03` + `27 03/04` sonrası **read-only** `22 D519/D521/D526/D528/D53E/D540/D54A/D54B` logla; `31 01 DFxx` routine'lerini yalnız `RealWrite` + backup + park/dış ortam koşullarında bench'te tek tek test edip `ROUTINE_DFxx` isim eşlemesini doldur (normalde `0x31` read-only tier'da bloklu).
   - NEA2020 VSM: `10 03` → `27 03` seed al, `C6E2` ile key hesapla, `22 DB57`, `22 F021..F024` oku; `31 01 06 10 01` OTA başlatmayı **gerçek araçta çalıştırma**, sadece bench VSM üzerinde doğrula.
   - PureTech MG1CS042/VD56/V56: `0xDFE8` throttle housing testi ve `D624/D630-D633/D64F` okumaları; VD56/V56 için yeni throttle relearn RID'i için UDS RID taraması (0xDF00–0xDFFF) bench'te güvenli çerçevede.
3. **Yasal/OEM birincil kanal (kapalı değil, çözülebilir):** NEA2020/VSM/Astra L/Corsa F/Combo E/Doblo K9 için:
   - **EU Reg. (EU) 2018/858 RMI portalı** — Stellantis/PSA resmi tamir bilgisi aboneliği (saatlik/günlük; güncel 2026 fiyatı portalda doğrulanmalı) üzerinden OEM prosedür/telecoding/ECU bilgisi alınabilir.
   - **DiagBox 9.268+** (2026-04-10 BinUnlock duyurusu — ikincil kaynak, resmi değil) SGW'li yeni platformlarda (308 III, 408, Astra L) ECU tanıma/okuma desteği sunduğunu iddia ediyor; resmi PSA/Stellantis abonelik kanalıyla doğrulanmalı. Bu, SGW'nin "kapalı" olmadığını gösterir.
   - **Abrites PN020 (2026)** VSM 2022+ PIN için çalışan anahtar veya 95256 EEPROM dump ister (search snippet'inde PN020 fiyatı €800 + VAT); OpenLaunch read-only hedefi için gerekmez, fakat VSM key-learning ekosistemi resmi olarak vardır.
   - **Seed-key türetme (kendi aracında legal):** `PSA_SEED_KEY` + 16-bit key brute-force (`EcuKeyBruteforce.py` / `bruteForcePinFromCsv.cs` mantığı) ile 2-3 seed/key çiftinden EDC17C60 / V46_21 / MD1CS003 / MG1CS042 / BSI2010_EV için key doğrulanabilir; `0x27` yeni nesil BSI2020/VSM için license/seedkey tablosu yok — VSM `C6E2` OTA seviyesi dışında yeni seviye yok.
4. **Test/CI:** yeni JSON'lar salt veri; `tools/test_byo_import_wp28.py` benzeri staging import testi + `url_ledger.py sync --strict` (yetkili WP'de) + `verify_16gb_deterministic.py` gerekli. Bu track yalnız araştırma/staging yaptı; hiçbir kod yolu veya SQLite değiştirilmedi.

---

## 8. Track İstatistikleri

- Staged **indirilen** net-new veri dosyası: **12** (10 DiagBox XML + BSI.INI + uds-map.json)
- Staged türetilmiş/yerel extract: 3 (+1 LICENSE; manifest 16 kayıt)
- Net-new kayıt tahmini: **676** (657 DiagBox param + 10 uds-map + 8 NEA2020 + 1 BMF zone)
- Net-new hex/DTC kimliği: **9** (`F08F`, `79B`, `0610`, `DB57`, `F021`, `F022`, `F023`, `F024`, `2377`)
- Dead-end kayıt: **27** (bkz. §5)
- Rapor: `docs/WP33_HUNT_PSA_OPEL_2018PLUS.md`
