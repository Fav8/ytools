//! Timestamp formatting helpers.

/// `HH:MM:SS,mmm` (SRT).
pub fn srt(ms: u64) -> String {
    let (h, m, s, milli) = split(ms);
    format!("{h:02}:{m:02}:{s:02},{milli:03}")
}

/// `HH:MM:SS.mmm` (WebVTT).
pub fn vtt(ms: u64) -> String {
    let (h, m, s, milli) = split(ms);
    format!("{h:02}:{m:02}:{s:02}.{milli:03}")
}

/// Human label: `MM:SS` under one hour, `H:MM:SS` from one hour on.
pub fn label(ms: u64) -> String {
    let (h, m, s, _) = split(ms);
    if h > 0 { format!("{h}:{m:02}:{s:02}") } else { format!("{m:02}:{s:02}") }
}

/// Parses `HH:MM:SS.mmm`, `MM:SS.mmm`, also accepting `,` as the decimal separator.
pub fn parse(text: &str) -> Option<u64> {
    let text = text.trim().replace(',', ".");
    let (hms, frac) = match text.split_once('.') {
        Some((a, b)) => (a.to_string(), b.to_string()),
        None => (text.clone(), String::new()),
    };
    let parts: Vec<&str> = hms.split(':').collect();
    let nums: Option<Vec<u64>> = parts.iter().map(|p| p.parse::<u64>().ok()).collect();
    let nums = nums?;
    let (h, m, s) = match nums.as_slice() {
        [h, m, s] => (*h, *m, *s),
        [m, s] => (0, *m, *s),
        _ => return None,
    };
    if m >= 60 || s >= 60 {
        return None;
    }
    let milli = if frac.is_empty() {
        0
    } else {
        if !frac.chars().all(|c| c.is_ascii_digit()) {
            return None;
        }
        let padded = format!("{frac:0<3}");
        padded[..3].parse::<u64>().ok()?
    };
    Some(((h * 60 + m) * 60 + s) * 1000 + milli)
}

fn split(ms: u64) -> (u64, u64, u64, u64) {
    let total_s = ms / 1000;
    (total_s / 3600, (total_s / 60) % 60, total_s % 60, ms % 1000)
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn formats() {
        assert_eq!(srt(0), "00:00:00,000");
        assert_eq!(vtt(3_723_456), "01:02:03.456");
        assert_eq!(srt(36_000_000 + 59_999), "10:00:59,999");
        assert_eq!(label(65_000), "01:05");
        assert_eq!(label(3_723_456), "1:02:03");
    }

    #[test]
    fn parses() {
        assert_eq!(parse("00:00:02.669"), Some(2_669));
        assert_eq!(parse("01:02:03,4"), Some(3_723_400));
        assert_eq!(parse("02:03.45"), Some(123_450));
        assert_eq!(parse("1:00:00"), Some(3_600_000));
        assert_eq!(parse("aa:bb"), None);
        assert_eq!(parse("00:61:00.000"), None);
        assert_eq!(parse("1"), None);
    }

    proptest! {
        #[test]
        fn vtt_and_srt_roundtrip(ms in 0u64..360_000_000) {
            prop_assert_eq!(parse(&vtt(ms)), Some(ms));
            prop_assert_eq!(parse(&srt(ms)), Some(ms));
        }
    }
}
