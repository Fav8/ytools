//! Live tests against real YouTube and the real tools. Not run by default:
//!
//! ```text
//! YTOOLS_BIN_DIR=%LOCALAPPDATA%\it.ytools.app\bin cargo test --test live -- --ignored --nocapture
//! ```
//!
//! Assertions are deliberately loose (keywords, not exact text): YouTube content can change.
//! If YouTube blocks the machine (bot check), the test reports it instead of failing, because
//! that is an environment problem, not a ytools bug.

use tokio_util::sync::CancellationToken;
use ytools_lib::error::ErrorCode;
use ytools_lib::service::Services;

/// ~10 min Italian video with automatic captions only.
const IT_AUTO: &str = "https://www.youtube.com/watch?v=YtnTx5MqlRM";

/// Uses `YTOOLS_BIN_DIR` (read by `Services::new`) to find the real tools.
fn services() -> Services {
    Services::new(std::env::temp_dir().join("ytools-live-unused"), None)
}

macro_rules! skip_if_blocked {
    ($res:expr) => {
        match $res {
            Err(e) if e.code == ErrorCode::BotCheck || e.code == ErrorCode::Network => {
                eprintln!("SKIPPED (environment): {e:?}");
                return;
            }
            other => other.expect("live call failed"),
        }
    };
}

#[tokio::test]
#[ignore = "live: needs network and real tools"]
async fn live_auto_captions_italian() {
    let s = services();
    let cancel = CancellationToken::new();

    let info = skip_if_blocked!(s.video_info(IT_AUTO, &cancel).await);
    assert_eq!(info.id, "YtnTx5MqlRM");
    assert!(info.duration_secs.unwrap() > 300);
    let track = info.tracks[info.default_track.expect("no default track")].clone();
    assert_eq!(track.lang, "it");
    assert!(track.auto);

    let t = skip_if_blocked!(s.youtube_transcript(IT_AUTO, &track, &cancel).await);
    let text: String = t.paragraphs.iter().map(|p| p.text.as_str()).collect::<Vec<_>>().join(" ").to_lowercase();
    for keyword in ["rivoluzione", "francese", "luigi"] {
        assert!(text.contains(keyword), "missing keyword {keyword}");
    }
    assert!(t.paragraphs.len() > 5);
    assert!(t.segments.last().unwrap().end_ms > 500_000);
    eprintln!("{} segments, {} paragraphs; first: {}", t.segments.len(), t.paragraphs.len(), t.paragraphs[0].text);
}

#[tokio::test]
#[ignore = "live: needs network and real tools"]
async fn live_nonexistent_video_is_unavailable() {
    let res = services().video_info("https://www.youtube.com/watch?v=aaaaaaaaaaa", &CancellationToken::new()).await;
    let err = res.expect_err("a nonexistent video should fail");
    if err.code == ErrorCode::BotCheck {
        eprintln!("SKIPPED (environment): bot check");
        return;
    }
    assert_eq!(err.code, ErrorCode::Unavailable, "{err:?}");
}

/// Downloads the real tools for this platform from GitHub into a temp dir: proves that the
/// URLs and pinned SHA-256 hashes in the manifest are right and that every tool runs.
#[tokio::test]
#[ignore = "live: downloads ~150 MB from GitHub"]
async fn live_setup_installs_real_tools() {
    use std::sync::Mutex;
    use ytools_lib::setup::{SetupEvent, ToolState};
    use ytools_lib::tools::Tool;

    let dir = tempfile::tempdir().unwrap();
    let services = Services::isolated(dir.path().join("bin"));
    let failures = Mutex::new(Vec::new());
    let sink = |e: SetupEvent| {
        if let SetupEvent::Failed { tool, error } = e {
            failures.lock().unwrap().push((tool, error));
        }
    };
    let started = std::time::Instant::now();
    // Not every tool has a build for macOS yet: install what the setup screen would offer.
    let installable: Vec<Tool> =
        services.tool_statuses().await.into_iter().filter(|s| s.installable).map(|s| s.tool).collect();
    assert!(installable.contains(&Tool::YtDlp) && installable.contains(&Tool::Deno));
    if cfg!(windows) {
        assert_eq!(installable, Tool::ALL);
    }
    let statuses = services.install_tools(&installable, &sink, &CancellationToken::new()).await;
    eprintln!("installed in {:?}", started.elapsed());
    assert!(failures.lock().unwrap().is_empty(), "{:?}", failures.lock().unwrap());
    for s in &statuses {
        eprintln!("{:?}: {:?} {:?}", s.tool, s.state, s.version);
        if s.installable {
            assert_eq!(s.state, ToolState::Ready, "{s:?}");
        }
    }
}

