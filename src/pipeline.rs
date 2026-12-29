use crate::{
    Stop,
    agent::Translation,
    project::{Project, Settings},
    speech::{self, Engine},
};
use anyhow::{Result, ensure};

#[derive(Default)]
pub struct Job {
    pub project: Option<Project>,
    pub audio: Vec<f32>,
    base: Option<String>,
    raw: String,
    candidate: Option<Translation>,
    pub done: bool,
}
impl Job {
    pub fn new(project: Option<Project>, audio: Vec<f32>) -> Self {
        let base = project.as_ref().and_then(|p| p.read().ok());
        Self {
            project,
            audio,
            base,
            ..Default::default()
        }
    }
    pub fn text(&self) -> &str {
        self.candidate.as_ref().map_or(&self.raw, |c| &c.prompt)
    }
    pub fn process(
        &mut self,
        engine: &Engine,
        s: &Settings,
        stop: &Stop,
        refining: impl FnOnce(),
    ) -> Result<()> {
        if !self.audio.is_empty() {
            self.raw = speech::transcribe(engine, &self.audio, stop, s.clean)?;
            self.audio = vec![];
        }
        stop.check()?;
        if self.project.is_some() && !self.text().is_empty() {
            refining();
            self.edit(stop, |idea, text| s.refine(idea, text, stop))?;
        }
        self.done = true;
        Ok(())
    }
    fn edit(
        &mut self,
        stop: &Stop,
        refine: impl FnOnce(&str, &str) -> Result<Translation>,
    ) -> Result<()> {
        let project = self.project.as_ref().unwrap();
        let original = project.read()?;
        let base = self.base.get_or_insert_with(|| original.clone());
        ensure!(
            base == &original,
            "Idea.md changed. Copy your result and review the changes."
        );
        stop.check()?;
        if self.candidate.is_none() {
            self.candidate = Some(refine(base, &self.raw)?);
            self.raw = String::new();
        }
        let result = self.candidate.as_ref().unwrap();
        project.commit(base, &result.idea, stop)?;
        self.base = None;
        self.raw = self.candidate.take().unwrap().prompt;
        Ok(())
    }
}
#[test]
fn staged_recovery() -> Result<()> {
    let d = tempfile::tempdir()?;
    let mut s = Settings::default();
    s.connect(d.path())?;
    let p = s.projects[0].clone();
    let mut job = Job::new(Some(p.clone()), vec![]);
    job.raw = "hello".into();
    let stop = Stop::default();
    assert!(job.edit(&stop, |_, _| anyhow::bail!("offline")).is_err());
    assert_eq!(job.text(), "hello");
    assert!(
        job.edit(&stop, |_, _| {
            std::fs::write(p.idea(), "external edit")?;
            Ok(serde_json::from_str(
                r#"{"prompt":"prompt","idea":"updated","questions":[]}"#,
            )?)
        })
        .is_err()
    );
    assert_eq!(job.text(), "prompt");
    assert_eq!(p.read()?, "external edit");
    assert!(job.edit(&stop, |_, _| panic!()).is_err());
    std::fs::write(p.idea(), "")?;
    job.edit(&stop, |_, _| panic!())?;
    assert_eq!(p.read()?, "updated");
    Ok(())
}
