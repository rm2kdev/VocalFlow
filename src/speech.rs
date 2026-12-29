use crate::{Stop, cleanup, project::home};
use anyhow::{Context, Result, bail, ensure};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::Duration,
};

#[cfg(all(target_os = "macos", not(feature = "portable")))]
#[path = "speech/coreml.rs"]
mod backend;
#[cfg(any(not(target_os = "macos"), feature = "portable"))]
#[path = "speech/onnx.rs"]
mod backend;
pub use backend::{FORMAT, HOST, SIZE};
pub fn path() -> PathBuf {
    home().join("Models").join(backend::FOLDER)
}
pub enum Source {
    Existing,
    File(PathBuf),
    Download,
}
#[derive(Clone)]
pub struct Engine {
    net: Arc<Mutex<backend::Network>>,
    pub folder: PathBuf,
    pub origin: &'static str,
}

fn verify(
    input: &mut impl Read,
    output: &mut impl Write,
    size: u64,
    digest: &str,
    stop: &Stop,
    progress: impl Fn(u64),
) -> Result<()> {
    let mut hash = Sha256::new();
    let mut count = 0;
    let mut block = vec![0u8; 1024 * 1024];
    loop {
        stop.check()?;
        let n = input.read(&mut block)?;
        if n == 0 {
            break;
        }
        count += n as u64;
        ensure!(count <= size, "Unexpected model file size.");
        hash.update(&block[..n]);
        output.write_all(&block[..n])?;
        progress(count);
    }
    ensure!(
        count == size && format!("{:x}", hash.finalize()) == digest,
        "Fluid Speech Pro file is incomplete or changed."
    );
    Ok(())
}
fn fetch(
    url: &str,
    dest: &Path,
    size: u64,
    digest: &str,
    stop: &Stop,
    progress: impl Fn(u64),
) -> Result<()> {
    stop.check()?;
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .https_only(true)
        .timeout_global(Some(Duration::from_secs(3600)))
        .timeout_per_read(Some(Duration::from_secs(45)))
        .build()
        .into();
    let mut data = agent
        .get(url)
        .call()
        .context("Cannot download Fluid Speech Pro.")?
        .into_body()
        .into_reader();
    verify(
        &mut data,
        &mut fs::File::create_new(dest)?,
        size,
        digest,
        stop,
        progress,
    )
}
fn open(folder: &Path, origin: &'static str, stop: &Stop) -> Result<Engine> {
    backend::validate(folder, stop)?;
    stop.check()?;
    let net = backend::Network::new(folder)?;
    Ok(Engine {
        net: Arc::new(Mutex::new(net)),
        folder: folder.into(),
        origin,
    })
}
pub fn locations() -> Vec<(PathBuf, &'static str)> {
    backend::locations()
}
pub fn load(source: Source, stop: &Stop, progress: impl Fn(u8)) -> Result<Engine> {
    if matches!(source, Source::Existing) {
        let mut failure = None;
        for (dir, name) in locations() {
            if dir.exists() {
                match open(&dir, name, stop) {
                    Ok(engine) => return Ok(engine),
                    Err(e) => failure = Some(e),
                }
            }
        }
        return Err(failure.unwrap_or_else(|| anyhow::anyhow!("No Fluid Speech Pro model found.")));
    }
    let dest = path();
    ensure!(!dest.is_symlink(), "The model folder is redirected.");
    if dest.exists() {
        ensure!(dest.is_dir(), "Model destination must be a folder.");
        if let Ok(engine) = open(&dest, "VocalFlow", stop) {
            return Ok(engine);
        }
        stop.check()?;
    }
    let parent = dest.parent().unwrap();
    fs::create_dir_all(parent)?;
    let temp = tempfile::tempdir_in(parent)?;
    let folder = match source {
        Source::Download => backend::download(temp.path(), stop, progress)?,
        Source::File(folder) => {
            let staged = temp.path().join("import");
            fs::create_dir(&staged)?;
            for (name, size, sha) in backend::files(&folder)? {
                let to = staged.join(&name);
                fs::create_dir_all(to.parent().unwrap())?;
                verify(
                    &mut fs::File::open(folder.join(&name))?,
                    &mut fs::File::create_new(to)?,
                    size,
                    &sha,
                    stop,
                    |_| {},
                )?;
            }
            staged
        }
        Source::Existing => unreachable!(),
    };
    // Keep existing folders untouched until all hashes and the runtime load pass.
    drop(open(&folder, "Staging", stop)?);
    stop.check()?;
    ensure!(!dest.is_symlink(), "The model folder is redirected.");
    // An unrecognized directory may contain more than just model files.
    let backup = parent.join(format!("previous-{}", uuid::Uuid::new_v4()));
    if dest.exists() {
        fs::rename(&dest, &backup)?;
    }
    let result = fs::rename(&folder, &dest)
        .map_err(anyhow::Error::from)
        .and_then(|()| {
            let result = open(&dest, "VocalFlow", stop);
            if result.is_err() {
                fs::rename(&dest, temp.path().join("failed"))?;
            }
            result
        });
    if result.is_err() && backup.exists() && (dest.exists() || fs::rename(&backup, &dest).is_err())
    {
        bail!("Previous model retained in {}", backup.display())
    }
    result
}

