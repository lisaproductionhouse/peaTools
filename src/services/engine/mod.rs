//! Bộ xử lý thật: chuyển `JobRequest` của giao diện thành lời gọi logic trong `peamark_core`.
//!
//! Các công cụ chạy trên máy (List, Files, Dọn dẹp, Dung lượng). Đăng nhập, trừ phí, Preset và
//! C1 → XMP nằm ở `Billed` / `studio`; NLE báo lỗi rõ ràng cho tới khi được nối.

mod capacity;
mod cleanup;
mod list;
mod transfer;

use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Instant;

use peamark_core::tools::space::PoolItem;
use peamark_core::tools::transfer::ExtFilter;

use super::{Processor, ProgressHandle, explorer};
use crate::domain::{ExtensionFilter, JobError, JobPayload, JobReport, JobRequest, Reason};

#[derive(Default)]
pub struct Engine {
    /// Kết quả quét dung lượng gần nhất (để chọn đúng cả file đi kèm trong Explorer).
    pool: Mutex<Vec<PoolItem>>,
    /// Kết quả quét rác gần nhất (chỉ dọn đúng các file đã hiện cho người dùng).
    junk: Mutex<Option<cleanup::Found>>,
}

impl Engine {
    pub fn new() -> Self {
        Self::default()
    }
}

/// Phần kết quả riêng của từng công cụ.
#[derive(Default)]
struct Outcome {
    processed: usize,
    skipped: usize,
    output_dir: Option<PathBuf>,
    backup_dir: Option<PathBuf>,
    payload: JobPayload,
}

impl Processor for Engine {
    fn run(&self, request: JobRequest, progress: &ProgressHandle) -> Result<JobReport, JobError> {
        let started = Instant::now();
        let kind = request.kind();
        let outcome = match &request {
            JobRequest::ListFiles(request) => list::run(request, progress)?,
            JobRequest::Transfer(request) => transfer::run(request, progress)?,
            JobRequest::ScanJunk(request) => {
                let (outcome, found) = cleanup::scan(request, progress)?;
                *lock(&self.junk) = Some(found);
                outcome
            }
            JobRequest::Clean(request) => {
                let found = lock(&self.junk);
                let found = found
                    .as_ref()
                    .ok_or_else(|| JobError::Failed("chưa quét".into()))?;
                cleanup::clean(request, found, progress)?
            }
            JobRequest::ScanCapacity(request) => {
                let (outcome, pool) = capacity::scan(request, progress)?;
                *lock(&self.pool) = pool;
                outcome
            }
            JobRequest::NleConvert(_) | JobRequest::Preset(_) | JobRequest::C1XmpMix(_) => {
                return Err(JobError::Known(Reason::NeedsServer));
            }
        };

        Ok(JobReport {
            kind,
            processed: count(outcome.processed),
            skipped: count(outcome.skipped),
            output_dir: outcome.output_dir,
            backup_dir: outcome.backup_dir,
            elapsed: started.elapsed(),
            payload: Arc::new(outcome.payload),
        })
    }

    fn reveal_in_explorer(&self, paths: &[PathBuf]) -> Result<(), JobError> {
        let tasks = capacity::explorer_tasks(&lock(&self.pool), paths);
        explorer::reveal(&tasks).map_err(JobError::Failed)
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

fn count(value: usize) -> u32 {
    u32::try_from(value).unwrap_or(u32::MAX)
}

fn io_error(error: std::io::Error) -> JobError {
    JobError::Failed(error.to_string())
}

/// Bộ lọc đuôi của giao diện (chữ thường, không chấm) → dạng của lõi (chữ hoa, có chấm).
pub(super) fn ext_filter(filter: &ExtensionFilter) -> ExtFilter {
    match filter {
        ExtensionFilter::All => ExtFilter::Any,
        ExtensionFilter::Only(extensions) => ExtFilter::Only(
            extensions
                .iter()
                .map(|ext| format!(".{}", ext.to_uppercase()))
                .collect(),
        ),
    }
}

#[cfg(test)]
mod tests;
