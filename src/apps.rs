//! Desktop entry scanning, icon resolution, Dock pin ordering, and app launching.
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use tiny_skia::{Color, PixmapMut};

use crate::text::FontSystem;
use crate::theme::{
    fill_circle, fill_path_gradient, fill_rounded_rect, fill_squircle_gradient, rgba, stroke_line,
    stroke_squircle,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum IconKind {
    Finder,
    Terminal,
    Browser,
    Antigravity,
    Vpn,
    Notes,
    Preview,
    TextEdit,
    Calculator,
    Store,
    ScreenRecord,
    ActivityMonitor,
    Settings,
    Shortcuts,
    Umi,
    Launchpad,
    GenericApp,
    TrashEmpty,
    TrashFull,
}

#[derive(Debug, Clone, PartialEq)]
pub enum AppAction {
    /// Launches an external command inside our Wayland compositor session
    Exec(String),
    /// Opens a built-in native Umi system window (< 0.5 ms, zero external deps)
    BuiltinWindow(BuiltinWindowKind),
    /// Hot-reloads the Shell UI & config without dropping any Wayland client connections
    HotReloadShell,
    /// Shows the full-screen app grid (Launchpad)
    OpenLaunchpad,
    /// Opens the macOS-style Screen Capture & Video Recording HUD (Super+Shift+5)
    OpenScreenRecorder,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BuiltinWindowKind {
    AboutUmi,
    ActivityMonitor,
    QuickNotes,
    SystemSettings,
    FirstRun,
    ShortcutsGuide,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AppEntry {
    pub id: String,
    pub name: String,
    pub subtitle: String,
    /// Procedural icon used when no themed icon is found
    pub icon: IconKind,
    /// Freedesktop icon name (or absolute path) from the .desktop file
    pub icon_name: Option<String>,
    /// StartupWMClass: what the app reports as its Wayland app_id
    pub wm_class: Option<String>,
    /// Other ids this app is known by (desktop file stems, reverse-DNS ids)
    pub aliases: Vec<String>,
    pub action: AppAction,
    pub pinned_in_dock: bool,
    /// Always draw the procedural icon: a .desktop theme icon must not replace it
    pub own_icon: bool,
    /// Declared `Categories=Game;` in its `.desktop` entry (excluding store launchers)
    pub is_game: bool,
}

impl AppEntry {
    fn new(
        id: &str,
        name: &'static str,
        subtitle: &'static str,
        icon: IconKind,
        action: AppAction,
        pinned: bool,
    ) -> Self {
        let loc_name = umi_ui::i18n::tr_static(name);
        let loc_sub = umi_ui::i18n::tr_static(subtitle);
        let mut aliases = Vec::new();
        if loc_name != name {
            aliases.push(name.to_string());
        }
        Self {
            id: id.to_string(),
            name: loc_name.to_string(),
            subtitle: loc_sub.to_string(),
            icon,
            icon_name: None,
            wm_class: None,
            aliases,
            action,
            pinned_in_dock: pinned,
            own_icon: false,
            is_game: false,
        }
    }

    fn with_own_icon(mut self) -> Self {
        self.own_icon = true;
        self
    }

    fn with_aliases(mut self, aliases: &[&str]) -> Self {
        for a in aliases {
            if !self.aliases.iter().any(|x| x == a) {
                self.aliases.push((*a).to_string());
            }
        }
        self
    }

    pub fn is_builtin(&self) -> bool {
        !matches!(self.action, AppAction::Exec(_))
    }

    /// Basename of the executable ("konsole" for "/usr/bin/konsole --foo")
    fn exec_basename(&self) -> Option<String> {
        match &self.action {
            AppAction::Exec(cmd) => cmd
                .split_whitespace()
                // Snap launchers read `env BAMF_DESKTOP_FILE_HINT=… /snap/bin/app`
                .find(|t| !t.contains('=') && *t != "env")
                .map(|t| {
                    t.trim_matches(|c| c == '"' || c == '\'')
                        .rsplit('/')
                        .next()
                        .unwrap_or(t)
                        .to_lowercase()
                }),
            _ => None,
        }
    }
}

/// Folders with .desktop files, most important first: the user's, then $XDG_DATA_DIRS. Snap and
/// Flatpak export folders are added even when the session's environment lacks them (a greeter
/// that starts us without /etc/profile.d), otherwise their apps would be missing from Launchpad.
/// $XDG_DATA_DIRS for launched programs, with the Flatpak and Snap exports that a greeter
/// without /etc/profile.d leaves out: xdg-open and GIO look up the default browser there, so a
/// Flatpak browser chosen in Settings would otherwise not open links.
pub fn session_data_dirs() -> String {
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_default();
    let current = std::env::var("XDG_DATA_DIRS")
        .ok()
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| "/usr/local/share:/usr/share".into());
    with_export_dirs(&current, &home)
}
fn with_export_dirs(current: &str, home: &std::path::Path) -> String {
    let mut dirs: Vec<String> = current
        .split(':')
        .filter(|d| !d.is_empty())
        .map(str::to_string)
        .collect();
    let exports = [
        home.join(".local/share/flatpak/exports/share"),
        PathBuf::from("/var/lib/flatpak/exports/share"),
        PathBuf::from("/var/lib/snapd/desktop"),
    ];
    for d in exports.iter().filter_map(|d| d.to_str()) {
        if !dirs.iter().any(|x| x.trim_end_matches('/') == d) {
            dirs.push(d.to_string());
        }
    }
    dirs.join(":")
}
pub fn application_dirs() -> Vec<PathBuf> {
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_default();
    let mut data = vec![std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join(".local/share"))];
    let system = std::env::var("XDG_DATA_DIRS")
        .ok()
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| "/usr/local/share:/usr/share".into());
    data.extend(
        system
            .split(':')
            .filter(|d| !d.is_empty())
            .map(PathBuf::from),
    );
    data.extend([
        home.join(".local/share/flatpak/exports/share"),
        PathBuf::from("/var/lib/flatpak/exports/share"),
        PathBuf::from("/var/lib/snapd/desktop"),
    ]);
    let mut dirs: Vec<PathBuf> = Vec::new();
    for d in data {
        let d = d.join("applications");
        if !dirs.contains(&d) {
            dirs.push(d);
        }
    }
    dirs
}

/// Where `id` goes in the saved Dock pins when dropped at `at` among the `shown` pinned icons.
/// Saved pins may name apps that are not installed here (hidden from the Dock), so the same
/// number would land too early in the saved list: the app goes right before the icon that is
/// now at that place instead, or last. The result indexes `pins` without `id`.
pub fn pin_position(pins: &[String], shown: &[String], id: &str, at: Option<usize>) -> usize {
    let rest: Vec<&String> = pins.iter().filter(|p| *p != id).collect();
    match at.and_then(|at| shown.iter().filter(|s| *s != id).nth(at)) {
        // Files may be shown without being saved (old configs): it always comes first
        Some(next) => rest.iter().position(|p| *p == next).unwrap_or(0),
        None => rest.len(),
    }
}

/// Icon name for a window no .desktop file claims. Steam names Proton/native game windows
/// `steam_app_<appid>` but installs their icon as `steam_icon_<appid>`.
pub fn window_icon_name(app_id: &str) -> Option<String> {
    if app_id.is_empty() {
        return None;
    }
    match app_id.strip_prefix("steam_app_") {
        Some(n) if !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()) => {
            Some(format!("steam_icon_{n}"))
        }
        _ => Some(app_id.to_string()),
    }
}

/// "firefox" for a snap's "firefox_firefox.desktop": its windows then join a pinned "firefox"
fn snap_app_name(stem: &str) -> Option<&str> {
    stem.split_once('_')
        .filter(|(snap, app)| snap == app)
        .map(|(snap, _)| snap)
}

/// An installed program by name: in $PATH, ~/.local/bin or /snap/bin (a greeter's session may
/// lack the last two in $PATH), quoted for `sh -c`
fn find_program(name: &str) -> Option<String> {
    let home = std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/bin"));
    std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).collect::<Vec<_>>())
        .unwrap_or_default()
        .into_iter()
        .chain(home)
        .chain([PathBuf::from("/snap/bin")])
        .map(|dir| dir.join(name))
        .find(|path| path.is_file())
        .map(|path| format!("'{}'", path.display().to_string().replace('\'', "'\\''")))
}

/// One of Umi's own programs next to our executable, quoted for `sh -c`
fn own_program(name: &str) -> Option<String> {
    std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|dir| dir.join(name)))
        .filter(|path| path.is_file())
        .map(|path| format!("'{}'", path.display().to_string().replace('\'', "'\\''")))
}

/// Aliases of the Files / Terminal entries, whose ids stay "dolphin" / "konsole" for saved Dock
/// pins. With Umi's own program installed the KDE one is a different application: aliasing
/// its .desktop would swallow Dolphin / Konsole on a KDE system (gone from Launchpad, their
/// windows counted as ours). Without our program the entry *is* the KDE one.
fn legacy_aliases(own: bool, kde: &'static str, ours: &'static str) -> Vec<&'static str> {
    if own {
        vec![ours]
    } else {
        vec![kde, ours]
    }
}

/// Umi's file manager, else Dolphin
pub fn files_command() -> String {
    own_program("umi-files").unwrap_or_else(|| "dolphin".into())
}

/// Umi's terminal, else Konsole
pub fn terminal_command() -> String {
    own_program("umi-terminal").unwrap_or_else(|| "konsole".into())
}

/// Umi's Notes app when built next to the compositor binary
pub fn notes_command() -> Option<String> {
    own_program("umi-notes")
}

/// Umi's Preview app (images & PDF) when built next to the compositor binary
pub fn preview_command() -> Option<String> {
    own_program("umi-preview")
}

/// Umi's TextEdit app (text & source code editor) when built next to the compositor binary
pub fn textedit_command() -> Option<String> {
    own_program("umi-textedit")
}

/// Umi's Calculator app when built next to the compositor binary
pub fn calc_command() -> Option<String> {
    own_program("umi-calc")
}

/// Umi's task manager (Ctrl+Alt+Del) when built next to the compositor binary
pub fn monitor_command() -> Option<String> {
    own_program("umi-monitor")
}

/// Umi's Store (catalog of programs) when built next to the compositor binary
pub fn store_command() -> Option<String> {
    own_program("umi-store")
}

pub struct AppRegistry {
    pub apps: Vec<AppEntry>,
}

