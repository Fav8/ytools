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
use ytools_lib::tools;

/// ~10 min Italian video with automatic captions only.
const IT_AUTO: &str = "https://www.youtube.com/watch?v=YtnTx5MqlRM";

fn services() -> Services {
    Services { bin_dirs: tools::search_dirs(None), tool_env: vec![] }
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
