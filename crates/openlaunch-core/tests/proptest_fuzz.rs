//! Property-based `0 panic` fuzz suite for ISO-TP, signal scaling/parsing and
//! the file-format parsers exposed by `openlaunch-core`.
//!
//! Every parser is called only through its public API. Malformed, truncated
//! and arbitrary inputs may return `Err`/`None`/a best-effort value, but must
//! never panic.

use std::io::{Read, Write};
use std::net::{Shutdown, TcpListener};
use std::time::Duration;

use openlaunch_core::brands::by_id;
use openlaunch_core::dbc::DbcDatabase;
use openlaunch_core::ddt4all::Ddt4allDb;
use openlaunch_core::ddt4all_ecu::EcuDatabase;
use openlaunch_core::doip::{
    DoipTransport, ecu_index_for_logical, logical_address_for_ecu,
};
use openlaunch_core::elm327::Elm327Server;
use openlaunch_core::equation::{Equation, evaluate, parse_torque_pid_csv};
use openlaunch_core::isotp::{
    FlowControl, Reassembler, TimedReassembler, TimedSender, decode_flow_control,
    decode_single_frame, encode_frames, encode_frames_fd, st_min_ms,
};
use openlaunch_core::json;
use openlaunch_core::kwp::{decode_kwp_frame, encode_kwp_frame};
use openlaunch_core::kwp1281::{
    SensorValue, encode_block, parse_block, parse_fault_codes, parse_group_values,
};
use openlaunch_core::lbl::LblFile;
use openlaunch_core::odx::OdxDatabase;
use openlaunch_core::sim::MockTransport;
use openlaunch_core::transport::Error;
use openlaunch_core::wican_profiles::{WicanExpression, WicanProfileFile, eval_wican_expr};
use openlaunch_core::x431::parse_x431;
use openlaunch_core::xml;
use proptest::prelude::*;

const SAMPLE_DBC: &str = r#"BO_ 256 EngineData: 8 ECM
 SG_ Rpm : 0|16@0+ (0.25,0) [0|16383.75] "rpm" ECM
 SG_ Temp : 16|8@0+ (1,-40) [-40|215] "degC" ECM
 SG_ Signed : 24|8@0- (0.5,0) [-64|63.5] "" ECM
"#;

const FUZZ_TOKENS: &[char] = &[
    '<', '>', '/', '=', '"', '\'', '{', '}', '[', ']', ':', ',', ';', ' ', '\n', '\r', '\t', '0',
    '1', '9', 'A', 'F', 'x', '+', '-', '*', '&', '|', '^', '.', '(', ')', '_', '?', '#', '\\',
    '%', '!',
];

/// Arbitrary bytes (0..=512) reinterpreted as lossy UTF-8, or a
/// syntax-heavy token soup (0..=128 chars) that reaches deeper into parsers.
fn fuzz_text() -> impl Strategy<Value = String> {
    let arbitrary = prop::collection::vec(any::<u8>(), 0..=512)
        .prop_map(|bytes| String::from_utf8_lossy(&bytes).into_owned());
    let token_soup = prop::collection::vec(
        prop_oneof![prop::sample::select(FUZZ_TOKENS), any::<char>()],
        0..=128,
    )
    .prop_map(|chars| chars.into_iter().collect::<String>());
    prop_oneof![3 => arbitrary, 2 => token_soup]
}

fn fuzz_bytes() -> impl Strategy<Value = Vec<u8>> {
    prop::collection::vec(any::<u8>(), 0..=512)
}

fn fuzz_frame_sequences() -> impl Strategy<Value = Vec<Vec<u8>>> {
    prop::collection::vec(prop::collection::vec(any::<u8>(), 0..=80), 0..=12)
}

/// A mock DoIP entity that reads the client's routing activation request and
/// replies with `server_bytes` before closing the connection.
fn exchange_with_doip_server(server_bytes: Vec<u8>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback listener");
    let addr = listener.local_addr().expect("loopback listener address");
    let server = std::thread::spawn(move || {
        if let Ok((mut stream, _)) = listener.accept() {
            let _ = stream.set_read_timeout(Some(Duration::from_millis(200)));
            let mut request = [0u8; 15];
            let mut got = 0usize;
            while got < request.len() {
                match stream.read(&mut request[got..]) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => got += n,
                }
            }
            let _ = stream.write_all(&server_bytes);
            let _ = stream.flush();
            let _ = stream.shutdown(Shutdown::Both);
        }
    });
    let brand = by_id("renault").expect("renault brand");
    let _ = DoipTransport::connect(&addr.to_string(), brand);
    server.join().expect("mock DoIP server thread must not panic");
}

