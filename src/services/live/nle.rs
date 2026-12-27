//! NLE Convert: CapCut ↔ FCP7 / Premiere (XML). Server chuyển đổi và trừ phí; nơi lưu đã chọn trước khi chạy.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError, mpsc};
use std::time::Instant;

use peatools_core::tools::convert;
use peatools_core::tools::nle::capcut::{self, ClipReport, Settings};
use peatools_core::tools::nle::relink::Relink;
use peatools_core::tools::nle::sony_meta::Embedded;
use peatools_core::tools::nle::{self, NleFailure, NleMode, save, timecode};
use peatools_core::tools::pathutil;
use serde_json::json;

use crate::domain::{
    ConversionResult, FileFailure, JobError, JobKind, JobPayload, JobReport, NleFormat, NleRequest,
    RelinkQuestion, RelinkSender, UnsavedProject,
};
use crate::i18n::{Strings, fill};
use crate::services::ProgressHandle;

use super::LiveCore;

pub(super) fn run(
    core: &LiveCore,
    memory: &Mutex<Relink>,
    request: NleRequest,
    progress: &ProgressHandle,
) -> Result<JobReport, JobError> {
    let started = Instant::now();
    let t = core.strings();
    let NleRequest {
        source,
        target,
        source_path,
        output,
        fps,
        frame_format,
        relink_video,
        ask,
    } = request;
    let mode = match (source, target) {
        (NleFormat::CapCut, NleFormat::Fcp7Premiere) => NleMode::CapCutToFcp7,
        (NleFormat::Fcp7Premiere, NleFormat::CapCut) => NleMode::Fcp7ToCapCut,
        _ => return Err(JobError::Failed(t.hint_same_format.into())),
    };
    let found = match mode {
        NleMode::CapCutToFcp7 => source_path.is_dir(),
        NleMode::Fcp7ToCapCut => source_path.is_file(),
    };
    if !found {
        let message = match mode {
            NleMode::CapCutToFcp7 => t.err_nle_capcut,
            NleMode::Fcp7ToCapCut => t.err_nle_xml,
        };
        return Err(JobError::Failed(message.into()));
    }
    let source_path = pathutil::normpath(&source_path);

    // Đọc dự án (chưa tính phí).
    progress.report(0, 3, t.nle_reading);
    let (file_data, clips) = match mode {
        NleMode::Fcp7ToCapCut => (
            save::read_xml(&source_path).map_err(JobError::Failed)?,
            Vec::new(),
        ),
        NleMode::CapCutToFcp7 => {
            let mut ask_user =
                |file_name: &str, original: &str| ask_ui(ask.as_ref(), file_name, original);
            let settings = Settings {
                fps: &fps,
                df_ndf: frame_format.label(),
            };
            let mut memory = memory.lock().unwrap_or_else(PoisonError::into_inner);
            let prepared = capcut::prepare(
                &source_path.to_string_lossy(),
                relink_video,
                &mut memory,
                &mut ask_user,
                settings,
            )
            .map_err(JobError::Failed)?;
            (prepared.payload, prepared.clips)
        }
    };
    if progress.is_cancelled() {
        return Err(JobError::Cancelled);
    }

    progress.report(1, 3, t.preset_sending);
    let token = core.session().token().to_owned();
    let response = core
        .service
        .convert_nle(&token, mode, &file_data)
        .map_err(|e| JobError::Failed(format!("{}: {e}", t.err_network)))?;
    let deduction = nle::check_response(&response).map_err(|failure| {
        JobError::Failed(match failure {
            NleFailure::Server(message) => message.unwrap_or_else(|| t.err_server.into()),
            NleFailure::BadResponse(text) => text,
        })
    })?;
    // Từ đây server đã trừ phí: luôn ghi log sử dụng.
    let charge = core.apply_deduction(&token, &deduction);
    core.log_usage("NLE Convert", &json!({ "mode": mode.code() }), &charge);
    let Some(content) = nle::result_file(&response) else {
        return Err(JobError::Failed(t.err_empty_result.into()));
    };

    progress.report(2, 3, t.nle_saving);
    let mut result = ConversionResult {
        warnings: default_timecode_warnings(t, &clips),
        ..ConversionResult::default()
    };
    let (saved, project) = match mode {
        NleMode::CapCutToFcp7 => {
            let project = UnsavedProject::Xml {
                path: convert::with_default_extension(output, "xml"),
                text: content,
            };
            (save_project(&project), Some(project))
        }
        NleMode::Fcp7ToCapCut => match save::parse_capcut_result(&content) {
            Ok(_) => {
                let project = UnsavedProject::CapCut {
                    root: output,
                    timeline: save::timeline_name(&source_path),
                    result: content,
                };
                (save_project(&project), Some(project))
            }
            Err(e) => (Err(e), None),
        },
    };
    let (processed, output_dir) = match saved {
        Ok(path) => (1, parent_or_self(mode, path)),
        Err(e) => {
            result.failures.push(FileFailure {
                name: t.nle_result_name.into(),
                reason: fill(t.nle_save_failed, &[("e", e)]),
            });
            result.unsaved_project = project;
            (0, None)
        }
    };
    progress.report(3, 3, "");
    Ok(JobReport {
        kind: JobKind::NleConvert,
        processed,
        skipped: 0,
        output_dir,
        backup_dir: None,
        elapsed: started.elapsed(),
        payload: Arc::new(JobPayload::Conversion(result)),
    })
}

