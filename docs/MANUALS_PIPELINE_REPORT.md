# PDF / Kılavuz / Gerçek Teşhis Raporu Pipeline Raporu

> **Lokal Veri Konumu:** `/home/kemal/Desktop/openlaunch-tr/data/staged/manuals_pipeline/` (**92 MB**, `84` PDF + `.txt` çıkarımları + `3` doğrulanmış JSON)  
> **Kaynaklar:** `volkspage.net` (VW SSP arşivi), `archive.org` `title:` JSON API (resmi/topluluk teknik kılavuzlar ve gerçek teşhis raporları).  
> **İzolasyon:** `main` (`f8a6ceb`) ve diğer dallara dokunulmadı; yalnızca `wt-research` (`research/data-deep-hunt`) altına yazıldı.

---

## 1. Üretilen Yapısal JSON Çıktıları (`data/staged/manuals_pipeline/parsed/`)

| Dosya | Boyut | İçerik | Doğrulama |
| :--- | ---: | :--- | :--- |
| `fiat_ducato_edc16c39_manual.json` | 13.0 KB | **`110` gerçek Fiat `EDC16C39` DTC** (`P0016`, `P0271`, `P0401`–`P0403`, `P1219`, `P2084` vb.) + fabrika **`TEACH-IN RESET` / `INJECTOR CODES` / `INJECTOR(S) REPLACEMENT` / `LAMBDA SENSOR` sıfırlama** komut blokları | Geçerli JSON |
| `vag_pq25_vcds_coding.json` | 14.0 KB | **`39` VAG `PQ25` byte/bit VCDS kodlama kuralı** (`BCM 09`, `RLS`, `17`, `46`, `03` — **Seat Ibiza 6J, VW Polo 6R, Skoda Fabia II, Audi A1 8X**) | Geçerli JSON |
| `archive_diag_reports_dtcs.json` | 9.0 KB | **49 benzersiz gerçek teşhis raporu PDF'inden** çıkarılan **56 `DF`/`OBD` hata kodu** (Renault Clio II/III/IV, Kangoo I, Dacia Dokker, Peugeot 807/Partner, VW Golf V) | Geçerli JSON |

---

## 2. İndirilen PDF Koleksiyonları

### 2.1 `archive_pdfs/` (`10` OEM / Teşhis Kılavuzu PDF + `.txt`)
| Dosya | Kaynak | Boyut | Çıkarılan Metin / Öne Çıkanlar |
| :--- | :--- | ---: | :--- |
| `fiat_ducato_course_outline.pdf` | `archive.org/details/manualzilla-id-6038702` | 6.75 MB | **`334 KB` metin** — `CAN: 60`, `injector: 82`, `PROXI: 4`, `EDC16: 3`, `DPF: 2`, `reset: 19`; pinout + 110 DTC + enjektör/öğrenme sıfırlama prosedürleri |
| `seat_ibiza_6j_vcds_options.pdf` | `archive.org/details/manualzilla-id-5766088` | 980 KB | **`31 KB` metin** — `CAN: 39`, `VCDS: 41`, `byte: 85`; tam PQ25 byte/bit kodlama rehberi |
| `manualzilla-id-6215982__6215982.pdf` | `archive.org/details/manualzilla-id-6215982` | 11.4 MB | **`763 KB` metin** — **Renault resmi `N.T.6006A` K9K 1.5 dCi Teknik Notu** (`CAN: 91`, `PROXI: 5`) |
| `magneti_marelli_2011.pdf` | `archive.org/details/manualzz-id-995733` | 13.1 MB | **`31 KB` metin** — `CAN: 16`, `injector: 16`, `DPF: 2`, `OBD: 9`, `reset: 5` |
| `fiat_500_manuale_ocr.pdf` | `archive.org/details/manuale-riparazione-fiat-500` | 1.27 MB | **`84 KB` OCR metin** (görüntü-konteyner kopya silinip OCR'lı `_text.pdf` tutuldu) |
| `ecu_reprog_part{1,2,4}*.pdf` | `archive.org/details/AutomotiveStandardEcuProgramming_283` | 646 KB | Standart ECU yeniden programlama, bootloader ve tester arayüz spesifikasyonları (`CAN`, `UDS`, `DTC`) |
| `kwp2000_plus_manual.pdf` | `archive.org/details/manualzilla-id-6896495` | 156 KB | KWP2000 Plus kullanım/bağlantı kılavuzu |

### 2.2 `pdfs/` (`25` Resmi Volkswagen Self-Study Program — `volkspage.net`)
* **`volkspage_ssp_catalog.json`:** `61` İngilizce SSP PDF dizini kataloglandı.
* İndirilen ve `pdftotext` ile çıkarılan **25 SSP PDF**: `SSP 202` (VAS 5051), `204` (ESP), `206` (Haldex), `209` (1.9 TDI PD), `210` (E-GAS), `216` & `218` (Lupo 3L TDI), `221` (DS 085), `222`, `223` (1.2/1.4 TDI PD), `225`, `226`/`227` (3.3 V8 TDI CR), `231` (Euro OBD), `238` (CAN Bus 1 — `127` CAN geçişi), `252`, `253`, `255`, `257`, `259`, `279`, `287` (Audi A8 '03 Elektrik), `294` (VAS 5051 online), `308` (DSG `02E` DQ250 — `62` CAN / `22` DSG), `330` (DPF — `47` CAN / `6` injector).

### 2.3 `diag_reports_146/` (`49` Benzersiz Gerçek Teşhis Raporu PDF'i)
* Kaynak: `archive.org/details/renault-clio-iii-x-85-2012-diesel-general-can-2023.09.24-17.47.04` (146 PDF'in tamamı `archive_146_diag_reports.json`'da dizinlendi; her benzersiz araç+modül grubundan **1 adet** indirildi = **49 PDF**).
* Örnek araçlar: **Dacia Dokker `[X67]` 2018**, **Renault Clio II `[X65]` 2002–2003**, **Renault Clio III `[X85]` 2005–2012** (UPC/UCH/EPS/ABS/Airbag/KWP/CAN), **Renault Clio IV `[X98]` 2013 (`MDG1/MD1CS/EDC17/SID310`)**, **Renault Kangoo I `[X76]` 2004–2008**, **Peugeot 807 & Partner I 2003 (`EDC15C2`/`Lucas DCN2`)**, **VW Golf V 2005 (`EDC16U1/U34`, `TP20`)**.
* Çıkarılan gerçek hata kodları örneği: `DF001`, `DF002`, `DF007`, `DF008`, `DF009`, `DF010`, `DF015`, `DF018`, `DF025`, `DF027`, `DF028`, `DF038`, `DF040`, `DF048`, `DF053`, `DF060`, `DF066`, `DF119`, `DF436`, `P0102`, `P0483`, `P0704`.

*(Hata notu: `manualzilla-id-5673770` `BOSCH EDC16/EDC16+/ME9` indirmesi `HTTP 500` döndürdü; atlandı.)*