// ---------------------------------------------------------------------------
// ISO-TP (classical + CAN FD + timeout helpers)
// ---------------------------------------------------------------------------

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn isotp_classical_roundtrip(payload in prop::collection::vec(any::<u8>(), 1..=4095)) {
        let frames = encode_frames(&payload).expect("non-empty <=4095 payload encodes");
        prop_assert!(frames.iter().all(|frame| !frame.is_empty() && frame.len() <= 8));

        let mut reassembler = Reassembler::new();
        let mut completed = None;
        for frame in &frames {
            if let Some(message) = reassembler.push(frame).expect("encoded frame reassembles") {
                prop_assert!(completed.is_none(), "message completed more than once");
                completed = Some(message);
            }
        }
        prop_assert_eq!(completed, Some(payload));
    }

    #[test]
    fn isotp_fd_roundtrip(payload in prop::collection::vec(any::<u8>(), 1..=4200)) {
        let frames = encode_frames_fd(&payload).expect("non-empty payload encodes as CAN FD");
        prop_assert!(frames.iter().all(|frame| !frame.is_empty() && frame.len() <= 64));

        let mut reassembler = Reassembler::new();
        let mut completed = None;
        for frame in &frames {
            if let Some(message) = reassembler.push(frame).expect("encoded FD frame reassembles") {
                prop_assert!(completed.is_none(), "message completed more than once");
                completed = Some(message);
            }
        }
        prop_assert_eq!(completed, Some(payload));
    }

    #[test]
    fn isotp_reassembler_arbitrary_frames_never_panic(frames in fuzz_frame_sequences()) {
        let mut reassembler = Reassembler::new();
        for frame in &frames {
            let _ = reassembler.push(frame);
            let _ = decode_single_frame(frame);
            let _ = decode_flow_control(frame);
            if let Some(&first) = frame.first() {
                let _ = st_min_ms(first);
            }
        }
    }

    #[test]
    fn isotp_timed_helpers_arbitrary_events_never_panic(
        timeout_ms in 0u64..=10_000,
        payload_len in 0usize..=4095,
        events in prop::collection::vec(
            (any::<u8>(), any::<u8>(), any::<u8>(), any::<u8>(), 0u64..=1_000_000),
            0..=24,
        ),
    ) {
        let mut sender = TimedSender::new(payload_len, 0, timeout_ms);
        let mut receiver = TimedReassembler::new(timeout_ms);
        for (kind, a, b, c, now_ms) in events {
            match kind % 4 {
                0 => {
                    let fc = FlowControl {
                        status: a % 4,
                        block_size: b,
                        st_min: c,
                    };
                    let _ = sender.on_flow_control(&fc, now_ms);
                }
                1 => {
                    let _ = sender.on_consecutive_frame_sent(now_ms);
                }
                2 => {
                    let _ = sender.poll(now_ms);
                }
                _ => {}
            }
            let _ = sender.state();
            let _ = sender.deadline_ms();
            let _ = sender.st_min_ms();

            let frame = match kind % 3 {
                0 => vec![a, b, c],
                1 => vec![0x10 | (a & 0x0F), b, c, a, b, c, a, b],
                _ => vec![0x20 | (a & 0x0F), b, c, a],
            };
            let _ = receiver.push_frame(&frame, now_ms);
            let _ = receiver.poll_timeout(now_ms);
            let _ = receiver.first_chunk();
            let _ = receiver.is_receiving();
        }
    }
}

#[test]
fn isotp_rejects_empty_and_oversize_where_documented() {
    assert!(encode_frames(&[]).is_err());
    assert!(encode_frames(&vec![0u8; 4096]).is_err());
    assert!(encode_frames_fd(&[]).is_err());
    // CAN FD uses the 32-bit escape length above 4095 bytes.
    let large = vec![0x5A; 4200];
    let frames = encode_frames_fd(&large).expect("FD escape length supports >4095 bytes");
    assert_eq!(frames[0][0], 0x10);
    assert_eq!(frames[0][1], 0x00);
    let mut reassembler = Reassembler::new();
    let mut completed = None;
    for frame in &frames {
        if let Some(message) = reassembler.push(frame).expect("large FD frames reassemble") {
            completed = Some(message);
        }
    }
    assert_eq!(completed, Some(large));
}

// ---------------------------------------------------------------------------
// Parser fuzzing (all public parser entry points, arbitrary text/bytes)
// ---------------------------------------------------------------------------

