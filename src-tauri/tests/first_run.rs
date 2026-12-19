//! NOTE: this file must not be named `setup.rs`: Windows demands elevation for any executable
//! whose name contains "setup" (installer detection heuristic), so the test binary would not run.
//!
//! Integration tests for the first-run setup: a local HTTP server (wiremock) plays GitHub and
//! serves the fake tool, alone or inside zips, so the whole download -> verify -> unpack ->
//! probe pipeline runs for real. Run with `cargo test --features test-fakes`.

#![cfg(feature = "test-fakes")]

mod support;

use serde_json::json;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::io::Write;
use std::path::Path;
use std::sync::Mutex;
use std::time::Duration;
use support::FakeTools;
use tokio_util::sync::CancellationToken;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};
use ytools_lib::error::ErrorCode;
use ytools_lib::service::Services;
use ytools_lib::setup::manifest::{Checksum, Payload, Source};
use ytools_lib::setup::settings::{self, InstallRecord};
use ytools_lib::setup::{SetupEvent, ToolState};
use ytools_lib::tools::{Origin, Tool};

fn fake_exe() -> Vec<u8> {
    std::fs::read(env!("CARGO_BIN_EXE_fake-tool")).unwrap()
}

fn sha(data: &[u8]) -> String {
    hex::encode(Sha256::digest(data))
}

fn zip(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut w = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, data) in entries {
        w.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
        w.write_all(data).unwrap();
    }
    w.finish().unwrap().into_inner()
}

fn exe(name: &str) -> String {
    format!("{name}{}", std::env::consts::EXE_SUFFIX)
}

/// The scenario every installed fake tool follows: answer `--version` like the real tool.
fn version_rules() -> serde_json::Value {
    json!([
        { "program": "yt-dlp", "when": ["--version"], "stdout": ["2026.12.12"] },
        { "program": "deno", "when": ["--version"], "stdout": ["deno 2.9.9 (stable, release, test)"] },
        { "program": "ffmpeg", "when": ["-version"], "stdout": ["ffmpeg version n8.1-test Copyright (c) the FFmpeg developers"] },
        { "program": "whisper-cli", "when": ["--help"], "stderr": ["usage: whisper-cli"] }
    ])
}

/// A fake GitHub serving the four tools, and services pointing at it.
struct World {
    server: MockServer,
    tools: FakeTools,
    services: Services,
    payloads: HashMap<Tool, Vec<u8>>,
}

impl World {
    async fn new() -> Self {
        let server = MockServer::start().await;
        let tools = FakeTools::new(&[]);
        tools.scenario(version_rules());
        let exe_bytes = fake_exe();
        let deno_zip = zip(&[(&exe("deno"), &exe_bytes), ("README.md", b"x")]);
        let ffmpeg_zip = zip(&[
            (&format!("ffmpeg-n8.1/bin/{}", exe("ffmpeg")), &exe_bytes),
            ("ffmpeg-n8.1/bin/ffprobe.exe", b"skip me"),
            ("ffmpeg-n8.1/bin/avcodec-62.dll", b"dll"),
            ("ffmpeg-n8.1/doc/readme.txt", b"skip me"),
        ]);
        let whisper_zip = zip(&[
            (&format!("Release/{}", exe("whisper-cli")), &exe_bytes),
            ("Release/whisper.dll", b"dll"),
            ("Release/ggml.dll", b"dll"),
            ("Release/bench.exe", b"skip me"),
        ]);
        let payloads = HashMap::from([
            (Tool::YtDlp, exe_bytes.clone()),
            (Tool::Deno, deno_zip),
            (Tool::Ffmpeg, ffmpeg_zip),
            (Tool::WhisperCli, whisper_zip),
        ]);

        let mut services = tools.services();
        services.install_dir = tools.dir.path().join("bin");
        services.system_path = Some(tools.dir.path().join("system-path").into_os_string());
        let mut world = Self { server, tools, services, payloads };
        world.serve_all().await;
        world
    }

