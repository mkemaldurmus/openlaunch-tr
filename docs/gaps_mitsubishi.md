# WP4 — Mitsubishi Derin Arama + Entegrasyon + Gap Raporu

Tarih: 2026-12-24 · Branch/worktree: `feat/mitsubishi` (`/home/kemal/Desktop/wt-mitsubishi`) ·
Kod: `crates/openlaunch-core/src/oem_mitsubishi.rs` (yeni) · Lokal veri: `data/mitsubishi/`
(gitignored; **175 dosya / 1.869.219 B ≈ 1,78 MiB**; 12 MiB tercih hedefinin ve 30 MB
sınırının çok altında). Hiçbir paylaşılan dosya değiştirilmedi; `git add/commit/push/merge`
yapılmadı, hiçbir repo klonlanmadı. Tüm indirmeler commit-pinli `raw.githubusercontent.com`
URL'leriyle seçmeli yapıldı; en büyük dosya **130.169 B** (`OBDb/Mitsubishi/signalsets/v3/default.json`),
100 MB kuralına uyuldu. Hiçbir CAN ID/DID/DTC/rutin uydurulmadı.

---

## 1. Hedef vs mevcut

### 1.1 Başlangıç durumu (ölçülü)

| Alan | Durum |
| :--- | :--- |
| Mitsubishi ddt4all projesi | **0**. `data/ddt4all/projects.json` 185 anahtar: Renault 125, Nissan 20, Dacia 17, Daimler 6, Lada 4, Alpine 3, Rsm 2, Mobilize 1, Contrôle 3, Ddt_Training 2, `All` 1, `Partners` 1; Mitsubishi projesi yok. (Önceki WP raporlarındaki "179 araç projesi" sayımıyla ham anahtar sayısı farklıdır; her iki sayımda da Mitsubishi 0.) |
| Mitsubishi ECU JSON / ddt4all `ecu-json` | **0**. `data/ddt4all/ecu-json` 5.674 dosya; dosya adlarında Mitsubishi/Outlander/Lancer/Pajero/ASX/Triton/L200/Mirage/Attrage/i-MiEV yok. 427 dosyada `"Mitsubishi"` dizesi geçer; bunlar paylaşılan A-IVI/TCU/cluster gibi infotainment/bileşen JSON'larında üretici seçeneği etiketidir (ör. `A-IVI_v1.11_20190222T172435.json` içinde `"3": "Mitsubishi"`), Mitsubishi araç ECU tanımı değildir. |
| Mitsubishi ECU tanım dosyası (ODX/PDX/MUT-III SE CommonDB) | **0**. Kapalı kaynak MUT-III SE ikilileri/şifreli `.exdf` XML'leri kopyalanmadı, veri kaynağı olarak kullanılmadı. |
| `commaai/opendbc` Mitsubishi DBC | **0**. Master commit `dfc2b59919384371df3ae7fcd931f86515ea9c77` ağaç taraması 514 blob; `mitsubishi|outlander|pajero|lancer|triton` eşleşmesi yok; GitHub code search `repo:commaai/opendbc mitsubishi` 0 sonuç. |
| Topluluk Mitsubishi DBC | Başlangıçta lokal veri yoktu → 3 repodan 5 DBC indirildi (i-MiEV ×3, Colt ×1, Evo X ×1). |
| Caruspex Mitsubishi CSV | Başlangıçta yoktu → 4 veri dosyası + `LICENSE` = 5 dosya indirildi. |
| OBDb Mitsubishi signalset | Başlangıçta yoktu (yalnız `data/obdb/Nissan-Leaf`) → 15 repo (59 dosya) indirildi. |
| Automotive-9 `Mitsubishi` | **VAR**: `data/automotive9/Mitsubishi.json` **3.998 kod** (ham 3.998, normalize 3.998, atlanan 0, duplicate 0). `automotive9::brand_manufacturers("mitsubishi") == ["Mitsubishi"]`. Toplam 10 marka / 31.268 normalize kod. |
| OBDex genel DTC | 9.533 marka bağımsız kayıt; Mitsubishi'ye özel sözlük değil. |
| Rehberli fonksiyon / actuation | 21 guided + 10 actuation yalnız simülatör/ddt4all/ODX rutin rayları; Mitsubishi'ye özel rutin/aktüatör verisi yok. |
| Seed-key | `seedkey.rs` 16 algo: `sim`, `esp9212`, `esp-level1`, `array-reverse`, `rbtm`, `hu45`, `xor`, `vgs`, `daimler-standard`, `honda`, `hyundai-simk`, `marquardt`, `powertrain-bosch-conti-1`, `powertrain`, `psa`, `vw-sa2`. **Mitsubishi/MUT-III algo yok**; topluluk MUT-III referansları `refs/` altında yalnız doküman/kod, `seedkey.rs`'e bağlanmadı. |
| Statik marka paketleri | `brands.rs` 10 paket (8–9 ECU simülasyon profili); Mitsubishi paketi yok (paylaşılan dosya değiştirilmedi). |
| VIN/WMI | `vin.rs`'te Mitsubishi WMI eşlemesi yok; parhipov `cars-mitsubishi.json` içindeki 11 WMI (`JA3, JA4, JMB, JMY, 4A3, 4A4, MMA, MMB, MMC, MMT, Z8T`) yalnız `refs/` altında referans. |
| DTC resolver aile zinciri | `dtc_resolver.rs`'te Mitsubishi aile kaydı yok (paylaşılan dosya değiştirilmedi). |
| MUT-III SE | Kapalı kaynak ticari servis yazılımı; ikililer/şifreli XML'ler indirilmedi/kopyalanmadı. |

### 1.2 Bu iş paketiyle gelenler

- `oem_mitsubishi.rs` içinde **18 model ailesi (11 Tier A + 7 Tier B; tek marka `mitsubishi`)**.
  Girdiler yalnız açıklayıcı metadata (id, marka, model, yıllar, platform, tier).
- `scan_mitsubishi_dir("data/mitsubishi")` gerçek taraması: **5 `.dbc` (5/5 parse →
  120 mesaj / 454 sinyal)**, **5 Caruspex dosyası**, **15 OBDb repo (15/15
  `default.json` parse; 4'ü boş → 898 komut / 2.420 sinyal)**, **2 DTC JSON**,
  **148 diğer dosya**.
- `mitsubishi_report_json`: katalog + marka/tier sayıları + opsiyonel kaynak sayıları
  (deterministik JSON; marka sırası `mitsubishi`).
- `mitsubishi_dtc_lookup`: `mitsubishi` marka kimliği için
  `automotive9::brand_manufacturers` → `Auto9Db::lookup_named` (dedupe, sıra korumalı).
  Eşleme mevcut olduğundan gerçek kodlarda dolu döner: `B1000` →
  `("Mitsubishi", "Inside temp.sensor performance")`.
- Seçmeli indirilen kaynaklar (ledger §2): 3 topluluk repo'dan 5 DBC; Caruspex 5 dosya;
  OBDb 15 repo × 4 dosya (biri `generations.yaml`'sız); 2 DTC JSON sözlüğü (kierandrewett
  28 kod, parhipov 33 kod); Battery-Emulator i-MiEV kaynağı; MUT-III/Evo X/i-MiEV/ASX 4N13/
  Outlander PHEV/Mirage/Lancer topluluk protokol, PID ve referans dokümanları.

### 1.3 `MITSUBISHI_MODELS` katalogu (18 model ailesi)

| id | Model | Yıllar | Platform | Tier |
| :--- | :--- | :--- | :--- | :---: |
| `mitsubishi-l200-triton` | L200 / Triton | 2006–2025 | KB / KK / KL / MV (ladder frame) | A |
| `mitsubishi-asx` | ASX | 2010–2023 | GA (ASX / RVR / Outlander Sport) | A |
| `mitsubishi-outlander` | Outlander | 2007–2024 | CW / GF / GN (Outlander XL–IV) | A |
| `mitsubishi-eclipse-cross` | Eclipse Cross | 2017–2025 | GK (GS platform) | A |
| `mitsubishi-space-star-mirage` | Space Star / Mirage | 2013–2024 | A03A (Mirage / Space Star) | A |
| `mitsubishi-attrage` | Attrage | 2013–2023 | A13A (Attrage / Mirage G4) | A |
| `mitsubishi-pajero-montero` | Pajero / Montero | 2006–2021 | V80 / V90 (Pajero IV) | A |
| `mitsubishi-pajero-sport` | Pajero Sport | 2008–2025 | KH / KS / QE (ladder frame) | A |
| `mitsubishi-lancer` | Lancer | 2005–2019 | CS / CY (Lancer IX–X); CZ4A (Evolution X) | A |
| `mitsubishi-grandis` | Grandis | 2005–2011 | NA4W (Grandis MPV) | A |
| `mitsubishi-colt` | Colt | 2023–2025 | Renault CMF-B (Alliance) | A |
| `mitsubishi-outlander-phev` | Outlander PHEV | 2013–2025 | GG2W / GN (twin-motor 4WD PHEV) | B |
| `mitsubishi-xpander` | Xpander | 2017–2025 | ASEAN compact MPV (Xpander) | B |
| `mitsubishi-xforce` | Xforce | 2023–2025 | ASEAN compact SUV (Xforce) | B |
| `mitsubishi-destinator` | Destinator | 2025–2026+ | ASEAN compact SUV (Destinator) | B |
| `mitsubishi-ek-x-ev-ek-wagon` | eK X EV / eK Wagon | 2022–2025 | Alliance kei EV (eK X EV / eK Wagon) | B |
| `mitsubishi-minicab-miev` | Minicab MiEV | 2011–2021 | i-MiEV-based kei van (Minicab MiEV) | B |
| `mitsubishi-i-miev` | i-MiEV | 2009–2021 | HA3W / HA4W (i-MiEV / iOn / C-Zero) | B |

Toplam **18 = 11 Tier A + 7 Tier B**. PLAN §10.3 Mitsubishi satırındaki ≥5 model hedefi
(L200/Triton, ASX, Outlander, Eclipse Cross, Space Star) Tier A'da fazlasıyla kapsanır;
Tier A'da ayrıca Attrage, Pajero/Montero, Pajero Sport, Lancer, Grandis ve Colt (2023+
Renault CMF-B) bulunur. Tier B EV/niş/bölgesel/yeni ailelerdir; i-MiEV prompt'ta hem
Tier A aday listesinde hem Tier B EV listesinde geçtiği için EV kategorisine uygun olarak
Tier B'ye alınmıştır.

Platform adları yalnız açıklayıcıdır; parhipov `cars-mitsubishi.json` nesil kodları
(Outlander XL `CW`, Outlander III `GF/GG`, Lancer X `CY`, ASX `GA`, Pajero IV `V80/V90`,
Pajero Sport II `KH` / III `KS/QE`, L200 IV `KB` / V `KK/KL`, Outlander PHEV `GG2W`) ve
kamuya açık model kodları kullanılmıştır. Xpander/Xforce/Destinator/eK ailesi gibi
güvenilir kamuya açık şasi kodu doğrulanamayanlarda uydurma kod yerine tanımlayıcı segment
metni yazılmıştır. Katalogda hiçbir CAN ID/DID/DTC/rutin yoktur.

### 1.4 Mevcut repo yetenekleri (Mitsubishi ile ilişkili)

