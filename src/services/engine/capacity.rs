//! Dung lượng: đo file / thư mục trong các thư mục nguồn.

use std::path::PathBuf;

use peamark_core::tools::pathutil;
use peamark_core::tools::space::{self, ExplorerTask, PoolItem};

use super::Outcome;
use crate::domain::{CapacityKind, CapacityScanRequest, JobError, JobPayload, SizedItem};
use crate::services::ProgressHandle;

pub(super) fn scan(
    request: &CapacityScanRequest,
    progress: &ProgressHandle,
) -> Result<(Outcome, Vec<PoolItem>), JobError> {
    let dirs: Vec<PathBuf> = request
        .sources
        .iter()
        .filter(|dir| dir.exists())
        .map(|dir| pathutil::normpath(dir))
        .collect();
    let extensions = if request.extensions.is_empty() {
        request.kind.default_extensions()
    } else {
        request.extensions.clone()
    };

    let pool = space::scan_pool_with(
        &dirs,
        |name, is_dir| match request.kind {
            CapacityKind::Folder => is_dir,
            CapacityKind::Video | CapacityKind::Photo => name
                .rsplit_once('.')
                .is_some_and(|(_, ext)| extensions.iter().any(|e| ext.eq_ignore_ascii_case(e))),
        },
        |done, total, name| progress.report(done as u32, total as u32, name),
        &|| progress.is_cancelled(),
    )
    .ok_or(JobError::Cancelled)?;

    let items: Vec<SizedItem> = pool
        .iter()
        .map(|item| SizedItem {
            name: item.name.clone(),
            path: item.dir.join(&item.name),
            size: item.size,
        })
        .collect();
    let outcome = Outcome {
        processed: items.len(),
        payload: JobPayload::Items(items),
        ..Outcome::default()
    };
    Ok((outcome, pool))
}

/// Gom các mục đang chọn (kèm file đi theo như .xmp, .xml...) theo từng thư mục cho Explorer.
pub(super) fn explorer_tasks(pool: &[PoolItem], paths: &[PathBuf]) -> Vec<ExplorerTask> {
    let chosen: Vec<PoolItem> = pool
        .iter()
        .filter(|item| paths.contains(&item.dir.join(&item.name)))
        .cloned()
        .collect();
    space::explorer_tasks(&chosen)
}
