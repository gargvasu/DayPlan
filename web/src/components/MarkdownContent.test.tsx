import { render, screen } from '@testing-library/react'
import { describe, expect, it } from 'vitest'
import { safeUrlTransform } from '@/lib/markdown'
import { MarkdownContent } from './MarkdownContent'

describe('safeUrlTransform', () => {
  it('allows http, https, mailto, and fragment links', () => {
    expect(safeUrlTransform('https://example.com/path')).toBe(
      'https://example.com/path',
    )
    expect(safeUrlTransform('http://example.com')).toBe('http://example.com')
    expect(safeUrlTransform('mailto:user@example.com')).toBe(
      'mailto:user@example.com',
    )
    expect(safeUrlTransform('#section-1')).toBe('#section-1')
  })

  it('rejects unsafe protocols and relative paths', () => {
    expect(safeUrlTransform('javascript:alert(1)')).toBe('')
    expect(safeUrlTransform('DATA:text/html,<script>alert(1)</script>')).toBe(
      '',
    )
    expect(safeUrlTransform('vbscript:msgbox(1)')).toBe('')
    expect(safeUrlTransform('file:///etc/passwd')).toBe('')
    expect(safeUrlTransform('/relative/path')).toBe('')
    expect(safeUrlTransform('   ')).toBe('')
    expect(safeUrlTransform('   javascript:alert(1)')).toBe('')
    expect(safeUrlTransform('java\tscript:alert(1)')).toBe('')
  })
})

describe('MarkdownContent', () => {
  it('renders headings, formatting, lists, code, tables, and checklists', () => {
    const md = [
      '# Learning Notes',
      '',
      'Some **bold**, *italic*, and ~~old~~ text.',
      'Line one',
      'Line two',
      '',
      '- item one',
      '  - nested item',
      '',
      '- [x] Done step',
      '- [ ] Pending step',
      '',
      '```ts',
      'const answer: number = 42',
      '```',
      '',
      '| Key | Value |',
      '| --- | --- |',
      '| A | 1 |',
    ].join('\n')

    const { container } = render(<MarkdownContent content={md} />)
    expect(
      screen.getByRole('heading', { level: 1, name: 'Learning Notes' }),
    ).toBeInTheDocument()
    expect(screen.getByText('bold').tagName).toBe('STRONG')
    expect(screen.getByText('italic').tagName).toBe('EM')
    expect(screen.getByText('old').tagName).toBe('DEL')
    expect(screen.getByText('nested item')).toBeInTheDocument()
    expect(container.querySelector('br')).not.toBeNull()
    expect(container.querySelector('pre code')).toHaveTextContent(
      'const answer: number = 42',
    )
    expect(screen.getByRole('table')).toBeInTheDocument()

    const checkboxes = screen.getAllByRole('checkbox')
    expect(checkboxes).toHaveLength(2)
    expect(checkboxes[0]).toBeChecked()
    expect(checkboxes[0]).toBeDisabled()
    expect(checkboxes[1]).not.toBeChecked()
    expect(checkboxes[1]).toBeDisabled()
  })

  it('opens safe external links with noopener noreferrer', () => {
    render(<MarkdownContent content="[Docs](https://example.com/docs)" />)
    const link = screen.getByRole('link', { name: 'Docs' })
    expect(link).toHaveAttribute('href', 'https://example.com/docs')
    expect(link).toHaveAttribute('target', '_blank')
    expect(link).toHaveAttribute('rel', 'noopener noreferrer')
  })

  it('blocks raw HTML, unsafe link protocols, and remote images', () => {
    const payload = [
      '<script>alert("xss")</script>',
      '<img src="x" onerror="alert(1)" />',
      '[Click](javascript:alert(1))',
      '[Data](data:text/html,hi)',
      '![Diagram](https://evil.example/track.png)',
    ].join('\n\n')

    const { container } = render(<MarkdownContent content={payload} />)
    expect(container.querySelector('script')).toBeNull()
    expect(container.querySelector('img')).toBeNull()
    expect(screen.queryByRole('link', { name: 'Click' })).toBeNull()
    expect(screen.queryByRole('link', { name: 'Data' })).toBeNull()
    expect(screen.getByText('[Image: Diagram]')).toBeInTheDocument()
  })

  it('preserves unicode text', () => {
    render(<MarkdownContent content="Café résumé — 日本語 🚀" />)
    expect(screen.getByText('Café résumé — 日本語 🚀')).toBeInTheDocument()
  })
})
