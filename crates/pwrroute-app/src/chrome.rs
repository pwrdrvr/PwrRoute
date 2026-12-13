//! The family window chrome: the title strip across the top and the
//! navigation rail down the left.

use crate::theme::px;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, BorrowAppContext as _, Bounds, Context, CursorStyle, Decorations, DisplayId,
    Div, Entity, Global, HighlightStyle, InteractiveElement as _, IntoElement, MouseButton,
    MouseDownEvent, MouseMoveEvent, ParentElement as _, ResizeEdge, Role, SharedString, Stateful,
    StatefulInteractiveElement as _, Styled as _, StyledText, Tiling, TitlebarOptions, Window,
    WindowBounds, WindowControlArea, WindowDecorations, WindowId, WindowKind, WindowOptions,
    deferred, div, point, svg,
};

use crate::app::{PwrRoute, Screen};
use crate::app_menu::Platform;
use crate::build_info::Part;
use crate::default_browser::DefaultState;
use crate::e2e;
use crate::menu_bar::MenuBar;
use crate::overview_model::{ConfigTrouble, State, Status, plural};
use crate::theme::{self, icon, mono, text, tracked};
use crate::widgets::{ButtonKind, button, key_cap, keyboard_control, one_line, status_chip};

/// The rail's "Open Settings…" item.
pub const OPEN_SETTINGS_ID: &str = "nav-settings";

/// The rail foot's way out when `rules.json` changed under unsaved edits.
pub const RELOAD_ID: &str = "rules-reload";
pub const OVERWRITE_ID: &str = "rules-overwrite";
/// The rail's build block (design: Build Identity 1a-1d): copy all, then
/// a row each for the checkout, the branch and the commit; a release's one
/// line is `BUILD_ALL_ID`.
pub const BUILD_ALL_ID: &str = "build-copy-all";
pub const BUILD_CHECKOUT_ID: &str = "build-checkout";
pub const BUILD_BRANCH_ID: &str = "build-branch";
pub const BUILD_COMMIT_ID: &str = "build-commit";
/// How many characters of the checkout fit a row before it is cut to its
/// last two folders: the rail's 160px less the glyph, in Geist Mono 10.5.
const CHECKOUT_FITS: usize = 22;

/// Where AppKit puts the close button, from the window's top-left. The family
/// spec: 16px in, centered in the 40px strip (unzoomed screen points).
pub const TRAFFIC_LIGHTS: (f32, f32) = (16.0, 13.0);

/// Where the brand starts on macOS, after the traffic lights. The family
/// spec.
pub const MAC_BRAND_X: f32 = 96.0;

/// Where it starts on Windows and Linux, at the rail's 16px inset: there
/// are no traffic lights to clear (design: Windows and Linux Chrome 1a/1b).
pub const OTHER_BRAND_X: f32 = 16.0;

/// The Windows caption buttons: three of Windows' 46px buttons, the full
/// height of the strip's fill.
pub const CAPTION_WIDTH: f32 = 46.0;

/// What the strip reserves for them on the right (design 1a's
/// `padding-right: 150px`): the buttons and a gap before the last chip.
#[cfg(test)]
pub const CAPTIONS_RESERVE: f32 = 150.0;

/// The Linux GNOME caption buttons (design 1b): 24px circles, 6px apart,
/// 16px from the right edge.
pub const LINUX_CAPTION_SIZE: f32 = 24.0;
pub const LINUX_CAPTION_GAP: f32 = 6.0;
pub const LINUX_CAPTION_INSET: f32 = 16.0;

/// What the strip reserves on the right for three Linux GNOME caption
/// buttons (`16 + 3*24 + 2*6 + 12`).
#[cfg(test)]
pub const LINUX_CAPTIONS_RESERVE: f32 = 112.0;

/// Resize hit-band thickness along unmaximized Linux CSD window edges and
/// corners (screen points, unzoomed so 200% zoom never eats controls).
pub const RESIZE_EDGE_BAND: f32 = 4.0;
pub const RESIZE_CORNER_SIZE: f32 = 8.0;

/// Minimum pointer travel (in screen points) after a left-button press in a
/// Linux CSD title strip before handing the drag to the compositor, so slight
/// touchpad jitter during click 1 does not swallow double-click zoom.
pub const STRIP_DRAG_THRESHOLD: f32 = 4.0;

/// Deferred draw priority for the Linux CSD window edge hairline and resize
/// handles so they always paint and hit-test above priority-0 deferred caption
/// buttons, popovers, and modal scrims.
const FRAME_OVERLAY_PRIORITY: usize = 10;

/// The debug selector for the Linux CSD 1px window edge hairline.
pub const WINDOW_BORDER_ID: &str = "window-frame-border";

/// Whose window chrome the strip draws.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Chrome {
    /// The traffic lights are AppKit's and the menu bar is the system's.
    Mac,
    /// The strip draws the menu bar and the caption buttons, and is the
    /// window's drag area: GPUI hides Windows' own title bar.
    Windows,
    /// The strip draws the menu bar; with client-side decorations (Wayland
    /// and composited X11) it draws GNOME's circular caption buttons, drag
    /// handling, resize edges and the 1px window hairline (design 1b). When
    /// the compositor falls back to server-side decorations (e.g. non-
    /// composited X11), duplicate caption buttons and borders are omitted.
    Linux,
}

impl Chrome {
    /// This build's OS.
    pub fn host() -> Self {
        if cfg!(target_os = "macos") {
            Self::Mac
        } else if cfg!(target_os = "windows") {
            Self::Windows
        } else {
            Self::Linux
        }
    }

    /// The menu template it uses.
    pub fn menus(self) -> Platform {
        match self {
            Self::Mac => Platform::Mac,
            Self::Windows | Self::Linux => Platform::Other,
        }
    }

    /// Where the brand starts.
    pub fn brand_x(self) -> f32 {
        match self {
            Self::Mac => MAC_BRAND_X,
            Self::Windows | Self::Linux => OTHER_BRAND_X,
        }
    }

    /// The Settings shortcut as the rail's key cap shows it.
    pub fn settings_key(self) -> &'static str {
        match self {
            Self::Mac => "\u{2318},",
            Self::Windows | Self::Linux => "Ctrl+,",
        }
    }
}

/// The chrome `app_menu::install_for` explicitly installed (tests and the
/// `screens` example). When absent, `Chrome::host()` and the real platform
/// window's `window_decorations()` govern.
struct ChromeOverride(Chrome);

impl Global for ChromeOverride {}

/// Draw `chrome`'s strip in every window from now on (forcing client-side
/// chrome for `Chrome::Linux` so tests and screenshots work identically on
/// every OS).
#[allow(dead_code, reason = "used by window tests and the screens example")]
pub fn set(chrome: Chrome, cx: &mut App) {
    cx.set_global(ChromeOverride(chrome));
}

/// Clear any test/preview override so the host OS and real window
/// decorations govern.
pub fn clear_override(cx: &mut App) {
    if cx.has_global::<ChromeOverride>() {
        cx.remove_global::<ChromeOverride>();
    }
}

/// Whether `chrome::set` explicitly overrode the chrome for tests/previews.
fn is_overridden(cx: &App) -> bool {
    cx.has_global::<ChromeOverride>()
}

/// A ⌘ shortcut as the window's chrome writes it: `mac` ("⌘S") on macOS,
/// `other` ("Ctrl+S") on Windows and Linux.
pub fn secondary_key(cx: &App, mac: &'static str, other: &'static str) -> &'static str {
    match current(cx) {
        Chrome::Mac => mac,
        Chrome::Windows | Chrome::Linux => other,
    }
}

/// The chrome the strip draws: the one installed, else the host's.
pub fn current(cx: &App) -> Chrome {
    cx.try_global::<ChromeOverride>()
        .map_or_else(Chrome::host, |chrome| chrome.0)
}

/// Specification for any titled PwrRoute window. Every titled window opens
/// through [`window_options`] so macOS transparent titlebars, Windows custom
/// chrome, and Linux client-side decorations stay consistent across the app.
pub struct WindowSpec {
    pub title: SharedString,
    pub size: (f32, f32),
    pub min: Option<(f32, f32)>,
    pub display: Option<DisplayId>,
    pub kind: WindowKind,
    pub focus: bool,
    pub is_resizable: bool,
    pub is_minimizable: bool,
}

impl WindowSpec {
    pub fn new(title: impl Into<SharedString>, size: (f32, f32)) -> Self {
        Self {
            title: title.into(),
            size,
            min: None,
            display: None,
            kind: WindowKind::Normal,
            focus: true,
            is_resizable: true,
            is_minimizable: true,
        }
    }

    pub fn min(mut self, min: (f32, f32)) -> Self {
        self.min = Some(min);
        self
    }

    pub fn display(mut self, display: Option<DisplayId>) -> Self {
        self.display = display;
        self
    }

    pub fn kind(mut self, kind: WindowKind) -> Self {
        self.kind = kind;
        self
    }

    pub fn focus(mut self, focus: bool) -> Self {
        self.focus = focus;
        self
    }

    pub fn resizable(mut self, is_resizable: bool) -> Self {
        self.is_resizable = is_resizable;
        self
    }

    #[allow(dead_code, reason = "builder completeness for future fixed dialogs")]
    pub fn minimizable(mut self, is_minimizable: bool) -> Self {
        self.is_minimizable = is_minimizable;
        self
    }
}

/// Builds GPUI [`WindowOptions`] for any titled PwrRoute window: centered on
/// `spec.display` (or [`crate::placement::display_for_new_window`]), transparent
/// titlebar with the family's macOS traffic-light position (in unzoomed screen
/// points), `WindowDecorations::Client` so Linux Wayland and composited X11
/// use PwrRoute's frameless GNOME strip instead of double title bars, and
/// `app_id: "pwrroute"`.
pub fn window_options(spec: WindowSpec, cx: &mut App) -> WindowOptions {
    let display = spec
        .display
        .or_else(|| crate::placement::display_for_new_window(cx));
    let bounds = Bounds::centered(
        display,
        crate::zoom::window_size(display, spec.size, cx),
        cx,
    );
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        display_id: display,
        titlebar: Some(TitlebarOptions {
            title: Some(spec.title),
            appears_transparent: true,
            traffic_light_position: Some(point(
                gpui_kit::px(TRAFFIC_LIGHTS.0),
                gpui_kit::px(TRAFFIC_LIGHTS.1),
            )),
        }),
        window_decorations: Some(WindowDecorations::Client),
        app_id: Some("pwrroute".to_owned()),
        window_min_size: spec.min.map(|min| crate::zoom::min_size(display, min, cx)),
        kind: spec.kind,
        focus: spec.focus,
        is_resizable: spec.is_resizable,
        is_minimizable: spec.is_minimizable,
        ..Default::default()
    }
}

