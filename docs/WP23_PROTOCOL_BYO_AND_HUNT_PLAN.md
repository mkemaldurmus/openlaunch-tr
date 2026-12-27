# WP23 — Protokol (`--tp20`, `--slcan-bitrate`), BYO & Session-Verify Araçları ve 4 WP23 Deep-Hunt Entegrasyonu

> **Tarih:** 2026-12-27  
> **Kaynak raporlar:**
> - [WP23_HUNT_FIAT_FCA.md](WP23_HUNT_FIAT_FCA.md) (`data/stellantis/wp23_deep_hunt/` — Fiat Fiorino MJD 6F3, Ducato X250, Iveco Daily 546 msg DBC, Alfa Giulia/Stelvio 71 UDS DID, Jeep +358 DBC, 5 OEM FMS/ProMaster PDF)
> - [WP23_HUNT_VAG_DEEP.md](WP23_HUNT_VAG_DEEP.md) (`data/vag/wp23_deep_hunt/`, `561,7 MB` — `rusefi-vag-oem-docs` B8/C6 DBC + 4 OEM Excel K-Matrix, `vag-bap-re` 2.234 BAP + 210 MIB2, 13 resmi SSP PDF, 40 MQB/DSG DID, 182 KWP1281 formülü, `DQ250Defs`)
> - [WP23_HUNT_OPEL_REN_PSA.md](WP23_HUNT_OPEL_REN_PSA.md) (`data/{gm,renault,stellantis}/wp23_deep_hunt/`, `~92 MB` — 449 sayfalık Movano B/Master III Bodybuilder PDF, PSA 38 `.nac`/`.cmb` telecoding, `can_confort`/`can_is` DBC, e-CMP 65 CAN, Renault E-Tech 51 BMS DTC, ZE40/ZE50/Twizy, Opel Volt/Insignia AWD/Corsa D)
> - [WP23_HUNT_ASIAN_RISING.md](WP23_HUNT_ASIAN_RISING.md) (`data/{toyota,hyundai,rising,honda}/wp23_deep_hunt/`, `34,9 MB` — lokal `gds4all` **24.779 `<actuationtestnode>` + 7.923 `<addfunction>`** `routines` altını, ilk gerçek Chery/Jaecoo DBC, MG4 EV 261 + 126 PID, BYD DBC/PID, Ioniq 5 CAN-FD DBC, Mazda 6. Nesil 183 msg DBC, Civic FL5 111 sinyal, Prius INF)

## 5 Paralel İzole Worktree (`wt-wp23-*`)
1. **`wp23-proto-tp20-slcan`** (`crates/openlaunch-core/src/{tp20,slcan}.rs`, `crates/openlaunch-cli/src/main.rs`):
   - `tp20.rs` codec/state machine'ini salt-okunur `--tp20` CLI okuma akışına (`tp20-ident` / `tp20-dtc` / sim & CAN transport) bağla + birim/CLI testleri.
   - `--slcan-bitrate 125|250|500` (Lawicel `S4`/`S5`/`S6`, varsayılan `500`) bayrağını ekle (Ford MS-CAN `125k` / Fiat B-CAN / 250k için) + testler.
2. **`wp23-byo-and-verify-cli`** (`crates/openlaunch-cli/src/main.rs`, `tools/byo_import.py`, `crates/openlaunch-core/src/session_log.rs`):
   - `openlaunch-cli byo-import <file|dir>`: Kullanıcının yasal lokal `.odx`/`.pdx`/`.cbf`/`.ddb`/`.lbl` dosyalarını mevcut açık parser'larla (`odxtools`/`CBFParser`/`ddb2cat`/`.lbl`) tek komutla `openlaunch_unified.sqlite`'a (`vehicle_verified: 0`) indeksleyen birleşik BYO köprüsü (+ `--selftest`).
   - `openlaunch-cli verify-session <session.jsonl>`: Gerçek araç oturum kaydındaki ham RX çerçevelerini okuyup hangi SQLite DID/DTC'lerinin pozitif yanıt (`0x62`/`0x59`), hangilerinin NRC (`0x7F`) aldığını JSON raporlayan kanıt aracı (salt-okunur, birim testli).
