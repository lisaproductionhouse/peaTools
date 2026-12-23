//! Lọc & sao chép / di chuyển file.

use std::fs;
use std::path::Path;

use peamark_core::tools::transfer::{
    self, Action, FilterList, ListError, MatchMode, OnConflict, Outcome as FileOutcome,
};

use super::{Outcome, ext_filter, io_error};
use crate::domain::{
    ConflictPolicy, JobError, JobPayload, LogEntry, LogStatus, Reason, TransferMode,
    TransferRequest,
};
use crate::services::ProgressHandle;

pub(super) fn run(
    request: &TransferRequest,
    progress: &ProgressHandle,
) -> Result<Outcome, JobError> {
    let (source, dest) = (&request.source_dir, &request.dest_dir);
    if transfer::same_path(source, dest) {
        return Err(JobError::Known(Reason::SameFolder));
    }
    let list = match &request.filter {
        Some(filter) => Some(load_list(filter.path())?),
        None => None,
    };
    let mode = if request.exact_ext {
        MatchMode::Exact
    } else {
        MatchMode::NameOnly
    };

    // Như bản cũ, luôn quét cả thư mục con (bỏ qua chính thư mục đích).
    let plan = transfer::plan(
        source,
        dest,
        &ext_filter(&request.extensions),
        true,
        list.as_ref().map(|list| (list, mode)),
    );
    if plan.scanned == 0 {
        return Err(JobError::Known(Reason::NothingToScan));
    }
    if progress.is_cancelled() {
        return Err(JobError::Cancelled);
    }

    let action = match request.mode {
        TransferMode::Copy => Action::Copy,
        TransferMode::Move => Action::Move,
    };
    let on_conflict = match request.on_conflict {
        ConflictPolicy::Overwrite => OnConflict::Overwrite,
        ConflictPolicy::Skip => OnConflict::Skip,
        ConflictPolicy::Rename => OnConflict::KeepBoth,
    };
    // Đo trước vì sau khi di chuyển thì file nguồn không còn.
    let sizes: Vec<u64> = plan
        .files
        .iter()
        .map(|file| fs::metadata(file).map_or(0, |meta| meta.len()))
        .collect();
    let total = u32::try_from(plan.files.len()).unwrap_or(u32::MAX);
    progress.report(0, total, "");

    let mut log = Vec::with_capacity(plan.files.len() + plan.missing.len());
    let summary = transfer::run_each(
        &plan.files,
        dest,
        action,
        on_conflict,
        |i, name, outcome| {
            let target = dest.join(name).display().to_string();
            let (status, detail) = match outcome {
                FileOutcome::Done if action == Action::Move => (LogStatus::Moved, target),
                FileOutcome::Done => (LogStatus::Copied, target),
                FileOutcome::Overwritten => (LogStatus::Overwritten, target),
                FileOutcome::Renamed(new_name) => (LogStatus::Renamed, new_name.clone()),
                FileOutcome::Skipped => (LogStatus::Skipped, String::new()),
                FileOutcome::Failed(error) | FileOutcome::SourceKept(error) => {
                    (LogStatus::Failed, error.clone())
                }
            };
            log.push(LogEntry {
                status,
                name: name.to_owned(),
                detail,
                size: sizes[i],
            });
            progress.report(log.len() as u32, total, name);
            !progress.is_cancelled()
        },
    )
    .map_err(io_error)?;
    if log.len() < plan.files.len() {
        return Err(JobError::Cancelled);
    }

    log.extend(plan.missing.into_iter().map(|name| LogEntry {
        status: LogStatus::Missing,
        name,
        detail: String::new(),
        size: 0,
    }));
    Ok(Outcome {
        processed: summary.done,
        skipped: summary.skipped,
        output_dir: Some(dest.clone()),
        payload: JobPayload::Log(log),
        ..Outcome::default()
    })
}

fn load_list(path: &Path) -> Result<FilterList, JobError> {
    let list = FilterList::load(path).map_err(|error| match error {
        ListError::NotText => JobError::Known(Reason::FilterListNotText),
        ListError::Io(error) => io_error(error),
    })?;
    if list.is_empty() {
        return Err(JobError::Known(Reason::FilterListEmpty));
    }
    Ok(list)
}
