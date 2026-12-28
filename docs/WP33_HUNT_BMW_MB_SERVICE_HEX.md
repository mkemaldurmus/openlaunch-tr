# WP33 Track 4 — BMW / MINI & Mercedes-Benz: Servis / Hex / Rejenerasyon / CBS / Enjektör Kodlama Derin Avı

> **Tarih:** 2026-12-28 | **Ajan:** WP33 Track 4 (BMW / MINI & Mercedes-Benz)
> **Durum:** `vehicle_verified: false` — tüm kayıtlar OEM SGBD doküman metadata'sı / açık repo dokümanı / lokal `data/` madenciliğidir; gerçek ECU veya araç üzerinde doğrulanmamıştır.
> **Güvenlik:** `--mode real` / MCP salt-okunur kapıları değiştirilmedi. `0x2E` / `0x31` / `0x2F` / `0x30` yazma/aktüasyon payload'ları yalnızca referanstır; gerçek araçta `SafetyMode::RealWrite` + VIN yedeği + KOEO/KOER önkoşulları arkasında kalmalıdır.

---

## 1. Lokal `data/` Baz Çizgisi (Phase 1 — Tekrardan Kaçınma)

`data/openlaunch_unified.sqlite` (`mode=ro`) sorgusu (2026-12-28):

| Marka | `dtcs` | `dids_pids` | `routines` | `proxi_coding` | `ecus` | `ecu_topology` | `can_messages` |
|---|---:|---:|---:|---:|---:|---:|---:|
| **bmw** | 100,251 | 42,558 | 70,110 | 20,377 | 32,023 | 1,056 | 13,769 |
| **mini** | 86 | 4,851 | 13 | 2 | 64 | 16 | 157 |
| **mercedes** | 11,109 | 34,097 | 3,711 | 23,832 | 2,372 | 59 | 4,248 |

> Ek not: unified tabloda ayrı `brand='mb'` satırları da var (`dids_pids=2,247`, `routines=294`, `proxi=40`, `ecus=140`). Yukarıdaki Mercedes satırı `mercedes` marka etiketidir.

### 1.1 BMW `routines` kırılımı (70,110 satır — neden hex net-new?)

| `kind` | Satır | İçerik |
|---|---:|---|
| `bmw_sgbd_job` | 39,527 | Yalnız `.prg` iş adı (`ECU:JOB`) — argüman/hex yok |
| `bmw_uds_service` | 22,761 | Yalnız servis token'ı (`$31` / `$2E` / `$14` gibi) — DID/RID yok |
| `bmw_sgbd_doc_job` | 7,468 | Yalnız doküman iş adı (`ECU:JOB`) — argüman/hex yok |
| `uds_routine` / `actuator_test` | 203 / 151 | erdesigns-delphi katalogları (`data/global/erdesigns-delphi-obd`) |

**Lokal envanter (zaten diskte, yeniden indirilmedi):**
- `data/bmw/ediabasx-docs-sgbd/docs/sgbd/*.md`: **2,466 SGBD dokümanı** (commit `b644de8fbfbb4b207f57794e3c7894dc1dc58627`); parse edilen toplam iş sayısı **121,615** (`bmw.sqlite` `job` tablosuyla birebir aynı).
- `data/bmw/bmw-advanced-tools/app/EDIABAS/ECU/`: **2,357 `.prg`** (ör. `d72n47a0.prg`, `D72N47B0.prg`, `D72VDA0A.PRG`, `D73V8RCA.PRG`, `D70BX7A0.PRG`, `D75BX7A0.PRG`; `D83BX7C0.prg` lokal yok).
- `data/bmw/ediabaslib/`: EdiabasLib kaynak + test `.prg`/`.xml` (DPFREG test ağaçları sadece parametrizasyon ağacı; yeni hex yok).
- `data/bmw/wp24_deep_hunt/idrive7-dpf-opf` + `nbtmonitor-diesel/dids.cfg`: DPF/OPF DID'leri (44B8/44BB/44BE/44BF/5372 vb.) hâlihazırda unified'a işlenmiş (ör. `wp24_bmw_dde_dpf_reading`).
- `data/mercedes/wp18_deep_hunt/mercedes-mcp/cbf/`: **yalnız 21 CBF** (`ABR2XT`, `CGW_212`, `IC_204`, `MED177`, `MPC212`, `SAMF_172`, `SAMR_231`, `SIM271DE20`, `VGSNAG2`, `ars310`, `dmfl_212`, `dmfr_212`, `dmrl_212`, `dmrr_212`, `eis_204`, `fscm212`, `hlc166`, `hvac_204`, `pts_212`, `sccm166`, `tslm_204`).
- `data/mercedes/cbf_parsed/`: aynı 21 CBF'nin JSON parse'ı. **CRD3 / OM651 / OM654 CBF'si lokal olarak YOK.**
- `tools/audit_local_hidden_routines.py`: repoda **mevcut değil** (`No such file`); bu yüzden ayrı hidden-routine script'i çalıştırılamadı, yerine SGBD `SG_FUNKTIONEN` tabloları ham olarak tarandı (aşağıdaki bulgular).

### 1.2 Baz çizgide hedef hex ID yoklama (BMW/MINI `routines` + `dids_pids`, `LIKE`)

| ID | `routines` | `dids_pids` | ID | `routines` | `dids_pids` |
|---|---:|---:|---|---:|---:|
| `5F90` | 0 | 0 | `F10C` | 0 | 0 |
| `5F91` | 0 | 0 | `F07B` | 0 | 0 |
| `5FB2` | 0 | 0 | `F082` | 0 | 0 |
| `5FB3` | 0 | 0 | `F09F` | 0 | 0 |
| `F030` | 0 | 0 | `F0A3` | 0 | 0 |
| `F0ED` | 0 | 0 | `F32A` | 0 | 0 |
| `4050` | 0 | 0 | `F32B` | 0 | 0 |
| `404F` | 0 | 0 | `F33A` | 0 | 0 |
| `5FAE` | 0 | 0 | `F33B` | 0 | 0 |
| `5FAF` | 0 | 0 | `F570` | 0 | 0 |
| `5FB4` | 0 | 0 | `F596` | 0 | 0 |
| `40EF` | 0 | 0 | `40AA` | 0 | 0 |
| `F329` | 0 | 0 | `1003` | 0 | 0 |

> `411F`, `412C`, `412D`, `4116`–`4119` gibi bazı OPF DID'leri unified'da **başka anlamlarda** token olarak vardır (`bmw_did` / `delphi_did`); bu yüzden veri seti bunları "token zaten var" diye işaretler, fakat OPF anlam eşlemesi (DME8FF_L/R, DME_BX8) yenidir.

---

## 2. `url_ledger.py check` Denetim Tablosu (WP29 §7)

> `url_ledger.py sync` **çalıştırılmadı** (DB yazma yasak). Aşağıdaki durumlar `check` çıktısıdır. Paralel başka bir ajanın `sync` çağrısı, ilk `NEW_URL` verilen `grep.app/api/search` ve `api.github.com/search/repositories` kayıtlarını sonradan `SKIP (CHECKED_NO_DATA)` yapmıştır; biz bu URL'leri ilk kontrolde `NEW_URL` iken bir kez çağırdık.

### 2.1 SKIP — yeniden taranmadı, lokal kopya kullanıldı

| URL | check sonucu | Aksiyon |
|---|---|---|
| `https://github.com/emdzej/ediabasx-docs-sgbd` | SKIP, DOWNLOADED_INGESTED, rows=12405 | Lokal `data/bmw/ediabasx-docs-sgbd` (commit `b644de8f…`) yeniden kullanıldı |
| `https://github.com/uholeschak/ediabaslib` | SKIP, DOWNLOADED_TOOL_OR_REF, rows=0 | Lokal `data/bmw/ediabaslib` (commit `bb11b118…`) incelendi |
| `https://github.com/Matrix-aas/mercedes-mcp` | SKIP, DOWNLOADED_INGESTED, rows=67498 | Lokal `data/mercedes/wp18_deep_hunt/mercedes-mcp` (commit `7b745016…`) |
| `https://github.com/jglim/CaesarSuite` (+ `/discussions/1`) | SKIP, CHECKED_NO_DATA, rows=0 | Yeniden taranmadı |
| `https://github.com/rnd-ash/OpenVehicleDiag` | SKIP, CHECKED_NO_DATA, rows=0 | Yeniden taranmadı; local `CBFParser` hedef şema için not edildi |
| `https://github.com/HadiCherkaoui/klartext` | SKIP, DOWNLOADED_INGESTED, rows=34 | Yeniden taranmadı |
| `https://github.com/mercedes-benz/ardep` | SKIP, CHECKED_NO_DATA, rows=0 | Yeniden taranmadı (tree yine de API ile teyit edildi: hardware platform, CBF/SMR-D yok) |

