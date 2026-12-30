#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]
mod agent;
mod audio;
mod cleanup;
mod gesture;
mod pipeline;
mod platform;
mod project;
mod session;
mod speech;
mod ui;

use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
#[derive(Default, Clone)]
pub struct Stop(Arc<AtomicBool>);
impl Stop {
    fn stopped(&self) -> bool {
        self.0.load(Ordering::Acquire)
    }
    fn cancel(&self) {
        self.0.store(true, Ordering::Release)
    }
    fn check(&self) -> anyhow::Result<()> {
        anyhow::ensure!(!self.stopped(), "Cancelled");
        Ok(())
    }
}
fn main() -> anyhow::Result<()> {
    let mut args = std::env::args_os().skip(1);
    let command = args.next();
    if command.as_deref() == Some(std::ffi::OsStr::new("--version")) {
        println!("VocalFlow {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }
    if command.as_deref() == Some(std::ffi::OsStr::new("--import-model")) {
        let file = args
            .next()
            .ok_or_else(|| anyhow::anyhow!("Specify the Fluid Speech Pro directory"))?;
        speech::load(speech::Source::File(file.into()), &Stop::default(), |_| {})?;
        println!("Verified and installed {}", speech::path().display());
        return Ok(());
    }
    let app = gpui::Application::new().with_assets(ui::icons::Symbols);
    app.on_reopen(ui::reopen);
    app.run(ui::run);
    Ok(())
}
