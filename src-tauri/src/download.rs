//! Downloading a video (MP4) or its audio (MP3) into a folder chosen by the user.

use crate::error::{AppError, AppResult, ErrorCode};
use crate::process::{self, StreamLine};
use crate::service::Services;
use crate::tools::Tool;
use crate::ytdlp::{self, errors};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::time::Duration;
use tokio_util::sync::CancellationToken;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DownloadKind {
    /// Best quality, MP4.
    Video,
    /// Audio only, MP3.
    Audio,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadRequest {
    pub url: String,
    pub kind: DownloadKind,
    pub folder: PathBuf,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "event", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum DownloadEvent {
    /// What is being downloaded, known before the download starts.
    Info { title: String, channel: Option<String>, duration_secs: Option<f64>, thumbnail: Option<String> },
    /// Overall progress (video and audio tracks count as one download).
    Progress {
        percent: f32,
        /// Bytes per second.
        speed: Option<f64>,
    },
    /// Download finished: ffmpeg is merging the tracks or converting to MP3.
    Processing,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadedFile {
    pub path: PathBuf,
    pub size_bytes: u64,
}

pub type DownloadSink<'a> = &'a (dyn Fn(DownloadEvent) + Send + Sync);

const FILE_NAME: &str = "%(title).100B [%(id)s].%(ext)s";

/// Arguments that make yt-dlp print one `YT_<KIND> <json>` line per event.
const REPORTING: &[&str] = &[
    "--newline",
    "--progress",
    "--progress-delta",
    "0.2",
    "--no-simulate",
    "--print",
    "before_dl:YT_INFO %(.{title,channel,duration,thumbnail})j",
    "--print",
    "before_dl:YT_PARTS %(requested_formats.:.{filesize,filesize_approx})j",
    "--print",
    "after_move:YT_FILE %(filepath)j",
    "--progress-template",
    "download:YT_DL %(progress.{status,filename,downloaded_bytes,total_bytes,total_bytes_estimate,speed})j",
    "--progress-template",
    "postprocess:YT_PP %(progress.{status,postprocessor})j",
];

fn format_args(kind: DownloadKind) -> &'static [&'static str] {
    match kind {
        // Highest resolution first; at the same resolution prefer H.264 + AAC, which every
        // player and video editor can open (AV1 and VP9 cannot be taken for granted).
        DownloadKind::Video => &[
            "-f",
            "bv*+ba/b",
            "-S",
            "res,fps,vcodec:h264,acodec:aac",
            "--merge-output-format",
            "mp4",
            "--remux-video",
            "mp4",
        ],
        DownloadKind::Audio => &["-f", "ba/b", "-x", "--audio-format", "mp3", "--audio-quality", "0"],
    }
}

/// Parses yt-dlp's output and turns per-track progress into one overall percentage.
#[derive(Debug, Default)]
struct Tracker {
    /// Size of each track, when known. Empty = a single file.
    parts: Vec<Option<u64>>,
    /// Files seen so far, in download order.
    files: Vec<String>,
    percent: f32,
    processing: bool,
    path: Option<PathBuf>,
}

#[derive(Deserialize)]
struct InfoLine {
    title: Option<String>,
    channel: Option<String>,
    duration: Option<f64>,
    thumbnail: Option<String>,
}

#[derive(Deserialize)]
struct PartLine {
    filesize: Option<f64>,
    filesize_approx: Option<f64>,
}

#[derive(Deserialize)]
struct ProgressLine {
    status: Option<String>,
    filename: Option<String>,
    downloaded_bytes: Option<f64>,
    total_bytes: Option<f64>,
    total_bytes_estimate: Option<f64>,
    speed: Option<f64>,
}

#[derive(Deserialize)]
struct PostLine {
    status: Option<String>,
    postprocessor: Option<String>,
}

impl Tracker {
    fn line(&mut self, line: &str) -> Option<DownloadEvent> {
        let (tag, json) = line.trim().split_once(' ')?;
        match tag {
            "YT_INFO" => {
                let i: InfoLine = serde_json::from_str(json).ok()?;
                Some(DownloadEvent::Info {
                    title: i.title.unwrap_or_default(),
                    channel: i.channel,
                    duration_secs: i.duration,
                    thumbnail: i.thumbnail,
                })
            }
            "YT_PARTS" => {
                let parts: Vec<PartLine> = serde_json::from_str(json).unwrap_or_default();
                self.parts = parts
                    .iter()
                    .map(|p| p.filesize.or(p.filesize_approx).filter(|s| *s > 0.0).map(|s| s as u64))
                    .collect();
                None
            }
            "YT_DL" => self.progress(serde_json::from_str(json).ok()?),
            "YT_PP" => {
                let p: PostLine = serde_json::from_str(json).ok()?;
                let relevant =
                    p.status.as_deref() == Some("started") && p.postprocessor.as_deref() != Some("MoveFiles");
                (relevant && !std::mem::replace(&mut self.processing, true)).then_some(DownloadEvent::Processing)
            }
            "YT_FILE" => {
                self.path = serde_json::from_str(json).ok();
                None
            }
            _ => None,
        }
    }

    fn progress(&mut self, p: ProgressLine) -> Option<DownloadEvent> {
        let name = p.filename.unwrap_or_default();
        let index = self.files.iter().position(|f| *f == name).unwrap_or_else(|| {
            self.files.push(name);
            self.files.len() - 1
        });
        let fraction = if p.status.as_deref() == Some("finished") {
            1.0
        } else {
            let total = p.total_bytes.or(p.total_bytes_estimate).filter(|t| *t > 0.0)?;
            (p.downloaded_bytes? / total).clamp(0.0, 1.0)
        };
        // Weigh the tracks by size (the video is much bigger than the audio), or equally if a
        // size is unknown.
        let count = self.parts.len().max(index + 1);
        let known: Option<Vec<u64>> = self.parts.iter().copied().collect();
        let weights: Vec<f64> = match known {
            Some(sizes) if sizes.len() == count => sizes.iter().map(|s| *s as f64).collect(),
            _ => vec![1.0; count],
        };
        let done: f64 = weights[..index].iter().sum::<f64>() + weights[index] * fraction;
        let percent = (done * 100.0 / weights.iter().sum::<f64>()) as f32;
        self.percent = self.percent.max(percent);
        Some(DownloadEvent::Progress { percent: self.percent, speed: p.speed })
    }
}

/// Releases the "one download at a time" slot when dropped.
struct JobSlot<'a>(&'a Services);

impl Drop for JobSlot<'_> {
    fn drop(&mut self) {
        *self.0.download_job.lock().unwrap() = None;
    }
}