### 2.2 Tüm `NEW_URL` URL'leri (ilk kontrol; eylem/sonuç)

| URL (canonical) | İlk check | Eylem / sonuç |
|---|---|---|
| `https://api.github.com/search/repositories` | NEW_URL (şimdi SKIP) | GitHub repo aramaları (`mercedes+cbf`, `mercedes+smr-d`, `bmw+sgbd`, `bmw+prg+ediabas`, `mercedes+ediabas`, `ista`, `vediamo`, `xentry`, `dts+monaco`, `cbf+parser`, `mercedes+diagnostic`, `mercedes+coding`, `cdid3`, `crd3+mercedes`, `cbf+mercedes`, `xentry+files`) |
| `https://grep.app/api/search` | NEW_URL (şimdi SKIP) | 4 sorgu denendi; JSON yerine anti-bot/HTML döndü → Dead-End |
| `https://github.com/search` | NEW_URL | Kullanılmadı (login/code-search; grep.app denendi) |
| `https://gitlab.com/search` | NEW_URL | Kullanılmadı; GitLab API tercih edildi |
| `https://codeberg.org/explore/repos` | NEW_URL | Kullanılmadı; Codeberg API denendi |
| `https://gitlab.com/api/v4/projects` | NEW_URL (ilk çağrı) | `search=mercedes+cbf` → `[]`; diğer `vediamo/xentry/cbf` sorguları ledger'da SKIP olduğu için atlandı |
| `https://codeberg.org/api/v1/repos/search` | NEW_URL | `mercedes cbf` → rate-limit/not processed (anti-abuse) |
| `https://archive.org/advancedsearch.php` | NEW_URL | 6 sorgu (`mercedes cbf`, `vediamo`, `smr-d`, `crd3 mercedes`, `xentry cbf`, `cbf mercedes-benz`): ilgili CBF/SMR-D yok |
| `https://sourcegraph.com/.api/search/stream` | NEW_URL | `CRD3.cbf` → 0 eşleşme (akış kesildi, eşleşme üretmedi) |
| `https://searchcode.com/api/codesearch_I` | NEW_URL | `404 page not found` |
| `https://gist.github.com/search` | NEW_URL | Boş yanıt/JS kabuğu |
| `https://web.archive.org/cdx/search/cdx` | NEW_URL | "Internet Archive: Temporarily Offline" |
| `https://web.archive.org/web/2025id_/https://scandoc.online/last/0/49/65/5/1/4?lng=EN` | NEW_URL | Denenmedi (CDX offline) |
| `https://web.archive.org/web/2025/https://mhhauto.com/Thread-Mercedes-CRD3-cbf-file` | NEW_URL | Denenmedi (CDX offline / login-gated kaynak) |
| `https://web.archive.org/web/2025/https://www.mhhauto.com/Thread-CDID3-OM651-cbf` | NEW_URL | Denenmedi (CDX offline / login-gated kaynak) |
| `https://github.com/radelbro/BimmerDis` | NEW_URL | Klonlandı (probe); PRG disassembler aracı, hedef hex tablosu yok |
| `https://github.com/zer02dev/BimmerDaten` | NEW_URL | Klonlandı (probe); PRG viewer + `seeds/*.csv`; hedef hex yok |
| `https://github.com/5e/bmw-idrive-tools` | NEW_URL | Klonlandı (probe); `SHMLite.exe` + zip servis geçmişi araçları, metin hex yok |
| `https://github.com/George-Gabra-Jr/bimmerdiag` | NEW_URL | Klonlandı (probe); `docs/DDE7-REFERENCE.md` (N57 DDE7.3 iş listesi) + araç log CSV'leri; hex DID/RID yok |
| `https://github.com/KAMAELUA/bmw-pro-diagnostic` | NEW_URL | Klonlandı (probe); desenli/provenanssız UDS sabitleri (`0xDF01`, `0xCF20`, `0xCF50`…); **reddedildi** |
| `https://github.com/NextZac/kdiag` | NEW_URL | Klonlandı (probe); Rust SGBD parser kodu, veri tablosu yok |
| `https://github.com/Ryun1/bimmer-bridge` | NEW_URL | **Staging'e shallow clone** (commit `0972599349…`, GPL-3.0); onaylı KWP/UDS telegram dokümanları çıkarıldı |
| `https://github.com/rnd-ash/openStar` | NEW_URL | README/API incelemesi; "files from diagnostic suite WILL NOT be redistributed" → veri yok |
| `https://github.com/Infiltrator-Projects/MBLink` | NEW_URL | Lokal `data/mercedes/mblink` kopyası kullanıldı; CRD3 DID 0x2007 dışında hedef routine yok |
| `https://github.com/MrExplode/IC204-AMG` | NEW_URL | API tree tarandı: `ic204_salts.json` + `ic204_comparams.txt`; CRD3 yok |
| `https://api.github.com/users/MrExplode/repos` | NEW_URL | 40 repo listelendi; başka MB CBF/CRD3 repo yok |
| `https://github.com/mercedes-benz/odex.viewer` | NEW_URL | API tree: `somersault.pdx` (odxtools örnek ECU'su) + ISO .odx-cs; Mercedes CRD3 ODX yok |
| `https://api.github.com/repos/mercedes-benz/odex.viewer/git/trees/main` | NEW_URL | Yukarıdaki tree |
| `https://api.github.com/repos/mercedes-benz/ardep/git/trees/main` | NEW_URL | Donanım platformu (45 MB); CBF/SMR-D yok |
| `https://api.github.com/users/Xplatforms/repos` | NEW_URL | 17 repo: `CFFFlashFileTools`, `mbseedkey`, `SeedKeyAlgosSandbox`; CBF koleksiyonu yok |
| `https://api.github.com/orgs/mercedes-benz/repos` | NEW_URL | Resmi org 100+ repo: odxtools/odex.viewer/ardep/MBSDK; CBF/SMR-D yok |
| `https://api.github.com/users/MrExplode/repos` | NEW_URL | (yukarıda) |
| `https://api.github.com/repos/MrExplode/IC204-AMG/git/trees/main` | NEW_URL | (yukarıda) |
| `https://scandoc.online/last/0/49/65/5/1/4` | NEW_URL | "Checking your browser…" anti-bot → Dead-End |
| `https://w212.eu/w212-om651-delphi-crd3-10-workshop-guide` | NEW_URL | Getirildi; jenerik OM651/CRD3.10 arıza rehberi, routine hex yok |
| `https://mhhauto.com/Thread-Mercedes-CRD3-cbf-file` | NEW_URL | Login-gated forum; getirilmedi (bypass yasak) |
| `https://mbworld.org/forums/w212-s212-w212-s212-e-2009-2016-e-200-cdi-300-cdi-350-cdi-400-h-500/911845-w212-won-t-start-after-coding-vediamo-med40-crd3.html` | NEW_URL | Getirilmedi (arama özeti: yalnız `.cbf`/`.smr-d` klasör yolu, dosya yok) |
| `https://binunlock.com/t/mercedes-ecu-files-cbf-vsb-smr-d-download-catalog-module-lookup.979` | NEW_URL | Getirildi; `mbtools.duckdns.org` katalog linki; forumda "site çalışmıyor / indirme yok" → Dead-End |
| `https://mercgarage.com/tools/ecu-cbf-smrd-files` | NEW_URL | Getirildi; "Sign in to use this tool" → login-gated Dead-End |
| `https://autogmt.com/threads/caesarsuite-library-and-applications-work-with-daimler-cbf-files.290` | NEW_URL | Getirilmedi; forum tanıtımı, veri dosyası yok |
| `https://gitee.com/api/v5/search/repositories` | NEW_URL | API çağrısı yapılmadı; Gitee web aramasında MB CBF/SMR-D bulunamadı |
| `https://api.github.com/repos/Matrix-aas/mercedes-mcp/forks` | NEW_URL | Çağrılmadı (fork yok; arama sonucu `Forks: 0`) |
| `https://api.github.com/repos/rnd-ash/openStar/contents` | NEW_URL | Çağrılmadı (README yeterli: proprietary dosya dağıtılmıyor) |
| `https://github.com/orgs/mercedes-benz/repositories` | NEW_URL | Çağrılmadı (org API listesi kullanıldı) |

---

## 3. Doğrulanmış BMW Bulguları (Yeni Hex / Argümanlar)

**Ana staged veri:** `data/staged/wp33_remaining_gaps/bmw_mb/bmw/bmw_sgbd_service_hex_wp33.json`
**Kaynak:** lokal `data/bmw/ediabasx-docs-sgbd/docs/sgbd/*.md` (`commit b644de8f…`; 2,466 dosya) + `data/bmw/bmw-unified-db/bmw.sqlite` (`commit 3d4f33e3…`, MIT — yalnız net-new diff için). Lisans: `unlicensed-public-github` (ediabasx-docs-sgbd'de LICENSE dosyası yok; içerik BMW EDIABAS SGBD metadata'sı). Tüm kayıtlar `vehicle_verified:false`, `confidence:"oem_sgbd_doc_metadata"`.

### 3.1 Kategori özeti

| Kategori | Kayıt | SGBD iş kaydı | `SG_FUNKTIONEN` | Eşsiz ECU | Farklı (servis+hex) çifti | Net-new çift* | Unified'da iş adı var |
|---|---:|---:|---:|---:|---:|---:|---:|
| `dpf_opf_regeneration` | 1,093 | 281 | 812 | 35 | 326 | 141 | 19 / 281 |
| `cbs_service_reset` | 290 | 218 | 61 (+11 CBS tablosu) | 46 | 29 | 18 | 117 / 218 |
| `battery_registration` | 869 | 320 | 549 | 40 | 222 | 108 | 76 / 320 |
| `injector_coding` | 638 | 313 | 145 (+180 ABGLEICH satırı) | 38 | 83 | 29 | 13 / 313 |
| **Toplam** | **2,890** | | | | **631 (union)** | **368 (union) / 289 tekil 4-hex ID** | |

\* Token-düzeyi `LIKE` karşılaştırması: 4-hex ID unified BMW/MINI `routines` + `dids_pids` metninde yoksa net-new sayıldı. İş adı çoğu zaman zaten vardı; **yeni olan hex ID/argüman eşlemesidir.**

**Matrisler (aynı JSON içinde):**
- `battery_registration_all_ecus`: **119 ECU** — `$31 01 F030` (30 UDS ECU), `$31 30 00 10 00` / `31 30 00 10 00` (57+27=84 KWP/0x3130001000 ECU), `31 30 00 00 00 10 00` (MS_S65_3), `$3B 02` (POW_E65 x3), `$31 F8` (EDME82).
- `cbs_reset_all_ecus`: **180 ECU** — UDS 11-arg CBS v6 (14 ECU), UDS 10-arg CBS v5 (40 ECU), KWP 10-arg (90 ECU), KWP 5-arg (34 ECU), KWP 9-arg (2 ECU); hepsinde servis `$2E` / `0x2E WriteDataByIdentifier`; dokümanlarda DID açıkça yazılmamıştır.
- `injector_ima_all_ecus`: **694 satır** (`ABGLEICH_IMA_LESEN` 105, `ABGLEICH_PROGRAMMIEREN_IMA` 105, `_ZYL` 92, `ABGLEICHWERTE_LESEN` 199, `_SCHREIBEN` 193).

### 3.2 DPF / OPF / CSF rejenerasyon — doğrulanmış hex tablosu

| İş / Fonksiyon | UDS/KWP Hex | SGBD'ler | Kanıt / Not |
|---|---|---|---|
| **`AKTIVE_REGENERATION_OPF`** (OPF aktif servis rejenerasyonu) | **`31 01 F0 A3`** | `DME_BX8` (MDG1 DME8.x) | `SG_FUNKTIONEN` `ID=0xF0A3`, `SERVICE=31`; "OPF Aktive Serviceregeneration … BMWeng_b_DrvgRgnTstrFcd" |
| **OPF Systemtest** start / stop / status | **`31 01 F0 7B` / `31 02 F0 7B` / `31 03 F0 7B`** | `DME8FF_L`, `DME8FF_R`, `DME_BX8`, `S55`, `MSD87_L0`, `MSD87_R0` | iş dokümanı + `SG_FUNKTIONEN SYSTEMCHECK_OPF 0xF07B` |
| **OPF Vorkonditionierung** start / stop / status | **`31 01 F0 82` / `31 02 F0 82` / `31 03 F0 82`** | `DME8FF_L`, `DME8FF_R`, `DME_BX8`, `S55`, `MSD87_L0/R0` | `START/STOP/STATUS_VORKONFIG_OPF` + SG `VORKONFIG_OPF 0xF082` |
| **OPF Druckschlauchabfall** start / stop / status | **`31 01 F0 9F` / `31 02 F0 9F` / `31 03 F0 9F`** | `DME8FF_L/R`, `DME_BX8`, `S55`, `MSD87_L0/R0` | `START/STOP/STATUS_OPF_DRUCKSCHLAUCHABFALL` |
| **OPF Adaption reset** (Bank 1 / Drucksensor / Bank 2 / Bank2-Drucksensor) | **`31 01 F3 2A` / `31 01 F3 2B` / `31 01 F3 3A` / `31 01 F3 3B`** | `DME8FF_L/R`, `DME_BX8`, `S55`, `MSD87_L0/R0` | SG `RESET_ADAPTION_OPF*`; `S55` iş dokümanı `START_RESET_ADAPTION_OPF … (0x31 01 F32A)` |
| **NSC/Lastanhebung rejenerasyon sayacı** reset / oku | **`31 01 F1 0C` / `31 03 F1 0C`** | `D70BX7A0`, `D75BX7A0` (N47/N57/B47 DDE7.x) | iş: `START/STATUS_LASTANHEBUNG_NSCREG`, SF `$01/$03`, RID `$F10C` |
| **Motorschutzregeneration oranı reset** | **`31 01 F5 70`** | `D83BX7C0` (DDE8.32 SOP; B47 dahil) | SG `MOTORSCHUTZREG_RATIO_RESET 0xF570`, `SERVICE=31` |
| **DPF fark basıncı offset öğrenme reset** | **`31 01 F5 96`** | `D83BX7C0` | SG `RESET_OFFSETLERNEN_DIFFERENZDRUCKSENSOR_DPF 0xF596`, `SERVICE=31` |
| **DPF offset yaz / oku** (Abgasdifferenzdruck über Partikelfilter) | **`2E 5F AE` / `2E 5F AF`** (yaz), `22 5F AE/5F AF` (oku) | `D83BX7C0` | iş `STEUERN_OFFSETWERTE` / `STATUS_OFFSETWERTE`; `$5FAE/5FAF` |
| **CSF servis kütüphanesi** oku / programla | **`22 5F B4` / `2E 5F B4`** | `D83BX7C0` | `ABGLEICH_CSF_LESEN` / `ABGLEICH_CSF_PROG`; `$5FB4` |
| **CSF rejenerasyon durumu** | servis `2C` (Dynamic DID) | `D70BX7A0`, `D75BX7A0`, `D83BX7C0`, `D72N47A0` | `STATUS_REGENERATION_CSF`; **DID dokümanda yazılı değil** — tahmin edilmedi |
| **DPF/CSF durum & sayaç DID'leri** | `22` DID'ler: `44B7` (son başarılı regen'den beri süre), `44B8` (başarılı regen sayısı), `44BB` (regen isteği), `44BC` (yakıt), `44BD` (kül kütlesi), `44BF` (km), `44C0` (kesinti), `44C2` (kilit), `44C7` (ort. aralık), `44C9`–`44D0` (regen tip 1–8), `44D1`–`44D5` (son 5 regen km), `44A9` (toplam regen süresi), `454A` (DIUMPR paydası) | `D83BX7C0`, `D70BX7A0`, `D75BX7A0`, `D72N47A0`, `D73N57E0`, `D73N57A0`, `D72VDA0A`, `D73V8RCA` | `SG_FUNKTIONEN` (`SERVICE=22;2C` veya `22;2C`) |
| **OPF durum DID'leri** | `22 40 EF` (OPF_DIAG), `22 41 17` (IDENT_OPF), `22 41 18` (LADUNGSBILANZ/FUNKTION_OPF), `22 41 19` (NUTZUNG_OPF), `22 41 1D` (HIST_REGENERATIONSGRUND_OPF), `22 41 1E` (HIST_TEMPERATUR_OPF), `22 41 1F` (RINGSP_AKTIVE_REGENERATION_OPF), `22 41 2C` / `22 41 2D` (RBM_OPF_BANK1/2), `22 41 64`/`41 65` (OPF adaption), `22 41 66` (RUSSMOD_STAT_OPF), `22 41 6C` (OPF_FILTRATIONSAUFBAU), `22 41 95`/`41 96` (OPF_TAUSCH_BANK1/2), `22 41 9A` (STATUS_SERVICEREGENERATION_OPF), `22 41 9B` (STATUS_ADAPTION_OPF), `22 48 D0` (WEG_BIS_VOLL), `22 48 D1` (GRADIENT_ASCHE), `22 54 44`/`54 45` (RUSSMASSE_OPF_B1/B2), `22 54 46`/`54 47` (ADAP_ASCHEMASSE), `22 55 8B`–`55 8D` / `55 98`–`55 99` (OPF asche/beladung/kreuzkorr) | `DME8FF_L/R`, `DME_BX8`, `S55`, `MSD87_L0/R0` | SG + iş dokümanları (`STATUS_RINGSP_AKTIVE_REGENERATION_OPF (0x22 411F)` vb.) |

> **Dürüst eksik (DPF zorunlu rejenerasyon):** Lokal `ediabasx-docs-sgbd` içinde N47/B47/B48 dizel DDE'leri için **`STEUERN_DPF_REGENERATION` benzeri açık bir `0x31 01 <RID>` işi bulunamadı.** Bulunanlar: OPF aktif rejenerasyon (`F0A3`, benzin OPF), NSC rejenerasyon sayacı (`F10C`), CSF okuma/offset (`5FB4`, `5FAE/5FAF`), Motor koruma oranı reset (`F570`), DPF fark basıncı offset reset (`F596`). Zorunlu DPF rejenerasyon RID'si gerçek araç/tezgah `0x31 03` trace'i veya daha yeni DDE8.x SGBD'si olmadan **iddia edilmemelidir**.
> B47 kanıtı: `D75BX7A0`/`D70BX7A0` ECU başlığı `N47T1, N57T1-S1, B47T0 (DDE7.31, DDE7.51)`; `D83BX7C0` (DDE 8.32 SOP) `SG_FUNKTIONEN` ve `TAB_SYSTEMCHECK_LMS_NG` tablosunda `B47T0` sütunu.

### 3.3 CBS servis sıfırlama — doğrulanmış DID / RID / tablo değerleri

| İş / Veri | Hex | SGBD'ler | Not |
|---|---|---|---|
| `CBS_RESET_DATEN_LESEN` | **`22 40 50`** | `D70BX7A0`, `D72N47A0`, `D72N47B0`, `D73N57E0`, `D83BX7C0` (+ `D73N47A0`, `D73N57D0`) | `DID: 0x4050`; UDS `$22` veya KWP `$22 WriteDataByCommonIdentifier` |
| `STATUS_CBSMOTOROELHIST` / SG `CBSMOTOROELHIST` | **`22 40 4F`** | `D70BX7A0`, `D72N47A0`, `D72N47B0`, `D83BX7C0`, `D73N57E0`, `DME8FF_L/R`, `DME_BX8`, `DME_BX81` | `DID 0x404F`; `D83` iş metni `$404F ReadDataByIdentifier $22` |
| `STEUERN_CBS_DATEN_SICHERN` | **`31 01 F0 ED`** | `D83BX7C0`, `D70BX7A0`, `D75BX7A0`, `D72N47A0`, `D73N57E0`, `D73V8RCA`, `AEP2`, `KOMB_G11`, `KOMB_J29` | `RID 0xF0ED`, SF `0x01` |
| `STATUS_CBS_DATEN_SICHERN` | **`31 03 F0 ED`** | aynı ECU'lar | `RID 0xF0ED`, SF `0x03` |
| `CBS_INTERNE_DATEN_LESEN` | **`22 10 03`** | `D83BX7C0`, `DME8FF_R`, `KOMB_G11` | `UDS: $1003 Data Identifier` |
| `_CBS_FUNKTION` / `CBS_FUNKTION` | **`22 41 16`** | `D83BX7C0`, `DME8FF_R` | `CBS_FUNKTION (0x22 4116)` |
| SG CBS burn-in / status DID'leri | `22 46 34`, `22 46 35`, `22 46 36`, `22 46 3F`, `22 4C 78`, `22 4C 79`, `22 50 FC`–`50 FF`, `22 59 96`–`59 99` | `D83BX7C0`, `D70BX7A0`, `D75BX7A0`, `D72N47A0`, `D73N57E0` | `St_cbsozin*`, `Bosjzielt`, `PCBS_lDistanceOut` (DPF rest km), `PCBS_lSumDPFChng`, `SwSABMW_*Cbs*`, `SwSWrpBacBMW_*Limit_oil`, `CbsOperationMode` |
| `STEUERN_BATTERIETAUSCH_REGISTRIEREN` (CBS bağlantılı) | `31 01 F0 30` / `31 30 00 10 00` | 119 ECU matrisi | `F030` aynı zamanda batarya kaydı; `<a id="cbs">` ile karıştırılmamalı |
| `CBSKENNUNG` tablosu (`CBS_RESET` `CBS_KENNUNG` argümanı) | `0x01 Oel`, `0x02 Br_v`, `0x03 Brfl`, `0x05 Bsi`, `0x06 Br_h`, `0x07 Pf/Dpf/Opf`, `0x08 Soh`, `0x0A Zuend`, `0x0D NOx_a`, `0x11 Sic`, `0x14 Ueb`, `0x15 Efk`, `0x17 Wf`, `0x20 TUV`, `0x21 AU`, `0x64 Sic_v` | `D83BX7C0`, `D70BX7A0`, `D75BX7A0`, `D72N47A0`, `DME8FF_L/R`, `DME_BX8` | `CBSKENNUNG` tablosu (30 satır `D83`/`DME8FF_L`; 12 satır `D72N47A0`/`D70BX7A0`) |
| `CBS_RESET` argüman şeması (D83 CBS v6, 11 arg) | `CBS_KENNUNG`, `CBS_VERFUEGBARKEIT`, `CBS_ANZAHL_SERVICE`, `CBS_ZIEL_MONAT`, `CBS_ZIEL_JAHR`, `RMM_CBS_WERT`, `ST_UN_CBS_RSTG`, `FRC_INTM_WAY_CBS_MESS`, `FRC_INTM_T_CBS_MESS`, `CHOV_CBS_CBR_VIEW`, `RES_BYTE` | `D83BX7C0`, `DME8FF_L/R`, `KOMB_G11`, `KOMB_J29` ve 14 ECU | `DID` iş dokümanında açık değil → `hex_ids=[]`; **doküman dışı DID tahmin edilmedi** |

> **KWP `CBS_RESET` DID kanıtı (bimmer-bridge, E61):** N62_TUE `CBS_RESET Batt` → `8F 12 F1 2E 10 01 01 08 64 1F 80 00 0F FF 0F 3F FF 00` (CBS v4); KOMB60 `CBS_RESET Oel;100;31;255;255` → `89 60 F1 2E 10 01 01 01 64 1F FF FF` (CBS v1–3). Bu, KWP `CBS_RESET`'te common identifier `0x1001`'i doğrular; **UDS F-serisi `CBS_RESET` DID'si için aynı genelleme yapılmadı.**

### 3.4 Batarya kaydı — doğrulanmış hex / DID / RID

| İş / Fonksiyon | Hex | SGBD / kapsam | Not |
|---|---|---|---|
| **`STEUERN_BATTERIETAUSCH_REGISTRIEREN` (UDS)** | **`31 01 F0 30`** | `D70BX7A0`, `D75BX7A0`, `D83BX7C0`, `D72N47A0`, `DME8FF_L/R`, `DME_BX8`, `DME_BX80/81/82`, `AEP`, `AEP2`, `S55`, `MSD87_R0` + 30 ECU | `UDS $31 01 F030 Batterietausch registrieren`; SG `BZEDIAG_BATTERIETAUSCH 0xF300` farklı bir sinyal tetikleme job'ıdır |
| **`STEUERN_BATTERIETAUSCH_REGISTRIEREN` (KWP2000)** | **`31 30 00 10 00`** (doküman: `$31 30 00 10 00`) | 57 ECU (ör. `D50M57A0`, `D70V3R1A`, `D71N47A0`, `D72N47B0`, `D73V6R8A`) | `KWP 2000 $31 30 00 10 00 Bit setzen Batterietausch registrieren` |
| **`0x3130001000` varyantı** | **`31 30 00 10 00`** | 27 ECU (ör. `06MSD80`, `07MSD80`, `N62_TUE2`) | Aynı byte dizisi; doküman `0x3130001000 …` |
| **`MS_S65_3` varyantı** | `31 30 00 00 00 10 00` | 1 ECU | `$31 30 00 00 00 10 00 00 00 00` |
| **E-serisi `POW_E65` varyantı** | `3B 02` | `POW_E65`, `POW_65_2`, `POW_65_3` | `KWP2000: $3B WriteDataByLocalIdentifier $02 recordLocalIdentifier` |
| **`EDME82` (eDME10)** | `31 F8` | 1 ECU | `UDS $31 F8 Batterietausch registrieren` (kısa RID; yorumlanmadı) |
| **Battery management RID'leri** | `31 01 F3 00` (`BZEDIAG_BATTERIETAUSCH`), `F3 01` (`ADAPTION_ZSE_BATTERIE_RESET`), `F3 02` (`ZSE_BATTERIE_TAUSCH`), `F3 0D` (`RESET_ADAP_BATTERIETAUSCH`), `F3 29` (`RESET_ADAP_LIB_DSS_BATTERIETAUSCH`), `F1 05` (`LIB_DSS_RESET_HISTORY_BMS`), `F3 28` (`RESET_ADAP_LIB_DSS_BMS`), `F3 41` (`RESET_HISTORIE_PWRDIAG`) | `D83BX7C0`, `DME8FF_L/R`, `DME_BX8` | `SG_FUNKTIONEN`, `SERVICE=31` |
| **Batarya DID'leri** | `22 40 AA` (`BZEDIAG_BATTERIEWECHSEL`), `22 41 41` (`LIB_DSS_BATTERIETAUSCH`), `22 40 A8` (Ladungsbilanz), `22 40 A9` (Nennkapazität/BattTyp), `22 40 AB` (Innenwiderstand), `22 40 AC` (Istkapazität), `22 40 AD` (SOC), `22 40 AE` (Ruhestrom), `22 40 A6/AF/B0/B1/B2/B4/B5`, `22 41 1B` (Batterieregeneration), `22 46 06` (Strom), `22 46 0C` (AD-Wandler), `22 56 50` (Regen-Zähler) | `D83BX7C0`, `DME8FF_L/R`, `DME_BX8`, `DME_BX81/82` | SG + job (`BZEDIAG_BATTERIEWECHSEL`) |
| **Bimmer-bridge onaylı E61 KWP2000\* çerçevesi** | `B8 12 F1 00 31 30 00 10 00` (length placeholder) / `85 12 F1 31 30 00 10 00` (dry-run length dolu) | `N62_TUE` (E61) | `STEUERN_BATTERIETAUSCH_REGISTRIEREN`; bu çerçeve N47/B47/B48 için değil, E61 N62 için doğrulanmıştır |

### 3.5 Enjektör kodlama (IMA) — doğrulanmış DID / LID / argümanlar

| İş / aile | Hex | SGBD'ler | Not |
|---|---|---|---|
| **`ABGLEICH_IMA_LESEN` (UDS)** | **`22 5F 90`** | `D70BX7A0`, `D75BX7A0`, `D83BX7C0`, `D72N47A0`, `D72VDA0A`, `D73V8RCA`, `D73N57A0`, `D73N57E0` | `DID 0x5F90`; `48` byte (6-sil. `IMAALLE`) |
| **`ABGLEICH_PROGRAMMIEREN_IMA` (UDS)** | **`2E 5F 90`** | aynı ECU'lar | `DID 0x5F90`; argümanlar `ABGLEICH_VERSTELLEN_IMA_ZYL1..6` (silindir başına 8 karakter) |
| **`ABGLEICH_PROGRAMMIEREN_IMA_ZYL` (UDS)** | **`2E 5F 91`** | aynı ECU'lar | `DID 0x5F91`; `ABGLEICH_VERSTELLEN_IMA_IDENT` = `IMA1..IMA6` → LID `0xB5..0xBA` (her biri 8 byte) |
| **`ABGLEICH_PROGRAMMIEREN_IMA` (KWP2000)** | **`30 BB`** | `D71N47A0`, `D72N47B0`, `D72VCA1A`, `D70V3R1A`, `D71V0R1A`… (97 KWP ECU) | KWP `$30 InputOutputControlByLocalIdentifier LID 0xBB`; `ABGLEICH` tablosu `IMAALLE 0xBB` (D72N47B0'da 32 byte, D72VCA1A'da 48 byte — ECU'ya göre) |
| **`ABGLEICH_PROGRAMMIEREN_IMA_ZYL` (KWP2000)** | **`30 B5`…`30 BA`** | aynı KWP ECU'ları | `LID: IMA1..IMA6` (`0xB5`–`0xBA`), 8 byte; `ABGLEICH` tablosu (`62` satır `D83`, `85` satır `D72N47A0`) |
| **B48/B58 CASCADE** `ABGLEICHWERTE_LESEN` / `_SCHREIBEN` | **`22 5F 90` / `2E 5F 90`** | `DME_BX80`, `DME_BX81`, `DME_BX82`, `DME_BX8` | Doküman: `0x2E5F90 ABGLEICHWERTE_SCHREIBEN Abgleichwerte Injektoren programmieren für CASCADE …`; `Klemme 15 = EIN und Drehzahl = 0` |
| **NVC integrator / learning counter** | `2E 5F B2` / `2E 5F B3` | `D70BX7A0`, `D75BX7A0`, `D83BX7C0`, `D72N47A0`, `D72VCA1A` | `ABGLEICH_PROGRAMMIEREN_NVC`; `DID 0x5FB2` / `0x5FB3` |
| **İlgili DID'ler** | `22 5F 92` (VCA), `22 5F 93` (VCC), `22 5F 94` (QFLRESET), `22 4A 10` (`IVAdj_ctImaProg_mp` — IMA programlama sayacı), `22 45 D1/45 D2` (`InjCtl_qDriftMin1/Max1_mp`), `22 43 F8/43 F9` (enjektör toplam/normal debi), `22 41 1C` (`MINMAX_ANSTEUERZEIT_NMK`), `22 40 3D` (`CYBL_HOM`) | `D70BX7A0`, `D75BX7A0`, `D83BX7C0`, `D72N47A0`, `DME8FF_L`, `DME_BX8` | `SG_FUNKTIONEN`; `ABGLEICH` tablosu |
| **KWP `ABGLEICH_IMA_LESEN` / `PROGRAMMIEREN` HEX** | `$30` LID `0xBB` (tüm silindirler); `ABGLEICH_PROGRAMMIEREN_IMA_HEX` / `_ZYL_HEX` | `D71N47A0` (`$30 $BB`; `_ZYL_HEX LID $B5–$BA`) | Doküman: `LID: $BB`, `LID: $B5 - $B5` (`ABGLEICH` tablosu) |

### 3.6 Bimmer-bridge doğrulanmış tam çerçeveler (E61 N62/KOMB — ek kanıt)

Staged dosya: `data/staged/wp33_remaining_gaps/bmw_mb/bmw/bimmer_bridge_confirmed_telegrams_wp33.json` (kaynak: `Ryun1/bimmer-bridge`, commit `097259934934bf8329f03f0cd14333ac6ff252d5`, GPL-3.0). Bu çerçeveler repo yazarının SGBD statik decode + EdiabasLib offline dry-run dokümanındandır; WP33 tarafından araçta çalıştırılmadı (`vehicle_verified:false`).

| ECU | İş | Argüman | Telegram (hex) | Not |
|---|---|---|---|---|
| `N62_TUE` | `STEUERN_BATTERIETAUSCH_REGISTRIEREN` | — | `B8 12 F1 00 31 30 00 10 00` / `85 12 F1 31 30 00 10 00` | KWP2000\*; uzunluk placeholder `00` / dry-run doldurulmuş `85` |
| `N62_TUE` | `CBS_RESET` | `Batt` | `8F 12 F1 2E 10 01 01 08 64 1F 80 00 0F FF 0F 3F FF 00` | CBS v4; common ID `0x1001`; 15-byte payload (`0x8F = 0x80\|15`) |
| `KOMB60` | `CBS_RESET` | `Oel;100;31;255;255` | `89 60 F1 2E 10 01 01 01 64 1F FF FF` | CBS v1–3; 9-byte payload (`0x89 = 0x80\|9`) |
| `N62_TUE` | `STEUERN_PM_HISTOGRAM_RESET` | `Ein=255` | `B8 12 F1 00 30 F5 07 FF` | Doküman `$30 F5 04` der; kod `F5 07` gönderir |
| `N62_TUE` | `ADAP_SELEKTIV_LOESCHEN` | `0x01;0;0` | `85 12 F1 31 30 01 00 00` | `31 30` + 3 seçici byte |

### 3.7 Reddedilen / düşük güven adayı

- `KAMAELUA/bmw-pro-diagnostic` (`bmw_uds.py` / `bmw_uds_recovered.py`): `ROUTINE_DPF_FORCED_REGEN=0xDF01`, `ROUTINE_INJECTOR_CODING=0xCF20`, `ROUTINE_IBS_REGISTER=0xCF50`, `DID_DPF_SOOT_LOAD=0x2028` gibi **desenli/provenanssız** sabitler; hiçbir SGBD dokümanı, `.prg` job'ı veya araç loguyla eşleşmiyor. **Staged edilmedi, doğrulanmış hex sayılmadı.**
- `Ryun1/bimmer-bridge` `b80/b81/b82`? Bu repoda sadece E61 N62/KOMB modülleri var; N47/B47/B48 telegramı yok (bu nedenle SGBD dokümanlarından çıkarım ana kaynak).
- `STATUS_REGENERATION_CSF` (`0x2C`), `CBS_RESET` (UDS), `ABGLEICH_CSF_LESEN/PROG` (D70/D72) gibi işlerde doküman gövdesel DID vermiyor → `hex_ids=[]` bırakıldı; **tahmin yok**.

---

## 4. Mercedes-Benz Durumu (CRD3 / OM651 / OM654 — DPF / AdBlue / ASSYST / Enjektör)

### 4.1 Lokal envanter ve gap

- Lokal **21 CBF** (`data/mercedes/wp18_deep_hunt/mercedes-mcp/cbf/`) ve **21 `cbf_parsed/*.json`** vardır; hiçbiri `CRD3`, `CRD3S2`, `OM651`, `OM654` CBF'si değildir (mevcut CBF'ler: `IC_204`, `MED177`, `SIM271DE20`, `SAMF/R_*`, `CGW_212`, `MPC212`, `VGSNAG2`, `hvac_204`, `eis_204`, `tslm_204`, `ABR2XT`, `ars310`, `hlc166`, `sccm166`, `fscm212`, `dmfl/dmfr/dmrl/dmrr_212`, `pts_212`).
- `data/mercedes/mblink/data/mercedes/did-lab.json`: OM651 için yalnız `0x2007` (battery voltage, `CaesarSuite discussion #1, CRD3::DT_2007_IN_Battery_voltage` kaynaklı) DID'i vardır; diğer 35 OM651 OM651 satırı `did:null` adaylardır. Unified'a işlenmiş (68 `mblink` satırı). **Yeni routine/hex yok.**
- `data/mercedes/wp22_deep_hunt/wican-w906/sprinter_w906_om651.json`: W906 2016 OM651 Delphi CRD3 **35 DID** (22200A1, 2220021 EGT_PRE_DPF, 2220121 DPF_DIFF_PRESSURE, 2260B41 DPF_ASH, 2260401 DPF_KM_SINCE_REGEN, 2260811 DPF_REGEN_STATUS, 22604B1 DPF_SOOT_MASS, 22604A1 DPF_SOOT_SIM vb.) — unified'a işlenmiş; `W906.md` ek DID'leri (`6098`, `604F`, `6040`, `60B4`, `6081`, `604B`) da unified'da (`wp22_mb_w906_did` / `wp22_mb_w212_did` / `pid_json`). **Net-new değil.**
- `data/mercedes/wp24_deep_hunt/om642-*` (OM642 EDC16CP31 seedkey/DTC) ve `wp22` Sprinter W906/W907 CAN/DBC çalışmaları kapsam dışı/hex routine içermiyor.

### 4.2 Mevcut `IC_204.cbf` içinde ASSYST/AdBlue (var olan, net-new değil)

`data/mercedes/cbf_parsed/IC_204.json` (3,842 servis: `22`=3,196, `31`=311, `2E`=208) unified'a işlenmiş 522 routine + 4,032 DID ile eşleşir. Örnek ASSYST/AdBlue rutinleri (mevcut olduğu için staged edilmedi):

| Qualifier | İstek (hex) | Açıklama |
|---|---|---|
| `RT_Oelreset_ausloesen_ASSYST_Start_Status` | `31 01 04 00` | Ölreset auslösen ASSYST |
| `RT_Stillen_Oereset_ausloesen_ASSYST_Start_Status` | `31 01 04 01` | Stillen Ölreset auslösen |
| `RT_Oelreset_rueckgaengig_durchfuehren_ASSYST_Start_Status` | `31 01 04 02` | Ölreset rückgängig |
| `RT_Tabelleninitialisierung_ASSYST_Start` | `31 01 04 03` | Tabelleninitialisierung |
| **`RT_Restlaufstrecke_AdBlue_initialisieren_Start`** | **`31 01 04 04`** | **Restlaufstrecke AdBlue initialisieren** |
| `WVC_10_Wartungsdatensatz_Teil_1_ASSYST_PLUS_Schreiben` | `2E 02 0A …` | ASSYST PLUS Wartungsdatensatz Teil 1 (çok byte) |
| `WVC_11_Wartungsdatensatz_Teil_2_ASSYST_PLUS_Schreiben` | `2E 02 0B …` | ASSYST PLUS Wartungsdatensatz Teil 2 |
| `WVC_12_Grundparameter_Datenblock_ASSYST_PLUS_Schreiben` | `2E 02 0C …` | Grundparameter |
| `DL_Oeldaten_konstante_Werte_ASSYST` | `2E 02 08 …` | Öldaten konstante Werte (uzun blok) |
| `DL_Oeldaten_variable_Werte_ASSYST` | `2E 02 09 …` | Öldaten variable Werte |
| `DL_ZWISCHENWERTE_SERVICEINTERVALL_ASSYST` | `2E 06 00 …` | Zwischenwerte Serviceintervall |
| `DL_ZWISCHENWERTE_OELNACHFUELLUNG_ASSYST` | `2E 06 01 …` | Ölnachfüllung |
| `DL_OELRESETTABELLE_ASSYST` | `2E 06 02 …` | Ölresettabelle |
| `DL_WIA_RESTLAUFSTRECKE_RESTLAUFZEIT_ASSYST` | `2E 06 04 …` | WIA Restlaufstrecke/zeit |
| `DL_INTERNE_ASSYST_PLUS_DATEN_BLOCK` | `2E 05 00 …` | Interne ASSYST PLUS Daten |
| `DT_Auslesen_WIA_Messwerte_ASSYST_*` | `22 04 02` | WIA Messwerte (çok parametre) |
| `DT_Auslesen_Daten_Allgemein_ASSYST_*` | `22 04 05` | Allgemein Daten |
| `DT_CAN_Eingangsdaten_ASSYST_*` | `22 04 0B` | CAN Eingangsdaten |
| `DT_STO_Zwischenwerte_Serviceintervall_ASSYST_*` | `22 06 00` | Zwischenwerte |
| `DT_STO_Oeldaten_konstante_Werte_ASSYST_*` | `22 02 08` | Öldatenkonstanten |

> Bu tablo **`IC_204` (W204/W212/C207/C218 gösterge paneli) içindir; CRD3 motor ECU'su için değildir.** CRD3/OM651/OM654 için DPF zorunlu rejenerasyon, AdBlue reset, ASSYST motor yağı reset ve enjektör kodlama routine/DID'leri açık kaynakta bulunamadı.

### 4.3 Mercedes için sonuç

- **Yeni açık CBF / SMR-D kaynağı bulunamadı**; 21 CBF dışına çıkılmadı. Bu nedenle Mercedes için **staged yeni dosya yoktur** (`files_downloaded=0` MB tarafı).
- Açık CBF/SMR-D bulunamama nedenleri: OEM dosyaları Xentry/DTS kurulumu içinde dağıtılır (`...\MB_PKW\Caesar\cbf`, `...\Kontexte\ODXProjekte`), açık repolarda yalnız parser'lar vardır (`CaesarSuite`, `OpenVehicleDiag/CBFParser`, `mercedes-mcp`, `OpenStar`); halka açık paylaşımlar ise login/paywall/anti-bot arkasındadır (Dead-End Ledger).
- **DMCA notu:** `rnd-ash/OpenVehicleDiag` README'sinde `SMRParser` "REMOVED DUE TO DMCA TAKEDOWN NOTICE" olarak işaretlidir; SMR-D parser kopyası edinilmeye çalışılmadı (yasal sınır).

---

## 5. Staged Dosyalar + SHA-256 + Lisans

**Dizin:** `data/staged/wp33_remaining_gaps/bmw_mb/` (gitignored)

| Dosya | Boyut | SHA-256 | Kaynak / commit | Lisans | `vehicle_verified` |
|---|---:|---|---|---|---|
| `bmw/bmw_sgbd_service_hex_wp33.json` | 3,573,920 | `cee36ed0aaafbabaef1fe91c755e38c8bc9f4658a6461a62f81045c2a0940e3c` | `data/bmw/ediabasx-docs-sgbd` (`b644de8f…`) + `bmw-unified-db` (`3d4f33e3…`) | `unlicensed-public-github` (docs) / MIT (index) | `false` |
| `bmw/bimmer_bridge_confirmed_telegrams_wp33.json` | 3,499 | `0b71be42a85c411c21cb961b6cb08169771fa1c7d89553fe9fa5d9f62c1bfc3f` | `https://github.com/Ryun1/bimmer-bridge` (`097259934934bf8329f03f0cd14333ac6ff252d5`) | GPL-3.0 | `false` |
| `bmw/repos/bimmer-bridge/` (881 dosya) | ~21 MB (`.git` hariç) | manifest'te dosya-bazlı SHA-256 | aynı repo / aynı commit | GPL-3.0 | `false` |
| `manifest.json` | 428,118 | `379d471ae54e43c55b206eea965308b37cd06399749dc4ffed852c2d5c899811` | tüm staged dosyaların per-file SHA-256 + kaynak + commit + lisans + `counts` + `vehicle_verified:false` | — | `false` |

**Manifest:** 883 dosya (881 clone + 2 JSON), toplam 23,409,083 byte; manifest'teki tüm SHA-256'lar disk ile doğrulandı (0 uyuşmazlık).
**Ana JSON sayaçları:** 2,890 kayıt; 4 kategori; eşsiz 4-hex ID **504**; token-düzeyi net-new 4-hex ID **289**; farklı (servis+ID) çifti 631; net-new çift **368**; matrisler: batarya 119, CBS 180, IMA 694 satır.
**Kapsanan SGBD'ler:** 48 hedef ECU (38 motor ECU'su + 10 CBS/batarya yardımcı modülü): B47/B48/B58/B38: `D70BX7A0`, `D75BX7A0`, `D83BX7C0`, `DME8FF_L/R`, `DME_BX8`, `DME_BX80/81/82`, `MSD87_L0/R0`, `S55`; N47/N57: 26 DDE SGBD; batarya/CBS yardımcı: `AEP`, `AEP2`, `KOMB_G11`, `KOMB_J29`, `DSC_G11/G20/G30N`, `IB_G05`, `IB_G2X`, `GSGE01QW`.

---

## 6. Ölü-Uç Defteri (Dead-End Ledger — 2026-12-28)

| Hedef / OEM | URL / Kaynak | Kanal | Durum / Sebep | Tarih |
|---|---|---|---|---|
| MB CBF/SMR-D kod araması | `https://grep.app/api/search` | Kod arama | JSON yerine anti-bot/HTML; sonuç alınamadı | 2026-12-28 |
| MB OM651 CRD3 sayfası | `https://scandoc.online/last/0/49/65/5/1/4?lng=EN` | Web | "Checking your browser…" anti-bot; bypass edilmedi | 2026-12-28 |
| MB CRD3.cbf / CDID3 OM651 cbf | `mhhauto.com/Thread-Mercedes-CRD3-cbf-file`, `mhhauto.com/Thread-CDID3-OM651-cbf` | Forum | Login/üyelik gerekli; getirilmedi | 2026-12-28 |
| MB CBF/SMR-D katalog | `https://binunlock.com/t/mercedes-ecu-files-cbf-vsb-smr-d-download-catalog-module-lookup.979` → `mbtools.duckdns.org` | Forum | Harici site çalışmıyor / sadece katalog, indirme yok (forum yorumları) | 2026-12-28 |
| MB CBF/SMR-D arama aracı | `https://mercgarage.com/tools/ecu-cbf-smrd-files/` | Web | "Sign in to use this tool" — login-gated | 2026-12-28 |
| MB OM651/CRD3.10 rehberi | `https://w212.eu/w212-om651-delphi-crd3-10-workshop-guide/` | Web makale | Jenerik arıza rehberi; routine hex/ID yok | 2026-12-28 |
| MB CBF forum başlıkları | `autogmt.com/...`, `mbworld.org/.../911845-...` | Forum | Yalnız menü/klasör yolu; dosya/hex yok | 2026-12-28 |
| MB CBF/SMR-D GitLab/Codeberg/Gitee | `gitlab.com/api/v4/projects?search=mercedes+cbf` → `[]`; Codeberg rate-limit; Gitee web arama | Kod forge | Yeni açık CBF repo yok | 2026-12-28 |
| MB CBF Archive.org | `archive.org/advancedsearch.php` (`mercedes cbf`, `vediamo`, `smr-d`, `crd3 mercedes`, `xentry cbf`, `cbf mercedes-benz`) | Arşiv | İlgili CBF/SMR-D yok (tek `dimsport-pinouts` alakasız) | 2026-12-28 |
| MB SMR-D parser | `rnd-ash/OpenVehicleDiag` README | GitHub | `SMRParser` DMCA ile kaldırılmış; kopya edinilmedi | 2026-12-28 |
| MB CBF parser araçları | `jglim/CaesarSuite`, `rnd-ash/openStar`, `mercedes-benz/odex.viewer`, `mercedes-benz/ardep` | GitHub | Yalnız parser/donanım/örnek `somersault.pdx`; Mercedes CRD3 verisi yok | 2026-12-28 |
| MB `MrExplode/IC204-AMG` | `https://github.com/MrExplode/IC204-AMG` | GitHub | Yalnız IC204 salts + comparams; CRD3 yok | 2026-12-28 |
| MB CBF Wayback | `web.archive.org/cdx/search/cdx` | Arşiv | "Internet Archive: Temporarily Offline" | 2026-12-28 |
| Sourcegraph/ Searchcode / Gist | `sourcegraph.com/.api/search/stream` (CRD3.cbf 0), `searchcode.com/...` (404), `gist.github.com/search` (boş) | Kod arama | Sonuç yok | 2026-12-28 |
| BMW PRG parser adayları | `radelbro/BimmerDis`, `zer02dev/BimmerDaten`, `NextZac/kdiag` | GitHub | Yalnız araç/parser; hedef hex tablosu yok | 2026-12-28 |
| BMW iDrive servis geçmişi | `5e/bmw-idrive-tools` | GitHub | `.exe` + zip; metin hex yok | 2026-12-28 |
| BMW DDE7 referans | `George-Gabra-Jr/bimmerdiag` (`docs/DDE7-REFERENCE.md`) | GitHub | N57 DDE7.3 iş listesi + log; hex DID/RID yok | 2026-12-28 |
| BMW N47 "recovered" UDS | `KAMAELUA/bmw-pro-diagnostic` | GitHub | Desenli/provenanssız sabitler (`DF01`/`CF20`/`CF50`); reddedildi | 2026-12-28 |
| BMW SGBD sweep (d72n47a0.prg) | `Ryun1/bimmer-bridge/tools/sgbd-sweep.ts` + `server/src/sgbdCode.ts` | Yerel/Node | Straight-line replay jump'ları çözemedi (`unresolved=1`); doküman tabanlı çıkarım kullanıldı | 2026-12-28 |
| BMW E61 dry-run N47/B47/B48 | `Ryun1/bimmer-bridge` docs | GitHub | O araçta yalnız N62/KOMB; N47/B47/B48 telegramı yok | 2026-12-28 |

---

## 7. Dürüst Sınırlar (`vehicle_verified:false`)

1. **Hiçbir kayıt araçta/tezgahta doğrulanmadı.** `0x2E`/`0x31`/`0x2F`/`0x30` hex'leri SGBD doküman metadata'sından türetilmiştir; pin/session/security/güvenlik erişimi ve ECU yanıtı gerçek donanımda test edilmelidir.
2. **Türetilmiş istek hex'i** (`derived_request_hex`) yalnız `service + DID/RID/LID` birleştirmesidir; padding, alt fonksiyon uzunluğu, session/security seansı ve argüman byte'ları içermez. Örneğin `31 01 F0 30` çıplak routine ID çağrısıdır.
3. **Net-new sayımı token-düzeyindedir:** 4-hex token'ın unified BMW/MINI metninde hiç geçmemesi esas alındı; aynı ID'nin farklı ECU'da farklı anlamı olabilir (ör. `0x4201` bir ECU'da batarya voltajı, diğerinde ambient pressure). Bu yüzden `SG_FUNKTIONEN` satırları ECU bağlamıyla birlikte tutulmuştur.
4. **Bazı iş tanımları servis/DID vermez:** `CBS_RESET`, `ABGLEICH_CSF_*` (D70/D72), `STATUS_REGENERATION_CSF` gibi işlerde DID `null` bırakıldı; `.prg` bytecode daha derin RE (EdiabasLib full interpreter veya BimmerDis) gerektirir.
5. **N47/B47/B48 dizel için zorunlu DPF rejenerasyon RID'si açık dokümanda yok**; benzin OPF aktif rejenerasyonu (`F0A3`) ve sayac resetleri (`F10C`, `F570`, `F596`) vardır. Bu ayrım raporda açıkça belirtilmiştir.
6. **Mercedes tarafında sıfır net-new dosya** vardır; bunun nedeni açık kaynak eksikliği değil, erişim/lisans (login/paywall/anti-bot/proprietary Xentry) engelidir. Mevcut 21 CBF ve W906 CRD3 DID'leri zaten unified'dadır.
7. `docs/LOCAL_HIDDEN_COMMANDS_AUDIT.md` / `tools/audit_local_hidden_routines.py` bu çalışma sırasında repoda yoktu (başka track sonradan eklemiş olabilir); hidden komut taraması SGBD `SG_FUNKTIONEN` tablolarıyla manuel yapıldı.

