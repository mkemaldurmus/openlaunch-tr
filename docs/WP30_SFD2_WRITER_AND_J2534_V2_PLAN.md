# WP30 Execution Plan — VCTool-Class `SFD2 Writer` (`sfd.rs` + ISO 14229-1 `0x29`) & Single-Box `SAE J2534-2` (`CAN-FD` + `SW-CAN` + `J1962_PINS` Multiplexer)

> **Date:** 2026-12-28
> **Base Commit:** `fecb4a2` (post-WP28 merge)
> **Reference Specs:** [MINIMUM_CABLE_AND_SGW_TOKEN_GUIDE.md](MINIMUM_CABLE_AND_SGW_TOKEN_GUIDE.md) · [WP28_HUNT_VAG_SFD.md](WP28_HUNT_VAG_SFD.md)

## Non-Negotiable Safety & Honesty Rules
1. `--mode real` (`SafetyMode::RealReadOnly`) and `POST /mcp` remain strictly read-only (`0x10 0x02` programming permanently blocked).
2. All `SFD2` write/unlock operations (`0x29 0x00..0x04`, `0x31` SFD unlock/lock, `0x2E` write) require `--allow-write` (`SafetyMode::RealWrite`) + live-VIN read-before-write SHA-256 JSON backup + KOEO preflight (`PID 0x42 >= 11.8 V`, `PID 0x0C == 0 RPM`).
3. Zero forged/cracked keys or hardcoded unverified SFD hex IDs (`vehicle_verified: false` everywhere).
4. `Cargo.toml` and `Cargo.lock` remain unchanged (`--offline --locked`, using existing `sha2` crate for SHA-256 payload binding).

---

## Track 1 (`wt-wp30-1`, branch `wp30-1-sfd2-writer-0x29`) — `SFD2 Writer` & Pluggable `SecurityUnlockProvider`

Extend `crates/openlaunch-core/src/sfd.rs`, `crates/openlaunch-core/src/uds.rs`, and `crates/openlaunch-cli/src/main.rs`:

1. **`Sfd2WriteBundle` (Payload-Bound Challenge Export — `VCTool` SFD2 Writer Architecture):**
   - Unlike SFD1 (which unlocks a module for ~90 min), SFD2 signs each exact target write operation.
   - `Sfd2WriteBundle` captures and serializes/deserializes deterministic JSON:
     - `bundle_version`: `"openlaunch-sfd2-v1"`
     - `vin` (`0x22 F190`), `ecu_part_number` (`F187`), `ecu_serial` (`F18C`), `asam_odx_id` (`F19E`), `asam_odx_version` (`F1A2`), `is_sfd2_unece` (`F19E` ends with `UNECE` or caller flag)
     - `hood_open_firewall_status` (optional ODX-resolved `IDE13754` read result)
     - `target_service` (`0x2E` WriteDataByIdentifier or `0x31` RoutineControl)
     - `target_id` (`u16` DID or RID), `previous_value_hex` (read via `0x22` before write for rollback!), `target_payload_hex`, `payload_sha256` (computed with `sha2::Sha256` over `[target_service, id_hi, id_lo, ...target_payload]`)
     - `challenge_mechanism` (`RoutineControl { challenge_rid }` or `UdsAuthentication0x29 { subfunction }`) and `ecu_challenge_hex`
     - `vehicle_verified: false`
2. **Complete ISO 14229-1:2020 Service `0x29` (`Authentication` — APCE / ACR) State Machine:**
   - Keep `0x29 0x08` (`authenticationConfiguration`) allowed in `RealReadOnly`.
   - Add structured encode/decode + `RealWrite`-gated client methods for:
     - `0x29 0x00` (`deAuthenticate`)
     - `0x29 0x01` (`verifyCertificateUnidirectional`: `comm_config`, `client_cert`, `client_challenge` -> parses `return_value`, `ecu_challenge`, `ephemeral_pub_key`)
     - `0x29 0x02` (`verifyCertificateBidirectional`)
     - `0x29 0x03` (`proofOfOwnership`: submits signed `proof_of_ownership` + optional `ephemeral_pub_key` -> verifies `0x69 0x03` `AuthenticationComplete`)
     - `0x29 0x04` (`transmitCertificate`)
3. **Pluggable `SecurityUnlockProvider` Trait (`sfd.rs`):**
   - `pub trait SecurityUnlockProvider { fn sign_bundle(&mut self, bundle: &Sfd2WriteBundle) -> Result<SignedSfdToken>; }`
   - Implement:
     - `ManualTokenFileProvider`: loads a user-obtained signed token (raw hex or JSON `{ "token_hex": "...", "payload_sha256": "..." }`), verifying `payload_sha256` matches the bundle so a token signed for payload A is NEVER accidentally sent with payload B!
     - `ExternalCommandProvider` (`--auth-cmd <program>`): pipes `Sfd2WriteBundle` JSON to stdin of a user-configured local authorized signing helper script/CLI and parses `SignedSfdToken` JSON from stdout (fail-closed on non-zero exit, timeout, or SHA-256 mismatch).
