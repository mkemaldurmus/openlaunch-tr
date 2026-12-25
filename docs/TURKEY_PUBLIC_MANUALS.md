# Türkiye Pazarı — Kamuya Açık OEM Kullanım Kılavuzları ve OCR Kayıtları

> **Durum:** yalnız yerel referans — `vehicle_verified: false`; telifli OEM PDF'leri git'e eklenmez (`data/` gitignored). İndirme yalnız açık, login/paywall/Cloudflare bypass gerektirmeyen resmi URL'lerden `tools/manuals_fetch.py` ile yapıldı (2026-12-25). Opsiyonel OCR `tools/ocr_schematics.py` ile yerel görüntü-tabanlı PDF şemalarına uygulandı.

## 1. İndirilen resmi kılavuzlar (`data/staged/manuals_pipeline/turkey_public/`)

| ID | Marka | Model | Dil | Sayfa | Metin karakteri | Bayt | SHA-256 (kısa) | Kaynak URL |
| :--- | :--- | :--- | :---: | ---: | ---: | ---: | :--- | :--- |
| `fiat_tipo_tr` | Fiat | Tipo / Egea (356) | tr | 216 | 621.312 | 6.570.096 | `ab0dff86a997de6f…` | https://aftersales.fiat.com/eLumData/TR/00/356_TIPO/00_356_TIPO_603.99.973_TR_01_04.16_L_LG/00_356_TIPO_603.99.973_TR_01_04.16_L_LG.pdf |
| `fiat_tipo_en` | Fiat | Tipo / Egea (356) | en | 252 | 708.198 | 7.642.192 | `0d07b41ec7b74f93…` | https://aftersales.fiat.com/eLumData/EN/00/356_TIPO/00_356_TIPO_603.91.682_EN_01_06.18_L_LG/00_356_TIPO_603.91.682_EN_01_06.18_L_LG.pdf |
| `togg_t10x_tr` | Togg | T10X | tr | 216 | 819.866 | 13.298.244 | `530caf74f975e226…` | https://trumore-cdn.togg.cloud/T10X_Kullanici_El_Kitabi_TR_TR.pdf |
| `togg_t10x_en` | Togg | T10X | en | 202 | 763.144 | 12.572.374 | `244dd1ad30ee56f7…` | https://trumore-cdn.togg.cloud/eu_web/T10X_Owner%27s%20Manual_EU_EN_Nov2025.pdf |
| `dacia_duster_tr` | Dacia | Duster (P1310) | tr | 424 | 1.011.597 | 22.896.755 | `6e50ebc0f43990b2…` | https://www.user-manual.dacia.com/sites/dacia/files/GUI_NU_DAC_P1310_1520_5_0_LHD-RHD_PRNT-tr-TR.pdf |
| `dacia_sandero_3_tr` | Dacia | Sandero III (BJI) | tr | 365 | 816.516 | 18.640.011 | `e618132e3f376a7c…` | https://www.user-manual.dacia.com/sites/dacia/files/GUI_NU_DAC_BJI_1449_9_0_LHD-RHD_PRNT-tr-TR.pdf |
| `renault_clio_tr` | Renault | Clio V (B1318) | tr | 422 | 995.986 | 22.977.387 | `6511d8f07bf1a3b9…` | https://www.user-manual.renault.com/sites/renault/files/GUI_NU_REN_B1318_1614_3_0_LHD-RHD_PRNT-tr-TR.pdf |
| `hyundai_i20_2024_tr` | Hyundai | i20 (2024, Benzinli) | tr | 666 | 1.534.939 | 9.957.769 | `d63e3cfea725fba5…` | https://www.hyundai.com/content/dam/hyundai/tr/tr/data/marketing/manual/yeni-i20/2024/i20-Benzinli-Kullanim-Kilavuzu.pdf |
| `toyota_corolla_tr` | Toyota | Corolla (E160/E170, OM12F04T) | tr | 643 | 807.051 | 21.762.095 | `ebb917c0ee56b8e4…` | http://turkiye.toyota.com.tr/Files/KILAVUZ/COROLLA/COROLLA_OM12F04T_05-15.pdf |

