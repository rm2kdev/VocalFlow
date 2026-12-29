use crate::{Stop, project::Settings};
use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    io::{Read, Write},
    path::PathBuf,
    process::{Command, Stdio},
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

#[derive(Clone, Copy, Serialize, Deserialize, Debug, PartialEq, Eq)]
pub enum Agent {
    Codex,
    Claude,
    OpenCode,
    Custom,
}
impl Agent {
    pub const ALL: [Self; 4] = [Self::Codex, Self::Claude, Self::OpenCode, Self::Custom];
    pub fn name(self) -> &'static str {
        match self {
            Self::Codex => "Codex",
            Self::Claude => "Claude Code",
            Self::OpenCode => "OpenCode",
            Self::Custom => "Custom",
        }
    }
    pub fn detect(self) -> Option<PathBuf> {
        let exe = match self {
            Self::Codex => "codex",
            Self::Claude => "claude",
            Self::OpenCode => "opencode",
            Self::Custom => return None,
        };
        let mut dirs = vec![
            PathBuf::from("/opt/homebrew/bin"),
            PathBuf::from("/usr/local/bin"),
        ];
        if let Some(d) = directories::BaseDirs::new() {
            dirs.push(d.home_dir().join(".local/bin"));
            dirs.push(d.home_dir().join(".opencode/bin"));
        }
        if self == Self::Codex {
            dirs.push("/Applications/Codex.app/Contents/Resources".into());
            dirs.push("/Applications/ChatGPT.app/Contents/Resources/codex-cli/CodexCLI.app/Contents/MacOS".into());
        }
        dirs.into_iter()
            .find_map(|dir| which::which(dir.join(exe)).ok())
            .or_else(|| which::which(exe).ok())
    }
}
#[derive(Deserialize, Debug)]
pub struct Translation {
    pub prompt: String,
    pub idea: String,
    #[serde(rename = "questions")]
    _questions: Vec<String>,
}

fn parse(agent: Agent, bytes: Vec<u8>) -> Result<Translation> {
    let mut text = String::from_utf8(bytes).context("CLI output must be UTF-8")?;
    if agent == Agent::OpenCode {
        let mut output = String::new();
        for line in text.lines() {
            let Ok(event) = serde_json::from_str::<Value>(line) else {
                continue;
            };
            match event["type"].as_str() {
                Some("error" | "tool_use") => bail!("OpenCode failed or attempted tool use."),
                Some("text") => output.push_str(event["part"]["text"].as_str().unwrap_or_default()),
                _ => {}
            }
        }
        text = output;
    }
    let s = text.trim();
    let s = s
        .strip_prefix("```json\n")
        .and_then(|s| s.strip_suffix("\n```"))
        .unwrap_or(s);
    let result: Translation =
        serde_json::from_str(s).context("Invalid agent response. Check the CLI settings.")?;
    ensure!(
        [&result.prompt, &result.idea]
            .iter()
            .all(|s| !s.trim().is_empty() && !s.contains('\0')),
        "Incomplete prompt or idea."
    );
    Ok(result)
}
impl Settings {
    pub fn refine(&self, idea: &str, dictation: &str, stop: &Stop) -> Result<Translation> {
        let exe = &self.paths[self.agent as usize];
        ensure!(
            exe.is_absolute() && exe.is_file(),
            "Select a trusted {} executable in Agent.",
            self.agent.name()
        );
        #[cfg(windows)]
        ensure!(
            exe.extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("exe")),
            "Select a native .exe, not a shell script."
        );
        let dir = tempfile::tempdir()?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o700))?;
        }
        let command = || {
            let mut cmd = Command::new(exe);
            cmd.current_dir(dir.path()).env("PWD", dir.path());
            #[cfg(unix)]
            cmd.env(
                "PATH",
                format!(
                    "/opt/homebrew/bin:/usr/local/bin:{}",
                    std::env::var("PATH").unwrap_or_default()
                ),
            );
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                cmd.creation_flags(0x08000000);
            }
            if self.agent == Agent::OpenCode {
                cmd.env("OPENCODE_DB", ":memory:").env(
                    "OPENCODE_CONFIG_CONTENT",
                    r#"{"permission":"deny","share":"disabled","snapshot":false}"#,
                );
                for k in [
                    "PROJECT_CONFIG",
                    "CLAUDE_CODE",
                    "AUTOUPDATE",
                    "DEFAULT_PLUGINS",
                ] {
                    cmd.env(format!("OPENCODE_DISABLE_{k}"), "1");
                }
            }
            cmd
        };
        let mut cmd = command();
        match self.agent {
            Agent::Codex => {
                std::fs::write(
                    dir.path().join("schema.json"),
                    include_bytes!("schema.json"),
                )?;
                cmd.args([
                    "exec",
                    "--ephemeral",
                    "--ignore-user-config",
                    "--skip-git-repo-check",
                    "--sandbox",
                    "read-only",
                    "--web-search",
                    "disabled",
                    "--no-read-memories",
                    "--no-subagents",
                    "--disable",
                    "shell_tool",
                    "--disable",
                    "apps",
                    "--disable",
                    "hooks",
                    "--output-schema",
                    "schema.json",
                    "-",
                ]);
            }
            Agent::Claude => {
                cmd.args([
                    "--print",
                    "--output-format",
                    "text",
                    "--no-session-persistence",
                    "--tools",
                    "",
                    "--disable-slash-commands",
                    "--strict-mcp-config",
                    "--setting-sources",
                    "",
                ]);
            }
            Agent::OpenCode => {
                let check = run(command().args(["debug", "paths", "db"]), vec![], stop)?;
                ensure!(
                    check.trim_ascii() == b":memory:",
                    "OpenCode did not confirm memory-only storage."
                );
                cmd.args([
                    "run",
                    "--standalone",
                    "--format",
                    "json",
                    "--log-level",
                    "none",
                    "--title",
                    "VocalFlow",
                ]);
            }
            Agent::Custom => {
                cmd.args(&self.args);
            }
        }
        let input = format!(
            "{}{}",
            include_str!("instructions.txt"),
            json!({"currentDictation":dictation,"existingIdea":idea})
        );
        parse(self.agent, run(&mut cmd, input.into_bytes(), stop)?)
    }
}

