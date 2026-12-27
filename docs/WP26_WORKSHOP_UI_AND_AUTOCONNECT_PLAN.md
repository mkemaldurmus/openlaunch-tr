# WP26 — Workshop Topoloji Ağacı Web UI, Ön/Son Tarama Raporu, Tek-Tık `auto-connect`, Taşınabilir Paket & WP25 Topoloji/Chery Entegrasyonu

> **Tarih:** 2026-12-27  
> **Dayanak:** [WP25_LAUNCH_GAP_ANALYSIS.md](WP25_LAUNCH_GAP_ANALYSIS.md) (#1 `WP26-A` + #2 `WP26-B`) ve [WP25_HUNT_TOPOLOGY_CHERY_MG.md](WP25_HUNT_TOPOLOGY_CHERY_MG.md).  
> **Güvenlik:** **%100 salt-okunur (`--mode real`, MCP, `0x10 0x02` blok sabit)**, yeni Rust crate yok (`Cargo.toml`/`Cargo.lock` sabit, `--offline --locked`), tüm yeni kayıtlar `vehicle_verified: 0`.

## 5 Paralel İzole Worktree (`wt-wp26-*`)
1. **`wp26-topology-tree-ui`** (`crates/openlaunch-cli/src/main.rs` — Web GUI):
   - Renkli **Multi-ECU Topoloji Ağacı** (Yeşil = Temiz, Kırmızı = Arıza var, Sarı = SGW/NRC, Gri = Yanıt yok) — `/api/unified/topology` ve `scan --from-db` çıktısıyla beslenir.
   - ECU tıklayınca detay (DTC'ler + Türkçe açıklama + canlı DID okuma kısayolu) + 4–8 kanallı canlı grafik & CSV dışa aktarma (vanilla HTML/SVG/Canvas, sıfır npm/harici bağımlılık, token+Origin+loopback korumalı).
2. **`wp26-pre-post-report`** (`crates/openlaunch-core/src/health.rs`, `crates/openlaunch-cli/src/main.rs`):
   - `openlaunch-cli report-diff <before.json> <after.json> <out.html>` — **Ön Tarama vs. Son Tarama Türkçe Müşteri HTML Raporu** (çözülen DTC'ler, kalan DTC'ler, VIN, marka, tarih, `vehicle_verified` rozeti; Web API'de `reports/` dizinine hapis).
3. **`wp26-auto-connect`** (`crates/openlaunch-core/src/auto_detect.rs`, `crates/openlaunch-cli/src/main.rs`):
   - Tek tık **`openlaunch-cli auto-connect`**: `ports` (`vLinker FS USB` / `OBDLink EX` / FTDI VID:PID önceliklendirmesi!) + `adapter_doctor` + `auto_detect` VIN + canlı **SGW/SFD uyarısı** (`12+8` FCA, `16+32` Renault, VAG SFD) tek JSON çıktısında.
4. **`wp26-turkey-core-bundle`** (`tools/build_turkey_core_db.py`, `tools/package_portable.py` + `--selftest`):
   - İsteğe bağlı **~200 MB Türkiye Çekirdek SQLite dilimi** (en yaygın 14 TR markası + tüm `ecu_topology` + tüm Türkçe DTC'ler + FTS5) + taşınabilir Linux/Windows paketleyici (Python stdlib, sıfır pip bağımlılığı).
5. **`wp26-ingest-wp25-topology-chery`** (`tools/ingestors/wp25_topology_chery.py` + `--selftest`):
   - `data/global/wp25_deep_hunt/` (`dash_t7` 7 Chery TX/RX ECU + 87 UDS `0x22` DID, `jaecoo-j5-wican` 40 UDS / 61 sinyal, `Chery-eq1-bms`, `scapy/gmlan.py`) + [WP25_HUNT_TOPOLOGY_CHERY_MG.md](WP25_HUNT_TOPOLOGY_CHERY_MG.md) içindeki doğrulanmış Toyota (`32+7`), Honda (`22`), Opel (GMLAN/Global-B/EMP2), Fiat (`22+`), MG (`21`) `ecu_topology` eklemeleri.
