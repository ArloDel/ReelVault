import { useId, useLayoutEffect, useRef, type ReactNode } from "react";
import { cn } from "@/lib/utils";

/** A window over the page, open for as long as it is rendered. Esc closes it and focus goes back. */
export function Modal({
  title,
  onClose,
  className,
  children,
}: {
  title: string;
  onClose: () => void;
  className?: string;
  children: ReactNode;
}) {
  const ref = useRef<HTMLDialogElement>(null);
  const id = useId();

  // Before the element leaves the page: only close() gives focus back.
  useLayoutEffect(() => {
    const dialog = ref.current!;
    dialog.showModal();
    // A form starts at its first field. Left alone, the browser may pick the part that scrolls.
    dialog.querySelector("input")?.focus();
    return () => dialog.close();
  }, []);

  return (
    <dialog
      ref={ref}
      onCancel={onClose}
      aria-labelledby={id}
      className={cn(
        "m-auto w-full max-w-sm rounded-xl border bg-popover p-6 text-popover-foreground shadow-xl backdrop:bg-black/60",
        className,
      )}
    >
      <h2 id={id} className="text-base font-semibold">
        {title}
      </h2>
      {children}
    </dialog>
  );
}
