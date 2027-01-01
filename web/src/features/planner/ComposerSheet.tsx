import { useState, type SyntheticEvent } from 'react'
import { Button } from '@/components/ui/button'
import { Input, Label, Textarea } from '@/components/ui/input'
import { Sheet } from '@/components/ui/sheet'
import { Spinner } from '@/components/ui/spinner'
import { addDays, isYmd } from '@/lib/dates'
import { MAX_NOTES, MAX_TITLE } from '@/lib/types'

export interface ComposerSeed {
  date: string
  title: string
}

export function ComposerSheet({
  seed,
  today,
  onClose,
  onCreate,
}: {
  seed: ComposerSeed | null
  today: string
  onClose: () => void
  onCreate: (t: {
    title: string
    notes?: string
    date: string
  }) => Promise<boolean>
}) {
  return (
    <Sheet
      open={seed !== null}
      onOpenChange={(o) => {
        if (!o) onClose()
      }}
      title="New task"
    >
      {seed && (
        <ComposerForm
          key={`${seed.date}|${seed.title}`}
          seed={seed}
          today={today}
          onClose={onClose}
          onCreate={onCreate}
        />
      )}
    </Sheet>
  )
}

function ComposerForm({
  seed,
  today,
  onClose,
  onCreate,
}: {
  seed: ComposerSeed
  today: string
  onClose: () => void
  onCreate: (t: {
    title: string
    notes?: string
    date: string
  }) => Promise<boolean>
}) {
  const [title, setTitle] = useState(seed.title)
  const [notes, setNotes] = useState('')
  const [date, setDate] = useState(seed.date)
  const [busy, setBusy] = useState(false)

  const valid = title.trim() !== '' && isYmd(date)

  const submit = async (e: SyntheticEvent) => {
    e.preventDefault()
    if (!valid || busy) return
    setBusy(true)
    const n = notes.trim()
    const ok = await onCreate({
      title: title.trim(),
      ...(n ? { notes: n } : {}),
      date,
    })
    setBusy(false)
    if (ok) onClose()
  }

  return (
    <form
      onSubmit={(e) => {
        void submit(e)
      }}
      className="flex flex-col gap-4 pt-2"
    >
      <div className="flex flex-col gap-1.5">
        <Label htmlFor="c-title">Title</Label>
        <Input
          id="c-title"
          autoFocus
          value={title}
          maxLength={MAX_TITLE}
          onChange={(e) => {
            setTitle(e.target.value)
          }}
          autoComplete="off"
        />
      </div>
      <div className="flex flex-col gap-1.5">
        <Label htmlFor="c-notes">Notes</Label>
        <Textarea
          id="c-notes"
          value={notes}
          maxLength={MAX_NOTES}
          onChange={(e) => {
            setNotes(e.target.value)
          }}
        />
      </div>
      <div className="flex flex-col gap-1.5">
        <Label htmlFor="c-date">Date</Label>
        <Input
          id="c-date"
          type="date"
          value={date}
          onChange={(e) => {
            setDate(e.target.value)
          }}
        />
        <div className="flex flex-wrap gap-2">
          {[
            ['Today', today],
            ['Tomorrow', addDays(today, 1)],
            ['Next week', addDays(today, 7)],
          ].map(([label, d]) => (
            <Button
              key={label}
              type="button"
              variant={date === d ? 'secondary' : 'outline'}
              size="touch"
              onClick={() => {
                setDate(d ?? today)
              }}
            >
              {label}
            </Button>
          ))}
        </div>
      </div>
      <Button
        type="submit"
        variant="tint"
        size="touch"
        disabled={!valid || busy}
      >
        {busy && <Spinner className="text-white" />}
        Add task
      </Button>
    </form>
  )
}
