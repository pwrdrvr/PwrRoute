//! The Settings window: its own window, one at a time, as in PwrSnap and
//! PwrGit. A 208px nav on the left, and panes of cards at most 760px wide.
//!
//! The window draws a [`SettingsModel`] from [`SettingsHost`] and reports
//! what the reader asks for as [`SettingsRequest`]s to its handler. The
//! shipped app installs `settings_live`, which builds every pane from its
//! producer (`*_host` here) and routes each request to the one that
//! answers it; without a host the window draws [`fixtures`] and the
//! handler only logs. A producer that answers later goes through
//! [`update`].

mod about;
mod browsers;
pub mod browsers_host;
mod configuration;
pub mod configuration_host;
mod controls;
mod diagnostics;
mod experimental;
pub mod fixtures;
pub mod general;
mod local_agents;
pub mod model;
pub mod nav;
pub mod privacy;
pub mod privacy_host;
mod short_links;
mod style;
mod sync;
pub mod sync_host;
pub mod system_host;
#[cfg(test)]
mod tests;
mod updates;
pub mod updates_host;

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use crate::theme::px;
use gpui_kit::base::{Button, TestSupportExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, AppContext as _, BorrowAppContext as _, ClipboardItem, Context, Div,
    ElementId, Entity, FocusHandle, Global, InteractiveElement as _, IntoElement, KeyBinding,
    ParentElement as _, Render, ScrollAnchor, ScrollHandle, SharedString,
    StatefulInteractiveElement as _, Styled as _, Window, WindowHandle, div, point,
};

use self::controls::{Heading, Kind, button, card, separated};
use self::model::{SettingsModel, SettingsRequest};
use crate::menu_bar::MenuBar;
use crate::theme::{self, text};

pub use settings_actions::OpenSettings;

#[allow(
    clippy::derive_partial_eq_without_eq,
    reason = "GPUI's actions! macro writes the derives, not us"
)]
mod settings_actions {
    use gpui_kit::actions;

    actions!(
        pwrroute,
        [
            /// Open the Settings window, or bring it forward.
            OpenSettings,
        ]
    );
}

/// Cards and pane heads stop growing here.
pub const CARD_MAX_WIDTH: f32 = 760.0;

/// `.snav`: wide enough for a cloud folder's child row (Settings
/// Sections 1a).
const NAV_WIDTH: f32 = 232.0;

/// The design's 1060px canvas; tall enough for a pane's first cards.
const WINDOW_SIZE: (f32, f32) = (1060.0, 760.0);

/// PwrGit's Settings minimum.
const MIN_SIZE: (f32, f32) = (760.0, 520.0);

/// The element id of the window's root, for tests and the inspector.
pub const ROOT_ID: &str = "settings-root";

/// The pane's scroller.
pub const SCROLL_ID: &str = "settings-scroll";

/// The shortcut that opens Settings: ⌘, on macOS, Ctrl+, elsewhere.
pub const SHORTCUT: &str = if cfg!(target_os = "macos") {
    "cmd-,"
} else {
    "ctrl-,"
};

/// The nav's sections, in the design's order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Pane {
    About,
    General,
    Browsers,
    Configuration,
    ShortLinks,
    Sync,
    Privacy,
    LocalAgents,
    Updates,
    Experimental,
    Diagnostics,
}

