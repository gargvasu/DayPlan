# ADR-0004: Rollover is computed at read time

Status: accepted · Date: 2027-01-01

**Context.** Incomplete tasks must appear on the current day automatically, with their original dates intact, and
there must be no cron or midnight rewrite.

**Decision.** For a pending task, effective display date = `max(scheduled_date, local_today)`; "today" is derived
from the server clock and the configured IANA timezone (default `Asia/Kolkata`) and is passed into pure core
functions. Carried-over = pending with `scheduled_date < local_today`; overdue days = `local_today − scheduled_date`.
Tasks keep an immutable `original_scheduled_date`; manual reschedule changes only `scheduled_date`. Completed tasks
are grouped by the local date of their real `completed_at`; reopening clears it.

**Alternatives rejected.** Nightly job moving tasks (violates no-workers, rewrites files, loses the original date);
client-side rollover (inconsistent across devices and clock skew).

**Consequences.** Zero writes at midnight and fully deterministic, table-testable logic. The UI must refresh when the
local date changes (M4). Timezone changes alter display only, never stored data.
