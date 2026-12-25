//! Real-trace regression vectors (sanitized fixtures from recorded CAN logs).
//!
//! Fixture provenance (raw data stays read-only and untouched under `data/`):
//!
//! * `fixtures/real_traces/fiat_abs_29bit.candump` — 10 RX frames from
//!   `data/global/talking-with-cars/can_logs/test_bf_abs_ecu_filtered.log`
//!   (Fiat 29-bit ABS responses `0x18DAF128` == normal-fixed swap of
//!   `0x18DA28F1`; DIDs 0x0880 and 0x088B are complete single frames).
//! * `fixtures/real_traces/vw_uds_0x27.candump` — first session and
//!   SecurityAccess level `0x03` seed request/response pairs from
//!   `data/global/talking-with-cars/can_logs/test_kwp_713_seeds.log`
//!   (`0x713` -> `0x77D`); the recorded 4-byte seed is replaced with the
//!   sanitized value `A0 00 00 00`.
//! * `fixtures/real_traces/fiat_common_ids.candump` — all 44 frames from
//!   `data/global/talking-with-cars/can_logs/test_kwp_readByCommonID.log`
//!   (`0x7E0` -> `0x7E8`, multiple `0x22` DIDs; no VIN/secrets present).
//!
//! Fixture timestamps are synthetic order markers because the source
//! talking-with-cars logs carry no timestamps. These tests replay only
//! recorded/sanitized frames through public `UdsClient`/`Transport` APIs and
//! never touch the network or upstream data files.

use std::collections::{BTreeMap, VecDeque};

use openlaunch_core::isotp::{decode_single_frame, encode_single_frame};
use openlaunch_core::transport::{Error, Frame, Result, SafetyMode, Transport};
use openlaunch_core::uds::UdsClient;

const FIAT_ABS_FIXTURE: &str = include_str!("fixtures/real_traces/fiat_abs_29bit.candump");
const VW_UDS_FIXTURE: &str = include_str!("fixtures/real_traces/vw_uds_0x27.candump");
const FIAT_COMMON_FIXTURE: &str = include_str!("fixtures/real_traces/fiat_common_ids.candump");

/// Parse canonical `candump -L` lines `(ts) iface ID#DATA` into CAN frames.
fn parse_candump(text: &str) -> Vec<Frame> {
    let mut frames = Vec::new();
    for (idx, raw) in text.lines().enumerate() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut tokens = line.split_whitespace();
        let ts = tokens.next().unwrap_or("");
        assert!(
            ts.starts_with('(') && ts.ends_with(')'),
            "line {}: bad timestamp in {line:?}",
            idx + 1
        );
        assert_eq!(tokens.next(), Some("can0"), "line {}", idx + 1);
        let frame_token = tokens
            .next()
            .unwrap_or_else(|| panic!("line {}: missing frame", idx + 1));
        assert!(tokens.next().is_none(), "line {}: trailing tokens", idx + 1);
        let (id_hex, data_hex) = frame_token
            .split_once('#')
            .unwrap_or_else(|| panic!("line {}: missing '#' in {frame_token:?}", idx + 1));
        assert!(!id_hex.is_empty(), "line {}: empty CAN id", idx + 1);
        assert!(
            data_hex.len() % 2 == 0,
            "line {}: odd hex data length",
            idx + 1
        );
        let id = u32::from_str_radix(id_hex, 16)
            .unwrap_or_else(|_| panic!("line {}: invalid CAN id {id_hex:?}", idx + 1));
        let mut data = Vec::with_capacity(data_hex.len() / 2);
        for pair in data_hex.as_bytes().chunks(2) {
            let s = std::str::from_utf8(pair).expect("ASCII hex pair");
            data.push(
                u8::from_str_radix(s, 16)
                    .unwrap_or_else(|_| panic!("line {}: invalid data byte {s:?}", idx + 1)),
            );
        }
        frames.push(Frame::for_id(id, data));
    }
    frames
}

/// Transport that records sent frames and releases scripted RX frames in
/// order; `drain_rx` stays the default no-op so queued responses survive the
/// client's pre-request drain.
struct ReplayTransport {
    responses: VecDeque<Frame>,
    sent: Vec<Frame>,
}

impl ReplayTransport {
    fn new(responses: impl IntoIterator<Item = Frame>) -> Self {
        ReplayTransport {
            responses: responses.into_iter().collect(),
            sent: Vec::new(),
        }
    }
}

