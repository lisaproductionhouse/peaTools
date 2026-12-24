//! Màn hình Dung lượng: quét (trừ phí `opt`, ghi log `optimize`) và chọn file trong Explorer.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use peatools_core::system;
use peatools_core::tools::pathutil;
use peatools_core::tools::space::{self, PoolItem, SpaceScan};
use serde_json::json;

use crate::domain::{
    CapacityKind, CapacityMode, CapacityScanRequest, JobError, JobKind, JobPayload, JobReport,
    SizedItem, plan_capacity,
};
use crate::services::ProgressHandle;

use super::LiveCore;

pub(super) fn scan(
    core: &LiveCore,
    request: CapacityScanRequest,
    progress: &ProgressHandle,
) -> Result<JobReport, JobError> {
    let started = Instant::now();
    let t = core.strings();
    let dirs: Vec<PathBuf> = request
        .sources
        .iter()
        .filter(|path| path.exists())
        .map(|path| pathutil::normpath(path))
        .collect();
    if dirs.is_empty() {
        return Err(JobError::Failed(t.err_invalid_dir.into()));
    }
    let include = |kind| request.kinds.contains(&kind);
    let spec = SpaceScan {
        dirs,
        include_dirs: include(CapacityKind::Folder),
        include_video: include(CapacityKind::Video),
        include_raw: include(CapacityKind::Raw),
        include_image: include(CapacityKind::Image),
        // "Bắt đầu từ" áp khi chọn, để đổi ô này không phải quét (và trả phí) lại.
        start_stem: String::new(),
        extra_exts: request
            .extensions
            .iter()
            .map(|ext| format!(".{}", ext.to_lowercase()))
            .collect(),
    };
    progress.report(0, 0, t.cap_scanning);
    let pool = space::scan_pool(&spec);
    if progress.is_cancelled() {
        return Err(JobError::Cancelled);
    }
    if pool.is_empty() {
        return Err(JobError::Failed(t.err_no_valid_files.into()));
    }
    let items: Vec<SizedItem> = pool.into_iter().map(sized_item).collect();
    // Tính thử đúng phép đang chọn trước khi trừ phí (như bản cũ).
    let plan = plan_capacity(&items, request.mode, request.limit, &request.from);
    if plan.too_big {
        return Err(JobError::Failed(t.cap_too_big.into()));
    }
    let charge = core.charge("opt")?;
    core.log_usage(
        "optimize",
        &json!({
            "limit_gb": request.limit_text,
            "sequential_mode": request.mode == CapacityMode::Sequential,
            "start_file": space::start_stem_of(&request.from),
            "files_selected": plan.selected.len(),
        }),
        &charge,
    );
    Ok(JobReport {
        kind: JobKind::ScanCapacity,
        processed: u32::try_from(items.len()).unwrap_or(u32::MAX),
        skipped: 0,
        output_dir: None,
        backup_dir: None,
        elapsed: started.elapsed(),
        payload: Arc::new(JobPayload::Items(items)),
    })
}

fn sized_item(item: PoolItem) -> SizedItem {
    SizedItem {
        path: item.dir.join(&item.name),
        extra: item
            .group
            .iter()
            .skip(1)
            .map(|name| item.dir.join(name))
            .collect(),
        name: item.name,
        size: item.size,
    }
}

/// Mở Explorer và chọn các đường dẫn, gom theo thư mục cha.
pub(super) fn reveal(paths: &[PathBuf]) -> Result<(), JobError> {
    let mut folders: Vec<(PathBuf, Vec<String>)> = Vec::new();
    for path in paths {
        let (Some(dir), Some(name)) = (path.parent().map(Path::to_path_buf), path.file_name())
        else {
            continue;
        };
        let name = name.to_string_lossy().into_owned();
        match folders.iter_mut().find(|(d, _)| *d == dir) {
            Some((_, names)) => names.push(name),
            None => folders.push((dir, vec![name])),
        }
    }
    system::reveal_in_explorer(&folders).map_err(JobError::Failed)
}
