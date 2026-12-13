//! Integration tests: real services + real process handling, fake yt-dlp.
//! Run with `cargo test --features test-fakes`.

#![cfg(feature = "test-fakes")]

mod support;

use serde_json::json;
use std::time::{Duration, Instant};
use support::{FakeTools, fixture};
use tokio_util::sync::CancellationToken;
use ytools_lib::error::ErrorCode;
use ytools_lib::tools::Tool;
use ytools_lib::transcript::TranscriptSource;
use ytools_lib::ytdlp::info::SubtitleTrack;

const URL: &str = "https://youtu.be/YtnTx5MqlRM?si=share";

fn it_orig() -> SubtitleTrack {
    SubtitleTrack { key: "it-orig".into(), lang: "it".into(), name: "Italian (Original)".into(), auto: true }
}

#[tokio::test]
async fn video_info_is_parsed_and_url_is_canonicalized() {
    let fake = FakeTools::new(&[Tool::YtDlp, Tool::Deno, Tool::Ffmpeg]);
    fake.scenario(json!([{ "when": ["-J"], "stdout_file": fixture("info-auto-only.json") }]));

    let info = fake.services().video_info(URL, &CancellationToken::new()).await.unwrap();
    assert_eq!(info.title, "RIVOLUZIONE FRANCESE: i Fatti Importanti da Sapere (Riassunto)");
    assert_eq!(info.tracks[info.default_track.unwrap()].key, "it-orig");

    let calls = fake.calls();
    assert_eq!(calls.len(), 1);
    let args = &calls[0];
    assert_eq!(args.last().unwrap(), "https://www.youtube.com/watch?v=YtnTx5MqlRM");
    assert!(args.contains(&"--ignore-config".to_string()));
    assert!(args.contains(&"--no-playlist".to_string()));
    // Deno and ffmpeg found next to yt-dlp are passed along.
    let js = args.iter().position(|a| a == "--js-runtimes").expect("--js-runtimes missing");
    assert!(args[js + 1].starts_with("deno:") && args[js + 1].contains("deno"));
    assert!(args.contains(&"--ffmpeg-location".to_string()));
}

#[tokio::test]
async fn automatic_subtitles_become_a_transcript() {
    let fake = FakeTools::new(&[Tool::YtDlp]);
    fake.scenario(json!([{
        "when": ["--write-auto-subs", "--sub-langs", "it-orig"],
        "write_o": { "suffix": "it-orig.json3", "from": fixture("subs-auto.it.json3") }
    }]));

    let t = fake.services().youtube_transcript(URL, &it_orig(), &CancellationToken::new()).await.unwrap();
    assert_eq!(t.source, TranscriptSource::YoutubeAuto { lang: "it".into() });
    assert_eq!(t.language.as_deref(), Some("it"));
    assert!(t.segments[0].text.starts_with("I fatti importanti"));
    assert!(!t.paragraphs.is_empty());

    // The temp directory given to yt-dlp is removed afterwards.
    let calls = fake.calls();
    let o = calls[0].iter().position(|a| a == "-o").unwrap();
    let workdir = std::path::Path::new(&calls[0][o + 1]).parent().unwrap().to_path_buf();
    assert!(!workdir.exists(), "temp dir {workdir:?} was not cleaned up");
}

#[tokio::test]
async fn manual_subtitles_use_write_subs_and_fall_back_to_vtt() {
    let fake = FakeTools::new(&[Tool::YtDlp]);
    fake.scenario(json!([{
        "when": ["--write-subs", "--sub-langs", "it"],
        "write_o": { "suffix": "it.vtt", "from": fixture("subs-auto.it.vtt") }
    }]));
    let track = SubtitleTrack { key: "it".into(), lang: "it".into(), name: "Italiano".into(), auto: false };

    let t = fake.services().youtube_transcript(URL, &track, &CancellationToken::new()).await.unwrap();
    assert_eq!(t.source, TranscriptSource::YoutubeManual { lang: "it".into() });
    assert_eq!(t.segments[1].text, "Rivoluzione francese. La Rivoluzione");
}

#[tokio::test]
async fn missing_subtitle_file_is_reported() {
    let fake = FakeTools::new(&[Tool::YtDlp]);
    fake.scenario(json!([{ "stderr": ["WARNING: There are no subtitles for the requested languages"] }]));
    let err = fake.services().youtube_transcript(URL, &it_orig(), &CancellationToken::new()).await.unwrap_err();
    assert_eq!(err.code, ErrorCode::NoSubtitles);
}

#[tokio::test]
async fn yt_dlp_errors_are_classified_with_details() {
    let cases = [
        ("ERROR: [youtube] YtnTx5MqlRM: Sign in to confirm you\u{2019}re not a bot.", ErrorCode::BotCheck),
        ("ERROR: [youtube] YtnTx5MqlRM: Private video. Sign in if you've been granted access", ErrorCode::PrivateVideo),
        ("ERROR: [youtube] YtnTx5MqlRM: Video unavailable", ErrorCode::Unavailable),
        ("ERROR: [youtube] YtnTx5MqlRM: Unable to download webpage: getaddrinfo failed", ErrorCode::Network),
        ("Traceback (most recent call last): boom", ErrorCode::ToolFailed),
    ];
    for (stderr, expected) in cases {
        let fake = FakeTools::new(&[Tool::YtDlp]);
        fake.scenario(json!([{ "stderr": [stderr], "exit": 1 }]));
        let err = fake.services().video_info(URL, &CancellationToken::new()).await.unwrap_err();
        assert_eq!(err.code, expected, "stderr: {stderr}");
        assert!(err.details.as_deref().unwrap().contains(stderr));
    }
}

#[tokio::test]
async fn invalid_url_never_reaches_yt_dlp() {
    let fake = FakeTools::new(&[Tool::YtDlp]);
    fake.scenario(json!([]));
    let err = fake.services().video_info("https://vimeo.com/1", &CancellationToken::new()).await.unwrap_err();
    assert_eq!(err.code, ErrorCode::InvalidUrl);
    assert!(fake.calls().is_empty());
}

#[tokio::test]
async fn missing_yt_dlp_is_reported() {
    let fake = FakeTools::new(&[]);
    let mut services = fake.services();
    // Make sure a yt-dlp on the developer's PATH does not leak into the test.
    services.bin_dirs = vec![fake.dir.path().to_path_buf()];
    if which::which("yt-dlp").is_ok() {
        return; // cannot test the "missing" case on this machine
    }
    let err = services.video_info(URL, &CancellationToken::new()).await.unwrap_err();
    assert_eq!(err.code, ErrorCode::ToolMissing);
}

#[tokio::test]
async fn crashing_tool_is_a_tool_failure() {
    let fake = FakeTools::new(&[Tool::YtDlp]);
    fake.scenario(json!([{ "stderr": ["half"], "crash": true }]));
    let err = fake.services().video_info(URL, &CancellationToken::new()).await.unwrap_err();
    assert_eq!(err.code, ErrorCode::ToolFailed);
}

#[tokio::test]
async fn cancellation_kills_a_hanging_tool_quickly() {
    let fake = FakeTools::new(&[Tool::YtDlp]);
    fake.scenario(json!([{ "stderr": ["[youtube] Extracting URL"], "hang": true }]));
    let cancel = CancellationToken::new();
    let c = cancel.clone();
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(300)).await;
        c.cancel();
    });
    let started = Instant::now();
    let err = fake.services().video_info(URL, &cancel).await.unwrap_err();
    assert_eq!(err.code, ErrorCode::Cancelled);
    assert!(started.elapsed() < Duration::from_secs(5));
}
