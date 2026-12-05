use std::{
    fmt,
    io::{self, Read, Write},
    net::{Ipv4Addr, Shutdown, SocketAddr, SocketAddrV4, TcpListener, TcpStream},
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering},
        Arc,
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

use crate::{Delivery, ResponseContentEncoding, ResponseFraming, ScenarioPlan, WireEncoding};
use sha2::{Digest, Sha256};

// Full workspace runs can briefly starve the simulator thread while native jobs link or scan
// several test binaries in parallel. Keep the synthetic peer patient enough that scheduler
// delay is not misclassified as a Tally transport failure, while polling keeps cancellation
// responsive when a client disconnects before completing its request. One deadline per plan,
// from the start of its accept: the request must have arrived whole by then.
const PLAN_DEADLINE: Duration = Duration::from_secs(30);
const REQUEST_READ_POLL_INTERVAL: Duration = Duration::from_millis(100);
// The accept poll starts short, so a request that arrives right after the previous answer is picked up at once, and
// backs off to the ceiling while the simulator waits for a slow or absent client. Every request starts it again.
const ACCEPT_POLL_FIRST: Duration = Duration::from_micros(100);
const ACCEPT_POLL_CEILING: Duration = Duration::from_millis(2);
const MAX_REQUEST_BYTES: usize = 128 * 1024;
/// A divided agent read replayed end to end (bridge#520) is about ninety legs:
/// six per paired read, plus the identity and ledger legs around them. A post
/// held across two calls and then sent is about 170: each pass reads its voucher
/// numbering before the approval (bridge#724). An invoice built and then posted
/// is about 496: each read is bracketed by status probes and company lists, the
/// build and the post each read the voucher numbering, each of the three
/// admissions reads the company object for the HSN/SAC check, the post reads
/// the book again, and the endpoint queue reads the invoice's masters, the
/// company object and the groups once more under its lock; a replay that then
/// starts a second build runs to about 510. Since the invoice number is read a
/// month at a time (twelve paired reads where there was one, bridge#2162), each
/// of those four number reads is 66 legs longer: about 760, and 772 with the
/// second build. A Purchase also reads its bill's twelve months at each of those
/// four passes (#628), six requests a month: its post test sends 1,120 where the
/// Sales post test sends 832, with room left.
pub const MAX_SEQUENCE_REQUESTS: usize = 1536;

/// The payload of the `TimedOut` error returned when no request reached a plan
/// within the accept deadline: `plan` is its zero-based place in a sequence of
/// `plans`. A test failing here names the scripted request its client never
/// sent (#1248), not only that one is missing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NoRequestForPlan {
    pub plan: usize,
    pub plans: usize,
}

impl fmt::Display for NoRequestForPlan {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "simulator received no request for plan {} of {} (zero-based)",
            self.plan, self.plans
        )
    }
}

impl std::error::Error for NoRequestForPlan {}

/// The payload of the error returned when a request reached a plan but could
/// not be read as one whole request (#1148): `plan` is its zero-based place in
/// a sequence of `plans`, as for [`NoRequestForPlan`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RefusedRequest {
    pub plan: usize,
    pub plans: usize,
    pub fault: RequestFault,
}

/// Why a request that arrived was refused. Byte counts in `received` and
/// `expected` cover the whole request, head and body.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RequestFault {
    /// The deadline passed before the request was whole. `expected` is `None`
    /// while the head had not ended.
    Incomplete {
        received: usize,
        expected: Option<usize>,
    },
    /// The client ended its stream before the request was whole.
    EndedEarly {
        received: usize,
        expected: Option<usize>,
    },
    /// A request other than `GET` declared no `Content-Length`. A `GET` without
    /// one has no body (RFC 9112 §6.3).
    MissingContentLength,
    /// A `Content-Length` value that is not one or more ASCII digits.
    UnparseableContentLength,
    /// More than one `Content-Length`, even with the same value.
    RepeatedContentLength,
    /// The declared length does not fit in `usize`, or the head plus it does not.
    LengthOverflow,
    /// Body bytes arrived beyond the declared length.
    PastDeclaredLength { declared: usize, received: usize },
    /// The request is larger than the simulator accepts: `bytes` is its
    /// declared size, or what arrived before its head ended.
    TooLarge { bytes: usize },
}