impl AppRegistry {
    pub fn new() -> Self {
        use AppAction::*;
        let mut apps = vec![
            AppEntry::new(
                "builtin.launchpad",
                "Приложения",
                "Все приложения сеткой (Super+A)",
                IconKind::Launchpad,
                OpenLaunchpad,
                true,
            ),
            // Id stays "dolphin" so saved Dock pins keep working; our own Files app is used
            // when it sits next to the compositor binary
            AppEntry::new(
                "dolphin",
                "Файлы",
                "Файловый менеджер",
                IconKind::Finder,
                Exec(files_command()),
                true,
            )
            .with_aliases(&legacy_aliases(
                own_program("umi-files").is_some(),
                "org.kde.dolphin",
                "umi-files",
            ))
            .with_own_icon(),
            // The icon comes from whichever firefox .desktop is installed (apt, snap, flatpak);
            // without Firefox (a fresh Umi OS) the pin is hidden like the ones below
            AppEntry::new(
                "firefox",
                "Firefox",
                "Веб-браузер",
                IconKind::Browser,
                Exec(find_program("firefox").unwrap_or_default()),
                true,
            )
            .with_aliases(&["org.mozilla.firefox", "firefox-esr"]),
            // Id stays "konsole" for saved Dock pins; Umi's own Terminal (with its own icon,
            // not the icon theme's utilities-terminal from its .desktop) when installed
            {
                let terminal = AppEntry::new(
                    "konsole",
                    "Терминал",
                    "Терминал",
                    IconKind::Terminal,
                    Exec(terminal_command()),
                    true,
                )
                .with_aliases(&legacy_aliases(
                    own_program("umi-terminal").is_some(),
                    "org.kde.konsole",
                    "umi-terminal",
                ));
                if own_program("umi-terminal").is_some() {
                    terminal.with_own_icon()
                } else {
                    terminal
                }
            },
            // Pinned only where installed: elsewhere they are removed below (as Firefox above)
            AppEntry::new(
                "antigravity",
                "Antigravity",
                "Разработка Пёрышко DE на ходу",
                IconKind::Antigravity,
                Exec(find_program("antigravity").unwrap_or_default()),
                true,
            ),
            AppEntry::new(
                "mousevpn",
                "MouseVPN",
                "VPN-клиент",
                IconKind::Vpn,
                Exec(find_program("mousevpn-linux-gui").unwrap_or_default()),
                true,
            ),
            // Id stays "builtin.notes" for saved Dock pins; Umi's Notes app when installed
            match own_program("umi-notes") {
                Some(cmd) => AppEntry::new(
                    "builtin.notes",
                    "Заметки",
                    "Заметки в стиле macOS",
                    IconKind::Notes,
                    Exec(cmd),
                    true,
                )
                .with_aliases(&["umi-notes"])
                .with_own_icon(),
                None => AppEntry::new(
                    "builtin.notes",
                    "Заметки",
                    "Быстрые заметки (RU / EN)",
                    IconKind::Notes,
                    BuiltinWindow(BuiltinWindowKind::QuickNotes),
                    true,
                ),
            },
            AppEntry::new(
                "builtin.preview",
                "Просмотр",
                "Изображения и документы PDF",
                IconKind::Preview,
                Exec(preview_command().unwrap_or_else(|| "umi-preview".into())),
                true,
            )
            .with_aliases(&["umi-preview"])
            .with_own_icon(),
            AppEntry::new(
                "builtin.store",
                "Магазин",
                "Каталог программ: поиск, установка и удаление",
                IconKind::Store,
                Exec(store_command().unwrap_or_default()),
                true,
            )
            .with_aliases(&["umi-store"])
            .with_own_icon(),
            AppEntry::new(
                "builtin.screencap",
                "Запись экрана",
                "Снимок и видеозапись экрана (Super+Shift+5)",
                IconKind::ScreenRecord,
                OpenScreenRecorder,
                true,
            )
            .with_aliases(&["screenshot", "screencast", "screen-recorder"])
            .with_own_icon(),
            // Id stays "builtin.monitor" for saved Dock pins; the task manager when installed
            match monitor_command() {
                Some(cmd) => AppEntry::new(
                    "builtin.monitor",
                    "Мониторинг системы",
                    "Диспетчер задач: процессы, ЦП, память, диск и сеть (Ctrl+Alt+Del)",
                    IconKind::ActivityMonitor,
                    Exec(cmd),
                    true,
                )
                .with_aliases(&["umi-monitor"])
                .with_own_icon(),
                None => AppEntry::new(
                    "builtin.monitor",
                    "Мониторинг системы",
                    "Память, окна Wayland и рендер",
                    IconKind::ActivityMonitor,
                    BuiltinWindow(BuiltinWindowKind::ActivityMonitor),
                    true,
                ),
            },
            AppEntry::new(
                "builtin.settings",
                "Системные настройки",
                "Оформление, Dock, язык и масштаб",
                IconKind::Settings,
                BuiltinWindow(BuiltinWindowKind::SystemSettings),
                true,
            ),
            AppEntry::new(
                "builtin.about",
                "Об этом компьютере",
                "Umi: version and keyboard shortcuts",
                IconKind::Umi,
                BuiltinWindow(BuiltinWindowKind::AboutUmi),
                false,
            )
            .with_own_icon(),
            AppEntry::new(
                "builtin.welcome",
                "Welcome to Umi",
                "Setup assistant: appearance and keyboard layout",
                IconKind::Umi,
                BuiltinWindow(BuiltinWindowKind::FirstRun),
                false,
            )
            .with_own_icon(),
            AppEntry::new(
                "builtin.reload",
                "Перезагрузить оболочку",
                "Обновить интерфейс без закрытия окон (Super+Shift+R)",
                IconKind::Settings,
                HotReloadShell,
                false,
            ),
        ];

        apps.retain(|a| !matches!(&a.action, Exec(cmd) if cmd.is_empty()));
        let known = apps.len();
        for dir in application_dirs() {
            Self::scan_desktop_dir(&dir, &mut apps, known);
        }

        Self { apps }
    }

    fn scan_desktop_dir(dir: &Path, out: &mut Vec<AppEntry>, known: usize) {
        let Ok(entries) = fs::read_dir(dir) else {
            return;
        };
        let active_lang = umi_ui::scale::lang();
        let name_keys = active_lang.desktop_name_keys();
        let comment_keys = active_lang.desktop_comment_keys();
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("desktop") {
                continue;
            }
            let Ok(content) = fs::read_to_string(&path) else {
                continue;
            };
            let mut name = None;
            let mut name_loc = None;
            let mut comment = None;
            let mut comment_loc = None;
            let mut exec = None;
            let mut icon_name = None;
            let mut wm_class = None;
            let mut is_game = false;
            let mut no_display = false;
            let mut in_desktop_entry = false;

            for line in content.lines() {
                let line = line.trim();
                if line.starts_with('[') {
                    in_desktop_entry = line == "[Desktop Entry]";
                    continue;
                }
                if !in_desktop_entry {
                    continue;
                }
                if let Some(v) = name_keys.iter().find_map(|k| line.strip_prefix(k)) {
                    name_loc = Some(v.trim().to_string());
                } else if let Some(v) = line.strip_prefix("Name=") {
                    name.get_or_insert_with(|| v.trim().to_string());
                } else if let Some(v) = comment_keys.iter().find_map(|k| line.strip_prefix(k)) {
                    comment_loc = Some(v.trim().to_string());
                } else if let Some(v) = line.strip_prefix("Comment=") {
                    comment.get_or_insert_with(|| v.trim().to_string());
                } else if let Some(v) = line.strip_prefix("Exec=") {
                    let cleaned = v
                        .split_whitespace()
                        .filter(|part| !part.starts_with('%'))
                        .collect::<Vec<_>>()
                        .join(" ");
                    if !cleaned.is_empty() {
                        exec = Some(cleaned);
                    }
                } else if let Some(v) = line.strip_prefix("Icon=") {
                    icon_name = Some(v.trim().to_string());
                } else if let Some(v) = line.strip_prefix("StartupWMClass=") {
                    wm_class = Some(v.trim().to_string());
                } else if let Some(v) = line.strip_prefix("Categories=") {
                    if v.split(';').any(|c| c.trim().eq_ignore_ascii_case("Game")) {
                        is_game = true;
                    }
                } else if line == "NoDisplay=true" || line == "Hidden=true" {
                    no_display = true;
                }
            }

            let stem = path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("app")
                .to_string();
            let Some(cmd) = exec else { continue };
            let candidate = AppEntry {
                id: stem.clone(),
                name: name_loc.or(name).unwrap_or_else(|| stem.clone()),
                subtitle: comment_loc.or(comment).unwrap_or_else(|| cmd.clone()),
                icon: IconKind::GenericApp,
                icon_name,
                wm_class,
                aliases: Vec::new(),
                action: AppAction::Exec(cmd),
                pinned_in_dock: false,
                own_icon: false,
                is_game: is_game && !crate::game_mode::is_launcher_app_id(&stem),
            };

            // Same program as a pinned/known entry: enrich it (icon, WM class) instead of
            // adding a duplicate. Matching by executable is limited to Umi's own entries:
            // Steam game shortcuts all run `steam steam://rungameid/…` and would otherwise
            // swallow steam.desktop (or each other), depending on directory order.
            let exe = candidate.exec_basename();
            let snap = snap_app_name(&stem);
            if let Some(existing) = out.iter_mut().enumerate().find_map(|(i, a)| {
                (a.id.eq_ignore_ascii_case(&stem)
                    || a.aliases.iter().any(|x| x.eq_ignore_ascii_case(&stem))
                    || snap.is_some_and(|n| {
                        a.id.eq_ignore_ascii_case(n)
                            || a.aliases.iter().any(|x| x.eq_ignore_ascii_case(n))
                    })
                    || (i < known && exe.is_some() && a.exec_basename() == exe))
                    .then_some(a)
            }) {
                if existing.icon_name.is_none() && !existing.own_icon {
                    existing.icon_name = candidate.icon_name.clone();
                }
                if existing.wm_class.is_none() {
                    existing.wm_class = candidate.wm_class.clone();
                }
                if !existing
                    .aliases
                    .iter()
                    .any(|x| x.eq_ignore_ascii_case(&stem))
                {
                    existing.aliases.push(stem);
                }
                continue;
            }
            if no_display {
                // Still useful to match windows (e.g. URL handlers), but never listed
                continue;
            }
            out.push(candidate);
        }
    }

    /// The app a Wayland window belongs to, from its app_id
    pub fn app_for_app_id(&self, app_id: &str) -> Option<usize> {
        if app_id.is_empty() {
            return None;
        }
        let a = app_id.to_lowercase();
        let tail = a.rsplit('.').next().unwrap_or(&a).to_string();
        let matches = |e: &AppEntry, key: &str| {
            e.id.eq_ignore_ascii_case(key)
                || e.aliases.iter().any(|x| x.eq_ignore_ascii_case(key))
                || e.wm_class
                    .as_deref()
                    .is_some_and(|w| w.eq_ignore_ascii_case(key))
                || e.exec_basename().as_deref() == Some(key)
        };
        self.apps
            .iter()
            .position(|e| matches(e, &a))
            .or_else(|| self.apps.iter().position(|e| matches(e, &tail)))
    }

    /// Default Dock contents (used until the user rearranges the Dock)
    /// Umi's own apps, first in Launchpad in this order.
    pub const CORE: [&'static str; 5] = [
        "dolphin",
        "konsole",
        "builtin.notes",
        "builtin.settings",
        "builtin.monitor",
    ];
    /// Always in the Dock, like Finder on macOS.
    pub const PERMANENT: &'static str = "dolphin";

    pub fn default_pins(&self) -> Vec<String> {
        self.apps
            .iter()
            .filter(|a| a.pinned_in_dock)
            .map(|a| a.id.clone())
            .collect()
    }

    pub fn index_of(&self, id: &str) -> Option<usize> {
        self.apps.iter().position(|a| a.id == id)
    }

    /// Apps shown in Launchpad: everything launchable, alphabetically, optionally filtered
    pub fn launchpad_apps(&self, query: &str) -> Vec<usize> {
        let q = query.trim().to_lowercase();
        let mut list: Vec<usize> = self
            .apps
            .iter()
            .enumerate()
            .filter(|(_, a)| {
                matches!(
                    a.action,
                    AppAction::Exec(_)
                        | AppAction::BuiltinWindow(_)
                        | AppAction::OpenScreenRecorder
                )
            })
            .filter(|(_, a)| {
                q.is_empty()
                    || a.name.to_lowercase().contains(&q)
                    || a.id.to_lowercase().contains(&q)
            })
            .map(|(i, _)| i)
            .collect();
        let rank = |i: usize| {
            Self::CORE
                .iter()
                .position(|c| *c == self.apps[i].id)
                .unwrap_or(Self::CORE.len())
        };
        list.sort_by_cached_key(|&i| (rank(i), self.apps[i].name.to_lowercase()));
        list
    }

    pub fn search(&self, query: &str) -> Vec<&AppEntry> {
        let q = query.trim().to_lowercase();
        if q.is_empty() {
            return self.apps.iter().take(7).collect();
        }
        let mut matches: Vec<(i32, &AppEntry)> = self
            .apps
            .iter()
            .filter_map(|app| {
                let name_l = app.name.to_lowercase();
                let sub_l = app.subtitle.to_lowercase();
                let id_l = app.id.to_lowercase();
                if name_l.starts_with(&q) || id_l.starts_with(&q) {
                    Some((100, app))
                } else if name_l.contains(&q) || id_l.contains(&q) {
                    Some((70, app))
                } else if sub_l.contains(&q) {
                    Some((40, app))
                } else {
                    None
                }
            })
            .collect();
        matches.sort_by(|a, b| b.0.cmp(&a.0));
        matches.into_iter().map(|(_, a)| a).take(7).collect()
    }
}

/// Cursor theme/size handed to programs started from now on (XCURSOR_THEME/XCURSOR_SIZE).
static CURSOR_ENV: std::sync::Mutex<Option<(String, u32)>> = std::sync::Mutex::new(None);

pub fn set_cursor_env(theme: String, size: u32) {
    *CURSOR_ENV.lock().unwrap() = Some((theme, size));
}