impl Services {
    /// The folder chosen by the user, or the system Downloads folder.
    pub fn download_dir(&self) -> Option<PathBuf> {
        self.settings().download_dir.or_else(|| self.default_download_dir.clone())
    }

    /// Cancels the running download, if any. Returns whether there was one.
    pub fn cancel_download(&self) -> bool {
        match self.download_job.lock().unwrap().as_ref() {
            Some(token) => {
                token.cancel();
                true
            }
            None => false,
        }
    }

    /// Downloads a video or its audio. Only one at a time: a second call fails with `Busy`.
    ///
    /// Everything is written in a temp dir and only the finished file reaches the chosen
    /// folder, so a failed or cancelled download never leaves partial files there.
    pub async fn download(&self, req: &DownloadRequest, on_event: DownloadSink<'_>) -> AppResult<DownloadedFile> {
        let cancel = {
            let mut slot = self.download_job.lock().unwrap();
            if slot.is_some() {
                return Err(AppError::new(ErrorCode::Busy, "a download is already running"));
            }
            let token = CancellationToken::new();
            *slot = Some(token.clone());
            token
        };
        let _slot = JobSlot(self);

        let url = ytdlp::url::parse(&req.url)
            .ok_or_else(|| AppError::new(ErrorCode::InvalidUrl, format!("not a YouTube video link: {}", req.url)))?;
        let ytdlp = self.ytdlp()?;
        if ytdlp.ffmpeg_dir.is_none() {
            return Err(AppError::new(ErrorCode::ToolMissing, "ffmpeg not found").with_details(Tool::Ffmpeg.id()));
        }
        std::fs::create_dir_all(&req.folder)
            .map_err(|e| AppError::from(e).with_details(req.folder.display().to_string()))?;

        let workdir = tempfile::Builder::new().prefix("ytools-download-").tempdir()?;
        let result = run(&ytdlp, &url.canonical(), req, workdir.path(), &cancel, on_event).await;
        remove_workdir(workdir).await;
        result
    }
}

