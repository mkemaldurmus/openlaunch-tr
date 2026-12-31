# Local Hidden Commands Audit (WP32 permanent scanner)

Read-only audit of embedded active diagnostic byte patterns in local `data/`
structured + source/doc files, cross-checked against `routines` and `proxi_coding`
in `data/openlaunch_unified.sqlite`.

## Machine-readable snapshot

- generated_at: 2026-12-31T00:17:35Z
- generated_at_epoch: 1798676255
- db_path: data/openlaunch_unified.sqlite
- db_mtime_ns: 1798676129166835807
- db_size_bytes: 2576891904
- routines_total: 179303
- proxi_coding_total: 109111
- routines_signature: 179303:16074872556:179303
- proxi_coding_signature: 109111:5952659716:109111
- routines_wp32: 236
- proxi_wp32: 167
- scanned_files: 138878
- scanned_bytes: 6335910800
- scanned_extensions: .c, .cpp, .csv, .dbc, .h, .js, .json, .jsonl, .kt, .lbl, .md, .ndjson, .py, .rs, .sql, .tab, .ts, .tsv, .txt, .xml, .yaml, .yml
- skipped_files: 0
- max_scanned_mtime_ns: 1798672455160853378
- pattern: \b(?:31|2E|2F|30|3B|AE)\s+[0-9A-F]{2}\s+[0-9A-F]{2}\b
- keyword_filter: dpf|fap|ima|injector|oil|bms|epb|egr|abs|bleed|proxi|sri|wiv|throttle|sas|actuator
- files_with_findings: 199
- findings_total: 3879
- unique_signatures: 459
- covered_findings: 2870
- uncovered_findings: 1009
- wp32_findings: 8
- wp32_uncovered_findings: 0
- audit_ok: false
- elapsed_s: 123.98

## Scope & method

- Structured data files (`.json`, `.jsonl`, `.ndjson`, `.csv`, `.tsv`, `.tab`, `.xml`, `.yaml`, `.yml`, `.dbc`, `.lbl`, `.sql`).
- Source/doc files (`.kt`, `.py`, `.c`, `.cpp`, `.h`, `.rs`, `.ts`, `.js`, `.md`, `.txt`).
- Excluded directories: `.venv`, `test_tools`, `.git`, `__pycache__`; no symlinks; no network access.
- A finding requires the 3-byte active diagnostic pattern (service `31|2E|2F|30|3B|AE` + two hex bytes) within ±400 bytes of a diagnostic keyword.
- Coverage cross-check searches `routines` (identifier/name/description/ecu/routine_id/options/procedure/extra) and `proxi_coding` (identifier/platform/scope/bit_mask/feature/values_json/notes/extra) for the same spaced sequence or compact 6-hex form.

## Findings by signature