/// Spawns an external command connected to our compositor's Wayland socket
/// Chromium and Electron programs (Codex, Chrome, VS Code, Discord…) no longer read
/// ELECTRON_OZONE_PLATFORM_HINT and run through XWayland, upscaled and blurry on HiDPI. Their
/// install folder holds Chromium's resource packs: such a program gets the Wayland flags and
/// runs natively, crisp and with fractional scaling. Shell constructs are left alone.
fn chromium_wayland_flags(cmd: &str, search_path: &str) -> Option<&'static str> {
    if cmd.contains("--ozone-platform") || cmd.contains(|c| ";&|<>`$(){}\n".contains(c)) {
        return None;
    }
    let program = cmd
        .split_whitespace()
        .find(|t| !t.contains('=') && *t != "env")?
        .trim_matches(|c| c == '\'' || c == '"');
    let path = if program.contains('/') {
        PathBuf::from(program)
    } else {
        std::env::split_paths(search_path)
            .map(|d| d.join(program))
            .find(|p| p.is_file())?
    };
    let real = std::fs::canonicalize(path).ok()?;
    let dir = real.parent()?;
    // The launcher sits next to the packs (Chrome, Codex) or one level below (VS Code's bin/)
    let chromium = [Some(dir), dir.parent()]
        .into_iter()
        .flatten()
        .any(|d| d.join("chrome_100_percent.pak").is_file() && d.join("resources.pak").is_file());
    chromium.then_some(" --ozone-platform=wayland --enable-wayland-ime")
}

fn larvis_snap_profile(browser: &str) -> Option<PathBuf> {
    std::path::Path::new("/snap/bin")
        .join(browser)
        .exists()
        .then(|| {
            PathBuf::from(std::env::var_os("HOME").unwrap_or_default())
                .join("snap")
                .join(browser)
                .join("common/larvis-profile")
        })
}

pub fn prepare_larvis_profiles(profile: &std::path::Path) -> std::io::Result<()> {
    // Firefox requires an existing directory when passed an explicit profile.
    std::fs::create_dir_all(profile.join("firefox"))?;
    if let Some(path) = larvis_snap_profile("firefox") {
        std::fs::create_dir_all(path)?;
    }
    Ok(())
}

/// Prevent single-instance browsers from forwarding launches to the host profile.
fn larvis_browser_command(command: &str, profile: &std::path::Path) -> String {
    let executable = command
        .split_whitespace()
        .find(|word| *word != "env" && !word.contains('='))
        .unwrap_or_default()
        .trim_matches(['\'', '"'])
        .rsplit('/')
        .next()
        .unwrap_or_default();
    let snap = match executable {
        "firefox" => larvis_snap_profile("firefox").map(|path| ("firefox", path)),
        "chromium" | "chromium-browser" => {
            larvis_snap_profile("chromium").map(|path| ("chromium", path))
        }
        _ => None,
    };
    let (flag, dir) = match executable {
        "firefox" => (
            "--profile ",
            snap.as_ref()
                .map_or_else(|| profile.join("firefox"), |(_, path)| path.clone()),
        ),
        "firefox-esr" => ("--profile ", profile.join("firefox")),
        "chromium" | "chromium-browser" => (
            "--no-first-run --ozone-platform=wayland --user-data-dir=",
            snap.as_ref()
                .map_or_else(|| profile.join("chromium"), |(_, path)| path.clone()),
        ),
        "google-chrome"
        | "google-chrome-stable"
        | "google-chrome-beta"
        | "google-chrome-unstable"
        | "brave-browser"
        | "microsoft-edge"
        | "microsoft-edge-stable"
        | "vivaldi"
        | "vivaldi-stable" => (
            "--no-first-run --ozone-platform=wayland --user-data-dir=",
            profile.join(executable),
        ),
        _ => return command.to_owned(),
    };
    let quoted = dir.to_string_lossy().replace('\'', "'\\''");
    let line = format!("{command} {flag}'{quoted}'");
    if let Some((app, _)) = snap {
        // Snap's launcher needs its own user scope. Create it without switching the
        // browser back to the host session bus.
        static NEXT_SCOPE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let serial = NEXT_SCOPE.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let pid = std::process::id();
        let quoted = line.replace('\'', "'\\''");
        return format!("exec systemd-run --user --scope --quiet --unit=snap.{app}.{app}-larvis-{pid}-{serial}.scope sh -c '{quoted}'");
    }
    line
}

pub fn spawn_wayland_command(cmd_line: &str, wayland_socket: &str) -> bool {
    spawn_wayland_app_with_token(cmd_line, wayland_socket, None).is_some()
}

/// Spawns a Wayland app, optionally carrying a compositor-minted `XDG_ACTIVATION_TOKEN`
/// so single-instance apps (VS Code, Chrome, Telegram…) raise cleanly on re-launch.
pub fn spawn_wayland_app_with_token(
    cmd_line: &str,
    wayland_socket: &str,
    activation_token: Option<&str>,
) -> Option<i32> {
    let trimmed = cmd_line.trim();
    if trimmed.is_empty() {
        return None;
    }

    let current_path = std::env::var("PATH").unwrap_or_else(|_| "/usr/local/bin:/usr/bin".into());
    let home = std::env::var("HOME").unwrap_or_else(|_| "/home/zumka".into());
    let enriched_path =
        format!("{home}/.cargo/bin:{home}/.local/bin:/usr/local/bin:{current_path}");
    let mut line = match chromium_wayland_flags(trimmed, &enriched_path) {
        Some(flags) => format!("{trimmed}{flags}"),
        None => trimmed.to_string(),
    };

    if let Some(profile) = std::env::var_os("UMI_LARVIS_PROFILE") {
        line = larvis_browser_command(&line, std::path::Path::new(&profile));
    }

    // Isolate each launched app (and all its early-forked Zygote/GPU/Wine children) in its own
    // `app.slice` transient `.scope` when user systemd is up. Snap and Flatpak create their own.
    let use_systemd_scope = std::env::var_os("UMI_LARVIS_PROFILE").is_none()
        && std::env::var_os("UMI_DEBUG_INPUT_ONLY").is_none()
        && std::env::var_os("UMI_DEBUG_CHECK").is_none()
        && std::env::var_os("UMI_DEBUG_OPEN").is_none()
        && std::env::var_os("UMI_DEBUG_SCREENSHOT").is_none()
        && std::env::var_os("XDG_RUNTIME_DIR")
            .is_some_and(|d| Path::new(&d).join("systemd/private").exists())
        && Path::new("/usr/bin/systemd-run").is_file()
        && !line.contains("systemd-run")
        && !line.starts_with("/snap/bin/")
        && !line.contains(" /snap/bin/")
        && !line.starts_with("snap ")
        && !line.starts_with("flatpak ");

    let mut command = if use_systemd_scope {
        let mut c = Command::new("/usr/bin/systemd-run");
        c.args([
            "--user",
            "--scope",
            "--quiet",
            "--collect",
            "--slice=app.slice",
            "--",
            "sh",
            "-c",
            "c=$UMI_LAUNCH_CMD; unset UMI_LAUNCH_CMD; eval \"$c\"",
        ])
        .env("UMI_LAUNCH_CMD", &line);
        c
    } else {
        let mut c = Command::new("sh");
        c.arg("-c").arg(&line);
        c
    };
    if let Some((theme, size)) = CURSOR_ENV.lock().unwrap().clone() {
        command
            .env("XCURSOR_THEME", theme)
            .env("XCURSOR_SIZE", size.to_string());
    }
    if let Some(token) = activation_token {
        command
            .env("XDG_ACTIVATION_TOKEN", token)
            .env("DESKTOP_STARTUP_ID", token);
    }
    // X programs go to our XWayland, never to a host X server of a nested run
    match crate::xwayland::display() {
        Some(display) => {
            command.env("DISPLAY", display);
        }
        None if std::env::var_os("UMI_XWAYLAND").is_some() => {
            command.env_remove("DISPLAY");
        }
        None => {}
    }
    let region_locale = umi_ui::scale::region().locale_code();
    command
        .env("PATH", enriched_path)
        .env("WAYLAND_DISPLAY", wayland_socket)
        .env("XDG_SESSION_TYPE", "wayland")
        .env("XDG_DATA_DIRS", session_data_dirs())
        .env("XDG_CURRENT_DESKTOP", "Umi")
        .env("LANGUAGE", umi_ui::scale::lang().id())
        .env("LC_TIME", region_locale)
        .env("LC_MEASUREMENT", region_locale)
        .env("QT_QPA_PLATFORM", "wayland;xcb")
        .env("GDK_BACKEND", "wayland,x11")
        .env("GTK_USE_PORTAL", "1")
        .env("PLASMA_INTEGRATION_USE_PORTAL", "1")
        .env(
            "QT_QPA_PLATFORMTHEME",
            std::env::var("QT_QPA_PLATFORMTHEME").unwrap_or_else(|_| "xdgdesktopportal".into()),
        )
        .env("MOZ_ENABLE_WAYLAND", "1")
        .env("ELECTRON_OZONE_PLATFORM_HINT", "auto")
        .env("WEBKIT_DISABLE_DMABUF_RENDERER", "1")
        .stdin(Stdio::null());
    let (stdout, stderr) = app_log();
    command.stdout(stdout).stderr(stderr);
    tracing::info!("Запуск: {line}");
    umi_ui::process::new_session(&mut command)
        .spawn()
        .map(|child| {
            umi_ui::process::remember_session(&child);
            let pid = child.id() as i32;
            enqueue_reap(child, line.clone());
            pid
        })
        .inspect_err(|e| tracing::warn!("Не удалось запустить {line}: {e}"))
        .ok()
}

/// Single lazy reaper thread for all launched apps: sleeps in `poll(2)` via `pidfd_open`
/// (0 % CPU in idle, one 32 KiB thread regardless of how many programs are running).
fn enqueue_reap(mut child: std::process::Child, line: String) {
    use std::io::{Read, Write};
    use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
    struct Reaper {
        tx: std::sync::mpsc::Sender<(std::process::Child, std::time::Instant, String)>,
        wake: std::sync::Mutex<std::io::PipeWriter>,
    }
    static REAPER: std::sync::OnceLock<Option<Reaper>> = std::sync::OnceLock::new();
    let reaper = REAPER.get_or_init(|| {
        let (mut wake_r, wake_w) = std::io::pipe().ok()?;
        unsafe {
            let flags = libc::fcntl(wake_r.as_raw_fd(), libc::F_GETFL);
            if flags >= 0 {
                libc::fcntl(wake_r.as_raw_fd(), libc::F_SETFL, flags | libc::O_NONBLOCK);
            }
        }
        let (tx, rx) = std::sync::mpsc::channel::<(std::process::Child, std::time::Instant, String)>();
        std::thread::Builder::new()
            .name("umi-reaper".into())
            .stack_size(64 * 1024)
            .spawn(move || {
                let mut active: Vec<(std::process::Child, Option<OwnedFd>, std::time::Instant, String)> = Vec::new();
                let mut fds = Vec::new();
                let mut scratch = [0u8; 64];
                loop {
                    while let Ok((c, started, cmd)) = rx.try_recv() {
                        let raw = unsafe { libc::syscall(libc::SYS_pidfd_open, c.id() as libc::pid_t, 0) };
                        let pidfd = (raw >= 0).then(|| unsafe { OwnedFd::from_raw_fd(raw as i32) });
                        active.push((c, pidfd, started, cmd));
                    }
                    let mut i = 0;
                    while i < active.len() {
                        match active[i].0.try_wait() {
                            Ok(Some(status)) => {
                                let (_, _, started, cmd) = active.swap_remove(i);
                                let secs = started.elapsed().as_secs_f32();
                                if secs < 15.0 {
                                    if status.success() {
                                        tracing::info!("Программа вышла через {secs:.1} с: {cmd}");
                                    } else {
                                        tracing::warn!("Программа завершилась через {secs:.1} с ({status}): {cmd}; вывод в apps.log");
                                    }
                                }
                            }
                            Err(e) => {
                                let (_, _, _, cmd) = active.swap_remove(i);
                                tracing::warn!("Программа: {e}: {cmd}");
                            }
                            Ok(None) => i += 1,
                        }
                    }
                    fds.clear();
                    fds.push(libc::pollfd { fd: wake_r.as_raw_fd(), events: libc::POLLIN, revents: 0 });
                    let mut all_pidfd = true;
                    for (_, pidfd, _, _) in &active {
                        if let Some(fd) = pidfd {
                            fds.push(libc::pollfd { fd: fd.as_raw_fd(), events: libc::POLLIN, revents: 0 });
                        } else {
                            all_pidfd = false;
                        }
                    }
                    let timeout = if active.is_empty() || all_pidfd { -1 } else { 500 };
                    let _ = unsafe { libc::poll(fds.as_mut_ptr(), fds.len() as libc::nfds_t, timeout) };
                    while matches!(wake_r.read(&mut scratch), Ok(n) if n > 0) {}
                }
            })
            .ok()?;
        Some(Reaper { tx, wake: std::sync::Mutex::new(wake_w) })
    });
    let started = std::time::Instant::now();
    if let Some(r) = reaper {
        if r.tx.send((child, started, line)).is_ok() {
            if let Ok(mut w) = r.wake.lock() {
                let _ = w.write_all(&[1]);
            }
            return;
        }
        return;
    }
    let _ = std::thread::Builder::new()
        .name("umi-reaper".into())
        .stack_size(32 * 1024)
        .spawn(move || {
            let _ = child.wait();
        });
}

