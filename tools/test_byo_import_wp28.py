#!/usr/bin/env python3
"""WP28 Track 4 regression tests for tools/byo_import.py.

Standard-library only.  Real fixtures are read strictly read-only from the
first available data directory (worktree ``data/``, sibling
``openlaunch-tr/data/`` or ``$OPENLAUNCH_DATA``).  All temporary SQLite/JSON
outputs are written under ``/tmp/opencode`` (or the system temp dir) and
cleaned up; the shared main ``openlaunch_unified.sqlite`` is never touched.

Run with:
    python3 -B tools/test_byo_import_wp28.py
"""

from __future__ import annotations

import importlib.util
import json
import os
import sqlite3
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

sys.dont_write_bytecode = True

ROOT = Path(__file__).resolve().parent.parent
TOOLS = ROOT / "tools"
BYO_PATH = TOOLS / "byo_import.py"
TMP_BASE = "/tmp/opencode" if Path("/tmp/opencode").is_dir() else None

spec = importlib.util.spec_from_file_location("byo_import_wp28", BYO_PATH)
byo = importlib.util.module_from_spec(spec)
assert spec.loader is not None
spec.loader.exec_module(byo)


def _data_dirs() -> list[Path]:
    candidates: list[Path] = []
    env = os.environ.get("OPENLAUNCH_DATA")
    if env:
        candidates.append(Path(env))
    candidates.extend(
        [
            ROOT / "data",
            ROOT.parent / "openlaunch-tr" / "data",
            Path("/home/kemal/Desktop/openlaunch-tr/data"),
        ]
    )
    unique: list[Path] = []
    seen: set[str] = set()
    for c in candidates:
        key = str(c)
        if key not in seen:
            seen.add(key)
            unique.append(c)
    return unique


def fixture_path(rel: str) -> Path | None:
    for base in _data_dirs():
        p = base / rel
        if p.is_file():
            return p
    return None


def make_tmpdir(prefix: str) -> tempfile.TemporaryDirectory:
    return tempfile.TemporaryDirectory(prefix=prefix, dir=TMP_BASE)


def assert_provenance(
    case: unittest.TestCase,
    db_path: Path,
    *,
    require_rows: bool = False,
    require_tables: tuple[str, ...] = (),
) -> dict:
    con = sqlite3.connect(str(db_path))
    try:
        counts = {}
        for table in byo.TABLES:
            count = int(con.execute(f"SELECT COUNT(*) FROM {table}").fetchone()[0])
            counts[table] = count
            if require_rows or table in require_tables:
                case.assertGreater(count, 0, f"expected rows in {table}")
            bad = int(
                con.execute(
                    f"SELECT COUNT(*) FROM {table} WHERE vehicle_verified <> 0 "
                    "OR confidence <> 'imported_unverified' OR source = '' "
                    "OR license <> 'user-supplied-local'"
                ).fetchone()[0]
            )
            case.assertEqual(bad, 0, f"{table} has {bad} provenance-violating rows")
        return counts
    finally:
        con.close()


WP28_MINIMAL_ODX = """<?xml version="1.0" encoding="UTF-8"?>
<ODX MODEL-VERSION="2.2.0" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance">
 <DIAG-LAYER-CONTAINER ID="wp28.dlc">
  <BASE-VARIANTS>
   <BASE-VARIANT ID="wp28.base">
    <SHORT-NAME>WP28_ECU</SHORT-NAME>
    <REQUESTS>
     <REQUEST ID="wp28.rq.read_16">
      <SHORT-NAME>Read_16bit_DID</SHORT-NAME>
      <PARAMS>
       <PARAM xsi:type="CODED-CONST"><SHORT-NAME>SID</SHORT-NAME><BYTE-POSITION>0</BYTE-POSITION><CODED-VALUE>34</CODED-VALUE><DIAG-CODED-TYPE><BIT-LENGTH>8</BIT-LENGTH></DIAG-CODED-TYPE></PARAM>
       <PARAM xsi:type="CODED-CONST"><SHORT-NAME>DID</SHORT-NAME><BYTE-POSITION>1</BYTE-POSITION><CODED-VALUE>61836</CODED-VALUE><DIAG-CODED-TYPE><BIT-LENGTH>16</BIT-LENGTH></DIAG-CODED-TYPE></PARAM>
      </PARAMS>
     </REQUEST>
     <REQUEST ID="wp28.rq.read_coding">
      <SHORT-NAME>Read_Long_Coding</SHORT-NAME>
      <PARAMS>
       <PARAM xsi:type="CODED-CONST"><SHORT-NAME>SID</SHORT-NAME><BYTE-POSITION>0</BYTE-POSITION><CODED-VALUE>34</CODED-VALUE><DIAG-CODED-TYPE><BIT-LENGTH>8</BIT-LENGTH></DIAG-CODED-TYPE></PARAM>
       <PARAM xsi:type="CODED-CONST"><SHORT-NAME>DID</SHORT-NAME><BYTE-POSITION>1</BYTE-POSITION><CODED-VALUE>1536</CODED-VALUE><DIAG-CODED-TYPE><BIT-LENGTH>16</BIT-LENGTH></DIAG-CODED-TYPE></PARAM>
      </PARAMS>
     </REQUEST>
     <REQUEST ID="wp28.rq.write_coding">
      <SHORT-NAME>Write_Long_Coding</SHORT-NAME>
      <PARAMS>
       <PARAM xsi:type="CODED-CONST"><SHORT-NAME>SID</SHORT-NAME><BYTE-POSITION>0</BYTE-POSITION><CODED-VALUE>46</CODED-VALUE><DIAG-CODED-TYPE><BIT-LENGTH>8</BIT-LENGTH></DIAG-CODED-TYPE></PARAM>
       <PARAM xsi:type="CODED-CONST"><SHORT-NAME>DID</SHORT-NAME><BYTE-POSITION>1</BYTE-POSITION><CODED-VALUE>1536</CODED-VALUE><DIAG-CODED-TYPE><BIT-LENGTH>16</BIT-LENGTH></DIAG-CODED-TYPE></PARAM>
      </PARAMS>
     </REQUEST>
    </REQUESTS>
    <DIAG-SERVICES>
     <DIAG-SERVICE ID="wp28.svc.read16" SEMANTIC="IDENTIFICATION"><SHORT-NAME>Read_16bit_DID</SHORT-NAME><REQUEST-REF ID-REF="wp28.rq.read_16"/></DIAG-SERVICE>
     <DIAG-SERVICE ID="wp28.svc.read_coding" SEMANTIC="VARCODING"><SHORT-NAME>Read_Long_Coding</SHORT-NAME><REQUEST-REF ID-REF="wp28.rq.read_coding"/></DIAG-SERVICE>
     <DIAG-SERVICE ID="wp28.svc.write_coding" SEMANTIC="VARCODING"><SHORT-NAME>Write_Long_Coding</SHORT-NAME><REQUEST-REF ID-REF="wp28.rq.write_coding"/></DIAG-SERVICE>
    </DIAG-SERVICES>
   </BASE-VARIANT>
  </BASE-VARIANTS>
 </DIAG-LAYER-CONTAINER>
</ODX>
"""

