import { Component, lazy, Suspense, type ReactNode } from 'react'

const MarkdownContent = lazy(() =>
  import('./MarkdownContent').then((m) => ({ default: m.MarkdownContent })),
)

class MarkdownErrorBoundary extends Component<
  { fallback: ReactNode; children: ReactNode },
  { hasError: boolean }
> {
  override state = { hasError: false }

  static getDerivedStateFromError(): { hasError: boolean } {
    return { hasError: true }
  }

  override render() {
    if (this.state.hasError) return this.props.fallback
    return this.props.children
  }
}

/**
 * Code-split wrapper for MarkdownContent. Defers react-markdown + remark
 * dependencies until a task with notes or Markdown preview is actually opened,
 * and falls back gracefully to plain pre-wrapped text if chunk loading fails.
 */
export function LazyMarkdown({
  content,
  className,
}: {
  content: string
  className?: string
}) {
  const plainFallback = (
    <div className="text-[15px] leading-relaxed break-words whitespace-pre-wrap">
      {content}
    </div>
  )
  return (
    <MarkdownErrorBoundary fallback={plainFallback}>
      <Suspense
        fallback={
          <div className="text-[15px] leading-relaxed break-words whitespace-pre-wrap text-muted-foreground">
            {content}
          </div>
        }
      >
        <MarkdownContent content={content} className={className} />
      </Suspense>
    </MarkdownErrorBoundary>
  )
}
