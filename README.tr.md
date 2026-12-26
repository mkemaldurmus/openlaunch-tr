# OpenLaunch-TR (Türkçe)

**Çok markalı araçlar için açık, std-first Rust diyagnostik platformu — önce simülatör, güvenlik kontrollü, Launch X-431 PAD9 LINK özellik setine yaklaşmayı hedefliyor.** Core, kontrollü ve kilitli yüksek etkili crate'ler kullanır (`rusqlite`, `serialport`, `aes`/`cmac`/`sha2`, dev `proptest`).

> Kişisel, ticari olmayan proje. Simülatör, protokoller ve veri importer'ları geniş ve testli; gerçek araç donanım doğrulaması henüz bekliyor. Bu README rehber turu: şu an ne var, hangi araçlar kapsanıyor, nasıl tasarlandı ve nereye gidiyor.

**Türkçe** · [English](README.md) · [Tam özellik referansı](docs/README_DETAILED.md) · [Yaşayan plan](PLAN.md) · [Araç kapsama listesi](VEHICLE_COVERAGE.md)

---

## 1. Şu anki durum — tek bakışta

> Görsel özet; resmi skor değil. Resmi takip: [PLAN.md](PLAN.md) · araç başına yüzdeler: [VEHICLE_COVERAGE.md](VEHICLE_COVERAGE.md).

```text
Simülatörde çekirdek teşhis       ████████████████████░  ✅ geniş — 10 marka paketi, UDS/KWP/OBD
Protokoller & taşımalar          ██████████████████░░░  ✅ kod + sim/fake-ELM/fake-DLL testli
                                                          🔴 gerçek araç/adaptör koşusu bekliyor
Atölye fonksiyonları & aktüatör   █████████████████░░░░  ✅ 21 rehberli + 10 aktüatör + akü testi
Veri import & analiz              ██████████████████░░░  ✅ ddt4all/OBDb/OBDex/ODX/.lbl/.x431/DBC
CLI · REPL · Web GUI · MCP        ████████████████░░░░░  ✅ web GUI + canlı grafik + salt-okunur MCP
OEM araç/model derinliği          ██████████████░░░░░░░░  🟡 Renault/Dacia Tier A 23/23 sim doğrulandı;
                                                          VW 36, Stellantis 50, GM 30, Hyundai/Kia 37, Toyota/Lexus 28, Mercedes/Smart 22, BMW/MINI 28, Honda/Acura 26, Mitsubishi 18, Nissan/Infiniti 47, Lada 19,
                                                          global 49, rising 46, EV 11, Ford/Mazda 22; sıradaki: ECU/ODX derin veri
Gerçek donanım doğrulaması        ░░░░░░░░░░░░░░░░░░░░░  🔴 henüz gerçek araç/ELM/J2534/KKL yok
Native tablet/masaüstü UI         ░░░░░░░░░░░░░░░░░░░░░  ⬜ ertelendi — şu an web GUI ön planda
```

**Şu an kanıtlanmış:** bellek-içi simülatör, sentetik fixture'lar, fake ELM/J2534 taşımaları ve çevrimdışı testlerle çalışan her şey.
**Henüz kanıtlanmamış:** gerçek araçlar, gerçek ELM327/STN adaptörleri, gerçek J2534 DLL'leri, gerçek KKL seri K-line ve native UI.

---

## 2. Hızlı başlangıç (donanım gerekmez)

Gereken: Rust araç zinciri, Linux veya Windows. Core kontrollü ve kilitli crate'ler kullanır (`rusqlite`, `serialport`, `aes`/`cmac`/`sha2`, dev-only `proptest`); `Cargo.lock` commit'lidir ve bağımlılıklar cache'teyken `--offline --locked` çalışır.

```sh
cargo build --workspace --release --offline --locked

export PATH="$HOME/.cargo/bin:$PATH"
./target/release/openlaunch-cli brands
./target/release/openlaunch-cli health renault
./target/release/openlaunch-cli read-dtc renault 0
./target/release/openlaunch-cli obd-live renault 0C,05,42 3
./target/release/openlaunch-cli dtc-code P0301
./target/release/openlaunch-cli automotive9 data/automotive9 P1172 Fiat
./target/release/openlaunch-cli oem-stats data/ddt4all
./target/release/openlaunch-cli oem-search data/ddt4all dpf --kind request --limit 5
./target/release/openlaunch-cli oem-vehicle data/ddt4all X52 10
./target/release/openlaunch-cli brands --oem-dir data/ddt4all
./target/release/openlaunch-cli oem-renault data/ddt4all all data/renault   # Tier A sim doğrulama + harici veri özeti
./target/release/openlaunch-cli oem-vag data/vag                           # VW Grubu katalog + .lbl/DBC tarama
./target/release/openlaunch-cli oem-ford data/ford                         # Ford/Mazda katalog + DBC/OBDb/Caruspex/DTC tarama
./target/release/openlaunch-cli oem-stellantis data/stellantis             # Fiat/Stellantis 50 model katalog + tarama
./target/release/openlaunch-cli oem-gm data/gm                             # GM/Opel 30 model katalog + tarama
./target/release/openlaunch-cli oem-hyundai data/hyundai                   # Hyundai/Kia/Genesis 37 model katalog + tarama
./target/release/openlaunch-cli oem-toyota data/toyota                     # Toyota/Lexus/Daihatsu 28 model katalog + tarama
./target/release/openlaunch-cli oem-mercedes data/ddt4all all data/mercedes # Mercedes/Smart/Maybach 22 model katalog + sim doğrulama
./target/release/openlaunch-cli oem-bmw data/bmw                     # BMW/MINI/Rolls-Royce 28 model katalog + tarama
./target/release/openlaunch-cli oem-honda data/honda                 # Honda/Acura 26 model katalog + tarama
./target/release/openlaunch-cli oem-mitsubishi data/mitsubishi       # Mitsubishi 18 model katalog + tarama
./target/release/openlaunch-cli oem-nissan data/ddt4all all data/nissan # Nissan/Infiniti/Datsun 47 model katalog + 22 proje sim doğrulama
./target/release/openlaunch-cli oem-lada data/ddt4all all data/lada       # Lada/VAZ 19 model katalog + 5 proje sim doğrulama
./target/release/openlaunch-cli oem-global data/global                     # Global yerleşik markalar (Subaru/Suzuki/Volvo/Polestar/JLR/Tesla) 49 model katalog
./target/release/openlaunch-cli oem-rising data/rising                     # Yükselen markalar (BYD/MG/Chery/Geely/GWM/Hongqi/Rivian) 46 model katalog
./target/release/openlaunch-cli oem-ev data/ev                             # EV özel (Tata Nexon EV / Renault Zoe / Nissan Leaf) 11 model katalog + batarya sinyalleri
./target/release/openlaunch-cli auto --no-session-log                                      # WP13 markasız Auto-VIN: 11/29-bit 500k -> 250k/K-Line + WMI/VDS/ECU listesi
./target/release/openlaunch-cli --mode real --session-dir sessions read-vin renault 0       # WP13 gerçek mod kara kutu -> sessions/<tarih>_<vin>.jsonl + .candump
./target/release/openlaunch-cli clear-dtc renault 0 --allow-clear-dtc --backup-dir backups  # RealClearDtc: silmeden önce zorunlu JSON yedek, yalnız DTC silme
./target/release/openlaunch-cli write-did renault 0 F199 00112233445566778899AABBCCDDEEFF --allow-write --backup-dir backups  # RealWrite: backup guard + >=11.8V ve 0 RPM KOEO
./target/release/openlaunch-cli web 127.0.0.1:8080   # tarayıcı: http://127.0.0.1:8080/
./target/release/openlaunch-cli --version                                                  # WP15 sürüm
./target/release/openlaunch-cli status                                                     # salt-okunur ortam/veri/db/port öz-kontrol
./target/release/openlaunch-cli sessions list                                              # kullanıcıya özel session logları (0700/0600)
./target/release/openlaunch-cli identify renault --ecu-dir data/ddt4all                    # özyinelemeli ddt4all/PSA ECU indeksi (WP17)
./target/release/openlaunch-cli search P0100 --brand bmw --kind dtc --limit 5               # WP18-B tek kaynaklı birleşik arama (tüm lokal korpuslar)
./target/release/openlaunch-cli data-status                                                 # dataset_ledger 240/240 + 2 ms bayat-veri kontrolü
./target/release/openlaunch-cli data-sync --strict                                          # SQLite + dataset_ledger yeniden üret (tools/sync_data.py)
./target/release/openlaunch-cli health fiat --auto9 data/automotive9                       # yerel DTC birleştirme + çözümleyici zengin sağlık JSON/HTML
python3 tools/import_psa_re.py                                                            # PSA-RE YAML -> gitignored data/ JSON (Apache-2.0)
python3 tools/import_psa_re_buses.py                                                      # PSA-RE buses/topology YAML -> gitignored data/ JSON (Apache-2.0)
python3 tools/data_inventory.py --selftest                                                 # salt-okunur data/ envanter öz-testi
python3 tools/data_inventory.py --strict                                                   # tam etiket defteri taraması (0 skipped / 0 unaccounted; ~1 dk)
python3 tools/bench_check.py selftest                                                      # WP16 bench koşum self-test (donanım hâlâ BLOCKED)
./target/release/openlaunch-slice                                                          # WP16 Clio IV X98 EMS3140 simülasyon dilimi (vehicle_verified:false)
python3 tools/manuals_fetch.py                                                             # kamuya açık resmi TR kullanım kılavuzları -> gitignored data/ (referans)
python3 tools/ocr_schematics.py                                                            # yerel görüntü-tabanlı teşhis şemalarını OCR ile data/'ya çıkar
./target/release/openlaunch-cli manuals-kb data/staged/manuals_pipeline turkey-public Togg  # kamu TR kılavuz dizini/filtresi
./target/release/openlaunch-cli caruspex data summary                                       # Caruspex ECU CSV kataloğu (65 dosya)
./target/release/openlaunch-cli caruspex-tools data summary                                # Caruspex scopes/unconfirmed/variants CSV tabloları
./target/release/openlaunch-cli psa-re data/stellantis/psa-re-parsed summary               # PSA-RE ECU metadata (486 ECU)
./target/release/openlaunch-cli psa-re-diag data/stellantis/psa-re-parsed summary          # PSA-RE DID/LID/routine/ioctl kataloğu (20.513 kayıt)
./target/release/openlaunch-cli psa-re-buses data/stellantis/psa-re-parsed summary         # PSA-RE bus/topoloji kataloğu (2.943 frame / 675 node)
python3 tools/fetch_subaru_dit.py                                                          # seçmeli GPL-3.0 Subaru DIT logger/CAN import -> data/global/subaru-dit-defs
./target/release/openlaunch-cli subaru-dit data summary                                    # Subaru DIT logger/DBC özeti (5 profil, 1.216 DTC, 3 DBC)
./target/release/openlaunch-cli odx-vehicle data/vag/odx/VI_VW36X_001001.odx               # ODX VEHICLE-INFO-SPEC parser (bileşen/pin/logical link)
python3 tools/sync_data.py --strict && python3 tools/test_unified_sqlite.py                # WP18-B birleşik SQLite/FTS5 (1.17 GiB, 965.827 satır, 240/240 ledger, 307 kontrol)
data/test_tools/.venv/bin/python tools/run_cross_tests.py                                 # WP11 bağımsız çapraz pipeline (80 PASS / 0 FAIL / 7 SKIP, J2534 mock C dahil)
```

