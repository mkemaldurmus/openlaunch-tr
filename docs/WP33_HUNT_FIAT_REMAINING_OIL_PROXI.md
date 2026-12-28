# WP33 Track 2 Derin Araştırma Raporu — Fiat / Alfa Romeo / Jeep Kalan Boşluklar (Oil Degradation Reset, İsimsiz `0x0214–0x0267` Rutinleri, PROXI Net-New Byte'lar, BCM `0x27` Seed-Key)

> **Tarih:** 2026-12-28 | **Ajan:** WP33 Track 2 Deep-Hunt (Fiat/Alfa/Jeep Remaining) | **Repo:** `/home/kemal/Desktop/openlaunch-tr`
> **Durum:** Tüm içerik `vehicle_verified: false` (yerel `data/` madenciliği, açık web/forum birincil ikincil kaynakları ve peer-reviewed makale; gerçek araç/tezgah doğrulaması yoktur).
> **Güvenlik Sınırı:** Gerçek araçta `0x2E` / `0x31` / `0x27` / PROXI yazma işlemleri **yalnızca** `SafetyMode::RealWrite` (`--allow-write`) + canlı-VIN yedeği + KOEO/KOER önkoşulları arkasında kalmalıdır. `RealReadOnly` / MCP salt-okunur kilitleri değiştirilmedi. Bu passta `.rs`, `.py` (repo), `PLAN.md`, `Cargo.*` veya `openlaunch_unified.sqlite` **değiştirilmedi**; `url_ledger.py sync` çalıştırılmadı.

---

## 1. Lokal Baz Çizgisi (SQLite `mode=ro` + Local First)

`file:/home/kemal/Desktop/openlaunch-tr/data/openlaunch_unified.sqlite?mode=ro` üzerinden pas başlangıcı ve sonu:

| Tablo | Fiat (başlangıç) | Alfa Romeo | Jeep | Not |
|---|---:|---:|---:|---|
| `dtcs` | 747 | 52 | 736 | Görev baz çizgisiyle uyumlu |
| `dids_pids` | **5748** → **5864** (pas sonu) | 861 | 4359 | +116: başka bir eşzamanlı ajanın WP32 staged verisini (36 IMA + 80 DPF/oil DID) DB'ye bağlaması; bu ajan DB'ye yazmadı |
| `routines` | **609** → **717** (pas sonu) | 0 | 0 | +108: WP32 `fiat_ima_dpf_oil_routines_wp32.json` rutinlerinin eşzamanlı entegrasyonu |
| `proxi_coding` (satır) | **174** → **178** (pas sonu) | 22 | 0 | +4: WP32 `bcm_rw_dids` (0x2023 vb.) satırları; **distinct byte_index değişmedi: Fiat 36 / Alfa 22** |
| `ecu_topology` | 99 | 20 | 29 | — |
| `ecus` | 1041 | 126 | 34 | Görev baz çizgisiyle uyumlu |
| `seedkey_refs` | 1 (`MM10JA`) | 0 | 0 | **BCM `0x18DA40F1` için DB'de seedkey kaydı yok** |

