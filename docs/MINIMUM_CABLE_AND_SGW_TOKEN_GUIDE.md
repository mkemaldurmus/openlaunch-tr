# OpenLaunch TR — Minimum Kablo Mimarisi, OBDeleven SFD2 Gerçeği, Tek-Kutu J2534-2 & 2020–2026 Meşru OEM/SGW Erişim Rehberi

> **Tarih:** 2026-12-27  
> **Kapsam:**  
> 1. **OBDeleven / VCDS / VCTool / ODIS / Launch / Autel `SFD2` Gerçeği** (Eylül–Aralık 2026 resmî duyuruları ve teknik sınırlarıyla dürüst düzeltme)  
> 2. **Tek Kutu / Minimum Kablo Mimarisi (`SAE J2534-1/2` + `ISO 22900-2 D-PDU` + `CAN-FD` + `DoIP` + Dahili `Pin-Mux`)** ve OpenLaunch TR [`j2534.rs`](file:///home/kemal/Desktop/openlaunch-tr/crates/openlaunch-core/src/j2534.rs) + [`doip.rs`](file:///home/kemal/Desktop/openlaunch-tr/crates/openlaunch-core/src/doip.rs) entegrasyon analizi  
> 3. **SGW (`FCA 12+8`, `Renault/Nissan 16+32`) Kablosuz / Bulut Çözümleri (`AutoAuth`)** ve **AB Euro 5/6 RMI Resmî OEM Portallarının 1 Saatlik / 1 Günlük Gerçek Ücret Tablosu (€5–€35)**  
> 4. **Mercedes `ZenZefi / EZS167` & BMW `Secure Coding 2.0 (NCD 2.0)`** kablo karmaşası olmadan meşru erişim akışı  
> 5. **OpenLaunch TR `SecurityUnlockProvider` (`ISO 14229-1:2020 0x29` + `SFD1/SFD2`)** yazılım mimarisi ve **3 Somut Donanım/Erişim Seçeneği**  
> **Bağlam & Kural Uyumu:** Bu belge [`HARDWARE_ALL_IN_ONE_AUDIT.md`](file:///home/kemal/Desktop/openlaunch-tr/docs/HARDWARE_ALL_IN_ONE_AUDIT.md) ve [`WP28_HUNT_VAG_SFD.md`](file:///home/kemal/Desktop/openlaunch-tr/docs/WP28_HUNT_VAG_SFD.md) belgelerindeki bulguları koruyarak genişletir ve günceller. Hiçbir `.rs` veya `.py` kaynak dosyası değiştirilmemiştir; korsan anahtar, crack veya paywall/CAPTCHA aşımı kesinlikle kapsam dışıdır.

---

## 0. Yönetici Özeti ve Kullanıcının Sorduğu 7 Kalemin Sıfır-Tahmin Hükmü

Önce iki temel yanılgıyı düzelterek başlayalım:

1. **Düzeltme 1 — `SFD2` Konusu ("Hiçbir cihaz çözemiyor" İfadesi Neden Yanıltıcıydı?):**
   - **Doğru olan teknik gerçek:** `SFD1` ve `SFD2` asimetrik PKI imzası kullandığı için **Volkswagen arka uç sunucusu olmadan offline/korsan bir "kırma (crack/keygen)" matematiksel olarak yoktur** ([`conditionsnotcorrect.com`](https://conditionsnotcorrect.com/#authentication-required--04-sfd-and-sfd2), Aralık 2026: 0 açık bypass).
   - **Daha önce eksik/yanlış bırakılan ticari gerçek:** *"Offline kırılamıyor"* demek *"hiçbir cihaz SFD2 çözemedi"* demek **değildir!** Volkswagen AG ile **resmî lisanslı bulut entegrasyonu** bulunan **OBDeleven**, 11 Eylül 2026'da resmî **`"SFD2 unlock is confirmed ✅"`** duyurusunu yapmış ([`support.obdeleven.com` #9187989](https://support.obdeleven.com/en/articles/9187989-does-obdeleven-work-with-vag-bmw-and-mercedes-vehicles-manufactured-from-2023-2024)) ve 17 Aralık 2026'da canlı **SFD2 Erişim ve Yetkilendirme Rehberi**'ni ([`obdeleven.tr/sfd2-erisim-rehberi`](https://www.obdeleven.tr/sfd2-erisim-rehberi/)) yayımlamıştır. Aynı şekilde **ODIS-S** (VW DataHub üzerinden doğrudan), **VCTool** (`SFD2 Writer` + harici yetkili token imzalama ile) ve kademeli olarak **Launch / Autel / VCDS** resmî sunucu imzasıyla SFD2 araçlarda işlem yapabilmektedir. Detaylı kapsam ve sınırlar **Bölüm 1**'dedir.

2. **Düzeltme 2 — "Her protokol için ayrı kablo şart" mı? (`SAE J2534-2` Pin-Mux Gerçeği):**
   - Açık kaynak Linux `SocketCAN` / `ELM327` dünyasında her fiziksel hat ayrı adaptör (`vLinker FS` + `MES A1–A6` + `CANable 2.0 FD` + `ENET` + `KKL`) gerektirir.
   - **Ancak Windows (veya Linux altındaki Windows VM USB-passthrough) üzerinde standart `SAE J2534-1 / J2534-2` (`PassThruIoctl` + `J1962_PINS = 0x8001` + `FD_ISO15765_PS`) + `USB-NDIS DoIP`** kullanıldığında, dahili elektronik röle/multiplexer matrisi taşıyan **TEK BİR profesyonel VCI kutusu** (özellikle **`Scanmatik 3`** veya OEM PassThru odaklı **`Topdon RLink J2534`**) **8 ayrı kabloyu/adaptörü tek kutuya indirir** — üstelik aynı kutu hem **OpenLaunch TR (`j2534.rs` + `doip.rs`)** ile hem de **resmî OEM yazılımlarıyla (`ODIS-S`, `Xentry PassThru`, `FDRS`, `GTS+`, `DiagBox`, `ISTA+`, `GDS2`)** çalışır! Detaylar **Bölüm 2**'dedir.

### 7 Ek Kablo / Kilit Kaleminin Net Karşılaştırma Özeti

| # | Sorulan Kalem | Fiziksel mi, Kriptografik mi? | 2025–2026 Gerçek Durum | Tek-Kutu J2534-2 VCI (`Scanmatik 3` / `RLink`) Bu Kabloyu Çöpe Atar mı? | Kablosuz / Meşru Çözüm Yolu |
|---|---|---|---|---|---|
| **1** | **`FCA 12+8` SGW Bypass** | Fiziksel gateway bypass *(veya bulut token)* | 2018–2024 Fiat/Alfa/Jeep'te OBD portunun *arkasındaki* SGW fişine takılır. *(2025+ yeni BCM-entegre Stellantis modellerinde fiziksel `12+8` fişi kalkmaktadır!)* | ❌ **Fiziksel olarak hayır** *(OBD portundan tek başına geçemez; yazılımsal token gerekir)* | **Kablosuz:** `AutoAuth` (~$50–$60/yıl, sadece Autel/Launch/Topdon vb. onaylı cihazlarda) veya resmî `wiTECH 2.0 J2534` aboneliği. OpenLaunch TR / MES / AlfaOBD için 2018–2024 araçta tek seferlik **$15–$25 `12+8` kablo** en ucuz yoldur. |
| **2** | **`Renault 16+32` SGW Bypass** | Fiziksel gateway bypass *(veya OEM token)* | 2019–2023 Clio 5, Megane 4 Ph2, Sandero 3, Duster 2 Ph2 yazma/silme kilidi. *(2024+ yeni `ADT` mimarili Austral/Megane E-Tech vb. araçlarda fiziksel bypass noktası yoktur.)* | ❌ **Fiziksel olarak hayır** *(OBD portundan yalnızca yetkili sunucu token'ı ile açılır)* | **Kablosuz:** `AutoAuth` Renault'yu **desteklemez**. Ticari tabletlerde token pahalıdır (Autel 10 token ~$200; Topdon 5 token £125; Launch EU SGW ~$1.151/yıl) veya `asos.renault.com` (`RNET` USB token + AB KDV/SERMI). 2019–2023 için **$30–$50 `16+32` kablo** açık ara en ekonomiktir. |
| **3** | **`VAG SFD1 / SFD2`** | **%100 Kriptografik** *(PKI sunucu imzası)* | Okuma (`0x19`, `0x22`) açıktır (kaput açık!). `SFD1` (2020–2023) modül bazlı ~90 dk token; `SFD2` (2024+ UNECE R155/R156) işlem/veri-paketi bazlı canlı VW sunucu imzası ister. | ⚠️ **Kablo değil sunucu meselesi** *(Ama `CAN-FD` + `DoIP` + `D-PDU` donanım şartını tek kutuda karşılar!)* | **Bireysel en pratik:** **`OBDeleven 3` (~€90–€110) + `PRO` (€48–€60/yıl)** (resmî VW lisanslı SFD1 + SFD2 bulut entegrasyonu) veya **`VCTool` + harici SFD1/SFD2 token** ($35–$50+/işlem). **Atölye/OEM:** Tek-kutu J2534/D-PDU VCI + resmî **ODIS-S (`erwin.vwgroup-datahub.com`)**. |
| **4** | **`GM-Opel SW-CAN` (`Pin 1`, `33.3 kbps`)** | Fiziksel tek-hat CAN (`SAE J2411`) | 2004–2018 GM-platform Opel (Astra H/J, Corsa D/E, Insignia A) BCM/IPC/HVAC Pin 1 hattı. *(2019+ Corsa F / Astra L / Mokka B PSA platformudur, SW-CAN yok!)* | ✅ **EVET — Tamamen çöpe atar!** (`Scanmatik 3` / `SM2 Pro` / `MaxiVCI V200` `SW_CAN_PS = 0x8008` ile Pin 1'i dahili sürer) | Tek-kutu J2534-2 VCI varsa ayrı `OP-COM` veya `vLinker MC+` **gerekmez**. Mevcut kitte ise eldeki `Delphi DS150E` (Windows Autocom) zaten Pin 1 SW-CAN okur. |
| **5** | **`DoIP` & Mercedes `ZenZefi` (`EZS167`)** | `DoIP`: Fiziksel Ethernet<br>`ZenZefi`: Kriptografik PKI | 2018+ Mercedes `EZS167` ve 2021+ saf DoIP (`W206`, `W223`) yazma/kodlama için hem DoIP Ethernet hem Mercedes `ZenZefi` sunucu sertifikası gerekir. | ✅ **`DoIP` kablosunu çöpe atar!** *(USB-NDIS Ethernet + Pin 8 aktivasyon kutu içindedir; `ZenZefi` yine MB sunucusundan gelir)* | Tek-kutu DoIP J2534 VCI (`Scanmatik 3` / `Topdon RLink`) + resmî **`XENTRY Pass Thru EU`** (`b2bconnect.mercedes-benz.com`: ~€180/yıl baz + ~€19/zaman kredisi; vergi levhalı işletme hesabı şart). |
| **6** | **`CANable 2.0 FD`** | Fiziksel `5/8 Mbps` CAN-FD | 2023+ modern CAN-FD araçlar (VAG MQB-Evo/MEB/PPC, Ford, HKMC ccNC, GM Global B, Renault 3). `vLinker FS/MS/FD` ve `DS150E` CAN-FD **yapamaz**. | ✅ **EVET — Windows'ta çöpe atar!** (`FD_CAN_PS` / `FD_ISO15765_PS` kutu içindedir) | Tek-kutu J2534-2 + CAN-FD VCI alınırsa `CANable 2.0 FD` **gerekmez**. Yalnızca saf Linux `SocketCAN` (`socketcan.rs`) istenirse $15–$25 açık kaynak alternatiftir. |
| **7** | **`FTDI FT232RL KKL 409.1`** | Fiziksel K-Line + `<2004` VAG `KWP1281` | Standart K-Line (`ISO 9141-2` / `KWP2000`) J2534-2 ile çalışır; ancak `<2004` VAG'a özgü **`KWP1281`** ters-bayt (`~byte`) el sıkışması standart J2534 `ISO9141` sürücüsünde desteklenmez. | ⚠️ **Standart K-Line + `MES A1/A2/A4`'ü çöpe atar**, ama `<2004` VAG `KWP1281` için istisnadır | `<2004` VAG aracın yoksa hiç alma! Gelirse eldeki `DS150E` (Windows) veya `ODIS` (D-PDU) okur; OpenLaunch TR `kline_hal.rs` doğrudan sürsün istenirse ~$15 `FT232RL KKL` kullanılır. |

---

## 1. OBDeleven (ve VCDS / VCTool / ODIS / Launch / Autel) `SFD2` Gerçeği (2024–2026 Doğrulaması)

### 1.1 OBDeleven `SFD2`'yi Nasıl Çözdü, Neleri Açtı, Neleri Açamadı?

Resmî OBDeleven kaynaklarının ([`support.obdeleven.com` #9187989](https://support.obdeleven.com/en/articles/9187989-does-obdeleven-work-with-vag-bmw-and-mercedes-vehicles-manufactured-from-2023-2024), [`support.obdeleven.com` #5685824](https://support.obdeleven.com/en/articles/5685824-how-to-unlock-sfd-protected-control-units), [`obdeleven.tr/obdeleven-sfd2-destegi-sfd2-unlock`](https://www.obdeleven.tr/obdeleven-sfd2-destegi-sfd2-unlock/) ve 17 Aralık 2026 tarihli [`obdeleven.tr/sfd2-erisim-rehberi`](https://www.obdeleven.tr/sfd2-erisim-rehberi/)) kronolojik ve teknik doğrulaması şöyledir:

1. **Çalışma Mekanizması (Offline Bypass DEĞİL, Resmî VW AG Bulut Lisansı):**
   - OBDeleven (Voltas IT), Volkswagen AG ile **resmî lisans sözleşmesine** sahiptir. Hiçbir şekilde güvenlik duvarını "kırmaz" veya offline token üretmez.
   - Kullanıcı SFD1 veya SFD2 korumalı bir fonksiyona girdiğinde, OBDeleven mobil uygulaması **canlı internet bağlantısı** üzerinden OBDeleven'ın Volkswagen AG arka uç sunucularına bağlı yetkili altyapısından **izlenebilir çevrim içi yetki doğrulaması (online token/imza)** talep eder.
   - Volkswagen AG sözleşmesi gereği hesapta **e-posta doğrulaması, 2 aşamalı doğrulama (2FA)** ve **gerçek kişi / atölye kimlik-adres bilgileri** zorunludur (Çin anakarasında bölge kısıtı nedeniyle çalışmaz).

2. **2024–2026 Kronolojisi ve `OBDeleven 3` Donanım Bağlantısı:**
   - **2024 – Ağustos 2026 (İlk SFD2 Duvarı):** UNECE R155/R156 kapsamındaki 2024+ VAG modellerinde (Golf 8.5, Tiguan 3, Passat B9, Audi A3 8Y makyajlı, Octavia 4 FL, Q6 e-tron, güncel ID. serisi) OBDeleven başlangıçta yalnızca Gateway (`19`) ile tam konuşabiliyor, SFD2 korumalı alt ünitelerde kodlama ve One-Click Apps engelleniyordu.
   - **Donanım Yenilemesi (`OBDeleven 3`):** Yeni nesil VAG (ve diğer modern) araçlardaki yüksek hızlı veri yolları için **2. nesil `5x CAN-FD`** mimarili **`OBDeleven 3`** donanımı (~$90–$110 / €90–€110) devreye alındı.
   - **11 Eylül 2026 (`"SFD2 unlock is confirmed ✅"`):** OBDeleven resmî destek sayfasında ve sosyal medya kanallarında Volkswagen onaylı SFD2 çözümünün doğrulandığını ve final testlerinden geçip uygulamaya alındığını duyurdu.
   - **Aralık 2026 (`SFD2 Erişim Rehberi` — Operasyonel Süreç):** 17 Aralık 2026 tarihli resmî rehberle doğrulanan canlı işleyişte SFD2 erişimi **geçici ve işlem odaklı (`task-scoped`)** çevrim içi yetkilendirme olarak çalışır.

3. **OBDeleven SFD2 Araçlarda Neleri Açıyor, Nelerde Sınır Var? (Çok Önemli Ayrım!):**
   - ✅ **Tam Sistem Teşhis, Canlı Veri ve Hata Okuma/Silme (`0x19`, `0x14`, `0x22`):** SFD2 yazma yetkisi gerekmeden çalışır (Gateway `19` Diagnostic Firewall için **motor kaputu açık** olmalıdır).
   - ✅ **Desteklenen `One-Click Apps` (Tek Tıkla Gizli Özellik / Servis Fonksiyonları):** Kredi veya `ULTIMATE` plan (€151.99–€189.99/yıl) ile, OBDeleven'ın ilgili araç/ECU yazılım sürümü için VW kuralları çerçevesinde tanımladığı hazır fonksiyonlar çevrim içi SFD2 yetkilendirmesiyle uygulanır.
   - ⚠️ **Manuel `Long Coding` / `Adaptations` (`0x2E`) ve SFD1 vs SFD2 Farkı:**
     - `PRO` (€47.99–€59.99/yıl) veya `ULTIMATE` plan gerekir.
     - **Kritik Teknik Sınır:** `SFD1`'de (2020–2023) kilit açıldığında modül ~90 dakika boyunca açık kalır ve teknisyen serbestçe bit/byte değiştirebilirdi. **`SFD2`'de (2024+) ise yetki "geçici ve işlem odaklıdır" (per-transaction / payload-signed)** ve koruma kapsamı aracın modeline, üretim yılına, donanımına ve ECU yazılım sürümüne göre değişir.
     - Bu yüzden **VW sunucusunun izin vermediği fabrikasyon-dışı donanım eklemeleri (retrofit), AB yasal güvenlik zorunluluklarını kalıcı iptal etme (örn. ISA hız uyarısı) veya ADAS/fren/airbag/motor kritik parametrelerinde rastgele bit değiştirme** SFD2 altında OBDeleven'da da (hatta yetkili servis ODIS cihazında da!) üretici politikası gereği reddedilebilir.
   - ⚠️ **OBDeleven'ın Diğer Marka Sınırları (Resmî Destek Makalesi #9187989):**
     - **Mercedes-Benz `2023+` modelleri:** Üretici güvenlik kısıtları (`ZenZefi / EZS167`) nedeniyle OBDeleven tarafından **desteklenmemektedir** (yalnızca `<2023` uygun modeller desteklenir).
     - **BMW `2024+` modelleri:** `Secure Coding 2.0 (NCD 2.0)` kısıtları nedeniyle 2024+ BMW modellerinde `One-Click Apps` / kodlama kapalıdır (teşhis çalışır).
     - **Ford:** Gelişmiş özellikler yalnızca **ABD üretimi (US-manufactured)** modellerde desteklenir; Avrupa/Türkiye üretimi Ford modelleri gelişmiş OBDeleven kapsamı dışındadır.

### 1.2 Tüm Cihazların `SFD1` ve `SFD2` Çözüm Karşılaştırması (2025–2026)

| Platform / Cihaz | `SFD1` (2020–2023) | `SFD2` (2024–2026+) | Nasıl Çalışıyor? (Teknik Mimari) | Maliyet & Donanım Şartı |
|---|---|---|---|---|
| **VW `ODIS Service` (`erwin.vwgroup-datahub.com`)** | ✅ **Tam Fabrika Yetkisi** | ✅ **Tam Fabrika Yetkisi** *(fabrika PR/SVM kuralları dahilinde)* | Doğrudan VW Group DataHub + kurumsal `One Business ID` / `Work Context` + `GeKo` / `SERMI` üzerinden çevrim içi imzalama. | Kurumsal servis kaydı + ODIS lisansı + `ISO 22900-2 D-PDU` / `J2534` VCI (`VAS 6154A`, `Scanmatik 3`, `Topdon RLink`). *(Not: 16 Aralık 2026'da eski tekil erWin siteleri kapanıp `erwin.vwgroup-datahub.com` altında birleşti.)* |
| **`OBDeleven 3` (`obdeleven.com`)** | ✅ **Otomatik Bulut Unlock** | ✅ **Resmî VW Lisanslı İşlem Odaklı Bulut Unlock** *(desteklenen ECU/OCA/fonksiyonlarda)* | VW AG lisanslı OBDeleven bulut sunucusu + 2FA + kimlik kaydı + canlı internet üzerinden otomatik token/yetki. | `OBDeleven 3` (`5x CAN-FD`, ~€90–€110) + **`PRO` (€48–€60/yıl)** veya **`ULTIMATE` (€152–€190/yıl)**. *Bireysel VAG kullanıcısı için en ucuz ve zahmetsiz meşru yoldur.* |
| **`VCTool` (`vctool.app`)** | ✅ **Tam** *(oto veya harici token)* | ✅ **Gelişmiş `SFD2 Writer`** *(harici imzalı token ile derin kodlama/dataset)* | ECU'dan challenge + yazılacak DID verisini çeker; harici yetkili VW token servisinde o veri paketine özel imza üretilip VCTool'a yüklenir. | Yazılım: `Pro €189/yıl`, `Ultimate €299/yıl` (**token hariç!**) + işlem başı SFD1 ~$35, SFD2 ~$50+ token ücreti + J2534/D-PDU/ENET kablo. Retrofitçiler için en esnek PC aracıdır. |
| **Ross-Tech `VCDS` (Release 26.9+)** | ✅ **Resmî `SFD-Online` + `Offline Token` yapıştırma** | ⚠️ **Kısmi / Sunucu Kısıtlı** *(SFD1 tabanlı servis sıfırlama/EPB çalışır; SFD2 derin kodlama kısıtlı)* | Orijinal `HEX-V2` / `HEX-NET` + devlet kimliğiyle gerçek kişi doğrulaması üzerinden Ross-Tech SFD sunucu hattı. *(Dikkat: `HEX-V2`'de DoIP ve CAN-FD yoktur; `HEX-NET` DoIP destekler.)* | Orijinal Ross-Tech kablo ($199–$449) + SFD-Online yıllık **$50/yıl** (Enthusiast) veya **$100/yıl** (Pro). |
| **`Launch X431` / `Autel MaxiSys` / `Topdon Phoenix`** | ✅ **Online Bulut Unlock** | ⚠️ **Servis & Rehberli Fonksiyon Odaklı** *(özel retrofit kodlamada sık sık sunucu reddi)* | Üreticinin Avrupa SGW bulut paketi üzerinden yetkili token aracılığı. Bakım/kalibrasyon işlerinde başarılı, serbest bit kodlamada sınırlıdır. | Cihaz ($450–$1.200+) + yıllık güncelleme + **EU SGW Paketi** (Autel ~€480–€560/yıl; Topdon ~€570–€690/yıl; Launch ~$899–$1.151/yıl). |
| **`OpenLaunch TR` (`sfd.rs` + yeni `0x29` mimarisi)** | ✅ **Okuma %100 Açık** + Harici meşru token iletme (`--allow-write`) | ✅ **Okuma %100 Açık** + Takılabilir `SecurityUnlockProvider` *(Bölüm 5.3)* | Kendi içinde korsan VW anahtarı **taşımaz**; `0x29 0x08` / `F1 9E` ile SFD1/SFD2 durumunu okur, yazmada kullanıcının kendi yetkili token/webhook'unu ECU'ya iletir. | Yazılım **ücretsiz / açık kaynak**; token kullanıcının kendi yetkili hesabından gelir veya SFD2 yazma işi aynı J2534 kutusu üzerinden ODIS'e / OBDeleven'a bırakılır. |

---

## 2. Tek Kutu / Minimum Kablo Mimarisi: `SAE J2534-2` Pin-Mux Gerçeği ve OpenLaunch TR `j2534.rs` Analizi

### 2.1 Kritik Soru: Tek Bir Profesyonel J2534-2 VCI Kutusu Kaç Kabloyu Çöpe Atar?

Mevcut [`crates/openlaunch-core/src/j2534.rs`](file:///home/kemal/Desktop/openlaunch-tr/crates/openlaunch-core/src/j2534.rs) modülümüzü doğrudan incelediğimizde:
- Şu an **klasik `SAE J2534-1 v04.04`** (`PassThruOpen`, `PassThruClose`, `PassThruConnect`, `PassThruDisconnect`, `PassThruReadMsgs`, `PassThruWriteMsgs`, `PassThruStartMsgFilter`, `PassThruGetLastError`) fonksiyonlarını Windows'ta `LoadLibraryA` ile **sıfır harici bağımlılıkla** dinamik yüklüyor ve `J2534Transport` üzerinden tüm UDS/OBD yığınımıza bağlıyor.
- Şu anki `j2534.rs`'de henüz **olmayan** ama `SAE J2534-2` standardında **tamamen standartlaştırılmış** olan tek giriş noktası **`PassThruIoctl`** ve **`_PS` (Pin-Switched / Pin Seçimli) protokol sabitleridir!**

#### Gerçek `SAE J2534-2` Pin-Switching & CAN-FD Teknik Doğrulaması

`SAE J2534-2` uyumlu ve dahili elektronik multiplexer'a sahip bir VCI'nın (ör. `Scanmatik 3`, `Scanmatik 2 Pro`, `DrewTech CarDAQ-Plus 3`, `Autel MaxiFlash JVCI+`) Windows 32/64-bit DLL'ine `OpenLaunch TR` üzerinden bağlandığımızda şu standart çağrılar çalışır:

1. **Pin-Seçimli (`_PS`) Kanal Açılışı (`PassThruConnect`):**
   - `ISO9141_PS` = `0x00008002` *(Çoklu pin K-Line)*
   - `ISO14230_PS` = `0x00008003` *(Çoklu pin KWP2000)*
   - `CAN_PS` = `0x00008004` *(Çoklu pin ham CAN 2.0B)*
   - `ISO15765_PS` = `0x00008005` *(Çoklu pin ISO-TP)*
   - `SW_CAN_PS` = `0x00008008` *(GM Single-Wire CAN, Pin 1, `33.3 kbps` / `83.3 kbps`)*
   - `FD_CAN_PS` / `FD_ISO15765_PS` = `0x00008011` / `0x00008012` *(veya sürücü kayıt defterindeki `PassThruSupport.04.04` CAN-FD uzantısı)*

2. **Yazılımla OBD-II Pin Yönlendirme (`PassThruIoctl` → `SET_CONFIG = 0x02`, `J1962_PINS = 0x00008001`):**
   - `SCONFIG { Parameter: 0x00008001, Value: 0x0000PPSS }` (`PP` = pozitif/CAN_H/K-Line pini, `SS` = negatif/CAN_L pini; tek telli hatlarda `SS = 0x00`):
     - **`0x0000060E` (Pin 6 & 14):** Standart `HS-CAN` (`500 kbps`) ve `CAN-FD` (`500k` arbitrasyon + `FD_CAN_DATA_PHASE_RATE = 0x0000805C` ile `2 Mbps / 5 Mbps` veri fazı) → **`CANable 2.0 FD` ve klasik ELM327'yi tek kutuda birleştirir!**
     - **`0x0000030B` (Pin 3 & 11):** Ford `MS-CAN` (`125 kbps`) ve Fiat `CAN-C2` → **`vLinker FS` MS-CAN ve `MES A6 (Gri)` kablosunu ortadan kaldırır!**
     - **`0x00000109` (Pin 1 & 9):** Fiat/Alfa/Jeep `B-CAN` (`50 kbps`, 29-bit CAN — `j2534.rs` içindeki `CAN_STANDARD_BAUDS` dizisine `50_000`, `33_333`, `83_333`, `95_238` eklendiğinde doğrudan açılır!) → **`MES A3 (Sarı)` kablosunu ortadan kaldırır!**
     - **`0x00000C0D` (Pin 12 & 13):** Fiat/Stellantis ikincil hat / CAN-FD ikincil pin çifti → **`MES A5 (Mavi)` kablosunu ortadan kaldırır!**
     - **`0x00000100` (`SW_CAN_PS`, Pin 1):** GM-Opel `SW-CAN` (`33.333 bps`, yüksek hız modu `SW_CAN_HS_DATA_RATE = 0x8010`) → **`vLinker MC+/MS` ve `OP-COM` donanım ihtiyacını ortadan kaldırır!**
     - **`ISO9141_PS` / `ISO14230_PS` + `0x0100` / `0x0300` / `0x0700` / `0x0800` / `0x0900` / `0x0C00` / `0x0D00`:** Pin `1, 3, 7, 8, 9, 12, 13` üzerindeki eski Fiat/Alfa/BMW/MB K-Line ABS, Airbag, Direksiyon, Xenon üniteleri (`FIVE_BAUD_INIT = 0x04` ve `FAST_INIT = 0x05` dahil) → **`MES A1 (Yeşil)`, `A2 (Kırmızı)` ve `A4 (Mor)` kablolarını ortadan kaldırır!**

3. **Aynı Tek Kutu Üzerinden `DoIP (ISO 13400)` ve `BMW ENET (HSFZ)`:**
   - `Scanmatik 3` ve `Topdon RLink J2534` gibi DoIP destekli VCI'lar Windows'a standart bir **`USB-NDIS` sanal Ethernet ağ kartı** olarak bağlanır ve OBD Pin 8 DoIP aktivasyonunu elektronik olarak tetikler.
   - Bu sayede OpenLaunch TR'nin mevcut [`doip.rs`](file:///home/kemal/Desktop/openlaunch-tr/crates/openlaunch-core/src/doip.rs) (`TCP/UDP 13400`) ve [`hsfz.rs`](file:///home/kemal/Desktop/openlaunch-tr/crates/openlaunch-core/src/hsfz.rs) (`TCP/UDP 6801`) modülleri **ayrı bir `BMW ENET` kablosu takmadan aynı VCI üzerinden** doğrudan konuşur!

4. **Dürüst Mühendislik Sınırları (Tek J2534-2 Kutusunun Çözmediği 3 Nokta):**
   - **İstisna 1 — `<2004` Eski VAG `KWP1281`:** Standart SAE J2534 `ISO9141` kanalı ISO 9141-2 / KWP2000 paket çerçevelemesi yapar; VAG'ın `<2004` araçlardaki (Golf 4, Passat B5) her baytın tersini (`~byte`) anlık yankılayan özel **`KWP1281`** protokolünü standart J2534 API üzerinden çalıştırmaz (bunun için ya VAG ODIS D-PDU katmanı, ya mevcut `DS150E`, ya da OpenLaunch TR `kline_hal.rs` için ~$15 `FT232RL KKL` gerekir).
   - **İstisna 2 — Fiziksel SGW Tesisat Fişleri (`FCA 12+8`, `Renault 16+32`) ve `<2000` OBD-I Soketleri:** OBD-II portunun arkasındaki gateway'i hiçbir OBD-II VCI fiziksel olarak atlayamaz (bulut token yoksa kablo şarttır).
   - **İstisna 3 — İşletim Sistemi ve 32/64-bit DLL Detayı:** Bu profesyonel VCI'ların resmî sürücüleri **Windows** içindir (`Scanmatik 3` hem **32-bit hem 64-bit** native J2534 DLL sunar; yalnızca 32-bit `WOW6432Node` DLL sunan cihazlar için OpenLaunch TR Windows'ta `i686` derlenebilir veya küçük bir 32-bit IPC köprüsü kullanabilir). Saf Linux'ta USB-passthrough Windows VM olmadan doğrudan çalışmazlar.

---

### 2.2 Hem OpenLaunch TR (`j2534.rs` + `doip.rs`) Hem Resmî AB Euro 5/6 OEM PassThru Yazılımlarıyla Uyumlu Tek-Kutu VCI Karşılaştırması

> **Kritik OEM Standardı Notu:** Volkswagen `ODIS-S` (ve modern Volvo/MB/BMW bazı akışları) yalnızca `SAE J2534-1` ile yetinmez, **`ISO 22900-2 (D-PDU API)`** standardını da ister! Bu yüzden gerçekten "tek kutu" olacak cihazın **`SAE J2534-1/2` + `ISO 22900-2 D-PDU` + `CAN-FD` + `DoIP`** dörtlüsünü aynı anda desteklemesi şarttır.

| Tek-Kutu VCI | Gerçek Fiyat (2025–2026) | Standartlar (`J2534-2` / `D-PDU` / `RP1210`) | Fiziksel Katmanlar (`CAN-FD` / `DoIP` / `SW-CAN` / `Mux`) | OpenLaunch TR `j2534.rs` + `J1962_PINS` Uyumu | Resmî OEM Yazılım Uyumu (`ODIS-S`, `Xentry`, `DiagBox`, `CLIP`, `FDRS`, `GTS+`, `GDS2`, `ISTA+`) | Mühendislik Hükmü |
|---|---|---|---|---|---|---|
| **1. `Scanmatik 3 (SM3)`** *(Orijinal)* | **€399 – €510** *(~$430–$550; TR: ~30–36 bin TL)* | ✅ `J2534-1/2` (**32 & 64-bit DLL**)<br>✅ `ISO 22900-2 D-PDU`<br>✅ `RP1210C` (24V Kamyon dâhil) | ✅ **5x CAN / CAN-FD** (`6/14, 3/11, 1/9, 12/13, 2/10`)<br>✅ **DoIP** (`USB-NDIS` 10/100)<br>✅ **SW-CAN** (`Pin 1`)<br>✅ **13-pin K-Line mux** + `5–24V FEPS` + USB & Wi-Fi | ✅ **EN İYİ (%100 Belgeli):** Açık `smj2534.dll` dokümantasyonu, tam `J1962_PINS`, `50 kbps` Fiat B-CAN dahil düşük hız CAN ve 64-bit native DLL. **8 kabloyu tek kutuya indirir.** | ✅ `ODIS-S/E`, `Xentry PassThru`, **`PSA DiagBox`**, **`Renault CLIP`**, `Ford FDRS/FORScan`, `Toyota GTS+`, `GM GDS2/SPS2`, `BMW ISTA+`, `PCMflash` | **Teknik Altın Standart.** Bütçe elveriyorsa hem OpenLaunch TR Windows J2534-2 hem tüm OEM PassThru + ağır vasıta için rakipsiz tek kutudur. |
| **2. `Topdon RLink J2534`** *(veya ekranlı `RLink Lite`)* | **$220 – $299** *(~€239; Lite: ~$450+)* | ✅ `J2534-1/2`<br>✅ `ISO 22900-2 D-PDU` | ✅ **CAN-FD**<br>✅ **DoIP**<br>✅ **MS-CAN / SW-CAN / K-Line** elektronik mux (USB-C) | ⚠️ **İyi (OEM Odaklı):** Standart CAN/ISO15765/CAN-FD/DoIP çalışır; ancak `RLink Platform` marka bazlı sürücü profili seçtiği için Fiat `50 kbps` `1/9` veya 13-pin serbest `J1962_PINS` çağrılarında `Scanmatik 3` kadar serbest değildir. | ✅ `ODIS-S/E`, `Xentry PassThru`, `Ford FDRS/FORScan`, `Toyota GTS+`, `GM GDS2/Techline`, `BMW ISTA+`, `FCA wiTECH 2.0` *(PSA `DiagBox` yerel desteği sınırlı)* | **En İyi Fiyat/Performans OEM PassThru Kutusu.** ~$240 bandında 2020–2026 yasal OEM yazılımlarını tek kabloyla koşturmak için #1 F/P seçimidir. |
| **3. `Autel MaxiVCI V200`** / **`MaxiFlash JVCI+`** | **V200:** $250–$450<br>**JVCI+/VCMI:** $600–$1.200 | **V200:** `J2534-1/2` (`MaxiPC Suite`)<br>**JVCI+:** `J2534-1/2` + `D-PDU` + `RP1210` | ✅ **CAN-FD** (4-pin)<br>✅ **DoIP**<br>✅ **SW-CAN + MS-CAN + K-Line mux** | ⚠️ Standart J2534 kanalları çalışır; 3. parti serbest pin-mux dokümantasyonu kapalıdır. | `JVCI+` tüm OEM yazılımlarla tam uyumludur; `V200` PC J2534 modunda temel OEM PassThru destekler ama asıl gücü Autel tabletledir. | Zaten Autel tabletin varsa harika; sadece PC/OpenLaunch TR için tek başına `V200` yerine `Topdon RLink` veya `Scanmatik 3` daha mantıklıdır. |
| **4. `VXDIAG VCX FD`** / **`VCX SE Full`** | **VCX FD:** $150–$210<br>**VCX SE:** $189–$390 | ✅ `J2534` + Marka özel OEM D-PDU emülasyonu (`VX Manager`) | ✅ **CAN-FD** (`VCX FD` / yeni `SE`)<br>✅ **DoIP**<br>⚠️ K-Line / mux modele ve satın alınan marka lisansına bağlı | ⚠️ Genel J2534 CAN çalışır; ancak OEM emülasyonu `VX Manager` içindeki **paralı marka lisanslarına** kilitlidir, eski Fiat çoklu K-Line zayıftır. | Satın alınan marka lisansına göre `GDS2`, `FDRS`, `ODIS`, `Xentry`, `ISTA`, `GTS+` | En ucuz CAN-FD + DoIP OEM köprüsüdür ama lisans kilidi ve sürücü karmaşası nedeniyle `Topdon RLink` daha temizdir. |
| **5. `Scanmatik 2 Pro` (Çin Klonu)** | **$55 – $70** *(TR: 3.500–5.000 TL)* | ⚠️ Eski donmuş `v2.21.21` `J2534-1/2` *(güncel sürücüde brick olur!)* | ❌ **CAN-FD YOK!**<br>❌ **DoIP YOK!**<br>✅ HS/MS/SW-CAN + 13-pin K-Line mux | ⚠️ Eski DLL ile pin-mux çalışır ama 2023+ CAN-FD ve DoIP araçlara **giremez**. | 2022 öncesi eski OEM yazılımları; modern CAN-FD/DoIP ODIS/Xentry/FDRS için yetersiz. | **Önerilmez:** 2020–2026 hedefi için CAN-FD ve DoIP eksikliği + brick riski nedeniyle ölü yatırımdır. |
| **6. `OBDeleven 3`** | **€90 – €110** *(~$95–$115 sadece cihaz)* | ❌ **J2534 / PassThru DEĞİLDİR!** *(Kapalı BLE mobil protokolü)* | ✅ **5x CAN-FD** (BT/BLE)<br>❌ DoIP/J2534 PC çıkışı yok | ❌ **OpenLaunch TR veya PC OEM yazılımları tarafından sürülemez.** | ❌ PC OEM yazılımlarıyla çalışmaz; kendi mobil uygulamasında resmî VAG (`SFD1+SFD2`), BMW (<2024 kodlama), Toyota, MB (<2023) lisanslıdır. | Genel J2534 kutusu değildir; **yalnızca VAG SFD1/SFD2 cebinde bulunsun isteyen bireysel kullanıcı için mükemmel tamamlayıcıdır.** |

---

## 3. SGW (`FCA 12+8`, `Renault 16+32`) Kablosuz Çözülür mü? & AB Euro 5/6 RMI Resmî OEM Portalları Saatlik/Günlük Ücret Tablosu

### 3.1 `AutoAuth` (`autoauth.com`) Gerçeği — Hangi Araçları Kablosuz Açar, Neden Açık Kaynağa API Vermez?

- **Doğrudan OBD-II Portundan (`12+8` veya `16+32` Kablo Takmadan) Açtığı Markalar:**
  1. **FCA / Stellantis** *(2018+ Fiat, Alfa Romeo, Jeep, Chrysler, Dodge, RAM, Maserati, Lancia, Abarth)*
  2. **Nissan & Infiniti** *(2020+ SGW'li modeller)*
  3. **Mercedes-Benz** *(AutoAuth anlaşmalı belirli SGW kapsamı — ticari tarayıcılarda)*
- **`AutoAuth`'un Kesinlikle DESTEKLEMEDİĞİ Markalar:**
  - ❌ **Renault / Dacia** (Kendi ASOS / üretici token altyapısını kullanır; AutoAuth'ta **yoktur**).
  - ❌ **VAG (`SFD1/SFD2`)**, **BMW (`NCD 2.0`)**, **Hyundai / Kia**.
- **2025–2026 Ücreti:** Standart teknisyen/bireysel paket marka/kapsam bazında **~$50 – $60 / yıl** (5 kullanıcı / 5 kayıtlı cihaza kadar; üst paketler $200+/yıl).
- **Neden `OpenLaunch TR`, `AlfaOBD` ([`alfaobd.com`](https://www.alfaobd.com)) ve `MultiECUScan` ([`multiecuscan.net`](https://www.multiecuscan.net)) `AutoAuth` Kullanamıyor?**
  - `AutoAuth` halka açık bir REST API veya kopyala-yapıştır token servisi **vermez**. Yalnızca AutoAuth ile kurumsal siber güvenlik sözleşmesi imzalamış donanım üreticilerinin (**Autel, Launch, Topdon, Bosch, Snap-on, XTOOL, Mac Tools** vb.) **onaylı cihaz seri numaralarını** (`Manage Tools`) sisteme kaydetmeye izin verir; kriptografik el sıkışma doğrudan onaylı tabletin kapalı bulutu ile AutoAuth sunucusu arasında gerçekleşir.
  - **Kritik 2025–2026 Stellantis & Renault Mimari Uyarısı:**
    - **2018–2024 Fiat Egea/Tipo, Doblo, 500X, Renegade, Giulia** ve **2019–2023 Clio 5, Megane 4 Ph2, Sandero 3, Duster 2 Ph2** araçlarda SGW modülü ayrı kutu olduğu için **$15–$25 `FCA 12+8`** ve **$30–$50 `Renault 16+32`** fiziksel bypass kablosu çalışır ve en ucuz yoldur.
    - **Ancak 2025+ yeni nesil Stellantis** (BCM içine gömülü SGW: örn. Alfa Tonale yeni revizyonlar, Grand Cherokee WL, yeni RAM/Stellantis platformları) ve **2024+ yeni Renault `ADT`** (Austral, Megane E-Tech, yeni Kangoo/Duster 3) araçlarda **fiziksel bypass fişi artık yoktur!** Bu araçlarda yazma/silme için **ya aşağıdaki resmî OEM PassThru portalı (Tek-Kutu J2534 VCI ile) ya da SGW aboneliği aktif ticari tablet** zorunludur.

---

### 3.2 2020–2026 Yeni Araçlara Meşru Bakış: AB Euro 5/6 / Euro 7 RMI Resmî OEM Portalları Gerçek Fiyat Tablosu (2025–2026)

Avrupa Birliği **RMI (Repair and Maintenance Information — EU 2018/858)** mevzuatı gereği tüm araç üreticileri bağımsız servislere saatlik/günlük yazılım ve teknik doküman erişimi açmak zorundadır. Tek bir **`Scanmatik 3`** veya **`Topdon RLink J2534`** kutusu ile Windows bilgisayardan bağlanabileceğin resmî portalların **doğrulanmış 2025–2026 ücretleri (KDV hariç net EUR)** ve **bireysel vs. vergi levhalı işletme / SERMI şartları** aşağıdadır:

| Marka / Grup | Resmî OEM Portalı & Yazılım | **1 Saatlik / Kısa** Resmî Ücret | **1 Günlük (24s)** Resmî Ücret | Gerekli VCI Standardı | SGW / SFD / Kilit Açma Kapsamı & Türkiye / Bireysel Kayıt Gerçeği |
|---|---|---|---|---|---|
| **Toyota / Lexus** | **[`toyota-tech.eu`](https://www.toyota-tech.eu)**<br>Yazılım: **`GTS+` (Global TechStream Plus)** | Doküman (RMI): **~€4.00 / 1 saat**<br>*(GTS+ en kısa 1 günlük başlar)* | **`GTS+` Yazılım: €7.00 / 1 gün**<br>*(1 hafta: €15 · 1 ay: €46 · 1 yıl: €460)* | `SAE J2534-1/2` *(CAN-FD yeni modellerde)* | ✅ **En dostane OEM portalı!** €7 verip 24 saat boyunca resmî `GTS+` ile tüm 2020–2026 Toyota/Lexus teşhis, kalibrasyon ve güncellemelerini J2534 kutusuyla yaparsın. *(İmmobilizer/anahtar için SERMI gerekir.)* |
| **BMW / MINI / Rolls-Royce** | **[`aos.bmwgroup.com`](https://aos.bmwgroup.com)**<br>Yazılım: **`ISTA` / `ISTA-P` / `AIR`** | **AIR Bilgi/Şema:** **€5.00 / 1 saat**<br>**ISTA Teşhis & Programlama:** **€9.00 / 1 saat** | **AIR Bilgi:** **€9.00 / 1 gün**<br>**ISTA Teşhis & Programlama:** **€19.00 / 1 gün** *(1 hafta: €99)* | `SAE J2534` + `DoIP / ENET` *(veya ICOM Next)* | ✅ **€9 (1 saat) veya €19 (1 gün) ISTA bileti**, BMW sunucusuna canlı bağlanıp **`Secure Coding 2.0 (NCD 2.0)`** imzalı kodlama/programlamayı kablo karmaşası olmadan resmen yapar! *(Kayıtta bağımsız servis / vergi profili doğrulaması istenir; hırsızlık/immo fonksiyonları SERMI şartına tabidir.)* |
| **Volkswagen Grubu (VW, Audi, Škoda, SEAT, Cupra)** | **[`erwin.vwgroup-datahub.com`](https://erwin.vwgroup-datahub.com)** *(16 Aralık 2026'da birleşen yeni merkez)*<br>Yazılım: **`ODIS Service`** | **RMI Şema/Kılavuz:** **€7.00 / 1 saat** | **RMI Şema/Kılavuz:** **€30.00 / 1 gün** *(markaya göre ~€25–€30)* | **`ISO 22900-2 D-PDU`** + `J2534-2` + `CAN-FD` + `DoIP` | ⚠️ **Dikkat:** €7/€30 flat-rate yalnızca tamir kılavuzu/devre şemasıdır! **`ODIS-S` online + `SFD1/SFD2`** için kurumsal **`One Business ID` + 9 haneli `Work Context`** ve ayrı ODIS teşhis lisansı (+ immo/CP için `GeKo`/`SERMI`) gerekir. **Vergi levhasız bireysel kullanıcı ODIS SFD açamaz → Bireyselde `OBDeleven 3 PRO` (€48–€60/yıl) kullanılmalıdır!** |
| **Ford Avrupa** | **[`fordserviceinfo.com`](https://www.fordserviceinfo.com)**<br>Yazılım: **`FDRS` / `IDS` / `FJDS`** | **Birleşik FDRS/IDS/Bilgi Bileti:** **~€18.38** *(1 saatlik bilet pratikte ~48 saate kadar oturum penceresi tanır)* | Kısa dönem bilet (~€18.38) 24–48s işini görür *(haftalık/aylık/yıllık kademeli)* | `SAE J2534-1/2` + **`CAN-FD`** + `MS-CAN` | ✅ Tek J2534-2 + CAN-FD VCI (`Scanmatik 3` / `Topdon RLink`) ile 2020–2026 Puma, Focus, Kuga, Transit, Ranger, Mach-E üzerinde resmî online teşhis ve modül güncellemesi yapar. *(PATS anahtar/immo SERMI ister.)* |
| **Stellantis — PSA & Yeni Opel** *(Peugeot, Citroën, DS, 2019+ Opel)* | **[`public.servicebox.peugeot.com`](https://public.servicebox.peugeot.com)** *(ve kardeş portallar)*<br>Yazılım: **`DiagBox`** | **Teknik Doküman:** **~€9.50 / 1 saat** | **Teknik Doküman:** **~€34.70 / 1 gün**<br>**`DiagBox` Teşhis & Telekodlama Token'ı:** **~€45.80 – €47.60 / VIN** *(7 gün geçerli!)* | `SAE J2534-1/2` (`Scanmatik 3` doğrudan uyumlu) | ✅ 1 adet DiagBox Token (~€46) tek bir şasi numarası (VIN) için **7 takvim günü** boyunca tam online teşhis, telekodlama ve parça eşleştirmeyi açar. Profesyonel servis hesabı (+ güvenlik işlerinde SERMI) ister. |
| **Stellantis — FCA** *(Fiat, Alfa Romeo, Jeep, Lancia, Abarth)* | **[`technicalinformation.fiat.com`](https://www.technicalinformation.fiat.com)**<br>Yazılım: **`wiTECH 2.0` J2534 EU** | **Teknik Bilgi (RMI):** **1 saatlik** kısa bilet mevcut (~€8–€12 bandı) | **RMI + `wiTECH 2.0` Entegre Teşhis:** **24 saatlik (1 gün)** bilet mevcut *(IOP servis kaydı + eşzamanlı Tech Doc şartı)* | `SAE J2534-1/2` + `DoIP` / `CAN-FD` | ⚠️ Doğrulanan **Independent Operator (IOP)** servis hesabı ile OBD portundan **hiçbir `12+8` kablo takmadan** 2025+ BCM-gömülü SGW dahil tüm FCA araçları açar. Bireysel kullanıcı IOP kaydından geçemez (2018–2024 için `$20` `12+8` kablo kullanır). |
| **Mercedes-Benz** | **[`b2bconnect.mercedes-benz.com`](https://b2bconnect.mercedes-benz.com)**<br>Yazılım: **`XENTRY Pass Thru EU`** | ❌ Saatlik bireysel Xentry bileti **yoktur** | **Yıllık Baz Ücret:** **~€180 / yıl** + **Zaman Kredisi:** **~€19 / kredi** *(5 kredi ~€90, 10 kredi ~€170)* | `SAE J2534` + **`DoIP`** (`W206`/`W223` için DoIP şart!) | ⚠️ **Yalnızca KDV/vergi levhalı onaylı işletmelere (`UMAS`) açıktır.** Onaylı işletme hesabında Xentry otomatik olarak yasal **`ZenZefi`** sertifikasını indirip `EZS167` duvarını kablosuz açar (+ hırsızlık/FBS4 için ~€399 SERMI). |
| **Renault / Dacia** | **[`asos.renault.com`](https://asos.renault.com)**<br>Yazılım: **`CLIP` & `ADT`** | ❌ Fiziksel `RNET` USB token olmadan saatlik yazılım açılmaz | **`RNET` Fiziksel USB Token (~€34 baz / ~€240–€290 kit)** + **1 Günlük `CLIP`/`ADT` aboneliği** | `SAE J2534-1/2` (`Scanmatik 3` / onaylı VCI) | ❌ Geçerli **AB VIES KDV numarası** + fiziksel USB kripto token + `SERMI` (SDC rolü) istediği için Türkiye'deki bireysel kullanıcıya kapalıdır. 2019–2023 için `$30–$50` `16+32` kablo; 2024+ `ADT` için ticari servis/tablet token'ı gerekir. |
| **Hyundai / Kia** | **[`service.hyundai-motor.com`](https://service.hyundai-motor.com)** / **`kia-hotline.com`** (GSW) | **RMI / Bilgi:** **~€5 – €8 / 1 saat** | **Günlük Erişim:** **~€15 – €25 / 1 gün** | `SAE J2534-1/2` + `CAN-FD` (2023+ ccNC) | Bağımsız servis profiliyle elektrik şeması, TSB ve J2534 yeniden programlama paketlerine erişim sağlar. |

---

## 4. Mercedes `ZenZefi / EZS167` & BMW `Secure Coding 2.0 (NCD 2.0)` — Kablo Karmaşası Olmadan Meşru Çözüm

### 4.1 Mercedes-Benz `EZS167` ve `ZenZefi` (`2018–2026+`)
1. **Neden Kablo Değiştirmek Tek Başına İşe Yaramaz?**
   - `2018+` (`W205 FL`, `W213`, `W167`, `W907` Sprinter) araçlarda **`EZS167` elektronik kontak/güvenlik ağ geçidi**, `2021+` (`W206`, `W223`, `W214`, `X254`, `EQ`) araçlarda ise buna ek olarak **saf `DoIP` (ISO 13400 Ethernet)** mimarisi vardır.
   - Donanım katmanında **tek bir DoIP destekli J2534 VCI** (`Scanmatik 3` veya `Topdon RLink J2534`) veya sadece okuma için **$10–$15 `ENET / DoIP` kablosu** fiziksel bağlantıyı tek kabloyla kurar (hiçbir kablo yığınına gerek yoktur).
2. **Kriptografik Katman (`ZenZefi` — Merkezi Sertifika Yönetimi):**
   - Standart OBD-II ve temel `0x19` arıza okuma işlemleri OpenLaunch TR (`doip.rs`) üzerinden sertifikasız yapılabilir; ancak korumalı rutinler, kalibrasyonlar ve variant coding (`0x2E`) **Mercedes backend imzalı kullanıcı/cihaz `ZenZefi` sertifikası** olmadan ECU tarafından reddedilir.
   - **Tek Meşru Yol:** Vergi levhalı servis hesabı üzerinden `b2bconnect.mercedes-benz.com` → **`XENTRY Pass Thru EU`** (~€180/yıl + ~€19 zaman kredisi) + tek-kutu DoIP J2534 VCI. *(Not: OBDeleven bile resmî destek sayfasında `2023+` Mercedes modellerini bu güvenlik duvarı nedeniyle destekleyemediğini açıkça beyan etmektedir.)*

### 4.2 BMW `Secure Coding 2.0` (`NCD 2.0` — `I-Level 21-03+` / `2021–2026+` G-LCI, I, U Serileri)
1. **Ne Değişti?**
   - Klasik F ve erken G serisi BMW'lerde `$12`'lık tek bir **`BMW ENET`** kablosu (veya DoIP J2534 VCI) ile `FDL / .ncd` parametreleri yerelde hesaplanıp `BDC` veya `MGU` ünitesine yazılabiliyordu.
   - `Secure Coding 2.0 (NCD 2.0)` ile birlikte kritik modüller (`BDC3/4`, `MGU/HU`, `DSC`, ADAS, U-serisi `BCP`) yazılacak `.ncd` kodlama dosyasının **aracın kendi VIN ve FA (Vehicle Order) listesine özel olarak BMW arka uç sunucusu tarafından kriptografik imzalanmasını** şart koşar. İmzasız yazma denemesi MAC/imza hatasıyla reddedilir (2024+ BMW'lerde OBDeleven One-Click Apps'in kapanma sebebi de budur).
2. **Kablo Karmaşası Olmadan Meşru Açma Yolu:**
   - **Fiziksel Kablo:** Sıfır karmaşa — **yalnızca tek `ENET` kablosu ($10–$15)** veya **tek-kutu J2534-2 + DoIP VCI (`Scanmatik 3` / `Topdon RLink`)** hem OpenLaunch TR (`hsfz.rs` / `doip.rs`) ile tam arıza okuma/canlı veri yapar hem de BMW OEM yazılımıyla çalışır!
   - **Resmî Yazma/Programlama:** [`aos.bmwgroup.com`](https://aos.bmwgroup.com) üzerinden **1 Saatlik (€9) veya 1 Günlük (€19) `ISTA` bileti** alındığında, ISTA BMW sunucusundan ilgili VIN için imzalı `NCD 2.0` paketlerini otomatik indirip modül değişimi, güncelleme ve resmî donanım aktivasyonlarını (`SFA`) tek kabloyla tamamlar.

---

## 5. Kablo Karmaşasını Bitiren 3 Somut Mimari Seçenek & OpenLaunch TR `0x29` Tasarımı

### 5.1 Üç Mimari Seçeneğin Fiyat + Kablo Sayısı + 2020–2026 Kapsam Karşılaştırması

| Kriter | **Seçenek 1: Tek Güçlü Profesyonel VCI Kutusu** *(Windows J2534-2 + OEM PassThru)* | **Seçenek 2: Mevcut Ekonomik Açık Kaynak Kit** *(Eldeki Set — $0 Ek Masraf)* | **Seçenek 3: Önerilen Akıllı Hibrit Mimari** *(OpenLaunch TR + Hedefli 2024+ Yetki)* |
|---|---|---|---|
| **Donanım Özeti** | **`Scanmatik 3`** (~€399–€510, *tam pin-mux altın standart*) **VEYA** **`Topdon RLink J2534`** (~$220–$299, *en iyi F/P OEM PassThru*) | **Eldeki:** `Vgate vLinker FS USB` + `MES A1–A6` + mevcut `Delphi DS150E` *(yalnızca araç gelirse `CANable 2.0 FD` $20)* | **Eldeki:** `vLinker FS USB` + `MES A1–A6` + `DS150E` + `CANable 2.0 FD` ($20) + `ENET` ($12) **+** (2024+ VAG kodlama lazımsa) **`OBDeleven 3 PRO`** |
| **Çöpe Attığı / Gereksiz Kıldığı Kablolar** | **`Scanmatik 3` seçilirse 8 kabloyu tek kutuya indirir:** `vLinker FS` + `MES A1–A6` (6 kablo) + `CANable 2.0 FD` + `vLinker MC+` (SW-CAN) + `BMW ENET/DoIP` → **Sadece 1 kutu + 1 OBD2 kablo!** | Hiçbir şeyi çöpe atmaz; eldeki satın alınmış kabloları %100 değerlendirir, gereksiz yeni alımı durdurur. | Günlük teşhiste 1 USB kablo (`vLinker FS`); VAG 2020–2026 kablosuz cep dongle'ı (`OBDeleven 3`); yalnızca Fiat eski modülde `A1–A6` takılır. |
| **Yine de Ayrı Kalacak Fiziksel İstisnalar** | 2018–2024 `FCA 12+8` ($20) & 2019–2023 `Renault 16+32` ($40) *(eğer paralı OEM bulut bileti açılmayacaksa)* + `<2004` VAG `KWP1281` için `$15` `FTDI KKL` | `FCA 12+8` ($20), `Renault 16+32` ($40), `<2004` KWP1281 için eldeki `DS150E` (veya `$15` `FTDI KKL`) | `FCA 12+8` ($20) ve `Renault 16+32` ($40) — yalnızca kapıya yazma/silme yapılacak araç geldiğinde alınır. |
| **OpenLaunch TR Uyumu** | ✅ **Windows üzerinde doğrudan:** `j2534.rs` (`J2534-2` `PassThruIoctl` + `J1962_PINS` + `CAN-FD` eklentisiyle) + `doip.rs`/`hsfz.rs` (`USB-NDIS`). *(Saf Linux'ta yerel sürücü yok; Windows veya Win VM gerekir.)* | ✅ **Linux + Windows %100 Doğrudan Açık Protokol:** `serial.rs`, `elm327.rs`, `socketcan.rs`, `slcan.rs`, `kline_hal.rs`. | ✅ **Linux + Windows %100 Doğrudan Açık Protokol** + kriptografik duvarlı 2024+ VAG'da resmî bulut tamamlayıcısı. |
| **2020–2026 Yeni Araç & Resmî OEM Yazılım Uyumu** | ✅ **TAM:** Aynı kutuyla `Toyota GTS+` (€7/gün), `BMW ISTA` (€9/saat), `Ford FDRS` (€18/bilet), `VW ODIS-S`, `MB Xentry`, `PSA DiagBox` doğrudan çalışır! | ❌ OEM PassThru yazılımları (`ODIS`, `Xentry`, `FDRS`, `ISTA`, `GTS+`) `vLinker FS` ile **çalışmaz**. | VAG `SFD1 + SFD2` → `OBDeleven 3 PRO` ile çözülür; BMW okuma `ENET` ile çözülür; OEM flaşlama gerekirse ileride `Topdon RLink` eklenir. |
| **Toplam Bütçe** | **`Topdon RLink`:** ~$240–$299<br>**`Scanmatik 3`:** ~€399–€510<br>*(+ ihtiyaç anında €7–€35 OEM günlük bilet)* | **Bugün ek: $0** *(İleride araç geldikçe $20–$80 modüler ek)* | **Temel açık ekler:** ~$30–$35 (`CANable FD` + `ENET`)<br>**VAG SFD1/SFD2 eklentisi (isteğe bağlı):** ~€140–€160 (`OBDeleven 3` + 1 yıl `PRO`) |

### 5.2 Hangi Seçeneği Kim Seçmeli? (Net Karar Kuralı)

1. **"Linux + Windows'ta eldeki kiti hiç masraf yapmadan kullanayım, şimdilik 2024+ OEM flaşlama yapmıyorum" diyorsan → `Seçenek 2`:**
   - Elindeki **`vLinker FS USB` + `MES A1–A6` + `DS150E`** setini koru, şu an **0 TL** harca. GM SW-CAN ve `<2004` VAG KWP1281 işlerini elindeki `DS150E` zaten görüyor.
2. **"2020–2026 VAG (`SFD1 + SFD2`) araçlarda kabloyla uğraşmadan meşru gizli özellik / servis / adaptasyon da açayım, OpenLaunch TR de tüm açık protokolleri okusun" diyorsan → `Seçenek 3 (Hibrit)`:**
   - OpenLaunch TR ana kitinin yanına yalnızca VAG grubu için resmi lisanslı **`OBDeleven 3 + PRO plan`** eklemek, kurumsal vergi levhası ve binlerce euroluk atölye aboneliği gerektirmeden bireysel kullanıcının `SFD1` ve `SFD2` kilidini yasal yoldan aşabildiği en ekonomik kombinasyondur.
3. **"Ben kablo salatasından tamamen kurtulmak istiyorum; Windows laptopumdan tek bir profesyonel kutuyla hem OpenLaunch TR'yi süreyim hem de gerektiğinde €7'ya Toyota GTS+, €9'ya BMW ISTA, €18'ya Ford FDRS, ODIS-S ve Xentry PassThru açıp 2020–2026 her araca fabrika seviyesinde gireyim" diyorsan → `Seçenek 1`:**
   - Bütçe **~$240–$299** ise **`Topdon RLink J2534`** (saf OEM PassThru F/P şampiyonu);
   - Bütçe **~€400–€500** ise **`Scanmatik 3`** (hem tüm OEM yazılımları hem de OpenLaunch TR `j2534.rs` 64-bit `J1962_PINS` pin-mux ile `MES A1–A6` + `SW-CAN` + `CAN-FD` + `DoIP`'i tek kutuda birleştiren en eksiksiz mühendislik donanımı).

---

### 5.3 OpenLaunch TR İçin Gelecek WP Tasarımı: `J2534-2` Genişletmesi & Takılabilir `SecurityUnlockProvider` (`ISO 14229-1:2020 0x29`)

Kullanıcının *"Sadece 'kapalı/olmaz' deme, 2020–2026 araçlara meşru yoldan nasıl bakacağımızın tam mimarisini kur"* talebi doğrultusunda, OpenLaunch TR çekirdeğine (`crates/openlaunch-core/`) gelecek iş paketinde (`WP30+`) hiçbir güvenlik kilidini gevşetmeden eklenecek 2 temiz yazılım katmanı:

#### A. `crates/openlaunch-core/src/j2534.rs` → `SAE J2534-2` + `CAN-FD` + `64/32-bit` Genişletmesi
1. **`PassThruIoctl` FFI Çözümlemesi:** `WinFns` içine `PassThruIoctl(channel_id, ioctl_id, input, output)` eklenecek (`GET_CONFIG = 0x01`, `SET_CONFIG = 0x02`, `READ_VBATT = 0x03`, `FIVE_BAUD_INIT = 0x04`, `FAST_INIT = 0x05`).
2. **Standart Pin-Mux (`J1962_PINS = 0x00008001`):** `CAN_PS (0x8004)`, `ISO15765_PS (0x8005)`, `ISO9141_PS (0x8002)`, `ISO14230_PS (0x8003)` ve `SW_CAN_PS (0x8008)` kanallarıyla `brands.rs` içindeki araç profiline göre (`HS-CAN 6/14`, `MS-CAN 3/11`, `Fiat B-CAN 1/9 50 kbps`, `GM SW-CAN Pin 1 33.3 kbps`, `Fiat K-Line Pin 1/3/7/9/12/13`) otomatik pin anahtarlama yapılacak.
3. **`CAN-FD` Desteği:** `FD_CAN_PS` / `FD_ISO15765_PS` + `FD_CAN_DATA_PHASE_RATE (0x0000805C)` (`2_000_000` / `5_000_000` bps) ve `PASSTHRU_MSG` 64-byte CAN-FD payload + `READ_VBATT` ile gerçek KOEO akü voltajı doğrulaması.
4. **Windows Registry Otomatik Keşif (`HKLM\SOFTWARE\PassThruSupport.04.04` & `05.00` + `WOW6432Node`):** Bilgisayara takılı `Scanmatik 3`, `Topdon RLink`, `Autel MaxiVCI` vb. cihazları otomatik listeleyip 32-bit/64-bit DLL uyumunu kontrol edecek.

#### B. `crates/openlaunch-core/src/sfd.rs` & `uds.rs` → Takılabilir `SecurityUnlockProvider` (`ISO 14229-1:2020 0x29` + `SFD1/SFD2`)
Mevcut [`sfd.rs`](file:///home/kemal/Desktop/openlaunch-tr/crates/openlaunch-core/src/sfd.rs) halihazırda `--mode real` (`SafetyMode::RealReadOnly`) altında zararsız `0x29 0x08` (`authenticationConfiguration`) yetenek sorgusuna izin veriyor ve diğer tüm yazma/yetki alt fonksiyonlarını fail-closed kilitli tutuyor. Bunun üzerine eklenecek **meşru, anahtarsız (zero-piracy) sağlayıcı mimarisi**:

```text
┌──────────────────────────────────────────────────────────────────────────┐
│ 1. SALT-OKUNUR KEŞİF (--mode real / RealReadOnly — %100 Güvenli & Açık)  │
│  • 0x22 F1 90 (VIN) + 0x22 F1 9E (ASAM/ODX ID -> "UNECE" = SFD2 tespiti) │
│  • 0x29 0x08 (authenticationConfiguration -> APCE PKI vs ACR tespiti)    │
│  • Gateway 19 IDE13754 (Kaput açık mı / Diagnostic Firewall aktif mi?)   │
│  • 0x19 02 AF/FF (Tüm DTC + Freeze-Frame okuma) + 0x22 Canlı Veri        │
└───────────────────────────────────┬──────────────────────────────────────┘
                                    │ Yalnızca kullanıcı açıkça --allow-write
                                    │ verdiyse + KOEO (>=11.8V, 0 RPM) + VIN Backup
                                    ▼
┌──────────────────────────────────────────────────────────────────────────┐
│ 2. TAKILABİLİR `SecurityUnlockProvider` TRAIT (RealWrite Zorunlu)        │
│                                                                          │
│  enum UnlockMechanism {                                                  │
│      OdxSfd1Routine { challenge_rid: u16, unlock_rid: u16 },             │
│      OdxSfd2PayloadSigned { unlock_rid: u16, target_did: u16,            │
│                             payload_sha256: [u8; 32] },                  │
│      Iso14229Service29Apce, // 29 01/02 Cert -> 29 03 proofOfOwnership   │
│      Iso14229Service29Acr,  // 29 05 Challenge -> 29 06/07 Proof         │
│  }                                                                       │
│                                                                          │
│  Üç Meşru Sağlayıcı Adaptörü (Sıfır Gömülü Korsan Anahtar!):             │
│   (a) ManualBundleProvider: Challenge + (SFD2 ise hedef DID payload      │
│       özetini) JSON olarak dışa aktarır; kullanıcının yetkili portaldan  │
│       aldığı imzalı token dosyasını (--token-file) doğrular ve iletir.   │
│   (b) AuthorizedWebhookProvider: SERMI / kurumsal yetkili atölyenin      │
│       kendi mTLS/HTTPS imzalama servisine (HSM bridge) JSON challenge    │
│       gönderip imzalı CVC/0x29 yanıtını alır (sessions/*.jsonl audit).   │
│   (c) OemPassthruHandoff: ZenZefi / NCD 2.0 / kapalı OEM kilitlerinde    │
│       kilidi teşhis raporunda net gösterir ve aynı J2534-2 VCI üzerinde  │
│       ilgili resmî OEM PassThru aracını (ISTA/Xentry/ODIS/GTS+) önerir.  │
└──────────────────────────────────────────────────────────────────────────┘
```

- **Güvenlik Garantisi:** `--mode real` ve MCP sunucusu altında hiçbir `0x29 0x01..0x07` veya `0x31` kilit açma çağrısı çalışmaz; ECU HSM imza doğrulaması sırasında dönen `NRC 0x78 (ResponsePending)` bekleme pencereleri ve `DoIP` / çok-çerçeveli `ISO-TP` (4095+ byte sertifika yükleri) kayıpsız yönetilir; tüm ham çerçeveler `sessions/<tarih>_<vin>.jsonl` içine kaydedilir (`vehicle_verified: false`).

---

## 6. Doğrulanmış Kaynaklar ve Negatif / HTTP 403 Kayıt Defteri (2026-12-27)

### 6.1 Doğrulanmış Birincil Kaynaklar
- **OBDeleven Resmî Destek (11 Eylül 2026 — VAG SFD2 Onayı, BMW 2024+ ve Mercedes 2023+ Kısıtları):** `https://support.obdeleven.com/en/articles/9187989-does-obdeleven-work-with-vag-bmw-and-mercedes-vehicles-manufactured-from-2023-2024`
- **OBDeleven Resmî Destek (18 Ağustos 2025 — SFD Otomatik Kilit Açma, 2FA ve VW AG Kimlik Şartı):** `https://support.obdeleven.com/en/articles/5685824-how-to-unlock-sfd-protected-control-units`
- **OBDeleven Türkiye Resmî Distribütör Duyurusu (14 Eylül 2026 — `"SFD2 unlock is confirmed"`):** `https://www.obdeleven.tr/obdeleven-sfd2-destegi-sfd2-unlock/`
- **OBDeleven Türkiye Resmî SFD2 Erişim Rehberi (17 Aralık 2026 — Canlı SFD2 Yetkilendirme Akışı, One-Click Apps vs Manuel Kodlama Sınırları):** `https://www.obdeleven.tr/sfd2-erisim-rehberi/`
- **Ross-Tech Wiki & VCDS SFD-Online / Offline Rehberleri:** `https://wiki.ross-tech.com/wiki/index.php/SFD`, `https://www.ross-tech.com/vcds/tour/sfd.php`, `https://www.ross-tech.com/vcds/tour/sfd-online.php`
- **VCTool Resmî SFD / SFD2 Dokümantasyonu (`SFD Manager` & `SFD2 Writer`):** `https://vctool.app/sfd/`
- **Bağımsız SFD / SFD2 Kriptografik İnceleme (Aralık 2026):** `https://conditionsnotcorrect.com/#authentication-required--04-sfd-and-sfd2`
- **Scanmatik 3 Resmî Donanım & J2534-2 / RP1210 / D-PDU Dokümantasyonu:** `https://scanmatik.pro/en/support/`
- **Topdon RLink J2534 Resmî Ürün & OEM Uyumluluk Sayfası:** `https://www.topdon.com` / `https://topdonshop.eu`
- **MultiECUScan Resmî Donanım (`vLinker MS`, `CANtieCAR`, `A1–A6`) ve SGW Sayfası:** `https://www.multiecuscan.net/SupportedVehiclesList.aspx`
- **AlfaOBD Resmî Destek & SGW Bilgisi:** `https://www.alfaobd.com`
- **AutoAuth Resmî Portalı:** `https://autoauth.com`
- **AB Euro 5/6 RMI Resmî OEM Portalları:**
  - Volkswagen Group DataHub (erWin yeni merkezi, 16 Aralık 2026+): `https://erwin.vwgroup-datahub.com`
  - Toyota Europe (`GTS+` €7/gün): `https://www.toyota-tech.eu`
  - BMW Group AOS (`AIR` €5/saat, `ISTA` €9/saat – €19/gün): `https://aos.bmwgroup.com`
  - Ford Europe (`FDRS` / `IDS` ~€18.38): `https://www.fordserviceinfo.com`
  - Stellantis PSA Service Box (`DiagBox` ~€9.50/saat RMI, ~€45.80–€47.60 7-günlük VIN token): `https://public.servicebox.peugeot.com`
  - Stellantis FCA Technical Information (`wiTECH 2.0` EU): `https://www.technicalinformation.fiat.com`
  - Renault ASOS (`CLIP` / `ADT` + `RNET` token): `https://asos.renault.com`
  - Mercedes-Benz B2B Connect (`XENTRY Pass Thru EU` + `ZenZefi`): `https://b2bconnect.mercedes-benz.com`
  - Hyundai Europe GSW: `https://service.hyundai-motor.com`

### 6.2 Negatif / Kısıtlı / HTTP 403 Kayıtları (Tekrar Denenmeyecekler)
| URL / Kaynak | Durum | Açıklama |
|---|---|---|
| `https://obdeleven.com/what-is-sfd2-unlock` | `HTTP 403 Forbidden` (bot koruması) | Kural gereği hiçbir şekilde bypass edilmedi; aynı içeriğin resmî `support.obdeleven.com` (`HTTP 200`) ve resmî Türkiye distribütörü `obdeleven.tr` (`HTTP 200`) karşılıkları üzerinden doğrulandı. |
| `AutoAuth` halka açık 3. parti/açık kaynak API'si | **Mevcut Değil (`Kapalı Ticari Ortaklık`)** | Yalnızca kurumsal sözleşmeli ticari cihaz seri numaralarını kabul eder; `OpenLaunch TR`, `AlfaOBD` ve `MultiECUScan`'e API vermez. |
| Standart `SAE J2534` `ISO9141` üzerinden `<2004` VAG `KWP1281` | **Protokol Uyumsuzluğu** | J2534 `FIVE_BAUD_INIT` standart ISO 9141-2/KWP2000 çerçevesi bekler; VAG `KWP1281` ters-bayt (`~byte`) blok el sıkışması için ham seri KKL (`FTDI FT232RL`) veya VAG D-PDU/DS150E gerekir. |
| Offline / ücretsiz `SFD1`, `SFD2`, `ZenZefi`, `BMW NCD 2.0` keygen | **Matematiksel Olarak İmkânsız / Kapsam Dışı** | Tümü ECU HSM içine gömülü OEM açık anahtarına karşı asimetrik PKI imzası doğrular; yalnızca resmî OEM arka uç sunucuları (veya OBDeleven gibi resmî OEM lisanslı bulut ortakları) geçerli imza üretebilir. |