/// Output of launched programs: ~/.local/state/umi/apps.log, so a program that will
/// not start leaves its reason somewhere. The previous login's log is kept as apps.log.old.
fn app_log() -> (Stdio, Stdio) {
    let path = app_log_path();
    let file = path.as_ref().and_then(|p| {
        fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(p)
            .ok()
    });
    match file.and_then(|f| Some((f.try_clone().ok()?, f))) {
        Some((out, err)) => (out.into(), err.into()),
        None => (Stdio::null(), Stdio::null()),
    }
}

fn app_log_path() -> &'static Option<PathBuf> {
    static PATH: std::sync::OnceLock<Option<PathBuf>> = std::sync::OnceLock::new();
    PATH.get_or_init(|| {
        let dir = std::env::var_os("XDG_STATE_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/state")))?
            .join("umi");
        fs::create_dir_all(&dir).ok()?;
        let path = dir.join("apps.log");
        let _ = fs::rename(&path, dir.join("apps.log.old"));
        Some(path)
    })
}

/// Session logs stay under this size during a long session
const LOG_LIMIT: u64 = 4 * 1024 * 1024;

/// Keeps apps.log and the compositor's own drm.log bounded during a multi-day session.
/// Renaming does not help: Chromium/Electron and the compositor keep writing into their
/// inherited O_APPEND descriptors. So the content moves to `<name>.old` and the file is
/// truncated in place; those descriptors continue at its new end. Called from the minute
/// housekeeping tick: two `stat`s inline, the copy on a short-lived thread.
pub fn trim_session_logs() {
    static BUSY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    static LAST: std::sync::Mutex<Option<std::time::Instant>> = std::sync::Mutex::new(None);
    {
        let Ok(mut last) = LAST.lock() else { return };
        if last.is_some_and(|t| t.elapsed() < std::time::Duration::from_secs(55)) {
            return;
        }
        *last = Some(std::time::Instant::now());
    }
    let mut logs: Vec<PathBuf> = Vec::new();
    if let Some(p) = app_log_path() {
        logs.push(p.clone());
    }
    // drm.log: our stderr, only when it is a regular file opened for appending (`>>`):
    // truncating a descriptor without O_APPEND would leave its offset past the end
    let append = unsafe { libc::fcntl(2, libc::F_GETFL) };
    if append >= 0 && append & libc::O_APPEND != 0 {
        if let Ok(p) = fs::read_link("/proc/self/fd/2") {
            if !logs.contains(&p) {
                logs.push(p);
            }
        }
    }
    logs.retain(|p| fs::metadata(p).is_ok_and(|m| m.is_file() && m.len() > LOG_LIMIT));
    if logs.is_empty() || BUSY.swap(true, std::sync::atomic::Ordering::AcqRel) {
        return;
    }
    let spawned = std::thread::Builder::new()
        .name("umi-logtrim".into())
        .stack_size(64 * 1024)
        .spawn(move || {
            for p in logs {
                if let Err(e) = trim_log(&p) {
                    tracing::debug!("Не удалось обрезать {}: {e}", p.display());
                }
            }
            BUSY.store(false, std::sync::atomic::Ordering::Release);
        });
    if spawned.is_err() {
        BUSY.store(false, std::sync::atomic::Ordering::Release);
    }
}

fn trim_log(path: &std::path::Path) -> std::io::Result<()> {
    let mut old = path.as_os_str().to_owned();
    old.push(".old");
    let old = PathBuf::from(old);
    let mut src = fs::File::open(path)?;
    let mut dst = fs::File::create(&old)?;
    std::io::copy(&mut src, &mut dst)?;
    // Lines written between the copy and here are lost; acceptable for a log
    fs::OpenOptions::new().write(true).open(path)?.set_len(0)
}

/// External polkit agent, used when Umi's own agent cannot register.
pub fn spawn_polkit_fallback(wayland_socket: &str) {
    let polkit_cmd =
        "killall -q lxqt-policykit-agent polkit-kde-authentication-agent-1 2>/dev/null; \
        sleep 0.15; \
        if command -v lxqt-policykit-agent >/dev/null 2>&1; then \
            exec lxqt-policykit-agent; \
        elif [ -x /usr/lib/polkit-kde-authentication-agent-1 ]; then \
            exec /usr/lib/polkit-kde-authentication-agent-1; \
        fi";
    spawn_wayland_command(polkit_cmd, wayland_socket);
}

/// Starts essential background session daemons (Polkit Authentication Agent for VPN/pkexec, D-Bus env)
pub fn spawn_session_services(wayland_socket: &str, is_standalone: bool) {
    if is_standalone {
        crate::file_portal::session_start(wayland_socket.to_owned());
        crate::file_manager1::start(wayland_socket.to_owned());
    } else {
        // Even in nested mode, ensure a Polkit agent is running if none is active
        let polkit_fallback = "pgrep -u \"$(id -u)\" -f 'lxqt-policykit-agent|polkit-kde-authentication-agent-1' >/dev/null 2>&1 || \
            if command -v lxqt-policykit-agent >/dev/null 2>&1; then \
                exec lxqt-policykit-agent; \
            elif [ -x /usr/lib/polkit-kde-authentication-agent-1 ]; then \
                exec /usr/lib/polkit-kde-authentication-agent-1; \
            fi";
        spawn_wayland_command(polkit_fallback, wayland_socket);
    }
}

/// Evaluates simple math expressions in Spotlight (e.g. "1920 * 1080", "256 / 8 + 14")
pub fn eval_spotlight_math(expr: &str) -> Option<String> {
    let s = expr.trim().replace(',', ".");
    if s.is_empty()
        || !s.chars().any(|c| matches!(c, '+' | '-' | '*' | '/'))
        || !s.chars().all(|c| {
            c.is_ascii_digit() || matches!(c, '+' | '-' | '*' | '/' | '.' | ' ' | '(' | ')')
        })
    {
        return None;
    }

    // Simple recursive descent parser for +, -, *, /, ()
    struct Parser<'a> {
        bytes: &'a [u8],
        pos: usize,
    }
    impl<'a> Parser<'a> {
        fn skip_ws(&mut self) {
            while self.pos < self.bytes.len() && self.bytes[self.pos] == b' ' {
                self.pos += 1;
            }
        }
        fn parse_expr(&mut self) -> Option<f64> {
            let mut val = self.parse_term()?;
            loop {
                self.skip_ws();
                if self.pos >= self.bytes.len() {
                    break;
                }
                match self.bytes[self.pos] {
                    b'+' => {
                        self.pos += 1;
                        val += self.parse_term()?;
                    }
                    b'-' => {
                        self.pos += 1;
                        val -= self.parse_term()?;
                    }
                    _ => break,
                }
            }
            Some(val)
        }
        fn parse_term(&mut self) -> Option<f64> {
            let mut val = self.parse_factor()?;
            loop {
                self.skip_ws();
                if self.pos >= self.bytes.len() {
                    break;
                }
                match self.bytes[self.pos] {
                    b'*' => {
                        self.pos += 1;
                        val *= self.parse_factor()?;
                    }
                    b'/' => {
                        self.pos += 1;
                        let rhs = self.parse_factor()?;
                        if rhs.abs() < 1e-12 {
                            return None;
                        }
                        val /= rhs;
                    }
                    _ => break,
                }
            }
            Some(val)
        }
        fn parse_factor(&mut self) -> Option<f64> {
            self.skip_ws();
            if self.pos >= self.bytes.len() {
                return None;
            }
            if self.bytes[self.pos] == b'(' {
                self.pos += 1;
                let v = self.parse_expr()?;
                self.skip_ws();
                if self.pos >= self.bytes.len() || self.bytes[self.pos] != b')' {
                    return None;
                }
                self.pos += 1;
                return Some(v);
            }
            let start = self.pos;
            if self.bytes[self.pos] == b'-' {
                self.pos += 1;
            }
            while self.pos < self.bytes.len()
                && (self.bytes[self.pos].is_ascii_digit() || self.bytes[self.pos] == b'.')
            {
                self.pos += 1;
            }
            if self.pos == start {
                return None;
            }
            std::str::from_utf8(&self.bytes[start..self.pos])
                .ok()?
                .parse::<f64>()
                .ok()
        }
    }

    let mut p = Parser {
        bytes: s.as_bytes(),
        pos: 0,
    };
    let res = p.parse_expr()?;
    p.skip_ws();
    if p.pos != p.bytes.len() || !res.is_finite() {
        return None;
    }
    if (res - res.round()).abs() < 1e-9 {
        Some(format!("{}", res.round() as i64))
    } else {
        Some(
            format!("{:.4}", res)
                .trim_end_matches('0')
                .trim_end_matches('.')
                .to_string(),
        )
    }
}

/// Draws a procedural macOS-style squircle icon (for built-in apps and as a fallback)
#[allow(clippy::too_many_arguments)]
/// Closed gear outline: `teeth` trapezoid teeth between radii `inner` and `outer`.
fn gear_path(cx: f32, cy: f32, inner: f32, outer: f32, teeth: usize) -> Option<tiny_skia::Path> {
    let mut b = tiny_skia::PathBuilder::new();
    let step = std::f32::consts::TAU / teeth as f32;
    for i in 0..teeth {
        let a = i as f32 * step - std::f32::consts::FRAC_PI_2;
        // root → flank up → tip → flank down (tips narrower than roots)
        let pts = [
            (a, inner),
            (a + step * 0.16, outer),
            (a + step * 0.44, outer),
            (a + step * 0.60, inner),
        ];
        for (k, (ang, r)) in pts.into_iter().enumerate() {
            let (px, py) = (cx + ang.cos() * r, cy + ang.sin() * r);
            if i == 0 && k == 0 {
                b.move_to(px, py);
            } else {
                b.line_to(px, py);
            }
        }
        // Root arc to the next tooth
        let next = a + step;
        let mid = a + step * 0.80;
        b.quad_to(
            cx + mid.cos() * inner * 1.02,
            cy + mid.sin() * inner * 1.02,
            cx + next.cos() * inner,
            cy + next.sin() * inner,
        );
    }
    b.close();
    b.finish()
}

