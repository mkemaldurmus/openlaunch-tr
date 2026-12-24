//! Linux `vcan0` smoke test for the Fiat 29-bit UDS header convention.
//!
//! CI creates `vcan0` and runs this ignored test explicitly. It verifies the
//! real SocketCAN transport path (not an in-memory mock) carries extended
//! request id `18DA10F1` and response id `18DAF110`.
#![cfg(target_os = "linux")]

use openlaunch_core::socketcan::SocketCanTransport;
use openlaunch_core::transport::{Frame, SafetyMode, Transport};
use openlaunch_core::uds::UdsClient;
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

const FIAT_REQUEST_ID: u32 = 0x18DA_10F1;
const FIAT_RESPONSE_ID: u32 = 0x18DA_F110;

#[test]
#[ignore = "requires a Linux SocketCAN interface (CI runs after creating vcan0)"]
fn fiat_29bit_vcan0_tester_present() {
    let mut ecu = SocketCanTransport::open_with_timeout("vcan0", Duration::from_millis(100))
        .expect("open vcan0 ECU socket");
    let (ready_tx, ready_rx) = mpsc::channel();
    let ecu_thread = thread::spawn(move || {
        ready_tx.send(()).unwrap();
        for _ in 0..100 {
            let frame = ecu.recv().expect("receive on vcan0");
            let Some(frame) = frame else { continue };
            if frame.extended && frame.id == FIAT_REQUEST_ID {
                assert_eq!(frame.data, vec![0x02, 0x3E, 0x00]);
                ecu.send(&Frame::extended(FIAT_RESPONSE_ID, vec![0x02, 0x7E, 0x00]))
                    .expect("send Fiat 29-bit response on vcan0");
                return true;
            }
        }
        false
    });
    ready_rx.recv_timeout(Duration::from_secs(2)).expect("ECU socket ready");

    let mut client = SocketCanTransport::open_with_timeout("vcan0", Duration::from_millis(500))
        .expect("open vcan0 tester socket");
    let mut uds = UdsClient::new(&mut client, SafetyMode::Simulation);
    let (response_id, payload) = uds
        .request_with_id(FIAT_REQUEST_ID, &[0x3E, 0x00])
        .expect("Fiat 29-bit UDS request over vcan0");
    assert_eq!(response_id, FIAT_RESPONSE_ID);
    assert_eq!(payload, vec![0x7E, 0x00]);
    assert!(ecu_thread.join().expect("ECU thread"), "ECU thread did not see 18DA10F1 frame");
}