impl RequestFault {
    fn error_kind(self) -> io::ErrorKind {
        match self {
            Self::Incomplete { .. } => io::ErrorKind::TimedOut,
            Self::EndedEarly { .. } => io::ErrorKind::UnexpectedEof,
            _ => io::ErrorKind::InvalidData,
        }
    }
}

impl fmt::Display for RefusedRequest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "simulator refused the request for plan {} of {} (zero-based): {:?}",
            self.plan, self.plans, self.fault
        )
    }
}

impl std::error::Error for RefusedRequest {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ObservedRequest {
    pub method: String,
    pub path: String,
    /// The request body as received, for a test that must see which dates or
    /// names a request carried. Headers are never retained.
    pub request_body: Vec<u8>,
    /// Sanitized transport metadata used by integration tests.
    pub request_content_type_is_tally_xml_utf16: bool,
    pub request_content_type_is_plain_tally_xml: bool,
    pub bytes_received: usize,
    pub request_body_bytes: usize,
    pub request_body_sha256: String,
    /// The same fingerprint of the body with the field-list word `,REFERENCEDATE` removed (UTF-8 or UTF-16LE),
    /// for tests that pin a request recorded before the voucher read named that field (#1257): equal to
    /// `request_body_sha256` for every request that does not carry the word.
    pub request_body_sha256_without_reference_date: String,
    pub request_processed: bool,
    pub cancelled: bool,
    /// The client stopped consuming a response after the request was processed.
    /// This is observable in bounded-response transport tests and is not a
    /// simulator failure.
    pub client_stopped_reading_response: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ResponseWriteOutcome {
    Complete,
    Cancelled,
    ClientStoppedReading,
}

pub struct Simulator {
    address: SocketAddr,
    cancelled: Arc<AtomicBool>,
    worker: Option<JoinHandle<io::Result<ObservedRequest>>>,
}

pub struct SequenceSimulator {
    address: SocketAddr,
    cancelled: Arc<AtomicBool>,
    received: Arc<AtomicUsize>,
    worker: Option<JoinHandle<io::Result<Vec<ObservedRequest>>>>,
}

impl Simulator {
    pub fn spawn(plan: ScenarioPlan) -> io::Result<Self> {
        let listener = bind_loopback_listener()?;
        listener.set_nonblocking(true)?;
        let address = listener.local_addr()?;
        debug_assert!(address.ip().is_loopback());
        let cancelled = Arc::new(AtomicBool::new(false));
        let worker_cancelled = Arc::clone(&cancelled);
        // No wait for the worker to start: the listener is already bound, so a
        // connection made before the worker runs waits in the backlog (#1248).
        let worker = thread::Builder::new()
            .name("tally-protocol-simulator".to_owned())
            .spawn(move || serve_once(listener, plan, worker_cancelled))?;
        Ok(Self {
            address,
            cancelled,
            worker: Some(worker),
        })
    }

    pub fn address(&self) -> SocketAddr {
        self.address
    }

    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::Release);
        #[expect(
            clippy::disallowed_methods,
            reason = "the synthetic Tally server (a dev-dependency only): its own loopback listener and shutdown wake-up"
        )]
        let _ = TcpStream::connect_timeout(&self.address, Duration::from_millis(50));
    }

    pub fn finish(mut self) -> io::Result<ObservedRequest> {
        let worker = self
            .worker
            .take()
            .ok_or_else(|| io::Error::other("simulator worker already joined"))?;
        worker
            .join()
            .map_err(|_| io::Error::other("simulator worker panicked"))?
    }
}

