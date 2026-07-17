use std::any::Any;

use crate::core::physical_expr::{PhysicalExpr, TernaryExpr};
use crate::core::{DataType, Row, Value};
use crate::error::Result;

#[derive(Debug)]
pub struct Substring {
    str: Box<dyn PhysicalExpr>,
    pos: Box<dyn PhysicalExpr>,
    len: Box<dyn PhysicalExpr>,
    data_type: DataType,
}

impl Substring {
    pub fn new(str: Box<dyn PhysicalExpr>, pos: Box<dyn PhysicalExpr>, len: Box<dyn PhysicalExpr>) -> Self {
        Self {
            str,
            pos,
            len,
            data_type: DataType::String,
        }
    }
}

impl TernaryExpr for Substring {
    fn child1(&mut self) -> &mut dyn PhysicalExpr {
        self.str.as_mut()
    }

    fn child2(&mut self) -> &mut dyn PhysicalExpr {
        self.pos.as_mut()
    }

    fn child3(&mut self) -> &mut dyn PhysicalExpr {
        self.len.as_mut()
    }

    fn null_safe_eval(&self, str: Value, pos: Value, len: Value) -> Result<Value> {
        let str = str.get_string()?;
        let start = pos.get_int()?;
        let count = len.get_int()?;
        let (start, end) = get_true_start_end(str, start, Some(count), str.is_ascii());
        Ok(Value::string(&str[start..end]))
    }
}

impl PhysicalExpr for Substring {
    fn as_any(&self) -> &dyn Any {
        self
    }

    fn data_type(&self) -> &DataType {
        &self.data_type
    }

    fn eval(&mut self, input: &dyn Row) -> Result<Value> {
        self.eval_ternary(input)
    }
}

// Convert 1-based, character-oriented substring bounds into valid byte bounds.
fn get_true_start_end(input: &str, start: i32, count: Option<i32>, is_input_ascii_only: bool) -> (usize, usize) {
    let start = start.checked_sub(1).unwrap_or(start);

    let end = match count {
        Some(count) => start + count,
        None => input.len() as i32,
    };
    let count_to_end = count.is_some();

    let start = start.clamp(0, input.len() as i32) as usize;
    let end = (end.clamp(0, input.len() as i32) as usize).max(start);
    let count = end - start;

    if is_input_ascii_only {
        return (start, end);
    }

    let (mut st, mut ed) = (input.len(), input.len());
    let mut start_counting = false;
    let mut cnt = 0;
    for (char_cnt, (byte_cnt, _)) in input.char_indices().enumerate() {
        if char_cnt == start {
            st = byte_cnt;
            if count_to_end {
                start_counting = true;
            } else {
                break;
            }
        }
        if start_counting {
            if cnt == count {
                ed = byte_cnt;
                break;
            }
            cnt += 1;
        }
    }
    (st, ed)
}
