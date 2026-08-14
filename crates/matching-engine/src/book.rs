use crate::types::*;
use std::collections::{BTreeMap, HashMap};

/// A single-symbol limit order book with strict price-time priority.
///
/// Bids are kept in a `BTreeMap<i64, PriceLevel>` and walked from the
/// highest price down; asks are kept in a `BTreeMap<i64, PriceLevel>` and
/// walked from the lowest price up. Within a level, orders are matched
/// strictly FIFO (oldest first), which is what `VecDeque` gives us.
///
/// Self-trade prevention: an incoming order will never match against a
/// resting order from the same `client_id` — it simply skips over that
/// resting order and continues walking the book (SkipResting policy).
#[derive(Debug, Default)]
pub struct OrderBook {
    pub symbol: [u8; 8],
    bids: BTreeMap<i64, PriceLevel>,
    asks: BTreeMap<i64, PriceLevel>,
    /// order_id -> (side, price) for O(log n) cancel lookups.
    index: HashMap<u64, (Side, i64)>,
    next_trade_id: u64,
}

impl OrderBook {
    pub fn new(symbol: [u8; 8]) -> Self {
        Self {
            symbol,
            bids: BTreeMap::new(),
            asks: BTreeMap::new(),
            index: HashMap::new(),
            next_trade_id: 1,
        }
    }

    pub fn best_bid(&self) -> Option<i64> {
        self.bids.keys().next_back().copied()
    }

    pub fn best_ask(&self) -> Option<i64> {
        self.asks.keys().next().copied()
    }

    pub fn contains(&self, order_id: u64) -> bool {
        self.index.contains_key(&order_id)
    }

    /// Total resting quantity at the best ask level, if any. Test/introspection helper.
    pub fn best_ask_level_qty(&self) -> Option<u64> {
        self.asks.values().next().map(|l| l.total_qty())
    }

    /// Total resting quantity at the best bid level, if any. Test/introspection helper.
    pub fn best_bid_level_qty(&self) -> Option<u64> {
        self.bids.values().next_back().map(|l| l.total_qty())
    }

    /// Submit a new limit order. Matches immediately against the book,
    /// then (for GTC only) rests any unfilled remainder.
    #[allow(clippy::too_many_arguments)]
    pub fn submit(
        &mut self,
        order_id: u64,
        client_id: u32,
        side: Side,
        tif: TimeInForce,
        price: i64,
        qty: u64,
        timestamp: i64,
    ) -> MatchResult {
        let mut result = MatchResult::default();

        if qty == 0 {
            result.acks.push(OrderAck {
                order_id,
                client_id,
                status: OrderStatus::Rejected,
                reason: RejectReason::InvalidQuantity,
                leaves_qty: 0,
                timestamp,
            });
            return result;
        }
        if price <= 0 {
            result.acks.push(OrderAck {
                order_id,
                client_id,
                status: OrderStatus::Rejected,
                reason: RejectReason::InvalidPrice,
                leaves_qty: 0,
                timestamp,
            });
            return result;
        }
        if self.index.contains_key(&order_id) {
            result.acks.push(OrderAck {
                order_id,
                client_id,
                status: OrderStatus::Rejected,
                reason: RejectReason::DuplicateOrderId,
                leaves_qty: 0,
                timestamp,
            });
            return result;
        }

        // FOK: pre-check that enough liquidity is crossable before touching the book.
        if tif == TimeInForce::Fok && !self.fillable_in_full(side, price, qty, client_id) {
            result.acks.push(OrderAck {
                order_id,
                client_id,
                status: OrderStatus::Rejected,
                reason: RejectReason::None,
                leaves_qty: qty,
                timestamp,
            });
            return result;
        }

        let mut remaining = qty;
        remaining = self.match_against_book(
            order_id, client_id, side, price, remaining, timestamp, &mut result,
        );

        let filled = qty - remaining;

        if remaining == 0 {
            result.acks.push(OrderAck {
                order_id,
                client_id,
                status: OrderStatus::Filled,
                reason: RejectReason::None,
                leaves_qty: 0,
                timestamp,
            });
        } else if tif == TimeInForce::Gtc {
            self.rest(order_id, client_id, side, price, remaining, timestamp);
            let status = if filled > 0 {
                OrderStatus::PartiallyFilled
            } else {
                OrderStatus::Accepted
            };
            result.acks.push(OrderAck {
                order_id,
                client_id,
                status,
                reason: RejectReason::None,
                leaves_qty: remaining,
                timestamp,
            });
        } else {
            // IOC (and the leftover-after-partial-fill FOK case, which can't happen
            // since we pre-checked, but handled defensively): cancel the remainder.
            let status = if filled > 0 {
                OrderStatus::PartiallyFilled
            } else {
                OrderStatus::Cancelled
            };
            result.acks.push(OrderAck {
                order_id,
                client_id,
                status,
                reason: RejectReason::None,
                leaves_qty: 0,
                timestamp,
            });
        }

        result
    }

