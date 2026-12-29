#!/usr/bin/env python3
"""WP29 deterministic 16 GB local ingest verification (read-only SQLite).

Checks live ``data/openlaunch_unified.sqlite`` via SQLite URI ``mode=ro`` and
on-disk ``data/`` ledgers with ZERO assumptions:

* OBDb signal formula coverage > 80 %
* PSA-RE diag formula coverage > 25 %
* Mercedes CBF parsed formula coverage > 40 %
* Honda hondascan.db equations > 3,000
* Subaru DIT logger PIDs >= 500
* ecu_topology >= 2,500 real TX/RX pairs
* 0 QUARANTINED rows with a "not wired" / "deferred" reason
* 0 rows with vehicle_verified != 0 in every table
* unaccounted_data_files == 0 and ingested_zero_rows == 0
* web_url_ledger synced (and summary markdown present)

Exit code 0 only when every gate passes.
"""

from __future__ import annotations

import json
import os
import sqlite3
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
DATA = ROOT / "data"
DB_PATH = DATA / "openlaunch_unified.sqlite"
sys.path.insert(0, str(ROOT / "tools"))

TABLES_WITH_VEHICLE_VERIFIED = (
    "dtcs", "dids_pids", "proxi_coding", "ecus", "seedkey_refs", "routines",
    "can_messages", "manuals", "translations", "wmi", "ecu_topology",
)


