# WP28 — VAG SFD / SFD2 Çok Dilli Derin Araştırma ve Meşru Kapatma Planı (2026-12-28)

> **Amaç:** Kullanıcının “OBDeleven SFD2’yi çözmeye çok yakın” iddiasını doğrulamak; SFD2’nin 2026-12-28 itibarıyla gerçek durumunu, teknik modelini, kamuya açık veri formatlarını ve OpenLaunch TR’nin bu sınırı **yasal/güvenli biçimde** nasıl kapatabileceğini tek raporda toplamak.
>
> **Kapsam:** 5 paralel araştırma ajanı — EN/Global, DE/DACH, PL/Polonya, RU/CIS, ZH/KR/JA + kod/veri formatları. Kaynaklar 2026-12-28 tarihinde erişilen herkese açık sayfalar, resmi dokümanlar, forum/video başlık-açıklamaları, kod depoları ve akademik/regülasyon metinleridir.
>
> **Politika sınırı:** Login/paywall/Cloudflare/CAPTCHA/DRM bypass edilmedi. Sızdırılmış anahtar, pirated ODIS/VCDS/TIS dump’ı, cracked uygulama, token üretme/satma veya kara borsa “SFD calculator” servisleri kullanılmadı ve önerilmiyor. Bu doküman **kırma/bypass talimatı değildir**; kullanıcının kendi yetkili hesabından aldığı token’ı kullanma akışını tanımlar.
>
> **Dürüstlük:** İnternette bulunan token örnekleri tek kullanımlık/eski anonim örneklerdir; tam token hex’leri bu belgeye kopyalanmadı. Tüm protokol/ECU/veri kayıtları `vehicle_verified: false` kalır; gerçek araç/bench doğrulaması yapılmadı.

---

## 0. Yönetici Özeti (Tek Bakışta)

1. **OBDeleven SFD2’yi 2026-12-28 itibarıyla ÇÖZMEDİ / YAYINLAMADI.**
   - Resmi destek sayfaları (son güncelleme **2026-09-11**): SFD2 unlock **“final testing stage … Not live in the app yet”**.
   - Canlı ürün sayfası (28 Aralık 2026): **“2024+ Volkswagen Group vehicles with the latest security system (SFD2) are currently not supported.”**
   - App Store sürüm notları: ana uygulama **v2.18.0 (2026-12-16)** ve VAG (old) **v1.9.76 (2026-12-01)** — SFD2 girdisi yok.
   - Eylül 2026’da “Handshake done / VAG green light / final testing” duyurusu yapıldı; Ağustos’ta “~1 ay / VAG son evrak imzası” denmiş, takvim birkaç kez kaydı. “Çok yakın” ifadesi **şirketin Eylül 2026 iletişimidir**, yayınlanmış ürün değildir. (`CLAIMED / CONTESTED`)
2. **Çıksa bile model lokal bypass değil, VW sunucuları üzerinden yetkilendirilmiş bulut token akışı olacak.**
   - OBDeleven’in kendi açıklaması: erişim “Volkswagen Group systems, verifying both the user and the diagnostic tool” üzerinden; VAG “hangi coding/retrofit seçeneklerinin third-party araçlarda açılabileceğini” belirliyor; bazı seçenekler **sınırlı veya yok**. SFD1’de PRO/ULTIMATE + e-posta + **2FA** + kimlik/atölye bilgisi + VW anlaşması zorunlu.
   - FirstGen (OBDeleven 1) 2024+ SFD2 ile uyumsuz; yeni özellikler **OBDeleven 3** ile tasarlanıyor (`CLAIMED`). Fiyat/cihaz/bölge/SFD2 kapsamı resmi değil.
3. **Diğer araçlar (2026-12-28):**
   - **Carista:** SFD2 customization canlı olduğunu iddia ediyor (2024+ VW/Audi/Škoda/SEAT; EVO + PRO + internet + 2FA, resmi VW partner backend). Ancak kapsam ECU/bölgeye göre değişiyor, kullanıcı hataları var → **CLAIMED / CONTESTED**, evrensel çözüm değil.
   - **Ross-Tech VCDS:** 26.9 (17 Eylül 2026) **SFD1 Online unlock** getirdi; **SFD2 yazma/kodlama desteklenmiyor** (“Functions locked with SFD2 are not yet available”); SFD2’de yalnız üretici onaylı servis fonksiyonları çalışabiliyor.
   - **VCTool / VCP:** SFD2 için **görev hazırlama + kullanıcının dışarıdan aldığı token’ı yükleme**; token imzalamıyor/üretmiyor. VCTool token servisi şu an “OUT OF SERVICE”; VCP SFD2 Notepad PVD kayıt listesi + challenge + kayıt değerlerini dışa aktarıyor.
   - **ODIS / erWin:** SFD1+SFD2 için **tek tam yetkili referans yol** (GRP hesabı + 2FA + kimlik doğrulama; erWin süreli lisans). Türkiye’de Kasım 2026 yeni erWin geçişiyle profesyonel işletme + ODIS lisansı yolu var.
