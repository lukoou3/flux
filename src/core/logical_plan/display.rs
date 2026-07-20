use std::fmt;

use itertools::Itertools;

use crate::core::expr::Expr;

use super::{Aggregate, Expression, Filter, Generate, Join, JoinType, LogicalPlan, Project, SubqueryAlias};

impl fmt::Display for LogicalPlan {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.tree_string())
    }
}

impl LogicalPlan {
    pub fn node_name(&self) -> &'static str {
        match self {
            Self::UnresolvedRelation(_) => "UnresolvedRelation",
            Self::OneRowRelation => "OneRowRelation",
            Self::RelationPlaceholder(_) => "Relation",
            Self::LookupRelation(_) => "LookupRelation",
            Self::Project(_) => "Project",
            Self::Filter(_) => "Filter",
            Self::Generate(_) => "Generate",
            Self::Join(_) => "Join",
            Self::SubqueryAlias(_) => "SubqueryAlias",
            Self::Expression(_) => "Expression",
            Self::Aggregate(_) => "Aggregate",
        }
    }

    pub fn simple_string(&self) -> String {
        match self {
            Self::UnresolvedRelation(name) => format!("{}: {name}", self.node_name()),
            Self::OneRowRelation => self.node_name().to_string(),
            Self::RelationPlaceholder(relation) => {
                format!("{}: {}", self.node_name(), relation.name)
            }
            Self::LookupRelation(relation) => {
                format!("{}: {}", self.node_name(), relation.name)
            }
            Self::Project(Project { project_list, .. }) => {
                format!("{}: {}", self.node_name(), expr_list(project_list))
            }
            Self::Filter(Filter { condition, .. }) => {
                format!("{}: {}", self.node_name(), condition.sql())
            }
            Self::Generate(Generate {
                generator,
                outer,
                qualifier,
                generator_output,
                ..
            }) => {
                let outer = if *outer { "outer=true, " } else { "" };
                let qualifier = qualifier
                    .as_ref()
                    .map(|qualifier| format!("qualifier={qualifier}, "))
                    .unwrap_or_default();
                format!(
                    "{}: {}{}{}output=[{}]",
                    self.node_name(),
                    outer,
                    qualifier,
                    generator.sql(),
                    expr_list(generator_output)
                )
            }
            Self::Join(Join {
                join_type, condition, ..
            }) => match condition {
                Some(condition) => format!("{}: type={}, condition={}", self.node_name(), join_type.sql_name(), condition.sql()),
                None => format!("{}: type={}", self.node_name(), join_type.sql_name()),
            },
            Self::SubqueryAlias(SubqueryAlias { identifier, .. }) => {
                format!("{}: {}", self.node_name(), identifier)
            }
            Self::Expression(Expression { expr, .. }) => {
                format!("{}: {}", self.node_name(), expr.sql())
            }
            Self::Aggregate(Aggregate {
                grouping_exprs,
                aggregate_exprs,
                ..
            }) => format!(
                "{}: groupBy=[{}], output=[{}]",
                self.node_name(),
                expr_list(grouping_exprs),
                expr_list(aggregate_exprs)
            ),
        }
    }

    pub fn tree_string(&self) -> String {
        let mut output = String::new();
        self.write_tree(&mut output, "", true, true);
        if output.ends_with('\n') {
            output.pop();
        }
        output
    }

    fn write_tree(&self, output: &mut String, prefix: &str, is_root: bool, is_last: bool) {
        if !is_root {
            output.push_str(prefix);
            output.push_str(if is_last { "+- " } else { ":- " });
        }

        output.push_str(&self.simple_string());
        output.push('\n');

        let children = self.children();
        let child_prefix = if is_root {
            String::new()
        } else {
            format!("{}{}", prefix, if is_last { "   " } else { ":  " })
        };

        for (index, child) in children.iter().enumerate() {
            child.write_tree(output, &child_prefix, false, index + 1 == children.len());
        }
    }
}

impl JoinType {
    fn sql_name(self) -> &'static str {
        match self {
            JoinType::Inner => "inner",
            JoinType::LeftOuter => "left",
            JoinType::RightOuter => "right",
            JoinType::FullOuter => "full",
        }
    }
}

fn expr_list(exprs: &[Expr]) -> String {
    exprs.iter().map(Expr::sql).join(", ")
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use crate::core::expr::Expr;
    use crate::core::logical_plan::{Filter, LogicalPlan, Project, RelationPlaceholder};
    use crate::core::parse_schema;

    #[test]
    fn display_logical_plan_tree() {
        let schema = parse_schema("id int, name string").unwrap();
        let relation = LogicalPlan::RelationPlaceholder(RelationPlaceholder::new("tbl", schema.to_attributes()));
        let filter = LogicalPlan::Filter(Filter::new(Expr::attr("id").gt(Expr::int_lit(10)), Arc::new(relation)));
        let plan = LogicalPlan::Project(Project::new(vec![Expr::attr("name").alias("name")], Arc::new(filter)));

        assert_eq!(plan.to_string(), "Project: name as `name`\n+- Filter: (id > 10)\n   +- Relation: tbl");
    }

    #[test]
    fn display_one_row_relation_without_trailing_newline() {
        assert_eq!(LogicalPlan::OneRowRelation.to_string(), "OneRowRelation");
    }
}
