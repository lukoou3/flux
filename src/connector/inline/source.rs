use std::time::{Duration, Instant};

use crate::connector::{Source, SourcePollResult};
use crate::error::{Error, Result};
use crate::format::Decoder;

pub struct InlineSource {
    decoder: Box<dyn Decoder>,
    data: Vec<Vec<u8>>,
    rows_per_second: i32,
    number_of_rows: i64,
    millis_per_row: u64,
    index: usize,
    emitted: i64,
    next_emit_at: Option<Instant>,
}

impl InlineSource {
    pub fn new(
        decoder: Box<dyn Decoder>,
        data: Vec<Vec<u8>>,
        rows_per_second: i32,
        number_of_rows: i64,
        millis_per_row: u64,
    ) -> Self {
        Self {
            decoder,
            data,
            rows_per_second,
            number_of_rows,
            millis_per_row,
            index: 0,
            emitted: 0,
            next_emit_at: None,
        }
    }

    fn rows_limit(&self) -> i64 {
        if self.number_of_rows < 0 {
            i64::MAX
        } else {
            self.number_of_rows
        }
    }

    fn next_interval(&self) -> Option<Duration> {
        if self.millis_per_row > 0 {
            Some(Duration::from_millis(self.millis_per_row))
        } else if self.rows_per_second > 0 {
            Some(Duration::from_secs_f64(1.0 / f64::from(self.rows_per_second)))
        } else {
            None
        }
    }
}

impl Source for InlineSource {
    fn open(&mut self) -> Result<()> {
        if self.data.is_empty() {
            return Err(Error::message("inline source data is empty"));
        }
        self.index = 0;
        self.emitted = 0;
        self.next_emit_at = Some(Instant::now());
        Ok(())
    }

    fn poll_next(&mut self) -> Result<SourcePollResult> {
        if self.emitted >= self.rows_limit() {
            return Ok(SourcePollResult::End);
        }

        if let Some(next_emit_at) = self.next_emit_at {
            if Instant::now() < next_emit_at {
                return Ok(SourcePollResult::Idle);
            }
        }

        let row = self.decoder.decode(&self.data[self.index])?;
        self.index = (self.index + 1) % self.data.len();
        self.emitted += 1;
        self.next_emit_at = self.next_interval().map(|interval| Instant::now() + interval);
        Ok(SourcePollResult::Data(row))
    }
}