WP28_FLASH_ODX = """<?xml version="1.0" encoding="UTF-8"?>
<ODX MODEL-VERSION="2.0.1">
 <FLASH ID="wp28.flash">
  <SHORT-NAME>FL_WP28</SHORT-NAME>
  <LONG-NAME>WP28 Flash Container</LONG-NAME>
  <ECU-MEMS><ECU-MEM ID="wp28.mem"><SHORT-NAME>EMEM</SHORT-NAME><MEM>
   <SESSIONS><SESSION ID="wp28.ses"><SHORT-NAME>SES</SHORT-NAME></SESSION></SESSIONS>
   <DATABLOCKS><DATABLOCK ID="wp28.db"><SHORT-NAME>DB</SHORT-NAME></DATABLOCK></DATABLOCKS>
   <FLASHDATAS><FLASHDATA ID="wp28.fd"><SHORT-NAME>FD</SHORT-NAME><DATA>0102</DATA></FLASHDATA></FLASHDATAS>
  </MEM></ECU-MEM></ECU-MEMS>
 </FLASH>
</ODX>
"""


def _mcd_linear_dop() -> dict:
    return {
        "type": "DOP",
        "coded_base_data_type": "A_UINT32",
        "diag_coded_type": "STANDARD-LENGTH-TYPE",
        "bit_length": 16,
        "bit_mask": None,
        "encoding": "NONE",
        "endianness": "big",
        "physical_base_data_type": "A_UINT32",
        "display_radix": 10,
        "precision": None,
        "units": {"display_name": "km/h", "long_name": "kilometres per hour"},
        "internal_constraint": {
            "lower_limit": {"type": "CLOSED", "value": 0},
            "upper_limit": {"type": "CLOSED", "value": 65535},
            "scale_constraints": [],
        },
        "physical_constraint": None,
        "calculation_type": None,
        "compu_category": "LINEAR",
        "compu_scales": [],
        "compu_default_value": None,
        "compu_scale": {
            "coded_lower_limit": {"type": "CLOSED", "value": 0},
            "coded_upper_limit": {"type": "CLOSED", "value": 65535},
            "physical_lower_limit": {"type": "CLOSED", "value": 0},
            "physical_upper_limit": {"type": "CLOSED", "value": 6553.5},
            "formula": "(0.0 + (x * 0.1)) / 1.0",
        },
    }


def _mcd_text_dop() -> dict:
    return {
        "type": "DOP",
        "coded_base_data_type": "A_UINT32",
        "diag_coded_type": "STANDARD-LENGTH-TYPE",
        "bit_length": 2,
        "bit_mask": "03",
        "encoding": "NONE",
        "endianness": "big",
        "physical_base_data_type": "A_UNICODE2STRING",
        "display_radix": None,
        "precision": None,
        "units": None,
        "internal_constraint": None,
        "physical_constraint": None,
        "calculation_type": None,
        "compu_category": "TEXTTABLE",
        "compu_scales": [
            {
                "lower_limit": 0,
                "upper_limit": 0,
                "long_name": "off",
                "long_name_id": "MAS00001",
                "translated_name": None,
                "coded_lower_limit": None,
                "coded_upper_limit": None,
                "physical_lower_limit": None,
                "physical_upper_limit": None,
                "formula": None,
            },
            {
                "lower_limit": 1,
                "upper_limit": 1,
                "long_name": "on",
                "long_name_id": "MAS00002",
                "translated_name": None,
                "coded_lower_limit": None,
                "coded_upper_limit": None,
                "physical_lower_limit": None,
                "physical_upper_limit": None,
                "formula": None,
            },
        ],
        "compu_default_value": "off",
        "compu_scale": None,
    }


def _mcd_did_def(did: int, name: str, dop: dict) -> dict:
    return {
        "did": did,
        "long_name": name,
        "long_name_id": "IDE00001",
        "translated_name": f"{name} EN",
        "description": f"<p>{name} description</p>",
        "byte_position": None,
        "bit_position": 0,
        "structure": {
            "long_name": f"{name} structure",
            "description": None,
            "byte_size": 2,
            "parameters": [
                {
                    "long_name": "value",
                    "long_name_id": "MAS10001",
                    "translated_name": None,
                    "description": None,
                    "short_name": "Param_Value",
                    "byte_position": 0,
                    "bit_position": 0,
                    "parameter_type": "VALUE",
                    "default_value": None,
                    "constant": None,
                    "sysparam": None,
                    "request_byte_position": None,
                    "byte_length": None,
                    "dop": dop,
                }
            ],
        },
    }


