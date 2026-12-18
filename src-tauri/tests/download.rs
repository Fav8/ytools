//! Integration tests for downloads: the real service against a fake yt-dlp process.
//! Run with `cargo test --features test-fakes`.

#![cfg(feature = "test-fakes")]

mod support;

use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use support::{FakeTools, fixture};
use ytools_lib::download::{DownloadEvent, DownloadKind, DownloadRequest, DownloadedFile};
use ytools_lib::error::{AppResult, ErrorCode};
use ytools_lib::service::Services;
use ytools_lib::tools::Tool;

const URL: &str = "https://youtu.be/abcdefghijk?si=tracking";

struct World {
    tools: FakeTools,
    services: Services,
    folder: PathBuf,
}

impl World {
    fn new(tools: &[Tool]) -> Self {
        let tools = FakeTools::new(tools);
        let services = tools.services();
        // Not created yet, with spaces and accents: the service must cope.
        let folder = tools.dir.path().join("I miei video è").join("YouTube");
        Self { tools, services, folder }
    }

    fn ready() -> Self {
        Self::new(&[Tool::YtDlp, Tool::Ffmpeg])
    }

    /// A successful download of `name`, with the real output recorded from yt-dlp.
    fn success(&self, name: &str) -> Value {
        let real = std::fs::read_to_string(fixture("download-video.stdout")).unwrap();
        // Post-processing events go to stderr, like the real yt-dlp.
        let (post, mut lines): (Vec<String>, Vec<String>) = real
            .lines()
            .filter(|l| !l.starts_with("YT_FILE"))
            .map(str::to_string)
            .partition(|l| l.starts_with("YT_PP"));
        lines.push(format!("YT_FILE {}", json!(self.folder.join(name))));
        json!({ "program": "yt-dlp", "stdout": lines, "stderr": post,
                "write_home": { "name": name, "from": fixture("download-video.stdout") }, "write_temp": "x.f137.mp4" })
    }

    fn request(&self, kind: DownloadKind) -> DownloadRequest {
        DownloadRequest { url: URL.into(), kind, folder: self.folder.clone() }
    }

    fn files(&self) -> Vec<String> {
        let Ok(dir) = std::fs::read_dir(&self.folder) else { return vec![] };
        dir.map(|e| e.unwrap().file_name().into_string().unwrap()).collect()
    }

    /// The temp dir passed to the last yt-dlp call.
    fn temp_dir(&self) -> PathBuf {
        let call = self.tools.calls().pop().expect("yt-dlp was not called");
        PathBuf::from(call.iter().find_map(|a| a.strip_prefix("temp:")).unwrap())
    }
}

async fn run(services: &Services, req: &DownloadRequest) -> (AppResult<DownloadedFile>, Vec<DownloadEvent>) {
    let events = Mutex::new(Vec::new());
    let sink = |e: DownloadEvent| events.lock().unwrap().push(e);
    let result = services.download(req, &sink).await;
    (result, events.into_inner().unwrap())
}

