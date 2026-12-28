# WP32 Derin Araştırma Raporu — Fiat / Alfa Romeo / Jeep: Yağ Sıfırlama, DPF Zorunlu Rejenerasyon, Enjektör IMA Kodlama & PROXI Okuma/Yazma

> **Tarih:** 2026-12-28 | **Ajan:** WP32 Deep Research Agent 1 (Fiat / Alfa / Jeep)
> **Durum:** `vehicle_verified: false` (tamamı salt-okunur lokal `data/` madenciliği + açık web doğrulaması; gerçek araç donanımında doğrulanmamıştır).
> **Güvenlik Sınırı:** Gerçek araçta `0x2E` / `0x3B` / `0x31` / `0x27` yazma işlemleri **mutlaka** `SafetyMode::RealWrite` (`--allow-write`) + canlı-VIN yedeği + KOEO/KOER önkoşul kapısı arkasında kalmalıdır. `RealReadOnly` ve MCP salt-okunur kilitleri değiştirilmez.

---

## 1. Lokal `data/` Baz Çizgisi (Phase 1 — Tekrardan Kaçınma)

`data/openlaunch_unified.sqlite` (`mode=ro`) ve `data/stellantis/` incelendiğinde:

| Tablo / Kaynak | Mevcut Durum | Not |
|---|---|---|
| `proxi_coding` (Fiat/Alfa/Jeep/FCA) | **196 satır** (WP22 `22` + WP28 `17` net-yeni entry / `23` byte index) | Egea/Tipo 356, Giulia 952, Stelvio 949, Ducato/Doblo parçalı forum kesitleri |
| `routines` (Fiat/Alfa/Jeep/FCA) | **715 eşleşme** (`psa-re-parsed`: 600, `bosch-edc16c39-cf5-kwp2000`: 7, `fca_uds_write_routines_wp28.json`: 3) | `fca_uds_write_routines_wp28.json` içinde **0** açık hex DPF/Oil/IMA routine ID vardı |
| `seedkey_refs` (FCA/Fiat) | `MM10JA` (`0x18DA10F1`, Level 1 `0x27 0x01/0x02`) açık kaynaklı | **`BCM 0x27` (`0x18DA40F1`) algoritması açık kaynaklarda YOK** |
| **Phase 1 Keşfi (`data/stellantis/psa-re-parsed/`, Apache-2.0)** | **Staged JSON'a çıkarıldı!** | `FIAT.full/CMM/*` ve `BCM` altında daha önce WP28 raporuna bağlanmamış **36 Enjektör IMA**, **80 DPF/Yağ DID/LID**, **108 Routine** ve **4 BCM R/W DID** (`0x2023` = 82 byte, 98 parametre) bulundu! |

---

## 2. `url_ledger.py check` Denetim Tablosu (WP29 Kuralı §7)

| URL | `url_ledger.py check` Sonucu | Aksiyon |
|---|---|---|
| `https://github.com/gaucho1978/BACCAble` | `SKIP (already scanned: DOWNLOADED_INGESTED, rows=76)` | Yeniden taranmadı; lokal bulgular korundu |
| `https://github.com/anegrin/GiUCAN` | `SKIP (already scanned: DOWNLOADED_INGESTED, rows=4)` | Yeniden taranmadı |
| `https://github.com/jglim/UnlockECU` | `SKIP (already scanned: DOWNLOADED_INGESTED, rows=5276)` | Yeniden taranmadı |
| `https://fcaproxitool.com/` | `SKIP (already scanned: CHECKED_NO_DATA, rows=0)` | Yeniden taranmadı |
| `https://github.com/danardi78/Alfaromeo-Stelvio-PIDs` | `NEW_URL` | `git clone` denendi -> **`Repository not found` (404/silinmiş)**; Ölü-Uç Defterine kaydedildi |
| `https://alfaowner.com/threads/proxi-alignment-bytes.1200000` | `NEW_URL` | Örnek sentetik yol; doğrudan forum taraması yerine `search_web` kullanıldı |

---

## 3. Doğrulanmış Yeni Bulgular (Lokal Apache-2.0 Madenciliği + Staged JSON)