impl Transport for ReplayTransport {
    fn send(&mut self, frame: &Frame) -> Result<()> {
        self.sent.push(frame.clone());
        Ok(())
    }

    fn recv(&mut self) -> Result<Option<Frame>> {
        Ok(self.responses.pop_front())
    }
}

/// Recorded-style padded classical ISO-TP single frame for synthetic
/// accept/negative replies (the fixture frames themselves come from traces).
fn sf_frame(id: u32, payload: &[u8]) -> Frame {
    let mut data = encode_single_frame(payload).expect("single frame payload <= 7 bytes");
    data.resize(8, 0xAA);
    Frame::for_id(id, data)
}

fn pair_request_responses(frames: &[Frame]) -> Vec<(Frame, Option<Frame>)> {
    let mut pairs = Vec::new();
    let mut pending: Option<Frame> = None;
    for frame in frames {
        if frame.id == 0x7E0 && !frame.extended {
            if let Some(req) = pending.take() {
                pairs.push((req, None));
            }
            pending = Some(frame.clone());
        } else if frame.id == 0x7E8 && !frame.extended {
            if let Some(req) = pending.take() {
                pairs.push((req, Some(frame.clone())));
            }
        } else {
            panic!("unexpected id 0x{:X} in fiat_common fixture", frame.id);
        }
    }
    if let Some(req) = pending.take() {
        pairs.push((req, None));
    }
    pairs
}

#[test]
fn fiat_abs_29bit_fixture_and_response_filter() {
    let frames = parse_candump(FIAT_ABS_FIXTURE);
    assert_eq!(frames.len(), 10);
    assert!(frames.iter().all(|f| f.id == 0x18DAF128 && f.extended));

    let f0880 = frames
        .iter()
        .find(|f| f.data.get(1..4) == Some(&[0x62, 0x08, 0x80][..]))
        .expect("DID 0x0880 response present")
        .clone();
    let f088b = frames
        .iter()
        .find(|f| f.data.get(1..4) == Some(&[0x62, 0x08, 0x8B][..]))
        .expect("DID 0x088B response present")
        .clone();
    assert_eq!(
        decode_single_frame(&f0880.data).unwrap(),
        vec![0x62, 0x08, 0x80, 0x00, 0x00]
    );
    // 0x088B value bytes are 10 10 in the recorded trace.
    assert_eq!(
        decode_single_frame(&f088b.data).unwrap(),
        vec![0x62, 0x08, 0x8B, 0x10, 0x10]
    );

    // A 0x18DAF110 frame (the 0x18DA10F1/0x18DAF110 Fiat pair) must not be
    // accepted as the response to request 0x18DA28F1; the UDS client ignores
    // it, waits, and then consumes the correctly addressed 0x18DAF128 reply.
    let decoy = Frame::extended(0x18DAF110, f0880.data.clone());
    let mut transport = ReplayTransport::new([decoy, f0880.clone(), f088b.clone()]);
    let mut client = UdsClient::new(&mut transport, SafetyMode::RealReadOnly);
    assert_eq!(
        client.read_did(0x18DA28F1, 0x0880).unwrap(),
        vec![0x00, 0x00]
    );
    assert_eq!(
        client.read_did(0x18DA28F1, 0x088B).unwrap(),
        vec![0x10, 0x10]
    );
    assert_eq!(transport.sent.len(), 2);
    assert!(transport
        .sent
        .iter()
        .all(|f| f.id == 0x18DA28F1 && f.extended));
    assert_eq!(
        transport.sent[0].data,
        encode_single_frame(&[0x22, 0x08, 0x80]).unwrap()
    );
    assert_eq!(
        transport.sent[1].data,
        encode_single_frame(&[0x22, 0x08, 0x8B]).unwrap()
    );
    assert!(transport.responses.is_empty());

    // With only the wrong responder id queued, the request times out instead
    // of accepting a frame from the unrelated 0x18DAF110 responder.
    let mut wrong = ReplayTransport::new([Frame::extended(0x18DAF110, f0880.data.clone())]);
    let mut client = UdsClient::new(&mut wrong, SafetyMode::RealReadOnly);
    let err = client.read_did(0x18DA28F1, 0x0880).unwrap_err();
    assert!(matches!(err, Error::Timeout), "{err:?}");
}

