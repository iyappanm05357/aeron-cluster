use matching_engine::codec::decode_inbound;
use matching_engine::Engine;
use orders::new_order_codec::encoder::NewOrderEncoder;
use orders::cancel_order_codec::encoder::CancelOrderEncoder;
use orders::side::Side as WireSide;
use orders::time_in_force::TimeInForce as WireTimeInForce;
use orders::WriteBuf;

fn sym(s: &str) -> [u8; 8] {
    let mut out = [b' '; 8];
    for (i, b) in s.bytes().take(8).enumerate() {
        out[i] = b;
    }
    out
}

fn encode_new_order(
    order_id: u64,
    client_id: u32,
    symbol: [u8; 8],
    side: WireSide,
    tif: WireTimeInForce,
    price: i64,
    qty: u64,
    ts: i64,
) -> Vec<u8> {
    let mut out = vec![0u8; 128];
    let header_len = orders::message_header_codec::ENCODED_LENGTH;
    let msg = NewOrderEncoder::default().wrap(WriteBuf::new(&mut out), header_len);
    let mut header = msg.header(0);
    let mut enc = header.parent().expect("header parent");
    enc.order_id(order_id);
    enc.client_id(client_id);
    enc.symbol(&symbol);
    enc.side(side);
    enc.time_in_force(tif);
    enc.price(price);
    enc.quantity(qty);
    enc.timestamp(ts);
    let total = header_len + enc.encoded_length();
    out.truncate(total);
    out
}

fn encode_cancel(order_id: u64, client_id: u32, symbol: [u8; 8], ts: i64) -> Vec<u8> {
    let mut out = vec![0u8; 128];
    let header_len = orders::message_header_codec::ENCODED_LENGTH;
    let msg = CancelOrderEncoder::default().wrap(WriteBuf::new(&mut out), header_len);
    let mut header = msg.header(0);
    let mut enc = header.parent().expect("header parent");
    enc.order_id(order_id);
    enc.client_id(client_id);
    enc.symbol(&symbol);
    enc.timestamp(ts);
    let total = header_len + enc.encoded_length();
    out.truncate(total);
    out
}

#[test]
fn engine_round_trip_resting_then_cross_produces_trade_and_acks() {
    let mut engine = Engine::new();
    let symbol = sym("BTCUSD");

    let resting = encode_new_order(1, 100, symbol, WireSide::BUY, WireTimeInForce::GTC, 50_000, 10, 1);
    let out1 = engine.on_message(&resting).expect("decode ok");
    assert_eq!(out1.messages.len(), 1); // just the ack, no trade

    let crossing = encode_new_order(2, 200, symbol, WireSide::SELL, WireTimeInForce::GTC, 50_000, 10, 2);
    let out2 = engine.on_message(&crossing).expect("decode ok");
    // 1 trade + 2 acks (resting filled, incoming filled)
    assert_eq!(out2.messages.len(), 3);

    // First message should decode back as a Trade via the header template id.
    let header = orders::message_header_codec::MessageHeaderDecoder::default()
        .wrap(orders::ReadBuf::new(&out2.messages[0]), 0);
    assert_eq!(header.template_id(), orders::trade_codec::SBE_TEMPLATE_ID);
}

#[test]
fn engine_cancel_round_trip() {
    let mut engine = Engine::new();
    let symbol = sym("ETHUSD");

    let new_order = encode_new_order(1, 100, symbol, WireSide::BUY, WireTimeInForce::GTC, 3_000, 2, 1);
    engine.on_message(&new_order).unwrap();

    let cancel = encode_cancel(1, 100, symbol, 2);
    let out = engine.on_message(&cancel).unwrap();
    assert_eq!(out.messages.len(), 1);

    let header = orders::message_header_codec::MessageHeaderDecoder::default()
        .wrap(orders::ReadBuf::new(&out.messages[0]), 0);
    assert_eq!(header.template_id(), orders::order_ack_codec::SBE_TEMPLATE_ID);
}

#[test]
fn decode_inbound_rejects_short_buffer() {
    let buf = [0u8; 2];
    assert!(decode_inbound(&buf).is_err());
}
