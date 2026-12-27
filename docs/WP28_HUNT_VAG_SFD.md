# WP28 Deep Hunt — VAG SFD / SFD2 Open UDS Protocol, Cryptographic Reality & Legitimate Token-Flow Specification

**Date:** 2026-12-27  
**Scope:** Multi-language (`EN`, `DE`, `RU`, `PL`, `ZH`) deep hunt across GitHub, GitLab, Gists, Ross-Tech Wiki/Tour, VCTool, independent automotive security reports, academic papers (ACM CCS 2024), and local `data/vag/` assets.  
**Policy:** Strictly legitimate protocol research & user-supplied token workflow only. **Zero** cracked/leaked private keys, pirated token generators, or paywall/login/Cloudflare bypasses. All protocol/ECU entries remain `vehicle_verified: false` until confirmed on real hardware.

---

## 1. Executive Summary (Honest Verdict — No Hype)

1. **Zero open-source SFD/SFD2 token generators or complete SFD UDS implementations exist on GitHub or GitLab.**
   - Across GitHub API, GitLab API, Gists, and multi-language web sweeps, **0** public open-source repositories implement working VAG SFD/SFD2 token generation or complete verified SFD UDS stacks.
   - Standard open-source UDS stacks (`pylessard/python-udsoncan`, `mdabrowski1990/uds`, `openxc/uds-c`, `luminartech/uds_protocol`) implement ISO 14229-1 services (`0x10`, `0x14`, `0x22`, `0x27`, `0x29`, `0x2E`, `0x31`), while VAG-focused repos (`mcd-diag-rs` already in local `data/vag/`, `arthur-rl/open-diagnostic-platform` Issue #2) explicitly note that SFD is **not yet implemented** and can only be supported via **legitimate user-supplied tokens / OEM-authorized backends**.
2. **Cryptographic reality: Offline token generation without VW's private signing keys is mathematically impossible.**
   - Both SFD (Gen 1, ~MY2020+) and SFD2 (Gen 2, ~MY2023/2024+, UNECE R155/R156) use **asymmetric PKI cryptography** (Card Verifiable Certificates / digital signatures verified against Volkswagen Root/Sub-CA public keys burned into the ECU's HSM).
   - VW's private signing keys **never leave Volkswagen's backend servers** (erWin / ODIS / authorized partners with 100% natural-person traceability and government-ID verification, e.g., Ross-Tech VCDS Release 26.9+ SFD-Online, OBDeleven 2FA, PCI Diagnosetechnik).
   - Independent security teardown (`conditionsnotcorrect.com`, Dec 2026) confirms **0 public demonstrations of any bypass for SFD2**.
3. **Critical Honesty Audit on Hex IDs (`0x0174`, `0xC004`–`0xC009`):**
   - **No public primary specification or verified CAN/DoIP wire trace confirms `0x0174` or `0xC004`/`0xC005`/`0xC007`/`0xC008`/`0xC009` as universal VAG SFD DIDs/RIDs.**
   - In VAG enthusiast forums, `0174` most commonly refers to **BCM (`09`) firmware version `0174`** (MQB37w/MQB-Evo), not a universal SFD DID.
   - What **IS** primary-source verified (Ross-Tech Wiki): VAG ECUs expose SFD & Diagnostic Filter state via **ASAM/ODX identifiers** (`MAS18157-MAS18164` for SFD remaining duration; `IDE13754` / `MAS16867` / `MAS16875` / `IDE04447` / `MAS16866` for Diagnostic Filter status; `IDE16611` for temporary filter deactivation in Gateway `19`). Their underlying 16-bit hex DIDs/RIDs are **ODX-container-dependent** per ECU/platform.
   - Therefore, OpenLaunch TR MUST treat candidate raw hex IDs (`0x0174`, `0xC004`–`0xC009`, and ISO 14229-1:2020 `0x29` Authentication sub-functions) as **configurable, ODX-resolved candidates (`vehicle_verified: false`)**, never hard-coded as universal truth.
4. **Good News for Diagnostics:**
   - **Read-only diagnostics (`0x19` DTCs, `0x22` live data / identification, `0x10 0x01`/`0x03`) remain open without SFD** on 2020+ VAG vehicles (subject only to the Gateway `19` Diagnostic Firewall / Filter, which is deactivated on most vehicles simply by **opening the hood**).

---

## 2. Phase 1 — Local `data/` Audit Findings

Inspected `/home/kemal/Desktop/openlaunch-tr/data/vag/` before web hunting:
- `data/vag/mcd-diag-rs/README.md` (lines 46, 52): Explicitly documents *"There is no notion of SFD or certificate login at this time, so a lot of functionality on most ~2022+ vehicles won't work correctly"* and proposes *"Add support for SFD certificate exchange; we don't have a client token or the server API, but there are ways to acquire these tokens and we could support pasting one in if you come about it."*
- `data/vag/ross-tech/allpages_index.json` (line 1495) & `procedures_and_coding.json` (line 1315): Lists `SFD` and notes MQB-Evo Steering Assist (`44`, `BASGEN1MQB37`) may require SFD unlock prior to G85 Basic Setting.
- `data/vag/wp18_deep_hunt/vag-uds-ids/readme.md`: Contains standard VAG CAN/UDS addressing, **no** SFD routine IDs.
- No existing SFD ODX/DID/RID tables existed locally prior to WP28.

---

## 3. Verified Sources & Downloaded Reference Assets

Legitimate public reference documents downloaded to gitignored `data/vag/wp28_sfd_ref/` with `MANIFEST.json` (all `vehicle_verified: false`):

| Source / Asset | URL | License / Provenance | Verified Content & Value | Local Path (gitignored) |
|---|---|---|---|---|
| **Ross-Tech Wiki: SFD, Diagnostic Filter & Firewall** | https://wiki.ross-tech.com/wiki/index.php/SFD | `public-vendor-wiki` | Authoritative primary doc: SFD vs SFD2, VCID markers (`SFD [x]`, `SFD+SFD2 [x]`, `-R`), exact ASAM IDs (`IDE13754`, `IDE16611`, `MAS18157-MAS18164`), PR-codes (`NI1/NI7/NI8/NI9`), `UNECE` ODX suffix, hood-open firewall rule. | `data/vag/wp28_sfd_ref/ross_tech_wiki_sfd.html` (27,878 B) |
| **Ross-Tech VCDS Tour: Offline SFD** | https://www.ross-tech.com/vcds/tour/sfd.php | `public-vendor-doc` | Confirms legitimate offline copy-challenge → external authorized token → paste-response workflow, and confirms some functions (e.g. SRI reset on certain clusters) still work without SFD. | `data/vag/wp28_sfd_ref/ross_tech_tour_sfd_offline.html` (8,542 B) |
| **Ross-Tech VCDS Tour: Online SFD** | https://www.ross-tech.com/vcds/tour/sfd-online.php | `public-vendor-doc` | Confirms VW's 100% traceability requirement: natural-person identity verification (government photo ID), registered HEX-V2/HEX-NET, VCDS Release 26.9+, VIN + module address logging. | `data/vag/wp28_sfd_ref/ross_tech_tour_sfd_online.html` (16,307 B) |
| **entermotorcom / audi-vag-oem-retrofit-reference** | https://github.com/entermotorcom/audi-vag-oem-retrofit-reference | `unlicensed-public-github` | Practitioner reference comparing SFD vs SFD2, MQB/MQB-Evo/MLB-Evo chassis codes, VAS 6154A DoIP vs VCDS/OBDeleven capabilities. | `data/vag/wp28_sfd_ref/entermotorcom_vag_retrofit_sfd_ref.md` (9,940 B) |
| **Conditions Not Correct (0x22) — Teardown: VAG CP, SFD & SFD2** | https://conditionsnotcorrect.com/#authentication-required--04-sfd-and-sfd2 | Public technical report (Dec 2026) | Best independent forensic synthesis: grades claims (`ESTABLISHED` vs `CONTESTED` vs `NOT ESTABLISHED`), separates WFS vs Component Protection vs SFD/SFD2, warns against unverified cipher/token folklore, cites EU Delegated Reg. 2026/699 & SERMI. | Reference URL (not mirrored) |
| **VCTool Official SFD Documentation** | https://vctool.app/sfd/ | `public-vendor-doc` | Confirms SFD v1 vs SFD v2 operational split: SFD v1 protects diagnostic routines (EPB, SRI), SFD v2 protects calibration/coding/adaptation with per-payload checksum signature; documents manual challenge export & signed-token import. | Reference URL (not mirrored) |
| **ACM CCS 2024 / CSCS '24 Paper** | DOI: `10.1145/3689936.3694695` (Lauser, Munoz Molto, Krauß — Hochschule Darmstadt) | Academic publication (Oct 2024) | *"(Un)authenticated Diagnostic Services: A Practical Evaluation of Vulnerabilities in the UDS Authentication Service"* — academic analysis of ISO 14229-1 UDS `0x29` Authentication implementations. | Reference DOI |
| **arthur-rl / open-diagnostic-platform (Issue #2)** | https://github.com/arthur-rl/open-diagnostic-platform/issues/2 | `GPL-3.0` | Clean Rust architecture blueprint for user-supplied SGW/SFD session state (`GatewayState::{NotPresent, Locked, Unlocked { expires }}`) separated from per-ECU `0x27` SecurityAccess. | Reference URL |

---

## 4. Cryptographic Reality: SFD (Gen 1) vs. SFD2 (Gen 2)

### 4.1 The Three Separate VAG Locks (Never Confuse Them)
| Lock | German Name | Question Asked | Effect When Locked | Legitimate Resolution |
|---|---|---|---|---|
| **Immobiliser** | Wegfahrsperre (WFS) | May this engine run? | Engine disabled (cluster/ECM/keys). | Authorized key/ECM/cluster matching (ODIS/SERMI). |
| **Component Protection** | Komponentenschutz (KS) | Does this module belong to this VIN? | Car drives; module restricts features (no audio, limited HVAC, persistent fault e.g. `U1101`). | VW server release via ODIS online (checks stolen status & compatibility). |
| **SFD / SFD2** | Schutz der Fahrzeugdiagnose | May this tool write to this module? | **Reads work.** Coding, adaptation, basic settings, output tests refused. | Timed unlock token from VW server (SFD1) + per-payload signature (SFD2). |

### 4.2 SFD (Gen 1) vs. SFD2 (Gen 2) Comparison
| Dimension | Pre-SFD (< MY2020) | SFD Gen 1 (~MY2020–2023) | SFD2 (~MY2023/2024+, UNECE R155/R156) |
|---|---|---|---|
| **Platforms** | PQ35/46, MQB, MLB | MQB-Evo (Golf 8, A3 8Y, Octavia 4, Leon 4), MEB (ID.3/4), MLB-Evo facelift | MQB-Evo / MEB / PPC / PPE MY2024+ (`PR-NI1/NI7/NI8/NI9`, Gateway ODX ending in `UNECE`) |
| **Cryptographic Model** | Static 5-digit login or local `0x27` SA2 seed-key | Asymmetric PKI: ECU issues dynamic challenge; VW backend signs timed unlock token (CVC / asymmetric signature verified by ECU HSM). | **Layered on top of SFD1** (does not replace SFD1). Every calibration/coding/adaptation write requires a **unique VW-signed payload checksum/token**. |
| **Unlock Scope & Duration** | Session-scoped (`0x10`/`0x27`) | Module-scoped timed unlock (~**89–90 minutes** countdown in `MAS18157-MAS18164`, then auto-relocks). | SFD1 still unlocks routine workshop service jobs (SRI, DPF regen, EPB). **SFD2 signs each individual coding/adaptation payload**; changing 1 bit invalidates the signature. |
| **Offline Token Generation Possible?** | Yes (known SA2 algorithms) | **NO** without VW private signing keys. Offline *submission* is possible ONLY if the token was signed externally by an authorized VW backend/provider. | **NO** without VW private signing keys. Retrofits/non-factory codings are effectively blocked unless VW's server signs the target dataset. |
| **Read-Only Access (`0x19`, `0x22`)** | Open | **Open** (open hood to deactivate Diagnostic Firewall if active) | **Open** (open hood / Gateway filter check; `-R` Restricted read-only mode still allows scans) |
| **Traceability** | None | 100% VW traceability (natural person ID, VIN, ECU address, timestamp) | 100% VW traceability + UNECE R155/R156 audit trail + EU Reg. 2026/699 / SERMI |

> **Honest Folklore Warning:** Public web posts often claim specific unverified details (e.g., "AES-256 64-byte tokens" or exact undocumented key lengths). No primary VW specification or academic trace confirms the exact internal cipher/key-size constants across all ECU generations; what *is* confirmed is that verification is **asymmetric PKI** against ECU-embedded VW public certificates, making offline keygen impossible without compromising VW's backend HSM.

---

## 5. Complete Legitimate UDS Protocol Flows (Read, Clear DTC, Coding, Adaptation, Basic Settings & SFD Token Lifecycle)

> **Safety Gate Reminder:** In OpenLaunch TR, **all** entries below carry `vehicle_verified: false` until verified on a real vehicle/bench ECU.
> - First real-vehicle tests MUST stay strictly in `--mode real` (`SafetyMode::RealReadOnly`).
> - DTC clear (`0x14`) requires `--allow-clear-dtc` (`RealClearDtc`) + automatic SHA-256 pre-clear JSON backup.
> - Any write (`0x2E`), security unlock (`0x27`/`0x29`), or SFD write/unlock routine (`0x31`) requires `--allow-write` (`RealWrite`) + live-VIN backup + KOEO preflight (`PID 0x42 >= 11.8 V`, `PID 0x0C == 0 RPM`).

### 5.1 Pre-Conditions Checklist (Required Before Any SFD or Write Flow)
1. **Physical / Vehicle State:**
   - **Hood OPEN** (mandatory on MY2015+ VAG vehicles to deactivate the Gateway `19` Diagnostic Firewall — verified by Ross-Tech Wiki).
   - Ignition ON, Engine OFF (**KOEO**: OBD-II `PID 0x0C == 0 RPM`).
   - Battery voltage **>= 11.8 V** (OBD-II `PID 0x42`; stable battery maintainer recommended for any write/coding).
   - Vehicle stationary (`speed == 0 km/h`), parking brake / gear preconditions per specific routine.
2. **Transport & Session:**
   - Transport: CAN-FD / 11-bit or 29-bit ISO-TP (ISO 15765-2) or **DoIP (ISO 13400)** (required for large SFD/SFD2 certificate payloads on MEB/MQB-Evo/MLB-Evo — cheap adapters with small ISO-TP buffers truncate multi-hundred-byte tokens!).
   - Enter Extended Diagnostic Session: `0x10 0x03` → expect `0x50 0x03 [P2_H P2_L P2*_H P2*_L]`.
   - Maintain session with periodic `TesterPresent` (`0x3E 0x80` suppress-pos-resp or `0x3E 0x00` every ~2 s).

### 5.2 Flow A — Read-Only Status, Diagnostic Filter & Identification (`--mode real` SAFE)
Allowed in `SafetyMode::RealReadOnly`:

| Step | UDS Request | Expected Positive Response | Purpose & Verification Status |
|---|---|---|---|
| 1. Session | `10 03` (or `10 01`) | `50 03 ...` | Extended (or Default) Diagnostic Session — **ISO 14229 verified**. |
| 2. ECU Identification | `22 F1 90` (VIN), `22 F1 87` (Part No), `22 F1 89` (SW Ver), `22 F1 8C` (ECU Serial), `22 F1 9E` (ASAM/ODX ID), `22 F1 A2` (ASAM Ver) | `62 F1 xx <ascii>` | Standard VAG identification DIDs. Check `F1 9E` for `UNECE` suffix (e.g., `EV_GatewICAS1MEBUNECE` → SFD2 indicator) — **ISO 14229 / Ross-Tech verified**. |
| 3. Read DTCs | `19 02 09` (or `19 02 FF`) | `59 02 <avail_mask> [DTC3 status]...` | Read fault codes (open without SFD) — **ISO 14229 verified**. |
| 4. Gateway `19` Diagnostic Filter Status | `22 <ODX_DID>` mapping to `IDE13754` (`MAS16867`, `MAS16875`, `IDE04447`, `MAS16866`) | `62 <DID> <status_bytes>` | Check whether `Filter is not active` (`hood open`) or `Filter active` (`Function active: SFD protected`) — **ASAM IDs Ross-Tech verified; raw DID hex is ODX-resolved (`vehicle_verified: false`)**. |
| 5. SFD Activation Status | `22 <ODX_DID>` (candidate: `0x0174` — **unverified**) mapping to `MAS18157-MAS18164` | `62 <DID> <lock_state + remaining_min>` | Read SFD lock flag & remaining unlock minutes (`0..89 min`). **Note:** `0x0174` is an unverified candidate; MUST be resolved from the ECU's ODX file (`vehicle_verified: false`). |

### 5.3 Flow B — Legitimate DTC Clear (`0x14`, `--allow-clear-dtc`)
| Step | UDS Request | Expected Response | Notes & Preconditions |
|---|---|---|---|
| 1. Pre-clear backup | `19 02 FF` + `22 F1 90` | Save SHA-256 JSON backup | Mandatory OpenLaunch TR gate before `0x14`. |
| 2. Clear DTCs | `14 FF FF FF` (all groups) | `54` | Open without SFD on most ECUs; some SFD-protected safety/emissions/CP DTCs either require SFD unlock or immediately return (`U1101` Component Protection cannot be cleared without KS release). |

### 5.4 Flow C — Legitimate SFD User-Token Challenge / Unlock / Lock / Reset Flow (`--allow-write`)

#### C.1 Challenge Export (Read-Only Preparation) & User-Supplied Token Submission
Because OpenLaunch TR does **not** hold VW private keys or dealer credentials, the **only legitimate architecture** is the **VCDS / VCTool manual challenge-response flow**:
1. Tool requests the ECU's **SFD Unlock Request / Challenge Structure** (typically containing ECU logical address / serial number, VIN, ECU HSM nonce/random challenge, key/role ID, and for SFD2 the hash/checksum of the planned payload).
2. Tool exports this challenge (hex / Base64 / JSON) to the user.
3. User submits the challenge to their **own authorized VW backend / erWin / ODIS / licensed token provider** and obtains the signed **Release Token** (CVC / ASN.1 DER signed structure).
4. User pastes/imports the signed token into OpenLaunch TR; tool submits it to the ECU under `--allow-write` and verifies `MAS18157-MAS18164` shows remaining unlock minutes (`> 0`).

#### C.2 UDS Transport Mechanism — Two Candidate Protocol Bindings (Honest Status)
Because Volkswagen has **not** publicly published its internal SFD UDS byte specification (`conditionsnotcorrect.com` Section 10: *"No published trace or specification"*), OpenLaunch TR's SFD protocol layer MUST support **ODX-driven binding** across both known architectural patterns, with every raw hex ID clearly tagged `vehicle_verified: false`:

**Pattern 1 — RoutineControl (`0x31`) Candidate Binding (SFD v1 / ODX-resolved RIDs):**
| Operation | Candidate UDS Frame | Candidate RID | Verification Status | Safety Tier |
|---|---|---|---|---|
| **Request Unlock Challenge** | `31 01 <RID_H RID_L> [role/opt]` | `0xC004` *(unverified candidate; ODX-resolved)* | `unverified_candidate`, `vehicle_verified: false` | Read-like challenge export (still guard behind explicit `--sfd-challenge` flag; never auto-run) |
| **Submit Signed User Token** | `31 01 <RID_H RID_L> <signed_token_bytes>` | `0xC005` *(unverified candidate; ODX-resolved)* | `unverified_candidate`, `vehicle_verified: false` | `--allow-write` (`RealWrite`) |
| **Lock SFD Immediately** | `31 01 <RID_H RID_L>` | `0xC007` or `0xC008` *(unverified candidate; note ambiguity between lock vs status across secondary sources — MUST resolve from ODX!)* | `unverified_candidate`, `vehicle_verified: false` | `--allow-write` (`RealWrite`) |
| **Query SFD Routine Status** | `31 01 <RID_H RID_L>` or `31 03 <RID_H RID_L>` | `0xC008` *(unverified candidate; ODX-resolved)* | `unverified_candidate`, `vehicle_verified: false` | Read-only status query |
| **Reset SFD State** | `31 01 <RID_H RID_L>` | `0xC009` *(unverified candidate; ODX-resolved)* | `unverified_candidate`, `vehicle_verified: false` | `--allow-write` (`RealWrite`) |

**Pattern 2 — ISO 14229-1:2020 Service `0x29` (Authentication / APCE) Binding (SFD2 / UNECE standard layer):**
| Sub-Function | UDS Request | Positive Response | Standard Status |
|---|---|---|---|
| `0x00` deAuthenticate | `29 00` | `69 00 <ret>` | **ISO 14229-1:2020 verified** |
| `0x01` verifyCertificateUnidirectional | `29 01 <commCfg> <certLen2> <cert> <chalLen2> <chal>` | `69 01 <ret> <chalLen2> <ecu_chal> ...` | **ISO 14229-1:2020 verified** |
| `0x02` verifyCertificateBidirectional | `29 02 ...` | `69 02 ...` | **ISO 14229-1:2020 verified** |
| `0x03` proofOfOwnership | `29 03 <proofLen2> <signature> <ephPubKeyLen2> <key>` | `69 03 <ret> ...` | **ISO 14229-1:2020 verified** |
| `0x04` transmitCertificate | `29 04 <certEvalId2> <certLen2> <cert>` | `69 04 <ret>` | **ISO 14229-1:2020 verified** |
| `0x08` authenticationConfiguration | `29 08` | `69 08 <ret>` | **ISO 14229-1:2020 verified** (read-only capability probe!) |

> **Important:** Sending `29 08` (`authenticationConfiguration`) is a standard ISO 14229-1:2020 read-only probe that asks an ECU whether it supports Service `0x29` (`APCE` vs `ACR`) without mutating state.

### 5.5 Flow D — Legitimate Coding, Adaptation & Basic Settings (`0x27`, `0x2E`, `0x31`, `--allow-write`)
Once Gateway `19` Diagnostic Filter is inactive (hood open, or Gateway `19` SFD-unlocked + `IDE16611` set to `not active` for 20 km) AND the target ECU is unlocked (via `0x27` SecurityAccess on pre-SFD modules, or via SFD1/SFD2 token on 2020+ modules):

1. **Pre-write backup (MANDATORY):** Read current value via `22 <DID>` (e.g., Long Coding `22 06 00` on many VAG UDS ECUs, or target Adaptation DID from ODX) + `22 F1 90` (VIN) and save SHA-256 JSON snapshot.
2. **Legacy SecurityAccess (`0x27`, non-SFD modules or hybrid ECUs):**
   - `27 <odd_level>` (e.g., `27 03` or `27 11`) → `67 <odd_level> <seed>`
   - `27 <even_level>` `<computed_key>` → `67 <even_level>`
   - *Never* silently fall back to simulator keys in `--mode real` / `--allow-write`.
3. **Write Coding / Adaptation (`0x2E` WriteDataByIdentifier):**
   - Request: `2E <DID_H> <DID_L> <new_payload>` → Positive Response: `6E <DID_H> <DID_L>`
   - On **SFD2** modules, the payload (or accompanying SFD2 signature routine) must carry the VW-signed checksum for the exact `<new_payload>` bytes; otherwise the ECU rejects the write.
4. **Basic Settings / Service Routines (`0x31` RoutineControl):**
   - Start: `31 01 <RID_H> <RID_L> [params]` → `71 01 <RID_H> <RID_L> [status]`
   - Poll Results: `31 03 <RID_H> <RID_L>` → `71 03 <RID_H> <RID_L> [result]`
   - Stop: `31 02 <RID_H> <RID_L>` → `71 02 <RID_H> <RID_L> [status]`
5. **Post-write Verification & Re-lock:**
   - Re-read `22 <DID>` to confirm persisted bytes and `19 02 09` to check for new DTCs.
   - Optionally re-lock SFD via the ECU's ODX lock routine (or wait for the 89–90 min timer / ignition cycle).

### 5.6 Expected Negative Response Codes (NRCs) in SFD / Write Flows
| NRC | ISO 14229 Name | Typical VAG SFD / Firewall Meaning |
|---|---|---|
| `0x11` | `serviceNotSupported` | Service (e.g. `0x29`) not implemented on this ECU. |
| `0x12` | `subFunctionNotSupported` | Invalid routine sub-function or auth sub-function. |
| `0x13` | `incorrectMessageLengthOrInvalidFormat` | Truncated SFD token (ISO-TP buffer limit) or wrong payload length. |
| `0x22` | `conditionsNotCorrect` | Hood closed (Diagnostic Filter active), engine running, voltage low, or SFD precondition unmet. |
| `0x24` | `requestSequenceError` | Token submitted without prior challenge, or session reset mid-flow. |
| `0x31` | `requestOutOfRange` | DID/RID not present on this ECU or invalid parameter value. |
| `0x33` | `securityAccessDenied` | SFD locked or `0x27` SecurityAccess required before `0x2E`/`0x31`. |
| `0x34` | `authenticationRequired` | ISO 14229-1:2020 authentication required (reported conceptually for SFD2; unconfirmed on wire per `conditionsnotcorrect.com`). |
| `0x35` | `invalidKey` | Invalid `0x27` key or rejected signature. |
| `0x36` / `0x37` | `exceededNumberOfAttempts` / `requiredTimeDelayNotExpired` | Lockout timer active; **stop immediately and do not brute-force**. |
| `0x78` | `requestCorrectlyReceived-ResponsePending` | ECU HSM is verifying RSA/ECDSA signature — wait for final response (do not timeout early!). |

---

## 6. 2020+ VAG ECU Matrix: SFD / SFD2 vs. Read-Only Accessibility

Synthesized from Ross-Tech Wiki, VCDSpro (PCI Diagnosetechnik), VCTool, `entermotorcom`, and `conditionsnotcorrect.com` (all `vehicle_verified: false` — exact protection varies by model year, platform, and firmware):

| Addr | Module Name (EN / DE) | Read-Only (`0x19`, `0x22`) Without SFD? | SFD1 Protected (MY2020+ Coding/Adapt/Basic Settings)? | SFD2 Protected (MY2024+ `UNECE` / `NI1/7/8/9`)? | Notes |
|---|---|---|---|---|---|
| **01** | Engine Electronics / Motorelektronik | **Yes** | Partial (mostly legacy `0x27` / emissions) | Increasing on MY2024+ | Standard OBD-II + UDS read open; tuning/coding strictly restricted. |
| **03** | ABS / Brakes / Bremsenelektronik | **Yes** | **Yes** (EPB pad retraction, coding, bleeding) | **Yes** (SFD1 for EPB service; SFD2 for coding) | Service EPB retraction still works with SFD1 unlock. |
| **08** | Auto HVAC / Climatronic | **Yes** | **Yes** (e.g. `EV_ACClimaBHBE3ADV`) | **Yes** (often `SFD+SFD2 [x]` + `-R`) | Also commonly protected by Component Protection (KS). |
| **09** | Central Electrics / BCM (`J519`) | **Yes** | **Yes** (most commonly locked module) | **Yes** | Lighting, locks, comfort, ambient coding require SFD/SFD2. |
| **13** | Auto Dist. Reg / ACC Radar | **Yes** | **Yes** | **Yes** (ADAS / UNECE R155 priority) | Calibration & coding heavily restricted under SFD2 + CP. |
| **15** | Airbag | **Yes** | Partial / Yes | **Yes** | Safety-critical; never write without factory procedure. |
| **17** | Instrument Cluster / Kombiinstrument | **Yes** | **Yes** (some clusters still allow SRI reset without SFD) | **Yes** (coding/adaptations; SRI via SFD1) | Also tied to Immobiliser (WFS) & Component Protection. |
| **19** | CAN Gateway (`J533` / `ICAS1`) | **Yes** | **Yes** (unlock first if Diagnostic Filter active!) | **Yes** (`EV_GatewICAS1MEBUNECE` → `SFD+SFD2 [x]`) | Houses Diagnostic Firewall (`IDE13754` / `IDE16611`). Open hood first! |
| **44** | Steering Assist (`J500`, `BASGEN1MQB37`) | **Yes** | **Yes** (G85 Steering Angle Basic Setting on newer SW) | **Yes** | Documented in local `data/vag/ross-tech/procedures_and_coding.json`. |
| **5F** | Infotainment / Informationselektronik | **Yes** | **Yes** | **Yes** | MIB3/ICAS3; also Component Protection (KS) + FEC/SWaP. |
| **A5** | Front Assist Camera / Vorfeldkamera | **Yes** | **Yes** | **Yes** (ADAS / UNECE R155 priority) | Lane Assist, Sign Assist, calibration. |
| **06/46** | Seat Memory / Comfort | **Yes** | **Yes** (often `-R` Restricted behind filter) | **Yes** | Component Protection (KS) common on used modules. |

---

## 7. Recommended OpenLaunch TR Architecture (Future WP)

1. **Read-Only SFD & Firewall Inspector (`--mode real` SAFE):**
   - Probe `22 F1 9E` (ASAM/ODX ID) to detect `UNECE` (SFD2 heuristic), `29 08` (ISO 14229-1:2020 Authentication capability probe), and ODX-resolved DIDs for `IDE13754` (Diagnostic Filter) and `MAS18157-MAS18164` (SFD remaining timer).
   - Emit clear user guidance: *"Open the hood to deactivate Diagnostic Firewall"* or *"ECU is SFD/SFD2 locked — read-only diagnostics available; coding/adaptation requires a legitimate user-supplied SFD token."*
2. **Legitimate User-Supplied Token Bridge (`--allow-write` ONLY):**
   - Never bundle keys, credentials, or bypasses.
   - Provide `sfd-challenge` (export challenge from ODX-resolved RID/service) and `sfd-unlock --token-file <path>` (submit user's legitimately obtained signed token via ODX-resolved RID/`0x29`, honoring `NRC 0x78` ResponsePending and DoIP/multi-frame ISO-TP lengths).
   - Model session state cleanly like `arthur-rl/open-diagnostic-platform`: `SfdState::{Unknown, NotProtected, Locked, Unlocked { remaining_minutes: Option<u16> }}`, strictly separate from legacy `0x27` `SecurityAccess`.

---

## 8. Dead-End Ledger (2026-12-27)

| Target / OEM | URL / Source | Channel | Status / Reason | Date |
|---|---|---|---|---|
| VAG SFD open-source UDS repos | GitHub API (`q=schutz+fahrzeug+diagnose`, `q=volkswagen+sfd`, `q=vag+sfd`) | GitHub | `0` working SFD UDS / token-flow code repositories found (only 1 retrofit README `entermotorcom/audi-vag-oem-retrofit-reference` and 1 design issue `arthur-rl/open-diagnostic-platform#2`). | 2026-12-27 |
| VAG SFD GitLab repos | GitLab API (`search=vag+sfd`, `search=sfd+uds`) | GitLab | `0` repositories found. | 2026-12-27 |
| Public VAG SFD raw hex RID/DID spec (`0x0174`, `0xC004`–`0xC009`) | GitHub, GitLab, Gists, Ross-Tech, AUTOSAR/Elektrobit (`SfdA`/`SfdC`), ZH/DE/RU/PL web | Multi-channel | **Not publicly published / proprietary VW LAH/ODX.** No primary spec or verified CAN/DoIP trace confirms `0x0174` or `0xC004`–`0xC009` as universal SFD IDs. Must be resolved from ECU ODX datasets. | 2026-12-27 |
| Drive2.ru SFD UDS traces | `site:drive2.ru` search for `C004`/`C005`/`0174` SFD | Forum (RU) | No indexed raw UDS hex traces returned (platform indexing restriction + users use ODIS/VCTool/OBDeleven GUIs rather than raw hex). | 2026-12-27 |
| Embedded Computing Design — UDS `0x29` article | https://embeddedcomputing.com/application/automotive/new-uds-authentication-enhanced-security-familiar-challenges | Technical article | **Cloudflare Turnstile / JS challenge (`__cf_chl_opt`)** — stopped immediately per policy, never bypassed. | 2026-12-27 |
| Offline SFD / SFD2 token generator | All channels | All | **Cryptographically impossible** without VW's backend private RSA/ECDSA signing keys; pirated/leaked keys strictly out of scope. | 2026-12-27 |