impl SequenceSimulator {
    pub fn spawn(plans: Vec<ScenarioPlan>) -> io::Result<Self> {
        if plans.is_empty() || plans.len() > MAX_SEQUENCE_REQUESTS {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "simulator sequence request count is out of range",
            ));
        }
        let listener = bind_loopback_listener()?;
        listener.set_nonblocking(true)?;
        let address = listener.local_addr()?;
        debug_assert!(address.ip().is_loopback());
        let cancelled = Arc::new(AtomicBool::new(false));
        let worker_cancelled = Arc::clone(&cancelled);
        let received = Arc::new(AtomicUsize::new(0));
        let worker_received = Arc::clone(&received);
        // As in `Simulator::spawn`: no wait for the worker to start (#1248).
        let worker = thread::Builder::new()
            .name("tally-protocol-sequence-simulator".to_owned())
            .spawn(move || {
                serve_sequence(
                    listener,
                    plans,
                    worker_cancelled,
                    worker_received,
                    PLAN_DEADLINE,
                )
            })?;
        Ok(Self {
            address,
            cancelled,
            received,
            worker: Some(worker),
        })
    }

    pub fn address(&self) -> SocketAddr {
        self.address
    }

    /// How many requests have been read so far, while the sequence is still
    /// running. A request counts once it has been read in full, before its
    /// response is delayed or sent, so a test can act while a slow response
    /// is still held.
    pub fn received(&self) -> usize {
        self.received.load(Ordering::Acquire)
    }

    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::Release);
        #[expect(
            clippy::disallowed_methods,
            reason = "the synthetic Tally server (a dev-dependency only): its own loopback listener and shutdown wake-up"
        )]
        let _ = TcpStream::connect_timeout(&self.address, Duration::from_millis(50));
    }

    pub fn finish(mut self) -> io::Result<Vec<ObservedRequest>> {
        let worker = self
            .worker
            .take()
            .ok_or_else(|| io::Error::other("sequence simulator worker already joined"))?;
        worker
            .join()
            .map_err(|_| io::Error::other("sequence simulator worker panicked"))?
    }
}

#[expect(
    clippy::disallowed_methods,
    reason = "the synthetic Tally server (a dev-dependency only): its own loopback listener and shutdown wake-up"
)]
fn bind_loopback_listener() -> io::Result<TcpListener> {
    TcpListener::bind(SocketAddrV4::new(Ipv4Addr::LOCALHOST, 0))
}

impl Drop for SequenceSimulator {
    fn drop(&mut self) {
        if let Some(worker) = self.worker.take() {
            join_unfinished(worker, || self.cancel());
        }
    }
}

impl Drop for Simulator {
    fn drop(&mut self) {
        if let Some(worker) = self.worker.take() {
            join_unfinished(worker, || self.cancel());
        }
    }
}

/// Joins a worker the test dropped without `finish()`, cancelling it first if
/// it still runs, so a cancelled wait is `Ok`. Its result is surfaced, not
/// discarded (#1148): a worker that failed or panicked fails the test that
/// dropped it, unless that thread is already panicking.
fn join_unfinished<T>(worker: JoinHandle<io::Result<T>>, cancel: impl FnOnce()) {
    if !worker.is_finished() {
        cancel();
    }
    let outcome = worker.join();
    if thread::panicking() {
        return;
    }
    match outcome {
        Ok(Ok(_)) => {}
        Ok(Err(error)) => panic!("simulator worker failed: {error}"),
        Err(_) => panic!("simulator worker panicked"),
    }
}

fn serve_once(
    listener: TcpListener,
    plan: ScenarioPlan,
    cancelled: Arc<AtomicBool>,
) -> io::Result<ObservedRequest> {
    let unanswered = NoRequestForPlan { plan: 0, plans: 1 };
    serve_request(
        &listener,
        plan,
        &cancelled,
        &AtomicUsize::new(0),
        unanswered,
        PLAN_DEADLINE,
    )
}

fn serve_sequence(
    listener: TcpListener,
    plans: Vec<ScenarioPlan>,
    cancelled: Arc<AtomicBool>,
    received: Arc<AtomicUsize>,
    deadline: Duration,
) -> io::Result<Vec<ObservedRequest>> {
    let plans_len = plans.len();
    let mut observed = Vec::with_capacity(plans_len);
    for (index, plan) in plans.into_iter().enumerate() {
        if cancelled.load(Ordering::Acquire) {
            break;
        }
        let unanswered = NoRequestForPlan {
            plan: index,
            plans: plans_len,
        };
        observed.push(serve_request(
            &listener, plan, &cancelled, &received, unanswered, deadline,
        )?);
    }
    Ok(observed)
}

