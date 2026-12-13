//! Groups short subtitle segments into readable paragraphs.
//!
//! Rules, in order:
//! 1. a silence longer than [`GAP_MS`] always starts a new paragraph;
//! 2. past [`SOFT_CHARS`] characters, break after a segment that ends a sentence;
//! 3. past [`HARD_CHARS`] characters, break anyway (automatic captions may have no punctuation).

use super::{Paragraph, Segment};

pub const GAP_MS: u64 = 2_500;
pub const SOFT_CHARS: usize = 350;
pub const HARD_CHARS: usize = 700;

pub fn group(segments: &[Segment]) -> Vec<Paragraph> {
    let mut out: Vec<Paragraph> = Vec::new();
    let mut current: Option<Paragraph> = None;

    for seg in segments {
        if let Some(p) = current.as_mut() {
            let gap = seg.start_ms.saturating_sub(p.end_ms);
            let len = p.text.chars().count();
            let sentence_done = ends_sentence(&p.text);
            if gap > GAP_MS || (len >= SOFT_CHARS && sentence_done) || len >= HARD_CHARS {
                out.push(current.take().unwrap());
            }
        }
        match current.as_mut() {
            Some(p) => {
                p.text.push(' ');
                p.text.push_str(&seg.text);
                p.end_ms = p.end_ms.max(seg.end_ms);
            }
            None => {
                current = Some(Paragraph { start_ms: seg.start_ms, end_ms: seg.end_ms, text: seg.text.clone() });
            }
        }
    }
    out.extend(current);
    out
}

fn ends_sentence(text: &str) -> bool {
    text.trim_end().ends_with(['.', '!', '?', '…', ':', ';', '"', '»', ')', ']'])
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn seg(start: u64, end: u64, text: &str) -> Segment {
        Segment::new(start, end, text)
    }

    #[test]
    fn empty_input() {
        assert!(group(&[]).is_empty());
    }

    #[test]
    fn joins_close_segments() {
        let p = group(&[seg(0, 1000, "Ciao"), seg(1000, 2000, "a tutti.")]);
        assert_eq!(p, vec![Paragraph { start_ms: 0, end_ms: 2000, text: "Ciao a tutti.".into() }]);
    }

    #[test]
    fn long_silence_starts_new_paragraph() {
        let p = group(&[seg(0, 1000, "Uno"), seg(4000, 5000, "due")]);
        assert_eq!(p.len(), 2);
        assert_eq!(p[1].start_ms, 4000);
    }

    #[test]
    fn breaks_at_sentence_end_after_soft_limit() {
        let long = "parola ".repeat(SOFT_CHARS / 7 + 1);
        let p = group(&[seg(0, 1000, &format!("{long}fine.")), seg(1000, 2000, "Nuova frase")]);
        assert_eq!(p.len(), 2);
        assert_eq!(p[1].text, "Nuova frase");
    }

    #[test]
    fn does_not_break_mid_sentence_before_hard_limit() {
        let long = "parola ".repeat(SOFT_CHARS / 7 + 1);
        let p = group(&[seg(0, 1000, long.trim()), seg(1000, 2000, "continua")]);
        assert_eq!(p.len(), 1);
    }

    #[test]
    fn hard_limit_without_punctuation() {
        let words: Vec<Segment> = (0..400).map(|i| seg(i * 100, i * 100 + 100, "parola")).collect();
        let p = group(&words);
        assert!(p.len() > 1);
        assert!(p.iter().all(|p| p.text.chars().count() <= HARD_CHARS + "parola".len() + 1));
    }

    proptest! {
        /// No text is lost or reordered, whatever the input.
        #[test]
        fn preserves_all_text(texts in prop::collection::vec("[a-zà-ù]{1,12}[.?]?", 0..200), gaps in prop::collection::vec(0u64..5000, 200)) {
            let mut t = 0;
            let segs: Vec<Segment> = texts.iter().enumerate().map(|(i, x)| {
                t += gaps[i];
                let s = seg(t, t + 500, x);
                t += 500;
                s
            }).collect();
            let paragraphs = group(&segs);
            let joined_p: Vec<String> = paragraphs.iter().map(|p| p.text.clone()).collect();
            prop_assert_eq!(joined_p.join(" "), texts.join(" "));
            prop_assert!(paragraphs.windows(2).all(|w| w[0].start_ms < w[1].start_ms));
        }
    }
}