/// Which caption buttons the strip draws on the right edge.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CaptionStyle {
    /// macOS (AppKit traffic lights) or Linux with server-side decorations.
    None,
    /// Windows 11 46×40 edge-to-edge caption buttons with `WindowControlArea`.
    Windows,
    /// Linux client-side decorations: GNOME 24px circular buttons, 6px gap.
    Linux,
}

/// Inputs that govern which caption buttons and right-edge reserve to draw.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CaptionSpec {
    pub style: CaptionStyle,
    pub is_minimizable: bool,
    pub is_resizable: bool,
    pub is_maximized: bool,
    pub platform_minimize: bool,
    pub platform_maximize: bool,
}

/// Resolved caption button visibility, glyph choice and strip right reserve.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CaptionLayout {
    pub style: CaptionStyle,
    pub show_minimize: bool,
    pub show_maximize: bool,
    pub show_close: bool,
    pub restore_glyph: bool,
    /// Strip right padding in CSS px so content stays clear of the buttons.
    pub right_reserve: f32,
}

impl CaptionLayout {
    pub fn has_captions(self) -> bool {
        self.style != CaptionStyle::None
    }

    #[cfg(test)]
    pub fn button_count(self) -> usize {
        usize::from(self.show_minimize)
            + usize::from(self.show_maximize)
            + usize::from(self.show_close)
    }
}

/// Decides whether client-side Linux chrome applies: always under a Linux
/// test/preview override, otherwise only when the platform granted
/// `Decorations::Client`.
pub fn client_tiling(
    chrome: Chrome,
    overridden: bool,
    decorations: Decorations,
    is_maximized: bool,
) -> Option<Tiling> {
    if chrome != Chrome::Linux {
        return None;
    }
    if overridden {
        return Some(if is_maximized {
            Tiling::tiled()
        } else {
            Tiling::default()
        });
    }
    match decorations {
        Decorations::Client { tiling } => Some(tiling),
        Decorations::Server => None,
    }
}

/// Which caption style a window renders for `(chrome, overridden, decorations)`.
pub fn caption_style_for(
    chrome: Chrome,
    overridden: bool,
    decorations: Decorations,
) -> CaptionStyle {
    match chrome {
        Chrome::Mac => CaptionStyle::None,
        Chrome::Windows => CaptionStyle::Windows,
        Chrome::Linux => {
            if overridden || matches!(decorations, Decorations::Client { .. }) {
                CaptionStyle::Linux
            } else {
                CaptionStyle::None
            }
        }
    }
}

/// Pure caption layout model: determines button presence, restore glyph and
/// strip right-padding reserve.
pub fn caption_layout(spec: CaptionSpec) -> CaptionLayout {
    match spec.style {
        CaptionStyle::None => CaptionLayout {
            style: CaptionStyle::None,
            show_minimize: false,
            show_maximize: false,
            show_close: false,
            restore_glyph: false,
            right_reserve: 16.0,
        },
        CaptionStyle::Windows => {
            let show_minimize = spec.is_minimizable;
            // Windows GPUI ignores WindowControlArea::Max when !is_resizable
            // (treating it as HTCAPTION), so omit the button on fixed windows.
            let show_maximize = spec.is_resizable;
            let show_close = true;
            let count = usize::from(show_minimize) + usize::from(show_maximize) + 1;
            CaptionLayout {
                style: CaptionStyle::Windows,
                show_minimize,
                show_maximize,
                show_close,
                restore_glyph: spec.is_maximized,
                right_reserve: count as f32 * CAPTION_WIDTH + 12.0,
            }
        }
        CaptionStyle::Linux => {
            let show_minimize = spec.is_minimizable && spec.platform_minimize;
            // Allow unmaximizing even on a non-resizable window if externally
            // maximized, provided the compositor supports maximize/unmaximize.
            let show_maximize = (spec.is_resizable || spec.is_maximized) && spec.platform_maximize;
            let show_close = true;
            let count = usize::from(show_minimize) + usize::from(show_maximize) + 1;
            let buttons_w = count as f32 * LINUX_CAPTION_SIZE
                + count.saturating_sub(1) as f32 * LINUX_CAPTION_GAP;
            CaptionLayout {
                style: CaptionStyle::Linux,
                show_minimize,
                show_maximize,
                show_close,
                restore_glyph: spec.is_maximized,
                right_reserve: LINUX_CAPTION_INSET + buttons_w + 12.0,
            }
        }
    }
}

fn caption_layout_for(window: &Window, cx: &App) -> CaptionLayout {
    let chrome = current(cx);
    let style = caption_style_for(chrome, is_overridden(cx), window.window_decorations());
    let controls = window.window_controls();
    caption_layout(CaptionSpec {
        style,
        is_minimizable: window.is_minimizable(),
        is_resizable: window.is_resizable(),
        is_maximized: window.is_maximized(),
        platform_minimize: controls.minimize,
        platform_maximize: controls.maximize,
    })
}

/// Which sides of a Linux CSD window draw the 1px `--border-strong` hairline.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FrameEdges {
    pub top: bool,
    pub bottom: bool,
    pub left: bool,
    pub right: bool,
}

impl FrameEdges {
    pub fn any(self) -> bool {
        self.top || self.bottom || self.left || self.right
    }
}

/// Pure border model: 1px `--border-strong` on every non-tiled side of an
/// unmaximized Linux CSD window; none when maximized or under server chrome.
pub fn frame_edges(
    chrome: Chrome,
    overridden: bool,
    decorations: Decorations,
    is_maximized: bool,
) -> FrameEdges {
    let Some(tiling) = client_tiling(chrome, overridden, decorations, is_maximized) else {
        return FrameEdges::default();
    };
    if is_maximized {
        return FrameEdges::default();
    }
    FrameEdges {
        top: !tiling.top,
        bottom: !tiling.bottom,
        left: !tiling.left,
        right: !tiling.right,
    }
}

/// Pure resize-handle model: non-tiled edges first, then corners whose two
/// adjacent edges are both non-tiled so corners win hit-testing. Empty when
/// server-decorated, non-resizable, maximized, or tiled on all four sides.
pub fn resize_edges(
    chrome: Chrome,
    overridden: bool,
    decorations: Decorations,
    is_resizable: bool,
    is_maximized: bool,
) -> Vec<ResizeEdge> {
    if !is_resizable || is_maximized {
        return Vec::new();
    }
    let Some(tiling) = client_tiling(chrome, overridden, decorations, is_maximized) else {
        return Vec::new();
    };
    if tiling.top && tiling.bottom && tiling.left && tiling.right {
        return Vec::new();
    }
    let mut edges = Vec::with_capacity(8);
    if !tiling.top {
        edges.push(ResizeEdge::Top);
    }
    if !tiling.bottom {
        edges.push(ResizeEdge::Bottom);
    }
    if !tiling.left {
        edges.push(ResizeEdge::Left);
    }
    if !tiling.right {
        edges.push(ResizeEdge::Right);
    }
    if !tiling.top && !tiling.left {
        edges.push(ResizeEdge::TopLeft);
    }
    if !tiling.top && !tiling.right {
        edges.push(ResizeEdge::TopRight);
    }
    if !tiling.bottom && !tiling.left {
        edges.push(ResizeEdge::BottomLeft);
    }
    if !tiling.bottom && !tiling.right {
        edges.push(ResizeEdge::BottomRight);
    }
    edges
}

/// Pure Linux CSD title-strip mouse interaction state machine: separates
/// single-click drag (past [`STRIP_DRAG_THRESHOLD`]) from double-click
/// maximize/restore and prevents stuck drags after pointer release outside
/// the strip.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct StripInteraction {
    pending_move: Option<(WindowId, (f32, f32))>,
}

/// Platform action triggered by [`StripInteraction`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StripEffect {
    None,
    StartMove,
    ToggleZoom,
    ShowMenu,
}

impl StripInteraction {
    pub fn on_left_down(
        &mut self,
        window_id: WindowId,
        position: (f32, f32),
        click_count: usize,
        is_resizable: bool,
        is_maximized: bool,
        platform_maximize: bool,
    ) -> StripEffect {
        if click_count >= 2 {
            self.pending_move = None;
            if (is_resizable || is_maximized) && platform_maximize {
                StripEffect::ToggleZoom
            } else {
                StripEffect::None
            }
        } else if click_count == 1 {
            self.pending_move = Some((window_id, position));
            StripEffect::None
        } else {
            self.pending_move = None;
            StripEffect::None
        }
    }

    pub fn on_left_up(&mut self, window_id: WindowId) {
        if self
            .pending_move
            .is_some_and(|(pending_id, _)| pending_id == window_id)
        {
            self.pending_move = None;
        }
    }

    pub fn on_mouse_down_out(&mut self, window_id: WindowId) {
        self.on_left_up(window_id);
    }

    pub fn on_mouse_move(
        &mut self,
        window_id: WindowId,
        position: (f32, f32),
        left_pressed: bool,
    ) -> StripEffect {
        let Some((pending_id, origin)) = self.pending_move else {
            return StripEffect::None;
        };
        if pending_id != window_id {
            return StripEffect::None;
        }
        if !left_pressed {
            self.pending_move = None;
            return StripEffect::None;
        }
        let dx = position.0 - origin.0;
        let dy = position.1 - origin.1;
        if dx * dx + dy * dy >= STRIP_DRAG_THRESHOLD * STRIP_DRAG_THRESHOLD {
            self.pending_move = None;
            return StripEffect::StartMove;
        }
        StripEffect::None
    }

    pub fn on_right_down(
        &mut self,
        window_id: WindowId,
        window_menu_supported: bool,
    ) -> StripEffect {
        self.on_left_up(window_id);
        if window_menu_supported {
            StripEffect::ShowMenu
        } else {
            StripEffect::None
        }
    }
}

/// Process-wide pending single-pointer drag state for Linux CSD title strips.
#[derive(Default)]
struct StripDrag(StripInteraction);

impl Global for StripDrag {}

fn update_strip_drag<R>(cx: &mut App, f: impl FnOnce(&mut StripInteraction) -> R) -> R {
    if !cx.has_global::<StripDrag>() {
        cx.set_global(StripDrag::default());
    }
    cx.update_global::<StripDrag, _>(|drag, _| f(&mut drag.0))
}

/// The strip's fill. The 1px bottom border makes the strip 41px in all.
pub const STRIP_HEIGHT: f32 = 40.0;

/// The strip's status chips for what is on screen.
fn strip_chips(app: &PwrRoute, status: &Status, cx: &App) -> Vec<Div> {
    let mut chips = screen_chips(app, status);
    // A release ready to install, after the rules chip on every screen
    // (design: Updates and Default Browser 1d).
    if let Some(ready) = crate::update_notice::ready(cx) {
        chips.push(update_chip(&ready));
    }
    // Only a sync conflict or pause earns a chip (design: Synced Rules 3b).
    if let Some(line) = &app.sync_line
        && let Some(chip) = line.chip
    {
        let dot = match line.tone {
            crate::sync::Tone::Bad => theme::status_error(),
            _ => theme::status_warning(),
        };
        chips.push(status_chip(chip, dot));
    }
    chips
}

