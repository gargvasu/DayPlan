/** Shapes of the JSON API (see docs/architecture.md §8). Dates are `YYYY-MM-DD` strings. */

export interface Progress {
  completed: number
  total: number
}

export interface TaskView {
  id: string
  title: string
  notes: string | null
  original_scheduled_date: string
  scheduled_date: string
  effective_date: string
  carried_over: boolean
  overdue_days: number
  completed: boolean
  completed_at: string | null
  created_at: string
  updated_at: string
}

export interface DayView {
  date: string
  is_today: boolean
  progress: Progress
  tasks: TaskView[]
}

export interface Plan {
  revision: number
  timezone: string
  today: string
  start: string
  days: DayView[]
  progress: Progress
}

export interface HistoryPage {
  items: TaskView[]
  total: number
}

export interface Settings {
  schema_version: number
  timezone: string
  default_horizon_days: number
}

export interface SettingsInput {
  timezone: string
  default_horizon_days: number
}

export interface Revision {
  revision: number
}

export type AuthState = 'setup_required' | 'login_required' | 'authenticated'

export interface AuthStatusInfo {
  state: AuthState
  apple_enabled?: boolean
  apple_login_available?: boolean
}

export interface AppleStatus {
  configured: boolean
  enabled: boolean
  linked: boolean
  login_available: boolean
  passkey_count: number
  email_hint: string | null
  success_count: number
  failure_count: number
  last_error_class: string | null
}

export type StorageStatusCode =
  | 'synced'
  | 'pending'
  | 'syncing'
  | 'unavailable'
  | 'read_only'
  | 'auth_required'
  | 'quota_exceeded'
  | 'conflict'

export interface StorageHealth {
  provider: string
  consistency_mode: string
  conditional_guarantee: string
  healthy: boolean
  read_only: boolean
  status: StorageStatusCode
  circuit_state: 'closed' | 'open' | 'half_open'
  consecutive_failures: number
  retry_after_ms: number | null
  last_read_ok_ms: number | null
  last_write_ok_ms: number | null
  last_sync_ok_ms: number | null
  local_revision: number | null
  remote_revision: number | null
  pending_ops: number
  oldest_pending_age_ms: number | null
  replication_lag_ms: number | null
  conflict_count: number
  last_backup_at_ms: number | null
  last_error_class: string | null
}

export const MAX_TITLE = 200
export const MAX_NOTES = 4000
export const MAX_HORIZON = 366
