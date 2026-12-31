use anyhow::{Context, Result, bail, ensure};
use rusty_bar_engine::{
    desktop::{self, Display},
    icons,
    model::{self, Group, Intent, Pin, Profile, Settings, Window},
    shell,
    strip::Metrics,
};
use serde_json::{Value, json};
use std::{
    fs::{File, OpenOptions},
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

#[derive(Default)]
pub struct Engine {
    host: u32,
    session: Option<File>,
    warning: Option<String>,
    settings: Option<Settings>,
    windows: Vec<Window>,
    displays: Vec<Display>,
    groups: Vec<Group>,
    pending: Option<PathBuf>,
}

fn text<'a>(r: &'a Value, key: &str) -> Result<&'a str> {
    r[key].as_str().with_context(|| format!("Missing {key}"))
}

fn find_pin(settings: &Settings, path: &str) -> Result<usize> {
    settings
        .pins
        .iter()
        .position(|p| p.path == Path::new(path))
        .context("That pin is no longer available.")
}

fn token(w: &Window) -> String {
    format!("{}:{}", w.id.pid, w.id.hwnd)
}

fn icon_key(group: &Group, settings: &Settings) -> String {
    group.windows.first().map(token).unwrap_or_else(|| {
        group
            .path(settings)
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_default()
    })
}

fn change(settings: &mut Settings, pending: &mut Option<PathBuf>, r: &Value) -> Result<()> {
    match text(r, "op")? {
        "pin" => {
            let path = pending.clone().context("Choose an app to preview first.")?;
            ensure!(path == Path::new(text(r, "path")?), "Choose the app again.");
            desktop::local_app(&path)?;
            settings.add(Pin {
                name: text(r, "name")?.trim().into(),
                path,
            })?;
        }
        "unpin" => {
            settings.pins.remove(find_pin(settings, text(r, "path")?)?);
        }
        op @ ("earlier" | "later") => {
            let i = find_pin(settings, text(r, "path")?)?;
            settings.move_pin(
                i,
                if op == "earlier" {
                    i.saturating_sub(1)
                } else {
                    i + 1
                },
            );
        }
        "reorder" => {
            let from = find_pin(settings, text(r, "path")?)?;
            let to = find_pin(settings, text(r, "target")?)?;
            settings.move_pin(from, to);
        }
        "saveLayout" => {
            let mut layout = settings.appearance();
            layout.display = serde_json::from_value(r["display"].clone())?;
            layout.edge = serde_json::from_value(r["edge"].clone())?;
            layout.size = serde_json::from_value(r["size"].clone())?;
            layout.titles = r["titles"] == true;
            layout.twelve_hour = r["twelve"] == true;
            layout.only_here = r["onlyHere"] == true;
            layout.stretch = r["stretch"] == true;
            layout.seconds = r["seconds"] == true;
            layout.light = r["light"] == true;
            layout.retract = r["retract"] == true;
            if !r["accent"].is_null() {
                layout.accent = serde_json::from_value(r["accent"].clone())?;
            }
            ensure!(layout.accent < model::ACCENTS.len(), "Choose a Bar accent.");
            let name = text(r, "name")?.trim();
            if name.is_empty() {
                settings.set_appearance(layout);
            } else {
                let original = r["original"].as_str();
                settings.save_profile(
                    original,
                    Profile {
                        name: name.to_owned(),
                        appearance: layout,
                    },
                    r["apply"] != false,
                )?;
            }
        }
        "applyProfile" => settings.apply_profile(text(r, "name")?)?,
        "removeProfile" => settings.remove_profile(text(r, "name")?)?,
        _ => bail!("Unknown Bar command."),
    }
    Ok(())
}

impl Engine {
    fn open_settings(&mut self, dir: &Path) -> Result<()> {
        if self.session.is_some() {
            return Ok(());
        }
        let session = OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(dir.join("session.lock"))
            .context("Could not open the Bar session.")?;
        session
            .try_lock()
            .context("Another Bar preview is already running. Close it, then refresh.")?;
        self.session = Some(session);
        self.settings = Some(match Settings::load(&dir.join("settings.json")) {
            Ok(settings) => settings,
            Err(error) => {
                self.warning = Some(format!(
                    "{error:#}. Changes apply only to this session. Repair or rename settings.json while Bar is closed."
                ));
                Settings::default()
            }
        });
        Ok(())
    }

