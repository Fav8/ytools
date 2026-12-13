//! Renders a transcript into the export formats: plain text, Markdown, SRT and WebVTT.

use super::{Transcript, time};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ExportFormat {
    Txt,
    Md,
    Srt,
    Vtt,
}

impl ExportFormat {
    pub fn extension(self) -> &'static str {
        match self {
            Self::Txt => "txt",
            Self::Md => "md",
            Self::Srt => "srt",
            Self::Vtt => "vtt",
        }
    }
}

/// Information about the video, used in headers and timestamp links.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportMeta {
    pub title: Option<String>,
    pub url: Option<String>,
    pub video_id: Option<String>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportOptions {
    /// Prefix each paragraph with its timestamp (txt/md only; srt/vtt always have timings).
    pub timestamps: bool,
    /// Include title and URL at the top (txt/md only).
    pub header: bool,
}

pub fn render(format: ExportFormat, transcript: &Transcript, meta: &ExportMeta, opts: ExportOptions) -> String {
    match format {
        ExportFormat::Txt => txt(transcript, meta, opts),
        ExportFormat::Md => md(transcript, meta, opts),
        ExportFormat::Srt => srt(transcript),
        ExportFormat::Vtt => vtt(transcript),
    }
}

/// YouTube link that starts playback at the given millisecond.
pub fn timestamp_url(video_id: &str, ms: u64) -> String {
    format!("https://www.youtube.com/watch?v={video_id}&t={}s", ms / 1000)
}

fn txt(t: &Transcript, meta: &ExportMeta, opts: ExportOptions) -> String {
    let mut out = String::new();
    if opts.header {
        if let Some(title) = &meta.title {
            out.push_str(title);
            out.push('\n');
        }
        if let Some(url) = &meta.url {
            out.push_str(url);
            out.push('\n');
        }
        if !out.is_empty() {
            out.push('\n');
        }
    }
    let body: Vec<String> = t
        .paragraphs
        .iter()
        .map(|p| if opts.timestamps { format!("[{}] {}", time::label(p.start_ms), p.text) } else { p.text.clone() })
        .collect();
    out.push_str(&body.join("\n\n"));
    out.push('\n');
    out
}

fn md(t: &Transcript, meta: &ExportMeta, opts: ExportOptions) -> String {
    let mut out = String::new();
    if opts.header {
        if let Some(title) = &meta.title {
            out.push_str(&format!("# {}\n\n", escape_md(title)));
        }
        if let Some(url) = &meta.url {
            out.push_str(&format!("<{url}>\n\n"));
        }
    }
    let body: Vec<String> = t
        .paragraphs
        .iter()
        .map(|p| {
            if !opts.timestamps {
                return escape_md(&p.text);
            }
            let label = time::label(p.start_ms);
            match &meta.video_id {
                Some(id) => format!("[{label}]({}) {}", timestamp_url(id, p.start_ms), escape_md(&p.text)),
                None => format!("**[{label}]** {}", escape_md(&p.text)),
            }
        })
        .collect();
    out.push_str(&body.join("\n\n"));
    out.push('\n');
    out
}

fn srt(t: &Transcript) -> String {
    t.segments
        .iter()
        .enumerate()
        .map(|(i, s)| format!("{}\n{} --> {}\n{}\n", i + 1, time::srt(s.start_ms), time::srt(s.end_ms), s.text))
        .collect::<Vec<_>>()
        .join("\n")
}

fn vtt(t: &Transcript) -> String {
    let mut out = String::from("WEBVTT\n");
    for s in &t.segments {
        // "-->" inside the text would break the cue.
        out.push_str(&format!(
            "\n{} --> {}\n{}\n",
            time::vtt(s.start_ms),
            time::vtt(s.end_ms),
            s.text.replace("-->", "->")
        ));
    }
    out
}

/// Escapes characters that would otherwise be read as Markdown syntax at the start of a block
/// or as inline formatting.
fn escape_md(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if matches!(c, '\\' | '*' | '_' | '`' | '[' | ']' | '<' | '>' | '#') {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transcript::{Segment, TranscriptSource};

    fn sample() -> Transcript {
        Transcript::from_segments(
            TranscriptSource::YoutubeAuto { lang: "it".into() },
            Some("it".into()),
            vec![
                Segment::new(0, 1500, "Ciao a tutti."),
                Segment::new(1500, 3000, "Oggi parliamo di *storia*."),
                Segment::new(65_000, 67_250, "Dopo una pausa."),
                Segment::new(3_725_000, 3_727_000, "Oltre un'ora --> fine"),
            ],
        )
    }

    fn meta() -> ExportMeta {
        ExportMeta {
            title: Some("Storia #1".into()),
            url: Some("https://www.youtube.com/watch?v=abc123".into()),
            video_id: Some("abc123".into()),
        }
    }

    #[test]
    fn txt_plain() {
        let out = render(ExportFormat::Txt, &sample(), &meta(), ExportOptions::default());
        insta::assert_snapshot!(out);
    }

    #[test]
    fn txt_with_timestamps_and_header() {
        let out = render(ExportFormat::Txt, &sample(), &meta(), ExportOptions { timestamps: true, header: true });
        insta::assert_snapshot!(out);
    }

    #[test]
    fn md_with_timestamp_links() {
        let out = render(ExportFormat::Md, &sample(), &meta(), ExportOptions { timestamps: true, header: true });
        assert!(out.contains("[01:05](https://www.youtube.com/watch?v=abc123&t=65s)"));
        assert!(out.contains("\\*storia\\*"));
        insta::assert_snapshot!(out);
    }

    #[test]
    fn md_without_video_id_uses_bold_labels() {
        let out = render(
            ExportFormat::Md,
            &sample(),
            &ExportMeta::default(),
            ExportOptions { timestamps: true, header: true },
        );
        assert!(out.starts_with("**[00:00]**"));
    }

    #[test]
    fn srt_is_numbered_with_comma_millis() {
        let out = render(ExportFormat::Srt, &sample(), &meta(), ExportOptions::default());
        assert!(out.starts_with("1\n00:00:00,000 --> 00:00:01,500\nCiao a tutti.\n\n2\n"));
        assert!(out.contains("4\n01:02:05,000 --> 01:02:07,000\n"));
        insta::assert_snapshot!(out);
    }

    #[test]
    fn vtt_has_header_and_dot_millis_and_no_arrow_in_text() {
        let out = render(ExportFormat::Vtt, &sample(), &meta(), ExportOptions::default());
        assert!(out.starts_with("WEBVTT\n\n00:00:00.000 --> 00:00:01.500\n"));
        assert!(out.contains("Oltre un'ora -> fine"));
        // Re-parsing our own output gives back the same segments (modulo the escaped arrow).
        let mut expected = sample().segments;
        for s in &mut expected {
            s.text = s.text.replace("-->", "->");
        }
        assert_eq!(crate::transcript::vtt::parse(&out), expected);
        insta::assert_snapshot!(out);
    }

    #[test]
    fn empty_transcript() {
        let t = Transcript::from_segments(TranscriptSource::Whisper { model: "small".into() }, None, vec![]);
        assert_eq!(render(ExportFormat::Srt, &t, &meta(), ExportOptions::default()), "");
        assert_eq!(render(ExportFormat::Vtt, &t, &meta(), ExportOptions::default()), "WEBVTT\n");
        assert_eq!(render(ExportFormat::Txt, &t, &meta(), ExportOptions::default()), "\n");
    }
}