fn serve_request(
    listener: &TcpListener,
    plan: ScenarioPlan,
    cancelled: &AtomicBool,
    received: &AtomicUsize,
    unanswered: NoRequestForPlan,
    deadline: Duration,
) -> io::Result<ObservedRequest> {
    let started = Instant::now();
    let mut accept_pause = ACCEPT_POLL_FIRST;
    let (mut stream, request) = loop {
        let (mut stream, _) = match listener.accept() {
            Ok(accepted) => {
                accept_pause = ACCEPT_POLL_FIRST;
                accepted
            }
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                // A cancel ends the wait here too, so it does not depend on
                // the wake-up connection reaching `accept` (#1441).
                if cancelled.load(Ordering::Acquire) {
                    return Ok(observe(&[], true));
                }
                if started.elapsed() >= deadline {
                    return Err(io::Error::new(io::ErrorKind::TimedOut, unanswered));
                }
                thread::sleep(accept_pause);
                accept_pause = (accept_pause * 2).min(ACCEPT_POLL_CEILING);
                continue;
            }
            Err(error) => return Err(error),
        };
        // The listener is non-blocking so that accept can poll; on macOS and the
        // BSDs an accepted socket inherits that. A non-blocking `write_all` of a
        // body larger than the loopback send buffer (about 256 KiB there) then
        // fails with `WouldBlock`, which reads as a client that stopped reading,
        // and the response was cut short. Linux does not inherit the flag.
        // A client that gave up while this responder was busy may already have
        // reset the connection, and on macOS configuring such a socket fails
        // (EINVAL). It carries no request for this plan: wait for the next.
        match stream
            .set_nonblocking(false)
            .and_then(|()| stream.set_nodelay(true))
            .and_then(|()| stream.set_read_timeout(Some(REQUEST_READ_POLL_INTERVAL)))
            .and_then(|()| stream.set_write_timeout(Some(Duration::from_secs(2))))
        {
            Ok(()) => {}
            Err(error)
                if client_stopped_reading(&error)
                    || error.kind() == io::ErrorKind::InvalidInput =>
            {
                continue;
            }
            Err(error) => return Err(error),
        }
        let remaining_read_deadline = deadline
            .checked_sub(started.elapsed())
            .filter(|remaining| !remaining.is_zero())
            .ok_or_else(|| {
                io::Error::new(
                    io::ErrorKind::TimedOut,
                    "simulator request deadline elapsed",
                )
            })?;
        match read_request(&mut stream, cancelled, remaining_read_deadline) {
            Ok(ReadOutcome::Nothing) if !cancelled.load(Ordering::Acquire) => continue,
            Ok(ReadOutcome::Nothing) => break (stream, Vec::new()),
            Ok(ReadOutcome::Cancelled(partial)) => break (stream, partial),
            Ok(ReadOutcome::Whole(request)) => {
                received.fetch_add(1, Ordering::AcqRel);
                break (stream, request);
            }
            Err(_) if cancelled.load(Ordering::Acquire) => break (stream, Vec::new()),
            // A request arrived, so this is not "no request" (#1148).
            Err(ReadError::Refused(fault)) => {
                let NoRequestForPlan { plan, plans } = unanswered;
                return Err(io::Error::new(
                    fault.error_kind(),
                    RefusedRequest { plan, plans, fault },
                ));
            }
            // A client that gave up before its request was read (its deadline
            // fired while this responder was still busy with an earlier one)
            // resets the connection. It sent nothing this plan could answer, so
            // wait for the next request rather than ending the whole sequence.
            Err(ReadError::Io(error)) if client_stopped_reading(&error) => continue,
            Err(ReadError::Io(error)) => return Err(error),
        }
    };
    let mut observed = observe(&request, cancelled.load(Ordering::Acquire));
    if observed.cancelled {
        return Ok(observed);
    }

    let body = plan.response_bytes();
    let headers = response_headers(&plan, body.len());
    match plan.delivery {
        Delivery::Immediate => {
            observed.request_processed = true;
            if !write_headers(&mut stream, &headers)? {
                observed.client_stopped_reading_response = true;
                return Ok(observed);
            }
            record_response_write_outcome(
                &mut observed,
                write_complete_response(&mut stream, &body, plan.framing, None, cancelled)?,
            );
        }
        Delivery::SlowHeaders(delay) => {
            if sleep_cancellable(delay, cancelled) {
                observed.cancelled = true;
                return Ok(observed);
            }
            observed.request_processed = true;
            if !write_headers(&mut stream, &headers)? {
                observed.client_stopped_reading_response = true;
                return Ok(observed);
            }
            record_response_write_outcome(
                &mut observed,
                write_complete_response(&mut stream, &body, plan.framing, None, cancelled)?,
            );
        }
        Delivery::Held(gate) => {
            // A gate never opened fails the test after a minute, never hangs it.
            let deadline = Instant::now() + HELD_DELIVERY_LIMIT;
            while !gate.is_open() {
                if Instant::now() >= deadline {
                    return Err(io::Error::new(
                        io::ErrorKind::TimedOut,
                        "a held response's gate was never opened",
                    ));
                }
                if sleep_cancellable(Duration::from_millis(5), cancelled) {
                    observed.cancelled = true;
                    return Ok(observed);
                }
            }
            observed.request_processed = true;
            if !write_headers(&mut stream, &headers)? {
                observed.client_stopped_reading_response = true;
                return Ok(observed);
            }
            record_response_write_outcome(
                &mut observed,
                write_complete_response(&mut stream, &body, plan.framing, None, cancelled)?,
            );
        }
        Delivery::SlowBody { chunk_bytes, delay } => {
            if chunk_bytes == 0 {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "slow-body chunk size must be positive",
                ));
            }
            observed.request_processed = true;
            if !write_headers(&mut stream, &headers)? {
                observed.client_stopped_reading_response = true;
                return Ok(observed);
            }
            record_response_write_outcome(
                &mut observed,
                write_complete_response(
                    &mut stream,
                    &body,
                    plan.framing,
                    Some((chunk_bytes, delay)),
                    cancelled,
                )?,
            );
        }
        Delivery::ResetBeforeBody => {
            if !write_headers(&mut stream, &headers)? {
                observed.client_stopped_reading_response = true;
                return Ok(observed);
            }
            // A declared body length with no body exercises truncated HTTP delivery.
        }
        Delivery::ResetAfterRequestProcessed { delay } => {
            observed.request_processed = true;
            if sleep_cancellable(delay, cancelled) {
                observed.cancelled = true;
            }
            // No response is emitted: a write client must treat this as ambiguous.
        }
    }
    Ok(observed)
}

