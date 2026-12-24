# Servis Rutinleri (`0x31`) & Security Access (`0x27` Seed-Key) — Eksik Kapatma Araştırması

> **Kapsam:** WP9 sonrası kalan asıl "sanayi/atölye cihazı" farkları: **`0x27` Seed-Key**, **`0x31` servis rutinleri** (DPF zorunlu rejenerasyon, EPB fren servis modu, BMS akü kaydı, SAS, yağ sıfırlama), **enjektör IMA kodlama** ve **KWP2000/KW1281** protokolleri.  
> **Lokal Veri Konumu:** `/home/kemal/Desktop/openlaunch-tr/data/staged/seedkey_and_routines/` (**82 MB**; `main` ve aktif WP9 worktree'lerine hiç dokunulmadı).

---

## 1. İndirilen Yeni Depolar & Referanslar (`data/staged/seedkey_and_routines/`)

| Klasör / Dosya | Kaynak | Boyut | İçerik & Önemi |
| :--- | :--- | ---: | :--- |
| `unlock-ecu/` | `jglim/UnlockECU` | 5.6 MB | **`UnlockECU/db.json` (1.55 MB, `3.039` ECU güvenlik kaydı)** + **`43` C# `Security/*.cs` algoritması** (Daimler/Mercedes, Bosch/Conti, Delphi, Hyundai SIMK, Honda, Renault Radio, Subaru, VDO, ESP9212, IC172/IC204/KI203/KI221). |
| `psa-seedkey-algorithm/` | `ludwig-v/psa-seedkey-algorithm` | 232 KB | **`ECU_KEYS.md`**, `algorithm.py`, `algorithmSimplified.cs` — **Peugeot / Citroën / DS / Opel (PSA)** `0x27` seed-key algoritmaları ve ECU anahtar tablosu. |
| `ford_seedkey_jjtech_gist.py` | `JJTech0130/3ff9b5c0...` | 3.1 KB | **Ford** legacy 24-bit Galois LFSR (3 byte seed, 5 sabit byte) + modern **HMAC-SHA1** (16 byte seed, 12 sabit byte) `0x27` hesaplayıcı referansı. |
| `vag-sa2-seed-key/` | `bri3d/sa2_seed_key` | 144 KB | **VAG SA2** (programming session) `0x27` seed-key algoritması. |
| `vag-sa2go/` | `jpbede/sa2go` | 172 KB | VAG SA2 Go portu / test vektörleri. |
| `vag-kw1281test/` | `gmenounos/kw1281test` | 1.9 MB | **VAG K-Line / KW1281 / KWP2000** (`EDC15`, `EDC16`, `VdoCluster`, `MarelliCluster`, `Tester.Kwp2000Diag.cs`). |
| `mqb_contitool/` | `perkthefox/mqb_contitool` | 49 MB | **VAG MQB** gerçek UDS akışları (`frf_key.py` 928 KB, `MDF_VW.xml` 308 KB, `workflows.py` 244 KB, `dtc_j533.py` 118 KB, `zdc.py` 105 KB). |
| `beemuu/` | `ohgeeceee/beemuu` | 24 MB | Rust BMW teşhis aracı (`src-tauri/src/commands.rs` 81 KB, `signal_index.json` 62 KB, `research/bmw_diag_dim01_dtcs.md` 54 KB) — **akü kaydı / CBS sıfırlama** referansı. |
| `hmg-gkflasher/` | `Dante383/GKFlasher` | 2.0 MB | **Hyundai / Kia** flash & security access / SMARTRA referans kodu (`gkflasher.py`, `flasher/ecu.py`, `flasher/kernel.py`). |

*(Not: `jakka351/SecurityAccess0x27` klonu `Repository not found` döndü; atlandı.)*

---

## 2. Fiat Enjektör Kodlama (`IMA`) & Zorunlu DPF Rejenerasyon (`0x31`) — Kesin Sonuç

- **Bu ek turda da** açık internette **Fiat `MJD6F3` / `MJD8F` / `MJD9DF`** için hazır **`0x31` zorunlu DPF rejenerasyon**, **`0x2E`/`0x3B` enjektör IMA yazma byte'ları** veya **Magneti Marelli `0x27` seed-key algoritmaları** bulunamadı (DMCA / kapalı yazılım sınırı).
- **Yapılan dürüst gözlem:** Mevcut `openlaunch-tr` içinde `seedkey.rs` / `sa2.rs` / `psa_keys.inc` iskeletleri zaten var; yeni indirilen `unlock-ecu`, `psa-seedkey-algorithm`, `ford_seedkey_jjtech_gist.py`, `vag-sa2-seed-key`, `mqb_contitool` ve `beemuu` **diğer neredeyse tüm büyük markalardaki `0x27` / `0x31` / `KWP` boşluklarını ciddi biçimde kapatıyor**.
- **Fiat için kalan tek gerçekçi yöntem:** Fiziksel bir MultiJet Fiat üzerinde **Y-splitter + CANable** ile Delphi DS150E veya MultiECUScan'in (1) PROXI oku, (2) yağ/servis sıfırla, (3) DPF rejenerasyon, (4) enjektör kodu oku trafiğini kaydetmek.

---

## 3. WP10 İçin Önerilen Kullanım (WP9 + `openlaunch.sqlite` Sonrası)

1. **`unlock-ecu/UnlockECU/db.json` (3.039 kayıt)** + **`Security/*.cs`** → `seedkey.rs` genişletmesi (Mercedes/Bosch/Delphi/Honda/Hyundai/Renault/Subaru).
2. **`psa-seedkey-algorithm`** + **`ford_seedkey_jjtech_gist.py`** + **`vag-sa2-seed-key`** → `seedkey.rs` ve `sa2.rs` test vektörleri ve eksik anahtarlar.
3. **`mqb_contitool` (`workflows.py`, `dtc_j533.py`, `MDF_VW.xml`)** + **`vag-kw1281test`** → VAG eski (K-Line/EDC15/16) ve modern (MQB) servis akışı desteği.
4. **`beemuu` (`commands.rs`, `signal_index.json`, `bmw_diag_dim01_dtcs.md`)** → BMW servis fonksiyonları (BMS akü kaydı, CBS reset) ve DTC referansı.
5. **`hmg-gkflasher`** → Hyundai/Kia K-Line / MTOS protokol referansı.