    fn url(&self, p: &str) -> String {
        format!("{}{p}", self.server.uri())
    }

    async fn serve(&self, p: &str, body: Vec<u8>) {
        Mock::given(method("GET"))
            .and(path(p))
            .respond_with(ResponseTemplate::new(200).set_body_bytes(body))
            .mount(&self.server)
            .await;
    }

    /// yt-dlp and ffmpeg are checked against sums files, Deno and whisper against pinned hashes.
    async fn serve_all(&mut self) {
        let p = &self.payloads;
        let ytdlp_sums = format!(
            "{}  {}\n0000000000000000000000000000000000000000000000000000000000000000  other.exe\n",
            sha(&p[&Tool::YtDlp]),
            exe("yt-dlp")
        );
        let ffmpeg_sums = format!("{} *ffmpeg.zip\n", sha(&p[&Tool::Ffmpeg]));
        let sources = HashMap::from([
            (
                Tool::YtDlp,
                Source {
                    url: self.url(&format!("/yt-dlp/{}", exe("yt-dlp"))),
                    checksum: Checksum::SumsFile { url: self.url("/yt-dlp/SHA2-256SUMS"), name: exe("yt-dlp") },
                    payload: Payload::Exe,
                    version: None,
                },
            ),
            (
                Tool::Deno,
                Source {
                    url: self.url("/deno/deno.zip"),
                    checksum: Checksum::Sha256(sha(&p[&Tool::Deno])),
                    payload: Payload::Zip { dir: "", keep: &["deno", "deno.exe"] },
                    version: Some("2.9.9".into()),
                },
            ),
            (
                Tool::Ffmpeg,
                Source {
                    url: self.url("/ffmpeg/ffmpeg.zip"),
                    checksum: Checksum::SumsFile {
                        url: self.url("/ffmpeg/checksums.sha256"),
                        name: "ffmpeg.zip".into(),
                    },
                    payload: Payload::Zip { dir: "bin", keep: &["ffmpeg", "ffmpeg.exe", "*.dll"] },
                    version: None,
                },
            ),
            (
                Tool::WhisperCli,
                Source {
                    url: self.url("/whisper/whisper.zip"),
                    checksum: Checksum::Sha256(sha(&p[&Tool::WhisperCli])),
                    payload: Payload::Zip { dir: "Release", keep: &["whisper-cli", "whisper-cli.exe", "*.dll"] },
                    version: Some("b5907".into()),
                },
            ),
        ]);
        self.serve(&format!("/yt-dlp/{}", exe("yt-dlp")), p[&Tool::YtDlp].clone()).await;
        self.serve("/yt-dlp/SHA2-256SUMS", ytdlp_sums.into_bytes()).await;
        self.serve("/deno/deno.zip", p[&Tool::Deno].clone()).await;
        self.serve("/ffmpeg/ffmpeg.zip", p[&Tool::Ffmpeg].clone()).await;
        self.serve("/ffmpeg/checksums.sha256", ffmpeg_sums.into_bytes()).await;
        self.serve("/whisper/whisper.zip", p[&Tool::WhisperCli].clone()).await;
        self.services.source_overrides = Some(sources);
    }

    async fn install(&self, tools: &[Tool]) -> (Vec<ytools_lib::setup::ToolStatus>, Vec<SetupEvent>) {
        let events = Mutex::new(Vec::new());
        let sink = |e: SetupEvent| events.lock().unwrap().push(e);
        let statuses = self.services.install_tools(tools, &sink, &CancellationToken::new()).await;
        (statuses, events.into_inner().unwrap())
    }

    fn bin(&self) -> &Path {
        &self.services.install_dir
    }
}

fn failures(events: &[SetupEvent]) -> Vec<(Tool, ErrorCode)> {
    events
        .iter()
        .filter_map(|e| match e {
            SetupEvent::Failed { tool, error } => Some((*tool, error.code)),
            _ => None,
        })
        .collect()
}

