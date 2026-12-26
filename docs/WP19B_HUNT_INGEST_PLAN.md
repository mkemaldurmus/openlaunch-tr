# WP19-B — 4 Antigravity Deep-Hunt Bulgularını Tek Doğruluk Kaynağına (`openlaunch_unified.sqlite`) Alma Planı

> **Kaynak raporlar (2026-12-26):**
> - [WP19_HUNT_VAG.md](WP19_HUNT_VAG.md) (`19,4 MB` → `data/vag/wp19_deep_hunt/`)
> - [WP19_HUNT_FIAT_OPEL.md](WP19_HUNT_FIAT_OPEL.md) (`17,7 MB` → `data/{gm,stellantis}/wp19_deep_hunt/`)
> - [WP19_HUNT_REN_FORD_TOY.md](WP19_HUNT_REN_FORD_TOY.md) (`78,0 MB` → `data/{renault,ford,nissan}/wp19_deep_hunt/`)
> - [WP19_HUNT_MB_TR.md](WP19_HUNT_MB_TR.md) (`2,7 MB` → `data/{mercedes,bmw,global}/wp19_deep_hunt*/`)

## Hedef
`WP19` tamamlandığında, yukarıdaki 4 raporda doğrulanan **~118 MB** yeni veri + **sıfır indirmeli dev lokal altın madenleri** (`ddt4all/ecu-json` 913K `télécodage` yazma isteği özeti, `ross-tech`/`carscanner`/`kanaduchi` `audi`/`skoda`/`seat`/`cupra` alt-marka etiketleri, `vw-flash` DTC/`box_code`) tek `data/openlaunch_unified.sqlite` boru hattına (`tools/ingestors/*.py` + `tools/sync_data.py --strict`, `UNLINKED_DATA == 0`) alınacaktır.

## 5 Paralel İzole Worktree (`wt-wp19b-*`)
1. **`wp19b-vag-subbrands`** (`tools/ingestors/vag_wp19b.py` + `--selftest`):
   - `ross-tech/procedures_and_coding.json`, `carscanner_coding_guides.json`, `kanaduchi-vwcoding/docs/` içinden `audi`/`skoda`/`seat`/`cupra`/`dsg`/`mqb` alt-marka kodlama etiketleri
   - `vw-flash/data/{dtcs,box_codes}.csv` (`657` DTC + `435` box code)
   - `data/vag/wp19_deep_hunt/` (`sgo-reader` 5 `.sgo` fixture, `unpacksgo` 10 ECU bellek haritası, `ergissvag-can-esp32` TP 2.0/UDS ref, `dq250-mqb-bench-flash` salt-okunur ref; `Wal33D/dtc-database` **mükerrer olduğu için tekrar içe aktarılmaz**)
2. **`wp19b-gm-fiat-tofas`** (`tools/ingestors/gm_fiat_wp19b.py` + `--selftest`):
   - `hjtrbo/GM-ECU-Simulator`: `Mode22Library.bin` (`+567/604` **yeni** Opel/GMW3110 `0x22` PID), `Mode1ALibrary.bin` (`37/37` yeni `0x1A` DID), `Mode01Library.bin` (39), `Mode22LibraryFord.bin` (237 bonus Ford), `Gmw3110DidNames.cs` (44 isim) — **`Gm5BytePasswords.bin` KESİNLİKLE HARİÇ!**
   - `intilinux-eng/iaw-scan-3`: 5 Magneti Marelli sınıfı, **46** 6-bayt ISO ID (**4 TOFAŞ Türkiye kaydı** dahil) + 187 çok dilli hata/etiket dizesi
   - `TimKritikos/opencom`: OP-COM referans notu
3. **`wp19b-ren-ford-nissan`** (`tools/ingestors/ren_ford_nissan_wp19b.py` + `--selftest`):
   - **`data/ddt4all/ecu-json/`** (5.674 JSON) offline **télécodage/konfigürasyon özeti** (`proxi_coding`: Renault/Dacia/Nissan `0/1/3` açığını kapatır; cold-load guard korunur!)
   - `zoeweb` (169 CSV / 67.842 satır), `Renault_Studio` (147 DTC + `ecu_definitions.json`)
   - `openRS_` (`forscan_modules.json` 20 modül / 1.148 PID, `combined_catalog.json` 217 PID, `dtc_database.json` 873 DTC), `FocusIPCCtrl` (`can_sym.h`)
   - `openconsult` / `PiConsult` / `nissan-qashqai-can-info` / `Arduino-Nissan-Consult-Library`
4. **`wp19b-mb-bmw-tr`** (`tools/ingestors/mb_bmw_tr_wp19b.py` + `--selftest`):
   - `jglim/UnlockECU` (`db.json`: **3.039** kayıt / **2.237** tekil ECU / W204–W223–W906 → `seedkey_refs: mercedes=0` kapanır, yalnız referans metadata!)
   - `kdrcoding/bmw-esys-cheat-sheet` (**+1.314** net-yeni FDL etiketi / 156 ECU)
   - `nebigoktug/obd-dashboard` (`dtc_tr.tsv` — 269 doğal TR OBD-II açıklaması, sözlük zenginleştirme)
5. **`wp19b-verify-ledger`** (`tools/test_unified_sqlite.py` + `tools/data_tags.json` + `docs/DATA_INVENTORY_REPORT.md`):
   - Tüm yeni `wp19_deep_hunt` klasörlerini `dataset_ledger` ve `data_tags.json` ile mutabıklaştır (`UNLINKED_DATA == 0`).
   - Yeni WP19-B regresyon testleri (Opel GMW3110 PID, TOFAŞ IAW ISO ID, Mercedes `UnlockECU` `seedkey_refs`, BMW +1.314 FDL, Renault `ddt4all` coding özeti, VAG alt-marka etiketleri).

## Güvenlik ve Doğrulama
- Tüm satırlarda `source`, `license`, `confidence`, `vehicle_verified: 0`.
- `Gm5BytePasswords.bin` ve tüm yazma/flash/güvenlik şifreleri **kesinlikle hariç**.
- Doğrulama: `sync_data.py --strict`, `data_inventory.py --strict`, `test_unified_sqlite.py`, `cargo test/clippy/build --release --offline --locked`, `run_cross_tests.py` (0 FAIL). `git push` yok.
