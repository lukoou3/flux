use std::time::{Duration, Instant};

use crate::connector::{Source, SourcePollResult};
use crate::error::{Error, Result};
use crate::format::Decoder;
use crate::runtime::RuntimeContext;

pub struct InlineSource {
    decoder: Box<dyn Decoder>,
    data: Vec<Vec<u8>>,
    rows_per_second: i32,
    rows_per_second_for_subtask: i32,
    number_of_rows: i64,
    rows_for_subtask: i64,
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
            rows_per_second_for_subtask: rows_per_second,
            number_of_rows,
            rows_for_subtask: number_of_rows,
            millis_per_row,
            index: 0,
            emitted: 0,
            next_emit_at: None,
        }
    }

    fn rows_limit(&self) -> i64 {
        if self.rows_for_subtask < 0 {
            i64::MAX
        } else {
            self.rows_for_subtask
        }
    }

    fn next_interval(&self) -> Option<Duration> {
        if self.millis_per_row > 0 {
            Some(Duration::from_millis(self.millis_per_row))
        } else if self.rows_per_second_for_subtask > 0 {
            Some(Duration::from_secs_f64(1.0 / f64::from(self.rows_per_second_for_subtask)))
        } else {
            None
        }
    }
}

impl Source for InlineSource {
    fn open(&mut self, context: &RuntimeContext) -> Result<()> {
        if self.data.is_empty() {
            return Err(Error::message("inline source data is empty"));
        }
        self.rows_for_subtask = rows_for_subtask(self.number_of_rows, context.subtask_index, context.subtask_parallelism);
        self.rows_per_second_for_subtask =
            rows_per_second_for_subtask(self.rows_per_second, context.subtask_index, context.subtask_parallelism);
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

fn rows_for_subtask(number_of_rows: i64, subtask_index: u16, subtask_parallelism: u16) -> i64 {
    if number_of_rows < 0 {
        return i64::MAX;
    }

    let parallelism = i64::from(subtask_parallelism);
    let index = i64::from(subtask_index);
    let base = number_of_rows / parallelism;
    let extra = number_of_rows % parallelism;
    base + i64::from(index < extra)
}

fn rows_per_second_for_subtask(rows_per_second: i32, subtask_index: u16, subtask_parallelism: u16) -> i32 {
    if rows_per_second < 0 {
        return rows_per_second;
    }

    let parallelism = i32::from(subtask_parallelism);
    let index = i32::from(subtask_index);
    let base = rows_per_second / parallelism;
    let extra = rows_per_second % parallelism;
    (base + i32::from(index < extra)).max(1)
}