/// System Settings: brushed-metal tile, graphite gear with a recessed ring and an inner gear.
fn draw_settings_icon(pm: &mut PixmapMut, x: f32, y: f32, size: f32) {
    let k = size;
    // Cool mid-grey squircle tile
    fill_squircle_gradient(
        pm,
        x,
        y,
        size,
        rgba(156, 156, 160, 255),
        rgba(126, 126, 130, 255),
    );
    let (cx, cy) = (x + k * 0.5, y + k * 0.5);
    let grad =
        |pm: &mut PixmapMut, path: Option<tiny_skia::Path>, r: f32, top: Color, bottom: Color| {
            if let Some(path) = path {
                fill_path_gradient(pm, &path, cy - k * r, cy + k * r, top, bottom);
            }
        };
    // Inner smaller grey gear behind the white outer gear
    grad(
        pm,
        gear_path(cx, cy, k * 0.195, k * 0.255, 22),
        0.26,
        rgba(198, 200, 204, 255),
        rgba(150, 152, 158, 255),
    );
    fill_circle(pm, cx, cy, k * 0.165, rgba(138, 140, 144, 255));
    // Soft shadow under the outer white gear
    if let Some(shadow) = gear_path(cx, cy + k * 0.012, k * 0.345, k * 0.405, 30) {
        fill_path_gradient(pm, &shadow, y, y + k, rgba(0, 0, 0, 50), rgba(0, 0, 0, 50));
    }
    // White/silver outer gear body
    grad(
        pm,
        gear_path(cx, cy, k * 0.345, k * 0.405, 30),
        0.41,
        rgba(255, 255, 255, 255),
        rgba(236, 238, 242, 255),
    );
    // Cut out the interior of the outer gear so the inner grey gear shows through
    fill_circle(pm, cx, cy, k * 0.295, rgba(142, 142, 146, 255));
    // Re-draw inner grey gear cleanly inside the cutout
    grad(
        pm,
        gear_path(cx, cy, k * 0.185, k * 0.245, 20),
        0.25,
        rgba(202, 204, 208, 255),
        rgba(156, 158, 164, 255),
    );
    fill_circle(pm, cx, cy, k * 0.145, rgba(140, 140, 144, 255));
    // Three crisp white spokes meeting at the center hub
    let spoke_w = (k * 0.068).max(2.0);
    for deg in [-110.0_f32, 0.0, 110.0] {
        let rad = deg.to_radians();
        stroke_line(
            pm,
            cx,
            cy,
            cx + rad.cos() * k * 0.31,
            cy + rad.sin() * k * 0.31,
            spoke_w,
            rgba(250, 251, 254, 255),
        );
    }
    // Center hub + hole
    fill_circle(pm, cx, cy, k * 0.062, rgba(250, 251, 254, 255));
    fill_circle(pm, cx, cy, k * 0.028, rgba(128, 128, 134, 255));
}

/// The Dock trash: smooth frosted translucent white/grey bin; colorful crumpled paper when full.
fn draw_trash(pm: &mut PixmapMut, x: f32, y: f32, size: f32, full: bool) {
    let k = size;
    let oval = |cx: f32, cy: f32, rx: f32, ry: f32| {
        tiny_skia::Rect::from_xywh(
            x + k * (cx - rx),
            y + k * (cy - ry),
            k * rx * 2.0,
            k * ry * 2.0,
        )
        .and_then(tiny_skia::PathBuilder::from_oval)
    };
    let fill = |pm: &mut PixmapMut,
                path: Option<tiny_skia::Path>,
                y0: f32,
                y1: f32,
                top: Color,
                bottom: Color| {
        if let Some(path) = path {
            fill_path_gradient(pm, &path, y + k * y0, y + k * y1, top, bottom);
        }
    };
    // Soft contact shadow underneath the bin.
    for (i, a) in [(0.0, 20u8), (0.02, 14), (0.04, 9)] {
        fill(
            pm,
            oval(0.5, 0.945, 0.27 + i, 0.032 + i * 0.4),
            0.90,
            1.0,
            rgba(0, 0, 0, a),
            rgba(0, 0, 0, a),
        );
    }
    // Opening interior (darker recessed grey).
    fill(
        pm,
        oval(0.5, 0.165, 0.35, 0.068),
        0.095,
        0.235,
        rgba(170, 174, 180, 255),
        rgba(205, 208, 214, 255),
    );
    // Crumpled colorful papers sitting inside the opening when full.
    if full {
        // Grey crumpled paper (left)
        fill(
            pm,
            oval(0.30, 0.145, 0.115, 0.075),
            0.07,
            0.22,
            rgba(232, 234, 238, 255),
            rgba(166, 170, 176, 255),
        );
        // Yellow crumpled paper (mid-left)
        fill(
            pm,
            oval(0.45, 0.175, 0.07, 0.055),
            0.12,
            0.23,
            rgba(255, 224, 52, 255),
            rgba(230, 186, 16, 255),
        );
        // Rainbow/gradient paper (center-right)
        fill(
            pm,
            oval(0.58, 0.145, 0.12, 0.085),
            0.06,
            0.23,
            rgba(0, 180, 255, 255),
            rgba(255, 92, 130, 255),
        );
        // Bright blue crumpled paper (right)
        fill(
            pm,
            oval(0.75, 0.165, 0.075, 0.068),
            0.095,
            0.235,
            rgba(46, 184, 248, 255),
            rgba(18, 128, 210, 255),
        );
    }
    // Smooth tapered frosted body.
    let mut body = tiny_skia::PathBuilder::new();
    let (l0, r0, top) = (0.14, 0.86, 0.17);
    let (l1, r1, bottom) = (0.215, 0.785, 0.90);
    body.move_to(x + k * l0, y + k * top);
    body.line_to(x + k * r0, y + k * top);
    body.line_to(x + k * r1, y + k * (bottom - 0.03));
    body.quad_to(
        x + k * (r1 - 0.01),
        y + k * (bottom + 0.025),
        x + k * 0.5,
        y + k * (bottom + 0.025),
    );
    body.quad_to(
        x + k * (l1 + 0.01),
        y + k * (bottom + 0.025),
        x + k * l1,
        y + k * (bottom - 0.03),
    );
    body.close();
    let body = body.finish();
    fill(
        pm,
        body.clone(),
        top,
        bottom,
        rgba(232, 234, 238, if full { 226 } else { 250 }),
        rgba(218, 220, 226, if full { 238 } else { 252 }),
    );
    // Subtle translucent side shading on the frosted body.
    let band = |pm: &mut PixmapMut, f0: f32, f1: f32, color: Color| {
        let mut b = tiny_skia::PathBuilder::new();
        let lerp = |l: f32, r: f32, f: f32| l + (r - l) * f;
        b.move_to(x + k * lerp(l0, r0, f0), y + k * top);
        b.line_to(x + k * lerp(l0, r0, f1), y + k * top);
        b.line_to(x + k * lerp(l1, r1, f1), y + k * bottom);
        b.line_to(x + k * lerp(l1, r1, f0), y + k * bottom);
        b.close();
        if let Some(path) = b.finish() {
            fill_path_gradient(pm, &path, y + k * top, y + k * bottom, color, color);
        }
    };
    band(pm, 0.02, 0.16, rgba(255, 255, 255, 95));
    band(pm, 0.84, 0.98, rgba(90, 96, 108, 30));
    // Crisp white top rim stroke.
    if let Some(rim_path) = oval(0.5, 0.165, 0.36, 0.072) {
        let mut paint = tiny_skia::Paint::default();
        paint.set_color(rgba(248, 250, 252, 255));
        paint.anti_alias = true;
        pm.stroke_path(
            &rim_path,
            &paint,
            &tiny_skia::Stroke {
                width: (k * 0.024).max(1.2),
                ..Default::default()
            },
            crate::theme::scale_transform(),
            None,
        );
    }
    if let Some(path) = body {
        let mut paint = tiny_skia::Paint::default();
        paint.set_color(rgba(140, 146, 156, 90));
        paint.anti_alias = true;
        pm.stroke_path(
            &path,
            &paint,
            &tiny_skia::Stroke {
                width: (k * 0.008).max(0.6),
                ..Default::default()
            },
            crate::theme::scale_transform(),
            None,
        );
    }
}

