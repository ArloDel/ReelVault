import type { ReactNode } from "react";
import { TriangleAlert } from "lucide-react";
import { cn } from "@/lib/utils";

/** Something failed and the page cannot show its content. */
export function ErrorState({
  title,
  description,
  detail,
  fullScreen = false,
  children,
}: {
  title: string;
  description: string;
  /** Technical text for a bug report, shown small. */
  detail?: string;
  /** Takes the whole window, for errors that stop the app. */
  fullScreen?: boolean;
  /** Actions, such as a retry button. */
  children?: ReactNode;
}) {
  return (
    <div
      role="alert"
      className={cn("flex flex-col items-center px-6 py-16 text-center", fullScreen && "h-full justify-center")}
    >
      <TriangleAlert className="size-10 text-destructive" strokeWidth={1.5} aria-hidden />
      <h2 className="mt-4 text-lg font-semibold tracking-tight">{title}</h2>
      <p className="mt-2 max-w-md text-sm text-balance text-muted-foreground">{description}</p>
      {detail && (
        <p className="mt-4 max-w-lg rounded-md bg-muted px-3 py-2 font-mono text-xs break-all text-muted-foreground select-text">
          {detail}
        </p>
      )}
      {children && <div className="mt-6 flex gap-2">{children}</div>}
    </div>
  );
}
