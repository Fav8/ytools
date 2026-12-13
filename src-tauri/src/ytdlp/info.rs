//! Parsing yt-dlp's `-J` output into what the UI needs.

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// A subtitle track the user can pick.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SubtitleTrack {
    /// Key to pass to `--sub-langs` (e.g. `it`, `en-GB`, `it-orig`).
    pub key: String,
    /// Language code without the `-orig` suffix.
    pub lang: String,
    /// Display name from YouTube (e.g. "Italian (Original)").
    pub name: String,
    /// `true` = automatic captions, `false` = uploaded by the author.
    pub auto: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VideoInfo {
    pub id: String,
    pub title: String,
    pub channel: Option<String>,
    pub duration_secs: Option<u64>,
    pub thumbnail: Option<String>,
    pub language: Option<String>,
    pub url: String,
    pub is_live: bool,
    /// Manual tracks first, then automatic ones (original language only, no machine translations).
    pub tracks: Vec<SubtitleTrack>,
    /// Index into `tracks` of the best default choice.
    pub default_track: Option<usize>,
}

#[derive(Debug, thiserror::Error)]
pub enum InfoError {
    #[error("yt-dlp output is not valid JSON: {0}")]
    Json(#[from] serde_json::Error),
    #[error("yt-dlp output is missing the `{0}` field")]
    Missing(&'static str),
}

pub fn parse(json: &str) -> Result<VideoInfo, InfoError> {
    let v: Value = serde_json::from_str(json)?;
    let str_field = |k: &str| v.get(k).and_then(Value::as_str).map(str::to_string);

    let id = str_field("id").ok_or(InfoError::Missing("id"))?;
    let title = str_field("title").ok_or(InfoError::Missing("title"))?;
    let language = str_field("language");
    let tracks = tracks(&v);
    let default_track = default_track(&tracks, language.as_deref());

    Ok(VideoInfo {
        url: str_field("webpage_url").unwrap_or_else(|| format!("https://www.youtube.com/watch?v={id}")),
        id,
        title,
        channel: str_field("channel").or_else(|| str_field("uploader")),
        duration_secs: v.get("duration").and_then(Value::as_f64).map(|d| d.round() as u64),
        thumbnail: str_field("thumbnail"),
        is_live: matches!(v.get("live_status").and_then(Value::as_str), Some("is_live" | "is_upcoming")),
        language,
        tracks,
        default_track,
    })
}

fn tracks(v: &Value) -> Vec<SubtitleTrack> {
    let mut out = Vec::new();
    let name_of = |entries: &Value, fallback: &str| {
        entries
            .as_array()
            .and_then(|a| a.first())
            .and_then(|e| e.get("name"))
            .and_then(Value::as_str)
            .unwrap_or(fallback)
            .to_string()
    };

    if let Some(manual) = v.get("subtitles").and_then(Value::as_object) {
        for (key, entries) in manual {
            if key == "live_chat" || key == "rechat" {
                continue;
            }
            out.push(SubtitleTrack { key: key.clone(), lang: key.clone(), name: name_of(entries, key), auto: false });
        }
    }

    if let Some(auto) = v.get("automatic_captions").and_then(Value::as_object) {
        let originals: Vec<_> = auto.iter().filter(|(k, _)| k.ends_with("-orig")).collect();
        if originals.is_empty() {
            // Older responses have no "-orig" keys: the original track has the video's language.
            if let Some(lang) = v.get("language").and_then(Value::as_str)
                && let Some(entries) = auto.get(lang)
            {
                out.push(SubtitleTrack {
                    key: lang.into(),
                    lang: lang.into(),
                    name: name_of(entries, lang),
                    auto: true,
                });
            }
        } else {
            for (key, entries) in originals {
                let lang = key.trim_end_matches("-orig").to_string();
                out.push(SubtitleTrack { key: key.clone(), lang, name: name_of(entries, key), auto: true });
            }
        }
    }
    out
}

/// Manual beats automatic; the video's language beats other languages.
fn default_track(tracks: &[SubtitleTrack], video_lang: Option<&str>) -> Option<usize> {
    let matches_lang = |t: &SubtitleTrack| {
        video_lang.is_some_and(|l| {
            let base = |s: &str| s.split('-').next().unwrap_or(s).to_ascii_lowercase();
            base(&t.lang) == base(l)
        })
    };
    let score = |t: &SubtitleTrack| (!t.auto as u8) * 2 + matches_lang(t) as u8;
    tracks.iter().enumerate().max_by_key(|(i, t)| (score(t), std::cmp::Reverse(*i))).map(|(i, _)| i)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(name: &str) -> String {
        std::fs::read_to_string(format!("{}/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"))).unwrap()
    }

    #[test]
    fn auto_only_video_offers_original_tracks_and_picks_video_language() {
        let info = parse(&fixture("info-auto-only.json")).unwrap();
        assert_eq!(info.id, "YtnTx5MqlRM");
        assert_eq!(info.duration_secs, Some(598));
        assert_eq!(info.channel.as_deref(), Some("Scuola Easy"));
        assert!(!info.is_live);
        // Only "-orig" tracks, never the machine translations (en, fr, de, it).
        assert!(info.tracks.iter().all(|t| t.auto && t.key.ends_with("-orig")));
        assert_eq!(info.tracks.len(), 2);
        let default = &info.tracks[info.default_track.unwrap()];
        assert_eq!(default.key, "it-orig");
        assert_eq!(default.lang, "it");
        assert_eq!(default.name, "Italian (Original)");
    }

    #[test]
    fn manual_tracks_win_and_live_chat_is_ignored() {
        let info = parse(&fixture("info-manual.json")).unwrap();
        assert_eq!(info.duration_secs, Some(313)); // 312.5 rounded
        let keys: Vec<_> = info.tracks.iter().map(|t| (t.key.as_str(), t.auto)).collect();
        assert!(!keys.iter().any(|(k, _)| *k == "live_chat"));
        assert!(keys.contains(&("en-orig", true)));
        let default = &info.tracks[info.default_track.unwrap()];
        assert_eq!((default.key.as_str(), default.auto), ("en", false));
    }

    #[test]
    fn video_without_subtitles() {
        let info = parse(&fixture("info-no-subs.json")).unwrap();
        assert!(info.tracks.is_empty());
        assert_eq!(info.default_track, None);
        assert_eq!(info.language, None);
    }

    #[test]
    fn legacy_auto_captions_without_orig_keys() {
        let json = r#"{"id":"x","title":"t","language":"de","automatic_captions":{"de":[{"ext":"json3","name":"German"}],"en":[{"ext":"json3","name":"English"}]}}"#;
        let info = parse(json).unwrap();
        assert_eq!(
            info.tracks,
            vec![SubtitleTrack { key: "de".into(), lang: "de".into(), name: "German".into(), auto: true }]
        );
        assert_eq!(info.url, "https://www.youtube.com/watch?v=x");
    }

    #[test]
    fn manual_in_other_language_still_beats_auto_in_video_language() {
        let json = r#"{"id":"x","title":"t","language":"it","subtitles":{"en":[{"name":"English"}]},"automatic_captions":{"it-orig":[{"name":"Italian (Original)"}]}}"#;
        let info = parse(json).unwrap();
        assert_eq!(info.tracks[info.default_track.unwrap()].key, "en");
    }

    #[test]
    fn upcoming_and_live() {
        let info = parse(r#"{"id":"x","title":"t","live_status":"is_upcoming"}"#).unwrap();
        assert!(info.is_live);
    }

    #[test]
    fn errors() {
        assert!(matches!(parse("not json"), Err(InfoError::Json(_))));
        assert!(matches!(parse(r#"{"title":"t"}"#), Err(InfoError::Missing("id"))));
    }
}
