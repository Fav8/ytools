//! HTTP downloads with streaming SHA-256, progress and cancellation.

use futures_util::StreamExt;
use sha2::{Digest, Sha256};
use std::path::Path;
use std::time::{Duration, Instant};
use tokio::io::AsyncWriteExt;
use tokio_util::sync::CancellationToken;

#[derive(Debug, thiserror::Error)]
pub enum DownloadError {
    #[error("HTTP {status} for {url}")]
    Http { status: u16, url: String },
    #[error("network error: {0}")]
    Network(String),
    #[error("i/o error: {0}")]
    Io(#[from] std::io::Error),
    #[error("cancelled")]
    Cancelled,
}

impl From<reqwest::Error> for DownloadError {
    fn from(e: reqwest::Error) -> Self {
        match e.status() {
            Some(s) => {
                DownloadError::Http { status: s.as_u16(), url: e.url().map(|u| u.to_string()).unwrap_or_default() }
            }
            None => DownloadError::Network(format_chain(&e)),
        }
    }
}

fn format_chain(e: &dyn std::error::Error) -> String {
    let mut s = e.to_string();
    let mut cur = e.source();
    while let Some(c) = cur {
        s.push_str(": ");
        s.push_str(&c.to_string());
        cur = c.source();
    }
    s
}

/// Minimum interval between two progress callbacks.
const PROGRESS_INTERVAL: Duration = Duration::from_millis(100);

#[derive(Debug, Clone)]
pub struct Downloader {
    client: reqwest::Client,
}

impl Default for Downloader {
    fn default() -> Self {
        let client = reqwest::Client::builder()
            .user_agent(concat!("ytools/", env!("CARGO_PKG_VERSION")))
            .connect_timeout(Duration::from_secs(20))
            .read_timeout(Duration::from_secs(60))
            .build()
            .expect("HTTP client");
        Self { client }
    }
}

impl Downloader {
    pub async fn text(&self, url: &str) -> Result<String, DownloadError> {
        Ok(self.client.get(url).send().await?.error_for_status()?.text().await?)
    }

    /// Streams `url` into `dest` and returns the lowercase hex SHA-256 of the content.
    /// `on_progress(downloaded, total)` is called at most every 100 ms, plus once at the end.
    pub async fn to_file(
        &self,
        url: &str,
        dest: &Path,
        cancel: &CancellationToken,
        mut on_progress: impl FnMut(u64, Option<u64>),
    ) -> Result<String, DownloadError> {
        let response = tokio::select! {
            r = self.client.get(url).send() => r?.error_for_status()?,
            _ = cancel.cancelled() => return Err(DownloadError::Cancelled),
        };
        let total = response.content_length();
        let mut file = tokio::fs::File::create(dest).await?;
        let mut hasher = Sha256::new();
        let mut downloaded = 0u64;
        let mut last = Instant::now() - PROGRESS_INTERVAL;
        let mut stream = response.bytes_stream();

        loop {
            let chunk = tokio::select! {
                c = stream.next() => c,
                _ = cancel.cancelled() => {
                    drop(file);
                    let _ = tokio::fs::remove_file(dest).await;
                    return Err(DownloadError::Cancelled);
                }
            };
            let Some(chunk) = chunk else { break };
            let chunk = chunk?;
            hasher.update(&chunk);
            file.write_all(&chunk).await?;
            downloaded += chunk.len() as u64;
            if last.elapsed() >= PROGRESS_INTERVAL {
                on_progress(downloaded, total);
                last = Instant::now();
            }
        }
        file.flush().await?;
        if let Some(total) = total
            && downloaded != total
        {
            return Err(DownloadError::Network(format!("connection closed after {downloaded} of {total} bytes")));
        }
        on_progress(downloaded, total.or(Some(downloaded)));
        Ok(hex::encode(hasher.finalize()))
    }
}

pub fn sha256_file(path: &Path) -> std::io::Result<String> {
    use std::io::Read;
    let mut hasher = Sha256::new();
    let mut f = std::fs::File::open(path)?;
    let mut buf = vec![0u8; 1 << 16];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hex::encode(hasher.finalize()))
}
