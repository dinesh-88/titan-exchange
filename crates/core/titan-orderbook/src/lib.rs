//! Correctness-first sorted price levels and FIFO queues.
use std::collections::{BTreeMap, HashMap, VecDeque};
use titan_types::{OrderId, ParticipantId, Price, Quantity, Side};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RestingOrder {
    pub id: OrderId,
    pub participant: ParticipantId,
    pub side: Side,
    pub price: Price,
    pub remaining: Quantity,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Fill {
    pub maker: RestingOrder,
    pub quantity: Quantity,
    pub maker_filled: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BookError {
    DuplicateOrder,
    OrderNotFound,
    UnauthorizedParticipant,
}

type Levels = BTreeMap<Price, VecDeque<RestingOrder>>;

#[derive(Debug, Default)]
pub struct OrderBook {
    bids: Levels,
    asks: Levels,
    index: HashMap<OrderId, (Side, Price)>,
}

impl OrderBook {
    fn levels(&self, side: Side) -> &Levels {
        match side {
            Side::Buy => &self.bids,
            Side::Sell => &self.asks,
        }
    }

    fn levels_mut(&mut self, side: Side) -> &mut Levels {
        match side {
            Side::Buy => &mut self.bids,
            Side::Sell => &mut self.asks,
        }
    }

    /// Number of active orders; used for a conservative event capacity bound.
    pub fn active_order_count(&self) -> usize { self.index.len() }

    pub fn best_price(&self, side: Side) -> Option<Price> {
        match side {
            Side::Buy => self.bids.last_key_value().map(|(price, _)| *price),
            Side::Sell => self.asks.first_key_value().map(|(price, _)| *price),
        }
    }

    pub fn get(&self, id: OrderId) -> Option<&RestingOrder> {
        let &(side, price) = self.index.get(&id)?;
        self.levels(side).get(&price)?.iter().find(|order| order.id == id)
    }

    pub fn insert(&mut self, order: RestingOrder) -> Result<(), BookError> {
        if self.index.contains_key(&order.id) {
            return Err(BookError::DuplicateOrder);
        }
        self.levels_mut(order.side).entry(order.price).or_default().push_back(order);
        self.index.insert(order.id, (order.side, order.price));
        Ok(())
    }

    pub fn match_one(&mut self, taker_side: Side, limit: Price, wanted: Quantity) -> Option<Fill> {
        let side = taker_side.opposite();
        let price = self.best_price(side)?;
        if !taker_side.crosses(limit, price) {
            return None;
        }
        let (fill, empty) = {
            let queue = self.levels_mut(side).get_mut(&price).expect("price level exists");
            let front = queue.front_mut().expect("nonempty level");
            let maker = *front;
            let executed = wanted.get().min(maker.remaining.get());
            let remaining = maker.remaining.get() - executed;
            if let Some(quantity) = Quantity::new(remaining) {
                front.remaining = quantity;
            } else {
                queue.pop_front();
            }
            (Fill { maker, quantity: Quantity::new(executed).expect("positive fill"), maker_filled: remaining == 0 }, queue.is_empty())
        };
        if fill.maker_filled {
            self.index.remove(&fill.maker.id);
        }
        if empty {
            self.levels_mut(side).remove(&price);
        }
        Some(fill)
    }

    pub fn cancel(&mut self, id: OrderId, participant: ParticipantId) -> Result<RestingOrder, BookError> {
        let order = *self.get(id).ok_or(BookError::OrderNotFound)?;
        if order.participant != participant {
            return Err(BookError::UnauthorizedParticipant);
        }
        let empty = {
            let queue = self.levels_mut(order.side).get_mut(&order.price).expect("indexed price exists");
            let offset = queue.iter().position(|o| o.id == id).expect("indexed order exists");
            queue.remove(offset);
            queue.is_empty()
        };
        self.index.remove(&id);
        if empty {
            self.levels_mut(order.side).remove(&order.price);
        }
        Ok(order)
    }

    pub fn orders(&self, side: Side) -> Vec<RestingOrder> {
        let levels = self.levels(side);
        match side {
            Side::Buy => levels.values().rev().flatten().copied().collect(),
            Side::Sell => levels.values().flatten().copied().collect(),
        }
    }

    pub fn validate_invariants(&self) -> Result<(), &'static str> {
        if matches!((self.best_price(Side::Buy), self.best_price(Side::Sell)), (Some(bid), Some(ask)) if bid >= ask) {
            return Err("crossed book");
        }
        let mut count = 0;
        for side in [Side::Buy, Side::Sell] {
            for (price, queue) in self.levels(side) {
                if queue.is_empty() {
                    return Err("empty level");
                }
                let mut last_id = None;
                for order in queue {
                    if order.side != side || order.price != *price || self.index.get(&order.id) != Some(&(side, *price)) {
                        return Err("index or level mismatch");
                    }
                    if last_id.is_some_and(|id| id >= order.id) {
                        return Err("FIFO priority mismatch");
                    }
                    last_id = Some(order.id);
                    count += 1;
                }
            }
        }
        if count != self.index.len() {
            return Err("index size mismatch");
        }
        Ok(())
    }
}
