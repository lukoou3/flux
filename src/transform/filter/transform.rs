use crate::core::RowView;
use crate::core::physical_expr::Predicate;
use crate::error::Result;
use crate::transform::{Collector, Transform};

pub struct FilterTransform {
    predicate: Predicate,
}

impl FilterTransform {
    pub fn new(predicate: Predicate) -> Self {
        Self { predicate }
    }
}

impl Transform for FilterTransform {
    fn process(&mut self, row: RowView<'_>, collector: &mut dyn Collector) -> Result<()> {
        if self.predicate.eval(row.as_row())? {
            collector.collect(None, row)?;
        }
        Ok(())
    }
}
