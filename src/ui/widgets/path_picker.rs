//! Ô chọn thư mục / tệp: hiển thị đường dẫn, nút mở hộp thoại của hệ điều hành và
//! hỗ trợ kéo-thả từ Explorer.

use std::path::{Path, PathBuf};
use std::rc::Rc;

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{ActiveTheme, Disableable, Icon, Sizable, h_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::ClickHandler;

type DropHandler = Rc<dyn Fn(&ExternalPaths, &mut Window, &mut App)>;

#[derive(IntoElement)]
pub struct PathPicker {
    id: ElementId,
    icon: Lucide,
    path: Option<PathBuf>,
    placeholder: SharedString,
    browse_label: SharedString,
    clear_tooltip: SharedString,
    tag: Option<SharedString>,
    keep_end: bool,
    dense: bool,
    disabled: bool,
    on_pick: Option<ClickHandler>,
    on_clear: Option<ClickHandler>,
    secondary: Option<(SharedString, ClickHandler)>,
    on_drop: Option<DropHandler>,
}

impl PathPicker {
    pub fn new(id: impl Into<ElementId>, icon: Lucide, path: Option<PathBuf>) -> Self {
        Self {
            id: id.into(),
            icon,
            path,
            placeholder: SharedString::default(),
            browse_label: SharedString::default(),
            clear_tooltip: SharedString::default(),
            tag: None,
            keep_end: false,
            dense: false,
            disabled: false,
            on_pick: None,
            on_clear: None,
            secondary: None,
            on_drop: None,
        }
    }

    pub fn placeholder(mut self, text: impl Into<SharedString>) -> Self {
        self.placeholder = text.into();
        self
    }

    pub fn browse_label(mut self, text: impl Into<SharedString>) -> Self {
        self.browse_label = text.into();
        self
    }

    pub fn clear_tooltip(mut self, text: impl Into<SharedString>) -> Self {
        self.clear_tooltip = text.into();
        self
    }

    /// Nhãn nhỏ cạnh đường dẫn (vd. `TXT`, `Thư mục`).
    pub fn tag(mut self, tag: Option<&'static str>) -> Self {
        self.tag = tag.map(SharedString::from);
        self
    }

    /// Đường dẫn dài hơn ô thì cắt phần ĐẦU thay vì phần cuối (giữ tên file).
    pub fn keep_end(mut self, keep_end: bool) -> Self {
        self.keep_end = keep_end;
        self
    }

    /// Ô hẹp (hai ô chung một hàng): bỏ icon đầu ô, lề sát hơn, rê chuột để xem đủ đường dẫn.
    pub fn dense(mut self) -> Self {
        self.dense = true;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn on_pick(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_pick = Some(Box::new(handler));
        self
    }

    pub fn on_clear(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_clear = Some(Box::new(handler));
        self
    }

    /// Nút chọn thứ hai (vd. "Chọn thư mục" bên cạnh "Chọn file .txt").
    pub fn secondary(
        mut self,
        label: impl Into<SharedString>,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.secondary = Some((label.into(), Box::new(handler)));
        self
    }

    /// Cho phép kéo-thả file / thư mục từ Explorer vào ô này.
    pub fn on_drop(
        mut self,
        handler: impl Fn(&ExternalPaths, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_drop = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for PathPicker {
    fn render(mut self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let primary = theme.primary;
        let disabled = self.disabled;
        let on_pick = self.on_pick.take();
        let on_clear = self.on_clear.take();
        let secondary = self.secondary.take();
        let on_drop = self.on_drop.take().filter(|_| !disabled);
        let can_clear = self.path.is_some() && !disabled;

        let text = match &self.path {
            Some(path) => div().child(path.display().to_string()),
            None => div()
                .text_color(theme.muted_foreground)
                .child(self.placeholder.clone()),
        };

        let dense = self.dense;
        let full_path: Option<SharedString> = self
            .path
            .as_ref()
            .filter(|_| dense)
            .map(|path| path.display().to_string().into());

        let field = h_flex()
            .id((self.id.clone(), "field"))
            .flex_1()
            .min_w_0()
            .h(px(34.))
            .items_center()
            .map(|this| {
                if dense {
                    this.gap_1().px_2()
                } else {
                    this.gap_2().px_3()
                }
            })
            .rounded(theme.radius)
            .border_1()
            .border_color(theme.input)
            .bg(theme.background)
            .when(!dense, |this| {
                this.child(
                    Icon::new(self.icon)
                        .small()
                        .text_color(theme.muted_foreground),
                )
            })
            .when_some(full_path, |this, path| {
                this.tooltip(move |window, cx| path_tooltip(path.clone(), window, cx))
            })
            .child(
                text.flex_1()
                    .min_w_0()
                    .truncate()
                    .when(self.keep_end && self.path.is_some(), |this| {
                        this.text_ellipsis_start()
                    })
                    .text_sm(),
            )
            .children(self.tag.clone().filter(|_| self.path.is_some()).map(|tag| {
                div()
                    .flex_none()
                    .px_2()
                    .py_0p5()
                    .rounded_full()
                    .bg(theme.muted)
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .child(tag)
            }))
            .when(can_clear, |this| {
                this.child(
                    Button::new((self.id.clone(), "clear"))
                        .ghost()
                        .xsmall()
                        .icon(Lucide::X)
                        .tooltip(self.clear_tooltip.clone())
                        .on_click(move |event, window, cx| {
                            if let Some(handler) = &on_clear {
                                handler(event, window, cx);
                            }
                        }),
                )
            })
            // Kéo-thả: viền đổi màu khi đang kéo file ngang qua ô.
            .when_some(on_drop, |this, handler| {
                this.on_drop::<ExternalPaths>(move |paths, window, cx| handler(paths, window, cx))
                    .drag_over::<ExternalPaths>(move |style, _, _, _| {
                        style.border_color(primary).bg(primary.opacity(0.08))
                    })
            });

        h_flex()
            .w_full()
            .gap_2()
            .items_center()
            .child(field)
            .child(
                Button::new((self.id.clone(), "pick"))
                    .outline()
                    .icon(Lucide::FolderOpen)
                    .label(self.browse_label.clone())
                    .disabled(disabled)
                    .on_click(move |event, window, cx| {
                        if let Some(handler) = &on_pick {
                            handler(event, window, cx);
                        }
                    }),
            )
            .children(secondary.map(|(label, handler)| {
                Button::new((self.id.clone(), "pick2"))
                    .outline()
                    .icon(Lucide::File)
                    .label(label)
                    .disabled(disabled)
                    .on_click(move |event, window, cx| handler(event, window, cx))
            }))
    }
}

/// Tooltip xem đủ đường dẫn, giới hạn bề rộng để không tràn cửa sổ.
fn path_tooltip(path: SharedString, window: &mut Window, cx: &mut App) -> AnyView {
    Tooltip::element(move |_, _| div().max_w(px(360.)).child(path.clone())).build(window, cx)
}

/// Mở hộp thoại chọn thư mục (`directories = true`) hoặc tệp của hệ điều hành,
/// rồi gọi `on_picked` với đường dẫn đã chọn. Huỷ hộp thoại thì không làm gì.
pub fn pick_path<V: 'static>(
    directories: bool,
    prompt: &str,
    cx: &mut Context<V>,
    on_picked: impl FnOnce(&mut V, PathBuf, &mut Context<V>) + 'static,
) {
    let receiver = cx.prompt_for_paths(PathPromptOptions {
        files: !directories,
        directories,
        multiple: false,
        prompt: Some(prompt.to_owned().into()),
    });
    await_path(
        receiver,
        |paths: Vec<PathBuf>| paths.into_iter().next(),
        cx,
        on_picked,
    );
}

/// Mở hộp thoại "Lưu thành…" của hệ điều hành; `directory` là thư mục mở sẵn.
pub fn pick_new_path<V: 'static>(
    directory: &Path,
    suggested_name: &str,
    cx: &mut Context<V>,
    on_picked: impl FnOnce(&mut V, PathBuf, &mut Context<V>) + 'static,
) {
    let receiver = cx.prompt_for_new_path(directory, Some(suggested_name));
    await_path(receiver, Some, cx, on_picked);
}

/// Chờ hộp thoại của hệ điều hành trả về rồi gọi `on_picked` trên luồng giao diện.
/// `to_path` đổi kết quả thô (một hoặc nhiều đường dẫn) thành đúng một đường dẫn.
fn await_path<V, R, P, E1, E2>(
    receiver: R,
    to_path: impl FnOnce(P) -> Option<PathBuf> + 'static,
    cx: &mut Context<V>,
    on_picked: impl FnOnce(&mut V, PathBuf, &mut Context<V>) + 'static,
) where
    V: 'static,
    R: std::future::Future<Output = Result<Result<Option<P>, E1>, E2>> + 'static,
{
    cx.spawn(async move |this, cx| {
        let picked = receiver
            .await
            .ok()
            .and_then(Result::ok)
            .flatten()
            .and_then(to_path);
        if let Some(path) = picked {
            this.update(cx, |this, cx| on_picked(this, path, cx)).ok();
        }
    })
    .detach();
}

/// Các thư mục được thả vào: thư mục giữ nguyên, file được đổi thành thư mục chứa nó; bỏ trùng.
pub fn dropped_dirs(dropped: &ExternalPaths) -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = Vec::new();
    for path in dropped.paths() {
        let dir = if path.is_dir() {
            Some(path.clone())
        } else {
            path.parent().map(Path::to_path_buf)
        };
        if let Some(dir) = dir
            && !dirs.contains(&dir)
        {
            dirs.push(dir);
        }
    }
    dirs
}