4. **SFD2 kriptografik olarak offline çözülemez:** VW özel imzalama anahtarı olmadan ne SFD1 release token’ı ne de SFD2 kayıt imzası üretilebilir; token/CVC imzası taklit edilemez, gateway filtresi geçerli token olmadan kalıcı kapatılamaz. Kamuya açık **0** çalışan SFD2 bypass/kod reposu, **0** ham UDS wire trace, **0** SFD2’li public ODX/PDX bulundu.
5. **SFD2 teknik modeli artık daha net (ama resmi spec değil):**
   - **SFD1:** ECU/modül seviyesinde, tek kullanımlık, ~90 dk (bazı akışlarda 200 km) zamanlı token; roll/role (`EPTI/BASIC/EXTENDED/SUPERUSER/PRODUCTION/OTA`) ve duration (`SHORT/LONG/UNLIMITED`) kavramları ODIS otomasyon dokümanlarında geçiyor.
   - **SFD2:** SFD1 üzerine **kayıt/DID seviyesinde E2E imza** katmanı. Coding DID `0600`, ZDC dataset/record `72xx` ve bazı adaptation kayıtları ayrı ayrı korunuyor; **her korumalı kayıt için ayrı VW imzalı token** gerekir. ECU’dan PVD korumalı RecordID listesi + challenge okunur; VIN + ECU + challenge + kayıt değeri(token içeriği) bağlanır.
   - Token formatı: ISO 7816/BSI TR-03110 **CVC benzeri ASN.1 DER**; gözlenen TLV’ler `7F21` (wrapper), `7F4E` (body), `42` + ASCII `DEUVWGPSF` + counter (CA ref), `7F4C` CHAT içinde VW OID `1.3.6.1.4.1.3210.1681...` (`3210` = Volkswagen AG IANA PEN), `5F37` **384-byte imza** (muhtemelen RSA-3072; resmi algoritma açıklanmadı). Bu gözlem **sample-derived / CLAIMED**, `vehicle_verified:false`.
   - **UDS wire binding belirsiz:** SFD/SFD2’nin `0x29` mu `0x27` mi `0x31` mi kullandığı resmi VW dokümanında yok; `conditionsnotcorrect.com` (2026-12-07) “SFD uses 0x29 / NRC 0x34” iddiasını **NOT ESTABLISHED** olarak sınıflandırıyor. SEO/AI bloglardaki `31 01 C0 04`, `C0 05`, `C0 08`, `2E 03 1D`, `0x0174` gibi hex’ler güvenilmez; **ODX’ten çözülmeli, varsayılan kod yoluna girilmemeli.**
6. **Tespit ve salt-okunur teşhis açık:** `22 F1 9E` (ASAM/ODX ID) içinde `UNECE` (örn. `EV_GatewICAS1MEBUNECE`, `EV_Gatew31xUNECE`), VCDS VCID suffix `SFD` / `SFD+SFD2` / `-R`, PR kodları `NI0/NI1/NI7/NI8/NI9`, `IDE13754` diagnostic filter (hood open), `IDE16611` geçici kapatma, `MAS18157–MAS18164` SFD durum/kalan dakika. DTC/live data/identification okumaları SFD/SFD2’de açık kalır; 2024+ Gateway diagnostic filter `-R` modunda okumayı kısıtlayabilir (kaput açmak çoğunda filtreyi pasifleştirir).
7. **OpenLaunch TR’nin meşru kapatma yolu (önerilen):**
   - **P0 — Salt-okunur SFD2 dedektörü ve ODX çözümleyici:** `22 F1 9E` `UNECE` sezgiseli, `29 08` salt-okunur capability probe (yalnız `0x29` var mı? sonucu VAG SFD=0x29 kanıtı sayma), kullanıcı ODX’inden `IDE13754`/`MAS18157` aile DID/RID çözümü, `-R`/hood-open uyarısı, Türkçe rehber. **Yeni Rust crate yok**, hardcoded raw hex yok.
   - **P1 — Kullanıcı-token köprüsü (yalnız `--allow-write`):** VCTool/VCP benzeri görev JSON’u dışa aktar (VIN, ECU, challenge/hex, korumalı RecordID + eski/yeni değer + payload SHA-256, SFD1 role/duration, ODX kaynak hash’i, `vehicle_verified:false`); kullanıcının kendi yetkili hesabından/atölyesinden aldığı **opaque SFD1/SFD2 token**’ını içe al; yapısal/plausibility kontrolü yap (kriptografik doğrulama iddia etme; token ECU’da doğrulanır); token’ları log/session/raporlarda redakte et; sıra: Gateway 19 SFD1 unlock + filtre off → görev/challenge oku → token al → yaz → E2E kapat → read-back/DTC kontrolü. **Görev sonrası SFD1 yeniden unlock edilirse token geçersiz olur** (VCTool/Drive2 uyarısı). Büyük token için DoIP/CAN-FD/ISO-TP buffer ≥ birkaç KB, NRC `0x78` ResponsePending uzun bekleme.
   - **P2 — Meşru resmi yollar:** kullanıcıyı kendi erWin/ODIS/GRP hesabına yönlendirme; kurumsal seviyede GIS SFD agreement + lisanslı diagnostik ürün (EEA/CH/UK şirket şartı) veya EU 2026/699 Madde 6.4a (23 Aralık 2026’dan itibaren bağımsız tanı aracı üreticileri için arayüz/bilgi; sigorta/TISAX/ISO 27001 şartları) araştırması. Kişisel proje için hızlı/ücretsiz değildir.
   - **Kesinlikle yapılmaz:** offline token üretme/satma, seed-key/crypto bypass, sızdırılmış ODIS/VCDS/ODX/ROD kopyaları, cracked OBDeleven, token paylaşımı, grey-market SFD calculator entegrasyonu, `0x10 0x02` flash/programlama, `--mode real` gevşetme.

