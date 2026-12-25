# OpenLaunch TR — Çok Dilli Açık Kaynak Teşhis Kaynakları (Doğrulanmış Kaynak Dizini)

> **Tarih:** 2026-12-25
> **Kapsam:** VAG (VW/Audi/Seat/Skoda/Cupra/Porsche), Mercedes-Benz/Smart, BMW/MINI, Stellantis (Peugeot/Citroën/DS/Opel/Fiat/Alfa), Renault/Dacia, Volvo, Honda, Toyota/Lexus, Hyundai/Kia, Subaru, Suzuki, Ford, Çin/EV (BYD, ABRP) ve J2534/UDS altyapısı — ilk listedeki 25 kaynak + ikinci turda verilen tam URL'ler (VAG/Mercedes/BMW/Stellantis/Renault/Volvo/Asya/Çin EV/J2534; toplam 40 numaralı kayıt: 38 erişilebilir + 2 HTTP 404) + `docs/DEEP_RESEARCH_INVENTORY.md`'den korunan yerel kaynaklar.
> **Yöntem:** Her açıklama GitHub API (`gh api repos/<owner>/<repo>`), ham `README`/`LICENSE` içeriği, HTTP durum kodu ve yerel `data/` ağacı ile doğrulandı; tam URL'ler yalnızca canlı repo'lardan alındı. Bu turda **hiçbir dış veri indirilmedi**, yalnızca bu belge yazıldı; mevcut dokümanlara dokunulmadı. İkinci turda kullanıcının verdiği tam URL'ler ayrıca `gh api repos/...`, `git/trees?recursive=1`, ham `LICENSE`/`README` ve yerel `data/` ile tek tek doğrulandı; 404 dönen iki URL (`psa-diagbox/diagbox-ecu-programming`, `can-clip/renault-can-clip-software`) ve lisans/lisanssızlık durumları dürüstçe işaretlendi.
> **Güvenlik politikası:** Yalnızca **salt-okunur teşhis** (`SafetyMode::RealReadOnly`, `--mode real`); `0x10 0x02` programlama/bootloader her gerçek kademede bloklu; MCP yalnız okuma whitelist'i. **Flash/yeniden programlama/rutin yazma yok**; yazma özelliği olan araçlardan yalnız çıkarma/okuma yolları referans alınır (`VW_Flash`, `BimmerDis`, `PyPSADiag`, `CAESAR/Diogenes`, `HondaDiagnosticSuite`, `FordScan` vb. yazma yolları kapsam dışı). İçe alınan her kayıt `source`, `license`, `confidence` ve **`vehicle_verified: false`** taşır; gerçek araçta `RealReadOnly` okumasıyla doğrulanmadan `true` yapılamaz.
> **İlişkili belgeler:** [`DEEP_RESEARCH_INVENTORY.md`](DEEP_RESEARCH_INVENTORY.md) · [`FIAT_TR_DEEP_RESEARCH.md`](FIAT_TR_DEEP_RESEARCH.md) · [`SERVICE_ROUTINES_AND_SEEDKEY_RESEARCH.md`](SERVICE_ROUTINES_AND_SEEDKEY_RESEARCH.md) · [`WP9_PARALLEL_PLAN.md`](WP9_PARALLEL_PLAN.md) · [`WP10_PARALLEL_PLAN.md`](WP10_PARALLEL_PLAN.md) · [`WP12_PRODUCTION_AND_HARDWARE_PLAN.md`](WP12_PRODUCTION_AND_HARDWARE_PLAN.md) · `gaps_*.md`

---

## 0. Karar Lejantı (5 Filtre)

Her kaynak 5 kriterle değerlendirildi: **(1)** gerçek veri/parser var mı? · **(2)** lisans uyumu — proje **GPL-3.0**; kod lisansı ile veri/içerik lisansı ayrı değerlendirilir · **(3)** yerel `data/` ile mükerrer mi, yeni boşluk mu dolduruyor? · **(4)** salt-okunur teşhise uygun mu (yazma/flash hariç)? · **(5)** entegrasyon maliyeti düşük mü?

| Karar | Anlamı | Öncelik |
| :--- | :--- | :--- |
| `KABUL` | 5 filtrenin tamamı uygun; doğrudan veri/parser olarak alınabilir | **P0** = hemen, **P1** = yüksek değer, **P2** = referans/opsiyonel |
| `ŞARTLI KABUL` | Değerli ama lisans/veri kökeni/BYO veri/maliyet kısıtı var; yalnız belirtilen kısıtla (ör. kod kopyalama yok, yalnız çıkarma) | P0/P1/P2 |
| `RED` | Lisans uyumsuz, URL doğrulanamadı, yalnız flash/yazma veya güvenilmez | P2'ye kadar not |

---

## 1. Özet Tablo (P0 → P1 → P2)

| Öncelik | # | Kaynak (tam GitHub URL) | Kod / Veri lisansı | Karar |
| :---: | :---: | :--- | :--- | :--- |
| **P0** | 14 | https://github.com/prototux/PSA-RE | Apache-2.0 / Apache-2.0 (repo verisi) | `KABUL` |
| **P0** | 22 | https://github.com/Iternio-Planning-AB/ev-obd-pids | Apache-2.0 / Apache-2.0 (alt klasör istisnaları) | `KABUL` |
| **P1** | 1 | https://github.com/bri3d/mcd-diag-rs | BSD-3-Clause / veri yok (BYO MCD) | `KABUL` |
| **P1** | 6 | https://github.com/ConnorHowell/vag-uds-ids | lisans yok (doğrulanmalı) / tablo | `ŞARTLI KABUL` |
| **P1** | 7 | https://github.com/rnd-ash/OpenVehicleDiag | GPL-3.0 / veri yok (BYO CBF) | `KABUL` |
| **P1** | 10 | https://github.com/gediz/bmw-unified-db | MIT (araç) / DB verisi ayrı (doğrulanmalı) | `ŞARTLI KABUL` |
| **P1** | 11 | https://github.com/HadiCherkaoui/klartext | AGPL-3.0-or-later / veri yok (BYO ISTA) | `ŞARTLI KABUL` |
| **P1** | 18 | https://github.com/huhwhatbruh/HondaDiagnosticSuite | GPL-3.0-or-later / `hondascan.db` HDS türevi (riskli) | `ŞARTLI KABUL` |
| **P1** | 19 | https://github.com/gon7187/techstream | MIT / OEM veri dağıtılmıyor (BYO `.ddb`) | `KABUL` |
| **P1** | 26 | https://github.com/Canary-Engineering/apex | Apache-2.0 / veri yok (BYO ECU) | `ŞARTLI KABUL` |
| **P1** | 30 | https://github.com/brlumen/ddb2cat | MIT / OEM DDB dağıtılmıyor (BYO) | `KABUL` |
| **P1** | 37 | https://github.com/bisak/openport-j2534 | GPL-3.0 / veri yok | `KABUL` |
| P2 | 2 | https://github.com/bri3d/VW_Flash (birincil; `extractodx.py` + `frf/decryptfrf.py`) · https://github.com/mich41v4294/frfkit · https://github.com/lsdlsd88/TCU-FRF-SGO-UNPACKER · https://github.com/trick77/frfdumper | BSD-2-Clause / MIT / MIT+kaynak anahtar notu / lisans yok | `ŞARTLI KABUL` |
| P2 | 3 | https://github.com/kartoffelpflanze/ODIS-project-explorer | lisans yok (doğrulanmalı) / BYO MCD | `ŞARTLI KABUL` |
| P2 | 4 | https://github.com/TUMFTM/uds-decoder | lisans yok (doğrulanmalı) / yerel mevcut | `ŞARTLI KABUL` |
| P2 | 8 | https://github.com/jglim/CaesarSuite | MIT / veri yok (BYO CBF) | `KABUL` |
| P2 | 12 | https://github.com/ParkWardRR/bmw-ista-llm-bridge | BlueOak-1.0.0 / veri yok (BYO ISTA) | `ŞARTLI KABUL` |
| P2 | 13 | https://github.com/radelbro/BimmerDis · https://github.com/radelbro/BimmerJson | lisans yok (doğrulanmalı) | `ŞARTLI KABUL` |
| P2 | 15 | https://github.com/Barracuda09/PyPSADiag | GPL-2.0 / aynı repo (or-later teyidi doğrulanmalı) | `ŞARTLI KABUL` |
| P2 | 17 | https://github.com/Tigo2000/Volvo-VIDA | GPL-3.0 / veri yok (BYO VIDA MSSQL) | `ŞARTLI KABUL` |
| P2 | 20 | https://github.com/OpenGK-org/gds4all | lisans yok (doğrulanmalı) / XEF+Lut GDS türevi | `ŞARTLI KABUL` |
| P2 | 21 | https://github.com/ChrisKayAyling/FordScan · https://github.com/iamtheyammer/fetch-ford-service-manuals | GPL-3.0-or-later / GPL-3.0 (telifli kılavuz) | `ŞARTLI KABUL` |
| P2 | 23 | https://github.com/MCU-Innovations/opta-j2534-rs | lisans yok (doğrulanmalı) | `ŞARTLI KABUL` |
| P2 | 24 | https://github.com/I-CAN-hack/automotive | MIT | `KABUL` |
| P2 | 25 | https://github.com/luminartech/uds_protocol | MIT OR Apache-2.0 | `KABUL` |
| P2 | 27 | https://github.com/wardy-uk1/PSA-Scan | GPL-3.0 / PSA-RE verisi Apache-2.0 atıflı | `ŞARTLI KABUL` |
| P2 | 28 | https://github.com/lewisQ17/autocan | GPL-3.0-or-later / OBDb CC BY-SA 4.0 + opendbc MIT + OBDex CC0 | `ŞARTLI KABUL` |
| P2 | 29 | https://github.com/alexey-bass/honda-hds-help | lisans yok (doğrulanmalı) | `ŞARTLI KABUL` |
| P2 | 31 | https://github.com/kezarjg/etnga-obd | MIT (`bin/`) + CC-BY-4.0 (docs/ecus/messages) | `KABUL` |
| P2 | 32 | https://github.com/Jengacat/subaru-dit-defs | GPL-3.0 | `ŞARTLI KABUL` |
| P2 | 33 | https://github.com/Merp/SubaruDefs | lisans yok (doğrulanmalı) | `ŞARTLI KABUL` |
| P2 | 35 | https://github.com/wheregoes/byd-dolphin-hacking | lisans yok (doğrulanmalı) | `ŞARTLI KABUL` |
| P2 | 36 | https://github.com/loryanstrant/BYD-PID-list | lisans yok; repo arşivlenmiş | `ŞARTLI KABUL` |
| P2 | 38 | https://github.com/emtee40/pyren-OBD2 | lisans yok (doğrulanmalı) | `ŞARTLI KABUL` |
| P2 | 39 | https://github.com/bchaintreuil/renault-5-e-tech-obd | CC BY-SA 4.0 (docs/data) + MIT (tools) | `KABUL` |
| **RED** | 5 | https://github.com/TUMFTM/electric-vehicle-uds-dataset | CC BY-NC 4.0 (veri) | `RED` |
| **RED** | 9 | https://github.com/emdzej/ediabasx | PolyForm Noncommercial 1.0.0 | `RED` |
| **RED** | 16 | https://github.com/psa-diagbox/diagbox-ecu-programming | **HTTP 404 — doğrulanamadı** (public fork: `etil2jz/diagbox-ecu-programming`, GPL-3.0) | `RED` |
| **RED** | 34 | https://github.com/AyemKaan/suzuki-passthru-pro | **Tescilli (Proprietary)** — README "Open Source" dese de `LICENSE.md` tescilli | `RED` |
| **RED** | 40 | https://github.com/can-clip/renault-can-clip-software | **HTTP 404 — doğrulanamadı** | `RED` |

---

## 2. İlk Entegrasyon Adayı

1. **`Iternio-Planning-AB/ev-obd-pids` (P0, Apache-2.0) — ilk sıra.** Lisans temiz, veri zaten yerelde (`data/ev/iternio-ev-obd-pids/`, 12 marka / 21 JSON; `data/global/pids/ev-obd-pids/`), salt-okunur, şema küçük (`init_commands`, `data_commands`, `obd_protocol`, `equation`). Yalnız JSON okuyucu + küçük denklem değerlendirici gerekir; Mini Cooper SE, MG, HKMC, Renault Zoe/Twingo, Ford, VW e-Golf/e-Up/MEB, Jaguar I-Pace, Honda, Mazda'yı tek seferde kapsar. Mevcut `wican_profiles.rs` ifade motorundan ayrı bir `iternio.rs` modülü olarak düşük riskle eklenir.
2. **`prototux/PSA-RE` (P0, Apache-2.0) — ikinci sıra.** Yerelde 216 MB hazır (`data/stellantis/psa-re/`; `diag/` altında 200 `dids`, 263 `lids` dizini, 363 `dtcs.yml`). AEE2001/AEE2004/AEE2010 UDS `0x22` DID, KWP `0x21` LID, rutin/IO/DTC ve çok dilli metinler tek YAML ağacında; Apache-2.0 GPL-3.0 ile uyumlu, salt-okunur referans. Maliyet orta: YAML'ı Python ile JSON'a ön-çevirip `std-only` Rust'a beslemek en pratik yol.
3. **Neden diğerleri ilk değil?** `PyPSADiag` WP9'da zaten parse ediliyor (yeni iş yok, GPL-2.0 teyit riski); `mcd-diag-rs`/`PSA-RE` dışındakiler BYO tescilli dosya, lisanssız veya ağır bağımlılık ister. `electric-vehicle-uds-dataset`, `ediabasx` ve `psa-diagbox` lisans/404 nedeniyle elenir.
4. **İkinci tur tam URL'lerinden sonra sıralama değişmedi:** İlk entegrasyon adayı hâlâ **`Iternio-Planning-AB/ev-obd-pids` (P0)** — Apache-2.0, yerel `data/ev/iternio-ev-obd-pids/` (164 KB) hazır, sıfır dış bağımlılıkla JSON okuyucu + küçük denklem değerlendirici yeterli. Onu **`prototux/PSA-RE` (P0)** izler. Yeni gelen adaylardan yalnız `bisak/openport-j2534` (P1, GPL-3.0, Tactrix OpenPort 2.0 için macOS/Linux/Windows J2534-1 04.04 sürücüsü) donanım katmanında; `brlumen/ddb2cat` (P1, MIT, 13 KB stdlib) Toyota DDB çapraz doğrulamasında ilk sıradadır. `suzuki-passthru-pro` tescilli lisansı, `can-clip/renault-can-clip-software` 404'ü nedeniyle elenir; `etnga-obd`, `renault-5-e-tech-obd`, `iternio-ev-obd-pids` zaten yerelde olduğundan yeni indirme gerekmez.