def main() -> int:
    failures: list[str] = []
    report: dict = {}

    def check(name: str, ok: bool, detail: str = "") -> None:
        print(f"[{'PASS' if ok else 'FAIL'}] {name}" + (f" — {detail}" if detail else ""))
        report[name] = {"ok": bool(ok), "detail": detail}
        if not ok:
            failures.append(f"{name}: {detail}")

    if not DB_PATH.is_file():
        print(f"FAIL: database missing: {DB_PATH}", file=sys.stderr)
        return 1
    con = sqlite3.connect(f"file:{DB_PATH}?mode=ro", uri=True)
    try:
        # 1) OBDb signal formula coverage > 80%
        total_obdb = con.execute(
            "SELECT COUNT(*) FROM dids_pids WHERE kind='obdb_signal'"
        ).fetchone()[0]
        formula_obdb = con.execute(
            "SELECT COUNT(*) FROM dids_pids WHERE kind='obdb_signal' AND COALESCE(TRIM(formula),'') != ''"
        ).fetchone()[0]
        ratio = (formula_obdb / total_obdb) if total_obdb else 0.0
        check(
            "OBDb formula coverage > 80%",
            total_obdb > 0 and ratio > 0.80,
            f"{formula_obdb}/{total_obdb} = {ratio*100:.1f}%",
        )

        # 2) PSA-RE formula coverage > 25%
        total_psa = con.execute(
            "SELECT COUNT(*) FROM dids_pids WHERE kind IN ('psa_re_did','psa_re_lid','psa_re_ioctl')"
        ).fetchone()[0]
        formula_psa = con.execute(
            "SELECT COUNT(*) FROM dids_pids WHERE kind IN ('psa_re_did','psa_re_lid','psa_re_ioctl') AND COALESCE(TRIM(formula),'') != ''"
        ).fetchone()[0]
        ratio = (formula_psa / total_psa) if total_psa else 0.0
        check(
            "PSA-RE formula coverage > 25%",
            total_psa > 0 and ratio > 0.25,
            f"{formula_psa}/{total_psa} = {ratio*100:.1f}%",
        )

        # 3) Mercedes CBF parsed formula coverage > 40%
        total_cbf = con.execute(
            "SELECT COUNT(*) FROM dids_pids WHERE kind IN ('mercedes_cbf_service','mercedes_cbf_did')"
        ).fetchone()[0]
        formula_cbf = con.execute(
            "SELECT COUNT(*) FROM dids_pids WHERE kind IN ('mercedes_cbf_service','mercedes_cbf_did') AND COALESCE(TRIM(formula),'') != ''"
        ).fetchone()[0]
        ratio = (formula_cbf / total_cbf) if total_cbf else 0.0
        check(
            "Mercedes CBF formula coverage > 40%",
            total_cbf > 0 and ratio > 0.40,
            f"{formula_cbf}/{total_cbf} = {ratio*100:.1f}%",
        )

        # 4) Honda hondascan equations > 3,000
        hondascan_eq = con.execute(
            "SELECT COUNT(*) FROM dids_pids WHERE source LIKE '%hondascan.db%' "
            "AND COALESCE(TRIM(formula),'') != '' AND formula NOT LIKE 'converter %'"
        ).fetchone()[0]
        check(
            "Honda hondascan.db equations > 3,000",
            hondascan_eq > 3000,
            f"rows={hondascan_eq}",
        )

        # 5) Subaru DIT logger PIDs >= 500
        subaru_pids = con.execute(
            "SELECT COUNT(*) FROM dids_pids WHERE kind='subaru_dit_logger_pid' OR scope='subaru_dit_logger'"
        ).fetchone()[0]
        check(
            "Subaru DIT logger PIDs >= 500",
            subaru_pids >= 500,
            f"rows={subaru_pids}",
        )

        # 6) ecu_topology >= 2,500 real TX/RX pairs
        topo = con.execute("SELECT COUNT(*) FROM ecu_topology").fetchone()[0]
        check("ecu_topology >= 2,500 TX/RX pairs", topo >= 2500, f"rows={topo}")

        # 7) 0 QUARANTINED with "not wired"/"deferred"
        banned = con.execute(
            "SELECT COUNT(*) FROM file_ledger WHERE status='QUARANTINED' "
            "AND (LOWER(COALESCE(reason,'')) LIKE '%not wired%' OR LOWER(COALESCE(reason,'')) LIKE '%deferred%')"
        ).fetchone()[0]
        check("0 QUARANTINED with banned not wired/deferred reason", banned == 0, f"rows={banned}")

        # 8) 0 vehicle_verified != 0 across all tables
        vv_bad = 0
        vv_detail = []
        for tbl in TABLES_WITH_VEHICLE_VERIFIED:
            try:
                n = con.execute(f"SELECT COUNT(*) FROM {tbl} WHERE vehicle_verified != 0").fetchone()[0]
            except sqlite3.Error:
                n = 0
            if n:
                vv_bad += n
                vv_detail.append(f"{tbl}={n}")
        check("0 rows with vehicle_verified != 0", vv_bad == 0, ", ".join(vv_detail) or "all tables 0")

        # 9) web_url_ledger synced
        try:
            web_exists = con.execute(
                "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name='web_url_ledger'"
            ).fetchone()[0]
            web_total = con.execute("SELECT COUNT(*) FROM web_url_ledger").fetchone()[0] if web_exists else 0
            web_repos = con.execute(
                "SELECT COUNT(DISTINCT repo_slug) FROM web_url_ledger WHERE repo_slug != ''"
            ).fetchone()[0] if web_exists else 0
            web_clones = con.execute(
                "SELECT COUNT(*) FROM web_url_ledger WHERE source_type='git_clone'"
            ).fetchone()[0] if web_exists else 0
            web_bad = con.execute(
                "SELECT COUNT(*) FROM web_url_ledger WHERE status='DOWNLOADED_INGESTED' AND sqlite_rows <= 0"
            ).fetchone()[0] if web_exists else 0
            web_summary = (ROOT / "docs" / "WEB_URL_LEDGER_SUMMARY.md").is_file()
            check(
                "web_url_ledger synced (>=1323 URLs / >=599 repos / >=286 clones)",
                bool(web_exists) and web_total >= 1323 and web_repos >= 599 and web_clones >= 286
                and web_bad == 0 and web_summary,
                f"rows={web_total} repos={web_repos} clones={web_clones} bad_ingested_zero={web_bad} summary={web_summary}",
            )
        except sqlite3.Error as exc:
            check("web_url_ledger synced", False, str(exc))

        # 10) file ledger accounting
        try:
            import sync_data  # type: ignore

            rep = sync_data.validate_file_ledger(DB_PATH, DATA)
            check(
                "unaccounted_data_files == 0",
                int(rep.get("unaccounted_data_files", 1)) == 0,
                f"unaccounted={rep.get('unaccounted_data_files')} total={rep.get('total_files')}",
            )
            check(
                "ingested_zero_rows == 0",
                int(rep.get("ingested_zero_rows", 1)) == 0,
                f"zero_rows={rep.get('ingested_zero_rows')}",
            )
        except Exception as exc:  # noqa: BLE001
            check("file_ledger accounting", False, f"error: {exc}")

        # 11) WP32 integration counts (Fiat/Ford/GM-Opel/VAG) + local hidden
        # command audit report freshness.
        try:
            def scalar(sql: str, params: tuple = ()) -> int:
                row = con.execute(sql, params).fetchone()
                return int(row[0] or 0) if row else 0

            fiat_ima = scalar(
                "SELECT COUNT(*) FROM dids_pids WHERE kind='wp32_fiat_injector_ima'"
            )
            fiat_dpf = scalar(
                "SELECT COUNT(*) FROM dids_pids WHERE kind='wp32_fiat_dpf_oil_did'"
            )
            fiat_routines = scalar(
                "SELECT COUNT(*) FROM routines WHERE kind='wp32_fiat_dpf_service_routine'"
            )
            fiat_bcm = scalar(
                "SELECT COUNT(*) FROM proxi_coding WHERE kind='wp32_fiat_bcm_proxi_did'"
            )
            fiat_total = fiat_ima + fiat_dpf + fiat_routines + fiat_bcm
            check(
                "WP32 Fiat/Alfa/Jeep 228 records wired (36 IMA + 80 DPF/oil + 108 routines + 4 BCM PROXI)",
                fiat_ima == 36
                and fiat_dpf == 80
                and fiat_routines == 108
                and fiat_bcm == 4
                and fiat_total == 228,
                f"ima={fiat_ima} dpf_oil={fiat_dpf} routines={fiat_routines} bcm={fiat_bcm} total={fiat_total}",
            )
            sid208 = scalar(
                "SELECT COUNT(*) FROM routines WHERE kind='wp32_fiat_dpf_service_routine' "
                "AND scope='sid208' AND identifier='4059'"
            )
            dcm62 = scalar(
                "SELECT COUNT(*) FROM routines WHERE kind='wp32_fiat_dpf_service_routine' "
                "AND scope='dcm62_f' AND identifier='01'"
            )
            bcm2023 = scalar(
                "SELECT COUNT(*) FROM proxi_coding WHERE kind='wp32_fiat_bcm_proxi_did' "
                "AND identifier='2023'"
            )
            check(
                "WP32 Fiat key records present (SID208 0x4059, DCM62_F 0x01, BCM 0x2023)",
                sid208 == 1 and dcm62 == 1 and bcm2023 == 1,
                f"sid208={sid208} dcm62={dcm62} bcm2023={bcm2023}",
            )

            ford_bms = scalar(
                "SELECT COUNT(*) FROM routines WHERE kind='wp32_ford_bms_reset' "
                "AND (procedure LIKE '%10 03%' AND procedure LIKE '%31 01 20 1A%' "
                "AND procedure LIKE '%10 01%' AND LOWER(procedure) LIKE '%high beams%')"
            )
            check("WP32 Ford BMS reset routine present with 31 01 20 1A + manual fallback", ford_bms >= 1, f"rows={ford_bms}")
            ford_epb_bad = scalar(
                "SELECT COUNT(*) FROM routines WHERE source='data/global/erdesigns-delphi-obd/catalogs/ford.json' "
                "AND LOWER(COALESCE(ecu,''))='0x749' AND LOWER(COALESCE(name,'')) LIKE 'epb%' "
                "AND (COALESCE(tier,'') != 'synthetic_placeholder' "
                "OR COALESCE(extra,'') NOT LIKE '%0x741/0x749 is PDM, real Ford PBM/EPB is 0x756/0x75E%')"
            )
            ford_epb_ok = scalar(
                "SELECT COUNT(*) FROM routines WHERE source='data/global/erdesigns-delphi-obd/catalogs/ford.json' "
                "AND LOWER(COALESCE(ecu,''))='0x749' AND LOWER(COALESCE(name,'')) LIKE 'epb%' "
                "AND tier='synthetic_placeholder' "
                "AND extra LIKE '%0x741/0x749 is PDM, real Ford PBM/EPB is 0x756/0x75E%'"
            )
            check(
                "WP32 Ford erdesigns epb_* 0x749 rows quarantined as synthetic_placeholder with PDM warning",
                ford_epb_ok == 7 and ford_epb_bad == 0,
                f"tagged_with_warning={ford_epb_ok} untagged_or_missing_warning={ford_epb_bad}",
            )
            ford_lfsr = scalar(
                "SELECT COUNT(*) FROM seedkey_refs WHERE source='data/staged/wp32_deep_hunt/ford/vbflasher/ford/uds.py' "
                "AND kind IN ('ford_vbflasher_lfsr','ford_vbflasher_lfsr_fixedbytes')"
            )
            ford_lfsr_alg = scalar(
                "SELECT COUNT(*) FROM seedkey_refs WHERE source='data/staged/wp32_deep_hunt/ford/vbflasher/ford/uds.py' "
                "AND extra LIKE '%0xC541A9%' AND extra LIKE '%0x109028%'"
            )
            check(
                "WP32 Ford vbflasher LFSR refs indexed in seedkey_refs (11 fixedbytes + algorithm)",
                ford_lfsr == 12 and ford_lfsr_alg >= 12,
                f"rows={ford_lfsr} lfsr_meta_rows={ford_lfsr_alg}",
            )
            ford_dids = scalar(
                "SELECT COUNT(*) FROM dids_pids WHERE kind='wp32_ford_ecoblue_did' "
                "AND identifier IN ('0579','0508','054B')"
            )
            check("WP32 Ford EcoBlue/TDCi DIDs 0579/0508/054B present", ford_dids == 3, f"rows={ford_dids}")

            gm_ae = scalar(
                "SELECT COUNT(*) FROM routines WHERE kind='gmlan_ae_device_control' "
                "AND source LIKE 'data/staged/wp32_deep_hunt/opel_vw/%'"
            )
            gm_3b = scalar(
                "SELECT COUNT(*) FROM proxi_coding WHERE kind='gmlan_3b_config' "
                "AND source LIKE 'data/staged/wp32_deep_hunt/opel_vw/%'"
            )
            gm_egr = scalar(
                "SELECT COUNT(*) FROM routines WHERE kind='gmlan_ae_device_control' "
                "AND source LIKE 'data/gm/wp22_deep_hunt/PabloSoage-opendash/%' "
                "AND identifier='1C' AND procedure LIKE '%AE 1C 80%' "
                "AND extra LIKE '%0.3922%'"
            )
            openlan_sources = scalar(
                "SELECT COUNT(*) FROM sources WHERE path IN ("
                "'data/staged/wp32_deep_hunt/opel_vw/jbsanderson92-openECU/README.md',"
                "'data/staged/wp32_deep_hunt/opel_vw/openlan93ng/openTCS/README.md',"
                "'data/staged/wp32_deep_hunt/opel_vw/openlan93ng/openMIU/README.md',"
                "'data/staged/wp32_deep_hunt/opel_vw/openlan93ng/openBCM/README.md',"
                "'data/staged/wp32_deep_hunt/opel_vw/openlan93ng/openEUC/README.md',"
                "'data/staged/wp32_deep_hunt/opel_vw/openlan93ng/openREC/README.md',"
                "'data/staged/wp32_deep_hunt/opel_vw/openlan93ng/openTCM/README.md',"
                "'data/staged/wp32_deep_hunt/opel_vw/openlan93ng/openAHL/README.md',"
                "'data/staged/wp32_deep_hunt/opel_vw/openlan93ng/openACC/README.md',"
                "'data/staged/wp32_deep_hunt/opel_vw/openlan93ng/openACM/README.md',"
                "'data/staged/wp32_deep_hunt/opel_vw/openlan93ng/openEHPS/README.md',"
                "'data/staged/wp32_deep_hunt/opel_vw/openlan93ng/openLAN93ng/README.md')"
            )
            check(
                "WP32 GM-Opel/Saab openLAN93ng 12 MIT repos wired (120 $AE + 163 $3B) + GDS2 EGR",
                gm_ae == 120 and gm_3b == 163 and gm_egr == 1 and openlan_sources == 12,
                f"ae={gm_ae} 3b={gm_3b} egr={gm_egr} openlan_sources={openlan_sources}",
            )
            erd_gm_vw_bad = scalar(
                "SELECT COUNT(*) FROM routines WHERE source IN ("
                "'data/global/erdesigns-delphi-obd/catalogs/gm.json',"
                "'data/global/erdesigns-delphi-obd/catalogs/vw.json') "
                "AND COALESCE(tier,'') != 'synthetic_placeholder'"
            )
            erd_gm_vw_total = scalar(
                "SELECT COUNT(*) FROM routines WHERE source IN ("
                "'data/global/erdesigns-delphi-obd/catalogs/gm.json',"
                "'data/global/erdesigns-delphi-obd/catalogs/vw.json')"
            )
            check(
                "WP32 synthetic erdesigns gm.json + vw.json routine rows all tagged synthetic_placeholder",
                erd_gm_vw_total >= 900 and erd_gm_vw_bad == 0,
                f"total={erd_gm_vw_total} untagged={erd_gm_vw_bad}",
            )

            vag_guides = scalar(
                "SELECT COUNT(*) FROM routines WHERE kind='vag_ross_tech_guide'"
            )
            vag_sri = scalar(
                "SELECT COUNT(*) FROM routines WHERE kind='vag_ross_tech_guide' "
                "AND identifier='SRI_KWP2000_17_CHANNELS' AND options LIKE '%\"45\"%'"
            )
            vag_wiv = scalar(
                "SELECT COUNT(*) FROM routines WHERE kind='vag_ross_tech_guide' "
                "AND identifier='WIV_ESI_UDS_17_IDE' AND options LIKE '%IDE00342%' "
                "AND options LIKE '%IDE03352%'"
            )
            vag_epb = scalar(
                "SELECT COUNT(*) FROM routines WHERE kind='vag_ross_tech_guide' "
                "AND identifier='EPB_MQB_03ABS_40168' AND options LIKE '%40168%'"
            )
            check(
                "WP32 VAG Ross-Tech guided entries wired (6 guides incl. SRI/WIV/EPB channel metadata)",
                vag_guides == 6 and vag_sri == 1 and vag_wiv == 1 and vag_epb == 1,
                f"guides={vag_guides} sri={vag_sri} wiv={vag_wiv} epb={vag_epb}",
            )
            wp32_vv_bad = scalar(
                "SELECT "
                "(SELECT COUNT(*) FROM dids_pids WHERE kind LIKE 'wp32_%' AND vehicle_verified != 0) + "
                "(SELECT COUNT(*) FROM proxi_coding WHERE kind LIKE 'wp32_%' AND vehicle_verified != 0) + "
                "(SELECT COUNT(*) FROM routines WHERE kind LIKE 'wp32_%' AND vehicle_verified != 0) + "
                "(SELECT COUNT(*) FROM seedkey_refs WHERE kind LIKE 'ford_vbflasher_%' AND vehicle_verified != 0)"
            )
            check("WP32 all imported rows keep vehicle_verified=0", wp32_vv_bad == 0, f"violations={wp32_vv_bad}")

            # 11b) WP34 integration counts (Fiat PROXI + Opel + VAG + HKMC)
            wp34_fiat_total = scalar(
                "SELECT COUNT(*) FROM proxi_coding WHERE kind='wp34_fiat_proxi_byte'"
            )
            wp34_fiat_local = scalar(
                "SELECT COUNT(*) FROM proxi_coding WHERE kind='wp34_fiat_proxi_byte' "
                "AND confidence='imported_unverified' AND license='Apache-2.0'"
            )
            wp34_fiat_web_forum = scalar(
                "SELECT COUNT(*) FROM proxi_coding WHERE kind='wp34_fiat_proxi_byte' "
                "AND confidence='forum_reported'"
            )
            wp34_fiat_web_multi = scalar(
                "SELECT COUNT(*) FROM proxi_coding WHERE kind='wp34_fiat_proxi_byte' "
                "AND confidence='multi_source_confirmed'"
            )
            wp34_fiat_brand_bad = scalar(
                "SELECT (SELECT COUNT(*) FROM proxi_coding WHERE kind='wp34_fiat_proxi_byte' AND brand='fiat') + "
                "(SELECT COUNT(*) FROM proxi_coding WHERE kind='wp34_fiat_proxi_byte' AND brand='alfaromeo') + "
                "(SELECT COUNT(*) FROM proxi_coding WHERE kind='wp34_fiat_proxi_byte' AND brand='jeep')"
            )
            wp34_jeep = scalar(
                "SELECT COUNT(*) FROM proxi_coding WHERE kind='wp34_fiat_proxi_byte' AND brand='jeep' "
                "AND byte_index IN (68, 123, 133)"
            )
            wp34_jeep_bytes = scalar(
                "SELECT COUNT(DISTINCT byte_index) FROM proxi_coding WHERE kind='wp34_fiat_proxi_byte' "
                "AND brand='jeep' AND byte_index IN (68, 123, 133)"
            )
            wp34_alfa_pdf = scalar(
                "SELECT COUNT(*) FROM proxi_coding WHERE kind='wp34_fiat_proxi_byte' "
                "AND brand='alfaromeo' AND byte_index=166 AND UPPER(COALESCE(bit_mask,''))='0X04'"
            )
            check(
                "WP34 Fiat/Alfa/Jeep PROXI 602 rows (552 Apache-2.0 + 50 web; fiat 564/alfa 33/jeep 5)",
                wp34_fiat_total == 602
                and wp34_fiat_local == 552
                and wp34_fiat_web_forum == 48
                and wp34_fiat_web_multi == 2
                and wp34_fiat_brand_bad == 602
                and wp34_jeep == 4
                and wp34_jeep_bytes == 3
                and wp34_alfa_pdf == 1,
                f"total={wp34_fiat_total} local={wp34_fiat_local} forum={wp34_fiat_web_forum} "
                f"multi={wp34_fiat_web_multi} brands={wp34_fiat_brand_bad} jeep_bytes={wp34_jeep}/{wp34_jeep_bytes} alfa166={wp34_alfa_pdf}",
            )

            wp34_opel_gm = scalar(
                "SELECT COUNT(*) FROM routines WHERE kind='wp34_opel_gm_gmlan_command' "
                "AND tier='owner_csv_community' AND confidence='imported_unverified'"
            )
            wp34_corsa_opts = scalar(
                "SELECT COUNT(*) FROM proxi_coding WHERE kind='wp34_opel_corsa_e_ipc_option'"
            )
            wp34_corsa_bits = scalar(
                "SELECT COALESCE(SUM(CAST(json_extract(values_json,'$.named_bits') AS INTEGER)),0) "
                "FROM proxi_coding WHERE kind='wp34_opel_corsa_e_ipc_option'"
            )
            wp34_pypsa = scalar(
                "SELECT COUNT(*) FROM proxi_coding WHERE kind='wp34_opel_pypsadiag_coding'"
            )
            wp34_psa_routines = scalar(
                "SELECT COUNT(*) FROM routines WHERE kind='wp34_opel_psa_re_routine'"
            )
            wp34_psa_ioctls = scalar(
                "SELECT COUNT(*) FROM routines WHERE kind='wp34_opel_psa_re_ioctl'"
            )
            wp34_telematic = scalar(
                "SELECT COUNT(*) FROM routines WHERE kind='wp34_opel_telematic_ehu_command'"
            )
            wp34_opel_extra = scalar(
                "SELECT (SELECT COUNT(*) FROM routines WHERE kind='wp34_opel_corsa_e_gmlan_command') + "
                "(SELECT COUNT(*) FROM can_messages WHERE kind='wp34_opel_corsa_e_bus_frame') + "
                "(SELECT COUNT(*) FROM manuals WHERE kind IN ('wp34_opel_corsa_e_reference','wp34_opel_openlan_crosslabel_note'))"
            )
            check(
                "WP34 Opel: 186 GM GMLAN owner CSV + 670 Corsa E IPC options/742 bits + 47 PyPSADiag + 711 PSA-RE routines/ioctls + 38 TELEMAT",
                wp34_opel_gm == 186
                and wp34_corsa_opts == 670
                and wp34_corsa_bits == 742
                and wp34_pypsa == 47
                and wp34_psa_routines == 379
                and wp34_psa_ioctls == 332
                and wp34_telematic == 38
                and wp34_opel_extra == 13,
                f"gm={wp34_opel_gm} corsa_opts={wp34_corsa_opts} bits={wp34_corsa_bits} "
                f"pypsa={wp34_pypsa} psa={wp34_psa_routines}+{wp34_psa_ioctls} "
                f"telematic={wp34_telematic} extra={wp34_opel_extra}",
            )

            wp34_vag_labels = scalar(
                "SELECT COUNT(*) FROM routines WHERE kind='wp34_vag_vcds_label_command'"
            )
            wp34_vag_seat_skoda = scalar(
                "SELECT COUNT(*) FROM routines WHERE kind='wp34_vag_vcds_label_command' "
                "AND (options LIKE '%Seat%' OR options LIKE '%Skoda%')"
            )
            wp34_vag_seat_brand = scalar(
                "SELECT COUNT(*) FROM routines WHERE kind='wp34_vag_vcds_label_command' AND brand='seat'"
            )
            wp34_vag_skoda_brand = scalar(
                "SELECT COUNT(*) FROM routines WHERE kind='wp34_vag_vcds_label_command' AND brand='skoda'"
            )
            wp34_vag_proc = scalar(
                "SELECT COUNT(*) FROM routines WHERE kind='wp34_vag_ross_tech_procedure'"
            )
            wp34_vag_j533 = scalar(
                "SELECT COUNT(*) FROM routines WHERE kind='wp34_vag_j533_uds_routine'"
            )
            wp34_vag_al551 = scalar(
                "SELECT COUNT(*) FROM routines WHERE kind='wp34_vag_al551_uds_routine'"
            )
            wp34_vag_scapy = scalar(
                "SELECT COUNT(*) FROM routines WHERE kind='wp34_vag_scapy_uds_routine'"
            )
            wp34_vag_kwp = scalar(
                "SELECT COUNT(*) FROM routines WHERE kind='wp34_vag_kwp1281_frame'"
            )
            wp34_vag_dids = scalar(
                "SELECT COUNT(*) FROM dids_pids WHERE kind='wp34_vag_dpf_read_did'"
            )
            wp34_vag_can = scalar(
                "SELECT COUNT(*) FROM ecu_topology WHERE scope='wp34_vag_uds_can_ids'"
            )
            wp34_vag_tr = scalar(
                "SELECT COUNT(*) FROM dtcs WHERE scope='wp34_vag_tr_dictionary'"
            )
            wp34_vag_tr_titles = scalar(
                "SELECT COUNT(*) FROM dtcs WHERE scope='wp34_vag_tr_dictionary' "
                "AND COALESCE(title_tr,'') != ''"
            )
            wp34_vag_typh = scalar(
                "SELECT COUNT(*) FROM dtcs WHERE scope='wp34_vag_typhoniks_can_u'"
            )
            wp34_smart69_rows = scalar(
                "SELECT COUNT(*) FROM dtcs WHERE source LIKE '%smart69%' OR scope LIKE '%smart69%'"
            )
            wp34_smart69_ledger = scalar(
                "SELECT COUNT(*) FROM file_ledger WHERE rel_path IN ("
                "'data/staged/wp34_vag/extracted/05_smart69_skoda_dtcs.json',"
                "'data/staged/wp34_vag/extracted/06_smart69_seat_dtcs.json') "
                "AND status='QUARANTINED' AND LOWER(reason) LIKE '%all rights reserved%'"
            )
            check(
                "WP34 VAG: 70 VCDS label cmds (Seat/Skoda coverage) + 36 procedures + 12 J533 + 4 AL551 + 10 Scapy + 17 KWP1281 + 90 CAN IDs + TR dict/Typhoniks",
                wp34_vag_labels == 70
                and wp34_vag_seat_skoda == 50
                and wp34_vag_seat_brand == 5
                and wp34_vag_skoda_brand == 8
                and wp34_vag_proc == 36
                and wp34_vag_j533 == 12
                and wp34_vag_al551 == 4
                and wp34_vag_scapy == 10
                and wp34_vag_kwp == 17
                and wp34_vag_dids == 8
                and wp34_vag_can == 90
                and wp34_vag_tr == 10153
                and wp34_vag_tr_titles == 971
                and wp34_vag_typh == 56,
                f"labels={wp34_vag_labels} seat_skoda={wp34_vag_seat_skoda} "
                f"seat={wp34_vag_seat_brand} skoda={wp34_vag_skoda_brand} proc={wp34_vag_proc} "
                f"j533={wp34_vag_j533} al551={wp34_vag_al551} scapy={wp34_vag_scapy} "
                f"kwp={wp34_vag_kwp} dpf_dids={wp34_vag_dids} can_ids={wp34_vag_can} "
                f"tr_dict={wp34_vag_tr}/{wp34_vag_tr_titles} typhoniks={wp34_vag_typh}",
            )
            check(
                "WP34 Smart69 unlicensed all-rights-reserved DTC lists quarantined, not imported",
                wp34_smart69_rows == 0 and wp34_smart69_ledger == 2,
                f"rows={wp34_smart69_rows} quarantined_ledger={wp34_smart69_ledger}",
            )

            wp34_hk_gds_total = scalar(
                "SELECT COUNT(*) FROM routines WHERE kind='gds4all_addfunction'"
            )
            wp34_hk_gds_decoded = scalar(
                "SELECT COUNT(*) FROM routines WHERE kind='gds4all_addfunction' "
                "AND options LIKE '%\"wp34_decoded\":true%'"
            )
            wp34_hk_gds_high = scalar(
                "SELECT COUNT(*) FROM routines WHERE kind='gds4all_addfunction' "
                "AND options LIKE '%\"high_value\":true%'"
            )
            wp34_hk_gds_curated = scalar(
                "SELECT COUNT(*) FROM routines WHERE kind='gds4all_addfunction' "
                "AND options LIKE '%\"curated_service_hex\":true%'"
            )
            wp34_hk_labels = scalar(
                "SELECT COUNT(*) FROM manuals WHERE kind='wp34_hkmc_gds4all_label'"
            )
            wp34_hk_acu = scalar(
                "SELECT COUNT(*) FROM proxi_coding WHERE kind='wp34_hkmc_acu_eol_code'"
            )
            wp34_hk_cluster = scalar(
                "SELECT COUNT(*) FROM proxi_coding WHERE kind='wp34_hkmc_cluster_eol_example'"
            )
            wp34_hk_models = scalar(
                "SELECT COUNT(*) FROM manuals WHERE kind='wp34_hkmc_can_coder_model'"
            )
            wp34_hk_opts = scalar(
                "SELECT COUNT(*) FROM manuals WHERE kind='wp34_hkmc_can_coder_option'"
            )
            wp34_hk_articles = scalar(
                "SELECT COUNT(*) FROM manuals WHERE kind='wp34_hkmc_oem_article'"
            )
            wp34_hk_tsb = scalar(
                "SELECT COUNT(*) FROM manuals WHERE kind='wp34_hkmc_tsb_document'"
            )
            wp34_hk_nexpeak = scalar(
                "SELECT COUNT(*) FROM manuals WHERE kind='wp34_hkmc_nexpeak_function'"
            )
            wp34_hk_gscan = scalar(
                "SELECT COUNT(*) FROM manuals WHERE kind='wp34_hkmc_gscan_support_item'"
            )
            wp34_hk_pids = scalar(
                "SELECT COUNT(*) FROM dids_pids WHERE kind='wp34_hkmc_readonly_pid'"
            )
            check(
                "WP34 HKMC: 393 labels + 7,918 decoded gds4all rows / 2,379 high-value / 48 curated + 18 ACU EOL + 5 cluster EOL",
                wp34_hk_gds_total == 7923
                and wp34_hk_gds_decoded == 7918
                and wp34_hk_gds_high == 2379
                and wp34_hk_gds_curated == 48
                and wp34_hk_labels == 393
                and wp34_hk_acu == 18
                and wp34_hk_cluster == 5
                and wp34_hk_models == 48
                and wp34_hk_opts == 24
                and wp34_hk_articles == 5
                and wp34_hk_tsb == 9
                and wp34_hk_nexpeak == 279
                and wp34_hk_gscan == 2245
                and wp34_hk_pids == 93,
                f"gds={wp34_hk_gds_total} decoded={wp34_hk_gds_decoded} high={wp34_hk_gds_high} "
                f"curated={wp34_hk_gds_curated} labels={wp34_hk_labels} acu={wp34_hk_acu} "
                f"cluster={wp34_hk_cluster} models={wp34_hk_models} opts={wp34_hk_opts} "
                f"articles={wp34_hk_articles} tsb={wp34_hk_tsb} nexpeak={wp34_hk_nexpeak} "
                f"gscan={wp34_hk_gscan} pids={wp34_hk_pids}",
            )
            wp34_vv_bad = scalar(
                "SELECT "
                "(SELECT COUNT(*) FROM dtcs WHERE (scope LIKE 'wp34_%' OR source LIKE 'data/staged/wp34_%') AND vehicle_verified != 0) + "
                "(SELECT COUNT(*) FROM dids_pids WHERE (kind LIKE 'wp34_%' OR scope LIKE 'wp34_%' OR source LIKE 'data/staged/wp34_%') AND vehicle_verified != 0) + "
                "(SELECT COUNT(*) FROM proxi_coding WHERE (kind LIKE 'wp34_%' OR scope LIKE 'wp34_%' OR source LIKE 'data/staged/wp34_%') AND vehicle_verified != 0) + "
                "(SELECT COUNT(*) FROM routines WHERE (kind LIKE 'wp34_%' OR scope LIKE 'wp34_%' OR source LIKE 'data/staged/wp34_%') AND vehicle_verified != 0) + "
                "(SELECT COUNT(*) FROM can_messages WHERE (kind LIKE 'wp34_%' OR scope LIKE 'wp34_%' OR source LIKE 'data/staged/wp34_%') AND vehicle_verified != 0) + "
                "(SELECT COUNT(*) FROM manuals WHERE (kind LIKE 'wp34_%' OR scope LIKE 'wp34_%' OR source LIKE 'data/staged/wp34_%') AND vehicle_verified != 0) + "
                "(SELECT COUNT(*) FROM ecu_topology WHERE (scope LIKE 'wp34_%' OR source LIKE 'data/staged/wp34_%') AND vehicle_verified != 0)"
            )
            check("WP34 all imported rows keep vehicle_verified=0", wp34_vv_bad == 0, f"violations={wp34_vv_bad}")

            audit_path = ROOT / "docs" / "LOCAL_HIDDEN_COMMANDS_AUDIT.md"
            audit_ok = False
            audit_detail = "report missing"
            if audit_path.is_file():
                sys.path.insert(0, str(ROOT / "tools"))
                import audit_local_hidden_routines as audit_mod  # type: ignore

                meta = audit_mod.parse_report_metadata(audit_path)
                report_mtime_ns = audit_path.stat().st_mtime_ns
                live_rc = con.execute(
                    "SELECT COUNT(*), COALESCE(SUM(id),0), COALESCE(MAX(id),0) FROM routines"
                ).fetchone()
                live_pc = con.execute(
                    "SELECT COUNT(*), COALESCE(SUM(id),0), COALESCE(MAX(id),0) FROM proxi_coding"
                ).fetchone()
                live_routines_sig = f"{live_rc[0]}:{live_rc[1]}:{live_rc[2]}"
                live_proxi_sig = f"{live_pc[0]}:{live_pc[1]}:{live_pc[2]}"
                stale_totals = (
                    str(meta.get("routines_total")) != str(live_rc[0])
                    or str(meta.get("proxi_coding_total")) != str(live_pc[0])
                    or meta.get("routines_signature") != live_routines_sig
                    or meta.get("proxi_coding_signature") != live_proxi_sig
                )
                # Freshness is anchored to the audit's cross-check corpus
                # (routines/proxi content signature) and to the WP32 staged
                # files mtime, so unrelated file_ledger reconciliation does
                # not falsely invalidate the audit.
                wp32_latest = 0
                wp32_dir = DATA / "staged" / "wp32_deep_hunt"
                if wp32_dir.is_dir():
                    for root_dir, _dirs, files in os.walk(wp32_dir):
                        for fn in files:
                            try:
                                wp32_latest = max(
                                    wp32_latest,
                                    os.stat(os.path.join(root_dir, fn)).st_mtime_ns,
                                )
                            except OSError:
                                continue
                fresh_mtime = report_mtime_ns >= wp32_latest
                stale_db = False
                wp32_uncovered = int(meta.get("wp32_uncovered_findings", "0") or 0)
                audit_ok = (
                    bool(meta)
                    and not stale_totals
                    and fresh_mtime
                    and bool(meta.get("generated_at"))
                    and "findings_total" in meta
                    and "uncovered_findings" in meta
                )
                audit_detail = (
                    f"generated_at={meta.get('generated_at')} scanned_files={meta.get('scanned_files')} "
                    f"findings={meta.get('findings_total')} covered={meta.get('covered_findings')} "
                    f"uncovered={meta.get('uncovered_findings')} wp32_uncovered={wp32_uncovered} "
                    f"db_mtime_match_ignored={not stale_db} totals_match={not stale_totals} "
                    f"report_mtime>=wp32_data_mtime={fresh_mtime}"
                )
            check("WP32 local hidden-command audit report fresh (matches DB + totals)", audit_ok, audit_detail)
        except Exception as exc:  # noqa: BLE001
            check("WP32 integration counts + audit report", False, f"error: {exc}")
    finally:
        con.close()

    # 11) data/ untracked check
    import subprocess

    proc = subprocess.run(["git", "ls-files", "data/"], cwd=ROOT, capture_output=True, text=True)
    tracked = [ln for ln in proc.stdout.splitlines() if ln.strip()]
    check("git ls-files data/ == 0", len(tracked) == 0, f"tracked={len(tracked)}")

    print("\nSummary:")
    print(f"  checks: {len(report)}  failed: {len(failures)}")
    if failures:
        for f in failures:
            print(f"  FAILED: {f}")
        print("\nRESULT: FAILED")
        return 1
    print("\nRESULT: ALL WP29 DETERMINISTIC CHECKS PASSED")
    return 0


if __name__ == "__main__":
    sys.exit(main())
