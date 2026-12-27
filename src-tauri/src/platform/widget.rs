//! The mini widget window.
//!
//! The widget is the compact way to present Quota: a small window with every
//! account at a glance. While it is the chosen view it is always on top and
//! always on screen; closing it does nothing, and only choosing the full window
//! puts it away (see `app_view`).
//!
//! Its position is the app's own, saved in the preferences whenever it moves,
//! not left to the window-state plugin, which saves only when the app exits
//! cleanly. A saved position is used while it is still on a screen; otherwise,
//! as on the first run or after a screen is unplugged, the widget goes to the
//! top-right corner of the main screen. Left to rest near a screen's edge, it
//! snaps to that edge.
//!
//! Finding it flashes its rim and draws rings around it, in a window of their
//! own that clicks pass through, so the widget itself never moves or resizes.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Duration;

use quota_contracts::CommandError;
use quota_domain::preferences::{IndicatorStyle, WidgetPosition};
use tauri::menu::CheckMenuItem;
use tauri::{AppHandle, Emitter as _, Manager, PhysicalPosition, Wry};

use super::tray_anchor::Rect;
pub use super::widget_edges::{
    MAX_WIDTH, MIN_WIDTH, WidthAnchor, clamp_width, fit_x, left_edge_after, physical_rect, snap,
    take_anchor, width_against_right,
};
use super::widget_edges::{anchor_next_fit, snapped};
pub use super::widget_rings::{HALO_LABEL, draw_halo};
use super::window::failed;
use crate::state::AppState;

/// The widget window's label in `tauri.conf.json`.
pub const LABEL: &str = "widget";

/// The widget's width in logical pixels when it opens, as `tauri.conf.json` has
/// it. The ring strip is always this wide, and the list as wide as its columns.
pub const WIDTH: f64 = 316.0;

/// The event that flashes the widget's rim, in `shared/ipc/widget.ts`.
const FIND_EVENT: &str = "quota-widget-find";

/// The gap kept between a placed widget and the edge of the work area.
const MARGIN: f64 = 24.0;

/// How much of the widget's top edge must be on a screen for a saved position
/// to be used, in physical pixels.
const VISIBLE_GRIP: f64 = 32.0;

/// How long the widget must rest before a move is saved.
const SAVE_DELAY: Duration = Duration::from_millis(500);

/// The tray menu's widget item, kept so a change from any window checks it.
pub struct WidgetMenuItem(pub CheckMenuItem<Wry>);

/// Counts moves, so only the last move of a drag is saved.
static MOVES: AtomicU64 = AtomicU64::new(0);

/// A position the host moved the widget to on purpose, packed as two halves,
/// never a position the person left the widget at.
static PROGRAMMATIC_POS: AtomicU64 = AtomicU64::new(0);
/// Whether a programmatic position is recorded.
static PROGRAMMATIC_SET: AtomicBool = AtomicBool::new(false);

/// Where the widget goes: where it was left, while its top edge is still on a
/// screen, else the top-right corner of the main screen's work area.
#[must_use]
pub fn place(
    saved: Option<WidgetPosition>,
    size: (f64, f64),
    screens: &[Rect],
    main_work_area: Rect,
    margin: f64,
) -> (f64, f64) {
    if let Some(saved) = saved {
        let (x, y) = (f64::from(saved.x), f64::from(saved.y));
        if on_screen((x, y), size, screens) {
            return (x, y);
        }
    }
    (
        main_work_area.x + main_work_area.width - size.0 - margin,
        main_work_area.y + margin,
    )
}

/// Whether a widget of `size` at `position` has its top edge on a screen, so
/// a person can see it and drag it.
#[must_use]
pub fn on_screen(position: (f64, f64), size: (f64, f64), screens: &[Rect]) -> bool {
    let grip = (
        position.0 + size.0 / 2.0,
        position.1 + VISIBLE_GRIP.min(size.1) / 2.0,
    );
    screens.iter().any(|screen| {
        grip.0 >= screen.x
            && grip.0 < screen.x + screen.width
            && grip.1 >= screen.y
            && grip.1 < screen.y + screen.height
    })
}

