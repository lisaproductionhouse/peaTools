//! `JobController` — chạy một tác vụ xử lý file (qua `Processor`) ở luồng nền và
//! giữ trạng thái cho giao diện: đang chạy (kèm tiến độ), xong, lỗi hoặc đã huỷ.
//! Mỗi màn hình có một controller riêng.

use std::sync::Arc;
use std::time::Duration;

use gpui_kit::*;

use crate::domain::{JobError, JobProgress, JobReport, JobRequest};
use crate::services::{FileQuestion, Processor, ProgressHandle};

/// Chu kỳ hỏi tiến độ từ luồng nền.
const POLL_INTERVAL: Duration = Duration::from_millis(80);

#[derive(Clone, Debug)]
pub enum JobStatus {
    Idle,
    Running(JobProgress),
    Done(JobReport),
    Failed(JobError),
    Cancelled,
}

pub struct JobController {
    processor: Arc<dyn Processor>,
    status: JobStatus,
    handle: Option<ProgressHandle>,
}

impl JobController {
    pub fn new(processor: Arc<dyn Processor>) -> Self {
        Self {
            processor,
            status: JobStatus::Idle,
            handle: None,
        }
    }

    pub fn status(&self) -> &JobStatus {
        &self.status
    }

    pub fn is_running(&self) -> bool {
        matches!(self.status, JobStatus::Running(_))
    }

    /// Bắt đầu tác vụ (bỏ qua nếu đang có tác vụ chạy).
    /// File bị thiếu mà tác vụ đang chờ người dùng chỉ (mỗi câu hỏi chỉ lấy một lần).
    pub fn take_question(&self) -> Option<FileQuestion> {
        self.handle.as_ref()?.take_question()
    }

    pub fn start(&mut self, request: JobRequest, cx: &mut Context<Self>) {
        if self.is_running() {
            return;
        }

        let handle = ProgressHandle::new();
        self.handle = Some(handle.clone());
        self.status = JobStatus::Running(JobProgress::default());
        cx.notify();

        // 1) Việc nặng chạy trên luồng nền; xong thì ghi kết quả về luồng giao diện.
        let processor = self.processor.clone();
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move { processor.run(request, &handle) })
                .await;
            this.update(cx, |this, cx| {
                this.handle = None;
                this.status = match result {
                    Ok(report) => JobStatus::Done(report),
                    Err(JobError::Cancelled) => JobStatus::Cancelled,
                    Err(error) => JobStatus::Failed(error),
                };
                cx.notify();
            })
            .ok();
        })
        .detach();

        // 2) Song song, hỏi tiến độ định kỳ cho tới khi tác vụ kết thúc.
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(POLL_INTERVAL).await;
                let keep_polling = this
                    .update(cx, |this, cx| {
                        let progress = match (&this.status, &this.handle) {
                            (JobStatus::Running(_), Some(handle)) => Some(handle.snapshot()),
                            _ => None,
                        };
                        match progress {
                            Some(progress) => {
                                this.status = JobStatus::Running(progress);
                                cx.notify();
                                true
                            }
                            None => false,
                        }
                    })
                    .unwrap_or(false);
                if !keep_polling {
                    break;
                }
            }
        })
        .detach();
    }

    /// Yêu cầu dừng tác vụ đang chạy.
    pub fn cancel(&mut self) {
        if let Some(handle) = &self.handle {
            handle.cancel();
        }
    }

    /// Đóng kết quả cũ, quay về trạng thái nghỉ.
    pub fn reset(&mut self, cx: &mut Context<Self>) {
        if !self.is_running() {
            self.status = JobStatus::Idle;
            cx.notify();
        }
    }
}
