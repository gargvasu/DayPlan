import { useState, type SyntheticEvent } from 'react'
import { Button } from '@/components/ui/button'
import { Input } from '@/components/ui/input'
import { Segmented } from '@/components/ui/segmented'
import { clampDays, horizonDays, type Horizon } from '@/lib/horizon'
import { MAX_HORIZON } from '@/lib/types'

type Choice = 'today' | 'tomorrow' | '3' | '7' | '14' | '30' | 'custom'

const OPTIONS: { value: Choice; label: string }[] = [
  { value: 'today', label: 'Today' },
  { value: 'tomorrow', label: 'Tomorrow' },
  { value: '3', label: '3 days' },
  { value: '7', label: '7 days' },
  { value: '14', label: '14 days' },
  { value: '30', label: '30 days' },
  { value: 'custom', label: 'Custom' },
]

function choiceOf(h: Horizon): Choice {
  switch (h.kind) {
    case 'today':
      return 'today'
    case 'tomorrow':
      return 'tomorrow'
    case 'custom':
      return 'custom'
    case 'days':
      return String(h.days) as Choice
  }
}

export function HorizonSelector({
  horizon,
  onChange,
}: {
  horizon: Horizon
  onChange: (h: Horizon) => void
}) {
  const [customOpen, setCustomOpen] = useState(horizon.kind === 'custom')
  const [draft, setDraft] = useState(String(horizonDays(horizon)))

  const select = (c: Choice) => {
    if (c === 'custom') {
      setCustomOpen(true)
      setDraft(String(horizonDays(horizon)))
      return
    }
    setCustomOpen(false)
    if (c === 'today') onChange({ kind: 'today' })
    else if (c === 'tomorrow') onChange({ kind: 'tomorrow' })
    else onChange({ kind: 'days', days: Number(c) as 3 | 7 | 14 | 30 })
  }

  const apply = (e: SyntheticEvent) => {
    e.preventDefault()
    const n = clampDays(Number(draft))
    setDraft(String(n))
    onChange({ kind: 'custom', days: n })
  }

  const active: Choice = customOpen ? 'custom' : choiceOf(horizon)

  return (
    <div className="flex flex-col gap-2">
      <Segmented
        label="Planning horizon"
        options={OPTIONS}
        value={active}
        onChange={select}
      />
      {customOpen && (
        <form onSubmit={apply} className="flex items-center gap-2">
          <label
            htmlFor="custom-days"
            className="text-sm text-muted-foreground"
          >
            Show next
          </label>
          <Input
            id="custom-days"
            type="number"
            inputMode="numeric"
            min={1}
            max={MAX_HORIZON}
            value={draft}
            onChange={(e) => {
              setDraft(e.target.value)
            }}
            className="w-24"
          />
          <span className="text-sm text-muted-foreground">days</span>
          <Button type="submit" variant="secondary" size="touch">
            Show
          </Button>
        </form>
      )}
    </div>
  )
}
