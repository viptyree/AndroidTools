import React, { useEffect, useState } from 'react'
import { AlertTriangle, Check, Copy, Loader2, X } from 'lucide-react'
import { cls, copyToClipboard, statusTone } from '../lib/format'
import { errorText } from '../lib/api'

export function Button({
  children,
  variant = 'default',
  size = 'md',
  loading,
  className,
  disabled,
  ...rest
}: React.ButtonHTMLAttributes<HTMLButtonElement> & {
  variant?: 'default' | 'primary' | 'danger' | 'ghost' | 'warning'
  size?: 'sm' | 'md'
  loading?: boolean
}) {
  const base =
    'inline-flex items-center justify-center gap-1.5 rounded-md font-medium transition-colors outline-none focus-visible:ring-2 focus-visible:ring-primary/40 disabled:opacity-50 disabled:cursor-not-allowed whitespace-nowrap'
  const sizes = { sm: 'h-7 px-2 text-[12px]', md: 'h-8 px-3 text-[13px]' }
  const variants = {
    default: 'border border-line bg-panel hover:bg-ink/5 text-ink',
    primary: 'bg-primary text-white hover:brightness-110 border border-primary',
    danger: 'bg-danger text-white hover:brightness-110 border border-danger',
    warning: 'bg-warning/90 text-white hover:brightness-110 border border-warning',
    ghost: 'text-muted hover:text-ink hover:bg-ink/5',
  }
  return (
    <button
      {...rest}
      disabled={disabled || loading}
      className={cls(base, sizes[size], variants[variant], className)}
    >
      {loading && <Loader2 size={13} className="animate-spin" />}
      {children}
    </button>
  )
}

export function Card({
  title,
  description,
  actions,
  children,
  className,
}: {
  title?: React.ReactNode
  description?: React.ReactNode
  actions?: React.ReactNode
  children?: React.ReactNode
  className?: string
}) {
  return (
    <section className={cls('rounded-lg border border-line bg-panel shadow-sm', className)}>
      {(title || actions) && (
        <header className="flex items-start justify-between gap-3 border-b border-line px-4 py-3">
          <div className="min-w-0">
            {title && <h3 className="text-[13px] font-semibold text-ink">{title}</h3>}
            {description && <p className="mt-0.5 text-[12px] text-muted">{description}</p>}
          </div>
          {actions && <div className="flex shrink-0 flex-wrap items-center justify-end gap-1.5">{actions}</div>}
        </header>
      )}
      <div className="p-4">{children}</div>
    </section>
  )
}

export function PageHeader({
  title,
  description,
  actions,
}: {
  title: string
  description?: string
  actions?: React.ReactNode
}) {
  return (
    <div className="mb-4 flex flex-wrap items-end justify-between gap-3">
      <div>
        <h2 className="text-[18px] font-semibold tracking-tight text-ink">{title}</h2>
        {description && <p className="mt-0.5 text-[12px] text-muted">{description}</p>}
      </div>
      {actions && <div className="flex flex-wrap items-center gap-1.5">{actions}</div>}
    </div>
  )
}

export function StatusBadge({ status, label }: { status: string; label?: React.ReactNode }) {
  const tone = statusTone(status)
  const tones: Record<string, string> = {
    success: 'bg-success/12 text-success border-success/30',
    primary: 'bg-primary/12 text-primary border-primary/30',
    warning: 'bg-warning/12 text-warning border-warning/30',
    danger: 'bg-danger/12 text-danger border-danger/30',
    muted: 'bg-ink/5 text-muted border-line',
  }
  return (
    <span className={cls('inline-flex items-center gap-1 rounded-full border px-2 py-0.5 text-[11px] font-medium', tones[tone])}>
      <span className={cls('h-1.5 w-1.5 rounded-full', tone === 'success' ? 'bg-success' : tone === 'primary' ? 'bg-primary animate-pulse' : tone === 'warning' ? 'bg-warning' : tone === 'danger' ? 'bg-danger' : 'bg-muted')} />
      {label ?? status}
    </span>
  )
}

