# WP18-B — Tek Doğruluk Kaynağı (`Single Source of Truth`) Mimarisi & Tüm Lokal/Yeni Veri Setlerinin Birleşik SQLite Entegrasyonu

> **Temel Mimari Karar (Kullanıcı Talimatı, 2026-12-26):**
> Şimdiye kadar her yeni veri bulunduğunda ayrı bir Rust parser adacığı (`fiat_tr_extra.rs`, `subaru_dit.rs`, `psa_re_diag.rs` vb.) ve ayrı bir CLI alt komutu açıldığı için **`data/` ↔ `openlaunch_unified.sqlite` ↔ `openlaunch-cli`** birbirinden kopuyor, yeni indirilen dosyalar tek aramada bulunamıyordu.
>
> **Bundan sonra kural tektir:**
> 1. **Tek çalışma-zamanı veri kaynağı (`Single Source of Truth`) = `data/openlaunch_unified.sqlite` (+ büyük harici SQLite için otomatik `ATTACH` köprüsü).** Yeni veri setleri için artık ayrı ayrı kopuk Rust CLI adacıkları **yazılmaz**!
> 2. **Otomatik Keşif + Modüler İndeksleyici (`tools/sync_data.py` + `tools/ingestors/`):** `data/<marka>/<klasör>` altına yeni bir dosya/repo indirildiği anda `openlaunch-cli data-sync` (veya `python3 tools/sync_data.py`) çalıştırılır:
>    - Bilinen özel formatları (`bmw.sqlite`, `hondascan.db`, `gds4all` XML+LUT, `mercedes-mcp` `.cbf`, `suzuki_*.generated.h`, `psa-re` YAML) kendi ingestor eklentisiyle,
>    - Standart formatları (`.dbc`, `.lbl`/`.LBL`/`.xpl`, OBDb `.json`, PID `.csv`, DTC `.json`/`.csv`/`.tsv`/`.txt`, `.odx`, Markdown rehber) **otomatik format koklayıcı (`auto_sniffer.py`)** ile doğrudan `openlaunch_unified.sqlite` içine indeksler!
>    - Eğer yeni indirilen bir klasörden `0` kayıt çıkarsa ve `tools/data_tags.json` içinde açıkça `EXTERNAL_TOOL` veya gerekçeli `NO_USABLE_DATA` olarak etiketlenmemişse **`sync_data.py --strict` hata verip durur (`UNLINKED_DATA > 0` yasaktır!)** — hiçbir yeni dosya bir daha sessizce gözden kaçamaz!
> 3. **CLI Bayat-Veri Algılayıcısı (`2 ms Stale Detector`):** `openlaunch-cli` (`search`, `dtc-code`, `health`, `identify`, `web`, `data-status`) açıldığında `data/*/*` klasör listesini SQLite içindeki **`dataset_ledger`** tablosuyla `2 ms` içinde karşılaştırır; SQLite'ta olmayan veya daha yeni tarihli bir klasör görürse kullanıcıyı anında uyarır (`--auto-sync` verilirse otomatik indeksler)!
> 4. **Tek Noktadan Arama:** `openlaunch-cli search <sorgu> [--brand <marka>] [--kind dtc|did|ecu|coding|can|manual]` komutu **tüm 238+ klasörün verisini tek FTS5 sorgusunda `<5 ms` içinde** döndürür.

---

## 1. Tek Doğruluk Kaynağı Akışı (`data/` → `sync_data.py` → `openlaunch_unified.sqlite` → `CLI / Web`)

