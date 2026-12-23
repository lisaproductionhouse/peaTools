//! Tạo list: tên file trong một thư mục, hoặc cây thư mục (cả thư mục con).

use peamark_core::tools::filter::{self, TreeDir};

use super::{Outcome, ext_filter, io_error};
use crate::domain::{
    JobError, JobPayload, Lang, ListMode, ListRequest, TreeEntry, file_names, render_tree,
};
use crate::i18n;
use crate::services::ProgressHandle;

pub(super) fn run(request: &ListRequest, progress: &ProgressHandle) -> Result<Outcome, JobError> {
    let filter = ext_filter(&request.filter);
    let dir = &request.project_dir;
    progress.report(0, 1, "");

    let (processed, payload) = match request.mode {
        ListMode::Files => {
            let mut names = filter::list_names(dir, &filter).map_err(io_error)?;
            names.retain(|name| !is_own_export(name));
            (names.len(), JobPayload::Names(names))
        }
        ListMode::Tree => {
            let mut entries = filter::build_tree(dir, &filter)
                .map_err(io_error)?
                .map_or_else(Vec::new, |(root, _)| tree_entries(root));
            entries.retain(|entry| !matches!(entry, TreeEntry::File(name) if is_own_export(name)));
            let files = file_names(&entries).len();
            let root = dir.file_name().map_or_else(
                || dir.display().to_string(),
                |name| name.to_string_lossy().into_owned(),
            );
            let tree = if files == 0 {
                String::new()
            } else {
                render_tree(&root, &entries)
            };
            (files, JobPayload::Tree(tree))
        }
    };

    if progress.is_cancelled() {
        return Err(JobError::Cancelled);
    }
    progress.report(1, 1, "");
    Ok(Outcome {
        processed,
        output_dir: Some(dir.clone()),
        payload,
        ..Outcome::default()
    })
}

/// File do chính nút xuất .txt tạo ra (tên mặc định) thì lần liệt kê sau không tính lại.
fn is_own_export(name: &str) -> bool {
    let name = name.to_lowercase();
    Lang::ALL.iter().any(|&lang| {
        let t = i18n::strings(lang);
        name == t.list_default_name || name == t.list_tree_default_name
    })
}

fn tree_entries(dir: TreeDir) -> Vec<TreeEntry> {
    let folders = dir
        .dirs
        .into_iter()
        .map(|child| TreeEntry::dir(child.name.clone(), tree_entries(child)));
    folders
        .chain(dir.files.into_iter().map(TreeEntry::File))
        .collect()
}
