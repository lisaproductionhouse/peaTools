//! Kênh báo tiến độ / huỷ giữa luồng xử lý nền và giao diện.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use crate::domain::JobProgress;

#[derive(Default)]
struct Shared {
    progress: Mutex<JobProgress>,
    cancelled: AtomicBool,
    question: Mutex<Option<FileQuestion>>,
}

/// Tác vụ đang chờ người dùng chỉ một file bị thiếu (relink). Bỏ `reply` = không chọn.
pub struct FileQuestion {
    pub name: String,
    pub reply: mpsc::Sender<PathBuf>,
}

/// `Processor` gọi `report` để báo tiến độ và kiểm tra `is_cancelled` để dừng sớm;
/// giao diện gọi `snapshot` để vẽ thanh tiến độ và `cancel` khi người dùng bấm Huỷ.
#[derive(Clone, Default)]
pub struct ProgressHandle {
    shared: Arc<Shared>,
}

impl ProgressHandle {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn report(&self, done: u32, total: u32, message: impl Into<String>) {
        let mut progress = self
            .shared
            .progress
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        *progress = JobProgress {
            done,
            total,
            message: message.into(),
        };
    }

    pub fn snapshot(&self) -> JobProgress {
        self.shared
            .progress
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    /// Gọi từ luồng nền: chờ giao diện trả lời (`None` nếu người dùng bỏ qua hoặc huỷ tác vụ).
    pub fn ask_file(&self, name: &str) -> Option<PathBuf> {
        let (reply, answer) = mpsc::channel();
        *self.question() = Some(FileQuestion {
            name: name.to_owned(),
            reply,
        });
        loop {
            match answer.recv_timeout(Duration::from_millis(200)) {
                Ok(path) => return Some(path),
                Err(RecvTimeoutError::Disconnected) => return None,
                Err(RecvTimeoutError::Timeout) if self.is_cancelled() => {
                    self.question().take();
                    return None;
                }
                Err(RecvTimeoutError::Timeout) => {}
            }
        }
    }

    /// Lấy câu hỏi đang chờ (giao diện mở hộp chọn file).
    pub fn take_question(&self) -> Option<FileQuestion> {
        self.question().take()
    }

    fn question(&self) -> std::sync::MutexGuard<'_, Option<FileQuestion>> {
        self.shared
            .question
            .lock()
            .unwrap_or_else(|e| e.into_inner())
    }

    pub fn cancel(&self) {
        self.shared.cancelled.store(true, Ordering::Relaxed);
    }

    pub fn is_cancelled(&self) -> bool {
        self.shared.cancelled.load(Ordering::Relaxed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clones_share_progress_and_cancellation() {
        let handle = ProgressHandle::new();
        let worker = handle.clone();

        worker.report(3, 10, "a.cos");
        assert_eq!(
            handle.snapshot(),
            JobProgress {
                done: 3,
                total: 10,
                message: "a.cos".into()
            }
        );

        assert!(!worker.is_cancelled());
        handle.cancel();
        assert!(worker.is_cancelled());
    }
}
