//! Deterministic UDS `0x3E` TesterPresent keepalive for extended diagnostic
//! sessions, plus a read-only-safe [`Transport`] wrapper.
//!
//! Once a request activates the UDS extended diagnostic session
//! (`0x10 0x03`), [`SessionKeepalive`] emits a silent TesterPresent
//! (`0x3E 0x80`, with `suppressPosRspMsgIndicationBit`) wrapped in an ISO-TP
//! single frame `[0x02, 0x3E, 0x80]` on the request CAN id when at least 2000 ms
//! (configurable) have elapsed since the last transmitted frame.
//!
//! `0x3E` is read-class in every real [`SafetyMode`]. [`KeepaliveTransport`]
//! emits keepalives only for real-vehicle modes and never for
//! [`SafetyMode::Simulation`], only after an extended session was activated, and
//! never blocks waiting for a response. Inner transport errors are propagated
//! unchanged.
//!
//! All behavior is software-verified only; no real ECU/vehicle verification is
//! claimed (`vehicle_verified = false`).

use crate::transport::{Frame, Result, SafetyMode, Transport};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Instant;

/// Software-only marker; no real vehicle verification is claimed.
pub const VEHICLE_VERIFIED: bool = false;
/// Default interval since the last TX before a silent TesterPresent is sent.
pub const DEFAULT_KEEPALIVE_INTERVAL_MS: u64 = 2_000;
/// UDS service id for TesterPresent.
pub const UDS_TESTER_PRESENT: u8 = 0x3E;
/// UDS `suppressPosRspMsgIndicationBit`, OR-ed into the subfunction.
pub const SUPPRESS_POS_RSP: u8 = 0x80;
/// ISO-TP single-frame payload for silent TesterPresent (`02 3E 80`).
pub const KEEPALIVE_FRAME_DATA: [u8; 3] = [0x02, 0x3E, 0x80];

/// Extract the UDS payload from an outgoing CAN payload.
///
/// Accepts either an ISO-TP single frame (`[0x02, 0x10, 0x03, ...]`, including
/// zero/arbitrary padding) or a raw UDS payload (`[0x10, 0x03]`).
fn extract_uds_payload(payload: &[u8]) -> Option<&[u8]> {
    let &first = payload.first()?;
    if first >> 4 == 0 {
        if first == 0 {
            // CAN FD single-frame escape: [0x00, len, data...].
            let len = *payload.get(1)? as usize;
            if len >= 2 && payload.len() >= 2 + len {
                Some(&payload[2..2 + len])
            } else {
                None
            }
        } else {
            let len = usize::from(first & 0x0F);
            if len >= 2 && payload.len() > len {
                Some(&payload[1..1 + len])
            } else {
                None
            }
        }
    } else {
        // Raw UDS payload not wrapped in an ISO-TP single frame.
        Some(payload)
    }
}

fn diagnostic_session_subfunction(payload: &[u8]) -> Option<u8> {
    let uds = extract_uds_payload(payload)?;
    if uds.len() >= 2 && uds[0] == 0x10 {
        Some(uds[1])
    } else {
        None
    }
}

/// Deterministic extended-session keepalive state machine.
///
/// Times are caller-supplied monotonic milliseconds, so the state machine is
/// independent of wall-clock time and fully testable with a fake clock.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SessionKeepalive {
    interval_ms: u64,
    active: bool,
    last_tx_ms: Option<u64>,
    target: Option<(u32, bool)>,
}

/// Alias matching the state/timer naming used in integration docs.
pub type KeepaliveState = SessionKeepalive;

impl Default for SessionKeepalive {
    fn default() -> Self {
        Self::new()
    }
}

impl SessionKeepalive {
    /// Create a keepalive timer with the default 2000 ms interval.
    pub fn new() -> Self {
        Self::with_interval(DEFAULT_KEEPALIVE_INTERVAL_MS)
    }

    /// Create a keepalive timer with a custom interval (clamped to >= 1 ms).
    pub fn with_interval(interval_ms: u64) -> Self {
        Self {
            interval_ms: interval_ms.max(1),
            active: false,
            last_tx_ms: None,
            target: None,
        }
    }

    /// Configured keepalive interval in milliseconds.
    pub fn interval_ms(&self) -> u64 {
        self.interval_ms
    }

    /// Whether an extended diagnostic session is currently active.
    pub fn is_active(&self) -> bool {
        self.active
    }

    /// Timestamp of the most recently observed TX frame, if any.
    pub fn last_tx_ms(&self) -> Option<u64> {
        self.last_tx_ms
    }

