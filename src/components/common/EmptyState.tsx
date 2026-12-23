import type { ReactNode } from "react";
import type { LucideIcon } from "lucide-react";

/** A page or section with nothing in it yet, and what the user can do about it. */
export function EmptyState({
  icon: Icon,
  title,
  description,
  children,
}: {
  icon: LucideIcon;
  title: string;
  description?: string;
  /** Actions, such as a button. */
  children?: ReactNode;
}) {
  return (
    <div className="flex flex-col items-center px-6 py-16 text-center">
      <Icon className="size-10 text-muted-foreground" strokeWidth={1.5} aria-hidden />
      <h2 className="mt-4 text-lg font-semibold tracking-tight">{title}</h2>
      {description && <p className="mt-2 max-w-md text-sm text-balance text-muted-foreground">{description}</p>}
      {children && <div className="mt-6 flex gap-2">{children}</div>}
    </div>
  );
}