| Signature | Keywords | Occurrences | Covered | Sample location |
|---|---|---:|---|---|
| `31 D9 01` | abs, ima | 87 | yes | `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MS450DS0.md:244` |
| `31 01 DF` | abs, actuator, bleed, ima, injector, oil, sas | 78 | yes | `data/staged/wp34_opel/extracted/psa_re_opel_platform_routines.json:879` |
| `3B 55 55` | abs, ima | 78 | NO | `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json:3839` |
| `30 C0 07` | abs | 60 | yes | `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MSS60.md:178` |
| `30 C7 07` | abs, ima | 60 | yes | `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MSS60.md:288` |
| `30 FB 00` | abs | 60 | yes | `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MSS60.md:151` |
| `30 FB 07` | abs | 60 | yes | `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MSS60.md:150` |
| `30 55 55` | ima | 56 | NO | `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json:3949` |
| `30 C4 07` | abs | 56 | yes | `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MSS60.md:180` |
| `30 EF 00` | abs | 56 | yes | `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MSS60.md:177` |
| `30 FA 00` | abs, ima | 56 | yes | `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MSS60.md:149` |
| `AE 02 00` | abs, actuator | 52 | yes | `data/staged/wp34_opel/extracted/opel_gm_gmlan_commands.json:501` |
| `30 16 07` | egr | 46 | yes | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/docs/history/spikes/2026-12-05-activations-tailgate.md:186` |
| `30 01 08` | abs, sas | 40 | yes | `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json:3586` |
| `30 80 1A` | oil | 40 | NO | `data/bmw/node-bmw-ref/ibus/bus-lib.txt:258` |
| `3B AD FF` | epb, ima, injector, oil | 38 | yes | `data/renault/wp19_deep_hunt/Renault_Studio/packages/core-uds/bench_simulator.ts:880` |
| `30 32 07` | abs, ima | 32 | yes | `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MSS60.md:130` |
| `30 B0 00` | abs | 32 | yes | `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MSS60.md:155` |
| `30 B0 07` | abs | 32 | yes | `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MSS60.md:154` |
| `30 C4 00` | abs | 32 | yes | `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MSS60.md:181` |
| `30 D3 00` | abs | 32 | yes | `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MSS60.md:147` |
| `30 D3 07` | abs | 32 | yes | `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MSS60.md:146` |
| `30 EF 07` | abs | 32 | yes | `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MSS60.md:176` |
| `30 FA 07` | abs | 32 | yes | `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MSS60.md:148` |
| `31 32 33` | abs, ima, throttle | 28 | NO | `data/global/sensei-caruspex/crates/caruspex-record/tests/fuzz.rs:71` |
| `31 55 55` | ima | 28 | NO | `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json:3883` |
| `2E 5F 84` | oil, sas | 27 | yes | `data/bmw/wp18_deep_hunt/klartext/crates/client/src/client.rs:935` |
| `31 01 11` | abs, bleed, throttle | 27 | yes | `data/staged/wp33_remaining_gaps/toyota_hkmc/extracted/toyota_gon7187_abs_bleed_routines.json:209` |
| `31 BA 00` | oil | 26 | yes | `data/gm/wp23_deep_hunt/Forbes-OpenHaldex-C6/src/CAN/CANID.h:68` |
| `30 03 07` | egr | 25 | yes | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/docs/history/spikes/2026-12-05-activations-tailgate.md:279` |
| `3B DA FF` | ima, injector, oil | 23 | yes | `data/hyundai/gds4all/decrypted_xef/keyvalue.xml:26300` |
| `30 06 FF` | abs | 22 | NO | `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json:3784` |
| `30 60 07` | egr | 22 | yes | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/docs/history/spikes/2026-12-05-activations-tailgate.md:189` |
| `30 91 01` | egr, ima, oil | 22 | yes | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/docs/api.md:711` |
| `31 02 11` | abs, bleed, throttle | 22 | yes | `data/staged/wp33_remaining_gaps/toyota_hkmc/extracted/toyota_gon7187_abs_bleed_routines.json:209` |
| `31 33 30` | egr | 22 | NO | `data/nissan/wp19_deep_hunt/nissan-qashqai-can-info/README.md:1022` |
| `30 06 07` | egr | 21 | yes | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/docs/history/spikes/2026-12-05-activations-tailgate.md:208` |
| `2E 5F F5` | abs, egr, ima, oil | 20 | yes | `data/bmw/ediabasx-docs-sgbd/docs/sgbd/D72VDA0A.md:109` |
| `30 0E 01` | egr, oil | 20 | yes | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/CHANGELOG.md:17` |
| `30 19 80` | oil | 20 | NO | `data/bmw/node-bmw-ref/ibus/bus-lib-full.txt:264` |
| `31 01 02` | abs, actuator, egr, epb, ima, injector, sas | 20 | yes | `data/bmw/wp18_deep_hunt/klartext/docs/superpowers/specs/2026-07-04-m11-svt-identification-design.md:103` |
| `31 33 35` | egr, throttle | 20 | NO | `data/nissan/wp19_deep_hunt/nissan-qashqai-can-info/README.md:1022` |
| `2E 60 06` | egr, ima | 18 | yes | `data/bmw/ediabasx-docs-sgbd/docs/sgbd/rem_20.md:63` |
| `2E 60 07` | egr, ima | 18 | yes | `data/bmw/ediabasx-docs-sgbd/docs/sgbd/rem_20.md:63` |
| `30 16 00` | abs, egr, sas | 18 | yes | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/docs/history/spikes/2026-12-05-activations-tailgate.md:24` |
| `30 36 32` | proxi | 18 | NO | `data/staged/wp33_remaining_gaps/renault_dacia/repos/ddt4all-5.6.0/ddt4all560/ecu.py:1404` |
| `30 45 01` | egr, oil | 18 | yes | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/CHANGELOG.md:23` |
| `31 31 35` | proxi | 18 | NO | `data/staged/wp33_remaining_gaps/renault_dacia/repos/ddt4all-5.6.0/ddt4all560/ecu.py:1404` |
| `31 36 52` | proxi | 18 | NO | `data/staged/wp33_remaining_gaps/renault_dacia/repos/ddt4all-5.6.0/ddt4all560/ecu.py:1404` |
| `2F 50 11` | dpf, ima, proxi | 17 | yes | `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json:3707` |
| `30 46 01` | egr, throttle | 17 | yes | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/docs/history/plans/2026-12-24-next-car-session.md:75` |
| `30 4C 01` | egr, throttle | 17 | yes | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/docs/history/plans/2026-12-24-next-car-session.md:75` |
| `30 4E 01` | throttle | 17 | yes | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/docs/history/plans/2026-12-24-next-car-session.md:75` |
| `31 03 70` | actuator | 17 | yes | `data/honda/honda-diagnostic-suite/hondascan/src/writerun.rs:16` |
| `2E 20 12` | abs, egr, ima | 16 | yes | `data/staged/wp33_remaining_gaps/toyota_hkmc/kaikozlov__ghidra_rh850/docs/security/fuzz-oracle-methodology.md:323` |
| `30 12 07` | actuator, egr | 16 | yes | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/docs/history/spikes/2026-12-05-activations-tailgate.md:144` |
| `31 01 F5` | dpf | 16 | yes | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/bmw_sgbd_service_hex_wp33.json:1094` |
| `30 01 01` | abs, egr, throttle | 15 | yes | `data/ev/ovms-vehicles/vehicle/OVMS.V3/components/vehicle_kiasoulev/src/ks_commands.cpp:76` |
| `30 02 C0` | oil | 15 | NO | `data/bmw/node-bmw-ref/ibus/bus-lib-full.txt:1370` |
| `30 05 06` | actuator, injector, oil | 15 | yes | `data/hyundai/wp23_deep_hunt/universal-diagnostic-tool/internal/ecu/defs/vaz-m154-r83.json:58` |
| `30 06 06` | actuator, oil | 15 | yes | `data/hyundai/wp23_deep_hunt/universal-diagnostic-tool/internal/ecu/defs/vaz-m154-r83.json:59` |
| `30 0E 07` | egr, oil | 15 | yes | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/policy/cases/telegram-cases.json:244` |
| `30 BF 02` | oil | 15 | NO | `data/bmw/node-bmw-ref/ibus/bus-lib.txt:262` |
| `30 D7 07` | ima | 15 | yes | `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MS450DS0.md:197` |
| `3B 6D 80` | oil | 15 | yes | `data/staged/wp34_opel/extracted/opel_gm_gmlan_commands.json:207` |
| `AE 10 00` | actuator, injector, oil | 15 | yes | `data/staged/wp34_opel/extracted/opel_gm_gmlan_commands.json:2814` |
| `2F 81 80` | abs | 14 | yes | `data/staged/wp34_opel/downloads/gminfo_resources/diagnostics/diagnosticsd_protocol.md:183` |
| `30 0E D0` | ima | 14 | NO | `data/staged/wp34_hkmc_coding/repos/hyundai-kia-gen5w-navi-firmware/.claude/memory/re_findings.md:24` |
| `31 30 32` | ima | 14 | NO | `data/staged/wp34_opel/downloads/gminfo_resources/evidence/session-logs/security_assessment_20DEC25.txt:708` |
| `31 33 21` | proxi | 14 | NO | `data/staged/wp33_remaining_gaps/renault_dacia/repos/ddt4all-5.6.0/ddt4all560/ecu.py:1406` |
| `31 34 33` | ima | 14 | NO | `data/staged/wp34_opel/downloads/gminfo_resources/evidence/session-logs/security_assessment_20DEC25.txt:708` |
| `31 39 09` | proxi | 14 | NO | `data/staged/wp33_remaining_gaps/renault_dacia/repos/ddt4all-5.6.0/ddt4all560/ecu.py:1406` |
| `31 4B 5A` | abs | 14 | NO | `data/global/sensei-caruspex/crates/caruspex-record/tests/fuzz.rs:71` |
| `3B 24 45` | ima, oil, sas | 14 | NO | `data/staged/wp34_vag/repos/pashokitsme-vagcan/research/.archive/clone-crypto.md:362` |
| `3B 9A 02` | epb, injector | 14 | yes | `data/hyundai/gds4all/decrypted_xef/keyvalue.xml:23171` |
| `30 01 07` | egr | 13 | yes | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/docs/history/spikes/2026-12-05-activations-tailgate.md:210` |
| `30 48 01` | egr, oil | 13 | yes | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/CHANGELOG.md:23` |
| `AE 03 00` | actuator | 13 | yes | `data/staged/wp34_opel/extracted/openlan_opel_family_crosslabel.json:2057` |
| `AE 11 00` | actuator, oil | 13 | yes | `data/staged/wp34_opel/extracted/openlan_opel_family_crosslabel.json:5107` |
| `30 21 02` | abs, bleed | 12 | yes | `data/staged/wp33_remaining_gaps/toyota_hkmc/extracted/toyota_gon7187_abs_bleed_routines.json:76` |
| `31 01 04` | abs, dpf | 12 | yes | `data/staged/wp34_opel/extracted/psa_re_opel_platform_routines.json:790` |
| `31 37 3A` | oil | 12 | NO | `data/bmw/node-bmw-ref/ibus/e53/log-e53-filter.txt:89` |
| `3B 00 11` | dpf, ima | 12 | NO | `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json:3685` |
| `3B 7E FE` | epb, ima, injector | 12 | yes | `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json:3566` |
| `2E 50 74` | bms | 11 | NO | `data/ev/ovms-vehicles/vehicle/OVMS.V3/components/vehicle_vwegolf/tests/test_cells.cpp:75` |
| `2E 74 2F` | bms | 11 | NO | `data/ev/ovms-vehicles/vehicle/OVMS.V3/components/vehicle_vwegolf/tests/test_cells.cpp:65` |
| `2E F0 03` | egr | 11 | yes | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/docs/history/spikes/2026-12-05-write-classes.md:164` |
| `2E F0 06` | egr | 11 | yes | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/docs/history/spikes/2026-12-05-write-classes.md:164` |
| `2E F0 60` | egr | 11 | yes | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/docs/history/spikes/2026-12-05-write-classes.md:164` |
| `2E FF 74` | bms | 11 | NO | `data/ev/ovms-vehicles/vehicle/OVMS.V3/components/vehicle_vwegolf/tests/test_cells.cpp:83` |
| `30 00 00` | actuator, bms, dpf, egr, ima, injector, oil | 11 | yes | `data/bmw/ediabasx-docs-sgbd/docs/sgbd/ARS_70.md:1534` |
| `31 01 F0` | abs, actuator, egr, ima, injector | 11 | yes | `data/bmw/wp18_deep_hunt/klartext/docs/superpowers/plans/2026-07-03-m8-service-function-engine.md:36` |
| `31 0D 00` | dpf, fap, ima | 11 | yes | `data/renault/wp19_deep_hunt/Renault_Studio/packages/core-uds/bench_simulator.ts:943` |
| `31 20 20` | egr | 11 | NO | `data/nissan/wp19_deep_hunt/nissan-qashqai-can-info/README.md:1022` |
| `3B C1 40` | ima | 11 | NO | `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json:3762` |
| `3B C1 80` | ima | 11 | NO | `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json:3764` |
| `AE 01 01` | actuator | 11 | yes | `data/staged/wp32_deep_hunt/opel_vw/openlan93ng/openAHL/README.md:109` |
| `2E 5F 90` | ima | 10 | yes | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/bmw_sgbd_service_hex_wp33.json:962` |
| `30 04 BF` | oil | 10 | NO | `data/bmw/node-bmw-ref/ibus/e53/log-e53.txt:265` |
| `30 0B 07` | abs, actuator | 10 | yes | `data/hyundai/gds4all/decrypted_xef/keyvalue (copy).xml:1` |
| `30 34 31` | abs, proxi | 10 | NO | `data/staged/wp34_fiat_proxi/extracted/web_proxi_findings_wp34.json:1508` |
| `30 70 08` | injector | 10 | yes | `data/hyundai/gds4all/decrypted_xef/keyvalue.xml:26296` |
| `31 03 80` | abs | 10 | yes | `data/staged/wp34_opel/downloads/gminfo_resources/diagnostics/diagnosticsd_routines_and_recovery.md:344` |
| `31 30 00` | abs, egr | 10 | yes | `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MS450DS0.md:242` |
| `31 33 82` | proxi | 10 | NO | `data/staged/wp33_remaining_gaps/renault_dacia/repos/ddt4all-5.6.0/ddt4all560/ecu.py:1409` |
| `3B 04 BB` | oil | 10 | NO | `data/bmw/node-bmw-ref/ibus/e53/log-e53.txt:275` |
| `3B 61 86` | bleed, egr, ima | 10 | yes | `data/hyundai/gds4all/decrypted_xef/keyvalue.xml:25114` |
| `3B 80 11` | egr, ima | 10 | NO | `data/nissan/wp19_deep_hunt/nissan-qashqai-can-info/README.md:304` |
| `AE 01 02` | abs, actuator, epb | 10 | yes | `data/staged/wp34_opel/extracted/opel_gm_gmlan_commands.json:324` |
| `AE 06 00` | actuator | 10 | yes | `data/staged/wp34_opel/extracted/openlan_opel_family_crosslabel.json:3307` |
| `2E 00 BD` | sas | 9 | yes | `data/staged/seedkey_and_routines/mqb_contitool/README.en.md:250` |
| `2E 30 00` | egr | 9 | yes | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/docs/history/spikes/2026-12-05-write-classes.md:159` |
| `2E 5F 91` | ima | 9 | yes | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/bmw_sgbd_service_hex_wp33.json:975` |
| `2F 01 06` | abs, ima | 9 | yes | `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json:3652` |
| `2F FF FF` | abs, actuator | 9 | yes | `data/bmw/wp18_deep_hunt/klartext/docs/service-functions-findings.md:504` |
| `30 02 06` | actuator, injector, oil | 9 | yes | `data/hyundai/wp23_deep_hunt/universal-diagnostic-tool/internal/ecu/defs/vaz-m154n-euro2.json:119` |
| `30 03 06` | actuator, injector | 9 | yes | `data/hyundai/wp23_deep_hunt/universal-diagnostic-tool/internal/ecu/defs/vaz-m154n-euro2.json:120` |
| `30 04 06` | actuator, injector | 9 | yes | `data/hyundai/wp23_deep_hunt/universal-diagnostic-tool/internal/ecu/defs/vaz-m154n-euro2.json:121` |
| `30 0E 00` | egr, oil | 9 | yes | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/policy/cases/telegram-cases.json:223` |
| `30 0E 02` | egr, oil | 9 | yes | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/policy/cases/telegram-cases.json:230` |
| `30 0E 04` | egr, oil | 9 | yes | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/policy/cases/telegram-cases.json:237` |
| `30 0E 08` | egr, oil | 9 | yes | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/policy/cases/telegram-cases.json:251` |
| `30 11 07` | actuator, egr | 9 | yes | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/docs/history/spikes/2026-12-05-activations-tailgate.md:145` |
| `30 36 4B` | throttle | 9 | NO | `data/staged/seedkey_and_routines/beemuu/src/js/replay_bundle.test.js:179` |
| `30 3A 30` | egr | 9 | NO | `data/staged/wp34_opel/downloads/gminfo_resources/platform/vip_ipc_ghs.md:354` |
| `30 42 08` | egr | 9 | yes | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/docs/history/spikes/2026-12-05-write-classes.md:134` |
| `30 43 08` | egr | 9 | yes | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/docs/history/spikes/2026-12-05-write-classes.md:134` |
| `30 48 00` | egr | 9 | yes | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/policy/cases/telegram-cases.json:300` |
| `31 01 20` | abs, bleed, bms, egr | 9 | yes | `data/ev/nexon/ROUTINE_CONTROL.md:33` |
| `31 20 30` | egr | 9 | NO | `data/staged/wp34_opel/downloads/gminfo_resources/platform/vip_ipc_ghs.md:354` |
| `3B FA 01` | egr, ima | 9 | yes | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/docs/history/results/m2-results.md:225` |
| `2E 00 BE` | sas | 8 | yes | `data/staged/seedkey_and_routines/mqb_contitool/README.en.md:250` |
| `2E 5F AF` | dpf | 8 | yes | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/bmw_sgbd_service_hex_wp33.json:1110` |
| `2E 62 00` | actuator | 8 | yes | `data/bmw/wp18_deep_hunt/klartext/docs/superpowers/plans/2026-07-03-m8-service-function-engine.md:35` |
| `2E F1 90` | ima, injector | 8 | yes | `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json:3575` |
| `2F 8B 5E` | abs, actuator | 8 | NO | `data/honda/honda-diagnostic-suite/hondascan/src/pat.rs:1318` |
| `30 4A 01` | injector | 8 | yes | `data/hyundai/gds4all/decrypted_xef/keyvalue.xml:22750` |
| `30 60 00` | egr | 8 | yes | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/docs/history/spikes/2026-12-05-activations-tailgate.md:191` |
| `30 A2 01` | ima | 8 | yes | `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MS450DS0.md:3115` |
| `30 C0 00` | abs | 8 | yes | `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MSS60.md:179` |
| `30 C7 00` | ima | 8 | yes | `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MSS60.md:290` |
| `30 C7 01` | egr, ima | 8 | yes | `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MSS60.md:289` |
| `30 C8 00` | abs | 8 | yes | `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MSS60.md:183` |
| `30 CC 07` | abs | 8 | yes | `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MSS60.md:184` |
| `30 D6 07` | ima | 8 | yes | `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MS450DS0.md:194` |
| `30 D7 00` | ima | 8 | yes | `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MS450DS0.md:195` |
| `30 D7 01` | ima | 8 | yes | `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MS450DS0.md:196` |
| `30 D9 00` | ima | 8 | yes | `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MS450DS0.md:201` |
| `30 DA 07` | abs | 8 | yes | `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MSS60.md:152` |
| `30 F5 BF` | ima | 8 | yes | `data/hyundai/gds4all/decrypted_xef/keyvalue.xml:24332` |
| `31 01 30` | abs | 8 | yes | `data/staged/wp33_remaining_gaps/toyota_hkmc/kaikozlov__ghidra_rh850/docs/security/mackey-registration.md:173` |
| `31 80 7F` | egr | 8 | yes | `data/hyundai/gds4all/decrypted_xef/keyvalue.xml:25525` |
| `3B 03 09` | bleed | 8 | yes | `data/hyundai/gds4all/decrypted_xef/keyvalue.xml:24903` |
| `3B 9A 01` | epb | 8 | yes | `data/hyundai/gds4all/decrypted_xef/keyvalue.xml:23176` |
| `AE 01 00` | actuator | 8 | yes | `data/staged/wp34_opel/extracted/openlan_opel_family_crosslabel.json:157` |
| `AE 1C 80` | actuator, egr | 8 | yes | `data/staged/wp34_opel/extracted/baseline_counts.json:936` |
| `AE 3B FF` | ima | 8 | yes | `data/ev/ovms-vehicles/vehicle/OVMS.V3/components/vehicle_voltampera/src/vehicle_voltampera.cpp:2484` |
| `2E 00 00` | egr | 7 | NO | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/policy/cases/telegram-cases.json:552` |
| `2E 2F 31` | ima | 7 | NO | `data/staged/wp34_opel/downloads/gminfo_resources/diagnostics/GM_CAN_UDS_REFERENCE.md:687` |
| `2E 31 34` | ima | 7 | NO | `data/staged/wp33_remaining_gaps/toyota_hkmc/kaikozlov__ghidra_rh850/docs/diagnostics/application.md:59` |
| `2E 3F FF` | egr | 7 | yes | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/docs/history/spikes/2026-12-05-write-classes.md:161` |
| `2E 7F F0` | sas | 7 | NO | `data/staged/wp33_v1_other_brands/mitsubishi/ecu-explorer/specs/EVO_X_KERNEL_RESEARCH.md:387` |
| `2E 99 02` | ima | 7 | yes | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/docs/history/results/m2-results.md:224` |
| `2F 30 31` | dpf | 7 | NO | `data/staged/wp29_asian_ford_years/mondeo-mk4-tdci-obd/README.md:32` |
| `30 00 28` | ima | 7 | NO | `data/staged/wp33_remaining_gaps/toyota_hkmc/kaikozlov__ghidra_rh850/docs/variants/camry-2026-live-baseline.md:1559` |
| `30 05 07` | actuator, egr | 7 | yes | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/docs/history/spikes/2026-12-05-activations-tailgate.md:143` |
| `30 08 07` | egr | 7 | yes | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/docs/history/spikes/2026-12-05-activations-tailgate.md:212` |
| `30 20 20` | oil | 7 | NO | `data/bmw/node-bmw-ref/ibus/e53/log-e53-filter.txt:90` |
| `30 30 33` | bms | 7 | NO | `data/ev/battery-emulator/Software/src/battery/TESLA-BATTERY.cpp:2252` |
| `30 30 34` | egr, ima | 7 | NO | `data/ev/dalathegreat-ev-canlogs/BMW i3/Diagnostic Example/test4-vin and status.txt:18` |
| `30 30 37` | egr | 7 | NO | `data/staged/wp34_opel/downloads/gminfo_resources/platform/vip_ipc_ghs.md:355` |
| `30 30 38` | egr | 7 | NO | `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json:3720` |
| `30 31 33` | actuator, dpf | 7 | NO | `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json:3751` |
| `30 33 10` | egr | 7 | NO | `data/staged/wp34_opel/downloads/gminfo_resources/platform/vip_ipc_ghs.md:356` |
| `30 36 36` | dpf | 7 | NO | `data/nissan/wp19_deep_hunt/nissan-qashqai-can-info/README.md:1028` |
| `30 40 50` | abs | 7 | NO | `data/staged/wp33_v1_other_brands/mitsubishi/ecu-explorer/specs/table-editing.md:786` |
| `30 51 33` | epb, ima | 7 | NO | `data/hyundai/gds4all/decrypted_xef/keyvalue.xml:23758` |
| `30 55 32` | ima | 7 | NO | `data/hyundai/gds4all/decrypted_xef/keyvalue.xml:23759` |
| `30 78 30` | egr | 7 | NO | `data/staged/wp34_opel/downloads/gminfo_resources/platform/vip_ipc_ghs.md:356` |
| `31 01 03` | abs, actuator, proxi, sas | 7 | yes | `data/staged/wp34_opel/downloads/gminfo_resources/research/mdi2-bench-sessions/MDI2_DPDU_API_PROTOCOL_AUG2026.md:271` |
| `31 01 10` | abs, egr, ima | 7 | yes | `data/staged/wp33_remaining_gaps/toyota_hkmc/extracted/toyota_gon7187_abs_bleed_routines.json:255` |
| `31 01 FF` | egr, ima | 7 | yes | `data/staged/seedkey_and_routines/mqb_contitool/docs/can-read-write.en.md:155` |
| `31 30 52` | dpf | 7 | NO | `data/nissan/wp19_deep_hunt/nissan-qashqai-can-info/README.md:1028` |
| `31 32 30` | bms | 7 | NO | `data/ev/battery-emulator/Software/src/battery/TESLA-BATTERY.cpp:2252` |
| `31 37 30` | egr, sas | 7 | NO | `data/hyundai/gds4all/decrypted_xef/keyvalue.xml:26128` |
| `31 37 32` | egr | 7 | NO | `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json:3718` |
| `31 38 39` | egr, ima | 7 | NO | `data/ev/dalathegreat-ev-canlogs/BMW i3/Diagnostic Example/test4-vin and status.txt:18` |
| `31 80 28` | egr | 7 | NO | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/docs/history/research/native-engine/notes/protocols_and_cable.md:279` |
| `31 FD 00` | egr | 7 | yes | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/docs/history/spikes/2026-12-05-activations-tailgate.md:214` |
| `AE 11 20` | actuator | 7 | yes | `data/staged/wp34_opel/extracted/opel_gm_gmlan_commands.json:3514` |
| `AE 28 03` | egr, oil | 7 | yes | `data/gm/wp19_deep_hunt/GM-ECU-Simulator/Core/Dps/README.md:183` |
| `AE DA 7C` | ima | 7 | NO | `data/staged/wp34_vag/repos/pashokitsme-vagcan/research/.archive/vag-hex-framing.md:343` |
| `2E 10 01` | egr, sas | 6 | yes | `data/bmw/wp18_deep_hunt/klartext/crates/semantic/src/service_function.rs:512` |
| `30 2D 30` | egr | 6 | NO | `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json:3434` |
| `31 2D 30` | egr | 6 | NO | `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json:3434` |
| `31 39 37` | egr | 6 | NO | `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json:3434` |
| `3B 12 13` | egr | 6 | NO | `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json:3434` |
| `3B 6D FF` | oil | 6 | yes | `data/staged/wp34_opel/extracted/opel_gm_gmlan_commands.json:179` |
| `3B DA 02` | abs, injector | 6 | yes | `data/hyundai/gds4all/decrypted_xef/keyvalue (copy).xml:1` |
| `3B DA 03` | abs, injector | 6 | yes | `data/hyundai/gds4all/decrypted_xef/keyvalue (copy).xml:1` |
| `AE 02 08` | abs, actuator | 6 | yes | `data/staged/wp34_opel/extracted/opel_gm_gmlan_commands.json:426` |
| `AE 02 20` | abs, actuator | 6 | yes | `data/staged/wp34_opel/extracted/opel_gm_gmlan_commands.json:451` |
| `AE 06 01` | actuator | 6 | yes | `data/staged/wp34_opel/extracted/openlan_opel_family_crosslabel.json:3307` |
| `AE 08 00` | actuator | 6 | yes | `data/staged/wp34_opel/extracted/openlan_opel_family_crosslabel.json:4057` |
| `2E 60 89` | actuator, ima | 5 | NO | `data/mercedes/wp24_deep_hunt/om642-edc16cp31/securityaccess.md:109` |
| `2F 59 02` | bms | 5 | NO | `data/ev/battery-emulator/Software/src/battery/FORD-MACH-E-BATTERY.h:261` |
| `2F C2 93` | bms | 5 | NO | `data/ev/battery-emulator/Software/src/battery/FORD-MACH-E-BATTERY.h:263` |
| `30 15 31` | abs, injector | 5 | NO | `data/staged/manuals_pipeline/pdfs/vw_ssp_287.pdf.txt:524` |
| `30 20 07` | actuator | 5 | NO | `data/staged/wp34_opel/downloads/Mearman-obd/test/host-generic.test.ts:328` |
| `30 2E 35` | oil | 5 | NO | `data/bmw/node-bmw-ref/ibus/e53/log-e53-filter.txt:91` |
| `30 47 01` | egr, throttle | 5 | yes | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/docs/history/plans/2026-12-24-next-car-session.md:75` |
| `30 61 55` | abs | 5 | NO | `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json:3806` |
| `30 61 A4` | abs | 5 | NO | `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json:3828` |
| `31 00 00` | dpf | 5 | yes | `data/nissan/wp19_deep_hunt/nissan-qashqai-can-info/README.md:1028` |
| `31 16 97` | ima | 5 | NO | `data/mercedes/wp24_deep_hunt/om642-edc16cp31/securityaccess.md:121` |
| `31 30 30` | egr, proxi | 5 | NO | `data/staged/wp34_hkmc_coding/repos/CAR-OBD-Dashboard-AI/sample_data/creta/modules.json:272` |
| `31 30 31` | egr | 5 | NO | `data/staged/wp34_hkmc_coding/repos/CAR-OBD-Dashboard-AI/sample_data/creta/modules.json:278` |
| `31 31 3A` | oil | 5 | NO | `data/bmw/node-bmw-ref/rls/e46.txt:143` |
| `31 37 2E` | oil | 5 | NO | `data/bmw/node-bmw-ref/rls/e46.txt:39` |
| `31 39 1A` | egr | 5 | NO | `data/staged/wp34_opel/downloads/gminfo_resources/platform/vip_ipc_ghs.md:354` |
| `31 39 2E` | oil | 5 | NO | `data/bmw/node-bmw-ref/rls/e46.txt:72` |
| `31 83 07` | egr, ima | 5 | NO | `data/ev/dalathegreat-ev-canlogs/BMW i3/Diagnostic Example/test5-vin ands status.txt:50` |
| `3B 00 90` | oil | 5 | NO | `data/bmw/node-bmw-ref/rls/e46.txt:63` |
| `3B 01 02` | egr, sas | 5 | yes | `data/hyundai/gds4all/decrypted_xef/keyvalue.xml:26128` |
| `3B 03 80` | oil | 5 | NO | `data/bmw/node-bmw-ref/ibus/bus-lib-full.txt:268` |
| `3B 04 68` | oil | 5 | NO | `data/bmw/node-bmw-ref/ibus/e53/log-e53.txt:271` |
| `3B 04 F0` | oil | 5 | NO | `data/bmw/node-bmw-ref/ibus/e53/log-e53.txt:277` |
| `3B 1E 3D` | bms | 5 | NO | `data/ev/ovms-vehicles/vehicle/OVMS.V3/components/vehicle_vwegolf/src/egolf/charger.h:33` |
| `3B 80 10` | oil | 5 | NO | `data/bmw/node-bmw-ref/ibus/e53/log-e53.txt:279` |
| `3B 83 9B` | abs | 5 | NO | `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json:3817` |
| `3B 90 37` | oil | 5 | NO | `data/bmw/node-bmw-ref/ibus/e53/log-e53.txt:299` |
| `AE 00 82` | dpf | 5 | NO | `data/nissan/wp19_deep_hunt/nissan-qashqai-can-info/README.md:710` |
| `AE 05 00` | actuator | 5 | yes | `data/staged/wp34_opel/extracted/openlan_opel_family_crosslabel.json:3007` |
| `AE 09 00` | actuator | 5 | yes | `data/staged/wp34_opel/extracted/openlan_opel_family_crosslabel.json:4257` |
| `AE 0E 01` | actuator, throttle | 5 | yes | `data/staged/wp34_opel/extracted/openlan_opel_family_crosslabel.json:4707` |
| `AE 24 00` | dpf, injector | 5 | yes | `data/staged/wp34_opel/extracted/opel_gm_gmlan_commands.json:272` |
| `2E 20 02` | abs, bleed | 4 | yes | `data/staged/wp33_remaining_gaps/toyota_hkmc/extracted/toyota_gon7187_abs_bleed_routines.json:213` |
| `2E 5F AE` | dpf | 4 | yes | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/bmw_sgbd_service_hex_wp33.json:1110` |
| `30 01 00` | actuator, bms | 4 | yes | `data/ev/battery-emulator/Software/src/battery/NISSAN-LEAF-BATTERY.cpp:1853` |
| `30 02 00` | injector, oil | 4 | yes | `data/hyundai/wp23_deep_hunt/universal-diagnostic-tool/internal/ecu/defs/vaz-m154n-euro2.json:119` |
| `30 03 00` | injector | 4 | yes | `data/hyundai/wp23_deep_hunt/universal-diagnostic-tool/internal/ecu/defs/vaz-m154n-euro2.json:120` |
| `30 04 00` | injector | 4 | yes | `data/hyundai/wp23_deep_hunt/universal-diagnostic-tool/internal/ecu/defs/vaz-m154n-euro2.json:121` |
| `30 04 01` | egr, throttle | 4 | yes | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/docs/history/plans/2026-12-24-next-car-session.md:72` |
| `30 21 01` | abs, bleed, oil | 4 | yes | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/docs/history/results/2026-12-26-car-session.md:40` |
| `30 21 30` | sas | 4 | yes | `data/staged/seedkey_and_routines/mqb_contitool/docs/engineering-and-swap.en.md:214` |
| `30 22 02` | abs, bleed | 4 | yes | `data/staged/wp33_remaining_gaps/toyota_hkmc/extracted/toyota_gon7187_abs_bleed_routines.json:271` |
| `30 27 01` | egr, oil | 4 | yes | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/docs/history/plans/2026-12-24-next-car-session.md:69` |
| `30 31 35` | egr | 4 | NO | `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json:1795` |
| `30 32 00` | abs | 4 | yes | `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MSS60.md:131` |
| `30 C8 07` | abs | 4 | yes | `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MSS60.md:182` |
| `30 CC 00` | abs | 4 | yes | `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MSS60.md:185` |
| `30 CD 00` | abs | 4 | yes | `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MSS60.md:187` |
| `30 CD 07` | abs | 4 | yes | `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MSS60.md:186` |
| `30 DA 00` | abs | 4 | yes | `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MSS60.md:153` |
| `30 EE 00` | abs | 4 | yes | `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MSS60.md:175` |
| `AE 01 08` | actuator, epb | 4 | yes | `data/staged/wp34_opel/extracted/opel_gm_gmlan_commands.json:349` |
| `AE 01 10` | actuator, epb | 4 | yes | `data/staged/wp34_opel/extracted/opel_gm_gmlan_commands.json:374` |
| `AE 02 01` | actuator | 4 | yes | `data/staged/wp34_opel/extracted/openlan_opel_family_crosslabel.json:1107` |
| `AE 02 02` | actuator | 4 | yes | `data/staged/wp34_opel/extracted/openlan_opel_family_crosslabel.json:1057` |
| `AE 02 04` | actuator | 4 | yes | `data/staged/wp34_opel/extracted/openlan_opel_family_crosslabel.json:1007` |
| `AE 02 10` | actuator | 4 | yes | `data/staged/wp34_opel/extracted/openlan_opel_family_crosslabel.json:907` |
| `AE 02 40` | abs, actuator | 4 | yes | `data/staged/wp34_opel/extracted/opel_gm_gmlan_commands.json:401` |
| `AE 03 01` | actuator | 4 | yes | `data/staged/wp34_opel/extracted/openlan_opel_family_crosslabel.json:2057` |
| `AE 03 03` | actuator | 4 | yes | `data/staged/wp34_opel/extracted/openlan_opel_family_crosslabel.json:2357` |
| `AE 03 04` | actuator | 4 | yes | `data/staged/wp34_opel/extracted/openlan_opel_family_crosslabel.json:2257` |
| `AE 03 08` | actuator | 4 | yes | `data/staged/wp34_opel/extracted/openlan_opel_family_crosslabel.json:2207` |
| `AE 04 00` | actuator | 4 | yes | `data/staged/wp34_opel/extracted/openlan_opel_family_crosslabel.json:2707` |
| `AE 04 01` | actuator | 4 | yes | `data/staged/wp34_opel/extracted/openlan_opel_family_crosslabel.json:2707` |
| `AE 05 01` | actuator | 4 | yes | `data/staged/wp34_opel/extracted/openlan_opel_family_crosslabel.json:3007` |
| `AE 08 33` | actuator, proxi, sas | 4 | yes | `data/staged/wp32_deep_hunt/opel_vw/openlan93ng/openTCM/README.md:22` |
| `AE 0A 01` | actuator | 4 | yes | `data/staged/wp34_opel/extracted/openlan_opel_family_crosslabel.json:4407` |
| `AE 0E 00` | actuator, throttle | 4 | yes | `data/staged/wp34_opel/extracted/openlan_opel_family_crosslabel.json:4707` |
| `2E 02 01` | ima | 3 | yes | `data/staged/wp33_remaining_gaps/toyota_hkmc/kaikozlov__ghidra_rh850/data/techstream/lifecycle/cuw_utility.json:5422` |
| `2E 02 02` | ima | 3 | yes | `data/staged/wp33_remaining_gaps/toyota_hkmc/kaikozlov__ghidra_rh850/data/techstream/lifecycle/cuw_utility.json:5422` |
| `2E 02 03` | ima | 3 | yes | `data/staged/wp33_remaining_gaps/toyota_hkmc/kaikozlov__ghidra_rh850/data/techstream/lifecycle/cuw_utility.json:5422` |
| `2E 20 14` | dpf | 3 | yes | `data/staged/wp33_remaining_gaps/toyota_hkmc/extracted/toyota_gon7187_diesel_hybrid_routines.json:61` |
| `2E 20 17` | dpf | 3 | yes | `data/staged/wp33_remaining_gaps/toyota_hkmc/extracted/toyota_gon7187_diesel_hybrid_routines.json:60` |
| `2E 5F 8A` | abs, sas | 3 | yes | `data/bmw/wp18_deep_hunt/klartext/crates/semantic/src/service_function.rs:264` |
| `2E 5F 92` | ima | 3 | yes | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/bmw_sgbd_service_hex_wp33.json:47656` |
| `2E 5F 93` | ima | 3 | yes | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/bmw_sgbd_service_hex_wp33.json:47451` |
| `2E 5F 94` | ima | 3 | yes | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/bmw_sgbd_service_hex_wp33.json:47410` |
| `2E 5F 95` | ima | 3 | yes | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/bmw_sgbd_service_hex_wp33.json:47533` |
| `2E 5F 96` | ima | 3 | yes | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/bmw_sgbd_service_hex_wp33.json:47615` |
| `30 03 01` | egr, throttle | 3 | yes | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/docs/history/plans/2026-12-24-next-car-session.md:72` |
| `30 05 00` | oil | 3 | yes | `data/hyundai/wp23_deep_hunt/universal-diagnostic-tool/internal/ecu/defs/vaz-m154-r83.json:58` |
| `30 06 00` | oil | 3 | yes | `data/hyundai/wp23_deep_hunt/universal-diagnostic-tool/internal/ecu/defs/vaz-m154-r83.json:59` |
| `30 15 15` | ima | 3 | NO | `data/bmw/gtsulaia-bimmercode/js/admin_utils.js:9` |
| `30 20 01` | oil | 3 | yes | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/docs/history/plans/2026-12-24-next-car-session.md:68` |
| `30 21 00` | abs, bleed | 3 | yes | `data/staged/wp33_remaining_gaps/toyota_hkmc/extracted/toyota_gon7187_abs_bleed_routines.json:48` |
| `30 22 00` | bleed | 3 | yes | `data/staged/wp33_remaining_gaps/toyota_hkmc/extracted/toyota_gon7187_abs_bleed_routines.json:58` |
| `30 28 01` | oil | 3 | yes | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/docs/history/plans/2026-12-24-next-car-session.md:69` |
| `30 2A 07` | abs | 3 | yes | `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MSS60.md:132` |
| `30 2E 00` | abs | 3 | yes | `data/staged/wp33_remaining_gaps/toyota_hkmc/extracted/toyota_gon7187_abs_bleed_routines.json:96` |
| `30 30 31` | sas | 3 | NO | `data/hyundai/gds4all/decrypted_xef/keyvalue.xml:26128` |
| `31 01 40` | bms, epb | 3 | yes | `data/staged/wp35_jp_lcv/extracted/volvo_findings.json:21` |
| `31 03 11` | abs, throttle | 3 | yes | `data/staged/wp33_remaining_gaps/toyota_hkmc/extracted/toyota_gon7187_abs_bleed_routines.json:230` |
| `31 06 00` | egr | 3 | yes | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/docs/history/spikes/2026-12-05-write-classes.md:10` |
| `AE 02 FF` | actuator | 3 | yes | `data/staged/wp34_opel/extracted/openlan_opel_family_crosslabel.json:607` |
| `AE 05 FF` | actuator | 3 | yes | `data/staged/wp34_opel/extracted/openlan_opel_family_crosslabel.json:3057` |
| `AE 07 00` | actuator | 3 | yes | `data/staged/wp34_opel/extracted/openlan_opel_family_crosslabel.json:3907` |
| `AE 0F 00` | actuator, dpf | 3 | yes | `data/staged/wp34_opel/extracted/opel_gm_gmlan_commands.json:245` |
| `AE 10 01` | injector | 3 | yes | `data/staged/wp34_opel/extracted/openlan_opel_family_crosslabel.json:4907` |
| `AE 10 02` | injector | 3 | yes | `data/staged/wp34_opel/extracted/openlan_opel_family_crosslabel.json:4957` |
| `AE 10 04` | injector | 3 | yes | `data/staged/wp34_opel/extracted/openlan_opel_family_crosslabel.json:5007` |
| `AE 10 08` | injector | 3 | yes | `data/staged/wp34_opel/extracted/openlan_opel_family_crosslabel.json:5057` |
| `AE 11 01` | oil | 3 | yes | `data/staged/wp34_opel/extracted/openlan_opel_family_crosslabel.json:5107` |
| `AE 11 02` | oil | 3 | yes | `data/staged/wp34_opel/extracted/openlan_opel_family_crosslabel.json:5157` |
| `AE 11 04` | oil | 3 | yes | `data/staged/wp34_opel/extracted/openlan_opel_family_crosslabel.json:5207` |
| `AE 11 08` | oil | 3 | yes | `data/staged/wp34_opel/extracted/openlan_opel_family_crosslabel.json:5257` |
| `AE 1F 40` | throttle | 3 | yes | `data/staged/wp34_opel/extracted/opel_gm_gmlan_commands.json:2539` |
| `AE 30 00` | actuator | 3 | yes | `data/staged/wp34_opel/extracted/openlan_opel_family_crosslabel.json:5707` |
| `AE 31 00` | actuator | 3 | yes | `data/staged/wp34_opel/extracted/openlan_opel_family_crosslabel.json:5757` |
| `2E 01 02` | egr, ima | 2 | yes | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/server/test/format.test.ts:22` |
| `2E 10 00` | egr | 2 | yes | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/docs/history/plans/2026-11-29-safety-review-fixes.md:67` |
| `2E 5F 97` | ima | 2 | yes | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/bmw_sgbd_service_hex_wp33.json:47492` |
| `2E 5F 98` | ima | 2 | yes | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/bmw_sgbd_service_hex_wp33.json:47328` |
| `2E 5F 99` | ima | 2 | yes | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/bmw_sgbd_service_hex_wp33.json:47779` |
| `2E 5F 9A` | ima | 2 | yes | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/bmw_sgbd_service_hex_wp33.json:47697` |
| `2E 5F 9B` | ima | 2 | yes | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/bmw_sgbd_service_hex_wp33.json:47574` |
| `2E 5F 9C` | ima | 2 | yes | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/bmw_sgbd_service_hex_wp33.json:47369` |
| `2F F0 31` | bms, egr | 2 | yes | `data/staged/wp35_hkmc_cn/extract_wp35.py:661` |
| `30 00 07` | abs | 2 | yes | `data/staged/wp35_jp_lcv/extracted/suzuki_findings.json:19679` |
| `30 01 06` | actuator | 2 | yes | `data/hyundai/wp23_deep_hunt/universal-diagnostic-tool/internal/ecu/defs/vaz-m154-r83.json:56` |
| `30 02 07` | abs | 2 | yes | `data/staged/wp35_jp_lcv/extracted/suzuki_findings.json:19701` |
| `30 05 01` | throttle | 2 | yes | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/docs/history/plans/2026-12-24-next-car-session.md:73` |
| `30 06 01` | egr | 2 | yes | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/docs/history/results/2026-12-26-car-session.md:41` |
| `30 07 01` | egr | 2 | yes | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/docs/history/results/2026-12-26-car-session.md:41` |
| `30 21 08` | abs | 2 | yes | `data/staged/wp33_remaining_gaps/toyota_hkmc/extracted/toyota_gon7187_abs_bleed_routines.json:77` |
| `30 22 01` | oil | 2 | yes | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/docs/history/results/2026-12-26-car-session.md:40` |
| `30 22 0C` | abs | 2 | yes | `data/staged/wp33_remaining_gaps/toyota_hkmc/extracted/toyota_gon7187_abs_bleed_routines.json:78` |
| `30 2D 00` | abs | 2 | yes | `data/staged/wp33_remaining_gaps/toyota_hkmc/extracted/toyota_gon7187_abs_bleed_routines.json:111` |
| `30 3F 01` | egr | 2 | yes | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/docs/history/spikes/2026-12-05-activations-tailgate.md:126` |
| `30 F5 04` | egr | 2 | yes | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/bimmer_bridge_confirmed_telegrams_wp33.json:61` |
| `30 F5 07` | egr | 2 | yes | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/bimmer_bridge_confirmed_telegrams_wp33.json:60` |
| `31 00 11` | oil | 2 | yes | `data/bmw/node-bmw-ref/rls/e46.txt:137` |
| `31 01 06` | abs | 2 | yes | `data/staged/wp34_opel/extracted/psa_re_opel_platform_routines.json:831` |
| `31 01 C0` | sas | 2 | yes | `data/staged/seedkey_and_routines/mqb_contitool/docs/engineering-and-swap.en.md:218` |
| `31 03 02` | egr, injector | 2 | yes | `data/bmw/wp18_deep_hunt/klartext/docs/superpowers/specs/2026-07-04-m11-svt-identification-design.md:104` |
| `31 0A 00` | dpf | 2 | yes | `data/stellantis/fiat_tr/suzuki-passthru-pro/suzuki_diag_server.cpp:1849` |
| `31 30 01` | egr | 2 | yes | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/bimmer_bridge_confirmed_telegrams_wp33.json:52` |
| `31 9D FF` | egr | 2 | yes | `data/staged/wp34_vag/extracted/04_vag_kwp1281_raw_frames.json:102` |
| `3B 01 00` | egr, ima | 2 | yes | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/policy/cases/telegram-cases.json:545` |
| `AE 01 03` | abs | 2 | yes | `data/staged/wp34_opel/extracted/opel_gm_gmlan_commands.json:476` |
| `AE 01 04` | actuator | 2 | yes | `data/staged/wp34_opel/extracted/openlan_opel_family_crosslabel.json:457` |
| `AE 01 20` | epb | 2 | yes | `data/staged/wp34_opel/extracted/opel_gm_gmlan_commands.json:299` |
| `AE 01 FF` | actuator | 2 | yes | `data/staged/wp34_opel/extracted/openlan_opel_family_crosslabel.json:307` |
| `AE 02 32` | actuator | 2 | yes | `data/staged/wp34_opel/extracted/openlan_opel_family_crosslabel.json:2007` |
| `AE 02 7F` | actuator | 2 | yes | `data/staged/wp34_opel/extracted/openlan_opel_family_crosslabel.json:607` |
| `AE 02 80` | actuator | 2 | yes | `data/staged/wp34_opel/extracted/openlan_opel_family_crosslabel.json:757` |
| `AE 02 BF` | actuator | 2 | yes | `data/staged/wp34_opel/extracted/openlan_opel_family_crosslabel.json:657` |
| `AE 02 DF` | actuator | 2 | yes | `data/staged/wp34_opel/extracted/openlan_opel_family_crosslabel.json:707` |
| `AE 03 02` | actuator | 2 | yes | `data/staged/wp34_opel/extracted/openlan_opel_family_crosslabel.json:2607` |
| `AE 03 10` | actuator | 2 | yes | `data/staged/wp34_opel/extracted/openlan_opel_family_crosslabel.json:2157` |
| `AE 03 32` | actuator | 2 | yes | `data/staged/wp34_opel/extracted/openlan_opel_family_crosslabel.json:2657` |
| `AE 03 40` | actuator | 2 | yes | `data/staged/wp34_opel/extracted/openlan_opel_family_crosslabel.json:2107` |
| `AE 03 80` | actuator | 2 | yes | `data/staged/wp34_opel/extracted/openlan_opel_family_crosslabel.json:2457` |
| `AE 04 0B` | actuator | 2 | yes | `data/staged/wp34_opel/extracted/openlan_opel_family_crosslabel.json:2907` |
| `AE 04 32` | actuator | 2 | yes | `data/staged/wp34_opel/extracted/openlan_opel_family_crosslabel.json:2957` |
| `AE 04 7F` | actuator | 2 | yes | `data/staged/wp34_opel/extracted/openlan_opel_family_crosslabel.json:2757` |
| `AE 04 9F` | actuator | 2 | yes | `data/staged/wp34_opel/extracted/openlan_opel_family_crosslabel.json:2807` |
| `AE 04 FF` | actuator | 2 | yes | `data/staged/wp34_opel/extracted/openlan_opel_family_crosslabel.json:2757` |
| `AE 05 32` | actuator | 2 | yes | `data/staged/wp34_opel/extracted/openlan_opel_family_crosslabel.json:3257` |
| `AE 05 7F` | actuator | 2 | yes | `data/staged/wp34_opel/extracted/openlan_opel_family_crosslabel.json:3107` |
| `AE 05 BF` | actuator | 2 | yes | `data/staged/wp34_opel/extracted/openlan_opel_family_crosslabel.json:3157` |
| `AE 06 02` | actuator | 2 | yes | `data/staged/wp34_opel/extracted/openlan_opel_family_crosslabel.json:3857` |
| `AE 06 04` | actuator | 2 | yes | `data/staged/wp34_opel/extracted/openlan_opel_family_crosslabel.json:3807` |
| `AE 06 08` | actuator | 2 | yes | `data/staged/wp34_opel/extracted/openlan_opel_family_crosslabel.json:3757` |
| `AE 06 10` | actuator | 2 | yes | `data/staged/wp34_opel/extracted/openlan_opel_family_crosslabel.json:3707` |
| `AE 06 20` | actuator | 2 | yes | `data/staged/wp34_opel/extracted/openlan_opel_family_crosslabel.json:3657` |
| `AE 06 40` | actuator | 2 | yes | `data/staged/wp34_opel/extracted/openlan_opel_family_crosslabel.json:3607` |
| `AE 06 7F` | actuator | 2 | yes | `data/staged/wp34_opel/extracted/openlan_opel_family_crosslabel.json:3357` |
| `AE 06 80` | actuator | 2 | yes | `data/staged/wp34_opel/extracted/openlan_opel_family_crosslabel.json:3557` |
| `AE 06 BF` | actuator | 2 | yes | `data/staged/wp34_opel/extracted/openlan_opel_family_crosslabel.json:3407` |
| `AE 06 FF` | actuator | 2 | yes | `data/staged/wp34_opel/extracted/openlan_opel_family_crosslabel.json:3357` |
| `AE 07 01` | actuator | 2 | yes | `data/staged/wp34_opel/extracted/openlan_opel_family_crosslabel.json:3907` |
| `AE 07 03` | actuator | 2 | yes | `data/staged/wp34_opel/extracted/openlan_opel_family_crosslabel.json:3957` |
| `AE 07 5A` | actuator | 2 | yes | `data/staged/wp34_opel/extracted/openlan_opel_family_crosslabel.json:4007` |
| `AE 08 01` | actuator | 2 | yes | `data/staged/wp34_opel/extracted/openlan_opel_family_crosslabel.json:4057` |
| `AE 08 03` | actuator | 2 | yes | `data/staged/wp34_opel/extracted/openlan_opel_family_crosslabel.json:4157` |
| `AE 09 01` | actuator | 2 | yes | `data/staged/wp34_opel/extracted/openlan_opel_family_crosslabel.json:4257` |
| `AE 09 0D` | actuator | 2 | yes | `data/staged/wp34_opel/extracted/openlan_opel_family_crosslabel.json:4357` |
| `AE 0A 00` | actuator | 2 | yes | `data/staged/wp34_opel/extracted/openlan_opel_family_crosslabel.json:4407` |
| `AE 0B 01` | actuator | 2 | yes | `data/staged/wp34_opel/extracted/openlan_opel_family_crosslabel.json:4507` |
| `AE 0C 00` | actuator | 2 | yes | `data/staged/wp34_opel/extracted/openlan_opel_family_crosslabel.json:4557` |
| `AE 0C 01` | actuator | 2 | yes | `data/staged/wp34_opel/extracted/openlan_opel_family_crosslabel.json:4557` |
| `AE 0C 02` | actuator | 2 | yes | `data/staged/wp34_opel/extracted/openlan_opel_family_crosslabel.json:4607` |
| `AE 0D 01` | actuator | 2 | yes | `data/staged/wp34_opel/extracted/openlan_opel_family_crosslabel.json:4657` |
| `AE 0F 64` | actuator | 2 | yes | `data/staged/wp34_opel/extracted/openlan_opel_family_crosslabel.json:4807` |
| `AE 10 64` | actuator | 2 | yes | `data/staged/wp34_opel/extracted/openlan_opel_family_crosslabel.json:4857` |
| `AE 11 32` | actuator | 2 | yes | `data/staged/wp34_opel/extracted/openlan_opel_family_crosslabel.json:5307` |
| `AE 12 32` | actuator | 2 | yes | `data/staged/wp34_opel/extracted/openlan_opel_family_crosslabel.json:5357` |
| `AE 13 32` | actuator | 2 | yes | `data/staged/wp34_opel/extracted/openlan_opel_family_crosslabel.json:5457` |
| `AE 14 32` | actuator | 2 | yes | `data/staged/wp34_opel/extracted/openlan_opel_family_crosslabel.json:5557` |
| `AE 15 32` | actuator | 2 | yes | `data/staged/wp34_opel/extracted/openlan_opel_family_crosslabel.json:5607` |
| `AE 16 32` | actuator | 2 | yes | `data/staged/wp34_opel/extracted/openlan_opel_family_crosslabel.json:5657` |
| `AE 1B 80` | ima | 2 | yes | `data/staged/wp34_opel/extracted/opel_gm_gmlan_commands.json:834` |
| `AE 1F 80` | throttle | 2 | yes | `data/staged/wp34_opel/extracted/opel_gm_gmlan_commands.json:2489` |
| `AE 23 01` | egr | 2 | yes | `data/staged/wp34_opel/extracted/opel_gm_gmlan_commands.json:3089` |
| `AE 24 C0` | dpf | 2 | yes | `data/staged/wp34_opel/extracted/opel_gm_gmlan_commands.json:220` |
| `AE 35 64` | actuator | 2 | yes | `data/staged/wp34_opel/extracted/openlan_opel_family_crosslabel.json:5807` |
| `AE 39 01` | actuator | 2 | yes | `data/staged/wp34_opel/extracted/openlan_opel_family_crosslabel.json:5857` |
| `AE 3A 02` | bms | 2 | yes | `data/staged/wp34_opel/extracted/opel_gm_gmlan_commands.json:628` |
| `AE A1 02` | actuator | 2 | yes | `data/staged/wp34_opel/extracted/openlan_opel_family_crosslabel.json:5907` |
| `AE C0 00` | actuator | 2 | yes | `data/staged/wp34_opel/extracted/openlan_opel_family_crosslabel.json:5957` |
| `AE C0 01` | actuator | 2 | yes | `data/staged/wp34_opel/extracted/openlan_opel_family_crosslabel.json:6007` |
| `AE C0 02` | actuator | 2 | yes | `data/staged/wp34_opel/extracted/openlan_opel_family_crosslabel.json:5957` |
| `AE C3 08` | actuator | 2 | yes | `data/staged/wp34_opel/extracted/openlan_opel_family_crosslabel.json:6057` |
| `2E 01 74` | bms | 1 | yes | `data/ev/ovms-vehicles/vehicle/OVMS.V3/components/vehicle_vwegolf/tests/test_cells.cpp:78` |
| `2E 04 10` | sas | 1 | yes | `data/staged/seedkey_and_routines/mqb_contitool/docs/can-read-write.en.md:104` |
| `2E 1F FC` | egr | 1 | NO | `data/staged/wp35_hkmc_cn/extracted/byd_local_battery_emulator_uds.json:18` |
| `2E 2F 30` | sas | 1 | NO | `data/staged/wp35_hkmc_cn/repos/denza-lab/tools/design-canvas/luminofor/fixtures.js:978` |
| `2E 34 01` | bms | 1 | yes | `data/staged/wp35_hkmc_cn/extracted/chery_eq1_bms_tpms_uds.json:81` |
| `2E 5F B4` | dpf | 1 | yes | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/bmw_sgbd_service_hex_wp33.json:1118` |
| `2E F1 98` | ima | 1 | yes | `data/staged/wp33_remaining_gaps/toyota_hkmc/kaikozlov__ghidra_rh850/data/techstream/lifecycle/cuw_utility.json:5402` |
| `2E F1 99` | ima | 1 | yes | `data/staged/wp33_remaining_gaps/toyota_hkmc/kaikozlov__ghidra_rh850/data/techstream/lifecycle/cuw_utility.json:5402` |
| `2F F0 32` | egr | 1 | yes | `data/staged/wp35_hkmc_cn/extracted/hkmc_local_battery_emulator_bms_uds.json:32` |
| `30 03 05` | abs | 1 | yes | `data/staged/wp33_remaining_gaps/toyota_hkmc/extracted/toyota_gon7187_abs_bleed_routines.json:177` |
| `30 09 01` | egr | 1 | yes | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/docs/history/results/2026-12-26-car-session.md:45` |
| `30 0F 01` | oil | 1 | yes | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/policy/cases/telegram-cases.json:279` |
| `30 20 00` | actuator | 1 | yes | `data/staged/wp34_opel/downloads/Mearman-obd/test/host-generic.test.ts:329` |
| `30 24 01` | egr | 1 | yes | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/docs/history/spikes/2026-12-05-activations-tailgate.md:312` |
| `30 29 01` | egr | 1 | yes | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/docs/history/spikes/2026-12-05-activations-tailgate.md:312` |
| `30 82 02` | ima | 1 | yes | `data/staged/wp34_vag/repos/pashokitsme-vagcan/research/.archive/clb-crack/extract_rsa_key.py:23` |
| `30 D8 00` | ima | 1 | yes | `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MS450DS0.md:198` |
| `30 D8 01` | ima | 1 | yes | `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MS450DS0.md:199` |
| `30 D8 07` | ima | 1 | yes | `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MS450DS0.md:200` |
| `31 00 95` | egr | 1 | NO | `data/staged/wp35_hkmc_cn/repos/denza-lab/docs/vehicle-data-findings.md:4203` |
| `31 01 00` | abs | 1 | yes | `data/hyundai/gds4all/decrypted_xef/keyvalue.xml:25280` |
| `31 01 AA` | bms | 1 | yes | `data/staged/wp35_hkmc_cn/extract_wp35.py:1406` |
| `31 01 D4` | actuator | 1 | yes | `data/staged/wp34_opel/extracted/psa_re_opel_platform_routines.json:35142` |
| `31 01 D5` | actuator | 1 | yes | `data/staged/wp34_opel/extracted/psa_re_opel_platform_routines.json:34950` |
| `31 01 D7` | oil | 1 | yes | `data/staged/wp34_opel/extracted/psa_re_opel_platform_routines.json:29611` |
| `31 03 00` | sas | 1 | yes | `data/hyundai/gds4all/decrypted_xef/keyvalue.xml:25273` |
| `31 03 20` | bleed | 1 | yes | `data/ev/nexon/ROUTINE_CONTROL.md:33` |
| `31 03 AA` | bms | 1 | yes | `data/staged/wp35_hkmc_cn/extract_wp35.py:1407` |
| `31 03 F0` | ima | 1 | yes | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/bmw_sgbd_service_hex_wp33.json:946` |
| `31 0D 01` | fap | 1 | yes | `data/renault/wp19_deep_hunt/Renault_Studio/packages/core-uds/brands/renault_dacia/wizards/injectors_dpf.ts:560` |
| `31 11 00` | injector | 1 | yes | `data/hyundai/gds4all/decrypted_xef/keyvalue.xml:26298` |
| `31 33 34` | sas | 1 | NO | `data/staged/wp35_hkmc_cn/repos/denza-lab/tools/design-canvas/luminofor/fixtures.js:978` |
| `31 FA 00` | egr | 1 | yes | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/docs/history/specs/2026-11-30-native-parity-review.md:27` |
| `3B 01 04` | ima | 1 | yes | `data/toyota/gon7187-techstream/docs/utility-ex-powertrain.md:314` |
| `3B 02 00` | egr | 1 | yes | `data/renault/wp19_deep_hunt/Renault_Studio/packages/core-uds/actuators.ts:752` |
| `3B 1F 01` | epb | 1 | yes | `data/staged/wp35_jp_lcv/extracted/mitsubishi_honda_toyota_local_check.json:10085` |
| `3B 23 01` | dpf | 1 | yes | `data/staged/wp35_jp_lcv/extracted/mitsubishi_honda_toyota_local_check.json:10098` |
| `3B 2A 00` | epb | 1 | yes | `data/hyundai/gds4all/decrypted_xef/keyvalue.xml:23183` |
| `3B 46 01` | oil | 1 | yes | `data/bmw/node-bmw-ref/ibus/e53/log-e53.txt:273` |
| `3B 99 00` | actuator | 1 | yes | `data/staged/wp34_opel/downloads/Mearman-obd/test/host-generic.test.ts:322` |
| `3B DA 00` | ima | 1 | yes | `data/hyundai/gds4all/decrypted_xef/keyvalue (copy).xml:1` |
| `AE 0B 00` | actuator | 1 | yes | `data/staged/wp34_opel/extracted/openlan_opel_family_crosslabel.json:4507` |
| `AE 0D 00` | actuator | 1 | yes | `data/staged/wp34_opel/extracted/openlan_opel_family_crosslabel.json:4657` |
| `AE 12 00` | actuator | 1 | yes | `data/staged/wp34_opel/extracted/openlan_opel_family_crosslabel.json:5357` |
| `AE 13 00` | actuator | 1 | yes | `data/staged/wp34_opel/extracted/openlan_opel_family_crosslabel.json:5457` |
| `AE 14 00` | actuator | 1 | yes | `data/staged/wp34_opel/extracted/openlan_opel_family_crosslabel.json:5557` |
| `AE 15 00` | actuator | 1 | yes | `data/staged/wp34_opel/extracted/openlan_opel_family_crosslabel.json:5607` |
| `AE 16 00` | actuator | 1 | yes | `data/staged/wp34_opel/extracted/openlan_opel_family_crosslabel.json:5657` |
| `AE 35 00` | actuator | 1 | yes | `data/staged/wp34_opel/extracted/openlan_opel_family_crosslabel.json:5807` |
| `AE 39 00` | actuator | 1 | yes | `data/staged/wp34_opel/extracted/openlan_opel_family_crosslabel.json:5857` |
| `AE A1 00` | actuator | 1 | yes | `data/staged/wp34_opel/extracted/openlan_opel_family_crosslabel.json:5907` |
| `AE C3 00` | actuator | 1 | yes | `data/staged/wp34_opel/extracted/openlan_opel_family_crosslabel.json:6057` |

