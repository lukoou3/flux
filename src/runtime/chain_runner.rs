use std::thread::JoinHandle;

use crate::error::{Error, Result};
use crate::runtime::{ChainGraph, ChainTask, ExecutionGraph, Graph};

pub fn run_chained(graph: &Graph, chain_graph: &ChainGraph) -> Result<()> {
    ChainedRunner::new(ExecutionGraph::from_chain_graph(graph, chain_graph)?).run()
}

pub struct ChainedRunner {
    execution_graph: ExecutionGraph,
}

impl ChainedRunner {
    pub fn new(execution_graph: ExecutionGraph) -> Self {
        Self { execution_graph }
    }

    pub fn run(self) -> Result<()> {
        let mut handles = Vec::new();
        for execution_task in self.execution_graph.into_tasks() {
            let task = ChainTask::from_execution_task(execution_task);
            handles.push(spawn_chain(task)?);
        }

        for handle in handles {
            join_chain(handle)?;
        }
        Ok(())
    }
}

fn spawn_chain(task: ChainTask) -> Result<JoinHandle<Result<()>>> {
    let name = task.name();
    std::thread::Builder::new()
        .name(name.clone())
        .spawn(move || task.run())
        .map_err(|err| Error::message(format!("failed to spawn chain task '{name}': {err}")))
}

fn join_chain(handle: JoinHandle<Result<()>>) -> Result<()> {
    match handle.join() {
        Ok(result) => result,
        Err(_) => Err(Error::message("chain task panicked")),
    }
}
