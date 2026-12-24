# OpenLaunch-TR: Universal Automotive Diagnostic Platform & Reverse Engineering Blueprint

> **Status note:** This is the original blueprint (hardware kit, reference tools, brand-by-brand notes). The living plan with what is already implemented, verified data sources, the PAD9 LINK gap table and the prioritized backlog is [`PLAN.md`](PLAN.md).

**Target Region:** Turkey & Europe (Renault/Dacia, VAG Group, Fiat/Stellantis, Ford/Mazda, BMW, Mercedes-Benz)  
**Target Platforms:** Windows, Linux, macOS, Android (Single Codebase via Rust + Tauri v2)  
**Hardware Budget:** ~€50–€65 Starter Kit (Scalable to Custom ESP32-S3 VCI)

---

## 1. Executive Summary & Core Strategy

Commercial multi-brand diagnostic tablets (such as **Launch X431**, **Autel**, or **Bosch KTS**) cost €500–€3,000+ and require €200–€400/year in recurring subscriptions. Their value does **not** come from expensive silicon—it comes from **brand-specific diagnostic command databases** (UDS DIDs, KWP2000 blocks, Routine IDs, and SecurityAccess Seed-Key algorithms).

This blueprint provides an end-to-end engineering roadmap to build a unified, cross-platform diagnostic application by:
1. **Using a ~€50–€65 Dual-Cable Starter Hardware Kit** that covers **90–95%** of vehicles on Turkish/European roads.
2. **Aggregating Open-Source Diagnostic Engines & Databases** (`ddt4all`, `Caruspex`, `ediabaslib`, `odxtools`, `opendbc`).
3. **Reverse Engineering Closed/Commercial Tools** (`FORScan`, `MultiECUScan`, `AlfaOBD`, `VCDS`, `ISTA+`, `Xentry`) by sniffing serial/COM and CAN traffic to extract proprietary service routines (DPF regens, injector coding, proxy alignment, service resets).

---

## 2. Finalized Hardware Architecture (~€50–€65 Starter Kit)

### 2.1 Phase 1: Immediate Development Hardware (Buy Now)
Instead of spending €450+ on a Scanmatik 3 or Launch VCI up front, start with two proven, low-cost adapters:

| Adapter | Chipset / Specs | Price | Supported Vehicles & Protocols |
| :--- | :--- | :--- | :--- |
| **Vgate vLinker FS USB** *(or OBDLink EX)* | Genuine **STN2120** processor, automatic electronic HS-CAN (Pin 6-14) & MS-CAN (Pin 3-11) switching, up to 4KB UDS frames, USB (PC + Android OTG) | ~€35–€45 | **2008+ Vehicles (~90% coverage):** Renault/Dacia, VW/Audi/Seat/Skoda, Fiat (Egea/Tipo, Doblo, Fiorino), Ford/Mazda, Mercedes-Benz (2008+), BMW E-Series |
| **VAG KKL 409.1 (4-Way Switch)** | Genuine **FTDI FT232RL** USB-to-Serial + physical 4-position DIP switch (Pin 7 Engine, Pin 3 Airbag, Pin 1/9 ABS/EPS) | ~€12–€18 | **2000–2008 Legacy Vehicles:** Fiat (Punto, Linea, Palio, Doblo, Stilo), VAG (Golf 4/5, Passat B5/B6, Polo, Octavia) over KWP1281 & KWP2000 |

### 2.2 Optional Low-Cost Add-ons (To Reach ~98% Coverage)
* **BMW ENET Cable (~€10):** Passive OBD-to-RJ45 Ethernet cable for **BMW F-Series & G-Series (2012+)** over DoIP/ENET.
* **Renault Pin 12/13 Crossover Adapter (~€5):** Swaps Pin 6/14 to Pin 12/13 to access Renault MediaNav / R-Link multimedia modules.
* **FCA SGW Bypass Cable (~€15):** Required on 2018+ Fiat/Jeep/Alfa Romeo vehicles (facelift Egea/Tipo) to bypass the Security Gateway module for clearing DTCs and writing configurations.

### 2.3 Phase 2: Future Custom Hardware (DIY Universal VCI — ~€25 BOM)
Once the software core is mature, build a single wireless/USB VCI based on **OpenDIAG** (`maximus64/opendiag-hardware`) to eliminate cable swapping:
* **MCU:** `ESP32-S3` (Dual-core, native USB-OTG, BLE 5.0, Wi-Fi).
* **Transceivers:** 2x `TJA1051` (HS-CAN & MS-CAN / CAN-FD) + 2x `L9637D` (Dual K-Line).
* **Pin Matrix:** `CD4051` / solid-state analog switch matrix to route CAN/K-Line signals across OBD pins 1, 3, 6, 7, 8, 9, 11, 12, 13, 14 via software commands.

---

## 3. Reference Software & Reverse Engineering Targets (Brand-by-Brand)

Whether open-source or closed-source, every brand has a dedicated tool whose protocol traffic and database files can be integrated or sniffed:

| Brand Group | Open-Source Repositories (Code & DB) | Closed/Freeware Tools (For Traffic Sniffing & RE) | Key File Formats & Protocols |
| :--- | :--- | :--- | :--- |
| **Renault / Dacia** | `cedricp/ddt4all`, `pyren` (`pyren3`), `ECU Tweaker` (Android) | Renault CAN Clip | `ecu.zip` (XML/JSON ECU definitions, DIDs, Seed-Key algos), UDS, KWP2000 |
| **VW / Audi / Seat / Skoda** | `SenseiIssei/Caruspex`, `baconwaifu/PyVCDS`, `ugtuner05-sys/OPEN-Vag`, `Leproide/Bosch-MK60EC1-long-coding-builder` | **VCDS** (Ross-Tech), **OBDeleven**, **ODIS** | `.rod` / `.odx` / `.clb` label files, UDS, VW TP 2.0, KWP1281, KWP2000 |
| **Fiat / Stellantis** | `psa-diagbox/diagbox-ecu-programming` (PSA/Opel), `commaai/opendbc` | **MultiECUScan** (Windows), **AlfaOBD** (Android/Windows) | UDS, KWP2000, Proxy Alignment byte masks, DPF/Oil reset routines |
| **Ford / Mazda** | `trepidity/obd2-core` | **FORScan** (Free license, native `vLinker FS` support) | HS-CAN + MS-CAN switching, As-Built hex blocks, UDS |
| **BMW & MINI** | `uholeschak/ediabaslib`, `radelbro/BimmerDis`, `Expos-AI/Klemme15`, `TheOnlyLoki/bimmerscope` | **ISTA+**, **INPA**, **Tool32**, **E-Sys** | `.prg` (EDIABAS BEST/2 bytecode), D-CAN, ENET (DoIP) |
| **Mercedes-Benz** | `xentry-diagnosis/xentry-vehicle-diagnostics`, `rnd-ash/openStar`, `mercedes-benz/odxtools` | **Xentry**, **DAS**, **Vediamo**, **DTS Monaco** | `.cbf`, `.smr-d`, `.odx-d` (ISO 22901), UDS, KWP2000 |

---

## 4. How to Reverse Engineer Any Diagnostic Tool (Step-by-Step)

When a specific function (e.g., Fiat Egea DPF regeneration or Ford injector coding) is missing from open-source databases, capture it from **FORScan**, **MultiECUScan**, or **VCDS** using your `vLinker FS` cable:

### Method A: Software Serial/COM Port Sniffing (No Extra Hardware Needed)
Because `vLinker FS` communicates over a virtual COM/TTY serial port using ASCII AT/ST commands (`ATSH`, `ATSP`, `STPX`, `0x22...`, `0x31...`):
1. **Windows:** Install **IO Ninja** (Serial Tap / Device Monitor), **Free Device Monitoring Studio**, or **com0com + hub4com** to sit as a transparent proxy between `FORScan`/`MultiECUScan` and `COMx`.
2. **Linux:** Use `interceptty` (`interceptty -s 'ispeed 115200 ospeed 115200' /dev/ttyUSB0 /tmp/vlinker_proxy`) and point the diagnostic tool to `/tmp/vlinker_proxy`.
3. **Capture & Replay:** Perform the single action in the commercial software (e.g., *"Reset Oil Service"*). Export the exact hex sequence sent (`TX`) and received (`RX`), then store it as a JSON macro in your own app.

### Method B: Hardware OBD-II Y-Splitter Sniffing
1. Use a **€8 OBD-II 1-to-2 Y-Splitter cable**.
2. Plug the commercial scanner (e.g., Launch, VCDS, or MultiECUScan) into Port A.
3. Plug your `vLinker FS` (in monitor mode `ATMA` / `STM`) or a €15 `CANable` (`candump can0`) into Port B.
4. Record the raw CAN arbitration IDs and ISO-TP payloads while executing diagnostic routines on a vehicle.

### Method C: Automated UDS Discovery
Use **TUMFTM's Automated UDS Reverse Engineering Pipeline** (`TUMFTM/Holistic-Approach-for-Automated-Reverse-Engineering-of-Unified-Diagnostics-Service-Data`) to automatically sweep ECU addresses (`0x700`–`0x7FF`), enumerate valid UDS sessions (`0x10`), and scan readable DIDs (`0x22 0x0000`–`0xFFFF`).

---

## 5. Local Development & Emulator Setup (Start Today Without a Car)

Before your cables arrive, set up a complete virtual vehicle lab on your local machine:

### 5.1 Virtual Serial & UDS Multi-ECU Lab (Windows & Linux)
1. **ELM327 / STN & Multi-ECU Emulator (`Ircama/ELM327-emulator`):**
   * Install via `pip install ELM327-emulator`.
   * Emulates STN/ELM327 AT commands, multi-ECU addressing, ISO-TP flow control, UDS (`ISO 14229`), and DTC injection/clearing over virtual serial ports (`com0com` on Windows, `/dev/pts/X` on Linux) or TCP (`127.0.0.1:35000`).