## Uncovered findings

| File | Line | Signature | Keyword | Snippet |
|---|---:|---|---|---|
| `data/bmw/gtsulaia-bimmercode/js/admin_utils.js` | 9 | `30 15 15` | ima | `return `data:image/svg+xml;utf8,<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 100 100' fill='%23ccc'><circle cx='50' cy='50' r='50' fill='%23333'/><path d='M50 25a15 15 0...` |
| `data/bmw/node-bmw-ref/ibus/bus-lib-full.txt` | 264 | `30 19 80` | oil | `30 19 80 1A 37 04 43 48 45 43 4B 20 43 4F 4F 4C 41 4E 54 20 4C 45 56 45 4C 20 E4,CCM --> IKE: IKE Text/Gong, "CHECK COOLANT LEVEL " Clear Gong_off Warning_symbol_off` |
| `data/bmw/node-bmw-ref/ibus/bus-lib-full.txt` | 265 | `30 19 80` | oil | `30 19 80 1A 37 04 43 48 45 43 4B 20 45 4E 47 49 4E 45 20 4F 49 4C 20 4C 45 56 FD,CCM --> IKE: IKE Text/Gong, "CHECK ENGINE OIL LEV" Clear Gong_off Warning_symbol_off` |
| `data/bmw/node-bmw-ref/ibus/bus-lib-full.txt` | 266 | `30 19 80` | oil | `30 19 80 1A 37 04 45 4E 47 49 4E 45 20 46 41 49 4C 53 41 46 45 20 50 52 4F 47 97,CCM --> IKE: IKE Text/Gong, "ENGINE FAILSAFE PROG" Clear Gong_off Warning_symbol_off` |
| `data/bmw/node-bmw-ref/ibus/bus-lib-full.txt` | 267 | `30 19 80` | oil | `30 19 80 1A 37 08 4B 45 59 20 49 4E 20 49 47 4E 49 54 49 4F 4E 20 4C 4F 43 4B E2,CCM --> IKE: IKE Text/Gong, "KEY IN IGNITION LOCK" Clear Gong_off Warning_symbol_off` |
| `data/bmw/node-bmw-ref/ibus/bus-lib-full.txt` | 268 | `3B 03 80` | oil | `3B 03 80 10 A8,GT --> IKE: Ignition status request` |
| `data/bmw/node-bmw-ref/ibus/bus-lib-full.txt` | 1370 | `30 02 C0` | oil | `80 0A BF 17 1F 30 02 C0 60 32 CC 51,IKE --> GLO: Odometer: 143,391 km` |
| `data/bmw/node-bmw-ref/ibus/bus-lib.txt` | 258 | `30 80 1A` | oil | `30 80 1A 37 04 43 48 45 43 4B 20 43 4F 4F 4C 41 4E 54 20 4C 45 56 45 4C 20,CCM --> IKE IKE Text/Gong "CHECK COOLANT LEVEL " Clear Gong_off Warning_symbol_off` |
| `data/bmw/node-bmw-ref/ibus/bus-lib.txt` | 259 | `30 80 1A` | oil | `30 80 1A 37 04 43 48 45 43 4B 20 45 4E 47 49 4E 45 20 4F 49 4C 20 4C 45 56,CCM --> IKE IKE Text/Gong "CHECK ENGINE OIL LEV" Clear Gong_off Warning_symbol_off` |
| `data/bmw/node-bmw-ref/ibus/bus-lib.txt` | 260 | `30 80 1A` | oil | `30 80 1A 37 04 45 4E 47 49 4E 45 20 46 41 49 4C 53 41 46 45 20 50 52 4F 47,CCM --> IKE IKE Text/Gong "ENGINE FAILSAFE PROG" Clear Gong_off Warning_symbol_off` |
| `data/bmw/node-bmw-ref/ibus/bus-lib.txt` | 261 | `30 80 1A` | oil | `30 80 1A 37 08 4B 45 59 20 49 4E 20 49 47 4E 49 54 49 4F 4E 20 4C 4F 43 4B,CCM --> IKE IKE Text/Gong "KEY IN IGNITION LOCK" Clear Gong_off Warning_symbol_off` |
| `data/bmw/node-bmw-ref/ibus/bus-lib.txt` | 262 | `30 BF 02` | oil | `30 BF 02 00,CCM --> GLO Device status ready` |
| `data/bmw/node-bmw-ref/ibus/fmt-bus-lib.csv` | 258 | `30 80 1A` | oil | `30 80 1A 37 04 43 48 45 43 4B 20 43 4F 4F 4C 41 4E 54 20 4C 45 56 45 4C 20,CCM,IKE,IKE Text/Gong "CHECK COOLANT LEVEL " Clear Gong_off Warning_symbol_off` |
| `data/bmw/node-bmw-ref/ibus/fmt-bus-lib.csv` | 259 | `30 80 1A` | oil | `30 80 1A 37 04 43 48 45 43 4B 20 45 4E 47 49 4E 45 20 4F 49 4C 20 4C 45 56,CCM,IKE,IKE Text/Gong "CHECK ENGINE OIL LEV" Clear Gong_off Warning_symbol_off` |
| `data/bmw/node-bmw-ref/ibus/fmt-bus-lib.csv` | 260 | `30 80 1A` | oil | `30 80 1A 37 04 45 4E 47 49 4E 45 20 46 41 49 4C 53 41 46 45 20 50 52 4F 47,CCM,IKE,IKE Text/Gong "ENGINE FAILSAFE PROG" Clear Gong_off Warning_symbol_off` |
| `data/bmw/node-bmw-ref/ibus/fmt-bus-lib.csv` | 261 | `30 80 1A` | oil | `30 80 1A 37 08 4B 45 59 20 49 4E 20 49 47 4E 49 54 49 4F 4E 20 4C 4F 43 4B,CCM,IKE,IKE Text/Gong "KEY IN IGNITION LOCK" Clear Gong_off Warning_symbol_off` |
| `data/bmw/node-bmw-ref/ibus/fmt-bus-lib.csv` | 262 | `30 BF 02` | oil | `30 BF 02 00,CCM,GLO,Device status ready` |
| `data/bmw/node-bmw-ref/ibus/fmt-bus-lib.csv` | 263 | `30 BF 02` | oil | `30 BF 02 01,CCM,GLO,Device status ready after Reset` |
| `data/bmw/node-bmw-ref/ibus/e53/log-e53-filter.txt` | 88 | `30 02 C0` | oil | `80 0A BF 17 1F 30 02 C0 60 32 CC 51,IKE --> GLO : Odometer: 143,391 km` |
| `data/bmw/node-bmw-ref/ibus/e53/log-e53-filter.txt` | 89 | `31 37 3A` | oil | `80 0C E7 24 01 00 31 37 3A 34 39 20 20 7F,IKE --> ANZV: Update Text: Layout=Time Flags= F0="17:49 "` |
| `data/bmw/node-bmw-ref/ibus/e53/log-e53-filter.txt` | 90 | `31 37 3A` | oil | `80 0C E7 24 01 00 31 37 3A 35 30 20 20 77,IKE --> ANZV: Update Text: Layout=Time Flags= F0="17:50 "` |
| `data/bmw/node-bmw-ref/ibus/e53/log-e53-filter.txt` | 90 | `30 20 20` | oil | `80 0C E7 24 01 00 31 37 3A 35 30 20 20 77,IKE --> ANZV: Update Text: Layout=Time Flags= F0="17:50 "` |
| `data/bmw/node-bmw-ref/ibus/e53/log-e53-filter.txt` | 91 | `30 2E 35` | oil | `80 0C E7 24 03 00 2B 32 30 2E 35 A8 43 95,IKE --> ANZV: Update Text: Layout=Outside_Temp Flags= F0="+20.5°C"` |
| `data/bmw/node-bmw-ref/ibus/e53/log-e53.txt` | 265 | `30 04 BF` | oil | `30 04 BF 51 00 DA` |
| `data/bmw/node-bmw-ref/ibus/e53/log-e53.txt` | 271 | `3B 04 68` | oil | `3B 04 68 45 00 12` |
| `data/bmw/node-bmw-ref/ibus/e53/log-e53.txt` | 275 | `3B 04 BB` | oil | `3B 04 BB 4F 12 D9` |
| `data/bmw/node-bmw-ref/ibus/e53/log-e53.txt` | 277 | `3B 04 F0` | oil | `3B 04 F0 4F 12 92` |
| `data/bmw/node-bmw-ref/ibus/e53/log-e53.txt` | 279 | `3B 80 10` | oil | `50 04 FF 3B 80 10` |
| `data/bmw/node-bmw-ref/ibus/e53/log-e53.txt` | 299 | `3B 90 37` | oil | `50 04 C8 3B 90 37` |
| `data/bmw/node-bmw-ref/ibus/e53/log-e53.txt` | 343 | `30 02 C0` | oil | `80 0A BF 17 1F 30 02 C0 60 32 CC 51` |
| `data/bmw/node-bmw-ref/ibus/e53/log-e53.txt` | 543 | `30 04 BF` | oil | `30 04 BF 51 04 DE` |
| `data/bmw/node-bmw-ref/ibus/e53/log-e53.txt` | 549 | `3B 04 BB` | oil | `3B 04 BB 4F 02 C9` |
| `data/bmw/node-bmw-ref/rls/e46.txt` | 39 | `31 37 2E` | oil | `80 09 FF 24 04 00 31 37 2E 34 4A` |
| `data/bmw/node-bmw-ref/rls/e46.txt` | 63 | `3B 00 90` | oil | `50 04 FF 3B 00 90` |
| `data/bmw/node-bmw-ref/rls/e46.txt` | 72 | `31 39 2E` | oil | `80 09 FF 24 0A 00 31 39 2E 38 46` |
| `data/bmw/node-bmw-ref/rls/e46.txt` | 143 | `31 31 3A` | oil | `80 0C FF 24 01 00 31 31 3A 33 38 41 4D 6B` |
| `data/ev/battery-emulator/Software/src/battery/FORD-MACH-E-BATTERY.h` | 261 | `2F 59 02` | bms | `//(21.92) RX0 7EC [8] 10 2F 59 02 FF C1 9B 00` |
| `data/ev/battery-emulator/Software/src/battery/FORD-MACH-E-BATTERY.h` | 263 | `2F C2 93` | bms | `//(21.92) RX0 7EC [8] 21 AF C1 00 00 2F C2 93` |
| `data/ev/battery-emulator/Software/src/battery/TESLA-BATTERY.cpp` | 2252 | `31 32 30` | bms | `//Pack serial number in ASCII: 00 54 47 33 32 31 32 30 (mux 0) .TG32120 + 01 32 30 30 33 41 48 58 (mux 1) .2003AHX = TG321202003AHX` |
| `data/ev/battery-emulator/Software/src/battery/TESLA-BATTERY.cpp` | 2252 | `30 30 33` | bms | `//Pack serial number in ASCII: 00 54 47 33 32 31 32 30 (mux 0) .TG32120 + 01 32 30 30 33 41 48 58 (mux 1) .2003AHX = TG321202003AHX` |
| `data/ev/dalathegreat-ev-canlogs/BMW i3/Diagnostic Example/test4-vin and status.txt` | 18 | `31 38 39` | ima | `0000 : 62 F1 8C 30 31 35 31 38 39 30 30 34 35 bñ?01518 90045` |
| `data/ev/dalathegreat-ev-canlogs/BMW i3/Diagnostic Example/test4-vin and status.txt` | 18 | `30 30 34` | ima | `0000 : 62 F1 8C 30 31 35 31 38 39 30 30 34 35 bñ?01518 90045` |
| `data/ev/dalathegreat-ev-canlogs/BMW i3/Diagnostic Example/test5-vin ands status.txt` | 50 | `31 83 07` | ima | `0010 : D0 08 34 07 DC FF FF FF FF 31 83 07 DF 07 FC 07 Ð.4.Üÿÿÿ ÿ1?.ß.ü.` |
| `data/ev/ovms-vehicles/vehicle/OVMS.V3/components/vehicle_vwegolf/src/egolf/charger.h` | 33 | `3B 1E 3D` | bms | `// - Battery management (J840) `22 1E 3B 1E 3D 74 48`: pack voltage (U16, 0.25 V), pack current (U16, 0.25 A, offset` |
| `data/ev/ovms-vehicles/vehicle/OVMS.V3/components/vehicle_vwegolf/tests/test_cells.cpp` | 65 | `2E 74 2F` | bms | `CHECK(VWeGolfBmsBatchRequest(14, more) == 0x742D && more == hex("74 2E 74 2F"), "modules 25-27: 742D-742F");` |
| `data/ev/ovms-vehicles/vehicle/OVMS.V3/components/vehicle_vwegolf/tests/test_cells.cpp` | 75 | `2E 50 74` | bms | `CHECK(batch(14, hex("6B 74 2E 50 74 2F 51")) && near(c.temp[24], 13.5) && near(c.temp[25], 0) && near(c.temp[26], 0.5),` |
| `data/ev/ovms-vehicles/vehicle/OVMS.V3/components/vehicle_vwegolf/tests/test_cells.cpp` | 83 | `2E FF 74` | bms | `CHECK(!batch(0, bad) && !batch(14, hex("6B 74 2E FF 74 2F 51")), "fill pattern in one value: no");` |
| `data/global/sensei-caruspex/crates/caruspex-record/tests/fuzz.rs` | 71 | `31 4B 5A` | abs | `"014\r0: 49 02 01 57 56 57\r1: 5A 5A 5A 31 4B 5A 36\r2: 57 31 32 33 34 35 36\r\r>",` |
| `data/global/sensei-caruspex/crates/caruspex-record/tests/fuzz.rs` | 71 | `31 32 33` | abs | `"014\r0: 49 02 01 57 56 57\r1: 5A 5A 5A 31 4B 5A 36\r2: 57 31 32 33 34 35 36\r\r>",` |
| `data/global/sensei-caruspex/crates/caruspex-record/tests/fuzz.rs` | 72 | `31 4B 5A` | abs | `"49 02 01 57 56 57 5A 5A 5A 31 4B 5A 36 57 31 32 33 34 35 36\r\r>",` |
| `data/global/sensei-caruspex/crates/caruspex-record/tests/fuzz.rs` | 72 | `31 32 33` | abs | `"49 02 01 57 56 57 5A 5A 5A 31 4B 5A 36 57 31 32 33 34 35 36\r\r>",` |
| `data/honda/honda-diagnostic-suite/hondascan/src/pat.rs` | 1318 | `2F 8B 5E` | abs | `"HDS PAT tblPids 0x62 layout (same shape as the EAT-P022/EAT-P023-linked 0x12 table, but its own signal rows link to no ECU; not linked to EAT-P018). All 22 0x62 signals are the...` |
| `data/honda/wp18_deep_hunt/HondaDiagnosticSuite/hondascan/src/pat.rs` | 1318 | `2F 8B 5E` | abs | `"HDS PAT tblPids 0x62 layout (same shape as the EAT-P022/EAT-P023-linked 0x12 table, but its own signal rows link to no ECU; not linked to EAT-P018). All 22 0x62 signals are the...` |
| `data/hyundai/gds4all/decrypted_xef/keyvalue.xml` | 23758 | `30 51 33` | ima | `<keyvalue key="3637305133" desc="36 37 30 51 33" xpath="systemtree/addfunction/step/message/request/response/comcode" attr="code"/>` |
| `data/hyundai/gds4all/decrypted_xef/keyvalue.xml` | 23759 | `30 55 32` | ima | `<keyvalue key="3637305532" desc="36 37 30 55 32" xpath="systemtree/addfunction/step/message/request/response/comcode" attr="code"/>` |
| `data/hyundai/gds4all/decrypted_xef/keyvalue.xml` | 26128 | `31 37 30` | sas | `<keyvalue key="8071F1223B0102FFFFFF42480053544539323137302D334D3030314543555F415353592D414626" desc="80 71 F1 22 3B 01 02 FF FF FF 42 48 00 53 54 45 39 32 31 37 30 2D 33 4D 30 3...` |
| `data/hyundai/gds4all/decrypted_xef/keyvalue.xml` | 26128 | `30 30 31` | sas | `<keyvalue key="8071F1223B0102FFFFFF42480053544539323137302D334D3030314543555F415353592D414626" desc="80 71 F1 22 3B 01 02 FF FF FF 42 48 00 53 54 45 39 32 31 37 30 2D 33 4D 30 3...` |
| `data/mercedes/wp24_deep_hunt/om642-edc16cp31/securityaccess.md` | 109 | `2E 60 89` | ima | `88 74 06 4B AA 6C C3 5C BE 40 2E 60 89 11 93 7A` |
| `data/mercedes/wp24_deep_hunt/om642-edc16cp31/securityaccess.md` | 121 | `31 16 97` | ima | `B5 4A BB D8 31 16 97 84 6D A2 33 F0 69 EE 8F 1C` |
| `data/nissan/wp19_deep_hunt/nissan-qashqai-can-info/README.md` | 304 | `3B 80 11` | egr | `\| 00 \| _Supported PIDs 01-1f bitmask_ \|\| `98 3b 80 11` \|` |
| `data/nissan/wp19_deep_hunt/nissan-qashqai-can-info/README.md` | 710 | `AE 00 82` | dpf | `\| 24ef \| _TODO_ \|\| `00 ab 00 ae 00 82 00 28 00 21 00 24 00 09 00 6e 00 03 00 05` \|` |
| `data/nissan/wp19_deep_hunt/nissan-qashqai-can-info/README.md` | 857 | `3B 80 11` | ima | `\| f400 \| _Supported PIDs f401-f41f bitmask_ \|\| `98 3b 80 11` \|` |
| `data/nissan/wp19_deep_hunt/nissan-qashqai-can-info/README.md` | 1022 | `31 33 30` | egr | `\| 84 \|\| `34 42 45 46 31 33 30 32 31 33 35 31 33 30 35 32 31 20 20 20` (ascii 4BEF1302135130521) \|` |
| `data/nissan/wp19_deep_hunt/nissan-qashqai-can-info/README.md` | 1022 | `31 33 35` | egr | `\| 84 \|\| `34 42 45 46 31 33 30 32 31 33 35 31 33 30 35 32 31 20 20 20` (ascii 4BEF1302135130521) \|` |
| `data/nissan/wp19_deep_hunt/nissan-qashqai-can-info/README.md` | 1022 | `31 33 30` | egr | `\| 84 \|\| `34 42 45 46 31 33 30 32 31 33 35 31 33 30 35 32 31 20 20 20` (ascii 4BEF1302135130521) \|` |
| `data/nissan/wp19_deep_hunt/nissan-qashqai-can-info/README.md` | 1022 | `31 20 20` | egr | `\| 84 \|\| `34 42 45 46 31 33 30 32 31 33 35 31 33 30 35 32 31 20 20 20` (ascii 4BEF1302135130521) \|` |
| `data/nissan/wp19_deep_hunt/nissan-qashqai-can-info/README.md` | 1028 | `31 30 52` | dpf | `\| f0 \| Product Number long \| `33 36 31 30 52 46 34 42 45 30 36 36 39 52 00 f4 31 00 00 00 01 01 00 88` (ascii 3610RF4BE0669R)` |
| `data/nissan/wp19_deep_hunt/nissan-qashqai-can-info/README.md` | 1028 | `30 36 36` | dpf | `\| f0 \| Product Number long \| `33 36 31 30 52 46 34 42 45 30 36 36 39 52 00 f4 31 00 00 00 01 01 00 88` (ascii 3610RF4BE0669R)` |
| `data/staged/manuals_pipeline/pdfs/vw_ssp_287.pdf.txt` | 524 | `30 15 31` | abs | `30 15 31` |
| `data/staged/seedkey_and_routines/beemuu/src/js/replay_bundle.test.js` | 179 | `31 33 35` | throttle | `const vinHex = "57 42 41 56 42 31 33 35 30 36 4B 54 31 32 33 34 35";` |
| `data/staged/seedkey_and_routines/beemuu/src/js/replay_bundle.test.js` | 179 | `30 36 4B` | throttle | `const vinHex = "57 42 41 56 42 31 33 35 30 36 4B 54 31 32 33 34 35";` |
| `data/staged/seedkey_and_routines/beemuu/src/js/replay_bundle.test.js` | 179 | `31 32 33` | throttle | `const vinHex = "57 42 41 56 42 31 33 35 30 36 4B 54 31 32 33 34 35";` |
| `data/staged/wp29_asian_ford_years/mondeo-mk4-tdci-obd/README.md` | 32 | `2F 30 31` | dpf | `Podporované: `01 04 05 0B 0C 0D 0F 10 1C 1E 1F 20 21 23 2F 30 31 33 40 41 42 49 4A 4D 4E`.` |
| `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/docs/history/research/native-engine/notes/protocols_and_cable.md` | 279 | `31 80 28` | egr | `- BMW-FAST (sum checksum, verified): `83 F1 01 59 02 7F 4F` (response to `83 01 F1 19 02 ..`); `93 F1 01 62 20 00 01 00 12 28 80 32 80 28 80 31 80 28 01 00 20 28 3E`. — [SIM]` |
| `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/policy/cases/telegram-cases.json` | 552 | `2E 00 00` | egr | `"frame": "A3 12 F1 22 2E 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00",` |
| `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/server/test/obd/reply.test.ts` | 116 | `31 32 33` | ima | `const raw = "7E8 10 14 49 02 01 57 42 41\r7E8 21 53 59 4E 54 48 30 54\r7E8 22 45 53 54 31 32 33 34\r";` |
| `data/staged/wp33_remaining_gaps/renault_dacia/repos/ddt4all-5.6.0/ddt4all560/ecu.py` | 1404 | `30 36 32` | proxi | `can_response = "61 80 30 36 32 36 52 35 37 31 31 35 32 31 36 52 01 99 00 00 00 00 02 00 00 88"` |
| `data/staged/wp33_remaining_gaps/renault_dacia/repos/ddt4all-5.6.0/ddt4all560/ecu.py` | 1404 | `31 31 35` | proxi | `can_response = "61 80 30 36 32 36 52 35 37 31 31 35 32 31 36 52 01 99 00 00 00 00 02 00 00 88"` |
| `data/staged/wp33_remaining_gaps/renault_dacia/repos/ddt4all-5.6.0/ddt4all560/ecu.py` | 1404 | `31 36 52` | proxi | `can_response = "61 80 30 36 32 36 52 35 37 31 31 35 32 31 36 52 01 99 00 00 00 00 02 00 00 88"` |
| `data/staged/wp33_remaining_gaps/renault_dacia/repos/ddt4all-5.6.0/ddt4all560/ecu.py` | 1406 | `31 33 21` | proxi | `can_response = "61 80 82 00 45 15 05 08 32 31 33 21 11 31 39 09 00 09 06 02 05 01 0D 8D 39 00"` |
| `data/staged/wp33_remaining_gaps/renault_dacia/repos/ddt4all-5.6.0/ddt4all560/ecu.py` | 1406 | `31 39 09` | proxi | `can_response = "61 80 82 00 45 15 05 08 32 31 33 21 11 31 39 09 00 09 06 02 05 01 0D 8D 39 00"` |
| `data/staged/wp33_remaining_gaps/renault_dacia/repos/ddt4all-5.6.0/ddt4all560/ecu.py` | 1409 | `31 33 82` | proxi | `can_response = "61 80 82 00 44 66 27 44 32 31 33 82 00 38 71 38 00 A7 75 00 56 05 02 01 00 00"` |
| `data/staged/wp33_remaining_gaps/renault_dacia/repos/renault_dacia_ddt4all/src/ddt4all/core/ecu/ecu_scanner.py` | 54 | `30 36 32` | proxi | `can_response = "61 80 30 36 32 36 52 35 37 31 31 35 32 31 36 52 01 99 00 00 00 00 02 00 00 88"` |
| `data/staged/wp33_remaining_gaps/renault_dacia/repos/renault_dacia_ddt4all/src/ddt4all/core/ecu/ecu_scanner.py` | 54 | `31 31 35` | proxi | `can_response = "61 80 30 36 32 36 52 35 37 31 31 35 32 31 36 52 01 99 00 00 00 00 02 00 00 88"` |
| `data/staged/wp33_remaining_gaps/renault_dacia/repos/renault_dacia_ddt4all/src/ddt4all/core/ecu/ecu_scanner.py` | 54 | `31 36 52` | proxi | `can_response = "61 80 30 36 32 36 52 35 37 31 31 35 32 31 36 52 01 99 00 00 00 00 02 00 00 88"` |
| `data/staged/wp33_remaining_gaps/renault_dacia/repos/renault_dacia_ddt4all/src/ddt4all/core/ecu/ecu_scanner.py` | 56 | `31 33 21` | proxi | `can_response = "61 80 82 00 45 15 05 08 32 31 33 21 11 31 39 09 00 09 06 02 05 01 0D 8D 39 00"` |
| `data/staged/wp33_remaining_gaps/renault_dacia/repos/renault_dacia_ddt4all/src/ddt4all/core/ecu/ecu_scanner.py` | 56 | `31 39 09` | proxi | `can_response = "61 80 82 00 45 15 05 08 32 31 33 21 11 31 39 09 00 09 06 02 05 01 0D 8D 39 00"` |
| `data/staged/wp33_remaining_gaps/renault_dacia/repos/renault_dacia_ddt4all/src/ddt4all/core/ecu/ecu_scanner.py` | 59 | `31 33 82` | proxi | `can_response = "61 80 82 00 44 66 27 44 32 31 33 82 00 38 71 38 00 A7 75 00 56 05 02 01 00 00"` |
| `data/staged/wp33_remaining_gaps/toyota_hkmc/kaikozlov__ghidra_rh850/docs/diagnostics/application.md` | 59 | `2E 31 34` | ima | `10 11 14 19 22 23 27 28 2E 31 34 36 37 3E 85 AB BA` |
| `data/staged/wp33_remaining_gaps/toyota_hkmc/kaikozlov__ghidra_rh850/docs/variants/camry-2026-live-baseline.md` | 1559 | `30 00 28` | ima | `call's CTS queue entry: `30 00 28 00 00 00 00 00`, source PDU `0x0801`, CAN ID` |
| `data/staged/wp33_v1_other_brands/mitsubishi/ecu-explorer/specs/EVO_X_KERNEL_RESEARCH.md` | 387 | `2E 7F F0` | sas | `For example, wire bytes `cc fb 54 d4` decode to `2e 7f f0 00`, which` |
| `data/staged/wp33_v1_other_brands/mitsubishi/ecu-explorer/specs/table-editing.md` | 786 | `30 40 50` | abs | `10 20 30 40 50 60` |
| `data/staged/wp34_fiat_proxi/extracted/web_proxi_findings_wp34.json` | 1508 | `30 34 31` | proxi | `"detail": "Alfaholicy thread reports Giulietta PROXI lengths 152, 157, 250 bytes occur; byte 106 defines PROXI length and must be changed to 0xFA for 250 bytes when extending. S...` |
| `data/staged/wp34_fiat_proxi/extracted/wp34_proxi_deduped.json` | 493 | `30 34 31` | proxi | `"detail": "Alfaholicy thread reports Giulietta PROXI lengths 152, 157, 250 bytes occur; byte 106 defines PROXI length and must be changed to 0xFA for 250 bytes when extending. S...` |
| `data/staged/wp34_hkmc_coding/repos/CAR-OBD-Dashboard-AI/sample_data/creta/modules.json` | 272 | `31 30 30` | egr | `"hex": "62 F1 93 31 30 30"` |
| `data/staged/wp34_hkmc_coding/repos/CAR-OBD-Dashboard-AI/sample_data/creta/modules.json` | 278 | `31 30 31` | egr | `"hex": "62 F1 95 31 30 31"` |
| `data/staged/wp34_hkmc_coding/repos/hyundai-kia-gen5w-navi-firmware/.claude/memory/re_findings.md` | 24 | `30 0E D0` | ima | `\| `appnavi.tar` \| `75 73 74 61 72` @257 \| `e1 30 0e d0` \| Cifrado AES \|` |
| `data/staged/wp34_hkmc_coding/repos/hyundai-kia-gen5w-navi-firmware/docs/estructura_ficheros.md` | 215 | `30 0E D0` | ima | `Aplicación de navegación HERE. A pesar de la extensión `.tar`, los primeros bytes (`e1 30 0e d0 ...`) no corresponden al magic de TAR POSIX (`75 73 74 61 72` a offset 257). Está...` |
| `data/staged/wp34_opel/downloads/Mearman-obd/test/host-generic.test.ts` | 328 | `30 20 07` | actuator | `request: "30 20 07 01",` |
| `data/staged/wp34_opel/downloads/gminfo_resources/diagnostics/GM_CAN_UDS_REFERENCE.md` | 687 | `2E 2F 31` | ima | ``0x1CCA8`–`0x1CCA9` = `00 00`), then `10 11 14 19 22 23 27 28 2A 2C 2E 2F 31 34 36 37 3E 85` — notably` |
| `data/staged/wp34_opel/downloads/gminfo_resources/evidence/session-logs/security_assessment_20DEC25.txt` | 708 | `31 30 32` | ima | `5A 52 46 31 30 32 31 34 33 20 41 00 5A` |
| `data/staged/wp34_opel/downloads/gminfo_resources/evidence/session-logs/security_assessment_20DEC25.txt` | 708 | `31 34 33` | ima | `5A 52 46 31 30 32 31 34 33 20 41 00 5A` |
| `data/staged/wp34_opel/downloads/gminfo_resources/evidence/session-logs/security_assessment_20DEC25.txt` | 756 | `31 30 32` | ima | `Before: 5A 52 46 31 30 32 31 34 33 20 41 00 5A` |
| `data/staged/wp34_opel/downloads/gminfo_resources/evidence/session-logs/security_assessment_20DEC25.txt` | 756 | `31 34 33` | ima | `Before: 5A 52 46 31 30 32 31 34 33 20 41 00 5A` |
| `data/staged/wp34_opel/downloads/gminfo_resources/platform/vip_ipc_ghs.md` | 354 | `31 20 30` | egr | `0a 3b 12 13 31 39 37 30 2d 30 31 2d 30 31 20 30 30 3a 30 33 3a 31 39` |
| `data/staged/wp34_opel/downloads/gminfo_resources/platform/vip_ipc_ghs.md` | 354 | `30 3A 30` | egr | `0a 3b 12 13 31 39 37 30 2d 30 31 2d 30 31 20 30 30 3a 30 33 3a 31 39` |
| `data/staged/wp34_opel/downloads/gminfo_resources/platform/vip_ipc_ghs.md` | 354 | `31 39 1A` | egr | `0a 3b 12 13 31 39 37 30 2d 30 31 2d 30 31 20 30 30 3a 30 33 3a 31 39 1a 24 56 50 20 46 61 69 6c 75 72 65 20 49 44 3a 20 30 30 37 2c 20 45` |
| `data/staged/wp34_opel/downloads/gminfo_resources/platform/vip_ipc_ghs.md` | 355 | `30 30 37` | egr | `1a 24 56 50 20 46 61 69 6c 75 72 65 20 49 44 3a 20 30 30 37 2c 20 45` |
| `data/staged/wp34_opel/downloads/gminfo_resources/platform/vip_ipc_ghs.md` | 356 | `30 78 30` | egr | `72 72 6f 72 20 49 44 3a 20 30 78 30 43 30 33 10 01` |
| `data/staged/wp34_opel/downloads/gminfo_resources/platform/vip_ipc_ghs.md` | 356 | `30 33 10` | egr | `72 72 6f 72 20 49 44 3a 20 30 78 30 43 30 33 10 01` |
| `data/staged/wp34_vag/repos/pashokitsme-vagcan/research/.archive/clone-crypto.md` | 362 | `3B 24 45` | ima | ``56 51 54 3b 24 45 15 21 03 54 1a 34 54 82 10 4c`; row 4 (engine `f3`) at `iv + 0x40` =` |
| `data/staged/wp34_vag/repos/pashokitsme-vagcan/research/.archive/vag-hex-framing.md` | 343 | `AE DA 7C` | ima | `b8 REQ block f3 9f 44 dd 7c 5f 01 8b ed ae da 7c 9c 3a fb fd` |
| `data/staged/wp34_vag/repos/pashokitsme-vagcan/research/.archive/clb-crack/hwbp_ivtable.windbg.txt` | 20 | `3B 24 45` | sas | `.echo ==== VERIFY IV_TABLE[0] (expect 56 51 54 3b 24 45 15 21 ...) ====` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 1287 | `30 15 15` | ima | `"signature": "30 15 15",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 1298 | `30 19 80` | oil | `"signature": "30 19 80",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 1300 | `30 19 80` | oil | `"snippet": "30 19 80 1A 37 04 43 48 45 43 4B 20 43 4F 4F 4C 41 4E 54 20 4C 45 56 45 4C 20 E4,CCM --> IKE: IKE Text/Gong, \"CHECK COOLANT LEVEL \" Clear Gong_off Warning_symbol_o...` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 1309 | `30 19 80` | oil | `"signature": "30 19 80",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 1311 | `30 19 80` | oil | `"snippet": "30 19 80 1A 37 04 43 48 45 43 4B 20 45 4E 47 49 4E 45 20 4F 49 4C 20 4C 45 56 FD,CCM --> IKE: IKE Text/Gong, \"CHECK ENGINE OIL LEV\" Clear Gong_off Warning_symbol_o...` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 1320 | `30 19 80` | oil | `"signature": "30 19 80",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 1322 | `30 19 80` | oil | `"snippet": "30 19 80 1A 37 04 45 4E 47 49 4E 45 20 46 41 49 4C 53 41 46 45 20 50 52 4F 47 97,CCM --> IKE: IKE Text/Gong, \"ENGINE FAILSAFE PROG\" Clear Gong_off Warning_symbol_o...` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 1331 | `30 19 80` | oil | `"signature": "30 19 80",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 1333 | `30 19 80` | oil | `"snippet": "30 19 80 1A 37 08 4B 45 59 20 49 4E 20 49 47 4E 49 54 49 4F 4E 20 4C 4F 43 4B E2,CCM --> IKE: IKE Text/Gong, \"KEY IN IGNITION LOCK\" Clear Gong_off Warning_symbol_o...` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 1342 | `3B 03 80` | oil | `"signature": "3B 03 80",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 1344 | `3B 03 80` | oil | `"snippet": "3B 03 80 10 A8,GT --> IKE: Ignition status request",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 1353 | `30 02 C0` | oil | `"signature": "30 02 C0",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 1355 | `30 02 C0` | oil | `"snippet": "80 0A BF 17 1F 30 02 C0 60 32 CC 51,IKE --> GLO: Odometer: 143,391 km",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 1364 | `30 80 1A` | oil | `"signature": "30 80 1A",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 1366 | `30 80 1A` | oil | `"snippet": "30 80 1A 37 04 43 48 45 43 4B 20 43 4F 4F 4C 41 4E 54 20 4C 45 56 45 4C 20,CCM --> IKE IKE Text/Gong \"CHECK COOLANT LEVEL \" Clear Gong_off Warning_symbol_off",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 1375 | `30 80 1A` | oil | `"signature": "30 80 1A",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 1377 | `30 80 1A` | oil | `"snippet": "30 80 1A 37 04 43 48 45 43 4B 20 45 4E 47 49 4E 45 20 4F 49 4C 20 4C 45 56,CCM --> IKE IKE Text/Gong \"CHECK ENGINE OIL LEV\" Clear Gong_off Warning_symbol_off",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 1386 | `30 80 1A` | oil | `"signature": "30 80 1A",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 1388 | `30 80 1A` | oil | `"snippet": "30 80 1A 37 04 45 4E 47 49 4E 45 20 46 41 49 4C 53 41 46 45 20 50 52 4F 47,CCM --> IKE IKE Text/Gong \"ENGINE FAILSAFE PROG\" Clear Gong_off Warning_symbol_off",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 1397 | `30 80 1A` | oil | `"signature": "30 80 1A",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 1399 | `30 80 1A` | oil | `"snippet": "30 80 1A 37 08 4B 45 59 20 49 4E 20 49 47 4E 49 54 49 4F 4E 20 4C 4F 43 4B,CCM --> IKE IKE Text/Gong \"KEY IN IGNITION LOCK\" Clear Gong_off Warning_symbol_off",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 1408 | `30 BF 02` | oil | `"signature": "30 BF 02",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 1410 | `30 BF 02` | oil | `"snippet": "30 BF 02 00,CCM --> GLO Device status ready",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 1419 | `30 80 1A` | oil | `"signature": "30 80 1A",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 1421 | `30 80 1A` | oil | `"snippet": "30 80 1A 37 04 43 48 45 43 4B 20 43 4F 4F 4C 41 4E 54 20 4C 45 56 45 4C 20,CCM,IKE,IKE Text/Gong \"CHECK COOLANT LEVEL \" Clear Gong_off Warning_symbol_off",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 1430 | `30 80 1A` | oil | `"signature": "30 80 1A",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 1432 | `30 80 1A` | oil | `"snippet": "30 80 1A 37 04 43 48 45 43 4B 20 45 4E 47 49 4E 45 20 4F 49 4C 20 4C 45 56,CCM,IKE,IKE Text/Gong \"CHECK ENGINE OIL LEV\" Clear Gong_off Warning_symbol_off",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 1441 | `30 80 1A` | oil | `"signature": "30 80 1A",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 1443 | `30 80 1A` | oil | `"snippet": "30 80 1A 37 04 45 4E 47 49 4E 45 20 46 41 49 4C 53 41 46 45 20 50 52 4F 47,CCM,IKE,IKE Text/Gong \"ENGINE FAILSAFE PROG\" Clear Gong_off Warning_symbol_off",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 1452 | `30 80 1A` | oil | `"signature": "30 80 1A",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 1454 | `30 80 1A` | oil | `"snippet": "30 80 1A 37 08 4B 45 59 20 49 4E 20 49 47 4E 49 54 49 4F 4E 20 4C 4F 43 4B,CCM,IKE,IKE Text/Gong \"KEY IN IGNITION LOCK\" Clear Gong_off Warning_symbol_off",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 1463 | `30 BF 02` | oil | `"signature": "30 BF 02",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 1465 | `30 BF 02` | oil | `"snippet": "30 BF 02 00,CCM,GLO,Device status ready",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 1474 | `30 BF 02` | oil | `"signature": "30 BF 02",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 1476 | `30 BF 02` | oil | `"snippet": "30 BF 02 01,CCM,GLO,Device status ready after Reset",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 1485 | `30 02 C0` | oil | `"signature": "30 02 C0",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 1487 | `30 02 C0` | oil | `"snippet": "80 0A BF 17 1F 30 02 C0 60 32 CC 51,IKE --> GLO : Odometer: 143,391 km",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 1496 | `31 37 3A` | oil | `"signature": "31 37 3A",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 1498 | `31 37 3A` | oil | `"snippet": "80 0C E7 24 01 00 31 37 3A 34 39 20 20 7F,IKE --> ANZV: Update Text: Layout=Time Flags= F0=\"17:49 \"",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 1507 | `31 37 3A` | oil | `"signature": "31 37 3A",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 1509 | `31 37 3A` | oil | `"snippet": "80 0C E7 24 01 00 31 37 3A 35 30 20 20 77,IKE --> ANZV: Update Text: Layout=Time Flags= F0=\"17:50 \"",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 1509 | `30 20 20` | oil | `"snippet": "80 0C E7 24 01 00 31 37 3A 35 30 20 20 77,IKE --> ANZV: Update Text: Layout=Time Flags= F0=\"17:50 \"",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 1518 | `30 20 20` | oil | `"signature": "30 20 20",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 1520 | `31 37 3A` | oil | `"snippet": "80 0C E7 24 01 00 31 37 3A 35 30 20 20 77,IKE --> ANZV: Update Text: Layout=Time Flags= F0=\"17:50 \"",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 1520 | `30 20 20` | oil | `"snippet": "80 0C E7 24 01 00 31 37 3A 35 30 20 20 77,IKE --> ANZV: Update Text: Layout=Time Flags= F0=\"17:50 \"",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 1529 | `30 2E 35` | oil | `"signature": "30 2E 35",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 1531 | `30 2E 35` | oil | `"snippet": "80 0C E7 24 03 00 2B 32 30 2E 35 A8 43 95,IKE --> ANZV: Update Text: Layout=Outside_Temp Flags= F0=\"+20.5°C\"",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 1540 | `30 04 BF` | oil | `"signature": "30 04 BF",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 1542 | `30 04 BF` | oil | `"snippet": "30 04 BF 51 00 DA",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 1551 | `3B 04 68` | oil | `"signature": "3B 04 68",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 1553 | `3B 04 68` | oil | `"snippet": "3B 04 68 45 00 12",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 1562 | `3B 04 BB` | oil | `"signature": "3B 04 BB",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 1564 | `3B 04 BB` | oil | `"snippet": "3B 04 BB 4F 12 D9",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 1573 | `3B 04 F0` | oil | `"signature": "3B 04 F0",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 1575 | `3B 04 F0` | oil | `"snippet": "3B 04 F0 4F 12 92",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 1584 | `3B 80 10` | oil | `"signature": "3B 80 10",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 1586 | `3B 80 10` | oil | `"snippet": "50 04 FF 3B 80 10",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 1595 | `3B 90 37` | oil | `"signature": "3B 90 37",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 1597 | `3B 90 37` | oil | `"snippet": "50 04 C8 3B 90 37",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 1606 | `30 02 C0` | oil | `"signature": "30 02 C0",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 1608 | `30 02 C0` | oil | `"snippet": "80 0A BF 17 1F 30 02 C0 60 32 CC 51",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 1617 | `30 04 BF` | oil | `"signature": "30 04 BF",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 1619 | `30 04 BF` | oil | `"snippet": "30 04 BF 51 04 DE",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 1628 | `3B 04 BB` | oil | `"signature": "3B 04 BB",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 1630 | `3B 04 BB` | oil | `"snippet": "3B 04 BB 4F 02 C9",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 1639 | `31 37 2E` | oil | `"signature": "31 37 2E",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 1641 | `31 37 2E` | oil | `"snippet": "80 09 FF 24 04 00 31 37 2E 34 4A",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 1650 | `3B 00 90` | oil | `"signature": "3B 00 90",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 1652 | `3B 00 90` | oil | `"snippet": "50 04 FF 3B 00 90",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 1661 | `31 39 2E` | oil | `"signature": "31 39 2E",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 1663 | `31 39 2E` | oil | `"snippet": "80 09 FF 24 0A 00 31 39 2E 38 46",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 1672 | `31 31 3A` | oil | `"signature": "31 31 3A",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 1674 | `31 31 3A` | oil | `"snippet": "80 0C FF 24 01 00 31 31 3A 33 38 41 4D 6B",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 1749 | `2F 59 02` | bms | `"signature": "2F 59 02",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 1751 | `2F 59 02` | bms | `"snippet": "//(21.92) RX0 7EC [8] 10 2F 59 02 FF C1 9B 00",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 1760 | `2F C2 93` | bms | `"signature": "2F C2 93",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 1762 | `2F C2 93` | bms | `"snippet": "//(21.92) RX0 7EC [8] 21 AF C1 00 00 2F C2 93",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 1771 | `31 32 30` | bms | `"signature": "31 32 30",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 1773 | `31 32 30` | bms | `"snippet": "//Pack serial number in ASCII: 00 54 47 33 32 31 32 30 (mux 0) .TG32120 + 01 32 30 30 33 41 48 58 (mux 1) .2003AHX = TG321202003AHX",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 1773 | `30 30 33` | bms | `"snippet": "//Pack serial number in ASCII: 00 54 47 33 32 31 32 30 (mux 0) .TG32120 + 01 32 30 30 33 41 48 58 (mux 1) .2003AHX = TG321202003AHX",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 1782 | `30 30 33` | bms | `"signature": "30 30 33",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 1784 | `31 32 30` | bms | `"snippet": "//Pack serial number in ASCII: 00 54 47 33 32 31 32 30 (mux 0) .TG32120 + 01 32 30 30 33 41 48 58 (mux 1) .2003AHX = TG321202003AHX",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 1784 | `30 30 33` | bms | `"snippet": "//Pack serial number in ASCII: 00 54 47 33 32 31 32 30 (mux 0) .TG32120 + 01 32 30 30 33 41 48 58 (mux 1) .2003AHX = TG321202003AHX",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 1793 | `31 38 39` | egr | `"signature": "31 38 39",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 1795 | `30 31 35` | egr | `"snippet": "0000 : 62 F1 8C 30 31 35 31 38 39 30 30 34 35 bñ?01518 90045",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 1795 | `31 38 39` | egr | `"snippet": "0000 : 62 F1 8C 30 31 35 31 38 39 30 30 34 35 bñ?01518 90045",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 1795 | `30 30 34` | egr | `"snippet": "0000 : 62 F1 8C 30 31 35 31 38 39 30 30 34 35 bñ?01518 90045",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 1804 | `30 30 34` | egr | `"signature": "30 30 34",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 1806 | `30 31 35` | egr | `"snippet": "0000 : 62 F1 8C 30 31 35 31 38 39 30 30 34 35 bñ?01518 90045",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 1806 | `31 38 39` | egr | `"snippet": "0000 : 62 F1 8C 30 31 35 31 38 39 30 30 34 35 bñ?01518 90045",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 1806 | `30 30 34` | egr | `"snippet": "0000 : 62 F1 8C 30 31 35 31 38 39 30 30 34 35 bñ?01518 90045",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 1815 | `31 83 07` | egr | `"signature": "31 83 07",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 1817 | `31 83 07` | egr | `"snippet": "0010 : D0 08 34 07 DC FF FF FF FF 31 83 07 DF 07 FC 07 Ð.4.Üÿÿÿ ÿ1?.ß.ü.",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 1837 | `3B 1E 3D` | bms | `"signature": "3B 1E 3D",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 1839 | `3B 1E 3D` | bms | `"snippet": "// - Battery management (J840) `22 1E 3B 1E 3D 74 48`: pack voltage (U16, 0.25 V), pack current (U16, 0.25 A, offset",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 1848 | `2E 74 2F` | bms | `"signature": "2E 74 2F",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 1850 | `2E 74 2F` | bms | `"snippet": "CHECK(VWeGolfBmsBatchRequest(14, more) == 0x742D && more == hex(\"74 2E 74 2F\"), \"modules 25-27: 742D-742F\");",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 1852 | `2E 74 2F` | bms | `"reason": "Batch request / fill-pattern test bytes (\"74 2E 74 2F\", \"6B 74 2E 50 74 2F 51\", \"6B 74 2E FF 74 2F 51\"); module IDs/padding, not service 0x2E",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 1852 | `2E 50 74` | bms | `"reason": "Batch request / fill-pattern test bytes (\"74 2E 74 2F\", \"6B 74 2E 50 74 2F 51\", \"6B 74 2E FF 74 2F 51\"); module IDs/padding, not service 0x2E",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 1852 | `2E FF 74` | bms | `"reason": "Batch request / fill-pattern test bytes (\"74 2E 74 2F\", \"6B 74 2E 50 74 2F 51\", \"6B 74 2E FF 74 2F 51\"); module IDs/padding, not service 0x2E",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 1859 | `2E 50 74` | bms | `"signature": "2E 50 74",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 1861 | `2E 50 74` | bms | `"snippet": "CHECK(batch(14, hex(\"6B 74 2E 50 74 2F 51\")) && near(c.temp[24], 13.5) && near(c.temp[25], 0) && near(c.temp[26], 0.5),",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 1863 | `2E 74 2F` | bms | `"reason": "Batch request / fill-pattern test bytes (\"74 2E 74 2F\", \"6B 74 2E 50 74 2F 51\", \"6B 74 2E FF 74 2F 51\"); module IDs/padding, not service 0x2E",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 1863 | `2E 50 74` | bms | `"reason": "Batch request / fill-pattern test bytes (\"74 2E 74 2F\", \"6B 74 2E 50 74 2F 51\", \"6B 74 2E FF 74 2F 51\"); module IDs/padding, not service 0x2E",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 1863 | `2E FF 74` | bms | `"reason": "Batch request / fill-pattern test bytes (\"74 2E 74 2F\", \"6B 74 2E 50 74 2F 51\", \"6B 74 2E FF 74 2F 51\"); module IDs/padding, not service 0x2E",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 1870 | `2E FF 74` | bms | `"signature": "2E FF 74",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 1872 | `2E FF 74` | bms | `"snippet": "CHECK(!batch(0, bad) && !batch(14, hex(\"6B 74 2E FF 74 2F 51\")), \"fill pattern in one value: no\");",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 1874 | `2E 74 2F` | bms | `"reason": "Batch request / fill-pattern test bytes (\"74 2E 74 2F\", \"6B 74 2E 50 74 2F 51\", \"6B 74 2E FF 74 2F 51\"); module IDs/padding, not service 0x2E",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 1874 | `2E 50 74` | bms | `"reason": "Batch request / fill-pattern test bytes (\"74 2E 74 2F\", \"6B 74 2E 50 74 2F 51\", \"6B 74 2E FF 74 2F 51\"); module IDs/padding, not service 0x2E",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 1874 | `2E FF 74` | bms | `"reason": "Batch request / fill-pattern test bytes (\"74 2E 74 2F\", \"6B 74 2E 50 74 2F 51\", \"6B 74 2E FF 74 2F 51\"); module IDs/padding, not service 0x2E",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 1881 | `31 4B 5A` | abs | `"signature": "31 4B 5A",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 1883 | `31 4B 5A` | abs | `"snippet": "\"014\\r0: 49 02 01 57 56 57\\r1: 5A 5A 5A 31 4B 5A 36\\r2: 57 31 32 33 34 35 36\\r\\r>\",",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 1883 | `31 32 33` | abs | `"snippet": "\"014\\r0: 49 02 01 57 56 57\\r1: 5A 5A 5A 31 4B 5A 36\\r2: 57 31 32 33 34 35 36\\r\\r>\",",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 1892 | `31 32 33` | abs | `"signature": "31 32 33",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 1894 | `31 4B 5A` | abs | `"snippet": "\"014\\r0: 49 02 01 57 56 57\\r1: 5A 5A 5A 31 4B 5A 36\\r2: 57 31 32 33 34 35 36\\r\\r>\",",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 1894 | `31 32 33` | abs | `"snippet": "\"014\\r0: 49 02 01 57 56 57\\r1: 5A 5A 5A 31 4B 5A 36\\r2: 57 31 32 33 34 35 36\\r\\r>\",",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 1903 | `31 4B 5A` | abs | `"signature": "31 4B 5A",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 1905 | `31 4B 5A` | abs | `"snippet": "\"49 02 01 57 56 57 5A 5A 5A 31 4B 5A 36 57 31 32 33 34 35 36\\r\\r>\",",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 1905 | `31 32 33` | abs | `"snippet": "\"49 02 01 57 56 57 5A 5A 5A 31 4B 5A 36 57 31 32 33 34 35 36\\r\\r>\",",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 1914 | `31 32 33` | abs | `"signature": "31 32 33",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 1916 | `31 4B 5A` | abs | `"snippet": "\"49 02 01 57 56 57 5A 5A 5A 31 4B 5A 36 57 31 32 33 34 35 36\\r\\r>\",",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 1916 | `31 32 33` | abs | `"snippet": "\"49 02 01 57 56 57 5A 5A 5A 31 4B 5A 36 57 31 32 33 34 35 36\\r\\r>\",",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 1958 | `2F 8B 5E` | abs | `"signature": "2F 8B 5E",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 1962 | `2F 8B 5E` | abs | `"reason": "Captured 0x62 positive response payload bytes (28 22 22 2B 15 21 7E 7F 02 44 49 2F 8B 5E ...); not a request/command",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 1980 | `2F 8B 5E` | actuator | `"signature": "2F 8B 5E",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 2090 | `30 51 33` | epb | `"signature": "30 51 33",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 2092 | `30 51 33` | epb | `"snippet": "<keyvalue key=\"3637305133\" desc=\"36 37 30 51 33\" xpath=\"systemtree/addfunction/step/message/request/response/comcode\" attr=\"code\"/>",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 2094 | `30 51 33` | ima | `"reason": "ASCII response code string \"670Q3\" (36 37 30 51 33); not a diagnostic command",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 2101 | `30 55 32` | ima | `"signature": "30 55 32",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 2103 | `30 55 32` | ima | `"snippet": "<keyvalue key=\"3637305532\" desc=\"36 37 30 55 32\" xpath=\"systemtree/addfunction/step/message/request/response/comcode\" attr=\"code\"/>",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 2105 | `30 55 32` | ima | `"reason": "ASCII response code string \"670U2\" (36 37 30 55 32); not a diagnostic command",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 2156 | `31 37 30` | egr | `"signature": "31 37 30",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 2158 | `31 37 30` | egr | `"snippet": "<keyvalue key=\"8071F1223B0102FFFFFF42480053544539323137302D334D3030314543555F415353592D414626\" desc=\"80 71 F1 22 3B 01 02 FF FF FF 42 48 00 53 54 45 39 32 31 37 3...` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 2167 | `30 30 31` | sas | `"signature": "30 30 31",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 2169 | `31 37 30` | sas | `"snippet": "<keyvalue key=\"8071F1223B0102FFFFFF42480053544539323137302D334D3030314543555F415353592D414626\" desc=\"80 71 F1 22 3B 01 02 FF FF FF 42 48 00 53 54 45 39 32 31 37 3...` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 2277 | `2E 60 89` | actuator | `"signature": "2E 60 89",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 2279 | `2E 60 89` | actuator | `"snippet": "88 74 06 4B AA 6C C3 5C BE 40 2E 60 89 11 93 7A",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 2288 | `31 16 97` | ima | `"signature": "31 16 97",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 2290 | `31 16 97` | ima | `"snippet": "B5 4A BB D8 31 16 97 84 6D A2 33 F0 69 EE 8F 1C",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 2299 | `3B 80 11` | egr | `"signature": "3B 80 11",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 2301 | `3B 80 11` | egr | `"snippet": "\| 00 \| _Supported PIDs 01-1f bitmask_ \|\| `98 3b 80 11` \|",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 2310 | `AE 00 82` | dpf | `"signature": "AE 00 82",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 2312 | `AE 00 82` | dpf | `"snippet": "\| 24ef \| _TODO_ \|\| `00 ab 00 ae 00 82 00 28 00 21 00 24 00 09 00 6e 00 03 00 05` \|",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 2321 | `3B 80 11` | ima | `"signature": "3B 80 11",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 2323 | `3B 80 11` | ima | `"snippet": "\| f400 \| _Supported PIDs f401-f41f bitmask_ \|\| `98 3b 80 11` \|",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 2332 | `31 33 30` | egr | `"signature": "31 33 30",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 2334 | `31 33 30` | egr | `"snippet": "\| 84 \|\| `34 42 45 46 31 33 30 32 31 33 35 31 33 30 35 32 31 20 20 20` (ascii 4BEF1302135130521) \|",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 2334 | `31 33 35` | egr | `"snippet": "\| 84 \|\| `34 42 45 46 31 33 30 32 31 33 35 31 33 30 35 32 31 20 20 20` (ascii 4BEF1302135130521) \|",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 2334 | `31 33 30` | egr | `"snippet": "\| 84 \|\| `34 42 45 46 31 33 30 32 31 33 35 31 33 30 35 32 31 20 20 20` (ascii 4BEF1302135130521) \|",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 2334 | `31 20 20` | egr | `"snippet": "\| 84 \|\| `34 42 45 46 31 33 30 32 31 33 35 31 33 30 35 32 31 20 20 20` (ascii 4BEF1302135130521) \|",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 2343 | `31 33 35` | egr | `"signature": "31 33 35",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 2345 | `31 33 30` | egr | `"snippet": "\| 84 \|\| `34 42 45 46 31 33 30 32 31 33 35 31 33 30 35 32 31 20 20 20` (ascii 4BEF1302135130521) \|",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 2345 | `31 33 35` | egr | `"snippet": "\| 84 \|\| `34 42 45 46 31 33 30 32 31 33 35 31 33 30 35 32 31 20 20 20` (ascii 4BEF1302135130521) \|",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 2345 | `31 33 30` | egr | `"snippet": "\| 84 \|\| `34 42 45 46 31 33 30 32 31 33 35 31 33 30 35 32 31 20 20 20` (ascii 4BEF1302135130521) \|",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 2345 | `31 20 20` | egr | `"snippet": "\| 84 \|\| `34 42 45 46 31 33 30 32 31 33 35 31 33 30 35 32 31 20 20 20` (ascii 4BEF1302135130521) \|",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 2354 | `31 33 30` | egr | `"signature": "31 33 30",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 2356 | `31 33 30` | egr | `"snippet": "\| 84 \|\| `34 42 45 46 31 33 30 32 31 33 35 31 33 30 35 32 31 20 20 20` (ascii 4BEF1302135130521) \|",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 2356 | `31 33 35` | egr | `"snippet": "\| 84 \|\| `34 42 45 46 31 33 30 32 31 33 35 31 33 30 35 32 31 20 20 20` (ascii 4BEF1302135130521) \|",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 2356 | `31 33 30` | egr | `"snippet": "\| 84 \|\| `34 42 45 46 31 33 30 32 31 33 35 31 33 30 35 32 31 20 20 20` (ascii 4BEF1302135130521) \|",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 2356 | `31 20 20` | egr | `"snippet": "\| 84 \|\| `34 42 45 46 31 33 30 32 31 33 35 31 33 30 35 32 31 20 20 20` (ascii 4BEF1302135130521) \|",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 2365 | `31 20 20` | egr | `"signature": "31 20 20",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 2367 | `31 33 30` | egr | `"snippet": "\| 84 \|\| `34 42 45 46 31 33 30 32 31 33 35 31 33 30 35 32 31 20 20 20` (ascii 4BEF1302135130521) \|",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 2367 | `31 33 35` | egr | `"snippet": "\| 84 \|\| `34 42 45 46 31 33 30 32 31 33 35 31 33 30 35 32 31 20 20 20` (ascii 4BEF1302135130521) \|",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 2367 | `31 33 30` | egr | `"snippet": "\| 84 \|\| `34 42 45 46 31 33 30 32 31 33 35 31 33 30 35 32 31 20 20 20` (ascii 4BEF1302135130521) \|",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 2367 | `31 20 20` | egr | `"snippet": "\| 84 \|\| `34 42 45 46 31 33 30 32 31 33 35 31 33 30 35 32 31 20 20 20` (ascii 4BEF1302135130521) \|",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 2376 | `31 30 52` | dpf | `"signature": "31 30 52",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 2378 | `31 30 52` | dpf | `"snippet": "\| f0 \| Product Number long \| `33 36 31 30 52 46 34 42 45 30 36 36 39 52 00 f4 31 00 00 00 01 01 00 88` (ascii 3610RF4BE0669R)",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 2378 | `30 36 36` | dpf | `"snippet": "\| f0 \| Product Number long \| `33 36 31 30 52 46 34 42 45 30 36 36 39 52 00 f4 31 00 00 00 01 01 00 88` (ascii 3610RF4BE0669R)",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 2387 | `30 36 36` | dpf | `"signature": "30 36 36",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 2389 | `31 30 52` | dpf | `"snippet": "\| f0 \| Product Number long \| `33 36 31 30 52 46 34 42 45 30 36 36 39 52 00 f4 31 00 00 00 01 01 00 88` (ascii 3610RF4BE0669R)",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 2389 | `30 36 36` | dpf | `"snippet": "\| f0 \| Product Number long \| `33 36 31 30 52 46 34 42 45 30 36 36 39 52 00 f4 31 00 00 00 01 01 00 88` (ascii 3610RF4BE0669R)",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 2442 | `30 15 31` | injector | `"signature": "30 15 31",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 2444 | `30 15 31` | injector | `"snippet": "30 15 31",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 2453 | `31 33 35` | throttle | `"signature": "31 33 35",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 2455 | `31 33 35` | throttle | `"snippet": "const vinHex = \"57 42 41 56 42 31 33 35 30 36 4B 54 31 32 33 34 35\";",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 2455 | `30 36 4B` | throttle | `"snippet": "const vinHex = \"57 42 41 56 42 31 33 35 30 36 4B 54 31 32 33 34 35\";",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 2455 | `31 32 33` | throttle | `"snippet": "const vinHex = \"57 42 41 56 42 31 33 35 30 36 4B 54 31 32 33 34 35\";",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 2464 | `30 36 4B` | throttle | `"signature": "30 36 4B",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 2466 | `31 33 35` | throttle | `"snippet": "const vinHex = \"57 42 41 56 42 31 33 35 30 36 4B 54 31 32 33 34 35\";",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 2466 | `30 36 4B` | throttle | `"snippet": "const vinHex = \"57 42 41 56 42 31 33 35 30 36 4B 54 31 32 33 34 35\";",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 2466 | `31 32 33` | throttle | `"snippet": "const vinHex = \"57 42 41 56 42 31 33 35 30 36 4B 54 31 32 33 34 35\";",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 2475 | `31 32 33` | throttle | `"signature": "31 32 33",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 2477 | `31 33 35` | throttle | `"snippet": "const vinHex = \"57 42 41 56 42 31 33 35 30 36 4B 54 31 32 33 34 35\";",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 2477 | `30 36 4B` | throttle | `"snippet": "const vinHex = \"57 42 41 56 42 31 33 35 30 36 4B 54 31 32 33 34 35\";",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 2477 | `31 32 33` | throttle | `"snippet": "const vinHex = \"57 42 41 56 42 31 33 35 30 36 4B 54 31 32 33 34 35\";",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 2508 | `2F 30 31` | dpf | `"signature": "2F 30 31",` |
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 2510 | `2F 30 31` | dpf | `"snippet": "Podporované: `01 04 05 0B 0C 0D 0F 10 1C 1E 1F 20 21 23 2F 30 31 33 40 41 42 49 4A 4D 4E`.",` |

