import { useRef, useState, type FormEvent } from "react";
import { useTranslation } from "react-i18next";
import { PageHeader } from "@/components/PageHeader";
import { Button } from "@/components/Button";
import { ErrorBox } from "@/components/ErrorBox";
import { api, toAppError, type AppError, type Transcript, type VideoInfo } from "@/lib/api";
import { VideoCard } from "./VideoCard";
import { TranscriptView } from "./TranscriptView";

type Status = "idle" | "loadingInfo" | "loadingSubtitles" | "done" | "error";

export function TranscriptPage() {
  const { t } = useTranslation();
  const [url, setUrl] = useState("");
  const [status, setStatus] = useState<Status>("idle");
  const [info, setInfo] = useState<VideoInfo | null>(null);
  const [trackIndex, setTrackIndex] = useState<number | null>(null);
  const [transcript, setTranscript] = useState<Transcript | null>(null);
  const [error, setError] = useState<AppError | null>(null);
  // Ignore results of requests superseded by a newer one.
  const requestId = useRef(0);

  const busy = status === "loadingInfo" || status === "loadingSubtitles";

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
        <Button type="submit" variant="primary" disabled={busy || url.trim() === ""} data-testid="submit">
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
          <div className="flex flex-wrap items-center gap-3">
            {info.tracks.length > 0 && trackIndex != null && (
              <label className="flex items-center gap-2 text-sm">
                <span>{t("transcript.track")}</span>
                <select
                  data-testid="track-select"
                  value={trackIndex}
                  disabled={busy}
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
            <Button disabled data-testid="whisper" title={t("common.soon")} className="ml-auto">
              {t("transcript.whisper")} · {t("common.soon")}
            </Button>
          </div>
          {info.tracks.length === 0 && (
            <p data-testid="no-subtitles" className="rounded-lg bg-amber-50 p-4 text-sm text-amber-900 dark:bg-amber-950 dark:text-amber-100">
              {t("transcript.noSubtitles")}
            </p>
          )}
        </>
      )}

      {transcript && info && status === "done" && <TranscriptView transcript={transcript} info={info} />}
    </section>
  );
}
