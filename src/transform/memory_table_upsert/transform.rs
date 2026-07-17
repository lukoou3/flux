use crate::core::RowView;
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
        let input = row.as_row();
        let mut upsert_collector = TableUpsertCollector {
            table_name: &self.table_name,
            table: self.table.clone(),
        };
        self.upsert_operator.process(input, &mut upsert_collector)?;

        self.output_operator.process(input, collector)
    }

    fn close(&mut self) -> Result<()> {
        self.output_operator.close()?;
        self.upsert_operator.close()
    }
}

struct TableUpsertCollector<'a> {
    table_name: &'a str,
    table: MemoryTableRef,
}

impl Collector for TableUpsertCollector<'_> {
    fn collect(&mut self, output: Option<&str>, row: RowView<'_>) -> Result<()> {
        if output.is_some() {
            return Err(Error::message("memory_table_upsert upsert sql must emit only default output"));
        }
        self.table
            .write()
            .map_err(|_| Error::message(format!("memory table '{}' lock is poisoned", self.table_name)))?
            .upsert(row.as_row())
    }
}
