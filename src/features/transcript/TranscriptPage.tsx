import { useCallback, useEffect, useMemo, useRef, useState, type FormEvent } from "react";
import { useTranslation } from "react-i18next";
import { PageHeader } from "@/components/PageHeader";
import { Button } from "@/components/Button";
import { ErrorBox } from "@/components/ErrorBox";
import {
  api,
  formatBytes,
  toAppError,
  type AppError,
  type ModelId,
  type ModelStatus,
  type Transcript,
  type VideoInfo,
} from "@/lib/api";
import { notify } from "@/lib/notify";
import { VideoCard } from "./VideoCard";
import { TranscriptView } from "./TranscriptView";
import { WhisperProgress } from "./WhisperProgress";
import type { useWhisperJob } from "./useWhisperJob";

type Status = "idle" | "loadingInfo" | "loadingSubtitles" | "done" | "error";

/** Languages offered for Whisper (ISO 639-1), besides auto-detection. */
export const WHISPER_LANGUAGES = ["it", "en", "es", "fr", "de", "pt", "nl", "pl", "ru", "uk", "ro", "tr", "ar", "zh", "ja", "ko", "hi"];

interface Props {
  whisper: ReturnType<typeof useWhisperJob>;
}

export function TranscriptPage({ whisper }: Props) {
  const { t, i18n } = useTranslation();
  const [url, setUrl] = useState("");
  const [status, setStatus] = useState<Status>("idle");
  const [info, setInfo] = useState<VideoInfo | null>(null);
  const [trackIndex, setTrackIndex] = useState<number | null>(null);
  const [transcript, setTranscript] = useState<Transcript | null>(null);
  const [error, setError] = useState<AppError | null>(null);
  const [whisperLanguage, setWhisperLanguage] = useState<string>("auto");
  const [models, setModels] = useState<ModelStatus[]>([]);
  const [model, setModel] = useState<ModelId>("small");
  // Ignore results of requests superseded by a newer one.
  const requestId = useRef(0);

  const loadModels = useCallback(
    () =>
      Promise.all([api.getModels(), api.getSettings()]).then(
        ([m, s]) => {
          setModels(m);
          setModel(s.whisperModel);
        },
        () => {},
      ),
    [],
  );
  useEffect(() => {
    void loadModels();
  }, [loadModels]);

  const languageNames = useMemo(() => {
    try {
      return new Intl.DisplayNames([i18n.language], { type: "language" });
    } catch {
      return null;
    }
  }, [i18n.language]);

  const busy = status === "loadingInfo" || status === "loadingSubtitles";
  const job = whisper.job;
  const modelStatus = models.find((m) => m.id === model);

  const loadTrack = async (videoInfo: VideoInfo, index: number, id: number) => {
    setStatus("loadingSubtitles");
    setTranscript(null);
    try {
      const result = await api.getYoutubeTranscript(videoInfo.url, videoInfo.tracks[index]);
      if (id !== requestId.current) return;
      setTranscript(result);
      setStatus("done");
    } catch (e) {
      if (id !== requestId.current) return;
      setError(toAppError(e));
      setStatus("error");
    }
  };

  const submit = async (e: FormEvent) => {
    e.preventDefault();
    const id = ++requestId.current;
    whisper.reset();
    setError(null);
    setInfo(null);
    setTranscript(null);
    setTrackIndex(null);
    setStatus("loadingInfo");
    try {
      const videoInfo = await api.getVideoInfo(url.trim());
      if (id !== requestId.current) return;
      setInfo(videoInfo);
      setTrackIndex(videoInfo.defaultTrack);
      const lang = videoInfo.language?.split("-")[0];
      setWhisperLanguage(lang && WHISPER_LANGUAGES.includes(lang) ? lang : "auto");
      if (videoInfo.defaultTrack == null) {
        setStatus("done");
        return;
      }
      await loadTrack(videoInfo, videoInfo.defaultTrack, id);
    } catch (err) {
      if (id !== requestId.current) return;
      setError(toAppError(err));
      setStatus("error");
    }
  };

  const changeTrack = (index: number) => {
    if (!info) return;
    const id = ++requestId.current;
    setError(null);
    setTrackIndex(index);
    void loadTrack(info, index, id);
  };

  const runWhisper = async () => {
    if (!info) return;
    setError(null);
    const result = await whisper.start({
      url: info.url,
      model: null,
      language: whisperLanguage === "auto" ? null : whisperLanguage,
    });
    void loadModels(); // the model may have been downloaded
    if (result) {
      setTranscript(result);
      setStatus("done");
      void notify(t("whisper.notifyDone"), info.title);
    } else {
      void notify(t("whisper.notifyFailed"), info.title);
    }
  };

  const whisperBlocked = busy || job.running;

  return (
    <section data-testid="page-transcript" className="mx-auto flex max-w-4xl flex-col gap-5">
      <PageHeader title={t("transcript.title")} subtitle={t("transcript.subtitle")} />

      <form onSubmit={submit} className="flex gap-2">
        <label className="sr-only" htmlFor="video-url">
          {t("transcript.urlLabel")}
        </label>
        <input
          id="video-url"
          data-testid="url-input"
          type="text"
          inputMode="url"
          autoComplete="off"
          spellCheck={false}
          value={url}
          onChange={(e) => setUrl(e.target.value)}
          placeholder={t("transcript.urlPlaceholder")}
          className="flex-1 rounded-md border border-neutral-300 bg-white px-3 py-2 text-sm outline-none focus:border-neutral-500 dark:border-neutral-700 dark:bg-neutral-900"
        />
        <Button type="submit" variant="primary" disabled={whisperBlocked || url.trim() === ""} data-testid="submit">
          {t("transcript.submit")}
        </Button>
      </form>

      {busy && (
        <p role="status" data-testid="loading" className="flex items-center gap-2 text-sm text-neutral-500">
          <span className="h-3 w-3 animate-spin rounded-full border-2 border-neutral-400 border-t-transparent" />
          {status === "loadingInfo" ? t("transcript.loadingInfo") : t("transcript.loadingSubtitles")}
        </p>
      )}

      {error && <ErrorBox error={error} />}

      {info && (
        <>
          <VideoCard info={info} />
          {info.tracks.length > 0 && trackIndex != null && (
            <label className="flex items-center gap-2 text-sm">
              <span>{t("transcript.track")}</span>
              <select
                data-testid="track-select"
                value={trackIndex}
                disabled={whisperBlocked}
                onChange={(e) => changeTrack(Number(e.target.value))}
                className="rounded-md border border-neutral-300 bg-white px-2 py-1.5 dark:border-neutral-700 dark:bg-neutral-900"
              >
                {info.tracks.map((track, i) => (
                  <option key={`${track.key}-${track.auto}`} value={i}>
                    {track.name} ({track.auto ? t("transcript.trackAuto") : t("transcript.trackManual")})
                  </option>
                ))}
              </select>
            </label>
          )}
          {info.tracks.length === 0 && (
            <p data-testid="no-subtitles" className="rounded-lg bg-amber-50 p-4 text-sm text-amber-900 dark:bg-amber-950 dark:text-amber-100">
              {t("transcript.noSubtitles")}
            </p>
          )}

          <div className="flex flex-wrap items-center gap-3 rounded-lg border border-neutral-200 p-3 text-sm dark:border-neutral-800" data-testid="whisper-controls">
            <label className="flex items-center gap-2">
              <span>{t("whisper.language")}</span>
              <select
                data-testid="whisper-language"
                value={whisperLanguage}
                disabled={whisperBlocked}
                onChange={(e) => setWhisperLanguage(e.target.value)}
                className="rounded-md border border-neutral-300 bg-white px-2 py-1.5 dark:border-neutral-700 dark:bg-neutral-900"
              >
                <option value="auto">{t("whisper.auto")}</option>
                {WHISPER_LANGUAGES.map((l) => (
                  <option key={l} value={l}>
                    {languageNames?.of(l) ?? l}
                  </option>
                ))}
              </select>
            </label>
            <span className="text-xs text-neutral-500" data-testid="whisper-model-info">
              {t("whisper.modelInfo", { model })}
              {modelStatus && !modelStatus.installed &&
                ` · ${t("whisper.modelDownload", { model, size: formatBytes(modelStatus.sizeBytes, i18n.language) })}`}
            </span>
            <Button
              variant={info.tracks.length === 0 ? "primary" : "secondary"}
              disabled={whisperBlocked}
              onClick={() => void runWhisper()}
              data-testid="whisper"
              className="ml-auto"
            >
              {info.tracks.length === 0 ? t("whisper.transcribe") : t("whisper.retranscribe")}
            </Button>
          </div>
        </>
      )}

      {job.running && <WhisperProgress job={job} model={model} onCancel={whisper.cancel} />}
      {!job.running && job.error?.code === "cancelled" && (
        <p role="status" data-testid="whisper-cancelled" className="text-sm text-neutral-600 dark:text-neutral-400">
          {t("whisper.cancelled")}
        </p>
      )}
      {!job.running && job.error && job.error.code !== "cancelled" && <ErrorBox error={job.error} />}

      {transcript && info && status === "done" && !job.running && <TranscriptView transcript={transcript} info={info} />}
    </section>
  );
}
