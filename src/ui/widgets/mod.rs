//! Khối giao diện dùng chung cho các form: thẻ, ô chọn đường dẫn (có kéo-thả), bộ chọn đuôi file,
//! bộ tăng giảm, bảng thông số, khung danh sách và khối chạy tác vụ.

mod card;
mod extension_picker;
mod failure_list;
mod field;
mod list_box;
mod param_table;
mod path_picker;
mod run_panel;
mod stepper;

use gpui_kit::{App, ClickEvent, Window};

pub use card::Card;
pub use extension_picker::ExtensionPicker;
pub use failure_list::failure_list;
pub use field::{Tone, hint, inline_field, note};
pub use list_box::{empty_state, list_frame, list_header, list_row};
pub use param_table::ParamTable;
pub use path_picker::{PathPicker, dropped_dirs, pick_new_path, pick_path};
pub use run_panel::{ActionStyle, RunAction, RunPanel};

/// Hàm xử lý click dạng hộp, dùng chung cho các widget.
pub type ClickHandler = Box<dyn Fn(&ClickEvent, &mut Window, &mut App) + 'static>;