/// Ghi kết quả đã nhận; trả về file XML hoặc thư mục project đã tạo.
pub(super) fn save_project(project: &UnsavedProject) -> Result<PathBuf, String> {
    match project {
        UnsavedProject::Xml { path, text } => save::write_xml(path, text).map(|()| path.clone()),
        UnsavedProject::CapCut {
            root,
            timeline,
            result,
        } => save::parse_capcut_result(result)
            .and_then(|files| save::write_capcut_project(root, timeline, &files)),
    }
}

/// Thư mục mở khi bấm "Mở thư mục": nơi chứa file XML, hoặc chính thư mục project mới.
fn parent_or_self(mode: NleMode, saved: PathBuf) -> Option<PathBuf> {
    match mode {
        NleMode::CapCutToFcp7 => saved.parent().map(Path::to_path_buf),
        NleMode::Fcp7ToCapCut => Some(saved),
    }
}

/// Gửi câu hỏi sang luồng giao diện và chờ người dùng chọn file (hoặc bỏ qua).
fn ask_ui(ask: Option<&RelinkSender>, file_name: &str, original: &str) -> Option<String> {
    let (reply, answer) = mpsc::channel();
    let question = RelinkQuestion {
        file_name: file_name.to_string(),
        original: original.to_string(),
        reply,
    };
    ask?.unbounded_send(question).ok()?;
    let picked = answer.recv().ok().flatten()?;
    Some(picked.to_string_lossy().into_owned())
}

/// Các clip video không đọc được timecode (server sẽ dùng mặc định) kèm lý do, để người dùng kiểm tra lại.
fn default_timecode_warnings(t: &'static Strings, clips: &[ClipReport]) -> Vec<FileFailure> {
    let mut seen = HashSet::new();
    clips
        .iter()
        .filter(|clip| clip.meta.src_tc != timecode::SRC_SKIP && seen.insert(clip.path.as_str()))
        .filter(|clip| clip.meta.src_tc == timecode::SRC_DEFAULT)
        .map(|clip| {
            let why = if !clip.exists {
                fill(t.nle_why_missing, &[("path", clip.path.clone())])
            } else {
                match &clip.embedded {
                    Some(Embedded::Unreadable(e)) => {
                        fill(t.nle_why_unreadable, &[("e", e.to_string())])
                    }
                    Some(Embedded::Found(_)) => t.nle_why_no_tc.to_string(),
                    Some(Embedded::NoMetadata) | None => t.nle_why_no_meta.to_string(),
                }
            };
            FileFailure {
                name: clip.name.clone(),
                reason: fill(
                    t.nle_default_tc,
                    &[("tc", clip.meta.tc.clone()), ("why", why)],
                ),
            }
        })
        .collect()
}