#[tokio::test]
async fn fresh_machine_reports_everything_missing() {
    let w = World::new().await;
    let statuses = w.services.tool_statuses().await;
    assert_eq!(statuses.len(), 4);
    for s in &statuses {
        assert_eq!(s.state, ToolState::Missing, "{s:?}");
        assert!(s.installable);
        assert_eq!(s.required, matches!(s.tool, Tool::YtDlp | Tool::Deno));
    }
}

#[tokio::test]
async fn installs_all_tools_with_progress_and_records_them() {
    let w = World::new().await;
    let (statuses, events) = w.install(&Tool::ALL).await;

    assert_eq!(failures(&events), vec![]);
    for s in &statuses {
        assert_eq!(s.state, ToolState::Ready, "{s:?}");
        assert_eq!(s.origin, Some(Origin::Internal));
    }
    let version = |t: Tool| statuses.iter().find(|s| s.tool == t).unwrap().version.clone();
    assert_eq!(version(Tool::YtDlp).as_deref(), Some("2026.12.12"));
    assert_eq!(version(Tool::Deno).as_deref(), Some("2.9.9"));
    assert_eq!(version(Tool::Ffmpeg).as_deref(), Some("n8.1-test"));
    assert_eq!(version(Tool::WhisperCli).as_deref(), Some("b5907")); // from the install record

    // Layout on disk: only the needed files, ffmpeg and whisper in their own folders.
    assert!(w.bin().join(exe("yt-dlp")).is_file());
    assert!(w.bin().join(exe("deno")).is_file());
    assert!(!w.bin().join("README.md").exists());
    assert!(w.bin().join("ffmpeg").join(exe("ffmpeg")).is_file());
    assert!(w.bin().join("ffmpeg").join("avcodec-62.dll").is_file());
    assert!(!w.bin().join("ffmpeg").join("ffprobe.exe").exists());
    assert!(w.bin().join("whisper").join(exe("whisper-cli")).is_file());
    assert!(w.bin().join("whisper").join("ggml.dll").is_file());
    assert!(!w.bin().join("whisper").join("bench.exe").exists());
    // Staging area is cleaned up.
    let staging: Vec<_> = std::fs::read_dir(w.bin().join(".staging")).unwrap().collect();
    assert!(staging.is_empty(), "leftovers in .staging: {staging:?}");

    // Every tool went Started -> Progress* -> Installing -> Done, with monotonic progress.
    for tool in Tool::ALL {
        let mine: Vec<&SetupEvent> = events.iter().filter(|e| event_tool(e) == tool).collect();
        assert!(matches!(mine.first(), Some(SetupEvent::Started { .. })), "{tool:?}: {mine:?}");
        assert!(matches!(mine.last(), Some(SetupEvent::Done { .. })), "{tool:?}: {mine:?}");
        let progress: Vec<(u64, Option<u64>)> = mine
            .iter()
            .filter_map(|e| match e {
                SetupEvent::Progress { downloaded, total, .. } => Some((*downloaded, *total)),
                _ => None,
            })
            .collect();
        assert!(!progress.is_empty());
        assert!(progress.windows(2).all(|p| p[0].0 <= p[1].0));
        let (last, total) = *progress.last().unwrap();
        assert_eq!(Some(last), total);
        assert_eq!(last as usize, w.payloads[&tool].len());
    }

    let record: InstallRecord = settings::load(&w.bin().join("installed.json"));
    assert_eq!(record.tools.len(), 4);
    assert_eq!(record.tools["yt-dlp"].sha256, sha(&w.payloads[&Tool::YtDlp]));
}

fn event_tool(e: &SetupEvent) -> Tool {
    match e {
        SetupEvent::Started { tool }
        | SetupEvent::Progress { tool, .. }
        | SetupEvent::Installing { tool }
        | SetupEvent::Done { tool, .. }
        | SetupEvent::Failed { tool, .. } => *tool,
    }
}

