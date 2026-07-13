use std::fmt::{Display, Formatter};

use crate::core::data::{Row, Value};

#[derive(Clone, Debug)]
pub struct JoinedRow<'a> {
    left: &'a dyn Row,
    right: &'a dyn Row,
}

impl<'a> JoinedRow<'a> {
    pub fn new(left: &'a dyn Row, right: &'a dyn Row) -> Self {
        Self { left, right }
    }

    pub fn left(&self) -> &dyn Row {
        self.left
    }

    pub fn right(&self) -> &dyn Row {
        self.right
    }
}

impl Row for JoinedRow<'_> {
    fn len(&self) -> usize {
        self.left.len() + self.right.len()
    }

    fn get(&self, index: usize) -> &Value {
        if index < self.left.len() {
            self.left.get(index)
        } else {
            self.right.get(index - self.left.len())
        }
    }
}

impl Display for JoinedRow<'_> {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        write!(f, "[")?;
        for index in 0..self.len() {
            if index > 0 {
                write!(f, ", ")?;
            }
            write!(f, "{}", self.get(index))?;
        }
        write!(f, "]")
    }
}