impl Pane {
    pub const ALL: [Self; 11] = [
        Self::About,
        Self::General,
        Self::Browsers,
        Self::Configuration,
        Self::ShortLinks,
        Self::Sync,
        Self::Privacy,
        Self::LocalAgents,
        Self::Updates,
        Self::Experimental,
        Self::Diagnostics,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::General => "General",
            Self::Browsers => "Browsers",
            Self::Configuration => "Config Files",
            Self::ShortLinks => "Short Links",
            Self::Sync => "Cloud Sync",
            Self::Privacy => "Privacy",
            Self::LocalAgents => "Local agents",
            Self::Updates => "Updates",
            Self::Experimental => "Experimental",
            Self::Diagnostics => "Diagnostics",
            Self::About => "About",
        }
    }

    /// The group label drawn above this pane, when it starts a group
    /// (Settings Sections 1a).
    pub fn group(self) -> Option<&'static str> {
        match self {
            Self::Browsers => Some("Routing"),
            Self::Sync => Some("Across machines"),
            Self::Privacy => Some("Data and agents"),
            Self::Updates => Some("App"),
            _ => None,
        }
    }

    /// The nav item's element id.
    pub fn nav_id(self) -> &'static str {
        match self {
            Self::General => "settings-nav-general",
            Self::Browsers => "settings-nav-browsers",
            Self::Configuration => "settings-nav-configuration",
            Self::ShortLinks => "settings-nav-short-links",
            Self::Sync => "settings-nav-sync",
            Self::Privacy => "settings-nav-privacy",
            Self::LocalAgents => "settings-nav-local-agents",
            Self::Updates => "settings-nav-updates",
            Self::Experimental => "settings-nav-experimental",
            Self::Diagnostics => "settings-nav-diagnostics",
            Self::About => "settings-nav-about",
        }
    }

    /// The pane body's element id.
    pub fn pane_id(self) -> &'static str {
        match self {
            Self::General => "settings-pane-general",
            Self::Browsers => "settings-pane-browsers",
            Self::Configuration => "settings-pane-configuration",
            Self::ShortLinks => "settings-pane-short-links",
            Self::Sync => "settings-pane-sync",
            Self::Privacy => "settings-pane-privacy",
            Self::LocalAgents => "settings-pane-local-agents",
            Self::Updates => "settings-pane-updates",
            Self::Experimental => "settings-pane-experimental",
            Self::Diagnostics => "settings-pane-diagnostics",
            Self::About => "settings-pane-about",
        }
    }
}

/// Receives what the reader asks for. Runs after the window's own update,
/// so it may update the window's entity.
pub type RequestHandler = Rc<dyn Fn(&SettingsRequest, &mut Window, &mut App)>;

/// Fills the model as the window opens. The producers may also hook the
/// window here (a refresh when it comes to the front).
pub type ModelSource = Rc<dyn Fn(&mut Window, &mut App) -> SettingsModel>;

/// What the Settings window is opened with: its model, and the handler for
/// its requests. The app sets this once its producers exist; until then the
/// window draws [`fixtures`], requests are logged and nothing else happens.
pub struct SettingsHost {
    pub model: ModelSource,
    pub on_request: RequestHandler,
}

impl Global for SettingsHost {}

impl Default for SettingsHost {
    fn default() -> Self {
        Self {
            model: Rc::new(|_, _| fixtures::model()),
            on_request: Rc::new(|request, _, _| {
                // Never act on the OS from here: registration in particular
                // is the explicit action the router's owner wires up.
                log::warn!("settings: {request:?} is not wired up yet");
            }),
        }
    }
}

#[derive(Default)]
enum WindowState {
    #[default]
    Closed,
    Opening(Option<Pane>),
    Open(WindowHandle<SettingsWindow>, gpui_kit::EntityId),
}

/// The open Settings window, if any.
#[derive(Default)]
struct OpenWindow(WindowState);

impl OpenWindow {
    fn handle(&self) -> Option<WindowHandle<SettingsWindow>> {
        match self.0 {
            WindowState::Open(handle, _) => Some(handle),
            WindowState::Closed | WindowState::Opening(_) => None,
        }
    }
}

impl Global for OpenWindow {}

/// Register the Settings action, its shortcut and gpui-kit's control
/// bindings (the select's arrow keys, Escape).
pub fn install(cx: &mut App) {
    gpui_kit::base::init(cx);
    // Deferred: from inside Settings, the window is still held by the
    // dispatch, so bringing it forward would fail and open a second one.
    cx.on_action(|_: &OpenSettings, cx| cx.defer(|cx| open(cx, None)));
    cx.bind_keys([KeyBinding::new(SHORTCUT, OpenSettings, None)]);
}

