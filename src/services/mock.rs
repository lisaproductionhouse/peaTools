//! Backend giả lập: dữ liệu cố định + vài thay đổi mỗi lần "Làm mới"
//! để thấy badge chi phí và thông báo cập nhật động.

use std::sync::atomic::{AtomicU32, Ordering};
use std::thread;
use std::time::{Duration, SystemTime};

use super::{Backend, BackendError, Snapshot};
use crate::domain::{
    Account, Cost, LocalizedText, Notice, NoticeLevel, Pricing, Screen, Wallet, XuExpiry,
};

pub struct MockBackend {
    revision: AtomicU32,
}

impl MockBackend {
    pub fn new() -> Self {
        Self {
            revision: AtomicU32::new(0),
        }
    }
}

impl Backend for MockBackend {
    fn fetch_snapshot(&self) -> Result<Snapshot, BackendError> {
        let revision = self.revision.fetch_add(1, Ordering::Relaxed);
        if revision > 0 {
            // Mô phỏng độ trễ mạng (đang chạy trên luồng nền nên không đơ giao diện).
            thread::sleep(Duration::from_millis(700));
        }
        Ok(Snapshot {
            account: account(),
            pricing: pricing(revision),
            notices: notices(revision),
        })
    }
}

fn account() -> Account {
    Account {
        email: "emailexample@gmail.com".to_owned(),
        wallet: Wallet {
            gold: 1_250,
            xu: 48_600,
        },
        xu_expiry: XuExpiry::Never,
    }
}

/// Lần chẵn: giá thường. Lần lẻ: giá khuyến mãi — để thấy badge đổi theo state.
fn pricing(revision: u32) -> Pricing {
    let promo = revision % 2 == 1;
    let pick = |normal: Cost, promotional: Cost| if promo { promotional } else { normal };

    Pricing::new()
        .with(Screen::NleConvert, pick(Cost::PerUse(5), Cost::PerUse(3)))
        .with(Screen::Preset, pick(Cost::Free, Cost::PerUse(1)))
        .with(Screen::C1XmpMix, pick(Cost::PerUse(3), Cost::Free))
        .with(Screen::List, Cost::Free)
        .with(Screen::Files, Cost::Free)
        .with(Screen::Cleanup, pick(Cost::PerUse(2), Cost::Free))
        .with(Screen::Storage, Cost::Free)
        .with(Screen::Settings, Cost::Free)
}

fn minutes_ago(minutes: u64) -> SystemTime {
    SystemTime::now()
        .checked_sub(Duration::from_secs(minutes * 60))
        .unwrap_or(SystemTime::UNIX_EPOCH)
}

fn notices(revision: u32) -> Vec<Notice> {
    let mut list = vec![
        Notice {
            id: 1,
            level: NoticeLevel::Info,
            title: LocalizedText::new(
                "Chào mừng đến với PeaTools",
                "Welcome to PeaTools",
                "欢迎使用 PeaTools",
            ),
            body: LocalizedText::new(
                "Bản v0.0.1 đang chạy với dữ liệu giả lập.",
                "v0.0.1 is running on mock data.",
                "v0.0.1 目前使用模拟数据运行。",
            ),
            published_at: minutes_ago(3),
        },
        Notice {
            id: 2,
            level: NoticeLevel::Warning,
            title: LocalizedText::new(
                "Bảo trì máy chủ lúc 02:00–03:00",
                "Server maintenance 02:00–03:00",
                "服务器维护：02:00–03:00",
            ),
            body: LocalizedText::new(
                "Một số chức năng có thể tạm thời gián đoạn.",
                "Some tools may be briefly unavailable.",
                "部分功能可能会暂时中断。",
            ),
            published_at: minutes_ago(125),
        },
        Notice {
            id: 3,
            level: NoticeLevel::Success,
            title: LocalizedText::new(
                "Bảng giá được cập nhật theo thời gian thực",
                "Pricing now updates in real time",
                "价格现已实时更新",
            ),
            body: LocalizedText::new(
                "Chi phí hiển thị trên từng màn hình lấy trực tiếp từ máy chủ.",
                "The cost shown on each screen comes straight from the server.",
                "各界面显示的费用直接来自服务器。",
            ),
            published_at: minutes_ago(26 * 60),
        },
    ];

    if revision > 0 {
        list.push(Notice {
            id: 100 + u64::from(revision),
            level: NoticeLevel::Success,
            title: LocalizedText::new(
                format!("Đã đồng bộ bảng giá (lần {revision})"),
                format!("Pricing synced (sync #{revision})"),
                format!("价格已同步（第 {revision} 次）"),
            ),
            body: LocalizedText::new(
                "Chi phí của một số chức năng vừa thay đổi.",
                "The cost of some tools just changed.",
                "部分功能的费用刚刚发生了变化。",
            ),
            published_at: SystemTime::now(),
        });
    }
    list
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_snapshot_matches_the_spec() {
        let snapshot = MockBackend::new().fetch_snapshot().unwrap();
        assert_eq!(snapshot.account.email, "emailexample@gmail.com");
        assert_eq!(
            snapshot.pricing.cost_of(Screen::NleConvert),
            Cost::PerUse(5)
        );
        assert_eq!(snapshot.pricing.cost_of(Screen::Preset), Cost::Free);
        assert_eq!(snapshot.notices.len(), 3);
    }

    #[test]
    fn refresh_changes_pricing_and_adds_a_notice() {
        let backend = MockBackend::new();
        let first = backend.fetch_snapshot().unwrap();
        let second = backend.fetch_snapshot().unwrap();
        assert_ne!(first.pricing, second.pricing);
        assert_eq!(second.notices.len(), 4);
    }
}
