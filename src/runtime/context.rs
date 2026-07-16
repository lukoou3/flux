#[derive(Clone, Debug)]
pub struct RuntimeContext {
    pub task_name: String,
    pub operator_name: String,
    pub subtask_index: u16,
    pub subtask_parallelism: u16,
}