async fn run(
    ytdlp: &ytdlp::YtDlp,
    url: &str,
    req: &DownloadRequest,
    workdir: &Path,
    cancel: &CancellationToken,
    on_event: DownloadSink<'_>,
) -> AppResult<DownloadedFile> {
    let prefixed = |prefix: &str, dir: &Path| {
        let mut arg = std::ffi::OsString::from(prefix);
        arg.push(dir);
        arg
    };
    let mut cmd = ytdlp.command();
    cmd.args(REPORTING)
        .args(format_args(req.kind))
        // A live stream would be recorded until it ends.
        .args(["--match-filters", "!is_live", "--windows-filenames", "-o", FILE_NAME, "-P"])
        .arg(prefixed("home:", &req.folder))
        .arg("-P")
        .arg(prefixed("temp:", workdir))
        .args(["--", url]);

    let mut tracker = Tracker::default();
    let finished = process::run_streaming(cmd, cancel, |line| {
        // yt-dlp prints the post-processing events on stderr and everything else on stdout.
        let (StreamLine::Stdout(l) | StreamLine::Stderr(l)) = line;
        if let Some(event) = tracker.line(&l) {
            on_event(event);
        }
    })
    .await
    .map_err(ytdlp::map_process_error)?;

    let stderr: String = finished.stderr.lines().filter(|l| !l.starts_with("YT_")).flat_map(|l| [l, "\n"]).collect();
    if !finished.success() {
        return Err(AppError::new(errors::classify(&stderr), "yt-dlp failed").with_details(process::tail(&stderr, 15)));
    }
    let Some(path) = tracker.path else {
        // Success without a file: the live filter skipped the video.
        return Err(AppError::new(ErrorCode::Unavailable, "nothing to download (live stream?)")
            .with_details(process::tail(&stderr, 15)));
    };
    let size_bytes =
        std::fs::metadata(&path).map_err(|e| AppError::from(e).with_details(path.display().to_string()))?.len();
    Ok(DownloadedFile { path, size_bytes })
}

/// Windows can keep files of a just-killed process locked for a moment: retry briefly.
async fn remove_workdir(dir: tempfile::TempDir) {
    let path = dir.keep();
    for _ in 0..20 {
        match std::fs::remove_dir_all(&path) {
            Ok(()) => return,
            Err(_) if !path.exists() => return,
            Err(_) => tokio::time::sleep(Duration::from_millis(100)).await,
        }
    }
    eprintln!("could not remove {}", path.display());
}

#[cfg(test)]
mod tests {
    use super::*;

    fn percents(t: &mut Tracker, lines: &[&str]) -> Vec<f32> {
        lines
            .iter()
            .filter_map(|l| match t.line(l) {
                Some(DownloadEvent::Progress { percent, .. }) => Some(percent),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn real_video_output() {
        let mut t = Tracker::default();
        let out = include_str!("../tests/fixtures/download-video.stdout");
        let events: Vec<DownloadEvent> = out.lines().filter_map(|l| t.line(l)).collect();

        assert!(matches!(&events[0], DownloadEvent::Info { title, channel: Some(c), duration_secs: Some(54.0), .. }
            if title == "Video di prova" && c == "Canale di prova"));
        let p: Vec<f32> = events
            .iter()
            .filter_map(|e| if let DownloadEvent::Progress { percent, .. } = e { Some(*percent) } else { None })
            .collect();
        assert!(p.windows(2).all(|w| w[0] <= w[1]), "never goes back: {p:?}");
        assert_eq!(*p.last().unwrap(), 100.0);
        assert_eq!(events.iter().filter(|e| **e == DownloadEvent::Processing).count(), 1);
        assert_eq!(events.last(), Some(&DownloadEvent::Processing));
        // Compared as text: the recording has Windows separators, also when the tests run on a Mac.
        assert!(t.path.unwrap().to_string_lossy().ends_with("\\Video di prova [abcdefghijk].mp4"));
    }

    #[test]
    fn tracks_are_weighted_by_size() {
        let mut t = Tracker::default();
        t.line(r#"YT_PARTS [{"filesize": 900}, {"filesize": null, "filesize_approx": 100}]"#);
        let p = percents(
            &mut t,
            &[
                r#"YT_DL {"status": "downloading", "filename": "v", "downloaded_bytes": 450, "total_bytes": 900}"#,
                r#"YT_DL {"status": "finished", "filename": "v"}"#,
                r#"YT_DL {"status": "downloading", "filename": "a", "downloaded_bytes": 50, "total_bytes_estimate": 100.0}"#,
                r#"YT_DL {"status": "finished", "filename": "a"}"#,
            ],
        );
        assert_eq!(p, [45.0, 90.0, 95.0, 100.0]);
    }

    #[test]
    fn unknown_sizes_weigh_the_same() {
        let mut t = Tracker::default();
        t.line(r#"YT_PARTS [{"filesize": null}, {"filesize": 100}]"#);
        let p = percents(
            &mut t,
            &[r#"YT_DL {"status": "finished", "filename": "v"}"#, r#"YT_DL {"status": "finished", "filename": "a"}"#],
        );
        assert_eq!(p, [50.0, 100.0]);
    }

    #[test]
    fn other_output_is_ignored() {
        let mut t = Tracker::default();
        for l in ["", "[youtube] Extracting URL", "YT_DL not json", "YT_DL {}", "YT_INFO", "YT_PARTS null"] {
            assert_eq!(t.line(l), None, "{l}");
        }
        assert_eq!(t.line(r#"YT_PP {"status": "started", "postprocessor": "MoveFiles"}"#), None);
        assert_eq!(t.path, None);
    }
}
