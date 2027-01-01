import { useState } from "react";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { open } from "@tauri-apps/plugin-dialog";
import { Button } from "@/components/ui/button";
import { listProblemFiles, relinkMedia, type AppError, type LibraryFolder, type ProblemFile } from "@/lib/api";
import { errorText, t } from "@/lib/i18n";

const VIDEO_EXTENSIONS = ["mp4", "mkv", "avi", "mov", "wmv", "webm", "m4v"];

/** Files of a folder that are unreadable, and apart from them those that are gone. One that is gone can be pointed at its new place. */
export function ProblemFiles({ folder }: { folder: LibraryFolder }) {
  const files = useQuery({
    queryKey: ["problem-files", folder.id],
    queryFn: () => listProblemFiles(folder.id),
  });
  // Deleting a film is no mistake, so those do not ask for attention.
  const gone = files.data?.filter((file) => file.status === "missing") ?? [];
  const unreadable = files.data?.filter((file) => file.status !== "missing") ?? [];

  return [
    { label: "problems.count" as const, files: unreadable, color: "text-destructive" },
    { label: "problems.gone" as const, files: gone, color: "text-muted-foreground" },
  ].map(
    ({ label, files, color }) =>
      files.length > 0 && (
        <details key={label} className="group mt-4 rounded-lg border">
          <summary
            className={`cursor-pointer list-none px-4 py-2 text-sm font-medium marker:hidden [&::-webkit-details-marker]:hidden ${color}`}
          >
            {t(label, { count: files.length })}
          </summary>
          <ul className="divide-y border-t">
            {files.map((file) => (
              <ProblemRow key={file.id} file={file} folder={folder} />
            ))}
          </ul>
        </details>
      ),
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