proptest! {
    #![proptest_config(ProptestConfig::with_cases(96))]

    #[test]
    fn json_parser_never_panics_on_arbitrary_text(text in fuzz_text()) {
        let _ = json::parse(&text);
    }

    #[test]
    fn xml_parser_never_panics_on_arbitrary_text(text in fuzz_text()) {
        let _ = xml::parse(&text);
    }

    #[test]
    fn odx_parser_never_panics_on_arbitrary_text(text in fuzz_text()) {
        let _ = OdxDatabase::parse(&text);
    }

    #[test]
    fn dbc_parser_never_panics_on_arbitrary_text(text in fuzz_text()) {
        let _ = DbcDatabase::parse(&text);
    }

    #[test]
    fn lbl_parser_never_panics_on_arbitrary_text(text in fuzz_text()) {
        let _ = LblFile::parse(&text);
    }

    #[test]
    fn ddt4all_ecu_xml_parser_never_panics_on_arbitrary_text(text in fuzz_text()) {
        let _ = EcuDatabase::parse(&text);
    }

    #[test]
    fn ddt4all_ecu_json_parser_never_panics_on_arbitrary_text(text in fuzz_text()) {
        let _ = EcuDatabase::parse_json(&text);
    }

    #[test]
    fn ddt4all_project_parser_never_panics_on_arbitrary_text(text in fuzz_text()) {
        let _ = Ddt4allDb::parse(&text);
    }

    #[test]
    fn wican_profile_parser_never_panics_on_arbitrary_text(text in fuzz_text()) {
        let _ = WicanProfileFile::parse_json(&text);
    }

    #[test]
    fn wican_expression_parser_never_panics_on_arbitrary_text(text in fuzz_text()) {
        let _ = WicanExpression::parse(&text);
    }

    #[test]
    fn equation_parser_never_panics_on_arbitrary_text(text in fuzz_text()) {
        let _ = Equation::parse(&text);
    }

    #[test]
    fn torque_csv_parser_never_panics_on_arbitrary_text(text in fuzz_text()) {
        let _ = parse_torque_pid_csv(&text);
    }

    #[test]
    fn x431_parser_never_panics_on_arbitrary_bytes(bytes in fuzz_bytes()) {
        let _ = parse_x431(&bytes);
    }

    #[test]
    fn elm327_command_handler_never_panics_on_arbitrary_text(text in fuzz_text()) {
        let brand = by_id("renault").expect("renault brand");
        let mut server = Elm327Server::new(MockTransport::new(brand));
        let _ = server.handle_line(&text);
    }

    #[test]
    fn kwp_frame_codec_handles_arbitrary_bytes_and_roundtrips(
        bytes in fuzz_bytes(),
        payload in prop::collection::vec(any::<u8>(), 0..=300),
        target in any::<u8>(),
        source in any::<u8>(),
    ) {
        let _ = decode_kwp_frame(&bytes);
        match encode_kwp_frame(target, source, &payload) {
            Ok(encoded) => {
                let (decoded_target, decoded_source, decoded_payload) =
                    decode_kwp_frame(&encoded).expect("encoded KWP frame must decode");
                prop_assert_eq!((decoded_target, decoded_source), (target, source));
                prop_assert_eq!(decoded_payload, payload);
            }
            Err(Error::Protocol(_)) => {
                prop_assert!(
                    payload.is_empty() || payload.len() > 255,
                    "unexpected KWP encode error for payload length {}",
                    payload.len()
                );
            }
            Err(other) => prop_assert!(false, "unexpected KWP encode error: {other}"),
        }
    }

    #[test]
    fn kwp1281_codecs_handle_arbitrary_bytes_and_roundtrip(
        bytes in fuzz_bytes(),
        body in prop::collection::vec(any::<u8>(), 0..=300),
        counter in any::<u8>(),
        title in any::<u8>(),
        sensor_type in any::<u8>(),
        a in any::<u8>(),
        b in any::<u8>(),
    ) {
        let _ = parse_block(&bytes);
        let _ = parse_fault_codes(&bytes);
        if let Ok(values) = parse_group_values(&bytes) {
            for value in values {
                let _ = value.decode();
            }
        }
        let _ = SensorValue { sensor_type, a, b }.decode();

        match encode_block(counter, title, &body) {
            Ok(encoded) => {
                let block = parse_block(&encoded).expect("encoded KWP1281 block must parse");
                prop_assert_eq!(block.counter, counter);
                prop_assert_eq!(block.title, title);
                prop_assert_eq!(encoded.len(), body.len() + 4);
                prop_assert_eq!(block.body, body);
            }
            Err(Error::Protocol(_)) => {
                prop_assert!(body.len() > 252, "unexpected KWP1281 encode error");
            }
            Err(other) => prop_assert!(false, "unexpected KWP1281 encode error: {other}"),
        }
    }

    #[test]
    fn doip_logical_mapping_never_panics(logical in any::<u16>()) {
        let brand = by_id("renault").expect("renault brand");
        if let Some(index) = ecu_index_for_logical(brand, logical) {
            prop_assert_eq!(logical_address_for_ecu(brand, index), Some(logical));
        }
    }
}

