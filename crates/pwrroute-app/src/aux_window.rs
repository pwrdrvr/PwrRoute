//! What Help's own windows share: the window options, one window of each
//! kind (a second open brings it forward), and the title strip with its
//! "Help › …" crumb (the family's auxiliary title bar).

use gpui_kit::{
    App, AppContext as _, Context, Div, Entity, ParentElement as _, Render, Styled as _, Window,
    WindowHandle,
};

use crate::chrome::{self, WindowSpec};
use crate::menu_bar::MenuBar;
use crate::theme::{self, text};

/// A window's title, size and least size.
pub struct Frame {
    pub title: &'static str,
    pub size: (f32, f32),
    pub min: (f32, f32),
}

/// Brings `existing` forward if it is still open; `true` when it was.
pub fn activate<V: 'static>(existing: Option<WindowHandle<V>>, cx: &mut App) -> bool {
    let Some(handle) = existing else {
        return false;
    };
    let shown = handle
        .update(cx, |_, window, cx| {
            crate::menu_bar::bring_forward(window, cx)
        })
        .is_ok();
    if shown {
        cx.activate(true);
    }
    shown
}

/// Opens a window on the display the user is on (`placement`), in front.
pub fn open<V: Render + 'static>(
    frame: &Frame,
    cx: &mut App,
    build: impl FnOnce(&mut Window, &mut Context<'_, V>) -> V,
) -> Option<WindowHandle<V>> {
    let options =
        chrome::window_options(WindowSpec::new(frame.title, frame.size).min(frame.min), cx);
    let handle = cx.open_window(options, |window, cx| cx.new(|cx| build(window, cx)));
    match handle {
        Ok(handle) => {
            cx.activate(true);
            Some(handle)
        }
        Err(error) => {
            log::warn!("could not open the {} window: {error}", frame.title);
            None
        }
    }
}

/// The strip: brand › Help › `title`. Whatever follows (buttons) goes in
/// as children, after a spacer.
pub fn strip(title: &'static str, menu_bar: &Entity<MenuBar>, window: &Window, cx: &App) -> Div {
    crate::chrome::strip(menu_bar, window, cx)
        .child(text("\u{203a}", 14.0, 500.0, theme::text_subtle()))
        .child(text("Help", 13.0, 500.0, theme::text_muted()))
        .child(text("\u{203a}", 14.0, 500.0, theme::text_subtle()))
        .child(text(title, 13.0, 500.0, theme::text_secondary()))
        .child(gpui_kit::div().flex_1())
}