pub fn draw_app_icon(
    pixmap: &mut PixmapMut,
    fonts: &mut FontSystem,
    kind: IconKind,
    label: &str,
    x: f32,
    y: f32,
    size: f32,
) {
    let tile = |pm: &mut PixmapMut, top: Color, bottom: Color| {
        fill_squircle_gradient(pm, x, y, size, top, bottom);
    };

    if matches!(kind, IconKind::TrashEmpty | IconKind::TrashFull) {
        draw_trash(pixmap, x, y, size, kind == IconKind::TrashFull);
        return;
    }
    match kind {
        IconKind::Finder => {
            // Files: a light folder on a deep-blue tile, in the same depth/gradient
            // language as the other Tahoe tiles (own design, not Apple's Finder face).
            tile(pixmap, rgba(64, 172, 255, 255), rgba(0, 88, 224, 255));
            let (fx, fw) = (x + size * 0.17, size * 0.66);
            fill_rounded_rect(
                pixmap,
                fx,
                y + size * 0.33,
                fw,
                size * 0.47,
                size * 0.07,
                rgba(0, 40, 110, 60),
            );
            let back = rgba(176, 218, 255, 255);
            fill_rounded_rect(
                pixmap,
                fx,
                y + size * 0.235,
                size * 0.29,
                size * 0.14,
                size * 0.045,
                back,
            );
            fill_rounded_rect(
                pixmap,
                fx,
                y + size * 0.29,
                fw,
                size * 0.46,
                size * 0.065,
                back,
            );
            if let Some(front) =
                crate::theme::rounded_rect_path(fx, y + size * 0.37, fw, size * 0.39, size * 0.065)
            {
                crate::theme::fill_path_gradient(
                    pixmap,
                    &front,
                    y + size * 0.37,
                    y + size * 0.76,
                    rgba(255, 255, 255, 255),
                    rgba(214, 235, 255, 255),
                );
            }
            stroke_line(
                pixmap,
                fx + size * 0.05,
                y + size * 0.383,
                fx + fw - size * 0.05,
                y + size * 0.383,
                size * 0.012,
                rgba(255, 255, 255, 230),
            );
        }
        IconKind::Terminal => {
            // Matte near-black tile with subtle top sheen, silver '>' prompt, and metallic '_' bar
            tile(pixmap, rgba(44, 44, 46, 255), rgba(14, 14, 16, 255));
            if let Some(sheen) = crate::theme::squircle_path(x, y, size) {
                crate::theme::fill_path_gradient(
                    pixmap,
                    &sheen,
                    y,
                    y + size * 0.45,
                    rgba(255, 255, 255, 28),
                    rgba(255, 255, 255, 0),
                );
            }
            // Crisp '>' chevron on the upper-left with dark outline and bright silver-white fill
            let mut pb = tiny_skia::PathBuilder::new();
            pb.move_to(x + size * 0.25, y + size * 0.26);
            pb.line_to(x + size * 0.40, y + size * 0.355);
            pb.line_to(x + size * 0.25, y + size * 0.45);
            if let Some(p) = pb.finish() {
                let stroke = tiny_skia::Stroke {
                    width: (size * 0.055).max(1.2),
                    line_cap: tiny_skia::LineCap::Round,
                    line_join: tiny_skia::LineJoin::Round,
                    ..Default::default()
                };
                let mut outline = tiny_skia::Paint::default();
                outline.set_color(rgba(0, 0, 0, 180));
                outline.anti_alias = true;
                pixmap.stroke_path(
                    &p,
                    &outline,
                    &tiny_skia::Stroke {
                        width: (size * 0.068).max(1.5),
                        line_cap: tiny_skia::LineCap::Round,
                        line_join: tiny_skia::LineJoin::Round,
                        ..Default::default()
                    },
                    crate::theme::scale_transform(),
                    None,
                );
                let mut fill = tiny_skia::Paint::default();
                fill.set_color(rgba(242, 244, 248, 255));
                fill.anti_alias = true;
                pixmap.stroke_path(&p, &fill, &stroke, crate::theme::scale_transform(), None);
            }
            // Metallic '_' underscore bar centered horizontally
            let (ux, uy, uw, uh) = (
                x + size * 0.415,
                y + size * 0.485,
                size * 0.175,
                size * 0.036,
            );
            fill_rounded_rect(
                pixmap,
                ux,
                uy + size * 0.006,
                uw,
                uh,
                uh * 0.45,
                rgba(0, 0, 0, 140),
            );
            if let Some(bar) = crate::theme::rounded_rect_path(ux, uy, uw, uh, uh * 0.45) {
                fill_path_gradient(
                    pixmap,
                    &bar,
                    uy,
                    uy + uh,
                    rgba(150, 152, 158, 255),
                    rgba(72, 74, 80, 255),
                );
            }
        }
        IconKind::Browser => {
            tile(pixmap, rgba(255, 255, 255, 255), rgba(232, 232, 236, 255));
            fill_circle(
                pixmap,
                x + size * 0.5,
                y + size * 0.5,
                size * 0.34,
                rgba(30, 140, 255, 255),
            );
            fill_circle(
                pixmap,
                x + size * 0.5,
                y + size * 0.5,
                size * 0.29,
                rgba(90, 190, 255, 255),
            );
            stroke_line(
                pixmap,
                x + size * 0.40,
                y + size * 0.60,
                x + size * 0.62,
                y + size * 0.38,
                size * 0.07,
                rgba(255, 59, 48, 255),
            );
            stroke_line(
                pixmap,
                x + size * 0.40,
                y + size * 0.60,
                x + size * 0.58,
                y + size * 0.42,
                size * 0.07,
                Color::WHITE,
            );
        }
        IconKind::Antigravity => {
            tile(pixmap, rgba(120, 100, 255, 255), rgba(30, 190, 240, 255));
            fonts.draw_text_centered(
                pixmap,
                "AG",
                x + size * 0.5,
                y + size * 0.28,
                size * 0.36,
                Color::WHITE,
                true,
            );
        }
        IconKind::Vpn => {
            tile(pixmap, rgba(52, 211, 153, 255), rgba(5, 120, 85, 255));
            fill_circle(
                pixmap,
                x + size * 0.5,
                y + size * 0.5,
                size * 0.30,
                rgba(255, 255, 255, 50),
            );
            fonts.draw_text_centered(
                pixmap,
                "VPN",
                x + size * 0.5,
                y + size * 0.34,
                size * 0.24,
                Color::WHITE,
                true,
            );
        }
        IconKind::Notes => {
            // White squircle tile with bright yellow header, 15 perforation dots, and 2 grey bars
            tile(pixmap, rgba(255, 255, 255, 255), rgba(248, 248, 250, 255));
            let header_h = size * 0.255;
            if let Some(sq) = crate::theme::squircle_path(x, y, size) {
                if let Some(mut mask) = tiny_skia::Mask::new(pixmap.width(), pixmap.height()) {
                    mask.fill_path(
                        &sq,
                        tiny_skia::FillRule::Winding,
                        true,
                        crate::theme::scale_transform(),
                    );
                    if let Some(hdr) = tiny_skia::Rect::from_xywh(x, y, size, header_h) {
                        let mut paint = tiny_skia::Paint::default();
                        paint.shader = tiny_skia::LinearGradient::new(
                            tiny_skia::Point::from_xy(x, y),
                            tiny_skia::Point::from_xy(x, y + header_h),
                            vec![
                                tiny_skia::GradientStop::new(0.0, rgba(255, 224, 34, 255)),
                                tiny_skia::GradientStop::new(1.0, rgba(255, 200, 0, 255)),
                            ],
                            tiny_skia::SpreadMode::Pad,
                            tiny_skia::Transform::identity(),
                        )
                        .unwrap();
                        pixmap.fill_rect(hdr, &paint, crate::theme::scale_transform(), Some(&mask));
                    }
                }
            }
            // Row of 15 subtle grey perforation dots right below the yellow header
            let dot_y = y + size * 0.30;
            let dot_r = (size * 0.014).max(0.7);
            let start_x = x + size * 0.125;
            let end_x = x + size * 0.875;
            for i in 0..15 {
                let t = i as f32 / 14.0;
                fill_circle(
                    pixmap,
                    start_x + (end_x - start_x) * t,
                    dot_y,
                    dot_r,
                    rgba(182, 182, 186, 230),
                );
            }
            // Two clean rounded grey lines
            for ly_frac in [0.49_f32, 0.72_f32] {
                let lh = (size * 0.024).max(1.2);
                fill_rounded_rect(
                    pixmap,
                    x + size * 0.16,
                    y + size * ly_frac - lh * 0.5,
                    size * 0.68,
                    lh,
                    lh * 0.5,
                    rgba(196, 198, 204, 255),
                );
            }
        }
        IconKind::Preview => {
            // White squircle tile with inner blue-to-pink-to-peach photo and dark circular loupe lens
            tile(pixmap, rgba(255, 255, 255, 255), rgba(244, 245, 248, 255));
            let (px, py, ps, pr) = (x + size * 0.18, y + size * 0.16, size * 0.62, size * 0.13);
            if let Some(photo) = crate::theme::rounded_rect_path(px, py, ps, ps, pr) {
                if let Some(mut mask) = tiny_skia::Mask::new(pixmap.width(), pixmap.height()) {
                    mask.fill_path(
                        &photo,
                        tiny_skia::FillRule::Winding,
                        true,
                        crate::theme::scale_transform(),
                    );
                    if let Some(rect) = tiny_skia::Rect::from_xywh(px, py, ps, ps) {
                        let mut p = tiny_skia::Paint::default();
                        p.shader = tiny_skia::LinearGradient::new(
                            tiny_skia::Point::from_xy(px, py),
                            tiny_skia::Point::from_xy(px + ps * 0.35, py + ps),
                            vec![
                                tiny_skia::GradientStop::new(0.0, rgba(0, 152, 255, 255)),
                                tiny_skia::GradientStop::new(0.42, rgba(132, 206, 255, 255)),
                                tiny_skia::GradientStop::new(0.72, rgba(255, 168, 245, 255)),
                                tiny_skia::GradientStop::new(1.0, rgba(255, 206, 128, 255)),
                            ],
                            tiny_skia::SpreadMode::Pad,
                            tiny_skia::Transform::identity(),
                        )
                        .unwrap();
                        pixmap.fill_rect(rect, &p, crate::theme::scale_transform(), Some(&mask));
                    }
                }
            }
            // Dark circular loupe lens in the bottom-right corner with soft ripple rings
            let (lx, ly) = (x + size * 0.66, y + size * 0.64);
            crate::theme::stroke_circle(
                pixmap,
                lx,
                ly,
                size * 0.25,
                (size * 0.01).max(0.6),
                rgba(255, 255, 255, 110),
            );
            crate::theme::stroke_circle(
                pixmap,
                lx,
                ly,
                size * 0.215,
                (size * 0.012).max(0.7),
                rgba(255, 255, 255, 165),
            );
            fill_circle(pixmap, lx, ly, size * 0.165, rgba(40, 42, 46, 255));
            fill_circle(pixmap, lx, ly, size * 0.125, rgba(24, 26, 30, 255));
            if let Some(glass) = crate::theme::rounded_rect_path(
                lx - size * 0.092,
                ly - size * 0.092,
                size * 0.184,
                size * 0.184,
                size * 0.092,
            ) {
                fill_path_gradient(
                    pixmap,
                    &glass,
                    ly - size * 0.092,
                    ly + size * 0.092,
                    rgba(82, 162, 255, 255),
                    rgba(255, 168, 240, 255),
                );
            }
        }
        IconKind::TextEdit => {
            // TextEdit (TextEdit): crisp document sheet with ruled blue lines and slanted pen nib
            tile(pixmap, rgba(252, 253, 255, 255), rgba(226, 232, 242, 255));
            fill_rounded_rect(
                pixmap,
                x + size * 0.14,
                y + size * 0.12,
                size * 0.72,
                size * 0.76,
                size * 0.06,
                rgba(255, 255, 255, 255),
            );
            // Red margin rule on the left + blue ruled lines
            stroke_line(
                pixmap,
                x + size * 0.26,
                y + size * 0.14,
                x + size * 0.26,
                y + size * 0.86,
                size * 0.015,
                rgba(255, 110, 105, 150),
            );
            for i in 0..4 {
                let ly = y + size * (0.28 + i as f32 * 0.135);
                stroke_line(
                    pixmap,
                    x + size * 0.20,
                    ly,
                    x + size * 0.78,
                    ly,
                    size * 0.022,
                    rgba(120, 175, 245, 185),
                );
            }
            // Slanted pen body + gold nib in the bottom-right corner
            stroke_line(
                pixmap,
                x + size * 0.52,
                y + size * 0.74,
                x + size * 0.80,
                y + size * 0.46,
                size * 0.09,
                rgba(38, 118, 245, 255),
            );
            stroke_line(
                pixmap,
                x + size * 0.45,
                y + size * 0.81,
                x + size * 0.52,
                y + size * 0.74,
                size * 0.06,
                rgba(245, 184, 46, 255),
            );
            fill_circle(
                pixmap,
                x + size * 0.44,
                y + size * 0.82,
                size * 0.022,
                rgba(45, 50, 60, 255),
            );
        }
        IconKind::Calculator => {
            // Calculator (Calculator): dark slate Tahoe body, upper display with "42", and round keys with orange operators
            tile(pixmap, rgba(64, 66, 74, 255), rgba(28, 30, 36, 255));
            fill_rounded_rect(
                pixmap,
                x + size * 0.16,
                y + size * 0.14,
                size * 0.68,
                size * 0.24,
                size * 0.055,
                rgba(18, 20, 24, 240),
            );
            fonts.draw_text(
                pixmap,
                "42",
                x + size * 0.50,
                y + size * 0.175,
                size * 0.17,
                Color::WHITE,
                true,
            );
            let cols = [0.26_f32, 0.50, 0.74];
            let rows = [0.51_f32, 0.67, 0.82];
            for (ri, &ry) in rows.iter().enumerate() {
                for (ci, &cx) in cols.iter().enumerate() {
                    let is_op = ci == 2;
                    let is_top = ri == 0 && !is_op;
                    let col = if is_op {
                        rgba(255, 159, 10, 255)
                    } else if is_top {
                        rgba(148, 152, 162, 255)
                    } else {
                        rgba(92, 95, 106, 255)
                    };
                    fill_circle(pixmap, x + size * cx, y + size * ry, size * 0.068, col);
                }
            }
        }
        IconKind::ScreenRecord => {
            // White squircle tile with 4 grey rounded L-brackets and centered dark camera + yellow dot
            tile(pixmap, rgba(255, 255, 255, 255), rgba(244, 245, 248, 255));
            let m = size * 0.14;
            let len = size * 0.15;
            let bw = (size * 0.04).max(1.4);
            let bracket = rgba(148, 150, 154, 255);
            let (x0, y0, x1, y1) = (x + m, y + m, x + size - m, y + size - m);
            let cr = size * 0.085;
            let mut pb = tiny_skia::PathBuilder::new();
            // Top-left L
            pb.move_to(x0, y0 + len);
            pb.line_to(x0, y0 + cr);
            pb.quad_to(x0, y0, x0 + cr, y0);
            pb.line_to(x0 + len, y0);
            // Top-right L
            pb.move_to(x1 - len, y0);
            pb.line_to(x1 - cr, y0);
            pb.quad_to(x1, y0, x1, y0 + cr);
            pb.line_to(x1, y0 + len);
            // Bottom-left L
            pb.move_to(x0, y1 - len);
            pb.line_to(x0, y1 - cr);
            pb.quad_to(x0, y1, x0 + cr, y1);
            pb.line_to(x0 + len, y1);
            // Bottom-right L
            pb.move_to(x1 - len, y1);
            pb.line_to(x1 - cr, y1);
            pb.quad_to(x1, y1, x1, y1 - cr);
            pb.line_to(x1, y1 - len);
            if let Some(p) = pb.finish() {
                let mut paint = tiny_skia::Paint::default();
                paint.set_color(bracket);
                paint.anti_alias = true;
                pixmap.stroke_path(
                    &p,
                    &paint,
                    &tiny_skia::Stroke {
                        width: bw,
                        line_cap: tiny_skia::LineCap::Round,
                        line_join: tiny_skia::LineJoin::Round,
                        ..Default::default()
                    },
                    crate::theme::scale_transform(),
                    None,
                );
            }
            // Camera body top bump + main body
            let (bx, by, bw_cam, bh_cam) =
                (x + size * 0.27, y + size * 0.35, size * 0.46, size * 0.30);
            fill_rounded_rect(
                pixmap,
                x + size * 0.40,
                y + size * 0.305,
                size * 0.16,
                size * 0.09,
                size * 0.035,
                rgba(16, 16, 18, 255),
            );
            if let Some(body) =
                crate::theme::rounded_rect_path(bx, by, bw_cam, bh_cam, size * 0.055)
            {
                fill_path_gradient(
                    pixmap,
                    &body,
                    by,
                    by + bh_cam,
                    rgba(26, 26, 28, 255),
                    rgba(90, 92, 96, 255),
                );
            }
            // Lens rings + metallic gradient
            let (cx, cy) = (x + size * 0.50, y + size * 0.505);
            fill_circle(pixmap, cx, cy, size * 0.115, rgba(112, 114, 118, 255));
            fill_circle(pixmap, cx, cy, size * 0.096, rgba(58, 60, 64, 255));
            if let Some(lens) = crate::theme::rounded_rect_path(
                cx - size * 0.082,
                cy - size * 0.082,
                size * 0.164,
                size * 0.164,
                size * 0.082,
            ) {
                fill_path_gradient(
                    pixmap,
                    &lens,
                    cy - size * 0.082,
                    cy + size * 0.082,
                    rgba(220, 222, 226, 255),
                    rgba(128, 130, 134, 255),
                );
            }
            // Yellow indicator dot
            fill_circle(
                pixmap,
                x + size * 0.64,
                y + size * 0.415,
                size * 0.028,
                rgba(255, 206, 20, 255),
            );
        }
        IconKind::Store => {
            // Vibrant blue-to-azure squircle tile with 3 glossy crossed sticks forming 'A'
            tile(pixmap, rgba(0, 186, 255, 255), rgba(0, 92, 255, 255));
            let w = (size * 0.105).max(2.0);
            let draw_stick = |pm: &mut PixmapMut, x0: f32, y0: f32, x1: f32, y1: f32| {
                stroke_line(pm, x0, y0, x1, y1, w + size * 0.012, rgba(0, 60, 195, 190));
                stroke_line(pm, x0, y0, x1, y1, w, rgba(226, 240, 255, 255));
            };
            // Right leg
            draw_stick(
                pixmap,
                x + size * 0.46,
                y + size * 0.25,
                x + size * 0.72,
                y + size * 0.74,
            );
            // Cross bar
            draw_stick(
                pixmap,
                x + size * 0.22,
                y + size * 0.60,
                x + size * 0.78,
                y + size * 0.60,
            );
            // Left leg (on top)
            draw_stick(
                pixmap,
                x + size * 0.54,
                y + size * 0.25,
                x + size * 0.28,
                y + size * 0.74,
            );
        }
        IconKind::ActivityMonitor => {
            // Near-black squircle tile with dark-green grid and glowing mint-green ECG waveform
            tile(pixmap, rgba(30, 30, 32, 255), rgba(12, 12, 14, 255));
            let grid_c = rgba(40, 90, 60, 90);
            let gw = (size * 0.018).max(0.8);
            for f in [0.22_f32, 0.42, 0.62, 0.80] {
                stroke_line(
                    pixmap,
                    x + size * 0.05,
                    y + size * f,
                    x + size * 0.95,
                    y + size * f,
                    gw,
                    grid_c,
                );
                stroke_line(
                    pixmap,
                    x + size * f,
                    y + size * 0.05,
                    x + size * f,
                    y + size * 0.95,
                    gw,
                    grid_c,
                );
            }
            let at = |fx: f32, fy: f32| (x + size * fx, y + size * fy);
            let mut pb = tiny_skia::PathBuilder::new();
            let (sx, sy) = at(0.05, 0.55);
            pb.move_to(sx, sy);
            // Smooth lead-in curving into Q dip
            let (c1x, c1y) = at(0.11, 0.58);
            let (c2x, c2y) = at(0.15, 0.63);
            let (p1x, p1y) = at(0.175, 0.62);
            pb.cubic_to(c1x, c1y, c2x, c2y, p1x, p1y);
            // Sharp tall R spike up
            let (rx, ry) = at(0.22, 0.20);
            pb.line_to(rx, ry);
            // Deep S dip down
            let (s2x, s2y) = at(0.285, 0.79);
            pb.line_to(s2x, s2y);
            // Small bounce up to baseline
            let (c3x, c3y) = at(0.315, 0.56);
            let (c4x, c4y) = at(0.34, 0.54);
            let (p2x, p2y) = at(0.37, 0.57);
            pb.cubic_to(c3x, c3y, c4x, c4y, p2x, p2y);
            // Gentle trough before T wave
            let (c5x, c5y) = at(0.40, 0.60);
            let (c6x, c6y) = at(0.43, 0.60);
            let (p3x, p3y) = at(0.455, 0.56);
            pb.cubic_to(c5x, c5y, c6x, c6y, p3x, p3y);
            // Smooth T dome
            let (c7x, c7y) = at(0.495, 0.43);
            let (c8x, c8y) = at(0.575, 0.43);
            let (p4x, p4y) = at(0.615, 0.56);
            pb.cubic_to(c7x, c7y, c8x, c8y, p4x, p4y);
            // Trough into smaller ripple
            let (c9x, c9y) = at(0.64, 0.60);
            let (c10x, c10y) = at(0.67, 0.60);
            let (p5x, p5y) = at(0.69, 0.55);
            pb.cubic_to(c9x, c9y, c10x, c10y, p5x, p5y);
            // Smaller U ripple
            let (c11x, c11y) = at(0.71, 0.50);
            let (c12x, c12y) = at(0.74, 0.50);
            let (p6x, p6y) = at(0.76, 0.56);
            pb.cubic_to(c11x, c11y, c12x, c12y, p6x, p6y);
            // Settle to glowing tip dot
            let (c13x, c13y) = at(0.78, 0.59);
            let (c14x, c14y) = at(0.80, 0.59);
            let (tx, ty) = at(0.825, 0.585);
            pb.cubic_to(c13x, c13y, c14x, c14y, tx, ty);
            if let Some(wave) = pb.finish() {
                let mut dark = tiny_skia::Paint::default();
                dark.set_color(rgba(0, 0, 0, 210));
                dark.anti_alias = true;
                pixmap.stroke_path(
                    &wave,
                    &dark,
                    &tiny_skia::Stroke {
                        width: (size * 0.045).max(1.6),
                        line_cap: tiny_skia::LineCap::Round,
                        line_join: tiny_skia::LineJoin::Round,
                        ..Default::default()
                    },
                    crate::theme::scale_transform(),
                    None,
                );
                let mut mint = tiny_skia::Paint::default();
                mint.set_color(rgba(86, 240, 170, 255));
                mint.anti_alias = true;
                pixmap.stroke_path(
                    &wave,
                    &mint,
                    &tiny_skia::Stroke {
                        width: (size * 0.028).max(1.1),
                        line_cap: tiny_skia::LineCap::Round,
                        line_join: tiny_skia::LineJoin::Round,
                        ..Default::default()
                    },
                    crate::theme::scale_transform(),
                    None,
                );
            }
            // Glowing white dot at waveform tip
            fill_circle(pixmap, tx, ty, size * 0.068, rgba(255, 255, 255, 38));
            fill_circle(pixmap, tx, ty, size * 0.045, rgba(255, 255, 255, 85));
            fill_circle(pixmap, tx, ty, size * 0.024, rgba(255, 255, 255, 255));
        }
        IconKind::Settings => draw_settings_icon(pixmap, x, y, size),
        IconKind::Shortcuts => {
            // Keyboard Shortcuts (Keyboard Shortcuts): indigo-cobalt Tahoe tile with tactile 3D keycaps
            tile(pixmap, rgba(92, 114, 255, 255), rgba(40, 52, 202, 255));
            if let Some(sheen) = crate::theme::squircle_path(x, y, size) {
                crate::theme::fill_path_gradient(
                    pixmap,
                    &sheen,
                    y,
                    y + size * 0.52,
                    rgba(255, 255, 255, 34),
                    rgba(255, 255, 255, 0),
                );
            }
            let bevel = rgba(16, 22, 96, 130);
            let face = rgba(250, 252, 255, 248);
            let ink = rgba(46, 58, 206, 255);
            let r = size * 0.085;
            // Top-left keycap ("⌘") + top-right keycap ("?")
            let (kw, kh) = (size * 0.30, size * 0.29);
            let ky = y + size * 0.20;
            let kx0 = x + size * 0.17;
            let kx1 = x + size * 0.53;
            for (kx, glyph) in [(kx0, "⌘"), (kx1, "?")] {
                fill_rounded_rect(pixmap, kx, ky + size * 0.03, kw, kh, r, bevel);
                fill_rounded_rect(pixmap, kx, ky, kw, kh, r, face);
                fonts.draw_text_centered(
                    pixmap,
                    glyph,
                    kx + kw * 0.5,
                    ky + size * 0.055,
                    size * 0.175,
                    ink,
                    true,
                );
            }
            // Bottom wide spacebar keycap
            let (sw, sh) = (size * 0.66, size * 0.22);
            let (sx, sy) = (x + size * 0.17, y + size * 0.58);
            fill_rounded_rect(pixmap, sx, sy + size * 0.03, sw, sh, r, bevel);
            fill_rounded_rect(pixmap, sx, sy, sw, sh, r, face);
            fill_rounded_rect(
                pixmap,
                sx + sw * 0.30,
                sy + sh * 0.56,
                sw * 0.40,
                (size * 0.026).max(1.2),
                size * 0.013,
                rgba(90, 108, 235, 165),
            );
        }
        IconKind::Launchpad => {
            // White squircle tile with grey pill search bar (white magnifier) and 3×2 colored tile grid
            tile(pixmap, rgba(255, 255, 255, 255), rgba(246, 246, 248, 255));
            // Grey pill search bar at the top
            let (sx, sy, sw, sh) = (x + size * 0.16, y + size * 0.21, size * 0.68, size * 0.18);
            if let Some(pill) = crate::theme::rounded_rect_path(sx, sy, sw, sh, sh * 0.5) {
                fill_path_gradient(
                    pixmap,
                    &pill,
                    sy,
                    sy + sh,
                    rgba(196, 198, 202, 255),
                    rgba(166, 168, 174, 255),
                );
            }
            // White magnifying glass inside the left side of the search bar
            let (mx, my) = (sx + sh * 0.52, sy + sh * 0.46);
            crate::theme::stroke_circle(
                pixmap,
                mx,
                my,
                sh * 0.21,
                (size * 0.018).max(1.0),
                rgba(255, 255, 255, 245),
            );
            stroke_line(
                pixmap,
                mx + sh * 0.15,
                my + sh * 0.15,
                mx + sh * 0.29,
                my + sh * 0.29,
                (size * 0.02).max(1.1),
                rgba(255, 255, 255, 245),
            );
            // 3×2 grid of rounded square app tiles
            let colors = [
                rgba(0, 164, 255, 255),   // Blue
                rgba(46, 209, 88, 255),   // Green
                rgba(255, 58, 92, 255),   // Red/Pink
                rgba(255, 149, 0, 255),   // Orange
                rgba(176, 86, 232, 255),  // Purple
                rgba(156, 158, 162, 255), // Grey
            ];
            let cell = size * 0.155;
            let gap_x = size * 0.075;
            let gap_y = size * 0.065;
            let x0 = x + (size - cell * 3.0 - gap_x * 2.0) * 0.5;
            let y0 = y + size * 0.455;
            for (k, c) in colors.iter().enumerate() {
                let (cx, cy) = ((k % 3) as f32, (k / 3) as f32);
                fill_rounded_rect(
                    pixmap,
                    x0 + cx * (cell + gap_x),
                    y0 + cy * (cell + gap_y),
                    cell,
                    cell,
                    cell * 0.26,
                    *c,
                );
            }
        }
        IconKind::Umi => {
            tile(pixmap, rgba(92, 194, 255, 255), rgba(8, 92, 232, 255));
            crate::theme::draw_umi_logo(
                pixmap,
                x + size * 0.5,
                y + size * 0.5,
                size * 0.04,
                Color::WHITE,
            );
        }
        IconKind::GenericApp => {
            tile(pixmap, rgba(100, 150, 255, 255), rgba(40, 90, 220, 255));
            let first = label
                .chars()
                .next()
                .unwrap_or('A')
                .to_uppercase()
                .to_string();
            fonts.draw_text_centered(
                pixmap,
                &first,
                x + size * 0.5,
                y + size * 0.24,
                size * 0.44,
                Color::WHITE,
                true,
            );
        }
        IconKind::TrashEmpty | IconKind::TrashFull => {}
    }

    // Golden Gate layered Liquid Glass polish: subtle top specular sheen + crisp dual rim
    if let Some(sheen) = crate::theme::squircle_path(x, y, size) {
        crate::theme::fill_path_gradient(
            pixmap,
            &sheen,
            y,
            y + size * 0.48,
            rgba(255, 255, 255, 42),
            rgba(255, 255, 255, 0),
        );
    }
    let rim_w = (size * 0.011).max(0.6);
    let rim_in = rim_w * 0.5;
    stroke_squircle(
        pixmap,
        x + rim_in,
        y + rim_in,
        size - rim_w,
        rim_w,
        rgba(0, 0, 0, 44),
    );
    let inner_w = (size * 0.012).max(0.6);
    let inner_in = rim_w + inner_w * 0.5;
    stroke_squircle(
        pixmap,
        x + inner_in,
        y + inner_in,
        size - inner_in * 2.0,
        inner_w,
        rgba(255, 255, 255, 58),
    );
}
#[cfg(test)]
mod trash_icon_preview {
    use super::*;
    #[test]
    #[ignore]
    fn preview() {
        let dir = std::env::var("UMI_ICON_PREVIEW")
            .unwrap_or_else(|_| std::env::temp_dir().display().to_string());
        let mut fonts = FontSystem::new();
        for dark in [false, true] {
            let mut pm = tiny_skia::Pixmap::new(5 * 150, 170).unwrap();
            pm.fill(if dark {
                rgba(60, 50, 70, 255)
            } else {
                rgba(235, 215, 210, 255)
            });
            let kinds = [
                IconKind::Terminal,
                IconKind::Settings,
                IconKind::GenericApp,
                IconKind::TrashEmpty,
                IconKind::TrashFull,
            ];
            for (i, k) in kinds.into_iter().enumerate() {
                draw_app_icon(
                    &mut pm.as_mut(),
                    &mut fonts,
                    k,
                    "Okno",
                    11.0 + i as f32 * 150.0,
                    21.0,
                    128.0,
                );
            }
            pm.save_png(format!("{dir}/icons-{dark}.png")).unwrap();
        }
    }

