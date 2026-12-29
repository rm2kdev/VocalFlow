use super::*;
use anyhow::{Context as _, Result, ensure};
use std::path::Path;

#[cfg(target_os = "macos")]
use objc2_app_kit::NSWorkspace;
#[cfg(target_os = "macos")]
use objc2_foundation::{NSArray, NSURL};

fn open_path(path: &Path, folder: bool) -> Result<()> {
    let metadata = path.metadata().with_context(|| {
        format!(
            "Cannot access {}. Check the folder location and permissions.",
            path.display()
        )
    })?;
    ensure!(
        if folder {
            metadata.is_dir()
        } else {
            metadata.is_file()
        },
        "The file or folder changed at {}.",
        path.display()
    );
    #[cfg(target_os = "macos")]
    {
        let url = if folder {
            NSURL::from_directory_path(path)
        } else {
            NSURL::from_file_path(path)
        }
        .context("Invalid file location.")?;
        ensure!(
            NSWorkspace::sharedWorkspace().openURL(&url),
            "macOS could not open {}. Check the default app in Finder.",
            path.display()
        );
    }
    #[cfg(not(target_os = "macos"))]
    open::that(path).with_context(|| format!("Could not open {}.", path.display()))?;
    Ok(())
}

#[cfg(target_os = "macos")]
pub(super) fn reveal(path: &Path) -> Result<()> {
    ensure!(path.exists(), "Cannot find {}.", path.display());
    let url = NSURL::from_file_path(path).context("Invalid file location.")?;
    NSWorkspace::sharedWorkspace()
        .activateFileViewerSelectingURLs(&NSArray::from_retained_slice(&[url]));
    Ok(())
}

impl View {
    pub(super) fn launch_button(
        &self,
        name: &'static str,
        cx: &mut Context<Self>,
        launch: impl Fn() -> Result<()> + 'static,
    ) -> Stateful<Div> {
        self.button(name)
            .child(name)
            .on_click(cx.listener(move |this, _, _, cx| {
                // Launching another app may synchronously return control to AppKit.
                // Do not hold a session borrow while it opens.
                match launch() {
                    Ok(()) => this.menu = None,
                    Err(err) => {
                        this.launch_error = format!("{err:#}");
                        this.menu = Some(Menu::LaunchError);
                    }
                }
                cx.notify();
            }))
    }
    pub(super) fn show_folder(
        &self,
        folder: std::path::PathBuf,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let name = if cfg!(target_os = "macos") {
            "Show in Finder"
        } else {
            "Show folder"
        };
        self.launch_button(name, cx, move || open_path(&folder, true))
    }
    pub(super) fn idea_actions(
        &self,
        project: &crate::project::Project,
        cx: &mut Context<Self>,
    ) -> Div {
        let actions = row().gap(px(8.));
        #[cfg(target_os = "macos")]
        let actions = {
            let project = project.clone();
            actions.child(self.launch_button("Reveal", cx, move || reveal(&idea_path(&project)?)))
        };
        let project = project.clone();
        actions
            .child(self.launch_button("Open", cx, move || open_path(&idea_path(&project)?, false)))
    }
}

fn idea_path(project: &crate::project::Project) -> Result<std::path::PathBuf> {
    project.check().with_context(|| {
        format!(
            "Could not open Idea.md for {}. Check that the original project is available at {}.",
            project.name(),
            project.path().display()
        )
    })?;
    Ok(project.idea())
}

#[cfg(test)]
mod tests {
    use super::open_path;
    #[test]
    fn idea_actions_resolve_the_selected_project_and_reject_missing_notes() {
        let dir = tempfile::tempdir().unwrap();
        let mut settings = crate::project::Settings::default();
        settings.connect(dir.path()).unwrap();
        let project = &settings.projects[0];
        let path = super::idea_path(project).unwrap();
        assert_eq!(
            path.canonicalize().unwrap(),
            dir.path()
                .join(".vocalflow/Idea.md")
                .canonicalize()
                .unwrap()
        );
        std::fs::rename(&path, dir.path().join("Moved.md")).unwrap();
        let err = super::idea_path(project).unwrap_err().to_string();
        assert!(err.contains(&project.name()));
        assert!(!path.exists());
    }
    #[test]
    fn unavailable_paths_report_the_destination() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("Moved project");
        let idea = folder.join(".vocalflow/Idea.md");
        for (path, is_dir) in [(&folder, true), (&idea, false)] {
            assert!(
                open_path(path, is_dir)
                    .unwrap_err()
                    .to_string()
                    .contains(&path.display().to_string())
            );
        }
        assert!(open_path(dir.path(), false).is_err());
    }
}
