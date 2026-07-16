use crossbeam_channel::Select;
use std::time::Duration;

use crate::connector::SourcePollResult;
use crate::core::RowView;
use crate::error::{Error, Result};
use crate::runtime::{
    ExchangeSet, ExecutionTask, RuntimeContext, RuntimeInput, RuntimeOperator, RuntimeOperatorSpec, ShutdownToken, StreamRecord,
    create_runtime_operators,
};
use crate::transform::Collector;

const SOURCE_IDLE_WAIT: Duration = Duration::from_millis(10);

pub(crate) struct ChainTask {
    name: String,
    subtask_index: u16,
    subtask_parallelism: u16,
    operator_specs: Vec<RuntimeOperatorSpec>,
    inputs: Vec<RuntimeInput>,
    exchanges: ExchangeSet,
    shutdown: ShutdownToken,
}

impl ChainTask {
    pub(crate) fn from_execution_task(task: ExecutionTask, shutdown: ShutdownToken) -> Self {
        Self {
            name: task.name,
            subtask_index: task.subtask_index,
            subtask_parallelism: task.subtask_parallelism,
            operator_specs: task.operator_specs,
            inputs: task.inputs,
            exchanges: task.exchanges,
            shutdown,
        }
    }

    pub(crate) fn name(&self) -> String {
        self.name.clone()
    }

    pub(crate) fn run(self) -> Result<()> {
        let operator_names = self
            .operator_specs
            .iter()
            .map(|spec| spec.name().to_string())
            .collect::<Vec<_>>();
        let mut operators = create_runtime_operators(self.operator_specs)?;
        open_operators(&mut operators, &operator_names, &self.name, self.subtask_index, self.subtask_parallelism)?;
        let result = if self.inputs.is_empty() {
            run_source_chain(&self.name, &mut operators, self.exchanges, &self.shutdown)
        } else {
            run_input_chain(&self.name, &mut operators, self.inputs, self.exchanges)
        };
        let close_result = close_operators(&mut operators);
        result.and(close_result)
    }
}

fn run_source_chain(
    chain_name: &str,
    operators: &mut [RuntimeOperator],
    mut exchanges: ExchangeSet,
    shutdown: &ShutdownToken,
) -> Result<()> {
    let Some(RuntimeOperator::Source(_)) = operators.first() else {
        return Err(Error::message("source chain must start with a source operator"));
    };

    loop {
        if shutdown.is_shutdown_requested() {
            tracing::info!(chain = chain_name, "source chain received shutdown request");
            exchanges.end()?;
            break;
        }

        let poll = match &mut operators[0] {
            RuntimeOperator::Source(source) => source.poll_next()?,
            _ => return Err(Error::message("source chain first operator changed after validation")),
        };
        match poll {
            SourcePollResult::Data(row) => {
                if let Err(err) = process_operators(&mut operators[1..], RowView::shared(row), &mut exchanges) {
                    tracing::warn!(chain = chain_name, error = %err, "skipped one record after processing error");
                }
            }
            SourcePollResult::Idle => {
                if shutdown.wait_timeout(SOURCE_IDLE_WAIT) {
                    tracing::info!(chain = chain_name, "source chain received shutdown request while idle");
                    exchanges.end()?;
                    break;
                }
            }
            SourcePollResult::End => {
                exchanges.end()?;
                break;
            }
        }
    }
    Ok(())
}

fn run_input_chain(
    chain_name: &str,
    operators: &mut [RuntimeOperator],
    mut inputs: Vec<RuntimeInput>,
    mut exchanges: ExchangeSet,
) -> Result<()> {
    while !inputs.is_empty() {
        let mut select = Select::new();
        for input in &inputs {
            select.recv(&input.receiver);
        }

        let operation = select.select();
        let index = operation.index();
        match operation.recv(&inputs[index].receiver) {
            Ok(StreamRecord::Data(row)) => {
                if let Err(err) = process_operators(operators, RowView::shared(row), &mut exchanges) {
                    tracing::warn!(chain = chain_name, error = %err, "skipped one record after processing error");
                }
            }
            Ok(StreamRecord::End) => {
                if inputs[index].remaining_ends == 0 {
                    return Err(Error::message(format!("chain '{chain_name}' received more end records than expected")));
                }
                inputs[index].remaining_ends -= 1;
                if inputs[index].remaining_ends == 0 {
                    inputs.swap_remove(index);
                }
            }
            Err(_) => {
                inputs.swap_remove(index);
            }
        }
    }
    exchanges.end()?;
    Ok(())
}

fn process_operators(operators: &mut [RuntimeOperator], row: RowView<'_>, exchanges: &mut ExchangeSet) -> Result<()> {
    let Some((operator, rest)) = operators.split_first_mut() else {
        return exchanges.emit(None, row);
    };

    match operator {
        RuntimeOperator::Source(_) => Err(Error::message("source operator is only supported at the start of a source chain")),
        RuntimeOperator::Transform(transform) => {
            let mut collector = ChainCollector { rest, exchanges };
            transform.process(row, &mut collector)
        }
        RuntimeOperator::Sink(sink) => sink.invoke(row.as_row()),
    }
}

fn open_operators(
    operators: &mut [RuntimeOperator],
    operator_names: &[String],
    task_name: &str,
    subtask_index: u16,
    subtask_parallelism: u16,
) -> Result<()> {
    if operators.len() != operator_names.len() {
        return Err(Error::message(format!(
            "operator count {} does not match operator name count {}",
            operators.len(),
            operator_names.len()
        )));
    }

    for (operator, operator_name) in operators.iter_mut().zip(operator_names) {
        let context = RuntimeContext {
            task_name: task_name.to_string(),
            operator_name: operator_name.clone(),
            subtask_index,
            subtask_parallelism,
        };
        match operator {
            RuntimeOperator::Source(source) => source.open(&context)?,
            RuntimeOperator::Transform(transform) => transform.open(&context)?,
            RuntimeOperator::Sink(sink) => sink.open(&context)?,
        }
    }
    Ok(())
}

fn close_operators(operators: &mut [RuntimeOperator]) -> Result<()> {
    for operator in operators.iter_mut().rev() {
        match operator {
            RuntimeOperator::Source(source) => source.close()?,
            RuntimeOperator::Transform(transform) => transform.close()?,
            RuntimeOperator::Sink(sink) => sink.close()?,
        }
    }
    Ok(())
}

struct ChainCollector<'a> {
    rest: &'a mut [RuntimeOperator],
    exchanges: &'a mut ExchangeSet,
}

impl Collector for ChainCollector<'_> {
    fn collect(&mut self, output: Option<&str>, row: RowView<'_>) -> Result<()> {
        if output.is_some() {
            if !self.rest.is_empty() {
                return Err(Error::message(
                    "named transform output cannot continue inside the current linear chain yet",
                ));
            }
            return self.exchanges.emit(output, row);
        }
        process_operators(self.rest, row, self.exchanges)
    }
}