/// The strip's id for the update chip, for tests and E2E.
pub const UPDATE_CHIP_ID: &str = "strip-update";

/// "0.15.0 ready · Restart": an accent chip whose underlined verb is the
/// action. It leaves on its own once the release is installed.
fn update_chip(ready: &crate::updater::Ready) -> Div {
    let verb = if ready.switch_back {
        "Switch"
    } else {
        "Restart"
    };
    div().child(
        crate::widgets::keyboard_control(
            div()
                .id(UPDATE_CHIP_ID)
                .debug_selector(|| UPDATE_CHIP_ID.into())
                .role(gpui_kit::Role::Button)
                .aria_label(crate::update_notice::restart_label(ready)),
            false,
        )
        // On Windows the strip is the drag area: a click here is ours.
        .occlude()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(6.0))
        .h(px(24.0))
        .px(px(9.0))
        .border_1()
        .border_color(theme::accent_border())
        .rounded_full()
        .bg(theme::bg_elevated())
        .cursor_pointer()
        .on_click(|_, _, cx| crate::update_notice::restart(cx))
        .child(theme::dot(theme::accent()))
        .child(mono(
            format!("{} ready \u{00b7}", ready.version),
            10.5,
            600.0,
            theme::text_muted(),
        ))
        .child(mono(verb, 10.5, 600.0, theme::accent_bright()).underline()),
    )
}

fn screen_chips(app: &PwrRoute, status: &Status) -> Vec<Div> {
    match (app.screen, &app.config) {
        (Screen::Overview, _) => overview_chips(app, status),
        // The config's chip, as Overview draws it (design 5a/5b).
        (Screen::Rules | Screen::TestLink, Some(_)) => vec![source_chip(app, status)],
        (Screen::Rules, None) => vec![source_chip(app, status), crate::default_browser::chip()],
        (Screen::TestLink, None) => vec![source_chip(app, status)],
        (Screen::Activity, _) => vec![status_chip(app.activity.today.label(), theme::status_ok())],
    }
}

/// What the source chip reads from: the config in charge by its shown
/// path, the router's word on it, the saved order, and `rules.json`.
#[derive(Clone, Copy, Debug)]
pub struct Source<'a> {
    pub config: Option<&'a str>,
    pub trouble: Option<&'a ConfigTrouble>,
    /// `rules.json`'s `precedence` is `"pwrroute"`.
    pub rules_first: bool,
    /// `rules.json` exists.
    pub exists: bool,
    pub rewrites: usize,
    pub rules: usize,
}

/// Where the rules come from, and the chip's tone. A config in charge is
/// the accent, not a warning: warning only when its last reload failed,
/// and the error tone when it never loaded.
pub fn source_label(source: Source<'_>) -> (String, gpui_kit::Hsla) {
    match source.config {
        Some(path)
            if matches!(
                source.trouble,
                Some(ConfigTrouble::NotLoaded(_) | ConfigTrouble::NothingLoaded(_))
            ) =>
        {
            (
                format!("{path} \u{00b7} didn't load"),
                theme::status_error(),
            )
        }
        Some(path) if source.trouble.is_some() => (
            format!("{path} \u{00b7} didn't reload"),
            theme::status_warning(),
        ),
        Some(path) if source.rules_first => {
            (format!("{path} \u{00b7} after your rules"), theme::accent())
        }
        Some(path) => (format!("{path} \u{00b7} runs first"), theme::accent()),
        None if !source.exists => ("no rules.json yet".to_owned(), theme::status_suspended()),
        None if source.rewrites == 0 && source.rules == 0 => (
            "rules.json \u{00b7} no rules yet".to_owned(),
            theme::status_ok(),
        ),
        None => (
            format!(
                "rules.json \u{00b7} {} \u{00b7} {}",
                plural(source.rewrites, "rewrite"),
                plural(source.rules, "rule")
            ),
            theme::status_ok(),
        ),
    }
}

/// [`source_label`]'s chip over the window. The order is the store's, which
/// only ever holds what was written (a refused or failed write is put
/// back).
fn source_chip(app: &PwrRoute, status: &Status) -> Div {
    let (label, tone) = source_label(Source {
        config: app.config.as_ref().map(|config| config.path.as_str()),
        trouble: status.config_error.as_ref(),
        rules_first: !app.store.precedence().is_config(),
        exists: app.store.exists(),
        rewrites: app.rewrites.len(),
        rules: app.handlers.len(),
    });
    status_chip(label, tone)
}

/// Overview's chips: where the rules come from, then whether links reach
/// PwrRoute, in the words of `TrayModel::chip()` (paused / default browser
/// / not default), so the tray and the window agree.
fn overview_chips(app: &PwrRoute, status: &Status) -> Vec<Div> {
    let source = source_chip(app, status);
    let state = if status.paused.is_some() {
        status_chip("paused", theme::status_warning())
    } else if let Some(holding) = &status.holding {
        status_chip(
            holding.short(std::time::SystemTime::now()),
            theme::info_text(),
        )
    } else if let Some(sending) = &status.sending {
        status_chip(
            format!("{} \u{00b7} {}", sending.short(), sending.name),
            theme::accent(),
        )
    } else {
        match status.default {
            DefaultState::PwrRoute => status_chip("default browser", theme::status_ok()),
            DefaultState::Other(_) | DefaultState::OtherCopy(_) => {
                status_chip("not default", theme::status_warning())
            }
            DefaultState::Unknown => status_chip("default unknown", theme::status_suspended()),
        }
    };
    vec![source, state]
}

/// The rail foot's first line: the routing state, in its tone.
pub fn routing_line(status: &Status) -> (gpui_kit::Hsla, String) {
    match status.state() {
        State::ConfigError => (
            theme::status_error(),
            "routing \u{00b7} config didn't load".to_owned(),
        ),
        State::ConfigStale => (
            theme::status_warning(),
            "routing \u{00b7} config didn't reload".to_owned(),
        ),
        State::Paused => (
            theme::status_warning(),
            format!(
                "paused \u{00b7} {}",
                status
                    .paused
                    .as_ref()
                    .map_or("", |pause| pause.name.as_str())
            ),
        ),
        State::Holding => (
            theme::info_text(),
            match status.held {
                0 => "holding".to_owned(),
                held => format!("holding \u{00b7} {held} held"),
            },
        ),
        State::Sending => (
            theme::accent(),
            status.sending.as_ref().map_or_else(String::new, |sending| {
                format!("{} \u{00b7} {}", sending.short(), sending.name)
            }),
        ),
        State::NotDefault => (
            theme::status_warning(),
            "not the default browser".to_owned(),
        ),
        State::Unknown => (
            theme::status_suspended(),
            "can't tell the default browser".to_owned(),
        ),
        State::Routing => (theme::status_ok(), "routing".to_owned()),
    }
}

/// `.strip`: the brand, the breadcrumb and the status chips.
///
/// The traffic lights are AppKit's own, placed by the window's
/// `TitlebarOptions` (see `main`), so the strip only leaves room for them.
pub fn title_strip(app: &PwrRoute, status: &Status, window: &Window, cx: &App) -> Div {
    strip(&app.menu_bar, window, cx)
        .child(text("\u{203a}", 14.0, 500.0, theme::text_subtle()))
        .child(text(
            app.screen.label(),
            13.0,
            500.0,
            theme::text_secondary(),
        ))
        .child(div().flex_1())
        .children(strip_chips(app, status, cx))
}

/// The strip's children, by chrome, for `e2e::regions`: what the callers
/// add follows the brand (and the menu bar off macOS).
const MAC_REGIONS: &[&str] = &[
    "titleStrip.brand",
    "titleStrip.chevron",
    "titleStrip.breadcrumb",
    "titleStrip.spacer",
    "titleStrip.chip1",
    "titleStrip.chip2",
];
const LINUX_SSD_REGIONS: &[&str] = &[
    "titleStrip.brand",
    "titleStrip.menuBar",
    "titleStrip.chevron",
    "titleStrip.breadcrumb",
    "titleStrip.spacer",
    "titleStrip.chip1",
    "titleStrip.chip2",
];
const CAPTIONS_REGIONS: &[&str] = &[
    "titleStrip.captions",
    "titleStrip.brand",
    "titleStrip.menuBar",
    "titleStrip.chevron",
    "titleStrip.breadcrumb",
    "titleStrip.spacer",
    "titleStrip.chip1",
    "titleStrip.chip2",
];

/// `.strip` with its `.brand`: the mark and the wordmark, after the
/// traffic lights on macOS; elsewhere at x=16 with `menu_bar` after it
/// (titles in the main window only: a `MenuBar::listed` draws none) and,
/// on Windows and Linux CSD, the caption buttons on the right. The crumb and
/// whatever follows go in as children.
pub fn strip(menu_bar: &Entity<MenuBar>, window: &Window, cx: &App) -> Div {
    let chrome = current(cx);
    let layout = caption_layout_for(window, cx);
    let wordmark = StyledText::new("PwrRoute").with_highlights([(
        3..8,
        HighlightStyle {
            color: Some(theme::accent()),
            ..Default::default()
        },
    )]);
    if !layout.has_captions() {
        e2e::clear_region(window, "titleStrip.captions");
    }
    let regions = match (chrome, layout.has_captions()) {
        (Chrome::Mac, _) => MAC_REGIONS,
        (_, true) => CAPTIONS_REGIONS,
        (_, false) => LINUX_SSD_REGIONS,
    };
    let strip = div()
        .on_children_prepainted(e2e::regions(regions))
        .relative()
        .h(px(STRIP_HEIGHT + 1.0))
        .flex_none()
        .flex()
        .items_center()
        .gap(px(12.0))
        .pl(px(chrome.brand_x()))
        .pr(px(layout.right_reserve))
        .bg(theme::bg_titlebar())
        .border_b_1()
        .border_color(theme::border_subtle());
    attach_strip_chrome(strip, layout, theme::bg_titlebar(), window)
        .child(
            div()
                .flex()
                .flex_none()
                .items_center()
                .gap(px(8.0))
                .child(icon("pwrroute/mark.svg", 20.0, theme::accent()))
                .child(
                    div()
                        .font_family(theme::SANS)
                        .font_weight(theme::weight(700.0))
                        .text_size(px(17.0))
                        .line_height(px(17.0))
                        .text_color(theme::text_primary())
                        .whitespace_nowrap()
                        .child(wordmark),
                ),
        )
        .when(chrome != Chrome::Mac, |strip| strip.child(menu_bar.clone()))
}