// Read concurrently with stdin. Never wait indefinitely for pipes inherited by a grandchild.
fn run(cmd: &mut Command, input: Vec<u8>, stop: &Stop) -> Result<Vec<u8>> {
    const LIMIT: u64 = 8 * 1024 * 1024;
    stop.check()?;
    let mut child = cmd
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .context("Could not start the CLI")?;
    let mut stdin = child.stdin.take().unwrap();
    let stdout = child.stdout.take().unwrap();
    let (tx, rx) = mpsc::channel();
    let writer = tx.clone();
    thread::spawn(move || {
        let _ = writer.send(stdin.write_all(&input).map(|_| None));
    });
    thread::spawn(move || {
        let mut buf = vec![];
        let _ = tx.send(
            stdout
                .take(LIMIT + 1)
                .read_to_end(&mut buf)
                .map(|_| Some(buf)),
        );
    });
    let deadline = Instant::now() + Duration::from_secs(180);
    let result = (|| {
        let mut sent = false;
        let mut response = None;
        loop {
            stop.check()?;
            ensure!(Instant::now() < deadline, "The CLI timed out.");
            for msg in rx.try_iter() {
                if let Some(bytes) = msg? {
                    ensure!(bytes.len() as u64 <= LIMIT, "Agent response exceeds 8 MiB.");
                    response = Some(bytes);
                } else {
                    sent = true
                }
            }
            if let Some(status) = child.try_wait()? {
                ensure!(
                    status.success(),
                    "CLI failed ({status}). Check login and configuration."
                );
                if sent && let Some(output) = response.take() {
                    return Ok(output);
                }
            }
            thread::sleep(Duration::from_millis(20));
        }
    })();
    if result.is_err() {
        let _ = child.kill();
        let _ = child.wait();
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_invalid_responses() {
        for bad in [
            r#"{"prompt":"ok","idea":"" ,"questions":[]}"#,
            r#"{"prompt":"p","idea":"i"}"#,
            "{}",
        ] {
            assert!(parse(Agent::Codex, bad.as_bytes().to_vec()).is_err());
        }
        assert!(parse(Agent::OpenCode, br#"{"type":"tool_use"}"#.to_vec()).is_err());
    }
    #[test]
    fn open_code_stream() -> Result<()> {
        let event =
            json!({"type":"text","part":{"text":r#"{"prompt":"p","idea":"i","questions":[]}"#}});
        assert_eq!(
            parse(Agent::OpenCode, event.to_string().into_bytes())?.prompt,
            "p"
        );
        Ok(())
    }
    #[cfg(unix)]
    #[test]
    fn cancel_running_agent() {
        let stop = Stop::default();
        let flag = stop.clone();
        let start = Instant::now();
        let timer = thread::spawn(move || {
            thread::sleep(Duration::from_millis(75));
            flag.cancel()
        });
        let result = run(Command::new("/bin/sleep").arg("10"), vec![], &stop);
        timer.join().unwrap();
        assert_eq!(result.unwrap_err().to_string(), "Cancelled");
        assert!(start.elapsed() < Duration::from_secs(3));
    }
    #[cfg(unix)]
    #[test]
    fn custom_fixture() -> Result<()> {
        let mut s = Settings {
            agent: Agent::Custom,
            ..Default::default()
        };
        s.paths[3] = "/bin/sh".into();
        s.args = vec![
            "-c".into(),
            r#"read_input=$(tail -1)
test "$read_input" = '{"currentDictation":"new","existingIdea":"old"}' || exit 4
printf '%s' '{"prompt":"p","idea":"i","questions":[]}'"#
                .into(),
        ];
        assert_eq!(s.refine("old", "new", &Stop::default())?.idea, "i");
        Ok(())
    }
}