#[test]
fn vw_uds_0x27_seed_sanitized_and_negative_response() {
    let frames = parse_candump(VW_UDS_FIXTURE);
    assert_eq!(frames.len(), 4);
    assert_eq!(
        frames
            .iter()
            .map(|f| (f.id, f.extended))
            .collect::<Vec<_>>(),
        vec![
            (0x713, false),
            (0x77D, false),
            (0x713, false),
            (0x77D, false)
        ]
    );
    assert_eq!(
        frames[0].data,
        vec![0x02, 0x10, 0x03, 0x00, 0x00, 0x00, 0x00, 0x00]
    );
    assert_eq!(
        frames[2].data,
        vec![0x02, 0x27, 0x03, 0x00, 0x00, 0x00, 0x00, 0x00]
    );

    // The trace seed bytes are sanitized to A0 00 00 00 and the original
    // recorded seed must not appear anywhere in the tracked fixture.
    let seed_payload = decode_single_frame(&frames[3].data).unwrap();
    assert_eq!(seed_payload, vec![0x67, 0x03, 0xA0, 0x00, 0x00, 0x00]);
    assert_eq!(&seed_payload[2..], &[0xA0, 0x00, 0x00, 0x00]);
    assert!(!VW_UDS_FIXTURE.to_ascii_uppercase().contains("8C5F76"));

    // Positive SecurityAccess level 0x03 flow: extended session -> 0x27 0x03
    // seed (sanitized) -> 0x27 0x04 key -> positive 0x67 0x04 acknowledgement.
    let key_ack = sf_frame(0x77D, &[0x67, 0x04]);
    let mut transport = ReplayTransport::new([frames[1].clone(), frames[3].clone(), key_ack]);
    let mut client = UdsClient::new(&mut transport, SafetyMode::Simulation);
    // The recorded KWP-on-CAN pair is 0x713 -> 0x77D (not the UDS +8 default).
    client.set_response_id(0x713, 0x77D);
    client.diagnostic_session_control(0x713, 0x03).unwrap();
    let mut seen_seed = Vec::new();
    client
        .security_access(0x713, 0x03, |seed| {
            seen_seed = seed.to_vec();
            vec![0x11, 0x22, 0x33, 0x44]
        })
        .unwrap();
    assert_eq!(seen_seed, vec![0xA0, 0x00, 0x00, 0x00]);
    assert_eq!(transport.sent.len(), 3);
    assert!(transport.sent.iter().all(|f| f.id == 0x713 && !f.extended));
    assert_eq!(
        transport.sent[0].data,
        encode_single_frame(&[0x10, 0x03]).unwrap()
    );
    assert_eq!(
        transport.sent[1].data,
        encode_single_frame(&[0x27, 0x03]).unwrap()
    );
    assert_eq!(
        transport.sent[2].data,
        encode_single_frame(&[0x27, 0x04, 0x11, 0x22, 0x33, 0x44]).unwrap()
    );
    assert!(transport.responses.is_empty());

    // Negative response to the key frame: invalidKey (0x35) surfaces as
    // Error::Nrc after the key was sent.
    let nrc_invalid_key = sf_frame(0x77D, &[0x7F, 0x27, 0x35]);
    let mut transport =
        ReplayTransport::new([frames[1].clone(), frames[3].clone(), nrc_invalid_key]);
    let mut client = UdsClient::new(&mut transport, SafetyMode::Simulation);
    client.set_response_id(0x713, 0x77D);
    client.diagnostic_session_control(0x713, 0x03).unwrap();
    let err = client
        .security_access(0x713, 0x03, |_| vec![0x01, 0x02, 0x03, 0x04])
        .unwrap_err();
    assert_eq!(
        err,
        Error::Nrc {
            service: 0x27,
            code: 0x35
        }
    );
    assert_eq!(transport.sent.len(), 3);
    assert_eq!(transport.sent[2].data[2], 0x04);

    // Negative response to the seed request: requiredTimeDelayNotExpired
    // (0x37) surfaces as Error::Nrc and the key deriver is never invoked.
    let nrc_delay = sf_frame(0x77D, &[0x7F, 0x27, 0x37]);
    let mut transport = ReplayTransport::new([frames[1].clone(), nrc_delay]);
    let mut client = UdsClient::new(&mut transport, SafetyMode::Simulation);
    client.set_response_id(0x713, 0x77D);
    client.diagnostic_session_control(0x713, 0x03).unwrap();
    let mut derived = false;
    let err = client
        .security_access(0x713, 0x03, |_| {
            derived = true;
            vec![0x01, 0x02, 0x03, 0x04]
        })
        .unwrap_err();
    assert_eq!(
        err,
        Error::Nrc {
            service: 0x27,
            code: 0x37
        }
    );
    assert!(
        !derived,
        "key deriver must not run on a rejected seed request"
    );
    assert_eq!(transport.sent.len(), 2);
}

