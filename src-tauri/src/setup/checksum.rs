//! Parsing `sha256sum`-style checksum lists.

/// Finds the hash of `name` in a `<hex>  <name>` / `<hex> *<name>` list (case-insensitive hex).
pub fn find(sums: &str, name: &str) -> Option<String> {
    sums.lines().find_map(|line| {
        let mut parts = line.split_whitespace();
        let hash = parts.next()?;
        let file = parts.next()?.trim_start_matches('*').trim_start_matches("./");
        (file == name && hash.len() == 64 && hash.chars().all(|c| c.is_ascii_hexdigit()))
            .then(|| hash.to_ascii_lowercase())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const SUMS: &str = "\
4ecf269cf8d492df9a1e5c8b52658a2b531bb18cb7739045229707fa3d8c76b6  yt-dlp.exe
3D672EBDA85418E572033F6239C9F93F1C93B0DB4F85460A84E62333E3E2A229 *yt-dlp_arm64.exe
64dc23fcd1838b1c085d20b4e60c63add7d8847f93348f58f28dc91ddf9a07cf  ./yt-dlp
deadbeef  broken.exe
";

    #[test]
    fn finds_entries_in_all_common_shapes() {
        assert_eq!(
            find(SUMS, "yt-dlp.exe").unwrap(),
            "4ecf269cf8d492df9a1e5c8b52658a2b531bb18cb7739045229707fa3d8c76b6"
        );
        assert_eq!(
            find(SUMS, "yt-dlp_arm64.exe").unwrap(),
            "3d672ebda85418e572033f6239c9f93f1c93b0db4f85460a84e62333e3e2a229"
        );
        assert!(find(SUMS, "yt-dlp").is_some());
    }

    #[test]
    fn ignores_partial_names_and_malformed_hashes() {
        assert_eq!(find(SUMS, "yt-dlp_arm64"), None);
        assert_eq!(find(SUMS, "broken.exe"), None);
        assert_eq!(find("", "x"), None);
    }
}