---

## 3. Kaynak Kayıtları (A–H)

### A) VW Grubu / VAG (Almanca / İngilizce)

#### A1. mcd-diag-rs — ODIS/iDEX ASAM-MCD → düz JSON/Postcard
- **URL:** https://github.com/bri3d/mcd-diag-rs
- **Lisans:** BSD-3-Clause (`LICENSE.md`, GitHub `BSD-3-Clause`) — kod; veri taşımaz.
- **5 kriter:** (1) Gerçek dönüştürücü: `crates/{mcd-extract,mcd-schema,mcd-db,mcd-pbl,mcd-objects,mcd-strings,mcd-cli,mcd-pack-gui,mcd-diag-gui,mcd-flash}` canlı (API). (2) BSD-3-Clause GPL-3.0'a uyumlu; telif/atıf korunur. (3) Yerel `data/vag/mcd-diag-rs/` yalnız **24 KB** (README + `mcd-flash` ODX fixture'ları); dönüştürücü yok → **gap doldurur**. (4) Salt-okunur: yalnız `mcd-extract`/`mcd-pack-gui` JSON çıkarımı; `mcd-diag-gui` rutin/adaptasyon yolları kullanılmaz. (5) Orta maliyet (Rust workspace, `automotive` crate bağımlılığı; `.bv`/`.bv.key` MCD Projects kullanıcıdan).
- **Karar:** `KABUL` — **P1** — BSD-3 + gerçek parser; veri içermez, kullanıcının kendi ODIS/iDEX MCD projesiyle çalışır.

#### A2. VAG Flashdaten `.frf`/`.sgo` → `.odx` çıkarıcı — birincil tam URL: `bri3d/VW_Flash` (`extractodx.py` + `frf/decryptfrf.py`); ek doğrulanmış adaylar
- **Birincil URL:** https://github.com/bri3d/VW_Flash — **BSD-2-Clause** (`LICENSE` doğrulandı; API `NOASSERTION` çünkü `lib/lzss/{COPYING,LICENSE}` ayrı; 3.061 KB; pushed 2026-08-03).
  - **Kapsam (dürüst eşleme):** `frf/decryptfrf.py` `.frf` dosyasını "recursive XOR" ile çözer, ZIP olarak açar ve içindeki üyeleri (ODX **veya** SGO) çıkarır; `extractodx.py` fabrika Simos12/18 ODX konteynerini sıkıştırılmış/şifreli bloklara ayırır. Repo aslen **flash** aracıdır (Simos18/DQ250/DQ381 vb. reflash) — bizde yalnız `frf/decryptfrf.py` ve `extractodx.py` çıkarım yolu kullanılır; `VW_Flash.py`/`VW_Flash_GUI.py` flash yolları yasak. **Not:** VW_Flash `.sgo` dosyasını `.odx`'e dönüştürmez; `.sgo` FRF içindeki ikili flash verisidir. SGO odaklı çıkarma için aşağıdaki adaylar.
  - **Yerel:** `data/vag/vw-flash/` (3.3 MB; `frf/decryptfrf.py`, `extractodx.py`, `data/frf.key`, `data/{box_codes,dtcs}.csv`) mevcut → kod mükerrer, SGO dönüşümü yok.
- **Ek doğrulanmış adaylar:**
  - https://github.com/mich41v4294/frfkit — **MIT**, Python (54 KB; pushed 2026-12-21, 0 yıldız); FRF/SGO decode/inspect/extract + CLI `--json`; patch/repack (yazma) komutları da var → yalnız extract.
  - https://github.com/lsdlsd88/TCU-FRF-SGO-UNPACKER — **MIT** kod (1.728 KB; pushed 2026-11-11); Python GUI; `.frf`/`.odx`/`.sgo` unpack + "Restore" (yazma); `THIRD_PARTY_NOTICES.md` "recovered key material" içeriyor → yalnız extract; anahtar materyali riskine dikkat.
  - https://github.com/trick77/frfdumper — **lisans YOK** (API NONE; 16 KB; arşivlenmiş; son push 2021-04-26); Java/Maven; yalnız `.frf` → ODX dump (SGO yok).
- **5 kriter:** (1) Gerçek çıkarıcılar: VW_Flash `frf/decryptfrf.py` + `extractodx.py`; frfkit/TCU FRF+SGO; frfdumper yalnız FRF→ODX. (2) VW_Flash BSD-2-Clause uyumlu (atıf/lisans korunur); frfkit/TCU MIT; frfdumper lisanssız. (3) `data/vag/vw-flash/` yerelde mevcut → FRF kısmı mükerrer; SGO→ODX kapsamı yalnız frfkit/TCU'da ve onlar da yerelde yok. (4) Yalnız extract/decode alt komutları; VW_Flash flash, frfkit/TCU patch/repack/restore **kesinlikle dışarıda**. (5) Düşük–orta (VW_Flash Python; frfkit Python; frfdumper Java).
- **Karar:** `ŞARTLI KABUL` — **P2** — birincil eşleme `bri3d/VW_Flash` (BSD-2-Clause, yalnız `frf/decryptfrf.py` + `extractodx.py`); `.sgo → .odx` için frfkit (MIT) / TCU (MIT, anahtar materyali) adayları; frfdumper lisanssız/arşiv.

