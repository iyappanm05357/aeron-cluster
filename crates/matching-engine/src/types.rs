use std::collections::VecDeque;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Buy,
    Sell,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimeInForce {
    Gtc,
    Ioc,
    Fok,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OrderStatus {
    Accepted,
    Rejected,
    Cancelled,
    Filled,
    PartiallyFilled,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RejectReason {
    None,
    UnknownOrder,
    DuplicateOrderId,
    InvalidQuantity,
    InvalidPrice,
    SelfTrade,
}

/// A resting order sitting in the book.
#[derive(Debug, Clone)]
pub struct RestingOrder {
    pub order_id: u64,
    pub client_id: u32,
    pub side: Side,
    pub price: i64,
    pub qty: u64,
    pub timestamp: i64,
}

/// Result of submitting a new order: the ack for the incoming order,
/// any trades generated, and acks for resting orders that were fully filled.
#[derive(Debug, Default)]
pub struct MatchResult {
    pub acks: Vec<OrderAck>,
    pub trades: Vec<TradeEvent>,
}

#[derive(Debug, Clone)]
pub struct OrderAck {
    pub order_id: u64,
    pub client_id: u32,
    pub status: OrderStatus,
    pub reason: RejectReason,
    pub leaves_qty: u64,
    pub timestamp: i64,
}

#[derive(Debug, Clone)]
pub struct TradeEvent {
    pub trade_id: u64,
    pub buy_order_id: u64,
    pub sell_order_id: u64,
    pub buy_client_id: u32,
    pub sell_client_id: u32,
    pub price: i64,
    pub qty: u64,
    pub timestamp: i64,
}

/// FIFO queue of resting orders at a single price level.
#[derive(Debug, Default)]
pub struct PriceLevel {
    pub price: i64,
    pub orders: VecDeque<RestingOrder>,
}

impl PriceLevel {
    pub fn total_qty(&self) -> u64 {
        self.orders.iter().map(|o| o.qty).sum()
    }
}
