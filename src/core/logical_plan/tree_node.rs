use crate::core::expr::Expr;
use crate::core::logical_plan::{Aggregate, Expression, Filter, Generate, Join, LogicalPlan, Project, SubqueryAlias};
use crate::core::tree_node::{Transformed, TreeNode, TreeNodeContainer, TreeNodeRecursion};
use crate::error::Result;

impl TreeNode for LogicalPlan {
    fn apply_children<'n, F: FnMut(&'n Self) -> Result<TreeNodeRecursion>>(&'n self, mut f: F) -> Result<TreeNodeRecursion> {
        for child in self.children() {
            if f(child)? == TreeNodeRecursion::Stop {
                return Ok(TreeNodeRecursion::Stop);
            }
        }
        Ok(TreeNodeRecursion::Continue)
    }

    fn map_children<F: FnMut(Self) -> Result<Transformed<Self>>>(self, f: F) -> Result<Transformed<Self>> {
        Ok(match self {
            LogicalPlan::UnresolvedRelation(_)
            | LogicalPlan::OneRowRelation
            | LogicalPlan::RelationPlaceholder(_)
            | LogicalPlan::LookupRelation(_) => Transformed::no(self),
            LogicalPlan::Project(Project { project_list, child }) => child
                .map_elements(f)?
                .update_data(|child| LogicalPlan::Project(Project { project_list, child })),
            LogicalPlan::Filter(Filter { condition, child }) => child
                .map_elements(f)?
                .update_data(|child| LogicalPlan::Filter(Filter { condition, child })),
            LogicalPlan::Generate(Generate {
                generator,
                unrequired_child_index,
                outer,
                qualifier,
                generator_output,
                child,
            }) => child.map_elements(f)?.update_data(|child| {
                LogicalPlan::Generate(Generate {
                    generator,
                    unrequired_child_index,
                    outer,
                    qualifier,
                    generator_output,
                    child,
                })
            }),
            LogicalPlan::Join(Join {
                left,
                right,
                join_type,
                condition,
            }) => (left, right).map_elements(f)?.update_data(|(left, right)| {
                LogicalPlan::Join(Join {
                    left,
                    right,
                    join_type,
                    condition,
                })
            }),
            LogicalPlan::SubqueryAlias(SubqueryAlias { identifier, child }) => child
                .map_elements(f)?
                .update_data(|child| LogicalPlan::SubqueryAlias(SubqueryAlias { identifier, child })),
            LogicalPlan::Expression(Expression { expr, child }) => child
                .map_elements(f)?
                .update_data(|child| LogicalPlan::Expression(Expression { expr, child })),
            LogicalPlan::Aggregate(Aggregate {
                grouping_exprs,
                aggregate_exprs,
                child,
            }) => child.map_elements(f)?.update_data(|child| {
                LogicalPlan::Aggregate(Aggregate {
                    grouping_exprs,
                    aggregate_exprs,
                    child,
                })
            }),
        })
    }
}

impl LogicalPlan {
    /// Rewrites all expressions in the current `LogicalPlan` node using `f`.
    ///
    /// This visits only the top-level expressions owned by the current plan node.
    /// Recursive expression rewrites should call `Expr::transform_up/down` inside `f`.
    pub fn map_expressions<F: FnMut(Expr) -> Result<Transformed<Expr>>>(self, mut f: F) -> Result<Transformed<Self>> {
        Ok(match self {
            LogicalPlan::UnresolvedRelation(_)
            | LogicalPlan::OneRowRelation
            | LogicalPlan::RelationPlaceholder(_)
            | LogicalPlan::LookupRelation(_)
            | LogicalPlan::SubqueryAlias(_) => Transformed::no(self),
            LogicalPlan::Project(Project { project_list, child }) => project_list
                .map_elements(f)?
                .update_data(|project_list| LogicalPlan::Project(Project { project_list, child })),
            LogicalPlan::Filter(Filter { condition, child }) => {
                f(condition)?.update_data(|condition| LogicalPlan::Filter(Filter { condition, child }))
            }
            LogicalPlan::Generate(Generate {
                generator,
                unrequired_child_index,
                outer,
                qualifier,
                generator_output,
                child,
            }) => (generator, generator_output)
                .map_elements(f)?
                .update_data(|(generator, generator_output)| {
                    LogicalPlan::Generate(Generate {
                        generator,
                        unrequired_child_index,
                        outer,
                        qualifier,
                        generator_output,
                        child,
                    })
                }),
            LogicalPlan::Join(Join {
                left,
                right,
                join_type,
                condition,
            }) => condition.map_elements(f)?.update_data(|condition| {
                LogicalPlan::Join(Join {
                    left,
                    right,
                    join_type,
                    condition,
                })
            }),
            LogicalPlan::Expression(Expression { expr, child }) => {
                f(expr)?.update_data(|expr| LogicalPlan::Expression(Expression { expr, child }))
            }
            LogicalPlan::Aggregate(Aggregate {
                grouping_exprs,
                aggregate_exprs,
                child,
            }) => (grouping_exprs, aggregate_exprs)
                .map_elements(f)?
                .update_data(|(grouping_exprs, aggregate_exprs)| {
                    LogicalPlan::Aggregate(Aggregate {
                        grouping_exprs,
                        aggregate_exprs,
                        child,
                    })
                }),
        })
    }

    pub fn transform_up_expressions<F: FnMut(Expr) -> Result<Transformed<Expr>> + Copy>(self, f: F) -> Result<Transformed<Self>> {
        self.transform_up(|plan| plan.map_expressions(|expr| expr.transform_up(f)))
    }
}

impl<'a> TreeNodeContainer<'a, Self> for LogicalPlan {
    fn apply_elements<F: FnMut(&'a Self) -> Result<TreeNodeRecursion>>(&'a self, mut f: F) -> Result<TreeNodeRecursion> {
        f(self)
    }

    fn map_elements<F: FnMut(Self) -> Result<Transformed<Self>>>(self, mut f: F) -> Result<Transformed<Self>> {
        f(self)
    }
}
