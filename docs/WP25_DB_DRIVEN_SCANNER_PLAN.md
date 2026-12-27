# WP25 — DB-Destekli Gerçek ECU Topoloji Tarayıcısı (`scan --from-db`, `health --from-db`, `live-db`)

> **Tarih:** 2026-12-27  
> **Başlangıç noktası (`main`):** `ec89de3` (`1,65 GB` SQLite, `333K` DTC, `571K` DID/PID, `63,8K` ECU, `89,6K` kodlama, `85,7K` routine, `33.887` `file_ledger`, `1.000` Rust testi, `92/92` cross `0 SKIP`).  
> **Çözülen temel sorun:** `brands.rs` içindeki sabit simülatör placeholder adresleri (`0x720/0x760/0x7B0/0x7D0`, BMW `0x300..0x370`) yerine `openlaunch_unified.sqlite` içindeki **gerçek marka ECU TX/RX CAN ID haritalarını** ve **gerçek DID/PID formüllerini** doğrudan tarayıcıya bağlamak.

## 5 Paralel İzole Worktree (`wt-wp25-*`)
1. **`wp25-ecu-topology-db`** (`tools/ingestors/wp25_ecu_topology.py` + `crates/openlaunch-core/src/unified_db.rs`):
   - `openlaunch_unified.sqlite` içine (veya `ecus` tablosu üzerinden sorgulanabilir temiz görünüm/tablo olarak) **`ecu_topology`** (`brand, ecu_name, protocol, tx_id, rx_id, addressing [11bit|29bit|bmw_ext], bus, source, license, confidence, vehicle_verified=0`) üretir:
     - **VAG:** 90 gerçek ODIS TX/RX ID (`0x710/0x77A` Gateway, `0x713/0x77D` ABS, `0x70E/0x778` BCM, `0x714/0x77E` Cluster, `0x715/0x77F` Airbag, `0x7E0/0x7E8` Engine, `0x7E1/0x7E9` DSG...)
     - **Fiat / Alfa / Jeep (29-bit):** `18DA10F1→18DAF110` Engine, `18DA40F1→18DAF140` BCM, `18DA28F1→18DAF128` ABS, `18DA18F1→18DAF118` TCM, `18DA01F1→18DAF101` DCU/AdBlue, `18DA60F1→18DAF160` IPC, `18DAC7F1→18DAF1C7` TPMS
     - **Ford:** 20+ gerçek modül (`7E0/7E8` PCM, `726/72E` BCM, `720/728` IPC, `7D0/7D8` APIM, `760/768` ABS, `737/73F` RCM, `730/738` PSCM, `733/73B` HVAC, `724/72C` SCCM, `727/72F` ACM, `706/70E` IPMA...)
     - **PSA (Peugeot / Citroën / DS / Opel CMP):** BSI `752/652`, ABS `6AD/68D`, Engine `6A8/688` + `7E0/7E8`, Airbag `6B2/692`, BMS `6B4/694`, VCU `6A2/682`, MCU `6A6/686`, OBC `590/58F`
     - **Renault / Dacia (`ddt4all`):** Engine `7E0/7E8`, UCH `745/765`, ABS `740/760`, Cluster `743/763`, Airbag `752/772`, EPS `742/762`, HVAC `744/764`
     - **Mercedes (W906/W212/W205):** 18 Sprinter W906 Xentry TX/RX + W212 `7E0/7E8`, `7E1/7E9`, `7E4/7EC`
     - **Hyundai / Kia:** 13 gerçek i20 UDS ECU + `7E0/7E8`, `7E1/7E9`, `7D1/7D9` ABS, `7D2/7DA` Airbag, `7C6/7CE` Cluster, `7A0/7A8` BCM
     - **BMW (`0x6F1` extended + ENET/DoIP):** `0x12` DME, `0x18` EGS, `0x29` DSC, `0x40` FEM/BDC, `0x60` KOMBI, `0x01` ACSM, `0x30` EPS
     - **Toyota / Honda / Opel / Nissan:** gerçek bilinen TX/RX çiftleri (`7E0/7E8`, `7E2/7EA` HV, `7B0/7B8` ABS, `7C0/7C8` Cluster, `750/758` Body vb.)
   - `UnifiedDb::ecu_topology_for_brand(brand)` (marka takma adlarıyla uyumlu!) + birim testleri.
2. **`wp25-scan-from-db`** (`crates/openlaunch-cli/src/main.rs` + `crates/openlaunch-core/src/health.rs`):
   - `openlaunch-cli scan <brand> --from-db` ve `openlaunch-cli health <brand> --from-db`:
     - Placeholder `brands.rs` listesi yerine `UnifiedDb::ecu_topology_for_brand(brand)` ile gerçek ECU TX/RX adreslerini **salt-okunur** (`0x10 0x01`, `0x19 0x02`, `0x22 F190`) tarar; yanıt veren modülleri, DTC'leri (Türkçe açıklamalı!) ve `topology_source: "unified_db"` + `vehicle_verified: false` alanlarını JSON raporlar.
3. **`wp25-live-from-db`** (`crates/openlaunch-cli/src/main.rs` + `crates/openlaunch-core/src/unified_db.rs`):
   - `openlaunch-cli live-db <brand> <query_or_did> [samples] [--ecu-tx <hex> --ecu-rx <hex>]`:
     - `openlaunch_unified.sqlite` içindeki `dids_pids` kayıtlarını (DID/PID hex, ölçek/ofset/formül, birim) doğrudan okuyup salt-okunur UDS `0x22` / KWP `0x21` isteği gönderir ve yanıtı `obd_eval` / ölçek formülüyle decode edip JSON döner (simülatör + gerçek adaptörle çalışır; `--mode real` salt-okunur kilitli!).
4. **`wp25-web-mcp-db-scan`** (`crates/openlaunch-cli/src/main.rs`):
   - Web GUI'ye `/api/unified/topology?brand=<b1>` salt-okunur uç noktası + UI'da **"DB Topoloji ile Tara (`scan --from-db`)"** ve **"DB Canlı Veri (`live-db`)"** aksiyonları; MCP salt-okunur whitelist'e `topology` eklenir (token + Origin + loopback + read-only kilitleri değişmez).
5. **`wp25-cross-sim-tests`** (`tools/test_unified_sqlite.py` + `tools/cross_suites/` + Rust integration testleri):
   - `scan <brand> --from-db`, `health <brand> --from-db` ve `live-db` akışlarını simülatör + ELM/SLCAN loopback üzerinde uçtan uca doğrula (hem 11-bit VAG/Ford/Renault hem 29-bit Fiat/Alfa!).

## Kurallar & Güvenli Push
- Yeni Rust crate yok (`Cargo.toml`/`Cargo.lock` sabit, `--offline --locked`).
- `--mode real`, MCP salt-okunur kilitleri ve `0x10 0x02` bloğu ASLA gevşetilmez; tüm kayıtlar `vehicle_verified = 0`.
- `docs/WP25_HUNT_*.md` ve `docs/WP25_LAUNCH_GAP_ANALYSIS.md` dosyalarına DOKUNMA (2 Antigravity alt ajanı paralel çalışıyor).
- Doğrulama: `sync_data.py --strict` (`UNLINKED_DATA=0`, `unaccounted_data_files=0`), `data_inventory.py --strict`, `test_unified_sqlite.py`, `cargo test/clippy/build --release --offline --locked`, `run_cross_tests.py` (`0 FAIL, 0 SKIP`), `PLAN.md` (§12.26), `git ls-files data/` == `0` → `git push origin main`.