**Pas başı lokal keşifler (tekrar avlanmaması gerekenler):**
- `data/staged/wp32_deep_hunt/fiat/fiat_ima_dpf_oil_routines_wp32.json` (SHA-256 `cdab0922…4a7df`): 36 IMA, 80 DPF/oil DID, 108 routine, 4 BCM R/W DID (`0x2023` = 82B/98 param) zaten staged; bu passta **tekrarlanmadı**.
- `data/stellantis/psa-re-parsed/` (Apache-2.0) `routines.json` içinde `0x0214–0x0267` RID'leri mevcut ancak `ROUTINE_xxxx` isimsiz; sadece parametre ipuçları var (aşağıda §3.4).
- `data/stellantis/psa-re/diag/FIAT.full/BSI/BCM/ecu.yml` (commit `b4f092cd…76ef2`, Apache-2.0) **`0x18DA40F1` / `0x18DAF140` BCM** için `level 0x01` ve `0x03`, `algorithm: PSA_SEED_KEY`, `key: F18F` iddia ediyor (aşağıda §3.2; **çelişki uyarısıyla**).
- `data/stellantis/alfa-giulia-stelvio-pids/custompids.csv` (Giulia/Stelvio 2.2 EDC17C69, header `DA10F1`): `223813` yağ kalitesi, `22380C/D` otomatik/manuel yağ sayacı, `22380E` son yağ değişimi km, `223810` kalan km, `22380B` DPF rejenerasyon %; bunlar DB'de `alfaromeo`/`fiat` altında **zaten** mevcut (yeni değil).
- `data/stellantis/multiecuscan/supported_vehicles.json` (kaynak `https://www.multiecuscan.net/SupportedVehiclesList.aspx`): `EDC17C69 CF6`, `Marelli 8F3 CF5/CF5+`, `Marelli 9DF CF5+/CF6` MES tarafından Tipo/Egea, 500, 500X, Doblo, Ducato, Giulia/Stelvio, Renegade/Compass vb. için listelenmiş; `|ADJ|` işlemleri destekli (yağ reset özel adı bu dosyada yok).
- `data/stellantis/fiat_tr/wp18_deep_hunt/bosch-edc16c39-cf5-kwp2000/`: EDC16C39 CF5 için `21E0` yağ degradasyon, `21DF` kalan km, `21DC` son yağ bakımı km, `21DA` yağ sayacı (okuma; WP18'de zaten var).
- `data/stellantis/fiat_tr/fiatcan/initproxi/*.c`: PROXI çerçeveleme/tetik kodu var; byte haritası yok.
- `data/stellantis/fiat_tr/blackflag-ecu/data/*.json`: sadece araç/ECU listesi; routine/PROXI/yağ verisi yok.
- `docs/LOCAL_HIDDEN_COMMANDS_AUDIT.md` (pas sırasında başka ajanlarca üretildi; salt-okunur tarandı): `oil`/`proxi`/`dpf` anahtar kelimeleriyle eşleşen Stellantis/Fiat satırları yalnızca `suzuki-passthru-pro` (Suzuki) ve zaten bilinen dosyalar; Fiat oil-reset/PROXI için yeni gizli komut yok.

---

## 2. `url_ledger.py check` Denetim Tablosu (WP29 §7)

Pas içinde her repo/URL öncesi `python3 -B tools/url_ledger.py check <url...>` çalıştırıldı (`sync` **çalıştırılmadı**).

| URL / Kaynak | Ledger Sonucu | Aksiyon |
|---|---|---|
| `https://github.com/ludwig-v/psa-seedkey-algorithm` | `SKIP (DOWNLOADED_INGESTED, rows=139)` | Yeniden taranmadı; lokal kopya kullanıldı |
| `https://github.com/prototux/PSA-RE` | `SKIP (DOWNLOADED_TOOL_OR_REF, rows=0)` | Yeniden klonlanmadı; lokal `data/stellantis/psa-re` kullanıldı |
| `https://github.com/danardi78/Alfaromeo-Stelvio-PIDs` | `NEW_URL` | Fetch edilmedi; WP32'de bilinen 404/silinmiş repo |
| `https://etheses.bham.ac.uk/id/eprint/11516/1/VandenHerrewegen2021PhD.pdf` | `NEW_URL` | HTTP 200 (1.74 MB) → `/tmp`'ye indirildi, metin/görsel incelendi (stage edilmedi) |
| `https://ukrise.org/wp-content/uploads/2023/07/Beneath-the-Bonnet-a-Breakdown-of-Diagnostic.pdf` | `NEW_URL` | HTTP 200 (364 KB) → `/tmp`, incelendi |
| `https://github.com/janvdherrewegen/bootl-attacks` | `NEW_URL` | `/tmp`'ye shallow clone (commit `9337998f…`), GPL-3.0; cipher kodu yok |
| `https://github.com/yyilmazonur/Fiat-Tipo-Can-Analyzing` | `NEW_URL` | `/tmp`'ye shallow clone (commit `ab4859d2…`), MIT; README iddiaları var, PROXI byte tablosu yok |
| `https://clubtipo.eu/viewtopic.php` | `NEW_URL` | HTTP 200; "Legenda byte proxy" sayfası (yeni byte getirmedi) |
| `https://giuliaforums.com/threads/desirable-proxi-configurations.59285` | `NEW_URL` | HTTP 202 anti-bot proof-of-work challenge → bypass edilmedi, Dead-End; yalnız arama snippet'i kullanıldı |
| `https://chrysler200.com.ua/forum/thread-proksi-viravnivanie` | `NEW_URL` | HTTP 403 Cloudflare "Just a moment..." → bypass edilmedi, Dead-End |
| `https://web.archive.org/web/2024/https://www.fiatforum.com/threads/fiat-500-byte-lists.523677` (ve `cdx`/`available`) | `NEW_URL` | Wayback HTTP 404 / "Temporarily Offline" → Dead-End |
| `https://grep.app/api/search` | `NEW_URL` | Vercel Security Checkpoint → Dead-End |
| `https://searchcode.com/api/codesearch_I` | `NEW_URL` | HTTP 404 → Dead-End |
| `https://sourcegraph.com/.api/search/stream` | `NEW_URL` | HTTP 200; `18DA40F1`, `MJD8F3`, `VITESSEDESIREE`, `EDC17C69` vb. sorgular → yeni ilgili kod yok |
| `https://api.github.com/users/janvdherrewegen/repos` | `NEW_URL` | HTTP 200; sadece `bootl-attacks`, `janvdherrewegen.github.io` |
| `https://api.github.com/users/flaviodgarcia/repos` | `NEW_URL` | HTTP 404 |
| `https://api.github.com/search/repositories` | `NEW_URL` | Fiat/seed/PROXI/yağ sorguları → ilgili repo 0 |
| `https://download.fiatforum.bg/Diagnostic/Eobd/fiat_can.pdf` | `NEW_URL` | HTTP 200 (606 KB); 2000 tarihli Fiat KWP-on-CAN standardı, font encoding bozuk; routine tablosu `03-FF TBD` → Dead-End |
| `https://valuegarageequipment.com/media/mot_pro_updates/en_OilReset_Fiat FUNCLIST.pdf` | `NEW_URL` | HTTP 200 (114 KB); `OilReset_Fiat_V6.02`; Marelli 8F3 / EDC17CP52 kapsıyor, 9DF/EDC17C69 yok, hex yok |
| `https://giuliatech.com/t/help-on-android-auto-enabling/147` | `NEW_URL` | HTTP 200; yalnız zaten DB'de olan byte 115/157/161/163/174 |
| `https://giuliatech.com/t/enable-euro-paddle-shifter-neutral-on-the-alfa-romeo-giulia-stelvio-multiecuscan/108` | `NEW_URL` | HTTP 200; byte 156 (zaten DB'de) |
| `https://alfa-romeo-portal.com/attachment/59055-proxiconfig-pdf` | `NEW_URL` | HTTP 403 "Zugriff verweigert" (login) → Dead-End |
| `https://multiecuscan.net/forum/viewtopic.php` | `NEW_URL` | HTTP 404 (doğrudan); bir sayfa login istiyor → Dead-End; snippet'ler kullanıldı |
| `https://fiatforum.com/threads/carplay-retrofit.501367/page-2` / `.../guides/enabling-carplay-androidauto-on-a-uconnect-7.933` | `NEW_URL` | HTTP 403 (WAF/Cloudflare) → bypass edilmedi, Dead-End; snippet kullanıldı |
| `https://fiatforum.com/threads/fiat-500-byte-lists.523677` + `...problems-with-proxi-alignment...496016` + `...500x-change-oil-reset.500260` | `NEW_URL` | Aynı domainde doğrudan fetch 403; **yalnız arama snippet'leri** (Dead-End kaydı) |
| `https://diamini.it/degrado.html` | `NEW_URL` | HTTP 200 (5642 B); yağ degradasyon reset açıklaması |
| `https://stelvioforum.com/threads/sgw-bypass-patch-harness-solution-for-stelvio-giulia.12904/page-3` (+ `mes-oil-change-routines.24067`) | `NEW_URL` | Ledger kontrol edildi; snippet kullanıldı (doğrudan fetch denenmedi) |
| `https://giuliaforums.com/threads/proxy-alignment-changes-using-mes-to-add-features.60107` (+ `i-finally-got-my-software-updated.45694`, `my20-auto-on-driver-comfort.59809`, `number-of-service-coupon.54725/page-2`, `updating-2017-models-...46071/page-14`) | `NEW_URL` | Ledger kontrol edildi; giuliaforums anti-bot nedeniyle snippet kullanıldı |
| `https://500x.forumfree.it/`, `https://qvstore.pl/...`, `https://clubalfaromeo.nl/...`, `https://fiat500-forum.de/.../2449`, `https://multiecuscan.de/.../Multiecuscan20User20Guide.pdf`, `https://texa.it/.../texaedu-p5c-it.pdf`, `https://forum.alfa-romeo-portal.com/.../9871-...` | `NEW_URL` | Ledger kontrol edildi; snippet kullanıldı (paywall/login/Cloudflare yok; doğrudan fetch edilmedi) |
| `https://multiecuscan.net/SupportedVehiclesList.aspx` | `SKIP (CHECKED_NO_DATA, rows=0)` | Lokal `data/stellantis/multiecuscan/supported_vehicles.json` kullanıldı |
| `https://fiat500usaforum.com/.../33752-rvc-rear-view-camera-byte`, `https://tipo-forum.de/forum/thread/9576-gebrauchtes-uconnect-anlernen`, `https://alfa-romeo-portal.com/forum/thread/12533-...`, `https://goingoelectric.de/forum/viewtopic.php` | `NEW_URL` | Ledger kontrol edildi; yeni veri çıkmadı |

### 2.1 Bu passta `NEW_URL` dönen URL'lerin tam listesi
- `https://github.com/danardi78/Alfaromeo-Stelvio-PIDs`
- `https://etheses.bham.ac.uk/id/eprint/11516/1/VandenHerrewegen2021PhD.pdf`
- `https://embercrypt.com/assets/pubs/Automotive_Firmware_Extraction_Analysis.pdf`
- `https://clubtipo.eu/viewtopic.php`
- `https://fiatforum.com/threads/carplay-retrofit.501367/page-2`
- `https://fiatforum.com/guides/enabling-carplay-androidauto-on-a-uconnect-7.933`
- `https://fiatforum.com/attachments/retrofit-european-7-uconnect-touchscreen-radio-in-2016-lm-abarth-595-pdf.400123`
- `https://ukrise.org/wp-content/uploads/2023/07/Beneath-the-Bonnet-a-Breakdown-of-Diagnostic.pdf`
- `https://github.com/janvdherrewegen/bootl-attacks`
- `https://github.com/yyilmazonur/Fiat-Tipo-Can-Analyzing`
- `https://giuliaforums.com/threads/desirable-proxi-configurations.59285`
- `https://chrysler200.com.ua/forum/thread-proksi-viravnivanie`
- `https://web.archive.org/web/2024/https://www.fiatforum.com/threads/fiat-500-byte-lists.523677`
- `https://web.archive.org/web/2024/https://www.fiatforum.com/threads/carplay-retrofit.501367/page-2`
- `https://grep.app/api/search`
- `https://api.github.com/users/janvdherrewegen/repos`
- `https://github.com/janvdherrewegen`
- `https://api.github.com/users/flaviodgarcia/repos`
- `https://github.com/flaviodgarcia`
- `https://api.github.com/search/repositories`
- `https://archive.org/wayback/available`
- `https://web.archive.org/cdx/search/cdx`
- `https://download.fiatforum.bg/Diagnostic/Eobd/fiat_can.pdf`
- `https://valuegarageequipment.com/media/mot_pro_updates/en_OilReset_Fiat FUNCLIST.pdf`
- `https://giuliatech.com/t/help-on-android-auto-enabling/147`
- `https://giuliatech.com/t/enable-euro-paddle-shifter-neutral-on-the-alfa-romeo-giulia-stelvio-multiecuscan/108`
- `https://alfa-romeo-portal.com/attachment/59055-proxiconfig-pdf`
- `https://alfa-romeo-portal.com/forum/thread/12533-proxy-konfiguration-funktionen`
- `https://goingoelectric.de/forum/viewtopic.php`
- `https://searchcode.com/api/codesearch_I`
- `https://sourcegraph.com/.api/search/stream`
- `https://multiecuscan.net/forum/viewtopic.php`
- `https://fiat500usaforum.com/forum/fiat-500-forums/fiat-500-general-discussion/33752-rvc-rear-view-camera-byte`
- `https://fiat500-forum.de/forum/thread/2890-uconnect-7-carplay-android-auto-nachträglich-freischalten`
- `https://tipo-forum.de/forum/thread/9576-gebrauchtes-uconnect-anlernen`
- `https://diamini.it/degrado.html`
- `https://500x.forumfree.it/`
- `https://forum.alfa-romeo-portal.com/forum/thread/9871-manueller-reset-serviceanzeige-ölwechsel`
- `https://multiecuscan.de/wp-content/uploads/2018/02/Multiecuscan20User20Guide.pdf`
- `https://qvstore.pl/blogs/aktualnosci/kreski-zamiast-terminu-nastepnego-przegladu-w-alfa-romeo-jak-przywrocic-wskazanie`
- `https://clubalfaromeo.nl/technisch-66/onderhoudsinterval-geeft-streepjes-aan-na-service-beurt`
- `https://fiat500-forum.de/forum/thread/2449-tft-display-neues-aussehen-verleihen`
- `https://fiatforum.com/threads/500x-change-oil-reset.500260`
- `https://fiatforum.com/threads/fiat-500-byte-lists.523677`
- `https://fiatforum.com/threads/problems-with-proxi-alignment-failed-to-connect-to-body-computer-bcm.496016`
- `https://giuliaforums.com/threads/i-finally-got-my-software-updated.45694`
- `https://giuliaforums.com/threads/my20-auto-on-driver-comfort.59809`
- `https://giuliaforums.com/threads/number-of-service-coupon.54725/page-2`
- `https://giuliaforums.com/threads/proxy-alignment-changes-using-mes-to-add-features.60107`
- `https://giuliaforums.com/threads/updating-2017-models-to-android-auto-apple-carplay.46071/page-14`
- `https://stelvioforum.com/threads/mes-oil-change-routines.24067`
- `https://stelvioforum.com/threads/sgw-bypass-patch-harness-solution-for-stelvio-giulia.12904/page-3`
- `https://stelvioforum.com/threads/sgw-bypass-patch-harness-solution-for-stelvio-giulia.12904`
- `https://texa.it/wp-content/uploads/2021/02/texaedu-p5c-it.pdf`

---

## 3. Doğrulanmış Yeni Bulgular

### 3.1 PROXI — 14 Net-New Byte Indeksi + 3 Zenginleştirme + 5 Yapı Notu
**Staged dosya:** `data/staged/wp33_remaining_gaps/fiat_remaining/proxi_wp33_net_new_fiat_alfa.json` (SHA-256 `12d57055…c3b58`, 21199 B)
**Kaynak türü:** forum/web (`public-forum-reference`), `confidence: community_forum_reported`, tamamı `vehicle_verified: false`. Mevcut DB'deki 174→178 Fiat ve 22 Alfa satırı / 36 Fiat + 22 Alfa distinct byte_index ile karşılaştırıldı; aşağıdaki **14 byte_index DB'de hiç yok**.

#### Fiat (8 yeni byte_index)
| Byte | Platform | Özellik | Değerler | Kaynak | Güven |
|---:|---|---|---|---|---|
| **42** | Fiat 500 (312) | Motor tipi grubu (Engine Types 1–11) | `0x82` = #6 / 0.9 MultiAir (kaynakta açık verilen tek değer) | fiatforum 523677 (snippet) | forum_reported |
| **44** | Fiat 500 (312) | Sürüş modu (City/Sport) | `0x71` City; `0x75` Sport | fiatforum 523677 | forum_reported |
| **49** | Fiat 500 (312) | Kilometre birimi | `0x10` km; `0x20` miles | fiatforum 523677 | forum_reported |
| **57** | Fiat 500 (312) pre-2009 | Hız sabitleyici (<2009) | `0x94` Enable; `0x84` Disable | fiatforum 523677 | forum_reported |
| **79** | Fiat 500 (312) / Abarth 595 | Şanzıman tipi | `0x11` Manual; `0x12` Selespeed; `0x13` DDCT; `0x14` Automatic | fiatforum 523677 + 496016 (2019 500 Pop 1.2'de byte 79 değişimi ABS uyarısını giderdi) | forum_reported |
| **81** | Fiat 500 (312) | Motor tipi kodu | `0x61` type 6 / 0.9 MultiAir; `0x71` type 7 / 0.9 MultiAir; `0xB1` Turbo Abarth | fiatforum 523677 | forum_reported |
| **82** | Fiat 500 (312) 2009+ | Hız sabitleyici (>2009) | `0x03` Enable; `0x02` Disable | fiatforum 523677 | forum_reported |
| **161** | Fiat 500X (334) / yeni ETM 500 | ETM AA/CarPlay modu | `0x00` yok; `0x01` sadece CarPlay; `0x02` sadece Android Auto; `0x03` ikisi de | multiecuscan forum (zisisv, resmi wiTECH modu olarak raporlanmış) + 500x.forumfree | forum_reported; 500C Hybrid'de fabrikadan `00` raporlandığı için platform varyantı notu |

#### Alfa Romeo (6 yeni byte_index, 7 entry)
| Byte | Platform | Özellik | Değerler | Kaynak | Güven |
|---:|---|---|---|---|---|
| **60** | Giulia (952) / Stelvio (949) | `DRL_Turn_Light_Strategy` (sinyalde DRL kısma) | bit 3 (`0x08`); Fiat Tipo'daki aynı bit ile çapraz doğrulama (`0x05`→`0x0D`) | stelvioforum epsonix | forum_reported |
| **74** (üst nibble) | Giulia / Stelvio | Servis kuponu sayısı | `0xA?` = varsayılan 10 kupon; `0xF?` = maksimum 15 kupon | clubalfaromeo.nl (teknik doküman alıntısı) | forum_reported |
| **74** (alt nibble) | Giulia / Stelvio | Easy Access menüsü | `0xA7`/`0xA3` = menü yok; `0xAB` = menü görünür (bazı araçlarda seçenek kalıcı olmadı) | giuliaforums 45694 + 60107 | forum_reported; düşük kesinlik |
| **75** | Giulia / Stelvio | Servis aralığı | `değer = km / 500` (hex); `0x00`=0, `0x0F`=7500, `0x14`=10000, `0x1E`=15000, `0x28`=20000, `0x3C`=30000, `0x64`=50000, `0xFF`=127500 km | giuliaforums 54725/2 + qvstore.pl blog | multi_forum_reported |
| **78** | Giulia / Stelvio | Auto Comfort / Auto-on Driver Comfort | bit 6 (`0x40`); `0x00` kapalı → `0x40` açık (uzaktan çalıştırmada arka cam rezistansı ~39 °C) | giuliaforums 60107 + 59809 | forum_reported; HVAC 14xx/1429+ / CSWM 9.00 şartı notu |
| **109** | Giulia / Stelvio | `DRL_Menu_Enable` | bit 4 (`0x10`); `0xE5`→`0xF5` (EU), Fiat Tipo'da `0xA5`→`0xB5` | stelvioforum epsonix + Fiat DB satırı | forum_reported; ülke/firmware'e bağlı görünmeyebilir |
| **148** | Giulia / Stelvio | Auto Comfort menüsü (ETM ekranı) | bit 5 (`0x20`); `0x00`→`0x20` | giuliaforums 60107 + 59809 | forum_reported; Fiat 148 (Uconnect tipi) ile karıştırılmamalı |

#### Zenginleştirmeler (mevcut byte'lar; yeni byte_index değil)
- **Alfa byte 108 bit tanımları** (giuliaforums 59285): bit 1 (`0x02`) = Tip Start; bit 2 (`0x04`) = Twilight/Dusk Sensörü; bit 7 (`0x80`) = soğutma sıvısı seviye sensörü (forum teknik doküman alıntısı). Fabrika EU `0x06` (bit1+bit2), dusk disable `0x02`, US / EU remote-start `0x07`. **WP28'deki "Remote Engine Start / Key Fob Function Enable" adlandırmasıyla çelişiyor** → üzerine yazılmadan önce inceleme gerekir.
- **Fiat byte 65** (TFT görünüm): `0x00` pop; `0x20` Sport; `0x40` Turbo; `0x60` Abarth (fiatforum 523677 + fiat500-forum.de 2449 `00→20` doğrulaması).
- **Fiat 500X byte 148 USB port değerleri** (500x.forumfree): `0x05` 1×USB+AUX; `0x07` 1×USB+AUX+SD; `0x0B`/`0x08`/`0x09` armrest USB'li varyantlar (forum metni aynen staged dosyada).
- **Yapı notları:** Alfa PROXI 12–21 tester kodu (otomatik), 22–25 üretim tarihi BCD YYYYMMDD, 26–57 EOL tabloları (dokunulmaz), 58–250 araç ayarları; byte 106 = uzunluk (`0x9D`=157, `0xFA`=250).

### 3.2 BCM `0x27` (`0x18DA40F1`) Seed-Key — Açık Literatür Cipher'ı Bulundu; Hazır Kod Yok
**Staged dosya:** `data/staged/wp33_remaining_gaps/fiat_remaining/bcm_0x27_seedkey_evidence_wp33.json` (SHA-256 `2ce8ff6b…a6a99`, 6960 B)

1. **Peer-reviewed açık cipher (ESORICS 2018 + Birmingham PhD 2021):**
   - Van den Herrewegen & Garcia, *Beneath the Bonnet: A Breakdown of Diagnostic Security*, ESORICS 2018, LNCS 11098, s.305–324, DOI `10.1007/978-3-319-99073-6_15`; tez: `etheses.bham.ac.uk/id/eprint/11516/1/VandenHerrewegen2021PhD.pdf` (§4.3.3, §4.4.2, Tablo 4.2, Listing 4.1).
   - **Cipher:** iki adet 16-bit LFSR, toplam **24 tur** (ilk 8 tur `S[0]`/`S[2]` sabitleri, kalan 16 tur ön-işlenmiş challenge bitleri), başlangıç durumu `0xFFFF`; `P2` permütasyonu: `b7..b0 → b3 b0 b6 b1 b7 b4 b2 b5`; 32-bit cevap iki LFSR durumunun birleştirilmesiyle elde edilir.
   - **Sabitler (Tablo 4.2 / Tablo 2):**
     | ECU | S[0] | S[1] | S[2] | S[3] | taps | start |
     |---|---:|---:|---:|---:|---:|---:|
     | Fiat BSI 2012+ (Delphi, 500) | `0x12` | `0xDC` | `0x34` | `0x7A` | `0x8408` | `0xFFFF` |
     | Fiat BSI 2012− (Delphi, Grande Punto) | `0x21` | `0xDC` | `0x43` | `0x7A` | `0x3423` | `0xFFFF` |
     (Metinde `S[0]`/`S[2]` nibble'larının firmware'de ters olduğu notu var.)
   - **Yayınlanmış gerçek CAN trace (Listing 4.1, `0x18da40f1` ↔ `0x18daf140`):**
     - `10 02` → `50 02 00 32 01 F4 00`
     - `27 01` → `67 01 81 6E E7 F8 00` (**seed `81 6E E7 F8`**)
     - `27 02 AC EB 3E 3E` → `67 02 78 00 00 00` (**key `AC EB 3E 3E`**)
     - `2E F1 85 …`, `2E F1 84 …`, `31 01 FF 00 FF CF 9F` → `71 01 FF 00 00 00` (**RID `0xFF00` eraseMemory**, RAM aralığı) — BSI programming sequence için ek doğrulanmış hex.
   - **Hazır açık kaynak implementasyon:** **YOK**. Bu passta scratch ortamda 9 farklı LFSR/CRC/Fibonacci/Galois modeli, 24 seed-byte permütasyonu, bit/byte sıra varyantları, nibble-ters sabitler, 9 tap maskesi, çıktı byte/interleave dönüşümleri ve kısıtlı stream varsayımlarında 65.536 maske brute-force denendi; **`816EE7F8 → ACEB3E3E` eşleşmesi üretilemedi**. Metin, drop-in implementasyon için yeterince belirgin değil (LFSR kablolaması/bit zamanlaması/çıktı birleştirme net değil). Bu nedenle araçta kullanılmamalı; yalnız test vektörü olarak değerlidir.

2. **Lokal `PSA-RE` iddiası (Apache-2.0, commit `b4f092cd…`):**
   - `data/stellantis/psa-re/diag/FIAT.full/BSI/BCM/ecu.yml`: request `0x18DA40F1`, response `0x18DAF140`, `cars: ['MCV','X250FL']` (MCV = Fiat Fiorino III/Qubo; X250FL = Fiat Ducato III ph2); `level 0x01` ve `0x03` → `algorithm: PSA_SEED_KEY`, `key: F18F`.
   - `data/stellantis/psa-re/dbmuxev/diag.py` `psa_seed_key(seed, constant)` uygulaması ve `data/staged/seedkey_and_routines/psa-seedkey-algorithm/algorithm.py` (GPL-3.0, commit `5aef5117…`) aynı sonucu veriyor. **Ancak `81 6E E7 F8` + `F18F` → `76 67 1F FF` çıkıyor; yayınlanmış Fiat trace'inin `AC EB 3E 3E` değeriyle UYUŞMUYOR.**
   - **Atıf uyarısı:** `ludwig-v/psa-seedkey-algorithm/ECU_KEYS.md` içinde `BCM = F18F` satırı **"Trunk motor ECU (BCM)"** başlığı altında; bu PSA'nın `VERINS_MOTORISES` (bagaj kapağı motoru ECU'su, `tx 0x76B / rx 0x66B`, `data/stellantis/pypsadiag/json/BCM/VERINS_MOTORISES.json`) düğümü. Fiat body computer ile aynı düğüm olmayabilir; `PSA-RE` Fiat BSI/BCM için `F18F` ataması muhtemelen hatalı bir genelleme veya yalnız PSA-türevi bir varyant için geçerli. **Araçta kullanılmamalı.**
   - **Verdict:** `0x18DA40F1` için açık kaynak durum **kısmi**: peer-reviewed cipher tanımı + sabitler + bir gerçek trace var; çalışan kod yok; lokal `PSA_SEED_KEY/F18F` iddiası trace ile çelişiyor. Bench/tezgah doğrulaması ve yeni seed/key çifti (WP31 pasif dinleme) gerekli.

### 3.3 Oil Degradation Reset — Ham Hex Komutları Public Değil; Okuma DID'leri ve Tool-Ayarları Doğrulandı
**Staged dosya:** `data/staged/wp33_remaining_gaps/fiat_remaining/oil_degradation_reset_evidence_wp33.json` (SHA-256 `4b4059dc…5e5536`, 7379 B)

- **Ham reset komutu bulunamadı:** MJD 8F3 / MJD 9DF / EDC17C69 için `0x31 0x01 <RID>` start-routine payload'ı, `0x2E` yazma payload'ı veya `0x31 0x03` results sequence'i local DB/PSA-RE'de, IT/PL/RU/TR/EN public forumlarda, GitHub/Sourcegraph'ta veya public tool listelerinde **yok**. `raw_reset_commands_found: 0`.
- **Doğrulanmış okuma DID'leri (hepsi `access: read`, `0x22`):**
  `0x3813` (yağ degradasyon/kalan %, 2B; Giulia EDC17C69 `((A*256)+B)*100/65535`), `0x380C` (otomatik yağ sayacı, 1B), `0x380D` (manuel yağ değişim sayacı, 1B; Giulia CSV), `0x380E` (son yağ bakımı km, 3B), `0x3810` (kalan km/aralık, 2–3B), `0x3811` (yağ uyarı lambasından beri km, 3B), `0x18EF` (engine oil condition, 1B; EDC17CP52_UDS), `0x1869` (yağ viskozite arızasından beri km, 3B; HDI_8DF3/9DF).
- **Tool fonksiyon adları (public kanıt, ham hex değil):**
  - **MultiECUScan User Guide s.49:** *"for vehicles equipped with DPF you also need to reset the Oil Change indicator in engine control module. Connect to the engine control module, then go to Adjustments and execute 'Oil Change' procedure."*
  - **AlfaOBD** (500X forumfree): motor ECU → aktif diyagnoz → **"sostituzione olio"** guided procedure; servis reset'inden ayrı.
  - **DIAmini** (`diamini.it/degrado.html`, HTTP 200): bazı araçlarda manuel gaz/fren 7× prosedürü; MultiAir/TwinAir özel yağ değişimi komutu; Ducato 2.2 JTD (Ford motoru) kendi prosedürü; DIAmini 3.3 ile Giulia/Stelvio 2.0 turbo benzin vb.; 3.5 ile FireFly 1.0 T3/1.3 T4.
  - **OilReset_Fiat_V6.02 funclist** (valuegarageequipment): Marelli 8F3 CF5/5+ EOBD (1.3 JTD ve Ducato FL 2.3 JTD) + Bosch EDC17CP52 CF5/5+ (Ducato FL 3.0 JTD) listeleniyor; **9DF/EDC17C69 bu eski sürümde yok**, hex yok.
  - **TEXA IDC5** dokümanı: DPF'li dieselde "Sostituzione Olio (solo per allestimento DPF)" iki sayacı sıfırlar (50.000 km / %100 rejenerasyon); service reset'ten ayrı.
  - **MES supported vehicles (lokal JSON):** EDC17C69 CF6, Marelli 8F3, Marelli 9DF için `ADJ` destekli modüller arasında (yağ reset özel fonksiyon adı bu dosyada yok).
- **Sonuç:** Yağ degradasyon reset'i lisanslı tool'larda motorecu içinde gerçek bir "adjustment" prosedürü, fakat tel seviyesindeki `0x31/0x2E` baytları public değil. `0x3813` salt-okunur; `0x2E 38 13` gibi bir yazma **kanıtsız/tehlikeli** — denenmemeli.

### 3.4 İsimsiz `0x0214–0x0267` Rutinleri — Public Etiket Bulunamadı; Parametre İpuçları Çıkarıldı
**Staged dosya:** `data/staged/wp33_remaining_gaps/fiat_remaining/psa_unnamed_routines_0214_0267_analysis_wp33.json` (SHA-256 `be688ced…14e8680`, 17434 B) — WP32 staged ham kayıtlarını tekrar etmeden analiz/ipucu dosyası.

- İncelenen RID'ler: `0x0214, 0x0215, 0x0219, 0x021A, 0x0225, 0x0227, 0x0235, 0x0240, 0x0260, 0x0266, 0x0267`; **29 ECU-RID satırı**, `public_labels_found: 0`.
- `PSA-RE FIAT.full` (Apache-2.0) ve public web/forum/Sourcegraph taramasında bu RID'lere isim veren hiçbir kaynak yok; SID208'in aynı ID aralığındaki `0x0214/0x0219/0x021A/0x0240` kayıtları da isimsiz (SID208'de isimli olanlar `0x0201–0x0213`, `0x0243`).
- **Parametre tabanlı ipuçları:**
  - `0x0219`: `VITESSEDESIREE` ("desired speed") `uint8` parametresi (EDC17CP52_UDS / HDI_8DF2 / HDI_8DF3 / HDI_9DF / SID208); EDC17CP52_UDS ayrıca `RECORD_DATA_IDENTIFIER_0219_5` uint8 döndürüyor → hız/setpoint ilişkili aday; yağ reset/DPF regen etiketi değil.
  - `0x021A`: `DPF_PRESSURE_SENSOR` enum (default `0x00`) parametresi yalnız EDC17CP52_UDS'de; HDI_9DF ve SID208'de de mevcut → DPF diferansiyel basınç sensörü rutini/testi için en güçlü aday; yağ reset değil.
  - `0x0215`, `0x0266`, `0x0267`: yalnız `RESULT_OF_THE_OPERATION` `uint8` döndürüyor; `0x0235`: EDC17CP52_UDS'de `ROUTINE_CONTROL_OPTION_RECORD_1` enum.
  - `0x0214`, `0x0225`, `0x0227`, `0x0240`, `0x0260`: parametre/sonuç yok; hiçbir public etiket yok.
- Sonuç: Bu RID'ler için isim/amaç çözümü **lisanslı tool oturumunun pasif CAN dinlemesi** (WP31 `sniff-learn`) veya firmware RE gerektirir; `0x0214–0x0267` aralığında yağ reset RID'i **henüz kanıtlanmadı**.

---

## 4. Staged Dosyalar ve SHA-256

Dizin: `/home/kemal/Desktop/openlaunch-tr/data/staged/wp33_remaining_gaps/fiat_remaining/` (gitignored; `manifest.json` dahil 5 dosya; 4 veri/kanıt dosyası):

| Dosya | Boyut | SHA-256 | İçerik / Sayılar | Lisans | `vehicle_verified` |
|---|---:|---|---|---|---|
| `proxi_wp33_net_new_fiat_alfa.json` | 21199 B | `12d5705577e23f947e1c7ad8c0ec3621236d03f15800ddc3c1438926220c3b58` | 15 entry; Fiat 8 yeni byte (`42,44,49,57,79,81,82,161`), Alfa 6 yeni byte (`60,74,75,78,109,148`); 14 yeni byte_index; 3 enrichment; 5 yapı notu | `public-forum-reference`/`public-web-reference` | **false** |
| `bcm_0x27_seedkey_evidence_wp33.json` | 6960 B | `2ce8ff6bfefe89e3618d151b9968bff3413c953570bd3655bf37b0973eba6a99` | 2 BSI sabit seti, 1 yayınlanmış trace (`816EE7F8→ACEB3E3E`), RID `0xFF00`, 2 hesaplanmış `PSA_SEED_KEY` vektörü, çelişki analizi | `Apache-2.0` (PSA-RE) + peer-reviewed makale atfı + `GPL-3.0` (psa-seedkey-algorithm ref) | **false** |
| `psa_unnamed_routines_0214_0267_analysis_wp33.json` | 17434 B | `be688ced4c853f69fb6bf4a3a2453d068fbd4cbd350bec40cf30abada14e8680` | 11 RID, 29 ECU-RID satırı, 0 public etiket, parametre ipuçları | `Apache-2.0` (PSA-RE parsed) | **false** |
| `oil_degradation_reset_evidence_wp33.json` | 7379 B | `4b4059dcbda995c7a46eb02185a4dd0846484985b25c9c021ce6a0704e5e5536` | 8 okuma DID'i, 8 tool kanıtı, **0 ham reset komutu** | `Apache-2.0` + public-web/forum | **false** |
| `manifest.json` | 3232 B | (manifest) | 4 dosyanın size/sha256/counts/commit kaydı | — | **false** |

> Not: Upstream repo/PDF staged edilmedi. `janvdherrewegen/bootl-attacks` (GPL-3.0, `9337998f…`) ve `yyilmazonur/Fiat-Tipo-Can-Analyzing` (MIT, `ab4859d2…`) yalnız `/tmp/opencode/fiat_wp33` altında incelendi; tez ve WOOT PDF'leri `/tmp`'de okundu (telif nedeniyle `data/` altına kopyalanmadı). `PSA-RE` commit `b4f092cdd1f8001bb20d1d11861ddaf6c6c76ef2`; `ludwig-v/psa-seedkey-algorithm` commit `5aef5117ac385608134fdc631e3ea5787600458c`.

---

## 5. Dead-End Ledger (2026-12-28)

| # | Hedef / Kaynak | URL | Kanal | Durum / Sebep |
|---:|---|---|---|---|
| 1 | Fiatforum thread'leri (`fiat-500-byte-lists.523677`, `problems-with-proxi...496016`, `carplay-retrofit.501367`, `guides/enabling-carplay...`, `500x-change-oil-reset.500260`) | `https://www.fiatforum.com/threads/...` | Forum | Doğrudan fetch **HTTP 403** (WAF/Cloudflare); bypass edilmedi; yalnız arama snippet'leri kullanıldı |
| 2 | GiuliaForums PROXI/comfort/coupon thread'leri | `https://www.giuliaforums.com/threads/...` | Forum | **HTTP 202 anti-bot proof-of-work challenge**; bypass edilmedi; snippet kullanıldı |
| 3 | Chrysler200.ua forum PROXI thread | `https://chrysler200.com.ua/forum/thread-proksi-viravnivanie` | Forum | **HTTP 403 Cloudflare "Just a moment..."**; bypass edilmedi |
| 4 | Wayback Machine (fiatforum 500 byte list/carplay arşivi, CDX/available API) | `https://web.archive.org/...`, `https://archive.org/wayback/available` | Arşiv | Wayback 404 / **"Internet Archive: Temporarily Offline"** |
| 5 | Alfa Romeo Portal `PROXICONFIG.pdf` eki | `https://alfa-romeo-portal.com/attachment/59055-proxiconfig-pdf/` | Forum eki | **HTTP 403 "Zugriff verweigert"** (login gerekli); bypass edilmedi |
| 6 | MultiECUScan forum thread'leri | `https://multiecuscan.net/forum/viewtopic.php?t=6441`, `?p=29443` | Forum | Doğrudan **HTTP 404**; bir sayfa **"board requires you to be registered and logged in"**; yalnız index snippet'leri kullanıldı |
| 7 | grep.app public code search API | `https://grep.app/api/search` | Kod arama | **Vercel Security Checkpoint** challenge; bypass edilmedi |
| 8 | searchcode.com API | `https://searchcode.com/api/codesearch_I/` | Kod arama | **HTTP 404 page not found** |
| 9 | GitHub user API `flaviodgarcia` | `https://api.github.com/users/flaviodgarcia/repos` | API | **HTTP 404 Not Found** |
| 10 | GitHub repo search + Sourcegraph code search (`18DA40F1`, `MJD8F3`, `VITESSEDESIREE`, `EDC17C69 oil`, `psa_seed_key`, `ROUTINE_0214` vb.) | `api.github.com/search/repositories`, `sourcegraph.com/.api/search/stream` | Kod/Repo | İlgili yeni repo/kod **0** (Caruspex/SavvyCAN/CarWatch sadece adres sabitleri) |
| 11 | Fiat 2000 KWP-on-CAN standardı `fiat_can.pdf` | `https://download.fiatforum.bg/Diagnostic/Eobd/fiat_can.pdf` | OEM PDF | HTTP 200 fakat font encoding bozuk/OCR'suz okunamıyor; routine ID tablosu `01-02 excluded`, `03-FF TBD`; yağ reset yok |
| 12 | `OilReset_Fiat_V6.02` funclist | `https://valuegarageequipment.com/media/mot_pro_updates/en_OilReset_Fiat FUNCLIST.pdf` | Tool PDF | HTTP 200; **Marelli 9DF ve EDC17C69 bu sürümde yok**, ham hex yok |
| 13 | MJD 8F3/9DF & EDC17C69 **ham oil degradation reset hex** (`0x31 0x01 <RID>` / `0x2E`) | IT/PL/RU/TR/EN forumlar + GitHub/GitLab/Gitee/Gist + tool listeleri | Çok kanallı | Public kaynaklarda **bulunamadı**; yalnız lisanslı tool UI prosedür adları var (MES "Oil Change", AlfaOBD "sostituzione olio") |
| 14 | `0x0214–0x0267` rutin etiketleri | PSA-RE FIAT.full + web/Sourcegraph | Lokal + web | **0 public etiket**; yalnız `0x0219` "desired speed" ve `0x021A` "DPF_PRESSURE_SENSOR" parametre ipuçları |
| 15 | BCM `0x18DA40F1` seed-key çalışan açık kaynak kod / trace reprodüksiyonu | ESORICS 2018 / tez + `bootl-attacks` + Gemini/scratch denemeleri | Literatür + kod | Yayınlanmış cipher mevcut; **hazır kod yok**, scratch reprodüksiyon `816EE7F8→ACEB3E3E` eşleşmedi; `PSA-RE F18F` iddiası trace ile çelişiyor |
| 16 | `Fiat-Tipo-Can-Analyzing` reposu | `https://github.com/yyilmazonur/Fiat-Tipo-Can-Analyzing` | GitHub | MIT, commit `ab4859d2…`; README PROXI aktivasyonu iddia ediyor fakat **byte dizisi/tablo yok** (yalnız DBC + 15 satır script) |
| 17 | `bootl-attacks` reposu | `https://github.com/janvdherrewegen/bootl-attacks` | GitHub | GPL-3.0, commit `9337998f…`; glitch/bootloader araçları var, **Fiat cipher kodu yok** |

---

## 6. Dürüst Sınırlar (`vehicle_verified: false`)

1. **Hiçbir kayıt gerçek araçta/tezgah ECU'sunda doğrulanmadı.** PROXI byte'ları forum raporlarıdır; firmware/BCM sürümüne, platforma ve ülkeye göre değişebilir. Yanlış PROXI yazımı gösterge/ODO/ayar kaybına yol açabilir; tam orijinal PROXI yedeği olmadan yazılmamalıdır.
2. **Forum snippet'leri doğrudan sayfa fetch'i değildir:** `fiatforum.com` 403, `giuliaforums.com` 202 anti-bot, `chrysler200.com.ua` Cloudflare, `alfa-romeo-portal` 403 login, `multiecuscan.net/forum` 404/login nedeniyle bu sayfaların içeriği yalnız arama motoru snippet'lerinden alındı; snippet'lerde kırpma/yanlış yorum riski vardır, `confidence` düşük tutuldu.
3. **Bazı snippet kaynakları doğrudan indirilmedi** (yalnız ledger check yapıldı; ör. stelvioforum, giuliaforums, 500x.forumfree, qvstore, clubalfarolomeo, multiecuscan.de PDF, texa.it PDF).
4. **BCM cipher reprodüksiyonu başarısız:** Yayınlanan algoritma metni tek başına çalışan kod üretmeye yetmedi; `PSA-RE` F18F uygulaması peer-reviewed trace ile uyuşmuyor. Bu bir "algoritma yok" iddiası değildir — açık literatürde cipher tanımı ve sabitleri vardır; eksik olan çalışan implementasyon/doğrulanmış ikinci vektördür.
5. **`0x0214–0x0267` etiketleri ve ham oil reset hex'i bulunamadı** — bu "hiçbir yerde yok" demek değildir; ticari tool kaynak kodları/ODX/wiTECH veritabanları kapalıdır ve lisanslı tool oturumunun pasif dinlenmesi (WP31) ile yasal olarak çıkarılabilir.
6. **Eşzamanlı DB değişimi:** Pas sırasında başka bir ajan WP32 staged dosyasını `openlaunch_unified.sqlite`'a bağladı (Fiat dids 5748→5864, routines 609→717, proxi 174→178; distinct PROXI byte_index değişmedi). Bu ajan DB'ye yazmadı; rapordaki baz çizgisi pas başı değerlerini ve pas sonu gözlemini birlikte verir.
7. **Arama motoru kotası:** Pas sonuna doğru websearch sağlayıcısı günlük kotasını doldurdu; kalan doğrulamalar doğrudan public URL fetch ve lokal veriyle yapıldı. Bu nedenle bazı dil/forum aramaları (özellikle JA/KO/ZH) bu passta tamamlanamadı; Fiat için öncelikli diller (IT/PL/RU/TR/EN) kapsandı.

---

## 7. Çözüm-Öncelikli Sonraki Adım (WP30 §8)

1. **Entegrasyon (ayrı uygulama WP'si):** `data/staged/wp33_remaining_gaps/fiat_remaining/manifest.json` ile:
   - `proxi_wp33_net_new_fiat_alfa.json` → `proxi_coding` (14 yeni byte_index, 15 entry; platform + `confidence=community_forum_reported`, `vehicle_verified:false`); `enrichments` mevcut WP28 satırlarıyla çelişki kontrolünden sonra (özellikle Alfa byte 108) birleştirilmeli.
   - `bcm_0x27_seedkey_evidence_wp33.json` / `oil_degradation_reset_evidence_wp33.json` / `psa_unnamed_routines_0214_0267_analysis_wp33.json` → referans/`seedkey_refs`/`source` metadata olarak bağlanabilir; ancak **kanıt dosyaları doğrudan DB satırı değildir**.
2. **Yasal doğrulama (WP31 `sniff-learn`):** Kendi aracında/tezgahında lisanslı **MultiECUScan / AlfaOBD** oturumu sırasında `OBD2 Y-splitter + CANable/SLCAN (listen-only)` ile:
   - Engine ECU → Adjustments → **"Oil Change" / "Sostituzione Olio"** akışını dinle: `0x31→0x71` RID'sini ve `0x2E→0x6E` payload'ını yakala; `0x22 3813` → `0x62 3813 …` öncesi/sonrası değerleri kaydet.
   - `0x0214–0x0267` aralığındaki hangi RID'lerin hangi menü tarafından tetiklendiğini eşle (örn. DPF pressure test `0x021A` adayı).
   - BCM `0x27` için yeni seed/key çiftleri topla (yetkili tool kendi araç/tezgahında); bunları yalnız çevrimdışı test vektörü olarak kullan.
3. **BCM cipher:** ESORICS 2018/tez tanımından bağımsız bir Python/C test implementasyonu yaz ve **`816EE7F8 → ACEB3E3E`** vektörünü geçene kadar araçta kullanma; ikinci bir bench-trace ile doğrula. `PSA-RE F18F` iddiasını bu doğrulama olmadan `seedkey_refs`'e ekleme (mevcut `MM10JA` kaydından ayrı tut).
4. **Kilitsiz resmî kanal:** 2018+ SGW'li araçlarda yazma için donanımsal 12+8 SGW bypass (kendi aracında, lisanslı tool ile) gerekir; resmi Stellantis/wiTECH/Abrties (FN021 Proxi vb.) ve EU Reg. (EU) 2018/858 RMI portalı lisanslı erişim seçenekleri kanıtlanmış yollardır. Bu passta fiyat doğrulaması yapılmadı; fiyatlar için `docs/HARDWARE_AND_CABLES.md` / `docs/GERMANY_KLEINGEWERBE_AND_OEM_PORTAL_GUIDE.md` kullanılmalı.
5. **Test kapıları (uygulama sonrası):** `python3 -B tools/url_ledger.py sync --strict` (yeni URL'ler için yetkili WP'de), `tools/verify_16gb_deterministic.py`, `tools/test_unified_sqlite.py`; bu araştırma pası salt-okunur/staging olarak kalmıştır.

---

## 8. Track İstatistikleri (özet)

- Staged veri/kanıt dosyası: **4** (+ `manifest.json`) — upstream repo/PDF indirme yok (PDF/klonlar `/tmp` scratch)
- Net-new kayıt tahmini: **20** (15 PROXI entry + 5 BCM/seed-key kanıt kaydı; oil reset ham komutu 0, rutin etiketi 0)
- Doğrulanmış yeni hex/ID: **19** (14 yeni PROXI byte_index + 2 BSI sabit seti + 1 yayınlanmış seed/key trace + RID `0xFF00` + 1 hesaplanmış `PSA_SEED_KEY` vektörü)
- Dead-end kayıt: **17**
- Rapor: `docs/WP33_HUNT_FIAT_REMAINING_OIL_PROXI.md`
