import type { Components } from 'react-markdown'
import ReactMarkdown from 'react-markdown'
import remarkBreaks from 'remark-breaks'
import remarkGfm from 'remark-gfm'
import { safeUrlTransform } from '@/lib/markdown'
import { cn } from '@/lib/utils'

const markdownComponents: Components = {
  a({ href, children, ...props }) {
    const safeHref = typeof href === 'string' ? safeUrlTransform(href) : ''
    if (!safeHref) {
      return <span className="underline decoration-dotted">{children}</span>
    }
    const isExternal =
      safeHref.startsWith('http://') || safeHref.startsWith('https://')
    return (
      <a
        {...props}
        href={safeHref}
        target={isExternal ? '_blank' : undefined}
        rel={isExternal ? 'noopener noreferrer' : undefined}
        className="break-words text-primary underline underline-offset-2 hover:opacity-80"
      >
        {children}
      </a>
    )
  },
  img({ alt }) {
    // Remote images are disabled by default to prevent unexpected external requests.
    const label =
      typeof alt === 'string' && alt.trim() !== '' ? alt.trim() : 'image'
    return (
      <span
        role="img"
        aria-label={label}
        className="inline-flex items-center rounded-md border border-dashed px-2 py-0.5 text-xs text-muted-foreground"
      >
        [Image: {label}]
      </span>
    )
  },
  table({ children, ...props }) {
    return (
      <div className="my-3 w-full max-w-full overflow-x-auto rounded-lg border">
        <table {...props} className="w-full border-collapse text-left text-sm">
          {children}
        </table>
      </div>
    )
  },
  pre({ children, ...props }) {
    return (
      <pre
        {...props}
        className="my-3 max-w-full overflow-x-auto rounded-lg border bg-muted p-3 font-mono text-[13px] leading-relaxed"
      >
        {children}
      </pre>
    )
  },
  input({ type, checked, ...props }) {
    if (type === 'checkbox') {
      return (
        <input
          {...props}
          type="checkbox"
          checked={Boolean(checked)}
          readOnly
          disabled
          aria-label={
            checked ? 'Completed checklist item' : 'Incomplete checklist item'
          }
          className="mr-2 size-4 rounded border-muted-foreground align-middle accent-primary"
        />
      )
    }
    return null
  },
}

/**
 * DayPlan-local Markdown renderer for task notes.
 * Treats all content as untrusted: raw HTML is skipped, unsafe URL protocols
 * are stripped, and remote image loading is disabled.
 */
export function MarkdownContent({
  content,
  className,
}: {
  content: string
  className?: string
}) {
  return (
    <div
      className={cn(
        'md-content text-[15px] leading-relaxed break-words',
        className,
      )}
    >
      <ReactMarkdown
        remarkPlugins={[remarkGfm, remarkBreaks]}
        urlTransform={safeUrlTransform}
        skipHtml
        components={markdownComponents}
      >
        {content}
      </ReactMarkdown>
    </div>
  )
}
