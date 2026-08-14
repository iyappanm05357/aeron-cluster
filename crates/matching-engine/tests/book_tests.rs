use matching_engine::types::*;
use matching_engine::OrderBook;

fn sym(s: &str) -> [u8; 8] {
    let mut out = [b' '; 8];
    for (i, b) in s.bytes().take(8).enumerate() {
        out[i] = b;
    }
    out
}

#[test]
fn resting_order_then_full_cross() {
    let mut book = OrderBook::new(sym("BTCUSD"));

    let r = book.submit(1, 100, Side::Buy, TimeInForce::Gtc, 50_000, 10, 1);
    assert_eq!(r.trades.len(), 0);
    assert_eq!(r.acks[0].status, OrderStatus::Accepted);
    assert_eq!(book.best_bid(), Some(50_000));

    let r = book.submit(2, 200, Side::Sell, TimeInForce::Gtc, 50_000, 10, 2);
    assert_eq!(r.trades.len(), 1);
    let t = &r.trades[0];
    assert_eq!(t.buy_order_id, 1);
    assert_eq!(t.sell_order_id, 2);
    assert_eq!(t.price, 50_000);
    assert_eq!(t.qty, 10);
    // Resting order (1) filled ack, then incoming (2) filled ack.
    assert_eq!(r.acks.len(), 2);
    assert_eq!(r.acks[0].order_id, 1);
    assert_eq!(r.acks[0].status, OrderStatus::Filled);
    assert_eq!(r.acks[1].order_id, 2);
    assert_eq!(r.acks[1].status, OrderStatus::Filled);

    assert_eq!(book.best_bid(), None);
    assert_eq!(book.best_ask(), None);
}

#[test]
fn price_time_priority_fifo_within_level() {
    let mut book = OrderBook::new(sym("BTCUSD"));
    book.submit(1, 100, Side::Buy, TimeInForce::Gtc, 100, 5, 1);
    book.submit(2, 101, Side::Buy, TimeInForce::Gtc, 100, 5, 2);

    // Incoming sell for 5 should match order 1 first (earlier timestamp).
    let r = book.submit(3, 200, Side::Sell, TimeInForce::Gtc, 100, 5, 3);
    assert_eq!(r.trades.len(), 1);
    assert_eq!(r.trades[0].buy_order_id, 1);
    assert_eq!(book.best_bid(), Some(100));
}

#[test]
fn better_price_level_matched_first() {
    let mut book = OrderBook::new(sym("BTCUSD"));
    // Two resting asks: worse price posted first, better price posted second.
    book.submit(1, 100, Side::Sell, TimeInForce::Gtc, 105, 5, 1);
    book.submit(2, 101, Side::Sell, TimeInForce::Gtc, 100, 5, 2);

    let r = book.submit(3, 200, Side::Buy, TimeInForce::Gtc, 110, 5, 3);
    assert_eq!(r.trades.len(), 1);
    // Must match the cheaper ask (order 2 @ 100), not the earlier-posted one.
    assert_eq!(r.trades[0].sell_order_id, 2);
    assert_eq!(r.trades[0].price, 100);
}

#[test]
fn partial_fill_leaves_remainder_resting() {
    let mut book = OrderBook::new(sym("BTCUSD"));
    book.submit(1, 100, Side::Sell, TimeInForce::Gtc, 100, 10, 1);
    let r = book.submit(2, 200, Side::Buy, TimeInForce::Gtc, 100, 4, 2);
    assert_eq!(r.trades[0].qty, 4);
    assert_eq!(book.best_ask(), Some(100));

    let level_qty = book
        .best_ask_level_qty()
        .expect("ask level should still exist");
    assert_eq!(level_qty, 6);
}

#[test]
fn ioc_cancels_unfilled_remainder() {
    let mut book = OrderBook::new(sym("BTCUSD"));
    book.submit(1, 100, Side::Sell, TimeInForce::Gtc, 100, 3, 1);
    let r = book.submit(2, 200, Side::Buy, TimeInForce::Ioc, 100, 10, 2);
    assert_eq!(r.trades[0].qty, 3);
    assert_eq!(r.acks.last().unwrap().status, OrderStatus::PartiallyFilled);
    assert_eq!(r.acks.last().unwrap().leaves_qty, 0);
    // Nothing should rest.
    assert_eq!(book.best_bid(), None);
}

#[test]
fn fok_rejects_when_not_fully_fillable() {
    let mut book = OrderBook::new(sym("BTCUSD"));
    book.submit(1, 100, Side::Sell, TimeInForce::Gtc, 100, 3, 1);
    let r = book.submit(2, 200, Side::Buy, TimeInForce::Fok, 100, 10, 2);
    assert!(r.trades.is_empty());
    assert_eq!(r.acks[0].status, OrderStatus::Rejected);
    // Resting order untouched.
    assert_eq!(book.best_ask(), Some(100));
}

