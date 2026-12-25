//! Preset (LR → C1, C1 → C1, LR → LR) và C1 → XMP Mix.
//!
//! - LR → C1: gửi từng file lên server (server chuyển đổi và trừ phí từng file), ghi `.costyle` vào thư mục nguồn.
//! - C1 → C1, LR → LR: cộng bù trừ thẳng vào file, sao lưu bản gốc vào `backup_…` trước.
//! - Mix: ghi giá trị của `.cos` vào bản sao XMP mẫu; chỉ hỏi server khi cần White Balance (server trừ phí).

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use peatools_core::tools::c1sync::{self, Plan};
use peatools_core::tools::convert::{
    self, C1Checks, C1Mode, C1Offsets, ConvertFailure, ItemOutcome, Output, Writer,
};
use peatools_core::tools::preset::PresetError;
use peatools_core::tools::pytext;
use peatools_core::tools::wbquery::{self, RequestError};
use serde_json::json;

use crate::domain::{
    ConversionResult, FileFailure, JobError, JobKind, JobPayload, JobReport, MixRequest, Param,
    PresetMode, PresetRequest, UnsavedFile,
};
use crate::i18n::{Strings, fill};
use crate::services::ProgressHandle;

use super::LiveCore;

pub(super) fn preset(
    core: &LiveCore,
    request: PresetRequest,
    progress: &ProgressHandle,
) -> Result<JobReport, JobError> {
    let PresetRequest {
        mode,
        source_dir,
        offsets,
    } = request;
    let batch_mode = match mode {
        PresetMode::LrToC1 => return lr_to_c1(core, source_dir, progress),
        PresetMode::C1ToC1 => C1Mode::C1ToC1,
        PresetMode::LrToLr => C1Mode::LrToLr,
    };
    batch(
        core,
        Batch {
            mode: batch_mode,
            folder: source_dir,
            params: offsets,
            rotation: false,
            template: None,
            out_dir: None,
        },
        progress,
    )
}

pub(super) fn mix(
    core: &LiveCore,
    request: MixRequest,
    progress: &ProgressHandle,
) -> Result<JobReport, JobError> {
    batch(
        core,
        Batch {
            mode: C1Mode::C1ToLr,
            folder: request.cos_dir,
            params: request.params,
            rotation: request.rotation,
            template: Some(request.template_xmp),
            out_dir: Some(request.output_dir),
        },
        progress,
    )
}

/// Ghi lại các file `.costyle` đã trả phí nhưng chưa ghi được; trả về những file vẫn chưa ghi được.
pub(super) fn save_unsaved(files: Vec<UnsavedFile>) -> Vec<UnsavedFile> {
    files
        .into_iter()
        .filter(|file| {
            convert::write_costyle(&file.folder, &file.backup_dir, &file.name, &file.content)
                .is_err()
        })
        .collect()
}

