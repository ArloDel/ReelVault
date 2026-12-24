/** The films before and after this one. */
export function neighbors(queue: string[], id: string): { prev?: string; next?: string } {
  const index = queue.indexOf(id);
  return index < 0 ? {} : { prev: queue[index - 1], next: queue[index + 1] };
}
