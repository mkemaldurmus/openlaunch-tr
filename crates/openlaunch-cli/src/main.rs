use openlaunch_core::actuation::{self as actuation, run_actuation};
use openlaunch_core::adapter_doctor::{
    cable_guide, detect_security_gate, doctor_report_json, probe_adapter_default_clock,
    probe_gate_uds, StreamProbeLink,
};
use openlaunch_core::auto_detect::{auto_detect_vin, AutoPhase, AutoTransport};
use openlaunch_core::backup_guard::{self, BackupMeta, BackupRecord};
use openlaunch_core::clear_backup::{write_clear_backup, DtcClearEntry};
use openlaunch_core::brands::{by_id, BrandProfile, EcuProfile, BRANDS};
use openlaunch_core::ddt4all::{Ddt4allDb, Ddt4allProject};
use openlaunch_core::doip::DoipTransport;
use openlaunch_core::dtc::{
    describe, describe_or_generic, describe_or_generic_tr, describe_tr, describe_tr_enriched,
    failure_type_name, failure_type_name_tr,
};
use openlaunch_core::elm327::{CanBus, Elm327Stream, Elm327Transport};
use openlaunch_core::functions::{self as functions, FunctionAction};
use openlaunch_core::health::{
    build_health_report_full_with_dtc_sources, build_topology_health_report, dtc_record_json,
    render_html_report, render_topology_html_report,
};
use openlaunch_core::imported_ids::{self, IdOverrides, ResolvedIds};
use openlaunch_core::json::{self, Json};
use openlaunch_core::macro_runner::{run_macro, Macro, MacroRun};
use openlaunch_core::obd::{
    decode_pid, pid_meta, snapshot_entries, ObdClient, PidReading,
};
use openlaunch_core::oem::{OemCatalog, OemGroup, OemProject, OemSearchKind};
use openlaunch_core::serial;
use openlaunch_core::session_log::{
    default_session_dir, list_sessions, read_session_frames, LoggingTransport,
    SessionFrame, SessionLogPaths,
};
use openlaunch_core::signals::{self as signals, BitSignalDef, SignalDef};
use std::path::{Path, PathBuf};
use openlaunch_core::unified_db::{DataFreshness, EcuTopologyRow, LiveDidRow, SearchHit, UnifiedDb};
use openlaunch_core::sim::{
    routine_name, routine_status_name, sim_key_for_seed, MockTransport, SESSION_EXTENDED,
};
use openlaunch_core::tp20::{
    self, TesterCanIds, TesterSession, Tp20CanFrame, Tp20Link,
};
#[cfg(target_os = "linux")]
use openlaunch_core::socketcan::SocketCanTransport;
use openlaunch_core::transport::{Error, Frame, Result, SafetyMode, Transport};
use openlaunch_core::vin::{brand_for_manufacturer, decode_vin, identify_vehicle};
use openlaunch_core::uds::{autoscan, scan_dids, sweep, UdsClient, STANDARD_SWEEP_RANGES};

/// Version banner printed by `--version` / `-V`.
fn version_string() -> String {
    format!("openlaunch-cli {}", env!("CARGO_PKG_VERSION"))
}

const USAGE: &str = "usage: openlaunch-cli <command> [args] [--mode sim|real] [--allow-clear-dtc] [--allow-write] [--elm addr | --can iface | --slcan port | --kline port]\n\
commands:\n\
  brands\n\
  status                                             read-only env/data/db/ports self-check JSON (alias: selfcheck)\n\
  sessions [list|show <stem|file>|replay <stem|file> [limit]]  inspect recorded session logs (read-only)\n\
  repl                                               interactive terminal (stdin lines as commands; exit/quit to leave)\n\
  web [host:port]                                    HTTP GUI server + read-only MCP at POST /mcp (default 127.0.0.1:8080)\n\
  decode-vin <vin>                                   decode a VIN and match its brand pack (WMI)\n\
  auto                                               brand-less Auto-VIN: 11-bit/29-bit 500k -> 250k/K-Line, unified WMI+VDS+brand/ECUs\n\
  identify <brand>                                   sweep ECUs, read VIN, auto-match brand profile (+ ecu file with --ecu-dir)\n\
  ecu-index <dir> [out.json]                         scan a ddt4all data dir into a part-number index\n\
  kwp-start <brand>                                  KWP2000 StartCommunication (0x10) via kwp-sim\n\
  kwp-dtc <brand>                                    KWP2000 read DTCs (0x18) via kwp-sim\n\
  kwp-live <brand> <local_id_hex>                    KWP2000 live data (0x21) via kwp-sim\n\
  kwp-clear <brand>                                  KWP2000 clear DTCs (0x14; real needs --allow-clear-dtc + JSON backup)\n\
  kwp1281-ident <brand>                              KWP1281 identify (legacy VAG KKL, simulator link)\n\
  kwp1281-dtc <brand>                                KWP1281 read fault codes (0x07)\n\
  kwp1281-live <brand> <group>                       KWP1281 group read (0x29) with sensor decode\n\
  kwp1281-clear <brand>                              KWP1281 delete fault codes (0x05; real needs --allow-clear-dtc + JSON backup)\n\
  tp20-ident [dest]                                  read-only KWP2000 identification over VW TP2.0 (requires --tp20; sim or --can/--slcan)\n\
  tp20-dtc [dest]                                    read-only KWP2000 DTCs over VW TP2.0 (requires --tp20; sim or --can/--slcan)\n\
  correlate <ref_log> <candidate_log> [min_abs_r]    Pearson-correlate readings series across two live logs (default 0.8)\n\
  obd-eval <expr> [bytes_hex]                        evaluate a Torque-style OBD equation (A B C D from up to 4 bytes)\n\
  pid-csv <file|dir> [filter]                        parse Torque/Caruspex PID CSV files (filter substring; eval: pid-csv <file> eval <short_name|name> <bytes_hex>)\n\
  dbc <file.dbc> [message] [payload_hex]             summarize a DBC file or decode one CAN payload read-only\n\
  seedkeys                                           list SecurityAccess seed-key algorithms (UnlockECU ports)\n\
  seedkey <algo> <seed_hex> [param_hex]              derive a SecurityAccess key from a seed\n\
  health <brand> [out.json]                          read-only full vehicle health report\n\
  raw <brand> <ecu_index> <hex_payload>              raw UDS request via ISO-TP (mode-gated)\n\
  obd-raw <brand> <hex_payload>                      raw OBD-II request via functional 0x7DF\n\
  functions <brand>                                  guided service functions offered for brand\n\
  function <brand> <function_id> [run|start|stop|status] [ecu_index]  run guided function\n\
  actuators <brand>                                  actuation tests (bi-directional controls)\n\
  actuate <brand> <actuator_id> <on|off|0..100|release|reset|freeze> [ecu_index]\n\
  io-control <brand> <ecu_index> <did_hex> <return|reset|freeze|adjust> [state_hex]\n\
  ecu-reset <brand> <ecu_index> [hard|key-off-on|soft]\n\
  control-dtc <brand> <ecu_index> <on|off>           ControlDTCSetting (0x85)\n\
  dtc-info <brand> <ecu_index> [status_mask_hex]     DTC count + supported DTC list\n\
  dtc-code <code>                                    builtin EN/TR DTC description lookup (e.g. P0313)\n\
  dtc-detail <brand> <ecu_index> <dtc_code>          snapshot + extended data records\n\
  scan <brand>\n\
  sweep <brand>\n\
  session <brand> <ecu_index> <session_hex>          (e.g. 03 extended)\n\
  read-vin <brand> <ecu_index>\n\
  read-did <brand> <ecu_index> <did_hex>\n\
  write-did <brand> <ecu_index> <did_hex> <hex_data> (sim or --allow-write: backup guard + voltage/RPM preflight)\n\
  routine <brand> <ecu_index> <start|stop|results> <routine_id_hex>\n\
  read-dtc <brand> <ecu_index>\n\
  clear-dtc <brand> <ecu_index>                       UDS 0x14 clear (real needs --allow-clear-dtc + JSON backup)\n\
  did-scan <brand> <ecu_index> <start_hex> <end_hex> (0x22 read-class DID discovery)\n\
  signals                                          live-data signal catalog (DID + scale/offset)\n\
  live <brand> <ecu_index> [did_csv|all] [samples] batch-read live signals (0x22 multi-DID)\n\
  obd-pids <brand>                                   supported OBD-II Mode 01 PIDs\n\
  obd-status <brand>                                 MIL, DTC count and readiness monitors\n\
  obd-read <brand> <pid_hex>                         read/decode one OBD-II PID\n\
  obd-live <brand> <pid_hex,pid_hex,...> [samples]   sample PIDs (default 1; --interval-ms)\n\
  obd-log <brand> <pid_hex,...> <samples> <out.jsonl> log live PID samples as JSON Lines\n\
  obd-dtc <brand> [stored|pending|permanent|all]     generic OBD-II DTCs + descriptions\n\
  obd-mode06 <brand>                                 Mode $06 monitor test results (all supported tests)\n\
  battery-test <brand> [samples_per_stage]           4-step battery/alternator test via PID 0x42 (--interval-ms between stages)\n\
  obd-clear-dtc <brand>                              OBD Mode 04 (real needs --allow-clear-dtc + JSON backup)\n\
  obd-freeze <brand>                                 Mode 02 freeze-frame DTC + PIDs\n\
  obd-info <brand>                                   Mode 09 VIN, calibration IDs, CVN, ECU name\n\
  doip-info <brand>                                DoIP discovery: announcement, entity status, alive check (--doip required)\n\
  macro <brand> <macro.json> [ecu_index]             run a recorded TX/RX JSON macro (exit 2 if failed)\n\
  ddt4all-ecu <ecu.xml>                              parse one ddt4all ECU XML file (meta/data/requests)\n\
  live-file <ecu.json|xml> <brand> <ecu_index> [request] [samples]  live signals from an imported ECU file\n\
  run-file <ecu.json|xml> <brand> <ecu_index> <request>  run one imported request, decode the response\n\
  service-catalog <ecu.json|xml|odx-d>               list RoutineControl requests in an imported ECU file (ddt4all or ODX)\n\
  function-file <ecu.json|xml> <brand> <ecu_index> <request> [start|stop|results|template]  run imported routine guided\n\
  obdb <file.json>                                   parse an OBDb signalset (commands/signals summary)\n\
  live-obdb <file.json> <brand> <ecu_index> [signal_csv] [samples]  live-read OBDb signals via batch 0x22\n\
  live-db <brand> <query_or_did> [samples]           read-only DB-driven DID/PID read (0x22 UDS / 0x21 KWP) + formula decode\n\
  ddt4all-list <projects.json> [filter]\n\
  ddt4all-ecus <projects.json> <project_code|name>\n\
flags:\n\
  --mode sim|real        sim = full write tests, real = RealReadOnly (0x10 01/03 sessions allowed, 0x10 02 blocked)\n\
  --allow-clear-dtc      RealClearDtc: only DTC clear allowed (0x14/04/KWP1281 05) + mandatory pre-clear JSON backup\n\
  --allow-write          RealWrite: explicit writes + backup guard + >=11.8 V and 0 RPM (KOEO) preflight\n\
  --session-dir <dir>    real-session black box dir for <date>_<vin>.jsonl/.candump (default: $OPENLAUNCH_SESSION_DIR or per-user data dir; legacy ./sessions read fallback)\n\
  --no-session-log       disable automatic real-session logging (tests/diagnostics only)\n\
  --elm host:port        ELM327/STN ASCII over TCP (e.g. openlaunch-sim)\n\
  --elm /dev/ttyUSB0     ELM327/STN serial port (Unix; append @baud to override 115200)\n\
  --kline <port>         K-Line serial port for kwp-* / kwp1281-* commands (10400 baud real adapter)\n\
  --baud <n>             default serial baud rate (115200)\n\
  --request-id <hex>     override CAN request id for imported definitions/live (<= 0x1FFFFFFF)\n\
  --response-id <hex>    override CAN response id (pair with --request-id; a different request id never reuses the definition response id; without --response-id the standard +8 heuristic applies, so pass both for nonstandard pairs)\n\
  --ecu-tx <hex>         override request CAN id for live-db (<= 0x1FFFFFFF; default from ECU topology)\n\
  --ecu-rx <hex>         override response CAN id for live-db (requires --ecu-tx)\n\
  --ecu <name>           select brand-pack ECU by name for imported/live/health reads\n\
  --ecu-index <n>        select brand-pack ECU by decimal index (wins over --ecu and positional)\n\
  --bus hs|ms|auto       select HS-CAN (default), Ford MS-CAN, or auto dual-bus health scan (ELM only)\n\
  --can <iface>          Linux SocketCAN raw transport (e.g. can0 or virtual vcan0)\n\
  --slcan <port>         Lawicel/SLCAN ASCII CAN over serial (CANable/USBtin/CANTact; default 500 kbit/s; Windows COM or Linux/macOS device/PTY)\n\
  --slcan-bitrate <125|250|500>  SLCAN CAN bitrate in kbit/s (default 500 -> Lawicel S6; 125 -> S4, 250 -> S5)\n\
  --tp20                 enable read-only VW TP2.0 (tp20-ident/tp20-dtc; sim by default, or --can/--slcan for real CAN)\n\
  --keepalive            silent UDS TesterPresent (0x3E 0x80) after >=2000 ms idle in extended session\n\
  --doip host:port       ISO 13400 DoIP over TCP (e.g. openlaunch-doip-sim)\n\
  --j2534 <dll>          SAE J2534 Pass-Thru DLL over CAN (Windows only)\n\
  --fd                   CAN FD ISO-TP framing (SocketCAN FD interfaces)\n\
  --seedkey <algo[:hex]> seed-key algorithm for guided SecurityAccess (see: seedkeys)\n\
  --html <path>          also write a printable HTML health report to path (with health)\n\
  --obdex <path|dir>     OBDex enriched DTC database (file or directory) for read-dtc/obdex\n\
  --dtc-table <file>     brand/family DTC table JSON for the 3-tier resolver (read-dtc/dtc-info/kwp-dtc)\n\
  --auto9 <path|dir>     Automotive-9 DTC dicts for resolver/dtc-code (dir merges sibling local brand dtc dirs)\n\
  --oem-dir <dir>        ddt4all OEM data root for brands/identify/health (projects.json + ecu-json/)\n\
  --oem-cache <file>     OEM index cache path (default <dir>/.oem-index.cache.json)\n\
  --no-oem-cache         never write the OEM index cache (still reads an existing cache)\n\
  --brand <brand>        brand filter for search (e.g. volkswagen, bmw, fiat)\n\
  --kind <kind>          oem-search scope: all|vehicle|ecu|request|data (default all); search kind: dtc|did|ecu|coding|can|manual\n\
  --limit <n>            result limit for oem-search/search (default 20 / 10)\n\
  automotive9 <dir|file> [code [manufacturer]]       summarize or look up Automotive-9 DTC dictionaries\n\
  oem-stats <dir>                                    summarize a ddt4all OEM data root (projects/ECUs/requests/groups)\n\
  oem-search <dir> <query> [--kind all|vehicle|ecu|request|data] [--project code] [--limit N]  search OEM catalog + ECU content\n\
  oem-vehicle <dir> <code|name> [max_functions]      OEM vehicle detail: ECUs, linked ECU files, guided OEM routines\n\
  oem-renault <oem_dir> [all|model_id|code] [renault_data_dir]  Renault/Dacia Tier A catalog + simulator verification (+ external data summary)\n\
  oem-renault <oem_dir> dtc <code> [canze_dir]       CanZE EV DTC lookup (Renault Zoe/Twingo/Twizy)\n\
  oem-renault <oem_dir> obdb [renault_data_dir] [filter]  OBDb model signalsets (nested signalsets/v3 + legacy default.json)\n\
  oem-vag <vag_dir> [dtc <code> [auto9_dir] | obdb [filter] | ross-tech [filter] [limit] | community [filter] [limit] | flash [filter]]  VW Group catalog + VCDS/OBDb/Ross-Tech/VW-Flash scan (+ Automotive-9 VW DTC lookup)\n\
  oem-ford <ford_dir> [dtc <code> [auto9_dir] | cyanlabs [filter] [limit] | libretuner [filter] [limit]]  Ford/Mazda catalog + DBC/OBDb/Caruspex/DTC/CyanLabs AsBuilt/LibreTuner Mazda scan (+ Automotive-9 Ford DTC lookup)\n\
  oem-stellantis <dir> [dtc <code> [auto9_dir] | psa-ecu | pacifica [filter] | ecmp [filter] | obdb [filter] | config-messer [filter] | arduino [filter] [limit] | multiecuscan [filter] [limit]]  Fiat/Stellantis catalog + OBDb/Messer/Arduino PSA/MultiECUScan/Pacifica/e-CMP/PSA-ECU scan (+ Automotive-9 DTC lookup)\n\
  oem-gm <gm_dir> [dtc <code> [auto9_dir]]          GM/Opel catalog + DBC/OBDb/Caruspex/DTC scan (+ Automotive-9 GM DTC lookup)\n\
  oem-hyundai <dir> [dtc <code> [auto9_dir]]        Hyundai/Kia/Genesis catalog + DBC/OBDb/Caruspex/DTC scan (+ Automotive-9 lookup when dictionary exists)\n\
  oem-toyota <dir> [dtc <code> [auto9_dir]]         Toyota/Lexus/Daihatsu catalog + DBC/OBDb/Caruspex/DTC scan (+ Automotive-9 lookup when dictionary exists)\n\
  oem-mercedes <oem_dir> [all|model_id|code] [mercedes_dir]  Mercedes/Smart/Maybach catalog + ddt4all coverage/sim verification + external scan (dtc <code> [auto9_dir] too)\n\
  oem-bmw <dir> [dtc <code> [auto9_dir] | bimmer [filter] [limit]]  BMW/MINI/Rolls-Royce catalog + DBC/OBDb/Caruspex/DTC/BimmerJson scan (+ Automotive-9 BMW DTC lookup)\n\
  oem-honda <dir> [dtc <code> [auto9_dir]]            Honda/Acura catalog + DBC/OBDb/Caruspex/DTC scan (+ Automotive-9 Honda DTC lookup)\n\
  oem-mitsubishi <dir> [dtc <code> [auto9_dir]]       Mitsubishi catalog + DBC/OBDb/Caruspex/DTC scan (+ Automotive-9 Mitsubishi DTC lookup)\n\
  oem-nissan <oem_dir> [all|model_id|code] [nissan_dir]  Nissan/Infiniti/Datsun catalog + 22 ddt4all coverage/sim verification + external scan (dtc <code> [auto9_dir] too)\n\
  oem-lada <oem_dir> [all|model_id|code] [lada_dir]      Lada/VAZ catalog + 5 ddt4all coverage/sim verification + external scan (dtc <code> [auto9_dir] too)\n\
  oem-global <dir> [dtc <code> [auto9_dir] | opendbc [filter] [limit]]  Global brands catalog + DBC/OBDb/Caruspex/DTC/opendbc-car fingerprint+DID scan (+ forward-compatible DTC lookup)\n\
  oem-rising <dir> [dtc <code> [auto9_dir]]           Rising brands (BYD/MG/Chery/Geely/GWM/Hongqi/Rivian) catalog + DBC/OBDb/Caruspex/DTC scan (+ forward-compatible DTC lookup)\n\
  oem-ev <dir> [dtc <code> [auto9_dir] | ovms [filter] [limit] | iternio [filter] [limit]]  EV special catalog + DBC/OBDb/PID/battery-signal/DTC/OVMS poll tables/Iternio profiles scan (+ Automotive-9 Nissan DTC)\n\
  delphi <catalog_dir> summary | brand <key> | dtc <key> | wmi <code> | search-did <q> [limit]  Delphi-OBD catalogs/VIN-WMI/provenance (verified:false preserved)\n\
  dtc-bulk <data_global_dir> summary | lookup <code> [brand] | search <q> [limit] | bmw-numbers [code]  bulk DTC index (lucasveneno/caruspex/wal33d) + BMW six-hex catalog\n\
  caruspex <data_root> summary | search <q> [limit] | family <family> | addr <req> <resp>  Caruspex ECU CSV catalog (family/kind/CAN ids, read-only)\n\
  caruspex-tools <data_root> summary | lookup <family> <code> | search <q> [limit]  Caruspex scopes/unconfirmed/variants CSV tables\n\
  psa-re <root> summary | platform <name> | node <name> | model <name> | part <part>  PSA-RE generated ECU metadata catalog (Apache-2.0)\n\
  psa-re-diag <root> summary | lookup <category> <code> | search <q> [limit]  PSA-RE DID/LID/routine/ioctl catalog (Apache-2.0)\n\
  psa-re-buses <root> summary | id <hex> [platform] | name <q> | signal <q> [limit] | node <name> [platform] | car <q>  PSA-RE bus frames/topology catalog (Apache-2.0)\n\
  subaru-dit <root> summary | profile <q> | param <q> [limit] | pid <hex> | dtc <code> | dbc <q> [limit] | signal <q> [limit]  Subaru DIT logger/DBC corpus (GPL-3.0, read-only)\n\
  wican <profiles_json> summary | search <q> [limit] | eval <profile> <expr> <hex_bytes>  WiCAN vehicle profiles + expression evaluator\n\
  pypsadiag <dir> summary | dtc [filter] [limit] | ecus [filter] [limit] | tr-search <q> [limit] | metadata [filter] [limit]  PyPSADiag DTC/ECU JSON + TR translations + metadata failure/family/supplier\n\
  bmw-extra <data_dir> bimmercode <code_or_query> [limit] | ms4x [filter] [limit] | mb-w203 [filter] [limit]  BMW BimmerCode DTCs + MS4x CAN + Mercedes W203/W204\n\
  renault-wp9 <data_renault_dir> spring [filter] [limit] | k9k [filter] [limit] | r5 [filter] [limit] | df <code>  Renault/Dacia Spring CanZE+, K9K, R5 E-Tech PIDs + DF/P map\n\
  community-sheets <data_dir> gmlan [filter] | fiesta [filter] | nissan [filter] | pids <brand> [filter]  GMLAN/Ford/Nissan sheets + Elantra/GR Yaris/VW PID loaders\n\
  fiat-tr <dir> summary | pids [filter] | proxi [byte] | ducato | marelli [filter]  Fiat TR 29-bit UDS PIDs/PROXI bytes/Ducato CAN/Marelli catalog (vehicle_verified:false)\n\
  seedkey-db <dir> summary | lookup <ecu> | psa-keys [filter] | beemuu [filter]  UnlockECU db + PSA keys + Beemuu BMW signal/DTC reference index\n\
  manuals-kb <dir> summary | edc16 [code] | pq25 [filter] | reports [filter] | ssp [filter] | turkey-public [filter]  Fiat EDC16C39 / VAG PQ25 coding / diag reports / SSP / public TR manuals KB\n\
  mqb-extra <dir> summary | mdf [filter] [limit] | j533 [code]  VAG MQB MDF_VW XML + J533 DTC catalog + KW1281 reference inventory\n\
  unified <sqlite_path> stats | search <q> [limit] | dtc <code> [brand] | vehicle <brand> | proxi [byte] | routines [brand] | seedkey <ecu> | wmi <vin>  read-only unified SQLite/FTS5 queries\n\
  search <query> [--brand <brand>] [--kind <dtc|did|ecu|coding|can|manual>] [--limit N]  WP18-B single-source unified search (all local corpora)\n\
  topology <brand>                                   read-only DB ECU topology (tx/rx/addressing, vehicle_verified:false)\n\
  data-status                                        WP18-B dataset_ledger reconciliation + 2 ms stale-data freshness check\n\
  data-sync [--strict]                               run python3 tools/sync_data.py to rebuild unified SQLite + dataset_ledger\n\
  byo-import <file|dir> [--db <path>] [--selftest]   index local user-supplied .odx/.pdx/.cbf/.ddb/.lbl into unified SQLite (vehicle_verified:false)\n\
  verify-session <session.jsonl>                     read-only ISO-TP/UDS evidence replay + unified SQLite DID/DTC lookup\n\
  ports                                              list detected serial/USB diagnostic ports with VID/PID\n\
  doctor [brand]                                     probe adapter class + SGW/SFD gate + Turkish cable guide\n\
  rollback <backup.json>                             restore old DID value from backup (sim or --allow-write; RealReadOnly/RealClearDtc blocked)\n\
  obdex <path> [code]    look up one OBDex entry, or summarize the database\n\
  odx <file|dir|pdx> [variant]                       summarize an ODX-D database or a flattened variant (inheritance/exclusions)\n\
  odx-vehicle <file>                                 parse an ODX VEHICLE-INFO-SPEC (components, pins, buses, logical links)\n\
  lbl <labels_dir> <part_number> [address]           resolve a VCDS .lbl label file (REDIRECT chains, blocks/fields)\n\
  x431 <file.x431|file.dzx> [max_rows]               read a LAUNCH .x431/.dzx diagnostic log (columns + decoded rows)\n\
  live-odx <file> <brand> <ecu_index> [service] [samples]  live-read ODX service signals via batch 0x22\n\
  run-odx <file> <brand> <ecu_index> <service> [start|stop|results|template]  execute an ODX service guided\n\
  --iso9141              KWP commands speak ISO 9141-2 (ATSP3 / sim iso9141 mode)\n\
  --ecu-file <path>      imported ddt4all ECU file merged into functions/function catalogs\n\
  --ecu-dir <dir>        ddt4all data directory for identify auto-matching\n\
  --watch-pending        poll pending DTCs (Mode 07) during obd-live/obd-log samples\n\
  --interval-ms <n>      delay between obd-live samples (default 200)\n\
  --backup-dir <dir>     read-before-write JSON backup dir for write-did/rollback (default backups)\n\
  --unified-db <path>    override the unified SQLite DB path (default data/openlaunch_unified.sqlite)\n\
  --version, -V          print the CLI version and exit 0";

#[derive(Clone)]
struct Parsed {
    mode: SafetyMode,
    elm: Option<String>,
    can: Option<String>,
    slcan: Option<String>,
    slcan_bitrate: u32,
    doip: Option<String>,
    j2534: Option<String>,
    fd: bool,
    seedkey: Option<(String, Vec<u8>)>,
    html: Option<String>,
    obdex: Option<String>,
    dtc_table: Option<String>,
    auto9: Option<String>,
    oem_dir: Option<String>,
    oem_cache: Option<String>,
    oem_cache_off: bool,
    oem_kind: Option<String>,
    oem_project: Option<String>,
    oem_limit: Option<usize>,
    iso9141: bool,
    ecu_dir: Option<String>,
    ecu_file: Option<String>,
    baud: u32,
    bus: CanBus,
    bus_auto: bool,
    interval_ms: u64,
    watch_pending: bool,
    backup_dir: String,
    unified_db: Option<String>,
    session_dir: String,
    no_session_log: bool,
    web_token: Option<String>,
    report_dir: String,
    request_id: Option<u32>,
    response_id: Option<u32>,
    ecu_tx: Option<u32>,
    ecu_rx: Option<u32>,
    ecu_name: Option<String>,
    ecu_index_flag: Option<usize>,
    kline: Option<String>,
    keepalive: bool,
    tp20: bool,
    from_db: bool,
    args: Vec<String>,
}

/// Parse a CAN id override flag (`--request-id` / `--response-id`): hex with
/// optional `0x`, within the 29-bit CAN id range.
fn parse_hex_can_id(flag: &str, raw: &str) -> Result<u32> {
    let trimmed = raw.trim();
    let digits = trimmed
        .strip_prefix("0x")
        .or_else(|| trimmed.strip_prefix("0X"))
        .unwrap_or(trimmed);
    if digits.is_empty() || !digits.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(Error::Protocol(format!(
            "bad {flag} '{raw}' (expected hex CAN id, e.g. 0x7E0)"
        )));
    }
    let id = u32::from_str_radix(digits, 16)
        .map_err(|_| Error::Protocol(format!("bad {flag} '{raw}' (expected hex CAN id, e.g. 0x7E0)")))?;
    if id > 0x1FFF_FFFF {
        return Err(Error::Protocol(format!(
            "bad {flag} '{raw}': CAN id must be <= 0x1FFFFFFF"
        )));
    }
    Ok(id)
}

/// Parse `--slcan-bitrate` in kbit/s: only 125, 250 and 500 are accepted and
/// mapped to Lawicel S4/S5/S6 via [`openlaunch_core::slcan::slcan_bitrate_code`].
fn parse_slcan_bitrate(raw: &str) -> Result<u32> {
    match raw.trim() {
        "125" => Ok(125_000),
        "250" => Ok(250_000),
        "500" => Ok(500_000),
        other => Err(Error::Protocol(format!(
            "bad --slcan-bitrate '{other}' (supported: 125, 250, 500 kbit/s)"
        ))),
    }
}

fn parse_args() -> Result<Parsed> {
    parse_args_from(std::env::args().skip(1))
}

fn parse_args_from<I>(raw_args: I) -> Result<Parsed>
where
    I: IntoIterator<Item = String>,
{
    let mut mode_arg: Option<String> = None;
    let mut real_flag = false;
    let mut allow_clear_dtc = false;
    let mut allow_write = false;
    let mut elm = None;
    let mut can = None;
    let mut slcan = None;
    let mut slcan_bitrate = openlaunch_core::slcan::DEFAULT_CAN_BITRATE;
    let mut doip = None;
    let mut j2534 = None;
    let mut fd = false;
    let mut seedkey: Option<(String, Vec<u8>)> = None;
    let mut html: Option<String> = None;
    let mut obdex: Option<String> = None;
    let mut dtc_table: Option<String> = None;
    let mut auto9: Option<String> = None;
    let mut oem_dir: Option<String> = None;
    let mut oem_cache: Option<String> = None;
    let mut oem_cache_off = false;
    let mut oem_kind: Option<String> = None;
    let mut oem_project: Option<String> = None;
    let mut oem_limit: Option<usize> = None;
    let mut iso9141 = false;
    let mut ecu_dir: Option<String> = None;
    let mut ecu_file = None;
    let mut baud = 115_200u32;
    let mut bus = CanBus::HighSpeed;
    let mut bus_auto = false;
    let mut interval_ms = 200u64;
    let mut watch_pending = false;
    let mut backup_dir = "backups".to_string();
    let mut unified_db: Option<String> = None;
    let mut session_dir = std::env::var("OPENLAUNCH_SESSION_DIR")
        .ok()
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| default_session_dir().to_string_lossy().into_owned());
    let mut no_session_log = false;
    let mut request_id: Option<u32> = None;
    let mut response_id: Option<u32> = None;
    let mut ecu_tx: Option<u32> = None;
    let mut ecu_rx: Option<u32> = None;
    let mut ecu_name: Option<String> = None;
    let mut ecu_index_flag: Option<usize> = None;
    let mut kline: Option<String> = None;
    let mut keepalive = false;
    let mut tp20 = false;
    let mut from_db = false;
    let mut args = Vec::new();
    let mut it = raw_args.into_iter().peekable();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--mode" => {
                let v = it.next().ok_or_else(|| Error::Protocol("missing value for --mode".into()))?;
                mode_arg = Some(v);
            }
            "--request-id" => {
                let v = it
                    .next()
                    .ok_or_else(|| Error::Protocol("missing value for --request-id".into()))?;
                request_id = Some(parse_hex_can_id("--request-id", &v)?);
            }
            "--response-id" => {
                let v = it
                    .next()
                    .ok_or_else(|| Error::Protocol("missing value for --response-id".into()))?;
                response_id = Some(parse_hex_can_id("--response-id", &v)?);
            }
            "--ecu-tx" => {
                let v = it
                    .next()
                    .ok_or_else(|| Error::Protocol("missing value for --ecu-tx".into()))?;
                ecu_tx = Some(parse_hex_can_id("--ecu-tx", &v)?);
            }
            "--ecu-rx" => {
                let v = it
                    .next()
                    .ok_or_else(|| Error::Protocol("missing value for --ecu-rx".into()))?;
                ecu_rx = Some(parse_hex_can_id("--ecu-rx", &v)?);
            }
            "--ecu" => {
                let v = it.next().ok_or_else(|| Error::Protocol("missing value for --ecu".into()))?;
                if v.trim().is_empty() {
                    return Err(Error::Protocol("missing value for --ecu".into()));
                }
                ecu_name = Some(v);
            }
            "--ecu-index" => {
                let v = it
                    .next()
                    .ok_or_else(|| Error::Protocol("missing value for --ecu-index".into()))?;
                let index = v.parse::<usize>().map_err(|_| {
                    Error::Protocol(format!("bad --ecu-index '{v}' (expected decimal index)"))
                })?;
                ecu_index_flag = Some(index);
            }
            "--kline" => {
                let v =
                    it.next().ok_or_else(|| Error::Protocol("missing value for --kline".into()))?;
                kline = Some(v);
            }
            "--real" => real_flag = true,
            "--allow-clear-dtc" => allow_clear_dtc = true,
            "--allow-write" => allow_write = true,
            "--session-dir" => {
                let v = it
                    .next()
                    .ok_or_else(|| Error::Protocol("missing value for --session-dir".into()))?;
                session_dir = v;
            }
            "--no-session-log" => no_session_log = true,
            "--elm" => {
                let v = it.next().ok_or_else(|| Error::Protocol("missing value for --elm".into()))?;
                elm = Some(v);
            }
            "--can" => {
                let v = it.next().ok_or_else(|| Error::Protocol("missing value for --can".into()))?;
                can = Some(v);
            }
            "--doip" => {
                let v = it.next().ok_or_else(|| Error::Protocol("missing value for --doip".into()))?;
                doip = Some(v);
            }
            "--slcan" => {
                let v = it.next().ok_or_else(|| Error::Protocol("missing value for --slcan".into()))?;
                if v.trim().is_empty() {
                    return Err(Error::Protocol("missing value for --slcan".into()));
                }
                slcan = Some(v);
            }
            "--slcan-bitrate" => {
                let v = it
                    .next()
                    .ok_or_else(|| Error::Protocol("missing value for --slcan-bitrate".into()))?;
                slcan_bitrate = parse_slcan_bitrate(&v)?;
            }
            "--tp20" => tp20 = true,
            "--from-db" => from_db = true,
            "--keepalive" => keepalive = true,
            "--fd" => fd = true,
            "--iso9141" => iso9141 = true,
            "--watch-pending" => watch_pending = true,
            "--backup-dir" => {
                let v = it
                    .next()
                    .ok_or_else(|| Error::Protocol("missing value for --backup-dir".into()))?;
                backup_dir = v;
            }
            "--unified-db" => {
                let v = it
                    .next()
                    .ok_or_else(|| Error::Protocol("missing value for --unified-db".into()))?;
                unified_db = Some(v);
            }
            "--obdex" => {
                let v = it.next().ok_or_else(|| Error::Protocol("missing value for --obdex".into()))?;
                obdex = Some(v);
            }
            "--dtc-table" => {
                let v = it
                    .next()
                    .ok_or_else(|| Error::Protocol("missing value for --dtc-table".into()))?;
                dtc_table = Some(v);
            }
            "--auto9" => {
                let v = it
                    .next()
                    .ok_or_else(|| Error::Protocol("missing value for --auto9".into()))?;
                auto9 = Some(v);
            }
            "--oem-dir" => {
                let v = it
                    .next()
                    .ok_or_else(|| Error::Protocol("missing value for --oem-dir".into()))?;
                oem_dir = Some(v);
            }
            "--oem-cache" => {
                let v = it
                    .next()
                    .ok_or_else(|| Error::Protocol("missing value for --oem-cache".into()))?;
                oem_cache = Some(v);
            }
            "--no-oem-cache" => oem_cache_off = true,
            "--kind" => {
                let v = it
                    .next()
                    .ok_or_else(|| Error::Protocol("missing value for --kind".into()))?;
                oem_kind = Some(v);
            }
            "--project" => {
                let v = it
                    .next()
                    .ok_or_else(|| Error::Protocol("missing value for --project".into()))?;
                oem_project = Some(v);
            }
            "--limit" => {
                let v = it
                    .next()
                    .ok_or_else(|| Error::Protocol("missing value for --limit".into()))?;
                oem_limit = Some(
                    v.parse::<usize>()
                        .map_err(|_| Error::Protocol(format!("bad --limit '{v}'")))?,
                );
            }
            "--seedkey" => {
                let v = it
                    .next()
                    .ok_or_else(|| Error::Protocol("missing value for --seedkey".into()))?;
                let (algo, param_hex) = match v.split_once(':') {
                    Some((a, p)) => (a.to_string(), p.to_string()),
                    None => (v.clone(), String::new()),
                };
                if openlaunch_core::seedkey::by_id(&algo).is_none() {
                    return Err(Error::Protocol(format!(
                        "unknown seed-key algorithm '{algo}' (try: seedkeys)"
                    )));
                }
                let digits: String = param_hex
                    .trim()
                    .strip_prefix("0x")
                    .unwrap_or(param_hex.trim())
                    .chars()
                    .filter(|c| !c.is_whitespace())
                    .collect();
                if !digits.len().is_multiple_of(2)
                    || !digits.chars().all(|c| c.is_ascii_hexdigit())
                {
                    return Err(Error::Protocol(format!(
                        "bad --seedkey params '{param_hex}' (expected even hex)"
                    )));
                }
                let mut params = Vec::new();
                let bytes = digits.as_bytes();
                for i in (0..bytes.len()).step_by(2) {
                    let pair = std::str::from_utf8(&bytes[i..i + 2]).unwrap();
                    params.push(u8::from_str_radix(pair, 16).unwrap());
                }
                seedkey = Some((algo, params));
            }
            "--j2534" => {
                let v = it.next().ok_or_else(|| Error::Protocol("missing value for --j2534".into()))?;
                j2534 = Some(v);
            }
            "--html" => {
                let v = it.next().ok_or_else(|| Error::Protocol("missing value for --html".into()))?;
                html = Some(v);
            }
            "--ecu-dir" => {
                let v = it.next().ok_or_else(|| Error::Protocol("missing value for --ecu-dir".into()))?;
                ecu_dir = Some(v);
            }
            "--ecu-file" => {
                let v = it.next().ok_or_else(|| Error::Protocol("missing value for --ecu-file".into()))?;
                ecu_file = Some(v);
            }
            "--baud" => {
                let v = it.next().ok_or_else(|| Error::Protocol("missing value for --baud".into()))?;
                baud = v
                    .parse::<u32>()
                    .map_err(|_| Error::Protocol(format!("bad baud rate '{v}'")))?;
            }
            "--bus" => {
                let v = it.next().ok_or_else(|| Error::Protocol("missing value for --bus".into()))?;
                if v == "auto" {
                    bus_auto = true;
                } else {
                    bus = CanBus::parse(&v)
                        .ok_or_else(|| Error::Protocol(format!("unknown bus '{v}' (hs|ms|auto)")))?;
                }
            }
            "--interval-ms" => {
                let v = it
                    .next()
                    .ok_or_else(|| Error::Protocol("missing value for --interval-ms".into()))?;
                interval_ms = v
                    .parse::<u64>()
                    .map_err(|_| Error::Protocol(format!("bad interval_ms '{v}'")))?;
            }
            "-h" | "--help" | "help" => return Err(Error::Protocol(USAGE.into())),
            other => args.push(other.to_string()),
        }
    }
    let transports = [
        elm.is_some(),
        can.is_some(),
        slcan.is_some(),
        doip.is_some(),
        j2534.is_some(),
        kline.is_some(),
    ]
    .iter()
    .filter(|b| **b)
    .count();
    if transports > 1 {
        return Err(Error::Protocol(
            "use only one transport: --elm, --can, --slcan, --doip, --j2534 or --kline".into(),
        ));
    }
    if kline.is_some() && iso9141 {
        return Err(Error::Protocol(
            "--kline cannot be combined with --iso9141".into(),
        ));
    }
    let explicit_sim = mode_arg.as_deref() == Some("sim");
    if explicit_sim && (allow_clear_dtc || allow_write || real_flag) {
        return Err(Error::Protocol(
            "--mode sim cannot be combined with --real/--allow-clear-dtc/--allow-write".into(),
        ));
    }
    let mode = if allow_write {
        SafetyMode::RealWrite
    } else if allow_clear_dtc {
        SafetyMode::RealClearDtc
    } else if real_flag {
        SafetyMode::RealReadOnly
    } else if let Some(raw) = mode_arg.as_deref() {
        SafetyMode::parse_cli(raw)
            .ok_or_else(|| Error::Protocol(format!("unknown mode {raw} (sim|real|real-clear-dtc|real-write)")))?
    } else {
        SafetyMode::Simulation
    };
    Ok(Parsed { mode, elm, can, slcan, slcan_bitrate, doip, j2534, fd, seedkey, html, obdex, dtc_table, auto9, oem_dir, oem_cache, oem_cache_off, oem_kind, oem_project, oem_limit, iso9141, ecu_dir, ecu_file, baud, bus, bus_auto, interval_ms, watch_pending, backup_dir, unified_db, session_dir, no_session_log, web_token: None, report_dir: "reports".to_string(), request_id, response_id, ecu_tx, ecu_rx, ecu_name, ecu_index_flag, kline, keepalive, tp20, from_db, args })
}

/// Brand simulator bridged onto foreign CAN request/response ids.
///
/// Used in Simulation when an imported definition or explicit override asks
/// for ids the brand-pack `MockTransport` does not expose (e.g. Leaf `0x79B`
/// / `0x7BB` or `0x700` / `0x729`). Frames are remapped onto the primary
/// pack ECU so the deterministic brand simulator still answers.
struct MappedSimTransport {
    inner: MockTransport,
    request_id: u32,
    response_id: u32,
    inner_request_id: u32,
    inner_response_id: u32,
}

fn expected_response_id_for(request_id: u32) -> u32 {
    if request_id == 0x7DF {
        0x7E8
    } else if request_id <= 0x7F7 {
        request_id.wrapping_add(8)
    } else if request_id & 0xFFFF_0000 == 0x18DA_0000 {
        let target = (request_id >> 8) & 0xFF;
        let tester = request_id & 0xFF;
        0x18DA_0000 | (tester << 8) | target
    } else {
        0x7E8
    }
}

impl MappedSimTransport {
    fn new(
        brand: &'static BrandProfile,
        request_id: u32,
        response_id: Option<u32>,
    ) -> Self {
        let inner_request_id = brand
            .ecus
            .first()
            .map(|ecu| ecu.request_id)
            .unwrap_or(0x7E0);
        let inner_response_id = brand
            .ecus
            .first()
            .map(|ecu| ecu.response_id)
            .unwrap_or(0x7E8);
        let response_id =
            response_id.unwrap_or_else(|| expected_response_id_for(request_id));
        MappedSimTransport {
            inner: MockTransport::new(brand),
            request_id,
            response_id,
            inner_request_id,
            inner_response_id,
        }
    }
}

impl Transport for MappedSimTransport {
    fn send(&mut self, frame: &Frame) -> Result<()> {
        let mut mapped = frame.clone();
        if mapped.id == self.request_id {
            mapped.id = self.inner_request_id;
        }
        self.inner.send(&mapped)
    }

    fn recv(&mut self) -> Result<Option<Frame>> {
        Ok(self.inner.recv()?.map(|mut frame| {
            if frame.id == self.inner_response_id {
                frame.id = self.response_id;
            }
            frame
        }))
    }
}

/// Simulation responder over unified-DB ECU topology rows: each `(tx, rx)`
/// row gets its own fresh brand simulator, requests on `tx` are remapped to
/// the pack's primary request id and responses are rewritten to `rx`
/// (including 29-bit extended ids such as Fiat/Alfa `18DA10F1 -> 18DAF110`).
struct TopologySimTransport {
    inner_req: u32,
    inner_resp: u32,
    pairs: Vec<(u32, u32, MockTransport)>,
    last: Option<usize>,
}

impl TopologySimTransport {
    fn new(profile: &'static BrandProfile, rows: &[EcuTopologyRow]) -> Self {
        let inner_req = profile.ecus[0].request_id;
        let inner_resp = profile.ecus[0].response_id;
        let pairs = rows
            .iter()
            .map(|row| (row.tx_id, row.rx_id, MockTransport::new(profile)))
            .collect();
        TopologySimTransport {
            inner_req,
            inner_resp,
            pairs,
            last: None,
        }
    }
}

impl Transport for TopologySimTransport {
    fn send(&mut self, frame: &Frame) -> Result<()> {
        if let Some(idx) = self
            .pairs
            .iter()
            .position(|(tx, _, _)| *tx == frame.id)
        {
            let mapped = Frame::standard(self.inner_req, frame.data.clone());
            self.pairs[idx].2.send(&mapped)?;
            self.last = Some(idx);
        }
        Ok(())
    }

    fn recv(&mut self) -> Result<Option<Frame>> {
        let _ = self.inner_resp;
        let Some(idx) = self.last else {
            return Ok(None);
        };
        let (_, rx, inner) = &mut self.pairs[idx];
        Ok(inner.recv()?.map(|mut frame| {
            frame.id = *rx;
            frame.extended = *rx > 0x7FF;
            frame
        }))
    }
}

/// Transport used by `--from-db` scan/health: either the single real
/// explicit transport or the per-row topology simulator.
enum TopologyTransport {
    Real(CliTransport),
    Sim(TopologySimTransport),
}

impl Transport for TopologyTransport {
    fn send(&mut self, frame: &Frame) -> Result<()> {
        match self {
            TopologyTransport::Real(t) => t.send(frame),
            TopologyTransport::Sim(t) => t.send(frame),
        }
    }

    fn recv(&mut self) -> Result<Option<Frame>> {
        match self {
            TopologyTransport::Real(t) => t.recv(),
            TopologyTransport::Sim(t) => t.recv(),
        }
    }
}

/// KWP1281 line abstraction so CLI commands can use either the in-memory
/// simulator or a real serial KKL adapter (`--kline`).
enum Kwp1281CliLine {
    Sim(openlaunch_core::kwp1281::Kwp1281Sim),
    Serial(openlaunch_core::kwp1281::SerialKklLine),
}

impl openlaunch_core::kwp1281::Kwp1281Line for Kwp1281CliLine {
    fn wake_up(&mut self, address: u8) -> Result<()> {
        match self {
            Kwp1281CliLine::Sim(line) => line.wake_up(address),
            Kwp1281CliLine::Serial(line) => line.wake_up(address),
        }
    }

    fn write_byte(&mut self, byte: u8) -> Result<()> {
        match self {
            Kwp1281CliLine::Sim(line) => line.write_byte(byte),
            Kwp1281CliLine::Serial(line) => line.write_byte(byte),
        }
    }

    fn read_byte(&mut self) -> Result<u8> {
        match self {
            Kwp1281CliLine::Sim(line) => line.read_byte(),
            Kwp1281CliLine::Serial(line) => line.read_byte(),
        }
    }
}

const KLINE_SERIAL_TIMEOUT_MS: u64 = 800;

enum CliTransport {
    Sim(MockTransport),
    SimMapped(Box<MappedSimTransport>),
    Elm(Elm327Transport<Elm327Stream>),
    Slcan(openlaunch_core::slcan::SlcanTransport),
    #[cfg(target_os = "linux")]
    Can(SocketCanTransport),
    Doip(DoipTransport),
    #[cfg(windows)]
    J2534(openlaunch_core::j2534::J2534Transport<openlaunch_core::j2534::WinJ2534>),
    Imported(Box<openlaunch_core::ddt4all_ecu::ImportedTransport>),
    Logged(Box<LoggingTransport<CliTransport>>),
    Keepalive(Box<openlaunch_core::keepalive::KeepaliveTransport<CliTransport>>),
}

impl Transport for CliTransport {
    fn send(&mut self, frame: &Frame) -> Result<()> {
        match self {
            CliTransport::Sim(t) => t.send(frame),
            CliTransport::SimMapped(t) => t.send(frame),
            CliTransport::Elm(t) => t.send(frame),
            CliTransport::Slcan(t) => t.send(frame),
            #[cfg(target_os = "linux")]
            CliTransport::Can(t) => t.send(frame),
            CliTransport::Doip(t) => t.send(frame),
            CliTransport::Imported(t) => t.send(frame),
            CliTransport::Logged(t) => t.send(frame),
            CliTransport::Keepalive(t) => t.send(frame),
            #[cfg(windows)]
            CliTransport::J2534(t) => t.send(frame),
        }
    }

    fn recv(&mut self) -> Result<Option<Frame>> {
        match self {
            CliTransport::Sim(t) => t.recv(),
            CliTransport::SimMapped(t) => t.recv(),
            CliTransport::Elm(t) => t.recv(),
            CliTransport::Slcan(t) => t.recv(),
            #[cfg(target_os = "linux")]
            CliTransport::Can(t) => t.recv(),
            CliTransport::Doip(t) => t.recv(),
            CliTransport::Imported(t) => t.recv(),
            CliTransport::Logged(t) => t.recv(),
            CliTransport::Keepalive(t) => t.recv(),
            #[cfg(windows)]
            CliTransport::J2534(t) => t.recv(),
        }
    }
}

impl CliTransport {
    /// Switch the ELM/STN adapter bus (STP33/STP53) for dual-bus scans.
    fn set_can_bus(&mut self, bus: CanBus) -> Result<()> {
        match self {
            CliTransport::Elm(t) => t.set_can_bus(bus),
            CliTransport::Logged(t) => t.inner_mut().set_can_bus(bus),
            CliTransport::Keepalive(t) => t.inner_mut().set_can_bus(bus),
            _ => Err(Error::Protocol(
                "--bus auto requires an --elm transport".into(),
            )),
        }
    }

    fn session_log_paths(&self) -> Option<SessionLogPaths> {
        match self {
            CliTransport::Logged(t) => Some(t.paths()),
            CliTransport::Keepalive(t) => t.inner().session_log_paths(),
            _ => None,
        }
    }
}

impl AutoTransport for CliTransport {
    fn prepare_auto_phase(&mut self, phase: AutoPhase) -> Result<()> {
        match self {
            CliTransport::Elm(t) => t.prepare_auto_phase(phase),
            CliTransport::Logged(t) => t.prepare_auto_phase(phase),
            CliTransport::Keepalive(t) => t.inner_mut().prepare_auto_phase(phase),
            CliTransport::Sim(_) | CliTransport::SimMapped(_) => Ok(()),
            // SocketCAN/DoIP/J2534/Imported: fixed link; the probes try
            // the phase ids directly.
            _ => Ok(()),
        }
    }

    fn probe_kline_vin(&mut self) -> Result<String> {
        match self {
            CliTransport::Elm(t) => t.probe_kline_vin(),
            CliTransport::Logged(t) => t.probe_kline_vin(),
            CliTransport::Keepalive(t) => t.inner_mut().probe_kline_vin(),
            _ => Err(Error::Protocol(
                "K-Line VIN probe requires an --elm transport".into(),
            )),
        }
    }
}

fn split_elm_addr(raw: &str, default_baud: u32) -> Result<(String, u32)> {
    if !raw.contains(':') {
        if let Some((path, baud)) = raw.rsplit_once('@') {
            let baud = baud
                .parse::<u32>()
                .map_err(|_| Error::Protocol(format!("bad serial baud '{baud}' in --elm")))?;
            return Ok((path.to_string(), baud));
        }
    }
    Ok((raw.to_string(), default_baud))
}

/// An imported ECU file: ddt4all (XML/JSON), OBDb (JSON) or ODX-D (XML).
enum LoadedImported {
    Ddt4all(openlaunch_core::ddt4all_ecu::EcuDatabase),
    Obdb(openlaunch_core::obdb::ObdbFile),
    Odx(openlaunch_core::odx::OdxDatabase),
}

/// ODX-D documents have an `<ODX>` root (after an optional XML prolog).
fn is_odx(input: &str) -> bool {
    let t = input.trim_start();
    t.starts_with("<ODX")
        || (t.starts_with("<?xml") && (input.contains("<ODX ") || input.contains("<ODX>")))
}

/// Load an OBDex database from a YAML file or a directory of
/// `*_enriched.yaml` files.
/// Load brand/family DTC tables from `--dtc-table` JSON, if configured.
fn load_dtc_tables(
    parsed: &Parsed,
) -> Result<openlaunch_core::dtc_resolver::DtcTables> {
    match &parsed.dtc_table {
        None => Ok(openlaunch_core::dtc_resolver::DtcTables::new()),
        Some(path) => {
            let input = std::fs::read_to_string(path)
                .map_err(|e| Error::Io(format!("read {path}: {e}")))?;
            openlaunch_core::dtc_resolver::DtcTables::parse_json(&input)
                .map_err(|e| Error::Protocol(format!("{path}: {e}")))
        }
    }
}

/// Load the Automotive-9 manufacturer dictionaries when `--auto9` is set.
fn load_auto9(parsed: &Parsed) -> Result<Option<openlaunch_core::automotive9::Auto9Db>> {
    match &parsed.auto9 {
        None => Ok(None),
        Some(path) => openlaunch_core::automotive9::Auto9Db::load_with_local_dirs(path)
            .map(Some)
            .map_err(|e| Error::Protocol(format!("{path}: {e}"))),
    }
}

fn load_obdex(path: &str) -> Result<openlaunch_core::obdex::ObdexDb> {
    let meta = std::fs::metadata(path)
        .map_err(|e| Error::Io(format!("stat {path}: {e}")))?;
    if meta.is_dir() {
        openlaunch_core::obdex::ObdexDb::from_dir(path)
    } else {
        let input = std::fs::read_to_string(path)
            .map_err(|e| Error::Io(format!("read {path}: {e}")))?;
        openlaunch_core::obdex::ObdexDb::parse_yaml(&input)
    }
}

fn obdex_entry_json(entry: &openlaunch_core::obdex::ObdexEntry) -> String {
    let list = |items: &[String]| -> String {
        items
            .iter()
            .map(|s| format!("\"{}\"", esc(s)))
            .collect::<Vec<_>>()
            .join(",")
    };
    let causes: Vec<String> = entry
        .causes
        .iter()
        .map(|c| {
            format!(
                "{{\"id\":\"{}\",\"likelihood\":\"{}\",\"label_en\":\"{}\"}}",
                esc(&c.id),
                esc(&c.likelihood),
                esc(&c.label_en)
            )
        })
        .collect();
    let opt_bool = |v: Option<bool>| match v {
        Some(b) => b.to_string(),
        None => "null".to_string(),
    };
    let difficulty = match &entry.difficulty {
        Some(d) => format!("\"{}\"", esc(d)),
        None => "null".to_string(),
    };
    format!(
        "{{\"code\":\"{}\",\"category\":\"{}\",\"title_en\":\"{}\",\"description_en\":\"{}\",\"affected_components\":[{}],\"causes\":[{}],\"symptoms\":[{}],\"difficulty\":{},\"mil\":{},\"emissions_relevant\":{},\"related_codes\":[{}]}}",
        esc(&entry.code),
        esc(&entry.category),
        esc(&entry.title_en),
        esc(&entry.description_en),
        list(&entry.affected_components),
        causes.join(","),
        list(&entry.symptoms),
        difficulty,
        opt_bool(entry.mil),
        opt_bool(entry.emissions_relevant),
        list(&entry.related_codes)
    )
}

/// Load an imported ECU file, auto-detecting ddt4all vs OBDb JSON shape
/// (OBDb files carry `commands` without `requests`/`data`).
fn load_imported(input: &str) -> Result<LoadedImported> {
    if is_odx(input) {
        return Ok(LoadedImported::Odx(
            openlaunch_core::odx::OdxDatabase::parse(input)?,
        ));
    }
    if input.trim_start().starts_with('{') {
        if let Ok(value) = openlaunch_core::json::parse(input) {
            let is_obdb = value.get("commands").is_some() && value.get("requests").is_none();
            let is_ddt = value.get("requests").is_some() || value.get("data").is_some();
            if is_obdb && !is_ddt {
                return Ok(LoadedImported::Obdb(
                    openlaunch_core::obdb::ObdbFile::parse(input)?,
                ));
            }
        }
        Ok(LoadedImported::Ddt4all(
            openlaunch_core::ddt4all_ecu::EcuDatabase::parse_json(input)?,
        ))
    } else {
        Ok(LoadedImported::Ddt4all(
            openlaunch_core::ddt4all_ecu::EcuDatabase::parse(input)?,
        ))
    }
}

/// Load an ODX database from a `.odx-d`/XML file, an unpacked `.pdx`
/// directory, or a `.pdx` archive (via the system `unzip` tool).
fn load_odx_path(path: &str) -> Result<openlaunch_core::odx::OdxDatabase> {
    let meta =
        std::fs::metadata(path).map_err(|e| Error::Io(format!("stat {path}: {e}")))?;
    if meta.is_dir() {
        openlaunch_core::odx::OdxDatabase::parse_dir(path)
    } else if path.to_ascii_lowercase().ends_with(".pdx") {
        openlaunch_core::odx::OdxDatabase::parse_pdx(path)
    } else {
        let input =
            std::fs::read_to_string(path).map_err(|e| Error::Io(format!("read {path}: {e}")))?;
        openlaunch_core::odx::OdxDatabase::parse(&input)
    }
}

/// Load an imported ddt4all ECU database (JSON or XML, auto-detected).
fn load_ecu_db(input: &str) -> Result<openlaunch_core::ddt4all_ecu::EcuDatabase> {
    if input.trim_start().starts_with('{') {
        openlaunch_core::ddt4all_ecu::EcuDatabase::parse_json(input)
    } else {
        openlaunch_core::ddt4all_ecu::EcuDatabase::parse(input)
    }
}

/// Build a UDS client from launch flags (`--fd` enables CAN FD framing).
fn make_client<'a, T: Transport>(transport: &'a mut T, parsed: &Parsed) -> UdsClient<'a, T> {
    let mut client = UdsClient::new(transport, parsed.mode);
    if parsed.fd {
        client.set_fd_mode(true);
    }
    if let Some((algo, params)) = &parsed.seedkey {
        let algo = algo.clone();
        let params = params.clone();
        let real = parsed.mode.is_real();
        client.set_key_deriver(Box::new(move |seed| {
            match openlaunch_core::seedkey::unlock(&algo, seed, &params) {
                Some(key) => key,
                // Fail closed in real modes: never fall back to the simulator
                // key. Returning an empty key lets UdsClient reject it before
                // any key frame is sent.
                None if real => Vec::new(),
                None => sim_key_for_seed(seed),
            }
        }));
    }
    client
}

/// Imported payload runners send user/imported payloads directly and cannot
/// run the backup guard, so they are rejected fail-closed in RealWrite where
/// an unbacked `0x2E` write could otherwise reach the bus.
fn reject_imported_exec_in_real_write(parsed: &Parsed, command: &str) -> Result<()> {
    if parsed.mode == SafetyMode::RealWrite {
        return Err(Error::Blocked(format!(
            "{command} is blocked in RealWrite mode because imported payloads could send unbacked 0x2E writes; use write-did (mandatory read-before-write backup guard + voltage/RPM preflight) or run in sim/read-only mode"
        )));
    }
    Ok(())
}

/// Choose the brand-pack ECU for an imported command with `--ecu`,
/// `--ecu-index` and positional fallback precedence.
fn select_imported_ecu(
    brand: &'static BrandProfile,
    positional: Option<&str>,
    parsed: &Parsed,
) -> Result<(usize, &'static EcuProfile)> {
    let index_override = parsed.ecu_index_flag.map(|index| index.to_string());
    imported_ids::select_ecu(
        brand,
        positional,
        parsed.ecu_name.as_deref(),
        index_override.as_deref(),
    )
}

/// Apply a resolved response id to the UDS client so nonstandard CAN id
/// pairs are accepted.
fn apply_resolved_ids<T: Transport>(client: &mut UdsClient<T>, ids: ResolvedIds) {
    if let Some(response_id) = ids.response_id {
        client.set_response_id(ids.request_id, response_id);
    }
}

/// Resolve effective CAN ids for a built-in brand-pack ECU, honouring
/// `--request-id` / `--response-id` without pairing a new request id with the
/// old pack response id.
fn resolve_pack_ids(ecu: &EcuProfile, parsed: &Parsed) -> ResolvedIds {
    let overrides = IdOverrides {
        request_id: parsed.request_id,
        response_id: parsed.response_id,
    };
    let request_id = overrides.request_id.unwrap_or(ecu.request_id);
    let response_id = if let Some(response_id) = overrides.response_id {
        Some(response_id)
    } else if overrides.request_id.is_none() || overrides.request_id == Some(ecu.request_id) {
        Some(ecu.response_id)
    } else {
        None
    };
    ResolvedIds {
        request_id,
        response_id,
    }
}

fn imported_overrides(parsed: &Parsed) -> IdOverrides {
    IdOverrides {
        request_id: parsed.request_id,
        response_id: parsed.response_id,
    }
}

fn has_explicit_transport(parsed: &Parsed) -> bool {
    parsed.elm.is_some()
        || parsed.can.is_some()
        || parsed.slcan.is_some()
        || parsed.doip.is_some()
        || parsed.j2534.is_some()
        || parsed.kline.is_some()
}

/// Open the transport and, in Simulation only, bridge the deterministic
/// brand simulator onto foreign ids when no explicit transport or imported
/// transport covers them.
fn is_sim_transport(transport: &CliTransport) -> bool {
    match transport {
        CliTransport::Sim(_) => true,
        CliTransport::Keepalive(t) => is_sim_transport(t.inner()),
        _ => false,
    }
}

fn open_transport_with_ids(
    parsed: &Parsed,
    brand: &'static BrandProfile,
    ids: ResolvedIds,
) -> Result<CliTransport> {
    let transport = open_transport(parsed, brand)?;
    if parsed.mode == SafetyMode::Simulation
        && !has_explicit_transport(parsed)
        && is_sim_transport(&transport)
    {
        let matching = brand.ecus.iter().find(|ecu| ecu.request_id == ids.request_id);
        let covered = matching.is_some_and(|ecu| {
            ids.response_id.is_none_or(|response| response == ecu.response_id)
        });
        if !covered {
            return Ok(CliTransport::SimMapped(Box::new(MappedSimTransport::new(
                brand,
                ids.request_id,
                ids.response_id,
            ))));
        }
    }
    Ok(transport)
}

fn open_raw_transport(parsed: &Parsed, brand: &'static BrandProfile) -> Result<CliTransport> {
    if let Some(dll) = &parsed.j2534 {
        #[cfg(windows)]
        {
            let raw = openlaunch_core::j2534::WinJ2534::load(dll)?;
            let mut client = openlaunch_core::j2534::J2534Client::open(raw, "")?;
            client.connect(
                openlaunch_core::j2534::PROTOCOL_CAN,
                openlaunch_core::j2534::CAN_ID_BOTH,
                500_000,
            )?;
            return Ok(CliTransport::J2534(
                openlaunch_core::j2534::J2534Transport::new(client),
            ));
        }
        #[cfg(not(windows))]
        {
            let _ = dll;
            return Err(Error::Protocol(
                "--j2534 (Pass-Thru DLLs) is only supported on Windows; use --elm/--can/--doip here"
                    .into(),
            ));
        }
    }
    if let Some(addr) = &parsed.doip {
        return Ok(CliTransport::Doip(DoipTransport::connect(addr, brand)?));
    }
    if let Some(port) = &parsed.slcan {
        return Ok(CliTransport::Slcan(
            openlaunch_core::slcan::SlcanTransport::open_with_bitrate(
                port,
                parsed.baud,
                parsed.slcan_bitrate,
            )?,
        ));
    }
    if let Some(iface) = &parsed.can {
        #[cfg(target_os = "linux")]
        {
            return Ok(CliTransport::Can(SocketCanTransport::open(iface)?));
        }
        #[cfg(not(target_os = "linux"))]
        {
            let _ = iface;
            return Err(Error::Protocol(
                "--can (SocketCAN) is only supported on Linux; use --elm host:port elsewhere".into(),
            ));
        }
    }
    if parsed.kline.is_some() {
        return Err(Error::Protocol(
            "--kline is only supported with kwp-* and kwp1281-* commands".into(),
        ));
    }
    // Explicit ELM wins over the Simulation `--ecu-file` shortcut.
    if let Some(raw) = &parsed.elm {
        let (addr, baud) = split_elm_addr(raw, parsed.baud)?;
        let mut elm = Elm327Transport::connect(&addr, baud)?;
        if parsed.bus == CanBus::MsCan {
            elm.set_can_bus(CanBus::MsCan)?;
        }
        return Ok(CliTransport::Elm(elm));
    }
    // Imported-simulator: --ecu-file in sim mode without a real
    // transport answers from the imported ddt4all definitions.
    if parsed.mode == SafetyMode::Simulation {
        if let Some(path) = &parsed.ecu_file {
            let input = std::fs::read_to_string(path)
                .map_err(|e| Error::Io(format!("read {path}: {e}")))?;
            if let LoadedImported::Ddt4all(mut db) = load_imported(&input)? {
                let fallback = select_imported_ecu(brand, None, parsed)
                    .map(|(_, ecu)| ecu.request_id)
                    .unwrap_or(0x7E0);
                let ids =
                    imported_ids::resolve_ddt4all(&db.meta, fallback, &imported_overrides(parsed));
                if ids.response_id.is_none()
                    && db.meta.recv_id.is_some()
                    && Some(ids.request_id) != db.meta.send_id
                {
                    // A request-id override with no response override must
                    // not reuse the definition's old response id; let the
                    // transport answer on the standard +8 heuristic instead.
                    db.meta.recv_id = None;
                }
                return Ok(CliTransport::Imported(Box::new(
                    openlaunch_core::ddt4all_ecu::ImportedTransport::with_ids(
                        db,
                        Some(ids.request_id),
                        ids.response_id,
                    ),
                )));
            }
            // OBDb/ODX files keep the built-in simulator transport; their
            // signals are read through it via live-obdb/live-odx/health.
        }
    }
    Ok(CliTransport::Sim(MockTransport::new(brand)))
}

fn session_iface_label(parsed: &Parsed) -> String {
    if let Some(iface) = &parsed.can {
        return iface.clone();
    }
    if let Some(addr) = &parsed.elm {
        return addr.clone();
    }
    if let Some(port) = &parsed.slcan {
        return format!("slcan:{port}");
    }
    if let Some(addr) = &parsed.doip {
        return format!("doip:{addr}");
    }
    if parsed.j2534.is_some() {
        return "j2534".to_string();
    }
    "sim".to_string()
}

fn wrap_session_log(parsed: &Parsed, transport: CliTransport) -> Result<CliTransport> {
    if !parsed.mode.is_real() || parsed.no_session_log {
        return Ok(transport);
    }
    let logged = LoggingTransport::new(
        transport,
        &parsed.session_dir,
        None,
        session_iface_label(parsed),
    )?;
    Ok(CliTransport::Logged(Box::new(logged)))
}

fn open_transport(parsed: &Parsed, brand: &'static BrandProfile) -> Result<CliTransport> {
    let transport = open_raw_transport(parsed, brand)?;
    let transport = wrap_session_log(parsed, transport)?;
    if parsed.keepalive {
        return Ok(CliTransport::Keepalive(Box::new(
            openlaunch_core::keepalive::KeepaliveTransport::new(transport, parsed.mode),
        )));
    }
    Ok(transport)
}

fn brand(id: Option<&String>) -> Result<&'static BrandProfile> {
    let id = id.ok_or_else(|| Error::Protocol("missing brand\n".to_string() + USAGE))?;
    by_id(id).ok_or_else(|| Error::Protocol(format!("unknown brand '{id}' (try: brands)")))
}

/// Resolve a brand/alias/group accepted by `--from-db` scan/health to a
/// static brand pack (used as simulator/template profile). DB queries keep
/// the raw lowercase brand query.
fn brand_for_from_db(raw: &str) -> Result<&'static BrandProfile> {
    let trimmed = raw.trim();
    if let Some(profile) = by_id(trimmed) {
        return Ok(profile);
    }
    let alias = trimmed.to_ascii_lowercase();
    let id = match alias.as_str() {
        "vw" | "volkswagen" | "audi" | "skoda" | "seat" | "cupra" | "porsche" => "vag",
        "alfa" | "alfa-romeo" | "alfaromeo" | "lancia" | "jeep" | "stellantis" => "fiat",
        "dacia" => "renault",
        "psa" | "peugeot" | "citroen" | "ds" | "gm" | "vauxhall" => "opel",
        "mb" | "mercedes-benz" | "merc" => "mercedes",
        "bimmer" | "mini" => "bmw",
        _ => {
            return Err(Error::Protocol(format!(
                "unknown brand '{raw}' (try: brands)"
            )))
        }
    };
    by_id(id).ok_or_else(|| Error::Protocol(format!("unknown brand '{raw}' (try: brands)")))
}

/// Open the unified SQLite DB for `--from-db` scan/health. Missing files
/// return a clear "unified SQLite database not found" error.
fn open_from_db_db(parsed: &Parsed) -> Result<UnifiedDb> {
    let Some(path) = unified_db_path(parsed) else {
        return Err(Error::Protocol(
            "unified SQLite database not found (pass --unified-db <path>)".into(),
        ));
    };
    if !path.is_file() {
        return Err(Error::Io(format!(
            "unified SQLite database not found ({})",
            path.display()
        )));
    }
    UnifiedDb::open_read_only(&path)
}

/// Read the topology rows for one raw brand query, rejecting empty results.
fn topology_rows_for_db(
    db: &UnifiedDb,
    raw_brand: &str,
) -> Result<Vec<EcuTopologyRow>> {
    let rows = db.ecu_topology_for_brand(raw_brand)?;
    if rows.is_empty() {
        return Err(Error::Protocol(format!(
            "no ECU topology for brand '{raw_brand}' in unified DB"
        )));
    }
    Ok(rows)
}

fn open_topology_transport(
    parsed: &Parsed,
    profile: &'static BrandProfile,
    rows: &[EcuTopologyRow],
) -> Result<TopologyTransport> {
    if has_explicit_transport(parsed) {
        Ok(TopologyTransport::Real(open_transport(parsed, profile)?))
    } else {
        Ok(TopologyTransport::Sim(TopologySimTransport::new(
            profile, rows,
        )))
    }
}

fn json_upsert(fields: &mut Vec<(String, Json)>, key: &str, value: Json) {
    if let Some(slot) = fields.iter_mut().find(|(k, _)| k == key) {
        slot.1 = value;
    } else {
        fields.push((key.to_string(), value));
    }
}

fn opt_json_string(value: Option<&str>) -> Json {
    match value {
        Some(text) => Json::String(text.to_string()),
        None => Json::Null,
    }
}

fn missing_brand_arg() -> Error {
    Error::Protocol("missing brand\n".to_string() + USAGE)
}

fn scan_from_db(parsed: &Parsed, args: &[String]) -> Result<String> {
    let raw = args.get(1).ok_or_else(missing_brand_arg)?;
    let profile = brand_for_from_db(raw)?;
    let raw_brand = raw.trim().to_ascii_lowercase();
    let db = open_from_db_db(parsed)?;
    let rows = topology_rows_for_db(&db, &raw_brand)?;
    let mut transport = open_topology_transport(parsed, profile, &rows)?;
    let report = build_topology_health_report(
        &mut transport,
        profile.id,
        profile.display,
        parsed.mode,
        &rows,
        Some(&db),
        &raw_brand,
    );
    let responded = report.modules.iter().filter(|m| m.online).count();
    let ecus: Vec<Json> = rows
        .iter()
        .zip(report.modules.iter())
        .map(|(row, module)| {
            let tx_hex = row.tx_hex();
            let rx_hex = row.rx_hex();
            Json::Object(vec![
                ("name".into(), Json::String(row.ecu_name.clone())),
                ("ecu_name".into(), Json::String(row.ecu_name.clone())),
                ("request_id".into(), Json::String(tx_hex.clone())),
                ("response_id".into(), Json::String(rx_hex.clone())),
                (
                    "tx_id".into(),
                    Json::Number(f64::from(row.tx_id)),
                ),
                (
                    "rx_id".into(),
                    Json::Number(f64::from(row.rx_id)),
                ),
                ("tx_id_hex".into(), Json::String(tx_hex)),
                ("rx_id_hex".into(), Json::String(rx_hex)),
                ("protocol".into(), Json::String(row.protocol.clone())),
                ("addressing".into(), Json::String(row.addressing.clone())),
                ("bus".into(), Json::String(row.bus.clone())),
                ("scope".into(), Json::String(row.scope.clone())),
                ("online".into(), Json::Bool(module.online)),
                (
                    "vin".into(),
                    opt_json_string(module.vin.as_deref()),
                ),
                (
                    "dtcs".into(),
                    Json::Array(
                        module
                            .dtcs
                            .iter()
                            .map(dtc_record_json)
                            .collect(),
                    ),
                ),
                (
                    "error".into(),
                    opt_json_string(module.error.as_deref()),
                ),
                ("source".into(), Json::String(row.source.clone())),
                ("confidence".into(), Json::String(row.confidence.clone())),
                ("license".into(), Json::String(row.license.clone())),
                ("vehicle_verified".into(), Json::Bool(false)),
            ])
        })
        .collect();
    let stale_warning = stale_warning_for_db(&db, parsed);
    let json = Json::Object(vec![
        ("command".into(), Json::String("scan".into())),
        ("brand".into(), Json::String(raw_brand.clone())),
        ("brand_profile".into(), Json::String(profile.id.into())),
        ("mode".into(), Json::String(parsed.mode.as_str().into())),
        (
            "topology_source".into(),
            Json::String("unified_db".into()),
        ),
        ("vehicle_verified".into(), Json::Bool(false)),
        (
            "topology_count".into(),
            Json::Number(rows.len() as f64),
        ),
        ("responded".into(), Json::Number(responded as f64)),
        ("ecus".into(), Json::Array(ecus.clone())),
        ("modules".into(), Json::Array(ecus)),
        (
            "stale_data_warning".into(),
            stale_warning
                .map(Json::String)
                .unwrap_or(Json::Null),
        ),
    ]);
    Ok(json::stringify(&json))
}

fn health_from_db(parsed: &Parsed, args: &[String]) -> Result<String> {
    let raw = args.get(1).ok_or_else(missing_brand_arg)?;
    let profile = brand_for_from_db(raw)?;
    let raw_brand = raw.trim().to_ascii_lowercase();
    let db = open_from_db_db(parsed)?;
    let rows = topology_rows_for_db(&db, &raw_brand)?;
    let mut transport = open_topology_transport(parsed, profile, &rows)?;
    let report = build_topology_health_report(
        &mut transport,
        profile.id,
        profile.display,
        parsed.mode,
        &rows,
        Some(&db),
        &raw_brand,
    );
    let stale_warning = stale_warning_for_db(&db, parsed);
    let mut fields = match report.to_json() {
        Json::Object(fields) => fields,
        _ => Vec::new(),
    };
    json_upsert(
        &mut fields,
        "brand",
        Json::String(raw_brand.clone()),
    );
    json_upsert(
        &mut fields,
        "brand_profile",
        Json::String(profile.id.into()),
    );
    if let Ok(summary) = db.vehicle_summary(&raw_brand) {
        json_upsert(&mut fields, "unified", summary.to_json());
    }
    json_upsert(
        &mut fields,
        "stale_data_warning",
        stale_warning.map(Json::String).unwrap_or(Json::Null),
    );
    let text = json::stringify(&Json::Object(fields));
    if let Some(html_path) = &parsed.html {
        std::fs::write(html_path, render_topology_html_report(&report))
            .map_err(|e| Error::Io(format!("write {html_path}: {e}")))?;
    }
    if let Some(path) = args.get(2) {
        std::fs::write(path, format!("{text}\n"))
            .map_err(|e| Error::Io(format!("write {path}: {e}")))?;
    }
    Ok(text)
}

fn ecu_at(brand: &'static BrandProfile, args: &[String]) -> Result<&'static EcuProfile> {
    let raw = args
        .get(2)
        .ok_or_else(|| Error::Protocol("missing ecu_index\n".to_string() + USAGE))?;
    let idx = raw
        .parse::<usize>()
        .map_err(|_| Error::Protocol(format!("bad ecu_index '{raw}'")))?;
    brand
        .ecus
        .get(idx)
        .ok_or_else(|| Error::Protocol(format!("ecu_index {idx} out of range")))
}

fn strip_hex(raw: &str) -> &str {
    raw.strip_prefix("0x").or_else(|| raw.strip_prefix("0X")).unwrap_or(raw)
}

fn parse_hex_u8(args: &[String], pos: usize, what: &str) -> Result<u8> {
    let raw = args
        .get(pos)
        .ok_or_else(|| Error::Protocol(format!("missing {what}\n{USAGE}")))?;
    u8::from_str_radix(strip_hex(raw), 16)
        .map_err(|_| Error::Protocol(format!("bad {what} '{raw}' (expected hex byte, e.g. 03)")))
}

fn parse_hex_u16(args: &[String], pos: usize, what: &str) -> Result<u16> {
    let raw = args
        .get(pos)
        .ok_or_else(|| Error::Protocol(format!("missing {what}\n{USAGE}")))?;
    u16::from_str_radix(strip_hex(raw), 16)
        .map_err(|_| Error::Protocol(format!("bad {what} '{raw}' (expected hex, e.g. F199)")))
}

fn parse_hex_bytes(args: &[String], pos: usize, what: &str) -> Result<Vec<u8>> {
    let raw = args
        .get(pos)
        .ok_or_else(|| Error::Protocol(format!("missing {what}\n{USAGE}")))?;
    let s = strip_hex(raw);
    let bytes = s.as_bytes();
    if bytes.is_empty() || !bytes.len().is_multiple_of(2) || !bytes.iter().all(|b| b.is_ascii_hexdigit()) {
        return Err(Error::Protocol(format!(
            "bad {what} '{raw}' (expected even-length hex, e.g. DEADBEEF)"
        )));
    }
    (0..bytes.len())
        .step_by(2)
        .map(|i| {
            let pair = std::str::from_utf8(&bytes[i..i + 2]).expect("ascii hex");
            u8::from_str_radix(pair, 16)
                .map_err(|_| Error::Protocol(format!("bad {what} '{raw}'")))
        })
        .collect()
}

fn hex(bytes: &[u8]) -> String {
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        s.push_str(&format!("{b:02X}"));
    }
    s
}

fn esc(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"")
}

fn read_ddt4all(args: &[String]) -> Result<Ddt4allDb> {
    let path = args
        .get(1)
        .ok_or_else(|| Error::Protocol(format!("missing projects.json path\n{USAGE}")))?;
    let input = std::fs::read_to_string(path)
        .map_err(|e| Error::Io(format!("read {path}: {e}")))?;
    Ddt4allDb::parse(&input)
}

fn resolve_project<'a>(db: &'a Ddt4allDb, query: &str) -> Result<&'a Ddt4allProject> {
    if let Some(project) = db.by_code(query) {
        return Ok(project);
    }
    let matches = db.find(query);
    match matches.len() {
        0 => Err(Error::Protocol(format!(
            "no ddt4all project matching '{query}'"
        ))),
        1 => Ok(matches[0]),
        n => Err(Error::Protocol(format!(
            "ambiguous project query '{query}': {n} matches (use a code, e.g. {})",
            matches[0].code
        ))),
    }
}

fn opt_hex(id: Option<u32>, width: usize) -> String {
    match id {
        Some(v) => format!("\"0x{:0width$X}\"", v, width = width),
        None => "null".to_string(),
    }
}

fn hex_spaced(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|b| format!("{b:02X}"))
        .collect::<Vec<_>>()
        .join(" ")
}

fn opt_str_json(value: Option<&str>) -> String {
    match value {
        Some(s) => format!("\"{}\"", esc(s)),
        None => "null".to_string(),
    }
}

fn opt_hex_json(id: Option<u32>) -> String {
    match id {
        Some(v) => format!("\"0x{v:X}\""),
        None => "null".to_string(),
    }
}

fn macro_run_json(
    run: &MacroRun,
    brand: &BrandProfile,
    file: &str,
    mode: SafetyMode,
    ecu_name: &str,
) -> String {
    let steps: Vec<String> = run
        .steps
        .iter()
        .map(|s| {
            format!(
                "{{\"index\":{},\"name\":\"{}\",\"request_id\":{},\"tx\":{},\"response_id\":{},\"response\":{},\"ok\":{},\"error\":{},\"failure_allowed\":{},\"saved_as\":{},\"elapsed_ms\":{}}}",
                s.index,
                esc(&s.name),
                opt_hex_json(s.request_id),
                s.tx.as_deref()
                    .map(|b| format!("\"{}\"", hex_spaced(b)))
                    .unwrap_or_else(|| "null".into()),
                opt_hex_json(s.response_id),
                s.response
                    .as_deref()
                    .map(|b| format!("\"{}\"", hex_spaced(b)))
                    .unwrap_or_else(|| "null".into()),
                s.ok,
                opt_str_json(s.error.as_deref()),
                s.failure_allowed,
                opt_str_json(s.saved_as.as_deref()),
                s.elapsed_ms
            )
        })
        .collect();
    let failed_index = run.steps.iter().position(|s| !s.ok);
    let failed_json = match failed_index {
        Some(i) => format!(
            "{{\"index\":{},\"name\":\"{}\"}}",
            run.steps[i].index,
            esc(&run.steps[i].name)
        ),
        None => "null".to_string(),
    };
    format!(
        "{{\"command\":\"macro\",\"brand\":\"{}\",\"ecu\":\"{}\",\"file\":\"{}\",\"name\":\"{}\",\"mode\":\"{}\",\"passed\":{},\"failed_step\":{},\"elapsed_ms\":{},\"steps\":[{}]}}",
        esc(brand.id),
        esc(ecu_name),
        esc(file),
        esc(&run.name),
        mode.as_str(),
        run.passed,
        failed_json,
        run.elapsed_ms,
        steps.join(",")
    )
}

fn parse_pid_list(raw: &str) -> Result<Vec<u8>> {
    let mut pids = Vec::new();
    for part in raw.split(',') {
        let part = part.trim();
        if part.is_empty() {
            continue;
        }
        let pid = u8::from_str_radix(strip_hex(part), 16).map_err(|_| {
            Error::Protocol(format!("bad pid '{part}' (expected hex byte, e.g. 0C)"))
        })?;
        pids.push(pid);
    }
    if pids.is_empty() {
        return Err(Error::Protocol("at least one PID is required".into()));
    }
    Ok(pids)
}

fn parse_signal_list(raw: &str) -> Result<Vec<&'static SignalDef<'static>>> {
    if raw.trim().eq_ignore_ascii_case("all") {
        return Ok(signals::SIGNAL_CATALOG.iter().collect());
    }
    let mut out: Vec<&'static SignalDef<'static>> = Vec::new();
    let push = |def: &'static SignalDef<'static>, out: &mut Vec<&'static SignalDef<'static>>| {
        if !out.iter().any(|d| d.did == def.did && d.name == def.name) {
            out.push(def);
        }
    };
    for part in raw.split(',') {
        let part = part.trim();
        if part.is_empty() {
            continue;
        }
        if let Some(def) = signals::SIGNAL_CATALOG
            .iter()
            .find(|s| s.name.eq_ignore_ascii_case(part))
        {
            push(def, &mut out);
            continue;
        }
        match u16::from_str_radix(strip_hex(part), 16) {
            Ok(did) => {
                let defs = signals::signals_for_did(did);
                if defs.is_empty() {
                    return Err(Error::Protocol(format!(
                        "unknown signal DID '{part}' (try: signals)"
                    )));
                }
                for def in defs {
                    push(def, &mut out);
                }
            }
            Err(_) => {
                return Err(Error::Protocol(format!(
                    "bad signal '{part}' (expected DID hex like 2001 or a signal name)"
                )))
            }
        }
    }
    if out.is_empty() {
        return Err(Error::Protocol("at least one signal is required".into()));
    }
    Ok(out)
}

fn parse_samples(raw: Option<&String>) -> Result<u32> {
    let samples = match raw {
        Some(raw) => raw
            .parse::<u32>()
            .map_err(|_| Error::Protocol(format!("bad sample count '{raw}'")))?,
        None => 1,
    };
    if samples == 0 {
        return Err(Error::Protocol("sample count must be >= 1".into()));
    }
    Ok(samples)
}

fn sample_delay(parsed: &Parsed, index: u32) -> Result<()> {
    if index > 0 && parsed.interval_ms > 0 {
        if parsed.interval_ms > 3_600_000 {
            return Err(Error::Protocol("--interval-ms is too large".into()));
        }
        std::thread::sleep(std::time::Duration::from_millis(parsed.interval_ms));
    }
    Ok(())
}

fn now_ms() -> u128 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0)
}

fn pid_reading_json(r: &PidReading) -> String {
    let value = match r.value {
        Some(v) if v.is_finite() => format!("{v}"),
        _ => "null".to_string(),
    };
    format!(
        "{{\"pid\":\"0x{:02X}\",\"name\":\"{}\",\"value\":{},\"unit\":\"{}\",\"text\":\"{}\",\"raw\":\"{}\"}}",
        r.pid,
        esc(r.name),
        value,
        esc(r.unit),
        esc(&r.text),
        hex(&r.raw)
    )
}

/// Load the ddt4all OEM catalog, honouring `--oem-cache` / `--no-oem-cache`.
fn load_oem(parsed: &Parsed, dir: &str) -> Result<OemCatalog> {
    if parsed.oem_cache_off {
        OemCatalog::load_readonly(dir, parsed.oem_cache.as_deref())
    } else {
        OemCatalog::load(dir, parsed.oem_cache.as_deref())
    }
}

/// Load an Automotive-9 directory (or file) and merge the brand's local
/// flexible-format DTC JSONs (`<parent-of-auto9>/<slug>/dtc` or
/// `data/<slug>/dtc`) under `local_manufacturer`.
fn truncate_text(text: &str, max_chars: usize) -> String {
    let trimmed = text.trim();
    if trimmed.chars().count() <= max_chars {
        return trimmed.to_string();
    }
    let mut out: String = trimmed.chars().take(max_chars).collect();
    out.push('…');
    out
}

fn decode_wican_hex_bytes(raw: &str) -> Result<Vec<u8>> {
    let cleaned: String = raw
        .trim()
        .trim_start_matches("0x")
        .trim_start_matches("0X")
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '_')
        .collect();
    if !cleaned.len().is_multiple_of(2) || !cleaned.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(Error::Protocol(format!(
            "invalid hex bytes '{raw}' (expected even number of hex digits)"
        )));
    }
    (0..cleaned.len())
        .step_by(2)
        .map(|i| {
            u8::from_str_radix(&cleaned[i..i + 2], 16)
                .map_err(|e| Error::Protocol(format!("invalid hex bytes '{raw}': {e}")))
        })
        .collect()
}

fn wican_stats_json(stats: &openlaunch_core::wican_profiles::WicanStats) -> Json {
    Json::Object(vec![
        ("cars".into(), Json::Number(stats.cars as f64)),
        ("pids".into(), Json::Number(stats.pids as f64)),
        ("parameters".into(), Json::Number(stats.parameters as f64)),
        ("pid_inits".into(), Json::Number(stats.pid_inits as f64)),
        (
            "cars_with_filters".into(),
            Json::Number(stats.cars_with_filters as f64),
        ),
        ("filters".into(), Json::Number(stats.filters as f64)),
        (
            "filter_parameters".into(),
            Json::Number(stats.filter_parameters as f64),
        ),
        (
            "unique_expressions".into(),
            Json::Number(stats.unique_expressions as f64),
        ),
        (
            "binary_sensors".into(),
            Json::Number(stats.binary_sensors as f64),
        ),
        (
            "class_counts".into(),
            Json::Object(
                stats
                    .class_counts
                    .iter()
                    .map(|(k, v)| (k.clone(), Json::Number(*v as f64)))
                    .collect(),
            ),
        ),
    ])
}


fn resolve_marked_dir(
    root: &str,
    rels: &[&str],
    markers: &[&str],
    label: &str,
) -> Result<String> {
    let base = std::path::Path::new(root);
    if !base.is_dir() {
        return Err(Error::Io(format!("stat {root}: not a directory")));
    }
    let has_marker = |dir: &std::path::Path| markers.iter().any(|m| dir.join(m).exists());
    if has_marker(base) {
        return Ok(root.to_string());
    }
    for rel in rels {
        let candidate = base.join(rel);
        if candidate.is_dir() && has_marker(&candidate) {
            return Ok(candidate.to_string_lossy().into_owned());
        }
    }
    Err(Error::Io(format!("{label} not found under {root}")))
}

fn load_auto9_for_brand(
    auto9_dir: &str,
    slug: &str,
    local_manufacturer: &str,
) -> Result<openlaunch_core::automotive9::Auto9Db> {
    let mut db = openlaunch_core::automotive9::Auto9Db::load(auto9_dir)?;
    let auto_path = std::path::Path::new(auto9_dir);
    let mut candidates: Vec<std::path::PathBuf> = Vec::new();
    if let Some(parent) = auto_path.parent() {
        candidates.push(parent.join(slug).join("dtc"));
    }
    candidates.push(std::path::Path::new("data").join(slug).join("dtc"));
    for candidate in candidates {
        if candidate.is_dir() {
            let _ = db.merge_local_dtc_dir(
                local_manufacturer,
                &candidate.to_string_lossy(),
            )?;
            break;
        }
    }
    Ok(db)
}

fn opt_hex_value(v: Option<u32>, width: usize) -> Json {
    match v {
        Some(n) => Json::String(format!("0x{n:0width$X}", width = width)),
        None => Json::Null,
    }
}

fn oem_groups_json(cat: &OemCatalog) -> Json {
    let groups = [
        OemGroup::Renault,
        OemGroup::Dacia,
        OemGroup::Nissan,
        OemGroup::Mercedes,
        OemGroup::Lada,
        OemGroup::Training,
    ];
    Json::Array(
        groups
            .iter()
            .map(|group| {
                let members: Vec<&OemProject> = cat
                    .projects
                    .iter()
                    .filter(|p| p.group == *group)
                    .collect();
                let vehicles = members.iter().filter(|p| !p.training).count();
                let training = members.iter().filter(|p| p.training).count();
                let matched_vehicles = members
                    .iter()
                    .filter(|p| !p.training && p.matched())
                    .count();
                let mut files: std::collections::BTreeSet<&str> =
                    std::collections::BTreeSet::new();
                for project in &members {
                    if !project.training {
                        for file in &project.ecu_files {
                            files.insert(file.as_str());
                        }
                    }
                }
                Json::Object(vec![
                    ("id".into(), Json::String(group.id().to_string())),
                    (
                        "display".into(),
                        Json::String(group.display().to_string()),
                    ),
                    ("vehicles".into(), Json::Number(vehicles as f64)),
                    ("training".into(), Json::Number(training as f64)),
                    (
                        "matched_vehicles".into(),
                        Json::Number(matched_vehicles as f64),
                    ),
                    ("ecu_files".into(), Json::Number(files.len() as f64)),
                    (
                        "brand_pack".into(),
                        match group.brand_pack() {
                            Some(pack) => Json::String(pack.to_string()),
                            None => Json::Null,
                        },
                    ),
                ])
            })
            .collect(),
    )
}

/// Compact OEM catalog JSON used by `brands --oem-dir`.
fn oem_catalog_json(cat: &OemCatalog) -> Json {
    let real = cat.real_projects();
    let training = cat.training_projects().len();
    let matched = real.iter().filter(|p| p.matched()).count();
    Json::Object(vec![
        ("source".into(), Json::String(cat.root.clone())),
        ("cache_hit".into(), Json::Bool(cat.cache_hit)),
        (
            "cache_path".into(),
            match &cat.cache_path {
                Some(p) => Json::String(p.clone()),
                None => Json::Null,
            },
        ),
        (
            "projects_total".into(),
            Json::Number(cat.projects_total as f64),
        ),
        ("has_all_project".into(), Json::Bool(cat.has_all_project)),
        (
            "manifest".into(),
            Json::Object(vec![
                ("present".into(), Json::Bool(cat.manifest_present)),
                (
                    "entries".into(),
                    Json::Number(cat.manifest_entries as f64),
                ),
            ]),
        ),
        ("vehicles_total".into(), Json::Number(real.len() as f64)),
        ("training_total".into(), Json::Number(training as f64)),
        ("matched_vehicles".into(), Json::Number(matched as f64)),
        ("groups".into(), oem_groups_json(cat)),
        (
            "vehicles".into(),
            Json::Array(real.iter().map(|p| p.to_compact_json()).collect()),
        ),
    ])
}

/// Full `oem-stats` JSON: catalog totals + ECU file aggregates.
fn oem_stats_json(cat: &OemCatalog, parsed: &Parsed) -> Json {
    let real = cat.real_projects();
    let training = cat.training_projects().len();
    let matched = real.iter().filter(|p| p.matched()).count();
    let requests: usize = cat.ecus.iter().map(|e| e.request_count).sum();
    let data: usize = cat.ecus.iter().map(|e| e.data_count).sum();
    let services: usize = cat.ecus.iter().map(|e| e.service_count).sum();
    let did_reads: usize = cat.ecus.iter().map(|e| e.did_read_count).sum();
    let auto_idents: usize = cat.ecus.iter().map(|e| e.auto_idents.len()).sum();
    let total_bytes: u64 = cat.ecus.iter().map(|e| e.byte_size).sum();
    let with_requests = cat.ecus.iter().filter(|e| e.request_count > 0).count();
    let mut by_protocol: std::collections::BTreeMap<String, usize> =
        std::collections::BTreeMap::new();
    for ecu in &cat.ecus {
        let key = if ecu.protocol.is_empty() {
            "(none)".to_string()
        } else {
            ecu.protocol.clone()
        };
        *by_protocol.entry(key).or_insert(0) += 1;
    }
    let protocols: Vec<Json> = by_protocol
        .iter()
        .map(|(protocol, files)| {
            Json::Object(vec![
                ("protocol".into(), Json::String(protocol.clone())),
                ("files".into(), Json::Number(*files as f64)),
            ])
        })
        .collect();
    Json::Object(vec![
        ("command".into(), Json::String("oem-stats".into())),
        ("root".into(), Json::String(cat.root.clone())),
        (
            "cache_path".into(),
            match &cat.cache_path {
                Some(p) => Json::String(p.clone()),
                None => Json::Null,
            },
        ),
        ("cache_hit".into(), Json::Bool(cat.cache_hit)),
        ("cache_written".into(), Json::Bool(cat.cache_written)),
        ("cache_enabled".into(), Json::Bool(!parsed.oem_cache_off)),
        (
            "projects_total".into(),
            Json::Number(cat.projects_total as f64),
        ),
        ("has_all_project".into(), Json::Bool(cat.has_all_project)),
        (
            "manifest".into(),
            Json::Object(vec![
                ("present".into(), Json::Bool(cat.manifest_present)),
                (
                    "entries".into(),
                    Json::Number(cat.manifest_entries as f64),
                ),
            ]),
        ),
        ("vehicles_total".into(), Json::Number(real.len() as f64)),
        ("training_total".into(), Json::Number(training as f64)),
        ("matched_vehicles".into(), Json::Number(matched as f64)),
        ("groups".into(), oem_groups_json(cat)),
        (
            "ecu_files".into(),
            Json::Object(vec![
                ("count".into(), Json::Number(cat.ecus.len() as f64)),
                (
                    "skipped".into(),
                    Json::Number(cat.skipped_files.len() as f64),
                ),
                (
                    "skipped_files".into(),
                    Json::Array(
                        cat.skipped_files
                            .iter()
                            .map(|f| Json::String(f.clone()))
                            .collect(),
                    ),
                ),
                ("bytes".into(), Json::Number(total_bytes as f64)),
                (
                    "with_requests".into(),
                    Json::Number(with_requests as f64),
                ),
                ("requests".into(), Json::Number(requests as f64)),
                ("data".into(), Json::Number(data as f64)),
                ("services".into(), Json::Number(services as f64)),
                ("did_reads".into(), Json::Number(did_reads as f64)),
                ("auto_idents".into(), Json::Number(auto_idents as f64)),
                ("by_protocol".into(), Json::Array(protocols)),
            ]),
        ),
        (
            "vehicles".into(),
            Json::Array(real.iter().map(|p| p.to_compact_json()).collect()),
        ),
    ])
}

/// External Renault/Dacia data summary (OBDb signalsets, CanZE CSVs,
/// Caruspex files) for `oem-renault ... <renault_data_dir>`.
fn oem_renault_external_json(ext_dir: &str) -> Result<Json> {
    let root = std::path::Path::new(ext_dir);
    let canze = if root.join("canze").is_dir() {
        match openlaunch_core::oem_renault::parse_canze_dir(
            &root.join("canze").to_string_lossy(),
        ) {
            Ok(summary) => summary.to_json(),
            Err(e) => Json::String(format!("error: {e}")),
        }
    } else {
        Json::Null
    };
    let obdb: Vec<Json> = root
        .join("obdb")
        .is_dir()
        .then(|| openlaunch_core::oem_renault::load_renault_obdb(&root.to_string_lossy()))
        .transpose()?
        .map(|repos| repos.iter().map(|r| r.to_json()).collect())
        .unwrap_or_default();
    let caruspex_files = if root.join("caruspex").is_dir() {
        std::fs::read_dir(root.join("caruspex"))
            .map(|it| {
                it.filter_map(|e| e.ok())
                    .filter(|e| e.path().is_file())
                    .count()
            })
            .unwrap_or(0)
    } else {
        0
    };
    Ok(Json::Object(vec![
        ("dir".into(), Json::String(ext_dir.to_string())),
        ("canze".into(), canze),
        ("obdb".into(), Json::Array(obdb)),
        (
            "caruspex_files".into(),
            Json::Number(caruspex_files as f64),
        ),
    ]))
}

fn unified_db_path(parsed: &Parsed) -> Option<std::path::PathBuf> {
    if let Some(path) = &parsed.unified_db {
        Some(std::path::PathBuf::from(path))
    } else {
        openlaunch_core::unified_db::default_db_path()
    }
}

fn open_unified_auto(parsed: &Parsed) -> Option<UnifiedDb> {
    unified_db_path(parsed).and_then(|path| UnifiedDb::open_read_only(&path).ok())
}

fn unified_wrap(action: &str, path: &str, result: Json) -> String {
    json::stringify(&Json::Object(vec![
        ("command".into(), Json::String("unified".into())),
        ("action".into(), Json::String(action.into())),
        ("path".into(), Json::String(path.into())),
        ("vehicle_verified".into(), Json::Bool(false)),
        ("result".into(), result),
    ]))
}

/// Resolve the local `data/` root used for the 2 ms stale-data check.
fn data_dir_for_parsed(parsed: &Parsed) -> std::path::PathBuf {
    if let Some(value) = std::env::var_os("OPENLAUNCH_DATA_DIR") {
        if !value.is_empty() {
            return std::path::PathBuf::from(value);
        }
    }
    if let Some(db) = unified_db_path(parsed) {
        if let Some(parent) = db.parent() {
            if parent.file_name().and_then(|n| n.to_str()) == Some("data") && parent.is_dir() {
                return parent.to_path_buf();
            }
        }
    }
    let cwd_data = std::path::PathBuf::from("data");
    if cwd_data.is_dir() {
        return cwd_data;
    }
    unified_db_path(parsed)
        .and_then(|p| p.parent().map(|p| p.to_path_buf()))
        .unwrap_or(cwd_data)
}

fn stale_warning_from_freshness(fresh: &DataFreshness) -> Option<String> {
    if fresh.stale {
        Some(
            fresh
                .warning
                .clone()
                .unwrap_or_else(|| "new or modified data folders detected; run data-sync".into()),
        )
    } else {
        None
    }
}

fn stale_warning_for_db(db: &UnifiedDb, parsed: &Parsed) -> Option<String> {
    let dir = data_dir_for_parsed(parsed);
    db.check_data_freshness(&dir)
        .ok()
        .and_then(|fresh| stale_warning_from_freshness(&fresh))
}

fn stale_warning_for_parsed(parsed: &Parsed) -> Option<String> {
    let db = open_unified_auto(parsed)?;
    stale_warning_for_db(&db, parsed)
}

fn stale_warning_json(parsed: &Parsed) -> String {
    match stale_warning_for_parsed(parsed) {
        Some(warning) => json::quote(&warning),
        None => "null".to_string(),
    }
}

fn search_command(parsed: &Parsed, args: &[String]) -> Result<String> {
    let mut query: Option<String> = None;
    let mut brand_filter: Option<String> = None;
    let mut kind_filter: Option<String> = None;
    let mut limit: Option<usize> = None;
    let mut i = 1usize;
    while i < args.len() {
        let token = &args[i];
        if token == "--brand" {
            let val = args.get(i + 1).ok_or_else(|| {
                Error::Protocol("missing value for --brand".into())
            })?;
            brand_filter = Some(val.clone());
            i += 2;
        } else if let Some(val) = token.strip_prefix("--brand=") {
            brand_filter = Some(val.to_string());
            i += 1;
        } else if token == "--kind" {
            let val = args.get(i + 1).ok_or_else(|| {
                Error::Protocol("missing value for --kind".into())
            })?;
            kind_filter = Some(val.clone());
            i += 2;
        } else if let Some(val) = token.strip_prefix("--kind=") {
            kind_filter = Some(val.to_string());
            i += 1;
        } else if token == "--limit" {
            let val = args.get(i + 1).ok_or_else(|| {
                Error::Protocol("missing value for --limit".into())
            })?;
            limit = Some(
                val.parse::<usize>()
                    .map_err(|_| Error::Protocol(format!("bad --limit '{val}'")))?,
            );
            i += 2;
        } else if let Some(val) = token.strip_prefix("--limit=") {
            limit = Some(
                val.parse::<usize>()
                    .map_err(|_| Error::Protocol(format!("bad --limit '{val}'")))?,
            );
            i += 1;
        } else if token.starts_with("--") {
            return Err(Error::Protocol(format!("unknown search flag '{token}'")));
        } else if query.is_none() {
            query = Some(token.clone());
            i += 1;
        } else {
            // Allow multi-word unquoted queries.
            let current = query.take().unwrap_or_default();
            query = Some(format!("{current} {token}"));
            i += 1;
        }
    }
    let query = query.ok_or_else(|| Error::Protocol(format!("missing search query\n{USAGE}")))?;
    let kind_filter = kind_filter.or_else(|| parsed.oem_kind.clone());
    let limit = limit.or(parsed.oem_limit).unwrap_or(10).clamp(1, 500);
    let path = unified_db_path(parsed)
        .ok_or_else(|| Error::Protocol("unified SQLite database not found (set --unified-db or place data/openlaunch_unified.sqlite)".into()))?;
    let db = UnifiedDb::open_read_only(&path)?;
    let hits = db.search_unified(&query, brand_filter.as_deref(), kind_filter.as_deref(), limit)?;
    let rows: Vec<Json> = hits.iter().map(|h| h.to_json()).collect();
    let count = rows.len();
    let fresh_json = match db.check_data_freshness(&data_dir_for_parsed(parsed)) {
        Ok(f) => f.to_json(),
        Err(e) => Json::Object(vec![
            ("stale".into(), Json::Bool(false)),
            ("error".into(), Json::String(e.to_string())),
        ]),
    };
    let warning = stale_warning_for_db(&db, parsed);
    Ok(json::stringify(&Json::Object(vec![
        ("command".into(), Json::String("search".into())),
        ("query".into(), Json::String(query)),
        (
            "brand".into(),
            brand_filter.map(Json::String).unwrap_or(Json::Null),
        ),
        (
            "kind".into(),
            kind_filter.map(Json::String).unwrap_or(Json::Null),
        ),
        ("limit".into(), Json::Number(limit as f64)),
        ("count".into(), Json::Number(count as f64)),
        (
            "stale_data_warning".into(),
            warning.map(Json::String).unwrap_or(Json::Null),
        ),
        ("freshness".into(), fresh_json),
        ("vehicle_verified".into(), Json::Bool(false)),
        ("results".into(), Json::Array(rows)),
    ])))
}

fn data_status_command(parsed: &Parsed) -> Result<String> {
    let path = unified_db_path(parsed)
        .ok_or_else(|| Error::Protocol("unified SQLite database not found (set --unified-db or place data/openlaunch_unified.sqlite)".into()))?;
    let db = UnifiedDb::open_read_only(&path)?;
    let ledger = db.ledger_summary()?;
    let data_dir = data_dir_for_parsed(parsed);
    let freshness = db.check_data_freshness(&data_dir)?;
    let file_ledger = db.file_ledger_summary_with_data_dir(&data_dir)?;
    let warning = stale_warning_from_freshness(&freshness);
    Ok(json::stringify(&Json::Object(vec![
        ("command".into(), Json::String("data-status".into())),
        (
            "path".into(),
            Json::String(path.to_string_lossy().into_owned()),
        ),
        ("ledger".into(), ledger.to_json()),
        ("file_ledger".into(), file_ledger.to_json()),
        ("freshness".into(), freshness.to_json()),
        (
            "unlinked_data".into(),
            Json::Number(ledger.unlinked_data as f64),
        ),
        (
            "stale_data_warning".into(),
            warning.map(Json::String).unwrap_or(Json::Null),
        ),
        ("vehicle_verified".into(), Json::Bool(false)),
    ])))
}

fn topology_command(parsed: &Parsed, args: &[String]) -> Result<String> {
    let raw_brand = args
        .get(1)
        .ok_or_else(|| Error::Protocol(format!("missing brand\n{USAGE}")))?;
    let path = unified_db_path(parsed).ok_or_else(|| {
        Error::Protocol(
            "unified SQLite database not found (set --unified-db or place data/openlaunch_unified.sqlite)".into(),
        )
    })?;
    if !path.is_file() {
        return Err(Error::Protocol(
            "unified SQLite database not found (set --unified-db or place data/openlaunch_unified.sqlite)".into(),
        ));
    }
    let db = UnifiedDb::open_read_only(&path).map_err(|e| {
        Error::Protocol(format!(
            "cannot open unified SQLite database {}: {e}",
            path.display()
        ))
    })?;
    let rows = db.ecu_topology_for_brand(raw_brand)?;
    let ecus: Vec<Json> = rows.iter().map(|row| row.to_json()).collect();
    let warning = stale_warning_for_db(&db, parsed);
    Ok(json::stringify(&Json::Object(vec![
        ("command".into(), Json::String("topology".into())),
        (
            "brand".into(),
            Json::String(raw_brand.trim().to_ascii_lowercase()),
        ),
        (
            "topology_source".into(),
            Json::String("unified_db".into()),
        ),
        ("vehicle_verified".into(), Json::Bool(false)),
        ("count".into(), Json::Number(rows.len() as f64)),
        ("ecus".into(), Json::Array(ecus.clone())),
        ("rows".into(), Json::Array(ecus)),
        (
            "stale_data_warning".into(),
            warning.map(Json::String).unwrap_or(Json::Null),
        ),
    ])))
}

fn data_sync_command(parsed: &Parsed, args: &[String]) -> Result<String> {
    let strict = args.iter().skip(1).any(|a| a == "--strict");
    let script = if Path::new("tools/sync_data.py").is_file() {
        std::path::PathBuf::from("tools/sync_data.py")
    } else {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tools/sync_data.py")
    };
    let python = std::env::var("PYTHON").unwrap_or_else(|_| "python3".to_string());
    let mut cmd = std::process::Command::new(python);
    cmd.arg(&script);
    if strict {
        cmd.arg("--strict");
    }
    let output = cmd
        .output()
        .map_err(|e| Error::Io(format!("failed to launch data-sync: {e}")))?;
    let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
    if !output.status.success() {
        return Err(Error::Protocol(format!(
            "data-sync failed (exit {:?}): {}{}",
            output.status.code(),
            stdout.trim(),
            if stderr.trim().is_empty() {
                String::new()
            } else {
                format!(" | {}", stderr.trim())
            }
        )));
    }
    let _ = parsed;
    Ok(json::stringify(&Json::Object(vec![
        ("command".into(), Json::String("data-sync".into())),
        ("strict".into(), Json::Bool(strict)),
        ("ok".into(), Json::Bool(true)),
        ("output".into(), Json::String(stdout)),
        ("stderr".into(), Json::String(stderr)),
        ("vehicle_verified".into(), Json::Bool(false)),
    ])))
}

fn byo_import_command(parsed: &Parsed, args: &[String]) -> Result<String> {
    let _ = parsed;
    let script = if Path::new("tools/byo_import.py").is_file() {
        PathBuf::from("tools/byo_import.py")
    } else {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tools/byo_import.py")
    };
    if !script.is_file() {
        return Err(Error::Io(format!(
            "byo-import script not found at {}",
            script.display()
        )));
    }
    let python = std::env::var("PYTHON").unwrap_or_else(|_| "python3".to_string());
    let mut cmd = std::process::Command::new(python);
    cmd.arg("-B").arg(&script);
    for arg in args.iter().skip(1) {
        cmd.arg(arg);
    }
    let output = cmd
        .output()
        .map_err(|e| Error::Io(format!("failed to launch byo-import: {e}")))?;
    let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
    if !output.status.success() {
        let detail = if !stderr.trim().is_empty() {
            stderr.trim().to_string()
        } else {
            stdout.trim().to_string()
        };
        return Err(Error::Protocol(format!(
            "byo-import failed (exit {:?}): {detail}",
            output.status.code()
        )));
    }
    let parsed_json = json::parse(stdout.trim()).map_err(|e| {
        Error::Protocol(format!(
            "byo-import returned invalid JSON: {e}: {}",
            stdout.trim()
        ))
    })?;
    let entries = parsed_json
        .as_object()
        .ok_or_else(|| Error::Protocol("byo-import JSON output is not an object".into()))?
        .to_vec();
    let mut fields: Vec<(String, Json)> = vec![
        ("command".into(), Json::String("byo-import".into())),
        ("ok".into(), Json::Bool(true)),
        (
            "script".into(),
            Json::String(script.to_string_lossy().into_owned()),
        ),
        ("vehicle_verified".into(), Json::Bool(false)),
        ("result".into(), parsed_json.clone()),
    ];
    for (key, value) in entries {
        if matches!(key.as_str(), "command" | "ok" | "vehicle_verified" | "error") {
            continue;
        }
        if !fields.iter().any(|(existing, _)| existing == &key) {
            fields.push((key, value));
        }
    }
    Ok(json::stringify(&Json::Object(fields)))
}

fn verify_session_command(parsed: &Parsed, args: &[String]) -> Result<String> {
    let path = args
        .get(1)
        .ok_or_else(|| Error::Protocol(format!("missing session .jsonl path\n{USAGE}")))?;
    let session_path = Path::new(path);
    if !session_path.is_file() {
        return Err(Error::Io(format!("session log not found: {path}")));
    }
    let db_path = unified_db_path(parsed);
    let report =
        openlaunch_core::session_log::verify_session_file(session_path, db_path.as_deref())?;
    let mut fields: Vec<(String, Json)> = vec![
        ("command".into(), Json::String("verify-session".into())),
        ("mode".into(), Json::String(parsed.mode.as_str().into())),
        ("path".into(), Json::String(path.clone())),
        ("read_only".into(), Json::Bool(true)),
        ("vehicle_verified".into(), Json::Bool(false)),
    ];
    if let Json::Object(entries) = report.to_json() {
        for (key, value) in entries {
            if matches!(key.as_str(), "path" | "read_only" | "vehicle_verified") {
                continue;
            }
            fields.push((key, value));
        }
    }
    Ok(json::stringify(&Json::Object(fields)))
}

fn run_unified_cmd(args: &[String]) -> Result<String> {
    let path = args
        .get(1)
        .ok_or_else(|| Error::Protocol(format!("missing sqlite_path\n{USAGE}")))?;
    let db = UnifiedDb::open_read_only(std::path::Path::new(path))?;
    let action = args.get(2).map(String::as_str).unwrap_or("stats");
    match action {
        "stats" => {
            let stats = db.stats()?;
            Ok(unified_wrap("stats", path, stats.to_json()))
        }
        "search" => {
            let q = args
                .get(3)
                .ok_or_else(|| Error::Protocol(format!("missing search query\n{USAGE}")))?;
            let limit = match args.get(4) {
                Some(raw) => raw.parse::<usize>().map_err(|_| {
                    Error::Protocol(format!("bad search limit '{raw}'"))
                })?,
                None => 10,
            };
            let hits = db.search_fts(q, limit)?;
            let rows: Vec<Json> = hits.iter().map(|h| h.to_json()).collect();
            let count = rows.len();
            Ok(unified_wrap(
                "search",
                path,
                Json::Object(vec![
                    ("count".into(), Json::Number(count as f64)),
                    ("results".into(), Json::Array(rows)),
                ]),
            ))
        }
        "dtc" => {
            let code = args
                .get(3)
                .ok_or_else(|| Error::Protocol(format!("missing DTC code\n{USAGE}")))?;
            let brand_filter = args.get(4).map(String::as_str);
            let rows = db.lookup_dtc(code, brand_filter)?;
            let serialized: Vec<Json> = rows.iter().map(|r| r.to_json()).collect();
            let count = serialized.len();
            Ok(unified_wrap(
                "dtc",
                path,
                Json::Object(vec![
                    ("count".into(), Json::Number(count as f64)),
                    ("results".into(), Json::Array(serialized)),
                ]),
            ))
        }
        "vehicle" => {
            let brand = args
                .get(3)
                .ok_or_else(|| Error::Protocol(format!("missing brand\n{USAGE}")))?;
            let summary = db.vehicle_summary(brand)?;
            Ok(unified_wrap("vehicle", path, summary.to_json()))
        }
        "proxi" => {
            let byte = match args.get(3) {
                Some(raw) => {
                    let parsed_byte = if let Some(hex) =
                        raw.strip_prefix("0x").or_else(|| raw.strip_prefix("0X"))
                    {
                        u8::from_str_radix(hex, 16)
                    } else if raw.chars().all(|c| c.is_ascii_digit()) {
                        raw.parse::<u8>()
                    } else {
                        u8::from_str_radix(raw, 16)
                    };
                    Some(parsed_byte.map_err(|_| {
                        Error::Protocol(format!("bad proxi byte '{raw}' (0..255 or 0x00..0xFF)"))
                    })?)
                }
                None => None,
            };
            let rows = db.proxi_bytes(byte)?;
            let serialized: Vec<Json> = rows.iter().map(|r| r.to_json()).collect();
            let count = serialized.len();
            Ok(unified_wrap(
                "proxi",
                path,
                Json::Object(vec![
                    ("count".into(), Json::Number(count as f64)),
                    ("results".into(), Json::Array(serialized)),
                ]),
            ))
        }
        "routines" => {
            let brand_filter = args.get(3).map(String::as_str);
            let rows = db.routines_for(brand_filter)?;
            let serialized: Vec<Json> = rows.iter().map(|r| r.to_json()).collect();
            let count = serialized.len();
            Ok(unified_wrap(
                "routines",
                path,
                Json::Object(vec![
                    ("count".into(), Json::Number(count as f64)),
                    ("results".into(), Json::Array(serialized)),
                ]),
            ))
        }
        "seedkey" => {
            let ecu = args
                .get(3)
                .ok_or_else(|| Error::Protocol(format!("missing seedkey ECU\n{USAGE}")))?;
            let rows = db.seedkeys_for(ecu)?;
            let serialized: Vec<Json> = rows.iter().map(|r| r.to_json()).collect();
            let count = serialized.len();
            Ok(unified_wrap(
                "seedkey",
                path,
                Json::Object(vec![
                    ("count".into(), Json::Number(count as f64)),
                    ("results".into(), Json::Array(serialized)),
                ]),
            ))
        }
        "wmi" => {
            let vin = args
                .get(3)
                .ok_or_else(|| Error::Protocol(format!("missing VIN/WMI\n{USAGE}")))?;
            let row = db.wmi_lookup(vin)?;
            let result = match row {
                Some(r) => Json::Object(vec![
                    ("found".into(), Json::Bool(true)),
                    ("result".into(), r.to_json()),
                ]),
                None => Json::Object(vec![("found".into(), Json::Bool(false))]),
            };
            Ok(unified_wrap("wmi", path, result))
        }
        other => Err(Error::Protocol(format!(
            "unknown unified action '{other}' (stats|search|dtc|vehicle|proxi|routines|seedkey|wmi)"
        ))),
    }
}

/// Brand-pack profile used as the live-db transport/fallback context.
fn live_db_profile(raw_brand: &str) -> &'static BrandProfile {
    let key = raw_brand.trim().to_lowercase();
    if let Some(profile) = by_id(&key) {
        return profile;
    }
    let compact: String = key
        .chars()
        .filter(|ch| !matches!(ch, '-' | '_' | ' '))
        .collect();
    let alias = match compact.as_str() {
        "vw" | "vws" | "vag" | "volkswagen" => "vag",
        "alfa" | "alfaromeo" | "fiat" | "stellantis" | "lancia" => "fiat",
        "dacia" | "renault" => "renault",
        "psa" | "peugeot" | "citroen" | "ds" | "opel" | "vauxhall" | "gm" => "opel",
        "mb" | "merc" | "mercedes" | "mercedesbenz" => "mercedes",
        "bimmer" | "bmw" | "mini" => "bmw",
        "toyota" | "lexus" => "toyota",
        "hyundai" | "kia" | "genesis" => "hyundai",
        "ford" | "mazda" => "ford",
        _ => "",
    };
    if !alias.is_empty() {
        if let Some(profile) = by_id(alias) {
            return profile;
        }
    }
    &BRANDS[0]
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct LiveDbRequest {
    protocol: &'static str,
    service: u8,
    identifier: u16,
    payload: Vec<u8>,
}

impl LiveDbRequest {
    fn did_label(&self) -> String {
        if self.protocol == "KWP" {
            format!("0x{:02X}", self.identifier as u8)
        } else {
            format!("0x{:04X}", self.identifier)
        }
    }
}

fn live_hex_token_from_whole(candidate: &str) -> Option<String> {
    let trimmed = candidate.trim();
    if trimmed.is_empty() {
        return None;
    }
    let digits = strip_hex(trimmed);
    if digits.is_empty() || !digits.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let upper = digits.to_ascii_uppercase();
    if matches!(upper.len(), 2 | 4) || (upper.len() == 6 && upper.starts_with("22")) {
        Some(upper)
    } else {
        None
    }
}

fn live_hex_token_from_identifier(identifier: &str) -> Option<String> {
    if let Some(token) = live_hex_token_from_whole(identifier) {
        return Some(token);
    }
    let mut token4 = None;
    let mut token2 = None;
    for part in identifier.split(|c: char| !c.is_ascii_alphanumeric()) {
        let digits = strip_hex(part);
        if digits.is_empty() || !digits.chars().all(|c| c.is_ascii_hexdigit()) {
            continue;
        }
        let upper = digits.to_ascii_uppercase();
        match upper.len() {
            6 if upper.starts_with("22") => return Some(upper),
            4 if token4.is_none() => token4 = Some(upper),
            2 if token2.is_none() => token2 = Some(upper),
            _ => {}
        }
    }
    token4.or(token2)
}

fn live_row_mentions_kwp(row: &LiveDidRow) -> bool {
    if row.kind.to_ascii_lowercase().contains("kwp")
        || row.identifier.to_ascii_lowercase().contains("kwp")
        || row.extra.to_ascii_lowercase().contains("kwp")
    {
        return true;
    }
    let compact = |raw: &str| -> String {
        raw.chars()
            .filter(|c| !c.is_whitespace())
            .collect::<String>()
            .to_ascii_lowercase()
    };
    let extra = compact(&row.extra);
    let formula = compact(row.formula.as_deref().unwrap_or(""));
    [extra, formula].iter().any(|text| {
        text.contains("service_hex\":\"0x21")
            || text.contains("service_hex\":\"21\"")
            || text.contains("\"service\":\"0x21\"")
            || text.contains("\"service\":\"21\"")
            || text.contains("service=0x21")
            || text.contains("service=21")
    })
}

fn build_live_db_request(query: &str, row: &LiveDidRow) -> Result<LiveDbRequest> {
    let token = live_hex_token_from_whole(query)
        .or_else(|| live_hex_token_from_identifier(&row.identifier))
        .ok_or_else(|| {
            Error::Protocol(format!(
                "cannot determine DID/PID hex from identifier '{}'",
                row.identifier
            ))
        })?;
    let kwp_mentioned = live_row_mentions_kwp(row);
    if token.len() == 2 || (token.len() == 4 && kwp_mentioned) {
        let local_digits = if token.len() == 2 {
            token.as_str()
        } else {
            &token[2..]
        };
        let local_id = u8::from_str_radix(local_digits, 16)
            .map_err(|_| Error::Protocol(format!("bad KWP local id '{token}'")))?;
        return Ok(LiveDbRequest {
            protocol: "KWP",
            service: 0x21,
            identifier: u16::from(local_id),
            payload: vec![0x21, local_id],
        });
    }
    let did_digits = match token.len() {
        4 => token.as_str(),
        6 if token.starts_with("22") => &token[2..],
        _ => {
            return Err(Error::Protocol(format!(
                "cannot determine DID/PID hex from identifier '{}'",
                row.identifier
            )))
        }
    };
    let did = u16::from_str_radix(did_digits, 16)
        .map_err(|_| Error::Protocol(format!("bad UDS DID '{token}'")))?;
    Ok(LiveDbRequest {
        protocol: "UDS",
        service: 0x22,
        identifier: did,
        payload: vec![0x22, (did >> 8) as u8, (did & 0xFF) as u8],
    })
}

fn can_id_hex_digits(token: &str) -> Option<String> {
    let trimmed = token.trim();
    if trimmed.is_empty() {
        return None;
    }
    let mut candidate = trimmed;
    if candidate
        .get(..4)
        .is_some_and(|prefix| prefix.eq_ignore_ascii_case("ATSH"))
    {
        candidate = &candidate[4..];
    } else if candidate
        .get(..5)
        .is_some_and(|prefix| prefix.eq_ignore_ascii_case("ATCRA"))
    {
        candidate = &candidate[5..];
    }
    let digits = strip_hex(candidate);
    if digits.is_empty() || !digits.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    Some(digits.to_ascii_uppercase())
}

fn parse_live_can_header_token(token: &str) -> Option<u32> {
    let digits = can_id_hex_digits(token)?;
    match digits.len() {
        8 if digits.starts_with("18DA") || digits.starts_with("18DB") => {
            u32::from_str_radix(&digits, 16)
                .ok()
                .filter(|id| *id <= 0x1FFF_FFFF)
        }
        6 if digits.starts_with("DA") => {
            let target = u32::from_str_radix(&digits[2..4], 16).ok()?;
            let tester = u32::from_str_radix(&digits[4..6], 16).ok()?;
            Some(0x18DA_0000 | (target << 8) | tester)
        }
        3 => {
            let id = u32::from_str_radix(&digits, 16).ok()?;
            (id <= 0x7FF).then_some(id)
        }
        _ => None,
    }
}

fn parse_live_can_header_text(text: &str) -> Option<u32> {
    if let Some(id) = parse_live_can_header_token(text) {
        return Some(id);
    }
    for part in text.split(|c: char| !c.is_ascii_alphanumeric()) {
        if part.is_empty() {
            continue;
        }
        if let Some(id) = parse_live_can_header_token(part) {
            return Some(id);
        }
    }
    None
}

fn live_row_header_ids(row: &LiveDidRow) -> Vec<u32> {
    let mut ids = Vec::new();
    let mut push = |id: Option<u32>| {
        if let Some(id) = id {
            if !ids.contains(&id) {
                ids.push(id);
            }
        }
    };
    if let Some(header) = &row.header {
        push(parse_live_can_header_text(header));
    }
    if let Some(ecu) = &row.ecu {
        push(parse_live_can_header_text(ecu));
    }
    if let Ok(parsed) = openlaunch_core::json::parse(row.extra.trim()) {
        for key in ["tx_id", "request_can_id", "send_id", "header", "can_id", "req_id"] {
            if let Some(value) = parsed.get(key) {
                match value {
                    Json::String(text) => push(parse_live_can_header_text(text)),
                    Json::Number(n)
                        if n.is_finite()
                            && *n >= 0.0
                            && *n <= 0x1FFF_FFFF as f64
                            && n.fract() == 0.0 =>
                    {
                        push(Some(*n as u32));
                    }
                    _ => {}
                }
            }
        }
    }
    ids
}

fn resolve_live_db_ecu(
    db: &UnifiedDb,
    raw_brand: &str,
    row: &LiveDidRow,
    request: &LiveDbRequest,
    profile: &BrandProfile,
) -> Result<(u32, u32, String)> {
    let topology = db.ecu_topology_for_brand(raw_brand)?;
    if !topology.is_empty() {
        let header_ids = live_row_header_ids(row);
        for id in &header_ids {
            if let Some(found) = topology.iter().find(|entry| entry.tx_id == *id) {
                return Ok((found.tx_id, found.rx_id, found.ecu_name.clone()));
            }
        }
        for id in &header_ids {
            if let Some(found) = topology.iter().find(|entry| entry.rx_id == *id) {
                return Ok((found.tx_id, found.rx_id, found.ecu_name.clone()));
            }
        }
        let want_kwp = request.protocol == "KWP";
        let protocol_matches: Vec<_> = topology
            .iter()
            .filter(|entry| {
                let proto = entry.protocol.to_ascii_lowercase();
                if want_kwp {
                    proto.contains("kwp")
                        || proto.contains("iso")
                        || proto.contains("kline")
                        || proto.contains("k-line")
                } else {
                    proto.contains("uds")
                        || proto.contains("iso14229")
                        || proto.contains("iso 14229")
                }
            })
            .collect();
        let pool = if protocol_matches.is_empty() {
            topology.iter().collect()
        } else {
            protocol_matches
        };
        if let Some(found) = pool
            .iter()
            .copied()
            .find(|entry| entry.ecu_name.to_ascii_lowercase().contains("engine"))
            .or_else(|| pool.first().copied())
        {
            return Ok((found.tx_id, found.rx_id, found.ecu_name.clone()));
        }
    }
    if let Some(ecu) = profile.ecus.first() {
        Ok((ecu.request_id, ecu.response_id, ecu.name.to_string()))
    } else {
        Ok((0x7E0, 0x7E8, "Engine".to_string()))
    }
}

fn live_db_response_data(request: &LiveDbRequest, response: &[u8]) -> Result<Vec<u8>> {
    match request.protocol {
        "KWP" => {
            let id = request.identifier as u8;
            if response.first().copied() != Some(0x61) {
                return Err(Error::Protocol(format!(
                    "unexpected KWP response to local id 0x{id:02X}: {}",
                    hex(response)
                )));
            }
            if response.len() >= 2 && response[1] != id {
                return Err(Error::Protocol(format!(
                    "KWP response echoed local id 0x{:02X}, expected 0x{id:02X}",
                    response[1]
                )));
            }
            Ok(if response.len() > 2 {
                response[2..].to_vec()
            } else {
                Vec::new()
            })
        }
        _ => {
            let hi = (request.identifier >> 8) as u8;
            let lo = (request.identifier & 0xFF) as u8;
            if response.first().copied() != Some(0x62) {
                return Err(Error::Protocol(format!(
                    "unexpected UDS response to DID 0x{:04X}: {}",
                    request.identifier,
                    hex(response)
                )));
            }
            if response.get(1).copied() != Some(hi) || response.get(2).copied() != Some(lo) {
                return Err(Error::Protocol(format!(
                    "UDS response did not echo DID 0x{hi:02X}{lo:02X}: {}",
                    hex(response)
                )));
            }
            Ok(response[3..].to_vec())
        }
    }
}

#[derive(Debug, Clone)]
struct LiveDecoded {
    value: Option<f64>,
    text: String,
    unit: Option<String>,
    formula_error: Option<String>,
}

fn live_unit_or_none(raw: Option<&str>) -> Option<String> {
    raw.map(str::trim)
        .filter(|unit| !unit.is_empty())
        .map(str::to_string)
}

fn format_live_number(value: f64) -> String {
    if value.is_finite() && value.fract() == 0.0 && value.abs() < 9_007_199_254_740_992.0 {
        format!("{}", value as i64)
    } else {
        format!("{value}")
    }
}

fn need_live_bytes<'a>(
    data: &'a [u8],
    n: usize,
    what: &str,
) -> std::result::Result<&'a [u8], String> {
    if data.len() >= n {
        Ok(&data[..n])
    } else {
        Err(format!(
            "formula {what} needs {n} data byte(s), got {}",
            data.len()
        ))
    }
}

fn decode_live_ascii(data: &[u8], length: Option<usize>) -> String {
    let slice = match length {
        Some(n) if n > 0 && n < data.len() => &data[..n],
        _ => data,
    };
    let mut out = String::new();
    for &byte in slice {
        if byte == 0 {
            break;
        }
        if (0x20..=0x7E).contains(&byte) {
            out.push(byte as char);
        } else if matches!(byte, b'\t' | b'\n' | b'\r') {
            out.push(' ');
        }
    }
    out.trim().to_string()
}

fn decode_live_typed_kind(
    kind: &str,
    data: &[u8],
    scale: f64,
    offset: f64,
    length: Option<usize>,
    unit: Option<String>,
) -> std::result::Result<(Option<f64>, String, Option<String>), String> {
    let kind = kind.trim().to_ascii_lowercase();
    let numeric = |raw: f64,
                   text: Option<String>,
                   unit: Option<String>|
     -> std::result::Result<(Option<f64>, String, Option<String>), String> {
        let value = raw * scale + offset;
        if !value.is_finite() {
            return Err("formula produced non-finite value".to_string());
        }
        let text = text.unwrap_or_else(|| format_live_number(value));
        Ok((Some(value), text, unit))
    };
    match kind.as_str() {
        "uint8" => {
            let bytes = need_live_bytes(data, 1, "uint8")?;
            numeric(f64::from(bytes[0]), None, unit)
        }
        "int8" => {
            let bytes = need_live_bytes(data, 1, "int8")?;
            numeric(f64::from(bytes[0] as i8), None, unit)
        }
        "uint16_be" => {
            let bytes = need_live_bytes(data, 2, "uint16_be")?;
            numeric(
                f64::from(u16::from_be_bytes([bytes[0], bytes[1]])),
                None,
                unit,
            )
        }
        "int16_be" => {
            let bytes = need_live_bytes(data, 2, "int16_be")?;
            numeric(
                f64::from(i16::from_be_bytes([bytes[0], bytes[1]])),
                None,
                unit,
            )
        }
        "uint32_be" => {
            let bytes = need_live_bytes(data, 4, "uint32_be")?;
            numeric(
                f64::from(u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])),
                None,
                unit,
            )
        }
        "int32_be" => {
            let bytes = need_live_bytes(data, 4, "int32_be")?;
            numeric(
                f64::from(i32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])),
                None,
                unit,
            )
        }
        "uint16_le" => {
            let bytes = need_live_bytes(data, 2, "uint16_le")?;
            numeric(
                f64::from(u16::from_le_bytes([bytes[0], bytes[1]])),
                None,
                unit,
            )
        }
        "int16_le" => {
            let bytes = need_live_bytes(data, 2, "int16_le")?;
            numeric(
                f64::from(i16::from_le_bytes([bytes[0], bytes[1]])),
                None,
                unit,
            )
        }
        "uint32_le" => {
            let bytes = need_live_bytes(data, 4, "uint32_le")?;
            numeric(
                f64::from(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])),
                None,
                unit,
            )
        }
        "int32_le" => {
            let bytes = need_live_bytes(data, 4, "int32_le")?;
            numeric(
                f64::from(i32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])),
                None,
                unit,
            )
        }
        "bool" => {
            let bytes = need_live_bytes(data, 1, "bool")?;
            let flag = bytes[0] != 0;
            let text = if flag { "true" } else { "false" }.to_string();
            numeric(if flag { 1.0 } else { 0.0 }, Some(text), unit)
        }
        "enum" => {
            let bytes = need_live_bytes(data, 1, "enum")?;
            numeric(f64::from(bytes[0]), None, unit)
        }
        "bytes" | "hex" => Ok((None, hex(data), unit)),
        "ascii" => Ok((None, decode_live_ascii(data, length), unit)),
        other => Err(format!("unsupported formula kind '{other}'")),
    }
}

fn is_live_literal_kind(formula: &str) -> bool {
    matches!(
        formula,
        "uint8"
            | "int8"
            | "uint16_be"
            | "int16_be"
            | "uint32_be"
            | "int32_be"
            | "uint16_le"
            | "int16_le"
            | "uint32_le"
            | "int32_le"
            | "bool"
            | "enum"
            | "bytes"
            | "hex"
            | "ascii"
    )
}

fn live_json_number_field(
    object: &Json,
    key: &str,
) -> std::result::Result<Option<f64>, String> {
    let Some(value) = object.get(key) else {
        return Ok(None);
    };
    match value {
        Json::Number(number) if number.is_finite() => Ok(Some(*number)),
        Json::Number(_) => Err(format!("non-finite {key} in formula JSON")),
        Json::String(raw) => {
            let expr = raw.trim();
            if expr.is_empty() {
                return Ok(None);
            }
            let equation = openlaunch_core::equation::Equation::parse(expr)
                .map_err(|err| format!("bad {key} '{expr}' in formula JSON: {err}"))?;
            let number = equation
                .eval(&[])
                .map_err(|err| format!("bad {key} '{expr}' in formula JSON: {err}"))?;
            if number.is_finite() {
                Ok(Some(number))
            } else {
                Err(format!("non-finite {key} in formula JSON"))
            }
        }
        _ => Err(format!("bad {key} type in formula JSON")),
    }
}

fn decode_live_json_formula(
    data: &[u8],
    formula: &str,
    base_unit: Option<String>,
) -> std::result::Result<(Option<f64>, String, Option<String>), String> {
    let parsed = openlaunch_core::json::parse(formula)
        .map_err(|err| format!("invalid formula JSON: {err}"))?;
    if parsed.as_object().is_none() {
        return Err("formula JSON is not an object".to_string());
    }
    let kind = parsed
        .get("kind")
        .and_then(Json::as_str)
        .map(str::trim)
        .filter(|kind| !kind.is_empty())
        .ok_or_else(|| "formula JSON missing kind".to_string())?;
    let scale = live_json_number_field(&parsed, "scale")?.unwrap_or(1.0);
    let offset = live_json_number_field(&parsed, "offset")?.unwrap_or(0.0);
    let length = parsed
        .get("length")
        .or_else(|| parsed.get("length_bytes"))
        .and_then(|value| match value {
            Json::Number(n) if n.is_finite() && *n >= 0.0 && n.fract() == 0.0 => Some(*n as usize),
            Json::String(text) => text.trim().parse::<usize>().ok(),
            _ => None,
        });
    let unit = base_unit.or_else(|| {
        parsed
            .get("unit")
            .and_then(Json::as_str)
            .map(str::trim)
            .filter(|unit| !unit.is_empty())
            .map(str::to_string)
    });
    decode_live_typed_kind(kind, data, scale, offset, length, unit)
}

fn decode_live_key_value_formula(
    data: &[u8],
    formula: &str,
    base_unit: Option<String>,
) -> std::result::Result<(Option<f64>, String, Option<String>), String> {
    let mut scale_expr = "1".to_string();
    let mut offset_expr = "0".to_string();
    let mut unit = base_unit;
    for part in formula.split(';') {
        let Some((key, value)) = part.split_once('=') else {
            continue;
        };
        let key = key.trim().to_ascii_lowercase();
        let value = value.trim();
        match key.as_str() {
            "scale" => scale_expr = value.to_string(),
            "offset" => offset_expr = value.to_string(),
            "unit" => {
                let trimmed = value.trim_matches('"');
                if unit.is_none() && !trimmed.is_empty() {
                    unit = Some(trimmed.to_string());
                }
            }
            _ => {}
        }
    }
    let eval_const = |expr: &str, what: &str| -> std::result::Result<f64, String> {
        let equation = openlaunch_core::equation::Equation::parse(expr)
            .map_err(|err| format!("bad {what} '{expr}': {err}"))?;
        let number = equation
            .eval(&[])
            .map_err(|err| format!("bad {what} '{expr}': {err}"))?;
        if number.is_finite() {
            Ok(number)
        } else {
            Err(format!("non-finite {what}"))
        }
    };
    let scale = eval_const(&scale_expr, "scale")?;
    let offset = eval_const(&offset_expr, "offset")?;
    let raw = match data.len() {
        0 => return Err("formula needs at least 1 data byte".to_string()),
        1 => f64::from(data[0]),
        _ => f64::from(u16::from_be_bytes([data[0], data[1]])),
    };
    let value = raw * scale + offset;
    if !value.is_finite() {
        return Err("formula produced non-finite value".to_string());
    }
    Ok((Some(value), format_live_number(value), unit))
}

fn raw_be_live_value(data: &[u8]) -> f64 {
    let mut value: u32 = 0;
    for byte in data.iter().take(4) {
        value = (value << 8) | u32::from(*byte);
    }
    f64::from(value)
}

fn is_live_raw_boundary(byte: Option<u8>) -> bool {
    !matches!(byte, Some(b) if b.is_ascii_alphanumeric() || b == b'_')
}

fn live_raw_word_ranges(expr: &str) -> Vec<(usize, usize)> {
    let bytes = expr.as_bytes();
    let mut ranges = Vec::new();
    let mut index = 0usize;
    while index + 3 <= bytes.len() {
        if bytes[index].eq_ignore_ascii_case(&b'r')
            && bytes[index + 1].eq_ignore_ascii_case(&b'a')
            && bytes[index + 2].eq_ignore_ascii_case(&b'w')
            && is_live_raw_boundary(index.checked_sub(1).map(|i| bytes[i]))
            && is_live_raw_boundary(bytes.get(index + 3).copied())
        {
            ranges.push((index, index + 3));
            index += 3;
        } else {
            index += 1;
        }
    }
    ranges
}

fn replace_live_raw_word(expr: &str, raw: f64) -> String {
    let ranges = live_raw_word_ranges(expr);
    if ranges.is_empty() {
        return expr.to_string();
    }
    let raw_text = format_live_number(raw);
    let mut out = String::with_capacity(expr.len() + raw_text.len());
    let mut last = 0usize;
    for (start, end) in ranges {
        out.push_str(&expr[last..start]);
        out.push_str(&raw_text);
        last = end;
    }
    out.push_str(&expr[last..]);
    out
}

fn live_eval_error(data: &[u8], unit: Option<String>, message: String) -> LiveDecoded {
    LiveDecoded {
        value: None,
        text: hex(data),
        unit,
        formula_error: Some(message),
    }
}

fn decode_live_raw_expression(formula: &str, data: &[u8], base_unit: Option<String>) -> LiveDecoded {
    let raw = raw_be_live_value(data);
    let expr = replace_live_raw_word(formula, raw);
    let bytes = &data[..data.len().min(4)];
    match openlaunch_core::equation::Equation::parse(&expr).and_then(|eq| eq.eval(bytes)) {
        Ok(value) if value.is_finite() => LiveDecoded {
            value: Some(value),
            text: format_live_number(value),
            unit: base_unit,
            formula_error: None,
        },
        Ok(value) => live_eval_error(
            data,
            base_unit,
            format!("formula produced non-finite value {value}"),
        ),
        Err(err) => live_eval_error(data, base_unit, err.to_string()),
    }
}

fn decode_live_torque_formula(
    formula: &str,
    data: &[u8],
    base_unit: Option<String>,
) -> LiveDecoded {
    let bytes = &data[..data.len().min(4)];
    match openlaunch_core::equation::Equation::parse(formula).and_then(|eq| eq.eval(bytes)) {
        Ok(value) if value.is_finite() => LiveDecoded {
            value: Some(value),
            text: format_live_number(value),
            unit: base_unit,
            formula_error: None,
        },
        Ok(value) => live_eval_error(
            data,
            base_unit,
            format!("formula produced non-finite value {value}"),
        ),
        Err(err) => live_eval_error(data, base_unit, err.to_string()),
    }
}

fn decode_live_empty_formula(data: &[u8], unit: Option<String>) -> LiveDecoded {
    if data.is_empty() {
        return LiveDecoded {
            value: None,
            text: String::new(),
            unit,
            formula_error: None,
        };
    }
    let printable = data
        .iter()
        .filter(|&&byte| {
            byte == b'\t'
                || byte == b'\n'
                || byte == b'\r'
                || (0x20..=0x7E).contains(&byte)
        })
        .count();
    if printable * 100 >= data.len() * 70 {
        let mut text = String::new();
        for &byte in data {
            if byte == 0 {
                break;
            }
            if (0x20..=0x7E).contains(&byte) {
                text.push(byte as char);
            } else if matches!(byte, b'\t' | b'\n' | b'\r') {
                text.push(' ');
            }
        }
        return LiveDecoded {
            value: None,
            text: text.trim().to_string(),
            unit,
            formula_error: None,
        };
    }
    LiveDecoded {
        value: None,
        text: hex(data),
        unit,
        formula_error: None,
    }
}

fn decode_live_data(data: &[u8], formula: Option<&str>, row_unit: Option<&str>) -> LiveDecoded {
    let base_unit = live_unit_or_none(row_unit);
    let formula_trimmed = formula.map(str::trim).unwrap_or("");
    if formula_trimmed.is_empty() {
        return decode_live_empty_formula(data, base_unit);
    }
    if formula_trimmed.starts_with('{') {
        return match decode_live_json_formula(data, formula_trimmed, base_unit.clone()) {
            Ok((value, text, unit)) => LiveDecoded {
                value,
                text,
                unit,
                formula_error: None,
            },
            Err(err) => live_eval_error(data, base_unit, err),
        };
    }
    let lowered = formula_trimmed.to_ascii_lowercase();
    if lowered.contains('=')
        && (lowered.contains("scale=")
            || lowered.contains("offset=")
            || lowered.contains("service="))
    {
        return match decode_live_key_value_formula(data, formula_trimmed, base_unit.clone()) {
            Ok((value, text, unit)) => LiveDecoded {
                value,
                text,
                unit,
                formula_error: None,
            },
            Err(err) => live_eval_error(data, base_unit, err),
        };
    }
    if is_live_literal_kind(&lowered) {
        return match decode_live_typed_kind(&lowered, data, 1.0, 0.0, None, base_unit.clone()) {
            Ok((value, text, unit)) => LiveDecoded {
                value,
                text,
                unit,
                formula_error: None,
            },
            Err(err) => live_eval_error(data, base_unit, err),
        };
    }
    if !live_raw_word_ranges(formula_trimmed).is_empty() {
        return decode_live_raw_expression(formula_trimmed, data, base_unit);
    }
    decode_live_torque_formula(formula_trimmed, data, base_unit)
}

fn live_json_opt_string(value: &Option<String>) -> Json {
    value.clone().map(Json::String).unwrap_or(Json::Null)
}

fn live_db_command(parsed: &Parsed, args: &[String]) -> Result<String> {
    let raw_brand = args
        .get(1)
        .ok_or_else(|| Error::Protocol(format!("missing brand\n{USAGE}")))?;
    let query = args
        .get(2)
        .ok_or_else(|| Error::Protocol(format!("missing query_or_did\n{USAGE}")))?;
    let samples = match args.get(3) {
        Some(raw) => raw
            .parse::<u32>()
            .map_err(|_| Error::Protocol(format!("bad sample count '{raw}'")))?
            .clamp(1, 1000),
        None => 1,
    };
    if parsed.ecu_tx.is_none() && parsed.ecu_rx.is_some() {
        return Err(Error::Protocol("--ecu-rx requires --ecu-tx".into()));
    }
    let db_path = unified_db_path(parsed).ok_or_else(|| {
        Error::Protocol(
            "unified SQLite database not found (set --unified-db or place data/openlaunch_unified.sqlite)"
                .into(),
        )
    })?;
    if !db_path.is_file() {
        return Err(Error::Protocol(format!(
            "unified SQLite database not found ({})",
            db_path.display()
        )));
    }
    let db = UnifiedDb::open_read_only(&db_path)?;
    let rows = db.live_dids_for_brand(raw_brand, query, 25)?;
    let row = rows.first().ok_or_else(|| {
        Error::Protocol(format!(
            "no DID/PID record for brand '{raw_brand}' matching '{query}'"
        ))
    })?;
    let request = build_live_db_request(query, row)?;
    let profile = live_db_profile(raw_brand);
    let (tx, rx, ecu_name) = if let Some(tx) = parsed.ecu_tx {
        let rx = parsed
            .ecu_rx
            .unwrap_or_else(|| expected_response_id_for(tx));
        if tx > 0x1FFF_FFFF || rx > 0x1FFF_FFFF {
            return Err(Error::Protocol(
                "CAN id must be <= 0x1FFFFFFF".into(),
            ));
        }
        let topology = db.ecu_topology_for_brand(raw_brand)?;
        let name = topology
            .iter()
            .find(|entry| entry.tx_id == tx && entry.rx_id == rx)
            .or_else(|| topology.iter().find(|entry| entry.tx_id == tx))
            .map(|entry| entry.ecu_name.clone())
            .or_else(|| profile.ecus.first().map(|ecu| ecu.name.to_string()))
            .unwrap_or_else(|| "ECU".to_string());
        (tx, rx, name)
    } else {
        resolve_live_db_ecu(&db, raw_brand, row, &request, profile)?
    };
    let ids = ResolvedIds {
        request_id: tx,
        response_id: Some(rx),
    };
    let mut transport = open_transport_with_ids(parsed, profile, ids)?;
    let mut client = make_client(&mut transport, parsed);
    apply_resolved_ids(&mut client, ids);

    let mut samples_json: Vec<Json> = Vec::new();
    let mut first_raw = String::new();
    let mut first_value = Json::Null;
    let mut first_text = String::new();
    let mut effective_unit = live_unit_or_none(row.unit.as_deref());
    for index in 0..samples {
        sample_delay(parsed, index)?;
        let response = client.request(tx, &request.payload)?;
        let data = live_db_response_data(&request, &response)?;
        let decoded = decode_live_data(&data, row.formula.as_deref(), row.unit.as_deref());
        if index == 0 {
            effective_unit = decoded.unit.clone();
        }
        let raw_hex = hex(&data);
        let value_json = match decoded.value {
            Some(value) if value.is_finite() => Json::Number(value),
            _ => Json::Null,
        };
        let mut sample_fields: Vec<(String, Json)> = vec![
            ("raw".to_string(), Json::String(raw_hex.clone())),
            ("response".to_string(), Json::String(hex(&response))),
            ("value".to_string(), value_json.clone()),
            (
                "unit".to_string(),
                live_json_opt_string(&decoded.unit),
            ),
            ("text".to_string(), Json::String(decoded.text.clone())),
            (
                "formula".to_string(),
                live_json_opt_string(&row.formula),
            ),
        ];
        if let Some(err) = &decoded.formula_error {
            sample_fields.push(("formula_error".to_string(), Json::String(err.clone())));
        }
        if index == 0 {
            first_raw = raw_hex;
            first_value = value_json;
            first_text = decoded.text;
        }
        samples_json.push(Json::Object(sample_fields));
    }

    let addressing = if tx <= 0x7FF && rx <= 0x7FF {
        "11bit"
    } else {
        "29bit"
    };
    let format_can_hex = |id: u32| -> String {
        if addressing == "11bit" {
            format!("0x{id:03X}")
        } else {
            format!("0x{id:08X}")
        }
    };
    let did_label = request.did_label();
    let mut fields: Vec<(String, Json)> = vec![
        ("command".to_string(), Json::String("live-db".to_string())),
        (
            "brand".to_string(),
            Json::String(raw_brand.trim().to_lowercase()),
        ),
        (
            "query".to_string(),
            Json::String(query.trim().to_string()),
        ),
        ("kind".to_string(), Json::String(row.kind.clone())),
        (
            "identifier".to_string(),
            Json::String(row.identifier.clone()),
        ),
        ("name".to_string(), live_json_opt_string(&row.name)),
        (
            "description".to_string(),
            live_json_opt_string(&row.description),
        ),
        ("did".to_string(), Json::String(did_label.clone())),
        (
            "protocol".to_string(),
            Json::String(request.protocol.to_string()),
        ),
        (
            "service".to_string(),
            Json::String(format!("0x{:02X}", request.service)),
        ),
        (
            "request_id".to_string(),
            Json::String(format_can_hex(tx)),
        ),
        (
            "response_id".to_string(),
            Json::String(format_can_hex(rx)),
        ),
        ("ecu_tx".to_string(), Json::Number(f64::from(tx))),
        ("ecu_rx".to_string(), Json::Number(f64::from(rx))),
        ("ecu_name".to_string(), Json::String(ecu_name)),
        ("addressing".to_string(), Json::String(addressing.to_string())),
        ("unit".to_string(), live_json_opt_string(&effective_unit)),
        ("formula".to_string(), live_json_opt_string(&row.formula)),
        (
            "min_value".to_string(),
            live_json_opt_string(&row.min_value),
        ),
        (
            "max_value".to_string(),
            live_json_opt_string(&row.max_value),
        ),
        ("source".to_string(), Json::String(row.source.clone())),
        (
            "confidence".to_string(),
            Json::String(row.confidence.clone()),
        ),
        ("license".to_string(), Json::String(row.license.clone())),
        ("vehicle_verified".to_string(), Json::Bool(false)),
        ("read_only".to_string(), Json::Bool(true)),
        (
            "service_hex".to_string(),
            Json::String(hex(&request.payload)),
        ),
        (
            "samples".to_string(),
            Json::Array(samples_json),
        ),
        ("raw".to_string(), Json::String(first_raw)),
        ("value".to_string(), first_value),
        ("text".to_string(), Json::String(first_text)),
    ];
    if request.protocol == "KWP" {
        fields.push(("local_id".to_string(), Json::String(did_label)));
    }
    Ok(json::stringify(&Json::Object(fields)))
}

fn run_ports_cmd() -> Result<String> {
    let ports = serial::list_diagnostic_ports()?;
    let items: Vec<Json> = ports
        .iter()
        .map(|p| {
            Json::Object(vec![
                ("port".into(), Json::String(p.port_name.clone())),
                ("type".into(), Json::String(p.port_type.as_str().into())),
                (
                    "vid".into(),
                    p.vid.map(|v| Json::Number(v as f64)).unwrap_or(Json::Null),
                ),
                (
                    "pid".into(),
                    p.pid.map(|v| Json::Number(v as f64)).unwrap_or(Json::Null),
                ),
                (
                    "vid_pid".into(),
                    p.vid_pid_string()
                        .map(Json::String)
                        .unwrap_or(Json::Null),
                ),
                (
                    "adapter_class".into(),
                    Json::String(p.classify().label().into()),
                ),
                (
                    "likely_diagnostic".into(),
                    Json::Bool(p.is_likely_diagnostic()),
                ),
                (
                    "serial_number".into(),
                    p.serial_number
                        .clone()
                        .map(Json::String)
                        .unwrap_or(Json::Null),
                ),
                (
                    "manufacturer".into(),
                    p.manufacturer.clone().map(Json::String).unwrap_or(Json::Null),
                ),
                (
                    "product".into(),
                    p.product.clone().map(Json::String).unwrap_or(Json::Null),
                ),
            ])
        })
        .collect();
    let count = items.len();
    Ok(json::stringify(&Json::Object(vec![
        ("command".into(), Json::String("ports".into())),
        ("count".into(), Json::Number(count as f64)),
        ("vehicle_verified".into(), Json::Bool(false)),
        ("ports".into(), Json::Array(items)),
    ])))
}

fn default_vds_rules_path() -> Option<std::path::PathBuf> {
    if let Ok(path) = std::env::var("OPENLAUNCH_VDS_RULES") {
        let p = std::path::PathBuf::from(path);
        if p.is_file() {
            return Some(p);
        }
    }
    let mut candidates = vec![
        std::path::PathBuf::from("data/global/erdesigns-delphi-obd/catalogs/vin/vds-rules.json"),
        std::path::PathBuf::from("../../data/global/erdesigns-delphi-obd/catalogs/vin/vds-rules.json"),
    ];
    if let Ok(exe) = std::env::current_exe() {
        // target/release/openlaunch-cli -> workspace root is three levels up.
        if let Some(root) = exe.parent().and_then(|p| p.parent()).and_then(|p| p.parent()).and_then(|p| p.parent()) {
            candidates.push(root.join("data/global/erdesigns-delphi-obd/catalogs/vin/vds-rules.json"));
        }
    }
    candidates.into_iter().find(|p| p.is_file())
}

#[allow(clippy::type_complexity)]
fn auto_vds_json(
    vin: &str,
    model_year: u16,
) -> (
    String,
    Option<String>,
    Option<String>,
    usize,
    Vec<Json>,
    Option<String>,
    usize,
    usize,
) {
    let Some(path) = default_vds_rules_path() else {
        return ("missing".to_string(), None, None, 0, Vec::new(), None, 0, 0);
    };
    let path_text = path.display().to_string();
    match openlaunch_core::delphi_catalog::load_delphi_vds_rules(&path_text) {
        Ok(rules) => {
            let matches = rules.lookup_vin(vin, Some(model_year));
            let count = matches.len();
            let schemas = rules.schemas.len();
            let patterns = rules.pattern_count();
            let model_hint = matches
                .iter()
                .find(|m| matches!(m.field, "Model" | "Series" | "VehicleType"))
                .map(|m| m.value.to_string());
            let rows: Vec<Json> = matches
                .iter()
                .take(80)
                .map(|m| m.to_json())
                .collect();
            (
                "ok".to_string(),
                Some(rules.version.clone()),
                Some(rules.source.clone()),
                count,
                rows,
                model_hint,
                schemas,
                patterns,
            )
        }
        Err(e) => (
            format!("error: {e}"),
            None,
            None,
            0,
            Vec::new(),
            None,
            0,
            0,
        ),
    }
}

fn run_auto_cmd(parsed: &Parsed) -> Result<String> {
    // The first brand is only a placeholder for transports that need one
    // (MockTransport / DoIP initialization); auto itself never trusts it.
    let mut transport = open_transport(parsed, &BRANDS[0])?;
    let detection = auto_detect_vin(&mut transport, std::time::Duration::from_secs(3))?;
    let session_paths = transport.session_log_paths();
    drop(transport);

    let info = decode_vin(&detection.vin)?;
    let db = open_unified_auto(parsed);
    let wmi_row = db
        .as_ref()
        .and_then(|db| db.wmi_lookup(&info.vin).ok().flatten());
    let (brand_profile, brand_source) = if let Some(brand) = info.brand {
        (Some(brand), "builtin_wmi".to_string())
    } else if let Some(name) = wmi_row.as_ref().and_then(|r| r.name.as_deref()) {
        match brand_for_manufacturer(name) {
            Some(brand) => (Some(brand), "unified_wmi".to_string()),
            None => (None, "unified_wmi_no_brand_pack".to_string()),
        }
    } else {
        (None, "unmatched".to_string())
    };

    let ecus: Vec<Json> = brand_profile
        .map(|b| {
            b.ecus
                .iter()
                .enumerate()
                .map(|(idx, ecu)| {
                    Json::Object(vec![
                        ("index".into(), Json::Number(idx as f64)),
                        ("name".into(), Json::String(ecu.name.to_string())),
                        (
                            "request_id".into(),
                            Json::String(format!("0x{:X}", ecu.request_id)),
                        ),
                        (
                            "response_id".into(),
                            Json::String(format!("0x{:X}", ecu.response_id)),
                        ),
                    ])
                })
                .collect()
        })
        .unwrap_or_default();

    let (
        vds_status,
        vds_version,
        vds_source,
        vds_count,
        vds_matches,
        vds_model,
        vds_schemas,
        vds_patterns,
    ) = auto_vds_json(&info.vin, info.model_year);
    let unified_brand = db
        .as_ref()
        .zip(brand_profile)
        .and_then(|(db, brand)| db.vehicle_summary(brand.id).ok())
        .map(|summary| summary.to_json());
    let attempts: Vec<Json> = detection.attempts.iter().map(|a| a.to_json()).collect();
    let session_log = session_paths
        .map(|paths| {
            Json::Object(vec![
                (
                    "jsonl".into(),
                    Json::String(paths.jsonl.display().to_string()),
                ),
                (
                    "candump".into(),
                    Json::String(paths.candump.display().to_string()),
                ),
            ])
        })
        .unwrap_or(Json::Null);

    Ok(json::stringify(&Json::Object(vec![
        ("command".into(), Json::String("auto".into())),
        ("mode".into(), Json::String(parsed.mode.as_str().into())),
        ("vehicle_verified".into(), Json::Bool(false)),
        ("vin".into(), Json::String(info.vin.clone())),
        ("wmi".into(), Json::String(info.wmi.clone())),
        ("vds".into(), Json::String(info.vds.clone())),
        ("model_year".into(), Json::Number(info.model_year as f64)),
        ("plant".into(), Json::String(info.plant.to_string())),
        ("serial".into(), Json::String(info.serial.clone())),
        ("matched".into(), Json::Bool(brand_profile.is_some())),
        (
            "brand".into(),
            brand_profile
                .map(|b| Json::String(b.id.into()))
                .unwrap_or(Json::Null),
        ),
        (
            "brand_display".into(),
            brand_profile
                .map(|b| Json::String(b.display.into()))
                .unwrap_or(Json::Null),
        ),
        ("brand_source".into(), Json::String(brand_source)),
        (
            "phase".into(),
            Json::String(detection.phase.label().into()),
        ),
        (
            "protocol".into(),
            Json::String(detection.phase.protocol_description().into()),
        ),
        ("method".into(), Json::String(detection.method.into())),
        (
            "request_id".into(),
            detection
                .request_id
                .map(|id| Json::String(format!("0x{id:X}")))
                .unwrap_or(Json::Null),
        ),
        (
            "elapsed_ms".into(),
            Json::Number(detection.elapsed_ms as f64),
        ),
        (
            "wmi_record".into(),
            wmi_row
                .as_ref()
                .map(|r| r.to_json())
                .unwrap_or(Json::Null),
        ),
        (
            "vds_rules".into(),
            Json::Object(vec![
                ("status".into(), Json::String(vds_status)),
                (
                    "version".into(),
                    vds_version.map(Json::String).unwrap_or(Json::Null),
                ),
                (
                    "source".into(),
                    vds_source.map(Json::String).unwrap_or(Json::Null),
                ),
                ("match_count".into(), Json::Number(vds_count as f64)),
                (
                    "model_hint".into(),
                    vds_model.map(Json::String).unwrap_or(Json::Null),
                ),
                ("schemas".into(), Json::Number(vds_schemas as f64)),
                ("patterns".into(), Json::Number(vds_patterns as f64)),
                ("matches".into(), Json::Array(vds_matches)),
            ]),
        ),
        ("ecus".into(), Json::Array(ecus)),
        (
            "unified_brand".into(),
            unified_brand.unwrap_or(Json::Null),
        ),
        ("attempts".into(), Json::Array(attempts)),
        ("session_log".into(), session_log),
    ])))
}

fn run_doctor_cmd(parsed: &Parsed, args: &[String]) -> Result<String> {
    let brand_arg = args.get(1).cloned();
    let brand_profile = match &brand_arg {
        Some(id) => Some(brand(Some(id))?),
        None => None,
    };

    // Adapter probe is only possible on an ELM/STN text link (`--elm`).
    let adapter = if let Some(raw) = &parsed.elm {
        let (addr, baud) = split_elm_addr(raw, parsed.baud)?;
        let stream = Elm327Stream::connect(&addr, baud)?;
        let mut link = StreamProbeLink::new(stream);
        Some(probe_adapter_default_clock(&mut link))
    } else {
        None
    };

    let gate = if let Some(bp) = brand_profile {
        let mut transport = open_transport(parsed, bp)?;
        let request_id = bp.ecus.first().map(|e| e.request_id).unwrap_or(0x7E0);
        let results = probe_gate_uds(&mut transport, parsed.mode, request_id, 0xF190, 0x0201);
        Some(detect_security_gate(bp.id, &results))
    } else {
        None
    };

    let guide = if let Some(id) = &brand_arg {
        let module = args.get(2).map(String::as_str).unwrap_or("genel");
        Some(cable_guide(id, module, gate.as_ref().map(|g| g.gate)))
    } else {
        None
    };

    let report = json::parse(&doctor_report_json(
        adapter.as_ref(),
        gate.as_ref(),
        guide.as_ref(),
    ))?;
    Ok(json::stringify(&Json::Object(vec![
        ("command".into(), Json::String("doctor".into())),
        ("mode".into(), Json::String(parsed.mode.as_str().into())),
        (
            "brand".into(),
            brand_arg
                .map(Json::String)
                .unwrap_or(Json::Null),
        ),
        ("vehicle_verified".into(), Json::Bool(false)),
        ("report".into(), report),
    ])))
}

fn path_json(path: Option<&Path>) -> Json {
    match path {
        Some(path) => Json::String(path.to_string_lossy().into_owned()),
        None => Json::Null,
    }
}

fn status_command(parsed: &Parsed) -> Result<String> {
    let cwd = std::env::current_dir()
        .map(|path| path.to_string_lossy().into_owned())
        .unwrap_or_default();
    let data_dir = Path::new("data");
    let db_path = unified_db_path(parsed).unwrap_or_else(|| {
        std::env::var_os("OPENLAUNCH_UNIFIED_DB")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("data/openlaunch_unified.sqlite"))
    });
    let db_exists = db_path.is_file();
    let mut db_size = 0u64;
    let mut db_rows: Option<u64> = None;
    let mut db_error: Option<String> = None;
    if db_exists {
        match std::fs::metadata(&db_path) {
            Ok(meta) => db_size = meta.len(),
            Err(err) => db_error = Some(format!("stat {}: {err}", db_path.display())),
        }
        if db_error.is_none() {
            match UnifiedDb::open_read_only(&db_path) {
                Ok(db) => match db.stats() {
                    Ok(stats) => db_rows = Some(stats.total_rows),
                    Err(err) => db_error = Some(err.to_string()),
                },
                Err(err) => db_error = Some(err.to_string()),
            }
        }
    }
    let sessions_path = Path::new(&parsed.session_dir);
    let backups_path = Path::new(&parsed.backup_dir);
    let reports_path = Path::new(&parsed.report_dir);
    let backups_count = backup_guard::list_backups(backups_path)
        .map(|backups| backups.len())
        .unwrap_or(0);
    let (ports_count, likely_diagnostic, ports_error) =
        match serial::list_diagnostic_ports() {
            Ok(ports) => {
                let likely = ports
                    .iter()
                    .filter(|port| port.is_likely_diagnostic())
                    .count();
                (ports.len(), likely, None)
            }
            Err(err) => (0, 0, Some(err.to_string())),
        };
    Ok(json::stringify(&Json::Object(vec![
        ("command".into(), Json::String("status".into())),
        (
            "version".into(),
            Json::String(env!("CARGO_PKG_VERSION").into()),
        ),
        ("vehicle_verified".into(), Json::Bool(false)),
        ("cwd".into(), Json::String(cwd)),
        (
            "data".into(),
            Json::Object(vec![
                ("dir".into(), Json::String("data".into())),
                ("exists".into(), Json::Bool(data_dir.exists())),
            ]),
        ),
        (
            "unified_db".into(),
            Json::Object(vec![
                (
                    "path".into(),
                    Json::String(db_path.to_string_lossy().into_owned()),
                ),
                ("exists".into(), Json::Bool(db_exists)),
                ("size_bytes".into(), Json::Number(db_size as f64)),
                (
                    "total_rows".into(),
                    db_rows.map(|n| Json::Number(n as f64)).unwrap_or(Json::Null),
                ),
                (
                    "error".into(),
                    db_error.map(Json::String).unwrap_or(Json::Null),
                ),
            ]),
        ),
        (
            "dirs".into(),
            Json::Object(vec![
                (
                    "sessions".into(),
                    Json::Object(vec![
                        (
                            "path".into(),
                            Json::String(parsed.session_dir.clone()),
                        ),
                        ("exists".into(), Json::Bool(sessions_path.exists())),
                        (
                            "legacy_exists".into(),
                            Json::Bool(
                                Path::new(openlaunch_core::session_log::DEFAULT_SESSION_DIR)
                                    .exists(),
                            ),
                        ),
                    ]),
                ),
                (
                    "backups".into(),
                    Json::Object(vec![
                        (
                            "path".into(),
                            Json::String(parsed.backup_dir.clone()),
                        ),
                        ("exists".into(), Json::Bool(backups_path.exists())),
                        (
                            "count".into(),
                            Json::Number(backups_count as f64),
                        ),
                    ]),
                ),
                (
                    "reports".into(),
                    Json::Object(vec![
                        (
                            "path".into(),
                            Json::String(parsed.report_dir.clone()),
                        ),
                        ("exists".into(), Json::Bool(reports_path.exists())),
                    ]),
                ),
            ]),
        ),
        (
            "ports".into(),
            Json::Object(vec![
                ("count".into(), Json::Number(ports_count as f64)),
                (
                    "likely_diagnostic".into(),
                    Json::Number(likely_diagnostic as f64),
                ),
                (
                    "error".into(),
                    ports_error.map(Json::String).unwrap_or(Json::Null),
                ),
            ]),
        ),
    ])))
}

/// Resolve a session directory for read-only `sessions` commands with a
/// legacy `./sessions` fallback only when the resolved default is absent.
fn resolve_session_cmd_dir_parts(primary: &Path, default_dir: &Path, legacy: &Path) -> PathBuf {
    if primary.exists() {
        return primary.to_path_buf();
    }
    if primary == default_dir && legacy.exists() {
        return legacy.to_path_buf();
    }
    primary.to_path_buf()
}

fn resolve_session_cmd_dir(parsed: &Parsed) -> PathBuf {
    let primary = PathBuf::from(&parsed.session_dir);
    let default = default_session_dir();
    resolve_session_cmd_dir_parts(
        &primary,
        &default,
        Path::new(openlaunch_core::session_log::DEFAULT_SESSION_DIR),
    )
}

fn session_stem_parts(path: &Path) -> (String, String, String) {
    let stem = path
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or("")
        .to_string();
    let (date, vin) = stem
        .split_once('_')
        .map(|(date, vin)| (date.to_string(), vin.to_string()))
        .unwrap_or_else(|| (stem.clone(), String::new()));
    (stem, date, vin)
}

fn locate_session_files(dir: &Path, query: &str) -> Result<(Option<PathBuf>, Option<PathBuf>)> {
    let qpath = Path::new(query);
    let direct = if qpath.is_file() {
        Some(qpath.to_path_buf())
    } else {
        let candidate = dir.join(query);
        if candidate.is_file() {
            Some(candidate)
        } else {
            None
        }
    };
    if let Some(path) = direct {
        let ext = path
            .extension()
            .and_then(|ext| ext.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        return match ext.as_str() {
            "jsonl" => {
                let sibling = path.with_extension("candump");
                let candump = sibling.is_file().then_some(sibling);
                Ok((Some(path), candump))
            }
            "candump" => {
                let sibling = path.with_extension("jsonl");
                let jsonl = sibling.is_file().then_some(sibling);
                Ok((jsonl, Some(path)))
            }
            _ => Err(Error::Protocol(format!(
                "unsupported session file '{query}' (expected .jsonl or .candump)"
            ))),
        };
    }
    if qpath.extension().is_some() || query.contains('/') || query.contains('\\') {
        return Err(Error::Protocol(format!(
            "session file '{query}' not found in {}",
            dir.display()
        )));
    }
    let jsonl_candidate = dir.join(format!("{query}.jsonl"));
    let candump_candidate = dir.join(format!("{query}.candump"));
    let jsonl = jsonl_candidate.is_file().then_some(jsonl_candidate);
    let candump = candump_candidate.is_file().then_some(candump_candidate);
    if jsonl.is_none() && candump.is_none() {
        return Err(Error::Protocol(format!(
            "session '{query}' not found in {} (try: sessions list)",
            dir.display()
        )));
    }
    Ok((jsonl, candump))
}

fn session_frame_json(frame: &SessionFrame) -> Json {
    Json::Object(vec![
        ("ts_ms".into(), Json::Number(frame.ts_ms as f64)),
        ("dir".into(), Json::String(frame.dir.clone())),
        ("id".into(), Json::String(frame.id.clone())),
        ("extended".into(), Json::Bool(frame.extended)),
        ("data".into(), Json::String(frame.data.clone())),
    ])
}

/// Predict the imported CAN-id resolution for `health --ecu-file` so a
/// foreign-id Simulation run can use the mapped brand simulator.
fn health_imported_ids(
    parsed: &Parsed,
    brand: &'static BrandProfile,
    loaded: &LoadedImported,
) -> Option<ResolvedIds> {
    let overrides = imported_overrides(parsed);
    match loaded {
        LoadedImported::Ddt4all(db) => {
            let (_, ecu) = select_imported_ecu(brand, None, parsed).ok()?;
            Some(imported_ids::resolve_ddt4all(
                &db.meta,
                ecu.request_id,
                &overrides,
            ))
        }
        LoadedImported::Odx(db) => {
            let (_, ecu) = select_imported_ecu(brand, None, parsed).ok()?;
            Some(imported_ids::resolve_odx(db, ecu.request_id, &overrides))
        }
        LoadedImported::Obdb(file) => {
            let (_, selected_ecu) = select_imported_ecu(brand, None, parsed).ok()?;
            let explicit = parsed.ecu_name.is_some() || parsed.ecu_index_flag.is_some();
            let mut chosen: Option<(&openlaunch_core::obdb::ObdbCommand, u32)> = None;
            if explicit {
                if let Some(command) = file
                    .first_live_command(Some(selected_ecu.request_id))
                    .or_else(|| {
                        file.live_command_matching(Some(selected_ecu.request_id), &[])
                    })
                {
                    chosen = Some((command, selected_ecu.request_id));
                }
            }
            if chosen.is_none() {
                for ecu in brand.ecus {
                    if let Some(command) = file
                        .first_live_command(Some(ecu.request_id))
                        .or_else(|| {
                            file.live_command_matching(Some(ecu.request_id), &[])
                        })
                    {
                        chosen = Some((command, ecu.request_id));
                        break;
                    }
                }
            }
            if chosen.is_none() {
                chosen = file
                    .live_command_matching(None, &[])
                    .map(|command| (command, selected_ecu.request_id));
            }
            match chosen {
                Some((command, fallback)) => {
                    Some(imported_ids::resolve_obdb(command, fallback, &overrides))
                }
                None => Some(ResolvedIds {
                    request_id: overrides
                        .request_id
                        .unwrap_or(selected_ecu.request_id),
                    response_id: overrides.response_id,
                }),
            }
        }
    }
}

fn sessions_command(parsed: &Parsed, args: &[String]) -> Result<String> {
    let action = args
        .get(1)
        .map(|value| value.to_ascii_lowercase())
        .unwrap_or_else(|| "list".to_string());
    let dir = resolve_session_cmd_dir(parsed);
    match action.as_str() {
        "list" => {
            let sessions = list_sessions(&dir)?;
            let entries: Vec<Json> = sessions
                .iter()
                .map(|summary| {
                    Json::Object(vec![
                        ("stem".into(), Json::String(summary.stem.clone())),
                        ("date".into(), Json::String(summary.date.clone())),
                        ("vin".into(), Json::String(summary.vin.clone())),
                        ("jsonl".into(), path_json(summary.jsonl.as_deref())),
                        (
                            "candump".into(),
                            path_json(summary.candump.as_deref()),
                        ),
                        (
                            "jsonl_bytes".into(),
                            Json::Number(summary.jsonl_bytes as f64),
                        ),
                        (
                            "candump_bytes".into(),
                            Json::Number(summary.candump_bytes as f64),
                        ),
                        (
                            "frames".into(),
                            summary
                                .frames
                                .map(|n| Json::Number(n as f64))
                                .unwrap_or(Json::Null),
                        ),
                        (
                            "malformed".into(),
                            Json::Number(summary.malformed as f64),
                        ),
                    ])
                })
                .collect();
            Ok(json::stringify(&Json::Object(vec![
                ("command".into(), Json::String("sessions".into())),
                ("action".into(), Json::String("list".into())),
                (
                    "dir".into(),
                    Json::String(dir.to_string_lossy().into_owned()),
                ),
                ("count".into(), Json::Number(entries.len() as f64)),
                ("vehicle_verified".into(), Json::Bool(false)),
                ("sessions".into(), Json::Array(entries)),
            ])))
        }
        "show" => {
            let query = args.get(2).ok_or_else(|| {
                Error::Protocol(format!("missing session stem or file\n{USAGE}"))
            })?;
            let (jsonl, candump) = locate_session_files(&dir, query)?;
            let mut frames_count = 0usize;
            let mut tx = 0usize;
            let mut rx = 0usize;
            let mut malformed = 0usize;
            let mut events = 0usize;
            let mut jsonl_bytes = 0u64;
            let mut candump_bytes = 0u64;
            let mut distinct_ids: Vec<String> = Vec::new();
            if let Some(path) = &jsonl {
                jsonl_bytes = std::fs::metadata(path).map(|meta| meta.len()).unwrap_or(0);
                let (frames, total, malformed_count, event_count) =
                    read_session_frames(path, None)?;
                frames_count = total;
                malformed = malformed_count;
                events = event_count;
                for frame in &frames {
                    match frame.dir.as_str() {
                        "tx" => tx += 1,
                        "rx" => rx += 1,
                        _ => {}
                    }
                    if !distinct_ids.contains(&frame.id) {
                        distinct_ids.push(frame.id.clone());
                    }
                }
                distinct_ids.sort();
            }
            if let Some(path) = &candump {
                candump_bytes = std::fs::metadata(path).map(|meta| meta.len()).unwrap_or(0);
            }
            let summary_path = jsonl
                .as_ref()
                .or(candump.as_ref())
                .expect("locate_session_files guarantees one path");
            let (stem, date, vin) = session_stem_parts(summary_path);
            Ok(json::stringify(&Json::Object(vec![
                ("command".into(), Json::String("sessions".into())),
                ("action".into(), Json::String("show".into())),
                (
                    "dir".into(),
                    Json::String(dir.to_string_lossy().into_owned()),
                ),
                ("stem".into(), Json::String(stem)),
                ("date".into(), Json::String(date)),
                ("vin".into(), Json::String(vin)),
                ("jsonl_path".into(), path_json(jsonl.as_deref())),
                ("candump_path".into(), path_json(candump.as_deref())),
                ("jsonl_bytes".into(), Json::Number(jsonl_bytes as f64)),
                (
                    "candump_bytes".into(),
                    Json::Number(candump_bytes as f64),
                ),
                ("frames".into(), Json::Number(frames_count as f64)),
                ("tx".into(), Json::Number(tx as f64)),
                ("rx".into(), Json::Number(rx as f64)),
                ("tx_count".into(), Json::Number(tx as f64)),
                ("rx_count".into(), Json::Number(rx as f64)),
                (
                    "distinct_ids".into(),
                    Json::Array(
                        distinct_ids
                            .iter()
                            .cloned()
                            .map(Json::String)
                            .collect(),
                    ),
                ),
                (
                    "distinct_id_count".into(),
                    Json::Number(distinct_ids.len() as f64),
                ),
                ("malformed".into(), Json::Number(malformed as f64)),
                ("events".into(), Json::Number(events as f64)),
                ("event_count".into(), Json::Number(events as f64)),
                ("vehicle_verified".into(), Json::Bool(false)),
            ])))
        }
        "replay" => {
            let query = args.get(2).ok_or_else(|| {
                Error::Protocol(format!("missing session stem or file\n{USAGE}"))
            })?;
            let limit = match args.get(3) {
                Some(raw) => Some(raw.parse::<usize>().map_err(|_| {
                    Error::Protocol(format!(
                        "bad replay limit '{raw}' (expected non-negative integer)"
                    ))
                })?),
                None => None,
            };
            let (jsonl, _candump) = locate_session_files(&dir, query)?;
            let jsonl = jsonl.ok_or_else(|| {
                Error::Protocol(format!(
                    "no .jsonl log for session '{query}' (candump-only sessions cannot be replayed)"
                ))
            })?;
            let (frames, total, malformed, events) =
                read_session_frames(&jsonl, limit)?;
            let entries: Vec<Json> = frames.iter().map(session_frame_json).collect();
            Ok(json::stringify(&Json::Object(vec![
                ("command".into(), Json::String("sessions".into())),
                ("action".into(), Json::String("replay".into())),
                (
                    "path".into(),
                    Json::String(jsonl.to_string_lossy().into_owned()),
                ),
                ("count".into(), Json::Number(entries.len() as f64)),
                ("total".into(), Json::Number(total as f64)),
                ("malformed".into(), Json::Number(malformed as f64)),
                ("events".into(), Json::Number(events as f64)),
                ("vehicle_verified".into(), Json::Bool(false)),
                ("frames".into(), Json::Array(entries)),
            ])))
        }
        other => Err(Error::Protocol(format!(
            "unknown sessions action '{other}' (try list|show|replay)"
        ))),
    }
}

fn kline_command_allowed(cmd: &str) -> bool {
    cmd.starts_with("kwp-") || cmd.starts_with("kwp1281-")
}

/// Raw-CAN transport for the read-only TP2.0 commands. Returns `None` when no
/// explicit transport was requested (Simulation uses the in-process TP2.0 sim).
fn open_tp20_explicit_transport(parsed: &Parsed) -> Result<Option<CliTransport>> {
    if let Some(port) = &parsed.slcan {
        let transport = CliTransport::Slcan(
            openlaunch_core::slcan::SlcanTransport::open_with_bitrate(
                port,
                parsed.baud,
                parsed.slcan_bitrate,
            )?,
        );
        return Ok(Some(wrap_session_log(parsed, transport)?));
    }
    if let Some(iface) = &parsed.can {
        #[cfg(target_os = "linux")]
        {
            let transport = CliTransport::Can(SocketCanTransport::open(iface)?);
            return Ok(Some(wrap_session_log(parsed, transport)?));
        }
        #[cfg(not(target_os = "linux"))]
        {
            let _ = iface;
            return Err(Error::Protocol(
                "--can (SocketCAN) is only supported on Linux; use --slcan on this platform".into(),
            ));
        }
    }
    if let Some(raw) = &parsed.elm {
        let (addr, baud) = split_elm_addr(raw, parsed.baud)?;
        let transport = CliTransport::Elm(Elm327Transport::connect(&addr, baud)?);
        return Ok(Some(wrap_session_log(parsed, transport)?));
    }
    if parsed.doip.is_some() || parsed.j2534.is_some() || parsed.kline.is_some() {
        return Err(Error::Protocol(
            "tp20-* supports raw 11-bit CAN transports (--can/--slcan/--elm); --doip/--j2534/--kline are not TP2.0 carriers".into(),
        ));
    }
    Ok(None)
}

/// Parse the optional TP2.0 destination logical address (default 0x01).
/// Accepts decimal (`10`) or hexadecimal (`0x0A` / `0A`).
fn parse_tp20_dest(raw: Option<&String>) -> Result<u8> {
    let Some(raw) = raw else {
        return Ok(tp20::DEFAULT_DEST);
    };
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(Error::Protocol(
            "bad TP2.0 dest: empty (expected 0..255 or 0x00..0xFF)".into(),
        ));
    }
    let parsed = if let Some(hex) = trimmed
        .strip_prefix("0x")
        .or_else(|| trimmed.strip_prefix("0X"))
    {
        u8::from_str_radix(hex, 16)
    } else if trimmed.chars().all(|c| c.is_ascii_digit()) {
        trimmed.parse::<u8>()
    } else if trimmed.chars().all(|c| c.is_ascii_hexdigit()) {
        u8::from_str_radix(trimmed, 16)
    } else {
        return Err(Error::Protocol(format!(
            "bad TP2.0 dest '{raw}' (expected 0..255 or 0x00..0xFF)"
        )));
    };
    parsed.map_err(|_| {
        Error::Protocol(format!(
            "bad TP2.0 dest '{raw}' (expected 0..255 or 0x00..0xFF)"
        ))
    })
}

enum Tp20CliLink {
    Sim(tp20::Tp20SimLink),
    Transport(tp20::Tp20TransportLink<CliTransport>),
}

impl Tp20Link for Tp20CliLink {
    fn send_frame(&mut self, frame: &Tp20CanFrame) -> Result<()> {
        match self {
            Tp20CliLink::Sim(link) => link.send_frame(frame),
            Tp20CliLink::Transport(link) => link.send_frame(frame),
        }
    }

    fn recv_frame(&mut self) -> Result<Option<Tp20CanFrame>> {
        match self {
            Tp20CliLink::Sim(link) => link.recv_frame(),
            Tp20CliLink::Transport(link) => link.recv_frame(),
        }
    }
}

fn tp20_can_ids_json(ids: TesterCanIds) -> Json {
    Json::Object(vec![
        (
            "setup_request".into(),
            Json::String(format!("0x{:03X}", ids.setup_request)),
        ),
        (
            "setup_response".into(),
            Json::String(format!("0x{:03X}", ids.setup_response)),
        ),
        (
            "tester_tx".into(),
            Json::String(format!("0x{:03X}", ids.tester_tx)),
        ),
        (
            "tester_rx".into(),
            Json::String(format!("0x{:03X}", ids.tester_rx)),
        ),
    ])
}

fn tp20_parameters_json(params: tp20::ChannelParameters) -> Json {
    Json::Object(vec![
        (
            "block_size".into(),
            Json::Number(f64::from(params.block_size)),
        ),
        ("t1".into(), Json::String(format!("0x{:02X}", params.t1))),
        ("t2".into(), Json::String(format!("0x{:02X}", params.t2))),
        ("t3".into(), Json::String(format!("0x{:02X}", params.t3))),
        ("t4".into(), Json::String(format!("0x{:02X}", params.t4))),
    ])
}

fn tp20_command(parsed: &Parsed, cmd: &str, args: &[String]) -> Result<String> {
    if !parsed.tp20 {
        return Err(Error::Protocol(format!(
            "{cmd} requires --tp20 (read-only VW TP2.0 flow; sim by default or --can/--slcan for real CAN)"
        )));
    }
    let dest = parse_tp20_dest(args.get(1))?;
    let explicit = open_tp20_explicit_transport(parsed)?;
    let (mut link, transport_label): (Tp20CliLink, String) = match explicit {
        Some(transport) => (
            Tp20CliLink::Transport(tp20::Tp20TransportLink::new(transport)),
            session_iface_label(parsed),
        ),
        None => {
            if parsed.mode.is_real() {
                return Err(Error::Protocol(
                    "tp20-* in real mode requires an explicit raw CAN transport (--can <iface> or --slcan <port>)".into(),
                ));
            }
            (
                Tp20CliLink::Sim(tp20::Tp20SimLink::new(dest)),
                "tp20-sim".to_string(),
            )
        }
    };

    let mut session = TesterSession::new(dest);
    let (can_ids, parameters) = match tp20::open_tp20_channel(&mut session, &mut link) {
        Ok(opened) => opened,
        Err(err) => {
            tp20::close_tp20_channel(&mut session, &mut link);
            return Err(err);
        }
    };

    let outcome = (|| -> Result<String> {
        let mut fields: Vec<(String, Json)> = vec![
            ("command".into(), Json::String(cmd.to_string())),
            (
                "mode".into(),
                Json::String(parsed.mode.as_str().to_string()),
            ),
            ("protocol".into(), Json::String("tp20".to_string())),
            ("transport".into(), Json::String(transport_label.clone())),
            ("dest".into(), Json::String(format!("0x{dest:02X}"))),
            ("vehicle_verified".into(), Json::Bool(false)),
            ("can_ids".into(), tp20_can_ids_json(can_ids)),
            ("parameters".into(), tp20_parameters_json(parameters)),
        ];
        match cmd {
            "tp20-ident" => {
                let mut idents: Vec<Json> = Vec::new();
                let mut unsupported: Vec<Json> = Vec::new();
                let mut ident_fields: Vec<(String, Json)> = Vec::new();
                for &(ident_id, field_name) in &tp20::TP20_IDENT_REQUESTS {
                    let request = [0x1A, ident_id];
                    let response = tp20::send_tp20_kwp_request(
                        &mut session,
                        &mut link,
                        parsed.mode,
                        &request,
                    )?;
                    match tp20::parse_read_ecu_identification(&response) {
                        Ok(ident) => {
                            ident_fields
                                .push((ident.name.to_string(), Json::String(ident.text.clone())));
                            idents.push(Json::Object(vec![
                                (
                                    "id".into(),
                                    Json::String(format!("0x{:02X}", ident.id)),
                                ),
                                ("name".into(), Json::String(ident.name.to_string())),
                                ("text".into(), Json::String(ident.text)),
                                ("raw".into(), Json::String(hex(&ident.raw))),
                            ]));
                        }
                        Err(Error::Nrc { code, .. }) => {
                            unsupported.push(Json::Object(vec![
                                (
                                    "id".into(),
                                    Json::String(format!("0x{ident_id:02X}")),
                                ),
                                (
                                    "name".into(),
                                    Json::String(field_name.to_string()),
                                ),
                                ("nrc".into(), Json::String(format!("0x{code:02X}"))),
                            ]));
                        }
                        Err(err) => return Err(err),
                    }
                }
                fields.push(("identifications".into(), Json::Array(idents)));
                fields.push(("ident".into(), Json::Object(ident_fields)));
                fields.push(("unsupported".into(), Json::Array(unsupported)));
            }
            "tp20-dtc" => {
                let request = [0x18u8, 0x02, 0xFF, 0x00];
                let response = tp20::send_tp20_kwp_request(
                    &mut session,
                    &mut link,
                    parsed.mode,
                    &request,
                )?;
                let dtcs = tp20::parse_dtc_by_status_response(&response)?;
                let entries: Vec<Json> = dtcs
                    .iter()
                    .map(|dtc| {
                        let bits: Vec<Json> = tp20::dtc_status_names(dtc.status)
                            .into_iter()
                            .map(|name| Json::String(name.to_string()))
                            .collect();
                        Json::Object(vec![
                            ("code".into(), Json::String(dtc.code.clone())),
                            ("raw_code".into(), Json::String(hex(&dtc.raw_code))),
                            (
                                "status".into(),
                                Json::String(format!("0x{:02X}", dtc.status)),
                            ),
                            ("status_bits".into(), Json::Array(bits)),
                        ])
                    })
                    .collect();
                fields.push(("request".into(), Json::String(hex(&request))));
                fields.push(("dtc_count".into(), Json::Number(dtcs.len() as f64)));
                fields.push(("dtcs".into(), Json::Array(entries)));
            }
            other => {
                return Err(Error::Protocol(format!(
                    "unknown tp20 command '{other}' (try tp20-ident|tp20-dtc)"
                )))
            }
        }
        Ok(json::stringify(&Json::Object(fields)))
    })();
    tp20::close_tp20_channel(&mut session, &mut link);
    outcome
}

fn run(parsed: &Parsed) -> Result<String> {
    let args = &parsed.args;
    let cmd = args
        .first()
        .ok_or_else(|| Error::Protocol(USAGE.into()))?
        .as_str();
    if parsed.kline.is_some() && !kline_command_allowed(cmd) {
        return Err(Error::Protocol(format!(
            "--kline is only supported with kwp-* and kwp1281-* commands (not '{cmd}')"
        )));
    }
    if parsed.kline.is_some() && parsed.iso9141 {
        return Err(Error::Protocol(
            "--kline cannot be combined with --iso9141".into(),
        ));
    }
    match cmd {
        "brands" => {
            let ids: Vec<Json> = BRANDS
                .iter()
                .map(|b| Json::String(b.id.to_string()))
                .collect();
            let mut entries = vec![("brands".into(), Json::Array(ids))];
            if let Some(dir) = &parsed.oem_dir {
                let cat = load_oem(parsed, dir)?;
                entries.push(("oem".into(), oem_catalog_json(&cat)));
            }
            Ok(json::stringify(&Json::Object(entries)))
        }
        "status" | "selfcheck" => status_command(parsed),
        "sessions" => sessions_command(parsed, args),
        "unified" => run_unified_cmd(args),
        "search" => search_command(parsed, args),
        "topology" => topology_command(parsed, args),
        "live-db" => live_db_command(parsed, args),
        "data-status" => data_status_command(parsed),
        "data-sync" => data_sync_command(parsed, args),
        "byo-import" => byo_import_command(parsed, args),
        "verify-session" => verify_session_command(parsed, args),
        "auto" => run_auto_cmd(parsed),
        "ports" => run_ports_cmd(),
        "doctor" => run_doctor_cmd(parsed, args),
        "rollback" => {
            let path = args
                .get(1)
                .ok_or_else(|| Error::Protocol(format!("missing backup.json\n{USAGE}")))?;
            if !parsed.mode.allows(0x2E) {
                return Err(Error::Blocked(format!(
                    "rollback is blocked in {} mode (requires --allow-write); backup {path} not applied",
                    parsed.mode.as_str()
                )));
            }
            let backup = BackupRecord::from_file(std::path::Path::new(path))?;
            let brand_profile = brand(Some(&backup.brand))?;
            let mut transport = open_transport(parsed, brand_profile)?;
            let mut client = make_client(&mut transport, parsed);
            let preflight = if parsed.mode == SafetyMode::RealWrite {
                Some(client.enforce_write_preflight()?.to_json())
            } else {
                None
            };
            client.diagnostic_session_control(backup.request_id, SESSION_EXTENDED)?;
            client.security_access_auto(backup.request_id, 0x01)?;
            let live_vin: Option<String> = match client.read_vin(backup.request_id) {
                Ok(vin) => Some(vin),
                Err(_) => brand_profile
                    .ecus
                    .first()
                    .and_then(|ecu| client.read_vin(ecu.request_id).ok()),
            };
            backup_guard::verify_rollback_vin(&backup, live_vin.as_deref())?;
            let restored = backup_guard::rollback_from_file(
                &mut client,
                std::path::Path::new(path),
            )?;
            Ok(json::stringify(&Json::Object(vec![
                ("command".into(), Json::String("rollback".into())),
                ("mode".into(), Json::String(parsed.mode.as_str().into())),
                ("brand".into(), Json::String(restored.brand.clone())),
                ("ecu".into(), Json::String(restored.ecu_name.clone())),
                ("did".into(), Json::String(format!("0x{:04X}", restored.did))),
                ("restored".into(), Json::String(restored.old_hex.clone())),
                ("backup".into(), Json::String(path.clone())),
                (
                    "preflight".into(),
                    preflight.unwrap_or(Json::Null),
                ),
                ("vehicle_verified".into(), Json::Bool(false)),
            ])))
        }
        "delphi" => {
            let dir = args
                .get(1)
                .map(String::as_str)
                .ok_or_else(|| Error::Protocol(format!("missing Delphi catalogs dir\n{USAGE}")))?;
            let action = args.get(2).map(String::as_str).unwrap_or("summary");
            if action.eq_ignore_ascii_case("summary") {
                let dataset = openlaunch_core::delphi_catalog::load_delphi_dataset(dir)?;
                return Ok(json::stringify(&Json::Object(vec![
                    ("command".into(), Json::String("delphi".into())),
                    ("mode".into(), Json::String("summary".into())),
                    ("dir".into(), Json::String(dir.to_string())),
                    ("summary".into(), dataset.summary_json()),
                ])));
            }
            if action.eq_ignore_ascii_case("brand") {
                let key = args.get(3).map(String::as_str).ok_or_else(|| {
                    Error::Protocol(format!("missing Delphi brand key\n{USAGE}"))
                })?;
                let dataset = openlaunch_core::delphi_catalog::load_delphi_dataset(dir)?;
                let brand = dataset.find_brand(key).ok_or_else(|| {
                    Error::Protocol(format!("Delphi brand '{key}' not found under {dir}"))
                })?;
                let mut fields = vec![
                    ("command".into(), Json::String("delphi".into())),
                    ("mode".into(), Json::String("brand".into())),
                    ("dir".into(), Json::String(dir.to_string())),
                    ("key".into(), Json::String(key.to_string())),
                ];
                if let Json::Object(summary) = brand.summary_json() {
                    fields.push(("summary".into(), Json::Object(summary)));
                }
                return Ok(json::stringify(&Json::Object(fields)));
            }
            if action.eq_ignore_ascii_case("dtc") {
                let key = args.get(3).map(String::as_str).ok_or_else(|| {
                    Error::Protocol(format!("missing Delphi DTC catalog key\n{USAGE}"))
                })?;
                let dataset = openlaunch_core::delphi_catalog::load_delphi_dataset(dir)?;
                let catalog = dataset.find_dtc(key).ok_or_else(|| {
                    Error::Protocol(format!("Delphi DTC catalog '{key}' not found under {dir}"))
                })?;
                let sample: Vec<Json> = catalog.dtcs.iter().take(20).map(|d| d.to_json()).collect();
                return Ok(json::stringify(&Json::Object(vec![
                    ("command".into(), Json::String("delphi".into())),
                    ("mode".into(), Json::String("dtc".into())),
                    ("dir".into(), Json::String(dir.to_string())),
                    ("key".into(), Json::String(key.to_string())),
                    ("summary".into(), catalog.summary_json()),
                    ("sample".into(), Json::Array(sample)),
                ])));
            }
            if action.eq_ignore_ascii_case("wmi") {
                let code = args.get(3).map(String::as_str).ok_or_else(|| {
                    Error::Protocol(format!("missing WMI/VIN code\n{USAGE}"))
                })?;
                let wmi_path = std::path::Path::new(dir)
                    .join("vin")
                    .join("wmi.json");
                let wmi_path = if wmi_path.is_file() {
                    wmi_path
                } else {
                    let alt = std::path::Path::new(dir).join("wmi.json");
                    if alt.is_file() {
                        alt
                    } else {
                        return Err(Error::Io(format!(
                            "vin/wmi.json not found under {dir}"
                        )));
                    }
                };
                let catalog = openlaunch_core::delphi_catalog::load_delphi_wmi(
                    &wmi_path.to_string_lossy(),
                )?;
                let matched = catalog.lookup(code);
                let entry = matched
                    .as_ref()
                    .map(|m| m.to_json())
                    .unwrap_or(Json::Null);
                return Ok(json::stringify(&Json::Object(vec![
                    ("command".into(), Json::String("delphi".into())),
                    ("mode".into(), Json::String("wmi".into())),
                    ("dir".into(), Json::String(dir.to_string())),
                    ("code".into(), Json::String(code.trim().to_ascii_uppercase())),
                    ("found".into(), Json::Bool(matched.is_some())),
                    ("match".into(), entry),
                    ("summary".into(), catalog.summary_json()),
                ])));
            }
            if action.eq_ignore_ascii_case("search-did") {
                let query = args.get(3).map(String::as_str).unwrap_or("");
                let limit: usize = args
                    .get(4)
                    .and_then(|v| v.parse().ok())
                    .unwrap_or(20);
                let dataset = openlaunch_core::delphi_catalog::load_delphi_dataset(dir)?;
                let hits: Vec<Json> = dataset
                    .search_dids(query, limit)
                    .into_iter()
                    .map(|h| h.to_json())
                    .collect();
                return Ok(json::stringify(&Json::Object(vec![
                    ("command".into(), Json::String("delphi".into())),
                    ("mode".into(), Json::String("search-did".into())),
                    ("dir".into(), Json::String(dir.to_string())),
                    ("query".into(), Json::String(query.to_string())),
                    ("count".into(), Json::Number(hits.len() as f64)),
                    ("matches".into(), Json::Array(hits)),
                ])));
            }
            Err(Error::Protocol(format!(
                "unknown delphi action '{action}' (try summary|brand|dtc|wmi|search-did)\n{USAGE}"
            )))
        }
        "dtc-bulk" => {
            let dir = args
                .get(1)
                .map(String::as_str)
                .ok_or_else(|| Error::Protocol(format!("missing data/global dir\n{USAGE}")))?;
            let action = args.get(2).map(String::as_str).unwrap_or("summary");
            let index = openlaunch_core::dtc_bulk::load_dtc_bulk_dir(dir)?;
            if action.eq_ignore_ascii_case("summary") {
                return Ok(json::stringify(&Json::Object(vec![
                    ("command".into(), Json::String("dtc-bulk".into())),
                    ("mode".into(), Json::String("summary".into())),
                    ("dir".into(), Json::String(dir.to_string())),
                    ("summary".into(), index.summary_json()),
                ])));
            }
            if action.eq_ignore_ascii_case("lookup") {
                let code = args.get(3).map(String::as_str).ok_or_else(|| {
                    Error::Protocol(format!("missing DTC code\n{USAGE}"))
                })?;
                let brand = args.get(4).map(String::as_str);
                let found = index.lookup_code(code, brand).is_some();
                return Ok(json::stringify(&Json::Object(vec![
                    ("command".into(), Json::String("dtc-bulk".into())),
                    ("mode".into(), Json::String("lookup".into())),
                    ("dir".into(), Json::String(dir.to_string())),
                    ("code".into(), Json::String(code.trim().to_ascii_uppercase())),
                    (
                        "brand".into(),
                        brand
                            .map(|b| Json::String(b.to_string()))
                            .unwrap_or(Json::Null),
                    ),
                    ("found".into(), Json::Bool(found)),
                    ("entry".into(), index.lookup_json(code, brand)),
                ])));
            }
            if action.eq_ignore_ascii_case("search") {
                let query = args.get(3).map(String::as_str).unwrap_or("");
                let limit: usize = args
                    .get(4)
                    .and_then(|v| v.parse().ok())
                    .filter(|n: &usize| *n > 0)
                    .unwrap_or(20);
                let matches = index.search_codes(query, None, limit);
                let results: Vec<Json> = matches.iter().map(|e| e.to_json()).collect();
                return Ok(json::stringify(&Json::Object(vec![
                    ("command".into(), Json::String("dtc-bulk".into())),
                    ("mode".into(), Json::String("search".into())),
                    ("dir".into(), Json::String(dir.to_string())),
                    ("query".into(), Json::String(query.to_string())),
                    ("count".into(), Json::Number(results.len() as f64)),
                    ("results".into(), Json::Array(results)),
                ])));
            }
            if action.eq_ignore_ascii_case("bmw-numbers") {
                let catalog = openlaunch_core::dtc_bulk::load_bmw_numbers(dir)?;
                let query = args.get(3).map(|s| s.trim()).unwrap_or("");
                let limit: usize = args
                    .get(4)
                    .and_then(|v| v.parse().ok())
                    .filter(|n: &usize| *n > 0)
                    .unwrap_or(20);
                let found = if query.is_empty() {
                    Json::Null
                } else {
                    catalog
                        .lookup(query)
                        .map(|e| e.to_json())
                        .unwrap_or(Json::Null)
                };
                let matches = if query.is_empty() {
                    Json::Array(Vec::new())
                } else {
                    Json::Array(
                        catalog
                            .search(query, limit)
                            .iter()
                            .map(|e| e.to_json())
                            .collect(),
                    )
                };
                return Ok(json::stringify(&Json::Object(vec![
                    ("command".into(), Json::String("dtc-bulk".into())),
                    ("mode".into(), Json::String("bmw-numbers".into())),
                    ("dir".into(), Json::String(dir.to_string())),
                    ("query".into(), Json::String(query.to_string())),
                    ("found".into(), Json::Bool(!matches!(found, Json::Null))),
                    ("entry".into(), found),
                    ("matches".into(), matches),
                    ("summary".into(), catalog.summary_json()),
                    ("vehicle_verified".into(), Json::Bool(false)),
                ])));
            }
            Err(Error::Protocol(format!(
                "unknown dtc-bulk action '{action}' (try summary|lookup|search|bmw-numbers)\n{USAGE}"
            )))
        }
        "caruspex" => {
            let root = args
                .get(1)
                .map(String::as_str)
                .ok_or_else(|| Error::Protocol(format!("missing data root dir\n{USAGE}")))?;
            let action = args.get(2).map(String::as_str).unwrap_or("summary");
            let catalog = openlaunch_core::caruspex::load_caruspex_ecus(root)?;
            let body = if action.eq_ignore_ascii_case("summary") {
                catalog.summary_json()
            } else if action.eq_ignore_ascii_case("search") {
                let query = args.get(3).map(String::as_str).unwrap_or("");
                let limit: usize = args
                    .get(4)
                    .and_then(|v| v.parse().ok())
                    .filter(|n: &usize| *n > 0)
                    .unwrap_or(20);
                let rows = catalog.search(query, limit);
                let total = catalog.search(query, usize::MAX).len();
                Json::Object(vec![
                    ("query".into(), Json::String(query.to_string())),
                    ("total".into(), Json::Number(total as f64)),
                    ("count".into(), Json::Number(rows.len() as f64)),
                    ("matches".into(), openlaunch_core::caruspex::lookup_json(&rows)),
                ])
            } else if action.eq_ignore_ascii_case("family") {
                let family = args.get(3).map(String::as_str).unwrap_or("");
                let rows = catalog.lookup_family(family);
                Json::Object(vec![
                    ("family".into(), Json::String(family.to_string())),
                    ("count".into(), Json::Number(rows.len() as f64)),
                    ("matches".into(), openlaunch_core::caruspex::lookup_json(&rows)),
                ])
            } else if action.eq_ignore_ascii_case("addr") {
                let request = args
                    .get(3)
                    .ok_or_else(|| Error::Protocol(format!("missing request CAN id\n{USAGE}")))?;
                let response = args
                    .get(4)
                    .ok_or_else(|| Error::Protocol(format!("missing response CAN id\n{USAGE}")))?;
                let rows = catalog.lookup_address(request, response);
                Json::Object(vec![
                    ("request".into(), Json::String(request.to_string())),
                    ("response".into(), Json::String(response.to_string())),
                    ("count".into(), Json::Number(rows.len() as f64)),
                    ("matches".into(), openlaunch_core::caruspex::lookup_json(&rows)),
                ])
            } else {
                return Err(Error::Protocol(format!(
                    "unknown caruspex action '{action}' (try summary|search|family|addr)\n{USAGE}"
                )));
            };
            Ok(json::stringify(&Json::Object(vec![
                ("command".into(), Json::String("caruspex".into())),
                ("mode".into(), Json::String(action.to_string())),
                ("root".into(), Json::String(root.to_string())),
                ("result".into(), body),
                ("vehicle_verified".into(), Json::Bool(false)),
            ])))
        }
        "psa-re" => {
            let root = args
                .get(1)
                .map(String::as_str)
                .ok_or_else(|| Error::Protocol(format!("missing psa-re-parsed root dir\n{USAGE}")))?;
            let action = args.get(2).map(String::as_str).unwrap_or("summary");
            let catalog = openlaunch_core::psa_re::load_psa_re_ecus(root)?;
            let body = if action.eq_ignore_ascii_case("summary") {
                catalog.summary_json()
            } else if action.eq_ignore_ascii_case("platform") {
                let name = args.get(3).map(String::as_str).unwrap_or("");
                let rows = catalog.ecus_for_platform(name);
                Json::Object(vec![
                    ("platform".into(), Json::String(name.to_string())),
                    ("count".into(), Json::Number(rows.len() as f64)),
                    (
                        "matches".into(),
                        Json::Array(rows.iter().map(|e| e.summary_json()).collect()),
                    ),
                ])
            } else if action.eq_ignore_ascii_case("node") {
                let name = args.get(3).map(String::as_str).unwrap_or("");
                let rows = catalog.ecus_for_node(name);
                Json::Object(vec![
                    ("node".into(), Json::String(name.to_string())),
                    ("count".into(), Json::Number(rows.len() as f64)),
                    (
                        "matches".into(),
                        Json::Array(rows.iter().map(|e| e.summary_json()).collect()),
                    ),
                ])
            } else if action.eq_ignore_ascii_case("model") {
                let name = args.get(3).map(String::as_str).unwrap_or("");
                let rows = catalog.ecus_for_model(name);
                Json::Object(vec![
                    ("model".into(), Json::String(name.to_string())),
                    ("count".into(), Json::Number(rows.len() as f64)),
                    (
                        "matches".into(),
                        Json::Array(rows.iter().map(|e| e.summary_json()).collect()),
                    ),
                ])
            } else if action.eq_ignore_ascii_case("part") {
                let part = args.get(3).map(String::as_str).unwrap_or("");
                let hits = catalog.lookup_part(part);
                let matches: Vec<Json> = hits
                    .iter()
                    .map(|hit| {
                        Json::Object(vec![
                            ("ecu".into(), hit.ecu.summary_json()),
                            ("variant".into(), Json::String(hit.variant.name.clone())),
                            (
                                "parts".into(),
                                Json::Array(
                                    hit.variant
                                        .parts
                                        .iter()
                                        .cloned()
                                        .map(Json::String)
                                        .collect(),
                                ),
                            ),
                            (
                                "cars".into(),
                                Json::Array(
                                    hit.variant
                                        .cars
                                        .iter()
                                        .cloned()
                                        .map(Json::String)
                                        .collect(),
                                ),
                            ),
                        ])
                    })
                    .collect();
                Json::Object(vec![
                    ("part".into(), Json::String(part.to_string())),
                    ("count".into(), Json::Number(matches.len() as f64)),
                    ("matches".into(), Json::Array(matches)),
                ])
            } else {
                return Err(Error::Protocol(format!(
                    "unknown psa-re action '{action}' (try summary|platform|node|model|part)\n{USAGE}"
                )));
            };
            Ok(json::stringify(&Json::Object(vec![
                ("command".into(), Json::String("psa-re".into())),
                ("mode".into(), Json::String(action.to_string())),
                ("root".into(), Json::String(root.to_string())),
                ("result".into(), body),
                ("vehicle_verified".into(), Json::Bool(false)),
            ])))
        }
        "caruspex-tools" => {
            let root = args
                .get(1)
                .map(String::as_str)
                .ok_or_else(|| Error::Protocol(format!("missing data root dir\n{USAGE}")))?;
            let action = args.get(2).map(String::as_str).unwrap_or("summary");
            let catalog = openlaunch_core::caruspex::load_caruspex_tools_if_present(root)?
                .ok_or_else(|| {
                    Error::Io(format!(
                        "caruspex tools CSV directory not found under {root}"
                    ))
                })?;
            let body = if action.eq_ignore_ascii_case("summary") {
                catalog.summary_json()
            } else if action.eq_ignore_ascii_case("lookup") {
                let family = args.get(3).map(String::as_str).unwrap_or("");
                let code = args.get(4).map(String::as_str).unwrap_or("");
                let lookup = catalog.lookup(family, code);
                Json::Object(vec![
                    ("family".into(), Json::String(family.to_string())),
                    ("code".into(), Json::String(code.to_string())),
                    (
                        "scopes".into(),
                        Json::Array(lookup.scopes.iter().map(|s| s.to_json()).collect()),
                    ),
                    (
                        "unconfirmed".into(),
                        lookup.unconfirmed.map_or(Json::Null, |u| u.to_json()),
                    ),
                    (
                        "variant".into(),
                        lookup.variant.map_or(Json::Null, |v| v.to_json()),
                    ),
                ])
            } else if action.eq_ignore_ascii_case("search") {
                let query = args.get(3).map(String::as_str).unwrap_or("");
                let limit: usize = args
                    .get(4)
                    .and_then(|v| v.parse().ok())
                    .filter(|n: &usize| *n > 0)
                    .unwrap_or(20);
                let hits = catalog.search(query, limit);
                Json::Object(vec![
                    ("query".into(), Json::String(query.to_string())),
                    ("count".into(), Json::Number(hits.len() as f64)),
                    (
                        "matches".into(),
                        Json::Array(hits.iter().map(|h| h.to_json()).collect()),
                    ),
                ])
            } else {
                return Err(Error::Protocol(format!(
                    "unknown caruspex-tools action '{action}' (try summary|lookup|search)\n{USAGE}"
                )));
            };
            Ok(json::stringify(&Json::Object(vec![
                ("command".into(), Json::String("caruspex-tools".into())),
                ("mode".into(), Json::String(action.to_string())),
                ("result".into(), body),
                ("vehicle_verified".into(), Json::Bool(false)),
            ])))
        }
        "psa-re-diag" => {
            let root = args
                .get(1)
                .map(String::as_str)
                .ok_or_else(|| Error::Protocol(format!("missing psa-re-parsed root dir\n{USAGE}")))?;
            let action = args.get(2).map(String::as_str).unwrap_or("summary");
            let catalog = openlaunch_core::psa_re_diag::load_psa_re_diag_if_present(root)?
                .ok_or_else(|| Error::Io(format!("PSA-RE diag JSON not found under {root}")))?;
            let body = if action.eq_ignore_ascii_case("summary") {
                catalog.summary_json()
            } else if action.eq_ignore_ascii_case("lookup") {
                let category = args.get(3).map(String::as_str).unwrap_or("");
                let code = args.get(4).map(String::as_str).unwrap_or("");
                let rows = catalog.lookup(Some(category), None, None, None, Some(code), None);
                Json::Object(vec![
                    ("category".into(), Json::String(category.to_string())),
                    ("code".into(), Json::String(code.to_string())),
                    ("count".into(), Json::Number(rows.len() as f64)),
                    (
                        "matches".into(),
                        Json::Array(rows.iter().map(|r| r.to_json()).collect()),
                    ),
                ])
            } else if action.eq_ignore_ascii_case("search") {
                let query = args.get(3).map(String::as_str).unwrap_or("");
                let limit: usize = args
                    .get(4)
                    .and_then(|v| v.parse().ok())
                    .filter(|n: &usize| *n > 0)
                    .unwrap_or(20);
                let rows = catalog.search(query, limit);
                Json::Object(vec![
                    ("query".into(), Json::String(query.to_string())),
                    ("count".into(), Json::Number(rows.len() as f64)),
                    (
                        "matches".into(),
                        Json::Array(rows.iter().map(|r| r.to_json()).collect()),
                    ),
                ])
            } else {
                return Err(Error::Protocol(format!(
                    "unknown psa-re-diag action '{action}' (try summary|lookup|search)\n{USAGE}"
                )));
            };
            Ok(json::stringify(&Json::Object(vec![
                ("command".into(), Json::String("psa-re-diag".into())),
                ("mode".into(), Json::String(action.to_string())),
                ("root".into(), Json::String(root.to_string())),
                ("result".into(), body),
                ("vehicle_verified".into(), Json::Bool(false)),
            ])))
        }
        "psa-re-buses" => {
            let root = args
                .get(1)
                .map(String::as_str)
                .ok_or_else(|| Error::Protocol(format!("missing psa-re-parsed root dir\n{USAGE}")))?;
            let action = args.get(2).map(String::as_str).unwrap_or("summary");
            let catalog = openlaunch_core::psa_re_buses::load_psa_re_buses_if_present(root)?
                .ok_or_else(|| Error::Io(format!("PSA-RE bus JSON not found under {root}")))?;
            let body = if action.eq_ignore_ascii_case("summary") {
                catalog.summary_json()
            } else if action.eq_ignore_ascii_case("id") {
                let id = args.get(3).map(String::as_str).unwrap_or("");
                let platform = args.get(4).map(String::as_str);
                let rows = catalog.lookup_by_id(id, platform);
                Json::Object(vec![
                    ("id".into(), Json::String(id.to_string())),
                    ("platform".into(), platform.map_or(Json::Null, |p| Json::String(p.to_string()))),
                    ("count".into(), Json::Number(rows.len() as f64)),
                    ("matches".into(), Json::Array(rows.iter().map(|f| f.summary_json()).collect())),
                ])
            } else if action.eq_ignore_ascii_case("name") {
                let query = args.get(3).map(String::as_str).unwrap_or("");
                let rows = catalog.search_frames(query);
                Json::Object(vec![
                    ("query".into(), Json::String(query.to_string())),
                    ("count".into(), Json::Number(rows.len() as f64)),
                    ("matches".into(), Json::Array(rows.iter().map(|f| f.summary_json()).collect())),
                ])
            } else if action.eq_ignore_ascii_case("signal") {
                let query = args.get(3).map(String::as_str).unwrap_or("");
                let limit: usize = args
                    .get(4)
                    .and_then(|v| v.parse().ok())
                    .filter(|n: &usize| *n > 0)
                    .unwrap_or(20);
                let rows = catalog.search_signals(query);
                let matches: Vec<Json> = rows
                    .iter()
                    .take(limit)
                    .map(|(frame, signal)| {
                        Json::Object(vec![
                            ("platform".into(), Json::String(frame.platform.clone())),
                            ("bus".into(), Json::String(frame.bus.clone())),
                            ("frame_id".into(), Json::String(frame.id.clone())),
                            ("frame_name".into(), Json::String(frame.name.clone())),
                            ("signal".into(), Json::String(signal.name.clone())),
                            ("bits".into(), Json::String(signal.bits.clone())),
                            (
                                "type".into(),
                                signal
                                    .signal_type
                                    .as_ref()
                                    .map_or(Json::Null, |t| Json::String(t.clone())),
                            ),
                            (
                                "comment".into(),
                                signal
                                    .comment_en()
                                    .map_or(Json::Null, |c| Json::String(c.to_string())),
                            ),
                            (
                                "units".into(),
                                signal
                                    .units
                                    .as_ref()
                                    .map_or(Json::Null, |u| Json::String(u.clone())),
                            ),
                        ])
                    })
                    .collect();
                Json::Object(vec![
                    ("query".into(), Json::String(query.to_string())),
                    ("total".into(), Json::Number(rows.len() as f64)),
                    ("matches".into(), Json::Array(matches)),
                ])
            } else if action.eq_ignore_ascii_case("node") {
                let name = args.get(3).map(String::as_str).unwrap_or("");
                let platform = args.get(4).map(String::as_str);
                let nodes: Vec<Json> = catalog
                    .lookup_node(name, platform)
                    .iter()
                    .map(|n| {
                        let names: Vec<Json> = n
                            .name
                            .iter()
                            .map(|(k, v)| {
                                Json::Object(vec![
                                    ("lang".into(), Json::String(k.clone())),
                                    ("text".into(), Json::String(v.clone())),
                                ])
                            })
                            .collect();
                        Json::Object(vec![
                            ("platform".into(), Json::String(n.platform.clone())),
                            ("node".into(), Json::String(n.node.clone())),
                            ("names".into(), Json::Array(names)),
                            (
                                "buses".into(),
                                Json::Array(n.buses.iter().map(|b| Json::String(b.clone())).collect()),
                            ),
                            (
                                "ids".into(),
                                Json::Object(
                                    n.ids
                                        .iter()
                                        .map(|(k, v)| (k.clone(), Json::String(v.clone())))
                                        .collect(),
                                ),
                            ),
                            (
                                "alt".into(),
                                Json::Array(n.alt.iter().map(|a| Json::String(a.clone())).collect()),
                            ),
                        ])
                    })
                    .collect();
                Json::Object(vec![
                    ("node".into(), Json::String(name.to_string())),
                    ("count".into(), Json::Number(nodes.len() as f64)),
                    ("matches".into(), Json::Array(nodes)),
                ])
            } else if action.eq_ignore_ascii_case("car") {
                let query = args.get(3).map(String::as_str).unwrap_or("");
                let cars: Vec<Json> = catalog
                    .lookup_car(query)
                    .iter()
                    .map(|c| {
                        let codes: Vec<Json> = c
                            .codes
                            .iter()
                            .map(|(code, names)| {
                                Json::Object(vec![
                                    ("code".into(), Json::String(code.clone())),
                                    (
                                        "names".into(),
                                        Json::Array(
                                            names.iter().map(|n| Json::String(n.clone())).collect(),
                                        ),
                                    ),
                                ])
                            })
                            .collect();
                        Json::Object(vec![
                            ("id".into(), Json::String(c.id.clone())),
                            (
                                "brands".into(),
                                Json::Array(c.brands.iter().map(|b| Json::String(b.clone())).collect()),
                            ),
                            (
                                "names".into(),
                                Json::Array(c.names.iter().map(|n| Json::String(n.clone())).collect()),
                            ),
                            (
                                "platform".into(),
                                c.platform
                                    .as_ref()
                                    .map_or(Json::Null, |p| Json::String(p.clone())),
                            ),
                            (
                                "years".into(),
                                c.years.as_ref().map_or(Json::Null, |y| Json::String(y.clone())),
                            ),
                            ("codes".into(), Json::Array(codes)),
                            (
                                "versions".into(),
                                Json::Number(c.versions.len() as f64),
                            ),
                        ])
                    })
                    .collect();
                Json::Object(vec![
                    ("query".into(), Json::String(query.to_string())),
                    ("count".into(), Json::Number(cars.len() as f64)),
                    ("matches".into(), Json::Array(cars)),
                ])
            } else {
                return Err(Error::Protocol(format!(
                    "unknown psa-re-buses action '{action}' (try summary|id|name|signal|node|car)\n{USAGE}"
                )));
            };
            Ok(json::stringify(&Json::Object(vec![
                ("command".into(), Json::String("psa-re-buses".into())),
                ("mode".into(), Json::String(action.to_string())),
                ("root".into(), Json::String(root.to_string())),
                ("result".into(), body),
                ("vehicle_verified".into(), Json::Bool(false)),
            ])))
        }
        "subaru-dit" => {
            let root = args
                .get(1)
                .map(String::as_str)
                .ok_or_else(|| Error::Protocol(format!("missing Subaru DIT data root\n{USAGE}")))?;
            let action = args.get(2).map(String::as_str).unwrap_or("summary");
            let catalog = openlaunch_core::subaru_dit::load_subaru_dit_if_present(root)?
                .ok_or_else(|| {
                    Error::Io(format!(
                        "Subaru DIT corpus not found under {root} (run tools/fetch_subaru_dit.py)"
                    ))
                })?;
            let param_json = |m: &openlaunch_core::subaru_dit::LoggerParameterMatch<'_>| {
                let addrs: Vec<Json> = m
                    .parameter
                    .addresses
                    .iter()
                    .map(|a| {
                        Json::Object(vec![
                            ("address".into(), Json::String(a.address.clone())),
                            (
                                "length".into(),
                                a.length.map_or(Json::Null, |v| Json::Number(v as f64)),
                            ),
                            (
                                "ecu_ids".into(),
                                Json::Array(
                                    a.ecu_ids
                                        .iter()
                                        .map(|id| Json::String(id.clone()))
                                        .collect(),
                                ),
                            ),
                        ])
                    })
                    .collect();
                Json::Object(vec![
                    ("profile".into(), Json::String(m.profile_name.to_string())),
                    ("file".into(), Json::String(m.file_name.to_string())),
                    ("protocol".into(), Json::String(m.protocol_id.to_string())),
                    ("id".into(), Json::String(m.parameter.id.clone())),
                    ("name".into(), Json::String(m.parameter.name.clone())),
                    (
                        "kind".into(),
                        Json::String(m.parameter.kind.as_str().to_string()),
                    ),
                    (
                        "description".into(),
                        Json::String(m.parameter.description.clone()),
                    ),
                    (
                        "addresses".into(),
                        Json::Array(addrs),
                    ),
                    (
                        "conversions".into(),
                        Json::Number(m.parameter.conversions.len() as f64),
                    ),
                ])
            };
            let msg_json = |m: &openlaunch_core::subaru_dit::DbcMessageMatch<'_>| {
                Json::Object(vec![
                    ("source_path".into(), Json::String(m.source_path.to_string())),
                    ("id".into(), Json::String(format!("0x{:X}", m.message.id))),
                    ("name".into(), Json::String(m.message.name.clone())),
                    ("dlc".into(), Json::Number(m.message.dlc as f64)),
                    ("sender".into(), Json::String(m.message.sender.clone())),
                    (
                        "signals".into(),
                        Json::Number(m.message.signals.len() as f64),
                    ),
                ])
            };
            let signal_json = |m: &openlaunch_core::subaru_dit::DbcSignalMatch<'_>| {
                Json::Object(vec![
                    ("source_path".into(), Json::String(m.source_path.to_string())),
                    ("message".into(), Json::String(m.message.name.clone())),
                    ("message_id".into(), Json::String(format!("0x{:X}", m.message.id))),
                    ("name".into(), Json::String(m.signal.name.clone())),
                    ("start_bit".into(), Json::Number(m.signal.start_bit as f64)),
                    ("length".into(), Json::Number(m.signal.length as f64)),
                    ("little_endian".into(), Json::Bool(m.signal.little_endian)),
                    ("signed".into(), Json::Bool(m.signal.signed)),
                    ("scale".into(), Json::Number(m.signal.scale)),
                    ("offset".into(), Json::Number(m.signal.offset)),
                    ("unit".into(), Json::String(m.signal.unit.clone())),
                ])
            };
            let body = if action.eq_ignore_ascii_case("summary") {
                catalog.summary_json()
            } else if action.eq_ignore_ascii_case("profile") {
                let query = args.get(3).map(String::as_str).unwrap_or("");
                catalog
                    .lookup_profile(query)
                    .map(|p| p.summary_json())
                    .unwrap_or(Json::Null)
            } else if action.eq_ignore_ascii_case("param") {
                let query = args.get(3).map(String::as_str).unwrap_or("");
                let limit: usize = args
                    .get(4)
                    .and_then(|v| v.parse().ok())
                    .filter(|n: &usize| *n > 0)
                    .unwrap_or(20);
                let hits = catalog.search_parameters(query);
                let total = hits.len();
                Json::Object(vec![
                    ("query".into(), Json::String(query.to_string())),
                    ("total".into(), Json::Number(total as f64)),
                    (
                        "matches".into(),
                        Json::Array(hits.iter().take(limit).map(&param_json).collect()),
                    ),
                ])
            } else if action.eq_ignore_ascii_case("pid") {
                let raw = args.get(3).map(String::as_str).unwrap_or("");
                let clean = raw
                    .trim()
                    .strip_prefix("0x")
                    .or_else(|| raw.trim().strip_prefix("0X"))
                    .unwrap_or(raw.trim());
                let pid = u16::from_str_radix(clean, 16)
                    .map_err(|_| Error::Protocol(format!("invalid OBD PID hex '{raw}'")))?;
                let hits = catalog.lookup_pid(pid);
                Json::Object(vec![
                    ("pid".into(), Json::String(format!("0x{pid:02X}"))),
                    ("count".into(), Json::Number(hits.len() as f64)),
                    (
                        "matches".into(),
                        Json::Array(hits.iter().map(&param_json).collect()),
                    ),
                ])
            } else if action.eq_ignore_ascii_case("dtc") {
                let code = args.get(3).map(String::as_str).unwrap_or("");
                let hits: Vec<Json> = catalog
                    .lookup_dtc(code)
                    .iter()
                    .map(|m| {
                        Json::Object(vec![
                            ("profile".into(), Json::String(m.profile_name.to_string())),
                            ("file".into(), Json::String(m.file_name.to_string())),
                            ("protocol".into(), Json::String(m.protocol_id.to_string())),
                            ("id".into(), Json::String(m.dtc.id.clone())),
                            ("name".into(), Json::String(m.dtc.name.clone())),
                            ("code".into(), Json::String(m.dtc.code.clone())),
                            (
                                "mem_addr".into(),
                                m.dtc.mem_addr.as_ref().map_or(Json::Null, |v| {
                                    Json::String(v.clone())
                                }),
                            ),
                            (
                                "tmp_addr".into(),
                                m.dtc.tmp_addr.as_ref().map_or(Json::Null, |v| {
                                    Json::String(v.clone())
                                }),
                            ),
                        ])
                    })
                    .collect();
                Json::Object(vec![
                    ("code".into(), Json::String(code.to_string())),
                    ("count".into(), Json::Number(hits.len() as f64)),
                    ("matches".into(), Json::Array(hits)),
                ])
            } else if action.eq_ignore_ascii_case("dbc") {
                let query = args.get(3).map(String::as_str).unwrap_or("");
                let limit: usize = args
                    .get(4)
                    .and_then(|v| v.parse().ok())
                    .filter(|n: &usize| *n > 0)
                    .unwrap_or(20);
                let hits = catalog.search_dbc_messages(query);
                Json::Object(vec![
                    ("query".into(), Json::String(query.to_string())),
                    ("total".into(), Json::Number(hits.len() as f64)),
                    (
                        "matches".into(),
                        Json::Array(hits.iter().take(limit).map(&msg_json).collect()),
                    ),
                ])
            } else if action.eq_ignore_ascii_case("signal") {
                let query = args.get(3).map(String::as_str).unwrap_or("");
                let limit: usize = args
                    .get(4)
                    .and_then(|v| v.parse().ok())
                    .filter(|n: &usize| *n > 0)
                    .unwrap_or(20);
                let hits = catalog.search_dbc_signals(query);
                Json::Object(vec![
                    ("query".into(), Json::String(query.to_string())),
                    ("total".into(), Json::Number(hits.len() as f64)),
                    (
                        "matches".into(),
                        Json::Array(hits.iter().take(limit).map(&signal_json).collect()),
                    ),
                ])
            } else {
                return Err(Error::Protocol(format!(
                    "unknown subaru-dit action '{action}' (try summary|profile|param|pid|dtc|dbc|signal)\n{USAGE}"
                )));
            };
            Ok(json::stringify(&Json::Object(vec![
                ("command".into(), Json::String("subaru-dit".into())),
                ("mode".into(), Json::String(action.to_string())),
                ("root".into(), Json::String(catalog.root.clone())),
                ("result".into(), body),
                ("vehicle_verified".into(), Json::Bool(false)),
            ])))
        }
        "wican" => {
            let raw_path = args
                .get(1)
                .map(String::as_str)
                .ok_or_else(|| Error::Protocol(format!("missing WiCAN profiles JSON\n{USAGE}")))?;
            let path = {
                let p = std::path::Path::new(raw_path);
                if p.is_file() {
                    raw_path.to_string()
                } else if p.is_dir() {
                    let direct = p.join(openlaunch_core::wican_profiles::WICAN_PROFILES_REL_PATH);
                    if direct.is_file() {
                        direct.to_string_lossy().into_owned()
                    } else {
                        let alt = p.join("vehicle_profiles.json");
                        if alt.is_file() {
                            alt.to_string_lossy().into_owned()
                        } else {
                            return Err(Error::Io(format!(
                                "vehicle_profiles.json not found under {raw_path}"
                            )));
                        }
                    }
                } else {
                    return Err(Error::Io(format!("stat {raw_path}: no such file")));
                }
            };
            let action = args.get(2).map(String::as_str).unwrap_or("summary");
            let profiles = openlaunch_core::wican_profiles::load_wican_profiles(&path)?;
            if action.eq_ignore_ascii_case("summary") {
                let stats = profiles.stats();
                return Ok(json::stringify(&Json::Object(vec![
                    ("command".into(), Json::String("wican".into())),
                    ("mode".into(), Json::String("summary".into())),
                    ("path".into(), Json::String(path)),
                    ("summary".into(), wican_stats_json(&stats)),
                    ("summary_line".into(), Json::String(stats.summary_line())),
                ])));
            }
            if action.eq_ignore_ascii_case("search") {
                let query = args.get(3).map(String::as_str).unwrap_or("");
                let limit: usize = args
                    .get(4)
                    .and_then(|v| v.parse().ok())
                    .filter(|n: &usize| *n > 0)
                    .unwrap_or(50);
                let matches = profiles.search_profiles(query);
                let total = matches.len();
                let items: Vec<Json> = matches
                    .into_iter()
                    .take(limit)
                    .map(|m| {
                        Json::Object(vec![
                            ("car_model".into(), Json::String(m.car_model)),
                            ("pid".into(), Json::String(m.pid)),
                            (
                                "pid_init".into(),
                                m.pid_init.map(Json::String).unwrap_or(Json::Null),
                            ),
                            (
                                "frame_id".into(),
                                m.frame_id.map(Json::String).unwrap_or(Json::Null),
                            ),
                            ("name".into(), Json::String(m.name)),
                            ("expression".into(), Json::String(m.expression)),
                            ("unit".into(), Json::String(m.unit)),
                            ("class".into(), Json::String(m.class)),
                        ])
                    })
                    .collect();
                return Ok(json::stringify(&Json::Object(vec![
                    ("command".into(), Json::String("wican".into())),
                    ("mode".into(), Json::String("search".into())),
                    ("path".into(), Json::String(path)),
                    ("query".into(), Json::String(query.to_string())),
                    ("count".into(), Json::Number(total as f64)),
                    ("matches".into(), Json::Array(items)),
                ])));
            }
            if action.eq_ignore_ascii_case("eval") {
                let profile = args.get(3).map(String::as_str).ok_or_else(|| {
                    Error::Protocol(format!("missing WiCAN profile for eval\n{USAGE}"))
                })?;
                let expr = args.get(4).map(String::as_str).ok_or_else(|| {
                    Error::Protocol(format!("missing WiCAN expression for eval\n{USAGE}"))
                })?;
                let hex_bytes = args.get(5).map(String::as_str).ok_or_else(|| {
                    Error::Protocol(format!("missing bytes_hex for eval\n{USAGE}"))
                })?;
                let car = profiles.find_car(profile).ok_or_else(|| {
                    Error::Protocol(format!("WiCAN profile '{profile}' not found in {path}"))
                })?;
                let bytes = decode_wican_hex_bytes(hex_bytes)?;
                let value = openlaunch_core::wican_profiles::eval_wican_expr(expr, &bytes)?;
                if !value.is_finite() {
                    return Err(Error::Protocol(format!(
                        "WiCAN expression '{expr}' evaluated to non-finite value"
                    )));
                }
                return Ok(json::stringify(&Json::Object(vec![
                    ("command".into(), Json::String("wican".into())),
                    ("mode".into(), Json::String("eval".into())),
                    ("path".into(), Json::String(path)),
                    ("profile".into(), Json::String(car.car_model.clone())),
                    ("expr".into(), Json::String(expr.to_string())),
                    ("bytes".into(), Json::String(hex_bytes.to_string())),
                    ("value".into(), Json::Number(value)),
                ])));
            }
            Err(Error::Protocol(format!(
                "unknown wican action '{action}' (try summary|search|eval)\n{USAGE}"
            )))
        }
        "pypsadiag" => {
            let dir = args
                .get(1)
                .map(String::as_str)
                .ok_or_else(|| Error::Protocol(format!("missing PyPSADiag dir\n{USAGE}")))?;
            let raw = std::path::Path::new(dir);
            let base = if raw.join("pypsadiag").is_dir() {
                raw.join("pypsadiag")
            } else {
                raw.to_path_buf()
            };
            let dtc_dir = base.join("data").join("dtc");
            let json_dir = base.join("json");
            let tr_path = base
                .join("i18n")
                .join("PyPSADiag_translated_tr.qt.ts");
            let action = args.get(2).map(String::as_str).unwrap_or("summary");
            if action.eq_ignore_ascii_case("summary") {
                let dtc = openlaunch_core::pypsadiag::parse_pypsadiag_dtc_dir(&dtc_dir)?;
                let ecus = openlaunch_core::pypsadiag::load_pypsadiag_ecus_dir(&json_dir)?;
                let tr = openlaunch_core::pypsadiag::load_qt_ts_translations(&tr_path)?;
                return Ok(json::stringify(&Json::Object(vec![
                    ("command".into(), Json::String("pypsadiag".into())),
                    ("mode".into(), Json::String("summary".into())),
                    ("dir".into(), Json::String(dir.to_string())),
                    (
                        "summary".into(),
                        openlaunch_core::pypsadiag::pypsadiag_summary_json(&dtc, &ecus, &tr),
                    ),
                ])));
            }
            if action.eq_ignore_ascii_case("dtc") {
                let filter = args.get(3).map(String::as_str).unwrap_or("");
                let limit: usize = args
                    .get(4)
                    .and_then(|v| v.parse().ok())
                    .filter(|n: &usize| *n > 0)
                    .unwrap_or(50);
                let catalog = openlaunch_core::pypsadiag::parse_pypsadiag_dtc_dir(&dtc_dir)?;
                let matches = catalog.search(filter);
                let total = matches.len();
                let entries: Vec<Json> = matches
                    .iter()
                    .take(limit)
                    .map(|e| e.to_json())
                    .collect();
                let exact = catalog
                    .lookup(filter)
                    .map(|e| e.to_json())
                    .unwrap_or(Json::Null);
                return Ok(json::stringify(&Json::Object(vec![
                    ("command".into(), Json::String("pypsadiag".into())),
                    ("mode".into(), Json::String("dtc".into())),
                    ("dir".into(), Json::String(dir.to_string())),
                    ("filter".into(), Json::String(filter.to_string())),
                    ("summary".into(), catalog.summary_json()),
                    ("count".into(), Json::Number(total as f64)),
                    ("entries".into(), Json::Array(entries)),
                    ("exact".into(), exact),
                ])));
            }
            if action.eq_ignore_ascii_case("ecus") {
                let filter = args.get(3).map(String::as_str).unwrap_or("");
                let limit: usize = args
                    .get(4)
                    .and_then(|v| v.parse().ok())
                    .filter(|n: &usize| *n > 0)
                    .unwrap_or(50);
                let ecus = openlaunch_core::pypsadiag::load_pypsadiag_ecus_dir(&json_dir)?;
                let q = filter.trim().to_lowercase();
                let zone_hits = if q.is_empty() {
                    Vec::new()
                } else {
                    openlaunch_core::pypsadiag::search_coding_zones(&ecus, filter)
                };
                let mut matched: Vec<&openlaunch_core::pypsadiag::PyPsadiagEcu> = Vec::new();
                for ecu in &ecus {
                    let hit = q.is_empty()
                        || ecu.source.to_lowercase().contains(&q)
                        || ecu.name.to_lowercase().contains(&q)
                        || ecu.keys.iter().any(|k| {
                            k.label.to_lowercase().contains(&q)
                                || k.value.to_lowercase().contains(&q)
                        })
                        || zone_hits.iter().any(|zh| zh.ecu.source == ecu.source);
                    if hit {
                        matched.push(ecu);
                    }
                }
                let total = matched.len();
                let items: Vec<Json> = matched
                    .iter()
                    .take(limit)
                    .map(|e| e.summary_json())
                    .collect();
                return Ok(json::stringify(&Json::Object(vec![
                    ("command".into(), Json::String("pypsadiag".into())),
                    ("mode".into(), Json::String("ecus".into())),
                    ("dir".into(), Json::String(dir.to_string())),
                    ("filter".into(), Json::String(filter.to_string())),
                    (
                        "summary".into(),
                        openlaunch_core::pypsadiag::ecus_summary_json(&ecus),
                    ),
                    ("count".into(), Json::Number(total as f64)),
                    ("ecus".into(), Json::Array(items)),
                ])));
            }
            if action.eq_ignore_ascii_case("tr-search") {
                let query = args.get(3).map(String::as_str).ok_or_else(|| {
                    Error::Protocol(format!("missing TR translation query\n{USAGE}"))
                })?;
                let limit: usize = args
                    .get(4)
                    .and_then(|v| v.parse().ok())
                    .unwrap_or(20);
                let tr = openlaunch_core::pypsadiag::load_qt_ts_translations(&tr_path)?;
                let matches = tr.search(query, limit);
                let items: Vec<Json> = matches.iter().map(|m| m.to_json()).collect();
                return Ok(json::stringify(&Json::Object(vec![
                    ("command".into(), Json::String("pypsadiag".into())),
                    ("mode".into(), Json::String("tr-search".into())),
                    ("dir".into(), Json::String(dir.to_string())),
                    ("query".into(), Json::String(query.to_string())),
                    ("summary".into(), tr.summary_json()),
                    ("count".into(), Json::Number(items.len() as f64)),
                    ("matches".into(), Json::Array(items)),
                ])));
            }
            if action.eq_ignore_ascii_case("metadata") {
                let meta = openlaunch_core::pypsadiag::load_pypsadiag_metadata(base.join("data"))?;
                let filter = args.get(3).map(|s| s.trim()).unwrap_or("");
                let limit: usize = args
                    .get(4)
                    .and_then(|v| v.parse().ok())
                    .filter(|n: &usize| *n > 0)
                    .unwrap_or(50);
                let failure_matches: Vec<Json> = meta
                    .search_failure_types(filter, limit)
                    .iter()
                    .map(|e| e.to_json())
                    .collect();
                let family_matches: Vec<Json> = meta
                    .search_ecu_families(filter, limit)
                    .iter()
                    .map(|e| e.to_json())
                    .collect();
                let supplier_matches: Vec<Json> = meta
                    .search_ecu_suppliers(filter, limit)
                    .iter()
                    .map(|e| e.to_json())
                    .collect();
                return Ok(json::stringify(&Json::Object(vec![
                    ("command".into(), Json::String("pypsadiag".into())),
                    ("mode".into(), Json::String("metadata".into())),
                    ("dir".into(), Json::String(dir.to_string())),
                    ("filter".into(), Json::String(filter.to_string())),
                    ("summary".into(), meta.summary_json()),
                    ("failure_types".into(), Json::Array(failure_matches)),
                    ("ecu_families".into(), Json::Array(family_matches)),
                    ("ecu_suppliers".into(), Json::Array(supplier_matches)),
                ])));
            }
            Err(Error::Protocol(format!(
                "unknown pypsadiag action '{action}' (try summary|dtc|ecus|tr-search|metadata)\n{USAGE}"
            )))
        }
        "bmw-extra" => {
            let root = args
                .get(1)
                .map(String::as_str)
                .ok_or_else(|| Error::Protocol(format!("missing BMW/Mercedes data dir\n{USAGE}")))?;
            let action = args.get(2).map(String::as_str).ok_or_else(|| {
                Error::Protocol(format!("missing bmw-extra action (bimmercode|ms4x|mb-w203)\n{USAGE}"))
            })?;
            if action.eq_ignore_ascii_case("bimmercode") {
                let query = args.get(3).map(String::as_str).ok_or_else(|| {
                    Error::Protocol(format!("missing BimmerCode code or query\n{USAGE}"))
                })?;
                let limit: usize = args
                    .get(4)
                    .and_then(|v| v.parse().ok())
                    .filter(|n: &usize| *n > 0)
                    .unwrap_or(20);
                let dir = resolve_marked_dir(
                    root,
                    &[
                        "bmw/gtsulaia-bimmercode/data",
                        "gtsulaia-bimmercode/data",
                        "bmw/gtsulaia-bimmercode",
                    ],
                    &["codes.json", "data.json"],
                    "BimmerCode data directory",
                )?;
                let dataset = openlaunch_core::bmw_mb_extra::load_bimmercode_dir(&dir)?;
                let exact_count = openlaunch_core::bmw_mb_extra::lookup_bimmercode_all(
                    &dataset, query,
                )
                .len();
                let exact = dataset.lookup_json(query);
                let matches = dataset.search_json(query, limit);
                let match_count = matches.as_array().map(|a| a.len()).unwrap_or(0);
                return Ok(json::stringify(&Json::Object(vec![
                    ("command".into(), Json::String("bmw-extra".into())),
                    ("mode".into(), Json::String("bimmercode".into())),
                    ("data_dir".into(), Json::String(root.to_string())),
                    ("resolved_dir".into(), Json::String(dir)),
                    ("query".into(), Json::String(query.to_string())),
                    ("summary".into(), dataset.summary_json()),
                    ("exact".into(), exact),
                    ("exact_count".into(), Json::Number(exact_count as f64)),
                    ("count".into(), Json::Number(match_count as f64)),
                    ("matches".into(), matches),
                ])));
            }
            if action.eq_ignore_ascii_case("ms4x") {
                let filter = args.get(3).map(String::as_str).unwrap_or("");
                let limit: usize = args
                    .get(4)
                    .and_then(|v| v.parse().ok())
                    .filter(|n: &usize| *n > 0)
                    .unwrap_or(20);
                let dir = resolve_marked_dir(
                    root,
                    &["bmw"],
                    &["ms42_can_wiki.txt", "ms43_can_wiki.txt"],
                    "MS4x CAN wiki files",
                )?;
                let dataset = openlaunch_core::bmw_mb_extra::load_ms4x_can_dir(&dir)?;
                let (count, matches) = if filter.trim().is_empty() {
                    (0usize, Json::Array(Vec::new()))
                } else {
                    let hits = dataset.search_messages(filter, limit).len();
                    (
                        hits,
                        dataset.search_messages_json(filter, limit),
                    )
                };
                return Ok(json::stringify(&Json::Object(vec![
                    ("command".into(), Json::String("bmw-extra".into())),
                    ("mode".into(), Json::String("ms4x".into())),
                    ("data_dir".into(), Json::String(root.to_string())),
                    ("resolved_dir".into(), Json::String(dir)),
                    ("filter".into(), Json::String(filter.to_string())),
                    ("summary".into(), dataset.summary_json()),
                    ("count".into(), Json::Number(count as f64)),
                    ("matches".into(), matches),
                ])));
            }
            if action.eq_ignore_ascii_case("mb-w203") {
                let filter = args.get(3).map(String::as_str).unwrap_or("");
                let limit: usize = args
                    .get(4)
                    .and_then(|v| v.parse().ok())
                    .filter(|n: &usize| *n > 0)
                    .unwrap_or(10);
                let csv_dir = resolve_marked_dir(
                    root,
                    &["staged/google_sheets", "google_sheets"],
                    &["mercedes_w203_can__IC_Display.csv"],
                    "Mercedes W203 CSV tabs",
                )?;
                let canbus_dir = resolve_marked_dir(
                    root,
                    &["mercedes/w203-canbus", "w203-canbus"],
                    &["ARDUINO_CODE"],
                    "Mercedes W203 CAN source",
                )?;
                let w204_dir = resolve_marked_dir(
                    root,
                    &["mercedes/mbux-port/204", "mbux-port/204"],
                    &["BODY_BUS.txt", "CHASSIS_BUS.txt"],
                    "Mercedes W204 bus logs",
                )?;
                let csv = openlaunch_core::bmw_mb_extra::load_w203_csv_dir(&csv_dir)?;
                let canbus = openlaunch_core::bmw_mb_extra::load_w203_canbus_dir(&canbus_dir)?;
                let w204 = openlaunch_core::bmw_mb_extra::load_w204_dir(&w204_dir)?;
                let summary = Json::Object(vec![
                    ("w203_csv".into(), csv.summary_json()),
                    ("w203_canbus".into(), canbus.summary_json()),
                    ("w204".into(), w204.summary_json()),
                ]);
                let (count, csv_matches, canbus_matches, w204_matches) =
                    if filter.trim().is_empty() {
                        (
                            0usize,
                            Json::Array(Vec::new()),
                            Json::Array(Vec::new()),
                            Json::Array(Vec::new()),
                        )
                    } else {
                        let c1 = openlaunch_core::bmw_mb_extra::search_w203(&csv, filter, limit).len();
                        let c2 = canbus.search(filter, limit).len();
                        let c3 = openlaunch_core::bmw_mb_extra::search_w204_frames(
                            &w204, filter, limit,
                        )
                        .len();
                        (
                            c1 + c2 + c3,
                            csv.search_json(filter, limit),
                            canbus.search_json(filter, limit),
                            w204.search_json(filter, limit),
                        )
                    };
                return Ok(json::stringify(&Json::Object(vec![
                    ("command".into(), Json::String("bmw-extra".into())),
                    ("mode".into(), Json::String("mb-w203".into())),
                    ("data_dir".into(), Json::String(root.to_string())),
                    ("resolved_dirs".into(), Json::Object(vec![
                        ("w203_csv".into(), Json::String(csv_dir)),
                        ("w203_canbus".into(), Json::String(canbus_dir)),
                        ("w204".into(), Json::String(w204_dir)),
                    ])),
                    ("filter".into(), Json::String(filter.to_string())),
                    ("summary".into(), summary),
                    ("count".into(), Json::Number(count as f64)),
                    ("w203_csv_matches".into(), csv_matches),
                    ("w203_canbus_matches".into(), canbus_matches),
                    ("w204_matches".into(), w204_matches),
                ])));
            }
            Err(Error::Protocol(format!(
                "unknown bmw-extra action '{action}' (try bimmercode|ms4x|mb-w203)\n{USAGE}"
            )))
        }
        "renault-wp9" => {
            let root = args
                .get(1)
                .map(String::as_str)
                .ok_or_else(|| Error::Protocol(format!("missing Renault data dir\n{USAGE}")))?;
            let action = args.get(2).map(String::as_str).ok_or_else(|| {
                Error::Protocol(format!("missing renault-wp9 action (spring|k9k|r5|df)\n{USAGE}"))
            })?;
            if action.eq_ignore_ascii_case("spring") {
                let filter = args.get(3).map(String::as_str).unwrap_or("");
                let limit: usize = args
                    .get(4)
                    .and_then(|v| v.parse().ok())
                    .filter(|n: &usize| *n > 0)
                    .unwrap_or(20);
                let cat = openlaunch_core::renault_wp9::load_canze_spring_dir(root)?;
                let (dtc_count, dtc_matches, field_count, field_matches) =
                    if filter.trim().is_empty() {
                        (
                            0usize,
                            Json::Array(Vec::new()),
                            0usize,
                            Json::Array(Vec::new()),
                        )
                    } else {
                        (
                            cat.search_dtcs(filter, limit).len(),
                            cat.search_dtcs_json(filter, limit),
                            cat.search_fields(filter, limit).len(),
                            cat.search_fields_json(filter, limit),
                        )
                    };
                return Ok(json::stringify(&Json::Object(vec![
                    ("command".into(), Json::String("renault-wp9".into())),
                    ("mode".into(), Json::String("spring".into())),
                    ("root".into(), Json::String(root.to_string())),
                    ("filter".into(), Json::String(filter.to_string())),
                    ("summary".into(), cat.summary_json()),
                    ("dtc_count".into(), Json::Number(dtc_count as f64)),
                    ("dtc_matches".into(), dtc_matches),
                    ("field_count".into(), Json::Number(field_count as f64)),
                    ("field_matches".into(), field_matches),
                ])));
            }
            if action.eq_ignore_ascii_case("k9k") {
                let filter = args.get(3).map(String::as_str).unwrap_or("");
                let limit: usize = args
                    .get(4)
                    .and_then(|v| v.parse().ok())
                    .filter(|n: &usize| *n > 0)
                    .unwrap_or(20);
                let cat = openlaunch_core::renault_wp9::load_k9k_pids(root)?;
                let (count, matches) = if filter.trim().is_empty() {
                    (0usize, Json::Array(Vec::new()))
                } else {
                    (
                        cat.search(filter, limit).len(),
                        cat.search_json(filter, limit),
                    )
                };
                return Ok(json::stringify(&Json::Object(vec![
                    ("command".into(), Json::String("renault-wp9".into())),
                    ("mode".into(), Json::String("k9k".into())),
                    ("root".into(), Json::String(root.to_string())),
                    ("filter".into(), Json::String(filter.to_string())),
                    ("summary".into(), cat.summary_json()),
                    ("count".into(), Json::Number(count as f64)),
                    ("matches".into(), matches),
                ])));
            }
            if action.eq_ignore_ascii_case("r5") {
                let filter = args.get(3).map(String::as_str).unwrap_or("");
                let limit: usize = args
                    .get(4)
                    .and_then(|v| v.parse().ok())
                    .filter(|n: &usize| *n > 0)
                    .unwrap_or(20);
                let cat = openlaunch_core::renault_wp9::load_r5_etech_pids(root)?;
                let (count, matches) = if filter.trim().is_empty() {
                    (0usize, Json::Array(Vec::new()))
                } else {
                    (
                        cat.search(filter, limit).len(),
                        cat.search_json(filter, limit),
                    )
                };
                return Ok(json::stringify(&Json::Object(vec![
                    ("command".into(), Json::String("renault-wp9".into())),
                    ("mode".into(), Json::String("r5".into())),
                    ("root".into(), Json::String(root.to_string())),
                    ("filter".into(), Json::String(filter.to_string())),
                    ("summary".into(), cat.summary_json()),
                    ("count".into(), Json::Number(count as f64)),
                    ("matches".into(), matches),
                ])));
            }
            if action.eq_ignore_ascii_case("df") {
                let code = args.get(3).map(String::as_str).ok_or_else(|| {
                    Error::Protocol(format!("missing DF/OBD code\n{USAGE}"))
                })?;
                let base = std::path::Path::new(root);
                let path = if base.is_file() {
                    base.to_path_buf()
                } else {
                    base.join("renault_df_dtc_pcode_leverandco.json")
                };
                let map = openlaunch_core::renault_wp9::load_renault_df_pcode_map(
                    &path.to_string_lossy(),
                )?;
                let found = map.lookup(code).is_some();
                return Ok(json::stringify(&Json::Object(vec![
                    ("command".into(), Json::String("renault-wp9".into())),
                    ("mode".into(), Json::String("df".into())),
                    ("root".into(), Json::String(root.to_string())),
                    ("code".into(), Json::String(code.trim().to_ascii_uppercase())),
                    ("found".into(), Json::Bool(found)),
                    ("entry".into(), map.lookup_json(code)),
                    ("summary".into(), map.summary_json()),
                ])));
            }
            Err(Error::Protocol(format!(
                "unknown renault-wp9 action '{action}' (try spring|k9k|r5|df)\n{USAGE}"
            )))
        }
        "community-sheets" => {
            let root = args
                .get(1)
                .map(String::as_str)
                .ok_or_else(|| Error::Protocol(format!("missing data root dir\n{USAGE}")))?;
            let action = args.get(2).map(String::as_str).ok_or_else(|| {
                Error::Protocol(format!("missing community-sheets action (gmlan|fiesta|nissan|pids)\n{USAGE}"))
            })?;
            if action.eq_ignore_ascii_case("gmlan") {
                let filter = args.get(3).map(String::as_str).unwrap_or("");
                let bible = openlaunch_core::community_sheets::load_gmlan_bible(root)?;
                let summary = openlaunch_core::community_sheets::gmlan_summary_json(&bible);
                let search = if filter.trim().is_empty() {
                    Json::Null
                } else {
                    openlaunch_core::community_sheets::gmlan_search_json(&bible, filter)
                };
                return Ok(json::stringify(&Json::Object(vec![
                    ("command".into(), Json::String("community-sheets".into())),
                    ("mode".into(), Json::String("gmlan".into())),
                    ("root".into(), Json::String(root.to_string())),
                    ("filter".into(), Json::String(filter.to_string())),
                    ("summary".into(), summary),
                    ("search".into(), search),
                ])));
            }
            if action.eq_ignore_ascii_case("fiesta") {
                let filter = args.get(3).map(String::as_str).unwrap_or("");
                let index = openlaunch_core::community_sheets::load_ford_fiesta(root)?;
                let summary = openlaunch_core::community_sheets::ford_fiesta_summary_json(&index);
                let search = if filter.trim().is_empty() {
                    Json::Null
                } else {
                    openlaunch_core::community_sheets::ford_fiesta_messages_json(&index, filter)
                };
                return Ok(json::stringify(&Json::Object(vec![
                    ("command".into(), Json::String("community-sheets".into())),
                    ("mode".into(), Json::String("fiesta".into())),
                    ("root".into(), Json::String(root.to_string())),
                    ("filter".into(), Json::String(filter.to_string())),
                    ("summary".into(), summary),
                    ("search".into(), search),
                ])));
            }
            if action.eq_ignore_ascii_case("nissan") {
                let filter = args.get(3).map(String::as_str).unwrap_or("");
                let workbook = openlaunch_core::community_sheets::load_nissan_can(root)?;
                let summary = openlaunch_core::community_sheets::nissan_summary_json(&workbook);
                let search = if filter.trim().is_empty() {
                    Json::Null
                } else {
                    openlaunch_core::community_sheets::nissan_search_json(&workbook, filter)
                };
                return Ok(json::stringify(&Json::Object(vec![
                    ("command".into(), Json::String("community-sheets".into())),
                    ("mode".into(), Json::String("nissan".into())),
                    ("root".into(), Json::String(root.to_string())),
                    ("filter".into(), Json::String(filter.to_string())),
                    ("summary".into(), summary),
                    ("search".into(), search),
                ])));
            }
            if action.eq_ignore_ascii_case("pids") {
                let brand = args.get(3).map(String::as_str).ok_or_else(|| {
                    Error::Protocol(format!("missing PID brand (hyundai|toyota|meb|simos|eup|all)\n{USAGE}"))
                })?;
                let filter = args.get(4).map(String::as_str).unwrap_or("");
                let summary =
                    openlaunch_core::community_sheets::pids_summary_json(root)?;
                let search = openlaunch_core::community_sheets::pids_search_json(
                    root, brand, filter,
                )?;
                return Ok(json::stringify(&Json::Object(vec![
                    ("command".into(), Json::String("community-sheets".into())),
                    ("mode".into(), Json::String("pids".into())),
                    ("root".into(), Json::String(root.to_string())),
                    ("brand".into(), Json::String(brand.to_string())),
                    ("filter".into(), Json::String(filter.to_string())),
                    ("summary".into(), summary),
                    ("search".into(), search),
                ])));
            }
            Err(Error::Protocol(format!(
                "unknown community-sheets action '{action}' (try gmlan|fiesta|nissan|pids)\n{USAGE}"
            )))
        }
        "fiat-tr" => {
            let dir = args
                .get(1)
                .map(String::as_str)
                .ok_or_else(|| Error::Protocol(format!("missing Fiat TR data dir\n{USAGE}")))?;
            let mode = args
                .get(2)
                .map(String::as_str)
                .unwrap_or("summary")
                .to_ascii_lowercase();
            let arg = args.get(3).map(String::as_str);
            let dataset = openlaunch_core::fiat_tr_extra::FiatTrDataset::load(dir)?;
            let body_text = dataset.cli_json(&mode, arg)?;
            let body = json::parse(&body_text)?;
            Ok(json::stringify(&Json::Object(vec![
                ("command".into(), Json::String("fiat-tr".into())),
                ("mode".into(), Json::String(mode)),
                ("dir".into(), Json::String(dir.to_string())),
                ("provenance".into(), Json::String("imported".into())),
                ("vehicle_verified".into(), Json::Bool(false)),
                ("result".into(), body),
            ])))
        }
        "seedkey-db" => {
            let dir = args
                .get(1)
                .map(String::as_str)
                .ok_or_else(|| Error::Protocol(format!("missing seedkey_and_routines dir\n{USAGE}")))?;
            let mode = args
                .get(2)
                .map(String::as_str)
                .unwrap_or("summary")
                .to_ascii_lowercase();
            let arg = args.get(3).map(String::as_str);
            let body = openlaunch_core::seedkey_db::run_seedkey_db_command(dir, &mode, arg)?;
            Ok(json::stringify(&Json::Object(vec![
                ("command".into(), Json::String("seedkey-db".into())),
                ("mode".into(), Json::String(mode)),
                ("dir".into(), Json::String(dir.to_string())),
                ("provenance".into(), Json::String("imported".into())),
                ("vehicle_verified".into(), Json::Bool(false)),
                ("result".into(), body),
            ])))
        }
        "manuals-kb" => {
            let dir = args
                .get(1)
                .map(String::as_str)
                .ok_or_else(|| Error::Protocol(format!("missing manuals_pipeline dir\n{USAGE}")))?;
            let mode = args
                .get(2)
                .map(String::as_str)
                .unwrap_or("summary")
                .to_ascii_lowercase();
            let arg = args.get(3).map(String::as_str);
            let kb = openlaunch_core::manuals_kb::ManualsKb::load(dir)?;
            let body = match mode.as_str() {
                "summary" => kb.summary_json(),
                "edc16" => kb.edc16_json(arg),
                "pq25" => kb.pq25_json(arg),
                "reports" => kb.reports_json(arg),
                "ssp" => kb.ssp_json(arg),
                "turkey-public" | "turkey" => kb.turkey_public_json(arg),
                other => {
                    return Err(Error::Protocol(format!(
                        "unknown manuals-kb mode '{other}' (try summary|edc16|pq25|reports|ssp|turkey-public)\n{USAGE}"
                    )))
                }
            };
            Ok(json::stringify(&Json::Object(vec![
                ("command".into(), Json::String("manuals-kb".into())),
                ("mode".into(), Json::String(mode)),
                ("dir".into(), Json::String(dir.to_string())),
                ("provenance".into(), Json::String("imported".into())),
                ("vehicle_verified".into(), Json::Bool(false)),
                ("result".into(), body),
            ])))
        }
        "mqb-extra" => {
            let dir = args
                .get(1)
                .map(String::as_str)
                .ok_or_else(|| Error::Protocol(format!("missing MQB data dir\n{USAGE}")))?;
            let mode = args
                .get(2)
                .map(String::as_str)
                .unwrap_or("summary")
                .to_ascii_lowercase();
            let arg = args.get(3).map(String::as_str);
            let dataset = openlaunch_core::mqb_kw1281_extra::MqbExtraDataset::load(dir)?;
            let body = match mode.as_str() {
                "summary" => dataset.summary_json(),
                "mdf" => {
                    let limit: usize = args
                        .get(4)
                        .and_then(|v| v.parse().ok())
                        .filter(|n: &usize| *n > 0)
                        .unwrap_or(50);
                    dataset.mdf_json(arg, limit)
                }
                "j533" => dataset.j533_json(arg),
                other => {
                    return Err(Error::Protocol(format!(
                        "unknown mqb-extra mode '{other}' (try summary|mdf|j533)\n{USAGE}"
                    )))
                }
            };
            Ok(json::stringify(&Json::Object(vec![
                ("command".into(), Json::String("mqb-extra".into())),
                ("mode".into(), Json::String(mode)),
                ("dir".into(), Json::String(dir.to_string())),
                ("provenance".into(), Json::String("imported".into())),
                ("vehicle_verified".into(), Json::Bool(false)),
                ("result".into(), body),
            ])))
        }
        "obdex" => {
            let path = args
                .get(1)
                .ok_or_else(|| Error::Protocol(format!("missing OBDex path\n{USAGE}")))?;
            let db = load_obdex(path)?;
            match args.get(2) {
                Some(code) => match db.lookup(code) {
                    Some(entry) => Ok(format!(
                        "{{\"command\":\"obdex\",\"code\":\"{}\",\"found\":true,\"entry\":{}}}",
                        esc(&entry.code),
                        obdex_entry_json(entry)
                    )),
                    None => Ok(format!(
                        "{{\"command\":\"obdex\",\"code\":\"{}\",\"found\":false}}",
                        esc(code)
                    )),
                },
                None => {
                    let codes: Vec<String> = db
                        .entries()
                        .take(10)
                        .map(|e| format!("\"{}\"", esc(&e.code)))
                        .collect();
                    Ok(format!(
                        "{{\"command\":\"obdex\",\"path\":\"{}\",\"count\":{},\"sample_codes\":[{}]}}",
                        esc(path),
                        db.len(),
                        codes.join(",")
                    ))
                }
            }
        }
        "automotive9" => {
            let path = args.get(1).ok_or_else(|| {
                Error::Protocol(format!("missing Automotive-9 path\n{USAGE}"))
            })?;
            let db = openlaunch_core::automotive9::Auto9Db::load(path)?;
            if let Some(raw_code) = args.get(2) {
                let code = raw_code.trim().to_ascii_uppercase();
                if let Some(manufacturer) = args.get(3) {
                    match db.lookup_named(manufacturer, &code) {
                        Some((mfr, desc)) => Ok(format!(
                            "{{\"command\":\"automotive9\",\"path\":\"{}\",\"code\":\"{}\",\"manufacturer\":\"{}\",\"found\":true,\"description\":\"{}\"}}",
                            esc(path),
                            esc(&code),
                            esc(mfr),
                            esc(desc)
                        )),
                        None => Ok(format!(
                            "{{\"command\":\"automotive9\",\"path\":\"{}\",\"code\":\"{}\",\"manufacturer\":\"{}\",\"found\":false,\"description\":null}}",
                            esc(path),
                            esc(&code),
                            esc(manufacturer)
                        )),
                    }
                } else {
                    let matches = db.find_code(&code);
                    let items: Vec<String> = matches
                        .iter()
                        .map(|(mfr, desc)| {
                            format!(
                                "{{\"manufacturer\":\"{}\",\"description\":\"{}\"}}",
                                esc(mfr),
                                esc(desc)
                            )
                        })
                        .collect();
                    Ok(format!(
                        "{{\"command\":\"automotive9\",\"path\":\"{}\",\"code\":\"{}\",\"count\":{},\"matches\":[{}]}}",
                        esc(path),
                        esc(&code),
                        items.len(),
                        items.join(",")
                    ))
                }
            } else {
                let manufacturers: Vec<String> = db
                    .manufacturer_names()
                    .iter()
                    .map(|name| {
                        format!(
                            "{{\"name\":\"{}\",\"codes\":{}}}",
                            esc(name),
                            db.manufacturer_codes(name).unwrap_or(0)
                        )
                    })
                    .collect();
                Ok(format!(
                    "{{\"command\":\"automotive9\",\"path\":\"{}\",\"manufacturer_count\":{},\"code_count\":{},\"raw_entries\":{},\"skipped_entries\":{},\"manufacturers\":[{}]}}",
                    esc(path),
                    manufacturers.len(),
                    db.len(),
                    db.raw_entries(),
                    db.skipped_entries(),
                    manufacturers.join(",")
                ))
            }
        }
        "oem-stats" => {
            let dir = args
                .get(1)
                .map(String::as_str)
                .ok_or_else(|| Error::Protocol(format!("missing ddt4all OEM dir\n{USAGE}")))?;
            let cat = load_oem(parsed, dir)?;
            Ok(json::stringify(&oem_stats_json(&cat, parsed)))
        }
        "oem-search" => {
            let dir = args
                .get(1)
                .map(String::as_str)
                .ok_or_else(|| Error::Protocol(format!("missing ddt4all OEM dir\n{USAGE}")))?;
            let query = args
                .get(2)
                .map(String::as_str)
                .ok_or_else(|| Error::Protocol(format!("missing OEM search query\n{USAGE}")))?;
            let kind = match &parsed.oem_kind {
                Some(raw) => OemSearchKind::parse(raw).ok_or_else(|| {
                    Error::Protocol(format!(
                        "unknown search kind '{raw}' (all|vehicle|ecu|request|data)"
                    ))
                })?,
                None => OemSearchKind::All,
            };
            let limit = parsed.oem_limit.unwrap_or(20);
            if limit == 0 {
                return Err(Error::Protocol("--limit must be >= 1".into()));
            }
            let cat = load_oem(parsed, dir)?;
            let result =
                cat.search(query, kind, parsed.oem_project.as_deref(), limit)?;
            let mut entries = vec![
                ("command".into(), Json::String("oem-search".into())),
                ("root".into(), Json::String(cat.root.clone())),
            ];
            if let Json::Object(fields) = result.to_json() {
                entries.extend(fields);
            }
            Ok(json::stringify(&Json::Object(entries)))
        }
        "oem-vehicle" => {
            let dir = args
                .get(1)
                .map(String::as_str)
                .ok_or_else(|| Error::Protocol(format!("missing ddt4all OEM dir\n{USAGE}")))?;
            let query = args
                .get(2)
                .map(String::as_str)
                .ok_or_else(|| {
                    Error::Protocol(format!("missing OEM vehicle code or name\n{USAGE}"))
                })?;
            let max_functions = match args.get(3) {
                Some(raw) => raw.parse::<usize>().map_err(|_| {
                    Error::Protocol(format!("bad max_functions '{raw}'"))
                })?,
                None => 50,
            };
            if max_functions == 0 {
                return Err(Error::Protocol("max_functions must be >= 1".into()));
            }
            let cat = load_oem(parsed, dir)?;
            let project = cat.resolve_project(query)?;
            let ecus: Vec<Json> = cat
                .ecus_for_project(project)
                .into_iter()
                .map(|e| {
                    let key_width = if e.key <= 0xFF {
                        2
                    } else if e.key <= 0xFFF {
                        3
                    } else {
                        4
                    };
                    Json::Object(vec![
                        (
                            "key".into(),
                            Json::String(format!(
                                "0x{:0width$X}",
                                e.key,
                                width = key_width
                            )),
                        ),
                        ("name".into(), Json::String(e.name)),
                        ("description".into(), Json::String(e.description)),
                        (
                            "request_id".into(),
                            opt_hex_value(e.request_id, 3),
                        ),
                        (
                            "response_id".into(),
                            opt_hex_value(e.response_id, 3),
                        ),
                        (
                            "request_id_ext".into(),
                            opt_hex_value(e.request_id_ext, 8),
                        ),
                        (
                            "response_id_ext".into(),
                            opt_hex_value(e.response_id_ext, 8),
                        ),
                        (
                            "doip".into(),
                            match e.doip {
                                Some(v) => Json::Number(v as f64),
                                None => Json::Null,
                            },
                        ),
                    ])
                })
                .collect();
            let files: Vec<Json> = project
                .ecu_files
                .iter()
                .filter_map(|f| cat.ecu_file_by_name(f).map(|e| e.to_json()))
                .collect();
            let (guided, total) = cat.guided_functions(project, max_functions)?;
            let guided_json: Vec<Json> =
                guided.iter().map(|g| g.to_json()).collect();
            Ok(json::stringify(&Json::Object(vec![
                ("command".into(), Json::String("oem-vehicle".into())),
                ("root".into(), Json::String(cat.root.clone())),
                ("project".into(), project.to_json()),
                ("ecus".into(), Json::Array(ecus)),
                (
                    "ecu_file_count".into(),
                    Json::Number(files.len() as f64),
                ),
                ("ecu_files".into(), Json::Array(files)),
                ("guided_total".into(), Json::Number(total as f64)),
                (
                    "guided_truncated".into(),
                    Json::Bool(total > guided_json.len()),
                ),
                ("guided_functions".into(), Json::Array(guided_json)),
            ])))
        }
        "oem-renault" => {
            let dir = args
                .get(1)
                .map(String::as_str)
                .ok_or_else(|| Error::Protocol(format!("missing ddt4all OEM dir\n{USAGE}")))?;
            let query = args.get(2).map(String::as_str).unwrap_or("all");
            if query.eq_ignore_ascii_case("obdb") {
                let renault_dir = args
                    .get(3)
                    .map(String::as_str)
                    .unwrap_or("data/renault");
                let filter = args
                    .get(4)
                    .map(String::as_str)
                    .unwrap_or("")
                    .trim()
                    .to_ascii_lowercase();
                let repos =
                    openlaunch_core::oem_renault::load_renault_obdb(renault_dir)?;
                let matched: Vec<Json> = repos
                    .iter()
                    .filter(|r| {
                        filter.is_empty()
                            || r.repo.to_ascii_lowercase().contains(&filter)
                            || r.file.to_ascii_lowercase().contains(&filter)
                    })
                    .map(|r| r.to_json())
                    .collect();
                return Ok(json::stringify(&Json::Object(vec![
                    ("command".into(), Json::String("oem-renault".into())),
                    ("mode".into(), Json::String("obdb".into())),
                    ("dir".into(), Json::String(renault_dir.to_string())),
                    ("filter".into(), Json::String(filter.clone())),
                    ("repos_total".into(), Json::Number(repos.len() as f64)),
                    ("count".into(), Json::Number(matched.len() as f64)),
                    ("repos".into(), Json::Array(matched)),
                ])));
            }
            let cat = load_oem(parsed, dir)?;
            if query.eq_ignore_ascii_case("dtc") {
                let code = args.get(3).map(String::as_str).ok_or_else(|| {
                    Error::Protocol(format!("missing DTC code\n{USAGE}"))
                })?;
                let canze_dir = args
                    .get(4)
                    .map(String::as_str)
                    .unwrap_or("data/renault/canze");
                let matches =
                    openlaunch_core::oem_renault::canze_dtc_lookup(canze_dir, code)?;
                let canze_list: Vec<Json> = matches
                    .iter()
                    .map(|(vehicle, file, description)| {
                        Json::Object(vec![
                            ("vehicle".into(), Json::String(vehicle.clone())),
                            ("file".into(), Json::String(file.clone())),
                            (
                                "description".into(),
                                Json::String(description.clone()),
                            ),
                        ])
                    })
                    .collect();
                Ok(json::stringify(&Json::Object(vec![
                    ("command".into(), Json::String("oem-renault".into())),
                    ("mode".into(), Json::String("dtc".into())),
                    (
                        "code".into(),
                        Json::String(code.trim().to_ascii_uppercase()),
                    ),
                    (
                        "canze_dir".into(),
                        Json::String(canze_dir.to_string()),
                    ),
                    (
                        "count".into(),
                        Json::Number(canze_list.len() as f64),
                    ),
                    ("canze".into(), Json::Array(canze_list)),
                ])))
            } else if query.eq_ignore_ascii_case("all") {
                let report =
                    openlaunch_core::oem_renault::tier_a_report_json(&cat, 48);
                let mut entries = vec![
                    ("command".into(), Json::String("oem-renault".into())),
                    ("root".into(), Json::String(cat.root.clone())),
                    ("probe_cap".into(), Json::Number(48.0)),
                ];
                if let Json::Object(fields) = report {
                    entries.extend(fields);
                }
                if let Some(ext) = args.get(3) {
                    entries.push((
                        "external".into(),
                        oem_renault_external_json(ext)?,
                    ));
                }
                Ok(json::stringify(&Json::Object(entries)))
            } else {
                let model = openlaunch_core::oem_renault::model_for_query(query)
                    .ok_or_else(|| {
                        Error::Protocol(format!(
                            "unknown Renault/Dacia model or project code '{query}' (try: oem-renault <dir> all)"
                        ))
                    })?;
                let coverage = openlaunch_core::oem_renault::model_coverage(&cat, model);
                let verification =
                    openlaunch_core::oem_renault::verify_model(&cat, model, 48);
                let mut model_entries = match coverage.to_json() {
                    Json::Object(e) => e,
                    _ => Vec::new(),
                };
                model_entries.push(("verification".into(), verification.to_json()));
                Ok(json::stringify(&Json::Object(vec![
                    ("command".into(), Json::String("oem-renault".into())),
                    ("root".into(), Json::String(cat.root.clone())),
                    ("query".into(), Json::String(query.to_string())),
                    ("model".into(), Json::Object(model_entries)),
                ])))
            }
        }
        "oem-vag" => {
            let dir = args
                .get(1)
                .map(String::as_str)
                .ok_or_else(|| Error::Protocol(format!("missing VAG data dir\n{USAGE}")))?;
            if args.get(2).map(String::as_str).is_some_and(|a| a.eq_ignore_ascii_case("dtc")) {
                let code = args.get(3).map(String::as_str).ok_or_else(|| {
                    Error::Protocol(format!("missing DTC code\n{USAGE}"))
                })?;
                let auto9_dir = args
                    .get(4)
                    .map(String::as_str)
                    .unwrap_or("data/automotive9");
                let db = load_auto9_for_brand(auto9_dir, "vag", "Volkswagen")?;
                let matches = openlaunch_core::oem_vag::vag_dtc_lookup(&db, code);
                let list: Vec<Json> = matches
                    .iter()
                    .map(|(mfr, description)| {
                        Json::Object(vec![
                            ("manufacturer".into(), Json::String(mfr.clone())),
                            (
                                "description".into(),
                                Json::String(description.clone()),
                            ),
                        ])
                    })
                    .collect();
                return Ok(json::stringify(&Json::Object(vec![
                    ("command".into(), Json::String("oem-vag".into())),
                    ("mode".into(), Json::String("dtc".into())),
                    (
                        "code".into(),
                        Json::String(code.trim().to_ascii_uppercase()),
                    ),
                    ("auto9_dir".into(), Json::String(auto9_dir.to_string())),
                    ("count".into(), Json::Number(list.len() as f64)),
                    ("matches".into(), Json::Array(list)),
                ])));
            }
            if args
                .get(2)
                .map(String::as_str)
                .is_some_and(|a| a.eq_ignore_ascii_case("obdb"))
            {
                let filter = args
                    .get(3)
                    .map(String::as_str)
                    .unwrap_or("")
                    .trim()
                    .to_ascii_lowercase();
                let repos = openlaunch_core::oem_vag::load_vag_obdb_index(dir)?;
                let matched: Vec<Json> = repos
                    .iter()
                    .filter(|r| filter.is_empty() || r.repo.to_ascii_lowercase().contains(&filter))
                    .map(|r| r.to_json())
                    .collect();
                return Ok(json::stringify(&Json::Object(vec![
                    ("command".into(), Json::String("oem-vag".into())),
                    ("mode".into(), Json::String("obdb".into())),
                    ("root".into(), Json::String(dir.to_string())),
                    ("filter".into(), Json::String(filter.clone())),
                    ("repos_total".into(), Json::Number(repos.len() as f64)),
                    ("count".into(), Json::Number(matched.len() as f64)),
                    ("repos".into(), Json::Array(matched)),
                ])));
            }
            if args
                .get(2)
                .map(String::as_str)
                .is_some_and(|a| a.eq_ignore_ascii_case("ross-tech"))
            {
                let filter = args.get(3).map(String::as_str).unwrap_or("");
                let limit: usize = args
                    .get(4)
                    .and_then(|v| v.parse().ok())
                    .unwrap_or(50);
                let dataset = openlaunch_core::oem_vag::load_ross_tech(dir)?;
                let codes: Vec<Json> = dataset
                    .search_fault_codes(filter, limit)
                    .into_iter()
                    .map(|c| {
                        Json::Object(vec![
                            ("code".into(), Json::String(c.code.clone())),
                            ("title".into(), Json::String(c.title.clone())),
                            (
                                "summary".into(),
                                Json::String(truncate_text(&c.summary, 240)),
                            ),
                        ])
                    })
                    .collect();
                let procs: Vec<Json> = dataset
                    .search_procedures(filter, limit)
                    .into_iter()
                    .map(|p| {
                        Json::Object(vec![
                            ("title".into(), Json::String(p.title.clone())),
                            (
                                "summary".into(),
                                Json::String(truncate_text(&p.summary, 240)),
                            ),
                        ])
                    })
                    .collect();
                return Ok(json::stringify(&Json::Object(vec![
                    ("command".into(), Json::String("oem-vag".into())),
                    ("mode".into(), Json::String("ross-tech".into())),
                    ("root".into(), Json::String(dir.to_string())),
                    ("filter".into(), Json::String(filter.to_string())),
                    ("summary".into(), dataset.summary_json()),
                    ("codes".into(), Json::Array(codes)),
                    ("procedures".into(), Json::Array(procs)),
                ])));
            }
            if args
                .get(2)
                .map(String::as_str)
                .is_some_and(|a| a.eq_ignore_ascii_case("community"))
            {
                let filter = args.get(3).map(String::as_str).unwrap_or("");
                let limit: usize = args
                    .get(4)
                    .and_then(|v| v.parse().ok())
                    .unwrap_or(30);
                let dataset = openlaunch_core::oem_vag::load_community_coding(dir)?;
                let matches: Vec<Json> = dataset
                    .search(filter, limit)
                    .into_iter()
                    .map(|item| item.snippet_json(400))
                    .collect();
                return Ok(json::stringify(&Json::Object(vec![
                    ("command".into(), Json::String("oem-vag".into())),
                    ("mode".into(), Json::String("community".into())),
                    ("root".into(), Json::String(dir.to_string())),
                    ("filter".into(), Json::String(filter.to_string())),
                    ("summary".into(), dataset.summary_json()),
                    ("count".into(), Json::Number(matches.len() as f64)),
                    ("entries".into(), Json::Array(matches)),
                ])));
            }
            if args
                .get(2)
                .map(String::as_str)
                .is_some_and(|a| a.eq_ignore_ascii_case("flash"))
            {
                let filter = args
                    .get(3)
                    .map(String::as_str)
                    .unwrap_or("")
                    .trim()
                    .to_ascii_lowercase();
                let dataset = openlaunch_core::oem_vag::load_vag_flash(dir)?;
                let hit = |text: &str| filter.is_empty() || text.to_ascii_lowercase().contains(&filter);
                let box_codes: Vec<Json> = dataset
                    .box_codes
                    .iter()
                    .filter(|b| {
                        hit(&b.box_code)
                            || hit(&b.engine_name)
                            || hit(&b.box_version)
                            || hit(&b.asw_version)
                            || hit(&b.cal_version)
                    })
                    .map(|b| {
                        Json::Object(vec![
                            ("box_code".into(), Json::String(b.box_code.clone())),
                            (
                                "box_version".into(),
                                Json::String(b.box_version.clone()),
                            ),
                            ("engine_name".into(), Json::String(b.engine_name.clone())),
                            (
                                "cboot_version".into(),
                                Json::String(b.cboot_version.clone()),
                            ),
                            ("asw_version".into(), Json::String(b.asw_version.clone())),
                            ("cal_version".into(), Json::String(b.cal_version.clone())),
                            (
                                "ecm3_address_start".into(),
                                Json::Number(b.ecm3_address_start as f64),
                            ),
                            (
                                "ecm3_address_end".into(),
                                Json::Number(b.ecm3_address_end as f64),
                            ),
                        ])
                    })
                    .collect();
                let dtcs: Vec<Json> = dataset
                    .dtcs
                    .iter()
                    .filter(|d| {
                        hit(&d.code) || hit(&d.pcode) || hit(&d.name) || hit(&d.symbol)
                    })
                    .map(|d| {
                        Json::Object(vec![
                            ("code".into(), Json::String(d.code.clone())),
                            ("pcode".into(), Json::String(d.pcode.clone())),
                            ("name".into(), Json::String(d.name.clone())),
                            ("symbol".into(), Json::String(d.symbol.clone())),
                        ])
                    })
                    .collect();
                let params22: Vec<Json> = dataset
                    .params22
                    .iter()
                    .filter(|p| hit(&p.name) || hit(&p.unit) || hit(&p.equation))
                    .map(|p| {
                        Json::Object(vec![
                            ("name".into(), Json::String(p.name.clone())),
                            ("unit".into(), Json::String(p.unit.clone())),
                            ("equation".into(), Json::String(p.equation.clone())),
                            ("address_raw".into(), Json::String(p.address_raw.clone())),
                            (
                                "address".into(),
                                p.address
                                    .map(|a| Json::String(format!("0x{a:04X}")))
                                    .unwrap_or(Json::Null),
                            ),
                            (
                                "length".into(),
                                p.length
                                    .map(|l| Json::Number(l as f64))
                                    .unwrap_or(Json::Null),
                            ),
                            ("signed".into(), Json::Bool(p.signed)),
                        ])
                    })
                    .collect();
                let odx: Vec<Json> = dataset
                    .odx
                    .iter()
                    .filter(|o| hit(&o.file) || hit(&o.flash_id))
                    .map(|o| {
                        Json::Object(vec![
                            ("file".into(), Json::String(o.file.clone())),
                            ("flash_id".into(), Json::String(o.flash_id.clone())),
                            ("ecu_mems".into(), Json::Number(o.ecu_mems as f64)),
                            ("datablocks".into(), Json::Number(o.datablocks as f64)),
                            ("flashdatas".into(), Json::Number(o.flashdatas as f64)),
                        ])
                    })
                    .collect();
                return Ok(json::stringify(&Json::Object(vec![
                    ("command".into(), Json::String("oem-vag".into())),
                    ("mode".into(), Json::String("flash".into())),
                    ("root".into(), Json::String(dir.to_string())),
                    ("filter".into(), Json::String(filter.clone())),
                    ("summary".into(), dataset.summary_json()),
                    ("box_codes".into(), Json::Array(box_codes)),
                    ("dtcs".into(), Json::Array(dtcs)),
                    ("params22".into(), Json::Array(params22)),
                    ("odx".into(), Json::Array(odx)),
                ])));
            }
            let sources = openlaunch_core::oem_vag::scan_vag_dir(dir)?;
            let report = openlaunch_core::oem_vag::vag_report_json(Some(&sources));
            let mut entries = vec![
                ("command".into(), Json::String("oem-vag".into())),
                ("root".into(), Json::String(dir.to_string())),
            ];
            if let Json::Object(fields) = report {
                entries.extend(fields);
            }
            Ok(json::stringify(&Json::Object(entries)))
        }
        "oem-ford" => {
            let dir = args
                .get(1)
                .map(String::as_str)
                .ok_or_else(|| Error::Protocol(format!("missing Ford/Mazda data dir\n{USAGE}")))?;
            if args
                .get(2)
                .map(String::as_str)
                .is_some_and(|a| a.eq_ignore_ascii_case("cyanlabs"))
            {
                let filter = args.get(3).map(String::as_str).unwrap_or("");
                let limit: usize = args
                    .get(4)
                    .and_then(|v| v.parse().ok())
                    .unwrap_or(50);
                let dataset = openlaunch_core::oem_ford::load_cyanlabs_asbuilt(dir)?;
                let hits = dataset.search_blocks(filter, limit);
                let blocks: Vec<Json> = hits
                    .iter()
                    .map(|(module, block)| {
                        Json::Object(vec![
                            ("module".into(), Json::String((*module).to_string())),
                            ("address".into(), Json::String(block.address.clone())),
                            ("text".into(), Json::String(block.text.clone())),
                        ])
                    })
                    .collect();
                return Ok(json::stringify(&Json::Object(vec![
                    ("command".into(), Json::String("oem-ford".into())),
                    ("mode".into(), Json::String("cyanlabs".into())),
                    ("root".into(), Json::String(dir.to_string())),
                    ("filter".into(), Json::String(filter.to_string())),
                    ("summary".into(), dataset.summary_json()),
                    ("count".into(), Json::Number(blocks.len() as f64)),
                    ("blocks".into(), Json::Array(blocks)),
                ])));
            }
            if args
                .get(2)
                .map(String::as_str)
                .is_some_and(|a| a.eq_ignore_ascii_case("libretuner"))
            {
                let filter = args.get(3).map(String::as_str).unwrap_or("");
                let limit: usize = args
                    .get(4)
                    .and_then(|v| v.parse().ok())
                    .unwrap_or(20);
                let dataset = openlaunch_core::oem_ford::load_libretuner_mazda(dir)?;
                let codes: Vec<Json> = dataset
                    .search_codes(filter, limit)
                    .into_iter()
                    .map(|c| c.to_json())
                    .collect();
                let tables: Vec<Json> = dataset
                    .search_tables(filter, limit)
                    .into_iter()
                    .map(|(definition, table)| {
                        Json::Object(vec![
                            (
                                "definition".into(),
                                Json::String(definition.path.clone()),
                            ),
                            ("id".into(), Json::String(definition.id.clone())),
                            ("key".into(), Json::String(table.key.clone())),
                            ("name".into(), Json::String(table.name.clone())),
                            (
                                "category".into(),
                                Json::String(table.category.clone()),
                            ),
                            (
                                "datatype".into(),
                                Json::String(table.datatype.clone()),
                            ),
                        ])
                    })
                    .collect();
                let definitions: Vec<Json> = dataset
                    .definitions
                    .iter()
                    .map(|d| d.summary_json())
                    .collect();
                let exact = dataset
                    .lookup_code(filter)
                    .map(|s| Json::String(s.to_string()))
                    .unwrap_or(Json::Null);
                return Ok(json::stringify(&Json::Object(vec![
                    ("command".into(), Json::String("oem-ford".into())),
                    ("mode".into(), Json::String("libretuner".into())),
                    ("root".into(), Json::String(dir.to_string())),
                    ("filter".into(), Json::String(filter.to_string())),
                    ("summary".into(), dataset.summary_json()),
                    ("dtc_exact".into(), exact),
                    ("codes".into(), Json::Array(codes)),
                    ("tables".into(), Json::Array(tables)),
                    ("definitions".into(), Json::Array(definitions)),
                ])));
            }
            if args
                .get(2)
                .map(String::as_str)
                .is_some_and(|a| a.eq_ignore_ascii_case("dtc"))
            {
                let code = args.get(3).map(String::as_str).ok_or_else(|| {
                    Error::Protocol(format!("missing DTC code\n{USAGE}"))
                })?;
                let auto9_dir = args
                    .get(4)
                    .map(String::as_str)
                    .unwrap_or("data/automotive9");
                let db = load_auto9_for_brand(auto9_dir, "ford", "Ford")?;
                let matches = openlaunch_core::oem_ford::ford_dtc_lookup(&db, code);
                let list: Vec<Json> = matches
                    .iter()
                    .map(|(mfr, description)| {
                        Json::Object(vec![
                            ("manufacturer".into(), Json::String(mfr.clone())),
                            (
                                "description".into(),
                                Json::String(description.clone()),
                            ),
                        ])
                    })
                    .collect();
                return Ok(json::stringify(&Json::Object(vec![
                    ("command".into(), Json::String("oem-ford".into())),
                    ("mode".into(), Json::String("dtc".into())),
                    (
                        "code".into(),
                        Json::String(code.trim().to_ascii_uppercase()),
                    ),
                    ("auto9_dir".into(), Json::String(auto9_dir.to_string())),
                    ("count".into(), Json::Number(list.len() as f64)),
                    ("matches".into(), Json::Array(list)),
                ])));
            }
            let sources = openlaunch_core::oem_ford::scan_ford_dir(dir)?;
            let report = openlaunch_core::oem_ford::ford_report_json(Some(&sources));
            let mut entries = vec![
                ("command".into(), Json::String("oem-ford".into())),
                ("root".into(), Json::String(dir.to_string())),
            ];
            if let Json::Object(fields) = report {
                entries.extend(fields);
            }
            Ok(json::stringify(&Json::Object(entries)))
        }
        "oem-stellantis" => {
            let dir = args
                .get(1)
                .map(String::as_str)
                .ok_or_else(|| {
                    Error::Protocol(format!("missing Stellantis data dir\n{USAGE}"))
                })?;
            if args
                .get(2)
                .map(String::as_str)
                .is_some_and(|a| a.eq_ignore_ascii_case("dtc"))
            {
                let code = args.get(3).map(String::as_str).ok_or_else(|| {
                    Error::Protocol(format!("missing DTC code\n{USAGE}"))
                })?;
                let auto9_dir = args
                    .get(4)
                    .map(String::as_str)
                    .unwrap_or("data/automotive9");
                let db = load_auto9_for_brand(auto9_dir, "stellantis", "Fiat")?;
                let matches =
                    openlaunch_core::oem_stellantis::stellantis_dtc_lookup(&db, code);
                let list: Vec<Json> = matches
                    .iter()
                    .map(|(mfr, description)| {
                        Json::Object(vec![
                            ("manufacturer".into(), Json::String(mfr.clone())),
                            (
                                "description".into(),
                                Json::String(description.clone()),
                            ),
                        ])
                    })
                    .collect();
                return Ok(json::stringify(&Json::Object(vec![
                    ("command".into(), Json::String("oem-stellantis".into())),
                    ("mode".into(), Json::String("dtc".into())),
                    (
                        "code".into(),
                        Json::String(code.trim().to_ascii_uppercase()),
                    ),
                    ("auto9_dir".into(), Json::String(auto9_dir.to_string())),
                    ("count".into(), Json::Number(list.len() as f64)),
                    ("matches".into(), Json::Array(list)),
                ])));
            }
            if args
                .get(2)
                .map(String::as_str)
                .is_some_and(|a| a.eq_ignore_ascii_case("pacifica"))
            {
                let filter = args.get(3).map(String::as_str).unwrap_or("");
                let dataset =
                    openlaunch_core::oem_stellantis::load_pacifica_dataset(dir)?;
                let modules: Vec<Json> = dataset
                    .modules
                    .iter()
                    .map(|m| {
                        Json::Object(vec![
                            ("name".into(), Json::String(m.name.clone())),
                            ("ecu".into(), Json::String(m.ecu.clone())),
                            ("years".into(), Json::String(m.years.clone())),
                            ("request".into(), Json::String(m.request.clone())),
                            ("response".into(), Json::String(m.response.clone())),
                        ])
                    })
                    .collect();
                let entries: Vec<Json> = dataset
                    .search_entries(filter)
                    .iter()
                    .map(|e| {
                        Json::Object(vec![
                            ("module".into(), Json::String(e.module.clone())),
                            ("kind".into(), Json::String(e.kind.clone())),
                            ("name".into(), Json::String(e.name.clone())),
                            ("unit".into(), Json::String(e.unit.clone())),
                        ])
                    })
                    .collect();
                return Ok(json::stringify(&Json::Object(vec![
                    ("command".into(), Json::String("oem-stellantis".into())),
                    ("mode".into(), Json::String("pacifica".into())),
                    ("root".into(), Json::String(dir.to_string())),
                    ("summary".into(), dataset.summary_json()),
                    ("modules".into(), Json::Array(modules)),
                    ("filter".into(), Json::String(filter.to_string())),
                    ("count".into(), Json::Number(entries.len() as f64)),
                    ("entries".into(), Json::Array(entries)),
                ])));
            }
            if args
                .get(2)
                .map(String::as_str)
                .is_some_and(|a| a.eq_ignore_ascii_case("ecmp"))
            {
                let filter = args.get(3).map(String::as_str).unwrap_or("");
                let dataset = openlaunch_core::oem_stellantis::load_ecmp_dataset(dir)?;
                let ecus: Vec<Json> = dataset
                    .ecus
                    .iter()
                    .map(|e| {
                        Json::Object(vec![
                            ("id".into(), Json::String(e.id.clone())),
                            ("name".into(), Json::String(e.name.clone())),
                            ("request".into(), Json::String(e.request.clone())),
                            ("response".into(), Json::String(e.response.clone())),
                            ("dids".into(), Json::Number(e.did_count as f64)),
                        ])
                    })
                    .collect();
                let live: Vec<Json> = dataset
                    .live
                    .iter()
                    .map(|l| {
                        Json::Object(vec![
                            ("key".into(), Json::String(l.key.clone())),
                            ("ecu".into(), Json::String(l.ecu.clone())),
                            ("did".into(), Json::String(l.did.clone())),
                        ])
                    })
                    .collect();
                let dids: Vec<Json> = dataset
                    .search_dids(filter)
                    .iter()
                    .map(|d| {
                        Json::Object(vec![
                            ("ecu".into(), Json::String(d.ecu.clone())),
                            ("did".into(), Json::String(d.did.clone())),
                            ("name".into(), Json::String(d.name.clone())),
                            ("unit".into(), Json::String(d.unit.clone())),
                            ("expression".into(), Json::String(d.expression.clone())),
                        ])
                    })
                    .collect();
                return Ok(json::stringify(&Json::Object(vec![
                    ("command".into(), Json::String("oem-stellantis".into())),
                    ("mode".into(), Json::String("ecmp".into())),
                    ("root".into(), Json::String(dir.to_string())),
                    ("summary".into(), dataset.summary_json()),
                    ("ecus".into(), Json::Array(ecus)),
                    ("live".into(), Json::Array(live)),
                    ("filter".into(), Json::String(filter.to_string())),
                    ("dids".into(), Json::Array(dids)),
                ])));
            }
            if args
                .get(2)
                .map(String::as_str)
                .is_some_and(|a| a.eq_ignore_ascii_case("obdb"))
            {
                let filter = args
                    .get(3)
                    .map(String::as_str)
                    .unwrap_or("")
                    .trim()
                    .to_ascii_lowercase();
                let repos = openlaunch_core::obdb::load_obdb_repo_index(dir)?;
                let matched: Vec<Json> = repos
                    .iter()
                    .filter(|r| filter.is_empty() || r.repo.to_ascii_lowercase().contains(&filter))
                    .map(|r| r.to_json())
                    .collect();
                return Ok(json::stringify(&Json::Object(vec![
                    ("command".into(), Json::String("oem-stellantis".into())),
                    ("mode".into(), Json::String("obdb".into())),
                    ("root".into(), Json::String(dir.to_string())),
                    ("filter".into(), Json::String(filter.clone())),
                    ("repos_total".into(), Json::Number(repos.len() as f64)),
                    ("count".into(), Json::Number(matched.len() as f64)),
                    ("repos".into(), Json::Array(matched)),
                ])));
            }
            if args
                .get(2)
                .map(String::as_str)
                .is_some_and(|a| a.eq_ignore_ascii_case("config-messer"))
            {
                let filter = args.get(3).map(String::as_str).unwrap_or("");
                let bundle = openlaunch_core::oem_stellantis::load_messer_bundle(dir)?;
                let modules: Vec<Json> = bundle
                    .zones
                    .modules
                    .iter()
                    .map(|m| m.summary_json())
                    .collect();
                let platforms: Vec<Json> = bundle
                    .bsi_open
                    .platforms
                    .iter()
                    .map(|p| {
                        Json::Object(vec![
                            ("key".into(), Json::String(p.key.clone())),
                            ("car".into(), Json::String(p.car.clone())),
                            ("bus".into(), Json::String(p.bus.clone())),
                            ("zones".into(), Json::Number(p.zones.len() as f64)),
                            ("fields".into(), Json::Number(p.field_count() as f64)),
                        ])
                    })
                    .collect();
                let zone_matches = if filter.trim().is_empty() {
                    Vec::new()
                } else {
                    bundle.zones.search_fields(filter, 10)
                };
                let bsi_mapped_matches: Vec<Json> = if filter.trim().is_empty() {
                    Vec::new()
                } else {
                    bundle
                        .bsi_mapped
                        .search(filter, 10)
                        .into_iter()
                        .map(|p| p.to_json())
                        .collect()
                };
                let bsi_open_matches = if filter.trim().is_empty() {
                    Vec::new()
                } else {
                    bundle.bsi_open.search_fields(filter, 10)
                };
                let dtc_matches: Vec<Json> = if filter.trim().is_empty() {
                    Vec::new()
                } else {
                    bundle
                        .dtc
                        .search(filter, 10)
                        .into_iter()
                        .map(|(code, desc)| {
                            Json::Object(vec![
                                ("code".into(), Json::String(code.to_string())),
                                ("description".into(), Json::String(desc.to_string())),
                            ])
                        })
                        .collect()
                };
                let dtc_detail = bundle
                    .dtc
                    .lookup(filter)
                    .map(|s| Json::String(s.to_string()))
                    .unwrap_or(Json::Null);
                return Ok(json::stringify(&Json::Object(vec![
                    ("command".into(), Json::String("oem-stellantis".into())),
                    ("mode".into(), Json::String("config-messer".into())),
                    ("root".into(), Json::String(dir.to_string())),
                    ("filter".into(), Json::String(filter.to_string())),
                    ("summary".into(), bundle.summary_json()),
                    ("modules".into(), Json::Array(modules)),
                    ("platforms".into(), Json::Array(platforms)),
                    ("zone_matches".into(), Json::Array(zone_matches)),
                    ("bsi_mapped_matches".into(), Json::Array(bsi_mapped_matches)),
                    ("bsi_open_matches".into(), Json::Array(bsi_open_matches)),
                    ("dtc_matches".into(), Json::Array(dtc_matches)),
                    ("dtc_detail".into(), dtc_detail),
                ])));
            }
            if args
                .get(2)
                .map(String::as_str)
                .is_some_and(|a| a.eq_ignore_ascii_case("arduino"))
            {
                let filter = args.get(3).map(String::as_str).unwrap_or("");
                let limit: usize = args
                    .get(4)
                    .and_then(|v| v.parse().ok())
                    .unwrap_or(20);
                let dataset = openlaunch_core::oem_stellantis::load_arduino_psa_diag(dir)?;
                let actuators: Vec<Json> = dataset
                    .search_actuators(filter, limit)
                    .into_iter()
                    .map(|a| a.to_json())
                    .collect();
                let dtcs: Vec<Json> = dataset
                    .search_dtcs(filter, limit)
                    .into_iter()
                    .map(|d| d.to_json())
                    .collect();
                let exact: Vec<Json> = dataset
                    .dtc_lookup(filter)
                    .into_iter()
                    .map(|d| d.to_json())
                    .collect();
                return Ok(json::stringify(&Json::Object(vec![
                    ("command".into(), Json::String("oem-stellantis".into())),
                    ("mode".into(), Json::String("arduino".into())),
                    ("root".into(), Json::String(dir.to_string())),
                    ("filter".into(), Json::String(filter.to_string())),
                    ("summary".into(), dataset.summary_json()),
                    ("actuators".into(), Json::Array(actuators)),
                    ("dtcs".into(), Json::Array(dtcs)),
                    ("dtc_exact".into(), Json::Array(exact)),
                ])));
            }
            if args
                .get(2)
                .map(String::as_str)
                .is_some_and(|a| a.eq_ignore_ascii_case("multiecuscan"))
            {
                let filter = args.get(3).map(String::as_str).unwrap_or("");
                let limit: usize = args
                    .get(4)
                    .and_then(|v| v.parse().ok())
                    .unwrap_or(10);
                let dataset = openlaunch_core::oem_stellantis::load_multiecuscan(dir)?;
                let matched = dataset.search(filter, limit);
                let vehicles: Vec<Json> = matched.iter().map(|v| v.to_json()).collect();
                return Ok(json::stringify(&Json::Object(vec![
                    ("command".into(), Json::String("oem-stellantis".into())),
                    ("mode".into(), Json::String("multiecuscan".into())),
                    ("root".into(), Json::String(dir.to_string())),
                    ("filter".into(), Json::String(filter.to_string())),
                    ("summary".into(), dataset.summary_json()),
                    ("count".into(), Json::Number(vehicles.len() as f64)),
                    ("vehicles".into(), Json::Array(vehicles)),
                ])));
            }
            if args
                .get(2)
                .map(String::as_str)
                .is_some_and(|a| a.eq_ignore_ascii_case("psa-ecu"))
            {
                let summaries = openlaunch_core::oem_stellantis::psa_ecu_summaries(dir)?;
                let mut keys = 0usize;
                let mut zones = 0usize;
                let mut fields = 0usize;
                let mut protocols: Vec<(String, usize)> = Vec::new();
                let mut files: Vec<Json> = Vec::with_capacity(summaries.len());
                for summary in &summaries {
                    keys += summary.keys.len();
                    zones += summary.zones;
                    fields += summary.fields;
                    if let Some(entry) = protocols
                        .iter_mut()
                        .find(|(protocol, _)| protocol == &summary.protocol)
                    {
                        entry.1 += 1;
                    } else {
                        protocols.push((summary.protocol.clone(), 1));
                    }
                    files.push(summary.to_json());
                }
                protocols.sort_by(|a, b| a.0.cmp(&b.0));
                let protocol_list: Vec<Json> = protocols
                    .into_iter()
                    .map(|(protocol, count)| {
                        Json::Object(vec![
                            ("protocol".into(), Json::String(protocol)),
                            ("files".into(), Json::Number(count as f64)),
                        ])
                    })
                    .collect();
                return Ok(json::stringify(&Json::Object(vec![
                    ("command".into(), Json::String("oem-stellantis".into())),
                    ("mode".into(), Json::String("psa-ecu".into())),
                    ("root".into(), Json::String(dir.to_string())),
                    ("count".into(), Json::Number(summaries.len() as f64)),
                    ("keys".into(), Json::Number(keys as f64)),
                    ("zones".into(), Json::Number(zones as f64)),
                    ("fields".into(), Json::Number(fields as f64)),
                    ("protocols".into(), Json::Array(protocol_list)),
                    ("files".into(), Json::Array(files)),
                ])));
            }
            let sources =
                openlaunch_core::oem_stellantis::scan_stellantis_dir(dir)?;
            let report =
                openlaunch_core::oem_stellantis::stellantis_report_json(Some(&sources));
            let mut entries = vec![
                ("command".into(), Json::String("oem-stellantis".into())),
                ("root".into(), Json::String(dir.to_string())),
            ];
            if let Json::Object(fields) = report {
                entries.extend(fields);
            }
            Ok(json::stringify(&Json::Object(entries)))
        }
        "oem-gm" => {
            let dir = args
                .get(1)
                .map(String::as_str)
                .ok_or_else(|| Error::Protocol(format!("missing GM data dir\n{USAGE}")))?;
            if args
                .get(2)
                .map(String::as_str)
                .is_some_and(|a| a.eq_ignore_ascii_case("dtc"))
            {
                let code = args.get(3).map(String::as_str).ok_or_else(|| {
                    Error::Protocol(format!("missing DTC code\n{USAGE}"))
                })?;
                let auto9_dir = args
                    .get(4)
                    .map(String::as_str)
                    .unwrap_or("data/automotive9");
                let db = load_auto9_for_brand(auto9_dir, "gm", "GM")?;
                let matches = openlaunch_core::oem_gm::gm_dtc_lookup(&db, code);
                let list: Vec<Json> = matches
                    .iter()
                    .map(|(mfr, description)| {
                        Json::Object(vec![
                            ("manufacturer".into(), Json::String(mfr.clone())),
                            (
                                "description".into(),
                                Json::String(description.clone()),
                            ),
                        ])
                    })
                    .collect();
                return Ok(json::stringify(&Json::Object(vec![
                    ("command".into(), Json::String("oem-gm".into())),
                    ("mode".into(), Json::String("dtc".into())),
                    (
                        "code".into(),
                        Json::String(code.trim().to_ascii_uppercase()),
                    ),
                    ("auto9_dir".into(), Json::String(auto9_dir.to_string())),
                    ("count".into(), Json::Number(list.len() as f64)),
                    ("matches".into(), Json::Array(list)),
                ])));
            }
            let sources = openlaunch_core::oem_gm::scan_gm_dir(dir)?;
            let report = openlaunch_core::oem_gm::gm_report_json(Some(&sources));
            let mut entries = vec![
                ("command".into(), Json::String("oem-gm".into())),
                ("root".into(), Json::String(dir.to_string())),
            ];
            if let Json::Object(fields) = report {
                entries.extend(fields);
            }
            Ok(json::stringify(&Json::Object(entries)))
        }
        "oem-hyundai" => {
            let dir = args
                .get(1)
                .map(String::as_str)
                .ok_or_else(|| {
                    Error::Protocol(format!("missing Hyundai/Kia data dir\n{USAGE}"))
                })?;
            if args
                .get(2)
                .map(String::as_str)
                .is_some_and(|a| a.eq_ignore_ascii_case("dtc"))
            {
                let code = args.get(3).map(String::as_str).ok_or_else(|| {
                    Error::Protocol(format!("missing DTC code\n{USAGE}"))
                })?;
                let auto9_dir = args
                    .get(4)
                    .map(String::as_str)
                    .unwrap_or("data/automotive9");
                let db = load_auto9_for_brand(auto9_dir, "hyundai", "Hyundai")?;
                let matches =
                    openlaunch_core::oem_hyundai::hyundai_dtc_lookup(&db, code);
                let list: Vec<Json> = matches
                    .iter()
                    .map(|(mfr, description)| {
                        Json::Object(vec![
                            ("manufacturer".into(), Json::String(mfr.clone())),
                            (
                                "description".into(),
                                Json::String(description.clone()),
                            ),
                        ])
                    })
                    .collect();
                return Ok(json::stringify(&Json::Object(vec![
                    ("command".into(), Json::String("oem-hyundai".into())),
                    ("mode".into(), Json::String("dtc".into())),
                    (
                        "code".into(),
                        Json::String(code.trim().to_ascii_uppercase()),
                    ),
                    ("auto9_dir".into(), Json::String(auto9_dir.to_string())),
                    ("count".into(), Json::Number(list.len() as f64)),
                    ("matches".into(), Json::Array(list)),
                ])));
            }
            let sources = openlaunch_core::oem_hyundai::scan_hyundai_dir(dir)?;
            let report =
                openlaunch_core::oem_hyundai::hyundai_report_json(Some(&sources));
            let mut entries = vec![
                ("command".into(), Json::String("oem-hyundai".into())),
                ("root".into(), Json::String(dir.to_string())),
            ];
            if let Json::Object(fields) = report {
                entries.extend(fields);
            }
            Ok(json::stringify(&Json::Object(entries)))
        }
        "oem-toyota" => {
            let dir = args
                .get(1)
                .map(String::as_str)
                .ok_or_else(|| {
                    Error::Protocol(format!("missing Toyota/Lexus data dir\n{USAGE}"))
                })?;
            if args
                .get(2)
                .map(String::as_str)
                .is_some_and(|a| a.eq_ignore_ascii_case("dtc"))
            {
                let code = args.get(3).map(String::as_str).ok_or_else(|| {
                    Error::Protocol(format!("missing DTC code\n{USAGE}"))
                })?;
                let auto9_dir = args
                    .get(4)
                    .map(String::as_str)
                    .unwrap_or("data/automotive9");
                let db = load_auto9_for_brand(auto9_dir, "toyota", "Toyota")?;
                let matches =
                    openlaunch_core::oem_toyota::toyota_dtc_lookup(&db, code);
                let list: Vec<Json> = matches
                    .iter()
                    .map(|(mfr, description)| {
                        Json::Object(vec![
                            ("manufacturer".into(), Json::String(mfr.clone())),
                            (
                                "description".into(),
                                Json::String(description.clone()),
                            ),
                        ])
                    })
                    .collect();
                return Ok(json::stringify(&Json::Object(vec![
                    ("command".into(), Json::String("oem-toyota".into())),
                    ("mode".into(), Json::String("dtc".into())),
                    (
                        "code".into(),
                        Json::String(code.trim().to_ascii_uppercase()),
                    ),
                    ("auto9_dir".into(), Json::String(auto9_dir.to_string())),
                    ("count".into(), Json::Number(list.len() as f64)),
                    ("matches".into(), Json::Array(list)),
                ])));
            }
            let sources = openlaunch_core::oem_toyota::scan_toyota_dir(dir)?;
            let report = openlaunch_core::oem_toyota::toyota_report_json(Some(&sources));
            let mut entries = vec![
                ("command".into(), Json::String("oem-toyota".into())),
                ("root".into(), Json::String(dir.to_string())),
            ];
            if let Json::Object(fields) = report {
                entries.extend(fields);
            }
            Ok(json::stringify(&Json::Object(entries)))
        }
        "oem-bmw" => {
            let dir = args
                .get(1)
                .map(String::as_str)
                .ok_or_else(|| {
                    Error::Protocol(format!("missing BMW/MINI data dir\n{USAGE}"))
                })?;
            if args
                .get(2)
                .map(String::as_str)
                .is_some_and(|a| a.eq_ignore_ascii_case("bimmer"))
            {
                let filter = args.get(3).map(String::as_str).unwrap_or("");
                let limit: usize = args
                    .get(4)
                    .and_then(|v| v.parse().ok())
                    .unwrap_or(20);
                let dataset = openlaunch_core::oem_bmw::load_bimmer_json(dir)?;
                let matches: Vec<Json> = dataset
                    .search(filter, limit)
                    .into_iter()
                    .map(|(request, job)| {
                        Json::Object(vec![
                            ("file".into(), Json::String(request.file.clone())),
                            ("request".into(), Json::String(request.key.clone())),
                            ("job".into(), job.to_json()),
                        ])
                    })
                    .collect();
                let files: Vec<Json> = dataset.files.iter().map(|f| f.to_json()).collect();
                return Ok(json::stringify(&Json::Object(vec![
                    ("command".into(), Json::String("oem-bmw".into())),
                    ("mode".into(), Json::String("bimmer".into())),
                    ("root".into(), Json::String(dir.to_string())),
                    ("filter".into(), Json::String(filter.to_string())),
                    ("summary".into(), dataset.summary_json()),
                    ("files".into(), Json::Array(files)),
                    ("count".into(), Json::Number(matches.len() as f64)),
                    ("matches".into(), Json::Array(matches)),
                ])));
            }
            if args
                .get(2)
                .map(String::as_str)
                .is_some_and(|a| a.eq_ignore_ascii_case("dtc"))
            {
                let code = args.get(3).map(String::as_str).ok_or_else(|| {
                    Error::Protocol(format!("missing DTC code\n{USAGE}"))
                })?;
                let auto9_dir = args
                    .get(4)
                    .map(String::as_str)
                    .unwrap_or("data/automotive9");
                let db = load_auto9_for_brand(auto9_dir, "bmw", "BMW")?;
                let matches = openlaunch_core::oem_bmw::bmw_dtc_lookup(&db, code);
                let list: Vec<Json> = matches
                    .iter()
                    .map(|(mfr, description)| {
                        Json::Object(vec![
                            ("manufacturer".into(), Json::String(mfr.clone())),
                            (
                                "description".into(),
                                Json::String(description.clone()),
                            ),
                        ])
                    })
                    .collect();
                return Ok(json::stringify(&Json::Object(vec![
                    ("command".into(), Json::String("oem-bmw".into())),
                    ("mode".into(), Json::String("dtc".into())),
                    (
                        "code".into(),
                        Json::String(code.trim().to_ascii_uppercase()),
                    ),
                    ("auto9_dir".into(), Json::String(auto9_dir.to_string())),
                    ("count".into(), Json::Number(list.len() as f64)),
                    ("matches".into(), Json::Array(list)),
                ])));
            }
            let sources = openlaunch_core::oem_bmw::scan_bmw_dir(dir)?;
            let report = openlaunch_core::oem_bmw::bmw_report_json(Some(&sources));
            let mut entries = vec![
                ("command".into(), Json::String("oem-bmw".into())),
                ("root".into(), Json::String(dir.to_string())),
            ];
            if let Json::Object(fields) = report {
                entries.extend(fields);
            }
            Ok(json::stringify(&Json::Object(entries)))
        }
        "oem-honda" => {
            let dir = args
                .get(1)
                .map(String::as_str)
                .ok_or_else(|| Error::Protocol(format!("missing Honda/Acura data dir\n{USAGE}")))?;
            if args
                .get(2)
                .map(String::as_str)
                .is_some_and(|a| a.eq_ignore_ascii_case("dtc"))
            {
                let code = args.get(3).map(String::as_str).ok_or_else(|| {
                    Error::Protocol(format!("missing DTC code\n{USAGE}"))
                })?;
                let auto9_dir = args
                    .get(4)
                    .map(String::as_str)
                    .unwrap_or("data/automotive9");
                let db = load_auto9_for_brand(auto9_dir, "honda", "Honda")?;
                let matches = openlaunch_core::oem_honda::honda_dtc_lookup(&db, code);
                let list: Vec<Json> = matches
                    .iter()
                    .map(|(mfr, description)| {
                        Json::Object(vec![
                            ("manufacturer".into(), Json::String(mfr.clone())),
                            (
                                "description".into(),
                                Json::String(description.clone()),
                            ),
                        ])
                    })
                    .collect();
                return Ok(json::stringify(&Json::Object(vec![
                    ("command".into(), Json::String("oem-honda".into())),
                    ("mode".into(), Json::String("dtc".into())),
                    (
                        "code".into(),
                        Json::String(code.trim().to_ascii_uppercase()),
                    ),
                    ("auto9_dir".into(), Json::String(auto9_dir.to_string())),
                    ("count".into(), Json::Number(list.len() as f64)),
                    ("matches".into(), Json::Array(list)),
                ])));
            }
            let sources = openlaunch_core::oem_honda::scan_honda_dir(dir)?;
            let report = openlaunch_core::oem_honda::honda_report_json(Some(&sources));
            let mut entries = vec![
                ("command".into(), Json::String("oem-honda".into())),
                ("root".into(), Json::String(dir.to_string())),
            ];
            if let Json::Object(fields) = report {
                entries.extend(fields);
            }
            Ok(json::stringify(&Json::Object(entries)))
        }
        "oem-mitsubishi" => {
            let dir = args
                .get(1)
                .map(String::as_str)
                .ok_or_else(|| Error::Protocol(format!("missing Mitsubishi data dir\n{USAGE}")))?;
            if args
                .get(2)
                .map(String::as_str)
                .is_some_and(|a| a.eq_ignore_ascii_case("dtc"))
            {
                let code = args.get(3).map(String::as_str).ok_or_else(|| {
                    Error::Protocol(format!("missing DTC code\n{USAGE}"))
                })?;
                let auto9_dir = args
                    .get(4)
                    .map(String::as_str)
                    .unwrap_or("data/automotive9");
                let db = load_auto9_for_brand(auto9_dir, "mitsubishi", "Mitsubishi")?;
                let matches =
                    openlaunch_core::oem_mitsubishi::mitsubishi_dtc_lookup(&db, code);
                let list: Vec<Json> = matches
                    .iter()
                    .map(|(mfr, description)| {
                        Json::Object(vec![
                            ("manufacturer".into(), Json::String(mfr.clone())),
                            (
                                "description".into(),
                                Json::String(description.clone()),
                            ),
                        ])
                    })
                    .collect();
                return Ok(json::stringify(&Json::Object(vec![
                    ("command".into(), Json::String("oem-mitsubishi".into())),
                    ("mode".into(), Json::String("dtc".into())),
                    (
                        "code".into(),
                        Json::String(code.trim().to_ascii_uppercase()),
                    ),
                    ("auto9_dir".into(), Json::String(auto9_dir.to_string())),
                    ("count".into(), Json::Number(list.len() as f64)),
                    ("matches".into(), Json::Array(list)),
                ])));
            }
            let sources = openlaunch_core::oem_mitsubishi::scan_mitsubishi_dir(dir)?;
            let report =
                openlaunch_core::oem_mitsubishi::mitsubishi_report_json(Some(&sources));
            let mut entries = vec![
                ("command".into(), Json::String("oem-mitsubishi".into())),
                ("root".into(), Json::String(dir.to_string())),
            ];
            if let Json::Object(fields) = report {
                entries.extend(fields);
            }
            Ok(json::stringify(&Json::Object(entries)))
        }
        "oem-nissan" => {
            let dir = args
                .get(1)
                .map(String::as_str)
                .ok_or_else(|| Error::Protocol(format!("missing ddt4all OEM dir\n{USAGE}")))?;
            let query = args.get(2).map(String::as_str).unwrap_or("all");
            let cat = load_oem(parsed, dir)?;
            if query.eq_ignore_ascii_case("dtc") {
                let code = args
                    .get(3)
                    .map(String::as_str)
                    .ok_or_else(|| Error::Protocol(format!("missing DTC code\n{USAGE}")))?;
                let auto9_dir = args
                    .get(4)
                    .map(String::as_str)
                    .unwrap_or("data/automotive9");
                let db = load_auto9_for_brand(auto9_dir, "nissan", "Nissan")?;
                let matches =
                    openlaunch_core::oem_nissan::nissan_dtc_lookup(&db, code);
                let list: Vec<Json> = matches
                    .iter()
                    .map(|(mfr, description)| {
                        Json::Object(vec![
                            ("manufacturer".into(), Json::String(mfr.clone())),
                            (
                                "description".into(),
                                Json::String(description.clone()),
                            ),
                        ])
                    })
                    .collect();
                Ok(json::stringify(&Json::Object(vec![
                    ("command".into(), Json::String("oem-nissan".into())),
                    ("mode".into(), Json::String("dtc".into())),
                    (
                        "code".into(),
                        Json::String(code.trim().to_ascii_uppercase()),
                    ),
                    ("auto9_dir".into(), Json::String(auto9_dir.to_string())),
                    ("count".into(), Json::Number(list.len() as f64)),
                    ("matches".into(), Json::Array(list)),
                ])))
            } else if query.eq_ignore_ascii_case("all") {
                let sources = match args.get(3) {
                    Some(ext) => Some(
                        openlaunch_core::oem_nissan::scan_nissan_dir(ext.as_str())?,
                    ),
                    None => None,
                };
                let report = openlaunch_core::oem_nissan::nissan_report_json(
                    &cat,
                    48,
                    sources.as_ref(),
                );
                let mut entries = vec![
                    ("command".into(), Json::String("oem-nissan".into())),
                    ("root".into(), Json::String(cat.root.clone())),
                    ("probe_cap".into(), Json::Number(48.0)),
                ];
                if let Json::Object(fields) = report {
                    entries.extend(fields);
                }
                Ok(json::stringify(&Json::Object(entries)))
            } else {
                let model = openlaunch_core::oem_nissan::model_for_query(query)
                    .ok_or_else(|| {
                        Error::Protocol(format!(
                            "unknown Nissan/Infiniti/Datsun model or project code '{query}' (try: oem-nissan <dir> all)"
                        ))
                    })?;
                let coverage =
                    openlaunch_core::oem_nissan::model_coverage(&cat, model);
                let verification =
                    openlaunch_core::oem_nissan::verify_model(&cat, model, 48);
                let mut model_entries = match coverage.to_json() {
                    Json::Object(e) => e,
                    _ => Vec::new(),
                };
                model_entries.push(("verification".into(), verification.to_json()));
                Ok(json::stringify(&Json::Object(vec![
                    ("command".into(), Json::String("oem-nissan".into())),
                    ("root".into(), Json::String(cat.root.clone())),
                    ("query".into(), Json::String(query.to_string())),
                    ("model".into(), Json::Object(model_entries)),
                ])))
            }
        }
        "oem-lada" => {
            let dir = args
                .get(1)
                .map(String::as_str)
                .ok_or_else(|| Error::Protocol(format!("missing ddt4all OEM dir\n{USAGE}")))?;
            let query = args.get(2).map(String::as_str).unwrap_or("all");
            let cat = load_oem(parsed, dir)?;
            if query.eq_ignore_ascii_case("dtc") {
                let code = args
                    .get(3)
                    .map(String::as_str)
                    .ok_or_else(|| Error::Protocol(format!("missing DTC code\n{USAGE}")))?;
                let auto9_dir = args
                    .get(4)
                    .map(String::as_str)
                    .unwrap_or("data/automotive9");
                let db = load_auto9_for_brand(auto9_dir, "lada", "Lada")?;
                let matches = openlaunch_core::oem_lada::lada_dtc_lookup(&db, code);
                let list: Vec<Json> = matches
                    .iter()
                    .map(|(mfr, description)| {
                        Json::Object(vec![
                            ("manufacturer".into(), Json::String(mfr.clone())),
                            (
                                "description".into(),
                                Json::String(description.clone()),
                            ),
                        ])
                    })
                    .collect();
                Ok(json::stringify(&Json::Object(vec![
                    ("command".into(), Json::String("oem-lada".into())),
                    ("mode".into(), Json::String("dtc".into())),
                    (
                        "code".into(),
                        Json::String(code.trim().to_ascii_uppercase()),
                    ),
                    ("auto9_dir".into(), Json::String(auto9_dir.to_string())),
                    ("count".into(), Json::Number(list.len() as f64)),
                    ("matches".into(), Json::Array(list)),
                ])))
            } else if query.eq_ignore_ascii_case("all") {
                let sources = match args.get(3) {
                    Some(ext) => {
                        Some(openlaunch_core::oem_lada::scan_lada_dir(ext.as_str())?)
                    }
                    None => None,
                };
                let report = openlaunch_core::oem_lada::lada_report_json(
                    &cat,
                    48,
                    sources.as_ref(),
                );
                let mut entries = vec![
                    ("command".into(), Json::String("oem-lada".into())),
                    ("root".into(), Json::String(cat.root.clone())),
                    ("probe_cap".into(), Json::Number(48.0)),
                ];
                if let Json::Object(fields) = report {
                    entries.extend(fields);
                }
                Ok(json::stringify(&Json::Object(entries)))
            } else {
                let model = openlaunch_core::oem_lada::model_for_query(query)
                    .ok_or_else(|| {
                        Error::Protocol(format!(
                            "unknown Lada/VAZ model or project code '{query}' (try: oem-lada <dir> all)"
                        ))
                    })?;
                let coverage =
                    openlaunch_core::oem_lada::model_coverage(&cat, model);
                let verification =
                    openlaunch_core::oem_lada::verify_model(&cat, model, 48);
                let mut model_entries = match coverage.to_json() {
                    Json::Object(e) => e,
                    _ => Vec::new(),
                };
                model_entries.push(("verification".into(), verification.to_json()));
                Ok(json::stringify(&Json::Object(vec![
                    ("command".into(), Json::String("oem-lada".into())),
                    ("root".into(), Json::String(cat.root.clone())),
                    ("query".into(), Json::String(query.to_string())),
                    ("model".into(), Json::Object(model_entries)),
                ])))
            }
        }
        "oem-global" => {
            let dir = args
                .get(1)
                .map(String::as_str)
                .ok_or_else(|| Error::Protocol(format!("missing global brands data dir\n{USAGE}")))?;
            if args
                .get(2)
                .map(String::as_str)
                .is_some_and(|a| a.eq_ignore_ascii_case("opendbc"))
            {
                let filter = args.get(3).map(String::as_str).unwrap_or("");
                let limit: usize = args
                    .get(4)
                    .and_then(|v| v.parse().ok())
                    .unwrap_or(20);
                let dataset = openlaunch_core::oem_global::load_opendbc_car(dir)?;
                let q = filter.trim().to_ascii_lowercase();
                let brands: Vec<Json> = dataset
                    .brands
                    .iter()
                    .filter(|b| q.is_empty() || b.brand.to_ascii_lowercase().contains(&q))
                    .map(|b| b.summary_json())
                    .collect();
                let fingerprints: Vec<Json> = dataset
                    .search_fingerprints(filter, limit)
                    .into_iter()
                    .map(|f| f.to_json())
                    .collect();
                let dids: Vec<Json> = dataset
                    .did_table
                    .iter()
                    .filter(|d| {
                        q.is_empty()
                            || d.name.to_ascii_lowercase().contains(&q)
                            || d.value.to_ascii_lowercase().contains(&q)
                    })
                    .map(|d| d.to_json())
                    .collect();
                return Ok(json::stringify(&Json::Object(vec![
                    ("command".into(), Json::String("oem-global".into())),
                    ("mode".into(), Json::String("opendbc".into())),
                    ("root".into(), Json::String(dir.to_string())),
                    ("filter".into(), Json::String(filter.to_string())),
                    ("summary".into(), dataset.summary_json()),
                    ("brands".into(), Json::Array(brands)),
                    ("fingerprints".into(), Json::Array(fingerprints)),
                    ("dids".into(), Json::Array(dids)),
                ])));
            }
            if args
                .get(2)
                .map(String::as_str)
                .is_some_and(|a| a.eq_ignore_ascii_case("dtc"))
            {
                let code = args.get(3).map(String::as_str).ok_or_else(|| {
                    Error::Protocol(format!("missing DTC code\n{USAGE}"))
                })?;
                let auto9_dir = args
                    .get(4)
                    .map(String::as_str)
                    .unwrap_or("data/automotive9");
                let db = load_auto9_for_brand(auto9_dir, "global", "Subaru")?;
                let matches = openlaunch_core::oem_global::global_dtc_lookup(&db, code);
                let list: Vec<Json> = matches
                    .iter()
                    .map(|(mfr, description)| {
                        Json::Object(vec![
                            ("manufacturer".into(), Json::String(mfr.clone())),
                            (
                                "description".into(),
                                Json::String(description.clone()),
                            ),
                        ])
                    })
                    .collect();
                return Ok(json::stringify(&Json::Object(vec![
                    ("command".into(), Json::String("oem-global".into())),
                    ("mode".into(), Json::String("dtc".into())),
                    (
                        "code".into(),
                        Json::String(code.trim().to_ascii_uppercase()),
                    ),
                    ("auto9_dir".into(), Json::String(auto9_dir.to_string())),
                    ("count".into(), Json::Number(list.len() as f64)),
                    ("matches".into(), Json::Array(list)),
                ])));
            }
            let sources = openlaunch_core::oem_global::scan_global_dir(dir)?;
            let report = openlaunch_core::oem_global::global_report_json(Some(&sources));
            let mut entries = vec![
                ("command".into(), Json::String("oem-global".into())),
                ("root".into(), Json::String(dir.to_string())),
            ];
            if let Json::Object(fields) = report {
                entries.extend(fields);
            }
            Ok(json::stringify(&Json::Object(entries)))
        }
        "oem-rising" => {
            let dir = args
                .get(1)
                .map(String::as_str)
                .ok_or_else(|| Error::Protocol(format!("missing rising brands data dir\n{USAGE}")))?;
            if args
                .get(2)
                .map(String::as_str)
                .is_some_and(|a| a.eq_ignore_ascii_case("dtc"))
            {
                let code = args.get(3).map(String::as_str).ok_or_else(|| {
                    Error::Protocol(format!("missing DTC code\n{USAGE}"))
                })?;
                let auto9_dir = args
                    .get(4)
                    .map(String::as_str)
                    .unwrap_or("data/automotive9");
                let db = load_auto9_for_brand(auto9_dir, "rising", "BYD")?;
                let matches = openlaunch_core::oem_rising::rising_dtc_lookup(&db, code);
                let list: Vec<Json> = matches
                    .iter()
                    .map(|(mfr, description)| {
                        Json::Object(vec![
                            ("manufacturer".into(), Json::String(mfr.clone())),
                            (
                                "description".into(),
                                Json::String(description.clone()),
                            ),
                        ])
                    })
                    .collect();
                return Ok(json::stringify(&Json::Object(vec![
                    ("command".into(), Json::String("oem-rising".into())),
                    ("mode".into(), Json::String("dtc".into())),
                    (
                        "code".into(),
                        Json::String(code.trim().to_ascii_uppercase()),
                    ),
                    ("auto9_dir".into(), Json::String(auto9_dir.to_string())),
                    ("count".into(), Json::Number(list.len() as f64)),
                    ("matches".into(), Json::Array(list)),
                ])));
            }
            let sources = openlaunch_core::oem_rising::scan_rising_dir(dir)?;
            let report = openlaunch_core::oem_rising::rising_report_json(Some(&sources));
            let mut entries = vec![
                ("command".into(), Json::String("oem-rising".into())),
                ("root".into(), Json::String(dir.to_string())),
            ];
            if let Json::Object(fields) = report {
                entries.extend(fields);
            }
            Ok(json::stringify(&Json::Object(entries)))
        }
        "oem-ev" => {
            let dir = args
                .get(1)
                .map(String::as_str)
                .ok_or_else(|| Error::Protocol(format!("missing EV data dir\n{USAGE}")))?;
            if args
                .get(2)
                .map(String::as_str)
                .is_some_and(|a| a.eq_ignore_ascii_case("ovms"))
            {
                let filter = args.get(3).map(String::as_str).unwrap_or("");
                let limit: usize = args
                    .get(4)
                    .and_then(|v| v.parse().ok())
                    .unwrap_or(20);
                let dataset = openlaunch_core::oem_ev::load_ovms_index(dir)?;
                let q = filter.trim().to_ascii_lowercase();
                let components: Vec<Json> = dataset
                    .components
                    .iter()
                    .filter(|c| q.is_empty() || c.component.to_ascii_lowercase().contains(&q))
                    .map(|c| c.summary_json())
                    .collect();
                let polls: Vec<Json> = dataset
                    .search_polls(filter, limit)
                    .into_iter()
                    .map(|e| e.to_json())
                    .collect();
                let did_limit = if filter.trim().is_empty() { 0 } else { limit };
                let did_defs: Vec<Json> = dataset
                    .search_did_defs(filter, did_limit)
                    .into_iter()
                    .map(|d| d.to_json())
                    .collect();
                return Ok(json::stringify(&Json::Object(vec![
                    ("command".into(), Json::String("oem-ev".into())),
                    ("mode".into(), Json::String("ovms".into())),
                    ("root".into(), Json::String(dir.to_string())),
                    ("filter".into(), Json::String(filter.to_string())),
                    ("summary".into(), dataset.summary_json()),
                    ("components".into(), Json::Array(components)),
                    ("polls".into(), Json::Array(polls)),
                    ("did_defs".into(), Json::Array(did_defs)),
                ])));
            }
            if args
                .get(2)
                .map(String::as_str)
                .is_some_and(|a| a.eq_ignore_ascii_case("iternio"))
            {
                let filter = args.get(3).map(String::as_str).unwrap_or("");
                let limit: usize = args
                    .get(4)
                    .and_then(|v| v.parse().ok())
                    .unwrap_or(20);
                let dataset = openlaunch_core::oem_ev::load_iternio_profiles(dir)?;
                let profiles: Vec<Json> = dataset
                    .search(filter, limit)
                    .into_iter()
                    .map(|p| p.to_json())
                    .collect();
                let car_map: Vec<Json> = dataset
                    .car_map
                    .iter()
                    .map(|c| c.to_json())
                    .collect();
                return Ok(json::stringify(&Json::Object(vec![
                    ("command".into(), Json::String("oem-ev".into())),
                    ("mode".into(), Json::String("iternio".into())),
                    ("root".into(), Json::String(dir.to_string())),
                    ("filter".into(), Json::String(filter.to_string())),
                    ("summary".into(), dataset.summary_json()),
                    ("count".into(), Json::Number(profiles.len() as f64)),
                    ("profiles".into(), Json::Array(profiles)),
                    ("car_map".into(), Json::Array(car_map)),
                ])));
            }
            if args
                .get(2)
                .map(String::as_str)
                .is_some_and(|a| a.eq_ignore_ascii_case("dtc"))
            {
                let code = args.get(3).map(String::as_str).ok_or_else(|| {
                    Error::Protocol(format!("missing DTC code\n{USAGE}"))
                })?;
                let auto9_dir = args
                    .get(4)
                    .map(String::as_str)
                    .unwrap_or("data/automotive9");
                let db = load_auto9_for_brand(auto9_dir, "ev", "Nissan")?;
                let matches = openlaunch_core::oem_ev::ev_dtc_lookup(&db, code);
                let list: Vec<Json> = matches
                    .iter()
                    .map(|(mfr, description)| {
                        Json::Object(vec![
                            ("manufacturer".into(), Json::String(mfr.clone())),
                            (
                                "description".into(),
                                Json::String(description.clone()),
                            ),
                        ])
                    })
                    .collect();
                return Ok(json::stringify(&Json::Object(vec![
                    ("command".into(), Json::String("oem-ev".into())),
                    ("mode".into(), Json::String("dtc".into())),
                    (
                        "code".into(),
                        Json::String(code.trim().to_ascii_uppercase()),
                    ),
                    ("auto9_dir".into(), Json::String(auto9_dir.to_string())),
                    ("count".into(), Json::Number(list.len() as f64)),
                    ("matches".into(), Json::Array(list)),
                ])));
            }
            if args
                .get(2)
                .map(String::as_str)
                .is_some_and(|a| a.eq_ignore_ascii_case("nexon"))
            {
                let filter = args.get(3).map(String::as_str).unwrap_or("");
                let filter_lower = filter.trim().to_ascii_lowercase();
                let summaries = openlaunch_core::oem_ev::load_nexon_summaries(dir)?;
                let total_ecus = summaries.len();
                let mut matched_ecus = 0usize;
                let mut matched_dids = 0usize;
                let mut list: Vec<Json> = Vec::new();
                for summary in &summaries {
                    let ecu_match = filter_lower.is_empty()
                        || summary.ecu.to_ascii_lowercase().contains(&filter_lower)
                        || summary.file.to_ascii_lowercase().contains(&filter_lower);
                    let dids: Vec<Json> = summary
                        .dids
                        .iter()
                        .filter(|did| {
                            ecu_match || did.to_ascii_lowercase().contains(&filter_lower)
                        })
                        .map(|did| Json::String(did.clone()))
                        .collect();
                    if !ecu_match && dids.is_empty() {
                        continue;
                    }
                    matched_ecus += 1;
                    matched_dids += dids.len();
                    list.push(Json::Object(vec![
                        ("file".into(), Json::String(summary.file.clone())),
                        ("ecu".into(), Json::String(summary.ecu.clone())),
                        ("items".into(), Json::Number(summary.items as f64)),
                        (
                            "read_22_items".into(),
                            Json::Number(summary.read_22_items as f64),
                        ),
                        (
                            "other_service_items".into(),
                            Json::Number(summary.other_service_items as f64),
                        ),
                        (
                            "value_params".into(),
                            Json::Number(summary.value_params as f64),
                        ),
                        (
                            "byte_params".into(),
                            Json::Number(summary.byte_params as f64),
                        ),
                        ("unique_dids".into(), Json::Number(dids.len() as f64)),
                        ("dids".into(), Json::Array(dids)),
                    ]));
                }
                return Ok(json::stringify(&Json::Object(vec![
                    ("command".into(), Json::String("oem-ev".into())),
                    ("mode".into(), Json::String("nexon".into())),
                    ("root".into(), Json::String(dir.to_string())),
                    ("filter".into(), Json::String(filter.to_string())),
                    ("total_ecus".into(), Json::Number(total_ecus as f64)),
                    ("ecus".into(), Json::Number(matched_ecus as f64)),
                    ("matched_dids".into(), Json::Number(matched_dids as f64)),
                    ("summaries".into(), Json::Array(list)),
                ])));
            }
            if args
                .get(2)
                .map(String::as_str)
                .is_some_and(|a| a.eq_ignore_ascii_case("zoeweb"))
            {
                let summary = openlaunch_core::oem_ev::load_zoeweb_summary(dir)?;
                return Ok(json::stringify(&Json::Object(vec![
                    ("command".into(), Json::String("oem-ev".into())),
                    ("mode".into(), Json::String("zoeweb".into())),
                    ("root".into(), Json::String(dir.to_string())),
                    ("summary".into(), summary.to_json()),
                ])));
            }
            if args
                .get(2)
                .map(String::as_str)
                .is_some_and(|a| a.eq_ignore_ascii_case("canze"))
            {
                let canze_dir = args
                    .get(3)
                    .map(String::as_str)
                    .unwrap_or("data/renault/canze");
                let summary =
                    openlaunch_core::oem_ev::canze_local_summary(canze_dir)?;
                return Ok(json::stringify(&Json::Object(vec![
                    ("command".into(), Json::String("oem-ev".into())),
                    ("mode".into(), Json::String("canze".into())),
                    ("root".into(), Json::String(dir.to_string())),
                    ("canze_dir".into(), Json::String(canze_dir.to_string())),
                    ("summary".into(), summary.to_json()),
                ])));
            }
            let sources = openlaunch_core::oem_ev::scan_ev_dir(dir)?;
            let report = openlaunch_core::oem_ev::ev_report_json(Some(&sources));
            let mut entries = vec![
                ("command".into(), Json::String("oem-ev".into())),
                ("root".into(), Json::String(dir.to_string())),
            ];
            if let Json::Object(fields) = report {
                entries.extend(fields);
            }
            Ok(json::stringify(&Json::Object(entries)))
        }
        "oem-mercedes" => {
            let dir = args
                .get(1)
                .map(String::as_str)
                .ok_or_else(|| Error::Protocol(format!("missing ddt4all OEM dir\n{USAGE}")))?;
            let query = args.get(2).map(String::as_str).unwrap_or("all");
            let cat = load_oem(parsed, dir)?;
            if query.eq_ignore_ascii_case("dtc") {
                let code = args
                    .get(3)
                    .map(String::as_str)
                    .ok_or_else(|| Error::Protocol(format!("missing DTC code\n{USAGE}")))?;
                let auto9_dir = args
                    .get(4)
                    .map(String::as_str)
                    .unwrap_or("data/automotive9");
                let db = load_auto9_for_brand(auto9_dir, "mercedes", "Mercedes")?;
                let matches =
                    openlaunch_core::oem_mercedes::mercedes_dtc_lookup(&db, code);
                let list: Vec<Json> = matches
                    .iter()
                    .map(|(mfr, description)| {
                        Json::Object(vec![
                            ("manufacturer".into(), Json::String(mfr.clone())),
                            (
                                "description".into(),
                                Json::String(description.clone()),
                            ),
                        ])
                    })
                    .collect();
                Ok(json::stringify(&Json::Object(vec![
                    ("command".into(), Json::String("oem-mercedes".into())),
                    ("mode".into(), Json::String("dtc".into())),
                    (
                        "code".into(),
                        Json::String(code.trim().to_ascii_uppercase()),
                    ),
                    ("auto9_dir".into(), Json::String(auto9_dir.to_string())),
                    ("count".into(), Json::Number(list.len() as f64)),
                    ("matches".into(), Json::Array(list)),
                ])))
            } else if query.eq_ignore_ascii_case("all") {
                let sources = match args.get(3) {
                    Some(ext) => Some(
                        openlaunch_core::oem_mercedes::scan_mercedes_dir(ext.as_str())?,
                    ),
                    None => None,
                };
                let report = openlaunch_core::oem_mercedes::mercedes_report_json(
                    &cat,
                    48,
                    sources.as_ref(),
                );
                let mut entries = vec![
                    ("command".into(), Json::String("oem-mercedes".into())),
                    ("root".into(), Json::String(cat.root.clone())),
                    ("probe_cap".into(), Json::Number(48.0)),
                ];
                if let Json::Object(fields) = report {
                    entries.extend(fields);
                }
                Ok(json::stringify(&Json::Object(entries)))
            } else {
                let model = openlaunch_core::oem_mercedes::model_for_query(query)
                    .ok_or_else(|| {
                        Error::Protocol(format!(
                            "unknown Mercedes-Benz/Smart model or project code '{query}' (try: oem-mercedes <dir> all)"
                        ))
                    })?;
                let coverage =
                    openlaunch_core::oem_mercedes::model_coverage(&cat, model);
                let verification =
                    openlaunch_core::oem_mercedes::verify_model(&cat, model, 48);
                let mut model_entries = match coverage.to_json() {
                    Json::Object(e) => e,
                    _ => Vec::new(),
                };
                model_entries.push(("verification".into(), verification.to_json()));
                Ok(json::stringify(&Json::Object(vec![
                    ("command".into(), Json::String("oem-mercedes".into())),
                    ("root".into(), Json::String(cat.root.clone())),
                    ("query".into(), Json::String(query.to_string())),
                    ("model".into(), Json::Object(model_entries)),
                ])))
            }
        }
        "seedkeys" => {
            let list: Vec<String> = openlaunch_core::seedkey::SEEDKEY_ALGOS
                .iter()
                .map(|a| {
                    format!(
                        "{{\"id\":\"{}\",\"name\":\"{}\",\"seed_len\":{},\"key_len\":{},\"params\":\"{}\",\"description\":\"{}\"}}",
                        esc(a.id),
                        esc(a.name),
                        a.seed_len,
                        a.key_len,
                        esc(a.param_desc),
                        esc(a.description)
                    )
                })
                .collect();
            Ok(format!(
                "{{\"command\":\"seedkeys\",\"count\":{},\"algorithms\":[{}]}}",
                list.len(),
                list.join(",")
            ))
        }
        "seedkey" => {
            let algo = args
                .get(1)
                .ok_or_else(|| Error::Protocol(format!("missing algorithm\n{USAGE}")))?;
            let seed = parse_hex_bytes(args, 2, "seed")?;
            let params = match args.get(3) {
                Some(_) => parse_hex_bytes(args, 3, "params")?,
                None => Vec::new(),
            };
            let spec = openlaunch_core::seedkey::by_id(algo).ok_or_else(|| {
                Error::Protocol(format!("unknown seed-key algorithm '{algo}' (try: seedkeys)"))
            })?;
            let key = openlaunch_core::seedkey::unlock(spec.id, &seed, &params).ok_or_else(|| {
                Error::Protocol(format!(
                    "algorithm '{}' rejected seed/params (seed {} bytes, params: {})",
                    spec.id,
                    seed.len(),
                    spec.param_desc
                ))
            })?;
            Ok(format!(
                "{{\"command\":\"seedkey\",\"algo\":\"{}\",\"name\":\"{}\",\"seed\":\"{}\",\"key\":\"{}\"}}",
                esc(spec.id),
                esc(spec.name),
                hex_spaced(&seed),
                hex_spaced(&key)
            ))
        }
        "kwp1281-ident" | "kwp1281-dtc" | "kwp1281-live" | "kwp1281-clear" => {
            let brand = brand(args.get(1))?;
            if cmd == "kwp1281-clear"
                && !openlaunch_core::kwp1281::kwp1281_allows(
                    parsed.mode,
                    openlaunch_core::kwp1281::TITLE_FAULT_CODES_DELETE,
                )
            {
                return Err(Error::Blocked(format!(
                    "kwp1281-clear is blocked in {} mode (real clearing requires --allow-clear-dtc or --allow-write with a pre-clear JSON backup)",
                    parsed.mode.as_str()
                )));
            }
            let mut line = match &parsed.kline {
                Some(path) => Kwp1281CliLine::Serial(
                    openlaunch_core::kwp1281::SerialKklLine::open(
                        path,
                        std::time::Duration::from_millis(KLINE_SERIAL_TIMEOUT_MS),
                    )?,
                ),
                None => Kwp1281CliLine::Sim(openlaunch_core::kwp1281::Kwp1281Sim::new()),
            };
            let mut client =
                openlaunch_core::kwp1281::Kwp1281Client::new(&mut line, parsed.mode);
            let session = client.connect(openlaunch_core::kwp1281::ADDR_ENGINE)?;
            let transport_label = if parsed.kline.is_some() {
                "kwp1281-kline"
            } else {
                "kwp1281-sim"
            };
            match cmd {
                "kwp1281-ident" => Ok(format!(
                    "{{\"command\":\"kwp1281-ident\",\"brand\":\"{}\",\"transport\":\"{}\",\"mode\":\"{}\",\"address\":\"0x{:02X}\",\"protocol_version\":{},\"unconfirmed\":true,\"ident\":\"{}\"}}",
                    esc(brand.id),
                    transport_label,
                    parsed.mode.as_str(),
                    session.address,
                    session.protocol_version,
                    esc(&session.ident_text())
                )),
                "kwp1281-dtc" => {
                    let faults = client.read_fault_codes()?;
                    let list: Vec<String> = faults
                        .iter()
                        .map(|f| {
                            format!(
                                "{{\"code\":\"{}\",\"number\":{},\"status\":\"0x{:02X}\",\"status_text\":\"{}\"}}",
                                f.code(),
                                f.number,
                                f.status,
                                f.status_text()
                            )
                        })
                        .collect();
                    Ok(format!(
                        "{{\"command\":\"kwp1281-dtc\",\"brand\":\"{}\",\"transport\":\"{}\",\"mode\":\"{}\",\"count\":{},\"dtcs\":[{}]}}",
                        esc(brand.id),
                        transport_label,
                        parsed.mode.as_str(),
                        list.len(),
                        list.join(",")
                    ))
                }
                "kwp1281-live" => {
                    let raw = args
                        .get(2)
                        .ok_or_else(|| Error::Protocol(format!("missing group\n{USAGE}")))?;
                    let group = match raw.strip_prefix("0x").or_else(|| raw.strip_prefix("0X"))
                    {
                        Some(hex) => u8::from_str_radix(hex, 16),
                        None => raw.parse::<u8>(),
                    }
                    .map_err(|_| Error::Protocol(format!("bad group '{raw}' (0..255)")))?;
                    let values = client.group_read(group)?;
                    let list: Vec<String> = values
                        .iter()
                        .map(|v| {
                            let r = v.decode();
                            format!(
                                "{{\"type\":{},\"a\":{},\"b\":{},\"value\":{},\"unit\":\"{}\",\"text\":\"{}\"}}",
                                v.sensor_type,
                                v.a,
                                v.b,
                                match r.value {
                                    Some(x) if x.is_finite() => {
                                        let rounded = (x * 1000.0).round() / 1000.0;
                                        format!("{rounded}")
                                    }
                                    _ => "null".to_string(),
                                },
                                esc(r.unit),
                                esc(&r.text)
                            )
                        })
                        .collect();
                    Ok(format!(
                        "{{\"command\":\"kwp1281-live\",\"brand\":\"{}\",\"transport\":\"{}\",\"mode\":\"{}\",\"group\":{},\"values\":[{}]}}",
                        esc(brand.id),
                        transport_label,
                        parsed.mode.as_str(),
                        group,
                        list.join(",")
                    ))
                }
                "kwp1281-clear" => {
                    let mut backup_path: Option<String> = None;
                    let mut backed_up = 0usize;
                    if parsed.mode.is_real() {
                        let faults = client.read_fault_codes()?;
                        let entries: Vec<DtcClearEntry> = faults
                            .iter()
                            .map(|f| {
                                DtcClearEntry::new(
                                    f.code(),
                                    format!("0x{:02X}", f.status),
                                    f.status_text(),
                                )
                            })
                            .collect();
                        backed_up = entries.len();
                        let (path, _) = write_clear_backup(
                            std::path::Path::new(&parsed.backup_dir),
                            brand.id,
                            "KWP1281",
                            None,
                            "kwp1281",
                            "",
                            entries,
                        )?;
                        backup_path = Some(path.display().to_string());
                    }
                    let remaining = client.clear_fault_codes()?;
                    Ok(json::stringify(&Json::Object(vec![
                        ("command".into(), Json::String("kwp1281-clear".into())),
                        ("brand".into(), Json::String(brand.id.into())),
                        ("transport".into(), Json::String(transport_label.into())),
                        ("mode".into(), Json::String(parsed.mode.as_str().into())),
                        ("cleared".into(), Json::Bool(true)),
                        ("remaining".into(), Json::Number(remaining.len() as f64)),
                        (
                            "backup".into(),
                            backup_path.map(Json::String).unwrap_or(Json::Null),
                        ),
                        (
                            "dtcs_backed_up".into(),
                            Json::Number(backed_up as f64),
                        ),
                    ])))
                }
                _ => unreachable!(),
            }
        }
        "kwp-start" | "kwp-dtc" | "kwp-live" | "kwp-clear" => {
            let brand = brand(args.get(1))?;
            if cmd == "kwp-clear"
                && !openlaunch_core::kwp::kwp_allows(parsed.mode, 0x14)
            {
                return Err(Error::Blocked(format!(
                    "kwp-clear is blocked in {} mode (real clearing requires --allow-clear-dtc or --allow-write with a pre-clear JSON backup)",
                    parsed.mode.as_str()
                )));
            }
            let (mut link, transport_label): (
                Box<dyn openlaunch_core::kwp::KwpLink>,
                &str,
            ) = match &parsed.kline {
                Some(path) => (
                    Box::new(openlaunch_core::kwp::SerialKwpLink::open(
                        path,
                        std::time::Duration::from_millis(KLINE_SERIAL_TIMEOUT_MS),
                    )?),
                    "kwp-kline",
                ),
                None => match &parsed.elm {
                    Some(raw) => {
                        let (addr, baud) = split_elm_addr(raw, parsed.baud)?;
                        let stream = Elm327Stream::connect(&addr, baud)?;
                        let protocol = if parsed.iso9141 {
                            openlaunch_core::kwp::ElmKwpProtocol::Iso9141
                        } else {
                            openlaunch_core::kwp::ElmKwpProtocol::KwpFastInit
                        };
                        let mut elm = openlaunch_core::kwp::ElmKwpLink::with_protocol(
                            stream,
                            openlaunch_core::kwp::TESTER_ADDRESS,
                            openlaunch_core::kwp::DEFAULT_ECU_ADDRESS,
                            protocol,
                        );
                        elm.init()?;
                        (
                            Box::new(elm),
                            if parsed.iso9141 {
                                "kwp-elm-iso9141"
                            } else {
                                "kwp-elm"
                            },
                        )
                    }
                    None => {
                        if parsed.iso9141 {
                            (
                                Box::new(openlaunch_core::kwp::KwpSimLink::iso9141(brand))
                                    as Box<dyn openlaunch_core::kwp::KwpLink>,
                                "kwp-sim-iso9141",
                            )
                        } else {
                            (
                                Box::new(openlaunch_core::kwp::KwpSimLink::new(brand))
                                    as Box<dyn openlaunch_core::kwp::KwpLink>,
                                "kwp-sim",
                            )
                        }
                    }
                },
            };
            let mut client = if parsed.iso9141 {
                openlaunch_core::kwp::KwpClient::iso9141(&mut link, parsed.mode)
            } else {
                openlaunch_core::kwp::KwpClient::new(&mut link, parsed.mode)
            };
            let session = client.start_communication()?;
            match cmd {
                "kwp-start" => Ok(format!(
                    "{{\"command\":\"kwp-start\",\"brand\":\"{}\",\"transport\":\"{}\",\"mode\":\"{}\",\"kb1\":\"0x{:02X}\",\"kb2\":\"0x{:02X}\"}}",
                    esc(brand.id),
                    transport_label,
                    parsed.mode.as_str(),
                    session.kb1,
                    session.kb2
                )),
                "kwp-dtc" => {
                    let obdex_db = match &parsed.obdex {
                        Some(p) => Some(load_obdex(p)?),
                        None => None,
                    };
                    let tables = load_dtc_tables(parsed)?;
                    let auto9_db = load_auto9(parsed)?;
                    let dtcs = client.read_dtcs()?;
                    let list: Vec<String> = dtcs
                        .iter()
                        .map(|d| {
                            let res = openlaunch_core::dtc_resolver::resolve_with_auto9(
                                brand.id,
                                &d.code,
                                &tables,
                                obdex_db.as_ref(),
                                auto9_db.as_ref(),
                            );
                            format!(
                                "{{\"code\":\"{}\",\"description\":\"{}\",\"description_tr\":\"{}\",\"dtc_tier\":{},\"dtc_source\":\"{}\",\"status\":\"0x{:02X}\"}}",
                                esc(&d.code),
                                esc(&res.description),
                                esc(&res.description_tr),
                                res.tier,
                                esc(&res.source),
                                d.status
                            )
                        })
                        .collect();
                    Ok(format!(
                        "{{\"command\":\"kwp-dtc\",\"brand\":\"{}\",\"transport\":\"{}\",\"mode\":\"{}\",\"count\":{},\"dtcs\":[{}]}}",
                        esc(brand.id),
                        transport_label,
                        parsed.mode.as_str(),
                        list.len(),
                        list.join(",")
                    ))
                }
                "kwp-live" => {
                    let local_id = parse_hex_u16(args, 2, "local_id")?;
                    let data = client.read_data(local_id)?;
                    let decoded = match signals::by_did(local_id) {
                        Some(def) => match signals::decode_signal(def, &data) {
                            Ok(r) => format!(
                                "{{\"name\":\"{}\",\"value\":{},\"unit\":\"{}\",\"text\":\"{}\",\"raw_value\":{}}}",
                                esc(r.def.name),
                                if r.value.is_finite() {
                                    format!("{}", r.value)
                                } else {
                                    "null".to_string()
                                },
                                esc(r.def.unit),
                                esc(&r.text),
                                r.raw_value
                            ),
                            Err(_) => "null".to_string(),
                        },
                        None => "null".to_string(),
                    };
                    Ok(format!(
                        "{{\"command\":\"kwp-live\",\"brand\":\"{}\",\"transport\":\"{}\",\"mode\":\"{}\",\"local_id\":\"0x{:04X}\",\"raw\":\"{}\",\"decoded\":{}}}",
                        esc(brand.id),
                        transport_label,
                        parsed.mode.as_str(),
                        local_id,
                        hex(&data),
                        decoded
                    ))
                }
                _ => {
                    let mut backup_path: Option<String> = None;
                    let mut backed_up = 0usize;
                    if parsed.mode.is_real() {
                        let dtcs = client.read_dtcs()?;
                        let entries: Vec<DtcClearEntry> = dtcs
                            .iter()
                            .map(|d| {
                                DtcClearEntry::new(
                                    &d.code,
                                    format!("0x{:02X}", d.status),
                                    "",
                                )
                            })
                            .collect();
                        backed_up = entries.len();
                        let (path, _) = write_clear_backup(
                            std::path::Path::new(&parsed.backup_dir),
                            brand.id,
                            "KWP2000",
                            None,
                            "kwp2000",
                            "",
                            entries,
                        )?;
                        backup_path = Some(path.display().to_string());
                    }
                    client.clear_dtcs()?;
                    Ok(json::stringify(&Json::Object(vec![
                        ("command".into(), Json::String("kwp-clear".into())),
                        ("brand".into(), Json::String(brand.id.into())),
                        ("transport".into(), Json::String(transport_label.into())),
                        ("mode".into(), Json::String(parsed.mode.as_str().into())),
                        ("cleared".into(), Json::Bool(true)),
                        (
                            "backup".into(),
                            backup_path.map(Json::String).unwrap_or(Json::Null),
                        ),
                        (
                            "dtcs_backed_up".into(),
                            Json::Number(backed_up as f64),
                        ),
                    ])))
                }
            }
        }
        "tp20-ident" | "tp20-dtc" => tp20_command(parsed, cmd, args),
        "decode-vin" => {
            let raw = args
                .get(1)
                .ok_or_else(|| Error::Protocol(format!("missing VIN\n{USAGE}")))?;
            let info = decode_vin(raw)?;
            let (brand_id, brand_display) = match info.brand {
                Some(b) => (format!("\"{}\"", esc(b.id)), format!("\"{}\"", esc(b.display))),
                None => ("null".to_string(), "null".to_string()),
            };
            Ok(format!(
                "{{\"command\":\"decode-vin\",\"vin\":\"{}\",\"wmi\":\"{}\",\"vds\":\"{}\",\"model_year_char\":\"{}\",\"model_year\":{},\"plant\":\"{}\",\"serial\":\"{}\",\"brand\":{},\"brand_display\":{}}}",
                esc(&info.vin),
                esc(&info.wmi),
                esc(&info.vds),
                info.model_year_char,
                info.model_year,
                info.plant,
                esc(&info.serial),
                brand_id,
                brand_display
            ))
        }
        "ecu-index" => {
            let dir = args
                .get(1)
                .ok_or_else(|| Error::Protocol(format!("missing ecu dir\n{USAGE}")))?;
            let index = openlaunch_core::ddt4all_ecu::EcuIndex::build(dir)?;
            let entries_json: Vec<Json> = index
                .entries
                .iter()
                .map(|e| {
                    Json::Object(vec![
                        ("file".into(), Json::String(e.file.clone())),
                        ("ecu_name".into(), Json::String(e.ecu_name.clone())),
                        (
                            "send_id".into(),
                            match e.send_id {
                                Some(v) => Json::Number(v as f64),
                                None => Json::Null,
                            },
                        ),
                        (
                            "keys".into(),
                            Json::Array(
                                e.keys
                                    .iter()
                                    .map(|k| Json::String(k.clone()))
                                    .collect(),
                            ),
                        ),
                    ])
                })
                .collect();
            let written = match args.get(2) {
                Some(out) => {
                    let doc = Json::Object(vec![
                        ("dir".into(), Json::String(dir.clone())),
                        ("skipped".into(), Json::Number(index.skipped as f64)),
                        ("entries".into(), Json::Array(entries_json.clone())),
                    ]);
                    std::fs::write(out, format!("{}\n", openlaunch_core::json::stringify(&doc)))
                        .map_err(|e| Error::Io(format!("write {out}: {e}")))?;
                    format!("\"{}\"", esc(out))
                }
                None => "null".to_string(),
            };
            Ok(format!(
                "{{\"command\":\"ecu-index\",\"dir\":\"{}\",\"indexed\":{},\"skipped\":{},\"written\":{},\"entries\":[{}]}}",
                esc(dir),
                index.entries.len(),
                index.skipped,
                written,
                entries_json
                    .iter()
                    .map(openlaunch_core::json::stringify)
                    .collect::<Vec<_>>()
                    .join(",")
            ))
        }
        "identify" => {
            let brand = brand(args.get(1))?;
            let mut transport = open_transport(parsed, brand)?;
            let mut client = make_client(&mut transport, parsed);
            let id = identify_vehicle(&mut client)?;
            let (brand_id, brand_display) = match id.vin.brand {
                Some(b) => (format!("\"{}\"", esc(b.id)), format!("\"{}\"", esc(b.display))),
                None => ("null".to_string(), "null".to_string()),
            };
            let matched = id.vin.brand.map(|b| b.id) == Some(brand.id);
            let opt_str = |v: &Option<String>| match v {
                Some(s) => format!("\"{}\"", esc(s)),
                None => "null".to_string(),
            };
            let mut matched_ecu_filename: Option<String> = None;
            let (ecu_file_json, ecu_dir_error_json) = match &parsed.ecu_dir {
                Some(dir) => {
                    match openlaunch_core::ddt4all_ecu::EcuIndex::build(dir) {
                        Ok(index) => {
                            let candidates: Vec<String> = [
                                id.part_number.clone(),
                                id.software_version.clone(),
                            ]
                            .into_iter()
                            .flatten()
                            .collect();
                            let found = index
                                .find(&candidates)
                                .map(|e| {
                                    matched_ecu_filename = Some(
                                        std::path::Path::new(&e.file)
                                            .file_name()
                                            .map(|n| n.to_string_lossy().into_owned())
                                            .unwrap_or_else(|| e.file.clone()),
                                    );
                                    format!("\"{}\"", esc(&e.file))
                                })
                                .unwrap_or_else(|| "null".to_string());
                            (found, "null".to_string())
                        }
                        Err(e) => (
                            "null".to_string(),
                            format!("\"{}\"", esc(&e.to_string())),
                        ),
                    }
                }
                None => ("null".to_string(), "null".to_string()),
            };
            let oem_json = match &parsed.oem_dir {
                Some(dir) => {
                    let cat = load_oem(parsed, dir)?;
                    let candidates: Vec<String> = [
                        id.part_number.clone(),
                        id.software_version.clone(),
                    ]
                    .into_iter()
                    .flatten()
                    .collect();
                    let mut matched_files = cat.match_ecu_files(&candidates);
                    if let Some(file) = &matched_ecu_filename {
                        if !matched_files.contains(file) {
                            matched_files.push(file.clone());
                        }
                    }
                    let brand_vehicles = cat.brand_pack_vehicles(brand.id);
                    let matched_vehicles: Vec<&OemProject> = brand_vehicles
                        .iter()
                        .copied()
                        .filter(|p| {
                            p.ecu_files
                                .iter()
                                .any(|f| matched_files.contains(f))
                        })
                        .collect();
                    json::stringify(&Json::Object(vec![
                        ("source".into(), Json::String(cat.root.clone())),
                        ("cache_hit".into(), Json::Bool(cat.cache_hit)),
                        (
                            "brand_pack".into(),
                            Json::String(brand.id.to_string()),
                        ),
                        (
                            "vehicle_count".into(),
                            Json::Number(brand_vehicles.len() as f64),
                        ),
                        (
                            "vehicles".into(),
                            Json::Array(
                                brand_vehicles
                                    .iter()
                                    .map(|p| p.to_compact_json())
                                    .collect(),
                            ),
                        ),
                        (
                            "matched_ecu_files".into(),
                            Json::Array(
                                matched_files
                                    .iter()
                                    .map(|f| Json::String(f.clone()))
                                    .collect(),
                            ),
                        ),
                        (
                            "matched_vehicles".into(),
                            Json::Array(
                                matched_vehicles
                                    .iter()
                                    .map(|p| p.to_compact_json())
                                    .collect(),
                            ),
                        ),
                    ]))
                }
                None => "null".to_string(),
            };
            let responders: Vec<String> = id
                .responders
                .iter()
                .map(|e| {
                    format!(
                        "{{\"request_id\":\"0x{:03X}\",\"response_id\":\"0x{:03X}\"}}",
                        e.request_id, e.response_id
                    )
                })
                .collect();
            let stale_json = stale_warning_json(parsed);
            Ok(format!(
                "{{\"command\":\"identify\",\"requested_brand\":\"{}\",\"matched\":{},\"brand\":{},\"brand_display\":{},\"vin\":\"{}\",\"wmi\":\"{}\",\"vds\":\"{}\",\"model_year\":{},\"plant\":\"{}\",\"serial\":\"{}\",\"part_number\":{},\"software_version\":{},\"ecu_file\":{},\"ecu_dir_error\":{},\"responders\":[{}],\"oem\":{},\"stale_data_warning\":{}}}",
                esc(brand.id),
                matched,
                brand_id,
                brand_display,
                esc(&id.vin.vin),
                esc(&id.vin.wmi),
                esc(&id.vin.vds),
                id.vin.model_year,
                id.vin.plant,
                esc(&id.vin.serial),
                opt_str(&id.part_number),
                opt_str(&id.software_version),
                ecu_file_json,
                ecu_dir_error_json,
                responders.join(","),
                oem_json,
                stale_json
            ))
        }
        "health" => {
            if parsed.from_db {
                return health_from_db(parsed, args);
            }
            let brand = brand(args.get(1))?;
            let obdex_db = match &parsed.obdex {
                Some(p) => Some(load_obdex(p)?),
                None => None,
            };
            let dtc_tables = load_dtc_tables(parsed)?;
            let auto9_db = load_auto9(parsed)?;
            let use_dtc_sources = parsed.dtc_table.is_some() || auto9_db.is_some();
            let dtc_sources = openlaunch_core::health::DtcSources {
                obdex: obdex_db.as_ref(),
                auto9: auto9_db.as_ref(),
                tables: if use_dtc_sources {
                    Some(&dtc_tables)
                } else {
                    None
                },
            };
            let selection = openlaunch_core::health::ImportedSelection {
                overrides: imported_overrides(parsed),
                ecu_name: parsed.ecu_name.as_deref(),
                ecu_index: parsed.ecu_index_flag,
            };
            let loaded_imported = match &parsed.ecu_file {
                Some(path) => {
                    let input = std::fs::read_to_string(path)
                        .map_err(|e| Error::Io(format!("read {path}: {e}")))?;
                    Some(load_imported(&input)?)
                }
                None => None,
            };
            let mut transport = match &loaded_imported {
                Some(loaded) => match health_imported_ids(parsed, brand, loaded) {
                    Some(ids) => open_transport_with_ids(parsed, brand, ids)?,
                    None => open_transport(parsed, brand)?,
                },
                None => open_transport(parsed, brand)?,
            };
            let mut report = match &loaded_imported {
                Some(loaded) => {
                    let source = match loaded {
                        LoadedImported::Ddt4all(db) => {
                            openlaunch_core::health::ImportedSource::Ddt4all(db)
                        }
                        LoadedImported::Obdb(file) => {
                            openlaunch_core::health::ImportedSource::Obdb(file)
                        }
                        LoadedImported::Odx(db) => {
                            openlaunch_core::health::ImportedSource::Odx(db)
                        }
                    };
                    build_health_report_full_with_dtc_sources(
                        &mut transport,
                        brand,
                        parsed.mode,
                        Some(source),
                        selection,
                        dtc_sources,
                    )
                }
                None => build_health_report_full_with_dtc_sources(
                    &mut transport,
                    brand,
                    parsed.mode,
                    None,
                    selection,
                    dtc_sources,
                ),
            };
            if parsed.bus_auto {
                // Dual-bus scan: HS-CAN pack scan above, then switch the
                // STN adapter to MS-CAN (STP53), sweep and merge, restore.
                transport.set_can_bus(CanBus::MsCan)?;
                let extra = openlaunch_core::health::sweep_ms_modules_with_dtc_sources(
                    &mut transport,
                    parsed.mode,
                    brand.id,
                    &report.modules,
                    openlaunch_core::health::MS_CAN_SWEEP_RANGES,
                    dtc_sources,
                );
                let _ = transport.set_can_bus(CanBus::HighSpeed);
                report.modules.extend(extra);
                let uds_count: usize =
                    report.modules.iter().map(|m| m.dtcs.len()).sum();
                let offline = report.modules.iter().filter(|m| !m.online).count();
                let (stored, pending, permanent, mil, ready) = match &report.obd {
                    Some(o) => (
                        o.stored_dtcs.len(),
                        o.pending_dtcs.len(),
                        o.permanent_dtcs.len(),
                        o.monitor.mil_on,
                        o.monitor.readiness_complete(),
                    ),
                    None => (0, 0, 0, false, true),
                };
                report.overall = openlaunch_core::health::overall_rating(
                    uds_count,
                    stored,
                    pending,
                    permanent,
                    mil,
                    ready,
                    offline,
                );
            }
            if let Some(dir) = &parsed.oem_dir {
                let cat = load_oem(parsed, dir)?;
                report.oem = Some(cat.health_for_brand(brand.id));
            }
            let mut text = report.to_json_string();
            let stale_warning = stale_warning_for_parsed(parsed);
            if let Ok(Json::Object(mut obj)) = json::parse(&text) {
                if let Some(db) = open_unified_auto(parsed) {
                    if let Ok(summary) = db.vehicle_summary(brand.id) {
                        obj.push(("unified".into(), summary.to_json()));
                    }
                }
                obj.push((
                    "stale_data_warning".into(),
                    stale_warning
                        .map(Json::String)
                        .unwrap_or(Json::Null),
                ));
                text = json::stringify(&Json::Object(obj));
            }
            if let Some(html_path) = &parsed.html {
                std::fs::write(html_path, render_html_report(&report))
                    .map_err(|e| Error::Io(format!("write {html_path}: {e}")))?;
            }
            if let Some(path) = args.get(2) {
                std::fs::write(path, format!("{text}\n"))
                    .map_err(|e| Error::Io(format!("write {path}: {e}")))?;
            }
            Ok(text)
        }
        "raw" => {
            let brand = brand(args.get(1))?;
            let ecu = ecu_at(brand, args)?;
            let payload = parse_hex_bytes(args, 3, "payload")?;
            if parsed.mode.is_real() {
                match payload.first().copied() {
                    Some(0x2E) => {
                        return Err(Error::Blocked(
                            "raw 0x2E writes are blocked in real modes; use write-did (mandatory read-before-write backup guard + voltage/RPM preflight)"
                                .into(),
                        ))
                    }
                    Some(0x14) => {
                        return Err(Error::Blocked(
                            "raw 0x14 clear is blocked in real modes; use clear-dtc (mandatory pre-clear JSON backup)"
                                .into(),
                        ))
                    }
                    _ => {}
                }
            }
            let mut transport = open_transport(parsed, brand)?;
            let mut client = make_client(&mut transport, parsed);
            let (response_id, data) = client.request_with_id(ecu.request_id, &payload)?;
            Ok(format!(
                "{{\"command\":\"raw\",\"brand\":\"{}\",\"mode\":\"{}\",\"ecu\":\"{}\",\"request_id\":\"0x{:03X}\",\"tx\":\"{}\",\"response_id\":\"0x{:03X}\",\"response\":\"{}\"}}",
                esc(brand.id),
                parsed.mode.as_str(),
                esc(ecu.name),
                ecu.request_id,
                hex_spaced(&payload),
                response_id,
                hex_spaced(&data)
            ))
        }
        "obd-raw" => {
            let brand = brand(args.get(1))?;
            let payload = parse_hex_bytes(args, 2, "payload")?;
            if parsed.mode.is_real() && payload.first() == Some(&0x04) {
                return Err(Error::Blocked(
                    "obd-raw Mode 04 clear is blocked in real modes; use obd-clear-dtc (mandatory pre-clear JSON backup)"
                        .into(),
                ));
            }
            let mut transport = open_transport(parsed, brand)?;
            let mut obd = ObdClient::new(&mut transport, parsed.mode);
            let (response_id, data) = obd.raw_request(&payload)?;
            Ok(format!(
                "{{\"command\":\"obd-raw\",\"brand\":\"{}\",\"mode\":\"{}\",\"request_id\":\"0x{:03X}\",\"tx\":\"{}\",\"response_id\":\"0x{:03X}\",\"response\":\"{}\"}}",
                esc(brand.id),
                parsed.mode.as_str(),
                obd.request_id(),
                hex_spaced(&payload),
                response_id,
                hex_spaced(&data)
            ))
        }
        "functions" => {
            let brand = brand(args.get(1))?;
            let mut list: Vec<String> = functions::for_brand(brand.id)
                .into_iter()
                .map(|f| {
                    let (idx, ecu_name, request_id) =
                        match functions::resolve_ecu_index(brand, f.role) {
                            Some(i) => {
                                let e = &brand.ecus[i];
                                (
                                    i.to_string(),
                                    format!("\"{}\"", esc(e.name)),
                                    format!("\"0x{:03X}\"", e.request_id),
                                )
                            }
                            None => ("null".into(), "null".into(), "null".into()),
                        };
                    format!(
                        "{{\"id\":\"{}\",\"source\":\"builtin\",\"name\":\"{}\",\"description\":\"{}\",\"routine_id\":\"0x{:04X}\",\"ecu_role\":\"{}\",\"ecu_index\":{},\"ecu_name\":{},\"request_id\":{},\"requires_security\":{},\"notes\":\"{}\"}}",
                        esc(f.id),
                        esc(f.name),
                        esc(f.description),
                        f.routine_id,
                        f.role.as_str(),
                        idx,
                        ecu_name,
                        request_id,
                        f.requires_security,
                        esc(f.notes)
                    )
                })
                .collect();
            if let Some(path) = &parsed.ecu_file {
                let input = std::fs::read_to_string(path)
                    .map_err(|e| Error::Io(format!("read {path}: {e}")))?;
                if is_odx(&input) {
                    let db = openlaunch_core::odx::OdxDatabase::parse(&input)?;
                    for (s, rid) in db.routine_services() {
                        let sent = db
                            .request_by_id(&s.request_ref)
                            .map(|r| db.build_request_payload(r))
                            .unwrap_or_default();
                        let (b, t) = db.service_signals(s);
                        let category = if s.semantic.is_empty() {
                            "routine".to_string()
                        } else {
                            s.semantic.to_ascii_lowercase()
                        };
                        list.push(format!(
                            "{{\"id\":\"{}\",\"source\":\"odx\",\"name\":\"{}\",\"category\":\"{}\",\"routine_id\":{},\"sent_bytes\":\"{}\",\"received\":{},\"ecu_file\":\"{}\"}}",
                            esc(&s.short_name),
                            esc(&s.short_name),
                            esc(&category),
                            match rid {
                                Some(v) => format!("\"0x{v:04X}\""),
                                None => "null".to_string(),
                            },
                            hex_spaced(&sent),
                            b.len() + t.len(),
                            esc(path)
                        ));
                    }
                } else {
                    let db = load_ecu_db(&input)?;
                    for s in db.service_requests() {
                        list.push(format!(
                            "{{\"id\":\"{}\",\"source\":\"ddt4all\",\"name\":\"{}\",\"category\":\"{}\",\"routine_id\":{},\"sent_bytes\":\"{}\",\"received\":{},\"ecu_file\":\"{}\"}}",
                            esc(&s.request.name),
                            esc(&s.request.name),
                            s.category,
                            match s.routine_id {
                                Some(rid) => format!("\"0x{rid:04X}\""),
                                None => "null".to_string(),
                            },
                            hex_spaced(&s.request.sent_bytes),
                            s.request.received_items.len(),
                            esc(path)
                        ));
                    }
                }
            }
            Ok(format!(
                "{{\"command\":\"functions\",\"brand\":\"{}\",\"ecu_file\":{},\"count\":{},\"functions\":[{}]}}",
                esc(brand.id),
                match &parsed.ecu_file {
                    Some(p) => format!("\"{}\"", esc(p)),
                    None => "null".to_string(),
                },
                list.len(),
                list.join(",")
            ))
        }
        "function" => {
            let brand = brand(args.get(1))?;
            let id = args
                .get(2)
                .ok_or_else(|| Error::Protocol(format!("missing function_id\n{USAGE}")))?;
            let f = functions::by_id(id);
            if f.is_none() {
                // Unified catalog: fall back to an imported ddt4all
                // request of the same name from --ecu-file.
                if let Some(path) = &parsed.ecu_file {
                    reject_imported_exec_in_real_write(parsed, "function (imported --ecu-file runner)")?;
                    let input = std::fs::read_to_string(path)
                        .map_err(|e| Error::Io(format!("read {path}: {e}")))?;
                    if is_odx(&input) {
                        let db = openlaunch_core::odx::OdxDatabase::parse(&input)?;
                        let service = db
                            .services
                            .iter()
                            .find(|s| {
                                s.short_name.eq_ignore_ascii_case(id) || s.id == *id
                            })
                            .ok_or_else(|| {
                                Error::Protocol(format!(
                                    "unknown service function '{id}' (try: functions {})",
                                    brand.id
                                ))
                            })?;
                        let action = match args.get(3) {
                            Some(raw) => FunctionAction::parse(raw).ok_or_else(|| {
                                Error::Protocol(format!(
                                    "unknown function action '{raw}' (run|start|stop|status)"
                                ))
                            })?,
                            None => FunctionAction::Run,
                        };
                        let (_ecu_index, ecu) =
                            select_imported_ecu(brand, args.get(4).map(String::as_str), parsed)?;
                        let service_action =
                            openlaunch_core::ddt4all_ecu::ServiceAction::from(action);
                        let category = if service.semantic.is_empty() {
                            "service".to_string()
                        } else {
                            service.semantic.to_ascii_lowercase()
                        };
                        let ids = imported_ids::resolve_odx(
                            &db,
                            ecu.request_id,
                            &imported_overrides(parsed),
                        );
                        let mut transport = open_transport_with_ids(parsed, brand, ids)?;
                        let mut client = make_client(&mut transport, parsed);
                        apply_resolved_ids(&mut client, ids);
                        let run = db.run_service(
                            &mut client,
                            service,
                            ids.request_id,
                            service_action,
                        )?;
                        let items_json: Vec<String> = run
                            .readings
                            .iter()
                            .map(|item| {
                                format!(
                                    "{{\"name\":\"{}\",\"raw_value\":{},\"text\":\"{}\"}}",
                                    esc(&item.name),
                                    item.raw_value,
                                    esc(&item.text)
                                )
                            })
                            .collect();
                        return Ok(format!(
                            "{{\"command\":\"function\",\"source\":\"odx\",\"brand\":\"{}\",\"mode\":\"{}\",\"id\":\"{}\",\"name\":\"{}\",\"category\":\"{}\",\"routine_id\":{},\"ecu_index\":{},\"ecu_name\":\"{}\",\"request_id\":\"0x{:03X}\",\"response_id\":{},\"action\":\"{}\",\"status\":{},\"response\":\"{}\",\"items\":[{}]}}",
                            esc(brand.id),
                            parsed.mode.as_str(),
                            esc(&run.service_name),
                            esc(&run.service_name),
                            esc(&category),
                            match run.routine_id {
                                Some(rid) => format!("\"0x{rid:04X}\""),
                                None => "null".to_string(),
                            },
                            _ecu_index,
                            esc(ecu.name),
                            ids.request_id,
                            opt_hex_json(ids.response_id),
                            service_action.as_str(),
                            run.status,
                            hex_spaced(&run.response),
                            items_json.join(",")
                        ));
                    }
                    let db = load_ecu_db(&input)?;
                    if let Some(request) = db.request_by_name(id) {
                        let action = match args.get(3) {
                            Some(raw) => FunctionAction::parse(raw).ok_or_else(|| {
                                Error::Protocol(format!(
                                    "unknown function action '{raw}' (run|start|stop|status)"
                                ))
                            })?,
                            None => FunctionAction::Run,
                        };
                        let (_ecu_index, ecu) =
                            select_imported_ecu(brand, args.get(4).map(String::as_str), parsed)?;
                        let service_action =
                            openlaunch_core::ddt4all_ecu::ServiceAction::from(action);
                        let category = db
                            .service_requests()
                            .iter()
                            .find(|s| s.request.name == request.name)
                            .map(|s| s.category)
                            .unwrap_or("request");
                        let ids = imported_ids::resolve_ddt4all(
                            &db.meta,
                            ecu.request_id,
                            &imported_overrides(parsed),
                        );
                        let mut transport = open_transport_with_ids(parsed, brand, ids)?;
                        let mut client = make_client(&mut transport, parsed);
                        apply_resolved_ids(&mut client, ids);
                        let run = openlaunch_core::ddt4all_ecu::run_service_request(
                            &mut client,
                            &db,
                            request,
                            ids.request_id,
                            service_action,
                        )?;
                        let items_json: Vec<String> = run
                            .items
                            .iter()
                            .map(|item| {
                                format!(
                                    "{{\"name\":\"{}\",\"raw_value\":{},\"text\":\"{}\"}}",
                                    esc(&item.name),
                                    match item.raw_value {
                                        Some(v) => v.to_string(),
                                        None => "null".to_string(),
                                    },
                                    esc(&item.text)
                                )
                            })
                            .collect();
                        return Ok(format!(
                            "{{\"command\":\"function\",\"source\":\"ddt4all\",\"brand\":\"{}\",\"mode\":\"{}\",\"id\":\"{}\",\"name\":\"{}\",\"category\":\"{}\",\"routine_id\":{},\"ecu_index\":{},\"ecu_name\":\"{}\",\"request_id\":\"0x{:03X}\",\"response_id\":{},\"action\":\"{}\",\"status\":{},\"response\":\"{}\",\"items\":[{}]}}",
                            esc(brand.id),
                            parsed.mode.as_str(),
                            esc(&run.request_name),
                            esc(&run.request_name),
                            category,
                            match run.routine_id {
                                Some(rid) => format!("\"0x{rid:04X}\""),
                                None => "null".to_string(),
                            },
                            _ecu_index,
                            esc(ecu.name),
                            ids.request_id,
                            opt_hex_json(ids.response_id),
                            service_action.as_str(),
                            run.status,
                            hex_spaced(&run.response),
                            items_json.join(",")
                        ));
                    }
                }
                return Err(Error::Protocol(format!(
                    "unknown service function '{id}' (try: functions {})",
                    brand.id
                )));
            }
            let f = f.unwrap();
            if !f.brands.iter().any(|b| b.eq_ignore_ascii_case(brand.id)) {
                return Err(Error::Protocol(format!(
                    "function '{}' is not offered for brand '{}' (try: functions {})",
                    f.id, brand.id, brand.id
                )));
            }
            let action = match args.get(3) {
                Some(raw) => FunctionAction::parse(raw).ok_or_else(|| {
                    Error::Protocol(format!(
                        "unknown function action '{raw}' (run|start|stop|status)"
                    ))
                })?,
                None => FunctionAction::Run,
            };
            let ecu_override = match args.get(4) {
                Some(raw) => Some(raw.parse::<usize>().map_err(|_| {
                    Error::Protocol(format!("bad ecu_index '{raw}'"))
                })?),
                None => None,
            };
            let mut transport = open_transport(parsed, brand)?;
            let mut client = make_client(&mut transport, parsed);
            let run =
                functions::run_function(&mut client, brand, f, action, ecu_override)?;
            let stages: Vec<String> = run
                .stages
                .iter()
                .map(|s| {
                    format!(
                        "{{\"action\":\"{}\",\"status\":{},\"status_name\":\"{}\",\"record\":\"{}\"}}",
                        s.action,
                        s.status,
                        routine_status_name(s.status),
                        hex_spaced(&s.record)
                    )
                })
                .collect();
            Ok(format!(
                "{{\"command\":\"function\",\"brand\":\"{}\",\"mode\":\"{}\",\"id\":\"{}\",\"name\":\"{}\",\"description\":\"{}\",\"routine_id\":\"0x{:04X}\",\"ecu_index\":{},\"ecu_name\":\"{}\",\"action\":\"{}\",\"status\":{},\"status_name\":\"{}\",\"record\":\"{}\",\"stages\":[{}],\"requires_security\":{},\"notes\":\"{}\"}}",
                esc(brand.id),
                parsed.mode.as_str(),
                esc(run.function_id),
                esc(run.function_name),
                esc(f.description),
                run.routine_id,
                run.ecu_index,
                esc(run.ecu_name),
                run.action.as_str(),
                run.status,
                routine_status_name(run.status),
                hex_spaced(&run.record),
                stages.join(","),
                f.requires_security,
                esc(f.notes)
            ))
        }
        "actuators" => {
            let brand = brand(args.get(1))?;
            let list: Vec<String> = actuation::for_brand(brand)
                .into_iter()
                .map(|a| {
                    let (idx, ecu_name, request_id) =
                        match functions::resolve_ecu_index(brand, a.role) {
                            Some(i) => {
                                let e = &brand.ecus[i];
                                (
                                    i.to_string(),
                                    format!("\"{}\"", esc(e.name)),
                                    format!("\"0x{:03X}\"", e.request_id),
                                )
                            }
                            None => ("null".into(), "null".into(), "null".into()),
                        };
                    format!(
                        "{{\"id\":\"{}\",\"name\":\"{}\",\"description\":\"{}\",\"did\":\"0x{:04X}\",\"kind\":\"{}\",\"ecu_role\":\"{}\",\"ecu_index\":{},\"ecu_name\":{},\"request_id\":{},\"notes\":\"{}\"}}",
                        esc(a.id),
                        esc(a.name),
                        esc(a.description),
                        a.did,
                        a.kind.as_str(),
                        a.role.as_str(),
                        idx,
                        ecu_name,
                        request_id,
                        esc(a.notes)
                    )
                })
                .collect();
            Ok(format!(
                "{{\"command\":\"actuators\",\"brand\":\"{}\",\"count\":{},\"actuators\":[{}]}}",
                esc(brand.id),
                list.len(),
                list.join(",")
            ))
        }
        "actuate" => {
            let brand = brand(args.get(1))?;
            let id = args
                .get(2)
                .ok_or_else(|| Error::Protocol(format!("missing actuator_id\n{USAGE}")))?;
            let a = actuation::by_id(id).ok_or_else(|| {
                Error::Protocol(format!(
                    "unknown actuator '{id}' (try: actuators {})",
                    brand.id
                ))
            })?;
            let command = args
                .get(3)
                .ok_or_else(|| Error::Protocol(format!("missing actuator value\n{USAGE}")))?;
            let ecu_override = match args.get(4) {
                Some(raw) => Some(raw.parse::<usize>().map_err(|_| {
                    Error::Protocol(format!("bad ecu_index '{raw}'"))
                })?),
                None => None,
            };
            let mut transport = open_transport(parsed, brand)?;
            let mut client = make_client(&mut transport, parsed);
            let run = run_actuation(&mut client, brand, a, command, ecu_override)?;
            Ok(format!(
                "{{\"command\":\"actuate\",\"brand\":\"{}\",\"mode\":\"{}\",\"id\":\"{}\",\"name\":\"{}\",\"did\":\"0x{:04X}\",\"ecu_index\":{},\"ecu_name\":\"{}\",\"requested\":\"{}\",\"control\":\"0x{:02X}\",\"state\":\"{}\",\"record\":\"{}\",\"notes\":\"{}\"}}",
                esc(brand.id),
                parsed.mode.as_str(),
                esc(run.actuator_id),
                esc(run.actuator_name),
                run.did,
                run.ecu_index,
                esc(run.ecu_name),
                esc(&run.command),
                run.control,
                hex_spaced(&run.state),
                hex_spaced(&run.record),
                esc(a.notes)
            ))
        }
        "io-control" => {
            let brand = brand(args.get(1))?;
            let ecu = ecu_at(brand, args)?;
            let did = parse_hex_u16(args, 3, "did")?;
            let action = args
                .get(4)
                .ok_or_else(|| Error::Protocol(format!("missing io action\n{USAGE}")))?;
            let (action_name, control) = match action.to_ascii_lowercase().as_str() {
                "return" | "return-control" => ("return", 0x00u8),
                "reset" | "reset-default" => ("reset", 0x01),
                "freeze" => ("freeze", 0x02),
                "adjust" | "set" => ("adjust", 0x03),
                other => {
                    return Err(Error::Protocol(format!(
                        "unknown io action '{other}' (return|reset|freeze|adjust)"
                    )))
                }
            };
            let state = if control == 0x03 {
                parse_hex_bytes(args, 5, "state")?
            } else {
                if args.get(5).is_some() {
                    return Err(Error::Protocol(
                        "state bytes are only valid with the 'adjust' action".into(),
                    ));
                }
                Vec::new()
            };
            let mut transport = open_transport(parsed, brand)?;
            let mut client = make_client(&mut transport, parsed);
            if matches!(parsed.mode, SafetyMode::Simulation | SafetyMode::RealWrite) {
                client.diagnostic_session_control(ecu.request_id, SESSION_EXTENDED)?;
                client.security_access_auto(ecu.request_id, 0x01)?;
            }
            let record = client.input_output_control(ecu.request_id, did, control, &state)?;
            Ok(format!(
                "{{\"command\":\"io-control\",\"brand\":\"{}\",\"mode\":\"{}\",\"ecu\":\"{}\",\"did\":\"0x{:04X}\",\"did_name\":{},\"action\":\"{}\",\"control\":\"0x{:02X}\",\"state\":\"{}\",\"record\":\"{}\"}}",
                esc(brand.id),
                parsed.mode.as_str(),
                esc(ecu.name),
                did,
                opt_str_json(openlaunch_core::sim::io_control_meta(did).map(|(n, _)| n)),
                action_name,
                control,
                hex_spaced(&state),
                hex_spaced(&record)
            ))
        }
        "ecu-reset" => {
            let brand = brand(args.get(1))?;
            let ecu = ecu_at(brand, args)?;
            let (name, code) = match args.get(3).map(|s| s.to_ascii_lowercase()) {
                None => ("hard".to_string(), 0x01u8),
                Some(raw) => match raw.as_str() {
                    "hard" | "hard-reset" | "1" => ("hard".to_string(), 0x01),
                    "key-off-on" | "keyoffon" | "key-off-on-reset" | "2" => {
                        ("key-off-on".to_string(), 0x02)
                    }
                    "soft" | "soft-reset" | "3" => ("soft".to_string(), 0x03),
                    other => {
                        return Err(Error::Protocol(format!(
                            "unknown reset type '{other}' (hard|key-off-on|soft)"
                        )))
                    }
                },
            };
            let mut transport = open_transport(parsed, brand)?;
            let mut client = make_client(&mut transport, parsed);
            client.ecu_reset(ecu.request_id, code)?;
            Ok(format!(
                "{{\"command\":\"ecu-reset\",\"brand\":\"{}\",\"mode\":\"{}\",\"ecu\":\"{}\",\"reset_type\":\"{}\",\"reset_code\":\"0x{:02X}\",\"reset\":true}}",
                esc(brand.id),
                parsed.mode.as_str(),
                esc(ecu.name),
                name,
                code
            ))
        }
        "control-dtc" => {
            let brand = brand(args.get(1))?;
            let ecu = ecu_at(brand, args)?;
            let raw = args
                .get(3)
                .ok_or_else(|| Error::Protocol(format!("missing on|off\n{USAGE}")))?;
            let (name, setting) = match raw.to_ascii_lowercase().as_str() {
                "on" | "enable" | "1" => ("on", 0x01u8),
                "off" | "disable" | "2" => ("off", 0x02),
                other => {
                    return Err(Error::Protocol(format!(
                        "unknown DTC setting '{other}' (on|off)"
                    )))
                }
            };
            let mut transport = open_transport(parsed, brand)?;
            let mut client = make_client(&mut transport, parsed);
            if matches!(parsed.mode, SafetyMode::Simulation | SafetyMode::RealWrite) {
                client.diagnostic_session_control(ecu.request_id, SESSION_EXTENDED)?;
            }
            client.control_dtc_setting(ecu.request_id, setting)?;
            Ok(format!(
                "{{\"command\":\"control-dtc\",\"brand\":\"{}\",\"mode\":\"{}\",\"ecu\":\"{}\",\"setting\":\"{}\",\"setting_code\":\"0x{:02X}\"}}",
                esc(brand.id),
                parsed.mode.as_str(),
                esc(ecu.name),
                name,
                setting
            ))
        }
        "dtc-code" => {
            let raw = args
                .get(1)
                .ok_or_else(|| Error::Protocol(format!("missing DTC code\n{USAGE}")))?;
            let code = raw.trim().to_ascii_uppercase();
            let auto9_db = load_auto9(parsed)?;
            let auto9_matches: Vec<(&str, &str)> = auto9_db
                .as_ref()
                .map(|db| db.find_code(&code))
                .unwrap_or_default();
            let builtin_known = describe(&code).is_some() || describe_tr(&code).is_some();
            let unified_rows = open_unified_auto(parsed)
                .and_then(|db| db.lookup_dtc(&code, None).ok())
                .unwrap_or_default();
            let unified_best = unified_rows.first();
            let (source, description, description_tr) = if builtin_known {
                (
                    "builtin".to_string(),
                    describe_or_generic(&code).to_string(),
                    describe_or_generic_tr(&code).to_string(),
                )
            } else if let Some((mfr, desc)) = auto9_matches.first() {
                (
                    format!("auto9:{mfr}"),
                    desc.to_string(),
                    describe_tr_enriched(&code, None),
                )
            } else if let Some(row) = unified_best {
                let desc = row
                    .description
                    .clone()
                    .or_else(|| row.title.clone())
                    .or_else(|| row.title_tr.clone())
                    .unwrap_or_else(|| describe_or_generic(&code).to_string());
                let desc_tr = row
                    .description_tr
                    .clone()
                    .or_else(|| row.title_tr.clone())
                    .unwrap_or_else(|| describe_or_generic_tr(&code).to_string());
                (format!("unified:{}", row.brand), desc, desc_tr)
            } else {
                (
                    "generic".to_string(),
                    describe_or_generic(&code).to_string(),
                    describe_or_generic_tr(&code).to_string(),
                )
            };
            let known = builtin_known || !auto9_matches.is_empty() || unified_best.is_some();
            let matches_json: Vec<String> = auto9_matches
                .iter()
                .map(|(mfr, desc)| {
                    format!(
                        "{{\"manufacturer\":\"{}\",\"description\":\"{}\"}}",
                        esc(mfr),
                        esc(desc)
                    )
                })
                .collect();
            let unified_json = if unified_rows.is_empty() {
                "null".to_string()
            } else {
                json::stringify(&Json::Object(vec![
                    (
                        "best".into(),
                        unified_rows[0].to_json(),
                    ),
                    (
                        "matches".into(),
                        Json::Array(unified_rows.iter().map(|r| r.to_json()).collect()),
                    ),
                    ("vehicle_verified".into(), Json::Bool(false)),
                ]))
            };
            let stale_json = stale_warning_json(parsed);
            Ok(format!(
                "{{\"command\":\"dtc-code\",\"code\":\"{}\",\"known\":{},\"description\":\"{}\",\"description_tr\":\"{}\",\"dtc_source\":\"{}\",\"auto9_matches\":[{}],\"unified\":{},\"stale_data_warning\":{},\"vehicle_verified\":false}}",
                esc(&code),
                known,
                esc(&description),
                esc(&description_tr),
                esc(&source),
                matches_json.join(","),
                unified_json,
                stale_json
            ))
        }
        "dtc-info" => {
            let brand = brand(args.get(1))?;
            let ecu = ecu_at(brand, args)?;
            let mask = match args.get(3) {
                Some(raw) => u8::from_str_radix(strip_hex(raw), 16).map_err(|_| {
                    Error::Protocol(format!("bad status mask '{raw}' (hex byte, e.g. FF)"))
                })?,
                None => 0xFF,
            };
            let mut transport = open_transport(parsed, brand)?;
            let mut client = make_client(&mut transport, parsed);
            let count = client.dtc_count(ecu.request_id, mask)?;
            let supported = client.read_supported_dtcs(ecu.request_id)?;
            let obdex_db = match &parsed.obdex {
                Some(p) => Some(load_obdex(p)?),
                None => None,
            };
            let tables = load_dtc_tables(parsed)?;
            let auto9_db = load_auto9(parsed)?;
            let list: Vec<String> = supported
                .iter()
                .map(|d| {
                    let res = openlaunch_core::dtc_resolver::resolve_with_auto9(
                        brand.id,
                        &d.code,
                        &tables,
                        obdex_db.as_ref(),
                        auto9_db.as_ref(),
                    );
                    format!(
                        "{{\"code\":\"{}\",\"description\":\"{}\",\"description_tr\":\"{}\",\"dtc_tier\":{},\"dtc_source\":\"{}\",\"status\":\"0x{:02X}\",\"failure_type\":\"0x{:02X}\",\"failure_type_name\":\"{}\",\"failure_type_name_tr\":\"{}\"}}",
                        esc(&d.code),
                        esc(&res.description),
                        esc(&res.description_tr),
                        res.tier,
                        esc(&res.source),
                        d.status,
                        d.failure_type,
                        esc(failure_type_name(d.failure_type)),
                        esc(failure_type_name_tr(d.failure_type))
                    )
                })
                .collect();
            Ok(format!(
                "{{\"command\":\"dtc-info\",\"brand\":\"{}\",\"mode\":\"{}\",\"ecu\":\"{}\",\"status_mask\":\"0x{:02X}\",\"dtc_count\":{},\"availability_mask\":\"0x{:02X}\",\"format\":\"0x{:02X}\",\"supported\":[{}]}}",
                esc(brand.id),
                parsed.mode.as_str(),
                esc(ecu.name),
                mask,
                count.count,
                count.availability_mask,
                count.format,
                list.join(",")
            ))
        }
        "dtc-detail" => {
            let brand = brand(args.get(1))?;
            let ecu = ecu_at(brand, args)?;
            let raw_code = args
                .get(3)
                .ok_or_else(|| Error::Protocol(format!("missing DTC code\n{USAGE}")))?;
            let code = raw_code.to_ascii_uppercase();
            let mut transport = open_transport(parsed, brand)?;
            let mut client = make_client(&mut transport, parsed);
            let snapshot = client.read_dtc_snapshot(ecu.request_id, &code, 0x01)?;
            let ext = client.read_dtc_extended_data(ecu.request_id, &code, 0x01)?;
            let entries_json = match snapshot_entries(&snapshot.data) {
                Some(entries) => {
                    let items: Vec<String> = entries
                        .iter()
                        .map(|(did, bytes)| {
                            let pid = (*did & 0xFF) as u8;
                            match decode_pid(pid, bytes) {
                                Ok(r) => {
                                    let value = match r.value {
                                        Some(v) if v.is_finite() => format!("{v}"),
                                        _ => "null".into(),
                                    };
                                    format!(
                                        "{{\"did\":\"0x{:04X}\",\"pid\":\"0x{:02X}\",\"name\":\"{}\",\"value\":{},\"unit\":\"{}\",\"text\":\"{}\",\"raw\":\"{}\"}}",
                                        did,
                                        pid,
                                        esc(r.name),
                                        value,
                                        esc(r.unit),
                                        esc(&r.text),
                                        hex(bytes)
                                    )
                                }
                                Err(_) => format!(
                                    "{{\"did\":\"0x{:04X}\",\"raw\":\"{}\"}}",
                                    did,
                                    hex(bytes)
                                ),
                            }
                        })
                        .collect();
                    format!("[{}]", items.join(","))
                }
                None => "null".to_string(),
            };
            let (occ, aging, odo, battery_mv) = if ext.data.len() >= 8 {
                (
                    Some(ext.data[0]),
                    Some(ext.data[1]),
                    Some(u32::from_be_bytes([
                        ext.data[2], ext.data[3], ext.data[4], ext.data[5],
                    ])),
                    Some(u16::from_be_bytes([ext.data[6], ext.data[7]])),
                )
            } else {
                (None, None, None, None)
            };
            let opt_u32 = |v: Option<u32>| match v {
                Some(n) => n.to_string(),
                None => "null".into(),
            };
            let opt_u16 = |v: Option<u16>| match v {
                Some(n) => n.to_string(),
                None => "null".into(),
            };
            Ok(format!(
                "{{\"command\":\"dtc-detail\",\"brand\":\"{}\",\"mode\":\"{}\",\"ecu\":\"{}\",\"code\":\"{}\",\"description\":\"{}\",\"status\":\"0x{:02X}\",\"failure_type\":\"0x{:02X}\",\"failure_type_name\":\"{}\",\"snapshot\":{{\"record\":{},\"entries\":{},\"raw\":\"{}\"}},\"extended\":{{\"record\":{},\"raw\":\"{}\",\"occurrence_counter\":{},\"aging_counter\":{},\"odometer_km\":{},\"battery_mv\":{}}}}}",
                esc(brand.id),
                parsed.mode.as_str(),
                esc(ecu.name),
                esc(&snapshot.code),
                esc(describe_or_generic(&snapshot.code)),
                snapshot.status,
                snapshot.failure_type,
                esc(failure_type_name(snapshot.failure_type)),
                snapshot.record,
                entries_json,
                hex(&snapshot.data),
                ext.record,
                hex(&ext.data),
                opt_u32(occ.map(|v| v as u32)),
                opt_u32(aging.map(|v| v as u32)),
                opt_u32(odo),
                opt_u16(battery_mv)
            ))
        }
        "scan" => {
            if parsed.from_db {
                return scan_from_db(parsed, args);
            }
            let brand = brand(args.get(1))?;
            let mut transport = open_transport(parsed, brand)?;
            let mut client = make_client(&mut transport, parsed);
            let found = autoscan(&mut client, brand)?;
            let ecus: Vec<String> = found
                .iter()
                .map(|f| {
                    format!(
                        "{{\"name\":\"{}\",\"request_id\":\"0x{:03X}\",\"response_id\":\"0x{:03X}\",\"vin\":\"{}\"}}",
                        esc(f.name),
                        f.request_id,
                        f.response_id,
                        esc(&f.vin)
                    )
                })
                .collect();
            Ok(format!(
                "{{\"command\":\"scan\",\"brand\":\"{}\",\"mode\":\"{}\",\"ecus\":[{}]}}",
                esc(brand.id),
                parsed.mode.as_str(),
                ecus.join(",")
            ))
        }
        "sweep" => {
            let brand = brand(args.get(1))?;
            let mut transport = open_transport(parsed, brand)?;
            let mut client = make_client(&mut transport, parsed);
            let found = sweep(&mut client, STANDARD_SWEEP_RANGES)?;
            let ecus: Vec<String> = found
                .iter()
                .map(|e| {
                    let name = brand
                        .ecus
                        .iter()
                        .find(|p| p.request_id == e.request_id)
                        .map(|p| p.name)
                        .unwrap_or("Unknown");
                    format!(
                        "{{\"name\":\"{}\",\"request_id\":\"0x{:03X}\",\"response_id\":\"0x{:03X}\"}}",
                        esc(name),
                        e.request_id,
                        e.response_id
                    )
                })
                .collect();
            Ok(format!(
                "{{\"command\":\"sweep\",\"brand\":\"{}\",\"mode\":\"{}\",\"ecus\":[{}]}}",
                esc(brand.id),
                parsed.mode.as_str(),
                ecus.join(",")
            ))
        }
        "session" => {
            let brand = brand(args.get(1))?;
            let ecu = ecu_at(brand, args)?;
            let session = parse_hex_u8(args, 3, "session")?;
            let mut transport = open_transport(parsed, brand)?;
            let mut client = make_client(&mut transport, parsed);
            client.diagnostic_session_control(ecu.request_id, session)?;
            Ok(format!(
                "{{\"command\":\"session\",\"brand\":\"{}\",\"ecu\":\"{}\",\"session\":\"0x{:02X}\",\"ok\":true}}",
                esc(brand.id),
                esc(ecu.name),
                session
            ))
        }
        "read-vin" => {
            let brand = brand(args.get(1))?;
            let ecu = ecu_at(brand, args)?;
            let mut transport = open_transport(parsed, brand)?;
            let mut client = make_client(&mut transport, parsed);
            let vin = client.read_vin(ecu.request_id)?;
            Ok(format!(
                "{{\"command\":\"read-vin\",\"brand\":\"{}\",\"ecu\":\"{}\",\"vin\":\"{}\"}}",
                esc(brand.id),
                esc(ecu.name),
                esc(&vin)
            ))
        }
        "read-did" => {
            let brand = brand(args.get(1))?;
            let ecu = ecu_at(brand, args)?;
            let did = parse_hex_u16(args, 3, "did")?;
            let mut transport = open_transport(parsed, brand)?;
            let mut client = make_client(&mut transport, parsed);
            let data = client.read_did(ecu.request_id, did)?;
            Ok(format!(
                "{{\"command\":\"read-did\",\"brand\":\"{}\",\"ecu\":\"{}\",\"did\":\"0x{:04X}\",\"data\":\"{}\"}}",
                esc(brand.id),
                esc(ecu.name),
                did,
                hex(&data)
            ))
        }
        "write-did" => {
            let brand = brand(args.get(1))?;
            let ecu = ecu_at(brand, args)?;
            let ecu_index: u32 = args
                .get(2)
                .and_then(|s| s.parse::<u32>().ok())
                .ok_or_else(|| Error::Protocol("bad ecu_index".to_string()))?;
            let did = parse_hex_u16(args, 3, "did")?;
            let data = parse_hex_bytes(args, 4, "data")?;
            if !parsed.mode.allows(0x2E) {
                return Err(Error::Blocked(format!(
                    "write-did is blocked in {} mode (real writes require --allow-write, backup guard and battery/KOEO preflight)",
                    parsed.mode.as_str()
                )));
            }
            let mut transport = open_transport(parsed, brand)?;
            let mut client = make_client(&mut transport, parsed);
            let preflight = if parsed.mode == SafetyMode::RealWrite {
                Some(client.enforce_write_preflight()?.to_json())
            } else {
                None
            };
            client.diagnostic_session_control(ecu.request_id, SESSION_EXTENDED)?;
            client.security_access_auto(ecu.request_id, 0x01)?;
            let backup_vin = if parsed.mode.is_real() {
                match client.read_vin(ecu.request_id) {
                    Ok(vin) => vin,
                    Err(_) => match brand.ecus.first() {
                        Some(first) => client.read_vin(first.request_id).unwrap_or_default(),
                        None => String::new(),
                    },
                }
            } else {
                brand.vin.to_string()
            };
            let meta = BackupMeta::new(brand.id, ecu.name, ecu_index, backup_vin);
            let record = backup_guard::backup_write_did(
                &mut client,
                ecu.request_id,
                did,
                &data,
                std::path::Path::new(&parsed.backup_dir),
                meta,
            )?;
            let readback = record.new_bytes()?;
            let backup_path = record
                .backup_path
                .as_ref()
                .map(|p| p.display().to_string())
                .unwrap_or_default();
            Ok(json::stringify(&Json::Object(vec![
                ("command".into(), Json::String("write-did".into())),
                ("mode".into(), Json::String(parsed.mode.as_str().into())),
                ("brand".into(), Json::String(brand.id.into())),
                ("ecu".into(), Json::String(ecu.name.into())),
                ("did".into(), Json::String(format!("0x{did:04X}"))),
                ("written".into(), Json::String(hex(&data))),
                ("readback".into(), Json::String(hex(&readback))),
                ("backup".into(), Json::String(backup_path)),
                ("preflight".into(), preflight.unwrap_or(Json::Null)),
                ("vehicle_verified".into(), Json::Bool(false)),
            ])))
        }
        "routine" => {
            let brand = brand(args.get(1))?;
            let ecu = ecu_at(brand, args)?;
            let action = args
                .get(3)
                .ok_or_else(|| Error::Protocol(format!("missing routine action\n{USAGE}")))?;
            let rid = parse_hex_u16(args, 4, "routine_id")?;
            let mut transport = open_transport(parsed, brand)?;
            let mut client = make_client(&mut transport, parsed);
            if matches!(parsed.mode, SafetyMode::Simulation | SafetyMode::RealWrite) {
                client.diagnostic_session_control(ecu.request_id, SESSION_EXTENDED)?;
                client.security_access_auto(ecu.request_id, 0x01)?;
            }
            let record = match action.as_str() {
                "start" => client.start_routine(ecu.request_id, rid)?,
                "stop" => client.stop_routine(ecu.request_id, rid)?,
                "results" => client.routine_results(ecu.request_id, rid)?,
                other => {
                    return Err(Error::Protocol(format!(
                        "unknown routine action '{other}' (start|stop|results)"
                    )))
                }
            };
            let status = record.first().copied().unwrap_or(0);
            Ok(format!(
                "{{\"command\":\"routine\",\"brand\":\"{}\",\"ecu\":\"{}\",\"action\":\"{}\",\"routine_id\":\"0x{:04X}\",\"routine_name\":\"{}\",\"status\":\"0x{:02X}\"}}",
                esc(brand.id),
                esc(ecu.name),
                esc(action),
                rid,
                esc(routine_name(rid).unwrap_or("unknown")),
                status
            ))
        }
        "read-dtc" => {
            let brand = brand(args.get(1))?;
            let ecu = ecu_at(brand, args)?;
            let mut transport = open_transport(parsed, brand)?;
            let mut client = make_client(&mut transport, parsed);
            let records = client.read_dtc_records(ecu.request_id)?;
            let list: Vec<String> = records
                .iter()
                .map(|d| format!("\"{}\"", esc(&d.code)))
                .collect();
            let obdex_db = match &parsed.obdex {
                Some(p) => Some(load_obdex(p)?),
                None => None,
            };
            let tables = load_dtc_tables(parsed)?;
            let auto9_db = load_auto9(parsed)?;
            let details: Vec<String> = records
                .iter()
                .map(|d| {
                    let res = openlaunch_core::dtc_resolver::resolve_with_auto9(
                        brand.id,
                        &d.code,
                        &tables,
                        obdex_db.as_ref(),
                        auto9_db.as_ref(),
                    );
                    let mut s = format!(
                        "{{\"code\":\"{}\",\"description\":\"{}\",\"description_tr\":\"{}\",\"dtc_tier\":{},\"dtc_source\":\"{}\",\"failure_type\":\"0x{:02X}\",\"failure_type_name\":\"{}\",\"failure_type_name_tr\":\"{}\",\"status\":\"0x{:02X}\"}}",
                        esc(&d.code),
                        esc(&res.description),
                        esc(&res.description_tr),
                        res.tier,
                        esc(&res.source),
                        d.failure_type,
                        esc(failure_type_name(d.failure_type)),
                        esc(failure_type_name_tr(d.failure_type)),
                        d.status
                    );
                    if let Some(entry) = obdex_db
                        .as_ref()
                        .and_then(|obdb| obdb.lookup(&d.code))
                    {
                        s.pop();
                        s.push_str(&format!(
                            ",\"obdex\":{}}}",
                            obdex_entry_json(entry)
                        ));
                    }
                    s
                })
                .collect();
            Ok(format!(
                "{{\"command\":\"read-dtc\",\"brand\":\"{}\",\"ecu\":\"{}\",\"dtcs\":[{}],\"details\":[{}]}}",
                esc(brand.id),
                esc(ecu.name),
                list.join(","),
                details.join(",")
            ))
        }
        "clear-dtc" => {
            let brand = brand(args.get(1))?;
            let ecu = ecu_at(brand, args)?;
            if !parsed.mode.allows(0x14) {
                return Err(Error::Blocked(format!(
                    "clear-dtc is blocked in {} mode (real clearing requires --allow-clear-dtc or --allow-write with a pre-clear JSON backup)",
                    parsed.mode.as_str()
                )));
            }
            let ecu_index = args.get(2).and_then(|s| s.parse::<u32>().ok());
            let mut transport = open_transport(parsed, brand)?;
            let mut client = make_client(&mut transport, parsed);
            let mut backup_path: Option<String> = None;
            let mut backed_up = 0usize;
            if parsed.mode.is_real() {
                let records = client.read_dtc_records(ecu.request_id)?;
                let entries: Vec<DtcClearEntry> = records
                    .iter()
                    .map(|d| {
                        DtcClearEntry::new(
                            &d.code,
                            format!("0x{:02X}", d.status),
                            format!("failure_type=0x{:02X}", d.failure_type),
                        )
                    })
                    .collect();
                let vin = client.read_vin(ecu.request_id).unwrap_or_default();
                backed_up = entries.len();
                let (path, _) = write_clear_backup(
                    std::path::Path::new(&parsed.backup_dir),
                    brand.id,
                    ecu.name,
                    ecu_index,
                    "uds",
                    &vin,
                    entries,
                )?;
                backup_path = Some(path.display().to_string());
            }
            client.clear_dtcs(ecu.request_id)?;
            Ok(json::stringify(&Json::Object(vec![
                ("command".into(), Json::String("clear-dtc".into())),
                ("brand".into(), Json::String(brand.id.into())),
                ("ecu".into(), Json::String(ecu.name.into())),
                ("mode".into(), Json::String(parsed.mode.as_str().into())),
                ("cleared".into(), Json::Bool(true)),
                (
                    "backup".into(),
                    backup_path.map(Json::String).unwrap_or(Json::Null),
                ),
                (
                    "dtcs_backed_up".into(),
                    Json::Number(backed_up as f64),
                ),
            ])))
        }
        "did-scan" => {
            let brand = brand(args.get(1))?;
            let ecu = ecu_at(brand, args)?;
            let start = parse_hex_u16(args, 3, "start_did")?;
            let end = parse_hex_u16(args, 4, "end_did")?;
            if start > end {
                return Err(Error::Protocol(format!(
                    "start_did 0x{start:04X} is greater than end_did 0x{end:04X}"
                )));
            }
            let mut transport = open_transport(parsed, brand)?;
            let mut client = make_client(&mut transport, parsed);
            let found = scan_dids(&mut client, ecu.request_id, start, end)?;
            let dids: Vec<String> = found
                .iter()
                .map(|(did, data)| {
                    format!(
                        "{{\"did\":\"0x{:04X}\",\"data\":\"{}\"}}",
                        did,
                        hex(data)
                    )
                })
                .collect();
            Ok(format!(
                "{{\"command\":\"did-scan\",\"brand\":\"{}\",\"ecu\":\"{}\",\"mode\":\"{}\",\"range\":[\"0x{:04X}\",\"0x{:04X}\"],\"count\":{},\"dids\":[{}]}}",
                esc(brand.id),
                esc(ecu.name),
                parsed.mode.as_str(),
                start,
                end,
                dids.len(),
                dids.join(",")
            ))
        }
        "signals" => {
            let fmt_f64 = |v: f64| {
                if v == v.trunc() && v.abs() < 1e15 {
                    format!("{}", v as i64)
                } else {
                    format!("{v}")
                }
            };
            let list: Vec<String> = signals::SIGNAL_CATALOG
                .iter()
                .map(|s| {
                    format!(
                        "{{\"did\":\"0x{:04X}\",\"name\":\"{}\",\"unit\":\"{}\",\"byte_offset\":{},\"byte_length\":{},\"signed\":{},\"endian\":\"{}\",\"scale\":{},\"offset\":{}}}",
                        s.did,
                        esc(s.name),
                        esc(s.unit),
                        s.byte_offset,
                        s.byte_length,
                        s.signed,
                        s.endian.as_str(),
                        fmt_f64(s.scale),
                        fmt_f64(s.offset)
                    )
                })
                .collect();
            Ok(format!(
                "{{\"command\":\"signals\",\"count\":{},\"signals\":[{}]}}",
                list.len(),
                list.join(",")
            ))
        }
        "live" => {
            let brand = brand(args.get(1))?;
            let (_ecu_index, ecu) =
                select_imported_ecu(brand, args.get(2).map(String::as_str), parsed)?;
            // Optional args: [did_csv|all] [samples]. A lone decimal token
            // is treated as the sample count. With --ecu-file and no
            // explicit signal list, signals come from the imported
            // file's first live request (see live-file for full control).
            let explicit_signals = match (args.get(3), args.get(4)) {
                (Some(_), Some(_)) => true,
                (Some(first), None) => {
                    let hex_no_prefix = strip_hex(first);
                    let looks_like_did = hex_no_prefix.len() == 4
                        && hex_no_prefix.chars().all(|c| c.is_ascii_hexdigit());
                    first.contains(',')
                        || first.eq_ignore_ascii_case("all")
                        || signals::find(first).is_some()
                        || looks_like_did
                }
                _ => false,
            };
            #[allow(unused_assignments)]
            let mut imported_storage: Option<LoadedImported> = None;
            #[allow(unused_assignments)]
            let mut imported_defs: Vec<SignalDef> = Vec::new();
            #[allow(unused_assignments)]
            let mut imported_bit_defs: Vec<BitSignalDef> = Vec::new();
            let mut imported_resolved: Option<ResolvedIds> = None;
            let overrides = imported_overrides(parsed);
            let (defs, samples_raw) = if parsed.ecu_file.is_some() && !explicit_signals {
                let path = parsed.ecu_file.as_deref().unwrap();
                let input = std::fs::read_to_string(path)
                    .map_err(|e| Error::Io(format!("read {path}: {e}")))?;
                imported_storage = Some(load_imported(&input)?);
                match imported_storage.as_ref().unwrap() {
                    LoadedImported::Ddt4all(db) => {
                        let req = db.first_live_request().ok_or_else(|| {
                            Error::Protocol(format!(
                                "no live-read request in ECU file {path}"
                            ))
                        })?;
                        imported_defs = db.request_signals(req);
                        imported_bit_defs = db.request_bit_signals(req);
                        imported_resolved = Some(imported_ids::resolve_ddt4all(
                            &db.meta,
                            ecu.request_id,
                            &overrides,
                        ));
                    }
                    LoadedImported::Obdb(file) => {
                        let command =
                            file.first_live_command(Some(ecu.request_id))
                                .ok_or_else(|| {
                                    Error::Protocol(format!(
                                        "no convertible OBDb command for ECU 0x{:03X} in {path}",
                                        ecu.request_id
                                    ))
                                })?;
                        imported_defs = command.to_signal_defs();
                        imported_bit_defs = command.to_bit_signal_defs();
                        imported_resolved =
                            Some(imported_ids::resolve_obdb(command, ecu.request_id, &overrides));
                    }
                    LoadedImported::Odx(db) => {
                        let service = db
                            .services
                            .iter()
                            .find(|s| {
                                let (b, t) = db.service_signals(s);
                                !b.is_empty() || !t.is_empty()
                            })
                            .ok_or_else(|| {
                                Error::Protocol(format!(
                                    "no service with convertible signals in ECU file {path}"
                                ))
                            })?;
                        let (defs, bit_defs) = db.service_signals(service);
                        imported_defs = defs;
                        imported_bit_defs = bit_defs;
                        imported_resolved =
                            Some(imported_ids::resolve_odx(db, ecu.request_id, &overrides));
                    }
                }
                if imported_defs.is_empty() && imported_bit_defs.is_empty() {
                    return Err(Error::Protocol(format!(
                        "no convertible signals in first live request of {path}"
                    )));
                }
                let samples_token = args
                    .get(3)
                    .filter(|r| r.parse::<u32>().is_ok())
                    .or(args.get(4))
                    .or(args.get(3));
                (imported_defs.iter().collect::<Vec<&SignalDef>>(), samples_token)
            } else {
                match (args.get(3), args.get(4)) {
                    (Some(first), Some(second)) => (parse_signal_list(first)?, Some(second)),
                    (Some(first), None) => {
                        // A lone token is a signal list when it contains a
                        // comma, is "all", resolves via the catalog, or
                        // looks like a 4-digit DID (with optional 0x);
                        // otherwise it is the sample count.
                        let hex_no_prefix = strip_hex(first);
                        let looks_like_did = hex_no_prefix.len() == 4
                            && hex_no_prefix.chars().all(|c| c.is_ascii_hexdigit());
                        if first.contains(',')
                            || first.eq_ignore_ascii_case("all")
                            || signals::find(first).is_some()
                            || looks_like_did
                        {
                            (parse_signal_list(first)?, None)
                        } else {
                            (signals::SIGNAL_CATALOG.iter().collect(), Some(first))
                        }
                    }
                    (None, _) => (signals::SIGNAL_CATALOG.iter().collect(), None),
                }
            };
            let samples = parse_samples(samples_raw)?;
            let bit_refs: Vec<&BitSignalDef> = imported_bit_defs.iter().collect();
            let ids = imported_resolved.unwrap_or_else(|| resolve_pack_ids(ecu, parsed));
            let mut transport = open_transport_with_ids(parsed, brand, ids)?;
            let mut client = make_client(&mut transport, parsed);
            apply_resolved_ids(&mut client, ids);
            let mut rows: Vec<String> = Vec::new();
            for i in 0..samples {
                sample_delay(parsed, i)?;
                let readings = if defs.is_empty() {
                    Vec::new()
                } else {
                    signals::read_live_signals(&mut client, ids.request_id, &defs)?
                };
                let mut items: Vec<String> = readings
                    .iter()
                    .map(|r| {
                        let value = if r.value.is_finite() {
                            format!("{}", r.value)
                        } else {
                            "null".to_string()
                        };
                        format!(
                            "{{\"did\":\"0x{:04X}\",\"name\":\"{}\",\"value\":{},\"unit\":\"{}\",\"text\":\"{}\",\"raw_value\":{}}}",
                            r.def.did,
                            esc(r.def.name),
                            value,
                            esc(r.def.unit),
                            esc(&r.text),
                            r.raw_value
                        )
                    })
                    .collect();
                if !bit_refs.is_empty() {
                    if let Ok(bit_readings) = signals::read_live_bit_signals(
                        &mut client,
                        ids.request_id,
                        &bit_refs,
                    ) {
                        items.extend(bit_readings.iter().map(|r| {
                            let value = if r.value.is_finite() {
                                format!("{}", r.value)
                            } else {
                                "null".to_string()
                            };
                            format!(
                                "{{\"did\":\"0x{:04X}\",\"name\":\"{}\",\"value\":{},\"unit\":\"{}\",\"text\":\"{}\",\"raw_value\":{}}}",
                                r.def.did,
                                esc(r.def.name),
                                value,
                                esc(r.def.unit),
                                esc(&r.text),
                                r.raw_value
                            )
                        }));
                    }
                }
                rows.push(format!(
                    "{{\"t_ms\":{},\"readings\":[{}]}}",
                    now_ms(),
                    items.join(",")
                ));
            }
            let did_labels: Vec<String> = defs
                .iter()
                .map(|d| format!("\"0x{:04X}\"", d.did))
                .collect();
            Ok(format!(
                "{{\"command\":\"live\",\"brand\":\"{}\",\"mode\":\"{}\",\"ecu\":\"{}\",\"request_id\":\"0x{:03X}\",\"response_id\":{},\"signals\":[{}],\"samples\":[{}]}}",
                esc(brand.id),
                parsed.mode.as_str(),
                esc(ecu.name),
                ids.request_id,
                opt_hex_json(ids.response_id),
                did_labels.join(","),
                rows.join(",")
            ))
        }
        "obd-pids" => {
            let brand = brand(args.get(1))?;
            let mut transport = open_transport(parsed, brand)?;
            let mut obd = ObdClient::new(&mut transport, parsed.mode);
            let pids = obd.all_supported_pids()?;
            let list: Vec<String> = pids
                .iter()
                .map(|pid| {
                    let meta = pid_meta(*pid);
                    format!(
                        "{{\"pid\":\"0x{:02X}\",\"name\":\"{}\",\"bytes\":{}}}",
                        pid,
                        esc(meta.map(|m| m.name).unwrap_or("Manufacturer-specific / unknown")),
                        meta.map(|m| m.bytes).unwrap_or(0)
                    )
                })
                .collect();
            Ok(format!(
                "{{\"command\":\"obd-pids\",\"brand\":\"{}\",\"mode\":\"{}\",\"count\":{},\"pids\":[{}]}}",
                esc(brand.id),
                parsed.mode.as_str(),
                pids.len(),
                list.join(",")
            ))
        }
        "obd-status" => {
            let brand = brand(args.get(1))?;
            let mut transport = open_transport(parsed, brand)?;
            let mut obd = ObdClient::new(&mut transport, parsed.mode);
            let status = obd.monitor_status()?;
            let monitors: Vec<String> = status
                .monitors
                .iter()
                .map(|m| {
                    format!(
                        "{{\"name\":\"{}\",\"supported\":{},\"complete\":{}}}",
                        esc(m.name),
                        m.supported,
                        m.complete
                    )
                })
                .collect();
            Ok(format!(
                "{{\"command\":\"obd-status\",\"brand\":\"{}\",\"mode\":\"{}\",\"mil\":{},\"dtc_count\":{},\"ignition\":\"{}\",\"readiness_complete\":{},\"monitors\":[{}]}}",
                esc(brand.id),
                parsed.mode.as_str(),
                status.mil_on,
                status.dtc_count,
                if status.compression_ignition { "diesel" } else { "spark" },
                status.readiness_complete(),
                monitors.join(",")
            ))
        }
        "obd-read" => {
            let brand = brand(args.get(1))?;
            let pid = parse_hex_u8(args, 2, "pid")?;
            let mut transport = open_transport(parsed, brand)?;
            let mut obd = ObdClient::new(&mut transport, parsed.mode);
            let reading = obd.read_pid(pid)?;
            Ok(format!(
                "{{\"command\":\"obd-read\",\"brand\":\"{}\",\"mode\":\"{}\",\"reading\":{}}}",
                esc(brand.id),
                parsed.mode.as_str(),
                pid_reading_json(&reading)
            ))
        }
        "obd-live" | "obd-log" => {
            let log_mode = cmd == "obd-log";
            let brand = brand(args.get(1))?;
            let raw_pids = args
                .get(2)
                .ok_or_else(|| Error::Protocol(format!("missing pid list\n{USAGE}")))?;
            let pids = parse_pid_list(raw_pids)?;
            let samples = parse_samples(args.get(3))?;
            let log_path = if log_mode {
                Some(
                    args.get(4)
                        .ok_or_else(|| Error::Protocol(format!("missing out.jsonl\n{USAGE}")))?,
                )
            } else {
                None
            };
            let mut transport = open_transport(parsed, brand)?;
            let mut obd = ObdClient::new(&mut transport, parsed.mode);
            let mut pending_monitor = openlaunch_core::obd::PendingMonitor::new();
            let mut new_pending: Vec<String> = Vec::new();
            let mut rows: Vec<(u128, String, Option<String>)> = Vec::new();
            for i in 0..samples {
                sample_delay(parsed, i)?;
                let mut readings = Vec::new();
                for &pid in &pids {
                    let reading = obd.read_pid(pid)?;
                    readings.push(pid_reading_json(&reading));
                }
                // Optional pending-DTC monitor (`--watch-pending`): first
                // poll is the baseline, later polls report newly appeared
                // Mode 07 codes.
                let pending_json = if parsed.watch_pending {
                    let poll = pending_monitor.poll(&mut obd)?;
                    for code in &poll.new_codes {
                        if !new_pending.contains(code) {
                            new_pending.push(code.clone());
                        }
                    }
                    let codes: Vec<String> = poll
                        .codes
                        .iter()
                        .map(|c| format!("\"{}\"", esc(c)))
                        .collect();
                    let fresh: Vec<String> = poll
                        .new_codes
                        .iter()
                        .map(|c| format!("\"{}\"", esc(c)))
                        .collect();
                    Some(format!(
                        "{{\"codes\":[{}],\"new\":[{}]}}",
                        codes.join(","),
                        fresh.join(",")
                    ))
                } else {
                    None
                };
                rows.push((now_ms(), readings.join(","), pending_json));
            }
            let new_pending_field = if parsed.watch_pending {
                let list: Vec<String> = new_pending
                    .iter()
                    .map(|c| format!("\"{}\"", esc(c)))
                    .collect();
                format!(",\"new_pending\":[{}]", list.join(","))
            } else {
                String::new()
            };
            if let Some(path) = log_path {
                let mut file = String::new();
                for (ts, readings, pending) in &rows {
                    let pending_part = match pending {
                        Some(p) => format!(",\"pending\":{p}"),
                        None => String::new(),
                    };
                    file.push_str(&format!(
                        "{{\"t_ms\":{ts},\"brand\":\"{}\",\"mode\":\"{}\"{},\"readings\":[{}]}}\n",
                        esc(brand.id),
                        parsed.mode.as_str(),
                        pending_part,
                        readings
                    ));
                }
                std::fs::write(path, file)
                    .map_err(|e| Error::Io(format!("write {path}: {e}")))?;
                let pid_labels: Vec<String> = pids
                    .iter()
                    .map(|p| format!("\"0x{p:02X}\""))
                    .collect();
                return Ok(format!(
                    "{{\"command\":\"obd-log\",\"brand\":\"{}\",\"mode\":\"{}\"{},\"file\":\"{}\",\"samples\":{},\"pids\":[{}]}}",
                    esc(brand.id),
                    parsed.mode.as_str(),
                    new_pending_field,
                    esc(path),
                    samples,
                    pid_labels.join(",")
                ));
            }
            let json_rows: Vec<String> = rows
                .iter()
                .map(|(ts, readings, pending)| {
                    let pending_part = match pending {
                        Some(p) => format!(",\"pending\":{p}"),
                        None => String::new(),
                    };
                    format!("{{\"t_ms\":{ts},\"readings\":[{readings}]{pending_part}}}")
                })
                .collect();
            Ok(format!(
                "{{\"command\":\"obd-live\",\"brand\":\"{}\",\"mode\":\"{}\"{},\"samples\":[{}]}}",
                esc(brand.id),
                parsed.mode.as_str(),
                new_pending_field,
                json_rows.join(",")
            ))
        }
        "correlate" => {
            let reference = args.get(1).ok_or_else(|| {
                Error::Protocol(format!("missing reference log path\n{USAGE}"))
            })?;
            let candidate = args.get(2).ok_or_else(|| {
                Error::Protocol(format!("missing candidate log path\n{USAGE}"))
            })?;
            let min_abs_r = match args.get(3) {
                Some(raw) => raw
                    .parse::<f64>()
                    .map_err(|_| Error::Protocol(format!("bad min_abs_r '{raw}'")))?,
                None => 0.8,
            };
            if !min_abs_r.is_finite() || !(0.0..=1.0).contains(&min_abs_r) {
                return Err(Error::Protocol(
                    "min_abs_r must be between 0 and 1".into(),
                ));
            }
            let ref_text = std::fs::read_to_string(reference)
                .map_err(|e| Error::Io(format!("read {reference}: {e}")))?;
            let cand_text = std::fs::read_to_string(candidate)
                .map_err(|e| Error::Io(format!("read {candidate}: {e}")))?;
            let refs = openlaunch_core::correlate::parse_log(&ref_text)?;
            let cands = openlaunch_core::correlate::parse_log(&cand_text)?;
            let matches =
                openlaunch_core::correlate::rank_correlations(&refs, &cands, min_abs_r);
            let list: Vec<String> = matches
                .iter()
                .take(50)
                .map(|m| {
                    format!(
                        "{{\"reference\":\"{}\",\"candidate\":\"{}\",\"r\":{:.6},\"abs_r\":{:.6},\"samples\":{},\"direction\":\"{}\"}}",
                        esc(&m.reference),
                        esc(&m.candidate),
                        m.r,
                        m.abs_r,
                        m.samples,
                        m.direction
                    )
                })
                .collect();
            Ok(format!(
                "{{\"command\":\"correlate\",\"reference_file\":\"{}\",\"candidate_file\":\"{}\",\"reference_series\":{},\"candidate_series\":{},\"min_abs_r\":{},\"count\":{},\"matches\":[{}]}}",
                esc(reference),
                esc(candidate),
                refs.len(),
                cands.len(),
                min_abs_r,
                list.len(),
                list.join(",")
            ))
        }
        "pid-csv" => {
            let path = args
                .get(1)
                .map(String::as_str)
                .ok_or_else(|| Error::Protocol(format!("missing CSV file/dir\n{USAGE}")))?;
            let meta = std::fs::metadata(path)
                .map_err(|e| Error::Io(format!("stat {path}: {e}")))?;
            if args
                .get(2)
                .map(String::as_str)
                .is_some_and(|a| a.eq_ignore_ascii_case("eval"))
            {
                let selector = args
                    .get(3)
                    .map(String::as_str)
                    .ok_or_else(|| Error::Protocol(format!("missing PID name/short name\n{USAGE}")))?;
                let bytes = parse_hex_bytes(args, 4, "bytes")?;
                if bytes.len() > 4 {
                    return Err(Error::Protocol(
                        "pid-csv eval takes at most 4 bytes (A B C D)".into(),
                    ));
                }
                let input = std::fs::read_to_string(path)
                    .map_err(|e| Error::Io(format!("read {path}: {e}")))?;
                let rows = openlaunch_core::equation::parse_torque_pid_csv(&input)?;
                let pid = rows
                    .iter()
                    .find(|row| {
                        row.short_name.eq_ignore_ascii_case(selector)
                            || row.name.eq_ignore_ascii_case(selector)
                    })
                    .ok_or_else(|| {
                        Error::Protocol(format!("PID '{selector}' not found in {path}"))
                    })?;
                let value = pid.eval_bytes(&bytes)?;
                if !value.is_finite() {
                    return Err(Error::Protocol(format!(
                        "equation '{}' produced non-finite value {value}",
                        pid.equation
                    )));
                }
                return Ok(json::stringify(&Json::Object(vec![
                    ("command".into(), Json::String("pid-csv".into())),
                    ("mode".into(), Json::String("eval".into())),
                    ("file".into(), Json::String(path.to_string())),
                    ("pid".into(), pid.to_json()),
                    ("bytes".into(), Json::String(hex_spaced(&bytes))),
                    ("value".into(), Json::Number(value)),
                ])));
            }
            let filter = args.get(2).map(String::as_str).unwrap_or("");
            let filter_lower = filter.trim().to_ascii_lowercase();
            let matches_filter = |pid: &openlaunch_core::equation::TorquePid| {
                filter_lower.is_empty()
                    || [
                        &pid.name,
                        &pid.short_name,
                        &pid.mode_and_pid,
                        &pid.equation,
                        &pid.units,
                        &pid.header,
                    ]
                    .iter()
                    .any(|text| text.to_ascii_lowercase().contains(&filter_lower))
            };
            let mut pids: Vec<Json> = Vec::new();
            let push_pid = |pids: &mut Vec<Json>, file: &str, pid: &openlaunch_core::equation::TorquePid| {
                if let Json::Object(mut fields) = pid.to_json() {
                    fields.insert(0, ("file".into(), Json::String(file.to_string())));
                    pids.push(Json::Object(fields));
                }
            };
            let (files, skipped_files, total_pids) = if meta.is_dir() {
                let scan = openlaunch_core::equation::scan_torque_pid_dir(path)?;
                for (rel, rows) in &scan.entries {
                    for pid in rows {
                        if matches_filter(pid) {
                            push_pid(&mut pids, rel, pid);
                        }
                    }
                }
                (scan.parsed_files, scan.skipped_files, scan.total_rows)
            } else {
                let input = std::fs::read_to_string(path)
                    .map_err(|e| Error::Io(format!("read {path}: {e}")))?;
                let rows = openlaunch_core::equation::parse_torque_pid_csv(&input)?;
                for pid in &rows {
                    if matches_filter(pid) {
                        push_pid(&mut pids, path, pid);
                    }
                }
                (1usize, 0usize, rows.len())
            };
            Ok(json::stringify(&Json::Object(vec![
                ("command".into(), Json::String("pid-csv".into())),
                ("root".into(), Json::String(path.to_string())),
                ("files".into(), Json::Number(files as f64)),
                (
                    "skipped_files".into(),
                    Json::Number(skipped_files as f64),
                ),
                ("total_pids".into(), Json::Number(total_pids as f64)),
                ("matched".into(), Json::Number(pids.len() as f64)),
                ("filter".into(), Json::String(filter.to_string())),
                ("pids".into(), Json::Array(pids)),
            ])))
        }
        "obd-eval" => {
            let expr = args
                .get(1)
                .ok_or_else(|| Error::Protocol(format!("missing equation\n{USAGE}")))?;
            let bytes = match args.get(2) {
                Some(_) => parse_hex_bytes(args, 2, "bytes")?,
                None => Vec::new(),
            };
            if bytes.len() > 4 {
                return Err(Error::Protocol(
                    "obd-eval takes at most 4 bytes (A B C D)".into(),
                ));
            }
            let equation = openlaunch_core::equation::Equation::parse(expr)?;
            let value = equation.eval(&bytes)?;
            if !value.is_finite() {
                return Err(Error::Protocol(format!(
                    "equation '{expr}' produced non-finite value {value}"
                )));
            }
            Ok(format!(
                "{{\"command\":\"obd-eval\",\"expr\":\"{}\",\"bytes\":\"{}\",\"value\":{}}}",
                esc(equation.source()),
                hex_spaced(&bytes),
                value
            ))
        }
        "dbc" => {
            let path = args
                .get(1)
                .ok_or_else(|| Error::Protocol(format!("missing DBC file path\n{USAGE}")))?;
            let input = std::fs::read_to_string(path)
                .map_err(|e| Error::Io(format!("read {path}: {e}")))?;
            let db = openlaunch_core::dbc::DbcDatabase::parse(&input)?;
            if let Some(selector) = args.get(2) {
                let payload = parse_hex_bytes(args, 3, "payload")?;
                let msg = match selector
                    .strip_prefix("0x")
                    .or_else(|| selector.strip_prefix("0X"))
                {
                    Some(hex) => {
                        let id = u32::from_str_radix(hex, 16).map_err(|_| {
                            Error::Protocol(format!("bad CAN id '{selector}'"))
                        })?;
                        db.message_by_id(id)
                    }
                    None => match selector.parse::<u32>() {
                        Ok(id) => db.message_by_id(id),
                        Err(_) => db.message_by_name(selector),
                    },
                }
                .ok_or_else(|| {
                    Error::Protocol(format!("message '{selector}' not found in {path}"))
                })?;
                let readings = msg.decode(&payload)?;
                let items: Vec<String> = readings
                    .iter()
                    .map(|r| {
                        format!(
                            "{{\"name\":\"{}\",\"raw\":{},\"value\":{},\"unit\":\"{}\",\"text\":\"{}\"}}",
                            esc(&r.name),
                            r.raw,
                            r.value,
                            esc(&r.unit),
                            esc(&r.text)
                        )
                    })
                    .collect();
                Ok(format!(
                    "{{\"command\":\"dbc-decode\",\"file\":\"{}\",\"message\":\"{}\",\"id\":\"0x{:X}\",\"extended\":{},\"payload\":\"{}\",\"signals\":[{}]}}",
                    esc(path),
                    esc(&msg.name),
                    msg.id,
                    msg.extended,
                    hex_spaced(&payload),
                    items.join(",")
                ))
            } else {
                let messages: Vec<String> = db
                    .messages
                    .iter()
                    .map(|m| {
                        let sigs: Vec<String> = m
                            .signals
                            .iter()
                            .map(|s| {
                                format!(
                                    "{{\"name\":\"{}\",\"start_bit\":{},\"length\":{},\"little_endian\":{},\"signed\":{},\"scale\":{},\"offset\":{},\"unit\":\"{}\"}}",
                                    esc(&s.name),
                                    s.start_bit,
                                    s.length,
                                    s.little_endian,
                                    s.signed,
                                    s.scale,
                                    s.offset,
                                    esc(&s.unit)
                                )
                            })
                            .collect();
                        format!(
                            "{{\"id\":\"0x{:X}\",\"extended\":{},\"name\":\"{}\",\"dlc\":{},\"sender\":\"{}\",\"signals\":[{}]}}",
                            m.id,
                            m.extended,
                            esc(&m.name),
                            m.dlc,
                            esc(&m.sender),
                            sigs.join(",")
                        )
                    })
                    .collect();
                Ok(format!(
                    "{{\"command\":\"dbc\",\"file\":\"{}\",\"count\":{},\"messages\":[{}]}}",
                    esc(path),
                    messages.len(),
                    messages.join(",")
                ))
            }
        }
        "battery-test" => {
            let brand = brand(args.get(1))?;
            let samples = match args.get(2) {
                Some(raw) => {
                    let n: usize = raw
                        .parse()
                        .map_err(|_| Error::Protocol(format!("bad sample count '{raw}'")))?;
                    if n == 0 || n > 50 {
                        return Err(Error::Protocol(
                            "battery-test samples per stage must be 1..=50".into(),
                        ));
                    }
                    n
                }
                None => openlaunch_core::battery::DEFAULT_SAMPLES_PER_STAGE,
            };
            let mut transport = open_transport(parsed, brand)?;
            let mut obd = ObdClient::new(&mut transport, parsed.mode);
            let mut stages = Vec::with_capacity(openlaunch_core::battery::STAGES.len());
            for (i, stage) in openlaunch_core::battery::STAGES.iter().enumerate() {
                // Operator pause between stages (perform the prompted action).
                if i > 0 {
                    sample_delay(parsed, i as u32)?;
                }
                stages.push(openlaunch_core::battery::read_battery_stage(
                    &mut obd, *stage, samples,
                )?);
            }
            let report = openlaunch_core::battery::build_report(stages);
            let stage_json: Vec<String> = report
                .stages
                .iter()
                .map(|s| {
                    let volts: Vec<String> =
                        s.voltages.iter().map(|v| format!("{v:.2}")).collect();
                    format!(
                        "{{\"stage\":\"{}\",\"name\":\"{}\",\"instruction\":\"{}\",\"voltage\":{:.2},\"min\":{:.2},\"max\":{:.2},\"avg\":{:.2},\"samples\":[{}],\"verdict\":\"{}\",\"note\":\"{}\"}}",
                        s.stage.id(),
                        esc(s.stage.name()),
                        esc(s.stage.instruction()),
                        s.voltage,
                        s.min,
                        s.max,
                        s.avg,
                        volts.join(","),
                        s.verdict,
                        esc(&s.note)
                    )
                })
                .collect();
            Ok(format!(
                "{{\"command\":\"battery-test\",\"brand\":\"{}\",\"mode\":\"{}\",\"pid\":\"0x{:02X}\",\"samples_per_stage\":{},\"overall\":\"{}\",\"stages\":[{}]}}",
                esc(brand.id),
                parsed.mode.as_str(),
                openlaunch_core::battery::BATTERY_PID,
                samples,
                report.overall,
                stage_json.join(",")
            ))
        }
        "obd-dtc" => {
            let brand = brand(args.get(1))?;
            let kind = args.get(2).map(|s| s.as_str()).unwrap_or("stored");
            if !matches!(kind, "stored" | "pending" | "permanent" | "all") {
                return Err(Error::Protocol(format!(
                    "unknown obd-dtc kind '{kind}' (stored|pending|permanent|all)"
                )));
            }
            let mut transport = open_transport(parsed, brand)?;
            let mut obd = ObdClient::new(&mut transport, parsed.mode);
            let mut sections = Vec::new();
            let mut pairs: Vec<(&str, Vec<String>)> = Vec::new();
            if kind == "stored" || kind == "all" {
                pairs.push(("stored", obd.stored_dtcs()?));
            }
            if kind == "pending" || kind == "all" {
                pairs.push(("pending", obd.pending_dtcs()?));
            }
            if kind == "permanent" || kind == "all" {
                pairs.push(("permanent", obd.permanent_dtcs()?));
            }
            for (name, codes) in pairs {
                let list: Vec<String> = codes
                    .iter()
                    .map(|code| {
                        format!(
                            "{{\"code\":\"{}\",\"description\":\"{}\"}}",
                            esc(code),
                            esc(describe_or_generic(code))
                        )
                    })
                    .collect();
                sections.push(format!("\"{name}\":[{}]", list.join(",")));
            }
            Ok(format!(
                "{{\"command\":\"obd-dtc\",\"brand\":\"{}\",\"mode\":\"{}\",{}}}",
                esc(brand.id),
                parsed.mode.as_str(),
                sections.join(",")
            ))
        }
        "obd-mode06" => {
            let brand = brand(args.get(1))?;
            let mut transport = open_transport(parsed, brand)?;
            let mut obd = ObdClient::new(&mut transport, parsed.mode);
            let results = obd.all_test_results()?;
            let list: Vec<String> = results
                .iter()
                .map(|r| {
                    format!(
                        "{{\"test_id\":\"0x{:02X}\",\"component_id\":\"0x{:02X}\",\"min\":{},\"max\":{},\"value\":{},\"pass\":{}}}",
                        r.test_id,
                        r.component_id,
                        r.min,
                        r.max,
                        r.value,
                        r.value >= r.min && r.value <= r.max
                    )
                })
                .collect();
            Ok(format!(
                "{{\"command\":\"obd-mode06\",\"brand\":\"{}\",\"mode\":\"{}\",\"count\":{},\"tests\":[{}]}}",
                esc(brand.id),
                parsed.mode.as_str(),
                list.len(),
                list.join(",")
            ))
        }
        "obd-clear-dtc" => {
            let brand = brand(args.get(1))?;
            if !parsed.mode.allows(0x04) {
                return Err(Error::Blocked(format!(
                    "obd-clear-dtc is blocked in {} mode (real clearing requires --allow-clear-dtc or --allow-write with a pre-clear JSON backup)",
                    parsed.mode.as_str()
                )));
            }
            let mut transport = open_transport(parsed, brand)?;
            let mut obd = ObdClient::new(&mut transport, parsed.mode);
            let mut backup_path: Option<String> = None;
            let mut backed_up = 0usize;
            if parsed.mode.is_real() {
                let stored = obd.stored_dtcs()?;
                let pending = obd.pending_dtcs().unwrap_or_default();
                let permanent = obd.permanent_dtcs().unwrap_or_default();
                let mut entries = Vec::new();
                for code in &stored {
                    entries.push(DtcClearEntry::new(code, "stored", ""));
                }
                for code in &pending {
                    entries.push(DtcClearEntry::new(code, "pending", ""));
                }
                for code in &permanent {
                    entries.push(DtcClearEntry::new(code, "permanent", ""));
                }
                let vin = obd.read_vin().unwrap_or_default();
                backed_up = entries.len();
                let (path, _) = write_clear_backup(
                    std::path::Path::new(&parsed.backup_dir),
                    brand.id,
                    "OBD-II",
                    None,
                    "obd",
                    &vin,
                    entries,
                )?;
                backup_path = Some(path.display().to_string());
            }
            obd.clear_dtcs()?;
            Ok(json::stringify(&Json::Object(vec![
                ("command".into(), Json::String("obd-clear-dtc".into())),
                ("brand".into(), Json::String(brand.id.into())),
                ("mode".into(), Json::String(parsed.mode.as_str().into())),
                ("cleared".into(), Json::Bool(true)),
                (
                    "backup".into(),
                    backup_path.map(Json::String).unwrap_or(Json::Null),
                ),
                (
                    "dtcs_backed_up".into(),
                    Json::Number(backed_up as f64),
                ),
            ])))
        }
        "obd-freeze" => {
            let brand = brand(args.get(1))?;
            let mut transport = open_transport(parsed, brand)?;
            let mut obd = ObdClient::new(&mut transport, parsed.mode);
            let frame = obd.read_freeze_frame()?;
            let json = match frame {
                Some(ff) => {
                    let readings: Vec<String> =
                        ff.pids.iter().map(pid_reading_json).collect();
                    format!(
                        "{{\"dtc\":\"{}\",\"dtc_description\":\"{}\",\"pids\":[{}]}}",
                        esc(&ff.dtc),
                        esc(describe_or_generic(&ff.dtc)),
                        readings.join(",")
                    )
                }
                None => "null".to_string(),
            };
            Ok(format!(
                "{{\"command\":\"obd-freeze\",\"brand\":\"{}\",\"mode\":\"{}\",\"freeze_frame\":{json}}}",
                esc(brand.id),
                parsed.mode.as_str()
            ))
        }
        "obd-info" => {
            let brand = brand(args.get(1))?;
            let mut transport = open_transport(parsed, brand)?;
            let mut obd = ObdClient::new(&mut transport, parsed.mode);
            let info = obd.vehicle_info()?;
            let cals: Vec<String> = info
                .calibration_ids
                .iter()
                .map(|c| format!("\"{}\"", esc(c)))
                .collect();
            let cvns: Vec<String> = info
                .cvns
                .iter()
                .map(|c| format!("\"{}\"", hex(c)))
                .collect();
            Ok(format!(
                "{{\"command\":\"obd-info\",\"brand\":\"{}\",\"mode\":\"{}\",\"vin\":\"{}\",\"calibration_ids\":[{}],\"cvns\":[{}],\"ecu_name\":\"{}\"}}",
                esc(brand.id),
                parsed.mode.as_str(),
                esc(&info.vin),
                cals.join(","),
                cvns.join(","),
                esc(&info.ecu_name)
            ))
        }
        "doip-info" => {
            let brand = brand(args.get(1))?;
            let addr = parsed
                .doip
                .as_deref()
                .ok_or_else(|| Error::Protocol("doip-info needs --doip host:port".into()))?;
            let mut transport = DoipTransport::connect(addr, brand)?;
            let status = transport.entity_status()?;
            transport.alive_check()?;
            let (vin, logical) = match transport.announcement() {
                Some(a) => (a.vin.clone(), Some(a.logical_address)),
                None => (String::new(), None),
            };
            let ecus: Vec<String> = brand
                .ecus
                .iter()
                .enumerate()
                .map(|(i, e)| {
                    format!(
                        "{{\"index\":{},\"name\":\"{}\",\"logical_address\":\"0x{:04X}\",\"request_id\":\"0x{:03X}\",\"response_id\":\"0x{:03X}\"}}",
                        i,
                        esc(e.name),
                        openlaunch_core::doip::ecu_logical_address(i),
                        e.request_id,
                        e.response_id
                    )
                })
                .collect();
            Ok(format!(
                "{{\"command\":\"doip-info\",\"brand\":\"{}\",\"addr\":\"{}\",\"announcement_vin\":\"{}\",\"gateway_logical_address\":{},\"entity_status\":\"0x{:02X}\",\"alive\":true,\"tester_logical_address\":\"0x{:04X}\",\"ecus\":[{}]}}",
                esc(brand.id),
                esc(addr),
                esc(&vin),
                match logical {
                    Some(v) => format!("\"0x{v:04X}\""),
                    None => "null".to_string(),
                },
                status,
                transport.tester_logical_address(),
                ecus.join(",")
            ))
        }
        "macro" => {
            let brand = brand(args.get(1))?;
            let path = args.get(2).ok_or_else(|| {
                Error::Protocol(format!("missing macro JSON path\n{USAGE}"))
            })?;
            let input = std::fs::read_to_string(path)
                .map_err(|e| Error::Io(format!("read {path}: {e}")))?;
            let m = Macro::parse(&input)?;
            let macro_sids: Vec<u8> = m
                .steps
                .iter()
                .filter_map(|step| step.tx.as_ref().and_then(|bytes| bytes.first().copied()))
                .collect();
            let bypasses_real_guard = match parsed.mode {
                SafetyMode::RealWrite => {
                    macro_sids.iter().any(|sid| matches!(sid, 0x2E | 0x14))
                }
                SafetyMode::RealClearDtc => macro_sids.contains(&0x14),
                _ => false,
            };
            if bypasses_real_guard {
                return Err(Error::Blocked(
                    "macro 0x2E/0x14 steps are blocked in RealWrite/RealClearDtc; use write-did/clear-dtc (backup guard mandatory)"
                        .into(),
                ));
            }
            let ecu_idx = match args.get(3) {
                Some(raw) => raw
                    .parse::<usize>()
                    .map_err(|_| Error::Protocol(format!("bad ecu_index '{raw}'")))?,
                None => m.ecu.unwrap_or(0),
            };
            let ecu = brand.ecus.get(ecu_idx).ok_or_else(|| {
                Error::Protocol(format!("ecu_index {ecu_idx} out of range"))
            })?;
            let mut transport = open_transport(parsed, brand)?;
            let mut client = make_client(&mut transport, parsed);
            let run = run_macro(&mut client, &m, ecu.request_id);
            let json = macro_run_json(&run, brand, path, parsed.mode, ecu.name);
            if run.passed {
                Ok(json)
            } else {
                Err(Error::Raw(json))
            }
        }
        "live-file" => {
            let path = args
                .get(1)
                .ok_or_else(|| Error::Protocol(format!("missing ECU file path\n{USAGE}")))?;
            let input = std::fs::read_to_string(path)
                .map_err(|e| Error::Io(format!("read {path}: {e}")))?;
            let db = load_ecu_db(&input)?;
            let brand = brand(args.get(2))?;
            let (_ecu_index, ecu) =
                select_imported_ecu(brand, args.get(3).map(String::as_str), parsed)?;
            let (request, samples_raw) = match args.get(4) {
                Some(raw) if db.request_by_name(raw).is_some() => {
                    (db.request_by_name(raw).unwrap(), args.get(5))
                }
                Some(raw) if raw.parse::<u32>().is_ok() => (
                    db.first_live_request().ok_or_else(|| {
                        Error::Protocol("no live-read request in ECU file".into())
                    })?,
                    args.get(4),
                ),
                Some(raw) => {
                    return Err(Error::Protocol(format!(
                        "unknown request '{raw}' in {path} (try: ddt4all-ecu {path})"
                    )))
                }
                None => (db.first_live_request().ok_or_else(|| {
                    Error::Protocol("no live-read request in ECU file".into())
                })?, None),
            };
            let defs = db.request_signals(request);
            let bit_defs = db.request_bit_signals(request);
            if defs.is_empty() && bit_defs.is_empty() {
                return Err(Error::Protocol(format!(
                    "request '{}' has no live signals",
                    request.name
                )));
            }
            let samples = parse_samples(samples_raw)?;
            let def_refs: Vec<&SignalDef> = defs.iter().collect();
            let bit_refs: Vec<&BitSignalDef> = bit_defs.iter().collect();
            let ids = imported_ids::resolve_ddt4all(
                &db.meta,
                ecu.request_id,
                &imported_overrides(parsed),
            );
            let mut transport = open_transport_with_ids(parsed, brand, ids)?;
            let mut client = make_client(&mut transport, parsed);
            apply_resolved_ids(&mut client, ids);
            let mut rows: Vec<String> = Vec::new();
            for i in 0..samples {
                sample_delay(parsed, i)?;
                let readings =
                    signals::read_live_signals(&mut client, ids.request_id, &def_refs)?;
                let mut items: Vec<String> = readings
                    .iter()
                    .map(|r| {
                        let value = if r.value.is_finite() {
                            format!("{}", r.value)
                        } else {
                            "null".to_string()
                        };
                        format!(
                            "{{\"did\":\"0x{:04X}\",\"name\":\"{}\",\"value\":{},\"unit\":\"{}\",\"text\":\"{}\",\"raw_value\":{}}}",
                            r.def.did,
                            esc(r.def.name),
                            value,
                            esc(r.def.unit),
                            esc(&r.text),
                            r.raw_value
                        )
                    })
                    .collect();
                if !bit_refs.is_empty() {
                    if let Ok(bit_readings) = signals::read_live_bit_signals(
                        &mut client,
                        ids.request_id,
                        &bit_refs,
                    ) {
                        items.extend(bit_readings.iter().map(|r| {
                            let value = if r.value.is_finite() {
                                format!("{}", r.value)
                            } else {
                                "null".to_string()
                            };
                            format!(
                                "{{\"did\":\"0x{:04X}\",\"name\":\"{}\",\"value\":{},\"unit\":\"{}\",\"text\":\"{}\",\"raw_value\":{}}}",
                                r.def.did,
                                esc(r.def.name),
                                value,
                                esc(r.def.unit),
                                esc(&r.text),
                                r.raw_value
                            )
                        }));
                    }
                }
                rows.push(format!(
                    "{{\"t_ms\":{},\"readings\":[{}]}}",
                    now_ms(),
                    items.join(",")
                ));
            }
            let signal_names: Vec<String> = defs
                .iter()
                .map(|d| format!("\"{}\"", esc(d.name)))
                .collect();
            Ok(format!(
                "{{\"command\":\"live-file\",\"file\":\"{}\",\"ecu_name\":\"{}\",\"protocol\":\"{}\",\"brand\":\"{}\",\"mode\":\"{}\",\"provenance\":\"imported\",\"unconfirmed\":true,\"ecu\":\"{}\",\"request\":\"{}\",\"request_id\":\"0x{:03X}\",\"response_id\":{},\"did\":{},\"signals\":[{}],\"samples\":[{}]}}",
                esc(path),
                esc(&db.meta.name),
                esc(&db.meta.protocol),
                esc(brand.id),
                parsed.mode.as_str(),
                esc(ecu.name),
                esc(&request.name),
                ids.request_id,
                opt_hex_json(ids.response_id),
                match request.read_did() {
                    Some(did) => format!("\"0x{did:04X}\""),
                    None => "null".to_string(),
                },
                signal_names.join(","),
                rows.join(",")
            ))
        }
        "run-file" => {
            reject_imported_exec_in_real_write(parsed, "run-file")?;
            let path = args
                .get(1)
                .ok_or_else(|| Error::Protocol(format!("missing ECU file path\n{USAGE}")))?;
            let input = std::fs::read_to_string(path)
                .map_err(|e| Error::Io(format!("read {path}: {e}")))?;
            let db = load_ecu_db(&input)?;
            let brand = brand(args.get(2))?;
            let (_ecu_index, ecu) =
                select_imported_ecu(brand, args.get(3).map(String::as_str), parsed)?;
            let request_name = args
                .get(4)
                .ok_or_else(|| Error::Protocol(format!("missing request name\n{USAGE}")))?;
            let request = db.request_by_name(request_name).ok_or_else(|| {
                Error::Protocol(format!(
                    "unknown request '{request_name}' in {path} (try: ddt4all-ecu {path})"
                ))
            })?;
            let payload = db.build_sent_payload(request);
            if payload.is_empty() {
                return Err(Error::Protocol(format!(
                    "request '{}' has no send bytes",
                    request.name
                )));
            }
            let ids = imported_ids::resolve_ddt4all(
                &db.meta,
                ecu.request_id,
                &imported_overrides(parsed),
            );
            let mut transport = open_transport_with_ids(parsed, brand, ids)?;
            let mut client = make_client(&mut transport, parsed);
            apply_resolved_ids(&mut client, ids);
            if matches!(parsed.mode, SafetyMode::Simulation | SafetyMode::RealWrite) {
                client.diagnostic_session_control(ids.request_id, SESSION_EXTENDED)?;
                client.security_access_auto(ids.request_id, 0x01)?;
            }
            let (response_frame_id, data) = client.request_with_id(ids.request_id, &payload)?;
            let items = db.decode_received(request, &data);
            let items_json: Vec<String> = items
                .iter()
                .map(|item| {
                    format!(
                        "{{\"name\":\"{}\",\"raw_value\":{},\"text\":\"{}\"}}",
                        esc(&item.name),
                        match item.raw_value {
                            Some(v) => v.to_string(),
                            None => "null".to_string(),
                        },
                        esc(&item.text)
                    )
                })
                .collect();
            Ok(format!(
                "{{\"command\":\"run-file\",\"file\":\"{}\",\"ecu_name\":\"{}\",\"protocol\":\"{}\",\"brand\":\"{}\",\"mode\":\"{}\",\"provenance\":\"imported\",\"unconfirmed\":true,\"ecu\":\"{}\",\"request\":\"{}\",\"request_id\":\"0x{:03X}\",\"response_id\":{},\"tx\":\"{}\",\"response_frame_id\":\"0x{:03X}\",\"response\":\"{}\",\"items\":[{}]}}",
                esc(path),
                esc(&db.meta.name),
                esc(&db.meta.protocol),
                esc(brand.id),
                parsed.mode.as_str(),
                esc(ecu.name),
                esc(&request.name),
                ids.request_id,
                opt_hex_json(ids.response_id),
                hex_spaced(&payload),
                response_frame_id,
                hex_spaced(&data),
                items_json.join(",")
            ))
        }
        "function-file" => {
            reject_imported_exec_in_real_write(parsed, "function-file")?;
            let path = args
                .get(1)
                .ok_or_else(|| Error::Protocol(format!("missing ECU file path\n{USAGE}")))?;
            let input = std::fs::read_to_string(path)
                .map_err(|e| Error::Io(format!("read {path}: {e}")))?;
            let db = load_ecu_db(&input)?;
            let brand = brand(args.get(2))?;
            let (_ecu_index, ecu) =
                select_imported_ecu(brand, args.get(3).map(String::as_str), parsed)?;
            let request_name = args
                .get(4)
                .ok_or_else(|| Error::Protocol(format!("missing request name\n{USAGE}")))?;
            let request = db.request_by_name(request_name).ok_or_else(|| {
                Error::Protocol(format!(
                    "unknown request '{request_name}' in {path} (try: service-catalog {path})"
                ))
            })?;
            let action = match args.get(5) {
                Some(raw) => {
                    openlaunch_core::ddt4all_ecu::ServiceAction::parse(raw).ok_or_else(|| {
                        Error::Protocol(format!(
                            "unknown action '{raw}' (start|stop|results|template)"
                        ))
                    })?
                }
                None => openlaunch_core::ddt4all_ecu::ServiceAction::Template,
            };
            let ids = imported_ids::resolve_ddt4all(
                &db.meta,
                ecu.request_id,
                &imported_overrides(parsed),
            );
            let mut transport = open_transport_with_ids(parsed, brand, ids)?;
            let mut client = make_client(&mut transport, parsed);
            apply_resolved_ids(&mut client, ids);
            let run = openlaunch_core::ddt4all_ecu::run_service_request(
                &mut client,
                &db,
                request,
                ids.request_id,
                action,
            )?;
            let items_json: Vec<String> = run
                .items
                .iter()
                .map(|item| {
                    format!(
                        "{{\"name\":\"{}\",\"raw_value\":{},\"text\":\"{}\"}}",
                        esc(&item.name),
                        match item.raw_value {
                            Some(v) => v.to_string(),
                            None => "null".to_string(),
                        },
                        esc(&item.text)
                    )
                })
                .collect();
            Ok(format!(
                "{{\"command\":\"function-file\",\"file\":\"{}\",\"ecu_name\":\"{}\",\"protocol\":\"{}\",\"brand\":\"{}\",\"mode\":\"{}\",\"provenance\":\"imported\",\"unconfirmed\":true,\"ecu\":\"{}\",\"request\":\"{}\",\"request_id\":\"0x{:03X}\",\"response_id\":{},\"routine_id\":{},\"action\":\"{}\",\"status\":{},\"response\":\"{}\",\"items\":[{}]}}",
                esc(path),
                esc(&db.meta.name),
                esc(&db.meta.protocol),
                esc(brand.id),
                parsed.mode.as_str(),
                esc(ecu.name),
                esc(&run.request_name),
                ids.request_id,
                opt_hex_json(ids.response_id),
                match run.routine_id {
                    Some(rid) => format!("\"0x{rid:04X}\""),
                    None => "null".to_string(),
                },
                run.action.as_str(),
                run.status,
                hex_spaced(&run.response),
                items_json.join(",")
            ))
        }
        "obdb" => {
            let path = args
                .get(1)
                .ok_or_else(|| Error::Protocol(format!("missing OBDb file path\n{USAGE}")))?;
            let input = std::fs::read_to_string(path)
                .map_err(|e| Error::Io(format!("read {path}: {e}")))?;
            let file = openlaunch_core::obdb::ObdbFile::parse(&input)?;
            let mut total_signals = 0usize;
            let mut total_converted = 0usize;
            let cmds: Vec<String> = file
                .commands
                .iter()
                .map(|c| {
                    let converted = c.to_signal_defs().len();
                    total_signals += c.signals.len();
                    total_converted += converted;
                    format!(
                        "{{\"hdr\":{},\"rax\":{},\"mode\":\"0x{:02X}\",\"did\":{},\"signals\":{},\"converted\":{}}}",
                        match c.hdr {
                            Some(v) => format!("\"0x{v:03X}\""),
                            None => "null".to_string(),
                        },
                        match c.rax {
                            Some(v) => format!("\"0x{v:03X}\""),
                            None => "null".to_string(),
                        },
                        c.mode,
                        match c.did() {
                            Some(did) => format!("\"0x{did:04X}\""),
                            None => "null".to_string(),
                        },
                        c.signals.len(),
                        converted
                    )
                })
                .collect();
            let battery: Vec<String> = file
                .battery_signals()
                .iter()
                .map(|b| {
                    format!(
                        "{{\"id\":\"{}\",\"name\":\"{}\",\"mode\":\"0x{:02X}\",\"did\":{}}}",
                        esc(&b.id),
                        esc(&b.name),
                        b.mode,
                        match b.did {
                            Some(did) => format!("\"0x{did:04X}\""),
                            None => "null".to_string(),
                        }
                    )
                })
                .collect();
            Ok(format!(
                "{{\"command\":\"obdb\",\"file\":\"{}\",\"notice\":{},\"commands\":{},\"mode22\":{},\"signals\":{},\"converted\":{},\"battery_signals\":[{}],\"command_list\":[{}]}}",
                esc(path),
                match &file.notice {
                    Some(n) => format!("\"{}\"", esc(n)),
                    None => "null".to_string(),
                },
                file.commands.len(),
                file.mode22_commands().len(),
                total_signals,
                total_converted,
                battery.join(","),
                cmds.join(",")
            ))
        }
        "live-obdb" => {
            let path = args
                .get(1)
                .ok_or_else(|| Error::Protocol(format!("missing OBDb file path\n{USAGE}")))?;
            let input = std::fs::read_to_string(path)
                .map_err(|e| Error::Io(format!("read {path}: {e}")))?;
            let file = openlaunch_core::obdb::ObdbFile::parse(&input)?;
            let brand = brand(args.get(2))?;
            let (_ecu_index, ecu) =
                select_imported_ecu(brand, args.get(3).map(String::as_str), parsed)?;
            // Optional signal filter (ids or names); a lone decimal token
            // is the sample count.
            let (wanted, samples_raw): (Vec<String>, Option<&String>) =
                match (args.get(4), args.get(5)) {
                    (Some(first), Some(second)) => (
                        first.split(',').map(|s| s.trim().to_string()).collect(),
                        Some(second),
                    ),
                    (Some(first), None) if first.parse::<u32>().is_err() => (
                        first.split(',').map(|s| s.trim().to_string()).collect(),
                        None,
                    ),
                    (Some(first), None) => (Vec::new(), Some(first)),
                    _ => (Vec::new(), None),
                };
            // Mode-$22 commands keep the batched multi-DID path; other
            // modes (e.g. Mode-$21 local records such as the Leaf SOH)
            // are read one command at a time. A signal filter selects the
            // first command containing a matching signal (any mode).
            // Without a filter the command must belong to the chosen ECU.
            // With an explicit signal filter, a command elsewhere in the
            // file (e.g. the Leaf SOH on 0x79B) is used with its own
            // `hdr` as the CAN request id.
            let picked = if wanted.is_empty() {
                file.first_live_command(Some(ecu.request_id))
                    .map(|c| (c, ecu.request_id))
                    .or_else(|| {
                        file.live_command_matching(Some(ecu.request_id), &[])
                            .map(|c| (c, ecu.request_id))
                    })
                    .or_else(|| {
                        file.first_live_command(None)
                            .map(|c| (c, c.hdr.unwrap_or(ecu.request_id)))
                    })
                    .or_else(|| {
                        file.live_command_matching(None, &[])
                            .map(|c| (c, c.hdr.unwrap_or(ecu.request_id)))
                    })
            } else {
                file.live_command_matching(Some(ecu.request_id), &wanted)
                    .map(|c| (c, ecu.request_id))
                    .or_else(|| {
                        file.live_command_matching(None, &wanted)
                            .map(|c| (c, c.hdr.unwrap_or(ecu.request_id)))
                    })
            };
            let (command, fallback_request_id) = picked.ok_or_else(|| {
                Error::Protocol(format!(
                    "no live command for ECU 0x{:03X} in {path} (try: obdb {path})",
                    ecu.request_id
                ))
            })?;
            if parsed.mode == SafetyMode::RealWrite && command.mode == 0x2E {
                return Err(Error::Blocked(
                    "live-obdb 0x2E write is blocked in RealWrite mode; use write-did (mandatory read-before-write backup guard + voltage/RPM preflight)".into(),
                ));
            }
            let ids = imported_ids::resolve_obdb(
                command,
                fallback_request_id,
                &imported_overrides(parsed),
            );
            let samples = parse_samples(samples_raw)?;
            let mut transport = open_transport_with_ids(parsed, brand, ids)?;
            let mut client = make_client(&mut transport, parsed);
            apply_resolved_ids(&mut client, ids);
            let mut rows: Vec<String> = Vec::new();
            let signal_names: Vec<String>;

            if command.mode == 0x22 {
                let aligned: Vec<&openlaunch_core::obdb::ObdbSignal> = command
                    .signals
                    .iter()
                    .filter(|s| s.bit_len > 0 && s.bit_index % 8 == 0 && s.bit_len % 8 == 0)
                    .collect();
                let all_defs = command.to_signal_defs();
                let defs: Vec<SignalDef> = if wanted.is_empty() {
                    all_defs
                } else {
                    aligned
                        .iter()
                        .zip(all_defs.iter())
                        .filter(|(sig, def)| {
                            wanted.iter().any(|w| w == &sig.id || w == def.name)
                        })
                        .map(|(_, def)| *def)
                        .collect()
                };
                let bit_defs: Vec<BitSignalDef> = command
                    .to_bit_signal_defs()
                    .into_iter()
                    .filter(|d| wanted.is_empty() || wanted.iter().any(|w| w == d.name))
                    .collect();
                if defs.is_empty() && bit_defs.is_empty() {
                    return Err(Error::Protocol(format!(
                        "no convertible signals match in {path} (try: obdb {path})"
                    )));
                }
                let def_refs: Vec<&SignalDef> = defs.iter().collect();
                let bit_refs: Vec<&BitSignalDef> = bit_defs.iter().collect();
                for i in 0..samples {
                    sample_delay(parsed, i)?;
                    let readings =
                        signals::read_live_signals(&mut client, ids.request_id, &def_refs)?;
                    let mut items: Vec<String> = readings
                        .iter()
                        .map(|r| {
                            let value = if r.value.is_finite() {
                                format!("{}", r.value)
                            } else {
                                "null".to_string()
                            };
                            format!(
                                "{{\"did\":\"0x{:04X}\",\"name\":\"{}\",\"value\":{},\"unit\":\"{}\",\"text\":\"{}\",\"raw_value\":{}}}",
                                r.def.did,
                                esc(r.def.name),
                                value,
                                esc(r.def.unit),
                                esc(&r.text),
                                r.raw_value
                            )
                        })
                        .collect();
                    if !bit_refs.is_empty() {
                        if let Ok(bit_readings) = signals::read_live_bit_signals(
                            &mut client,
                            ids.request_id,
                            &bit_refs,
                        ) {
                            items.extend(bit_readings.iter().map(|r| {
                                let value = if r.value.is_finite() {
                                    format!("{}", r.value)
                                } else {
                                    "null".to_string()
                                };
                                format!(
                                    "{{\"did\":\"0x{:04X}\",\"name\":\"{}\",\"value\":{},\"unit\":\"{}\",\"text\":\"{}\",\"raw_value\":{}}}",
                                    r.def.did,
                                    esc(r.def.name),
                                    value,
                                    esc(r.def.unit),
                                    esc(&r.text),
                                    r.raw_value
                                )
                            }));
                        }
                    }
                    rows.push(format!(
                        "{{\"t_ms\":{},\"readings\":[{}]}}",
                        now_ms(),
                        items.join(",")
                    ));
                }
                signal_names = defs
                    .iter()
                    .map(|d| format!("\"{}\"", esc(d.name)))
                    .collect();
            } else {
                // Other service modes: one request per sample through
                // `obdb::read_live_command` (positive SID echo checked).
                signal_names = command
                    .signals
                    .iter()
                    .filter(|s| {
                        s.bit_len > 0
                            && s.bit_len <= 64
                            && (wanted.is_empty()
                                || wanted.iter().any(|w| w == &s.id || w == &s.name))
                    })
                    .map(|s| format!("\"{}\"", esc(&s.name)))
                    .collect();
                if signal_names.is_empty() {
                    return Err(Error::Protocol(format!(
                        "no convertible signals match in {path} (try: obdb {path})"
                    )));
                }
                for i in 0..samples {
                    sample_delay(parsed, i)?;
                    let readings = openlaunch_core::obdb::read_live_command(
                        &mut client,
                        ids.request_id,
                        command,
                    )?;
                    let items: Vec<String> = readings
                        .iter()
                        .filter(|r| {
                            wanted.is_empty()
                                || wanted.iter().any(|w| w == &r.id || w == &r.name)
                        })
                        .map(|r| {
                            let value = if r.value.is_finite() {
                                format!("{}", r.value)
                            } else {
                                "null".to_string()
                            };
                            format!(
                                "{{\"id\":\"{}\",\"name\":\"{}\",\"value\":{},\"unit\":\"{}\",\"text\":\"{}\",\"raw_value\":{}}}",
                                esc(&r.id),
                                esc(&r.name),
                                value,
                                esc(&r.unit),
                                esc(&r.text),
                                r.raw_value
                            )
                        })
                        .collect();
                    rows.push(format!(
                        "{{\"t_ms\":{},\"readings\":[{}]}}",
                        now_ms(),
                        items.join(",")
                    ));
                }
            }
            Ok(format!(
                "{{\"command\":\"live-obdb\",\"file\":\"{}\",\"brand\":\"{}\",\"mode\":\"{}\",\"provenance\":\"imported\",\"unconfirmed\":true,\"ecu\":\"{}\",\"request_id\":\"0x{:03X}\",\"response_id\":{},\"service\":\"0x{:02X}\",\"request\":\"{}\",\"did\":{},\"signals\":[{}],\"samples\":[{}]}}",
                esc(path),
                esc(brand.id),
                parsed.mode.as_str(),
                esc(ecu.name),
                ids.request_id,
                opt_hex_json(ids.response_id),
                command.mode,
                hex_spaced(&command.request_payload()),
                match command.did() {
                    Some(did) => format!("\"0x{did:04X}\""),
                    None => "null".to_string(),
                },
                signal_names.join(","),
                rows.join(",")
            ))
        }
        "run-odx" => {
            reject_imported_exec_in_real_write(parsed, "run-odx")?;
            let path = args
                .get(1)
                .ok_or_else(|| Error::Protocol(format!("missing ODX file path\n{USAGE}")))?;
            let db = load_odx_path(path)?;
            let brand = brand(args.get(2))?;
            let (_ecu_index, ecu) =
                select_imported_ecu(brand, args.get(3).map(String::as_str), parsed)?;
            let service_name = args
                .get(4)
                .ok_or_else(|| Error::Protocol(format!("missing service name\n{USAGE}")))?;
            let service = db
                .services
                .iter()
                .find(|s| {
                    s.short_name.eq_ignore_ascii_case(service_name) || s.id == *service_name
                })
                .ok_or_else(|| {
                    Error::Protocol(format!(
                        "unknown ODX service '{service_name}' in {path} (try: odx {path})"
                    ))
                })?;
            let action = match args.get(5) {
                Some(raw) => openlaunch_core::ddt4all_ecu::ServiceAction::parse(raw)
                    .ok_or_else(|| {
                        Error::Protocol(format!(
                            "unknown action '{raw}' (start|stop|results|template)"
                        ))
                    })?,
                None => openlaunch_core::ddt4all_ecu::ServiceAction::Template,
            };
            let ids = imported_ids::resolve_odx(&db, ecu.request_id, &imported_overrides(parsed));
            let mut transport = open_transport_with_ids(parsed, brand, ids)?;
            let mut client = make_client(&mut transport, parsed);
            apply_resolved_ids(&mut client, ids);
            let run = db.run_service(&mut client, service, ids.request_id, action)?;
            let readings: Vec<String> = run
                .readings
                .iter()
                .map(|r| {
                    format!(
                        "{{\"did\":\"0x{:04X}\",\"name\":\"{}\",\"value\":{},\"unit\":\"{}\",\"text\":\"{}\",\"raw_value\":{}}}",
                        r.did,
                        esc(&r.name),
                        match r.value {
                            Some(v) => format!("{v}"),
                            None => "null".to_string(),
                        },
                        esc(&r.unit),
                        esc(&r.text),
                        r.raw_value
                    )
                })
                .collect();
            Ok(format!(
                "{{\"command\":\"run-odx\",\"file\":\"{}\",\"ecu_name\":\"{}\",\"brand\":\"{}\",\"mode\":\"{}\",\"provenance\":\"imported\",\"unconfirmed\":true,\"ecu\":\"{}\",\"request_id\":\"0x{:03X}\",\"response_id\":{},\"service\":\"{}\",\"routine_id\":{},\"action\":\"{}\",\"status\":{},\"response\":\"{}\",\"readings\":[{}]}}",
                esc(path),
                esc(&db.ecu_name),
                esc(brand.id),
                parsed.mode.as_str(),
                esc(ecu.name),
                ids.request_id,
                opt_hex_json(ids.response_id),
                esc(&run.service_name),
                match run.routine_id {
                    Some(rid) => format!("\"0x{rid:04X}\""),
                    None => "null".to_string(),
                },
                run.action.as_str(),
                run.status,
                hex_spaced(&run.response),
                readings.join(",")
            ))
        }
        "odx" => {
            let path = args
                .get(1)
                .ok_or_else(|| Error::Protocol(format!("missing ODX file path\n{USAGE}")))?;
            let db = load_odx_path(path)?;
            let variants: Vec<String> = db
                .variants()
                .iter()
                .map(|v| {
                    format!(
                        "{{\"id\":\"{}\",\"name\":\"{}\",\"base\":{},\"parents\":{},\"excluded_services\":{},\"excluded_dops\":{}}}",
                        esc(&v.id),
                        esc(&v.short_name),
                        v.is_base,
                        v.parents.len(),
                        v.excluded_services.len(),
                        v.excluded_dops.len()
                    )
                })
                .collect();
            let variant_arg = args.get(2).map(|s| s.as_str());
            let db = match variant_arg {
                Some(name) => db.flatten_variant(name)?,
                None => db,
            };
            let services: Vec<String> = db
                .services
                .iter()
                .map(|s| {
                    format!(
                        "{{\"name\":\"{}\",\"semantic\":\"{}\",\"request\":\"{}\",\"responses\":{}}}",
                        esc(&s.short_name),
                        esc(&s.semantic),
                        esc(&s.request_ref),
                        s.response_refs.len()
                    )
                })
                .collect();
            let routines: Vec<String> = db
                .routine_services()
                .iter()
                .map(|(s, rid)| {
                    format!(
                        "{{\"name\":\"{}\",\"routine_id\":{}}}",
                        esc(&s.short_name),
                        match rid {
                            Some(v) => format!("\"0x{v:04X}\""),
                            None => "null".to_string(),
                        }
                    )
                })
                .collect();
            let dtc_dops: Vec<String> = db
                .dtc_dops
                .iter()
                .map(|dop| {
                    let dtcs: Vec<String> = dop
                        .dtcs
                        .iter()
                        .map(|d| {
                            format!(
                                "{{\"id\":\"{}\",\"short_name\":\"{}\",\"code\":\"{}\",\"trouble_code\":{},\"display_code\":{},\"text\":\"{}\",\"level\":{},\"is_temporary\":{}}}",
                                esc(&d.id),
                                esc(&d.short_name),
                                esc(&d.code()),
                                d.trouble_code,
                                match &d.display_code {
                                    Some(c) => format!("\"{}\"", esc(c)),
                                    None => "null".to_string(),
                                },
                                esc(&d.text),
                                match d.level {
                                    Some(l) => l.to_string(),
                                    None => "null".to_string(),
                                },
                                d.is_temporary
                            )
                        })
                        .collect();
                    format!(
                        "{{\"id\":\"{}\",\"name\":\"{}\",\"dtcs\":[{}]}}",
                        esc(&dop.id),
                        esc(&dop.short_name),
                        dtcs.join(",")
                    )
                })
                .collect();
            Ok(format!(
                "{{\"command\":\"odx\",\"file\":\"{}\",\"variant\":{},\"ecu_name\":\"{}\",\"variants\":[{}],\"data_objects\":{},\"requests\":{},\"responses\":{},\"services\":[{}],\"routines\":[{}],\"dtc_dops\":[{}]}}",
                esc(path),
                match variant_arg {
                    Some(name) => format!("\"{}\"", esc(name)),
                    None => "null".to_string(),
                },
                esc(&db.ecu_name),
                variants.join(","),
                db.data_objects.len(),
                db.requests.len(),
                db.responses.len(),
                services.join(","),
                routines.join(","),
                dtc_dops.join(",")
            ))
        }
        "odx-vehicle" => {
            let path = args
                .get(1)
                .ok_or_else(|| Error::Protocol(format!("missing ODX vehicle-info file path\n{USAGE}")))?;
            let input = std::fs::read_to_string(path)
                .map_err(|e| Error::Io(format!("read {path}: {e}")))?;
            let vi = openlaunch_core::odx::OdxVehicleInfo::parse(&input)?;
            let components: Vec<String> = vi
                .info_components
                .iter()
                .map(|c| {
                    format!(
                        "{{\"id\":\"{}\",\"type\":\"{}\",\"short_name\":\"{}\",\"long_name\":\"{}\"}}",
                        esc(&c.id),
                        esc(&c.component_type),
                        esc(&c.short_name),
                        esc(&c.long_name)
                    )
                })
                .collect();
            let pins: Vec<String> = vi
                .pins
                .iter()
                .map(|p| {
                    format!(
                        "{{\"id\":\"{}\",\"type\":\"{}\",\"short_name\":\"{}\",\"long_name\":\"{}\",\"pin_number\":{}}}",
                        esc(&p.id),
                        esc(&p.pin_type),
                        esc(&p.short_name),
                        esc(&p.long_name),
                        match p.pin_number {
                            Some(n) => n.to_string(),
                            None => "null".to_string(),
                        }
                    )
                })
                .collect();
            let physical: Vec<String> = vi
                .physical_links
                .iter()
                .map(|l| {
                    let refs: Vec<String> = l
                        .pin_refs
                        .iter()
                        .map(|r| format!("\"{}\"", esc(r)))
                        .collect();
                    format!(
                        "{{\"id\":\"{}\",\"type\":\"{}\",\"short_name\":\"{}\",\"long_name\":\"{}\",\"pin_refs\":[{}]}}",
                        esc(&l.id),
                        esc(&l.link_type),
                        esc(&l.short_name),
                        esc(&l.long_name),
                        refs.join(",")
                    )
                })
                .collect();
            let logical: Vec<String> = vi
                .logical_links
                .iter()
                .map(|l| {
                    let comparams: Vec<String> = l
                        .comparams
                        .iter()
                        .map(|c| {
                            format!(
                                "{{\"id_ref\":\"{}\",\"doc_ref\":\"{}\",\"value\":\"{}\"}}",
                                esc(&c.id_ref),
                                esc(&c.doc_ref),
                                esc(&c.value)
                            )
                        })
                        .collect();
                    format!(
                        "{{\"id\":\"{}\",\"type\":\"{}\",\"short_name\":\"{}\",\"long_name\":\"{}\",\"physical_link_ref\":\"{}\",\"protocol_ref\":\"{}\",\"base_variant_ref\":\"{}\",\"functional_group_ref\":\"{}\",\"comparams\":[{}]}}",
                        esc(&l.id),
                        esc(&l.link_type),
                        esc(&l.short_name),
                        esc(&l.long_name),
                        esc(&l.physical_link_ref),
                        esc(&l.protocol_ref),
                        esc(&l.base_variant_ref),
                        esc(&l.functional_group_ref),
                        comparams.join(",")
                    )
                })
                .collect();
            Ok(format!(
                "{{\"command\":\"odx-vehicle\",\"file\":\"{}\",\"id\":\"{}\",\"short_name\":\"{}\",\"long_name\":\"{}\",\"description\":\"{}\",\"revision_label\":\"{}\",\"state\":\"{}\",\"date\":\"{}\",\"tool\":\"{}\",\"info_components\":[{}],\"pins\":[{}],\"physical_links\":[{}],\"logical_links\":[{}],\"vehicle_verified\":false}}",
                esc(path),
                esc(&vi.id),
                esc(&vi.short_name),
                esc(&vi.long_name),
                esc(&vi.description),
                esc(&vi.revision_label),
                esc(&vi.state),
                esc(&vi.date),
                esc(&vi.tool),
                components.join(","),
                pins.join(","),
                physical.join(","),
                logical.join(",")
            ))
        }
        "lbl" => {
            use openlaunch_core::lbl::resolve_in_dir;
            let dir = args
                .get(1)
                .ok_or_else(|| Error::Protocol("lbl needs a label directory".into()))?;
            let part_number = args
                .get(2)
                .ok_or_else(|| Error::Protocol("lbl needs a part number".into()))?;
            let address = args.get(3).map(|s| s.as_str());
            let r = resolve_in_dir(dir, part_number, address)?;
            let blocks: Vec<String> = r
                .label
                .blocks
                .iter()
                .map(|b| {
                    let fields: Vec<String> = b
                        .fields
                        .iter()
                        .map(|f| {
                            let extra: Vec<String> =
                                f.extra.iter().map(|e| format!("\"{}\"", esc(e))).collect();
                            format!(
                                "{{\"field\":{},\"text\":\"{}\",\"extra\":[{}]}}",
                                f.field,
                                esc(&f.text),
                                extra.join(",")
                            )
                        })
                        .collect();
                    format!(
                        "{{\"block\":{},\"adaptation\":{},\"title\":{},\"fields\":[{}],\"summary\":\"{}\"}}",
                        b.block,
                        b.adaptation,
                        match b.title() {
                            Some(t) => format!("\"{}\"", esc(t)),
                            None => "null".to_string(),
                        },
                        fields.join(","),
                        esc(&b.summary())
                    )
                })
                .collect();
            let redirects: Vec<String> = r
                .label
                .redirects
                .iter()
                .map(|rd| {
                    let pats: Vec<String> = rd
                        .patterns
                        .iter()
                        .map(|p| format!("\"{}\"", esc(p)))
                        .collect();
                    format!(
                        "{{\"target\":\"{}\",\"patterns\":[{}]}}",
                        esc(&rd.target),
                        pats.join(",")
                    )
                })
                .collect();
            let chain: Vec<String> = r.chain.iter().map(|c| format!("\"{}\"", esc(c))).collect();
            Ok(format!(
                "{{\"command\":\"lbl\",\"dir\":\"{}\",\"part_number\":\"{}\",\"address\":{},\"file\":\"{}\",\"suffix\":{},\"redirected\":{},\"chain\":[{}],\"blocks\":[{}],\"redirects\":[{}]}}",
                esc(dir),
                esc(part_number),
                match address {
                    Some(a) => format!("\"{}\"", esc(a)),
                    None => "null".to_string(),
                },
                esc(&r.file),
                match &r.suffix {
                    Some(s) => format!("\"{}\"", esc(s)),
                    None => "null".to_string(),
                },
                r.redirected,
                chain.join(","),
                blocks.join(","),
                redirects.join(",")
            ))
        }
        "x431" => {
            let path = args.get(1).ok_or_else(|| {
                Error::Protocol(format!("missing .x431/.dzx file path\n{USAGE}"))
            })?;
            let max_rows = match args.get(2) {
                Some(raw) => Some(raw.parse::<usize>().map_err(|_| {
                    Error::Protocol(format!(
                        "bad max_rows '{raw}' (expected non-negative integer)"
                    ))
                })?),
                None => None,
            };
            let log = openlaunch_core::x431::read_x431_file(path)?;
            let limit = max_rows.unwrap_or(log.rows.len()).min(log.rows.len());
            let columns: Vec<String> = log
                .columns
                .iter()
                .map(|c| format!("\"{}\"", esc(c)))
                .collect();
            let rows: Vec<String> = log
                .rows
                .iter()
                .take(limit)
                .map(|row| {
                    let cells: Vec<String> = row
                        .iter()
                        .map(|cell| format!("\"{}\"", esc(cell)))
                        .collect();
                    format!("[{}]", cells.join(","))
                })
                .collect();
            Ok(format!(
                "{{\"command\":\"x431\",\"file\":\"{}\",\"column_count\":{},\"total_rows\":{},\"point_count\":{},\"columns\":[{}],\"rows\":[{}]}}",
                esc(path),
                log.column_count,
                log.rows.len(),
                log.point_values.len(),
                columns.join(","),
                rows.join(",")
            ))
        }
        "live-odx" => {
            let path = args
                .get(1)
                .ok_or_else(|| Error::Protocol(format!("missing ODX file path\n{USAGE}")))?;
            let db = load_odx_path(path)?;
            let brand = brand(args.get(2))?;
            let (_ecu_index, ecu) =
                select_imported_ecu(brand, args.get(3).map(String::as_str), parsed)?;
            let service_by_name = |name: &str| {
                db.services
                    .iter()
                    .find(|s| s.short_name.eq_ignore_ascii_case(name))
            };
            let (service, samples_raw) = match args.get(4) {
                Some(raw) if service_by_name(raw).is_some() => {
                    (service_by_name(raw).unwrap(), args.get(5))
                }
                Some(raw) if raw.parse::<u32>().is_ok() => (
                    db.services
                        .iter()
                        .find(|s| {
                            let (b, t) = db.service_signals(s);
                            !b.is_empty() || !t.is_empty()
                        })
                        .ok_or_else(|| {
                            Error::Protocol(format!(
                                "no service with convertible signals in {path}"
                            ))
                        })?,
                    args.get(4),
                ),
                Some(raw) => {
                    return Err(Error::Protocol(format!(
                        "unknown ODX service '{raw}' (try: odx {path})"
                    )))
                }
                None => (
                    db.services
                        .iter()
                        .find(|s| {
                            let (b, t) = db.service_signals(s);
                            !b.is_empty() || !t.is_empty()
                        })
                        .ok_or_else(|| {
                            Error::Protocol(format!(
                                "no service with convertible signals in {path}"
                            ))
                        })?,
                    None,
                ),
            };
            let (defs, bit_defs) = db.service_signals(service);
            let request = db.request_by_id(&service.request_ref).ok_or_else(|| {
                Error::Protocol(format!(
                    "service '{}' references unknown request '{}'",
                    service.short_name, service.request_ref
                ))
            })?;
            let payload = db.build_request_payload(request);
            if payload.is_empty() {
                return Err(Error::Protocol(format!(
                    "request '{}' has no parameters",
                    request.short_name
                )));
            }
            if parsed.mode == SafetyMode::RealWrite && payload.first() == Some(&0x2E) {
                return Err(Error::Blocked(
                    "live-odx 0x2E write is blocked in RealWrite mode; use write-did (mandatory read-before-write backup guard + voltage/RPM preflight)".into(),
                ));
            }
            let ids = imported_ids::resolve_odx(&db, ecu.request_id, &imported_overrides(parsed));
            let samples = parse_samples(samples_raw)?;
            let mut transport = open_transport_with_ids(parsed, brand, ids)?;
            let mut client = make_client(&mut transport, parsed);
            apply_resolved_ids(&mut client, ids);
            let mut rows: Vec<String> = Vec::new();
            let render_item = |did: u32, name: &str, value: f64, unit: &str, text: &str, raw: i64| {
                format!(
                    "{{\"did\":\"0x{:04X}\",\"name\":\"{}\",\"value\":{},\"unit\":\"{}\",\"text\":\"{}\",\"raw_value\":{}}}",
                    did,
                    esc(name),
                    if value.is_finite() {
                        format!("{value}")
                    } else {
                        "null".to_string()
                    },
                    esc(unit),
                    esc(text),
                    raw
                )
            };
            for i in 0..samples {
                sample_delay(parsed, i)?;
                // Send the service's own request payload and decode the
                // response (TEXTTABLE compu-methods included).
                let (_, response) = client.request_with_id(ids.request_id, &payload)?;
                let readings = db.decode_service_response(service, &response);
                let items: Vec<String> = readings
                    .iter()
                    .map(|r| {
                        render_item(
                            r.did as u32,
                            &r.name,
                            r.value.unwrap_or(f64::NAN),
                            &r.unit,
                            &r.text,
                            r.raw_value,
                        )
                    })
                    .collect();
                rows.push(format!(
                    "{{\"t_ms\":{},\"readings\":[{}]}}",
                    now_ms(),
                    items.join(",")
                ));
            }
            let signal_names: Vec<String> = defs
                .iter()
                .map(|d| format!("\"{}\"", esc(d.name)))
                .chain(bit_defs.iter().map(|d| format!("\"{}\"", esc(d.name))))
                .collect();
            let did_hex = defs
                .first()
                .map(|d| format!("\"0x{:04X}\"", d.did))
                .or_else(|| {
                    bit_defs
                        .first()
                        .map(|d| format!("\"0x{:04X}\"", d.did))
                })
                .unwrap_or_else(|| "null".to_string());
            Ok(format!(
                "{{\"command\":\"live-odx\",\"file\":\"{}\",\"ecu_name\":\"{}\",\"brand\":\"{}\",\"mode\":\"{}\",\"provenance\":\"imported\",\"unconfirmed\":true,\"ecu\":\"{}\",\"request_id\":\"0x{:03X}\",\"response_id\":{},\"service\":\"{}\",\"did\":{},\"signals\":[{}],\"samples\":[{}]}}",
                esc(path),
                esc(&db.ecu_name),
                esc(brand.id),
                parsed.mode.as_str(),
                esc(ecu.name),
                ids.request_id,
                opt_hex_json(ids.response_id),
                esc(&service.short_name),
                did_hex,
                signal_names.join(","),
                rows.join(",")
            ))
        }
        "service-catalog" => {
            let path = args
                .get(1)
                .ok_or_else(|| Error::Protocol(format!("missing ECU file path\n{USAGE}")))?;
            let input = std::fs::read_to_string(path)
                .map_err(|e| Error::Io(format!("read {path}: {e}")))?;
            if is_odx(&input) {
                let db = openlaunch_core::odx::OdxDatabase::parse(&input)?;
                let list: Vec<String> = db
                    .routine_services()
                    .iter()
                    .map(|(s, rid)| {
                        let sent = db
                            .request_by_id(&s.request_ref)
                            .map(|r| db.build_request_payload(r))
                            .unwrap_or_default();
                        let (b, t) = db.service_signals(s);
                        let category = if s.semantic.is_empty() {
                            "routine".to_string()
                        } else {
                            s.semantic.to_ascii_lowercase()
                        };
                        format!(
                            "{{\"name\":\"{}\",\"source\":\"odx\",\"category\":\"{}\",\"routine_id\":{},\"sent_bytes\":\"{}\",\"received\":{}}}",
                            esc(&s.short_name),
                            esc(&category),
                            match rid {
                                Some(v) => format!("\"0x{v:04X}\""),
                                None => "null".to_string(),
                            },
                            hex_spaced(&sent),
                            b.len() + t.len()
                        )
                    })
                    .collect();
                return Ok(format!(
                    "{{\"command\":\"service-catalog\",\"file\":\"{}\",\"source\":\"odx\",\"ecu_name\":\"{}\",\"protocol\":\"ODX-D\",\"count\":{},\"services\":[{}]}}",
                    esc(path),
                    esc(&db.ecu_name),
                    list.len(),
                    list.join(",")
                ));
            }
            let db = load_ecu_db(&input)?;
            let services = db.service_requests();
            let list: Vec<String> = services
                .iter()
                .map(|s| {
                    format!(
                        "{{\"name\":\"{}\",\"source\":\"ddt4all\",\"category\":\"{}\",\"routine_id\":{},\"sent_bytes\":\"{}\",\"received\":{}}}",
                        esc(&s.request.name),
                        s.category,
                        match s.routine_id {
                            Some(rid) => format!("\"0x{rid:04X}\""),
                            None => "null".to_string(),
                        },
                        hex_spaced(&s.request.sent_bytes),
                        s.request.received_items.len()
                    )
                })
                .collect();
            Ok(format!(
                "{{\"command\":\"service-catalog\",\"file\":\"{}\",\"source\":\"ddt4all\",\"ecu_name\":\"{}\",\"protocol\":\"{}\",\"count\":{},\"services\":[{}]}}",
                esc(path),
                esc(&db.meta.name),
                esc(&db.meta.protocol),
                list.len(),
                list.join(",")
            ))
        }
        "ddt4all-ecu" => {
            let path = args
                .get(1)
                .ok_or_else(|| Error::Protocol(format!("missing ECU XML path\n{USAGE}")))?;
            let input = std::fs::read_to_string(path)
                .map_err(|e| Error::Io(format!("read {path}: {e}")))?;
            let db = load_ecu_db(&input)?;
            let opt_u32 = |v: Option<u32>| match v {
                Some(n) => format!("{n}"),
                None => "null".to_string(),
            };
            let opt_hex = |v: Option<u32>| match v {
                Some(n) => format!("\"0x{n:X}\""),
                None => "null".to_string(),
            };
            let projects: Vec<String> = db
                .meta
                .projects
                .iter()
                .map(|p| format!("\"{}\"", esc(p)))
                .collect();
            let autoidents: Vec<String> = db
                .meta
                .autoidents
                .iter()
                .map(|a| {
                    format!(
                        "{{\"diag_version\":\"{}\",\"supplier\":\"{}\",\"soft\":\"{}\",\"version\":\"{}\"}}",
                        esc(&a.diag_version),
                        esc(&a.supplier),
                        esc(&a.soft),
                        esc(&a.version)
                    )
                })
                .collect();
            let kw = |v: Option<u32>| match v {
                Some(n) => format!("\"0x{n:02X}\""),
                None => "null".to_string(),
            };
            let data_list: Vec<String> = db
                .data
                .iter()
                .map(|d| {
                    format!(
                        "{{\"name\":\"{}\",\"unit\":\"{}\",\"bytescount\":{},\"bitscount\":{},\"signed\":{},\"scaled\":{},\"scale\":{},\"offset\":{},\"ascii\":{},\"binary\":{},\"lists\":{}}}",
                        esc(&d.name),
                        esc(&d.unit),
                        d.bytescount,
                        d.bitscount,
                        d.signed,
                        d.scaled,
                        d.scale(),
                        d.signal_offset(),
                        d.bytes_ascii,
                        d.binary,
                        d.lists.len()
                    )
                })
                .collect();
            let requests: Vec<String> = db
                .requests
                .iter()
                .map(|r| {
                    let resolved = db.resolve_request(r);
                    let signals: Vec<String> = resolved
                        .iter()
                        .filter(|x| x.signal.is_some())
                        .map(|x| format!("\"{}\"", esc(&x.data.name)))
                        .collect();
                    format!(
                        "{{\"name\":\"{}\",\"did\":{},\"sent_bytes\":\"{}\",\"received\":{},\"signals\":[{}],\"manual_send\":{}}}",
                        esc(&r.name),
                        match r.read_did() {
                            Some(did) => format!("\"0x{did:04X}\""),
                            None => "null".to_string(),
                        },
                        esc(&r.sent_bytes_raw),
                        r.received_items.len(),
                        signals.join(","),
                        r.manual_send
                    )
                })
                .collect();
            Ok(format!(
                "{{\"command\":\"ddt4all-ecu\",\"file\":\"{}\",\"name\":\"{}\",\"protocol\":\"{}\",\"send_id\":{},\"recv_id\":{},\"baudrate\":{},\"endianness\":\"{}\",\"func_name\":\"{}\",\"func_addr\":{},\"kw1\":{},\"kw2\":{},\"fastinit\":{},\"projects\":[{}],\"autoidents\":[{}],\"data_count\":{},\"request_count\":{},\"data\":[{}],\"requests\":[{}]}}",
                esc(path),
                esc(&db.meta.name),
                esc(&db.meta.protocol),
                opt_hex(db.meta.send_id),
                opt_hex(db.meta.recv_id),
                opt_u32(db.meta.baudrate),
                db.endianness.as_str(),
                esc(&db.meta.func_name),
                opt_u32(db.meta.func_addr),
                kw(db.meta.kw1),
                kw(db.meta.kw2),
                db.meta.fastinit,
                projects.join(","),
                autoidents.join(","),
                data_list.len(),
                requests.len(),
                data_list.join(","),
                requests.join(",")
            ))
        }
        "ddt4all-list" => {
            let db = read_ddt4all(args)?;
            let filter = args.get(2).map(|s| s.to_lowercase());
            let projects: Vec<&Ddt4allProject> = db
                .find("")
                .into_iter()
                .filter(|p| match &filter {
                    Some(f) => {
                        p.name.to_lowercase().contains(f) || p.code.to_lowercase().contains(f)
                    }
                    None => true,
                })
                .collect();
            let list: Vec<String> = projects
                .iter()
                .map(|p| {
                    format!(
                        "{{\"code\":\"{}\",\"name\":\"{}\",\"ecus\":{}}}",
                        esc(&p.code),
                        esc(&p.name),
                        p.ecus().len()
                    )
                })
                .collect();
            Ok(format!(
                "{{\"command\":\"ddt4all-list\",\"count\":{},\"projects\":[{}]}}",
                list.len(),
                list.join(",")
            ))
        }
        "ddt4all-ecus" => {
            let db = read_ddt4all(args)?;
            let query = args
                .get(2)
                .ok_or_else(|| Error::Protocol(format!("missing project code or name\n{USAGE}")))?;
            let project = resolve_project(&db, query)?;
            let ecus: Vec<String> = project
                .ecus()
                .iter()
                .map(|e| {
                    let doip = match e.doip {
                        Some(v) => v.to_string(),
                        None => "null".to_string(),
                    };
                    let key_width = if e.key <= 0xFF {
                        2
                    } else if e.key <= 0xFFF {
                        3
                    } else {
                        4
                    };
                    let key = format!("0x{:0width$X}", e.key, width = key_width);
                    format!(
                        "{{\"key\":\"{}\",\"name\":\"{}\",\"description\":\"{}\",\"request_id\":{},\"response_id\":{},\"request_id_ext\":{},\"response_id_ext\":{},\"doip\":{}}}",
                        key,
                        esc(&e.name),
                        esc(&e.description),
                        opt_hex(e.request_id, 3),
                        opt_hex(e.response_id, 3),
                        opt_hex(e.request_id_ext, 8),
                        opt_hex(e.response_id_ext, 8),
                        doip
                    )
                })
                .collect();
            Ok(format!(
                "{{\"command\":\"ddt4all-ecus\",\"project\":{{\"code\":\"{}\",\"name\":\"{}\"}},\"count\":{},\"ecus\":[{}]}}",
                esc(&project.code),
                esc(&project.name),
                ecus.len(),
                ecus.join(",")
            ))
        }
        other => Err(Error::Protocol(format!("unknown command '{other}'\n{USAGE}"))),
    }
}

/// Interactive terminal: read command lines from stdin and dispatch each
/// through the normal command runner with the base flags (mode/transport)
/// fixed at launch. Lines are split on whitespace (no quoting in v1);
/// `exit`/`quit` or EOF ends the session. Each line opens its own
/// transport, matching one-shot command semantics.
fn repl(base: &Parsed) -> Result<()> {
    use std::io::{IsTerminal, Write};
    let stdin = std::io::stdin();
    let interactive = stdin.is_terminal();
    let mut out = std::io::stdout();
    if interactive {
        writeln!(
            out,
            "openlaunch-tr repl — one command per line, 'exit' to quit (global flags like --mode go before 'repl')"
        )
        .map_err(|e| Error::Io(e.to_string()))?;
        out.flush().map_err(|e| Error::Io(e.to_string()))?;
    }
    repl_loop(stdin.lock(), &mut out, base, interactive);
    Ok(())
}

fn repl_loop<R: std::io::BufRead, W: std::io::Write>(
    input: R,
    out: &mut W,
    base: &Parsed,
    prompt: bool,
) -> usize {
    let mut executed = 0usize;
    for line in input.lines() {
        let Ok(line) = line else { break };
        if prompt {
            let _ = write!(out, "> ");
            let _ = out.flush();
        }
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if trimmed == "exit" || trimmed == "quit" {
            break;
        }
        let tokens: Vec<String> =
            trimmed.split_whitespace().map(|s| s.to_string()).collect();
        if tokens.is_empty() {
            continue;
        }
        let mut line_parsed = base.clone();
        line_parsed.args = tokens;
        executed += 1;
        match run(&line_parsed) {
            Ok(text) => {
                let _ = writeln!(out, "{text}");
            }
            Err(Error::Raw(text)) => {
                let _ = writeln!(out, "{text}");
            }
            Err(e) => {
                let _ = writeln!(out, "{{\"error\":\"{}\"}}", esc(&e.to_string()));
            }
        }
        let _ = out.flush();
    }
    executed
}

const WEB_HTML: &str = r##"<!DOCTYPE html>
<html lang="en"><head><meta charset="utf-8">
<title>OpenLaunch-TR</title>
<style>
body{font-family:system-ui,sans-serif;background:#111;color:#eee;margin:20px}
h1{font-size:20px} button{margin:3px;padding:7px 12px;border-radius:6px;border:1px solid #555;background:#222;color:#eee;cursor:pointer}
button:hover{background:#345} select,input{padding:6px;border-radius:6px;background:#222;color:#eee;border:1px solid #555}
pre{background:#000;border:1px solid #333;border-radius:8px;padding:12px;white-space:pre-wrap;word-break:break-word;max-height:55vh;overflow:auto}
#chart{display:block;background:#000;border:1px solid #333;border-radius:8px;margin:8px 0}
.row{margin:8px 0}
hr{border:0;border-top:1px solid #333;margin:14px 0}
h2{font-size:16px;margin:10px 0}
h3{font-size:14px;margin:12px 0 6px}
.warn{background:#5a1e1e;border:1px solid #c62828;color:#ffcdd2;padding:8px 10px;border-radius:6px;margin:8px 0;font-weight:600}
.badge{display:inline-block;font-size:11px;padding:2px 6px;border-radius:4px;border:1px solid #555;background:#222;color:#ccc;margin:0 4px 2px 0}
.badge.tr{background:#1b3a2b;border-color:#2e7d32;color:#a5d6a7}
.badge.unverified{background:#4a2c12;border-color:#ef6c00;color:#ffcc80}
.badge.conf-backfill{background:#3b2f00;border-color:#f9a825;color:#ffe082}
.badge.conf-multi{background:#103a2a;border-color:#2e7d32;color:#a5d6a7}
.badge.conf-other{background:#2a2440;border-color:#7e57c2;color:#d1c4e9}
.badge.conf-default{background:#222;border-color:#555;color:#ccc}
.trbox{background:#12261d;border:1px solid #2e7d32;border-left:4px solid #43a047;border-radius:6px;padding:6px 8px}
.trbox .trtitle{font-weight:600;color:#c8e6c9;margin-bottom:2px}
.trdesc{background:#1b3a2b;border:1px solid #2e7d32;border-radius:4px;padding:4px 6px;color:#e8f5e9;font-weight:600;line-height:1.35}
.endesc{color:#bbb}
.unverifiedNotice{border-left:5px solid #ef6c00}
table.ures{width:100%;border-collapse:collapse;margin:8px 0}
table.ures th,table.ures td{border:1px solid #333;padding:6px;vertical-align:top;text-align:left;font-size:13px}
table.ures th{background:#1a1a1a;color:#bbb}
.statusgrid{display:grid;grid-template-columns:repeat(auto-fit,minmax(150px,1fr));gap:6px;margin:8px 0}
.stat{background:#000;border:1px solid #333;border-radius:6px;padding:6px 8px}
.statk{font-size:11px;color:#999}
.statv{font-size:14px;font-weight:600;word-break:break-word}
</style></head><body>
<h1>OpenLaunch-TR</h1>
<div class="row">Brand <select id="brand"></select>
Mode <span id="mode">__OPENLAUNCH_MODE__</span></div>
<div class="row" id="buttons"></div>
<div class="row"><input id="cmd" size="60" placeholder="custom command, e.g. read-dtc renault 0">
<button id="run">Run</button></div>
<div class="row">Macro <select id="macroSel">
<option value="oil_reset.json">oil_reset.json</option>
<option value="coding_write.json">coding_write.json</option>
<option value="obd_read.json">obd_read.json</option>
<option value="routine_echo.json">routine_echo.json</option></select>
<button id="runMacro">Run macro</button></div>
<div class="row">ECU file <input id="ecufile" size="42" placeholder="data/ddt4all/ecu-json/EMS3125.json">
Request <input id="reqname" size="24" placeholder="request/service name (run-file/run-odx)">
<button id="btnCatalog">Service catalog</button>
<button id="btnRunFile">Run request</button>
<button id="btnFunctionFile">Function-file start</button>
<button id="btnLiveFile">Live-file</button>
<button id="btnObdb">OBDb summary</button>
<button id="btnLiveObdb">Live-OBDb</button>
<button id="btnOdx">ODX summary</button>
<button id="btnRunOdx">Run ODX service</button>
<button id="btnLiveOdx">Live-ODX</button></div>
<div class="row">Actuate <select id="actSel">
<option value="horn">horn</option>
<option value="cooling-fan">cooling-fan</option>
<option value="fuel-pump">fuel-pump</option>
<option value="ac-clutch">ac-clutch</option>
<option value="headlamp-low">headlamp-low</option>
<option value="wiper">wiper</option></select>
<input id="actVal" size="10" value="on" placeholder="on|off|0..100">
<button id="btnActuate">Actuate</button>
<button id="btnHtml">HTML report</button></div>
<div class="row"><canvas id="chart" width="760" height="220"></canvas></div>
<hr>
<h2>Birleşik Arama &amp; Veri Durumu / Unified Search &amp; Data Status</h2>
<section id="unifiedPanel">
<div id="unifiedUnverified" class="warn unverifiedNotice" role="alert">Doğrulanmamış veri / Unverified data — vehicle_verified: false — tüm kayıtlar gerçek araçta doğrulanmadı / all records require real-vehicle verification</div>
<div class="row">
<input id="unifiedQuery" size="36" placeholder="Ara / Search: P0100, oxygen sensor, PROXI...">
<input id="unifiedBrand" list="unifiedBrandList" size="14" placeholder="marka / brand (vag, fiat, psa, mb...)">
<datalist id="unifiedBrandList">
<option value="vag"></option>
<option value="volkswagen"></option>
<option value="audi"></option>
<option value="skoda"></option>
<option value="seat"></option>
<option value="cupra"></option>
<option value="opel"></option>
<option value="gm"></option>
<option value="fiat"></option>
<option value="alfaromeo"></option>
<option value="psa"></option>
<option value="peugeot"></option>
<option value="citroen"></option>
<option value="mb"></option>
<option value="mercedes"></option>
<option value="renault"></option>
<option value="dacia"></option>
<option value="bmw"></option>
<option value="ford"></option>
<option value="toyota"></option>
<option value="nissan"></option>
</datalist>
<select id="unifiedKind">
<option value="all">all</option>
<option value="dtc">dtc</option>
<option value="did">did</option>
<option value="ecu">ecu</option>
<option value="coding">coding</option>
<option value="can">can</option>
<option value="manual">manual</option>
<option value="routine">routine</option>
<option value="seedkey">seedkey</option>
</select>
<button id="btnUnifiedSearch">Ara / Search</button>
<button id="btnUnifiedRefresh">Yenile / Refresh</button>
</div>
<div id="unifiedWarning" class="warn" style="display:none"></div>
<div class="row" id="unifiedMeta"></div>
<div id="unifiedResults"></div>
<h3>Veri Durumu / Data Status <span class="badge unverified">vehicle_verified: false</span></h3>
<div id="unifiedStatus">Loading data status...</div>
</section>
<h2>DB ECU Topolojisi &amp; DB Canlı Veri / DB Topology &amp; Live Data</h2>
<section id="dbTopoPanel">
<div class="warn unverifiedNotice" role="alert">Salt-okunur / read-only — vehicle_verified:false — DB topolojisi ve canlı veri yalnızca okuma yapar (0x22/0x21), yazma yoktur / no writes</div>
<div class="row">
<input id="dbBrand" size="14" value="vag" placeholder="marka / brand (vag, fiat, alfa...)">
<button id="btnDbFromDbScan" title="DB ECU topolojisi ile read-only tarama: scan --from-db">DB Topoloji ile Tara (scan --from-db)</button>
<button id="btnDbLive" title="Salt-okunur 0x22/0x21 canlı veri: live-db">DB Canlı Veri (live-db)</button>
<input id="dbLiveQuery" size="16" value="F190" placeholder="DID hex / PID (F190, rpm...)">
<button id="btnDbTopology">DB Topolojisini Göster</button>
</div>
<pre id="dbTopoOut">DB topolojisi yüklenmedi / not loaded (salt-okunur / read-only, vehicle_verified:false)</pre>
</section>
<pre id="out">Loading brands...</pre>
<script>
const $=id=>document.getElementById(id);
const AUTH_TOKEN="__OPENLAUNCH_TOKEN__";
function authHeaders(){const h={'Content-Type':'application/json'};if(AUTH_TOKEN)h['X-OpenLaunch-Token']=AUTH_TOKEN;return h;}
const SERIES_COLORS=['#4fc3f7','#ffb74d','#81c784','#e57373','#ba68c8','#ffd54f','#4db6ac','#f06292'];
function collectSeries(out){
  const samples=(out&&Array.isArray(out.samples))?out.samples:[];
  const series=[],index=new Map();
  for(const s of samples){
    const rs=(s&&Array.isArray(s.readings))?s.readings:[];
    for(const r of rs){
      if(typeof r.value!=='number'||!isFinite(r.value))continue;
      const label=(r.name||r.id||r.pid||'value')+(r.unit?' ('+r.unit+')':'');
      let e=index.get(label);
      if(!e){e={label:label,values:[]};index.set(label,e);series.push(e);}
      e.values.push(r.value);
    }
  }
  return series;
}
function renderChart(out){
  const cv=$('chart'); if(!cv||!cv.getContext)return;
  const ctx=cv.getContext('2d'); if(!ctx)return;
  const W=cv.width,H=cv.height;
  ctx.clearRect(0,0,W,H);
  ctx.font='12px system-ui,sans-serif';
  const series=collectSeries(out).filter(s=>s.values.length>=2);
  if(!series.length){
    ctx.fillStyle='#666';
    ctx.fillText('No multi-sample live series yet - run OBD live / Live signals',14,26);
    return;
  }
  const pad={l:56,r:14,t:14,b:44};
  const w=W-pad.l-pad.r,h=H-pad.t-pad.b;
  const n=Math.max.apply(null,series.map(s=>s.values.length));
  const x=i=>pad.l+(n<=1?0:w*i/(n-1));
  for(const s of series){
    let lo=Math.min.apply(null,s.values),hi=Math.max.apply(null,s.values);
    if(hi===lo){const d=Math.max(Math.abs(lo)*0.05,0.5);lo-=d;hi+=d;}
    s.scale={lo:lo,hi:hi};
  }
  const y=(s,v)=>pad.t+h*(1-(v-s.scale.lo)/(s.scale.hi-s.scale.lo));
  ctx.strokeStyle='#333';ctx.lineWidth=1;
  for(let k=0;k<=2;k++){
    const yy=pad.t+h*k/2;
    ctx.beginPath();ctx.moveTo(pad.l,yy);ctx.lineTo(pad.l+w,yy);ctx.stroke();
  }
  ctx.fillStyle='#888';
  if(series.length===1){
    const s=series[0];
    ctx.fillText(s.scale.hi.toFixed(1),4,pad.t+4);
    ctx.fillText(((s.scale.hi+s.scale.lo)/2).toFixed(1),4,pad.t+h/2+4);
    ctx.fillText(s.scale.lo.toFixed(1),4,pad.t+h+4);
  }else{
    ctx.fillText('per-series scale',4,pad.t+10);
  }
  ctx.fillText('0',pad.l-4,pad.t+h+14);
  ctx.fillText(String(n-1),pad.l+w-8,pad.t+h+14);
  series.forEach((s,si)=>{
    const color=SERIES_COLORS[si%SERIES_COLORS.length];
    ctx.strokeStyle=color;ctx.lineWidth=2;
    ctx.beginPath();
    s.values.forEach((v,i)=>{const px=x(i),py=y(s,v);if(i===0)ctx.moveTo(px,py);else ctx.lineTo(px,py);});
    ctx.stroke();
    if(s.values.length<=20){
      ctx.fillStyle=color;
      s.values.forEach((v,i)=>{ctx.beginPath();ctx.arc(x(i),y(s,v),2.5,0,Math.PI*2);ctx.fill();});
    }
    const lx=pad.l+si*175,ly=H-8;
    ctx.fillStyle=color;ctx.fillRect(lx,ly-9,10,10);
    ctx.fillStyle='#ddd';
    const last=s.values[s.values.length-1];
    ctx.fillText(s.label.slice(0,20)+' '+last,lx+14,ly);
  });
}
function clearNode(node){while(node&&node.firstChild)node.removeChild(node.firstChild);}
function makeNode(tag,cls,text){const n=document.createElement(tag);if(cls)n.className=cls;if(text!==undefined&&text!==null)n.textContent=String(text);return n;}
function authGet(url){return fetch(url,{method:'GET',headers:authHeaders()});}
function renderStaleWarning(warning){
  const box=$('unifiedWarning'); if(!box)return;
  if(warning){box.textContent='stale_data_warning: '+String(warning);box.style.display='block';}
  else{box.textContent='';box.style.display='none';}
}
function confidenceBadge(conf){
  const c=String(conf||'').trim();
  let cls='conf-default',label='bilinmiyor / unknown',hint='confidence not provided';
  if(c==='generic_sae_tr_backfill'){cls='conf-backfill';label='SAE TR geri-doldurma';hint='generic_sae_tr_backfill: generic SAE J2012 Turkish description backfilled onto this row (not vehicle-verified)';}
  else if(c==='multi_source_confirmed'){cls='conf-multi';label='Çok kaynaklı / multi-source';hint='multi_source_confirmed: confirmed across multiple sources (still not vehicle-verified)';}
  else if(c==='auto_glossary_tr'){cls='conf-other';label='Otomatik sözlük / auto glossary';hint='auto_glossary_tr: automatic Turkish glossary translation';}
  else if(c){cls='conf-other';label='Diğer / other';hint='confidence tier: '+c;}
  const badge=makeNode('span','badge '+cls,label+(c?' ['+c+']':''));
  badge.title=hint+(c?' — raw confidence: '+c:'');
  return badge;
}
function unverifiedBadge(flag){
  const isUnverified=(flag===false);
  const badge=makeNode('span','badge unverified',isUnverified?'Doğrulanmamış / Unverified — vehicle_verified: false':'vehicle_verified: '+String(flag));
  badge.title=isUnverified?'Doğrulanmamış veri / Unverified data — vehicle_verified: false (gerçek araçta doğrulanmadı / not verified on a real vehicle)':'vehicle_verified: '+String(flag);
  return badge;
}
function statCard(label,value){
  const card=makeNode('div','stat');
  card.appendChild(makeNode('div','statk',label));
  card.appendChild(makeNode('div','statv',value===undefined||value===null?'-':value));
  return card;
}
function renderUnifiedStatus(d){
  const box=$('unifiedStatus'); if(!box)return;
  clearNode(box);
  renderStaleWarning(d.stale_data_warning);
  const meta=makeNode('div','row');
  meta.appendChild(unverifiedBadge(d.vehicle_verified));
  box.appendChild(meta);
  const l=d.ledger||{}, f=d.freshness||{};
  const grid=makeNode('div','statusgrid');
  const items=[
    ['total_rows',d.total_rows],
    ['ledger.total',l.total],
    ['ledger.in_sqlite',l.in_sqlite],
    ['ledger.attached_sqlite',l.attached_sqlite],
    ['ledger.external_tool',l.external_tool],
    ['ledger.no_usable_data',l.no_usable_data],
    ['ledger.unlinked_data',l.unlinked_data],
    ['ledger.all_reconciled',l.all_reconciled],
    ['freshness.stale',f.stale],
    ['freshness.disk_dataset_count',f.disk_dataset_count],
    ['freshness.ledger_dataset_count',f.ledger_dataset_count],
    ['freshness.new_datasets',Array.isArray(f.new_datasets)?f.new_datasets.length:0],
    ['freshness.modified_datasets',Array.isArray(f.modified_datasets)?f.modified_datasets.length:0],
    ['freshness.missing_datasets',Array.isArray(f.missing_datasets)?f.missing_datasets.length:0],
    ['freshness.has_warning',f.has_warning]
  ];
  for(const it of items) grid.appendChild(statCard(it[0],it[1]));
  box.appendChild(grid);
  const parts=[];
  if(Array.isArray(f.new_datasets)&&f.new_datasets.length) parts.push('new: '+f.new_datasets.join(', '));
  if(Array.isArray(f.modified_datasets)&&f.modified_datasets.length) parts.push('modified: '+f.modified_datasets.join(', '));
  if(Array.isArray(f.missing_datasets)&&f.missing_datasets.length) parts.push('missing: '+f.missing_datasets.join(', '));
  if(d.db_path) parts.push('db_path: '+String(d.db_path));
  if(parts.length) box.appendChild(makeNode('div','row',parts.join(' | ')));
}
function renderUnifiedResults(d){
  const box=$('unifiedResults'); if(!box)return;
  clearNode(box);
  const meta=$('unifiedMeta');
  clearNode(meta);
  meta.appendChild(makeNode('span','badge',(d.count==null?0:d.count)+' sonuç / results'));
  meta.appendChild(unverifiedBadge(false));
  if(d.kind) meta.appendChild(makeNode('span','badge','kind: '+String(d.kind)));
  if(d.brand) meta.appendChild(makeNode('span','badge','brand: '+String(d.brand)));
  if(d.stale_data_warning) renderStaleWarning(d.stale_data_warning);
  const rows=Array.isArray(d.results)?d.results:[];
  if(!rows.length){box.appendChild(makeNode('div','row','Sonuç yok / No results'));return;}
  const table=document.createElement('table'); table.className='ures';
  const thead=document.createElement('thead'); const hr=document.createElement('tr');
  for(const h of ['Tür / Kind','Kod / ID','Marka / Brand','Başlık / Title','Açıklama / Description','Türkçe / TR','Kaynak / Güven','Doğrulama']){
    const th=document.createElement('th'); th.textContent=h; hr.appendChild(th);
  }
  thead.appendChild(hr); table.appendChild(thead);
  const tbody=document.createElement('tbody');
  for(const r of rows){
    const tr=document.createElement('tr');
    tr.appendChild(makeNode('td','',r.kind||''));
    tr.appendChild(makeNode('td','',r.identifier||''));
    tr.appendChild(makeNode('td','',r.brand||''));
    tr.appendChild(makeNode('td','',r.title||''));
    tr.appendChild(makeNode('td','endesc',r.description||''));
    const trCell=document.createElement('td');
    const trDesc=String(r.description_tr||'').trim();
    const trTitle=String(r.title_tr||'').trim();
    if(trDesc||trTitle){
      const trBox=makeNode('div','trbox');
      trBox.title='Türkçe açıklama / Turkish description (title_tr/description_tr)';
      trBox.appendChild(makeNode('span','badge tr','TR'));
      if(trTitle) trBox.appendChild(makeNode('div','trtitle',trTitle));
      if(trDesc) trBox.appendChild(makeNode('div','trdesc',trDesc));
      trCell.appendChild(trBox);
    } else {
      trCell.textContent='-';
    }
    tr.appendChild(trCell);
    const srcCell=document.createElement('td');
    if(r.source) srcCell.appendChild(makeNode('div','',r.source));
    srcCell.appendChild(confidenceBadge(r.confidence));
    tr.appendChild(srcCell);
    const vCell=document.createElement('td');
    vCell.appendChild(unverifiedBadge(r.vehicle_verified));
    tr.appendChild(vCell);
    tbody.appendChild(tr);
  }
  table.appendChild(tbody); box.appendChild(table);
}
function unifiedSearchParams(){
  const p=new URLSearchParams();
  p.set('q',($('unifiedQuery')?.value||'').trim());
  const brand=($('unifiedBrand')?.value||'').trim();
  if(brand) p.set('brand',brand);
  const kind=($('unifiedKind')?.value||'all').trim();
  if(kind&&kind!=='all') p.set('kind',kind);
  p.set('limit','20');
  return p;
}
async function unifiedSearch(){
  const q=($('unifiedQuery')?.value||'').trim();
  if(!q){$('unifiedMeta').textContent='Arama sorgusu girin / Enter a search query';clearNode($('unifiedResults'));return;}
  $('unifiedMeta').textContent='Aranıyor... / Searching...';
  clearNode($('unifiedResults'));
  try{
    const r=await authGet('/api/unified/search?'+unifiedSearchParams().toString());
    let d; try{d=await r.json();}catch(_){d={ok:false,error:'HTTP '+r.status};}
    if(!r.ok||!d.ok){$('unifiedMeta').textContent='Hata / Error: '+(d.error||r.status);return;}
    renderUnifiedResults(d);
  }catch(e){$('unifiedMeta').textContent='Hata / Error: '+String(e);}
}
async function unifiedStatus(){
  const box=$('unifiedStatus'); if(!box)return;
  box.textContent='Yükleniyor... / Loading...';
  try{
    const r=await authGet('/api/unified/status');
    let d; try{d=await r.json();}catch(_){d={ok:false,error:'HTTP '+r.status};}
    if(!r.ok||!d.ok){clearNode(box);box.textContent='Hata / Error: '+(d.error||r.status);return;}
    renderUnifiedStatus(d);
  }catch(e){clearNode(box);box.textContent='Hata / Error: '+String(e);}
}
function dbBrandValue(){
  const raw=($('dbBrand')?.value||'').trim();
  return raw||'vag';
}
async function dbTopology(){
  const out=$('dbTopoOut'); if(!out)return;
  out.textContent='Yükleniyor... / Loading...';
  const brand=dbBrandValue();
  try{
    const r=await authGet('/api/unified/topology?brand='+encodeURIComponent(brand));
    let d; try{d=await r.json();}catch(_){d={ok:false,error:'HTTP '+r.status};}
    out.textContent=JSON.stringify(d,null,2);
  }catch(e){out.textContent='Hata / Error: '+String(e);}
}
async function run(args){
  const payload={args};
  const ef=($('ecufile')&&$('ecufile').value.trim())||'';
  if(ef){ payload.ecu_file=ef; payload.obdex_file=ef; }
  const r=await fetch('/api/run',{method:'POST',headers:authHeaders(),
    body:JSON.stringify(payload)});
  const d=await r.json();
  const out=d.output??d;
  $('out').textContent=JSON.stringify(out,null,2);
  renderChart(out);
  return d;
}
function B(label,args){const b=document.createElement('button');b.textContent=label;
  b.onclick=()=>run(args);$('buttons').appendChild(b);}
async function init(){
  const d=await run(['brands']);
  const brands=(d.output&&d.output.brands)||[];
  for(const b of brands){const o=document.createElement('option');o.value=b;o.textContent=b;$('brand').appendChild(o);}
  const sel=()=> $('brand').value;
  B('Health',[]); // placeholder replaced below
  $('buttons').innerHTML='';
  const mk=(label,fn)=>B(label,fn());
  mk('Auto detect (Auto-VIN)',()=>['auto']);
  mk('Health report',()=>['health',sel()]);
  mk('Scan ECUs',()=>['scan',sel()]);
  mk('Read DTC',()=>['read-dtc',sel(),'0']);
  mk('OBD status',()=>['obd-status',sel()]);
  mk('OBD live',()=>['obd-live',sel(),'0C,05,42','3']);
  mk('Battery test',()=>['battery-test',sel()]);
  mk('Live signals',()=>['live',sel(),'0','2001,2002,2008','2']);
  mk('Functions',()=>['functions',sel()]);
  mk('Guided: oil reset',()=>['function',sel(),'oil-reset']);
  mk('Actuators',()=>['actuators',sel()]);
  mk('KWP DTC',()=>['kwp-dtc',sel()]);
  mk('KWP1281 faults',()=>['kwp1281-dtc',sel()]);
  mk('Seedkeys',()=>['seedkeys']);
  $('run').onclick=()=>run($('cmd').value.trim().split(/\s+/).filter(Boolean));
  const file=()=>$('ecufile').value.trim();
  const req=()=>$('reqname').value.trim();
  const needFile=()=>{ if(file()) return true; $('out').textContent='Enter an ECU file path first.'; return false; };
  $('runMacro').onclick=()=>run(['macro',sel(),'macros/'+$('macroSel').value]);
  $('btnActuate').onclick=()=>run(['actuate',sel(),$('actSel').value,$('actVal').value||'on']);
  $('btnCatalog').onclick=()=>{ if(needFile()) run(['service-catalog',file()]); };
  $('btnRunFile').onclick=()=>{ if(needFile()) run(['run-file',file(),sel(),'0',req()]); };
  $('btnFunctionFile').onclick=()=>{ if(needFile()) run(['function-file',file(),sel(),'0',req(),'start']); };
  $('btnLiveFile').onclick=()=>{ if(needFile()) run(['live-file',file(),sel(),'0']); };
  $('btnObdb').onclick=()=>{ if(needFile()) run(['obdb',file()]); };
  $('btnLiveObdb').onclick=()=>{ if(needFile()) run(['live-obdb',file(),sel(),'0']); };
  $('btnOdx').onclick=()=>{ if(needFile()) run(['odx',file()]); };
  $('btnRunOdx').onclick=()=>{ if(needFile()) run(['run-odx',file(),sel(),'0',req()]); };
  $('btnLiveOdx').onclick=()=>{ if(needFile()) run(['live-odx',file(),sel(),'0']); };
  $('btnHtml').onclick=async()=>{
    const payload={args:['health',sel()],html_file:'health-report.html'};
    const ef=($('ecufile')&&$('ecufile').value.trim())||''; if(ef) payload.ecu_file=ef;
    const r=await fetch('/api/run',{method:'POST',headers:authHeaders(),body:JSON.stringify(payload)});
    const d=await r.json();
    $('out').textContent=JSON.stringify(d,null,2)+'\n(HTML report written to health-report.html on the server)';
  };
  const uq=$('unifiedQuery');
  if(uq){
    $('btnUnifiedSearch').onclick=()=>unifiedSearch();
    $('btnUnifiedRefresh').onclick=()=>{unifiedSearch();unifiedStatus();};
    uq.addEventListener('keydown',e=>{if(e.key==='Enter')unifiedSearch();});
    unifiedStatus();
  }
  const dbTopoBtn=$('btnDbTopology');
  if(dbTopoBtn){
    dbTopoBtn.onclick=()=>dbTopology();
    $('btnDbFromDbScan').onclick=()=>run(['scan', dbBrandValue(), '--from-db']);
    $('btnDbLive').onclick=()=>{
      const queryValue=($('dbLiveQuery')?.value||'F190').trim()||'F190';
      run(['live-db', dbBrandValue(), queryValue]);
    };
  }
  run(['health',sel()]);
}
init();
</script></body></html>"##;

fn find_subslice(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || haystack.len() < needle.len() {
        return None;
    }
    haystack.windows(needle.len()).position(|w| w == needle)
}

fn content_length(head: &str) -> usize {
    for line in head.lines() {
        if let Some((k, v)) = line.split_once(':') {
            if k.trim().eq_ignore_ascii_case("Content-Length") {
                return v.trim().parse::<usize>().unwrap_or(0);
            }
        }
    }
    0
}

/// Read-only commands exposed through the MCP endpoint. Write/control
/// commands, raw service sends, file-writing flags and server management
/// are excluded; every tool call is also forced into
/// `SafetyMode::RealReadOnly` as a second gate.
const MCP_READ_ONLY_COMMANDS: &[&str] = &[
    "brands",
    "scan",
    "sweep",
    "identify",
    "auto",
    "decode-vin",
    "health",
    "read-vin",
    "read-did",
    "read-dtc",
    "dtc-info",
    "dtc-code",
    "dtc-detail",
    "did-scan",
    "obd-pids",
    "obd-status",
    "obd-read",
    "obd-live",
    "obd-log",
    "obd-dtc",
    "obd-mode06",
    "obd-freeze",
    "obd-info",
    "battery-test",
    "obd-eval",
    "pid-csv",
    "correlate",
    "dbc",
    "live",
    "live-db",
    "live-file",
    "live-odx",
    "live-db",
    "actuators",
    "functions",
    "signals",
    "service-catalog",
    "ddt4all-list",
    "ddt4all-ecus",
    "ddt4all-ecu",
    "ecu-index",
    "odx",
    "obdex",
    "obdb",
    "lbl",
    "x431",
    "kwp1281-ident",
    "kwp1281-dtc",
    "kwp1281-live",
    "kwp-dtc",
    "kwp-live",
    "seedkeys",
    "seedkey",
    "automotive9",
    "oem-stats",
    "oem-search",
    "oem-vehicle",
    "oem-renault",
    "oem-vag",
    "oem-ford",
    "oem-stellantis",
    "oem-gm",
    "oem-hyundai",
    "oem-toyota",
    "oem-mercedes",
    "oem-bmw",
    "oem-honda",
    "oem-mitsubishi",
    "oem-nissan",
    "oem-lada",
    "oem-global",
    "oem-rising",
    "oem-ev",
    "delphi",
    "dtc-bulk",
    "caruspex",
    "psa-re",
    "wican",
    "pypsadiag",
    "bmw-extra",
    "renault-wp9",
    "community-sheets",
    "fiat-tr",
    "seedkey-db",
    "manuals-kb",
    "mqb-extra",
    "unified",
    "search",
    "topology",
    "data-status",
    "ports",
    "doctor",
];

/// Flags that could escape read-only mode or write files; rejected in
/// MCP tool arguments (`--mode sim`, `--html path`, `--unsafe-write`).
const MCP_BLOCKED_FLAGS: &[&str] = &[
    "--mode",
    "--real",
    "--allow-clear-dtc",
    "--allow-write",
    "--html",
    "--unsafe-write",
    "--backup-dir",
    "--session-dir",
    "--no-session-log",
];

const MCP_TOOLS_JSON: &str = r#"{"tools":[{"name":"openlaunch","description":"Run a read-only openlaunch-cli diagnostic command. Writes, control actions, raw frames, --mode and --html file output are blocked.","inputSchema":{"type":"object","properties":{"args":{"type":"array","items":{"type":"string"},"description":"Command and arguments, e.g. [\"brands\"] or [\"health\",\"renault\"]"}},"required":["args"]}},{"name":"dtc_lookup","description":"Look up a DTC code in the built-in EN/TR description table (read-only).","inputSchema":{"type":"object","properties":{"code":{"type":"string","description":"DTC code such as P0301 or P033F"}},"required":["code"]}},{"name":"unified_search","description":"Full-text search the read-only unified SQLite/FTS5 index (vehicle_verified:false).","inputSchema":{"type":"object","properties":{"query":{"type":"string","description":"Search text such as P0100 or oxygen sensor"},"limit":{"type":"integer","description":"Maximum results (default 10, max 100)"}},"required":["query"]}}]}"#;

fn mcp_result_response(id: &str, result: &str) -> String {
    format!("{{\"jsonrpc\":\"2.0\",\"id\":{id},\"result\":{result}}}")
}

fn mcp_error_response(id: &str, code: i32, message: &str) -> String {
    format!(
        "{{\"jsonrpc\":\"2.0\",\"id\":{id},\"error\":{{\"code\":{code},\"message\":{}}}}}",
        json::quote(message)
    )
}

fn mcp_tool_result(id: &str, text: &str, is_error: bool) -> String {
    format!(
        "{{\"jsonrpc\":\"2.0\",\"id\":{id},\"result\":{{\"content\":[{{\"type\":\"text\",\"text\":{}}}],\"isError\":{is_error}}}}}",
        json::quote(text)
    )
}

/// Append one JSONL line per MCP `tools/call` when `OPENLAUNCH_MCP_LOG`
/// points at a file (best-effort; logging failures never fail a call).
fn mcp_activity_log(tool: &str, args: &[String], ok: bool) {
    let Some(path) = std::env::var_os("OPENLAUNCH_MCP_LOG") else {
        return;
    };
    let ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let args_json: Vec<String> = args.iter().map(|a| json::quote(a)).collect();
    let line = format!(
        "{{\"ts\":{ts},\"tool\":{},\"args\":[{}],\"ok\":{ok}}}\n",
        json::quote(tool),
        args_json.join(",")
    );
    use std::io::Write as _;
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
    {
        let _ = file.write_all(line.as_bytes());
    }
}

fn mcp_blocked_flag(args: &[String]) -> Option<&'static str> {
    for arg in args {
        for flag in MCP_BLOCKED_FLAGS {
            if arg == flag
                || arg
                    .strip_prefix(flag)
                    .is_some_and(|rest| rest.starts_with('='))
            {
                return Some(flag);
            }
        }
    }
    None
}

fn mcp_tools_call(id: &str, request: &Json, base: &Parsed) -> String {
    let params = request.get("params");
    let Some(name) = params.and_then(|p| p.get("name")).and_then(Json::as_str) else {
        return mcp_error_response(id, -32602, "missing tool name");
    };
    let arguments = params.and_then(|p| p.get("arguments"));
    let args: Vec<String> = match name {
        "openlaunch" => {
            let Some(items) = arguments
                .and_then(|a| a.get("args"))
                .and_then(Json::as_array)
            else {
                return mcp_error_response(id, -32602, "arguments.args must be a string array");
            };
            let mut out = Vec::with_capacity(items.len());
            for item in items {
                let Some(s) = item.as_str() else {
                    return mcp_error_response(id, -32602, "arguments.args items must be strings");
                };
                out.push(s.to_string());
            }
            out
        }
        "dtc_lookup" => {
            let Some(code) = arguments
                .and_then(|a| a.get("code"))
                .and_then(Json::as_str)
                .map(str::trim)
                .filter(|c| !c.is_empty())
            else {
                return mcp_error_response(id, -32602, "arguments.code is required");
            };
            vec!["dtc-code".to_string(), code.to_string()]
        }
        "unified_search" => {
            let Some(query) = arguments
                .and_then(|a| a.get("query"))
                .and_then(Json::as_str)
                .map(str::trim)
                .filter(|q| !q.is_empty())
            else {
                return mcp_error_response(id, -32602, "arguments.query is required");
            };
            let limit = arguments
                .and_then(|a| a.get("limit"))
                .and_then(Json::as_f64)
                .map(|v| v.clamp(1.0, 100.0) as usize)
                .unwrap_or(10);
            let Some(path) = unified_db_path(base) else {
                return mcp_tool_result(
                    id,
                    "unified SQLite database not found (set --unified-db or place data/openlaunch_unified.sqlite)",
                    true,
                );
            };
            vec![
                "unified".to_string(),
                path.display().to_string(),
                "search".to_string(),
                query.to_string(),
                limit.to_string(),
            ]
        }
        other => {
            return mcp_error_response(id, -32602, &format!("unknown tool '{other}'"));
        }
    };
    if args.is_empty() {
        mcp_activity_log(name, &args, false);
        return mcp_tool_result(id, "read-only MCP: empty command", true);
    }
    let command = args[0].as_str();
    if !MCP_READ_ONLY_COMMANDS.contains(&command) {
        mcp_activity_log(name, &args, false);
        return mcp_tool_result(
            id,
            &format!("command '{command}' is not allowed in read-only MCP mode"),
            true,
        );
    }
    if let Some(flag) = mcp_blocked_flag(&args) {
        mcp_activity_log(name, &args, false);
        return mcp_tool_result(
            id,
            &format!("flag '{flag}' is not allowed in read-only MCP mode"),
            true,
        );
    }
    let mut line_parsed = base.clone();
    line_parsed.args = args.clone();
    line_parsed.mode = SafetyMode::RealReadOnly;
    line_parsed.html = None;
    // MCP stays strictly read-only on disk too: never write the OEM cache.
    line_parsed.oem_cache_off = true;
    let (text, is_error) = match run(&line_parsed) {
        Ok(output) => (output, false),
        Err(Error::Raw(text)) => (text, true),
        Err(e) => (format!("error: {e}"), true),
    };
    mcp_activity_log(name, &args, !is_error);
    mcp_tool_result(id, &text, is_error)
}

/// Minimal read-only MCP (Model Context Protocol) JSON-RPC 2.0 endpoint
/// over HTTP POST `/mcp`: `initialize`, `ping`, `tools/list` and
/// `tools/call` (`openlaunch` with `args`, `dtc_lookup` with `code`).
/// Notifications return HTTP 202 with an empty body.
fn mcp_handle(body: &str, base: &Parsed) -> (u16, String) {
    let value = match json::parse(body) {
        Ok(v) => v,
        Err(e) => {
            return (
                400,
                mcp_error_response("null", -32700, &format!("parse error: {e}")),
            )
        }
    };
    let (id, is_notification) = match value.get("id") {
        Some(id) => (json::stringify(id), false),
        None => ("null".to_string(), true),
    };
    let Some(method) = value.get("method").and_then(Json::as_str) else {
        return (200, mcp_error_response(&id, -32600, "missing method"));
    };
    if is_notification {
        // notifications/initialized, notifications/cancelled, ...
        return (202, String::new());
    }
    match method {
        "initialize" => {
            let version = value
                .get("params")
                .and_then(|p| p.get("protocolVersion"))
                .and_then(Json::as_str)
                .unwrap_or("2024-11-05");
            let result = format!(
                "{{\"protocolVersion\":{},\"capabilities\":{{\"tools\":{{\"listChanged\":false}}}},\"serverInfo\":{{\"name\":\"openlaunch-tr\",\"version\":\"0.1.0\"}}}}",
                json::quote(version)
            );
            (200, mcp_result_response(&id, &result))
        }
        "ping" => (200, mcp_result_response(&id, "{}")),
        "tools/list" => (200, mcp_result_response(&id, MCP_TOOLS_JSON)),
        "tools/call" => (200, mcp_tools_call(&id, &value, base)),
        other => (
            200,
            mcp_error_response(&id, -32601, &format!("method not found: {other}")),
        ),
    }
}

fn url_decode_query(raw: &str) -> String {
    let bytes = raw.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut i = 0usize;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            b'%' if i + 2 < bytes.len() => {
                let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).unwrap_or("");
                if let Ok(v) = u8::from_str_radix(hex, 16) {
                    out.push(v);
                    i += 3;
                } else {
                    out.push(bytes[i]);
                    i += 1;
                }
            }
            b => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn http_header_values<'a>(head: &'a str, name: &str) -> Vec<&'a str> {
    let mut values = Vec::new();
    for line in head.lines().skip(1) {
        if let Some((k, v)) = line.split_once(':') {
            if k.trim().eq_ignore_ascii_case(name) {
                values.push(v.trim());
            }
        }
    }
    values
}

fn valid_port(port: &str) -> bool {
    !port.is_empty()
        && port.bytes().all(|b| b.is_ascii_digit())
        && port.parse::<u16>().is_ok()
}

fn is_loopback_host_header(host: &str) -> bool {
    let host = host.trim().to_ascii_lowercase();
    if host.is_empty() {
        return false;
    }
    if let Some(rest) = host.strip_prefix('[') {
        let Some((inside, after)) = rest.split_once(']') else {
            return false;
        };
        if inside != "::1" {
            return false;
        }
        return after.is_empty() || after.strip_prefix(':').is_some_and(valid_port);
    }
    let (name, port) = match host.split_once(':') {
        Some((name, port)) => (name, Some(port)),
        None => (host.as_str(), None),
    };
    if port.is_some_and(|p| !valid_port(p)) {
        return false;
    }
    matches!(name, "127.0.0.1" | "localhost")
}

fn split_authority(authority: &str) -> Option<(String, Option<String>)> {
    let authority = authority.to_ascii_lowercase();
    if authority.is_empty()
        || authority.contains('/')
        || authority.contains('?')
        || authority.contains('#')
        || authority.contains('@')
        || authority.chars().any(char::is_whitespace)
    {
        return None;
    }
    if let Some(rest) = authority.strip_prefix('[') {
        let (inside, after) = rest.split_once(']')?;
        if inside.is_empty() {
            return None;
        }
        let port = if after.is_empty() {
            None
        } else {
            let p = after.strip_prefix(':')?;
            if !valid_port(p) {
                return None;
            }
            Some(p.to_string())
        };
        return Some((format!("[{inside}]"), port));
    }
    match authority.split_once(':') {
        Some((host, port)) => {
            if host.is_empty() || !valid_port(port) {
                return None;
            }
            Some((host.to_string(), Some(port.to_string())))
        }
        None => Some((authority, None)),
    }
}

fn origin_matches_host(origin: &str, host: &str) -> bool {
    let origin = origin.trim().to_ascii_lowercase();
    let host = host.trim();
    let (scheme_default_port, origin_authority) =
        if let Some(rest) = origin.strip_prefix("http://") {
            ("80", rest)
        } else if let Some(rest) = origin.strip_prefix("https://") {
            ("443", rest)
        } else {
            return false;
        };
    let Some((origin_host, origin_port)) = split_authority(origin_authority) else {
        return false;
    };
    let Some((host_name, host_port)) = split_authority(host) else {
        return false;
    };
    origin_host == host_name
        && origin_port.as_deref().unwrap_or(scheme_default_port)
            == host_port.as_deref().unwrap_or(scheme_default_port)
}

fn is_safe_html_report_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() > ".html".len()
        && name.ends_with(".html")
        && !name.contains('/')
        && !name.contains('\\')
        && !name.contains("..")
        && !name.contains('\0')
        && !name.contains(':')
        && !name.chars().any(char::is_control)
}

fn generate_web_token() -> String {
    use std::fmt::Write as _;
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0);
    let pid = u64::from(std::process::id());
    let counter = COUNTER.fetch_add(1, Ordering::Relaxed);
    let local = 0u64;
    let stack_addr = (&local as *const u64) as usize as u64;
    let mut state = nanos
        ^ pid.rotate_left(17)
        ^ stack_addr.rotate_left(33)
        ^ counter.wrapping_mul(0x9E37_79B9_7F4A_7C15);
    let mut token = String::with_capacity(32);
    for _ in 0..4 {
        state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^= z >> 31;
        let _ = write!(token, "{z:016x}");
    }
    token
}

fn http_json_error(status: u16, message: &str) -> (u16, String) {
    (
        status,
        format!("{{\"ok\":false,\"error\":{}}}", json::quote(message)),
    )
}

/// Shared authentication / local-origin guard for `/api/run` and the
/// read-only unified API endpoints. When a per-launch token is configured it
/// requires exactly one matching `X-OpenLaunch-Token` header, rejects
/// duplicate `Host`/`Origin` headers, requires a loopback `Host` header when
/// present and rejects cross-origin `Origin` values (including `null`).
/// Returns `None` when the request is allowed.
fn authorize_http_api(head: &str, base: &Parsed) -> Option<(u16, String)> {
    let token = base.web_token.as_deref()?;
    let token_values = http_header_values(head, "X-OpenLaunch-Token");
    if token_values.len() != 1 || token_values[0] != token {
        return Some(http_json_error(
            401,
            "unauthorized: missing or invalid X-OpenLaunch-Token",
        ));
    }
    let origin_values = http_header_values(head, "Origin");
    let host_values = http_header_values(head, "Host");
    if origin_values.len() > 1 || host_values.len() > 1 {
        return Some(http_json_error(403, "duplicate Origin or Host header"));
    }
    let host = host_values.first().copied();
    if let Some(host) = host {
        if !is_loopback_host_header(host) {
            return Some(http_json_error(
                403,
                "Host header must be a loopback address (127.0.0.1, localhost or [::1])",
            ));
        }
    }
    if let Some(origin) = origin_values.first().copied() {
        let Some(host) = host else {
            return Some(http_json_error(
                403,
                "Origin requires a matching Host header",
            ));
        };
        if origin.trim().eq_ignore_ascii_case("null") || !origin_matches_host(origin, host) {
            return Some(http_json_error(403, "cross-origin request rejected"));
        }
    }
    None
}

fn open_unified_http(base: &Parsed) -> std::result::Result<(UnifiedDb, PathBuf), (u16, String)> {
    let Some(path) = unified_db_path(base) else {
        return Err(http_json_error(404, "unified SQLite database not found"));
    };
    if !path.is_file() {
        return Err(http_json_error(404, "unified SQLite database not found"));
    }
    match UnifiedDb::open_read_only(&path) {
        Ok(db) => Ok((db, path)),
        Err(e) => Err(http_json_error(500, &e.to_string())),
    }
}

/// Map one unified search hit to JSON, enriching DTC hits with the Turkish
/// `title_tr`/`description_tr` columns from the same read-only DB (the core
/// `SearchHit` only carries the coalesced English/TR fallback text).
fn unified_search_row_json(db: &UnifiedDb, hit: &SearchHit) -> Json {
    let mut fields = match hit.to_json() {
        Json::Object(fields) => fields,
        other => vec![("hit".into(), other)],
    };
    let mut title_tr: Option<String> = None;
    let mut description_tr: Option<String> = None;
    if hit.kind == "dtcs" {
        let mut rows = db
            .lookup_dtc(&hit.identifier, Some(&hit.brand))
            .unwrap_or_default();
        if rows.is_empty() {
            rows = db.lookup_dtc(&hit.identifier, None).unwrap_or_default();
        }
        if let Some(row) = rows.iter().find(|row| {
            row.code.eq_ignore_ascii_case(&hit.identifier)
                && row.brand.eq_ignore_ascii_case(&hit.brand)
        }) {
            title_tr = row.title_tr.clone().filter(|v| !v.trim().is_empty());
            description_tr = row.description_tr.clone().filter(|v| !v.trim().is_empty());
        }
    }
    fields.push((
        "title_tr".into(),
        title_tr.map(Json::String).unwrap_or(Json::Null),
    ));
    fields.push((
        "description_tr".into(),
        description_tr.map(Json::String).unwrap_or(Json::Null),
    ));
    Json::Object(fields)
}

fn unified_status_json(db: &UnifiedDb, base: &Parsed, path: &Path) -> Result<Json> {
    let ledger = db.ledger_summary()?;
    let data_dir = data_dir_for_parsed(base);
    let freshness = db.check_data_freshness(&data_dir)?;
    let file_ledger = db.file_ledger_summary_with_data_dir(&data_dir)?;
    let warning = stale_warning_from_freshness(&freshness);
    let stats = db.stats()?;
    let total_rows = stats.total_rows;
    Ok(Json::Object(vec![
        ("ok".into(), Json::Bool(true)),
        ("vehicle_verified".into(), Json::Bool(false)),
        (
            "db_path".into(),
            Json::String(path.to_string_lossy().into_owned()),
        ),
        (
            "data_dir".into(),
            Json::String(data_dir.to_string_lossy().into_owned()),
        ),
        ("ledger".into(), ledger.to_json()),
        ("file_ledger".into(), file_ledger.to_json()),
        ("freshness".into(), freshness.to_json()),
        (
            "stale_data_warning".into(),
            warning.map(Json::String).unwrap_or(Json::Null),
        ),
        ("total_rows".into(), Json::Number(total_rows as f64)),
        ("stats".into(), stats.to_json()),
    ]))
}

/// Pure HTTP request handling: returns `(status, body)`. `GET /` serves
/// the embedded UI with the per-launch token and server mode injected;
/// `POST /api/run` dispatches `{args}` through the normal command runner
/// on top of the launch-time base flags (request bodies can never change
/// the server mode tier); `POST /mcp` serves the read-only MCP JSON-RPC
/// endpoint; `GET /api/unified/search` and `GET /api/unified/status` are
/// read-only unified SQLite endpoints with the same token/Host/Origin guard.
fn handle_http_request(request: &[u8], base: &Parsed) -> (u16, String) {
    let text = String::from_utf8_lossy(request);
    let mut split = text.splitn(2, "\r\n\r\n");
    let head = split.next().unwrap_or("");
    let mut body = split.next().unwrap_or("");
    let declared = content_length(head);
    if declared > 0 && body.len() > declared {
        body = &body[..declared];
    }
    let first_line = head.lines().next().unwrap_or("");
    let mut parts = first_line.split_whitespace();
    let method = parts.next().unwrap_or("");
    let path = parts.next().unwrap_or("");
    match (method, path) {
        ("GET", "/") => {
            let token = base.web_token.as_deref().unwrap_or("");
            let html = WEB_HTML
                .replace("__OPENLAUNCH_TOKEN__", &esc(token))
                .replace("__OPENLAUNCH_MODE__", &esc(base.mode.as_str()));
            (200, html)
        }
        ("GET", p) if p == "/api/unified/search" || p.starts_with("/api/unified/search?") => {
            if let Some(err) = authorize_http_api(head, base) {
                return err;
            }
            let raw_query = p.split_once('?').map(|(_, q)| q).unwrap_or("");
            let mut query = String::new();
            let mut brand_filter: Option<String> = None;
            let mut kind_filter: Option<String> = None;
            let mut limit = 10usize;
            for part in raw_query.split('&') {
                if let Some((k, v)) = part.split_once('=') {
                    let decoded = url_decode_query(v);
                    if k == "q" || k == "query" {
                        query = decoded;
                    } else if k == "brand" {
                        let trimmed = decoded.trim().to_string();
                        if !trimmed.is_empty() {
                            brand_filter = Some(trimmed);
                        }
                    } else if k == "kind" {
                        let trimmed = decoded.trim().to_string();
                        if !trimmed.is_empty() {
                            kind_filter = Some(trimmed);
                        }
                    } else if k == "limit" {
                        if let Ok(v) = decoded.parse::<usize>() {
                            limit = v.clamp(1, 100);
                        }
                    }
                }
            }
            if query.trim().is_empty() {
                return http_json_error(400, "missing q query parameter");
            }
            let (db, _path) = match open_unified_http(base) {
                Ok(opened) => opened,
                Err(err) => return err,
            };
            match db.search_unified(
                query.trim(),
                brand_filter.as_deref(),
                kind_filter.as_deref(),
                limit,
            ) {
                Ok(hits) => {
                    let rows: Vec<Json> = hits
                        .iter()
                        .map(|h| unified_search_row_json(&db, h))
                        .collect();
                    let warning = stale_warning_for_db(&db, base);
                    (
                        200,
                        json::stringify(&Json::Object(vec![
                            ("ok".into(), Json::Bool(true)),
                            ("query".into(), Json::String(query.trim().to_string())),
                            (
                                "brand".into(),
                                brand_filter.map(Json::String).unwrap_or(Json::Null),
                            ),
                            (
                                "kind".into(),
                                kind_filter.map(Json::String).unwrap_or(Json::Null),
                            ),
                            ("count".into(), Json::Number(rows.len() as f64)),
                            (
                                "stale_data_warning".into(),
                                warning.map(Json::String).unwrap_or(Json::Null),
                            ),
                            ("vehicle_verified".into(), Json::Bool(false)),
                            ("results".into(), Json::Array(rows)),
                        ])),
                    )
                }
                Err(e) => http_json_error(500, &e.to_string()),
            }
        }
        ("GET", p) if p == "/api/unified/status" || p.starts_with("/api/unified/status?") => {
            if let Some(err) = authorize_http_api(head, base) {
                return err;
            }
            let (db, path) = match open_unified_http(base) {
                Ok(opened) => opened,
                Err(err) => return err,
            };
            match unified_status_json(&db, base, &path) {
                Ok(value) => (200, json::stringify(&value)),
                Err(e) => http_json_error(500, &e.to_string()),
            }
        }
        ("GET", p) if p == "/api/unified/topology" || p.starts_with("/api/unified/topology?") => {
            if let Some(err) = authorize_http_api(head, base) {
                return err;
            }
            let raw_query = p.split_once('?').map(|(_, q)| q).unwrap_or("");
            let mut brand = String::new();
            for part in raw_query.split('&') {
                if let Some((k, v)) = part.split_once('=') {
                    if k == "brand" {
                        brand = url_decode_query(v).trim().to_string();
                    }
                }
            }
            if brand.is_empty() {
                return http_json_error(400, "missing brand query parameter");
            }
            let (db, _path) = match open_unified_http(base) {
                Ok(opened) => opened,
                Err(err) => return err,
            };
            match db.ecu_topology_for_brand(&brand) {
                Ok(rows) => {
                    let ecus: Vec<Json> = rows.iter().map(|row| row.to_json()).collect();
                    let warning = stale_warning_for_db(&db, base);
                    let value = Json::Object(vec![
                        ("ok".into(), Json::Bool(true)),
                        ("brand".into(), Json::String(brand.to_ascii_lowercase())),
                        (
                            "topology_source".into(),
                            Json::String("unified_db".into()),
                        ),
                        ("vehicle_verified".into(), Json::Bool(false)),
                        ("count".into(), Json::Number(rows.len() as f64)),
                        ("ecus".into(), Json::Array(ecus.clone())),
                        ("rows".into(), Json::Array(ecus)),
                        (
                            "stale_data_warning".into(),
                            warning.map(Json::String).unwrap_or(Json::Null),
                        ),
                    ]);
                    (200, json::stringify(&value))
                }
                Err(e) => http_json_error(500, &e.to_string()),
            }
        }
        ("POST", "/api/run") => {
            if let Some(err) = authorize_http_api(head, base) {
                return err;
            }
            if base.web_token.is_some() {
                let content_types = http_header_values(head, "Content-Type");
                if content_types.len() != 1
                    || !content_types[0]
                        .to_ascii_lowercase()
                        .contains("application/json")
                {
                    return http_json_error(415, "Content-Type must be application/json");
                }
            }
            let value = match openlaunch_core::json::parse(body) {
                Ok(v) => v,
                Err(e) => {
                    return (
                        400,
                        format!("{{\"ok\":false,\"error\":\"{}\"}}", esc(&e.to_string())),
                    )
                }
            };
            let Some(args_json) = value.get("args").and_then(Json::as_array) else {
                return (
                    400,
                    "{\"ok\":false,\"error\":\"missing args array\"}".to_string(),
                );
            };
            let args: Vec<String> = args_json
                .iter()
                .filter_map(|a| a.as_str().map(|s| s.to_string()))
                .collect();
            if args.is_empty() {
                return (
                    400,
                    "{\"ok\":false,\"error\":\"empty args\"}".to_string(),
                );
            }
            let mut line_parsed = base.clone();
            line_parsed.args = args;
            if let Some(requested_mode) = value.get("mode") {
                let Some(mode_str) = requested_mode.as_str() else {
                    return (
                        400,
                        "{\"ok\":false,\"error\":\"mode must be a string\"}".to_string(),
                    );
                };
                let requested = match mode_str {
                    "sim" => SafetyMode::Simulation,
                    "real" => SafetyMode::RealReadOnly,
                    "real-clear-dtc" | "real_clear_dtc" | "allow-clear-dtc" => {
                        SafetyMode::RealClearDtc
                    }
                    "real-write" | "real_write" | "allow-write" => SafetyMode::RealWrite,
                    other => {
                        return (
                            400,
                            format!(
                                "{{\"ok\":false,\"error\":\"unknown mode '{other}'\"}}"
                            ),
                        )
                    }
                };
                if requested != base.mode {
                    return (
                        400,
                        format!(
                            "{{\"ok\":false,\"error\":\"{}\"}}",
                            esc(&format!(
                                "mode '{mode_str}' is not allowed: server launched in '{}'; restart the web server with launch flags (--mode real, --allow-clear-dtc, --allow-write) to change tier",
                                base.mode.as_str()
                            ))
                        ),
                    );
                }
            }
            if let Some(p) = value.get("ecu_file").and_then(Json::as_str) {
                line_parsed.ecu_file = Some(p.to_string());
            }
            if let Some(html_value) = value.get("html_file") {
                let Some(name) = html_value.as_str() else {
                    return (
                        400,
                        "{\"ok\":false,\"error\":\"html_file must be a string\"}".to_string(),
                    );
                };
                if !is_safe_html_report_name(name) {
                    return (
                        400,
                        "{\"ok\":false,\"error\":\"invalid html_file: must be a plain .html filename inside the reports directory (no path separators or '..')\"}".to_string(),
                    );
                }
                let report_dir = std::path::Path::new(&base.report_dir);
                if let Err(e) = std::fs::create_dir_all(report_dir) {
                    return (
                        500,
                        format!(
                            "{{\"ok\":false,\"error\":\"cannot create report directory: {}\"}}",
                            esc(&e.to_string())
                        ),
                    );
                }
                line_parsed.html = Some(report_dir.join(name).to_string_lossy().into_owned());
            }
            if let Some(p) = value.get("obdex_file").and_then(Json::as_str) {
                line_parsed.obdex = Some(p.to_string());
            }
            match run(&line_parsed) {
                Ok(output) => (200, format!("{{\"ok\":true,\"output\":{output}}}")),
                Err(Error::Raw(text)) => {
                    (200, format!("{{\"ok\":false,\"output\":{text}}}"))
                }
                Err(e) => (
                    200,
                    format!("{{\"ok\":false,\"error\":\"{}\"}}", esc(&e.to_string())),
                ),
            }
        }
        ("POST", "/mcp") => mcp_handle(body, base),
        ("GET", "/mcp") => (
            405,
            mcp_error_response("null", -32600, "MCP endpoint requires POST"),
        ),
        _ => (404, "{\"ok\":false,\"error\":\"not found\"}".to_string()),
    }
}

fn read_http_request(stream: &mut std::net::TcpStream) -> Option<Vec<u8>> {
    use std::io::Read as _;
    let mut buf: Vec<u8> = Vec::new();
    let mut chunk = [0u8; 4096];
    loop {
        if let Some(pos) = find_subslice(&buf, b"\r\n\r\n") {
            let head = String::from_utf8_lossy(&buf[..pos]).into_owned();
            let need = pos + 4 + content_length(&head);
            if buf.len() >= need {
                return Some(buf[..need].to_vec());
            }
        }
        match stream.read(&mut chunk) {
            Ok(0) => return None,
            Ok(n) => buf.extend_from_slice(&chunk[..n]),
            Err(_) => return None,
        }
        if buf.len() > 1_048_576 {
            return None;
        }
    }
}

fn serve_listener(listener: std::net::TcpListener, base: &Parsed) -> ! {
    use std::io::Write as _;
    for stream in listener.incoming() {
        let Ok(mut stream) = stream else { continue };
        let base = base.clone();
        std::thread::spawn(move || {
            if let Some(request) = read_http_request(&mut stream) {
                let is_index = {
                    let text = String::from_utf8_lossy(&request);
                    text.starts_with("GET / ")
                };
                let (status, body) = handle_http_request(&request, &base);
                let reason = match status {
                    200 => "OK",
                    202 => "Accepted",
                    400 => "Bad Request",
                    401 => "Unauthorized",
                    403 => "Forbidden",
                    404 => "Not Found",
                    405 => "Method Not Allowed",
                    415 => "Unsupported Media Type",
                    _ => "Error",
                };
                let ctype = if is_index {
                    "text/html; charset=utf-8"
                } else {
                    "application/json"
                };
                let response = format!(
                    "HTTP/1.1 {status} {reason}\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = stream.write_all(response.as_bytes());
                let _ = stream.flush();
            }
        });
    }
    unreachable!("listener.incoming() never ends on a bound socket")
}

fn web_server(base: &Parsed) -> Result<()> {
    use std::io::Write as _;
    let addr = base
        .args
        .get(1)
        .cloned()
        .unwrap_or_else(|| "127.0.0.1:8080".to_string());
    let listener = std::net::TcpListener::bind(&addr)
        .map_err(|e| Error::Io(format!("bind {addr}: {e}")))?;
    let mut base = base.clone();
    if base.web_token.is_none() {
        base.web_token = Some(generate_web_token());
    }
    println!(
        "{{\"command\":\"serve\",\"protocol\":\"http\",\"addr\":\"{}\",\"mode\":\"{}\"}}",
        esc(&addr),
        base.mode.as_str()
    );
    let _ = std::io::stdout().flush();
    serve_listener(listener, &base)
}

fn main() {
    if matches!(
        std::env::args().nth(1).as_deref(),
        Some("--version") | Some("-V")
    ) {
        println!("{}", version_string());
        return;
    }
    let parsed = match parse_args() {
        Ok(p) => p,
        Err(e) => {
            eprintln!("{{\"error\":\"{}\"}}", esc(&e.to_string()));
            std::process::exit(2);
        }
    };
    if let Some(cmd) = parsed.args.first() {
        if parsed.kline.is_some() && !kline_command_allowed(cmd) {
            eprintln!(
                "{{\"error\":\"{}\"}}",
                esc(
                    &Error::Protocol(format!(
                        "--kline is only supported with kwp-* and kwp1281-* commands (not '{cmd}')"
                    ))
                    .to_string()
                )
            );
            std::process::exit(2);
        }
    }
    if parsed.args.first().map(|s| s.as_str()) == Some("repl") {
        if let Err(e) = repl(&parsed) {
            eprintln!("{{\"error\":\"{}\"}}", esc(&e.to_string()));
            std::process::exit(2);
        }
        return;
    }
    if parsed.args.first().map(|s| s.as_str()) == Some("web") {
        if let Err(e) = web_server(&parsed) {
            eprintln!("{{\"error\":\"{}\"}}", esc(&e.to_string()));
            std::process::exit(2);
        }
        return;
    }
    match run(&parsed) {
        Ok(line) => println!("{line}"),
        Err(Error::Raw(text)) => {
            println!("{text}");
            std::process::exit(2);
        }
        Err(e) => {
            eprintln!("{{\"error\":\"{}\"}}", esc(&e.to_string()));
            std::process::exit(2);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    fn test_parsed(mode: SafetyMode) -> Parsed {
        Parsed {
            mode,
            elm: None,
            can: None,
            slcan: None,
            slcan_bitrate: openlaunch_core::slcan::DEFAULT_CAN_BITRATE,
            doip: None,
            j2534: None,
            fd: false,
            seedkey: None,
            html: None,
            obdex: None,
            dtc_table: None,
            auto9: None,
            oem_dir: None,
            oem_cache: None,
            oem_cache_off: false,
            oem_kind: None,
            oem_project: None,
            oem_limit: None,
            iso9141: false,
            ecu_dir: None,
            ecu_file: None,
            baud: 115_200,
            bus: CanBus::HighSpeed,
            bus_auto: false,
            interval_ms: 200,
            watch_pending: false,
            backup_dir: "backups".to_string(),
            unified_db: None,
            session_dir: "sessions".to_string(),
            no_session_log: true,
            web_token: None,
            report_dir: "reports".to_string(),
            request_id: None,
            response_id: None,
            ecu_tx: None,
            ecu_rx: None,
            ecu_name: None,
            ecu_index_flag: None,
            kline: None,
            keepalive: false,
            tp20: false,
            from_db: false,
            args: Vec::new(),
        }
    }

    fn run_repl(input: &str, mode: SafetyMode) -> (usize, String) {
        let base = test_parsed(mode);
        let mut out: Vec<u8> = Vec::new();
        let count = repl_loop(Cursor::new(input.as_bytes()), &mut out, &base, false);
        (count, String::from_utf8(out).unwrap())
    }

    #[test]
    fn repl_dispatches_lines_until_exit() {
        let (count, out) = run_repl(
            "brands\nscan renault\nexit\nbrands\n",
            SafetyMode::Simulation,
        );
        assert_eq!(count, 2);
        let lines: Vec<&str> = out.lines().collect();
        assert_eq!(lines.len(), 2);
        assert!(lines[0].contains("\"brands\""));
        assert!(lines[1].contains("\"command\":\"scan\""));
    }

    #[test]
    fn repl_continues_after_command_errors() {
        let (count, out) = run_repl(
            "read-vin renault 99\nbrands\n\n",
            SafetyMode::Simulation,
        );
        assert_eq!(count, 2);
        let lines: Vec<&str> = out.lines().collect();
        assert_eq!(lines.len(), 2);
        assert!(lines[0].contains("\"error\""));
        assert!(lines[1].contains("\"brands\""));
    }

    #[test]
    fn repl_macro_failure_does_not_exit_session() {
        let (count, out) = run_repl(
            "macro renault ../../macros/coding_write.json\nbrands\n",
            SafetyMode::RealReadOnly,
        );
        assert_eq!(count, 2);
        assert!(out.contains("\"passed\":false"), "macro trace missing: {out}");
        assert!(out.contains("\"brands\""));
    }

    #[test]
    fn repl_quit_and_eof() {
        let (count, out) = run_repl("quit\nbrands\n", SafetyMode::Simulation);
        assert_eq!(count, 0);
        assert!(out.is_empty());
        let (count, out) = run_repl("brands\n", SafetyMode::Simulation);
        assert_eq!(count, 1);
        assert!(out.contains("\"brands\""));
    }

    #[test]
    fn web_api_dispatches_commands() {
        let base = test_parsed(SafetyMode::Simulation);
        let body = r#"{"args":["brands"]}"#;
        let req = format!(
            "POST /api/run HTTP/1.1\r\nHost: x\r\nContent-Length: {}\r\n\r\n{}",
            body.len(),
            body
        );
        let (status, resp_body) = handle_http_request(req.as_bytes(), &base);
        assert_eq!(status, 200);
        assert!(resp_body.contains("\"ok\":true"), "{resp_body}");
        assert!(resp_body.contains("renault"));

        // Request bodies cannot escalate the launch-time mode tier.
        let body = r#"{"args":["obd-clear-dtc","renault"],"mode":"real"}"#;
        let req = format!(
            "POST /api/run HTTP/1.1\r\nHost: x\r\nContent-Length: {}\r\n\r\n{}",
            body.len(),
            body
        );
        let (status, resp_body) = handle_http_request(req.as_bytes(), &base);
        assert_eq!(status, 400, "{resp_body}");
        assert!(resp_body.contains("\"ok\":false"), "{resp_body}");
        assert!(resp_body.contains("server launched in 'sim'"), "{resp_body}");

        // With a launch-time real base, a matching mode name is accepted and
        // the read-only gate blocks DTC clearing with ok:false, not HTTP 500.
        let base_real = test_parsed(SafetyMode::RealReadOnly);
        let body = r#"{"args":["obd-clear-dtc","renault"],"mode":"real"}"#;
        let req = format!(
            "POST /api/run HTTP/1.1\r\nHost: x\r\nContent-Length: {}\r\n\r\n{}",
            body.len(),
            body
        );
        let (status, resp_body) = handle_http_request(req.as_bytes(), &base_real);
        assert_eq!(status, 200, "{resp_body}");
        assert!(resp_body.contains("\"ok\":false"), "{resp_body}");
        assert!(resp_body.contains("blocked"), "{resp_body}");
    }

    #[test]
    fn web_index_and_routing_errors() {
        let base = test_parsed(SafetyMode::Simulation);
        let (status, body) = handle_http_request(b"GET / HTTP/1.1\r\nHost: x\r\n\r\n", &base);
        assert_eq!(status, 200);
        assert!(body.contains("<!DOCTYPE html"));
        assert!(body.contains("/api/run"));
        assert!(body.contains("const AUTH_TOKEN=\"\";"), "{body}");
        assert!(body.contains(r#"<span id="mode">sim</span>"#), "{body}");
        assert!(!body.contains("__OPENLAUNCH_TOKEN__"));
        assert!(!body.contains("__OPENLAUNCH_MODE__"));

        let mut tok = test_parsed(SafetyMode::RealReadOnly);
        tok.web_token = Some("test-token".into());
        let (status, body) =
            handle_http_request(b"GET / HTTP/1.1\r\nHost: 127.0.0.1:8080\r\n\r\n", &tok);
        assert_eq!(status, 200);
        assert!(body.contains("const AUTH_TOKEN=\"test-token\";"), "{body}");
        assert!(body.contains(r#"<span id="mode">real</span>"#), "{body}");
        assert!(!body.contains("__OPENLAUNCH_TOKEN__"));
        assert!(!body.contains("__OPENLAUNCH_MODE__"));

        let (status, _) = handle_http_request(b"GET /nope HTTP/1.1\r\n\r\n", &base);
        assert_eq!(status, 404);

        let (status, _) =
            handle_http_request(b"POST /api/run HTTP/1.1\r\nContent-Length: 5\r\n\r\n{oops", &base);
        assert_eq!(status, 400);
    }

    #[test]
    fn web_html_has_no_mode_escalation_and_sends_token() {
        assert!(
            WEB_HTML.contains("X-OpenLaunch-Token"),
            "UI must send the per-launch token header"
        );
        assert!(WEB_HTML.contains("AUTH_TOKEN"));
        assert!(WEB_HTML.contains("__OPENLAUNCH_TOKEN__"));
        assert!(WEB_HTML.contains(r#"<span id="mode">__OPENLAUNCH_MODE__</span>"#));
        assert!(
            !WEB_HTML.contains("<select id=\"mode\""),
            "mode must not be an editable select"
        );
        assert!(
            !WEB_HTML.contains("real-write"),
            "real-write must not be selectable in the UI"
        );
        assert!(!WEB_HTML.contains("real-clear-dtc"));
        assert!(
            !WEB_HTML.contains("mode:$('mode').value"),
            "UI must not send a request-level mode override"
        );
        assert_eq!(WEB_HTML.matches("headers:authHeaders()").count(), 3);
        assert_eq!(
            WEB_HTML.matches("fetch(").count(),
            WEB_HTML.matches("headers:authHeaders()").count(),
            "every fetch in the UI must send authHeaders()"
        );
    }

    #[test]
    fn web_html_has_unified_search_and_status_panel() {
        for marker in [
            "Birleşik Arama",
            "Unified Search",
            "Unified Search &amp; Data Status",
            "id=\"unifiedPanel\"",
            "id=\"unifiedQuery\"",
            "id=\"unifiedBrand\"",
            "id=\"unifiedBrandList\"",
            "id=\"unifiedKind\"",
            "id=\"btnUnifiedSearch\"",
            "id=\"btnUnifiedRefresh\"",
            "id=\"unifiedWarning\"",
            "id=\"unifiedMeta\"",
            "id=\"unifiedResults\"",
            "id=\"unifiedStatus\"",
            "function unifiedSearch",
            "function unifiedStatus",
            "function renderUnifiedResults",
            "function renderUnifiedStatus",
            "function renderStaleWarning",
            "function authGet",
            "/api/unified/search",
            "/api/unified/status",
            "stale_data_warning",
            "description_tr",
            "title_tr",
            "vehicle_verified",
        ] {
            assert!(
                WEB_HTML.contains(marker),
                "UI missing unified panel marker: {marker}"
            );
        }
        for brand in ["vag", "fiat", "psa", "mb", "renault", "opel"] {
            assert!(
                WEB_HTML.contains(&format!("<option value=\"{brand}\"></option>")),
                "UI missing unified brand alias option: {brand}"
            );
        }
        for kind in [
            "all", "dtc", "did", "ecu", "coding", "can", "manual", "routine", "seedkey",
        ] {
            assert!(
                WEB_HTML.contains(&format!("<option value=\"{kind}\">{kind}</option>")),
                "UI missing unified kind option: {kind}"
            );
        }
        assert!(
            WEB_HTML.contains("authGet('/api/unified/search?'"),
            "search panel must fetch /api/unified/search"
        );
        assert!(
            WEB_HTML.contains("authGet('/api/unified/status')"),
            "status panel must fetch /api/unified/status"
        );
        assert!(
            WEB_HTML.contains("method:'GET'"),
            "unified panel fetches must be read-only GET requests"
        );
        assert!(
            !WEB_HTML.contains("innerHTML+="),
            "UI must not append untrusted data via innerHTML"
        );
        assert!(
            !WEB_HTML.contains("innerHTML=String"),
            "UI must not inject strings via innerHTML"
        );
        assert!(
            !WEB_HTML.contains("innerHTML=r."),
            "UI must not inject result rows via innerHTML"
        );
    }

    #[test]
    fn web_html_has_db_topology_and_live_db_panel() {
        for marker in [
            "DB Topoloji ile Tara",
            "scan --from-db",
            "--from-db",
            "DB Canlı Veri",
            "live-db",
            "/api/unified/topology?brand=",
            "id=\"dbTopoPanel\"",
            "id=\"dbBrand\"",
            "id=\"btnDbFromDbScan\"",
            "id=\"btnDbLive\"",
            "id=\"dbLiveQuery\"",
            "id=\"btnDbTopology\"",
            "id=\"dbTopoOut\"",
            "function dbBrandValue",
            "function dbTopology",
            "Salt-okunur / read-only",
            "vehicle_verified:false",
            "__OPENLAUNCH_TOKEN__",
        ] {
            assert!(
                WEB_HTML.contains(marker),
                "UI missing DB topology panel marker: {marker}"
            );
        }
        assert!(
            WEB_HTML.contains("run(['scan', dbBrandValue(), '--from-db'])"),
            "UI missing DB topology scan --from-db action"
        );
        assert!(
            WEB_HTML.contains("run(['live-db', dbBrandValue(), queryValue])"),
            "UI missing live-db action"
        );
        assert!(
            WEB_HTML.contains("authGet('/api/unified/topology?brand='+encodeURIComponent(brand))"),
            "UI missing /api/unified/topology fetch"
        );
        assert!(
            WEB_HTML.contains("out.textContent=JSON.stringify(d,null,2)"),
            "DB topology output must render via textContent"
        );
    }

    #[test]
    fn web_html_has_tr_polish_markers() {
        for marker in [
            "id=\"unifiedUnverified\"",
            "Doğrulanmamış veri / Unverified data",
            "vehicle_verified: false",
            "function confidenceBadge",
            "function unverifiedBadge",
            "generic_sae_tr_backfill",
            "multi_source_confirmed",
            "auto_glossary_tr",
            "badge.conf-backfill",
            "badge.conf-multi",
            "badge.conf-other",
            "badge.conf-default",
            ".trbox{",
            ".trdesc{",
            "makeNode('div','trbox')",
            "makeNode('span','badge '+cls",
            "raw confidence: ",
        ] {
            assert!(
                WEB_HTML.contains(marker),
                "UI missing TR polish marker: {marker}"
            );
        }
        let results_fn = WEB_HTML
            .split("function renderUnifiedResults")
            .nth(1)
            .and_then(|s| s.split("function unifiedSearchParams").next())
            .expect("renderUnifiedResults function");
        for marker in [
            "description_tr",
            "title_tr",
            "confidenceBadge",
            "unverifiedBadge",
            "trbox",
            "trdesc",
        ] {
            assert!(
                results_fn.contains(marker),
                "unified results renderer missing TR polish marker: {marker}"
            );
        }
        assert!(
            !results_fn.contains("innerHTML"),
            "unified results renderer must use safe DOM APIs instead of innerHTML"
        );
        let conf_fn = WEB_HTML
            .split("function confidenceBadge")
            .nth(1)
            .and_then(|s| s.split("function unverifiedBadge").next())
            .expect("confidenceBadge function");
        assert!(
            !conf_fn.contains("innerHTML"),
            "confidence badge must use safe DOM APIs instead of innerHTML"
        );
        for marker in [
            "conf-backfill",
            "conf-multi",
            "conf-other",
            "conf-default",
            "generic_sae_tr_backfill",
            "multi_source_confirmed",
            "auto_glossary_tr",
        ] {
            assert!(
                conf_fn.contains(marker),
                "confidenceBadge missing tier marker: {marker}"
            );
        }
    }

    #[test]
    fn web_html_includes_live_chart() {
        for marker in [
            "<canvas id=\"chart\"",
            "function collectSeries",
            "function renderChart",
            "getContext('2d')",
            "per-series scale",
        ] {
            assert!(WEB_HTML.contains(marker), "UI missing chart marker: {marker}");
        }
        // The chart is fed after every API response (samples-based commands).
        assert!(
            WEB_HTML.contains("renderChart(out)"),
            "chart not wired into run()"
        );
    }

    #[test]
    fn web_html_covers_file_macro_and_actuate_controls() {
        for marker in [
            "live-file",
            "live-obdb",
            "function-file",
            "run-file",
            "service-catalog",
            "macro",
            "actuate",
            "ecufile",
        ] {
            assert!(WEB_HTML.contains(marker), "UI missing control: {marker}");
        }
    }

    #[test]
    fn web_api_runs_macro_and_live_file() {
        let base = test_parsed(SafetyMode::Simulation);
        let dir = std::env::temp_dir();
        let macro_path = dir.join("openlaunch-web-smoke-macro.json");
        std::fs::write(
            &macro_path,
            r#"{"name":"Smoke","steps":[{"name":"session","tx":"10 03","expect":"50 03"},{"name":"vin","tx":"22 F1 90","expect_prefix":"62 F1 90"}]}"#,
        )
        .unwrap();
        let body = format!(
            "{{\"args\":[\"macro\",\"renault\",\"{}\"]}}",
            macro_path.display().to_string().replace('\\', "\\\\")
        );
        let req = format!(
            "POST /api/run HTTP/1.1\r\nHost: x\r\nContent-Length: {}\r\n\r\n{}",
            body.len(),
            body
        );
        let (status, resp) = handle_http_request(req.as_bytes(), &base);
        assert_eq!(status, 200);
        assert!(resp.contains("\"ok\":true"), "{resp}");
        assert!(resp.contains("\"passed\":true"), "{resp}");

        let live_path = dir.join("openlaunch-web-smoke-live.json");
        std::fs::write(
            &live_path,
            r#"{"endian":"Big","ecuname":"EMS_TEST","obd":{"protocol":"CAN","send_id":"7E0","recv_id":"7E8"},"devices":[],"requests":[{"name":"ReadEngineSpeed","sentbytes":"22 20 01","receivebyte_dataitems":{"EngineSpeed":{"firstbyte":4}}}],"data":{"EngineSpeed":{"bitscount":16,"bytescount":2,"scaled":true,"step":1,"offset":0,"divideby":4,"unit":"rpm"}}}"#,
        )
        .unwrap();
        let body = format!(
            "{{\"args\":[\"live-file\",\"{}\",\"renault\",\"0\"]}}",
            live_path.display().to_string().replace('\\', "\\\\")
        );
        let req = format!(
            "POST /api/run HTTP/1.1\r\nHost: x\r\nContent-Length: {}\r\n\r\n{}",
            body.len(),
            body
        );
        let (status, resp) = handle_http_request(req.as_bytes(), &base);
        assert_eq!(status, 200);
        assert!(resp.contains("780 rpm"), "{resp}");

        // Per-request ecu_file: health picks up the imported section.
        let obdb_path = dir.join("openlaunch-web-smoke-obdb.json");
        std::fs::write(
            &obdb_path,
            r#"{"commands":[{"hdr":"7E0","rax":"7E8","cmd":{"22":"2001"},"signals":[{"id":"RPM","name":"Engine speed","fmt":{"len":16,"div":4,"unit":"rpm"}}]}]}"#,
        )
        .unwrap();
        let body = format!(
            "{{\"args\":[\"health\",\"renault\"],\"ecu_file\":\"{}\"}}",
            obdb_path.display().to_string().replace('\\', "\\\\")
        );
        let req = format!(
            "POST /api/run HTTP/1.1\r\nHost: x\r\nContent-Length: {}\r\n\r\n{}",
            body.len(),
            body
        );
        let (status, resp) = handle_http_request(req.as_bytes(), &base);
        assert_eq!(status, 200);
        assert!(resp.contains("\"imported\":{"), "{resp}");
        assert!(resp.contains("rpm"), "{resp}");
    }

    #[test]
    fn functions_catalog_includes_odx_routines() {
        let dir = std::env::temp_dir();
        let odx_path = dir.join("openlaunch-web-smoke.odx-d");
        std::fs::write(
            &odx_path,
            r##"<ODX><DIAG-LAYER-CONTAINER><BASE-VARIANTS><BASE-VARIANT><SHORT-NAME>EMS_TEST</SHORT-NAME><DIAG-DATA-DICTIONARY><DATA-OBJECT-PROPS><DATA-OBJECT-PROP ID="ems.DOP.rpm"><SHORT-NAME>rpm</SHORT-NAME><COMPU-METHOD><CATEGORY>LINEAR</CATEGORY><COMPU-INTERNAL-TO-PHYS><COMPU-SCALES><COMPU-SCALE><LOWER-LIMIT>0</LOWER-LIMIT><UPPER-LIMIT>65535</UPPER-LIMIT><FACTOR>1</FACTOR><DENOMINATOR>4</DENOMINATOR></COMPU-SCALE></COMPU-SCALES></COMPU-INTERNAL-TO-PHYS></COMPU-METHOD><DIAG-CODED-TYPE BASE-DATA-TYPE="A_UINT32"><BIT-LENGTH>16</BIT-LENGTH></DIAG-CODED-TYPE><PHYSICAL-TYPE BASE-DATA-TYPE="A_UINT32" /><UNIT-REF ID-REF="ems.unit.rpm" /></DATA-OBJECT-PROP><DATA-OBJECT-PROP ID="ems.DOP.flag"><SHORT-NAME>flag</SHORT-NAME><COMPU-METHOD><CATEGORY>IDENTICAL</CATEGORY></COMPU-METHOD><DIAG-CODED-TYPE BASE-DATA-TYPE="A_UINT32"><BIT-LENGTH>4</BIT-LENGTH></DIAG-CODED-TYPE><PHYSICAL-TYPE BASE-DATA-TYPE="A_UINT32" /></DATA-OBJECT-PROP></DATA-OBJECT-PROPS></DIAG-DATA-DICTIONARY><REQUESTS><REQUEST ID="ems.RQ.read_rpm"><SHORT-NAME>read_rpm</SHORT-NAME><PARAMS><PARAM xsi:type="CODED-CONST"><SHORT-NAME>sid</SHORT-NAME><BYTE-POSITION>0</BYTE-POSITION><CODED-VALUE>34</CODED-VALUE></PARAM><PARAM xsi:type="CODED-CONST"><SHORT-NAME>did_hi</SHORT-NAME><BYTE-POSITION>1</BYTE-POSITION><CODED-VALUE>32</CODED-VALUE></PARAM><PARAM xsi:type="CODED-CONST"><SHORT-NAME>did_lo</SHORT-NAME><BYTE-POSITION>2</BYTE-POSITION><CODED-VALUE>1</CODED-VALUE></PARAM></PARAMS></REQUEST><REQUEST ID="ems.RQ.oil_reset"><SHORT-NAME>oil_reset</SHORT-NAME><PARAMS><PARAM xsi:type="CODED-CONST"><SHORT-NAME>sid</SHORT-NAME><BYTE-POSITION>0</BYTE-POSITION><CODED-VALUE>49</CODED-VALUE></PARAM><PARAM xsi:type="CODED-CONST"><SHORT-NAME>sub</SHORT-NAME><BYTE-POSITION>1</BYTE-POSITION><CODED-VALUE>1</CODED-VALUE></PARAM><PARAM xsi:type="CODED-CONST"><SHORT-NAME>rid_hi</SHORT-NAME><BYTE-POSITION>2</BYTE-POSITION><CODED-VALUE>255</CODED-VALUE></PARAM><PARAM xsi:type="CODED-CONST"><SHORT-NAME>rid_lo</SHORT-NAME><BYTE-POSITION>3</BYTE-POSITION><CODED-VALUE>0</CODED-VALUE></PARAM><PARAM xsi:type="VALUE"><SHORT-NAME>confirm</SHORT-NAME><BYTE-POSITION>4</BYTE-POSITION><DOP-REF ID-REF="ems.DOP.flag"/></PARAM></PARAMS></REQUEST></REQUESTS><POS-RESPONSES><POS-RESPONSE ID="ems.PR.read_rpm"><SHORT-NAME>read_rpm</SHORT-NAME><PARAMS><PARAM xsi:type="CODED-CONST"><SHORT-NAME>sid</SHORT-NAME><BYTE-POSITION>0</BYTE-POSITION><CODED-VALUE>98</CODED-VALUE></PARAM><PARAM xsi:type="VALUE"><SHORT-NAME>rpm</SHORT-NAME><BYTE-POSITION>3</BYTE-POSITION><DOP-REF ID-REF="ems.DOP.rpm"/></PARAM></PARAMS></POS-RESPONSE></POS-RESPONSES><DIAG-SERVICES><DIAG-SERVICE ID="ems.service.read_rpm" SEMANTIC="READ"><SHORT-NAME>read_rpm</SHORT-NAME><REQUEST-REF ID-REF="ems.RQ.read_rpm"/><POS-RESPONSE-REFS><POS-RESPONSE-REF ID-REF="ems.PR.read_rpm"/></POS-RESPONSE-REFS></DIAG-SERVICE><DIAG-SERVICE ID="ems.service.oil_reset" SEMANTIC="ROUTINE"><SHORT-NAME>oil_reset</SHORT-NAME><REQUEST-REF ID-REF="ems.RQ.oil_reset"/></DIAG-SERVICE></DIAG-SERVICES></BASE-VARIANT></BASE-VARIANTS><UNITS><UNIT ID="ems.unit.rpm"><SHORT-NAME>rpm</SHORT-NAME></UNIT></UNITS></DIAG-LAYER-CONTAINER></ODX>"##,
        )
        .unwrap();
        let mut parsed = test_parsed(SafetyMode::Simulation);
        parsed.ecu_file = Some(odx_path.display().to_string());

        parsed.args = ["functions", "renault"].iter().map(|s| s.to_string()).collect();
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"source\":\"odx\""), "catalog missing odx entries: {out}");
        assert!(out.contains("\"oil_reset\""), "catalog missing oil_reset: {out}");
        assert!(out.contains("\"routine_id\":\"0xFF00\""), "routine id missing: {out}");

        parsed.args = ["function", "renault", "oil_reset"].iter().map(|s| s.to_string()).collect();
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"source\":\"odx\""), "function run not odx: {out}");
        assert!(out.contains("\"status\":1"), "routine status missing: {out}");

        parsed.args = ["live", "renault", "0"].iter().map(|s| s.to_string()).collect();
        let out = run(&parsed).unwrap();
        assert!(out.contains("rpm"), "live odx missing rpm: {out}");
        let _ = std::fs::remove_file(&odx_path);
    }

    #[test]
    fn obd_live_watch_pending_reports_baseline_codes() {
        let mut parsed = test_parsed(SafetyMode::Simulation);
        parsed.interval_ms = 0;
        parsed.watch_pending = true;
        parsed.args = vec![
            "obd-live".into(),
            "renault".into(),
            "0C,42".into(),
            "2".into(),
        ];
        let out = run(&parsed).unwrap();
        assert!(
            out.contains("\"pending\":{\"codes\":[\"P0301\",\"P0171\"],\"new\":[]}"),
            "{out}"
        );
        assert!(out.contains("\"new_pending\":[]"), "{out}");
        // Without the flag the sample shape is unchanged (no pending object).
        parsed.watch_pending = false;
        let out = run(&parsed).unwrap();
        assert!(!out.contains("\"pending\""), "{out}");
        assert!(!out.contains("new_pending"), "{out}");
    }

    #[test]
    fn correlate_command_ranks_hidden_series() {
        let dir = std::env::temp_dir();
        let ref_path = dir.join(format!("openlaunch-cli-correlate-ref-{}.json", std::process::id()));
        let cand_path = dir.join(format!("openlaunch-cli-correlate-cand-{}.json", std::process::id()));
        std::fs::write(
            &ref_path,
            r#"{"command":"obd-live","samples":[
                {"t_ms":1,"readings":[{"pid":"0x0D","name":"Vehicle speed","value":0,"unit":"km/h"}]},
                {"t_ms":2,"readings":[{"pid":"0x0D","name":"Vehicle speed","value":10,"unit":"km/h"}]},
                {"t_ms":3,"readings":[{"pid":"0x0D","name":"Vehicle speed","value":20,"unit":"km/h"}]},
                {"t_ms":4,"readings":[{"pid":"0x0D","name":"Vehicle speed","value":30,"unit":"km/h"}]}
            ]}"#,
        )
        .unwrap();
        std::fs::write(
            &cand_path,
            r#"{"command":"live","samples":[
                {"t_ms":1,"readings":[{"did":"0x2005","name":"hidden speed","value":1},{"did":"0x2006","name":"noise","value":4}]},
                {"t_ms":2,"readings":[{"did":"0x2005","name":"hidden speed","value":21},{"did":"0x2006","name":"noise","value":9}]},
                {"t_ms":3,"readings":[{"did":"0x2005","name":"hidden speed","value":41},{"did":"0x2006","name":"noise","value":2}]},
                {"t_ms":4,"readings":[{"did":"0x2005","name":"hidden speed","value":61},{"did":"0x2006","name":"noise","value":7}]}
            ]}"#,
        )
        .unwrap();
        let mut parsed = test_parsed(SafetyMode::Simulation);
        parsed.args = vec![
            "correlate".into(),
            ref_path.to_string_lossy().to_string(),
            cand_path.to_string_lossy().to_string(),
            "0.9".into(),
        ];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"command\":\"correlate\""), "{out}");
        assert!(out.contains("\"reference\":\"0x0D Vehicle speed\""), "{out}");
        assert!(out.contains("\"candidate\":\"0x2005 hidden speed\""), "{out}");
        assert!(out.contains("\"direction\":\"positive\""), "{out}");
        assert!(out.contains("\"count\":1"), "{out}");

        parsed.args[3] = "1.5".into();
        assert!(run(&parsed).is_err());
        let _ = std::fs::remove_file(&ref_path);
        let _ = std::fs::remove_file(&cand_path);
    }

    #[test]
    fn equation_and_dbc_commands_smoke() {
        let mut parsed = test_parsed(SafetyMode::Simulation);
        parsed.args = vec!["obd-eval".into(), "(A*256+B)/4".into(), "0C30".into()];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"value\":780"), "{out}");
        // Malformed expression is rejected cleanly.
        parsed.args = vec!["obd-eval".into(), "A +".into(), "0C".into()];
        assert!(run(&parsed).is_err());

        let dir = std::env::temp_dir();
        let path = dir.join(format!("openlaunch-cli-dbc-{}.dbc", std::process::id()));
        std::fs::write(
            &path,
            "VERSION \"\"\nBO_ 256 EngineData: 8 ECM\n SG_ Rpm : 0|16@0+ (0.25,0) [0|16383.75] \"rpm\" ECU\n SG_ Temp : 16|8@0+ (1,-40) [0|215] \"degC\" ECU\nBO_ 2452903544 ExtMsg: 4 ECU\n SG_ Big16 : 7|16@1+ (1,0) [0|65535] \"raw\" ECU\n",
        )
        .unwrap();
        let p = path.to_string_lossy().to_string();

        // Summary mode lists both messages.
        parsed.args = vec!["dbc".into(), p.clone()];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"count\":2"), "{out}");
        assert!(out.contains("\"name\":\"EngineData\""), "{out}");
        assert!(out.contains("\"id\":\"0x12345678\""), "{out}");
        assert!(out.contains("\"extended\":true"), "{out}");

        // Decode by name: little-endian Rpm 0x0C30 * 0.25 = 780, Temp 0x50 - 40 = 40.
        parsed.args = vec!["dbc".into(), p.clone(), "EngineData".into(), "300C50".into()];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"text\":\"780 rpm\""), "{out}");
        assert!(out.contains("\"text\":\"40 degC\""), "{out}");

        // Decode extended frame by hex id: big-endian 16-bit 0x1234.
        parsed.args = vec!["dbc".into(), p.clone(), "0x12345678".into(), "1234".into()];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"raw\":4660"), "{out}");

        parsed.args = vec!["dbc".into(), p.clone(), "NoSuchMsg".into(), "00".into()];
        assert!(run(&parsed).is_err());
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn dtc_resolver_cli_reports_tier_and_source() {
        let dir = std::env::temp_dir();
        let path = dir.join(format!("openlaunch-cli-dtc-table-{}.json", std::process::id()));
        std::fs::write(
            &path,
            r#"{"tables":{
                "renault":{"P0301":{"description":"Renault brand misfire","description_tr":"Renault marka ateşleme"}},
                "dacia":{"P0171":"Dacia family lean"},
                "gm":{"P1234":"GM family code"}
            }}"#,
        )
        .unwrap();
        let p = path.to_string_lossy().to_string();

        // Tier 1 (brand:renault) + tier 2 (family:dacia via renault chain).
        let mut parsed = test_parsed(SafetyMode::Simulation);
        parsed.dtc_table = Some(p.clone());
        parsed.args = vec!["read-dtc".into(), "renault".into(), "0".into()];
        let out = run(&parsed).unwrap();
        assert!(
            out.contains("\"description\":\"Renault brand misfire\""),
            "{out}"
        );
        assert!(out.contains("\"dtc_tier\":1"), "{out}");
        assert!(out.contains("\"dtc_source\":\"brand:renault\""), "{out}");
        assert!(out.contains("\"description\":\"Dacia family lean\""), "{out}");
        assert!(out.contains("\"dtc_tier\":2"), "{out}");
        assert!(out.contains("\"dtc_source\":\"family:dacia\""), "{out}");
        assert!(
            out.contains("\"description_tr\":\"Sistem çok fakir"),
            "{out}"
        );

        // Tier 3 without a table: builtin source.
        let mut plain = test_parsed(SafetyMode::Simulation);
        plain.args = vec!["dtc-info".into(), "renault".into(), "0".into()];
        let out = run(&plain).unwrap();
        assert!(out.contains("\"dtc_tier\":3"), "{out}");
        assert!(out.contains("\"dtc_source\":\"builtin\""), "{out}");

        // dtc-info uses the table as well.
        parsed.args = vec!["dtc-info".into(), "renault".into(), "0".into()];
        let out = run(&parsed).unwrap();
        assert!(
            out.contains("\"description\":\"Renault brand misfire\""),
            "{out}"
        );
        assert!(out.contains("\"dtc_tier\":1"), "{out}");

        // kwp-dtc (fiat pack) also resolves through the table.
        std::fs::write(
            &path,
            r#"{"tables":{"fiat":{"P0401":"Fiat EGR brand code"}}}"#,
        )
        .unwrap();
        parsed.dtc_table = Some(p.clone());
        parsed.args = vec!["kwp-dtc".into(), "fiat".into()];
        let out = run(&parsed).unwrap();
        assert!(
            out.contains("\"description\":\"Fiat EGR brand code\""),
            "{out}"
        );
        assert!(out.contains("\"dtc_source\":\"brand:fiat\""), "{out}");

        // Missing table file is a clean error.
        parsed.dtc_table = Some("/nonexistent/dtc-table.json".into());
        assert!(run(&parsed).is_err());
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn kwp1281_commands_smoke_in_sim_and_real() {
        let mut parsed = test_parsed(SafetyMode::Simulation);
        parsed.args = vec!["kwp1281-ident".into(), "vag".into()];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"protocol_version\":1281"), "{out}");
        assert!(out.contains("OPENLAUNCH KWP1281"), "{out}");

        parsed.args = vec!["kwp1281-dtc".into(), "vag".into()];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"code\":\"00515\""), "{out}");
        assert!(out.contains("\"code\":\"00513\""), "{out}");

        parsed.args = vec!["kwp1281-live".into(), "vag".into(), "1".into()];
        let out = run(&parsed).unwrap();
        assert!(out.contains("780.0 rpm"), "{out}");
        assert!(out.contains("14.2 V"), "{out}");

        parsed.args = vec!["kwp1281-clear".into(), "vag".into()];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"cleared\":true"), "{out}");

        // Real mode: reads allowed, clear blocked by the core gate.
        let mut real = test_parsed(SafetyMode::RealReadOnly);
        real.args = vec!["kwp1281-dtc".into(), "vag".into()];
        assert!(run(&real).unwrap().contains("\"code\":\"00515\""));
        real.args = vec!["kwp1281-live".into(), "vag".into(), "1".into()];
        assert!(run(&real).unwrap().contains("780.0 rpm"));
        real.args = vec!["kwp1281-clear".into(), "vag".into()];
        assert!(run(&real).is_err());
    }

    #[test]
    fn battery_test_command_reports_pass_in_sim_and_real() {
        for mode in [SafetyMode::Simulation, SafetyMode::RealReadOnly] {
            let mut parsed = test_parsed(mode);
            parsed.interval_ms = 0;
            parsed.args = vec!["battery-test".to_string(), "renault".to_string()];
            let out = run(&parsed).unwrap();
            assert!(out.contains("\"command\":\"battery-test\""), "{out}");
            assert!(out.contains("\"overall\":\"pass\""), "{out}");
            assert!(out.contains("\"stage\":\"crank\""), "{out}");
            assert!(out.contains("9.80"), "{out}");
            assert!(out.contains("\"voltage\":12.60"), "{out}");
        }
    }

    #[test]
    fn lbl_resolve_cli() {
        let dir = std::env::temp_dir().join(format!("openlaunch-cli-lbl-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("038-906-019.LBL"),
            "001,0,Base\n001,1,Engine Speed,(G28),Range: 0...6800 RPM\nREDIRECT,038-906-019-130.LBL,BH,BP ; ASZ\n",
        )
        .unwrap();
        std::fs::write(
            dir.join("038-906-019-130.LBL"),
            "001,0,ASZ 130HP\nA001,0,Adapt\nA001,1,Injection Quantity\n",
        )
        .unwrap();
        let d = dir.to_string_lossy().to_string();

        let mut parsed = test_parsed(SafetyMode::Simulation);
        parsed.args = vec!["lbl".into(), d.clone(), "038 906 019 BH".into()];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"redirected\":true"), "{out}");
        assert!(out.contains("\"file\":\"038-906-019-130.LBL\""), "{out}");
        assert!(
            out.contains("\"chain\":[\"038-906-019.LBL\",\"038-906-019-130.LBL\"]"),
            "{out}"
        );
        assert!(out.contains("\"suffix\":\"BH\""), "{out}");
        assert!(out.contains("\"title\":\"ASZ 130HP\""), "{out}");
        assert!(out.contains("\"adaptation\":true"), "{out}");
        assert!(out.contains("\"text\":\"Injection Quantity\""), "{out}");

        // Non-matching suffix keeps the generic file's own blocks.
        parsed.args = vec!["lbl".into(), d.clone(), "038 906 019 ZZ".into()];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"redirected\":false"), "{out}");
        assert!(out.contains("\"file\":\"038-906-019.LBL\""), "{out}");
        assert!(out.contains("\"summary\":\"Base: Engine Speed\""), "{out}");
        assert!(out.contains("\"extra\":[\"(G28)\",\"Range: 0...6800 RPM\"]"), "{out}");

        // Unknown part number errors.
        parsed.args = vec!["lbl".into(), d.clone(), "999 999 999 ZZ".into()];
        assert!(run(&parsed).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn x431_cli_parses_log_and_limits_rows() {
        fn put_u16(buf: &mut [u8], off: usize, v: u16) {
            buf[off..off + 2].copy_from_slice(&v.to_le_bytes());
        }
        fn put_u32(buf: &mut [u8], off: usize, v: u32) {
            buf[off..off + 4].copy_from_slice(&v.to_le_bytes());
        }
        let point_values = [
            "Engine Speed",
            "Coolant Temp",
            "Engine RPM",
            "Coolant °C",
            "780",
            "90",
            "1450",
            "92",
        ];
        let mut buf = vec![0u8; 0x310];
        put_u32(&mut buf, 0x0c, 0x2f0);
        put_u16(&mut buf, 0x11c, 0x200);
        buf[0x134] = 8;
        for (i, idx) in [9u16, 10, 11, 12].iter().enumerate() {
            put_u16(&mut buf, 0x138 + i * 4, *idx);
        }
        put_u32(&mut buf, 0x208, 16);
        for (i, idx) in [13u16, 14, 15, 16].iter().enumerate() {
            put_u16(&mut buf, 0x210 + i * 4, *idx);
        }
        for i in 0..8 {
            put_u16(&mut buf, 0x300 + i * 2, 2);
        }
        let mut pos = 0x310usize;
        buf.resize(
            pos + point_values.iter().map(|pv| pv.len() + 3).sum::<usize>(),
            0,
        );
        for pv in point_values {
            let len = pv.len() + 3;
            put_u16(&mut buf, pos, len as u16);
            buf[pos + 2..pos + 2 + pv.len()].copy_from_slice(pv.as_bytes());
            buf[pos + 2 + pv.len()] = 0;
            pos += len;
        }
        buf.truncate(pos);
        let path = std::env::temp_dir().join(format!(
            "openlaunch-cli-x431-{}.dzx",
            std::process::id()
        ));
        std::fs::write(&path, &buf).unwrap();
        let p = path.to_string_lossy().to_string();

        let mut parsed = test_parsed(SafetyMode::Simulation);
        parsed.args = vec!["x431".into(), p.clone()];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"command\":\"x431\""), "{out}");
        assert!(out.contains("\"column_count\":2"), "{out}");
        assert!(out.contains("\"total_rows\":2"), "{out}");
        assert!(out.contains("\"point_count\":8"), "{out}");
        assert!(
            out.contains("\"columns\":[\"Num\",\"1. Engine Speed (Engine RPM)\",\"2. Coolant Temp (Coolant °C)\"]"),
            "{out}"
        );
        assert!(
            out.contains("\"rows\":[[\"1\",\"780\",\"90\"],[\"2\",\"1450\",\"92\"]]"),
            "{out}"
        );

        // Optional row limit trims returned samples but keeps total_rows.
        parsed.args = vec!["x431".into(), p.clone(), "1".into()];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"total_rows\":2"), "{out}");
        assert!(out.contains("\"rows\":[[\"1\",\"780\",\"90\"]]"), "{out}");

        // Corrupt file and missing argument error.
        std::fs::write(&path, b"short").unwrap();
        assert!(run(&parsed).is_err());
        parsed.args = vec!["x431".into()];
        assert!(run(&parsed).is_err());
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn odx_dtc_dops_cli() {
        let dir = std::env::temp_dir();
        let path = dir.join(format!("openlaunch-cli-odx-dtc-{}.odx-d", std::process::id()));
        let xml = r#"<ODX><DIAG-LAYER-CONTAINER><BASE-VARIANTS><BASE-VARIANT ID="b"><SHORT-NAME>EMS</SHORT-NAME>
<DIAG-DATA-DICTIONARY-SPEC><DTC-DOPS><DTC-DOP ID="dop.base"><SHORT-NAME>EngineDTCs</SHORT-NAME><DTCS>
<DTC ID="dtc.p0301"><SHORT-NAME>P0301</SHORT-NAME><TROUBLE-CODE>769</TROUBLE-CODE><DISPLAY-TROUBLE-CODE>P0301</DISPLAY-TROUBLE-CODE><TEXT>Cylinder 1 misfire detected</TEXT><LEVEL>2</LEVEL></DTC>
<DTC ID="dtc.p0420" IS-TEMPORARY="true"><SHORT-NAME>P0420</SHORT-NAME><TROUBLE-CODE>1056</TROUBLE-CODE><TEXT>Catalyst efficiency low</TEXT></DTC>
</DTCS></DTC-DOP></DTC-DOPS></DIAG-DATA-DICTIONARY-SPEC>
</BASE-VARIANT></BASE-VARIANTS><ECU-VARIANTS><ECU-VARIANT ID="c"><SHORT-NAME>CHILD</SHORT-NAME><PARENT-REFS><PARENT-REF ID-REF="b"/></PARENT-REFS>
<DIAG-DATA-DICTIONARY-SPEC><DTC-DOPS><DTC-DOP ID="dop.child"><SHORT-NAME>ChildDTCs</SHORT-NAME><DTCS>
<DTC ID="dtc.p0302"><SHORT-NAME>P0302</SHORT-NAME><TROUBLE-CODE>770</TROUBLE-CODE><TEXT>Cylinder 2 misfire detected</TEXT></DTC>
</DTCS><LINKED-DTC-DOPS><LINKED-DTC-DOP><DTC-DOP-REF ID-REF="dop.base"/><NOT-INHERITED-DTC-SNREFS><NOT-INHERITED-DTC-SNREF SHORT-NAME="P0420"/></NOT-INHERITED-DTC-SNREFS></LINKED-DTC-DOP></LINKED-DTC-DOPS></DTC-DOP></DTC-DOPS></DIAG-DATA-DICTIONARY-SPEC>
</ECU-VARIANT></ECU-VARIANTS></DIAG-LAYER-CONTAINER></ODX>"#;
        std::fs::write(&path, xml).unwrap();
        let p = path.to_string_lossy().to_string();

        let mut parsed = test_parsed(SafetyMode::Simulation);
        parsed.args = vec!["odx".into(), p.clone()];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"dtc_dops\":["), "{out}");
        assert!(
            out.contains("\"code\":\"P0301\",\"trouble_code\":769,\"display_code\":\"P0301\",\"text\":\"Cylinder 1 misfire detected\",\"level\":2,\"is_temporary\":false"),
            "{out}"
        );
        assert!(out.contains("\"code\":\"P0420\",\"trouble_code\":1056,\"display_code\":null"), "{out}");
        assert!(out.contains("\"is_temporary\":true"), "{out}");

        // Flattened child: own P0302 then inherited P0301, excluded P0420.
        parsed.args = vec!["odx".into(), p.clone(), "CHILD".into()];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"name\":\"ChildDTCs\""), "{out}");
        assert!(out.contains("\"name\":\"EngineDTCs\""), "{out}");
        assert!(out.contains("Cylinder 2 misfire detected"), "{out}");
        assert!(out.contains("Cylinder 1 misfire detected"), "{out}");
        // Child's effective DTC list excludes P0420 (the inherited base
        // DTC-DOP still lists it in its own dtcs array).
        let child_seg = out
            .split("\"name\":\"ChildDTCs\"")
            .nth(1)
            .expect("ChildDTCs segment");
        let child_seg = child_seg
            .split("{\"id\":\"dop.base\"")
            .next()
            .expect("base DOP after child");
        assert!(!child_seg.contains("Catalyst efficiency low"), "{child_seg}");
        assert!(!child_seg.contains("\"P0420\""), "{child_seg}");
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn odx_variant_flatten_cli() {
        let dir = std::env::temp_dir();
        let path = dir.join(format!("openlaunch-cli-odx-variant-{}.odx-d", std::process::id()));
        let xml = r#"<ODX><DIAG-LAYER-CONTAINER><BASE-VARIANTS><BASE-VARIANT ID="b"><SHORT-NAME>BASE_E</SHORT-NAME><DIAG-DATA-DICTIONARY-SPEC><DATA-OBJECT-PROPS><DATA-OBJECT-PROP ID="b.d"><SHORT-NAME>rpm</SHORT-NAME><COMPU-METHOD><CATEGORY>IDENTICAL</CATEGORY></COMPU-METHOD><DIAG-CODED-TYPE BASE-DATA-TYPE="A_UINT32"><BIT-LENGTH>8</BIT-LENGTH></DIAG-CODED-TYPE><PHYSICAL-TYPE BASE-DATA-TYPE="A_UINT32" /></DATA-OBJECT-PROP><DATA-OBJECT-PROP ID="b.drop"><SHORT-NAME>drop</SHORT-NAME><COMPU-METHOD><CATEGORY>IDENTICAL</CATEGORY></COMPU-METHOD><DIAG-CODED-TYPE BASE-DATA-TYPE="A_UINT32"><BIT-LENGTH>8</BIT-LENGTH></DIAG-CODED-TYPE><PHYSICAL-TYPE BASE-DATA-TYPE="A_UINT32" /></DATA-OBJECT-PROP></DATA-OBJECT-PROPS></DIAG-DATA-DICTIONARY-SPEC><DIAG-COMMS><DIAG-SERVICE ID="b.s" SEMANTIC="READ"><SHORT-NAME>read</SHORT-NAME><REQUEST-REF ID-REF="b.rq"/><POS-RESPONSE-REFS><POS-RESPONSE-REF ID-REF="b.pr"/></POS-RESPONSE-REFS></DIAG-SERVICE><DIAG-SERVICE ID="b.s2" SEMANTIC="READ"><SHORT-NAME>drop_svc</SHORT-NAME><REQUEST-REF ID-REF="b.rq"/><POS-RESPONSE-REFS><POS-RESPONSE-REF ID-REF="b.pr"/></POS-RESPONSE-REFS></DIAG-SERVICE></DIAG-COMMS><REQUESTS><REQUEST ID="b.rq"><SHORT-NAME>read</SHORT-NAME><PARAMS><PARAM xsi:type="CODED-CONST"><SHORT-NAME>sid</SHORT-NAME><BYTE-POSITION>0</BYTE-POSITION><CODED-VALUE>34</CODED-VALUE></PARAM></PARAMS></REQUEST></REQUESTS><POS-RESPONSES><POS-RESPONSE ID="b.pr"><SHORT-NAME>read</SHORT-NAME><PARAMS><PARAM xsi:type="CODED-CONST"><SHORT-NAME>sid</SHORT-NAME><BYTE-POSITION>0</BYTE-POSITION><CODED-VALUE>98</CODED-VALUE></PARAM></PARAMS></POS-RESPONSE></POS-RESPONSES></BASE-VARIANT></BASE-VARIANTS><ECU-VARIANTS><ECU-VARIANT ID="c"><SHORT-NAME>CHILD</SHORT-NAME><PARENT-REFS><PARENT-REF ID-REF="b" xsi:type="BASE-VARIANT-REF"><NOT-INHERITED-DIAG-COMMS><NOT-INHERITED-DIAG-COMM><DIAG-COMM-SNREF SHORT-NAME="drop_svc"/></NOT-INHERITED-DIAG-COMM></NOT-INHERITED-DIAG-COMMS><NOT-INHERITED-DOPS><NOT-INHERITED-DOP><DOP-BASE-SNREF SHORT-NAME="drop"/></NOT-INHERITED-DOP></NOT-INHERITED-DOPS></PARENT-REF></PARENT-REFS></ECU-VARIANT></ECU-VARIANTS></DIAG-LAYER-CONTAINER></ODX>"#;
        std::fs::write(&path, xml).unwrap();
        let p = path.to_string_lossy().to_string();

        // Plain summary lists both variants.
        let mut parsed = test_parsed(SafetyMode::Simulation);
        parsed.args = vec!["odx".into(), p.clone()];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"name\":\"CHILD\""), "{out}");
        assert!(out.contains("\"name\":\"BASE_E\""), "{out}");
        assert!(out.contains("\"base\":true"), "{out}");

        // Flattened child: inherits base, drops excluded DOP + service.
        parsed.args = vec!["odx".into(), p.clone(), "CHILD".into()];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"variant\":\"CHILD\""), "{out}");
        assert!(out.contains("\"ecu_name\":\"CHILD\""), "{out}");
        assert!(out.contains("\"data_objects\":1"), "{out}");
        assert!(out.contains("\"services\":[{\"name\":\"read\""), "{out}");
        assert!(!out.contains("drop_svc"), "{out}");

        parsed.args = vec!["odx".into(), p.clone(), "NOPE".into()];
        assert!(run(&parsed).is_err());
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn odx_dir_and_texttable_service_work() {
        let dir = std::env::temp_dir().join(format!("openlaunch-cli-odx-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let part1 = r#"<ODX><DIAG-LAYER-CONTAINER><BASE-VARIANTS><BASE-VARIANT><SHORT-NAME>SPLIT_UI</SHORT-NAME>
<DIAG-DATA-DICTIONARY><DATA-OBJECT-PROPS>
<DATA-OBJECT-PROP ID="u.DOP.state"><SHORT-NAME>gear</SHORT-NAME>
<COMPU-METHOD><CATEGORY>TEXTTABLE</CATEGORY><COMPU-INTERNAL-TO-PHYS><COMPU-SCALES>
<COMPU-SCALE><LOWER-LIMIT>129</LOWER-LIMIT><UPPER-LIMIT>131</UPPER-LIMIT><COMPU-CONST><VT>operating</VT></COMPU-CONST></COMPU-SCALE>
</COMPU-SCALES></COMPU-INTERNAL-TO-PHYS></COMPU-METHOD>
<DIAG-CODED-TYPE BASE-DATA-TYPE="A_UINT32"><BIT-LENGTH>8</BIT-LENGTH></DIAG-CODED-TYPE>
<PHYSICAL-TYPE BASE-DATA-TYPE="A_UINT32" /></DATA-OBJECT-PROP>
</DATA-OBJECT-PROPS></DIAG-DATA-DICTIONARY>
<REQUESTS><REQUEST ID="u.RQ.state"><SHORT-NAME>read_gear</SHORT-NAME><PARAMS>
<PARAM xsi:type="CODED-CONST"><SHORT-NAME>sid</SHORT-NAME><BYTE-POSITION>0</BYTE-POSITION><CODED-VALUE>34</CODED-VALUE></PARAM>
<PARAM xsi:type="CODED-CONST"><SHORT-NAME>did_hi</SHORT-NAME><BYTE-POSITION>1</BYTE-POSITION><CODED-VALUE>32</CODED-VALUE></PARAM>
<PARAM xsi:type="CODED-CONST"><SHORT-NAME>did_lo</SHORT-NAME><BYTE-POSITION>2</BYTE-POSITION><CODED-VALUE>2</CODED-VALUE></PARAM>
</PARAMS></REQUEST></REQUESTS></BASE-VARIANT></BASE-VARIANTS></DIAG-LAYER-CONTAINER></ODX>"#;
        let part2 = r#"<ODX><DIAG-LAYER-CONTAINER><BASE-VARIANTS><BASE-VARIANT><SHORT-NAME>SPLIT_UI</SHORT-NAME>
<POS-RESPONSES><POS-RESPONSE ID="u.PR.state"><SHORT-NAME>read_gear</SHORT-NAME><PARAMS>
<PARAM xsi:type="CODED-CONST"><SHORT-NAME>sid</SHORT-NAME><BYTE-POSITION>0</BYTE-POSITION><CODED-VALUE>98</CODED-VALUE></PARAM>
<PARAM xsi:type="CODED-CONST"><SHORT-NAME>did_hi</SHORT-NAME><BYTE-POSITION>1</BYTE-POSITION><CODED-VALUE>32</CODED-VALUE></PARAM>
<PARAM xsi:type="CODED-CONST"><SHORT-NAME>did_lo</SHORT-NAME><BYTE-POSITION>2</BYTE-POSITION><CODED-VALUE>2</CODED-VALUE></PARAM>
<PARAM xsi:type="VALUE"><SHORT-NAME>gear</SHORT-NAME><BYTE-POSITION>3</BYTE-POSITION><DOP-REF ID-REF="u.DOP.state"/></PARAM>
</PARAMS></POS-RESPONSE></POS-RESPONSES>
<DIAG-SERVICES><DIAG-SERVICE ID="u.service.state" SEMANTIC="READ"><SHORT-NAME>read_gear</SHORT-NAME><REQUEST-REF ID-REF="u.RQ.state"/><POS-RESPONSE-REFS><POS-RESPONSE-REF ID-REF="u.PR.state"/></POS-RESPONSE-REFS></DIAG-SERVICE></DIAG-SERVICES>
</BASE-VARIANT></BASE-VARIANTS></DIAG-LAYER-CONTAINER></ODX>"#;
        std::fs::write(dir.join("01_objects.odx-d"), part1).unwrap();
        std::fs::write(dir.join("02_services.odx-d"), part2).unwrap();
        let path = dir.to_string_lossy().to_string();

        // `odx <dir>` summarizes the merged multi-file database.
        let mut parsed = test_parsed(SafetyMode::Simulation);
        parsed.args = vec!["odx".into(), path.clone()];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"ecu_name\":\"SPLIT_UI\""), "{out}");
        assert!(out.contains("\"data_objects\":1"), "{out}");
        assert!(out.contains("read_gear"), "{out}");

        // run-odx: sim 0x2002 at tick 3 -> 129 -> TEXTTABLE "operating".
        parsed.args = vec![
            "run-odx".into(),
            path.clone(),
            "renault".into(),
            "0".into(),
            "read_gear".into(),
        ];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"text\":\"operating\""), "{out}");

        // live-odx decodes the same TEXTTABLE label (tick 0 -> 129).
        parsed.args = vec![
            "live-odx".into(),
            path.clone(),
            "renault".into(),
            "0".into(),
            "read_gear".into(),
            "1".into(),
        ];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"text\":\"operating\""), "{out}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn live_obdb_mode21_reads_leaf_style_soh() {
        let dir = std::env::temp_dir();
        let path = dir.join("openlaunch-web-smoke-obdb21.json");
        std::fs::write(
            &path,
            r#"{"commands":[
              {"hdr":"7E0","rax":"7E8","cmd":{"22":"2001"},"signals":[
                {"id":"RPM","name":"Engine speed","fmt":{"len":16,"div":4,"unit":"rpm"}}]},
              {"hdr":"7E0","rax":"7E8","cmd":{"21":"61"},"signals":[
                {"id":"LEAF_HVBAT_SOH","name":"High voltage battery health","fmt":{"len":16,"div":100,"unit":"percent","max":100}}]}
            ]}"#,
        )
        .unwrap();
        let mut parsed = test_parsed(SafetyMode::Simulation);
        parsed.args = vec![
            "live-obdb".to_string(),
            path.display().to_string(),
            "renault".to_string(),
            "0".to_string(),
            "LEAF_HVBAT_SOH".to_string(),
        ];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"service\":\"0x21\""), "{out}");
        assert!(out.contains("\"request\":\"21 61\""), "{out}");
        assert!(out.contains("79.95 percent"), "{out}");
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn service_catalog_and_web_cover_odx() {
        // Web UI must expose the ODX commands next to the other file tools.
        for marker in ["run-odx", "live-odx"] {
            assert!(WEB_HTML.contains(marker), "UI missing control: {marker}");
        }

        let dir = std::env::temp_dir();
        let odx_path = dir.join("openlaunch-web-smoke-catalog.odx-d");
        std::fs::write(
            &odx_path,
            r##"<ODX><DIAG-LAYER-CONTAINER><BASE-VARIANTS><BASE-VARIANT><SHORT-NAME>EMS_TEST</SHORT-NAME><DIAG-DATA-DICTIONARY><DATA-OBJECT-PROPS><DATA-OBJECT-PROP ID="ems.DOP.rpm"><SHORT-NAME>rpm</SHORT-NAME><COMPU-METHOD><CATEGORY>LINEAR</CATEGORY><COMPU-INTERNAL-TO-PHYS><COMPU-SCALES><COMPU-SCALE><LOWER-LIMIT>0</LOWER-LIMIT><UPPER-LIMIT>65535</UPPER-LIMIT><FACTOR>1</FACTOR><DENOMINATOR>4</DENOMINATOR></COMPU-SCALE></COMPU-SCALES></COMPU-INTERNAL-TO-PHYS></COMPU-METHOD><DIAG-CODED-TYPE BASE-DATA-TYPE="A_UINT32"><BIT-LENGTH>16</BIT-LENGTH></DIAG-CODED-TYPE><PHYSICAL-TYPE BASE-DATA-TYPE="A_UINT32" /><UNIT-REF ID-REF="ems.unit.rpm" /></DATA-OBJECT-PROP></DATA-OBJECT-PROPS></DIAG-DATA-DICTIONARY><REQUESTS><REQUEST ID="ems.RQ.read_rpm"><SHORT-NAME>read_rpm</SHORT-NAME><PARAMS><PARAM xsi:type="CODED-CONST"><SHORT-NAME>sid</SHORT-NAME><BYTE-POSITION>0</BYTE-POSITION><CODED-VALUE>34</CODED-VALUE></PARAM><PARAM xsi:type="CODED-CONST"><SHORT-NAME>did_hi</SHORT-NAME><BYTE-POSITION>1</BYTE-POSITION><CODED-VALUE>32</CODED-VALUE></PARAM><PARAM xsi:type="CODED-CONST"><SHORT-NAME>did_lo</SHORT-NAME><BYTE-POSITION>2</BYTE-POSITION><CODED-VALUE>1</CODED-VALUE></PARAM></PARAMS></REQUEST><REQUEST ID="ems.RQ.oil_reset"><SHORT-NAME>oil_reset</SHORT-NAME><PARAMS><PARAM xsi:type="CODED-CONST"><SHORT-NAME>sid</SHORT-NAME><BYTE-POSITION>0</BYTE-POSITION><CODED-VALUE>49</CODED-VALUE></PARAM><PARAM xsi:type="CODED-CONST"><SHORT-NAME>sub</SHORT-NAME><BYTE-POSITION>1</BYTE-POSITION><CODED-VALUE>1</CODED-VALUE></PARAM><PARAM xsi:type="CODED-CONST"><SHORT-NAME>rid_hi</SHORT-NAME><BYTE-POSITION>2</BYTE-POSITION><CODED-VALUE>255</CODED-VALUE></PARAM><PARAM xsi:type="CODED-CONST"><SHORT-NAME>rid_lo</SHORT-NAME><BYTE-POSITION>3</BYTE-POSITION><CODED-VALUE>0</CODED-VALUE></PARAM></PARAMS></REQUEST></REQUESTS><POS-RESPONSES><POS-RESPONSE ID="ems.PR.read_rpm"><SHORT-NAME>read_rpm</SHORT-NAME><PARAMS><PARAM xsi:type="CODED-CONST"><SHORT-NAME>sid</SHORT-NAME><BYTE-POSITION>0</BYTE-POSITION><CODED-VALUE>98</CODED-VALUE></PARAM><PARAM xsi:type="VALUE"><SHORT-NAME>rpm</SHORT-NAME><BYTE-POSITION>3</BYTE-POSITION><DOP-REF ID-REF="ems.DOP.rpm"/></PARAM></PARAMS></POS-RESPONSE></POS-RESPONSES><DIAG-SERVICES><DIAG-SERVICE ID="ems.service.read_rpm" SEMANTIC="READ"><SHORT-NAME>read_rpm</SHORT-NAME><REQUEST-REF ID-REF="ems.RQ.read_rpm"/><POS-RESPONSE-REFS><POS-RESPONSE-REF ID-REF="ems.PR.read_rpm"/></POS-RESPONSE-REFS></DIAG-SERVICE><DIAG-SERVICE ID="ems.service.oil_reset" SEMANTIC="ROUTINE"><SHORT-NAME>oil_reset</SHORT-NAME><REQUEST-REF ID-REF="ems.RQ.oil_reset"/></DIAG-SERVICE></DIAG-SERVICES></BASE-VARIANT></BASE-VARIANTS><UNITS><UNIT ID="ems.unit.rpm"><SHORT-NAME>rpm</SHORT-NAME></UNIT></UNITS></DIAG-LAYER-CONTAINER></ODX>"##,
        )
        .unwrap();
        let path = odx_path.display().to_string();

        // service-catalog auto-detects ODX and lists its routines.
        let mut parsed = test_parsed(SafetyMode::Simulation);
        parsed.args = ["service-catalog", &path]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"source\":\"odx\""), "catalog not odx: {out}");
        assert!(out.contains("\"oil_reset\""), "routine missing: {out}");
        assert!(out.contains("\"0xFF00\""), "routine id missing: {out}");
        assert!(out.contains("\"ecu_name\":\"EMS_TEST\""), "{out}");

        // The same commands work over the web API.
        let base = test_parsed(SafetyMode::Simulation);
        let jpath = path.replace('\\', "\\\\");
        for (args_json, needle) in [
            (
                format!(r#"{{"args":["run-odx","{}","renault","0","read_rpm"]}}"#, jpath),
                "825 rpm",
            ),
            (
                format!(r#"{{"args":["live-odx","{}","renault","0"]}}"#, jpath),
                "780 rpm",
            ),
        ] {
            let req = format!(
                "POST /api/run HTTP/1.1\r\nHost: x\r\nContent-Length: {}\r\n\r\n{}",
                args_json.len(),
                args_json
            );
            let (status, resp) = handle_http_request(req.as_bytes(), &base);
            assert_eq!(status, 200);
            assert!(resp.contains(needle), "web {args_json} missing {needle}: {resp}");
        }
        let _ = std::fs::remove_file(&odx_path);
    }

    #[test]
    fn mcp_initialize_list_and_errors() {
        let base = test_parsed(SafetyMode::Simulation);
        let post = |body: &str| {
            let req = format!(
                "POST /mcp HTTP/1.1\r\nHost: x\r\nContent-Length: {}\r\n\r\n{}",
                body.len(),
                body
            );
            handle_http_request(req.as_bytes(), &base)
        };

        // initialize echoes the client's protocol version.
        let (status, out) = post(
            r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2024-11-05","capabilities":{},"clientInfo":{"name":"t","version":"1"}}}"#,
        );
        assert_eq!(status, 200);
        assert!(out.contains("\"jsonrpc\":\"2.0\""), "{out}");
        assert!(out.contains("\"id\":1"), "{out}");
        assert!(out.contains("\"protocolVersion\":\"2024-11-05\""), "{out}");
        assert!(
            out.contains("\"serverInfo\":{\"name\":\"openlaunch-tr\""),
            "{out}"
        );
        assert!(out.contains("\"capabilities\":{\"tools\""), "{out}");

        // Notifications get 202 with an empty body.
        let (status, out) = post(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#);
        assert_eq!(status, 202);
        assert!(out.is_empty(), "{out}");

        let (status, out) = post(r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#);
        assert_eq!(status, 200);
        assert!(out.contains("\"name\":\"openlaunch\""), "{out}");
        assert!(out.contains("\"name\":\"dtc_lookup\""), "{out}");
        assert!(out.contains("\"inputSchema\""), "{out}");
        assert!(out.contains("read-only"), "{out}");

        let (status, out) = post(r#"{"jsonrpc":"2.0","id":3,"method":"ping"}"#);
        assert_eq!(status, 200);
        assert!(out.contains("\"result\":{}"), "{out}");

        let (status, out) = post(r#"{"jsonrpc":"2.0","id":4,"method":"bogus"}"#);
        assert_eq!(status, 200);
        assert!(out.contains("\"error\":{\"code\":-32601"), "{out}");

        let (status, out) = post("not json");
        assert_eq!(status, 400);
        assert!(out.contains("\"code\":-32700"), "{out}");
    }

    #[test]
    fn mcp_tools_call_is_read_only_and_logs_activity() {
        let base = test_parsed(SafetyMode::Simulation);
        let log_path = std::env::temp_dir().join(format!(
            "openlaunch-mcp-log-{}.jsonl",
            std::process::id()
        ));
        let _ = std::fs::remove_file(&log_path);
        std::env::set_var("OPENLAUNCH_MCP_LOG", &log_path);
        let post = |body: &str| {
            let req = format!(
                "POST /mcp HTTP/1.1\r\nHost: x\r\nContent-Length: {}\r\n\r\n{}",
                body.len(),
                body
            );
            handle_http_request(req.as_bytes(), &base)
        };
        let call = |name: &str, args_json: &str| {
            post(&format!(
                "{{\"jsonrpc\":\"2.0\",\"id\":9,\"method\":\"tools/call\",\"params\":{{\"name\":\"{name}\",\"arguments\":{args_json}}}}}"
            ))
        };

        let (status, out) = call("dtc_lookup", r#"{"code":"p033f"}"#);
        assert_eq!(status, 200);
        assert!(out.contains("\"isError\":false"), "{out}");
        assert!(
            out.contains("Krank Mili/Eksantrik Mili Senkronizasyon Kaybı"),
            "{out}"
        );

        let (status, out) = call("openlaunch", r#"{"args":["brands"]}"#);
        assert_eq!(status, 200);
        assert!(out.contains("renault"), "{out}");
        assert!(out.contains("\"isError\":false"), "{out}");

        // Write commands and mode / file-writing overrides are rejected.
        let (_, out) = call(
            "openlaunch",
            r#"{"args":["write-did","renault","0","F190","00"]}"#,
        );
        assert!(out.contains("\"isError\":true"), "{out}");
        assert!(out.contains("read-only"), "{out}");
        let (_, out) = call("openlaunch", r#"{"args":["clear-dtc","renault","0"]}"#);
        assert!(out.contains("\"isError\":true"), "{out}");
        let (_, out) = call(
            "openlaunch",
            r#"{"args":["dtc-code","P0301","--mode","sim"]}"#,
        );
        assert!(out.contains("\"isError\":true"), "{out}");
        assert!(out.contains("--mode"), "{out}");
        let (_, out) = call(
            "openlaunch",
            r#"{"args":["health","renault","--html","/tmp/openlaunch-mcp-should-not-exist.html"]}"#,
        );
        assert!(out.contains("\"isError\":true"), "{out}");
        assert!(!std::path::Path::new("/tmp/openlaunch-mcp-should-not-exist.html").exists());

        // Unknown tools are JSON-RPC errors.
        let (_, out) = call("bogus", "{}");
        assert!(out.contains("\"code\":-32602"), "{out}");

        // Activity log records calls as JSONL.
        let log = std::fs::read_to_string(&log_path).expect("mcp activity log");
        assert!(log.contains("\"tool\":\"dtc_lookup\""), "{log}");
        assert!(log.contains("\"ok\":true"), "{log}");
        assert!(log.contains("\"tool\":\"openlaunch\""), "{log}");
        assert!(log.contains("\"ok\":false"), "{log}");
        std::env::remove_var("OPENLAUNCH_MCP_LOG");
        let _ = std::fs::remove_file(&log_path);
        let _ = std::fs::remove_file("/tmp/openlaunch-mcp-should-not-exist.html");
    }

    #[test]
    fn web_api_writes_html_report_file() {
        let dir = unique_tmp_dir("web-report");
        let mut base = test_parsed(SafetyMode::Simulation);
        base.report_dir = dir.to_string_lossy().to_string();
        let body = r#"{"args":["health","renault"],"html_file":"health-report.html"}"#;
        let req = format!(
            "POST /api/run HTTP/1.1\r\nHost: x\r\nContent-Length: {}\r\n\r\n{}",
            body.len(),
            body
        );
        let (status, resp) = handle_http_request(req.as_bytes(), &base);
        assert_eq!(status, 200);
        assert!(resp.contains("\"ok\":true"), "{resp}");
        let out_path = dir.join("health-report.html");
        let html = std::fs::read_to_string(&out_path).expect("html report written under reports dir");
        assert!(html.contains("<!DOCTYPE html"));
        assert!(html.contains("Silindir 1"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn web_api_rejects_html_file_traversal() {
        let dir = unique_tmp_dir("web-report-traversal");
        let reports = dir.join("reports");
        let mut base = test_parsed(SafetyMode::Simulation);
        base.report_dir = reports.to_string_lossy().to_string();
        for bad in [
            "../evil.html",
            "sub/x.html",
            "..\\evil.html",
            "sub\\x.html",
            "/tmp/evil.html",
            "C:evil.html",
            "evil.htm",
            ".html",
            "",
            "evil\u{0}.html",
        ] {
            let body = format!(
                "{{\"args\":[\"health\",\"renault\"],\"html_file\":\"{}\"}}",
                bad.replace('\\', "\\\\").replace('\u{0}', "\\u0000")
            );
            let req = format!(
                "POST /api/run HTTP/1.1\r\nHost: x\r\nContent-Length: {}\r\n\r\n{}",
                body.len(),
                body
            );
            let (status, resp) = handle_http_request(req.as_bytes(), &base);
            assert_eq!(status, 400, "bad html_file {bad:?}: {resp}");
            assert!(resp.contains("\"ok\":false"), "{resp}");
            assert!(resp.contains("html_file"), "{resp}");
        }
        assert!(!dir.join("evil.html").exists());
        assert!(!reports.join("evil.html").exists());
        assert!(!reports.join("sub").exists());
        assert!(!reports.exists(), "invalid request must not create reports dir");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn web_api_requires_token_and_validates_requests() {
        let mut base = test_parsed(SafetyMode::Simulation);
        base.web_token = Some("test-token".into());
        let body = r#"{"args":["brands"]}"#;
        let post = |headers: &str, body: &str| {
            let req = format!(
                "POST /api/run HTTP/1.1\r\nHost: 127.0.0.1:8080\r\n{headers}Content-Length: {}\r\n\r\n{}",
                body.len(),
                body
            );
            handle_http_request(req.as_bytes(), &base)
        };

        // Missing and wrong token -> 401.
        let (status, resp) = post("Content-Type: application/json\r\n", body);
        assert_eq!(status, 401, "{resp}");
        assert!(resp.contains("\"ok\":false"), "{resp}");
        let (status, resp) = post(
            "Content-Type: application/json\r\nX-OpenLaunch-Token: wrong\r\n",
            body,
        );
        assert_eq!(status, 401, "{resp}");
        let (status, resp) = post(
            "Content-Type: application/json\r\nX-OpenLaunch-Token: test-token\r\nX-OpenLaunch-Token: test-token\r\n",
            body,
        );
        assert_eq!(status, 401, "{resp}");

        // Missing or non-JSON Content-Type -> 415.
        let (status, resp) = post("X-OpenLaunch-Token: test-token\r\n", body);
        assert_eq!(status, 415, "{resp}");
        assert!(resp.contains("\"ok\":false"), "{resp}");
        let (status, resp) = post(
            "Content-Type: text/plain\r\nX-OpenLaunch-Token: test-token\r\n",
            body,
        );
        assert_eq!(status, 415, "{resp}");

        // Cross-origin, null-origin and non-loopback Host -> 403.
        for headers in [
            "Content-Type: application/json\r\nX-OpenLaunch-Token: test-token\r\nOrigin: http://evil.example\r\n",
            "Content-Type: application/json\r\nX-OpenLaunch-Token: test-token\r\nOrigin: null\r\n",
            "Content-Type: application/json\r\nX-OpenLaunch-Token: test-token\r\nOrigin: http://127.0.0.1:9999\r\n",
        ] {
            let (status, resp) = post(headers, body);
            assert_eq!(status, 403, "{headers}: {resp}");
            assert!(resp.contains("\"ok\":false"), "{resp}");
        }
        let req = format!(
            "POST /api/run HTTP/1.1\r\nHost: 192.168.1.5:8080\r\nContent-Type: application/json\r\nX-OpenLaunch-Token: test-token\r\nContent-Length: {}\r\n\r\n{}",
            body.len(),
            body
        );
        let (status, resp) = handle_http_request(req.as_bytes(), &base);
        assert_eq!(status, 403, "{resp}");

        // Case-insensitive headers and same-origin loopback requests work.
        let (status, resp) = post(
            "content-type: APPLICATION/JSON; charset=utf-8\r\nx-openlaunch-token: test-token\r\nOrigin: http://127.0.0.1:8080\r\n",
            body,
        );
        assert_eq!(status, 200, "{resp}");
        assert!(resp.contains("\"ok\":true"), "{resp}");
        assert!(resp.contains("renault"), "{resp}");
        let req = format!(
            "POST /api/run HTTP/1.1\r\nHost: localhost:8443\r\nContent-Type: application/json\r\nX-OpenLaunch-Token: test-token\r\nOrigin: https://localhost:8443\r\nContent-Length: {}\r\n\r\n{}",
            body.len(),
            body
        );
        let (status, resp) = handle_http_request(req.as_bytes(), &base);
        assert_eq!(status, 200, "{resp}");
        assert!(resp.contains("\"ok\":true"), "{resp}");
        let req = format!(
            "POST /api/run HTTP/1.1\r\nHost: [::1]:8080\r\nContent-Type: application/json\r\nX-OpenLaunch-Token: test-token\r\nOrigin: http://[::1]:8080\r\nContent-Length: {}\r\n\r\n{}",
            body.len(),
            body
        );
        let (status, resp) = handle_http_request(req.as_bytes(), &base);
        assert_eq!(status, 200, "{resp}");
        assert!(resp.contains("\"ok\":true"), "{resp}");

        // Authenticated requests still cannot escalate mode or escape reports.
        let auth = "Content-Type: application/json\r\nX-OpenLaunch-Token: test-token\r\n";
        let (status, resp) = post(
            auth,
            r#"{"args":["obd-clear-dtc","renault"],"mode":"real-write"}"#,
        );
        assert_eq!(status, 400, "{resp}");
        assert!(resp.contains("\"ok\":false"), "{resp}");
        let (status, resp) = post(
            auth,
            r#"{"args":["health","renault"],"html_file":"../evil.html"}"#,
        );
        assert_eq!(status, 400, "{resp}");
        assert!(resp.contains("\"ok\":false"), "{resp}");
        assert!(resp.contains("html_file"), "{resp}");

        // Non-loopback/absent Origin still works when Host is loopback or omitted.
        let req = format!(
            "POST /api/run HTTP/1.1\r\nContent-Type: application/json\r\nX-OpenLaunch-Token: test-token\r\nContent-Length: {}\r\n\r\n{}",
            body.len(),
            body
        );
        let (status, resp) = handle_http_request(req.as_bytes(), &base);
        assert_eq!(status, 200, "{resp}");
        assert!(resp.contains("\"ok\":true"), "{resp}");
    }

    #[test]
    fn web_api_rejects_request_mode_escalation() {
        let cases = [
            (SafetyMode::Simulation, "real"),
            (SafetyMode::Simulation, "real-clear-dtc"),
            (SafetyMode::Simulation, "real-write"),
            (SafetyMode::RealReadOnly, "real-clear-dtc"),
            (SafetyMode::RealReadOnly, "real-write"),
            (SafetyMode::RealClearDtc, "real-write"),
            (SafetyMode::RealWrite, "sim"),
        ];
        for (base_mode, requested) in cases {
            let base = test_parsed(base_mode);
            let body = format!(r#"{{"args":["brands"],"mode":"{requested}"}}"#);
            let req = format!(
                "POST /api/run HTTP/1.1\r\nHost: x\r\nContent-Length: {}\r\n\r\n{}",
                body.len(),
                body
            );
            let (status, resp) = handle_http_request(req.as_bytes(), &base);
            assert_eq!(status, 400, "{base_mode:?} -> {requested}: {resp}");
            assert!(resp.contains("\"ok\":false"), "{resp}");
            assert!(resp.contains("not allowed"), "{resp}");
        }

        // Matching names/aliases for the launch-time mode are accepted.
        for (base_mode, requested) in [
            (SafetyMode::Simulation, "sim"),
            (SafetyMode::RealReadOnly, "real"),
            (SafetyMode::RealClearDtc, "real-clear-dtc"),
            (SafetyMode::RealClearDtc, "real_clear_dtc"),
            (SafetyMode::RealClearDtc, "allow-clear-dtc"),
            (SafetyMode::RealWrite, "real-write"),
            (SafetyMode::RealWrite, "real_write"),
            (SafetyMode::RealWrite, "allow-write"),
        ] {
            let base = test_parsed(base_mode);
            let body = format!(r#"{{"args":["brands"],"mode":"{requested}"}}"#);
            let req = format!(
                "POST /api/run HTTP/1.1\r\nHost: x\r\nContent-Length: {}\r\n\r\n{}",
                body.len(),
                body
            );
            let (status, resp) = handle_http_request(req.as_bytes(), &base);
            assert_eq!(status, 200, "{base_mode:?} -> {requested}: {resp}");
            assert!(resp.contains("\"ok\":true"), "{resp}");
        }

        // Unknown/non-string mode values are 400.
        for body in [r#"{"args":["brands"],"mode":"bogus"}"#, r#"{"args":["brands"],"mode":true}"#] {
            let base = test_parsed(SafetyMode::Simulation);
            let req = format!(
                "POST /api/run HTTP/1.1\r\nHost: x\r\nContent-Length: {}\r\n\r\n{}",
                body.len(),
                body
            );
            let (status, resp) = handle_http_request(req.as_bytes(), &base);
            assert_eq!(status, 400, "{body}: {resp}");
            assert!(resp.contains("\"ok\":false"), "{resp}");
        }
    }

    fn unified_fixture_for_web(label: &str) -> (std::path::PathBuf, std::path::PathBuf) {
        let dir = unique_tmp_dir(label);
        let data_dir = dir.join("data");
        std::fs::create_dir_all(&data_dir).expect("create temp data dir");
        let fixture = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../openlaunch-core/tests/fixtures/unified_mini.sqlite");
        let db_path = data_dir.join("openlaunch_unified.sqlite");
        std::fs::copy(&fixture, &db_path).expect("copy unified_mini.sqlite fixture");
        (dir, db_path)
    }

    fn http_get_with_headers(base: &Parsed, path: &str, headers: &str) -> (u16, String) {
        let req = format!("GET {path} HTTP/1.1\r\n{headers}\r\n");
        handle_http_request(req.as_bytes(), base)
    }

    #[test]
    fn web_unified_search_and_status_fixture_shape() {
        let (dir, db_path) = unified_fixture_for_web("unified-web-fixture");
        let mut base = test_parsed(SafetyMode::Simulation);
        base.unified_db = Some(db_path.to_string_lossy().into_owned());
        base.web_token = Some("test-token".into());
        let headers = "Host: 127.0.0.1:8080\r\nX-OpenLaunch-Token: test-token\r\n";

        let (status, body) = http_get_with_headers(&base, "/api/unified/status", headers);
        assert_eq!(status, 200, "{body}");
        let value = json::parse(&body).expect("status JSON");
        assert_eq!(value.get("ok"), Some(&Json::Bool(true)));
        assert_eq!(value.get("vehicle_verified"), Some(&Json::Bool(false)));
        let ledger = value.get("ledger").expect("ledger object");
        for key in [
            "total",
            "in_sqlite",
            "attached_sqlite",
            "external_tool",
            "no_usable_data",
            "unlinked_data",
            "all_reconciled",
            "rows",
        ] {
            assert!(ledger.get(key).is_some(), "ledger missing {key}: {body}");
        }
        assert_eq!(ledger.get("all_reconciled"), Some(&Json::Bool(false)));
        let freshness = value.get("freshness").expect("freshness object");
        for key in [
            "stale",
            "disk_dataset_count",
            "ledger_dataset_count",
            "new_datasets",
            "modified_datasets",
            "missing_datasets",
            "checked_in_us",
            "warning",
            "has_warning",
        ] {
            assert!(freshness.get(key).is_some(), "freshness missing {key}: {body}");
        }
        // The mini fixture has no dataset_ledger rows, so freshness must be
        // stale and the warning must propagate to the top-level field.
        assert_eq!(freshness.get("stale"), Some(&Json::Bool(true)));
        assert_eq!(freshness.get("has_warning"), Some(&Json::Bool(true)));
        let warning = value
            .get("stale_data_warning")
            .and_then(Json::as_str)
            .unwrap_or_else(|| panic!("missing stale_data_warning: {body}"));
        assert_eq!(
            Some(warning),
            freshness.get("warning").and_then(Json::as_str)
        );
        assert!(value.get("db_path").and_then(Json::as_str).is_some());
        let stats_total = value
            .get("stats")
            .and_then(|stats| stats.get("total_rows"))
            .and_then(Json::as_f64)
            .expect("stats.total_rows");
        assert!(stats_total >= 1.0, "{body}");
        assert_eq!(value.get("total_rows").and_then(Json::as_f64), Some(stats_total));

        let (status, body) = http_get_with_headers(
            &base,
            "/api/unified/search?q=P0100&limit=5",
            headers,
        );
        assert_eq!(status, 200, "{body}");
        let value = json::parse(&body).expect("search JSON");
        assert_eq!(value.get("ok"), Some(&Json::Bool(true)));
        assert_eq!(value.get("query").and_then(Json::as_str), Some("P0100"));
        assert_eq!(value.get("brand"), Some(&Json::Null));
        assert_eq!(value.get("kind"), Some(&Json::Null));
        assert_eq!(value.get("vehicle_verified"), Some(&Json::Bool(false)));
        assert!(value
            .get("stale_data_warning")
            .and_then(Json::as_str)
            .is_some());
        let results = value.get("results").and_then(Json::as_array).expect("results");
        assert_eq!(
            value.get("count").and_then(Json::as_f64),
            Some(results.len() as f64)
        );
        let hit = results
            .iter()
            .find(|r| {
                r.get("kind").and_then(Json::as_str) == Some("dtcs")
                    && r.get("identifier").and_then(Json::as_str) == Some("P0100")
            })
            .unwrap_or_else(|| panic!("missing P0100 dtcs hit: {body}"));
        assert_eq!(hit.get("brand").and_then(Json::as_str), Some("renault"));
        assert_eq!(hit.get("vehicle_verified"), Some(&Json::Bool(false)));
        assert!(
            hit.get("confidence").and_then(Json::as_str).is_some(),
            "missing confidence: {body}"
        );
        assert_eq!(
            hit.get("title_tr").and_then(Json::as_str),
            Some("Hava akış ölçer devresi arızası")
        );
        assert_eq!(
            hit.get("description_tr").and_then(Json::as_str),
            Some("Hava kütle ölçer devresi arızası")
        );

        // `query`, `brand`, `kind` aliases are supported and filter results.
        let (status, body) = http_get_with_headers(
            &base,
            "/api/unified/search?query=P0100&brand=renault&kind=dtc&limit=3",
            headers,
        );
        assert_eq!(status, 200, "{body}");
        let value = json::parse(&body).expect("filtered search JSON");
        assert_eq!(value.get("brand").and_then(Json::as_str), Some("renault"));
        assert_eq!(value.get("kind").and_then(Json::as_str), Some("dtc"));
        let results = value.get("results").and_then(Json::as_array).expect("results");
        assert!(!results.is_empty(), "{body}");
        for hit in results {
            assert_eq!(hit.get("kind").and_then(Json::as_str), Some("dtcs"));
            assert_eq!(hit.get("brand").and_then(Json::as_str), Some("renault"));
            assert_eq!(hit.get("vehicle_verified"), Some(&Json::Bool(false)));
        }

        // Unknown kinds return an empty 200 result; missing q is 400.
        let (status, body) = http_get_with_headers(
            &base,
            "/api/unified/search?q=P0100&kind=nope",
            headers,
        );
        assert_eq!(status, 200, "{body}");
        assert!(body.contains("\"count\":0"), "{body}");
        let (status, body) =
            http_get_with_headers(&base, "/api/unified/search", headers);
        assert_eq!(status, 400, "{body}");
        assert!(body.contains("\"ok\":false"), "{body}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn web_unified_topology_fixture_and_auth_guards() {
        let (dir, db_path) = unified_fixture_for_web("unified-web-topology");
        let mut base = test_parsed(SafetyMode::Simulation);
        base.unified_db = Some(db_path.to_string_lossy().into_owned());
        base.web_token = Some("test-token".into());
        let headers = "Host: 127.0.0.1:8080\r\nX-OpenLaunch-Token: test-token\r\n";

        let (status, body) =
            http_get_with_headers(&base, "/api/unified/topology?brand=vag", headers);
        assert_eq!(status, 200, "{body}");
        let value = json::parse(&body).expect("topology JSON");
        assert_eq!(value.get("ok"), Some(&Json::Bool(true)));
        assert_eq!(value.get("brand").and_then(Json::as_str), Some("vag"));
        assert_eq!(
            value.get("topology_source").and_then(Json::as_str),
            Some("unified_db")
        );
        assert_eq!(value.get("vehicle_verified"), Some(&Json::Bool(false)));
        assert_eq!(value.get("count").and_then(Json::as_f64), Some(1.0));
        let ecus = value.get("ecus").and_then(Json::as_array).expect("ecus");
        assert_eq!(ecus.len(), 1);
        assert_eq!(
            ecus[0].get("ecu_name").and_then(Json::as_str),
            Some("Gateway")
        );
        assert_eq!(ecus[0].get("tx_id").and_then(Json::as_u32), Some(0x710));
        assert_eq!(ecus[0].get("vehicle_verified"), Some(&Json::Bool(false)));
        assert_eq!(
            value.get("rows").and_then(Json::as_array).map(|rows| rows.len()),
            Some(1)
        );
        assert!(value.get("stale_data_warning").is_some(), "{body}");

        // alfa returns the 29-bit alfaromeo row.
        let (status, body) =
            http_get_with_headers(&base, "/api/unified/topology?brand=alfa", headers);
        assert_eq!(status, 200, "{body}");
        let value = json::parse(&body).expect("alfa topology JSON");
        assert_eq!(value.get("count").and_then(Json::as_f64), Some(1.0));
        let ecus = value.get("ecus").and_then(Json::as_array).expect("alfa ecus");
        assert_eq!(
            ecus[0].get("brand").and_then(Json::as_str),
            Some("alfaromeo")
        );
        assert_eq!(
            ecus[0].get("addressing").and_then(Json::as_str),
            Some("29bit")
        );
        assert_eq!(
            ecus[0].get("tx_id").and_then(Json::as_u32),
            Some(0x18DA10F1)
        );
        assert_eq!(
            ecus[0].get("rx_id").and_then(Json::as_u32),
            Some(0x18DAF110)
        );

        // Extra query params still match; unknown brands return 200 count 0.
        let (status, body) = http_get_with_headers(
            &base,
            "/api/unified/topology?brand=fiat&extra=1&limit=5",
            headers,
        );
        assert_eq!(status, 200, "{body}");
        assert!(body.contains("\"count\":2"), "{body}");
        let (status, body) = http_get_with_headers(
            &base,
            "/api/unified/topology?brand=unknownbrand",
            headers,
        );
        assert_eq!(status, 200, "{body}");
        assert!(body.contains("\"count\":0"), "{body}");
        assert!(body.contains("\"ok\":true"), "{body}");

        // Missing/empty brand -> 400 with valid auth.
        for path in [
            "/api/unified/topology",
            "/api/unified/topology?",
            "/api/unified/topology?brand=",
        ] {
            let (status, body) = http_get_with_headers(&base, path, headers);
            assert_eq!(status, 400, "{path}: {body}");
            assert!(
                body.contains("missing brand query parameter"),
                "{path}: {body}"
            );
        }

        // Auth guards match the other unified endpoints.
        let path = "/api/unified/topology?brand=vag";
        let (status, body) =
            http_get_with_headers(&base, path, "Host: 127.0.0.1:8080\r\n");
        assert_eq!(status, 401, "{body}");
        let (status, body) = http_get_with_headers(
            &base,
            path,
            "Host: 127.0.0.1:8080\r\nX-OpenLaunch-Token: test-token\r\nOrigin: http://evil.example\r\n",
        );
        assert_eq!(status, 403, "{body}");
        let (status, body) = http_get_with_headers(
            &base,
            path,
            "Host: 127.0.0.1:8080\r\nHost: 127.0.0.1:8080\r\nX-OpenLaunch-Token: test-token\r\n",
        );
        assert_eq!(status, 403, "{body}");
        let (status, body) = http_get_with_headers(
            &base,
            path,
            "Host: 127.0.0.1:8080\r\nX-OpenLaunch-Token: test-token\r\nOrigin: http://127.0.0.1:8080\r\n",
        );
        assert_eq!(status, 200, "{body}");

        // Missing DB -> 404, invalid DB -> 500 (after auth/brand checks).
        let dir2 = unique_tmp_dir("unified-web-topology-missing");
        std::fs::create_dir_all(&dir2).unwrap();
        let mut missing = base.clone();
        missing.unified_db = Some(
            dir2.join("missing.sqlite")
                .to_string_lossy()
                .into_owned(),
        );
        let (status, body) = http_get_with_headers(&missing, path, headers);
        assert_eq!(status, 404, "{body}");
        let invalid = dir2.join("invalid.sqlite");
        std::fs::write(&invalid, b"not sqlite").unwrap();
        missing.unified_db = Some(invalid.to_string_lossy().into_owned());
        let (status, body) = http_get_with_headers(&missing, path, headers);
        assert_eq!(status, 500, "{body}");
        let _ = std::fs::remove_dir_all(&dir2);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn topology_cli_mcp_and_whitelist_read_fixture() {
        let fixture = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../openlaunch-core/tests/fixtures/unified_mini.sqlite");
        let mut parsed = test_parsed(SafetyMode::Simulation);
        parsed.unified_db = Some(fixture.to_string_lossy().into_owned());

        parsed.args = vec!["topology".into(), "vag".into()];
        let out = run(&parsed).expect("topology vag");
        let value = json::parse(&out).expect("topology JSON");
        assert_eq!(
            value.get("command").and_then(Json::as_str),
            Some("topology")
        );
        assert_eq!(value.get("brand").and_then(Json::as_str), Some("vag"));
        assert_eq!(
            value.get("topology_source").and_then(Json::as_str),
            Some("unified_db")
        );
        assert_eq!(value.get("vehicle_verified"), Some(&Json::Bool(false)));
        assert_eq!(value.get("count").and_then(Json::as_f64), Some(1.0));
        let ecus = value.get("ecus").and_then(Json::as_array).expect("ecus");
        assert_eq!(ecus.len(), 1);
        assert_eq!(
            ecus[0].get("ecu_name").and_then(Json::as_str),
            Some("Gateway")
        );
        assert_eq!(ecus[0].get("tx_id").and_then(Json::as_u32), Some(0x710));
        assert_eq!(
            value
                .get("rows")
                .and_then(Json::as_array)
                .map(|rows| rows.len()),
            Some(1)
        );
        assert!(value.get("stale_data_warning").is_some(), "{out}");

        parsed.args = vec!["topology".into(), "fiat".into()];
        let out = run(&parsed).expect("topology fiat");
        let value = json::parse(&out).expect("topology fiat JSON");
        assert_eq!(value.get("count").and_then(Json::as_f64), Some(2.0));
        let ecus = value
            .get("ecus")
            .and_then(Json::as_array)
            .expect("fiat ecus");
        assert_eq!(ecus.len(), 2);
        for row in ecus {
            assert_eq!(
                row.get("addressing").and_then(Json::as_str),
                Some("29bit")
            );
            assert_eq!(
                row.get("tx_id").and_then(Json::as_u32),
                Some(0x18DA10F1)
            );
            assert_eq!(
                row.get("rx_id").and_then(Json::as_u32),
                Some(0x18DAF110)
            );
            assert_eq!(row.get("vehicle_verified"), Some(&Json::Bool(false)));
        }

        parsed.args = vec!["topology".into(), "alfa".into()];
        let out = run(&parsed).expect("topology alfa");
        let value = json::parse(&out).expect("topology alfa JSON");
        assert_eq!(value.get("count").and_then(Json::as_f64), Some(1.0));
        let ecus = value
            .get("ecus")
            .and_then(Json::as_array)
            .expect("alfa ecus");
        assert_eq!(
            ecus[0].get("brand").and_then(Json::as_str),
            Some("alfaromeo")
        );

        // Missing brand and missing DB are protocol errors.
        parsed.args = vec!["topology".into()];
        assert!(run(&parsed).is_err());
        let mut missing = test_parsed(SafetyMode::Simulation);
        missing.unified_db = Some("/nonexistent-wp25-topology.sqlite".into());
        missing.args = vec!["topology".into(), "vag".into()];
        let err = run(&missing).expect_err("missing DB must fail");
        assert!(
            err.to_string().contains("unified SQLite database not found"),
            "{err}"
        );

        // MCP whitelist includes topology and live-db; topology call returns JSON.
        assert!(MCP_READ_ONLY_COMMANDS.contains(&"topology"));
        assert!(MCP_READ_ONLY_COMMANDS.contains(&"live-db"));
        let body = r#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"openlaunch","arguments":{"args":["topology","vag"]}}}"#;
        let (status, response) = mcp_handle(body, &parsed);
        assert_eq!(status, 200, "{response}");
        let envelope = json::parse(&response).expect("mcp envelope JSON");
        assert_eq!(
            envelope
                .get("result")
                .and_then(|result| result.get("isError")),
            Some(&Json::Bool(false))
        );
        let text = envelope
            .get("result")
            .and_then(|result| result.get("content"))
            .and_then(Json::as_array)
            .and_then(|items| items.first())
            .and_then(|item| item.get("text"))
            .and_then(Json::as_str)
            .expect("mcp text content");
        assert!(
            text.contains("\"topology_source\":\"unified_db\""),
            "{text}"
        );
        assert!(text.contains("\"vehicle_verified\":false"), "{text}");
        assert!(text.contains("\"count\":1"), "{text}");
        assert!(text.contains("Gateway"), "{text}");

        // Blocked flags still apply to topology in MCP.
        let blocked = r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"openlaunch","arguments":{"args":["topology","vag","--mode","sim"]}}}"#;
        let (status, response) = mcp_handle(blocked, &parsed);
        assert_eq!(status, 200, "{response}");
        assert!(response.contains("\"isError\":true"), "{response}");
        assert!(response.contains("--mode"), "{response}");
    }

    #[test]
    fn web_unified_missing_db_returns_404_and_invalid_db_500() {
        let dir = unique_tmp_dir("unified-web-missing");
        std::fs::create_dir_all(&dir).unwrap();
        let mut base = test_parsed(SafetyMode::Simulation);
        let missing = dir.join("does-not-exist.sqlite");
        base.unified_db = Some(missing.to_string_lossy().into_owned());
        base.web_token = Some("test-token".into());
        let headers = "Host: 127.0.0.1:8080\r\nX-OpenLaunch-Token: test-token\r\n";
        for path in ["/api/unified/status", "/api/unified/search?q=P0100"] {
            let (status, body) = http_get_with_headers(&base, path, headers);
            assert_eq!(status, 404, "{path}: {body}");
            let value = json::parse(&body).expect("404 JSON");
            assert_eq!(value.get("ok"), Some(&Json::Bool(false)));
            assert!(value.get("error").and_then(Json::as_str).is_some());
        }
        let invalid = dir.join("invalid.sqlite");
        std::fs::write(&invalid, b"not a sqlite database").unwrap();
        base.unified_db = Some(invalid.to_string_lossy().into_owned());
        for path in ["/api/unified/status", "/api/unified/search?q=P0100"] {
            let (status, body) = http_get_with_headers(&base, path, headers);
            assert_eq!(status, 500, "{path}: {body}");
            let value = json::parse(&body).expect("500 JSON");
            assert_eq!(value.get("ok"), Some(&Json::Bool(false)));
            assert!(value.get("error").and_then(Json::as_str).is_some());
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn web_unified_endpoints_enforce_token_host_and_origin() {
        let (dir, db_path) = unified_fixture_for_web("unified-web-auth");
        let mut base = test_parsed(SafetyMode::Simulation);
        base.unified_db = Some(db_path.to_string_lossy().into_owned());
        base.web_token = Some("test-token".into());
        let paths = ["/api/unified/status", "/api/unified/search?q=P0100&limit=2"];
        for path in paths {
            // Missing, wrong and duplicate token headers -> 401.
            for headers in [
                "Host: 127.0.0.1:8080\r\n",
                "Host: 127.0.0.1:8080\r\nX-OpenLaunch-Token: wrong\r\n",
                "Host: 127.0.0.1:8080\r\nX-OpenLaunch-Token: test-token\r\nX-OpenLaunch-Token: test-token\r\n",
            ] {
                let (status, body) = http_get_with_headers(&base, path, headers);
                assert_eq!(status, 401, "{path} {headers}: {body}");
                assert!(body.contains("\"ok\":false"), "{body}");
            }
            // Non-loopback or duplicate Host -> 403.
            for headers in [
                "Host: 192.168.1.5:8080\r\nX-OpenLaunch-Token: test-token\r\n",
                "Host: 127.0.0.1.evil:80\r\nX-OpenLaunch-Token: test-token\r\n",
                "Host: 127.0.0.1:8080\r\nHost: 127.0.0.1:8080\r\nX-OpenLaunch-Token: test-token\r\n",
            ] {
                let (status, body) = http_get_with_headers(&base, path, headers);
                assert_eq!(status, 403, "{path} {headers}: {body}");
                assert!(body.contains("\"ok\":false"), "{body}");
            }
            // Cross-origin, null-origin, port mismatch and origin without Host -> 403.
            for headers in [
                "Host: 127.0.0.1:8080\r\nX-OpenLaunch-Token: test-token\r\nOrigin: http://evil.example\r\n",
                "Host: 127.0.0.1:8080\r\nX-OpenLaunch-Token: test-token\r\nOrigin: null\r\n",
                "Host: 127.0.0.1:8080\r\nX-OpenLaunch-Token: test-token\r\nOrigin: http://127.0.0.1:9999\r\n",
                "X-OpenLaunch-Token: test-token\r\nOrigin: http://127.0.0.1:8080\r\n",
            ] {
                let (status, body) = http_get_with_headers(&base, path, headers);
                assert_eq!(status, 403, "{path} {headers}: {body}");
                assert!(body.contains("\"ok\":false"), "{body}");
            }
            // Matching same-origin loopback Host+Origin and case-insensitive headers -> 200.
            for headers in [
                "Host: 127.0.0.1:8080\r\nx-openlaunch-token: test-token\r\nOrigin: http://127.0.0.1:8080\r\n",
                "Host: localhost:8443\r\nX-OpenLaunch-Token: test-token\r\nOrigin: https://localhost:8443\r\n",
                "Host: [::1]:8080\r\nX-OpenLaunch-Token: test-token\r\nOrigin: http://[::1]:8080\r\n",
                "Host: 127.0.0.1:8080\r\nX-OpenLaunch-Token: test-token\r\n",
            ] {
                let (status, body) = http_get_with_headers(&base, path, headers);
                assert_eq!(status, 200, "{path} {headers}: {body}");
                assert!(body.contains("\"ok\":true"), "{body}");
                assert!(body.contains("\"vehicle_verified\":false"), "{body}");
            }
        }
        // No web_token configured keeps the same skip semantics as /api/run.
        base.web_token = None;
        let (status, body) =
            http_get_with_headers(&base, paths[0], "Host: 127.0.0.1:8080\r\n");
        assert_eq!(status, 200, "{body}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn web_unified_real_db_ledger_and_brand_groups() {
        let Some(db_path) = ["../../data/openlaunch_unified.sqlite", "data/openlaunch_unified.sqlite"]
            .iter()
            .map(std::path::Path::new)
            .find(|path| path.is_file())
        else {
            return;
        };
        let mut base = test_parsed(SafetyMode::Simulation);
        base.unified_db = Some(db_path.to_string_lossy().into_owned());
        base.web_token = Some("test-token".into());
        let headers = "Host: 127.0.0.1:8080\r\nX-OpenLaunch-Token: test-token\r\n";

        let (status, body) = http_get_with_headers(&base, "/api/unified/status", headers);
        assert_eq!(status, 200, "{body}");
        let value = json::parse(&body).expect("status JSON");
        assert_eq!(value.get("ok"), Some(&Json::Bool(true)));
        assert_eq!(value.get("vehicle_verified"), Some(&Json::Bool(false)));
        let ledger = value.get("ledger").expect("ledger");
        assert_eq!(ledger.get("all_reconciled"), Some(&Json::Bool(true)), "{body}");
        assert_eq!(ledger.get("unlinked_data"), Some(&Json::Number(0.0)), "{body}");
        assert!(
            ledger.get("total").and_then(Json::as_f64).unwrap_or(0.0) >= 1.0,
            "{body}"
        );
        assert!(
            ledger.get("in_sqlite").and_then(Json::as_f64).unwrap_or(0.0) >= 1.0,
            "{body}"
        );
        assert!(ledger.get("attached_sqlite").is_some(), "{body}");
        assert!(ledger.get("external_tool").is_some(), "{body}");
        assert!(ledger.get("no_usable_data").is_some(), "{body}");
        assert!(ledger.get("rows").and_then(Json::as_array).is_some(), "{body}");
        let freshness = value.get("freshness").expect("freshness");
        assert!(freshness.get("stale").is_some(), "{body}");
        assert!(freshness.get("has_warning").is_some(), "{body}");
        assert!(freshness.get("new_datasets").and_then(Json::as_array).is_some());
        assert!(freshness.get("modified_datasets").and_then(Json::as_array).is_some());
        assert!(freshness.get("missing_datasets").and_then(Json::as_array).is_some());
        let stats_total = value
            .get("stats")
            .and_then(|stats| stats.get("total_rows"))
            .and_then(Json::as_f64)
            .unwrap_or(0.0);
        assert!(stats_total >= 203_163.0, "{body}");
        assert_eq!(value.get("total_rows").and_then(Json::as_f64), Some(stats_total));

        // Group alias `vag` returns VAG-branded hits only.
        let vag_brands = ["volkswagen", "audi", "skoda", "seat", "cupra", "porsche"];
        let (status, body) = http_get_with_headers(
            &base,
            "/api/unified/search?q=P0100&brand=vag&kind=dtc&limit=10",
            headers,
        );
        assert_eq!(status, 200, "{body}");
        let value = json::parse(&body).expect("vag search JSON");
        assert_eq!(value.get("brand").and_then(Json::as_str), Some("vag"));
        let results = value.get("results").and_then(Json::as_array).expect("results");
        assert!(!results.is_empty(), "expected vag hits: {body}");
        for hit in results {
            let brand = hit.get("brand").and_then(Json::as_str).unwrap_or("");
            assert!(
                vag_brands.contains(&brand),
                "unexpected vag brand {brand}: {body}"
            );
            assert_eq!(hit.get("vehicle_verified"), Some(&Json::Bool(false)));
            assert!(hit.get("title_tr").is_some(), "{body}");
            assert!(hit.get("description_tr").is_some(), "{body}");
        }

        // Group alias `fiat` returns Fiat/Stellantis-group branded hits only.
        let fiat_brands = ["fiat", "alfaromeo", "alfa", "lancia", "stellantis"];
        let (status, body) = http_get_with_headers(
            &base,
            "/api/unified/search?q=P0100&brand=fiat&kind=dtc&limit=10",
            headers,
        );
        assert_eq!(status, 200, "{body}");
        let value = json::parse(&body).expect("fiat search JSON");
        let results = value.get("results").and_then(Json::as_array).expect("results");
        assert!(!results.is_empty(), "expected fiat hits: {body}");
        for hit in results {
            let brand = hit.get("brand").and_then(Json::as_str).unwrap_or("");
            assert!(
                fiat_brands.contains(&brand),
                "unexpected fiat brand {brand}: {body}"
            );
            assert_eq!(hit.get("vehicle_verified"), Some(&Json::Bool(false)));
        }
    }

    #[test]
    fn data_status_reports_file_ledger_summary() {
        let Some(db_path) = ["../../data/openlaunch_unified.sqlite", "data/openlaunch_unified.sqlite"]
            .iter()
            .map(std::path::Path::new)
            .find(|path| path.is_file())
        else {
            return;
        };
        let db = openlaunch_core::unified_db::UnifiedDb::open_read_only(db_path)
            .expect("open real unified DB");
        let summary = db.file_ledger_summary().expect("file_ledger summary");
        if summary.total_files == 0 {
            eprintln!("skip: file_ledger table not present in current real DB (pre-WP22-B)");
            return;
        }
        let mut parsed = test_parsed(SafetyMode::Simulation);
        parsed.unified_db = Some(db_path.to_string_lossy().into_owned());
        parsed.args = vec!["data-status".into()];
        let out = run(&parsed).expect("data-status run");
        let value = json::parse(&out).expect("data-status JSON");
        assert_eq!(value.get("command").and_then(Json::as_str), Some("data-status"));
        assert_eq!(value.get("vehicle_verified"), Some(&Json::Bool(false)));
        let ledger = value.get("ledger").expect("ledger object");
        assert!(ledger.get("total").is_some(), "{out}");
        let file_ledger = value.get("file_ledger").expect("file_ledger object");
        for key in [
            "total_files",
            "ingested",
            "duplicate",
            "non_data_code",
            "raw_trace",
            "quarantined",
            "unaccounted",
            "unaccounted_data_files",
            "all_accounted",
        ] {
            assert!(
                file_ledger.get(key).is_some(),
                "file_ledger missing {key}: {out}"
            );
        }
        assert!(
            file_ledger
                .get("total_files")
                .and_then(Json::as_f64)
                .unwrap_or(0.0)
                >= 1.0,
            "{out}"
        );
        assert!(
            file_ledger
                .get("ingested")
                .and_then(Json::as_f64)
                .unwrap_or(0.0)
                >= 1.0,
            "{out}"
        );
        assert!(
            file_ledger
                .get("duplicate")
                .and_then(Json::as_f64)
                .unwrap_or(0.0)
                >= 1.0,
            "{out}"
        );
        assert_eq!(
            file_ledger.get("unaccounted").and_then(Json::as_f64),
            Some(0.0),
            "{out}"
        );
        assert_eq!(
            file_ledger
                .get("unaccounted_data_files")
                .and_then(Json::as_f64),
            Some(0.0),
            "{out}"
        );
        assert_eq!(
            file_ledger.get("all_accounted"),
            Some(&Json::Bool(true)),
            "{out}"
        );
    }

    #[test]
    fn web_token_generation_is_hex_and_unique() {
        let a = generate_web_token();
        let b = generate_web_token();
        assert_eq!(a.len(), 64, "{a}");
        assert!(a.chars().all(|c| c.is_ascii_hexdigit()), "{a}");
        assert!(b.chars().all(|c| c.is_ascii_hexdigit()), "{b}");
        assert_ne!(a, b);
        assert!(is_loopback_host_header("127.0.0.1"));
        assert!(is_loopback_host_header("127.0.0.1:8080"));
        assert!(is_loopback_host_header("localhost:8080"));
        assert!(is_loopback_host_header("[::1]:8080"));
        assert!(!is_loopback_host_header("127.0.0.1.evil:80"));
        assert!(!is_loopback_host_header("192.168.1.2:80"));
        assert!(!is_loopback_host_header("localhost:"));
        assert!(origin_matches_host("http://127.0.0.1:8080", "127.0.0.1:8080"));
        assert!(origin_matches_host("https://localhost:8443", "localhost:8443"));
        assert!(!origin_matches_host("http://127.0.0.1:8081", "127.0.0.1:8080"));
        assert!(!origin_matches_host("null", "127.0.0.1:8080"));
    }

    #[test]
    fn dtc_code_lookup_cli() {
        let mut parsed = test_parsed(SafetyMode::Simulation);
        parsed.args = vec!["dtc-code".into(), "p029a".into()];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"command\":\"dtc-code\""), "{out}");
        assert!(out.contains("\"code\":\"P029A\""), "{out}");
        assert!(out.contains("\"known\":true"), "{out}");
        assert!(
            out.contains("\"description\":\"Cylinder 1 - Fuel Trim at Max Limit\""),
            "{out}"
        );
        assert!(
            out.contains("\"description_tr\":\"Silindir 1 - Yakıt Trim Üst Limitte\""),
            "{out}"
        );

        parsed.args = vec!["dtc-code".into(), "P0313".into()];
        let out = run(&parsed).unwrap();
        assert!(
            out.contains("\"description_tr\":\"Düşük Yakıtla Ateşleme Hatası Algılandı\""),
            "{out}"
        );

        parsed.args = vec!["dtc-code".into(), "P9999".into()];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"known\":false"), "{out}");
        assert!(out.contains("Güç aktarma organı kodu"), "{out}");

        parsed.args = vec!["dtc-code".into()];
        assert!(run(&parsed).is_err());
    }

    #[test]
    fn automotive9_cli_and_resolver() {
        let dir = std::env::temp_dir().join(format!(
            "openlaunch-auto9-cli-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("Fiat.json"),
            r#"{"P1172":"Fiat long trem fuel trim","P0234":"Fiat turbo overboost"}"#,
        )
        .unwrap();
        std::fs::write(
            dir.join("AlfaRomeo.json"),
            r#"{"P1172":"Alfa long trem fuel trim"}"#,
        )
        .unwrap();
        std::fs::write(
            dir.join("Volkswagen.json"),
            r#"{"00003":"Brake control unit","P0301":"VW misfire"}"#,
        )
        .unwrap();
        let d = dir.to_string_lossy().to_string();

        let mut parsed = test_parsed(SafetyMode::Simulation);
        parsed.args = vec!["automotive9".into(), d.clone()];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"command\":\"automotive9\""), "{out}");
        assert!(out.contains("\"manufacturer_count\":3"), "{out}");
        assert!(out.contains("\"code_count\":5"), "{out}");
        assert!(out.contains("\"raw_entries\":5"), "{out}");
        assert!(out.contains("{\"name\":\"Fiat\",\"codes\":2}"), "{out}");

        parsed.args = vec!["automotive9".into(), d.clone(), "p1172".into()];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"count\":2"), "{out}");
        assert!(
            out.contains("{\"manufacturer\":\"AlfaRomeo\",\"description\":\"Alfa long trem fuel trim\"}"),
            "{out}"
        );
        assert!(
            out.contains("{\"manufacturer\":\"Fiat\",\"description\":\"Fiat long trem fuel trim\"}"),
            "{out}"
        );

        parsed.args = vec!["automotive9".into(), d.clone(), "P1172".into(), "fiat".into()];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"found\":true"), "{out}");
        assert!(out.contains("\"manufacturer\":\"Fiat\""), "{out}");
        assert!(out.contains("\"description\":\"Fiat long trem fuel trim\""), "{out}");

        parsed.args = vec!["automotive9".into(), d.clone(), "P9999".into()];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"count\":0"), "{out}");

        parsed.args = vec!["automotive9".into(), d.clone(), "P1172".into(), "BMW".into()];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"found\":false"), "{out}");

        parsed.args = vec!["automotive9".into()];
        assert!(run(&parsed).is_err());

        // --auto9 flag: dtc-code cross-manufacturer lookup and resolver (dtc-info/read-dtc).
        parsed.auto9 = Some(d.clone());
        parsed.args = vec!["dtc-code".into(), "P1172".into()];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"known\":true"), "{out}");
        assert!(out.contains("\"dtc_source\":\"auto9:AlfaRomeo\""), "{out}");
        assert!(out.contains("\"manufacturer\":\"Fiat\""), "{out}");

        parsed.args = vec!["dtc-info".into(), "fiat".into(), "0".into()];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"code\":\"P0234\""), "{out}");
        assert!(out.contains("\"description\":\"Fiat turbo overboost\""), "{out}");
        assert!(out.contains("\"dtc_source\":\"auto9:Fiat\""), "{out}");
        assert!(out.contains("\"dtc_tier\":3"), "{out}");
        assert!(out.contains("\"code\":\"P0401\""), "{out}");

        parsed.args = vec!["read-dtc".into(), "fiat".into(), "0".into()];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"dtc_source\":\"auto9:Fiat\""), "{out}");

        // health --auto9 enriches module DTCs with local resolver metadata.
        parsed.args = vec!["health".into(), "fiat".into()];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"local_description\":\"Fiat turbo overboost\""), "{out}");
        assert!(out.contains("\"dtc_source\":\"auto9:Fiat\""), "{out}");
        assert!(out.contains("\"dtc_tier\":3"), "{out}");
        assert!(out.contains("\"unconfirmed\":true"), "{out}");
        assert!(out.contains("\"mode\":\"sim\""), "{out}");

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn oem_cli_stats_search_vehicle_and_integrations() {
        let dir = std::env::temp_dir().join(format!(
            "openlaunch-oem-cli-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        let ecu_dir = dir.join("ecu-json");
        std::fs::create_dir_all(&ecu_dir).unwrap();
        std::fs::write(
            dir.join("projects.json"),
            r#"{
              "projects": {
                "All": {"code":"ALL","addressing":{"00":["CAN","Primary"]},"snat":{},"dnat":{},"snat_ext":{},"dnat_ext":{},"DoIP":{}},
                "[X52] - Dacia Logan": {"code":"X52","addressing":{"02":["Injection","Engine management"]},"snat":{"02":"7E0"},"dnat":{"02":"7E8"},"snat_ext":{},"dnat_ext":{},"DoIP":{}},
                "[X79PH2] - Dacia Duster Ph2": {"code":"X79PH2","addressing":{"02":["Injection","Engine"]},"snat":{"02":"7E0"},"dnat":{"02":"7E8"},"snat_ext":{},"dnat_ext":{},"DoIP":{}},
                "[W205] - Daimler w205": {"code":"W205","addressing":{"02":["ME","Engine"]},"snat":{"02":"7E0"},"dnat":{"02":"7E8"},"snat_ext":{},"dnat_ext":{},"DoIP":{}},
                "[XPIV_C1A] - Ddt_Training DDT-Training C1A": {"code":"XPIV_C1A","addressing":{"02":["Injection","Engine"]},"snat":{"02":"7E0"},"dnat":{"02":"7E8"},"snat_ext":{},"dnat_ext":{},"DoIP":{}}
              }
            }"#,
        )
        .unwrap();
        std::fs::write(
            ecu_dir.join("X52_EMS.json"),
            r#"{
              "endian":"Big","ecuname":"EMS_X52",
              "obd":{"protocol":"CAN","send_id":"7E0","recv_id":"7E8","baudrate":500000},
              "autoidents":[{"diagversion":"68","supplier":"OL-RENAULT-PN","soft":"SW01","version":"1000"}],
              "devices":[],
              "requests":[
                {"name":"ReadEngineSpeed","sentbytes":"22 20 01","receivebyte_dataitems":{"EngineSpeed":{"firstbyte":4}}},
                {"name":"DpfRegeneration","sentbytes":"31 01 02 01","receivebyte_dataitems":{"RegenStatus":{"firstbyte":5}}}
              ],
              "data":{
                "EngineSpeed":{"bitscount":16,"bytescount":2,"scaled":true,"step":1,"offset":0,"divideby":4,"unit":"rpm","description":"Engine speed"},
                "SootMass":{"bitscount":16,"bytescount":2,"scaled":true,"step":1,"offset":0,"divideby":10,"unit":"g","description":"DPF soot mass"},
                "RegenStatus":{"bitscount":8,"bytescount":1,"lists":{"0":"idle","1":"active"}}
              }
            }"#,
        )
        .unwrap();
        std::fs::write(
            ecu_dir.join("X79_ABS.json"),
            r#"{
              "endian":"Big","ecuname":"ABS_X79",
              "obd":{"protocol":"CAN","send_id":"760","recv_id":"740","baudrate":500000},
              "autoidents":[],"devices":[],
              "requests":[{"name":"ReadWheelSpeed","sentbytes":"222001","receivebyte_dataitems":{"WheelSpeed":{"firstbyte":4}}}],
              "data":{"WheelSpeed":{"bitscount":16,"bytescount":2,"scaled":true,"step":1,"offset":0,"divideby":10,"unit":"km/h"}}
            }"#,
        )
        .unwrap();
        std::fs::write(
            ecu_dir.join("db.json"),
            r#"{"X52_EMS.json":{"projects":["x52"]},"X79_ABS.json":{"projects":["x79ph2"]}}"#,
        )
        .unwrap();
        let d = dir.to_string_lossy().to_string();

        let mut parsed = test_parsed(SafetyMode::Simulation);
        parsed.args = vec!["oem-stats".into(), d.clone()];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"command\":\"oem-stats\""), "{out}");
        assert!(
            out.contains("\"manifest\":{\"present\":true,\"entries\":2}"),
            "{out}"
        );
        assert!(out.contains("\"projects_total\":5"), "{out}");
        assert!(out.contains("\"vehicles_total\":3"), "{out}");
        assert!(out.contains("\"training_total\":1"), "{out}");
        assert!(out.contains("\"matched_vehicles\":2"), "{out}");
        assert!(out.contains("\"cache_hit\":false"), "{out}");
        assert!(out.contains("\"cache_written\":true"), "{out}");
        assert!(out.contains("\"ecu_files\":{\"count\":2"), "{out}");
        assert!(out.contains("\"requests\":3"), "{out}");
        assert!(out.contains("\"services\":1"), "{out}");
        assert!(out.contains("\"did_reads\":2"), "{out}");
        assert!(
            out.contains(
                "{\"id\":\"dacia\",\"display\":\"Dacia\",\"vehicles\":2,\"training\":0,\"matched_vehicles\":2"
            ),
            "{out}"
        );
        assert!(
            out.contains(
                "{\"id\":\"mercedes\",\"display\":\"Mercedes-Benz (Daimler)\",\"vehicles\":1,\"training\":0,\"matched_vehicles\":0"
            ),
            "{out}"
        );
        let out2 = run(&parsed).unwrap();
        assert!(out2.contains("\"cache_hit\":true"), "{out2}");
        assert!(out2.contains("\"cache_written\":false"), "{out2}");

        // oem-search: project filter + kind request + DID.
        parsed.oem_kind = Some("request".into());
        parsed.oem_project = Some("X52".into());
        parsed.args = vec!["oem-search".into(), d.clone(), "2001".into()];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"command\":\"oem-search\""), "{out}");
        assert!(out.contains("\"kind\":\"request\""), "{out}");
        assert!(out.contains("\"count\":1"), "{out}");
        assert!(out.contains("\"name\":\"ReadEngineSpeed\""), "{out}");
        assert!(out.contains("\"did\":\"0x2001\""), "{out}");
        assert!(out.contains("\"projects\":[\"X52\"]"), "{out}");
        assert!(out.contains("\"truncated\":false"), "{out}");

        // all + dpf -> request + data; limit 1 marks truncated.
        parsed.oem_kind = None;
        parsed.oem_project = None;
        parsed.oem_limit = Some(20);
        parsed.args = vec!["oem-search".into(), d.clone(), "dpf".into()];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"name\":\"DpfRegeneration\""), "{out}");
        assert!(out.contains("\"category\":\"dpf\""), "{out}");
        assert!(out.contains("\"routine_id\":\"0x0201\""), "{out}");
        assert!(out.contains("\"kind\":\"data\""), "{out}");
        assert!(out.contains("\"name\":\"SootMass\""), "{out}");
        parsed.oem_limit = Some(1);
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"count\":1"), "{out}");
        assert!(out.contains("\"truncated\":true"), "{out}");
        parsed.oem_limit = None;

        // oem-vehicle: topology, linked ECU file summary, guided routine.
        parsed.args = vec!["oem-vehicle".into(), d.clone(), "X52".into(), "10".into()];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"command\":\"oem-vehicle\""), "{out}");
        assert!(out.contains("\"code\":\"X52\""), "{out}");
        assert!(out.contains("\"name\":\"Dacia Logan\""), "{out}");
        assert!(out.contains("\"brand_pack\":\"renault\""), "{out}");
        assert!(out.contains("\"ecu_file_count\":1"), "{out}");
        assert!(out.contains("\"file\":\"X52_EMS.json\""), "{out}");
        assert!(out.contains("\"guided_total\":1"), "{out}");
        assert!(out.contains("\"routine_id\":\"0x0201\""), "{out}");
        assert!(out.contains("\"ecus\":[{\"key\":\"0x02\""), "{out}");
        parsed.args = vec!["oem-vehicle".into(), d.clone(), "Nope".into()];
        assert!(run(&parsed).is_err());
        parsed.args = vec!["oem-vehicle".into()];
        assert!(run(&parsed).is_err());

        // brands stays unchanged without --oem-dir; catalog appears with it.
        parsed.args = vec!["brands".into()];
        let plain = run(&parsed).unwrap();
        assert!(!plain.contains("\"oem\""), "{plain}");
        parsed.oem_dir = Some(d.clone());
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"brands\":["), "{out}");
        assert!(out.contains("\"oem\":{"), "{out}");
        assert!(
            out.contains("\"manifest\":{\"present\":true,\"entries\":2}"),
            "{out}"
        );
        assert!(out.contains("\"vehicles_total\":3"), "{out}");
        assert!(out.contains("\"training_total\":1"), "{out}");
        assert!(out.contains("\"matched_vehicles\":2"), "{out}");
        assert!(out.contains("\"code\":\"X52\""), "{out}");

        // identify renault --oem-dir: simulator part number matches the
        // X52_EMS auto-ident supplier -> linked X52 vehicle.
        parsed.args = vec!["identify".into(), "renault".into()];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"matched\":true"), "{out}");
        assert!(out.contains("\"brand_pack\":\"renault\""), "{out}");
        assert!(out.contains("\"vehicle_count\":2"), "{out}");
        assert!(out.contains("\"matched_ecu_files\":[\"X52_EMS.json\"]"), "{out}");
        assert!(out.contains("\"matched_vehicles\":[{\"code\":\"X52\""), "{out}");

        // health: explicit null OEM section without --oem-dir, populated with it.
        parsed.oem_dir = None;
        parsed.args = vec!["health".into(), "renault".into()];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"oem\":null"), "{out}");
        parsed.oem_dir = Some(d.clone());
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"oem\":{\"source\":\""), "{out}");
        assert!(
            out.contains(
                "\"brand_pack\":\"renault\",\"vehicles_total\":2,\"matched_vehicles\":2,\"matched_ecu_files\":2"
            ),
            "{out}"
        );
        assert!(out.contains("\"vehicles\":[{\"code\":\"X52\""), "{out}");

        // MCP: OEM commands are whitelisted and never write the cache.
        let cache_file = dir.join(".oem-index.cache.json");
        assert!(cache_file.exists());
        std::fs::remove_file(&cache_file).unwrap();
        let base = test_parsed(SafetyMode::Simulation);
        let body = format!(
            "{{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"tools/call\",\"params\":{{\"name\":\"openlaunch\",\"arguments\":{{\"args\":[\"oem-stats\",\"{}\"]}}}}}}",
            d.replace('\\', "\\\\")
        );
        let req = format!(
            "POST /mcp HTTP/1.1\r\nHost: x\r\nContent-Length: {}\r\n\r\n{}",
            body.len(),
            body
        );
        let (status, resp) = handle_http_request(req.as_bytes(), &base);
        assert_eq!(status, 200, "{resp}");
        assert!(resp.contains("\"isError\":false"), "{resp}");
        assert!(resp.contains("oem-stats"), "{resp}");
        assert!(!cache_file.exists(), "MCP must not write the OEM cache");

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn oem_renault_cli_report_and_dtc() {
        let tmp = std::env::temp_dir().join(format!(
            "openlaunch-oem-renault-cli-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&tmp);
        let root = tmp.join("root");
        let ext = tmp.join("renault");
        let ecu_dir = root.join("ecu-json");
        std::fs::create_dir_all(&ecu_dir).unwrap();
        std::fs::create_dir_all(ext.join("canze").join("ZOE")).unwrap();
        std::fs::create_dir_all(ext.join("obdb").join("Renault-ZOE")).unwrap();
        std::fs::create_dir_all(
            ext.join("obdb")
                .join("Renault-Megane")
                .join("signalsets")
                .join("v3"),
        )
        .unwrap();
        std::fs::create_dir_all(ext.join("caruspex")).unwrap();
        std::fs::write(
            root.join("projects.json"),
            r#"{"projects":{
              "All":{"code":"ALL","addressing":{},"snat":{},"dnat":{},"snat_ext":{},"dnat_ext":{},"DoIP":{}},
              "[X52] - Dacia Logan":{"code":"X52","addressing":{"02":["Injection","Engine"]},"snat":{"02":"7E0"},"dnat":{"02":"7E8"},"snat_ext":{},"dnat_ext":{},"DoIP":{}}
            }}"#,
        )
        .unwrap();
        std::fs::write(
            ecu_dir.join("X52_EMS.json"),
            r#"{
              "endian":"Big","ecuname":"EMS_X52",
              "obd":{"protocol":"CAN","send_id":"7E0","recv_id":"7E8","baudrate":500000},
              "autoidents":[],"devices":[],
              "requests":[
                {"name":"ReadEngineSpeed","sentbytes":"22 20 01","receivebyte_dataitems":{"EngineSpeed":{"firstbyte":4}}},
                {"name":"DpfRegeneration","sentbytes":"31 01 02 01","receivebyte_dataitems":{"RegenStatus":{"firstbyte":5}}}
              ],
              "data":{
                "EngineSpeed":{"bitscount":16,"bytescount":2,"scaled":true,"step":1,"offset":0,"divideby":4,"unit":"rpm"},
                "RegenStatus":{"bitscount":8,"bytescount":1,"lists":{"0":"idle","1":"active"}}
              }
            }"#,
        )
        .unwrap();
        std::fs::write(
            ecu_dir.join("db.json"),
            r#"{"X52_EMS.json":{"projects":["x52"]}}"#,
        )
        .unwrap();
        std::fs::write(
            ext.join("canze").join("ZOE").join("LBC_Dtcs.csv"),
            "33E2,[P33E2]Battery High Temperature Diagnosis\n0A1F,[P0A1F]BATTERY ENERGY CONTROL MODULE\n",
        )
        .unwrap();
        std::fs::write(
            ext.join("obdb").join("Renault-ZOE").join("default.json"),
            r#"{"commands":[{"hdr":"743","cmd":{"22":"0207"},"signals":[{"id":"ZOE_ODO_CLU","name":"Odometer","fmt":{"len":24,"max":16777215,"unit":"kilometers"}}]}]}"#,
        )
        .unwrap();
        std::fs::write(
            ext.join("obdb")
                .join("Renault-Megane")
                .join("signalsets")
                .join("v3")
                .join("default.json"),
            r#"{"commands":[{"hdr":"740","cmd":{"22":"0100"},"signals":[{"id":"MEGANE_STEER_ANGLE","name":"Steering angle","fmt":{"len":16,"unit":"degrees"}}]}]}"#,
        )
        .unwrap();
        std::fs::write(ext.join("caruspex").join("renault.csv"), "# header\n").unwrap();
        let d = root.to_string_lossy().to_string();
        let e = ext.to_string_lossy().to_string();
        let canze = ext.join("canze").to_string_lossy().to_string();

        let mut parsed = test_parsed(SafetyMode::Simulation);
        parsed.args = vec!["oem-renault".into(), d.clone()];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"command\":\"oem-renault\""), "{out}");
        assert!(out.contains("\"tier_a_total\":23"), "{out}");
        assert!(out.contains("\"tier_a_linked\":1"), "{out}");
        assert!(out.contains("\"tier_a_verified\":1"), "{out}");
        assert!(out.contains("\"model_id\":\"dacia-sandero-logan\""), "{out}");
        assert!(out.contains("\"did\":\"0x2001\""), "{out}");
        assert!(out.contains("\"routine_id\":\"0x0201\""), "{out}");
        assert!(out.contains("\"ok\":true"), "{out}");

        parsed.args = vec!["oem-renault".into(), d.clone(), "X52".into()];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"model\":{\"model_id\":\"dacia-sandero-logan\""), "{out}");
        assert!(out.contains("\"linked_files\":1"), "{out}");
        assert!(out.contains("\"ok\":true"), "{out}");

        parsed.args = vec!["oem-renault".into(), d.clone(), "renault-zoe".into()];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"model_id\":\"renault-zoe\""), "{out}");
        assert!(out.contains("\"ok\":false"), "{out}");
        assert!(out.contains("no linked ECU files for model"), "{out}");

        parsed.args = vec!["oem-renault".into(), d.clone(), "nope".into()];
        assert!(run(&parsed).is_err());
        parsed.args = vec!["oem-renault".into()];
        assert!(run(&parsed).is_err());

        parsed.args = vec!["oem-renault".into(), d.clone(), "all".into(), e.clone()];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"external\":{\"dir\""), "{out}");
        assert!(out.contains("\"total_dtcs\":2"), "{out}");
        assert!(
            out.contains("\"obdb\":[{\"repo\":\"Renault-Megane\",\"file\":\"signalsets/v3/default.json\",\"commands\":1,\"signals\":1,\"converted\":1,\"mode22\":1,\"dids\":1},{\"repo\":\"Renault-ZOE\",\"file\":\"default.json\",\"commands\":1,\"signals\":1,\"converted\":1,\"mode22\":1,\"dids\":1}]"),
            "{out}"
        );
        assert!(out.contains("\"caruspex_files\":1"), "{out}");

        parsed.args = vec![
            "oem-renault".into(),
            d.clone(),
            "obdb".into(),
            e.clone(),
        ];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"mode\":\"obdb\""), "{out}");
        assert!(out.contains("\"repos_total\":2"), "{out}");
        assert!(out.contains("\"repo\":\"Renault-Megane\""), "{out}");
        parsed.args = vec![
            "oem-renault".into(),
            d.clone(),
            "obdb".into(),
            e.clone(),
            "megane".into(),
        ];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"count\":1"), "{out}");
        assert!(out.contains("signalsets/v3/default.json"), "{out}");
        assert!(!out.contains("Renault-ZOE"), "{out}");
        parsed.args = vec![
            "oem-renault".into(),
            d.clone(),
            "obdb".into(),
            "/nonexistent-renault-data-dir".into(),
        ];
        assert!(run(&parsed).is_err());

        parsed.args = vec![
            "oem-renault".into(),
            d.clone(),
            "dtc".into(),
            "p33e2".into(),
            canze.clone(),
        ];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"vehicle\":\"ZOE\""), "{out}");
        assert!(out.contains("\"file\":\"LBC_Dtcs.csv\""), "{out}");
        assert!(
            out.contains("[P33E2]Battery High Temperature Diagnosis"),
            "{out}"
        );
        parsed.args = vec![
            "oem-renault".into(),
            d.clone(),
            "dtc".into(),
            "9999".into(),
            canze.clone(),
        ];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"count\":0"), "{out}");
        parsed.args = vec![
            "oem-renault".into(),
            d.clone(),
            "dtc".into(),
            "33E2".into(),
            "/nonexistent-canze-dir-xyz".into(),
        ];
        assert!(run(&parsed).is_err());
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn oem_vag_cli_scan_and_dtc() {
        let tmp = std::env::temp_dir().join(format!(
            "openlaunch-oem-vag-cli-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&tmp);
        let vag = tmp.join("vag");
        let auto9 = tmp.join("auto9");
        std::fs::create_dir_all(vag.join("Labels")).unwrap();
        std::fs::create_dir_all(vag.join("caruspex")).unwrap();
        std::fs::create_dir_all(vag.join("dtc")).unwrap();
        std::fs::create_dir_all(&auto9).unwrap();
        std::fs::write(
            vag.join("Labels").join("000-000-001-AA.lbl"),
            "001,0,Title\n001,1,Field\n",
        )
        .unwrap();
        std::fs::write(
            vag.join("sample.dbc"),
            "BO_ 256 Engine: 8 ECU\n SG_ Rpm : 0|16@1+ (0.25,0) [0|16383.75] \"rpm\" ECU\n",
        )
        .unwrap();
        std::fs::write(vag.join("caruspex").join("renault.csv"), "# header\n").unwrap();
        std::fs::write(vag.join("dtc").join("vw.json"), "{}").unwrap();
        std::fs::write(
            auto9.join("Volkswagen.json"),
            r#"{"P0301":"VW misfire","P0420":"VW catalyst"}"#,
        )
        .unwrap();
        let v = vag.to_string_lossy().to_string();
        let a = auto9.to_string_lossy().to_string();

        let mut parsed = test_parsed(SafetyMode::Simulation);
        parsed.args = vec!["oem-vag".into(), v.clone()];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"command\":\"oem-vag\""), "{out}");
        assert!(out.contains("\"models_total\":36"), "{out}");
        assert!(out.contains("\"tier_a_total\":28"), "{out}");
        assert!(
            out.contains("\"label_files\":1,\"labels_parsed\":1,\"label_blocks\":1,\"dbc_files\":1,\"dbc_messages\":1,\"dbc_signals\":1,\"caruspex_files\":1,\"obdb_repos\":0,\"obdb_commands\":0,\"obdb_signals\":0,\"other_files\":1"),
            "{out}"
        );

        parsed.args = vec![
            "oem-vag".into(),
            v.clone(),
            "dtc".into(),
            "p0301".into(),
            a.clone(),
        ];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"mode\":\"dtc\""), "{out}");
        assert!(out.contains("\"count\":1"), "{out}");
        assert!(out.contains("\"manufacturer\":\"Volkswagen\""), "{out}");
        assert!(out.contains("\"description\":\"VW misfire\""), "{out}");
        parsed.args = vec![
            "oem-vag".into(),
            v.clone(),
            "dtc".into(),
            "P9999".into(),
            a.clone(),
        ];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"count\":0"), "{out}");
        parsed.args = vec!["oem-vag".into()];
        assert!(run(&parsed).is_err());
        parsed.args = vec!["oem-vag".into(), "/nonexistent-vag-dir-xyz".into()];
        assert!(run(&parsed).is_err());
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn oem_vag_local_modes_cli() {
        let tmp = std::env::temp_dir().join(format!(
            "openlaunch-oem-vag-local-cli-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&tmp);
        let vag = tmp.join("vag");
        std::fs::create_dir_all(vag.join("obdb").join("Fixture-Repo").join("signalsets")).unwrap();
        std::fs::create_dir_all(vag.join("ross-tech")).unwrap();
        std::fs::create_dir_all(vag.join("community_coding")).unwrap();
        std::fs::create_dir_all(vag.join("vw-flash").join("data")).unwrap();
        std::fs::create_dir_all(vag.join("anticheat").join("x")).ok();
        std::fs::write(
            vag.join("obdb").join("Fixture-Repo").join("signalsets").join("default.json"),
            r#"{"commands":[{"hdr":"7E0","cmd":{"22":"2001"},"signals":[{"id":"RPM","fmt":{"len":16}}]}]}"#,
        )
        .unwrap();
        std::fs::create_dir_all(vag.join("obdb").join("Other-Model")).unwrap();
        std::fs::write(
            vag.join("obdb").join("Other-Model").join("default.json"),
            r#"{"commands":[{"hdr":"7E0","cmd":{"22":"2002"},"signals":[]}]}"#,
        )
        .unwrap();
        std::fs::write(
            vag.join("ross-tech").join("fault_codes_full.json"),
            r#"{"count":1,"codes":[{"title":"00003 - Control Module","summary":"Control Module faulty"}]}"#,
        )
        .unwrap();
        std::fs::write(
            vag.join("ross-tech").join("procedures_and_coding.json"),
            r#"{"count":1,"pages":[{"title":"MQB coding","summary":"Long coding helper"}]}"#,
        )
        .unwrap();
        std::fs::write(
            vag.join("community_coding").join("carscanner_coding_guides.json"),
            r#"{"source":"https://carscanner.info","pages":[{"url":"u1","text":"MQB guide text"}]}"#,
        )
        .unwrap();
        std::fs::write(
            vag.join("vw-flash").join("data").join("box_codes.csv"),
            "box_code,box_version,engine_name,cboot_version,asw_version,cal_version,ecm3_address_start,ecm3_address_end\n03F906070A,9688,SIMOS10.10,SA161,SA161EB0,SA100EB0,535184512,535186716\n",
        )
        .unwrap();
        std::fs::write(
            vag.join("vw-flash").join("data").join("dtcs.csv"),
            "code,pcode,name\n14823,P060600,ECM/PCM Processor\n",
        )
        .unwrap();
        std::fs::create_dir_all(vag.join("vw-flash").join("logs").join("csv")).unwrap();
        std::fs::write(
            vag.join("vw-flash").join("logs").join("csv").join("parameters_22.csv"),
            "Name,Unit,Equation,Format,Address,Length,Signed\nAirflow,kg/hr,x,%01.0f,0x2032,2,FALSE\n",
        )
        .unwrap();
        let v = vag.to_string_lossy().to_string();
        let mut parsed = test_parsed(SafetyMode::Simulation);

        parsed.args = vec!["oem-vag".into(), v.clone(), "obdb".into()];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"mode\":\"obdb\""), "{out}");
        assert!(out.contains("\"repos_total\":2"), "{out}");
        assert!(out.contains("\"Fixture-Repo\""), "{out}");
        assert!(out.contains("\"signals\":1"), "{out}");
        parsed.args = vec!["oem-vag".into(), v.clone(), "obdb".into(), "other".into()];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"count\":1"), "{out}");
        assert!(out.contains("\"Other-Model\""), "{out}");
        assert!(!out.contains("Fixture-Repo"), "{out}");

        parsed.args = vec!["oem-vag".into(), v.clone(), "ross-tech".into()];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"mode\":\"ross-tech\""), "{out}");
        assert!(out.contains("\"fault_codes\":1"), "{out}");
        assert!(out.contains("\"procedures\":1"), "{out}");
        assert!(out.contains("\"code\":\"00003\""), "{out}");
        parsed.args = vec!["oem-vag".into(), v.clone(), "ross-tech".into(), "mqb".into()];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"codes\":[]"), "{out}");
        assert!(out.contains("MQB coding"), "{out}");

        parsed.args = vec!["oem-vag".into(), v.clone(), "community".into(), "guide".into()];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"mode\":\"community\""), "{out}");
        assert!(out.contains("\"guides\":1"), "{out}");
        assert!(out.contains("\"count\":1"), "{out}");

        parsed.args = vec!["oem-vag".into(), v.clone(), "flash".into(), "simos".into()];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"mode\":\"flash\""), "{out}");
        assert!(out.contains("\"box_codes\":1"), "{out}");
        assert!(out.contains("SIMOS10.10"), "{out}");
        assert!(out.contains("\"dtcs\":[]"), "{out}");
        parsed.args = vec!["oem-vag".into(), v.clone(), "flash".into(), "airflow".into()];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"params22\":1"), "{out}");
        assert!(out.contains("\"address\":\"0x2032\""), "{out}");

        let empty = tmp.join("empty");
        std::fs::create_dir_all(&empty).unwrap();
        parsed.args = vec![
            "oem-vag".into(),
            empty.to_string_lossy().to_string(),
            "flash".into(),
        ];
        assert!(run(&parsed).is_err());
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn oem_stellantis_local_sources_cli() {
        let tmp = std::env::temp_dir().join(format!(
            "openlaunch-stellantis-sources-cli-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&tmp);
        let root = tmp.join("stellantis");
        let messer = root.join("stellantis-config-messer");
        std::fs::create_dir_all(&messer).unwrap();
        std::fs::create_dir_all(root.join("arduino-psa-diag").join("actuators")).unwrap();
        std::fs::create_dir_all(root.join("arduino-psa-diag").join("dtc")).unwrap();
        std::fs::create_dir_all(root.join("multiecuscan")).unwrap();
        std::fs::create_dir_all(
            root.join("obdb")
                .join("Fiat-500")
                .join("signalsets")
                .join("v3"),
        )
        .unwrap();
        std::fs::write(
            messer.join("zones.json"),
            r#"{"_info":"fixture","seedkey":{"sec1":[1,2,3]},
               "modules":[{"id":"BSI","name":"Body","tx":"752","rx":"652","key":"B4E0",
                 "traceability":"yes","byteOffset":0,
                 "zones":[{"id":"2200","name":"Fuel","fields":[
                   {"en":"Fuel mode","fi":"Poltto","byteStart":2,"mask":"FF","type":"enum",
                    "options":[{"en":"A","fi":"","val":"00"}]}]}]}]}"#,
        )
        .unwrap();
        std::fs::write(
            messer.join("bsi-mapped-params.json"),
            r#"{"note":"n","root_read":"35","zones":{"B2":[
               {"index":1,"len":1,"type":"bool","label":"Factory mode",
                "values":[{"val":"00","en":"Inactive"},{"val":"01","en":"Active"}]}]}}"#,
        )
        .unwrap();
        std::fs::write(
            messer.join("bsi-open-zones.json"),
            r#"{"note":"n","platforms":{"OPEN":{"car":"BSI","bus":"KWP","zones":[
               {"id":"80","name":"Telecoding","read":"2180","write":"3B80","fields":[
                 {"en":"Diagnostic version","fi":"Diag","byteStart":16,"mask":"FF",
                  "type":"enum","options":[]}]}]}}}"#,
        )
        .unwrap();
        std::fs::write(
            messer.join("dtc.json"),
            r#"{"8D0E":"sulkupainikkeen virtapiiri","01B":"tiedonsiirtoyhteys"}"#,
        )
        .unwrap();
        std::fs::write(
            root.join("arduino-psa-diag").join("actuators").join("TEST.md"),
            "## Commands A\n| Command | Description |\n|--|--|\n| 22D4XX | Measures |\n",
        )
        .unwrap();
        std::fs::write(
            root.join("arduino-psa-diag").join("dtc").join("AAS_MMC.md"),
            "# AAS DTC\n\n| Code | Detail |\n| - | - |\n| B2526 | Exterior front right sensor fault |\n",
        )
        .unwrap();
        std::fs::write(
            root.join("multiecuscan").join("supported_vehicles.json"),
            r#"{"source":"https://multiecuscan.net","count":2,"vehicles":[
              {"vehicle":"Home","ecus_raw":"Forum"},
              {"vehicle":"Test Car","ecus_raw":"ECU A |INFO|DTC|PRM| KL 3-Pin ECU B |INFO|ACT| ELM A3"}]}"#,
        )
        .unwrap();
        std::fs::write(
            root.join("obdb")
                .join("Fiat-500")
                .join("signalsets")
                .join("v3")
                .join("default.json"),
            r#"{"commands":[{"hdr":"7E0","cmd":{"22":"2001"},"signals":[{"id":"RPM","fmt":{"len":16,"div":4,"unit":"rpm"}}]}]}"#,
        )
        .unwrap();
        let r = root.to_string_lossy().to_string();
        let mut parsed = test_parsed(SafetyMode::Simulation);

        parsed.args = vec!["oem-stellantis".into(), r.clone(), "obdb".into()];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"mode\":\"obdb\""), "{out}");
        assert!(out.contains("\"repos_total\":1"), "{out}");
        assert!(out.contains("\"repo\":\"Fiat-500\""), "{out}");
        assert!(out.contains("\"commands\":1"), "{out}");
        parsed.args = vec!["oem-stellantis".into(), r.clone(), "obdb".into(), "nope".into()];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"count\":0"), "{out}");

        parsed.args = vec!["oem-stellantis".into(), r.clone(), "config-messer".into()];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"mode\":\"config-messer\""), "{out}");
        assert!(out.contains("\"modules\":1"), "{out}");
        assert!(out.contains("\"zones\":1"), "{out}");
        assert!(out.contains("\"dtc\":{\"codes\":2}"), "{out}");
        parsed.args = vec![
            "oem-stellantis".into(),
            r.clone(),
            "config-messer".into(),
            "fuel".into(),
        ];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"zone_matches\":[{\"module\":\"BSI\""), "{out}");
        assert!(out.contains("Fuel mode"), "{out}");
        parsed.args = vec![
            "oem-stellantis".into(),
            r.clone(),
            "config-messer".into(),
            "8d0e".into(),
        ];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"dtc_detail\":\"sulkupainikkeen virtapiiri\""), "{out}");
        assert!(out.contains("\"code\":\"8D0E\""), "{out}");

        parsed.args = vec![
            "oem-stellantis".into(),
            r.clone(),
            "arduino".into(),
            "measures".into(),
        ];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"mode\":\"arduino\""), "{out}");
        assert!(out.contains("\"actuators\":1"), "{out}");
        assert!(out.contains("\"dtcs\":1"), "{out}");
        assert!(out.contains("22D4XX"), "{out}");
        parsed.args = vec![
            "oem-stellantis".into(),
            r.clone(),
            "arduino".into(),
            "b2526".into(),
        ];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"dtc_exact\":[{\"ecu\":\"AAS_MMC\""), "{out}");
        assert!(out.contains("Exterior front right sensor fault"), "{out}");

        parsed.args = vec![
            "oem-stellantis".into(),
            r.clone(),
            "multiecuscan".into(),
            "test car".into(),
        ];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"mode\":\"multiecuscan\""), "{out}");
        assert!(out.contains("\"vehicles\":2"), "{out}");
        assert!(out.contains("\"ecus\":2"), "{out}");
        assert!(out.contains("\"count\":1"), "{out}");
        assert!(out.contains("\"name\":\"ECU A\""), "{out}");
        assert!(out.contains("\"adapters\":[\"ELM\",\"A3\"]"), "{out}");

        parsed.args = vec![
            "oem-stellantis".into(),
            "/nonexistent-stellantis-sources".into(),
            "obdb".into(),
        ];
        assert!(run(&parsed).is_err());
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn wp10_cli_modes() {
        let mut parsed = test_parsed(SafetyMode::Simulation);
        // Missing-data errors must be explicit for every new command.
        for cmd in ["fiat-tr", "seedkey-db", "manuals-kb", "mqb-extra"] {
            parsed.args = vec![cmd.to_string()];
            assert!(run(&parsed).is_err(), "{cmd} without dir");
            parsed.args = vec![cmd.to_string(), "/nonexistent-wp10-dir".to_string()];
            assert!(run(&parsed).is_err(), "{cmd} missing dir");
        }
        // Optional real-data smoke (CI without data/ skips).
        for base in ["data", "../../data"] {
            let root = std::path::Path::new(base);
            let fiat = root.join("stellantis/fiat_tr");
            let staged = root.join("staged/seedkey_and_routines");
            let manuals = root.join("staged/manuals_pipeline");
            if !fiat.join("parsed/fiat_proxi_bytes_verified.json").is_file()
                || !staged.join("unlock-ecu/UnlockECU/db.json").is_file()
                || !manuals.join("parsed/fiat_ducato_edc16c39_manual.json").is_file()
            {
                continue;
            }
            let f = fiat.to_string_lossy().to_string();
            let s = staged.to_string_lossy().to_string();
            let m = manuals.to_string_lossy().to_string();

            parsed.args = vec!["fiat-tr".into(), f.clone(), "summary".into()];
            let out = run(&parsed).unwrap();
            assert!(out.contains("\"command\":\"fiat-tr\""), "{out}");
            assert!(out.contains("\"vehicle_verified\":false"), "{out}");
            assert!(out.contains("\"total_records\":1122"), "{out}");
            assert!(out.contains("\"proxi_bytes\":16"), "{out}");
            parsed.args = vec!["fiat-tr".into(), f.clone(), "pids".into(), "DPF".into()];
            let out = run(&parsed).unwrap();
            assert!(out.contains("\"danardi78_count\":22"), "{out}");
            parsed.args = vec!["fiat-tr".into(), f.clone(), "proxi".into(), "157".into()];
            let out = run(&parsed).unwrap();
            assert!(out.contains("\"byte\":157"), "{out}");
            assert!(out.contains("\"count\":1"), "{out}");
            parsed.args = vec!["fiat-tr".into(), f.clone(), "ducato".into()];
            let out = run(&parsed).unwrap();
            assert!(out.contains("\"x250_rows\":40"), "{out}");
            assert!(out.contains("\"ducato_2023_rows\":71"), "{out}");
            parsed.args = vec!["fiat-tr".into(), f.clone(), "marelli".into(), "MJD6F3".into()];
            let out = run(&parsed).unwrap();
            assert!(out.contains("\"total\":541"), "{out}");

            parsed.args = vec!["seedkey-db".into(), s.clone(), "summary".into()];
            let out = run(&parsed).unwrap();
            assert!(out.contains("\"command\":\"seedkey-db\""), "{out}");
            assert!(out.contains("\"vehicle_verified\":false"), "{out}");
            assert!(out.contains("\"entries\":3039"), "{out}");
            assert!(out.contains("\"files\":43"), "{out}");
            parsed.args = vec![
                "seedkey-db".into(),
                s.clone(),
                "lookup".into(),
                "acc_205_entriegeln".into(),
            ];
            let out = run(&parsed).unwrap();
            assert!(out.contains("\"count\":1"), "{out}");
            assert!(out.contains("EDIFF290"), "{out}");
            parsed.args = vec!["seedkey-db".into(), s.clone(), "psa-keys".into()];
            let out = run(&parsed).unwrap();
            assert!(out.contains("\"total_rows\":139"), "{out}");
            parsed.args = vec!["seedkey-db".into(), s.clone(), "beemuu".into(), "4002".into()];
            let out = run(&parsed).unwrap();
            assert!(out.contains("\"signal_count\":7"), "{out}");

            parsed.args = vec!["manuals-kb".into(), m.clone(), "summary".into()];
            let out = run(&parsed).unwrap();
            assert!(out.contains("\"command\":\"manuals-kb\""), "{out}");
            assert!(out.contains("\"vehicle_verified\":false"), "{out}");
            assert!(out.contains("\"dtc_count\":110"), "{out}");
            assert!(out.contains("\"entry_count\":39"), "{out}");
            assert!(out.contains("\"report_count\":49"), "{out}");
            assert!(out.contains("\"ssp_count\":61"), "{out}");
            parsed.args = vec!["manuals-kb".into(), m.clone(), "edc16".into(), "P0016".into()];
            let out = run(&parsed).unwrap();
            assert!(out.contains("\"code\":\"P0016\""), "{out}");
            assert!(out.contains("\"confidence\":\"oem_manual\""), "{out}");
            parsed.args = vec!["manuals-kb".into(), m.clone(), "pq25".into(), "Seat".into()];
            let out = run(&parsed).unwrap();
            assert!(out.contains("Seat Ibiza 6J"), "{out}");
            parsed.args = vec!["manuals-kb".into(), m.clone(), "reports".into(), "DF025".into()];
            let out = run(&parsed).unwrap();
            assert!(out.contains("DF025"), "{out}");
            parsed.args = vec!["manuals-kb".into(), m.clone(), "ssp".into(), "DSG".into()];
            let out = run(&parsed).unwrap();
            assert!(out.contains("DSG"), "{out}");

            parsed.args = vec!["mqb-extra".into(), s.clone(), "summary".into()];
            let out = run(&parsed).unwrap();
            assert!(out.contains("\"command\":\"mqb-extra\""), "{out}");
            assert!(out.contains("\"vehicle_verified\":false"), "{out}");
            assert!(out.contains("\"total_definitions\":528"), "{out}");
            assert!(out.contains("\"total\":773"), "{out}");
            assert!(out.contains("\"files\":121"), "{out}");
            parsed.args = vec!["mqb-extra".into(), s.clone(), "mdf".into(), "CAN".into(), "3".into()];
            let out = run(&parsed).unwrap();
            assert!(out.contains("\"returned\":3"), "{out}");
            parsed.args = vec!["mqb-extra".into(), s.clone(), "j533".into(), "0x000101".into()];
            let out = run(&parsed).unwrap();
            assert!(out.contains("\"display_code\":\"B200044 / B200000\""), "{out}");
            eprintln!("wp10 real CLI smoke ok");
            break;
        }
    }

    #[test]
    fn wp9_wave_a_cli_modes() {
        let tmp = std::env::temp_dir().join(format!(
            "openlaunch-wp9-wave-a-cli-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&tmp);
        // Delphi fixture
        let catalogs = tmp.join("delphi");
        std::fs::create_dir_all(catalogs.join("vin")).unwrap();
        std::fs::write(
            catalogs.join("testbrand.json"),
            r#"{"$schema":"https://example/oem-catalog-v2","manufacturer_key":"TEST","display_name":"Test Motors","default_source":"OBDb test",
               "ecus":[{"address":"0x10","name":"ecu"}],
               "dids":[{"did":"0x1000","name":"oil_temp","description":"oil temperature","verified":false,"decoder":{"kind":"ascii"}}]}"#,
        )
        .unwrap();
        std::fs::write(
            catalogs.join("dtc-test.json"),
            r#"{"$schema":"https://example/dtc-catalog-v1","name":"Test DTC","default_source":"OBDb test",
               "dtcs":[{"code":"P0100","description":"Test MAF","verified":false}]}"#,
        )
        .unwrap();
        std::fs::write(
            catalogs.join("vin").join("wmi.json"),
            r#"{"entries":[{"wmi":"TST","name":"Test Motors"}]}"#,
        )
        .unwrap();
        // DTC bulk fixture (wal33d txt)
        let bulk = tmp.join("global");
        std::fs::create_dir_all(
            bulk.join("wal33d-dtc-database")
                .join("data")
                .join("source-data"),
        )
        .unwrap();
        std::fs::write(
            bulk.join("wal33d-dtc-database")
                .join("data")
                .join("source-data")
                .join("honda_codes.txt"),
            "P1106 - BARO Circuit Range Performance Malfunction\n",
        )
        .unwrap();
        // WiCAN fixture
        let wican = tmp.join("profiles.json");
        std::fs::write(
            &wican,
            r#"{"cars":[{"car_model":"Test EV","init":"ATSP6;","pids":[{"pid":"220101","parameters":[{"name":"SOC","expression":"[B3:B4]*0.25","unit":"%","class":"battery"}]}]}]}"#,
        )
        .unwrap();
        // PyPSADiag fixture
        let psa_base = tmp.join("psa");
        std::fs::create_dir_all(psa_base.join("data").join("dtc")).unwrap();
        std::fs::create_dir_all(psa_base.join("json").join("VCU")).unwrap();
        std::fs::create_dir_all(psa_base.join("i18n")).unwrap();
        std::fs::write(
            psa_base.join("data").join("dtc").join("AAS.json"),
            r#"{"_comment":{"name":"meta"},"B1000":{"name":"Test park fault"}}"#,
        )
        .unwrap();
        std::fs::write(
            psa_base.join("json").join("VCU").join("E_VCU.json"),
            r#"{"name":"E_VCU","tx_id":"6A2","rx_id":"682","protocol":"uds","key_type":"single","keys":"0107","zones":{"2100":{"name":"z","tab":"tele","type":"raw","form_type":"multi","params":[]}}}"#,
        )
        .unwrap();
        std::fs::write(
            psa_base.join("i18n").join("PyPSADiag_translated_tr.qt.ts"),
            r#"<TS language="tr_TR" sourcelanguage="en_EN"><context><name/><message><source>Zone</source><translation>Alan</translation></message></context></TS>"#,
        )
        .unwrap();
        let d = catalogs.to_string_lossy().to_string();
        let b = bulk.to_string_lossy().to_string();
        let w = wican.to_string_lossy().to_string();
        let p = psa_base.to_string_lossy().to_string();
        let mut parsed = test_parsed(SafetyMode::Simulation);

        parsed.args = vec!["delphi".into(), d.clone(), "summary".into()];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"mode\":\"summary\""), "{out}");
        assert!(out.contains("\"brands\":1"), "{out}");
        assert!(out.contains("\"brand_records\":2"), "{out}");
        assert!(out.contains("\"dtcs\":1"), "{out}");
        assert!(out.contains("\"wmi_entries\":1"), "{out}");
        parsed.args = vec!["delphi".into(), d.clone(), "brand".into(), "TEST".into()];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"mode\":\"brand\""), "{out}");
        assert!(out.contains("\"entries\":2"), "{out}");
        assert!(out.contains("\"verified\":0"), "{out}");
        parsed.args = vec!["delphi".into(), d.clone(), "dtc".into(), "test".into()];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"mode\":\"dtc\""), "{out}");
        assert!(out.contains("\"code\":\"P0100\""), "{out}");
        parsed.args = vec!["delphi".into(), d.clone(), "wmi".into(), "TST123".into()];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"found\":true"), "{out}");
        assert!(out.contains("\"verified\":false"), "{out}");
        parsed.args = vec![
            "delphi".into(),
            d.clone(),
            "search-did".into(),
            "oil".into(),
        ];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"count\":1"), "{out}");
        assert!(out.contains("oil_temp"), "{out}");

        parsed.args = vec!["dtc-bulk".into(), b.clone(), "summary".into()];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"total\":1"), "{out}");
        assert!(out.contains("\"raw_records\":1"), "{out}");
        parsed.args = vec![
            "dtc-bulk".into(),
            b.clone(),
            "lookup".into(),
            "P1106".into(),
        ];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"found\":true"), "{out}");
        assert!(out.contains("BARO"), "{out}");
        parsed.args = vec![
            "dtc-bulk".into(),
            b.clone(),
            "search".into(),
            "baro".into(),
        ];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"count\":1"), "{out}");

        parsed.args = vec!["wican".into(), w.clone(), "summary".into()];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"cars\":1"), "{out}");
        assert!(out.contains("\"pids\":1"), "{out}");
        parsed.args = vec![
            "wican".into(),
            w.clone(),
            "search".into(),
            "SOC".into(),
        ];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"count\":1"), "{out}");
        parsed.args = vec![
            "wican".into(),
            w.clone(),
            "eval".into(),
            "Test EV".into(),
            "[B3:B4]*0.25".into(),
            "040C0C3000".into(),
        ];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"value\":3072"), "{out}");
        parsed.args = vec![
            "wican".into(),
            w.clone(),
            "eval".into(),
            "Test EV".into(),
            "B3".into(),
            "zz".into(),
        ];
        assert!(run(&parsed).is_err());

        parsed.args = vec!["pypsadiag".into(), p.clone(), "summary".into()];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"files\":1"), "{out}");
        assert!(out.contains("\"entries\":1"), "{out}");
        assert!(out.contains("\"ecus\":1"), "{out}");
        parsed.args = vec![
            "pypsadiag".into(),
            p.clone(),
            "dtc".into(),
            "B1000".into(),
        ];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"exact\":{\"code\":\"B1000\""), "{out}");
        assert!(out.contains("Test park fault"), "{out}");
        parsed.args = vec![
            "pypsadiag".into(),
            p.clone(),
            "ecus".into(),
            "VCU".into(),
        ];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"count\":1"), "{out}");
        assert!(out.contains("VCU/E_VCU.json"), "{out}");
        parsed.args = vec![
            "pypsadiag".into(),
            p.clone(),
            "tr-search".into(),
            "Zone".into(),
        ];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"translation\":\"Alan\""), "{out}");
        parsed.args = vec![
            "delphi".into(),
            "/nonexistent-delphi-catalogs".into(),
            "summary".into(),
        ];
        assert!(run(&parsed).is_err());

        // Optional real-data CLI smoke (CI without data/ skips).
        for base in ["data", "../../data"] {
            let root = std::path::Path::new(base);
            if !root.join("global/erdesigns-delphi-obd/catalogs").is_dir() {
                continue;
            }
            let real_delphi = root.join("global/erdesigns-delphi-obd/catalogs");
            parsed.args = vec![
                "delphi".into(),
                real_delphi.to_string_lossy().to_string(),
                "summary".into(),
            ];
            let out = run(&parsed).unwrap();
            assert!(out.contains("\"brand_records\":75442"), "{out}");
            parsed.args = vec![
                "delphi".into(),
                real_delphi.to_string_lossy().to_string(),
                "wmi".into(),
                "WBA".into(),
            ];
            let out = run(&parsed).unwrap();
            assert!(out.contains("\"name\":\"BMW\""), "{out}");
            assert!(out.contains("\"verified\":false"), "{out}");
            parsed.args = vec![
                "dtc-bulk".into(),
                root.join("global").to_string_lossy().to_string(),
                "lookup".into(),
                "P0100".into(),
            ];
            let out = run(&parsed).unwrap();
            assert!(out.contains("\"found\":true"), "{out}");
            parsed.args = vec![
                "wican".into(),
                root.join("global/meatpi-wican-fw/vehicle_profiles.json")
                    .to_string_lossy()
                    .to_string(),
                "summary".into(),
            ];
            let out = run(&parsed).unwrap();
            assert!(out.contains("\"cars\":90"), "{out}");
            parsed.args = vec![
                "pypsadiag".into(),
                root.join("stellantis/pypsadiag").to_string_lossy().to_string(),
                "dtc".into(),
                "B1000".into(),
            ];
            let out = run(&parsed).unwrap();
            assert!(out.contains("\"count\":17"), "{out}");
            eprintln!("wp9 wave A real CLI smoke ok");
            break;
        }
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn wp9_wave_b_cli_modes() {
        let tmp = std::env::temp_dir().join(format!(
            "openlaunch-wp9-wave-b-cli-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&tmp);
        // BimmerCode fixture
        let root = tmp.join("data");
        let bbase = root.join("bmw/gtsulaia-bimmercode/data");
        std::fs::create_dir_all(&bbase).unwrap();
        std::fs::write(
            bbase.join("codes.json"),
            r#"{"codes":[{"code":"P0100","title":{"en":"MAF circuit","ru":"ДМРВ цепь","ka":"MAF წრედი"},"description":{"en":"desc","ru":"опис","ka":"აღწერა"},"solutions":{"en":["check wiring"],"ru":[],"ka":[]},"applicableModels":["E90"],"engineCodes":["N52"],"category":"Engine","severity":"Low"}]}"#,
        )
        .unwrap();
        // Renault DF/P map fixture
        let renault = tmp.join("renault");
        std::fs::create_dir_all(&renault).unwrap();
        std::fs::write(
            renault.join("renault_df_dtc_pcode_leverandco.json"),
            r#"[["DF002","DTC0613 / P0613","ECU"],["DF039","DTC0725 / P0725","Speed"],["DF059","DTCC100","Link"]]"#,
        )
        .unwrap();
        let r = root.to_string_lossy().to_string();
        let rn = renault.to_string_lossy().to_string();
        let mut parsed = test_parsed(SafetyMode::Simulation);

        parsed.args = vec!["bmw-extra".into(), r.clone(), "bimmercode".into(), "P0100".into()];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"mode\":\"bimmercode\""), "{out}");
        assert!(out.contains("\"entries\":1"), "{out}");
        assert!(out.contains("\"exact_count\":1"), "{out}");
        assert!(out.contains("MAF circuit"), "{out}");
        assert!(out.contains("ДМРВ цепь"), "{out}");
        parsed.args = vec!["bmw-extra".into(), r.clone(), "bimmercode".into(), "wiring".into()];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"exact_count\":0"), "{out}");
        assert!(out.contains("\"count\":1"), "{out}");

        parsed.args = vec!["renault-wp9".into(), rn.clone(), "df".into(), "DF002".into()];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"mode\":\"df\""), "{out}");
        assert!(out.contains("\"found\":true"), "{out}");
        assert!(out.contains("\"df_code\":\"DF002\""), "{out}");
        parsed.args = vec!["renault-wp9".into(), rn.clone(), "df".into(), "P0613".into()];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"found\":true"), "{out}");
        assert!(out.contains("\"df_code\":\"DF002\""), "{out}");
        parsed.args = vec!["renault-wp9".into(), rn.clone(), "df".into(), "DF999".into()];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"found\":false"), "{out}");
        parsed.args = vec!["renault-wp9".into(), rn.clone(), "df".into()];
        assert!(run(&parsed).is_err());

        parsed.args = vec!["bmw-extra".into(), r.clone(), "bogus".into()];
        assert!(run(&parsed).is_err());
        parsed.args = vec!["bmw-extra".into(), "/nonexistent-bmw-extra".into(), "bimmercode".into(), "P0100".into()];
        assert!(run(&parsed).is_err());
        parsed.args = vec!["community-sheets".into(), "/nonexistent-sheets".into(), "gmlan".into()];
        assert!(run(&parsed).is_err());

        // Optional real-data smoke for every Wave B CLI command (skips without data/).
        for base in ["data", "../../data"] {
            let base_path = std::path::Path::new(base);
            if !base_path.join("staged/google_sheets").is_dir()
                || !base_path.join("bmw/gtsulaia-bimmercode/data").is_dir()
            {
                continue;
            }
            let root_s = base.to_string();
            let rn_s = base_path.join("renault").to_string_lossy().to_string();
            parsed.args = vec!["bmw-extra".into(), root_s.clone(), "bimmercode".into(), "102613".into()];
            let out = run(&parsed).unwrap();
            assert!(out.contains("\"entries\":9950"), "{out}");
            assert!(out.contains("Датчик массового расхода воздуха"), "{out}");
            parsed.args = vec!["bmw-extra".into(), root_s.clone(), "ms4x".into(), "0x316".into()];
            let out = run(&parsed).unwrap();
            assert!(out.contains("\"messages\":23"), "{out}");
            assert!(out.contains("\"frames\":7"), "{out}");
            parsed.args = vec!["bmw-extra".into(), root_s.clone(), "mb-w203".into(), "0x035D".into()];
            let out = run(&parsed).unwrap();
            assert!(out.contains("\"tabs\":7"), "{out}");
            assert!(out.contains("\"buses\":4"), "{out}");
            assert!(out.contains("\"frames\":1005"), "{out}");

            parsed.args = vec!["renault-wp9".into(), rn_s.clone(), "spring".into()];
            let out = run(&parsed).unwrap();
            assert!(out.contains("\"ecus\":18"), "{out}");
            assert!(out.contains("\"rows\":984"), "{out}");
            parsed.args = vec!["renault-wp9".into(), rn_s.clone(), "k9k".into(), "flow".into()];
            let out = run(&parsed).unwrap();
            assert!(out.contains("\"files\":4"), "{out}");
            assert!(out.contains("\"rows\":885"), "{out}");
            parsed.args = vec!["renault-wp9".into(), rn_s.clone(), "r5".into()];
            let out = run(&parsed).unwrap();
            assert!(out.contains("\"ecus\":25"), "{out}");
            assert!(out.contains("\"pids\":2761"), "{out}");
            parsed.args = vec!["renault-wp9".into(), rn_s.clone(), "df".into(), "P0613".into()];
            let out = run(&parsed).unwrap();
            assert!(out.contains("\"df_code\":\"DF002\""), "{out}");

            parsed.args = vec!["community-sheets".into(), root_s.clone(), "gmlan".into(), "CHIME".into()];
            let out = run(&parsed).unwrap();
            assert!(out.contains("\"tabs\":31"), "{out}");
            assert!(out.contains("\"total_rows\":1403"), "{out}");
            assert!(out.contains("\"count\":4"), "{out}");
            parsed.args = vec!["community-sheets".into(), root_s.clone(), "fiesta".into()];
            let out = run(&parsed).unwrap();
            assert!(out.contains("\"frames\":40879"), "{out}");
            assert!(out.contains("\"messages\":32"), "{out}");
            parsed.args = vec!["community-sheets".into(), root_s.clone(), "nissan".into(), "Steering".into()];
            let out = run(&parsed).unwrap();
            assert!(out.contains("\"tabs\":11"), "{out}");
            assert!(out.contains("\"rows\":1591"), "{out}");
            assert!(out.contains("\"count\":16"), "{out}");
            parsed.args = vec!["community-sheets".into(), root_s.clone(), "pids".into(), "hyundai".into(), "ABS".into()];
            let out = run(&parsed).unwrap();
            assert!(out.contains("\"csv_pids\":120"), "{out}");
            assert!(out.contains("\"csp_pids\":139"), "{out}");
            assert!(out.contains("\"count\":15"), "{out}");
            eprintln!("wp9 wave B real CLI smoke ok");
            break;
        }
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn oem_ev_global_bmw_local_sources_cli() {
        let tmp = std::env::temp_dir().join(format!(
            "openlaunch-ev-global-bmw-sources-cli-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&tmp);
        // EV: OVMS + Iternio
        let ev = tmp.join("ev");
        let comp = ev
            .join("ovms-vehicles")
            .join("vehicle")
            .join("OVMS.V3")
            .join("components")
            .join("vehicle_test")
            .join("src");
        std::fs::create_dir_all(&comp).unwrap();
        std::fs::write(
            comp.join("vehicle_test.cpp"),
            "static const OvmsPoller::poll_pid_t t[] = {\n  { 0x6b4, 0x694, VEHICLE_POLL_TYPE_READDATA, 0xD410, { 0, 5, 1, 999 }, 0, ISOTP_STD },\n  POLL_LIST_END\n};\n",
        )
        .unwrap();
        let iternio = ev.join("iternio-ev-obd-pids").join("volkswagen");
        std::fs::create_dir_all(&iternio).unwrap();
        std::fs::write(
            iternio.join("MEB.json"),
            r#"{"init_commands":{"command":["ATZ","ATSP6"]},"data_commands":{"command":["220101"]},
               "obd_protocol":"7",
               "soc":{"equation":"A/2","command":"220101","ecu":"7E4","type":"Number"},
               "is_charging":{"formula":"{j:1}","command":"220101","header":"7E5","type":"Boolean"}}"#,
        )
        .unwrap();
        std::fs::write(
            ev.join("iternio-ev-obd-pids").join("obdble_cars.json"),
            r#"{"volkswagen:meb:*":{"supports":["charging"],"pids":"MEB"}}"#,
        )
        .unwrap();
        // Global: opendbc-car
        let car = tmp
            .join("global")
            .join("opendbc-car")
            .join("opendbc")
            .join("car");
        std::fs::create_dir_all(car.join("toyota")).unwrap();
        std::fs::write(
            car.join("uds.py"),
            "class DATA_IDENTIFIER_TYPE(IntEnum):\n  VIN = 0xF190\n  APPLICATION_SOFTWARE_IDENTIFICATION = 0xF181\n\nclass NEXT:\n  X = 1\n",
        )
        .unwrap();
        std::fs::write(
            car.join("toyota").join("fingerprints.py"),
            "FW_VERSIONS = {\n (Ecu.abs, 0x7b0, None): [b'F152607060'],\n (Ecu.fwdRadar, 0x750, 0xf): [b'8821F4702000'],\n}\n",
        )
        .unwrap();
        std::fs::write(
            car.join("toyota").join("values.py"),
            "FW_QUERY_CONFIG = FwQueryConfig(requests=[Request([StdQueries.UDS_VERSION_REQUEST], [StdQueries.UDS_VERSION_RESPONSE])],)\n",
        )
        .unwrap();
        // BMW: BimmerJson
        let ex = tmp
            .join("bmw")
            .join("bimmer-json")
            .join("assets")
            .join("example");
        std::fs::create_dir_all(&ex).unwrap();
        std::fs::write(
            ex.join("sample.json"),
            r#"{"0xB8, 0x12, 0xF1, 0x3, 0x22, 0x40, 0x0, 0x3A":[{"NAME":"TI_W","BYTE":"7","DATA_TYPE":"5","FACT_A":"0.016","MEAS":"ms"}]}"#,
        )
        .unwrap();
        let ev_s = ev.to_string_lossy().to_string();
        let gl_s = tmp.join("global").to_string_lossy().to_string();
        let bmw_s = tmp.join("bmw").to_string_lossy().to_string();
        let mut parsed = test_parsed(SafetyMode::Simulation);

        parsed.args = vec!["oem-ev".into(), ev_s.clone(), "ovms".into(), "test".into()];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"mode\":\"ovms\""), "{out}");
        assert!(out.contains("\"components\":1"), "{out}");
        assert!(out.contains("\"vehicle_sources\":1"), "{out}");
        assert!(out.contains("\"poll_entries\":1"), "{out}");
        assert!(out.contains("\"pid_value\":\"0xD410\""), "{out}");
        assert!(out.contains("\"service\":\"22\""), "{out}");

        parsed.args = vec!["oem-ev".into(), ev_s.clone(), "iternio".into()];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"mode\":\"iternio\""), "{out}");
        assert!(out.contains("\"profiles\":1"), "{out}");
        assert!(out.contains("\"pids\":2"), "{out}");
        assert!(out.contains("\"path\":\"volkswagen/MEB.json\""), "{out}");
        assert!(out.contains("\"car_map\":1"), "{out}");

        parsed.args = vec![
            "oem-global".into(),
            gl_s.clone(),
            "opendbc".into(),
            "toyota".into(),
        ];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"mode\":\"opendbc\""), "{out}");
        assert!(out.contains("\"files\":3"), "{out}");
        assert!(out.contains("\"py_files\":3"), "{out}");
        assert!(out.contains("\"fingerprints\":2"), "{out}");
        assert!(out.contains("\"brand\":\"toyota\""), "{out}");
        assert!(!out.contains("\"count\":2"), "{out}");
        parsed.args = vec![
            "oem-global".into(),
            gl_s.clone(),
            "opendbc".into(),
            "0x7b0".into(),
        ];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"fingerprints\":[{\"brand\":\"toyota\""), "{out}");
        assert!(out.contains("\"address\":\"0x7b0\""), "{out}");
        assert!(out.contains("\"brands\":[]"), "{out}");
        parsed.args = vec![
            "oem-global".into(),
            gl_s.clone(),
            "opendbc".into(),
            "VIN".into(),
        ];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"name\":\"VIN\",\"value\":\"0xF190\""), "{out}");

        parsed.args = vec!["oem-bmw".into(), bmw_s.clone(), "bimmer".into(), "ti_w".into()];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"mode\":\"bimmer\""), "{out}");
        assert!(out.contains("\"files\":1"), "{out}");
        assert!(out.contains("\"requests\":1"), "{out}");
        assert!(out.contains("\"jobs\":1"), "{out}");
        assert!(out.contains("\"uds_0x22_requests\":1"), "{out}");
        assert!(out.contains("\"count\":1"), "{out}");
        assert!(out.contains("\"name\":\"TI_W\""), "{out}");

        parsed.args = vec![
            "oem-ev".into(),
            "/nonexistent-ev-sources".into(),
            "ovms".into(),
        ];
        assert!(run(&parsed).is_err());
        parsed.args = vec![
            "oem-global".into(),
            "/nonexistent-global-sources".into(),
            "opendbc".into(),
        ];
        assert!(run(&parsed).is_err());
        parsed.args = vec![
            "oem-bmw".into(),
            "/nonexistent-bmw-sources".into(),
            "bimmer".into(),
        ];
        assert!(run(&parsed).is_err());
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn oem_ford_local_sources_cli() {
        let tmp = std::env::temp_dir().join(format!(
            "openlaunch-ford-sources-cli-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&tmp);
        let root = tmp.join("ford");
        std::fs::create_dir_all(root.join("cyanlabs")).unwrap();
        let res = root
            .join("libretuner-mazda")
            .join("ui")
            .join("resources");
        std::fs::create_dir_all(res.join("definitions").join("mx5_nc")).unwrap();
        std::fs::write(
            root.join("cyanlabs").join("asbuilt_blocks.json"),
            r#"{"source":"https://cyanlabs.net/asbuilt-db/","modules":[
              {"slug":"sync-4","url":"","block_count":2,"blocks":[
                {"address":"7D0-01-01","text":"7D0-01-01 * Disabled"},
                {"address":"737-01-01","text":"737-01-01: Value"}]}]}"#,
        )
        .unwrap();
        std::fs::write(
            res.join("codes.xml"),
            r#"<codes><code code="B1200">Climate Control Pushbutton Circuit Failure</code><code code="P0BDC">Inverter Sensor</code></codes>"#,
        )
        .unwrap();
        std::fs::write(
            res.join("definitions").join("mx5_nc").join("L831ED.json"),
            r#"{"id":"L831ED","name":"L831ED","axes":{"a":1},"identifiers":[{"data":"L831ED"}],
               "tables":{"APP to Throttle Duty Desired - Max_18_1":{"name":"APP to Throttle Duty Desired - Max","category":"DBW","datatype":"float","width":18}}}"#,
        )
        .unwrap();
        let r = root.to_string_lossy().to_string();
        let mut parsed = test_parsed(SafetyMode::Simulation);

        parsed.args = vec![
            "oem-ford".into(),
            r.clone(),
            "cyanlabs".into(),
            "737".into(),
        ];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"mode\":\"cyanlabs\""), "{out}");
        assert!(out.contains("\"modules\":1"), "{out}");
        assert!(out.contains("\"blocks\":2"), "{out}");
        assert!(out.contains("\"count\":1"), "{out}");
        assert!(out.contains("737-01-01"), "{out}");
        parsed.args = vec!["oem-ford".into(), r.clone(), "cyanlabs".into()];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"count\":2"), "{out}");

        parsed.args = vec![
            "oem-ford".into(),
            r.clone(),
            "libretuner".into(),
            "B1200".into(),
        ];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"mode\":\"libretuner\""), "{out}");
        assert!(out.contains("\"codes\":2"), "{out}");
        assert!(out.contains("\"tables\":1"), "{out}");
        assert!(out.contains("\"axes\":1"), "{out}");
        assert!(
            out.contains("\"dtc_exact\":\"Climate Control Pushbutton Circuit Failure\""),
            "{out}"
        );
        assert!(!out.contains("\"count\":0"), "{out}");
        parsed.args = vec![
            "oem-ford".into(),
            r.clone(),
            "libretuner".into(),
            "throttle".into(),
        ];
        let out = run(&parsed).unwrap();
        assert!(out.contains("APP to Throttle Duty Desired - Max"), "{out}");
        assert!(out.contains("\"definition\":\"mx5_nc/L831ED.json\""), "{out}");

        parsed.args = vec![
            "oem-ford".into(),
            "/nonexistent-ford-sources".into(),
            "cyanlabs".into(),
        ];
        assert!(run(&parsed).is_err());
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn oem_ford_cli_scan_and_dtc() {
        let tmp = std::env::temp_dir().join(format!(
            "openlaunch-oem-ford-cli-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&tmp);
        let ford = tmp.join("ford");
        let auto9 = tmp.join("auto9");
        std::fs::create_dir_all(ford.join("caruspex")).unwrap();
        std::fs::create_dir_all(ford.join("dtc")).unwrap();
        std::fs::create_dir_all(ford.join("obdb").join("Ford-Focus")).unwrap();
        std::fs::create_dir_all(&auto9).unwrap();
        std::fs::write(
            ford.join("sample.dbc"),
            "BO_ 256 PCM: 8 PCM\n SG_ Rpm : 0|16@1+ (0.25,0) [0|16383.75] \"rpm\" PCM\n",
        )
        .unwrap();
        std::fs::write(ford.join("caruspex").join("ford.csv"), "# header\n").unwrap();
        std::fs::write(ford.join("dtc").join("ford.json"), "{}").unwrap();
        std::fs::write(
            ford.join("obdb").join("Ford-Focus").join("default.json"),
            r#"{"commands":[{"hdr":"7E0","cmd":{"22":"2001"},"signals":[{"id":"RPM","name":"Engine speed","fmt":{"len":16,"div":4,"unit":"rpm"}}]}]}"#,
        )
        .unwrap();
        std::fs::write(
            auto9.join("Ford.json"),
            r#"{"P0301":"Ford misfire","P0420":"Ford catalyst"}"#,
        )
        .unwrap();
        let f = ford.to_string_lossy().to_string();
        let a = auto9.to_string_lossy().to_string();

        let mut parsed = test_parsed(SafetyMode::Simulation);
        parsed.args = vec!["oem-ford".into(), f.clone()];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"command\":\"oem-ford\""), "{out}");
        assert!(out.contains("\"models_total\":22"), "{out}");
        assert!(out.contains("\"tier_a_total\":12"), "{out}");
        assert!(
            out.contains("\"dbc_files\":1,\"dbc_messages\":1,\"dbc_signals\":1,\"caruspex_files\":1,\"obdb_repos\":1,\"obdb_commands\":1,\"obdb_signals\":1,\"dtc_files\":1,\"other_files\":0"),
            "{out}"
        );

        parsed.args = vec![
            "oem-ford".into(),
            f.clone(),
            "dtc".into(),
            "p0301".into(),
            a.clone(),
        ];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"mode\":\"dtc\""), "{out}");
        assert!(out.contains("\"count\":1"), "{out}");
        assert!(out.contains("\"manufacturer\":\"Ford\""), "{out}");
        assert!(out.contains("\"description\":\"Ford misfire\""), "{out}");
        parsed.args = vec![
            "oem-ford".into(),
            f.clone(),
            "dtc".into(),
            "P9999".into(),
            a.clone(),
        ];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"count\":0"), "{out}");
        parsed.args = vec!["oem-ford".into()];
        assert!(run(&parsed).is_err());
        parsed.args = vec!["oem-ford".into(), "/nonexistent-ford-dir-xyz".into()];
        assert!(run(&parsed).is_err());
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn oem_stellantis_cli_scan_and_dtc() {
        let tmp = std::env::temp_dir().join(format!(
            "openlaunch-oem-stellantis-cli-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&tmp);
        let st = tmp.join("stellantis");
        let auto9 = tmp.join("auto9");
        std::fs::create_dir_all(st.join("caruspex")).unwrap();
        std::fs::create_dir_all(st.join("dtc")).unwrap();
        std::fs::create_dir_all(st.join("obdb").join("Fiat-500")).unwrap();
        std::fs::create_dir_all(st.join("psa-ecu").join("json")).unwrap();
        std::fs::create_dir_all(&auto9).unwrap();
        std::fs::write(
            st.join("sample.dbc"),
            "BO_ 256 ECU: 8 ECU\n SG_ Rpm : 0|16@1+ (0.25,0) [0|16383.75] \"rpm\" ECU\n",
        )
        .unwrap();
        std::fs::write(st.join("caruspex").join("fiat.csv"), "# header\n").unwrap();
        std::fs::write(st.join("dtc").join("fiat.json"), "{}").unwrap();
        std::fs::write(
            st.join("obdb").join("Fiat-500").join("default.json"),
            r#"{"commands":[{"hdr":"7E0","cmd":{"22":"2001"},"signals":[{"id":"RPM","name":"Engine speed","fmt":{"len":16,"div":4,"unit":"rpm"}}]}]}"#,
        )
        .unwrap();
        std::fs::write(
            st.join("psa-ecu").join("json").join("fixture.json"),
            r#"{"name":"CLI PSA","tx_id":"75D","rx_id":"65D","protocol":"uds","dtc_lookup":"data/dtc/a.json","key_type":"multi","keys":{"k":"D1F5"},"tabs":{"ident":"Identification"},"coding":true,"errors":false,"zones":{"1":{"id":"z","name":"Z","F1":{"name":"F1","byte":0,"mask":"01"}}}}"#,
        )
        .unwrap();
        for (mfr, text) in [
            ("Fiat", "Fiat trim"),
            ("AlfaRomeo", "Alfa trim"),
            ("Chrysler", "Chrysler trim"),
            ("GM", "GM trim"),
        ] {
            std::fs::write(
                auto9.join(format!("{mfr}.json")),
                format!(r#"{{"P1172":"{text}"}}"#),
            )
            .unwrap();
        }
        let s = st.to_string_lossy().to_string();
        let a = auto9.to_string_lossy().to_string();

        let mut parsed = test_parsed(SafetyMode::Simulation);
        parsed.args = vec!["oem-stellantis".into(), s.clone()];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"command\":\"oem-stellantis\""), "{out}");
        assert!(out.contains("\"models_total\":50"), "{out}");
        assert!(out.contains("\"tier_a_total\":30"), "{out}");
        assert!(
            out.contains("\"dbc_files\":1,\"dbc_messages\":1,\"dbc_signals\":1,\"caruspex_files\":1,\"obdb_repos\":1,\"obdb_commands\":1,\"obdb_signals\":1,\"dtc_files\":1,\"psa_ecu_files\":1,\"psa_ecu_parsed\":1,\"psa_ecu_keys\":1,\"psa_ecu_zones\":1,\"psa_ecu_fields\":1,\"other_files\":0"),
            "{out}"
        );

        parsed.args = vec![
            "oem-stellantis".into(),
            s.clone(),
            "psa-ecu".into(),
        ];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"mode\":\"psa-ecu\""), "{out}");
        assert!(out.contains("\"count\":1"), "{out}");
        assert!(out.contains("\"keys\":1"), "{out}");
        assert!(out.contains("\"zones\":1"), "{out}");
        assert!(out.contains("\"fields\":1"), "{out}");
        assert!(
            out.contains("\"protocols\":[{\"protocol\":\"uds\",\"files\":1}]"),
            "{out}"
        );
        assert!(out.contains("\"name\":\"CLI PSA\""), "{out}");
        assert!(out.contains("\"has_dtc_lookup\":true"), "{out}");

        parsed.args = vec![
            "oem-stellantis".into(),
            s.clone(),
            "dtc".into(),
            "p1172".into(),
            a.clone(),
        ];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"mode\":\"dtc\""), "{out}");
        assert!(out.contains("\"count\":4"), "{out}");
        assert!(out.contains("\"manufacturer\":\"Fiat\""), "{out}");
        assert!(out.contains("\"manufacturer\":\"AlfaRomeo\""), "{out}");
        assert!(out.contains("\"manufacturer\":\"Chrysler\""), "{out}");
        assert!(out.contains("\"manufacturer\":\"GM\""), "{out}");
        assert!(out.contains("\"description\":\"GM trim\""), "{out}");
        parsed.args = vec![
            "oem-stellantis".into(),
            s.clone(),
            "dtc".into(),
            "P9999".into(),
            a.clone(),
        ];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"count\":0"), "{out}");
        parsed.args = vec!["oem-stellantis".into()];
        assert!(run(&parsed).is_err());
        parsed.args = vec!["oem-stellantis".into(), "/nonexistent-stellantis-dir".into()];
        assert!(run(&parsed).is_err());
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn oem_gm_cli_scan_and_dtc() {
        let tmp = std::env::temp_dir().join(format!(
            "openlaunch-oem-gm-cli-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&tmp);
        let gm = tmp.join("gm");
        let auto9 = tmp.join("auto9");
        std::fs::create_dir_all(gm.join("caruspex")).unwrap();
        std::fs::create_dir_all(gm.join("dtc")).unwrap();
        std::fs::create_dir_all(gm.join("obdb").join("Opel-Corsa")).unwrap();
        std::fs::create_dir_all(&auto9).unwrap();
        std::fs::write(
            gm.join("sample.dbc"),
            "BO_ 256 ECU: 8 ECU\n SG_ Rpm : 0|16@1+ (0.25,0) [0|16383.75] \"rpm\" ECU\n",
        )
        .unwrap();
        std::fs::write(gm.join("caruspex").join("opel.csv"), "# header\n").unwrap();
        std::fs::write(gm.join("dtc").join("gm.json"), "{}").unwrap();
        std::fs::write(
            gm.join("obdb").join("Opel-Corsa").join("default.json"),
            r#"{"commands":[{"hdr":"7E0","cmd":{"22":"2001"},"signals":[{"id":"RPM","name":"Engine speed","fmt":{"len":16,"div":4,"unit":"rpm"}}]}]}"#,
        )
        .unwrap();
        std::fs::write(
            auto9.join("GM.json"),
            r#"{"P1172":"GM trim"}"#,
        )
        .unwrap();
        let g = gm.to_string_lossy().to_string();
        let a = auto9.to_string_lossy().to_string();

        let mut parsed = test_parsed(SafetyMode::Simulation);
        parsed.args = vec!["oem-gm".into(), g.clone()];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"command\":\"oem-gm\""), "{out}");
        assert!(out.contains("\"models_total\":30"), "{out}");
        assert!(out.contains("\"tier_a_total\":11"), "{out}");
        assert!(
            out.contains("\"dbc_files\":1,\"dbc_messages\":1,\"dbc_signals\":1,\"caruspex_files\":1,\"obdb_repos\":1,\"obdb_commands\":1,\"obdb_signals\":1,\"dtc_files\":1,\"other_files\":0"),
            "{out}"
        );

        parsed.args = vec![
            "oem-gm".into(),
            g.clone(),
            "dtc".into(),
            "p1172".into(),
            a.clone(),
        ];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"mode\":\"dtc\""), "{out}");
        assert!(out.contains("\"count\":1"), "{out}");
        assert!(out.contains("\"manufacturer\":\"GM\""), "{out}");
        assert!(out.contains("\"description\":\"GM trim\""), "{out}");
        parsed.args = vec![
            "oem-gm".into(),
            g.clone(),
            "dtc".into(),
            "P9999".into(),
            a.clone(),
        ];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"count\":0"), "{out}");
        parsed.args = vec!["oem-gm".into()];
        assert!(run(&parsed).is_err());
        parsed.args = vec!["oem-gm".into(), "/nonexistent-gm-dir".into()];
        assert!(run(&parsed).is_err());
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn oem_hyundai_cli_scan_and_dtc() {
        let tmp = std::env::temp_dir().join(format!(
            "openlaunch-oem-hyundai-cli-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&tmp);
        let hy = tmp.join("hyundai");
        let auto9 = tmp.join("auto9");
        std::fs::create_dir_all(hy.join("caruspex")).unwrap();
        std::fs::create_dir_all(hy.join("dtc")).unwrap();
        std::fs::create_dir_all(hy.join("obdb").join("Hyundai-i20")).unwrap();
        std::fs::create_dir_all(&auto9).unwrap();
        std::fs::write(
            hy.join("sample.dbc"),
            "BO_ 256 ECU: 8 ECU\n SG_ Rpm : 0|16@1+ (0.25,0) [0|16383.75] \"rpm\" ECU\n",
        )
        .unwrap();
        std::fs::write(hy.join("caruspex").join("hyundai.csv"), "# header\n").unwrap();
        std::fs::write(hy.join("dtc").join("hyundai.json"), "{}").unwrap();
        std::fs::write(
            hy.join("obdb").join("Hyundai-i20").join("default.json"),
            r#"{"commands":[{"hdr":"7E0","cmd":{"22":"2001"},"signals":[{"id":"RPM","name":"Engine speed","fmt":{"len":16,"div":4,"unit":"rpm"}}]}]}"#,
        )
        .unwrap();
        std::fs::write(auto9.join("GM.json"), r#"{"P0301":"GM misfire"}"#).unwrap();
        let h = hy.to_string_lossy().to_string();
        let a = auto9.to_string_lossy().to_string();

        let mut parsed = test_parsed(SafetyMode::Simulation);
        parsed.args = vec!["oem-hyundai".into(), h.clone()];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"command\":\"oem-hyundai\""), "{out}");
        assert!(out.contains("\"models_total\":37"), "{out}");
        assert!(out.contains("\"tier_a_total\":22"), "{out}");
        assert!(
            out.contains("\"dbc_files\":1,\"dbc_messages\":1,\"dbc_signals\":1,\"caruspex_files\":1,\"obdb_repos\":1,\"obdb_commands\":1,\"obdb_signals\":1,\"dtc_files\":1,\"other_files\":0"),
            "{out}"
        );

        parsed.args = vec![
            "oem-hyundai".into(),
            h.clone(),
            "dtc".into(),
            "P0301".into(),
            a.clone(),
        ];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"mode\":\"dtc\""), "{out}");
        assert!(out.contains("\"count\":0"), "{out}");
        assert!(out.contains("\"matches\":[]"), "{out}");
        parsed.args = vec!["oem-hyundai".into()];
        assert!(run(&parsed).is_err());
        parsed.args = vec!["oem-hyundai".into(), "/nonexistent-hyundai-dir".into()];
        assert!(run(&parsed).is_err());
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn oem_toyota_cli_scan_and_dtc() {
        let tmp = std::env::temp_dir().join(format!(
            "openlaunch-oem-toyota-cli-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&tmp);
        let ty = tmp.join("toyota");
        let auto9 = tmp.join("auto9");
        std::fs::create_dir_all(ty.join("caruspex")).unwrap();
        std::fs::create_dir_all(ty.join("dtc")).unwrap();
        std::fs::create_dir_all(ty.join("obdb").join("Toyota-Corolla")).unwrap();
        std::fs::create_dir_all(&auto9).unwrap();
        std::fs::write(
            ty.join("sample.dbc"),
            "BO_ 256 ECU: 8 ECU\n SG_ Rpm : 0|16@1+ (0.25,0) [0|16383.75] \"rpm\" ECU\n",
        )
        .unwrap();
        std::fs::write(ty.join("caruspex").join("toyota.csv"), "# header\n").unwrap();
        std::fs::write(ty.join("dtc").join("toyota.json"), "{}").unwrap();
        std::fs::write(
            ty.join("obdb").join("Toyota-Corolla").join("default.json"),
            r#"{"commands":[{"hdr":"7E0","cmd":{"22":"2001"},"signals":[{"id":"RPM","name":"Engine speed","fmt":{"len":16,"div":4,"unit":"rpm"}}]}]}"#,
        )
        .unwrap();
        std::fs::write(auto9.join("GM.json"), r#"{"P0301":"GM misfire"}"#).unwrap();
        let t = ty.to_string_lossy().to_string();
        let a = auto9.to_string_lossy().to_string();

        let mut parsed = test_parsed(SafetyMode::Simulation);
        parsed.args = vec!["oem-toyota".into(), t.clone()];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"command\":\"oem-toyota\""), "{out}");
        assert!(out.contains("\"models_total\":28"), "{out}");
        assert!(out.contains("\"tier_a_total\":14"), "{out}");
        assert!(
            out.contains("\"dbc_files\":1,\"dbc_messages\":1,\"dbc_signals\":1,\"caruspex_files\":1,\"obdb_repos\":1,\"obdb_commands\":1,\"obdb_signals\":1,\"dtc_files\":1,\"other_files\":0"),
            "{out}"
        );

        parsed.args = vec![
            "oem-toyota".into(),
            t.clone(),
            "dtc".into(),
            "P0301".into(),
            a.clone(),
        ];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"mode\":\"dtc\""), "{out}");
        assert!(out.contains("\"count\":0"), "{out}");
        assert!(out.contains("\"matches\":[]"), "{out}");
        parsed.args = vec!["oem-toyota".into()];
        assert!(run(&parsed).is_err());
        parsed.args = vec!["oem-toyota".into(), "/nonexistent-toyota-dir".into()];
        assert!(run(&parsed).is_err());
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn oem_mitsubishi_cli_scan_and_dtc() {
        let tmp = std::env::temp_dir().join(format!(
            "openlaunch-oem-mitsubishi-cli-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&tmp);
        let mi = tmp.join("mitsubishi");
        let auto9 = tmp.join("auto9");
        std::fs::create_dir_all(mi.join("caruspex")).unwrap();
        std::fs::create_dir_all(mi.join("dtc")).unwrap();
        std::fs::create_dir_all(mi.join("obdb").join("Mitsubishi-ASX")).unwrap();
        std::fs::create_dir_all(&auto9).unwrap();
        std::fs::write(
            mi.join("sample.dbc"),
            "BO_ 256 ECU: 8 ECU\n SG_ Rpm : 0|16@1+ (0.25,0) [0|16383.75] \"rpm\" ECU\n",
        )
        .unwrap();
        std::fs::write(mi.join("caruspex").join("mitsubishi.csv"), "# header\n").unwrap();
        std::fs::write(mi.join("dtc").join("mitsubishi.json"), "{}").unwrap();
        std::fs::write(
            mi.join("obdb").join("Mitsubishi-ASX").join("default.json"),
            r#"{"commands":[{"hdr":"7E0","cmd":{"22":"2001"},"signals":[{"id":"RPM","name":"Engine speed","fmt":{"len":16,"div":4,"unit":"rpm"}}]}]}"#,
        )
        .unwrap();
        std::fs::write(
            auto9.join("Mitsubishi.json"),
            r#"{"B1000":"Inside temp.sensor performance"}"#,
        )
        .unwrap();
        let m = mi.to_string_lossy().to_string();
        let a = auto9.to_string_lossy().to_string();

        let mut parsed = test_parsed(SafetyMode::Simulation);
        parsed.args = vec!["oem-mitsubishi".into(), m.clone()];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"command\":\"oem-mitsubishi\""), "{out}");
        assert!(out.contains("\"models_total\":18"), "{out}");
        assert!(out.contains("\"tier_a_total\":11"), "{out}");
        assert!(
            out.contains("\"dbc_files\":1,\"dbc_messages\":1,\"dbc_signals\":1,\"caruspex_files\":1,\"obdb_repos\":1,\"obdb_commands\":1,\"obdb_signals\":1,\"dtc_files\":1,\"other_files\":0"),
            "{out}"
        );

        parsed.args = vec![
            "oem-mitsubishi".into(),
            m.clone(),
            "dtc".into(),
            "b1000".into(),
            a.clone(),
        ];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"mode\":\"dtc\""), "{out}");
        assert!(out.contains("\"count\":1"), "{out}");
        assert!(out.contains("\"manufacturer\":\"Mitsubishi\""), "{out}");
        assert!(out.contains("Inside temp.sensor performance"), "{out}");
        parsed.args = vec!["oem-mitsubishi".into()];
        assert!(run(&parsed).is_err());
        parsed.args = vec!["oem-mitsubishi".into(), "/nonexistent-mitsubishi-dir".into()];
        assert!(run(&parsed).is_err());
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn oem_honda_cli_scan_and_dtc() {
        let tmp = std::env::temp_dir().join(format!(
            "openlaunch-oem-honda-cli-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&tmp);
        let ho = tmp.join("honda");
        let auto9 = tmp.join("auto9");
        std::fs::create_dir_all(ho.join("caruspex")).unwrap();
        std::fs::create_dir_all(ho.join("dtc")).unwrap();
        std::fs::create_dir_all(ho.join("obdb").join("Honda-Civic")).unwrap();
        std::fs::create_dir_all(&auto9).unwrap();
        std::fs::write(
            ho.join("sample.dbc"),
            "BO_ 256 ECU: 8 ECU\n SG_ Rpm : 0|16@1+ (0.25,0) [0|16383.75] \"rpm\" ECU\n",
        )
        .unwrap();
        std::fs::write(ho.join("caruspex").join("honda.csv"), "# header\n").unwrap();
        std::fs::write(ho.join("dtc").join("honda.json"), "{}").unwrap();
        std::fs::write(
            ho.join("obdb").join("Honda-Civic").join("default.json"),
            r#"{"commands":[{"hdr":"7E0","cmd":{"22":"2001"},"signals":[{"id":"RPM","name":"Engine speed","fmt":{"len":16,"div":4,"unit":"rpm"}}]}]}"#,
        )
        .unwrap();
        std::fs::write(
            auto9.join("Honda.json"),
            r#"{"P1253":"VTEC System Circuit Fault"}"#,
        )
        .unwrap();
        let h = ho.to_string_lossy().to_string();
        let a = auto9.to_string_lossy().to_string();

        let mut parsed = test_parsed(SafetyMode::Simulation);
        parsed.args = vec!["oem-honda".into(), h.clone()];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"command\":\"oem-honda\""), "{out}");
        assert!(out.contains("\"models_total\":26"), "{out}");
        assert!(out.contains("\"tier_a_total\":12"), "{out}");
        assert!(
            out.contains("\"dbc_files\":1,\"dbc_messages\":1,\"dbc_signals\":1,\"caruspex_files\":1,\"obdb_repos\":1,\"obdb_commands\":1,\"obdb_signals\":1,\"dtc_files\":1,\"other_files\":0"),
            "{out}"
        );

        parsed.args = vec![
            "oem-honda".into(),
            h.clone(),
            "dtc".into(),
            "P1253".into(),
            a.clone(),
        ];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"mode\":\"dtc\""), "{out}");
        assert!(out.contains("\"count\":1"), "{out}");
        assert!(out.contains("\"manufacturer\":\"Honda\""), "{out}");
        assert!(out.contains("VTEC System Circuit Fault"), "{out}");
        parsed.args = vec!["oem-honda".into()];
        assert!(run(&parsed).is_err());
        parsed.args = vec!["oem-honda".into(), "/nonexistent-honda-dir".into()];
        assert!(run(&parsed).is_err());
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn oem_bmw_cli_scan_and_dtc() {
        let tmp = std::env::temp_dir().join(format!(
            "openlaunch-oem-bmw-cli-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&tmp);
        let bm = tmp.join("bmw");
        let auto9 = tmp.join("auto9");
        std::fs::create_dir_all(bm.join("caruspex")).unwrap();
        std::fs::create_dir_all(bm.join("dtc")).unwrap();
        std::fs::create_dir_all(bm.join("obdb").join("BMW-3-Series")).unwrap();
        std::fs::create_dir_all(&auto9).unwrap();
        std::fs::write(
            bm.join("sample.dbc"),
            "BO_ 256 ECU: 8 ECU\n SG_ Rpm : 0|16@1+ (0.25,0) [0|16383.75] \"rpm\" ECU\n",
        )
        .unwrap();
        std::fs::write(bm.join("caruspex").join("bmw.csv"), "# header\n").unwrap();
        std::fs::write(bm.join("dtc").join("bmw.json"), "{}").unwrap();
        std::fs::write(
            bm.join("obdb").join("BMW-3-Series").join("default.json"),
            r#"{"commands":[{"hdr":"6F1","cmd":{"22":"2001"},"signals":[{"id":"RPM","name":"Engine speed","fmt":{"len":16,"div":4,"unit":"rpm"}}]}]}"#,
        )
        .unwrap();
        std::fs::write(
            auto9.join("BMW.json"),
            r#"{"P0301":"Cylinder 1 Misfire Detected"}"#,
        )
        .unwrap();
        let b = bm.to_string_lossy().to_string();
        let a = auto9.to_string_lossy().to_string();

        let mut parsed = test_parsed(SafetyMode::Simulation);
        parsed.args = vec!["oem-bmw".into(), b.clone()];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"command\":\"oem-bmw\""), "{out}");
        assert!(out.contains("\"models_total\":28"), "{out}");
        assert!(out.contains("\"tier_a_total\":15"), "{out}");
        assert!(
            out.contains("\"dbc_files\":1,\"dbc_messages\":1,\"dbc_signals\":1,\"caruspex_files\":1,\"obdb_repos\":1,\"obdb_commands\":1,\"obdb_signals\":1,\"dtc_files\":1,\"other_files\":0"),
            "{out}"
        );

        parsed.args = vec![
            "oem-bmw".into(),
            b.clone(),
            "dtc".into(),
            "p0301".into(),
            a.clone(),
        ];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"mode\":\"dtc\""), "{out}");
        assert!(out.contains("\"count\":1"), "{out}");
        assert!(out.contains("\"manufacturer\":\"BMW\""), "{out}");
        assert!(out.contains("Cylinder 1 Misfire Detected"), "{out}");
        parsed.args = vec!["oem-bmw".into()];
        assert!(run(&parsed).is_err());
        parsed.args = vec!["oem-bmw".into(), "/nonexistent-bmw-dir".into()];
        assert!(run(&parsed).is_err());
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn oem_ev_cli_scan_and_dtc() {
        let tmp = std::env::temp_dir().join(format!(
            "openlaunch-oem-ev-cli-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&tmp);
        let ev = tmp.join("ev");
        let auto9 = tmp.join("auto9");
        std::fs::create_dir_all(ev.join("caruspex")).unwrap();
        std::fs::create_dir_all(ev.join("dtc")).unwrap();
        std::fs::create_dir_all(ev.join("obdb").join("Nissan-Leaf")).unwrap();
        std::fs::create_dir_all(ev.join("pids")).unwrap();
        std::fs::create_dir_all(&auto9).unwrap();
        std::fs::write(
            ev.join("sample.dbc"),
            "BO_ 256 ECU: 8 ECU\n SG_ Rpm : 0|16@1+ (0.25,0) [0|16383.75] \"rpm\" ECU\n",
        )
        .unwrap();
        std::fs::write(ev.join("caruspex").join("ev.csv"), "# header\n").unwrap();
        std::fs::write(ev.join("dtc").join("ev.json"), "{}").unwrap();
        std::fs::write(
            ev.join("obdb").join("Nissan-Leaf").join("default.json"),
            r#"{"commands":[{"hdr":"7E0","cmd":{"22":"2001"},"signals":[{"id":"SOC","name":"State of Charge","fmt":{"len":8,"unit":"percent"}},{"id":"RPM","name":"Engine speed","fmt":{"len":16,"div":4,"unit":"rpm"}}]}]}"#,
        )
        .unwrap();
        std::fs::write(
            ev.join("pids").join("leaf.csv"),
            "name,pid,formula\nPackVoltage,0155,A*2\nSOC,015B,A/2\n",
        )
        .unwrap();
        std::fs::write(
            auto9.join("Nissan.json"),
            r#"{"P0300":"Random/Multiple Cylinder Misfire Detected"}"#,
        )
        .unwrap();
        let d = ev.to_string_lossy().to_string();
        let a = auto9.to_string_lossy().to_string();

        let mut parsed = test_parsed(SafetyMode::Simulation);
        parsed.args = vec!["oem-ev".into(), d.clone()];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"command\":\"oem-ev\""), "{out}");
        assert!(out.contains("\"models_total\":11"), "{out}");
        assert!(out.contains("\"tier_a_total\":5"), "{out}");
        assert!(
            out.contains("\"dbc_files\":1,\"dbc_messages\":1,\"dbc_signals\":1,\"caruspex_files\":1,\"obdb_files\":1,\"obdb_commands\":1,\"obdb_signals\":2,\"battery_signals\":1,\"pid_csv_files\":1,\"pid_csv_rows\":2,\"dtc_files\":1,\"other_files\":0"),
            "{out}"
        );

        parsed.args = vec![
            "oem-ev".into(),
            d.clone(),
            "dtc".into(),
            "P0300".into(),
            a.clone(),
        ];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"mode\":\"dtc\""), "{out}");
        assert!(out.contains("\"count\":1"), "{out}");
        assert!(out.contains("\"manufacturer\":\"Nissan\""), "{out}");
        assert!(
            out.contains("Random/Multiple Cylinder Misfire Detected"),
            "{out}"
        );
        parsed.args = vec!["oem-ev".into()];
        assert!(run(&parsed).is_err());
        parsed.args = vec!["oem-ev".into(), "/nonexistent-ev-dir".into()];
        assert!(run(&parsed).is_err());
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn oem_rising_cli_scan_and_dtc() {
        let tmp = std::env::temp_dir().join(format!(
            "openlaunch-oem-rising-cli-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&tmp);
        let ri = tmp.join("rising");
        let auto9 = tmp.join("auto9");
        std::fs::create_dir_all(ri.join("caruspex")).unwrap();
        std::fs::create_dir_all(ri.join("dtc")).unwrap();
        std::fs::create_dir_all(ri.join("obdb").join("BYD-Atto-3")).unwrap();
        std::fs::create_dir_all(&auto9).unwrap();
        std::fs::write(
            ri.join("sample.dbc"),
            "BO_ 256 ECU: 8 ECU\n SG_ Rpm : 0|16@1+ (0.25,0) [0|16383.75] \"rpm\" ECU\n",
        )
        .unwrap();
        std::fs::write(ri.join("caruspex").join("byd.csv"), "# header\n").unwrap();
        std::fs::write(ri.join("dtc").join("byd.json"), "{}").unwrap();
        std::fs::write(
            ri.join("obdb").join("BYD-Atto-3").join("default.json"),
            r#"{"commands":[{"hdr":"7E0","cmd":{"22":"2001"},"signals":[{"id":"RPM","name":"Engine speed","fmt":{"len":16,"div":4,"unit":"rpm"}}]}]}"#,
        )
        .unwrap();
        std::fs::write(auto9.join("GM.json"), r#"{"P0301":"GM misfire"}"#).unwrap();
        let r = ri.to_string_lossy().to_string();
        let a = auto9.to_string_lossy().to_string();

        let mut parsed = test_parsed(SafetyMode::Simulation);
        parsed.args = vec!["oem-rising".into(), r.clone()];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"command\":\"oem-rising\""), "{out}");
        assert!(out.contains("\"models_total\":46"), "{out}");
        assert!(out.contains("\"tier_a_total\":26"), "{out}");
        assert!(
            out.contains("\"dbc_files\":1,\"dbc_messages\":1,\"dbc_signals\":1,\"caruspex_files\":1,\"obdb_repos\":1,\"obdb_commands\":1,\"obdb_signals\":1,\"dtc_files\":1,\"other_files\":0"),
            "{out}"
        );

        parsed.args = vec![
            "oem-rising".into(),
            r.clone(),
            "dtc".into(),
            "P0301".into(),
            a.clone(),
        ];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"mode\":\"dtc\""), "{out}");
        assert!(out.contains("\"count\":0"), "{out}");
        assert!(out.contains("\"matches\":[]"), "{out}");
        parsed.args = vec!["oem-rising".into()];
        assert!(run(&parsed).is_err());
        parsed.args = vec!["oem-rising".into(), "/nonexistent-rising-dir".into()];
        assert!(run(&parsed).is_err());
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn oem_global_cli_scan_and_dtc() {
        let tmp = std::env::temp_dir().join(format!(
            "openlaunch-oem-global-cli-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&tmp);
        let gl = tmp.join("global");
        let auto9 = tmp.join("auto9");
        std::fs::create_dir_all(gl.join("caruspex")).unwrap();
        std::fs::create_dir_all(gl.join("dtc")).unwrap();
        std::fs::create_dir_all(gl.join("obdb").join("Subaru-Forester")).unwrap();
        std::fs::create_dir_all(&auto9).unwrap();
        std::fs::write(
            gl.join("sample.dbc"),
            "BO_ 256 ECU: 8 ECU\n SG_ Rpm : 0|16@1+ (0.25,0) [0|16383.75] \"rpm\" ECU\n",
        )
        .unwrap();
        std::fs::write(gl.join("caruspex").join("subaru.csv"), "# header\n").unwrap();
        std::fs::write(gl.join("dtc").join("subaru.json"), "{}").unwrap();
        std::fs::write(
            gl.join("obdb").join("Subaru-Forester").join("default.json"),
            r#"{"commands":[{"hdr":"7E0","cmd":{"22":"2001"},"signals":[{"id":"RPM","name":"Engine speed","fmt":{"len":16,"div":4,"unit":"rpm"}}]}]}"#,
        )
        .unwrap();
        std::fs::write(auto9.join("GM.json"), r#"{"P0301":"GM misfire"}"#).unwrap();
        let g = gl.to_string_lossy().to_string();
        let a = auto9.to_string_lossy().to_string();

        let mut parsed = test_parsed(SafetyMode::Simulation);
        parsed.args = vec!["oem-global".into(), g.clone()];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"command\":\"oem-global\""), "{out}");
        assert!(out.contains("\"models_total\":49"), "{out}");
        assert!(out.contains("\"tier_a_total\":37"), "{out}");
        assert!(
            out.contains("\"dbc_files\":1,\"dbc_messages\":1,\"dbc_signals\":1,\"caruspex_files\":1,\"obdb_repos\":1,\"obdb_commands\":1,\"obdb_signals\":1,\"dtc_files\":1,\"other_files\":0"),
            "{out}"
        );

        parsed.args = vec![
            "oem-global".into(),
            g.clone(),
            "dtc".into(),
            "P0301".into(),
            a.clone(),
        ];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"mode\":\"dtc\""), "{out}");
        assert!(out.contains("\"count\":0"), "{out}");
        assert!(out.contains("\"matches\":[]"), "{out}");
        parsed.args = vec!["oem-global".into()];
        assert!(run(&parsed).is_err());
        parsed.args = vec!["oem-global".into(), "/nonexistent-global-dir".into()];
        assert!(run(&parsed).is_err());
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn oem_lada_cli_scan_and_dtc() {
        let tmp = std::env::temp_dir().join(format!(
            "openlaunch-oem-lada-cli-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&tmp);
        let root = tmp.join("oem");
        let ecu_dir = root.join("ecu-json");
        let ext = tmp.join("lada");
        let auto9 = tmp.join("auto9");
        std::fs::create_dir_all(&ecu_dir).unwrap();
        std::fs::create_dir_all(ext.join("opendbc")).unwrap();
        std::fs::create_dir_all(ext.join("caruspex")).unwrap();
        std::fs::create_dir_all(ext.join("obdb").join("Lada-Vesta")).unwrap();
        std::fs::create_dir_all(ext.join("dtc")).unwrap();
        std::fs::create_dir_all(&auto9).unwrap();
        std::fs::write(
            root.join("projects.json"),
            r#"{"projects":{
              "All":{"code":"ALL","addressing":{},"snat":{},"dnat":{},"snat_ext":{},"dnat_ext":{},"DoIP":{}},
              "[XGF] - Lada Vesta":{"code":"XGF","addressing":{"02":["Injection","Engine"]},"snat":{"02":"7E0"},"dnat":{"02":"7E8"},"snat_ext":{},"dnat_ext":{},"DoIP":{}}
            }}"#,
        )
        .unwrap();
        std::fs::write(
            ecu_dir.join("XGF_EMS.json"),
            r#"{
              "endian":"Big","ecuname":"EMS_XGF",
              "obd":{"protocol":"CAN","send_id":"7E0","recv_id":"7E8","baudrate":500000},
              "autoidents":[],"devices":[],
              "requests":[
                {"name":"ReadEngineSpeed","sentbytes":"22 20 01","receivebyte_dataitems":{"EngineSpeed":{"firstbyte":4}}},
                {"name":"DpfRegeneration","sentbytes":"31 01 02 01","receivebyte_dataitems":{"RegenStatus":{"firstbyte":5}}}
              ],
              "data":{
                "EngineSpeed":{"bitscount":16,"bytescount":2,"scaled":true,"step":1,"offset":0,"divideby":4,"unit":"rpm"},
                "RegenStatus":{"bitscount":8,"bytescount":1,"lists":{"0":"idle","1":"active"}}
              }
            }"#,
        )
        .unwrap();
        std::fs::write(
            ecu_dir.join("db.json"),
            r#"{"XGF_EMS.json":{"projects":["xgf"]}}"#,
        )
        .unwrap();
        std::fs::write(
            ext.join("opendbc").join("lada.dbc"),
            "BO_ 256 ECU: 8 ECU\n SG_ Rpm : 0|16@1+ (0.25,0) [0|16383.75] \"rpm\" ECU\n",
        )
        .unwrap();
        std::fs::write(ext.join("caruspex").join("lada.csv"), "# header\n").unwrap();
        std::fs::write(
            ext.join("obdb").join("Lada-Vesta").join("default.json"),
            r#"{"commands":[{"hdr":"7E0","cmd":{"22":"2001"},"signals":[{"id":"RPM","name":"Engine speed","fmt":{"len":16,"div":4,"unit":"rpm"}}]}]}"#,
        )
        .unwrap();
        std::fs::write(ext.join("dtc").join("lada.json"), "{}").unwrap();
        std::fs::write(auto9.join("GM.json"), r#"{"P0301":"GM misfire"}"#).unwrap();
        let d = root.to_string_lossy().to_string();
        let e = ext.to_string_lossy().to_string();
        let a = auto9.to_string_lossy().to_string();

        let mut parsed = test_parsed(SafetyMode::Simulation);
        parsed.args = vec!["oem-lada".into(), d.clone()];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"command\":\"oem-lada\""), "{out}");
        assert!(out.contains("\"models_total\":19"), "{out}");
        assert!(out.contains("\"tier_a_total\":10"), "{out}");
        assert!(out.contains("\"linked_models\":1"), "{out}");
        assert!(out.contains("\"verified_models\":1"), "{out}");
        assert!(out.contains("\"model_id\":\"lada-vesta\""), "{out}");
        assert!(out.contains("\"did\":\"0x2001\""), "{out}");
        assert!(out.contains("\"routine_id\":\"0x0201\""), "{out}");

        parsed.args = vec!["oem-lada".into(), d.clone(), "XGF".into()];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"model\":{\"model_id\":\"lada-vesta\""), "{out}");
        assert!(out.contains("\"linked_files\":1"), "{out}");
        assert!(out.contains("\"ok\":true"), "{out}");

        parsed.args = vec!["oem-lada".into(), d.clone(), "lada-granta".into()];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"model_id\":\"lada-granta\""), "{out}");
        assert!(out.contains("\"ok\":false"), "{out}");
        assert!(out.contains("no linked ECU files for model"), "{out}");

        parsed.args = vec!["oem-lada".into(), d.clone(), "nope".into()];
        assert!(run(&parsed).is_err());
        parsed.args = vec!["oem-lada".into()];
        assert!(run(&parsed).is_err());

        parsed.args = vec!["oem-lada".into(), d.clone(), "all".into(), e.clone()];
        let out = run(&parsed).unwrap();
        assert!(
            out.contains("\"dbc_files\":1,\"dbc_messages\":1,\"dbc_signals\":1,\"caruspex_files\":1,\"obdb_repos\":1,\"obdb_commands\":1,\"obdb_signals\":1,\"dtc_files\":1,\"other_files\":0"),
            "{out}"
        );

        parsed.args = vec![
            "oem-lada".into(),
            d.clone(),
            "dtc".into(),
            "P0301".into(),
            a.clone(),
        ];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"mode\":\"dtc\""), "{out}");
        assert!(out.contains("\"count\":0"), "{out}");
        assert!(out.contains("\"matches\":[]"), "{out}");
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn oem_nissan_cli_scan_and_dtc() {
        let tmp = std::env::temp_dir().join(format!(
            "openlaunch-oem-nissan-cli-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&tmp);
        let root = tmp.join("oem");
        let ecu_dir = root.join("ecu-json");
        let ext = tmp.join("nissan");
        let auto9 = tmp.join("auto9");
        std::fs::create_dir_all(&ecu_dir).unwrap();
        std::fs::create_dir_all(ext.join("opendbc")).unwrap();
        std::fs::create_dir_all(ext.join("caruspex")).unwrap();
        std::fs::create_dir_all(ext.join("obdb").join("Nissan-Qashqai")).unwrap();
        std::fs::create_dir_all(ext.join("dtc")).unwrap();
        std::fs::create_dir_all(&auto9).unwrap();
        std::fs::write(
            root.join("projects.json"),
            r#"{"projects":{
              "All":{"code":"ALL","addressing":{},"snat":{},"dnat":{},"snat_ext":{},"dnat_ext":{},"DoIP":{}},
              "[X13A] - Nissan Juke":{"code":"X13A","addressing":{"02":["Injection","Engine"]},"snat":{"02":"7E0"},"dnat":{"02":"7E8"},"snat_ext":{},"dnat_ext":{},"DoIP":{}}
            }}"#,
        )
        .unwrap();
        std::fs::write(
            ecu_dir.join("X13A_EMS.json"),
            r#"{
              "endian":"Big","ecuname":"EMS_X13A",
              "obd":{"protocol":"CAN","send_id":"7E0","recv_id":"7E8","baudrate":500000},
              "autoidents":[],"devices":[],
              "requests":[
                {"name":"ReadEngineSpeed","sentbytes":"22 20 01","receivebyte_dataitems":{"EngineSpeed":{"firstbyte":4}}},
                {"name":"DpfRegeneration","sentbytes":"31 01 02 01","receivebyte_dataitems":{"RegenStatus":{"firstbyte":5}}}
              ],
              "data":{
                "EngineSpeed":{"bitscount":16,"bytescount":2,"scaled":true,"step":1,"offset":0,"divideby":4,"unit":"rpm"},
                "RegenStatus":{"bitscount":8,"bytescount":1,"lists":{"0":"idle","1":"active"}}
              }
            }"#,
        )
        .unwrap();
        std::fs::write(
            ecu_dir.join("db.json"),
            r#"{"X13A_EMS.json":{"projects":["x13a"]}}"#,
        )
        .unwrap();
        std::fs::write(
            ext.join("opendbc").join("nissan.dbc"),
            "BO_ 256 ECU: 8 ECU\n SG_ Rpm : 0|16@1+ (0.25,0) [0|16383.75] \"rpm\" ECU\n",
        )
        .unwrap();
        std::fs::write(ext.join("caruspex").join("nissan.csv"), "# header\n").unwrap();
        std::fs::write(
            ext.join("obdb").join("Nissan-Qashqai").join("default.json"),
            r#"{"commands":[{"hdr":"7E0","cmd":{"22":"2001"},"signals":[{"id":"RPM","name":"Engine speed","fmt":{"len":16,"div":4,"unit":"rpm"}}]}]}"#,
        )
        .unwrap();
        std::fs::write(ext.join("dtc").join("nissan.json"), "{}").unwrap();
        std::fs::write(
            auto9.join("Nissan.json"),
            r#"{"P0300":"Random/Multiple Cylinder Misfire Detected"}"#,
        )
        .unwrap();
        let d = root.to_string_lossy().to_string();
        let e = ext.to_string_lossy().to_string();
        let a = auto9.to_string_lossy().to_string();

        let mut parsed = test_parsed(SafetyMode::Simulation);
        parsed.args = vec!["oem-nissan".into(), d.clone()];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"command\":\"oem-nissan\""), "{out}");
        assert!(out.contains("\"models_total\":47"), "{out}");
        assert!(out.contains("\"tier_a_total\":15"), "{out}");
        assert!(out.contains("\"linked_models\":1"), "{out}");
        assert!(out.contains("\"verified_models\":1"), "{out}");
        assert!(out.contains("\"model_id\":\"nissan-juke-f15-f16\""), "{out}");
        assert!(out.contains("\"did\":\"0x2001\""), "{out}");
        assert!(out.contains("\"routine_id\":\"0x0201\""), "{out}");

        parsed.args = vec!["oem-nissan".into(), d.clone(), "X13A".into()];
        let out = run(&parsed).unwrap();
        assert!(
            out.contains("\"model\":{\"model_id\":\"nissan-juke-f15-f16\""),
            "{out}"
        );
        assert!(out.contains("\"linked_files\":1"), "{out}");
        assert!(out.contains("\"ok\":true"), "{out}");

        parsed.args = vec![
            "oem-nissan".into(),
            d.clone(),
            "nissan-leaf-ze0-ze1".into(),
        ];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"model_id\":\"nissan-leaf-ze0-ze1\""), "{out}");
        assert!(out.contains("\"ok\":false"), "{out}");
        assert!(out.contains("no linked ECU files for model"), "{out}");

        parsed.args = vec!["oem-nissan".into(), d.clone(), "nope".into()];
        assert!(run(&parsed).is_err());
        parsed.args = vec!["oem-nissan".into()];
        assert!(run(&parsed).is_err());

        parsed.args = vec![
            "oem-nissan".into(),
            d.clone(),
            "all".into(),
            e.clone(),
        ];
        let out = run(&parsed).unwrap();
        assert!(
            out.contains("\"dbc_files\":1,\"dbc_messages\":1,\"dbc_signals\":1,\"caruspex_files\":1,\"obdb_repos\":1,\"obdb_commands\":1,\"obdb_signals\":1,\"dtc_files\":1,\"other_files\":0"),
            "{out}"
        );

        parsed.args = vec![
            "oem-nissan".into(),
            d.clone(),
            "dtc".into(),
            "P0300".into(),
            a.clone(),
        ];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"mode\":\"dtc\""), "{out}");
        assert!(out.contains("\"count\":1"), "{out}");
        assert!(out.contains("\"manufacturer\":\"Nissan\""), "{out}");
        assert!(out.contains("Random/Multiple Cylinder Misfire Detected"), "{out}");
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn oem_mercedes_cli_scan_and_dtc() {
        let tmp = std::env::temp_dir().join(format!(
            "openlaunch-oem-mercedes-cli-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&tmp);
        let root = tmp.join("oem");
        let ecu_dir = root.join("ecu-json");
        let ext = tmp.join("mercedes");
        let auto9 = tmp.join("auto9");
        std::fs::create_dir_all(&ecu_dir).unwrap();
        std::fs::create_dir_all(ext.join("opendbc")).unwrap();
        std::fs::create_dir_all(ext.join("caruspex")).unwrap();
        std::fs::create_dir_all(ext.join("obdb").join("Mercedes-C")).unwrap();
        std::fs::create_dir_all(ext.join("dtc")).unwrap();
        std::fs::create_dir_all(&auto9).unwrap();
        std::fs::write(
            root.join("projects.json"),
            r#"{"projects":{
              "All":{"code":"ALL","addressing":{},"snat":{},"dnat":{},"snat_ext":{},"dnat_ext":{},"DoIP":{}},
              "[W176] - Daimler w176":{"code":"W176","addressing":{"02":["Injection","Engine management"]},"snat":{"02":"7E0"},"dnat":{"02":"7E8"},"snat_ext":{},"dnat_ext":{},"DoIP":{}}
            }}"#,
        )
        .unwrap();
        std::fs::write(
            ecu_dir.join("W176_EMS.json"),
            r#"{
              "endian":"Big","ecuname":"EMS_W176",
              "obd":{"protocol":"CAN","send_id":"7E0","recv_id":"7E8","baudrate":500000},
              "autoidents":[],"devices":[],
              "requests":[
                {"name":"ReadEngineSpeed","sentbytes":"22 20 01","receivebyte_dataitems":{"EngineSpeed":{"firstbyte":4}}},
                {"name":"DpfRegeneration","sentbytes":"31 01 02 01","receivebyte_dataitems":{"RegenStatus":{"firstbyte":5}}}
              ],
              "data":{
                "EngineSpeed":{"bitscount":16,"bytescount":2,"scaled":true,"step":1,"offset":0,"divideby":4,"unit":"rpm"},
                "RegenStatus":{"bitscount":8,"bytescount":1,"lists":{"0":"idle","1":"active"}}
              }
            }"#,
        )
        .unwrap();
        std::fs::write(
            ecu_dir.join("db.json"),
            r#"{"W176_EMS.json":{"projects":["w176"]}}"#,
        )
        .unwrap();
        std::fs::write(
            ext.join("opendbc").join("mercedes.dbc"),
            "BO_ 256 ECU: 8 ECU\n SG_ Rpm : 0|16@1+ (0.25,0) [0|16383.75] \"rpm\" ECU\n",
        )
        .unwrap();
        std::fs::write(ext.join("caruspex").join("mercedes.csv"), "# header\n").unwrap();
        std::fs::write(
            ext.join("obdb").join("Mercedes-C").join("default.json"),
            r#"{"commands":[{"hdr":"7E0","cmd":{"22":"2001"},"signals":[{"id":"RPM","name":"Engine speed","fmt":{"len":16,"div":4,"unit":"rpm"}}]}]}"#,
        )
        .unwrap();
        std::fs::write(ext.join("dtc").join("mercedes.json"), "{}").unwrap();
        std::fs::write(auto9.join("GM.json"), r#"{"P0301":"GM misfire"}"#).unwrap();
        let d = root.to_string_lossy().to_string();
        let e = ext.to_string_lossy().to_string();
        let a = auto9.to_string_lossy().to_string();

        let mut parsed = test_parsed(SafetyMode::Simulation);
        parsed.args = vec!["oem-mercedes".into(), d.clone()];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"command\":\"oem-mercedes\""), "{out}");
        assert!(out.contains("\"models_total\":22"), "{out}");
        assert!(out.contains("\"tier_a_total\":11"), "{out}");
        assert!(out.contains("\"linked_models\":1"), "{out}");
        assert!(out.contains("\"verified_models\":1"), "{out}");
        assert!(out.contains("\"model_id\":\"mercedes-benz-a-class\""), "{out}");
        assert!(out.contains("\"did\":\"0x2001\""), "{out}");
        assert!(out.contains("\"routine_id\":\"0x0201\""), "{out}");

        parsed.args = vec!["oem-mercedes".into(), d.clone(), "W176".into()];
        let out = run(&parsed).unwrap();
        assert!(
            out.contains("\"model\":{\"model_id\":\"mercedes-benz-a-class\""),
            "{out}"
        );
        assert!(out.contains("\"linked_files\":1"), "{out}");
        assert!(out.contains("\"ok\":true"), "{out}");

        parsed.args = vec![
            "oem-mercedes".into(),
            d.clone(),
            "mercedes-benz-b-class".into(),
        ];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"model_id\":\"mercedes-benz-b-class\""), "{out}");
        assert!(out.contains("\"ok\":false"), "{out}");
        assert!(out.contains("no linked ECU files for model"), "{out}");

        parsed.args = vec!["oem-mercedes".into(), d.clone(), "nope".into()];
        assert!(run(&parsed).is_err());
        parsed.args = vec!["oem-mercedes".into()];
        assert!(run(&parsed).is_err());

        parsed.args = vec![
            "oem-mercedes".into(),
            d.clone(),
            "all".into(),
            e.clone(),
        ];
        let out = run(&parsed).unwrap();
        assert!(
            out.contains("\"dbc_files\":1,\"dbc_messages\":1,\"dbc_signals\":1,\"caruspex_files\":1,\"obdb_repos\":1,\"obdb_commands\":1,\"obdb_signals\":1,\"dtc_files\":1,\"other_files\":0"),
            "{out}"
        );

        parsed.args = vec![
            "oem-mercedes".into(),
            d.clone(),
            "dtc".into(),
            "P0301".into(),
            a.clone(),
        ];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"mode\":\"dtc\""), "{out}");
        assert!(out.contains("\"count\":0"), "{out}");
        assert!(out.contains("\"matches\":[]"), "{out}");
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn oem_local_dtc_merge_cli() {
        let tmp = std::env::temp_dir().join(format!(
            "openlaunch-local-dtc-cli-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&tmp);
        let auto9 = tmp.join("data").join("automotive9");
        let toyota_dtc = tmp.join("data").join("toyota").join("dtc");
        let bmw_dtc = tmp.join("data").join("bmw").join("dtc");
        let stellantis_dtc = tmp.join("data").join("stellantis").join("dtc");
        std::fs::create_dir_all(&auto9).unwrap();
        std::fs::create_dir_all(&toyota_dtc).unwrap();
        std::fs::create_dir_all(&bmw_dtc).unwrap();
        std::fs::create_dir_all(&stellantis_dtc).unwrap();
        std::fs::write(auto9.join("BMW.json"), r#"{"P0301":"BMW official"}"#).unwrap();
        std::fs::write(toyota_dtc.join("local.json"), r#"{"P1100":"Local Toyota BARO"}"#).unwrap();
        std::fs::write(
            bmw_dtc.join("local.json"),
            r#"{"P0301":"Local BMW shadowed","B0002":"Local BMW rear"}"#,
        )
        .unwrap();
        std::fs::write(
            stellantis_dtc.join("pypsa.json"),
            r#"[{"dtc":"B1000","l_dsc":"Local PSA parking ECU"}]"#,
        )
        .unwrap();
        let a = auto9.to_string_lossy().to_string();
        let t = tmp.join("data").join("toyota").to_string_lossy().to_string();
        let b = tmp.join("data").join("bmw").to_string_lossy().to_string();
        let s = tmp.join("data").join("stellantis").to_string_lossy().to_string();

        let mut parsed = test_parsed(SafetyMode::Simulation);
        parsed.args = vec![
            "oem-toyota".into(),
            t.clone(),
            "dtc".into(),
            "P1100".into(),
            a.clone(),
        ];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"count\":1"), "{out}");
        assert!(out.contains("\"manufacturer\":\"Toyota\""), "{out}");
        assert!(out.contains("Local Toyota BARO"), "{out}");

        parsed.args = vec![
            "oem-bmw".into(),
            b.clone(),
            "dtc".into(),
            "P0301".into(),
            a.clone(),
        ];
        let out = run(&parsed).unwrap();
        assert!(out.contains("BMW official"), "{out}");
        assert!(!out.contains("Local BMW shadowed"), "{out}");
        parsed.args = vec![
            "oem-bmw".into(),
            b.clone(),
            "dtc".into(),
            "B0002".into(),
            a.clone(),
        ];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"count\":1"), "{out}");
        assert!(out.contains("Local BMW rear"), "{out}");

        parsed.args = vec![
            "oem-stellantis".into(),
            s.clone(),
            "dtc".into(),
            "B1000".into(),
            a.clone(),
        ];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"count\":1"), "{out}");
        assert!(out.contains("\"manufacturer\":\"Fiat\""), "{out}");
        assert!(out.contains("Local PSA parking ECU"), "{out}");
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn pid_csv_cli_scan_filter_and_eval() {
        let tmp = std::env::temp_dir().join(format!(
            "openlaunch-pid-csv-cli-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(tmp.join("tree")).unwrap();
        let file = tmp.join("pids.csv");
        std::fs::write(
            &file,
            "Name,ShortName,ModeAndPID,Equation,Min Value,Max Value,Units,Header\n\
Bat Voltage,vlt,01B7,(A)*(20)/(255),0,20,V,84D5F1\n\
Battery Block 1,R01,01CA,INT16(A:B)/100,0,200,mV,84D5F1\n",
        )
        .unwrap();
        std::fs::write(
            tmp.join("tree").join("a.csv"),
            "Name,ShortName,ModeAndPID,Equation,Min Value,Max Value,Units,Header\nPID A,A,2101,(A),0,255,raw,7E0\n",
        )
        .unwrap();
        std::fs::write(
            tmp.join("tree").join("bad.csv"),
            "Name,ShortName,ModeAndPID,Equation\n\"bad\n",
        )
        .unwrap();
        let f = file.to_string_lossy().to_string();
        let d = tmp.join("tree").to_string_lossy().to_string();

        let mut parsed = test_parsed(SafetyMode::Simulation);
        parsed.args = vec!["pid-csv".into(), f.clone()];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"command\":\"pid-csv\""), "{out}");
        assert!(out.contains("\"files\":1"), "{out}");
        assert!(out.contains("\"total_pids\":2"), "{out}");
        assert!(out.contains("\"matched\":2"), "{out}");
        assert!(out.contains("\"name\":\"Bat Voltage\""), "{out}");
        assert!(out.contains("\"eval_ok\":true"), "{out}");
        assert!(out.contains("\"eval_ok\":false"), "{out}");

        parsed.args = vec!["pid-csv".into(), f.clone(), "vlt".into()];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"matched\":1"), "{out}");
        assert!(out.contains("\"short_name\":\"vlt\""), "{out}");

        parsed.args = vec![
            "pid-csv".into(),
            f.clone(),
            "eval".into(),
            "vlt".into(),
            "FF".into(),
        ];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"mode\":\"eval\""), "{out}");
        assert!(out.contains("\"value\":20"), "{out}");
        parsed.args = vec![
            "pid-csv".into(),
            f.clone(),
            "eval".into(),
            "R01".into(),
            "01".into(),
        ];
        assert!(run(&parsed).is_err());
        parsed.args = vec![
            "pid-csv".into(),
            f.clone(),
            "eval".into(),
            "nope".into(),
            "01".into(),
        ];
        assert!(run(&parsed).is_err());
        parsed.args = vec![
            "pid-csv".into(),
            f.clone(),
            "eval".into(),
            "vlt".into(),
            "0102030405".into(),
        ];
        assert!(run(&parsed).is_err());

        parsed.args = vec!["pid-csv".into(), d.clone()];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"files\":1"), "{out}");
        assert!(out.contains("\"skipped_files\":1"), "{out}");
        assert!(out.contains("\"total_pids\":1"), "{out}");
        assert!(out.contains("\"file\":\"a.csv\""), "{out}");

        parsed.args = vec!["pid-csv".into()];
        assert!(run(&parsed).is_err());
        parsed.args = vec!["pid-csv".into(), "/no-such-pid-csv-path".into()];
        assert!(run(&parsed).is_err());
        assert!(MCP_READ_ONLY_COMMANDS.contains(&"pid-csv"));
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn oem_stellantis_pacifica_ecmp_cli() {
        let tmp = std::env::temp_dir().join(format!(
            "openlaunch-stellantis-local-cli-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&tmp);
        let pdir = tmp.join("stellantis").join("fca-ecu").join("pacifica-obd");
        let edir = tmp.join("stellantis").join("ev-ecu").join("esco-ev-obd");
        std::fs::create_dir_all(&pdir).unwrap();
        std::fs::create_dir_all(&edir).unwrap();
        std::fs::write(
            pdir.join("pacifica.json"),
            r#"{"schema":"pacifica-obd.dataset/1","platform":"RU",
              "modules":[{"name":"SGW","ecu":"SGW_PN","years":"2018-2027","request":"0x47E","response":"0x47F"}],
              "dids":{"SGW_PN":[{"kind":"pid","name":"Vehicle Speed","unit":"km/h"},{"kind":"routine","name":"Pump","unit":null}]},
              "adaptations":{"BODY":[{"name":"Model Year"}]},
              "dtc_text":{"0001":"Fuel Quantity Control Circuit/Open"},
              "seed_key":{"note":"PowerNet"}}"#,
        )
        .unwrap();
        std::fs::write(
            edir.join("stellantis-ecmp.json"),
            r#"{"schema":2,"live":{"soc":{"ecu":"bms","did":"0xD410"}},
              "ecus":[{"id":"bms","name":{"en":"Battery management"},"request":"0x6B4","response":"0x694",
                       "dids":[{"did":"0xD410","name":{"en":"State of charge"},"unit":"%","expression":"x"}]}],
              "blocks":[{"id":"known"}]}"#,
        )
        .unwrap();
        let root = tmp.join("stellantis").to_string_lossy().to_string();
        let mut parsed = test_parsed(SafetyMode::Simulation);
        parsed.args = vec!["oem-stellantis".into(), root.clone(), "pacifica".into()];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"mode\":\"pacifica\""), "{out}");
        assert!(out.contains("\"modules\":1"), "{out}");
        assert!(out.contains("\"did_groups\":1"), "{out}");
        assert!(out.contains("\"dtc_text\":1"), "{out}");
        assert!(out.contains("\"name\":\"SGW\""), "{out}");
        assert!(out.contains("\"name\":\"Vehicle Speed\""), "{out}");

        parsed.args = vec![
            "oem-stellantis".into(),
            root.clone(),
            "pacifica".into(),
            "speed".into(),
        ];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"count\":1"), "{out}");
        assert!(out.contains("Vehicle Speed"), "{out}");
        assert!(!out.contains("Recirculation"), "{out}");

        parsed.args = vec!["oem-stellantis".into(), root.clone(), "ecmp".into()];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"mode\":\"ecmp\""), "{out}");
        assert!(out.contains("\"ecus\":1"), "{out}");
        assert!(out.contains("\"dids\":1"), "{out}");
        assert!(out.contains("\"live\":1"), "{out}");
        assert!(out.contains("\"did\":\"0xD410\""), "{out}");
        assert!(out.contains("\"name\":\"Battery management\""), "{out}");

        parsed.args = vec!["oem-stellantis".into(), root.clone(), "ecmp".into(), "d410".into()];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"expression\":\"x\""), "{out}");

        let empty = tmp.join("empty");
        std::fs::create_dir_all(&empty).unwrap();
        parsed.args = vec![
            "oem-stellantis".into(),
            empty.to_string_lossy().to_string(),
            "pacifica".into(),
        ];
        assert!(run(&parsed).is_err());
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn oem_ev_local_modes_cli() {
        let tmp = std::env::temp_dir().join(format!(
            "openlaunch-ev-local-cli-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&tmp);
        let ev = tmp.join("ev");
        std::fs::create_dir_all(ev.join("nexon").join("data")).unwrap();
        std::fs::create_dir_all(ev.join("zoeweb").join("assets").join("ZOE")).unwrap();
        let canze = tmp.join("canze");
        std::fs::create_dir_all(canze.join("ZOE")).unwrap();
        std::fs::write(
            ev.join("nexon").join("data").join("TDS20_BMS_Unified_PIDs.json"),
            r#"[{"ParameterID":1,"ServiceId":"0x22","DidHex":"0x3402","ParameterName":"SOC","ValueParameters":[{"ParameterName":"SOC"}],"ByteParameters":[]}]"#,
        )
        .unwrap();
        std::fs::write(
            ev.join("zoeweb").join("assets").join("ZOE").join("EVC_Dtcs.csv"),
            "# comment\n0022,Mastervac\n0023,Pump\n",
        )
        .unwrap();
        std::fs::write(
            ev.join("zoeweb").join("assets").join("ZOE").join("EVC_Fields.csv"),
            ",7EC,0,0,1,0,0,,1081,5081,ff,A\n,7EC,0,0,1,0,0,,1085,5085,ff,B\n",
        )
        .unwrap();
        std::fs::write(canze.join("ZOE").join("_Ecus.csv"), "EVC,946\n").unwrap();
        std::fs::write(
            canze.join("ZOE").join("_Fields.csv"),
            ",130,44,55,-3,4094,0,Nm,,,ff,FieldA\n,186,16,27,0.5,800,1,Nm,,,ff,FieldB\n",
        )
        .unwrap();
        std::fs::write(
            canze.join("ZOE").join("_Dtcs.csv"),
            "0022,Mastervac\n0023,Pump\n",
        )
        .unwrap();
        std::fs::write(canze.join("ZOE").join("_Frames.csv"), "7e4,1000\n").unwrap();
        let ev_s = ev.to_string_lossy().to_string();
        let cz_s = canze.to_string_lossy().to_string();
        let mut parsed = test_parsed(SafetyMode::Simulation);

        parsed.args = vec!["oem-ev".into(), ev_s.clone(), "nexon".into()];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"mode\":\"nexon\""), "{out}");
        assert!(out.contains("\"total_ecus\":1"), "{out}");
        assert!(out.contains("\"ecu\":\"BMS\""), "{out}");
        assert!(out.contains("\"dids\":[\"0x3402\"]"), "{out}");
        parsed.args = vec!["oem-ev".into(), ev_s.clone(), "nexon".into(), "3402".into()];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"ecus\":1"), "{out}");
        assert!(out.contains("\"matched_dids\":1"), "{out}");
        parsed.args = vec!["oem-ev".into(), ev_s.clone(), "nexon".into(), "9999".into()];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"ecus\":0"), "{out}");

        parsed.args = vec!["oem-ev".into(), ev_s.clone(), "zoeweb".into()];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"mode\":\"zoeweb\""), "{out}");
        assert!(out.contains("\"total_dtcs\":2"), "{out}");
        assert!(out.contains("\"vehicle\":\"ZOE\""), "{out}");

        parsed.args = vec!["oem-ev".into(), ev_s.clone(), "canze".into(), cz_s.clone()];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"mode\":\"canze\""), "{out}");
        assert!(out.contains("\"total_ecus\":1"), "{out}");
        assert!(out.contains("\"total_fields\":2"), "{out}");
        assert!(out.contains("\"total_dtcs\":2"), "{out}");

        let empty = tmp.join("empty");
        std::fs::create_dir_all(&empty).unwrap();
        parsed.args = vec![
            "oem-ev".into(),
            empty.to_string_lossy().to_string(),
            "nexon".into(),
        ];
        assert!(run(&parsed).is_err());
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn wp12_cli_modes() {
        let mut parsed = test_parsed(SafetyMode::Simulation);

        parsed.args = vec!["ports".into()];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"command\":\"ports\""), "{out}");
        assert!(out.contains("\"vehicle_verified\":false"), "{out}");

        parsed.args = vec!["doctor".into(), "renault".into()];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"command\":\"doctor\""), "{out}");
        assert!(out.contains("\"cable_guide\":"), "{out}");
        assert!(out.contains("\"vehicle_verified\":false"), "{out}");

        let mut db_path: Option<String> = None;
        for base in ["data", "../../data"] {
            let p = std::path::Path::new(base).join("openlaunch_unified.sqlite");
            if p.is_file() {
                db_path = Some(p.to_string_lossy().to_string());
                break;
            }
        }
        if let Some(db) = db_path.clone() {
            parsed.unified_db = Some(db.clone());
            parsed.args = vec!["unified".into(), db.clone(), "stats".into()];
            let out = run(&parsed).unwrap();
            assert!(out.contains("\"command\":\"unified\""), "{out}");
            let stats_json = json::parse(&out).expect("unified stats JSON");
            assert!(
                stats_json
                    .get("result")
                    .and_then(|v| v.get("total_rows"))
                    .and_then(Json::as_f64)
                    .is_some_and(|n| n >= 203_163.0),
                "{out}"
            );
            assert!(out.contains("\"all_vehicle_verified_false\":true"), "{out}");

            parsed.args = vec![
                "unified".into(),
                db.clone(),
                "search".into(),
                "P0100".into(),
                "2".into(),
            ];
            let out = run(&parsed).unwrap();
            assert!(out.contains("\"action\":\"search\""), "{out}");
            assert!(out.contains("\"P0100\""), "{out}");
            assert!(out.contains("\"vehicle_verified\":false"), "{out}");

            parsed.args = vec![
                "unified".into(),
                db.clone(),
                "dtc".into(),
                "P0100".into(),
                "fiat".into(),
            ];
            let out = run(&parsed).unwrap();
            assert!(out.contains("\"action\":\"dtc\""), "{out}");
            assert!(out.contains("\"brand\":\"fiat\""), "{out}");

            parsed.args = vec!["unified".into(), db.clone(), "proxi".into(), "157".into()];
            let out = run(&parsed).unwrap();
            assert!(out.contains("BYTE_157"), "{out}");
            assert!(out.contains("\"byte_index\":157"), "{out}");

            parsed.args = vec!["unified".into(), db.clone(), "routines".into(), "fiat".into()];
            let out = run(&parsed).unwrap();
            assert!(out.contains("FIAT_EDC16C39_SERVICE_COMMANDS"), "{out}");

            parsed.args = vec!["unified".into(), db.clone(), "seedkey".into(), "UnlockECU".into()];
            let out = run(&parsed).unwrap();
            assert!(out.contains("\"action\":\"seedkey\""), "{out}");

            parsed.args = vec![
                "unified".into(),
                db.clone(),
                "wmi".into(),
                "WBA8A9108K1234567".into(),
            ];
            let out = run(&parsed).unwrap();
            assert!(out.contains("\"found\":true"), "{out}");
            assert!(out.contains("BMW"), "{out}");

            parsed.args = vec![
                "search".into(),
                "P0100".into(),
                "--brand".into(),
                "bmw".into(),
                "--kind".into(),
                "dtc".into(),
                "--limit".into(),
                "2".into(),
            ];
            let out = run(&parsed).unwrap();
            assert!(out.contains("\"command\":\"search\""), "{out}");
            assert!(out.contains("\"stale_data_warning\":"), "{out}");
            assert!(out.contains("\"brand\":\"bmw\""), "{out}");
            assert!(out.contains("\"results\":"), "{out}");

            parsed.args = vec!["data-status".into()];
            let out = run(&parsed).unwrap();
            assert!(out.contains("\"command\":\"data-status\""), "{out}");
            assert!(out.contains("\"unlinked_data\":0"), "{out}");
            assert!(out.contains("\"checked_in_us\":"), "{out}");
            assert!(MCP_READ_ONLY_COMMANDS.contains(&"search"), "MCP whitelist search");
            assert!(
                MCP_READ_ONLY_COMMANDS.contains(&"data-status"),
                "MCP whitelist data-status"
            );

            parsed.args = vec!["dtc-code".into(), "P0100".into()];
            let out = run(&parsed).unwrap();
            assert!(out.contains("\"unified\":{\"best\":"), "{out}");
            assert!(out.contains("\"vehicle_verified\":false"), "{out}");

            parsed.args = vec!["health".into(), "renault".into()];
            let out = run(&parsed).unwrap();
            assert!(out.contains("\"unified\":{\"brand\":\"renault\""), "{out}");
            assert!(out.contains("\"vehicle_verified\":false"), "{out}");

            parsed.web_token = Some("test-token".into());
            let req = "GET /api/unified/search?q=P0100&limit=2 HTTP/1.1\r\nHost: 127.0.0.1:8080\r\nX-OpenLaunch-Token: test-token\r\n\r\n";
            let (status, body) = handle_http_request(req.as_bytes(), &parsed);
            assert_eq!(status, 200, "{body}");
            assert!(body.contains("\"ok\":true"), "{body}");
            assert!(body.contains("\"P0100\""), "{body}");
            assert!(body.contains("\"vehicle_verified\":false"), "{body}");

            let (status, body) = handle_http_request(
                b"GET /api/unified/search HTTP/1.1\r\nHost: 127.0.0.1:8080\r\nX-OpenLaunch-Token: test-token\r\n\r\n",
                &parsed,
            );
            assert_eq!(status, 400, "{body}");

            let mcp_body = r#"{"jsonrpc":"2.0","id":7,"method":"tools/call","params":{"name":"unified_search","arguments":{"query":"P0100","limit":2}}}"#;
            let req = format!(
                "POST /mcp HTTP/1.1\r\nHost: x\r\nContent-Length: {}\r\n\r\n{}",
                mcp_body.len(),
                mcp_body
            );
            let (status, body) = handle_http_request(req.as_bytes(), &parsed);
            assert_eq!(status, 200, "{body}");
            assert!(body.contains("P0100"), "{body}");
            assert!(body.contains("\"isError\":false"), "{body}");
        }

        parsed.unified_db = Some("/nonexistent-wp12-unified.sqlite".into());
        parsed.args = vec![
            "unified".into(),
            "/nonexistent-wp12-unified.sqlite".into(),
            "stats".into(),
        ];
        assert!(run(&parsed).is_err());
        parsed.unified_db = None;

        // Mandatory read-before-write backup + rollback and real-mode gates.
        let backup_dir = std::env::temp_dir().join(format!(
            "openlaunch-wp12-backups-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&backup_dir);
        parsed.backup_dir = backup_dir.to_string_lossy().to_string();
        let new_hex = "00112233445566778899AABBCCDDEEFF";
        parsed.args = vec![
            "write-did".into(),
            "renault".into(),
            "0".into(),
            "F199".into(),
            new_hex.into(),
        ];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"readback\":\"00112233445566778899AABBCCDDEEFF\""), "{out}");
        assert!(out.contains("\"vehicle_verified\":false"), "{out}");
        assert!(out.contains("\"backup\":"), "{out}");
        let entries: Vec<_> = std::fs::read_dir(&backup_dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .map(|e| e.path())
            .filter(|p| p.extension().and_then(|s| s.to_str()) == Some("json"))
            .collect();
        assert_eq!(entries.len(), 1, "{entries:?}");
        let backup_file = entries[0].clone();

        parsed.args = vec!["rollback".into(), backup_file.to_string_lossy().to_string()];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"command\":\"rollback\""), "{out}");
        assert!(out.contains("\"restored\":"), "{out}");
        assert!(out.contains("\"vehicle_verified\":false"), "{out}");

        parsed.mode = SafetyMode::RealReadOnly;
        parsed.args = vec![
            "write-did".into(),
            "renault".into(),
            "0".into(),
            "F199".into(),
            new_hex.into(),
        ];
        assert!(matches!(run(&parsed), Err(Error::Blocked(_))));
        parsed.args = vec!["rollback".into(), backup_file.to_string_lossy().to_string()];
        assert!(matches!(run(&parsed), Err(Error::Blocked(_))));
        assert_eq!(
            std::fs::read_dir(&backup_dir)
                .unwrap()
                .filter_map(|e| e.ok())
                .filter(|e| e.path().extension().and_then(|s| s.to_str()) == Some("json"))
                .count(),
            1,
            "RealReadOnly must not create a new backup"
        );
        let _ = std::fs::remove_dir_all(&backup_dir);
    }

    #[test]
    fn web_loopback_server_answers() {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let base = test_parsed(SafetyMode::Simulation);
        std::thread::spawn(move || serve_listener(listener, &base));
        let mut stream = std::net::TcpStream::connect(addr).unwrap();
        stream
            .write_all(b"POST /api/run HTTP/1.1\r\nHost: x\r\nContent-Length: 19\r\n\r\n{\"args\":[\"brands\"]}")
            .unwrap();
        let mut resp = String::new();
        stream.read_to_string(&mut resp).unwrap();
        assert!(resp.contains("200"), "{resp}");
        assert!(resp.contains("renault"), "{resp}");
        assert!(resp.contains("application/json"), "{resp}");
    }
    fn unique_tmp_dir(label: &str) -> std::path::PathBuf {
        use std::sync::atomic::{AtomicU64, Ordering};
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let dir = std::env::temp_dir().join(format!(
            "openlaunch-cli-{label}-{}-{}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn real_clear_dtc_backs_up_before_clearing_and_real_readonly_blocks() {
        let cases: &[(&[&str], &str)] = &[
            (&["clear-dtc", "renault", "0"], "uds"),
            (&["obd-clear-dtc", "renault"], "obd"),
            (&["kwp-clear", "renault"], "kwp2000"),
            (&["kwp1281-clear", "vag"], "kwp1281"),
        ];
        for (args, protocol) in cases {
            let backup_dir = unique_tmp_dir(&format!("clear-{protocol}"));
            let mut parsed = test_parsed(SafetyMode::RealClearDtc);
            parsed.backup_dir = backup_dir.to_string_lossy().to_string();
            parsed.args = args.iter().map(|s| s.to_string()).collect();
            let out = run(&parsed).unwrap_or_else(|e| panic!("{args:?} failed: {e}"));
            let parsed_out = json::parse(&out).expect("clear output json");
            assert_eq!(
                parsed_out.get("cleared"),
                Some(&Json::Bool(true)),
                "{out}"
            );
            let backup_path = parsed_out
                .get("backup")
                .and_then(Json::as_str)
                .unwrap_or_else(|| panic!("{args:?} missing backup path: {out}"));
            assert!(backup_path.ends_with(".json"), "{backup_path}");
            let backed_up = parsed_out
                .get("dtcs_backed_up")
                .and_then(Json::as_u32)
                .unwrap_or(0);
            assert!(backed_up >= 1, "{args:?} backed_up={backed_up}: {out}");
            let text = std::fs::read_to_string(backup_path).expect("backup file exists");
            assert!(text.contains("\"source\":\"read-before-clear\""), "{text}");
            assert!(text.contains("\"vehicle_verified\":false"), "{text}");
            assert!(text.contains(&format!("\"protocol\":\"{protocol}\"")), "{text}");
            let record = openlaunch_core::clear_backup::DtcClearBackup::from_file(
                std::path::Path::new(backup_path),
            )
            .expect("valid checksummed backup");
            assert_eq!(record.dtcs.len() as u32, backed_up);
            assert_eq!(record.protocol, *protocol);

            // Same command in RealReadOnly must be blocked before any frame
            // or backup file.
            let before = std::fs::read_dir(&backup_dir)
                .map(|rd| rd.filter_map(|e| e.ok()).count())
                .unwrap_or(0);
            parsed.mode = SafetyMode::RealReadOnly;
            let err = run(&parsed).unwrap_err();
            assert!(matches!(err, Error::Blocked(_)), "{args:?}: {err:?}");
            let after = std::fs::read_dir(&backup_dir)
                .map(|rd| rd.filter_map(|e| e.ok()).count())
                .unwrap_or(0);
            assert_eq!(before, after, "{args:?}: RealReadOnly created a backup");
            let _ = std::fs::remove_dir_all(&backup_dir);
        }
    }

    #[test]
    fn real_write_preflight_blocks_simulator_before_backup() {
        let backup_dir = unique_tmp_dir("realwrite-block");
        let mut parsed = test_parsed(SafetyMode::RealWrite);
        parsed.backup_dir = backup_dir.to_string_lossy().to_string();
        parsed.args = vec![
            "write-did".into(),
            "renault".into(),
            "0".into(),
            "F199".into(),
            "00112233445566778899AABBCCDDEEFF".into(),
        ];
        let err = run(&parsed).unwrap_err();
        assert!(
            matches!(err, Error::Blocked(ref m) if m.contains("engine speed") || m.contains("preflight")),
            "{err:?}"
        );
        assert!(
            !backup_dir.exists()
                || std::fs::read_dir(&backup_dir)
                    .map(|rd| rd.filter_map(|e| e.ok()).next().is_none())
                    .unwrap_or(true),
            "preflight failure must not create a backup"
        );

        // RealWrite still includes DTC clearing with a pre-clear backup.
        parsed.args = vec!["clear-dtc".into(), "renault".into(), "0".into()];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"cleared\":true"), "{out}");
        assert!(out.contains("\"backup\":"), "{out}");
        assert!(out.contains("\"dtcs_backed_up\":"), "{out}");
        let _ = std::fs::remove_dir_all(&backup_dir);
    }

    #[test]
    fn real_write_blocks_imported_execution_paths() {
        for args in [
            vec!["run-file", "dummy.json", "renault", "0", "req"],
            vec!["function-file", "dummy.json", "renault", "0", "req"],
            vec!["run-odx", "dummy.odx-d", "renault", "0", "svc"],
        ] {
            let mut parsed = test_parsed(SafetyMode::RealWrite);
            parsed.args = args.iter().map(|s| s.to_string()).collect();
            let err = run(&parsed).unwrap_err();
            assert!(
                matches!(err, Error::Blocked(ref m) if m.contains("RealWrite") && m.contains("write-did")),
                "{args:?}: {err:?}"
            );
        }
        let mut parsed = test_parsed(SafetyMode::RealWrite);
        parsed.ecu_file = Some("dummy.xml".into());
        parsed.args = vec!["function".into(), "renault".into(), "custom_service".into()];
        let err = run(&parsed).unwrap_err();
        assert!(
            matches!(err, Error::Blocked(ref m) if m.contains("RealWrite") && m.contains("write-did")),
            "{err:?}"
        );
    }

    #[test]
    fn auto_command_detects_sim_vehicle_and_web_mcp_expose_it() {
        let mut parsed = test_parsed(SafetyMode::RealReadOnly);
        parsed.args = vec!["auto".into()];
        let out = run(&parsed).unwrap();
        let value = json::parse(&out).expect("auto json");
        assert_eq!(value.get("command").and_then(Json::as_str), Some("auto"));
        assert_eq!(
            value.get("vin").and_then(Json::as_str),
            Some("VF112345678901234")
        );
        assert_eq!(value.get("brand").and_then(Json::as_str), Some("renault"));
        assert_eq!(
            value.get("phase").and_then(Json::as_str),
            Some("11bit_500k")
        );
        assert_eq!(
            value.get("vehicle_verified"),
            Some(&Json::Bool(false))
        );
        assert_eq!(
            value.get("brand_source").and_then(Json::as_str),
            Some("builtin_wmi")
        );
        let ecus = value.get("ecus").and_then(Json::as_array).expect("ecus");
        assert!(!ecus.is_empty());
        let attempts = value.get("attempts").and_then(Json::as_array).expect("attempts");
        assert!(attempts.iter().any(|a| a.get("ok") == Some(&Json::Bool(true))));
        assert!(value.get("vds_rules").and_then(Json::as_object).is_some());
        assert!(value.get("wmi_record").is_some());

        // Web GUI exposes the one-click auto detection button and runs it.
        assert!(WEB_HTML.contains("Auto detect"), "web missing auto button");
        assert!(WEB_HTML.contains("['auto']"), "web missing auto call");
        let base = test_parsed(SafetyMode::RealReadOnly);
        let body = r#"{"args":["auto"],"mode":"real"}"#;
        let req = format!(
            "POST /api/run HTTP/1.1\r\nHost: x\r\nContent-Length: {}\r\n\r\n{}",
            body.len(),
            body
        );
        let (status, resp) = handle_http_request(req.as_bytes(), &base);
        assert_eq!(status, 200, "{resp}");
        assert!(resp.contains("\"ok\":true"), "{resp}");
        assert!(resp.contains("\"command\":\"auto\""), "{resp}");
        assert!(resp.contains("VF112345678901234"), "{resp}");

        // MCP exposes auto via the read-only whitelist, but still blocks
        // elevation flags such as --allow-write.
        let call = |args: &str| {
            let body = format!(
                "{{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"tools/call\",\"params\":{{\"name\":\"openlaunch\",\"arguments\":{args}}}}}"
            );
            let req = format!(
                "POST /mcp HTTP/1.1\r\nHost: x\r\nContent-Length: {}\r\n\r\n{}",
                body.len(),
                body
            );
            handle_http_request(req.as_bytes(), &base)
        };
        let (_, out) = call(r#"{"args":["auto"]}"#);
        assert!(out.contains("\"isError\":false"), "{out}");
        assert!(out.contains("VF112345678901234"), "{out}");
        assert!(out.contains("auto"), "{out}");
        let (_, out) = call(r#"{"args":["auto","--allow-write"]}"#);
        assert!(out.contains("\"isError\":true"), "{out}");
        assert!(out.contains("--allow-write"), "{out}");
    }

    #[test]
    fn real_session_log_writes_jsonl_candump_and_renames_to_vin() {
        let dir = unique_tmp_dir("session-log");
        let mut parsed = test_parsed(SafetyMode::RealReadOnly);
        parsed.no_session_log = false;
        parsed.session_dir = dir.to_string_lossy().to_string();
        parsed.args = vec!["read-vin".into(), "renault".into(), "0".into()];
        let out = run(&parsed).unwrap();
        assert!(out.contains("VF112345678901234"), "{out}");
        let files: Vec<std::path::PathBuf> = std::fs::read_dir(&dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .map(|e| e.path())
            .collect();
        let jsonl = files
            .iter()
            .find(|p| p.extension().and_then(|e| e.to_str()) == Some("jsonl"))
            .unwrap_or_else(|| panic!("missing jsonl in {files:?}"));
        let candump = files
            .iter()
            .find(|p| p.extension().and_then(|e| e.to_str()) == Some("candump"))
            .unwrap_or_else(|| panic!("missing candump in {files:?}"));
        assert!(
            jsonl
                .file_name()
                .unwrap()
                .to_string_lossy()
                .ends_with("_VF112345678901234.jsonl"),
            "{}",
            jsonl.display()
        );
        assert!(
            candump
                .file_name()
                .unwrap()
                .to_string_lossy()
                .ends_with("_VF112345678901234.candump")
        );
        assert!(!files.iter().any(|p| p.to_string_lossy().contains("_unknown")));
        let json_text = std::fs::read_to_string(jsonl).unwrap();
        assert!(json_text.contains("\"dir\":\"tx\""), "{json_text}");
        assert!(json_text.contains("\"dir\":\"rx\""), "{json_text}");
        assert!(json_text.contains("\"vehicle_verified\":false"), "{json_text}");
        for line in json_text.lines() {
            assert!(json::parse(line).is_ok(), "bad jsonl: {line}");
        }
        let candump_text = std::fs::read_to_string(candump).unwrap();
        assert!(candump_text.contains(" sim 7E0#"), "{candump_text}");
        assert!(candump_text.contains(" sim 7E8#"), "{candump_text}");
        assert!(candump_text.lines().all(|l| l.starts_with('(') && l.contains('#')));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn version_string_matches_package() {
        let version = version_string();
        assert_eq!(version, format!("openlaunch-cli {}", env!("CARGO_PKG_VERSION")));
        assert!(version.starts_with("openlaunch-cli "));
    }

    #[test]
    fn parse_hex_can_id_validates_bounds_and_hex() {
        assert_eq!(parse_hex_can_id("--request-id", "0x7E0").unwrap(), 0x7E0);
        assert_eq!(parse_hex_can_id("--request-id", "700").unwrap(), 0x700);
        assert_eq!(
            parse_hex_can_id("--response-id", "0x1FFFFFFF").unwrap(),
            0x1FFF_FFFF
        );
        for bad in ["", "0x", "xyz", "0x20000000", "-1"] {
            assert!(parse_hex_can_id("--request-id", bad).is_err(), "{bad}");
        }
        let err = parse_hex_can_id("--response-id", "0x20000000").unwrap_err();
        assert!(err.to_string().contains("0x1FFFFFFF"), "{err}");
    }

    #[test]
    fn status_and_selfcheck_are_read_only() {
        let dir = unique_tmp_dir("status");
        std::fs::create_dir_all(&dir).unwrap();
        let missing_sessions = dir.join("missing-sessions");
        let backups = dir.join("backups");
        std::fs::create_dir_all(&backups).unwrap();
        std::fs::write(backups.join("b1.json"), "{}").unwrap();
        std::fs::write(backups.join("ignore.txt"), "x").unwrap();
        let missing_reports = dir.join("missing-reports");
        let invalid_db = dir.join("invalid.sqlite");
        std::fs::write(&invalid_db, b"not a sqlite database").unwrap();

        let mut parsed = test_parsed(SafetyMode::Simulation);
        parsed.session_dir = missing_sessions.to_string_lossy().to_string();
        parsed.backup_dir = backups.to_string_lossy().to_string();
        parsed.report_dir = missing_reports.to_string_lossy().to_string();
        parsed.unified_db = Some(invalid_db.to_string_lossy().to_string());
        parsed.args = vec!["status".into()];
        let out = run(&parsed).unwrap();
        let value = json::parse(&out).expect("status json");
        assert_eq!(value.get("command").and_then(Json::as_str), Some("status"));
        assert_eq!(
            value.get("version").and_then(Json::as_str),
            Some(env!("CARGO_PKG_VERSION"))
        );
        assert_eq!(value.get("vehicle_verified"), Some(&Json::Bool(false)));
        assert!(!value
            .get("cwd")
            .and_then(Json::as_str)
            .unwrap_or("")
            .is_empty());
        let data = value.get("data").expect("data");
        assert_eq!(data.get("dir").and_then(Json::as_str), Some("data"));
        assert_eq!(
            data.get("exists"),
            Some(&Json::Bool(Path::new("data").exists()))
        );
        let udb = value.get("unified_db").expect("unified_db");
        assert_eq!(udb.get("exists"), Some(&Json::Bool(true)));
        assert!(udb.get("size_bytes").and_then(Json::as_f64).unwrap() > 0.0);
        assert_eq!(udb.get("total_rows"), Some(&Json::Null));
        assert!(udb
            .get("error")
            .and_then(Json::as_str)
            .is_some_and(|msg| !msg.is_empty()));
        let dirs = value.get("dirs").expect("dirs");
        let sessions = dirs.get("sessions").expect("sessions");
        assert_eq!(
            sessions.get("path").and_then(Json::as_str),
            Some(parsed.session_dir.as_str())
        );
        assert_eq!(sessions.get("exists"), Some(&Json::Bool(false)));
        assert_eq!(
            sessions.get("legacy_exists"),
            Some(&Json::Bool(Path::new("sessions").exists()))
        );
        let backups_json = dirs.get("backups").expect("backups");
        assert_eq!(
            backups_json.get("count").and_then(Json::as_u32),
            Some(1)
        );
        assert_eq!(
            backups_json.get("exists"),
            Some(&Json::Bool(true))
        );
        let reports = dirs.get("reports").expect("reports");
        assert_eq!(reports.get("exists"), Some(&Json::Bool(false)));
        let ports = value.get("ports").expect("ports");
        assert!(ports.get("count").and_then(Json::as_f64).is_some());
        assert!(ports
            .get("likely_diagnostic")
            .and_then(Json::as_f64)
            .is_some());
        assert!(!missing_sessions.exists());
        assert!(!missing_reports.exists());

        // Alias maps to the same command name.
        parsed.args = vec!["selfcheck".into()];
        let alias = json::parse(&run(&parsed).unwrap()).unwrap();
        assert_eq!(alias.get("command").and_then(Json::as_str), Some("status"));

        // Missing unified DB is reported without opening/creating anything.
        let missing_db = dir.join("missing.sqlite");
        parsed.unified_db = Some(missing_db.to_string_lossy().to_string());
        parsed.args = vec!["status".into()];
        let missing = json::parse(&run(&parsed).unwrap()).unwrap();
        let udb = missing.get("unified_db").expect("unified_db");
        assert_eq!(udb.get("exists"), Some(&Json::Bool(false)));
        assert_eq!(udb.get("size_bytes").and_then(Json::as_f64), Some(0.0));
        assert_eq!(udb.get("total_rows"), Some(&Json::Null));
        assert_eq!(udb.get("error"), Some(&Json::Null));
        assert!(!missing_db.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn sessions_list_show_and_replay_roundtrip() {
        let dir = unique_tmp_dir("sessions-cmd");
        let sessions_dir = dir.join("sessions");
        std::fs::create_dir_all(&sessions_dir).unwrap();
        let stem = "2026-12-24_VF112345678901234";
        let jsonl = sessions_dir.join(format!("{stem}.jsonl"));
        let candump = sessions_dir.join(format!("{stem}.candump"));
        let lines = concat!(
            "{\"ts_ms\":1000,\"ts\":\"1.001000\",\"dir\":\"tx\",\"id\":\"0x7E0\",\"extended\":false,\"dlc\":3,\"data\":\"02 3E 00\",\"vehicle_verified\":false}\n",
            "{\"ts_ms\":1100,\"ts\":\"1.101000\",\"dir\":\"rx\",\"id\":\"0x7E8\",\"extended\":false,\"dlc\":2,\"data\":\"7E 00\",\"vehicle_verified\":false}\n",
            "{\"ts_ms\":1200,\"event\":\"error\",\"dir\":\"rx\",\"error\":\"timeout\"}\n",
            "{oops\n",
            "{\"ts_ms\":1300,\"ts\":\"1.301000\",\"dir\":\"tx\",\"id\":\"0x7E0\",\"extended\":false,\"dlc\":2,\"data\":\"22 F1\",\"vehicle_verified\":false}\n"
        );
        std::fs::write(&jsonl, lines).unwrap();
        std::fs::write(
            &candump,
            "(1.001000) sim 7E0#023E00\n(1.101000) sim 7E8#027E00\n",
        )
        .unwrap();
        let candump_only = sessions_dir.join("2026-12-23_VINONLY.candump");
        std::fs::write(&candump_only, "(2.000000) sim 7E0#00\n").unwrap();

        let mut parsed = test_parsed(SafetyMode::Simulation);
        parsed.session_dir = sessions_dir.to_string_lossy().to_string();
        parsed.args = vec!["sessions".into()];
        let out = run(&parsed).unwrap();
        let list = json::parse(&out).expect("sessions list json");
        assert_eq!(list.get("command").and_then(Json::as_str), Some("sessions"));
        assert_eq!(list.get("action").and_then(Json::as_str), Some("list"));
        assert_eq!(list.get("vehicle_verified"), Some(&Json::Bool(false)));
        assert_eq!(list.get("count").and_then(Json::as_u32), Some(2));
        let entries = list.get("sessions").and_then(Json::as_array).unwrap();
        let summary = entries
            .iter()
            .find(|entry| entry.get("stem").and_then(Json::as_str) == Some(stem))
            .expect("session summary");
        assert_eq!(
            summary.get("date").and_then(Json::as_str),
            Some("2026-12-24")
        );
        assert_eq!(
            summary.get("vin").and_then(Json::as_str),
            Some("VF112345678901234")
        );
        assert_eq!(
            summary.get("jsonl").and_then(Json::as_str),
            Some(jsonl.to_string_lossy().as_ref())
        );
        assert_eq!(summary.get("frames").and_then(Json::as_u32), Some(3));
        assert_eq!(summary.get("malformed").and_then(Json::as_u32), Some(1));
        assert!(
            summary.get("candump_bytes").and_then(Json::as_f64).unwrap() > 0.0
        );

        // show by stem.
        parsed.args = vec!["sessions".into(), "show".into(), stem.into()];
        let shown = json::parse(&run(&parsed).unwrap()).unwrap();
        assert_eq!(shown.get("action").and_then(Json::as_str), Some("show"));
        assert_eq!(shown.get("stem").and_then(Json::as_str), Some(stem));
        assert_eq!(shown.get("frames").and_then(Json::as_u32), Some(3));
        assert_eq!(shown.get("tx").and_then(Json::as_u32), Some(2));
        assert_eq!(shown.get("rx").and_then(Json::as_u32), Some(1));
        assert_eq!(shown.get("malformed").and_then(Json::as_u32), Some(1));
        assert_eq!(shown.get("events").and_then(Json::as_u32), Some(1));
        assert_eq!(
            shown.get("jsonl_path").and_then(Json::as_str),
            Some(jsonl.to_string_lossy().as_ref())
        );
        assert_eq!(
            shown.get("candump_path").and_then(Json::as_str),
            Some(candump.to_string_lossy().as_ref())
        );
        let ids: Vec<&str> = shown
            .get("distinct_ids")
            .and_then(Json::as_array)
            .unwrap()
            .iter()
            .filter_map(Json::as_str)
            .collect();
        assert_eq!(ids, vec!["0x7E0", "0x7E8"]);
        assert_eq!(shown.get("vehicle_verified"), Some(&Json::Bool(false)));

        // show by exact .jsonl path.
        parsed.args = vec![
            "sessions".into(),
            "show".into(),
            jsonl.to_string_lossy().to_string(),
        ];
        let by_path = json::parse(&run(&parsed).unwrap()).unwrap();
        assert_eq!(by_path.get("stem").and_then(Json::as_str), Some(stem));

        // replay with limit keeps total/malformed/events.
        parsed.args = vec![
            "sessions".into(),
            "replay".into(),
            stem.into(),
            "1".into(),
        ];
        let replay = json::parse(&run(&parsed).unwrap()).unwrap();
        assert_eq!(replay.get("action").and_then(Json::as_str), Some("replay"));
        assert_eq!(
            replay.get("path").and_then(Json::as_str),
            Some(jsonl.to_string_lossy().as_ref())
        );
        assert_eq!(replay.get("count").and_then(Json::as_u32), Some(1));
        assert_eq!(replay.get("total").and_then(Json::as_u32), Some(3));
        assert_eq!(replay.get("malformed").and_then(Json::as_u32), Some(1));
        assert_eq!(replay.get("events").and_then(Json::as_u32), Some(1));
        assert_eq!(replay.get("vehicle_verified"), Some(&Json::Bool(false)));
        let frames = replay.get("frames").and_then(Json::as_array).unwrap();
        assert_eq!(frames.len(), 1);
        assert_eq!(frames[0].get("ts_ms").and_then(Json::as_u32), Some(1000));
        assert_eq!(frames[0].get("dir").and_then(Json::as_str), Some("tx"));
        assert_eq!(frames[0].get("id").and_then(Json::as_str), Some("0x7E0"));
        assert_eq!(frames[0].get("extended"), Some(&Json::Bool(false)));
        assert_eq!(frames[0].get("data").and_then(Json::as_str), Some("02 3E 00"));

        // replay by .candump derives the sibling .jsonl.
        parsed.args = vec![
            "sessions".into(),
            "replay".into(),
            candump.to_string_lossy().to_string(),
        ];
        let replay_can = json::parse(&run(&parsed).unwrap()).unwrap();
        assert_eq!(
            replay_can.get("path").and_then(Json::as_str),
            Some(jsonl.to_string_lossy().as_ref())
        );
        assert_eq!(replay_can.get("count").and_then(Json::as_u32), Some(3));

        // candump-only replay is a clear error; list/show still work.
        parsed.args = vec![
            "sessions".into(),
            "show".into(),
            "2026-12-23_VINONLY".into(),
        ];
        let show_only = json::parse(&run(&parsed).unwrap()).unwrap();
        assert_eq!(show_only.get("jsonl_path"), Some(&Json::Null));
        assert_eq!(
            show_only.get("candump_path").and_then(Json::as_str),
            Some(candump_only.to_string_lossy().as_ref())
        );
        parsed.args = vec![
            "sessions".into(),
            "replay".into(),
            "2026-12-23_VINONLY".into(),
        ];
        let err = run(&parsed).unwrap_err();
        assert!(err.to_string().contains(".jsonl"), "{err}");

        // Missing stem errors; missing dir lists empty.
        parsed.args = vec!["sessions".into(), "show".into(), "nope".into()];
        assert!(run(&parsed).is_err());
        let missing_dir = dir.join("missing");
        parsed.session_dir = missing_dir.to_string_lossy().to_string();
        parsed.args = vec!["sessions".into()];
        let empty = json::parse(&run(&parsed).unwrap()).unwrap();
        assert_eq!(empty.get("count").and_then(Json::as_u32), Some(0));
        assert!(!missing_dir.exists());

        // Default-path fallback semantics (pure helper, no cwd change).
        let default_dir = dir.join("default-missing");
        let legacy_dir = dir.join("legacy");
        std::fs::create_dir_all(&legacy_dir).unwrap();
        assert_eq!(
            resolve_session_cmd_dir_parts(&default_dir, &default_dir, &legacy_dir),
            legacy_dir
        );
        let explicit = dir.join("explicit-missing");
        assert_eq!(
            resolve_session_cmd_dir_parts(&explicit, &default_dir, &legacy_dir),
            explicit
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    const DDT_FOREIGN_JSON: &str = r#"{"endian":"Big","ecuname":"EMS_FOREIGN","obd":{"protocol":"CAN","send_id":"700","recv_id":"729"},"devices":[],
        "requests":[
          {"name":"ReadEngineSpeed","sentbytes":"22 20 01","receivebyte_dataitems":{"EngineSpeed":{"firstbyte":4},"CoolantTemp":{"firstbyte":6}}},
          {"name":"OilReset","sentbytes":"31 01 FF 00","receivebyte_dataitems":{"Status":{"firstbyte":5}}}
        ],
        "data":{
          "EngineSpeed":{"bitscount":16,"bytescount":2,"scaled":true,"step":1,"offset":0,"divideby":4,"unit":"rpm"},
          "CoolantTemp":{"bitscount":8,"bytescount":1,"scaled":true,"step":1,"offset":-40,"divideby":1,"unit":"C"},
          "Status":{"bitscount":8,"bytescount":1}
        }}"#;

    const DDT_NO_IDS_JSON: &str = r#"{"endian":"Big","ecuname":"EMS_BARE","obd":{"protocol":"CAN"},"devices":[],
        "requests":[
          {"name":"ReadEngineSpeed","sentbytes":"22 20 01","receivebyte_dataitems":{"EngineSpeed":{"firstbyte":4}}}
        ],
        "data":{
          "EngineSpeed":{"bitscount":16,"bytescount":2,"scaled":true,"step":1,"offset":0,"divideby":4,"unit":"rpm"}
        }}"#;

    const ODX_EMBEDDED_IDS: &str = r#"<ODX><DIAG-LAYER-CONTAINER><BASE-VARIANTS><BASE-VARIANT><SHORT-NAME>EMS_TEST</SHORT-NAME><COMPARAMS><COMPARAM xsi:type="COMPARAM-TYPE"><SHORT-NAME>CP_CanPhysReqId</SHORT-NAME><PHYSICAL-DEFAULT-VALUE>0x700</PHYSICAL-DEFAULT-VALUE></COMPARAM><COMPARAM xsi:type="COMPARAM-TYPE"><SHORT-NAME>CP_CanRespUSDTId</SHORT-NAME><PHYSICAL-DEFAULT-VALUE>0x729</PHYSICAL-DEFAULT-VALUE></COMPARAM></COMPARAMS><DIAG-DATA-DICTIONARY><DATA-OBJECT-PROPS><DATA-OBJECT-PROP ID="ems.DOP.rpm"><SHORT-NAME>rpm</SHORT-NAME><COMPU-METHOD><CATEGORY>LINEAR</CATEGORY><COMPU-INTERNAL-TO-PHYS><COMPU-SCALES><COMPU-SCALE><LOWER-LIMIT>0</LOWER-LIMIT><UPPER-LIMIT>65535</UPPER-LIMIT><FACTOR>1</FACTOR><DENOMINATOR>4</DENOMINATOR></COMPU-SCALE></COMPU-SCALES></COMPU-INTERNAL-TO-PHYS></COMPU-METHOD><DIAG-CODED-TYPE BASE-DATA-TYPE="A_UINT32"><BIT-LENGTH>16</BIT-LENGTH></DIAG-CODED-TYPE><PHYSICAL-TYPE BASE-DATA-TYPE="A_UINT32" /><UNIT-REF ID-REF="ems.unit.rpm" /></DATA-OBJECT-PROP></DATA-OBJECT-PROPS></DIAG-DATA-DICTIONARY><REQUESTS><REQUEST ID="ems.RQ.read_rpm"><SHORT-NAME>read_rpm</SHORT-NAME><PARAMS><PARAM xsi:type="CODED-CONST"><SHORT-NAME>sid</SHORT-NAME><BYTE-POSITION>0</BYTE-POSITION><CODED-VALUE>34</CODED-VALUE></PARAM><PARAM xsi:type="CODED-CONST"><SHORT-NAME>did_hi</SHORT-NAME><BYTE-POSITION>1</BYTE-POSITION><CODED-VALUE>32</CODED-VALUE></PARAM><PARAM xsi:type="CODED-CONST"><SHORT-NAME>did_lo</SHORT-NAME><BYTE-POSITION>2</BYTE-POSITION><CODED-VALUE>1</CODED-VALUE></PARAM></PARAMS></REQUEST></REQUESTS><POS-RESPONSES><POS-RESPONSE ID="ems.PR.read_rpm"><SHORT-NAME>read_rpm</SHORT-NAME><PARAMS><PARAM xsi:type="CODED-CONST"><SHORT-NAME>sid</SHORT-NAME><BYTE-POSITION>0</BYTE-POSITION><CODED-VALUE>98</CODED-VALUE></PARAM><PARAM xsi:type="VALUE"><SHORT-NAME>rpm</SHORT-NAME><BYTE-POSITION>0</BYTE-POSITION><DOP-REF ID-REF="ems.DOP.rpm"/></PARAM></PARAMS></POS-RESPONSE></POS-RESPONSES><DIAG-SERVICES><DIAG-SERVICE ID="ems.service.read_rpm" SEMANTIC="READ"><SHORT-NAME>read_rpm</SHORT-NAME><REQUEST-REF ID-REF="ems.RQ.read_rpm"/><POS-RESPONSE-REFS><POS-RESPONSE-REF ID-REF="ems.PR.read_rpm"/></POS-RESPONSE-REFS></DIAG-SERVICE></DIAG-SERVICES></BASE-VARIANT></BASE-VARIANTS><UNITS><UNIT ID="ems.unit.rpm"><SHORT-NAME>rpm</SHORT-NAME></UNIT></UNITS></DIAG-LAYER-CONTAINER></ODX>"#;

    #[test]
    fn imported_ddt4all_ids_and_overrides_are_used() {
        let dir = unique_tmp_dir("imported-ddt");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("foreign.json");
        std::fs::write(&path, DDT_FOREIGN_JSON).unwrap();
        let path_str = path.to_string_lossy().to_string();

        let mut parsed = test_parsed(SafetyMode::Simulation);
        parsed.ecu_file = Some(path_str.clone());
        parsed.args = vec![
            "run-file".into(),
            path_str.clone(),
            "renault".into(),
            "0".into(),
            "ReadEngineSpeed".into(),
        ];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"request_id\":\"0x700\""), "{out}");
        assert!(out.contains("\"response_id\":\"0x729\""), "{out}");
        assert!(out.contains("\"response_frame_id\":\"0x729\""), "{out}");
        assert!(out.contains("EngineSpeed"), "{out}");

        parsed.args = vec![
            "live-file".into(),
            path_str.clone(),
            "renault".into(),
            "0".into(),
            "ReadEngineSpeed".into(),
            "1".into(),
        ];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"request_id\":\"0x700\""), "{out}");
        assert!(out.contains("\"response_id\":\"0x729\""), "{out}");
        assert!(out.contains("EngineSpeed"), "{out}");

        parsed.args = vec![
            "function-file".into(),
            path_str.clone(),
            "renault".into(),
            "0".into(),
            "OilReset".into(),
            "start".into(),
        ];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"request_id\":\"0x700\""), "{out}");
        assert!(out.contains("\"response_id\":\"0x729\""), "{out}");
        assert!(out.contains("\"status\":1"), "{out}");

        // Explicit request/response overrides replace the definition pair.
        parsed.request_id = Some(0x701);
        parsed.response_id = Some(0x730);
        parsed.args = vec![
            "run-file".into(),
            path_str.clone(),
            "renault".into(),
            "0".into(),
            "ReadEngineSpeed".into(),
        ];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"request_id\":\"0x701\""), "{out}");
        assert!(out.contains("\"response_id\":\"0x730\""), "{out}");
        assert!(out.contains("\"response_frame_id\":\"0x730\""), "{out}");

        parsed.args = vec![
            "live-file".into(),
            path_str.clone(),
            "renault".into(),
            "0".into(),
            "ReadEngineSpeed".into(),
            "1".into(),
        ];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"request_id\":\"0x701\""), "{out}");
        assert!(out.contains("\"response_id\":\"0x730\""), "{out}");

        // Request-only override drops the old response id and lets the
        // standard +8 UdsClient heuristic handle the reply.
        parsed.request_id = Some(0x701);
        parsed.response_id = None;
        parsed.args = vec![
            "run-file".into(),
            path_str.clone(),
            "renault".into(),
            "0".into(),
            "ReadEngineSpeed".into(),
        ];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"request_id\":\"0x701\""), "{out}");
        assert!(out.contains("\"response_id\":null"), "{out}");
        assert!(out.contains("\"response_frame_id\":\"0x709\""), "{out}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn imported_selection_changes_bare_definition_fallback() {
        let dir = unique_tmp_dir("imported-select");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("bare.json");
        std::fs::write(&path, DDT_NO_IDS_JSON).unwrap();
        let path_str = path.to_string_lossy().to_string();

        // With --ecu ABS and no --ecu-file, selection falls back to ABS 0x760.
        let mut parsed = test_parsed(SafetyMode::Simulation);
        parsed.ecu_name = Some("ABS".into());
        parsed.args = vec![
            "run-file".into(),
            path_str.clone(),
            "renault".into(),
            "0".into(),
            "ReadEngineSpeed".into(),
        ];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"request_id\":\"0x760\""), "{out}");
        assert!(out.contains("\"response_id\":null"), "{out}");

        // Same selection with --ecu-file (sim imported transport).
        parsed.ecu_file = Some(path_str.clone());
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"request_id\":\"0x760\""), "{out}");
        assert!(out.contains("\"response_id\":null"), "{out}");

        // --ecu-index wins over --ecu and positional.
        parsed.ecu_index_flag = Some(2);
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"request_id\":\"0x720\""), "{out}");
        assert!(out.contains("\"response_id\":null"), "{out}");

        // live --ecu-file uses the resolved selected fallback id.
        parsed.ecu_index_flag = None;
        parsed.args = vec![
            "live".into(),
            "renault".into(),
            "0".into(),
            "1".into(),
        ];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"request_id\":\"0x760\""), "{out}");
        assert!(out.contains("\"response_id\":null"), "{out}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn imported_obdb_and_odx_embedded_ids_are_used() {
        let dir = unique_tmp_dir("imported-obdb-odx");
        std::fs::create_dir_all(&dir).unwrap();
        let obdb_path = dir.join("leaf.json");
        std::fs::write(
            &obdb_path,
            r#"{"commands":[{"hdr":"79B","rax":"7BB","cmd":{"22":"2001"},"signals":[{"id":"RPM","name":"Engine speed","fmt":{"len":16,"div":4,"unit":"rpm"}}]}]}"#,
        )
        .unwrap();
        let obdb_str = obdb_path.to_string_lossy().to_string();
        let mut parsed = test_parsed(SafetyMode::Simulation);
        parsed.args = vec![
            "live-obdb".into(),
            obdb_str.clone(),
            "renault".into(),
            "0".into(),
        ];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"request_id\":\"0x79B\""), "{out}");
        assert!(out.contains("\"response_id\":\"0x7BB\""), "{out}");
        assert!(out.contains("Engine speed"), "{out}");

        // Override pair on the same OBDb command.
        parsed.request_id = Some(0x79C);
        parsed.response_id = Some(0x7BC);
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"request_id\":\"0x79C\""), "{out}");
        assert!(out.contains("\"response_id\":\"0x7BC\""), "{out}");
        parsed.request_id = None;
        parsed.response_id = None;

        let odx_path = dir.join("embedded.odx-d");
        std::fs::write(&odx_path, ODX_EMBEDDED_IDS).unwrap();
        let odx_str = odx_path.to_string_lossy().to_string();
        parsed.args = vec![
            "run-odx".into(),
            odx_str.clone(),
            "renault".into(),
            "0".into(),
            "read_rpm".into(),
        ];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"request_id\":\"0x700\""), "{out}");
        assert!(out.contains("\"response_id\":\"0x729\""), "{out}");

        parsed.args = vec![
            "live-odx".into(),
            odx_str.clone(),
            "renault".into(),
            "0".into(),
            "read_rpm".into(),
            "1".into(),
        ];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"request_id\":\"0x700\""), "{out}");
        assert!(out.contains("\"response_id\":\"0x729\""), "{out}");

        // Overrides replace the ODX embedded COMPARAM ids.
        parsed.request_id = Some(0x701);
        parsed.response_id = Some(0x730);
        parsed.args = vec![
            "run-odx".into(),
            odx_str,
            "renault".into(),
            "0".into(),
            "read_rpm".into(),
        ];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"request_id\":\"0x701\""), "{out}");
        assert!(out.contains("\"response_id\":\"0x730\""), "{out}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn imported_ids_flow_over_elm_loopback() {
        let dir = unique_tmp_dir("elm-ids");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("foreign.json");
        std::fs::write(&path, DDT_FOREIGN_JSON).unwrap();
        let path_str = path.to_string_lossy().to_string();

        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let db = openlaunch_core::ddt4all_ecu::EcuDatabase::parse_json(DDT_FOREIGN_JSON).unwrap();
        let _server = std::thread::spawn(move || {
            let _ = openlaunch_core::elm327::serve_elm327(listener, move || {
                openlaunch_core::ddt4all_ecu::ImportedTransport::with_ids(
                    db.clone(),
                    Some(0x700),
                    Some(0x729),
                )
            });
        });

        let mut parsed = test_parsed(SafetyMode::Simulation);
        parsed.elm = Some(addr.to_string());
        parsed.ecu_file = Some(path_str.clone());
        parsed.args = vec![
            "run-file".into(),
            path_str,
            "renault".into(),
            "0".into(),
            "ReadEngineSpeed".into(),
        ];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"request_id\":\"0x700\""), "{out}");
        assert!(out.contains("\"response_id\":\"0x729\""), "{out}");
        assert!(out.contains("\"response_frame_id\":\"0x729\""), "{out}");
        assert!(out.contains("EngineSpeed"), "{out}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn kline_gates_and_wiring_are_clean() {
        // Clear is blocked in real read-only mode before opening the port.
        let mut parsed = test_parsed(SafetyMode::RealReadOnly);
        parsed.kline = Some("/nonexistent-openlaunch-kline".into());
        parsed.args = vec!["kwp1281-clear".into(), "vag".into()];
        let err = run(&parsed).unwrap_err();
        assert!(matches!(err, Error::Blocked(_)), "{err:?}");
        parsed.args = vec!["kwp-clear".into(), "renault".into()];
        let err = run(&parsed).unwrap_err();
        assert!(matches!(err, Error::Blocked(_)), "{err:?}");

        // Reads reach the serial open and report the missing device cleanly.
        parsed.args = vec!["kwp1281-dtc".into(), "vag".into()];
        let err = run(&parsed).unwrap_err();
        assert!(matches!(err, Error::Io(_)), "{err:?}");
        assert!(err.to_string().contains("nonexistent-openlaunch-kline"), "{err}");
        parsed.args = vec!["kwp-dtc".into(), "renault".into()];
        let err = run(&parsed).unwrap_err();
        assert!(matches!(err, Error::Io(_)), "{err:?}");

        // --kline is rejected early for non-KWP commands (no side effects).
        let mut other = test_parsed(SafetyMode::Simulation);
        other.kline = Some("/nonexistent-openlaunch-kline".into());
        other.args = vec!["brands".into()];
        let err = run(&other).unwrap_err();
        assert!(
            matches!(err, Error::Protocol(ref msg) if msg.contains("--kline")),
            "{err:?}"
        );

        // --kline + --iso9141 is rejected cleanly.
        let mut conflict = test_parsed(SafetyMode::Simulation);
        conflict.kline = Some("/dev/null".into());
        conflict.iso9141 = true;
        conflict.args = vec!["kwp-start".into(), "renault".into()];
        let err = run(&conflict).unwrap_err();
        assert!(
            matches!(err, Error::Protocol(ref msg) if msg.contains("--kline") && msg.contains("--iso9141")),
            "{err:?}"
        );
    }

    #[test]
    fn wp18_slcan_flag_reports_missing_port_and_keepalive_wraps_sim_transport() {
        let mut parsed = test_parsed(SafetyMode::Simulation);
        parsed.slcan = Some("/nonexistent-openlaunch-slcan-port".into());
        parsed.args = vec!["read-vin".into(), "renault".into(), "0".into()];
        let err = run(&parsed).unwrap_err();
        assert!(matches!(err, Error::Io(_)), "{err:?}");
        assert!(err.to_string().contains("nonexistent-openlaunch-slcan-port"), "{err}");

        let mut parsed = test_parsed(SafetyMode::Simulation);
        parsed.keepalive = true;
        parsed.args = vec!["obd-status".into(), "renault".into()];
        let out = run(&parsed).unwrap();
        assert!(out.contains("\"command\":\"obd-status\""), "{out}");
        assert!(out.contains("\"vehicle_verified\":false") || out.contains("\"mode\":\"sim\""), "{out}");
    }

    fn parse_cli(args: &[&str]) -> Result<Parsed> {
        parse_args_from(args.iter().map(|arg| arg.to_string()))
    }

    #[test]
    fn tp20_flag_and_slcan_bitrate_parsing() {
        let parsed = parse_cli(&["tp20-ident", "0x01", "--tp20"]).unwrap();
        assert!(parsed.tp20);
        assert_eq!(parsed.mode, SafetyMode::Simulation);
        assert_eq!(parsed.args, vec!["tp20-ident".to_string(), "0x01".to_string()]);
        assert_eq!(parsed.slcan_bitrate, 500_000);
        assert!(!parse_cli(&["tp20-ident"]).unwrap().tp20);

        for (raw, bitrate, code) in [
            ("125", 125_000u32, 4u8),
            ("250", 250_000, 5),
            ("500", 500_000, 6),
        ] {
            let parsed =
                parse_cli(&["tp20-dtc", "--tp20", "--slcan-bitrate", raw]).unwrap();
            assert_eq!(parsed.slcan_bitrate, bitrate);
            assert_eq!(
                openlaunch_core::slcan::slcan_bitrate_code(parsed.slcan_bitrate),
                Some(code)
            );
        }
        let parsed = parse_cli(&[
            "--mode",
            "real",
            "--allow-write",
            "tp20-dtc",
            "10",
            "--tp20",
        ])
        .unwrap();
        assert_eq!(parsed.mode, SafetyMode::RealWrite);
        assert!(parsed.tp20);

        assert_eq!(parse_tp20_dest(None).unwrap(), tp20::DEFAULT_DEST);
        assert_eq!(parse_tp20_dest(Some(&"10".to_string())).unwrap(), 10);
        assert_eq!(parse_tp20_dest(Some(&"0x10".to_string())).unwrap(), 0x10);
        assert_eq!(parse_tp20_dest(Some(&"0A".to_string())).unwrap(), 0x0A);
        assert!(parse_tp20_dest(Some(&"300".to_string())).is_err());
        assert!(parse_tp20_dest(Some(&"0xZZ".to_string())).is_err());

        for bad in ["1000", "abc", "", "125000", "50"] {
            let err = match parse_cli(&["--slcan-bitrate", bad, "tp20-ident", "--tp20"]) {
                Ok(_) => panic!("bitrate {bad:?} should be rejected"),
                Err(err) => err,
            };
            assert!(matches!(err, Error::Protocol(_)), "{bad}: {err:?}");
            assert!(err.to_string().contains("--slcan-bitrate"), "{bad}: {err}");
        }
    }

    #[test]
    fn slcan_bitrate_flag_flows_to_transport_open() {
        for raw in ["125", "250", "500"] {
            let mut parsed = parse_cli(&[
                "--slcan",
                "/nonexistent-openlaunch-slcan-bitrate",
                "--slcan-bitrate",
                raw,
                "read-vin",
                "renault",
                "0",
            ])
            .unwrap();
            parsed.no_session_log = true;
            assert_eq!(
                openlaunch_core::slcan::slcan_bitrate_code(parsed.slcan_bitrate),
                Some(match raw {
                    "125" => 4,
                    "250" => 5,
                    _ => 6,
                })
            );
            let err = run(&parsed).unwrap_err();
            assert!(matches!(err, Error::Io(_)), "{raw}: {err:?}");
            assert!(
                err.to_string().contains("nonexistent-openlaunch-slcan-bitrate"),
                "{raw}: {err}"
            );
        }
    }

    #[test]
    fn tp20_commands_require_flag_and_sim_ident_dtc_json() {
        let mut parsed = test_parsed(SafetyMode::Simulation);
        parsed.args = vec!["tp20-ident".into()];
        let err = run(&parsed).unwrap_err();
        assert!(matches!(err, Error::Protocol(_)), "{err:?}");
        assert!(err.to_string().contains("--tp20"), "{err}");
        parsed.args = vec!["tp20-dtc".into()];
        let err = run(&parsed).unwrap_err();
        assert!(matches!(err, Error::Protocol(_)), "{err:?}");
        assert!(err.to_string().contains("--tp20"), "{err}");

        parsed.tp20 = true;
        parsed.args = vec!["tp20-ident".into()];
        let out = run(&parsed).unwrap();
        let value = json::parse(&out).expect("tp20-ident JSON");
        assert_eq!(value.get("command").and_then(Json::as_str), Some("tp20-ident"));
        assert_eq!(value.get("mode").and_then(Json::as_str), Some("sim"));
        assert_eq!(value.get("protocol").and_then(Json::as_str), Some("tp20"));
        assert_eq!(value.get("vehicle_verified"), Some(&Json::Bool(false)));
        assert_eq!(value.get("transport").and_then(Json::as_str), Some("tp20-sim"));
        assert_eq!(value.get("dest").and_then(Json::as_str), Some("0x01"));
        assert!(out.contains("\"setup_request\":\"0x200\""), "{out}");
        assert!(out.contains("\"setup_response\":\"0x201\""), "{out}");
        assert!(out.contains("\"tester_tx\":\"0x740\""), "{out}");
        assert!(out.contains("\"tester_rx\":\"0x300\""), "{out}");
        assert!(out.contains("\"vin\":\"OPENLAUNCHSIMVIN1\""), "{out}");
        assert!(
            out.contains("\"ecu_identification\":\"OPENLAUNCH TP20 SIM ECU\""),
            "{out}"
        );
        let idents = value
            .get("identifications")
            .and_then(Json::as_array)
            .expect("identifications array");
        assert_eq!(idents.len(), 7);
        assert_eq!(
            value.get("unsupported").and_then(Json::as_array).map(<[Json]>::len),
            Some(0)
        );

        parsed.args = vec!["tp20-dtc".into(), "0x10".into()];
        let out = run(&parsed).unwrap();
        let value = json::parse(&out).expect("tp20-dtc JSON");
        assert_eq!(value.get("command").and_then(Json::as_str), Some("tp20-dtc"));
        assert_eq!(value.get("mode").and_then(Json::as_str), Some("sim"));
        assert_eq!(value.get("protocol").and_then(Json::as_str), Some("tp20"));
        assert_eq!(value.get("vehicle_verified"), Some(&Json::Bool(false)));
        assert_eq!(value.get("dest").and_then(Json::as_str), Some("0x10"));
        assert_eq!(value.get("dtc_count").and_then(Json::as_u32), Some(3));
        assert!(out.contains("\"request\":\"1802FF00\""), "{out}");
        assert!(out.contains("\"code\":\"P0101\""), "{out}");
        assert!(out.contains("\"code\":\"P0300\""), "{out}");
        assert!(out.contains("\"code\":\"C1234\""), "{out}");
        assert!(out.contains("\"status\":\"0x2F\""), "{out}");
        assert!(out.contains("\"tester_tx\":\"0x740\""), "{out}");
    }

    #[test]
    fn tp20_real_mode_requires_transport_and_gate_blocks_writes() {
        let mut parsed = test_parsed(SafetyMode::RealReadOnly);
        parsed.tp20 = true;
        parsed.args = vec!["tp20-ident".into()];
        let err = run(&parsed).unwrap_err();
        assert!(matches!(err, Error::Protocol(_)), "{err:?}");
        assert!(
            err.to_string().contains("--can") && err.to_string().contains("--slcan"),
            "{err}"
        );

        for mode in [
            SafetyMode::RealReadOnly,
            SafetyMode::RealClearDtc,
            SafetyMode::RealWrite,
        ] {
            for request in [
                &[0x10u8, 0x02][..],
                &[0x10, 0x04][..],
                &[0x14, 0xFF, 0xFF, 0xFF][..],
                &[0x27, 0x01][..],
                &[0x2E, 0x00, 0x01, 0x02][..],
                &[0x31, 0x01][..],
                &[0x11, 0x01][..],
            ] {
                assert!(
                    matches!(tp20::check_kwp_request(mode, request), Err(Error::Blocked(_))),
                    "{mode:?} {request:02X?}"
                );
            }
            for request in [
                &[0x1Au8, 0x80][..],
                &[0x18, 0x02, 0xFF, 0x00][..],
                &[0x21, 0x01][..],
                &[0x3E][..],
                &[0x10, 0x01][..],
                &[0x10, 0x03][..],
            ] {
                assert!(
                    tp20::check_kwp_request(mode, request).is_ok(),
                    "{mode:?} {request:02X?}"
                );
            }
        }
    }

    #[test]
    fn byo_import_cli_selftest_and_temp_fixture_forwarding() {
        // CLI forwards `--selftest` to tools/byo_import.py and parses its JSON.
        let mut parsed = test_parsed(SafetyMode::Simulation);
        parsed.args = vec!["byo-import".into(), "--selftest".into()];
        let out = run(&parsed).expect("byo-import --selftest");
        let value = json::parse(&out).expect("byo-import CLI JSON");
        assert_eq!(value.get("command").and_then(Json::as_str), Some("byo-import"));
        assert_eq!(value.get("vehicle_verified"), Some(&Json::Bool(false)));
        let result = value.get("result").expect("result envelope");
        assert_eq!(result.get("selftest"), Some(&Json::Bool(true)));
        assert_eq!(result.get("ok"), Some(&Json::Bool(true)));
        assert_eq!(result.get("mode").and_then(Json::as_str), Some("selftest"));
        assert!(result
            .get("details")
            .and_then(|d| d.get("shared_db_untouched"))
            == Some(&Json::Bool(true)));

        // CLI forwards `--db` and input path; the temp DB gets provenance rows.
        let dir = unique_tmp_dir("byo-import-cli");
        std::fs::create_dir_all(&dir).unwrap();
        let fixture_dir = dir.join("fixtures");
        std::fs::create_dir_all(&fixture_dir).unwrap();
        std::fs::write(
            fixture_dir.join("sample.lbl"),
            "001,0,Engine\n001,1,Engine Speed\nA001,0,Adaptation\nA001,1,Injection Quantity\n",
        )
        .unwrap();
        let db_path = dir.join("byo_cli.sqlite");
        let mut parsed = test_parsed(SafetyMode::Simulation);
        parsed.args = vec![
            "byo-import".into(),
            fixture_dir.to_string_lossy().into_owned(),
            "--db".into(),
            db_path.to_string_lossy().into_owned(),
        ];
        let out = run(&parsed).expect("byo-import temp fixture");
        let value = json::parse(&out).expect("byo-import fixture JSON");
        assert_eq!(value.get("command").and_then(Json::as_str), Some("byo-import"));
        assert_eq!(value.get("vehicle_verified"), Some(&Json::Bool(false)));
        let result = value.get("result").expect("result object");
        assert_eq!(result.get("ok"), Some(&Json::Bool(true)));
        assert_eq!(
            result.get("db").and_then(Json::as_str),
            Some(db_path.to_string_lossy().as_ref())
        );
        assert_eq!(
            result
                .get("inserted_rows")
                .and_then(|r| r.get("dids_pids"))
                .and_then(Json::as_f64),
            Some(1.0)
        );
        assert_eq!(
            result
                .get("inserted_rows")
                .and_then(|r| r.get("proxi_coding"))
                .and_then(Json::as_f64),
            Some(1.0)
        );
        assert!(db_path.is_file());
        assert_eq!(
            result
                .get("rows_vehicle_verified_nonzero")
                .and_then(Json::as_f64),
            Some(0.0)
        );

        // Missing input / missing path report clear errors.
        let mut parsed = test_parsed(SafetyMode::Simulation);
        parsed.args = vec!["byo-import".into()];
        let err = run(&parsed).unwrap_err();
        assert!(matches!(err, Error::Protocol(_)), "{err:?}");
        assert!(err.to_string().contains("missing input"), "{err}");
        let missing = dir.join("does-not-exist");
        parsed.args = vec![
            "byo-import".into(),
            missing.to_string_lossy().into_owned(),
            "--db".into(),
            db_path.to_string_lossy().into_owned(),
        ];
        let err = run(&parsed).unwrap_err();
        assert!(matches!(err, Error::Protocol(_)), "{err:?}");
        assert!(err.to_string().contains("input path not found"), "{err}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn verify_session_cli_reports_evidence_and_is_read_only() {
        let dir = unique_tmp_dir("verify-session-cli");
        std::fs::create_dir_all(&dir).unwrap();
        let fixture = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../openlaunch-core/tests/fixtures/unified_mini.sqlite");
        let db_path = dir.join("unified_mini.sqlite");
        std::fs::copy(&fixture, &db_path).expect("copy unified_mini.sqlite fixture");
        let session_path = dir.join("2026-12-27_VINAAA.jsonl");
        let lines = [
            r#"{"ts_ms":100,"ts":"1.000100","dir":"tx","id":"0x7E0","extended":false,"dlc":4,"data":"03 22 01 0C","vehicle_verified":false}"#,
            r#"{"ts_ms":110,"ts":"1.000110","dir":"rx","id":"0x7E8","extended":false,"dlc":6,"data":"05 62 01 0C 0B B8","vehicle_verified":false}"#,
            r#"{"ts_ms":200,"ts":"1.000200","dir":"tx","id":"0x7E0","extended":false,"dlc":4,"data":"03 19 02 FF","vehicle_verified":false}"#,
            r#"{"ts_ms":210,"ts":"1.000210","dir":"rx","id":"0x7E8","extended":false,"dlc":8,"data":"07 59 02 FB 01 00 00 24","vehicle_verified":false}"#,
            r#"{"ts_ms":300,"ts":"1.000300","dir":"tx","id":"0x7E0","extended":false,"dlc":4,"data":"03 22 F1 90","vehicle_verified":false}"#,
            r#"{"ts_ms":310,"ts":"1.000310","dir":"rx","id":"0x7E8","extended":false,"dlc":4,"data":"03 7F 22 31","vehicle_verified":false}"#,
            "{not valid json",
        ];
        std::fs::write(&session_path, format!("{}\n", lines.join("\n"))).unwrap();
        let db_meta_before = std::fs::metadata(&db_path).unwrap();
        let session_meta_before = std::fs::metadata(&session_path).unwrap();
        let db_len_before = db_meta_before.len();
        let db_mod_before = db_meta_before.modified().unwrap();
        let session_len_before = session_meta_before.len();
        let session_mod_before = session_meta_before.modified().unwrap();

        let mut parsed = test_parsed(SafetyMode::RealReadOnly);
        parsed.unified_db = Some(db_path.to_string_lossy().into_owned());
        parsed.args = vec![
            "verify-session".into(),
            session_path.to_string_lossy().into_owned(),
        ];
        let out = run(&parsed).expect("verify-session");
        let value = json::parse(&out).expect("verify-session JSON");
        assert_eq!(
            value.get("command").and_then(Json::as_str),
            Some("verify-session")
        );
        assert_eq!(value.get("mode").and_then(Json::as_str), Some("real"));
        assert_eq!(value.get("read_only"), Some(&Json::Bool(true)));
        assert_eq!(value.get("vehicle_verified"), Some(&Json::Bool(false)));
        assert_eq!(
            value.get("path").and_then(Json::as_str),
            Some(session_path.to_string_lossy().as_ref())
        );
        let counts = value.get("counts").expect("counts");
        assert_eq!(counts.get("frames").and_then(Json::as_f64), Some(6.0));
        assert_eq!(counts.get("tx").and_then(Json::as_f64), Some(3.0));
        assert_eq!(counts.get("rx").and_then(Json::as_f64), Some(3.0));
        assert_eq!(counts.get("did_requests").and_then(Json::as_f64), Some(2.0));
        assert_eq!(counts.get("dtc_requests").and_then(Json::as_f64), Some(1.0));
        assert_eq!(counts.get("positive_dids").and_then(Json::as_f64), Some(1.0));
        assert_eq!(counts.get("positive_dtcs").and_then(Json::as_f64), Some(1.0));
        assert_eq!(counts.get("nrc").and_then(Json::as_f64), Some(1.0));
        assert_eq!(counts.get("malformed_lines").and_then(Json::as_f64), Some(1.0));
        let sqlite = value.get("sqlite").expect("sqlite object");
        assert_eq!(sqlite.get("available"), Some(&Json::Bool(true)));
        assert_eq!(sqlite.get("read_only"), Some(&Json::Bool(true)));
        let dids = value
            .get("positive_dids")
            .and_then(Json::as_array)
            .expect("positive_dids");
        assert_eq!(dids.len(), 1);
        assert_eq!(dids[0].get("id").and_then(Json::as_str), Some("010C"));
        assert_eq!(
            dids[0].get("data_hex").and_then(Json::as_str),
            Some("0BB8")
        );
        assert_eq!(dids[0].get("sqlite_known"), Some(&Json::Bool(true)));
        assert_eq!(dids[0].get("sqlite_rows").and_then(Json::as_f64), Some(1.0));
        assert_eq!(
            dids[0].get("sqlite_name").and_then(Json::as_str),
            Some("Engine speed")
        );
        let dtcs = value
            .get("positive_dtcs")
            .and_then(Json::as_array)
            .expect("positive_dtcs");
        assert_eq!(dtcs.len(), 1);
        assert_eq!(dtcs[0].get("code").and_then(Json::as_str), Some("P0100"));
        assert_eq!(
            dtcs[0].get("full_code").and_then(Json::as_str),
            Some("P010000")
        );
        assert_eq!(dtcs[0].get("status").and_then(Json::as_str), Some("0x24"));
        assert_eq!(dtcs[0].get("sqlite_known"), Some(&Json::Bool(true)));
        assert_eq!(dtcs[0].get("sqlite_rows").and_then(Json::as_f64), Some(1.0));
        let nrcs = value.get("nrc").and_then(Json::as_array).expect("nrc");
        assert_eq!(nrcs.len(), 1);
        assert_eq!(nrcs[0].get("service").and_then(Json::as_str), Some("0x22"));
        assert_eq!(nrcs[0].get("code").and_then(Json::as_str), Some("0x31"));
        assert_eq!(nrcs[0].get("did").and_then(Json::as_str), Some("F190"));
        assert_eq!(nrcs[0].get("matched_request"), Some(&Json::Bool(true)));
        assert_eq!(nrcs[0].get("did_sqlite_known"), Some(&Json::Bool(false)));

        // Read-only proof: neither DB nor session file changed size/mtime.
        let db_meta_after = std::fs::metadata(&db_path).unwrap();
        assert_eq!(db_meta_after.len(), db_len_before);
        assert_eq!(db_meta_after.modified().unwrap(), db_mod_before);
        let session_meta_after = std::fs::metadata(&session_path).unwrap();
        assert_eq!(session_meta_after.len(), session_len_before);
        assert_eq!(session_meta_after.modified().unwrap(), session_mod_before);

        // Missing argument / missing session file errors are clear.
        let mut parsed = test_parsed(SafetyMode::Simulation);
        parsed.args = vec!["verify-session".into()];
        let err = run(&parsed).unwrap_err();
        assert!(matches!(err, Error::Protocol(_)), "{err:?}");
        assert!(err.to_string().contains("missing session"), "{err}");
        parsed.args = vec![
            "verify-session".into(),
            dir.join("missing.jsonl").to_string_lossy().into_owned(),
        ];
        let err = run(&parsed).unwrap_err();
        assert!(matches!(err, Error::Io(_)), "{err:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn mini_unified_fixture() -> String {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../openlaunch-core/tests/fixtures/unified_mini.sqlite")
            .to_string_lossy()
            .into_owned()
    }

    #[test]
    fn from_db_flag_parses_without_breaking_other_args() {
        let parsed = parse_cli(&[
            "scan",
            "vag",
            "--from-db",
            "--unified-db",
            "/tmp/example.sqlite",
        ])
        .unwrap();
        assert!(parsed.from_db);
        assert_eq!(
            parsed.args,
            vec!["scan".to_string(), "vag".to_string()]
        );
        assert_eq!(parsed.unified_db.as_deref(), Some("/tmp/example.sqlite"));
        let plain = parse_cli(&["scan", "vag"]).unwrap();
        assert!(!plain.from_db);
    }

    #[test]
    fn from_db_scan_fixture_vag_alfa_renault_and_readonly() {
        let fixture = mini_unified_fixture();
        let meta_before = std::fs::metadata(&fixture).unwrap();
        let (len_before, mod_before) = (meta_before.len(), meta_before.modified().unwrap());

        let parsed = parse_cli(&[
            "scan", "vag", "--from-db", "--unified-db", &fixture,
        ])
        .unwrap();
        let value = json::parse(&run(&parsed).unwrap()).expect("scan JSON");
        assert_eq!(value.get("command").and_then(Json::as_str), Some("scan"));
        assert_eq!(value.get("brand").and_then(Json::as_str), Some("vag"));
        assert_eq!(
            value.get("brand_profile").and_then(Json::as_str),
            Some("vag")
        );
        assert_eq!(
            value.get("topology_source").and_then(Json::as_str),
            Some("unified_db")
        );
        assert_eq!(value.get("vehicle_verified"), Some(&Json::Bool(false)));
        assert_eq!(
            value.get("topology_count").and_then(Json::as_f64),
            Some(1.0)
        );
        assert_eq!(value.get("responded").and_then(Json::as_f64), Some(1.0));
        let ecus = value.get("ecus").and_then(Json::as_array).unwrap();
        assert_eq!(ecus.len(), 1);
        assert_eq!(
            ecus[0].get("name").and_then(Json::as_str),
            Some("Gateway")
        );
        assert_eq!(
            ecus[0].get("request_id").and_then(Json::as_str),
            Some("0x710")
        );
        assert_eq!(
            ecus[0].get("response_id").and_then(Json::as_str),
            Some("0x77A")
        );
        assert_eq!(ecus[0].get("online"), Some(&Json::Bool(true)));
        assert_eq!(
            ecus[0].get("vehicle_verified"),
            Some(&Json::Bool(false))
        );
        let dtcs = ecus[0].get("dtcs").and_then(Json::as_array).unwrap();
        assert_eq!(dtcs.len(), 2);
        for dtc in dtcs {
            let tr = dtc
                .get("description_tr")
                .and_then(Json::as_str)
                .expect("description_tr");
            assert!(!tr.trim().is_empty(), "empty description_tr: {dtc:?}");
            assert!(dtc.get("failure_type").is_some());
            assert!(dtc.get("failure_type_name").is_some());
        }
        let modules = value.get("modules").and_then(Json::as_array).unwrap();
        assert_eq!(modules, ecus);

        // Alfa alias resolves to the fiat profile but queries the DB with
        // the raw alias, preserving 29-bit FCA request/response ids.
        let parsed = parse_cli(&[
            "scan", "alfa", "--from-db", "--unified-db", &fixture,
        ])
        .unwrap();
        let value = json::parse(&run(&parsed).unwrap()).expect("scan alfa JSON");
        assert_eq!(value.get("brand").and_then(Json::as_str), Some("alfa"));
        assert_eq!(
            value.get("brand_profile").and_then(Json::as_str),
            Some("fiat")
        );
        let ecus = value.get("ecus").and_then(Json::as_array).unwrap();
        assert_eq!(ecus.len(), 1);
        assert_eq!(
            ecus[0].get("request_id").and_then(Json::as_str),
            Some("0x18DA10F1")
        );
        assert_eq!(
            ecus[0].get("response_id").and_then(Json::as_str),
            Some("0x18DAF110")
        );
        assert_eq!(
            ecus[0].get("tx_id").and_then(Json::as_f64),
            Some(0x18DA10F1u32 as f64)
        );
        assert_eq!(
            ecus[0].get("rx_id").and_then(Json::as_f64),
            Some(0x18DAF110u32 as f64)
        );
        assert_eq!(
            ecus[0].get("addressing").and_then(Json::as_str),
            Some("29bit")
        );
        assert_eq!(ecus[0].get("online"), Some(&Json::Bool(true)));
        assert_eq!(ecus[0].get("vehicle_verified"), Some(&Json::Bool(false)));
        assert!(!ecus[0]
            .get("dtcs")
            .and_then(Json::as_array)
            .unwrap()
            .is_empty());

        // Renault has two fixture rows including the non-+8 0x745/0x765 pair.
        let parsed = parse_cli(&[
            "scan", "renault", "--from-db", "--unified-db", &fixture,
        ])
        .unwrap();
        let value = json::parse(&run(&parsed).unwrap()).expect("scan renault JSON");
        let ecus = value.get("ecus").and_then(Json::as_array).unwrap();
        assert_eq!(ecus.len(), 2);
        assert_eq!(value.get("responded").and_then(Json::as_f64), Some(2.0));
        assert!(ecus.iter().all(|e| e.get("online") == Some(&Json::Bool(true))));
        assert!(ecus.iter().any(|e| {
            e.get("request_id").and_then(Json::as_str) == Some("0x745")
                && e.get("response_id").and_then(Json::as_str) == Some("0x765")
        }));

        // RealReadOnly with no explicit transport still uses the read-only
        // simulation responder (0x10 01 / 0x19 02 / 0x22 F190 only).
        let parsed = parse_cli(&[
            "scan", "vag", "--from-db", "--mode", "real", "--unified-db", &fixture,
        ])
        .unwrap();
        let value = json::parse(&run(&parsed).unwrap()).expect("scan real JSON");
        assert_eq!(value.get("mode").and_then(Json::as_str), Some("real"));
        assert_eq!(value.get("responded").and_then(Json::as_f64), Some(1.0));

        // Missing DB and empty topology errors are clear.
        let parsed = parse_cli(&[
            "scan", "vag", "--from-db", "--unified-db", "/nonexistent-openlaunch.sqlite",
        ])
        .unwrap();
        let err = run(&parsed).unwrap_err();
        assert!(
            err.to_string().contains("unified SQLite database not found"),
            "{err}"
        );
        let parsed = parse_cli(&[
            "scan", "dacia", "--from-db", "--unified-db", &fixture,
        ])
        .unwrap();
        let err = run(&parsed).unwrap_err();
        assert!(
            err.to_string().contains("no ECU topology for brand 'dacia'"),
            "{err}"
        );

        // Read-only proof: fixture DB size/mtime unchanged.
        let meta_after = std::fs::metadata(&fixture).unwrap();
        assert_eq!(meta_after.len(), len_before);
        assert_eq!(meta_after.modified().unwrap(), mod_before);
    }

    #[test]
    fn from_db_health_fixture_and_html() {
        let fixture = mini_unified_fixture();
        let meta_before = std::fs::metadata(&fixture).unwrap();
        let (len_before, mod_before) = (meta_before.len(), meta_before.modified().unwrap());

        let parsed = parse_cli(&[
            "health", "vag", "--from-db", "--unified-db", &fixture,
        ])
        .unwrap();
        let out = run(&parsed).unwrap();
        let value = json::parse(&out).expect("health JSON");
        for key in [
            "command",
            "brand",
            "brand_profile",
            "brand_display",
            "mode",
            "provenance",
            "unconfirmed",
            "generated_at_ms",
            "overall",
            "summary",
            "modules",
            "topology_source",
            "vehicle_verified",
            "obd",
            "obd_error",
            "imported",
            "oem",
            "unified",
            "stale_data_warning",
        ] {
            assert!(value.get(key).is_some(), "missing key {key}: {out}");
        }
        assert_eq!(value.get("command").and_then(Json::as_str), Some("health"));
        assert_eq!(value.get("brand").and_then(Json::as_str), Some("vag"));
        assert_eq!(
            value.get("brand_profile").and_then(Json::as_str),
            Some("vag")
        );
        assert_eq!(
            value.get("brand_display").and_then(Json::as_str),
            Some("Volkswagen Group (VAG)")
        );
        assert_eq!(
            value.get("topology_source").and_then(Json::as_str),
            Some("unified_db")
        );
        assert_eq!(value.get("vehicle_verified"), Some(&Json::Bool(false)));
        assert_eq!(value.get("overall").and_then(Json::as_str), Some("faults"));
        assert_eq!(value.get("obd"), Some(&Json::Null));
        assert_eq!(value.get("imported"), Some(&Json::Null));
        assert_eq!(value.get("oem"), Some(&Json::Null));
        let summary = value.get("summary").unwrap();
        assert_eq!(
            summary.get("modules_total").and_then(Json::as_f64),
            Some(1.0)
        );
        assert_eq!(
            summary.get("modules_online").and_then(Json::as_f64),
            Some(1.0)
        );
        assert_eq!(
            summary.get("uds_dtc_count").and_then(Json::as_f64),
            Some(2.0)
        );
        let modules = value.get("modules").and_then(Json::as_array).unwrap();
        assert_eq!(modules.len(), 1);
        assert_eq!(
            modules[0].get("name").and_then(Json::as_str),
            Some("Gateway")
        );
        assert_eq!(
            modules[0].get("request_id").and_then(Json::as_str),
            Some("0x710")
        );
        assert_eq!(
            modules[0].get("response_id").and_then(Json::as_str),
            Some("0x77A")
        );
        assert_eq!(modules[0].get("online"), Some(&Json::Bool(true)));
        assert_eq!(modules[0].get("vehicle_verified"), Some(&Json::Bool(false)));
        let dtcs = modules[0].get("dtcs").and_then(Json::as_array).unwrap();
        assert_eq!(dtcs.len(), 2);
        for dtc in dtcs {
            let tr = dtc
                .get("description_tr")
                .and_then(Json::as_str)
                .expect("description_tr");
            assert!(!tr.trim().is_empty(), "empty description_tr: {dtc:?}");
        }

        // Alfa alias keeps raw brand + fiat profile and 29-bit module ids.
        let parsed = parse_cli(&[
            "health", "alfa", "--from-db", "--unified-db", &fixture,
        ])
        .unwrap();
        let value = json::parse(&run(&parsed).unwrap()).expect("health alfa JSON");
        assert_eq!(value.get("brand").and_then(Json::as_str), Some("alfa"));
        assert_eq!(
            value.get("brand_profile").and_then(Json::as_str),
            Some("fiat")
        );
        let modules = value.get("modules").and_then(Json::as_array).unwrap();
        assert_eq!(
            modules[0].get("request_id").and_then(Json::as_str),
            Some("0x18DA10F1")
        );
        assert_eq!(
            modules[0].get("response_id").and_then(Json::as_str),
            Some("0x18DAF110")
        );

        // Optional output path and --html render without panicking.
        let dir = unique_tmp_dir("from-db-health");
        std::fs::create_dir_all(&dir).unwrap();
        let out_path = dir.join("health.json");
        let html_path = dir.join("health.html");
        let parsed = parse_cli(&[
            "health",
            "renault",
            "--from-db",
            "--unified-db",
            &fixture,
            "--html",
            html_path.to_str().unwrap(),
            out_path.to_str().unwrap(),
        ])
        .unwrap();
        let out = run(&parsed).unwrap();
        assert_eq!(std::fs::read_to_string(&out_path).unwrap().trim(), out);
        let html = std::fs::read_to_string(&html_path).unwrap();
        assert!(html.contains("<!DOCTYPE html>"));
        assert!(html.contains("unified_db"));
        let value = json::parse(&out).unwrap();
        let modules = value.get("modules").and_then(Json::as_array).unwrap();
        assert_eq!(modules.len(), 2);
        let _ = std::fs::remove_dir_all(&dir);

        let meta_after = std::fs::metadata(&fixture).unwrap();
        assert_eq!(meta_after.len(), len_before);
        assert_eq!(meta_after.modified().unwrap(), mod_before);
    }

    fn live_db_fixture_copy(label: &str) -> (std::path::PathBuf, std::path::PathBuf) {
        let dir = unique_tmp_dir(label);
        std::fs::create_dir_all(&dir).expect("create temp dir");
        let fixture = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../openlaunch-core/tests/fixtures/unified_mini.sqlite");
        let db_path = dir.join("unified_mini.sqlite");
        std::fs::copy(&fixture, &db_path).expect("copy unified_mini.sqlite fixture");
        (dir, db_path)
    }

    fn live_db_exec(db_path: &std::path::Path, sql: &str) {
        let status = std::process::Command::new("python3")
            .arg("-c")
            .arg(
                "import sqlite3, sys; conn = sqlite3.connect(sys.argv[1]); \
                 conn.executescript(sys.argv[2]); conn.commit(); conn.close()",
            )
            .arg(db_path)
            .arg(sql)
            .status()
            .expect("run python3 sqlite helper");
        assert!(status.success(), "sqlite fixture update failed");
    }

    #[test]
    fn live_db_flag_parsing_validates_ecu_tx_rx() {
        let parsed = parse_cli(&[
            "live-db",
            "alfa",
            "221000",
            "--ecu-tx",
            "18DA10F1",
            "--ecu-rx",
            "18DAF110",
        ])
        .expect("parse live-db flags");
        assert_eq!(parsed.ecu_tx, Some(0x18DA_10F1));
        assert_eq!(parsed.ecu_rx, Some(0x18DA_F110));
        assert_eq!(
            parsed.args,
            vec![
                "live-db".to_string(),
                "alfa".to_string(),
                "221000".to_string()
            ]
        );
        assert_eq!(parsed.mode, SafetyMode::Simulation);

        let zero_x = parse_cli(&[
            "live-db",
            "renault",
            "2002",
            "--ecu-tx",
            "0x7E0",
            "--ecu-rx",
            "0x7E8",
        ])
        .expect("parse 0x ids");
        assert_eq!(zero_x.ecu_tx, Some(0x7E0));
        assert_eq!(zero_x.ecu_rx, Some(0x7E8));

        for flag in ["--ecu-tx", "--ecu-rx"] {
            let err = parse_cli(&["live-db", "renault", "2002", flag, "20000000"])
                .err()
                .expect("reject >29-bit id");
            assert!(matches!(err, Error::Protocol(_)), "{err:?}");
            assert!(err.to_string().contains("0x1FFFFFFF"), "{err}");
        }
        let err = parse_cli(&["live-db", "renault", "2002", "--ecu-tx"])
            .err()
            .expect("missing value");
        assert!(
            err.to_string().contains("missing value for --ecu-tx"),
            "{err}"
        );
    }

    #[test]
    fn live_db_cli_decodes_did_from_fixture_db() {
        let (dir, db_path) = live_db_fixture_copy("live-db-coolant");
        live_db_exec(
            &db_path,
            "INSERT INTO dids_pids(kind, identifier, name, description, brand, unit, formula, \
             source, confidence, vehicle_verified) \
             VALUES ('test_did', '2002', 'Coolant temperature', 'Engine coolant', 'renault', \
             '°C', 'A-40', 'test-fixture', 'imported_unverified', 0); \
             INSERT INTO dids_pids(kind, identifier, name, description, brand, unit, formula, \
             source, confidence, vehicle_verified) \
             VALUES ('kwp_test_pid', '61', 'Battery health', 'KWP local id', 'renault', \
             '%', '(A*256+B)/100', 'test-fixture', 'imported_unverified', 0);",
        );
        let mut parsed = test_parsed(SafetyMode::Simulation);
        parsed.interval_ms = 0;
        parsed.unified_db = Some(db_path.to_string_lossy().into_owned());
        parsed.args = vec!["live-db".into(), "renault".into(), "2002".into()];
        let out = run(&parsed).expect("live-db coolant");
        let value = json::parse(&out).expect("live-db JSON");
        assert_eq!(
            value.get("command").and_then(Json::as_str),
            Some("live-db")
        );
        assert_eq!(
            value.get("brand").and_then(Json::as_str),
            Some("renault")
        );
        assert_eq!(value.get("query").and_then(Json::as_str), Some("2002"));
        assert_eq!(value.get("kind").and_then(Json::as_str), Some("test_did"));
        assert_eq!(
            value.get("identifier").and_then(Json::as_str),
            Some("2002")
        );
        assert_eq!(
            value.get("name").and_then(Json::as_str),
            Some("Coolant temperature")
        );
        assert_eq!(
            value.get("description").and_then(Json::as_str),
            Some("Engine coolant")
        );
        assert_eq!(value.get("did").and_then(Json::as_str), Some("0x2002"));
        assert_eq!(value.get("protocol").and_then(Json::as_str), Some("UDS"));
        assert_eq!(value.get("service").and_then(Json::as_str), Some("0x22"));
        assert_eq!(
            value.get("service_hex").and_then(Json::as_str),
            Some("222002")
        );
        assert_eq!(
            value.get("request_id").and_then(Json::as_str),
            Some("0x7E0")
        );
        assert_eq!(
            value.get("response_id").and_then(Json::as_str),
            Some("0x7E8")
        );
        assert_eq!(value.get("ecu_tx").and_then(Json::as_f64), Some(2016.0));
        assert_eq!(value.get("ecu_rx").and_then(Json::as_f64), Some(2024.0));
        assert_eq!(
            value.get("ecu_name").and_then(Json::as_str),
            Some("Engine")
        );
        assert_eq!(
            value.get("addressing").and_then(Json::as_str),
            Some("11bit")
        );
        assert_eq!(value.get("unit").and_then(Json::as_str), Some("°C"));
        assert_eq!(value.get("formula").and_then(Json::as_str), Some("A-40"));
        assert_eq!(
            value.get("source").and_then(Json::as_str),
            Some("test-fixture")
        );
        assert_eq!(
            value.get("confidence").and_then(Json::as_str),
            Some("imported_unverified")
        );
        assert_eq!(
            value.get("license").and_then(Json::as_str),
            Some("unspecified")
        );
        assert_eq!(value.get("vehicle_verified"), Some(&Json::Bool(false)));
        assert_eq!(value.get("read_only"), Some(&Json::Bool(true)));
        assert_eq!(value.get("raw").and_then(Json::as_str), Some("81"));
        assert_eq!(value.get("value").and_then(Json::as_f64), Some(89.0));
        assert_eq!(value.get("text").and_then(Json::as_str), Some("89"));
        let samples = value
            .get("samples")
            .and_then(Json::as_array)
            .expect("samples");
        assert_eq!(samples.len(), 1);
        let sample = &samples[0];
        assert_eq!(sample.get("raw").and_then(Json::as_str), Some("81"));
        assert_eq!(
            sample.get("response").and_then(Json::as_str),
            Some("62200281")
        );
        assert_eq!(sample.get("value").and_then(Json::as_f64), Some(89.0));
        assert_eq!(sample.get("unit").and_then(Json::as_str), Some("°C"));
        assert_eq!(sample.get("text").and_then(Json::as_str), Some("89"));
        assert_eq!(sample.get("formula").and_then(Json::as_str), Some("A-40"));
        assert!(sample.get("formula_error").is_none());

        // Text query resolves the same row via name match.
        parsed.args = vec!["live-db".into(), "renault".into(), "Coolant".into()];
        let out = run(&parsed).expect("live-db text query");
        let value = json::parse(&out).expect("live-db text query JSON");
        assert_eq!(value.get("query").and_then(Json::as_str), Some("Coolant"));
        assert_eq!(
            value.get("identifier").and_then(Json::as_str),
            Some("2002")
        );
        assert_eq!(value.get("value").and_then(Json::as_f64), Some(89.0));

        // Explicit --ecu-tx / --ecu-rx override (matching topology pair).
        parsed.ecu_tx = Some(0x7E0);
        parsed.ecu_rx = Some(0x7E8);
        parsed.args = vec!["live-db".into(), "renault".into(), "2002".into()];
        let out = run(&parsed).expect("live-db ecu override");
        let value = json::parse(&out).expect("ecu override JSON");
        assert_eq!(
            value.get("request_id").and_then(Json::as_str),
            Some("0x7E0")
        );
        assert_eq!(
            value.get("response_id").and_then(Json::as_str),
            Some("0x7E8")
        );
        assert_eq!(value.get("ecu_tx").and_then(Json::as_f64), Some(2016.0));
        assert_eq!(value.get("ecu_rx").and_then(Json::as_f64), Some(2024.0));
        assert_eq!(
            value.get("ecu_name").and_then(Json::as_str),
            Some("Engine")
        );
        assert_eq!(value.get("value").and_then(Json::as_f64), Some(89.0));

        // Explicit non-topology pair works in sim via MappedSimTransport.
        parsed.ecu_tx = Some(0x7E2);
        parsed.ecu_rx = Some(0x7EA);
        let out = run(&parsed).expect("live-db mapped ecu override");
        let value = json::parse(&out).expect("mapped override JSON");
        assert_eq!(
            value.get("request_id").and_then(Json::as_str),
            Some("0x7E2")
        );
        assert_eq!(
            value.get("response_id").and_then(Json::as_str),
            Some("0x7EA")
        );
        assert_eq!(value.get("value").and_then(Json::as_f64), Some(89.0));

        // Multiple samples drift like the simulator tick (129, 130 -> 89, 90).
        parsed.ecu_tx = None;
        parsed.ecu_rx = None;
        parsed.args = vec![
            "live-db".into(),
            "renault".into(),
            "2002".into(),
            "2".into(),
        ];
        let out = run(&parsed).expect("live-db two samples");
        let value = json::parse(&out).expect("two samples JSON");
        let samples = value
            .get("samples")
            .and_then(Json::as_array)
            .expect("samples");
        assert_eq!(samples.len(), 2);
        assert_eq!(samples[0].get("value").and_then(Json::as_f64), Some(89.0));
        assert_eq!(samples[1].get("value").and_then(Json::as_f64), Some(90.0));

        // KWP 2-hex local id end-to-end via the simulator (0x21 0x61).
        parsed.args = vec!["live-db".into(), "renault".into(), "61".into()];
        let out = run(&parsed).expect("live-db kwp");
        let value = json::parse(&out).expect("kwp JSON");
        assert_eq!(value.get("protocol").and_then(Json::as_str), Some("KWP"));
        assert_eq!(value.get("service").and_then(Json::as_str), Some("0x21"));
        assert_eq!(
            value.get("service_hex").and_then(Json::as_str),
            Some("2161")
        );
        assert_eq!(value.get("did").and_then(Json::as_str), Some("0x61"));
        assert_eq!(
            value.get("local_id").and_then(Json::as_str),
            Some("0x61")
        );
        assert_eq!(value.get("raw").and_then(Json::as_str), Some("1F3B"));
        assert_eq!(value.get("value").and_then(Json::as_f64), Some(79.95));
        assert_eq!(value.get("text").and_then(Json::as_str), Some("79.95"));
        let samples = value
            .get("samples")
            .and_then(Json::as_array)
            .expect("kwp samples");
        assert_eq!(
            samples[0].get("response").and_then(Json::as_str),
            Some("61611F3B")
        );

        // Error paths: missing query, unknown row, missing DB, rx without tx.
        parsed.args = vec!["live-db".into(), "renault".into()];
        let err = run(&parsed).expect_err("missing query");
        assert!(err.to_string().contains("missing query_or_did"), "{err}");
        parsed.args = vec!["live-db".into(), "renault".into(), "does-not-exist".into()];
        let err = run(&parsed).expect_err("no matching row");
        assert!(
            err.to_string()
                .contains("no DID/PID record for brand 'renault'"),
            "{err}"
        );
        parsed.ecu_rx = Some(0x7E8);
        parsed.args = vec!["live-db".into(), "renault".into(), "2002".into()];
        let err = run(&parsed).expect_err("rx without tx");
        assert!(err.to_string().contains("--ecu-rx requires --ecu-tx"), "{err}");
        parsed.ecu_rx = None;
        let saved_db = parsed.unified_db.take();
        parsed.unified_db = Some(
            dir.join("missing-unified.sqlite")
                .to_string_lossy()
                .into_owned(),
        );
        let err = run(&parsed).expect_err("missing db");
        assert!(matches!(err, Error::Protocol(_)), "{err:?}");
        assert!(
            err.to_string().contains("unified SQLite database not found"),
            "{err}"
        );
        parsed.unified_db = saved_db;
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn live_db_request_builders_and_ecu_resolution() {
        let (dir, db_path) = live_db_fixture_copy("live-db-29bit");
        live_db_exec(
            &db_path,
            "INSERT INTO dids_pids(kind, identifier, name, brand, header, unit, formula, \
             source, confidence, vehicle_verified) \
             VALUES ('alfa_carscanner_pid', 'DA10F1:221000:34', 'Motor rpm', 'alfaromeo', \
             'DA10F1', 'rpm', '((A*256)+B)/4', 'test-fixture', 'imported_unverified', 0); \
             INSERT INTO dids_pids(kind, identifier, name, brand, header, unit, formula, \
             source, confidence, vehicle_verified) \
             VALUES ('renault_studio_did', 'ABS_ESC_BOSCH9:F190', 'VIN ABS', 'renault', \
             'F190', NULL, NULL, 'test-fixture', 'imported_unverified', 0);",
        );
        let db = UnifiedDb::open_read_only(&db_path).expect("open fixture");
        let alfa_rows = db
            .live_dids_for_brand("alfa", "221000", 25)
            .expect("alfa rows");
        assert_eq!(alfa_rows.len(), 1);
        let request = build_live_db_request("221000", &alfa_rows[0]).expect("29bit request");
        assert_eq!(request.protocol, "UDS");
        assert_eq!(request.service, 0x22);
        assert_eq!(request.identifier, 0x1000);
        assert_eq!(request.payload, vec![0x22, 0x10, 0x00]);
        assert_eq!(request.did_label(), "0x1000");
        // Text query extracts the 22xxxx token from the identifier.
        let text_request =
            build_live_db_request("Motor rpm", &alfa_rows[0]).expect("text request");
        assert_eq!(text_request, request);
        let profile = live_db_profile("alfa");
        let (tx, rx, ecu_name) = resolve_live_db_ecu(&db, "alfa", &alfa_rows[0], &request, profile)
            .expect("resolve alfa ecu");
        assert_eq!((tx, rx), (0x18DA_10F1, 0x18DA_F110));
        assert_eq!(ecu_name, "Engine");
        let response_data = live_db_response_data(&request, &[0x62, 0x10, 0x00, 0x0B, 0xB8])
            .expect("uds response");
        assert_eq!(response_data, vec![0x0B, 0xB8]);
        let decoded = decode_live_data(&response_data, Some("((A*256)+B)/4"), Some("rpm"));
        assert_eq!(decoded.value, Some(750.0));
        assert_eq!(decoded.text, "750");
        assert_eq!(decoded.unit.as_deref(), Some("rpm"));
        assert!(decoded.formula_error.is_none());
        assert!(live_db_response_data(&request, &[0x62, 0x10, 0x01, 0x00]).is_err());
        assert!(live_db_response_data(&request, &[0x7F, 0x22, 0x31]).is_err());

        // A 4-hex header like F190 is a DID, not a CAN id; it must fall back
        // to topology resolution instead of selecting CAN id 0xF190.
        let f190_rows = db
            .live_dids_for_brand("renault", "ABS_ESC_BOSCH9:F190", 25)
            .expect("f190 rows");
        assert_eq!(f190_rows.len(), 1);
        let f190_request = build_live_db_request("ABS_ESC_BOSCH9:F190", &f190_rows[0])
            .expect("F190 request");
        assert_eq!(f190_request.payload, vec![0x22, 0xF1, 0x90]);
        let renault_profile = live_db_profile("renault");
        let (tx, rx, ecu_name) =
            resolve_live_db_ecu(&db, "renault", &f190_rows[0], &f190_request, renault_profile)
                .expect("resolve F190 fallback");
        assert_eq!((tx, rx), (0x7E0, 0x7E8));
        assert_eq!(ecu_name, "Engine");
        assert!(!live_row_header_ids(&f190_rows[0]).contains(&0xF190));

        // KWP 2-hex local id request + response decode.
        let kwp_row = LiveDidRow {
            kind: "kwp_pid".into(),
            identifier: "61".into(),
            name: Some("Battery health".into()),
            description: None,
            brand: "renault".into(),
            header: None,
            ecu: None,
            unit: Some("%".into()),
            formula: Some("(A*256+B)/100".into()),
            min_value: None,
            max_value: None,
            extra: "{}".into(),
            source: "test-fixture".into(),
            license: "unspecified".into(),
            confidence: "imported_unverified".into(),
            vehicle_verified: false,
        };
        let kwp_request = build_live_db_request("61", &kwp_row).expect("kwp request");
        assert_eq!(kwp_request.protocol, "KWP");
        assert_eq!(kwp_request.service, 0x21);
        assert_eq!(kwp_request.payload, vec![0x21, 0x61]);
        assert_eq!(kwp_request.did_label(), "0x61");
        let kwp_data = live_db_response_data(&kwp_request, &[0x61, 0x61, 0x1F, 0x3B])
            .expect("kwp response");
        assert_eq!(kwp_data, vec![0x1F, 0x3B]);
        let kwp_decoded =
            decode_live_data(&kwp_data, kwp_row.formula.as_deref(), kwp_row.unit.as_deref());
        assert_eq!(kwp_decoded.value, Some(79.95));
        assert_eq!(kwp_decoded.text, "79.95");
        assert_eq!(kwp_decoded.unit.as_deref(), Some("%"));
        assert!(live_db_response_data(&kwp_request, &[0x61, 0x62, 0x00]).is_err());

        // Unknown identifier with no hex token errors cleanly.
        let mut text_row = kwp_row;
        text_row.identifier = "NO_HEX_HERE".into();
        let err = build_live_db_request("engine speed", &text_row).expect_err("no hex token");
        assert!(
            err.to_string()
                .contains("cannot determine DID/PID hex from identifier"),
            "{err}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn live_db_json_formula_row_and_decode_kinds() {
        let (dir, db_path) = live_db_fixture_copy("live-db-json-formula");
        live_db_exec(
            &db_path,
            "INSERT INTO dids_pids(kind, identifier, name, brand, unit, formula, \
             source, confidence, vehicle_verified) \
             VALUES ('test_did', '2001', 'Engine speed typed', 'renault', NULL, \
             '{\"kind\":\"uint16_be\",\"scale\":0.125,\"unit\":\"rpm\"}', \
             'test-fixture', 'imported_unverified', 0);",
        );
        let mut parsed = test_parsed(SafetyMode::Simulation);
        parsed.interval_ms = 0;
        parsed.unified_db = Some(db_path.to_string_lossy().into_owned());
        parsed.args = vec!["live-db".into(), "renault".into(), "2001".into()];
        let out = run(&parsed).expect("live-db json formula");
        let value = json::parse(&out).expect("json formula JSON");
        // Sim DID 0x2001 = 780*4 = 3120 = 0x0C30 -> *0.125 = 390 rpm.
        assert_eq!(value.get("raw").and_then(Json::as_str), Some("0C30"));
        assert_eq!(value.get("value").and_then(Json::as_f64), Some(390.0));
        assert_eq!(value.get("unit").and_then(Json::as_str), Some("rpm"));
        let samples = value
            .get("samples")
            .and_then(Json::as_array)
            .expect("samples");
        assert_eq!(samples.len(), 1);
        assert_eq!(samples[0].get("unit").and_then(Json::as_str), Some("rpm"));
        assert_eq!(samples[0].get("text").and_then(Json::as_str), Some("390"));
        assert!(samples[0].get("formula_error").is_none());
        let formula = value
            .get("formula")
            .and_then(Json::as_str)
            .expect("formula");
        assert!(formula.contains("\"kind\":\"uint16_be\""), "{formula}");

        // Direct decoder coverage for JSON kinds and graceful errors.
        let uint8 = decode_live_data(
            &[0x7D],
            Some("{\"kind\":\"uint8\",\"offset\":-40,\"unit\":\"°C\"}"),
            None,
        );
        assert_eq!(uint8.value, Some(85.0));
        assert_eq!(uint8.unit.as_deref(), Some("°C"));
        let int16 = decode_live_data(
            &[0xFF, 0x9C],
            Some("{\"kind\":\"int16_be\",\"scale\":0.5}"),
            Some("V"),
        );
        assert_eq!(int16.value, Some(-50.0));
        assert_eq!(int16.unit.as_deref(), Some("V"));
        let bytes = decode_live_data(&[0xDE, 0xAD], Some("{\"kind\":\"bytes\"}"), None);
        assert_eq!(bytes.value, None);
        assert_eq!(bytes.text, "DEAD");
        let hex_kind = decode_live_data(&[0xBE, 0xEF], Some("{\"kind\":\"hex\"}"), None);
        assert_eq!(hex_kind.text, "BEEF");
        let ascii = decode_live_data(
            b"VIN123  \0",
            Some("{\"kind\":\"ascii\",\"length\":17}"),
            None,
        );
        assert_eq!(ascii.value, None);
        assert_eq!(ascii.text, "VIN123");
        let boolean = decode_live_data(&[0x01], Some("{\"kind\":\"bool\"}"), None);
        assert_eq!(boolean.value, Some(1.0));
        assert_eq!(boolean.text, "true");
        let enum_value = decode_live_data(&[0x03], Some("{\"kind\":\"enum\"}"), None);
        assert_eq!(enum_value.value, Some(3.0));
        let unknown = decode_live_data(&[0x01], Some("{\"kind\":\"mystery\"}"), None);
        assert_eq!(unknown.value, None);
        assert!(unknown
            .formula_error
            .as_deref()
            .is_some_and(|err| err.contains("unsupported formula kind")));
        let invalid = decode_live_data(&[0x01], Some("{not json"), None);
        assert_eq!(invalid.value, None);
        assert_eq!(invalid.text, "01");
        assert!(invalid.formula_error.is_some());
        // Non-JSON Torque-style raw and key=value styles.
        let raw = decode_live_data(&[0x00, 0x80], Some("(raw * 0.5) + 1"), None);
        assert_eq!(raw.value, Some(65.0));
        let kv = decode_live_data(
            &[0x00, 0x64],
            Some("service=0x22; scale=1.0/4.0; offset=0"),
            None,
        );
        assert_eq!(kv.value, Some(25.0));
        let placeholder = decode_live_data(&[0x01, 0x2C], Some("uint16_be"), None);
        assert_eq!(placeholder.value, Some(300.0));

        // Unknown JSON kind at CLI level still emits raw + formula_error.
        live_db_exec(
            &db_path,
            "INSERT INTO dids_pids(kind, identifier, name, brand, unit, formula, \
             source, confidence, vehicle_verified) \
             VALUES ('test_did', '2002', 'Unknown formula', 'renault', 'x', \
             '{\"kind\":\"bogus\"}', 'test-fixture', 'imported_unverified', 0);",
        );
        parsed.args = vec!["live-db".into(), "renault".into(), "2002".into()];
        let out = run(&parsed).expect("unknown formula still returns raw JSON");
        let value = json::parse(&out).expect("unknown formula JSON");
        assert_eq!(value.get("raw").and_then(Json::as_str), Some("81"));
        assert_eq!(value.get("value"), Some(&Json::Null));
        let samples = value
            .get("samples")
            .and_then(Json::as_array)
            .expect("samples");
        assert!(samples[0]
            .get("formula_error")
            .and_then(Json::as_str)
            .is_some());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