| Yetenek | Dosya | Durum / sınır |
| :--- | :--- | :--- |
| Salt-okunur DBC reader + sinyal decode | `dbc.rs` | `DbcDatabase::parse`, `BO_`/`SG_`; `NS_` içindeki `BO_TX_BU_`/`SG_MUL_VAL_` atlanır; **5/5** Mitsubishi DBC parse (120 mesaj / 454 sinyal) |
| OBDb Mode-$22/$21 importer | `obdb.rs` | `ObdbFile::parse`; **15/15** `default.json` parse (898 komut / 2.420 sinyal; 4 repo boş: Challenger, Eclipse-Cross-PHEV, Mirage, Pajero); canlı okuma yolu simülatör/fixture testli |
| Automotive-9 DTC sözlüğü | `automotive9.rs` + `data/automotive9/` | 10 marka / 31.268 normalize kod; **`Mitsubishi.json` 3.998 kod**; `brand_manufacturers("mitsubishi") == ["Mitsubishi"]`; `mitsubishi_dtc_lookup` gerçek kodda dolu döner |
| DTC resolver | `dtc_resolver.rs` | Mitsubishi aile kaydı yok (paylaşılan dosya); `--auto9` marka eşlemesi ile Mitsubishi sözlüğünü kullanabilir |
| OBDex genel DTC | `obdex.rs` | 9.533 kayıt; marka bağımsız, Mitsubishi'ye özel değil |
| Statik marka paketleri | `brands.rs` | Mitsubishi paketi yok (10 paket) |
| VIN/WMI | `vin.rs` | Mitsubishi WMI eşlemesi yok; `refs/parhipov/cars-mitsubishi.json` 11 WMI referansı |
| Seed-key | `seedkey.rs` | 16 algo; Mitsubishi/MUT-III algo yok; `refs/libmut`, `refs/lancer-scan`, `refs/ecu-explorer` yalnız referans |
| ODX/PDX parser | `odx.rs` | Mevcut; Mitsubishi ODX/PDX dosyası yok |
| Rehberli fonksiyon / actuation | `functions.rs`, `actuation.rs` | 21 guided + 10 actuation simülatör rayı; Mitsubishi'ye özel rutin/aktüatör yok |
| Modül tarayıcı / health | `health.rs` | Mitsubishi adlandırılmış OEM modül profili yok |

---

## 2. Kaynak tablosu (URL / commit / lisans / boyut / lokal yol / gerçek sayılar)

Tüm indirmeler seçmeli ve **commit-pinli** `raw.githubusercontent.com` URL'leriyle yapıldı;
hiçbir repo klonlanmadı, 100 MB üzeri indirme yok, en büyük indirilen dosya **130.169 B**
(`OBDb/Mitsubishi/signalsets/v3/default.json`). `data/mitsubishi/` toplamı **175 dosya /
1.869.219 B (≈1,78 MiB)**. Lisans dosyaları her kaynağın altına kopyalandı; lisans dosyası
olmayan topluluk kaynakları ledger'da açıkça işaretlendi (lokal/gitignored referans,
türetilmiş kod yok). Kapalı kaynak MUT-III SE ve proprietary `erdesigns-eu/Delphi-OBD`
kullanılmadı.

URL biçimi: `https://raw.githubusercontent.com/<owner>/<repo>/<commit>/<path>`
(boşluk içeren path'te boşluk `%20` olarak kodlanır; ör. `ELM327 Commands.md` →
`ELM327%20Commands.md`).

### 2.1 `commaai/opendbc` — MIT · commit `dfc2b59919384371df3ae7fcd931f86515ea9c77`

Ağaç taraması (`git/trees/...?recursive=1`): **514 blob**, `truncated=false`.
`opendbc/dbc/` altında Mitsubishi DBC yoktur (`mitsubishi`, `outlander`, `pajero`,
`lancer`, `triton` eşleşmesi 0). GitHub code search `repo:commaai/opendbc mitsubishi`
0 sonuç. **İndirilen dosya: 0**; `data/mitsubishi/opendbc/` altındaki dosyalar yalnız
topluluk DBC kaynaklarıdır (§2.2). `data/mitsubishi/` içinde opendbc lisans kopyası
bulunmaz; opendbc MIT lisansı `data/hyundai/opendbc/LICENSE`/resmî repoda mevcuttur.

### 2.2 Topluluk DBC kaynakları (3 repo; `opendbc/` altında 11 dosya / 83.198 B, 5 DBC; ayrıca `refs/` altında devclef tools/pids 22 dosya / 11.424 B)

Lokal kök: `data/mitsubishi/opendbc/`. Lisans/README/`confirmed.pids` dosyaları
`other_files`, DBC'ler `dbc_files` olarak sayılır. devclef `tools/pids/*.yaml`
dosyaları `data/mitsubishi/refs/imiev-devclef/` altındadır (§2.6).

