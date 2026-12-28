# OpenLaunch-VCI v1 — 6 Haftalık Tasarım, Üretim & Doğrulama Yol Haritası

| Hafta | Aşama | Çıktı & Doğrulama Kriteri |
|---|---|---|
| **Hafta 1–2** | **KiCad 8 Şema (`schematic`) + LCSC Stok/Fiyat Onayı** | `power.kicad_sch`, `mcu_usb_eth.kicad_sch`, `transceivers.kicad_sch`, `relay_mux.kicad_sch` → **0 ERC hatası** |
| **Hafta 3–4** | **4-Katman PCB Layout (`70 × 50 mm`) + DFM** | `JLC04161H-7628` stackup, `90Ω` USB + `120Ω` CAN diff pair, kesintisiz `GND`, test noktaları → **0 DRC hatası**, Gerber + BOM + CPL dışa aktarım |
| **Hafta 5** | **JLCPCB `EuroPacket (DDP)` Siparişi (2× Prototip)** | **Almanya kapı teslim `~136,41 €`** (8–12 gün, gümrüksüz `%19 MwSt` + AB `€3` HS vergi kasada dahil) |
| **Hafta 6** | **Bring-Up, Firmware & Çapraz Doğrulama** | 1) `ST-Link V2` ile güç/SWD testi (aküden önce `3.3V`/`5V` kontrol)<br>2) `FDCAN1/2/3` loopback + `CANable` çapraz testi<br>3) `L9637D` `5-baud` `KWP1281` / `KWP2000` testi<br>4) `USB Composite` (`gs_usb` + `slcan-fd` + `USB-NCM DoIP`)<br>5) OpenLaunch-TR `openlaunch-cli auto-connect` & `sniff-learn` (`listen-only`) doğrulaması |

> **Sıradaki Somut Adım:** İstersen bir sonraki turda KiCad 8 için **`netlist`/pin-bağlantı matrisini** ve `STM32H723` **Rust (`embassy-stm32`) veya C (`CubeMX` + `TinyUSB`) firmware iskeletini** doğrudan `hardware/openlaunch-vci-v1/` altına oluşturayım.
