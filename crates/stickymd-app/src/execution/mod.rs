//! Execution every host shares: worker scheduling and the result protocol. A worker owns its
//! thread and mailbox; a host injects the capabilities it needs and the completion callback that
//! wakes its event loop.
//!
//! plan_ref: docs/plan/03_system_architecture.md#shared-crates

mod crash_record;
mod io_worker;
mod preview_worker;

pub use crash_record::{CRASH_LOG_NAME, CRASH_LOG_TEMPORARY_NAME, record_crashes};
pub use io_worker::{IoCompletion, IoPorts, PersistenceWorker, WorkerMetrics};
pub use preview_worker::{PreviewWorker, PreviewWorkerMetrics};
