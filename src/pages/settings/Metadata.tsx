import { useEffect, useState } from "react";
import { useMutation } from "@tanstack/react-query";
import { ConfirmDialog } from "@/components/common/ConfirmDialog";
import { Button } from "@/components/ui/button";
import { useSettings, useUpdateSetting } from "@/hooks/useSettings";
import { onMetadataProgress, refreshMetadata, type AppError } from "@/lib/api";
import { t } from "@/lib/i18n";
import { inputClass } from "@/pages/movie-detail/EditMetadataDialog";
import { Row, Section, SwitchSetting } from "./fields";

/** Where the details of films come from. */
export function Metadata() {
  return (
    <Section title="settings.metadata">
      <SwitchSetting name="metadataEnabled" hint="settings.metadataEnabledHint" />
      <TmdbKey />
      <RefreshAll />
    </Section>
  );
}

function TmdbKey() {
  const saved = useSettings().data?.hasTmdbKey;
  const update = useUpdateSetting();
  const [key, setKey] = useState("");
  const [editing, setEditing] = useState(false);
  const [removing, setRemoving] = useState(false);

  if (saved && !editing) {
    return (
      <Row label={t("key.label")} hint={t("settings.key.saved")} error={update.error}>
        <span className="self-center px-2 tracking-widest text-muted-foreground" aria-hidden>
          ••••••••••••
        </span>
        <Button id="tmdb-key" variant="outline" onClick={() => setEditing(true)}>
          {t("settings.key.change")}
        </Button>
        <Button variant="destructive" disabled={update.isPending} onClick={() => setRemoving(true)}>
          {t("settings.key.remove")}
        </Button>
        <ConfirmDialog
          open={removing}
          title={t("settings.key.removeTitle")}
          description={t("settings.key.removeConfirm")}
          confirmLabel={t("settings.key.remove")}
          onConfirm={() => update.mutate(["tmdbApiKey", null])}
          onClose={() => setRemoving(false)}
        />
      </Row>
    );
  }
  return (
    <form
      onSubmit={(event) => {
        event.preventDefault();
        update.mutate(["tmdbApiKey", key], {
          onSuccess: () => {
            setKey("");
            setEditing(false);
          },
        });
      }}
    >
      <Row label={t("key.label")} hint={t("key.hint")} error={update.error} htmlFor="tmdb-key">
        <input
          id="tmdb-key"
          type="password"
          autoFocus={editing}
          value={key}
          autoComplete="off"
          spellCheck={false}
          aria-describedby="tmdb-key-hint"
          className={`${inputClass} w-56`}
          onChange={(e) => setKey(e.target.value)}
        />
        <Button type="submit" disabled={update.isPending || !key.trim()}>
          {t("common.save")}
        </Button>
        {editing && (
          <Button variant="outline" onClick={() => setEditing(false)}>
            {t("common.cancel")}
          </Button>
        )}
      </Row>
    </form>
  );
}

function RefreshAll() {
  const [progress, setProgress] = useState<{ done: number; total: number; error: AppError | null } | null>(null);
  const refresh = useMutation<void, AppError>({ mutationFn: () => refreshMetadata() });
  useEffect(() => {
    const listening = onMetadataProgress(setProgress);
    return () => void listening.then((stop) => stop());
  }, []);
  const running = progress !== null && !progress.error && progress.done < progress.total;
  return (
    <Row
      label={t("settings.refresh")}
      hint={
        <span role="status">
          {progress ? t("settings.refresh.progress", { done: progress.done, total: progress.total }) : t("settings.refreshHint")}
        </span>
      }
      error={refresh.error ?? progress?.error}
    >
      <Button variant="outline" disabled={running || refresh.isPending} onClick={() => refresh.mutate()}>
        {t("settings.refresh.action")}
      </Button>
    </Row>
  );
}
