//! Example CLI: connect to the cluster and submit one NewOrder.
//!
//! Usage:
//!   submit-order --ingress "aeron:udp?endpoint=localhost:9010" \
//!                --egress  "aeron:udp?endpoint=localhost:9050"
//!
//! --ingress must point at the cluster's CURRENT LEADER (node 0/1/2 use
//! ports 9010/9020/9030 respectively per run-node.sh's CLUSTER_MEMBERS).
//! --egress is a port for THIS CLIENT to listen on for responses — it must
//! NOT collide with any port a cluster node already owns (nodes reserve
//! 9010-9013+8010, 9020-9023+8020, 9030-9033+8030). 9050 is free by default.
//!
//! See the module docs in `src/ingress.rs` for what is/isn't verified —
//! this has not been compiled in the sandbox that produced it (rustc there
//! is too old for `rusteron-client`). Build with a modern toolchain.

use cluster_client::{ClusterClientConfig, ClusterSession};
use orders::message_header_codec::MessageHeaderDecoder;
use orders::new_order_codec::encoder::NewOrderEncoder;
use orders::side::Side;
use orders::time_in_force::TimeInForce;
use orders::{ReadBuf, WriteBuf};
use std::time::{SystemTime, UNIX_EPOCH};

fn now_nanos() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos() as i64
}

fn encode_new_order() -> Vec<u8> {
    let header_len = orders::message_header_codec::ENCODED_LENGTH;
    let mut out = vec![0u8; 128];
    let msg = NewOrderEncoder::default().wrap(WriteBuf::new(&mut out), header_len);
    let mut header = msg.header(0);
    let mut enc = header.parent().expect("header parent");
    enc.order_id(1);
    enc.client_id(42);
    enc.symbol(b"BTCUSD  "); // 8 bytes, space-padded
    enc.side(Side::BUY);
    enc.time_in_force(TimeInForce::GTC);
    enc.price(50_000_00000000); // scaled 1e-8
    enc.quantity(1_00000000); // scaled 1e-8
    enc.timestamp(now_nanos());
    let total = header_len + enc.encoded_length();
    out.truncate(total);
    out
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let ingress = arg(&args, "--ingress").unwrap_or_else(|| "aeron:udp?endpoint=localhost:9010".into());
    let egress = arg(&args, "--egress").unwrap_or_else(|| "aeron:udp?endpoint=localhost:9050".into());

    let cfg = ClusterClientConfig {
        ingress_channel: ingress,
        ingress_stream_id: 101,
        egress_channel: egress,
        egress_stream_id: 11,
        response_stream_id: 11,
    };

    println!("connecting to cluster...");
    let session = ClusterSession::connect(&cfg).expect("session connect failed");
    println!("connected, cluster_session_id={}", session.cluster_session_id());

    let order = encode_new_order();
    session.submit(&order, now_nanos()).expect("submit failed");
    println!("submitted NewOrder, waiting for responses...");

    for _ in 0..50 {
        session
            .poll_egress(|buf| {
                if buf.len() < orders::message_header_codec::ENCODED_LENGTH {
                    return;
                }
                let header = MessageHeaderDecoder::default().wrap(ReadBuf::new(buf), 0);
                println!("egress message template_id={}", header.template_id());
            })
            .ok();
        session.keep_alive().ok();
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
}

fn arg(args: &[String], name: &str) -> Option<String> {
    args.iter()
        .position(|a| a == name)
        .and_then(|i| args.get(i + 1))
        .cloned()
}