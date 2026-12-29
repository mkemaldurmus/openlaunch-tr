# Local Hidden Commands Audit (WP32 permanent scanner)

Read-only audit of embedded active diagnostic byte patterns in local `data/`
structured + source/doc files, cross-checked against `routines` and `proxi_coding`
in `data/openlaunch_unified.sqlite`.

## Machine-readable snapshot

- generated_at: 2026-12-29T23:02:10Z
- generated_at_epoch: 1798585330
- db_path: data/openlaunch_unified.sqlite
- db_mtime_ns: 1798585146566698518
- db_size_bytes: 2553335808
- routines_total: 177459
- proxi_coding_total: 109098
- routines_signature: 177459:15745937070:177459
- proxi_coding_signature: 109098:5951241351:109098
- routines_wp32: 236
- proxi_wp32: 167
- scanned_files: 133233
- scanned_bytes: 6237089771
- scanned_extensions: .c, .cpp, .csv, .dbc, .h, .js, .json, .jsonl, .kt, .lbl, .md, .ndjson, .py, .rs, .sql, .tab, .ts, .tsv, .txt, .xml, .yaml, .yml
- skipped_files: 0
- max_scanned_mtime_ns: 1798463401634634495
- pattern: \b(?:31|2E|2F|30|3B|AE)\s+[0-9A-F]{2}\s+[0-9A-F]{2}\b
- keyword_filter: dpf|fap|ima|injector|oil|bms|epb|egr|abs|bleed|proxi|sri|wiv|throttle|sas|actuator
- files_with_findings: 182
- findings_total: 1422
- unique_signatures: 440
- covered_findings: 1059
- uncovered_findings: 363
- wp32_findings: 8
- wp32_uncovered_findings: 0
- audit_ok: false
- elapsed_s: 176.37

## Scope & method

- Structured data files (`.json`, `.jsonl`, `.ndjson`, `.csv`, `.tsv`, `.tab`, `.xml`, `.yaml`, `.yml`, `.dbc`, `.lbl`, `.sql`).
- Source/doc files (`.kt`, `.py`, `.c`, `.cpp`, `.h`, `.rs`, `.ts`, `.js`, `.md`, `.txt`).
- Excluded directories: `.venv`, `test_tools`, `.git`, `__pycache__`; no symlinks; no network access.
- A finding requires the 3-byte active diagnostic pattern (service `31|2E|2F|30|3B|AE` + two hex bytes) within ±400 bytes of a diagnostic keyword.
- Coverage cross-check searches `routines` (identifier/name/description/ecu/routine_id/options/procedure/extra) and `proxi_coding` (identifier/platform/scope/bit_mask/feature/values_json/notes/extra) for the same spaced sequence or compact 6-hex form.

## Findings by signature

