//! Exercise egui's in-memory input/output only. No native viewport is created
//! and no resulting action is dispatched to the operating system.
use super::*;
use model::{Appearance, Edge, Intent, Profile, Size, fixtures::*};
use pulse_ui::egui::Event as Input;

struct Fixture {
    ctx: Context,
    mark: TextureHandle,
    settings: Settings,
    desktop: Desktop,
    groups: Vec<Group>,
    panel: Panel,
}

impl Fixture {
    fn new() -> Self {
        let ctx = Context::default();
        pulse_ui::fonts(&ctx);
        Palette::new(false, "Bar").apply(&ctx, false);
        let icon = pulse_ui::app_icon("Bar");
        let mark = ctx.load_texture(
            "mark",
            ColorImage::from_rgba_unmultiplied([64, 64], &icon.rgba),
            TextureOptions::LINEAR,
        );
        let screen = Bounds {
            x: 0,
            y: 0,
            w: 1280,
            h: 800,
        };
        let desktop = Desktop {
            displays: vec![Display {
                id: "A".into(),
                bounds: screen,
                work: screen,
                dpi: 96,
                primary: true,
            }],
            windows: vec![
                window(1, "Editor", "West project"),
                window(2, "Editor", "East project"),
                window(3, "Notes", "Shopping"),
            ],
            fullscreen: None,
        };
        let settings = Settings {
            pins: vec![pin("Editor"), pin("Music")],
            ..Settings::default()
        };
        let groups = model::groups(&settings, &desktop.windows, "A", &[]);
        Self {
            ctx,
            mark,
            settings,
            desktop,
            groups,
            panel: Panel::default(),
        }
    }

    fn bar(&self) -> Bounds {
        self.desktop.displays[0].bar(&self.settings, self.groups.len(), false)
    }

    fn point(&self, index: usize) -> Pos2 {
        let bar = self.bar();
        let rect = Rect::from_min_size(Pos2::ZERO, vec2(bar.w as f32, bar.h as f32));
        layout::slots(rect, &self.settings, self.groups.len(), None)
            .into_iter()
            .find(|s| s.tile == layout::Tile::Group(index))
            .unwrap()
            .rect
            .center()
    }

    fn frame(&mut self, events: Vec<Input>) -> Event {
        let bar = self.bar();
        let display = &self.desktop.displays[0];
        let size = if self.panel.open {
            let panel = display.popup(self.settings.edge, bar, self.panel.anchor, [462., 550.]);
            vec2(panel.w as f32, panel.h as f32) / display.scale()
        } else {
            vec2(bar.w as f32, bar.h as f32) / display.scale()
        };
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
            focused: self.panel.open,
            events,
            ..RawInput::default()
        };
        let mut event = Event::None;
        let _ = self.ctx.run(input, |ctx| {
            let view = View {
                mark: &self.mark,
                groups: &self.groups,
                desktop: &self.desktop,
                icons: None,
                clock: &Clock::now(),
                t: Palette::new(false, "Bar"),
                busy: false,
                warning: None,
            };
            if self.panel.open {
                event = self.panel.render(
                    ctx,
                    view,
                    &mut self.settings,
                    &self.desktop.displays[0],
                    bar,
                );
            } else {
                event = strip::render(ctx, view, &self.settings, false).event;
            }
        });
        event
    }

    fn click(&mut self, index: usize, button: PointerButton) -> Event {
        let pos = self.point(index);
        self.frame(vec![Input::PointerMoved(pos)]);
        self.frame(vec![pointer(pos, button, true)]);
        self.frame(vec![pointer(pos, button, false)])
    }
}

fn pointer(pos: Pos2, button: PointerButton, pressed: bool) -> Input {
    Input::PointerButton {
        pos,
        button,
        pressed,
        modifiers: Modifiers::NONE,
    }
}

fn key(key: Key) -> Input {
    shortcut(key, Modifiers::NONE)
}

fn shortcut(key: Key, modifiers: Modifiers) -> Input {
    Input::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    }
}

#[test]
fn strip_clicks_route_without_taking_keyboard_focus() {
    let mut f = Fixture::new();
    assert!(matches!(
        f.click(0, PointerButton::Primary),
        Event::Act(Action::Details(_))
    ));
    assert!(matches!(
        f.click(0, PointerButton::Middle),
        Event::Act(Action::Launch(0))
    ));
    assert!(matches!(
        f.click(1, PointerButton::Primary),
        Event::Act(Action::Launch(1))
    ));
    assert!(
        matches!(f.click(2, PointerButton::Primary), Event::Act(Action::Window(id, Intent::Toggle))
        if id == f.desktop.windows[2].id)
    );
    assert!(matches!(
        f.click(2, PointerButton::Secondary),
        Event::Act(Action::Details(_))
    ));
}

#[test]
fn dragging_a_pin_is_a_move_not_a_launch() {
    let mut f = Fixture::new();
    let (from, to) = (f.point(1), f.point(0));
    f.frame(vec![Input::PointerMoved(from)]);
    f.frame(vec![pointer(from, PointerButton::Primary, true)]);
    f.frame(vec![Input::PointerMoved(to)]);
    assert!(matches!(
        f.frame(vec![pointer(to, PointerButton::Primary, false)]),
        Event::Move(1, 0)
    ));
}