async fn wait_for(what: &str, mut ready: impl FnMut() -> bool) {
    let start = Instant::now();
    while !ready() {
        assert!(start.elapsed() < Duration::from_secs(10), "timed out waiting for {what}");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

fn size(path: &Path) -> u64 {
    std::fs::metadata(path).map(|m| m.len()).unwrap_or(0)
}

#[tokio::test]
async fn video_is_saved_in_the_chosen_folder() {
    let w = World::ready();
    let name = "Video di prova [abcdefghijk].mp4";
    w.tools.scenario(json!([w.success(name)]));

    let (result, events) = run(&w.services, &w.request(DownloadKind::Video)).await;
    let file = result.unwrap();
    assert_eq!(file.path, w.folder.join(name));
    assert_eq!(file.size_bytes, size(&fixture("download-video.stdout")));
    assert_eq!(w.files(), [name]);

    assert!(events.iter().any(|e| matches!(e, DownloadEvent::Info { title, .. } if title == "Video di prova")));
    assert!(events.iter().any(|e| matches!(e, DownloadEvent::Progress { percent, .. } if *percent == 100.0)));
    assert!(events.contains(&DownloadEvent::Processing));

    let call = &w.tools.calls()[0];
    assert!(call.windows(2).any(|p| p == ["--merge-output-format", "mp4"]));
    assert!(!call.contains(&"-x".to_string()));
    assert_eq!(call.last().unwrap(), "https://www.youtube.com/watch?v=abcdefghijk");
    assert!(!w.temp_dir().exists(), "the temp dir is removed");
}

#[tokio::test]
async fn audio_asks_for_mp3() {
    let w = World::ready();
    w.tools.scenario(json!([w.success("a.mp3")]));
    let (result, _) = run(&w.services, &w.request(DownloadKind::Audio)).await;
    assert!(result.unwrap().path.ends_with("a.mp3"));
    let call = &w.tools.calls()[0];
    assert!(call.contains(&"-x".to_string()));
    assert!(call.windows(2).any(|p| p == ["--audio-format", "mp3"]));
}

#[tokio::test]
async fn failures_are_classified_and_leave_nothing_behind() {
    for (stderr, code) in [
        ("ERROR: [youtube] x: Private video. Sign in if you've been granted access", ErrorCode::PrivateVideo),
        ("ERROR: [youtube] x: Sign in to confirm you\u{2019}re not a bot.", ErrorCode::BotCheck),
        ("ERROR: Postprocessing: Conversion failed!", ErrorCode::ToolFailed),
    ] {
        let w = World::ready();
        w.tools.scenario(json!([{ "stderr": [r#"YT_PP {"status": "started", "postprocessor": "Merger"}"#, stderr], "write_temp": "x.part", "exit": 1 }]));
        let (result, _) = run(&w.services, &w.request(DownloadKind::Video)).await;
        let err = result.unwrap_err();
        assert_eq!(err.code, code);
        assert_eq!(err.details.as_deref(), Some(stderr), "only the real error is shown");
        assert!(w.files().is_empty());
        assert!(!w.temp_dir().exists());
    }
}

#[tokio::test]
async fn live_streams_are_refused() {
    let w = World::ready();
    // yt-dlp exits successfully when a filter skips the video.
    w.tools.scenario(json!([{ "when": ["--match-filters", "!is_live"], "stdout": ["[download] does not pass filter (!is_live), skipping .."] }]));
    let (result, _) = run(&w.services, &w.request(DownloadKind::Video)).await;
    assert_eq!(result.unwrap_err().code, ErrorCode::Unavailable);
}

#[tokio::test]
async fn invalid_requests_never_start_ytdlp() {
    let w = World::ready();
    w.tools.scenario(json!([]));
    let bad_url = DownloadRequest { url: "https://vimeo.com/1".into(), ..w.request(DownloadKind::Video) };
    assert_eq!(run(&w.services, &bad_url).await.0.unwrap_err().code, ErrorCode::InvalidUrl);

    // A file where the folder should be.
    let file = w.tools.dir.path().join("not-a-folder");
    std::fs::write(&file, "x").unwrap();
    let bad_folder = DownloadRequest { folder: file, ..w.request(DownloadKind::Video) };
    assert_eq!(run(&w.services, &bad_folder).await.0.unwrap_err().code, ErrorCode::Io);
    assert!(w.tools.calls().is_empty());

    // The slot is released after every failure.
    assert!(!w.services.cancel_download());
}

#[tokio::test]
async fn missing_ffmpeg_is_reported() {
    let w = World::new(&[Tool::YtDlp]);
    w.tools.scenario(json!([]));
    let err = run(&w.services, &w.request(DownloadKind::Audio)).await.0.unwrap_err();
    assert_eq!((err.code, err.details.as_deref()), (ErrorCode::ToolMissing, Some("ffmpeg")));
}

#[tokio::test]
async fn cancelling_kills_the_whole_process_tree() {
    let w = World::ready();
    let heartbeat = w.tools.dir.path().join("heartbeat");
    w.tools.scenario(json!([{ "child_heartbeat": heartbeat, "write_temp": "x.part", "hang": true }]));
    let (services, req) = (Arc::new(w.services.clone()), w.request(DownloadKind::Video));
    let job = {
        let (services, req) = (services.clone(), req.clone());
        tokio::spawn(async move { run(&services, &req).await.0 })
    };
    wait_for("the child process", || size(&heartbeat) > 2).await;

    // One download at a time.
    assert_eq!(run(&services, &req).await.0.unwrap_err().code, ErrorCode::Busy);

    let started = Instant::now();
    assert!(services.cancel_download());
    assert_eq!(job.await.unwrap().unwrap_err().code, ErrorCode::Cancelled);
    assert!(started.elapsed() < Duration::from_secs(5));

    // The grandchild is dead too: it stopped writing.
    let before = size(&heartbeat);
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(size(&heartbeat), before, "a child process survived the cancellation");
    assert!(w.files().is_empty());
    assert!(!w.temp_dir().exists());
    assert!(!services.cancel_download(), "the slot is free again");
}

#[tokio::test]
async fn folder_choice_falls_back_to_the_system_one() {
    let mut services = World::ready().services;
    assert_eq!(services.download_dir(), None);
    services.default_download_dir = Some("C:/Users/me/Downloads".into());
    assert_eq!(services.download_dir(), Some("C:/Users/me/Downloads".into()));
    services.update_settings(|s| s.download_dir = Some("D:/Video".into())).unwrap();
    assert_eq!(services.download_dir(), Some("D:/Video".into()));
}