fn lr_to_c1(
    core: &LiveCore,
    folder: PathBuf,
    progress: &ProgressHandle,
) -> Result<JobReport, JobError> {
    let started = Instant::now();
    let t = core.strings();
    let names = source_names(t, &folder, || convert::lr_source_files(&folder))?;
    let token = core.session().token().to_owned();
    let backup_dir = folder.join(backup_name());
    let outputs = convert::costyle_output_names(&names);
    let total = names.len();
    let mut result = ConversionResult::default();
    let (mut done, mut sent, mut backed_up) = (0, 0, false);
    let mut aborted = None;

    for (index, (name, output)) in names.iter().zip(&outputs).enumerate() {
        if progress.is_cancelled() {
            break;
        }
        progress.report(clamp_u32(index), clamp_u32(total), name.clone());
        let data = match pytext::read_text_strict(&folder.join(name)) {
            Ok(data) => data,
            Err(e) => {
                result
                    .failures
                    .push(failure(name, format!("{}: {e}", t.err_read_file)));
                continue;
            }
        };
        sent += 1;
        let response = match core.service.convert_lr(&token, name, &data) {
            Ok(response) => response,
            Err(e) => {
                // Mất kết nối giữa chừng thì dừng, không gửi tiếp (như bản cũ).
                let reason = fill(
                    t.err_preset_aborted,
                    &[
                        ("done", done.to_string()),
                        ("total", total.to_string()),
                        ("e", e.to_string()),
                    ],
                );
                aborted = Some(reason.clone());
                result.failures.push(failure(name, reason));
                break;
            }
        };
        let deduction = match convert::check_response(&response) {
            Ok(deduction) => deduction,
            Err(f) => {
                result.failures.push(failure(name, failure_text(t, f)));
                continue;
            }
        };
        let charge = core.apply_deduction(&token, &deduction);
        match convert::text_of(&response, "costyle_content") {
            Some(content) => match convert::write_costyle(&folder, &backup_dir, output, &content) {
                Ok(replaced) => {
                    done += 1;
                    backed_up |= replaced;
                }
                Err(e) => {
                    result
                        .failures
                        .push(failure(name, format!("{}: {e}", t.err_write_file)));
                    result.unsaved.push(UnsavedFile {
                        folder: folder.clone(),
                        backup_dir: backup_dir.clone(),
                        name: output.clone(),
                        content,
                    });
                }
            },
            None => result
                .failures
                .push(failure(name, t.err_empty_result.into())),
        }
        core.log_usage("LR to C1", &json!({ "filename": name }), &charge);
    }

    if done == 0 && result.unsaved.is_empty() {
        if progress.is_cancelled() {
            return Err(JobError::Cancelled);
        }
        if let Some(reason) = aborted {
            return Err(JobError::Failed(reason));
        }
        if sent == 0 {
            return Err(JobError::Failed(t.err_nothing_readable.into()));
        }
    }
    Ok(JobReport {
        kind: JobKind::PresetConvert,
        processed: clamp_u32(done),
        skipped: clamp_u32(total - done),
        output_dir: Some(folder),
        backup_dir: backed_up.then_some(backup_dir),
        elapsed: started.elapsed(),
        payload: Arc::new(JobPayload::Conversion(result)),
    })
}

struct Batch {
    mode: C1Mode,
    folder: PathBuf,
    params: Vec<(Param, f64)>,
    rotation: bool,
    /// File XMP mẫu (chỉ Mix).
    template: Option<PathBuf>,
    /// Thư mục xuất (chỉ Mix; hai chế độ kia sửa tại chỗ).
    out_dir: Option<PathBuf>,
}