---

## 1. Kanal Kanal Doğrulanmış Bulgular

### 1.1 OBDeleven resmi durum ve zaman çizelgesi

| Tarih | Bulgu / Resmi cümle | Kaynak | Durum |
|---|---|---|---|
| 2023-12-02 | Forum: “SFD2 - No coding is currently supported”; OBDeleven: “talking directly with VAG on the SFD2 integration…” | forum.obdeleven.com/thread/20674 | CLAIMED |
| 2024-05/06 | Kısmi scan/erişim; kullanıcılar “unlocking successful, however no coding nor adaptations” bildiriyor | forum.obdeleven.com/thread/20229 | ESTABLISHED (kullanıcı raporu) |
| 2026-02-06 | “OBDeleven is actively working to implement an SFD2 unlock solution… will depend on Volkswagen Group authorization and technical feasibility. Access would likely be granted through Volkswagen Group systems, verifying both the user and the diagnostic tool…” | obdeleven.com/what-is-sfd2-unlock | ESTABLISHED |
| 2026-08-04/06 | Destek “yaklaşık 1 ay / VAG son evrak imzası” diyor (kullanıcı aktarımı) | Reddit/forum | CLAIMED (takvim kaydı) |
| 2026-09-11 | “SFD2 UNLOCK: FINAL TESTING STAGE … **Not live in the app yet**”; 2024+ araçlarda yalnız Gateway ile tam iletişim | support.obdeleven.com makale 9187989 & 5605416 | ESTABLISHED (OBDeleven’ın kendi durumu) |
| 2026-09-13 | “Handshake done… VAG Group defines which coding and retrofit options can be enabled through third-party tools. As a result, some options may be limited or unavailable at launch.” | resmi Facebook/X (dizin) | CLAIMED |
| 2026-11-27 | SFD1 limitleri: 20/dk, 100/saat, 1.000/gün; **8 VIN/gün, 20 VIN/hafta, 40 VIN/ay**; Çin’de çalışmaz | support.obdeleven.com 5685817 | ESTABLISHED |
| 2026-12-16 | App Store v2.18.0 sürüm notlarında SFD2 yok | apps.apple.com | NEGATIVE |
| 2026-12-28 | Ürün sayfası: “2024+ … (SFD2) are currently not supported.” | obdeleven.com/products/pro-pack-100-credits | ESTABLISHED |
| 2026-12-23/24 | Bağımsız inceleme (165 destek makalesi): SFD2 unlock not live, tarih yok | pulscar.io/blog/obdeleven-review | ESTABLISHED (ikincil) |

**Sonuç:** OBDeleven SFD2 için **teknik olarak lokal bir çözüm bulmadı**; VW tarafından yetkilendirilmiş bulut entegrasyonunun son test/onay aşamasında olduğunu söylüyor. “Çok yakın” doğru olsa bile bu bizim için **VW backend bağımlılığı + sınırlı izinli işlemler + kimlik/2FA/plan** anlamına gelir; bağımsız/offline evrensel kodlama çözümü değildir.

### 1.2 Diğer araçlar / resmi yol karşılaştırması (2026-12-28)