Başlatıcı (terminal kapanmaz):

```sh
./openlaunch.sh          # web GUI
./openlaunch.sh brands   # herhangi bir CLI komutu
```

Testler (çevrimdışı):

```sh
cargo test --workspace --offline --locked
```

---

## 3. Hangi araçları kapsıyoruz?

Üç katman var — simülatör marka paketleri (tüm yığını test etmek için) ile içe aktarılan OEM araç verisini (gerçek içerik derinliği) karıştırmayalım.

### 3.1 Dahili simülatör marka paketleri — 10 marka × 8–9 ECU (bugün çalışıyor)

| Marka paketi | ECU | Örnek model aileleri* | Simüle edilen |
| :--- | :---: | :--- | :--- |
| **Renault / Dacia** | 9 | Clio, Megane, Captur, Kadjar, Duster, Logan/Sandero | motor, ABS, body/UCH, şanzıman, SRS, kadran, EPS, HVAC, park |
| **Fiat / Stellantis** | 9 | Egea/Tipo, Panda, 500, Doblo, Alfa Giulietta | motor, ABS, BCM, şanzıman, SRS, kadran, EPS, HVAC, park |
| **Ford** | 9 | Focus, Fiesta, Kuga, Puma, Transit | PCM, ABS, BCM, şanzıman, SRS, kadran, EPS, HVAC, park |
| **VAG (VW/Audi/Seat/Skoda)** | 8 | Golf, Passat, Polo, Octavia, A3, Leon | motor, şanzıman, ABS, SRS, kadran, EPS, HVAC, park |
| **Hyundai** | 9 | i20, i30, Tucson, Santa Fe, Kona | motor, ABS, body, şanzıman, SRS, kadran, EPS, HVAC, park |
| **Kia** | 9 | Ceed, Sportage, Sorento, Stonic | motor, ABS, body, şanzıman, SRS, kadran, EPS, HVAC, park |
| **Toyota** | 9 | Corolla, Yaris, C-HR, RAV4 | motor, ABS, body, şanzıman, SRS, kadran, EPS, HVAC, park |
| **Opel** | 9 | Astra, Corsa, Insignia, Mokka | motor, ABS, body, şanzıman, SRS, kadran, EPS, HVAC, park |
| **BMW / MINI** | 9 | 3/5 Serisi, X1/X3, MINI | DME, DSC, CAS, EGS, SRS, KOMBI, EPS, HVAC, PDC |
| **Mercedes-Benz** | 9 | A/C/E/S sınıfı, GLC/GLE, Sprinter/Vito | ME, ESP, SAM, şanzıman, SRS, kadran, EPS, HVAC, park |

\* Model adları ilgili pazar segmentini temsil eder; paketler oturum/güvenlik kapılı, yazılabilir DID `F199`, simüle rutinler ve canlı sinyalli jenerik 8–9 ECU topolojileridir. Henüz modele özel OEM veritabanı değillerdir.

### 3.2 İçe aktarılmış OEM araç projeleri — lokal ddt4all verisinde 179 gerçek araç

Lokal `data/ddt4all/` veritabanı (5.674 ECU tanım JSON'u, ~4,14 milyon request, 58.733 kimlik kaydı) şunları içeriyor:

| Grup | Model | ECU dosya eşleşmesi* | Ortalama tamamlanma** |
| :--- | ---: | ---: | ---: |
| **Renault Grubu** (Renault, Alpine, RSM, Mobilize) | 132 | 121/132 | 92.1% |
| **Dacia** | 17 | 14/17 | 88.8% |
| **Nissan** | 20 | 20/20 | 85.0% |
| **Mercedes-Benz / Daimler / Smart** | 6 | 6/6 | 95.0% |
| **Lada** | 4 | 4/4 | 85.0% |
| **Toplam gerçek araç** | **179** | **165/179 (92.2%)** | **90.9%** |

\* `db.json` proje manifesti (5.673 ECU dosyası → proje kodları) + dosya adı token yedeği (`X79PH2` → `X79`; `X82PH3`→`x82` faz yedeği). \** Rubrik: envanter+topoloji 20 · ECU dosyası 25 · marka paketi 10 · OEM katalog/arama 15 (WP3 bitti) · OEM DTC resolver 15 (WP2 bitti) · guided/sim testi 10 (bağlı ECU dosyaları, WP3) · gerçek araç doğrulaması 5 (tüm modellerde %0 → donanımsız üst sınır %95).

**WP3 OEM motoru (bitti):** `oem-stats data/ddt4all` 185 proje anahtarı (179 gerçek + 5 eğitim + `All`), **5.673 ECU dosyası** (3,69 GB, 0 atlandı) + **`db.json` manifesti (5.673 kayıt)**, 4.137.982 request, 9.953.323 data tanımı, 93.892 rutin, 58.733 autoidents dizinler; **165/179 aracı** ECU dosyalarına bağlar (Renault Grubu 121, Dacia 14, Nissan 20, Daimler 6, Lada 4; kalan 14 yeni/EV proje) ve bağlı ECU'ların guided OEM rutinlerini çıkarır. Cache: 7,5 MB `.oem-index.cache.json` (ilk kurulum ~33 s, cache'li komutlar ~1,1 s; `--no-oem-cache` / MCP asla yazmaz). `brands --oem-dir`, `identify --oem-dir` (parça numarası/auto-ident eşleşmesi), `health --oem-dir` (JSON + HTML OEM bölümü) ile `oem-search`/`oem-vehicle` CLI, web API ve salt-okunur MCP'ye bağlı.

Ayrıca 5 eğitim/test projesi (`Contrôle`, `DDT-Training`) var. Proje kodları, CAN/DoIP ID sayıları, yıllar, Tier ve sonraki adımlarla araç araç liste: **[VEHICLE_COVERAGE.md](VEHICLE_COVERAGE.md)**.

