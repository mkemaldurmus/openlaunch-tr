//! Independent TP2.0 vector replay tests.
//!
//! Fixtures are exact copies of the two MIT-licensed `can_messages.csv`
//! vectors from `data/test_tools/elm_kline_doip/KWP2000-CAN/tests/can/tp20/`;
//! see `fixtures/tp20/NOTICE.md` for attribution, source hashes, and license.
//! All checks are software-only (`vehicle_verified: false`): these vectors
//! prove codec/state-machine behavior against the reference semantics, not
//! real VW ECU or TP2.0 hardware compatibility.

use openlaunch_core::tp20::{
    decode_frame, AckResult, StepResult, TesterCanIds, TesterSession, TesterState, Tp20CanFrame,
    Tp20Error, Tp20Frame, Tp20Timeout, MNT, MNTB, T_CT_AKTIV_MS, T_WAIT_MS, VEHICLE_VERIFIED,
};

const NORMAL_CSV: &str = include_str!("fixtures/tp20/01_normal_flow/can_messages.csv");
const DISCONNECT_CSV: &str = include_str!("fixtures/tp20/02_disconnecttest/can_messages.csv");
const NOTICE: &str = include_str!("fixtures/tp20/NOTICE.md");

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Sender {
    Tester,
    Ecu,
}

#[derive(Clone, Debug)]
struct VectorRow {
    can_id: u16,
    data: Vec<u8>,
    sender: Sender,
    description: String,
    frame: Tp20CanFrame,
}

fn parse_vector_csv(csv: &str) -> Vec<VectorRow> {
    let mut rows = Vec::new();
    for (line_index, raw) in csv.lines().enumerate() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with("CAN ID,") {
            continue;
        }
        let fields: Vec<&str> = line.split(',').collect();
        assert_eq!(
            fields.len(),
            5,
            "unexpected field count on line {}",
            line_index + 1
        );
        let can_id = u16::from_str_radix(fields[0].trim(), 16)
            .unwrap_or_else(|_| panic!("bad CAN ID on line {}", line_index + 1));
        let mut data = Vec::new();
        for token in fields[1].split_whitespace() {
            let byte = u8::from_str_radix(token, 16)
                .unwrap_or_else(|_| panic!("bad data byte {token:?} on line {}", line_index + 1));
            data.push(byte);
        }
        let sender = match fields[4].trim().to_ascii_lowercase().as_str() {
            "tester" => Sender::Tester,
            "ecu" => Sender::Ecu,
            other => panic!("unknown sender {other:?} on line {}", line_index + 1),
        };
        let frame = Tp20CanFrame::new(can_id, data.clone())
            .unwrap_or_else(|e| panic!("invalid vector frame on line {}: {e}", line_index + 1));
        rows.push(VectorRow {
            can_id,
            data,
            sender,
            description: fields[3].to_string(),
            frame,
        });
    }
    rows
}

/// Drive the shared setup + parameter exchange from rows 0..=3 of the normal
/// vector and assert the outbound frames match rows 2 and 3.
fn open_ready_session(rows: &[VectorRow]) -> TesterSession {
    let mut session = TesterSession::new(0x01);
    assert_eq!(session.setup_request().unwrap(), rows[0].frame);
    assert_eq!(rows[0].sender, Sender::Tester);
    assert_eq!(rows[0].can_id, 0x200);

    assert_eq!(rows[1].sender, Sender::Ecu);
    let step = session.on_frame(&rows[1].frame).unwrap();
    assert_eq!(rows[1].can_id, 0x201);
    assert_eq!(step.outbound, vec![rows[2].frame.clone()]);
    assert_eq!(rows[2].sender, Sender::Tester);
    assert!(step.message.is_none());
    assert!(step.ack.is_none());
    assert_eq!(session.state(), TesterState::AwaitingParametersResponse);

    assert_eq!(rows[3].sender, Sender::Ecu);
    let step = session.on_frame(&rows[3].frame).unwrap();
    assert_eq!(rows[3].can_id, 0x300);
    assert_eq!(step, StepResult::default());
    assert_eq!(session.state(), TesterState::Ready);
    session
}

