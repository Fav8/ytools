//! Transcript data model, subtitle parsers and exporters.
//!
//! Everything in here is pure (no I/O, no processes) so it can be unit-tested exhaustively.

pub mod export;
pub mod json3;
pub mod paragraphs;
pub mod time;
pub mod vtt;

use serde::{Deserialize, Serialize};

/// A timed piece of text, as produced by a subtitle track or by Whisper.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Segment {
    pub start_ms: u64,
    pub end_ms: u64,
    pub text: String,
}

impl Segment {
    pub fn new(start_ms: u64, end_ms: u64, text: impl Into<String>) -> Self {
        Self { start_ms, end_ms, text: text.into() }
    }
}

/// Several consecutive segments merged into a readable block of text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Paragraph {
    pub start_ms: u64,
    pub end_ms: u64,
    pub text: String,
}

/// Where the text of a transcript comes from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum TranscriptSource {
    /// Subtitles uploaded by the author.
    YoutubeManual { lang: String },
    /// Subtitles generated automatically by YouTube.
    YoutubeAuto { lang: String },
    /// Local transcription.
    Whisper { model: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Transcript {
    pub source: TranscriptSource,
    /// BCP-47-ish language code, when known.
    pub language: Option<String>,
    pub segments: Vec<Segment>,
    pub paragraphs: Vec<Paragraph>,
}

impl Transcript {
    /// Builds a transcript from raw segments: cleans them up and computes the paragraphs.
    pub fn from_segments(source: TranscriptSource, language: Option<String>, segments: Vec<Segment>) -> Self {
        let segments = normalize_segments(segments);
        let paragraphs = paragraphs::group(&segments);
        Self { source, language, segments, paragraphs }
    }
}

/// Collapses whitespace, drops empty segments, sorts by start time and makes sure no segment
/// ends before it starts or overlaps the next one.
pub fn normalize_segments(mut segments: Vec<Segment>) -> Vec<Segment> {
    for s in &mut segments {
        s.text = collapse_whitespace(&s.text);
    }
    segments.retain(|s| !s.text.is_empty());
    segments.sort_by_key(|s| s.start_ms);

    let starts: Vec<u64> = segments.iter().map(|s| s.start_ms).collect();
    for (i, s) in segments.iter_mut().enumerate() {
        if s.end_ms < s.start_ms {
            s.end_ms = s.start_ms;
        }
        if let Some(&next_start) = starts.get(i + 1)
            && s.end_ms > next_start
            && next_start >= s.start_ms
        {
            s.end_ms = next_start;
        }
    }
    segments
}

pub fn collapse_whitespace(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_drops_empty_and_collapses_whitespace() {
        let out = normalize_segments(vec![
            Segment::new(0, 1000, "  ciao \n  mondo "),
            Segment::new(1000, 2000, " \n "),
            Segment::new(2000, 3000, "fine"),
        ]);
        assert_eq!(out, vec![Segment::new(0, 1000, "ciao mondo"), Segment::new(2000, 3000, "fine")]);
    }

    #[test]
    fn normalize_sorts_and_clips_overlaps() {
        let out = normalize_segments(vec![Segment::new(5000, 9000, "b"), Segment::new(0, 7000, "a")]);
        assert_eq!(out, vec![Segment::new(0, 5000, "a"), Segment::new(5000, 9000, "b")]);
    }

    #[test]
    fn normalize_fixes_end_before_start() {
        let out = normalize_segments(vec![Segment::new(3000, 1000, "x")]);
        assert_eq!(out, vec![Segment::new(3000, 3000, "x")]);
    }

    #[test]
    fn source_serializes_with_kind_tag() {
        let json = serde_json::to_string(&TranscriptSource::YoutubeAuto { lang: "it".into() }).unwrap();
        assert_eq!(json, r#"{"kind":"youtubeAuto","lang":"it"}"#);
    }
}