/// Real Whisper pipeline on the ytools install of this machine (`%LOCALAPPDATA%\it.ytools.app`):
/// real yt-dlp, ffmpeg and whisper-cli, model `base` (downloaded if missing).
#[tokio::test]
#[ignore = "live: needs the real tools installed and ~1-2 minutes of CPU"]
async fn live_whisper_transcription() {
    use std::sync::Mutex;
    use ytools_lib::transcript::TranscriptSource;
    use ytools_lib::whisper::models::ModelId;
    use ytools_lib::whisper::pipeline::{Stage, WhisperEvent, WhisperRequest};

    let data = std::path::PathBuf::from(std::env::var("LOCALAPPDATA").unwrap()).join("it.ytools.app");
    let services = Services::new(data.join("bin"), None);
    let events = Mutex::new(Vec::new());
    let sink = |e: WhisperEvent| events.lock().unwrap().push(e);
    let started = std::time::Instant::now();
    let req = WhisperRequest { url: IT_AUTO.into(), model: Some(ModelId::Base), language: None };
    let t = skip_if_blocked!(services.transcribe_with_whisper(&req, &sink).await);
    eprintln!("whisper pipeline took {:?}", started.elapsed());

    let events = events.into_inner().unwrap();
    let stages: Vec<Stage> =
        events.iter().filter_map(|e| if let WhisperEvent::Stage { stage } = e { Some(*stage) } else { None }).collect();
    eprintln!("stages: {stages:?}");
    assert!(stages.ends_with(&[Stage::DownloadingAudio, Stage::Converting, Stage::Transcribing]));
    assert_eq!(t.source, TranscriptSource::Whisper { model: "base".into() });
    assert_eq!(t.language.as_deref(), Some("it"), "auto-detected language");
    let streamed = events.iter().filter(|e| matches!(e, WhisperEvent::Segment { .. })).count();
    assert!(streamed >= t.segments.len(), "segments are streamed live");
    let text = t.paragraphs.iter().map(|p| p.text.to_lowercase()).collect::<Vec<_>>().join(" ");
    for keyword in ["rivoluzione", "francese", "luigi"] {
        assert!(text.contains(keyword), "missing keyword {keyword}");
    }
    assert!(t.segments.last().unwrap().end_ms > 500_000);
    eprintln!("{} segments, {} paragraphs; first: {}", t.segments.len(), t.paragraphs.len(), t.paragraphs[0].text);
}

/// Real downloads of a 19-second public video ("Me at the zoo"), video and audio at the same time on separate services.
#[tokio::test]
#[ignore = "live: needs network and the real tools installed"]
async fn live_download_video_and_audio() {
    use ytools_lib::download::{DownloadEvent, DownloadKind, DownloadRequest};

    let data = std::path::PathBuf::from(std::env::var("LOCALAPPDATA").unwrap()).join("it.ytools.app");
    let dir = tempfile::tempdir().unwrap();
    let download = async |kind| {
        let services = Services::new(data.join("bin"), None);
        let req = DownloadRequest {
            url: "https://www.youtube.com/watch?v=jNQXAC9IVRw".into(),
            kind,
            folder: dir.path().join("cartella è"),
        };
        let events = std::sync::Mutex::new(Vec::new());
        let sink = |e: DownloadEvent| events.lock().unwrap().push(e);
        let result = services.download(&req, &sink).await;
        (result, events.into_inner().unwrap())
    };
    let (video, audio) = tokio::join!(download(DownloadKind::Video), download(DownloadKind::Audio));
    for ((result, events), ext) in [(video, "mp4"), (audio, "mp3")] {
        let file = skip_if_blocked!(result);
        eprintln!("{file:?}");
        assert_eq!(file.path.extension().unwrap(), ext);
        assert!(file.size_bytes > 100_000);
        assert!(events.iter().any(|e| matches!(e, DownloadEvent::Info { .. })));
        assert!(events.iter().any(|e| matches!(e, DownloadEvent::Progress { percent, .. } if *percent == 100.0)));
        assert!(events.contains(&DownloadEvent::Processing));
    }
    assert_eq!(std::fs::read_dir(dir.path().join("cartella è")).unwrap().count(), 2, "no leftovers");
}