Toplam **9 PDF / 139 MB / 3.406 sayfa / ~8,1 milyon karakter**. Tümünde `pdftotext -layout` metin katmanı yeterliydi (`ocr_used: false`); OCR fallback'i (`pdftoppm` + `tesseract`) manifestte kayıtlıdır ve gerekirse ilk 4 sayfada devreye girer.

- Yerel dosyalar: `data/staged/manuals_pipeline/turkey_public/pdfs/<id>.pdf`, `text/<id>.txt`
- Manifest: `data/staged/manuals_pipeline/turkey_public/manifest.json` ve `data/staged/manuals_pipeline/parsed/turkey_public_manuals.json`
- Her kayıt: `license` (OEM telif notu, yalnız yerel referans), `confidence: "oem_manual"`, `source/url/landing/sha256/bytes/pages/chars/ocr_used`, **`vehicle_verified: false`**.
- Yeniden üretim: `python3 tools/manuals_fetch.py` (veya `--force`; mevcut PDF'ler önbellekten atlanır).

## 2. Erişim engelleri (dürüst kayıt)

| Marka / URL | Durum |
| :--- | :--- |
| `https://www.opel.com.tr/opel-sahipleri/kullanici-el-kitaplari.html` | HTTP **Access Denied (Akamai)** — bypass denenmedi, engelli kaydedildi |
| `https://www.fiat.com.tr/satis-sonrasi/kullanim-kilavuzlari` | Ana sayfa HTTP **Access Denied (Akamai)**; doğrudan resmi `aftersales.fiat.com` PDF URL'leri çalıştı |
| `https://www.user-manual.dacia.com/tr/notice/4161/pdf` vb. | Sayfa HTML döndürür; resmi HTML içindeki `iframe`/indirme bağlantısı doğrudan `/sites/.../*.pdf` URL'sine çözüldü |
| `mod-files.com` | Daha önce doğrulandı: Cloudflare 403 + ücretli login/firmware; **RED**, bypass/indirme yok |

## 3. OCR — görüntü tabanlı şemalar

`tools/ocr_schematics.py` (yerel `pdftoppm -r 200` + `tesseract -l eng`, yalnız `data/` içindeki iki görüntü-tabanlı PDF) çalıştırıldı; sonuçlar `data/staged/manuals_pipeline/ocr_schematics/*.txt` ve `parsed/ocr_schematics.json` altında (`confidence: imported_unverified`, `vehicle_verified: false`):

| ID | Kaynak PDF | Sayfa | OCR karakter | SHA-256 (kısa) |
| :--- | :--- | ---: | ---: | :--- |
| `wican_obd_pro_sch_v151` | `data/global/meatpi-wican-fw/sch/wican_obd_pro_sch_v151.pdf` | 1 | 2.228 | `448b70c6b12d06d5…` |
| `volvo_schematic` | `data/global/volvo-can/doc/schematic.pdf` | 1 | 583 | `987646222fe17c76…` |

Not: ortamda Türkçe tesseract dil paketi yok (`eng` + `osd`); OCR metinleri şematik/etiket okuma için yaklaşıktır ve doğrulanmış veri sayılmaz.

## 4. `manuals_kb` entegrasyonu

`crates/openlaunch-core/src/manuals_kb.rs` içindeki `ManualsKb::load()` artık `parsed/turkey_public_manuals.json` varsa `turkey_public: Option<TurkeyPublicManuals>` olarak yükler (yoksa `None` — sentetik fixture/temiz checkout kırılmaz). CLI:

```sh
./target/release/openlaunch-cli manuals-kb data/staged/manuals_pipeline turkey-public
./target/release/openlaunch-cli manuals-kb data/staged/manuals_pipeline turkey-public Togg
./target/release/openlaunch-cli manuals-kb data/staged/manuals_pipeline summary
```

Tüm kayıtlar `vehicle_verified: false`; gerçek araç doğrulaması yoktur.
