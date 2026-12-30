/** "14:05" today, "28 Dec, 14:05" on another day this year, "4 Mar 2025,
 * 10:00" in another year (so old data shows its age), in the user's
 * locale, from Unix seconds. */
export function formatWhen(unixSeconds: number, now = new Date()): string {
  const d = new Date(unixSeconds * 1000);
  const time = d.toLocaleTimeString(undefined, { hour: "2-digit", minute: "2-digit" });
  if (d.toDateString() === now.toDateString()) return time;
  const day = d.toLocaleDateString(undefined, {
    day: "numeric",
    month: "short",
    year: d.getFullYear() === now.getFullYear() ? undefined : "numeric",
  });
  return `${day}, ${time}`;
}

/** "14:05" in the user's locale, from Unix seconds. */
export function formatClock(unixSeconds: number): string {
  return new Date(unixSeconds * 1000).toLocaleTimeString(undefined, {
    hour: "2-digit",
    minute: "2-digit",
  });
}

/** The day only: "Today", "28 Dec", or "4 Mar 2025" in another year, from
 * Unix seconds. For ages (a branch's last commit), where the time is noise. */
export function formatDay(unixSeconds: number, now = new Date()): string {
  const d = new Date(unixSeconds * 1000);
  if (d.toDateString() === now.toDateString()) return "Today";
  return d.toLocaleDateString(undefined, {
    day: "numeric",
    month: "short",
    year: d.getFullYear() === now.getFullYear() ? undefined : "numeric",
  });
}