/// Open Settings, or bring the open window forward; `pane` picks a page.
pub fn open(cx: &mut App, pane: Option<Pane>) {
    if matches!(
        cx.try_global::<OpenWindow>().map(|open| &open.0),
        Some(WindowState::Opening(_))
    ) {
        if let WindowState::Opening(ref mut pending_pane) = cx.global_mut::<OpenWindow>().0
            && pane.is_some()
        {
            *pending_pane = pane;
        }
        return;
    }
    if let Some(handle) = cx.try_global::<OpenWindow>().and_then(OpenWindow::handle) {
        let shown = handle.update(cx, |view, window, cx| {
            if let Some(pane) = pane {
                view.show(pane, cx);
            }
            crate::menu_bar::bring_forward(window, cx);
        });
        if shown.is_ok() {
            cx.activate(true);
            return;
        }
    }
    cx.set_global(OpenWindow(WindowState::Opening(pane)));
    let (model, on_request) = cx.try_global::<SettingsHost>().map_or_else(
        || {
            let host = SettingsHost::default();
            (host.model, host.on_request)
        },
        |host| (host.model.clone(), host.on_request.clone()),
    );
    let options = crate::chrome::window_options(
        crate::chrome::WindowSpec::new("PwrRoute Settings", WINDOW_SIZE).min(MIN_SIZE),
        cx,
    );
    let pending = cx.open_window(options, move |window, cx| {
        let model = model(window, cx);
        cx.new(|cx| {
            let mut view = SettingsWindow::new(model, on_request, cx);
            // Defer lazy `LoadPane` until `when_opened` publishes
            // `WindowState::Open(handle)` so `load_future` never drops the
            // initial pane's load during `open_window_sync`'s first draw.
            view.ready = false;
            if let Some(pane) = pane {
                view.pane = pane;
            }
            view
        })
    });
    crate::aux_window::when_opened(cx, pending, move |result, cx| match result {
        Ok(handle) => {
            let requested_pane = cx.try_global::<OpenWindow>().and_then(|open| match open.0 {
                WindowState::Opening(requested) => requested,
                WindowState::Closed | WindowState::Open(_, _) => None,
            });
            let Ok(entity) = handle.entity(cx) else {
                if matches!(
                    cx.try_global::<OpenWindow>().map(|open| &open.0),
                    Some(WindowState::Opening(_))
                ) {
                    cx.set_global(OpenWindow(WindowState::Closed));
                }
                return;
            };
            cx.set_global(OpenWindow(WindowState::Open(handle, entity.entity_id())));
            let opened = handle.update(cx, |view, window, cx| {
                view.ready = true;
                if let Some(pane) = requested_pane
                    && view.pane != pane
                {
                    view.show(pane, cx);
                }
                let pane = view.pane;
                if view.model.pending.contains(&pane) && view.requested.insert(pane) {
                    view.request(SettingsRequest::LoadPane(pane), window, cx);
                }
                let focus = view.focus.clone();
                window.focus(&focus, cx);
            });
            if opened.is_ok() {
                cx.activate(true);
            } else if cx.try_global::<OpenWindow>().and_then(OpenWindow::handle) == Some(handle) {
                cx.set_global(OpenWindow(WindowState::Closed));
            }
        }
        Err(error) => {
            if matches!(
                cx.try_global::<OpenWindow>().map(|open| &open.0),
                Some(WindowState::Opening(_))
            ) {
                cx.set_global(OpenWindow(WindowState::Closed));
            }
            log::warn!("could not open Settings: {error}");
        }
    });
}

/// Whether a Settings window is open: a producer that reads files to
/// report back asks first, so a closed window costs nothing.
pub fn is_open(cx: &App) -> bool {
    cx.windows()
        .into_iter()
        .any(|window| window.downcast::<SettingsWindow>().is_some())
}

/// Changes the open window's model, if there is one: how a producer reports
/// back (the OS's answer on the default browser, say). Nothing happens when
/// Settings is closed; the next open reads the producer afresh.
pub fn update(cx: &mut App, edit: impl FnOnce(&mut SettingsModel)) {
    update_if(cx, |model| {
        edit(model);
        Some(())
    });
}

/// [`update`], redrawing only when `edit` says it changed something:
/// for a producer that reports on a poll.
pub fn update_if(cx: &mut App, edit: impl FnOnce(&mut SettingsModel) -> Option<()>) {
    let open = cx.try_global::<OpenWindow>().and_then(OpenWindow::handle);
    if let Some(handle) = open {
        let _ = handle.update(cx, |view, _, cx| {
            if edit(&mut view.model).is_some() {
                cx.notify();
            }
        });
    }
}

