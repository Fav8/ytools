//! Recognizes YouTube video links and normalizes them to `https://www.youtube.com/watch?v=ID`.

use regex::Regex;
use std::sync::LazyLock;

static ID: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[A-Za-z0-9_-]{11}$").unwrap());

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct YoutubeUrl {
    pub video_id: String,
}

impl YoutubeUrl {
    pub fn canonical(&self) -> String {
        format!("https://www.youtube.com/watch?v={}", self.video_id)
    }
}

/// Accepts the usual shapes of YouTube links (watch, youtu.be, shorts, live, embed, music,
/// mobile, with or without scheme, with extra query parameters) or a bare 11-character id.
pub fn parse(input: &str) -> Option<YoutubeUrl> {
    let input = input.trim();
    if ID.is_match(input) {
        return Some(YoutubeUrl { video_id: input.to_string() });
    }

    let lower = input.to_ascii_lowercase();
    let scheme_len = if lower.starts_with("https://") {
        8
    } else if lower.starts_with("http://") {
        7
    } else {
        0
    };
    let without_scheme = &input[scheme_len..];
    let (host, rest) = without_scheme.split_once('/').unwrap_or((without_scheme, ""));
    let host = host.to_ascii_lowercase();
    let host = host.strip_prefix("www.").unwrap_or(&host);
    let (path, query) = rest.split_once('?').unwrap_or((rest, ""));
    let path = path.split('#').next().unwrap_or("");
    let query = query.split('#').next().unwrap_or("");

    let id = match host {
        "youtu.be" => path.split('/').next().map(str::to_string),
        "youtube.com" | "m.youtube.com" | "music.youtube.com" | "youtube-nocookie.com" => {
            let mut parts = path.split('/').filter(|p| !p.is_empty());
            match parts.next() {
                Some("watch") => query_param(query, "v"),
                Some("shorts" | "live" | "embed" | "v" | "e") => parts.next().map(str::to_string),
                _ => None,
            }
        }
        _ => None,
    }?;
    ID.is_match(&id).then_some(YoutubeUrl { video_id: id })
}

fn query_param(query: &str, key: &str) -> Option<String> {
    query.split('&').find_map(|pair| {
        let (k, v) = pair.split_once('=')?;
        (k == key).then(|| v.to_string())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID_: &str = "YtnTx5MqlRM";

    #[test]
    fn accepts_common_shapes() {
        for input in [
            "https://www.youtube.com/watch?v=YtnTx5MqlRM",
            "https://youtube.com/watch?v=YtnTx5MqlRM&t=42s",
            "http://m.youtube.com/watch?feature=share&v=YtnTx5MqlRM",
            "www.youtube.com/watch?v=YtnTx5MqlRM",
            "youtube.com/watch?v=YtnTx5MqlRM#comments",
            "https://youtu.be/YtnTx5MqlRM",
            "https://youtu.be/YtnTx5MqlRM?si=abcdef&t=10",
            "https://www.youtube.com/shorts/YtnTx5MqlRM",
            "https://www.youtube.com/live/YtnTx5MqlRM?feature=shared",
            "https://www.youtube.com/embed/YtnTx5MqlRM",
            "https://www.youtube-nocookie.com/embed/YtnTx5MqlRM",
            "https://music.youtube.com/watch?v=YtnTx5MqlRM&list=RDAMVM",
            "https://www.youtube.com/watch?v=YtnTx5MqlRM&list=PL123&index=3",
            "HTTPS://WWW.YOUTUBE.COM/watch?v=YtnTx5MqlRM",
            "  https://youtu.be/YtnTx5MqlRM  ",
            "YtnTx5MqlRM",
        ] {
            assert_eq!(parse(input).map(|u| u.video_id), Some(ID_.to_string()), "input: {input}");
        }
    }

    #[test]
    fn rejects_non_video_links() {
        for input in [
            "",
            "ciao",
            "https://www.youtube.com/",
            "https://www.youtube.com/@scuolaeasy",
            "https://www.youtube.com/playlist?list=PL123",
            "https://www.youtube.com/watch?v=short",
            "https://vimeo.com/123456789",
            "https://evil.com/watch?v=YtnTx5MqlRM",
            "https://youtube.com.evil.com/watch?v=YtnTx5MqlRM",
            "YtnTx5MqlRMx",
        ] {
            assert_eq!(parse(input), None, "input: {input}");
        }
    }

    #[test]
    fn canonical_form() {
        assert_eq!(
            parse("https://youtu.be/YtnTx5MqlRM?t=1").unwrap().canonical(),
            "https://www.youtube.com/watch?v=YtnTx5MqlRM"
        );
    }
}
