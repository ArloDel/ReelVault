import { useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { open, save } from "@tauri-apps/plugin-dialog";
import { ConfirmDialog } from "@/components/common/ConfirmDialog";
import { Button } from "@/components/ui/button";
import {
  clearArtworkCache,
  exportLibrary,
  getStorageInfo,
  importLibrary,
  openStorageFolder,
  type AppError,
  type StorageInfo,
} from "@/lib/api";
import { formatDateTime, formatSize } from "@/lib/format";
import { t } from "@/lib/i18n";
import { Row, Section } from "./fields";

/** Where the app keeps its data, and ways to take it along. */
export function Storage() {
  const queryClient = useQueryClient();
  const [clearing, setClearing] = useState(false);
  const info = useQuery<StorageInfo, AppError>({ queryKey: ["storage"], queryFn: getStorageInfo, staleTime: 0 });
  const show = useMutation<void, AppError, boolean>({ mutationFn: openStorageFolder });
  const clear = useMutation<void, AppError>({
    mutationFn: clearArtworkCache,
    onSettled: () => queryClient.invalidateQueries(),
  });
  if (!info.data) {
    return (
      <Section title="settings.storage">
        <Row label={t("settings.database")} error={info.error} />
      </Section>
    );
  }
  const { databasePath, databaseBytes, cachePath, cacheBytes, lastBackupAt } = info.data;

  return (
    <Section title="settings.storage">
      <Row
        label={t("settings.database")}
        hint={<Place path={databasePath} bytes={databaseBytes} />}
        error={show.variables === false ? show.error : null}
      >
        <Button variant="outline" onClick={() => show.mutate(false)}>
          {t("settings.openFolder")}
        </Button>
      </Row>
      <Row
        label={t("settings.cache")}
        hint={<Place path={cachePath} bytes={cacheBytes} />}
        error={clear.error ?? (show.variables ? show.error : null)}
      >
        <Button variant="outline" onClick={() => show.mutate(true)}>
          {t("settings.openFolder")}
        </Button>
        <Button variant="destructive" disabled={!cacheBytes || clear.isPending} onClick={() => setClearing(true)}>
          {t("settings.cache.clear")}
        </Button>
        <ConfirmDialog
          open={clearing}
          title={t("settings.cache.clearTitle")}
          description={t("settings.cache.clearConfirm")}
          confirmLabel={t("settings.cache.clear")}
          onConfirm={() => clear.mutate()}
          onClose={() => setClearing(false)}
        />
      </Row>
      <Row
        label={t("settings.backup")}
        hint={lastBackupAt ? t("settings.backupHint", { time: formatDateTime(lastBackupAt) }) : t("settings.backupNone")}
      />
      <Transfer />
    </Section>
  );
}

function Place({ path, bytes }: { path: string; bytes: number }) {
  return (
    <>
      <p className="break-all select-text">{path}</p>
      <p className="tabular-nums">{formatSize(bytes)}</p>
    </>
  );
}

function Transfer() {
  const queryClient = useQueryClient();
  const filters = [{ name: t("settings.exportFile"), extensions: ["json"] }];
  // Each gives the sentence to show afterwards, or null when the user changed their mind.
  const work = useMutation<string | null, AppError, "export" | "import">({
    mutationFn: async (kind) => {
      if (kind === "export") {
        const path = await save({ filters, defaultPath: `reelvault-${new Date().toLocaleDateString("sv")}.json` });
        if (!path) return null;
        await exportLibrary(path);
        return t("settings.exported", { path });
      }
      const path = await open({ filters });
      if (!path) return null;
      const summary = await importLibrary(path);
      await queryClient.invalidateQueries();
      return t(summary.unmatched ? "settings.importedMissing" : "settings.imported", summary);
    },
  });
  return (
    <>
      <Row label={t("settings.transfer")} hint={t("settings.transferHint")} error={work.error}>
        <Button variant="outline" disabled={work.isPending} onClick={() => work.mutate("export")}>
          {t("settings.export")}
        </Button>
        <Button variant="outline" disabled={work.isPending} onClick={() => work.mutate("import")}>
          {t("settings.import")}
        </Button>
      </Row>
      <p role="status" className="text-sm break-words not-empty:pb-3">
        {work.data}
      </p>
    </>
  );
}
