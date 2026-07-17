use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MemoryTableConfig {
    pub schema: String,
    pub primary_key: Vec<String>,
}