/// The gap kept between a grown widget and the work area's edge.
const GROWTH_GAP: f64 = 8.0;

/// The widget's current placement, in physical pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Placement {
    /// The top edge of the window.
    pub outer_y: i32,
    /// The window's full height.
    pub outer_height: u32,
    /// The height the renderer's content fills.
    pub inner_height: u32,
}

/// The work area's vertical extent, in physical pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WorkArea {
    /// The work area's top edge.
    pub top: i32,
    /// The work area's height.
    pub height: u32,
}

/// Where the widget should go: its content height in logical pixels, the side
/// it grows on, and its new top edge in physical pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fitted {
    /// The fitted content height; below the asked height only when neither
    /// side had room and the drawer is capped.
    pub height: f64,
    /// The side the window grows or shrinks on.
    pub direction: quota_contracts::commands::WidgetGrowth,
    /// The window's new top edge.
    pub outer_y: i32,
    /// The free room above the window, in logical pixels.
    pub room_above: f64,
    /// The free room below the window, in logical pixels.
    pub room_below: f64,
}

/// Fits the widget to `content` logical pixels inside the work area.
///
/// A shrink keeps the drawer's side: downward keeps the top edge, and upward
/// moves the top down by what the height loses, so the tiles keep their
/// screen position. A growth takes the preferred side while it fits there,
/// else the other side while that fits, else the larger side with the drawer
/// capped at its room, so its rows scroll instead of leaving the screen.
#[must_use]
pub fn fit(
    content: f64,
    preferred: quota_contracts::commands::WidgetGrowth,
    placement: Placement,
    area: WorkArea,
    scale: f64,
) -> Fitted {
    use quota_contracts::commands::WidgetGrowth;
    let scale = if scale.is_finite() && scale > 0.0 {
        scale
    } else {
        1.0
    };
    let current = f64::from(placement.inner_height) / scale;
    let content = if content.is_finite() {
        content.max(1.0)
    } else {
        current
    };
    let top = f64::from(area.top);
    let bottom = top + f64::from(area.height);
    let current_top = f64::from(placement.outer_y);
    let current_bottom = current_top + f64::from(placement.outer_height);
    let room_above = (current_top - top) / scale;
    let room_below = (bottom - current_bottom) / scale;
    let growth = content - current;
    let (height, direction) = if growth <= 0.0 {
        (content, preferred)
    } else {
        let fits_below = room_below >= growth + GROWTH_GAP;
        let fits_above = room_above >= growth + GROWTH_GAP;
        let direction = if preferred == WidgetGrowth::Down && fits_below {
            WidgetGrowth::Down
        } else if preferred == WidgetGrowth::Up && fits_above {
            WidgetGrowth::Up
        } else if fits_below {
            WidgetGrowth::Down
        } else if fits_above {
            WidgetGrowth::Up
        } else if room_below >= room_above {
            WidgetGrowth::Down
        } else {
            WidgetGrowth::Up
        };
        let fits = if direction == WidgetGrowth::Down {
            fits_below
        } else {
            fits_above
        };
        let grown = if fits {
            growth
        } else {
            let room = if direction == WidgetGrowth::Down {
                room_below
            } else {
                room_above
            };
            growth.min((room - GROWTH_GAP).max(0.0))
        };
        (current + grown, direction)
    };
    let frame = f64::from(
        placement
            .outer_height
            .saturating_sub(placement.inner_height),
    );
    let height = height.min((f64::from(area.height) - frame).max(0.0) / scale);
    let outer_height = (height * scale).round() + frame;
    let outer_y = if direction == WidgetGrowth::Up {
        current_bottom - outer_height
    } else {
        current_top
    };
    #[expect(
        clippy::cast_possible_truncation,
        reason = "the position is rounded from physical pixels already inside an i32 range"
    )]
    let outer_y = outer_y.round().clamp(top, (bottom - outer_height).max(top)) as i32;
    Fitted {
        height,
        direction,
        outer_y,
        room_above,
        room_below,
    }
}

