//! Khối giao diện dùng chung cho các form: thẻ, ô chọn đường dẫn (có kéo-thả), bộ chọn đuôi file,
//! bộ tăng giảm, bảng thông số, khung danh sách và khối chạy tác vụ.

mod card;
mod extension_picker;
mod field;
mod list_box;
mod log_table;
mod param_table;
mod path_picker;
mod run_panel;
mod stepper;

use gpui_kit::{App, ClickEvent, Window};

pub use card::Card;
pub use extension_picker::ExtensionPicker;
pub use field::{Tone, hint, inline_field, note};
pub use list_box::{empty_state, list_frame, list_header, list_row};
pub use param_table::{PARAM_CELL_HEIGHT, ParamTable, param_cell};
pub use path_picker::{PathPicker, dropped_dirs, pick_new_path, pick_path};
pub use run_panel::{ActionStyle, RunAction, RunPanel, primary_button};

/// Hàm xử lý click dạng hộp, dùng chung cho các widget.
pub type ClickHandler = Box<dyn Fn(&ClickEvent, &mut Window, &mut App) + 'static>;

pub use log_table::log_table;