#### A3. ODIS-project-explorer — `.pbl`, measurement block (`dumpMWB.py`/`parseMWB.py`), MCD pool parser
- **URL:** https://github.com/kartoffelpflanze/ODIS-project-explorer
- **Lisans:** **lisans YOK** (API `NONE`, kökte yalnız `README.md` + scriptler) → `doğrulanmalı`.
- **5 kriter:** (1) Gerçek parser: `dumpMWB.py` (141 KB), `parseMWB.py` (90 KB), `dumpDTC.py`, `dumpCoding.py`, `dumpECUVariantPatterns.py`, `object_loaders/`, `classes/`. (2) Lisans yok → kod kopyalanamaz; yalnız davranış/format referansı. (3) Yerelde yok; ODIS MCD pool (`.db`+`.key`) çözümü için **yeni gap**. (4) Çıktı dump'ları salt-okunur; ancak çalışmak için ODIS `pbl.dll` (Windows) ve kullanıcının kendi MCD Projects'i gerekir (README: veri sağlanmaz). (5) Yüksek maliyet (Windows `pbl.dll`, JPype/HSQLDB çeviri DB'si, tescilli dosyalar).
- **Karar:** `ŞARTLI KABUL` — **P2** — lisanssız; yalnız araştırma/referans, kod alınmaz.

#### A4. TUMFTM/uds-decoder — ISO-TP UDS `0x22` çözücü + VW ID.3 `ids.txt`/`labels.p`
- **URL:** https://github.com/TUMFTM/uds-decoder
- **Lisans:** **lisans YOK** (README dışında LICENSE yok; API `NONE`) → `doğrulanmalı`.
- **5 kriter:** (1) Gerçek veri/araç: `python_can_recorder/ids.txt` (26.197 B), `labels.p` (32.737 B pickle), `main.py` (14 KB), C# `UDS_Decoder/`, `TeensyCanSniffer/`. (2) Lisans yok → kod/veri yeniden dağıtımı belirsiz. (3) Yerel `data/global/tumftm-uds-decoder/` (4.3 MB) **mevcut** → mükerrer; `ids.txt` VW ID.3/MEB request ID + dönüşüm formülleri için referans. (4) Salt-okunur okuma; **ancak `labels.p` pickle dosyası güvenli değil, `pickle.load` edilmemeli** (yalnız güvenilmeyen veri olarak ele alınmalı). (5) Düşük (yerel `ids.txt` düz metin).
- **Karar:** `ŞARTLI KABUL` — **P2** — lisans yok + pickle riski; yerel mevcut, `ids.txt` metin referansı yeterli.

#### A5. TUMFTM/electric-vehicle-uds-dataset — Cupra Born + VW ID.3 gerçek saha UDS verisi
- **URL:** https://github.com/TUMFTM/electric-vehicle-uds-dataset
- **Lisans:** **CC BY-NC 4.0** (`LICENSE` doğrulandı: Attribution-NonCommercial 4.0) — **veri lisansı, ticari kullanım yasak**; GPL-3.0 ile uyumsuz.
- **5 kriter:** (1) Gerçek saha verisi var: 7 BEV (2× ID.3 Pro Performance 2020, 5× CUPRA Born 2022), 72.000+ km; `data/json/charging_*.json` histogramları, `data/uds_data/{CUP1..CUP5,ID1,ID2}.parquet` **Git LFS pointer (133 B)** ve `value_overview.csv`; parser yok. (2) CC BY-NC 4.0 → GPL-3.0 projeye paketlenemez/ticari kullanılamaz. (3) Yeni veri ama lisans nedeniyle kullanılamaz. (4) Salt-okunur uygun. (5) Parquet/LFS + lisans engeli → yüksek.
- **Karar:** `RED` — **P2** — CC BY-NC 4.0 lisans uyumsuzluğu; yalnız akademik atıf/referans (Schreiber et al., eTransportation 2026).
- **Eşleme doğrulaması (Cupra Born / VW ID.3 saha UDS veri seti):** Bu veri seti gerçekten **`TUMFTM/electric-vehicle-uds-dataset`** reposudur: `data/uds_data/ID1.parquet`, `ID2.parquet`, `CUP1..CUP5.parquet` (Git LFS; 2× ID.3 Pro Performance + 5× CUPRA Born). **`TUMFTM/uds-decoder`** reposunda saha veri seti yoktur; orada yalnız `ids.txt` + `labels.p` (VW ID.3/ID.4 MEB `0x22` istek ID listesi; README ID.3/ID.4 uyumu) bulunur. İki repo aynı organizasyonun ayrı projeleridir; lisansları aynı değildir (`uds-decoder`: lisans yok; `electric-vehicle-uds-dataset`: CC BY-NC 4.0).

#### A6. ConnorHowell/vag-uds-ids — ODIS türevi tüm-VAG UDS Request/Response CAN ID tablosu
- **URL:** https://github.com/ConnorHowell/vag-uds-ids
- **Lisans:** **lisans YOK** (tek dosya `readme.md` 8.356 B; API `NONE`) → `doğrulanmalı`.
- **5 kriter:** (1) Gerçek veri: ODIS'ten çıkarılmış `Component | Request CAN ID | Response CAN ID` markdown tablosu (ör. `0x70A → 0x774`). (2) Lisans yok; olgusal tablo ancak atıf/lisans teyidi gerekli. (3) Yerelde yok; tüm-VAG ECU adres eşlemesi **yeni gap**. (4) Salt-okunur veri; uygun. (5) Çok düşük (küçük markdown parser).
- **Karar:** `ŞARTLI KABUL` — **P1** — yüksek değer/düşük maliyet; lisans doğrulanmadan yeniden dağıtılmaz, kaynak atıflı referans olarak tutulur.

---

### B) Mercedes-Benz / Smart (Almanca / İngilizce)

#### B7. rnd-ash/OpenVehicleDiag — Rust `.cbf` → açık ECU JSON (`CBFParser` + `SCHEMA.md`)
- **URL:** https://github.com/rnd-ash/OpenVehicleDiag
- **Lisans:** **GPL-3.0** (API `GPL-3.0`, `LICENSE` mevcut) — proje GPL-3.0 ile aynı lisans, uyumlu.
- **5 kriter:** (1) Gerçek parser: `CBFParser/`, `SCHEMA.md`, `common/`, `app_rust/`. (2) GPL-3.0 uyumlu; atıf/lisans korunur. (3) Yerel `data/mercedes/open-vehicle-diag/` (2.8 MB; `CBFParser/` + `SCHEMA.md` + `app_rust/`) **mevcut**; örnek CBF verisi yok → parser var, çıktı verisi gap. (4) Yalnız `CBFParser` çıkarma yolu; uygulamanın kodlama/J2534 yazma yolları kullanılmaz. (5) Düşük–orta (Cargo; tek binary).
- **Karar:** `KABUL` — **P1** — GPL-3.0 uyumlu Rust CBF→JSON çıkarıcı, yerel mevcut.

#### B8. jglim/CaesarSuite — `.cbf` → JSON (`Trafo`) + varyant/DTC yapısı
- **URL:** https://github.com/jglim/CaesarSuite
- **Lisans:** **MIT** (API `MIT`, `LICENSE`) — kod; veri taşımaz.
- **5 kriter:** (1) Gerçek araçlar: `Caesar` kütüphanesi + `Diogenes` (varyant kodlama, J2534) + `Trafo` (CBF→JSON). (2) MIT uyumlu. (3) Yerel `data/mercedes/caesar-suite/` (9.9 MB; `Caesar/{Caesar,Diogenes,Trafo}`) **mevcut**; `Trafo` JSON çıktısı yok → `CBFParser`'a tamamlayıcı/alternatif. (4) Yalnız `Trafo` çıkarımı; `Diogenes` yazma/seed-key yolları kapsam dışı. (5) Orta (.NET Framework 4.6 / C#; JSON çıktısı Rust/Python ile okunur).
- **Karar:** `KABUL` — **P2** — MIT; `Trafo` JSON referansı, `Diogenes` yazma dışı.

---

### C) BMW / MINI (Almanca / Lehçe / İngilizce)

#### C9. emdzej/ediabasx — `.prg`/`.grp` parser/BEST2 yorumlayıcı (`--json`/`--csv`)
- **URL:** https://github.com/emdzej/ediabasx
- **Lisans:** **PolyForm Noncommercial 1.0.0** (`LICENSE` doğrulandı) — **ticari kullanım yasak, GPL-3.0 uyumsuz**.
- **5 kriter:** (1) Gerçek parser/CLI: TypeScript port; PRG/GRP parse, BEST/2 decompile/interpreter, `ediabasx job file.prg IDENT --json` / `--csv`, K-Line/J2534/ENET. (2) Lisans GPL-3.0 ile uyumsuz → kod alınamaz. (3) Yerelde yok; `.prg` CLI JSON/CSV gap'i var. (4) Salt-okunur job/parse uygun; J2534/gateway yolları yazma içerebilir. (5) Orta (Node/TS; J2534).
- **Karar:** `RED` — **P2** — PolyForm Noncommercial; yalnız format/davranış referansı, kod kopyalama yasak.
- **Yerel not:** `data/bmw/ediabasx-docs-sgbd/` (330 MB; 2.476 dosya; `https://github.com/emdzej/ediabasx-docs-sgbd`, lisans YOK) ayrı bir dokümantasyon deposudur (SGBD/PRG dokümanları); `emdzej/ediabasx` CLI kaynağı değildir; `data/bmw/ediabaslib/` (uholeschak/ediabaslib) ayrıca mevcuttur.

#### C10. gediz/bmw-unified-db — 2.466 çözümlenmiş BMW ECU (SGBD/PRG job, DTC, coding, routing, CAN)
- **URL:** https://github.com/gediz/bmw-unified-db
- **Lisans:** **Kod MIT** (`LICENSE` 1.422 B, doğrulandı); **DB/veri ayrı** — README: "database is not in this repository … keeps BMW-derived data separate from the MIT tooling"; veri lisansı `doğrulanmalı`.
- **5 kriter:** (1) Gerçek veri/parser: 2.466 tam çözümlü ECU (3.083 kayıt, 617 stub), 121.615 job, 899.177 sonuç, 326.161 arıza konumu, 17.169+ coding etiketi, routing, 9.043 parça no, CAN sinyalleri; release'te `bmw.sqlite.gz` (~130 MB, açık ~653 MB) + `dist/json/` aynası. (2) Kod MIT uyumlu; DB verisi BMW türevi ve MIT dışı → dağıtım öncesi netleştirilmeli. (3) Yerel `data/bmw/bmw-unified-db/` (1.7 MB: `parsers/`, `docs/`, `fetch-sources.mjs`; **SQLite DB yok**) → mükerrer değil, veri gap'i doldurur. (4) Salt-okunur referans (README `flash_map` = `reference-only; do-not-flash`; yazma yok). (5) Orta (653 MB SQLite → mevcut `rusqlite`; ya da JSON aynası 3.083 dosya).
- **Karar:** `ŞARTLI KABUL` — **P1** — kod MIT; DB veri lisansı doğrulanmalı, yerel kopya yalnız araç.

#### C11. HadiCherkaoui/klartext — Rust BMW F/G ENET HSFZ/UDS + `DiagDocDb.sqlite` (`klartext-docbuild`)
- **URL:** https://github.com/HadiCherkaoui/klartext
- **Lisans:** **AGPL-3.0-or-later** (`LICENSE` AGPLv3; SPDX/README `AGPL-3.0-or-later`). Repo **hiçbir BMW verisi içermez** (DISCLAIMER: BYO lisanslı ISTA `DiagDocDb`; `data/` gitignored).
- **5 kriter:** (1) Gerçek kod: `crates/{uds,hsfz,client,semantic,sgbd,best}`, `cli`, `mcp`, `docbuild` (`klartext-docbuild`), `scripts/build-semantic-db.sh`; README F20/F25 tel üstü doğrulama iddiası (bağımsız doğrulanmadı). (2) AGPL-3.0-or-later: GPLv3 §13 ile birleştirilebilir, ancak ağ üzerinden sunumda (MCP/Web) AGPL kaynak paylaşım yükümlülüğü doğar → şartlı. (3) Yerelde yok; F serisi semantik DTC/ölçüm/ECU-ağacı katmanı **yeni gap**. (4) Salt-okunur MCP (16 araç; `clear-faults` onay kapılı), BEST/2 job runner yazma servislerini transmit öncesi reddediyor; kodlama/flash yok. (5) Orta-yüksek (Rust workspace + BYO şifreli ISTA DB + SQLite3MultipleCiphers derleme).
- **Karar:** `ŞARTLI KABUL` — **P1** — AGPL copyleft şartı; ayrı süreç/referans ya da AGPL uyumu ile; veri yok.

#### C12. ParkWardRR/bmw-ista-llm-bridge — BMW ISTA `DiagDocDb`/ECU tree/ENET köprüsü
- **URL:** https://github.com/ParkWardRR/bmw-ista-llm-bridge
- **Lisans:** **Blue Oak Model License 1.0.0** (`LICENSE` doğrulandı) — izin verici, GPL-3.0 uyumlu; veri taşımaz (BYO ISTA).
- **5 kriter:** (1) Gerçek kod: Go orchestrator (`cmd_*.go`, `db.go`, `session.go`, Win32/PowerShell 32-bit köprü) + Nim/Gleam/Zig/Odin uydu araçları (`tools/`); 7,6 GB `DiagDocDb.sqlite` (232 tablo, 7,9M VIN aralığı) şifresini yerel ISTA kurulumundan açar; ECUKom/ECU ağacı XML parse. (2) BlueOak izin verici, uyumlu. (3) Yerelde yok; ISTA/LLM bağlam paketleme gap'i (klartext ile kısmi örtüşme). (4) README yazmayı protokol katmanında engellediğini iddia eder (`ista-enet` read-only); ana uygulama Windows ekran görüntüsü/AVIF + ISTA oturumu okur. (5) Yüksek (Windows 10/11, Go 1.27+, FFmpeg, çok dilli uydular, BYO şifreli DB).
- **Karar:** `ŞARTLI KABUL` — **P2** — yalnız referans/opsiyonel; yüksek maliyet, veri yok.

#### C13. radelbro/BimmerDis + BimmerJson — BMW `.prg`/`.grp` disassembler ve `.b1v` → JSON
- **URL'ler:** https://github.com/radelbro/BimmerDis · https://github.com/radelbro/BimmerJson
- **Lisans:** **Her ikisinde lisans YOK** (API `NONE`, LICENSE dosyası yok) → `doğrulanmalı`; örnek `.prg`/`.b1v` dosyaları BMW'nin tescilli BEST/SGBD içeriği.
- **5 kriter:** (1) Gerçek araç: BimmerDis C++ (XOR `0xF7` → `.b1v`/`.b1g`), BimmerJson C++/CMake (`.b1v` → grouped JSON, full/reduced). (2) Lisans yok → kod kopyalanamaz/dağıtılamaz. (3) Yerel `data/bmw/bimmer-json/` (256 KB; `src/BimmerJson.cpp`, `README.md`; BimmerDis yok) mevcut; gaps_bmw: BimmerDis 1.7 MB, 8 örnek dosya, **0 indirildi**. (4) Yalnız kendi `.prg` dosyanızı çıkarma; yazma yok. (5) Düşük (CMake/C++; JSON çıktısı).
- **Karar:** `ŞARTLI KABUL` — **P2** — lisans yok + tescilli örnekler; yalnız kullanıcı kendi dosyasıyla çalıştırır, kod alınmaz.

#### C26. Canary-Engineering/apex — Rust BMW UDS backup / canlı izleme / DTC (flash modülü dışı)
- **URL:** https://github.com/Canary-Engineering/apex
- **Lisans:** **Apache-2.0** (`LICENSE`, API `Apache-2.0`; 817 KB; pushed 2026-12-21; ★1).
- **5 kriter:** (1) Gerçek Rust workspace: `apex-uds` (ISO 14229 session/security/DID/DTC/coding/reset), `apex-backup` (request upload/read + restore), `apex-metrics` (canlı DID izleme, DTC oku/sil, CSV/`.canarylog`), `apex-adapter` (HSFZ WiFi/ENET, K+DCAN), `apex-compress`, `apex-common`; ayrıca `apex-flash` (erase → download → transfer → verify). (2) Apache-2.0 GPL-3.0 uyumlu. (3) Yerelde yok; `data/bmw/` unified DB ve `ediabaslib` var ama modern BMW (G serisi MG1/MD1) UDS backup/izleme aracı yok → **yeni gap**. (4) Yalnız `apex-uds` okuma, `apex-backup` read/upload, `apex-metrics` okuma yolları; `apex-flash` (flash/erase/verify), restore ve yazma yolları **kesinlikle dışarıda**. README dürüst uyarısı: gerçek donanımda yalnız tek konfigürasyon doğrulanmış (2019 BMW 440i xDrive B58 MG1CS003, WiFi/HSFZ, bench-unlocked, backup + kalibrasyon-only flash); diğer motor/adapter/araçlar doğrulanmamış. (5) Orta (Rust crate'leri, adapter transport trait; olgunluk düşük, tek araç doğrulaması).
- **Karar:** `ŞARTLI KABUL` — **P1** — Apache-2.0, Rust, salt-okunur backup/monitor yolu değerli; flash modülü ve doğrulanmamış konfigürasyon kısıtıyla.

---

### D) Stellantis (Peugeot/Citroën/DS/Opel ve Fiat/Alfa; Fransızca/İtalyanca)

#### D14. prototux/PSA-RE — AEE2001/2004/2010 ağ mimarisi, UDS `0x22` DID, KWP `0x21` LID, DTC
- **URL:** https://github.com/prototux/PSA-RE
- **Lisans:** **Apache-2.0** (`LICENCE` doğrulandı) — kod ve repo içi YAML verisi aynı lisans; atıf/NOTICE korunur.
- **5 kriter:** (1) Gerçek veri (README iddiası): AEE2001/AEE2004/AEE2010 (NEA2020 henüz yok), 486 ECU modeli, 11.938 UDS DID, 4.215 KWP2000 LID, 1.472 rutin, 2.888 IO kontrolü, 363 ECU modeli DTC; çok dilli metinler. Yerel doğrulama: `data/stellantis/psa-re/` **216 MB**; `diag/` altında **200 `dids` dizini, 263 `lids` dizini, 363 `dtcs.yml`**. (2) Apache-2.0 GPL-3.0 uyumlu. (3) Yerel mevcut ama henüz Rust parser'a bağlı değil → **boşluk doldurur** (Fiat/Alfa/Opel dahil PSA platformları). (4) Salt-okunur referans veri; rutin/IO tanımları veri olarak okunur, çalıştırılmaz. (5) Orta (YAML → Python ön-çevrimi ile JSON; `std-only` uyumlu).
- **Karar:** `KABUL` — **P0** — Apache-2.0, yerel 216 MB, en yüksek kapsam/maliyet oranı.

#### D15. Barracuda09/PyPSADiag — PSA ECU Zone JSON + UDS/CAN teşhis referansı
- **URL:** https://github.com/Barracuda09/PyPSADiag
- **Lisans:** **GPL-2.0** (`LICENSE.txt` GPLv2; GitHub `GPL-2.0`). "or later" kaynak başlıklarında ayrıca doğrulanmalı — yalnız GPL-2.0 ise GPL-3.0 ile tek yönlü uyumsuz.
- **5 kriter:** (1) Gerçek veri: 29 DTC JSON (gaps_stellantis: 10.052 kod), 53 ECU zone JSON (1.073 zone; `tx_id`/`rx_id`/`protocol`/`keys`/`coding`), `data/DTCFailureType.json`, `i18n/PyPSADiag_translated_tr.qt.ts` (3.4 MB TR çeviri). (2) GPL-2.0 + or-later belirsizliği → veri/JSON referansı olarak kullan, kod kopyalama. (3) Yerel `data/stellantis/pypsadiag/` (56 MB) + `data/stellantis/{dtc,psa-ecu}/pypsadiag/` **mevcut**; WP9 `pypsadiag.rs` zaten parse ediyor → mükerrer. (4) Uygulamanın `Write`/`Flash CAL/ULP` özellikleri kapsam dışı; yalnız JSON verisi okunur. (5) Düşük (zaten entegre).
- **Karar:** `ŞARTLI KABUL` — **P2** — mevcut + WP9 entegrasyonu; GPL-2.0 or-later teyidi ve yazma/flash dışlama şartıyla.

#### D16. psa-diagbox/diagbox-ecu-programming — PSA UDS/CAN ECU kimlik referansı
- **URL:** `https://github.com/psa-diagbox/diagbox-ecu-programming` — **HTTP 404** (2026-12-25; repo ve `https://github.com/psa-diagbox` org sayfası 404, GitHub API 404, Wayback snapshot yok, repo arama sonucu 0). Web arama indeksinde eski bir önbellek başlığı görünse de canlı içerik yok; **URL uydurulmadı**.
- **Lisans:** doğrulanamadı (içerik yok).
- **5 kriter:** (1) Erişilebilir veri/parser yok. (2) Lisans yok. (3) —. (4) —. (5) —.
- **Karar:** `RED` — **P2** — URL doğrulanamadı (404); ihtiyaç için doğrulanmış alternatifler: https://github.com/prototux/PSA-RE (Apache-2.0), https://github.com/ludwig-v/arduino-psa-diag (GPL-3.0; `ECU_LIST.md`), https://github.com/Barracuda09/PyPSADiag (GPL-2.0). Ayrıca public fork https://github.com/etil2jz/diagbox-ecu-programming (GPL-3.0; eksik orijinalin aynası; özgün değeri sınırlı, aşağıda).
- **Fork doğrulaması (2026-12-25):** `https://github.com/etil2jz/diagbox-ecu-programming` — GitHub API `fork=true`, `parent=psa-diagbox/diagbox-ecu-programming`, **GPL-3.0**, 4.272 KB, 109 dosya, son push 2026-10-30 (fork 2026-11-16). İçerik ağırlıklı `udsoncan/` + `opendbc/` vendor kopyası + README; özgün PSA UDS/CAN ECU kimlik verisi/parser'ı düşük. GPL-3.0 uyumlu ama yeni entegrasyon değeri düşük; yalnız orijinal içeriğin kopyası olarak referans.

#### D27. wardy-uk1/PSA-Scan — Citroën/Peugeot modül DTC/VIN okuyucu (FORScan tarzı, .NET)
- **URL:** https://github.com/wardy-uk1/PSA-Scan
- **Lisans:** **GPL-3.0** (API `GPL-3.0`, `LICENSE`; 976 KB; pushed 2026-12-19; ★10); `data/third-party/psa-re/LICENCE` (Apache-2.0) ve `NOTICE.md` taşır.
- **5 kriter:** (1) Gerçek .NET/Avalonia uygulaması (Windows/Linux/macOS): OBD adapter üzerinden PSA/Citroën/Peugeot modül DTC taraması, DTC silme, VIN okuma, Citroën ServiceBook doküman entegrasyonu; `data/`, `docs/`, `servicebook/`, `tests/`. README: ilk araç C4 Picasso II (B78) 1.6 HDi, **modül verisi gerçek araçta doğrulanmamış** ("best guess", Unknown + ham hex); coding/adaptation/write özellikleri henüz yok. (2) GPL-3.0 uyumlu; PSA-RE verisi Apache-2.0 atıflı. (3) Yerel yok; PSA verisi `PSA-RE`/`PyPSADiag` ile büyük ölçüde mükerrer; özgün değer araç kabuğu + DTC okuma akışı. (4) Salt-okunur DTC/VIN okuma uygun; DTC silme (yazma) kapsam dışı. (5) Orta (.NET uygulaması; veri doğrulanmamış; Rust entegrasyonu için referans).
- **Karar:** `ŞARTLI KABUL` — **P2** — GPL-3.0 uyumlu, read-only akış; veri büyük ölçüde mükerrer ve gerçek araçta doğrulanmamış.

#### D28. lewisQ17/autocan — çok markalı (Alfa Romeo/FCA dahil) OBD/CAN/UDS teşhis çalışma tezgahı
- **URL:** https://github.com/lewisQ17/autocan
- **Lisans:** **GPL-3.0-or-later** (`LICENSE`, API `GPL-3.0`; 35 MB; pushed 2026-12-24; ★2). Üçüncü taraf: OBDb (CC BY-SA 4.0), opendbc (MIT), OBDex verisi (CC0), Wal33D (MIT) — `THIRD_PARTY.md` ve alt lisans dosyaları korunmalı.
- **5 kriter:** (1) Gerçek Python uygulaması: OBDb sinyal listeleri (~60 marka), 58 opendbc DBC, 210 fonksiyon tarifi (Alfa Romeo/FCA, Skoda, BMW, VW Golf 7, Kia, Renault/Dacia, Mercedes, Ford, Toyota, Tesla örnekleri), derin UDS ECU taraması, UDS konsolu, DTC açıklamaları; `autocan/`, `community/`, `docs/`. README: gerçek araçta **hiç test edilmemiş**, yalnız simüle araç/bağlantı. (2) GPL-3.0-or-later uyumlu; gömülü üçüncü taraf veri lisansları ayrı. (3) Yerel yok; veri büyük ölçüde `OBDb`/`opendbc`/`OBDex`/`Wall33D` mükerreri; özgün değer Alfa/FCA tarifleri. (4) Varsayılan **read-only**; yazma servisleri/free CAN frame/tuning varsayılan kapalı ve bizde kapsam dışı. (5) Orta (Python uygulama; veri çıkarmak için tarama; araç doğrulaması yok).
- **Karar:** `ŞARTLI KABUL` — **P2** — GPL-3.0 uyumlu, varsayılan okuma; sim-only + mükerrer veri; yalnız Alfa/FCA tarif referansı.

---

### E) Volvo (İsveççe / İngilizce)

#### E17. Tigo2000/Volvo-VIDA — VIDA MSSQL'den ECU parametreleri / CAN çerçeve düzeni (`Export-ScriptsToXML.ps1`)
- **URL:** https://github.com/Tigo2000/Volvo-VIDA
- **Lisans:** **GPL-3.0** (`LICENSE` 35.149 B, doğrulandı) — birincil script'ler; VIDA verisi repo'da yok.
- **5 kriter:** (1) Gerçek script'ler: `scripts/Export-ScriptsToXML.ps1` (4.031 B), `Get-ParametersForAllECUs.ps1` (2.804 B: `T144_BlockChild`/`T141_Block`/`T150_blockvalue`/`T155_Scaling` sorgularıyla ECU başına CSV), `Export-VidaPictures.ps1`, `SQL/Get-*.sql`, `ECU-Commands.txt`. (2) GPL-3.0 uyumlu. (3) Yerel Volvo kaynakları (`volvo-ddd`, `volvo-can`, `volvo-v50-can`) farklı; VIDA MSSQL parametre/CAN düzeni **yeni gap**. (4) SELECT tabanlı salt-okunur sorgular; uygun (READ VIDA MSSQL gerekir). (5) Orta-yüksek (Windows PowerShell + MSSQL + kullanıcının lisanslı VIDA 2014D kurulumu). Alternatif aday: https://github.com/spnda/volvo_vida_db (lisans **yok**, doğrulanmalı; `scripts/carcom.py export <VIN>`).
- **Karar:** `ŞARTLI KABUL` — **P2** — GPL-3.0 araç, ancak BYO VIDA MSSQL; veri içermez.
- **Doğrulama notu (ikinci tur):** `scripts/Get-ParametersForAllECUs.ps1` (2.804 B) ECU başına `Export-Csv`; `scripts/Export-ScriptsToXML.ps1` (4.031 B) script XML çıkarma. README'de **`0x000FFFFE`** özel CAN çerçeve düzeni örnekleri (`CD 7A A6 10 0A 01 00 00`, `CD 51 A6 00 01 01 00 00` vb.) doğrulandı; yerel `data/` altında Volvo-VIDA kopyası yoktur (Google Sheets `volvo_p3_pids` ve `data/global` Volvo dosyaları ayrıdır).

---

### F) Asya Markaları (Japonca / Korece / Rusça / İngilizce)

#### F18. huhwhatbruh/HondaDiagnosticSuite — Rust Honda HDS veritabanı / simülatör / J2534 (`hondascan`)
- **URL:** https://github.com/huhwhatbruh/HondaDiagnosticSuite
- **Lisans:** **GPL-3.0-or-later** (kod; `LICENSE` GPLv3, README badge) — **kod uyumlu**; `hondascan/data/hondascan.db` (21.422.080 B, upstream'de takip ediliyor; README: Honda'nın HDS teşhis verisinden türetilmiş, "GPL covers this project's code, not Honda's rights in the original") → **veri lisansı riskli/doğrulanmalı**.
- **5 kriter:** (1) Gerçek kod/veri: `hondascan` (CLI; 36.000 Honda DTC + 25.833 sinyal tanımı README iddiası; `src/dbcrypt.rs`, `src/db.rs`, `src/cli.rs` 103 KB), `hondascan-gui`, simülatör, J2534/GD101/ELM327/SocketCAN sürücüleri. (2) Kod GPL-3.0-or-later uyumlu; DB HDS türevi → dağıtımı hukuken belirsiz. (3) Yerel `data/honda/honda-diagnostic-suite/` yalnız **2.2 MB kaynak** (LICENSE/README + `hondascan/src` + `hondascan-gui/src`); **`hondascan.db` yerelde yok** (gaps_honda: kapalı HDS türevi 21 MB DB ve veri bütçesi nedeniyle kullanılmadı) → Honda UDS/DTC gap'ini doldurur. (4) Araç yazma fonksiyonları (DTC silme, aktüatör, immobilizer) onay kapılı; bizim için yalnız DB/okuma parser'ları; flash yok. (5) Orta (21.4 MB DB + `dbcrypt`/`release-key.txt` çözme; Rust workspace).
- **Karar:** `ŞARTLI KABUL` — **P1** — kod GPL uyumlu; DB Honda HDS türevi (lisans riski) ve yerel değil.

#### F19. gon7187/techstream — Toyota Techstream (`JP`/`EU`/`NA` `*.ddb`) çıkarıcı
- **URL:** https://github.com/gon7187/techstream
- **Lisans:** **MIT** (`LICENSE` 1.081 B; README: MIT yalnız proje kodu, üçüncü taraf veri kapsam dışı). Repo üretici verisi dağıtmıyor (sentetik fixture + BYO `.ddb`).
- **5 kriter:** (1) Gerçek parser: Python `techstream.py` (434 KB), `scripts/diagnostic_db.py`; `docs/ddb-format.md` — 1.422 NA/EU/JP DDB dosyası, 25.655 bölüm, 4.055 orijinal DDB doğrulama iddiası; sinyal dönüşümü/KWP `0x21`/UDS `0x22` ve DTC/freeze-frame tanımları; fiziksel araç `PHYSICAL_UNCONFIRMED`. (2) MIT kod uyumlu; OEM DDB kullanıcıdan (dağıtılmaz). (3) Yerel `data/toyota/gon7187-techstream/` **144 MB** (497 dosya; `techstream.py`, `docs/`, `docs/native-operations.json` 39 MB) mevcut; önceki not: `native-operations.json` DLL analizi → parse dışı bırak. (4) Salt-okunur/offline parse; taşıma simülatörü; uygun. (5) Orta (Python 3.11+ stdlib çekirdek, GTK opsiyonel; dokümanlar Rusça ağırlıklı).
- **Karar:** `KABUL` — **P1** — MIT + gerçek DDB parser, yerel mevcut; OEM veri BYO.

#### F20. OpenGK-org/gds4all — Hyundai/Kia GDS `decrypted_xef`/`Lut` modül, DTC, canlı veri parser'ı
- **URL:** https://github.com/OpenGK-org/gds4all
- **Lisans:** **lisans YOK** (API `NONE`, kökte LICENSE yok, yalnız `README.md`) → `doğrulanmalı`; `decrypted_xef/*.xml` ve `Lut/*.lut` GDS tanımlarından türetilmiş veri → veri lisansı da belirsiz.
- **5 kriter:** (1) Gerçek veri/parser: `gds4all.py`, `dtc.py`, `scan_dtcs.py`, `connection.py`, `decrypted_xef/` (ör. `6001.xml`, `6001D0.xml`, `6001G0.xml`, `7000.xml`…), `Lut/` (onlarca `.lut`, 60 KB'a kadar). (2) Lisans yok → kod/veri alınamaz. (3) Yerelde yok; 2010 ve öncesi Hyundai/Kia GDS gap'i (yeni modeller kapsam dışı) → **yeni gap**. (4) Parse salt-okunur; `scan_dtcs.py` Linux CAN DTC okur; yazma yok. (5) Düşük–orta (Python 3.10 + bağımlılıklar).
- **Karar:** `ŞARTLI KABUL` — **P2** — lisans yok + GDS türevi veri; eski araçlar için referans.

#### F21. Ford servis bilgisi + OBD2/ELM327 araç seti (açıklama tek repoya net eşleşmiyor; doğrulanmış adaylar)
- **Aday URL'leri:**
  - https://github.com/ChrisKayAyling/FordScan — **GPL-3.0-or-later** (`LICENSE` + `NOTICE.md`: OBDb CC-BY-SA-4.0, CyanLabs, `consp/apim-asbuilt-decode` GPL-3.0); .NET 9/Avalonia Ford CAN teşhis + ELM327 (vLinker FS/OBDLink EX) + 4.800+ mode 22 sinyal + As-Built kodlama; **v0.1, yalnız simülatörde test edilmiş** (gerçek araç yok), `0x27`/flash yok.
  - https://github.com/iamtheyammer/fetch-ford-service-manuals — **GPL-3.0**; Node/Playwright ile Ford PTS servis kılavuzlarını indirir; **ücretli 72 saatlik PTS aboneliği** ve telifli kılavuzlar ("don't share") → veri dağıtılamaz.
  - https://github.com/forscan-ford/forscan-ford-service-information-toolkit — **MIT**, 4 yıldız, tek günlük repo (2026-09-05); Ford TSO DVD'lerini offline HTML'e çevirir; README'de bozuk `Invoke-WebRequest -Uri "SILKA"` placeholder'ı ve indirme rozeti → **düşük güven, önerilmez**.
  - Yerel mevcut: https://github.com/TheTom/elm327_obd_for_mac (Apache-2.0; `data/ford/elm327-obd-for-mac/`), https://github.com/consp/apim-asbuilt-decode (GPL-3.0; `data/ford/apim-asbuilt-decode/`), CyanLabs ve LibreTuner Mazda verileri (`data/ford/`).
- **5 kriter:** (1) FordScan gerçek kod (OBDb sinyal setleriyle); `fetch-ford-service-manuals` gerçek scraper (servis verisi getirmez, indirir). (2) FordScan GPL-3.0-or-later uyumlu; kılavuz verisi telifli. (3) Yerel Ford kaynakları OBDb/CyanLabs/apim-asbuilt-decode zaten var → OBD2 tarafı büyük ölçüde mükerrer; servis kılavuzu ayrı. (4) FordScan okuma uygun (yazma expert/backup kapılı); `fetch` scraper salt-okunur indirme. (5) FordScan orta (.NET 9); `fetch` düşük ama abonelik gerekir.
- **Karar:** `ŞARTLI KABUL` — **P2** — FordScan (GPL-3.0-or-later, simülatör-only v0.1) referans; kılavuz scraper lisans/abonelik nedeniyle veri kaynağı değil; `forscan-ford/*` düşük güven.

#### F29. alexey-bass/honda-hds-help — Honda HDS parametre/DTC yardım HTML'i
- **URL:** https://github.com/alexey-bass/honda-hds-help
- **Lisans:** **lisans YOK** (API `NONE`; 7.480 KB; `gh-pages`; son push 2015-08-30; ★3; 738 dosya) → `doğrulanmalı`.
- **5 kriter:** (1) Gerçek yardım içeriği: `index.html`, `Help.html`, `Civic-2013/`, `tool-confs/`, `Images/` — Honda HDS'in parametre ve DTC yardım ekranlarının HTML kopyası; İngilizce HDS yardımı. (2) Lisans yok; metin/görseller Honda HDS yardım içeriği olabilir → kopyalanamaz/dağıtılamaz. (3) Yerelde yok; Honda parametre/DTC açıklama metni gap'i (HondaDiagnosticSuite DB'si gibi telif riskli). (4) Salt-okunur HTML referansı; uygun. (5) Düşük–orta (HTML scrape; 2015 ve Civic-2013 ile sınırlı, güncel değil).
- **Karar:** `ŞARTLI KABUL` — **P2** — lisans yok + eski; yalnız referans/karşılaştırma, dağıtım yok.

#### F30. brlumen/ddb2cat — Toyota Techstream `.ddb` → ECU/CAN adres, DID/LID, DTC kataloğu
- **URL:** https://github.com/brlumen/ddb2cat
- **Lisans:** **MIT** (`LICENSE`, API `MIT`; 13 KB; pushed 2026-10-13; ★2; 9 dosya).
- **5 kriter:** (1) Gerçek araç: tek dosya `ddb2cat.py` + `tests/`; Techstream `<region>/DB/*.ddb` (JP/EU/NA; Techstream 17.00 formatı) → araç ECU/CAN adresleri, gateway `750/xx` alt adresleri (extended addressing), KWP `21 LID` / UDS `22 DID` formülleri, DTC açıklamaları. README doğrulaması: KWP gerçek araçta (2018 Toyota Passo, 16 ECU) doğrulanmış; UDS (`P5`, `22 DID`, DTC `19 02`) ve gateway `750/xx` parse edilmiş ama **gerçek araçta doğrulanmamış**. (2) MIT uyumlu; OEM DDB dağıtılmaz (BYO). (3) Yerelde yok; `gon7187/techstream` (yerel 144 MB) aynı DDB formatını işler → kısmi mükerrer, ancak ddb2cat bağımsız ve 13 KB'lık çapraz doğrulama aracı → düşük maliyetli gap kapatıcı. (4) Salt-okunur offline katalog üretimi; uygun. (5) Çok düşük (Python 3.9+, **sıfır üçüncü parti bağımlılık**).
- **Karar:** `KABUL` — **P1** — MIT, bağımsız ve küçük DDB doğrulayıcı; OEM DDB kullanıcıdan.

#### F31. kezarjg/etnga-obd — Toyota bZ4X / Subaru Solterra / Lexus RZ e-TNGA UDS + `0x750` gateway haritası
- **URL:** https://github.com/kezarjg/etnga-obd
- **Lisans:** **Çift lisans:** `bin/` kodu **MIT**; `docs/`, `ecus/`, `messages/`, `README.md` **CC-BY-4.0** (`LICENSE` doğrulandı; API `NOASSERTION`). 201 KB; pushed 2026-05-10; ★3.
- **5 kriter:** (1) Gerçek veri: Toyota bZ4X / Subaru Solterra / Lexus RZ (e-TNGA BEV) — UDS over ISO-TP, ~36/39 ECU (14 doğrudan OBD + 22 `0x750` gateway alt hedefi; 3 tanımsız), DID/mesaj/dokümanlar: `ecus/`, `messages/0x750.md`, `docs/obd-and-uds-primer.md`, `bin/` araçları. (2) MIT + CC-BY-4.0 uyumlu (atıf). (3) Yerel `data/toyota/refs/etnga-obd/` (280 KB) **mevcut**; `gon7187/techstream` genel Toyota'yı kapsar ama e-TNGA gateway haritası özgün. (4) Salt-okunur doküman/veri; uygun. (5) Düşük (yerel; markdown/JSON).
- **Karar:** `KABUL` — **P2** — yerel mevcut; niş Toyota EV kapsamı.

#### F32. Jengacat/subaru-dit-defs — Subaru DIT (FA20/FB16/FA24) ECU XML + SUBUDS/SSM logger tanımları
- **URL:** https://github.com/Jengacat/subaru-dit-defs
- **Lisans:** **GPL-3.0** (`LICENSE`, API `GPL-3.0`; 103.907 KB; pushed 2026-12-24; ★9).
- **5 kriter:** (1) Gerçek tanımlar: RomRaider + EcuFlash XML, SUBUDS/SSM logger tanımları; FA20DIT, FB16DIT, FA24DIT (SH72544R, RH850), CB18 (MPC5746R); DTC tabloları, checksum'lı ROM tanımları. (2) GPL-3.0 uyumlu; ROM/ECU binary içeriği repo'da yok (tanımlar). (3) Yerelde yok; Subaru DIT ECU XML/DTC/logger gap'i. (4) Repo tuning (EcuFlash/RomRaider ROM düzenleme) odaklı → bizde yalnız XML/DTC/logger tanımları salt-okunur referans; ROM yazma/flash **dışarıda**. (5) Orta (100 MB, çok dosyalı XML; tuning odaklı).
- **Karar:** `ŞARTLI KABUL` — **P2** — GPL-3.0; yalnız tanım/DTC/logger verisi, tuning/flash dışı.
- **Uygulama (2026-12-25):** `tools/fetch_subaru_dit.py` ile GPL-3.0 `LICENSE` doğrulanarak seçmeli indirildi (commit `856b722d04030e8e5cbd21e42e3dd95687aaba50`; 59 dosya / 3.650.018 bayt; `logger/`, `extras/can/`, `docs/`, README/CHANGELOG/license; `definitions/` tuning ağacı ve PNG'ler atlandı). `subaru_dit.rs` 5 logger profili (9 protokol / 10 modül / 564 parametre / 7.693 adres / 719 dönüşüm / 1.216 DTC / 352 ECU-ROM ID), 3 DBC (77 mesaj / 460 sinyal), 2 CAN JSON ve 2 RAM CSV özetini okur; `subaru-dit` CLI + GPL-3.0 provenance + `vehicle_verified:false`; veri gitignored `data/global/subaru-dit-defs/` altında kalır. Unified SQLite'a 473 tekil DTC + 77 DBC mesajı eklendi.

#### F33. Merp/SubaruDefs — Subaru ECUFlash/RomRaider tanımları (eski modeller)
- **URL:** https://github.com/Merp/SubaruDefs
- **Lisans:** **lisans YOK** (API `NONE`, LICENSE yok; 27.724 KB; son push 2023-01-30; ★130; varsayılan dal `Stable`; `ECUFlash/`, `RomRaider/`).
- **5 kriter:** (1) Gerçek XML tanımları (EcuFlash + RomRaider; eski Subaru modelleri, SSM ağırlıklı; DIT/SUBUDS kapsamı Jengacat'a göre dar). (2) Lisans yok → kod/veri kopyalanamaz; yalnız kullanıcı kendi ECU dosyasıyla referans. (3) Yerelde yok; Jengacat/subaru-dit-defs ile kısmi mükerrer (daha eski, farklı model seti). (4) Tuning tanımları; yalnız okuma/logger tanımları referans. (5) Orta (27 MB XML; lisans yok).
- **Karar:** `ŞARTLI KABUL` — **P2** — lisans yok; yeni modeller için Jengacat tercih edilir; yalnız referans.

#### F34. AyemKaan/suzuki-passthru-pro — Suzuki J2534 diag/coding/IMA suite (yerel mevcut; tescilli lisans)
- **URL:** https://github.com/AyemKaan/suzuki-passthru-pro
- **Lisans:** **TESCİLİ / PROPRIETARY** — `LICENSE.md`: "PROPRIETARY SOFTWARE LICENSE AND TERMS OF USE … All Rights Reserved" (API `NOASSERTION`). README başlığı "Open Source" dese de lisans tescillidir. 15.785 KB; pushed 2026-12-18; ★8.
- **5 kriter:** (1) Gerçek kod/veri: C++ J2534 diag server + `suzuki_*.generated.h` (D13A/D16AA/D20AA, DPF, IMA coding `21 AD`, BCM `21 08`, DTC/parametre tabloları; 120 D13A modeli, 22 DPF, 10.4 MB DTC iddiası; 631 aktif test/570 rutin); yazma/kodlama/immobilizer/anahtar programlama yolları içerir; README: beta, tüm modeller/rutinler sahada doğrulanmamış. (2) **Tescilli lisans** → kod/veri kopyalanamaz, GPL-3.0 uyumsuz. (3) Yerel `data/stellantis/fiat_tr/suzuki-passthru-pro/` (24 MB) **mevcut** (Fiat 1.3 MultiJet D13A ortak motor verisi için FIAT_TR raporunda indekslendi) → yeni entegrasyon gerekmez. (4) Yazma/IMA/immobilizer yolları kapsam dışı; yalnız DTC/parametre verisi referans. (5) — (mevcut veri zaten yerelde; yeni iş yok).
- **Karar:** `RED` — **P2** — tescilli lisans; yerel kopya zaten var, yeni entegrasyon/kod kopyalama yok.

#### F35. wheregoes/byd-dolphin-hacking — BYD Dolphin baş ünitesi RE (ADB/CAN injection; teşhis aracı değil)
- **URL:** https://github.com/wheregoes/byd-dolphin-hacking
- **Lisans:** **lisans YOK** (API `NONE`, LICENSE yok; 4.288 KB; pushed 2026-10-07; ★91).
- **5 kriter:** (1) Gerçek RE verisi: BYD Dolphin 25/26 DiLink 3 baş ünitesi; `README.md`, `docs/` (UDS protokolü, CAN frame formatı, ECU ağı topolojisi, `docs/driver-display.md`), `data/`, `scripts/`, `tools/`, `apk-analysis/`; `BydDevelopmentTools.apk` içindeki UDS yığını, `com.byd.cluster.spi` ile ADB'den CAN injection (yazma). OBD/UDS teşhis veri seti değil, head-unit hack dokümantasyonu. (2) Lisans yok → kopyalanamaz/dağıtılamaz. (3) Yerel `data/ev/byd-dolphin-hacking/` (16 MB) **mevcut** → mükerrer. (4) Ana yetenek ADB/CAN injection (yazma) → politika dışı; yalnız doküman/protokol referansı okunabilir (BYD UDS frame yapısı). (5) Yüksek (ADB, sistem servisleri, araç içi; teşhis aracı değil).
- **Karar:** `ŞARTLI KABUL` — **P2** — lisans yok; yazma/enjeksiyon dışı; yalnız referans; yerel mevcut.

#### F36. loryanstrant/BYD-PID-list — BYD Atto 3 / Dolphin PID tablosu (arşivlenmiş)
- **URL:** https://github.com/loryanstrant/BYD-PID-list
- **Lisans:** **lisans YOK** (API `NONE`; yalnız `README.md`; **arşivlenmiş** `archived=true`; 25 KB; son push 2025-08-10; ★11).
- **5 kriter:** (1) Gerçek veri: README tablosunda Atto 3 / Dolphin (2023–2025) doğrulanmış PID'ler — ör. SoC `221FFC1` `((B5*256)+B4)/100`, `BATT_TEMP` `220032` `B4-40`, voltaj vb.; "Wanted PIDs" listesi; hafif/eksik. (2) Lisans yok → dağıtım belirsiz; atıf/lisans teyidi gerekli. (3) Yerel `data/ev/byd-pid-list/` (128 KB) **mevcut**; `meatpiHQ/wican-fw` `vehicle_profiles/byd/` (Atto 3 vb.) ile kısmi mükerrer; Dolphin PID'leri için tamamlayıcı. (4) Salt-okunur PID tablosu; uygun. (5) Çok düşük (tek README markdown).
- **Karar:** `ŞARTLI KABUL` — **P2** — arşiv + lisans yok; yerel mevcut; küçük referans.

---

### G) EV ve Platformlar Arası Donanım Altyapısı

#### G22. Iternio-Planning-AB/ev-obd-pids — ABRP çok markalı EV OBD/UDS PID havuzu + denklem sözlüğü
- **URL:** https://github.com/Iternio-Planning-AB/ev-obd-pids
- **Lisans:** **Apache-2.0** (`LICENSE` 11.357 B; README: alt klasörlerde kaynak bazlı istisna lisanslar olabilir; yerelde `mg/LICENSE` ayrıca var).
- **5 kriter:** (1) Gerçek veri: 12 marka dizini / 21 JSON (aiways, deepal, ford, gmc, hkmc [3], honda, jaguar [2], mazda, mg, Mini, renault [3], volkswagen [3]); `init_commands`, `data_commands`, `obd_protocol`, `equation` (INT16/INT24, bit shift, `Signed`, `{A:#}` vb.); yerel `data/ev/iternio-ev-obd-pids/` (164 KB) + `data/global/pids/ev-obd-pids/` (jaguar). (2) Apache-2.0 uyumlu; alt lisanslar korunur. (3) Yerel mevcut ama parse/bağlama yok (WP9 yalnız WiCAN şeması) → **EV PID gap'ini doldurur**. (4) Salt-okunur veri; uygun. (5) Düşük (JSON + küçük denklem değerlendirici).
- **Karar:** `KABUL` — **P0** — Apache-2.0, yerel, en düşük maliyetli yüksek etki.

#### G23. MCU-Innovations/opta-j2534-rs — Rust J2534 v04.04/v05.00 sürücü katmanı
- **URL:** https://github.com/MCU-Innovations/opta-j2534-rs
- **Lisans:** **lisans YOK** (API `NONE`, kökte LICENSE yok) → `doğrulanmalı`.
- **5 kriter:** (1) Gerçek kod: `j2534-core`, `j2534-0404` (14 fonksiyon çalışıyor), `j2534-0500` (20 fonksiyon export ama çoğu iskelet/canned hata), `xtask`; cihazlar: Tactrix OpenPort 2.0 (çalışıyor: Honda K-line + CAN UDS 2 MB flash doğrulanmış iddiası), SeeedStudio USB-CAN (yalnız raw CAN `0x05`, ISO-TP yok), FTDI K-line (stub), Nucleo (stub), loopback. (2) Lisans yok → kod alınamaz. (3) Yerelde yok; J2534 04.04/05.00 DLL shim + Tactrix USB protokolü **yeni gap** (mevcut `j2534.rs` Windows DLL). (4) Sürücü katmanı yazma/flash'a da izin verir; bizde yalnız okuma yolları; (5) Yüksek (Windows `i686-pc-windows-msvc`, libusb/WinUSB, 32-bit DLL).
- **Karar:** `ŞARTLI KABUL` — **P2** — lisans yok, v05.00 iskelet, ISO-TP yok; yalnız protokol referansı.

#### G24. I-CAN-hack/automotive — Rust+Python UDS/ISO-TP/DoIP kütüphanesi
- **URL:** https://github.com/I-CAN-hack/automotive
- **Lisans:** **MIT** (API `MIT`, `LICENSE` 1.067 B) — kod; veri yok.
- **5 kriter:** (1) Gerçek kod: Rust crate + Python (`python/`); CAN adaptörleri (SocketCAN, panda, PEAK, J2534 Windows, Vector XL), ISO-TP, DoIP, UDS/XCP/CCP istemcileri; `bri3d/mcd-diag-rs` tarafından kullanılıyor. (2) MIT uyumlu. (3) Yerelde yok; `automotive` crate referansı — mevcut `openlaunch-core` `std-only` + kontrollü crate politikası nedeniyle doğrudan bağımlılık yerine davranış/uyum referansı. (4) İstemci kütüphanesi; yazma çağrıları bizim katmanda kısıtlanır. (5) Orta (tokio/async; crate politikası planı gerekir).
- **Karar:** `KABUL` — **P2** — MIT; referans/kütüphane, doğrudan bağımlılık için ayrı plan.

#### G25. luminartech/uds_protocol — saf Rust ISO 14229-1:2020 UDS mesaj codec'i
- **URL:** https://github.com/luminartech/uds_protocol
- **Lisans:** **MIT OR Apache-2.0** (`LICENSE-MIT`, `LICENSE-APACHE`) — kod; veri yok.
- **5 kriter:** (1) Gerçek kod: `no_std` dostu UDS encode/decode; desteklenen servisler 0x10, 0x11, 0x14, 0x19 (kısmi), 0x22, 0x27, 0x28, 0x2E, 0x2F (tabloda boş), 0x31, 0x34–0x38, 0x3E, 0x85; README "tam durumda değil". (2) MIT/Apache-2.0 uyumlu. (3) Yerelde yok; `uds` modülümüze bağımsız codec referansı. (4) Salt-okunur codec; uygun. (5) Düşük–orta (`cargo` feature'ları `std`/`alloc`/`serde`; crate politikası kapsamında incelenmeli).
- **Karar:** `KABUL` — **P2** — lisans temiz; tamamlanmamış codec, vektör/referans değeri.

#### G37. bisak/openport-j2534 — Tactrix OpenPort 2.0 için macOS/Linux/Windows J2534-1 v04.04 sürücüsü
- **URL:** https://github.com/bisak/openport-j2534
- **Lisans:** **GPL-3.0** (API `GPL-3.0`; `LICENSE` + `NOTICE`; 1.508 KB; pushed 2026-11-13; ★11).
- **5 kriter:** (1) Gerçek C kütüphanesi/sürücü: Tactrix OpenPort 2.0 için J2534-1 **v04.04** PassThru (14 `PassThru*` fonksiyonu); **CAN, ISO 15765 (ISO-TP), K-line**; macOS/Linux (`libj2534.dylib`/`libj2534.so`, pkg-config) ve Windows (32/64-bit DLL, Tactrix DLL'lerinin yanına kayıt); `include/`, `src/`, `examples/`, `tests/`, `tools/`, `NOTICE`. (2) GPL-3.0 uyumlu; NOTICE/lisans korunur. (3) Yerelde yok; mevcut `j2534.rs` yalnız Windows J2534 DLL yolu — Linux/macOS Tactrix OpenPort 2.0 + v04.04 sürücüsü **yeni gap**. (4) PassThru API okuma/yazma içerir; bizde yalnız read/ISO-TP/K-line okuma yolları; firmware flash yok. (5) Düşük–orta (C kütüphanesi; sistem DLL/so olarak kullanılır; Windows/Linux/macOS).
- **Karar:** `KABUL` — **P1** — GPL-3.0, gerçek cross-platform J2534 04.04 sürücüsü; yalnız okuma yolları. G23 `opta-j2534-rs` v05.00 + SeeedStudio + Rust abstraction sağlar ama lisanssızdır; `bisak/openport-j2534` lisans temiz v04.04 alternatifidir.

---

### H) Renault / Dacia (Fransızca / İngilizce)

#### H38. emtee40/pyren-OBD2 — Renault CLIP ISO (`data1.hdr` + `data2.cab`) → EcuRenault/Scenarios XML (`extract.py`)
- **URL:** https://github.com/emtee40/pyren-OBD2
- **Lisans:** **lisans YOK** (API `NONE`, LICENSE yok; 612 KB; son push 2022-06-01; ★12).
- **5 kriter:** (1) Gerçek araç: `extract.py` (CLIP kurulum ISO'sundan `data1.hdr` + `data2.cab` + `i12comp.exe` ile EcuRenault/Scenarios/EcuDacia/Vehicles/Location XML'lerini açar), `pyren/` (mod_ecu*, mod_ddt*, mod_dbg), `i12comp.exe`, `cmdr_4a_launcher.py`; CLIP/DDT veritabanı repo'da yoktur (kullanıcıdan). (2) Lisans yok → kod dağıtılamaz; `i12comp.exe` üçüncü taraf ikilidir. (3) Yerel `data/renault/pyren-obd2/` (2.6 MB; aynı dosyalar) **mevcut** → mükerrer; `data/renault/pyclip/` (332 KB; `Marianpol/pyclip`, lisans yok; `extract.py` yok). (4) `extract.py` yalnız arşiv çıkarımı (salt-okunur); PyRen'in write/configuration rollback yolları kapsam dışı. (5) Düşük (yerel; Python 2 arşiv çıkarımı; CLIP ISO kullanıcıdan).
- **Karar:** `ŞARTLI KABUL` — **P2** — lisans yok; yerel mevcut; CLIP XML çıkarma için referans.

#### H39. bchaintreuil/renault-5-e-tech-obd — Renault 5 E-Tech 29-bit/11-bit UDS DID/PID envanteri
- **URL:** https://github.com/bchaintreuil/renault-5-e-tech-obd
- **Lisans:** **Çift lisans:** doküman/veri (`README`, `docs/`, `data/`) **CC BY-SA 4.0**; scriptler (`tools/`) **MIT** (`LICENSE` + `LICENSE-CC-BY-SA-4.0.txt` + `LICENSE-MIT.txt` doğrulandı). 2.374 KB; pushed 2026-12-25; ★0.
- **5 kriter:** (1) Gerçek veri: Renault 5 E-Tech electric (AmpR Small) iki diagnostik bus; `data/pids-29bit.csv` (README: 29-bit bus'ta 8 ECU'da 2.761 okunabilir DID; 802 tanımlı + 523 olası + 1.436 bilinmeyen), `data/ecus.csv` (8 ECU 29-bit + 16 ECU 11-bit tanımlı; 11-bit için PID envanteri yok); `docs/`, `tools/`. (2) Veri/doküman CC BY-SA 4.0 (atıf + aynı lisansla paylaşım), scriptler MIT; üçüncü taraf alıntıları kendi lisanslarında. (3) Yerel `data/renault/renault-5-e-tech-obd/` (3.9 MB) **mevcut**; WP9 `renault_wp9.rs` zaten bağlı → mükerrer, yeni iş yok. (4) Salt-okunur PID/DID verisi; uygun. (5) Düşük (zaten entegre).
- **Karar:** `KABUL` — **P2** — mevcut entegrasyon; lisans netleşti (CC BY-SA 4.0 + MIT), yeni entegrasyon gerekmez.

#### H40. can-clip/renault-can-clip-software — Renault CAN Clip ISO arşiv çıkarıcı (URL doğrulanamadı)
- **URL:** `https://github.com/can-clip/renault-can-clip-software` — **HTTP 404** (2026-12-25; GitHub API 404; `can-clip` organizasyonu ve repo adı GitHub aramasında bulunamadı; Wayback kontrolü bu oturumda yanıt vermedi). Açıklanan `data1.hdr`/`data2.cab`/`EcuRenault`/`Scenarios` XML çıkarma işlevi bu repodan **doğrulanamadı**.
- **Lisans:** doğrulanamadı (içerik yok).
- **5 kriter:** (1) Erişilebilir veri/parser yok. (2) Lisans yok. (3) Aynı işlev için doğrulanmış karşılıklar: `emtee40/pyren-OBD2` (`extract.py` + `i12comp.exe`; lisans yok; yerel `data/renault/pyren-obd2/`) ve `Marianpol/pyclip` (lisans yok; `extract.py` yok; yerel `data/renault/pyclip/`). (4) —. (5) —.
- **Karar:** `RED` — **P2** — URL doğrulanamadı (404); işlev yukarıdaki iki yerel/doğrulanmış kaynakla karşılanıyor. `kivijakola/winevdm-renault-can-clip` (GPL-2.0) yalnız 16-bit CAN Clip'i 64-bit Windows'ta çalıştırma fork'u olup aynı işlev değildir.

---

## 4. Mevcut Yerel Envanterden Korunan Kaynaklar

`docs/DEEP_RESEARCH_INVENTORY.md` §1–§4 ile `gaps_*.md`, `FIAT_TR_DEEP_RESEARCH.md`, `SERVICE_ROUTINES_AND_SEEDKEY_RESEARCH.md` ve WP9/WP10/WP12 planlarındaki doğrulanmış kaynaklar **korunmuştur**; inventory §4'teki besleme sırası (Delphi → PyPSADiag TR → bimmercode/bmw-unified-db → WiCAN/evdash → lucasveneno → google_sheets) geçerliliğini korur. Bu belge yalnız yeni P0/P1 adaylarını ve lisans/read-only filtrelerini ekler.

| Kaynak (tam GitHub URL) | Lisans (API/README) | Yerel `data/` yolu | Not |
| :--- | :--- | :--- | :--- |
| https://github.com/OBDb | Repo başına; ağırlıklı **CC BY-SA 4.0** | `data/obdb/`, `data/*/obdb/` (851 araç repo) | Atıf + aynı lisansla paylaşım; `erdesigns`/`FordScan` da kullanır |
| https://github.com/erdesigns-eu/Delphi-OBD | Kod: **Delphi-OBD Proprietary License** (`LICENSE`, API `NOASSERTION`); veri alt kaynakları: OBDb CC BY-SA 4.0, python-OBD GPL-2.0, Wal33D MIT, vininfo BSD-3 | `data/global/erdesigns-delphi-obd/` (298 MB; 300 katalog, `"verified": false` korunur) | Kod tescilli → yalnız veri katalogları alt lisanslarıyla; kayıt başına taşı |
| https://github.com/SenseiIssei/Caruspex | **MIT** (bazı veri dosyaları CC BY-SA 4.0, gaps_ev) | `data/global/sensei-caruspex/` (102 MB), `data/*/caruspex/` | DTC CSV + ECU/PID JSON; atıf korunur |
| https://github.com/meatpiHQ/wican-fw | **GPL-3.0** | `data/global/meatpi-wican-fw/` (10 MB; `vehicle_profiles.json`, 90 araç) | WP9 `wican_profiles.rs` bağlı |
| https://github.com/lucasveneno/dtc | **MIT** | `data/global/lucasveneno-dtc/` (127 MB; `merged_total_v2.json` 47.315 kayıt) | WP9 `dtc_bulk.rs` |
| https://github.com/foerbsnavi/OBDex | **MIT** (kod) + **CC0-1.0** (veri; `LICENSE-DATA`, doğrulandı) | `data/obdex/` | Generic OBD-II kodları; lisans teyidi tamam |
| https://github.com/gtsulaia09/bimmercode | **Lisans yok** (doğrulanmalı) | `data/bmw/gtsulaia-bimmercode/` (24 MB; 9.876 E/F/G hex DTC) | WP9 `bmw_mb_extra.rs`; lisans netleşmeli |
| https://github.com/bchaintreuil/renault-5-e-tech-obd | **CC BY-SA 4.0** (docs/data) + **MIT** (tools) — doğrulandı | `data/renault/renault-5-e-tech-obd/` (3.9 MB) | WP9 `renault_wp9.rs`; H39 |
| https://github.com/iboboc/CanZE | **GPL-3.0-or-later** (`LICENSE.md`, doğrulandı) | `data/renault/canze-plus/` (16 MB; Dacia Spring ECU CSV) | WP9 `renault_wp9.rs` |
| https://github.com/cedricp/ddt4all | **GPL-3.0** | `data/ddt4all/` (3.5 GB; 5.674 ECU XML/JSON) | Renault/Dacia ana kaynağı; yazma yolları kullanılmaz |
| https://github.com/Barracuda09/PyPSADiag | **GPL-2.0** (or-later teyidi doğrulanmalı) | `data/stellantis/pypsadiag/` (56 MB), `data/stellantis/{dtc,psa-ecu}/pypsadiag/` | Bu belgede D15; WP9 `pypsadiag.rs` |
| https://github.com/prototux/PSA-RE | **Apache-2.0** | `data/stellantis/psa-re/` (216 MB) | Bu belgede D14; **P0** |
| https://github.com/EsaHub/EscoEvObdScanner | **MIT** (`LICENSE`, doğrulandı; read-only) | `data/stellantis/esco-ev-obd-scanner/` (4.3 MB) | e-CMP EV PID/DID |
| https://github.com/gediz/bmw-unified-db | Kod **MIT**; DB verisi ayrı (doğrulanmalı) | `data/bmw/bmw-unified-db/` (1.7 MB; SQLite DB yok) | Bu belgede C10 |
| https://github.com/jglim/CaesarSuite | **MIT** | `data/mercedes/caesar-suite/` (9.9 MB) | Bu belgede B8 |
| https://github.com/Xplatforms/mbseedkey | **GPL-3.0** | `data/mercedes/mbseedkey/` (204 KB) | Seed-key hesaplayıcı; yalnız referans (0x27) |
| https://github.com/gon7187/techstream | **MIT** | `data/toyota/gon7187-techstream/` (144 MB) | Bu belgede F19; `native-operations.json` parse dışı |
| https://github.com/dalathegreat/Battery-Emulator | **GPL-3.0** | `data/ev/battery-emulator/`, `data/*/dtc/battery-emulator*` | EV batarya/DTC kaynağı; yazma/kod kopyalama değil veri |
| https://github.com/loryanstrant/BYD-PID-list | **Lisans yok**; repo **arşivlenmiş** | `data/ev/byd-pid-list/` (128 KB) | F36; BYD PID listesi |
| https://github.com/iDoka/awesome-automotive-can-id | **CC0-1.0** | `data/staged/awesome-automotive-can-id/` | CAN ID/wiki bağlantıları |
| https://github.com/trick77/frfdumper / https://github.com/bri3d/VW_Flash | Lisans yok / BSD-2-Clause | `data/vag/vw-flash/` (3.3 MB; `frf/decryptfrf.py`, `extractodx.py`) | Bu belgede A2; `frfdumper` yerelde yok |
| https://github.com/TUMFTM/uds-decoder | Lisans yok (doğrulanmalı) | `data/global/tumftm-uds-decoder/` (4.3 MB; `ids.txt`, `labels.p`) | Bu belgede A4; pickle güvenlik riski |
| https://github.com/CSS-Electronics/vehicle-can-dbc-files | **MIT** (kod; `LICENSE`; DBC/veri alt lisansları karışık) | `data/global/css-vehicle-can-dbc-files/` (144 MB) | OBDb/OVMS/PSA signalset + DBC adaptörleri |
| https://github.com/provrb/obdium | **GPL-3.0** (API) | `data/global/provrb-obdium/` (135 MB) | Rust OBD aracı; `code-descriptions.sqlite` (4.655 kod) |
| https://github.com/Wal33D/dtc-database | **MIT** | `data/global/wal33d-dtc-database/` (9.1 MB) | `dtc_codes.db` + ham kaynak metinleri |
| https://github.com/Automotive-9/dtc-codes | **Lisans yok** (API `NONE`, doğrulanmalı) | `data/automotive9/` (2.3 MB) | Marka JSON DTC'leri |
| https://github.com/bri3d/sa2_seed_key · https://github.com/jpbede/sa2go · https://github.com/gmenounos/kw1281test · https://github.com/jglim/UnlockECU · https://github.com/ludwig-v/psa-seedkey-algorithm | (bkz. SERVICE_ROUTINES belgesi) | `data/staged/seedkey_and_routines/` (82 MB) | WP10 seed-key/rutin referansları; yazma/seed-key yalnız test vektörü |
| https://github.com/perkthefox/mqb_contitool · https://github.com/ohgeeceee/beemuu · https://github.com/Dante383/GKFlasher | (bkz. WP10) | `data/staged/seedkey_and_routines/{mqb_contitool,beemuu,hmg-gkflasher}/` | MQB/K-Line/BMW/Hyundai referansları; flash yolları dışı |
| https://github.com/bri3d/mcd-diag-rs | **BSD-3-Clause** | `data/vag/mcd-diag-rs/` (24 KB; README + `crates/mcd-flash`; dönüştürücü yok) | A1; P1 |
| https://github.com/rnd-ash/OpenVehicleDiag | **GPL-3.0** | `data/mercedes/open-vehicle-diag/` (2.8 MB; `CBFParser/`, `SCHEMA.md`) | B7; P1 |
| https://github.com/emdzej/ediabasx-docs-sgbd | **Lisans yok** (API `NONE`) | `data/bmw/ediabasx-docs-sgbd/` (330 MB; 2.476 dosya) | C9 notu; `ediabasx` CLI deposu değil, SGBD dokümantasyonu |
| https://github.com/emtee40/pyren-OBD2 | **Lisans yok** | `data/renault/pyren-obd2/` (2.6 MB; `extract.py`, `i12comp.exe`) | H38 |
| https://github.com/Marianpol/pyclip | **Lisans yok** | `data/renault/pyclip/` (332 KB; `extract.py` yok) | H40 alternatifi |
| https://github.com/kezarjg/etnga-obd | **MIT** (`bin/`) + **CC-BY-4.0** (docs/ecus/messages) | `data/toyota/refs/etnga-obd/` (280 KB) | F31 |
| https://github.com/wheregoes/byd-dolphin-hacking | **Lisans yok** | `data/ev/byd-dolphin-hacking/` (16 MB) | F35; yazma/ADB injection dışı |
| https://github.com/AyemKaan/suzuki-passthru-pro | **Tescilli (Proprietary)** (`LICENSE.md`) | `data/stellantis/fiat_tr/suzuki-passthru-pro/` (24 MB) | F34; yeni entegrasyon yok |
| https://github.com/Iternio-Planning-AB/ev-obd-pids | **Apache-2.0** | `data/ev/iternio-ev-obd-pids/` (164 KB), `data/global/pids/ev-obd-pids/`, `data/honda/pids/ev-obd-pids/` | G22; **P0** |

**Diğer korunan bağlantılar:** https://www.ms4x.net/ · https://opengk.org/ · https://www.goingelectric.de/wiki/Liste-der-OBD2-Codes/ · https://cyanlabs.net/asbuilt-db/ · https://wiki.ross-tech.com/ · https://explorer.openleo.org (PSA-RE gezgini) · https://github.com/klosik007/VAG-Looker (`data/vag/vag-looker/`) · https://github.com/Expos-AI/Klemme15 (GPL-3.0; `data/bmw/klemme15/`) · https://github.com/uholeschak/ediabaslib (referans; `data/bmw/ediabaslib/`) · https://github.com/dspl1236/simos-suite (VAG FRF/ODX/SGO araştırma notları; yazma/flash dışı) · https://github.com/iamtheyammer/fetch-ford-service-manuals (GPL-3.0) · https://github.com/spnda/volvo_vida_db (lisans yok, doğrulanmalı).

---

## 5. Açık / Belirsiz Kalanlar ve Yöntem Notları

- **Çözülemeyen URL (2):** (1) `https://github.com/psa-diagbox/diagbox-ecu-programming` — 2026-12-25 itibarıyla HTTP 404 (repo + org + API + Wayback yok); public fork `https://github.com/etil2jz/diagbox-ecu-programming` (GPL-3.0; GitHub API `parent=psa-diagbox/diagbox-ecu-programming`; ağırlıklı `udsoncan/` + `opendbc/` vendor kopyası, özgün değer düşük). (2) `https://github.com/can-clip/renault-can-clip-software` — 2026-12-25 HTTP 404 (API + GitHub arama sonuçsuz; Wayback kontrolü bu oturumda yanıt vermedi); işlev `emtee40/pyren-OBD2/extract.py` (yerel `data/renault/pyren-obd2/`) ve `Marianpol/pyclip` (yerel `data/renault/pyclip/`) ile karşılanıyor. Gelecekte geri gelirlerse yeniden doğrulanmalı.
- **İkinci tur tam URL eşlemeleri:** (a) VAG Flashdaten: birincil `bri3d/VW_Flash` (`extractodx.py` + `frf/decryptfrf.py`; BSD-2-Clause) doğrulandı; ancak `frf/decryptfrf.py` `.frf` → ODX **veya SGO** üyeleri çıkarır, `.sgo`'yu `.odx`'e çevirmez; SGO için frfkit/TCU (MIT) adayları. (b) "Cupra Born + VW ID.3 saha UDS veri seti" = `TUMFTM/electric-vehicle-uds-dataset` (`data/uds_data/{ID1,ID2,CUP1..CUP5}.parquet`, Git LFS, CC BY-NC 4.0); `TUMFTM/uds-decoder` yalnız ID.3/ID.4 `ids.txt` + `labels.p` (lisans yok). (c) `psa-diagbox` 404 → fork `etil2jz/diagbox-ecu-programming`; `can-clip` 404 → `emtee40/pyren-OBD2` + `Marianpol/pyclip`. (d) `AyemKaan/suzuki-passthru-pro` README "Open Source" dese de `LICENSE.md` **Proprietary**; yerel `data/stellantis/fiat_tr/suzuki-passthru-pro/` mevcut, yeni entegrasyon yok.
- **Tek repoya net eşleşmeyen açıklamalar (2):** #2 FRF/SGO çıkarıcı (birincil `VW_Flash`; ek adaylar `frfkit` MIT, `TCU-FRF-SGO-UNPACKER` MIT+anahtar materyali, `frfdumper` lisanssız/arşiv) ve #21 Ford (FordScan v0.1 sim-only, `fetch-ford-service-manuals` abonelik/telif, `forscan-ford/*` düşük güven). Hiçbir aday "tek doğru repo" diye uydurulmadı.
- **Lisans riski yüksek / RED:** #5 CC BY-NC 4.0 (GPL-3.0 uyumsuz), #9 PolyForm Noncommercial 1.0.0 (GPL-3.0 uyumsuz), #16 404 (fork GPL-3.0), #34 `AyemKaan/suzuki-passthru-pro` tescilli lisans, #40 404. Ayrıca `erdesigns-eu/Delphi-OBD` kod lisansı tescilli (veri alt kaynakları ayrı).
- **Lisanssız (doğrulanmalı) kaynaklar:** #3 (`ODIS-project-explorer`), #4 (`TUMFTM/uds-decoder`), #6 (`vag-uds-ids`), #13 (`BimmerDis`+`BimmerJson`), #20 (`gds4all`), #23 (`opta-j2534-rs`), #29 (`honda-hds-help`), #33 (`Merp/SubaruDefs`), #35 (`byd-dolphin-hacking`), #36 (`BYD-PID-list`), #38 (`pyren-OBD2`), `Marianpol/pyclip`, `frfdumper`, `emdzej/ediabasx-docs-sgbd`, `spnda/volvo_vida_db`, `gtsulaia09/bimmercode`, `Automotive-9/dtc-codes`. **İkinci turda netleşenler:** `bchaintreuil/renault-5-e-tech-obd` CC BY-SA 4.0 + MIT; `iboboc/CanZE` GPL-3.0-or-later; `foerbsnavi/OBDex` MIT + CC0-1.0; `EsaHub/EscoEvObdScanner` MIT; `CSS-Electronics/vehicle-can-dbc-files` MIT (kod); `provrb/obdium` GPL-3.0; `kezarjg/etnga-obd` MIT + CC-BY-4.0; `gediz/bmw-unified-db` kod MIT (DB ayrı); `erdesigns-eu/Delphi-OBD` kod tescilli.
- **Veri/kod lisansı ayrımı:** #10 (`bmw-unified-db` DB'si), #18 (`hondascan.db`), #19 (`techstream` OEM DDB), #2 (`VW_Flash`/`frfkit` anahtar materyali), #15 (`PyPSADiag` JSON'ları), #27 (`PSA-Scan`/PSA-RE verisi), #28 (`autocan` OBDb/opendbc/OBDex), #35 (`byd-dolphin-hacking` dokümanları), `erdesigns-eu/Delphi-OBD` (tescilli kod + açık kaynak veri) — kod lisansı ile veri lisansı aynı kabul edilmedi.
- **Doğrulama sınırı:** Tüm sayılar (2.466 ECU, 36.000 DTC, 1.422 DDB, 72.000 km vb.) ilgili repo README/API'sinin beyanıdır; bu turda içerik çalıştırılmadı, gerçek araçta doğrulanmadı. İkinci turda yalnız GitHub API/tree, ham README/LICENSE ve yerel `data/` ağacı doğrulandı; hiçbir araç çalıştırılmadı/araçta test edilmedi; README iddiaları (ör. `apex` tek araç doğrulaması, `ddb2cat` UDS/gateway doğrulanmamış, `autocan` sim-only, `PSA-Scan` modül verisi doğrulanmamış) açıkça işaretlendi. Tüm içe alınacak kayıtlar `vehicle_verified: false` başlar.

---

## 6. Ticari / Kapalı Kaynaklar (Otomatik Entegrasyon Dışı)

Bu bölüm, açık lisanslı/doğrudan erişilebilir kaynakların dışında kalan ticari veya erişim engelli kaynakları kaydeder. Buradaki kayıtlar **veri kaynağı olarak içe alınmaz**; amaç, aynı kapalı kapıların tekrar araştırılmaması ve kararın kanıtıyla saklanmasıdır.

### 6.1 mod-files.com — "Original files Database" / Chip Tuning Files (Fiat Doblo ECU orijinal dosyaları)

- **İncelenen URL:** https://www.mod-files.com/original-file/cars/Fiat/Doblo/_/_/1/?lang=tr
- **Alias kontrolü (`mod-files.co`):** Bu ortamda DNS'te çözülmedi (`getent hosts mod-files.co` → kayıt yok; `curl https://mod-files.co/` → `Could not resolve host`). Web aramasında yalnız `support@mod-files.co` e-posta adresi olarak görünüyor; canlı bir alan adı alias'ı/redirect'i **doğrulanamadı**. İncelenen asıl alan adı `mod-files.com` (`www.mod-files.com` ve apex `mod-files.com`).
- **Doğrudan erişim (2026-12-25, düz `curl`; bypass yok):** Hedef URL ve apex URL'i **HTTP/2 403** döndürdü; yanıt başlıkları `server: cloudflare`, `cf-mitigated: challenge`; gövde başlığı `Just a moment...` (Cloudflare challenge). `/robots.txt` da aynı şekilde 403 challenge döndü. **Cloudflare challenge, login/üyelik veya ödeme duvarı aşılmaya çalışılmadı; hiçbir dosya indirilmedi.**
- **İndekslenmiş sayfalardan görünenler (yalnız web arama snippet'leri; canlı sayfa 403 olduğu için doğrudan doğrulanamadı):** Site "Chip Tuning Files" ticari hizmeti; sayfa başlığı "Original files Database" / "Orijinal dosyalar"; Fiat Doblo 1.3/1.6/2.0 M-JTD için ECU markası, HW ve SW numaraları ile dosya boyutu içeren bir katalog listeliyor. İndekste `/login`, `/signup`, `/pricing` sayfaları ve kredi paketleri (€ cinsinden) görünüyor; dosya indirme/login ve ücretli kredi gerektiriyor (indeksli kayıt/giriş metinleri + ebeveyn araştırma notu). Üyelik/ödeme akışı doğrudan doğrulanamadı.

**Örnek Doblo ECU/HW/SW metadata kanıtı (indeksli mod-files sayfalarından):**

| İndeksli Fiat Doblo başlığı / satırı | Motor | ECU | HW | SW | Ek kanıt / not |
| :--- | :--- | :--- | :--- | :--- | :--- |
| Doblo 1.6 Multijet 105hp 2011 Manual (5 gear) / liste satırı "1.6 Multijet" | 1.6 M-JTD | Bosch EDC16C39 | `0281018720` | `1037524791` | Detay sayfası indekste; "Original 528,10 Kb"; `.../fiat/doblo/bosch-edc16c39-7345/0281018720/` |
| Doblo "1.6 M-JTD" liste satırı | 1.6 M-JTD | Bosch EDC16C39 | `0281017786` | — | İndeksli liste satırı (SW snippet'te yok) |
| Doblo "1.3 M-JTD" liste satırı | 1.3 M-JTD | Marelli MJD 8F3.D4 | `MJ8F3HW2FP` | `304BD412` | İndeksli liste satırı; `.../fiat/doblo/-marelli-mjd_8f3_d4-19712/MJ8F3HW2FP/` |
| Doblo "1.3 JTD" liste satırı | 1.3 JTD | Marelli MJD6F3 | `MJD6F3HW04P` | `3646D692` (snippet: `3646D692 0092`) | İndeksli liste satırı; SW snippet'i boşluklu/ek alanlı |
| Doblo 1.3 JTD 75hp 2009 Manual (5 gear) | 1.3 JTD 75hp | Marelli MJD6F3 | `1843352` | `456D471` | Detay sayfası indekste; "Original 252,43 Kb"; `.../fiat/doblo/-marelli-mjd6f3-5642/1843352` |
| Doblo 1.3 M-JTD 90hp 2013 | 1.3 M-JTD 90hp | MM MJD8F3 | `mjd8f3hw1fp` | `1941D320` | Detay sayfası indekste; "Original 636,33 Kb"; `.../fiat/doblo/mm-mjd8f3-2807/mjd8f3hw1fp` |
| Doblo 2.0 M-JTD 135hp 2015 Manual (5 gear) | 2.0 M-JTD | Bosch EDC17C49 | `0281030835` | `1037552794` | Detay sayfası indekste; diğer kataloglar aynı HW/SW'yi 1.9/2.0 135hp olarak da etiketliyor; `.../fiat/doblo/bosch-edc17c49-3965/0281030835/` |
| Doblo "1.3 JTD" liste satırı (MJD6F3 IWA) | 1.3 JTD | Marelli MJD6F3 IWA | `51826701` | `MJD6F3HW03R` | İndeksli mod-files liste satırı (`/original-file/cars/Fiat/Doblo/_/_/1/`); diğer kataloglar `MJD6F3HW03R`'yi HW, `51826701`'i SW/upgrade olarak etiketliyor — sütun anlamı canlı sayfada doğrulanamadı |

- **İndeksli ECU aileleri (Doblo 1.3 M-JTD 90hp 2010–2015 tuning kataloğu snippet'i):** `MM MJD8F3`, `MARELLI MJD8`, `MARELLI 6F3.D1`, `MARELLI MJD 8F3.D4`, `MARELLI MJD6F3`, `MARELLI MJD9DFHW000`, `MARELLI 6F3`, `MARELLI MJ8DF`. Bu satırlar yalnız kimlik/uyumluluk metadata'sıdır; dosya içeriği değildir.
- **İçerik türü:** Orijinal ECU firmware/tuning dump'ları (flash/yazma alanı; ör. detay sayfalarında `KessV2`, `KTAG` okuma etiketleri görülüyor). Bunlar teşhis DID/DTC/CAN tanımı değil, ECU yazılım imajlarıdır.

**5 filtre değerlendirmesi:**

1. **Gerçek veri/parser:** Yalnız herkese açık metadata listesi/başlıkları indekste var; dosyalar ECU firmware/tuning dump'larıdır ve public API/parser yoktur. Salt-okunur teşhis için DID/DTC/CAN verisi sağlamaz.
2. **Lisans uyumu:** Lisans/şartlar sayfasına doğrudan erişilemiyor (403); dosya lisansı ve yeniden dağıtım hakları **belirsiz** (OEM firmware/tuning atölyesi içeriği). GPL-3.0 projeye veya `data/` altına alınamaz.
3. **Mükerrerlik / boşluk:** Yerel `data/` envanterinde yok; ancak salt-okunur teşhis boşluğunu dolduran bir kaynak değil. Yalnız Doblo ECU/HW/SW kimlik metadata'sı manuel çapraz kontrol için not edilebilir.
4. **Salt-okunur uygunluk:** **Hayır.** İçerik ECU firmware/flash alanına ait; proje politikası yazma/flash ve `0x10 0x02` programlama yollarını yasaklıyor. Metadata okumak bile login/ücretli kredi gerektiriyor.
5. **Entegrasyon maliyeti:** **Yüksek.** Cloudflare 403 challenge, login/registration + ücretli kredi (€ paketleri), belirsiz veri lisansı, API/parser yokluğu ve kapsam dışı firmware alanı.

- **Karar:** `RED` — **P2 (entegre edilmez; yalnız manuel referans notu)**. Otomatik kazıma/indirme/hasat yapılmaz; Cloudflare/login/paywall bypass denenmedi; hiçbir dosya indirilmedi. Yalnız lisanslı hesapla ve hukuki inceleme sonrası manuel metadata referansı olarak kullanılabilir; repo'ya/`data/` altına alınmaz, `vehicle_verified: false` kalır.

---

## 7. Kullanıcı Onaylı Kişisel / Ticari-Dışı Lokal Kullanım Geçersiz Kılma Notu (WP18, 2026-12-25)

Yukarıdaki GPL-3.0 dağıtım uyumluluğu kararları (`RED` / `ŞARTLI KABUL`) **aynen korunur**; ancak kullanıcı kişisel/ticari-dışı kullanım için aşağıdaki 3 kaynağın **yalnız gitignored `data/` altında lokal runtime verisi veya harici CLI köprüsü** olarak (upstream kod/veri asla git'e commit edilmeden, salt-okunur ve `vehicle_verified: false` etiketiyle) WP18'de bağlanmasını onaylamıştır ([`docs/WP18_PARALLEL_PLAN.md`](WP18_PARALLEL_PLAN.md)):

- **#5 `TUMFTM/electric-vehicle-uds-dataset` (`CC BY-NC 4.0`):** Yalnız hafif `value_overview.csv` + `data/json/charging_*.json` metadata'sı gitignored `data/ev/tumftm-ev-uds-dataset/` altına seçmeli indirilir (Git LFS `.parquet` hariç); `license:"CC-BY-NC-4.0"`.
- **#9 `emdzej/ediabasx` (`PolyForm Noncommercial 1.0.0`):** Kod kopyalanmaz; yalnızca kullanıcının lokal `ediabasx job <file.prg> <JOB> --json` çıktısını salt-okunur tüketen harici köprü eklenir.
- **#34 `AyemKaan/suzuki-passthru-pro` (`Proprietary`):** Zaten yerelde bulunan `data/stellantis/fiat_tr/suzuki-passthru-pro/` içindeki `suzuki_{models,identity,live,dtc,computed}.generated.h` dosyalarından yalnız salt-okunur katalog JSON'u gitignored `data/stellantis/suzuki-local-parsed/` altına çıkarılır (C++ kodu ve yazma/IMA/active_tests/immobilizer hariç); `license:"proprietary-local-only"`.
- **`mod-files.com` (§6.1):** `RED` olarak kalır (Cloudflare 403 / paywall / ECU flash dump'ı — bypass veya kazıma yapılmaz).