/// What the simulator records of a request before answering it.
fn observe(request: &[u8], cancelled: bool) -> ObservedRequest {
    let (method, path) = request_line(request);
    let request_body = request_body(request);
    ObservedRequest {
        method,
        path,
        request_content_type_is_tally_xml_utf16: has_tally_xml_utf16_content_type(request),
        request_content_type_is_plain_tally_xml: has_plain_tally_xml_content_type(request),
        bytes_received: request.len(),
        request_body: request_body.to_vec(),
        request_body_bytes: request_body.len(),
        request_body_sha256: hex::encode(Sha256::digest(request_body)),
        request_body_sha256_without_reference_date: hex::encode(Sha256::digest(
            without_reference_date_word(request_body),
        )),
        request_processed: false,
        cancelled,
        client_stopped_reading_response: false,
    }
}

/// Writes the response head. A client that has already gone away (its
/// deadline fired while a scripted delay held the response) is recorded, as
/// for the body, rather than ending the whole sequence: an unhandled error here
/// dropped the listener, so every later request in the sequence was refused.
fn write_headers(stream: &mut TcpStream, headers: &str) -> io::Result<bool> {
    match stream
        .write_all(headers.as_bytes())
        .and_then(|()| stream.flush())
    {
        Ok(()) => Ok(true),
        Err(error) if client_stopped_reading(&error) => Ok(false),
        Err(error) => Err(error),
    }
}

fn record_response_write_outcome(observed: &mut ObservedRequest, outcome: ResponseWriteOutcome) {
    match outcome {
        ResponseWriteOutcome::Complete => {}
        ResponseWriteOutcome::Cancelled => observed.cancelled = true,
        ResponseWriteOutcome::ClientStoppedReading => {
            observed.client_stopped_reading_response = true;
        }
    }
}

fn write_complete_response(
    stream: &mut TcpStream,
    body: &[u8],
    framing: ResponseFraming,
    slow_delivery: Option<(usize, Duration)>,
    cancelled: &AtomicBool,
) -> io::Result<ResponseWriteOutcome> {
    match write_framed_body(stream, body, framing, slow_delivery, cancelled) {
        Ok(true) => Ok(ResponseWriteOutcome::Cancelled),
        Ok(false) => match finish_complete_response(stream) {
            Ok(()) => Ok(ResponseWriteOutcome::Complete),
            Err(error) if client_stopped_reading(&error) => {
                Ok(ResponseWriteOutcome::ClientStoppedReading)
            }
            Err(error) => Err(error),
        },
        Err(error) if client_stopped_reading(&error) => {
            Ok(ResponseWriteOutcome::ClientStoppedReading)
        }
        Err(error) => Err(error),
    }
}