*… 709 additional uncovered rows omitted from this table.*

## WP32 deep-hunt subset

| File | Line | Signature | Keyword | Covered | Snippet |
|---|---:|---|---|---|---|
| `data/staged/wp32_deep_hunt/ford/manifest.json` | 21 | `31 01 20` | bms | yes | `"notes": "Contains community-cited Ford BMS reset (BCM 0x726: 10 03 -> 31 01 20 1A -> wait 15s -> 10 01), confirmed PBM address 0x756/0x75E (FL34-2C496-AK), verified 2017 F-150...` |
| `data/staged/wp32_deep_hunt/ford/Open-Source-OBDII-Scan-Tool/docs/RELEASE-NOTES.md` | 275 | `31 01 20` | bms | yes | `- **Service procedures:** the runner ends with 10 01. After an accepted start it first waits the procedure's settle time **in** the session, sending TesterPresent (3E 80) every...` |
| `data/staged/wp32_deep_hunt/ford/Open-Source-OBDII-Scan-Tool/docs/RELEASE-NOTES.md` | 337 | `31 01 20` | abs | yes | `- **BMS reset** (BCM 0x726: `10 03`, `31 01 20 1A`): Community. A Ford Diagnostic Engineering Tool procedure quoted on F-150, Focus and Escape forums; not verified on a 2017 BCM...` |
| `data/staged/wp32_deep_hunt/ford/Open-Source-OBDII-Scan-Tool/docs/SERVICE-PROCEDURES.md` | 20 | `31 01 20` | bms | yes | `\| [Battery Monitoring System (BMS) reset](#bcm-bms-reset) \| BCM 0x726 \| Community \| `10 03, 31 01 20 1A, wait 15 s, 10 01` \| yes \|` |
| `data/staged/wp32_deep_hunt/opel_vw/jbsanderson92-openECU/README.md` | 240 | `30 00 00` | actuator | yes | `\| **ReadDID (`0x1A`)** \| `02 1A [DID] 00 00 00 00 00` \| `.. 5A [DID] [DATA...]` \| Send Flow Control `30 00 00 ...` if reply starts with `10` \|` |
| `data/staged/wp32_deep_hunt/opel_vw/openlan93ng/openAHL/README.md` | 109 | `AE 01 01` | actuator | yes | `> - **Activate Reference Sweep:** `04 AE 01 01 03 00 00 00` (`control_bytes_activate = 0x0103`) → positive reply `02 EE 01 ...` on `0x649`.` |
| `data/staged/wp32_deep_hunt/opel_vw/openlan93ng/openAHL/README.md` | 110 | `AE 01 01` | actuator | yes | `> - **Release to Automatic Leveling:** `04 AE 01 01 02 00 00 00` (`control_bytes_release = 0x0102`) → cleanly parks steppers at the live axle-compensated reference angle!` |
| `data/staged/wp32_deep_hunt/opel_vw/openlan93ng/openTCM/README.md` | 22 | `AE 08 33` | sas | yes | `Open-source, clean-room technical specification for the **Aisin Warner `AW55-50SN` (`FA 57`, 5-speed) & `AF40-6` (`TF-80SC`, 6-speed) Transmission Control Module (`TCM`)** on th...` |

