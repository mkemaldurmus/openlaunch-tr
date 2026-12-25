//! WP11 conformance vectors and parser boundary regressions.
//!
//! Everything in this module is deterministic, offline, std-only and reads
//! no runtime files: vectors are transcribed from the local sources under
//! `data/` with exact paths/line ranges documented at each test.
//!
//! Sources covered:
//!
//! * Zephyr ISO-TP conformance — all 18 `ZTEST(isotp_conformance, ...)`
//!   cases from
//!   `data/test_tools/conformance/zephyr-isotp-conformance/tests/subsys/canbus/isotp/conformance/src/main.c`
//!   with the shared payload from `src/random_data.h` and the TX_DL 32/64
//!   configurations from `tests.yaml`. All 18 cases are active: the two
//!   timeout cases (`test_send_timeouts`, `test_receive_timeouts`) run against
//!   `isotp::TimedSender` / `isotp::TimedReassembler` with a clock-injected
//!   millisecond timeline instead of sleeping. Other cases verify every
//!   protocol frame/byte vector our API exposes and document the Zephyr-side
//!   features isotp.rs does not implement (CAN-FD DLC padding, RX_DL
//!   validation, extended/fixed CAN-ID filtering, RX-buffer overflow FC).
//! * `UnlockECU` — `HyundaiSIMKTests.cs` (6 vectors, params `K=9360` from
//!   `db.json` `SIMK4x` level 1) run through `seedkey::unlock`.
//!   `IC204Tests.cs` (16 vectors across 2049022600/2049022903/2049028902/
//!   2129026108, levels 1/3/9/13) run through the ported `seedkey::ic204`
//!   provider with each SW/level's `Salt` from `db.json`.
//! * VAG SA2 — `vag-sa2-seed-key/tests/test_sa2_seed_key.py` (2 vectors) and
//!   `vag-sa2go/sa2_test.go` (`TestSA2_Execute` 3 + `ExecuteByteSeed` 1; 4
//!   unique tapes/seeds total) against `sa2::execute` and
//!   `seedkey::unlock("vw-sa2", ...)`.
//! * `vag-kw1281test/Tests/` — `SensorValueTests.cs` (all formula rows:
//!   34, 58, 67..=70, 78, 81, 83, 99, 116, 127, 171 + unknown fallback);
//!   `Lvl41AuthTests.cs` (40 golden rows + determinism) against
//!   `seedkey::edc15_lvl41_key`/`unlock("edc15-lvl41")`;
//!   `Kwp2000AddressingTests.cs` (4 `Candidates` rows) against
//!   `kwp::kwp2000_header_candidates`; `Kwp2000StaleBytesTests.cs` wire vector
//!   (`81 28 F1 3E D8` / `81 F1 28 7E 18`) against `KwpClient` + `KwpLink`;
//!   `Edc15ChecksumTests.cs` (12 tests: classic V4.1 header/body checks,
//!   correction words, refusal/audit, standalone high half, shared-tail chain,
//!   C166 decoder idioms) against `kwp::edc15`. Cluster/VDO/Marelli key-finder,
//!   DumpMixedContent/FindAndParsePartNumber and the late-PD driver variant
//!   remain documented unported pieces.
//! * `python-udsoncan` — focused service vectors from
//!   `test/client/test_routine_control.py`, `test_security_access.py`,
//!   `test_read_data_by_identifier.py`, `test_read_dtc_information.py` and
//!   `udsoncan/services/SecurityAccess.py` (0x31 request/response/NRC,
//!   0x27 seed/key/suppress-bit/truncated/already-unlocked, 0x22 multi-DID /
//!   incomplete / unknown DID, 0x19 DTC formats) through `UdsClient`.
//! * `python-can-isotp` — CAN-FD boundary vectors from
//!   `test/test_transport_layer_logic.py` and `isotp/protocol.py` (SF escape
//!   forms at 12/16/32/64 bytes, 4095/4096-byte FF boundaries, FF/FC and
//!   padding/reassembly vectors, wftmax/WAIT counting and timeout recovery);
//!   unsupported transport-layer features (RX_DL validation, full FC
//!   generation) are documented explicitly in the assertions.
//! * Parser boundary/malformed regression corpus for `xml`, `json`, `dbc`,
//!   `lbl`, `odx` and `ddt4all_ecu` (truncation prefixes, malformed
//!   markup/escapes, BOM handling, deep nesting, oversized fields and
//!   invalid UTF-8 rejected before entering the `&str` APIs), all asserting
//!   `Err(Error::Protocol)` with no panic.

#[cfg(test)]
mod tests {
    use crate::ddt4all_ecu::EcuDatabase;
    use crate::isotp::{
        decode_flow_control, decode_single_frame, encode_flow_control, encode_frames,
        encode_frames_fd, encode_single_frame, st_min_ms, FlowControl, Reassembler, SenderState,
        TimedReassembler, TimedSender, DEFAULT_N_BS_MS, DEFAULT_N_CR_MS, MAX_FC_WAIT_FRAMES,
    };
    use crate::kwp::{KwpClient, KwpLink};
    use crate::transport::{Frame, SafetyMode, Transport};
    use crate::json::{self, Json};
    use crate::kwp1281::SensorValue;
    use crate::odx::OdxDatabase;
    use crate::transport::{Error, Result};
    use crate::uds::{DtcCount, UdsClient};
    use crate::{dbc, lbl, sa2, seedkey, xml};

    // -----------------------------------------------------------------
    // Zephyr ISO-TP conformance source payload (src/random_data.h)
    // -----------------------------------------------------------------

    /// `static const uint8_t random_data[]` from Zephyr's conformance suite
    /// (`tests/subsys/canbus/isotp/conformance/src/random_data.h`, 1024 bytes).
    const ZEPHYR_RANDOM_DATA: [u8; 1024] = [
        0xDC, 0x70, 0xFA, 0x96, 0xBB, 0x71, 0x49, 0x06, 0x18, 0x75, 0x84, 0xAF,
        0xE3, 0xD4, 0x60, 0x11, 0xF8, 0xF8, 0xFA, 0xC7, 0x67, 0xAE, 0xA4, 0x36,
        0x08, 0xE5, 0x76, 0xA6, 0x50, 0x98, 0x2E, 0xC1, 0x4F, 0x91, 0x90, 0x92,
        0xBF, 0xFA, 0x5A, 0xCE, 0x6D, 0xEB, 0x2E, 0x5C, 0x77, 0x6B, 0x90, 0xFC,
        0x50, 0xD7, 0x69, 0x04, 0x4B, 0x1D, 0xB3, 0x54, 0x55, 0xBA, 0x0F, 0x75,
        0xF5, 0x3B, 0x0C, 0x76, 0xC8, 0x31, 0x7D, 0x9A, 0xB5, 0xCD, 0x4F, 0x70,
        0x47, 0xA0, 0xE3, 0xE5, 0x68, 0x59, 0xFB, 0x1E, 0x20, 0x4A, 0x9C, 0x90,
        0xB6, 0xE7, 0x45, 0x83, 0x8D, 0x71, 0xD7, 0x27, 0xAC, 0xEF, 0xA3, 0xB9,
        0x39, 0xDA, 0x30, 0xAC, 0xC3, 0x3A, 0x1C, 0x7C, 0x29, 0x2F, 0xC6, 0xA0,
        0xBC, 0xE1, 0x1D, 0xAB, 0x0F, 0x16, 0x30, 0xA4, 0x3C, 0x5D, 0x10, 0x45,
        0x38, 0xC0, 0x82, 0x21, 0xAD, 0x4C, 0xB3, 0x27, 0xA8, 0xE8, 0x86, 0xA3,
        0x2A, 0xA1, 0xFB, 0x06, 0xAB, 0xA8, 0x95, 0xAB, 0xCF, 0x3B, 0x9F, 0x4E,
        0xFA, 0x09, 0xF3, 0x9B, 0x2D, 0x53, 0x1F, 0x8F, 0x00, 0x36, 0x7D, 0x91,
        0xD7, 0xF5, 0xC5, 0x81, 0x62, 0x8C, 0x7E, 0xED, 0x01, 0x2A, 0x8D, 0x8C,
        0x0B, 0xB8, 0x32, 0x48, 0xAD, 0x75, 0xD2, 0xB9, 0xF0, 0x8E, 0xAC, 0x1E,
        0xFD, 0x3A, 0xAC, 0x80, 0xB5, 0x68, 0xF0, 0x84, 0xDC, 0xDF, 0xA9, 0x5A,
        0x76, 0x39, 0xEE, 0x7E, 0xD5, 0x46, 0xBC, 0xA5, 0x2D, 0x6C, 0x6F, 0x21,
        0x3A, 0x23, 0xE1, 0x82, 0x68, 0x4D, 0x67, 0xF9, 0xC4, 0x9B, 0xED, 0x77,
        0x9C, 0x5A, 0xC2, 0x09, 0x95, 0xD7, 0x0A, 0x21, 0x94, 0xA7, 0xAB, 0x7B,
        0xA9, 0xCE, 0xCE, 0xC6, 0x7E, 0x55, 0xBA, 0x22, 0xE5, 0x6C, 0xD5, 0x28,
        0x8E, 0x9F, 0x23, 0x5F, 0x68, 0xD3, 0xB9, 0x46, 0x3C, 0x43, 0xCB, 0xE8,
        0x9F, 0x7D, 0xB2, 0x08, 0xC8, 0xD6, 0xF8, 0xFA, 0x4E, 0x97, 0xB2, 0x6E,
        0x84, 0x0F, 0x1E, 0xFA, 0x17, 0xCB, 0x63, 0xB9, 0xDD, 0xBE, 0xF1, 0x34,
        0x72, 0xBB, 0xE5, 0x13, 0xD5, 0x7E, 0x02, 0xD1, 0x06, 0x15, 0x50, 0xD5,
        0x7C, 0x91, 0xD5, 0x29, 0x72, 0x58, 0x52, 0x98, 0xB3, 0xA4, 0x4B, 0x54,
        0x12, 0xBC, 0xA2, 0xD1, 0xB5, 0x50, 0x33, 0xE2, 0x81, 0xC2, 0x1A, 0x7A,
        0xF2, 0xF8, 0xE6, 0x61, 0xA3, 0x96, 0xDB, 0xEA, 0x39, 0x84, 0xBB, 0x76,
        0x0E, 0xE7, 0x42, 0x6F, 0xEE, 0x24, 0x16, 0x33, 0xB1, 0x30, 0x75, 0x9C,
        0x97, 0xF0, 0x34, 0x21, 0xEA, 0x60, 0xCD, 0x2E, 0x22, 0x51, 0xA4, 0x0A,
        0x27, 0xD3, 0x6A, 0x36, 0xE2, 0x55, 0xB3, 0xEC, 0x6D, 0x99, 0x1A, 0x26,
        0xE6, 0xE0, 0xC3, 0x34, 0x98, 0x8A, 0x95, 0x06, 0x03, 0xA7, 0xC1, 0x4D,
        0x28, 0x25, 0x4D, 0xBD, 0xD3, 0x72, 0xC2, 0x5D, 0x0B, 0xF4, 0x98, 0x52,
        0x27, 0xE0, 0x56, 0xAF, 0xA8, 0x63, 0xA0, 0x7A, 0x63, 0xBB, 0xB3, 0x18,
        0x64, 0xE4, 0xCB, 0x7A, 0x3B, 0xF3, 0x66, 0x44, 0x54, 0xC7, 0xD0, 0x48,
        0xB6, 0x00, 0xED, 0x1C, 0xA2, 0xEC, 0x4B, 0x72, 0x0A, 0xB0, 0x7E, 0x27,
        0x25, 0x77, 0x75, 0xA0, 0x94, 0xAF, 0xB2, 0x97, 0xFC, 0x1D, 0xB2, 0xFB,
        0x4B, 0x3A, 0x09, 0x7F, 0x90, 0x05, 0xA0, 0x1D, 0x5F, 0x89, 0x95, 0xB8,
        0x1C, 0x50, 0xA2, 0xFA, 0xD9, 0xF5, 0x20, 0x44, 0x99, 0x28, 0x17, 0xA2,
        0x5C, 0x5E, 0x02, 0x4D, 0xA1, 0xD1, 0xB4, 0xAC, 0x77, 0x45, 0xB8, 0x74,
        0xD7, 0xE6, 0xCF, 0x32, 0xEE, 0x70, 0x04, 0x05, 0x94, 0x6A, 0x48, 0x8F,
        0xCC, 0x1F, 0xF1, 0xC8, 0x92, 0xEE, 0xDD, 0xD1, 0x5B, 0x1B, 0xE6, 0x4C,
        0x1D, 0x10, 0xF8, 0xC7, 0x1E, 0xC9, 0x8D, 0xBB, 0xF2, 0x30, 0x90, 0x05,
        0x5C, 0x07, 0x3C, 0x3E, 0x19, 0xF2, 0xCD, 0x3B, 0xE2, 0x4A, 0xFC, 0xC1,
        0xC3, 0x60, 0x64, 0x5C, 0xD0, 0xDF, 0xF7, 0xE3, 0x0D, 0x22, 0xC3, 0x73,
        0x08, 0x29, 0x6C, 0x31, 0xA5, 0x2F, 0x99, 0x7A, 0x5C, 0x62, 0x24, 0xB9,
        0xE2, 0xB2, 0x0F, 0xC2, 0x32, 0x5D, 0x9E, 0x30, 0x9C, 0xE8, 0x31, 0xD4,
        0x4C, 0x63, 0xFD, 0x08, 0x1C, 0x79, 0xBE, 0xEA, 0x04, 0xAE, 0x31, 0x82,
        0x10, 0xD2, 0xF9, 0x05, 0x37, 0x0C, 0x6B, 0xCE, 0x1D, 0x5B, 0xDD, 0x0B,
        0xDD, 0x4D, 0x1F, 0x47, 0x08, 0xEA, 0xF3, 0xF9, 0xD0, 0x5A, 0xF8, 0xF7,
        0x12, 0xDF, 0x6E, 0xE8, 0x80, 0xC5, 0x12, 0x27, 0x2D, 0x31, 0xA5, 0xA5,
        0x32, 0xB0, 0x1C, 0x83, 0x0F, 0x49, 0xEC, 0x95, 0x7A, 0x99, 0x41, 0x97,
        0x75, 0x37, 0x64, 0x0C, 0x47, 0x80, 0x7A, 0xE7, 0x13, 0xCA, 0xF6, 0x04,
        0x18, 0x5D, 0xC3, 0xB3, 0x00, 0x6A, 0x20, 0x96, 0xFB, 0x54, 0x70, 0xA6,
        0x77, 0x65, 0xDD, 0x61, 0x5E, 0x0E, 0xD8, 0x53, 0x61, 0x57, 0x8B, 0x0E,
        0xA3, 0xC0, 0x30, 0x92, 0xA9, 0xFF, 0x13, 0xDA, 0xAC, 0x5F, 0x38, 0x2C,
        0x85, 0xBA, 0x79, 0x75, 0x01, 0x65, 0x52, 0xE0, 0x8A, 0x3C, 0x1B, 0xE5,
        0x61, 0x79, 0x22, 0xB9, 0x37, 0x44, 0x29, 0x0D, 0x8A, 0xC3, 0x6C, 0x2F,
        0x2C, 0x78, 0xCB, 0xAB, 0x45, 0x84, 0xB5, 0x88, 0x3A, 0x87, 0x8E, 0x1E,
        0x83, 0x02, 0x15, 0x2E, 0x8D, 0x4C, 0x95, 0xBD, 0x38, 0x83, 0xDA, 0xA1,
        0x9F, 0x6B, 0x41, 0xB4, 0x4A, 0x19, 0x3C, 0x6C, 0xCA, 0xD2, 0xC2, 0x89,
        0x80, 0x02, 0xD9, 0x41, 0xF6, 0xDC, 0x63, 0x1D, 0x9B, 0x25, 0x25, 0x8B,
        0x45, 0xC2, 0x8F, 0x92, 0x1F, 0xF0, 0xE5, 0x0B, 0x42, 0xFC, 0x70, 0x0E,
        0xF1, 0x73, 0x44, 0xAA, 0x02, 0xB6, 0x46, 0x71, 0x1D, 0x8A, 0x2C, 0x84,
        0xCA, 0x48, 0x61, 0x30, 0x44, 0xFF, 0x4C, 0xA2, 0x85, 0x98, 0xDA, 0x64,
        0x67, 0x3D, 0xEF, 0xBE, 0xE4, 0xA8, 0x14, 0x8A, 0xDA, 0x63, 0xF3, 0x66,
        0x39, 0x07, 0x97, 0xDD, 0x5F, 0xEA, 0x00, 0x52, 0x56, 0x1A, 0xC9, 0xBC,
        0x87, 0xF3, 0x93, 0xDA, 0x30, 0xAF, 0x82, 0x87, 0xB0, 0x8E, 0xA5, 0x60,
        0x39, 0xF7, 0xD0, 0x15, 0x29, 0xC9, 0x82, 0xE8, 0xE0, 0x95, 0x25, 0x51,
        0x70, 0xA3, 0x67, 0xAE, 0x37, 0x62, 0x5D, 0xAC, 0x73, 0x7F, 0x77, 0x8D,
        0xC7, 0xA1, 0x82, 0xF3, 0x69, 0xD9, 0x95, 0x93, 0x83, 0x95, 0x37, 0x17,
        0x86, 0x13, 0x5B, 0xB2, 0x82, 0x4A, 0x5B, 0xE3, 0x9B, 0xED, 0x16, 0x9B,
        0x8E, 0x25, 0xC8, 0x64, 0xB0, 0x82, 0x16, 0x16, 0xA0, 0x79, 0x7B, 0x0A,
        0xBB, 0xD6, 0xA2, 0x27, 0x6E, 0x07, 0x5B, 0x48, 0x48, 0x49, 0xFF, 0x67,
        0x47, 0x4C, 0xE9, 0xEA, 0xE0, 0xF8, 0x15, 0x1F, 0x63, 0xAF, 0x41, 0xA6,
        0xED, 0xD4, 0x3E, 0x68, 0x2A, 0xDF, 0x1B, 0x8F, 0x68, 0x16, 0xE2, 0xB7,
        0x3A, 0x7E, 0x57, 0x18, 0x81, 0x6B, 0xB6, 0xB3, 0x35, 0x30, 0x55, 0xF3,
        0xF9, 0xC9, 0xE6, 0x58, 0x78, 0xA6, 0xF3, 0x02, 0x3E, 0x3C, 0x35, 0x10,
        0x41, 0x2C, 0x6E, 0x2C, 0x5B, 0xB2, 0x1C, 0x66, 0xBD, 0x1F, 0x4B, 0xD9,
        0x87, 0xCD, 0x54, 0x1B, 0x1E, 0x9A, 0x92, 0xDC, 0x82, 0xAE, 0x1C, 0xBC,
        0x2F, 0xEA, 0x9D, 0x35, 0xDC, 0x3F, 0x9B, 0x18, 0xA2, 0x94, 0x59, 0xD0,
        0xEA, 0x80, 0xA6, 0xB0, 0xF7, 0x63, 0x6F, 0x4D, 0x63, 0x03, 0x14, 0x94,
        0x00, 0x48, 0x7F, 0xBC, 0xE0, 0xB3, 0x52, 0xBC, 0x09, 0xA9, 0x33, 0x51,
        0x05, 0xF0, 0x2B, 0x6C, 0xAD, 0x78, 0xD0, 0xE5, 0x89, 0xC0, 0x94, 0x49,
        0x62, 0xB9, 0x04, 0x71, 0x13, 0xB1, 0x2B, 0x24, 0xCB, 0x6B, 0x2B, 0x71,
        0xDE, 0x58, 0x8A, 0x01, 0x4C, 0x95, 0x63, 0xA1, 0x29, 0xCB, 0x66, 0x83,
        0x58, 0x5C, 0x9E, 0x04,
    ];