/// Minimal 40px draggable title bar with no brand, menu bar, or bottom rule,
/// for compact dialog windows (like the MCP approval prompt). On macOS it
/// leaves room for AppKit's traffic lights; on Windows and Linux CSD it
/// provides dragging and the platform's caption buttons.
pub fn bare_strip(window: &Window, cx: &App) -> Div {
    let layout = caption_layout_for(window, cx);
    let strip = div().relative().h(px(STRIP_HEIGHT)).w_full().flex_none();
    attach_strip_chrome(strip, layout, theme::bg_app(), window)
}

/// Attaches platform window-drag handling and painted caption buttons to a
/// title strip div.
fn attach_strip_chrome(
    strip: Div,
    layout: CaptionLayout,
    backdrop: gpui_kit::Hsla,
    window: &Window,
) -> Div {
    match layout.style {
        CaptionStyle::None => strip,
        CaptionStyle::Windows => {
            // GPUI hides Windows' title bar, so the strip is where the window
            // is dragged from (and double-clicked to maximize). The menu
            // titles, the caption buttons and any child a caller adds that
            // takes a click (`.occlude()`) block it.
            strip
                .window_control_area(WindowControlArea::Drag)
                .child(deferred(windows_captions(layout, backdrop)))
        }
        CaptionStyle::Linux => {
            let window_id = window.window_handle().window_id();
            let strip = attach_linux_strip_drag(strip, window_id);
            strip.child(deferred(linux_captions(layout, backdrop)))
        }
    }
}

fn point_xy(position: gpui_kit::Point<gpui_kit::Pixels>) -> (f32, f32) {
    (f32::from(position.x), f32::from(position.y))
}

fn handle_linux_strip_move(
    window_id: WindowId,
    event: &MouseMoveEvent,
    window: &mut Window,
    cx: &mut App,
) {
    let left_pressed = event.pressed_button == Some(MouseButton::Left);
    let effect = update_strip_drag(cx, |drag| {
        drag.on_mouse_move(window_id, point_xy(event.position), left_pressed)
    });
    if effect == StripEffect::StartMove {
        window.start_window_move();
    }
}

fn attach_linux_strip_drag(strip: Div, window_id: WindowId) -> Div {
    strip
        .on_mouse_down(
            MouseButton::Left,
            move |event: &MouseDownEvent, window, cx| {
                let effect = update_strip_drag(cx, |drag| {
                    drag.on_left_down(
                        window_id,
                        point_xy(event.position),
                        event.click_count,
                        window.is_resizable(),
                        window.is_maximized(),
                        window.window_controls().maximize,
                    )
                });
                if effect == StripEffect::ToggleZoom {
                    window.zoom_window();
                }
            },
        )
        .on_mouse_up(MouseButton::Left, move |_, _, cx| {
            update_strip_drag(cx, |drag| drag.on_left_up(window_id));
        })
        .on_mouse_up_out(MouseButton::Left, move |_, _, cx| {
            update_strip_drag(cx, |drag| drag.on_left_up(window_id));
        })
        .on_mouse_down_out(move |_, _, cx| {
            update_strip_drag(cx, |drag| drag.on_mouse_down_out(window_id));
        })
        .on_mouse_move(move |event: &MouseMoveEvent, window, cx| {
            handle_linux_strip_move(window_id, event, window, cx);
        })
        .on_mouse_down(
            MouseButton::Right,
            move |event: &MouseDownEvent, window, cx| {
                let menu_supported = window.window_controls().window_menu;
                let effect =
                    update_strip_drag(cx, |drag| drag.on_right_down(window_id, menu_supported));
                if effect == StripEffect::ShowMenu {
                    window.show_window_menu(event.position);
                }
            },
        )
}

/// Windows' minimize, maximize (restore while maximized) and close, on
/// the strip's right edge: Windows draws them itself only with its own
/// title bar, which GPUI hides. Each is a `WindowControlArea`, so Windows
/// presses it (and offers Snap layouts on maximize) as its own.
fn windows_captions(layout: CaptionLayout, backdrop: gpui_kit::Hsla) -> Div {
    let maximized = layout.restore_glyph;
    let button =
        |id: &'static str, label: &'static str, path: &'static str, area: WindowControlArea| {
            let close = area == WindowControlArea::Close;
            div()
                .id(id)
                .debug_selector(|| id.into())
                .role(Role::Button)
                .aria_label(label)
                .group(id)
                .occlude()
                .window_control_area(area)
                .w(px(CAPTION_WIDTH))
                .h(px(STRIP_HEIGHT))
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .when(close && !maximized, |button| button.rounded_tr(px(7.0)))
                .hover(move |style| {
                    style.bg(if close {
                        theme::caption_close()
                    } else {
                        theme::bg_hover()
                    })
                })
                .child(
                    svg()
                        .path(path)
                        .flex_none()
                        .size(px(10.0))
                        .text_color(theme::text_secondary())
                        .when(close, |glyph| {
                            glyph.group_hover(id, |style| style.text_color(gpui_kit::white()))
                        }),
                )
        };
    let (max_label, max_icon) = if maximized {
        ("Restore window", "pwrroute/caption-restore.svg")
    } else {
        ("Maximize window", "pwrroute/caption-maximize.svg")
    };
    div()
        .absolute()
        .top_0()
        .right_0()
        .h(px(STRIP_HEIGHT))
        .bg(backdrop)
        .flex()
        .flex_none()
        .when(layout.show_minimize, |row| {
            row.child(button(
                "caption-minimize",
                "Minimize window",
                "pwrroute/caption-minimize.svg",
                WindowControlArea::Min,
            ))
        })
        .when(layout.show_maximize, |row| {
            row.child(button(
                "caption-maximize",
                max_label,
                max_icon,
                WindowControlArea::Max,
            ))
        })
        .when(layout.show_close, |row| {
            row.child(button(
                "caption-close",
                "Close window",
                "pwrroute/caption-close.svg",
                WindowControlArea::Close,
            ))
        })
}

/// Linux GNOME client-side caption buttons (design 1b): 24px circles, 6px
/// apart, 16px from the right edge, close hovering to the danger wash.
fn linux_captions(layout: CaptionLayout, backdrop: gpui_kit::Hsla) -> Div {
    #[derive(Clone, Copy)]
    enum Action {
        Minimize,
        Maximize,
        Close,
    }
    let button = |id: &'static str, label: &'static str, path: &'static str, action: Action| {
        let close = matches!(action, Action::Close);
        div()
            .id(id)
            .debug_selector(|| id.into())
            .role(Role::Button)
            .aria_label(label)
            .group(id)
            .occlude()
            .cursor_pointer()
            .size(px(LINUX_CAPTION_SIZE))
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .rounded_full()
            .bg(theme::bg_hover())
            .hover(move |style| {
                style.bg(if close {
                    theme::danger_soft()
                } else {
                    theme::bg_hover_strong()
                })
            })
            .on_mouse_down(MouseButton::Left, |_, window, cx| {
                window.prevent_default();
                cx.stop_propagation();
            })
            .on_mouse_down(MouseButton::Right, |_, _, cx| {
                cx.stop_propagation();
            })
            .on_click(move |_, window, cx| {
                cx.stop_propagation();
                match action {
                    Action::Minimize => {
                        if window.is_minimizable() && window.window_controls().minimize {
                            window.minimize_window();
                        }
                    }
                    Action::Maximize => {
                        if (window.is_resizable() || window.is_maximized())
                            && window.window_controls().maximize
                        {
                            window.zoom_window();
                        }
                    }
                    Action::Close => crate::app_menu::close_window(window, cx),
                }
            })
            .child(
                svg()
                    .path(path)
                    .flex_none()
                    .size(px(10.0))
                    .text_color(theme::text_secondary())
                    .group_hover(id, move |style| {
                        style.text_color(if close {
                            theme::danger_text()
                        } else {
                            theme::text_primary()
                        })
                    }),
            )
    };
    let (max_label, max_icon) = if layout.restore_glyph {
        ("Restore window", "pwrroute/caption-restore.svg")
    } else {
        ("Maximize window", "pwrroute/caption-maximize.svg")
    };
    div()
        .absolute()
        .top_0()
        .right_0()
        .h(px(STRIP_HEIGHT))
        .pl(px(8.0))
        .pr(px(LINUX_CAPTION_INSET))
        .bg(backdrop)
        .flex()
        .flex_none()
        .items_center()
        .gap(px(LINUX_CAPTION_GAP))
        .when(layout.show_minimize, |row| {
            row.child(button(
                "caption-minimize",
                "Minimize window",
                "pwrroute/caption-minimize.svg",
                Action::Minimize,
            ))
        })
        .when(layout.show_maximize, |row| {
            row.child(button(
                "caption-maximize",
                max_label,
                max_icon,
                Action::Maximize,
            ))
        })
        .when(layout.show_close, |row| {
            row.child(button(
                "caption-close",
                "Close window",
                "pwrroute/caption-close.svg",
                Action::Close,
            ))
        })
}

/// Wraps a titled window's root element with Linux client-side window chrome:
/// the 1px `--border-strong` square edge hairline (dropped on tiled edges and
/// when maximized, design 1b) and invisible 4px edge / 8px corner resize
/// handles. On macOS, Windows, and Linux server-side decorations this returns
/// `content` unchanged with zero extra nesting.
pub fn window_frame(content: impl IntoElement, window: &Window, cx: &App) -> AnyElement {
    let chrome = current(cx);
    let overridden = is_overridden(cx);
    let decorations = window.window_decorations();
    let is_maximized = window.is_maximized();
    let linux_csd = client_tiling(chrome, overridden, decorations, is_maximized).is_some();
    if !linux_csd {
        return content.into_any_element();
    }
    let edges = frame_edges(chrome, overridden, decorations, is_maximized);
    let handles = resize_edges(
        chrome,
        overridden,
        decorations,
        window.is_resizable(),
        is_maximized,
    );
    let window_id = window.window_handle().window_id();
    let overlay = (edges.any() || !handles.is_empty()).then(|| {
        let border = edges.any().then(|| {
            let hairline = gpui_kit::px(1.0);
            div()
                .debug_selector(|| WINDOW_BORDER_ID.into())
                .absolute()
                .inset_0()
                .border_color(theme::border_strong())
                .when(edges.top, |b| b.border_t(hairline))
                .when(edges.bottom, |b| b.border_b(hairline))
                .when(edges.left, |b| b.border_l(hairline))
                .when(edges.right, |b| b.border_r(hairline))
        });
        // Defer at higher priority than priority-0 captions, menus and modal
        // scrims so the 1px hairline is never painted over by the caption
        // backdrop and the 4px/8px resize handles always win edge hit-testing.
        deferred(
            div()
                .absolute()
                .inset_0()
                .children(border)
                .children(handles.into_iter().map(resize_handle)),
        )
        .with_priority(FRAME_OVERLAY_PRIORITY)
    });
    div()
        .relative()
        .size_full()
        // Continue tracking a pending title-strip drag even if a fast downward
        // swipe leaves the 40px strip before the threshold is crossed.
        .on_mouse_move(move |event: &MouseMoveEvent, window, cx| {
            handle_linux_strip_move(window_id, event, window, cx);
        })
        .on_mouse_up(MouseButton::Left, move |_, _, cx| {
            update_strip_drag(cx, |drag| drag.on_left_up(window_id));
        })
        .child(content)
        .children(overlay)
        .into_any_element()
}

