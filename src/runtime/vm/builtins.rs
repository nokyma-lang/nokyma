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
) -> Result<Value, super::concurrency::ExecutionError> {
    if func_name == "http_accept_req" {
        return crate::stdlib::http::accept_request(
            &eval_args,
            limits.max_collection_items,
            &|| cancellation.is_cancelled(),
        )?
        .ok_or(super::concurrency::ExecutionError::Cancelled);
    }
    crate::stdlib::call_stdlib_with_cancellation(
        func_name,
        eval_args,
        stats,
        limits,
        budget,
        cancellation,
    )
    .map_err(Into::into)
}
