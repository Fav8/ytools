//! Integration tests for local transcription: fake yt-dlp, ffmpeg and whisper-cli processes,
//! a local HTTP server for the model download. Run with `cargo test --features test-fakes`.

#![cfg(feature = "test-fakes")]

mod support;

use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use support::{FakeTools, fixture};
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};
use ytools_lib::error::ErrorCode;
use ytools_lib::service::Services;
use ytools_lib::tools::Tool;
use ytools_lib::transcript::TranscriptSource;
use ytools_lib::whisper::models::ModelId;
use ytools_lib::whisper::pipeline::{ModelSource, Stage, WhisperEvent, WhisperRequest};

const MODEL_BYTES: &[u8] = b"fake ggml model";
const URL: &str = "https://youtu.be/YtnTx5MqlRM";

fn whisper_stdout() -> Vec<String> {
    vec![
        "".into(),
        "[00:00:00.000 --> 00:00:05.800]   I fatti importanti da sapere sulla rivoluzione francese.".into(),
        "[00:00:05.800 --> 00:00:12.120]   [Musica]".into(),
        "[00:00:12.120 --> 00:00:20.000]   La rivoluzione francese è uno degli eventi cardine.".into(),
    ]
}

fn whisper_stderr() -> Vec<String> {
    vec![
        "whisper_init_from_file_with_params_no_state: loading model".into(),
        "whisper_full_with_state: auto-detected language: it (p = 0.987)".into(),
        "whisper_print_progress_callback: progress =  33%".into(),
        "whisper_print_progress_callback: progress =  66%".into(),
        "whisper_print_progress_callback: progress = 100%".into(),
    ]
}

/// Rules for a successful run of the three tools.
fn happy_rules() -> Vec<Value> {
    vec![
        json!({ "program": "yt-dlp", "when": ["-f", "bestaudio/best"],
                "stdout": ["[download] Destination: audio.webm", "[download]  50.0% of 8.81MiB", "[download] 100% of 8.81MiB"],
                "write_o": { "suffix": "webm", "from": fixture("subs-manual.en.json3") } }),
        json!({ "program": "ffmpeg", "touch_last": true }),
        json!({ "program": "whisper-cli", "stdout": whisper_stdout(), "stderr": whisper_stderr() }),
    ]
}

struct World {
    tools: FakeTools,
    services: Services,
    server: MockServer,
}

impl World {
    async fn new(rules: Vec<Value>) -> Self {
        let tools = FakeTools::new(&[Tool::YtDlp, Tool::Ffmpeg, Tool::WhisperCli]);
        tools.scenario(Value::Array(rules));
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/models/ggml-small.bin"))
            .respond_with(ResponseTemplate::new(200).set_body_bytes(MODEL_BYTES))
            .mount(&server)
            .await;
        let mut services = tools.services();
        services.models_dir = tools.dir.path().join("models");
        let source = |file: &str| ModelSource {
            url: format!("{}/models/{file}", server.uri()),
            sha256: hex::encode(Sha256::digest(MODEL_BYTES)),
            size_bytes: MODEL_BYTES.len() as u64,
        };
        services.model_overrides =
            Some(HashMap::from([(ModelId::Small, source("ggml-small.bin")), (ModelId::Base, source("ggml-base.bin"))]));
        Self { tools, services, server }
    }

    fn calls_of(&self, flag: &str) -> Vec<Vec<String>> {
        self.tools.calls().into_iter().filter(|c| c.iter().any(|a| a == flag)).collect()
    }
}

fn request(language: Option<&str>) -> WhisperRequest {
    WhisperRequest { url: URL.into(), model: None, language: language.map(str::to_string) }
}

/// Runs the pipeline and collects the events.
async fn run(
    services: &Services,
    req: &WhisperRequest,
) -> (ytools_lib::error::AppResult<ytools_lib::transcript::Transcript>, Vec<WhisperEvent>) {
    let events = Mutex::new(Vec::new());
    let sink = |e: WhisperEvent| events.lock().unwrap().push(e);
    let result = services.transcribe_with_whisper(req, &sink).await;
    (result, events.into_inner().unwrap())
}

fn stages(events: &[WhisperEvent]) -> Vec<Stage> {
    events
        .iter()
        .filter_map(|e| match e {
            WhisperEvent::Stage { stage } => Some(*stage),
            _ => None,
        })
        .collect()
}

