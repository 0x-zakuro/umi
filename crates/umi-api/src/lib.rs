//! Desktop control API for Umi (`org.umi.Shell1` on the D-Bus session bus).
//!
//! The server lives in the compositor (`src/api/`). This crate holds the shared contract:
//! bus names, wire types, errors, and (behind the `client` feature) the blocking/async
//! proxy used by external tools and `umictl`.
//!
//! Workspaces are 1-indexed on the wire; window ID `0` targets the currently focused window.
use serde::{Deserialize, Serialize};
use zvariant::Type;

/// Well-known session bus name.
pub const BUS_NAME: &str = "org.umi.Shell1";
pub const PATH: &str = "/org/umi/Shell1";
pub const INTERFACE: &str = "org.umi.Shell1";
/// Screencast stream interface exported on the same bus name for the ScreenCast portal.
pub const CAST_PATH: &str = "/org/umi/ScreenCast1";
pub const CAST_INTERFACE: &str = "org.umi.ScreenCast1";
/// Interface version (`Version` property); bumped on breaking wire changes.
pub const VERSION: u32 = 1;
/// Env override for running an isolated test instance alongside a live Umi session.
pub const NAME_ENV: &str = "UMI_API_NAME";

/// Methods that may discard unsaved user state; assistants should confirm before calling.
pub const DANGEROUS: &[&str] = &["CloseWindow", "Suspend"];

/// Returns `UMI_API_NAME` when it is a valid D-Bus well-known name, otherwise `org.umi.Shell1`.
pub fn bus_name() -> String {
    std::env::var(NAME_ENV)
        .ok()
        .filter(|n| zbus::names::WellKnownName::try_from(n.as_str()).is_ok())
        .unwrap_or_else(|| BUS_NAME.to_string())
}

/// Top-level window record (`ListWindows`), wire signature `(tsssubbbb)`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct WindowInfo {
    pub id: u64,
    /// Wayland `app_id` or X11 `WM_CLASS`.
    pub app_id: String,
    /// Localized application name from `.desktop`, empty if unresolved.
    pub app_name: String,
    pub title: String,
    /// 1-indexed workspace containing the window.
    pub space: u32,
    pub focused: bool,
    pub minimized: bool,
    pub maximized: bool,
    pub fullscreen: bool,
}

/// Workspace summary (`ListSpaces`), wire signature `(ubu)`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct SpaceInfo {
    /// 1-indexed workspace number.
    pub number: u32,
    pub current: bool,
    /// Total mapped windows on this workspace, including minimized ones.
    pub windows: u32,
}

/// Launchable application entry (`ListApps`), wire signature `(sssb)`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct AppInfo {
    /// Identifier accepted by `LaunchApp`/`ActivateApp` (`.desktop` stem or `builtin.*`).
    pub id: String,
    pub name: String,
    pub description: String,
    /// True when the application currently has at least one open window.
    pub running: bool,
}

/// Audio snapshot (`GetAudio`), wire signature `(bsubbsub)`. Volume is a percentage (may exceed 100 on PipeWire).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct AudioInfo {
    /// True when a default output sink is available.
    pub available: bool,
    pub output: String,
    pub volume: u32,
    pub muted: bool,
    pub mic_available: bool,
    pub input: String,
    pub mic_volume: u32,
    pub mic_muted: bool,
}

/// Display and mode snapshot (`GetDisplay`), wire signature `(ibbb)`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct DisplayInfo {
    /// Brightness percentage; `-1` when unsupported or running nested.
    pub brightness: i32,
    pub night_shift: bool,
    pub dark_mode: bool,
    pub do_not_disturb: bool,
}

/// Active MPRIS2 player snapshot (`GetMedia`), wire signature `(bsssb)`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct MediaInfo {
    pub available: bool,
    pub player: String,
    pub title: String,
    pub artist: String,
    pub playing: bool,
}

/// Single Drop Shelf item (`GetDropShelf`), wire signature `(tssss)`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct ShelfItemInfo {
    pub id: u64,
    /// `"file"`, `"folder"`, `"image"`, `"url"`, `"text"`
    pub kind: String,
    pub title: String,
    pub subtitle: String,
    /// File path or temporary image path; empty for plain text or links.
    pub path: String,
}

