use std::collections::BTreeMap;

use crossbeam_channel::Sender;

use crate::core::{RowRef, RowView};
use crate::error::{Error, Result};
use crate::runtime::EdgeExchange;

pub(crate) type OutputKey = Option<String>;

#[derive(Clone)]
pub(crate) enum StreamRecord {
    Data(RowRef),
    End,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct ExchangeSet {
    exchanges: BTreeMap<OutputKey, Vec<Exchange>>,
}

impl ExchangeSet {
    pub(crate) fn add_exchange(&mut self, output: OutputKey, exchange: Exchange) {
        self.exchanges.entry(output).or_default().push(exchange);
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.exchanges.is_empty()
    }

    pub(crate) fn emit(&mut self, output: Option<&str>, row: RowView<'_>) -> Result<()> {
        let key = output.map(ToString::to_string);
        let Some(exchanges) = self.exchanges.get_mut(&key) else {
            return Ok(());
        };

        let row = row.into_row_ref();
        for exchange in exchanges {
            exchange.emit(row.clone())?;
        }
        Ok(())
    }

    pub(crate) fn end(&self) -> Result<()> {
        for exchanges in self.exchanges.values() {
            for exchange in exchanges {
                exchange.end()?;
            }
        }
        Ok(())
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Exchange {
    partitioner: Partitioner,
    senders: Vec<Sender<StreamRecord>>,
}

impl Exchange {
    pub(crate) fn new(partitioner: Partitioner, senders: Vec<Sender<StreamRecord>>) -> Self {
        Self { partitioner, senders }
    }

    fn emit(&mut self, row: RowRef) -> Result<()> {
        let Some(index) = self.partitioner.select(&row, self.senders.len()) else {
            return Ok(());
        };
        let Some(sender) = self.senders.get(index) else {
            return Err(Error::message(format!(
                "partitioner selected sender index {index}, but exchange has {} senders",
                self.senders.len()
            )));
        };
        sender
            .send(StreamRecord::Data(row))
            .map_err(|err| Error::message(format!("failed to send row to downstream chain: {err}")))
    }

    fn end(&self) -> Result<()> {
        for sender in &self.senders {
            sender
                .send(StreamRecord::End)
                .map_err(|err| Error::message(format!("failed to send end to downstream chain: {err}")))?;
        }
        Ok(())
    }
}

#[derive(Clone, Debug)]
pub(crate) enum Partitioner {
    Forward,
    Rebalance { next: usize },
    KeyBy { keys: Vec<String>, next: usize },
}

impl Partitioner {
    pub(crate) fn from_edge_exchange(exchange: &EdgeExchange) -> Self {
        match exchange {
            EdgeExchange::Forward => Self::Forward,
            EdgeExchange::Rebalance => Self::Rebalance { next: 0 },
            EdgeExchange::KeyBy(keys) => Self::KeyBy {
                keys: keys.clone(),
                next: 0,
            },
        }
    }

    fn select(&mut self, _row: &RowRef, sender_count: usize) -> Option<usize> {
        if sender_count == 0 {
            return None;
        }

        match self {
            Partitioner::Forward => Some(0),
            Partitioner::Rebalance { next } => {
                let selected = *next % sender_count;
                *next = (*next + 1) % sender_count;
                Some(selected)
            }
            Partitioner::KeyBy { keys, next } => {
                let _key_count = keys.len();
                let selected = *next % sender_count;
                *next = (*next + 1) % sender_count;
                Some(selected)
            }
        }
    }
}