3. **`wp23-ingest-vag-fiat`** (`tools/ingestors/wp23_vag_fiat.py` + `--selftest`):
   - `data/vag/wp23_deep_hunt/`: `B8_Q5_D4_C7_MLB.dbc`, `audi_c6_acan_497_01.dbc`, 4 OEM Excel K-Matrix (`zipfile`+`xml.etree`), `vag-bap-re` (2.234 BAP + 210 MIB2), `golf7-gtd-dsg-pids` (40 DID), `dq250-defs`, `kline-kwp1281-lib` (182 formül), 13 SSP PDF manifesti.
   - `data/stellantis/wp23_deep_hunt/` (Fiat/FCA kısmı): `iveco-daily` `j1939.dbc` (546 msg), Jeep Wrangler 4xe/DASM/WK-WH DBC'leri (+358 msg), Alfa `BACCAble` (71 UDS DID) + `giulia.json`, Ducato X250, **Fiat Fiorino MJD 6F3** (20 komut), Jeep XJ SCI (+232 DTC), 5 OEM PDF manifesti.
4. **`wp23-ingest-opel-ren-psa`** (`tools/ingestors/wp23_opel_ren_psa.py` + `--selftest`):
   - `data/gm/wp23_deep_hunt/`: `Volt_BMS.dbc`, `charger_ampera.dbc`, `OpenHaldex-C6` (334 ID), Corsa D / Insignia A.
   - `data/renault/wp23_deep_hunt/`: Movano B / Master III 449 s. PDF manifesti, `ZE40.dbc` + `Fluence ZE40.ods` (910 satır), `Zoe Ph2` `.xlsx` (154 satır), `captur_bms_dtcs.csv` (51 E-Tech DTC), `Twizy` (81), `canze-plus/Spring` eksik `*_Fields.csv` satırları.
   - `data/stellantis/wp23_deep_hunt/` (PSA kısmı): `ludwig-v-psa-nac-rcc` **38 `.nac`/`.cmb` UDS telecoding haritası** (`peugeot`/`citroen`/`ds`/`opel` `proxi_coding=0` kapanır!), `can_confort`/`can_is` DBC (74 msg), `Ami/Rocks-e`, `e-CMP` (65 CAN), `peugeot_207.dbc`.
5. **`wp23-ingest-asian-rising`** (`tools/ingestors/wp23_asian_rising.py` + `--selftest`):
   - Lokal `data/hyundai/gds4all/decrypted_xef/`: **24.779 `<actuationtestnode>` + 7.923 `<addfunction>`** → `routines` (`hyundai`/`kia` `routines=0` kapanır! Yalnız read-only referans metadata, `vehicle_verified=0`).
   - `data/{toyota,hyundai,rising,honda}/wp23_deep_hunt/`: `jaecoo_j7_2026.dbc` (Chery/Jaecoo), **MG4 EV 261 + 126 PID** + `MGV2LCharger.dbc`, BYD `byd-h-sma.dbc` / `byd_tang_phev_2015.dbc` / `0x22` PID, `ioniq5-2022.dbc`, `universal-diagnostic-tool` (72 ECU + `hints.json`), `BETSY` Prius INF, `CAN_DBC_6thGenMazda` (183 msg) + Mazda 3 51 PID, `fl5-can-signals` (111), `accord_{2003,2007}_research.dbc`.

## Doğrulama & Güvenli Push
- `python3 -B tools/sync_data.py --strict` (`UNLINKED_DATA == 0`, `unaccounted_data_files == 0`), `data_inventory.py --strict`, `test_unified_sqlite.py`, `cargo test --workspace --offline --locked`, `cargo clippy --workspace --all-targets --offline --locked -- -D warnings`, `cargo build --workspace --release --offline --locked`, `run_cross_tests.py` (`0 FAIL, 0 SKIP`), `PLAN.md` (§12.24).
- Tüm testler yeşil ve `git ls-files data/` == `0` doğrulandıktan sonra `git push origin main`.