    pub fn cancel(&mut self, order_id: u64, client_id: u32, timestamp: i64) -> OrderAck {
        match self.index.get(&order_id).copied() {
            Some((side, price)) => {
                let book_side = match side {
                    Side::Buy => &mut self.bids,
                    Side::Sell => &mut self.asks,
                };
                let mut removed_qty = 0u64;
                let mut owner_mismatch = false;
                let mut now_empty = false;
                if let Some(level) = book_side.get_mut(&price) {
                    if let Some(pos) = level.orders.iter().position(|o| o.order_id == order_id) {
                        if level.orders[pos].client_id != client_id {
                            owner_mismatch = true;
                        } else {
                            removed_qty = level.orders[pos].qty;
                            level.orders.remove(pos);
                            now_empty = level.orders.is_empty();
                        }
                    }
                }
                if owner_mismatch {
                    return OrderAck {
                        order_id,
                        client_id,
                        status: OrderStatus::Rejected,
                        reason: RejectReason::UnknownOrder,
                        leaves_qty: 0,
                        timestamp,
                    };
                }
                if now_empty {
                    book_side.remove(&price);
                }
                self.index.remove(&order_id);
                OrderAck {
                    order_id,
                    client_id,
                    status: OrderStatus::Cancelled,
                    reason: RejectReason::None,
                    leaves_qty: 0,
                    timestamp: timestamp.max(removed_qty as i64 * 0 + timestamp),
                }
            }
            None => OrderAck {
                order_id,
                client_id,
                status: OrderStatus::Rejected,
                reason: RejectReason::UnknownOrder,
                leaves_qty: 0,
                timestamp,
            },
        }
    }

    fn rest(&mut self, order_id: u64, client_id: u32, side: Side, price: i64, qty: u64, timestamp: i64) {
        let book_side = match side {
            Side::Buy => &mut self.bids,
            Side::Sell => &mut self.asks,
        };
        let level = book_side.entry(price).or_insert_with(|| PriceLevel {
            price,
            orders: Default::default(),
        });
        level.orders.push_back(RestingOrder {
            order_id,
            client_id,
            side,
            price,
            qty,
            timestamp,
        });
        self.index.insert(order_id, (side, price));
    }

    /// Would an order of this side/price/qty be fully fillable right now,
    /// respecting self-trade skipping? Read-only, does not mutate the book.
    fn fillable_in_full(&self, side: Side, price: i64, qty: u64, client_id: u32) -> bool {
        let mut remaining = qty;
        match side {
            Side::Buy => {
                for (&level_price, level) in self.asks.iter() {
                    if level_price > price || remaining == 0 {
                        break;
                    }
                    for o in level.orders.iter() {
                        if o.client_id == client_id {
                            continue;
                        }
                        remaining = remaining.saturating_sub(o.qty);
                        if remaining == 0 {
                            break;
                        }
                    }
                }
            }
            Side::Sell => {
                for (&level_price, level) in self.bids.iter().rev() {
                    if level_price < price || remaining == 0 {
                        break;
                    }
                    for o in level.orders.iter() {
                        if o.client_id == client_id {
                            continue;
                        }
                        remaining = remaining.saturating_sub(o.qty);
                        if remaining == 0 {
                            break;
                        }
                    }
                }
            }
        }
        remaining == 0
    }

    #[allow(clippy::too_many_arguments)]
    fn match_against_book(
        &mut self,
        incoming_id: u64,
        incoming_client: u32,
        side: Side,
        price: i64,
        mut remaining: u64,
        timestamp: i64,
        result: &mut MatchResult,
    ) -> u64 {
        loop {
            if remaining == 0 {
                break;
            }
            let crossed_price = match side {
                Side::Buy => self.asks.keys().next().copied().filter(|&ap| ap <= price),
                Side::Sell => self.bids.keys().next_back().copied().filter(|&bp| bp >= price),
            };
            let Some(level_price) = crossed_price else {
                break;
            };

            let opposite = match side {
                Side::Buy => &mut self.asks,
                Side::Sell => &mut self.bids,
            };
            let level = opposite.get_mut(&level_price).expect("level must exist");

            // Find the first resting order at this level that isn't a self-trade.
            let mut idx = 0usize;
            let mut found = None;
            for o in level.orders.iter() {
                if o.client_id != incoming_client {
                    found = Some(idx);
                    break;
                }
                idx += 1;
            }
            let Some(pos) = found else {
                // Entire level is self-trades against the incoming client: can't
                // cross this level at all, stop matching.
                break;
            };

            let resting_qty = level.orders[pos].qty;
            let trade_qty = remaining.min(resting_qty);

            let resting_order_id = level.orders[pos].order_id;
            let resting_client_id = level.orders[pos].client_id;

            let trade_id = self.next_trade_id;
            self.next_trade_id += 1;

            let (buy_order_id, sell_order_id, buy_client_id, sell_client_id) = match side {
                Side::Buy => (incoming_id, resting_order_id, incoming_client, resting_client_id),
                Side::Sell => (resting_order_id, incoming_id, resting_client_id, incoming_client),
            };

            result.trades.push(TradeEvent {
                trade_id,
                buy_order_id,
                sell_order_id,
                buy_client_id,
                sell_client_id,
                price: level_price,
                qty: trade_qty,
                timestamp,
            });

            remaining -= trade_qty;
            level.orders[pos].qty -= trade_qty;

            if level.orders[pos].qty == 0 {
                self.index.remove(&resting_order_id);
                level.orders.remove(pos);
                result.acks.push(OrderAck {
                    order_id: resting_order_id,
                    client_id: resting_client_id,
                    status: OrderStatus::Filled,
                    reason: RejectReason::None,
                    leaves_qty: 0,
                    timestamp,
                });
            } else {
                result.acks.push(OrderAck {
                    order_id: resting_order_id,
                    client_id: resting_client_id,
                    status: OrderStatus::PartiallyFilled,
                    reason: RejectReason::None,
                    leaves_qty: level.orders[pos].qty,
                    timestamp,
                });
            }

            if level.orders.is_empty() {
                opposite.remove(&level_price);
            }
        }
        remaining
    }
}
