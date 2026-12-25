import { useEffect, useState } from "react";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { CircleAlert, CircleCheck, LoaderCircle, X } from "lucide-react";
import { Link } from "react-router";
import { Button } from "@/components/ui/button";
import { isSilent, useScan } from "@/hooks/useScan";
import { cancelScan, listLibraryFolders } from "@/lib/api";
import { errorText, t } from "@/lib/i18n";

/** The background scan, under every page: progress while it runs, then what it found. */
export function ScanStatus() {
  const scan = useScan();
  const queryClient = useQueryClient();
  const folders = useQuery({ queryKey: ["folders"], queryFn: listLibraryFolders });
  const [dismissed, setDismissed] = useState<object | null>(null);

  // A finished scan changes folders, files and films alike.
  useEffect(() => {
    if (scan.summary) void queryClient.invalidateQueries();
  }, [scan.summary, queryClient]);

  if (isSilent(scan)) return null;

  if (scan.running) {
    return (
      <footer role="status" className="flex items-center gap-4 border-t bg-sidebar px-8 py-3 text-sm">
        <LoaderCircle className="size-4 shrink-0 animate-spin text-muted-foreground" aria-hidden />
        <div className="min-w-0 flex-1">
          <div className="flex items-baseline gap-3">
            <span className="font-medium">{t("scan.running")}</span>
            {scan.total > 0 && (
              <span className="text-muted-foreground tabular-nums">
                {t("scan.progress", { done: scan.done, total: scan.total })}
              </span>
            )}
            <span className="min-w-0 truncate text-muted-foreground">{scan.currentFile}</span>
          </div>
          {scan.total > 0 ? (
            <progress
              className="mt-2 block h-1 w-full appearance-none overflow-hidden rounded-full [&::-webkit-progress-bar]:bg-muted [&::-webkit-progress-value]:bg-primary"
              value={scan.done}
              max={scan.total}
              aria-label={t("scan.running")}
            />
          ) : (
            // Still listing the files: the total is not known yet.
            <div className="mt-2 h-1 w-full animate-pulse rounded-full bg-muted-foreground/40" aria-hidden />
          )}
        </div>
        <Button variant="outline" size="sm" onClick={() => void cancelScan()}>
          {t("scan.stop")}
        </Button>
      </footer>
    );
  }

  const { summary, folderErrors } = scan;
  if (!summary || dismissed === summary) return null;

  const unreadable = summary.errors.length;
  const trouble = unreadable > 0 || folderErrors.some((e) => e.code !== "SCAN_CANCELLED");
  const nameOf = (id: string | null) => folders.data?.find((f) => f.id === id)?.name;
  const Icon = trouble ? CircleAlert : CircleCheck;

  return (
    <footer role="status" className="flex items-start gap-4 border-t bg-sidebar px-8 py-3 text-sm">
      <Icon
        className={`mt-0.5 size-4 shrink-0 ${trouble ? "text-destructive" : "text-muted-foreground"}`}
        aria-hidden
      />
      <div className="min-w-0 flex-1 space-y-1">
        <p>
          <span className="font-medium">{t("scan.done")}</span>{" "}
          <span className="text-muted-foreground">{t("scan.result", { added: summary.added, updated: summary.updated, moved: summary.moved, missing: summary.missing })}</span>
        </p>
        {folderErrors.map((error) => (
          <p key={`${error.folderId}-${error.code}`} className="text-muted-foreground">
            {nameOf(error.folderId) && <span className="text-foreground">{nameOf(error.folderId)}: </span>}
            {errorText(error)}
          </p>
        ))}
        {unreadable > 0 && (
          <p>
            {t("scan.fileErrors", { count: unreadable })}{" "}
            <Link to="/library" className="text-primary underline-offset-4 hover:underline">
              {t("scan.details")}
            </Link>
          </p>
        )}
      </div>
      <Button variant="ghost" size="icon-sm" aria-label={t("common.close")} onClick={() => setDismissed(summary)}>
        <X aria-hidden />
      </Button>
    </footer>
  );
}