#[test]
fn normal_flow_vector_replay() {
    let rows = parse_vector_csv(NORMAL_CSV);
    assert_eq!(rows.len(), 16);
    let verified = VEHICLE_VERIFIED;
    assert!(!verified);

    // Row 1: channel setup request.
    assert_eq!(rows[0].data, vec![0x01, 0xC0, 0x00, 0x10, 0x00, 0x03, 0x01]);
    let mut session = open_ready_session(&rows);

    // Setup response negotiated tester TX 0x740 / RX 0x300; parameters match
    // the response (block size 15, T1 0x8A, T3 0x4A).
    assert_eq!(
        session.can_ids().unwrap(),
        TesterCanIds {
            setup_request: 0x200,
            setup_response: 0x201,
            tester_tx: 0x740,
            tester_rx: 0x300,
        }
    );
    let params = session.negotiated_parameters().unwrap();
    assert_eq!(params.block_size, 0x0F);
    assert_eq!((params.t1, params.t2), (0x8A, 0xFF));
    assert_eq!((params.t3, params.t4), (0x4A, 0xFF));

    // Row 5: KWP startDiagnosticSession request (0x10 0x89) in one TP2.0
    // frame: 10 00 02 10 89.
    assert_eq!(rows[4].can_id, 0x740);
    assert_eq!(rows[4].data, vec![0x10, 0x00, 0x02, 0x10, 0x89]);
    assert!(rows[4].description.contains("startDiagnosticSession"));
    let sent = session.send_message(&[0x10, 0x89]).unwrap();
    assert_eq!(sent, vec![rows[4].frame.clone()]);

    // Row 6: ECU ACK B1 (sequence 1 acknowledges tester sequence 0).
    assert_eq!(rows[5].can_id, 0x300);
    assert_eq!(rows[5].data, vec![0xB1]);
    let step = session.on_frame(&rows[5].frame).unwrap();
    assert_eq!(
        step.ack,
        Some(AckResult {
            sequence: 1,
            ready: true
        })
    );
    assert!(step.outbound.is_empty());
    assert!(step.message.is_none());

    // Row 7: positive response 0x50 0x89; tester must answer with ACK B1.
    assert_eq!(rows[6].data, vec![0x10, 0x00, 0x02, 0x50, 0x89]);
    let step = session.on_frame(&rows[6].frame).unwrap();
    assert_eq!(step.outbound, vec![rows[7].frame.clone()]);
    assert_eq!(rows[7].can_id, 0x740);
    assert_eq!(rows[7].data, vec![0xB1]);
    let positive = step.message.expect("positive session response");
    assert_eq!(positive, vec![0x50, 0x89]);
    assert_eq!(positive[0], 0x10 + 0x40);
    assert_eq!(positive[1], 0x89);

    // Row 9: KWP readDataByLocalIdentifier request (0x21 0x01).
    assert_eq!(rows[8].can_id, 0x740);
    assert_eq!(rows[8].data, vec![0x11, 0x00, 0x02, 0x21, 0x01]);
    assert!(rows[8].description.contains("readDataByLocalIdentifier"));
    let sent = session.send_message(&[0x21, 0x01]).unwrap();
    assert_eq!(sent, vec![rows[8].frame.clone()]);

    // Row 10: ECU ACK B2.
    assert_eq!(rows[9].data, vec![0xB2]);
    let step = session.on_frame(&rows[9].frame).unwrap();
    assert_eq!(
        step.ack,
        Some(AckResult {
            sequence: 2,
            ready: true
        })
    );

    // Rows 11-14: 26-byte response split over 0x21/0x22/0x23 no-ACK frames
    // and a final 0x14 wait-ACK-last frame. Frames 11-13 need no reply.
    assert_eq!(rows[10].data[0], 0x21);
    assert_eq!(rows[11].data[0], 0x22);
    assert_eq!(rows[12].data[0], 0x23);
    assert_eq!(rows[13].data[0], 0x14);
    assert!(rows[10].description.contains("Length is 26 bytes"));
    for row in &rows[10..=12] {
        let step = session.on_frame(&row.frame).unwrap();
        assert_eq!(step, StepResult::default());
        assert_eq!(session.state(), TesterState::Ready);
    }
    let step = session.on_frame(&rows[13].frame).unwrap();
    assert_eq!(step.outbound, vec![rows[14].frame.clone()]);
    assert_eq!(rows[14].can_id, 0x740);
    assert_eq!(rows[14].data, vec![0xB5]);

    let response = step.message.expect("26-byte KWP response");
    assert_eq!(response.len(), 26);
    assert_eq!(
        response,
        vec![
            0x61, 0x01, 0x01, 0x00, 0x00, 0x27, 0x00, 0x00, 0x22, 0x00, 0x80, 0x1A, 0x32, 0x4B,
            0x25, 0x02, 0x7A, 0x25, 0x00, 0x00, 0x25, 0x00, 0x00, 0x25, 0x00, 0x00,
        ]
    );
    assert_eq!(response[0], 0x21 + 0x40);
    assert_eq!(response[1], 0x01);
    assert_eq!(response[2..].len(), 24);
    assert_eq!(rows[14].data, vec![0xB5]);

    // Row 16: tester disconnect A8.
    assert_eq!(rows[15].can_id, 0x740);
    assert_eq!(rows[15].data, vec![0xA8]);
    assert!(rows[15].description.contains("disconnect"));
    let disconnect = session.disconnect().unwrap();
    assert_eq!(disconnect, rows[15].frame);
    assert_eq!(session.state(), TesterState::Disconnected);

    assert_eq!(
        session.on_frame(&rows[14].frame),
        Err(Tp20Error::Disconnected)
    );
    assert!(matches!(
        session.send_message(&[0x3E]),
        Err(Tp20Error::InvalidState(_))
    ));
    assert!(matches!(
        session.disconnect(),
        Err(Tp20Error::InvalidState(_))
    ));
}