/// Places the widget, keeps it above other windows, and shows it without
/// taking focus from what the person is doing.
///
/// # Errors
/// Returns the native failure when the window refuses.
pub fn show(app: &AppHandle, saved: Option<WidgetPosition>) -> Result<(), CommandError> {
    let native = match app.get_webview_window(LABEL) {
        Some(native) => native,
        None => super::lifecycle::create(app, LABEL, None, None)?,
    };
    let size = native
        .outer_size()
        .map_err(|_| failed("read_widget_size"))?;
    let screens = native
        .available_monitors()
        .map_err(|_| failed("read_monitors"))?
        .iter()
        .map(|monitor| physical_rect(*monitor.position(), *monitor.size()))
        .collect::<Vec<_>>();
    let main = native
        .primary_monitor()
        .map_err(|_| failed("read_primary_monitor"))?
        .ok_or_else(|| failed("find_display"))?;
    let area = main.work_area();
    let (x, y) = place(
        saved,
        (f64::from(size.width), f64::from(size.height)),
        &screens,
        physical_rect(area.position, area.size),
        MARGIN * main.scale_factor(),
    );
    #[expect(
        clippy::cast_possible_truncation,
        reason = "the position lies on a screen or its saved spot, well inside i32"
    )]
    let placed = PhysicalPosition::new(x.round() as i32, y.round() as i32);
    // Placing is not the person's choice: a fallback corner, used while the
    // saved spot's screen is not there yet, must not replace the saved spot.
    mark_programmatic(placed);
    native
        .set_position(placed)
        .map_err(|_| failed("place_widget"))?;
    // The first fit gives the window its content's width: from a saved spot
    // that spot is the left edge, unless the widget rested against the right
    // side there, and from the corner the right edge stays.
    let at_saved = saved.is_some_and(|saved| saved.x == placed.x && saved.y == placed.y);
    anchor_next_fit(at_saved);
    tracing::info!(
        x = placed.x,
        y = placed.y,
        saved = saved.is_some(),
        at_saved,
        screens = screens.len(),
        "the widget is shown"
    );
    raise(&native)?;
    native.show().map_err(|_| failed("show_widget"))
}

/// Points the widget out: its rim flashes, and rings spread from it where the
/// desktop lets an app place a window.
pub fn flash(app: &AppHandle) {
    flash_rim(app);
    if let Err(error) = draw_halo(app) {
        tracing::warn!(code = error.diagnostic_code(), "the rings were not drawn");
    }
}

/// Asks the widget's page to flash its rim.
fn flash_rim(app: &AppHandle) {
    if app.emit_to(LABEL, FIND_EVENT, ()).is_err() {
        tracing::warn!("the widget was not asked to flash");
    }
}

/// Whether the desktop is Wayland, which does not let an app place its windows
/// or claim a global shortcut.
#[must_use]
pub fn on_wayland() -> bool {
    cfg!(target_os = "linux") && std::env::var_os("WAYLAND_DISPLAY").is_some()
}

/// Puts the widget back above every other window.
///
/// The window library tells the system only when the setting changes, so
/// asking again for "always on top" does nothing to a widget the system has
/// since put below other windows, as can happen at sign-in. Turning it off
/// and on makes the system place it above them again, without taking focus.
///
/// # Errors
/// Returns the native failure when the window refuses.
pub fn raise(native: &tauri::WebviewWindow) -> Result<(), CommandError> {
    native
        .set_always_on_top(false)
        .and_then(|()| native.set_always_on_top(true))
        .map_err(|_| failed("set_always_on_top"))
}

/// Puts the widget away, when the full window becomes the view. It is
/// destroyed, so its webview does not run while the widget is not the view.
///
/// # Errors
/// Returns the native failure when the window refuses.
pub fn hide(app: &AppHandle) -> Result<(), CommandError> {
    match app.get_webview_window(LABEL) {
        Some(native) => native.destroy().map_err(|_| failed("hide_widget")),
        None => Ok(()),
    }
}