def build_mcd_fixture(root: Path) -> None:
    """Create a synthetic ASAM MCD-JSON tree covering all 8 file categories."""
    (root / "PIDs/VW37X/BV_TestUDS").mkdir(parents=True)
    (root / "Adapts/VW37X/BV_TestUDS").mkdir(parents=True)
    (root / "Coding/VW37X/BV_TestUDS").mkdir(parents=True)
    (root / "BasicSettings/VW37X/BV_TestUDS").mkdir(parents=True)
    (root / "OutputTests/VW37X/BV_TestUDS").mkdir(parents=True)
    (root / "Services/VW37X/BV_TestUDS").mkdir(parents=True)
    (root / "DTCs/VW37X/BV_TestUDS").mkdir(parents=True)
    (root / "Routing/VW37X").mkdir(parents=True)

    (root / "PIDs/VW37X/BV_TestUDS/MWB_BV_TestUDS.json").write_text(
        json.dumps([_mcd_did_def(0x1234, "Vehicle Speed", _mcd_linear_dop())]),
        encoding="utf-8",
    )
    (root / "Adapts/VW37X/BV_TestUDS/ADP_EV_Test.json").write_text(
        json.dumps([_mcd_did_def(0x4F00, "Adaptation Channel", _mcd_text_dop())]),
        encoding="utf-8",
    )
    (root / "Coding/VW37X/BV_TestUDS/VRC_EV_Test.json").write_text(
        json.dumps([_mcd_did_def(0x0600, "VW Coding Value", _mcd_text_dop())]),
        encoding="utf-8",
    )
    (root / "BasicSettings/VW37X/BV_TestUDS/BS_EV_Test.json").write_text(
        json.dumps(
            {
                "ev_short_name": "EV_Test",
                "long_name": "Test EV",
                "routines": [
                    {
                        "name": "Reset of all adaptions",
                        "rid": 0x0366,
                        "long_name": "Reset all adaptations",
                        "request": {
                            "long_name": "request",
                            "description": None,
                            "byte_size": 4,
                            "parameters": [
                                {
                                    "long_name": "Option",
                                    "short_name": "Param_Option",
                                    "byte_position": 0,
                                    "bit_position": 0,
                                    "parameter_type": "CODED-CONST",
                                    "constant": {"data_type": "A_UINT32", "value": 0x400000},
                                    "default_value": None,
                                    "dop": None,
                                }
                            ],
                        },
                        "result": {
                            "long_name": "result",
                            "description": None,
                            "byte_size": 1,
                            "parameters": [],
                        },
                    }
                ],
            }
        ),
        encoding="utf-8",
    )
    (root / "OutputTests/VW37X/BV_TestUDS/OT_EV_Test.json").write_text(
        json.dumps(
            {
                "ev_short_name": "EV_Test",
                "long_name": "Test EV",
                "tests": [
                    {
                        "name": "Actuator for structure-borne sound",
                        "did": 0x1234,
                        "long_name": "Actuator test",
                        "embeds_control_parameter": True,
                        "control_data": {
                            "long_name": "control",
                            "description": None,
                            "byte_size": 2,
                            "parameters": [
                                {
                                    "long_name": "ControlParameter",
                                    "short_name": "Param_Ctrl",
                                    "byte_position": 0,
                                    "bit_position": 0,
                                    "parameter_type": "CODED-CONST",
                                    "constant": {"data_type": "A_UINT32", "value": 3},
                                    "default_value": None,
                                    "dop": None,
                                }
                            ],
                        },
                    }
                ],
            }
        ),
        encoding="utf-8",
    )
    (root / "Services/VW37X/BV_TestUDS/SVC_BV_TestUDS.json").write_text(
        json.dumps(
            {
                "bv_short_name": "BV_TestUDS",
                "services": [
                    {
                        "short_name": "DiagnServi_ClearDiagnInfor",
                        "long_name": "Clear diagnostic information",
                        "long_name_id": "SFT00099",
                        "translated_name": None,
                        "semantic": "FAULTCLEAR",
                        "addressing": "Physical",
                        "source_layer": "BV_TestUDS",
                        "request": None,
                        "pos_response": None,
                        "request_bytes": "14FFFFFF",
                    }
                ],
            }
        ),
        encoding="utf-8",
    )
    (root / "DTCs/VW37X/BV_TestUDS/DTCDOP_VAGUDS_EV_Test.json").write_text(
        json.dumps(
            [
                {
                    "trouble_code": 0x123,
                    "dtc": "P012300",
                    "level": 2,
                    "raw_description": "Throttle/Pedal Pos.Sensor A Circ.\\nHigh Input",
                    "translated_description": "<String>Throttle Position Sensor</String>",
                }
            ]
        ),
        encoding="utf-8",
    )
    (root / "Routing/VW37X/routing.json").write_text(
        json.dumps(
            {
                "platform": "VW37X",
                "addresses": {
                    "BV_TestUDS": {
                        "tx": "0x7E0",
                        "rx": "0x7E8",
                        "protocol": "Uds",
                        "tp20": None,
                        "doip": None,
                        "func_tx": "0x700",
                    }
                },
                "links": {
                    "BV_TestUDS": {
                        "short_name": "LL_TestUDS",
                        "long_name": "Test UDS",
                        "long_name_id": "SFT00001",
                        "translated_name": "Engine Electronics",
                    }
                },
            }
        ),
        encoding="utf-8",
    )


