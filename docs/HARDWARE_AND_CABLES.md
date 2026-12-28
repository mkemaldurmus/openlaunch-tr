# Hardware, Cables & Legitimate Access Guide

> **Honest boundary:** OpenLaunch-TR is **simulator/loopback/protocol proven**, not a real-car verified replacement for commercial scan tools yet. Every diagnostic record keeps `vehicle_verified: false`. This guide explains what each adapter/cable physically reaches and which gates are deliberately left intact.

[← README](../README.md) · [Türkçe README](../README.tr.md) · [Verification](VERIFICATION.md) · [Detailed Reference](README_DETAILED.md)

## 1. Quick decision table

| Need | Recommended | What it unlocks | Hard limits |
|---|---|---|---|
| Most CAN/UDS/ELM327 workflows | **Vgate vLinker FS USB** (STN/ELM USB) | HS-CAN 11/29-bit ISO-TP, Ford MS-CAN via `STP53`, K-Line pin 7, J1850 PWM/VPW, FEPS 18 V pin 13 | **No CAN-FD** (`vLinker FS` is classic CAN 2.0B), no GM SW-CAN pin 1, no DoIP/ENET, no SGW bypass, no raw VAG KWP1281 |
| Fiat/Alfa/Jeep/PSA/Opel legacy | **MultiECUScan 6-piece colored set (A1–A6)** | See color table below | Does **not** bypass 2018+ FCA `12+8` SGW; not for PSA/Opel platform twins; no CAN-FD/SW-CAN/DoIP |
| Linux CAN lab / CAN-FD work | **SocketCAN adapter** (e.g. CANable 2.0 FD) | Raw CAN, CAN-FD via `--fd`, loopback lab with `vcan0` | Adapter does not remove OEM security gateways or seed-key locks |
| BMW F/G Ethernet diagnostics | **BMW ENET cable** + `--enet` | DoIP/HSFZ read workflows | NCD 2.0 / Secure Coding 2.0 still needs BMW authorization |
| VW/Škoda/SEAT/Audi < 2004 | **FT232RL KKL 409.1** | KWP1281 serial | `vLinker FS` cannot do raw KWP1281 |
| 2018+ FCA writing/clearing | **FCA `12+8` SGW adapter** | Physical SGW path for supported modules | No software bypass; use only on supported vehicles/legal diagnostics |
| 2019+ Renault/Dacia writing/clearing | **Renault `16+32` SGW adapter** | Physical SGW path | Some 2020+ models still require secure gateway authentication |
| 2023+ CAN-FD vehicles | **CAN-FD VCI / vLinker FD-class adapter** | CAN-FD frames where supported | Does not open SFD2, NCD 2.0, ZenZefi, or OEM cloud locks |

## 2. MultiECUScan 6-piece color set (A1–A6)

| Piece | Color | Typical role / examples |
|---|---|---|
| **A1** | Green | K-Line ABS / EPS / Xenon |
| **A2** | Red | Legacy K-Line Airbag |
| **A3** | Yellow | FCA B-CAN 50 kbit/s body/cluster/PROXI |
| **A4** | Purple | Alfa 159 / Brera / Delta TPMS, Thesis EPB |
| **A5** | Blue | Secondary MS/BH-CAN (Giulia, Stelvio, 500X, Renegade, Tipo/Egea, Ducato MCA) |
| **A6** | Grey | Secondary HS-CAN C2-CAN (Giulia, Stelvio, 500X, Renegade, Ducato 290MCA ABS, Tonale) |

`doctor fiat`, `doctor opel`, `doctor ford`, `doctor toyota`, and `doctor renault` expose the pinout/platform-twin guidance:

- **Doblo K9 = PSA EMP2** (A3 is not the primary path).
- **Movano C = Fiat Ducato X290 + FCA `12+8` SGW**.
- **Corsa F / Astra L / Mokka B / Combo E = PSA**.
- **Transit Connect 2022+ = VW MQB + SFD**.
- **Townstar = Renault `16+32` SGW**.
- **Proace = PSA EMP2**.

Source references: [`adapter_doctor.rs`](../crates/openlaunch-core/src/adapter_doctor.rs), [`elm327.rs`](../crates/openlaunch-core/src/elm327.rs), [`j2534.rs`](../crates/openlaunch-core/src/j2534.rs), [`slcan.rs`](../crates/openlaunch-core/src/slcan.rs).

## 3. Hard proprietary/cryptographic gates (no bypass)

| Platform | Gate | Legitimate path |
|---|---|---|
| FCA/Stellantis 2018+ | `12+8` SGW | Physical SGW adapter / authorized OEM access |
| Renault/Dacia/Nissan 2019+ | `16+32` SGW | Physical SGW adapter / authorized access |
| VAG 2020+ | **SFD1** (writing/routines) | User-supplied legitimate VW token (`0x29 0x08` flow; see [`sfd.rs`](../crates/openlaunch-core/src/sfd.rs)) |
| VAG 2024+ | **SFD2** | Authorized OEM token/portal only; read paths stay read-only |
| BMW 2021+ | Secure Coding 2.0 / NCD 2.0 | BMW authorization / ENET read-only workflows |
| Mercedes 2018+ | EZS167 / ZenZefi firewall | Authorized Mercedes diagnostics |
| Hyundai/Kia 2021+ | ICU/CGW SGW, CAN-FD/DoIP | Authorized OEM access |
| All brands | `0x10 0x02` programming session | **Always blocked in every real mode** in OpenLaunch-TR |

## 4. Official OEM portals & references

These are links for legitimate subscriptions/manuals/tokens; OpenLaunch-TR never bypasses paywalls, logins, or CAPTCHAs.

| Brand | Portal |
|---|---|
| VW Group | [erWin / VW Group datahub](https://erwin.vwgroup-datahub.com/) |
| BMW | [AOS / BMW Group](https://aos.bmwgroup.com/) |
| Mercedes-Benz | [B2B Connect](https://b2bconnect.mercedes-benz.com/) |
| Renault | [ASOS](https://asos.renault.com/) |
| Fiat / Stellantis | [Fiat technical information](https://technicalinformation.fiat.com/) · [Peugeot Service Box](https://public.servicebox.peugeot.com/) |
| Ford | [Ford Service Info](https://www.fordserviceinfo.com/) |
| Hyundai | [Hyundai Service](https://service.hyundai-motor.com/) |
| Toyota/Lexus | [Toyota Tech](https://www.toyota-tech.eu/) |
| SGW authorization | [AutoAuth](https://autoauth.com/) |
| VAG SFD references | [Ross-Tech SFD wiki](https://wiki.ross-tech.com/wiki/index.php/SFD) · [VCTool SFD](https://vctool.app/sfd/) · [OBDeleven SFD2](https://obdeleven.com/what-is-sfd2-unlock) · [SFD/SFD2 notes](https://conditionsnotcorrect.com/#authentication-required--04-sfd-and-sfd2) |

## 5. Safety-first workflow

1. **Read-only first:** `--mode real` (`RealReadOnly`) allows read services and harmless sessions (`0x10 01/03`), never `0x10 02`.
2. **Clear DTCs only with backup:** `--allow-clear-dtc` writes a SHA-256 pre-clear backup.
3. **Write/control only with preflight + backup:** `--allow-write` requires live-VIN backup, `PreflightProfile` checks, and `IoControlGuard` cleanup.
4. **Import your own OEM files locally:** `python3 -B tools/byo_import.py <file-or-dir> --db <sqlite>` keeps data local/gitignored with `vehicle_verified=0` provenance.
5. **Never assume real-car validity:** validate on a bench/vehicle and promote evidence explicitly before treating any result as verified.