    /// `(id, extended)` of the CAN request frame that activated the session.
    pub fn request_target(&self) -> Option<(u32, bool)> {
        self.target
    }

    /// Request CAN id used for keepalive frames, if known.
    pub fn request_id(&self) -> Option<u32> {
        self.target.map(|(id, _)| id)
    }

    /// Whether the keepalive request frame uses a 29-bit extended id.
    pub fn request_extended(&self) -> bool {
        self.target.is_some_and(|(_, extended)| extended)
    }

    /// Set the request `(id, extended)` target for payload-only observation.
    pub fn set_request_target(&mut self, id: u32, extended: bool) {
        self.target = Some((id, extended));
    }

    /// Deactivate keepalive (e.g. on disconnect). The request target is kept
    /// for convenience if a later session is activated payload-only.
    pub fn deactivate(&mut self) {
        self.active = false;
    }

    /// Observe an outgoing raw CAN frame.
    ///
    /// Any observed frame resets the last-TX timestamp. A `0x10 0x03`
    /// DiagnosticSessionControl request (ISO-TP single frame or raw UDS)
    /// activates extended-session keepalive on this frame's CAN id/extended
    /// flag; `0x10 0x01` deactivates it. `0x3E 0x80` never activates a session.
    pub fn observe_tx_frame(&mut self, now_ms: u64, frame: &Frame) {
        self.last_tx_ms = Some(now_ms);
        if let Some(subfunction) = diagnostic_session_subfunction(&frame.data) {
            match subfunction {
                0x03 => {
                    self.active = true;
                    self.target = Some((frame.id, frame.extended));
                }
                0x01 => {
                    self.active = false;
                }
                _ => {}
            }
        }
    }

    /// Observe an outgoing UDS payload when the request id is already known
    /// via [`Self::set_request_target`] (or a prior [`Self::observe_tx_frame`]).
    ///
    /// Any observed payload resets the last-TX timestamp. Activation requires
    /// a request target to have been configured, otherwise no frame can be
    /// emitted by [`Self::poll`].
    pub fn observe_tx_payload(&mut self, now_ms: u64, payload: &[u8]) {
        self.last_tx_ms = Some(now_ms);
        if let Some(subfunction) = diagnostic_session_subfunction(payload) {
            match subfunction {
                0x03 => {
                    self.active = true;
                }
                0x01 => {
                    self.active = false;
                }
                _ => {}
            }
        }
    }

    /// Return the silent TesterPresent frame when active and due at `now_ms`.
    ///
    /// Emitting updates the last-TX timestamp to `now_ms` so the next frame is
    /// not emitted before another full interval has elapsed.
    pub fn poll(&mut self, now_ms: u64) -> Option<Frame> {
        if !self.active {
            return None;
        }
        let last = self.last_tx_ms?;
        if now_ms.saturating_sub(last) < self.interval_ms {
            return None;
        }
        let (id, extended) = self.target?;
        self.last_tx_ms = Some(now_ms);
        Some(Frame {
            id,
            extended,
            data: KEEPALIVE_FRAME_DATA.to_vec(),
        })
    }
}

/// Monotonic millisecond clock abstraction used by [`KeepaliveTransport`].
pub trait Clock {
    fn now_ms(&self) -> u64;
}

/// Monotonic system clock backed by [`Instant`].
#[derive(Clone, Copy, Debug)]
pub struct SystemClock {
    start: Instant,
}

impl SystemClock {
    /// Start a clock at zero from the current instant.
    pub fn new() -> Self {
        Self {
            start: Instant::now(),
        }
    }
}

impl Default for SystemClock {
    fn default() -> Self {
        Self::new()
    }
}

impl Clock for SystemClock {
    fn now_ms(&self) -> u64 {
        u64::try_from(self.start.elapsed().as_millis()).unwrap_or(u64::MAX)
    }
}

/// Deterministic, shareable fake clock for tests.
#[derive(Clone, Debug, Default)]
pub struct FakeClock {
    now_ms: Arc<AtomicU64>,
}

impl FakeClock {
    /// Create a fake clock starting at 0 ms.
    pub fn new() -> Self {
        Self::default()
    }

    /// Create a fake clock starting at `now_ms`.
    pub fn at(now_ms: u64) -> Self {
        Self {
            now_ms: Arc::new(AtomicU64::new(now_ms)),
        }
    }

    /// Set the current fake time.
    pub fn set_ms(&self, now_ms: u64) {
        self.now_ms.store(now_ms, Ordering::SeqCst);
    }

