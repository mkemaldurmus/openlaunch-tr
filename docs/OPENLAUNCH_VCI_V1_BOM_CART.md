# OpenLaunch-VCI v1 (`STM32H723`) — Gerçek Alışveriş Sepeti, Siteler ve Maliyet Listesi (Almanya Teslim, `€`)

> **Tarih:** 2026-12-28  
> **Hedef:** Tek kutuda `HS-CAN` + `3× CAN-FD (5 Mbps)` + `MS-CAN (3/11)` + `Fiat B-CAN 50k (1/9 & 12/13)` + `GM SW-CAN (Pin 1, 33.3k)` + `13-Pin K-Line & VAG KWP1281` + `DoIP (USB-NCM / Ethernet)` + `OBD2 Y-Kablo Listen-Only Sniffer`.  
> **Kargo / Vergi:** Almanya'ya **JLCPCB `EuroPacket (DDP)`** seçildiğinde `%19 MwSt` + AB 1 Temmuz 2026 `€3` HS maktu gümrük vergisi kasada kapanır; kapıda ekstra kurye masrafı çıkmaz (8–12 gün).

---

## 1. Ana Kart Dizgili Bileşen Sepeti (JLCPCB PCBA + LCSC Parçaları)

> **Not:** Fiyatlar LCSC / JLCPCB 2026 birim referans fiyatlarıdır; sipariş anında sepette stok ve kur kontrolü yapılmalıdır.