/// Saves where the widget was moved to, once it has rested, so a drag saves
/// its end and not every step on the way. A position the host moved the
/// widget to on purpose, as an upward drawer does, is never saved. Its size is
/// taken now, because a drawer opened before it has rested makes it taller.
pub fn remember(app: &AppHandle, position: PhysicalPosition<i32>) {
    if PROGRAMMATIC_SET.load(Ordering::SeqCst)
        && PROGRAMMATIC_POS.load(Ordering::SeqCst) == pack(position)
    {
        return;
    }
    let this_move = MOVES.fetch_add(1, Ordering::SeqCst).wrapping_add(1);
    let size = app
        .get_webview_window(LABEL)
        .and_then(|native| native.outer_size().ok());
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(SAVE_DELAY).await;
        if MOVES.load(Ordering::SeqCst) != this_move {
            return;
        }
        let Some(state) = app.try_state::<AppState>() else {
            return;
        };
        let state = state.inner().clone();
        let position = size.map_or(position, |size| snapped(&app, position, size));
        let position = WidgetPosition {
            x: position.x,
            y: position.y,
            width: size.map(|size| size.width),
        };
        if state.preferences_state.read().await.widget_position == Some(position) {
            return;
        }
        if let Err(error) = crate::ipc::commands_prefs::change_preferences(&state, |preferences| {
            preferences.widget_position = Some(position);
        })
        .await
        {
            tracing::warn!(
                code = error.diagnostic_code(),
                "the widget position could not be saved"
            );
        }
    });
}

/// Records a position the host moved the widget to on purpose, so `remember`
/// never saves it as where the person left the widget.
pub fn mark_programmatic(position: PhysicalPosition<i32>) {
    PROGRAMMATIC_POS.store(pack(position), Ordering::SeqCst);
    PROGRAMMATIC_SET.store(true, Ordering::SeqCst);
}

/// Whether the widget is at the spot saved as where the person left it.
pub async fn is_on_saved_spot(state: &AppState, position: PhysicalPosition<i32>) -> bool {
    state
        .preferences_state
        .read()
        .await
        .widget_position
        .is_some_and(|saved| (saved.x, saved.y) == (position.x, position.y))
}

/// How wide the widget was at its saved spot when it rested there against the
/// right side of `area`, as [`width_against_right`] has it.
pub async fn saved_against_right(state: &AppState, area: Rect, scale: f64) -> Option<f64> {
    let preferences = state.preferences_state.read().await;
    let list = preferences.indicator_style == IndicatorStyle::Bar;
    width_against_right(preferences.widget_position?, list, area, scale)
}

/// Saves the resting position an upward close restored, so a restart puts the
/// widget where its tiles are. A drag that is still settling must not
/// overwrite it afterwards, so pending delayed saves are discarded first.
pub async fn save_resting_position(state: &AppState, position: WidgetPosition) {
    MOVES.fetch_add(1, Ordering::SeqCst);
    if state.preferences_state.read().await.widget_position == Some(position) {
        return;
    }
    if let Err(error) = crate::ipc::commands_prefs::change_preferences(state, |preferences| {
        preferences.widget_position = Some(position);
    })
    .await
    {
        tracing::warn!(
            code = error.diagnostic_code(),
            "the widget position could not be saved"
        );
    }
}

/// Packs a position into one atomic word.
fn pack(position: PhysicalPosition<i32>) -> u64 {
    (u64::from(position.x.cast_unsigned()) << 32) | u64::from(position.y.cast_unsigned())
}

/// Checks the tray item while the widget is the view.
pub fn reflect(app: &AppHandle, widget: bool) {
    if let Some(item) = app.try_state::<WidgetMenuItem>()
        && let Err(error) = item.0.set_checked(widget)
    {
        tracing::warn!(%error, "the tray widget item could not be updated");
    }
}

#[cfg(test)]
#[path = "widget_tests.rs"]
mod tests;
