//! The settings file, `%APPDATA%\tackback\config.toml`.
//!
//! Only an explicit pin may change a saved position, see [`Profile::pin`]. The
//! restore code receives the config by shared reference and cannot write it.

use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use toml::value::Datetime;

use crate::geometry::Rect;
use crate::hotkey::Hotkey;
use crate::logger::Level;
use crate::matcher::{self, Subject};
use crate::restore::{ShowState, Target};
use crate::text::Language;
use crate::topology::{Monitor, MonitorKey, fingerprint};

const VERSION: u32 = 1;
const MAX_DELAY_MS: u32 = 60_000;
const MAX_COORDINATE: i32 = 65_535;

const HEADER: &str = "\
# tackback settings. You can edit this file by hand.
# Comments you add are lost the next time tackback saves it.

";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    pub version: u32,
    #[serde(default)]
    pub settings: Settings,
    #[serde(default)]
    pub profiles: Vec<Profile>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            version: VERSION,
            settings: Settings::default(),
            profiles: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Settings {
    /// `en` or `th`.
    pub language: Language,
    pub auto_restore: bool,
    /// Wait after the last display event, so every monitor has woken up.
    pub restore_delay_ms: u32,
    /// Second check after a restore. 0 turns it off.
    pub verify_delay_ms: u32,
    /// Wait after an app shows its window.
    pub launch_delay_ms: u32,
    pub log_level: Level,
    pub hotkeys: Hotkeys,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            language: Language::default(),
            auto_restore: true,
            restore_delay_ms: 2500,
            verify_delay_ms: 2000,
            launch_delay_ms: 700,
            log_level: Level::Info,
            hotkeys: Hotkeys::default(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Hotkeys {
    pub pin: String,
    pub restore: String,
}

impl Default for Hotkeys {
    fn default() -> Self {
        Self {
            pin: "Ctrl+Alt+Shift+P".into(),
            restore: "Ctrl+Alt+Shift+R".into(),
        }
    }
}

impl Hotkeys {
    /// An empty text turns the shortcut off.
    pub fn parse(shortcut: &str) -> Result<Option<Hotkey>, String> {
        if shortcut.trim().is_empty() {
            return Ok(None);
        }
        shortcut.parse().map(Some)
    }
}

/// The pins for one exact arrangement of monitors.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Profile {
    pub name: String,
    pub monitors: Vec<MonitorKey>,
    #[serde(default)]
    pub pins: Vec<Pin>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pin {
    pub exe_name: String,
    /// `*` matches any text.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub window_class: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title_contains: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub exclude_titles: Vec<String>,
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    pub state: ShowState,
    #[serde(default = "enabled")]
    pub restore_on_launch: bool,
    #[serde(default = "enabled")]
    pub enabled: bool,
    pub pinned_at: Datetime,
}

const fn enabled() -> bool {
    true
}

impl Pin {
    pub const fn target(&self) -> Target {
        Target {
            frame: Rect::from_xywh(self.x, self.y, self.width, self.height),
            state: self.state,
        }
    }

    const fn set_target(&mut self, target: &Target) {
        self.x = target.frame.left;
        self.y = target.frame.top;
        self.width = target.frame.width();
        self.height = target.frame.height();
        self.state = target.state;
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pinned {
    Added,
    Updated,
}

impl Profile {
    /// Saves a window's position because the user asked for it. If a pin already
    /// covers the window, that one is updated, along with nothing but its
    /// position, so rules edited by hand survive.
    pub fn pin(&mut self, window: &Subject<'_>, target: &Target, now: Datetime) -> Pinned {
        if let Some(index) = matcher::best_pin(&self.pins, window) {
            let pin = &mut self.pins[index];
            pin.set_target(target);
            pin.pinned_at = now;
            pin.enabled = true;
            return Pinned::Updated;
        }
        let mut pin = Pin {
            exe_name: window.exe_name.into(),
            window_class: Some(matcher::class_pattern(window.class)),
            title_contains: None,
            exclude_titles: Vec::new(),
            x: 0,
            y: 0,
            width: 0,
            height: 0,
            state: target.state,
            restore_on_launch: true,
            enabled: true,
            pinned_at: now,
        };
        pin.set_target(target);
        self.pins.push(pin);
        Pinned::Added
    }
}

impl Config {
    /// The profile for exactly these monitors, if one was saved.
    pub fn profile(&self, monitors: &[Monitor]) -> Option<&Profile> {
        let key = fingerprint(monitors);
        self.profiles.iter().find(|p| same_layout(p, &key))
    }

    pub fn profile_or_new(&mut self, monitors: &[Monitor]) -> &mut Profile {
        let key = fingerprint(monitors);
        let index = match self.profiles.iter().position(|p| same_layout(p, &key)) {
            Some(index) => index,
            None => {
                self.profiles.push(Profile {
                    name: match key.len() {
                        1 => "1 monitor".into(),
                        count => format!("{count} monitors"),
                    },
                    monitors: key,
                    pins: Vec::new(),
                });
                self.profiles.len() - 1
            }
        };
        &mut self.profiles[index]
    }

    pub fn parse(text: &str) -> Result<Self, String> {
        let config: Self = toml::from_str(text).map_err(|e| e.to_string())?;
        config.validate()?;
        Ok(config)
    }

    fn validate(&self) -> Result<(), String> {
        if self.version != VERSION {
            return Err(format!(
                "version {} is not supported, expected {VERSION}",
                self.version
            ));
        }
        let s = &self.settings;
        for (name, value) in [
            ("restore_delay_ms", s.restore_delay_ms),
            ("verify_delay_ms", s.verify_delay_ms),
            ("launch_delay_ms", s.launch_delay_ms),
        ] {
            if value > MAX_DELAY_MS {
                return Err(format!("{name} must be at most {MAX_DELAY_MS}"));
            }
        }
        for shortcut in [&s.hotkeys.pin, &s.hotkeys.restore] {
            Hotkeys::parse(shortcut)?;
        }
        for pin in self.profiles.iter().flat_map(|p| &p.pins) {
            let exe = &pin.exe_name;
            if exe.trim().is_empty() {
                return Err("a pin has an empty exe_name".into());
            }
            let size = 1..=MAX_COORDINATE;
            if !size.contains(&pin.width) || !size.contains(&pin.height) {
                return Err(format!(
                    "{exe}: width and height must be 1 to {MAX_COORDINATE}"
                ));
            }
            let position = -MAX_COORDINATE..=MAX_COORDINATE;
            if !position.contains(&pin.x) || !position.contains(&pin.y) {
                return Err(format!("{exe}: x and y must be within {MAX_COORDINATE}"));
            }
        }
        Ok(())
    }

    fn to_toml(&self) -> Result<String, String> {
        let body = toml::to_string_pretty(self).map_err(|e| e.to_string())?;
        Ok(format!("{HEADER}{body}"))
    }
}

fn same_layout(profile: &Profile, key: &[MonitorKey]) -> bool {
    let mut saved = profile.monitors.clone();
    saved.sort();
    saved == key
}

/// `%APPDATA%\tackback\config.toml`
pub fn default_path() -> Option<PathBuf> {
    let app_data = std::env::var_os("APPDATA")?;
    Some(Path::new(&app_data).join("tackback").join("config.toml"))
}

/// Reads the config. A missing file gives the defaults. A broken one is an
/// error, so that nothing overwrites what the user wrote.
pub fn load(path: &Path) -> Result<Config, String> {
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Config::default()),
        Err(e) => return Err(format!("could not read {}: {e}", path.display())),
    };
    // Notepad may save with a byte order mark.
    let text = text.strip_prefix('\u{feff}').unwrap_or(&text);
    Config::parse(text).map_err(|e| format!("{} is not valid: {e}", path.display()))
}

/// Keeps the previous file as `config.toml.bak` and swaps the new one in whole,
/// so a crash cannot leave a half-written config.
pub fn save(path: &Path, config: &Config) -> Result<(), String> {
    let text = config.to_toml()?;
    write_file(path, &text).map_err(|e| format!("could not save {}: {e}", path.display()))
}

fn write_file(path: &Path, text: &str) -> io::Result<()> {
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    let temporary = path.with_extension("toml.tmp");
    let mut file = File::create(&temporary)?;
    file.write_all(text.as_bytes())?;
    file.sync_all()?;
    drop(file);
    if path.exists() {
        fs::copy(path, path.with_extension("toml.bak"))?;
    }
    fs::rename(&temporary, path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::topology::tests::three_monitors;

    const DISCORD: Subject<'static> = Subject {
        exe_name: "Discord.exe",
        class: "Zed::Window",
        title: "#general",
    };

    fn time(second: u32) -> Datetime {
        format!("2026-12-25T08:30:{second:02}").parse().unwrap()
    }

    fn target(x: i32) -> Target {
        Target {
            frame: Rect::from_xywh(x, 289, 1080, 960),
            state: ShowState::Normal,
        }
    }

    fn pinned_config() -> Config {
        let mut config = Config::default();
        config
            .profile_or_new(&three_monitors())
            .pin(&DISCORD, &target(-1920), time(0));
        config
    }

    #[test]
    fn round_trip() {
        let config = pinned_config();
        let text = config.to_toml().unwrap();
        assert_eq!(Config::parse(&text).unwrap(), config);
    }

    #[test]
    fn missing_settings_get_defaults() {
        let config = Config::parse("version = 1\n[settings]\nverify_delay_ms = 0").unwrap();
        assert_eq!(config.settings.verify_delay_ms, 0);
        assert_eq!(config.settings.restore_delay_ms, 2500);
        assert_eq!(config.settings.language, Language::English);
        let thai = Config::parse("version = 1\n[settings]\nlanguage = \"th\"").unwrap();
        assert_eq!(thai.settings.language, Language::Thai);
        assert_eq!(config.settings.hotkeys, Hotkeys::default());
        let off = Config::parse("version = 1\n[settings.hotkeys]\npin = \"\"").unwrap();
        assert_eq!(Hotkeys::parse(&off.settings.hotkeys.pin), Ok(None));
    }

    #[test]
    fn rejects_typos_and_bad_values() {
        let good = pinned_config().to_toml().unwrap();
        for (from, to) in [
            ("enabled = true", "enabld = true"),
            ("version = 1", "version = 2"),
            ("width = 1080\nheight = 960", "width = 0\nheight = 960"),
            ("restore_delay_ms = 2500", "restore_delay_ms = 9000000"),
            ("exe_name = \"Discord.exe\"", "exe_name = \" \""),
            ("Ctrl+Alt+Shift+P", "Ctrl+Hyper+P"),
            ("state = \"normal\"", "state = \"sideways\""),
            ("language = \"en\"", "language = \"xx\""),
        ] {
            assert!(good.contains(from), "{from} missing from:\n{good}");
            assert!(Config::parse(&good.replace(from, to)).is_err(), "{to}");
        }
    }

    #[test]
    fn pinning_again_updates_the_same_pin() {
        let mut config = pinned_config();
        let profile = config.profile_or_new(&three_monitors());
        profile.pins[0].exclude_titles = vec!["Updater".into()];
        profile.pins[0].restore_on_launch = false;

        let result = profile.pin(&DISCORD, &target(2560), time(9));

        assert_eq!(result, Pinned::Updated);
        assert_eq!(profile.pins.len(), 1);
        let pin = &profile.pins[0];
        assert_eq!((pin.x, pin.pinned_at), (2560, time(9)));
        assert_eq!(pin.exclude_titles, ["Updater"]);
        assert!(!pin.restore_on_launch);
    }

    #[test]
    fn each_layout_has_its_own_pins() {
        let mut config = pinned_config();
        let monitors = three_monitors();
        assert!(config.profile(&monitors[..2]).is_none());
        config.profile_or_new(&monitors[..2]);
        assert_eq!(config.profiles.len(), 2);
        assert!(config.profile(&monitors[..2]).unwrap().pins.is_empty());
        assert_eq!(config.profile(&monitors).unwrap().pins.len(), 1);
    }

    #[test]
    fn save_keeps_a_backup_and_load_reads_it_back() {
        let folder = std::env::temp_dir().join(format!("tackback-test-{}", std::process::id()));
        let path = folder.join("config.toml");
        assert_eq!(load(&path).unwrap(), Config::default());

        save(&path, &Config::default()).unwrap();
        save(&path, &pinned_config()).unwrap();
        assert_eq!(load(&path).unwrap(), pinned_config());
        let backup = load(&folder.join("config.toml.bak")).unwrap();
        assert_eq!(backup, Config::default());

        fs::write(&path, "\u{feff}version = 1").unwrap();
        assert_eq!(load(&path).unwrap(), Config::default());
        fs::write(&path, "version = ").unwrap();
        assert!(load(&path).is_err());
        fs::remove_dir_all(&folder).unwrap();
    }
}
