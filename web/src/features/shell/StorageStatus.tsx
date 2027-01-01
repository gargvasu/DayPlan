/** Subtle sidebar indicator showing local SQLite persistence. */
export function StorageStatusBadge() {
  return (
    <div
      role="status"
      aria-live="polite"
      className="mt-auto flex items-center gap-2 rounded-xl px-3 py-2 text-xs text-muted-foreground"
      title="Local SQLite authoritative database"
    >
      <span
        className="size-2 shrink-0 rounded-full bg-emerald-500"
        aria-hidden="true"
      />
      <span className="truncate">Local SQLite</span>
    </div>
  )
}

/** Local SQLite is always immediately available; no degraded sync banner needed. */
export function StorageStatusBanner() {
  return null
}
