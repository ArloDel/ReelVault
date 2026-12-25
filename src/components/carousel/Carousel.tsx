import { Children, useEffect, useId, useState, type KeyboardEvent, type ReactNode } from "react";
import { ChevronLeft, ChevronRight } from "lucide-react";
import { Link } from "react-router";
import { Button } from "@/components/ui/button";
import { useScrollMemory } from "@/hooks/useScrollMemory";
import { t } from "@/lib/i18n";
import { cn } from "@/lib/utils";

/** A row that scrolls sideways: by wheel or touch, with its buttons, or with the arrow keys from link to link. */
export function Carousel({
  title,
  to,
  itemClassName,
  children,
}: {
  title: string;
  /** The page with everything this row is a part of, if there is one. */
  to?: string;
  itemClassName: string;
  /** One element per item. */
  children: ReactNode;
}) {
  const id = useId();
  const { ref, onScroll } = useScrollMemory<HTMLUListElement>(title);
  const [more, setMore] = useState({ back: false, forward: false });

  function measure() {
    // The observer still reports the row once while its page goes away.
    if (!ref.current) return;
    const { scrollLeft, clientWidth, scrollWidth } = ref.current;
    const back = scrollLeft > 1;
    const forward = scrollLeft + clientWidth < scrollWidth - 1;
    setMore((old) => (old.back === back && old.forward === forward ? old : { back, forward }));
  }

  const count = Children.count(children);
  useEffect(() => {
    measure();
    const observer = new ResizeObserver(measure);
    observer.observe(ref.current!);
    return () => observer.disconnect();
  }, [count]);

  const page = (direction: 1 | -1) =>
    ref.current!.scrollBy({ left: direction * ref.current!.clientWidth * 0.85 });

  function onKeyDown(event: KeyboardEvent) {
    const item = (event.target as HTMLElement).closest("li");
    const next = { ArrowLeft: item?.previousElementSibling, ArrowRight: item?.nextElementSibling }[event.key];
    if (!next) return;
    event.preventDefault();
    next.querySelector("a")?.focus();
  }

  return (
    <section aria-labelledby={id}>
      <header className="flex items-center gap-4 px-8">
        <h2 id={id} className="text-lg font-semibold tracking-tight">
          {title}
        </h2>
        {to && (
          <Link
            to={to}
            aria-label={`${t("home.seeAll")}: ${title}`}
            className="rounded-sm text-sm text-muted-foreground underline-offset-4 outline-none hover:text-foreground hover:underline focus-visible:ring-3 focus-visible:ring-ring"
          >
            {t("home.seeAll")}
          </Link>
        )}
        {(more.back || more.forward) && (
          <div className="ml-auto flex gap-1">
            <PageButton label={t("carousel.back", { title })} disabled={!more.back} onClick={() => page(-1)}>
              <ChevronLeft aria-hidden />
            </PageButton>
            <PageButton label={t("carousel.forward", { title })} disabled={!more.forward} onClick={() => page(1)}>
              <ChevronRight aria-hidden />
            </PageButton>
          </div>
        )}
      </header>
      <ul
        ref={ref}
        aria-labelledby={id}
        onScroll={(e) => {
          onScroll(e);
          measure();
        }}
        onKeyDown={onKeyDown}
        // Padding instead of margin around the items, so the focus ring is not cut off.
        className="flex snap-x scroll-px-8 [scrollbar-width:none] gap-5 overflow-x-auto px-8 pt-3 pb-2 motion-safe:scroll-smooth"
      >
        {Children.map(children, (child) => (
          <li className={cn("shrink-0 snap-start", itemClassName)}>{child}</li>
        ))}
      </ul>
    </section>
  );
}

function PageButton({
  label,
  disabled,
  onClick,
  children,
}: {
  label: string;
  disabled: boolean;
  onClick: () => void;
  children: ReactNode;
}) {
  return (
    <Button
      variant="ghost"
      size="icon-sm"
      aria-label={label}
      disabled={disabled}
      // At the end of the row the button keeps the focus, so the keyboard does not lose its place.
      focusableWhenDisabled
      className="aria-disabled:opacity-40"
      onClick={onClick}
    >
      {children}
    </Button>
  );
}
