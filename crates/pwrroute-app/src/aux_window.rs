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

/// Keeps GPUI's async window-open request alive and delivers its result on the
/// foreground thread.
pub fn when_opened<V: Render + 'static>(
    cx: &mut App,
    pending: gpui_kit::Task<anyhow::Result<WindowHandle<V>>>,
    complete: impl FnOnce(anyhow::Result<WindowHandle<V>>, &mut App) + 'static,
) {
    cx.spawn(async move |cx| {
        let result = pending.await;
        cx.update(|cx| complete(result, cx));
    })
    .detach();
}

/// Drives a foreground task to completion in a GPUI test context.
#[cfg(test)]
pub fn block<T: 'static>(cx: &mut gpui_kit::TestAppContext, task: gpui_kit::Task<T>) -> T {
    let slot = std::rc::Rc::new(std::cell::RefCell::new(None));
    let out = slot.clone();
    cx.spawn(async move |_| {
        *out.borrow_mut() = Some(task.await);
    })
    .detach();
    cx.run_until_parked();
    slot.borrow_mut()
        .take()
        .expect("foreground task did not complete before parking")
}

/// Opens a window on the display the user is on (`placement`), in front.
pub fn open<V: Render + 'static>(
    frame: &Frame,
    cx: &mut App,
    build: impl FnOnce(&mut Window, &mut Context<'_, V>) -> V + 'static,
) -> gpui_kit::Task<Option<WindowHandle<V>>> {
    let title = frame.title;
    let options =
        chrome::window_options(WindowSpec::new(frame.title, frame.size).min(frame.min), cx);
    let pending = cx.open_window(options, |window, cx| cx.new(|cx| build(window, cx)));
    cx.spawn(async move |cx| match pending.await {
        Ok(handle) => {
            let alive = cx.update(|cx| {
                if handle.update(cx, |_, _, _| {}).is_ok() {
                    cx.activate(true);
                    true
                } else {
                    false
                }
            });
            alive.then_some(handle)
        }
        Err(error) => {
            log::warn!("could not open the {title} window: {error}");
            None
        }
    })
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
