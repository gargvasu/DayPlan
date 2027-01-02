import { CalendarCheck, History, Settings as Cog, ListTodo } from 'lucide-react'
import type { ComponentType } from 'react'
import { cn } from '@/lib/utils'
import { StorageStatusBadge } from './StorageStatus.tsx'

export type Tab = 'planner' | 'history' | 'settings'

const TABS: {
  id: Tab
  label: string
  icon: ComponentType<{ className?: string }>
}[] = [
  { id: 'planner', label: 'Planner', icon: ListTodo },
  { id: 'history', label: 'History', icon: History },
  { id: 'settings', label: 'Settings', icon: Cog },
]

export function TabBar({ tab, onTab }: { tab: Tab; onTab: (t: Tab) => void }) {
  return (
    <nav
      aria-label="Main"
      className="safe-px fixed inset-x-0 bottom-0 z-40 border-t bg-background/90 pb-[env(safe-area-inset-bottom)] backdrop-blur-md lg:hidden"
    >
      <ul className="mx-auto flex h-14 max-w-xl">
        {TABS.map(({ id, label, icon: Icon }) => (
          <li key={id} className="flex-1">
            <button
              type="button"
              aria-current={tab === id ? 'page' : undefined}
              onClick={() => {
                onTab(id)
              }}
              className={cn(
                'flex h-full w-full flex-col items-center justify-center gap-0.5 text-[11px] font-medium outline-none focus-visible:bg-muted',
                tab === id ? 'text-tint' : 'text-muted-foreground',
              )}
            >
              <Icon className="size-6" />
              {label}
            </button>
          </li>
        ))}
      </ul>
    </nav>
  )
}

export function Sidebar({ tab, onTab }: { tab: Tab; onTab: (t: Tab) => void }) {
  return (
    <nav
      aria-label="Main"
      className="h-screen-safe sticky top-0 hidden w-60 shrink-0 flex-col gap-1 border-r bg-sidebar p-4 lg:flex"
    >
      <div className="mb-4 flex items-center gap-2 px-2 pt-2 text-lg font-bold">
        <span className="grid size-8 place-items-center rounded-lg bg-tint text-white">
          <CalendarCheck className="size-5" />
        </span>
        DayPlan
      </div>
      {TABS.map(({ id, label, icon: Icon }) => (
        <button
          key={id}
          type="button"
          aria-current={tab === id ? 'page' : undefined}
          onClick={() => {
            onTab(id)
          }}
          className={cn(
            'flex h-11 items-center gap-3 rounded-xl px-3 text-base font-medium outline-none focus-visible:ring-3 focus-visible:ring-ring/50',
            tab === id
              ? 'bg-sidebar-accent text-tint'
              : 'text-sidebar-foreground hover:bg-sidebar-accent',
          )}
        >
          <Icon className="size-5" />
          {label}
        </button>
      ))}
      <StorageStatusBadge />
    </nav>
  )
}