fn cursor_style_for_resize_edge(edge: ResizeEdge) -> CursorStyle {
    match edge {
        ResizeEdge::Top | ResizeEdge::Bottom => CursorStyle::ResizeUpDown,
        ResizeEdge::Left | ResizeEdge::Right => CursorStyle::ResizeLeftRight,
        ResizeEdge::TopLeft | ResizeEdge::BottomRight => CursorStyle::ResizeUpLeftDownRight,
        ResizeEdge::TopRight | ResizeEdge::BottomLeft => CursorStyle::ResizeUpRightDownLeft,
    }
}

fn resize_handle(edge: ResizeEdge) -> Div {
    let band = gpui_kit::px(RESIZE_EDGE_BAND);
    let corner = gpui_kit::px(RESIZE_CORNER_SIZE);
    let base = div()
        .absolute()
        .block_mouse_except_scroll()
        .cursor(cursor_style_for_resize_edge(edge))
        .on_mouse_down(MouseButton::Left, move |_, window, cx| {
            if window.is_resizable() {
                cx.stop_propagation();
                window.start_window_resize(edge);
            }
        });
    match edge {
        ResizeEdge::Top => base.top_0().left_0().right_0().h(band),
        ResizeEdge::Bottom => base.bottom_0().left_0().right_0().h(band),
        ResizeEdge::Left => base.top_0().bottom_0().left_0().w(band),
        ResizeEdge::Right => base.top_0().bottom_0().right_0().w(band),
        ResizeEdge::TopLeft => base.top_0().left_0().size(corner),
        ResizeEdge::TopRight => base.top_0().right_0().size(corner),
        ResizeEdge::BottomLeft => base.bottom_0().left_0().size(corner),
        ResizeEdge::BottomRight => base.bottom_0().right_0().size(corner),
    }
}

/// The nav rail's width, and its width as icons (`app::Layout`).
pub const RAIL_WIDTH: f32 = 196.0;
pub const RAIL_COMPACT: f32 = 56.0;

/// `.rail-item`; `.on` when `selected`; the icon alone when `compact`.
fn rail_item(
    id: &'static str,
    icon_path: &'static str,
    label: &'static str,
    selected: bool,
    trailing: Option<AnyElement>,
    compact: bool,
) -> Stateful<Div> {
    let (foreground, icon_color) = if selected {
        (theme::accent_bright(), theme::accent())
    } else {
        (theme::text_secondary(), theme::text_muted())
    };
    // A Tab stop; its 1px edge is the focus ring's, out of the design's
    // 8/10 padding.
    keyboard_control(div(), false)
        .id(id)
        .debug_selector(|| id.into())
        .role(Role::Button)
        .aria_label(label)
        .aria_selected(selected)
        .relative()
        .flex()
        .items_center()
        .gap(px(9.0))
        .px(px(9.0))
        .py(px(7.0))
        .border_1()
        .border_color(theme::transparent())
        .rounded(px(7.0))
        .cursor_pointer()
        .when(!selected, |item| {
            item.hover(|style| style.bg(theme::bg_hover()))
        })
        .when(selected, |item| {
            // `.rail-item.on::before`: the 3px bar on the rail's edge.
            item.bg(theme::bg_row_active()).child(
                div()
                    .absolute()
                    .left(px(-10.0))
                    .top(px(7.0))
                    .bottom(px(7.0))
                    .w(px(3.0))
                    .rounded_r(px(2.0))
                    .bg(theme::accent()),
            )
        })
        .child(icon(icon_path, 15.0, icon_color))
        .map(|item| {
            if compact {
                // The icon alone, named by its tooltip and its label.
                item.justify_center()
                    .tooltip(crate::overview::tip(label, None))
            } else {
                item.child(text(label, 13.0, 500.0, foreground))
                    .when_some(trailing, |item, trailing| {
                        item.child(div().ml_auto().child(trailing))
                    })
            }
        })
}

/// The section a rail item opens.
fn section(
    app: &PwrRoute,
    cx: &mut Context<'_, PwrRoute>,
    screen: Screen,
    trailing: Option<AnyElement>,
    compact: bool,
) -> Stateful<Div> {
    let (id, icon_path) = match screen {
        Screen::Overview => ("nav-overview", "pwrroute/map.svg"),
        Screen::Rules => ("nav-rules", "pwrroute/rules.svg"),
        Screen::TestLink => ("nav-test", "pwrroute/test.svg"),
        Screen::Activity => ("nav-activity", "pwrroute/activity.svg"),
    };
    rail_item(
        id,
        icon_path,
        screen.label(),
        app.screen == screen,
        trailing,
        compact,
    )
    .map(crate::accessibility::clickable)
    .on_click(cx.listener(move |this, _, window, cx| this.navigate(screen, window, cx)))
}

/// The foot's Reload and Overwrite, under the status, while the file
/// changed on disk under unsaved edits: Reload drops the edits and reads
/// the file; Overwrite writes them over it.
fn changed_actions(cx: &mut Context<'_, PwrRoute>) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(6.0))
        .child(
            button("Reload", ButtonKind::Default, true)
                .id(RELOAD_ID)
                .debug_selector(|| RELOAD_ID.into())
                .on_click(cx.listener(|this, _, _, cx| this.reload_rules(cx))),
        )
        .child(
            button("Overwrite", ButtonKind::Danger, true)
                .id(OVERWRITE_ID)
                .debug_selector(|| OVERWRITE_ID.into())
                .on_click(cx.listener(|this, _, _, cx| this.overwrite_rules(cx))),
        )
}

/// The rail foot's second line: what was last read or written. A config
/// in charge that loaded says when it was (re)loaded; else `rules.json`
/// when it was saved. Anything the store has to say about an edit
/// (unsaved, saving, a failed save, a change on disk) wins.
pub fn foot_label(app: &PwrRoute, status: &Status) -> String {
    use crate::local_time::clock;
    use crate::rules_store::Status as Store;
    match (app.store.status(), &app.config) {
        (Store::Saved { .. }, Some(config))
            if config.problem.is_none() && status.config_error.is_none() =>
        {
            // The router reloads the file soon after it changes; this
            // window read it when it opened, or when the source changed.
            let reloaded = config.modified.map_or(app.config_loaded, |modified| {
                modified.max(app.config_loaded)
            });
            format!("reloaded {}", clock(reloaded))
        }
        (Store::Saved { at: Some(at) }, _) => format!("rules.json \u{00b7} saved {}", clock(*at)),
        _ => app.store.status_label(),
    }
}

/// The element id of the rail foot's sync line.
pub const SYNC_LINE_ID: &str = "rail-sync";

/// Sync's line under the routing state (design: Synced Rules 3a): mono and
/// lower case like its neighbours, quiet when all is well, a click to
/// Settings › Cloud Sync.
fn sync_line(line: &crate::sync::Line, cx: &mut Context<'_, PwrRoute>) -> AnyElement {
    let color = match line.tone {
        crate::sync::Tone::Quiet => theme::text_subtle(),
        crate::sync::Tone::Warn => theme::status_warning(),
        crate::sync::Tone::Bad => theme::status_error(),
    };
    div()
        .id(SYNC_LINE_ID)
        .debug_selector(|| SYNC_LINE_ID.into())
        .cursor_pointer()
        .font_family(theme::mono_family(500.0))
        .font_weight(theme::weight(500.0))
        .text_size(px(10.5))
        .line_height(px(14.7))
        .text_color(color)
        .hover(|style| style.text_color(theme::text_secondary()))
        .child(line.text.clone())
        .on_click(cx.listener(|_, _, _, cx| {
            cx.defer(|cx| crate::settings::open(cx, Some(crate::settings::Pane::Sync)));
        }))
        .into_any_element()
}

/// Which build this is, at the foot of the rail (design: Build Identity).
/// A release is one muted line; a dev build is a block under a hairline:
/// "Dev build" with the version, then the checkout, branch and commit, each
/// a click to copy its full value, and a button that copies them all.
fn build_block(app: &PwrRoute, cx: &mut Context<'_, PwrRoute>) -> AnyElement {
    let build = &app.build;
    let copied = app.build_copied.map(|(part, _)| part);
    if build.is_release() {
        return div()
            .id(BUILD_ALL_ID)
            .aria_label("Copy build information")
            .debug_selector(|| BUILD_ALL_ID.into())
            .cursor_pointer()
            .child(
                mono(
                    if copied == Some(Part::All) {
                        "Copied".to_owned()
                    } else {
                        build.release_line()
                    },
                    10.5,
                    500.0,
                    if copied == Some(Part::All) {
                        theme::success_text()
                    } else {
                        theme::text_subtle()
                    },
                )
                .hover(|style| style.text_color(theme::text_primary())),
            )
            .tooltip(crate::overview::tip(
                "Click to copy the version and commit",
                build.commit.clone(),
            ))
            .map(crate::accessibility::clickable)
            .on_click(cx.listener(|this, _, _, cx| this.copy_build(Part::All, cx)))
            .into_any_element();
    }
    let header = div()
        .flex()
        .items_center()
        .gap(px(6.0))
        .h(px(20.0))
        .pb(px(2.0))
        .child(tracked("Dev build", 9.5, 600.0, 0.12, theme::warn_text()))
        .child(mono(
            build.version_and_profile(),
            10.5,
            500.0,
            theme::text_subtle(),
        ))
        .child(
            div()
                .id(BUILD_ALL_ID)
                .aria_label("Copy build information")
                .debug_selector(|| BUILD_ALL_ID.into())
                .ml_auto()
                .size(px(20.0))
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .rounded(px(5.0))
                .border_1()
                .border_color(theme::transparent())
                .cursor_pointer()
                .hover(|style| {
                    style
                        .bg(theme::bg_hover())
                        .border_color(theme::border_subtle())
                })
                .child(if copied == Some(Part::All) {
                    icon("pwrroute/check.svg", 12.0, theme::success_text())
                } else {
                    icon("pwrroute/copy.svg", 12.0, theme::text_muted())
                })
                .tooltip(crate::overview::tip(
                    "Copy the version, checkout, branch and commit",
                    None,
                ))
                .map(crate::accessibility::clickable)
                .on_click(cx.listener(|this, _, _, cx| this.copy_build(Part::All, cx))),
        );
    let checkout = build
        .checkout_label(app.home.as_deref(), CHECKOUT_FITS)
        .map(|label| {
            build_row(
                BUILD_CHECKOUT_ID,
                Part::Checkout,
                "pwrroute/folder.svg",
                value(label, theme::text_secondary()),
                (
                    "Click to copy the checkout\u{2019}s path",
                    build.checkout.clone(),
                ),
                app,
                cx,
            )
        });
    let branch = match &build.branch {
        Some(branch) => build_row(
            BUILD_BRANCH_ID,
            Part::Branch,
            "pwrroute/branch.svg",
            value(branch.clone(), theme::text_secondary()),
            ("Click to copy the branch", Some(branch.clone())),
            app,
            cx,
        ),
        // Nothing to copy: the commit below names it.
        None => build_row(
            BUILD_BRANCH_ID,
            Part::Branch,
            "pwrroute/branch.svg",
            value("detached HEAD", theme::text_subtle()),
            ("Built from a detached HEAD: the commit names it", None),
            app,
            cx,
        ),
    };
    let commit = build.short_commit().map(|short| {
        let after = if build.dirty {
            value("+ changes", theme::warn_text())
        } else {
            value(
                build.subject.clone().unwrap_or_default(),
                theme::text_subtle(),
            )
        };
        let mut source = build.commit.clone().unwrap_or_default();
        if let Some(line) = build.commit_line() {
            source.push('\n');
            source.push_str(&line);
        }
        if let Some(line) = build.changes_line() {
            source.push('\n');
            source.push_str(&line);
        }
        build_row(
            BUILD_COMMIT_ID,
            Part::Commit,
            "pwrroute/commit.svg",
            div()
                .flex()
                .items_center()
                .gap(px(6.0))
                .min_w_0()
                .child(mono(short.to_owned(), 10.5, 500.0, theme::text_secondary()))
                .child(after.flex_1())
                .into_any_element(),
            ("Click to copy the commit", Some(source)),
            app,
            cx,
        )
    });
    div()
        .mt(px(4.0))
        .pt(px(10.0))
        .border_t_1()
        .border_color(theme::border_faint())
        .flex()
        .flex_col()
        .gap(px(2.0))
        .child(header)
        .children(checkout)
        .child(branch)
        .children(commit)
        .into_any_element()
}