**Çıktı dosyası:** [fiat_ima_dpf_oil_routines_wp32.json](file:///home/kemal/Desktop/openlaunch-tr/data/staged/wp32_deep_hunt/fiat/fiat_ima_dpf_oil_routines_wp32.json)
**Manifest:** [manifest.json](file:///home/kemal/Desktop/openlaunch-tr/data/staged/wp32_deep_hunt/fiat/manifest.json)
**SHA-256:** `cdab09227c443715608fc1f69e875a80afc0cc9bcddc303358b7ac9f6194a7df`
**Lisans:** `Apache-2.0` (`data/stellantis/psa-re-parsed/`) | **`vehicle_verified: false`**

### 3.1 Enjektör IMA / ISA Kodlama (36 Kayıt — TÜM Eksik Aileler Bulundu!)

WP28'de *"açık kaynaklarda doğrulanamadı"* denilen Fiat Enjektör IMA `DID`/`LID` yazma adresleri lokal `psa-re-parsed` içinde **tam uzunluklarıyla** mevcuttur:

| ECU Ailesi | Protokol & Servis | Silindir 1..4 Bireysel | Toplu (4 Silindir) | Uzunluk / Format | Erişim |
|---|---|---|---|---|---|
| **Bosch EDC16C39** | KWP2000 (`0x21` / `0x3B`) | `0xB2`, `0xB3`, `0xB4`, `0xB5` | `0xB7` | **7 byte/silindir** (toplu **28 byte**) | `read-write` |
| **Bosch EDC17CP52** | KWP2000 (`0x21` / `0x3B`) | `0xB2`, `0xB3`, `0xB4`, `0xB5` | `0xB7` | **7 byte/silindir** (toplu **28 byte**) | `read-write` |
| **Bosch EDC17CP52_UDS** | UDS (`0x22` / `0x2E`) | `0x3829`, `0x382A`, `0x382B`, `0x382C` | — | **7 byte/silindir** | `read-write` |
| **Marelli MJD 8DF2 / 8DF3** | UDS (`0x22` / `0x2E`) | `0x3829`, `0x382A`, `0x382B`, `0x382C` | — | **9 byte/silindir** | `read-write` |
| **Marelli MJD 9DF** | UDS (`0x22` / `0x2E`) | `0x3829`, `0x382A`, `0x382B`, `0x382C` | **`0x382F`** | **9 byte/silindir** (toplu **36 byte**) | `read-write` (`0x382F` `write`) |
| **Continental SID208** (Ducato 2.2 Puma) | UDS (`0x22` / `0x2E`) | `0x0514`, `0x0515`, `0x0516`, `0x0517` | — | **8 byte/silindir** | `read-write` |
| **Delphi DCM62_F** | UDS (`0x22` / `0x2E`) | `0x0201`, `0x0202`, `0x0203`, `0x0204` | `0x0200` | **20 byte/silindir** (toplu **80 byte**) | `read-write` |

> **Silindir Sıralaması Notu (IT/EN Fiat Teknik Kaynakları):** Fiat/Alfa Multijet motorlarda **Silindir 1 triger/dağıtım tarafındadır** (volan/şanzıman tarafı Silindir 4). Kodlar `0` (sıfır) / `O` (harf) karışıklığına karşı girilmeden önce `0x22`/`0x21` ile okunup SHA-256 yedek alınmalıdır.

### 3.2 DPF Zorunlu Rejenerasyon & Aktüatör Rutinleri (108 Kayıt + Çapraz Platform Etiketleme)

| ECU Modeli | Routine ID (`0x31 0x01 <RID>`) | Kontrol | Açıklama / Çapraz Platform Eşleşmesi |
|---|---|---|---|
| **DCM62_F** | **`0x01`** | `start` | **Particle filter regeneration** (`PARTICLE_FILTER_REGENERATION`) |
| **SID208** | **`0x4059`** | `start`, `stop`, `results` | **Forced regeneration of the particle filter, vehicle stationary** (durum kodları: `0x30` bitti, `0x31` desteklenmiyor, `0x32` devam ediyor; iptal sebepleri `0x0F` fren, `0x10` debriyaj, `0x11` gaz, `0x12` vites, `0x15/0x16` hız) |
| **EDC17CP52_UDS / MJD 8DF2 / 8DF3 / 9DF** | `0x0204`–`0x020F`, `0x0213` | `start` (+ `stop`/`results`) | `psa-re` içinde isimsiz olan bu RID'ler `SID208` & `EDC17CP52_UDS` ile birebir aynı blokta: `0x0204` düşük basınç pompa, `0x0205` fan 2, `0x0206` enjektör 1 testi, `0x0207` kızdırma rölesi, `0x0209` egzoz dozaj pompası, `0x020A` dozaj bujisi, `0x020B` fan 1 (`EDC17CP52_UDS`) / yakıt regülatörü (`SID208`), `0x020C` hava karıştırıcı, `0x020F` turbo basınç sensörü, `0x0213` EGR geçirgenlik testi |
| **EDC17CP52_UDS / MJD 8DF3 / 9DF** | `0x0214`, `0x0215`, `0x0219`, `0x021A`, `0x0225`, `0x0227`, `0x0235`, `0x0240`, `0x0260`, `0x0266`, `0x0267` | `start` / `results` | **İsimsiz aday servis rutinleri** (DPF regen / yağ reset / adaptasyon adayları — gerçek araç `0x31 0x03` / ticari trace karşılaştırması gerektirir) |
| **EDC16C39 / EDC17CP52 (KWP2000)** | `0x04`–`0x11`, `0x19`/`0x2B`, `0xEF` | `start` / `stop` / `results` | KWP2000 `0x31` rutinleri; `0x19` (`EDC16C39`) ve `0x2B` (`EDC17CP52`) = ayarlanabilir hız sınırlayıcı; diğerleri `psa-re` içinde isimsiz |

### 3.3 DPF & Yağ Degradasyonu Okuma DID / LID Tablosu (80 Kayıt)

* **UDS (`EDC17CP52_UDS`, `HDI_8DF2`, `HDI_8DF3`, `HDI_9DF`):**
  * `0x18E4` (2B): DPF is yükü (`soot load`) | `0x18E7` (1B): rejenerasyon durumu | `0x18EF` (1B): motor yağı durumu
  * `0x3806` (2–3B): DPF değişiminden beri km | `0x3807` (3B): son rejenerasyondan beri km | `0x3809`: ort. rejenerasyon aralığı
  * `0x380C` (1B): otomatik yağ sıfırlama sayısı | `0x380E` (3B): son otomatik yağ sıfırlamadaki km
  * `0x3810` (2–3B): bir sonraki yağ değişimine kalan km | `0x3811` (3B): yağ uyarısı yandığından beri km | `0x3813` (2B): **motor yağı bozulma / kalan yüzde**
* **KWP2000 (`EDC16C39`, `EDC17CP52`):**
  * `0xCF` (2B): DPF uyarı lambası | `0xD4` (3B): son rejenerasyondan beri km | `0xDF` (2B): **yağ menzili** (`EDC16C39` factor `0.8192` km; `EDC17CP52` factor `10` km)
  * `0xE5` (4B): son rejenerasyon km | `0xEE` (2B): yağdaki tahmini is ağırlığı (`EDC16C39` factor `0.00256` Mg)

### 3.4 BCM Variant / PROXI Yapılandırma (`BCM 0x2023`, `0x2947`, `0x2949`, `0x3FFF`)

* `FIAT.full/BSI/BCM` **`0x2023`** (`read-write`, **82 byte, 98 parametre**): ABS/ESP, Airbag, akü tipi, alternatör sınıfı, gövde tipi, merkezi kilit, ek ısıtıcı, PTC, park modu vb. tam bit/byte haritası `data/stellantis/psa-re-parsed/diag/dids.json` içinde mevcuttur (Ducato/Jumper/Boxer platformu).

---

## 4. Ölü-Uç Defteri (Dead-End Ledger — 2026-12-28)

| Hedef / OEM | URL / Kaynak | Kanal | Durum / Sebep | Tarih |
|---|---|---|---|---|
| Alfa Stelvio PIDs | `https://github.com/danardi78/Alfaromeo-Stelvio-PIDs` | GitHub | `Repository not found` (404 / silinmiş veya yeniden adlandırılmış) | 2026-12-28 |
| FCA `BCM 0x27` (`18DA40F1`) seed-key algoritması | GitHub / GitLab / Gist / forumlar | Çok dilli web + API | Açık kaynaklı algoritma **yayınlanmamış** (yalnız `MM10JA` ECM Level 1 açık kaynaklı) | 2026-12-28 |
| Fiat `MJD 6F3/8F3/9DF` & `EDC17C69` **Oil Degradation Reset** & **Forced DPF Regen** kesin `0x31 0x01 <RID>` etiketi | IT/PL/RU/TR/EN forumlar + GitHub | Web | Açık internette isimlendirilmiş kesin hex komut **yok**; aday ID'ler lokal `psa-re-parsed` içinde `ROUTINE_0214..0267` olarak isimsiz duruyor | 2026-12-28 |
| Fiat/Alfa/Jeep PROXI (Egea 356, Doblo 263, Ducato 290, 500X, Giulia/Stelvio) **ek** byte tabloları | `fiatforum.com`, `fiatklubpolska.pl`, `drive2.ru`, `alfaowner.com` | Forumlar | WP22+WP28 (`33`+`23` byte) ötesinde bütünlüklü yeni açık tablo bulunamadı; forumlarda yalnızca tekil retrofit örnekleri (ör. byte `235=80`, `157=01`, `160=01`) tekrarlanıyor | 2026-12-28 |
| GitHub unauthenticated Search API | `api.github.com/search/repositories` | API | Rate limit `HTTP 403` (`X-RateLimit-Remaining: 0`) | 2026-12-28 |

---

## 5. Çözüm-Öncelikli Sonraki Adım (WP30 Kuralı §8)

1. **Lokal staged JSON'u SQLite'a entegre et** (ayrı uygulama ajanı ile): `fiat_ima_dpf_oil_routines_wp32.json` içindeki **36 IMA DID/LID** ve **108 rutin** (`SID208 0x4059`, `DCM62_F 0x01`, `BCM 0x2023`) OpenLaunch'a referans olarak bağlanabilir.
2. **İsimsiz `HDI_8DF3/9DF/EDC17CP52_UDS` rutinlerini (`0x0214..0x0267`) ve `BCM 0x27` akışını çözmek için yasal/pratik yol:** `WP31_DEBUG_TELEMETRY_AND_DELPHI_SNIFF_PLAN.md` kapsamında kendi aracında/tezgahında **yasal pasif CAN dinlemesi** (`candump` / Delphi / MultiECUScan kendi lisanslı oturumundan TX/RX frame kaydı) ile `0x31 0x01 <RID>` yağ sıfırlama & DPF rejenerasyon paketleri 100% kesinleştirilir.
3. **2018+ SGW araçlar:** Resmi AutoAuth / SGW bypass kablosu (donanım katmanı) gerekir; yazılım tek başına SGW'yi aşamaz.