export function EmptyState({
  icon,
  title,
  description,
  action,
  className,
}: {
  icon?: React.ReactNode
  title: string
  description?: string
  action?: React.ReactNode
  className?: string
}) {
  return (
    <div className={cls('flex flex-col items-center justify-center gap-2 rounded-lg border border-dashed border-line/80 px-6 py-10 text-center', className)}>
      {icon && <div className="text-muted/70">{icon}</div>}
      <div className="text-[13px] font-medium text-ink">{title}</div>
      {description && <p className="max-w-md text-[12px] leading-relaxed text-muted">{description}</p>}
      {action && <div className="mt-1">{action}</div>}
    </div>
  )
}

export function ErrorBlock({ error, onRetry, onDismiss }: { error: unknown; onRetry?: () => void; onDismiss?: () => void }) {
  if (!error) return null
  const text = errorText(error)
  return (
    <div className="mb-3 flex items-start gap-2 rounded-md border border-danger/30 bg-danger/8 px-3 py-2 text-[12px] text-danger">
      <AlertTriangle size={15} className="mt-0.5 shrink-0" />
      <div className="min-w-0 flex-1">
        <pre className="mono max-h-48 overflow-auto whitespace-pre-wrap break-words text-[12px]">{text}</pre>
        <div className="mt-1.5 flex gap-1.5">
          <Button size="sm" variant="ghost" onClick={() => copyToClipboard(text)}>
            <Copy size={12} /> 复制错误
          </Button>
          {onRetry && <Button size="sm" variant="ghost" onClick={onRetry}>重试</Button>}
          {onDismiss && <Button size="sm" variant="ghost" onClick={onDismiss}>关闭</Button>}
        </div>
      </div>
    </div>
  )
}

export function InfoBanner({ children, tone = 'info' }: { children: React.ReactNode; tone?: 'info' | 'warning' | 'danger' | 'success' }) {
  const tones = {
    info: 'border-primary/25 bg-primary/8 text-primary',
    warning: 'border-warning/30 bg-warning/10 text-warning',
    danger: 'border-danger/30 bg-danger/8 text-danger',
    success: 'border-success/30 bg-success/10 text-success',
  }
  return <div className={cls('rounded-md border px-3 py-2 text-[12px] leading-relaxed', tones[tone])}>{children}</div>
}

export function KeyValue({ label, children, mono }: { label: React.ReactNode; children?: React.ReactNode; mono?: boolean }) {
  return (
    <div className="flex gap-2 py-1 text-[12px]">
      <span className="w-28 shrink-0 text-muted">{label}</span>
      <span className={cls('min-w-0 flex-1 break-all text-ink', mono && 'mono')}>{children ?? '—'}</span>
    </div>
  )
}

export function CodeBlock({ text, maxHeight = 280, copyable = true }: { text: string; maxHeight?: number; copyable?: boolean }) {
  const [copied, setCopied] = useState(false)
  return (
    <div className="relative rounded-md border border-line bg-app">
      {copyable && (
        <button
          type="button"
          className="absolute right-1.5 top-1.5 rounded p-1 text-muted hover:bg-ink/10 hover:text-ink"
          onClick={async () => {
            if (await copyToClipboard(text)) {
              setCopied(true)
              setTimeout(() => setCopied(false), 1500)
            }
          }}
          title="复制"
        >
          {copied ? <Check size={13} /> : <Copy size={13} />}
        </button>
      )}
      <pre className="mono overflow-auto whitespace-pre-wrap break-words p-2.5 pr-9 text-[12px] leading-relaxed text-ink" style={{ maxHeight }}>
        {text || '（空）'}
      </pre>
    </div>
  )
}

