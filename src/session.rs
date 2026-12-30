use crate::{
    Stop,
    agent::Agent,
    audio::{LIMIT, Mic, RATE},
    gesture::{Action, Gesture},
    pipeline::Job,
    platform::{Keyboard, Target},
    project::{Project, Settings},
    speech::{self, Engine, Source},
};
use anyhow::{Context, Result};
use std::{
    sync::mpsc::{self, Receiver},
    thread,
    time::{Duration, Instant},
};

#[derive(PartialEq, Eq, Clone, Copy)]
pub enum Page {
    Capture,
    Projects,
    Agent,
}
enum Event {
    Preview(Result<String>),
    Refining,
    Complete(Box<Job>, Result<()>),
}
enum Install {
    Progress(u8),
    Loaded(Result<Engine>),
}

const ATTENTION_IDLE: Duration = Duration::from_secs(2);
const ATTENTION_FADE: Duration = Duration::from_millis(180);

// Dismissing a warning must not discard the only copy of a failed recording.
#[derive(Clone, Copy, PartialEq, Eq)]
enum RecoveryPanel {
    Open,
    FadeAt(Instant),
    Hidden,
}

pub struct Session {
    pub settings: Settings,
    pub page: Page,
    pub status: String,
    pub keyboard: Keyboard,
    pub search: String,
    pub args: String,
    pub show_settings: bool,
    pub caption_shown: bool,
    pub engine: Option<Engine>,
    pub progress: Option<u8>,
    pub confirm: bool,
    install: Option<Receiver<Install>>,
    installer: Stop,
    pub gesture: Gesture,
    pub mic: Option<Mic>,
    pub start: Instant,
    pub levels: Vec<f32>,
    pub caption: String,
    pub order: Vec<Project>,
    pub selected: usize,
    pub picker: bool,
    picker_until: Option<Instant>,
    pub processing: Option<&'static str>,
    pub recovery: Option<Job>,
    recovery_panel: RecoveryPanel,
    pub message: String,
    pub expires: Option<Instant>,
    #[cfg(target_os = "macos")]
    insertion: Option<(crate::platform::Insertion, Box<Job>)>,
    #[cfg(target_os = "macos")]
    pending_focus: Option<crate::platform::PendingFocus>,
    target: Option<Target>,
    last_check: Instant,
    preview_at: Instant,
    previewing: bool,
    stop: Stop,
    preview_stop: Stop,
    tx: mpsc::Sender<Event>,
    rx: Receiver<Event>,
    clipboard: Option<arboard::Clipboard>,
    can_save: bool,
}
impl Session {
    pub fn new() -> Self {
        let loaded = Settings::load();
        let can_save = loaded.is_ok();
        let status = if can_save {
            String::new()
        } else {
            "Cannot read settings.json. Saving is disabled to protect your settings.".into()
        };
        let mut settings = loaded.unwrap_or_default();
        if !crate::project::home().join("settings.json").exists() {
            for agent in Agent::ALL {
                settings.paths[agent as usize] = agent.detect().unwrap_or_default();
            }
        }
        let mut s = Self::from_settings(settings, can_save);
        s.status = status;
        if speech::locations().iter().any(|(p, _)| p.exists()) {
            s.load(Source::Existing)
        }
        s
    }
    pub(crate) fn from_settings(settings: Settings, can_save: bool) -> Self {
        let now = Instant::now();
        let (tx, rx) = mpsc::channel();
        Self {
            page: Page::Capture,
            status: String::new(),
            keyboard: Default::default(),
            search: String::new(),
            args: serde_json::to_string(&settings.args).unwrap(),
            show_settings: false,
            caption_shown: false,
            engine: None,
            progress: None,
            confirm: false,
            install: None,
            installer: Stop::default(),
            gesture: Gesture::default(),
            mic: None,
            start: now,
            levels: vec![],
            caption: String::new(),
            order: vec![],
            selected: 0,
            picker: false,
            picker_until: None,
            processing: None,
            recovery: None,
            recovery_panel: RecoveryPanel::Open,
            message: String::new(),
            expires: None,
            #[cfg(target_os = "macos")]
            insertion: None,
            #[cfg(target_os = "macos")]
            pending_focus: None,
            target: None,
            last_check: now,
            preview_at: now,
            previewing: false,
            stop: Stop::default(),
            preview_stop: Stop::default(),
            tx,
            rx,
            clipboard: None,
            settings,
            can_save,
        }
    }
    pub fn save(&mut self) {
        if self.can_save
            && let Err(e) = self.settings.save()
        {
            self.status = format!("Could not save settings. {e}")
        }
    }
    pub fn load(&mut self, source: Source) {
        self.confirm = false;
        self.status.clear();
        self.progress = Some(0);
        self.installer = Stop::default();
        let stop = self.installer.clone();
        let (tx, rx) = mpsc::channel();
        self.install = Some(rx);
        thread::spawn(move || {
            let result = speech::load(source, &stop, |pct| {
                let _ = tx.send(Install::Progress(pct));
            });
            let _ = tx.send(Install::Loaded(result));
        });
    }
    pub fn stop_install(&mut self) {
        self.installer.cancel();
        self.install = None;
        self.progress = None;
    }
    pub fn busy(&self) -> bool {
        self.mic.is_some() || self.processing.is_some()
    }
    pub fn visible(&self) -> bool {
        self.busy() || (self.expires.is_some() && !self.recovery_hidden())
    }
    pub fn recovery_hidden(&self) -> bool {
        self.recovery_panel == RecoveryPanel::Hidden
    }
    pub fn can_start(&self) -> bool {
        !self.busy() && (self.recovery.is_none() || self.recovery_hidden())
    }
    pub fn ready_to_copy(&self) -> bool {
        self.recovery.as_ref().is_some_and(|job| job.done) && self.message == "Ready to copy"
    }
    pub fn review_recovery(&mut self) {
        if self.recovery_hidden() {
            self.recovery_panel = RecoveryPanel::Open;
        }
    }
    pub fn recovery_activity(&mut self, now: Instant) {
        if let RecoveryPanel::FadeAt(at) = &mut self.recovery_panel {
            *at = now + ATTENTION_IDLE;
        }
    }
    pub fn recovery_opacity(&self, now: Instant) -> f32 {
        match self.recovery_panel {
            RecoveryPanel::Open => 1.,
            RecoveryPanel::Hidden => 0.,
            RecoveryPanel::FadeAt(at) => {
                let t = (now.saturating_duration_since(at).as_secs_f32()
                    / ATTENTION_FADE.as_secs_f32())
                .min(1.);
                1. - t * t * (3. - 2. * t)
            }
        }
    }
    pub fn cancel(&mut self) {
        self.gesture.reset();
        self.clear_capture();
    }
    fn clear_capture(&mut self) {
        self.stop.cancel();
        self.preview_stop.cancel();
        self.mic = None;
        #[cfg(target_os = "macos")]
        {
            self.insertion = None;
            self.pending_focus = None;
        }
        self.target = None;
        self.order.clear();
        self.selected = 0;
        self.processing = None;
        self.recovery = None;
        self.recovery_panel = RecoveryPanel::Open;
        self.expires = None;
        self.picker = false;
        self.picker_until = None;
        self.caption.clear();
        self.caption_shown = false;
        self.message.clear();
        self.levels.clear();
        self.previewing = false;
        (self.tx, self.rx) = mpsc::channel();
    }
    fn notice(&mut self, msg: impl Into<String>, secs: u64) {
        self.cancel();
        self.message = msg.into();
        self.expires = Some(Instant::now() + Duration::from_secs(secs));
    }
    pub fn begin(&mut self, manual: bool) {
        if !self.can_start() {
            return;
        }
        if self.recovery_hidden() {
            // Retire old preview events without resetting the new key-down.
            self.clear_capture();
        }
        self.expires = None;
        self.message.clear();
        if self.engine.is_none() {
            self.notice("Open Capture to set up the speech model.", 5);
            return;
        }
        #[cfg(target_os = "macos")]
        if crate::platform::microphone() != 3 {
            crate::platform::request_mic();
            self.notice("Allow microphone access, then start again.", 5);
            return;
        }
        if !manual {
            #[cfg(target_os = "macos")]
            let target = Target::capture(&mut self.pending_focus);
            #[cfg(not(target_os = "macos"))]
            let target = Target::capture();
            self.target = target;
        }
        match Mic::start() {
            Ok(mic) => self.mic = Some(mic),
            Err(e) => {
                self.notice(format!("Microphone unavailable. {e}"), 6);
                return;
            }
        }
        self.start = Instant::now();
        self.last_check = self.start;
        self.preview_at = self.start;
        self.gesture.locked = manual;
        self.stop = Stop::default();
        self.preview_stop = Stop::default();
        self.order = self.settings.order();
        self.selected = 0;
    }
    pub fn select(&mut self, i: usize, cycle: bool) {
        if self.mic.is_none() || i > self.order.len() {
            return;
        }
        self.selected = i;
        if i != 0 {
            self.settings.active = Some(self.order[i - 1].id);
            self.save()
        }
        self.picker = cycle && !self.order.is_empty();
        self.picker_until = cycle.then(|| Instant::now() + Duration::from_secs(2));
    }
    pub fn toggle_picker(&mut self) {
        self.picker = !self.picker;
        self.picker_until = None
    }
    pub fn keep_picker(&mut self) {
        self.picker_until = None
    }
    fn cycle(&mut self) {
        self.select((self.selected + 1) % (self.order.len() + 1), true)
    }
    pub fn mode(&self, i: usize) -> String {
        if i == 0 {
            return "Dictation".into();
        }
        self.order[i - 1].title(&self.order)
    }
    pub fn finish(&mut self) {
        let Some(mic) = self.mic.take() else { return };
        #[cfg(target_os = "macos")]
        {
            self.pending_focus = None;
        }
        self.gesture.reset();
        self.picker = false;
        self.preview_stop.cancel();
        self.caption.clear();
        self.caption_shown = false;
        self.levels.clear();
        let error = mic.buffer.lock().unwrap().error.take();
        let samples = mic.finish();
        let project = self.selected.checked_sub(1).map(|i| self.order[i].clone());
        if samples.is_empty() {
            self.notice(error.unwrap_or_else(|| "No speech detected".into()), 2);
            return;
        }
        let job = Job::new(project, samples);
        if let Some(e) = error {
            self.recover(job, format!("Microphone interrupted. {e}"));
            return;
        }
        self.process(job);
    }
    fn process(&mut self, mut job: Job) {
        self.expires = None;
        self.processing = Some(if job.audio.is_empty() {
            "Refining…"
        } else {
            "Transcribing…"
        });
        let engine = self.engine.as_ref().unwrap().clone();
        let tx = self.tx.clone();
        let stop = self.stop.clone();
        let settings = self.settings.clone();
        thread::spawn(move || {
            let result = job.process(&engine, &settings, &stop, || {
                let _ = tx.send(Event::Refining);
            });
            let _ = tx.send(Event::Complete(Box::new(job), result));
        });
    }
    fn recover(&mut self, job: Job, message: String) {
        let now = Instant::now();
        self.target = None;
        self.processing = None;
        self.recovery = Some(job);
        self.message = message;
        self.expires = Some(now + Duration::from_secs(300));
        self.recovery_panel = if self.ready_to_copy() {
            RecoveryPanel::Open
        } else {
            RecoveryPanel::FadeAt(now + ATTENTION_IDLE)
        };
    }
    pub fn retry(&mut self) {
        if let Some(job) = self.recovery.take() {
            self.recovery_panel = RecoveryPanel::Open;
            self.message.clear();
            self.process(job)
        }
    }
    pub fn copy(&mut self) {
        let result = (|| -> Result<()> {
            let job = self.recovery.as_ref().context("No result")?;
            if self.clipboard.is_none() {
                self.clipboard = Some(arboard::Clipboard::new()?)
            }
            self.clipboard
                .as_mut()
                .unwrap()
                .set_text(job.text().to_owned())?;
            Ok(())
        })();
        match result {
            Ok(()) => self.cancel(),
            Err(e) => {
                self.message = format!("Copy failed. {e}");
                self.recovery_panel = RecoveryPanel::FadeAt(Instant::now() + ATTENTION_IDLE);
            }
        }
    }
    fn update_job(&mut self, event: Event) {
        match event {
            Event::Preview(result) => {
                self.previewing = false;
                self.preview_at = Instant::now();
                if self.mic.is_some() {
                    self.caption = result.unwrap_or_else(|_| "Preview unavailable".into())
                }
            }
            Event::Refining => self.processing = Some("Refining…"),
            Event::Complete(job, Err(e)) => self.recover(*job, e.to_string()),
            Event::Complete(job, Ok(())) => {
                if job.text().is_empty() {
                    self.notice("No speech detected", 2)
                } else if let Some(target) = self.target.take() {
                    #[cfg(target_os = "macos")]
                    match target.prepare(job.text()) {
                        Ok(insertion) => {
                            self.processing = Some("Inserting…");
                            self.insertion = Some((insertion, job));
                        }
                        Err(e) => self.recover(*job, e.to_string()),
                    }
                    #[cfg(not(target_os = "macos"))]
                    if target.insert(job.text()).is_some() {
                        self.cancel()
                    } else {
                        self.recover(*job, "Check the original field before pasting.".into())
                    }
                } else {
                    let message = if self.message.is_empty() {
                        "Ready to copy".to_owned()
                    } else {
                        self.message.clone()
                    };
                    self.recover(*job, message)
                }
            }
        }
    }
    fn recording(&mut self) {
        let mic = self.mic.as_ref().unwrap();
        let b = mic.buffer.lock().unwrap();
        if b.error.is_some() || b.samples.len() >= LIMIT || self.start.elapsed().as_secs() >= 1800 {
            drop(b);
            self.finish();
            return;
        }
        self.levels = b.levels();
        self.caption_shown |= !self.caption.is_empty()
            || (self.start.elapsed().as_secs() >= 2 && self.levels.iter().all(|&n| n == 0.));
        if !self.previewing
            && self.preview_at.elapsed().as_millis() >= 650
            && b.samples.len() >= 6400
        {
            let data = b.samples[b.samples.len().saturating_sub(10 * RATE)..].to_vec();
            drop(b);
            self.previewing = true;
            let engine = self.engine.as_ref().unwrap().clone();
            let stop = self.preview_stop.clone();
            let tx = self.tx.clone();
            let clean = self.settings.clean;
            thread::spawn(move || {
                let _ = tx.send(Event::Preview(speech::transcribe(
                    &engine, &data, &stop, clean,
                )));
            });
        }
    }
    fn update_timeouts(&mut self, now: Instant) {
        if self.expires.is_some_and(|until| now >= until) {
            self.cancel()
        } else if let RecoveryPanel::FadeAt(at) = self.recovery_panel
            && now >= at + ATTENTION_FADE
        {
            self.recovery_panel = RecoveryPanel::Hidden;
            self.selected = 0;
            self.order.clear();
        }
        if self.picker_until.is_some_and(|until| now >= until) {
            self.picker = false;
            self.picker_until = None
        }
    }
    pub fn tick(&mut self) {
        let now = Instant::now();
        self.update_timeouts(now);
        let keys = self.keyboard.poll(self.settings.key, self.settings.cycle);
        #[cfg(not(target_os = "macos"))]
        let keys = Some((keys, now));
        #[cfg(target_os = "macos")]
        if self.keyboard.take_interruption() {
            self.gesture = Gesture::default();
            if self.mic.is_some() {
                self.notice("Shortcut interrupted. Recording cancelled.", 5);
            }
        }
        if let Some((keys, time)) = keys
            && let Some(action) = self.gesture.update(keys, time)
        {
            match action {
                Action::Cancel => self.cancel(),
                Action::Start => {
                    if !self.can_start() {
                        self.gesture.reset()
                    } else {
                        self.begin(false)
                    }
                }
                Action::Lock => {}
                Action::Cycle => self.cycle(),
                Action::Finish(cycle) => {
                    if cycle {
                        self.cycle()
                    }
                    self.finish()
                }
            }
        }
        while let Some(event) = self.install.as_ref().and_then(|rx| rx.try_recv().ok()) {
            match event {
                Install::Progress(p) => self.progress = Some(p),
                Install::Loaded(result) => {
                    self.install = None;
                    self.progress = None;
                    match result {
                        Ok(engine) => self.engine = Some(engine),
                        Err(e) => self.status = e.to_string(),
                    }
                }
            }
        }
        #[cfg(target_os = "macos")]
        if let Some((insertion, job)) = &mut self.insertion
            && let Some(outcome) = insertion.poll(job.text()).transpose()
        {
            let (_, job) = self.insertion.take().unwrap();
            match outcome {
                Ok(true) => self.cancel(),
                Ok(false) => self.recover(
                    *job,
                    "Couldn’t verify insertion. Check your draft before copying the transcript."
                        .into(),
                ),
                Err(e) => self.recover(*job, e.to_string()),
            }
        }
        #[cfg(target_os = "macos")]
        if self.mic.is_some() && self.pending_focus.is_some() {
            self.target = crate::platform::PendingFocus::poll(&mut self.pending_focus);
        }
        if let Some(target) = &mut self.target
            && self.last_check.elapsed().as_millis() >= 300
        {
            self.last_check = now;
            #[cfg(target_os = "macos")]
            let reason = target.change_reason();
            #[cfg(not(target_os = "macos"))]
            let reason = (!target.valid())
                .then_some("The original field, selection or draft changed. Copy your result.");
            if let Some(reason) = reason {
                self.target = None;
                self.message = reason.into();
            }
        }
        if self.mic.is_some() {
            self.recording()
        }
        while let Ok(event) = self.rx.try_recv() {
            self.update_job(event)
        }
    }
}
impl Drop for Session {
    fn drop(&mut self) {
        self.cancel();
        self.stop_install();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn attention() -> (Session, Instant) {
        let mut s = Session::from_settings(Settings::default(), false);
        s.recover(Job::default(), "Transcription failed".into());
        let RecoveryPanel::FadeAt(at) = s.recovery_panel else {
            panic!("warning must auto-dismiss");
        };
        (s, at - Duration::from_secs(2))
    }

    #[test]
    fn idle_warning_fades_then_allows_the_next_recording() {
        let (mut s, start) = attention();
        let at = start + Duration::from_secs(2);
        s.update_timeouts(at);
        assert!(s.visible());
        assert!(!s.can_start());
        assert_eq!(s.recovery_opacity(at), 1.);
        assert_eq!(s.recovery_opacity(at + ATTENTION_FADE / 2), 0.5);
        s.update_timeouts(at + ATTENTION_FADE);
        assert!(!s.visible());
        assert!(s.can_start());
        assert!(s.recovery.is_some());
        assert_eq!(s.recovery_opacity(at + ATTENTION_FADE), 0.);
        s.update_timeouts(start + Duration::from_secs(300));
        assert!(s.recovery.is_none());
        assert!(!s.recovery_hidden());
    }

    #[test]
    fn interaction_resets_fade_without_extending_retention() {
        let (mut s, start) = attention();
        let expires = s.expires;
        let moved = start + Duration::from_millis(2050);
        s.recovery_activity(moved);
        s.update_timeouts(moved + Duration::from_millis(1999));
        assert_eq!(s.recovery_opacity(moved + ATTENTION_IDLE), 1.);
        assert!(s.visible());
        s.update_timeouts(moved + ATTENTION_IDLE + ATTENTION_FADE);
        assert!(!s.visible());
        s.review_recovery();
        s.update_timeouts(moved + Duration::from_secs(10));
        assert!(s.visible());
        assert_eq!(s.expires, expires);
        s.cancel();
        assert!(s.can_start());
        assert!(!s.visible());
    }

    #[test]
    fn ready_to_copy_and_other_notices_keep_their_own_timeouts() {
        let mut s = Session::from_settings(Settings::default(), false);
        let mut job = Job::default();
        job.done = true;
        s.recover(job, "Ready to copy".into());
        s.update_timeouts(Instant::now() + Duration::from_secs(3));
        assert!(s.ready_to_copy());
        assert!(s.visible());
        s.notice("No microphone", 5);
        let end = s.expires.unwrap();
        s.update_timeouts(end - Duration::from_secs(1));
        assert!(s.visible());
        s.update_timeouts(end);
        assert!(!s.visible());
    }
}
