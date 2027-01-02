use super::budget::ResourceBudget;
use super::concurrency::CancellationToken;
use super::{MemoryStats, Value, VmLimits};
use std::sync::Arc;

pub(crate) fn call_builtin(
    func_name: &str,
    eval_args: Vec<Value>,
    stats: &mut MemoryStats,
    limits: &VmLimits,
    budget: Option<&Arc<ResourceBudget>>,
    cancellation: &CancellationToken,
) -> Result<Value, String> {
    crate::stdlib::call_stdlib_with_cancellation(
        func_name,
        eval_args,
        stats,
        limits,
        budget,
        cancellation,
    )
}
