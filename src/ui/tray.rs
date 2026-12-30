use super::cycle_key;
use crate::{
    project::Project,
    session::{Page, Session},
};
use anyhow::Result;
use tray_icon::{
    TrayIcon, TrayIconBuilder,
    menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem, Submenu},
};
use uuid::Uuid;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Phase {
    Idle,
    Recording,
    Processing,
    Recovery,
    HiddenRecovery,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Status {
    key: &'static str,
    cycle: Option<&'static str>,
    active: Option<Uuid>,
    route: Option<Uuid>,
    phase: Phase,
}

impl Status {
    fn read(s: &Session) -> Self {
        let phase = if s.mic.is_some() {
            Phase::Recording
        } else if s.processing.is_some() {
            Phase::Processing
        } else if s.recovery_hidden() {
            Phase::HiddenRecovery
        } else if s.recovery.is_some() {
            Phase::Recovery
        } else {
            Phase::Idle
        };
        Self {
            key: s.settings.key.name(),
            cycle: s.settings.cycle.then(|| cycle_key(s)),
            active: s.settings.active,
            route: s
                .selected
                .checked_sub(1)
                .and_then(|i| s.order.get(i))
                .map(|p| p.id),
            phase,
        }
    }
    fn switcher(&self, projects: &[Project]) -> Option<String> {
        let key = self.cycle?;
        let project = projects.iter().find(|p| Some(p.id) == self.active)?;
        Some(format!("{key} opens · {}", project.name()))
    }
    fn busy(&self) -> bool {
        matches!(self.phase, Phase::Recording | Phase::Processing)
    }
    fn controls(&self) -> &'static [(&'static str, &'static str)] {
        match self.phase {
            Phase::Idle => &[("start", "Start dictation")],
            Phase::Recording => &[("finish", "Finish recording"), ("cancel", "Cancel")],
            Phase::Processing => &[("cancel", "Cancel")],
            Phase::Recovery => &[("discard", "Discard")],
            Phase::HiddenRecovery => &[
                ("start", "Start dictation"),
                ("review", "Review last result"),
                ("discard", "Discard"),
            ],
        }
    }
    fn menu(&self, projects: &[Project]) -> Result<Menu> {
        let menu = Menu::new();
        menu.append(&MenuItem::new(
            format!("VocalFlow  ·  {}", self.key),
            false,
            None,
        ))?;
        for &(id, title) in self.controls() {
            menu.append(&MenuItem::with_id(id, title, true, None))?;
        }
        menu.append(&PredefinedMenuItem::separator())?;
        if let Some(label) = self.switcher(projects) {
            let picker = Submenu::new(label.replace('&', "&&"), !self.busy());
            for project in projects {
                // Unlike submenu titles, muda's macOS check items use literal text.
                let title = project.title(projects);
                #[cfg(not(target_os = "macos"))]
                let title = title.replace('&', "&&");
                picker.append(&CheckMenuItem::with_id(
                    format!("project:{}", project.id),
                    title,
                    !self.busy(),
                    Some(project.id) == self.active,
                    None,
                ))?;
            }
            menu.append(&picker)?;
        }
        menu.append(&MenuItem::with_id("projects", "Projects…", true, None))?;
        menu.append(&MenuItem::with_id("open", "Settings…", true, None))?;
        menu.append(&PredefinedMenuItem::separator())?;
        menu.append(&MenuItem::with_id("quit", "Quit VocalFlow", true, None))?;
        Ok(menu)
    }

    fn attach(&self, tray: &TrayIcon, projects: &[Project]) -> Result<()> {
        tray.set_menu(Some(Box::new(self.menu(projects)?)));
        let route = projects.iter().find(|p| Some(p.id) == self.route);
        let mode = route
            .map(Project::name)
            .unwrap_or_else(|| "Dictation".into());
        tray.set_tooltip(Some(format!("VocalFlow · {mode} · {}", self.key)))?;
        #[cfg(target_os = "macos")]
        self.style_mac(tray, projects);
        #[cfg(not(target_os = "macos"))]
        tray.set_icon(Some(self.icon()?))?;
        Ok(())
    }

    #[cfg(target_os = "macos")]
    fn style_mac(&self, tray: &TrayIcon, projects: &[Project]) {
        use objc2::MainThreadMarker;
        use objc2_app_kit::{NSColor, NSImage, NSSquareStatusItemLength};
        use objc2_foundation::NSString;
        let Some(item) = tray.ns_status_item() else {
            return;
        };
        let mtm = MainThreadMarker::new().expect("The status menu belongs to the main thread");
        item.setLength(NSSquareStatusItemLength);
        let recording = self.phase == Phase::Recording;
        let symbol = if recording {
            "record.circle.fill"
        } else if self.route.is_some() {
            "folder.fill"
        } else {
            "waveform"
        };
        if let Some(button) = item.button(mtm) {
            let image = NSImage::imageWithSystemSymbolName_accessibilityDescription(
                &NSString::from_str(symbol),
                Some(&NSString::from_str("VocalFlow")),
            );
            button.setImage(image.as_deref());
            button.setContentTintColor(recording.then(NSColor::systemRedColor).as_deref());
        }
        if let Some(menu) = item.menu(mtm) {
            for entry in menu.itemArray().iter() {
                if let Some(submenu) = entry.submenu() {
                    for (choice, project) in submenu.itemArray().iter().zip(projects) {
                        choice.setToolTip(Some(&NSString::from_str(
                            &project.path().to_string_lossy(),
                        )));
                    }
                }
            }
        }
    }

    #[cfg(not(target_os = "macos"))]
    fn icon(&self) -> Result<tray_icon::Icon> {
        let mut pixels = vec![0; 32 * 32 * 4];
        for y in 0..32i32 {
            for x in 0..32i32 {
                let lit = if self.phase == Phase::Recording {
                    let r = (2 * x - 31).pow(2) + (2 * y - 31).pow(2);
                    r <= 225 || (484..=840).contains(&r)
                } else if self.route.is_some() {
                    (2..30).contains(&x) && (9..26).contains(&y)
                        || (2..14).contains(&x) && (5..9).contains(&y)
                } else {
                    let h = [5, 10, 14, 7, 11, 4, 0][x as usize / 5];
                    x % 5 >= 2 && (16 - h..16 + h).contains(&y)
                };
                if lit {
                    let i = ((32 * y + x) * 4) as usize;
                    let color = if self.phase == Phase::Recording {
                        [255, 65, 60, 255]
                    } else {
                        [120, 230, 193, 255]
                    };
                    pixels[i..i + 4].copy_from_slice(&color);
                }
            }
        }
        Ok(tray_icon::Icon::from_rgba(pixels, 32, 32)?)
    }
}