#[tokio::test]
async fn installed_tools_are_used_by_the_transcript_feature() {
    let w = World::new().await;
    w.install(&[Tool::YtDlp, Tool::Deno, Tool::Ffmpeg]).await;
    w.tools.scenario(
        json!([{ "program": "yt-dlp", "when": ["-J"], "stdout_file": support::fixture("info-auto-only.json") }]),
    );
    let info = w.services.video_info("YtnTx5MqlRM", &CancellationToken::new()).await.unwrap();
    assert_eq!(info.id, "YtnTx5MqlRM");
    let calls = w.tools.calls();
    let args = calls.iter().find(|c| c.contains(&"-J".to_string())).expect("no -J call");
    assert!(args.iter().any(|a| a.starts_with("deno:") && a.contains(&w.bin().display().to_string())));
    let ff = args.iter().position(|a| a == "--ffmpeg-location").unwrap();
    assert!(args[ff + 1].ends_with("ffmpeg"));
}

#[tokio::test]
async fn checksum_mismatch_installs_nothing() {
    let mut w = World::new().await;
    let mut sources = w.services.source_overrides.take().unwrap();
    sources.get_mut(&Tool::Deno).unwrap().checksum = Checksum::Sha256("0".repeat(64));
    w.services.source_overrides = Some(sources);

    let (statuses, events) = w.install(&[Tool::Deno]).await;
    assert_eq!(failures(&events), vec![(Tool::Deno, ErrorCode::ChecksumMismatch)]);
    assert!(!w.bin().join(exe("deno")).exists());
    assert_eq!(statuses.iter().find(|s| s.tool == Tool::Deno).unwrap().state, ToolState::Missing);
    assert!(std::fs::read_dir(w.bin().join(".staging")).unwrap().next().is_none());
}

#[tokio::test]
async fn http_errors_and_missing_checksums_are_reported() {
    let mut w = World::new().await;
    let mut sources = w.services.source_overrides.take().unwrap();
    sources.get_mut(&Tool::Deno).unwrap().url = w.url("/deno/does-not-exist.zip");
    sources.get_mut(&Tool::YtDlp).unwrap().checksum =
        Checksum::SumsFile { url: w.url("/yt-dlp/SHA2-256SUMS"), name: "not-listed.exe".into() };
    w.services.source_overrides = Some(sources);

    let (_, events) = w.install(&[Tool::Deno, Tool::YtDlp, Tool::Ffmpeg]).await;
    let mut f = failures(&events);
    f.sort_by_key(|(t, _)| t.id());
    assert_eq!(f, vec![(Tool::Deno, ErrorCode::DownloadFailed), (Tool::YtDlp, ErrorCode::DownloadFailed)]);
    // The other tool is installed anyway.
    assert!(w.bin().join("ffmpeg").join(exe("ffmpeg")).is_file());
}

#[tokio::test]
async fn unreachable_server_is_a_network_error() {
    let mut w = World::new().await;
    let mut sources = w.services.source_overrides.take().unwrap();
    sources.get_mut(&Tool::Deno).unwrap().url = "http://127.0.0.1:9/deno.zip".into();
    w.services.source_overrides = Some(sources);
    let (_, events) = w.install(&[Tool::Deno]).await;
    assert_eq!(failures(&events), vec![(Tool::Deno, ErrorCode::Network)]);
}

#[tokio::test]
async fn a_tool_that_does_not_run_after_install_is_reported() {
    let w = World::new().await;
    w.tools.scenario(json!([{ "program": "deno", "when": ["--version"], "stderr": ["boom"], "exit": 3 }]));
    let (statuses, events) = w.install(&[Tool::Deno]).await;
    assert_eq!(failures(&events), vec![(Tool::Deno, ErrorCode::ToolFailed)]);
    let deno = statuses.iter().find(|s| s.tool == Tool::Deno).unwrap();
    assert_eq!(deno.state, ToolState::Missing);
    assert!(deno.problem.as_deref().unwrap().contains("exit code"));
}

