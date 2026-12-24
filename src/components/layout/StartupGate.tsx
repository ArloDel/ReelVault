import { useState, type ReactNode } from "react";
import { useQuery } from "@tanstack/react-query";
import { X } from "lucide-react";
import { ErrorState } from "@/components/common/ErrorState";
import { Button } from "@/components/ui/button";
import { databaseStatus, type AppError } from "@/lib/api";
import { t } from "@/lib/i18n";

/** Shows the app only once its database is open, and says so when a backup had to step in. */
export function StartupGate({ children }: { children: ReactNode }) {
  const db = useQuery({ queryKey: ["database-status"], queryFn: databaseStatus, retry: false, staleTime: Infinity });
  const [noticeClosed, setNoticeClosed] = useState(false);

  if (db.isPending) return null;
  // Nothing else may call the backend: without a database every command would fail.
  if (db.isError) {
    return (
      <div className="h-screen bg-background">
        <ErrorState
          fullScreen
          title={t("startup.unavailable.title")}
          description={t("startup.unavailable.description")}
          detail={(db.error as unknown as AppError).message}
        />
      </div>
    );
  }

  const notice = db.data === "normal" || noticeClosed ? null : t(`startup.${db.data}`);
  return (
    // The player shows its film through the window, so nothing may be painted behind it.
    <div className="flex h-screen flex-col bg-background has-data-player:bg-transparent">
      {notice && (
        <div role="status" className="flex items-center gap-4 border-b bg-sidebar px-6 py-2 text-sm">
          <p className="flex-1">{notice}</p>
          <Button variant="ghost" size="icon-sm" aria-label={t("common.close")} onClick={() => setNoticeClosed(true)}>
            <X aria-hidden />
          </Button>
        </div>
      )}
      <div className="min-h-0 flex-1">{children}</div>
    </div>
  );
}
