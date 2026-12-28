//! Preset (LR → C1, C1 → C1, LR → LR) và C1 → XMP Mix: chuyển đổi kèm trừ phí.
//! Một khi đã trừ phí thì làm nốt (không huỷ giữa chừng) để người dùng nhận đủ thứ đã trả tiền. Preset trừ phí theo
//! từng file nên chỉ huỷ được giữa hai file.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use chrono::Local;
use peamark_core::tools::c1sync::{self, Plan};
use peamark_core::tools::convert::{
    self, BatchItem, C1Checks, C1Mode, C1Offsets, ConvertFailure, ItemOutcome, Output, Writer,
    is_plain_file_name,
};
use peamark_core::tools::nle::capcut::{self, ClipReport, Settings};
use peamark_core::tools::nle::relink::Relink;
use peamark_core::tools::nle::{self, NleApp, NleFailure, NleMode, save, timecode};
use peamark_core::tools::preset::costyle_white_balance;
use peamark_core::tools::{pytext, wbquery};
use serde_json::json;

use super::server::{Amounts, Server};
use super::{Backend, ProgressHandle};
use crate::domain::{
    JobError, JobKind, JobPayload, JobReport, Lang, LogEntry, LogStatus, MixRequest, NleFormat,
    NleRequest, Param, PresetMode, PresetRequest, PresetSource, Reason,
};
use crate::i18n;

/// Số liệu của một lần chạy.
#[derive(Default)]
struct Done {
    ok: usize,
    failed: usize,
    /// Không xử lý nhưng không phải lỗi (không đổi gì / chưa tới lượt).
    skipped: usize,
    /// Trong đó số file không đổi vì style không lưu WB / Tint.
    unstored: usize,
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

