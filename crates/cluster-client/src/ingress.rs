//! Minimal Aeron Cluster ingress client.
//!
//! NOTE ON PROVENANCE: the wire messages used here (`SessionConnectRequest`,
//! `SessionEvent`, `SessionMessageHeader`, `SessionKeepAlive`) are generated
//! directly from Aeron's own SBE schema
//! (`aeron-cluster/src/main/resources/cluster/aeron-cluster-codecs.xml`,
//! pulled from https://github.com/aeron-io/aeron), via the same `sbe-tool`
//! pipeline used for the `orders` schema — see `crates/aeron-cluster-codecs`.
//! So the message *layouts* are exactly what a real ConsensusModule expects.
//!
//! WHAT IS **NOT** VERIFIED: the `rusteron-client` calls below (`Aeron::new`,
//! `async_add_publication`, `.offer(..)`, `Subscription::poll`, etc.) were
//! written against the crate's published API docs, not compiled here — this
//! sandbox's apt-installed rustc (1.75) is too old for `rusteron-client`'s
//! dependency graph (needs 1.77+), and rustup/crates requiring network
//! access to install a newer toolchain are blocked in this environment.
//! Build and exercise this crate for real on your own machine, where you
//! have `rustup` and a modern toolchain.
//!
//! Also simplified vs. the full `AeronCluster` Java client: this does a
//! single-endpoint connect with no automatic leader-redirect retry loop
//! (real cluster clients retry across `aeron.cluster.members` and follow
//! `NewLeaderEvent`/redirect responses). That's flagged below with a TODO
//! rather than guessed at, since getting failover subtly wrong is worse
//! than not having it.

use io_aeron_cluster_codecs::event_code::EventCode;
use io_aeron_cluster_codecs::message_header_codec::MessageHeaderDecoder;
use io_aeron_cluster_codecs::session_connect_request_codec::encoder::SessionConnectRequestEncoder;
use io_aeron_cluster_codecs::session_event_codec::decoder::SessionEventDecoder;
use io_aeron_cluster_codecs::session_event_codec::SBE_TEMPLATE_ID as SESSION_EVENT_TEMPLATE_ID;
use io_aeron_cluster_codecs::session_keep_alive_codec::encoder::SessionKeepAliveEncoder;
use io_aeron_cluster_codecs::session_message_header_codec::encoder::SessionMessageHeaderEncoder;
use io_aeron_cluster_codecs::{ReadBuf, WriteBuf};
use rusteron_client::*;
use rusteron_media_driver::{AeronDriver, AeronDriverContext, IntoCString};
use std::ffi::CString;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::Duration;

pub const CLUSTER_HEADER_LEN: usize = io_aeron_cluster_codecs::message_header_codec::ENCODED_LENGTH;

pub struct ClusterClientConfig {
    /// e.g. "aeron:udp?endpoint=localhost:9010" — the *current leader's*
    /// ingress endpoint. TODO: extend to try every member in
    /// `aeron.cluster.members` and follow redirects, see module docs.
    pub ingress_channel: String,
    pub ingress_stream_id: i32,
    /// Egress channel this client listens on for SessionEvent / responses.
    pub egress_channel: String,
    pub egress_stream_id: i32,
    pub response_stream_id: i32,
}

pub struct ClusterSession {
    // Kept alive for RAII only — publications/subscriptions borrow from it
    // implicitly and must not outlive it, even though we never call methods
    // on it directly after setup.
    #[allow(dead_code)]
    aeron: Aeron,
    ingress: AeronPublication,
    egress: AeronSubscription,
    leadership_term_id: i64,
    cluster_session_id: i64,
    // Keeps the client's own embedded media driver alive for the lifetime
    // of the session; stopped and joined on Drop. Not read otherwise, hence
    // the leading underscores.
    _driver_stop: Arc<AtomicBool>,
    _driver_handle: Option<JoinHandle<Result<(), rusteron_media_driver::AeronCError>>>,
}

impl Drop for ClusterSession {
    fn drop(&mut self) {
        self._driver_stop.store(true, Ordering::SeqCst);
        if let Some(handle) = self._driver_handle.take() {
            let _ = handle.join();
        }
    }
}

#[derive(Debug)]
pub enum ClusterError {
    Aeron(AeronCError),
    Offer(AeronOfferError),
    Driver(rusteron_media_driver::AeronCError),
    Rejected(EventCode),
    Timeout,
}

impl From<AeronCError> for ClusterError {
    fn from(e: AeronCError) -> Self {
        ClusterError::Aeron(e)
    }
}

impl From<AeronOfferError> for ClusterError {
    fn from(e: AeronOfferError) -> Self {
        ClusterError::Offer(e)
    }
}

impl From<rusteron_media_driver::AeronCError> for ClusterError {
    fn from(e: rusteron_media_driver::AeronCError) -> Self {
        // Distinct type from rusteron_client::AeronCError (different crate),
        // even though the name and shape match — re-wrap by message/code
        // rather than trying to force a direct conversion between them.
        ClusterError::Driver(e)
    }
}