    // Classic CAN values from main.c lines 13-22.
    const CLASSIC_DATA_SIZE_SF: usize = 7;
    const CLASSIC_DATA_SIZE_CF: usize = 7;
    const CLASSIC_DATA_SIZE_SF_EXT: usize = 6;
    const CLASSIC_DATA_SIZE_FF: usize = 6;
    const CLASSIC_DATA_SEND_LENGTH: usize = 272;
    // main.c lines 55-56.
    const STMIN_VAL_1: u8 = 5;
    const STMIN_VAL_2: u8 = 50;

    fn reassemble_all(frames: &[Vec<u8>]) -> Vec<u8> {
        let mut reassembler = Reassembler::new();
        let mut done: Option<Vec<u8>> = None;
        for frame in frames {
            if let Some(msg) = reassembler.push(frame).expect("valid ISO-TP frame") {
                assert!(done.is_none(), "unexpected second reassembled message");
                done = Some(msg);
            }
        }
        done.expect("incomplete ISO-TP message")
    }

    fn assert_protocol_err<T: std::fmt::Debug>(result: Result<T>, what: &str) {
        match result {
            Err(Error::Protocol(msg)) => {
                assert!(!msg.is_empty(), "{what}: empty protocol error message");
            }
            other => panic!("{what}: expected Error::Protocol, got {other:?}"),
        }
    }

    // -----------------------------------------------------------------
    // 1. Zephyr ISO-TP conformance: 18 ZTEST cases from main.c
    // -----------------------------------------------------------------

    /// ZTEST(isotp_conformance, test_send_sf), main.c lines 396-412.
    #[test]
    fn zephyr_test_send_sf() {
        let data = &ZEPHYR_RANDOM_DATA[..CLASSIC_DATA_SIZE_SF];
        let frame = encode_single_frame(data).unwrap();
        let mut expected = vec![0x07u8];
        expected.extend_from_slice(data);
        assert_eq!(frame, expected);
        assert_eq!(frame.len(), 8);
    }

    /// ZTEST(isotp_conformance, test_receive_sf), main.c lines 414-447.
    #[test]
    fn zephyr_test_receive_sf() {
        let data = &ZEPHYR_RANDOM_DATA[..CLASSIC_DATA_SIZE_SF];
        let frame = encode_single_frame(data).unwrap();
        assert_eq!(decode_single_frame(&frame).unwrap(), data);

        // SF_PCI_BYTE_LEN_8 (declared 8 data bytes with only 7 present) is
        // dropped/ignored by Zephyr; our decoder returns Protocol error.
        let mut too_big = frame.clone();
        too_big[0] = 0x08;
        assert_protocol_err(decode_single_frame(&too_big), "zephyr oversized SF");
    }

    /// ZTEST(isotp_conformance, test_send_sf_ext), main.c lines 449-468.
    #[test]
    fn zephyr_test_send_sf_ext() {
        // Extended addressing puts EXT_ADDR (5) before the PCI byte; the SF
        // payload capacity shrinks to DATA_SIZE_SF_EXT = 6. isotp.rs handles
        // the PCI/payload part only, so the address byte is prefixed here.
        let data = &ZEPHYR_RANDOM_DATA[..CLASSIC_DATA_SIZE_SF_EXT];
        let pci = encode_single_frame(data).unwrap();
        let mut wire = vec![0x05u8];
        wire.extend_from_slice(&pci);
        let mut expected = vec![0x05u8, 0x06u8];
        expected.extend_from_slice(data);
        assert_eq!(wire, expected);
        assert_eq!(wire.len(), 8);
    }

    /// ZTEST(isotp_conformance, test_receive_sf_ext), main.c lines 470-503.
    #[test]
    fn zephyr_test_receive_sf_ext() {
        let data = &ZEPHYR_RANDOM_DATA[..CLASSIC_DATA_SIZE_SF_EXT];
        let mut wire = vec![0x05u8, 0x06u8];
        wire.extend_from_slice(data);
        assert_eq!(wire.len(), 8);
        assert_eq!(decode_single_frame(&wire[1..]).unwrap(), data);

        // Oversized extended SF: data[1] = SF_PCI_BYTE_1 (len 7 > 6 bytes).
        let mut too_big = wire[1..].to_vec();
        too_big[0] = 0x07;
        assert_protocol_err(decode_single_frame(&too_big), "zephyr oversized ext SF");
    }

    /// ZTEST(isotp_conformance, test_send_sf_fixed), main.c lines 505-525.
    #[test]
    fn zephyr_test_send_sf_fixed() {
        // Zephyr's fixed 29-bit functional addresses from main.c lines
        // 130-148: rx_addr_fixed.ext_id = 0x18DA0201, tx_addr_fixed.ext_id =
        // 0x18DA0102. ISO-TP payload encoding is identical to 11-bit SF;
        // 29-bit ID selection/filtering lives in transport/socketcan, not
        // isotp.rs.

        let data = &ZEPHYR_RANDOM_DATA[..CLASSIC_DATA_SIZE_SF];
        let frame = encode_single_frame(data).unwrap();
        let mut expected = vec![0x07u8];
        expected.extend_from_slice(data);
        assert_eq!(frame, expected);
    }

    /// ZTEST(isotp_conformance, test_receive_sf_fixed), main.c lines 527-555.
    #[test]
    fn zephyr_test_receive_sf_fixed() {
        // Source checks fixed-address filtering: same source address, different
        // source address (|0xFF) and different priority (|7<<26) are accepted;
        // different target address (|0xFF00) is ignored. That CAN-ID masking
        // belongs to the transport layer; isotp.rs is payload-only, so the SF
        // PCI/payload vector is the applicable part here.
        let data = &ZEPHYR_RANDOM_DATA[..CLASSIC_DATA_SIZE_SF];
        let frame = encode_single_frame(data).unwrap();
        assert_eq!(decode_single_frame(&frame).unwrap(), data);
    }

    /// ZTEST(isotp_conformance, test_send_data), main.c lines 557-589.
    #[test]
    fn zephyr_test_send_data() {
        let data = &ZEPHYR_RANDOM_DATA[..CLASSIC_DATA_SEND_LENGTH];
        let frames = encode_frames(data).unwrap();
        assert_eq!(frames.len(), 1 + 38);

        let mut expected_ff = vec![0x11u8, 0x10u8]; // 272 = 0x110
        expected_ff.extend_from_slice(&data[..CLASSIC_DATA_SIZE_FF]);
        assert_eq!(frames[0], expected_ff);

        // Single CTS FC with bs=0, stmin=0 (fc_opts_single).
        assert_eq!(encode_flow_control(0, 0, 0), vec![0x30, 0x00, 0x00]);

        for (i, frame) in frames[1..].iter().enumerate() {
            assert_eq!(frame.len(), 8);
            assert_eq!(frame[0], 0x20 | (((i + 1) & 0x0F) as u8));
            let start = CLASSIC_DATA_SIZE_FF + i * CLASSIC_DATA_SIZE_CF;
            assert_eq!(
                &frame[1..],
                &data[start..start + CLASSIC_DATA_SIZE_CF],
                "CF {i}"
            );
        }
    }

    /// ZTEST(isotp_conformance, test_send_data_blocks), main.c lines 591-652.
    #[test]
    fn zephyr_test_send_data_blocks() {
        let data = &ZEPHYR_RANDOM_DATA[..CLASSIC_DATA_SEND_LENGTH];
        let frames = encode_frames(data).unwrap();
        let cfs = &frames[1..];
        assert_eq!(cfs.len(), 38);

        // Source uses fc_opts.bs = 8, then dynamic BS 2, then BS 0.
        let block_sizes = [8usize, 2, 28];
        let flow_controls = [
            encode_flow_control(0, 8, 0),
            encode_flow_control(0, 2, 0),
            encode_flow_control(0, 0, 0),
        ];
        assert_eq!(flow_controls[0], vec![0x30, 0x08, 0x00]);
        assert_eq!(flow_controls[1], vec![0x30, 0x02, 0x00]);
        assert_eq!(flow_controls[2], vec![0x30, 0x00, 0x00]);

        let mut reassembler = Reassembler::new();
        assert_eq!(reassembler.push(&frames[0]).unwrap(), None);
        let mut idx = 0usize;
        let mut delivered = 0usize;
        for (block, fc) in block_sizes.iter().zip(flow_controls.iter()) {
            assert_eq!(fc.len(), 3);
            for frame in &cfs[idx..idx + *block] {
                delivered += 1;
                if let Some(msg) = reassembler.push(frame).unwrap() {
                    // Message completes only on the final CF of the last block.
                    assert_eq!(delivered, 38);
                    assert_eq!(msg.as_slice(), data);
                }
            }
            idx += *block;
        }
        assert_eq!(idx, 38);
        assert_eq!(delivered, 38);
        assert_eq!(reassemble_all(&frames), data);
    }

    /// ZTEST(isotp_conformance, test_receive_data), main.c lines 654-689.
    #[test]
    fn zephyr_test_receive_data() {
        let data = &ZEPHYR_RANDOM_DATA[..CLASSIC_DATA_SEND_LENGTH];
        let frames = encode_frames(data).unwrap();
        assert_eq!(frames.len(), 1 + 38);
        assert!(frames.iter().all(|frame| frame.len() == 8));
        assert_eq!(reassemble_all(&frames), data);
        assert_eq!(encode_flow_control(0, 0, 0), vec![0x30, 0x00, 0x00]);
    }

    /// ZTEST(isotp_conformance, test_receive_data_blocks), main.c lines 691-749.
    #[test]
    fn zephyr_test_receive_data_blocks() {
        let data = &ZEPHYR_RANDOM_DATA[..CLASSIC_DATA_SEND_LENGTH];
        let frames = encode_frames(data).unwrap();
        let cfs = &frames[1..];
        assert_eq!(cfs.len(), 38);

        // fc_opts.bs = 8: 8+8+8+8+6 CFs, each block preceded by an FC CTS.
        let mut remaining = cfs.len();
        let mut block_sizes = Vec::new();
        while remaining > 0 {
            let block = remaining.min(8);
            assert_eq!(encode_flow_control(0, 8, 0), vec![0x30, 0x08, 0x00]);
            block_sizes.push(block);
            remaining -= block;
        }
        assert_eq!(block_sizes, vec![8, 8, 8, 8, 6]);

        let mut reassembler = Reassembler::new();
        assert_eq!(reassembler.push(&frames[0]).unwrap(), None);
        let mut idx = 1usize;
        let mut done = None;
        for block in block_sizes {
            for frame in &cfs[idx - 1..idx - 1 + block] {
                if let Some(msg) = reassembler.push(frame).unwrap() {
                    assert!(done.is_none());
                    done = Some(msg);
                }
            }
            idx += block;
        }
        assert_eq!(done.unwrap(), data);
    }

    /// ZTEST(isotp_conformance, test_send_timeouts), main.c lines 751-807.
    /// Driven with a simulated millisecond clock so the 1000-1100 ms bounds
    /// are asserted without wall-clock sleeps.
    #[test]
    fn zephyr_test_send_timeouts() {
        let cts = FlowControl { status: 0, block_size: 8, st_min: 0 };

        // 1) no FC within ~1 s -> N_Bs timeout (1000<=dt<=1100).
        let mut sender = TimedSender::new(272, 0, DEFAULT_N_BS_MS);
        assert_eq!(sender.state(), SenderState::WaitingFc);
        assert_eq!(sender.poll(999).unwrap(), SenderState::WaitingFc);
        assert_eq!(sender.poll(1000), Err(Error::Timeout));
        assert!((1000..=1100).contains(&DEFAULT_N_BS_MS));

        // 2) one CTS FC, send the block, then no next FC -> N_Bs timeout.
        let mut sender = TimedSender::new(272, 0, DEFAULT_N_BS_MS);
        sender.on_flow_control(&cts, 0).unwrap();
        for _ in 0..8 {
            sender.on_consecutive_frame_sent(0).unwrap();
        }
        assert_eq!(sender.state(), SenderState::WaitingFc);
        assert_eq!(sender.poll(999).unwrap(), SenderState::WaitingFc);
        assert_eq!(sender.poll(1000), Err(Error::Timeout));

        // 3) WAIT (0x31) resets the timeout deadline until CTS/overrun limit.
        let mut sender = TimedSender::new(272, 0, DEFAULT_N_BS_MS);
        let wait = FlowControl { status: 1, block_size: 0, st_min: 0 };
        sender.on_flow_control(&wait, 800).unwrap();
        assert_eq!(sender.poll(1100).unwrap(), SenderState::WaitingFc);
        sender.on_flow_control(&wait, 1500).unwrap();
        assert_eq!(sender.poll(1799).unwrap(), SenderState::WaitingFc);
        sender.on_flow_control(&cts, 1800).unwrap();
        assert_eq!(sender.state(), SenderState::SendingBlock);
        assert_eq!(sender.poll(5000).unwrap(), SenderState::SendingBlock);
        // FC overflow is rejected and never treated as CTS.
        let overflow = FlowControl { status: 2, block_size: 0, st_min: 0 };
        let mut sender = TimedSender::new(34, 0, DEFAULT_N_BS_MS);
        assert!(sender.on_flow_control(&overflow, 10).is_err());
    }