#[test]
fn disconnect_flow_vector_replay() {
    let rows = parse_vector_csv(DISCONNECT_CSV);
    assert_eq!(rows.len(), 6);

    let mut session = open_ready_session(&rows);

    // Row 5: startDiagnosticSession request; ACK is still pending.
    assert_eq!(rows[4].can_id, 0x740);
    assert_eq!(rows[4].data, vec![0x10, 0x00, 0x02, 0x10, 0x89]);
    let sent = session.send_message(&[0x10, 0x89]).unwrap();
    assert_eq!(sent, vec![rows[4].frame.clone()]);

    // Row 6: ECU sends 0xA8 on the tester RX CAN ID 0x300; the reference
    // test expects TP20DisconnectedException, mapped here to Disconnected.
    assert_eq!(rows[5].sender, Sender::Ecu);
    assert_eq!(rows[5].can_id, 0x300);
    assert_eq!(rows[5].data, vec![0xA8]);
    assert!(rows[5].description.contains("disconnect"));
    assert_eq!(
        session.on_frame(&rows[5].frame),
        Err(Tp20Error::Disconnected)
    );
    assert_eq!(session.state(), TesterState::Disconnected);
    assert!(matches!(
        session.send_message(&[0x10, 0x89]),
        Err(Tp20Error::InvalidState(_))
    ));
    assert!(matches!(
        session.disconnect(),
        Err(Tp20Error::InvalidState(_))
    ));
}

#[test]
fn retry_rnr_and_keepalive_vectors_are_deterministic() {
    let rows = parse_vector_csv(NORMAL_CSV);
    assert_eq!(rows.len(), 16);

    // ACK timeout: resend the exact row-4 data frame up to MNT times, then
    // close the channel on the 3rd timeout (reference TP2.0 §6.3.1).
    let mut session = open_ready_session(&rows);
    let sent = session.send_message(&[0x10, 0x89]).unwrap();
    assert_eq!(sent, vec![rows[4].frame.clone()]);
    for _ in 0..MNT {
        let retry = session.on_timeout(Tp20Timeout::Ack).unwrap();
        assert_eq!(retry, rows[4].frame);
    }
    assert_eq!(
        session.on_timeout(Tp20Timeout::Ack),
        Err(Tp20Error::RetryLimitExceeded {
            context: "ACK",
            count: MNT + 1,
            max: MNT,
        })
    );
    assert_eq!(session.state(), TesterState::Disconnected);

    // RNR (0x9?) requires T_WAIT_MS and closes after MNTB blocks.
    let mut session = open_ready_session(&rows);
    session.send_message(&[0x10, 0x89]).unwrap();
    for _ in 0..MNTB {
        let step = session
            .on_frame(&Tp20CanFrame::new(0x300, [0x91]).unwrap())
            .unwrap();
        assert_eq!(step.wait_ms, Some(T_WAIT_MS));
        assert!(step.outbound.is_empty());
    }
    assert_eq!(
        session.on_frame(&Tp20CanFrame::new(0x300, [0x91]).unwrap()),
        Err(Tp20Error::RnrLimitExceeded {
            count: MNTB + 1,
            max: MNTB,
        })
    );

    // Active keep-alive A3 on the negotiated tester TX CAN ID every 1000 ms,
    // and reply to an incoming channel test without changing state.
    let mut session = open_ready_session(&rows);
    assert_eq!(session.poll_keepalive(T_CT_AKTIV_MS - 1).unwrap(), None);
    let keepalive = session
        .poll_keepalive(1)
        .unwrap()
        .expect("keep-alive due at 1000 ms");
    assert_eq!(keepalive.can_id, 0x740);
    assert_eq!(keepalive.data, vec![0xA3]);
    let step = session
        .on_frame(&Tp20CanFrame::new(0x300, [0xA3]).unwrap())
        .unwrap();
    assert_eq!(step.outbound.len(), 1);
    assert_eq!(step.outbound[0].can_id, 0x740);
    assert_eq!(step.outbound[0].data, vec![0xA3]);
    assert_eq!(session.state(), TesterState::Ready);
}