#[tokio::test]
async fn full_pipeline_downloads_the_model_and_streams_segments() {
    let w = World::new(happy_rules()).await;
    let (result, events) = run(&w.services, &request(None)).await;
    let t = result.unwrap();

    assert_eq!(
        stages(&events),
        [Stage::DownloadingModel, Stage::DownloadingAudio, Stage::Converting, Stage::Transcribing]
    );
    assert_eq!(t.source, TranscriptSource::Whisper { model: "small".into() });
    assert_eq!(t.language.as_deref(), Some("it"));
    // The "[Musica]"-only segment is dropped.
    let texts: Vec<&str> = t.segments.iter().map(|s| s.text.as_str()).collect();
    assert_eq!(
        texts,
        [
            "I fatti importanti da sapere sulla rivoluzione francese.",
            "La rivoluzione francese è uno degli eventi cardine."
        ]
    );
    assert_eq!(t.paragraphs.len(), 2); // 6+ seconds of gap between the two

    // Segments were streamed live, and every stage reported progress.
    let streamed = events.iter().filter(|e| matches!(e, WhisperEvent::Segment { .. })).count();
    assert_eq!(streamed, 2);
    assert!(events.contains(&WhisperEvent::Language { language: "it".into() }));
    for stage in [Stage::DownloadingModel, Stage::DownloadingAudio, Stage::Transcribing] {
        let last = events.iter().rev().find_map(|e| match e {
            WhisperEvent::Progress { stage: s, percent } if *s == stage => Some(*percent),
            _ => None,
        });
        assert_eq!(last, Some(100.0), "{stage:?}");
    }

    // The model is now on disk and verified.
    assert_eq!(std::fs::read(w.services.models_dir.join("ggml-small.bin")).unwrap(), MODEL_BYTES);

    // Tools were called with the right arguments.
    let ffmpeg = &w.calls_of("-ar")[0];
    assert!(ffmpeg.windows(2).any(|p| p == ["-ar", "16000"]) && ffmpeg.windows(2).any(|p| p == ["-ac", "1"]));
    let whisper = &w.calls_of("-pp")[0];
    assert!(whisper.windows(2).any(|p| p[0] == "-l" && p[1] == "auto"));
    assert!(whisper.windows(2).any(|p| p[0] == "-m" && p[1].ends_with("ggml-small.bin")));
    assert!(!whisper.contains(&"-ng".to_string()), "first attempt uses the GPU");

    // Temp files are gone.
    let wav = std::path::PathBuf::from(ffmpeg.last().unwrap());
    assert!(!wav.parent().unwrap().exists(), "temp dir {:?} not removed", wav.parent());
}

#[tokio::test]
async fn installed_model_is_not_downloaded_again() {
    let w = World::new(happy_rules()).await;
    std::fs::create_dir_all(&w.services.models_dir).unwrap();
    std::fs::write(w.services.models_dir.join("ggml-small.bin"), MODEL_BYTES).unwrap();

    let (result, events) = run(&w.services, &request(Some("it"))).await;
    result.unwrap();
    assert_eq!(stages(&events)[0], Stage::DownloadingAudio);
    assert!(w.server.received_requests().await.unwrap().is_empty());
    let whisper = &w.calls_of("-pp")[0];
    assert!(whisper.windows(2).any(|p| p == ["-l", "it"]), "forced language is passed");
}

#[tokio::test]
async fn model_from_request_overrides_settings() {
    let w = World::new(happy_rules()).await;
    std::fs::create_dir_all(&w.services.models_dir).unwrap();
    std::fs::write(w.services.models_dir.join("ggml-base.bin"), MODEL_BYTES).unwrap();
    let req = WhisperRequest { model: Some(ModelId::Base), ..request(None) };
    let (result, _) = run(&w.services, &req).await;
    assert_eq!(result.unwrap().source, TranscriptSource::Whisper { model: "base".into() });
}

#[tokio::test]
async fn gpu_failure_falls_back_to_cpu() {
    let mut rules = happy_rules();
    rules.pop();
    rules.push(
        json!({ "program": "whisper-cli", "when": ["-ng"], "stdout": whisper_stdout(), "stderr": whisper_stderr() }),
    );
    rules.push(json!({ "program": "whisper-cli", "stderr": ["ggml_opencl: device lost"], "crash": true }));
    let w = World::new(rules).await;

    let (result, events) = run(&w.services, &request(None)).await;
    assert_eq!(result.unwrap().segments.len(), 2);
    assert!(events.contains(&WhisperEvent::GpuFallback));
    assert_eq!(w.calls_of("-pp").len(), 2);
    assert!(w.calls_of("-ng").len() == 1);
}

#[tokio::test]
async fn whisper_failing_on_cpu_too_is_reported_with_details() {
    let mut rules = happy_rules();
    rules.pop();
    rules.push(json!({ "program": "whisper-cli", "stderr": ["error: failed to load model"], "exit": 1 }));
    let w = World::new(rules).await;
    let (result, events) = run(&w.services, &request(None)).await;
    let err = result.unwrap_err();
    assert_eq!(err.code, ErrorCode::ToolFailed);
    assert!(err.details.unwrap().contains("failed to load model"));
    assert!(events.contains(&WhisperEvent::GpuFallback));
}

