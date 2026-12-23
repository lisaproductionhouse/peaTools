//! Preset (LR → C1, C1 → C1, LR → LR) và C1 → XMP Mix: chuyển đổi kèm trừ phí đúng luồng của bản cũ.
//! Một khi đã trừ phí thì làm nốt (không huỷ giữa chừng) để người dùng nhận đủ thứ đã trả tiền.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use chrono::Local;
use peamark_core::tools::c1sync::{self, Plan};
use peamark_core::tools::convert::{
    self, BatchItem, C1Checks, C1Mode, C1Offsets, ConvertFailure, ItemOutcome, Output, Writer,
};
use peamark_core::tools::{pytext, wbquery};
use serde_json::json;

use super::ProgressHandle;
use super::server::Server;
use crate::domain::{
    JobError, JobKind, JobPayload, JobReport, LogEntry, LogStatus, MixRequest, Param, PresetMode,
    PresetRequest, Reason,
};

/// Số liệu của một lần chạy.
#[derive(Default)]
struct Done {
    ok: usize,
    failed: usize,
    output_dir: Option<PathBuf>,
    backup_dir: Option<PathBuf>,
    /// Thông báo của lỗi đầu tiên (dùng khi không file nào thành công).
    first_error: Option<String>,
    log: Vec<LogEntry>,
}

impl Done {
    fn fail(&mut self, name: &str, reason: String) {
        self.failed += 1;
        self.first_error.get_or_insert(if reason.is_empty() {
            name.to_owned()
        } else {
            format!("{name}: {reason}")
        });
        self.log.push(LogEntry {
            status: LogStatus::Failed,
            name: name.to_owned(),
            detail: reason,
            size: 0,
        });
    }

    fn succeed(&mut self, name: &str, output: &Path, backed_up: bool) {
        self.ok += 1;
        let file = output
            .file_name()
            .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
        self.log.push(LogEntry {
            status: LogStatus::Converted,
            name: name.to_owned(),
            detail: if backed_up {
                format!("{file} · .bak")
            } else {
                file
            },
            size: fs::metadata(output).map_or(0, |meta| meta.len()),
        });
    }

    fn report(self, kind: JobKind, started: Instant) -> Result<JobReport, JobError> {
        if self.ok == 0 {
            return Err(self
                .first_error
                .map_or(JobError::Known(Reason::NothingToScan), JobError::Failed));
        }
        Ok(JobReport {
            kind,
            processed: self.ok as u32,
            skipped: self.failed as u32,
            output_dir: self.output_dir,
            backup_dir: self.backup_dir,
            elapsed: started.elapsed(),
            payload: Arc::new(JobPayload::Log(self.log)),
        })
    }
}

pub(super) fn preset(
    server: &Server,
    request: &PresetRequest,
    kind: JobKind,
    progress: &ProgressHandle,
) -> Result<JobReport, JobError> {
    let started = Instant::now();
    server.guard()?;
    let folder = &request.source_dir;
    let done = match request.mode {
        PresetMode::LrToC1 => lr_to_c1(server, folder, progress)?,
        mode => {
            let mode = if mode == PresetMode::C1ToC1 {
                C1Mode::C1ToC1
            } else {
                C1Mode::LrToLr
            };
            let names = convert::source_files(folder, mode).map_err(io_error)?;
            let backup_dir = folder.join(backup_name());
            let batch = Batch {
                mode,
                folder,
                names,
                params: &request.offsets,
                template: None,
                rotation: false,
                // Sửa tại chỗ: "thư mục xuất" cần tạo chính là thư mục sao lưu.
                out_dir: backup_dir.clone(),
                backup_dir,
            };
            run_batch(server, batch, progress)?
        }
    };
    done.report(kind, started)
}

pub(super) fn mix(
    server: &Server,
    request: &MixRequest,
    kind: JobKind,
    progress: &ProgressHandle,
) -> Result<JobReport, JobError> {
    let started = Instant::now();
    server.guard()?;
    let names = convert::source_files(&request.cos_dir, C1Mode::C1ToLr).map_err(io_error)?;
    let template = pytext::read_text_strict(&request.template_xmp)
        .map_err(|e| JobError::Failed(e.to_string()))?;
    let batch = Batch {
        mode: C1Mode::C1ToLr,
        folder: &request.cos_dir,
        names,
        params: &request.params,
        template: Some(template),
        rotation: request.rotation,
        out_dir: request.out_dir.clone(),
        backup_dir: request.out_dir.join(backup_name()),
    };
    run_batch(server, batch, progress)?.report(kind, started)
}