**WP4 marka derinliği (2026-12-24 itibarıyla):**
- **Renault / Dacia / Alpine / RSM / Mobilize (öncelik #1):** `oem-renault data/ddt4all all data/renault` **23/23 Tier A model ailesini içe aktarılmış ECU simülatöründe doğrular** (her modelde bir canlı `0x22` okuma + bir `0x31` rutini, `ImportedTransport`); 149 proje 78 model girdisine eşlendi (23 Tier A + 55 Tier B, 135/149 ECU dosyasına bağlı). Lokal harici veri (`data/renault/`, ~1,0 MB): OBDb 6 repo (ZOE 215 komut/367 sinyal/190 converted; Clio 746/1.238/655; Megane E-Tech 22/34/12; Kadjar 1/1/1), CanZE 4 araç (82 ECU, 1.065 alan, 3.456 DTC; `oem-renault dtc <kod>`), Caruspex 4 CSV (MIT/CC BY-SA notlu). Kalanlar: 14 yeni/EV proje (`BLOCKED-USER-SEARCH`) ve Renault/Dacia ICE OEM DTC sözlükleri — **[docs/gaps_renault.md](docs/gaps_renault.md)**.
- **Volkswagen Grubu (öncelik #2):** `oem-vag data/vag` **36 model ailesi** (28 Tier A + 8 Tier B, 6 marka), **521 VCDS `.lbl`** (521 parse, 7.990 blok), **7 DBC** (618 mesaj / 7.274 sinyal), 6 Caruspex dosyası ve 3 VW DTC kaynağı tarar; Automotive-9 `Volkswagen` **9.137 DTC** lookup bağlı (`oem-vag data/vag dtc P0301 data/automotive9`). Ortak parser'lar iyileştirildi: `dbc.rs` `BO_TX_BU_`/`SG_MUL_VAL_` atlar, `lbl.rs` CP1252 etiketleri lossy okur. ECU JSON/ODX/PDX tanımları hâlâ yok (`BLOCKED-USER-SEARCH`) — **[docs/gaps_vag.md](docs/gaps_vag.md)**.
- **Fiat / Stellantis (öncelik #3):** `oem-stellantis data/stellantis` **50 model ailesi** (30 Tier A + 20 Tier B; 13 marka: Fiat, Alfa Romeo, Lancia, Jeep, Chrysler, Dodge, RAM, Maserati, Peugeot, Citroën, DS, Opel, Vauxhall), **9 DBC** (273 mesaj / 1.200 sinyal), **111 OBDb repo** (16.774 komut / 28.581 sinyal), 12 Caruspex dosyası ve 37 DTC JSON kaynağı (PyPSADiag PSA DTC/ECU dışa aktarımları, Pacifica, Esco e-CMP dahil) tarar; Automotive-9 `Fiat` 246 / `AlfaRomeo` 29 / `Chrysler` 665 / `GM` (Opel) 5.323 DTC lookup bağlı (`oem-stellantis data/stellantis dtc P1172 data/automotive9` → 4 üretici); lokal veri 555 dosya / 14,4 MiB; PSA seed-key tablosu çekirdekte hazır; **PyPSADiag PSA ECU JSON parser bağlandı**: `oem-stellantis data/stellantis psa-ecu` → 53 parse (destek tablosu DTCFailureType dahil 54 JSON), 1.073 zone, 3.687 alan, 81 geçerli anahtar, protokoller uds 43 / kwp_hab 9 / kwp_is 1. Ddt4all ECU JSON/ODX/PDX yok → `BLOCKED-USER-SEARCH` — **[docs/gaps_stellantis.md](docs/gaps_stellantis.md)**.
- **EV özel (öncelik #14: Tata Nexon EV, Renault Zoe, Nissan Leaf):** `oem-ev data/ev` **11 model ailesi** (5 Tier A + 6 Tier B; Tata 4, Renault 3, Nissan 4: Nexon EV, Nexon EV Max, Tiago EV, Punch EV; Zoe Ph1/Ph2/E-Tech; Leaf ZE0/ZE1/40 kWh/62 kWh), **6 DBC** (181 mesaj / 1.147 sinyal), **3 OBDb signalset** (345 komut / 676 sinyal, **428 batarya/SOH sinyali**), 14 Caruspex dosyası, **2 PID CSV** (29 satır) ve 8 DTC JSON kaynağı — **lokal veri 90 dosya / 2,83 MiB** tarar; lokal `data/obdb/nissan-leaf.json` OBDb Nissan-Leaf ile eşleşir (130 komut / 309 sinyal; 149 batarya anahtar kelimeli sinyal). Automotive-9 `Nissan` **3.409 DTC** lookup bağlı (`oem-ev data/ev dtc P0300 data/automotive9` → Nissan "Random/Multiple Cylinder Misfire Detected"; Tata/Renault yok). ECU JSON/ODX yok → `BLOCKED-USER-SEARCH` — **[docs/gaps_ev.md](docs/gaps_ev.md)**.
- **Yükselen markalar (öncelik #15b: BYD, MG, Chery, Geely, GWM, Hongqi, Rivian):** `oem-rising data/rising` **46 model ailesi** (26 Tier A + 20 Tier B; BYD 8, MG 7, Chery 8, Geely 7, GWM 7, Hongqi 5, Rivian 4), **7 DBC** (163 mesaj / 1.064 sinyal; 7/7 parse), **34 OBDb repo** (1.674 komut / 2.596 sinyal), 18 Caruspex dosyası ve 2 DTC JSON kaynağı (Battery-Emulator BYD 934 + MG 150 kayıt) — **lokal veri 198 dosya / 2,77 MiB** tarar; Automotive-9'da bu markalar için sözlük yok (`oem-rising ... dtc` sözlük eklenene kadar 0 döner; `rising_dtc_lookup` bağlı). ECU JSON/ODX/PDX yok → `BLOCKED-USER-SEARCH` — **[docs/gaps_rising.md](docs/gaps_rising.md)**.
- **Global yerleşik markalar (öncelik #15a: Subaru, Suzuki, Volvo/Polestar, Land Rover/Jaguar, Tesla):** `oem-global data/global` **49 model ailesi** (37 Tier A + 12 Tier B; Subaru 10, Suzuki 10, Volvo 8, Polestar 3, Land Rover 8, Jaguar 5, Tesla 5), **25 DBC** (1.672 mesaj / 37.603 sinyal; 25/25 parse), **72 OBDb repo** (7.192 komut / 10.540 sinyal), 29 Caruspex dosyası ve 10 DTC JSON kaynağı — **lokal veri 372 dosya / 9,53 MiB** tarar; Automotive-9'da bu markalar için sözlük yok (`oem-global ... dtc` sözlük eklenene kadar 0 döner; `global_dtc_lookup` bağlı). ECU JSON/ODX/PDX yok → `BLOCKED-USER-SEARCH` — **[docs/gaps_global.md](docs/gaps_global.md)**.
- **Lada / VAZ (öncelik #13):** `oem-lada data/ddt4all all data/lada` **19 model ailesi** (10 Tier A + 9 Tier B), **5/5 ddt4all projesi bağlı** (299 atama / 208 tekil ECU dosyası) ve **4/5 bağlı model imported-ECU simülatöründe doğrulandı** (Vesta XGF, BM Lada XGA, XJN, XJO; Largus RF90 yalnız 2 CAN ağ dosyası); harici veri (`data/lada/`, 0,23 MiB / 8 dosya): 2 DTC JSON kaynağı (parhipov Lada + CarLab VAZ türevi 500 tekil kod), 6 diğer dosya. Automotive-9'da Lada/VAZ sözlüğü yok (`oem-lada ... dtc` sözlük eklenene kadar 0 döner; `lada_dtc_lookup` bağlı). Ddt4all dışında ECU JSON/ODX yok → `BLOCKED-USER-SEARCH` — **[docs/gaps_lada.md](docs/gaps_lada.md)**.
- **Nissan / Infiniti / Datsun (öncelik #10):** `oem-nissan data/ddt4all all data/nissan` **47 model ailesi** (15 Tier A + 32 Tier B; Nissan 37, Infiniti 7, Datsun 3), **22 ddt4all projesi** eşlendi (20 bağlı model, 1.208 tekil ECU dosyası / 1.986 atama) ve **18/20 bağlı model imported-ECU simülatöründe doğrulandı** (Tier A 6/7 bağlı doğrulandı; Primera ve PZ1C kullanılabilir `0x31` rutini olmadığı için başarısız); harici veri (`data/nissan/`, 3,22 MiB / 200 dosya): 4 DBC (45 mesaj / 210 sinyal), 45 OBDb repo (4.896 komut / 7.571 sinyal), 5 Caruspex, 7 DTC JSON kaynağı + Shindan notları; Automotive-9 `Nissan` **3.409 DTC** lookup bağlı (`oem-nissan data/ddt4all dtc B1200 data/automotive9` → Nissan "Climate Control Pushbutton Circuit Failure"). ECU JSON/ODX/PDX yok → `BLOCKED-USER-SEARCH` — **[docs/gaps_nissan.md](docs/gaps_nissan.md)**.
- **Mitsubishi (öncelik #12):** `oem-mitsubishi data/mitsubishi` **18 model ailesi** (11 Tier A + 7 Tier B), **5 DBC** (120 mesaj / 454 sinyal; 5/5 parse), **15 OBDb repo** (898 komut / 2.420 sinyal), 5 Caruspex dosyası ve 2 DTC JSON kaynağı — **lokal veri 175 dosya / 1,78 MiB** tarar; Automotive-9 `Mitsubishi` **3.998 DTC** lookup bağlı (`oem-mitsubishi data/mitsubishi dtc B1000 data/automotive9` → Mitsubishi "Inside temp.sensor performance"). i-MiEV topluluk DBC/PID verileri referans olarak eklendi. ECU JSON/ODX/PDX yok → `BLOCKED-USER-SEARCH` — **[docs/gaps_mitsubishi.md](docs/gaps_mitsubishi.md)**.
- **Honda / Acura (öncelik #11):** `oem-honda data/honda` **26 model ailesi** (12 Tier A + 14 Tier B; Honda 20 [8 A + 12 B], Acura 6 [4 A + 2 B]), **32 DBC** (119 mesaj / 684 sinyal; 32/32 parse, 24 dolu), **40 OBDb repo** (2.679 komut / 5.822 sinyal), 8 Caruspex dosyası ve 4 DTC JSON kaynağı — **lokal veri 217 dosya / 3,16 MiB** tarar; Automotive-9 `Honda` **365 normalize DTC** lookup bağlı (`oem-honda data/honda dtc P1253 data/automotive9` → Honda "VTEC System Circuit Fault"; ayrı Acura sözlüğü yok). ECU JSON/ODX/PDX yok → `BLOCKED-USER-SEARCH` — **[docs/gaps_honda.md](docs/gaps_honda.md)**.
- **BMW / MINI / Rolls-Royce (öncelik #9):** `oem-bmw data/bmw` **28 model ailesi** (15 Tier A + 13 Tier B; BMW 19, MINI 5, Rolls-Royce 4), **1 DBC** (326 mesaj / 165 sinyal), **58 OBDb repo** (18.144 komut / 24.626 sinyal), 8 Caruspex dosyası ve 8 DTC JSON kaynağı — **lokal veri 274 dosya / 10,89 MiB** tarar; Automotive-9 `BMW` **4.781 DTC** lookup bağlı (`oem-bmw data/bmw dtc P0301 data/automotive9` → BMW "Cylinder 1 Misfire Detected"); ediabaslib/DTC JSON adayları sözlüklere bağlanmadı. ECU JSON/ODX/PDX yok → `BLOCKED-USER-SEARCH` — **[docs/gaps_bmw.md](docs/gaps_bmw.md)**.
- **Mercedes-Benz / Smart / Maybach (öncelik #8):** `oem-mercedes data/ddt4all all data/mercedes` **22 model ailesi** (11 Tier A + 11 Tier B; mercedes-benz 19, smart 1, maybach 2), **6/6 ddt4all projesi bağlı** (737 atama / 724 tekil ECU dosyası) ve **5/5 bağlı model imported-ECU simülatöründe doğrulandı** (A-Class W176, C-Class W205, Citan/Citan II VS10+VS11, Smart 453 EDISON, X60B/Andrew); ddt4all fixture'ı olmayan 7 Tier A aile gap olarak listelenir. Harici veri (`data/mercedes/`, 1,64 MiB / 221 dosya): 1 DBC (16 mesaj / 97 sinyal), 48 OBDb repo (699 komut / 1.461 sinyal), 3 Caruspex dosyası, 4 DTC JSON kaynağı + openStar/MBLink/W246/Sprinter notları. Automotive-9'da Mercedes/Smart/Maybach sözlüğü yok (`oem-mercedes ... dtc` sözlük eklenene kadar 0 döner; `mercedes_dtc_lookup` bağlı). ECU JSON/ODX/PDX yok → `BLOCKED-USER-SEARCH` — **[docs/gaps_mercedes.md](docs/gaps_mercedes.md)**.
- **Toyota / Lexus / Daihatsu (öncelik #7):** `oem-toyota data/toyota` **28 model ailesi** (14 Tier A + 14 Tier B; Toyota 16, Lexus 9, Daihatsu 3), **13 DBC** (368 mesaj / 2.447 sinyal), **92 OBDb repo** (17.289 komut / 43.356 sinyal), 10 Caruspex dosyası, 5 DTC JSON kaynağı (ek olarak JSON olmayan Prius/RAV4 PID CSV'leri ve DTC TSV/TXT) — **lokal veri 454 dosya / 13,95 MiB** tarar; Automotive-9'da Toyota/Lexus/Daihatsu sözlüğü yok (`oem-toyota ... dtc` sözlük eklenene kadar 0 döner; `toyota_dtc_lookup` bağlı). ECU JSON/ODX/PDX yok → `BLOCKED-USER-SEARCH` — **[docs/gaps_toyota.md](docs/gaps_toyota.md)**.
- **Hyundai / Kia / Genesis (öncelik #6):** `oem-hyundai data/hyundai` **37 model ailesi** (22 Tier A + 15 Tier B; Hyundai 16, Kia 13, Genesis 8), **15 DBC** (856 mesaj / 6.427 sinyal), **72 OBDb repo** (5.392 komut / 33.420 sinyal), 15 Caruspex dosyası, 6 DTC JSON kaynağı ve 60+ topluluk PID CSV'si (JejuSoul HKMC-EV, Elantra CN7, IONIQ 5 Torque, Kia e-Niro/EV) — **lokal veri 415 dosya / 10,37 MiB** tarar; Automotive-9'da Hyundai/Kia/Genesis sözlüğü yok (`oem-hyundai ... dtc` sözlük eklenene kadar 0 döner; `hyundai_dtc_lookup` bağlı). ECU JSON/ODX/PDX yok → `BLOCKED-USER-SEARCH` — **[docs/gaps_hyundai.md](docs/gaps_hyundai.md)**.
- **GM / Opel (öncelik #5):** `oem-gm data/gm` **30 model ailesi** (11 Tier A + 19 Tier B; Opel, Vauxhall, Chevrolet, Cadillac, GMC, Buick), **12 DBC** (855 mesaj / 6.894 sinyal), **65 OBDb repo** (11.209 komut / 12.919 sinyal), 8 Caruspex dosyası ve 6 DTC JSON kaynağı (6.488 ham kayıt) tarar; Automotive-9 `GM` **5.323 DTC** lookup bağlı (`oem-gm data/gm dtc P1172 data/automotive9`); lokal veri 289 dosya / 6,09 MiB. ECU JSON/ODX/PDX yok → `BLOCKED-USER-SEARCH` — **[docs/gaps_gm.md](docs/gaps_gm.md)**.
- **Ford / Mazda (öncelik #4):** `oem-ford data/ford` **22 model ailesi** (12 Tier A + 10 Tier B: Ford Fiesta/Focus/Mondeo/Kuga/Puma/Transit/Ranger; Mazda 3/6/CX-5/CX-30 + EV Tier B), **11 DBC** (993 mesaj / 7.954 sinyal), **22 OBDb repo** (5.016 komut / 5.477 sinyal), 9 Caruspex dosyası ve 7 DTC JSON kaynağı tarar; Automotive-9 `Ford` **3.315 DTC** lookup bağlı (`oem-ford data/ford dtc P0301 data/automotive9`; Mazda sözlüğü yok). ECU JSON/ODX/PDX yok → `BLOCKED-USER-SEARCH` — **[docs/gaps_ford.md](docs/gaps_ford.md)**.

### 3.3 Yol haritasındaki marka grupları (OEM derinliği — aktif hedef)

`PLAN.md` §10 marka sıralı genişlemeyi tanımlar. `0 model` = lokal ddt4all'da henüz proje yok; kaynaklar `VEHICLE_COVERAGE.md`'de.

| Öncelik | Marka grubu | Bugün | Hedef | İlk kaynak adayları |
| :---: | :--- | ---: | :--- | :--- |
| **1** | Renault / Dacia / Alpine / RSM / Mobilize | 149 ddt4all | ✅ Tier A 23/23 sim doğrulandı; 14 Tier B `BLOCKED-USER-SEARCH` | ddt4all, CanZE, OBDb (6 repo), Caruspex, public Renault CLIP arşivleri |
| **2** | **Volkswagen Grubu** (VW, Audi, Seat, Cupra, Skoda, Porsche, Bentley, Lamborghini) | **36 model kataloğu** (28 Tier A) + 521 `.lbl` + 7 DBC + 9.137 DTC | ECU JSON/ODX/PDX deep search (`BLOCKED-USER-SEARCH`) | VAGDroid/`vag-blocks` `.lbl`, OPEN-Vag (veri yok), PyVCDS, Caruspex, opendbc `volkswagen`, ODX/PDX, Automotive-9 `Volkswagen` |
| 3 | Fiat / Alfa Romeo / Lancia / Jeep / Chrysler / Peugeot / Citroën / DS / Opel / Maserati | **50 model kataloğu** (30 Tier A) + 9 DBC + 111 OBDb + 37 DTC JSON | ECU JSON/ODX/PDX deep search (`BLOCKED-USER-SEARCH`) | Automotive-9 Fiat/Alfa/Chrysler/GM (Opel), opendbc `chrysler`/`psa`, Caruspex, OBDb 111 repo, PSA seedkey |
| 4 | Ford / Mazda | **22 model kataloğu** (12 Tier A) + 11 DBC + 22 OBDb + 7 DTC JSON | ECU JSON/ODX/PDX deep search (`BLOCKED-USER-SEARCH`) | opendbc `ford`/`mazda`, Caruspex, OBDb 22 repo, obd2-core, Automotive-9 Ford |
| 5 | GM (Opel, Chevrolet, Cadillac, GMC, Buick) | **30 model kataloğu** (11 Tier A) + 12 DBC + 65 OBDb + 6 DTC JSON | ECU JSON/ODX/PDX deep search (`BLOCKED-USER-SEARCH`) | Automotive-9 GM, opendbc `gm`/`cadillac`, Caruspex, OBDb 65 repo, obd2-core |
| 6 | Hyundai / Kia / Genesis | **37 model kataloğu** (22 Tier A) + 15 DBC + 72 OBDb + 6 DTC JSON + PID CSV'leri | ECU JSON/ODX/PDX deep search + DTC sözlüğü (`BLOCKED-USER-SEARCH`) | opendbc `hyundai`, Caruspex, OBDb 72 repo, JejuSoul/OBD-PIDs-for-HKMC-EVs, DTC JSON'ları |
| 7 | Toyota / Lexus / Daihatsu | **28 model kataloğu** (14 Tier A) + 13 DBC + 92 OBDb + 5 DTC JSON + Prius PID CSV'leri | ECU JSON/ODX/PDX deep search + DTC sözlüğü (`BLOCKED-USER-SEARCH`) | opendbc `toyota`, Caruspex, OBDb 92 repo, Prius/RAV4 PID CSV'leri, DTC JSON'ları |
| 8 | Mercedes-Benz / Smart / Maybach | **22 model kataloğu** (11 Tier A) + 6 ddt4all projesi (5/5 bağlı model sim doğrulandı) + 1 DBC + 48 OBDb + 4 DTC JSON | ECU JSON/ODX/PDX deep search + DTC sözlüğü (`BLOCKED-USER-SEARCH`) | ddt4all 6 proje, openStar, MBLink, Caruspex, OBDb 48 repo, W246/Sprinter notları |
| 9 | BMW / MINI / Rolls-Royce | **28 model kataloğu** (15 Tier A) + 1 DBC + 58 OBDb + 8 DTC JSON | ECU JSON/ODX/PDX deep search (`BLOCKED-USER-SEARCH`) | Automotive-9 BMW (4.781 DTC), opendbc `bmw_e9x_e8x`, Caruspex, OBDb 58 repo, ediabaslib/DTC JSON'ları |
| 10 | Nissan / Infiniti / Datsun | **47 model kataloğu** (15 Tier A) + 22 ddt4all projesi (18/20 bağlı model sim doğrulandı) + 4 DBC + 45 OBDb + 7 DTC JSON | ECU JSON/ODX/PDX deep search + eksik model fixture'ları (`BLOCKED-USER-SEARCH`) | ddt4all 22 proje, Automotive-9 Nissan (3.409 DTC), opendbc `nissan`, Caruspex, OBDb 45 repo, Shindan notları |
| 11 | Honda / Acura | **26 model kataloğu** (12 Tier A) + 32 DBC + 40 OBDb + 4 DTC JSON | ECU JSON/ODX/PDX deep search (`BLOCKED-USER-SEARCH`) | Automotive-9 Honda (365 normalize DTC), opendbc `honda`, Caruspex, OBDb 40 repo, DTC JSON'ları |
| 12 | Mitsubishi | **18 model kataloğu** (11 Tier A) + 5 DBC + 15 OBDb + 2 DTC JSON | ECU JSON/ODX/PDX deep search (`BLOCKED-USER-SEARCH`) | Automotive-9 Mitsubishi (3.998 DTC), opendbc/Caruspex/OBDb 15 repo, i-MiEV DBC/PID verileri |
| 13 | Lada / VAZ | **19 model kataloğu** (10 Tier A) + 5 ddt4all projesi (4/5 bağlı model sim doğrulandı) + 2 DTC JSON (CarLab 500 kodlu VAZ) | ECU JSON/ODX/PDX deep search + DTC sözlüğü (`BLOCKED-USER-SEARCH`) | ddt4all 5 proje, CarLab/parhipov Lada DTC, public Lada verileri |
| 14 | EV özel (Tata Nexon EV, Renault Zoe, Nissan Leaf) | **11 model kataloğu** (5 Tier A) + 6 DBC + 3 OBDb signalset (428 batarya sinyali) + 2 PID CSV + 8 DTC JSON | ECU JSON/ODX/PDX deep search + Tata/Renault DTC sözlükleri (`BLOCKED-USER-SEARCH`) | NexonEV-ECU-PIDs, OBDb Leaf/Zoe, openleaf, Battery-Emulator, CanZE, Automotive-9 Nissan (3.409 DTC) |
| 15 | Diğer global (Subaru, Suzuki, Volvo/Polestar, JLR, Tesla, BYD, MG, Chery/Geely/GWM/Rivian) | **#15a 49 model kataloğu** (37 Tier A; 25 DBC/72 OBDb/10 DTC JSON) + **#15b 46 model kataloğu** (26 Tier A; 7 DBC/34 OBDb/2 DTC JSON) | ECU JSON/ODX/PDX deep search + DTC sözlükleri (`BLOCKED-USER-SEARCH`) | opendbc, Caruspex, OBDb 106 repo, DTC JSON'ları, Tesla/GWM/MG topluluk verileri |

### 3.4 DTC sözlükleri (arıza kodu bilgisi)

- **OBDex:** 9.533 jenerik DTC kaydı (başlık, nedenler, belirtiler) lokal mevcut.
- **Builtin TR tablosu:** **9.536 kod** Türkçe çevrili (17 parti; tüm OBDex EN+DE 9.533 kod + 3 yerel kod — OBDex TR tablosu tamam).
- **Automotive-9:** 10 markada **31.272 ham kayıt → 31.268 normalize tekil kod** (AlfaRomeo, BMW, Chrysler, Fiat, Ford, GM, Honda, Mitsubishi, Nissan, Volkswagen), `data/automotive9/` altından lokal yükleniyor; `automotive9.rs`, CLI `automotive9` ve resolver fallback'i (`--auto9`, `dtc_source:"auto9:<Manufacturer>"`) **tamam (WP1/WP2)**.

---

## 4. Neler bitti? (uygulanmış ve testli)

```text
✅ Protokoller   UDS (ISO 14229) · KWP2000 · KWP1281 (sim) · OBD-II SAE J1979 mod 01/02/03/06/07/09/0A
                 ISO-TP (SF/FF/CF/FC) · CAN FD · Linux SocketCAN · DoIP · ELM327/STN · J2534 v04.04 (Win)
✅ Teşhis        scan · sweep · identify · VIN decode · DID oku/yaz (sim) · rutinler · DTC oku/sil (sim)
                 reset sonrası oturum/security otomatik geri yükleme · NRC 0x78 ResponsePending
✅ Atölye        21 rehberli fonksiyon (yağ sıfırlama, DPF regen, EPB, ABS hava, gaz kelebeği, enjektör kodlama,
                 proxy alignment, BSI reset, …) · 10 aktüatör testi · 4 adımlı akü/alternatör testi
✅ Import        ddt4all projects.json + ECU XML/JSON (5.674 dosya doğrulandı) · OBDb (Leaf any-mode live)
                 OBDex YAML · ODX/PDX (varyant, TEXTTABLE, truncation, DTC-DOP) · VCDS .lbl (REDIRECT)
                 LAUNCH .x431/.dzx logları · DBC parser · Torque denklemleri
✅ OEM katalog    oem-stats/oem-search/oem-vehicle, cache'li ddt4all dizini (7,5 MB), brands/identify/health
                 içinde 179 araç kataloğu (--oem-dir), guided OEM rutinler + simülatör koşusu, salt-okunur MCP
✅ Marka derinliği oem-renault (23 Tier A model sim doğrulandı, CanZE DTC/OBDb/Caruspex özeti), oem-vag
                 (36 model, 521 .lbl / 7 DBC / 618 mesaj / 7.274 sinyal, 9.137 VW DTC), oem-ford
                 (22 Ford/Mazda model, 11 DBC / 993 mesaj / 7.954 sinyal, 22 OBDb repo),
                 oem-stellantis (50 model, 9 DBC / 273 mesaj / 1.200 sinyal, 111 OBDb repo),
                 oem-gm (30 GM/Opel model, 12 DBC / 855 mesaj / 6.894 sinyal, 65 OBDb repo),
                 oem-hyundai (37 model, 15 DBC / 856 mesaj / 6.427 sinyal, 72 OBDb repo),
                 oem-toyota (28 model, 13 DBC / 368 mesaj / 2.447 sinyal, 92 OBDb repo),
                 oem-mercedes (22 model, 6 ddt4all proje, 5/5 bağlı model sim doğrulandı, 48 OBDb repo),
                 oem-bmw (28 model, 1 DBC / 326 mesaj / 165 sinyal, 58 OBDb repo, Automotive-9 BMW DTC),
                 oem-honda (26 model, 32 DBC / 119 mesaj / 684 sinyal, 40 OBDb repo, Automotive-9 Honda DTC),
                 oem-mitsubishi (18 model, 5 DBC / 120 mesaj / 454 sinyal, 15 OBDb repo, Automotive-9 Mitsubishi DTC),
                 oem-nissan (47 model, 22 ddt4all proje, 18/20 bağlı model sim doğrulandı, 45 OBDb repo, Automotive-9 Nissan DTC),
                 oem-lada (19 model, 5 ddt4all proje, 4/5 bağlı model sim doğrulandı, CarLab VAZ DTC),
                 oem-global (49 model, 25 DBC / 1.672 mesaj / 37.603 sinyal, 72 OBDb repo),
                 oem-rising (46 model, 7 DBC / 163 mesaj / 1.064 sinyal, 34 OBDb repo),
                 oem-ev (11 model, 6 DBC / 181 mesaj / 1.147 sinyal, 3 OBDb signalset, 428 batarya sinyali), gap raporları
✅ Analiz        JSON + yazdırılabilir HTML sağlık raporu · JSONL canlı loglar · Pearson korelasyon
✅ Güvenlik      18 seed-key algoritması (IC204 dahil UnlockECU portları, vag-kw1281test EDC15 Lvl41, PSA, VW/Audi SA2 VM) · kademeli gerçek modlar:
                 RealReadOnly (0x10 01/03 okuma oturumları, 0x10 02 blok) · RealClearDtc (DTC silme + SHA-256 ön-silme JSON yedeği) ·
                 RealWrite (backup guard + PID 0x42 >=11,8 V + PID 0x0C 0 RPM KOEO ön kontrolü); otomatik sessions/<tarih>_<vin>.jsonl/.candump kara kutu
✅ Arayüzler     CLI · REPL · canlı grafikli Web GUI · salt-okunur MCP endpoint (POST /mcp) · başlatıcı
✅ WP11 testbed  3 ISO hatası düzeltildi (DTC count byte, DoIP Table 24, TCP announcement yok), fault_sim 45 test, Zephyr 18/18, IC204 16/16,
                 HyundaiSIMK 6/6, SA2 4/4, EDC15 Lvl41 40/40, EDC15 checksum 12/12, KWP2000 addressing/stale + SensorValue + VDO/Marelli SKC/keyfinder/dump/part-number vektörleri,
                 çapraz pipeline opsiyonel araçlarla 61 PASS/0 FAIL/0 SKIP (10 marka + ELM327 TCP/PTY 0+DTC + çift yönlü DoIP + replay + xaloqi/udslib/gallia/can-replay/can-utils), CI Linux vcan/29-bit/CAN-FD/PTY + Windows TCP
✅ WP12 hazır     rusqlite FTS5 unified CLI/Web/MCP (965.827 satır, P0100 median ~71 µs), serialport + K-Line fast/5-baud HAL,
                 zorunlu read-before-write JSON yedek/rollback kalkanı, adapter doctor + SGW/SFD + Türkçe kablo rehberi, RFC/NIST kripto +
                 31 proptest 0-panic testi; 18 seed-key algoritması; RealReadOnly sıfır-yazma kapıları
✅ WP13 hazır     kademeli gerçek modlar (RealReadOnly 0x10 01/03 + RealClearDtc ön-silme JSON yedeği + RealWrite voltaj>=11.8V/RPM=0 KOEO ön kontrolü),
                 otomatik oturum kara kutusu sessions/<tarih>_<vin>.jsonl + .candump (VIN sniff/yeniden adlandırma, replay_ecu.py uyumlu),
                 markasız `auto` Auto-VIN (11-bit/29-bit 500k -> 250k/K-Line + 913 WMI / 398.670 VDS kuralı -> marka/model/ECU listesi),
                 Web Auto butonu + MCP auto
✅ WP14 hazır     gerçek-bus ISO-TP tester Flow Control + yanıt-ID filtreleme/reassembly + stale-frame drain; fail-closed RealWrite
                 (yalnız yedekli 0x2E + açık 0x27; canlı-VIN yedek/rollback VIN kontrolü; sim-key fallback yok); Web /api/run token+
                 Origin/Content-Type/loopback + istemci mod yükseltmesi yok + reports/ html sınırı; ELM ATSP3/4/5/6/7/8/9 K-Line düzeltmesi;
                 831 geçen test
✅ WP15 hazır     seri K-Line KKL/KWP1281/KWP2000 bağlantısı; imported CAN ID geçersiz kılma (--request-id/--response-id/--ecu/--ecu-index/--kline);
                 --version + status/selfcheck; kullanıcıya özel 0700/0600 session dizini + sessions list/show/replay; unified mini fixture,
                 çapraz test paketi ve CI release arşivleri/başlatıcılar
✅ WP16 hazır     yerel DTC sözlük birleştirme + Clio IV X98 EMS3140 uçtan uca simülasyon dilimi (openlaunch-slice, fixture, provenance);
                 bench_check.py runbook/self-test; gerçek bench koşusu BLOCKED (donanım yok; vehicle_verified:false)
✅ WP17 hazır     kapsamlı salt-okunur data/ envanteri (son: 108.776 girdi / ~14,0 GB, 0 skipped, 0 unaccounted, 7 etiketli defter,
                 0 karantina, 0 ertelenen; 11 onarım); 15+ yerel DTC dizini bağlı (JSON/TSV/TXT + numerik hex/PSA tireli kod),
                 PSA-RE 363 YAML -> 7.630 kod + 486 ECU, health çözümleyici zenginleştirmesi, özyinelemeli ddt4all/PSA ECU indeksi
✅ Goal turu     K-Line StartCommunication 81/C1 8F 8F + echo stripping, UDS bozuk-DTC reddi, ISO-TP/CAN-FD/UDsoncan vektörleri;
                 Caruspex 65 ECU CSV + BMW 1.144 6-hex kod + PyPSADiag metadata + PSA-RE 486 ECU (9 platform JSON);
                 gerçek trace replay 7 format + 3 sanitize fixture; wire RealWrite kapısı + ELM327 K-Line çapraz suite;
                 9 kamu TR kullanım kılavuzu (139 MB / 3.406 sayfa) + 2 OCR şema; temiz-checkout CI güvenli
✅ Goal tur 2    PSA-RE diag 20.513 kayıt + buses 2.943 frame/27.664 sinyal + topoloji 675 node/118 araç; Caruspex tools
                 79/109/24 CSV; ODX VEHICLE-INFO-SPEC (VW36X); Subaru DIT GPL-3.0 seçmeli import (59 dosya, 5 profil, 1.216 DTC,
                 3 DBC/77 mesaj/460 sinyal); VW TP2.0 codec + 12 birim/5 vektör testi (MNTC/MNT retry, RNR T_WAIT/MNTB, A3 keep-alive); Windows J2534 mock DLL + 166 kontrol Linux host
                 self-test + CI smoke, 04.04 FFI ABI düzeltmesi; unified SQLite 1,17 GiB/965.827 satır; cross 80 pass/0 fail/7 skip
✅ WP18-B SSOT    tools/ingestors/{vag,bmw_mb,honda_hkmc,suzuki_fiat_ford_toyota,global_ev_auto,legacy_bridge}.py + auto-sniffer +
                 tools/sync_data.py -> openlaunch_unified.sqlite (1,17 GiB, 965.827 satır, 6.269 kaynak, 7 FTS5 tablosu);
                 dataset_ledger 240/240 (IN_SQLITE 166, ATTACHED_SQLITE 1, EXTERNAL_TOOL 47, NO_USABLE_DATA 26, UNLINKED_DATA 0);
                 Rust UnifiedDb ledger/freshness/BMW salt-okunur ATTACH/search_unified; CLI search/data-status/data-sync +
                 MCP whitelist + Web /api/unified/search bayat uyarısı; canlı yeni-klasör freshness->auto-sniff->search regresyonu
✅ Kalite        TDD, 967 geçen (+1 ignored): 848 core + 78 CLI + 31 proptest_fuzz + 5 tp20_vectors + 3 real_trace + 2 local/odx,
                 Linux + Windows CI yeşil geçmişi, çevrimdışı test/build
```

**Henüz bitmeyenler (dürüst liste):**

```text
🟡 WP4  Renault/Dacia Tier A + VW + Stellantis + GM/Opel + Hyundai/Kia + Toyota/Lexus + Mercedes/Smart + BMW/MINI + Honda/Acura + Mitsubishi + Nissan/Infiniti + Lada/VAZ + global #15a + rising #15b + EV özel + Ford/Mazda bitti (15 WP4 marka grubu tamam); kalan:
        14 Renault Tier B proje + ICE OEM DTC + ECU JSON/ODX (kullanıcı promptları docs/gaps_*.md);
        envanterde kalan 0 deferred aday (51 adayın tamamı kapatıldı; bkz. docs/DATA_INVENTORY_REPORT.md)
⬜ Gerçek donanım doğrulaması: ELM/STN adaptör, J2534 DLL, KKL seri link, gerçek araçlar (bench status BLOCKED/exit 2)
⬜ Sonraki opsiyonel: lisanssız kaynaklar (vag-uds-ids, SubaruDefs, gds4all); brlumen/ddb2cat için BYO Techstream DDB;
        Windows J2534 CI/mock koşumu bu Linux ortamında kanıtlanmadı
⬜ Native masaüstü/tablet/Android UI (web GUI var; Tauri indirme onayı gerekli)
⬜ Eski `--unsafe-write` bayrağı (uygulanmadı; açık gerçek yazma yalnız `--allow-clear-dtc` / `--allow-write` ile yedek ve voltaj/KOEO ön kontrolü altında)
```

---

## 5. Mimari (görsel)

```text
                         ┌───────────────────────────────────────────────────────┐
                         │                  openlaunch-cli                       │
                         │   CLI  ·  REPL  ·  Web GUI :8080  ·  MCP POST /mcp   │
                         └──────────────────────────┬────────────────────────────┘
                                                    │  run()  → JSON çıktısı
        ┌───────────────────────────────────────────▼───────────────────────────────────────────┐
        │                       openlaunch-core (kontrollü Rust crate'leri)                    │
        ├────────────────────────────────────────────────────────────────────────────────────────┤
        │ Teşhis       │ UDS client · KWP2000 · KWP1281(sim) · OBD-II J1979 · DTC resolver        │
        │ Atölye       │ 21 rehberli fonksiyon · 10 aktüatör · akü testi · makro runner           │
        │ Import       │ ddt4all · OBDb · OBDex · ODX/PDX · .lbl · .x431/.dzx · DBC · denklem     │
        │ Analiz       │ health JSON/HTML · canlı loglar · korelasyon · provenance işaretleri     │
        │ Güvenlik     │ seed-key türeticileri (18) · SA2 VM · kademeli güvenlik kapısı (RealReadOnly/ClearDtc/Write) │
        │ Simülatör    │ MockTransport: 10 marka × 8–9 ECU, oturum/güvenlik, canlı sinyaller       │
        └───────────────────────────────────────────┬───────────────────────────────────────────┘
                                                    │  Transport trait
        ┌──────────────────┬──────────────────┬─────┴──────────────┬──────────────────┬────────────────┐
        │ Dahili sim       │ ELM327 / STN     │ SocketCAN / CAN FD │ DoIP (ISO 13400) │ J2534 DLL      │
        │ bellek içi       │ seri veya TCP    │ Linux vcan / iface │ TCP              │ yalnız Windows │
        └──────────────────┴──────────────────┴────────────────────┴──────────────────┴────────────────┘
                                                    │
                         data/ (lokal, opsiyonel): ddt4all · OBDb · OBDex · Automotive-9 ·
                                  VCDS etiketleri · ODX/PDX · DBC · kayıtlı loglar
```

### Teşhis akışı

```text
CLI / Web / MCP
      │  argümanlar (ör. health renault)
      ▼
  komut ayrıştırıcı ─▶ transport aç  (bayrak yok → bellek içi simülatör; --elm/--can/--doip/--j2534 → donanım)
      │                                  │
      │                                  ▼
      │                    Transport trait (çerçeve gir / çerçeve çık)
      │                                  │
      │                    UDS / OBD / KWP istemcisi
      │                                  │
      │                    GÜVENLİK KAPISI (kademeli: varsayılan RealReadOnly; --allow-clear-dtc; --allow-write) │
      │                                  │
      │                                  ▼
      │                    ECU veya dahili simülatör
      │                                  │
      └──────────── JSON sonuç ◀─────────┘
                         │
             ┌───────────┴────────────┐
             ▼                        ▼
       terminal / script      Web GUI canlı grafik
                              health HTML raporu
                              MCP tool sonucu
```

---

## 6. Tasarım ve neden bu yolu seçtik?

| Karar | Neden |
| :--- | :--- |
| **Kontrollü Rust bağımlılıkları** | 177.963 satırlık birleşik SQLite indeksi için `rusqlite` (`bundled`, FTS5), timeout/DTR/RTS/break/10400 baud/K-Line için `serialport` (`default-features = false`, libudev yok), NIST/RFC vektörlü `0x27` yardımcıları için `aes`/`cmac`/`sha2`, yalnız dev `proptest`. `Cargo.lock` commit'li; `--offline --locked` Linux/Windows derleme/testleri tekrarlanabilir; kalan tüm mantık std-only. |
| **Simülatör-öncelikli** | Araç veya adaptör olmadan tüm teşhis akışlarını geliştirip test etmeyi sağlar: deterministik ECU yanıtları, oturum/güvenlik kapıları, canlı sinyaller, rutinler, OBD PID'leri. Tüm taşımalar aynı `Transport` trait'ini uygular; gerçek donanım aynı kodun altına takılır. |
| **Güvenlik kapısı çekirdekte** | Kademeli gerçek modlar çerçeve gönderilmeden uygulanır: varsayılan `RealReadOnly` okuma sınıfı UDS (`0x10 01/03`, `0x19/0x21/0x22/0x3E`) ve OBD `01/02/03/06/07/09/0A` servislerine izin verir; `0x10 02` programlama oturumu her gerçek kademede bloklu. `RealClearDtc` (`--allow-clear-dtc`) yalnız DTC silmeye izin verir ve SHA-256 ön-silme JSON yedeği yazar; `RealWrite` (`--allow-write`) yalnız yedek-korumalı `0x2E` (+ açık `0x27`) izin verir; canlı-VIN yedek/rollback VIN kontrolü ve PID `0x42` >= 11,8 V / PID `0x0C` == 0 RPM KOEO ön kontrolü zorunludur; yedeksiz `0x11/0x28/0x2F/0x31/0x85` ve raw/makro bypass'ları blokludur. Web `/api/run` açılış token'ı + JSON/Origin/loopback kontrolü ister ve launch modunu yükseltemez; MCP whitelist-only ve zorunlu `RealReadOnly`'dir. |
| **Veri odaklı importer'lar, sabit OEM verisi değil** | OEM kapsamı devasa ve farklı formatlarda gelir (ddt4all JSON/XML, OBDb JSON, OBDex YAML, ODX XML, VCDS `.lbl`, `.x431` binary, DBC). Parser'lar Rust'ta; veri `data/` altında; kapsam kod yazmadan veri ekleyerek büyür. |
| **JSON-öncelikli CLI + ortak `run()`** | Her komut JSON üretir; terminal, web GUI, makrolar ve MCP aynı komut çalıştırıcıyı ve güvenlik kurallarını paylaşır. |
| **Marka paketleri + simülatör iskele olarak** | Gerçek araç doğrulamasından önce tam ve test edilebilir bir ürün yüzeyi verir (10 marka, 8–9 ECU, DTC, canlı veri, rutinler); gerçek araç derinliği lokal OEM importlarıyla eklenir. |
| **Provenance & dürüstlük** | Simülatör/import verisi işaretlenir (`provenance`, `unconfirmed`), test sayıları ve eksikler dürüstçe raporlanır, donanım yolları gerçek araçta kanıtlanana kadar açıkça "doğrulanmadı" kalır. |

---

## 7. Hedefler — ana hedefler ve ara hedefler

### Ana hedef (kuzey yıldızı)

> **OpenLaunch-TR'yi Launch X-431 PAD9 LINK özellik setine ve kapasitesine olabildiğince yaklaştırmak** — çok markalı teşhis, rehberli atölye fonksiyonları, canlı veri, veri importu — proje kişisel, çevrimdışı-öncelikli, kontrollü bağımlılıklı ve güvenlik kontrollü kalarak.

### Ana hedefler (H1–H5)

| ID | Ana hedef | Ne demek? | Durum |
| :---: | :--- | :--- | :--- |
| **H1** | **OEM içerik derinliği** | Marka → model → ECU → request → DTC/guided fonksiyon kapsamını grup grup genişletmek | 🟡 **aktif ana hedef** — 179 ddt4all aracı (%90,9); Renault Tier A 23/23 sim doğrulandı; 15 WP4 grubunun tamamı model kataloğuna sahip: VW 36 + Stellantis 50 + GM 30 + Hyundai/Kia 37 + Toyota/Lexus 28 + Mercedes/Smart 22 + BMW/MINI 28 + Honda/Acura 26 + Mitsubishi 18 + Nissan/Infiniti 47 + Lada 19 + global 49 + rising 46 + EV 11 + Ford/Mazda 22; sıradaki: ECU JSON/ODX/DTC derin veri |
| **H2** | **Özellik genişliği & atölye** | Protokoller, teşhis, 21 rehberli fonksiyon, 10 aktüatör, akü testi, makrolar, simülasyon | ✅ simülatörde geniş; OEM importlarıyla büyüyor |
| **H3** | **Donanım-doğrulanmış güvenilirlik** | Gerçek ELM/STN, J2534 DLL, KKL seri link, gerçek araçlar | 🔴 bloke — araç/donanım gerekli |
| **H4** | **Kullanılabilir arayüzler & native UI** | CLI, REPL, Web GUI, MCP → native masaüstü/tablet/Android | 🟡 CLI/Web/MCP hazır; native UI ertelendi (indirme onayı) |
| **H5** | **Güvenlik, provenance, kalite** | Kademeli gerçek mod güvenlik kapıları, TDD çevrimdışı testler, Linux+Windows CI, kaynak/lisans ledger'ı | ✅ kurulu; yeni işler bunu yeşil korumalı |

### Ara hedefler A — Marka grupları (yürütme sırası, marka kapısı)

Bir marka tamamlanır, sonra sıradaki başlar. Marka ancak tüm deep search + entegrasyon + eksik raporu bittikten sonra kapanır. Eksik veri ikinci aramadan sonra hâlâ bulunamazsa **kullanıcı deep-search prompt'u** üretilir (`BLOCKED-USER-SEARCH`).

```text
1  Renault / Dacia / Alpine / RSM / Mobilize   ◀── AKTİF (149 model; 103 ECU eşl.; 46 eksik)
2  Volkswagen Grubu (VW/Audi/Seat/Cupra/Skoda/Porsche/...)   hedef ≥25 model ailesi
3  Fiat / Alfa Romeo / Stellantis (Peugeot, Citroën, Opel, … dahil)
4  Ford / Mazda
5  GM (Opel, Chevrolet, Cadillac, GMC, Buick)
6  Hyundai / Kia / Genesis
7  Toyota / Lexus / Daihatsu
8  Mercedes-Benz / Smart / Maybach
9  BMW / MINI / Rolls-Royce
10 Nissan / Infiniti
11 Honda / Acura
12 Mitsubishi
13 Lada
14 EV özel (Nexon EV, Renault Zoe, Nissan Leaf)
15 Diğer global markalar (Subaru, Suzuki, Volvo/Polestar, JLR, Tesla, BYD, MG, Rivian, …)
```

Puanlama rubriği (araç/marka başına): envanter+topoloji 20 · ECU tanımı 25 · marka paketi 10 · OEM katalog/arama 15 · OEM DTC kaynağı 15 · guided/sim testi 10 · gerçek araç doğrulaması 5. Donanım olmadan üst sınır **%95**.

### Ara hedefler B — Yakın dönem iş paketleri (WP0–WP6)

| WP | Kapsam | Çıktı |
| :--- | :--- | :--- |
| **WP0** | 13. TR DTC partisini bitir — ✅ bitti | 1217 → **1313** kod; test/CI yeşil |
| **WP1** | Lokal OEM veri toplama — ✅ Automotive-9 bitti | `data/automotive9/` (10 marka, 31.272 ham / 31.268 tekil); VCDS etiketleri/Nexon/opendbc sırada |
| **WP2** | Automotive-9 importer — ✅ bitti | `automotive9.rs` + CLI `automotive9` + DTC resolver (`--auto9`, `dtc_source:"auto9:<Manufacturer>"`) |
| **WP3** | ddt4all OEM motoru — ✅ bitti | `oem-stats`/`oem-search`/`oem-vehicle`, cache'li dizin (7,5 MB), `brands`/`identify`/`health` içinde 179 araç kataloğu, guided OEM fonksiyonlar + sim testi, `db.json` manifest (165/179 araç) |
| **WP4** | Marka sıralı deep search & import — 🟡 15 grup bitti (Renault/VW/Stellantis/GM/Hyundai/Toyota/Mercedes/BMW/Honda/Mitsubishi/Nissan/Lada/global/rising/EV/Ford) | `oem-renault.rs` (23 Tier A sim doğrulandı, 78 model girdisi, CanZE parser) + `oem-vag.rs` (36 model) + `oem_stellantis.rs` (50 model) + `oem_gm.rs` (30 model) + `oem_hyundai.rs` (37 model) + `oem_toyota.rs` (28 model, DBC/OBDb/Caruspex/DTC tarayıcı) + `oem_mercedes.rs` (22 model, ddt4all coverage + sim doğrulama + harici tarayıcı) + `oem_bmw.rs` (28 model, DBC/OBDb/Caruspex/DTC tarayıcı + Automotive-9 BMW DTC) + `oem_honda.rs` (26 model, DBC/OBDb/Caruspex/DTC tarayıcı + Automotive-9 Honda DTC) + `oem_mitsubishi.rs` (18 model, DBC/OBDb/Caruspex/DTC tarayıcı + Automotive-9 Mitsubishi DTC) + `oem_nissan.rs` (47 model, 22 ddt4all proje coverage/sim doğrulama + harici tarayıcı + Automotive-9 Nissan DTC) + `oem_lada.rs` (19 model, 5 ddt4all proje coverage/sim doğrulama + harici tarayıcı) + `oem_global.rs` (49 model, DBC/OBDb/Caruspex/DTC tarayıcı) + `oem_rising.rs` (46 model, DBC/OBDb/Caruspex/DTC tarayıcı) + `oem_ev.rs` (11 EV model, DBC/OBDb/batarya-sinyali/PID tarayıcı + Automotive-9 Nissan DTC) + `oem_ford.rs` (22 model) + `docs/gaps_*.md`; sırada: ECU JSON/ODX derin veri |
| **WP5** | Doğrulama & dokümantasyon | TDD, çevrimdışı testler, release build, fixture CI smoke, README/PLAN/ledger, iki OS CI |
| **WP6** | Donanım/UI kararları | Gerçek adaptör/araç/DLL/KKL, native UI onayı; eski `--unsafe-write` yerine WP13 açık kademeleri (`--allow-clear-dtc`/`--allow-write`) |

### Ara hedefler C — Kilometre taşları

| Kilometre taşı | Sonuç |
| :--- | :--- |
| **M0** | ✅ WP0 bitti: 13. DTC partisi (1313 TR kod), testler + CI yeşil |
| **M1** | ✅ Automotive-9 importer + DTC resolver 31.268 tekil kodla (31.272 ham) çalışıyor |
| **M2** | ✅ ddt4all OEM motoru: 185 proje / 5.673 ECU + 5.673 kayıtlı `db.json` manifesti / 4,14M istek aranabilir; 179 model kataloğu; 165/179 araç bağlı; kapsam %44,3 → %90,9 |
| **M3** | 🟡 VW Grubu + VCDS `.lbl` külliyatı: 36 model ailesi (28 Tier A), 521 `.lbl` (521 parse/7.990 blok), 7 DBC (618 mesaj/7.274 sinyal), 9.137 VW DTC; ECU JSON/ODX eksik (`BLOCKED-USER-SEARCH`) |
| **M4** | 🟡 Diğer marka grupları: ✅ Ford/Mazda (22 model) + ✅ Fiat/Stellantis (50 model) + ✅ GM/Opel (30 model) + ✅ Hyundai/Kia/Genesis (37 model) + ✅ Toyota/Lexus/Daihatsu (28 model, 13 DBC/368 mesaj, 92 OBDb repo, 5 DTC JSON) + ✅ Mercedes-Benz/Smart/Maybach (22 model, 6 ddt4all proje, 5/5 bağlı model sim doğrulandı, 48 OBDb repo, 4 DTC JSON) + ✅ BMW/MINI/Rolls-Royce (28 model, 15 Tier A, 1 DBC/326 mesaj, 58 OBDb repo/18.144 komut, 8 DTC JSON, Automotive-9 BMW 4.781 DTC) + ✅ Honda/Acura (26 model, 12 Tier A, 32 DBC/119 mesaj/684 sinyal, 40 OBDb repo/2.679 komut/5.822 sinyal, 4 DTC JSON, Automotive-9 Honda 365 DTC) + ✅ Mitsubishi (18 model, 11 Tier A, 5 DBC/120 mesaj/454 sinyal, 15 OBDb repo/898 komut/2.420 sinyal, 2 DTC JSON, Automotive-9 Mitsubishi 3.998 DTC) + ✅ Nissan/Infiniti/Datsun (47 model, 22 ddt4all proje, 18/20 bağlı model sim doğrulandı, 4 DBC/45 mesaj, 45 OBDb repo/4.896 komut, 7 DTC JSON, Automotive-9 Nissan 3.409 DTC) + ✅ Lada/VAZ (19 model, 10 Tier A, 5/5 ddt4all proje bağlı, 4/5 bağlı model sim doğrulandı, 2 DTC JSON/CarLab 500 VAZ kodu) + ✅ Global yerleşik #15a (49 model, 37 Tier A, 25 DBC/1.672 mesaj/37.603 sinyal, 72 OBDb repo/7.192 komut/10.540 sinyal, 10 DTC JSON) + ✅ Rising #15b (46 model, 26 Tier A, 7 DBC/163 mesaj/1.064 sinyal, 34 OBDb repo/1.674 komut/2.596 sinyal, 2 DTC JSON) + ✅ EV özel (11 model, 5 Tier A, 6 DBC/181 mesaj/1.147 sinyal, 3 OBDb signalset/428 batarya sinyali, 2 PID CSV, 8 DTC JSON, Automotive-9 Nissan 3.409 DTC); tüm WP4 grupları tamam |
| **M5** | Donanım doğrulaması (sağlanınca) + tüm büyük gruplarda yüksek OEM kapsamı |

### Paralel çalışma & subagent

- **Marka kapısı seridir** (entegrasyon, skor, commit).
- **Araştırma paralel olabilir:** bir markanın ddt4all içerik taraması, dış kaynak taraması ve sonraki markanın ön araştırması paralel şeritlerde yürüyebilir.
- **Subagent'lar** yalnızca **tek yeni dosya** yazar (modül veya araştırma raporu), mevcut dosyaları değiştirmez, git çalıştırmaz. Ana ajan CLI/test/docs entegrasyonunu, test/release'i, commit+push ve iki OS CI doğrulamasını yapar.

Ayrıntılı plan ve araç takibi: **[PLAN.md](PLAN.md) §10–§11** · **[VEHICLE_COVERAGE.md](VEHICLE_COVERAGE.md)**.

---

## 8. Teknik referans linkleri — nedir, neden kullanıyoruz?

| Terim | Nedir? | Burada neden önemli? |
| :--- | :--- | :--- |
| [UDS (ISO 14229)](https://en.wikipedia.org/wiki/Unified_Diagnostic_Services) | CAN/DoIP üzerinden Birleşik Teşhis Servisleri | Modern ECU teşhisinin ana protokolü: oturumlar, güvenlik, DID, rutinler, DTC |
| [OBD-II / SAE J1979](https://en.wikipedia.org/wiki/On-board_diagnostics) | Standart emisyon/teşhis arayüzü | Markalar arası jenerik salt-okunur erişim (mod 01/02/03/06/07/09/0A, PID, readiness) |
| [KWP2000 (ISO 14230)](https://en.wikipedia.org/wiki/Keyword_Protocol_2000) | Keyword Protocol 2000 | 2012 öncesi Avrupa araçları K-line üzerinden |
| [KWP1281](https://github.com/gmenounos/kw1281test) | Eski VAG blok protokolü | 2002 öncesi VW/Audi/Seat/Skoda ECU'ları; referans `gmenounos/kw1281test` (MIT) |
| [ISO-TP (ISO 15765-2)](https://en.wikipedia.org/wiki/ISO_15765-2) | CAN üzerinde teşhis taşıma katmanı | Uzun UDS mesajlarını böler/birleştirir (SF/FF/CF/FC) |
| [CAN FD](https://en.wikipedia.org/wiki/CAN_FD) | Esnek veri hızlı CAN | Yeni araçlar; 64 baytlık çerçeveler, ISO-TP escape framing |
| [SocketCAN](https://docs.kernel.org/networking/can.html) | Linux CAN soket API'si | Harici crate olmadan doğrudan Linux CAN erişimi (raw FFI) |
| [DoIP (ISO 13400)](https://en.wikipedia.org/wiki/DoIP) | Ethernet üzerinden teşhis | Modern Ethernet ağ geçitleri/araçlar (ör. BMW F/G serisi) |
| [J2534 (SAE)](https://en.wikipedia.org/wiki/SAE_J2534) | Windows Pass-Thru DLL standardı | Ticari araçların kullandığı endüstri standardı adaptör arayüzü |
| [ELM327 / STN](https://www.elmelectronics.com/products/ics/obd/elm327/) | Seri/TCP OBD adaptör çipleri | AT/ST komutlu ucuz USB/Bluetooth/Wi-Fi adaptörler |
| [ODX (ASAM MCD-2 D)](https://www.asam.net/standards/detail/mcd-2-d/) · [odxtools](https://github.com/mercedes-benz/odxtools) | Standart OEM teşhis tanım formatı (ISO 22901) | Gerçek OEM veri sözlükleri: DOP'lar, compu yöntemleri, servisler, DTC-DOP'lar |
| [ddt4all](https://github.com/cedricp/ddt4all) | Açık Renault/Dacia/Nissan teşhis uygulaması | ECU tanımları ve araç projeleri (lokal veri) |
| [OBDb](https://github.com/OBDb) | Açık araç sinyal/PID tanımları | Topluluk signalset'leri (CC BY-SA 4.0): Nissan Leaf batarya/SOH + 6 Renault repo (ZOE/Clio/Megane E-Tech/Kadjar/Symbol/Kwid) WP4'te yüklendi |
| [OBDex](https://github.com/foerbsnavi/OBDex) | Açık DTC ansiklopedisi (başlık/neden/belirti) | Jenerik arıza kodu açıklamaları ve rehberliği (CC0) |
| [Automotive-9 DTC](https://gitlab.com/GhostTypes/dtc-codes) | 10 markada 31.272 üreticiye özel DTC | Kişisel kullanım için marka bazlı DTC açıklamaları (WP1/WP2) |
| [opendbc](https://github.com/commaai/opendbc) | Topluluk DBC/sinyal veritabanı (MIT) | 15 markada CAN sinyal tanımları; WP4'te 7 VW Grubu DBC indirildi/parse edildi (618 mesaj / 7.274 sinyal), Ford/Stellantis sırada |
| [DBC formatı](https://www.csselectronics.com/pages/can-dbc-file-database-intro) | CAN veritabanı formatı (mesaj/sinyal/ölçek) | Ham CAN çerçevelerini mühendislik değerlerine çevirir |
| [VCDS etiket dosyaları](https://ross-tech.com/vag-com/labelsredirect.html) | Ross-Tech `.lbl` ölçüm bloğu etiketleri | VAG ölçüm blokları/adaptasyon etiketleri; `.lbl` parser + REDIRECT çözümü |
| [`.x431`/`.dzx` logları](https://github.com/ucukertz/x431-to-csv) | LAUNCH teşhis log formatları | Gerçek Launch loglarını yapısal/CSV veriye çevirme (MIT port) |
| [MCP](https://modelcontextprotocol.io/) | Model Context Protocol (JSON-RPC) | AI/salt-okunur istemcilerin teşhis araçlarını çağırması; `POST /mcp` whitelist + zorunlu RO |
| [SA2 bytecode VM](https://github.com/bri3d/sa2_seed_key) | VW/Audi seed-key bytecode algoritması | VAG ECU'ları için SecurityAccess anahtar türetimi |
| [UnlockECU](https://github.com/jglim/UnlockECU) | Açık seed-key algoritma koleksiyonu | Birçok marka için portlanan 14 algoritma (MIT); PSA/SA2/sim dahil toplam 18 algoritma |
| [PSA seedkey](https://github.com/ludwig-v/psa-seedkey-algorithm) | PSA/Stellantis seed-key dönüşümü | PSA/Opel araçları için SecurityAccess (GPL-3.0) |
| [Nexon EV ECU PID](https://github.com/amethyst8118/NexonEV-ECU-PIDs) · [CanZE](https://github.com/fesch/CanZE) | EV topluluk PID/veri referansları | CanZE ZOE/ZOE_Ph2/Twingo_3_Ph2/Twizy CSV külliyatı WP4'te yüklendi (82 ECU, 1.065 alan, 3.456 DTC; `oem-renault dtc`); NexonEV planlı |
| [Caruspex](https://github.com/SenseiIssei/Caruspex) | Açık çok markalı teşhis projesi | Marka/ECU/fonksiyon verisi keşfi (seçmeli tarama) |
| [VIN / WMI](https://en.wikipedia.org/wiki/Vehicle_identification_number) | Araç kimlik numarası / dünya üretici kodu | Marka/model-yılı tanıma ve otomatik VIN eşleme |

---

## 9. Doküman haritası

| Belge | Ne için? |
| :--- | :--- |
| [docs/README_DETAILED.md](docs/README_DETAILED.md) | Tam özellik referansı (eski uzun README'den taşınan tüm komutlar, modüller, formatlar, örnekler) |
| [PLAN.md](PLAN.md) | Yaşayan plan: mevcut durum, PAD9 LINK gap analizi, OEM içerik derinliği hedefi, marka sıralı yürütme, backlog |
| [VEHICLE_COVERAGE.md](VEHICLE_COVERAGE.md) | 179 araçlık kapsama listesi (yıllar/Tier dahil), marka yüzdeleri, eksikler, sonraki adımlar |
| [docs/gaps_renault.md](docs/gaps_renault.md) | Renault/Dacia WP4 gap raporu: 23 Tier A doğrulama tablosu, Tier B, kaynak ledger, deep-search promptu |
| [docs/gaps_vag.md](docs/gaps_vag.md) | VW Grubu WP4 gap raporu: 36 model kataloğu, `.lbl`/DBC/Caruspex/DTC ledger, deep-search promptu |
| [docs/gaps_ford.md](docs/gaps_ford.md) | Ford/Mazda WP4 gap raporu: 22 model kataloğu, DBC/OBDb/Caruspex/DTC ledger, deep-search promptu |
| [docs/gaps_stellantis.md](docs/gaps_stellantis.md) | Fiat/Stellantis WP4 gap raporu: 50 model kataloğu, OBDb/DBC/PyPSADiag/Pacifica ledger, deep-search promptu |
| [docs/gaps_gm.md](docs/gaps_gm.md) | GM/Opel WP4 gap raporu: 30 model kataloğu, 65 OBDb repo/DBC/DTC ledger, deep-search promptu |
| [docs/gaps_hyundai.md](docs/gaps_hyundai.md) | Hyundai/Kia/Genesis WP4 gap raporu: 37 model kataloğu, 72 OBDb repo/DBC/PID/DTC ledger, deep-search promptu |
| [docs/gaps_toyota.md](docs/gaps_toyota.md) | Toyota/Lexus/Daihatsu WP4 gap raporu: 28 model kataloğu, 92 OBDb repo/DBC/PID/DTC ledger, deep-search promptu |
| [docs/gaps_mercedes.md](docs/gaps_mercedes.md) | Mercedes/Smart/Maybach WP4 gap raporu: 22 model kataloğu, 6 ddt4all proje/sim doğrulama, 48 OBDb repo ledger, deep-search promptu |
| [docs/gaps_bmw.md](docs/gaps_bmw.md) | BMW/MINI/Rolls-Royce WP4 gap raporu: 28 model kataloğu, 58 OBDb repo/ediabaslib/DTC ledger, Automotive-9 BMW kanıtı, deep-search promptu |
| [docs/gaps_honda.md](docs/gaps_honda.md) | Honda/Acura WP4 gap raporu: 26 model kataloğu, 40 OBDb repo/DBC/DTC ledger, Automotive-9 Honda kanıtı, deep-search promptu |
| [docs/gaps_mitsubishi.md](docs/gaps_mitsubishi.md) | Mitsubishi WP4 gap raporu: 18 model kataloğu, 15 OBDb repo/DBC/i-MiEV ledger, Automotive-9 Mitsubishi kanıtı, deep-search promptu |
| [docs/gaps_nissan.md](docs/gaps_nissan.md) | Nissan/Infiniti/Datsun WP4 gap raporu: 47 model kataloğu, 22 ddt4all proje coverage/sim doğrulama, 45 OBDb repo ledger, deep-search promptu |
| [docs/gaps_lada.md](docs/gaps_lada.md) | Lada/VAZ WP4 gap raporu: 19 model kataloğu, 5 ddt4all proje coverage/sim doğrulama, CarLab/parhipov DTC ledger, deep-search promptu |
| [docs/gaps_global.md](docs/gaps_global.md) | Global established (#15a) WP4 gap raporu: 49 model kataloğu, 72 OBDb repo/25 DBC/DTC ledger, deep-search promptu |
| [docs/gaps_rising.md](docs/gaps_rising.md) | Rising (#15b) WP4 gap raporu: 46 model kataloğu, 34 OBDb repo/7 DBC/DTC ledger, deep-search promptu |
| [docs/gaps_ev.md](docs/gaps_ev.md) | EV özel (#14) WP4 gap raporu: 11 model kataloğu, batarya/SOH sinyal + PID/Nexon/Leaf ledger, deep-search promptu |
| [OpenLaunch_TR_Implementation_Guide.md](OpenLaunch_TR_Implementation_Guide.md) | Orijinal donanım kiti ve marka bazlı mühendislik planı |
| [README.md](README.md) | Bu README'nin İngilizcesi |
| [LICENSE](LICENSE) | GPL-3.0 |

## 10. Proje düzeni

```text
crates/openlaunch-core/   kontrollü crate kütüphanesi: protokoller, istemciler, importer'lar, simülatör, sağlık, güvenlik, SQLite/serial/crypto
crates/openlaunch-cli/    openlaunch-cli + openlaunch-sim + openlaunch-can-sim + openlaunch-doip-sim
data/                     lokal veriler (ddt4all, OBDb, OBDex, Automotive-9, …; gitignored — asla pushlanmaz)
docs/                     ayrıntılı dokümantasyon (docs/README_DETAILED.md)
macros/                   örnek JSON servis rutinleri
openlaunch.sh             terminali açık tutan başlatıcı
PLAN.md                   yaşayan plan, OEM yol haritası + marka kapısı
VEHICLE_COVERAGE.md       araç kapsama takibi
README.md / README.tr.md  kısa rehber (İngilizce / Türkçe)
```

## 11. Lisans ve üçüncü taraf veriler

OpenLaunch-TR **GPL-3.0** lisanslıdır ([LICENSE](LICENSE)). Üçüncü taraf veri ve referanslar kendi lisanslarını ve atıflarını korur; kaynak/lisans ledger'ı [PLAN.md](PLAN.md) §4'te ve modül kaynak başlıklarındadır. `data/` altındaki veriler simülatörü derlemek/çalıştırmak için gerekli değildir.