---

## 8. Çözüm-Öncelikli Sonraki Adım (WP30/§8)

1. **BMW (hemen):** Staged `bmw_sgbd_service_hex_wp33.json` içindeki iş kayıtlarını `bmw_sgbd_*`/`routines` referans importer'ına bağla (ayrı implementation ajanı). `derived_request_hex` alanını `0x22/0x2E/0x31` okuma/yazma sınıflandırmasıyla `vehicle_verified:false` olarak işle. Özellikle **B47/B48/B58**: `AKTIVE_REGENERATION_OPF 31 01 F0 A3`, `SYSTEMCHECK_OPF 31 01/02/03 F0 7B`, `ABGLEICHWERTE_SCHREIBEN 2E 5F 90`, `STEUERN_BATTERIETAUSCH_REGISTRIEREN 31 01 F0 30`, `CBS_RESET_DATEN_LESEN 22 40 50`, `STEUERN_CBS_DATEN_SICHERN 31 01 F0 ED` referansları.
2. **BMW doğrulama (yasal, tarihli):** AOS BMW Group (`https://aos.bmwgroup.com/`, iç rehberde **9 €/1 saat · 19 €/1 gün**, ISTA) veya kendi lisanslı ISTA/INPA kurulumu + pasif CAN logger/Y-kablo ile **kendi aracında N47/B47/B48** `0x31 03` / `0x2E` / `0x22` TX/RX paketlerini `candump`/`sessions/` kara kutusuna kaydet. Bu, `CBS_RESET` UDS DID'sini ve varsa dizel zorunlu DPF rejenerasyon RID'sini kesinleştirir. Alternatif: kendi `.prg` (`d72n47a0.prg` vb.) + EdiabasLib/`BimmerDis` ile full interpreter dry-run (jump-following) yapıp `CBS_RESET` DID'sini tezgah öncesi doğrula.
3. **Mercedes (yasal, tarihli):** Ücretsiz/açık CBF/SMR-D beklemek yerine:
   - Kendi lisanslı Xentry/DTS Monaco kurulumundaki `...\MB_PKW\Caesar\cbf` (CBF) ve `...\Kontexte\ODXProjekte` (SMR-D) dosyalarını **kendi makinenin gitignored `data/` alanına** kopyala; lokal `CaesarSuite`/`mercedes-mcp/packages/cbf-core`/`OpenVehicleDiag/CBFParser` ile JSON'a çevir (OEM dosyasını repoya koyma!).
   - Resmi kanal: **Mercedes-Benz b2bconnect** (`https://b2bconnect.mercedes-benz.com/`, iç rehberde **~180 €/yıl baz + ~19 €/kredi**, `XENTRY Pass Thru EU` + `ZenZefi`). Kendi OM651/OM654 W906/W212 aracında Xentry "Sonderfunktionen → Dieselpartikelfilter-Regeneration / AdBlue / ASSYST / Injektor-Kodierung" çalıştırırken OBD2 Y-kablo + pasif logger ile `0x31`/`0x2E`/`0x22` çerçevelerini kaydet; kayıtları `vehicle_verified:false` staged JSON'a dönüştür.
   - Öncelik sırası: CRD3 için (a) CBF/SMR-D temin et → `Caesar` ile ASSYST/DPF/AdBlue/Injektor routine ID'lerini çıkar, (b) gerçek araçta `0x31 03` cevap kodlarını (0x30/0x31/0x32) teyit et, (c) `IC_204` ASSYST örnekleriyle (31 01 04 00/01/02/03, 31 01 04 04 AdBlue) karşılaştır.

---

> **Lead notu:** `url_ledger.py sync --strict` çalıştırılırken bu track'in `NEW_URL` listesindeki staging repo'su `https://github.com/Ryun1/bimmer-bridge` (GPL-3.0, commit `0972599349…`) `DOWNLOADED_TOOL_OR_REF` / staged referans olarak işaretlenmelidir; aksi halde 0 SQLite satırlı repo kuralına takılabilir. WP33 bu komutu çalıştırmadı (DB yazma yasak).

*Rapor dosyası: `docs/WP33_HUNT_BMW_MB_SERVICE_HEX.md` — lead ajan için özet: BMW'de 2,890 kayıt / 289 net-new tekil hex ID (368 servis+ID çifti) staged; Mercedes'te yeni açık CBF/SMR-D yok (0 dosya), 21 mevcut CBF ve W906 CRD3 DID'leri zaten unified'da.*