fn boundary(samples: &[f32]) -> usize {
    if samples.len() <= 240000 {
        return samples.len();
    }
    (176000..=239200)
        .rev()
        .step_by(800)
        .min_by(|&i, &j| {
            let energy = |n: usize| samples[n - 800..n + 800].iter().map(|x| x * x).sum::<f32>();
            energy(i).total_cmp(&energy(j))
        })
        .unwrap()
}
pub fn transcribe(
    engine: &Engine,
    mut samples: &[f32],
    stop: &Stop,
    clean: bool,
) -> Result<String> {
    let net = engine.net.lock().unwrap();
    let mut parts = vec![];
    while !samples.is_empty() {
        stop.check()?;
        let (piece, remaining) = samples.split_at(boundary(samples));
        if piece.iter().any(|v| v.abs() > 0.001) {
            let part = net.recognize(piece, stop)?;
            if !part.trim().is_empty() {
                parts.push(part.trim().to_owned())
            }
        }
        samples = remaining;
    }
    stop.check()?;
    Ok(cleanup::clean(&parts.join(" "), clean).trim().into())
}
#[test]
fn splits_at_quiet_boundary() {
    let mut samples = vec![1.; 300000];
    samples[199200..200800].fill(0.);
    assert_eq!(boundary(&samples), 200000);
    assert_eq!(boundary(&samples[..240000]), 240000);
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn corrupt_model() {
        assert!(
            verify(
                &mut &b"bad"[..],
                &mut std::io::sink(),
                3,
                "invalid",
                &Stop::default(),
                |_| {}
            )
            .is_err()
        )
    }
    #[test]
    #[ignore = "requires verified Fluid Speech Pro and 16 kHz mono PCM fixture in target/fixture"]
    fn real_speech() -> Result<()> {
        #[cfg(all(target_os = "macos", not(feature = "portable")))]
        let engine = load(Source::Existing, &Stop::default(), |_| {})?;
        #[cfg(any(not(target_os = "macos"), feature = "portable"))]
        let engine = open(Path::new("target/fluid-onnx"), "Test", &Stop::default())?;
        let wav = fs::read("target/fixture/speech.wav")?;
        let data = wav.windows(4).position(|x| x == b"data").unwrap() + 8;
        let samples = wav[data..]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|s| i16::from_le_bytes([s[0], s[1]]) as f32 / 32768.)
            .collect::<Vec<_>>();
        let mut job = crate::pipeline::Job::new(None, samples.clone());
        let settings = crate::project::Settings::default();
        job.process(&engine, &settings, &Stop::default(), || {
            panic!("Dictation must never invoke an agent")
        })?;
        assert!(job.audio.is_empty() && job.done);
        let result = job.text();
        println!("{result}");
        assert!(result.contains("blue button") && result.contains("keyboard shortcuts"));
        #[cfg(unix)]
        {
            use crate::{agent::Agent, pipeline::Job, project::Settings};
            let fixture = tempfile::tempdir()?;
            let mut config = Settings {
                agent: Agent::Custom,
                ..Default::default()
            };
            config.connect(fixture.path())?;
            config.paths[3] = "/bin/sh".into();
            config.args = vec![
                "-c".into(),
                r##"tail -1 | grep -q 'blue button' || exit 1
printf '%s' '{"prompt":"Add a blue button.","idea":"# Settings","questions":[]}'"##
                    .into(),
            ];
            let project = config.projects[0].clone();
            let mut job = Job::new(Some(project.clone()), samples);
            job.process(&engine, &config, &Stop::default(), || {})?;
            assert_eq!(job.text(), "Add a blue button.");
            assert_eq!(project.read()?, "# Settings");
        }
        assert_eq!(
            transcribe(&engine, &[0.; 16000], &Stop::default(), true)?,
            ""
        );
        Ok(())
    }
}