/// Aeron packs "major.minor.patch" into a single i32 as
/// `(major << 16) | (minor << 8) | patch` (org.agrona.SemanticVersion).
fn compose_semantic_version(dotted: &str) -> i32 {
    let mut parts = dotted.split('.').map(|p| p.parse::<i32>().unwrap_or(0));
    let major = parts.next().unwrap_or(0);
    let minor = parts.next().unwrap_or(0);
    let patch = parts.next().unwrap_or(0);
    (major << 16) | (minor << 8) | patch
}

/// This is the *cluster client protocol* version the ConsensusModule
/// checks on connect — completely separate from the SBE schema's
/// `semanticVersion` ("5.4"), which describes wire-format compatibility
/// for the message codecs, not the cluster protocol handshake. Confirmed
/// empirically against a real cluster: it rejected a connect attempt with
/// `"invalid client version 5.4.0, cluster is 0.3.0"` — i.e. this value is
/// baked into whatever aeron-all version the ConsensusModule is running
/// (io.aeron.cluster.client.AeronCluster.Configuration.PROTOCOL_SEMANTIC_VERSION
/// internally), not something derived from the schema. If you upgrade
/// aeron-all, re-check this against a fresh rejection message rather than
/// assuming it's still 0.3.0.
const CLUSTER_CLIENT_PROTOCOL_VERSION: &str = "0.3.0";

impl ClusterSession {
    /// Perform the session-connect handshake against a single ingress endpoint.
    pub fn connect(cfg: &ClusterClientConfig) -> Result<Self, ClusterError> {
        // The client needs its own local media driver — it's what actually
        // does the UDP send/receive to the cluster's driver on the wire.
        // Each cluster node embeds its own driver in a separate directory;
        // this is a distinct, separate one for the client process itself.
        let media_driver_ctx = AeronDriverContext::new()?;
        let (driver_stop, driver_handle) = AeronDriver::launch_embedded(media_driver_ctx.clone(), false);

        let ctx = AeronContext::new()?;
        ctx.set_dir(&media_driver_ctx.get_dir().into_c_string())?;
        ctx.set_error_handler(Some(AeronErrorHandlerLogger))?;
        let aeron = Aeron::new(&ctx)?;
        aeron.start()?;

        let ingress_channel = CString::new(cfg.ingress_channel.clone()).unwrap();
        let egress_channel = CString::new(cfg.egress_channel.clone()).unwrap();

        let ingress = aeron
            .async_add_publication(&ingress_channel, cfg.ingress_stream_id)?
            .poll_blocking(Duration::from_secs(5))?;
        let egress = aeron
            .async_add_subscription(
                &egress_channel,
                cfg.egress_stream_id,
                Handlers::NONE,
                Handlers::NONE,
            )?
            .poll_blocking(Duration::from_secs(5))?;

        // `poll_blocking` above only waits for the local publication/
        // subscription objects to exist — the actual UDP handshake between
        // this client's media driver and the cluster node's media driver
        // (SETUP/status-message exchange) happens afterward and can take a
        // beat, especially the very first time. Offering before that
        // completes fails with NotConnected, so wait for it explicitly.
        eprintln!("[cluster-client] waiting for ingress publication to connect...");
        let connect_deadline = std::time::Instant::now() + Duration::from_secs(5);
        while !ingress.is_connected() && std::time::Instant::now() < connect_deadline {
            std::thread::sleep(Duration::from_millis(50));
        }
        if !ingress.is_connected() {
            eprintln!(
                "[cluster-client] ingress publication never connected — likely means \
                 nothing is listening on {} (wrong port, node not the leader, or node \
                 not up)",
                cfg.ingress_channel
            );
            return Err(ClusterError::Timeout);
        }
        eprintln!("[cluster-client] ingress connected, sending SessionConnectRequest...");

        // --- Build & send SessionConnectRequest ---
        let correlation_id: i64 = 1;
        let mut buf = [0u8; 256];
        let response_channel = cfg.egress_channel.as_bytes();

        let written = {
            let msg = SessionConnectRequestEncoder::default()
                .wrap(WriteBuf::new(&mut buf), CLUSTER_HEADER_LEN);
            let mut header = msg.header(0);
            let mut enc = header.parent().expect("header parent");
            enc.correlation_id(correlation_id);
            enc.response_stream_id(cfg.response_stream_id);
            enc.version(compose_semantic_version(CLUSTER_CLIENT_PROTOCOL_VERSION));
            enc.response_channel(response_channel);
            enc.encoded_credentials(&[]);
            enc.client_info(&[]);
            CLUSTER_HEADER_LEN + enc.encoded_length()
        };

        retry_offer(&ingress, &buf[..written])?;

        // --- Wait for SessionEvent(OK) on the egress subscription ---
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        let mut result: Option<Result<(i64, i64), ClusterError>> = None;
        while std::time::Instant::now() < deadline && result.is_none() {
            egress.poll_fn(
                |buf: &[u8], _header| {
                    if buf.len() < CLUSTER_HEADER_LEN {
                        return;
                    }
                    let header = MessageHeaderDecoder::default().wrap(ReadBuf::new(buf), 0);
                    if header.template_id() != SESSION_EVENT_TEMPLATE_ID {
                        return;
                    }
                    let mut dec = SessionEventDecoder::default().header(header, 0);
                    if dec.correlation_id() != correlation_id {
                        return;
                    }
                    let code = dec.code();
                    let detail = if code != EventCode::OK {
                        let coords = dec.detail_decoder();
                        String::from_utf8_lossy(dec.detail_slice(coords)).into_owned()
                    } else {
                        String::new()
                    };
                    result = Some(match code {
                        EventCode::OK => Ok((dec.leadership_term_id(), dec.cluster_session_id())),
                        other => {
                            eprintln!("[cluster-client] SessionEvent rejected: code={:?} detail={:?}", other, detail);
                            Err(ClusterError::Rejected(other))
                        }
                    });
                },
                10,
            )?;
            if result.is_none() {
                std::thread::sleep(Duration::from_millis(20));
            }
        }

        let (leadership_term_id, cluster_session_id) = match result {
            Some(r) => r?,
            None => {
                eprintln!(
                    "[cluster-client] SessionConnectRequest sent but no SessionEvent \
                     came back on {} (stream {}) within 5s. Either: this node isn't \
                     the leader (it may have silently dropped/redirected the request), \
                     or the response_channel/stream this client advertised doesn't \
                     match what it's actually listening on, or a firewall is dropping \
                     the reply.",
                    cfg.egress_channel, cfg.egress_stream_id
                );
                return Err(ClusterError::Timeout);
            }
        };

        Ok(Self {
            aeron,
            ingress,
            egress,
            leadership_term_id,
            cluster_session_id,
            _driver_stop: driver_stop,
            _driver_handle: Some(driver_handle),
        })
    }