    /// ZTEST(isotp_conformance, test_receive_timeouts), main.c lines 809-841.
    /// The FF chunk is returned immediately; a missing CF raises N_Cr timeout
    /// in the 1000-1100 ms window.
    #[test]
    fn zephyr_test_receive_timeouts() {
        let ff_len = CLASSIC_DATA_SIZE_FF + CLASSIC_DATA_SIZE_CF * 4;
        let frames = encode_frames(&ZEPHYR_RANDOM_DATA[..ff_len]).unwrap();
        let mut rx = TimedReassembler::new(DEFAULT_N_CR_MS);
        assert!(rx.push_frame(&frames[0], 0).unwrap().is_none());
        assert_eq!(rx.first_chunk(), &ZEPHYR_RANDOM_DATA[..CLASSIC_DATA_SIZE_FF]);
        assert_eq!(rx.first_chunk().len(), 6);
        assert!(rx.is_receiving());
        assert_eq!(rx.poll_timeout(999), Ok(()));
        assert_eq!(rx.poll_timeout(1000), Err(Error::Timeout));
        assert!(!rx.is_receiving());
        assert!((1000..=1100).contains(&DEFAULT_N_CR_MS));
    }

    /// ZTEST(isotp_conformance, test_stmin), main.c lines 843-903.
    #[test]
    fn zephyr_test_stmin() {
        // Frame/FC vector for bs=2, stmin=5 then stmin=50 (STMIN_VAL_1/2).
        let ff_len = CLASSIC_DATA_SIZE_FF + CLASSIC_DATA_SIZE_CF * 4;
        assert_eq!(ff_len, 34);
        let frames = encode_frames(&ZEPHYR_RANDOM_DATA[..ff_len]).unwrap();
        let mut expected_ff = vec![0x10u8, 34u8];
        expected_ff.extend_from_slice(&ZEPHYR_RANDOM_DATA[..CLASSIC_DATA_SIZE_FF]);
        assert_eq!(frames[0], expected_ff);

        let fc1 = encode_flow_control(0, 2, STMIN_VAL_1);
        assert_eq!(fc1, vec![0x30, 0x02, 0x05]);
        assert_eq!(
            decode_flow_control(&fc1).unwrap(),
            FlowControl {
                status: 0,
                block_size: 2,
                st_min: 5,
            }
        );
        let fc2 = encode_flow_control(0, 2, STMIN_VAL_2);
        assert_eq!(fc2, vec![0x30, 0x02, 0x32]);
        assert_eq!(decode_flow_control(&fc2).unwrap().st_min, 50);

        // Zephyr additionally measures 5 ms / 50 ms inter-CF pacing with a
        // 5 ms upper tolerance. isotp.rs documents st_min as ignored by the
        // in-memory simulator, so timing is not asserted here.
    }

    /// ZTEST(isotp_conformance, test_receiver_fc_errors), main.c lines 905-961.
    #[test]
    fn zephyr_test_receiver_fc_errors() {
        let data = &ZEPHYR_RANDOM_DATA[..CLASSIC_DATA_SEND_LENGTH];
        let frames = encode_frames(data).unwrap();

        // Wrong sequence number: source changes the second CF SN from 2 to 3.
        let mut corrupt_second = frames[2].clone();
        corrupt_second[0] = 0x23;
        let mut reassembler = Reassembler::new();
        assert_eq!(reassembler.push(&frames[0]).unwrap(), None);
        assert_eq!(reassembler.push(&frames[1]).unwrap(), None);
        match reassembler.push(&corrupt_second) {
            Err(Error::Protocol(msg)) => {
                assert!(msg.contains("sequence mismatch"), "{msg}");
                assert!(msg.contains('3') && msg.contains('2'), "{msg}");
            }
            other => panic!("expected sequence mismatch error, got {other:?}"),
        }

        // Buffer overflow: Zephyr's 128-byte RX buffer rejects an FF declaring
        // 0xFFF bytes and answers FC overflow ([0x32, 0, 0]). isotp.rs has no
        // RX buffer capacity limit or FC generation, so only the FC frame and
        // FF vector are bound here.
        let mut ff_fff = vec![0x1Fu8, 0xFFu8];
        ff_fff.extend_from_slice(&ZEPHYR_RANDOM_DATA[..CLASSIC_DATA_SIZE_FF]);
        let mut reassembler = Reassembler::new();
        assert_eq!(reassembler.push(&ff_fff).unwrap(), None);
        let overflow = encode_flow_control(2, 0, 0);
        assert_eq!(overflow, vec![0x32, 0x00, 0x00]);
        assert_eq!(decode_flow_control(&overflow).unwrap().status, 2);
    }

    /// ZTEST(isotp_conformance, test_sender_fc_errors), main.c lines 963-1017.
    #[test]
    fn zephyr_test_sender_fc_errors() {
        let data = &ZEPHYR_RANDOM_DATA[..CLASSIC_DATA_SEND_LENGTH];
        let frames = encode_frames(data).unwrap();
        let mut expected_ff = vec![0x11u8, 0x10u8];
        expected_ff.extend_from_slice(&ZEPHYR_RANDOM_DATA[..CLASSIC_DATA_SIZE_FF]);
        assert_eq!(frames[0], expected_ff);

        // FC wire vectors from the source: invalid FS=3, buffer overflow FS=2,
        // and WAIT FS=1, all with fc_opts bs=8/stmin=0.
        assert_eq!(encode_flow_control(3, 8, 0), vec![0x33, 0x08, 0x00]);
        assert_eq!(encode_flow_control(2, 8, 0), vec![0x32, 0x08, 0x00]);
        assert_eq!(encode_flow_control(1, 8, 0), vec![0x31, 0x08, 0x00]);
        assert_eq!(decode_flow_control(&[0x33, 0x08, 0x00]).unwrap().status, 3);
        assert_eq!(decode_flow_control(&[0x32, 0x08, 0x00]).unwrap().status, 2);
        assert_eq!(decode_flow_control(&[0x31, 0x08, 0x00]).unwrap().status, 1);

        // Zephyr's sender calls back with ISOTP_N_INVALID_FS / 
        // ISOTP_N_BUFFER_OVERFLW / ISOTP_N_WFT_OVRN after WFTMAX+1 WAITs.
        // isotp.rs has no sender state machine, so those callbacks are not
        // testable here; the FC byte encodings above are the applicable part.
    }

    /// ZTEST(isotp_conformance, test_canfd_mandatory_padding), main.c lines 1019-1048.
    #[test]
    fn zephyr_test_canfd_mandatory_padding() {
        // TX_DL >= 12: input SF with 8 data bytes (10-2), Zephyr pads to
        // 12 bytes with 0xCC 0xCC. isotp.rs encode_frames_fd emits the same
        // 10 meaningful bytes (0x00 length escape, 8, payload) but does not
        // add CAN-FD DLC padding to 12 bytes.
        let data = &ZEPHYR_RANDOM_DATA[..8];
        let frames = encode_frames_fd(data).unwrap();
        assert_eq!(frames.len(), 1);
        let mut expected_unpadded = vec![0x00u8, 0x08u8];
        expected_unpadded.extend_from_slice(data);
        assert_eq!(frames[0], expected_unpadded);
        assert_eq!(frames[0].len(), 10);
        const ZEPHYR_EXPECTED_PADDING: [u8; 2] = [0xCC, 0xCC];
        assert_eq!(ZEPHYR_EXPECTED_PADDING.len(), 2);
        // Documented divergence: Zephyr's 12-byte padded frame is not
        // produced by isotp.rs (no DLC padding option in encode_frames_fd).
    }

    /// ZTEST(isotp_conformance, test_canfd_rx_dl_validation), main.c lines 1050-1105.
    #[test]
    fn zephyr_test_canfd_rx_dl_validation() {
        // FF uses TX_DL=16 (14 data bytes), two CFs use TX_DL=12 (11 data
        // bytes each), total = 14 + 2*11 = 36 bytes.
        let data_size_ff = 14usize;
        let data_size_cf = 11usize;
        let total = data_size_ff + 2 * data_size_cf;
        assert_eq!(total, 36);

        let mut ff = vec![0x10u8 | ((total >> 8) as u8), (total & 0xFF) as u8];
        ff.extend_from_slice(&ZEPHYR_RANDOM_DATA[..data_size_ff]);
        assert_eq!(ff.len(), 16);
        let mut cf1 = vec![0x21u8];
        cf1.extend_from_slice(&ZEPHYR_RANDOM_DATA[14..25]);
        assert_eq!(cf1.len(), 12);
        let mut cf2 = vec![0x22u8];
        cf2.extend_from_slice(&ZEPHYR_RANDOM_DATA[25..36]);
        assert_eq!(cf2.len(), 12);

        let mut reassembler = Reassembler::new();
        assert_eq!(reassembler.push(&ff).unwrap(), None);
        assert_eq!(reassembler.push(&cf1).unwrap(), None);
        // Zephyr expects ISOTP_N_ERROR because CF RX_DL (12) differs from the
        // FF RX_DL (16). isotp.rs's Reassembler does not validate RX_DL and
        // reassembles the bytes; recorded here explicitly rather than
        // pretending the Zephyr error semantics are implemented.
        assert_eq!(
            reassembler.push(&cf2).unwrap(),
            Some(ZEPHYR_RANDOM_DATA[..total].to_vec())
        );
    }

    /// ZTEST(isotp_conformance, test_receive_cf_too_short), main.c lines 1125-1184.
    #[test]
    fn zephyr_test_receive_cf_too_short() {
        let frames = encode_frames(&ZEPHYR_RANDOM_DATA[..CLASSIC_DATA_SEND_LENGTH]).unwrap();
        let mut reassembler = Reassembler::new();
        assert_eq!(reassembler.push(&frames[0]).unwrap(), None);
        // Normal addressing: CF with DLC 0 has no PCI byte -> error.
        assert_protocol_err(reassembler.push(&[]), "normal-addressed empty CF");

        // Extended addressing FF: [ext=0x05, FF PCI 0x11, 0x10, 5 data bytes].
        let mut ext_ff = vec![0x05u8, 0x11, 0x10];
        ext_ff.extend_from_slice(&ZEPHYR_RANDOM_DATA[..CLASSIC_DATA_SIZE_FF - 1]);
        assert_eq!(ext_ff.len(), 8);
        let mut reassembler = Reassembler::new();
        assert_eq!(reassembler.push(&ext_ff[1..]).unwrap(), None);

        // Extended addressing zero-length CF: Zephyr ignores it (timeout);
        // isotp.rs has no address-extension layer, and an empty stripped
        // payload is rejected as a protocol error.
        assert_protocol_err(reassembler.push(&[]), "ext-addressed empty CF");

        // One-byte frame holding only the address extension, no PCI byte:
        // after stripping EXT_ADDR the payload is empty -> protocol error,
        // matching Zephyr's CF-without-PCI error case.
        let one_byte_ext = [0x05u8];
        assert!(one_byte_ext[1..].is_empty());
        assert_protocol_err(reassembler.push(&one_byte_ext[1..]), "ext CF without PCI");
    }

    /// tests.yaml case 4: CONFIG_TEST_ISOTP_TX_DL=32 and TX_DL=64 run the same
    /// ZTEST suite with CAN-FD frame sizes from main.c lines 23-37.
    #[test]
    fn zephyr_canfd_txdl_32_and_64_vectors() {
        // TX_DL 32: DATA_SIZE_SF=30, DATA_SIZE_CF=31, DATA_SIZE_FF=30,
        // DATA_SEND_LENGTH = 100 + 30 + 8*31 = 378.
        let sf32 = encode_frames_fd(&ZEPHYR_RANDOM_DATA[..30]).unwrap();
        assert_eq!(sf32.len(), 1);
        let mut expected_sf32 = vec![0x00u8, 30u8];
        expected_sf32.extend_from_slice(&ZEPHYR_RANDOM_DATA[..30]);
        assert_eq!(sf32[0], expected_sf32);
        assert_eq!(sf32[0].len(), 32);

        // isotp.rs encode_frames_fd is fixed at 64-byte CAN-FD DL; it has no
        // 32-byte TX_DL encoder configuration, so the 378-byte multi-frame
        // vector uses 64-byte frames here while round-tripping the payload.
        let frames378 = encode_frames_fd(&ZEPHYR_RANDOM_DATA[..378]).unwrap();
        assert_eq!(frames378[0].len(), 64);
        assert_eq!(reassemble_all(&frames378), ZEPHYR_RANDOM_DATA[..378]);

        // TX_DL 64: DATA_SIZE_SF=62, DATA_SIZE_CF=63, DATA_SIZE_FF=62,
        // DATA_SEND_LENGTH = 100 + 62 + 8*63 = 666.
        let sf64 = encode_frames_fd(&ZEPHYR_RANDOM_DATA[..62]).unwrap();
        let mut expected_sf64 = vec![0x00u8, 62u8];
        expected_sf64.extend_from_slice(&ZEPHYR_RANDOM_DATA[..62]);
        assert_eq!(sf64[0], expected_sf64);
        assert_eq!(sf64[0].len(), 64);

        let frames666 = encode_frames_fd(&ZEPHYR_RANDOM_DATA[..666]).unwrap();
        let mut expected_ff666 = vec![0x12u8, 0x9Au8]; // 666 = 0x29A
        expected_ff666.extend_from_slice(&ZEPHYR_RANDOM_DATA[..62]);
        assert_eq!(frames666[0], expected_ff666);
        assert_eq!(frames666.len(), 1 + 10);
        assert!(frames666[1..10].iter().all(|frame| frame.len() == 64));
        assert_eq!(frames666[10].len(), 38); // PCI + final 37 data bytes
        assert_eq!(reassemble_all(&frames666), ZEPHYR_RANDOM_DATA[..666]);
    }

    // -----------------------------------------------------------------
    // 2. UnlockECU seed-key vectors
    // -----------------------------------------------------------------

