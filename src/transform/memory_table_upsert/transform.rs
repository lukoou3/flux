use crate::core::{RowRef, RowView};
use crate::error::{Error, Result};
use crate::memory::MemoryTableRef;
use crate::runtime::RuntimeContext;
use crate::transform::operator::ProcessOperator;
use crate::transform::{Collector, Transform};

pub struct MemoryTableUpsertTransform {
    table_name: String,
    table: MemoryTableRef,
    upsert_operator: Box<dyn ProcessOperator>,
    output_operator: Box<dyn ProcessOperator>,
}

impl MemoryTableUpsertTransform {
    pub(crate) fn new(
        table_name: String,
        table: MemoryTableRef,
        upsert_operator: Box<dyn ProcessOperator>,
        output_operator: Box<dyn ProcessOperator>,
    ) -> Self {
        Self {
            table_name,
            table,
            upsert_operator,
            output_operator,
        }
    }
}

impl Transform for MemoryTableUpsertTransform {
    fn open(&mut self, context: &RuntimeContext) -> Result<()> {
        self.upsert_operator.open(context)?;
        self.output_operator.open(context)
    }

    fn process(&mut self, row: RowView<'_>, collector: &mut dyn Collector) -> Result<()> {
        let row = row.into_row_ref();
        let mut upsert_collector = SingleRowCollector::default();
        self.upsert_operator.process(row.as_ref(), &mut upsert_collector)?;

        if let Some(upsert_row) = upsert_collector.row {
            self.table
                .write()
                .map_err(|_| Error::message(format!("memory table '{}' lock is poisoned", self.table_name)))?
                .upsert(upsert_row.as_ref())?;
        }

        self.output_operator.process(row.as_ref(), collector)
    }

    fn close(&mut self) -> Result<()> {
        self.output_operator.close()?;
        self.upsert_operator.close()
    }
}

#[derive(Default)]
struct SingleRowCollector {
    row: Option<RowRef>,
}

impl Collector for SingleRowCollector {
    fn collect(&mut self, output: Option<&str>, row: RowView<'_>) -> Result<()> {
        if output.is_some() {
            return Err(Error::message("memory_table_upsert upsert sql must emit only default output"));
        }
        if self.row.is_some() {
            return Err(Error::message("memory_table_upsert upsert sql emitted more than one row"));
        }
        self.row = Some(row.into_row_ref());
        Ok(())
    }
}