    /// Advance the fake time by `delta_ms`, returning the new timestamp.
    pub fn advance_ms(&self, delta_ms: u64) -> u64 {
        let next = self.now_ms.load(Ordering::SeqCst).saturating_add(delta_ms);
        self.now_ms.store(next, Ordering::SeqCst);
        next
    }
}

impl Clock for FakeClock {
    fn now_ms(&self) -> u64 {
        self.now_ms.load(Ordering::SeqCst)
    }
}

/// Read-only-safe [`Transport`] wrapper that automatically emits silent UDS
/// TesterPresent keepalives for active extended sessions.
///
/// Integration notes:
/// * Construct with [`KeepaliveTransport::new`] (system clock, default 2000 ms
///   interval), [`KeepaliveTransport::with_interval`],
///   [`KeepaliveTransport::with_clock`] (e.g. [`FakeClock`] in tests) or
///   [`KeepaliveTransport::with_clock_and_interval`].
/// * The wrapper checks the keepalive due point before forwarding each
///   [`Transport::send`] and [`Transport::recv`], and also exposes
///   [`KeepaliveTransport::poll_now`] for explicit polling. Keepalives are
///   sent directly on the inner transport with suppress-positive-response set,
///   so no response is awaited.
/// * Call [`KeepaliveTransport::on_disconnect`] when closing the connection.
/// * In [`SafetyMode::Simulation`] no keepalive frames are emitted. In every
///   real tier `0x3E` is read-class (`SafetyMode::allows_request`), so
///   [`SafetyMode::RealReadOnly`] remains sufficient.
pub struct KeepaliveTransport<T: Transport, C: Clock = SystemClock> {
    inner: T,
    keepalive: SessionKeepalive,
    clock: C,
    safety: SafetyMode,
    emitted: u64,
}

impl<T: Transport> KeepaliveTransport<T, SystemClock> {
    /// Wrap `inner` using the system clock, default 2000 ms interval and the
    /// supplied safety mode.
    pub fn new(inner: T, safety: SafetyMode) -> Self {
        Self::with_clock(inner, safety, SystemClock::new())
    }

    /// Wrap `inner` using the system clock and a custom keepalive interval.
    pub fn with_interval(inner: T, safety: SafetyMode, interval_ms: u64) -> Self {
        Self::with_clock_and_interval(inner, safety, SystemClock::new(), interval_ms)
    }
}

impl<T: Transport, C: Clock> KeepaliveTransport<T, C> {
    /// Wrap `inner` with an injected clock and the default 2000 ms interval.
    pub fn with_clock(inner: T, safety: SafetyMode, clock: C) -> Self {
        Self::with_clock_and_interval(inner, safety, clock, DEFAULT_KEEPALIVE_INTERVAL_MS)
    }

    /// Wrap `inner` with an injected clock and custom keepalive interval.
    pub fn with_clock_and_interval(
        inner: T,
        safety: SafetyMode,
        clock: C,
        interval_ms: u64,
    ) -> Self {
        Self {
            inner,
            keepalive: SessionKeepalive::with_interval(interval_ms),
            clock,
            safety,
            emitted: 0,
        }
    }

    /// Borrow the wrapped transport.
    pub fn inner(&self) -> &T {
        &self.inner
    }

    /// Mutably borrow the wrapped transport.
    pub fn inner_mut(&mut self) -> &mut T {
        &mut self.inner
    }

    /// Consume the wrapper and return the inner transport.
    pub fn into_inner(self) -> T {
        self.inner
    }

    /// Inspect the keepalive state machine.
    pub fn keepalive(&self) -> &SessionKeepalive {
        &self.keepalive
    }

    /// Mutably access the keepalive state machine (e.g. to preconfigure the
    /// request target or manually observe payloads).
    pub fn keepalive_mut(&mut self) -> &mut SessionKeepalive {
        &mut self.keepalive
    }

    /// Configured safety mode.
    pub fn safety(&self) -> SafetyMode {
        self.safety
    }

    /// Borrow the injected clock.
    pub fn clock(&self) -> &C {
        &self.clock
    }

    /// Number of keepalive frames emitted through the wrapper so far.
    pub fn emitted_keepalives(&self) -> u64 {
        self.emitted
    }

    /// Deactivate keepalive state, e.g. when the connection is closed.
    pub fn on_disconnect(&mut self) {
        self.keepalive.deactivate();
    }

