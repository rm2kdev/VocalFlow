use crate::{Stop, agent::Agent, gesture::Key};
use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
};
use tempfile::NamedTempFile;
use url::Url;
use uuid::Uuid;

pub fn home() -> PathBuf {
    directories::BaseDirs::new()
        .expect("A user data directory is required")
        .data_local_dir()
        .join("VocalFlowRust")
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Project {
    pub id: Uuid,
    root: Url,
}
impl Project {
    pub fn path(&self) -> PathBuf {
        self.root.to_file_path().expect("validated file URL")
    }
    pub fn name(&self) -> String {
        self.path()
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned()
    }
    pub fn title(&self, projects: &[Project]) -> String {
        let name = self.name();
        if projects.iter().any(|p| p.id != self.id && p.name() == name) {
            let dir = self.path();
            return format!("{name}  ·  {}", dir.parent().unwrap_or(&dir).display());
        }
        name
    }

    fn folder(&self) -> PathBuf {
        self.path().join(".vocalflow")
    }
    pub fn idea(&self) -> PathBuf {
        self.folder().join("Idea.md")
    }
    fn open(path: &Path) -> Result<Self> {
        let path = path.canonicalize()?;
        ensure!(
            path.is_dir()
                && !path
                    .components()
                    .any(|c| c.as_os_str().eq_ignore_ascii_case(".vocalflow")),
            "Choose a project root folder."
        );
        let folder = path.join(".vocalflow");
        let marker = folder.join("project.json");
        let project = if folder.try_exists()? {
            ensure!(
                !folder.is_symlink() && !marker.is_symlink(),
                "Redirected project metadata."
            );
            let p: Self = serde_json::from_slice(&fs::read(marker)?)
                .context("Check the existing project.json")?;
            ensure!(
                p.root
                    .to_file_path()
                    .ok()
                    .and_then(|p| p.canonicalize().ok())
                    .as_ref()
                    == Some(&path),
                "This folder was moved or copied. Review project.json."
            );
            p
        } else {
            let p = Self {
                id: Uuid::new_v4(),
                root: Url::from_directory_path(&path)
                    .map_err(|_| anyhow::anyhow!("Invalid folder"))?,
            };
            let mut builder = fs::DirBuilder::new();
            #[cfg(unix)]
            {
                use std::os::unix::fs::DirBuilderExt;
                builder.mode(0o700);
            }
            builder.create(&folder)?;
            fs::File::create_new(folder.join(".gitignore"))?.write_all(b"*\n")?;
            fs::File::create_new(p.idea())?;
            fs::File::create_new(marker)?.write_all(&serde_json::to_vec(&p)?)?;
            p
        };
        project.check()?;
        Ok(project)
    }
    pub fn check(&self) -> Result<()> {
        let root = self.path();
        let canonical = root.canonicalize()?;
        ensure!(
            Url::from_directory_path(&canonical).ok() == Url::from_directory_path(&root).ok(),
            "The project root was redirected."
        );
        let marker = self.folder().join("project.json");
        for path in [self.folder(), marker.clone(), self.idea()] {
            ensure!(
                !path.is_symlink()
                    && path.canonicalize()? == canonical.join(path.strip_prefix(&root)?),
                "Missing or redirected project files."
            );
        }
        ensure!(
            self.idea().is_file() && serde_json::from_slice::<Self>(&fs::read(marker)?)? == *self,
            "Project identity changed."
        );
        Ok(())
    }
    pub fn read(&self) -> Result<String> {
        self.check()?;
        Ok(fs::read_to_string(self.idea())?)
    }
    pub fn commit(&self, original: &str, new: &str, stop: &Stop) -> Result<()> {
        self.check()?;
        let mut file = NamedTempFile::new_in(self.folder())?;
        file.write_all(new.as_bytes())?;
        file.as_file().sync_all()?;
        ensure!(
            self.read()? == original,
            "Idea.md changed. Review it before applying this correction."
        );
        stop.check()?;
        file.persist(self.idea())?;
        Ok(())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub projects: Vec<Project>,
    pub active: Option<Uuid>,
    pub key: Key,
    pub cycle: bool,
    pub clean: bool,
    pub agent: Agent,
    pub paths: [PathBuf; 4],
    pub args: Vec<String>,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            projects: vec![],
            active: None,
            key: Key::Control,
            cycle: true,
            clean: true,
            agent: Agent::Codex,
            paths: Default::default(),
            args: vec![],
        }
    }
}
impl Settings {
    #[cfg(target_os = "macos")]
    fn swift_defaults() -> Self {
        use objc2::AnyThread;
        use objc2_foundation::{NSString, NSUserDefaults};
        let mut settings = Self::default();
        let Some(defaults) = NSUserDefaults::initWithSuiteName(
            NSUserDefaults::alloc(),
            Some(&NSString::from_str("dev.rm2k.VocalFlow")),
        ) else {
            return settings;
        };
        if let Some(data) = defaults.dataForKey(&NSString::from_str("projectLibrary")) {
            settings.read_library(&data.to_vec());
        }
        if let Some(key) = defaults.stringForKey(&NSString::from_str("key")) {
            let key = key.to_string();
            if let Some(k) = Key::ALL.into_iter().find(|k| k.name() == key) {
                settings.key = k;
            }
        }
        let cycle = NSString::from_str("cycleEnabled");
        if defaults.objectForKey(&cycle).is_some() {
            settings.cycle = defaults.boolForKey(&cycle);
        }
        settings
    }