## Top files by finding count

| File | Findings |
|---|---:|
| `data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json` | 1137 |
| `data/staged/wp35_euro_core/extracted/02_uncovered_genuine_commands.json` | 825 |
| `data/staged/wp35_euro_core/extracted/03_uncovered_false_positives_and_ambiguous.json` | 436 |
| `data/staged/wp34_opel/extracted/openlan_opel_family_crosslabel.json` | 379 |
| `data/staged/wp34_opel/extracted/psa_re_opel_platform_routines.json` | 85 |
| `data/staged/wp34_opel/extracted/opel_gm_gmlan_commands.json` | 68 |
| `data/staged/wp33_remaining_gaps/toyota_hkmc/extracted/toyota_gon7187_abs_bleed_routines.json` | 63 |
| `data/staged/wp33_remaining_gaps/bmw_mb/bmw/bmw_sgbd_service_hex_wp33.json` | 57 |
| `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MSS60.md` | 42 |
| `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MS_S65.md` | 42 |
| `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MS_S65_2.md` | 42 |
| `data/bmw/ediabasx-docs-sgbd/docs/sgbd/ms_s65_3.md` | 41 |
| `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/docs/history/spikes/2026-12-05-activations-tailgate.md` | 38 |
| `data/staged/wp35_jp_lcv/extracted/mitsubishi_honda_toyota_local_check.json` | 31 |
| `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/docs/history/results/2026-12-26-car-session.md` | 25 |
| `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/policy/cases/telegram-cases.json` | 24 |
| `data/hyundai/gds4all/decrypted_xef/keyvalue.xml` | 19 |
| `data/stellantis/fiat_tr/suzuki-passthru-pro/suzuki_diag_server.cpp` | 18 |
| `data/vag/meb-ev-can/VW MEB UDS PIDs list.csv` | 18 |
| `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/docs/history/plans/2026-12-24-next-car-session.md` | 16 |
| `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MS450DS0.md` | 15 |
| `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/docs/history/spikes/2026-12-05-write-classes.md` | 13 |
| `data/hyundai/wp23_deep_hunt/universal-diagnostic-tool/internal/ecu/defs/vaz-m154n-euro2.json` | 12 |
| `data/nissan/wp19_deep_hunt/nissan-qashqai-can-info/README.md` | 11 |
| `data/staged/wp33_remaining_gaps/toyota_hkmc/kaikozlov__ghidra_rh850/data/techstream/lifecycle/cuw_utility.json` | 11 |
| `data/bmw/node-bmw-ref/ibus/e53/log-e53.txt` | 10 |
| `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/policy/cases/telegrams-parse-cases.json` | 10 |
| `data/staged/wp33_remaining_gaps/bmw_mb/bmw/bimmer_bridge_confirmed_telegrams_wp33.json` | 9 |
| `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/server/test/preflight.test.ts` | 8 |
| `data/staged/wp34_vag/extracted/02_vag_uds_routines_and_ecu_ids.json` | 8 |
| `data/stellantis/fiat_tr/suzuki-passthru-pro/suzuki_utilities.h` | 7 |
| `data/bmw/node-bmw-ref/ibus/bus-lib-full.txt` | 6 |
| `data/bmw/node-bmw-ref/ibus/fmt-bus-lib.csv` | 6 |
| `data/bmw/node-bmw-ref/rls/e46.txt` | 6 |
| `data/bmw/wp18_deep_hunt/klartext/docs/service-functions-findings.md` | 6 |
| `data/hyundai/wp23_deep_hunt/universal-diagnostic-tool/internal/ecu/defs/vaz-m154-r83.json` | 6 |
| `data/renault/wp19_deep_hunt/Renault_Studio/packages/core-uds/brands/renault_dacia/wizards/injectors_dpf.ts` | 6 |
| `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/docs/at-the-car/README.md` | 6 |
| `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/skills/bimmer-bridge/references/job-cookbook.md` | 6 |
| `data/staged/wp33_remaining_gaps/renault_dacia/repos/ddt4all-5.6.0/ddt4all560/ecu.py` | 6 |

## SQLite cross-check snapshot

- `routines` rows scanned: **179303** (`wp32` kinds: 236)
- `proxi_coding` rows scanned: **109111** (`wp32` kinds: 167)
- Distinct diagnostic 3-byte signatures found in SQLite: **2149**

## Freshness & verification

- Regenerate after every data/schema rebuild: `python3 -B tools/audit_local_hidden_routines.py`.
- `tools/verify_16gb_deterministic.py` checks this report exists, its `db_mtime_ns` matches the live DB, and the report is newer than the DB.