fn batch(core: &LiveCore, job: Batch, progress: &ProgressHandle) -> Result<JobReport, JobError> {
    let started = Instant::now();
    let t = core.strings();
    let Batch {
        mode,
        folder,
        params,
        rotation,
        template,
        out_dir,
    } = job;
    let names = source_names(t, &folder, || convert::source_files(&folder, mode))?;
    let template = template
        .map(|path| {
            pytext::read_text_strict(&path)
                .map_err(|e| JobError::Failed(format!("{}: {e}", t.err_read_file)))
        })
        .transpose()?;
    let (checks, offsets) = checks_and_offsets(&params, rotation);
    // Mix: sao lưu `.xmp` cũ vào thư mục con của thư mục xuất. Sửa tại chỗ: bản gốc vào `backup_…` trong nguồn.
    let (out_dir, backup_dir) = match out_dir {
        Some(out) => {
            let backup = out.join(backup_name());
            (out, backup)
        }
        None => {
            let backup = folder.join(backup_name());
            (backup.clone(), backup)
        }
    };

    let mut result = ConversionResult::default();
    let items = convert::read_sources(mode, &folder, &names, |name, e| {
        result
            .failures
            .push(failure(name, format!("{}: {e}", t.err_read_file)));
    });
    if items.is_empty() {
        return Err(JobError::Failed(t.err_nothing_readable.into()));
    }
    if progress.is_cancelled() {
        return Err(JobError::Cancelled);
    }

    let plan = Plan {
        mode,
        checks,
        offsets,
        template: template.as_deref(),
    };
    let token = core.session().token().to_owned();
    let (response, charge) = if plan.needs_server_wb() {
        // Kiểm tra mẫu và cỡ lô trước khi gửi (chưa trừ phí).
        let body = wbquery::request_json(
            &offsets,
            &items,
            template.as_deref().unwrap_or_default(),
            wbquery::MAX_BODY_BYTES,
        )
        .map_err(|e| JobError::Failed(request_error_text(t, &e)))?;
        progress.report(0, 0, t.preset_sending);
        let response = core
            .service
            .convert_c1_batch(&token, &body)
            .map_err(|e| JobError::Failed(format!("{}: {e}", t.err_batch_send)))?;
        let deduction =
            convert::check_response(&response).map_err(|f| JobError::Failed(failure_text(t, f)))?;
        let charge = core.apply_deduction(&token, &deduction);
        (Some(response), charge)
    } else {
        (None, core.charge("c1_xmp")?)
    };

    convert::make_dirs(&out_dir).map_err(|e| JobError::Failed(format!("{}: {e}", t.err_dest)))?;
    let server_results = response
        .as_ref()
        .map(convert::parse_results)
        .transpose()
        .map_err(JobError::Failed)?;
    let mut writer = Writer::new(Output {
        mode,
        src_folder: &folder,
        out_dir: &out_dir,
        backup_dir: &backup_dir,
    });
    let (mut done, mut backed_up) = (0, false);
    let mut record = |outcome: ItemOutcome| {
        if outcome.is_ok() {
            done += 1;
        }
        backed_up |= matches!(
            outcome,
            ItemOutcome::Converted {
                backed_up: true,
                ..
            } | ItemOutcome::Updated { .. }
        );
        if let Some(failed) = failure_of(t, outcome) {
            result.failures.push(failed);
        }
    };
    match &server_results {
        // Đã trả phí cho cả lô: ghi hết, không huỷ giữa chừng.
        Some(results) => {
            for (index, item) in results.iter().enumerate() {
                record(c1sync::process_with_server_wb(
                    &plan,
                    &mut writer,
                    &items,
                    item,
                ));
                progress.report(
                    clamp_u32(index + 1),
                    clamp_u32(results.len()),
                    item.filename.clone(),
                );
            }
        }
        None => {
            for (index, item) in items.iter().enumerate() {
                if progress.is_cancelled() {
                    break;
                }
                record(c1sync::process_local(&plan, &mut writer, item));
                progress.report(
                    clamp_u32(index + 1),
                    clamp_u32(items.len()),
                    item.filename.clone(),
                );
            }
        }
    }
    core.log_usage(
        "C1 to XMP",
        &json!({ "mode": mode.code(), "file_count": items.len(), "success_count": done }),
        &charge,
    );

    let (kind, output_dir) = if mode.in_place() {
        (JobKind::PresetAdjust, folder)
    } else {
        (JobKind::C1XmpMix, out_dir)
    };
    Ok(JobReport {
        kind,
        processed: clamp_u32(done),
        skipped: clamp_u32(names.len().saturating_sub(done)),
        output_dir: Some(output_dir),
        backup_dir: backed_up.then_some(backup_dir),
        elapsed: started.elapsed(),
        payload: Arc::new(JobPayload::Conversion(result)),
    })
}