fn finish_complete_response(stream: &mut TcpStream) -> io::Result<()> {
    stream.flush()?;
    stream.shutdown(Shutdown::Write)?;
    // Give Windows' loopback stack time to deliver the FIN and buffered body before the
    // server thread drops the socket. Immediate drop is observably flaky under parallel CI there.
    // Elsewhere the pause protects nothing: every response says `Connection: close`, `read_request`
    // takes exactly the bytes the request head declares so none are left unread, and closing a
    // socket with nothing unread after `shutdown(Write)` is a graceful close, not a reset. The
    // pause also cost one fixed 5 ms (7 ms measured on macOS) per request, on the path of the next one.
    #[cfg(windows)]
    thread::sleep(Duration::from_millis(5));
    Ok(())
}

fn client_stopped_reading(error: &io::Error) -> bool {
    matches!(
        error.kind(),
        io::ErrorKind::BrokenPipe
            | io::ErrorKind::ConnectionAborted
            | io::ErrorKind::ConnectionReset
            // macOS reports a read, write or shutdown on a socket whose client
            // has already gone as ENOTCONN.
            | io::ErrorKind::NotConnected
            | io::ErrorKind::TimedOut
            | io::ErrorKind::WouldBlock
    )
}

/// What a read gave when it was not refused.
#[derive(Debug)]
enum ReadOutcome {
    /// One whole request: its head and exactly the body that head declares.
    Whole(Vec<u8>),
    /// The client closed, or the deadline passed, before a byte arrived.
    Nothing,
    /// The test cancelled the simulator first; what had arrived is kept.
    Cancelled(Vec<u8>),
}

#[derive(Debug)]
enum ReadError {
    Refused(RequestFault),
    Io(io::Error),
}

/// The declared frame of a request whose head has ended: `head` counts the
/// head with its terminator, and `total` adds the declared body.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Frame {
    head: usize,
    total: usize,
}

fn read_request(
    stream: &mut TcpStream,
    cancelled: &AtomicBool,
    deadline: Duration,
) -> Result<ReadOutcome, ReadError> {
    let mut request = Vec::new();
    let mut buffer = [0_u8; 4096];
    let mut frame = None;
    let started = Instant::now();
    loop {
        // Once the head has ended, ask only for the bytes it still declares, so
        // no byte past the declared length is read.
        let wanted = frame.map_or(buffer.len(), |frame: Frame| {
            (frame.total - request.len()).min(buffer.len())
        });
        match stream.read(&mut buffer[..wanted]) {
            Ok(0) if request.is_empty() => return Ok(ReadOutcome::Nothing),
            Ok(0) => {
                return Err(ReadError::Refused(RequestFault::EndedEarly {
                    received: request.len(),
                    expected: frame.map(|frame| frame.total),
                }));
            }
            Ok(read) => {
                request.extend_from_slice(&buffer[..read]);
                if frame.is_none() {
                    frame = parse_head(&request).map_err(ReadError::Refused)?;
                }
                match frame {
                    Some(frame) if request.len() > frame.total => {
                        return Err(ReadError::Refused(RequestFault::PastDeclaredLength {
                            declared: frame.total - frame.head,
                            received: request.len() - frame.head,
                        }));
                    }
                    // Whole before the deadline is looked at: a request whose
                    // last byte arrives late is still whole.
                    Some(frame) if request.len() == frame.total => {
                        return Ok(ReadOutcome::Whole(request));
                    }
                    Some(_) => {}
                    None if request.len() > MAX_REQUEST_BYTES => {
                        return Err(ReadError::Refused(RequestFault::TooLarge {
                            bytes: request.len(),
                        }));
                    }
                    None => {}
                }
                if started.elapsed() >= deadline {
                    return Err(incomplete(&request, frame));
                }
            }
            Err(error)
                if matches!(
                    error.kind(),
                    io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                ) =>
            {
                if cancelled.load(Ordering::Acquire) {
                    return Ok(ReadOutcome::Cancelled(request));
                }
                if started.elapsed() < deadline {
                    continue;
                }
                if request.is_empty() {
                    return Ok(ReadOutcome::Nothing);
                }
                return Err(incomplete(&request, frame));
            }
            Err(error) => return Err(ReadError::Io(error)),
        }
    }
}

fn incomplete(request: &[u8], frame: Option<Frame>) -> ReadError {
    ReadError::Refused(RequestFault::Incomplete {
        received: request.len(),
        expected: frame.map(|frame| frame.total),
    })
}