/// Invalidates only a pane that has been requested in this window. Unvisited
/// panes stay lazy. A running producer is allowed to finish, then reruns once.
pub fn reload(cx: &mut App, pane: Pane) {
    cx.defer(move |cx| reload_now(cx, pane));
}

fn reload_now(cx: &mut App, pane: Pane) {
    let open = cx.try_global::<OpenWindow>().and_then(OpenWindow::handle);
    if let Some(handle) = open {
        let _ = handle.update(cx, |view, _, cx| {
            if let Some(load) = view.loads.get_mut(&pane) {
                load.invalidate();
                if view.model.problems.remove(&pane).is_some() {
                    view.model.pending.insert(pane);
                    cx.notify();
                }
            } else if view.requested.remove(&pane) || view.pane == pane {
                view.model.pending.insert(pane);
                view.model.problems.remove(&pane);
                cx.notify();
            }
        });
    }
}

pub fn problem(cx: &mut App, pane: Pane, problem: String) {
    cx.defer(move |cx| {
        let open = cx.try_global::<OpenWindow>().and_then(OpenWindow::handle);
        if let Some(handle) = open {
            let _ = handle.update(cx, |view, _, cx| {
                if let Some(load) = view.loads.get_mut(&pane) {
                    load.invalidate();
                }
                view.model.pending.remove(&pane);
                view.model.problems.insert(pane, problem.into());
                cx.notify();
            });
        }
    });
}

/// Runs a pure producer offthread, tied to this exact window. Refreshes while
/// it runs coalesce into one replacement; its stale result is never installed.
pub fn load<T: Send + 'static>(
    cx: &mut App,
    pane: Pane,
    produce: impl FnOnce() -> T + Send + 'static,
    apply: impl FnOnce(&mut SettingsModel, T) + 'static,
) {
    load_with(cx, pane, produce, move |model, value, _| {
        apply(model, value)
    });
}

pub fn load_with<T: Send + 'static>(
    cx: &mut App,
    pane: Pane,
    produce: impl FnOnce() -> T + Send + 'static,
    apply: impl FnOnce(&mut SettingsModel, T, &mut App) + 'static,
) {
    load_future(
        cx,
        pane,
        async move {
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(produce))
                .map_err(|_| "Could not load this pane. Try again.".to_owned())
        },
        apply,
    );
}

#[cfg(test)]
fn load_async<T: Send + 'static>(
    cx: &mut App,
    pane: Pane,
    produce: impl std::future::Future<Output = Result<T, String>> + Send + 'static,
    apply: impl FnOnce(&mut SettingsModel, T) + 'static,
) {
    load_future(cx, pane, produce, move |model, value, _| {
        apply(model, value)
    });
}

type QueuedLoad = Box<dyn FnOnce(&mut App)>;

enum PaneLoad {
    Running(bool),
    Queued(bool),
}

impl PaneLoad {
    fn invalidate(&mut self) {
        match self {
            Self::Running(dirty) | Self::Queued(dirty) => *dirty = true,
        }
    }
}

#[derive(Default)]
struct LoadJobs(HashMap<Pane, Option<QueuedLoad>>);
impl Global for LoadJobs {}

