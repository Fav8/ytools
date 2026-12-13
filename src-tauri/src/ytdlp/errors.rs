//! Maps yt-dlp's stderr to an [`ErrorCode`] the UI can translate.

use crate::error::ErrorCode;

/// Ordered: the first matching rule wins (more specific rules first).
const RULES: &[(&[&str], ErrorCode)] = &[
    (
        &["confirm you\u{2019}re not a bot", "confirm you're not a bot", "confirm that you're not a bot"],
        ErrorCode::BotCheck,
    ),
    (&["confirm your age", "age-restricted", "inappropriate for some users"], ErrorCode::AgeRestricted),
    (&["private video", "video is private"], ErrorCode::PrivateVideo),
    (&["members-only", "join this channel", "available to this channel's members"], ErrorCode::LoginRequired),
    (&["sign in", "login required", "use --cookies"], ErrorCode::LoginRequired),
    (
        &["available in your country", "blocked it in your country", "geo restriction", "geo-restricted"],
        ErrorCode::GeoBlocked,
    ),
    (&["unsupported url", "is not a valid url", "incomplete youtube id"], ErrorCode::InvalidUrl),
    (
        &[
            "getaddrinfo failed",
            "failed to resolve",
            "name or service not known",
            "timed out",
            "connection refused",
            "connection reset",
            "network is unreachable",
            "no route to host",
            "temporary failure in name resolution",
            "unable to download webpage",
        ],
        ErrorCode::Network,
    ),
    (
        &[
            "video unavailable",
            "video is unavailable",
            "has been removed",
            "this video is not available",
            "premieres in",
            "live event will begin",
            "account associated with this video has been terminated",
        ],
        ErrorCode::Unavailable,
    ),
];

pub fn classify(stderr: &str) -> ErrorCode {
    let lower = stderr.to_lowercase();
    RULES
        .iter()
        .find(|(needles, _)| needles.iter().any(|n| lower.contains(n)))
        .map(|(_, code)| *code)
        .unwrap_or(ErrorCode::ToolFailed)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Real-world stderr samples from yt-dlp.
    #[test]
    fn classifies_real_messages() {
        let cases = [
            (
                "ERROR: [youtube] dQw4w9WgXcQ: Sign in to confirm you\u{2019}re not a bot. Use --cookies-from-browser or --cookies for the authentication.",
                ErrorCode::BotCheck,
            ),
            (
                "ERROR: [youtube] abcdefghijk: Sign in to confirm your age. This video may be inappropriate for some users.",
                ErrorCode::AgeRestricted,
            ),
            (
                "ERROR: [youtube] abcdefghijk: Private video. Sign in if you've been granted access to this video",
                ErrorCode::PrivateVideo,
            ),
            (
                "ERROR: [youtube] abcdefghijk: Join this channel to get access to members-only content like this video, and other exclusive perks.",
                ErrorCode::LoginRequired,
            ),
            (
                "ERROR: [youtube] abcdefghijk: The uploader has not made this video available in your country",
                ErrorCode::GeoBlocked,
            ),
            (
                "ERROR: [youtube] abcdefghijk: Video unavailable. This video has been removed by the uploader",
                ErrorCode::Unavailable,
            ),
            ("ERROR: [youtube] abcdefghijk: Video unavailable", ErrorCode::Unavailable),
            ("ERROR: [youtube] aaaaaaaaaaa: This video is unavailable", ErrorCode::Unavailable),
            ("ERROR: [youtube] abcdefghijk: This live event will begin in 3 hours.", ErrorCode::Unavailable),
            ("ERROR: [generic] 'ciao' is not a valid URL.", ErrorCode::InvalidUrl),
            ("ERROR: Unsupported URL: https://example.com/", ErrorCode::InvalidUrl),
            (
                "ERROR: [youtube] abcdefghijk: Unable to download webpage: <urlopen error [Errno 11001] getaddrinfo failed> (caused by TransportError('<urlopen error [Errno 11001] getaddrinfo failed>'))",
                ErrorCode::Network,
            ),
            ("ERROR: unable to download video data: The read operation timed out", ErrorCode::Network),
        ];
        for (stderr, expected) in cases {
            assert_eq!(classify(stderr), expected, "stderr: {stderr}");
        }
    }

    #[test]
    fn unknown_errors_are_generic() {
        assert_eq!(classify("Traceback (most recent call last):\n  KeyError: 'foo'"), ErrorCode::ToolFailed);
        assert_eq!(classify(""), ErrorCode::ToolFailed);
    }
}