/// The request's frame once its head has ended, or `None` before then. The
/// length is parsed here, once, and fails closed.
fn parse_head(request: &[u8]) -> Result<Option<Frame>, RequestFault> {
    let Some(terminator) = find_bytes(request, b"\r\n\r\n") else {
        return Ok(None);
    };
    let head = terminator + 4;
    let text = String::from_utf8_lossy(&request[..terminator]);
    let mut lines = text.lines();
    let method = lines
        .next()
        .and_then(|line| line.split_whitespace().next())
        .unwrap_or_default();
    let mut declared = None;
    for line in lines {
        let Some((name, value)) = line.split_once(':') else {
            continue;
        };
        if !name.eq_ignore_ascii_case("content-length") {
            continue;
        }
        if declared.is_some() {
            return Err(RequestFault::RepeatedContentLength);
        }
        declared = Some(parse_content_length(value.trim())?);
    }
    let body = match declared {
        Some(body) => body,
        None if method == "GET" => 0,
        None => return Err(RequestFault::MissingContentLength),
    };
    let total = head.checked_add(body).ok_or(RequestFault::LengthOverflow)?;
    if total > MAX_REQUEST_BYTES {
        return Err(RequestFault::TooLarge { bytes: total });
    }
    Ok(Some(Frame { head, total }))
}

fn parse_content_length(value: &str) -> Result<usize, RequestFault> {
    if value.is_empty() || !value.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(RequestFault::UnparseableContentLength);
    }
    value
        .parse::<usize>()
        .map_err(|_| RequestFault::LengthOverflow)
}

fn request_line(request: &[u8]) -> (String, String) {
    let text = String::from_utf8_lossy(request);
    let mut parts = text.lines().next().unwrap_or_default().split_whitespace();
    (
        parts.next().unwrap_or_default().to_owned(),
        parts.next().unwrap_or_default().to_owned(),
    )
}

fn has_tally_xml_utf16_content_type(request: &[u8]) -> bool {
    has_exactly_one_content_type(request, "text/xml; charset=utf-16")
}

fn has_plain_tally_xml_content_type(request: &[u8]) -> bool {
    has_exactly_one_content_type(request, "text/xml")
}

fn has_exactly_one_content_type(request: &[u8], expected: &str) -> bool {
    let Some(header_end) = find_bytes(request, b"\r\n\r\n") else {
        return false;
    };
    let headers = String::from_utf8_lossy(&request[..header_end]);
    let mut content_types = headers.lines().skip(1).filter_map(|line| {
        let (name, value) = line.split_once(':')?;
        name.eq_ignore_ascii_case("content-type")
            .then_some(value.trim())
    });
    matches!(
        (content_types.next(), content_types.next()),
        (Some(value), None) if value.eq_ignore_ascii_case(expected)
    )
}

fn request_body(request: &[u8]) -> &[u8] {
    find_bytes(request, b"\r\n\r\n")
        .and_then(|header_end| request.get(header_end + 4..))
        .unwrap_or_default()
}

fn response_headers(plan: &ScenarioPlan, body_len: usize) -> String {
    let reason = match plan.http_status {
        200 => "OK",
        400 => "Bad Request",
        404 => "Not Found",
        500 => "Internal Server Error",
        _ => "Synthetic Status",
    };
    let charset = match plan.encoding {
        WireEncoding::Utf16Le | WireEncoding::Utf16LeNoBom | WireEncoding::Utf16Be => {
            "; charset=utf-16"
        }
        WireEncoding::Utf8 | WireEncoding::Utf8Bom => "; charset=utf-8",
    };
    let framing = match plan.framing {
        ResponseFraming::ContentLength => format!("Content-Length: {body_len}\r\n"),
        ResponseFraming::ConnectionClose => String::new(),
        ResponseFraming::Chunked { .. } => "Transfer-Encoding: chunked\r\n".to_owned(),
        ResponseFraming::DeclaredContentLength { bytes } => {
            format!("Content-Length: {bytes}\r\n")
        }
    };
    let content_encoding = match plan.content_encoding {
        ResponseContentEncoding::None => "",
        ResponseContentEncoding::Identity => "Content-Encoding: identity\r\n",
        ResponseContentEncoding::Gzip => "Content-Encoding: gzip\r\n",
        ResponseContentEncoding::DuplicateIdentityThenGzip => {
            "Content-Encoding: identity\r\nContent-Encoding: gzip\r\n"
        }
    };
    let redirect_location = plan
        .redirect_location
        .as_deref()
        .filter(|value| !value.chars().any(char::is_control))
        .map(|value| format!("Location: {value}\r\n"))
        .unwrap_or_default();
    format!(
        "HTTP/1.1 {} {}\r\nContent-Type: {}{}\r\n{}{}{}Connection: close\r\nX-Bridge-Synthetic: 1\r\n\r\n",
        plan.http_status,
        reason,
        plan.fixture.content_type(),
        charset,
        framing,
        content_encoding,
        redirect_location,
    )
}

