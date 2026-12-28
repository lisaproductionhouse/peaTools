//! Bọc bộ xử lý bằng quy tắc của bản cũ: phải đăng nhập, trừ phí trước khi chạy, ghi log sau khi chạy.

use std::path::PathBuf;
use std::sync::Arc;

use peamark_core::tools::clean::CleanMode;
use peamark_core::tools::space;
use serde_json::{Value, json};

use super::engine::{Engine, ext_filter};
use super::server::{Amounts, Server};
use super::studio;
use super::{Processor, ProgressHandle};
use crate::domain::{JobError, JobPayload, JobReport, JobRequest, JunkKind};

pub struct Billed {
    server: Arc<Server>,
    engine: Engine,
}

impl Billed {
    pub fn new(server: Arc<Server>) -> Self {
        Self {
            server,
            engine: Engine::new(),
        }
    }
}

impl Processor for Billed {
    fn run(&self, request: JobRequest, progress: &ProgressHandle) -> Result<JobReport, JobError> {
        // Preset và C1 → XMP tự trừ phí theo từng bước chuyển đổi.
        match &request {
            JobRequest::Preset(preset) => {
                return studio::preset(&self.server, preset, request.kind(), progress);
            }
            JobRequest::NleConvert(nle) => {
                return studio::nle(&self.server, nle, request.kind(), progress);
            }
            JobRequest::C1XmpMix(mix) => {
                return studio::mix(&self.server, mix, request.kind(), progress);
            }
            _ => {}
        }
        // Khoá giá như bản cũ: quét Dọn dẹp, quét Dung lượng và Tạo list bị trừ phí; dời / xoá
        // và Lọc file thì không.
        let key = match &request {
            JobRequest::ScanJunk(_) => Some("clean"),
            JobRequest::ScanCapacity(_) => Some("opt"),
            JobRequest::ListFiles(_) => Some("tools"),
            _ => None,
        };
        let amounts = match key {
            Some(key) => self.server.charge(key)?,
            None => {
                self.server.guard()?;
                Amounts::default()
            }
        };
        let report = self.engine.run(request.clone(), progress)?;
        if let Some((tool, details)) = usage(&request, &report) {
            self.server.log_usage(tool, details, amounts);
        }
        Ok(report)
    }

    fn reveal_in_explorer(&self, paths: &[PathBuf]) -> Result<(), JobError> {
        self.engine.reveal_in_explorer(paths)
    }
}

/// Tên công cụ và nội dung log như bản cũ (`log_usage.php`).
fn usage(request: &JobRequest, report: &JobReport) -> Option<(&'static str, Value)> {
    match request {
        JobRequest::ScanJunk(scan) => {
            let mode = match scan.kind {
                JunkKind::OrphanSidecar => CleanMode::Sidecar,
                JunkKind::NonRaw => CleanMode::NonRaw,
                JunkKind::Duplicate => CleanMode::Duplicate,
            };
            Some((
                "clean",
                json!({"mode": mode.code(), "files_found": report.processed}),
            ))
        }
        JobRequest::ScanCapacity(scan) => {
            let sizes: Vec<u64> = match &*report.payload {
                JobPayload::Items(items) => items
                    .iter()
                    .filter(|item| !space::is_before_start(&item.name, &scan.start))
                    .map(|item| item.size)
                    .collect(),
                _ => Vec::new(),
            };
            let selected = scan
                .limit_bytes
                .and_then(|limit| space::select_sizes(&sizes, limit, scan.sequential).ok())
                .map_or(0, |selection| selection.picked.len());
            Some((
                "optimize",
                json!({
                    "limit_gb": scan.limit_text,
                    "sequential_mode": scan.sequential,
                    "start_file": scan.start,
                    "files_selected": selected,
                }),
            ))
        }
        // Chỉ ghi log khi có nội dung để xuất.
        JobRequest::ListFiles(list) if report.processed > 0 => Some((
            "Build List",
            json!({"extensions": ext_filter(&list.filter).labels()}),
        )),
        _ => None,
    }
}
