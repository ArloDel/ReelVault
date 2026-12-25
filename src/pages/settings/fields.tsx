import { useId, type ReactNode } from "react";
import { useSettings, useUpdateSetting } from "@/hooks/useSettings";
import type { AppError, Settings } from "@/lib/api";
import { errorText, t } from "@/lib/i18n";

export function Section({ title, children }: { title: string; children: ReactNode }) {
  const id = useId();
  return (
    <section aria-labelledby={id} className="gap-10 border-t py-6 lg:grid lg:grid-cols-[8rem_1fr]">
      <h2 id={id} className="py-3 font-medium">
        {t(title)}
      </h2>
      <div className="min-w-0">{children}</div>
    </section>
  );
}

/** A setting: what it is on the left, the way to change it on the right. */
export function Row({
  label,
  hint,
  error,
  htmlFor,
  children,
}: {
  label: string;
  hint?: ReactNode;
  error?: AppError | null;
  /** Id of the control. The hint gets the same id with `-hint` after it. */
  htmlFor?: string;
  children?: ReactNode;
}) {
  return (
    <div className="flex min-h-14 items-center gap-6 py-3">
      <div className="min-w-0 flex-1 text-sm">
        {htmlFor ? <label htmlFor={htmlFor}>{label}</label> : <p>{label}</p>}
        {hint && (
          <div id={htmlFor && `${htmlFor}-hint`} className="mt-0.5 text-muted-foreground">
            {hint}
          </div>
        )}
        {error && (
          <p role="alert" className="mt-0.5 text-destructive">
            {errorText(error)}
          </p>
        )}
      </div>
      {children && <div className="flex shrink-0 gap-2">{children}</div>}
    </div>
  );
}

export function SwitchRow({
  label,
  hint,
  error,
  checked,
  onChange,
}: {
  label: string;
  hint?: string;
  error?: AppError | null;
  /** Undefined while it is not known yet. */
  checked: boolean | undefined;
  onChange: (checked: boolean) => void;
}) {
  const id = useId();
  return (
    <Row label={label} hint={hint} error={error} htmlFor={id}>
      <input
        id={id}
        type="checkbox"
        role="switch"
        aria-describedby={hint && `${id}-hint`}
        disabled={checked === undefined}
        checked={checked ?? false}
        onChange={(e) => onChange(e.target.checked)}
        className="relative h-5 w-9 cursor-pointer appearance-none rounded-full bg-muted-foreground/60 outline-none transition-colors before:absolute before:top-0.5 before:left-0.5 before:size-4 before:rounded-full before:bg-background before:transition-transform checked:bg-primary checked:before:translate-x-4 focus-visible:ring-3 focus-visible:ring-ring motion-reduce:before:transition-none disabled:cursor-default disabled:opacity-50"
      />
    </Row>
  );
}

type Choice = Exclude<keyof Settings, "hasTmdbKey">;

/** One stored choice, shown as the user wants it even before it is saved. */
function useChoice(name: Choice) {
  const settings = useSettings();
  const update = useUpdateSetting();
  return {
    value: update.isPending ? update.variables[1] : settings.data?.[name],
    error: update.error ?? settings.error,
    set: (value: string | number | boolean, onSaved?: () => void) =>
      update.mutate([name, value], { onSuccess: onSaved }),
  };
}

export function SwitchSetting({ name, hint }: { name: Choice; hint?: string }) {
  const { value, error, set } = useChoice(name);
  return (
    <SwitchRow
      label={t(`settings.${name}`)}
      hint={hint && t(hint)}
      error={error}
      checked={value as boolean | undefined}
      onChange={set}
    />
  );
}

export function SelectSetting<T extends string | number>({
  name,
  hint,
  options,
  onSaved,
}: {
  name: Choice;
  hint?: string;
  options: { value: T; label: string }[];
  onSaved?: (value: T) => void;
}) {
  const id = useId();
  const { value, error, set } = useChoice(name);
  return (
    <Row label={t(`settings.${name}`)} hint={hint && t(hint)} error={error} htmlFor={id}>
      <select
        id={id}
        aria-describedby={hint && `${id}-hint`}
        disabled={value === undefined}
        value={String(value ?? "")}
        onChange={(e) => {
          const picked = options.find((option) => String(option.value) === e.target.value)!.value;
          set(picked, () => onSaved?.(picked));
        }}
        className="h-8 w-56 rounded-lg border border-input bg-background px-2 text-sm outline-none focus-visible:border-ring focus-visible:ring-3 focus-visible:ring-ring/50 disabled:opacity-50 dark:bg-popover"
      >
        {options.map((option) => (
          <option key={option.value} value={option.value}>
            {option.label}
          </option>
        ))}
      </select>
    </Row>
  );
}