/// A row's value: mono 10.5, cut with an ellipsis.
fn value(content: impl Into<gpui_kit::SharedString>, color: gpui_kit::Hsla) -> Div {
    one_line(content, theme::mono_family(500.0), 500.0, 10.5, 14.0, color).min_w_0()
}

/// One row of the build block: the glyph, the value, and on hover the copy
/// glyph (a check and "Copied" once clicked). The whole row is the target;
/// a part with nothing to copy (a detached HEAD's branch) is only shown.
fn build_row(
    id: &'static str,
    part: Part,
    glyph: &'static str,
    content: impl gpui_kit::IntoElement,
    (tip, source): (&'static str, Option<String>),
    app: &PwrRoute,
    cx: &mut Context<'_, PwrRoute>,
) -> AnyElement {
    let copyable = app.build.copy_text(part).is_some();
    let done = app.build_copied.is_some_and(|(copied, _)| copied == part);
    let row = div()
        .id(id)
        .debug_selector(|| id.into())
        .group(id)
        .flex()
        .items_center()
        .gap(px(6.0))
        .h(px(20.0))
        .mx(px(-6.0))
        .px(px(6.0))
        .rounded(px(5.0))
        .min_w_0()
        .child(icon(glyph, 11.0, theme::text_subtle()))
        .child(div().flex_1().min_w_0().child(content))
        .tooltip(crate::overview::tip(tip, source));
    if !copyable {
        return row.into_any_element();
    }
    row.cursor_pointer()
        .hover(|style| style.bg(theme::bg_hover()))
        .child(if done {
            div()
                .flex()
                .flex_none()
                .items_center()
                .gap(px(4.0))
                .child(text("Copied", 9.5, 600.0, theme::success_text()))
                .child(icon("pwrroute/check.svg", 11.0, theme::success_text()))
                .into_any_element()
        } else {
            svg()
                .path("pwrroute/copy.svg")
                .flex_none()
                .size(px(11.0))
                .text_color(theme::transparent())
                .group_hover(id, |style| style.text_color(theme::text_muted()))
                .into_any_element()
        })
        .map(crate::accessibility::clickable)
        .on_click(cx.listener(move |this, _, _, cx| this.copy_build(part, cx)))
        .into_any_element()
}

/// `.rail`: the sections, Settings, and the routing state at the foot.
/// `compact` draws it as icons, with the foot's routing line as its dot;
/// `app::Layout` keeps it full while the foot asks to Reload or Overwrite
/// `rules.json`.
pub fn nav_rail(
    app: &PwrRoute,
    status: &Status,
    compact: bool,
    cx: &mut Context<'_, PwrRoute>,
) -> Div {
    let count = |label: String| mono(label, 10.5, 600.0, theme::text_subtle()).into_any_element();
    // Rewrites plus rules plus the config's, across both sources; a config
    // that did not load is a warning dot instead.
    let rules_count = app.rewrites.len()
        + app.handlers.len()
        + app
            .config
            .as_ref()
            .map_or(0, |config| config.rewrites.len() + config.handlers.len());
    let rules_trailing = if app.config.is_some() && status.config_error.is_some() {
        Some(
            div()
                .ml_auto()
                .mr(px(6.0))
                .child(theme::dot(theme::status_warning()))
                .into_any_element(),
        )
    } else if app.store.draft_changed() {
        // A draft with unsaved changes (design: Rule Drafts 1), whichever
        // screen is in front.
        Some(
            div()
                .id("nav-rules-unsaved")
                .debug_selector(|| "nav-rules-unsaved".into())
                .ml_auto()
                .flex()
                .items_center()
                .gap(px(6.0))
                .child(theme::dot(theme::status_warning()))
                .children((rules_count > 0).then(|| count(rules_count.to_string())))
                .into_any_element(),
        )
    } else {
        (rules_count > 0).then(|| count(rules_count.to_string()))
    };
    let (dot, line) = routing_line(status);
    if compact {
        let warning =
            (app.config.is_some() && status.config_error.is_some()) || app.store.draft_changed();
        return compact_rail(app, warning, dot, line, cx);
    }
    let foot = div()
        .flex()
        .flex_col()
        .gap(px(6.0))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(6.0))
                .child(theme::dot(dot))
                // `.rail-foot .st` loses to the later `.st` rule in the
                // stylesheet, so this line is sans 11px.
                .child(text(line, 11.0, 500.0, theme::text_secondary())),
        )
        .child(
            div()
                .font_family(theme::mono_family(500.0))
                .font_weight(theme::weight(500.0))
                .text_size(px(10.5))
                .line_height(px(14.7))
                .text_color(if app.store.changed_on_disk() {
                    theme::status_error()
                } else {
                    theme::text_subtle()
                })
                .child(foot_label(app, status)),
        )
        .children(app.store.changed_on_disk().then(|| changed_actions(cx)))
        .children(app.sync_line.as_ref().map(|line| sync_line(line, cx)))
        .child(build_block(app, cx));
    div()
        .on_children_prepainted(e2e::regions(&[
            "rail.overview",
            "rail.rules",
            "rail.test",
            "rail.activity",
            "rail.settingsHeading",
            "rail.openSettings",
            "rail.foot",
        ]))
        .w(px(RAIL_WIDTH))
        .flex_none()
        .flex()
        .flex_col()
        .gap(px(2.0))
        .pt(px(10.0))
        .px(px(10.0))
        .pb(px(12.0))
        .bg(theme::bg_sidebar())
        .border_r_1()
        .border_color(theme::border_subtle())
        .child(section(app, cx, Screen::Overview, None, false))
        .child(section(app, cx, Screen::Rules, rules_trailing, false))
        .child(section(app, cx, Screen::TestLink, None, false))
        .child(section(
            app,
            cx,
            Screen::Activity,
            // Held links that wait say so first (design: Incoming Links
            // 3b), in Hold's blue.
            if status.held > 0 {
                Some(
                    div()
                        .px(px(6.0))
                        .py(px(1.0))
                        .rounded(px(4.0))
                        .bg(theme::info_soft())
                        .child(mono(
                            format!("{} held", status.held),
                            10.5,
                            600.0,
                            theme::info_text(),
                        ))
                        .into_any_element(),
                )
            } else {
                app.activity.today.compact().map(count)
            },
            false,
        ))
        .child(div().mt(px(10.0)).mx(px(8.0)).mb(px(4.0)).child(tracked(
            "Settings",
            10.5,
            600.0,
            0.09,
            theme::text_subtle(),
        )))
        .child(
            rail_item(
                OPEN_SETTINGS_ID,
                "pwrroute/settings.svg",
                "Open Settings\u{2026}",
                false,
                Some(key_cap(current(cx).settings_key()).into_any_element()),
                false,
            )
            .map(crate::accessibility::clickable)
            .on_click(|_, _, cx| crate::settings::open(cx, None)),
        )
        .child(div().mt_auto().pt(px(10.0)).px(px(8.0)).child(foot))
}

