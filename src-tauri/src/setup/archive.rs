//! Extracting the files we need from a downloaded zip.

use std::io;
use std::path::{Component, Path, PathBuf};

/// Extracts the files directly inside a folder named `dir` ("" = archive root) whose file name
/// matches one of `keep` (exact name or `*.ext`, case-insensitive) into `dest`, flattened.
/// Entries with unsafe paths (absolute, `..`) are ignored. Fails if nothing matched.
pub fn extract(zip_path: &Path, dir: &str, keep: &[&str], dest: &Path) -> io::Result<Vec<PathBuf>> {
    let file = std::fs::File::open(zip_path)?;
    let mut archive = zip::ZipArchive::new(file).map_err(io::Error::other)?;
    std::fs::create_dir_all(dest)?;
    let mut written = Vec::new();

    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).map_err(io::Error::other)?;
        if entry.is_dir() {
            continue;
        }
        let Some(path) = entry.enclosed_name() else { continue };
        let Some(name) = path.file_name().and_then(|n| n.to_str()).map(str::to_string) else { continue };
        if !in_folder(&path, dir) || !keep.iter().any(|k| matches(&name, k)) {
            continue;
        }
        let target = dest.join(&name);
        let mut out = std::fs::File::create(&target)?;
        io::copy(&mut entry, &mut out)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&target, std::fs::Permissions::from_mode(0o755))?;
        }
        written.push(target);
    }

    if written.is_empty() {
        return Err(io::Error::new(io::ErrorKind::NotFound, "the archive does not contain the expected files"));
    }
    Ok(written)
}

fn in_folder(path: &Path, dir: &str) -> bool {
    let parents: Vec<String> = path
        .parent()
        .map(|p| {
            p.components()
                .filter_map(|c| match c {
                    Component::Normal(s) => s.to_str().map(str::to_string),
                    _ => None,
                })
                .collect()
        })
        .unwrap_or_default();
    if dir.is_empty() { parents.is_empty() } else { parents.last().is_some_and(|last| last.eq_ignore_ascii_case(dir)) }
}

fn matches(name: &str, pattern: &str) -> bool {
    match pattern.strip_prefix("*.") {
        Some(ext) => Path::new(name).extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case(ext)),
        None => name.eq_ignore_ascii_case(pattern),
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::io::Write;

    /// Builds a zip with the given (path, content) entries.
    pub fn make_zip(path: &Path, entries: &[(&str, &[u8])]) {
        let mut w = zip::ZipWriter::new(std::fs::File::create(path).unwrap());
        for (name, data) in entries {
            if name.ends_with('/') {
                w.add_directory(*name, zip::write::SimpleFileOptions::default()).unwrap();
            } else {
                w.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
                w.write_all(data).unwrap();
            }
        }
        w.finish().unwrap();
    }

    fn names(paths: &[PathBuf]) -> Vec<String> {
        let mut n: Vec<String> = paths.iter().map(|p| p.file_name().unwrap().to_string_lossy().into_owned()).collect();
        n.sort();
        n
    }

    #[test]
    fn ffmpeg_layout_keeps_exe_and_dlls_from_bin() {
        let tmp = tempfile::tempdir().unwrap();
        let zip = tmp.path().join("ff.zip");
        make_zip(
            &zip,
            &[
                ("ffmpeg-n8.1/", b""),
                ("ffmpeg-n8.1/bin/ffmpeg.exe", b"exe"),
                ("ffmpeg-n8.1/bin/ffprobe.exe", b"no"),
                ("ffmpeg-n8.1/bin/avcodec-62.dll", b"dll"),
                ("ffmpeg-n8.1/bin/AVFORMAT-62.DLL", b"dll"),
                ("ffmpeg-n8.1/doc/ffmpeg.html", b"no"),
                ("ffmpeg-n8.1/lib/x.dll", b"no"),
                ("ffmpeg-n8.1/LICENSE.txt", b"no"),
            ],
        );
        let out = tmp.path().join("out");
        let written = extract(&zip, "bin", &["ffmpeg.exe", "*.dll"], &out).unwrap();
        assert_eq!(names(&written), ["AVFORMAT-62.DLL", "avcodec-62.dll", "ffmpeg.exe"]);
        assert_eq!(std::fs::read(out.join("ffmpeg.exe")).unwrap(), b"exe");
    }

    #[test]
    fn root_layout_for_deno() {
        let tmp = tempfile::tempdir().unwrap();
        let zip = tmp.path().join("deno.zip");
        make_zip(&zip, &[("deno.exe", b"d"), ("sub/deno.exe", b"wrong")]);
        let written = extract(&zip, "", &["deno.exe"], &tmp.path().join("out")).unwrap();
        assert_eq!(written.len(), 1);
        assert_eq!(std::fs::read(&written[0]).unwrap(), b"d");
    }

    #[test]
    fn path_traversal_entries_are_ignored() {
        let tmp = tempfile::tempdir().unwrap();
        let zip = tmp.path().join("evil.zip");
        make_zip(&zip, &[("../../evil.dll", b"x"), ("Release/whisper-cli.exe", b"ok")]);
        let out = tmp.path().join("out");
        let written = extract(&zip, "Release", &["whisper-cli.exe", "*.dll"], &out).unwrap();
        assert_eq!(names(&written), ["whisper-cli.exe"]);
        assert!(!tmp.path().join("evil.dll").exists());
    }

    #[test]
    fn nothing_matching_is_an_error() {
        let tmp = tempfile::tempdir().unwrap();
        let zip = tmp.path().join("x.zip");
        make_zip(&zip, &[("readme.txt", b"x")]);
        assert!(extract(&zip, "", &["deno.exe"], &tmp.path().join("out")).is_err());
    }

    #[test]
    fn corrupt_zip_is_an_error() {
        let tmp = tempfile::tempdir().unwrap();
        let zip = tmp.path().join("x.zip");
        std::fs::write(&zip, b"this is not a zip").unwrap();
        assert!(extract(&zip, "", &["deno.exe"], &tmp.path().join("out")).is_err());
    }
}
