//! Dọn dẹp: quét file rác rồi dời vào `Trash` hoặc xoá hẳn các file người dùng chọn.

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use peamark_core::tools::clean::{self, CleanMode, CleanParams, CleanScan, KeepExts};

use super::Outcome;
use crate::domain::{
    CleanAction, CleanRequest, JobError, JobPayload, JunkItem, JunkKind, ScanJunkRequest,
};
use crate::services::ProgressHandle;

/// Thư mục tạm cạnh mỗi file rác (đúng tên trên nút của giao diện).
pub(super) const TRASH_FOLDER: &str = peamark_core::tools::TRASH_DIR;

pub(super) struct Found {
    project_dir: PathBuf,
    scan: CleanScan,
}

pub(super) fn scan(
    request: &ScanJunkRequest,
    progress: &ProgressHandle,
) -> Result<(Outcome, Found), JobError> {
    let project_dir = request.project_dir.clone();
    // Không giữ đuôi nào (mặc định của bản cũ). Ảnh trùng: các bản đã được xác nhận giống hệt nội
    // dung nên giữ bản có tên gốc (ngắn, không hậu tố) thay vì bản sửa cuối, và KHÔNG đổi tên gì:
    // quy tắc bỏ hậu tố cũ coi cả `_1234` là hậu tố (DSC_0100.JPG → DSC.JPG).
    let params = CleanParams {
        dir: project_dir.clone(),
        mode: match request.kind {
            JunkKind::OrphanSidecar => CleanMode::Sidecar,
            JunkKind::NonRaw => CleanMode::NonRaw,
            JunkKind::Duplicate => CleanMode::Duplicate,
        },
        keep: KeepExts::default(),
        dup_newest: false,
        dup_rename: false,
    };
    progress.report(0, 1, "");
    let scan = clean::scan_verified(
        &params,
        |done, total| progress.report(done as u32, total as u32, ""),
        &|| progress.is_cancelled(),
    )
    .ok_or(JobError::Cancelled)?;

    let items: Vec<JunkItem> = scan
        .files
        .iter()
        .map(|file| JunkItem {
            path: relative(&project_dir, &file.path),
            size: file.size,
            duplicate_of: file
                .duplicate_of
                .as_deref()
                .map(|kept| relative(&project_dir, kept)),
        })
        .collect();
    let outcome = Outcome {
        processed: items.len(),
        output_dir: Some(project_dir.clone()),
        payload: JobPayload::Junk(items),
        ..Outcome::default()
    };
    Ok((outcome, Found { project_dir, scan }))
}

/// Trả về trong `payload` các mục KHÔNG dọn được, để giao diện giữ chúng lại trong danh sách.
pub(super) fn clean(
    request: &CleanRequest,
    found: &Found,
    progress: &ProgressHandle,
) -> Result<Outcome, JobError> {
    let root = &request.project_dir;
    if *root != found.project_dir {
        return Err(JobError::Failed("chưa quét thư mục này".into()));
    }
    let wanted: HashSet<&str> = request.items.iter().map(String::as_str).collect();
    let chosen: Vec<_> = found
        .scan
        .files
        .iter()
        .filter(|file| wanted.contains(relative(root, &file.path).as_str()))
        .collect();

    let total = chosen.len() as u32;
    let mut removed = 0;
    let mut failed = Vec::new();
    let mut folders = HashSet::new();
    for (index, file) in chosen.iter().enumerate() {
        if progress.is_cancelled() {
            return Err(JobError::Cancelled);
        }
        let result = match request.action {
            CleanAction::MoveToDelete => clean::move_beside(file, TRASH_FOLDER),
            CleanAction::DeletePermanently => fs::remove_file(&file.path),
        };
        match result {
            Ok(()) => {
                removed += 1;
                folders.insert(file.dir.join(TRASH_FOLDER));
            }
            Err(_) => failed.push(JunkItem {
                path: relative(root, &file.path),
                size: file.size,
                duplicate_of: file
                    .duplicate_of
                    .as_deref()
                    .map(|kept| relative(root, kept)),
            }),
        }
        progress.report(index as u32 + 1, total, file.name.as_str());
    }

    // Chỉ hiện đường dẫn "Đã dời vào" khi mọi file cùng về một thư mục.
    let backup_dir = (request.action == CleanAction::MoveToDelete && folders.len() == 1)
        .then(|| folders.into_iter().next())
        .flatten();
    Ok(Outcome {
        processed: removed,
        skipped: failed.len(),
        output_dir: Some(root.clone()),
        backup_dir,
        payload: JobPayload::Junk(failed),
    })
}

fn relative(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .display()
        .to_string()
}