| Araç / Yol | SFD1 | SFD2 | Model / Kısıt |
|---|---|---|---|
| **ODIS Service + erWin/GRP** | ✅ Online/offline (tek kullanımlık fallback) | ✅ Tam yetkili | GRP kişisel hesap + 2FA + kimlik; erWin süreli lisans; rol (`EPTI/BASIC/EXTENDED/SUPERUSER/PRODUCTION/OTA`) ve süre (`SHORT/LONG/UNLIMITED`, yaygın 90 dk); VW hangi değişikliği imzalayacağını belirler |
| **VCDS 26.9 (Ross-Tech)** | ✅ Online SFD (2026-09-17; ücretli servis ~€59/€119 yıl; kimlik + HEX-V2/HEX-NET; 30 dk oturum / 89 dk ECU; max 250 unlock/gün) | ❌ “Functions locked with SFD2 are not yet available” / yalnız üretici onaylı servis işleri | SFD2 kodlama/retrofit yok; offline token import ODIS token’ı ile mümkün; Çin/Rusya/Belarus kapsam dışı |
| **OBDeleven** | ✅ PRO/ULTIMATE + VW sunucu token + 2FA + kimlik; ek ücret yok (SFD1) | ❌ Henüz canlı değil; çıkarsa VW backend + sınırlı VAG onaylı seçenekler; muhtemelen OBDeleven 3 | FirstGen 2024+ SFD2 uyumsuz; fiyat/kapsam resmi değil |
| **Carista** | ✅ | ⚠️ CLAIMED/CONTESTED — resmi VW partner backend, EVO+PRO+internet+2FA, 2024+ VW/Audi/Škoda/SEAT; menü bazlı sınırlı customization, kullanıcı hataları var | Manual long coding değil; bölge/ECU kapsamı değişken |
| **VCTool** | ✅ (otomatik değil kullanıcı hesabı akışı) | ⚠️ Görev hazırlama + kullanıcının dışarıdan aldığı token’ı yükleme (2024’ten beri manuel); token üretmez; token servisi şu an OUT OF SERVICE | JSON task formatı (`vin`, `ecu`, `challenge`, `data[].rfids`, `token`) |
| **VCP (VAG-Can-Pro)** | ✅ | ⚠️ SFD2 E2E Notepad: PVD korumalı RecordID listesi + challenge + RecordID/değer TXT export; token dışarıdan gelir; SFD2 E2E begin/write/end | PVD listesi ECU’den okunur; bir kayıt PVD’de yoksa token gerekmez; ZDC `72xx` kayıt başına token |
| **Autel / Carly / Thinkcar** | Kısmi | ❌/belirsiz; tam SFD2 yok | — |

### 1.3 Teknik model ve token/data formatları

- **SFD1:** ECU seviyesinde zamanlı, tek kullanımlık, VIN/ECU’ya bağlı imzalı token (~90 dk; bazı araçlarda 200 km opsiyonu). Gateway `19` için SFD1 unlock + diagnostic filter kapatma, 2024+ araçlarda downstream ECU’lara erişim için ön koşul olabilir.
- **SFD2:** SFD1’in üzerine **kayıt seviyesinde E2E bütünlük/imza**:
  - Coding DID **`0600`** (read `22 06 00`; write `2E 06 00` + imzalı token akışı; SFD2’de tüm coding string’i imzalanır).
  - Dataset/ZDC record ID’leri (örn. `72xx`); her ZDC kaydı ayrı token ister.
  - Bazı adaptation/parameter set’leri ayrı ayrı korunabilir.
  - **PVD (Protected Vehicle Diagnosis) configuration:** ECU’dan okunabilen, SFD2 ile korunan RecordID listesi (VCP dokümanı); listede olmayan kayıt token’sız yazılabilir (`CLAIMED`, tam UDS isteği public değil).
  - Challenge/task → VIN + ECU + RecordID + yeni değer/hash bağlanır; token tek kullanımlıktır; yeni bir SFD aksiyonu (SFD1 re-unlock dahil) token’ı geçersiz kılar.
- **Public token gözlemi (`CLAIMED`, `vehicle_verified:false`):** ISO 7816/BSI TR-03110 CVC benzeri ASN.1 DER: `7F21` wrapper, `7F4E` body, `42` + ASCII `DEUVWGPSF` + counter (CA ref), `7F4C` CHAT içinde VW OID `1.3.6.1.4.1.3210.1681...`, `5F37` 384-byte imza (muhtemelen RSA-3072; resmi değil). Public Drive2 örnekleri eksik/bozuk ve eski tek kullanımlık token’lardır — **anahtar değildir, kullanılamaz, bu belgeye kopyalanmadı**.
- **Challenge blob:** `65 36 73 34` sabit başlık + VW OID TLV + ASCII iş/ECU tanımlayıcı (örn. `SJYD7-...`, `GRO-...`); resmi şema yok.
- **UDS servis bağlaması:** SFD/SFD2 için `0x29` / `0x27` / `0x31` hangisi kesin değil; **public kanıt yok**. ISO 14229-1:2020/2026 `0x29` APCE/ACR standardı biliniyor (`0x00–0x08`, pozitif `0x69`, `0x34` authenticationRequired, `0x50–0x58` sertifika/ownership hataları) ancak VAG’ın bunu kullandığı kanıtlanmadı. `29 08` salt-okunur capability probe güvenli bir test; pozitif yanıt VAG SFD=0x29 demek değil.
- **Tespit/ODX kimlikleri:**
  - `22 F1 9E` ASAM/ODX ID → `UNECE` içeriyorsa SFD2 güçlü sezgisel (Gateway: `EV_GatewICAS1MEBUNECE`, `EV_Gatew31xUNECE`).
  - VCID suffix `SFD`, `SFD+SFD2`, `-R` (restricted read-only).
  - PR kodları: `NI0` (SFD1), `NI1/NI7/NI8/NI9` (SFD2 / UNECE CS/SU kombinasyonları; örnek: `NI7` R155 CS var R156 SU yok, `NI9` UNECE olmayan pazarlar için).
  - Ross-Tech/VCDS.de: `MAS18157–MAS18164` (SFD Activation Status role/type/status/duration dk), `IDE13754-IDE04447` filter status, `IDE13754-MAS16867` deactivation reason (hood open), `IDE13754-MAS16875` filter status, `IDE13754-MAS16866` 20 km countdown, `IDE16611` temporary deactivation (write).
  - Raw hex DID’ler ODX/ROD’a göre ECU’ya özel; hardcoded `0x0174`, `0xC004–0xC009`, `0x031D` güvenilmez.
