//! Khối giao diện dùng chung cho các form: thẻ, ô chọn đường dẫn, bộ tăng giảm,
//! bảng thông số và khối chạy tác vụ.

mod card;
mod field;
mod param_table;
mod path_picker;
mod run_panel;
mod stepper;

use gpui_kit::{App, ClickEvent, Window};

pub use card::Card;
pub use field::{Tone, field, hint, note};
pub use param_table::ParamTable;
pub use path_picker::{PathPicker, pick_path};
pub use run_panel::RunPanel;

/// Hàm xử lý click dạng hộp, dùng chung cho các widget.
pub type ClickHandler = Box<dyn Fn(&ClickEvent, &mut Window, &mut App) + 'static>;
