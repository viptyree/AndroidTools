export function cls(...parts: Array<string | false | null | undefined>): string {
  return parts.filter(Boolean).join(' ')
}

export function formatBytes(bytes?: number | null): string {
  if (bytes === undefined || bytes === null) return '—'
  if (bytes < 1024) return `${bytes} B`
  const units = ['KB', 'MB', 'GB', 'TB']
  let value = bytes / 1024
  let i = 0
  while (value >= 1024 && i < units.length - 1) {
    value /= 1024
    i++
  }
  return `${value.toFixed(value >= 100 ? 0 : 1)} ${units[i]}`
}

export function formatTime(iso?: string | null): string {
  if (!iso) return '—'
  const d = new Date(iso)
  if (Number.isNaN(d.getTime())) return iso
  return d.toLocaleString()
}

export function statusTone(status: string): string {
  switch (status) {
    case 'device':
    case 'success':
    case 'completed':
    case 'online':
      return 'success'
    case 'running':
    case 'queued':
    case 'retrying':
      return 'primary'
    case 'partial':
    case 'waiting':
    case 'waiting_approval':
    case 'unauthorized':
    case 'paused':
      return 'warning'
    case 'failed':
    case 'error':
    case 'offline':
    case 'cancelled':
    case 'cancelling':
    case 'interrupted':
      return 'danger'
    default:
      return 'muted'
  }
}

export async function copyToClipboard(text: string): Promise<boolean> {
  try {
    if (navigator.clipboard?.writeText) {
      await navigator.clipboard.writeText(text)
      return true
    }
  } catch {
    // fall through
  }
  try {
    const ta = document.createElement('textarea')
    ta.value = text
    ta.style.position = 'fixed'
    ta.style.opacity = '0'
    document.body.appendChild(ta)
    ta.select()
    const ok = document.execCommand('copy')
    document.body.removeChild(ta)
    return ok
  } catch {
    return false
  }
}

export function basename(path: string): string {
  const cleaned = path.replace(/[\\/]+$/, '')
  const parts = cleaned.split(/[\\/]/)
  return parts[parts.length - 1] || path
}

export function dirname(path: string): string {
  const cleaned = path.replace(/[\\/]+$/, '')
  const idx = Math.max(cleaned.lastIndexOf('/'), cleaned.lastIndexOf('\\'))
  if (idx <= 0) return '/'
  return cleaned.slice(0, idx)
}

export function joinPath(dir: string, name: string): string {
  if (!dir || dir === '/') return `/${name}`
  return dir.replace(/[\\/]+$/, '') + '/' + name
}