#[test]
fn fiat_common_ids_fixture_multi_did_0x22_replay() {
    let frames = parse_candump(FIAT_COMMON_FIXTURE);
    assert_eq!(frames.len(), 44);
    let pairs = pair_request_responses(&frames);
    assert_eq!(pairs.len(), 25);
    assert_eq!(pairs.iter().filter(|(_, resp)| resp.is_some()).count(), 19);

    let mut single: BTreeMap<u16, (Vec<u8>, Frame)> = BTreeMap::new();
    let mut first_frames = 0usize;
    for (req, resp) in &pairs {
        let req_payload = decode_single_frame(&req.data).unwrap();
        if req_payload.first() != Some(&0x22) {
            continue;
        }
        let req_did = u16::from_be_bytes([req_payload[1], req_payload[2]]);
        let Some(resp) = resp else {
            continue;
        };
        match resp.data[0] >> 4 {
            0 => {
                let payload = decode_single_frame(&resp.data).unwrap();
                assert_eq!(payload[0], 0x62);
                let did = u16::from_be_bytes([payload[1], payload[2]]);
                assert_eq!(did, req_did);
                assert!(
                    single
                        .insert(did, (payload[3..].to_vec(), resp.clone()))
                        .is_none(),
                    "duplicate single-frame DID 0x{did:04X}"
                );
            }
            1 => first_frames += 1,
            other => panic!("unexpected ISO-TP PCI {other} in fixture"),
        }
    }
    assert_eq!(single.len(), 12, "single-frame 0x22 positive responses");
    assert_eq!(
        first_frames, 6,
        "multi-frame first frames (incomplete in trace)"
    );

    let expected: &[(u16, &[u8])] = &[
        (0x0100, &[0x00]),
        (0x0102, &[0x00]),
        (0x0103, &[0x00]),
        (0x0104, &[0x00, 0x00]),
        (0x0105, &[0x00, 0x00]),
        (0x0106, &[0x00]),
        (0x0108, &[0x00]),
        (0x02E0, &[0x0C, 0xAD, 0x3A, 0xDF]),
        (0x0310, &[0x80]),
        (0x0405, &[0x00]),
        (0x04FC, &[0x00, 0x00, 0x00]),
        (0x04FE, &[0x00, 0x00, 0x00]),
    ];
    assert_eq!(single.len(), expected.len());

    // Replay every complete recorded 0x22 response through UdsClient read_did.
    for (did, value) in expected {
        let (recorded_value, raw_resp) = single.get(did).expect("recorded response");
        assert_eq!(
            recorded_value.as_slice(),
            *value,
            "fixture value 0x{did:04X}"
        );
        let mut transport = ReplayTransport::new([raw_resp.clone()]);
        let mut client = UdsClient::new(&mut transport, SafetyMode::RealReadOnly);
        let decoded = client.read_did(0x7E0, *did).unwrap();
        assert_eq!(decoded, *value, "decoded value 0x{did:04X}");
        assert_eq!(transport.sent.len(), 1);
        assert_eq!(transport.sent[0].id, 0x7E0);
        assert!(!transport.sent[0].extended);
        assert_eq!(
            transport.sent[0].data,
            encode_single_frame(&[0x22, (did >> 8) as u8, *did as u8]).unwrap()
        );
    }

    // Multi-DID ReadDataByIdentifier response assembled from recorded values
    // (0x0100 -> 00, 0x0310 -> 80) decoded by UdsClient::read_dids.
    let multi_payload = [0x62, 0x01, 0x00, 0x00, 0x03, 0x10, 0x80];
    let multi_resp = sf_frame(0x7E8, &multi_payload);
    let mut transport = ReplayTransport::new([multi_resp]);
    let mut client = UdsClient::new(&mut transport, SafetyMode::RealReadOnly);
    let records = client.read_dids(0x7E0, &[0x0100, 0x0310]).unwrap();
    assert_eq!(records, vec![(0x0100, vec![0x00]), (0x0310, vec![0x80])]);
    assert_eq!(transport.sent.len(), 1);
    assert_eq!(
        transport.sent[0].data,
        encode_single_frame(&[0x22, 0x01, 0x00, 0x03, 0x10]).unwrap()
    );
}