#[tokio::test]
async fn audio_download_errors_are_classified() {
    let mut rules = happy_rules();
    rules[0] = json!({ "program": "yt-dlp", "stderr": ["ERROR: [youtube] x: Sign in to confirm you\u{2019}re not a bot."], "exit": 1 });
    let w = World::new(rules).await;
    let (result, _) = run(&w.services, &request(None)).await;
    assert_eq!(result.unwrap_err().code, ErrorCode::BotCheck);
}

#[tokio::test]
async fn ffmpeg_failure_is_reported() {
    let mut rules = happy_rules();
    rules[1] = json!({ "program": "ffmpeg", "stderr": ["Invalid data found when processing input"], "exit": 1 });
    let w = World::new(rules).await;
    let (result, _) = run(&w.services, &request(None)).await;
    let err = result.unwrap_err();
    assert_eq!(err.code, ErrorCode::ToolFailed);
    assert!(err.details.unwrap().contains("Invalid data"));
}

#[tokio::test]
async fn corrupted_model_download_is_rejected_and_removed() {
    let mut w = World::new(happy_rules()).await;
    let mut overrides = w.services.model_overrides.take().unwrap();
    overrides.get_mut(&ModelId::Small).unwrap().sha256 = "0".repeat(64);
    w.services.model_overrides = Some(overrides);

    let (result, _) = run(&w.services, &request(None)).await;
    assert_eq!(result.unwrap_err().code, ErrorCode::ChecksumMismatch);
    let leftovers: Vec<_> = std::fs::read_dir(&w.services.models_dir).unwrap().collect();
    assert!(leftovers.is_empty(), "{leftovers:?}");
    // No tool was run.
    assert!(w.calls_of("-pp").is_empty());
}

#[tokio::test]
async fn missing_tools_are_reported_before_doing_anything() {
    let tools = FakeTools::new(&[Tool::YtDlp, Tool::Ffmpeg]); // no whisper-cli
    tools.scenario(Value::Array(happy_rules()));
    let services = tools.services();
    let (result, events) = run(&services, &request(None)).await;
    assert_eq!(result.unwrap_err().code, ErrorCode::ToolMissing);
    assert!(events.is_empty());
}

#[tokio::test]
async fn invalid_url_is_rejected() {
    let w = World::new(happy_rules()).await;
    let req = WhisperRequest { url: "https://vimeo.com/1".into(), ..request(None) };
    assert_eq!(run(&w.services, &req).await.0.unwrap_err().code, ErrorCode::InvalidUrl);
}

#[tokio::test]
async fn only_one_job_at_a_time_and_cancel_stops_it() {
    let mut rules = happy_rules();
    rules.pop();
    rules.push(json!({ "program": "whisper-cli", "stderr": ["whisper_print_progress_callback: progress =  5%"], "hang": true }));
    let w = World::new(rules).await;
    let services = Arc::new(w.services.clone());

    let events = Arc::new(Mutex::new(Vec::<WhisperEvent>::new()));
    let (s, ev) = (services.clone(), events.clone());
    let job = tokio::spawn(async move {
        let sink = move |e: WhisperEvent| ev.lock().unwrap().push(e);
        s.transcribe_with_whisper(&request(None), &sink).await
    });

    // Wait until whisper is running.
    for _ in 0..200 {
        if events.lock().unwrap().iter().any(|e| matches!(e, WhisperEvent::Progress { stage: Stage::Transcribing, .. }))
        {
            break;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }

    // A second job is refused while the first runs.
    let (second, _) = run(&services, &request(None)).await;
    assert_eq!(second.unwrap_err().code, ErrorCode::Busy);

    let started = std::time::Instant::now();
    assert!(services.cancel_whisper());
    let first = job.await.unwrap();
    assert_eq!(first.unwrap_err().code, ErrorCode::Cancelled);
    assert!(started.elapsed() < Duration::from_secs(5));

    // The slot is free again.
    assert!(!services.cancel_whisper());
}

#[tokio::test]
async fn models_can_be_downloaded_listed_and_deleted() {
    let w = World::new(vec![]).await;
    let small = |s: &Services| s.model_statuses().into_iter().find(|m| m.id == ModelId::Small).unwrap();
    assert!(!small(&w.services).installed);

    let last = Mutex::new((0, None));
    w.services
        .download_model(
            ModelId::Small,
            &|d, t| *last.lock().unwrap() = (d, t),
            &tokio_util::sync::CancellationToken::new(),
        )
        .await
        .unwrap();
    assert_eq!(*last.lock().unwrap(), (MODEL_BYTES.len() as u64, Some(MODEL_BYTES.len() as u64)));
    assert!(small(&w.services).installed);

    w.services.delete_model(ModelId::Small).unwrap();
    assert!(!small(&w.services).installed);
    // Deleting a model that is not there is fine.
    w.services.delete_model(ModelId::Small).unwrap();
}
