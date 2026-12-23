# OpenLaunch-TR (base skeleton)

Personal project: an open diagnostic alternative approaching a professional
multi-brand scan tool (reference: Launch X-431 PAD9 LINK) for Linux/Windows,
with Turkey-market brand priority.

## Decisions locked

- Platform: Linux + Windows desktop (Tauri UI later; CLI first).
- Brands: brand-pack profiles, Turkey priority order:
  Renault/Dacia, Fiat/Stellantis, Ford, VAG, Hyundai, Kia, Toyota, Opel,
  BMW, Mercedes-Benz.
- Safety: simulator mode allows full write tests
  (DTC clear, write-by-identifier, routines). Real-vehicle mode is
  read-only, enforced in core: only read services (0x19, 0x22, 0x3E).

## Base code

Dependency-free Rust (std only) so it builds/tests offline with no downloads:

- `crates/openlaunch-core` — transport trait, ISO-TP framing,
  UDS client (read-only gate), brand profiles, in-memory simulator.
- `crates/openlaunch-cli` — `openlaunch-cli` binary against the simulator.

```sh
cargo test --offline
cargo run -p openlaunch-cli -- brands
cargo run -p openlaunch-cli -- scan renault
cargo run -p openlaunch-cli -- read-vin fiat 0
cargo run -p openlaunch-cli -- read-dtc ford 1
cargo run -p openlaunch-cli -- clear-dtc renault 0            # sim: works
cargo run -p openlaunch-cli -- clear-dtc renault 0 --mode real # blocked
```

Next spikes (Faz 1): evaluate the `automotive` crate (SocketCAN/ISO-TP/DoIP)
against the simulator before adding any external dependency; SocketCAN/vcan
on the Linux dev server; ddt4all `ecu.zip` schema inspection.
