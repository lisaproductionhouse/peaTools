//! Màn Dọn dẹp. Quét tính phí `clean` và ghi log sử dụng; dời / xóa thì không tính phí (như bản cũ).

use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use peatools_core::diag;
use peatools_core::tools::TRASH_DIR;
use peatools_core::tools::clean::{self, CleanMode, CleanParams, CleanScan, KeepExts};
use serde_json::json;

use crate::domain::{
    CleanAction, CleanOptions, CleanRequest, JobError, JobKind, JobPayload, JobReport, JunkItem,
    JunkKind, ScanJunkRequest,
};
use crate::services::ProgressHandle;

use super::LiveCore;

pub(super) fn scan(
    core: &LiveCore,
    request: ScanJunkRequest,
    progress: &ProgressHandle,
) -> Result<JobReport, JobError> {
    let started = Instant::now();
    let ScanJunkRequest {
        project_dir,
        kind,
        options,
    } = request;
    if !project_dir.is_dir() {
        return Err(JobError::Failed(core.strings().err_invalid_dir.into()));
    }
    if progress.is_cancelled() {
        return Err(JobError::Cancelled);
    }
    let charge = core.charge("clean")?;
    progress.report(0, 1, project_dir.display().to_string());
    let params = params(&project_dir, kind, options);
    // Ảnh trùng phải đọc nội dung nên có thể lâu: báo tiến độ. Đã trừ phí nên không dừng giữa chừng.
    let found = clean::scan_with(&params, &mut |done, total| {
        progress.report(clamp_u32(done), clamp_u32(total), "");
    });

    let count = found.files.len();
    core.log_usage(
        "clean",
        &json!({ "mode": params.mode.code(), "files_found": count }),
        &charge,
    );
    Ok(JobReport {
        kind: JobKind::ScanJunk,
        processed: u32::try_from(count).unwrap_or(u32::MAX),
        skipped: 0,
        output_dir: Some(project_dir.clone()),
        backup_dir: None,
        elapsed: started.elapsed(),
        payload: Arc::new(JobPayload::Junk(junk_items(&project_dir, found))),
    })
}

/// Dời / xóa các mục đã chọn. Mục lỗi (hoặc chưa làm vì bấm Huỷ) trả lại trong kết quả để còn trên danh sách.
pub(super) fn run(request: CleanRequest, progress: &ProgressHandle) -> Result<JobReport, JobError> {
    let started = Instant::now();
    let CleanRequest {
        project_dir,
        action,
        items,
    } = request;
    let total = u32::try_from(items.len()).unwrap_or(u32::MAX);
    let mut done = 0u32;
    let mut remaining = Vec::new();
    // Bản được giữ → tên mới, chỉ của những nhóm thật sự có bản trùng đã dời / xóa.
    let mut renames: BTreeMap<PathBuf, PathBuf> = BTreeMap::new();

    for (index, item) in items.into_iter().enumerate() {
        if progress.is_cancelled() {
            remaining.push(item);
            continue;
        }
        let path = project_dir.join(&item.path);
        let result = match action {
            CleanAction::MoveToDelete => clean::move_to_trash(&project_dir, &path).map(|_| ()),
            CleanAction::DeletePermanently => fs::remove_file(&path),
        };
        progress.report(
            u32::try_from(index + 1).unwrap_or(u32::MAX),
            total,
            item.path.clone(),
        );
        match result {
            Ok(()) => {
                done += 1;
                if let (Some(kept), Some(new_name)) = (&item.duplicate_of, &item.rename_kept_to) {
                    let kept = project_dir.join(kept);
                    renames.insert(kept.clone(), kept.with_file_name(new_name));
                }
            }
            Err(e) => {
                diag::log(format!("Không dọn được {}: {e}", path.display()));
                remaining.push(item);
            }
        }
    }
    clean::apply_renames(&renames.into_iter().collect::<Vec<_>>());

    Ok(JobReport {
        kind: match action {
            CleanAction::MoveToDelete => JobKind::CleanMove,
            CleanAction::DeletePermanently => JobKind::CleanDelete,
        },
        processed: done,
        skipped: u32::try_from(remaining.len()).unwrap_or(u32::MAX),
        backup_dir: (action == CleanAction::MoveToDelete && done > 0)
            .then(|| project_dir.join(TRASH_DIR)),
        output_dir: Some(project_dir),
        elapsed: started.elapsed(),
        payload: Arc::new(JobPayload::Junk(remaining)),
    })
}

fn params(project_dir: &Path, kind: JunkKind, options: CleanOptions) -> CleanParams {
    let [dng, jpg, png, psd, tiff, webp] = options.keep;
    CleanParams {
        dir: project_dir.to_path_buf(),
        mode: match kind {
            JunkKind::OrphanSidecar => CleanMode::Sidecar,
            JunkKind::NonRaw => CleanMode::NonRaw,
            JunkKind::Duplicate => CleanMode::Duplicate,
        },
        keep: KeepExts {
            dng,
            jpg,
            png,
            psd,
            tiff,
            webp,
        },
        dup_newest: options.keep_newest,
        dup_rename: options.strip_suffix,
    }
}

fn clamp_u32(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

/// Kết quả của lõi (đường dẫn đầy đủ) → mục hiển thị (đường dẫn tương đối so với dự án).
fn junk_items(project_dir: &Path, scan: CleanScan) -> Vec<JunkItem> {
    let relative = |path: &Path| {
        path.strip_prefix(project_dir)
            .unwrap_or(path)
            .to_string_lossy()
            .into_owned()
    };
    let renames: HashMap<&PathBuf, &PathBuf> = scan.renames.iter().map(|(a, b)| (a, b)).collect();
    scan.files
        .iter()
        .map(|file| JunkItem {
            path: relative(&file.path),
            size: file.size,
            duplicate_of: file.kept.as_deref().map(relative),
            rename_kept_to: file
                .kept
                .as_ref()
                .and_then(|kept| renames.get(kept))
                .and_then(|new| new.file_name())
                .map(|name| name.to_string_lossy().into_owned()),
        })
        .collect()
}