| Kaynak / commit | Lisans | Lokal yol → upstream path | Boyut (B) | Parse (mesaj / sinyal) |
| :--- | :--- | :--- | ---: | ---: |
| `FourthSymmetriad/Mitsubishi-2011-i-MiEV-DBC` · `28c5aa4cca3f3ece95932270022f1c2923f7da7e` | CC0-1.0 | `opendbc/imiev-2011/imiev_bat_can.dbc` → `imiev_bat_can.dbc` | 14.159 | 50 / 218 |
| aynı | CC0-1.0 | `opendbc/imiev-2011/imiev_main_can.dbc` → `imiev_main_can.dbc` | 11.069 | 31 / 143 |
| aynı | CC0-1.0 | `opendbc/imiev-2011/README.md`, `LICENSE` | 131 / 7.048 | — (diğer) |
| `devclef/imiev-dbc` · `c01d04c883232ae0d32d18a5405d6349d2399cfa` | GPL-3.0 | `opendbc/imiev-devclef/imiev.dbc` → `imiev.dbc` | 7.091 | 21 / 58 |
| aynı | GPL-3.0 | `opendbc/imiev-devclef/confirmed.pids`, `README`, `LICENSE` | 1.349 / 226 / 35.149 | — (diğer) |
| aynı | GPL-3.0 | `refs/imiev-devclef/tools/README` + `tools/pids/*.yaml` (21 dosya) | 1.154 + 10.270 (22 dosya / 11.424) | — (diğer; PID açıklama YAML'ları) |
| `billyjack2/CAN-DBC-Collection` · `6e2f88fd6cd9c1f47d0db7bd022711b106f27027` | lisans dosyası yok (topluluk) | `opendbc/can-dbc-collection/MITSUBISHI/COLT/can1v3.dbc` | 3.419 | 9 / 20 |
| aynı | lisans dosyası yok (topluluk) | `opendbc/can-dbc-collection/MITSUBISHI/EVO_10/can1v3.dbc` | 2.883 | 9 / 15 |
| aynı | lisans dosyası yok (topluluk) | `opendbc/can-dbc-collection/README.md` | 674 | — (diğer) |

Not: `devclef` reposundaki 20+ MB `rawLogs/*.log`, `tools/*.py` ve `requirements.txt`
indirilmedi; `can1v3` ile aynı boyutta olan `can1v2.dbc` kopyaları ve 60–93 KB XML
kaynak dosyaları indirilmedi. `Modellfan/iMIEV-DBC` (lisans dosyası yok, 2 küçük DBC)
lisanssız mükerrer aday olarak atlandı. Toplam DBC parse: **5/5 → 120 mesaj / 454 sinyal**.

### 2.3 `SenseiIssei/Caruspex` — MIT · commit `2f28b1a41973f5711304e7f7663133d4e21007d7`

Lokal kök: `data/mitsubishi/caruspex/` (`data/...` yapısı korundu).
Toplam **5 dosya / 124.479 B**; tarayıcıda `caruspex_files = 5` (LICENSE dahil).

| Upstream path | Lokal yol (`data/mitsubishi/caruspex/…`) | Boyut (B) | İçerik |
| :--- | :--- | ---: | :--- |
| `LICENSE` | `LICENSE` | 1.068 | MIT |
| `data/ecus/mitsubishi.csv` | `data/ecus/mitsubishi.csv` | 3.442 | CAN adresleme notları (11-bit; 2022+ Outlander 29-bit `18DAxxF1`, cluster 11-bit; OBDb kaynaklı satırlar) |
| `data/pids/mitsubishi-i-miev.csv` | `data/pids/mitsubishi-i-miev.csv` | 5.238 | i-MiEV / iOn / C-Zero PID tablosu (BMU 761/762, iklim 771/772, gösterge 782/783; service `21`) |
| `data/shapes/world_mitsubishi.csv` | `data/shapes/world_mitsubishi.csv` | 74.243 | Mitsubishi model/şekil katalogu |
| `data/vehicles/world_mitsubishi.csv` | `data/vehicles/world_mitsubishi.csv` | 40.488 | Mitsubishi araç listesi |

Not: Caruspex `data/dtc/` altında yalnız `uncertain.md` vardır; Mitsubishi DTC CSV'si yoktur.
Caruspex deposu 260 MB olduğundan klonlanmadı; yalnız Mitsubishi eşleşen 4 veri dosyası +
lisans API tree üzerinden seçildi.

### 2.4 OBDb organizasyonu — CC-BY-SA-4.0 · 15 repo (her biri kendi `main` commit'i)

`gh api "orgs/OBDb/repos?per_page=100&page=1..10"` taraması **954 repo** döndürdü; ad
eşleşmesi **15 Mitsubishi repo** buldu (`Mitsubishi` + 14 model repo). Her repo için
`signalsets/v3/default.json`, `generations.yaml` (varsa), `README.md`, `LICENSE` alındı:
**59 dosya / 955.188 B**. 15/15 `default.json` parse edildi; **11 repo dolu
(898 komut / 2.420 sinyal)**, 4 repo boş (`Mitsubishi-Challenger`,
`Mitsubishi-Eclipse-Cross-PHEV`, `Mitsubishi-Mirage`, `Mitsubishi-Pajero` → 0 komut /
0 sinyal). `Mitsubishi` repo'sunda `generations.yaml` yoktur (—). Hiçbir dosya 2 MB
üzeri değildir (en büyük `Mitsubishi/default.json` 130.169 B). URL tabanı:
`https://raw.githubusercontent.com/OBDb/<Repo>/<commit>/<path>`.

| Repo | Commit | `default.json` / `gen.` / `README` / `LICENSE` (B) | Toplam (B) | Komut / sinyal |
| :--- | :--- | :--- | ---: | ---: |
| `Mitsubishi` | `bd1f67ae05c7e64d4d7dbed88486006651163eac` | 130.169 / — / 996 / 20.145 | 151.310 | 183 / 579 |
| `Mitsubishi-ASX` | `95869c84454c2aac2459faa8781affd4966f569e` | 40.447 / 3.701 / 1.838 / 20.145 | 66.131 | 64 / 161 |
| `Mitsubishi-Challenger` | `0bb00d8df3adc1d8555d1a11f81b2a25953a68bd` | 381 / 5.414 / 1.859 / 20.145 | 27.799 | 0 / 0 |
| `Mitsubishi-Colt` | `3cfe65e2b087b40224220d870d5d4580fdef21f3` | 8.182 / 601 / 1.841 / 20.145 | 30.769 | 15 / 32 |
| `Mitsubishi-Eclipse-Cross` | `8cb9b67e86b65d3cce50a1d74bc0d744ff54ef64` | 63.084 / 3.583 / 1.868 / 20.145 | 88.680 | 114 / 264 |
| `Mitsubishi-Eclipse-Cross-PHEV` | `7269cfdeb1373229cc808e928858cb076b30c634` | 381 / 2.162 / 1.883 / 20.145 | 24.571 | 0 / 0 |
| `Mitsubishi-Lancer` | `630929841e4cc0fd3fc7293e43f072042f1a0619` | 30.289 / 9.192 / 1.847 / 20.145 | 61.473 | 49 / 118 |
| `Mitsubishi-Mirage` | `433b2be091301cdcb7d095b50d0aa5dfce1b0f8a` | 381 / 5.148 / 1.847 / 20.145 | 27.521 | 0 / 0 |
| `Mitsubishi-Montero-Sport` | `43c416b47550a4309344bd5fee66f4688e3bea02` | 37.776 / 531 / 1.868 / 20.145 | 60.320 | 53 / 168 |
| `Mitsubishi-Outlander` | `f301db47767f8ac0bcdac73d94fb86cdbf708d83` | 65.545 / 5.832 / 1.856 / 20.145 | 93.378 | 121 / 255 |
| `Mitsubishi-Outlander-PHEV` | `cb7f56f3055d198f415b498655e2de811a132578` | 70.839 / 3.461 / 1.871 / 20.145 | 96.316 | 99 / 323 |
| `Mitsubishi-Outlander-Sport` | `ee8a777850f2917087aee9810cda600affa2ff09` | 36.403 / 4.367 / 1.874 / 20.145 | 62.789 | 47 / 141 |
| `Mitsubishi-Pajero` | `84d7a0f65809729a68f36c58c3bc4b6e337b8a23` | 381 / 1.661 / 1.847 / 20.145 | 24.034 | 0 / 0 |
| `Mitsubishi-RVR` | `9d9c00e3fad18a1413608e4e8c0f2886a557629d` | 37.170 / 2.728 / 1.838 / 20.145 | 61.881 | 64 / 161 |
| `Mitsubishi-Triton` | `4703dba8492dee94aedcccbfa3d722a888d1fb32` | 52.280 / 3.944 / 1.847 / 20.145 | 78.216 | 89 / 218 |

Notlar:
- Katalogdaki bazı aileler için ayrı OBDb repo'su yoktur: Xpander, Xforce, Destinator,
  eK X EV/eK Wagon, Minicab MiEV, i-MiEV, Grandis, Attrage. `Mitsubishi-Mirage` repo'su
  boştur (0 komut) → Space Star/Mirage için OBDb kapsamı boştur. Lancer, Colt, ASX,
  Eclipse Cross, Outlander, Outlander PHEV, Triton, Montero Sport, Outlander Sport ve RVR
  repoları doludur; `Mitsubishi` genel repo'su 183 komut / 579 sinyal ile en zengin settir.
- `Mitsubishi-RVR` ve `Mitsubishi-ASX` aynı sayılara (64/161) sahiptir; `RVR` ASX'in
  Japonya adıdır. `Mitsubishi-Challenger` (Pajero Sport/Montero Sport'un Japonya adı) ve
  `Mitsubishi-Pajero` boş setlerdir; `Mitsubishi-Montero-Sport` doludur (53/168).
- OBDb `notice` alanı veri lisansı CC BY-SA 4.0 ve atıf notunu içerir; `LICENSE`
  dosyaları her repo altında korunmuştur. Repo başına diğer dosyalar (`tests/`, `meta/`,
  ek YAML'lar) indirilmedi.

### 2.5 DTC JSON sözlükleri (2 sağlayıcı, 2 JSON + 2 lisans = 4 dosya / 8.610 B)

Lokal kök: `data/mitsubishi/dtc/`; tarayıcıda `dtc_files = 2` (JSON'lar sayılır, parse
edilmez), lisanslar `other_files`. Şemalar farklıdır; `Auto9Db` şemasına bağlanmadı
(aşağıdaki kayıt sayıları bilgi amaçlıdır).

| Kaynak / commit | Lisans | Upstream path → lokal yol | Boyut (B) | Kayıt / şema |
| :--- | :--- | :--- | ---: | :--- |
| `kierandrewett/obd` · `687ad3ce83259e92373c12cc2b4c72ac44ea2fa1` | MIT | `dtc_codes/mitsubishi.json` → `dtc/kierandrewett/mitsubishi.json` | 1.488 | **28** (düz `kod → açıklama`; `P1300` "Ignition timing adjustment circuit fault" vb.) |
| aynı | MIT | `LICENSE` → `dtc/kierandrewett/LICENSE` | 1.071 | — |
| `parhipov/OBDScanner` · `af1ca44704281e1ff3e2ed84cb55bd92dd9bb996` | MIT | `core/data/dtc/mitsubishi.json` → `dtc/parhipov/mitsubishi.json` | 4.980 | **33** (`{set, source, codes:{kod:{en,ru}}}`; kaynak Wal33D dtc-database MIT) |
| aynı | MIT | `LICENSE` → `dtc/parhipov/LICENSE` | 1.071 | — |
| aynı (referans) | MIT | `core/data/cars/mitsubishi.json` → `refs/parhipov/cars-mitsubishi.json` | 26.588 | 10 model nesli + 11 WMI + `commands`/`features`; `refs/` altında `other_files` |

Diğer DTC kaynaklarının inceleme sonuçları:

| Kaynak / commit | Lisans | Sonuç |
| :--- | :--- | :--- |
| `Libre-Diagnosctic/libre-automotive-diagnostic` · `9c391ea5abf308b0691b60d647d1f30c02835235` | AGPL-3.0 | Ağaç tarandı: `assets/manufacturer_specific_dtc/` 10 marka (audi, bmw, ford, honda, hyundai, kia, mazda, nissan, toyota, volkswagen) içerir; **Mitsubishi yok** → 0 dosya. |
| `dalathegreat/Battery-Emulator` · `fa587267c16976ebf477fdbf35f504a378abf7c2` | GPL-3.0 | `web_data/dtc/*.json` içinde Mitsubishi DTC JSON yok. i-MiEV/C-Zero/iOn batarya kaynağı `Software/src/battery/IMIEV-CZERO-ION-BATTERY.cpp` (7.641 B) + `.h` (1.725 B) + `LICENSE` (35.149 B) → `refs/battery-emulator/` (3 dosya / 44.515 B); `refs` altında `other_files`. |
| `HaulLogic/obd2-core` · `8470fdc625f94b503b8db6d989bd89df8ca91c49` | NOASSERTION | Ağaç tarandı: Mitsubishi dosyası yok (embedded YAML'lar Chevy/Ford/Ram) → 0 dosya. |
| `erdesigns-eu/Delphi-OBD` · `99222f6c17c665c1fbe33e26b4a7c0486231ce53` | **Proprietary** ("Delphi-OBD Proprietary License … All rights reserved") | `catalogs/mitsubishi.json` (191.204 B), `catalogs/dtc-mitsubishi.json` (10.834 B), `catalogs/oem/mitsubishi/dtcs.json` (1.068 B) mevcut; lisans ticari/proprietary olduğu için **indirilmedi**. |
| `parhipov/OBDScanner` (obdb türevi) | MIT | `core/data/cars/obdb/mitsubishi.json` (55.449 B) OBDb'nin dönüştürülmüş kopyası olduğu için indirilmedi (mükerrer). |
| `lazyc0d3/Outlander-PHEV-CYD-monitor` `src/dtc_db.h` | Non-Commercial | İçerik `fabiovila/OBDIICodes` (MIT) kaynaklı jenerik SAE P0/P2/P3 tablosudur; Mitsubishi'ye özel değil → indirilmedi. |

### 2.6 PID / protokol / referans koleksiyonları (`refs/`, 96 dosya / 697.744 B)

Tamamı `data/mitsubishi/refs/` altındadır; tarayıcıda `other_files` sayılır. Hiçbiri
`oem_mitsubishi.rs` tarafından parse edilmez; kaynak/kanıt ve ileride importer için
saklanan referanslardır. Lisansı olmayanlar lokal/gitignored topluluk referansıdır.

| Kaynak / commit | Lisans | Lokal kök | Dosya / bayt | İçerik |
| :--- | :--- | :--- | ---: | :--- |
| `smooker/obd` · `5a23e5f08a3c2813aaab91ef8a8125d37d462d4f` | GPL-3.0 | `refs/smooker-obd/` | 5 / 58.194 | `README.md`, `ecu/README.md`, `ecu/PIDS.md` (9.389 B; **Mitsubishi ASX 4N13 DENSO ECU** standart OBD2 PID + DID listesi), `ecu/DTC.md` (6.311 B; 4N13 DTC tablosu), `LICENSE` |
| `harshadura/Lancer-Scan` · `1901baec88836abdc43ad4de969ac4e27f13ce32` | MIT | `refs/lancer-scan/` | 9 / 11.127 | MUT3 üzerinden Lancer ECU tarayıcı C kaynağı (`libftdimut.c/h`, `main.c`, `test.c`), `NOTES` (Evo 8/9 MUT istek linkleri, ECU ID `E204`), `README.md`, `LICENSE` |
| `harshadura/libmut` · `7cd3f1da9bea00652f0ee9dfd40258882a7080f7` | GPL-2.0-or-later (`libmut/COPYING`; libmut-rs README) | `refs/libmut/` | 6 / 33.552 | `README.md`, `COPYING`, `mut.h`, `mut_init.c`, `mut_connect.c`, `requestID.xml` (5.630 B; Evo 8/9 MUT request ID + ölçek tablosu) |
| `jeremy-prater/libmut-rs` · `858a3711de040c66ef1edddddc8295470bbc746b` | GPL-2.0 (`LICENSE`) | `refs/libmut-rs/` | 3 / 8.219 | `LICENSE` (GPL-2.0), `README.md`, `protocol.rs` (MUT-III wire protokolü Rust reimplementasyonu) |
| `bonybrown/imiev-hacking-tools` · `3294725363a98ba49d73afc25eb0e69ba7109117` | GPL-3.0 | `refs/imiev-hacking-tools/` | 8 / 113.830 | `MUT3/README.md` (16.330 B; MUT3 SE XML/CommonDB yapısı), `exploring-commondb.py` (17.850 B), `ecu_function_translator.py` (33.939 B), `bmu/README.md`, `ev-ecu/README.md`, `EcuFlash/README.md`, `README.md`, `LICENSE` |
| `colecrouter/ecu-explorer` · `cccc7150cf8dfc6c5d7659004513686cd99d6cf2` | GPL-3.0 | `refs/ecu-explorer/` | 12 / 196.739 | `PROTOCOL_SUPPORT.md` (19.118 B), `specs/EvoScan_Protocol_Analysis.md` (37.812 B), `MUT3_CAN_PRIMARY_LOGGING.md` (11.234 B), `MUT3_LOGGING_CAPABILITIES.md` (27.853 B), `MUT3_LOGGING_SYSTEM_MODEL.md` (5.959 B), `mut3/` kaynakları (logging-profiles, mode23-parameters, rax-decoder, rax-parameters, mutiii-can-profile, security; Evo X Mode23/RAX parametreleri), `LICENSE` |
| `plaes/i-miev-obd2` · `14448709726b0033d58b81e21867146fe437fc58` | lisans dosyası yok (topluluk) | `refs/plaes-i-miev-obd2/` | 2 / 7.446 | `README.rst`, `research.txt` (i-MiEV OBD-II/CAN PID ve HUD araştırma notları) |
| `phauxcamus/mitsumirage-canbus-decoding` · `a2c3c4f3abbe4f9857efa9cdae7840a643327bfe` | lisans dosyası yok (topluluk) | `refs/mirage-canbus-decoding/` | 5 / 11.412 | `README.md`, `ELM327 Commands.md`, `Nodes/README.md` (8.690 B; 2013+ Mirage/CAN node adresleri), `Nodes/45x.md`, `Nodes/Template.md` |
| `projectgus/mitsubishi-outlander-phev-can-logs` · `6ec74e0987df563f4e0067049fdc03d59743cce4` | CC0-1.0 | `refs/outlander-phev-can-logs/` | 6 / 17.714 | `README.md`, `ev-bmu/README.md` (7.975 B; BMU/EV-CAN mesaj notları), `main-ev/README.md`, `ev-bmu/*.gdf` (2 grafik tanımı), `LICENSE`; büyük CSV loglar (20–64 MB dosyalar) indirilmedi |
| `desertod666/imiev-can-preheat` · `fb1a4db8f62c9799415c486cf94d7398e59a598b` | MIT | `refs/imiev-can-preheat/` | 3 / 13.603 | `README.md` (8.401 B), `preheat_protocol.h` (4.134 B; i-MiEV/iOn/C-Zero preheat CAN protokolü), `LICENSE` |
| `lazyc0d3/Outlander-PHEV-CYD-monitor` · `16ef68f60afd21967872224048b1067215ead80a` | Non-Commercial (özel; ticari kullanım yasak) | `refs/outlander-phev-cyd-monitor/` | 5 / 16.038 | `README.md` (14.638 B; 2020 Outlander PHEV BMU SOC isteği `ATSH761` / `2101`, `61 01` yanıtı), `METRIC-NOTES.txt`, `PHEV-V4-NOTES.txt`, `PHEV-V5-NOTES.txt`, `LICENSE` |
| `NaleenB/obd-profile-logger` · `b828f92b1e072c39388b20514db09dbbcd0bf813` | MIT | `refs/obd-profile-logger/` | 4 / 106.734 | `profiles/README.md` (12.690 B), `profiles/mitsubishi/outlander-2016-4n14.json` (89.804 B; Mitsubishi Outlander 2016 4N14 araç profili), `MUT21.swift` (3.169 B; service `21` çerçeve ayrıştırma), `LICENSE` |
| `linuxkafe/caniOn-rebirth` · `df4472f235f3cbbc51ec8d03154a0869acd39f67` | lisans dosyası yok (temiz oda topluluk dokümanı; orijinal caniOn Emobility) | `refs/canion-rebirth/` | 2 / 20.609 | `README.md`, `PROTOCOL.md` (10.787 B; i-MiEV/iOn/C-Zero CAN protokolü temiz oda spesifikasyonu) |
| `dalathegreat/Battery-Emulator` · `fa587267c16976ebf477fdbf35f504a378abf7c2` | GPL-3.0 | `refs/battery-emulator/` | 3 / 44.515 | `IMIEV-CZERO-ION-BATTERY.cpp` (7.641 B), `.h` (1.725 B), `LICENSE` (35.149 B) |
| `parhipov/OBDScanner` · `af1ca44704281e1ff3e2ed84cb55bd92dd9bb996` | MIT | `refs/parhipov/` | 1 / 26.588 | `cars-mitsubishi.json` (10 model nesli, 11 WMI, `commands`/`features`) |
| `devclef/imiev-dbc` · `c01d04c883232ae0d32d18a5405d6349d2399cfa` | GPL-3.0 | `refs/imiev-devclef/` | 22 / 11.424 | `tools/README` + `tools/pids/*.yaml` (21 dosya; i-MiEV PID açıklamaları) |

Notlar:
- `alfaslash/mut-3-se-connector` yalnız tanıtım sitesi/HTML içerir, protokol verisi yoktur
  → indirilmedi. `KaweMaximo/kanri` (MIT) jenerik ~20 OBD PID'i içerir, Mitsubishi'ye özel
  tablo yok → indirilmedi. `quangnguyenken123-bit/obd2-xpander-app` (MIT) jenerik Flutter
  OBD uygulamasıdır, Xpander'a özel PID/DTC tablosu yok → indirilmedi.
  `igkov/ecu-emulator` (MIT) Mitsubishi tabanlı ECU emülatörü kaynak kodudur; tanılama
  tablosu olmadığı için indirilmedi.
- Lisanssız/Non-Commercial kaynaklar (`billyjack2`, `plaes`, `phauxcamus`,
  `linuxkafe/caniOn-rebirth`, `lazyc0d3`) yalnız lokal gitignored referanstır; crate
  içine gömülmedi, dağıtılmadı. Lisansı net olan alternatifler (FourthSymmetriad CC0,
  devclef GPL-3.0, Caruspex MIT, OBDb CC-BY-SA-4.0, smooker/ecu-explorer/imiev-hacking-tools
  GPL-3.0, NaleenB MIT) önceliklidir.

### 2.7 Tam dosya ledger'ı (URL / commit / lisans / bayt)

Aşağıdaki tablolar §2.2–2.6'da indirilen **116 dosyanın** tamamını listeler; her repo
başlığında commit SHA, lisans ve URL tabanı vardır; satırdaki upstream path URL tabanına
eklenerek nihai URL elde edilir. OBDb'nin 59 dosyası §2.4 tablosunda (repo commit'i + 4
dosyanın baytlarıyla) tam olarak listelenmiştir. Toplam: 116 + 59 = **175 dosya /
1.869.219 B**.

#### `SenseiIssei/Caruspex` — MIT · commit `2f28b1a41973f5711304e7f7663133d4e21007d7`
URL tabanı: `https://raw.githubusercontent.com/SenseiIssei/Caruspex/2f28b1a41973f5711304e7f7663133d4e21007d7/` · **5 dosya / 124479 B**

| Upstream path | Lokal yol (`data/mitsubishi/…`) | Boyut (B) |
| :--- | :--- | ---: |
| `LICENSE` | `caruspex/LICENSE` | 1068 |
| `data/ecus/mitsubishi.csv` | `caruspex/data/ecus/mitsubishi.csv` | 3442 |
| `data/pids/mitsubishi-i-miev.csv` | `caruspex/data/pids/mitsubishi-i-miev.csv` | 5238 |
| `data/shapes/world_mitsubishi.csv` | `caruspex/data/shapes/world_mitsubishi.csv` | 74243 |
| `data/vehicles/world_mitsubishi.csv` | `caruspex/data/vehicles/world_mitsubishi.csv` | 40488 |

#### `FourthSymmetriad/Mitsubishi-2011-i-MiEV-DBC` — CC0-1.0 · commit `28c5aa4cca3f3ece95932270022f1c2923f7da7e`
URL tabanı: `https://raw.githubusercontent.com/FourthSymmetriad/Mitsubishi-2011-i-MiEV-DBC/28c5aa4cca3f3ece95932270022f1c2923f7da7e/` · **4 dosya / 32407 B**

| Upstream path | Lokal yol (`data/mitsubishi/…`) | Boyut (B) |
| :--- | :--- | ---: |
| `LICENSE` | `opendbc/imiev-2011/LICENSE` | 7048 |
| `README.md` | `opendbc/imiev-2011/README.md` | 131 |
| `imiev_bat_can.dbc` | `opendbc/imiev-2011/imiev_bat_can.dbc` | 14159 |
| `imiev_main_can.dbc` | `opendbc/imiev-2011/imiev_main_can.dbc` | 11069 |

#### `devclef/imiev-dbc` — GPL-3.0 · commit `c01d04c883232ae0d32d18a5405d6349d2399cfa`
URL tabanı: `https://raw.githubusercontent.com/devclef/imiev-dbc/c01d04c883232ae0d32d18a5405d6349d2399cfa/` · **26 dosya / 55239 B**

| Upstream path | Lokal yol (`data/mitsubishi/…`) | Boyut (B) |
| :--- | :--- | ---: |
| `README` | `opendbc/imiev-devclef/README` | 226 |
| `LICENSE` | `opendbc/imiev-devclef/LICENSE` | 35149 |
| `imiev.dbc` | `opendbc/imiev-devclef/imiev.dbc` | 7091 |
| `confirmed.pids` | `opendbc/imiev-devclef/confirmed.pids` | 1349 |
| `tools/README` | `refs/imiev-devclef/tools/README` | 1154 |
| `tools/pids/0x012.yaml` | `refs/imiev-devclef/tools/pids/0x012.yaml` | 210 |
| `tools/pids/0x101.yaml` | `refs/imiev-devclef/tools/pids/0x101.yaml` | 210 |
| `tools/pids/0x149.yaml` | `refs/imiev-devclef/tools/pids/0x149.yaml` | 245 |
| `tools/pids/0x200.yaml` | `refs/imiev-devclef/tools/pids/0x200.yaml` | 381 |
| `tools/pids/0x208.yaml` | `refs/imiev-devclef/tools/pids/0x208.yaml` | 563 |
| `tools/pids/0x210.yaml` | `refs/imiev-devclef/tools/pids/0x210.yaml` | 264 |
| `tools/pids/0x215.yaml` | `refs/imiev-devclef/tools/pids/0x215.yaml` | 233 |
| `tools/pids/0x231.yaml` | `refs/imiev-devclef/tools/pids/0x231.yaml` | 287 |
| `tools/pids/0x285.yaml` | `refs/imiev-devclef/tools/pids/0x285.yaml` | 259 |
| `tools/pids/0x298.yaml` | `refs/imiev-devclef/tools/pids/0x298.yaml` | 355 |
| `tools/pids/0x346.yaml` | `refs/imiev-devclef/tools/pids/0x346.yaml` | 210 |
| `tools/pids/0x373.yaml` | `refs/imiev-devclef/tools/pids/0x373.yaml` | 672 |
| `tools/pids/0x374.yaml` | `refs/imiev-devclef/tools/pids/0x374.yaml` | 537 |
| `tools/pids/0x384.yaml` | `refs/imiev-devclef/tools/pids/0x384.yaml` | 497 |
| `tools/pids/0x389.yaml` | `refs/imiev-devclef/tools/pids/0x389.yaml` | 812 |
| `tools/pids/0x3A4.yaml` | `refs/imiev-devclef/tools/pids/0x3A4.yaml` | 1453 |
| `tools/pids/0x412.yaml` | `refs/imiev-devclef/tools/pids/0x412.yaml` | 395 |
| `tools/pids/0x418.yaml` | `refs/imiev-devclef/tools/pids/0x418.yaml` | 414 |
| `tools/pids/0x424.yaml` | `refs/imiev-devclef/tools/pids/0x424.yaml` | 1528 |
| `tools/pids/0x696.yaml` | `refs/imiev-devclef/tools/pids/0x696.yaml` | 412 |
| `tools/pids/0x697.yaml` | `refs/imiev-devclef/tools/pids/0x697.yaml` | 333 |

#### `billyjack2/CAN-DBC-Collection` — lisans dosyası yok (topluluk) · commit `6e2f88fd6cd9c1f47d0db7bd022711b106f27027`
URL tabanı: `https://raw.githubusercontent.com/billyjack2/CAN-DBC-Collection/6e2f88fd6cd9c1f47d0db7bd022711b106f27027/` · **3 dosya / 6976 B**

| Upstream path | Lokal yol (`data/mitsubishi/…`) | Boyut (B) |
| :--- | :--- | ---: |
| `README.md` | `opendbc/can-dbc-collection/README.md` | 674 |
| `MITSUBISHI/COLT/can1v3.dbc` | `opendbc/can-dbc-collection/MITSUBISHI/COLT/can1v3.dbc` | 3419 |
| `MITSUBISHI/EVO_10/can1v3.dbc` | `opendbc/can-dbc-collection/MITSUBISHI/EVO_10/can1v3.dbc` | 2883 |

#### `kierandrewett/obd` — MIT · commit `687ad3ce83259e92373c12cc2b4c72ac44ea2fa1`
URL tabanı: `https://raw.githubusercontent.com/kierandrewett/obd/687ad3ce83259e92373c12cc2b4c72ac44ea2fa1/` · **2 dosya / 2559 B**

| Upstream path | Lokal yol (`data/mitsubishi/…`) | Boyut (B) |
| :--- | :--- | ---: |
| `LICENSE` | `dtc/kierandrewett/LICENSE` | 1071 |
| `dtc_codes/mitsubishi.json` | `dtc/kierandrewett/mitsubishi.json` | 1488 |

#### `parhipov/OBDScanner` — MIT · commit `af1ca44704281e1ff3e2ed84cb55bd92dd9bb996`
URL tabanı: `https://raw.githubusercontent.com/parhipov/OBDScanner/af1ca44704281e1ff3e2ed84cb55bd92dd9bb996/` · **3 dosya / 32639 B**

| Upstream path | Lokal yol (`data/mitsubishi/…`) | Boyut (B) |
| :--- | :--- | ---: |
| `LICENSE` | `dtc/parhipov/LICENSE` | 1071 |
| `core/data/dtc/mitsubishi.json` | `dtc/parhipov/mitsubishi.json` | 4980 |
| `core/data/cars/mitsubishi.json` | `refs/parhipov/cars-mitsubishi.json` | 26588 |

#### `dalathegreat/Battery-Emulator` — GPL-3.0 · commit `fa587267c16976ebf477fdbf35f504a378abf7c2`
URL tabanı: `https://raw.githubusercontent.com/dalathegreat/Battery-Emulator/fa587267c16976ebf477fdbf35f504a378abf7c2/` · **3 dosya / 44515 B**

| Upstream path | Lokal yol (`data/mitsubishi/…`) | Boyut (B) |
| :--- | :--- | ---: |
| `LICENSE` | `refs/battery-emulator/LICENSE` | 35149 |
| `Software/src/battery/IMIEV-CZERO-ION-BATTERY.h` | `refs/battery-emulator/IMIEV-CZERO-ION-BATTERY.h` | 1725 |
| `Software/src/battery/IMIEV-CZERO-ION-BATTERY.cpp` | `refs/battery-emulator/IMIEV-CZERO-ION-BATTERY.cpp` | 7641 |

#### `smooker/obd` — GPL-3.0 · commit `5a23e5f08a3c2813aaab91ef8a8125d37d462d4f`
URL tabanı: `https://raw.githubusercontent.com/smooker/obd/5a23e5f08a3c2813aaab91ef8a8125d37d462d4f/` · **5 dosya / 58194 B**

| Upstream path | Lokal yol (`data/mitsubishi/…`) | Boyut (B) |
| :--- | :--- | ---: |
| `LICENSE` | `refs/smooker-obd/LICENSE` | 35149 |
| `README.md` | `refs/smooker-obd/README.md` | 4991 |
| `ecu/README.md` | `refs/smooker-obd/ecu/README.md` | 2354 |
| `ecu/PIDS.md` | `refs/smooker-obd/ecu/PIDS.md` | 9389 |
| `ecu/DTC.md` | `refs/smooker-obd/ecu/DTC.md` | 6311 |

#### `harshadura/Lancer-Scan` — MIT · commit `1901baec88836abdc43ad4de969ac4e27f13ce32`
URL tabanı: `https://raw.githubusercontent.com/harshadura/Lancer-Scan/1901baec88836abdc43ad4de969ac4e27f13ce32/` · **9 dosya / 11127 B**

| Upstream path | Lokal yol (`data/mitsubishi/…`) | Boyut (B) |
| :--- | :--- | ---: |
| `LICENSE` | `refs/lancer-scan/LICENSE` | 1084 |
| `README.md` | `refs/lancer-scan/README.md` | 102 |
| `NOTES` | `refs/lancer-scan/NOTES` | 1565 |
| `libftdimut-credits.md` | `refs/lancer-scan/libftdimut-credits.md` | 170 |
| `libftdimut.h` | `refs/lancer-scan/libftdimut.h` | 287 |
| `libftdimut.c` | `refs/lancer-scan/libftdimut.c` | 2038 |
| `main.c` | `refs/lancer-scan/main.c` | 4393 |
| `test.c` | `refs/lancer-scan/test.c` | 1258 |
| `Makefile` | `refs/lancer-scan/Makefile` | 230 |

#### `harshadura/libmut` — GPL-2.0-or-later (libmut/COPYING; libmut-rs README) · commit `7cd3f1da9bea00652f0ee9dfd40258882a7080f7`
URL tabanı: `https://raw.githubusercontent.com/harshadura/libmut/7cd3f1da9bea00652f0ee9dfd40258882a7080f7/` · **6 dosya / 33552 B**

| Upstream path | Lokal yol (`data/mitsubishi/…`) | Boyut (B) |
| :--- | :--- | ---: |
| `README.md` | `refs/libmut/README.md` | 224 |
| `libmut/COPYING` | `refs/libmut/COPYING` | 15145 |
| `libmut/mut.h` | `refs/libmut/mut.h` | 3954 |
| `libmut/mut_init.c` | `refs/libmut/mut_init.c` | 6613 |
| `libmut/mut_connect.c` | `refs/libmut/mut_connect.c` | 1986 |
| `libmut/tools/MacLogger/specs/requestID.xml` | `refs/libmut/requestID.xml` | 5630 |

#### `jeremy-prater/libmut-rs` — GPL-2.0 (LICENSE) · commit `858a3711de040c66ef1edddddc8295470bbc746b`
URL tabanı: `https://raw.githubusercontent.com/jeremy-prater/libmut-rs/858a3711de040c66ef1edddddc8295470bbc746b/` · **3 dosya / 8219 B**

| Upstream path | Lokal yol (`data/mitsubishi/…`) | Boyut (B) |
| :--- | :--- | ---: |
| `LICENSE` | `refs/libmut-rs/LICENSE` | 578 |
| `README.md` | `refs/libmut-rs/README.md` | 3827 |
| `src/protocol.rs` | `refs/libmut-rs/protocol.rs` | 3814 |

#### `bonybrown/imiev-hacking-tools` — GPL-3.0 · commit `3294725363a98ba49d73afc25eb0e69ba7109117`
URL tabanı: `https://raw.githubusercontent.com/bonybrown/imiev-hacking-tools/3294725363a98ba49d73afc25eb0e69ba7109117/` · **8 dosya / 113830 B**

| Upstream path | Lokal yol (`data/mitsubishi/…`) | Boyut (B) |
| :--- | :--- | ---: |
| `LICENSE` | `refs/imiev-hacking-tools/LICENSE` | 35149 |
| `README.md` | `refs/imiev-hacking-tools/README.md` | 2625 |
| `MUT3/README.md` | `refs/imiev-hacking-tools/MUT3/README.md` | 16330 |
| `MUT3/mut-metadata-extraction/exploring-commondb.py` | `refs/imiev-hacking-tools/MUT3/exploring-commondb.py` | 17850 |
| `MUT3/mut-metadata-extraction/ecu_function_translator.py` | `refs/imiev-hacking-tools/MUT3/ecu_function_translator.py` | 33939 |
| `bmu/README.md` | `refs/imiev-hacking-tools/bmu/README.md` | 2087 |
| `ev-ecu/README.md` | `refs/imiev-hacking-tools/ev-ecu/README.md` | 4321 |
| `EcuFlash/README.md` | `refs/imiev-hacking-tools/EcuFlash/README.md` | 1529 |

#### `colecrouter/ecu-explorer` — GPL-3.0 · commit `cccc7150cf8dfc6c5d7659004513686cd99d6cf2`
URL tabanı: `https://raw.githubusercontent.com/colecrouter/ecu-explorer/cccc7150cf8dfc6c5d7659004513686cd99d6cf2/` · **12 dosya / 196739 B**

| Upstream path | Lokal yol (`data/mitsubishi/…`) | Boyut (B) |
| :--- | :--- | ---: |
| `LICENSE` | `refs/ecu-explorer/LICENSE` | 32227 |
| `PROTOCOL_SUPPORT.md` | `refs/ecu-explorer/PROTOCOL_SUPPORT.md` | 19118 |
| `specs/EvoScan_Protocol_Analysis.md` | `refs/ecu-explorer/specs/EvoScan_Protocol_Analysis.md` | 37812 |
| `specs/MUT3_CAN_PRIMARY_LOGGING.md` | `refs/ecu-explorer/specs/MUT3_CAN_PRIMARY_LOGGING.md` | 11234 |
| `specs/MUT3_LOGGING_CAPABILITIES.md` | `refs/ecu-explorer/specs/MUT3_LOGGING_CAPABILITIES.md` | 27853 |
| `specs/MUT3_LOGGING_SYSTEM_MODEL.md` | `refs/ecu-explorer/specs/MUT3_LOGGING_SYSTEM_MODEL.md` | 5959 |
| `packages/device/protocols/mut3/src/logging-profiles.ts` | `refs/ecu-explorer/mut3/logging-profiles.ts` | 10643 |
| `packages/device/protocols/mut3/src/mode23-parameters.ts` | `refs/ecu-explorer/mut3/mode23-parameters.ts` | 5881 |
| `packages/device/protocols/mut3/src/rax-decoder.ts` | `refs/ecu-explorer/mut3/rax-decoder.ts` | 15419 |
| `packages/device/protocols/mut3/src/rax-parameters.ts` | `refs/ecu-explorer/mut3/rax-parameters.ts` | 16051 |
| `packages/device/protocols/mut3/src/mutiii-can-profile.ts` | `refs/ecu-explorer/mut3/mutiii-can-profile.ts` | 12029 |
| `packages/device/protocols/mut3/src/security.ts` | `refs/ecu-explorer/mut3/security.ts` | 2513 |

#### `plaes/i-miev-obd2` — lisans dosyası yok (topluluk) · commit `14448709726b0033d58b81e21867146fe437fc58`
URL tabanı: `https://raw.githubusercontent.com/plaes/i-miev-obd2/14448709726b0033d58b81e21867146fe437fc58/` · **2 dosya / 7446 B**

| Upstream path | Lokal yol (`data/mitsubishi/…`) | Boyut (B) |
| :--- | :--- | ---: |
| `README.rst` | `refs/plaes-i-miev-obd2/README.rst` | 2697 |
| `docs/research.txt` | `refs/plaes-i-miev-obd2/research.txt` | 4749 |

#### `phauxcamus/mitsumirage-canbus-decoding` — lisans dosyası yok (topluluk) · commit `a2c3c4f3abbe4f9857efa9cdae7840a643327bfe`
URL tabanı: `https://raw.githubusercontent.com/phauxcamus/mitsumirage-canbus-decoding/a2c3c4f3abbe4f9857efa9cdae7840a643327bfe/` · **5 dosya / 11412 B**

| Upstream path | Lokal yol (`data/mitsubishi/…`) | Boyut (B) |
| :--- | :--- | ---: |
| `README.md` | `refs/mirage-canbus-decoding/README.md` | 154 |
| `ELM327 Commands.md` | `refs/mirage-canbus-decoding/ELM327 Commands.md` | 1289 |
| `Nodes/README.md` | `refs/mirage-canbus-decoding/Nodes/README.md` | 8690 |
| `Nodes/45x.md` | `refs/mirage-canbus-decoding/Nodes/45x.md` | 427 |
| `Nodes/Template.md` | `refs/mirage-canbus-decoding/Nodes/Template.md` | 852 |

#### `projectgus/mitsubishi-outlander-phev-can-logs` — CC0-1.0 · commit `6ec74e0987df563f4e0067049fdc03d59743cce4`
URL tabanı: `https://raw.githubusercontent.com/projectgus/mitsubishi-outlander-phev-can-logs/6ec74e0987df563f4e0067049fdc03d59743cce4/` · **6 dosya / 17714 B**

| Upstream path | Lokal yol (`data/mitsubishi/…`) | Boyut (B) |
| :--- | :--- | ---: |
| `LICENSE` | `refs/outlander-phev-can-logs/LICENSE` | 7048 |
| `README.md` | `refs/outlander-phev-can-logs/README.md` | 668 |
| `ev-bmu/README.md` | `refs/outlander-phev-can-logs/ev-bmu/README.md` | 7975 |
| `main-ev/README.md` | `refs/outlander-phev-can-logs/main-ev/README.md` | 1775 |
| `ev-bmu/battery-current.gdf` | `refs/outlander-phev-can-logs/ev-bmu/battery-current.gdf` | 86 |
| `ev-bmu/battery-and-ac.gdf` | `refs/outlander-phev-can-logs/ev-bmu/battery-and-ac.gdf` | 162 |

#### `desertod666/imiev-can-preheat` — MIT · commit `fb1a4db8f62c9799415c486cf94d7398e59a598b`
URL tabanı: `https://raw.githubusercontent.com/desertod666/imiev-can-preheat/fb1a4db8f62c9799415c486cf94d7398e59a598b/` · **3 dosya / 13603 B**

| Upstream path | Lokal yol (`data/mitsubishi/…`) | Boyut (B) |
| :--- | :--- | ---: |
| `LICENSE` | `refs/imiev-can-preheat/LICENSE` | 1068 |
| `README.md` | `refs/imiev-can-preheat/README.md` | 8401 |
| `include/preheat_protocol.h` | `refs/imiev-can-preheat/preheat_protocol.h` | 4134 |

#### `lazyc0d3/Outlander-PHEV-CYD-monitor` — Non-Commercial (özel; ticari kullanım yasak) · commit `16ef68f60afd21967872224048b1067215ead80a`
URL tabanı: `https://raw.githubusercontent.com/lazyc0d3/Outlander-PHEV-CYD-monitor/16ef68f60afd21967872224048b1067215ead80a/` · **5 dosya / 16038 B**

| Upstream path | Lokal yol (`data/mitsubishi/…`) | Boyut (B) |
| :--- | :--- | ---: |
| `LICENSE` | `refs/outlander-phev-cyd-monitor/LICENSE` | 492 |
| `README.md` | `refs/outlander-phev-cyd-monitor/README.md` | 14638 |
| `METRIC-NOTES.txt` | `refs/outlander-phev-cyd-monitor/METRIC-NOTES.txt` | 335 |
| `PHEV-V4-NOTES.txt` | `refs/outlander-phev-cyd-monitor/PHEV-V4-NOTES.txt` | 214 |
| `PHEV-V5-NOTES.txt` | `refs/outlander-phev-cyd-monitor/PHEV-V5-NOTES.txt` | 359 |

#### `NaleenB/obd-profile-logger` — MIT · commit `b828f92b1e072c39388b20514db09dbbcd0bf813`
URL tabanı: `https://raw.githubusercontent.com/NaleenB/obd-profile-logger/b828f92b1e072c39388b20514db09dbbcd0bf813/` · **4 dosya / 106734 B**

| Upstream path | Lokal yol (`data/mitsubishi/…`) | Boyut (B) |
| :--- | :--- | ---: |
| `LICENSE` | `refs/obd-profile-logger/LICENSE` | 1071 |
| `profiles/README.md` | `refs/obd-profile-logger/profiles/README.md` | 12690 |
| `profiles/mitsubishi/outlander-2016-4n14.json` | `refs/obd-profile-logger/profiles/mitsubishi/outlander-2016-4n14.json` | 89804 |
| `Core/Sources/OBDCore/MUT21.swift` | `refs/obd-profile-logger/MUT21.swift` | 3169 |

#### `linuxkafe/caniOn-rebirth` — lisans dosyası yok (temiz oda topluluk dokümanı) · commit `df4472f235f3cbbc51ec8d03154a0869acd39f67`
URL tabanı: `https://raw.githubusercontent.com/linuxkafe/caniOn-rebirth/df4472f235f3cbbc51ec8d03154a0869acd39f67/` · **2 dosya / 20609 B**

| Upstream path | Lokal yol (`data/mitsubishi/…`) | Boyut (B) |
| :--- | :--- | ---: |
| `README.md` | `refs/canion-rebirth/README.md` | 9822 |
| `docs/PROTOCOL.md` | `refs/canion-rebirth/PROTOCOL.md` | 10787 |

### 2.8 İkinci tur arama notları (GitHub repo + code search)

`gh api search/repositories` ve `gh api search/code` sorguları (2026-12-24):

| Sorgu / kaynak | Sonuç | Karar |
| :--- | :--- | :--- |
| `orgs/OBDb/repos` 1–10. sayfa (954 repo) | 15 Mitsubishi repo | **indirildi** (§2.4) |
| code `repo:commaai/opendbc mitsubishi` | 0 sonuç | opendbc'ta Mitsubishi DBC yok; 0 dosya |
| code `mitsubishi filename:dbc` | `billyjack2/CAN-DBC-Collection` (`MITSUBISHI/COLT/can1v3.dbc`, `MITSUBISHI/EVO_10/can1v3.dbc`) + alakasız `db`/`.html` eşleşmeleri | **indirildi** (2 DBC + README; lisans dosyası yok) |
| repo `mitsubishi dbc`, `mitsubishi can dbc`, `miev dbc` | `devclef/imiev-dbc` (GPL-3.0), `FourthSymmetriad/Mitsubishi-2011-i-MiEV-DBC` (CC0-1.0), `Modellfan/iMIEV-DBC` (lisanssız) | İlk ikisi **indirildi**; `Modellfan` lisanssız mükerrer → atlandı |
| repo `mitsubishi can`, `mitsubishi obd2`, `imiev can` | `projectgus/mitsubishi-outlander-phev-can-logs` (CC0, büyük loglar), `arber333/...` (fork, sadece stub CSV), `desertod666/imiev-can-preheat` (MIT), `linuxkafe/caniOn-rebirth`, `lazyc0d3/Outlander-PHEV-CYD-monitor`, `bvalchev85-ctrl/outlander-phev-cmu-tester` (MIT donanım), `Mrowka1/iMievCan`, `luggi/imiev_bmu_display`, `bonybrown/imiev-data-display` | README/doküman/küçük protokol dosyaları **indirildi**; büyük CSV loglar, donanım tasarım dosyaları ve lisanssız uygulama kaynakları indirilmedi |
| repo `mitsubishi obd pid`, `mitsubishi pids`, `mitsubishi torque pro` | `plaes/i-miev-obd2` (lisans dosyası yok), `harshadura/Lancer-Scan` (MIT), `NaleenB/obd-profile-logger` (MIT; Outlander 2016 profil JSON), `KaweMaximo/kanri` (MIT, jenerik), `quangnguyenken123-bit/obd2-xpander-app` (MIT, jenerik) | İlk üçü **indirildi**; jenerik uygulamalar atlandı |
| code `mitsubishi MUT-III request`, repo `mitsubishi mut-iii`, `mut iii mitsubishi` | `harshadura/libmut`, `jeremy-prater/libmut-rs`, `colecrouter/ecu-explorer`, `bonybrown/imiev-hacking-tools`, `smooker/obd`, `alfaslash/mut-3-se-connector`, `NaleenB/obd-profile-logger` | Protokol/doküman dosyaları **indirildi**; `alfaslash` yalnız site HTML → atlandı |
| repo `mitsubishi odx`, `mitsubishi seed key` | ODX/PDX veya seed-key verisi yok; gürültü/kelime listeleri | Bulunamadı |
| repo `mitsubishi ecu` | `Luke-H7/Mitsubishi-ECU` (Ghidra script), `colecrouter/ecu-explorer` (ROM/protokol), `modifiedmitsubishi/Ecuflash-Defs-MitsubishiMagna` (lisanssız ROM tanımları), `Sluder/function-parser`, `RcusStackwalker/*` | Tanılama ECU JSON/ODX değil; yalnız `ecu-explorer` protokol dokümanları **indirildi** |
| repo `mitsubishi l200 triton can`, `mitsubishi asx`, `mitsubishi eclipse cross obd` | L200/Triton/ASX/Eclipse Cross'a özel PID/DBC repo'su yok; `commandp0st/Mitsubishi-ASX` (lisanssız 15 MB proje), OBDb ASX | OBDb ASX **indirildi**; lisanssız proje atlandı |
| code `mitsubishi l200 filename:csv`, `mitsubishi obd pid filename:csv` | Fiyat/satış CSV'leri, alakasız veri setleri | Teşhis verisi değil → indirilmedi |
| `Libre-Diagnosctic` / `HaulLogic` ağaçları | Mitsubishi dosyası yok | 0 dosya |
| `erdesigns-eu/Delphi-OBD` | Mitsubishi katalog JSON'ları var, lisans **proprietary** | **indirilmedi** |

Sonuç: açık kaynakta Mitsubishi için **gerçek ECU tanım JSON'u (ddt4all formatı), ODX/PDX
DiagLayer paketi, DID/rutin/aktüatör tablosu veya UDS seed-key algoritma/seviye tablosu
bulunamadı**; bulunanlar 5 DBC, 15 OBDb repo (59 dosya), 4 Caruspex veri dosyası, 2 DTC
JSON'u (28 + 33 kod), Automotive-9 `Mitsubishi` (3.998 kod) ve topluluk MUT-III/Evo X/
i-MiEV/ASX 4N13/Outlander PHEV/Mirage/Lancer protokol-PID referanslarıdır. MUT-III SE
kapalı kaynak ekosistemdir; ikilileri/şifreli XML'leri kullanılmadı.

---

## 3. Entegrasyon: `oem_mitsubishi.rs` API

Dosya: `crates/openlaunch-core/src/oem_mitsubishi.rs` (yalnız std + crate içi
`automotive9`, `dbc`, `json`, `obdb`, `transport`; harici crate yok). `lib.rs` zaten
`pub mod oem_mitsubishi;` kaydını içeriyordu; paylaşılan dosya değiştirilmedi.

| Öğe | İmza / açıklama |
| :--- | :--- |
| `MitsubishiTier` | `pub enum MitsubishiTier { A, B }`, `as_str() -> &'static str` (`"A"`/`"B"`) |
| `MitsubishiModel` | `pub struct MitsubishiModel { pub id, brand, model, years, platform: &'static str, pub tier: MitsubishiTier }` |
| `MITSUBISHI_MODELS` | `pub static MITSUBISHI_MODELS: &[MitsubishiModel]` — 18 aile (11 Tier A + 7 Tier B; marka `mitsubishi`) |
| `tier_a_models()` | `Vec<&'static MitsubishiModel>` — 11 Tier A |
| `tier_b_models()` | `Vec<&'static MitsubishiModel>` — 7 Tier B |
| `models_by_brand(brand)` | Marka id'sine göre (trim, case-insensitive) katalog sırası; bilinmeyen marka boş |
| `model_by_id(id)` | Id'ye göre (trim, case-insensitive) `Option<&'static MitsubishiModel>` |
| `MitsubishiSources` | `root, dbc_files, dbc_messages, dbc_signals, caruspex_files, obdb_repos, obdb_commands, obdb_signals, dtc_files, other_files` + `to_json()` (10 alanlı JSON objesi) |
| `scan_mitsubishi_dir(dir)` | `Result<MitsubishiSources>`; özyinelemeli sıralı tarama; `*.dbc` → `DbcDatabase::parse` (malformed dosya sayılır, mesaj/sinyal eklemez); `caruspex` bileşeni altındaki diğer dosyalar → `caruspex_files`; `obdb` + `default.json` → `obdb_repos` (her zaman sayılır) + `ObdbFile::parse` ile komut/sinyal; `dtc` altındaki `.json` → `dtc_files`; kalanlar → `other_files`. Eksik/okunamayan/dosya yolu → `Err(Error::Io)` |
| `mitsubishi_report_json(sources)` | Deterministik JSON: `models_total`, `tier_a_total`, `tier_b_total`, `brands` (`[{brand, models, tier_a, tier_b}]`, sıra `mitsubishi`), `models` (`[{id, brand, model, years, platform, tier}]`), opsiyonel `sources` (`Some` ise) |
| `mitsubishi_dtc_lookup(auto9, code)` | `mitsubishi` marka id'si için `automotive9::brand_manufacturers` → `Auto9Db::lookup_named`; `(manufacturer, description)` çiftleri, dedupe, sıra korumalı; eşleme mevcut olduğundan gerçek kodlarda dolu döner |

Ana ajan CLI entegrasyonu için öneri: `oem-mitsubishi <mitsubishi_dir> [dtc <code>
[auto9_dir]]` alt komutu `mitsubishi_report_json(Some(&scan_mitsubishi_dir("data/mitsubishi")?))`
çıktısını `json::stringify` ile basabilir; `--dtc` için `mitsubishi_dtc_lookup(&auto9, code)`
kullanılabilir (Automotive-9 `Mitsubishi` sözlüğü ve marka eşlemesi hazır olduğu için
`P0301`/`B1000` gibi kodlarda `count > 0` döner). Katalog sorguları `tier_a_models()` /
`tier_b_models()` / `models_by_brand("mitsubishi")` / `model_by_id()` üzerinden yapılabilir.
Marka kimliği `mitsubishi`; `vin.rs`/`brands.rs`/`dtc_resolver.rs` paylaşılan dosyalarına
dokunulmadı (Mitsubishi WMI/paket/aile kaydı ana ajanın ilerideki işi).

---

## 4. Eksikler (gap list) ve entegrasyon uyarıları

### 4.1 Kritik içerik eksikleri (`BLOCKED-USER-SEARCH` / `BLOCKED-HARDWARE`)

1. **ECU JSON / ddt4all projesi yok:** `data/ddt4all/` 185 proje anahtarı (Renault 125,
   Nissan 20, Dacia 17, Daimler 6, Lada 4, Alpine 3, Rsm 2, Mobilize 1, Contrôle 3,
   Ddt_Training 2, `All` 1, `Partners` 1); Mitsubishi için **0 proje, 0 ddt4all ECU JSON,
   0 request/DID/rutin**. `ecu-json` 5.674 dosyanın hiçbiri Mitsubishi araç ECU'su
   değildir.
2. **ODX/PDX yok:** `odx.rs` parser mevcut; Mitsubishi için hiçbir `.odx`/`.pdx` dosyası
   bulunamadı (0).
3. **DID / rutin / aktüatör / seed-key verisi yok (yapılandırılmış):** CAN ID/DID tabloları
   DBC/OBDb/Caruspex/refs ile sınırlı; ddt4all/ODX tarzı ECU başına DID/rutin/aktüatör
   tanımı yok. `seedkey.rs`'te Mitsubishi/MUT-III algoritması yok; topluluk MUT-III
   referansları (`libmut`, `Lancer-Scan`, `ecu-explorer`, `imiev-hacking-tools`, `smooker`)
   yalnız doküman/kaynaktır, crate'e bağlanmadı. Uydurma DID/rutin/aktüatör/seed-key
   eklenmedi.
4. **MUT-III SE kapalı kaynak:** CommonDB/VIN_Selection `.exdf` XML'leri şifreli ticari
   paket içindedir; ikililer/şifreli XML'ler kopyalanmadı. Yalnız açık lisanslı topluluk
   dokümanları (GPL/MIT vb.) referans alındı.
5. **OBDb kapsam boşlukları:** 4 boş repo (`Mitsubishi-Challenger`,
   `Mitsubishi-Eclipse-Cross-PHEV`, `Mitsubishi-Mirage`, `Mitsubishi-Pajero`); Xpander,
   Xforce, Destinator, eK X EV/eK Wagon, Minicab MiEV, i-MiEV, Grandis, Attrage için ayrı
   OBDb repo'su yok. `Mitsubishi-Colt` repo'su 15 komut / 32 sinyal ile sınırlıdır.
   `Mitsubishi-Outlander-PHEV` (99/323) PHEV batarya verisi için en zengin açık settir;
   i-MiEV için OBDb repo'su olmasa da Caruspex PID CSV, 3 DBC, `refs/plaes-i-miev-obd2`,
   `refs/canion-rebirth/PROTOCOL.md`, `refs/imiev-devclef` ve `refs/imiev-can-preheat`
   mevcuttur (parser'a bağlı değil).
6. **L200/Triton, ASX, Eclipse Cross, Pajero Sport, Lancer, Colt için DID/rutin yok:**
   Bu modeller için OBDb signalsetleri (Triton 89/218, ASX 64/161, Eclipse Cross 114/264,
   Montero Sport 53/168, Lancer 49/118, Colt 15/32) ve Caruspex `ecus/mitsubishi.csv`
   CAN adres notları vardır; ECU JSON/ODX/rutin/aktüatör tanımı yoktur.
7. **Lisans kısıtları:** `erdesigns-eu/Delphi-OBD` proprietary olduğu için indirilmedi;
   `lazyc0d3` Non-Commercial; `billyjack2`, `plaes`, `phauxcamus`, `canion-rebirth`
   lisans dosyasız topluluk kaynaklarıdır (yalnız lokal referans). `Libre-Diagnosctic`,
   `HaulLogic` ve `commaai/opendbc` Mitsubishi içermez.
8. **Gerçek donanım doğrulaması yok — `BLOCKED-HARDWARE`:** tüm testler fixture/simülatör
   + lokal veri taraması; gerçek araç/ECU üzerinde CAN, UDS, MUT-III, DTC, aktüatör veya
   seed-key doğrulaması yapılmadı. MUT-III SE / J2534 donanımı olmadan MUT-III oturumları
   doğrulanamaz.

### 4.2 Önerilen sıradaki adımlar (küçük, izole)

- `refs/` altındaki açık lisanslı tabloları (smooker ASX 4N13 PID/DTC, NaleenB Outlander
  2016 profili, devclef i-MiEV PID YAML'ları, ecu-explorer Evo X Mode23/RAX) tarayıcıya
  bağlamak ayrı bir importer işidir; şu an `oem_mitsubishi.rs` yalnız DBC/Caruspex/OBDb/
  DTC JSON sayar.
- Kullanıcı deep-search promptu (§5) ile ECU JSON/ODX/PDX/DID/rutin/seed-key verisi
  sağlandığında `oem_mitsubishi.rs` tarayıcısına yeni kaynak türleri eklenebilir.
- Mitsubishi için `brands.rs` simülasyon paketi, `vin.rs` WMI eşlemesi (11 WMI adayı
  `refs/parhipov/cars-mitsubishi.json` içinde) ve `dtc_resolver.rs` aile kaydı paylaşılan
  dosya değişikliği gerektirir; bu WP'de yapılmadı.
- OBDb boş repolar (`Mirage`, `Pajero`, `Challenger`, `Eclipse-Cross-PHEV`) ve eksik
  modeller (Xpander, Xforce, Destinator, eK X EV/eK Wagon, Minicab MiEV, i-MiEV) için
  kullanıcı deep-search / topluluk katkısı takip edilmeli.

---

## 5. Kullanıcı deep-search prompt'u — `BLOCKED-USER-SEARCH`

```text
Amaç: OpenLaunch-TR (kişisel, ticari olmayan diyagnostik platform) için Mitsubishi OEM
veri derinliğini artırmak. Aşağıdaki marka/model/ECU/veri eksiklerini deep search ile
internette ara ve bulduğun kaynakların URL'lerini, lisansını, commit/branch'ini, dosya
türlerini, boyutlarını ve içerik özetlerini (mümkünse indirilebilir ham dosya/bağlantı)
döndür.

Marka grubu: Mitsubishi (WP4 öncelik #12)
Öncelikli modeller (Tier A, 11): L200/Triton (2006–2025), ASX (2010–2023), Outlander
(2007–2024), Eclipse Cross (2017–2025), Space Star/Mirage (2013–2024), Attrage
(2013–2023), Pajero/Montero (2006–2021), Pajero Sport (2008–2025), Lancer (2005–2019),
Grandis (2005–2011), Colt (2023–2025, Renault CMF-B).
Tier B adayları (7): Outlander PHEV (2013–2025), Xpander (2017–2025), Xforce (2023–2025),
Destinator (2025+), eK X EV / eK Wagon (2022–2025), Minicab MiEV (2011–2021), i-MiEV
(2009–2021).

Elimizde olanlar (lokal, gitignored, data/mitsubishi/ ≈1,78 MiB / 175 dosya):
- data/mitsubishi/opendbc/: 5 DBC — i-MiEV batarya + ana CAN (CC0, 50/218 + 31/143),
  devclef i-MiEV (GPL-3.0, 21/58), Colt ve Evo X DBC (lisanssız topluluk, 9/20 + 9/15);
  toplam 120 mesaj / 454 sinyal. commaai/opendbc master'da Mitsubishi DBC yok.
- data/mitsubishi/caruspex/: 5 dosya (ecus/mitsubishi.csv, pids/mitsubishi-i-miev.csv,
  shapes/world_mitsubishi.csv, vehicles/world_mitsubishi.csv, LICENSE).
- data/mitsubishi/obdb/: 15 OBDb repo (CC BY-SA 4.0), 59 dosya, 898 komut / 2.420 sinyal;
  4 repo boş (Challenger, Eclipse-Cross-PHEV, Mirage, Pajero); Mitsubishi 183/579,
  Outlander 121/255, Outlander PHEV 99/323, Eclipse Cross 114/264, Triton 89/218,
  ASX 64/161, RVR 64/161, Montero Sport 53/168, Lancer 49/118, Outlander Sport 47/141,
  Colt 15/32.
- data/mitsubishi/dtc/: kierandrewett MIT (28 kod) + parhipov MIT (33 kod, EN/RU) JSON;
  Automotive-9 data/automotive9/Mitsubishi.json 3.998 kod (B1000, P1100, P0300 vb.);
  brand_manufacturers("mitsubishi") == ["Mitsubishi"] çalışıyor.
- data/mitsubishi/refs/: smooker/obd (ASX 4N13 DENSO PIDS.md + DTC.md, GPL-3.0),
  NaleenB/obd-profile-logger (Outlander 2016 4N14 profil JSON + MUT21.swift, MIT),
  ecu-explorer (MUT3/Evo X Mode23/RAX parametreleri + specs, GPL-3.0),
  imiev-hacking-tools (MUT3 SE yapısı, GPL-3.0), harshadura/libmut + libmut-rs
  (MUT-III, GPL-2.0), Lancer-Scan (MIT), plaes/i-miev-obd2, phauxcamus Mirage CAN
  decoding, projectgus Outlander PHEV CAN log README'leri (CC0), caniOn-rebirth
  PROTOCOL.md, imiev-can-preheat (MIT), lazyc0d3 CYD Outlander PHEV (Non-Commercial),
  devclef tools/pids YAML'ları, Battery-Emulator i-MiEV kaynağı (GPL-3.0).
- ddt4all: 0 Mitsubishi projesi/ECU JSON'u (185 proje anahtarı Renault/Nissan/Dacia/
  Daimler/Lada/Alpine/Rsm/Mobilize; 5.674 ecu-json içinde Mitsubishi araç ECU'su yok).
- seedkey.rs: 16 algo; Mitsubishi/MUT-III algo yok.
- odx.rs mevcut; Mitsubishi ODX/PDX 0.
- brands.rs/vin.rs/dtc_resolver.rs: Mitsubishi paketi/WMI/aile kaydı yok.

Aranan eksikler:
1. Mitsubishi ECU tanım dosyaları: ddt4all uyumlu ECU JSON/XML, MUT-III uyumlu açık
   lisanslı DID/request listeleri, rutin/aktüatör test tanımları (özellikle L200/Triton,
   ASX, Outlander/Outlander PHEV, Eclipse Cross, Space Star/Mirage, Attrage, Pajero/
   Pajero Sport, Lancer, Colt 2023+, i-MiEV).
2. ODX/PDX (UDS diyagnostik katman) dosyaları: Outlander 2021+ (GN/CMF), Eclipse Cross,
   ASX, Triton, Colt (Renault CMF-B), Xforce/Xpander.
3. Seed-key / SecurityAccess (0x27) ve MUT-III güvenlik verileri: Mitsubishi/MUT-III
   seed-key algoritmaları, ECU başına parametre/seviye tabloları (açık lisanslı).
4. Mitsubishi marka-özel DTC sözlükleri: Auto9Db/OBDex formatına yakın, lisansı uygun,
   daha kapsamlı DTC listeleri (özellikle ABS/SRS/BCM/ETACS/EV batarya DTC'leri); JSON
   veya CSV ham dosya.
5. Eksik OBDb kapsamı: Mitsubishi-Mirage, Mitsubishi-Pajero, Mitsubishi-Challenger,
   Mitsubishi-Eclipse-Cross-PHEV boş repoları; Xpander, Xforce, Destinator, eK X EV/
   eK Wagon, Minicab MiEV, i-MiEV, Grandis, Attrage için signalset/PID setleri.
6. L200/Triton, ASX, Eclipse Cross, Pajero Sport, Lancer, Colt için CAN DBC / PID CSV /
   MUT-III log tabloları; özellikle 4N13/4N14 dizel, 4B11/4B12, 4J11/4J12, 4N15, 4D56,
   4B40 motor ECU'ları ve Outlander PHEV BMU/CMU/MCU CAN tanımları.
7. i-MiEV/C-Zero/iOn için daha kapsamlı BMU/CMU PID/CAN tabloları ve batarya/SOH
   sinyalleri (açık lisanslı).

Aranacak kaynak türleri: GitHub/GitLab repoları (lisansı belirtilmiş), ddt4all/MUT-III
uyumlu açık ECU XML/JSON, ODX/PDX, DBC, Torque Pro PID CSV/JSON, OBDb/OBDex/Automotive-9
türevleri, EV/EVSE/PHEV topluluk koleksiyonları, EvoScan/MUT-III açık dokümanları,
servis dokümanları/parça numaraları (yalnız açık lisanslı/izinli ham veri), forum/arşiv
linkleri, seed-key/routine/actuator tanımları. Kapalı kaynak MUT-III SE / GDS benzeri
ticari ikilileri ve proprietary `erdesigns-eu/Delphi-OBD` kataloglarını değil, açık
lisanslı ham veri dosyalarını tercih et; lisansı belirsiz kaynaklarda lisans durumunu
açıkça yaz.

Arama ipuçları: "Mitsubishi MUT-III ECU JSON", "MUT3 requestID Evo X", "Outlander PHEV
CAN DBC", "Outlander PHEV BMU CAN", "ASX 4N13 ECU PID", "4N14 Outlander profile",
"L200 Triton CAN database", "Pajero Sport QE DBC", "Mirage CAN bus decoding",
"i-MiEV BMU CAN PID", "i-MiEV DBC", "Colt 2024 CMF-B OBD", "Mitsubishi ODX", "Mitsubishi
seed key 0x27", "MUT-III security algorithm", "Mitsubishi DTC list CSV JSON", "ETACS
DID", "Mitsubishi 4B11 MUT request", "Mitsubishi Evo X Mode23" (lisans ve commit bilgisi
ile).

Beklenen çıktı formatı: kaynak URL + lisans + commit/branch + dosya türü + boyut +
ilgili model/ECU + bulunan dosyaların listesi; bulunamayanlar için "bulunamadı" notu.
Kapalı kaynak/ikili dosyalar ve lisanssız yeniden yayınlanmış dökümler için kaynak ve
lisans durumu açıkça belirtilsin. Lütfen büyük arşiv/log dosyaları yerine seçmeli küçük
ham veri dosyalarını (tercihen toplam <10 MB) bağla.
```

---

## 6. Test kanıtı

Komutlar (`/home/kemal/Desktop/wt-mitsubishi`, `PATH` içinde `$HOME/.cargo/bin`):

```text
cargo test --offline --locked -p openlaunch-core oem_mitsubishi -- --nocapture
cargo test --workspace --offline --locked
```

- `oem_mitsubishi` hedefli test: **5 passed; 0 failed** (319 filtered; core toplamı 324).
  Testler:
  1. `catalog_has_unique_ids_valid_brand_and_tiers` — ≥10 Tier A (11), ≥7 Tier B (7),
     toplam 18; tek marka `mitsubishi`; benzersiz lowercase-kebab id, `mitsubishi-`
     öneki; yıl aralığı biçimi ve WP4 yıl çıpaları; `model_by_id`/`models_by_brand`
     trim/case-insensitive davranışı.
  2. `scan_mitsubishi_dir_aggregates_dbc_caruspex_obdb_dtc_and_other_files` — sentetik
     fixture: 3 DBC (2 geçerli + 1 bozuk) → 4 mesaj / 8 sinyal, 2 caruspex, 3 OBDb repo
     (2 geçerli + 1 bozuk `default.json`; repo sayılır) → 3 komut / 4 sinyal, 2 DTC JSON,
     9 diğer dosya; `to_json` 10 alan; boş dizin sıfırları; eksik yol ve dosya yolu →
     `Error::Io`.
  3. `mitsubishi_report_json_is_deterministic_and_carries_sources` — toplamlar, marka
     sırası `mitsubishi`, model alanları (6 alan), JSON determinizmi, `sources` yok/var
     davranışı.
  4. `mitsubishi_dtc_lookup_uses_mitsubishi_mapping_and_real_code` — `brand_manufacturers
     ("mitsubishi") == ["Mitsubishi"]`; fixture Mitsubishi + Ford karışımında yalnız
     Mitsubishi sonucu; gerçek kod `B1000` → `("Mitsubishi", "Inside temp.sensor
     performance")` (büyük/küçük harf + trim); Ford-only ve boş DB boş; bilinmeyen kod
     boş.
  5. `real_data_mitsubishi_smoke` — `data/mitsubishi` varsa gerçek tarama + parse
     kontrolleri; CI'da veri yoksa erken döner. Bu çalıştırmada:
     `dbc_files=5 dbc_messages=120 dbc_signals=454 caruspex_files=5 obdb_repos=15
     obdb_commands=898 obdb_signals=2420 dtc_files=2 other_files=148`;
     `dbc_parsed=5 dbc_failed=0 obdb_parsed=15 obdb_empty=4 obdb_failed=0`;
     `automotive9 total=31268 manufacturers=10 Mitsubishi=Some(3998)
     B1000=[("Mitsubishi", "Inside temp.sensor performance")]`.

- Tam workspace testi: **openlaunch-core 324 passed (0 failed)** + **CLI 38 passed
  (0 failed)** + boş hedef testleri (can-sim/doip-sim/sim) = toplam **362 passed;
  0 failed; 0 ignored**; derleme uyarısı yok. Önceki WP0–WP4 testleri (Renault, VAG,
  Stellantis, Ford, GM, Hyundai, Toyota, Mercedes, Automotive-9, ddt4all, OBDb, seedkey
  vb.) yeşil kaldı.

- Veri bütünlüğü: `find data/mitsubishi -type f | wc -l` = **175**; toplam bayt
  **1.869.219 B** (Python `os.path.getsize` toplamı; `du -sh` ≈ 2,2 MB blok). En büyük
  dosya 130.169 B; 2 MB üzeri dosya yok. Dizin dağılımı: `opendbc` 11 dosya / 83.198 B,
  `caruspex` 5 / 124.479, `obdb` 59 / 955.188, `dtc` 4 / 8.610, `refs` 96 / 697.744.
  Gitignored `data/` symlink'i altında yalnız `data/mitsubishi/` oluşturuldu; paylaşılan
  dosyalar değiştirilmedi.

| Kaynak dizini | `dbc_files` | `dbc_messages` | `dbc_signals` | `caruspex_files` | `obdb_repos` | `obdb_commands` | `obdb_signals` | `dtc_files` | `other_files` |
| :--- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `caruspex` | 0 | 0 | 0 | 5 | 0 | 0 | 0 | 0 | 0 |
| `dtc` | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 2 | 2 |
| `obdb` | 0 | 0 | 0 | 0 | 15 | 898 | 2.420 | 0 | 44 |
| `opendbc` | 5 | 120 | 454 | 0 | 0 | 0 | 0 | 0 | 6 |
| `refs` | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 96 |
| **TOPLAM** | **5** | **120** | **454** | **5** | **15** | **898** | **2.420** | **2** | **148** |

| DBC dosyası (`data/mitsubishi/opendbc/…`) | Mesaj / sinyal |
| :--- | ---: |
| `imiev-2011/imiev_bat_can.dbc` | 50 / 218 |
| `imiev-2011/imiev_main_can.dbc` | 31 / 143 |
| `imiev-devclef/imiev.dbc` | 21 / 58 |
| `can-dbc-collection/MITSUBISHI/COLT/can1v3.dbc` | 9 / 20 |
| `can-dbc-collection/MITSUBISHI/EVO_10/can1v3.dbc` | 9 / 15 |
| **TOPLAM (5)** | **120 / 454** |

Dosya bütünlüğü: 5 DBC + 6 opendbc diğer + 5 caruspex + 15 OBDb `default.json` + 44 OBDb
diğer + 4 dtc + 96 refs = **175 dosya**; toplam **1.869.219 B**. Tüm 5 DBC ve 15
`default.json` başarıyla parse edildi (0 parse hatası; 4 OBDb repo boş).

### 6.1 DTC lookup kanıtı (gerçek veri)

| Kod | `mitsubishi_dtc_lookup` sonucu |
| :--- | :--- |
| `B1000` | `[("Mitsubishi", "Inside temp.sensor performance")]` |
| `" b1000 "` | `[("Mitsubishi", "Inside temp.sensor performance")]` (trim + case-insensitive) |
| `P1100` | `[("Mitsubishi", "MAF Sensor Intermittent/ Check of all OBDII Systems Not Complete; Induction control motor position sensor fault; Intake manifold tuning")]` |
| `P99999` | `[]` (bilinmeyen kod) |

Kaynak: `data/automotive9/Mitsubishi.json` (3.998 kod; `B1000`, `P1100`, `P0300` vb.);
`Auto9Db::load("data/automotive9")` → 10 marka / 31.268 normalize kod;
`auto9.manufacturer_codes("Mitsubishi") == Some(3998)`.

---

## 7. Ana ajan entegrasyon notları

- `oem_mitsubishi.rs` yalnız kendi dosyasında; `lib.rs` değişikliği gerekmedi
  (`pub mod oem_mitsubishi;` zaten mevcut). `cargo test --workspace --offline --locked`
  yeşil (324 core + 38 CLI).
- CLI için önerilen alt komut adı: `oem-mitsubishi` (mevcut `oem-toyota`/`oem-hyundai`/
  `oem-ford` düzeni). `--json` doğrudan `mitsubishi_report_json(Some(&scan_mitsubishi_dir(
  "data/mitsubishi")?))` çıktısını verebilir; kaynak sayıları `sources` objesinde 10 alanla
  gelir.
- DTC: `mitsubishi_dtc_lookup(&auto9, code)` **gerçek sonuç döner** (Mitsubishi sözlüğü
  ve `brand_manufacturers("mitsubishi") == ["Mitsubishi"]` eşlemesi mevcut). CLI
  `oem-mitsubishi <dir> dtc B1000 data/automotive9` → `count=1`,
  `("Mitsubishi", "Inside temp.sensor performance")`; `P0301` gibi standart kodlar da
  döner. `dtc_resolver` tarafında ayrıca aile kaydı eklemek isterseniz paylaşılan
  `dtc_resolver.rs` değişikliği gerekir (bu WP'de yapılmadı).
- Katalog kimlikleri: tek marka `mitsubishi`; toplam 18 aile (11 Tier A + 7 Tier B).
  `brands.rs` Mitsubishi paketi ve `vin.rs` WMI eşlemesi bu WP'de eklenmedi (paylaşılan
  dosyalar); WMI adayları `data/mitsubishi/refs/parhipov/cars-mitsubishi.json` içinde
  referans olarak mevcut.
- Sonraki markalar: **#13 Lada**, **#14 EV özel (Tata Nexon EV, Renault Zoe, Nissan
  Leaf)**, **#15 diğerleri (Subaru, Suzuki, Volvo/Polestar, JLR, Tesla, BYD, MG,
  Chery/Geely/GWM/Hongqi, Rivian)** (PLAN §10.3). Bu worktree'de yalnız
  `crates/openlaunch-core/src/oem_mitsubishi.rs` ve `docs/gaps_mitsubishi.md` + lokal
  gitignored `data/mitsubishi/` oluşturuldu/değiştirildi.

## Ana ajan entegrasyonu (2026-12-24, main)

- Worktree branch `feat/mitsubishi` -> `main` merge (`lib.rs` çakışması `oem_bmw` + `oem_honda` + `oem_mitsubishi` birlikte çözüldü); ana ajan CLI/MCP entegrasyonu: `oem-mitsubishi <dir> [dtc <code> [auto9_dir]]` (`main.rs`), MCP whitelist'e `oem-mitsubishi` eklendi; CI fixture smoke satırları (`.github/workflows/ci.yml`).
- Ana dal gerçek smoke:
  - `oem-mitsubishi data/mitsubishi` -> `models_total=18` (11 Tier A + 7 Tier B; mitsubishi 18); `sources`: 5 DBC -> 120 mesaj / 454 sinyal, 5 Caruspex, 15 OBDb repo -> 898 komut / 2.420 sinyal, 2 DTC JSON, 148 diğer (175 dosya / 1,78 MiB).
  - `oem-mitsubishi data/mitsubishi dtc B1000 data/automotive9` -> `count=1`, `manufacturer=Mitsubishi`, `description="Inside temp.sensor performance"` (Automotive-9 `Mitsubishi` 3.998 kod; P1100 -> MAF/induction açıklaması, P99999 -> 0).
- Toplam ana dal testleri: **334 core + 41 CLI** yeşil.