/// LR → C1: mỗi file gửi lên `lr_xmp_to_c1.php` (máy chủ trừ phí từng file), ghi `.costyle` vào
/// thư mục nguồn, bản bị ghi đè được sao lưu.
fn lr_to_c1(server: &Server, folder: &Path, progress: &ProgressHandle) -> Result<Done, JobError> {
    let names = convert::lr_source_files(folder).map_err(io_error)?;
    let backup_dir = folder.join(backup_name());
    let outputs = convert::costyle_output_names(&names);
    let total = names.len() as u32;
    let token = server.token();
    let mut done = Done {
        output_dir: Some(folder.to_path_buf()),
        ..Done::default()
    };
    // Kết quả đã trả phí mà không ghi được vào thư mục nguồn.
    let mut rescued: Option<(u32, PathBuf)> = None;

    for (index, (name, dst)) in names.iter().zip(&outputs).enumerate() {
        if progress.is_cancelled() {
            return Err(JobError::Cancelled);
        }
        progress.report(index as u32, total, name.as_str());
        let data = match pytext::read_text_strict(&folder.join(name)) {
            Ok(data) => data,
            Err(e) => {
                done.fail(name, e.to_string());
                continue;
            }
        };
        // Mất kết nối thì dừng hẳn (các file trước đó đã xong và đã trừ phí).
        let response = server
            .service()
            .convert_lr(&token, name, &data)
            .map_err(|e| JobError::Failed(format!("{name}: {e} ({}/{total})", done.ok)))?;
        let deduction = match convert::check_response(&response) {
            Ok(deduction) => deduction,
            Err(failure) => {
                done.fail(name, failure_text(failure, ""));
                continue;
            }
        };
        let amounts = server.deducted(&deduction);
        match convert::text_of(&response, "costyle_content") {
            Some(content) => match convert::write_costyle(folder, &backup_dir, dst, &content) {
                Ok(backed_up) => {
                    done.succeed(name, &folder.join(dst), backed_up);
                    if backed_up {
                        done.backup_dir = Some(backup_dir.clone());
                    }
                }
                Err(_) => {
                    let spare = rescue(dst, &content)?;
                    rescued.get_or_insert((0, spare)).0 += 1;
                }
            },
            None => done.fail(name, String::new()),
        }
        server.log_usage("LR to C1", json!({"filename": name}), amounts);
    }
    progress.report(total, total, "");
    if let Some((count, dir)) = rescued {
        return Err(JobError::Unsaved { count, dir });
    }
    Ok(done)
}

/// Ghi tạm nội dung đã trả phí vào thư mục tạm của hệ thống.
fn rescue(name: &str, content: &str) -> Result<PathBuf, JobError> {
    let dir = std::env::temp_dir().join("PeaTools_chua_luu");
    fs::create_dir_all(&dir)
        .and_then(|()| fs::write(dir.join(name), content))
        .map_err(io_error)?;
    Ok(dir)
}

/// Một lô `.cos` / `.xmp` (C1 → C1, LR → LR, C1 → XMP Mix).
struct Batch<'a> {
    mode: C1Mode,
    folder: &'a Path,
    names: Vec<String>,
    params: &'a [(Param, f64)],
    template: Option<String>,
    rotation: bool,
    out_dir: PathBuf,
    backup_dir: PathBuf,
}

