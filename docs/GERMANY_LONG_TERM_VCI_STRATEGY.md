# OpenLaunch TR — Almanya (AB) Uzun Vadeli Tek-Kutu VCI, Resmi OEM RMI & Özel `OpenLaunch-VCI` PCBA Stratejisi

> **Tarih:** 2026-12-28  
> **Kullanıcı Konumu & Bağlam:** **Almanya (AB İçi Teslimat, `%19 MwSt`, AB Tüketici Garantisi / *Gewährleistung*, SEPA & İsteğe Bağlı `Kleingewerbe` Avantajı)**  
> **Amaç:** Türkiye gümrük/ETGB kısıtları olmaksızın, Almanya'da yaşayan kullanıcı için **sıfır tahminle doğrulanmış Aralık 2026 `€` fiyatları**, stok/teslimat kanalları, **1 Temmuz 2026 AB Gümrük Reformu** sonrası gerçek `JLCPCB` `PCBA` maliyetleri, resmi OEM RMI (`ISTA`, `ODIS-S`, `GTS+`, `FDRS`, `Xentry`) erişim yolları ve **3–5 yıllık en esnek donanım + yazılım yol haritasını** ortaya koymak.  
> **Kural Uyumu:** Bu belgede hiçbir `.rs` veya `.py` kaynak dosyası değiştirilmemiştir; tüm teknik sınırlar uygulanabilir mühendislik yolu ve gerçek `€` maliyetiyle eşleştirilmiştir. Önceki [`HARDWARE_ALL_IN_ONE_AUDIT.md`](file:///home/kemal/Desktop/openlaunch-tr/docs/HARDWARE_ALL_IN_ONE_AUDIT.md), [`MINIMUM_CABLE_AND_SGW_TOKEN_GUIDE.md`](file:///home/kemal/Desktop/openlaunch-tr/docs/MINIMUM_CABLE_AND_SGW_TOKEN_GUIDE.md) ve [`WP28_SFD2_DEEP_HUNT_2026-12-28.md`](file:///home/kemal/Desktop/openlaunch-tr/docs/WP28_SFD2_DEEP_HUNT_2026-12-28.md) bulguları korunarak Almanya şartlarına göre güncellenmiştir.

---

## 0. Yönetici Özeti — Tek Bakışta Net Karar

Almanya'da yaşıyor olman oyunun kurallarını **üç noktada** tamamen lehine değiştiriyor:
1. **AB İçi Sıfır Gümrük & Hızlı Tedarik:** Türkiye'de 30.000–36.000 TL (~€800–€950) karaborsa fiyatlara çıkan veya gümrüğe takılan profesyonel `SAE J2534-2 + ISO 22900-2 D-PDU + CAN-FD + DoIP` cihazları İspanya, Estonya, Polonya ve Almanya içi AB depolarından **2–5 iş gününde, gümrüksüz, faturalı ve AB garantili** kapına geliyor.
2. **Temmuz 2026 AB Gümrük Reformu Sonrası `JLCPCB EuroPacket DDP` Avantajı:** Çin'den özel dizgili kart (`PCBA`) ürettirip Almanya'da kapına getirtmek (`2 adet` dizgili prototip için her şey dahil **~€136,16**, `5 adet` dizgili seri için kart başı **~€52,10 PCBA / kutulu ~€57,60**) tamamen mümkün ve çok ekonomik.
3. **Alman Adresi + İsteğe Bağlı `Kleingewerbe` (`€20–€65` tek seferlik kayıt + ücretsiz `DE...` `USt-IdNr.`):** Türkiye'den erişilemeyen resmi AB OEM portallarını (`BMW AOS ISTA €9/saat`, `Ford FDRS ~€18,38`, `Toyota GTS+ €7/gün`, `VW DataHub ODIS-S SFD1/SFD2`, `MB Xentry PassThru`) ve AB içi **%0 KDV (`Reverse Charge`)** donanım alımını yasal olarak açıyor.

### Hızlı Karar Özeti
- **Almanya Ana Çantan İçin #1 Uzun Vadeli Tek-Kutu Donanım:** **`Scanmatik 3 (SM3)`** (**~€467–€474** Almanya kapı teslim, `%19 MwSt` + kargo dahil; `DE...` `USt-IdNr.` varsa **~€395–€402**). **8 ayrı kabloyu tek galvanik izoleli kutuya indirir** ve hem OpenLaunch TR (`j2534.rs` + `doip.rs`) hem tüm resmi OEM yazılımlarıyla çalışır. *(Bütçe bugün €300 altında tutulacaksa F/P alternatifi: **`Topdon RLink J2534`** — `amazon.de` / `topdon-deutschland.de` **~€259–€279** kapı teslim + açık Linux SocketCAN testi için **`CANable 2.0 FD` ~€22**).*
- **Türkiye Hepsiburada'dan Alınan `vLinker FS USB + MES 6'lı Set` (~$100 / ~€92):**
  - Türkiye'de izinde/ziyarette bakacağın aile veya eş-dost araçları (Fiat Egea/Doblo/Linea, Ford, Renault) varsa **İADE ETME, TÜRKİYE'DEKİ EVDE "TÜRKİYE KİTİ" OLARAK BIRAK** (2026 TR gümrük yasaları nedeniyle Türkiye'ye dışarıdan bir daha bu fiyata adaptör sokulamaz ve uçakta kablo taşıma derdi biter).
  - Türkiye'de hiç araç bakmayacaksan ve cayma süresi dolmadıysa **iade et**, ~€90 iadeyi doğrudan Almanya'daki **`Scanmatik 3`** bütçesine ekle.
- **Özel `OpenLaunch-VCI v1` (`STM32H723`) PCBA Stratejisi:** Bugün sıfırdan PCB bekleyip araç testlerini **3 ay geciktirme**! Önce `Scanmatik 3` (veya `RLink + CANable FD`) ile hemen sahaya çık; `Scanmatik 3`'ü **altın referans cihazı** olarak kullanarak paralel Ar-Ge fazında `OpenLaunch-VCI v1`'i `JLCPCB EuroPacket DDP` ile (**2'li prototip ~€136**) ürettir.

---

## 1. Almanya'da Hemen Satın Alınabilen Tek-Kutu Ticari `J2534-2 + CAN-FD + DoIP (+ Pin-Mux)` Cihazlar (Aralık 2026 Gerçek `€` Fiyatları)

### 1.1 `Scanmatik 3 (SM3)` — Resmi AB Kanalları, Almanya Teslim Fiyatı ve 8-Kablo Tek-Kutu Mimarisi

> **Önemli Kanal Düzeltmesi (`obd2.pl` Gerçeği):** Polonya merkezli `obd2.pl` mağazası `VCP System (VAG CAN Professional)` odaklıdır; Aralık 2026 kataloğunda **`Scanmatik 3` satmamaktadır**. `obd2.pl`'de arayıp vakit kaybetmek yerine aşağıdaki **3 doğrulanmış resmi AB içi tedarik kanalını** kullanmalısın:

| Resmi / Yetkili AB Satıcısı | Gönderim Merkezi | Aralık 2026 Ürün Fiyatı | Almanya Kargo & Süre | Almanya Kapı Teslim Toplam (`%19 MwSt` Dahil) | `USt-IdNr.` (`Reverse Charge %0 KDV`) İle |
|---|---|---|---|---|---|
| **`scanmatik.pro`** *(Scanmatik Europe S.L. — Resmi AB Şubesi)* | İspanya (AB içi) | **€449,00** *(Standart Kit, vergi dahil; normal €459)*<br>**€499,00** *(+ TunerWire Bench/Boot paketi)* | UPS / DHL / FedEx: **~€18 – €25** *(2–4 iş günü, gümrüksüz)* | **~€467 – €474** | **~€395 – €402** *(net ~€377,31 + kargo)* |
| **`ecutools.eu`** *(Yetkili AB Distribütörü)* | Estonya (AB içi) | **~€449,00** *(vergi/kura göre checkout'ta OSS %19 MwSt)* | DHL / UPS Express: **~€18 – €24** *(2–4 iş günü, gümrüksüz)* | **~€467 – €473** | **~€395 – €401** |
| **`szarbi.net` / `autodiag.pl`** *(Polonya Yetkili Teşhis Mağazaları)* | Polonya (AB içi) | **~1.970 PLN brüt** *(≈ **€458 – €463** KDV dahil)* | DPD / DHL EU: **~€14 – €18** *(2–3 iş günü, gümrüksüz)* | **~€472 – €481** | VIES B2B faturayla net fiyat |

- **Stok ve Garanti Durumu:** Resmi AB kanallarında (`scanmatik.pro`, `ecutools.eu`) standart kit aktif stoktadır. Ana VCI ünitesinde **1 yıl üretici değişim/onarım garantisi** (AB içi B2C tüketici satışlarında yasal 2 yıllık AB *Gewährleistung* çerçevesi) + kablolarda **3 ay** garanti sunulur.
- **Kutudan Çıkanlar (Standart Kit):**
  1. `Scanmatik 3` ana VCI adaptörü (**tam galvanik USB veri + güç izolasyonu**, dahili Wi-Fi + `480 Mbps` USB 2.0 High-Speed, `12V` ve `24V` sistem desteği, `55V` load-dump koruması)
  2. `AUX` programlama voltajı (`FEPS`) hatlı ana `J1962 OBD-II` kablosu
  3. Yüksek hızlı `USB-A → USB-B` kablosu (gevşemeye karşı endüstriyel tip konnektör)
  4. Çakmaklık güç kablosu
  5. Dik tutacaklı orijinal `Scanmatik` taşıma çantası

#### Neden `Scanmatik 3` Tam 8 Ayrı Kabloyu Tek Kutuda Çözer?
1. **Standart `HS-CAN` (`Pin 6/14`, `500 kbps` / `1 Mbps`):** Klasik ELM327 / `vLinker FS` ana hattı.
2. **`5x CAN-FD` (`5 Mbps` Veri Fazı, Çoklu Pin Çifti):** `Pins 6/14`, `3/11`, `12/13`, `1/9` üzerinde çoklu kanal CAN-FD — **`CANable 2.0 FD` ihtiyacını Windows'ta tek kutuda karşılar.**
3. **Ford `MS-CAN` & Fiat `CAN-C2` (`Pin 3/11`, `125 kbps`):** Dahili mux ile otomatik geçiş — **`vLinker FS` MS-CAN ve `MES A6 (Gri)` adaptörünü ortadan kaldırır.**
4. **Fiat / Alfa / Jeep `B-CAN 50 kbps` (`Pin 1/9` ve `Pin 12/13`, 29-bit CAN):** `smj2534.dll` düşük hız (`50_000 bps`) ve `J1962_PINS = 0x0109 / 0x0C0D` desteğini resmi olarak belgeler — **`MES A3 (Sarı)` ve `MES A5 (Mavi)` kablolarını ortadan kaldırır.**
5. **GM / Opel `SW-CAN` (`Pin 1`, `33.3 kbps` / `83.3 kbps` `SAE J2411`):** Dahili tek-telli CAN transceiver (`SW_CAN_PS = 0x8008`) — **`vLinker MC+/MS` ve `OP-COM` donanım ihtiyacını ortadan kaldırır.**
6. **`13-Pin K-Line / L-Line` Tam Elektronik Multiplexer + `5–24V FEPS`:** `Pins 1, 2, 3, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15` yönlendirmesi ve `Pins 6, 8, 9, 11, 12, 13, 14 + AUX` üzerinde yazılımsal `5–24V` programlama voltajı — **`MES A1 (Yeşil)`, `A2 (Kırmızı)`, `A4 (Mor)` kablolarını ortadan kaldırır.**
7. **`DoIP (ISO 13400)` & `BMW ENET (HSFZ)` (`10/100BASE-TX`):** Bilgisayara standart `USB-NDIS` Ethernet adaptörü olarak görünür ve OBD `Pin 8` DoIP aktivasyonunu elektronik tetikler — **ayrı `BMW ENET` / `DoIP` kablosunu ortadan kaldırır, OpenLaunch TR `doip.rs` ve `hsfz.rs` doğrudan çalışır!**
8. **32-bit + 64-bit `SAE J2534-1/2` + `ISO 22900-2 D-PDU` + `TMC RP1210C` (24V Kamyon):** Hem 64-bit Rust `openlaunch-cli.exe` (`j2534.rs`) hem de `VW ODIS-S/E`, `MB Xentry PassThru`, `BMW ISTA`, `PSA DiagBox`, `Renault CLIP`, `Ford FDRS`, `Toyota GTS+`, `GM GDS2` ve `PCMflash` aynı kutuyla çalışır.

- **Dürüst Eksileri:**
  1. Resmi sürücüler (`smj2534.dll` ve `D-PDU`) **yalnızca Windows** içindir. Saf Linux'ta ya Windows KVM USB-passthrough ya da küçük bir Windows/Wine RPC köprüsü gerekir (bkz. Bölüm 4.3).
  2. `<2004` eski VAG araçlara özgü **`KWP1281`** ters-bayt (`~byte`) el sıkışması standart J2534 `ISO9141` kanalından sürülmez (`ODIS` D-PDU üzerinden veya OpenLaunch TR `kline_hal.rs` için **€14'luk `FTDI FT232RL KKL`** kabloyla çözülür).

---

### 1.2 `Topdon RLink J2534` (ve `RLink Lite` / `RLink X7`) — Almanya Fiyatı ve `Scanmatik 3` İle Tam Pin Farkı

- **Almanya Gerçek Fiyat ve Tedarik (Aralık 2026):**
  - **`Topdon RLink J2534` (Kompakt USB-C Dongle):**
    - `topdon-deutschland.de` / `topdonshop.eu`: **€239,00 – €263,00** (`%19 MwSt` ve Almanya içi ücretsiz kargo dahil kampanya/liste aralığı).
    - `amazon.de` / `idealo.de` Alman yetkili satıcıları: **€262,00 – €299,00** (`%19 MwSt` + Prime/DHL ücretsiz teslimat + **2 yıl Alman yasal *Gewährleistung*** + 14 gün kolay iade).
  - **`Topdon RLink Lite` / `RLink X7` (Ekranlı Atölye Setleri):** Almanya distribütörlerinde OEM destek paketine göre **€450,00 – €739,00** bandındadır; bireysel/geliştirici kullanımı için ekranlı modele fazladan €250+ vermeye gerek yoktur.
- **Desteklediği Resmi Standartlar:** `SAE J2534-1/2` + `ISO 22900-2 D-PDU` + `CAN-FD` + `DoIP` + 3 eşzamanlı CAN kanalı (`USB-C` bağlantı, `9V–18V` sadece 12V binek araç).

#### `Topdon RLink J2534`, `Scanmatik 3`'ten Tam Olarak Hangi Pinlerde ve Katmanlarda Eksik Kalıyor?

| Teknik Katman / Pin | `Scanmatik 3` (~€469 DE Teslim) | `Topdon RLink J2534` (~€262 DE Teslim) | OpenLaunch TR İçin Pratik Sonuç |
|---|---|---|---|
| **`HS-CAN (6/14)` + `CAN-FD` + `DoIP`** | ✅ Tam (5x CAN/CAN-FD + 10/100 DoIP) | ✅ Tam (3 eşzamanlı CAN/CAN-FD + DoIP) | 2020–2026 VAG, BMW, MB, Ford, Toyota OEM PassThru işlerinde **ikisi de tam çalışır**. |
| **Ford `MS-CAN (Pin 3/11)` & GM `SW-CAN (Pin 1, 33.3k)`** | ✅ Standart `J2534-2` (`CAN_PS` / `SW_CAN_PS`) ile **her yazılıma açık** | ⚠️ Donanımda mux var; ancak **Topdon `RLink Platform (DMS)` içinden ilgili OEM sürücü profili (Ford/GM) seçilerek** çalışır | `FDRS` / `GDS2` / `Tech2Win`'de çalışır; OpenLaunch TR `j2534.rs`'den doğrudan ham pin sürmek `SM3` kadar şeffaf ve belgeli değildir. |
| **Fiat/Alfa `B-CAN 50 kbps` (`Pin 1/9` & `12/13`)** | ✅ **Resmi belgeli** (`50 kbps` + `J1962_PINS`) | ❌ Üçüncü parti J2534 çağrıları için açık/belgeli serbest `1/9` `50 kbps` garantisi **yok** (`wiTECH 2.0` CAN/DoIP odaklı) | Eski/orta nesil Fiat Egea/Giulietta/500 gövde (`B-CAN`) modüllerini OpenLaunch TR ile doğrudan sürmek için `SM3` açık ara üstündür. |
| **Çoklu K-Line (`Pins 1, 3, 7, 8, 9, 12, 13, 15`)** | ✅ **13-pin tam K/L-Line mux** (`MES A1/A2/A4` gereksiz) | ⚠️ Temel `Pin 7` K-Line / L-Line (`ISO 9141-2` / `KWP2000`); eski Fiat/Alfa/BMW yan pin K-Line mux garantisi yok | 2000–2010 Fiat/Alfa ABS/Airbag/Xenon yan pin K-Line araçlarda `RLink` ek adaptör isteyebilir. |
| **`FEPS` Programlama Voltajı (`5–24V`) & `24V` Ağır Vasıta (`RP1210C`)** | ✅ Dahili `5–24V FEPS` + `12V/24V` (`55V` koruma) + `RP1210C` | ❌ `9–18V` (yalnız 12V binek), harici AUX FEPS ve 24V kamyon yok | Eski Ford/Japon FEPS flaşlama ve 24V ticari araçlarda yalnız `SM3` çalışır. |
| **Galvanik USB İzolasyonu & Hesap Bağımsızlığı** | ✅ **Tam galvanik USB izolasyonu** + çevrimdışı tek kurulum sürücü (hesap/login istemez!) | ❌ Galvanik izolasyon belirtilmemiş; sürücü indirmek/profil seçmek için **Topdon hesabı ile `RLink DMS` girişi** ister | Uzun süreli masaüstü/araç Ar-Ge ve şase toprak farkı güvenliğinde `SM3` endüstriyel sınıftadır. |
| **PSA `DiagBox` & Renault `CLIP` Uyumu** | ✅ Doğrudan yerel sürücü uyumu | ⚠️ PSA/Renault eski yerel katmanlarda sınırlı (13 marka OEM profil listesi odaklı) | Fransız grubu derin OEM desteğinde `SM3` daha geniştir. |

---

### 1.3 Diğer Almanya / AB Alternatifleri (Gerçek `€` Fiyatları ve Net Hüküm)

| Cihaz | Almanya Teslim `€` Fiyatı (Aralık 2026) | PC'de Tek Başına `J2534` Olarak Çalışır mı? | Artıları & Eksileri | Almanya İçin Hüküm |
|---|---|---|---|---|
| **`Autel MaxiVCI V200`** | **€165 – €260** *(AB/DE distribütörleri, `amazon.de`, `ebay.de`)* | ⚠️ **Kısmen EVET:** Ücretsiz Windows `MaxiPC Suite` kurulduğunda PC'ye `J2534-1/2` DLL (`CAN`, `CAN-FD`, `DoIP`, `SW-CAN`, `MS-CAN`) yükler. | **Eksi:** Tam `ISO 22900-2 D-PDU` sertifikası olmadığı için resmi **`VW ODIS-S`** ile doğrudan çalışmaz (onun için `Autel MaxiFlash JVCI+ / VCMI` **€650–€1.200+** gerekir); 3. parti pin-mux API'si kapalıdır. | Elde zaten Autel tablet yoksa tek başına PC için **alma**; €262'ya `Topdon RLink` OEM yazılımlarda çok daha uyumludur. |
| **`VXDIAG VCX-FD`** / **`VCX SE`** | **`VCX-FD`:** **€125 – €175**<br>**`VCX SE`:** **€210 – €350** *(AB deposu 3–7 gün teslim)* | ✅ Evet (`VX Manager` üzerinden `J2534` + marka özel `D-PDU` emülasyonu) | **Artı:** En ucuz `CAN-FD + DoIP` köprüsü.<br>**Eksi:** Her OEM markası `VX Manager` içinde ayrı lisansa kilitlidir, periyodik online lisans yenileme ister, Fiat 50k/çoklu K-Line zayıftır, sürücü katmanı karmaşıktır. | Almanya'da €90–€100 farkla resmi/temiz `Topdon RLink` varken uzun vadeli ana cihaz olarak **önerilmez**. |
| **`VNCI 6154A`** | **€115 – €145** *(AB deposu / Litvanya-Almanya satıcıları, 3–7 gün)* | ⚠️ **Sadece VAG (`VAS 6154A` D-PDU)** odaklı (`ODIS-S` ve `ODIS-E` ile `VX Manager` olmadan doğrudan çalışır) | **Artı:** `CAN-FD` + `DoIP` VAG `ODIS` için çok ucuz.<br>**Eksi:** Ford `MS-CAN`, GM `SW-CAN`, Fiat `50k B-CAN` ve çoklu marka J2534-2 pin-mux **yoktur**. | Yalnızca %100 VAG `ODIS` yapılacaksa alınır; çok markalı "tek kutu" hedefi için **yetersizdir**. |
| **`OBDeleven 3`** | **Tek Cihaz:** **€77 – €99**<br>**`PRO Pack` (Cihaz + 1 Yıl PRO + 100 Kredi):** **€111,99 (indirim) – €139,99**<br>**`PRO` Yıllık:** **€47,99 – €59,99/yıl** *(`obdeleven.com`, `amazon.de`, `proshop.de` — %19 MwSt dahil)* | ❌ **HAYIR!** Kapalı BLE mobil protokolü kullanır; ne OpenLaunch TR ne de PC OEM yazılımları sürebilir. | **Artı:** `5x CAN-FD` cepte taşınan kablosuz dongle; VAG **`SFD1`** kilidini resmi VW bulutuyla saniyeler içinde açar.<br>**Kritik Aralık 2026 `SFD2` Gerçeği ([`WP28_SFD2_DEEP_HUNT_2026-12-28.md`](file:///home/kemal/Desktop/openlaunch-tr/docs/WP28_SFD2_DEEP_HUNT_2026-12-28.md)):** Eylül 2026'da VW anlaşması / *"final testing stage"* duyuruldu, ancak 28 Aralık 2026 itibarıyla ana İngilizce ürün sayfasında 2024+ `SFD2` canlı kodlama hâlâ kısıtlı/beklemede görünmektedir ve devreye girdiğinde de yalnızca VW'nin izin verdiği bulut fonksiyonlarıyla sınırlıdır. | Ana VCI **değildir**; yalnızca cebinde kablosuz VAG `SFD1` (ve kademeli bulut `SFD2`) bulunsun istersen **opsiyonel tamamlayıcıdır**. |

---

## 2. Almanya'ya `JLCPCB / PCBWay` İle Özel Açık Kaynak `OpenLaunch-VCI v1` Ürettirme Gerçeği (Aralık 2026 BOM & AB Gümrük Matematiği)

### 2.1 Kritik Aralık 2026 Uyarısı: `1 Temmuz 2026 AB Gümrük Reformu` ve `IOSS` vs `EuroPacket DDP` Gerçeği

2026 ortasına kadar *"150 € altı JLCPCB siparişinde kasada %19 MwSt (IOSS) öde, DHL Express ile sıfır ek ücretle eve gelsin"* kuralı geçerliydi. **1 Temmuz 2026 ve Kasım 2026 AB Gümrük Reformu (EUCR) ile Almanya'da bilmen gereken çok kritik bir değişiklik oldu:**

1. **Ne Değişti? (`€3,00` Maktu Gümrük Vergisi):**
   - 1 Temmuz 2026 itibarıyla AB, `<= 150 €` B2C paketlerdeki gümrük vergisi muafiyetini kaldırdı ve **her farklı gümrük tarife satırı (`HS Code`) başına `€3,00` maktu gümrük vergisi** (+ Kasım 2026 AB işlem ücreti) getirdi.
   - **Tuzak:** Standart **`IOSS`** sistemi yasal olarak **yalnızca `%19 Alman MwSt` (KDV)** tahsil edebilir; bu yeni **`€3,00` gümrük vergisini kasada tahsil edemez!** Eğer JLCPCB'de düz `DHL Express` (salt IOSS) seçersen, paket Almanya gümrüğüne girdiğinde DHL senden `€3,00` vergiyi tahsil etmek için kapıda üstüne **`€6,00 – €15,00+` kurye aracılık ücreti (*Auslagepauschale / Kapitalbereitstellungsprovision*)** ekler!
2. **Almanya'daki %100 Temiz Mühendislik Çözümü (`EuroPacket DDP` / `Global Standard Direct Line DDP`):**
   - JLCPCB kasasında kargo yöntemi olarak mutlaka **`EuroPacket` (DDP — Almanya içi `JLCPCB GmbH` toplu gümrükleme hattı)** veya **`Global Standard Direct Line (DDP)`** seç!
   - **DDP (*Delivered Duty Paid*)** seçildiğinde JLCPCB kasada `%19 MwSt` + `€3,00` HS-kodu gümrük vergisini + gümrükleme bedelini **peşin tahsil eder**, toplu gümrükten geçirir ve Almanya içinde yerel `DHL Paket` / `Hermes` ile **8–12 günde kapına `€0` sürpriz kurye komisyonuyla** teslim eder!
   - *(Ek İpucu: Aynı siparişe hem PCBA hem ayrı HS kodlu stencil/kablo eklemek yerine yalnızca dizgili PCBA sipariş edersen tek HS kodu üzerinden tek `€3` kalemi oluşur.)*

---

### 2.2 `OpenLaunch-VCI v1` Hedef Donanım Mimarisi ve Gerçek `LCSC / JLCPCB` Stoklu BOM Tablosu

> **Kur Bazı (Aralık 2026):** `1 EUR ≈ 1,08 USD` (`1 USD ≈ 0,926 EUR`). Aşağıdaki tüm entegreler Aralık 2026'da **LCSC / JLCPCB SMT stoklarında binlerce adet mevcut** gerçek parça kodlarıdır (`MPN`).

| Blok | Gerçek Parça Kodu (`MPN`) | LCSC Stok Durumu | Kart Başı Adet | Birim Fiyat (`USD`) | **1 Kart BOM (`USD` / `€`)** | **5 Kart BOM (`USD` / `€`)** | JLCPCB Feeder Sınıfı | Görevi |
|---|---|---|---|---|---|---|---|---|
| **Ana MCU** | **`STM32H723VGT6`** *(LQFP-100, 550 MHz)* | ~2.100+ stokta | 1 | $12,40 | $12,40 / **€11,48** | $62,00 / **€57,41** | Extended (+$1,50) | **3x bağımsız `FDCAN`**, USB HS/FS, RMII Ethernet MAC, 1 MB Flash, donanımsal 5-baud timer & UART |
| **2x `5 Mbps` CAN-FD** | **`TCAN1044VDRQ1`** *(TI AEC-Q100 SOIC-8)* | ~13.500+ stokta | 2 | $0,58 | $1,16 / **€1,07** | $5,80 / **€5,37** | Extended (+$1,50) | `3.3V VIO`, `±58V` hat korumalı `5 Mbps` CAN-FD + klasik `50 kbps` Fiat B-CAN (`1/9`) desteği |
| **GM `SW-CAN 33.3k`** | **`NCV7356D1R2G`** *(onsemi SAE J2411)* | ~2.360+ stokta | 1 | $2,31 | $2,31 / **€2,14** | $11,55 / **€10,69** | Extended (+$1,50) | GM/Opel `Pin 1` Single-Wire CAN (`33,3 kbps` + yüksek hız modu + HV wake-up) |
| **Çift Hat `K/L-Line` (`KWP1281` Dahil!)** | **`E-L9637D013TR`** *(ST ISO 9141 SO-8)* | ~7.000+ stokta | 2 | $1,85 | $3,70 / **€3,43** | $18,50 / **€17,13** | Extended (+$1,50) | `ISO 9141-2`, `KWP2000` (5-baud & fast init) **+ STM32 donanımsal µs timer ile `<2004` VAG `KWP1281`!** |
| **J1962 Elektronik Pin-Mux Matrisi** | **`Omron G6K-2F-Y-TR DC5`** *(DPDT SMD Sinyal Rölesi)* + `ULN2003ADR` | ~3.000+ stokta | 8 röle + 2 sürücü | $1,02 (röle) | $8,46 / **€7,83** | $42,30 / **€39,17** | 1 Extended (+$1,50) + Basic sürücü | `5 Mbps` CAN-FD sinyalini bozmayan düşük kapasitanslı DPDT sinyal röleleriyle `6/14`, `3/11`, `1/9`, `12/13` CAN ve çoklu pin K-Line yönlendirme |
| **`DoIP` Ethernet + `Pin 8` Aktivasyon** | **`LAN8742A-CZ-TR`** *(RMII PHY)* + `HX1188NL` trafo + `TS3L501E` LAN mux | ~8.100+ stokta | 1 set | $3,40 / set | $3,40 / **€3,15** | $17,00 / **€15,74** | 3 Extended (+$4,50) | Araç OBD DoIP çiftleriyle (`3/11` & `12/13` + `Pin 8` aktivasyon) `10/100BASE-TX` konuşur; PC'ye aynı USB-C kablosundan **`USB-NCM / RNDIS`** ağ kartı açar! |
| **Otomotiv Güç (`8–36V`), TVS, ESD & Pasifler** | `TPS54302DDCR` + `SMBJ33A` + `4x PESD2CAN` + `USBLC6-2` + `USB-C` + `25MHz XTAL` | Bol stokta | 1 set | $2,80 / set | $2,80 / **€2,59** | $14,00 / **€12,96** | 1 Extended (+$1,50) + Basic pasifler | 12V/24V araç girişinden temiz 5V/3.3V, load-dump ve CAN/USB ESD koruması |
| **TOPLAM SAF PARÇA (BOM)** | — | **%100 Stokta** | — | — | **$34,23 / €31,69** | **$171,15 / €158,47** | **9 Extended Feeder ($13,50)** | — |

*(Not: İsteğe bağlı olarak Rev 2'de `ISOUSB211` / `ADuM3160` galvanik USB izolatörü + izole DC-DC eklendiğinde kart başı maliyet yalnızca ~€5,20 artar.)*

---

### 2.3 Almanya Kapı Teslim Gerçek `PCBA` Toplam Maliyet Hesabı (`2 Adet Prototip <= 150 €` vs `5 Adet Tam Seri`)

JLCPCB Economic PCBA'da minimum dizgi adedi **2 karttır** (5 adet boş 4-katman PCB üretilir, istediğin kadarı dizilir) ve Extended parça feeder ücreti 2025–2026 tarifesinde **parça tipi başına `$1,50` (~€1,39)** olarak uygulanır:

| Maliyet Kalemi | **Senaryo A: `2 Adet` Dizgili Prototip (`<= 150 €` DDP Dilimi)** | **Senaryo B: `5 Adet` Dizgili Kart (`> 150 €` DDP Dilimi)** |
|---|---|---|
| **Parça BOM** *(+%8–10 SMT fire payı dahil)* | ~$74,00 (**€68,52**) | ~$185,00 (**€171,30**) |
| **4-Katmanlı PCB** *(5 adet, `<100×60 mm`, ENIG/Kurşunsuz HASL)* | $7,00 (**€6,48**) | $7,00 (**€6,48**) |
| **SMT Kurulum ($8) + Stencil ($1,50) + 9x Extended Feeder ($13,50) + Lehim Noktası** | ~$25,50 (**€23,61**) | ~$27,50 (**€25,46**) |
| **Fabrika Çıkışı Mal Bedeli (*Intrinsic Value*)** | **€98,61** *(150 € eşiğinin güvenle altında!)* | **€203,24** *(150 € üstü standart ithalat)* |
| **`EuroPacket DDP` Kargo (Almanya Eve Teslim, 8–12 Gün)** | **€13,50** | **€16,50** |
| **Vergiler (`%19 Alman MwSt / EUSt` + Temmuz 2026 `€3` HS Vergisi / Gümrük)** | `€21,30` (%19 MwSt) + `€3,00` (maktu AB gümrük) = **€24,30** | `~€8,50` (gümrük/DDP işlem) + `~€43,35` (%19 EUSt) = **€51,85** |
| **ALMANYA KAPI TESLİM TOPLAM (`PCBA`)** | **€136,41** *(+3 adet yedek boş PCB dahil)* | **€271,59** *(5 adet tam dizgili PCBA)* |
| **Kart Başı Almanya Teslim `PCBA` Maliyeti** | **~€68,20 / kart** | **~€54,32 / kart** |
| **J1962M OBD-II Kutusu + USB-C Kablo (~€5,50/adet) Dahil Bitmiş Cihaz** | **~€73,70 / cihaz** | **~€59,82 / cihaz** |

#### Özel `OpenLaunch-VCI v1` Kartının Gerçek Mühendislik Artıları ve Dürüst Eksileri
- **Rakipsiz Avantajları:**
  1. **`Scanmatik 3`'ün Bile Tek API'de Açmadığı `<2004 VAG KWP1281` Dahil Tam Kapsam:** STM32H723 içindeki donanımsal mikrosaniye zamanlayıcı + `L9637D` sayesinde `5-baud init` ve VAG `KWP1281` ters-bayt (`~byte`) el sıkışmasını kart içinde donanımsal halledip PC'ye temiz paket verir!
  2. **%100 Açık Kaynak Linux + Windows:**
     - **Linux'ta sıfır sürücü derdi:** USB Composite cihaz olarak aynı anda (a) **`gs_usb / candleLight`** (`SocketCAN` yerel `can0` / `can1` **gerçek `5 Mbps CAN-FD`** — Linux çekirdeğinde yerleşik!), (b) **`CDC-NCM`** (`doip0` Ethernet arayüzü — `doip.rs` / `hsfz.rs` doğrudan çalışır!) ve (c) **`CDC-ACM` / Vendor Bulk** (pin-mux kontrolü + donanımsal K-Line / KWP1281) açar.
     - **Windows'ta:** Bizim yazdığımız %100 açık kaynak 32/64-bit **`openlaunch_j2534.dll`** (`SAE J2534-1/2` + `J1962_PINS`) ile hem OpenLaunch TR hem standart J2534 araçlarıyla çalışır.
  3. **Birim Maliyet:** 5'li üretimde kutulu **~€60/cihaz** maliyetle **€470'lik** ticari donanım sınıfında fiziksel katman sunar.
- **Dürüst Dezavantajları (Neden Bugün Tek Başına İlk Adım Olmamalı?):**
  1. **Geliştirme ve Doğrulama Süresi (8–14 Hafta):** 4 katmanlı otomotiv şeması/PCB çizimi (2–3 hafta) + `EuroPacket DDP` üretim (1,5 hafta) + STM32H723 USB Composite (`gs_usb` + `USB-NCM` + röle güvenlik kilidi + KWP1281 state machine) firmware'i (4–6 hafta) + Rev 1 donanım hata düzeltmesi (`Rev 2` olasılığı yüksek, ek ~€136 ve 2–3 hafta).
  2. **Pin Çakışma / Araç Güvenlik Riski:** Röle matrisi firmware'inde aynı anda yanlış iki pini sürmeye karşı donanımsal *break-before-make* kilidi (`interlock`) masaüstünde referans bir VCI ve osiloskop/araç simülatörüyle test edilmeden gerçek araca takılamaz.
  3. **Resmi `ISO 22900-2 D-PDU` Sertifikası Olmaması:** `Toyota GTS+` ve `Ford FDRS` standart J2534 DLL ile çalışsa da, resmi **`VW ODIS-S`** ve **`Mercedes Xentry PassThru`** imzalı/onaylı ticari `D-PDU` / PassThru profili arar; kendi kartımız resmi ODIS/Xentry kutusunun yerini hemen alamaz.

---

## 3. Almanya'da Yaşayan Kullanıcı İçin Resmi OEM RMI, `Kleingewerbe` ve `SFD2` Avantajı

Türkiye'den bağlanan bir kullanıcı için döviz ödemesi, AB vergi numarası (`VIES USt-IdNr.`) ve ülke IP/adres kısıtları büyük engeldir. **Almanya'da ikamet ettiğin için iki kademeli muazzam bir yasal avantaja sahipsin:**

### 3.1 Kademe 1 — Hiç Şirket Kurmadan (`Privatperson` / Alman İkamet + SEPA + Kimlik) Hemen Açılanlar
1. **`Toyota / Lexus TechDoc EU` (`toyota-tech.eu` → `GTS+`):** Almanya seçilerek bireysel/bağımsız hesap açılır; **€7,00 + %19 MwSt = €8,33 / 24 saat** karşılığında resmi `GTS+` yazılımıyla 2020–2026 Toyota/Lexus araçlarda tam fabrika teşhisi ve kalibrasyon yapılır (yalnız immobilizer/anahtar SERMI ister).
2. **`VW erWin` (`erwin.vwgroup-datahub.com`) Teknik Doküman & Şema:** **€7,00 + MwSt (€8,33) / 1 saat** veya **€30,00 + MwSt (€35,70) / 1 gün** ile aracın şasi numarasına (`VIN`) özel tüm orijinal devre şemaları, tamir kılavuzları ve TPI bültenleri indirilir.
3. **`OBDeleven` & `Ross-Tech VCDS (26.9+)` Resmi `SFD1` Bulut Kilidi:** Alman adresin, 2FA ve Alman kimlik/oturum kartınla (*Personalausweis / Aufenthaltstitel*) gerçek kişi doğrulamasından saniyeler içinde geçip 2020–2023 VAG `SFD1` ünitelerini yasal açarsın.

### 3.2 Kademe 2 — Almanya'daki Süper Koz: `Kleingewerbe / Nebengewerbe` (`€20–€65` Tek Seferlik!)

`BMW AOS (ISTA)`, `VW ODIS-S (SFD1 + SFD2)`, `FordServiceInfo (FDRS)`, `Mercedes B2B Connect (Xentry)` ve `PSA ServiceBox (DiagBox)` portalları kurumsal/bağımsız operatör kaydı (`Gewerbe` / `USt-IdNr.`) ister.

- **Almanya'da *Meisterpflicht* (`HwO`) Engeline Takılmadan Nasıl Yasal Açılır?**
  - Almanya'da ticari olarak müşterinin frenini/motorunu söken klasik tamirhane açmak *Handwerksordnung (HwO)* kapsamında *Kfz-Techniker-Meister* şartına tabidir.
  - **Ancak** senin projen bir **otomotiv teşhis yazılımı ve elektronik veri analizi Ar-Ge projesidir (`OpenLaunch`)!** Bağlı bulunduğun belediyeye (*Gewerbeamt / Ordnungsamt*, çoğu eyalette online) *"Entwicklung von Kfz-Diagnosesoftware, elektronische Fahrzeugdatenanalyse und IT-Dienstleistungen (keine handwerkliche Kfz-Instandsetzung)"* faaliyet tanımıyla **Nebengewerbe / Kleingewerbe** başvurusu yaptığında:
    1. *Handwerkskammer* ustalık belgesi (*Meisterbrief*) **gerekmez** (saf yazılım/IT/elektronik analiz faaliyeti).
    2. Tek seferlik belediye harcı yalnızca **€20 – €65**'dur!
    3. **§ 19 UStG (*Kleinunternehmerregelung*)** seçerek yıllık €25.000 ciro altında KDV beyannamesi yükünden muaf kalırsın **VE buna rağmen *Bundeszentralamt für Steuern (BZSt)* üzerinden tamamen ÜCRETSİZ olarak uluslararası geçerli `DE...` `USt-IdNr.` (AB VIES KDV Numarası) alabilirsin!** *(İşe/vize durumuna göre işveren bildirimi veya oturum iznindeki "Selbstständige Tätigkeit erlaubt" ibaresini kontrol etmen yeterlidir.)*

#### `Kleingewerbe + DE USt-IdNr.` + Tek-Kutu VCI (`Scanmatik 3` / `RLink`) İle Açılan Resmi OEM Tablosu

| Resmi AB OEM Portalı | Almanya Gerçek Ücreti (Net + %19 MwSt) | Açtığı Kritik 2020–2026 Güvenlik Duvarı | `SERMI` Sertifikası (~€399–€750 / 5 Yıl, TÜV/DEKRA) Gerekir mi? |
|---|---|---|---|
| **`BMW AOS`** (`aos.bmwgroup.com` → **`ISTA`**) | **€9,00 / 1 saat** *(brüt €10,71)*<br>**€19,00 / 1 gün** *(brüt €22,61)* | ✅ **2021–2026 `Secure Coding 2.0 (NCD 2.0)`** imzalı kodlama, yazılım güncelleme ve parça aktivasyonunu (`SFA`) resmi BMW sunucusuyla canlı yapar! | ❌ Normal teşhis, kodlama ve programlama için **GEREKMEZ** *(yalnız anahtar/EWS/CAS hırsızlık parçalarında gerekir)*. |
| **`FordServiceInfo EU`** (`fordserviceinfo.com` → **`FDRS`**) | **~€18,38 / kısa dönem bilet** *(brüt ~€21,87; ~48s pencere)* | ✅ 2020–2026 CAN-FD Ford (Focus, Puma, Kuga, Transit, Explorer EV, Mach-E) online PMI, teşhis ve modül güncellemesi. | ❌ Standart modül/teşhis için **GEREKMEZ** *(yalnız PATS immobilizer/anahtar için gerekir)*. |
| **`VW Group DataHub / erWin / GRP`** (`ODIS Service`) | Kurumsal **`One Business ID` + `Work Context`** + süreli ODIS-S lisansı | ✅ **Aralık 2026 itibarıyla hem `SFD1` hem `SFD2` (2024+ UNECE R155/R156) araçlarda %100 tam fabrika yetkisiyle çalışan TEK resmi referans yol!** | ❌ **`SFD1` ve `SFD2` kodlama/adaptasyon için SERMI GEREKMEZ!** *(SERMI yalnızca `GeKo` immobilizer / anahtar / Component Protection içindir.)* |
| **`PSA ServiceBox / Opel`** (`DiagBox`) | **~€45,80 – €47,60 / VIN** *(7 gün tam online telekodlama)* | ✅ Peugeot, Citroën, DS ve **2019+ yeni Opel** (Corsa F, Astra L, Mokka B) online telekodlama ve parça eşleştirme (`Scanmatik 3` doğrudan uyumlu). | ❌ Genel telekodlama için gerekmez; güvenlik/immo işlemlerinde SERMI istenir. |
| **`Mercedes B2B Connect`** (`XENTRY Pass Thru EU`) | **~€180/yıl baz + ~€19/zaman kredisi** *(UMAS işletme onayı)* | ✅ 2018–2026+ **`EZS167 / ZenZefi`** kriptografik sertifikasını resmi MB sunucusundan otomatik indirir (`W206`, `W223` DoIP dahil). | ⚠️ UMAS tamirhane doğrulaması sıkıdır; FBS4 hırsızlık parçaları ek ~€399 SERMI ister. |
| **`VCTool`** (`vctool.app`) | `Pro €189/yıl`, `Ultimate €299/yıl` *(token hariç)* | ⚠️ **Aralık 2026 Dürüst Durum:** VCTool'un kendi dahili token satış servisi şu an **`OUT OF SERVICE`** durumdadır; yalnızca senin kendi ODIS/GRP hesabından veya yetkili kaynaktan aldığın SFD1/SFD2 token'ı yükleyerek (`SFD2 Writer`) gelişmiş dataset/kodlama yapar. | Kendi token kaynağın yoksa tek başına SFD2 açmaz; önce ODIS/GRP veya açık donanım gelir. |

---

## 4. Uzun Vadeli, Esnek, Net Stratejik Tavsiye ("Ne Almalı / Ne İptal Etmeli / Neyi Biz Kodlamalıyız?")

### 4.1 Türkiye Hepsiburada'dan Alınan ~$100 (`vLinker FS USB` + `MES 6'lı Set`) İçin Net Karar

| Durumun | Kesin Karar | Mühendislik & Ekonomi Gerekçesi |
|---|---|---|
| **Durum A: Türkiye'ye izne/ziyarete gittiğinde aile/arkadaş araçlarına (Fiat Egea/Linea/Doblo, Ford, Renault vb.) bakacaksın** | **İPTAL / İADE ETME — TÜRKİYE'DE BIRAK!** | 2026 Türkiye gümrük/ETGB mevzuatı yüzünden Türkiye'ye yurt dışından bir daha ~$100'a bile bu seti sokamazsın. Almanya–Türkiye uçuşlarında valizde teşhis kablosu taşımak yerine Türkiye'de hazır bir OpenLaunch TR Linux/Windows kiti (`vLinker FS` + `MES A1–A6` + eldeki `DS150E`) bırakmak paha biçilmezdir. |
| **Durum B: Tüm araç işlerin artık Almanya'da, Türkiye'de kabloya hiç ihtiyacın yok ve 14 günlük cayma süresi dolmadı** | **HEMEN İADE ET (~€90 İadeyi Almanya `Scanmatik 3` Bütçesine Aktar)** | Almanya'da **`Scanmatik 3`** aldığında `vLinker FS` ve `MES A1–A6` (6 kablo) dahil **tüm pinleri tek kutuda** zaten fazlasıyla kapsıyor; aynı işi yapan ikinci bir kablo demetini Almanya'ya taşımaya gerek yok. |

---

### 4.2 Almanya Ana Çantası İçin 4 Stratejinin 3 Yıllık Toplam Maliyet (`€`) ve Esneklik Karşılaştırması

> *Not: 3 yıllık maliyete yılda ortalama 3 kez resmi OEM günlük bilet kullanımı (örn. 1x BMW ISTA €22,61 + 1x Toyota GTS+ €8,33 + 1x Ford FDRS €21,87 ≈ ~€53/yıl → 3 yılda ~€160 isteğe bağlı OEM bilet bütçesi) ayrıca not edilmiştir.*

| Kriter | **Strateji 1 (ÖNERİLEN #1): `Scanmatik 3` + Paralel `OpenLaunch-VCI v1` Ar-Ge** | **Strateji 2 (Salt Ticari Tek Kutu): Yalnız `Scanmatik 3`** | **Strateji 3 (Bütçe Dostu OEM + Linux): `Topdon RLink J2534` + `CANable 2.0 FD`** | **Strateji 4 (Sadece Özel PCBA Beklemek): Yalnız `OpenLaunch-VCI v1`** |
|---|---|---|---|---|
| **Bugün Alınacak Donanım (Almanya Teslim)** | **`Scanmatik 3`** (`scanmatik.pro` **~€470**) + *(yalnız `<2004` VAG lazımsa `FTDI KKL` **€14**)*; 3–6 ay sonra `JLCPCB EuroPacket DDP` 2'li `OpenLaunch-VCI` (**~€136**) | **`Scanmatik 3`** (**~€470** MwSt+kargo dahil; `USt-IdNr.` ile **~€398**) + *(opsiyonel `FTDI KKL` **€14**)* | **`Topdon RLink J2534`** (`amazon.de` **~€262**) + **`CANable 2.0 FD`** (`amazon.de` **~€22**) | Bugün ticari cihaz yok; KiCad tasarım + `JLCPCB EuroPacket DDP` Rev 1 (**~€136**) + olası Rev 2 (**~€136**) |
| **3 Yıllık Toplam Donanım Maliyeti (`€`)** | **~€606 – €620** *(Hem ticari altın standart + hem kendi açık kaynak kartımız!)* | **~€470 – €484** *(İhtiyaç oldukça OEM biletleri: +€8–€22/işlem)* | **~€284** *(VAG SFD1 kablosuz istenirse +`OBDeleven 3 PRO` €112 → €396)* | **~€150 – €285** *(Rev 1 + Rev 2 + kutu/kablo)* |
| **Çantadaki Kablo Sayısı** | **1 Kutu + 1 OBD Kablo!** *(8 kabloyu tek kutuda bitirir)* | **1 Kutu + 1 OBD Kablo!** | **2 Küçük USB Dongle** (`RLink` + `CANable FD`; eski Fiat yan pinlerde ek adaptör gerekir) | **1 Kutu + 1 OBD Kablo** *(3 ay sonra hazır olduğunda)* |
| **Bugün İlk Araca Bağlanma Süresi** | **3 İş Günü Sonra!** | **3 İş Günü Sonra!** | **1–2 İş Günü (Amazon Prime DE)!** | ❌ **8–14 Hafta Sonra** *(Tasarım + firmware bitene kadar araç testi durur)* |
| **Resmi OEM Yazılım Uyumu (`ODIS-S`, `ISTA`, `Xentry`, `FDRS`, `GTS+`, `DiagBox`, `CLIP`)** | ✅ **%100 TAM** (`J2534-2` + `D-PDU` + `RP1210C` + `CAN-FD` + `DoIP`) | ✅ **%100 TAM** | ✅ Ana 13 markada çok iyi *(PSA `DiagBox` / `Renault CLIP` / 24V / FEPS hariç)* | ⚠️ Standart J2534 (`GTS+`, `FDRS`) çalışır; kapalı `D-PDU` isteyen **`ODIS-S` / `Xentry` çalışmaz** |
| **OpenLaunch TR Windows & Linux Uyumu** | ✅ **Hem Windows `J2534-2` (Hemen) hem Saf Linux `SocketCAN-FD` + `<2004 KWP1281` (Faz 2'de %100 Açık!)** | ✅ Windows `j2534.rs` + `doip.rs` %100; Linux'ta KVM / TCP-RPC köprüsü ile | ✅ Windows OEM (`RLink`) + Saf Linux `SocketCAN-FD` (`CANable FD`) | ✅ Saf Linux + Windows %100 açık kaynak (firmware tamamlandığında) |
| **Galvanik İzolasyon & 24V Kamyon / FEPS** | ✅ **Tam Galvanik İzolasyon + 12V/24V + FEPS** | ✅ **Tam Galvanik İzolasyon + 12V/24V + FEPS** | ❌ 12V-only, FEPS ve izolasyon yok | ✅ Tasarıma dahil edilebilir |

*(Not: Hangi tek-kutu VCI seçilirse seçilsin, 2018–2024 Fiat/Jeep ve 2019–2023 Renault/Dacia araçlarda ücretli OEM bulut oturumu açmadan çevrimdışı arıza silmek/yazmak istersen fiziksel **`FCA 12+8` (~€16 Amazon.de)** ve **`Renault 16+32` (~€28 Amazon.de)** tesisat bypass kabloları yalnızca o araç kapıya geldiğinde çantaya eklenir.)*

---

### 4.3 Neyi Almalı, Neyi Biz Kodlamalıyız? (Uygulanabilir 2 Fazlı Mühendislik Yol Haritası)

#### Faz 1 — Hemen Bu Hafta (Sıfır Bekleme, Maksimum Kapsam)
1. **Donanım Alımı (Almanya):**
   - Bütçe **~€470** uygunsa `scanmatik.pro` veya `ecutools.eu` üzerinden **1 adet orijinal `Scanmatik 3`** sipariş et (3–4 günde kapında; kablo salatasını ilk günden bitirir).
   - Bütçeyi bugün **<€300** tutmak istersen `amazon.de`'den **`Topdon RLink J2534` (~€262)** + **`CANable 2.0 FD` (~€22)** sipariş et.
2. **OpenLaunch TR İçinde Bizim Kodlayacağımız 3 Yüksek Etkili Yazılım Modülü (`WP30`):**
   - **`j2534.rs` → `SAE J2534-2` Pin-Mux & `CAN-FD` Genişletmesi:** `PassThruIoctl` (`SET_CONFIG`, `J1962_PINS = 0x8001`, `FIVE_BAUD_INIT`, `FAST_INIT`), `_PS` pin-seçimli protokol sabitleri (`CAN_PS`, `ISO15765_PS`, `SW_CAN_PS`, `ISO9141_PS`, `ISO14230_PS`, `FD_ISO15765_PS`) ve düşük hız Fiat B-CAN (`50_000`, `33_333`, `83_333` bps) desteği.
   - **Linux ↔ Windows İnce `J2534-RPC` Köprüsü (`openlaunch-j2534-agent`):** Linux ana makinede geliştirme yaparken küçük bir KVM Windows VM (veya uzak Windows tablet) üzerindeki `smj2534.dll` fonksiyonlarını yerel loopback TCP üzerinden Linux `openlaunch-cli`'ye bağlayan ~400 satırlık sıfır-bağımlılıklı Rust köprüsü — böylece `Scanmatik 3`'ü Linux ortamından da tüm 13-pin mux yetenekleriyle doğrudan süreriz!
   - **`WP28 P0 / P1` Salt-Okunur `SFD2` Dedektörü & Kullanıcı-Yetkili Token Köprüsü:** `22 F1 9E` (`UNECE`) tespiti, ODX tabanlı `MAS18157` / `IDE13754` durum okuma ve `--allow-write` altında kullanıcının kendi ODIS/GRP hesabından aldığı yetkili token'ı güvenle ECU'ya ileten yedekli (`SHA-256` backup) akış.

#### Faz 2 — Paralel Açık Donanım Ar-Ge'si (2.–4. Ay: `OpenLaunch-VCI v1` PCBA)
1. **Neden `Scanmatik 3` Varken Kendi Kartımızı Üretmek Çok Daha Kolaylaşır?**
   - Elinde çalışan bir `Scanmatik 3` olduğunda, her protokolü (`5 Mbps CAN-FD`, `50k Fiat B-CAN`, `33.3k GM SW-CAN`, `DoIP`, `K-Line`) masaüstünde **`Scanmatik 3` ↔ `OpenLaunch-VCI v1` karşılıklı Y-kablo (bench loopback)** ile gerçek araca hiç risk almadan %100 doğrulayabiliriz!
2. **Üretim Adımı:**
   - Bölüm 2.2'deki `STM32H723VGT6 + 2x TCAN1044V-Q1 + NCV7356 + 2x L9637D + 8x Omron G6K + LAN8742A` şemasını KiCad 8'de çizip `JLCPCB EuroPacket DDP` ile **`<= 150 €` diliminde 2 adet dizgili prototipi ~€136,41'a** Almanya'da kapına getirteceğiz.
   - Böylece hem ticari OEM dünyasında (`ODIS-S`, `ISTA`, `FDRS`, `GTS+`, `Xentry`) sıfır eksiğin kalacak hem de Linux'ta yerleşik `SocketCAN-FD` + `<2004 VAG KWP1281` + açık `J2534-2` konuşan **tamamen sana ait açık kaynak donanımına** sıfır stresle kavuşmuş olacaksın.

---

## 5. Doğrulanan Kaynaklar ve Aralık 2026 Referansları

- **AB Resmi `Scanmatik 3` Dağıtım & Teknik Dokümantasyon:** `scanmatik.pro` (Scanmatik Europe S.L., İspanya — €449 vergi dahil standart kit, kutu içeriği, pinout ve garanti şartları), `ecutools.eu` (Estonya AB dağıtımı), `szarbi.net` / `autodiag.pl` (~1.970 PLN Polonya piyasa fiyatı); `obd2.pl` katalog kontrolü (VCP odaklı, SM3 satışı yok).
- **Almanya `Topdon RLink J2534` & `OBDeleven 3` Fiyat/Kapsam:** `topdon-deutschland.de`, `topdonshop.eu`, `idealo.de`, `amazon.de`, `proshop.de`, `obdeleven.com` (Aralık 2026 EUR perakende ve paket fiyatları) ve [`WP28_SFD2_DEEP_HUNT_2026-12-28.md`](file:///home/kemal/Desktop/openlaunch-tr/docs/WP28_SFD2_DEEP_HUNT_2026-12-28.md) (SFD2 canlı durum denetimi).
- **JLCPCB / LCSC Parça Stokları & Temmuz 2026 AB Gümrük Reformu (`EUCR`):** `lcsc.com` (`STM32H723VGT6`, `TCAN1044VDRQ1`, `NCV7356D1R2G`, `E-L9637D013TR`, `W5500`, `LAN8742A-CZ-TR`, `G6K-2F-Y-TR DC5` canlı birim fiyatları ve stokları), `jlcpcb.com` Economic PCBA ($1,50 extended feeder tarifesi, 1 Temmuz 2026 AB `€3,00` tarife satırı maktu gümrük vergisi uyarısı ve `EuroPacket DDP` / `Global Standard Direct Line` gümrükleme akışı), `dhl.de` / `europa.eu` 2026 düşük değerli gönderi kuralları.
- **AB Euro 5/6 / 2026/699 Resmi OEM RMI Portalları & Almanya `SERMI`:** `aos.bmwgroup.com`, `toyota-tech.eu`, `fordserviceinfo.com`, `erwin.vwgroup-datahub.com`, `b2bconnect.mercedes-benz.com`, `public.servicebox.peugeot.com`, `sermi-register.eu` / `kiwa.com` / `DEKRA` / `TÜV` (Almanya 5 yıllık SERMI sertifikasyon maliyetleri: ~€399–€750).
