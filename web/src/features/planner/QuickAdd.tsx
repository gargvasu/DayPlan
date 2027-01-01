import { PenLine, Plus } from 'lucide-react'
import { useState, type SyntheticEvent } from 'react'
import { MAX_TITLE } from '@/lib/types'

export function QuickAdd({
  targetLabel,
  disabled,
  onAdd,
  onExpand,
}: {
  targetLabel: string
  disabled: boolean
  /** Resolves true when the task was accepted; false restores the typed title. */
  onAdd: (title: string) => Promise<boolean>
  onExpand: (title: string) => void
}) {
  const [title, setTitle] = useState('')

  const submit = (e: SyntheticEvent) => {
    e.preventDefault()
    const t = title.trim()
    if (t === '') return
    setTitle('')
    void onAdd(t).then((ok) => {
      if (!ok) setTitle((cur) => (cur === '' ? t : cur))
    })
  }

  return (
    <form
      onSubmit={submit}
      className="sticky bottom-[calc(3.5rem+env(safe-area-inset-bottom))] z-30 -mx-4 border-t bg-background/90 px-4 py-2 backdrop-blur-md lg:bottom-0 lg:mx-0 lg:rounded-t-2xl lg:border lg:border-b-0 lg:px-3"
    >
      <div className="flex items-center gap-2">
        <label htmlFor="quick-add" className="sr-only">
          New task for {targetLabel}
        </label>
        <input
          id="quick-add"
          value={title}
          onChange={(e) => {
            setTitle(e.target.value)
          }}
          maxLength={MAX_TITLE}
          placeholder={`Add to ${targetLabel}`}
          enterKeyHint="done"
          autoComplete="off"
          disabled={disabled}
          className="h-11 min-w-0 flex-1 rounded-full border bg-card px-4 text-base outline-none placeholder:text-muted-foreground focus-visible:ring-3 focus-visible:ring-ring/50 disabled:opacity-50"
        />
        <button
          type="button"
          aria-label="More options for a new task"
          disabled={disabled}
          onClick={() => {
            onExpand(title.trim())
            setTitle('')
          }}
          className="grid size-11 shrink-0 place-items-center rounded-full bg-muted text-foreground outline-none focus-visible:ring-3 focus-visible:ring-ring/50 disabled:opacity-50"
        >
          <PenLine className="size-5" />
        </button>
        <button
          type="submit"
          aria-label="Add task"
          disabled={disabled || title.trim() === ''}
          className="grid size-11 shrink-0 place-items-center rounded-full bg-tint text-white shadow-sm outline-none focus-visible:ring-3 focus-visible:ring-ring/50 disabled:opacity-40"
        >
          <Plus className="size-6" />
        </button>
      </div>
    </form>
  )
}