pub(super) struct Tray {
    status: Status,
    projects: Vec<Project>,
    #[cfg(not(target_os = "linux"))]
    icon: TrayIcon,
    #[cfg(target_os = "linux")]
    updates: std::sync::mpsc::Sender<(Status, Vec<Project>)>,
}

fn create(status: Status, projects: &[Project]) -> Result<TrayIcon> {
    let builder = TrayIconBuilder::new();
    #[cfg(not(target_os = "macos"))]
    let builder = builder.with_icon(status.icon()?);
    let icon = builder.build()?;
    status.attach(&icon, projects)?;
    Ok(icon)
}

impl Tray {
    pub(super) fn new(s: &Session) -> Result<Self> {
        let status = Status::read(s);
        let projects = s.settings.projects.clone();
        #[cfg(not(target_os = "linux"))]
        let icon = create(status, &projects)?;
        #[cfg(target_os = "linux")]
        let updates = {
            // AppIndicator and all GTK menu mutations stay on the GTK thread.
            use gtk::glib::{ControlFlow, timeout_add_local};
            use std::sync::mpsc::{TryRecvError, channel};
            let (tx, rx) = channel::<(Status, Vec<Project>)>();
            let initial = projects.clone();
            std::thread::spawn(move || {
                if gtk::init().is_err() {
                    return;
                }
                let Ok(icon) = create(status, &initial) else {
                    return;
                };
                timeout_add_local(std::time::Duration::from_millis(50), move || {
                    loop {
                        match rx.try_recv() {
                            Ok((next, projects)) => {
                                let _ = next.attach(&icon, &projects);
                            }
                            Err(TryRecvError::Empty) => return ControlFlow::Continue,
                            Err(TryRecvError::Disconnected) => {
                                gtk::main_quit();
                                return ControlFlow::Break;
                            }
                        }
                    }
                });
                gtk::main()
            });
            tx
        };
        Ok(Self {
            status,
            projects,
            #[cfg(not(target_os = "linux"))]
            icon,
            #[cfg(target_os = "linux")]
            updates,
        })
    }
    pub(super) fn sync(&mut self, s: &Session, recheck: bool) -> Result<()> {
        let next = Status::read(s);
        // Check items toggle themselves on click, including a click on the current project.
        if !recheck && self.status == next && self.projects == s.settings.projects {
            return Ok(());
        }
        self.status = next;
        self.projects.clone_from(&s.settings.projects);
        #[cfg(not(target_os = "linux"))]
        next.attach(&self.icon, &self.projects)?;
        #[cfg(target_os = "linux")]
        self.updates.send((next, self.projects.clone()))?;
        Ok(())
    }
}