- **Veri formatları:**
  - **ODX/PDX** (ASAM MCD-2 D 2.2.0, ISO 22901-1): VAG lisanslı ODX/PDX/ROD içinde SFD2 PVD/kayıt bilgisi olabilir; kamuya açık SFD2’li ODX bulunamadı. Repodaki `data/vag/odx/VI_VW36X_001001.odx` (2011 VEHICLE-INFO-SPEC) SFD/0x29 içermiyor.
  - **Açık kaynak parser/referanslar:** `odxtools` (MIT, ODX/PDX 2.0/2.2), `odx-mcp` (MIT 2026, ODX resolver + UDS decode), `repro-toolkit` (MIT PDX→JSON), `python-udsoncan` 1.26.1 (MIT, tam `0x29`), `UDS-29-auth-toolkit` (MIT C11 APCE client/server), `uds-0x29-auth-lab`, `uds29-benchmark`, `DoIP-UDS-Lab`, `pycvc` (GPL-3.0 BSI CVC), `certain` (MIT Java CVC). **Hiçbiri VAG SFD profili/anahtarı içermez**; sadece standart implementasyon/doğrulama referansıdır.
  - **CBF/SMR-D:** Mercedes-Benz formatları; VAG için geçerli değil; SMR-D parser’ları Softing DMCA nedeniyle kaldırılmış — kullanılmamalı.
  - **ISO 14229-1:2026** (4. baskı, 2026-06-05) 2020+Amd1 yerine geçti; ana değişiklik `0x86` düzeltmeleri; `0x27` ve `0x29` korunuyor.
- **Hukuki/regülasyon:**
  - VW SFD Kullanım Şartları **v1.3 (2025-09-01)**: kişisel hesap şart; erişim hakları devredilemez; token’lar kişiye özel, **üçüncü şahıslara açıklama/paylaşım genel olarak yasak** (istisna VW onayı); yalnız kullanıcının kuruluşuna emanet edilmiş araçlar için teşhis amaçlı kullanım; bypass/güvenlik önlemi aşma yasak; VW backend logları (VIN, marka, diag adres, ECU ID, kullanıcı ID, IP, zaman) **30 yıl** saklanır; VW’ye gerçek ad/iletişim gitmez (pseudonym ID’ler, gerçek veriler araç üreticisinde kalır).
  - **EU Delegated Regulation 2026/699** (23 Haz 2026 yürürlükte): okuma (DTC/VIN/basit OBD) için araç/araç üreticisi auth istenemez; değişiklikler için çoğunlukla tek seferlik online, kalıcı konfigürasyon değişikliklerinde sürekli online olabilir; credential ≥30 gün (değişikliklerde ≤24 saat); OBD erişim ücreti yok; bağımsız operatör için mesleki faaliyet + EUR 1M/0.5M sorumluluk sigortası şartları; **23 Aralık 2026’dan itibaren Madde 6.4a** bağımsız tanı aracı üreticilerine variant coding/part pairing/reprogramming için arayüz/bilgi sağlama yükümlülüğü (aşamalı 2028). Kişisel hobi projesi “bağımsız operatör” hakkı iddia edemez.
  - **SERMI** SFD/SFD2 kodlamadan ayrı; immobilizer/anahtar/kilit/component protection gibi security-related RMI içindir (AB’de 2024’ten, UK 2026-04-01, PL 2025-04-01); SFD2 için genelde gerekmez.
  - **VW GIS SFD agreement:** ücretsiz ama tek başına değil; lisanslı diagnostik ürünle (örn. Diagnostics Data: ECU bazlı DTC ODX ZIP) ve EEA/CH/UK merkezli şirket + IT standartları şartıyla; SFD2 kapsamı 2026’dan itibaren anlaşmaya ekleniyor (FAQ’da örnek model listesi dar: MY2025 ID.7/ID.Buzz/Tayron/Tiguan/T-Cross — scope çelişkisi var).
  - **Türkiye:** Kasım 2026 yeni VW erWin geçişiyle profesyonel işletme + ODIS lisansı yolu; kullanıcının kendi yetkili hesabı üzerinden ODIS/GRP ile SFD1/SFD2 online yapması en sağlam yasal yol.

---

## 2. OpenLaunch TR İçin Meşru Kapatma Planı (WP28 / Sonrası)