fn load_future<T: Send + 'static>(
    cx: &mut App,
    pane: Pane,
    produce: impl std::future::Future<Output = Result<T, String>> + Send + 'static,
    apply: impl FnOnce(&mut SettingsModel, T, &mut App) + 'static,
) {
    let Some(handle) = cx.try_global::<OpenWindow>().and_then(OpenWindow::handle) else {
        return;
    };
    let Ok(start) = handle.update(cx, |view, _, _| match view.loads.get_mut(&pane) {
        Some(PaneLoad::Running(dirty)) => {
            *dirty = true;
            false
        }
        Some(PaneLoad::Queued(dirty)) => {
            *dirty = false;
            true
        }
        None => {
            view.loads.insert(pane, PaneLoad::Running(false));
            true
        }
    }) else {
        return;
    };
    if !start {
        return;
    }
    if !cx.has_global::<LoadJobs>() {
        cx.set_global(LoadJobs::default());
    }
    if cx.global::<LoadJobs>().0.contains_key(&pane) {
        let _ = handle.update(cx, |view, _, _| {
            view.loads.insert(pane, PaneLoad::Queued(false));
        });
        cx.update_global(|jobs: &mut LoadJobs, _| {
            jobs.0.insert(
                pane,
                Some(Box::new(move |cx| {
                    if cx.try_global::<OpenWindow>().and_then(OpenWindow::handle) == Some(handle) {
                        let ready = handle
                            .update(cx, |view, _, cx| {
                                if matches!(view.loads.remove(&pane), Some(PaneLoad::Queued(false)))
                                {
                                    true
                                } else {
                                    view.requested.remove(&pane);
                                    if !view.model.problems.contains_key(&pane) {
                                        view.model.pending.insert(pane);
                                    }
                                    cx.notify();
                                    false
                                }
                            })
                            .unwrap_or(false);
                        if ready {
                            load_future(cx, pane, produce, apply);
                        }
                    }
                })),
            );
        });
        return;
    }
    cx.update_global(|jobs: &mut LoadJobs, _| {
        jobs.0.insert(pane, None);
    });
    let work = cx.background_executor().spawn(produce);
    cx.spawn(async move |cx| {
        let result = work.await;
        let _ = handle.update(cx, |view, _, cx| {
            let dirty = !matches!(view.loads.remove(&pane), Some(PaneLoad::Running(false)));
            if dirty {
                view.requested.remove(&pane);
            } else {
                view.model.pending.remove(&pane);
                view.model.problems.remove(&pane);
                match result {
                    Ok(value) => {
                        let before_privacy = view.model.privacy.clone();
                        let before_name = view.model.sync.machine_name.clone();
                        apply(&mut view.model, value, cx);
                        view.privacy.refresh(&before_privacy, &view.model.privacy);
                        view.sync
                            .refresh(&before_name, &view.model.sync.machine_name);
                    }
                    Err(error) => {
                        view.model.problems.insert(pane, error.into());
                    }
                }
            }
            cx.notify();
        });
        cx.update(|cx| {
            let queued = cx.update_global(|jobs: &mut LoadJobs, _| jobs.0.remove(&pane).flatten());
            if let Some(queued) = queued {
                queued(cx);
            }
        });
    })
    .detach();
}

/// The Settings window's view.
pub struct SettingsWindow {
    pub focus: FocusHandle,
    menu_bar: Entity<MenuBar>,
    pub pane: Pane,
    pub model: SettingsModel,
    /// `false` during `settings::open`'s first draw, before `OpenWindow` holds
    /// the handle and `load_future` can accept `LoadPane`.
    ready: bool,
    requested: HashSet<Pane>,
    loads: HashMap<Pane, PaneLoad>,
    /// Cards folded shut, by id. A reading position, not a preference, so
    /// it lives as long as the window.
    collapsed: HashSet<&'static str>,
    /// The command whose Copy button reads "Copied".
    copied: Option<usize>,
    pub(crate) agents: local_agents::State,
    pub(crate) privacy: privacy::State,
    pub(crate) configuration: configuration::State,
    pub(crate) general: general::State,
    pub(crate) sync: sync::State,
    /// Nav groups folded shut, for as long as the window is open.
    folded: HashSet<Pane>,
    /// The row a nav child brought into view (a folder's root, a config
    /// file's path), marked until the pane changes.
    pub target: Option<SharedString>,
    /// Scrolls the pane to `target`'s row.
    anchor: ScrollAnchor,
    scroll: ScrollHandle,
    on_request: RequestHandler,
}

impl SettingsWindow {
    pub fn new(
        model: SettingsModel,
        on_request: RequestHandler,
        cx: &mut Context<'_, Self>,
    ) -> Self {
        let entity_id = cx.entity_id();
        cx.on_release(move |_, cx| {
            if matches!(
                cx.try_global::<OpenWindow>().map(|open| &open.0),
                Some(WindowState::Open(_, open_id)) if *open_id == entity_id
            ) {
                cx.set_global(OpenWindow(WindowState::Closed));
            }
        })
        .detach();
        let agents = local_agents::State::new(cx);
        let privacy = privacy::State::new(&model.privacy, cx);
        let configuration = configuration::State::new(cx);
        let general = general::State::new(cx);
        let sync = sync::State::new(&model.sync, cx);
        let scroll = ScrollHandle::new();
        Self {
            focus: cx.focus_handle(),
            menu_bar: MenuBar::listed("Settings", cx),
            // Browsers, not About: it is the pane people open Settings for.
            pane: Pane::Browsers,
            model,
            ready: true,
            requested: HashSet::new(),
            loads: HashMap::new(),
            collapsed: HashSet::new(),
            copied: None,
            agents,
            privacy,
            configuration,
            general,
            sync,
            folded: HashSet::new(),
            target: None,
            anchor: ScrollAnchor::for_handle(scroll.clone()),
            scroll,
            on_request,
        }
    }

