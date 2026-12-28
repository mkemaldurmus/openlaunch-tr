# OpenLaunch-VCI v1 (`STM32H723VGT6`) — Donanım Tasarım Spesifikasyonu

> **Durum:** Faz 0 — Mimarî & Pinout Dokümanı (Şema/PCB henüz çizilmedi; tüm parça seçimleri [OPENLAUNCH_VCI_V1_BOM_CART.md](../../docs/OPENLAUNCH_VCI_V1_BOM_CART.md) ile birebir uyumlu).  
> **Üretim Hedefi:** `JLCPCB` 4-katman PCBA (`70 × 50 mm`), **`EuroPacket (DDP)`** ile Almanya kapı teslim **2 adet prototip `~136,41 €`**.

## 1. Ana Blok Mimarisi

```text
[Araç OBD2 J1962 16-Pin]
        │
        ├── Pin 16 (+VBAT 8–36V) ──▶ Ters Polarite P-MOS + SMBJ36A TVS + LMR33630 (5V / 3.3V)
        ├── Pin 4/5 (GND)        ──▶ Ortak Referans + USB ESD/TVS Koruma
        │
        ├── 8× Omron G6K-2F-Y-TR (DPDT Sinyal Röle Matrisi — STM32 GPIO kontrollü)
        │     ├── HS-CAN / CAN-FD 1 (Pin 6/14)   ──▶ TCAN1044VDRQ1 #1 ──▶ STM32 FDCAN1
        │     ├── MS-CAN / CAN-FD 2 (Pin 3/11)   ──▶ TCAN1044VDRQ1 #2 ──▶ STM32 FDCAN2
        │     ├── Fiat B-CAN 50k    (Pin 1/9)    ──▶ TCAN1044VDRQ1 #2 (mux)
        │     ├── Fiat CAN-C2/ADAS  (Pin 12/13)  ──▶ TCAN1044VDRQ1 #2 (mux)
        │     ├── GM SW-CAN 33.3k   (Pin 1)      ──▶ NCV7356D1R2G     ──▶ STM32 FDCAN3
        │     ├── K-Line Çoklu Pin  (1,3,7,8,9,12,13,15) ──▶ L9637D #1 ──▶ STM32 USART2 (KWP2000 & donanımsal 5-baud KWP1281)
        │     ├── L-Line            (Pin 15)     ──▶ L9637D #2        ──▶ STM32 USART3
        │     └── DoIP Ethernet     (Pin 3/11/12/13 + Pin 8 Aktivasyon) ──▶ LAN8742A-CZ-TR ──▶ STM32 ETH RMII
        │
        └── [STM32H723VGT6 · 550 MHz Cortex-M7 · LQFP-100]
              ├── USB-C (USB OTG FS/HS): `gs_usb` (SocketCAN-FD) + `slcan-fd` + `USB-NCM DoIP` + `openlaunch_j2534.dll`
              ├── SWD (4-Pin Tag/Header): ST-Link V2 ilk firmware yükleme & debug
              └── 120Ω CAN Terminasyon: Pin-jumper / MOSFET anahtarlı (listen-only modda KAPALI!)
```

## 2. Kritik Donanım Koruma & Tasarım Kuralları
1. **Otomotiv Güç & Yük Atımı (`ISO 7637-2`):**
   - Pin 16 girişinde ters polarite korumalı P-MOSFET (`SI2301`/`AO4407` sınıfı) + `SMBJ36A` (veya `SMCJ36CA`) TVS + `LMR33630` senkron buck regülatör (`5V` röleler için, `AMS1117-3.3` veya `TPS62130` MCU için `3.3V`).
2. **Donanımsal `Listen-Only` (Y-Kablo `Delphi DS150E` Güvenliği):**
   - `TCAN1044V` `STB` (Silent/Listen-Only) pinleri doğrudan STM32 GPIO'suna bağlanacak; `sniff-learn` modunda transceiver TX fiziksel olarak kilitlenir ve **120Ω terminasyon MOSFET'i açık (OFF) kalır**.
3. **VAG `<2004 KWP1281` & Çoklu Pin K-Line:**
   - `L9637D` `510Ω` pull-up direnci + STM32 donanımsal `TIM` mikro-saniye zamanlayıcısı ile `5-baud` init (`0x01`, `0x17`, `0x03` vb.) ve ters-bayt `~byte` el sıkışması kusursuz çalışır.
4. **4-Katman PCB Stackup (`70 × 50 mm`, `1.6 mm` FR-4, `JLC04161H-7628`):**
   - `L1 (Top)`: MCU, USB-C, hızlı sinyaller (`USB D+/D-` `90Ω`, `CAN-H/L` `120Ω` diferansiyel çift).
   - `L2 (Inner 1)`: Kesintisiz `GND` düzlemi.
   - `L3 (Inner 2)`: `3.3V` / `5V` güç düzlemleri (analog/klemens tarafı ayrık).
   - `L4 (Bottom)`: `8× Omron G6K` röle matrisi + `J1962` çıkış pinleri + TVS korumaları.
5. **Test Noktaları (`TP`):** `VBAT`, `5V`, `3V3`, `GND`, `CAN1_H/L`, `CAN2_H/L`, `SWCAN`, `KLINE`, `SWDIO`, `SWCLK`, `NRST`, `BOOT0` (kurtarma düğmesi dahil!).

## 3. STM32H723VGT6 Çevre Birimi Atama Özeti
| Çevre Birimi | Görev |
|---|---|
| `FDCAN1` | HS-CAN / CAN-FD #1 (Pin 6/14) |
| `FDCAN2` | MS-CAN / Fiat B-CAN 50k / CAN-C2 (röle matrisi üzerinden) |
| `FDCAN3` | GM SW-CAN 33.3k (`NCV7356`, Pin 1) |
| `USART2` + `TIM2` | K-Line (`L9637D #1`, `KWP2000` / `KWP1281` 5-baud init) |
| `USART3` | L-Line (`L9637D #2`, Pin 15) |
| `ETH RMII` | DoIP PHY (`LAN8742A-CZ-TR`) |
| `USB_OTG_FS` | Composite Device: `gs_usb` + `CDC-ACM (slcan-fd)` + `USB-NCM (DoIP)` |
| `ADC1` | OBD2 Pin 16 (`VBAT`) gerilim bölücü (`0–36V → 0–3.3V`, `READ_VBATT` + KOEO kontrolü!) |
| `GPIOA/D/E` | 8× Röle bobin sürücü (`ULN2003` veya `BSS138/2N7002` + flywheel diyot) + `LED` (RX/TX/MODE/ERR) |