> Tüm maddeler `vehicle_verified:false`; yeni Rust crate yok; `--mode real` salt-okunur varsayılan; yazma yalnız `--allow-write` + backup/preflight.

### P0 — Salt-okunur SFD2 Dedektörü + ODX Çözümleyici (hemen yapılabilir)

1. **`22 F1 9E` ODX/ASAM ID okuma** (mevcut `read_did` altyapısıyla): ASCII decode; `UNECE` varsa `sfd_generation_hint: "sfd2_suspected"`, yoksa `"unknown"`; yanına `F1 90` VIN, `F1 87` parça no, `F1 89` yazılım, `F1 8C` seri, `F1 A2` ASAM versiyonu. NRC `0x31/0x11` sessizce `unsupported` kaydı.
2. **`29 08` AuthenticationConfiguration capability probe** (salt-okunur; yalnız bir kez, brute-force yok): `69 08 02` = APCE, `03/04` = ACR asym/sym; `0x11/0x12/0x13/0x31` NRC’leri anlamlı raporlanır. Sonucu **“bu ECU ISO 0x29 konuşuyor”** olarak raporla; **asla “VAG SFD=0x29” kanıtı** olarak yorumlama.
3. **ODX/PDX tabanlı DID/RID çözümleyici:** kullanıcının lisanslı ODX/PDX’ini local olarak (mevcut `odx.rs` genişletmesi veya dış CLI; yeni Rust crate eklemeden) tara:
   - `MAS18157–MAS18164` (SFD status/kalan süre), `IDE13754` ailesi (`MAS16866/16867/16875/IDE04447`), `IDE16611`, `SFD`, `UNECE`, `PVD`, `Authentication`, `0600` gibi isimleri long/short name/table row üzerinden çöz.
   - Çıktı: `{ecu, did_hex, rid_hex, service_sid, long_name, asamo_id, data_type, unit, enum_map, source_odx_hash, vehicle_verified:false}`. Raw hex bulunamazsa `Unknown` + kullanıcı yönlendirmesi; **hardcoded `0x0174`/`C004`/`C008` yok**.
   - Model durumu `SfdState` olarak `0x27` SecurityAccess’ten ayrı tut: `Unknown`, `NotProtected`, `Sfd1Only`, `Sfd1+Sfd2`, `RestrictedReadOnly(-R)`, `Sfd1Unlocked {role, remaining_min}`, `Sfd2TaskPrepared`, `WaitingForToken`, `TokenImported`, `WriteVerified`.
4. **Türkçe kullanıcı rehberi:** “Araç SFD2 korumalı; salt-okunur DTC/live data/identification açık. Kaput açık mı? Gateway diagnostic filter aktif olabilir. Kodlama/adaptasyon için yalnız yetkili hesabınızdan aldığınız SFD token’ı gerekir; biz token üretmeyiz/paylaşmayız. Tam resmi yol: erWin + ODIS/GRP veya yetkili atölye.” `-R` modunda okumanın kısıtlanabileceğini göster.
5. **Test:** MockTransport ile `UNECE` pozitif/negatif, `29 08` tüm return/NRC’ler, ODX fixture ile `MAS/IDE` çözümü, hardcode yasağı, `vehicle_verified:false`.

### P1 — Kullanıcı-Supplied Token Köprüsü (yalnız `--allow-write` + gerçek bench doğrulaması sonrası)

1. **SFD1 gateway unlock + diagnostic filter off:** kullanıcının kendi yetkili kaynağından aldığı SFD1 token’ı (veya kendi ODIS/GRP/VCDS hesabıyla yaptığı unlock) ile Gateway 19 açılır; `IDE16611`/filtre kapatma yalnız `--allow-write` + backup + KOEO/voltaj ön koşuluyla; kullanıcıya “kaput açık” seçeneği hatırlatılır.
2. **SFD2 görev/challenge export (VCTool uyumlu JSON + TXT):**
   - PVD korumalı RecordID listesi + SFD2 challenge ECU’dan okunur (exact servis/RID ODX veya kullanıcı onaylı trace’ten; bilinmiyorsa `unknown`).
   - Hedef kayıtlar: coding `0600` tam string, adaptation/DID, ZDC `72xx`; her kayıt için eski değer (salt-okunur `22`) + yeni değer + SHA-256.
   - Export şeması: `{schema, vin, ecu_address, sfd_generation, role?, duration?, challenge_hex, protected_records:[{record_id, old_hex, new_hex, sha256}], odx_source_hash, timestamp, tool_version, vehicle_verified:false}` + VCTool benzeri `{"vin","tasks":[{"ecu","challenge","data":[{"token":"","rfids":{...}}]}]}`.
   - Uyarı: görev üretildikten sonra **SFD1 dahil hiçbir SFD aksiyonu çalıştırılmamalı**; aksi halde token geçersiz olur.