    fn hex(s: &str) -> Vec<u8> {
        assert!(s.len().is_multiple_of(2), "odd hex length: {s}");
        (0..s.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
            .collect()
    }

    /// `UnlockECUTests/HyundaiSIMKTests.cs` lines 27-32 (6 vectors), using
    /// `db.json` definition `SIMK4x` AccessLevel 1 parameter `K = 9360`.
    #[test]
    fn unlock_ecu_hyundai_simk_vectors() {
        let params = hex("9360");
        let vectors = [
            ("0001", "FFFF"),
            ("1234", "F1EC"),
            ("8000", "8000"),
            ("A55A", "6336"),
            ("BEEF", "95A5"),
            ("FFFF", "5555"),
        ];
        for (seed_hex, key_hex) in vectors {
            let seed = hex(seed_hex);
            let key = seedkey::unlock("hyundai-simk", &seed, &params)
                .unwrap_or_else(|| panic!("hyundai-simk rejected seed {seed_hex}"));
            assert_eq!(key, hex(key_hex), "HyundaiSIMK seed {seed_hex}");
            assert_eq!(key.len(), 2);
        }
        assert_eq!(seedkey::by_id("hyundai-simk").unwrap().seed_len, 2);
    }

    /// `UnlockECUTests/IC204Tests.cs` lines 29-44 (16 vectors; SW versions
    /// 2049022600/2049022903/2049028902/2129026108, levels 1/3/9/13) with
    /// each SW/level's 8-byte `Salt` from `db.json` `IC204_<sw>` rows.
    #[test]
    fn unlock_ecu_ic204_vectors() {
        let vectors = [
            ("2049022600", 13, "4E8DDF573CCCD3BA", "AABBCCDD11223344", "78FB61DFBB7AEE66"),
            ("2049022600", 9, "12C02C7EF9CB1464", "0000000000000000", "7FE64EA513E37FD5"),
            ("2049022600", 9, "12C02C7EF9CB1464", "1122334455667788", "621AC552C1968E5D"),
            ("2049022600", 9, "12C02C7EF9CB1464", "FEEDFACE0BAD1DEA", "6DFC86ECD8288A30"),
            ("2049022903", 13, "C11583E4DCA97474", "C1EBF4F94CA0A7A6", "49D4BE45A0B6DFF3"),
            ("2049022903", 9, "E1C937B1F12B7168", "5C97A0A552FB0205", "D8F169D68D5D17B6"),
            ("2049028902", 13, "8DB147F744F1B272", "AABBCCDD11223344", "DF47B87060F6DDBD"),
            ("2049028902", 9, "FD17F36E68685588", "0000000000000000", "9B61CBED072F82E9"),
            ("2129026108", 1, "9F851B6356C585DE", "0000000000000000", "D632404B132FE12B"),
            ("2129026108", 13, "91D3DFFBED234215", "0000000000000000", "162FA93147161D00"),
            ("2129026108", 13, "91D3DFFBED234215", "28C1050F7B52C7CE", "AC12805D446FDF54"),
            ("2129026108", 13, "91D3DFFBED234215", "537C818A537C818A", "7FD7DCB083DCFB46"),
            ("2129026108", 3, "212BB9C9245A4CA7", "0000000000000000", "6552C46251393265"),
            ("2129026108", 9, "C17C39EBDFD219C4", "0000000000000000", "B83B5E73528197D3"),
            ("2129026108", 9, "C17C39EBDFD219C4", "05E8242E8011F8FF", "B73353CD123F6837"),
            ("2129026108", 9, "C17C39EBDFD219C4", "212A2F38F98A8BD7", "775588C8850CF244"),
        ];
        for (sw, level, salt_hex, seed_hex, key_hex) in vectors {
            let mut params = vec![level];
            params.extend_from_slice(&hex(salt_hex));
            let seed = hex(seed_hex);
            let key = seedkey::unlock("ic204", &seed, &params)
                .unwrap_or_else(|| panic!("ic204 rejected SW {sw} level {level}"));
            assert_eq!(key, hex(key_hex), "IC204 SW {sw} level {level} seed {seed_hex}");
            assert_eq!(key.len(), 8);
        }
        assert_eq!(seedkey::by_id("ic204").unwrap().seed_len, 8);
        // Malformed lengths are rejected cleanly.
        assert!(seedkey::unlock("ic204", &hex("00"), &[1, 2, 3]).is_none());
        assert!(seedkey::unlock("ic204", &hex("0000000000000000"), &[0]).is_none());
    }

    // -----------------------------------------------------------------
    // 3. VAG SA2 vectors
    // -----------------------------------------------------------------

    /// `vag-sa2-seed-key/tests/test_sa2_seed_key.py` lines 6-10 (2 vectors)
    /// and `vag-sa2go/sa2_test.go` lines 9-24 (`TestSA2_Execute` 3 vectors +
    /// `TestSA2_ExecuteByteSeed` reusing tape4; 4 unique tape/seed pairs).
    #[test]
    fn vag_sa2_vectors_from_python_and_go_sources() {
        const TAPE1: &[u8] = &[
            0x68, 0x02, 0x81, 0x49, 0x93, 0xa5, 0x5a, 0x55, 0xaa, 0x4a, 0x05, 0x87, 0x81, 0x05,
            0x95, 0x26, 0x68, 0x05, 0x82, 0x49, 0x84, 0x5a, 0xa5, 0xaa, 0x55, 0x87, 0x03, 0xf7,
            0x80, 0x6a, 0x4c,
        ];
        const TAPE2: &[u8] = &[
            0x68, 0x02, 0x81, 0x4a, 0x10, 0x68, 0x04, 0x93, 0x08, 0x08, 0x20, 0x09, 0x4a, 0x05,
            0x87, 0x22, 0x12, 0x19, 0x54, 0x82, 0x49, 0x93, 0x07, 0x12, 0x20, 0x11, 0x82, 0x4a,
            0x05, 0x87, 0x03, 0x11, 0x20, 0x10, 0x82, 0x4a, 0x01, 0x81, 0x49, 0x4c,
        ];
        const TAPE3: &[u8] = &[
            0x68, 0x03, 0x81, 0x93, 0x54, 0x41, 0x4a, 0x49, 0x4a, 0x05, 0x87, 0x53, 0x41, 0x4a,
            0x49, 0x49, 0x4c,
        ];
        const TAPE4: &[u8] = &[
            0x68, 0x05, 0x81, 0x4a, 0x05, 0x87, 0x5f, 0xbd, 0x5d, 0xbd, 0x49, 0x4c,
        ];

        let cases = [
            (TAPE1, 0x1a1b1c1du32, 0x6a37f02eu32, "python+go tape1"),
            (TAPE2, 0xa04eb1edu32, 0x3c7876d8u32, "python+go tape2"),
            (TAPE3, 0x06060607u32, 0xe376c3c5u32, "go tape3"),
            (TAPE4, 0x0cf4233du32, 0xc1393a1cu32, "go tape4/byte-seed"),
        ];
        for (tape, seed, expected, source) in cases {
            assert_eq!(sa2::execute(tape, seed), Some(expected), "{source}");
            let via_seedkey = seedkey::unlock("vw-sa2", &seed.to_be_bytes(), tape)
                .unwrap_or_else(|| panic!("vw-sa2 rejected {source}"));
            assert_eq!(via_seedkey, expected.to_be_bytes(), "{source}");
        }
    }

    // -----------------------------------------------------------------
    // 4. vag-kw1281test applicable vectors
    // -----------------------------------------------------------------

    /// `vag-kw1281test/Tests/SensorValueTests.cs`
    /// `Formula34IsCrankAngleNotPower`: F(34, 10, 143) == "1.5 Deg k/w".
    #[test]
    fn vag_kw1281test_sensor_formula_34_vector() {
        let reading = SensorValue {
            sensor_type: 34,
            a: 10,
            b: 143,
        }
        .decode();
        assert_eq!(reading.unit, "Deg k/w");
        assert_eq!(reading.text, "1.5 Deg k/w");
        assert!((reading.value.unwrap() - 1.5).abs() < 1e-9);
    }

    /// All rows of `vag-kw1281test/Tests/SensorValueTests.cs`
    /// (`SteeringAndYawRateFormulasKeepTheSign`, `Formula34IsCrankAngleNotPower`,
    /// `EspBrakePressureFormula83IsSigned16BitHundredths`,
    /// `NewFormulasAreDecodedInsteadOfRawBytes`, `Signed16BitValueHandlesWidthBoundaries`,
    /// `Signed8BitValueHandlesSignBoundaries`, `UnknownFormulaShowsRawBytes`).
    #[test]
    fn vag_kw1281test_sensor_value_vectors() {
        let cases: &[(u8, u8, u8, &str)] = &[
            (67, 0xFF, 0xFF, "-2.5 Deg"),
            (68, 0xFF, 0xFF, "-0.1 deg/s"),
            (69, 0xFF, 0xFF, "-0.3 bar"),
            (70, 0x00, 0x0A, "1.9 m/s²"),
            (34, 10, 143, "1.5 Deg k/w"),
            (83, 0x00, 0x42, "0.66 bar"),
            (83, 0xFF, 0xF6, "-0.10 bar"),
            (81, 0xFF, 0xF6, "-0.4 Deg"),
            (116, 0x04, 0xD2, "1234 rpm"),
            (127, 0xAD, 0x9A, "2026.11.21"),
            (171, 16, 160, "1.00 g"),
            (99, 0x00, 0x00, "0"),
            (99, 0x00, 0x01, "1"),
            (99, 0x7F, 0xFF, "32767"),
            (99, 0x80, 0x00, "-32768"),
            (99, 0xFF, 0xFF, "-1"),
            (58, 0x00, 0x00, "0.0 /s"),
            (58, 0x00, 0x7F, "129.9 /s"),
            (58, 0x00, 0x80, "-130.9 /s"),
            (58, 0x00, 0xFF, "-1.0 /s"),
            (78, 0x00, 0x00, "0.0 /s"),
            (78, 0x00, 0x7F, "231.0 /s"),
            (78, 0x00, 0x80, "-232.8 /s"),
            (78, 0x00, 0xFF, "-1.8 /s"),
            (250, 1, 2, "(250 1 2)"),
        ];
        for &(sensor_type, a, b, expected) in cases {
            let reading = SensorValue { sensor_type, a, b }.decode();
            assert_eq!(
                reading.text, expected,
                "SensorValue({sensor_type}, {a:#04X}, {b:#04X})"
            );
            if sensor_type == 250 || sensor_type == 127 {
                assert!(reading.value.is_none());
            } else {
                assert!(reading.value.is_some(), "type {sensor_type} should decode numerically");
            }
        }
    }

    /// `vag-kw1281test/Tests/EDC15/Lvl41AuthTests.cs` `MatchesGoldenRow`
    /// (40 rows), `AlwaysReturnsFourBytes` and `IsDeterministic`: fixed auth
    /// key 0x508DA647 and control word 0x03800000, seed/key big-endian words.
    #[test]
    fn vag_kw1281test_edc15_lvl41_vectors() {
        let rows = [
            ("00000000", "00000000"),
            ("01020304", "20406080"),
            ("00000001", "00000020"),
            ("FFFFFFFF", "4E191408"),
            ("80000000", "69159E1C"),
            ("00800000", "10000000"),
            ("00008000", "00100000"),
            ("12345678", "AC433E94"),
            ("01070D13", "20E1A260"),
            ("020E1A26", "41C344C0"),
            ("03152739", "62A4E720"),
            ("041C344C", "83868980"),
            ("0523415F", "A4682BE0"),
            ("062A4E72", "C549CE40"),
            ("07315B85", "E62B70A0"),
            ("08386898", "A14A438C"),
            ("093F75AB", "81A9E5EC"),
            ("0A4682BE", "EE97074C"),
            ("0B4D8FD1", "CFF6AAAC"),
            ("0C549CE4", "2CD4CC0C"),
            ("0D5BA9F7", "0D326E6C"),
            ("0E62B60A", "6A1191CC"),
            ("0F69C31D", "4B7F332C"),
            ("1070D030", "E4D3F794"),
            ("1177DD43", "C43259F4"),
            ("127EEA56", "A514BB54"),
            ("1385F769", "9A771CB4"),
            ("148C047C", "7B497E14"),
            ("1593118F", "58ABC074"),
            ("169A1EA2", "398A25D4"),
            ("17A12BB5", "1EEC8734"),
            ("18A838C8", "5989B818"),
            ("19AF45DB", "79661A78"),
            ("1AB652EE", "1A44FCD8"),
            ("1BBD5F01", "3B254138"),
            ("1CC46C14", "D4032398"),
            ("1DCB7927", "F5E185F8"),
            ("1ED2863A", "96DE6658"),
            ("1FD9934D", "B7BCC8B8"),
            ("20E0A060", "6FC0BFA4"),
        ];
        let auth_key = 0x508DA647u32;
        let control_word = 0x03800000u32;
        let mut params = auth_key.to_be_bytes().to_vec();
        params.extend_from_slice(&control_word.to_be_bytes());
        for (seed_hex, key_hex) in rows {
            let seed_vec = hex(seed_hex);
            let seed: [u8; 4] = seed_vec.clone().try_into().unwrap();
            let expected = hex(key_hex);
            let direct = seedkey::edc15_lvl41_key(auth_key, control_word, &seed);
            assert_eq!(direct.to_vec(), expected, "Lvl41 seed {seed_hex}");
            assert_eq!(direct.len(), 4);
            let again = seedkey::unlock("edc15-lvl41", &seed_vec, &params).unwrap();
            assert_eq!(again, expected, "seedkey::unlock Lvl41 seed {seed_hex}");
            assert_eq!(again, direct.to_vec(), "determinism seed {seed_hex}");
        }
        assert!(seedkey::unlock("edc15-lvl41", &hex("010203"), &params).is_none());
        assert!(seedkey::unlock("edc15-lvl41", &hex("01020304"), &hex("AABB")).is_none());
    }

    /// `vag-kw1281test/Tests/Kwp2000AddressingTests.cs`:
    /// ABS 0x03/KW2027 -> [0x03, 0x28]; EDC16 0x01/2031 -> [0x10];
    /// EDC15 0x01/2027 -> [0x01]; unknown 0x17/2027 -> [0x17].
    #[test]
    fn vag_kw1281test_kwp2000_addressing_vectors() {
        assert_eq!(crate::kwp::kwp2000_header_candidates(0x03, 2027), vec![0x03, 0x28]);
        assert_eq!(crate::kwp::kwp2000_header_candidates(0x01, 2031), vec![0x10]);
        assert_eq!(crate::kwp::kwp2000_header_candidates(0x01, 2027), vec![0x01]);
        assert_eq!(crate::kwp::kwp2000_header_candidates(0x17, 2027), vec![0x17]);
        assert_eq!(crate::kwp::kwp2000_header_address(0x01, 2031), 0x10);
        assert_eq!(crate::kwp::kwp2000_header_address(0x03, 2027), 0x03);
    }

    /// `vag-kw1281test/Tests/Kwp2000StaleBytesTests.cs`
    /// `BytesLeftFromThePreviousReplyAreDroppedBeforeTheRequest`:
    /// stale `83 F1 28` bytes must be drained before the exact KWP2000 frame
    /// `81 28 F1 3E D8`; reply `81 F1 28 7E 18` parses as service 0x7E.
    #[test]
    fn vag_kw1281test_kwp2000_stale_bytes_vector() {
        struct FakeKLine {
            pending: std::collections::VecDeque<Vec<u8>>,
            sent: Vec<u8>,
            clear_count: usize,
        }
        impl KwpLink for FakeKLine {
            fn clear_receive_buffer(&mut self) -> Result<()> {
                self.pending.clear();
                self.clear_count += 1;
                Ok(())
            }
            fn send_bytes(&mut self, bytes: &[u8]) -> Result<()> {
                self.sent.extend_from_slice(bytes);
                if self.sent == [0x81, 0x28, 0xF1, 0x3E, 0xD8] {
                    self.pending.push_back(vec![0x81, 0xF1, 0x28, 0x7E, 0x18]);
                }
                Ok(())
            }
            fn recv_bytes(&mut self) -> Result<Vec<u8>> {
                self.pending.pop_front().ok_or(Error::Timeout)
            }
        }
        let mut link = FakeKLine {
            pending: std::collections::VecDeque::from(vec![
                vec![0x83],
                vec![0xF1],
                vec![0x28],
            ]),
            sent: Vec::new(),
            clear_count: 0,
        };
        let mut client = KwpClient::with_addresses(&mut link, SafetyMode::Simulation, 0xF1, 0x28);
        client.tester_present().unwrap();
        assert_eq!(link.clear_count, 1, "stale receive buffer must be cleared");
        assert_eq!(link.sent, vec![0x81, 0x28, 0xF1, 0x3E, 0xD8]);
        assert!(link.pending.is_empty());
    }

    // -----------------------------------------------------------------
    // 4b. EDC15 checksum/model vectors (vag-kw1281test Edc15ChecksumTests)
    // -----------------------------------------------------------------

    const EDC15_SIZE: usize = 0x80000;
    const EDC15_DRIVER: usize = 0x10000;
    const EDC15_DATASET_SIGNATURE: [u8; 12] = [
        0xF9, 0x67, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, b'V', b'4', b'.', b'1',
    ];
    const EDC15_CLASSIC_DRIVER: [u8; 36] = [
        0xE6, 0xF1, 0x31, 0x86, 0xE6, 0xF6, 0xCD, 0xEF, 0xE0, 0x03, 0xE6, 0xF0, 0x80, 0x0B,
        0xDA, 0x00, 0x84, 0x15, 0xE6, 0xF0, 0xFE, 0xBF, 0xDA, 0x00, 0x84, 0x15, 0x26, 0xF1,
        0x31, 0x86, 0x36, 0xF6, 0xCD, 0xEF, 0xDB, 0x00,
    ];
    const EDC15_STANDALONE_HIGH_HALF: [u8; 42] = [
        0xC6, 0x00, 0x22, 0x00, 0xC6, 0x01, 0x23, 0x00, 0xEC, 0xF1, 0xC6, 0xF3, 0x00, 0x00,
        0xC6, 0xF0, 0xFE, 0x7F, 0xEC, 0xF6, 0xD4, 0x13, 0x00, 0x00, 0xD4, 0x63, 0x02, 0x00,
        0xDA, 0x00, 0x84, 0x15, 0x26, 0xF1, 0x34, 0x12, 0x36, 0xF6, 0x78, 0x56, 0xDB, 0x00,
    ];
    const EDC15_CODE_CHAIN_DRIVER: [u8; 62] = [
        0xE6, 0xF1, 0x31, 0x86, 0xE6, 0xF6, 0xCD, 0xEF, 0xC6, 0x00, 0x20, 0x00, 0xC6, 0x01,
        0x21, 0x00, 0xE0, 0x03, 0xE6, 0xF0, 0x00, 0x80, 0xDA, 0x00, 0x84, 0x15, 0xC6, 0x00,
        0x22, 0x00, 0xC6, 0x01, 0x23, 0x00, 0xE0, 0x03, 0xE6, 0xF0, 0xFE, 0x7F, 0xDA, 0x00,
        0x84, 0x15, 0x06, 0xF1, 0xFD, 0x73, 0x06, 0xF6, 0x55, 0x99, 0x26, 0xF1, 0x31, 0x86,
        0x36, 0xF6, 0xCD, 0xEF, 0xDB, 0x00,
    ];

    /// Deterministic equivalent of `Edc15ChecksumTests.SyntheticImage` (the
    /// upstream test uses `Random(1234)`; its assertions depend only on the
    /// synthetic structure, not the random bytes).
    fn edc15_synthetic_image(datasets: &[usize]) -> Vec<u8> {
        let mut image = vec![0u8; EDC15_SIZE];
        let mut state = 0x1234_5678u32;
        for byte in &mut image {
            state = state.wrapping_mul(1664525).wrapping_add(1013904223);
            *byte = (state >> 24) as u8;
        }
        for i in (EDC15_DRIVER..EDC15_DRIVER + 0x200).step_by(2) {
            image[i] = 0xCC;
            image[i + 1] = 0x00;
        }
        image[EDC15_DRIVER..EDC15_DRIVER + EDC15_CLASSIC_DRIVER.len()]
            .copy_from_slice(&EDC15_CLASSIC_DRIVER);
        for &base in datasets {
            image[base..base + 12].copy_from_slice(&EDC15_DATASET_SIGNATURE);
        }
        image
    }

    fn edc15_corrected_image(datasets: &[usize]) -> Vec<u8> {
        let mut image = edc15_synthetic_image(datasets);
        let result = crate::edc15::verify_and_correct(&mut image);
        assert!(result.corrected, "refused: {}", result.refused_reason);
        image
    }

    #[test]
    fn edc15_header_and_body_are_checked_for_every_dataset() {
        let result = crate::edc15::verify(&edc15_synthetic_image(&[0x50000, 0x60000]));
        assert!(result.supported);
        assert_eq!(result.checks_total(), 4);
        assert_eq!(result.datasets, vec![0x50000, 0x60000]);
        assert!(!result.valid);
        assert_eq!(result.checks_failed(), 4);
    }

    #[test]
    fn edc15_correction_words_are_where_the_worker_last_consumes() {
        let result = crate::edc15::verify(&edc15_synthetic_image(&[0x50000]));
        let mut fixes: Vec<usize> = result.checks.iter().filter_map(|c| c.fix_at).collect();
        fixes.sort_unstable();
        assert_eq!(fixes, vec![0x50B7C, 0x5BFFC]);
        let body = result
            .checks
            .iter()
            .find(|c| c.fix_at == Some(0x5BFFC))
            .expect("body check");
        assert_eq!(
            body.ranges,
            vec![crate::edc15::Range {
                start: 0x50B80,
                end: 0x5BFFE,
                stop: 0x5C000,
            }]
        );
    }

    #[test]
    fn edc15_correct_writes_only_correction_words_and_verifies() {
        let original = edc15_synthetic_image(&[0x50000, 0x60000]);
        let mut image = original.clone();
        let result = crate::edc15::verify_and_correct(&mut image);
        assert!(result.corrected, "refused: {}", result.refused_reason);
        assert_eq!(result.words_corrected, 4);
        assert!(crate::edc15::verify(&image).valid);
        let words = [0x50B7Cusize, 0x5BFFC, 0x60B7C, 0x6BFFC];
        for i in 0..EDC15_SIZE {
            if image[i] != original[i] {
                assert!(
                    words.iter().any(|w| *w <= i && i < *w + 4),
                    "changed byte 0x{i:05X}"
                );
            }
        }
    }

    #[test]
    fn edc15_an_edit_is_detected_and_only_its_check_is_repaired() {
        let good = edc15_corrected_image(&[0x50000, 0x60000]);
        let mut image = good.clone();
        image[0x62345] ^= 0x5A;
        let before = crate::edc15::verify(&image);
        assert!(!before.valid);
        assert_eq!(before.checks_failed(), 1);
        let result = crate::edc15::verify_and_correct(&mut image);
        assert!(result.corrected, "refused: {}", result.refused_reason);
        assert_eq!(result.words_corrected, 1);
        assert!(crate::edc15::verify(&image).valid);
        for i in 0..EDC15_SIZE {
            if image[i] != good[i] {
                assert!(
                    i == 0x62345 || (0x6BFFC..0x6C000).contains(&i),
                    "changed 0x{i:05X}"
                );
            }
        }
    }

    #[test]
    fn edc15_valid_image_is_left_alone() {
        let good = edc15_corrected_image(&[0x50000]);
        let mut image = good.clone();
        let result = crate::edc15::verify_and_correct(&mut image);
        assert!(result.valid);
        assert!(!result.corrected);
        assert_eq!(image, good);
    }

    #[test]
    fn edc15_unexplained_worker_call_refuses_correction() {
        let mut image = edc15_synthetic_image(&[0x50000]);
        image[0x30000..0x30004].copy_from_slice(&[0xDA, 0x00, 0x84, 0x15]);
        let before = image.clone();
        let result = crate::edc15::verify_and_correct(&mut image);
        assert!(result.supported);
        assert!(!result.corrected);
        assert!(result.refused_reason.contains("0x30000"), "{}", result.refused_reason);
        assert_eq!(image, before);
    }

    #[test]
    fn edc15_image_without_driver_is_unsupported_and_untouched() {
        let mut image = edc15_synthetic_image(&[0x50000]);
        image[EDC15_DRIVER] ^= 0xFF;
        let before = image.clone();
        let result = crate::edc15::verify_and_correct(&mut image);
        assert!(!result.supported);
        assert!(!result.valid);
        assert!(!result.reason.is_empty());
        assert_eq!(image, before);
    }

    #[test]
    fn edc15_non_edc15_buffers_are_not_supported() {
        assert!(!crate::edc15::verify(&vec![0u8; 0x40000]).supported);
        let mut blank = vec![0xFFu8; EDC15_SIZE];
        let before = blank.clone();
        let result = crate::edc15::verify_and_correct(&mut blank);
        assert!(!result.supported);
        assert_eq!(blank, before);
    }

    #[test]
    fn edc15_standalone_high_half_check_is_verified_and_corrected() {
        let mut image = edc15_synthetic_image(&[0x50000]);
        image[0x20000..0x20000 + EDC15_STANDALONE_HIGH_HALF.len()]
            .copy_from_slice(&EDC15_STANDALONE_HIGH_HALF);
        assert!(crate::edc15::verify(&image)
            .checks
            .iter()
            .any(|c| c.label == "code high half"));
        let before = image.clone();
        let result = crate::edc15::verify_and_correct(&mut image);
        assert!(result.corrected, "refused: {}", result.refused_reason);
        assert!(crate::edc15::verify(&image).valid);
        assert_ne!(image[0xFFFC..0x10000], before[0xFFFC..0x10000]);

        let mut edited = image.clone();
        edited[0x9234] ^= 0x01;
        let check_edit = crate::edc15::verify(&edited);
        assert!(!check_edit.valid);
        let corr = crate::edc15::verify_and_correct(&mut edited);
        assert!(corr.corrected, "refused: {}", corr.refused_reason);
        assert!(crate::edc15::verify(&edited).valid);
        for i in 0..EDC15_SIZE {
            if edited[i] != image[i] {
                assert!(
                    i == 0x9234 || (0xFFFC..0x10000).contains(&i),
                    "changed 0x{i:05X}"
                );
            }
        }
    }

    #[test]
    fn edc15_two_checks_wanting_different_bytes_refuse() {
        let mut image = edc15_synthetic_image(&[0x50000]);
        image[0x20000..0x20000 + EDC15_STANDALONE_HIGH_HALF.len()]
            .copy_from_slice(&EDC15_STANDALONE_HIGH_HALF);
        let mut other = EDC15_STANDALONE_HIGH_HALF;
        other[34] = 0x11;
        other[35] = 0x11;
        other[38] = 0x22;
        other[39] = 0x22;
        image[0x20100..0x20100 + other.len()].copy_from_slice(&other);
        let before = image.clone();
        let check = crate::edc15::verify(&image);
        assert_eq!(
            check.checks.iter().filter(|c| c.label == "code high half").count(),
            2
        );
        let result = crate::edc15::verify_and_correct(&mut image);
        assert!(!result.corrected);
        assert!(result.refused_reason.contains("0x0FFFC"), "{}", result.refused_reason);
        assert_eq!(image, before);
    }

    #[test]
    fn edc15_chain_and_standalone_sharing_one_word_solve_together() {
        let mut image = edc15_synthetic_image(&[0x50000]);
        image[0x20000..0x20000 + EDC15_STANDALONE_HIGH_HALF.len()]
            .copy_from_slice(&EDC15_STANDALONE_HIGH_HALF);
        let chain_driver = 0x10400usize;
        for i in (chain_driver..chain_driver + 0x200).step_by(2) {
            image[i] = 0xCC;
            image[i + 1] = 0x00;
        }
        image[chain_driver..chain_driver + EDC15_CODE_CHAIN_DRIVER.len()]
            .copy_from_slice(&EDC15_CODE_CHAIN_DRIVER);
        let before = image.clone();
        let result = crate::edc15::verify_and_correct(&mut image);
        assert!(result.corrected, "refused: {}", result.refused_reason);
        assert!(crate::edc15::verify(&image).valid);
        assert_eq!(result.words_corrected, 4);
        let words = [0x50B7Cusize, 0x5BFFC, 0xFFFC, 0x7FFC];
        for i in 0..EDC15_SIZE {
            if image[i] != before[i] {
                assert!(
                    words.iter().any(|w| *w <= i && i < *w + 4),
                    "changed 0x{i:05X}"
                );
            }
        }
    }

    #[test]
    fn edc15_decoder_renders_driver_idioms() {
        let rows: [(&[u8], &str, &str); 12] = [
            (&[0xC6, 0x02, 0x24, 0x00], "SCXT", "DPP2, #24H"),
            (&[0xFC, 0x02], "POP", "DPP2"),
            (&[0xF2, 0xF1, 0x00, 0xFE], "MOV", "R1, DPP0"),
            (&[0xF6, 0xF1, 0x04, 0xFE], "MOV", "DPP2, R1"),
            (&[0x16, 0x02, 0x00, 0x00], "ADDC", "DPP2, #0H"),
            (&[0xEE, 0xF3], "BCLR", "R3.14"),
            (&[0xDA, 0x00, 0x84, 0x15], "CALLS", "00H, 1584H"),
            (&[0xE6, 0xF1, 0x31, 0x86], "MOV", "R1, #8631H"),
            (&[0x36, 0xF6, 0xCD, 0xEF], "SUBC", "R6, #0EFCDH"),
            (&[0x22, 0xF0, 0xC4, 0xF8], "SUB", "R0, 0F8C4H"),
            (&[0x04, 0xF3, 0xC0, 0xF8], "ADD", "0F8C0H, R3"),
            (&[0xE0, 0x03], "MOV", "R3, #0H"),
        ];
        for (code, mnemonic, operands) in rows {
            let (mn, ops, len) = crate::edc15::decode_c166(code);
            assert_eq!(len, code.len(), "decoded len for {mn} {ops}");
            assert_eq!(mn, mnemonic);
            assert_eq!(ops, operands);
        }
    }

    // -----------------------------------------------------------------
    // 4c. python-udsoncan service reference vectors
    // -----------------------------------------------------------------

    /// Minimal scripted ISO-TP transport for `UdsClient` reference vectors:
    /// reassembles multi-frame requests (replying with FlowControl CTS) and
    /// records every logical request payload, while draining pre-scripted
    /// response payloads.
    struct ScriptedUdsWire {
        request_id: u32,
        response_id: u32,
        responses: std::collections::VecDeque<Vec<u8>>,
        inbox: std::collections::VecDeque<Frame>,
        sent_frames: Vec<Frame>,
        sent_payloads: Vec<Vec<u8>>,
        rx_request: Option<Reassembler>,
    }

    impl ScriptedUdsWire {
        fn new(responses: Vec<Vec<u8>>) -> Self {
            ScriptedUdsWire {
                request_id: 0x7E0,
                response_id: 0x7E8,
                responses: responses.into(),
                inbox: std::collections::VecDeque::new(),
                sent_frames: Vec::new(),
                sent_payloads: Vec::new(),
                rx_request: None,
            }
        }

        fn release_responses(&mut self) -> Result<()> {
            while let Some(payload) = self.responses.pop_front() {
                for data in encode_frames(&payload)? {
                    self.inbox
                        .push_back(Frame::standard(self.response_id, data));
                }
            }
            Ok(())
        }
    }

    impl Transport for ScriptedUdsWire {
        fn send(&mut self, frame: &Frame) -> Result<()> {
            self.sent_frames.push(frame.clone());
            if frame.id != self.request_id {
                return Ok(());
            }
            match frame.data.first().map(|b| b >> 4) {
                Some(3) => {} // tester FlowControl for a multi-frame response
                Some(0) => {
                    let payload = decode_single_frame(&frame.data)?;
                    self.sent_payloads.push(payload);
                    self.release_responses()?;
                }
                Some(1) => {
                    let mut re = Reassembler::new();
                    match re.push(&frame.data)? {
                        Some(payload) => {
                            self.sent_payloads.push(payload);
                            self.release_responses()?;
                        }
                        None => {
                            self.rx_request = Some(re);
                            self.inbox.push_back(Frame::standard(
                                self.response_id,
                                encode_flow_control(0, 0, 0),
                            ));
                        }
                    }
                }
                Some(2) => {
                    let re = self.rx_request.as_mut().ok_or_else(|| {
                        Error::Protocol("consecutive frame without first frame".into())
                    })?;
                    if let Some(payload) = re.push(&frame.data)? {
                        self.rx_request = None;
                        self.sent_payloads.push(payload);
                        self.release_responses()?;
                    }
                }
                _ => {}
            }
            Ok(())
        }

        fn recv(&mut self) -> Result<Option<Frame>> {
            Ok(self.inbox.pop_front())
        }
    }

    /// `python-udsoncan/test/client/test_routine_control.py`:
    /// 0x31 start/stop/request-results requests and positive responses, plus
    /// NRC 0x72 and malformed echo cases.
    #[test]
    fn udsoncan_routine_control_vectors() {
        // start_routine(routine_id=0x12, data=45 67 89 AA)
        let mut wire =
            ScriptedUdsWire::new(vec![vec![0x71, 0x01, 0x00, 0x12, 0x99, 0x88]]);
        {
            let mut client = UdsClient::new(&mut wire, SafetyMode::Simulation);
            let result = client
                .routine_control(0x7E0, 0x01, 0x0012, &[0x45, 0x67, 0x89, 0xAA])
                .unwrap();
            assert_eq!(result, vec![0x99, 0x88]);
        }
        assert_eq!(
            wire.sent_payloads[0],
            vec![0x31, 0x01, 0x00, 0x12, 0x45, 0x67, 0x89, 0xAA]
        );

        // stop_routine(routine_id=0x1234, data=45 67 89 AA)
        let mut wire =
            ScriptedUdsWire::new(vec![vec![0x71, 0x02, 0x12, 0x34, 0x99, 0x88]]);
        {
            let mut client = UdsClient::new(&mut wire, SafetyMode::Simulation);
            let result = client
                .routine_control(0x7E0, 0x02, 0x1234, &[0x45, 0x67, 0x89, 0xAA])
                .unwrap();
            assert_eq!(result, vec![0x99, 0x88]);
        }
        assert_eq!(
            wire.sent_payloads[0],
            vec![0x31, 0x02, 0x12, 0x34, 0x45, 0x67, 0x89, 0xAA]
        );

        // get_routine_result(routine_id=0x1234, data=45 67 89 AA)
        let mut wire =
            ScriptedUdsWire::new(vec![vec![0x71, 0x03, 0x12, 0x34, 0x99, 0x88]]);
        {
            let mut client = UdsClient::new(&mut wire, SafetyMode::Simulation);
            let result = client
                .routine_control(0x7E0, 0x03, 0x1234, &[0x45, 0x67, 0x89, 0xAA])
                .unwrap();
            assert_eq!(result, vec![0x99, 0x88]);
        }
        assert_eq!(
            wire.sent_payloads[0],
            vec![0x31, 0x03, 0x12, 0x34, 0x45, 0x67, 0x89, 0xAA]
        );

        // routine_control_denied: 7F 31 72 -> NRC 0x72 for service 0x31.
        let mut wire = ScriptedUdsWire::new(vec![vec![0x7F, 0x31, 0x72]]);
        {
            let mut client = UdsClient::new(&mut wire, SafetyMode::Simulation);
            let err = client
                .routine_control(0x7E0, 0x11, 0x1234, &[0x99, 0x88])
                .unwrap_err();
            assert_eq!(
                err,
                Error::Nrc {
                    service: 0x31,
                    code: 0x72
                }
            );
        }

        // Invalid service, wrong control type echo, wrong routine id echo,
        // and truncated response.
        for (response, what) in [
            (vec![0x7E, 0x01, 0x12, 0x34], "invalid service"),
            (vec![0x71, 0x12, 0x12, 0x34], "bad control type echo"),
            (vec![0x71, 0x01, 0x12, 0x35], "bad routine id echo"),
            (vec![0x71, 0x01, 0x12], "truncated response"),
        ] {
            let mut wire = ScriptedUdsWire::new(vec![response]);
            let mut client = UdsClient::new(&mut wire, SafetyMode::Simulation);
            let err = client.routine_control(0x7E0, 0x01, 0x1234, &[]).unwrap_err();
            assert!(
                matches!(err, Error::Protocol(_)),
                "{what}: expected protocol error, got {err:?}"
            );
        }
    }

    /// `python-udsoncan/test/client/test_security_access.py` and
    /// `udsoncan/services/SecurityAccess.py`:
    /// 0x27 seed/key success, suppress-bit subfunctions, NRCs, truncated
    /// responses, wrong echoes and the all-zero already-unlocked seed.
    #[test]
    fn udsoncan_security_access_vectors() {
        let seed_response = vec![0x67, 0x05, 0x99, 0x88, 0x77, 0x66];
        let key = vec![0x11, 0x22, 0x33, 0x44];

        // request_seed + send_key success
        let mut wire = ScriptedUdsWire::new(vec![seed_response.clone(), vec![0x67, 0x06]]);
        {
            let mut client = UdsClient::new(&mut wire, SafetyMode::Simulation);
            client
                .security_access(0x7E0, 0x05, |seed| {
                    assert_eq!(seed, &[0x99, 0x88, 0x77, 0x66]);
                    key.clone()
                })
                .unwrap();
        }
        assert_eq!(wire.sent_payloads[0], vec![0x27, 0x05]);
        assert_eq!(
            wire.sent_payloads[1],
            vec![0x27, 0x06, 0x11, 0x22, 0x33, 0x44]
        );

        // Suppress-positive-response bit (0x80) is carried on both
        // subfunction bytes (27 85 -> 27 86 key); positive responses are still
        // consumed because this client has no no-response mode.
        let mut wire = ScriptedUdsWire::new(vec![
            vec![0x67, 0x85, 0x99, 0x88, 0x77, 0x66],
            vec![0x67, 0x86],
        ]);
        {
            let mut client = UdsClient::new(&mut wire, SafetyMode::Simulation);
            client.security_access(0x7E0, 0x85, |_| key.clone()).unwrap();
        }
        assert_eq!(wire.sent_payloads[0], vec![0x27, 0x85]);
        assert_eq!(
            wire.sent_payloads[1],
            vec![0x27, 0x86, 0x11, 0x22, 0x33, 0x44]
        );

        // NRC 0x22 on request seed.
        let mut wire = ScriptedUdsWire::new(vec![vec![0x7F, 0x27, 0x22]]);
        {
            let mut client = UdsClient::new(&mut wire, SafetyMode::Simulation);
            assert_eq!(
                client.security_access(0x7E0, 0x05, |_| key.clone()).unwrap_err(),
                Error::Nrc {
                    service: 0x27,
                    code: 0x22
                }
            );
        }

        // Bad subfunction echo, invalid service, truncated seed/key response.
        for (responses, what) in [
            (
                vec![vec![0x67, 0x06, 0x99, 0x88, 0x77, 0x66]],
                "bad subfunction echo",
            ),
            (vec![vec![0x7E, 0x00]], "invalid service"),
            (vec![vec![0x67, 0x05]], "truncated seed"),
        ] {
            let mut wire = ScriptedUdsWire::new(responses);
            {
                let mut client = UdsClient::new(&mut wire, SafetyMode::Simulation);
                let err = client.security_access(0x7E0, 0x05, |_| key.clone()).unwrap_err();
                assert!(
                    matches!(err, Error::Protocol(_)),
                    "{what}: got {err:?}"
                );
            }
            assert_eq!(wire.sent_payloads.len(), 1, "{what}: no key frame");
        }

        // Key rejected with NRC 0x35 and bad key-response subfunction /
        // truncated key response.
        let mut wire = ScriptedUdsWire::new(vec![
            seed_response.clone(),
            vec![0x7F, 0x27, 0x35],
        ]);
        {
            let mut client = UdsClient::new(&mut wire, SafetyMode::Simulation);
            assert_eq!(
                client.security_access(0x7E0, 0x05, |_| key.clone()).unwrap_err(),
                Error::Nrc {
                    service: 0x27,
                    code: 0x35
                }
            );
        }
        for (key_response, what) in [
            (vec![0x67, 0x08, 0x99, 0x88], "bad key subfunction echo"),
            (vec![0x67], "truncated key response"),
        ] {
            let mut wire = ScriptedUdsWire::new(vec![seed_response.clone(), key_response]);
            let mut client = UdsClient::new(&mut wire, SafetyMode::Simulation);
            let err = client.security_access(0x7E0, 0x05, |_| key.clone()).unwrap_err();
            assert!(matches!(err, Error::Protocol(_)), "{what}: {err:?}");
        }

        // All-zero seed = already unlocked; no key derivation/frame.
        let mut wire = ScriptedUdsWire::new(vec![vec![0x67, 0x05, 0x00, 0x00, 0x00, 0x00]]);
        {
            let mut client = UdsClient::new(&mut wire, SafetyMode::Simulation);
            client
                .security_access(0x7E0, 0x05, |_| panic!("already-unlocked seed must not derive a key"))
                .unwrap();
        }
        assert_eq!(wire.sent_payloads.len(), 1);
        assert_eq!(wire.sent_payloads[0], vec![0x27, 0x05]);
    }

    /// `python-udsoncan/test/client/test_read_data_by_identifier.py`:
    /// multi-DID (including variable-size values), incomplete and unknown
    /// DID vectors.
    #[test]
    fn udsoncan_multi_did_vectors() {
        // rdbi_multiple_success: requested [1,2,4,3], response echoes them in
        // order with values 12 34 / 56 78 / 61 62 63 64 65 / 11.
        let mut wire = ScriptedUdsWire::new(vec![vec![
            0x62, 0x00, 0x01, 0x12, 0x34, 0x00, 0x02, 0x56, 0x78, 0x00, 0x04, 0x61, 0x62, 0x63,
            0x64, 0x65, 0x00, 0x03, 0x11,
        ]]);
        {
            let mut client = UdsClient::new(&mut wire, SafetyMode::Simulation);
            let records = client.read_dids(0x7E0, &[1, 2, 4, 3]).unwrap();
            assert_eq!(
                records,
                vec![
                    (1, vec![0x12, 0x34]),
                    (2, vec![0x56, 0x78]),
                    (4, b"abcde".to_vec()),
                    (3, vec![0x11]),
                ]
            );
        }
        assert_eq!(
            wire.sent_payloads[0],
            vec![0x22, 0x00, 0x01, 0x00, 0x02, 0x00, 0x04, 0x00, 0x03]
        );

        // rdbi_variable_size_did: requested [1,2,5].
        let mut wire = ScriptedUdsWire::new(vec![vec![
            0x62, 0x00, 0x01, 0x12, 0x34, 0x00, 0x02, 0x56, 0x78, 0x00, 0x05, 0xAA, 0xBB, 0xCC,
            0xDD,
        ]]);
        {
            let mut client = UdsClient::new(&mut wire, SafetyMode::Simulation);
            let records = client.read_dids(0x7E0, &[1, 2, 5]).unwrap();
            assert_eq!(
                records,
                vec![
                    (1, vec![0x12, 0x34]),
                    (2, vec![0x56, 0x78]),
                    (5, vec![0xAA, 0xBB, 0xCC, 0xDD]),
                ]
            );
        }

        // rdbi_incomplete_response_exception: final DID echo without data.
        let mut wire = ScriptedUdsWire::new(vec![vec![
            0x62, 0x00, 0x01, 0x12, 0x34, 0x00, 0x02, 0x56, 0x78, 0x00, 0x03,
        ]]);
        {
            let mut client = UdsClient::new(&mut wire, SafetyMode::Simulation);
            let err = client.read_dids(0x7E0, &[1, 2, 3]).unwrap_err();
            assert!(matches!(err, Error::Protocol(_)), "{err:?}");
        }

        // rdbi_unknown_did_exception: unrequested DID at a record boundary.
        let mut wire = ScriptedUdsWire::new(vec![vec![
            0x62, 0x00, 0x09, 0x12, 0x34, 0x00, 0x02, 0x56, 0x78, 0x00, 0x03, 0x11,
        ]]);
        {
            let mut client = UdsClient::new(&mut wire, SafetyMode::Simulation);
            let err = client.read_dids(0x7E0, &[1, 2, 3]).unwrap_err();
            assert!(matches!(err, Error::Protocol(_)), "{err:?}");
        }

        // Fewer records than requested stay absent (documented contract).
        let mut wire = ScriptedUdsWire::new(vec![vec![
            0x62, 0x00, 0x01, 0x12, 0x34, 0x00, 0x02, 0x56, 0x78,
        ]]);
        {
            let mut client = UdsClient::new(&mut wire, SafetyMode::Simulation);
            let records = client.read_dids(0x7E0, &[1, 2, 3]).unwrap();
            assert_eq!(records, vec![(1, vec![0x12, 0x34]), (2, vec![0x56, 0x78])]);
        }

        // Single DID incomplete/valid responses.
        let mut wire = ScriptedUdsWire::new(vec![vec![0x62, 0x00, 0x01]]);
        {
            let mut client = UdsClient::new(&mut wire, SafetyMode::Simulation);
            assert!(matches!(
                client.read_did(0x7E0, 1),
                Err(Error::Protocol(_))
            ));
        }
        let mut wire = ScriptedUdsWire::new(vec![vec![0x62, 0x00, 0x01, 0x12, 0x34]]);
        {
            let mut client = UdsClient::new(&mut wire, SafetyMode::Simulation);
            assert_eq!(client.read_did(0x7E0, 1).unwrap(), vec![0x12, 0x34]);
        }
    }

    /// `python-udsoncan/test/client/test_read_dtc_information.py`:
    /// 0x19 01/02/0A DTC format vectors and truncated payloads.
    #[test]
    fn udsoncan_read_dtc_information_vectors() {
        // reportNumberOfDTCByStatusMask + harmless extra bytes.
        for response in [
            vec![0x59, 0x01, 0xFB, 0x01, 0x12, 0x34],
            vec![0x59, 0x01, 0xFB, 0x01, 0x12, 0x34, 0x00, 0x11, 0x22],
        ] {
            let mut wire = ScriptedUdsWire::new(vec![response]);
            let mut client = UdsClient::new(&mut wire, SafetyMode::Simulation);
            assert_eq!(
                client.dtc_count(0x7E0, 0x5A).unwrap(),
                DtcCount {
                    availability_mask: 0xFB,
                    format: 0x01,
                    count: 0x1234,
                }
            );
        }

        // reportDTCByStatusMask two records (and duplicate DTC id).
        let mut wire = ScriptedUdsWire::new(vec![vec![
            0x59, 0x02, 0xFB, 0x12, 0x34, 0x56, 0x20, 0x12, 0x34, 0x57, 0x60,
        ]]);
        {
            let mut client = UdsClient::new(&mut wire, SafetyMode::Simulation);
            let records = client.read_dtc_records(0x7E0).unwrap();
            assert_eq!(records.len(), 2);
            assert_eq!(records[0].code, "P1234");
            assert_eq!(records[0].failure_type, 0x56);
            assert_eq!(records[0].status, 0x20);
            assert_eq!(records[1].code, "P1234");
            assert_eq!(records[1].failure_type, 0x57);
            assert_eq!(records[1].status, 0x60);
        }
        let mut wire = ScriptedUdsWire::new(vec![vec![
            0x59, 0x02, 0xFB, 0x12, 0x34, 0x56, 0x20, 0x12, 0x34, 0x56, 0x60,
        ]]);
        {
            let mut client = UdsClient::new(&mut wire, SafetyMode::Simulation);
            assert_eq!(client.read_dtc_records(0x7E0).unwrap().len(), 2);
        }

        // reportSupportedDTC (0x0A) and no-DTC forms.
        let mut wire = ScriptedUdsWire::new(vec![vec![
            0x59, 0x0A, 0xFB, 0x12, 0x34, 0x56, 0x20, 0x12, 0x34, 0x57, 0x60,
        ]]);
        {
            let mut client = UdsClient::new(&mut wire, SafetyMode::Simulation);
            let records = client.read_supported_dtcs(0x7E0).unwrap();
            assert_eq!(records.len(), 2);
            assert_eq!(records[0].status, 0x20);
            assert_eq!(records[1].failure_type, 0x57);
        }
        for (response, sub) in [
            (vec![0x59, 0x02, 0xFB], 0x02u8),
            (vec![0x59, 0x0A, 0xFB], 0x0A),
        ] {
            let mut wire = ScriptedUdsWire::new(vec![response]);
            let mut client = UdsClient::new(&mut wire, SafetyMode::Simulation);
            let records = if sub == 0x02 {
                client.read_dtc_records(0x7E0).unwrap()
            } else {
                client.read_supported_dtcs(0x7E0).unwrap()
            };
            assert!(records.is_empty());
        }

        // Truncated payloads (1-3 remainder bytes) are rejected.
        for extra in 1..=3usize {
            let mut response = vec![0x59, 0x02, 0xFB];
            response.extend_from_slice(&[0x12, 0x34, 0x56, 0x20][..extra]);
            let mut wire = ScriptedUdsWire::new(vec![response]);
            let mut client = UdsClient::new(&mut wire, SafetyMode::Simulation);
            assert!(matches!(
                client.read_dtc_records(0x7E0),
                Err(Error::Protocol(_))
            ));
            let mut response = vec![0x59, 0x0A, 0xFB];
            response.extend_from_slice(&[0x12, 0x34, 0x56, 0x20][..extra]);
            let mut wire = ScriptedUdsWire::new(vec![response]);
            let mut client = UdsClient::new(&mut wire, SafetyMode::Simulation);
            assert!(matches!(
                client.read_supported_dtcs(0x7E0),
                Err(Error::Protocol(_))
            ));
        }
    }

    // -----------------------------------------------------------------
    // 4d. python-can-isotp CAN-FD reference vectors
    // -----------------------------------------------------------------

    /// `python-can-isotp/test/test_transport_layer_logic.py` and
    /// `isotp/protocol.py`: CAN-FD SF escape sizing, 4095/4096-byte FF
    /// boundaries, FF/CF padding, FC/WAIT handling and timeout recovery.
    #[test]
    fn python_can_isotp_canfd_boundary_vectors() {
        // 12/16/32-byte CAN-FD SFs with escape sequence (payload 10/14/30).
        for (frame_len, payload_len) in [(12usize, 10usize), (16, 14), (32, 30)] {
            let payload: Vec<u8> = (0..payload_len)
                .map(|i| (i as u8).wrapping_mul(3).wrapping_add(1))
                .collect();
            let mut frame = vec![0x00, payload_len as u8];
            frame.extend_from_slice(&payload);
            assert_eq!(frame.len(), frame_len);
            assert_eq!(decode_single_frame(&frame).unwrap(), payload);
            let mut re = Reassembler::new();
            assert_eq!(re.push(&frame).unwrap().unwrap(), payload);
        }

        // 64-byte FD SF with two padding bytes after 60 data bytes.
        let payload60: Vec<u8> = (0..60u8).collect();
        let mut sf64 = vec![0x00, 60];
        sf64.extend_from_slice(&payload60);
        sf64.extend_from_slice(&[0xAA, 0xBB]);
        assert_eq!(sf64.len(), 64);
        assert_eq!(decode_single_frame(&sf64).unwrap(), payload60);

        // Frames longer than 8 bytes without the escape sequence are rejected
        // (python-can-isotp MissingEscapeSequenceError cases).
        let payload10: Vec<u8> = (0..10u8).collect();
        let unpadded11 = [vec![0x0B], payload10.clone()].concat();
        assert_protocol_err(decode_single_frame(&unpadded11), "11-byte SF no escape");
        let padded12 = [vec![0x0B], payload10.clone(), vec![0xCC]].concat();
        assert_eq!(padded12.len(), 12);
        assert_protocol_err(decode_single_frame(&padded12), "12-byte SF no escape");
        let padded16 = [
            vec![0x05],
            (0..5u8).collect::<Vec<_>>(),
            vec![0xCC; 10],
        ]
        .concat();
        assert_eq!(padded16.len(), 16);
        assert_protocol_err(decode_single_frame(&padded16), "16-byte SF no escape");
        assert_protocol_err(decode_single_frame(&[0x00]), "truncated FD SF escape");
        assert_protocol_err(
            decode_single_frame(&[0x00, 0x00, 0x11]),
            "zero-length FD SF escape",
        );
        assert_protocol_err(
            decode_single_frame(&[0x00, 0x03, 0x11, 0x22]),
            "oversized FD SF escape length",
        );

        // 4095-byte boundary uses 16-bit FF length; 4096 uses the 32-bit
        // escape length in the first frame.
        let payload4095: Vec<u8> = (0..4095).map(|i| (i % 251) as u8).collect();
        let frames4095 = encode_frames_fd(&payload4095).unwrap();
        assert_eq!(frames4095[0][0], 0x1F);
        assert_eq!(frames4095[0][1], 0xFF);
        assert_eq!(frames4095[0].len(), 64);
        assert_eq!(frames4095.len(), 1 + 65);
        assert_eq!(reassemble_all(&frames4095), payload4095);

        let payload4096: Vec<u8> = (0..4096).map(|i| (i % 251) as u8).collect();
        let frames4096 = encode_frames_fd(&payload4096).unwrap();
        assert_eq!(&frames4096[0][..6], &[0x10, 0x00, 0x00, 0x00, 0x10, 0x00]);
        assert_eq!(frames4096[0].len(), 64);
        assert_eq!(frames4096.len(), 1 + 65);
        assert_eq!(reassemble_all(&frames4096), payload4096);

        // python test_receive_4095_multiframe: 16-bit FF carried in an 8-byte
        // CAN frame, then 8-byte CFs (7 data bytes each).
        let mut re = Reassembler::new();
        let mut ff4095 = vec![0x1F, 0xFF];
        ff4095.extend_from_slice(&payload4095[..6]);
        assert_eq!(re.push(&ff4095).unwrap(), None);
        let mut n = 6usize;
        let mut seq = 1u8;
        let mut done = None;
        while n < 4095 {
            let end = (n + 7).min(4095);
            let mut cf = vec![0x20 | (seq & 0x0F)];
            cf.extend_from_slice(&payload4095[n..end]);
            n = end;
            seq = seq.wrapping_add(1);
            if let Some(msg) = re.push(&cf).unwrap() {
                assert!(done.is_none());
                done = Some(msg);
            }
        }
        assert_eq!(done.unwrap(), payload4095);

        // python test_receive_4096_multiframe: 32-bit length escape FF in an
        // 8-byte CAN frame, then 7-data-byte CFs.
        let mut re = Reassembler::new();
        let mut ff4096 = vec![0x10, 0x00, 0x00, 0x00, 0x10, 0x00];
        ff4096.extend_from_slice(&payload4096[..2]);
        assert_eq!(re.push(&ff4096).unwrap(), None);
        let mut n = 2usize;
        let mut seq = 1u8;
        let mut done = None;
        while n < 4096 {
            let end = (n + 7).min(4096);
            let mut cf = vec![0x20 | (seq & 0x0F)];
            cf.extend_from_slice(&payload4096[n..end]);
            n = end;
            seq = seq.wrapping_add(1);
            if let Some(msg) = re.push(&cf).unwrap() {
                assert!(done.is_none());
                done = Some(msg);
            }
        }
        assert_eq!(done.unwrap(), payload4096);

        // python test_receive_can_fd_multiframe_32_bytes: 32-byte FF/CFs with
        // a final 32-byte CF padded with 0xCC.
        let payload100: Vec<u8> = (0..100u8).collect();
        let mut re = Reassembler::new();
        let mut ff32 = vec![0x10, 100];
        ff32.extend_from_slice(&payload100[..30]);
        assert_eq!(ff32.len(), 32);
        assert_eq!(re.push(&ff32).unwrap(), None);
        let mut cf1 = vec![0x21];
        cf1.extend_from_slice(&payload100[30..61]);
        assert_eq!(cf1.len(), 32);
        assert_eq!(re.push(&cf1).unwrap(), None);
        let mut cf2 = vec![0x22];
        cf2.extend_from_slice(&payload100[61..92]);
        assert_eq!(cf2.len(), 32);
        assert_eq!(re.push(&cf2).unwrap(), None);
        let mut cf3 = vec![0x23];
        cf3.extend_from_slice(&payload100[92..100]);
        cf3.extend(std::iter::repeat_n(0xCC, 23));
        assert_eq!(cf3.len(), 32);
        assert_eq!(re.push(&cf3).unwrap().unwrap(), payload100);

        // python test_receive_can_fd_multiframe_64_bytes_escape_sequence:
        // 0x120=288-byte payload with 32-bit length escape and 64-byte frames.
        let payload288: Vec<u8> = (0..288).map(|i| (i % 251) as u8).collect();
        let mut re = Reassembler::new();
        let mut ff64 = vec![0x10, 0x00, 0x00, 0x00, 0x01, 0x20];
        ff64.extend_from_slice(&payload288[..58]);
        assert_eq!(ff64.len(), 64);
        assert_eq!(re.push(&ff64).unwrap(), None);
        let mut n = 58usize;
        let mut seq = 1u8;
        let mut done = None;
        while n < 288 {
            let end = (n + 63).min(288);
            let mut cf = vec![0x20 | (seq & 0x0F)];
            cf.extend_from_slice(&payload288[n..end]);
            if cf.len() < 64 {
                cf.extend(std::iter::repeat_n(0xCC, 64 - cf.len()));
            }
            n = end;
            seq = seq.wrapping_add(1);
            if let Some(msg) = re.push(&cf).unwrap() {
                assert!(done.is_none());
                done = Some(msg);
            }
        }
        assert_eq!(done.unwrap(), payload288);

        // python test_receive_first_frame_rxdl_too_small_but_ok: 7-byte FF is
        // valid classic CAN (RX_DL clamped to 8) and starts reassembly.
        let mut re = Reassembler::new();
        assert_eq!(re.push(&[0x10, 20, 1, 2, 3, 4, 5]).unwrap(), None);
        // test_receive_first_frame_rxdl_too_small: python-can-isotp rejects an
        // 11-byte CAN-FD FF (invalid RX_DL). isotp.rs's Reassembler has no
        // CAN_DL/RX_DL tracking so it accepts and sequences it; recorded as a
        // known limitation rather than pretending RX_DL validation exists.
        let mut re = Reassembler::new();
        assert_eq!(
            re.push(&[0x10, 20, 1, 2, 3, 4, 5, 6, 7, 8, 9]).unwrap(),
            None
        );

        // FlowControl vectors and STmin parsing.
        assert_eq!(encode_flow_control(0, 8, 2), vec![0x30, 8, 2]);
        assert_eq!(
            decode_flow_control(&[0x30, 8, 2]).unwrap(),
            FlowControl {
                status: 0,
                block_size: 8,
                st_min: 2,
            }
        );
        assert_eq!(st_min_ms(0x00), Some(0));
        assert_eq!(st_min_ms(0x7F), Some(127));
        assert_eq!(st_min_ms(0xF1), Some(1));
        assert_eq!(st_min_ms(0xF9), Some(1));
        assert_eq!(st_min_ms(0x80), None);
        assert_eq!(st_min_ms(0xFA), None);

        // wftmax: up to MAX_FC_WAIT_FRAMES consecutive WAIT frames reset the
        // deadline; the next WAIT errors. A CTS resets the WAIT counter.
        let cts = FlowControl {
            status: 0,
            block_size: 1,
            st_min: 0,
        };
        let wait = FlowControl {
            status: 1,
            block_size: 0,
            st_min: 0,
        };
        let mut sender = TimedSender::new(34, 0, 1000);
        for i in 0..MAX_FC_WAIT_FRAMES {
            sender.on_flow_control(&wait, (i as u64 + 1) * 100).unwrap();
        }
        assert_eq!(sender.poll(2599).unwrap(), SenderState::WaitingFc);
        assert!(sender.on_flow_control(&wait, 2600).is_err());
        let mut sender = TimedSender::new(34, 0, 1000);
        assert!(sender.on_flow_control(&wait, 100).is_ok());
        assert_eq!(sender.poll(1099).unwrap(), SenderState::WaitingFc);
        assert_eq!(sender.poll(1100), Err(Error::Timeout));
        let mut sender = TimedSender::new(34, 0, 1000);
        sender.on_flow_control(&cts, 10).unwrap();
        sender.on_consecutive_frame_sent(20).unwrap();
        assert_eq!(sender.state(), SenderState::WaitingFc);
        for i in 0..MAX_FC_WAIT_FRAMES {
            sender.on_flow_control(&wait, 30 + i as u64).unwrap();
        }
        sender.on_flow_control(&cts, 100).unwrap();
        assert_eq!(sender.state(), SenderState::SendingBlock);
        sender.on_consecutive_frame_sent(110).unwrap();
        assert_eq!(sender.state(), SenderState::WaitingFc);
        for i in 0..MAX_FC_WAIT_FRAMES {
            sender.on_flow_control(&wait, 120 + i as u64).unwrap();
        }
        sender.on_flow_control(&cts, 200).unwrap();

        // Timeout recovery: after N_Cr expiry the partial message is dropped
        // and a fresh FF/CF sequence reassembles (python-can-isotp
        // test_receive_recover_timeout_consecutive_frame).
        let mut rx = TimedReassembler::new(200);
        assert!(rx.push_frame(&[0x10, 10, 1, 2, 3, 4, 5, 6], 0).unwrap().is_none());
        assert_eq!(rx.poll_timeout(199), Ok(()));
        assert_eq!(rx.poll_timeout(200), Err(Error::Timeout));
        assert!(!rx.is_receiving());
        assert!(rx.push_frame(&[0x10, 10, 9, 8, 7, 6, 5, 4], 300).unwrap().is_none());
        assert_eq!(rx.poll_timeout(499), Ok(()));
        assert_eq!(
            rx.push_frame(&[0x21, 3, 2, 1, 0], 400).unwrap().unwrap(),
            vec![9, 8, 7, 6, 5, 4, 3, 2, 1, 0]
        );
        // A late CF after timeout is rejected (UnexpectedConsecutiveFrame).
        let mut rx = TimedReassembler::new(200);
        assert!(rx.push_frame(&[0x10, 10, 1, 2, 3, 4, 5, 6], 0).unwrap().is_none());
        assert_eq!(rx.poll_timeout(200), Err(Error::Timeout));
        assert!(matches!(
            rx.push_frame(&[0x21, 7, 8, 9, 10], 250),
            Err(Error::Protocol(_))
        ));
    }

    // -----------------------------------------------------------------
    // 5. Parser boundary / malformed regression vectors
    // -----------------------------------------------------------------

    /// All parser entry points take `&str`, so invalid UTF-8 is rejected by
    /// `std::str::from_utf8` at the byte boundary (never reaching the parsers).
    #[test]
    fn parser_byte_boundary_rejects_invalid_utf8() {
        let invalid_cases: [&[u8]; 4] = [
            &[0xFF],
            &[0xC3, 0x28],
            &[0xED, 0xA0, 0x80],       // UTF-8 encoded surrogate
            &[0xE2, 0x82],             // truncated 3-byte sequence
        ];
        for bytes in invalid_cases {
            assert!(std::str::from_utf8(bytes).is_err(), "{bytes:?}");
        }
    }

    #[test]
    fn parser_json_boundaries_and_malformed_no_panic() {
        assert!(json::parse(" \n\t{} \r").is_ok());
        assert_eq!(json::parse("[]").unwrap(), Json::Array(Vec::new()));
        assert_eq!(
            json::parse(r#""\ud83d\ude00""#).unwrap(),
            Json::String("\u{1F600}".to_string())
        );

        // BOM is not JSON whitespace: rejected without panicking.
        assert_protocol_err(json::parse("\u{feff}{}"), "json BOM");

        let deep_ok = format!("{}0{}", "[".repeat(64), "]".repeat(64));
        assert!(json::parse(&deep_ok).is_ok());
        let deep_open = format!("{}0", "[".repeat(64));
        assert_protocol_err(json::parse(&deep_open), "json unbalanced depth");

        let long_string = format!("\"{}\"", "a".repeat(64 * 1024));
        assert_eq!(
            json::parse(&long_string).unwrap().as_str().map(str::len),
            Some(64 * 1024)
        );
        let truncated_long = format!("\"{}", "a".repeat(4096));
        assert_protocol_err(json::parse(&truncated_long), "json truncated long string");

        let malformed = [
            "",
            "{",
            "[",
            r#"{"a""#,
            r#"{"a":"#,
            r#"{"a":1,}"#,
            "[1,2",
            r#""unterminated"#,
            r#""bad\"#,
            r#""\u12""#,
            r#""\ud800""#,
            r#""\udc00""#,
            r#""\ud83d\u0041""#,
            r#""\x""#,
            "\"\u{0001}\"",
            "tru",
            "fals",
            "nul",
            "-",
            "1.",
            "1e",
            "1e+",
            r#"{"a":1} x"#,
            "[1 2]",
            "[,]",
            "{,}",
            "{1:2}",
            "[1,]",
        ];
        for case in malformed {
            assert_protocol_err(json::parse(case), &format!("json malformed {case:?}"));
        }
    }

    #[test]
    fn parser_xml_boundaries_and_malformed_no_panic() {
        let root = xml::parse(
            r#"<?xml version="1.0"?><!-- c --><a x='1' y="2"><b/>text &amp; more</a>"#,
        )
        .unwrap();
        assert_eq!(root.name, "a");
        assert_eq!(root.attr("x"), Some("1"));
        assert_eq!(root.attr("y"), Some("2"));
        assert!(root.child("b").is_some());
        assert_eq!(root.text_trimmed(), "text & more");

        // BOM is not ASCII XML whitespace: rejected without panicking.
        assert_protocol_err(xml::parse("\u{feff}<a/>"), "xml BOM");

        let nested = format!("{}x{}", "<n>".repeat(64), "</n>".repeat(64));
        assert_eq!(xml::parse(&nested).unwrap().name, "n");
        let nested_open = "<n>".repeat(64);
        assert_protocol_err(xml::parse(&nested_open), "xml unclosed depth");

        let long_attr = format!("<a v=\"{}\"/>", "b".repeat(64 * 1024));
        assert_eq!(
            xml::parse(&long_attr).unwrap().attr("v").map(str::len),
            Some(64 * 1024)
        );
        let long_unterminated = format!("<a>{}", "<![CDATA[".repeat(1024));
        assert_protocol_err(xml::parse(&long_unterminated), "xml repeated CDATA");

        let malformed = [
            "",
            "<",
            "<a",
            "<a ",
            "<a x",
            "<a x=",
            "<a x=\"",
            "<a x='1",
            "<a>",
            "<a></a",
            "<a></b>",
            "<a><b></a>",
            "<a><!-- x",
            "<a><![CDATA[x",
            "<a><?pi",
            "<a>&amp",
            "<a>&bogus;</a>",
            "<a>&#x110000;</a>",
            "<a>&#xZZ;</a>",
            "<a/><b/>",
            "<a attr=unquoted/>",
            "<!-- unterminated",
            "<a><!",
            "<a></a >x",
        ];
        for case in malformed {
            assert_protocol_err(xml::parse(case), &format!("xml malformed {case:?}"));
        }
    }

    #[test]
    fn parser_dbc_boundaries_and_malformed_no_panic() {
        let valid = "VERSION \"\"\nBO_ 256 Msg: 8 ECU\n SG_ Sig : 0|8@1+ (1,0) [0|255] \"\" ECU\n";
        let db = dbc::DbcDatabase::parse(valid).unwrap();
        assert_eq!(db.messages.len(), 1);
        assert_eq!(db.messages[0].id, 256);
        assert_eq!(db.messages[0].signals[0].length, 8);

        // Oversized fields still parse without panicking.
        let long_name = "S".repeat(8 * 1024);
        let long_unit = "u".repeat(16 * 1024);
        let long_line = format!(
            "BO_ 100 Msg: 8 ECU\nSG_ {long_name} : 0|8@1+ (1,0) [0|1] \"{long_unit}\" ECU\n"
        );
        let db = dbc::DbcDatabase::parse(&long_line).unwrap();
        assert_eq!(db.messages[0].signals[0].name, long_name);
        assert_eq!(db.messages[0].signals[0].unit, long_unit);

        // BOM before BO_ is not stripped by dbc.rs; the line is ignored as an
        // unknown statement (empty database), no panic.
        let bom = dbc::DbcDatabase::parse("\u{feff}BO_ 100 Msg: 8 ECU\n").unwrap();
        assert!(bom.messages.is_empty());

        let malformed = [
            "SG_ Sig : 0|8@1+ (1,0) [0|1] \"\" ECU",
            "BO_",
            "BO_ abc Msg: 8 ECU",
            "BO_ 100: 8 ECU",
            "BO_ 100 Msg 8 ECU",
            "BO_ 100 Msg: x ECU",
            "BO_ 100 Msg: 8",
            "BO_ 100 Msg: 8 ECU EXTRA",
            "BO_ -1 Msg: 8 ECU",
            "BO_ 100 Msg: 8 ECU\nSG_",
            "BO_ 100 Msg: 8 ECU\nSG_ Sig 0|8@1+ (1,0) [0|1] \"\" ECU",
            "BO_ 100 Msg: 8 ECU\nSG_ Sig : 0|8@1 (1,0) [0|1] \"\" ECU",
            "BO_ 100 Msg: 8 ECU\nSG_ Sig : 0|8@1+x (1,0) [0|1] \"\" ECU",
            "BO_ 100 Msg: 8 ECU\nSG_ Sig : 0|8@2+ (1,0) [0|1] \"\" ECU",
            "BO_ 100 Msg: 8 ECU\nSG_ Sig : 0|8@1x (1,0) [0|1] \"\" ECU",
            "BO_ 100 Msg: 8 ECU\nSG_ Sig : 0|0@1+ (1,0) [0|1] \"\" ECU",
            "BO_ 100 Msg: 8 ECU\nSG_ Sig : 0|65@1+ (1,0) [0|1] \"\" ECU",
            "BO_ 100 Msg: 8 ECU\nSG_ Sig : @1+ (1,0) [0|1] \"\" ECU",
            "BO_ 100 Msg: 8 ECU\nSG_ Sig : 0@1+ (1,0) [0|1] \"\" ECU",
            "BO_ 100 Msg: 8 ECU\nSG_ Sig : x|8@1+ (1,0) [0|1] \"\" ECU",
            "BO_ 100 Msg: 8 ECU\nSG_ Sig : 0|8@1+ (1,0,2) [0|1] \"\" ECU",
            "BO_ 100 Msg: 8 ECU\nSG_ Sig : 0|8@1+ (1) [0|1] \"\" ECU",
            "BO_ 100 Msg: 8 ECU\nSG_ Sig : 0|8@1+ (NaN,0) [0|1] \"\" ECU",
            "BO_ 100 Msg: 8 ECU\nSG_ Sig : 0|8@1+ (1e309,0) [0|1] \"\" ECU",
            "BO_ 100 Msg: 8 ECU\nSG_ Sig : 0|8@1+ (1,0) [0|1|2] \"\" ECU",
            "BO_ 100 Msg: 8 ECU\nSG_ Sig : 0|8@1+ (1,0) [0|1] ECU",
            "BO_ 100 Msg: 8 ECU\nSG_ Sig : 99999999999999999999|8@1+ (1,0) [0|1] \"\" ECU",
        ];
        for case in malformed {
            assert_protocol_err(
                dbc::DbcDatabase::parse(case),
                &format!("dbc malformed {case:?}"),
            );
        }
    }

    #[test]
    fn parser_lbl_boundaries_and_malformed_no_panic() {
        let sample = "\u{feff}001,0,General\n001,1,Engine Speed,(G28)\nA001,0,Adaptation\nA001,1,Channel\nREDIRECT,target.LBL,AF,AG; comment\n";
        let parsed = lbl::LblFile::parse(sample).unwrap();
        assert_eq!(parsed.blocks.len(), 2);
        assert_eq!(parsed.block(1).unwrap().text(1), Some("Engine Speed"));
        assert_eq!(parsed.adaptation(1).unwrap().text(1), Some("Channel"));
        assert_eq!(parsed.redirects.len(), 1);
        assert_eq!(parsed.redirects[0].patterns, vec!["AF", "AG"]);

        // Per-line BOM stripping and tolerant mixed valid/malformed lines.
        let mixed = "001,0,General\n\u{feff}001,1,Field\n116,,Control Status\n2\n";
        let parsed = lbl::LblFile::parse(mixed).unwrap();
        assert_eq!(parsed.block(1).unwrap().text(1), Some("Field"));

        // Empty/comment-only label files are valid and empty.
        let empty = lbl::LblFile::parse("; only comment\n\n").unwrap();
        assert!(empty.blocks.is_empty() && empty.redirects.is_empty());

        // Oversized label text parses without panicking.
        let long_text = "x".repeat(64 * 1024);
        let long_lbl = format!("001,1,{long_text}\n");
        let parsed = lbl::LblFile::parse(&long_lbl).unwrap();
        assert_eq!(parsed.block(1).unwrap().text(1).map(str::len), Some(64 * 1024));

        let malformed = [
            "001,x,oops\n",
            "001\n",
            "001,1\n",
            "A01,xx,oops\n",
            "65536,0,overflow-block\n",
            "001,256,overflow-field\n",
            "REDIRECT\n",
            "REDIRECT,only-target.LBL\n",
            "REDIRECT,,pattern\n",
            "REDIRECT,target.LBL,,\n",
        ];
        for case in malformed {
            assert_protocol_err(lbl::LblFile::parse(case), &format!("lbl malformed {case:?}"));
        }
    }

    #[test]
    fn parser_odx_boundaries_and_malformed_no_panic() {
        const MINIMAL_ODX: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<ODX>
 <DIAG-LAYER-CONTAINER>
  <BASE-VARIANTS>
   <BASE-VARIANT ID="v.base"><SHORT-NAME>BASE</SHORT-NAME></BASE-VARIANT>
  </BASE-VARIANTS>
  <UNITS><UNIT ID="u.rpm"><SHORT-NAME>rpm</SHORT-NAME></UNIT></UNITS>
 </DIAG-LAYER-CONTAINER>
</ODX>"#;
        let db = OdxDatabase::parse(MINIMAL_ODX).unwrap();
        assert_eq!(db.ecu_name, "BASE");
        assert_eq!(db.variants().len(), 1);
        assert_eq!(db.variant_by_name("BASE").unwrap().id, "v.base");

        // Every proper character prefix of a valid ODX document is truncated.
        let chars: Vec<char> = MINIMAL_ODX.chars().collect();
        for end in 0..chars.len() {
            let prefix: String = chars[..end].iter().collect();
            assert_protocol_err(
                OdxDatabase::parse(&prefix),
                &format!("odx truncated at char {end}"),
            );
        }

        // BOM is rejected by the XML layer; no panic.
        assert_protocol_err(
            OdxDatabase::parse(&format!("\u{feff}{MINIMAL_ODX}")),
            "odx BOM",
        );

        let long_name = "N".repeat(16 * 1024);
        let long_odx = format!(
            "<ODX><DIAG-LAYER-CONTAINER><BASE-VARIANTS><BASE-VARIANT ID=\"v\"><SHORT-NAME>{long_name}</SHORT-NAME></BASE-VARIANT></BASE-VARIANTS></DIAG-LAYER-CONTAINER></ODX>"
        );
        assert_eq!(OdxDatabase::parse(&long_odx).unwrap().ecu_name, long_name);

        let nested = format!(
            "<ODX><DIAG-LAYER-CONTAINER>{}x{}</DIAG-LAYER-CONTAINER></ODX>",
            "<N>".repeat(64),
            "</N>".repeat(64)
        );
        assert!(OdxDatabase::parse(&nested).is_ok());

        let malformed = [
            "",
            "<ODX>",
            "<ODX></DIAG-LAYER-CONTAINER>",
            "<ODX><UNITS>",
            "<ODX>&bogus;</ODX>",
            "<ODX><BASE-VARIANTS></ODX>",
        ];
        for case in malformed {
            assert_protocol_err(OdxDatabase::parse(case), &format!("odx malformed {case:?}"));
        }
    }

    #[test]
    fn parser_ddt4all_ecu_boundaries_and_malformed_no_panic() {
        const MINIMAL_XML: &str = r#"<ECU>
  <Target Name="T">
    <CAN BaudRate="500000">
      <SendId><CANId Value="1824"/></SendId>
      <ReceiveId><CANId Value="1848"/></ReceiveId>
    </CAN>
  </Target>
  <Requests Endian="Big">
    <Request Name="ReadVin">
      <Sent><SentBytes>22 F1 90</SentBytes></Sent>
      <Received><DataItem Name="V" FirstByte="4"/></Received>
    </Request>
  </Requests>
  <Data Name="V"><Bytes count="17" ascii="1"/></Data>
</ECU>"#;
        let db = EcuDatabase::parse(MINIMAL_XML).unwrap();
        assert_eq!(db.meta.name, "T");
        assert_eq!(db.meta.send_id, Some(0x720));
        assert_eq!(db.meta.recv_id, Some(0x738));
        assert_eq!(db.requests.len(), 1);
        assert_eq!(db.data.len(), 1);

        // Every proper character prefix is truncated XML.
        let chars: Vec<char> = MINIMAL_XML.chars().collect();
        for end in 0..chars.len() {
            let prefix: String = chars[..end].iter().collect();
            assert_protocol_err(
                EcuDatabase::parse(&prefix),
                &format!("ddt4all xml truncated at char {end}"),
            );
        }

        assert_protocol_err(
            EcuDatabase::parse(&format!("\u{feff}{MINIMAL_XML}")),
            "ddt4all xml BOM",
        );
        let xml_malformed = [
            "",
            "<ECU>",
            "<ECU></Target>",
            "<ECU attr=unquoted/>",
            "<ECU>&bogus;</ECU>",
        ];
        for case in xml_malformed {
            assert_protocol_err(
                EcuDatabase::parse(case),
                &format!("ddt4all xml malformed {case:?}"),
            );
        }

        let nested_xml = format!(
            "<ECU><Target Name=\"T\"/>{}x{}</ECU>",
            "<Nested>".repeat(64),
            "</Nested>".repeat(64)
        );
        assert_eq!(EcuDatabase::parse(&nested_xml).unwrap().meta.name, "T");

        // JSON ECU path (ddt4all json.rs / from_json).
        const MINIMAL_JSON: &str = r#"{"ecuname":"T","obd":{"protocol":"CAN","send_id":"720","recv_id":"738"},"devices":[{"name":"Dev"}]}"#;
        let json_db = EcuDatabase::parse_json(MINIMAL_JSON).unwrap();
        assert_eq!(json_db.meta.name, "T");
        assert_eq!(json_db.meta.protocol, "CAN");
        assert_eq!(json_db.devices, vec!["Dev".to_string()]);

        let json_chars: Vec<char> = MINIMAL_JSON.chars().collect();
        for end in 0..json_chars.len() {
            let prefix: String = json_chars[..end].iter().collect();
            assert_protocol_err(
                EcuDatabase::parse_json(&prefix),
                &format!("ddt4all json truncated at char {end}"),
            );
        }
        for non_object in ["[]", "\"x\"", "1", "true", "null"] {
            assert_protocol_err(
                EcuDatabase::parse_json(non_object),
                &format!("ddt4all json non-object {non_object}"),
            );
        }
        assert_protocol_err(
            EcuDatabase::parse_json(&format!("\u{feff}{MINIMAL_JSON}")),
            "ddt4all json BOM",
        );
        let json_malformed = [
            "",
            "{",
            r#"{"ecuname":"T",}"#,
            r#"{"ecuname":"T" "obd":{}}"#,
            r#"{"ecuname":"\ud800"}"#,
            r#"{"ecuname":1} trailing"#,
        ];
        for case in json_malformed {
            assert_protocol_err(
                EcuDatabase::parse_json(case),
                &format!("ddt4all json malformed {case:?}"),
            );
        }

        let long_name = "E".repeat(32 * 1024);
        let long_json = format!(r#"{{"ecuname":"{long_name}","obd":{{"protocol":"CAN"}}}}"#);
        assert_eq!(
            EcuDatabase::parse_json(&long_json).unwrap().meta.name,
            long_name
        );
    }
}
