//! Bảng nhật ký từng file (Files, Preset, C1 → XMP): chỉ hiện sau khi chạy, dài thì cuộn bên trong.

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::{ActiveTheme, Icon, Sizable, h_flex};
use gpui_kit::*;

use crate::domain::{LogEntry, LogStatus};
use crate::i18n::{Strings, fill, format_size};

use super::{list_frame, list_header, list_row};

const MAX_LOG_ROWS: usize = 300;

pub fn log_table(
    id: &'static str,
    // Chiều cao phần dòng, chọn theo chỗ còn lại của từng màn để trang không phải cuộn.
    height: Pixels,
    entries: &[LogEntry],
    t: &'static Strings,
    cx: &App,
) -> AnyElement {
    let theme = cx.theme();

    let mut rows: Vec<AnyElement> = entries
        .iter()
        .take(MAX_LOG_ROWS)
        .map(|entry| log_row(entry, t, cx))
        .collect();
    let hidden = entries.len().saturating_sub(MAX_LOG_ROWS);
    if hidden > 0 {
        rows.push(
            list_row(cx)
                .py_1p5()
                .text_xs()
                .text_color(theme.muted_foreground)
                .child(fill(t.rows_more, &[("n", hidden.to_string())]))
                .into_any_element(),
        );
    }

    let header = list_header(cx)
        .py_1p5()
        .child(div().w(px(170.)).flex_none().child(t.files_log_status))
        .child(div().w(px(180.)).flex_none().child(t.files_log_name))
        .child(div().flex_1().min_w_0().child(t.files_log_detail))
        .child(
            div()
                .w(px(80.))
                .flex_none()
                .text_right()
                .child(t.files_log_size),
        )
        .into_any_element();
    list_frame(id, height, Some(header), rows, cx).into_any_element()
}

/// Một dòng nhật ký: trạng thái (icon + chữ) · tên file · chi tiết · dung lượng.
fn log_row(entry: &LogEntry, t: &'static Strings, cx: &App) -> AnyElement {
    let theme = cx.theme();
    let (icon, color, label) = match entry.status {
        LogStatus::Copied => (Lucide::Copy, theme.success, t.log_copied),
        LogStatus::Moved => (Lucide::MoveRight, theme.info, t.log_moved),
        LogStatus::Overwritten => (Lucide::Replace, theme.warning, t.log_overwritten),
        LogStatus::Renamed => (Lucide::Pencil, theme.info, t.log_renamed),
        LogStatus::Skipped => (Lucide::SkipForward, theme.muted_foreground, t.log_skipped),
        LogStatus::Failed => (Lucide::CircleX, theme.danger, t.log_failed),
        LogStatus::Missing => (Lucide::SearchX, theme.warning, t.log_missing),
        LogStatus::Converted => (Lucide::CircleCheck, theme.success, t.log_converted),
        LogStatus::DefaultTc => (Lucide::TriangleAlert, theme.warning, t.log_default_tc),
        LogStatus::Unchanged => (Lucide::Equal, theme.muted_foreground, t.log_unchanged),
        LogStatus::NotRun => (Lucide::CircleMinus, theme.warning, t.log_not_run),
    };
    let detail_color = if entry.status == LogStatus::Failed {
        theme.danger
    } else {
        theme.muted_foreground
    };

    list_row(cx)
        .py_1p5()
        .text_sm()
        .child(
            h_flex()
                .w(px(170.))
                .flex_none()
                .gap_2()
                .items_center()
                .text_color(color)
                .child(Icon::new(icon).small())
                .child(div().truncate().child(label)),
        )
        .child(
            div()
                .w(px(180.))
                .flex_none()
                .truncate()
                .font_family(theme.mono_font_family.clone())
                .child(entry.name.clone()),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_xs()
                .text_color(detail_color)
                .child(entry.detail.clone()),
        )
        .child(
            div()
                .w(px(80.))
                .flex_none()
                .text_right()
                .text_xs()
                .text_color(theme.muted_foreground)
                .child(if entry.status == LogStatus::Missing {
                    "—".to_owned()
                } else {
                    format_size(entry.size)
                }),
        )
        .into_any_element()
}
