use crate::core::physical_expr::{PhysicalExpr, PhysicalGenerator};
use crate::core::{GenericRow, Row};
use crate::error::Result;

#[derive(Debug)]
pub struct Explode {
    child: Box<dyn PhysicalExpr>,
    rows: Vec<GenericRow>,
}

impl Explode {
    pub fn new(child: Box<dyn PhysicalExpr>) -> Self {
        Self { child, rows: Vec::new() }
    }
}

impl PhysicalGenerator for Explode {
    fn generate(&mut self, input: &dyn Row) -> Result<&[GenericRow]> {
        let value = self.child.eval(input)?;
        if value.is_null() {
            return Ok(&self.rows[..0]);
        }

        let array = value.get_array()?;
        if self.rows.len() < array.len() {
            for _ in self.rows.len()..array.len() {
                self.rows.push(GenericRow::new_with_size(1));
            }
        } else if self.rows.len() > 100 && array.len() <= 100 {
            self.rows.truncate(100);
        }

        for (index, value) in array.iter().enumerate() {
            self.rows[index].update(0, value.clone());
        }

        Ok(&self.rows[..array.len()])
    }
}