/// The rail as icons. The counts go (Rules keeps its warning as a dot on
/// the icon's corner) and the foot is the routing dot, its line in the
/// tooltip; the build is in Settings › About.
fn compact_rail(
    app: &PwrRoute,
    rules_warning: bool,
    dot: gpui_kit::Hsla,
    line: String,
    cx: &mut Context<'_, PwrRoute>,
) -> Div {
    div()
        .on_children_prepainted(e2e::regions(&[
            "rail.overview",
            "rail.rules",
            "rail.test",
            "rail.activity",
            "rail.settingsHeading",
            "rail.openSettings",
            "rail.foot",
        ]))
        .w(px(RAIL_COMPACT))
        .flex_none()
        .flex()
        .flex_col()
        .gap(px(2.0))
        .pt(px(10.0))
        .px(px(10.0))
        .pb(px(12.0))
        .bg(theme::bg_sidebar())
        .border_r_1()
        .border_color(theme::border_subtle())
        .child(section(app, cx, Screen::Overview, None, true))
        .child(
            section(app, cx, Screen::Rules, None, true).when(rules_warning, |item| {
                item.child(
                    div()
                        .absolute()
                        .top(px(5.0))
                        .right(px(6.0))
                        .child(theme::dot(theme::status_warning())),
                )
            }),
        )
        .child(section(app, cx, Screen::TestLink, None, true))
        .child(section(app, cx, Screen::Activity, None, true))
        // "Settings" as a rule: a heading does not fit.
        .child(
            div()
                .mt(px(10.0))
                .mb(px(6.0))
                .mx(px(6.0))
                .h(px(1.0))
                .bg(theme::border_subtle()),
        )
        .child(
            rail_item(
                OPEN_SETTINGS_ID,
                "pwrroute/settings.svg",
                "Open Settings\u{2026}",
                false,
                None,
                true,
            )
            .on_click(|_, _, cx| crate::settings::open(cx, None)),
        )
        .child(
            div()
                .id("rail-foot-dot")
                .mt_auto()
                .flex()
                .justify_center()
                .py(px(6.0))
                .tooltip(crate::overview::tip(line, None))
                .child(theme::dot(dot)),
        )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::overview_model::Pause;

    /// The rail foot names each routing state in its own words and tone.
    #[test]
    fn routing_line_names_each_state() {
        let with = |change: &dyn Fn(&mut Status)| {
            let mut status = Status::routing();
            change(&mut status);
            routing_line(&status)
        };
        assert_eq!(with(&|_| {}), (theme::status_ok(), "routing".to_owned()));
        assert_eq!(
            with(&|status| status.default = DefaultState::Unknown),
            (
                theme::status_suspended(),
                "can't tell the default browser".to_owned()
            )
        );
        assert_eq!(
            with(&|status| status.default = DefaultState::Other("Safari".into())),
            (
                theme::status_warning(),
                "not the default browser".to_owned()
            )
        );
        assert_eq!(
            with(&|status| {
                status.paused = Some(Pause {
                    name: "Google Chrome".into(),
                    display: "Google Chrome \u{00b7} Personal".into(),
                });
            }),
            (
                theme::status_warning(),
                "paused \u{00b7} Google Chrome".to_owned()
            )
        );
        assert_eq!(
            with(&|status| {
                status.config_error = Some(ConfigTrouble::ReloadFailed("x".into()));
            }),
            (
                theme::status_warning(),
                "routing \u{00b7} config didn't reload".to_owned()
            )
        );
        assert_eq!(
            with(&|status| {
                status.config_error = Some(ConfigTrouble::NotLoaded("x".into()));
            }),
            (
                theme::status_error(),
                "routing \u{00b7} config didn't load".to_owned()
            )
        );
    }

    /// The source chip follows the router's word on the config and the
    /// order as written; without a config, what rules.json holds.
    #[test]
    fn the_source_chip_follows_the_router_and_the_saved_precedence() {
        let source = Source {
            config: Some("~/.finicky.ts"),
            trouble: None,
            rules_first: false,
            exists: true,
            rewrites: 1,
            rules: 3,
        };
        let label = |source: Source<'_>| source_label(source).0;
        assert_eq!(label(source), "~/.finicky.ts \u{00b7} runs first");
        assert_eq!(
            label(Source {
                rules_first: true,
                ..source
            }),
            "~/.finicky.ts \u{00b7} after your rules"
        );
        let stale = ConfigTrouble::ReloadFailed("x".into());
        assert_eq!(
            source_label(Source {
                trouble: Some(&stale),
                rules_first: true,
                ..source
            }),
            (
                "~/.finicky.ts \u{00b7} didn't reload".to_owned(),
                theme::status_warning()
            )
        );
        let broken = ConfigTrouble::NotLoaded("x".into());
        assert_eq!(
            source_label(Source {
                trouble: Some(&broken),
                ..source
            }),
            (
                "~/.finicky.ts \u{00b7} didn't load".to_owned(),
                theme::status_error()
            )
        );
        let alone = Source {
            config: None,
            ..source
        };
        assert_eq!(
            label(alone),
            "rules.json \u{00b7} 1 rewrite \u{00b7} 3 rules"
        );
        assert_eq!(
            label(Source {
                rewrites: 0,
                rules: 0,
                ..alone
            }),
            "rules.json \u{00b7} no rules yet"
        );
        assert_eq!(
            label(Source {
                exists: false,
                ..alone
            }),
            "no rules.json yet"
        );
    }

    /// `window_options` guarantees every titled window shares transparent
    /// titlebar chrome, unzoomed macOS traffic lights, and Linux CSD.
    #[gpui_kit::test]
    fn window_options_are_consistent_even_when_zoomed(cx: &mut gpui_kit::TestAppContext) {
        let prev = crate::theme::zoom();
        crate::theme::set_zoom(2.0);
        let options = cx.update(|cx| {
            window_options(
                WindowSpec::new("Test Window", (680.0, 320.0))
                    .min((480.0, 260.0))
                    .resizable(false),
                cx,
            )
        });
        crate::theme::set_zoom(prev);

        let titlebar = options.titlebar.expect("titled window must set titlebar");
        assert_eq!(titlebar.title.as_deref(), Some("Test Window"));
        assert!(titlebar.appears_transparent);
        assert_eq!(
            titlebar.traffic_light_position,
            Some(point(
                gpui_kit::px(TRAFFIC_LIGHTS.0),
                gpui_kit::px(TRAFFIC_LIGHTS.1),
            ))
        );
        assert_eq!(options.window_decorations, Some(WindowDecorations::Client));
        assert_eq!(options.app_id.as_deref(), Some("pwrroute"));
        assert!(!options.is_resizable);
        assert!(options.is_minimizable);
    }

    /// Structural contract: every `open_window` call in `crates/pwrroute-app/src`
    /// goes through `chrome::window_options` (except the macOS borderless tray
    /// popover in `tray/dropdown.rs`), and every titled window's `Render` wraps
    /// its root in `chrome::window_frame` and draws `chrome::strip`,
    /// `chrome::title_strip`, `aux_window::strip`, or `chrome::bare_strip`.
    #[test]
    fn every_titled_window_uses_unified_chrome_and_frame() {
        fn collect_rs(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
            for entry in std::fs::read_dir(dir).expect("read src dir") {
                let path = entry.expect("dir entry").path();
                if path.is_dir() {
                    collect_rs(&path, out);
                } else if path.extension().and_then(|s| s.to_str()) == Some("rs") {
                    out.push(path);
                }
            }
        }
        let src_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut files = Vec::new();
        collect_rs(&src_dir, &mut files);
        files.sort();

        fn prod_source(text: &str) -> &str {
            let mut cut = text.len();
            let mut offset = 0;
            while let Some(pos) = text[offset..].find("\n#[cfg(test)]\nmod ") {
                let start = offset + pos;
                let line_end = text[start + 1..]
                    .find('\n')
                    .map_or(text.len(), |i| start + 1 + i);
                let next_line_end = text[line_end + 1..]
                    .find('\n')
                    .map_or(text.len(), |i| line_end + 1 + i);
                if text[line_end + 1..next_line_end].contains('{') {
                    cut = start;
                    break;
                }
                offset = next_line_end;
            }
            &text[..cut]
        }

        let mut openers = Vec::new();
        for file in &files {
            let rel = file
                .strip_prefix(&src_dir)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/");
            if rel == "tests.rs" || rel.ends_with("/tests.rs") {
                continue;
            }
            let text = std::fs::read_to_string(file).expect("read source");
            let prod = prod_source(&text);
            if prod.contains(".open_window(") {
                openers.push(rel.clone());
                if rel == "tray/dropdown.rs" {
                    // macOS-only borderless tray PopUp card (titlebar: None).
                    assert!(
                        prod.contains("titlebar: None") && prod.contains("WindowKind::PopUp"),
                        "{rel} is only exempt from window_options as a titlebar-less PopUp"
                    );
                } else {
                    assert!(
                        prod.contains("window_options("),
                        "{rel} calls open_window without chrome::window_options"
                    );
                    assert!(
                        !prod.contains("WindowDecorations::Server"),
                        "{rel} must not force WindowDecorations::Server"
                    );
                }
            }
        }
        assert_eq!(
            openers,
            vec![
                "aux_window.rs",
                "first_run.rs",
                "importer_view.rs",
                "main.rs",
                "mcp.rs",
                "onboarding.rs",
                "settings/mod.rs",
                "tray/dropdown.rs",
            ],
            "update this contract test if a new window creator is added"
        );

        let titled_views = [
            "app.rs",
            "settings/mod.rs",
            "doc_window.rs",
            "logs_window.rs",
            "importer_view.rs",
            "first_run.rs",
            "onboarding.rs",
            "mcp.rs",
        ];
        for rel in titled_views {
            let text = std::fs::read_to_string(src_dir.join(rel)).expect("read view");
            let prod = prod_source(&text);
            assert!(
                prod.contains("window_frame("),
                "{rel} must wrap its root in chrome::window_frame for Linux CSD"
            );
            let has_strip = prod.contains("chrome::strip(")
                || prod.contains("chrome::title_strip(")
                || prod.contains("aux_window::strip(")
                || prod.contains("chrome::bare_strip(");
            assert!(
                has_strip,
                "{rel} must draw a shared chrome title strip (strip/title_strip/bare_strip)"
            );
        }
    }

    mod props {
        use super::*;
        use proptest::prelude::*;

        fn arb_chrome() -> impl Strategy<Value = Chrome> {
            prop_oneof![
                Just(Chrome::Mac),
                Just(Chrome::Windows),
                Just(Chrome::Linux),
            ]
        }

        fn arb_style() -> impl Strategy<Value = CaptionStyle> {
            prop_oneof![
                Just(CaptionStyle::None),
                Just(CaptionStyle::Windows),
                Just(CaptionStyle::Linux),
            ]
        }

        fn arb_tiling() -> impl Strategy<Value = Tiling> {
            (any::<bool>(), any::<bool>(), any::<bool>(), any::<bool>()).prop_map(
                |(top, left, right, bottom)| Tiling {
                    top,
                    left,
                    right,
                    bottom,
                },
            )
        }

        fn arb_decorations() -> impl Strategy<Value = Decorations> {
            prop_oneof![
                Just(Decorations::Server),
                arb_tiling().prop_map(|tiling| Decorations::Client { tiling }),
            ]
        }

        #[derive(Clone, Copy, Debug)]
        enum StripCmd {
            LeftDown {
                win: u64,
                pos: (f32, f32),
                clicks: usize,
                resizable: bool,
                maximized: bool,
                platform_maximize: bool,
            },
            LeftUp(u64),
            MouseDownOut(u64),
            MouseMove {
                win: u64,
                pos: (f32, f32),
                left_pressed: bool,
            },
            RightDown {
                win: u64,
                menu_supported: bool,
            },
        }

        fn arb_pos() -> impl Strategy<Value = (f32, f32)> {
            // Keep coordinates small enough that both sub-threshold jitter
            // (< 4px) and real drags (>= 4px) happen frequently.
            (0i16..=20, 0i16..=20).prop_map(|(x, y)| (f32::from(x), f32::from(y)))
        }

        fn arb_cmd() -> impl Strategy<Value = StripCmd> {
            prop_oneof![
                (
                    1u64..=3,
                    arb_pos(),
                    0usize..=4,
                    any::<bool>(),
                    any::<bool>(),
                    any::<bool>(),
                )
                    .prop_map(
                        |(win, pos, clicks, resizable, maximized, platform_maximize)| {
                            StripCmd::LeftDown {
                                win,
                                pos,
                                clicks,
                                resizable,
                                maximized,
                                platform_maximize,
                            }
                        }
                    ),
                (1u64..=3).prop_map(StripCmd::LeftUp),
                (1u64..=3).prop_map(StripCmd::MouseDownOut),
                (1u64..=3, arb_pos(), any::<bool>()).prop_map(|(win, pos, left_pressed)| {
                    StripCmd::MouseMove {
                        win,
                        pos,
                        left_pressed,
                    }
                }),
                (1u64..=3, any::<bool>()).prop_map(|(win, menu_supported)| StripCmd::RightDown {
                    win,
                    menu_supported,
                }),
            ]
        }

        proptest! {
            #[test]
            fn caption_layout_respects_capabilities_and_clearance(
                style in arb_style(),
                is_minimizable in any::<bool>(),
                is_resizable in any::<bool>(),
                is_maximized in any::<bool>(),
                platform_minimize in any::<bool>(),
                platform_maximize in any::<bool>(),
            ) {
                let layout = caption_layout(CaptionSpec {
                    style,
                    is_minimizable,
                    is_resizable,
                    is_maximized,
                    platform_minimize,
                    platform_maximize,
                });
                match style {
                    CaptionStyle::None => {
                        prop_assert!(!layout.has_captions());
                        prop_assert_eq!(layout.button_count(), 0);
                        prop_assert!(!layout.show_close);
                        prop_assert!(!layout.show_minimize);
                        prop_assert!(!layout.show_maximize);
                        prop_assert_eq!(layout.right_reserve, 16.0);
                    }
                    CaptionStyle::Windows => {
                        prop_assert!(layout.has_captions());
                        prop_assert!(layout.show_close);
                        prop_assert_eq!(layout.show_minimize, is_minimizable);
                        prop_assert_eq!(layout.show_maximize, is_resizable);
                        prop_assert_eq!(layout.restore_glyph, is_maximized);
                        let buttons_w = layout.button_count() as f32 * CAPTION_WIDTH;
                        prop_assert!(layout.right_reserve >= buttons_w + 12.0);
                        if layout.button_count() == 3 {
                            prop_assert_eq!(layout.right_reserve, CAPTIONS_RESERVE);
                        }
                    }
                    CaptionStyle::Linux => {
                        prop_assert!(layout.has_captions());
                        prop_assert!(layout.show_close);
                        prop_assert_eq!(layout.show_minimize, is_minimizable && platform_minimize);
                        prop_assert_eq!(
                            layout.show_maximize,
                            (is_resizable || is_maximized) && platform_maximize
                        );
                        prop_assert_eq!(layout.restore_glyph, is_maximized);
                        let count = layout.button_count();
                        let buttons_w = count as f32 * LINUX_CAPTION_SIZE
                            + count.saturating_sub(1) as f32 * LINUX_CAPTION_GAP;
                        prop_assert!(layout.right_reserve >= LINUX_CAPTION_INSET + buttons_w + 12.0);
                        if count == 3 {
                            prop_assert_eq!(layout.right_reserve, LINUX_CAPTIONS_RESERVE);
                        }
                        // Vertically centered 24px circles sit at y=8..32, clear of 4px top resize edge.
                        let top_y = (STRIP_HEIGHT - LINUX_CAPTION_SIZE) / 2.0;
                        prop_assert!(top_y >= RESIZE_EDGE_BAND);
                        // Right inset 16px keeps Close clear of 8px top-right corner resize handle.
                        prop_assert!(LINUX_CAPTION_INSET >= RESIZE_CORNER_SIZE);
                    }
                }
            }

            #[test]
            fn frame_edges_and_resize_handles_match_decorations_and_tiling(
                chrome in arb_chrome(),
                overridden in any::<bool>(),
                decorations in arb_decorations(),
                is_resizable in any::<bool>(),
                is_maximized in any::<bool>(),
            ) {
                let edges = frame_edges(chrome, overridden, decorations, is_maximized);
                let handles = resize_edges(chrome, overridden, decorations, is_resizable, is_maximized);
                let style = caption_style_for(chrome, overridden, decorations);

                let linux_csd = chrome == Chrome::Linux
                    && (overridden || matches!(decorations, Decorations::Client { .. }));
                if !linux_csd {
                    prop_assert!(!edges.any());
                    prop_assert!(handles.is_empty());
                    if chrome == Chrome::Linux {
                        // Non-composited Linux SSD must never draw duplicate caption buttons.
                        prop_assert_eq!(style, CaptionStyle::None);
                    }
                } else {
                    prop_assert_eq!(style, CaptionStyle::Linux);
                    if is_maximized {
                        prop_assert!(!edges.any());
                        prop_assert!(handles.is_empty());
                    } else {
                        let expected_tiling = if overridden {
                            Tiling::default()
                        } else if let Decorations::Client { tiling } = decorations {
                            tiling
                        } else {
                            unreachable!()
                        };
                        prop_assert_eq!(edges.top, !expected_tiling.top);
                        prop_assert_eq!(edges.bottom, !expected_tiling.bottom);
                        prop_assert_eq!(edges.left, !expected_tiling.left);
                        prop_assert_eq!(edges.right, !expected_tiling.right);
                        if !is_resizable {
                            prop_assert!(handles.is_empty());
                        } else {
                            // Corners must appear after edges so corner hit-testing wins.
                            let is_corner = |e: ResizeEdge| {
                                matches!(
                                    e,
                                    ResizeEdge::TopLeft
                                        | ResizeEdge::TopRight
                                        | ResizeEdge::BottomLeft
                                        | ResizeEdge::BottomRight
                                )
                            };
                            let first_corner = handles.iter().position(|&e| is_corner(e));
                            let last_edge = handles.iter().rposition(|&e| !is_corner(e));
                            if let (Some(fc), Some(le)) = (first_corner, last_edge) {
                                prop_assert!(le < fc);
                            }
                            prop_assert_eq!(handles.contains(&ResizeEdge::Top), !expected_tiling.top);
                            prop_assert_eq!(handles.contains(&ResizeEdge::Bottom), !expected_tiling.bottom);
                            prop_assert_eq!(handles.contains(&ResizeEdge::Left), !expected_tiling.left);
                            prop_assert_eq!(handles.contains(&ResizeEdge::Right), !expected_tiling.right);
                            prop_assert_eq!(
                                handles.contains(&ResizeEdge::TopLeft),
                                !expected_tiling.top && !expected_tiling.left
                            );
                            prop_assert_eq!(
                                handles.contains(&ResizeEdge::TopRight),
                                !expected_tiling.top && !expected_tiling.right
                            );
                            prop_assert_eq!(
                                handles.contains(&ResizeEdge::BottomLeft),
                                !expected_tiling.bottom && !expected_tiling.left
                            );
                            prop_assert_eq!(
                                handles.contains(&ResizeEdge::BottomRight),
                                !expected_tiling.bottom && !expected_tiling.right
                            );
                        }
                    }
                }
            }

            #[test]
            fn strip_interaction_model_matches_oracle(
                cmds in prop::collection::vec(arb_cmd(), 1..60),
            ) {
                let mut real = StripInteraction::default();
                let mut oracle_pending: Option<(u64, (f32, f32))> = None;

                for cmd in cmds {
                    match cmd {
                        StripCmd::LeftDown {
                            win,
                            pos,
                            clicks,
                            resizable,
                            maximized,
                            platform_maximize,
                        } => {
                            let got = real.on_left_down(
                                WindowId::from(win),
                                pos,
                                clicks,
                                resizable,
                                maximized,
                                platform_maximize,
                            );
                            let expected = if clicks >= 2 {
                                oracle_pending = None;
                                if (resizable || maximized) && platform_maximize {
                                    StripEffect::ToggleZoom
                                } else {
                                    StripEffect::None
                                }
                            } else if clicks == 1 {
                                oracle_pending = Some((win, pos));
                                StripEffect::None
                            } else {
                                oracle_pending = None;
                                StripEffect::None
                            };
                            prop_assert_eq!(got, expected);
                        }
                        StripCmd::LeftUp(win) => {
                            real.on_left_up(WindowId::from(win));
                            if oracle_pending.is_some_and(|(id, _)| id == win) {
                                oracle_pending = None;
                            }
                        }
                        StripCmd::MouseDownOut(win) => {
                            real.on_mouse_down_out(WindowId::from(win));
                            if oracle_pending.is_some_and(|(id, _)| id == win) {
                                oracle_pending = None;
                            }
                        }
                        StripCmd::MouseMove {
                            win,
                            pos,
                            left_pressed,
                        } => {
                            let got = real.on_mouse_move(WindowId::from(win), pos, left_pressed);
                            let expected = match oracle_pending {
                                Some((id, origin)) if id == win => {
                                    if !left_pressed {
                                        oracle_pending = None;
                                        StripEffect::None
                                    } else {
                                        let dx = pos.0 - origin.0;
                                        let dy = pos.1 - origin.1;
                                        if dx * dx + dy * dy
                                            >= STRIP_DRAG_THRESHOLD * STRIP_DRAG_THRESHOLD
                                        {
                                            oracle_pending = None;
                                            StripEffect::StartMove
                                        } else {
                                            StripEffect::None
                                        }
                                    }
                                }
                                _ => StripEffect::None,
                            };
                            prop_assert_eq!(got, expected);
                        }
                        StripCmd::RightDown {
                            win,
                            menu_supported,
                        } => {
                            let got = real.on_right_down(WindowId::from(win), menu_supported);
                            if oracle_pending.is_some_and(|(id, _)| id == win) {
                                oracle_pending = None;
                            }
                            let expected = if menu_supported {
                                StripEffect::ShowMenu
                            } else {
                                StripEffect::None
                            };
                            prop_assert_eq!(got, expected);
                        }
                    }
                    prop_assert_eq!(
                        real.pending_move,
                        oracle_pending.map(|(id, pos)| (WindowId::from(id), pos))
                    );
                }
            }
        }

        #[test]
        fn strip_jitter_preserves_double_click_zoom() {
            let mut sm = StripInteraction::default();
            let win = WindowId::from(1u64);
            assert_eq!(
                sm.on_left_down(win, (100.0, 20.0), 1, true, false, true),
                StripEffect::None
            );
            // 2px touchpad jitter stays below STRIP_DRAG_THRESHOLD (4px).
            assert_eq!(
                sm.on_mouse_move(win, (102.0, 21.0), true),
                StripEffect::None
            );
            sm.on_left_up(win);
            // Second click toggles zoom cleanly.
            assert_eq!(
                sm.on_left_down(win, (102.0, 21.0), 2, true, false, true),
                StripEffect::ToggleZoom
            );
            // Crossing the threshold initiates a single compositor move.
            assert_eq!(
                sm.on_left_down(win, (100.0, 20.0), 1, true, false, true),
                StripEffect::None
            );
            assert_eq!(
                sm.on_mouse_move(win, (100.0, 25.0), true),
                StripEffect::StartMove
            );
            assert_eq!(
                sm.on_mouse_move(win, (100.0, 40.0), true),
                StripEffect::None
            );
        }
    }
}
