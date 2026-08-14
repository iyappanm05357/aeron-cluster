//! Encode/decode glue between the `orders` SBE codec crate and the
//! matching engine's domain types.

use crate::types::{OrderAck, OrderStatus, RejectReason, Side, TimeInForce, TradeEvent};
use orders::cancel_order_codec::decoder::CancelOrderDecoder;
use orders::cancel_order_codec::SBE_TEMPLATE_ID as CANCEL_ORDER_TEMPLATE_ID;
use orders::message_header_codec::MessageHeaderDecoder;
use orders::new_order_codec::decoder::NewOrderDecoder;
use orders::new_order_codec::SBE_TEMPLATE_ID as NEW_ORDER_TEMPLATE_ID;
use orders::order_ack_codec::encoder::OrderAckEncoder;
use orders::order_status::OrderStatus as WireOrderStatus;
use orders::reject_reason::RejectReason as WireRejectReason;
use orders::side::Side as WireSide;
use orders::time_in_force::TimeInForce as WireTimeInForce;
use orders::trade_codec::encoder::TradeEncoder;
use orders::{ReadBuf, WriteBuf};

pub const HEADER_LEN: usize = orders::message_header_codec::ENCODED_LENGTH;

/// The two inbound message kinds we accept off the wire (Aeron fragment payload).
pub enum InboundMessage {
    NewOrder {
        order_id: u64,
        client_id: u32,
        symbol: [u8; 8],
        side: Side,
        tif: TimeInForce,
        price: i64,
        qty: u64,
        timestamp: i64,
    },
    CancelOrder {
        order_id: u64,
        client_id: u32,
        symbol: [u8; 8],
        timestamp: i64,
    },
}

#[derive(Debug)]
pub enum DecodeError {
    UnknownTemplateId(u16),
    UnknownEnumValue,
    BufferTooShort,
}

/// Peek the SBE message header and decode into a domain-level `InboundMessage`.
pub fn decode_inbound(buf: &[u8]) -> Result<InboundMessage, DecodeError> {
    if buf.len() < HEADER_LEN {
        return Err(DecodeError::BufferTooShort);
    }
    let read = ReadBuf::new(buf);
    let header = MessageHeaderDecoder::default().wrap(read, 0);
    let template_id = header.template_id();

    match template_id {
        id if id == NEW_ORDER_TEMPLATE_ID => {
            let dec = NewOrderDecoder::default().header(header, 0);
            let side = match dec.side() {
                WireSide::BUY => Side::Buy,
                WireSide::SELL => Side::Sell,
                WireSide::NullVal => return Err(DecodeError::UnknownEnumValue),
            };
            let tif = match dec.time_in_force() {
                WireTimeInForce::GTC => TimeInForce::Gtc,
                WireTimeInForce::IOC => TimeInForce::Ioc,
                WireTimeInForce::FOK => TimeInForce::Fok,
                WireTimeInForce::NullVal => return Err(DecodeError::UnknownEnumValue),
            };
            Ok(InboundMessage::NewOrder {
                order_id: dec.order_id(),
                client_id: dec.client_id(),
                symbol: dec.symbol(),
                side,
                tif,
                price: dec.price(),
                qty: dec.quantity(),
                timestamp: dec.timestamp(),
            })
        }
        id if id == CANCEL_ORDER_TEMPLATE_ID => {
            let dec = CancelOrderDecoder::default().header(header, 0);
            Ok(InboundMessage::CancelOrder {
                order_id: dec.order_id(),
                client_id: dec.client_id(),
                symbol: dec.symbol(),
                timestamp: dec.timestamp(),
            })
        }
        other => Err(DecodeError::UnknownTemplateId(other)),
    }
}

fn wire_status(s: OrderStatus) -> WireOrderStatus {
    match s {
        OrderStatus::Accepted => WireOrderStatus::ACCEPTED,
        OrderStatus::Rejected => WireOrderStatus::REJECTED,
        OrderStatus::Cancelled => WireOrderStatus::CANCELLED,
        OrderStatus::Filled => WireOrderStatus::FILLED,
        OrderStatus::PartiallyFilled => WireOrderStatus::PARTIALLY_FILLED,
    }
}

fn wire_reason(r: RejectReason) -> WireRejectReason {
    match r {
        RejectReason::None => WireRejectReason::NONE,
        RejectReason::UnknownOrder => WireRejectReason::UNKNOWN_ORDER,
        RejectReason::DuplicateOrderId => WireRejectReason::DUPLICATE_ORDER_ID,
        RejectReason::InvalidQuantity => WireRejectReason::INVALID_QUANTITY,
        RejectReason::InvalidPrice => WireRejectReason::INVALID_PRICE,
        RejectReason::SelfTrade => WireRejectReason::SELF_TRADE,
    }
}

/// Encode an `OrderAck` into `out`, returning the number of bytes written.
pub fn encode_ack(ack: &OrderAck, out: &mut [u8]) -> usize {
    let msg = OrderAckEncoder::default().wrap(WriteBuf::new(out), HEADER_LEN);
    let mut header = msg.header(0);
    let mut enc = header.parent().expect("header parent");
    enc.order_id(ack.order_id);
    enc.client_id(ack.client_id);
    enc.status(wire_status(ack.status));
    enc.reason(wire_reason(ack.reason));
    enc.leaves_qty(ack.leaves_qty);
    enc.timestamp(ack.timestamp);
    HEADER_LEN + enc.encoded_length()
}

/// Encode a `TradeEvent` into `out`, returning the number of bytes written.
pub fn encode_trade(trade: &TradeEvent, symbol: [u8; 8], out: &mut [u8]) -> usize {
    let msg = TradeEncoder::default().wrap(WriteBuf::new(out), HEADER_LEN);
    let mut header = msg.header(0);
    let mut enc = header.parent().expect("header parent");
    enc.trade_id(trade.trade_id);
    enc.buy_order_id(trade.buy_order_id);
    enc.sell_order_id(trade.sell_order_id);
    enc.buy_client_id(trade.buy_client_id);
    enc.sell_client_id(trade.sell_client_id);
    enc.symbol(&symbol);
    enc.price(trade.price);
    enc.quantity(trade.qty);
    enc.timestamp(trade.timestamp);
    HEADER_LEN + enc.encoded_length()
}
