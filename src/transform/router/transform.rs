use crate::core::expr::BoundReference;
use crate::core::logical_plan::Filter;
use crate::core::physical_expr::Predicate;
use crate::core::{RowRef, RowView};
use crate::error::{Error, Result};
use crate::runtime::RuntimeContext;
use crate::transform::operator::ProcessOperator;
use crate::transform::query::QueryPlan;
use crate::transform::{Collector, Transform};

#[derive(Clone, Debug)]
pub struct RouterRoutePlan {
    pub output: String,
    pub condition: Option<Filter>,
    pub query: Option<QueryPlan>,
}

pub struct RouterTransform {
    exclusive: bool,
    routes: Vec<RouterRoute>,
}

impl RouterTransform {
    pub fn new(exclusive: bool, routes: Vec<RouterRoutePlan>) -> Result<Self> {
        let routes = routes
            .into_iter()
            .map(RouterRoute::try_from_plan)
            .collect::<Result<Vec<_>>>()?;
        Ok(Self { exclusive, routes })
    }
}

impl Transform for RouterTransform {
    fn open(&mut self, context: &RuntimeContext) -> Result<()> {
        for route in &mut self.routes {
            route.open(context)?;
        }
        Ok(())
    }

    fn process(&mut self, row: RowView<'_>, collector: &mut dyn Collector) -> Result<()> {
        let row = row.into_row_ref();
        for route in &mut self.routes {
            if route.matches(&row)? {
                route.emit(row.clone(), collector)?;
                if self.exclusive {
                    break;
                }
            }
        }
        Ok(())
    }

    fn close(&mut self) -> Result<()> {
        for route in self.routes.iter_mut().rev() {
            route.close()?;
        }
        Ok(())
    }
}

struct RouterRoute {
    output: String,
    condition: Option<Predicate>,
    action: RouteAction,
}

impl RouterRoute {
    fn try_from_plan(plan: RouterRoutePlan) -> Result<Self> {
        let condition = plan
            .condition
            .map(|filter| {
                let input = filter.child.output()?;
                let condition = BoundReference::bind_reference(filter.condition, input)?;
                Predicate::from_expr(&condition)
            })
            .transpose()?;
        let action = match plan.query {
            Some(query) => RouteAction::Query(query.create_operator()?),
            None => RouteAction::Passthrough,
        };
        Ok(Self {
            output: plan.output,
            condition,
            action,
        })
    }

    fn open(&mut self, context: &RuntimeContext) -> Result<()> {
        if let RouteAction::Query(query) = &mut self.action {
            query.open(context)?;
        }
        Ok(())
    }

    fn matches(&mut self, row: &RowRef) -> Result<bool> {
        match &mut self.condition {
            Some(condition) => condition.eval(row.as_ref()),
            None => Ok(true),
        }
    }

    fn emit(&mut self, row: RowRef, collector: &mut dyn Collector) -> Result<()> {
        match &mut self.action {
            RouteAction::Passthrough => collector.collect(Some(&self.output), RowView::shared(row)),
            RouteAction::Query(query) => {
                let mut collector = RouteCollector {
                    output: &self.output,
                    inner: collector,
                };
                query.process(row.as_ref(), &mut collector)
            }
        }
    }

    fn close(&mut self) -> Result<()> {
        if let RouteAction::Query(query) = &mut self.action {
            query.close()?;
        }
        Ok(())
    }
}

enum RouteAction {
    Passthrough,
    Query(Box<dyn ProcessOperator>),
}

struct RouteCollector<'a> {
    output: &'a str,
    inner: &'a mut dyn Collector,
}

impl Collector for RouteCollector<'_> {
    fn collect(&mut self, output: Option<&str>, row: RowView<'_>) -> Result<()> {
        if output.is_some() {
            return Err(Error::message("router route query must emit only default output"));
        }
        self.inner.collect(Some(self.output), row)
    }
}
