//! File không xử lý được (Preset, C1 → XMP Mix): tên và lý do, kèm nút phụ ở hàng tiêu đề nếu cần.

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::{ActiveTheme, Icon, Sizable};
use gpui_kit::*;

use crate::domain::FileFailure;
use crate::i18n::Strings;

use super::{Card, list_frame, list_row};

/// Số dòng tối đa được vẽ; hàng trăm lỗi giống nhau thì xem vài chục dòng đầu là đủ.
const MAX_ROWS: usize = 200;
const LIST_HEIGHT: Pixels = px(150.);

/// `None` nếu không có lỗi nào.
pub fn failure_list(
    t: &'static Strings,
    failures: &[FileFailure],
    action: Option<AnyElement>,
    cx: &App,
) -> Option<AnyElement> {
    if failures.is_empty() && action.is_none() {
        return None;
    }
    let theme = cx.theme();
    let rows = failures
        .iter()
        .take(MAX_ROWS)
        .map(|failure| {
            list_row(cx)
                .child(Icon::new(Lucide::CircleX).small().text_color(theme.danger))
                .child(
                    div()
                        .flex_none()
                        .max_w(px(240.))
                        .truncate()
                        .text_sm()
                        .child(failure.name.clone()),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_sm()
                        .text_color(theme.muted_foreground)
                        .child(failure.reason.clone()),
                )
                .into_any_element()
        })
        .collect();
    let card = Card::new(t.conv_failed_title)
        .icon(Lucide::TriangleAlert)
        .child(list_frame("failure-list", LIST_HEIGHT, None, rows, cx));
    Some(match action {
        Some(action) => card.aside(action).into_any_element(),
        None => card.into_any_element(),
    })
}
