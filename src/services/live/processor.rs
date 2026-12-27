//! `Processor` thật: điều phối tới từng công cụ. Mọi công cụ đều cần đăng nhập và không bị khoá cập nhật.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use peatools_core::tools::filter::{self, TreeDir};
use peatools_core::tools::nle::relink::Relink;
use peatools_core::tools::nle::{capcut, save};
use peatools_core::tools::transfer::ExtFilter;
use serde_json::json;

use crate::domain::{
    ExtensionFilter, FrameFormat, JobError, JobKind, JobPayload, JobReport, JobRequest, Lang,
    ListMode, ListRequest, TreeEntry, UnsavedFile, UnsavedProject, render_tree,
};
use crate::i18n;
use crate::services::{Processor, ProgressHandle};

use super::{LiveCore, capacity, cleanup, convert, files, nle};

pub struct LiveProcessor {
    core: Arc<LiveCore>,
    /// Vị trí media người dùng đã chỉ khi NLE Convert báo thiếu file; nhớ suốt phiên chạy.
    relink: Mutex<Relink>,
}

impl LiveProcessor {
    pub fn new(core: Arc<LiveCore>) -> Self {
        Self {
            core,
            relink: Mutex::new(Relink::new()),
        }
    }

    /// Liệt kê tên file (hoặc cây thư mục). Trừ phí `tools` trước khi quét, kể cả khi không có file nào khớp,
    /// và chỉ ghi log sử dụng khi có kết quả — đúng thứ tự của bản cũ.
    fn list_files(
        &self,
        request: ListRequest,
        progress: &ProgressHandle,
    ) -> Result<JobReport, JobError> {
        let started = Instant::now();
        let filter = ext_filter(&request.filter);
        if progress.is_cancelled() {
            return Err(JobError::Cancelled);
        }
        let charge = self.core.charge("tools")?;
        progress.report(0, 1, request.project_dir.display().to_string());

        let read_error = |e: io::Error| {
            JobError::Failed(format!("{}: {e}", self.core.strings().err_read_folder))
        };
        let (payload, files) = match request.mode {
            ListMode::Files => {
                let mut names =
                    filter::list_names(&request.project_dir, &filter).map_err(read_error)?;
                names.retain(|name| !is_exported_list(name));
                let count = names.len();
                (JobPayload::Names(names), count)
            }
            ListMode::Tree => {
                match filter::build_tree(&request.project_dir, &filter).map_err(read_error)? {
                    Some((mut root, total)) => {
                        let before = root.files.len();
                        root.files.retain(|name| !is_exported_list(name));
                        let count = total - (before - root.files.len());
                        let name = root_label(&request.project_dir);
                        (JobPayload::Tree(render_tree(&name, &entries(root))), count)
                    }
                    None => (JobPayload::Tree(String::new()), 0),
                }
            }
        };
        progress.report(1, 1, "");

        if files > 0 {
            self.core.log_usage(
                "Build List",
                &json!({ "extensions": filter.labels() }),
                &charge,
            );
        }
        Ok(JobReport {
            kind: JobKind::ListFiles,
            processed: u32::try_from(files).unwrap_or(u32::MAX),
            skipped: 0,
            output_dir: Some(request.project_dir),
            backup_dir: None,
            elapsed: started.elapsed(),
            payload: Arc::new(payload),
        })
    }
}

impl Processor for LiveProcessor {
    fn run(&self, request: JobRequest, progress: &ProgressHandle) -> Result<JobReport, JobError> {
        self.core.ensure_can_run()?;
        match request {
            JobRequest::NleConvert(request) => {
                nle::run(&self.core, &self.relink, request, progress)
            }
            JobRequest::ListFiles(request) => self.list_files(request, progress),
            JobRequest::Preset(request) => convert::preset(&self.core, request, progress),
            JobRequest::C1XmpMix(request) => convert::mix(&self.core, request, progress),
            JobRequest::Transfer(request) => files::run(self.core.strings(), request, progress),
            JobRequest::ScanJunk(request) => cleanup::scan(&self.core, request, progress),
            JobRequest::Clean(request) => cleanup::run(request, progress),
            JobRequest::ScanCapacity(request) => capacity::scan(&self.core, request, progress),
        }
    }

    fn reveal_in_explorer(&self, paths: &[PathBuf]) -> Result<(), JobError> {
        capacity::reveal(paths)
    }

    fn save_unsaved(&self, files: Vec<UnsavedFile>) -> Vec<UnsavedFile> {
        convert::save_unsaved(files)
    }

    fn nle_autofill(&self, capcut_folder: &Path) -> Option<(String, FrameFormat)> {
        let fill = capcut::autofill(&capcut_folder.to_string_lossy())?;
        let format = if fill.df_ndf == peatools_core::tools::nle::DF {
            FrameFormat::Df
        } else {
            FrameFormat::Ndf
        };
        Some((fill.fps, format))
    }

    fn nle_suggest_xml(&self, capcut_folder: &Path) -> (PathBuf, String) {
        let folder = capcut_folder.to_string_lossy();
        // Hộp "Lưu" mở ở thư mục chứa project (như bản cũ), tên theo project, không trùng file đã có.
        let parent = save::xml_parent_dir(&folder);
        let base = capcut::read_project_name(&folder).unwrap_or_else(|| root_label(capcut_folder));
        let name = save::suggest_xml_name(&parent, &base);
        (PathBuf::from(parent), name)
    }

    fn save_project(&self, project: &UnsavedProject) -> Result<PathBuf, String> {
        nle::save_project(project)
    }
}

/// Đuôi của giao diện (`"arw"`) sang dạng của lõi (`".ARW"`).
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

/// File danh sách do chính màn hình này xuất (tên gợi ý của cả 3 ngôn ngữ) thì không liệt kê lại.
/// Lõi đã bỏ sẵn `<thư mục>.txt` / `<thư mục>_tree.txt` của bản cũ.
fn is_exported_list(name: &str) -> bool {
    let name = name.to_lowercase();
    Lang::ALL.iter().any(|&lang| {
        let t = i18n::strings(lang);
        name == t.list_default_name.to_lowercase()
            || name == t.list_tree_default_name.to_lowercase()
    })
}

/// Tên ở dòng đầu cây: tên thư mục (ổ đĩa / đường dẫn gốc thì dùng cả đường dẫn).
fn root_label(dir: &std::path::Path) -> String {
    dir.file_name().map_or_else(
        || dir.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    )
}

/// Cây của lõi → cây của giao diện (giao diện tự sắp xếp và vẽ theo định dạng của mình).
fn entries(dir: TreeDir) -> Vec<TreeEntry> {
    let mut out: Vec<TreeEntry> = dir
        .dirs
        .into_iter()
        .map(|sub| {
            let name = sub.name.clone();
            TreeEntry::dir(name, entries(sub))
        })
        .collect();
    out.extend(dir.files.into_iter().map(TreeEntry::file));
    out
}
