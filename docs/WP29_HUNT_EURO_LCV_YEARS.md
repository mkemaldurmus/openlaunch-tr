# WP29 Derin Araştırma Raporu — Avrupa & Ticari Araçlar Yıl/Model Boşlukları (1998–2026)

> **Tarih:** 2026-12-27  
> **Kapsam:** Çok kanallı (`GitHub`, `GitLab`, `Archive.org`, `SourceForge`, `PyPI`, `crates.io`, `npm`, resmi teknik PDF/dokümanlar, çok dilli `TR/DE/FR/IT/PL/RU/ES` kaynaklar) ve yerel `data/` envanteri üzerinden **1998–2026** arası Avrupa binek + hafif ticari araç (LCV) yıl/nesil kesim haritası, **MultiECUScan 6'lı renkli adaptör seti (`A1`–`A6` + `3-Pin`) tam pin × model × yıl × ECU tablosu**, **GM-Opel (`2004–2019`) vs. Stellantis/PSA-Opel (`2019–2026`) + `vLinker FS` SW-CAN uyarısı**, ve **Renault/Dacia, VAG, BMW, Mercedes** net yıl/protokol/donanım matrisi.  
> **Doğrulama & Güvenlik Politikası:** Tüm yerel, sahnelenmiş (`data/staged/wp29_euro_lcv/`) ve açık kaynak veriler **`vehicle_verified: false`** statüsündedir. Hiçbir `.rs` veya `.py` dosyası değiştirilmemiştir; hiçbir paywall, login, CAPTCHA, DRM veya şifreli `.clb`/token duvarı aşılmamıştır.

---

## 1. Yönetici Özeti & Kritik Mühendislik Bulguları

