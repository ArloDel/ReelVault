import { useLayoutEffect, useRef, type UIEvent } from "react";
import { useLocation } from "react-router";

const kept = new Map<string, { left: number; top: number }>();

/** Scrolls an element back to where it was when Back returns to its page. `id` tells it apart on that page. */
export function useScrollMemory<T extends HTMLElement>(id: string) {
  const key = `${useLocation().key} ${id}`;
  const ref = useRef<T>(null);
  useLayoutEffect(() => {
    const place = kept.get(key);
    if (place) ref.current?.scrollTo({ ...place, behavior: "instant" });
  }, [key]);
  const onScroll = ({ currentTarget: { scrollLeft: left, scrollTop: top } }: UIEvent<T>) => kept.set(key, { left, top });
  return { ref, onScroll };
}