    #[test]
    #[ignore]
    fn export_app_icons() {
        let dir =
            std::env::var("UMI_ICON_EXPORT").unwrap_or_else(|_| "docs/images/icons".to_string());
        fs::create_dir_all(&dir).unwrap();
        let mut fonts = FontSystem::new();
        let icons = [
            ("files", IconKind::Finder),
            ("terminal", IconKind::Terminal),
            ("notes", IconKind::Notes),
            ("preview", IconKind::Preview),
            ("textedit", IconKind::TextEdit),
            ("calc", IconKind::Calculator),
            ("monitor", IconKind::ActivityMonitor),
            ("store", IconKind::Store),
            ("settings", IconKind::Settings),
            ("shortcuts", IconKind::Shortcuts),
        ];
        for (name, kind) in icons {
            let mut pm = tiny_skia::Pixmap::new(256, 256).unwrap();
            draw_app_icon(&mut pm.as_mut(), &mut fonts, kind, "", 2.0, 2.0, 252.0);
            pm.save_png(format!("{dir}/{name}.png")).unwrap();
        }
    }
}

#[cfg(test)]
mod desktop_scan_tests {
    use super::*;

    #[test]
    fn steam_game_windows_use_steam_icon_names() {
        assert_eq!(
            window_icon_name("steam_app_8500").as_deref(),
            Some("steam_icon_8500")
        );
        assert_eq!(
            window_icon_name("steam_app_default").as_deref(),
            Some("steam_app_default")
        );
        assert_eq!(
            window_icon_name("org.kde.dolphin").as_deref(),
            Some("org.kde.dolphin")
        );
        assert_eq!(window_icon_name(""), None);
    }