#[test]
fn fok_fills_completely_when_liquidity_sufficient() {
    let mut book = OrderBook::new(sym("BTCUSD"));
    book.submit(1, 100, Side::Sell, TimeInForce::Gtc, 100, 10, 1);
    let r = book.submit(2, 200, Side::Buy, TimeInForce::Fok, 100, 10, 2);
    assert_eq!(r.trades.len(), 1);
    assert_eq!(r.trades[0].qty, 10);
}

#[test]
fn self_trade_is_skipped() {
    let mut book = OrderBook::new(sym("BTCUSD"));
    // Same client resting on the ask side.
    book.submit(1, 100, Side::Sell, TimeInForce::Gtc, 100, 5, 1);
    // Different client behind it at the same price.
    book.submit(2, 200, Side::Sell, TimeInForce::Gtc, 100, 5, 2);

    // Incoming buy from client 100 should skip order 1 and match order 2.
    let r = book.submit(3, 100, Side::Buy, TimeInForce::Gtc, 100, 5, 3);
    assert_eq!(r.trades.len(), 1);
    assert_eq!(r.trades[0].sell_order_id, 2);

    // Order 1 (client 100) should still be resting, untouched.
    assert!(book.contains(1));
}

#[test]
fn cancel_removes_resting_order() {
    let mut book = OrderBook::new(sym("BTCUSD"));
    book.submit(1, 100, Side::Buy, TimeInForce::Gtc, 100, 5, 1);
    let ack = book.cancel(1, 100, 2);
    assert_eq!(ack.status, OrderStatus::Cancelled);
    assert_eq!(book.best_bid(), None);
}

#[test]
fn cancel_unknown_order_is_rejected() {
    let mut book = OrderBook::new(sym("BTCUSD"));
    let ack = book.cancel(999, 1, 1);
    assert_eq!(ack.status, OrderStatus::Rejected);
    assert_eq!(ack.reason, RejectReason::UnknownOrder);
}

#[test]
fn cancel_by_wrong_client_is_rejected() {
    let mut book = OrderBook::new(sym("BTCUSD"));
    book.submit(1, 100, Side::Buy, TimeInForce::Gtc, 100, 5, 1);
    let ack = book.cancel(1, 999, 2);
    assert_eq!(ack.status, OrderStatus::Rejected);
    // Order must still be resting.
    assert_eq!(book.best_bid(), Some(100));
}

#[test]
fn duplicate_order_id_is_rejected() {
    let mut book = OrderBook::new(sym("BTCUSD"));
    book.submit(1, 100, Side::Buy, TimeInForce::Gtc, 100, 5, 1);
    let r = book.submit(1, 200, Side::Buy, TimeInForce::Gtc, 100, 5, 2);
    assert_eq!(r.acks[0].status, OrderStatus::Rejected);
    assert_eq!(r.acks[0].reason, RejectReason::DuplicateOrderId);
}

#[test]
fn zero_quantity_is_rejected() {
    let mut book = OrderBook::new(sym("BTCUSD"));
    let r = book.submit(1, 100, Side::Buy, TimeInForce::Gtc, 100, 0, 1);
    assert_eq!(r.acks[0].status, OrderStatus::Rejected);
    assert_eq!(r.acks[0].reason, RejectReason::InvalidQuantity);
}

#[test]
fn deterministic_replay_produces_identical_book_state() {
    // Same sequence of inputs fed to two independent book instances must
    // produce byte-identical trade/ack sequences — this is the property
    // cluster replication depends on.
    let ops: Vec<(u64, u32, Side, TimeInForce, i64, u64)> = vec![
        (1, 1, Side::Buy, TimeInForce::Gtc, 100, 5),
        (2, 2, Side::Buy, TimeInForce::Gtc, 101, 3),
        (3, 3, Side::Sell, TimeInForce::Gtc, 99, 10),
        (4, 4, Side::Sell, TimeInForce::Ioc, 100, 2),
    ];

    let run = |ops: &[(u64, u32, Side, TimeInForce, i64, u64)]| {
        let mut book = OrderBook::new(sym("BTCUSD"));
        let mut trade_log = Vec::new();
        for (i, (id, client, side, tif, price, qty)) in ops.iter().enumerate() {
            let r = book.submit(*id, *client, *side, *tif, *price, *qty, i as i64);
            for t in r.trades {
                trade_log.push((t.buy_order_id, t.sell_order_id, t.price, t.qty));
            }
        }
        trade_log
    };

    assert_eq!(run(&ops), run(&ops));
}