pub(super) fn command(s: &mut Session, id: &str) -> Option<Page> {
    match id {
        "open" => return Some(Page::Capture),
        "projects" => return Some(Page::Projects),
        "finish" => s.finish(),
        "start" if s.can_start() => {
            if s.engine.is_none() {
                return Some(Page::Capture);
            }
            s.begin(true)
        }
        "cancel" if s.busy() => s.cancel(),
        "review" => s.review_recovery(),
        "discard" if s.recovery.is_some() => s.cancel(),
        _ => {
            if !s.busy()
                && s.settings.cycle
                && let Some(uuid) = id
                    .strip_prefix("project:")
                    .and_then(|x| Uuid::parse_str(x).ok())
                && s.settings.projects.iter().any(|p| p.id == uuid)
            {
                s.settings.active = Some(uuid);
                s.save();
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{gesture::Key, project::Settings};

    #[test]
    fn shortcut_selection_is_distinct_from_recording_route() -> Result<()> {
        let d = tempfile::tempdir()?;
        let mut settings = Settings::default();
        for name in ["parent-a/Work", "parent-b/Work", "Third"] {
            let path = d.path().join(name);
            std::fs::create_dir_all(&path)?;
            settings.connect(&path)?;
        }
        let mut s = Session::from_settings(settings, false);
        let projects = s.settings.projects.clone();
        let target = projects.iter().find(|p| p.name() == "Work").unwrap();
        assert!(target.title(&projects).contains("parent-"));
        assert_eq!(target.title(std::slice::from_ref(target)), "Work");
        let original = s.settings.active;
        let select = format!("project:{}", target.id);
        s.processing = Some("Transcribing");
        command(&mut s, &select);
        assert_eq!(s.settings.active, original);
        assert!(Status::read(&s).busy());
        assert_eq!(Status::read(&s).controls(), &[("cancel", "Cancel")]);
        command(&mut s, "cancel");
        command(&mut s, &select);
        assert_eq!(s.settings.order()[0].id, target.id);
        assert_eq!(Status::read(&s).route, None);
        s.settings.key = Key::Alt;
        let status = Status::read(&s);
        assert_eq!(
            status.switcher(&projects).unwrap(),
            format!("{} opens · Work", cycle_key(&s))
        );
        assert!(status.cycle.unwrap().starts_with("Left "));
        assert!(status.switcher(&[]).is_none());
        command(&mut s, &format!("project:{}", Uuid::new_v4()));
        assert_eq!(s.settings.active, Some(target.id));
        s.settings.cycle = false;
        command(&mut s, &format!("project:{}", original.unwrap()));
        assert_eq!(s.settings.active, Some(target.id));
        assert!(Status::read(&s).switcher(&projects).is_none());
        s.order = s.settings.order();
        s.selected = 1;
        assert_eq!(Status::read(&s).route, Some(target.id));
        s.cancel();
        assert_eq!(Status::read(&s).route, None);
        assert_eq!(s.settings.active, Some(target.id));
        assert!(command(&mut s, "projects") == Some(Page::Projects));
        assert!(command(&mut s, "open") == Some(Page::Capture));
        Ok(())
    }
    #[test]
    fn commands_match_capture_phase() {
        let s = Session::from_settings(Settings::default(), false);
        let mut status = Status::read(&s);
        assert_eq!(status.controls(), &[("start", "Start dictation")]);
        status.phase = Phase::Recording;
        assert!(status.busy());
        assert_eq!(
            status.controls(),
            &[("finish", "Finish recording"), ("cancel", "Cancel")]
        );
        status.phase = Phase::Recovery;
        assert!(!status.busy());
        assert_eq!(status.controls(), &[("discard", "Discard")]);
        status.phase = Phase::HiddenRecovery;
        assert!(status.controls().contains(&("start", "Start dictation")));
        assert!(
            status
                .controls()
                .contains(&("review", "Review last result"))
        );
    }
}