    /// Check the clock and emit a silent keepalive if one is due.
    ///
    /// Returns `Ok(Some(frame))` if a keepalive was transmitted, `Ok(None)` if
    /// none was due (or emissions are disabled for the configured safety
    /// mode), and propagates any inner transport error.
    pub fn poll_now(&mut self) -> Result<Option<Frame>> {
        let now = self.clock.now_ms();
        self.poll_at(now)
    }

    /// Deterministic keepalive poll at an explicit timestamp.
    pub fn poll_at(&mut self, now_ms: u64) -> Result<Option<Frame>> {
        if !self.safety.is_real()
            || !self
                .safety
                .allows_request(&[UDS_TESTER_PRESENT, SUPPRESS_POS_RSP])
        {
            return Ok(None);
        }
        let Some(frame) = self.keepalive.poll(now_ms) else {
            return Ok(None);
        };
        self.inner.send(&frame)?;
        self.emitted = self.emitted.saturating_add(1);
        Ok(Some(frame))
    }
}

impl<T: Transport, C: Clock> Transport for KeepaliveTransport<T, C> {
    fn send(&mut self, frame: &Frame) -> Result<()> {
        let now = self.clock.now_ms();
        self.poll_at(now)?;
        self.inner.send(frame)?;
        let now = self.clock.now_ms();
        self.keepalive.observe_tx_frame(now, frame);
        Ok(())
    }

    fn recv(&mut self) -> Result<Option<Frame>> {
        let now = self.clock.now_ms();
        self.poll_at(now)?;
        self.inner.recv()
    }