class ByoImportWp28Tests(unittest.TestCase):
    maxDiff = None

    # -- CODED-CONST width bug ------------------------------------------------
    def test_coded_const_multibyte_unit_8_16_24_32(self):
        expand = byo.expand_coded_const_bytes
        self.assertEqual(expand(0xAB, 8), [0xAB])
        self.assertEqual(expand(0xF18C, 16), [0xF1, 0x8C])
        self.assertEqual(expand(0x123456, 24), [0x12, 0x34, 0x56])
        self.assertEqual(expand(0x89ABCDEF, 32), [0x89, 0xAB, 0xCD, 0xEF])
        # Fallback when BIT-LENGTH is absent: minimal big-endian bytes.
        self.assertEqual(expand(0xF18C, None), [0xF1, 0x8C])
        self.assertEqual(expand(0x123456, None), [0x12, 0x34, 0x56])
        self.assertEqual(expand(0x05, None), [0x05])
        # 16-bit value 0x0100 expands to big-endian [0x01, 0x00].
        self.assertEqual(expand(0x0100, 16), [0x01, 0x00])

        rows = byo._parse_odx_xml_text(WP28_MINIMAL_ODX, "wp28.odx-d", "wp28.odx-d")
        dids = {r["identifier"]: r for r in rows["dids_pids"] if r["kind"] == "odx_did"}
        self.assertIn("F18C", dids)
        self.assertEqual(dids["F18C"]["extra"]["request_constants_hex"], "22F18C")
        self.assertIn("0600", dids)

    # -- Real UDS-ExampleEcu-5.2.0.odx-d ground truth -------------------------
    def test_uds_example_odx_d_17_dids_16_routines_and_services(self):
        path = fixture_path(
            "test_tools/uds_emulators/EcuBus-Pro/test/odx/UDS-ExampleEcu-5.2.1/"
            "UDS-ExampleEcu-5.2.0.odx-d"
        )
        if path is None:
            self.skipTest("UDS-ExampleEcu-5.2.0.odx-d fixture not available")
        rows = byo.parse_odx_file(path, "fixture/UDS-ExampleEcu-5.2.0.odx-d")

        odx_dids = [r for r in rows["dids_pids"] if r["kind"] == "odx_did"]
        self.assertEqual(len(odx_dids), 17)
        self.assertEqual(
            {r["identifier"] for r in odx_dids},
            {
                "0100",
                "F18C",
                "F189",
                "00A3",
                "00A0",
                "00A1",
                "00A2",
                "0201",
                "F15A",
                "0108",
                "0107",
                "0001",
                "0002",
                "F200",
                "F201",
                "F2F0",
                "0010",
            },
        )

        writes = [r for r in rows["dids_pids"] if r["kind"] == "odx_write_did"]
        self.assertEqual(len(writes), 8)
        self.assertEqual(
            {r["identifier"] for r in writes},
            {"F18C", "F189", "00A3", "00A0", "00A1", "00A2", "0201", "F15A"},
        )
        for row in writes:
            self.assertEqual(row["header"], "0x2E")
            self.assertTrue(row["extra"]["adaptation"])

        routines = [r for r in rows["routines"] if r["kind"] == "odx_routine"]
        self.assertEqual(len(routines), 16)
        self.assertEqual(len({r["identifier"] for r in routines}), 16)
        self.assertEqual(
            {r["routine_id"] for r in routines},
            {"0x0203", "0x0202", "0xFF00", "0xFF01"},
        )
        for row in routines:
            self.assertEqual(row["extra"]["service_id"], "0x31")
            opts = json.loads(row["options"])
            self.assertIn(opts["subfunction"], (1, 2, 3))
            self.assertIn(opts["subfunction_name"], ("startRoutine", "stopRoutine", "requestRoutineResults"))
        suppress_rows = [
            json.loads(r["options"])
            for r in routines
            if json.loads(r["options"])["suppress_positive_response"]
        ]
        self.assertEqual(len(suppress_rows), 8)
        # Bit 0x80 is masked out of the subfunction value.
        for opts in suppress_rows:
            self.assertIn(opts["raw_subfunction"], (0x81, 0x82))
            self.assertIn(opts["subfunction"], (1, 2))

        io_rows = [r for r in rows["routines"] if r["kind"] == "odx_io_control"]
        self.assertEqual(len(io_rows), 4)
        self.assertEqual({r["routine_id"] for r in io_rows}, {"0x0010"})
        ctrl_opts = [json.loads(r["options"]) for r in io_rows]
        self.assertEqual(
            {o["control_parameter"] for o in ctrl_opts},
            {"0x00", "0x01", "0x02", "0x03"},
        )
        self.assertEqual({o["did"] for o in ctrl_opts}, {"0010"})

        clear_rows = [r for r in rows["routines"] if r["kind"] == "odx_clear_dtc"]
        self.assertEqual(len(clear_rows), 1)
        self.assertEqual(clear_rows[0]["extra"]["semantic"], "FAULTCLEAR")
        self.assertEqual(clear_rows[0]["name"], "FaultMemory_Clear")

        # DOP / COMPU-METHOD / UNIT scaling on read DIDs.
        by_did = {r["identifier"]: r for r in odx_dids}
        self.assertEqual(by_did["0107"]["unit"], "V")
        self.assertEqual(by_did["0107"]["formula"], "(0 + (x * 0.1)) / 1")
        self.assertEqual(by_did["0108"]["unit"], "km")
        self.assertEqual(by_did["0108"]["formula"], "(0 + (x * 1)) / 1")
        self.assertIn("value_table", by_did["0010"]["extra"])
        self.assertEqual(
            {entry["label"] for entry in by_did["0010"]["extra"]["value_table"]},
            {"closed", "open"},
        )
        self.assertIn("value_table", by_did["0201"]["extra"])
        self.assertTrue(
            any(r["unit"] for r in odx_dids),
            "expected at least one odx_did with UNIT scaling",
        )
        self.assertTrue(
            any(r["formula"] for r in odx_dids),
            "expected at least one odx_did with COMPU-METHOD LINEAR formula",
        )

        # End-to-end import into a temp DB: counts + provenance.
        with make_tmpdir("wp28-odx-") as tmp:
            db = Path(tmp) / "wp28.sqlite"
            res = byo.run_import(path, db)
            self.assertTrue(res["ok"], res)
            self.assertEqual(res["files"]["errors"], 0, res)
            self.assertEqual(res["files"]["imported"], 1, res)
            self.assertEqual(res["rows_vehicle_verified_nonzero"], 0, res)
            counts = assert_provenance(
                self,
                db,
                require_tables=("dids_pids", "dtcs", "ecus", "routines"),
            )
            self.assertGreaterEqual(counts["dids_pids"], 17 + 8)
            self.assertGreaterEqual(counts["routines"], 16 + 4 + 1)
            con = sqlite3.connect(str(db))
            try:
                self.assertEqual(
                    con.execute("SELECT COUNT(*) FROM dids_pids WHERE kind='odx_did'").fetchone()[0],
                    17,
                )
                self.assertEqual(
                    con.execute("SELECT COUNT(*) FROM dids_pids WHERE kind='odx_write_did'").fetchone()[0],
                    8,
                )
                self.assertEqual(
                    con.execute("SELECT COUNT(*) FROM routines WHERE kind='odx_routine'").fetchone()[0],
                    16,
                )
                self.assertEqual(
                    con.execute("SELECT COUNT(*) FROM routines WHERE kind='odx_io_control'").fetchone()[0],
                    4,
                )
                self.assertEqual(
                    con.execute("SELECT COUNT(*) FROM routines WHERE kind='odx_clear_dtc'").fetchone()[0],
                    1,
                )
                self.assertEqual(
                    con.execute(
                        "SELECT COUNT(*) FROM dids_pids WHERE identifier='0107' "
                        "AND unit='V' AND formula IS NOT NULL"
                    ).fetchone()[0],
                    1,
                )
            finally:
                con.close()

    # -- ODX-V vehicle info ---------------------------------------------------
    def test_odx_v_logical_links(self):
        path = fixture_path("vag/odx/VI_VW36X_001001.odx")
        if path is None:
            self.skipTest("VI_VW36X_001001.odx fixture not available")
        rows = byo.parse_odx_file(path, "fixture/VI_VW36X_001001.odx")
        links = [r for r in rows["ecus"] if r["kind"] == "odx_logical_link"]
        self.assertEqual(len(links), 4)
        self.assertEqual(
            {r["identifier"] for r in links},
            {
                "LL_AllOBDSyste",
                "LL_AllUDSSyste",
                "LL_TelepUDS",
                "LL_AllEmissRelatUDSSyste",
            },
        )
        by_name = {r["identifier"]: r for r in links}
        self.assertEqual(by_name["LL_AllOBDSyste"]["tx_id"], "0x700")
        self.assertEqual(by_name["LL_AllEmissRelatUDSSyste"]["tx_id"], "0x703")
        self.assertIsNone(by_name["LL_AllUDSSyste"]["tx_id"])
        self.assertEqual(by_name["LL_AllOBDSyste"]["protocol"], "PR_OBDOnCAN")
        self.assertEqual(by_name["LL_AllOBDSyste"]["extra"]["functional_req_id"], 1792)
        pins = by_name["LL_AllOBDSyste"]["extra"]["physical_link"]["pins"]
        self.assertEqual({p["pin_number"] for p in pins}, {"6", "14"})
        self.assertEqual(by_name["LL_AllOBDSyste"]["extra"]["address_mode"], "Functional")

        with make_tmpdir("wp28-vi-") as tmp:
            db = Path(tmp) / "wp28.sqlite"
            res = byo.run_import(path, db)
            self.assertTrue(res["ok"], res)
            self.assertEqual(res["files"]["errors"], 0, res)
            counts = assert_provenance(self, db, require_tables=("ecus",))
            self.assertEqual(counts["ecus"], 4)
            self.assertEqual(counts["dids_pids"], 0)
            self.assertEqual(res["rows_vehicle_verified_nonzero"], 0)

    # -- OpenSOVD protocol / comparam fixtures --------------------------------
    def test_opensovd_protocol_and_comparam_fixtures(self):
        base_rel = "vag/wp28_odx_hunt/opensovd-cda-odx/odx/base"
        base = None
        for data_dir in _data_dirs():
            cand = data_dir / base_rel
            if cand.is_dir():
                base = cand
                break
        if base is None:
            self.skipTest("opensovd-cda-odx fixtures not available")
        expected = {
            "DMC_DoIP.odx-d": "odx-d",
            "KWP2000_KLine.odx-d": "odx-d",
            "UDS_Ethernet_DoIP.odx-d": "odx-d",
            "UDS_Ethernet_DoIP_DOBT.odx-d": "odx-d",
            "ISO_14229_5_on_ISO_13400_2.odx-c": "odx-c",
            "ISO_14230_3_on_ISO_14230_2.odx-c": "odx-c",
            "ISO_13400_2.odx-cs": "odx-cs",
            "ISO_14229_5.odx-cs": "odx-cs",
            "ISO_14230_2.odx-cs": "odx-cs",
        }
        for name, kind in expected.items():
            path = base / name
            self.assertTrue(path.is_file(), f"missing fixture {name}")
            rows = byo.parse_odx_file(path, f"fixture/{name}")
            self.assertGreater(
                sum(len(v) for v in rows.values()), 0, f"{name} produced 0 rows"
            )
            if kind == "odx-d":
                self.assertTrue(
                    any(r["kind"] == "odx_protocol" for r in rows["ecus"]),
                    f"{name} did not emit odx_protocol",
                )
            elif kind == "odx-c":
                self.assertTrue(
                    any(r["kind"] == "odx_comparam_spec" for r in rows["ecus"]),
                    f"{name} did not emit odx_comparam_spec",
                )
            else:
                self.assertTrue(
                    any(r["kind"] == "odx_comparam_subset" for r in rows["ecus"]),
                    f"{name} did not emit odx_comparam_subset",
                )
                self.assertTrue(
                    any(r["kind"] == "odx_comparam" for r in rows["dids_pids"]),
                    f"{name} did not emit odx_comparam rows",
                )
        # Specific metadata checks.
        uds_proto = byo.parse_odx_file(
            base / "UDS_Ethernet_DoIP.odx-d", "fixture/UDS_Ethernet_DoIP.odx-d"
        )
        proto_row = next(r for r in uds_proto["ecus"] if r["kind"] == "odx_protocol")
        self.assertEqual(proto_row["identifier"], "UDS_Ethernet_DoIP")
        self.assertEqual(proto_row["extra"]["prot_stack"], "ISO_14229_5_on_ISO_13400_2")
        cs_rows = byo.parse_odx_file(
            base / "ISO_14229_5.odx-cs", "fixture/ISO_14229_5.odx-cs"
        )
        comp = {
            r["identifier"]: r
            for r in cs_rows["dids_pids"]
            if r["kind"] == "odx_comparam"
        }
        self.assertIn("CP_P2Star", comp)
        self.assertEqual(comp["CP_P2Star"]["unit"], "µS")
        self.assertEqual(comp["CP_P2Star"]["extra"]["dop_ref"], "IDENTICAL_A_UINT32_MicroSeconds")
        self.assertEqual(
            {e["label"] for e in comp["CP_RC21Handling"]["extra"]["value_table"]},
            {"Disabled", "Continue until RC21 timeout", "Continue unlimited"},
        )

        with make_tmpdir("wp28-opensovd-") as tmp:
            db = Path(tmp) / "wp28.sqlite"
            res = byo.run_import(base, db)
            self.assertTrue(res["ok"], res)
            self.assertEqual(res["files"]["total"], 9)
            self.assertEqual(res["files"]["imported"], 9)
            self.assertEqual(res["files"]["errors"], 0, res)
            self.assertEqual(res["files"]["skipped"], 0)
            self.assertEqual(res["rows_vehicle_verified_nonzero"], 0)
            assert_provenance(self, db, require_tables=("dids_pids", "ecus"))

    # -- PDX still works ------------------------------------------------------
    def test_pdx_still_works_no_regression(self):
        path = fixture_path(
            "test_tools/uds_emulators/EcuBus-Pro/test/odx/UDS-ExampleEcu-5.2.1.pdx"
        )
        if path is None:
            self.skipTest("UDS-ExampleEcu-5.2.1.pdx fixture not available")
        rows = byo.parse_pdx_file(path, "fixture/UDS-ExampleEcu-5.2.1.pdx")
        self.assertEqual(len([r for r in rows["dids_pids"] if r["kind"] == "odx_did"]), 17)
        self.assertEqual(len([r for r in rows["dids_pids"] if r["kind"] == "odx_write_did"]), 8)
        self.assertEqual(len([r for r in rows["routines"] if r["kind"] == "odx_routine"]), 16)
        self.assertEqual(len([r for r in rows["routines"] if r["kind"] == "odx_io_control"]), 4)
        self.assertEqual(len([r for r in rows["routines"] if r["kind"] == "odx_clear_dtc"]), 1)
        self.assertEqual(len(rows["dtcs"]), 6)
        self.assertGreaterEqual(len([r for r in rows["ecus"] if r["kind"] == "odx_ecu"]), 2)

        with make_tmpdir("wp28-pdx-") as tmp:
            db = Path(tmp) / "wp28.sqlite"
            res = byo.run_import(path, db)
            self.assertTrue(res["ok"], res)
            self.assertEqual(res["files"]["errors"], 0, res)
            self.assertEqual(res["files"]["imported"], 1, res)
            self.assertEqual(res["rows_vehicle_verified_nonzero"], 0)
            con = sqlite3.connect(str(db))
            try:
                self.assertEqual(
                    con.execute("SELECT COUNT(*) FROM dids_pids WHERE kind='odx_did'").fetchone()[0],
                    17,
                )
                self.assertEqual(
                    con.execute("SELECT COUNT(*) FROM routines WHERE kind='odx_routine'").fetchone()[0],
                    16,
                )
                self.assertGreaterEqual(
                    con.execute("SELECT COUNT(*) FROM ecus WHERE kind='odx_ecu'").fetchone()[0],
                    2,
                )
            finally:
                con.close()
            assert_provenance(self, db, require_tables=("dids_pids", "dtcs", "ecus", "routines"))

    # -- ODX-F flash container ------------------------------------------------
    def test_odx_f_flash_container_quarantined_cleanly(self):
        fixtures: list[Path] = []
        with make_tmpdir("wp28-flash-") as tmp:
            synthetic = Path(tmp) / "wp28_flash.odx"
            synthetic.write_text(WP28_FLASH_ODX, encoding="utf-8")
            fixtures.append(synthetic)
            for rel in (
                "vag/mcd-diag-rs/crates/mcd-flash/tests/fixtures/legacy.odx",
                "vag/mcd-diag-rs/crates/mcd-flash/tests/fixtures/modern.odx",
                "vag/wp28_odx_hunt/mcd-diag-rs-full/crates/mcd-flash/tests/fixtures/legacy.odx",
            ):
                found = fixture_path(rel)
                if found is not None:
                    fixtures.append(found)
            with self.assertRaises(byo.ByoQuarantine) as cm:
                byo.parse_odx_file(fixtures[0], "fixture/wp28_flash.odx")
            self.assertIn("odx_f_flash_container_no_diag_services", str(cm.exception))
            for path in fixtures:
                db = Path(tmp) / f"{path.stem}.sqlite"
                res = byo.run_import(path, db)
                self.assertTrue(res["ok"], res)
                self.assertEqual(res["files"]["errors"], 0, res)
                self.assertEqual(res["files"]["imported"], 0, res)
                self.assertEqual(res["files"]["skipped"], 1, res)
                self.assertIn(
                    "odx_f_flash_container_no_diag_services",
                    res["skipped"][0]["reason"],
                )
                self.assertEqual(res["rows_vehicle_verified_nonzero"], 0)
                self.assertEqual(sum(res["db_counts"].values()), 0)

    # -- VAG long coding 0x0600 -----------------------------------------------
    def test_long_coding_0600_read_write_to_proxi_coding(self):
        with make_tmpdir("wp28-coding-") as tmp:
            odx = Path(tmp) / "wp28_coding.odx-d"
            odx.write_text(WP28_MINIMAL_ODX, encoding="utf-8")
            db = Path(tmp) / "wp28.sqlite"
            res = byo.run_import(odx, db)
            self.assertTrue(res["ok"], res)
            self.assertEqual(res["files"]["errors"], 0, res)
            self.assertGreaterEqual(res["inserted_rows"]["proxi_coding"], 1)
            assert_provenance(self, db, require_tables=("dids_pids", "proxi_coding"))
            con = sqlite3.connect(str(db))
            try:
                proxi = con.execute(
                    "SELECT kind, identifier, feature, values_json FROM proxi_coding "
                    "WHERE kind='odx_long_coding' AND identifier='0600'"
                ).fetchone()
                self.assertIsNotNone(proxi)
                values = json.loads(proxi[3])
                self.assertEqual(set(values["directions"]), {"read", "write"})
                self.assertEqual(
                    con.execute(
                        "SELECT COUNT(*) FROM dids_pids WHERE kind='odx_write_did' AND identifier='0600'"
                    ).fetchone()[0],
                    1,
                )
                self.assertEqual(
                    con.execute(
                        "SELECT COUNT(*) FROM dids_pids WHERE kind='odx_did' AND identifier='0600'"
                    ).fetchone()[0],
                    1,
                )
            finally:
                con.close()

    # -- ASAM MCD-JSON bridge -------------------------------------------------
    def test_mcd_json_bridge_all_8_categories_and_cli(self):
        with make_tmpdir("wp28-mcd-") as tmp:
            mcd_dir = Path(tmp) / "mcd"
            build_mcd_fixture(mcd_dir)
            db = Path(tmp) / "wp28.sqlite"
            res = byo.run_import(mcd_dir, db, import_format="mcd-json")
            self.assertTrue(res["ok"], res)
            self.assertEqual(res["format_mode"], "mcd-json")
            self.assertEqual(res["files"]["total"], 8)
            self.assertEqual(res["files"]["imported"], 8)
            self.assertEqual(res["files"]["skipped"], 0)
            self.assertEqual(res["files"]["errors"], 0, res)
            for table in byo.TABLES:
                self.assertGreater(res["inserted_rows"][table], 0, res)
            self.assertEqual(res["rows_vehicle_verified_nonzero"], 0)
            assert_provenance(self, db, require_rows=True)

            con = sqlite3.connect(str(db))
            try:
                mwb = con.execute(
                    "SELECT kind, identifier, name, unit, formula, min_value, max_value "
                    "FROM dids_pids WHERE kind='mcd_did'"
                ).fetchone()
                self.assertEqual(mwb[0], "mcd_did")
                self.assertEqual(mwb[1], "1234")
                self.assertEqual(mwb[2], "Vehicle Speed EN")
                self.assertEqual(mwb[3], "km/h")
                self.assertIn("0.1", mwb[4])
                self.assertEqual(mwb[5], "0")
                self.assertEqual(mwb[6], "65535")

                adp = con.execute(
                    "SELECT identifier, header, extra FROM dids_pids WHERE kind='mcd_adaptation'"
                ).fetchone()
                self.assertEqual(adp[0], "4F00")
                self.assertEqual(adp[1], "0x22/0x2E")
                adp_extra = json.loads(adp[2])
                self.assertEqual(adp_extra["category"], "ADP")
                self.assertEqual(
                    {e["label"] for e in adp_extra["value_table"]}, {"off", "on"}
                )

                vrc = con.execute(
                    "SELECT kind, identifier, feature, values_json, extra FROM proxi_coding "
                    "WHERE kind='mcd_long_coding'"
                ).fetchone()
                self.assertEqual(vrc[0], "mcd_long_coding")
                self.assertEqual(vrc[1], "0600")
                self.assertEqual(vrc[2], "VW Coding Value EN")
                vrc_values = json.loads(vrc[3])
                self.assertEqual(vrc_values["did"], 1536)
                self.assertEqual(vrc_values["service"], "0x22/0x2E")
                self.assertEqual(len(vrc_values["parameters"]), 1)
                self.assertEqual(vrc_values["parameters"][0]["bit_length"], 2)
                self.assertTrue(json.loads(vrc[4])["long_coding"])

                bs = con.execute(
                    "SELECT kind, identifier, routine_id, options, extra FROM routines "
                    "WHERE kind='mcd_basic_setting'"
                ).fetchone()
                self.assertEqual(bs[0], "mcd_basic_setting")
                self.assertEqual(bs[2], "0x0366")
                bs_opts = json.loads(bs[3])
                self.assertEqual(bs_opts["subfunctions"], ["0x01", "0x02", "0x03"])
                self.assertEqual(
                    bs_opts["request"]["parameters"][0]["constant"]["value"], 0x400000
                )

                ot = con.execute(
                    "SELECT kind, identifier, routine_id, options, extra FROM routines "
                    "WHERE kind='mcd_io_control'"
                ).fetchone()
                self.assertEqual(ot[0], "mcd_io_control")
                self.assertEqual(ot[2], "0x1234")
                ot_opts = json.loads(ot[3])
                self.assertEqual(ot_opts["control_parameter"], "0x03")
                self.assertTrue(ot_opts["embeds_control_parameter"])
                self.assertTrue(json.loads(ot[4])["embeds_control_parameter"])

                clear = con.execute(
                    "SELECT kind, name, options, extra FROM routines WHERE kind='mcd_clear_dtc'"
                ).fetchone()
                self.assertEqual(clear[0], "mcd_clear_dtc")
                self.assertIn("Clear", clear[1])
                clear_opts = json.loads(clear[2])
                self.assertEqual(clear_opts["service_id"], "0x14")
                self.assertEqual(clear_opts["semantic"], "FAULTCLEAR")
                self.assertEqual(clear_opts["request_bytes"], "14FFFFFF")
                self.assertEqual(json.loads(clear[3])["semantic"], "FAULTCLEAR")

                svc = con.execute(
                    "SELECT kind, identifier, header, extra FROM dids_pids WHERE kind='mcd_service'"
                ).fetchone()
                self.assertEqual(svc[1], "DiagnServi_ClearDiagnInfor")
                self.assertEqual(svc[2], "0x14")
                self.assertEqual(json.loads(svc[3])["semantic"], "FAULTCLEAR")

                dtc = con.execute(
                    "SELECT code, description, extra FROM dtcs WHERE code='P012300'"
                ).fetchone()
                self.assertIsNotNone(dtc)
                self.assertIn("Throttle Position Sensor", dtc[1])
                self.assertEqual(json.loads(dtc[2])["trouble_code"], 0x123)

                bv = con.execute(
                    "SELECT kind, identifier, name, tx_id, rx_id, protocol, keys, extra "
                    "FROM ecus WHERE kind='mcd_base_variant'"
                ).fetchone()
                self.assertEqual(bv[1], "BV_TestUDS")
                self.assertEqual(bv[2], "Engine Electronics")
                self.assertEqual(bv[3], "0x7E0")
                self.assertEqual(bv[4], "0x7E8")
                self.assertEqual(bv[5], "UDS")
                keys = json.loads(bv[6])
                self.assertEqual(keys["func_tx"], "0x700")
                self.assertEqual(keys["logical_link"]["long_name_id"], "SFT00001")
                self.assertEqual(json.loads(bv[7])["platform"], "VW37X")

                link = con.execute(
                    "SELECT identifier, name, extra FROM ecus WHERE kind='mcd_logical_link'"
                ).fetchone()
                self.assertIsNotNone(link)
                self.assertEqual(link[1], "Engine Electronics")
                self.assertEqual(json.loads(link[2])["logical_link"]["long_name_id"], "SFT00001")
            finally:
                con.close()

            # CLI compatibility: --format mcd-json and `mcd-extract <dir>` subcommand.
            for idx, extra_args in enumerate(
                (["--format", "mcd-json"], [])
            ):
                cli_db = Path(tmp) / f"cli_{idx}.sqlite"
                argv = (
                    [sys.executable, "-B", str(BYO_PATH), str(mcd_dir), *extra_args, "--db", str(cli_db)]
                    if extra_args
                    else [
                        sys.executable,
                        "-B",
                        str(BYO_PATH),
                        "mcd-extract",
                        str(mcd_dir),
                        "--db",
                        str(cli_db),
                    ]
                )
                proc = subprocess.run(
                    argv, capture_output=True, text=True, timeout=120, check=False
                )
                self.assertEqual(proc.returncode, 0, proc.stderr or proc.stdout)
                payload = json.loads(proc.stdout)
                self.assertTrue(payload["ok"], payload)
                self.assertEqual(payload["format_mode"], "mcd-json")
                self.assertEqual(payload["files"]["imported"], 8)
                for table in byo.TABLES:
                    self.assertGreater(payload["inserted_rows"][table], 0, payload)
                self.assertEqual(payload["rows_vehicle_verified_nonzero"], 0)
                assert_provenance(self, cli_db, require_rows=True)

    # -- Existing selftest stays green ---------------------------------------
    def test_selftest_still_passes(self):
        ddb = fixture_path("toyota/ddb2cat/ddb2cat.py")
        if ddb is None:
            self.skipTest("ddb2cat.py fixture not available (worktree data/ absent)")
        old = byo.DDB2CAT_PARSER
        try:
            byo.DDB2CAT_PARSER = ddb
            result = byo.selftest()
        finally:
            byo.DDB2CAT_PARSER = old
        self.assertTrue(result["ok"], result)
        self.assertTrue(result["vehicle_verified"] is False)
        self.assertEqual(result["details"]["first"]["files"]["total"], 5)
        self.assertEqual(result["details"]["first"]["files"]["errors"], 0)
        self.assertTrue(result["details"]["shared_db_untouched"])

    # -- CI clean-checkout regression: local data/ parser is optional ---------
    def test_selftest_passes_without_local_ddb2cat_parser(self):
        original = byo._ddb2cat_path
        try:
            byo._ddb2cat_path = lambda: None
            result = byo.selftest()
        finally:
            byo._ddb2cat_path = original
        self.assertTrue(result["ok"], result)
        parser = result["details"]["ddb2cat_parser"]
        self.assertFalse(parser["exists"])
        self.assertTrue(parser["optional"])
        self.assertIn("not present", parser["note"])


if __name__ == "__main__":
    unittest.main(verbosity=2)