    fn skip(&mut self, folder: &Path, name: &str, status: LogStatus, detail: String) {
        self.skipped += 1;
        self.log.push(LogEntry {
            status,
            name: name.to_owned(),
            detail,
            size: fs::metadata(folder.join(name)).map_or(0, |meta| meta.len()),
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
            let reason = match self.skipped {
                0 => Reason::NothingToScan,
                n if n == self.unstored => Reason::NoStoredWhiteBalance,
                _ => Reason::NothingToChange,
            };
            return Err(self
                .first_error
                .map_or(JobError::Known(reason), JobError::Failed));
        }
        Ok(JobReport {
            kind,
            processed: self.ok as u32,
            skipped: (self.failed + self.skipped) as u32,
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
    let (folder, names) = preset_files(request.mode, &request.source)?;
    let adjust = |mode| adjust_in_place(server, mode, &folder, &names, &request.offsets, progress);
    let done = match request.mode {
        PresetMode::LrToC1 => lr_to_c1(server, &folder, &names, progress)?,
        PresetMode::C1ToC1 => adjust(C1Mode::C1ToC1)?,
        PresetMode::LrToLr => adjust(C1Mode::LrToLr)?,
    };
    done.report(kind, started)
}

/// Thư mục làm việc và tên các preset của một lần chạy: đúng file đã chọn (đơn lẻ) hoặc mọi file
/// đúng loại trong thư mục (hàng loạt).
fn preset_files(
    mode: PresetMode,
    source: &PresetSource,
) -> Result<(PathBuf, Vec<String>), JobError> {
    match source {
        PresetSource::File(file) => {
            let name = file
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .filter(|name| mode.accepts(name));
            match (file.parent(), name) {
                (Some(folder), Some(name)) => Ok((folder.to_path_buf(), vec![name])),
                _ => Err(JobError::Known(Reason::NothingToScan)),
            }
        }
        PresetSource::Folder(folder) => {
            let names = match mode {
                PresetMode::LrToC1 => convert::lr_source_files(folder),
                PresetMode::C1ToC1 => convert::source_files(folder, C1Mode::C1ToC1),
                PresetMode::LrToLr => convert::source_files(folder, C1Mode::LrToLr),
            };
            Ok((folder.clone(), names.map_err(io_error)?))
        }
    }
}

/// C1 → C1 (`.costyle`) và LR → LR (`.xmp`): cộng bù trừ tại chỗ (bản gốc được sao lưu), trừ phí
/// `c1_xmp` cho TỪNG preset. Tính trên máy trước rồi mới trừ phí nên file lỗi hay không đổi gì thì
/// không mất phí.
fn adjust_in_place(
    server: &Server,
    mode: C1Mode,
    folder: &Path,
    names: &[String],
    params: &[(Param, f64)],
    progress: &ProgressHandle,
) -> Result<Done, JobError> {
    let mut done = Done {
        output_dir: Some(folder.to_path_buf()),
        ..Done::default()
    };
    let items = convert::read_sources(mode, folder, names, |name, e| {
        done.fail(name, e.to_string());
    });
    let (mut checks, offsets) = adjustments(params);
    // Style lưu Kelvin và Tint riêng nên ô Tint dùng được một mình (ô không tick thì bù 0).
    if mode == C1Mode::C1ToC1 {
        checks.wb |= offsets.tint != 0;
    }
    let plan = Plan {
        mode,
        checks,
        offsets,
        template: None,
    };
    let t = i18n::strings(server.lang());
    // (tên file, nội dung mới, ghi chú) của các preset thực sự thay đổi.
    let mut changes = Vec::new();
    for item in &items {
        let name = item.filename.as_str();
        let note = (mode == C1Mode::C1ToC1)
            .then(|| unstored_white_balance(&item.cos_data, &offsets))
            .filter(|keys| !keys.is_empty())
            .map(|keys| t.preset_unstored_wb.replace("{keys}", &keys.join(", ")));
        match c1sync::convert(&plan, &item.cos_data, None) {
            Ok(content) if content == item.cos_data => {
                done.unstored += usize::from(note.is_some());
                done.skip(folder, name, LogStatus::Unchanged, note.unwrap_or_default());
            }
            Ok(content) if is_plain_file_name(name) => changes.push((name, content, note)),
            Ok(_) => done.fail(name, "Tên file không hợp lệ".into()),
            Err(error) => done.fail(name, error.to_string()),
        }
    }
    if changes.is_empty() {
        return Ok(done);
    }
    if progress.is_cancelled() {
        return Err(JobError::Cancelled);
    }

    // Tạo thư mục sao lưu trước khi trừ phí: không tạo được thì chưa mất gì.
    let backup_dir = folder.join(backup_name());
    convert::make_dirs(&backup_dir).map_err(io_error)?;
    let mut writer = Writer::new(Output {
        mode,
        src_folder: folder,
        out_dir: &backup_dir,
        backup_dir: &backup_dir,
    });
    let total = changes.len() as u32;
    let mut paid = 0;
    let mut amounts = Amounts::default();
    // Lý do dừng giữa chừng (huỷ / không trừ được phí), ghi cho các file còn lại.
    let mut stopped = None;
    // Đã trả phí mà không ghi được vào thư mục nguồn.
    let mut rescued: Option<(u32, PathBuf)> = None;

    for (name, content, note) in &changes {
        progress.report(paid as u32, total, *name);
        let charge = if progress.is_cancelled() {
            Err(JobError::Cancelled)
        } else {
            server.charge("c1_xmp")
        };
        match charge {
            Ok(spent) => {
                amounts.gold += spent.gold;
                amounts.coin += spent.coin;
                paid += 1;
            }
            // Chưa trả đồng nào: bỏ cả lần chạy, không để lại thư mục sao lưu rỗng.
            Err(error) if paid == 0 => {
                let _ = fs::remove_dir(&backup_dir);
                return Err(error);
            }
            Err(error) => {
                stopped = Some(stop_reason(&error, server.lang()));
                break;
            }
        }
        match writer.write(name, content) {
            ItemOutcome::Updated { .. } => {
                done.succeed(name, &folder.join(name), true);
                // Tên file đã có ở cột riêng nên ghi chú thay chỗ tên file trong chi tiết.
                if let (Some(note), Some(entry)) = (note, done.log.last_mut()) {
                    entry.detail = format!("{note} · .bak");
                }
                done.backup_dir = Some(backup_dir.clone());
            }
            _ => {
                let spare = rescue(name, content)?;
                rescued.get_or_insert((0, spare)).0 += 1;
            }
        }
    }
    if let Some(reason) = stopped {
        for (name, ..) in &changes[paid..] {
            done.skip(folder, name, LogStatus::NotRun, reason.clone());
        }
    }
    progress.report(paid as u32, total, "");
    server.log_usage(
        "C1 to XMP",
        json!({"mode": mode.code(), "file_count": items.len(), "success_count": done.ok}),
        amounts,
    );
    if let Some((count, dir)) = rescued {
        return Err(JobError::Unsaved { count, dir });
    }
    Ok(done)
}

/// Nhãn các ô WB / Tint được bù nhưng style không lưu sẵn giá trị để cộng.
fn unstored_white_balance(content: &str, offsets: &C1Offsets) -> Vec<&'static str> {
    let (temperature, tint) = costyle_white_balance(content).unwrap_or_default();
    [
        (Param::Wb, offsets.temp, temperature),
        (Param::Tint, offsets.tint, tint),
    ]
    .into_iter()
    .filter(|(_, offset, stored)| *offset != 0 && stored.is_none())
    .map(|(param, ..)| param.label())
    .collect()
}

/// Ghi chú cho các file chưa xử lý khi một lô dừng giữa chừng.
fn stop_reason(error: &JobError, lang: Lang) -> String {
    let t = i18n::strings(lang);
    match error {
        JobError::Cancelled => String::new(),
        JobError::Known(Reason::PayFailed) => t.err_pay_failed.to_owned(),
        JobError::Known(Reason::NotSignedIn) => t.err_not_signed_in.to_owned(),
        JobError::Known(Reason::UpdateRequired) => t.err_update_required.to_owned(),
        error => error.to_string(),
    }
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

/// CapCut ↔ FCP7/Premiere: chuẩn bị dữ liệu trên máy, máy chủ chuyển đổi và trừ phí, ghi kết
/// quả vào thư mục người dùng đã chọn.
pub(super) fn nle(
    server: &Server,
    request: &NleRequest,
    kind: JobKind,
    progress: &ProgressHandle,
) -> Result<JobReport, JobError> {
    let started = Instant::now();
    server.guard()?;
    let app = |format| match format {
        NleFormat::CapCut => NleApp::CapCut,
        NleFormat::Fcp7Premiere => NleApp::Fcp7,
    };
    let mode = NleMode::of(app(request.source), app(request.target))
        .ok_or_else(|| JobError::Failed(format!("{:?} → {:?}", request.source, request.target)))?;
    let mut done = Done {
        output_dir: Some(request.out_dir.clone()),
        ..Done::default()
    };
    progress.report(0, 3, "");

    let (data, name) = match request.source {
        NleFormat::CapCut => {
            let mut memory = Relink::new();
            let mut ask = |file: &str, _original: &str| {
                progress
                    .ask_file(file)
                    .map(|path| path.to_string_lossy().into_owned())
            };
            let prepared = capcut::prepare(
                &request.project_dir.to_string_lossy(),
                request.relink_video,
                &mut memory,
                &mut ask,
                Settings {
                    fps: &request.fps_text,
                    df_ndf: request.frame_format.label(),
                },
            )
            .map_err(JobError::Failed)?;
            done.log = clip_log(&prepared.clips);
            (prepared.payload, prepared.project_name)
        }
        NleFormat::Fcp7Premiere => {
            let xml = save::read_xml(&request.project_dir).map_err(JobError::Failed)?;
            (xml, save::timeline_name(&request.project_dir))
        }
    };
    if progress.is_cancelled() {
        return Err(JobError::Cancelled);
    }
    progress.report(1, 3, "");

    let response = server
        .service()
        .convert_nle(&server.token(), mode, &data)
        .map_err(|e| JobError::Failed(e.to_string()))?;
    let deduction = nle::check_response(&response).map_err(|failure| {
        JobError::Failed(match failure {
            NleFailure::Server(message) => message.unwrap_or_else(|| "Lỗi Server".into()),
            NleFailure::BadResponse(text) => text,
        })
    })?;
    let amounts = server.deducted(&deduction);
    server.log_usage("NLE Convert", json!({"mode": mode.code()}), amounts);
    let content = nle::result_file(&response)
        .ok_or_else(|| JobError::Failed("Máy chủ không trả về kết quả".into()))?;
    progress.report(2, 3, "");

    let written = match request.target {
        NleFormat::Fcp7Premiere => {
            let out = request.out_dir.to_string_lossy();
            let path = request.out_dir.join(save::suggest_xml_name(&out, &name));
            save::write_xml(&path, &content).map(|()| path)
        }
        NleFormat::CapCut => save::parse_capcut_result(&content)
            .and_then(|files| save::write_capcut_project(&request.out_dir, &name, &files)),
    };
    let path = match written {
        Ok(path) => path,
        Err(_) => {
            // Đã trả phí: giữ lại kết quả máy chủ để không mất.
            let file = match request.target {
                NleFormat::Fcp7Premiere => "ket_qua.xml",
                NleFormat::CapCut => "ket_qua_capcut.json",
            };
            let dir = rescue(file, &content)?;
            return Err(JobError::Unsaved { count: 1, dir });
        }
    };
    progress.report(3, 3, "");
    let output = path
        .file_name()
        .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
    done.ok = done.log.len().max(1);
    done.log.insert(
        0,
        LogEntry {
            status: LogStatus::Converted,
            name: output,
            detail: path.display().to_string(),
            size: fs::metadata(&path).map_or(0, |meta| if meta.is_file() { meta.len() } else { 0 }),
        },
    );
    done.report(kind, started)
}

/// Mỗi file media một dòng: timecode, fps đọc được (hoặc mặc định) và đường dẫn.
fn clip_log(clips: &[ClipReport]) -> Vec<LogEntry> {
    let mut seen = std::collections::HashSet::new();
    clips
        .iter()
        .filter(|clip| clip.meta.src_tc != timecode::SRC_SKIP && seen.insert(clip.path.as_str()))
        .map(|clip| {
            let fps = if clip.meta.fps == "0" {
                "?"
            } else {
                clip.meta.fps.as_str()
            };
            let status = if !clip.exists {
                LogStatus::Missing
            } else if clip.meta.src_tc == timecode::SRC_DEFAULT {
                LogStatus::DefaultTc
            } else {
                LogStatus::Converted
            };
            LogEntry {
                status,
                name: clip.name.clone(),
                detail: format!("TC {} · {fps} fps · {}", clip.meta.tc, clip.path),
                size: fs::metadata(&clip.path).map_or(0, |meta| meta.len()),
            }
        })
        .collect()
}

/// LR → C1: mỗi file gửi lên `lr_xmp_to_c1.php` (máy chủ trừ phí từng file), ghi `.costyle` vào
/// thư mục nguồn, bản bị ghi đè được sao lưu.
fn lr_to_c1(
    server: &Server,
    folder: &Path,
    names: &[String],
    progress: &ProgressHandle,
) -> Result<Done, JobError> {
    let backup_dir = folder.join(backup_name());
    let outputs = convert::costyle_output_names(names);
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

/// Một lô `.cos` của C1 → XMP Mix.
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
