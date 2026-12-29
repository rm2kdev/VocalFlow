pub mod icons;
#[cfg(target_os = "macos")]
mod mac_panel;
mod panel;
mod tray;
use crate::{
    agent::Agent,
    gesture::Key,
    session::{Page, Session},
    speech::{self, Source},
};
use gpui::{prelude::*, *};
use icons::icon;
use std::{cell::RefCell, rc::Rc, time::Duration};
use tray_icon::menu::MenuEvent;
actions!(vocalflow, [Close, Quit, Cut, CopyText, Paste, SelectAll]);

fn install_menus(state: &Shared, cx: &mut App) {
    let shared = state.clone();
    cx.on_action(move |_: &Quit, cx| {
        let mut s = shared.borrow_mut();
        s.cancel();
        s.stop_install();
        drop(s);
        cx.quit();
    });
    let modifier = if cfg!(target_os = "macos") {
        "cmd"
    } else {
        "ctrl"
    };
    cx.bind_keys([
        KeyBinding::new(&format!("{modifier}-q"), Quit, None),
        KeyBinding::new(&format!("{modifier}-w"), Close, None),
        KeyBinding::new(&format!("{modifier}-x"), Cut, None),
        KeyBinding::new(&format!("{modifier}-c"), CopyText, None),
        KeyBinding::new(&format!("{modifier}-v"), Paste, None),
        KeyBinding::new(&format!("{modifier}-a"), SelectAll, None),
    ]);
    #[cfg(target_os = "macos")]
    cx.set_menus(vec![
        gpui::Menu {
            name: "VocalFlow".into(),
            items: vec![
                MenuItem::action("Close", Close),
                MenuItem::action("Quit VocalFlow", Quit),
            ],
        },
        gpui::Menu {
            name: "Edit".into(),
            items: vec![
                MenuItem::action("Cut", Cut),
                MenuItem::action("Copy", CopyText),
                MenuItem::action("Paste", Paste),
                MenuItem::action("Select All", SelectAll),
            ],
        },
    ]);
}