    fn drain_rx(&mut self) -> Vec<Frame> {
        self.inner.drain_rx()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transport::Error;
    use std::cell::{Cell, RefCell};
    use std::collections::VecDeque;
    use std::rc::Rc;

    fn extended_session_frame(id: u32, extended: bool) -> Frame {
        Frame {
            id,
            extended,
            data: vec![0x02, 0x10, 0x03],
        }
    }

    struct FakeBus {
        sent: Rc<RefCell<Vec<Frame>>>,
        recv_queue: VecDeque<Result<Option<Frame>>>,
        recv_calls: Rc<Cell<usize>>,
        send_error: Rc<RefCell<Option<Error>>>,
    }

    impl FakeBus {
        fn new() -> Self {
            Self {
                sent: Rc::new(RefCell::new(Vec::new())),
                recv_queue: VecDeque::new(),
                recv_calls: Rc::new(Cell::new(0)),
                send_error: Rc::new(RefCell::new(None)),
            }
        }

        fn sent_handle(&self) -> Rc<RefCell<Vec<Frame>>> {
            Rc::clone(&self.sent)
        }

        fn recv_calls_handle(&self) -> Rc<Cell<usize>> {
            Rc::clone(&self.recv_calls)
        }

        fn send_error_handle(&self) -> Rc<RefCell<Option<Error>>> {
            Rc::clone(&self.send_error)
        }

        fn with_recv(mut self, items: Vec<Result<Option<Frame>>>) -> Self {
            self.recv_queue = items.into_iter().collect();
            self
        }
    }

    impl Transport for FakeBus {
        fn send(&mut self, frame: &Frame) -> Result<()> {
            if let Some(err) = self.send_error.borrow().clone() {
                return Err(err);
            }
            self.sent.borrow_mut().push(frame.clone());
            Ok(())
        }

        fn recv(&mut self) -> Result<Option<Frame>> {
            self.recv_calls.set(self.recv_calls.get() + 1);
            self.recv_queue.pop_front().unwrap_or(Ok(None))
        }
    }

    #[test]
    fn inactive_session_never_emits() {
        let mut keepalive = SessionKeepalive::new();
        assert_eq!(keepalive.interval_ms(), 2_000);
        assert!(!keepalive.is_active());
        assert_eq!(keepalive.poll(0), None);
        assert_eq!(keepalive.poll(100_000), None);

        // Sending 0x3E 0x80 (or any non-session frame) never activates.
        keepalive.observe_tx_frame(100, &Frame::standard(0x7E0, vec![0x02, 0x3E, 0x80]));
        assert!(!keepalive.is_active());
        assert_eq!(keepalive.poll(100_000), None);
    }

    #[test]
    fn activates_on_extended_session_and_emits_silent_tester_present() {
        let mut keepalive = SessionKeepalive::new();
        let activation = extended_session_frame(0x7E0, false);
        keepalive.observe_tx_frame(100, &activation);
        assert!(keepalive.is_active());
        assert_eq!(keepalive.request_target(), Some((0x7E0, false)));
        assert_eq!(keepalive.last_tx_ms(), Some(100));

        // < 2000 ms since last TX: no frame.
        assert_eq!(keepalive.poll(2_099), None);
        // Boundary: elapsed == 2000 ms emits the exact silent TesterPresent.
        let emitted = keepalive.poll(2_100).expect("keepalive due at boundary");
        assert_eq!(emitted, Frame::standard(0x7E0, vec![0x02, 0x3E, 0x80]));
        assert_eq!(emitted.data, KEEPALIVE_FRAME_DATA);
        assert_eq!(keepalive.last_tx_ms(), Some(2_100));

        // Subsequent poll waits another full 2000 ms.
        assert_eq!(keepalive.poll(2_101), None);
        assert_eq!(keepalive.poll(4_099), None);
        assert_eq!(
            keepalive.poll(4_100),
            Some(Frame::standard(0x7E0, vec![0x02, 0x3E, 0x80]))
        );
    }

    #[test]
    fn recognizes_raw_uds_padded_and_isotp_activation_payloads() {
        // ISO-TP single frame with padding.
        let mut keepalive = SessionKeepalive::new();
        keepalive.observe_tx_frame(
            0,
            &Frame::standard(0x7E0, vec![0x02, 0x10, 0x03, 0x00, 0x00, 0x00, 0x00, 0x00]),
        );
        assert!(keepalive.is_active());
        assert!(keepalive.poll(2_000).is_some());

        // Raw UDS payload (no ISO-TP PCI byte).
        let mut keepalive = SessionKeepalive::new();
        keepalive.observe_tx_frame(0, &Frame::standard(0x7E0, vec![0x10, 0x03]));
        assert!(keepalive.is_active());
        assert!(keepalive.poll(2_000).is_some());

        // Padded raw UDS payload.
        let mut keepalive = SessionKeepalive::new();
        keepalive.observe_tx_frame(0, &Frame::standard(0x7E0, vec![0x10, 0x03, 0xAA, 0xAA]));
        assert!(keepalive.is_active());

        // CAN FD escape single frame [0x00, len, data...].
        let mut keepalive = SessionKeepalive::new();
        keepalive.observe_tx_frame(0, &Frame::standard(0x7E0, vec![0x00, 0x02, 0x10, 0x03]));
        assert!(keepalive.is_active());
    }

    #[test]
    fn tx_frame_resets_timer() {
        let mut keepalive = SessionKeepalive::new();
        keepalive.observe_tx_frame(0, &extended_session_frame(0x7E0, false));
        assert_eq!(keepalive.poll(1_999), None);

        // Another TX frame resets the idle timer.
        keepalive.observe_tx_frame(1_500, &Frame::standard(0x7E0, vec![0x02, 0x22, 0xF1, 0x90]));
        assert_eq!(keepalive.last_tx_ms(), Some(1_500));
        assert_eq!(keepalive.poll(2_000), None);
        assert_eq!(keepalive.poll(3_499), None);
        assert_eq!(
            keepalive.poll(3_500),
            Some(Frame::standard(0x7E0, vec![0x02, 0x3E, 0x80]))
        );
    }

    #[test]
    fn default_session_01_deactivates_and_disconnect_deactivates() {
        let mut keepalive = SessionKeepalive::new();
        keepalive.observe_tx_frame(0, &extended_session_frame(0x7E0, false));
        assert_eq!(
            keepalive.poll(2_000),
            Some(Frame::standard(0x7E0, vec![0x02, 0x3E, 0x80]))
        );

        // ISO-TP 0x10 0x01 returns to default session -> deactivate.
        keepalive.observe_tx_frame(2_100, &Frame::standard(0x7E0, vec![0x02, 0x10, 0x01]));
        assert!(!keepalive.is_active());
        assert_eq!(keepalive.poll(10_000), None);

        // Raw UDS 0x10 0x01 also deactivates.
        keepalive.observe_tx_frame(0, &extended_session_frame(0x7E0, false));
        assert!(keepalive.is_active());
        keepalive.observe_tx_frame(100, &Frame::standard(0x7E0, vec![0x10, 0x01]));
        assert!(!keepalive.is_active());
        assert_eq!(keepalive.poll(10_000), None);

        // Explicit disconnect deactivation.
        keepalive.observe_tx_frame(0, &extended_session_frame(0x7E0, false));
        assert!(keepalive.is_active());
        keepalive.deactivate();
        assert!(!keepalive.is_active());
        assert_eq!(keepalive.poll(10_000), None);
    }

    #[test]
    fn tester_present_never_activates_but_resets_active_timer() {
        let mut keepalive = SessionKeepalive::new();
        keepalive.observe_tx_frame(0, &Frame::standard(0x7E0, vec![0x02, 0x3E, 0x80]));
        assert!(!keepalive.is_active());
        assert_eq!(keepalive.poll(10_000), None);

        keepalive.observe_tx_frame(0, &extended_session_frame(0x7E0, false));
        assert!(keepalive.is_active());
        // A manual TesterPresent TX resets the timer without deactivating.
        keepalive.observe_tx_frame(1_000, &Frame::standard(0x7E0, vec![0x02, 0x3E, 0x80]));
        assert!(keepalive.is_active());
        assert_eq!(keepalive.poll(2_500), None);
        assert_eq!(
            keepalive.poll(3_000),
            Some(Frame::standard(0x7E0, vec![0x02, 0x3E, 0x80]))
        );
    }

    #[test]
    fn extended_request_id_and_flag_are_preserved() {
        let mut keepalive = SessionKeepalive::new();
        keepalive.observe_tx_frame(0, &extended_session_frame(0x18DA10F1, true));
        assert_eq!(keepalive.request_target(), Some((0x18DA10F1, true)));
        assert_eq!(keepalive.request_id(), Some(0x18DA10F1));
        assert!(keepalive.request_extended());
        assert_eq!(
            keepalive.poll(2_000),
            Some(Frame::extended(0x18DA10F1, vec![0x02, 0x3E, 0x80]))
        );

        // Extended flag is preserved even when the id fits in 11 bits.
        let mut keepalive = SessionKeepalive::new();
        keepalive.observe_tx_frame(0, &extended_session_frame(0x700, true));
        let emitted = keepalive.poll(2_000).expect("due");
        assert_eq!(emitted.id, 0x700);
        assert!(emitted.extended);
    }

    #[test]
    fn custom_interval_and_interval_boundary() {
        let mut keepalive = SessionKeepalive::with_interval(500);
        assert_eq!(keepalive.interval_ms(), 500);
        keepalive.observe_tx_frame(100, &extended_session_frame(0x7E0, false));
        assert_eq!(keepalive.poll(599), None);
        assert_eq!(
            keepalive.poll(600),
            Some(Frame::standard(0x7E0, vec![0x02, 0x3E, 0x80]))
        );
        assert_eq!(keepalive.poll(1_099), None);
        assert_eq!(
            keepalive.poll(1_100),
            Some(Frame::standard(0x7E0, vec![0x02, 0x3E, 0x80]))
        );

        // Zero interval is clamped to 1 ms to avoid a storm.
        assert_eq!(SessionKeepalive::with_interval(0).interval_ms(), 1);
        // Clock moving backwards does not trigger an emission.
        let mut keepalive = SessionKeepalive::new();
        keepalive.observe_tx_frame(5_000, &extended_session_frame(0x7E0, false));
        assert_eq!(keepalive.poll(4_000), None);
        assert_eq!(keepalive.last_tx_ms(), Some(5_000));
        assert_eq!(
            keepalive.poll(7_000),
            Some(Frame::standard(0x7E0, vec![0x02, 0x3E, 0x80]))
        );
    }

    #[test]
    fn payload_only_observation_uses_configured_target() {
        let mut keepalive = SessionKeepalive::new();
        keepalive.observe_tx_payload(0, &[0x02, 0x10, 0x03]);
        assert!(keepalive.is_active());
        // No target configured yet -> cannot emit safely.
        assert_eq!(keepalive.poll(2_000), None);

        let mut keepalive = SessionKeepalive::new();
        keepalive.set_request_target(0x7DF, false);
        keepalive.observe_tx_payload(0, &[0x02, 0x10, 0x03]);
        assert!(keepalive.is_active());
        assert_eq!(
            keepalive.poll(2_000),
            Some(Frame::standard(0x7DF, vec![0x02, 0x3E, 0x80]))
        );

        keepalive.observe_tx_payload(2_100, &[0x02, 0x10, 0x01]);
        assert!(!keepalive.is_active());
        assert_eq!(keepalive.poll(10_000), None);

        // Payload-only reactivation keeps the configured target.
        keepalive.observe_tx_payload(11_000, &[0x10, 0x03]);
        assert!(keepalive.is_active());
        assert_eq!(
            keepalive.poll(13_000),
            Some(Frame::standard(0x7DF, vec![0x02, 0x3E, 0x80]))
        );
    }

    #[test]
    fn wrapper_simulation_never_emits_keepalive() {
        let clock = FakeClock::new();
        let bus = FakeBus::new();
        let sent = bus.sent_handle();
        let mut transport =
            KeepaliveTransport::with_clock(bus, SafetyMode::Simulation, clock.clone());

        transport
            .send(&extended_session_frame(0x7E0, false))
            .expect("send in simulation");
        clock.advance_ms(5_000);
        assert_eq!(transport.poll_now().expect("poll"), None);
        assert_eq!(transport.recv().expect("recv"), None);
        assert_eq!(transport.emitted_keepalives(), 0);
        // Only the user's activation frame reached the inner transport.
        assert_eq!(sent.borrow().len(), 1);
        assert_eq!(sent.borrow()[0], extended_session_frame(0x7E0, false));
    }

    #[test]
    fn wrapper_real_readonly_emits_on_poll_send_and_recv() {
        let clock = FakeClock::at(100);
        let bus = FakeBus::new();
        let sent = bus.sent_handle();
        let recv_calls = bus.recv_calls_handle();
        let mut transport =
            KeepaliveTransport::with_clock(bus, SafetyMode::RealReadOnly, clock.clone());

        // Inactive: no keepalive on recv or poll, inner recv still runs once.
        assert_eq!(transport.recv().expect("recv inactive"), None);
        assert_eq!(transport.poll_now().expect("poll inactive"), None);
        assert!(sent.borrow().is_empty());
        assert_eq!(recv_calls.get(), 1);

        // Activation frame forwarded to inner transport.
        let activation = extended_session_frame(0x7E0, false);
        transport.send(&activation).expect("send activation");
        assert!(transport.keepalive().is_active());
        assert_eq!(sent.borrow().as_slice(), std::slice::from_ref(&activation));

        clock.advance_ms(1_999);
        assert_eq!(transport.poll_now().expect("poll before due"), None);
        assert_eq!(sent.borrow().len(), 1);

        clock.advance_ms(1);
        let emitted = transport
            .poll_now()
            .expect("poll due")
            .expect("keepalive emitted");
        assert_eq!(emitted, Frame::standard(0x7E0, vec![0x02, 0x3E, 0x80]));
        assert_eq!(transport.emitted_keepalives(), 1);
        assert_eq!(sent.borrow().len(), 2);
        // poll_now never called inner recv (silent, no response awaited).
        assert_eq!(recv_calls.get(), 1);

        // recv before next boundary does not emit.
        clock.advance_ms(1_999);
        assert_eq!(transport.recv().expect("recv before due"), None);
        assert_eq!(transport.emitted_keepalives(), 1);
        assert_eq!(recv_calls.get(), 2);

        // recv at next boundary emits first, then calls inner recv.
        clock.advance_ms(1);
        assert_eq!(transport.recv().expect("recv due"), None);
        assert_eq!(transport.emitted_keepalives(), 2);
        assert_eq!(recv_calls.get(), 3);
        assert_eq!(sent.borrow().len(), 3);

        // send when due emits keepalive before forwarding the user frame.
        clock.advance_ms(2_000);
        let user = Frame::standard(0x7E0, vec![0x02, 0x22, 0xF1, 0x90]);
        transport.send(&user).expect("send due");
        assert_eq!(transport.emitted_keepalives(), 3);
        assert_eq!(sent.borrow().len(), 5);
        assert_eq!(
            sent.borrow()[3],
            Frame::standard(0x7E0, vec![0x02, 0x3E, 0x80])
        );
        assert_eq!(sent.borrow()[4], user);
        // User TX reset the timer: just under 2000 ms later nothing is due.
        clock.advance_ms(1_999);
        assert_eq!(transport.poll_now().expect("poll after user tx"), None);
        assert_eq!(transport.emitted_keepalives(), 3);
    }

    #[test]
    fn wrapper_does_not_swallow_inner_errors() {
        // Send error on user frame.
        let clock = FakeClock::new();
        let bus = FakeBus::new();
        let send_error = bus.send_error_handle();
        let mut transport =
            KeepaliveTransport::with_clock(bus, SafetyMode::RealReadOnly, clock.clone());
        send_error.replace(Some(Error::Io("inner send boom".into())));
        match transport.send(&extended_session_frame(0x7E0, false)) {
            Err(Error::Io(msg)) => assert_eq!(msg, "inner send boom"),
            other => panic!("expected inner send error, got {other:?}"),
        }
        assert!(!transport.keepalive().is_active());

        // Recv error on inner transport.
        let bus = FakeBus::new().with_recv(vec![Err(Error::Io("inner recv boom".into()))]);
        let mut transport =
            KeepaliveTransport::with_clock(bus, SafetyMode::RealReadOnly, FakeClock::new());
        match transport.recv() {
            Err(Error::Io(msg)) => assert_eq!(msg, "inner recv boom"),
            other => panic!("expected inner recv error, got {other:?}"),
        }

        // Keepalive send error is propagated from poll_now.
        let clock = FakeClock::at(0);
        let bus = FakeBus::new();
        let send_error = bus.send_error_handle();
        let mut transport =
            KeepaliveTransport::with_clock(bus, SafetyMode::RealReadOnly, clock.clone());
        transport
            .keepalive_mut()
            .observe_tx_frame(0, &extended_session_frame(0x7E0, false));
        send_error.replace(Some(Error::Io("keepalive send boom".into())));
        clock.set_ms(2_000);
        match transport.poll_now() {
            Err(Error::Io(msg)) => assert_eq!(msg, "keepalive send boom"),
            other => panic!("expected keepalive send error, got {other:?}"),
        }
        assert_eq!(transport.emitted_keepalives(), 0);

        // Scripted inner timeout Ok(None) is preserved.
        let bus = FakeBus::new().with_recv(vec![Ok(None)]);
        let mut transport =
            KeepaliveTransport::with_clock(bus, SafetyMode::RealReadOnly, FakeClock::new());
        assert_eq!(transport.recv().expect("inner timeout is ok"), None);
    }

    #[test]
    fn wrapper_disconnect_and_extended_id_and_custom_interval() {
        let clock = FakeClock::at(1_000);
        let bus = FakeBus::new();
        let sent = bus.sent_handle();
        let mut transport = KeepaliveTransport::with_clock_and_interval(
            bus,
            SafetyMode::RealReadOnly,
            clock.clone(),
            250,
        );

        let activation = extended_session_frame(0x18DA10F1, true);
        transport
            .send(&activation)
            .expect("send extended activation");
        assert_eq!(
            transport.keepalive().request_target(),
            Some((0x18DA10F1, true))
        );

        clock.advance_ms(249);
        assert_eq!(transport.poll_now().expect("before boundary"), None);
        clock.advance_ms(1);
        let emitted = transport.poll_now().expect("at boundary").expect("emitted");
        assert_eq!(emitted, Frame::extended(0x18DA10F1, vec![0x02, 0x3E, 0x80]));
        assert_eq!(sent.borrow().last(), Some(&emitted));

        // Disconnect/deactivate stops future keepalive emissions.
        transport.on_disconnect();
        assert!(!transport.keepalive().is_active());
        clock.advance_ms(10_000);
        assert_eq!(transport.poll_now().expect("after disconnect"), None);
        assert_eq!(transport.emitted_keepalives(), 1);

        // Default session request deactivates automatically.
        transport.send(&activation).expect("reactivate");
        transport
            .send(&Frame::standard(0x7E0, vec![0x02, 0x10, 0x01]))
            .expect("default session");
        assert!(!transport.keepalive().is_active());
        clock.advance_ms(1_000);
        assert_eq!(transport.poll_now().expect("after 10 01"), None);

        // Inner accessors remain available.
        assert_eq!(transport.inner().sent.borrow().len(), 4);
        let _ = transport.inner_mut();
        assert_eq!(transport.safety(), SafetyMode::RealReadOnly);
        assert_eq!(transport.clock().now_ms(), clock.now_ms());
    }

    #[test]
    fn wrapper_supports_other_real_tiers_and_drain_rx_delegation() {
        for mode in [
            SafetyMode::RealReadOnly,
            SafetyMode::RealClearDtc,
            SafetyMode::RealWrite,
        ] {
            assert!(mode.allows_request(&[UDS_TESTER_PRESENT, SUPPRESS_POS_RSP]));
            let clock = FakeClock::new();
            let bus = FakeBus::new();
            let sent = bus.sent_handle();
            let mut transport = KeepaliveTransport::with_clock(bus, mode, clock.clone());
            transport
                .send(&extended_session_frame(0x7E0, false))
                .expect("send");
            clock.set_ms(2_000);
            assert!(transport.poll_now().expect("poll").is_some());
            assert_eq!(sent.borrow().len(), 2);
            // drain_rx delegates to the default inner implementation.
            assert!(transport.drain_rx().is_empty());
        }
    }
}