```text
data/<marka>/<yeni_klasör>  (indirilen herhangi bir repo / DBC / LBL / JSON / CSV / CBF / XML / SQLite)
        │
        ▼
tools/sync_data.py  (openlaunch-cli data-sync)
  ├─ 1) Özel Ingestor varsa çalıştır (ingestors/{vag,bmw_mb,honda_hkmc,ford_toyota,suzuki_fiat,css_ev}.py)
  ├─ 2) Yoksa Auto-Sniffer çalıştır (.dbc, .lbl/.LBL/.xpl, DTC/PID json-csv-tsv-txt, OBDb, .odx, .md)
  ├─ 3) 0 kayıt çıktıysa data_tags.json kontrol et (EXTERNAL_TOOL veya zorunlu reason'lı NO_USABLE_DATA değilse HATA!)
  └─ 4) Atomik olarak openlaunch_unified.sqlite + dataset_ledger (238/238 klasör mutabakatı) üret
        │
        ▼
crates/openlaunch-core/src/unified_db.rs  (SQLITE_OPEN_READ_ONLY + opsiyonel bmw.sqlite ATTACH)
  ├─ 2 ms Stale-Check: diskteki data/*/* == dataset_ledger mı? Yeni/değişmiş klasör varsa UYARI / auto-sync!
  └─ Tek API: search_all / lookup_dtc / lookup_dids / lookup_ecus / lookup_coding / ledger_status
        │
        ▼
openlaunch-cli & Web GUI (`search`, `dtc-code`, `health`, `identify`, `data-status`, `data-sync`, `/api/unified/search`)
```