3. **Token import (opaque):**
   - Hex/base64/DER/JSON dosyası; SFD1 tek token + SFD2 kayıt başına token (ve parametre seti başına) destekle.
   - Yapısal plausibility: `7F21`/`7F4E`, `DEUVWGPSF`, VW OID `1.3.6.1.4.1.3210.1681...`, `5F37` 384B imza boyutu, kayıt sayısı eşleşmesi; **kriptografik doğrulama yok** (`token_signature_verified:false`; VW public trust anchor/profil public değil). Token içeriği log/session/rapora yazılmaz; hash/metadata saklanır, best-effort zeroize; ağa gönderilmez.
4. **Gönderim:** ODX’ten çözülen servis/RID (`0x31` routine veya `0x29` APCE/ACR veya `2E` token’lı akış — hangisi ODX/trace ile doğrulanırsa) üzerinden; NRC `0x78` için uzun timeout/polling; büyük token için DoIP veya CAN-FD/ISO-TP yeterli buffer (`0x13` truncation uyarısı); bir token tek kullanım.
5. **Write + doğrulama:** işlem öncesi zorunlu SHA-256 JSON yedek (VIN, tüm coding `22 06 00`, hedef adaptation, DTC snapshot); token kabulünden sonra `2E`/ODX yazımı; E2E oturumu kapat; `22` read-back + `19 02 09` DTC kontrolü; başarısızsa kör retry yok (challenge değişmiş olabilir); SFD1’i tekrar kilitleme opsiyonu.
6. **Güvenlik kapıları:** `--allow-write` (`SafetyMode::RealWrite`) zorunlu; `0x10 0x02` flash/programlama hep bloklu; simülatör key fallback yok; token paylaşımı/toplama yok.

### P2 — Kurumsal/Resmi Yol (kullanıcı/atölye yönlendirmesi)

- Kullanıcıyı **erWin + ODIS/GRP** hesabına yönlendir (Türkiye 2026 erWin profesyonel işletme + ODIS lisansı); online SFD1/SFD2 token’ları ODIS içinde alınır.
- Uzun vadede **EU 2026/699 6.4a** bağımsız tanı aracı üreticisi arayüzleri ve **VW GIS SFD agreement** (EEA/CH/UK şirket + lisanslı diagnostik ürün + IT standartları) takip edilir; kişisel proje için uygulanamaz.
- **Asla:** üçüncü taraf SFD calculator / Telegram dealer-access / token satış servisi entegre etme; bu hem VW ToU hem de lisans/güvenilirlik açısından uygunsuz.

---

## 3. Ölü Uçlar / Negatif Sonuçlar (2026-12-28)

| Hedef / Kanal | Sonuç | Neden / Aksiyon |
|---|---|---|
| Resmi VW SFD2 UDS wire spec (`0x29`/`0x27`/`0x31`, RID/DID listesi) | **Bulunamadı** | Yayınlanmamış/proprietary; `conditionsnotcorrect.com` “NOT ESTABLISHED”; SEO/AI blogları çelişkili, güvenilmez |
| Public SFD2 token sample (çalışan/tam) | Yok (yalnız eski/eksik/anonim) | Örnekler tek kullanımlık, anahtar değil; kopyalanmadı |
| Public SFD2 ODX/PDX/ROD | Yok | VAG ODX lisanslı/ücretli; GISODIS Data yalnız DTC odaklı ODX ZIP |
| Open-source SFD/SFD2 implementation | 0 | GitHub/GitLab/Gitee/grep.app/Codeberg taramaları; yalnız doküman/README ve `VagTools/sfd1-calculator-service` (SFD1 calculator, dışarıda) |
| OBDeleven SFD2 canlı sürüm | Yok (28 Ara 2026) | Support “final testing / not live”; ürün sayfası “currently not supported”; app changelog yok |
| VW SFD2 patenti | Bulunamadı | DE102023127486A1 yalnız SFD backend’e tangential değiniyor; SFD2 token formatı yok |
| Cloudflare/403/paywall/login | Dürüstçe kaydedildi, bypass edilmedi | UNECE PDF 403 Cloudflare, VW Vortex 402, tuning.wales 403, erWin PDF login HTML, Reddit JSON 403/SPA, embeddedcomputing Cloudflare; GitHub API rate-limit; grep.app Vercel challenge |
| Grey-market SFD token/remote GeKo servisleri | Kapsam dışı | VW ToU token paylaşımını yasaklıyor; entegre edilmeyecek, önerilmeyecek |

---

## 4. Kaynakça (doğrulanmış ana URL’ler; erişim 2026-12-28)