fn write_framed_body(
    stream: &mut TcpStream,
    body: &[u8],
    framing: ResponseFraming,
    slow_delivery: Option<(usize, Duration)>,
    cancelled: &AtomicBool,
) -> io::Result<bool> {
    let framing_chunk = match framing {
        ResponseFraming::Chunked { chunk_bytes: 0 } => {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "chunked framing size must be positive",
            ));
        }
        ResponseFraming::Chunked { chunk_bytes } => Some(chunk_bytes),
        _ => None,
    };
    let delivery_chunk = slow_delivery.map(|(chunk_bytes, _)| chunk_bytes);
    let chunk_bytes = match (framing_chunk, delivery_chunk) {
        (Some(left), Some(right)) => left.min(right),
        (Some(value), None) | (None, Some(value)) => value,
        (None, None) => body.len().max(1),
    };

    for chunk in body.chunks(chunk_bytes) {
        if cancelled.load(Ordering::Acquire) {
            return Ok(true);
        }
        if matches!(framing, ResponseFraming::Chunked { .. }) {
            write!(stream, "{:X}\r\n", chunk.len())?;
            stream.write_all(chunk)?;
            stream.write_all(b"\r\n")?;
        } else {
            stream.write_all(chunk)?;
        }
        if let Some((_, delay)) = slow_delivery {
            if sleep_cancellable(delay, cancelled) {
                return Ok(true);
            }
        }
    }
    if matches!(framing, ResponseFraming::Chunked { .. }) {
        stream.write_all(b"0\r\n\r\n")?;
    }
    Ok(false)
}

/// How long a [`Delivery::Held`] response waits for its gate.
const HELD_DELIVERY_LIMIT: Duration = Duration::from_secs(60);

fn sleep_cancellable(duration: Duration, cancelled: &AtomicBool) -> bool {
    let deadline = Instant::now() + duration;
    loop {
        if cancelled.load(Ordering::Acquire) {
            return true;
        }
        let now = Instant::now();
        if now >= deadline {
            return false;
        }
        thread::sleep((deadline - now).min(Duration::from_millis(5)));
    }
}

fn find_bytes(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

#[cfg(test)]
#[path = "server_tests.rs"]
mod tests;

/// Test-only and temporary: it exists because ten recorded request fingerprints predate the voucher read's
/// REFERENCEDATE (#1257); remove it when those recordings are next captured.
///
/// The body with the FIRST `,REFERENCEDATE` (UTF-8 or UTF-16LE) removed: a request that carries the word twice,
/// or that carries it elsewhere than the field list of the one voucher read, does not equal the recorded one.
fn without_reference_date_word(body: &[u8]) -> Vec<u8> {
    let utf16: Vec<u8> = ",REFERENCEDATE"
        .encode_utf16()
        .flat_map(|unit| unit.to_le_bytes())
        .collect();
    for word in [utf16.as_slice(), b",REFERENCEDATE".as_slice()] {
        if let Some(at) = body.windows(word.len()).position(|window| window == word) {
            let mut out = body[..at].to_vec();
            out.extend_from_slice(&body[at + word.len()..]);
            return out;
        }
    }
    body.to_vec()
}

#[cfg(test)]
mod reference_date_word_tests {
    use super::without_reference_date_word;

    #[test]
    fn only_the_first_word_is_removed_in_either_encoding() {
        assert_eq!(
            without_reference_date_word(b"A,REFERENCEDATE</FETCH>"),
            b"A</FETCH>"
        );
        assert_eq!(
            without_reference_date_word(b"A,REFERENCEDATE,REFERENCEDATE"),
            b"A,REFERENCEDATE"
        );
        let wide = |text: &str| -> Vec<u8> {
            text.encode_utf16()
                .flat_map(|unit| unit.to_le_bytes())
                .collect()
        };
        assert_eq!(
            without_reference_date_word(&wide("A,REFERENCEDATE</FETCH>")),
            wide("A</FETCH>")
        );
        assert_eq!(without_reference_date_word(b"no word"), b"no word");
    }
}
