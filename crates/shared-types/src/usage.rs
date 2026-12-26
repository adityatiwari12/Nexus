use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// How busy the computer is now. Shares of the processor go from 0 to 100,
/// over all cores.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SystemUsage {
    /// Null in the first answer after a pause: it takes two readings.
    pub processor: Option<f64>,
    #[ts(type = "number")]
    pub memory_used: u64,
    #[ts(type = "number")]
    pub memory_total: u64,
    /// Of Nexus and every process it started.
    pub nexus_processor: Option<f64>,
    /// Null when Windows does not tell.
    #[ts(type = "number | null")]
    pub nexus_memory: Option<u64>,
}
