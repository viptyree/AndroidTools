import React, { useEffect, useMemo, useRef, useState } from 'react'
import { Search } from 'lucide-react'
import { useAppStore, type PageId } from '../stores/appStore'
import { cls } from '../lib/format'

const commands: Array<{ id: string; label: string; hint: string; run: () => void }> = []

const pages: Array<{ id: PageId; label: string }> = [
  { id: 'dashboard', label: 'Dashboard' },
  { id: 'devices', label: 'Devices' },
  { id: 'apps', label: 'Apps' },
  { id: 'apk', label: 'APK' },
  { id: 'files', label: 'Files' },
  { id: 'media', label: 'Media' },
  { id: 'terminal', label: 'Terminal' },
  { id: 'tasks', label: 'Tasks' },
  { id: 'settings', label: 'Settings' },
]

export default function CommandPalette() {
  const open = useAppStore((s) => s.commandPaletteOpen)
  const setOpen = useAppStore((s) => s.setCommandPaletteOpen)
  const [query, setQuery] = useState('')
  const [index, setIndex] = useState(0)
  const inputRef = useRef<HTMLInputElement>(null)

  const items = useMemo(() => {
    const s = useAppStore.getState()
    const list: Array<{ id: string; label: string; hint: string; run: () => void }> = [
      ...pages.map((p) => ({
        id: `page:${p.id}`,
        label: `前往 ${p.label}`,
        hint: '页面',
        run: () => s.setPage(p.id),
      })),
      { id: 'refresh-devices', label: '刷新设备列表', hint: '动作', run: () => void s.refreshDevices() },
      { id: 'refresh-tools', label: '重新检测工具', hint: '动作', run: () => s.setPage('settings') },
      { id: 'toggle-panel', label: '展开/收起任务面板', hint: '动作', run: () => s.setBottomOpen(!s.bottomOpen) },
      {
        id: 'theme',
        label: '切换主题（浅色/深色/跟随系统）',
        hint: '外观',
        run: () => void s.setTheme(s.theme === 'light' ? 'dark' : s.theme === 'dark' ? 'system' : 'light'),
      },
      { id: 'clear-logs', label: '清空界面日志', hint: '动作', run: () => s.clearLogs() },
    ]
    const q = query.trim().toLowerCase()
    if (!q) return list
    return list.filter((c) => c.label.toLowerCase().includes(q) || c.hint.toLowerCase().includes(q))
  }, [query, open])

  useEffect(() => {
    if (open) {
      setQuery('')
      setIndex(0)
      setTimeout(() => inputRef.current?.focus(), 20)
    }
  }, [open])

  useEffect(() => setIndex(0), [query])

  if (!open) return null
  const runItem = (item?: { run: () => void }) => {
    if (!item) return
    item.run()
    setOpen(false)
  }
  return (
    <div className="fixed inset-0 z-[60] flex items-start justify-center bg-black/40 pt-[12vh]" onMouseDown={(e) => e.target === e.currentTarget && setOpen(false)}>
      <div className="w-[560px] max-w-[92vw] overflow-hidden rounded-xl border border-line bg-panel shadow-2xl">
        <div className="flex items-center gap-2 border-b border-line px-3">
          <Search size={15} className="text-muted" />
          <input
            ref={inputRef}
            className="h-11 flex-1 bg-transparent text-[13px] outline-none placeholder:text-muted"
            placeholder="搜索页面或动作…"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === 'ArrowDown') {
                e.preventDefault()
                setIndex((i) => Math.min(i + 1, items.length - 1))
              } else if (e.key === 'ArrowUp') {
                e.preventDefault()
                setIndex((i) => Math.max(i - 1, 0))
              } else if (e.key === 'Enter') {
                e.preventDefault()
                runItem(items[index])
              } else if (e.key === 'Escape') {
                setOpen(false)
              }
            }}
          />
          <kbd className="rounded bg-ink/5 px-1.5 py-0.5 text-[10px] text-muted">ESC</kbd>
        </div>
        <div className="max-h-[50vh] overflow-auto p-1.5">
          {items.length === 0 && <div className="px-3 py-6 text-center text-[12px] text-muted">没有匹配的命令</div>}
          {items.map((item, i) => (
            <button
              key={item.id}
              className={cls(
                'flex w-full items-center justify-between rounded-md px-2.5 py-2 text-left text-[12px]',
                i === index ? 'bg-primary/10 text-primary' : 'hover:bg-ink/5',
              )}
              onMouseEnter={() => setIndex(i)}
              onClick={() => runItem(item)}
            >
              <span>{item.label}</span>
              <span className="text-[11px] text-muted">{item.hint}</span>
            </button>
          ))}
        </div>
      </div>
    </div>
  )
}
