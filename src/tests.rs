//! Exercise egui's in-memory input/output only. No native viewport is created
//! and no resulting action is dispatched to the operating system.
use super::*;
use model::{Intent, fixtures::*};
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
        let size = if self.panel.open {
            vec2(462., 550.)
        } else {
            vec2(bar.w as f32, bar.h as f32)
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
    Input::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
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