- **OBDeleven:** `obdeleven.com/what-is-sfd2-unlock`; `support.obdeleven.com/en/articles/9187989`, `5605416`, `5685742`, `5685824`, `5685805`, `5685817`; `obdeleven.com/products/pro-pack-100-credits`; `apps.apple.com/us/app/obdeleven-obd2-car-scanner/id1643119107`; `apps.apple.com/us/app/obdeleven-vag-old/id1458334123`; `forum.obdeleven.com/thread/20229`, `20674`, `22173`; `pulscar.io/blog/obdeleven-review`
- **Carista:** `carista.com/pages/sfd2-diagnostics-customization`; `carista.com/blogs/news/carista-is-first-to-enable-sfd2-customization`; `carista.com/blogs/news/carista-2026-year-in-review`; `help.carista.com/hc/en-us/articles/12935102980124-What-is-SFD`
- **Ross-Tech / VCDS:** `store.ross-tech.com/shop/sfd_service/`; `ross-tech.com/vcds/download/current.php`; `ross-tech.com/vcds/tour/sfd-online.php`; `ross-tech.com/vcds/tour/sfd.php`; `wiki.ross-tech.com/wiki/index.php/SFD`; `kb.ross-tech.de/info/sfd`; `wiki-online.vcds.de/de/Dokumentation/SFD/SFD`; `wiki-online.vcds.de/de/Allgemein/Komponentenschutz-SFD-UNECE`; `vcdspro.de/en-support/sfd/`
- **VW resmi / ODIS:** `datenschutz.volkswagen.de/download/get-document-content/en-GB/terms-of-use-SFD` (ToU v1.3); `.../en-GB/external-diagnostics` (Privacy v1.3); `vwgroup-datahub.com/solutions/all-solutions/Diagnostics-Data`; `erwin.vwgroup-datahub.com/odis-requirements`; `vagupdate.com/files/EN_SFD-Manual_for_UMB.pdf`; `docs.tracetronic.com/help/ecu.test/2026.4/en/_build/Tools/Software-interfaces/ODIS.html`
- **VCTool / VCP / diğer araçlar:** `vctool.app/sfd/`; `docs.vctool.app/sfd`; `vag-can-pro.cz/wp-content/uploads/2026/06/vcp_sfd2notepad.pdf`; `carport-obd.com/de/docs/security-access-sfd`; `mqb.pl/en/sfd2-vag-unlock/`; `forum.obdeleven.com/thread/20229/sfd-2-unlocked-2024-models?page=13`; `drive2.ru/l/714581404058424357/`
- **Standart / hukuk / teknik:** `eur-lex.europa.eu/eli/reg_del/2026/699`; `conditionsnotcorrect.com/#authentication-required`; `doi.org/10.1145/3689936.3694695`; `dl.acm.org/doi/fullHtml/10.1145/3600160.3600184`; `asam.net/standards/detail/mcd-2-d/`; ISO 14229-1:2020/2026 önizleme ve Diadrom özeti; `vehiclesermi.eu`; `iana.org` OID `1.3.6.1.4.1.3210`
- **Kod/veri formatı referansları:** `github.com/mercedes-benz/odxtools`; `github.com/yweiji2-oss/odx-mcp`; `github.com/pylessard/python-udsoncan`; `github.com/niketdhale/UDS-29-auth-toolkit`; `github.com/polhenarejos/pycvc`; `github.com/tsenger/certain`

---

## 5. Sonuç / Net Karar

- **OBDeleven “SFD2’yi çözmeye çok yakın” iddiası:** doğru kısım, Eylül 2026’dan beri resmi olarak “final testing” aşamasında olması ve VAG ile anlaşma/handshake yapmış olması; **yanlış/yanıltıcı kısım** bunun bizim için çözüm olduğu düşüncesi. 28 Aralık 2026 itibarıyla ürün **canlı değil**; çıksa bile VW bulut yetkilendirmesi + sınırlı onaylı seçenekler + kimlik/2FA/plan gerektiriyor; lokal/offline SFD2 token üretimi **kriptografik olarak imkânsız**.
- **Bizim limitimizi kapatma yolu:** SFD2’yi “kırmak” değil, **(a) salt-okunur SFD1/SFD2 tespiti + ODX çözümleme**, **(b) kullanıcının kendi yetkili hesabından aldığı token’ı kullanan şeffaf köprü**, **(c) kullanıcıyı erWin/ODIS veya yetkili atölyeye yönlendirme**. Bu, WP28 Track 2’deki `0x29 0x08` + ODX metadata + user-token helper planıyla uyumludur; ek olarak VCTool uyumlu SFD2 task JSON, PVD RecordID/challenge kavramı, token redaksiyonu, `token_signature_verified:false` ve “SFD1 re-unlock token’ı geçersiz kılar” sıralama kuralı eklenmelidir.
- **Aksiyon önerisi:** WP28 worktree’lerinde Track 2 kapsamına bu doküman referans edilerek (1) `SfdState` + `UNECE`/`29 08` read-only inspector, (2) ODX `MAS/IDE` resolver, (3) `sfd-task` export JSON şeması + structural token validator (yalnız docs/unused stub veya `--allow-write` planı) eklenmeli; gerçek write akışı ancak lisanslı ODX/bench trace ve kullanıcı token’ı ile doğrulandıktan sonra açılmalı. Kullanıcıya “SFD2 kırıldı” demek yerine dürüst durum: **read-only açık, yazma yetkili token + sınırlı onaylı işlem; offline bypass mümkün değil.** `vehicle_verified:false` her yerde korunur.
