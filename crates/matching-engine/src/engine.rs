use crate::book::OrderBook;
use crate::codec::{decode_inbound, encode_ack, encode_trade, DecodeError, InboundMessage};
use crate::types::MatchResult;
use std::collections::HashMap;

/// Every event produced by processing one inbound message, pre-encoded to
/// SBE bytes ready to publish (e.g. onto an Aeron log/egress stream).
#[derive(Debug, Default)]
pub struct EncodedOutbound {
    pub messages: Vec<Vec<u8>>,
}

/// A deterministic, single-threaded, multi-symbol matching engine.
///
/// This is the piece that is meant to be driven by a replicated log
/// (Aeron Cluster's `on_session_message` / consensus log). Given the same
/// sequence of inbound SBE messages, every replica produces byte-identical
/// output, which is what makes cluster replication sound.
#[derive(Default)]
pub struct Engine {
    books: HashMap<[u8; 8], OrderBook>,
}

impl Engine {
    pub fn new() -> Self {
        Self {
            books: HashMap::new(),
        }
    }

    fn book_mut(&mut self, symbol: [u8; 8]) -> &mut OrderBook {
        self.books.entry(symbol).or_insert_with(|| OrderBook::new(symbol))
    }

    /// Feed one raw SBE-encoded inbound message (NewOrder or CancelOrder)
    /// into the engine, returning the SBE-encoded OrderAck/Trade messages
    /// it produced, in deterministic order (acks/trades interleaved in the
    /// order the match loop generated them, incoming ack last).
    pub fn on_message(&mut self, buf: &[u8]) -> Result<EncodedOutbound, DecodeError> {
        let msg = decode_inbound(buf)?;
        let mut out = EncodedOutbound::default();

        match msg {
            InboundMessage::NewOrder {
                order_id,
                client_id,
                symbol,
                side,
                tif,
                price,
                qty,
                timestamp,
            } => {
                let book = self.book_mut(symbol);
                let result: MatchResult =
                    book.submit(order_id, client_id, side, tif, price, qty, timestamp);
                self.encode_result(&result, symbol, &mut out);
            }
            InboundMessage::CancelOrder {
                order_id,
                client_id,
                symbol,
                timestamp,
            } => {
                let book = self.book_mut(symbol);
                let ack = book.cancel(order_id, client_id, timestamp);
                let mut buf = [0u8; 128];
                let n = encode_ack(&ack, &mut buf);
                out.messages.push(buf[..n].to_vec());
            }
        }

        Ok(out)
    }

    fn encode_result(&self, result: &MatchResult, symbol: [u8; 8], out: &mut EncodedOutbound) {
        for trade in &result.trades {
            let mut buf = [0u8; 128];
            let n = encode_trade(trade, symbol, &mut buf);
            out.messages.push(buf[..n].to_vec());
        }
        for ack in &result.acks {
            let mut buf = [0u8; 128];
            let n = encode_ack(ack, &mut buf);
            out.messages.push(buf[..n].to_vec());
        }
    }

    pub fn book(&self, symbol: &[u8; 8]) -> Option<&OrderBook> {
        self.books.get(symbol)
    }
}
