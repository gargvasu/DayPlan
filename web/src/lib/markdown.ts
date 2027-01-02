const SAFE_PROTOCOLS = new Set(['http:', 'https:', 'mailto:'])

/**
 * Allows only http:, https:, mailto:, and same-document fragment links.
 * Rejects javascript:, data:, vbscript:, file:, and relative paths.
 */
export function safeUrlTransform(url: string): string {
  const trimmed = url.trim()
  if (trimmed === '') return ''
  if (trimmed.startsWith('#')) return trimmed
  try {
    const parsed = new URL(trimmed, 'https://invalid.local')
    if (
      trimmed.startsWith('/') ||
      trimmed.startsWith('./') ||
      trimmed.startsWith('../')
    ) {
      return ''
    }
    if (!SAFE_PROTOCOLS.has(parsed.protocol)) {
      return ''
    }
    return trimmed
  } catch {
    return ''
  }
}
