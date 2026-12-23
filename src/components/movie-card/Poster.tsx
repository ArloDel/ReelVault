import { useState } from "react";
import { convertFileSrc } from "@tauri-apps/api/core";
import { cn } from "@/lib/utils";

/** Old films are warm, new ones cool, so a shelf without posters still shows its eras. */
function decadeColor(year: number | null): string {
  if (!year) return "oklch(0.3 0 0)";
  const decades = Math.min(Math.max(Math.floor(year / 10) - 195, 0), 8);
  return `oklch(0.34 0.07 ${50 + decades * 30})`;
}

/** The poster, or the film's title as its own cover when there is none. */
export function Poster({
  path,
  title,
  year,
  className,
}: {
  /** A saved image, or the address of one on TMDB. */
  path: string | null;
  title: string;
  year: number | null;
  className?: string;
}) {
  const [broken, setBroken] = useState<string | null>(null);
  const frame = cn("@container aspect-2/3 w-full overflow-hidden rounded-lg", className);
  if (path && path !== broken) {
    return (
      <div className={cn(frame, "bg-muted")}>
        <img
          src={path.startsWith("https:") ? path : convertFileSrc(path)}
          referrerPolicy="no-referrer"
          alt=""
          loading="lazy"
          decoding="async"
          className="size-full object-cover"
          onError={() => setBroken(path)}
        />
      </div>
    );
  }
  return (
    <div aria-hidden className={cn(frame, "text-white")} style={{ backgroundColor: decadeColor(year) }}>
      <p className="line-clamp-6 p-[8cqi] text-[12cqi] leading-[1.1] font-semibold tracking-tight break-words hyphens-auto">
        {title}
      </p>
    </div>
  );
}