/// Drop Shelf state (`GetDropShelf`), wire signature `(ba(tssss))`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct ShelfInfo {
    pub open: bool,
    pub items: Vec<ShelfItemInfo>,
}

/// Active per-app playback stream (`ListAudioStreams`), wire signature `(ussssub)`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct AudioStreamInfo {
    pub index: u32,
    pub name: String,
    pub subtitle: String,
    pub sink: String,
    pub sink_label: String,
    pub volume: u32,
    pub muted: bool,
}

/// Method errors exposed as `org.umi.Shell1.Error.<Variant>`.
#[derive(Debug, zbus::DBusError)]
#[zbus(prefix = "org.umi.Shell1.Error")]
pub enum Error {
    #[zbus(error)]
    ZBus(zbus::Error),
    /// Referenced window, app, or workspace does not exist.
    NotFound(String),
    InvalidArgs(String),
    /// Backing service (audio, brightness, MPRIS) is unavailable in this session.
    Unavailable(String),
    /// Caller is sandboxed or otherwise unauthorized.
    AccessDenied(String),
    Failed(String),
}

pub type Result<T> = std::result::Result<T, Error>;

#[cfg(feature = "client")]
mod client {
    use super::*;

    /// `org.umi.Shell1` D-Bus client proxy (method names match PascalCase on the wire).
    #[zbus::proxy(
        interface = "org.umi.Shell1",
        default_service = "org.umi.Shell1",
        default_path = "/org/umi/Shell1"
    )]
    pub trait Shell1 {
        fn list_windows(&self) -> Result<Vec<WindowInfo>>;
        fn focus_window(&self, id: u64) -> Result<()>;
        /// Destructive: may close the client before it saves unsaved work.
        fn close_window(&self, id: u64) -> Result<()>;
        fn minimize_window(&self, id: u64) -> Result<()>;
        fn maximize_window(&self, id: u64, maximized: bool) -> Result<()>;
        fn fullscreen_window(&self, id: u64, fullscreen: bool) -> Result<()>;
        fn move_window_to_space(&self, id: u64, space: u32) -> Result<()>;
        /// Returns `(pip, ghost)` flags for the window (`0` = focused or active PiP window).
        fn get_window_pip(&self, id: u64) -> Result<(bool, bool)>;
        fn set_window_pip(&self, id: u64, pip: bool, ghost: bool) -> Result<()>;

        fn list_spaces(&self) -> Result<Vec<SpaceInfo>>;
        fn switch_space(&self, number: u32) -> Result<()>;
        /// Layout mode for the workspace (`0` = active, otherwise 1-indexed): `"free"`, `"tile"`, or `"tape"`.
        fn get_space_mode(&self, number: u32) -> Result<String>;
        /// Sets layout mode to `"free"`, `"tile"`, `"tape"`, or `"next"` (`0` = active, otherwise 1-indexed).
        fn set_space_mode(&self, number: u32, mode: &str) -> Result<()>;
        fn show_mission_control(&self, show: bool) -> Result<()>;
        fn show_launchpad(&self, show: bool) -> Result<()>;
        fn get_menu_hud(&self) -> Result<bool>;
        fn show_menu_hud(&self, show: bool) -> Result<()>;

        fn get_drop_shelf(&self) -> Result<ShelfInfo>;
        fn show_drop_shelf(&self, show: bool) -> Result<()>;
        fn clear_drop_shelf(&self) -> Result<()>;
        fn add_to_drop_shelf(&self, paths: Vec<String>) -> Result<u32>;

        fn list_apps(&self) -> Result<Vec<AppInfo>>;
        fn launch_app(&self, app_id: &str) -> Result<()>;
        fn activate_app(&self, app_id: &str) -> Result<()>;

        fn get_audio(&self) -> Result<AudioInfo>;
        fn set_volume(&self, percent: u32) -> Result<u32>;
        fn change_volume(&self, delta: i32) -> Result<u32>;
        fn set_mute(&self, muted: bool) -> Result<()>;
        fn set_mic_mute(&self, muted: bool) -> Result<()>;
        fn list_audio_streams(&self) -> Result<Vec<AudioStreamInfo>>;
        fn set_stream_volume(&self, index: u32, percent: u32) -> Result<u32>;
        fn set_stream_mute(&self, index: u32, muted: bool) -> Result<()>;
        fn move_stream_output(&self, index: u32, sink: &str) -> Result<()>;

        fn get_display(&self) -> Result<DisplayInfo>;
        fn set_brightness(&self, percent: u32) -> Result<u32>;
        fn change_brightness(&self, delta: i32) -> Result<u32>;
        fn set_night_shift(&self, on: bool) -> Result<()>;
        fn set_dark_mode(&self, on: bool) -> Result<()>;
        fn set_do_not_disturb(&self, on: bool) -> Result<()>;
        fn get_dock_edge(&self) -> Result<String>;
        fn set_dock_edge(&self, edge: &str) -> Result<()>;

        /// Companion workspace state: `(running, currently_shown)`.
        fn get_larvis_desktop(&self) -> Result<(bool, bool)>;
        fn show_larvis_desktop(&self, show: bool) -> Result<()>;

        fn get_media(&self) -> Result<MediaInfo>;
        fn media_play_pause(&self) -> Result<()>;
        fn media_next(&self) -> Result<()>;
        fn media_previous(&self) -> Result<()>;

        /// Captures `"screen"` or `"window"` and returns the saved file path.
        fn screenshot(&self, target: &str) -> Result<String>;
        fn lock_screen(&self) -> Result<()>;
        /// Destructive: suspends the system.
        fn suspend(&self) -> Result<()>;

        #[zbus(property)]
        fn version(&self) -> zbus::Result<u32>;
        #[zbus(property)]
        fn compositor_version(&self) -> zbus::Result<String>;

        #[zbus(signal)]
        fn window_opened(&self, id: u64, app_id: String, title: String) -> zbus::Result<()>;
        #[zbus(signal)]
        fn window_closed(&self, id: u64) -> zbus::Result<()>;
        /// `0` when no window currently holds keyboard focus.
        #[zbus(signal)]
        fn focus_changed(&self, id: u64) -> zbus::Result<()>;
        /// User workspace (1-indexed; underlying workspace while companion is visible),
        /// total workspace count, and whether the companion workspace is currently shown.
        #[zbus(signal)]
        fn space_changed(&self, number: u32, count: u32, larvis: bool) -> zbus::Result<()>;
    }

    /// Connects to the session bus and constructs a proxy bound to `bus_name()`.
    pub fn connect() -> Result<Shell1ProxyBlocking<'static>> {
        let conn = zbus::blocking::Connection::session()?;
        Ok(Shell1ProxyBlocking::builder(&conn)
            .destination(bus_name())?
            .build()?)
    }
}

