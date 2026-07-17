mod rule;

use crate::core::logical_plan::LogicalPlan;
use crate::error::Result;

pub use rule::*;

pub struct Optimizer {
    rules: Vec<Box<dyn OptimizerRule>>,
}

impl Optimizer {
    pub fn new() -> Self {
        Self {
            rules: vec![
                Box::new(ConstantFolding),
                Box::new(SimplifyCasts),
                Box::new(OptimizeIn),
                Box::new(EliminateSubqueryAliases),
            ],
        }
    }

    pub fn optimize(&self, plan: LogicalPlan) -> Result<LogicalPlan> {
        let mut plan = plan;
        for _ in 0..10 {
            let mut changed = false;
            for rule in &self.rules {
                let transformed = rule.optimize(plan)?;
                plan = transformed.data;
                changed |= transformed.transformed;
            }
            if !changed {
                break;
            }
        }
        Ok(plan)
    }
}

impl Default for Optimizer {
    fn default() -> Self {
        Self::new()
    }
}
