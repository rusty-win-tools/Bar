use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet},
    fs,
    io::ErrorKind,
    path::{Path, PathBuf},
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Edge {
    #[default]
    Top,
    Bottom,
    Left,
    Right,
}

impl Edge {
    pub fn vertical(self) -> bool {
        matches!(self, Self::Left | Self::Right)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Size {
    Slim,
    #[default]
    Regular,
    Large,
}

impl Size {
    pub fn points(self) -> f32 {
        match self {
            Self::Slim => 40.,
            Self::Regular => 48.,
            Self::Large => 58.,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pin {
    pub name: String,
    pub path: PathBuf,
}

pub const ACCENTS: [&str; 6] = ["Mint", "Lilac", "Blue", "Amber", "Pink", "Teal"];
pub const MAX_PROFILES: usize = 16;
pub const MAX_PROFILE_NAME: usize = 40;

// Keep the live settings flat for existing files. Only these preferences travel
// with a profile; pins and the profile library always belong to the bar.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Appearance {
    pub display: Option<String>,
    pub edge: Edge,
    pub size: Size,
    pub only_here: bool,
    pub stretch: bool,
    pub titles: bool,
    pub retract: bool,
    pub light: bool,
    pub accent: usize,
    pub twelve_hour: bool,
    pub seconds: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Profile {
    pub name: String,
    pub appearance: Appearance,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Settings {
    pub display: Option<String>,
    pub edge: Edge,
    pub size: Size,
    pub only_here: bool,
    pub stretch: bool,
    pub titles: bool,
    pub retract: bool,
    pub light: bool,
    pub accent: usize,
    pub twelve_hour: bool,
    pub seconds: bool,
    pub pins: Vec<Pin>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub profiles: Vec<Profile>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub active_profile: Option<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            display: None,
            edge: Edge::Top,
            size: Size::Regular,
            only_here: false,
            stretch: false,
            titles: false,
            retract: false,
            light: false,
            accent: 1,
            twelve_hour: false,
            seconds: false,
            pins: Vec::new(),
            profiles: Vec::new(),
            active_profile: None,
        }
    }
}

pub const MAX_PINS: usize = 128;

impl Settings {
    pub fn load(file: &Path) -> Result<Self> {
        let data = match fs::read(file) {
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(Self::default()),
            result => result.context("Cannot read Bar settings")?,
        };
        let settings = serde_json::from_slice::<Self>(&data).context("Invalid settings file")?;
        settings.validate()?;
        Ok(settings)
    }

    pub fn save(&self, file: &Path) -> Result<()> {
        self.validate()?;
        pulse_ui::save(file, serde_json::to_vec_pretty(self)?)?;
        Ok(())
    }

    fn validate(&self) -> Result<()> {
        ensure!(self.accent < ACCENTS.len(), "Unknown accent color");
        ensure!(self.profiles.len() <= MAX_PROFILES, "Too many profiles");
        for profile in &self.profiles {
            ensure!(profile.name == profile.name.trim(), "Invalid profile name");
            self.check_profile(Some(&profile.name), profile)?;
        }
        if let Some(name) = &self.active_profile {
            self.profile_index(name)?;
        }
        ensure!(self.pins.len() <= MAX_PINS, "Too many pins");
        let mut seen = HashSet::new();
        for pin in &self.pins {
            pin.validate()?;
            ensure!(seen.insert(path_key(&pin.path)), "Duplicate saved pin");
        }
        Ok(())
    }

    pub fn appearance(&self) -> Appearance {
        Appearance {
            display: self.display.clone(),
            edge: self.edge,
            size: self.size,
            only_here: self.only_here,
            stretch: self.stretch,
            titles: self.titles,
            retract: self.retract,
            light: self.light,
            accent: self.accent,
            twelve_hour: self.twelve_hour,
            seconds: self.seconds,
        }
    }

    pub fn set_appearance(&mut self, appearance: Appearance) {
        self.display = appearance.display;
        self.edge = appearance.edge;
        self.size = appearance.size;
        self.only_here = appearance.only_here;
        self.stretch = appearance.stretch;
        self.titles = appearance.titles;
        self.retract = appearance.retract;
        self.light = appearance.light;
        self.accent = appearance.accent;
        self.twelve_hour = appearance.twelve_hour;
        self.seconds = appearance.seconds;
    }

    pub fn active(&self) -> Option<&Profile> {
        let name = self.active_profile.as_ref()?;
        self.profiles.iter().find(|p| &p.name == name)
    }

    fn profile_index(&self, name: &str) -> Result<usize> {
        self.profiles
            .iter()
            .position(|p| p.name == name)
            .context("That profile no longer exists")
    }

    pub fn check_profile(
        &self,
        original: Option<&str>,
        profile: &Profile,
    ) -> Result<Option<usize>> {
        let index = original.map(|name| self.profile_index(name)).transpose()?;
        ensure!(
            index.is_some() || self.profiles.len() < MAX_PROFILES,
            "Remove a profile to save another"
        );
        let name = profile.name.trim();
        ensure!(!name.is_empty(), "Enter a profile name");
        ensure!(
            name.chars().count() <= MAX_PROFILE_NAME && !profile.name.chars().any(char::is_control),
            "Use up to {MAX_PROFILE_NAME} characters on one line"
        );
        let key = name.to_lowercase();
        ensure!(
            !self
                .profiles
                .iter()
                .enumerate()
                .any(|(i, p)| Some(i) != index && p.name.to_lowercase() == key),
            "A profile already uses this name"
        );
        ensure!(
            profile.appearance.accent < ACCENTS.len(),
            "Unknown profile accent color"
        );
        ensure!(
            profile
                .appearance
                .display
                .as_ref()
                .is_none_or(|id| { !id.trim().is_empty() && !id.chars().any(char::is_control) }),
            "Invalid profile display"
        );
        Ok(index)
    }

    pub fn save_profile(
        &mut self,
        original: Option<&str>,
        mut profile: Profile,
        apply: bool,
    ) -> Result<()> {
        let index = self.check_profile(original, &profile)?;
        profile.name = profile.name.trim().to_owned();
        if apply || (original.is_some() && self.active_profile.as_deref() == original) {
            self.active_profile = Some(profile.name.clone());
        }
        if apply {
            self.set_appearance(profile.appearance.clone());
        }
        if let Some(index) = index {
            self.profiles[index] = profile;
        } else {
            self.profiles.push(profile);
        }
        Ok(())
    }

    pub fn apply_profile(&mut self, name: &str) -> Result<()> {
        let profile = &self.profiles[self.profile_index(name)?];
        self.set_appearance(profile.appearance.clone());
        self.active_profile = Some(name.to_owned());
        Ok(())
    }

    pub fn remove_profile(&mut self, name: &str) -> Result<()> {
        let index = self.profile_index(name)?;
        self.profiles.remove(index);
        if self.active_profile.as_deref() == Some(name) {
            self.active_profile = None;
        }
        Ok(())
    }

    pub fn add(&mut self, pin: Pin) -> Result<()> {
        pin.validate()?;
        let key = path_key(&pin.path);
        ensure!(
            !self.pins.iter().any(|p| path_key(&p.path) == key),
            "This application is already pinned"
        );
        ensure!(self.pins.len() < MAX_PINS, "Remove a pin to add another");
        self.pins.push(pin);
        Ok(())
    }

    pub fn move_pin(&mut self, from: usize, to: usize) {
        if from != to && from < self.pins.len() && to < self.pins.len() {
            let pin = self.pins.remove(from);
            self.pins.insert(to, pin);
        }
    }
}

impl Pin {
    fn validate(&self) -> Result<()> {
        ensure!(
            !self.name.trim().is_empty()
                && self.name.chars().count() <= 255
                && !self.name.chars().any(char::is_control),
            "Invalid application name"
        );
        check_path(&self.path, "exe")
    }
}

/// Only ordinary drive-rooted paths. Shell namespaces, device paths, streams,
/// arguments and relative components have no representation in a pin.
pub fn check_path(path: &Path, extension: &str) -> Result<()> {
    let text = path.to_str().context("The path is not valid Unicode")?;
    let bytes = text.as_bytes();
    ensure!(
        bytes.len() > 3
            && bytes[0].is_ascii_alphabetic()
            && &bytes[1..3] == b":\\"
            && text.encode_utf16().count() < 32767
            && !text[3..].contains(['/', '*', '?', ':', '"', '<', '>', '|'])
            && !text.chars().any(char::is_control)
            && text[3..]
                .split('\\')
                .all(|part| !part.is_empty() && !part.ends_with(['.', ' ']) && !device_name(part))
            && path
                .extension()
                .is_some_and(|s| s.eq_ignore_ascii_case(extension)),
        "Choose a local .{extension} file, without commands or arguments"
    );
    Ok(())
}

fn device_name(part: &str) -> bool {
    let stem = part
        .split('.')
        .next()
        .unwrap_or_default()
        .trim_end()
        .to_ascii_uppercase();
    matches!(stem.as_str(), "CON" | "PRN" | "NUL" | "AUX")
        || (stem.starts_with("COM") || stem.starts_with("LPT"))
            && matches!(stem.as_bytes().get(3..), Some([b'1'..=b'9']))
}

fn path_key(path: &Path) -> String {
    path.to_string_lossy().to_lowercase()
}

pub fn app_name(path: &Path) -> String {
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    let mut chars = stem.chars();
    match chars.next() {
        Some(c) => format!("{}{}", c.to_uppercase(), chars.as_str()),
        None => "Application".to_owned(),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct WindowId {
    pub hwnd: isize,
    pub pid: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Window {
    pub id: WindowId,
    pub title: String,
    pub path: Option<PathBuf>,
    pub display: String,
    pub minimized: bool,
    pub active: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Key {
    App(String),
    Window(WindowId),
}

impl Window {
    fn key(&self) -> Key {
        if let Some(path) = &self.path {
            let key = path_key(path);
            // These processes host unrelated apps. Don't offer to pin the host
            // or merge its windows into a single meaningless task.
            if !matches!(
                key.rsplit('\\').next(),
                Some("applicationframehost.exe" | "dllhost.exe" | "rundll32.exe" | "conhost.exe")
            ) {
                return Key::App(key);
            }
        }
        Key::Window(self.id)
    }
}

#[derive(Clone, Debug)]
pub struct Group {
    pub key: Key,
    pub name: String,
    pub pin: Option<usize>,
    pub windows: Vec<Window>,
}

impl Group {
    pub fn active(&self) -> bool {
        self.windows.iter().any(|w| w.active)
    }

    pub fn primary(&self) -> Action {
        match self.windows.as_slice() {
            [] => Action::Launch(self.pin.expect("empty groups are pins")),
            [window] => Action::Window(window.id, Intent::Toggle),
            _ => Action::Details(self.key.clone()),
        }
    }

    pub fn path<'a>(&'a self, settings: &'a Settings) -> Option<&'a Path> {
        match &self.key {
            Key::Window(_) => None,
            Key::App(_) => self
                .pin
                .map(|i| settings.pins[i].path.as_path())
                .or_else(|| self.windows.first()?.path.as_deref()),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    Launch(usize),
    Window(WindowId, Intent),
    Details(Key),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Intent {
    Toggle,
    Switch,
    Minimize,
}

impl Intent {
    pub fn should_minimize(self, foreground: bool, minimized: bool) -> bool {
        !minimized && (self == Self::Minimize || (self == Self::Toggle && foreground))
    }
}

/// The first `settings.pins.len()` slots always correspond to pin order.
/// Keep the remaining slots stable across EnumWindows' changing Z-order.
pub fn groups(
    settings: &Settings,
    windows: &[Window],
    here: &str,
    previous: &[Group],
) -> Vec<Group> {
    let mut result: Vec<Group> = settings
        .pins
        .iter()
        .enumerate()
        .map(|(i, pin)| Group {
            key: Key::App(path_key(&pin.path)),
            name: pin.name.clone(),
            pin: Some(i),
            windows: Vec::new(),
        })
        .collect();
    let mut indices: HashMap<_, _> = result
        .iter()
        .enumerate()
        .map(|(i, g)| (g.key.clone(), i))
        .collect();
    for window in windows {
        if settings.only_here && window.display != here {
            continue;
        }
        let key = window.key();
        let index = indices.entry(key.clone()).or_insert_with(|| {
            let name = match (&key, &window.path) {
                (Key::App(_), Some(path)) => app_name(path),
                _ => window.title.clone(),
            };
            result.push(Group {
                key,
                name,
                pin: None,
                windows: Vec::new(),
            });
            result.len() - 1
        });
        result[*index].windows.push(window.clone());
    }
    let old_groups: HashMap<_, _> = previous
        .iter()
        .enumerate()
        .map(|(i, g)| (&g.key, i))
        .collect();
    let old_windows: HashMap<_, _> = previous
        .iter()
        .flat_map(|g| &g.windows)
        .enumerate()
        .map(|(i, w)| (w.id, i))
        .collect();
    result[settings.pins.len()..]
        .sort_by_key(|g| old_groups.get(&g.key).copied().unwrap_or(usize::MAX));
    for group in &mut result {
        group
            .windows
            .sort_by_key(|w| old_windows.get(&w.id).copied().unwrap_or(usize::MAX));
    }
    result
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Match {
    pub group: usize,
    pub window: Option<usize>,
}

impl Match {
    pub fn action(self, groups: &[Group]) -> Action {
        let group = &groups[self.group];
        match self.window {
            Some(i) => Action::Window(group.windows[i].id, Intent::Switch),
            None => group.primary(),
        }
    }
}

pub fn search(groups: &[Group], filter: Option<&Key>, query: &str) -> Vec<Match> {
    let query = query.to_lowercase();
    let words: Vec<_> = query.split_whitespace().collect();
    let mut hits = Vec::new();
    for (i, g) in groups.iter().enumerate() {
        if filter.is_some_and(|key| &g.key != key) {
            continue;
        }
        let name = g.name.to_lowercase();
        if g.windows.is_empty() && words.iter().all(|&word| name.contains(word)) {
            hits.push(Match {
                group: i,
                window: None,
            });
        }
        for (j, w) in g.windows.iter().enumerate() {
            let title = w.title.to_lowercase();
            if words
                .iter()
                .all(|&word| name.contains(word) || title.contains(word))
            {
                hits.push(Match {
                    group: i,
                    window: Some(j),
                });
            }
        }
    }
    hits
}

#[cfg(test)]
pub mod fixtures {
    use super::*;

    pub fn profile(name: &str, settings: &Settings) -> Profile {
        Profile {
            name: name.into(),
            appearance: settings.appearance(),
        }
    }

    pub fn pin(name: &str) -> Pin {
        Pin {
            name: name.into(),
            path: format!(r"C:\Sample Apps\{name}.exe").into(),
        }
    }

    pub fn window(id: isize, app: &str, title: &str) -> Window {
        Window {
            id: WindowId {
                hwnd: id,
                pid: id as u32 + 10,
            },
            title: title.into(),
            path: Some(pin(app).path),
            display: "A".into(),
            minimized: false,
            active: false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{fixtures::*, *};

    struct Fixture(PathBuf);

    impl Fixture {
        fn new(test: &str) -> Self {
            let root = PathBuf::from(format!(".bar-test-{test}-{}", std::process::id()));
            fs::create_dir(&root).unwrap();
            Self(root)
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn only_absolute_local_exe_syntax_is_persistable() {
        for bad in [
            "cmd",
            "demo.exe",
            r"C:demo.exe",
            r"\\host\share\app.exe",
            r"\\?\C:\Tools\app.exe",
            r"C:\Apps\..\app.exe",
            r"C:\Apps\app.cmd",
            r#"C:\Apps\"app.exe""#,
            r"C:\app.exe /open",
            r"C:\app.exe --option",
            r"C:\tool.exe:stream.exe",
            r"C:\NUL.exe",
            r"C:\A\COM1\name.exe",
            "C:\\app\0.exe",
            "https://example.invalid/app.exe",
        ] {
            let mut settings = Settings::default();
            assert!(
                settings
                    .add(Pin {
                        name: "Test".into(),
                        path: bad.into()
                    })
                    .is_err(),
                "{bad}"
            );
            assert!(settings.pins.is_empty());
        }
        assert!(check_path(Path::new(r"D:\Apps & Tools\Éditeur β.EXE"), "exe").is_ok());
    }

    #[test]
    fn reordered_pins_and_appearance_survive_updates_without_overwriting_invalid_data() {
        let fixture = Fixture::new("pins");
        let file = fixture.0.join("settings.json");
        let mut settings = Settings::load(&file).unwrap();
        settings.add(pin("Viewer")).unwrap();
        settings.add(pin("Música")).unwrap();
        settings.add(pin("Editor")).unwrap();
        assert!(settings.add(pin("editor")).is_err());
        settings.save(&file).unwrap();
        settings.move_pin(2, 0);
        settings.move_pin(0, 9);
        settings.light = true;
        settings.edge = Edge::Left;
        settings.save(&file).unwrap();
        let saved = Settings::load(&file).unwrap();
        assert_eq!(saved, settings);
        assert_eq!(
            saved.pins,
            vec![pin("Editor"), pin("Viewer"), pin("Música")]
        );
        fs::write(&file, br#"{"pins":[{"name":"Bad","path":"not a path"}]}"#).unwrap();
        let original = fs::read(&file).unwrap();
        assert!(Settings::load(&file).is_err());
        assert_eq!(fs::read(&file).unwrap(), original);
    }

    #[test]
    fn legacy_settings_and_profiles_round_trip_without_resetting_live_edits() {
        let fixture = Fixture::new("profiles");
        let file = fixture.0.join("settings.json");
        let legacy = br#"{
            "display":"B","edge":"Left","size":"Slim","only_here":true,
            "light":true,"accent":4,"pins":[{"name":"Notes","path":"C:\\Apps\\Notes.exe"}]
        }"#;
        fs::write(&file, legacy).unwrap();
        let mut settings = Settings::load(&file).unwrap();
        assert!(settings.profiles.is_empty() && settings.active().is_none());
        assert_eq!(settings.edge, Edge::Left);
        assert_eq!(settings.display.as_deref(), Some("B"));
        assert_eq!(settings.pins[0].path, Path::new(r"C:\Apps\Notes.exe"));
        assert_eq!(fs::read(&file).unwrap(), legacy);

        let desk = profile("Büro", &settings);
        settings.save_profile(None, desk.clone(), false).unwrap();
        settings
            .save_profile(None, profile("Away", &Settings::default()), true)
            .unwrap();
        settings.apply_profile("Büro").unwrap();
        settings.save(&file).unwrap();
        let mut restored = Settings::load(&file).unwrap();
        assert_eq!(restored, settings);
        assert_eq!(restored.active(), Some(&desk));
        assert_eq!(restored.appearance(), desk.appearance);
        restored.edge = Edge::Right;
        restored.save(&file).unwrap();
        let edited = Settings::load(&file).unwrap();
        assert_eq!(edited.edge, Edge::Right);
        assert_eq!(edited.active(), Some(&desk));
        assert_eq!(edited.pins, settings.pins);

        let saved = serde_json::to_value(edited).unwrap();
        for (key, value) in [
            ("accent", serde_json::json!(99)),
            ("pins", serde_json::json!([])),
            ("display", serde_json::json!("")),
        ] {
            let mut invalid = saved.clone();
            invalid["profiles"][1]["appearance"][key] = value;
            let bytes = serde_json::to_vec(&invalid).unwrap();
            fs::write(&file, &bytes).unwrap();
            assert!(Settings::load(&file).is_err());
            assert_eq!(fs::read(&file).unwrap(), bytes);
        }
    }

    #[test]
    fn profiles_update_and_rename_explicitly_and_removal_never_changes_the_live_bar() {
        let mut settings = Settings {
            pins: vec![pin("Viewer")],
            ..Settings::default()
        };
        settings
            .save_profile(None, profile("  Desk  ", &settings), true)
            .unwrap();
        settings.edge = Edge::Bottom;
        let mut renamed = settings.active().unwrap().clone();
        renamed.name = "Work".into();
        settings.save_profile(Some("Desk"), renamed, false).unwrap();
        assert_eq!(settings.active_profile.as_deref(), Some("Work"));
        assert_eq!(settings.active().unwrap().appearance.edge, Edge::Top);
        assert_eq!(settings.edge, Edge::Bottom);
        let updated = profile("Work", &settings);
        settings
            .save_profile(Some("Work"), updated.clone(), true)
            .unwrap();
        assert_eq!(settings.active(), Some(&updated));
        assert!(settings.remove_profile("Desk").is_err());
        assert_eq!(settings.active(), Some(&updated));
        settings.remove_profile("Work").unwrap();
        assert!(settings.active_profile.is_none() && settings.profiles.is_empty());
        assert_eq!(settings.appearance(), updated.appearance);
        assert_eq!(settings.pins, vec![pin("Viewer")]);
    }

    #[test]
    fn invalid_or_stale_profile_changes_are_atomic_and_the_limit_allows_edits() {
        let mut settings = Settings::default();
        settings
            .save_profile(None, profile("Café", &settings), true)
            .unwrap();
        let before = settings.clone();
        for name in [
            "",
            "   ",
            "Name\n",
            " CAFÉ ",
            &"é".repeat(MAX_PROFILE_NAME + 1),
        ] {
            assert!(
                settings
                    .save_profile(None, profile(name, &settings), true)
                    .is_err()
            );
        }
        assert!(settings.apply_profile("Missing").is_err());
        assert!(
            settings
                .save_profile(Some("Missing"), profile("Twin", &settings), true)
                .is_err()
        );
        assert_eq!(settings, before);
        for n in 1..MAX_PROFILES {
            settings
                .save_profile(None, profile(&format!("Layout {n}"), &settings), false)
                .unwrap();
        }
        let last = profile("Focus", &settings);
        assert!(settings.save_profile(None, last.clone(), false).is_err());
        assert!(
            settings
                .save_profile(Some("Café"), profile("layout 1", &settings), false)
                .is_err()
        );
        settings
            .save_profile(Some("Café"), last.clone(), false)
            .unwrap();
        assert_eq!(settings.active(), Some(&last));
    }

    #[test]
    fn window_group_actions_do_not_launch_a_second_copy_on_normal_click() {
        let settings = Settings {
            pins: vec![pin("Writer"), pin("Music")],
            ..Settings::default()
        };
        let mut tasks = vec![window(1, "WRITER", "First"), window(2, "writer", "Second")];
        tasks[1].active = true;
        let grouped = groups(&settings, &tasks, "A", &[]);
        assert_eq!(grouped.len(), 2);
        assert!(grouped[0].active());
        assert_eq!(
            grouped[0].primary(),
            Action::Details(grouped[0].key.clone())
        );
        assert_eq!(grouped[1].primary(), Action::Launch(1));
        let one = groups(&settings, &tasks[1..], "A", &grouped);
        assert_eq!(
            one[0].primary(),
            Action::Window(tasks[1].id, Intent::Toggle)
        );
        let hit = search(&grouped, Some(&grouped[0].key), "Second")[0];
        assert_eq!(
            hit.action(&grouped),
            Action::Window(tasks[1].id, Intent::Switch)
        );
        assert!(Intent::Toggle.should_minimize(true, false));
        assert!(!Intent::Toggle.should_minimize(false, false));
        assert!(!Intent::Toggle.should_minimize(true, true));
        assert!(!Intent::Switch.should_minimize(true, false));
        assert!(Intent::Minimize.should_minimize(false, false));
    }

    #[test]
    fn ordering_and_search_survive_z_order_changes_and_monitor_filtering() {
        let mut settings = Settings {
            pins: vec![pin("Tools")],
            ..Settings::default()
        };
        let mut tasks = [
            window(1, "Viewer", "Résumé 2025"),
            window(2, "Reader", "Guide"),
            window(3, "Viewer", "Résumé 2026"),
            window(4, "Tools", "Guide"),
        ];
        tasks[3].display = "B".into();
        tasks[2].minimized = true;
        let first = groups(&settings, &tasks, "A", &[]);
        tasks.reverse();
        let reversed = groups(&settings, &tasks, "A", &first);
        assert_eq!(reversed[1].windows, first[1].windows);
        assert_eq!(reversed[2].key, first[2].key);
        let hits = search(&reversed, None, "VIEWER  2026  résu");
        assert_eq!(hits.len(), 1);
        assert_eq!(
            hits[0].action(&reversed),
            Action::Window(tasks[1].id, Intent::Switch)
        );
        assert_eq!(search(&reversed, None, "guide").len(), 2);
        settings.only_here = true;
        let here = groups(&settings, &tasks, "A", &reversed);
        assert_eq!(search(&here, None, "guide").len(), 1);
        assert_eq!(
            search(&here, None, "tools")[0].action(&here),
            Action::Launch(0)
        );
    }

    #[test]
    fn unknown_processes_and_shared_hosts_stay_separate() {
        let mut tasks = [
            window(1, "ApplicationFrameHost", "App one"),
            window(2, "applicationframehost", "App two"),
            window(3, "Unknown", "App three"),
            window(4, "Unknown", "App four"),
        ];
        tasks[2].path = None;
        tasks[3].path = None;
        let settings = Settings::default();
        let result = groups(&settings, &tasks, "A", &[]);
        assert_eq!(result.len(), 4);
        assert!(result.iter().all(|g| g.path(&settings).is_none()));
    }
}
