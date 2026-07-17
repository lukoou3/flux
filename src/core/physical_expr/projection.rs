use crate::core::expr::{AttributeReference, BoundReference, Expr};
use crate::core::physical_expr::{PhysicalExpr, create_physical_expr};
use crate::core::{GenericRow, Row};
use crate::error::Result;

#[derive(Debug)]
pub struct Projection {
    exprs: Vec<Box<dyn PhysicalExpr>>,
}

impl Projection {
    pub fn new(expressions: Vec<Expr>) -> Result<Self> {
        let exprs = expressions.iter().map(create_physical_expr).collect::<Result<Vec<_>>>()?;
        Ok(Self { exprs })
    }

    pub fn len(&self) -> usize {
        self.exprs.len()
    }

    pub fn is_empty(&self) -> bool {
        self.exprs.is_empty()
    }

    pub fn new_with_input_attrs(expressions: Vec<Expr>, input: Vec<AttributeReference>) -> Result<Self> {
        let expressions = BoundReference::bind_references(expressions, input)?;
        Self::new(expressions)
    }

    pub fn apply(&mut self, input: &dyn Row) -> Result<GenericRow> {
        let mut row = GenericRow::new_with_size(self.exprs.len());
        self.apply_target(&mut row, input)?;
        Ok(row)
    }

    pub fn apply_target(&mut self, row: &mut GenericRow, input: &dyn Row) -> Result<()> {
        for (index, expr) in self.exprs.iter_mut().enumerate() {
            row.update(index, expr.eval(input)?);
        }
        Ok(())
    }
}