| Signature | Keywords | Occurrences | Covered | Sample location |
|---|---|---:|---|---|
| `31 01 DF` | abs, actuator, bleed, ima, injector, oil, sas | 78 | yes | `data/staged/wp34_opel/extracted/psa_re_opel_platform_routines.json:879` |
| `AE 02 00` | abs, actuator | 52 | yes | `data/staged/wp34_opel/extracted/opel_gm_gmlan_commands.json:501` |
| `30 91 01` | egr, ima, oil | 22 | yes | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/docs/api.md:711` |
| `2E 5F F5` | abs, egr, ima, oil | 20 | yes | `data/bmw/ediabasx-docs-sgbd/docs/sgbd/D72VDA0A.md:109` |
| `30 0E 01` | egr, oil | 20 | yes | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/CHANGELOG.md:17` |
| `31 01 11` | abs, bleed, throttle | 19 | yes | `data/staged/wp33_remaining_gaps/toyota_hkmc/extracted/toyota_gon7187_abs_bleed_routines.json:209` |
| `31 02 11` | abs, bleed, throttle | 19 | yes | `data/staged/wp33_remaining_gaps/toyota_hkmc/extracted/toyota_gon7187_abs_bleed_routines.json:209` |
| `30 45 01` | egr, oil | 18 | yes | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/CHANGELOG.md:23` |
| `31 01 02` | abs, actuator, egr, ima, injector, sas | 18 | yes | `data/bmw/wp18_deep_hunt/klartext/docs/superpowers/specs/2026-07-04-m11-svt-identification-design.md:103` |
| `30 01 01` | abs, egr, throttle | 15 | yes | `data/ev/ovms-vehicles/vehicle/OVMS.V3/components/vehicle_kiasoulev/src/ks_commands.cpp:76` |
| `AE 10 00` | actuator, injector, oil | 15 | yes | `data/staged/wp34_opel/extracted/opel_gm_gmlan_commands.json:2814` |
| `AE 03 00` | actuator | 13 | yes | `data/staged/wp34_opel/extracted/openlan_opel_family_crosslabel.json:2057` |
| `AE 11 00` | actuator, oil | 13 | yes | `data/staged/wp34_opel/extracted/openlan_opel_family_crosslabel.json:5107` |
| `30 48 01` | egr, oil | 12 | yes | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/CHANGELOG.md:23` |
| `31 D9 01` | abs | 12 | NO | `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MS450DS0.md:244` |
| `30 00 00` | actuator, bms, dpf, egr, ima, injector, oil | 11 | yes | `data/bmw/ediabasx-docs-sgbd/docs/sgbd/ARS_70.md:1534` |
| `31 01 04` | abs, dpf | 11 | yes | `data/staged/wp34_opel/extracted/psa_re_opel_platform_routines.json:790` |
| `31 01 F0` | abs, actuator, egr, ima, injector | 11 | yes | `data/bmw/wp18_deep_hunt/klartext/docs/superpowers/plans/2026-07-03-m8-service-function-engine.md:36` |
| `31 0D 00` | dpf, fap, ima | 11 | yes | `data/renault/wp19_deep_hunt/Renault_Studio/packages/core-uds/bench_simulator.ts:943` |
| `AE 01 01` | actuator | 11 | yes | `data/staged/wp32_deep_hunt/opel_vw/openlan93ng/openAHL/README.md:109` |
| `2E 5F 90` | ima | 10 | yes | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/bmw_sgbd_service_hex_wp33.json:962` |
| `31 30 00` | abs, egr | 10 | yes | `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MS450DS0.md:242` |
| `AE 01 02` | abs, actuator, epb | 10 | yes | `data/staged/wp34_opel/extracted/opel_gm_gmlan_commands.json:324` |
| `AE 06 00` | actuator | 10 | yes | `data/staged/wp34_opel/extracted/openlan_opel_family_crosslabel.json:3307` |
| `2E 5F 91` | ima | 9 | yes | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/bmw_sgbd_service_hex_wp33.json:975` |
| `30 16 00` | abs, egr, sas | 8 | yes | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/docs/history/spikes/2026-12-05-activations-tailgate.md:24` |
| `30 55 55` | ima | 8 | NO | `data/vag/meb-ev-can/VW MEB UDS PIDs list.csv:184` |
| `30 80 1A` | oil | 8 | NO | `data/bmw/node-bmw-ref/ibus/bus-lib.txt:258` |
| `30 C0 00` | abs | 8 | yes | `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MSS60.md:179` |
| `30 C0 07` | abs | 8 | NO | `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MSS60.md:178` |
| `30 C4 07` | abs | 8 | NO | `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MSS60.md:180` |
| `30 C7 00` | ima | 8 | yes | `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MSS60.md:290` |
| `30 C7 01` | egr, ima | 8 | yes | `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MSS60.md:289` |
| `30 C7 07` | ima | 8 | NO | `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MSS60.md:288` |
| `30 C8 00` | abs | 8 | yes | `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MSS60.md:183` |
| `30 CC 07` | abs | 8 | yes | `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MSS60.md:184` |
| `30 DA 07` | abs | 8 | yes | `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MSS60.md:152` |
| `30 EF 00` | abs | 8 | NO | `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MSS60.md:177` |
| `30 FA 00` | abs | 8 | NO | `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MSS60.md:149` |
| `30 FB 00` | abs | 8 | NO | `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MSS60.md:151` |
| `30 FB 07` | abs | 8 | NO | `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MSS60.md:150` |
| `AE 01 00` | actuator | 8 | yes | `data/staged/wp34_opel/extracted/openlan_opel_family_crosslabel.json:157` |
| `AE 1C 80` | actuator, egr | 8 | yes | `data/staged/wp34_opel/extracted/baseline_counts.json:936` |
| `31 01 FF` | egr, ima | 7 | yes | `data/staged/seedkey_and_routines/mqb_contitool/docs/can-read-write.en.md:155` |
| `AE 11 20` | actuator | 7 | yes | `data/staged/wp34_opel/extracted/opel_gm_gmlan_commands.json:3514` |
| `2E 10 01` | egr, sas | 6 | yes | `data/bmw/wp18_deep_hunt/klartext/crates/semantic/src/service_function.rs:512` |
| `30 01 08` | abs, sas | 6 | NO | `data/stellantis/fiat_tr/suzuki-passthru-pro/suzuki_diag_server.cpp:1525` |
| `30 16 07` | egr | 6 | NO | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/docs/history/spikes/2026-12-05-activations-tailgate.md:186` |
| `30 21 02` | abs, bleed | 6 | yes | `data/staged/wp33_remaining_gaps/toyota_hkmc/extracted/toyota_gon7187_abs_bleed_routines.json:76` |
| `31 01 10` | abs, egr, ima | 6 | yes | `data/staged/wp33_remaining_gaps/toyota_hkmc/extracted/toyota_gon7187_abs_bleed_routines.json:255` |
| `3B 55 55` | ima | 6 | NO | `data/vag/meb-ev-can/VW MEB UDS PIDs list.csv:9` |
| `AE 02 08` | abs, actuator | 6 | yes | `data/staged/wp34_opel/extracted/opel_gm_gmlan_commands.json:426` |
| `AE 02 20` | abs, actuator | 6 | yes | `data/staged/wp34_opel/extracted/opel_gm_gmlan_commands.json:451` |
| `AE 06 01` | actuator | 6 | yes | `data/staged/wp34_opel/extracted/openlan_opel_family_crosslabel.json:3307` |
| `AE 08 00` | actuator | 6 | yes | `data/staged/wp34_opel/extracted/openlan_opel_family_crosslabel.json:4057` |
| `31 01 20` | abs, bleed, bms | 5 | yes | `data/ev/nexon/ROUTINE_CONTROL.md:33` |
| `3B 6D FF` | oil | 5 | yes | `data/staged/wp34_opel/extracted/opel_gm_gmlan_commands.json:179` |
| `3B 7E FE` | epb, ima, injector | 5 | yes | `data/stellantis/fiat_tr/suzuki-passthru-pro/README.md:105` |
| `3B AD FF` | epb, ima, injector, oil | 5 | NO | `data/renault/wp19_deep_hunt/Renault_Studio/packages/core-uds/bench_simulator.ts:880` |
| `AE 05 00` | actuator | 5 | yes | `data/staged/wp34_opel/extracted/openlan_opel_family_crosslabel.json:3007` |
| `AE 09 00` | actuator | 5 | yes | `data/staged/wp34_opel/extracted/openlan_opel_family_crosslabel.json:4257` |
| `AE 0E 01` | actuator, throttle | 5 | yes | `data/staged/wp34_opel/extracted/openlan_opel_family_crosslabel.json:4707` |
| `AE 24 00` | dpf, injector | 5 | yes | `data/staged/wp34_opel/extracted/opel_gm_gmlan_commands.json:272` |
| `2E 20 02` | abs, bleed | 4 | yes | `data/staged/wp33_remaining_gaps/toyota_hkmc/extracted/toyota_gon7187_abs_bleed_routines.json:213` |
| `2E 5F 84` | oil, sas | 4 | NO | `data/bmw/wp18_deep_hunt/klartext/crates/client/src/client.rs:935` |
| `30 01 00` | actuator, bms | 4 | yes | `data/ev/battery-emulator/Software/src/battery/NISSAN-LEAF-BATTERY.cpp:1853` |
| `30 04 01` | egr, throttle | 4 | yes | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/docs/history/plans/2026-12-24-next-car-session.md:72` |
| `30 19 80` | oil | 4 | NO | `data/bmw/node-bmw-ref/ibus/bus-lib-full.txt:264` |
| `30 21 30` | sas | 4 | yes | `data/staged/seedkey_and_routines/mqb_contitool/docs/engineering-and-swap.en.md:214` |
| `30 27 01` | egr, oil | 4 | yes | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/docs/history/plans/2026-12-24-next-car-session.md:69` |
| `30 32 00` | abs | 4 | yes | `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MSS60.md:131` |
| `30 32 07` | abs | 4 | NO | `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MSS60.md:130` |
| `30 B0 00` | abs | 4 | NO | `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MSS60.md:155` |
| `30 B0 07` | abs | 4 | NO | `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MSS60.md:154` |
| `30 C4 00` | abs | 4 | NO | `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MSS60.md:181` |
| `30 C8 07` | abs | 4 | yes | `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MSS60.md:182` |
| `30 CC 00` | abs | 4 | yes | `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MSS60.md:185` |
| `30 CD 00` | abs | 4 | yes | `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MSS60.md:187` |
| `30 CD 07` | abs | 4 | yes | `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MSS60.md:186` |
| `30 D3 00` | abs | 4 | NO | `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MSS60.md:147` |
| `30 D3 07` | abs | 4 | NO | `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MSS60.md:146` |
| `30 DA 00` | abs | 4 | yes | `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MSS60.md:153` |
| `30 EE 00` | abs | 4 | yes | `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MSS60.md:175` |
| `30 EF 07` | abs | 4 | NO | `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MSS60.md:176` |
| `30 FA 07` | abs | 4 | NO | `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MSS60.md:148` |
| `31 01 03` | abs, proxi, sas | 4 | yes | `data/staged/wp34_opel/downloads/gminfo_resources/research/mdi2-bench-sessions/MDI2_DPDU_API_PROTOCOL_AUG2026.md:271` |
| `31 32 33` | abs, ima, throttle | 4 | NO | `data/global/sensei-caruspex/crates/caruspex-record/tests/fuzz.rs:71` |
| `31 55 55` | ima | 4 | NO | `data/vag/meb-ev-can/VW MEB UDS PIDs list.csv:157` |
| `31 BA 00` | oil | 4 | NO | `data/gm/wp23_deep_hunt/Forbes-OpenHaldex-C6/src/CAN/CANID.h:68` |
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
| `2E 5F 8A` | abs, sas | 3 | yes | `data/bmw/wp18_deep_hunt/klartext/crates/semantic/src/service_function.rs:264` |
| `2E 5F 92` | ima | 3 | yes | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/bmw_sgbd_service_hex_wp33.json:47656` |
| `2E 5F 93` | ima | 3 | yes | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/bmw_sgbd_service_hex_wp33.json:47451` |
| `2E 5F 94` | ima | 3 | yes | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/bmw_sgbd_service_hex_wp33.json:47410` |
| `2E 5F 95` | ima | 3 | yes | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/bmw_sgbd_service_hex_wp33.json:47533` |
| `2E 5F 96` | ima | 3 | yes | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/bmw_sgbd_service_hex_wp33.json:47615` |
| `30 02 C0` | oil | 3 | NO | `data/bmw/node-bmw-ref/ibus/bus-lib-full.txt:1370` |
| `30 03 01` | egr, throttle | 3 | yes | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/docs/history/plans/2026-12-24-next-car-session.md:72` |
| `30 03 07` | egr | 3 | NO | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/docs/history/spikes/2026-12-05-activations-tailgate.md:279` |
| `30 06 07` | egr | 3 | NO | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/docs/history/spikes/2026-12-05-activations-tailgate.md:208` |
| `30 20 01` | oil | 3 | yes | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/docs/history/plans/2026-12-24-next-car-session.md:68` |
| `30 21 00` | abs, bleed | 3 | yes | `data/staged/wp33_remaining_gaps/toyota_hkmc/extracted/toyota_gon7187_abs_bleed_routines.json:48` |
| `30 21 01` | abs, oil | 3 | yes | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/docs/history/results/2026-12-26-car-session.md:40` |
| `30 22 00` | bleed | 3 | yes | `data/staged/wp33_remaining_gaps/toyota_hkmc/extracted/toyota_gon7187_abs_bleed_routines.json:58` |
| `30 28 01` | oil | 3 | yes | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/docs/history/plans/2026-12-24-next-car-session.md:69` |
| `30 2A 07` | abs | 3 | yes | `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MSS60.md:132` |
| `30 60 07` | egr | 3 | NO | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/docs/history/spikes/2026-12-05-activations-tailgate.md:189` |
| `30 BF 02` | oil | 3 | NO | `data/bmw/node-bmw-ref/ibus/bus-lib.txt:262` |
| `31 06 00` | egr | 3 | yes | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/docs/history/spikes/2026-12-05-write-classes.md:10` |
| `3B DA FF` | ima, injector, oil | 3 | NO | `data/hyundai/gds4all/decrypted_xef/keyvalue.xml:26300` |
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
| `2E 20 12` | abs, egr | 2 | NO | `data/staged/wp33_remaining_gaps/toyota_hkmc/kaikozlov__ghidra_rh850/docs/security/fuzz-oracle-methodology.md:323` |
| `2E 5F 97` | ima | 2 | yes | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/bmw_sgbd_service_hex_wp33.json:47492` |
| `2E 5F 98` | ima | 2 | yes | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/bmw_sgbd_service_hex_wp33.json:47328` |
| `2E 5F 99` | ima | 2 | yes | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/bmw_sgbd_service_hex_wp33.json:47779` |
| `2E 5F 9A` | ima | 2 | yes | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/bmw_sgbd_service_hex_wp33.json:47697` |
| `2E 5F 9B` | ima | 2 | yes | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/bmw_sgbd_service_hex_wp33.json:47574` |
| `2E 5F 9C` | ima | 2 | yes | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/bmw_sgbd_service_hex_wp33.json:47369` |
| `2E 60 06` | ima | 2 | NO | `data/bmw/ediabasx-docs-sgbd/docs/sgbd/rem_20.md:63` |
| `2E 60 07` | egr, ima | 2 | NO | `data/bmw/ediabasx-docs-sgbd/docs/sgbd/rem_20.md:63` |
| `2F 50 11` | ima | 2 | NO | `data/stellantis/wp23_deep_hunt/gaucho1978__BACCAble/firmware/ledsStripController/Core/Src/functions_C1baccable.c:868` |
| `2F 81 80` | abs | 2 | NO | `data/staged/wp34_opel/downloads/gminfo_resources/diagnostics/diagnosticsd_protocol.md:183` |
| `2F 8B 5E` | abs | 2 | NO | `data/honda/honda-diagnostic-suite/hondascan/src/pat.rs:1318` |
| `30 01 06` | actuator | 2 | yes | `data/hyundai/wp23_deep_hunt/universal-diagnostic-tool/internal/ecu/defs/vaz-m154-r83.json:56` |
| `30 01 07` | egr | 2 | NO | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/docs/history/spikes/2026-12-05-activations-tailgate.md:210` |
| `30 04 BF` | oil | 2 | NO | `data/bmw/node-bmw-ref/ibus/e53/log-e53.txt:265` |
| `30 05 00` | oil | 2 | yes | `data/hyundai/wp23_deep_hunt/universal-diagnostic-tool/internal/ecu/defs/vaz-m154-r83.json:58` |
| `30 05 01` | throttle | 2 | yes | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/docs/history/plans/2026-12-24-next-car-session.md:73` |
| `30 05 06` | oil | 2 | NO | `data/hyundai/wp23_deep_hunt/universal-diagnostic-tool/internal/ecu/defs/vaz-m154-r83.json:58` |
| `30 06 00` | oil | 2 | yes | `data/hyundai/wp23_deep_hunt/universal-diagnostic-tool/internal/ecu/defs/vaz-m154-r83.json:59` |
| `30 06 01` | egr | 2 | yes | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/docs/history/results/2026-12-26-car-session.md:41` |
| `30 06 06` | oil | 2 | NO | `data/hyundai/wp23_deep_hunt/universal-diagnostic-tool/internal/ecu/defs/vaz-m154-r83.json:59` |
| `30 06 FF` | abs | 2 | NO | `data/toyota/gon7187-techstream/docs/utility-ex-ty-chassis.md:212` |
| `30 07 01` | egr | 2 | yes | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/docs/history/results/2026-12-26-car-session.md:41` |
| `30 0B 07` | abs | 2 | NO | `data/hyundai/gds4all/decrypted_xef/keyvalue (copy).xml:1` |
| `30 0E 07` | oil | 2 | NO | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/policy/cases/telegram-cases.json:244` |
| `30 0E D0` | ima | 2 | NO | `data/staged/wp34_hkmc_coding/repos/hyundai-kia-gen5w-navi-firmware/.claude/memory/re_findings.md:24` |
| `30 12 07` | actuator, egr | 2 | NO | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/docs/history/spikes/2026-12-05-activations-tailgate.md:144` |
| `30 22 01` | oil | 2 | yes | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/docs/history/results/2026-12-26-car-session.md:40` |
| `30 22 02` | abs | 2 | yes | `data/staged/wp33_remaining_gaps/toyota_hkmc/extracted/toyota_gon7187_abs_bleed_routines.json:271` |
| `30 2D 00` | abs | 2 | yes | `data/staged/wp33_remaining_gaps/toyota_hkmc/extracted/toyota_gon7187_abs_bleed_routines.json:111` |
| `30 2E 00` | abs | 2 | yes | `data/staged/wp33_remaining_gaps/toyota_hkmc/extracted/toyota_gon7187_abs_bleed_routines.json:96` |
| `30 34 31` | proxi | 2 | NO | `data/staged/wp34_fiat_proxi/extracted/web_proxi_findings_wp34.json:1508` |
| `30 36 32` | proxi | 2 | NO | `data/staged/wp33_remaining_gaps/renault_dacia/repos/ddt4all-5.6.0/ddt4all560/ecu.py:1404` |
| `30 3F 01` | egr | 2 | yes | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/docs/history/spikes/2026-12-05-activations-tailgate.md:126` |
| `30 D7 07` | ima | 2 | NO | `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MS450DS0.md:197` |
| `30 F5 04` | egr | 2 | yes | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/bimmer_bridge_confirmed_telegrams_wp33.json:61` |
| `30 F5 07` | egr | 2 | yes | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/bimmer_bridge_confirmed_telegrams_wp33.json:60` |
| `31 00 11` | oil | 2 | yes | `data/bmw/node-bmw-ref/rls/e46.txt:137` |
| `31 01 06` | abs | 2 | yes | `data/staged/wp34_opel/extracted/psa_re_opel_platform_routines.json:831` |
| `31 01 C0` | sas | 2 | yes | `data/staged/seedkey_and_routines/mqb_contitool/docs/engineering-and-swap.en.md:218` |
| `31 01 F5` | dpf | 2 | NO | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/bmw_sgbd_service_hex_wp33.json:1094` |
| `31 03 02` | egr, injector | 2 | yes | `data/bmw/wp18_deep_hunt/klartext/docs/superpowers/specs/2026-07-04-m11-svt-identification-design.md:104` |
| `31 03 11` | abs, throttle | 2 | yes | `data/staged/wp33_remaining_gaps/toyota_hkmc/extracted/toyota_gon7187_abs_bleed_routines.json:230` |
| `31 03 70` | actuator | 2 | NO | `data/honda/honda-diagnostic-suite/hondascan/src/writerun.rs:16` |
| `31 0A 00` | dpf | 2 | yes | `data/stellantis/fiat_tr/suzuki-passthru-pro/suzuki_diag_server.cpp:1849` |
| `31 30 01` | egr | 2 | yes | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/bimmer_bridge_confirmed_telegrams_wp33.json:52` |
| `31 30 32` | ima | 2 | NO | `data/staged/wp34_opel/downloads/gminfo_resources/evidence/session-logs/security_assessment_20DEC25.txt:708` |
| `31 31 35` | proxi | 2 | NO | `data/staged/wp33_remaining_gaps/renault_dacia/repos/ddt4all-5.6.0/ddt4all560/ecu.py:1404` |
| `31 33 21` | proxi | 2 | NO | `data/staged/wp33_remaining_gaps/renault_dacia/repos/ddt4all-5.6.0/ddt4all560/ecu.py:1406` |
| `31 33 30` | egr | 2 | NO | `data/nissan/wp19_deep_hunt/nissan-qashqai-can-info/README.md:1022` |
| `31 33 35` | egr, throttle | 2 | NO | `data/nissan/wp19_deep_hunt/nissan-qashqai-can-info/README.md:1022` |
| `31 33 82` | proxi | 2 | NO | `data/staged/wp33_remaining_gaps/renault_dacia/repos/ddt4all-5.6.0/ddt4all560/ecu.py:1409` |
| `31 34 33` | ima | 2 | NO | `data/staged/wp34_opel/downloads/gminfo_resources/evidence/session-logs/security_assessment_20DEC25.txt:708` |
| `31 36 52` | proxi | 2 | NO | `data/staged/wp33_remaining_gaps/renault_dacia/repos/ddt4all-5.6.0/ddt4all560/ecu.py:1404` |
| `31 37 3A` | oil | 2 | NO | `data/bmw/node-bmw-ref/ibus/e53/log-e53-filter.txt:89` |
| `31 39 09` | proxi | 2 | NO | `data/staged/wp33_remaining_gaps/renault_dacia/repos/ddt4all-5.6.0/ddt4all560/ecu.py:1406` |
| `31 4B 5A` | abs | 2 | NO | `data/global/sensei-caruspex/crates/caruspex-record/tests/fuzz.rs:71` |
| `31 9D FF` | egr | 2 | yes | `data/staged/wp34_vag/extracted/04_vag_kwp1281_raw_frames.json:102` |
| `3B 00 11` | dpf | 2 | NO | `data/stellantis/fiat_tr/wp18_deep_hunt/bosch-edc16c39-cf5-kwp2000/data/lids.json:1007` |
| `3B 01 00` | egr, ima | 2 | yes | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/policy/cases/telegram-cases.json:545` |
| `3B 04 BB` | oil | 2 | NO | `data/bmw/node-bmw-ref/ibus/e53/log-e53.txt:275` |
| `3B 24 45` | ima, sas | 2 | NO | `data/staged/wp34_vag/repos/pashokitsme-vagcan/research/.archive/clone-crypto.md:362` |
| `3B 6D 80` | oil | 2 | NO | `data/staged/wp34_opel/extracted/opel_gm_gmlan_commands.json:207` |
| `3B 80 11` | egr, ima | 2 | NO | `data/nissan/wp19_deep_hunt/nissan-qashqai-can-info/README.md:304` |
| `3B 9A 02` | epb | 2 | NO | `data/hyundai/gds4all/decrypted_xef/keyvalue.xml:23171` |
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
| `2E 00 00` | egr | 1 | NO | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/policy/cases/telegram-cases.json:552` |
| `2E 00 BD` | sas | 1 | NO | `data/staged/seedkey_and_routines/mqb_contitool/README.en.md:250` |
| `2E 00 BE` | sas | 1 | NO | `data/staged/seedkey_and_routines/mqb_contitool/README.en.md:250` |
| `2E 01 74` | bms | 1 | yes | `data/ev/ovms-vehicles/vehicle/OVMS.V3/components/vehicle_vwegolf/tests/test_cells.cpp:78` |
| `2E 04 10` | sas | 1 | yes | `data/staged/seedkey_and_routines/mqb_contitool/docs/can-read-write.en.md:104` |
| `2E 20 14` | dpf | 1 | yes | `data/staged/wp33_remaining_gaps/toyota_hkmc/extracted/toyota_gon7187_diesel_hybrid_routines.json:61` |
| `2E 20 17` | dpf | 1 | yes | `data/staged/wp33_remaining_gaps/toyota_hkmc/extracted/toyota_gon7187_diesel_hybrid_routines.json:60` |
| `2E 2F 31` | ima | 1 | NO | `data/staged/wp34_opel/downloads/gminfo_resources/diagnostics/GM_CAN_UDS_REFERENCE.md:687` |
| `2E 30 00` | egr | 1 | NO | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/docs/history/spikes/2026-12-05-write-classes.md:159` |
| `2E 31 34` | ima | 1 | NO | `data/staged/wp33_remaining_gaps/toyota_hkmc/kaikozlov__ghidra_rh850/docs/diagnostics/application.md:59` |
| `2E 3F FF` | egr | 1 | NO | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/docs/history/spikes/2026-12-05-write-classes.md:161` |
| `2E 50 74` | bms | 1 | NO | `data/ev/ovms-vehicles/vehicle/OVMS.V3/components/vehicle_vwegolf/tests/test_cells.cpp:75` |
| `2E 5F AE` | dpf | 1 | yes | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/bmw_sgbd_service_hex_wp33.json:1110` |
| `2E 5F AF` | dpf | 1 | NO | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/bmw_sgbd_service_hex_wp33.json:1110` |
| `2E 5F B4` | dpf | 1 | yes | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/bmw_sgbd_service_hex_wp33.json:1118` |
| `2E 60 89` | ima | 1 | NO | `data/mercedes/wp24_deep_hunt/om642-edc16cp31/securityaccess.md:109` |
| `2E 62 00` | actuator | 1 | NO | `data/bmw/wp18_deep_hunt/klartext/docs/superpowers/plans/2026-07-03-m8-service-function-engine.md:35` |
| `2E 74 2F` | bms | 1 | NO | `data/ev/ovms-vehicles/vehicle/OVMS.V3/components/vehicle_vwegolf/tests/test_cells.cpp:65` |
| `2E 7F F0` | sas | 1 | NO | `data/staged/wp33_v1_other_brands/mitsubishi/ecu-explorer/specs/EVO_X_KERNEL_RESEARCH.md:387` |
| `2E 99 02` | ima | 1 | NO | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/docs/history/results/m2-results.md:224` |
| `2E F0 03` | egr | 1 | NO | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/docs/history/spikes/2026-12-05-write-classes.md:164` |
| `2E F0 06` | egr | 1 | NO | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/docs/history/spikes/2026-12-05-write-classes.md:164` |
| `2E F0 60` | egr | 1 | NO | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/docs/history/spikes/2026-12-05-write-classes.md:164` |
| `2E F1 90` | injector | 1 | NO | `data/stellantis/fiat_tr/suzuki-passthru-pro/README.md:106` |
| `2E F1 98` | ima | 1 | yes | `data/staged/wp33_remaining_gaps/toyota_hkmc/kaikozlov__ghidra_rh850/data/techstream/lifecycle/cuw_utility.json:5402` |
| `2E F1 99` | ima | 1 | yes | `data/staged/wp33_remaining_gaps/toyota_hkmc/kaikozlov__ghidra_rh850/data/techstream/lifecycle/cuw_utility.json:5402` |
| `2E FF 74` | bms | 1 | NO | `data/ev/ovms-vehicles/vehicle/OVMS.V3/components/vehicle_vwegolf/tests/test_cells.cpp:83` |
| `2F 01 06` | ima | 1 | NO | `data/stellantis/fiat_tr/suzuki-passthru-pro/suzuki_utilities.h:1749` |
| `2F 30 31` | dpf | 1 | NO | `data/staged/wp29_asian_ford_years/mondeo-mk4-tdci-obd/README.md:32` |
| `2F 59 02` | bms | 1 | NO | `data/ev/battery-emulator/Software/src/battery/FORD-MACH-E-BATTERY.h:261` |
| `2F C2 93` | bms | 1 | NO | `data/ev/battery-emulator/Software/src/battery/FORD-MACH-E-BATTERY.h:263` |
| `2F FF FF` | abs | 1 | NO | `data/bmw/wp18_deep_hunt/klartext/docs/service-functions-findings.md:504` |
| `30 00 28` | ima | 1 | NO | `data/staged/wp33_remaining_gaps/toyota_hkmc/kaikozlov__ghidra_rh850/docs/variants/camry-2026-live-baseline.md:1559` |
| `30 02 00` | injector | 1 | yes | `data/hyundai/wp23_deep_hunt/universal-diagnostic-tool/internal/ecu/defs/vaz-m154n-euro2.json:119` |
| `30 02 06` | injector | 1 | NO | `data/hyundai/wp23_deep_hunt/universal-diagnostic-tool/internal/ecu/defs/vaz-m154n-euro2.json:119` |
| `30 03 00` | injector | 1 | yes | `data/hyundai/wp23_deep_hunt/universal-diagnostic-tool/internal/ecu/defs/vaz-m154n-euro2.json:120` |
| `30 03 05` | abs | 1 | yes | `data/staged/wp33_remaining_gaps/toyota_hkmc/extracted/toyota_gon7187_abs_bleed_routines.json:177` |
| `30 03 06` | injector | 1 | NO | `data/hyundai/wp23_deep_hunt/universal-diagnostic-tool/internal/ecu/defs/vaz-m154n-euro2.json:120` |
| `30 04 00` | injector | 1 | yes | `data/hyundai/wp23_deep_hunt/universal-diagnostic-tool/internal/ecu/defs/vaz-m154n-euro2.json:121` |
| `30 04 06` | injector | 1 | NO | `data/hyundai/wp23_deep_hunt/universal-diagnostic-tool/internal/ecu/defs/vaz-m154n-euro2.json:121` |
| `30 05 07` | actuator | 1 | NO | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/docs/history/spikes/2026-12-05-activations-tailgate.md:143` |
| `30 08 07` | egr | 1 | NO | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/docs/history/spikes/2026-12-05-activations-tailgate.md:212` |
| `30 09 01` | egr | 1 | yes | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/docs/history/results/2026-12-26-car-session.md:45` |
| `30 0E 00` | oil | 1 | NO | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/policy/cases/telegram-cases.json:223` |
| `30 0E 02` | oil | 1 | NO | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/policy/cases/telegram-cases.json:230` |
| `30 0E 04` | oil | 1 | NO | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/policy/cases/telegram-cases.json:237` |
| `30 0E 08` | oil | 1 | NO | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/policy/cases/telegram-cases.json:251` |
| `30 0F 01` | oil | 1 | yes | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/policy/cases/telegram-cases.json:279` |
| `30 11 07` | actuator | 1 | NO | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/docs/history/spikes/2026-12-05-activations-tailgate.md:145` |
| `30 15 15` | ima | 1 | NO | `data/bmw/gtsulaia-bimmercode/js/admin_utils.js:9` |
| `30 15 31` | abs | 1 | NO | `data/staged/manuals_pipeline/pdfs/vw_ssp_287.pdf.txt:524` |
| `30 20 00` | actuator | 1 | yes | `data/staged/wp34_opel/downloads/Mearman-obd/test/host-generic.test.ts:329` |
| `30 20 07` | actuator | 1 | NO | `data/staged/wp34_opel/downloads/Mearman-obd/test/host-generic.test.ts:328` |
| `30 20 20` | oil | 1 | NO | `data/bmw/node-bmw-ref/ibus/e53/log-e53-filter.txt:90` |
| `30 21 08` | abs | 1 | yes | `data/staged/wp33_remaining_gaps/toyota_hkmc/extracted/toyota_gon7187_abs_bleed_routines.json:77` |
| `30 22 0C` | abs | 1 | yes | `data/staged/wp33_remaining_gaps/toyota_hkmc/extracted/toyota_gon7187_abs_bleed_routines.json:78` |
| `30 24 01` | egr | 1 | yes | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/docs/history/spikes/2026-12-05-activations-tailgate.md:312` |
| `30 29 01` | egr | 1 | yes | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/docs/history/spikes/2026-12-05-activations-tailgate.md:312` |
| `30 2E 35` | oil | 1 | NO | `data/bmw/node-bmw-ref/ibus/e53/log-e53-filter.txt:91` |
| `30 30 31` | sas | 1 | NO | `data/hyundai/gds4all/decrypted_xef/keyvalue.xml:26128` |
| `30 30 33` | bms | 1 | NO | `data/ev/battery-emulator/Software/src/battery/TESLA-BATTERY.cpp:2252` |
| `30 30 34` | ima | 1 | NO | `data/ev/dalathegreat-ev-canlogs/BMW i3/Diagnostic Example/test4-vin and status.txt:18` |
| `30 30 37` | egr | 1 | NO | `data/staged/wp34_opel/downloads/gminfo_resources/platform/vip_ipc_ghs.md:355` |
| `30 30 38` | egr | 1 | NO | `data/stellantis/wp23_deep_hunt/latonita__jeep-canbus/jeep-aux-and-can-gateway/docs/PROBE-LOG.md:506` |
| `30 31 33` | actuator | 1 | NO | `data/stellantis/x290-body-can/docs/OBD_AND_DPF.md:13` |
| `30 33 10` | egr | 1 | NO | `data/staged/wp34_opel/downloads/gminfo_resources/platform/vip_ipc_ghs.md:356` |
| `30 36 36` | dpf | 1 | NO | `data/nissan/wp19_deep_hunt/nissan-qashqai-can-info/README.md:1028` |
| `30 36 4B` | throttle | 1 | NO | `data/staged/seedkey_and_routines/beemuu/src/js/replay_bundle.test.js:179` |
| `30 3A 30` | egr | 1 | NO | `data/staged/wp34_opel/downloads/gminfo_resources/platform/vip_ipc_ghs.md:354` |
| `30 40 50` | abs | 1 | NO | `data/staged/wp33_v1_other_brands/mitsubishi/ecu-explorer/specs/table-editing.md:786` |
| `30 42 08` | egr | 1 | NO | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/docs/history/spikes/2026-12-05-write-classes.md:134` |
| `30 43 08` | egr | 1 | NO | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/docs/history/spikes/2026-12-05-write-classes.md:134` |
| `30 46 01` | throttle | 1 | NO | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/docs/history/plans/2026-12-24-next-car-session.md:75` |
| `30 47 01` | throttle | 1 | NO | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/docs/history/plans/2026-12-24-next-car-session.md:75` |
| `30 48 00` | egr | 1 | NO | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/policy/cases/telegram-cases.json:300` |
| `30 4A 01` | injector | 1 | NO | `data/hyundai/gds4all/decrypted_xef/keyvalue.xml:22750` |
| `30 4C 01` | throttle | 1 | NO | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/docs/history/plans/2026-12-24-next-car-session.md:75` |
| `30 4E 01` | throttle | 1 | NO | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/docs/history/plans/2026-12-24-next-car-session.md:75` |
| `30 51 33` | ima | 1 | NO | `data/hyundai/gds4all/decrypted_xef/keyvalue.xml:23758` |
| `30 55 32` | ima | 1 | NO | `data/hyundai/gds4all/decrypted_xef/keyvalue.xml:23759` |
| `30 60 00` | egr | 1 | NO | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/docs/history/spikes/2026-12-05-activations-tailgate.md:191` |
| `30 61 55` | abs | 1 | NO | `data/toyota/wp24_deep_hunt/andrewraharjo-CAN-Bus-Hack_Prius_Focus/ecomcat_api/RoutineControl.py:832` |
| `30 61 A4` | abs | 1 | NO | `data/toyota/wp24_deep_hunt/andrewraharjo-CAN-Bus-Hack_Prius_Focus/ecomcat_api/RoutineControl.py:836` |
| `30 70 08` | injector | 1 | NO | `data/hyundai/gds4all/decrypted_xef/keyvalue.xml:26296` |
| `30 78 30` | egr | 1 | NO | `data/staged/wp34_opel/downloads/gminfo_resources/platform/vip_ipc_ghs.md:356` |
| `30 82 02` | ima | 1 | yes | `data/staged/wp34_vag/repos/pashokitsme-vagcan/research/.archive/clb-crack/extract_rsa_key.py:23` |
| `30 A2 01` | ima | 1 | NO | `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MS450DS0.md:3115` |
| `30 D6 07` | ima | 1 | NO | `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MS450DS0.md:194` |
| `30 D7 00` | ima | 1 | NO | `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MS450DS0.md:195` |
| `30 D7 01` | ima | 1 | NO | `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MS450DS0.md:196` |
| `30 D8 00` | ima | 1 | yes | `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MS450DS0.md:198` |
| `30 D8 01` | ima | 1 | yes | `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MS450DS0.md:199` |
| `30 D8 07` | ima | 1 | yes | `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MS450DS0.md:200` |
| `30 D9 00` | ima | 1 | NO | `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MS450DS0.md:201` |
| `30 F5 BF` | ima | 1 | NO | `data/hyundai/gds4all/decrypted_xef/keyvalue.xml:24332` |
| `31 00 00` | dpf | 1 | yes | `data/nissan/wp19_deep_hunt/nissan-qashqai-can-info/README.md:1028` |
| `31 01 00` | abs | 1 | yes | `data/hyundai/gds4all/decrypted_xef/keyvalue.xml:25280` |
| `31 01 30` | abs | 1 | NO | `data/staged/wp33_remaining_gaps/toyota_hkmc/kaikozlov__ghidra_rh850/docs/security/mackey-registration.md:173` |
| `31 01 D4` | actuator | 1 | yes | `data/staged/wp34_opel/extracted/psa_re_opel_platform_routines.json:35142` |
| `31 01 D5` | actuator | 1 | yes | `data/staged/wp34_opel/extracted/psa_re_opel_platform_routines.json:34950` |
| `31 01 D7` | oil | 1 | yes | `data/staged/wp34_opel/extracted/psa_re_opel_platform_routines.json:29611` |
| `31 03 00` | sas | 1 | yes | `data/hyundai/gds4all/decrypted_xef/keyvalue.xml:25273` |
| `31 03 20` | bleed | 1 | yes | `data/ev/nexon/ROUTINE_CONTROL.md:33` |
| `31 03 80` | abs | 1 | NO | `data/staged/wp34_opel/downloads/gminfo_resources/diagnostics/diagnosticsd_routines_and_recovery.md:344` |
| `31 03 F0` | ima | 1 | yes | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/bmw_sgbd_service_hex_wp33.json:946` |
| `31 0D 01` | fap | 1 | yes | `data/renault/wp19_deep_hunt/Renault_Studio/packages/core-uds/brands/renault_dacia/wizards/injectors_dpf.ts:560` |
| `31 11 00` | injector | 1 | yes | `data/hyundai/gds4all/decrypted_xef/keyvalue.xml:26298` |
| `31 16 97` | ima | 1 | NO | `data/mercedes/wp24_deep_hunt/om642-edc16cp31/securityaccess.md:121` |
| `31 20 20` | egr | 1 | NO | `data/nissan/wp19_deep_hunt/nissan-qashqai-can-info/README.md:1022` |
| `31 20 30` | egr | 1 | NO | `data/staged/wp34_opel/downloads/gminfo_resources/platform/vip_ipc_ghs.md:354` |
| `31 30 30` | egr | 1 | NO | `data/staged/wp34_hkmc_coding/repos/CAR-OBD-Dashboard-AI/sample_data/creta/modules.json:272` |
| `31 30 31` | egr | 1 | NO | `data/staged/wp34_hkmc_coding/repos/CAR-OBD-Dashboard-AI/sample_data/creta/modules.json:278` |
| `31 30 52` | dpf | 1 | NO | `data/nissan/wp19_deep_hunt/nissan-qashqai-can-info/README.md:1028` |
| `31 31 3A` | oil | 1 | NO | `data/bmw/node-bmw-ref/rls/e46.txt:143` |
| `31 32 30` | bms | 1 | NO | `data/ev/battery-emulator/Software/src/battery/TESLA-BATTERY.cpp:2252` |
| `31 37 2E` | oil | 1 | NO | `data/bmw/node-bmw-ref/rls/e46.txt:39` |
| `31 37 30` | sas | 1 | NO | `data/hyundai/gds4all/decrypted_xef/keyvalue.xml:26128` |
| `31 37 32` | egr | 1 | NO | `data/stellantis/wp23_deep_hunt/latonita__jeep-canbus/jeep-aux-and-can-gateway/docs/PROBE-LOG.md:506` |
| `31 38 39` | ima | 1 | NO | `data/ev/dalathegreat-ev-canlogs/BMW i3/Diagnostic Example/test4-vin and status.txt:18` |
| `31 39 1A` | egr | 1 | NO | `data/staged/wp34_opel/downloads/gminfo_resources/platform/vip_ipc_ghs.md:354` |
| `31 39 2E` | oil | 1 | NO | `data/bmw/node-bmw-ref/rls/e46.txt:72` |
| `31 80 28` | egr | 1 | NO | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/docs/history/research/native-engine/notes/protocols_and_cable.md:279` |
| `31 80 7F` | egr | 1 | NO | `data/hyundai/gds4all/decrypted_xef/keyvalue.xml:25525` |
| `31 83 07` | ima | 1 | NO | `data/ev/dalathegreat-ev-canlogs/BMW i3/Diagnostic Example/test5-vin ands status.txt:50` |
| `31 FA 00` | egr | 1 | yes | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/docs/history/specs/2026-11-30-native-parity-review.md:27` |
| `31 FD 00` | egr | 1 | NO | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/docs/history/spikes/2026-12-05-activations-tailgate.md:214` |
| `3B 00 90` | oil | 1 | NO | `data/bmw/node-bmw-ref/rls/e46.txt:63` |
| `3B 01 02` | sas | 1 | yes | `data/hyundai/gds4all/decrypted_xef/keyvalue.xml:26128` |
| `3B 01 04` | ima | 1 | yes | `data/toyota/gon7187-techstream/docs/utility-ex-powertrain.md:314` |
| `3B 02 00` | egr | 1 | yes | `data/renault/wp19_deep_hunt/Renault_Studio/packages/core-uds/actuators.ts:752` |
| `3B 03 09` | bleed | 1 | NO | `data/hyundai/gds4all/decrypted_xef/keyvalue.xml:24903` |
| `3B 03 80` | oil | 1 | NO | `data/bmw/node-bmw-ref/ibus/bus-lib-full.txt:268` |
| `3B 04 68` | oil | 1 | NO | `data/bmw/node-bmw-ref/ibus/e53/log-e53.txt:271` |
| `3B 04 F0` | oil | 1 | NO | `data/bmw/node-bmw-ref/ibus/e53/log-e53.txt:277` |
| `3B 1E 3D` | bms | 1 | NO | `data/ev/ovms-vehicles/vehicle/OVMS.V3/components/vehicle_vwegolf/src/egolf/charger.h:33` |
| `3B 2A 00` | epb | 1 | yes | `data/hyundai/gds4all/decrypted_xef/keyvalue.xml:23183` |
| `3B 46 01` | oil | 1 | yes | `data/bmw/node-bmw-ref/ibus/e53/log-e53.txt:273` |
| `3B 61 86` | ima | 1 | NO | `data/hyundai/gds4all/decrypted_xef/keyvalue.xml:25114` |
| `3B 80 10` | oil | 1 | NO | `data/bmw/node-bmw-ref/ibus/e53/log-e53.txt:279` |
| `3B 83 9B` | abs | 1 | NO | `data/toyota/wp24_deep_hunt/andrewraharjo-CAN-Bus-Hack_Prius_Focus/ecomcat_api/RoutineControl.py:835` |
| `3B 90 37` | oil | 1 | NO | `data/bmw/node-bmw-ref/ibus/e53/log-e53.txt:299` |
| `3B 99 00` | actuator | 1 | yes | `data/staged/wp34_opel/downloads/Mearman-obd/test/host-generic.test.ts:322` |
| `3B 9A 01` | epb | 1 | NO | `data/hyundai/gds4all/decrypted_xef/keyvalue.xml:23176` |
| `3B C1 40` | ima | 1 | NO | `data/toyota/gon7187-techstream/docs/utility-ex-powertrain.md:240` |
| `3B C1 80` | ima | 1 | NO | `data/toyota/gon7187-techstream/docs/utility-ex-powertrain.md:240` |
| `3B DA 00` | ima | 1 | yes | `data/hyundai/gds4all/decrypted_xef/keyvalue (copy).xml:1` |
| `3B DA 02` | abs | 1 | NO | `data/hyundai/gds4all/decrypted_xef/keyvalue (copy).xml:1` |
| `3B DA 03` | abs | 1 | NO | `data/hyundai/gds4all/decrypted_xef/keyvalue (copy).xml:1` |
| `3B FA 01` | ima | 1 | NO | `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/docs/history/results/m2-results.md:225` |
| `AE 00 82` | dpf | 1 | NO | `data/nissan/wp19_deep_hunt/nissan-qashqai-can-info/README.md:710` |
| `AE 0B 00` | actuator | 1 | yes | `data/staged/wp34_opel/extracted/openlan_opel_family_crosslabel.json:4507` |
| `AE 0D 00` | actuator | 1 | yes | `data/staged/wp34_opel/extracted/openlan_opel_family_crosslabel.json:4657` |
| `AE 12 00` | actuator | 1 | yes | `data/staged/wp34_opel/extracted/openlan_opel_family_crosslabel.json:5357` |
| `AE 13 00` | actuator | 1 | yes | `data/staged/wp34_opel/extracted/openlan_opel_family_crosslabel.json:5457` |
| `AE 14 00` | actuator | 1 | yes | `data/staged/wp34_opel/extracted/openlan_opel_family_crosslabel.json:5557` |
| `AE 15 00` | actuator | 1 | yes | `data/staged/wp34_opel/extracted/openlan_opel_family_crosslabel.json:5607` |
| `AE 16 00` | actuator | 1 | yes | `data/staged/wp34_opel/extracted/openlan_opel_family_crosslabel.json:5657` |
| `AE 28 03` | egr | 1 | NO | `data/gm/wp19_deep_hunt/GM-ECU-Simulator/Core/Dps/README.md:183` |
| `AE 35 00` | actuator | 1 | yes | `data/staged/wp34_opel/extracted/openlan_opel_family_crosslabel.json:5807` |
| `AE 39 00` | actuator | 1 | yes | `data/staged/wp34_opel/extracted/openlan_opel_family_crosslabel.json:5857` |
| `AE 3B FF` | ima | 1 | NO | `data/ev/ovms-vehicles/vehicle/OVMS.V3/components/vehicle_voltampera/src/vehicle_voltampera.cpp:2484` |
| `AE A1 00` | actuator | 1 | yes | `data/staged/wp34_opel/extracted/openlan_opel_family_crosslabel.json:5907` |
| `AE C3 00` | actuator | 1 | yes | `data/staged/wp34_opel/extracted/openlan_opel_family_crosslabel.json:6057` |
| `AE DA 7C` | ima | 1 | NO | `data/staged/wp34_vag/repos/pashokitsme-vagcan/research/.archive/vag-hex-framing.md:343` |

## Uncovered findings

| File | Line | Signature | Keyword | Snippet |
|---|---:|---|---|---|
| `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MS450DS0.md` | 194 | `30 D6 07` | ima | `- [STEUERN_STA](#job-steuern-sta) - $30 D6 07 Stellgliedansteuerung Start Relais` |
| `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MS450DS0.md` | 195 | `30 D7 00` | ima | `- [STEUERN_KOREL_ENDE](#job-steuern-korel-ende) - $30 D7 00 Stellgliedansteuerung durch Tester beenden` |
| `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MS450DS0.md` | 196 | `30 D7 01` | ima | `- [STATUS_KOREL](#job-status-korel) - $30 D7 01 Status der Stellgliedansteuerung KOmpressorRELais` |
| `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MS450DS0.md` | 197 | `30 D7 07` | ima | `- [STEUERN_KOREL](#job-steuern-korel) - $30 D7 07 Stellgliedansteuerung KlimaKompressorRELais` |
| `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MS450DS0.md` | 201 | `30 D9 00` | ima | `- [STEUERN_AGK_ENDE](#job-steuern-agk-ende) - $30 D9 00 Stellgliedansteuerung durch Tester beenden` |
| `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MS450DS0.md` | 244 | `31 D9 01` | abs | `- [START_SYSTEMCHECK_L_REGELUNG_AUS](#job-start-systemcheck-l-regelung-aus) - $31 D9 01 Systemdiagnose LambdaRegelung abschalten` |
| `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MS450DS0.md` | 245 | `31 D9 01` | abs | `- [STOP_SYSTEMCHECK_L_REGELUNG_AUS](#job-stop-systemcheck-l-regelung-aus) - $31 D9 01 Systemdiagnose LambdaRegelung einschalten` |
| `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MS450DS0.md` | 3115 | `30 A2 01` | ima | `$30 A2 01 CO-Abgleich Wert lesen` |
| `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MS450DS0.md` | 4218 | `30 D7 07` | ima | `$30 D7 07 Stellgliedansteuerung KlimaKompressorRELais` |
| `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MS450DS0.md` | 5037 | `31 D9 01` | abs | `$31 D9 01 Systemdiagnose LambdaRegelung abschalten` |
| `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MS450DS0.md` | 5052 | `31 D9 01` | abs | `$31 D9 01 Systemdiagnose LambdaRegelung einschalten` |
| `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MSS60.md` | 130 | `30 32 07` | abs | `- [STEUERN_GEN](#job-steuern-gen) - $30 32 07 Ansteuerung Generator` |
| `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MSS60.md` | 146 | `30 D3 07` | abs | `- [STEUERN_L_SONDE_2_H_HEIZUNG](#job-steuern-l-sonde-2-h-heizung) - $30 D3 07 Stellgliedansteuerung LSH-NK Bank 2` |
| `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MSS60.md` | 147 | `30 D3 00` | abs | `- [STEUERN_L_SONDE_2_H_HEIZUNG_AUS](#job-steuern-l-sonde-2-h-heizung-aus) - $30 D3 00 Stellgliedansteuerung LSH-NK Bank 2 freigeben` |
| `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MSS60.md` | 148 | `30 FA 07` | abs | `- [STEUERN_ENABLE](#job-steuern-enable) - $30 FA 07 Enable-Leitungen aktivieren` |
| `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MSS60.md` | 149 | `30 FA 00` | abs | `- [STEUERN_ENABLE_AUS](#job-steuern-enable-aus) - $30 FA 00 Stellgliedansteuerung Enable-Leitungen freigeben` |
| `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MSS60.md` | 150 | `30 FB 07` | abs | `- [STEUERN_ABSCHALTUNG_EGAS](#job-steuern-abschaltung-egas) - $30 FB 07 Abschaltung Egaskomponenten` |
| `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MSS60.md` | 151 | `30 FB 00` | abs | `- [STEUERN_ABSCHALTUNG_EGAS_AUS](#job-steuern-abschaltung-egas-aus) - $30 FB 00 Abschaltung Egaskomponenten freigeben` |
| `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MSS60.md` | 154 | `30 B0 07` | abs | `- [STEUERN_OELPUMPE_1](#job-steuern-oelpumpe-1) - $30 B0 07 Stellgliedansteuerung Oelpumpe 1` |
| `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MSS60.md` | 155 | `30 B0 00` | abs | `- [STEUERN_OELPUMPE_1_AUS](#job-steuern-oelpumpe-1-aus) - $30 B0 00 Stellgliedansteuerung Oelpumpe 1 freigeben` |
| `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MSS60.md` | 176 | `30 EF 07` | abs | `- [STEUERN_VAN_DSV](#job-steuern-van-dsv) - $30 EF 07 Stellgliedansteuerung Ventil Vanos-Druckspeicher` |
| `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MSS60.md` | 177 | `30 EF 00` | abs | `- [STEUERN_VAN_DSV_AUS](#job-steuern-van-dsv-aus) - $30 EF 00 Stellgliedansteuerung Van-DSV freigeben` |
| `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MSS60.md` | 178 | `30 C0 07` | abs | `- [STEUERN_SSP](#job-steuern-ssp) - $30 C0 07 Absperrventil Saugstrahlpumpe ansteuern` |
| `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MSS60.md` | 180 | `30 C4 07` | abs | `- [STEUERN_STA](#job-steuern-sta) - $30 C4 07 Startrelais ansteuern` |
| `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MSS60.md` | 181 | `30 C4 00` | abs | `- [STEUERN_STA_AUS](#job-steuern-sta-aus) - $30 C4 00 Ansteuerung Startrelais freigeben` |
| `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MSS60.md` | 288 | `30 C7 07` | ima | `- [STEUERN_KLIMA](#job-steuern-klima) - $30 C7 07 Ansteuerung Klimakompressor` |
| `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MSS60.md` | 2822 | `30 FA 00` | abs | `$30 FA 00 Stellgliedansteuerung Enable-Leitungen freigeben` |
| `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MSS60.md` | 2837 | `30 FB 07` | abs | `$30 FB 07 Abschaltung Egaskomponenten` |
| `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MSS60.md` | 2857 | `30 FB 00` | abs | `$30 FB 00 Abschaltung Egaskomponenten freigeben` |
| `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MSS60.md` | 3316 | `30 EF 00` | abs | `$30 EF 00 Stellgliedansteuerung Van-DSV freigeben` |
| `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MSS60.md` | 3331 | `30 C0 07` | abs | `$30 C0 07 Absperrventil Saugstrahlpumpe ansteuern` |
| `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MSS60.md` | 3366 | `30 C4 07` | abs | `$30 C4 07 Startrelais ansteuern` |
| `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MSS60.md` | 5862 | `30 C7 07` | ima | `$30 C7 07 Ansteuerung Klimakompressor` |
| `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MSS70.md` | 145 | `31 D9 01` | abs | `- [START_SYSTEMCHECK_L_REGELUNG_AUS](#job-start-systemcheck-l-regelung-aus) - $31 D9 01 Systemdiagnose LambdaRegelung abschalten` |
| `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MSS70.md` | 146 | `31 D9 01` | abs | `- [STOP_SYSTEMCHECK_L_REGELUNG_AUS](#job-stop-systemcheck-l-regelung-aus) - $31 D9 01 Systemdiagnose LambdaRegelung einschalten` |
| `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MSS70.md` | 3266 | `31 D9 01` | abs | `$31 D9 01 Systemdiagnose LambdaRegelung abschalten` |
| `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MSS70.md` | 3281 | `31 D9 01` | abs | `$31 D9 01 Systemdiagnose LambdaRegelung einschalten` |
| `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MSV70.md` | 271 | `31 D9 01` | abs | `- [START_SYSTEMCHECK_L_REGELUNG_AUS](#job-start-systemcheck-l-regelung-aus) - $31 D9 01 Systemdiagnose LambdaRegelung abschalten` |
| `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MSV70.md` | 272 | `31 D9 01` | abs | `- [STOP_SYSTEMCHECK_L_REGELUNG_AUS](#job-stop-systemcheck-l-regelung-aus) - $31 D9 01 Systemdiagnose LambdaRegelung einschalten` |
| `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MSV70.md` | 5547 | `31 D9 01` | abs | `$31 D9 01 Systemdiagnose LambdaRegelung abschalten` |
| `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MSV70.md` | 5562 | `31 D9 01` | abs | `$31 D9 01 Systemdiagnose LambdaRegelung einschalten` |
| `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MS_S65.md` | 135 | `30 32 07` | abs | `- [STEUERN_GEN](#job-steuern-gen) - $30 32 07 Ansteuerung Generator` |
| `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MS_S65.md` | 151 | `30 D3 07` | abs | `- [STEUERN_L_SONDE_2_H_HEIZUNG](#job-steuern-l-sonde-2-h-heizung) - $30 D3 07 Stellgliedansteuerung LSH-NK Bank 2` |
| `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MS_S65.md` | 152 | `30 D3 00` | abs | `- [STEUERN_L_SONDE_2_H_HEIZUNG_AUS](#job-steuern-l-sonde-2-h-heizung-aus) - $30 D3 00 Stellgliedansteuerung LSH-NK Bank 2 freigeben` |
| `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MS_S65.md` | 153 | `30 FA 07` | abs | `- [STEUERN_ENABLE](#job-steuern-enable) - $30 FA 07 Enable-Leitungen aktivieren` |
| `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MS_S65.md` | 154 | `30 FA 00` | abs | `- [STEUERN_ENABLE_AUS](#job-steuern-enable-aus) - $30 FA 00 Stellgliedansteuerung Enable-Leitungen freigeben` |
| `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MS_S65.md` | 155 | `30 FB 07` | abs | `- [STEUERN_ABSCHALTUNG_EGAS](#job-steuern-abschaltung-egas) - $30 FB 07 Abschaltung Egaskomponenten` |
| `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MS_S65.md` | 156 | `30 FB 00` | abs | `- [STEUERN_ABSCHALTUNG_EGAS_AUS](#job-steuern-abschaltung-egas-aus) - $30 FB 00 Abschaltung Egaskomponenten freigeben` |
| `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MS_S65.md` | 159 | `30 B0 07` | abs | `- [STEUERN_OELPUMPE_1](#job-steuern-oelpumpe-1) - $30 B0 07 Stellgliedansteuerung Oelpumpe 1` |
| `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MS_S65.md` | 160 | `30 B0 00` | abs | `- [STEUERN_OELPUMPE_1_AUS](#job-steuern-oelpumpe-1-aus) - $30 B0 00 Stellgliedansteuerung Oelpumpe 1 freigeben` |
| `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MS_S65.md` | 181 | `30 EF 07` | abs | `- [STEUERN_VAN_DSV](#job-steuern-van-dsv) - $30 EF 07 Stellgliedansteuerung Ventil Vanos-Druckspeicher` |
| `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MS_S65.md` | 182 | `30 EF 00` | abs | `- [STEUERN_VAN_DSV_AUS](#job-steuern-van-dsv-aus) - $30 EF 00 Stellgliedansteuerung Van-DSV freigeben` |
| `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MS_S65.md` | 183 | `30 C0 07` | abs | `- [STEUERN_SSP](#job-steuern-ssp) - $30 C0 07 Absperrventil Saugstrahlpumpe ansteuern` |
| `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MS_S65.md` | 185 | `30 C4 07` | abs | `- [STEUERN_STA](#job-steuern-sta) - $30 C4 07 Startrelais ansteuern` |
| `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MS_S65.md` | 186 | `30 C4 00` | abs | `- [STEUERN_STA_AUS](#job-steuern-sta-aus) - $30 C4 00 Ansteuerung Startrelais freigeben` |
| `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MS_S65.md` | 291 | `30 C7 07` | ima | `- [STEUERN_KLIMA](#job-steuern-klima) - $30 C7 07 Ansteuerung Klimakompressor` |
| `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MS_S65.md` | 2917 | `30 FA 00` | abs | `$30 FA 00 Stellgliedansteuerung Enable-Leitungen freigeben` |
| `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MS_S65.md` | 2932 | `30 FB 07` | abs | `$30 FB 07 Abschaltung Egaskomponenten` |
| `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MS_S65.md` | 2952 | `30 FB 00` | abs | `$30 FB 00 Abschaltung Egaskomponenten freigeben` |
| `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MS_S65.md` | 3411 | `30 EF 00` | abs | `$30 EF 00 Stellgliedansteuerung Van-DSV freigeben` |
| `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MS_S65.md` | 3426 | `30 C0 07` | abs | `$30 C0 07 Absperrventil Saugstrahlpumpe ansteuern` |
| `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MS_S65.md` | 3461 | `30 C4 07` | abs | `$30 C4 07 Startrelais ansteuern` |
| `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MS_S65.md` | 5887 | `30 C7 07` | ima | `$30 C7 07 Ansteuerung Klimakompressor` |
| `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MS_S65_2.md` | 139 | `30 32 07` | abs | `- [STEUERN_GEN](#job-steuern-gen) - $30 32 07 Ansteuerung Generator` |
| `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MS_S65_2.md` | 155 | `30 D3 07` | abs | `- [STEUERN_L_SONDE_2_H_HEIZUNG](#job-steuern-l-sonde-2-h-heizung) - $30 D3 07 Stellgliedansteuerung LSH-NK Bank 2` |
| `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MS_S65_2.md` | 156 | `30 D3 00` | abs | `- [STEUERN_L_SONDE_2_H_HEIZUNG_AUS](#job-steuern-l-sonde-2-h-heizung-aus) - $30 D3 00 Stellgliedansteuerung LSH-NK Bank 2 freigeben` |
| `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MS_S65_2.md` | 157 | `30 FA 07` | abs | `- [STEUERN_ENABLE](#job-steuern-enable) - $30 FA 07 Enable-Leitungen aktivieren` |
| `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MS_S65_2.md` | 158 | `30 FA 00` | abs | `- [STEUERN_ENABLE_AUS](#job-steuern-enable-aus) - $30 FA 00 Stellgliedansteuerung Enable-Leitungen freigeben` |
| `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MS_S65_2.md` | 159 | `30 FB 07` | abs | `- [STEUERN_ABSCHALTUNG_EGAS](#job-steuern-abschaltung-egas) - $30 FB 07 Abschaltung Egaskomponenten` |
| `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MS_S65_2.md` | 160 | `30 FB 00` | abs | `- [STEUERN_ABSCHALTUNG_EGAS_AUS](#job-steuern-abschaltung-egas-aus) - $30 FB 00 Abschaltung Egaskomponenten freigeben` |
| `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MS_S65_2.md` | 163 | `30 B0 07` | abs | `- [STEUERN_OELPUMPE_1](#job-steuern-oelpumpe-1) - $30 B0 07 Stellgliedansteuerung Oelpumpe 1` |
| `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MS_S65_2.md` | 164 | `30 B0 00` | abs | `- [STEUERN_OELPUMPE_1_AUS](#job-steuern-oelpumpe-1-aus) - $30 B0 00 Stellgliedansteuerung Oelpumpe 1 freigeben` |
| `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MS_S65_2.md` | 185 | `30 EF 07` | abs | `- [STEUERN_VAN_DSV](#job-steuern-van-dsv) - $30 EF 07 Stellgliedansteuerung Ventil Vanos-Druckspeicher` |
| `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MS_S65_2.md` | 186 | `30 EF 00` | abs | `- [STEUERN_VAN_DSV_AUS](#job-steuern-van-dsv-aus) - $30 EF 00 Stellgliedansteuerung Van-DSV freigeben` |
| `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MS_S65_2.md` | 187 | `30 C0 07` | abs | `- [STEUERN_SSP](#job-steuern-ssp) - $30 C0 07 Absperrventil Saugstrahlpumpe ansteuern` |
| `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MS_S65_2.md` | 189 | `30 C4 07` | abs | `- [STEUERN_STA](#job-steuern-sta) - $30 C4 07 Startrelais ansteuern` |
| `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MS_S65_2.md` | 190 | `30 C4 00` | abs | `- [STEUERN_STA_AUS](#job-steuern-sta-aus) - $30 C4 00 Ansteuerung Startrelais freigeben` |
| `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MS_S65_2.md` | 301 | `30 C7 07` | ima | `- [STEUERN_KLIMA](#job-steuern-klima) - $30 C7 07 Ansteuerung Klimakompressor` |
| `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MS_S65_2.md` | 3027 | `30 FA 00` | abs | `$30 FA 00 Stellgliedansteuerung Enable-Leitungen freigeben` |
| `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MS_S65_2.md` | 3042 | `30 FB 07` | abs | `$30 FB 07 Abschaltung Egaskomponenten` |
| `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MS_S65_2.md` | 3062 | `30 FB 00` | abs | `$30 FB 00 Abschaltung Egaskomponenten freigeben` |
| `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MS_S65_2.md` | 3521 | `30 EF 00` | abs | `$30 EF 00 Stellgliedansteuerung Van-DSV freigeben` |
| `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MS_S65_2.md` | 3536 | `30 C0 07` | abs | `$30 C0 07 Absperrventil Saugstrahlpumpe ansteuern` |
| `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MS_S65_2.md` | 3571 | `30 C4 07` | abs | `$30 C4 07 Startrelais ansteuern` |
| `data/bmw/ediabasx-docs-sgbd/docs/sgbd/MS_S65_2.md` | 6155 | `30 C7 07` | ima | `$30 C7 07 Ansteuerung Klimakompressor` |
| `data/bmw/ediabasx-docs-sgbd/docs/sgbd/ms_s65_3.md` | 149 | `30 32 07` | abs | `- [STEUERN_GEN](#job-steuern-gen) - $30 32 07 Ansteuerung Generator` |
| `data/bmw/ediabasx-docs-sgbd/docs/sgbd/ms_s65_3.md` | 165 | `30 D3 07` | abs | `- [STEUERN_L_SONDE_2_H_HEIZUNG](#job-steuern-l-sonde-2-h-heizung) - $30 D3 07 Stellgliedansteuerung LSH-NK Bank 2` |
| `data/bmw/ediabasx-docs-sgbd/docs/sgbd/ms_s65_3.md` | 166 | `30 D3 00` | abs | `- [STEUERN_L_SONDE_2_H_HEIZUNG_AUS](#job-steuern-l-sonde-2-h-heizung-aus) - $30 D3 00 Stellgliedansteuerung LSH-NK Bank 2 freigeben` |
| `data/bmw/ediabasx-docs-sgbd/docs/sgbd/ms_s65_3.md` | 167 | `30 FA 07` | abs | `- [STEUERN_ENABLE](#job-steuern-enable) - $30 FA 07 Enable-Leitungen aktivieren` |
| `data/bmw/ediabasx-docs-sgbd/docs/sgbd/ms_s65_3.md` | 168 | `30 FA 00` | abs | `- [STEUERN_ENABLE_AUS](#job-steuern-enable-aus) - $30 FA 00 Stellgliedansteuerung Enable-Leitungen freigeben` |
| `data/bmw/ediabasx-docs-sgbd/docs/sgbd/ms_s65_3.md` | 169 | `30 FB 07` | abs | `- [STEUERN_ABSCHALTUNG_EGAS](#job-steuern-abschaltung-egas) - $30 FB 07 Abschaltung Egaskomponenten` |
| `data/bmw/ediabasx-docs-sgbd/docs/sgbd/ms_s65_3.md` | 170 | `30 FB 00` | abs | `- [STEUERN_ABSCHALTUNG_EGAS_AUS](#job-steuern-abschaltung-egas-aus) - $30 FB 00 Abschaltung Egaskomponenten freigeben` |
| `data/bmw/ediabasx-docs-sgbd/docs/sgbd/ms_s65_3.md` | 173 | `30 B0 07` | abs | `- [STEUERN_OELPUMPE_1](#job-steuern-oelpumpe-1) - $30 B0 07 Stellgliedansteuerung Oelpumpe 1` |
| `data/bmw/ediabasx-docs-sgbd/docs/sgbd/ms_s65_3.md` | 174 | `30 B0 00` | abs | `- [STEUERN_OELPUMPE_1_AUS](#job-steuern-oelpumpe-1-aus) - $30 B0 00 Stellgliedansteuerung Oelpumpe 1 freigeben` |
| `data/bmw/ediabasx-docs-sgbd/docs/sgbd/ms_s65_3.md` | 195 | `30 EF 07` | abs | `- [STEUERN_VAN_DSV](#job-steuern-van-dsv) - $30 EF 07 Stellgliedansteuerung Ventil Vanos-Druckspeicher` |
| `data/bmw/ediabasx-docs-sgbd/docs/sgbd/ms_s65_3.md` | 196 | `30 EF 00` | abs | `- [STEUERN_VAN_DSV_AUS](#job-steuern-van-dsv-aus) - $30 EF 00 Stellgliedansteuerung Van-DSV freigeben` |
| `data/bmw/ediabasx-docs-sgbd/docs/sgbd/ms_s65_3.md` | 197 | `30 C0 07` | abs | `- [STEUERN_SSP](#job-steuern-ssp) - $30 C0 07 Absperrventil Saugstrahlpumpe ansteuern` |
| `data/bmw/ediabasx-docs-sgbd/docs/sgbd/ms_s65_3.md` | 199 | `30 C4 07` | abs | `- [STEUERN_STA](#job-steuern-sta) - $30 C4 07 Startrelais ansteuern` |
| `data/bmw/ediabasx-docs-sgbd/docs/sgbd/ms_s65_3.md` | 200 | `30 C4 00` | abs | `- [STEUERN_STA_AUS](#job-steuern-sta-aus) - $30 C4 00 Ansteuerung Startrelais freigeben` |
| `data/bmw/ediabasx-docs-sgbd/docs/sgbd/ms_s65_3.md` | 313 | `30 C7 07` | ima | `- [STEUERN_KLIMA](#job-steuern-klima) - $30 C7 07 Ansteuerung Klimakompressor` |
| `data/bmw/ediabasx-docs-sgbd/docs/sgbd/ms_s65_3.md` | 3390 | `30 FA 00` | abs | `$30 FA 00 Stellgliedansteuerung Enable-Leitungen freigeben` |
| `data/bmw/ediabasx-docs-sgbd/docs/sgbd/ms_s65_3.md` | 3405 | `30 FB 07` | abs | `$30 FB 07 Abschaltung Egaskomponenten` |
| `data/bmw/ediabasx-docs-sgbd/docs/sgbd/ms_s65_3.md` | 3425 | `30 FB 00` | abs | `$30 FB 00 Abschaltung Egaskomponenten freigeben` |
| `data/bmw/ediabasx-docs-sgbd/docs/sgbd/ms_s65_3.md` | 3884 | `30 EF 00` | abs | `$30 EF 00 Stellgliedansteuerung Van-DSV freigeben` |
| `data/bmw/ediabasx-docs-sgbd/docs/sgbd/ms_s65_3.md` | 3899 | `30 C0 07` | abs | `$30 C0 07 Absperrventil Saugstrahlpumpe ansteuern` |
| `data/bmw/ediabasx-docs-sgbd/docs/sgbd/ms_s65_3.md` | 3934 | `30 C4 07` | abs | `$30 C4 07 Startrelais ansteuern` |
| `data/bmw/ediabasx-docs-sgbd/docs/sgbd/ms_s65_3.md` | 6561 | `30 C7 07` | ima | `$30 C7 07 Ansteuerung Klimakompressor` |
| `data/bmw/ediabasx-docs-sgbd/docs/sgbd/rem_20.md` | 63 | `2E 60 06` | ima | `- [_STEUERN_FH_FAH_THERMOMONITOR_AKTIV](#job-steuern-fh-fah-thermomonitor-aktiv) - Konfiguriert die Thermomonitorfunktion $2E 60 06 Setzen des Fahreseiteverfahrmodus $2E 60 07 S...` |
| `data/bmw/ediabasx-docs-sgbd/docs/sgbd/rem_20.md` | 63 | `2E 60 07` | ima | `- [_STEUERN_FH_FAH_THERMOMONITOR_AKTIV](#job-steuern-fh-fah-thermomonitor-aktiv) - Konfiguriert die Thermomonitorfunktion $2E 60 06 Setzen des Fahreseiteverfahrmodus $2E 60 07 S...` |
| `data/bmw/ediabasx-docs-sgbd/docs/sgbd/rem_20.md` | 954 | `2E 60 06` | ima | `Konfiguriert die Thermomonitorfunktion $2E 60 06 Setzen des Fahreseiteverfahrmodus $2E 60 07 Setzen des Beifahreseiteverfahrmodus` |
| `data/bmw/ediabasx-docs-sgbd/docs/sgbd/rem_20.md` | 954 | `2E 60 07` | egr | `Konfiguriert die Thermomonitorfunktion $2E 60 06 Setzen des Fahreseiteverfahrmodus $2E 60 07 Setzen des Beifahreseiteverfahrmodus` |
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
| `data/bmw/wp18_deep_hunt/klartext/crates/client/src/client.rs` | 935 | `2E 5F 84` | oil | `/// echoes a single-shot statistic reset (`2E 5F 84` → `6E 5F 84`).` |
| `data/bmw/wp18_deep_hunt/klartext/docs/service-functions-findings.md` | 488 | `2E 5F 84` | sas | `\| MSA2 history reset \| `STEUERN_MSA2HISTORIERESET` \| `2E 5F 84` \| 0x2E WDBI 0x5F84 \| tmpl `@0x128A75`; single xsend `@0x128C0F` \|` |
| `data/bmw/wp18_deep_hunt/klartext/docs/service-functions-findings.md` | 504 | `2F FF FF` | abs | `\| Actuators (`STELLER`, 45) \| `STEUERN_SELECTIV` \| `2F FF FF 03 FF FF` template + LID/FACT_A/FACT_B value-scaling spliced from the table at run time (`@0xC238A`; `tabget FACT_A/...` |
| `data/bmw/wp18_deep_hunt/klartext/docs/service-functions-findings.md` | 527 | `2E 5F 84` | oil | ``MSA2Hist` (`2E 5F 84`) first: it is a `0x2E` WriteDataByIdentifier with an **empty data record**,` |
| `data/bmw/wp18_deep_hunt/klartext/docs/superpowers/plans/2026-07-03-m8-service-function-engine.md` | 33 | `2E 5F 84` | sas | `\| MSA2 history reset \| `STEUERN_MSA2HISTORIERESET` \| `2E 5F 84` \| LOW \| Derived (M8) \|` |
| `data/bmw/wp18_deep_hunt/klartext/docs/superpowers/plans/2026-07-03-m8-service-function-engine.md` | 35 | `2E 62 00` | actuator | `\| DAROL load-data reset \| `STEUERN_DAROL_RESET` \| `2E 62 00 01` \| LOW \| Derived (M8) \|` |
| `data/ev/battery-emulator/Software/src/battery/FORD-MACH-E-BATTERY.h` | 261 | `2F 59 02` | bms | `//(21.92) RX0 7EC [8] 10 2F 59 02 FF C1 9B 00` |
| `data/ev/battery-emulator/Software/src/battery/FORD-MACH-E-BATTERY.h` | 263 | `2F C2 93` | bms | `//(21.92) RX0 7EC [8] 21 AF C1 00 00 2F C2 93` |
| `data/ev/battery-emulator/Software/src/battery/TESLA-BATTERY.cpp` | 2252 | `31 32 30` | bms | `//Pack serial number in ASCII: 00 54 47 33 32 31 32 30 (mux 0) .TG32120 + 01 32 30 30 33 41 48 58 (mux 1) .2003AHX = TG321202003AHX` |
| `data/ev/battery-emulator/Software/src/battery/TESLA-BATTERY.cpp` | 2252 | `30 30 33` | bms | `//Pack serial number in ASCII: 00 54 47 33 32 31 32 30 (mux 0) .TG32120 + 01 32 30 30 33 41 48 58 (mux 1) .2003AHX = TG321202003AHX` |
| `data/ev/dalathegreat-ev-canlogs/BMW i3/Diagnostic Example/test4-vin and status.txt` | 18 | `31 38 39` | ima | `0000 : 62 F1 8C 30 31 35 31 38 39 30 30 34 35 bñ?01518 90045` |
| `data/ev/dalathegreat-ev-canlogs/BMW i3/Diagnostic Example/test4-vin and status.txt` | 18 | `30 30 34` | ima | `0000 : 62 F1 8C 30 31 35 31 38 39 30 30 34 35 bñ?01518 90045` |
| `data/ev/dalathegreat-ev-canlogs/BMW i3/Diagnostic Example/test5-vin ands status.txt` | 50 | `31 83 07` | ima | `0010 : D0 08 34 07 DC FF FF FF FF 31 83 07 DF 07 FC 07 Ð.4.Üÿÿÿ ÿ1?.ß.ü.` |
| `data/ev/ovms-vehicles/vehicle/OVMS.V3/components/vehicle_voltampera/src/vehicle_voltampera.cpp` | 2484 | `AE 3B FF` | ima | `// start needed, unlike the engine). "07 AE 3B FF 01 01 01 01" returns 02 EE 3B and all four` |
| `data/ev/ovms-vehicles/vehicle/OVMS.V3/components/vehicle_vwegolf/src/egolf/charger.h` | 33 | `3B 1E 3D` | bms | `// - Battery management (J840) `22 1E 3B 1E 3D 74 48`: pack voltage (U16, 0.25 V), pack current (U16, 0.25 A, offset` |
| `data/ev/ovms-vehicles/vehicle/OVMS.V3/components/vehicle_vwegolf/tests/test_cells.cpp` | 65 | `2E 74 2F` | bms | `CHECK(VWeGolfBmsBatchRequest(14, more) == 0x742D && more == hex("74 2E 74 2F"), "modules 25-27: 742D-742F");` |
| `data/ev/ovms-vehicles/vehicle/OVMS.V3/components/vehicle_vwegolf/tests/test_cells.cpp` | 75 | `2E 50 74` | bms | `CHECK(batch(14, hex("6B 74 2E 50 74 2F 51")) && near(c.temp[24], 13.5) && near(c.temp[25], 0) && near(c.temp[26], 0.5),` |
| `data/ev/ovms-vehicles/vehicle/OVMS.V3/components/vehicle_vwegolf/tests/test_cells.cpp` | 83 | `2E FF 74` | bms | `CHECK(!batch(0, bad) && !batch(14, hex("6B 74 2E FF 74 2F 51")), "fill pattern in one value: no");` |
| `data/global/sensei-caruspex/crates/caruspex-record/tests/fuzz.rs` | 71 | `31 4B 5A` | abs | `"014\r0: 49 02 01 57 56 57\r1: 5A 5A 5A 31 4B 5A 36\r2: 57 31 32 33 34 35 36\r\r>",` |
| `data/global/sensei-caruspex/crates/caruspex-record/tests/fuzz.rs` | 71 | `31 32 33` | abs | `"014\r0: 49 02 01 57 56 57\r1: 5A 5A 5A 31 4B 5A 36\r2: 57 31 32 33 34 35 36\r\r>",` |
| `data/global/sensei-caruspex/crates/caruspex-record/tests/fuzz.rs` | 72 | `31 4B 5A` | abs | `"49 02 01 57 56 57 5A 5A 5A 31 4B 5A 36 57 31 32 33 34 35 36\r\r>",` |
| `data/global/sensei-caruspex/crates/caruspex-record/tests/fuzz.rs` | 72 | `31 32 33` | abs | `"49 02 01 57 56 57 5A 5A 5A 31 4B 5A 36 57 31 32 33 34 35 36\r\r>",` |
| `data/gm/wp19_deep_hunt/GM-ECU-Simulator/Core/Dps/README.md` | 183 | `AE 28 03` | egr | `Implementation: extend the existing `$3B` handler to update the `PrimedDataset`'s identifier table on a successful write. The `$1A` and `$22` handlers already read from that tab...` |
| `data/gm/wp23_deep_hunt/Forbes-OpenHaldex-C6/src/CAN/CANID.h` | 68 | `31 BA 00` | oil | `// Gen2 7H0 / 1K0 engineering stream (V12.00.2): 0x6C8 b0 bit0 + KWP 10 84 / 31 BA 00 0A (after the level-3 login)` |
| `data/gm/wp23_deep_hunt/Forbes-OpenHaldex-C6/src/ESP/Version.h` | 1277 | `31 BA 00` | oil | `10 84 + 31 BA 00 0A while 0x6C8 = 01 00 00 00 00 00 00 goes out every 20 ms (only for those few seconds), then` |
| `data/honda/honda-diagnostic-suite/hondascan/src/pat.rs` | 1318 | `2F 8B 5E` | abs | `"HDS PAT tblPids 0x62 layout (same shape as the EAT-P022/EAT-P023-linked 0x12 table, but its own signal rows link to no ECU; not linked to EAT-P018). All 22 0x62 signals are the...` |
| `data/honda/honda-diagnostic-suite/hondascan/src/writerun.rs` | 16 | `31 03 70` | actuator | `//! 0x7022-0x7028 for items 1-7), then issue `31 03 70 2x` until the routine status is 0x7F no more; 0 is` |
| `data/honda/wp18_deep_hunt/HondaDiagnosticSuite/hondascan/src/pat.rs` | 1318 | `2F 8B 5E` | abs | `"HDS PAT tblPids 0x62 layout (same shape as the EAT-P022/EAT-P023-linked 0x12 table, but its own signal rows link to no ECU; not linked to EAT-P018). All 22 0x62 signals are the...` |
| `data/honda/wp18_deep_hunt/HondaDiagnosticSuite/hondascan/src/writerun.rs` | 16 | `31 03 70` | actuator | `//! 0x7022-0x7028 for items 1-7), then issue `31 03 70 2x` until the routine status is 0x7F no more; 0 is` |
| `data/hyundai/gds4all/decrypted_xef/keyvalue (copy).xml` | 1 | `30 0B 07` | abs | `<?xml version="1.0" encoding="UTF-8"?><!-- edited with XMLSPY v2004 rel. 4 U (http://www.xmlspy.com) by Gon (ORiON) --><systemtree systemid="" mmcid="" version="" date="" author...` |
| `data/hyundai/gds4all/decrypted_xef/keyvalue (copy).xml` | 1 | `30 0B 07` | abs | `<?xml version="1.0" encoding="UTF-8"?><!-- edited with XMLSPY v2004 rel. 4 U (http://www.xmlspy.com) by Gon (ORiON) --><systemtree systemid="" mmcid="" version="" date="" author...` |
| `data/hyundai/gds4all/decrypted_xef/keyvalue (copy).xml` | 1 | `3B DA 02` | abs | `<?xml version="1.0" encoding="UTF-8"?><!-- edited with XMLSPY v2004 rel. 4 U (http://www.xmlspy.com) by Gon (ORiON) --><systemtree systemid="" mmcid="" version="" date="" author...` |
| `data/hyundai/gds4all/decrypted_xef/keyvalue (copy).xml` | 1 | `3B DA 03` | abs | `<?xml version="1.0" encoding="UTF-8"?><!-- edited with XMLSPY v2004 rel. 4 U (http://www.xmlspy.com) by Gon (ORiON) --><systemtree systemid="" mmcid="" version="" date="" author...` |
| `data/hyundai/gds4all/decrypted_xef/keyvalue.xml` | 22750 | `30 4A 01` | injector | `<keyvalue key="8311F1304A0100" desc="83 11 F1 30 4A 01 00" xpath="systemtree/addfunction/step/message/request" attr="requestvalue"/>` |
| `data/hyundai/gds4all/decrypted_xef/keyvalue.xml` | 23171 | `3B 9A 02` | epb | `<keyvalue key="07D10E3B9A020000000100000000000000" desc="07 D1 0E 3B 9A 02 00 00 00 01 00 00 00 00 00 00 00" xpath="systemtree/addfunction/step/message/request" attr="requestval...` |
| `data/hyundai/gds4all/decrypted_xef/keyvalue.xml` | 23175 | `3B 9A 02` | epb | `<keyvalue key="07D10E3B9A020000000200000000030000" desc="07 D1 0E 3B 9A 02 00 00 00 02 00 00 00 00 03 00 00" xpath="systemtree/addfunction/step/message/request" attr="requestval...` |
| `data/hyundai/gds4all/decrypted_xef/keyvalue.xml` | 23176 | `3B 9A 01` | epb | `<keyvalue key="07D10E3B9A010000000300000000000003" desc="07 D1 0E 3B 9A 01 00 00 00 03 00 00 00 00 00 00 03" xpath="systemtree/addfunction/step/message/request" attr="requestval...` |
| `data/hyundai/gds4all/decrypted_xef/keyvalue.xml` | 23758 | `30 51 33` | ima | `<keyvalue key="3637305133" desc="36 37 30 51 33" xpath="systemtree/addfunction/step/message/request/response/comcode" attr="code"/>` |
| `data/hyundai/gds4all/decrypted_xef/keyvalue.xml` | 23759 | `30 55 32` | ima | `<keyvalue key="3637305532" desc="36 37 30 55 32" xpath="systemtree/addfunction/step/message/request/response/comcode" attr="code"/>` |
| `data/hyundai/gds4all/decrypted_xef/keyvalue.xml` | 24332 | `30 F5 BF` | ima | `<keyvalue key="8071F10430F5BF400A" desc="80 71 F1 04 30 F5 BF 40 0A" xpath="systemtree/actuationtest/actuationtestnode/starttest/requestnode" attr="request"/>` |
| `data/hyundai/gds4all/decrypted_xef/keyvalue.xml` | 24903 | `3B 03 09` | bleed | `<keyvalue key="8040F1063B0309$$0000CS" desc="80 40 F1 06 3B 03 09 $$ 00 00 CS" xpath="systemtree/addfunction/step/message/request" attr="requestvalue"/>` |
| `data/hyundai/gds4all/decrypted_xef/keyvalue.xml` | 25114 | `3B 61 86` | ima | `<keyvalue key="07C10A3B6186A2FFFFC201E903" desc="07 C1 0A 3B 61 86 A2 FF FF C2 01 E9 03" xpath="systemtree/addfunction/step/message/request" attr="requestvalue"/>` |
| `data/hyundai/gds4all/decrypted_xef/keyvalue.xml` | 25525 | `31 80 7F` | egr | `<keyvalue key="07E00631807FFF0000" desc="07 E0 06 31 80 7F FF 00 00" xpath="systemtree/addfunction/step/message/request" attr="requestvalue"/>` |
| `data/hyundai/gds4all/decrypted_xef/keyvalue.xml` | 26128 | `31 37 30` | sas | `<keyvalue key="8071F1223B0102FFFFFF42480053544539323137302D334D3030314543555F415353592D414626" desc="80 71 F1 22 3B 01 02 FF FF FF 42 48 00 53 54 45 39 32 31 37 30 2D 33 4D 30 3...` |
| `data/hyundai/gds4all/decrypted_xef/keyvalue.xml` | 26128 | `30 30 31` | sas | `<keyvalue key="8071F1223B0102FFFFFF42480053544539323137302D334D3030314543555F415353592D414626" desc="80 71 F1 22 3B 01 02 FF FF FF 42 48 00 53 54 45 39 32 31 37 30 2D 33 4D 30 3...` |
| `data/hyundai/gds4all/decrypted_xef/keyvalue.xml` | 26296 | `30 70 08` | injector | `<keyvalue key="07E003307008" desc="07 E0 03 30 70 08" xpath="systemtree/addfunction/step/message/request" attr="requestvalue"/>` |
| `data/hyundai/gds4all/decrypted_xef/keyvalue.xml` | 26300 | `3B DA FF` | injector | `<keyvalue key="07E0533BDAFFXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXX...` |
| `data/hyundai/wp23_deep_hunt/universal-diagnostic-tool/internal/ecu/defs/vaz-m154-r83.json` | 58 | `30 05 06` | oil | `{"id": "coil14", "name": {"en": "Ignition coil, cylinders 1 and 4 (pulse)", "ru": "Катушка зажигания цил. 1 и 4 (импульс)"}, "kind": "pulse", "on": "30 05 06 01", "off": "30 05...` |
| `data/hyundai/wp23_deep_hunt/universal-diagnostic-tool/internal/ecu/defs/vaz-m154-r83.json` | 59 | `30 06 06` | oil | `{"id": "coil23", "name": {"en": "Ignition coil, cylinders 2 and 3 (pulse)", "ru": "Катушка зажигания цил. 2 и 3 (импульс)"}, "kind": "pulse", "on": "30 06 06 01", "off": "30 06...` |
| `data/hyundai/wp23_deep_hunt/universal-diagnostic-tool/internal/ecu/defs/vaz-m154n-euro2.json` | 119 | `30 02 06` | injector | `{"id": "inj2", "name": {"en": "Injector 2 (pulse)", "ru": "Форсунка 2 (импульс)"}, "kind": "pulse", "on": "30 02 06 01", "off": "30 02 00", "max": 300, "warning": {"en": "Each p...` |
| `data/hyundai/wp23_deep_hunt/universal-diagnostic-tool/internal/ecu/defs/vaz-m154n-euro2.json` | 120 | `30 03 06` | injector | `{"id": "inj3", "name": {"en": "Injector 3 (pulse)", "ru": "Форсунка 3 (импульс)"}, "kind": "pulse", "on": "30 03 06 01", "off": "30 03 00", "max": 300, "warning": {"en": "Each p...` |
| `data/hyundai/wp23_deep_hunt/universal-diagnostic-tool/internal/ecu/defs/vaz-m154n-euro2.json` | 121 | `30 04 06` | injector | `{"id": "inj4", "name": {"en": "Injector 4 (pulse)", "ru": "Форсунка 4 (импульс)"}, "kind": "pulse", "on": "30 04 06 01", "off": "30 04 00", "max": 300, "warning": {"en": "Each p...` |
| `data/hyundai/wp23_deep_hunt/universal-diagnostic-tool/internal/ecu/defs/vaz-m154n-euro2.json` | 122 | `30 05 06` | oil | `{"id": "coil14", "name": {"en": "Ignition coil, cylinders 1 and 4 (pulse)", "ru": "Катушка зажигания цил. 1 и 4 (импульс)"}, "kind": "pulse", "on": "30 05 06 01", "off": "30 05...` |
| `data/hyundai/wp23_deep_hunt/universal-diagnostic-tool/internal/ecu/defs/vaz-m154n-euro2.json` | 123 | `30 06 06` | oil | `{"id": "coil23", "name": {"en": "Ignition coil, cylinders 2 and 3 (pulse)", "ru": "Катушка зажигания цил. 2 и 3 (импульс)"}, "kind": "pulse", "on": "30 06 06 01", "off": "30 06...` |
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
| `data/renault/wp19_deep_hunt/Renault_Studio/packages/core-uds/bench_simulator.ts` | 880 | `3B AD FF` | ima | `// KWP2000 WriteDataByLocalIdentifier (e.g. 3B AD FF <28B/24B> or 3B DA FF <24B>)` |
| `data/renault/wp19_deep_hunt/Renault_Studio/packages/core-uds/bench_simulator.ts` | 880 | `3B DA FF` | ima | `// KWP2000 WriteDataByLocalIdentifier (e.g. 3B AD FF <28B/24B> or 3B DA FF <24B>)` |
| `data/renault/wp19_deep_hunt/Renault_Studio/packages/core-uds/brands/renault_dacia/wizards/injectors_dpf.ts` | 14 | `3B DA FF` | oil | `* Write: 3B DA FF <24B ASCII>.` |
| `data/renault/wp19_deep_hunt/Renault_Studio/packages/core-uds/brands/renault_dacia/wizards/injectors_dpf.ts` | 17 | `3B AD FF` | oil | `* Write: 3B AD FF <24B ASCII>.` |
| `data/staged/manuals_pipeline/pdfs/vw_ssp_287.pdf.txt` | 524 | `30 15 31` | abs | `30 15 31` |
| `data/staged/seedkey_and_routines/beemuu/src/js/replay_bundle.test.js` | 179 | `31 33 35` | throttle | `const vinHex = "57 42 41 56 42 31 33 35 30 36 4B 54 31 32 33 34 35";` |
| `data/staged/seedkey_and_routines/beemuu/src/js/replay_bundle.test.js` | 179 | `30 36 4B` | throttle | `const vinHex = "57 42 41 56 42 31 33 35 30 36 4B 54 31 32 33 34 35";` |
| `data/staged/seedkey_and_routines/beemuu/src/js/replay_bundle.test.js` | 179 | `31 32 33` | throttle | `const vinHex = "57 42 41 56 42 31 33 35 30 36 4B 54 31 32 33 34 35";` |
| `data/staged/seedkey_and_routines/mqb_contitool/README.en.md` | 250 | `2E 00 BE` | sas | `- **[`docs/component-protection.en.md`](docs/component-protection.en.md)** — `KSCHUTZ` & `ICUS0` internals, 38-byte hybrid trampoline disassembly, `ST M95640` mask bypass, full...` |
| `data/staged/seedkey_and_routines/mqb_contitool/README.en.md` | 250 | `2E 00 BD` | sas | `- **[`docs/component-protection.en.md`](docs/component-protection.en.md)** — `KSCHUTZ` & `ICUS0` internals, 38-byte hybrid trampoline disassembly, `ST M95640` mask bypass, full...` |
| `data/staged/wp29_asian_ford_years/mondeo-mk4-tdci-obd/README.md` | 32 | `2F 30 31` | dpf | `Podporované: `01 04 05 0B 0C 0D 0F 10 1C 1E 1F 20 21 23 2F 30 31 33 40 41 42 49 4A 4D 4E`.` |
| `data/staged/wp33_remaining_gaps/bmw_mb/bmw/bmw_sgbd_service_hex_wp33.json` | 1094 | `31 01 F5` | dpf | `"hex": "31 01 F5 70",` |
| `data/staged/wp33_remaining_gaps/bmw_mb/bmw/bmw_sgbd_service_hex_wp33.json` | 1102 | `31 01 F5` | dpf | `"hex": "31 01 F5 96",` |
| `data/staged/wp33_remaining_gaps/bmw_mb/bmw/bmw_sgbd_service_hex_wp33.json` | 1110 | `2E 5F AF` | dpf | `"hex": "2E 5F AE / 2E 5F AF",` |
| `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/docs/history/plans/2026-12-24-next-car-session.md` | 75 | `30 4E 01` | throttle | `\| 2.10 \| Engine → *ME 9 For N62*, only if a menu with *disa values* is offered \| *disa values* \| throttle angle and pedal voltages \| `30 4E 01`, `30 4C 01`, `30 46 01`, `30 47 0...` |
| `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/docs/history/plans/2026-12-24-next-car-session.md` | 75 | `30 4C 01` | throttle | `\| 2.10 \| Engine → *ME 9 For N62*, only if a menu with *disa values* is offered \| *disa values* \| throttle angle and pedal voltages \| `30 4E 01`, `30 4C 01`, `30 46 01`, `30 47 0...` |
| `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/docs/history/plans/2026-12-24-next-car-session.md` | 75 | `30 46 01` | throttle | `\| 2.10 \| Engine → *ME 9 For N62*, only if a menu with *disa values* is offered \| *disa values* \| throttle angle and pedal voltages \| `30 4E 01`, `30 4C 01`, `30 46 01`, `30 47 0...` |
| `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/docs/history/plans/2026-12-24-next-car-session.md` | 75 | `30 47 01` | throttle | `\| 2.10 \| Engine → *ME 9 For N62*, only if a menu with *disa values* is offered \| *disa values* \| throttle angle and pedal voltages \| `30 4E 01`, `30 4C 01`, `30 46 01`, `30 47 0...` |
| `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/docs/history/research/native-engine/notes/protocols_and_cable.md` | 279 | `31 80 28` | egr | `- BMW-FAST (sum checksum, verified): `83 F1 01 59 02 7F 4F` (response to `83 01 F1 19 02 ..`); `93 F1 01 62 20 00 01 00 12 28 80 32 80 28 80 31 80 28 01 00 20 28 3E`. — [SIM]` |
| `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/docs/history/results/m2-results.md` | 224 | `2E 99 02` | ima | ``85 01 F1 2E 99 02 FF FF` (0x2E WriteDataByCommonIdentifier). `FLA_65` `STATUS_SENSORPARAMETER`,` |
| `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/docs/history/results/m2-results.md` | 225 | `3B FA 01` | ima | `"Auslesen diverser Imager-parameter", sends `83 5F F1 3B FA 01` (0x3B` |
| `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/docs/history/spikes/2026-12-05-activations-tailgate.md` | 143 | `30 05 07` | actuator | `\| `STEUERN_PUMPENSTROM` \| pump current \| `STROM` 0–255 (× 100 mA) \| 0 → `86 6B F1 30 05 07 00 00 00`; 50 → `… 2D 00 00` \| **sensor override** \|` |
| `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/docs/history/spikes/2026-12-05-activations-tailgate.md` | 144 | `30 12 07` | actuator | `\| `STEUERN_PUMPE` \| drive the pump \| `AUF`, `ZU` (`EIN`/`AUS`), `FREQUENZ`, `TASTVERHAELTNIS` \| `EIN;AUS;250;50` → `86 6B F1 30 12 07 FA 0F 18`; `AUS;AUS;250;0` → `… FA 0F 00` \|...` |
| `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/docs/history/spikes/2026-12-05-activations-tailgate.md` | 145 | `30 11 07` | actuator | `\| `STEUERN_VENTIL` \| drive the valve \| `FREQUENZ`, `TASTVERHAELTNIS` \| `250;50` → `86 6B F1 30 11 07 FA 64 32` \| **actuator, direct** \|` |
| `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/docs/history/spikes/2026-12-05-activations-tailgate.md` | 186 | `30 16 07` | egr | `\| `S_HKL;ein` \| `84 72 F1 30 16 07 01` \|` |
| `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/docs/history/spikes/2026-12-05-activations-tailgate.md` | 187 | `30 16 07` | egr | `\| `S_HKL;aus` \| `84 72 F1 30 16 07 00` \|` |
| `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/docs/history/spikes/2026-12-05-activations-tailgate.md` | 189 | `30 60 07` | egr | `\| `OUT_ZV_MOT_HKL;ein` \| `84 72 F1 30 60 07 01` \|` |
| `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/docs/history/spikes/2026-12-05-activations-tailgate.md` | 190 | `30 60 07` | egr | `\| `OUT_ZV_MOT_HKL;aus` \| `84 72 F1 30 60 07 00` \|` |
| `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/docs/history/spikes/2026-12-05-activations-tailgate.md` | 191 | `30 60 00` | egr | `\| `OUT_ZV_MOT_HKL` \| `83 72 F1 30 60 00` \|` |
| `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/docs/history/spikes/2026-12-05-activations-tailgate.md` | 208 | `30 06 07` | egr | `\| `KGM_60` \| `… SPIEGEL_FA;LINKS;256` \| `88 00 F1 30 06 07 11 19 00 00 00` \| no \| the time wraps to 0; no range check \|` |
| `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/docs/history/spikes/2026-12-05-activations-tailgate.md` | 209 | `30 06 07` | egr | `\| `KGM_60` \| `STEUERN_POSITION_DIREKT_SPIEGEL` `SPIEGEL_FA;100;100` \| `87 00 F1 30 06 07 22 64 64 00` \| no \| moves to a position \|` |
| `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/docs/history/spikes/2026-12-05-activations-tailgate.md` | 210 | `30 01 07` | egr | `\| `LM_AHL` (`70`) \| `STEUERN_LAMPEN_DIGITAL` `AUSGANG_FRA_LINKS_HINTEN;ein` (rear left indicator) \| `83 70 F1 22 34 01`, then `85 70 F1 30 01 07 0A 72` \| **yes**, a read (`22 34...` |
| `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/docs/history/spikes/2026-12-05-activations-tailgate.md` | 210 | `30 01 07` | egr | `\| `LM_AHL` (`70`) \| `STEUERN_LAMPEN_DIGITAL` `AUSGANG_FRA_LINKS_HINTEN;ein` (rear left indicator) \| `83 70 F1 22 34 01`, then `85 70 F1 30 01 07 0A 72` \| **yes**, a read (`22 34...` |
| `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/docs/history/spikes/2026-12-05-activations-tailgate.md` | 211 | `30 12 07` | egr | `\| `LM_AHL` \| `STEUERN_AL_EINSCHALTEN` `ein` / `aus` (dipped beam) \| `84 70 F1 30 12 07 01` / `… 12 07 00` \| no \| no \|` |
| `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/docs/history/spikes/2026-12-05-activations-tailgate.md` | 212 | `30 08 07` | egr | `\| `KGM_60` \| `STEUERN_ZENTRALVERRIEGELUNG` `ER` (unlock) / `VR` (lock) \| `84 00 F1 30 08 07 01` / `… 08 07 03` \| no \| a lock action \|` |
| `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/docs/history/spikes/2026-12-05-activations-tailgate.md` | 214 | `31 FD 00` | egr | `\| `DWA_E65` (`41`) \| `STEUERN_SIGNAL_HK_REVERSIEREN` (alarm sounds the "tailgate reversing" double tone 3 times) \| `83 41 F1 31 FD 00` \| no \| yes, by its description \|` |
| `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/docs/history/spikes/2026-12-05-activations-tailgate.md` | 234 | `30 16 07` | egr | `\| `KBM_60 STEUERN_DIGITAL` \| refused, `deny.substring:STEUER` \| `would_latch` \| `30 16 07 01`, `30 16 00`, `30 60 07 01` refused, `service` \|` |
| `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/docs/history/spikes/2026-12-05-activations-tailgate.md` | 234 | `30 60 07` | egr | `\| `KBM_60 STEUERN_DIGITAL` \| refused, `deny.substring:STEUER` \| `would_latch` \| `30 16 07 01`, `30 16 00`, `30 60 07 01` refused, `service` \|` |
| `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/docs/history/spikes/2026-12-05-activations-tailgate.md` | 276 | `30 06 07` | egr | `\| Mirror, driver's side, left 0.5 s (`KGM_60 STEUERN_POSITION_SPIEGEL` `SPIEGEL_FA;LINKS;5`) \| `00`: `30 06 07 11 19 05 00 00` \| `00`: `30 06 07 11 09 00 00 00` (`NEUTRAL`), as...` |
| `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/docs/history/spikes/2026-12-05-activations-tailgate.md` | 278 | `30 16 07` | egr | `\| Tailgate button press (`KBM_60 STEUERN_DIGITAL` `S_HKL;ein`) \| `72`: `30 16 07 01` \| `72`: `30 16 07 00`, then `72`: `30 16 00` \| no \|` |
| `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/docs/history/spikes/2026-12-05-activations-tailgate.md` | 278 | `30 16 07` | egr | `\| Tailgate button press (`KBM_60 STEUERN_DIGITAL` `S_HKL;ein`) \| `72`: `30 16 07 01` \| `72`: `30 16 07 00`, then `72`: `30 16 00` \| no \|` |
| `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/docs/history/spikes/2026-12-05-activations-tailgate.md` | 279 | `30 03 07` | egr | `\| Tailgate, HKL's own button (`HKL_65_2 STEUERN_TOEHK` `EIN`), only if the trace shows INPA uses it \| `6B`: `30 03 07 01` \| `6B`: `30 03 07 00` (no return-control form exists) \|...` |
| `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/docs/history/spikes/2026-12-05-activations-tailgate.md` | 279 | `30 03 07` | egr | `\| Tailgate, HKL's own button (`HKL_65_2 STEUERN_TOEHK` `EIN`), only if the trace shows INPA uses it \| `6B`: `30 03 07 01` \| `6B`: `30 03 07 00` (no return-control form exists) \|...` |
| `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/docs/history/spikes/2026-12-05-activations-tailgate.md` | 346 | `30 03 07` | egr | ``30 03 07 01` to `6B`, `30 16 07 01` to `72`, or something else? How long between press and` |
| `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/docs/history/spikes/2026-12-05-activations-tailgate.md` | 346 | `30 16 07` | egr | ``30 03 07 01` to `6B`, `30 16 07 01` to `72`, or something else? How long between press and` |
| `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/docs/history/spikes/2026-12-05-write-classes.md` | 134 | `30 42 08` | egr | `\| `EHC_E65 FAHRZEUG_HOEHE_ABGLEICHEN 5;5;2` \| 9 reads (`22 38 21` … `22 31 26`), then `30 42 08 …`, `30 43 08 …`, then `11 01` \| several steps; it measures, adjusts, then resets...` |
| `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/docs/history/spikes/2026-12-05-write-classes.md` | 134 | `30 43 08` | egr | `\| `EHC_E65 FAHRZEUG_HOEHE_ABGLEICHEN 5;5;2` \| 9 reads (`22 38 21` … `22 31 26`), then `30 42 08 …`, `30 43 08 …`, then `11 01` \| several steps; it measures, adjusts, then resets...` |
| `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/docs/history/spikes/2026-12-05-write-classes.md` | 159 | `2E 30 00` | egr | `\| `C_C_SCHREIBEN` (block `3000`, 8 bytes) \| `8B xx F1 2E 30 00 11 22 33 44 55 66 77 88` \| one telegram, the block as given \|` |
| `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/docs/history/spikes/2026-12-05-write-classes.md` | 161 | `2E 3F FF` | egr | `\| `C_AEI_LESEN` / `C_AEI_SCHREIBEN` \| `22 3F FF` / `2E 3F FF <2 bytes>` \| the coding change index \|` |
| `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/docs/history/spikes/2026-12-05-write-classes.md` | 164 | `2E F0 03` | egr | `\| `SET_ENDE_CODIERUNG` (`CCC_60`, `CCCA60`, `CCCG60`, `ASK_60`) \| `2E F0 03 00`, `2E F0 06`, `2E F0 60 00` \| "store coding data" at the end, on the head units \|` |
| `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/docs/history/spikes/2026-12-05-write-classes.md` | 164 | `2E F0 06` | egr | `\| `SET_ENDE_CODIERUNG` (`CCC_60`, `CCCA60`, `CCCG60`, `ASK_60`) \| `2E F0 03 00`, `2E F0 06`, `2E F0 60 00` \| "store coding data" at the end, on the head units \|` |
| `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/docs/history/spikes/2026-12-05-write-classes.md` | 164 | `2E F0 60` | egr | `\| `SET_ENDE_CODIERUNG` (`CCC_60`, `CCCA60`, `CCCG60`, `ASK_60`) \| `2E F0 03 00`, `2E F0 06`, `2E F0 60 00` \| "store coding data" at the end, on the head units \|` |
| `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/policy/cases/telegram-cases.json` | 223 | `30 0E 00` | oil | `"frame": "83 12 F1 30 0E 00",` |
| `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/policy/cases/telegram-cases.json` | 230 | `30 0E 02` | oil | `"frame": "83 12 F1 30 0E 02",` |
| `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/policy/cases/telegram-cases.json` | 237 | `30 0E 04` | oil | `"frame": "83 12 F1 30 0E 04",` |
| `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/policy/cases/telegram-cases.json` | 244 | `30 0E 07` | oil | `"frame": "83 12 F1 30 0E 07",` |
| `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/policy/cases/telegram-cases.json` | 251 | `30 0E 08` | oil | `"frame": "83 12 F1 30 0E 08",` |
| `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/policy/cases/telegram-cases.json` | 258 | `30 0E 07` | oil | `"frame": "85 12 F1 30 0E 07 FF 00",` |
| `data/staged/wp33_remaining_gaps/bmw_mb/bmw/repos/bimmer-bridge/policy/cases/telegram-cases.json` | 300 | `30 48 00` | egr | `"frame": "83 12 F1 30 48 00",` |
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
| `data/staged/wp33_remaining_gaps/toyota_hkmc/kaikozlov__ghidra_rh850/docs/security/fuzz-oracle-methodology.md` | 323 | `2E 20 12` | abs | `single-frame `2E 20 12 01` reaches `0x95674` at 39,289,285 and transmits` |
| `data/staged/wp33_remaining_gaps/toyota_hkmc/kaikozlov__ghidra_rh850/docs/security/mackey-registration.md` | 173 | `31 01 30` | abs | `The `start_key_update_3002` frame is exactly 68 bytes: the 4-byte `31 01 30 02`` |
| `data/staged/wp33_remaining_gaps/toyota_hkmc/kaikozlov__ghidra_rh850/docs/variants/camry-2026-live-baseline.md` | 1559 | `30 00 28` | ima | `call's CTS queue entry: `30 00 28 00 00 00 00 00`, source PDU `0x0801`, CAN ID` |
| `data/staged/wp33_remaining_gaps/toyota_hkmc/kaikozlov__ghidra_rh850/docs/variants/camry-2026-live-baseline.md` | 8646 | `2E 20 12` | egr | `single-frame `2E 20 12 01` positive control reaches` |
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

*… 63 additional uncovered rows omitted from this table.*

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
| `data/staged/wp33_remaining_gaps/renault_dacia/repos/renault_dacia_ddt4all/src/ddt4all/core/ecu/ecu_scanner.py` | 6 |
| `data/staged/wp33_remaining_gaps/toyota_hkmc/extracted/toyota_gon7187_diesel_hybrid_routines.json` | 6 |
| `data/staged/wp34_opel/downloads/gminfo_resources/platform/vip_ipc_ghs.md` | 6 |
| `data/bmw/node-bmw-ref/ibus/bus-lib.txt` | 5 |

## SQLite cross-check snapshot

- `routines` rows scanned: **177459** (`wp32` kinds: 236)
- `proxi_coding` rows scanned: **109098** (`wp32` kinds: 167)
- Distinct diagnostic 3-byte signatures found in SQLite: **1932**

## Freshness & verification

- Regenerate after every data/schema rebuild: `python3 -B tools/audit_local_hidden_routines.py`.
- `tools/verify_16gb_deterministic.py` checks this report exists, its `db_mtime_ns` matches the live DB, and the report is newer than the DB.
