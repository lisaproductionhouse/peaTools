//! Lõi nghiệp vụ của PeaMark: không phụ thuộc GUI, kiểm thử được trên mọi hệ điều hành.
//!
//! Mọi hành vi nói chuyện với server PHP (`app-api`) và mọi quy tắc nghiệp vụ lấy nguyên từ `PeaTools.py`,
//! đối chiếu với `PeaMark_v74_client_api_contract.md`.

pub mod api;
pub mod banner;
pub mod codec;
pub mod config;
pub mod consts;
pub mod diag;
pub mod i18n;
pub mod models;
pub mod pycompat;
pub mod service;
pub mod session;
pub mod tools;
pub mod version;

/// Máy chủ HTTP giả cho test (bật bằng feature `testutil` khi crate khác cần dùng).
#[cfg(any(test, feature = "testutil"))]
pub mod testutil;