fn run_batch(
    server: &Server,
    batch: Batch<'_>,
    progress: &ProgressHandle,
) -> Result<Done, JobError> {
    let mut done = Done {
        output_dir: Some(if batch.mode.in_place() {
            batch.folder.to_path_buf()
        } else {
            batch.out_dir.clone()
        }),
        ..Done::default()
    };
    let items: Vec<BatchItem> =
        convert::read_sources(batch.mode, batch.folder, &batch.names, |name, e| {
            done.fail(name, e.to_string());
        });
    if items.is_empty() {
        return Ok(done);
    }
    let (mut checks, offsets) = adjustments(batch.params);
    checks.rotation = batch.rotation;
    let plan = Plan {
        mode: batch.mode,
        checks,
        offsets,
        template: batch.template.as_deref(),
    };
    if progress.is_cancelled() {
        return Err(JobError::Cancelled);
    }
    let total = items.len() as u32;
    progress.report(0, total, "");

    // Có White Balance ở C1 → XMP thì máy chủ tính và trừ phí; còn lại trừ phí rồi làm trên máy.
    let (reply, amounts) = if plan.needs_server_wb() {
        let template = batch.template.as_deref().unwrap_or_default();
        let body = wbquery::request_json(&offsets, &items, template, wbquery::MAX_BODY_BYTES)
            .map_err(|e| JobError::Failed(format!("{e:?}")))?;
        let response = server
            .service()
            .convert_c1_batch(&server.token(), &body)
            .map_err(|e| JobError::Failed(e.to_string()))?;
        let deduction = convert::check_response(&response)
            .map_err(|failure| JobError::Failed(failure_text(failure, "")))?;
        let amounts = server.deducted(&deduction);
        let results = convert::parse_results(&response).map_err(JobError::Failed)?;
        (Some(results), amounts)
    } else {
        (None, server.charge("c1_xmp")?)
    };

    convert::make_dirs(&batch.out_dir).map_err(io_error)?;
    let mut writer = Writer::new(Output {
        mode: batch.mode,
        src_folder: batch.folder,
        out_dir: &batch.out_dir,
        backup_dir: &batch.backup_dir,
    });
    let record = |outcome: ItemOutcome, done: &mut Done| match outcome {
        ItemOutcome::Converted {
            src,
            dst,
            backed_up,
        } => {
            done.succeed(&src, &batch.out_dir.join(&dst), backed_up);
            if backed_up {
                done.backup_dir = Some(batch.backup_dir.clone());
            }
        }
        ItemOutcome::Updated { name } => {
            done.succeed(&name, &batch.folder.join(&name), true);
            done.backup_dir = Some(batch.backup_dir.clone());
        }
        ItemOutcome::ServerError { name, message } => {
            done.fail(&name, message.unwrap_or_default());
        }
        ItemOutcome::WriteFailed { name, error } => done.fail(&name, error.to_string()),
        ItemOutcome::Unprocessable { name, error } => done.fail(&name, format!("{error:?}")),
        ItemOutcome::EmptyContent { name }
        | ItemOutcome::BadName { name }
        | ItemOutcome::NoServerWb { name } => done.fail(&name, String::new()),
    };
    let results = reply.as_deref();
    let steps = results.map_or(items.len(), <[_]>::len);
    for index in 0..steps {
        let outcome = match results {
            Some(results) => {
                c1sync::process_with_server_wb(&plan, &mut writer, &items, &results[index])
            }
            None => c1sync::process_local(&plan, &mut writer, &items[index]),
        };
        record(outcome, &mut done);
        progress.report(index as u32 + 1, total, "");
    }
    server.log_usage(
        "C1 to XMP",
        json!({"mode": batch.mode.code(), "file_count": items.len(), "success_count": done.ok}),
        amounts,
    );
    Ok(done)
}

/// Thông số đang bật của giao diện → ô tick và giá trị bù trừ của lõi (góc xoay là ô riêng).
fn adjustments(params: &[(Param, f64)]) -> (C1Checks, C1Offsets) {
    let has = |param| params.iter().any(|(p, _)| *p == param);
    let value = |param| {
        params
            .iter()
            .find(|(p, _)| *p == param)
            .map_or(0.0, |(_, v)| *v)
    };
    let checks = C1Checks {
        exposure: has(Param::Exposure),
        brightness: has(Param::Brightness),
        wb: has(Param::Wb),
        shadows: has(Param::Shadows),
        saturation: has(Param::Sat),
        rotation: false,
    };
    let whole = |param| value(param).round() as i64;
    let offsets = C1Offsets {
        exposure: value(Param::Exposure),
        brightness: whole(Param::Brightness),
        temp: whole(Param::Wb),
        tint: whole(Param::Tint),
        shadows: whole(Param::Shadows),
        saturation: whole(Param::Sat),
    };
    (checks, offsets)
}

fn backup_name() -> String {
    convert::backup_folder_name(Local::now().naive_local())
}

fn failure_text(failure: ConvertFailure, name: &str) -> String {
    let text = match failure {
        ConvertFailure::Server(message) => message.unwrap_or_else(|| "Lỗi Server".into()),
        ConvertFailure::BadResponse(text) => text,
    };
    if name.is_empty() {
        text
    } else {
        format!("{name}: {text}")
    }
}

fn io_error(error: std::io::Error) -> JobError {
    JobError::Failed(error.to_string())
}

#[cfg(test)]
mod tests;
