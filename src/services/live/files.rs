//! Lọc & Sao chép / Di chuyển (màn Files), miễn phí. Luôn quét cả thư mục con.

use std::fs;
use std::ops::ControlFlow;
use std::path::Path;
use std::sync::Arc;
use std::time::Instant;

use peatools_core::tools::transfer::{
    self, Action, FilterList, ListError, MatchMode, OnConflict, Outcome,
};

use crate::domain::{
    ConflictPolicy, FilterSource, JobError, JobKind, JobPayload, JobReport, LogEntry, LogStatus,
    TransferMode, TransferRequest,
};
use crate::i18n::{Strings, fill};
use crate::services::ProgressHandle;

use super::processor::ext_filter;

pub(super) fn run(
    t: &'static Strings,
    request: TransferRequest,
    progress: &ProgressHandle,
) -> Result<JobReport, JobError> {
    let started = Instant::now();
    let TransferRequest {
        source_dir,
        dest_dir,
        filter,
        exact_ext,
        extensions,
        on_conflict,
        mode,
    } = request;
    if !source_dir.is_dir() {
        return Err(JobError::Failed(t.err_invalid_dir.into()));
    }
    if transfer::same_path(&dest_dir, &source_dir) {
        return Err(JobError::Failed(t.err_same_dir.into()));
    }
    let list = filter
        .as_ref()
        .map(|source| load_list(t, source))
        .transpose()?;
    let match_mode = if exact_ext {
        MatchMode::Exact
    } else {
        MatchMode::NameOnly
    };
    let exts = ext_filter(&extensions);

    progress.report(0, 0, t.files_scanning);
    let plan = transfer::plan(
        &source_dir,
        &dest_dir,
        &exts,
        true,
        list.as_ref().map(|list| (list, match_mode)),
    );
    if progress.is_cancelled() {
        return Err(JobError::Cancelled);
    }
    if plan.scanned == 0 {
        return Err(JobError::Failed(t.err_nothing_scanned.into()));
    }

    // Dung lượng lấy trước khi chuyển (di chuyển xong thì file gốc không còn).
    let sizes: Vec<u64> = plan
        .files
        .iter()
        .map(|path| fs::metadata(path).map_or(0, |m| m.len()))
        .collect();

    let mut entries = Vec::new();
    let mut done = 0u32;
    let mut skipped = 0u32;
    if !plan.files.is_empty() {
        let action = match mode {
            TransferMode::Copy => Action::Copy,
            TransferMode::Move => Action::Move,
        };
        let conflict = match on_conflict {
            ConflictPolicy::Overwrite => OnConflict::Overwrite,
            ConflictPolicy::Skip => OnConflict::Skip,
            ConflictPolicy::Rename => OnConflict::KeepBoth,
        };
        let mut cancelled = false;
        transfer::run_with(
            &plan.files,
            &dest_dir,
            action,
            conflict,
            |i, total, src, outcome| {
                let name = src
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                match outcome {
                    Outcome::Done | Outcome::Overwritten | Outcome::Renamed(_) => done += 1,
                    Outcome::Skipped => skipped += 1,
                    Outcome::Failed(_) | Outcome::SourceKept(_) => {}
                }
                entries.push(log_entry(t, &name, outcome, mode, &dest_dir, sizes[i - 1]));
                progress.report(clamp_u32(i), clamp_u32(total), name);
                if progress.is_cancelled() {
                    cancelled = true;
                    ControlFlow::Break(())
                } else {
                    ControlFlow::Continue(())
                }
            },
        )
        .map_err(|e| JobError::Failed(format!("{}: {e}", t.err_dest)))?;
        if cancelled {
            return Err(JobError::Cancelled);
        }
    }

    // Lỗi và tên không tìm thấy lên đầu bảng (bảng chỉ vẽ một số dòng đầu).
    let missing = plan.missing.into_iter().map(|name| {
        let hint = exact_ext && !transfer::has_file_extension(&name);
        LogEntry {
            status: LogStatus::Missing,
            detail: if hint {
                t.files_hint_name_only.into()
            } else {
                String::new()
            },
            name,
            size: 0,
        }
    });
    let (mut ordered, rest): (Vec<_>, Vec<_>) = entries
        .into_iter()
        .partition(|entry| entry.status == LogStatus::Failed);
    ordered.extend(missing);
    ordered.extend(rest);

    Ok(JobReport {
        kind: JobKind::Transfer,
        processed: done,
        skipped,
        output_dir: Some(dest_dir),
        backup_dir: None,
        elapsed: started.elapsed(),
        payload: Arc::new(JobPayload::Log(ordered)),
    })
}

fn clamp_u32(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

fn load_list(t: &'static Strings, source: &FilterSource) -> Result<FilterList, JobError> {
    let path = source.path();
    if !path.exists() {
        return Err(JobError::Failed(fill(
            t.err_list_missing,
            &[("path", path.display().to_string())],
        )));
    }
    let list = FilterList::load(path).map_err(|e| {
        JobError::Failed(match e {
            ListError::NotText => t.err_list_not_text.into(),
            ListError::Io(e) => format!("{}: {e}", t.err_list_read),
        })
    })?;
    if list.is_empty() {
        return Err(JobError::Failed(t.err_list_empty.into()));
    }
    Ok(list)
}

fn log_entry(
    t: &'static Strings,
    name: &str,
    outcome: &Outcome,
    mode: TransferMode,
    dest_dir: &Path,
    size: u64,
) -> LogEntry {
    let dest = || dest_dir.join(name).display().to_string();
    let (status, detail) = match outcome {
        Outcome::Done => match mode {
            TransferMode::Copy => (LogStatus::Copied, dest()),
            TransferMode::Move => (LogStatus::Moved, dest()),
        },
        Outcome::Overwritten => (LogStatus::Overwritten, dest()),
        Outcome::Renamed(new) => (LogStatus::Renamed, new.clone()),
        Outcome::Skipped => (LogStatus::Skipped, String::new()),
        Outcome::Failed(e) => (LogStatus::Failed, e.clone()),
        Outcome::SourceKept(e) => (LogStatus::Failed, format!("{}: {e}", t.err_source_kept)),
    };
    LogEntry {
        status,
        name: name.to_string(),
        detail,
        size,
    }
}
