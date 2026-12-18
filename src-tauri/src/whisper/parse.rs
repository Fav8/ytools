//! Parsing whisper-cli and yt-dlp progress output.

use crate::transcript::{Segment, time};
use regex::Regex;
use std::sync::LazyLock;

static SEGMENT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^\s*\[(\d+:\d{2}:\d{2}[.,]\d{3})\s*-->\s*(\d+:\d{2}:\d{2}[.,]\d{3})\]\s*(.*)$").unwrap()
});
static PROGRESS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"progress\s*=\s*(\d{1,3})\s*%").unwrap());
static LANGUAGE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"auto-detected language:\s*([a-z]{2,3})\b").unwrap());
static YTDLP_PERCENT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\[download\]\s+(\d{1,3}(?:\.\d+)?)%").unwrap());

/// `[00:01:09.000 --> 00:01:11.500]   testo` (stdout, one line per segment).
pub fn segment(line: &str) -> Option<Segment> {
    let c = SEGMENT.captures(line)?;
    let text = c[3].trim();
    if text.is_empty() || is_noise(text) {
        return None;
    }
    Some(Segment::new(time::parse(&c[1])?, time::parse(&c[2])?, text))
}

/// Whisper's non-speech markers ("[Musica]", "(applausi)", "[BLANK_AUDIO]") are kept unless
/// they are the only content: a segment made only of a marker is noise for a transcript.
fn is_noise(text: &str) -> bool {
    let t = text.trim();
    (t.starts_with('[') && t.ends_with(']') && !t[1..t.len() - 1].contains(['[', ']']))
        || (t.starts_with('(') && t.ends_with(')') && !t[1..t.len() - 1].contains(['(', ')']))
        || t == "*"
}

/// `whisper_print_progress_callback: progress =  26%` (stderr).
pub fn progress(line: &str) -> Option<u8> {
    PROGRESS.captures(line).and_then(|c| c[1].parse::<u8>().ok()).map(|p| p.min(100))
}

/// `whisper_full_with_state: auto-detected language: it (p = 0.987)` (stderr).
pub fn detected_language(line: &str) -> Option<String> {
    LANGUAGE.captures(line).map(|c| c[1].to_string())
}

/// `[download]  45.3% of    8.81MiB at  6.45MiB/s ETA 00:01` (yt-dlp with --newline).
pub fn ytdlp_percent(line: &str) -> Option<f32> {
    YTDLP_PERCENT.captures(line.trim_start()).and_then(|c| c[1].parse::<f32>().ok()).map(|p| p.min(100.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn segments_from_real_output() {
        let out = include_str!("../../tests/fixtures/whisper-small.stdout");
        let segs: Vec<Segment> = out.lines().filter_map(segment).collect();
        assert_eq!(segs.len(), out.lines().filter(|l| l.starts_with('[')).count());
        assert_eq!(segs[0].start_ms, 0);
        assert!(segs[0].text.starts_with("I fatti importanti"));
        assert!(segs.windows(2).all(|w| w[0].start_ms <= w[1].start_ms));
    }

    #[test]
    fn segment_edge_cases() {
        assert_eq!(
            segment("[01:02:03.450 --> 01:02:05.000]   Ciao."),
            Some(Segment::new(3_723_450, 3_725_000, "Ciao."))
        );
        assert_eq!(segment("[00:00:01.000 --> 00:00:02.000]   [Musica]"), None);
        assert_eq!(segment("[00:00:01.000 --> 00:00:02.000]   (applausi)"), None);
        assert_eq!(segment("[00:00:01.000 --> 00:00:02.000]   [BLANK_AUDIO]"), None);
        assert_eq!(
            segment("[00:00:01.000 --> 00:00:02.000]   [Musica] e poi parole"),
            Some(Segment::new(1000, 2000, "[Musica] e poi parole"))
        );
        assert_eq!(segment("[00:00:01.000 --> 00:00:02.000]   "), None);
        assert_eq!(segment("whisper_init_from_file: loading model"), None);
        assert_eq!(segment(""), None);
    }

    #[test]
    fn progress_and_language_from_real_stderr() {
        let err = include_str!("../../tests/fixtures/whisper-small.stderr");
        let values: Vec<u8> = err.lines().filter_map(progress).collect();
        assert!(values.len() > 10);
        assert!(values.windows(2).all(|w| w[0] <= w[1]));
        assert_eq!(progress("whisper_print_progress_callback: progress = 100%"), Some(100));
        assert_eq!(progress("nothing here"), None);
        assert_eq!(
            detected_language("whisper_full_with_state: auto-detected language: it (p = 0.987)"),
            Some("it".into())
        );
        assert_eq!(detected_language("system_info: n_threads = 8"), None);
    }

    #[test]
    fn ytdlp_download_progress() {
        assert_eq!(ytdlp_percent("[download]  45.3% of    8.81MiB at  6.45MiB/s ETA 00:01"), Some(45.3));
        assert_eq!(ytdlp_percent("[download] 100% of    8.81MiB in 00:00:01 at 5.51MiB/s"), Some(100.0));
        assert_eq!(ytdlp_percent("[download] Destination: audio.webm"), None);
        assert_eq!(ytdlp_percent("[youtube] Extracting URL"), None);
    }
}