#[tokio::test]
async fn reinstall_replaces_a_tool_folder_completely() {
    let w = World::new().await;
    let stale = w.bin().join("whisper").join("stale-old.dll");
    std::fs::create_dir_all(stale.parent().unwrap()).unwrap();
    std::fs::write(&stale, b"old").unwrap();
    let (_, events) = w.install(&[Tool::WhisperCli]).await;
    assert_eq!(failures(&events), vec![]);
    assert!(!stale.exists());
    assert!(w.bin().join("whisper").join(exe("whisper-cli")).is_file());
}

/// On a PC without the Visual C++ runtime whisper-cli exits at once: never call it ready.
#[tokio::test]
async fn whisper_that_cannot_start_is_reported() {
    let w = World::new().await;
    w.tools.scenario(json!([{ "program": "whisper-cli", "when": ["--help"], "exit": 53 }]));
    let (statuses, events) = w.install(&[Tool::WhisperCli]).await;
    assert_eq!(failures(&events), vec![(Tool::WhisperCli, ErrorCode::ToolFailed)]);
    let whisper = statuses.iter().find(|s| s.tool == Tool::WhisperCli).unwrap();
    assert_eq!(whisper.state, ToolState::Missing);
    assert!(whisper.problem.as_deref().unwrap().contains("exit code"));
}

#[tokio::test]
async fn cancellation_stops_the_download() {
    let w = World::new().await;
    Mock::given(method("GET"))
        .and(path("/slow/deno.zip"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_bytes(w.payloads[&Tool::Deno].clone())
                .set_delay(Duration::from_secs(30)),
        )
        .mount(&w.server)
        .await;
    let mut services = w.services.clone();
    let mut sources = services.source_overrides.take().unwrap();
    sources.get_mut(&Tool::Deno).unwrap().url = w.url("/slow/deno.zip");
    services.source_overrides = Some(sources);

    let cancel = CancellationToken::new();
    let c = cancel.clone();
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(300)).await;
        c.cancel();
    });
    let events = Mutex::new(Vec::new());
    let sink = |e: SetupEvent| events.lock().unwrap().push(e);
    let started = std::time::Instant::now();
    services.install_tools(&[Tool::Deno], &sink, &cancel).await;
    assert!(started.elapsed() < Duration::from_secs(10));
    assert_eq!(failures(&events.into_inner().unwrap()), vec![(Tool::Deno, ErrorCode::Cancelled)]);
    assert!(!w.bin().join(exe("deno")).exists());
}

// ---- system tools -------------------------------------------------------------------------

/// Puts a fake tool in the simulated system PATH.
fn put_on_system_path(w: &World, tool: Tool) {
    let dir = w.tools.dir.path().join("system-path");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::copy(env!("CARGO_BIN_EXE_fake-tool"), dir.join(tool.exe_name())).unwrap();
}

#[tokio::test]
async fn compatible_system_deno_and_ffmpeg_are_used() {
    let w = World::new().await;
    w.services.update_settings(|s| s.allow_system_tools = true).unwrap();
    put_on_system_path(&w, Tool::Deno);
    put_on_system_path(&w, Tool::Ffmpeg);
    let statuses = w.services.tool_statuses().await;
    for tool in [Tool::Deno, Tool::Ffmpeg] {
        let s = statuses.iter().find(|s| s.tool == tool).unwrap();
        assert_eq!((s.state, s.origin), (ToolState::Ready, Some(Origin::System)), "{s:?}");
    }
}