4. **End-to-End `sfd2-prepare` & `sfd2-write` CLI Workflows:**
   - `sfd2-prepare <brand> <ecu_idx> --did <hex> --data <hex> [--challenge-rid <hex> | --auth-0x29] --out <bundle.json>`
   - `sfd2-write <brand> <ecu_idx> --bundle <bundle.json> (--token-file <tok> | --auth-cmd <cmd>) [--submit-rid <hex> | --auth-0x29] --allow-write --backup-dir backups` (enforces live VIN match against bundle, KOEO preflight, mandatory pre-write backup, token submission, `0x2E` write, and post-write readback verification).
5. **Comprehensive Unit & Mock-ECU Tests:** Test SFD2 bundle generation, SHA-256 payload mismatch rejection, `0x29 0x01 -> 0x03` APCE handshake, `RealReadOnly` rejection of `0x29 0x01/0x03` and `sfd2-write`, and full `sfd2-prepare` -> `sfd2-write` round-trip.

---

## Track 2 (`wt-wp30-2`, branch `wp30-2-j2534-v2-pinmux`) — Single-Box `SAE J2534-2` Pin-Multiplexer, `CAN-FD`, `SW-CAN` & `50k B-CAN`

Extend `crates/openlaunch-core/src/j2534.rs` (and Windows FFI + cross-platform `FakeJ2534` mock tests):

1. **`PassThruIoctl` Support in `RawJ2534` & `WinJ2534`:**
   - Dynamically resolve `PassThruIoctl` in `WinJ2534` (`#[repr(C)] SConfig { parameter: u32, value: u32 }`, `SConfigList { num_of_params: u32, config_ptr: *mut SConfig }`).
   - Support standard `IOCTL` IDs: `GET_CONFIG = 0x01`, `SET_CONFIG = 0x02`, `READ_VBATT = 0x03` (reads Pin 16 battery millivolts directly from the J2534 VCI!), `FIVE_BAUD_INIT = 0x04`, `FAST_INIT = 0x05`, `CLEAR_TX_BUFFER = 0x07`, `CLEAR_RX_BUFFER = 0x08`.
2. **`SAE J2534-2` Pin-Switched Protocols, Baud Rates & `CAN-FD`:**
   - Add J2534-2 `_PS` protocol constants: `PROTOCOL_ISO9141_PS = 0x8002`, `PROTOCOL_ISO14230_PS = 0x8003`, `PROTOCOL_CAN_PS = 0x8004`, `PROTOCOL_ISO15765_PS = 0x8005`, `PROTOCOL_SW_CAN_PS = 0x8008`, `PROTOCOL_FD_CAN_PS = 0x8010`, `PROTOCOL_FD_ISO15765_PS = 0x8011`.
   - Add `SET_CONFIG` parameters: `DATA_RATE = 0x01`, `J1962_PINS = 0x0000_8001` (`(pin_hi << 8) | pin_lo`), `SW_CAN_HS_DATA_RATE = 0x0000_8010`, `SW_CAN_SPEEDCHANGE_ENABLE = 0x0000_8011`, `FD_CAN_DATA_PHASE_RATE = 0x0000_805C` (`2_000_000` / `5_000_000`), `FD_ISO15765_TX_DATA_LENGTH = 0x0000_805D` (`64`), plus `CAN_FD_BRS` / `FD_FRAME` TX flags.
   - Expand allowed baud rates in `J2534Client` to include `10_400` (K-Line), `33_333` / `83_333` (GM SW-CAN), `50_000` (Fiat B-CAN), `95_238` (Opel Astra-H/Corsa-D MS-CAN), `125_000`, `250_000`, `500_000`, `1_000_000`.
3. **Zero-Adapter `J2534BusProfile` Presets (8 Cables in 1 Box):**
   - `HsCan` (pins `6/14` `0x060E`, `500_000`)
   - `MsCan` (pins `3/11` `0x030B`, `125_000`)
   - `OpelMsCan95k` (pins `3/11` `0x030B`, `95_238`)
   - `FiatBCan50k` (pins `1/9` `0x0109`, `50_000` — replaces MES `A3 Yellow`!)
   - `FiatCanC2` (pins `12/13` `0x0C0D`, `500_000` — replaces MES `A5 Blue` / `A6 Grey`!)
   - `GmSwCan` (pin `1` `0x0100`, `SW_CAN_PS`, `33_333` — replaces SW-CAN adapter!)
   - `KLinePin(u8)` (pins `1, 3, 7, 8, 9, 12, 13, 15` -> `(pin << 8) | 0x00`, `10_400` — replaces MES `A1 Green`, `A2 Red`, `A4 Purple`!)
   - `CanFd { arb_baud: u32, data_baud: u32, pins: u16 }` (default `500k / 2M` or `500k / 5M` on `0x060E`, up to 64-byte CAN-FD frames via `J2534Transport`!).
4. **Tests:** Full unit tests on `FakeJ2534` verifying `J1962_PINS` `SET_CONFIG` routing for every preset (`FiatBCan50k`, `GmSwCan`, `OpelMsCan95k`, `KLinePin(3)` Airbag, `KLinePin(1)` ABS, `CanFd` 64-byte TX/RX, `READ_VBATT` millivolts, and invalid pin rejection).