### `dataset_ledger` Tablosu (SQLite İçinde Birebir Mutabakat — 238/238 Klasör)
Her `data/<top>/<dataset>` klasörü `dataset_ledger` tablosunda **tam 1 satır** alır:
- `dataset` (`PRIMARY KEY`, örn. `"vag/vagdroid"`, `"bmw/bmw-unified-db"`, `"gm/astra-h-public"`)
- `status`:
  - `IN_SQLITE` → Verisi `openlaunch_unified.sqlite` tablolarına yazıldı (**zorunlu kural: `sqlite_rows > 0`**).
  - `ATTACHED_SQLITE` → Dev harici salt-okunur SQLite (`bmw/bmw-unified-db/bmw.sqlite` 653 MB: özet/ECU/anahtar DTC'leri ana DB'de + detay tabloları `UnifiedDb` tarafından `ATTACH` ile doğrudan tek sorguda bağlanır; `ddt4all/ecu-json` 3,5 GB ECU manifesti/DID başlıkları da SQLite'a indekslenir!).
  - `EXTERNAL_TOOL` → Test/emülatör/derleyici aracı (`test_tools/*` vb.; araç verisi değil).
  - `NO_USABLE_DATA` → Denetlendi; ham binary log, `%100` mükerrer, bulut API veya boş stub — **neden işlenmediği `reason` sütununda zorunlu olarak yazar**.
  - `UNLINKED_DATA` → İşlenmemiş gerçek araç verisi (**test/CI bitiş şartı: `COUNT(*) WHERE status='UNLINKED_DATA' == 0`!**).
- `ingestor`, `file_count`, `total_bytes`, `latest_mtime_ns`, `sqlite_rows`, `license`, `reason`, `synced_at`.

---

## 2. WP18-B İle `openlaunch_unified.sqlite` İçine Girecek Tüm Veriler (5 Ajan Taraması + Lokal 238 Klasör)

Yeni Rust parser adacıkları açmak yerine **tamamı modüler Python ingestor'larıyla doğrudan `openlaunch_unified.sqlite` içine** yazılır (`vehicle_verified = 0`, `source` + `license` + `confidence` korunur):

1. **`tools/ingestors/vag.py` (VW Group — 23.000+ yeni kayıt):**
   - Lokal: `vagdroid` (**517 `.lbl`/`.LBL`** — 11 büyük harf `.LBL` dahil! 17.887 ölçüm bloğu, 3.439 adaptasyon, 1.536 kodlama + **19 `.xpl`** long-coding + **4 `.scl`**), `gnits-vag-labels` (3), `vag-blocks` (1), `tumftm-uds-decoder/python_can_recorder/ids.txt` (**211** MEB DID), `meb-ev-can` (193), `vw_eup_carscanner.csv` (34), `VW-ContactorBox.dbc`, `ross-tech`, `vw-flash` (`box_codes.csv`/`dtcs.csv`).
   - Yeni indirilen (`data/vag/wp18_deep_hunt/`): **`vag-uds-ids`** (**90 ODIS `LL_*UDS` TX/RX CAN ID**), **`kanaduchi-vwcoding`** (**205** RU/EN MQB/PQ26/MQB-Evo/PQ35/MLB-Evo/MEB kodlama rehberi), **`simos-high-speed-logger`** (163 Simos18 param), **`mk60ec1-longcode` + `bosch-mk60ec1-builder`** (ABS 18/19-byte bit haritası), **`tumftm-ev-uds-dataset`** (`value_overview.csv` 29 MEB değişkeni).
2. **`tools/ingestors/bmw_mb.py` (BMW 4,88M satır & Mercedes 21 gerçek `.cbf`):**
   - **BMW:** `data/bmw/bmw-unified-db/bmw.sqlite` (653 MB): **3.083 ECU**, **7.683 DID** (`v_did`), **192.250 İngilizce + tekil SGBD DTC özeti** ve **2.674 `fdl_code`** doğrudan ana SQLite'a + `UnifiedDb` içinde tam 653 MB `bmw.sqlite` read-only `ATTACH` (`121.615 job` / `120.186 coding_variant` detayları için) + `bmw-pid-data/*.csv` (**1.996** B48/B58/N55/N63/S55/S63 PID) + `gtsulaia-bimmercode` (9.876 F/G hex DTC).
   - **Mercedes:** `data/mercedes/wp18_deep_hunt/mercedes-mcp/cbf/` altındaki **21 gerçek `.cbf`** dosyasını lokal `cbf-core`/`CBFParser` ile çözüp tüm ECU/DID/DTC/coding tablolarını SQLite'a yazar + `enrichment.json` (**4.546** EN/DE/RU coding açıklaması) + `mbux-port` (**1.931** CAN frame) + `w203-canbus` (**985** CAN frame) + `vs30-dbc` + `w246`/`mblink`/`sprinter`.
3. **`tools/ingestors/honda_hkmc.py` (Honda 164K satır & Hyundai/Kia GDS 2.975 ECU):**
   - **Honda:** `hondascan.db` (20,43 MiB): **36.000 DTC** (`5.509` tekil SAE+altkod / `8.325` Honda kodu), **25.833 CAN sinyal parçası** (`9.987` sembol + formüller), **182 sistem**, **16.031 ECU** doğrudan `openlaunch_unified.sqlite` içine!
   - **Hyundai/Kia:** `data/hyundai/gds4all/` (**2.975 ECU XML**, **80 model** [i10/i20/i30/Tucson/Elantra/Accent/Getz/Sportage/Ceed/Rio/Cerato], **5.705 tekil DTC**, **5.715 tekil canlı veri tanımı / 114.309 düğüm**, case-insensitive `.lut`/`.LUT`/`.luT`; `DTC-CZE.xml` karantina, `KindOfVehicles.xml` EUC-KR; `actuationtestnode` salt-okunur) + `uds-address` (2021 Hyundai i20 13 UDS ECU) + `kona-ev-dbc` + 14 HKMC WiCAN + `jejusoul-hkmc-evs`.
4. **`tools/ingestors/suzuki_fiat_ford_toyota.py`:**
   - **Suzuki + Fiat MultiJet:** `suzuki-passthru-pro` yalnız 5 salt-okunur header (**+4.829 yeni DTC**, **+7.113 YENİ TÜRKÇE `tr` DTC açıklaması** → `dtcs` + `translations`, **6.332 canlı PID**, **4.053 ECU kimliği**, **1.633 model**; Fiat `D13A`/`D19AA`/`D20AA`/`Z13DT` etiketli; `active_tests`/`utilities` hariç!) + **`bosch-edc16c39-cf5-kwp2000`** (50 LID + 5 blok + 179 aktif LID + `1800FF00` DTC matrisi).
   - **Ford/Mazda & Toyota:** `libretuner-mazda/codes.xml` (**6.665 DTC** + 50 ECU), `cyanlabs` (55 modül/221 blok), `asbuilt-explorer` (1.656 satır), `asbuilt-browser` (87 modül), `synemu3`; Toyota `pids` (**2.792 XA50 + 405 Prius + 40 logger**), `yaris-xp90-repair` (93 DTC), `etnga-obd`, `wican-profiles/{toyota,ford,mazda}`.
5. **`tools/ingestors/global_ev_auto.py` (`Auto-Sniffer` + Tüm Kalan Lokal Klasörler):**
   - **`css-vehicle-can-dbc-files`:** 806 araç / 66 marka / 917 DBC / **133.589 UDS isteği / 205.670 sinyal** (tekilleştirilmiş ECU+DID+sinyal şemasıyla SQLite boyutu şişirilmeden!).
   - **`ovms-vehicles`** (621 `poll_pid_t` / 30 EV), **`evdash`** (10 EV), **`byd-pid-list`** (16), **`mg-ev-obd-pid`** (104-PID CSV), **`provrb-obdium/model-pids.sqlite`** (127 Opel/GME `22xxxx` PID).
   - **Gözden kaçan tüm kalan lokal klasörler + mevcut Rust-only klasörler:** `ddt4all/ecu-json` (5.674 ECU manifest başlığı + protokol/adres özeti, 120 sn cold-load olmadan SQLite'ta!), `obdb` (851 repo özeti), `opendbc`, `automotive9`, `obdex`, `gm/{astra-h-public,gocan,car-can-message-db}`, `stellantis/{fiatmon,alfix}`, `global/volvo-{v50-can,ddd,can}`, `nissan/{howroyd-elevate,nisprog}`, `renault/cansee`, `ford/{van-hack-transit,fiesta-mk5-ms-can,mazda3-canbus}`, `global/{rusefi-oem-docs,todrobbins-dtcdb,karlyamashita-can,talking-with-cars}`, `staged/{troublecodes_net,gists}`, `hyundai/ioniq5-torque-pids`, `toyota/prius-gen{1,2}-torque-pids` → **Auto-Sniffer / özel kural ile tamamı taranır; veri çıkanlar `IN_SQLITE`, çıkmayanlar gerçek nedeni incelenerek `NO_USABLE_DATA` + `reason` olarak `dataset_ledger`'a işlenir!**

---

## 3. Paralel 6 İzole Worktree Planı (Sıfır Çakışma, Sıfır Kopuk CLI Adacığı!)

Her ingestor şeridi **yalnız kendi `tools/ingestors/<ad>.py` modülünü** (standart bir `ingest(data_root) -> NormalizedBatch` arayüzü ve kendi `--selftest` testiyle!) yazar; Rust şeridi ise **yalnız `unified_db.rs`**'i güçlendirir:

| Şerit / Dal | Worktree | Sahip Olduğu Dosyalar | Görev |
| :--- | :--- | :--- | :--- |
| **`wp18b-ingestor-vag`** | `../wt-wp18b-vag` | `tools/ingestors/vag.py` (+ `crates/openlaunch-core/src/oem_vag.rs` 1 satır `.LBL` case-insensitive fix) | Tüm lokal + yeni VAG kaynaklarını (521 `.lbl`/`.LBL`, 19 `.xpl`, 211 MEB DID, 193+34 EV CSV, 90 ODIS `vag-uds-ids`, 205 `kanaduchi-vwcoding`, 163 Simos18, MK60EC1, TUMFTM) normalize batch olarak döndüren eklenti + `--selftest`. |
| **`wp18b-ingestor-bmw-mb`** | `../wt-wp18b-bmw-mb` | `tools/ingestors/bmw_mb.py` | `bmw.sqlite` (3.083 ECU + 7.683 DID + tekil DTC/FDL özeti) + `bmw-pid-data` (1.996 PID) + `bimmercode` + Mercedes **21 gerçek `.cbf`** (`cbf-core`/`CBFParser` ile `data/mercedes/cbf_parsed/` önbelleğine çıkarıp okur) + `enrichment.json` (4.546) + `mbux-port` (1.931) + `w203-canbus` (985) + `vs30-dbc` + `w246`/`mblink`/`sprinter` + `--selftest`. |
| **`wp18b-ingestor-honda-hkmc`** | `../wt-wp18b-honda-hkmc` | `tools/ingestors/honda_hkmc.py` | `hondascan.db` (36K DTC / 25.8K sinyal / 16K ECU) + `gds4all` (2.975 ECU XML, 5.705 DTC, tekil canlı veri tanımları, case-insensitive LUT, EUC-KR + `DTC-CZE.xml` karantina) + `uds-address` (2021 i20) + `kona-ev-dbc` + HKMC EV profilleri + `--selftest`. |
| **`wp18b-ingestor-fiat-ford-toyota`** | `../wt-wp18b-fiat-ford-toyota` | `tools/ingestors/suzuki_fiat_ford_toyota.py` | `suzuki-passthru-pro` 5 salt-okunur header (+4.829 yeni DTC, **+7.113 yeni Türkçe DTC**, +6.332 canlı PID, Fiat MultiJet etiketli) + `bosch-edc16c39-cf5-kwp2000` (50+179 LID + DTC matrisi) + Ford/Mazda (`libretuner` 6.665 DTC, `cyanlabs`, `asbuilt-*`) + Toyota (`pids` 2.792 XA50 + Prius, `yaris-xp90`, `etnga-obd`, `ddb2cat` BYO kancası) + `--selftest`. |
| **`wp18b-ingestor-autosniff`** | `../wt-wp18b-autosniff` | `tools/ingestors/global_ev_auto.py` | **Otomatik Format Koklayıcı (`Auto-Sniffer`: `.dbc`, `.lbl`/`.xpl`, DTC/PID `.json`/`.csv`/`.tsv`/`.txt`, OBDb, `.odx`, `.md`)** + `css-vehicle-can-dbc-files` (tekilleştirilmiş 806 araç / 917 DBC / UDS sinyal seti) + `ovms-vehicles` + `evdash` + `byd-pid-list` + `mg-ev-obd-pid` + `provrb-obdium/model-pids.sqlite` + `ddt4all` hafif ECU manifesti + kalan tüm lokal klasörler (`gm/astra-h-public`, `stellantis/fiatmon`, `volvo-*`, `ford/van-hack-transit`, `nissan/howroyd-elevate`, `renault/cansee`, vb.) + `--selftest`. |
| **`wp18b-rust-ssot`** | `../wt-wp18b-rust-ssot` | `crates/openlaunch-core/src/unified_db.rs` | (1) `dataset_ledger` sorgulama + **`check_data_freshness(data_dir)` (2 ms Stale/Unindexed klasör algılayıcı)**, (2) Mevcutsa `data/bmw/bmw-unified-db/bmw.sqlite` dosyasını read-only `ATTACH` ederek derin BMW job/coding aramasını aynı `UnifiedDb` içine birleştirme, (3) Birleşik filtreli arama (`search_unified(query, brand_filter, kind_filter, limit)`), (4) Tam birim testleri. |

---

## 4. Seri Entegrasyon Fazı (`tools/sync_data.py` + Tek CLI Akışı)

1. 6 dalı `main`'e merge et.
2. **`tools/sync_data.py`** orkestratörünü yaz ve `tools/build_unified_sqlite.py` ile birleştir:
   - Tüm `tools/ingestors/*.py` eklentilerini + `auto_sniffer`'ı çalıştırır,
   - Diskteki **tüm `data/<top>/<dataset>` klasörlerini (238+/238+)** tarar, `tools/data_tags.json` ile mutabakat yapar ve `openlaunch_unified.sqlite` içine **`dataset_ledger`** tablosunu yazar,
   - Yeni indirilen bir klasör gelecekte `data/` altına atıldığında **otomatik olarak `auto_sniffer` tarafından SQLite'a indekslenir**; eğer 0 kayıt çıkar ve `data_tags.json`'da gerekçesi yoksa `--strict` modunda anında hata verir!
3. **`crates/openlaunch-cli/src/main.rs` & Web GUI Tek-Kaynak Bağlantısı:**
   - `openlaunch-cli search <sorgu> [--brand <marka>] [--kind <tür>] [--limit N]` → doğrudan `UnifiedDb` üzerinden **tüm 238+ veri setini tek seferde `<5 ms`'de** arar!
   - `openlaunch-cli data-status` → `dataset_ledger` mutabakat özeti + `check_data_freshness` sonucu (`IN_SQLITE`, `ATTACHED_SQLITE`, `EXTERNAL_TOOL`, `NO_USABLE_DATA`, `UNLINKED_DATA=0` ve yeni/bayat klasör varsa uyarı!).
   - `openlaunch-cli data-sync [--strict]` → `python3 tools/sync_data.py` çalıştırıp `openlaunch_unified.sqlite`'ı tek komutla günceller!
   - `dtc-code`, `health`, `identify` ve Web GUI `/api/unified/search` uç noktaları otomatik olarak bu yeni zenginleşmiş `openlaunch_unified.sqlite`'ı kullanır ve yeni/işlenmemiş `data/` klasörü varsa JSON/UI çıktısında `stale_data_warning` alanı gösterir!
4. Doğrulama:
   - `python3 tools/sync_data.py --strict` → **`UNLINKED_DATA = 0`**, **diskteki klasör sayısı == `dataset_ledger` satır sayısı**, tüm `IN_SQLITE` satırlarında `sqlite_rows > 0`, tüm `!= IN_SQLITE` satırlarında `reason` dolu!
   - **Canlı yeni-dosya testi (`test_unified_sqlite.py` içinde):** Geçici/örnek yeni bir `.dbc` veya `.csv` klasörü simüle edildiğinde `check_data_freshness`'in bunu anında yakaladığı ve `auto_sniffer`'ın tek komutla SQLite'a indeksleyip `search` ile buldurduğu otomatik testle kanıtlanır!
   - `cargo test --workspace --offline --locked`, `cargo clippy --workspace --all-targets --offline --locked -- -D warnings`, `cargo build --workspace --release --offline --locked`, `tools/data_inventory.py --strict`, `tools/run_cross_tests.py` (0 FAIL).

---

## 5. OpenCode için Hazır WP18-B `/goal` Prompt'u (WP18-A Bittikten Sonra Yapıştırılır)

```text
/goal WP18-B Tek Doğruluk Kaynağı (Single Source of Truth: data/ -> tools/sync_data.py + auto-sniffer -> openlaunch_unified.sqlite -> UnifiedDb & CLI search/data-sync/data-status) mimarisini kur ve tüm lokal/yeni indirilen 238+ veri setini UNLINKED_DATA=0 mutabakatıyla entegre et (docs/WP18B_DATA_GOLDMINE_PLAN.md ve AGENTS.md kurallarına göre).

Ön koşul: WP18-A `main` üzerinde tamamlanmış olmalı. Önce commit edilmemiş araştırma/plan dosyalarını (`AGENTS.md`, `.agents/skills/automotive-deep-hunt/SKILL.md`, `docs/WP18_HUNT_*.md`, `docs/WP18B_DATA_GOLDMINE_PLAN.md`) tek commit olarak `main`'e al; `cargo test --workspace --offline --locked` yeşil olduğunu doğrula.

Kesin Mimari ve Güvenlik Kuralları:
1. TEK DOĞRULUK KAYNAĞI (`openlaunch_unified.sqlite`): Yeni veri setleri için kopuk Rust CLI adacıkları (`vag_wp18.rs`, `suzuki_local.rs` vb.) YAZMA! Tüm veriler modüler Python ingestor'ları (`tools/ingestors/*.py`) + otomatik format koklayıcı (`auto_sniffer`) ile doğrudan `data/openlaunch_unified.sqlite` içine yazılacak ve Rust tarafında tek `UnifiedDb` (`crates/openlaunch-core/src/unified_db.rs`) üzerinden `openlaunch-cli search`, `dtc-code`, `health`, `identify`, `data-status`, `data-sync` ve Web GUI `/api/unified/search` tarafından okunacak!
2. Kişisel ve ticari-dışı proje (`AGENTS.md` §5): gitignored `data/` altındaki tüm lokal verileri (`CC-BY-NC-4.0`, `proprietary-local-only`, lisanssız GitHub repoları, `bmw.sqlite`, `hondascan.db`, `gds4all`, `mercedes-mcp/cbf/`) kullan; upstream verileri ASLA git'e commit etme; her satırda `source`, `license`, `confidence` ve `vehicle_verified: false` (`0`) koru.
3. Salt-okunur kilit (`--mode real`, MCP, `0x10 0x02` blok) ASLA gevşetilmez; `suzuki_active_tests.generated.h` / `suzuki_utilities.generated.h` / yazma / flash / IMA / immobilizer komutları hariçtir.
4. Yeni Rust crate ekleme (`Cargo.toml`/`Cargo.lock` değişmez; `--offline --locked` korunur; `git push` yapma; yeni ağ indirmesi yapma).

Paralel 6 izole git worktree (`wt-wp18b-*`, `docs/WP18B_DATA_GOLDMINE_PLAN.md` §3):
- Her worktree'de `ln -s /home/kemal/Desktop/openlaunch-tr/data data` oluştur; `CARGO_TARGET_DIR` paylaşma.
1. `wp18b-ingestor-vag` (`tools/ingestors/vag.py` + `oem_vag.rs` `.LBL` case-insensitive fix): `vagdroid` 517 `.lbl`/`.LBL` + 19 `.xpl` + 4 `.scl`, `gnits`, `vag-blocks`, `tumftm-uds-decoder/ids.txt` (211), `meb-ev-can` (193), `vw_eup_carscanner.csv` (34), `VW-ContactorBox.dbc`, `vag-uds-ids` (90 ODIS TX/RX), `kanaduchi-vwcoding` (205 rehber), `simos-high-speed-logger` (163), `mk60ec1`, `tumftm-ev-uds-dataset` + `--selftest`.
2. `wp18b-ingestor-bmw-mb` (`tools/ingestors/bmw_mb.py`): `bmw.sqlite` (3.083 ECU + 7.683 DID + tekil DTC + 2.674 `fdl_code` özeti) + `bmw-pid-data` (1.996 PID) + `bimmercode` (9.876 DTC) + Mercedes `mercedes-mcp/cbf/` 21 gerçek `.cbf` (lokal `cbf-core`/`CBFParser` ile `data/mercedes/cbf_parsed/` JSON'a çözüp oku) + `enrichment.json` (4.546) + `mbux-port` (1.931) + `w203-canbus` (985) + `vs30-dbc` + `w246`/`mblink`/`sprinter` + `--selftest`.
3. `wp18b-ingestor-honda-hkmc` (`tools/ingestors/honda_hkmc.py`): `hondascan.db` (36K DTC / 25.8K sinyal / 182 sistem / 16K ECU) + `gds4all` (2.975 ECU XML, 5.705 tekil DTC, tekil canlı veri tanımları, case-insensitive LUT, `DTC-CZE.xml` karantina, `KindOfVehicles.xml` EUC-KR) + `uds-address` (2021 i20 13 ECU) + `kona-ev-dbc` + HKMC WiCAN/JejuSoul + `--selftest`.
4. `wp18b-ingestor-fiat-ford-toyota` (`tools/ingestors/suzuki_fiat_ford_toyota.py`): `suzuki-passthru-pro` 5 salt-okunur header (+4.829 yeni DTC, +7.113 yeni Türkçe `tr` DTC açıklaması, +6.332 canlı PID, Fiat MultiJet D13A/D19AA/D20AA/Z13DT etiketli) + `bosch-edc16c39-cf5-kwp2000` (50+179 LID + `1800FF00` DTC matrisi) + Ford/Mazda (`libretuner-mazda/codes.xml` 6.665 DTC, `cyanlabs`, `asbuilt-*`) + Toyota (`toyota/pids` 2.792 XA50 + Prius, `yaris-xp90-repair`, `etnga-obd`, `ddb2cat` BYO kancası) + `--selftest`.
5. `wp18b-ingestor-autosniff` (`tools/ingestors/global_ev_auto.py`): Otomatik Format Koklayıcı (`auto_sniffer`: `.dbc`, `.lbl`/`.xpl`, DTC/PID `.json`/`.csv`/`.tsv`/`.txt`, OBDb, `.odx`, `.md`) + `css-vehicle-can-dbc-files` (tekilleştirilmiş 806 araç / 917 DBC / UDS sinyalleri) + `ovms-vehicles` (621 poll) + `evdash` + `byd-pid-list` + `mg-ev-obd-pid` + `provrb-obdium/model-pids.sqlite` (127 GME PID) + `ddt4all` hafif ECU manifesti + gözden kaçan tüm kalan lokal klasörler (`gm/astra-h-public`, `gm/gocan`, `stellantis/fiatmon`, `stellantis/alfix`, `global/volvo-*`, `nissan/howroyd-elevate`, `renault/cansee`, `ford/van-hack-transit`, `ford/fiesta-mk5-ms-can`, `global/rusefi-oem-docs`, `global/todrobbins-dtcdb`, `staged/troublecodes_net`, `hyundai/ioniq5-torque-pids`, `toyota/prius-*`) + `--selftest`.
6. `wp18b-rust-ssot` (`crates/openlaunch-core/src/unified_db.rs`): `dataset_ledger` okuyucu, `check_data_freshness(data_dir)` (2 ms yeni/değişmiş `data/*/*` algılayıcı), mevcutsa `bmw.sqlite` read-only `ATTACH` köprüsü, filtreli `search_unified(query, brand, kind, limit)` ve birim testleri.
- Subagent'lar `main.rs`, `tools/build_unified_sqlite.py`, `tools/data_tags.json`, `tools/data_inventory.py`, `PLAN.md`, `AGENTS.md` dosyalarına DOKUNMAZ.

Seri entegrasyon ve mutabakat (ana ajan):
1. 6 dalı `main`'e merge et.
2. `tools/sync_data.py` orkestratörünü kur ve `tools/build_unified_sqlite.py` ile bağla: tüm ingestor'ları + `auto_sniffer`'ı çalıştırıp `openlaunch_unified.sqlite` ve içindeki `dataset_ledger` tablosunu (diskteki TÜM `data/<top>/<dataset>` klasörleri = 238+/238+ birebir mutabakat; `IN_SQLITE` -> `sqlite_rows > 0`; `!= IN_SQLITE` -> zorunlu `reason`; `UNLINKED_DATA == 0`) atomik olarak üretsin.
3. `crates/openlaunch-cli/src/main.rs` içine `openlaunch-cli search <q> [--brand B] [--kind K]`, `openlaunch-cli data-status` ve `openlaunch-cli data-sync [--strict]` komutlarını ekle (MCP salt-okunur whitelist: `search`, `data-status`); `dtc-code`, `health`, `identify` ve Web GUI `/api/unified/search` akışlarında `check_data_freshness` uyarısını (`stale_data_warning`) aktif et.
4. `tools/test_unified_sqlite.py` içine hem 238+/238+ `dataset_ledger` mutabakat testini hem de **"yeni indirilen örnek klasörü `check_data_freshness` yakalar -> `sync_data.py` otomatik SQLite'a indeksler -> `search` bulur"** uçtan uca regresyon testini ekle ve çalıştır!
5. `python3 tools/sync_data.py --strict`, `python3 -B tools/data_inventory.py --strict`, `python3 tools/test_unified_sqlite.py`, `cargo test --workspace --offline --locked`, `cargo clippy --workspace --all-targets --offline --locked -- -D warnings`, `cargo build --workspace --release --offline --locked` ve `data/test_tools/.venv/bin/python tools/run_cross_tests.py` (0 FAIL) doğrula.
6. `PLAN.md` (§12.18) ve `README.md`/`README.tr.md` güncelle; geçici `wt-wp18b-*` worktree'lerini kaldır; yeni toplam SQLite satır sayılarını ve `238+/238+` `dataset_ledger` mutabakat tablosunu raporla (`git push` yapma).
```