2. **Pure UDS & SecurityAccess Lab (`Xaloqi/xaloqi-testlab-core`):**
   * Run `xaloqi-sim --demo` to test `0x10` (Session Control), `0x22` (ReadDataByIdentifier / VIN), `0x27` (Seed & Key SecurityAccess), and `0x19` (ReadDTCInformation).
3. **Linux SocketCAN Multi-Module Simulator (`Honinb0n/uds-server-simulator`):**
   * Create virtual CAN bus:
     ```bash
     sudo modprobe vcan
     sudo ip link add dev vcan0 type vcan
     sudo ip link set up vcan0
     ```
   * Simulates Gateway (GW), ABS/ESP, TPMS, and Cluster modules simultaneously from a single `config.json`.
4. **GUI Traffic & DBC Simulators:**
   * **Windows:** `TDahlmann/canpp` (CAN++ — loads `.dbc` and `.pdx` files on a virtual bus).
   * **Linux/Windows:** `GENIVI/CANdevStudio` and `Schildkroet/CANgaroo`.

---

## 6. Software Architecture (Rust + Tauri v2 + TypeScript)

```text
openlaunch-tr/
├── src-tauri/                  # Rust Core (High-speed deterministic timing)
│   ├── src/
│   │   ├── hal/                # Hardware Abstraction Layer (Trait: DiagnosticAdapter)
│   │   │   ├── stn_serial.rs   # Vgate vLinker FS / OBDLink EX (AT + ST commands)
│   │   │   ├── kkl_ftdi.rs     # FT232RL K-Line (5-baud init, KWP1281, KWP2000)
│   │   │   ├── j2534.rs        # Optional J2534 PassThru dynamic library loader
│   │   │   └── mock_emu.rs     # Local emulator / TCP connector for offline testing
│   │   ├── protocols/          # Transport & Diagnostic Protocols
│   │   │   ├── isotp.rs        # ISO 15765-2 multi-frame segmentation & Flow Control
│   │   │   ├── uds.rs          # ISO 14229 services (0x10, 0x11, 0x14, 0x19, 0x22, 0x27, 0x2E, 0x31)
│   │   │   ├── kwp2000.rs      # ISO 14230 legacy support
│   │   │   └── kwp1281.rs      # Legacy VAG block protocol
│   │   ├── parsers/            # Brand Database Importers
│   │   │   ├── ddt4all.rs      # Parses Renault/Dacia ecu.zip JSON/XML definitions
│   │   │   ├── odx.rs          # Parses VAG/Mercedes ODX-D diagnostic files
│   │   │   └── macro_runner.rs # Executes sniffed JSON TX/RX service routines (Ford/Fiat)
│   │   └── db/                 # Local SQLite (VIN prefixes, DTC descriptions, captured macros)
└── src/                        # React + TypeScript + Tailwind UI (PC + Android Tablet)
    ├── components/
    │   ├── AutoScan.tsx        # Full vehicle topology scan (Launch-style module tree)
    │   ├── LiveDataGraph.tsx   # Real-time PID & DID graphing
    │   ├── ServiceFunctions.tsx# One-click DPF regen, Oil Reset, EPB retract, Injector coding
    │   └── RawSniffer.tsx      # Built-in UDS terminal & serial traffic logger
```

---

## 7. Immediate Local Implementation Checklist (Day 1 to Week 8)

* [ ] **Step 1 (Today - Local Setup):** Initialize a **Tauri v2 (Rust + React/TypeScript)** workspace and start `ELM327-emulator` locally on a virtual COM/PTY port.
* [ ] **Step 2 (Week 1 - HAL & UDS Core):** Implement the `DiagnosticAdapter` trait in Rust (`serialport` crate), connect to the emulator, and execute `0x10 0x03` (Extended Session), `0x22 0xF1 0x90` (Read VIN), and `0x19 0x02` (Read DTCs).
* [ ] **Step 3 (Week 2 - Auto-Scan Topology):** Build the Launch-style module scanner that sweeps standard CAN functional/physical IDs (`0x7E0`–`0x7EF`, `0x700`–`0x77F`) and lists all active ECUs in the vehicle.
* [ ] **Step 4 (Week 3 - Renault/Dacia Integration):** Write a Python/Rust converter to ingest `ddt4all`'s `ecu.zip` database into local SQLite, unlocking instant parameter reading and coding for Renault & Dacia.
* [ ] **Step 5 (Week 4 - Real Hardware Test):** Connect the **Vgate vLinker FS USB** to a real vehicle, verify HS-CAN / MS-CAN switching (`STP33` / `STP53` ST commands), and test Auto-Scan.
* [ ] **Step 6 (Weeks 5–6 - Sniffing & Service Routines):** Use serial port sniffing with **FORScan** (Ford) and **MultiECUScan** (Fiat) to record and import top 10 workshop service routines (Oil Reset, DPF Regen, Battery Registration, Steering Angle Calibration).
* [ ] **Step 7 (Weeks 7–8 - Legacy K-Line & Android Build):** Add `KWP1281`/`KWP2000` support for the **FT232RL KKL** cable and compile the Tauri v2 frontend as an **Android APK** for workshop tablet use.