#[test]
fn malformed_and_unknown_frames_are_explicit_errors() {
    let rows = parse_vector_csv(NORMAL_CSV);
    assert_eq!(rows.len(), 16);

    // Structural errors from the public decoder.
    assert_eq!(
        decode_frame(&[]),
        Err(Tp20Error::Malformed("empty tp2.0 frame"))
    );
    assert_eq!(
        decode_frame(&[0xFF]),
        Err(Tp20Error::UnknownFrame {
            first_byte: 0xFF,
            len: 1
        })
    );
    assert!(matches!(
        decode_frame(&[0x10]),
        Ok(Tp20Frame::Data(frame)) if frame.payload.is_empty()
    ));
    assert!(matches!(
        decode_frame(&[0xA8, 0x00]),
        Err(Tp20Error::Malformed(_))
    ));
    assert!(matches!(
        decode_frame(&[0xB1, 0x00]),
        Err(Tp20Error::Malformed(_))
    ));
    assert_eq!(
        decode_frame(&[0xA8]),
        Ok(Tp20Frame::Control(
            openlaunch_core::tp20::ControlFrame::Disconnect
        ))
    );

    // Negative setup response.
    let mut bad_setup = rows[1].frame.clone();
    bad_setup.data[1] = 0xD6;
    let mut session = TesterSession::new(0x01);
    assert_eq!(session.setup_request().unwrap(), rows[0].frame);
    assert_eq!(
        session.on_frame(&bad_setup),
        Err(Tp20Error::NegativeResponse(0xD6))
    );
    let wrong_id_setup = Tp20CanFrame::new(0x202, rows[1].data.clone()).unwrap();
    assert_eq!(
        session.on_frame(&wrong_id_setup),
        Err(Tp20Error::UnexpectedCanId {
            expected: 0x201,
            actual: 0x202
        })
    );

    // Open channel error paths.
    let mut session = open_ready_session(&rows);

    // Wrong CAN ID for a data/ACK frame.
    let wrong_id = Tp20CanFrame::new(0x740, vec![0x10, 0x00, 0x02, 0x10, 0x89]).unwrap();
    assert_eq!(
        session.on_frame(&wrong_id),
        Err(Tp20Error::UnexpectedCanId {
            expected: 0x300,
            actual: 0x740
        })
    );

    // Unknown opcode/frame on the negotiated RX ID.
    let unknown = Tp20CanFrame::new(0x300, vec![0xFF]).unwrap();
    assert_eq!(
        session.on_frame(&unknown),
        Err(Tp20Error::UnknownFrame {
            first_byte: 0xFF,
            len: 1
        })
    );

    // First data frame without the 2-byte length prefix.
    let missing_length = Tp20CanFrame::new(0x300, vec![0x10, 0x00]).unwrap();
    assert_eq!(
        session.on_frame(&missing_length),
        Err(Tp20Error::Malformed(
            "first data frame is missing its 2-byte length prefix"
        ))
    );

    // Last frame before the declared payload length is satisfied.
    let truncated_last = Tp20CanFrame::new(0x300, vec![0x10, 0x00, 0x05, 0x01, 0x02]).unwrap();
    assert_eq!(
        session.on_frame(&truncated_last),
        Err(Tp20Error::Malformed(
            "last data frame arrived before declared payload length"
        ))
    );

    // Sequence mismatch inside a multi-frame response (expected seq 1, got 2).
    let first_more = Tp20CanFrame::new(0x300, vec![0x20, 0x00, 0x05, 0x01, 0x02]).unwrap();
    assert_eq!(
        session.on_frame(&first_more).unwrap(),
        StepResult::default()
    );
    let skipped = Tp20CanFrame::new(0x300, vec![0x22, 0x03, 0x04]).unwrap();
    assert_eq!(
        session.on_frame(&skipped),
        Err(Tp20Error::SequenceMismatch {
            expected: 1,
            actual: 2
        })
    );

    // Stray ACK with no outgoing frame awaiting acknowledgment.
    let stray_ack = Tp20CanFrame::new(0x300, vec![0xB1]).unwrap();
    assert_eq!(
        session.on_frame(&stray_ack),
        Err(Tp20Error::UnexpectedFrame(
            "ACK received with no pending acknowledgment"
        ))
    );

    // Invalid local parameters are rejected when constructing a session.
    let bad_params = openlaunch_core::tp20::ChannelParameters {
        block_size: 0,
        ..Default::default()
    };
    assert!(TesterSession::with_local_parameters(0x01, bad_params).is_err());
}

#[test]
fn fixture_attribution_and_license_notice_present() {
    assert!(NOTICE.contains("Copyright (c) 2025 Elias"));
    assert!(NOTICE.contains("Copyright (c) 2021 Willem Melching"));
    assert!(NOTICE.contains("MIT License"));
    assert!(NOTICE.contains("01_normal_flow/can_messages.csv"));
    assert!(NOTICE.contains("02_disconnecttest/can_messages.csv"));
    let verified = VEHICLE_VERIFIED;
    assert!(!verified);
}
