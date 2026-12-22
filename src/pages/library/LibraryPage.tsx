import { useMutation, useQuery } from "@tanstack/react-query";
import { FolderPlus, RefreshCw } from "lucide-react";
import { Button } from "@/components/ui/button";
import { useAddFolder } from "@/hooks/useAddFolder";
import { useScan } from "@/hooks/useScan";
import { listLibraryFolders, scanLibrary, type AppError } from "@/lib/api";
import { errorText, t } from "@/lib/i18n";
import { FolderCard } from "./FolderCard";

/** Library management: the folders ReelVault reads and the files that need the user. */
export function LibraryPage() {
  const folders = useQuery({ queryKey: ["folders"], queryFn: listLibraryFolders });
  const scan = useScan();
  const addFolder = useAddFolder();
  const scanAll = useMutation<void, AppError>({ mutationFn: () => scanLibrary() });
  const error = addFolder.error ?? scanAll.error;

  return (
    <div className="mx-auto max-w-3xl">
      <header className="flex flex-wrap items-end gap-4">
        <div className="flex-1">
          <h1 className="text-2xl font-semibold tracking-tight">{t("nav.library")}</h1>
          <p className="mt-1 text-sm text-muted-foreground">{t("library.description")}</p>
        </div>
        <Button variant="outline" disabled={scan.running || scanAll.isPending} onClick={() => scanAll.mutate()}>
          <RefreshCw aria-hidden />
          {t("library.scanAll")}
        </Button>
        <Button disabled={addFolder.isPending} onClick={() => addFolder.mutate()}>
          <FolderPlus aria-hidden />
          {t("folders.add")}
        </Button>
      </header>

      {error && (
        <p role="alert" className="mt-4 text-sm text-destructive">
          {errorText(error)}
        </p>
      )}

      <ul className="mt-8 space-y-4">
        {folders.data?.map((folder) => (
          <FolderCard key={folder.id} folder={folder} />
        ))}
      </ul>
    </div>
  );
}