    #[test]
    fn steam_game_shortcuts_do_not_swallow_steam() {
        let dir = std::env::temp_dir().join(format!("umi-apps-test-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let entry = |name: &str, exec: &str| {
            format!("[Desktop Entry]\nName={name}\nExec={exec}\nType=Application\n")
        };
        fs::write(
            dir.join("Path of Exile.desktop"),
            entry("Path of Exile", "/usr/bin/steam steam://rungameid/238960"),
        )
        .unwrap();
        fs::write(
            dir.join("Dota 2.desktop"),
            entry("Dota 2", "/usr/bin/steam steam://rungameid/570"),
        )
        .unwrap();
        fs::write(
            dir.join("steam.desktop"),
            entry("Steam", "/usr/bin/steam %U"),
        )
        .unwrap();
        let mut apps = Vec::new();
        AppRegistry::scan_desktop_dir(&dir, &mut apps, 0);
        fs::remove_dir_all(&dir).unwrap();
        let mut names: Vec<_> = apps.iter().map(|a| a.name.as_str()).collect();
        names.sort();
        assert_eq!(names, ["Dota 2", "Path of Exile", "Steam"]);
    }

    #[test]
    fn own_terminal_does_not_swallow_konsole_on_kde() {
        // The test strings are Russian; the interface default is English
        umi_ui::scale::set_lang(umi_ui::i18n::Lang::Ru);
        let dir = std::env::temp_dir().join(format!("umi-apps-kde-test-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            dir.join("org.kde.konsole.desktop"),
            "[Desktop Entry]\nName=Konsole\nExec=konsole\nIcon=utilities-terminal\n",
        )
        .unwrap();
        fs::write(
            dir.join("umi-terminal.desktop"),
            "[Desktop Entry]\nName=Терминал\nExec=umi-terminal\nStartupWMClass=umi-terminal\n",
        )
        .unwrap();
        let terminal = |own: bool| {
            let exec = if own {
                "'/usr/bin/umi-terminal'"
            } else {
                "konsole"
            };
            AppEntry::new(
                "konsole",
                "Терминал",
                "",
                IconKind::Terminal,
                AppAction::Exec(exec.into()),
                true,
            )
            .with_aliases(&legacy_aliases(own, "org.kde.konsole", "umi-terminal"))
        };
        // Umi's Terminal installed: Konsole stays a separate program with its own windows
        let mut apps = vec![terminal(true)];
        AppRegistry::scan_desktop_dir(&dir, &mut apps, 1);
        assert_eq!(
            apps.iter().map(|a| a.name.as_str()).collect::<Vec<_>>(),
            ["Терминал", "Konsole"]
        );
        let registry = AppRegistry { apps };
        assert_eq!(registry.app_for_app_id("org.kde.konsole"), Some(1));
        assert_eq!(registry.app_for_app_id("umi-terminal"), Some(0));
        // No Terminal of ours: the pinned entry is Konsole itself, as before
        let mut apps = vec![terminal(false)];
        AppRegistry::scan_desktop_dir(&dir, &mut apps, 1);
        fs::remove_dir_all(&dir).unwrap();
        assert_eq!(apps.len(), 1);
        assert_eq!(
            AppRegistry { apps }.app_for_app_id("org.kde.konsole"),
            Some(0)
        );
    }

    #[test]
    fn snap_entries_join_pinned_apps_and_match_windows() {
        let dir = std::env::temp_dir().join(format!("umi-apps-snap-test-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("firefox_firefox.desktop"), "[Desktop Entry]\nName=Firefox\nExec=/snap/bin/firefox %u\nIcon=/snap/firefox/current/default256.png\nStartupWMClass=firefox_firefox\n").unwrap();
        fs::write(dir.join("telegram-desktop_telegram-desktop.desktop"), "[Desktop Entry]\nName=Telegram\nExec=env BAMF_DESKTOP_FILE_HINT=/var/lib/snapd/desktop/applications/telegram-desktop_telegram-desktop.desktop /snap/bin/telegram-desktop -- %u\n").unwrap();
        let mut apps = vec![AppEntry::new(
            "firefox",
            "Firefox",
            "",
            IconKind::Browser,
            AppAction::Exec("firefox".into()),
            true,
        )];
        AppRegistry::scan_desktop_dir(&dir, &mut apps, 1);
        fs::remove_dir_all(&dir).unwrap();
        // One Firefox (the snap's icon), not a second unpinned copy; its window finds it
        assert_eq!(apps.len(), 2);
        assert_eq!(
            apps[0].icon_name.as_deref(),
            Some("/snap/firefox/current/default256.png")
        );
        let registry = AppRegistry { apps };
        assert_eq!(registry.app_for_app_id("firefox_firefox"), Some(0));
        assert_eq!(registry.app_for_app_id("telegram-desktop"), Some(1));
    }

    #[test]
    fn launched_programs_see_flatpak_exports_once() {
        let home = std::path::Path::new("/home/u");
        assert_eq!(
            with_export_dirs("/usr/share:/var/lib/flatpak/exports/share/", home),
            "/usr/share:/var/lib/flatpak/exports/share/:/home/u/.local/share/flatpak/exports/share:/var/lib/snapd/desktop"
        );
        assert_eq!(
            with_export_dirs(&with_export_dirs("/usr/share", home), home),
            with_export_dirs("/usr/share", home)
        );
    }
    #[test]
    fn snap_and_flatpak_folders_are_scanned() {
        let dirs = application_dirs();
        assert!(
            dirs.contains(&PathBuf::from("/usr/share/applications"))
                || std::env::var_os("XDG_DATA_DIRS").is_some()
        );
        assert!(dirs.contains(&PathBuf::from("/var/lib/snapd/desktop/applications")));
        assert!(dirs.contains(&PathBuf::from(
            "/var/lib/flatpak/exports/share/applications"
        )));
    }
}

#[cfg(test)]
mod chromium_tests {
    use super::chromium_wayland_flags;

    #[test]
    fn chromium_programs_get_wayland_flags() {
        let root = std::env::temp_dir().join(format!("umi-chromium-{}", std::process::id()));
        let app = root.join("lib/codex");
        let bin = root.join("bin");
        std::fs::create_dir_all(&app).unwrap();
        std::fs::create_dir_all(&bin).unwrap();
        for f in ["chrome_100_percent.pak", "resources.pak", "launcher"] {
            std::fs::write(app.join(f), "").unwrap();
        }
        std::fs::write(bin.join("plain"), "").unwrap();
        std::os::unix::fs::symlink(app.join("launcher"), bin.join("codex")).unwrap();
        let path = bin.display().to_string();
        let flags = Some(" --ozone-platform=wayland --enable-wayland-ime");
        // Through a symlink in PATH, by absolute path, quoted
        assert_eq!(chromium_wayland_flags("codex", &path), flags);
        assert_eq!(
            chromium_wayland_flags(
                &format!("'{}' --new-window", app.join("launcher").display()),
                ""
            ),
            flags
        );
        assert_eq!(chromium_wayland_flags("env FOO=1 codex", &path), flags);
        // Not Chromium, a flag already given, or a shell construct
        assert_eq!(chromium_wayland_flags("plain", &path), None);
        assert_eq!(
            chromium_wayland_flags("codex --ozone-platform=x11", &path),
            None
        );
        assert_eq!(chromium_wayland_flags("codex && echo", &path), None);
        std::fs::remove_dir_all(&root).unwrap();
    }
}

#[cfg(test)]
mod dock_pin_tests {
    use super::pin_position;

    fn ids(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn drops_land_where_shown_despite_hidden_pins() {
        // "vpn" is pinned in the settings but not installed on this machine
        let pins = ids(&[
            "files", "web", "term", "vpn", "notes", "monitor", "settings",
        ]);
        let shown = ids(&["files", "web", "term", "notes", "monitor", "settings"]);
        // Monitor dragged to the end: after Settings, not back before it
        let at = pin_position(&pins, &shown, "monitor", Some(5));
        assert_eq!(at, 6);
        // Terminal dropped between Notes and Monitor (4th place without Terminal)
        let at = pin_position(&pins, &shown, "term", Some(3));
        let mut rest: Vec<_> = pins.iter().filter(|p| *p != "term").cloned().collect();
        rest.insert(at, "term".into());
        assert_eq!(
            rest,
            ids(&["files", "web", "vpn", "notes", "term", "monitor", "settings"])
        );
        // A new app (Launchpad) dropped first, and with no place given
        assert_eq!(pin_position(&pins, &shown, "calc", Some(0)), 0);
        assert_eq!(pin_position(&pins, &shown, "calc", None), pins.len());
    }
}

#[cfg(test)]
mod log_trim_tests {
    use std::io::Write;

    #[test]
    fn trim_keeps_append_descriptors_writing_at_the_new_end() {
        let dir = std::env::temp_dir().join(format!("umi-logtrim-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("apps.log");
        // A long-lived program's inherited descriptor
        let mut writer = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)
            .unwrap();
        writer.write_all(&vec![b'x'; 10_000]).unwrap();
        super::trim_log(&path).unwrap();
        writer.write_all(b"after\n").unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"after\n");
        assert_eq!(
            std::fs::metadata(dir.join("apps.log.old")).unwrap().len(),
            10_000
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
