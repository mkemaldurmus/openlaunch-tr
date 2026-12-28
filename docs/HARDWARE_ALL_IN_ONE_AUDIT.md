# OpenLaunch TR — All-in-One Teşhis Kablosu & Delphi DS150E Tersine Mühendislik Denetimi

> **Tarih:** 2026-12-27  
> **Kapsam:** Mevcut `Delphi DS150E` (`100251 rev 1.0`) donanımının OpenLaunch TR (`Rust`) tarafından doğrudan sürülme fizibilitesi, ~$40–$200 bandındaki "1–2 kablo" alternatiflerinin 2025/2026 gerçekleriyle karşılaştırması ve satın alınan `Vgate vLinker FS USB + MultiECUScan 6'lı Set (A1–A6)` için net **Tut / İptal Et / Değiştir** mühendislik kararı.  
> **Doğrulama Kuralı:** Bu rapordaki tüm teknik iddialar üretici dokümanları, açık kaynak depoları ve bu repodaki mevcut Rust taşıma katmanının (`crates/openlaunch-core/src/`) doğrudan incelenmesiyle doğrulanmıştır. Hiçbir `.rs` veya `.py` dosyası değiştirilmemiştir.

---

## 1. Delphi DS150E (`100251 rev 1.0` / Autocom CDP+) — Açık Kaynak Protokol ve Firmware Araştırması

### 1.1 Donanım Gerçeği (`100251` / `0403:d6da`)
- **Seri `100251`:** Yaygın Autocom CDP+ / Delphi DS150E klonlarında (tek kartlı "A+ Board" veya çift kartlı V5/V6 revizyonlar) kullanılan standart klon seri numarasıdır.
- **Mimari:** Ön yüzde **FTDI FT232R** USB-seri köprüsü (özel USB VID/PID: **`0403:d6da`**) + ana işlemci olarak **STM32** (`STM32F205` / Cortex-M, VCI+ firmware `OBD_VCI+.hex` ~511 KB, fw `1622` veya `3201`) + **NEC/sinyal röle matrisi** (`74LV125D` sürücülü) + protokol alıcı-vericileri (`TJA1050`/`MCP2551` CAN, `SI9241A`/`L9637D` K-Line, `TJA1054`/SW-CAN devresi).
- **Önemli Not:** Piyasadaki klonların bir kısmı tek PCB "full chip", bir kısmı çift PCB veya eksik alıcı-verici (`SI9241A` yerine kalitesiz/eksik parça) ile gelir; bu durum aynı seri `100251` altında bile elektriksel ve röle davranışının değişmesine yol açar.

### 1.2 Açık Kaynak Repo, Firmware ve J2534 Taraması (GitHub / GitLab / Codeberg / Forumlar)