    /// Wrap `payload` (a raw SBE-encoded `orders` message: NewOrder or
    /// CancelOrder) in a SessionMessageHeader and offer it to the cluster's
    /// ingress publication.
    pub fn submit(&self, payload: &[u8], timestamp_ns: i64) -> Result<(), ClusterError> {
        let mut buf = vec![0u8; CLUSTER_HEADER_LEN + 24 + payload.len()];
        let written = {
            let msg = SessionMessageHeaderEncoder::default()
                .wrap(WriteBuf::new(&mut buf), CLUSTER_HEADER_LEN);
            let mut header = msg.header(0);
            let mut enc = header.parent().expect("header parent");
            enc.leadership_term_id(self.leadership_term_id);
            enc.cluster_session_id(self.cluster_session_id);
            enc.timestamp(timestamp_ns);
            CLUSTER_HEADER_LEN + enc.encoded_length()
        };
        buf[written..written + payload.len()].copy_from_slice(payload);
        let total = written + payload.len();
        retry_offer(&self.ingress, &buf[..total])
    }

    /// Send a `SessionKeepAlive` — must be called periodically (well under
    /// the cluster's session timeout, typically every ~1s for a 10s
    /// timeout) or the ConsensusModule will close the session as idle.
    pub fn keep_alive(&self) -> Result<(), ClusterError> {
        let mut buf = [0u8; 64];
        let written = {
            let msg = SessionKeepAliveEncoder::default()
                .wrap(WriteBuf::new(&mut buf), CLUSTER_HEADER_LEN);
            let mut header = msg.header(0);
            let mut enc = header.parent().expect("header parent");
            enc.leadership_term_id(self.leadership_term_id);
            enc.cluster_session_id(self.cluster_session_id);
            CLUSTER_HEADER_LEN + enc.encoded_length()
        };
        retry_offer(&self.ingress, &buf[..written])
    }

    /// Drain any pending egress messages (SessionEvent, or application-level
    /// responses the ClusteredService chose to echo back on egress).
    pub fn poll_egress(&self, mut on_message: impl FnMut(&[u8])) -> Result<(), ClusterError> {
        self.egress
            .poll_fn(|buf: &[u8], _header| on_message(buf), 10)?;
        Ok(())
    }

    pub fn cluster_session_id(&self) -> i64 {
        self.cluster_session_id
    }
}

/// Aeron `offer()` is non-blocking and can return transient back-pressure or
/// not-yet-connected states — this retries with a short backoff until the
/// deadline, rather than trusting `is_retryable()` to cover every case we
/// might see (NotConnected right after connect being the main one).
fn retry_offer(publication: &AeronPublication, buf: &[u8]) -> Result<(), ClusterError> {
    let deadline = std::time::Instant::now() + Duration::from_secs(2);
    let mut last_err = None;
    while std::time::Instant::now() < deadline {
        match publication.offer(buf) {
            Ok(_position) => return Ok(()),
            Err(e) => {
                last_err = Some(e);
                std::thread::sleep(Duration::from_millis(5));
            }
        }
    }
    Err(last_err.map(ClusterError::Offer).unwrap_or(ClusterError::Timeout))
}