#[test]
fn keyboard_can_choose_an_individual_window_or_a_filtered_pin() {
    let mut f = Fixture::new();
    f.panel
        .toggle(Page::Windows(Some(f.groups[0].key.clone())), 0.25);
    f.frame(vec![]);
    f.frame(vec![key(Key::ArrowDown)]);
    assert!(
        matches!(f.frame(vec![key(Key::Enter)]), Event::Act(Action::Window(id, Intent::Switch))
        if id == f.desktop.windows[1].id)
    );
    f.panel.toggle(Page::Windows(None), 0.5);
    f.frame(vec![]);
    f.frame(vec![Input::Text("music".into())]);
    assert!(matches!(
        f.frame(vec![key(Key::Enter)]),
        Event::Act(Action::Launch(1))
    ));
}

#[test]
fn drops_require_review_and_escape_does_not_save_a_pin() {
    let mut f = Fixture::new();
    let before = f.settings.clone();
    let incoming = pin("Atlas");
    assert!(matches!(
        f.panel.dropped(std::slice::from_ref(&incoming.path)),
        Event::Start(Job::Inspect(_))
    ));
    f.panel.review(incoming);
    f.frame(vec![]);
    assert!(matches!(f.frame(vec![key(Key::Escape)]), Event::Close));
    assert_eq!(f.settings, before);
}

#[test]
fn keyboard_switch_repositions_filters_and_follows_a_returning_display_without_replacing_pins() {
    let mut f = Fixture::new();
    let desk = profile("Desk", &f.settings);
    let talk = Profile {
        name: "Presentation".into(),
        appearance: Appearance {
            display: Some("B".into()),
            edge: Edge::Right,
            size: Size::Large,
            only_here: true,
            stretch: true,
            titles: true,
            retract: true,
            light: true,
            accent: 4,
            twelve_hour: true,
            seconds: true,
        },
    };
    f.settings.save_profile(None, desk.clone(), true).unwrap();
    f.settings.save_profile(None, talk.clone(), false).unwrap();
    f.settings.move_pin(1, 0);
    let pins = f.settings.pins.clone();

    f.panel.toggle(Page::Quick, 0.5);
    f.frame(vec![shortcut(Key::L, Modifiers::CTRL)]);
    f.frame(vec![key(Key::ArrowDown)]);
    assert!(matches!(f.frame(vec![key(Key::Enter)]), Event::Close));
    assert_eq!(f.settings.active(), Some(&talk));
    assert_eq!(f.settings.appearance(), talk.appearance);
    let displays = &mut f.desktop.displays;
    assert_eq!(layout::selected(displays, &f.settings).unwrap().id, "A");
    displays.push(Display {
        id: "B".into(),
        primary: false,
        dpi: 144,
        ..displays[0].clone()
    });
    let target = layout::selected(displays, &f.settings).unwrap();
    assert_eq!(target.id, "B");
    let shown = model::groups(&f.settings, &f.desktop.windows, &target.id, &f.groups);
    assert_eq!(shown.len(), pins.len());
    assert!(shown.iter().all(|group| group.windows.is_empty()));
    let bar = target.bar(&f.settings, shown.len(), false);
    assert_eq!(bar.w, 87);
    assert_eq!(bar.right(), target.work.right() - 3);
    f.settings.apply_profile("Desk").unwrap();
    assert_eq!(f.settings.appearance(), desk.appearance);
    assert_eq!(f.settings.pins, pins);
}

#[test]
fn compact_profile_editor_saves_only_on_request_and_escape_protects_live_edits() {
    let mut f = Fixture::new();
    let display = &mut f.desktop.displays[0];
    display.dpi = 288;
    display.bounds.w = 860;
    display.bounds.h = 1200;
    display.work = display.bounds;
    f.panel.toggle(Page::Profiles, 0.5);
    f.frame(vec![shortcut(Key::S, Modifiers::CTRL)]);
    f.frame(vec![]);
    f.frame(vec![Input::Text("Desk".into())]);
    assert!(f.settings.profiles.is_empty());
    f.frame(vec![key(Key::Enter)]);
    assert_eq!(f.settings.active_profile.as_deref(), Some("Desk"));

    f.settings.stretch = true;
    let before = f.settings.clone();
    f.frame(vec![]);
    assert!(matches!(f.frame(vec![key(Key::Enter)]), Event::None));
    f.frame(vec![]);
    assert!(matches!(f.frame(vec![key(Key::Escape)]), Event::None));
    assert_eq!(f.settings, before);
    f.frame(vec![shortcut(Key::S, Modifiers::CTRL)]);
    f.frame(vec![]);
    f.frame(vec![Input::Text("Cancelled".into())]);
    assert!(matches!(f.frame(vec![key(Key::Escape)]), Event::None));
    assert_eq!(f.settings, before);
}
