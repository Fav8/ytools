//! WebVTT parser, used as a fallback when `json3` is not available.
//!
//! YouTube automatic captions in VTT are "rolling": every cue repeats the previous line and adds a
//! new one with inline word timings (`<00:00:01.040><c> word</c>`), plus 10 ms "snapshot" cues.
//! We strip tags and only keep lines we have not just emitted.

use super::{Segment, time};
use regex::Regex;
use std::sync::LazyLock;

static TAG: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"<[^>]*>").unwrap());
static CUE_TIMING: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\s*([\d:.,]+)\s+-->\s+([\d:.,]+)").unwrap());

/// Cues shorter than this are YouTube's "snapshot" cues that only repeat text.
const SNAPSHOT_CUE_MAX_MS: u64 = 50;

pub fn parse(input: &str) -> Vec<Segment> {
    let input = input.replace("\r\n", "\n").replace('\r', "\n");
    let mut segments = Vec::new();
    let mut recent_lines: Vec<String> = Vec::new();

    for block in input.split("\n\n") {
        let mut lines = block.lines();
        let Some((start, end)) = lines
            .by_ref()
            .find_map(|l| CUE_TIMING.captures(l).and_then(|c| Some((time::parse(&c[1])?, time::parse(&c[2])?))))
        else {
            continue; // header, NOTE, STYLE or garbage block
        };
        if end.saturating_sub(start) <= SNAPSHOT_CUE_MAX_MS {
            continue;
        }

        let mut fresh = Vec::new();
        for line in lines {
            let clean = super::collapse_whitespace(&decode_entities(&TAG.replace_all(line, "")));
            if clean.is_empty() || recent_lines.contains(&clean) {
                continue;
            }
            fresh.push(clean);
        }
        if fresh.is_empty() {
            continue;
        }
        recent_lines.extend(fresh.iter().cloned());
        if recent_lines.len() > 4 {
            recent_lines.drain(..recent_lines.len() - 4);
        }
        segments.push(Segment::new(start, end, fresh.join(" ")));
    }
    super::normalize_segments(segments)
}

fn decode_entities(text: &str) -> String {
    text.replace("&nbsp;", " ")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&amp;", "&")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rolling_automatic_captions_are_deduplicated() {
        let segs = parse(include_str!("../../tests/fixtures/subs-auto.it.vtt"));
        let texts: Vec<&str> = segs.iter().map(|s| s.text.as_str()).collect();
        assert_eq!(
            &texts[..3],
            [
                "I fatti importanti da sapere sulla",
                "Rivoluzione francese. La Rivoluzione",
                "francese è uno degli eventi cardine",
            ]
        );
        let joined = texts.join(" ");
        assert_eq!(joined.matches("Rivoluzione francese. La Rivoluzione").count(), 1);
        insta::assert_yaml_snapshot!(segs);
    }

    #[test]
    fn plain_manual_vtt_with_header_notes_and_crlf() {
        let input = "WEBVTT\r\nKind: captions\r\n\r\nNOTE a comment\r\n\r\n1\r\n00:00:01.000 --> 00:00:03.500 line:90%\r\n<v Anna>Ciao &amp; benvenuti</v>\r\n\r\n00:03.500 --> 00:05.000\r\nSeconda riga\r\n";
        assert_eq!(
            parse(input),
            vec![Segment::new(1000, 3500, "Ciao & benvenuti"), Segment::new(3500, 5000, "Seconda riga")]
        );
    }

    #[test]
    fn repeated_phrases_far_apart_are_kept() {
        let input = "WEBVTT\n\n00:00:01.000 --> 00:00:02.000\nsì\n\n00:00:02.000 --> 00:00:03.000\nno\n\n00:00:03.000 --> 00:00:04.000\nforse\n\n00:00:04.000 --> 00:00:05.000\nmai\n\n00:00:05.000 --> 00:00:06.000\nnulla\n\n00:00:06.000 --> 00:00:07.000\nsì\n";
        let texts: Vec<String> = parse(input).into_iter().map(|s| s.text).collect();
        assert_eq!(texts, ["sì", "no", "forse", "mai", "nulla", "sì"]);
    }

    #[test]
    fn garbage_yields_nothing() {
        assert!(parse("").is_empty());
        assert!(parse("not a subtitle file\n\nat all").is_empty());
    }
}
