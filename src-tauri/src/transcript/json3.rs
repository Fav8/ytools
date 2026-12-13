//! Parser for YouTube's `json3` subtitle format (both manual and automatic captions).
//!
//! Shape (only the fields we use):
//! ```json
//! { "events": [
//!   { "tStartMs": 0, "dDurationMs": 599640, "id": 1 },                       // window definition, no segs
//!   { "tStartMs": 399, "dDurationMs": 4521, "segs": [{"utf8": "I"}, {"utf8": " fatti"}] },
//!   { "tStartMs": 2669, "dDurationMs": 2251, "aAppend": 1, "segs": [{"utf8": "\n"}] }  // line break only
//! ]}
//! ```
//! Automatic captions have overlapping events (each one stays on screen while the next line
//! is being spoken), but every word appears only once, so no deduplication is needed.

use super::Segment;
use serde::Deserialize;

#[derive(Debug, thiserror::Error)]
#[error("invalid json3 subtitles: {0}")]
pub struct Json3Error(#[from] serde_json::Error);

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Doc {
    #[serde(default)]
    events: Vec<Event>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Event {
    #[serde(default)]
    t_start_ms: u64,
    #[serde(default)]
    d_duration_ms: u64,
    #[serde(default)]
    segs: Vec<Seg>,
}

#[derive(Deserialize)]
struct Seg {
    #[serde(default)]
    utf8: String,
}

pub fn parse(input: &str) -> Result<Vec<Segment>, Json3Error> {
    let doc: Doc = serde_json::from_str(input)?;
    let segments = doc
        .events
        .into_iter()
        .filter_map(|e| {
            let text: String = e.segs.iter().map(|s| s.utf8.as_str()).collect();
            let text = super::collapse_whitespace(&text);
            (!text.is_empty()).then(|| Segment::new(e.t_start_ms, e.t_start_ms + e.d_duration_ms, text))
        })
        .collect();
    Ok(super::normalize_segments(segments))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_automatic_captions_fixture() {
        let segs = parse(include_str!("../../tests/fixtures/subs-auto.it.json3")).unwrap();
        assert_eq!(segs[0], Segment::new(399, 2679, "I fatti importanti da sapere sulla"));
        assert_eq!(segs[1].text, "Rivoluzione francese. La Rivoluzione");
        // Line-break-only events are dropped.
        assert!(segs.iter().all(|s| !s.text.is_empty()));
        // No overlaps after normalization.
        assert!(segs.windows(2).all(|w| w[0].end_ms <= w[1].start_ms));
        insta::assert_yaml_snapshot!(segs);
    }

    #[test]
    fn parses_manual_captions_fixture() {
        let segs = parse(include_str!("../../tests/fixtures/subs-manual.en.json3")).unwrap();
        // Multi-line cues are joined with a space.
        assert_eq!(segs[0].text, "Welcome back to the channel, today we talk about rivers.");
        insta::assert_yaml_snapshot!(segs);
    }

    #[test]
    fn handles_unicode_and_entities() {
        let segs =
            parse(r#"{"events":[{"tStartMs":0,"dDurationMs":1000,"segs":[{"utf8":"perché è così 🎉 &amp;"}]}]}"#)
                .unwrap();
        assert_eq!(segs[0].text, "perché è così 🎉 &amp;");
    }

    #[test]
    fn empty_or_eventless_document() {
        assert!(parse(r#"{"events":[]}"#).unwrap().is_empty());
        assert!(parse(r#"{"wireMagic":"pb3"}"#).unwrap().is_empty());
    }

    #[test]
    fn rejects_garbage() {
        assert!(parse("WEBVTT\n\n00:00.000 --> 00:01.000\nhi").is_err());
    }
}
