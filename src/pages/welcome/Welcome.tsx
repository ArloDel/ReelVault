import type { ReactNode } from "react";
import { useQuery } from "@tanstack/react-query";
import { FolderPlus } from "lucide-react";
import { ErrorState } from "@/components/common/ErrorState";
import { Button } from "@/components/ui/button";
import { useAddFolder } from "@/hooks/useAddFolder";
import { listLibraryFolders, type AppError } from "@/lib/api";
import { errorText, t } from "@/lib/i18n";

/** First run: one step, pick the folder that holds the films. */
export function Welcome() {
  const addFolder = useAddFolder();
  return (
    <main className="flex h-full flex-col items-center justify-center px-6 text-center">
      <p className="text-sm font-medium tracking-widest text-muted-foreground uppercase">ReelVault</p>
      <h1 className="mt-4 max-w-xl text-3xl font-semibold tracking-tight text-balance">{t("welcome.title")}</h1>
      <p className="mt-4 max-w-md text-balance text-muted-foreground">{t("welcome.description")}</p>
      <Button size="lg" className="mt-8 px-4" onClick={() => addFolder.mutate()} disabled={addFolder.isPending}>
        <FolderPlus aria-hidden />
        {t("folders.add")}
      </Button>
      <p className="mt-3 max-w-md text-xs text-muted-foreground">{t("welcome.hint")}</p>
      {addFolder.error && (
        <p role="alert" className="mt-6 max-w-md text-sm text-destructive">
          {errorText(addFolder.error)}
        </p>
      )}
    </main>
  );
}

/** Shows Welcome until the library has a folder. */
export function WelcomeGate({ children }: { children: ReactNode }) {
  const folders = useQuery({ queryKey: ["folders"], queryFn: listLibraryFolders });
  if (folders.isPending) return null;
  if (folders.isError) {
    return (
      <ErrorState
        fullScreen
        title={t("folders.loadFailed")}
        description={errorText(folders.error as unknown as AppError)}
      >
        <Button variant="outline" onClick={() => void folders.refetch()}>
          {t("common.retry")}
        </Button>
      </ErrorState>
    );
  }
  return folders.data.length === 0 ? <Welcome /> : children;
}