| Aranan Katman | Bulunan Gerçek Durum | Detay & Kaynak |
|---|---|---|
| **Açık STM32 Firmware (`open-ds150e`, `autocom-firmware`, `cdp-plus`)** | **YOK** | Ticari/kapalı firmware (`.hex` / `.s19`). MHHAuto, Digital-Kaos, Elektroda, Drive2, Autoprogs gibi forumlarda yalnızca brick kurtarma için fabrika hex dump'ları ve `Firm.info` eşleştirme yöntemleri dolaşıyor; açık kaynak sıfırdan STM32 firmware projesi mevcut değil. |
| **PassThru / J2534 DLL (`ds150e-j2534`)** | **YOK** | DS150E/CDP+ SAE J2534 uyumlu bir VCI değildir; Autocom/Delphi Windows yazılımı `VCILinkNET.dll` üzerinden kendi özel ASCII protokolünü konuşur. Üçüncü parti açık kaynak J2534 DLL sürücüsü yoktur. |
| **Açık Protokol Tersine Mühendislik (`Rust` / `Python` / `C++`)** | **1 erken Ar-Ge C/Python reposu bulundu** | **[`smooker/obd`](https://github.com/smooker/obd)** (Lisans: **GPL-3.0**, son güncelleme: 2026-04-30, 0 yıldız). Linux `usbmon` üzerinden Windows VM'deki Autocom 2021.11 trafiğini koklayarak (`sniff.c`, `sniff_full.py`, `decode.py`) C dilinde minimal bir okuyucu (`tools/ds150e.c`, `ds150e_lib.c`) geliştirmiş. |
| **Forum / Tersine Mühendislik Bulguları** | **Parçalı donanım/kurtarma notları** | `OBD_VCI+.hex` string dump'ları (`ANALYSE.md`, `DS150E_FIRMWARE.md`) ve `ST-Link V2` SWD / `BOOT0` kurtarma rehberleri mevcut; ancak tam komut referansı yayımlanmış değil. |

### 1.3 `smooker/obd` İncelemesi: Ne Çözüldü, Ne Eksik?
`smooker/obd` incelemesine (`ANALYSE.md`, `firmware/DS150E_FIRMWARE.md`, `TEST_RUN.md`, `tools/ds150e_lib.h`) göre ortaya çıkan tablo:
- **Çözülen kısım:**
  - USB bulk/serial (`115200 8N1`, FTDI `0403:d6da` EP `0x82` veya BT RFCOMM `/dev/rfcomm0`) üzerinden `*<cmd>[_<arg>...]\r` ASCII çerçevesi.
  - Temel sorgu/self-test komutları: `*20A` (cihaz adı `*CDP+`), `*200` (seri `*100251`), `*201` (fw `*1622`), `*203` (akü voltajı `*0 1362`), `*60b`/`*60bc` (el sıkışma `*121`), `*918A..F` (röle/donanım self-test).
  - Tek araçta (Mitsubishi ASX 2014 4N13) yakalanan HS-CAN `500 kbps` (`7E0/7E8`) oturumu: `*607` (kapat), `*668_0_500_7E0_7E8_...` (CAN aç + 2-byte checksum), `*609_...` (oturum), `*606B001_...` (TesterPresent), `*608_18_00_FF_00` (DTC), `*608_21_<idx>` (parametre okuma).
- **Henüz ÇÖZÜLMEMİŞ kritik katmanlar:**
  1. **Röle Matrisi (`Pin 1/3/7/8/9/11/12/13`):** Hangi komutun hangi NEC rölesini kapattığı, MS-CAN (`3/11`), Fiat B-CAN (`1/9`, `50 kbps`) ve GM SW-CAN (`Pin 1`, `33.3 kbps`) geçişleri **haritalanmamış**. `ANALYSE.md` açıkça `"*668 ve *606..608 setup komutları röle durumunu değiştirir; rastgele bayt göndermeyin"` uyarısı içerir.
  2. **K-Line (`ISO 9141-2` / `KWP2000` / `KWP1281`):** `5-baud init`, `fast init`, pin seçimi ve inter-byte zamanlama komutları çıkarılmamış.
  3. **Kararlılık ve Genel UDS:** `TEST_RUN.md`'de CAN oturum yenilemede snapshot donması yaşanmış, standart `0x09 0x02` VIN okuması bile `serviceNotSupportedInActiveSession` hatasıyla sonuçlanmış.
  4. **Lisans & Temiz Oda Engeli:** `smooker/obd` **GPL-3.0** lisanslıdır; doğrudan kodu OpenLaunch TR içine kopyalanamaz.

### 1.4 Brick Riski ve Mühendislik Maliyeti
- **Brick / Donanım Riski:** Firmware string dump'ında `*915` (`SetBootMode by software command`), `*928_*` (flash yazma), `*91E_*` (isim/seri yazma) ve `*999` (reset) komutları bulunuyor. Ayrıca dokümante edilmemiş röle matrisi komutlarını denemek iki farklı OBD pinini veya +12V/GND/CAN hatlarını çakıştırıp **alıcı-verici (`TJA1050`/`SI9241`) yakma** ya da STM32'yi **kırmızı LED bootloader döngüsüne sokma (brick)** riski taşır (kurtarma için kasa açıp `BOOT0` + `ST-Link V2` SWD gerekir).
- **Mühendislik Süresi:** Sadece tek bir `100251` donanımı üzerinde USB/ARM tersine mühendisliği ile tüm röle pinlerini, CAN-29bit/11bit'i, ISO-TP'yi, K-Line'ı ve SW-CAN'ı çıkarıp OpenLaunch TR'de güvenli `Transport` sürücüsü yazmak **en az 4–8 haftalık** saf tersine mühendislik işi gerektirir — ve sonuç yalnızca tek tip DS150E PCB revizyonunda geçerli olur.
- **Sonuç:** **OpenLaunch TR'nin (`Rust`) doğrudan `Delphi DS150E` donanımını sürmeye çalışması şu aşamada mantıklı değildir.** DS150E'yi Windows üzerinde kendi Autocom/Delphi yazılımıyla **bağımsız referans/çapraz doğrulama aracı** olarak tutmak en verimli yoldur.

---

## 2. ~$40–$200 Bandında "1–2 Kablo ile Maksimum Kapsam" Alternatifleri (2025/2026 Gerçekleri)

### 2.1 Repodaki Kritik Yanılgı Düzeltmesi (CAN-FD Gerçeği)
Bu araştırma sırasında mevcut repodaki [`crates/openlaunch-core/src/elm327.rs`](file:///home/kemal/Desktop/openlaunch-tr/crates/openlaunch-core/src/elm327.rs#L1357-L1372) birim testleri ile [`docs/WP28_README_TRUTH_MATRIX.md`](file:///home/kemal/Desktop/openlaunch-tr/docs/WP28_README_TRUTH_MATRIX.md#L45) satır 45'te kritik bir donanım varsayımı hatası yakalanmıştır:
- **Kod/dokümandaki yanlış varsayım:** `STN2255` (`OBDLink MX+`) ve `vLinker FD` adaptörlerinin CAN-FD desteklediği varsayılmış.
- **Üretici gerçeği (`obdlink.com`, `vgatemall.com`, `forscan.org`):**
  - **`OBDLink MX+` (`STN2255`) CAN-FD DESTEKLEMEZ** (yalnızca klasik CAN, MS-CAN, SW-CAN, K-Line, J1850 destekler).
  - **`Vgate vLinker FS USB`, `vLinker FD / FD+`, `vLinker MC+`, `vLinker MS` modellerinin HİÇBİRİ resmi olarak CAN-FD DESTEKLEMEZ** (`FD` ibaresi Vgate'te **Ford** anlamındadır, CAN-FD değildir).

### 2.2 Kapsamlı Donanım Karşılaştırma Tablosu

> **Kısaltmalar:** `✅` Tam donanım desteği · `⚠️` Kısmi / pasif kablo ile / yalnızca Windows · `❌` Yok  
> **Not (SGW/SFD):** Aşağıdaki **hiçbir** kablo (Launch X431 PAD9 LINK $4.000+ dahil) fiziksel **`FCA 12+8` / `Renault 16+32` SGW bypass** veya **VAG `SFD1/SFD2` kriptografik token** ihtiyacını ortadan kaldıramaz.

| Cihaz / İkili | Fiyat (TR / AliExpress / EU) | HS-CAN (6/14) | MS-CAN (3/11) | SW-CAN (GM Pin 1, 33.3k) | CAN-FD | K-Line Çoklu Pin (1/3/7/9/12/13) | DoIP / ENET | J2534 PassThru | Linux / Rust Desteği (Açık Protokol?) | SGW (`12+8` / `16+32`) Gerekir mi? |
|---|---|---|---|---|---|---|---|---|---|---|
| **1. `Vgate vLinker FS USB` + `MES 6'lı Set (A1–A6)`** *(Mevcut alınan)* | **TR:** ~1.500–2.500 TL + 400–900 TL (Toplam ~$75–$100)<br>**Global:** ~$35 + $15 | ✅ | ✅ (`STP53` oto) | ❌ *(Pin 1 yok)* | ❌ *(Klasik CAN 2.0B)* | ✅ **A1/A2/A4 ile tam** (`vLinker FS` Pin 7 K-Line + `A1–A6` pasif pin yönlendirme; `A3` B-CAN `1/9`, `A5` `12/13`, `A6` `3/11`) | ❌ | ❌ | ✅ **Doğrudan Linux+Rust** (`serial.rs`, `elm327.rs`, `auto_detect.rs` #1 öncelik; standart AT+ST komut seti) | ✅ **Evet** |
| **2. `Vgate vLinker MS`** *(Bluetooth / MFi — USB yok)* | **TR:** 5.900–7.990 TL (~$160–$220)<br>**Global:** ~$50–$75 + gümrük | ✅ | ✅ (oto mux) | ✅ (5 CAN kanalı: HS/MS/SW/CH/LS) | ❌ *(5 klasik CAN kanalı; CAN-FD yok)* | ⚠️ **Sadece Pin 7 K-Line!** *(MultiECUScan: "newer CAN-only vehicles" — eski `A1/A2/A4` K-Line pin 1/3/9/12/13 mux'laması yapmaz)* | ❌ | ❌ | ⚠️ **Bluetooth-only** (Linux'ta `rfcomm bind` gerekir; USB yok, kapalı STN/Vgate AT+ST) | ✅ **Evet** |
| **3. `Vgate vLinker FD` / `FD+`** *(BT/BLE)* | **TR:** ~1.500–3.000 TL<br>**Global:** ~$30–$45 | ✅ | ✅ (oto mux) | ❌ | ❌ *("FD" = Ford, CAN-FD değil)* | ⚠️ Sadece Pin 7 | ❌ | ❌ | ⚠️ BT/BLE (`rfcomm`/BLE; `vLinker FS` ile aynı klasmanda ama USB & 18V FEPS yok) | ✅ **Evet** |
| **4. `Vgate vLinker MC+`** *(BT/BLE)* | **TR:** ~4.560–7.280 TL<br>**Global:** ~$36–$41 | ✅ | ✅ | ✅ | ❌ | ⚠️ Sadece Pin 7 | ❌ | ❌ | ⚠️ BT/BLE (OpenLaunch için USB değil) | ✅ **Evet** |
| **5. `OBDLink MX+`** *(BT/MFi, `STN2255`)* | **Global:** $139.95 MSRP<br>**TR ithal:** ~5.500–7.500+ TL | ✅ | ✅ | ✅ | ❌ *(CAN-FD yok)* | ⚠️ Sadece Pin 7 | ❌ | ❌ | ⚠️ BT-only (`rfcomm`; ST/AT komutları, kapalı firmware) | ✅ **Evet** |
| **6. `Scanmatik 2 Pro` (Çin Klonu)** | **TR:** 3.500–5.000 TL<br>**AliExpress:** $55–$70 | ✅ | ✅ (`3/11` mux) | ✅ (`Pin 1` mux) | ❌ *(SM2 Pro'da CAN-FD yok)* | ✅ **13 pin tam mux** (1,2,3,6,7,8,9,10,11,12,13,14,15) | ❌ | ✅ *(Yalnızca eski v2.21.21/22 Win DLL; yeni sürücüde brick riski)* | ⚠️ **Kısmi/Deneysel:** [`aldoguzman97/sm2can`](https://github.com/aldoguzman97/sm2can) Linux/macOS Python `libusb` (`0x20A2:0x0001`) yalnızca CAN eklemiş; K-Line yok, Rust sürücüsü yok | ✅ **Evet** |
| **7. `Scanmatik 2 Pro` (Orijinal) / `Scanmatik 3`** | **TR:** 30.000–36.000 TL<br>**EU/Global:** ~$430–$499 (SM3) | ✅ | ✅ | ✅ | **SM2:** ❌<br>**SM3:** ✅ | ✅ 13 pin tam mux | **SM2:** ❌<br>**SM3:** ✅ | ✅ (J2534-1/2 + RP1210) | ⚠️ Windows resmi; SM2 için `sm2can` (CAN-only), SM3 açık değil — **$200 bütçe dışı** | ✅ **Evet** |
| **8. `Topdon RLink J2534`** | **Global/EU/Ali:** $190–$250 (~239 EUR; + gümrük) | ✅ | ⚠️ *(OEM Win yazılımı üzerinden)* | ⚠️ *(OEM Win yazılımı üzerinden)* | ✅ | ⚠️ Pin 7 / L-Line *(Fiat `A1–A6` çoklu pin mux belirsiz/OEM bağımlı)* | ✅ | ✅ (J2534-1/2, D-PDU, RP1210) | ❌ **Kapalı USB protokolü** (Windows J2534 DLL; [`rlink-j2534-macos`](https://github.com/anomaloushuman/rlink-j2534-macos) çok erken aşama BT RE) | ✅ **Evet** |
| **9. `VXDIAG VCX Nano` vs `VCX SE` / `VCX-FD`** | **Nano:** 2.500–5.000 TL ($100–$150)<br>**SE/FD:** 9.000–15.000+ TL ($189–$390) | ✅ | ⚠️ *(Marka lisansına bağlı)* | ⚠️ *(GM GDS2 lisansında)* | **Nano:** ❌<br>**SE/FD:** ✅ (VCX-FD / yeni SE) | ⚠️ Modele göre değişken (bazı tek-marka Nano/SE modellerde K-Line yok) | **Nano:** ❌<br>**SE/FD:** ✅ | ✅ (Windows J2534 + marka emülasyonu) | ❌ **Kapalı protokol / Windows odaklı** (OEM lisans kilidi + VX Manager gerekir) | ✅ **Evet** |
| **10. `VNCI 6154A`** *(VAG ODIS klonu)* | **Global:** $90–$200 | ✅ | ❌ *(VAG odaklı)* | ❌ | ✅ | ⚠️ VAG K/L-Line | ✅ | ⚠️ VAG ODIS / D-PDU odaklı | ❌ **Kapalı VAG 6154A protokolü** (Windows ODIS sürücüsü) | ✅ **Evet** (+ VAG SFD1/SFD2 token gerekir) |
| **11. `Launch ThinkDiag` / `SmartLink C V2.0`** | **ThinkDiag:** ~$100–$180<br>**SmartLink C:** ~$600–$670 | ✅ | ✅ (ThinkDiag+ / SmartLink) | ✅ | **ThinkDiag 1:** ❌<br>**ThinkDiag 2 / SmartLink:** ✅ | ✅ (SmartLink C tam; ThinkDiag sınırlı) | **SmartLink:** ✅ | **ThinkDiag:** ❌<br>**SmartLink:** ✅ | ❌ **Tamamen kapalı/abonelikli** (Diagzone/Prodiag açık kaynak değil, modifiye kapalı yazılım) | ✅ **Evet** |
| **12. `CANable 2.0 FD` + `FTDI FT232RL KKL 409.1`** | **TR:** 140–550 TL + 400–800 TL (Toplam ~$20–$45) | ✅ | ⚠️ *(Pin 3/11 manuel kablo gerekir)* | ❌ *(Transceiver yok)* | ✅ (**5/8 Mbps gerçek CAN-FD**) | ⚠️ **Pin 7 + `KWP1281`/raw KWP2000** (diğer pinler için kablo gerekir) | ❌ | ❌ | ✅ **%100 Açık Kaynak** (`candleLight` SocketCAN + `slcan` CAN-FD; `slcan.rs`, `socketcan.rs`, `kline_hal.rs` OpenLaunch TR'de hazır!) | ✅ **Evet** |

---

## 3. Nihai İptal / Tut / Değiştir Kararı (Net Mühendislik Tavsiyesi)

### 3.1 Fiziksel ve Kriptografik Gerçek (Launch / Delphi Neden Tek Kablo Gibi Görünüyor?)
1. **Multiplexer ≠ Sihir:** Launch ve Delphi (`DS150E`), VCI kutusunun içinde 12–16 adet röle ve 3–4 farklı transceiver (`HS-CAN`, `SW-CAN`, `K-Line`) barındırır; `vLinker FS` + `MES A1–A6` ikilisinde kabloyla elden yaptığın pin yönlendirmesini kutu içinde otomatik yapar.
2. **Ancak 2018+ Güvenlik Duvarını Hiçbir Kablo Aşamaz:** Launch X431 PAD9 LINK ($4.000+) bile kutusundan **`FCA 12+8` SGW adaptörü** ile çıkar; **Renault `16+32` SGW bypass** ve **VAG `SFD1`/`SFD2` sunucu token'ı** fiziksel/kriptografik zorunluluktur. Yani hiçbir tek kablo "her şeyi tek başına" açmaz.

### 3.2 Net Cevap 1 — Elindeki `Delphi DS150E` (`100251`) OpenLaunch TR'den Sürülmeli mi?
**HAYIR — şu aşamada OpenLaunch TR için hedef donanım olarak seçme.**
- Açık STM32 firmware'i yok, J2534 DLL'i yok, tek açık RE projesi ([`smooker/obd`](https://github.com/smooker/obd)) GPL-3.0 ve yalnızca 1 araçta HS-CAN okumaya kadar gelebilmiş; röle matrisi (`1/3/7/9/12/13`), K-Line ve SW-CAN çözülmemiş durumda ve tersine mühendislikte brick/transceiver yakma riski var.
- **Doğru kullanım:** Elindeki `DS150E`'yi kendi Windows yazılımıyla **bağımsız referans / çapraz doğrulama cihazı** olarak elinde tut (OpenLaunch TR'de okuduğun DTC ve canlı verileri DS150E ile doğrulamak paha biçilmezdir).

### 3.3 Net Cevap 2 — Satın Alınan `Vgate vLinker FS USB` + `MES 6'lı Set (A1–A6)` İptal Edilmeli mi?

> **KESİN KARAR: İPTAL ETME — TUT!** *(Yalnızca ödediğin TL fiyatını kontrol et: TR'de `vLinker FS USB` ~1.500–2.500 TL + `MES 6'lı set` ~500–900 TL; yani toplam ~$75–$100 zaten makul Türkiye paket fiyatı. Eğer tek satıcıdan çok daha yüksek ödediysen sadece daha ucuz TR satıcısından aynı ikiliyi al, kategoriyi değiştirme.)*

**Neden `vLinker MS` (5.900–7.990 TL) ile DEĞİŞTİRMEMELİSİN?**
1. **2–3 kat pahalı + Bluetooth-only:** USB bağlantısı yok. Linux'ta `rfcomm` ister; kritik yazma/PROXI/uzun okuma işlemlerinde USB (`vLinker FS`) her zaman daha kararlıdır.
2. **Yine CAN-FD ve DoIP YOK:** 6.000–8.000 TL verip yine 2023+ CAN-FD / DoIP araçlara giremezsin.
3. **Eski K-Line pinlerini (`A1/A2/A4`) kaybetme riski:** MultiECUScan'in kendi dokümanına göre `vLinker MS` yalnızca *"newer CAN-only vehicles"* için adaptör ihtiyacını kaldırır; K-Line Pin `1/3/9/12/13` röle mux'laması yapmaz. Elindeki `vLinker FS USB + A1–A6` hem CAN (`A3/A5/A6`) hem eski K-Line (`A1/A2/A4`) modüllerini açar.

**Neden `Scanmatik 2 Pro Klonu` / `Topdon RLink` / `VXDIAG` ile DEĞİŞTİRMEMELİSİN?**
- **OpenLaunch TR uyumu:** OpenLaunch TR çekirdeği bugün `vLinker FS USB` (`auto_detect.rs` #1 sırası, `elm327.rs` `STP33`/`STP53`), `SocketCAN`/`SLCAN` (`slcan.rs`) ve `FTDI KKL` (`kline_hal.rs`) ile Linux + Windows'ta **açık protokollerle** doğrudan çalışıyor.
- `Topdon RLink` (~$200–250) ve `VXDIAG VCX-FD` (~$210+) **kapalı USB protokolü** kullanır; yalnızca Windows'ta J2534 üzerinden çalışır, Linux'ta OpenLaunch TR ile doğrudan kullanılamaz.
- `SM2 Pro Çin klonu` ise eski kırık/donmuş v2.21.21 Windows DLL'ine mahkûmdur (güncel yazılımda brick riski taşır), Linux `sm2can` sadece CAN için erken aşamadadır ve **CAN-FD / DoIP yoktur**.

### 3.4 OpenLaunch TR İçin Önerilen En Az Kablolu Pratik Set (Sadece İhtiyaç Oldukça Ekle)

| Aşama | Kablo | Maliyet | Açtığı Kapsam |
|---|---|---|---|
| **Şimdi (Mevcut + Tutulan)** | `Vgate vLinker FS USB` + `MES A1–A6` + mevcut `Delphi DS150E` | Ek masraf **$0** | 2004–2022 klasik CAN araçların neredeyse tamamı + Ford MS-CAN (`STP53`) + Fiat/Alfa/Jeep tüm modüller (`B-CAN 50k`, `CAN-C2`, `K-Line`) + DS150E ile bağımsız doğrulama. |
| **İhtiyaç 1 (2023+ CAN-FD araç gelirse)** | `CANable 2.0 FD` + OBD2→CAN pigtail | ~300–550 TL (~$15–$25) | Gerçek **5/8 Mbps CAN-FD** (yeni Ford, HKMC ccNC, VAG, Renault/Dacia 3); OpenLaunch TR Linux `SocketCAN`/`slcan.rs` ile %100 açık kaynak uyumlu. |
| **İhtiyaç 2 (`<2004` VAG `KWP1281` gelirse)** | `FTDI FT232RL VAG-KKL 409.1` | ~400–800 TL (~$15–$20) | `kline_hal.rs` ile `<2004` VAG `KWP1281` ve ham KWP2000 (`vLinker FS` KWP1281 konuşamaz). |
| **İhtiyaç 3 (Araca özel fiziksel kilit / Ethernet)** | `FCA 12+8` / `Renault 16+32` SGW bypass · `BMW ENET` | ~800–1.800 TL/adet | 2018+ FCA/Renault silme-yazma · BMW F/G/I/U ve VAG/MB DoIP. |

**Tek istisna:** Eğer OpenLaunch TR'yi Linux'ta veya Fiat/Ford/eski K-Line araçlarda kullanmayıp **yalnızca** Windows'ta `ODIS` / `FDRS` / `GDS2` / `ISTA` gibi OEM yazılımlarıyla **2023–2026 CAN-FD + DoIP** araçlara girmek istiyorsan, `vLinker FS + MES` ikilisini iade edip bütçeyi **~$200–$250** bandına çıkararak **`Topdon RLink J2534`** veya **`VXDIAG VCX-FD`** alman daha mantıklı olur. Aksi hâlde (OpenLaunch TR + Türkiye araç parkı için) mevcut siparişini **kesinlikle tutmalısın**.
