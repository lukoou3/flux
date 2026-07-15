use std::thread::JoinHandle;

use crate::error::{Error, Result};
use crate::runtime::{ChainGraph, ChainTask, ExecutionGraph, Graph, ShutdownController};

pub fn run_chained(graph: &Graph, chain_graph: &ChainGraph, shutdown: ShutdownController) -> Result<()> {
    ChainedRunner::new(ExecutionGraph::from_chain_graph(graph, chain_graph)?, shutdown).run()
}

pub struct ChainedRunner {
    execution_graph: ExecutionGraph,
    shutdown: ShutdownController,
}

impl ChainedRunner {
    pub fn new(execution_graph: ExecutionGraph, shutdown: ShutdownController) -> Self {
        Self {
            execution_graph,
            shutdown,
        }
    }

    pub fn run(self) -> Result<()> {
        let mut handles = Vec::new();
        for execution_task in self.execution_graph.into_tasks() {
            let task = ChainTask::from_execution_task(execution_task, self.shutdown.token());
            handles.push(spawn_chain(task)?);
        }

        let mut first_error = None;
        for handle in handles {
            if let Err(err) = join_chain(handle) {
                self.shutdown.request_shutdown();
                if first_error.is_none() {
                    first_error = Some(err);
                }
            }
        }
        if let Some(err) = first_error {
            return Err(err);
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