| # | Parça Görevi | Tam Parça Kodu | Adet / Kart | Birim (~`€`) | Tutar / Kart (~`€`) | Tedarikçi / Bağlantı |
|---|---|---|---:|---:|---:|---|
| 1 | Ana MCU (`3× FDCAN`, 550 MHz Cortex-M7) | **`STM32H723VGT6`** (LQFP-100) | 1 | `11,50 €` | `11,50 €` | [LCSC](https://www.lcsc.com/search?q=STM32H723VGT6) · [JLCPCB Parts](https://jlcpcb.com/parts) |
| 2 | `CAN-FD` Transceiver (`5 Mbps`, otomotiv Q1) | **`TCAN1044VDRQ1`** (SOIC-8) | 2 | `0,54 €` | `1,08 €` | [LCSC](https://www.lcsc.com/search?q=TCAN1044VDRQ1) |
| 3 | `GM SW-CAN` Tek-Tel (`33.3 kbps`, Pin 1) | **`NCV7356D1R2G`** (SOIC-8) | 1 | `2,14 €` | `2,14 €` | [LCSC](https://www.lcsc.com/search?q=NCV7356D1R2G) |
| 4 | `K-Line / L-Line / VAG KWP1281` Transceiver | **`E-L9637D013TR`** (SOIC-8) | 2 | `1,71 €` | `3,42 €` | [LCSC](https://www.lcsc.com/search?q=L9637D) |
| 5 | **Elektronik Pin-Mux Röle Matrisi** (`A1–A6` yerine!) | **`Omron G6K-2F-Y-TR DC5`** | 8 | `0,98 €` | `7,84 €` | [LCSC](https://www.lcsc.com/search?q=G6K-2F-Y-TR) |
| 6 | `DoIP / Ethernet` PHY (`USB-NCM / RMII`) | **`LAN8742A-CZ-TR`** (QFN-24) | 1 | `3,15 €` | `3,15 €` | [LCSC](https://www.lcsc.com/search?q=LAN8742A-CZ-TR) |
| 7 | `8–36V` Buck Güç + TVS / ESD / `USB-C` / Kristal / Pasifler | `LM2596/LMR33630` + `SMBJ36A` + `PESD2CAN` + `USB-C` | 1 set | `~2,56 €` | `2,56 €` | [JLCPCB Basic Parts](https://jlcpcb.com/parts) |
| | **Kart Başı Saf Malzeme (BOM) Toplamı** | | | | **`~31,69 €`** | |

---

## 2. JLCPCB Üretim & Almanya Kapı Teslim Sepet Toplamı

| Kalem | **2 Adet Prototip** *(Önerilen İlk Sipariş)* | **5 Adet Seri** |
|---|---:|---:|
| PCB (4 katman, 70×50 mm, ENIG/HASL) | `~7,00 €` | `~9,00 €` |
| Dizgi (`SMT Setup` + `9 Extended Feeder` × `1,50 $`) | `~28,23 €` | `~44,14 €` |
| Malzeme BOM (`31,69 € × adet`) | `63,38 €` | `158,45 €` |
| **Kargo: `EuroPacket (DDP)`** *(Almanya eve teslim)* | `~13,50 €` | `~17,00 €` |
| **Almanya `%19 MwSt` + AB `€3` HS vergi** | `~24,30 €` | `~43,00 €` |
| **TOPLAM (Kapı Teslim)** | **`~136,41 €`** | **`~271,59 €`** |
| **Kart Başı Maliyet** | **`~68,20 € / kart`** | **`~54,32 € / kart`** |

> **Ödeme ve Kargo Kuralı:** [jlcpcb.com](https://jlcpcb.com/) kasasında mutlaka **`EuroPacket (DDP)`** (veya `Global Standard Direct Line DDP`) seçin. Standart `DHL Express` (salt IOSS) seçerseniz DHL kapıda ekstra `6 € – 15 €` *Auslagepauschale* keser.

---

## 3. Ayrı Alınacak Mekanik & Test Sepeti (Amazon.de / AliExpress — Hemen Lazım Olanlar)

| # | Ürün | Adet | Yaklaşık Fiyat (`€`) | Nerede Kullanılır? | Link |
|---|---|---:|---:|---|---|
| 1 | **OBD2 Y-Splitter Kablo (1 Erkek → 2 Dişi, 16-Pin tam bağlı)** | 1 | `9 € – 14 €` | **Delphi DS150E + OpenLaunch paralel `listen-only` dinleme** | [Amazon.de ara](https://www.amazon.de/s?k=OBD2+Y+Kabel+Splitter+16+Pin) |
| 2 | **CANable 2.0 FD (`STM32G431`, `slcan` + `gs_usb`)** | 1 | `18 € – 25 €` | Hemen bugün `Y-kablo` ile `DS150E` pasif dinleme + 2023+ `CAN-FD` testleri | [AliExpress ara](https://www.aliexpress.com/wholesale?SearchText=CANable+2.0+FD+STM32G431) · [Amazon.de](https://www.amazon.de/s?k=CANable+2.0+FD) |
| 3 | **J1962 Erkek OBD2 Fiş + Kutu (2'li/5'li)** | 2 | `~5,50 € / adet` | `OpenLaunch-VCI v1` kartının montaj kutusu | [AliExpress ara](https://www.aliexpress.com/wholesale?SearchText=OBD2+16+pin+male+enclosure+case) |
| 4 | **ST-Link V2 Programlayıcı (SWD)** | 1 | `5 € – 8 €` | `STM32H723` ilk firmware yükleme ve debug | [Amazon.de ara](https://www.amazon.de/s?k=ST-Link+V2+STM32) |
| 5 | **USB-C Data Kablosu (örgü, ekranlı)** | 1 | `6 € – 9 €` | Bilgisayar ↔ VCI bağlantısı | [Amazon.de ara](https://www.amazon.de/s?k=USB-C+Datenkabel+kurz) |
| 6 | **12V 2A Masaüstü Güç Kaynağı + `120Ω` Terminasyon Direnci** | 1 | `10 € – 15 €` | Araçsız masaüstü bench testleri | [Amazon.de ara](https://www.amazon.de/s?k=12V+2A+Netzteil+Hohlstecker) |

> **Özet:** `WP31` kapsamındaki **Delphi DS150E paralel dinleme** testine başlamak için gereken tek acil parça **`~10 €` OBD2 Y-Splitter kablo** (+ elinde yoksa `~22 €` `CANable 2.0 FD`). Kendi kartının **2 adet prototipi** Almanya kapı teslim **`~136 €`**'ya gelir.
