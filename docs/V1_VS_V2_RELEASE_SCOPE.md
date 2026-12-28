# OpenLaunch-TR — `v1.0` vs `v2.0` Kapsam Sınırı (Kesin Yol Haritası)

> **Tarih:** 2026-12-28  
> **İlke:** **`v1.0`**, **sunucu token'ı veya SGW bypass kablosu gerektirmeyen** ve **elimizdeki kablo sınırları içinde (`Vgate vLinker FS USB` + `MultiECUScan 6'lı Renkli Adaptör Seti A1–A6` + paralel dinleme için `Delphi DS150E` + `JFIND Y-Splitter`)** çalışan **2024'e kadar (`<2024`) tüm araçları** eksiksiz kapsayan sürümdür.

---

## 1. `v1.0` — Şimdi Bitirdiğimiz Kapsam (`<= 2023/2024`, Token/SGW-Bypass Yok!)

| Özellik / Katman | `v1.0` Durumu |
|---|---|
| **Fiziksel Donanım Sınırı** | `Vgate vLinker FS USB` (HS-CAN `6/14`, MS-CAN `3/11`, 11/29-bit, K-Line Pin `7`, J1850) + `MES A1–A6` (Fiat `B-CAN 50k`, `CAN-C2`, K-Line `1/3/9/12/13`) + `Delphi DS150E` (referans & `Y-Splitter` ile `sniff-learn`) |
| **Yazılım & Protokol Motoru** | ✅ UDS, OBD-II J1979, ISO-TP, KWP2000 (2-byte `0x14` düzeltildi), KWP1281 (sim/PTY), TP 2.0 salt-okunur, DoIP/HSFZ, SLCAN, `J2534-2` pin-mux (`WP30`), `SFD2 Writer` altyapısı (`WP30`), `capture-summary` + `sniff-learn` + `telemetry-sync` (`WP31`) |
| **Güvenlik Kapıları** | ✅ `--mode real` (varsayılan salt-okunur, `0x10 0x02` kalıcı bloklu) · `--allow-clear-dtc` (SHA-256 yedek) · `--allow-write` (`PreflightProfile` `KOEO`/`>=12.5V`/`KOER` + `IoControlGuard`) · `POST /mcp` salt-okunur |
| **Veritabanı (`openlaunch_unified.sqlite`)** | ✅ `2.27 GiB` · `1.83M` tekilleştirilmiş satır · `OBDb` %100 formüllü · `PSA-RE` %99 · `MB CBF` %62.9 · `ecu_topology` `4.633` TX/RX · `0` `"not wired"` · `web_url_ledger` `3.534` URL · `WP32` Fiat IMA/DPF + Ford BMS/EPB + Opel `openLAN93ng` + `audit_local_hidden_routines.py` (aktif koşuyor) |
| **Araştırma Kapsamı (`<= 2024`)** | • **OpenCode `WP33` (6 paralel ajan — çalışıyor):** Renault/Dacia, Fiat kalanlar, PSA/Opel, BMW/MB, Toyota/HKMC, Chery/MG/BYD/Togg<br>• **Antigravity `WP33` (2 paralel ajan — çalışıyor):** Honda + Nissan ve Mazda + Suzuki + Subaru + Mitsubishi + Volvo + JLR |
| **Saha Doğrulaması (`28 Ara – 5 Oca`, TR)** | `vLinker FS USB` + `MES A1–A6` + `JFIND Y-Splitter` ile gerçek araçlarda `--mode real` → `verify-session --promote` (`data/verified_overlay.sqlite`) + `Delphi DS150E` `sniff-learn` (`data/learned_overlay.sqlite`) |

---

## 2. `v2.0` — Bilinçli Olarak Ertelenenler (Sunucu Token'ları, SGW Bypass & Yeni Donanım)

| Kalem | Neden `v2.0`? | `v2.0` Çözüm Yolu (Almanya, 5 Ocak Sonrası) |
|---|---|---|
| **VAG `SFD1` / `SFD2` (`2020–2026`) Yazma/Kodlama** | Asimetrik VW PKI sunucu imzası ister *(okuma/silme `v1.0`'da zaten açık!)* | `Kleingewerbe` + `ODIS-S` veya `WP30` `sfd2-prepare`/`sfd2-write` (`--token-file`/`--auth-cmd`) |
| **Fiat/Alfa/Jeep `2018+` Yazma/Silme (`12+8` SGW)** | Fiziksel `12+8` bypass veya bulut token ister *(okuma `v1.0`'da açık!)* | `12+8` fiş veya `wiTECH 2.0` PassThru |
| **Renault/Dacia/Nissan `2019+` Yazma/Silme (`16+32` SGW)** | Fiziksel `16+32` bypass veya bulut token ister *(okuma `v1.0`'da açık!)* | `16+32` fiş veya `CLIP`/`ADT` PassThru |
| **Mercedes `EZS167/ZenZefi` (`2018+`) & BMW `NCD 2.0` (`2021+`)** | Sunucu sertifikası / imzası ister *(okuma `v1.0`'da açık!)* | `BMW AOS ISTA` (`9 €/saat`) / `Xentry Pass Thru EU` |
| **2023/2024+ `CAN-FD` / `DoIP` / `SW-CAN` / `<2004 KWP1281`** | `vLinker FS USB` donanımında fiziksel olarak yoktur | **`Scanmatik 3`** (`~398 €` `USt-IdNr.` ile) ve/veya **`OpenLaunch-VCI v1` (`STM32H723`, JLCPCB `EuroPacket DDP` `~136 € / 2 prototip`)** |
| **Togg T10X / T10F** | `0` açık OEM verisi + UNECE R155 | Resmi `technical-portal` RMI |