    fn check_saved(&self, file: &Path) -> Result<()> {
        if self.warning.is_none() {
            ensure!(
                self.settings.as_ref() == Some(&Settings::load(file)?),
                "Bar settings changed on disk. Reopen Bar to load them."
            );
        }
        Ok(())
    }

    fn update(&mut self, file: &Path, request: &Value) -> Result<()> {
        let mut next = self.settings.clone().context("Refresh Bar first.")?;
        change(&mut next, &mut self.pending, request)?;
        self.check_saved(file)?;
        if self.warning.is_none() {
            next.save(file)?;
        }
        if request["op"] == "pin" {
            self.pending = None;
        }
        self.settings = Some(next);
        Ok(())
    }

    fn view(&mut self) -> Result<Value> {
        let settings = self.settings.as_ref().context("Refresh Bar first.")?;
        let display = Display::select(&self.displays, settings)
            .context("Refresh Bar to read the displays.")?;
        self.groups = model::groups(settings, &self.windows, &display.id, &self.groups);
        let placement = display.placement(settings, self.groups.len(), false);
        let length = if placement.vertical {
            placement.height
        } else {
            placement.width
        };
        let slots = Metrics::new(settings).slots(
            length as f32 * 96. / display.dpi as f32,
            self.groups.len(),
            self.groups.iter().position(Group::active),
        );
        let groups: Vec<_> = self
            .groups
            .iter()
            .map(|g| {
                let windows: Vec<_> = g
                    .windows
                    .iter()
                    .map(|w| {
                        json!({
                            "title":w.title,"id":token(w),"minimized":w.minimized,"active":w.active,
                            "display":w.display.replace(r"\\.\DISPLAY","Display ")
                        })
                    })
                    .collect();
                json!({"name":g.name,"path":g.path(settings),"icon":icon_key(g,settings),"pinned":g.pin.is_some(),
                "windows":windows, "active":g.active()})
            })
            .collect();
        Ok(json!({
            "engine":std::process::id(),"groups":groups,"displays":self.displays,
            "layout":settings.appearance(),"placement":placement,"slots":slots,"warning":self.warning,
            "rail":display.placement(settings,groups.len(),true), "fullscreen":display.fullscreen(self.host),
            "accents":model::ACCENTS,
            "profiles":settings.profiles, "active":settings.active_profile,
            "modified":settings.active().is_some_and(|p| p.appearance!=settings.appearance()),
            "display":display.name
        }))
    }