type Shared = Rc<RefCell<Session>>;
const MINT: u32 = 0x66edc7;
const SEA: u32 = 0x057363;
const WHITE: u32 = 0xffffff;
const RED: u32 = 0xff6159;
const OPTION: &str = if cfg!(target_os = "macos") {
    "Option"
} else {
    "Alt"
};
fn cycle_key(s: &Session) -> &'static str {
    match (s.settings.key, cfg!(target_os = "macos")) {
        (Key::Alt, true) => "Left Option",
        (Key::Alt, false) => "Left Alt",
        _ => OPTION,
    }
}
fn row() -> Div {
    div().flex().items_center()
}
fn stack() -> Div {
    div().flex().flex_col().flex_shrink_0()
}
fn font(n: f32) -> Div {
    div().text_size(px(n)).line_height(px((n * 1.22).round()))
}
fn label(text: impl Into<SharedString>) -> Div {
    font(15.)
        .font_weight(FontWeight::SEMIBOLD)
        .child(text.into())
}
fn title(name: &'static str, detail: &'static str) -> Div {
    stack()
        .gap(px(5.))
        .child(font(25.).font_weight(FontWeight::BOLD).child(name))
        .child(font(13.).opacity(0.60).child(detail))
}
fn dot(size: f32, color: u32) -> Div {
    div().size(px(size)).rounded_full().bg(rgb(color))
}
fn line() -> Div {
    div()
        .h(px(1.))
        .w_full()
        .flex_shrink_0()
        .bg(rgba(0x85858538))
}
fn center() -> Div {
    row().justify_center().flex_shrink_0()
}
fn keycap(name: &str, key: &str) -> Div {
    row()
        .h(px(21.))
        .justify_between()
        .child(font(12.).text_color(rgb(0xc6c9cb)).child(name.to_owned()))
        .child(
            center()
                .h(px(21.))
                .px(px(6.))
                .rounded(px(5.))
                .border_1()
                .border_color(rgba(0xffffff30))
                .bg(rgba(0xffffff12))
                .child(
                    font(11.)
                        .font_weight(FontWeight::MEDIUM)
                        .child(key.to_owned()),
                ),
        )
}
#[derive(Clone, Copy, PartialEq)]
enum Edit {
    Search,
    Path,
    Arguments,
}
#[derive(Clone, Copy, PartialEq)]
enum Menu {
    Key,
    Speech,
    #[cfg(target_os = "macos")]
    Permission(&'static str),
    Project(usize),
}
#[derive(Clone, Copy)]
struct Palette {
    bg: u32,
    ink: u32,
    soft: u32,
    accent: u32,
    button: u32,
    outline: u32,
    selected: u32,
}
const LIGHT: Palette = Palette {
    bg: 0xfafafa,
    ink: 0x262626,
    soft: 0x797979,
    accent: 0x046657,
    button: WHITE,
    outline: 0xdcdcdc,
    selected: 0xe7eeec,
};
const DARK: Palette = Palette {
    bg: 0x252525,
    ink: 0xe5e5e5,
    soft: 0xa4a4a4,
    accent: MINT,
    button: 0x565656,
    outline: 0x606060,
    selected: 0x2a3835,
};
struct View {
    shared: Shared,
    focus: FocusHandle,
    panel: bool,
    bar: panel::Bar,
    colors: Palette,
    edit: Option<Edit>,
    menu: Option<Menu>,
    buffer: String,
    select_all: bool,
}
impl View {
    fn new(shared: Shared, focus: FocusHandle, panel: bool) -> Self {
        Self {
            shared,
            focus,
            panel,
            bar: panel::Bar::default(),
            colors: LIGHT,
            edit: None,
            menu: None,
            buffer: String::new(),
            select_all: false,
        }
    }
    fn note(&self, t: impl Into<SharedString>) -> Div {
        font(12.).text_color(rgb(self.colors.soft)).child(t.into())
    }
    fn press(
        &self,
        id: impl Into<ElementId>,
        action: impl Fn(&mut Session) + 'static,
    ) -> Stateful<Div> {
        let shared = self.shared.clone();
        row().id(id).cursor_pointer().on_click(move |_, w, _| {
            action(&mut shared.borrow_mut());
            w.refresh()
        })
    }
    fn button(&self, id: &'static str) -> Stateful<Div> {
        let c = self.colors;
        center()
            .id(id)
            .cursor_pointer()
            .h(px(22.))
            .px(px(8.))
            .border_1()
            .border_color(rgb(c.outline))
            .rounded(px(6.))
            .bg(rgb(c.button))
            .shadow_sm()
            .text_size(px(13.))
            .line_height(px(16.))
            .hover(|e| e.opacity(0.76))
    }
    fn action(&self, name: &'static str, action: impl Fn(&mut Session) + 'static) -> Stateful<Div> {
        let shared = self.shared.clone();
        self.button(name).child(name).on_click(move |_, w, _| {
            action(&mut shared.borrow_mut());
            w.refresh()
        })
    }
    fn menu_button(&self, name: &'static str, menu: Menu, cx: &mut Context<Self>) -> Stateful<Div> {
        self.button(name)
            .child(name)
            .on_click(cx.listener(move |this, _, _, cx| {
                this.menu = Some(menu);
                cx.notify()
            }))
    }
    fn sidebar(&self, s: &Session, cx: &mut Context<Self>) -> Div {
        let mut nav = stack().gap(px(5.));
        for (page, name, symbol) in [
            (Page::Capture, "Capture", "wave"),
            (Page::Projects, "Projects", "folder"),
            (Page::Agent, "Agent", "terminal"),
        ] {
            let selected = s.page == page;
            let color = if selected { MINT } else { 0xd8dcde };
            nav = nav.child(
                row()
                    .id(name)
                    .cursor_pointer()
                    .h(px(38.))
                    .px(px(12.))
                    .gap(px(11.))
                    .rounded(px(9.))
                    .text_color(rgb(color))
                    .when(selected, |e| e.bg(rgba(0x66edc721)))
                    .when(!selected, |e| e.hover(|e| e.bg(rgba(0xffffff0c))))
                    .child(center().w(px(19.)).child(icon(symbol, 18., color)))
                    .child(
                        font(14.)
                            .flex_1()
                            .font_weight(if selected {
                                FontWeight::SEMIBOLD
                            } else {
                                FontWeight::MEDIUM
                            })
                            .child(name),
                    )
                    .when(
                        page == Page::Projects && !s.settings.projects.is_empty(),
                        |e| e.child(font(12.).child(s.settings.projects.len().to_string())),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.edit = None;
                        this.menu = None;
                        let mut s = this.shared.borrow_mut();
                        s.page = page;
                        s.status.clear();
                        cx.notify()
                    })),
            );
        }
        let shortcut = if cfg!(target_os = "linux") && !s.keyboard.available() {
            "Desktop"
        } else {
            s.settings.key.name()
        };
        let shortcuts = stack()
            .mx(px(11.))
            .gap(px(13.))
            .child(font(13.).font_weight(FontWeight::BOLD).child("Shortcuts"))
            .child(keycap("Record", shortcut))
            .when(s.settings.cycle, |e| {
                e.child(keycap(
                    "Projects",
                    if shortcut == "Desktop" {
                        "Desktop"
                    } else {
                        cycle_key(s)
                    },
                ))
            })
            .child(keycap("Cancel", "Esc"))
            .child(div().my(px(3.)).h(px(1.)).bg(rgba(0xffffff35)))
            .child(
                row()
                    .gap(px(6.))
                    .child(dot(6., if s.mic.is_some() { RED } else { MINT }))
                    .child(font(11.).flex_1().child(if s.mic.is_some() {
                        "Recording"
                    } else if s.processing.is_some() {
                        "Processing"
                    } else if cfg!(target_os = "macos") {
                        "Menu bar app"
                    } else {
                        "Tray app"
                    }))
                    .child(font(11.).child(env!("CARGO_PKG_VERSION")))
                    .text_color(rgb(0xbfc4c6)),
            );
        stack()
            .w(px(202.))
            .h_full()
            .px(px(14.))
            .pt(px(50.))
            .pb(px(23.))
            .text_color(rgb(0xe1e3e4))
            .bg(linear_gradient(
                160.,
                linear_color_stop(rgb(0x1a272c), 0.),
                linear_color_stop(rgb(0x0e1419), 1.),
            ))
            .child(
                row()
                    .ml(px(11.))
                    .mb(px(32.))
                    .gap(px(9.))
                    .h(px(26.))
                    .child(
                        row().gap(px(2.5)).children(
                            [9., 19., 13., 26., 15., 20., 8.]
                                .map(|h| div().rounded_full().w(px(2.5)).h(px(h)).bg(rgb(MINT))),
                        ),
                    )
                    .child(
                        font(20.)
                            .font_weight(FontWeight::SEMIBOLD)
                            .child("VocalFlow"),
                    ),
            )
            .child(nav)
            .child(div().flex_1())
            .child(shortcuts)
    }
    fn pref(
        &self,
        symbol: &'static str,
        name: impl Into<SharedString>,
        detail: impl Into<SharedString>,
    ) -> Div {
        row()
            .min_h(px(56.))
            .py(px(11.))
            .gap(px(13.))
            .flex_shrink_0()
            .child(
                center()
                    .w(px(22.))
                    .child(icon(symbol, 20., self.colors.accent)),
            )
            .child(
                stack()
                    .flex_1()
                    .min_w_0()
                    .gap(px(3.))
                    .child(font(13.).font_weight(FontWeight::MEDIUM).child(name.into()))
                    .child(self.note(detail)),
            )
    }
    fn toggle(&self, id: &'static str, on: bool, change: fn(&mut Session)) -> Stateful<Div> {
        self.press(id, move |s| {
            if !s.visible() {
                change(s);
                s.save()
            }
        })
        .w(px(38.))
        .h(px(22.))
        .rounded_full()
        .p(px(1.))
        .bg(rgb(if on { SEA } else { 0xaaaaaa }))
        .when(on, |e| e.justify_end())
        .child(dot(20., WHITE).shadow_sm())
    }
    fn capture(&self, s: &Session, cx: &mut Context<Self>) -> Div {
        let c = self.colors;
        let active = s
            .settings
            .projects
            .iter()
            .find(|p| Some(p.id) == s.settings.active);
        let prompt = active.map_or_else(
            || "Connect a folder in Projects to get started.".into(),
            |p| {
                format!(
                    "Tap once for {}. Keep tapping to return to Dictation.",
                    p.name()
                )
            },
        );
        let activation = self
            .pref(
                "keyboard",
                "Activation key",
                "Hold to talk and release to finish, or tap to start and stop.",
            )
            .child(
                self.button("key")
                    .w(px(136.))
                    .justify_between()
                    .child(s.settings.key.name())
                    .child(icon("select", 13., c.ink))
                    .on_click(cx.listener(|this, _, _, cx| {
                        if !this.shared.borrow().visible() {
                            this.menu = Some(Menu::Key);
                            cx.notify()
                        }
                    })),
            );
        #[cfg(target_os = "linux")]
        let activation = if !s.keyboard.available() {
            self.pref(
                "keyboard",
                "Desktop shortcuts",
                if s.keyboard.portal_status().is_empty() {
                    "Choose shortcuts in your desktop portal."
                } else {
                    s.keyboard.portal_status()
                }
                .to_string(),
            )
            .child(self.action("Enable shortcuts…", |s| s.keyboard.enable_portal()))
        } else {
            activation
        };
        let recording = stack()
            .child(label("Recording"))
            .child(activation)
            .child(line())
            .child(
                self.pref(
                    "folder",
                    format!("Switch projects with {}", cycle_key(s)),
                    prompt,
                )
                .child(self.toggle("cycle", s.settings.cycle, |s| {
                    s.settings.cycle = !s.settings.cycle
                })),
            )
            .child(line())
            .child(
                self.pref(
                    "clean",
                    "Remove filler sounds",
                    "Skip hesitations like “uh”, “um” and “mmm”.",
                )
                .child(self.toggle("clean", s.settings.clean, |s| {
                    s.settings.clean = !s.settings.clean
                })),
            );
        let speech = stack().child(label("Speech")).child(
            self.pref("wave", "On-device model", model_status(s))
                .child(self.menu_button(
                    if s.engine.is_some() || s.progress.is_some() {
                        "Manage…"
                    } else {
                        "Get model…"
                    },
                    Menu::Speech,
                    cx,
                )),
        );
        let mut access = stack().child(
            row()
                .justify_between()
                .mb(px(3.))
                .child(label("Permissions"))
                .child(
                    self.press("refresh", |_s| {
                        #[cfg(target_os = "macos")]
                        _s.keyboard.refresh(_s.settings.key, _s.settings.cycle);
                    })
                    .gap(px(6.))
                    .child(icon("refresh", 14., c.accent))
                    .child(font(12.).child("Refresh"))
                    .text_color(rgb(c.accent)),
                ),
        );
        #[cfg(target_os = "macos")]
        {
            use crate::platform as mac;
            for (name, symbol, detail, on) in [
                (
                    "Microphone",
                    "mic",
                    "Use the default audio input".to_string(),
                    mac::microphone() == 3,
                ),
                (
                    "Accessibility",
                    "cursor",
                    "Device Control and Data Access in macOS".into(),
                    mac::insertion_access(),
                ),
                (
                    "Input Monitoring",
                    "command",
                    if !s.keyboard.available() && mac::input_granted() {
                        "Access granted. Quit and reopen to activate the shortcut.".into()
                    } else {
                        format!("Listen for {} and Esc", s.settings.key.name())
                    },
                    s.keyboard.available(),
                ),
            ] {
                if symbol != "mic" {
                    access = access.child(line())
                }
                let pref = self.pref(symbol, name, detail);
                access = access.child(if on {
                    pref.child(
                        row()
                            .gap(px(8.))
                            .when(symbol == "command", |e| {
                                e.child(self.menu_button("Help…", Menu::Permission(name), cx))
                            })
                            .child(verified("Enabled", c.accent)),
                    )
                } else {
                    pref.child(
                        self.button(name)
                            .child(if symbol == "command" && mac::input_granted() {
                                "Help…"
                            } else {
                                "Allow…"
                            })
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.menu = Some(Menu::Permission(name));
                                if name != "Input Monitoring" || !mac::input_granted() {
                                    request_permission(name);
                                }
                                cx.notify()
                            })),
                    )
                });
            }
            if !s.keyboard.available() {
                access = access.child(
                    self.note("Enable VocalFlow in Input Monitoring, then quit and reopen.")
                        .mt(px(5.)),
                )
            }
        }
        #[cfg(not(target_os = "macos"))]
        {
            access = access
                .child(
                    self.pref("mic", "Microphone", "Use the default audio input")
                        .child(if s.mic.is_some() {
                            self.action("Finish dictation", |s| s.finish())
                        } else {
                            self.action("Start dictation", |s| s.begin(true))
                        }),
                )
                .child(line())
                .child(self.pref(
                    "cursor",
                    "Text insertion",
                    "Copy is available when the original field cannot be verified.",
                ))
                .child(
                    row().justify_end().child(
                        self.button("quit")
                            .child("Quit VocalFlow")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.shared.borrow_mut().cancel();
                                cx.quit();
                            })),
                    ),
                );
        }
        stack()
            .gap(px(24.))
            .child(title(
                "Capture",
                "Every recording starts in Dictation. Choose a project while you speak.",
            ))
            .child(recording)
            .child(speech)
            .child(access)
    }
    fn field(
        &self,
        edit: Edit,
        value: &str,
        hint: &'static str,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let c = self.colors;
        let active = self.edit == Some(edit);
        let value = value.to_owned();
        let show = if active {
            self.buffer.clone()
        } else {
            value.clone()
        };
        let search = edit == Edit::Search;
        row()
            .id(hint)
            .cursor_text()
            .flex_1()
            .min_w_0()
            .px(px(9.))
            .gap(px(7.))
            .h(px(if search { 34. } else { 22. }))
            .rounded(px(if search { 8. } else { 5. }))
            .bg(if search {
                rgba(0x88888818)
            } else {
                rgba((c.button << 8) | 255)
            })
            .border_1()
            .border_color(if active {
                rgba((c.accent << 8) | 255)
            } else if search {
                rgba(0)
            } else {
                rgba(0x99999966)
            })
            .when(search, |e| e.child(icon("search", 15., c.soft)))
            .child(
                font(13.)
                    .truncate()
                    .min_w_0()
                    .flex_1()
                    .when(show.is_empty(), |e| e.text_color(rgb(c.soft)))
                    .when(active && self.select_all, |e| e.bg(rgba(0x46b69d55)))
                    .child(if show.is_empty() && !active {
                        hint.to_owned()
                    } else if active && !self.select_all {
                        let tail = show
                            .chars()
                            .rev()
                            .take(if search { 55 } else { 42 })
                            .collect::<Vec<_>>()
                            .into_iter()
                            .rev()
                            .collect::<String>();
                        format!("{tail}│")
                    } else {
                        show.clone()
                    }),
            )
            .when(search && !show.is_empty(), |e| {
                e.child(
                    center()
                        .id("clear")
                        .size(px(14.))
                        .rounded_full()
                        .bg(rgb(c.soft))
                        .child(icon("close", 10., c.bg))
                        .cursor_pointer()
                        .on_click(cx.listener(|this, _, _, cx| {
                            cx.stop_propagation();
                            this.buffer.clear();
                            this.shared.borrow_mut().search.clear();
                            cx.notify()
                        })),
                )
            })
            .when(active, |e| {
                e.on_mouse_down_out(cx.listener(|this, _, _, cx| {
                    this.commit_edit();
                    cx.notify()
                }))
            })
            .on_click(cx.listener(move |this, _, w, cx| {
                if this.edit == Some(edit) {
                    return;
                }
                this.edit = Some(edit);
                this.buffer = value.clone();
                this.select_all = !search;
                w.focus(&this.focus);
                cx.notify()
            }))
    }
    fn projects(&self, s: &Session, cx: &mut Context<Self>) -> Div {
        let c = self.colors;
        let mut view = stack().gap(px(24.)).child(
            row()
                .justify_between()
                .child(title("Projects", "Each folder keeps its own Idea.md."))
                .child(self.action("＋  Connect folder…", |s| {
                    if s.visible() {
                        return;
                    }
                    if let Some(p) = rfd::FileDialog::new().pick_folder() {
                        match s.settings.connect(&p) {
                            Ok(()) => {
                                s.search.clear();
                                s.status.clear();
                                s.save()
                            }
                            Err(e) => s.status = e.to_string(),
                        }
                    }
                })),
        );
        if s.settings.projects.is_empty() {
            return view.child(
                stack()
                    .h(px(260.))
                    .justify_center()
                    .items_center()
                    .gap(px(9.))
                    .child(icon("folder", 50., c.soft))
                    .child(
                        font(19.)
                            .font_weight(FontWeight::BOLD)
                            .child("Connect your first folder"),
                    )
                    .child(self.note("Choose a folder to keep your project decisions together.")),
            );
        }
        let mut list = stack().gap(px(10.)).child(row().child(self.field(
            Edit::Search,
            &s.search,
            "Search projects",
            cx,
        )));
        let mut matches = 0;
        for (i, p) in s.settings.projects.iter().enumerate() {
            if !p
                .path()
                .to_string_lossy()
                .to_lowercase()
                .contains(&s.search.to_lowercase())
            {
                continue;
            }
            matches += 1;
            let id = p.id;
            let active = Some(id) == s.settings.active;
            let duplicate = s
                .settings
                .projects
                .iter()
                .any(|other| other.id != p.id && other.name() == p.name());
            let dir = p.path();
            let parent = dir.parent().unwrap_or(&dir);
            let location = if duplicate {
                parent.display().to_string()
            } else {
                parent
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned()
            };
            list = list.child(
                row()
                    .id(i)
                    .h(px(61.))
                    .px(px(13.))
                    .gap(px(8.))
                    .rounded(px(10.))
                    .when(active, |e| e.bg(rgb(c.selected)))
                    .when(!active, |e| e.hover(|e| e.bg(rgba(0x88888811))))
                    .child(
                        self.press("project", move |s| {
                            if !s.visible() {
                                s.settings.active = Some(id);
                                s.save()
                            }
                        })
                        .flex_1()
                        .min_w_0()
                        .h_full()
                        .gap(px(13.))
                        .child(icon(
                            if active { "selected" } else { "folder" },
                            23.,
                            c.accent,
                        ))
                        .child(
                            stack()
                                .flex_1()
                                .min_w_0()
                                .gap(px(4.))
                                .child(
                                    font(13.)
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .truncate()
                                        .child(p.name()),
                                )
                                .child(self.note(location).truncate()),
                        )
                        .when(active, |e| {
                            e.child(
                                row()
                                    .gap(px(8.))
                                    .child(icon("check", 13., c.accent))
                                    .child(font(12.).text_color(rgb(c.accent)).child("Selected")),
                            )
                        }),
                    )
                    .child(
                        center()
                            .size(px(24.))
                            .id("more")
                            .cursor_pointer()
                            .rounded_md()
                            .hover(|e| e.bg(rgba(0x88888833)))
                            .text_color(rgb(c.accent))
                            .child("•••")
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.menu = Some(Menu::Project(i));
                                cx.notify()
                            })),
                    ),
            );
        }
        if matches == 0 {
            list = list.child(self.note("No matching projects").py(px(18.)))
        }
        view = view.child(list);
        if let Some(p) = s
            .settings
            .projects
            .iter()
            .find(|p| Some(p.id) == s.settings.active)
        {
            let project = p.clone();
            view=view.child(stack().gap(px(6.)).child(label("Project context"))
                .child(self.pref("file","Idea.md",format!("Open the current vision for {}.",p.name())).child(self.action("Open",move|s|{
                    if let Err(e)=project.check().and_then(|_|Ok(open::that(project.idea())?)){s.status=e.to_string()}
                }))).child(line())
                .child(self.note(format!("When you finish, {} receives this file and the whole recording as text. Only the project selected at the end is updated.",s.settings.agent.name())).mt(px(8.))));
        }
        view
    }
    fn agent(&self, s: &Session, cx: &mut Context<Self>) -> Div {
        let c = self.colors;
        let agent = s.settings.agent;
        let path = &s.settings.paths[agent as usize];
        let picker = row()
            .h(px(30.))
            .w_full()
            .rounded(px(7.))
            .border_1()
            .border_color(rgb(c.outline))
            .bg(rgb(c.button))
            .shadow_sm()
            .overflow_hidden()
            .children(Agent::ALL.into_iter().map(|a| {
                center()
                    .id(a.name())
                    .cursor_pointer()
                    .flex_1()
                    .h_full()
                    .when(a == agent, |e| e.bg(rgba(0x88888840)))
                    .when(a != agent, |e| e.hover(|e| e.bg(rgba(0x8888881c))))
                    .when(a != Agent::Codex, |e| {
                        e.border_l_1().border_color(rgb(c.outline))
                    })
                    .child(a.name())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let mut s = this.shared.borrow_mut();
                        if !s.visible() {
                            s.settings.agent = a;
                            s.status.clear();
                            s.save();
                            this.edit = None;
                            cx.notify()
                        }
                    }))
            }));
        let mut tool = stack()
            .gap(px(12.))
            .child(label("Command-line tool"))
            .child(
                row()
                    .gap(px(8.))
                    .child(self.field(
                        Edit::Path,
                        &path.display().to_string(),
                        "Absolute path to a trusted CLI",
                        cx,
                    ))
                    .when(agent != Agent::Custom, |e| {
                        e.child(self.action("Detect", move |s| {
                            if let Some(path) = agent.detect() {
                                s.settings.paths[agent as usize] = path;
                                s.status.clear();
                                s.save()
                            } else {
                                s.status = "Could not locate the CLI. Choose Browse…".into()
                            }
                        }))
                    })
                    .child(self.action("Browse…", move |s| {
                        if let Some(p) = rfd::FileDialog::new().pick_file() {
                            s.settings.paths[agent as usize] = p;
                            s.status.clear();
                            s.save()
                        }
                    })),
            );
        if agent == Agent::Custom {
            tool=tool.child(row().child(self.field(Edit::Arguments,&s.args,"Arguments as a JSON array of strings",cx)))
                .child(self.note("Use [] for no arguments. The tool receives input on stdin and must print JSON with prompt, idea and questions. Configure it to disable tools and history."))
        } else if path.is_file() {
            tool = tool.child(verified(
                "Executable found. Sign in with this tool before use.",
                c.accent,
            ))
        } else {
            tool = tool.child(
                row()
                    .gap(px(6.))
                    .child(icon("warning", 14., c.ink))
                    .child("Executable unavailable. Check the path."),
            )
        }
        stack().gap(px(24.)).child(title("Agent","Choose how VocalFlow turns your project dictation into a prompt."))
            .child(stack().gap(px(12.)).child(label("Project refinement")).child(picker))
            .child(tool)
            .child(stack().child(label("What the agent receives"))
                .child(self.pref("quote","Current dictation","Your final transcript and VocalFlow’s editing instructions.")).child(line())
                .child(self.pref("file","Selected project’s Idea.md","The full vision, including earlier decisions and open questions.")).child(line())
                .child(self.pref("lock",if cfg!(target_os="macos"){"Kept on this Mac"}else{"Kept on this device"},"Audio and plain dictation stay local. Other project files are excluded."))
                .child(self.note("Use a trusted agent. Its provider, plugins and logs may retain data. Check your privacy settings before sharing sensitive information.").mt(px(12.))))
    }
    fn commit_edit(&mut self) {
        let mut s = self.shared.borrow_mut();
        match self.edit.take() {
            Some(Edit::Arguments) => match serde_json::from_str::<Vec<String>>(&self.buffer) {
                Ok(args) => {
                    s.args = self.buffer.clone();
                    s.settings.args = args;
                    s.status.clear();
                    s.save()
                }
                Err(_) => {
                    s.status = "Use a JSON array of strings for arguments.".into();
                    s.args = self.buffer.clone()
                }
            },
            Some(Edit::Path) => {
                let i = s.settings.agent as usize;
                s.settings.paths[i] = self.buffer.trim().into();
                s.status.clear();
                s.save()
            }
            _ => {}
        }
    }
    fn keyboard(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let k = &event.keystroke;
        if k.modifiers.platform || k.modifiers.control {
            return;
        }
        if k.key == "escape" {
            if self.menu.take().is_none() && self.edit.take().is_none() {
                self.shared.borrow_mut().cancel()
            }
            self.shared.borrow_mut().confirm = false;
            cx.notify();
            return;
        }
        if self.edit.is_none() {
            return;
        }
        if k.key == "enter" {
            self.commit_edit();
            cx.notify();
            return;
        }
        let input = match k.key.as_str() {
            "backspace" | "delete" => String::new(),
            "space" => " ".into(),
            _ => {
                if let Some(c) = &k.key_char {
                    c.clone()
                } else if k.key.chars().count() == 1 {
                    k.key.clone()
                } else {
                    return;
                }
            }
        };
        self.insert_text(&input, cx);
    }
    fn insert_text(&mut self, input: &str, cx: &mut Context<Self>) {
        if self.select_all {
            self.buffer.clear();
            self.select_all = false
        }
        if input.is_empty() {
            self.buffer.pop();
        } else {
            self.buffer.push_str(input)
        }
        if self.edit == Some(Edit::Search) {
            self.shared.borrow_mut().search = self.buffer.clone()
        }
        cx.notify()
    }
    fn popover(&self, menu: Menu, s: &Session, cx: &mut Context<Self>) -> Stateful<Div> {
        let c = self.colors;
        let dismiss = |this: &mut Self, _: &ClickEvent, _: &mut Window, cx: &mut Context<Self>| {
            this.menu = None;
            this.shared.borrow_mut().confirm = false;
            cx.notify()
        };
        let mut back = center()
            .absolute()
            .inset_0()
            .id("modal")
            .occlude()
            .on_click(cx.listener(dismiss));
        let mut box_view = stack()
            .id("dialog")
            .occlude()
            .on_click(|_, _, cx| cx.stop_propagation())
            .w(px(520.))
            .p(px(24.))
            .gap(px(14.))
            .bg(rgb(c.bg))
            .border_1()
            .border_color(rgb(c.outline))
            .rounded(px(13.))
            .shadow_lg();
        let done = self
            .button("Done")
            .child("Done")
            .on_click(cx.listener(dismiss));
        match menu {
            Menu::Key => {
                return back.child(
                    stack()
                        .absolute()
                        .right(px(31.))
                        .top(px(138.))
                        .w(px(165.))
                        .p(px(5.))
                        .bg(rgb(c.bg))
                        .border_1()
                        .border_color(rgb(c.outline))
                        .rounded_md()
                        .shadow_lg()
                        .children(Key::ALL.into_iter().map(|key| {
                            row()
                                .id(key.name())
                                .cursor_pointer()
                                .h(px(26.))
                                .px(px(7.))
                                .gap(px(6.))
                                .rounded_md()
                                .hover(|e| e.bg(rgb(SEA)).text_color(rgb(WHITE)))
                                .child(
                                    center()
                                        .w(px(14.))
                                        .when(key == s.settings.key, |e| e.child("✓")),
                                )
                                .child(key.name())
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    let mut s = this.shared.borrow_mut();
                                    s.settings.key = key;
                                    s.gesture.reset();
                                    s.save();
                                    this.menu = None;
                                    cx.stop_propagation();
                                    cx.notify()
                                }))
                        })),
                );
            }
            Menu::Speech => {
                box_view = box_view.child(
                    row()
                        .gap(px(14.))
                        .child(
                            center()
                                .size(px(48.))
                                .bg(rgb(0x1a272c))
                                .rounded(px(12.))
                                .child(icon("wave", 30., MINT)),
                        )
                        .child(
                            stack()
                                .gap(px(3.))
                                .child(
                                    font(19.)
                                        .font_weight(FontWeight::BOLD)
                                        .child("Fluid Speech Pro"),
                                )
                                .child(self.note(format!(
                                    "Local transcription  ·  {}  ·  {}",
                                    speech::FORMAT,
                                    speech::SIZE
                                ))),
                        ),
                );
                let mut info = stack()
                    .p(px(14.))
                    .rounded(px(12.))
                    .bg(rgb(c.selected))
                    .gap(px(9.));
                if let Some(n) = s.progress {
                    info = info.child(label(model_status(s))).child(
                        div()
                            .h(px(5.))
                            .bg(rgb(c.outline))
                            .child(div().h_full().w(relative(n as f32 / 100.)).bg(rgb(SEA))),
                    );
                } else if s.confirm {
                    info=info.child(label("Download Fluid Speech Pro?")).child(self.note(format!("VocalFlow will install a verified {} copy in its own data folder. Shared copies stay untouched.",speech::SIZE)));
                } else if let Some(engine) = &s.engine {
                    let folder = engine.folder.clone();
                    info = info
                        .child(verified(model_status(s), c.accent))
                        .child(self.note(
                            "This verified copy works offline for live text and final dictation.",
                        ))
                        .child(row().child(self.action(
                            if cfg!(target_os = "macos") {
                                "Show in Finder"
                            } else {
                                "Show folder"
                            },
                            move |_| {
                                let _ = open::that(&folder);
                            },
                        )));
                } else {
                    info = info
                        .child(label("No model installed"))
                        .child(self.note("Download once to enable dictation and live text."))
                }
                let mut controls = row().gap(px(8.));
                if s.progress.is_some() {
                    controls = controls.child(self.action("Cancel", |s| s.stop_install()))
                } else if s.confirm {
                    controls = controls.child(self.action("Cancel", |s| s.confirm = false))
                } else {
                    controls = controls
                        .child(self.action("Check again", |s| s.load(Source::Existing)))
                        .child(self.action("Import…", |s| {
                            if let Some(path) = rfd::FileDialog::new().pick_folder() {
                                s.load(Source::File(path))
                            }
                        }));
                }
                controls = controls.child(div().flex_1()).child(done);
                if s.progress.is_none()
                    && s.engine.as_ref().is_none_or(|e| e.folder != speech::path())
                {
                    let text = if s.confirm {
                        format!("Download {}", speech::SIZE)
                    } else if s.engine.is_some() {
                        "Download separate copy…".into()
                    } else {
                        "Download…".into()
                    };
                    controls = controls.child(
                        self.button("download")
                            .bg(rgb(SEA))
                            .text_color(rgb(WHITE))
                            .child(text)
                            .on_click(cx.listener(|this, _, _, cx| {
                                let mut s = this.shared.borrow_mut();
                                if s.confirm {
                                    s.load(Source::Download)
                                } else {
                                    s.confirm = true
                                }
                                cx.notify()
                            })),
                    );
                }
                box_view=box_view.child(info).when(!s.status.is_empty(),|e|e.child(self.note(s.status.clone()).text_color(rgb(0xc45721))))
                    .child(self.note(format!("The download comes from {}. VocalFlow verifies the model files before use.",speech::HOST)))
                    .child(row().gap(px(10.)).text_color(rgb(c.accent)).child(self.press("details",|_|{let _=open::that("https://fluidvoice.com/fluid/blog/fluidspeech-pro");}).child("Model details"))
                        .child("·").child(self.press("license",|_|{let _=open::that("https://creativecommons.org/licenses/by/4.0/");}).child("CC BY 4.0")))
                    .child(self.note("Fluid Speech Pro by FluidVoice Labs, based on NVIDIA Parakeet TDT 0.6B v3 and Moondream Parakeet Ultra. Weights used unchanged.").text_size(px(11.)))
                    .child(line()).child(controls);
            }
            Menu::Project(i) => {
                if let Some(p) = s.settings.projects.get(i) {
                    let id = p.id;
                    let folder = p.path();
                    box_view = box_view
                        .child(label(p.name()))
                        .child(self.note(folder.display().to_string()))
                        .child(
                            row()
                                .gap(px(8.))
                                .child(self.action(
                                    if cfg!(target_os = "macos") {
                                        "Show in Finder"
                                    } else {
                                        "Show folder"
                                    },
                                    move |_| {
                                        let _ = open::that(&folder);
                                    },
                                ))
                                .child(div().flex_1())
                                .child(done)
                                .child(
                                    self.button("disconnect")
                                        .text_color(rgb(0xd45044))
                                        .child("Disconnect")
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            let mut s = this.shared.borrow_mut();
                                            if !s.visible() {
                                                s.settings.disconnect(id);
                                                s.save()
                                            }
                                            this.menu = None;
                                            cx.notify()
                                        })),
                                ),
                        );
                }
            }
            #[cfg(target_os = "macos")]
            Menu::Permission(name) => {
                use crate::platform as mac;
                let (pane, ready, reason) = match name {
                    "Microphone" => (
                        "Microphone",
                        mac::microphone() == 3,
                        "VocalFlow uses the default microphone when you start a recording.",
                    ),
                    "Accessibility" => (
                        "Accessibility",
                        mac::insertion_access(),
                        "This enables insertion into the original field. On macOS 27, look under Device Control and Data Access.",
                    ),
                    _ => (
                        "ListenEvent",
                        s.keyboard.available(),
                        "The shortcut needs modifier changes, key presses and releases. A green check means the keyboard listener is active.",
                    ),
                };
                let exe = std::env::current_exe().unwrap_or_default();
                let bundle = exe
                    .ancestors()
                    .find(|p| p.extension().is_some_and(|ext| ext == "app"))
                    .unwrap_or(&exe)
                    .to_owned();
                let path = bundle.display().to_string();
                let can_restart = !s.busy() && s.recovery.is_none() && s.progress.is_none();
                let status = if ready {
                    verified("Enabled", c.accent)
                } else if pane == "ListenEvent" && mac::input_granted() {
                    self.note("Granted · Restart needed")
                } else {
                    self.note("Waiting for access")
                };
                box_view=box_view
                    .child(row().justify_between().child(label(name)).child(status))
                    .child(font(13.).child(reason))
                    .child(font(13.).child(format!("Open Privacy & Security → {name} and enable VocalFlow. Quit and reopen the app after changing access.")))
                    .when(pane!="Microphone",|e|e.child(self.note("If the switch is already on after a restart, remove only the stale VocalFlow entry with −. Use + to add the app below and enable it again.")))
                    .child(stack().gap(px(8.)).rounded(px(9.)).p(px(12.)).bg(rgba(0x66edc714))
                        .child(font(12.).child(path.clone()))
                        .child(row().gap(px(8.))
                            .child(self.action("Show in Finder",move|_|{let _=std::process::Command::new("/usr/bin/open").arg("-R").arg(&bundle).spawn();}))
                            .child(self.button("copy-path").child("Copy app path").on_click(move|_,_,cx|cx.write_to_clipboard(ClipboardItem::new_string(path.clone()))))))
                    .child(line())
                    .child(row().gap(px(8.))
                        .child(self.action("System Settings…",move|_|mac::privacy(pane)))
                        .when(!ready,|e|e.child(self.action("Request again",move|_|request_permission(name))))
                        .child(div().flex_1()).child(done)
                        .when(can_restart,|e|e.child(self.button("restart").child("Quit & Reopen").on_click(|_,_,cx|cx.restart()))));
            }
        }
        back = back.bg(rgba(0x00000055));
        back.child(box_view)
    }
    fn dashboard(&self, s: &Session, cx: &mut Context<Self>) -> Div {
        let c = self.colors;
        let page = match s.page {
            Page::Capture => self.capture(s, cx),
            Page::Projects => self.projects(s, cx),
            Page::Agent => self.agent(s, cx),
        };
        let content = stack()
            .id(("content", s.page as usize))
            .overflow_y_scroll()
            .min_w_0()
            .w(px(0.))
            .flex_1()
            .h_full()
            .items_center()
            .child(
                stack()
                    .w_full()
                    .max_w(px(820.))
                    .px(px(32.))
                    .pt(px(38.))
                    .pb(px(28.))
                    .gap(px(12.))
                    .when(!s.status.is_empty(), |e| {
                        e.child(
                            row()
                                .gap(px(10.))
                                .child(icon("warning", 16., 0xf09c37))
                                .child(self.note(s.status.clone()).flex_1())
                                .child(self.action("Dismiss", |s| s.status.clear())),
                        )
                    })
                    .child(page),
            );
        row()
            .relative()
            .size_full()
            .bg(rgb(c.bg))
            .text_color(rgb(c.ink))
            .text_size(px(13.))
            .line_height(px(16.))
            .track_focus(&self.focus)
            .on_action(cx.listener(|this, _: &Close, w, _| {
                this.commit_edit();
                #[cfg(target_os = "macos")]
                w.remove_window();
                #[cfg(not(target_os = "macos"))]
                w.minimize_window();
            }))
            .when(self.edit.is_some(), |e| {
                e.on_action(cx.listener(|this, _: &SelectAll, _, cx| {
                    this.select_all = true;
                    cx.notify()
                }))
                .on_action(cx.listener(|this, _: &CopyText, _, cx| {
                    cx.write_to_clipboard(ClipboardItem::new_string(this.buffer.clone()));
                }))
                .on_action(cx.listener(|this, _: &Cut, _, cx| {
                    if this.select_all {
                        cx.write_to_clipboard(ClipboardItem::new_string(this.buffer.clone()));
                        this.insert_text("", cx);
                    }
                }))
                .on_action(cx.listener(|this, _: &Paste, _, cx| {
                    if let Some(text) = cx.read_from_clipboard().and_then(|c| c.text())
                        && !text.trim().is_empty()
                    {
                        this.insert_text(text.trim(), cx);
                    }
                }))
            })
            .on_key_down(cx.listener(Self::keyboard))
            .child(self.sidebar(s, cx))
            .child(content)
            .when_some(self.menu, |e, m| e.child(self.popover(m, s, cx)))
    }
}
#[cfg(target_os = "macos")]
fn request_permission(name: &str) {
    use crate::platform as mac;
    match name {
        "Microphone" => mac::request_mic(),
        "Input Monitoring" => mac::request_input(),
        _ => mac::request_accessibility(),
    }
}
fn verified(text: impl Into<SharedString>, color: u32) -> Div {
    row()
        .gap(px(7.))
        .child(
            center()
                .rounded_full()
                .size(px(12.))
                .bg(rgb(color))
                .child(icon(
                    "check",
                    9.,
                    if color == MINT { 0x182523 } else { WHITE },
                )),
        )
        .child(font(12.).text_color(rgb(color)).child(text.into()))
}
fn model_status(s: &Session) -> String {
    if let Some(n) = s.progress {
        return match n {
            0 => "Checking local model…".into(),
            100 => "Verifying Fluid Speech Pro…".into(),
            _ => format!("Downloading Fluid Speech Pro · {n}%"),
        };
    }
    s.engine.as_ref().map_or_else(
        || "No model installed".into(),
        |engine| format!("Verified · Fluid Speech Pro · {}", engine.origin),
    )
}
impl Render for View {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.colors = if matches!(
            window.appearance(),
            WindowAppearance::Dark | WindowAppearance::VibrantDark
        ) {
            DARK
        } else {
            LIGHT
        };
        let Ok(s) = self.shared.try_borrow() else {
            return div().size_full().bg(rgb(self.colors.bg));
        };
        if self.panel {
            self.bar.update(&s);
            self.panel(&s)
        } else {
            self.dashboard(&s, cx)
        }
    }
}
fn dashboard(state: &Shared, cx: &mut App) -> WindowHandle<View> {
    #[cfg(target_os = "macos")]
    let display_id = mac_panel::Screen::under_pointer(cx).map(|s| s.id);
    #[cfg(not(target_os = "macos"))]
    let display_id = None;
    let bounds = Bounds::centered(display_id, size(px(824.), px(668.)), cx);
    cx.open_window(
        WindowOptions {
            app_id: Some("dev.rm2k.VocalFlowRust".into()),
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            display_id,
            window_min_size: Some(size(px(770.), px(570.))),
            titlebar: Some(TitlebarOptions {
                title: (!cfg!(target_os = "macos")).then(|| "VocalFlow".into()),
                appears_transparent: cfg!(target_os = "macos"),
                ..Default::default()
            }),
            ..Default::default()
        },
        |window, cx| {
            #[cfg(not(target_os = "macos"))]
            window.on_window_should_close(cx, |w, _| {
                w.minimize_window();
                false
            });
            let focus = cx.focus_handle();
            window.focus(&focus);
            cx.new(|_| View::new(state.clone(), focus, false))
        },
    )
    .expect("Open VocalFlow")
}
fn overlay(state: &Shared, height: u32, cx: &mut App) -> anyhow::Result<WindowHandle<View>> {
    let width = if state.borrow().recovery.is_some() {
        356.
    } else {
        288.
    };
    let dimensions = size(px(width), px(height as f32));
    #[cfg(target_os = "macos")]
    let (display_id, bounds) = if let Some(screen) = mac_panel::Screen::under_pointer(cx) {
        (Some(screen.id), screen.bounds(width as f64, height as f64))
    } else {
        (None, Bounds::centered(None, dimensions, cx))
    };
    #[cfg(not(target_os = "macos"))]
    let (display_id, bounds) = {
        let mut bounds = Bounds::centered(None, dimensions, cx);
        if let Some(display) = cx.primary_display() {
            bounds.origin.y = display.bounds().bottom() - dimensions.height - px(95.);
        }
        (None, bounds)
    };
    cx.open_window(
        WindowOptions {
            kind: WindowKind::PopUp,
            display_id,
            is_movable: false,
            window_background: WindowBackgroundAppearance::Transparent,
            app_id: Some("dev.rm2k.VocalFlowRust".into()),
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            focus: false,
            show: !cfg!(any(windows, target_os = "macos")),
            titlebar: None,
            is_resizable: false,
            is_minimizable: false,
            ..Default::default()
        },
        |window, cx| {
            let shared = state.clone();
            window.on_window_should_close(cx, move |_, _| {
                shared.borrow_mut().cancel();
                true
            });
            #[cfg(windows)]
            crate::platform::show_overlay(window);
            #[cfg(target_os = "macos")]
            mac_panel::configure(window, width as f64, height as f64, true, cx);
            cx.new(|cx| View::new(state.clone(), cx.focus_handle(), true))
        },
    )
}
struct Reopen(Shared);
impl Global for Reopen {}
pub fn reopen(cx: &mut App) {
    if let Some(state) = cx.try_global::<Reopen>() {
        state.0.borrow_mut().show_settings = true;
    }
}