1. **MultiECUScan 6'lı Renkli Adaptör Seti (`A1`–`A6`) + `3-Pin` Tam Çözüldü:**
   - Yerel [`supported_vehicles.json`](file:///home/kemal/Desktop/openlaunch-tr/data/stellantis/multiecuscan/supported_vehicles.json) (520 araç) + `multiecuscan.net` dokümantasyonu çapraz doğrulandı ve [`mes_adapter_pinout_and_models_wp29.json`](file:///home/kemal/Desktop/openlaunch-tr/data/staged/wp29_euro_lcv/mes_adapter_pinout_and_models_wp29.json) üretildi.
   - **Kritik Tuzak 1 (Doblo `263` vs. `K9`):** 2010–2022 `Doblo 263` B-CAN modülleri için **`A3` (Sarı)** + MY2018+ **FCA SGW `12+8`** isterken; **2022–2026 `Doblo III (K9)` tamamen Stellantis/PSA EMP2 (`AEE2010.ev`) mimarisidir** — MultiECUScan Fiat 263 kablosuyla değil, `PyPSADiag` / `psa-re` (`BSI2010_EV`, `IVI`/`NAC`/`RCC`) protokolleriyle konuşur.
   - **Kritik Tuzak 2 (Ducato `244` → `250` → `290` → `290MCA`):** Aynı araç ismi 4 ayrı adaptör topolojisi kullanır: `230` (`3-Pin`), `244` (`A1` ABS + `A2` Airbag), `250` (`ELM` + `A1` ABS/EPS; Minibüs `A3`), `290` (`A3` BCM/Airbag/IPC/PROXI), **`290MCA` / Serie 8–9 (`2021–2026`) = `A5` Mavi (Blind Spot/Air Susp) + `A6` Gri (ABS 9.3/ZF Airbag/EPS/Park) + SGW `12+8`!**
2. **Donanım Uyarısı — `vLinker FS` GM/Opel SW-CAN (Pin 1, 33.3 kbps) DESTEKLEMEZ:**
   - Vgate resmi ürün sayfalarıyla doğrulandı: **`vLinker FS`** (USB/BT, FORScan onaylı) yalnızca **HS-CAN (Pin 6/14)** + **MS-CAN (Pin 3/11, 95.2/125/500 kbps)** + **FEPS 18V** destekler; içinde **SW-CAN / GMLAN (Pin 1, 33.3 kbps, HV wake-up)** alıcı-vericisi **YOKTUR**.
   - 2004–2019 GM-Opel araçlarında (Astra H, Zafira B, Corsa D/E, Vectra C, Insignia A, Astra J) gövde/gösterge/klima/TPMS erişimi için **`vLinker MC+`**, **`vLinker MS`**, **`OBDLink MX+`** veya **`OP-COM`** gerekir.
3. **Stellantis-Opel (`2017/2019–2026`) 1:1 PSA/Fiat Eşleşmesi Doğrulandı:**
   - Yerel [`psa-re/cars/*.yml`](file:///home/kemal/Desktop/openlaunch-tr/data/stellantis/psa-re/cars/K9.yml) üzerinden tam köprü tablosu çıkarıldı ve [`opel_psa_platform_bridge_wp29.json`](file:///home/kemal/Desktop/openlaunch-tr/data/staged/wp29_euro_lcv/opel_psa_platform_bridge_wp29.json) üretildi (`Corsa F`=`P21`, `Mokka B`=`P24`, `Crossland X`=`A88`, `Grandland X`=`P84`, `Grandland II`=`P64`, `Astra L`=`P51`, `Combo E`=`K9`/`Doblo III`, `Vivaro C`=`K0`/`Scudo III`, `Frontera`=`CC24`, **`Movano C` = `X290`/`Ducato III ph2` `FIAT.full` + SGW `12+8`**!).
4. **Çok Kanallı Aramadan İndirilen & Doğrulanan Yeni Açık Veri Setleri (`data/staged/wp29_euro_lcv/`):**
   - **GitLab (`GhostTypes/GMLanDebug`, MIT):** `LsLan.cs` (**164** SW-CAN 33.3k Pin 1 ID) + `HsLan.cs` (**61** HS-CAN 500k ID) = **225 GMLAN arbitration ID** (**222 / 225 SQLite'a göre NET YENİ**).
   - **GitHub (`hjtrbo/GM-ECU-Simulator` A2L paketleri):** AES-128-CBC + gzip çözülerek **37 GM Mode `$1A` A2L DID** (**37/37 NET YENİ**, örn. `0x006D VeEODC_Pct_EngOilLifeLeft`) ve **604 GM Mode `$22` A2L DID** (**567/604 `opel`/`vauxhall` markasına göre NET YENİ**, `gm` ile ID bazında örtüşse de tam A2L `slope/offset/unit` içerir) çıkarıldı.
   - **GitHub (`Ydjin1984/eobd1260-ecu-protocols`, MIT):** **178** K-Line/CAN ECU protokolü, **320** ECU profili, **3.257** çerçeve (Fiat `IAW 4AF/59F/5NF/MJD 6J`, `EDC15C5/C7`, `EDC16C8/C39`, Opel `Simtec`/`Delco`/`MJD`, Renault `Sirius32/34`/`EDC15C2`/`EDC16`, PSA `ME744/SID803`). *Salt K-Line init/framing/seed-key referansıdır; gerçek araçta asla flash yapılmaz.*
   - **GitHub (`ahardkore/GuzziOnBoard` AGPL-3.0 + `jad3675/IAW-16M-Diag` MIT):** Magneti Marelli `IAW 5AM` (39 canlı doğrulanmış KWP2000 kanalı + TPS reset sözleşmesi), `59M`, `7SM`, `15M`, `16M` (1200→7812.5 baud K-Line protokolü) referansları.
   - **Çok Kanallı Paket Keşifleri (Ek Kaynak İndeksleri):** `crates.io` `ds2-protocol` (`opetany93/ds2-protocol`, `no_std` BMW DS2), `npm` `@emdzej/ediabasx-*` (DoIP/HSFZ + KWP2000/KWP1281 + J2534), `SourceForge` `diagkwp` (Lazarus ISO 9141/14230 betikli KWP aracı), `PyPI` `udsoncan v1.26.1` & `odxtools v11.8.0`.

---

## 2. Fiat / Tofaş / FCA Ticari & Binek (1998–2026)

### 2.1 MultiECUScan 6'lı Renkli Adaptör Seti (`A1`–`A6`) + `3-Pin` Tam Pin Şeması

Tüm pasif MultiECUScan adaptörlerinde güç/toprak hatları (**Pin 4 = Şase GND, Pin 5 = Sinyal GND, Pin 16 = +12V**) araçtan cihaza doğrudan geçer (`pass-through`).

| Adaptör Kodu | Renk | Araç Tarafı Pin Eşleşmesi (Tool → Car) | Pin-Switch Karşılığı | Temel Sistemler & Protokol |
|---|---|---|---|---|
| **A1** | **Yeşil** (*Green*) | Tool **Pin 7** (K-Line) → Car **Pin 1, 7, 9, 12** | `P1`, `P9`, `P12` | ABS (Bosch 5.3/5.7/8, Teves MK20/70, Lucas EBC430), Elektrikli Direksiyon (Delphi/TRW/Sagem), Xenon farlar, bazı eski motor/şanzıman/klimalar (Alfa 156/147/166, Ducato 244/250, Doblo 223, Linea, Bravo '07) |
| **A2** | **Kırmızı** (*Red*) | Tool **Pin 7** (K-Line) → Car **Pin 3** | `P3` | Eski nesil K-Line **Airbag / SRS** üniteleri (Autoliv MY99, Breed MY97, Siemens MY99, TRW MY99; Ducato 244, Doblo 223, Bravo/Brava '01, Punto '99) |
| **A3** | **Sarı** (*Yellow*) | Tool **Pin 6** (CAN-H) → Car **Pin 1**; Tool **Pin 14** (CAN-L) → Car **Pin 9**; Tool **Pin 7** → Car **Pin 12** | `P12` (yalnızca Xenon için) | **B-CAN (50 kbps düşük hızlı CAN)**: Body Computer (BCM), Gösterge (IPC), Bakım/Yağ Servis Reset, Klima, Blue&Me, **PROXI Alignment**, Ep-PROXI Airbag, TPMS, Park Sensörü, Xenon (Pin 12). (*Doblo 263, Fiorino/Qubo 225, Ducato 290, Grande Punto/Evo*) |
| **A4** | **Mor** (*Purple*) | Tool **Pin 7** → Car **Pin 7, 8, 11, 13** | `P13` | Özel modüller: **Alfa 159 / Brera / Lancia Delta TPMS (TRW)**, **Lancia Thesis EPB (Lucas) & CDC Süspansiyon (Sachs)**, **Alfa Spider '03 Elektrikli Tavan (Dura)**, Fiat Seicento Elettra şarj cihazı |
| **A5** | **Mavi** (*Blue*) | Tool **Pin 6** (CAN-H) → Car **Pin 3**; Tool **Pin 14** (CAN-L) → Car **Pin 11** | Yok (multiplexed VCI gerekir) | Yeni nesil ikincil **MS/BH-CAN**: **Tipo/Egea 356** (Uconnect 5", Denso Klima, Kör Nokta L/R), **Ducato 290MCA** (Continental Havalı Süspansiyon, Kör Nokta L/R), **500X / Renegade / Giulia / Stelvio** (BCM, IPC, HVAC, Infotainment, CSWM/CRSM, Amplifikatör) |
| **A6** | **Gri** (*Gray*) | Tool **Pin 6** (CAN-H) → Car **Pin 12**; Tool **Pin 14** (CAN-L) → Car **Pin 13** | Yok (multiplexed VCI gerekir) | Yeni nesil ikincil **HS-CAN (C2-CAN)**: **Ducato 290MCA** (`Bosch ABS/ESP 9.3`, `ZF Airbag`, `ZF EPS`, `Park Bosch/SPM`), **Giulia / Stelvio / 500X / Renegade / Tonale** (`Continental ABS MK C1`, `TRW ABS/ESP/EPB`, `Bosch Airbag MY14`, `HALF` kamera, `DASM` radar, `EPS`, `CDCM`) |
| **3-Pin** | **Fiat 3-Pin** | OBD Pin 7 → 3-Pin K-Line; OBD Pin 4/5 → GND; Krokodil +12V → Akü + | Yok | EOBD öncesi 1993–2001 modeller (`Ducato 230`, `Fiorino i.e.`, `Tipo '93`, `Tempra`, `Punto '93–'99`, `Bravo/Brava '95–'99`, `Palio` erken) |

> **Önemli Fark (`OBDLink EX / vLinker FS` vs. `vLinker MS`):** `OBDLink EX` ve `vLinker FS` fiziksel olarak **Pin 6/14** ve **Pin 3/11 (MS-CAN)** arasında geçiş yapar; ancak Fiat **A3 Sarı (Pin 1/9)** veya **A6 Gri (Pin 12/13)** hatlarına geçemez. Bu yüzden elinizdeki **6'lı renkli adaptör seti + ELM/STN + KKL** ikilisi özellikle `A1/A2/A3/A4` ve `A5/A6` hatlarında hâlâ kritik önemdedir (tek kablo alternatifleri yalnızca `CANtieCAR` veya `vLinker MS/Multiecuscan` gibi dahili 16-pin multiplexer cihazlardır).

### 2.2 Fiat / Tofaş Modellerine Göre Yıl × Şasi × Beyin × Adaptör × SGW Matrisi (1998–2026)

Kaynak: [`supported_vehicles.json`](file:///home/kemal/Desktop/openlaunch-tr/data/stellantis/multiecuscan/supported_vehicles.json) & [`mes_adapter_pinout_and_models_wp29.json`](file:///home/kemal/Desktop/openlaunch-tr/data/staged/wp29_euro_lcv/mes_adapter_pinout_and_models_wp29.json) + [`K9.yml`](file:///home/kemal/Desktop/openlaunch-tr/data/stellantis/psa-re/cars/K9.yml).

| Model & Kasa Kodu | Yıl Aralığı | Mimari / Bus | Motor ECU (Doğrudan `ELM` / `KL`) | `A1` (Yeşil) | `A2` (Kırmızı) | `A3` (Sarı) | `A5` (Mavi) / `A6` (Gri) | SGW / Özel Not |
|---|---|---|---|---|---|---|---|---|
| **Doblo I (`119` / `223`)** | 2000–2010 | K-Line + erken B-CAN | `EDC15C7`, `EDC16C39`, `MJD 6JF/6F3`, `IAW 4AF/59F/5NF/5SF`, `Delphi MT27E` (`KL`/`ELM`) | `Teves MK20/MK70 ABS` (`KL`/`ELM` + `A1 P1`) | `Autoliv Airbag MY99` (`KL` + `A2 P3`) | Gerekmez (`BCM 188/188FL`, `IPC`, `Service Reset`, `PROXI` doğrudan `ELM`) | Yok | Türkiye üretimi klasik 223/119 kasa |
| **Doblo II (`152` / `263`)** | 2010–2022 | C-CAN 500k + B-CAN 50k (29-bit/11-bit) | `MJD 6F3/8DF/8F3/9DF`, `EDC16C39/17C49/17C69`, `ME7.9.10/ME17.3.0`, `AdBlue` (`ELM`) | Gerekmez (`Continental MK60EC ABS` doğrudan `ELM`) | Gerekmez | **ZORUNLU:** `BCM Delphi 263/MY15`, `Bosch Airbag 1/2`, `IPC MY09/MY15`, `Service Reset MY09/MY15`, `Blue&Me`/`Uconnect`, `Klima`, `TPMS`, `Park`, `PROXI` | Yok | **MY2018–2022:** FCA **SGW (`12+8` bypass)** gerekir (`scan` açık, `0x14`/`0x2E`/`0x31`/servis reset kilitli) |
| **Doblo III (`K9`)** | 2022–2026 | **Stellantis/PSA EMP2 (`AEE2010.ev`)** | PSA `CMM` (`MD1CS003`, `VD56`, `e-CMP VCU/BMS`) — **Direct `ELM` / `CAN` 500k** | **Kullanılmaz** | **Kullanılmaz** | **Kullanılmaz** | **Kullanılmaz** | **Tamamen PSA/Opel Combo E ikizidir!** `PyPSADiag`/`psa-re` (`BSI2010_EV`) protokolü kullanır |
| **Fiorino / Qubo (`225`)** | 2007–2024 | C-CAN + B-CAN (50k) | `MJD 6F3/8DF/8F3/9DF`, `IAW 5SF8/9GF`, `Valeo TU3` (`ELM`) | Gerekmez (`Bosch ABS 8/9 ESP` doğrudan `ELM`) | Gerekmez (1998 öncesi `Fiorino i.e.` `KL 3-Pin`) | **ZORUNLU:** `BCM Delphi 312`, `Autoliv Airbag MY07`, `IPC`, `Service Reset`, `Blue&Me`, `Park Bosch`, `PROXI` | Yok | Geç MY2018+ modellerde SGW kontrolü önerilir (`12+8`); PSA ikizleri Bipper/Nemo `A9` benzer motor/gövde paylaşır |
| **Ducato (`230`)** | 1994–2002 | K-Line (3-Pin) | `EDC15C7` (`KL/ELM + 3-Pin`) | Yok | Yok | Yok | Yok | Tamamı **`3-Pin` adaptör + KKL** |
| **Ducato (`244`)** | 2002–2006 | K-Line (16-Pin OBD) | `EDC15C7`, `EDC16C39` (`KL/ELM`) | `Bosch ABS 5.3 / ABS 8` (`A1 P1`) | `Siemens Airbag MY99` (`KL + A2 P3`) | Yok | Yok | B-CAN / PROXI yok |
| **Ducato (`250`)** | 2006–2014 | K-Line + B-CAN (50k) | `EDC16C39`, `Visteon 2.2`, `IAW 5SF4` (`KL/ELM`) | `Bosch ABS 8` (`A1 P1`), `SAGEM EPS` (`A1 P12`) | Gerekmez (`TRW Airbag` doğrudan `ELM`) | Standart panelvans `ELM`; **Minibus 16+1** `ABS 8`, `Airbag 2`, `IPC`, `PROXI` için **`A3` / `A3 P12`** | Yok | `X250` (`psa-re/cars/X250.yml` = `FIAT.full` Boxer/Jumper) |
| **Ducato (`290` / `290MCA`)** | 2014–2026 | 29-bit FCA UDS + C1/C2/BH-CAN | `EDC17C69/49/CP52`, `Marelli 8F3/9DF`, `290MCA MD1CS069`, `AdBlue`, `ZF 9HP48`, `DASM`, `HALF` (`ELM`) | Gerekmez | Gerekmez | **`290` (2014–2020):** `BCM 290`, `IPC 290`, `Service Reset 290`, `TRW Airbag MY14`, `PROXI 290`, `TPMS`, `Klima`, `Uconnect` (**`A3`**) | **`290MCA` (2021+):** `A3` kalkar! **`A5` (Mavi):** Air Susp, Blind Spot L/R; **`A6` (Gri):** `Bosch ABS/ESP 9.3`, `ZF Airbag`, `ZF EPS`, `Park Bosch/SPM` | **MY2018+ SGW `12+8` ZORUNLU.** `290MCA` **Opel Movano C** ile birebir aynıdır (`X250FL.yml`) |
| **Egea / Tipo (`356`)** | 2015–2026 | 29-bit FCA UDS (`18DAxxF1`) | `MJD 9DF`, `EDC17C69`, `ME17.3.0`, `IAW 9GF`, `GPEC4/4LM MHEV`, `AdBlue`, `ABS`, `Airbag`, `EPS`, `BCM Marelli/Aptiv`, `IPC`, `Service Reset 356`, `PROXI 356` (`ELM`) | Gerekmez | Gerekmez | Gerekmez | **`A5` (Mavi):** `Uconnect 5"`, `Denso Klima (Oto/Man)`, `Blind Spot L/R` (2021+) | **2015–2017:** SGW yok. **Late 2017/2018–2026:** **FCA SGW (`12+8`)** gerekir (`Body Computer Aptiv MY20` dahil) |
| **Linea (`323`)** | 2007–2018 | C-CAN + B-CAN (50k) | `MJD 6F3/8F3`, `EDC16C39`, `ME7.9.10`, `IAW 5SF/7GF`, `BCM 323`, `Autoliv MY06`, `IPC`, `Service Reset`, `PROXI` (`ELM`/`KL`) | `Bosch ABS 8 / VDC` (`KL/ELM + A1 P1`) | Gerekmez | Gerekmez | Yok | Türkiye üretimi Linea: `A1` ABS hariç tüm gövde/servis doğrudan `ELM` |
| **Grande Punto / Evo (`199`)** | 2005–2018 | C-CAN + B-CAN (50k) | `MJD 6F3/8DF/8F3`, `EDC16C39`, `IAW 5SF3/5SF8/8GMF/8GSF`, `ME7.9.10` (`ELM`) | Gerekmez | Gerekmez | **ZORUNLU:** `BCM Delphi 199/MY09/955`, `Airbag Ep-PROXI`, `IPC`, `Service Reset`, `Blue&Me`, `Klima`, `TPMS`, `Park`, `PROXI` | Yok | `Punto '93–'99` (`3-Pin`), `Punto '99/'03 188` (`KL/ELM + A1/A2`) |
| **Bravo (`198`)** | 2007–2014 | C-CAN + B-CAN (50k) | `EDC16C39/17C49`, `ME7.9.10`, `IAW 7GF/8GMF`, `BCM 198`, `Airbag`, `IPC`, `Service Reset`, `PROXI` (`ELM`) | `Bosch ABS 8` (`A1 P1`), `TRW EPS` (`A1 P9`), `Xenon` (`A1 P12`) | Gerekmez (`Bravo '01` `A2 P3`) | `TRW EPS (3)` & `Xenon` (2014: `A3 P12`) | Yok | — |

### 2.3 Açık Kaynak Fiat / Magneti Marelli KWP2000 & K-Line Protokol Bulguları

Çok kanallı tarama sonunda Fiat/Alfa/FCA K-Line/UDS ekosisteminin açık kaynak sınırı kesinleştirildi:
- **Doğrulanmış Açık Kaynaklar (`data/staged/wp29_euro_lcv/`):**
  - [`eobd1260_protocols/`](file:///home/kemal/Desktop/openlaunch-tr/data/staged/wp29_euro_lcv/eobd1260_protocols/protocols-database.json) (`Ydjin1984/eobd1260-ecu-protocols`, **MIT**): `IAW 49F/4EF`, `IAW 4AF/59F`, `IAW 5NF`, `IAW MJD 6J`, `EDC15C5/C6/C7`, `EDC16C8/C9/C39`, `ME7.3H4` için K-Line slow/fast-init ve seed-key referans çerçeveleri (*yalnızca protokol referansı*).
  - [`marelli_kline_refs/`](file:///home/kemal/Desktop/openlaunch-tr/data/staged/wp29_euro_lcv/marelli_kline_refs/guzzionboard_5am.json) (`ahardkore/GuzziOnBoard` + `jad3675/IAW-16M-Diag`, **MIT**):
    - `IAW 16M` (Punto/Cinquecento `16F`/`18FD` ailesi akrabası): `1200 baud` wake-up (`0x55` + 4 key byte + checksum), `0F AA CC` (110 ms aralıklı yanıt), ardından `7812.5 baud` tek-byte komut (`0x01..0x30`).
    - `IAW 5AM` / `59M` / `7SM`: KWP2000 fast-init (`10400 baud`), `0x1A 0x80` kimlik bloğu, `0x21` lokal DID okuma (39 aktif canlı kanal), `0x18` DTC okuma.
  - Yerel [`fca_uds_write_routines_wp28.json`](file:///home/kemal/Desktop/openlaunch-tr/data/stellantis/wp28_proxi_hunt/fca_uds_write_routines_wp28.json) + `gaucho1978/BACCAble` (`MM10JA` `0x27` Level 1 algoritması, test vektörü doğrulanmış).
- **Dürüst Boşluk:** MultiECUScan/AlfaOBD içindeki **`MJD 6F3/8F3/9DF` IMA enjektör yazma (`0x2E`/`0x3B`)**, **Oil Degradation Reset (`P119F`/`P1541` önleme)** ve **MJD/EDC17 DPF zorunlu rejenerasyon (`0x31`)** ham hex komutları hiçbir açık GitHub/GitLab/Codeberg/SourceForge/Archive.org deposunda yayınlanmamıştır. Bu komutlar yalnızca gerçek araçta `CANable` + Y-splitter ile yasal MES/AlfaOBD oturumu dinlenerek çıkarılabilir.

---

## 3. PSA & Opel Nesil Ayrımı (2004–2026)

### 3.1 GM Dönemi Opel (2004–2019) — Bus, Pin, Baudrate & `vLinker FS` Gerçeği

| Model & Nesil | Yıl | Mimari | HS-CAN (Pin 6/14) | MS-CAN (Pin 3/11) | SW-CAN / GMLAN (Pin 1) | `vLinker FS` Yeterliliği |
|---|---|---|---|---|---|---|
| **Corsa D** | 2006–2014 | GM Gamma / SCCS (Fiat Punto 199 ortak) | 500 kbps (ECM, ABS/ESP, EPS) | **95.238 kbps** (DIS/GID/CID, EHU, Klima, IPC) | **33.3 kbps** (BCM, IPC, SDM Airbag, Gövde; HV wake-up) | **YETERSİZ:** Pin 6/14 + MS-CAN okur; **Pin 1 SW-CAN okuyamaz!** |
| **Astra H / Zafira B** | 2004–2014 | GM Delta | 500 kbps (`7E0→7E8/5E8` ECM, TCM, ABS, EHPS) | **95.238 kbps** (DIS, EHU, ECC/SAC, UHP, DAB) | **33.3 kbps** (CIM, IPC, REC, UEC, SDM, PAS) | **YETERSİZ:** Pin 1 SW-CAN yok! (`Zafira_LSCAN.dbc` + `GMLanDebug` Pin 1) |
| **Vectra C / Signum** | 2002–2008 | GM Epsilon | 500 kbps | **95.238 kbps** | **33.3 kbps** (CIM, BCM, DDM, PDM) | **YETERSİZ:** Pin 1 SW-CAN yok |
| **Insignia A / Astra J / Mokka (X) / Meriva B / Zafira C / Corsa E** | 2009–2019 | GM Global A / Gamma II | 500 kbps (`7E0→7E8` ECM, TCM, ABS/EPB, EPS) | Bazı donanımlarda 95.2/125/500k ayrımı | **33.3 kbps** (BCM `0x244/0x641`, IPC, HVAC, PDM/DDM, Radyo/HMI) | **YETERSİZ:** Motor/ABS okur ama gövde/IPC/klima (**Pin 1 SW-CAN**) için **`vLinker MC+` / `vLinker MS` / `OBDLink MX+` / `OP-COM`** şart! |
| **Astra K / Insignia B** | 2015–2021 | GM D2XX / E2XX (Global A/B geçiş) | 500 kbps (ECM, TCM, ABS, EPS) | 500k / 125k (varyanta göre) | **33.3 kbps** (BCM, gövde, HMI/IPC) + bazı 2020+ E2XX MY'lerde gateway koruması | **Kısmi:** Motor/ABS evet; Pin 1 SW-CAN modülleri için **`vLinker MC+` / `vLinker MS` / `OP-COM` / `GDS2`** gerekir |

#### GM / GMW3110 Açık Protokol Rutinleri & Yeni İndirilen Veriler
- **GMW3110 Temel Servisleri (500k HS-CAN & 33.3k SW-CAN):**
  - `$10`: Session Control (`01` default, `02` programming, `03` extended)
  - `$1A`: `ReadDataByIdentifier` (1-byte DID; yeni indirilen `gm_mode1a_a2l.csv` içinde **37 A2L DID** — örn. **`0x006D` `VeEODC_Pct_EngOilLifeLeft`**, `0x0090` VIN)
  - `$22`: `ReadDataByParameterIdentifier` (2-byte DID; `gm_mode22_a2l.csv` **604 DID**; ayrıca yerel `astra_h` `Z20LEH` & `Astra J A17DTJ` `223275/223274/223035/223277` DPF PID'leri mevcut)
  - `$AA`: `ReadDataByPacketIdentifier` (DPID akışı — yerel `CAN-analysis.xlsx` `$03..$32`, `7E0→5E8`)
  - `$A9`: `ReadDiagnosticInformation` (GMLAN DTC okuma, status mask `$81`/`$82`)
  - `$04` / `$14`: DTC silme (`0x04` OBD / `0x14 FF 00` veya `0x14 FF FF FF`)
  - `$3B`: `WriteDataByIdentifier` (ör. Yağ Ömrü Sıfırlama / variant config; yerel `astra-h-public/ls_defines.h` içinde `0x3B` referansı doğrulandı)
  - `$AE`: `DeviceControl` (CPID aktüatör testi — yerel `astra-h-public/utils.ino` içinde `0x255: 05 AE 06 01 ...` doğrulandı)
- **Dürüst Boşluk (GM-Opel):** Open-source kaynaklarda Astra J/K & Insignia A/B dizel (`A17DTJ`, `A20DTH`, `B16DTH`, `B20DTH`) için **`$AE` / `$31` zorunlu DPF rejenerasyon** ve **`$3B` Oil Life Reset** tam 16-bit DID/CPID paketleri açıkça yayınlanmamıştır (OP-COM / GDS2 içinde kapalıdır).

### 3.2 Stellantis Dönemi Opel (2017/2019–2026) — 1:1 PSA / Fiat Eşleşme Tablosu

Kaynak: [`opel_psa_platform_bridge_wp29.json`](file:///home/kemal/Desktop/openlaunch-tr/data/staged/wp29_euro_lcv/opel_psa_platform_bridge_wp29.json) (doğrudan [`data/stellantis/psa-re/cars/*.yml`](file:///home/kemal/Desktop/openlaunch-tr/data/stellantis/psa-re/cars/P2.yml) dosyalarından çıkarılmıştır).

| Opel Modeli | Yıl | Opel Proje Kodu | PSA / Fiat Birebir Kardeşi | Platform & Mimari | `psa-re-parsed` / `PyPSADiag` ECU Karşılığı & Teşhis Yolu |
|---|---|---|---|---|---|
| **Crossland / Crossland X** | 2017–2024 | `P17` | Citroën C3 Aircross (`A88`) | **PF1** · `AEE2010.ev` | `BSI2010_EV`, `NAC`/`RCC`, `ESP90`, `CMM_VD56`/`MD1CS003`/`EDC17C60` — **Doğrudan `PyPSADiag` + `psa-re-parsed`!** |
| **Grandland X** | 2017–2024 | `P1U0` (`P1UO`) | Peugeot 3008 II (`P84`) / 5008 II (`P87`) | **EMP2** · `AEE2010.ev` | `BSI2010_EV`, `NAC`/`RCC`, `ESP90`, `FSE`, `CVM_2` — **Doğrudan `PyPSADiag` + `psa-re-parsed`!** |
| **Combo E (Life/Cargo)** | 2018–2026 | `K9` | Peugeot Rifter/Partner III, Citroën Berlingo III, **Fiat Doblo III (`K9`, 2022+)** | **EMP2 + B9** · `AEE2010.ev` | `BSI2010_EV`, `NAC`/`RCC`/`IVI`, `CLUSTER_UDS` — **Doğrudan `PyPSADiag` + `psa-re-parsed`!** |
| **Vivaro C / Zafira Life** | 2019–2026 | `K0` | Peugeot Expert III/Traveller, Citroën Jumpy III/SpaceTourer, **Fiat Scudo III (`K0`, 2022+)** | **EMP2** · `AEE2010.ev` | `BSI2010_EV`, `ARTIV_UDS`, `ESP90`, `MD1CS003` — **Doğrudan `PyPSADiag` + `psa-re-parsed`!** |
| **Corsa F / Corsa-e** | 2019–2026 | `P2J0` (`P2JO`) | Peugeot 208 II / e-208 (`P21`) | **CMP / e-CMP** · `AEE2010.ev` | `BSI2010_EV`, `NAC`/`RCC`/`IVI` + `corsa_e_pids.json` (`BMS 6B4/694`, `VCU 6A2/682`, `MCU 6A6/686`, `OBC 590/58F`) |
| **Mokka B / Mokka-e** | 2020–2026 | `P2Q0` (`P2QO`) | Peugeot 2008 II / e-2008 (`P24`), Fiat 600 | **CMP / e-CMP** · `AEE2010.ev` | `BSI2010_EV`, `IVI`/`NAC`, e-CMP BMS/VCU/MCU/OBC |
| **Astra L / Sports Tourer** | 2021–2026 | `OV51` / `OV52` | Peugeot 308 III (`P51`/`P52`), 408 II (`P54`), DS 4 II (`D41`) | **EMP2 V3** · `NEA2020.full` | **Yeni Nesil `NEA2020`:** Yeni `BSI`/`IVI`/DoIP-benzeri UDS mimarisi; eski `BSI2010_EV` telecoding listeleri birebir uymaz |
| **Grandland II** | 2024–2026 | `OV64` | Peugeot 3008 III (`P64`) / 5008 III (`P74`) | **STLA Medium** · `NEA2020.full` | `NEA2020.full` (DoIP/yeni nesil UDS/SGW; `psa-re` yalnızca node listesi içerir, DID tablosu sınırlı) |
| **Frontera** | 2024–2026 | `OV24` | Citroën C3 Aircross II (`CC24`), Fiat Grande Panda | **Smart Car** · `AEE2010.full` / `.electric` | Sadeleştirilmiş `AEE2010` node seti (`BSI`, `CMM`, `ABS`, `DAE`, EV `VCU/OBC/TBMU`) |
| **Movano C** | 2021–2026 | **`X290`** | **Fiat Ducato III ph2 (`X290`/`290MCA`)**, Peugeot Boxer ph2, Citroën Jumper ph2 | **Sevel / Fiat X290** · **`FIAT.full`** | **PSA BSI DEĞİL, FIAT BCM!** 29-bit FCA UDS (`BCM`, `IPC`, `MD1CS069`/`DCM71_F`, **`SGW 12+8`** + geç 290MCA'da `A5/A6`)! (*Movano A/B Renault Master II/III idi*) |
| **Rocks-e** | 2021–2026 | `AMI` | Citroën Ami, Fiat Topolino | **Quadricycle** | `Ami_Rocks-e.dbc` (`data/stellantis/wp23_deep_hunt/`) |

---

## 4. Renault / Dacia, VAG, BMW, Mercedes Yıl/Nesil Kesimleri (1998–2026)

### 4.1 Renault / Dacia (1998–2026) & SGW (`16+32`) + `DFxxx` Gerçeği

| Dönem / Nesil | Örnek Modeller & Kesim Yılları | Protokol & Bus | SGW (`16+32`) Durumu | Okuma / Silme / Servis / Kodlama Durumu |
|---|---|---|---|---|
| **1998–2005 (K-Line / İlk CAN)** | Clio II, Megane I/erken II, Kangoo I, Symbol I, Duster I erken | ISO 9141 / KWP2000 (Pin 7, `10400 baud`) + erken 250k/500k CAN | **Yok** | `ddt4all` + `pyren` XML (`0x21`, `0x1A`, `0x14 FF 00` — **2-byte KWP!**) tam açık |
| **2005–2019 (CAN 500k / UDS)** | Clio III/IV, Megane II/III/IV Ph1 (2016–2019), Fluence, Duster I/II Ph1 (2018–2020), Sandero/Logan I/II, Kadjar, Talisman, Trafic III Ph1, Master III | 11-bit CAN 500k (Pin 6/14) + Media/Multimedia CAN (Pin 12/13, R-Link/MediaNav için çapraz kablo gerekir!) | **Yok** | **Tam açık (`data/ddt4all`):** 5.674 ECU tanımı, yağ reset (`31 01 50 02 00`), EPB (`31 11 00` / `31 12 00`), SAS (`31 02 00 00`), enjektör IMA (`2E C1 13`), gizli özellik (`0x2E`/`0x3B`) |
| **2019/2020–2026 (CMF-B / CMF-C/D + SGW)** | **Clio V** (2019+), **Captur II** (2019+), **Megane IV Ph2** (2020+), **Arkana** (2020+), **Sandero III / Logan III / Taliant / Jogger** (2021+), **Duster II Ph2** (2021–2024) & **Duster III** (2024+), **Kangoo III** (2021+), **Austral / Espace VI / Rafale** (2022+), **Trafic III Ph2** (2022+), **Master IV** (2024+) | CAN 500k + **CAN-FD** (Austral/Duster III/Rafale/Master IV CMF-EV/CMF-C/D yeni modüller) + **Renault Gateway (SGW)** | **SGW VAR (`16+32` Bypass Kablosu veya Online Renault Token ŞART)** | **OBD portundan:** Yalnızca salt-okunur teşhis (`0x19` DTC, `0x22` canlı veri) serbest; `0x14` DTC silme, `0x2E` yazma, `0x31` yağ/DPF/EPB sıfırlama **`NRC 0x33` / bloklu**. **`16+32` kablo** doğrudan BCM/SGW arkasına takıldığında yazma/sıfırlama açılır |

- **`DFxxx` Arıza Kodu Eksikliği Hakkında Dürüst Teşhis:**
  - Yerel envanterde sadece `61` adet `DFxxx ↔ Pxxxx` eşleşmesi vardır ([`renault_df_dtc_pcode_leverandco.json`](file:///home/kemal/Desktop/openlaunch-tr/data/renault/renault_df_dtc_pcode_leverandco.json)). GitHub/GitLab/Archive.org/SourceForge'da tam toplu `DF001..DF1500` JSON/CSV tablosu **yoktur**, çünkü Renault CLIP'te `DFxxx` numaraları **ECU ailesine bağlıdır** (ör. `DF001` Enjeksiyonda `P0115` Su Sıcaklık Sensörü iken, Airbag'de `SRS Beyin İç Hatası`, ABS'de `Sol Ön Tekerlek Sensörü`'dür). Dolayısıyla OpenLaunch TR'de `DFxxx` tablosu oluşturulacaksa `(ecu_family, df_code)` bileşik anahtarıyla tutulmalı ve CLIP/Revue Technique kaynaklarından veya gerçek araç oturumlarından toplanmalıdır.

### 4.2 VAG (VW / Audi / Skoda / SEAT, 1998–2026)

| Dönem | Yıl & Platform / Örnek Modeller | Protokol & Taşıyıcı | Donanım Gereksinimi | Okuma / Silme / Servis / Kodlama Sınırı |
|---|---|---|---|---|
| **Nesil 1: KWP1281** | **1994–2004** (Golf 3 / erken Golf 4 `1J`, Passat `B4/B5`, Audi `A3 8L`, `A4 B5`, Octavia 1 `1U`, Fabia 1 erken) | **KWP1281** over K-Line (Pin 7, 9600/10400 baud, 5-baud slow init, sürekli ACK/blok döngüsü) | **FTDI KKL (FT232RL)** veya uyumlu `SerialKwpLink` (**ELM327 KWP1281 DESTEKLEMEZ!**) | `0x07` DTC okuma, `0x05` silme, `0x29` ölçüm bloğu, `0x04` Basic Settings, `0x2A` Adaptasyon, `0x10` Kodlama (**açık, login 5 haneli PIN**) |
| **Nesil 2: KWP2000 + TP 2.0** | **2002–2012** (Golf 5 `1K`, erken Golf 6, Passat `B6` / erken `B7`, Jetta `1K`, Caddy `2K`, Transporter `T5`, Audi `A3 8P`, `A4 B7`, Octavia 2 `1Z`, Leon `1P`) | K-Line KWP2000 (erken motor) + **VW TP 2.0** over CAN 500k (Pin 6/14, Gateway `0x19` üzerinden dinamik kanal açma `0x200`) | `ELM327`/`STN` (raw CAN `ATMA`/`ATSH` ile) veya `vLinker FS` / `OBDLink EX` / `CANable` | Uzun Kodlama (Long Coding `0x1A`/`0x3B`), Adaptasyon kanalları, Basic Settings (EPB `Group 006/007`, TBA/SAS `Group 060`) **tam açık** |
| **Nesil 3: UDS / ASAM-ODX** | **2009–2019** (Golf 6 geç / Golf 7 `5G`, Passat `B8`, Polo `AW`, T-Roc, Tiguan, Audi `A3 8V`, `A4 B8/B9`, Octavia 3 `5E`, Leon `5F` — **PQ35 geç / MLB / MQB**) | **UDS (ISO 14229)** over ISO-TP CAN 500k (2015+ Gateway `19` Diagnostic Firewall: **kaput açık olmalı**) | `vLinker FS` / `OBDLink EX` / `CANable` / `J2534` | Okuma, silme, servis sıfırlama (`IDE00342`/`IDE00545`), DPF (`IDE00430`), EPB (`IDE03330/03331`), akü (`IDE01835`), kodlama **tam açık** (`0x27` SA2 algoritmaları ile; ham DID'ler ODX konteynerinden çözülür!) |
| **Nesil 4: SFD1** | **2020–2023** (Golf 8, Octavia 4 `NX`, Leon 4 `KL`, Audi `A3 8Y`, Caddy 5, `ID.3/ID.4` erken **MQB-Evo / MEB**) | UDS over **CAN / CAN-FD / DoIP** (`100BASE-TX` Ethernet Pin 3/11-12/13, aktivasyon direnci) + **SFD Gen 1** | **DoIP / CAN-FD** destekli arayüz (Linux SocketCAN-FD, Windows J2534-2 / CANable 2.0 / DoIP ENET) | **Okuma (`0x19`, `0x22`) kaput açıkken SERBEST.** Yazma/kodlama/adaptasyon/bazı temel ayarlar **90 dakikalık VW imzalı SFD token** ister (çevrimdışı keygen matematiksel olarak imkânsız; yalnızca kullanıcı token yapıştırma akışı) |
| **Nesil 5: SFD2 + UNECE** | **2024–2026** (Golf 8.5, Passat `B9`, Tiguan 3, Octavia 4 FL, Audi `Q6 e-tron`/`A5 B10` — `PR-NI1/NI7/NI8/NI9`, ODX `...UNECE`) | **SFD2 (per-payload imza)** + SFD1 + **CAN-FD + DoIP** | DoIP + CAN-FD zorunlu | **Okuma (`0x19`, `0x22`) hâlâ SERBEST.** Tek bitlik kodlama/kalibrasyon yazımı dahi **VW sunucu imzalı SFD2 payload checksum** ister (`vehicle_verified: false`, 0 açık kaynak bypass) |

### 4.3 BMW / Mini (1996–2026)

| Dönem | Yıl & Şasi | Protokol & Fiziksel Hat | Donanım | Kabiliyet & Kısıtlar |
|---|---|---|---|---|
| **Nesil 1: ADS / DS2 (20-Pin + OBD)** | **1996–2001** (E36, erken E38/E39/E46, Z3) | **DS2** (9600 baud K-Line, motor kaputu içi **20-pin yuvarlak soket** veya erken OBD) | `FTDI K+DCAN` + **20-Pin adaptör** (`crates.io` `ds2-protocol`!) | Okuma, silme, canlı veri (MS41/MS42/MS43/M52) — K-Line pin 7/8 köprüsü gerekir |
| **Nesil 2: K-Line / KWP2000** | **2001 – 03/2007** (E46 geç, E53, erken E60/E65/E83/E87/E90, R50/R53) | KWP2000 / EDIABAS K-Line (`10400 baud` Pin 7/8 köprülü) | **K+DCAN kablo (Pin 7–8 birleşik)** | SGBD `.prg` (INPA/NCSExpert/Tool32) tam açık (`bmw.sqlite` + `bmw-advanced-tools` yerel) |
| **Nesil 3: D-CAN** | **03/2007 – 2013** (LCI E60/E65/E70/E8x/E9x, R56) | **D-CAN 500 kbps** (Pin 6/14, `29-bit` / ISO-TP veya BMW özel `0x6F1` gateway) | **K+DCAN kablo (Pin 7–8 ayrık!)** veya `OBDLink EX` / `vLinker FS` | Okuma, silme, `CBS_RESET`, `STEUERN_BATTERIETAUSCH_REGISTRIEREN`, `STEUERN_REGENERATION`, NCS FDL kodlama **tam açık** |
| **Nesil 4: ENET / HSFZ + UDS** | **2010–2021** (F-serisi `F10/F20/F30/F15`, erken G-serisi `G30/G20/G05`, `I01`, `F56`) | **HSFZ over Ethernet (ENET)** — UDP `6811` araç keşfi + **TCP `6801`** ZGW/BDC yönlendirmesi (`@emdzej/ediabasx-protocol-doip` + `wp28-A`) | **Basit pasif ENET RJ45 kablo** (510 Ω aktivasyon direnci Pin 8→GND) | Okuma, silme, CBS reset, akü kaydı, FDL kodlama (CAFD haritaları `bmw.sqlite` `fdl_code` içinde) **açık** |
| **Nesil 5: Secure Coding 2.0 (NCD 2.0)** | **2021/2022–2026** (G20 LCI, G05 LCI, G60, G70, U11, iX `I20` — ~%95 modül) | ENET HSFZ / DoIP + **NCD 2.0 sunucu imzalı şifreli CAFD** | ENET / ICOM Next | **Okuma (`0x19`, `0x22`) & temel servisler SERBEST.** FDL kodlama yalnızca BMW sunucusunun VIN+FA bazlı imzaladığı çevrimiçi **NCD 2.0** dosyasıyla yapılabilir |

### 4.4 Mercedes-Benz / Smart (1998–2026)

| Dönem | Yıl & Şasi | Protokol & Fiziksel Hat | Donanım | Kabiliyet & Kısıtlar |
|---|---|---|---|---|
| **Nesil 1: 38-Pin Multiplexer** | **1994–2001** (`W202`, `W210`, `W140`, erken `W163`, `W638`, Sprinter `W901–W905` 14-Pin) | Çoklu K-Line (motor kaputu içi **38-pin** veya Ticari **14-pin** yuvarlak soket, ECU başına ayrı pin) | Pin multiplexer (C3/C4 veya tek-pin kablo) | KWP/HHT-WIN; standart 16-pin OBD yoktur |
| **Nesil 2: K-Line + CAN** | **2001–2008** (`W203`, `W209`, `W211`, `W219`, `W164` erken, `W906` Sprinter erken) | K-Line (Pin 7/1/8/9/11/12/13) + CAN (Pin 6/14) | `vLinker FS` / `OBDLink EX` yalnızca motor/şanzıman CAN; tüm K-Line modüller için K-Line multiplexer/J2534 | KWP2000 + `w203-canbus` / `wican-w906` CAN/UDS-KWP haritası yerel mevcut |
| **Nesil 3: UDS / CBF** | **2007–2018** (`W204`, `W212`, `W207`, `W176`, `W246`, `W166`, `W447`, `W906` geç) | **UDS (ISO 14229)** over CAN 500k (Pin 6/14, `CGW` üzerinden) | `OBDLink EX` / `vLinker FS` / `CANable` / `J2534` (Not: W906 `EZS` uyandırma için `7E0: 3E 00` gerekebilir) | Okuma, silme, **Gölge hata silme (`31 01 FF 02/04`)**, **ASSYST (`IC_204` `2E 02 08..0C`)**, **Akü reset (`SAMR_231` `2E 05 62 00`)**, **OM651/CRD3 (`35+` DID)** — 21 `.cbf` dosyası + `SeedKey` yerel |
| **Nesil 4: EZS167 / DoIP / ZenZefi** | **2018–2026** (`W205` FL, `W213` FL, `W167/X167`, `W206`, `W223`, `X254`, `W907/VS30` Sprinter) | **UDS over CAN-FD + DoIP (ISO 13400)** + **`EZS167` Firewall** + **ZenZefi (Star3/DCS sertifikaları)** | **DoIP / C6 / ENET** (yeni Xentry/DTS Monaco + ZenZefi) | **Okuma (`0x19`, `0x22`) SERBEST.** Yazma, kodlama, bazı aktif testler ve gateway kilidi açma için **EZS167/ZenZefi sunucu sertifikası** şart; `.smr-d` dosyaları şifreli/kapalıdır |

---

## 5. Doğrulanmış Yeni Kaynaklar & Yerel Envanter Özeti

| # | Marka / Kapsam | Veri Tipi | Kaynak URL & Kanal | Lisans | Doğrulanan İçerik & Sayım | SQLite Deltası / Boşluk | Kaydedilen Yol (`data/staged/wp29_euro_lcv/`) |
|---|---|---|---|---|---|---|---|
| 1 | **GM / Opel (`2004–2019`)** | **GMLAN SW-CAN & HS-CAN ID Sözlüğü** (C# + JSON) | `https://gitlab.com/GhostTypes/GMLanDebug` (**GitLab**) | `MIT` | `LsLan.cs` (**164** Pin 1 `33.3 kbps` SW-CAN ID) + `HsLan.cs` (**61** `500 kbps` HS-CAN ID) = **225 ID** | **+222 / 225 NET YENİ** CAN arbitration ID (`gm`/`opel`/`vauxhall`) | `gmlan_debug/{LsLan.cs,HsLan.cs,gmlan_ids_gitlab.json}` |
| 2 | **GM / Opel (`2004–2019`)** | **GMW3110 Mode `$1A` & `$22` A2L DIDs** (CSV) | `https://github.com/hjtrbo/GM-ECU-Simulator` (`Common/Pids/Mode{1A,22}Library.bin`, **GitHub**) | `unlicensed-public-github` | **37 Mode `$1A` DID** (`0x006D` Oil Life Left, `0x0090` VIN) + **604 Mode `$22` DID** (tam A2L `slope/offset/unit`) | Mode `$1A`: **+37 / 37 NET YENİ**; Mode `$22`: **+567 / 604 `opel`/`vauxhall` için yeni** (`gm` ile ID örtüşmesi var) | `gm_a2l_pids/{gm_mode1a_a2l.csv,gm_mode22_a2l.csv}` |
| 3 | **Fiat / Opel / Renault / PSA / VAG / BMW / MB (`1998–2008`)** | **K-Line / CAN ECU Protokol & Çerçeve Veritabanı** (JSON/MD) | `https://github.com/Ydjin1984/eobd1260-ecu-protocols` (**GitHub**, RU) | `MIT` | **178** ECU protokolü, **320** ECU profili, **3.257** çerçeve (`IAW 4AF/59F/5NF/MJD 6J`, `EDC15/16`, `Simtec`, `Sirius32/34`) | K-Line init, framing & seed-key referansı (*asla flash yapılmaz*) | `eobd1260_protocols/{protocols-database.json,ecu-profiles.json,FINDINGS.md}` |
| 4 | **Magneti Marelli `IAW`** | **K-Line KWP2000 & `1200→7812.5` Protokol Referansları** | `https://github.com/ahardkore/GuzziOnBoard` (`AGPL-3.0`) + `https://github.com/jad3675/IAW-16M-Diag` (`MIT`) (**GitHub**) | `AGPL-3.0` / `MIT` | `5am.json` (39 canlı KWP2000 kanalı), `59m.json`, `7sm.json`, `15m.json`, `16m.json`, `Ecu16M.kt`, `HANDSHAKE_PROTOCOLS.md` | Marelli `IAW` K-Line el sıkışma & TPS reset güvenlik kalıbı | `marelli_kline_refs/*` |
| 5 | **Fiat / Alfa / Jeep / Lancia (`1993–2026`)** | **6'lı Adaptör Pinout & 520 Araç ECU Matrisi** (JSON) | Yerel `supported_vehicles.json` + `multiecuscan.net` (**Local + Vendor Web**) | `public-vendor-doc` | **520** araçtan hedef TR/AB modeller (`Doblo/Fiorino/Ducato/Tipo/Linea/Punto/Bravo/159/Giulia/Stelvio`) + `A1..A6` pin şeması | `A1`–`A6` & `3-Pin` adaptör kuralları makine-okunur JSON'a çevrildi | `mes_adapter_pinout_and_models_wp29.json` |
| 6 | **Stellantis Opel & Fiat LCV (`2016–2026`)** | **1:1 PSA / Fiat Platform & ECU Köprüsü** (JSON) | Yerel `data/stellantis/psa-re/cars/*.yml` (**Local Apache-2.0**) | `Apache-2.0` | **11** Opel/Fiat model ailesi (`Corsa F`, `Mokka B`, `Astra L`, `Crossland`, `Grandland I/II`, `Combo E`/`Doblo K9`, `Vivaro C`/`Scudo K0`, `Frontera`, `Movano C`/`Ducato X290`) | PSA `psa-re-parsed` & `PyPSADiag` ile birebir bağ kurar | `opel_psa_platform_bridge_wp29.json` |
| 7 | **Ek Paket Ekosistemi (Referans)** | `crates.io` / `npm` / `PyPI` / `SourceForge` | `ds2-protocol` (`crates.io`), `@emdzej/ediabasx-*` (`npm`), `udsoncan v1.26.1` & `odxtools v11.8.0` (`PyPI`), `diagkwp` (`SourceForge`) | `MIT` / `GPL` | BMW DS2 `no_std`, EdiabasX DoIP/HSFZ/KWP/J2534, ODX/UDS araçları | Protokol çapraz-test & konteyner ayrıştırma referansı | — |

---

## 6. Zorunlu Ölü-Uç Kayıt Defteri (Dead-End Ledger — 2026-12-27)

| Hedef / OEM | URL / Sorgu | Kanal | Durum / Neden | Tarih |
|---|---|---|---|---|
| **Fiat `MJD 6F3/8F3/9DF` IMA / DPF `0x31` & Oil Degradation ham hex** | GitHub (`fiat kline`, `iaw59f`), GitLab (`fiat kline`, `multiecuscan`), SourceForge (`fiat obd`, `iaw diag`, `guzzidiag`), Archive.org | Çok kanallı | **0 açık ham `0x31`/`0x2E` routine tablosu** (yalnızca MultiECUScan/AlfaOBD kapalı ikililerinde). Gerçek araçta Y-splitter + `CANable` yakalaması gerekir | 2026-12-27 |
| **Renault tam `DF001`–`DF1500` toplu JSON/CSV** | GitHub, GitLab (`renault df`), `ecuworks.com.tr/renault-ariza-kodlari-df-kodlari-tam-liste/` (404), `ecuworks.com.tr/sitemap_index.xml` (404), `obd2.su/renault-df-codes/` (timeout), `autodiag94.fr/codes-defaut-renault/` (404), `scribd.com` | Web / GitHub / GitLab | Toplu indirilebilir `DFxxx` sözlüğü yok; `scribd.com` paywall/login nedeniyle atlandı; yalnızca `leverandco` (**61** `DFxxx`) yerel mevcut (`DF` kodları ECU ailesine bağlıdır) | 2026-12-27 |
| **Opel GM (`Astra J/K`, `Insignia A/B`) `$AE`/`$31` DPF & `$3B` Oil Reset ham hex** | GitLab (`gmw3110` = 0), GitHub (`opel astra insignia dpf uds` = 0), PyPI (`gmlan` = 404, `kwp2000` = 404), `crates.io` (`gmlan` = 0, `hsfz` = 0, `kwp1281` = 0) | Çok kanallı | Açık GMW3110 servis listeleri (`$1A`/`$22`/`$AA`) mevcut olsa da Opel dizel DPF/yağ reset CPID/DID hex tabloları OP-COM / GDS2 içinde kapalıdır | 2026-12-27 |
| **`PyPSADiag` / `pyren3` / `canze` PyPI paketleri** | `pypi.org/pypi/{pypsadiag,pyren3,canze}/json` | PyPI | **HTTP 404** (PyPI'da paketli değiller; yalnızca kaynak repo olarak GitHub/GitLab'da dağıtılıyorlar, yerel `data/` altında zaten mevcut) | 2026-12-27 |
| **`ecuworks.com.tr` bireysel `DF` sayfaları** | `site:ecuworks.com.tr` | Web | Tekil sayfalar mevcut ancak sitemap/toplu tablo endpoint'i `404`; tekil sayfa kazıma yapılmadı | 2026-12-27 |
| **VAG `SFD2`, BMW `NCD 2.0`, Mercedes `ZenZefi`/`EZS167` açık bypass** | Çok kanallı (`EN/DE/RU`) | Çok kanallı | **0 açık kaynak bypass** — hepsi OEM HSM/PKI sunucu imzalıdır; yalnızca okuma (`0x19`/`0x22`) açıktır | 2026-12-27 |

---

## 7. Sonraki Uygulama / İçe Aktarma Adımları İçin Öneriler

1. **GM / Opel Deltasını SQLite'a Ekle:** `data/staged/wp29_euro_lcv/gmlan_debug/gmlan_ids_gitlab.json` (**+222** yeni CAN ID, **164'ü Pin 1 SW-CAN!**) ve `gm_a2l_pids/gm_mode1a_a2l.csv` (**+37** yeni Mode `$1A` DID) + `gm_mode22_a2l.csv` (`opel`/`vauxhall` takma adlarıyla) için hafif bir Python stdlib ingestor'ı yaz (`vehicle_verified: false`).
2. **Donanım Rehberi Güncellemesi (`adapter_doctor.rs`):**
   - `vLinker FS` seçildiğinde GM/Opel 2004–2019 gövde/IPC/klima modülleri için **SW-CAN (Pin 1, 33.3 kbps) eksikliği** uyarısı ekle (`vLinker MC+` / `vLinker MS` / `OBDLink MX+` / `OP-COM` öner).
   - Fiat adaptör rehberini `A1..A6` + `3-Pin` tam tablosuyla (`Doblo 263`=`A3` vs `Doblo K9`=PSA, `Ducato 290`=`A3` vs `290MCA`=`A5/A6`, `Tipo 356`=`A5`) genişlet.
   - Opel Stellantis modellerini (`Corsa F`, `Mokka B`, `Combo E`, `Vivaro C`, `Crossland`, `Grandland`, `Astra L`, `Movano C = X290`) otomatik olarak doğru `psa-re`/`FIAT.full` ECU profillerine yönlendir.
3. **Gerçek Araç Yakalama Önceliği:** Türkiye garaj sahası için ilk pasif `CANable` + Y-splitter yakalama hedefleri: (a) **Fiat Egea/Doblo `MJD 9DF/8F3`** IMA + DPF + Oil Degradation `0x31`/`0x2E` dizileri, (b) **Renault Clio V / Duster II Ph2 (`16+32`)** `DFxxx` gerçek oturum eşleşmeleri, (c) **Opel Astra J/K / Insignia** `$3B`/`$AE` oil & DPF rutinleri.
