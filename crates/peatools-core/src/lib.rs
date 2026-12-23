//! Lõi xử lý của PeaTools: không phụ thuộc giao diện, kiểm thử được trên mọi hệ điều hành.
//!
//! Lấy từ `peamark-core` của bản egui (bỏ bảng chuỗi giao diện cũ và hiệu ứng banner). Mọi hành vi nói chuyện
//! với server PHP (`app-api`) và mọi quy tắc nghiệp vụ giữ nguyên như bản đã kiểm thử.

pub mod api;
pub mod codec;
pub mod config;
pub mod consts;
pub mod diag;
pub mod lang;
pub mod models;
pub mod pycompat;
pub mod service;
pub mod session;
pub mod system;
pub mod tools;
pub mod version;

/// Máy chủ HTTP giả cho test (bật bằng feature `testutil` khi crate khác cần dùng).
#[cfg(any(test, feature = "testutil"))]
pub mod testutil;
