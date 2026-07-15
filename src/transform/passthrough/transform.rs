use crate::core::RowView;
use crate::error::Result;
use crate::transform::{Collector, Transform};

pub struct PassthroughTransform;

impl Transform for PassthroughTransform {
    fn process(&mut self, row: RowView<'_>, collector: &mut dyn Collector) -> Result<()> {
        collector.collect(None, row)
    }
}
