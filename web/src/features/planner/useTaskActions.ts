import { useCallback, useMemo, useState } from 'react'
import { api } from '@/lib/api'
import { newId } from '@/lib/ids'
import {
  applyComplete,
  applyCreate,
  applyDelete,
  applyOrder,
  applyReopen,
  findTask,
  makeTask,
  moveId,
  pendingIds as dayPendingIds,
} from '@/lib/plan'
import type { Plan, TaskView } from '@/lib/types'
import { useNotice } from '../notice/notice-context.ts'

interface Args {
  plan: Plan | null
  today: string
  setPlan: (fn: (p: Plan) => Plan) => void
  reload: () => Promise<void>
}

/**
 * Task mutations. Completing, creating, deleting and reordering are optimistic and roll back
 * on failure; every outcome (including ambiguous ones) is followed by a refetch so the screen
 * converges on what the server actually stored.
 */
export function useTaskActions({ plan, today, setPlan, reload }: Args) {
  const notice = useNotice()
  const [pending, setPending] = useState<ReadonlySet<string>>(new Set())

  const mark = useCallback((id: string, on: boolean) => {
    setPending((s) => {
      const n = new Set(s)
      if (on) n.add(id)
      else n.delete(id)
      return n
    })
  }, [])

  return useMemo(() => {
    /** Runs a mutation; resolves true on success. */
    const run = async (
      call: () => Promise<unknown>,
      prefix: string,
      rollback?: () => void,
    ): Promise<boolean> => {
      try {
        await call()
        void reload()
        return true
      } catch (e) {
        rollback?.()
        notice.error(e, prefix)
        void reload()
        return false
      }
    }
    const restore = () => {
      const before = plan
      return () => {
        if (before) setPlan(() => before)
      }
    }

    return {
      pendingIds: pending,

      create: async (input: {
        title: string
        notes?: string
        date: string
      }): Promise<boolean> => {
        const id = newId()
        const task = makeTask({
          id,
          ...input,
          today,
          nowIso: new Date().toISOString(),
        })
        setPlan((p) => applyCreate(p, task))
        mark(id, true)
        const ok = await run(
          () => api.createTask({ id, ...input }),
          "Couldn't add task",
          () => {
            setPlan((p) => applyDelete(p, id))
          },
        )
        mark(id, false)
        return ok
      },

      toggle: (task: TaskView): Promise<boolean> => {
        const rollback = restore()
        if (task.completed) {
          setPlan((p) => applyReopen(p, task.id))
          return run(
            () => api.reopenTask(task.id),
            "Couldn't reopen task",
            rollback,
          )
        }
        setPlan((p) => applyComplete(p, task.id, new Date().toISOString()))
        return run(
          () => api.completeTask(task.id),
          "Couldn't complete task",
          rollback,
        )
      },

      edit: async (
        id: string,
        patch: { title?: string; notes?: string },
      ): Promise<boolean> => {
        const ok = await run(
          () => api.editTask(id, patch),
          "Couldn't save changes",
        )
        return ok
      },

      reschedule: (id: string, date: string): Promise<boolean> =>
        run(() => api.rescheduleTask(id, date), "Couldn't reschedule task"),

      remove: (id: string): Promise<boolean> => {
        const rollback = restore()
        setPlan((p) => applyDelete(p, id))
        return run(() => api.deleteTask(id), "Couldn't delete task", rollback)
      },

      /** Moves a pending task one step within its day and persists the day's full order. */
      move: (id: string, dir: -1 | 1): Promise<boolean> => {
        const found = plan ? findTask(plan, id) : undefined
        if (!found) return Promise.resolve(false)
        const next = moveId(dayPendingIds(found.day), id, dir)
        if (!next) return Promise.resolve(false)
        const rollback = restore()
        setPlan((p) => applyOrder(p, found.day.date, next))
        return run(() => api.reorder(next), "Couldn't reorder tasks", rollback)
      },
    }
  }, [plan, today, setPlan, reload, notice, pending, mark])
}

export type TaskActions = ReturnType<typeof useTaskActions>