#[tokio::test]
async fn old_system_deno_is_rejected_with_an_explanation() {
    let w = World::new().await;
    w.services.update_settings(|s| s.allow_system_tools = true).unwrap();
    w.tools.scenario(json!([{ "program": "deno", "when": ["--version"], "stdout": ["deno 1.46.3 (stable)"] }]));
    put_on_system_path(&w, Tool::Deno);
    let s = w.services.tool_status(Tool::Deno).await;
    assert_eq!(s.state, ToolState::Missing);
    assert!(s.problem.unwrap().contains("1.46.3"));
}

#[tokio::test]
async fn system_tools_are_ignored_when_disabled_and_for_yt_dlp() {
    let w = World::new().await;
    put_on_system_path(&w, Tool::Deno);
    put_on_system_path(&w, Tool::YtDlp);
    w.services.update_settings(|s| s.allow_system_tools = false).unwrap();
    assert_eq!(w.services.tool_status(Tool::Deno).await.state, ToolState::Missing);
    w.services.update_settings(|s| s.allow_system_tools = true).unwrap();
    assert_eq!(w.services.tool_status(Tool::YtDlp).await.state, ToolState::Missing);
}

#[tokio::test]
async fn internal_copy_wins_over_system_copy() {
    let w = World::new().await;
    w.services.update_settings(|s| s.allow_system_tools = true).unwrap();
    put_on_system_path(&w, Tool::Deno);
    w.install(&[Tool::Deno]).await;
    assert_eq!(w.services.tool_status(Tool::Deno).await.origin, Some(Origin::Internal));
}

// ---- yt-dlp updates -----------------------------------------------------------------------

#[tokio::test]
async fn ytdlp_update_is_skipped_when_already_latest() {
    let w = World::new().await;
    w.install(&[Tool::YtDlp]).await;
    let requests_before = w.server.received_requests().await.unwrap().len();

    let u = w.services.update_ytdlp(&|_| {}, &CancellationToken::new()).await.unwrap();
    assert!(!u.updated);
    assert_eq!(u.version.as_deref(), Some("2026.12.12"));
    let new_requests: Vec<String> = w.server.received_requests().await.unwrap()[requests_before..]
        .iter()
        .map(|r| r.url.path().to_string())
        .collect();
    assert_eq!(new_requests, vec!["/yt-dlp/SHA2-256SUMS"], "only the sums file should be fetched");
    assert!(w.services.settings().last_ytdlp_check.is_some());
}

#[tokio::test]
async fn ytdlp_is_updated_when_a_new_release_is_out() {
    let w = World::new().await;
    // An "old" yt-dlp is installed: different bytes than what the server now offers.
    std::fs::create_dir_all(w.bin()).unwrap();
    std::fs::copy(env!("CARGO_BIN_EXE_fake-tool"), w.bin().join(exe("yt-dlp"))).unwrap();
    std::fs::OpenOptions::new().append(true).open(w.bin().join(exe("yt-dlp"))).unwrap().write_all(b"old").unwrap();

    let u = w.services.update_ytdlp(&|_| {}, &CancellationToken::new()).await.unwrap();
    assert!(u.updated);
    assert_eq!(std::fs::read(w.bin().join(exe("yt-dlp"))).unwrap(), w.payloads[&Tool::YtDlp]);
}

#[tokio::test]
async fn auto_update_runs_at_most_once_a_day() {
    let w = World::new().await;
    // Nothing installed: nothing to update.
    assert_eq!(w.services.auto_update_ytdlp().await.unwrap(), None);

    w.install(&[Tool::YtDlp]).await;
    let first = w.services.auto_update_ytdlp().await.unwrap();
    assert!(first.is_some(), "first check after install should run");
    assert_eq!(w.services.auto_update_ytdlp().await.unwrap(), None, "second check within 24h is skipped");

    w.services.update_settings(|s| s.last_ytdlp_check = Some(0)).unwrap();
    assert!(w.services.auto_update_ytdlp().await.unwrap().is_some(), "stale check runs again");
}
