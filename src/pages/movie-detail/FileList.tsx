import type { MovieFile, Resolution } from "@/lib/api";
import { formatClock, formatDateTime, formatSize } from "@/lib/format";
import { t } from "@/lib/i18n";

/** The same sizes as the resolution filter in the backend. */
function resolutionOf(width: number, height: number): Resolution {
  const long = Math.max(width, height);
  const short = Math.min(width, height);
  if (long >= 3200 || short >= 1800) return "uhd";
  if (long >= 1800 || short >= 1000) return "fhd";
  if (long >= 1200 || short >= 700) return "hd";
  return "sd";
}

/** The film's files. With more than one, the user picks which one to play. */
export function FileList({
  files,
  selected,
  onSelect,
}: {
  files: MovieFile[];
  selected: string;
  onSelect: (id: string) => void;
}) {
  if (files.length === 1) return <FileFacts file={files[0]} />;
  return (
    <fieldset>
      <legend className="text-sm text-muted-foreground">{t("detail.pickFile")}</legend>
      <div className="mt-3 divide-y rounded-lg border">
        {files.map((file) => (
          <label key={file.id} className="flex cursor-pointer gap-4 p-4 has-checked:bg-muted/50">
            <input
              type="radio"
              name="file"
              value={file.id}
              checked={file.id === selected}
              onChange={() => onSelect(file.id)}
              className="mt-0.5 size-4 shrink-0 accent-primary outline-none focus-visible:ring-3 focus-visible:ring-ring"
            />
            <FileFacts file={file} />
          </label>
        ))}
      </div>
    </fieldset>
  );
}

/** Where a file is and what is in it. */
export function FileFacts({ file }: { file: MovieFile }) {
  const facts = [
    [
      t("filter.resolution"),
      file.width && file.height && `${t(`resolution.${resolutionOf(file.width, file.height)}`)} (${file.width} x ${file.height})`,
    ],
    [t("detail.length"), file.durationSec && formatClock(file.durationSec)],
    [t("detail.size"), formatSize(file.fileSize)],
    [t("detail.container"), file.container],
    [t("detail.video"), file.videoCodec],
    [t("detail.audio"), file.audioCodec],
    [t("detail.modified"), formatDateTime(file.modifiedAt)],
  ].filter(([, value]) => value);

  return (
    <div className="min-w-0 flex-1 text-sm">
      <p className="font-medium break-words">{file.fileName}</p>
      <p className="mt-0.5 break-all text-muted-foreground select-text">{file.path}</p>
      {file.status !== "available" && <p className="mt-1 text-destructive">{t(`movie.status.${file.status}`)}</p>}
      {file.probeError && <p className="mt-1 text-destructive">{t("problems.unreadable")}</p>}
      <dl className="mt-3 flex flex-wrap gap-x-8 gap-y-2">
        {facts.map(([label, value]) => (
          <div key={label}>
            <dt className="text-xs text-muted-foreground">{label}</dt>
            <dd className="tabular-nums">{value}</dd>
          </div>
        ))}
      </dl>
    </div>
  );
}