// ---------------------------------------------------------------------------
// Scaling / signal math
// ---------------------------------------------------------------------------

proptest! {
    #![proptest_config(ProptestConfig::with_cases(96))]

    #[test]
    fn equation_linear_scaling_matches_reference(
        high in any::<u8>(),
        low in any::<u8>(),
        scale_centi in 1u32..=10_000,
        offset in -1000i32..=1000,
    ) {
        let scale = scale_centi as f64 / 100.0;
        let expr = format!("(A*256+B)*{scale}{offset:+}");
        let got = evaluate(&expr, &[high, low])
            .expect("generated linear equation must parse and evaluate");
        let raw = u16::from_be_bytes([high, low]) as f64;
        let expected = raw * scale + offset as f64;
        let tolerance = expected.abs().max(1.0) * 1e-9;
        prop_assert!(
            (got - expected).abs() <= tolerance,
            "expr {expr}: got {got}, expected {expected}"
        );
    }

    #[test]
    fn equation_division_by_zero_is_protocol_error(a in any::<u8>(), b in any::<u8>()) {
        let result = evaluate("A/(B-B)", &[a, b]);
        prop_assert!(
            matches!(result, Err(Error::Protocol(_))),
            "unexpected result: {result:?}"
        );
    }

    #[test]
    fn dbc_scaled_signal_decoding_matches_reference(
        b0 in any::<u8>(),
        b1 in any::<u8>(),
        b2 in any::<u8>(),
        b3 in any::<u8>(),
    ) {
        let db = DbcDatabase::parse(SAMPLE_DBC).expect("sample DBC parses");
        let message = db.message_by_id(256).expect("message 256 exists");
        let readings = message
            .decode(&[b0, b1, b2, b3, 0, 0, 0, 0])
            .expect("8-byte payload decodes");
        prop_assert_eq!(readings.len(), 3);

        let rpm_raw = u16::from_le_bytes([b0, b1]) as i64;
        prop_assert_eq!(readings[0].raw, rpm_raw);
        prop_assert_eq!(readings[0].value, rpm_raw as f64 * 0.25);
        prop_assert_eq!(readings[0].unit.as_str(), "rpm");

        prop_assert_eq!(readings[1].raw, b2 as i64);
        prop_assert_eq!(readings[1].value, b2 as f64 - 40.0);
        prop_assert_eq!(readings[1].unit.as_str(), "degC");

        let signed_raw = (b3 as i8) as i64;
        prop_assert_eq!(readings[2].raw, signed_raw);
        prop_assert_eq!(readings[2].value, signed_raw as f64 * 0.5);
    }

    #[test]
    fn dbc_decode_arbitrary_payloads_never_panics(
        bytes in prop::collection::vec(any::<u8>(), 0..=64)
    ) {
        let db = DbcDatabase::parse(SAMPLE_DBC).expect("sample DBC parses");
        let message = db.message_by_id(256).expect("message 256 exists");
        let _ = message.decode(&bytes);
    }

    #[test]
    fn wican_expression_linear_scaling_matches_reference(
        high in any::<u8>(),
        low in any::<u8>(),
        scale_centi in 1u32..=10_000,
        offset in -1000i32..=1000,
    ) {
        let scale = scale_centi as f64 / 100.0;
        let expr = format!("[B0:B1]*{scale}{offset:+}");
        let got = eval_wican_expr(&expr, &[high, low])
            .expect("generated WiCAN expression must parse and evaluate");
        let raw = u16::from_be_bytes([high, low]) as f64;
        let expected = raw * scale + offset as f64;
        let tolerance = expected.abs().max(1.0) * 1e-9;
        prop_assert!(
            (got - expected).abs() <= tolerance,
            "expr {expr}: got {got}, expected {expected}"
        );
    }

    #[test]
    fn wican_signed_byte_and_bit_extraction(
        byte in any::<u8>(),
        bit in 0u8..8,
    ) {
        let signed = eval_wican_expr("S0", &[byte]).expect("S0 evaluates");
        prop_assert_eq!(signed, (byte as i8) as f64);

        let bit_expr = format!("B0:{bit}");
        let extracted = eval_wican_expr(&bit_expr, &[byte]).expect("bit expression evaluates");
        prop_assert_eq!(extracted, ((byte >> bit) & 1) as f64);
    }

    #[test]
    fn wican_division_by_zero_is_protocol_error(a in any::<u8>(), b in any::<u8>()) {
        let result = eval_wican_expr("B0/(B1-B1)", &[a, b]);
        prop_assert!(
            matches!(result, Err(Error::Protocol(_))),
            "unexpected result: {result:?}"
        );
    }
}

