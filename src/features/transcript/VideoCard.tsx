import type { VideoInfo } from "@/lib/api";
import { formatTimestamp } from "@/lib/api";

type VideoCardInfo = Pick<VideoInfo, "title" | "channel" | "durationSecs" | "thumbnail">;

export function VideoCard({ info }: { info: VideoCardInfo }) {
  return (
    <div
      data-testid="video-card"
      className="flex gap-4 rounded-lg border border-neutral-200 bg-white p-3 dark:border-neutral-800 dark:bg-neutral-900"
    >
      {info.thumbnail && (
        <img src={info.thumbnail} alt="" className="h-20 w-36 shrink-0 rounded object-cover" loading="lazy" />
      )}
      <div className="min-w-0">
        <p className="line-clamp-2 font-medium" data-testid="video-title">
          {info.title}
        </p>
        <p className="mt-1 text-sm text-neutral-500">
          {[info.channel, info.durationSecs != null ? formatTimestamp(info.durationSecs * 1000) : null]
            .filter(Boolean)
            .join(" · ")}
        </p>
      </div>
    </div>
  );
}
