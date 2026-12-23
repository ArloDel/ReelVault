import { useState } from "react";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { open } from "@tauri-apps/plugin-dialog";
import { Button } from "@/components/ui/button";
import { listProblemFiles, relinkMedia, type AppError, type LibraryFolder, type ProblemFile } from "@/lib/api";
import { errorText, t } from "@/lib/i18n";

const VIDEO_EXTENSIONS = ["mp4", "mkv", "avi", "mov", "wmv", "webm", "m4v"];

/** Files of a folder that are missing or unreadable. A missing one can be pointed at its new place. */
export function ProblemFiles({ folder }: { folder: LibraryFolder }) {
  const files = useQuery({
    queryKey: ["problem-files", folder.id],
    queryFn: () => listProblemFiles(folder.id),
  });
  if (!files.data?.length) return null;

  return (
    <details className="group mt-4 rounded-lg border">
      <summary className="cursor-pointer list-none px-4 py-2 text-sm font-medium text-destructive marker:hidden [&::-webkit-details-marker]:hidden">
        {t("problems.count", { count: files.data.length })}
      </summary>
      <ul className="divide-y border-t">
        {files.data.map((file) => (
          <ProblemRow key={file.id} file={file} folder={folder} />
        ))}
      </ul>
    </details>
  );
}

function ProblemRow({ file, folder }: { file: ProblemFile; folder: LibraryFolder }) {
  const queryClient = useQueryClient();
  const [error, setError] = useState<AppError | null>(null);
  const [busy, setBusy] = useState(false);
  const missing = file.status === "missing";

  async function relink() {
    const path = await open({
      title: t("problems.relinkTitle", { title: file.movieTitle }),
      defaultPath: folder.path,
      filters: [{ name: t("problems.videoFiles"), extensions: VIDEO_EXTENSIONS }],
    });
    if (!path) return;
    setBusy(true);
    setError(null);
    try {
      await relinkMedia(file.id, path);
      await queryClient.invalidateQueries({ queryKey: ["problem-files", folder.id] });
    } catch (e) {
      setError(e as AppError);
    } finally {
      setBusy(false);
    }
  }

  return (
    <li className="flex items-start gap-4 px-4 py-3 text-sm">
      <div className="min-w-0 flex-1">
        <p className="truncate font-medium">{file.movieTitle}</p>
        <p className="truncate text-xs text-muted-foreground">{file.relPath}</p>
        <p className="mt-1 text-xs text-muted-foreground">
          {missing ? t("problems.missing") : t("problems.unreadable")}
          {file.probeError && <span className="block font-mono break-all">{file.probeError}</span>}
        </p>
        {error && (
          <p role="alert" className="mt-1 text-xs text-destructive">
            {errorText(error)}
          </p>
        )}
      </div>
      {missing && (
        <Button variant="outline" size="sm" onClick={() => void relink()} disabled={busy}>
          {t("problems.relink")}
        </Button>
      )}
    </li>
  );
}