/// Các thông số đã chọn → ô chọn và bù trừ của lõi. "WB" và "Tint" cùng thuộc White Balance: bật một trong
/// hai là lấy White Balance, thông số còn lại bù 0.
fn checks_and_offsets(params: &[(Param, f64)], rotation: bool) -> (C1Checks, C1Offsets) {
    let mut checks = C1Checks {
        exposure: false,
        brightness: false,
        wb: false,
        shadows: false,
        saturation: false,
        rotation,
    };
    let mut offsets = C1Offsets {
        exposure: 0.0,
        brightness: 0,
        temp: 0,
        tint: 0,
        shadows: 0,
        saturation: 0,
    };
    for &(param, value) in params {
        let whole = value.round() as i64;
        match param {
            Param::Exposure => (checks.exposure, offsets.exposure) = (true, value),
            Param::Brightness => (checks.brightness, offsets.brightness) = (true, whole),
            Param::Wb => (checks.wb, offsets.temp) = (true, whole),
            Param::Tint => (checks.wb, offsets.tint) = (true, whole),
            Param::Shadows => (checks.shadows, offsets.shadows) = (true, whole),
            Param::Sat => (checks.saturation, offsets.saturation) = (true, whole),
        }
    }
    (checks, offsets)
}

/// Danh sách file nguồn; thư mục sai hoặc không có file phù hợp thì báo ngay (chưa tính phí).
fn source_names(
    t: &'static Strings,
    folder: &Path,
    list: impl FnOnce() -> std::io::Result<Vec<String>>,
) -> Result<Vec<String>, JobError> {
    if !folder.is_dir() {
        return Err(JobError::Failed(t.err_invalid_dir.into()));
    }
    let names = list().map_err(|e| JobError::Failed(format!("{}: {e}", t.err_read_folder)))?;
    if names.is_empty() {
        return Err(JobError::Failed(t.err_no_sources.into()));
    }
    Ok(names)
}

fn backup_name() -> String {
    convert::backup_folder_name(chrono::Local::now().naive_local())
}

fn clamp_u32(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

fn failure(name: &str, reason: String) -> FileFailure {
    FileFailure {
        name: name.to_string(),
        reason,
    }
}

fn failure_text(t: &'static Strings, failure: ConvertFailure) -> String {
    match failure {
        ConvertFailure::Server(message) => message.unwrap_or_else(|| t.err_server.into()),
        ConvertFailure::BadResponse(text) => text,
    }
}

fn failure_of(t: &'static Strings, outcome: ItemOutcome) -> Option<FileFailure> {
    let (name, reason) = match outcome {
        ItemOutcome::Converted { .. } | ItemOutcome::Updated { .. } => return None,
        ItemOutcome::ServerError { name, message } => {
            (name, message.unwrap_or_else(|| t.err_unknown.into()))
        }
        ItemOutcome::EmptyContent { name } => (name, t.err_empty_result.into()),
        ItemOutcome::BadName { name } => (name, t.err_bad_name.into()),
        ItemOutcome::NoServerWb { name } => (name, t.err_no_server_wb.into()),
        ItemOutcome::Unprocessable { name, error } => (name, preset_error_text(t, &error)),
        ItemOutcome::WriteFailed { name, error } => {
            (name, format!("{}: {error}", t.err_write_file))
        }
    };
    Some(FileFailure { name, reason })
}

fn preset_error_text(t: &'static Strings, error: &PresetError) -> String {
    match error {
        PresetError::Xml(e) => fill(t.err_xml, &[("e", e.to_string())]),
        PresetError::MissingElement(what) => fill(t.err_element, &[("what", what.to_string())]),
        PresetError::MissingAttribute(what) => fill(t.err_attribute, &[("what", what.to_string())]),
    }
}

fn request_error_text(t: &'static Strings, error: &RequestError) -> String {
    let mib = |bytes: usize| format!("{:.1}", bytes as f64 / (1024.0 * 1024.0));
    match error {
        RequestError::Template(e) => fill(t.err_bad_template, &[("e", preset_error_text(t, e))]),
        RequestError::TooLarge { bytes, limit } => fill(
            t.err_too_large,
            &[("size", mib(*bytes)), ("max", mib(*limit))],
        ),
    }
}