// ---------------------------------------------------------------------------
// DoIP transport packet parser (network-coupled, loopback mock entity)
// ---------------------------------------------------------------------------

fn doip_server_bytes() -> impl Strategy<Value = Vec<u8>> {
    let raw = prop::collection::vec(any::<u8>(), 0..=128);
    let framed = (any::<u16>(), prop::collection::vec(any::<u8>(), 0..=128)).prop_map(
        |(msg_type, payload)| {
            let mut bytes = Vec::with_capacity(8 + payload.len());
            // ISO 13400-2 header: version 0x02, inverse 0xFD, 16-bit type,
            // 32-bit big-endian payload length, then payload.
            bytes.extend_from_slice(&[0x02, 0xFD]);
            bytes.extend_from_slice(&msg_type.to_be_bytes());
            bytes.extend_from_slice(&(payload.len() as u32).to_be_bytes());
            bytes.extend_from_slice(&payload);
            bytes
        },
    );
    prop_oneof![1 => raw, 3 => framed]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(24))]

    #[test]
    fn doip_transport_connect_handles_arbitrary_server_bytes_without_panic(
        server_bytes in doip_server_bytes()
    ) {
        exchange_with_doip_server(server_bytes);
    }
}

// ---------------------------------------------------------------------------
// backup_guard JSON round-trip / tamper rejection (WP12)
// ---------------------------------------------------------------------------

fn encode_hex_bytes(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn backup_guard_record_json_roundtrip_and_checksum(
        old_data in prop::collection::vec(any::<u8>(), 1..=32),
        new_data in prop::collection::vec(any::<u8>(), 1..=32),
        did in any::<u16>(),
        request_id in 1u32..=0x1FFF_FFFF,
        ecu_index in any::<u32>(),
        created_utc in 0u64..=4_000_000_000,
    ) {
        use openlaunch_core::backup_guard::{BackupRecord, BACKUP_VERSION, SOURCE_READ_BEFORE_WRITE};

        let mut record = BackupRecord {
            version: BACKUP_VERSION,
            created_utc,
            brand: "renault".to_string(),
            ecu_name: "Engine".to_string(),
            ecu_index,
            request_id,
            vin: "VF112345678901234".to_string(),
            did,
            old_hex: encode_hex_bytes(&old_data),
            new_hex: encode_hex_bytes(&new_data),
            sha256: String::new(),
            vehicle_verified: false,
            source: SOURCE_READ_BEFORE_WRITE.to_string(),
            backup_path: None,
        };
        record.sha256 = record.compute_checksum();
        prop_assert!(!record.vehicle_verified);
        prop_assert_eq!(record.old_bytes().unwrap(), old_data.clone());
        prop_assert_eq!(record.new_bytes().unwrap(), new_data.clone());

        let json_text = record.to_json();
        let parsed = BackupRecord::from_json(&json_text).expect("valid backup JSON parses");
        prop_assert_eq!(&parsed, &record);
        prop_assert!(parsed.validate().is_ok());

        // Tampering with old_hex must invalidate the SHA-256 checksum.
        let mut tampered = json_text.clone();
        if let Some(pos) = tampered.find("\"old_hex\":\"") {
            let hex_start = pos + "\"old_hex\":\"".len();
            let ch = tampered.as_bytes()[hex_start];
            let replacement = if ch == b'0' { '1' } else { '0' };
            tampered.replace_range(hex_start..hex_start + 1, &replacement.to_string());
            prop_assert!(BackupRecord::from_json(&tampered).is_err());
        }
        // Malformed / truncated JSON never panics.
        let _ = BackupRecord::from_json(&json_text[..json_text.len() / 2]);
    }
}