    /// Switch panes. A new pane starts at the top.
    pub fn show(&mut self, pane: Pane, cx: &mut Context<'_, Self>) {
        if pane != self.pane {
            self.pane = pane;
            self.copied = None;
            self.agents.close_menu();
            self.privacy.close_sheet();
            self.configuration.close_menu();
            self.general.close();
            self.sync.close();
            self.target = None;
            self.scroll.set_offset(point(px(0.0), px(0.0)));
            cx.notify();
        }
    }

    /// Hand a request to the host once this update is done.
    fn request(&self, request: SettingsRequest, window: &mut Window, cx: &mut App) {
        let on_request = self.on_request.clone();
        window.defer(cx, move |window, cx| on_request(&request, window, cx));
    }

    fn copy(&mut self, index: usize, content: String, cx: &mut Context<'_, Self>) {
        cx.write_to_clipboard(ClipboardItem::new_string(content));
        self.copied = Some(index);
        cx.notify();
    }

    fn toggle_card(&mut self, id: &'static str, cx: &mut Context<'_, Self>) {
        if !self.collapsed.remove(id) {
            self.collapsed.insert(id);
        }
        cx.notify();
    }

    /// Fold every card in `ids`, or unfold them all if all are folded.
    fn collapse_all(&mut self, ids: &[&'static str], cx: &mut Context<'_, Self>) {
        if ids.iter().all(|id| self.collapsed.contains(id)) {
            for id in ids {
                self.collapsed.remove(id);
            }
        } else {
            self.collapsed.extend(ids.iter().copied());
        }
        cx.notify();
    }

    fn all_collapsed(&self, ids: &[&'static str]) -> bool {
        ids.iter().all(|id| self.collapsed.contains(id))
    }

    /// A `.card` whose header folds it: `heading` toggles, `trailing` (a
    /// chip or a button) sits on the right, and `rows` are separated.
    fn disclosure(
        &self,
        id: &'static str,
        heading: Heading,
        trailing: Option<AnyElement>,
        rows: Vec<Div>,
        cx: &mut Context<'_, Self>,
    ) -> gpui_kit::Stateful<Div> {
        let open = !self.collapsed.contains(id);
        let toggle_id = ElementId::Name(SharedString::from(format!("{id}-toggle")));
        let name = heading.title;
        card(id)
            .child(
                div()
                    .flex()
                    .items_start()
                    .gap(px(12.0))
                    .py(px(13.0))
                    .px(px(16.0))
                    .when(open && !rows.is_empty(), |header| {
                        header.border_b_1().border_color(theme::border_faint())
                    })
                    .child(
                        Button::new(toggle_id)
                            .flex_1()
                            .min_w_0()
                            .justify_start()
                            .items_start()
                            .line_height(px(13.5))
                            .accessibility_label(name)
                            .aria_expanded(open)
                            .on_click(cx.listener(move |this, _, _, cx| this.toggle_card(id, cx)))
                            .child(heading.render()),
                    )
                    .children(trailing),
            )
            .when(open, |card| {
                card.children(
                    separated(rows)
                        .into_iter()
                        .enumerate()
                        .map(|(index, row)| crate::accessibility::keyed(row, ("row", index))),
                )
            })
    }

    fn copy_button(&self, index: usize, content: String, cx: &mut Context<'_, Self>) -> AnyElement {
        self.copy_button_labeled(index, "Copy", content, cx)
    }

    /// [`Self::copy_button`] with its own label until it is clicked.
    fn copy_button_labeled(
        &self,
        index: usize,
        idle: &'static str,
        content: String,
        cx: &mut Context<'_, Self>,
    ) -> AnyElement {
        let label = if self.copied == Some(index) {
            "Copied"
        } else {
            idle
        };
        let id = ElementId::Name(SharedString::from(format!("settings-copy-{index}")));
        button(id, label, Kind::Default, true)
            .on_click(cx.listener(move |this, _, _, cx| this.copy(index, content.clone(), cx)))
            .into_any_element()
    }

    fn pane_body(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> Div {
        let pane = self.pane;
        if self.model.pending.contains(&pane) || self.model.problems.contains_key(&pane) {
            if self.ready && self.model.pending.contains(&pane) && self.requested.insert(pane) {
                self.request(SettingsRequest::LoadPane(pane), window, cx);
            }
            let problem = self.model.problems.get(&pane);
            return div()
                .child(text(self.pane.label(), 22.0, 600.0, theme::text_primary()))
                .child(text(
                    problem.cloned().unwrap_or_else(|| "Loading…".into()),
                    13.0,
                    400.0,
                    theme::text_secondary(),
                ))
                .when(problem.is_some(), |body| {
                    body.child(request_button(
                        "settings-retry",
                        "Try again",
                        Kind::Default,
                        false,
                        SettingsRequest::RetryPane(pane),
                        cx,
                    ))
                });
        }
        match self.pane {
            Pane::General => general::pane(self, cx),
            Pane::Browsers => browsers::pane(self, cx),
            Pane::Configuration => configuration::pane(self, cx),
            Pane::ShortLinks => short_links::pane(self, cx),
            Pane::Sync => sync::pane(self, window, cx),
            Pane::Privacy => privacy::pane(self, window, cx),
            Pane::LocalAgents => local_agents::pane(self, window, cx),
            Pane::Updates => updates::pane(self, cx),
            Pane::Experimental => experimental::pane(self, cx),
            Pane::Diagnostics => diagnostics::pane(self, cx),
            Pane::About => about::pane(self, cx),
        }
    }
}

/// A button whose only job is to send `request`.
fn request_button(
    id: &'static str,
    label: &'static str,
    kind: Kind,
    small: bool,
    request: SettingsRequest,
    cx: &mut Context<'_, SettingsWindow>,
) -> Button {
    button(id, label, kind, small).on_click(cx.listener(move |this, _, window, cx| {
        this.request(request.clone(), window, cx);
    }))
}

#[cfg(test)]
use nav::SYNC_DOT_ID;

/// `.strip`: the family title strip, with "Settings" as its crumb.
fn title_strip(menu_bar: &Entity<MenuBar>, window: &Window, cx: &App) -> Div {
    crate::chrome::strip(menu_bar, window, cx)
        .child(text("\u{203a}", 14.0, 500.0, theme::text_subtle()))
        .child(text("Settings", 13.0, 500.0, theme::text_secondary()))
}

impl Render for SettingsWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let pane = self.pane;
        let body = self.pane_body(window, cx);
        let root = div()
            .id(ROOT_ID)
            .role(gpui_kit::Role::Pane)
            .aria_label("Settings")
            .debug_selector(|| ROOT_ID.into())
            .track_focus(&self.focus)
            .size_full()
            .flex()
            .flex_col()
            .bg(theme::bg_app())
            .text_color(theme::text_primary())
            .font_family(theme::SANS)
            .child(title_strip(&self.menu_bar, window, cx))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .child(nav::draw(self, cx))
                    .child(
                        div()
                            .id(SCROLL_ID)
                            .flex_1()
                            .min_w_0()
                            .overflow_y_scroll()
                            .track_scroll(&self.scroll)
                            .child(
                                body.id(pane.pane_id())
                                    .flex()
                                    .flex_col()
                                    .gap(px(14.0))
                                    .py(px(22.0))
                                    .px(px(24.0))
                                    .test_support(),
                            ),
                    ),
            );
        crate::chrome::window_frame(root, window, cx)
    }
}

impl crate::text_field::InputOwner for SettingsWindow {
    fn input_field(
        &mut self,
        focus: &gpui_kit::FocusHandle,
    ) -> Option<&mut crate::text_field::TextField> {
        self.privacy
            .input_field(focus)
            .or_else(|| self.sync.input_field(focus))
    }
    fn input_changed(&mut self, _: &gpui_kit::FocusHandle, _: &mut Context<'_, Self>) {}
}