#[cfg(feature = "client")]
pub use client::*;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signatures_are_stable() {
        assert_eq!(WindowInfo::SIGNATURE.to_string(), "(tsssubbbb)");
        assert_eq!(SpaceInfo::SIGNATURE.to_string(), "(ubu)");
        assert_eq!(AppInfo::SIGNATURE.to_string(), "(sssb)");
        assert_eq!(AudioInfo::SIGNATURE.to_string(), "(bsubbsub)");
        assert_eq!(DisplayInfo::SIGNATURE.to_string(), "(ibbb)");
        assert_eq!(MediaInfo::SIGNATURE.to_string(), "(bsssb)");
        assert_eq!(ShelfItemInfo::SIGNATURE.to_string(), "(tssss)");
        assert_eq!(ShelfInfo::SIGNATURE.to_string(), "(ba(tssss))");
        assert_eq!(AudioStreamInfo::SIGNATURE.to_string(), "(ussssub)");
    }

    #[test]
    fn errors_carry_their_dbus_names() {
        use zbus::DBusError;
        assert_eq!(
            Error::NotFound("x".into()).name().as_str(),
            "org.umi.Shell1.Error.NotFound"
        );
        assert_eq!(Error::Unavailable("x".into()).description(), Some("x"));
    }

    #[test]
    fn bus_name_override_must_be_valid() {
        // One test touches the variable: no other test reads it concurrently
        std::env::set_var(NAME_ENV, "org.umi.Shell1.Test");
        assert_eq!(bus_name(), "org.umi.Shell1.Test");
        std::env::set_var(NAME_ENV, "не имя");
        assert_eq!(bus_name(), BUS_NAME);
        std::env::remove_var(NAME_ENV);
        assert_eq!(bus_name(), BUS_NAME);
    }
}
