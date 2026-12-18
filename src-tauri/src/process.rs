//! Running external tools: no console window, UTF-8 output, line streaming and cancellation.

use crate::job::ProcessTree;
use std::ffi::OsString;
use std::path::Path;
use std::process::Stdio;
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncReadExt};
use tokio::process::Command;
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StreamLine {
    Stdout(String),
    Stderr(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finished {
    /// `None` when the process was killed by a signal / crashed without an exit code.
    pub code: Option<i32>,
    pub stdout: String,
    pub stderr: String,
}

impl Finished {
    pub fn success(&self) -> bool {
        self.code == Some(0)
    }
}

#[derive(Debug, thiserror::Error)]
pub enum ProcessError {
    #[error("could not start {program}: {source}")]
    Spawn { program: String, source: std::io::Error },
    #[error("cancelled")]
    Cancelled,
    #[error("i/o error while running the process: {0}")]
    Io(#[from] std::io::Error),
}

/// Builds a command with the defaults every tool needs.
pub fn command(program: &Path, env: &[(OsString, OsString)]) -> Command {
    let mut cmd = Command::new(program);
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        // Python-based tools (yt-dlp) must not use the ANSI code page.
        .env("PYTHONUTF8", "1")
        .env("PYTHONIOENCODING", "utf-8");
    for (k, v) in env {
        cmd.env(k, v);
    }
    #[cfg(windows)]
    {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    // Its own process group, so that `ProcessTree` can kill the descendants too.
    #[cfg(unix)]
    cmd.process_group(0);
    cmd
}

/// Runs the command to completion, forwarding every output line (split on `\n` and `\r`) to
/// `on_line` as soon as it is produced. Cancelling the token kills the process and every
/// process it started.
pub async fn run_streaming(
    mut cmd: Command,
    cancel: &CancellationToken,
    mut on_line: impl FnMut(StreamLine),
) -> Result<Finished, ProcessError> {
    let program = format!("{:?}", cmd.as_std().get_program());
    let mut child = cmd.spawn().map_err(|source| ProcessError::Spawn { program, source })?;
    // Also kills the whole tree if this future is dropped. A process that already exited cannot
    // be attached, and needs no killing.
    let tree = ProcessTree::attach(&child).ok();

    let (tx, mut rx) = mpsc::unbounded_channel::<StreamLine>();
    let out_task = tokio::spawn(pump(child.stdout.take(), tx.clone(), StreamLine::Stdout));
    let err_task = tokio::spawn(pump(child.stderr.take(), tx, StreamLine::Stderr));

    let mut stdout = String::new();
    let mut stderr = String::new();
    let mut record = |line: StreamLine, on_line: &mut dyn FnMut(StreamLine)| {
        match &line {
            StreamLine::Stdout(l) => {
                stdout.push_str(l);
                stdout.push('\n');
            }
            StreamLine::Stderr(l) => {
                stderr.push_str(l);
                stderr.push('\n');
            }
        }
        on_line(line);
    };

    let status = loop {
        tokio::select! {
            biased;
            _ = cancel.cancelled() => {
                if let Some(tree) = &tree {
                    tree.kill();
                }
                let _ = child.kill().await;
                // The pipes close when the last process of the tree is gone: only then its files
                // can be deleted.
                let _ = tokio::time::timeout(Duration::from_secs(3), async {
                    let _ = out_task.await;
                    let _ = err_task.await;
                })
                .await;
                return Err(ProcessError::Cancelled);
            }
            Some(line) = rx.recv() => record(line, &mut on_line),
            status = child.wait() => break status?,
        }
    };
    // Drain whatever is left after exit.
    let _ = out_task.await;
    let _ = err_task.await;
    while let Ok(line) = rx.try_recv() {
        record(line, &mut on_line);
    }
    Ok(Finished { code: status.code(), stdout, stderr })
}

/// Runs the command and returns its whole output.
pub async fn run(cmd: Command, cancel: &CancellationToken) -> Result<Finished, ProcessError> {
    run_streaming(cmd, cancel, |_| {}).await
}

async fn pump<R: AsyncRead + Unpin>(
    reader: Option<R>,
    tx: mpsc::UnboundedSender<StreamLine>,
    wrap: fn(String) -> StreamLine,
) {
    let Some(mut reader) = reader else { return };
    let mut buf = Vec::new();
    let mut chunk = [0u8; 8192];
    loop {
        let n = match reader.read(&mut chunk).await {
            Ok(0) | Err(_) => break,
            Ok(n) => n,
        };
        buf.extend_from_slice(&chunk[..n]);
        while let Some(pos) = buf.iter().position(|&b| b == b'\n' || b == b'\r') {
            let line: Vec<u8> = buf.drain(..=pos).collect();
            let text = String::from_utf8_lossy(&line[..line.len() - 1]).into_owned();
            if !text.is_empty() && tx.send(wrap(text)).is_err() {
                return;
            }
        }
    }
    if !buf.is_empty() {
        let _ = tx.send(wrap(String::from_utf8_lossy(&buf).into_owned()));
    }
}

/// Last `n` non-empty lines of a text, for error details.
pub fn tail(text: &str, n: usize) -> String {
    let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
    lines[lines.len().saturating_sub(n)..].join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tail_keeps_last_lines() {
        assert_eq!(tail("a\n\nb\nc\n", 2), "b\nc");
        assert_eq!(tail("", 3), "");
    }
}