pub fn run(cx: &mut App) {
    let state = Rc::new(RefCell::new(Session::new()));
    cx.set_global(Reopen(state.clone()));
    install_menus(&state, cx);
    let mut main = dashboard(&state, cx);
    cx.activate(true);
    let mut tray = tray::Tray::new(&state.borrow()).map_err(|e| format!("Tray unavailable. {e}"));
    if let Err(error) = &tray {
        state.borrow_mut().status = error.clone();
    }
    let mut panel: Option<WindowHandle<View>> = None;
    let mut height = 0;
    let mut ticks = 0u32;
    cx.spawn(async move |cx| {
        loop {
            Timer::after(Duration::from_millis(16)).await;
            if cx
                .update(|cx| {
                    let Ok(mut s) = state.try_borrow_mut() else {
                        return;
                    };
                    let visible = s.visible();
                    let mut page = None;
                    let mut recheck = false;
                    while let Ok(event) = MenuEvent::receiver().try_recv() {
                        let id = event.id.as_ref();
                        if id == "quit" {
                            s.cancel();
                            s.stop_install();
                            cx.quit();
                            return;
                        }
                        recheck |= id.starts_with("project:");
                        page = tray::command(&mut s, id).or(page);
                    }
                    s.tick();
                    if std::mem::take(&mut s.show_settings) {
                        page = Some(Page::Capture);
                    }
                    if let Some(page) = page {
                        if !s.busy() && s.recovery.is_none() && s.visible() {
                            s.cancel();
                        }
                        s.page = page;
                        s.confirm = false;
                    }
                    if let Ok(t) = &mut tray
                        && let Err(e) = t.sync(&s, recheck)
                    {
                        s.status = format!("Tray update failed. {e}");
                    }
                    let h = panel::height(&s);
                    let recording = s.mic.is_some();
                    let refresh = recheck
                        || visible != s.visible()
                        || ticks.is_multiple_of(if s.progress.is_some() { 6 } else { 45 });
                    ticks = ticks.wrapping_add(1);
                    drop(s);
                    if page.is_some() {
                        if main
                            .update(cx, |view, w, cx| {
                                view.commit_edit();
                                view.menu = None;
                                w.activate_window();
                                cx.notify();
                            })
                            .is_err()
                        {
                            main = dashboard(&state, cx)
                        }
                        cx.activate(true);
                    }
                    if refresh {
                        let _ = main.update(cx, |_, _, cx| cx.notify());
                    }
                    #[cfg(target_os = "macos")]
                    if h != height
                        && h != 0
                        && let Some(current) = panel
                    {
                        let width = if state.borrow().recovery.is_some() {
                            356.
                        } else {
                            288.
                        };
                        if current
                            .update(cx, |_, w, cx| {
                                mac_panel::configure(w, width, h as f64, false, cx);
                                cx.notify();
                            })
                            .is_ok()
                        {
                            height = h;
                        }
                    }
                    if h != height {
                        if let Some(old) = panel.take() {
                            let _ = old.update(cx, |_, w, _| w.remove_window());
                        }
                        height = h;
                        if h != 0 {
                            match overlay(&state, h, cx) {
                                Ok(window) => panel = Some(window),
                                Err(e) => {
                                    let mut s = state.borrow_mut();
                                    s.cancel();
                                    s.status = format!("Cannot open recording window. {e}");
                                }
                            }
                        }
                    }
                    if let Some(p) = panel
                        && (recording || ticks.is_multiple_of(3))
                    {
                        let _ = p.update(cx, |_, _, cx| cx.notify());
                    }
                })
                .is_err()
            {
                break;
            }
        }
    })
    .detach();
}