    pub fn handle(&mut self, r: &Value) -> Result<Value> {
        let op = text(r, "op")?;
        if op == "refresh" {
            self.open_settings(&crate::data_dir()?)?;
            let displays = desktop::displays()?;
            let host = serde_json::from_value(r["host"].clone())?;
            let windows = desktop::windows(host)?;
            self.host = host;
            self.windows = windows;
            self.displays = displays;
            return self.view();
        }
        ensure!(self.session.is_some(), "Refresh Bar before continuing.");
        if op == "cancelPin" {
            self.pending = None;
            return Ok(Value::Null);
        }
        if matches!(op, "inspect" | "pick") {
            let inputs: Vec<PathBuf> = if op == "pick" {
                let Some(path) = shell::choose(serde_json::from_value(r["owner"].clone())?)? else {
                    return Ok(Value::Null);
                };
                vec![path]
            } else {
                serde_json::from_value(r["inputs"].clone())?
            };
            let pin = shell::inspect(&inputs)?;
            let response = json!({"name":pin.name,"path":pin.path,"source":inputs.first()});
            self.pending = Some(pin.path);
            return Ok(response);
        }
        if op == "folder" {
            shell::folder(text(r, "name")?)?;
            return Ok(Value::Null);
        }
        if matches!(op, "switch" | "minimize" | "toggle") {
            let id = text(r, "id")?;
            let title = text(r, "title")?;
            let window = self
                .windows
                .iter()
                .find(|w| token(w) == id && w.title == title)
                .context("Window unavailable. Refresh Bar.")?;
            desktop::act(
                window,
                match op {
                    "switch" => Intent::Switch,
                    "toggle" => Intent::Toggle,
                    _ => Intent::Minimize,
                },
                self.host,
            )?;
            return Ok(Value::Null);
        }
        let settings = self
            .settings
            .as_ref()
            .context("Refresh Bar before continuing.")?;
        if op == "icon" {
            let key = text(r, "key")?;
            let icon = self
                .groups
                .iter()
                .find(|g| icon_key(g, settings) == key)
                .and_then(|group| icons::read(group, settings));
            return Ok(json!(icon));
        }
        let file = crate::data_dir()?.join("settings.json");
        if op == "launch" {
            self.check_saved(&file)?;
            let pin = &settings.pins[find_pin(settings, text(r, "path")?)?];
            desktop::local_app(&pin.path)?;
            Command::new(&pin.path)
                .current_dir(pin.path.parent().context("No app folder.")?)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .context("Windows could not open this application.")?;
            return Ok(Value::Null);
        }
        self.update(&file, r)?;
        self.view()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn session_lock_and_read_errors_never_replace_invalid_or_externally_changed_settings() {
        struct SessionDir(PathBuf);
        impl Drop for SessionDir {
            fn drop(&mut self) {
                let _ = fs::remove_dir_all(&self.0);
            }
        }
        let root = PathBuf::from(format!(".bar-preview-session-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let dir = SessionDir(root);
        let file = dir.0.join("settings.json");
        let update = json!({"op":"saveLayout","name":"","edge":"Right","size":"Slim"});
        let mut live = Engine::default();
        let mut second = Engine::default();
        live.open_settings(&dir.0).unwrap();
        assert!(second.open_settings(&dir.0).is_err());
        fs::write(&file, b"invalid").unwrap();
        assert!(live.update(&file, &update).is_err());
        assert!(!live.settings.as_ref().unwrap().edge.vertical());
        drop(live);
        second.open_settings(&dir.0).unwrap();
        assert!(second.warning.is_some());
        second.update(&file, &update).unwrap();
        assert!(second.settings.as_ref().unwrap().edge.vertical());
        assert_eq!(fs::read(&file).unwrap(), b"invalid");
    }

    #[test]
    fn switching_layouts_never_changes_global_pin_order() {
        let mut settings = Settings::default();
        for name in ["Alpha", "Beta"] {
            settings
                .add(Pin {
                    name: name.into(),
                    path: format!(r"C:\Apps\{name}.exe").into(),
                })
                .unwrap();
        }
        change(
            &mut settings,
            &mut None,
            &json!({"op":"saveLayout","name":"Writing","edge":"Left","size":"Slim","titles":true}),
        )
        .unwrap();
        change(
            &mut settings,
            &mut None,
            &json!({"op":"earlier","path":r"C:\Apps\Beta.exe"}),
        )
        .unwrap();
        change(
            &mut settings,
            &mut None,
            &json!({"op":"applyProfile","name":"Writing"}),
        )
        .unwrap();
        assert!(settings.edge.vertical());
        assert_eq!(settings.pins[0].name, "Beta");
    }

    #[test]
    fn saved_profile_can_be_customized_and_renamed_without_changing_live_bar() {
        let mut settings = Settings::default();
        let before = settings.appearance();
        let mut request = json!({"op":"saveLayout","name":"Video","apply":false,"edge":"Bottom","size":"Slim",
            "light":true,"retract":true,"accent":3,"seconds":true});
        change(&mut settings, &mut None, &request).unwrap();
        request["original"] = json!("Video");
        request["name"] = json!("Review");
        change(&mut settings, &mut None, &request).unwrap();
        assert_eq!(settings.appearance(), before);
        assert_eq!(settings.profiles.len(), 1);
        settings.apply_profile("Review").unwrap();
        assert!(settings.light && settings.seconds && settings.retract);
        assert_eq!(settings.accent, 3);
        request["accent"] = json!(999);
        assert!(change(&mut settings, &mut None, &request).is_err());
    }

    #[test]
    fn cannot_pin_an_unreviewed_or_substituted_target() {
        let mut s = Settings::default();
        let r = json!({"op":"pin","path":r"C:\Other.exe","name":"App"});
        assert!(change(&mut s, &mut None, &r).is_err());
        assert!(change(&mut s, &mut Some("C:\\Chosen.exe".into()), &r).is_err());
        assert!(s.pins.is_empty());
    }
}
