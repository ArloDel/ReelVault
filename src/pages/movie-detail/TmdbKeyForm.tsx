import { useId, useState } from "react";
import { useMutation, useQueryClient } from "@tanstack/react-query";
import { Button } from "@/components/ui/button";
import { updateSetting, type AppError } from "@/lib/api";
import { errorText, t } from "@/lib/i18n";
import { inputClass } from "./EditMetadataDialog";

/** Asks for the user's own TMDB key. */
// ponytail: stands in for the settings page. Task 15 replaces it.
export function TmdbKeyForm({ problem, onSaved }: { problem: string; onSaved: () => void }) {
  const id = useId();
  const queryClient = useQueryClient();
  const [key, setKey] = useState("");
  const save = useMutation<void, AppError>({
    mutationFn: () => updateSetting("tmdbApiKey", key),
    onSuccess: async () => {
      await queryClient.invalidateQueries({ queryKey: ["settings"] });
      onSaved();
    },
  });

  return (
    <form
      className="p-6"
      onSubmit={(event) => {
        event.preventDefault();
        save.mutate();
      }}
    >
      <p role="alert" className="text-sm">
        {save.error ? errorText(save.error) : problem}
      </p>
      <label htmlFor={id} className="mt-4 mb-1 block text-sm">
        {t("key.label")}
      </label>
      <div className="flex gap-3">
        <input
          id={id}
          type="password"
          required
          value={key}
          autoComplete="off"
          spellCheck={false}
          aria-describedby={`${id}hint`}
          className={inputClass}
          onChange={(e) => setKey(e.target.value)}
        />
        <Button type="submit" disabled={save.isPending || !key.trim()}>
          {t("key.save")}
        </Button>
      </div>
      <p id={`${id}hint`} className="mt-2 text-sm text-muted-foreground">
        {t("key.hint")}
      </p>
    </form>
  );
}