export function Modal({
  open,
  title,
  onClose,
  children,
  footer,
  width = 560,
}: {
  open: boolean
  title: React.ReactNode
  onClose: () => void
  children: React.ReactNode
  footer?: React.ReactNode
  width?: number
}) {
  useEffect(() => {
    if (!open) return
    const handler = (e: KeyboardEvent) => {
      if (e.key === 'Escape') onClose()
    }
    window.addEventListener('keydown', handler)
    return () => window.removeEventListener('keydown', handler)
  }, [open, onClose])
  if (!open) return null
  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/40 p-4" onMouseDown={(e) => e.target === e.currentTarget && onClose()}>
      <div className="flex max-h-[85vh] w-full flex-col rounded-lg border border-line bg-panel shadow-xl" style={{ maxWidth: width }}>
        <header className="flex items-center justify-between border-b border-line px-4 py-2.5">
          <h3 className="text-[14px] font-semibold">{title}</h3>
          <button className="rounded p-1 text-muted hover:bg-ink/10 hover:text-ink" onClick={onClose} aria-label="关闭">
            <X size={15} />
          </button>
        </header>
        <div className="min-h-0 flex-1 overflow-auto px-4 py-3">{children}</div>
        {footer && <footer className="flex justify-end gap-2 border-t border-line px-4 py-2.5">{footer}</footer>}
      </div>
    </div>
  )
}

export function ConfirmDialog({
  open,
  title,
  message,
  confirmLabel = '确认',
  danger = false,
  requireCheck,
  checkLabel,
  busy,
  onCancel,
  onConfirm,
}: {
  open: boolean
  title: string
  message: React.ReactNode
  confirmLabel?: string
  danger?: boolean
  requireCheck?: string
  checkLabel?: string
  busy?: boolean
  onCancel: () => void
  onConfirm: () => void
}) {
  const [checked, setChecked] = useState(false)
  useEffect(() => {
    if (open) setChecked(false)
  }, [open])
  return (
    <Modal
      open={open}
      title={title}
      onClose={onCancel}
      width={480}
      footer={
        <>
          <Button onClick={onCancel} disabled={busy}>取消</Button>
          <Button
            variant={danger ? 'danger' : 'primary'}
            loading={busy}
            disabled={!!requireCheck && !checked}
            onClick={onConfirm}
          >
            {confirmLabel}
          </Button>
        </>
      }
    >
      <div className="space-y-2 text-[13px] leading-relaxed">
        <div>{message}</div>
        {requireCheck && (
          <label className="mt-2 flex cursor-pointer items-start gap-2 rounded-md border border-line bg-app px-3 py-2 text-[12px]">
            <input type="checkbox" className="mt-0.5" checked={checked} onChange={(e) => setChecked(e.target.checked)} />
            <span>{checkLabel || requireCheck}</span>
          </label>
        )}
      </div>
    </Modal>
  )
}

export function Tabs({
  tabs,
  active,
  onChange,
  className,
}: {
  tabs: Array<{ id: string; label: React.ReactNode; badge?: React.ReactNode }>
  active: string
  onChange: (id: string) => void
  className?: string
}) {
  return (
    <div className={cls('flex items-center gap-1 border-b border-line', className)}>
      {tabs.map((t) => (
        <button
          key={t.id}
          onClick={() => onChange(t.id)}
          className={cls(
            '-mb-px flex items-center gap-1.5 border-b-2 px-3 py-2 text-[12px] font-medium transition-colors',
            active === t.id
              ? 'border-primary text-primary'
              : 'border-transparent text-muted hover:text-ink',
          )}
        >
          {t.label}
          {t.badge != null && <span className="rounded-full bg-ink/8 px-1.5 text-[10px]">{t.badge}</span>}
        </button>
      ))}
    </div>
  )
}

export function Spinner({ label }: { label?: string }) {
  return (
    <div className="flex items-center gap-2 py-3 text-[12px] text-muted">
      <Loader2 size={14} className="animate-spin" />
      {label || '加载中…'}
    </div>
  )
}

export function Select({
  value,
  onChange,
  options,
  className,
  ...rest
}: React.SelectHTMLAttributes<HTMLSelectElement> & {
  options: Array<{ value: string; label: string }>
}) {
  return (
    <select
      {...rest}
      value={value}
      onChange={(e) => onChange?.(e as any)}
      className={cls('input', className)}
    >
      {options.map((o) => (
        <option key={o.value} value={o.value}>
          {o.label}
        </option>
      ))}
    </select>
  )
}