    #[cfg(any(target_os = "macos", test))]
    fn read_library(&mut self, data: &[u8]) {
        #[derive(Deserialize)]
        struct Library {
            projects: Vec<Project>,
            #[serde(rename = "activeID")]
            active: Option<Uuid>,
        }
        let Ok(library) = serde_json::from_slice::<Library>(data) else {
            return;
        };
        // Do not reconnect or create any folders while reading Swift preferences.
        self.projects = library
            .projects
            .into_iter()
            .filter(|p| p.root.to_file_path().is_ok())
            .collect();
        self.active = library
            .active
            .filter(|id| self.projects.iter().any(|p| p.id == *id))
            .or_else(|| self.projects.first().map(|p| p.id));
    }

    pub fn load() -> Result<Self> {
        let path = home().join("settings.json");
        if !path.try_exists()? {
            #[cfg(target_os = "macos")]
            return Ok(Self::swift_defaults());
            #[cfg(not(target_os = "macos"))]
            return Ok(Self::default());
        }
        let settings: Self = serde_json::from_slice(&fs::read(path)?)?;
        ensure!(
            settings
                .projects
                .iter()
                .all(|p| p.root.to_file_path().is_ok()),
            "Invalid project URL"
        );
        Ok(settings)
    }
    pub fn save(&self) -> Result<()> {
        fs::create_dir_all(home())?;
        let mut file = NamedTempFile::new_in(home())?;
        serde_json::to_writer_pretty(&mut file, self)?;
        file.persist(home().join("settings.json"))?;
        Ok(())
    }
    pub fn connect(&mut self, path: &Path) -> Result<()> {
        let p = Project::open(path)?;
        if self
            .projects
            .iter()
            .any(|item| item.id == p.id && item != &p)
        {
            bail!("Another folder uses this project ID.")
        }
        self.active = Some(p.id);
        if !self.projects.contains(&p) {
            self.projects.push(p);
            self.projects.sort_by_key(|p| p.name().to_lowercase());
        }
        Ok(())
    }
    pub fn disconnect(&mut self, id: Uuid) {
        self.projects.retain(|p| p.id != id);
        if self.active == Some(id) {
            self.active = self.projects.first().map(|p| p.id)
        }
    }
    pub fn order(&self) -> Vec<Project> {
        let mut order = self.projects.clone();
        if let Some(i) = order.iter().position(|p| Some(p.id) == self.active) {
            order.rotate_left(i)
        }
        order
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn swift_project_and_conflicts() -> Result<()> {
        let d = tempfile::tempdir()?;
        let p = Project::open(d.path())?;
        let url = p.root.as_str().trim_end_matches('/');
        fs::write(
            p.folder().join("project.json"),
            serde_json::to_vec(
                &serde_json::json!({"root":url,"id":p.id.to_string().to_uppercase()}),
            )?,
        )?;
        let p = Project::open(d.path())?;
        p.commit("", "Original", &Stop::default())?;
        assert!(p.commit("", "Oops", &Stop::default()).is_err());
        let stop = Stop::default();
        stop.cancel();
        assert!(p.commit("Original", "Oops", &stop).is_err());
        assert_eq!(p.read()?, "Original");
        #[cfg(unix)]
        {
            fs::remove_file(p.idea())?;
            std::os::unix::fs::symlink(p.folder().join(".gitignore"), p.idea())?;
            assert!(p.read().is_err());
        }
        Ok(())
    }
    #[test]
    fn swift_library_preserves_shortcut_without_touching_folders() -> Result<()> {
        let d = tempfile::tempdir()?;
        let mut settings = Settings::default();
        let a = Uuid::new_v4();
        let b = Uuid::new_v4();
        let mut library = serde_json::json!({"activeID": b, "projects": [
            {"id": a, "root": Url::from_directory_path(d.path().join("a")).unwrap()},
            {"id": b, "root": Url::from_directory_path(d.path().join("b")).unwrap()}
        ]});
        settings.read_library(&serde_json::to_vec(&library)?);
        assert_eq!(settings.order()[0].id, b);
        library["activeID"] = serde_json::json!(Uuid::new_v4());
        settings.read_library(&serde_json::to_vec(&library)?);
        assert_eq!(settings.active, Some(a));
        assert_eq!(fs::read_dir(d.path())?.count(), 0);
        Ok(())
    }

    #[test]
    fn stable_order() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let mut s = Settings::default();
        for name in ["A", "C", "B", "B"] {
            let p = dir.path().join(name);
            fs::create_dir_all(&p)?;
            s.connect(&p)?;
        }
        let order = s.order();
        assert_eq!(
            order.iter().map(Project::name).collect::<Vec<_>>(),
            ["B", "C", "A"]
        );
        s.disconnect(order[0].id);
        assert_eq!(s.order()[0].name(), "A");
        assert!(order[0].idea().is_file());
        Ok(())
    }
}
