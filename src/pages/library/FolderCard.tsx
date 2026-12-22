import { useState } from "react";
import { useQueryClient } from "@tanstack/react-query";
import { open } from "@tauri-apps/plugin-dialog";
import { Folder, X } from "lucide-react";
import { ConfirmDialog } from "@/components/common/ConfirmDialog";
import { Button } from "@/components/ui/button";
import { useScan } from "@/hooks/useScan";
import {
  addExcludedFolder,
  removeExcludedFolder,
  removeLibraryFolder,
  scanLibrary,
  setFolderEnabled,
  type AppError,
  type LibraryFolder,
} from "@/lib/api";
import { formatDateTime } from "@/lib/format";
import { errorText, t } from "@/lib/i18n";
import { ProblemFiles } from "./ProblemFiles";

/** One library folder and everything the user can do with it. */
export function FolderCard({ folder }: { folder: LibraryFolder }) {
  const queryClient = useQueryClient();
  const scan = useScan();
  const [error, setError] = useState<AppError | null>(null);
  const [busy, setBusy] = useState(false);
  const [confirmRemove, setConfirmRemove] = useState(false);
  const reachable = folder.status === "available";

  async function act(step: () => Promise<unknown>) {
    setBusy(true);
    setError(null);
    try {
      await step();
    } catch (e) {
      setError(e as AppError);
    } finally {
      setBusy(false);
      await queryClient.invalidateQueries({ queryKey: ["folders"] });
    }
  }

  async function exclude() {
    const path = await open({ directory: true, title: t("folders.excludePick"), defaultPath: folder.path });
    if (path) await act(() => addExcludedFolder(folder.id, path));
  }

  const status = !folder.isEnabled ? t("folders.off") : reachable ? null : t(`folders.status.${folder.status}`);

  return (
    <li className="rounded-xl border bg-card p-5">
      <div className="flex items-start gap-4">
        <Folder className="mt-0.5 size-5 shrink-0 text-muted-foreground" aria-hidden />
        <div className="min-w-0 flex-1">
          <div className="flex flex-wrap items-baseline gap-x-3 gap-y-1">
            <h2 className="font-medium">{folder.name}</h2>
            {status && (
              <span
                className={`rounded-full px-2 py-0.5 text-xs ${folder.isEnabled ? "bg-destructive/15 text-destructive" : "bg-muted text-muted-foreground"}`}
              >
                {status}
              </span>
            )}
          </div>
          <p className="mt-1 truncate text-sm text-muted-foreground" title={folder.path}>
            {folder.path}
          </p>
          <p className="mt-1 text-xs text-muted-foreground">
            {folder.lastScannedAt
              ? t("folders.lastScan", { time: formatDateTime(folder.lastScannedAt) })
              : t("folders.neverScanned")}
          </p>
        </div>
      </div>

      <div className="mt-4 flex flex-wrap gap-2">
        <Button
          variant="outline"
          size="sm"
          disabled={busy || scan.running || !folder.isEnabled || !reachable}
          onClick={() => void act(() => scanLibrary(folder.id))}
        >
          {t("folders.rescan")}
        </Button>
        <Button
          variant="outline"
          size="sm"
          disabled={busy}
          onClick={() => void act(() => setFolderEnabled(folder.id, !folder.isEnabled))}
        >
          {folder.isEnabled ? t("folders.turnOff") : t("folders.turnOn")}
        </Button>
        <Button variant="outline" size="sm" disabled={busy || !reachable} onClick={() => void exclude()}>
          {t("folders.exclude")}
        </Button>
        <Button variant="destructive" size="sm" disabled={busy} onClick={() => setConfirmRemove(true)}>
          {t("folders.remove")}
        </Button>
      </div>

      {error && (
        <p role="alert" className="mt-3 text-sm text-destructive">
          {errorText(error)}
        </p>
      )}

      {folder.excluded.length > 0 && (
        <div className="mt-4">
          <h3 className="text-xs font-medium text-muted-foreground">{t("folders.excluded")}</h3>
          <ul className="mt-2 flex flex-wrap gap-2">
            {folder.excluded.map((excluded) => (
              <li key={excluded.id} className="flex items-center gap-1 rounded-md bg-muted py-0.5 pr-0.5 pl-2 text-xs">
                {excluded.relPath}
                <Button
                  variant="ghost"
                  size="icon-xs"
                  disabled={busy}
                  aria-label={t("folders.unexclude", { path: excluded.relPath })}
                  onClick={() => void act(() => removeExcludedFolder(excluded.id))}
                >
                  <X aria-hidden />
                </Button>
              </li>
            ))}
          </ul>
        </div>
      )}

      <ProblemFiles folder={folder} />

      <ConfirmDialog
        open={confirmRemove}
        title={t("folders.removeTitle", { name: folder.name })}
        description={t("folders.removeConfirm")}
        confirmLabel={t("folders.remove")}
        onConfirm={() => void act(() => removeLibraryFolder(folder.id))}
        onClose={() => setConfirmRemove(false)}
      />
    </li>
  );
}
