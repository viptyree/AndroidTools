import React, { useEffect, useMemo, useRef, useState } from 'react'
import { listen } from '@tauri-apps/api/event'
import {
  Command,
  FileCode2,
  FolderTree,
  Images,
  LayoutDashboard,
  Moon,
  Package,
  RefreshCw,
  Settings as SettingsIcon,
  Smartphone,
  Sun,
  TerminalSquare,
  Workflow,
  X,
  AlertTriangle,
  CheckCircle2,
  Info,
} from 'lucide-react'
import { useAppStore, type PageId } from '../stores/appStore'
import { emitBus } from '../lib/bus'
import { cls, formatTime } from '../lib/format'
import { copyToClipboard } from '../lib/format'
import { Button } from '../components/ui'
import TaskPanel from '../components/TaskPanel'
import CommandPalette from '../components/CommandPalette'
import DashboardPage from '../features/dashboard/DashboardPage'
import DevicesPage from '../features/devices/DevicesPage'
import AppsPage from '../features/apps/AppsPage'
import ApkPage from '../features/apk/ApkPage'
import FilesPage from '../features/files/FilesPage'
import MediaPage from '../features/media/MediaPage'
import TerminalPage from '../features/terminal/TerminalPage'
import TasksPage from '../features/tasks/TasksPage'
import SettingsPage from '../features/settings/SettingsPage'

const NAV: Array<{ id: PageId; label: string; icon: React.ReactNode; hint: string }> = [
  { id: 'dashboard', label: 'Dashboard', icon: <LayoutDashboard size={15} />, hint: '概览与快捷入口' },
  { id: 'devices', label: 'Devices', icon: <Smartphone size={15} />, hint: '设备发现、配对、重启与监控' },
  { id: 'apps', label: 'Apps', icon: <Package size={15} />, hint: '应用列表、安装、卸载与提取' },
  { id: 'apk', label: 'APK', icon: <FileCode2 size={15} />, hint: '逆向分析工作台' },
  { id: 'files', label: 'Files', icon: <FolderTree size={15} />, hint: '双栏文件管理器' },
  { id: 'media', label: 'Media', icon: <Images size={15} />, hint: '截图、录屏、投屏与 OCR' },
  { id: 'terminal', label: 'Terminal', icon: <TerminalSquare size={15} />, hint: 'ADB Shell、Logcat 与预设命令' },
  { id: 'tasks', label: 'Tasks', icon: <Workflow size={15} />, hint: '可视化工作流编辑器' },
  { id: 'settings', label: 'Settings', icon: <SettingsIcon size={15} />, hint: '工具与环境设置' },
]

export default function AppShell() {
  const store = useAppStore()
  const [sidebarCollapsed, setSidebarCollapsed] = useState(false)
  const [deviceMenuOpen, setDeviceMenuOpen] = useState(false)
  const deviceMenuRef = useRef<HTMLDivElement>(null)

  useEffect(() => {
    store.loadSettings()
    store.refreshDevices()
    store.refreshTools()
    store.refreshTasks()
    const cleanups: Array<() => void> = []
    const register = async (event: string, handler: (payload: any) => void) => {
      try {
        const unlisten = await listen(event, (e) => handler(e.payload))
        cleanups.push(unlisten)
      } catch {
        // Browser dev mode without Tauri runtime: ignore.
      }
    }
    ;(async () => {
      await register('task.output', (p) => {
        const data = p?.data ?? p
        if (!data?.taskId) return
        store.appendTaskEvent({
          id: Date.now() + Math.random(),
          taskId: data.taskId,
          seq: data.seq ?? 0,
          level: data.level ?? 'info',
          message: data.message ?? '',
          occurredAt: p?.timestamp ?? new Date().toISOString(),
        })
        store.refreshTasks()
      })
      await register('task.changed', (p) => {
        store.refreshTasks()
        const task = p?.data ?? p
        if (task?.id && useAppStore.getState().bottomOpen && ['success', 'failed', 'partial', 'cancelled'].includes(task?.status)) {
          store.refreshTasks()
        }
      })
      await register('device.changed', (p) => {
        const data = p?.data ?? p
        if (Array.isArray(data?.devices)) store.setDevicesFromEvent(data.devices)
      })
      await register('tool.changed', () => {
        store.refreshTools()
      })
      await register('workflow.node.changed', (p) => emitBus('workflow.node.changed', p?.data ?? p))
      await register('workflow.run.changed', (p) => {
        emitBus('workflow.run.changed', p?.data ?? p)
        store.refreshTasks()
      })
      await register('terminal_output', (p) => emitBus('terminal_output', p))
      await register('logcat_output', (p) => emitBus('logcat_output', p))
    })()
    return () => cleanups.forEach((fn) => fn())
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [])

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const mod = e.metaKey || e.ctrlKey
      if (mod && e.key.toLowerCase() === 'k') {
        e.preventDefault()
        useAppStore.getState().setCommandPaletteOpen(!useAppStore.getState().commandPaletteOpen)
      }
      if (mod && /^[1-9]$/.test(e.key)) {
        const target = NAV[Number(e.key) - 1]
        if (target) {
          e.preventDefault()
          useAppStore.getState().setPage(target.id)
        }
      }
      if (mod && e.key.toLowerCase() === 'j') {
        e.preventDefault()
        const s = useAppStore.getState()
        s.setBottomOpen(!s.bottomOpen)
      }
    }
    window.addEventListener('keydown', onKey)
    return () => window.removeEventListener('keydown', onKey)
  }, [])

  useEffect(() => {
    const onClick = (e: MouseEvent) => {
      if (deviceMenuRef.current && !deviceMenuRef.current.contains(e.target as Node)) setDeviceMenuOpen(false)
    }
    document.addEventListener('mousedown', onClick)
    return () => document.removeEventListener('mousedown', onClick)
  }, [])

  useEffect(() => {
    if (store.page) {
      useAppStore.getState().updateSettings({ 'ui.activeTab': store.page }).catch(() => undefined)
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [store.page])

  useEffect(() => {
    const mq = window.matchMedia?.('(prefers-color-scheme: dark)')
    if (!mq) return
    const listener = () => {
      if (useAppStore.getState().theme === 'system') useAppStore.getState().applyTheme()
    }
    mq.addEventListener?.('change', listener)
    return () => mq.removeEventListener?.('change', listener)
  }, [])

  const connected = store.devices.filter((d) => d.state === 'device')
  const selectedDevice = connected.find((d) => d.serial === store.selectedDevice) || null
  const runningTasks = store.tasks.filter((t) => ['running', 'queued', 'waiting_approval', 'paused', 'retrying'].includes(t.status))
  const failedTasks = store.tasks.filter((t) => t.status === 'failed')
  const missingTools = store.tools.filter((t) => !t.installed)

  const renderPage = () => {
    switch (store.page) {
      case 'dashboard': return <DashboardPage />
      case 'devices': return <DevicesPage />
      case 'apps': return <AppsPage />
      case 'apk': return <ApkPage />
      case 'files': return <FilesPage />
      case 'media': return <MediaPage />
      case 'terminal': return <TerminalPage />
      case 'tasks': return <TasksPage />
      case 'settings': return <SettingsPage />
      default: return null
    }
  }

  return (
    <div className="flex h-full flex-col overflow-hidden">
      {/* Top bar */}
      <header className="flex h-11 shrink-0 items-center gap-2 border-b border-line bg-panel px-3">
        <button
          className="flex items-center gap-2 rounded px-1 py-0.5 text-[13px] font-semibold tracking-tight hover:bg-ink/5"
          onClick={() => setSidebarCollapsed((v) => !v)}
          title="折叠/展开侧栏"
        >
          <span className="flex h-5 w-5 items-center justify-center rounded bg-primary text-[11px] font-bold text-white">A</span>
          {!sidebarCollapsed && <span>AndroidTools</span>}
        </button>

        <div className="mx-1 h-5 w-px bg-line" />

        {/* Device selector */}
        <div className="relative" ref={deviceMenuRef}>
          <button
            data-testid="device-selector"
            className="flex h-7 items-center gap-2 rounded-md border border-line bg-app px-2 text-[12px] hover:border-primary/50"
            onClick={() => setDeviceMenuOpen((v) => !v)}
          >
            <span className={cls('h-2 w-2 rounded-full', selectedDevice ? 'bg-success' : store.devices.length ? 'bg-warning' : 'bg-muted/50')} />
            <span className="max-w-[240px] truncate">
              {selectedDevice
                ? selectedDevice.model || selectedDevice.serial
                : connected.length === 0
                  ? '无在线设备'
                  : connected.length === 1
                    ? connected[0].model || connected[0].serial
                    : `选择设备（${connected.length} 台在线）`}
            </span>
            {selectedDevice && (
              <span className="mono max-w-[140px] truncate text-[11px] text-muted">{selectedDevice.serial}</span>
            )}
          </button>
          {deviceMenuOpen && (
            <div className="absolute left-0 top-8 z-40 w-80 rounded-lg border border-line bg-panel p-1.5 shadow-xl">
              <div className="px-2 py-1 text-[11px] text-muted">已枚举设备（仅可操作选中的在线设备）</div>
              {store.devices.length === 0 && (
                <div className="px-2 py-3 text-[12px] text-muted">尚无设备。请在 Devices 页面连接或配对。</div>
              )}
              {store.devices.map((d) => (
                <button
                  key={d.serial}
                  className={cls(
                    'flex w-full items-center justify-between gap-2 rounded px-2 py-1.5 text-left text-[12px] hover:bg-ink/5',
                    store.selectedDevice === d.serial && 'bg-primary/8',
                  )}
                  onClick={() => {
                    if (d.state === 'device') {
                      store.selectDevice(d.serial)
                    } else {
                      store.notify('warning', `${d.serial} 当前状态为 ${d.state}，无法选择为活动设备`)
                    }
                    setDeviceMenuOpen(false)
                  }}
                >
                  <span className="min-w-0">
                    <span className="block truncate text-ink">{d.model || d.serial}</span>
                    <span className="mono block truncate text-[11px] text-muted">{d.serial}</span>
                  </span>
                  <span className={cls('shrink-0 text-[11px]', d.state === 'device' ? 'text-success' : 'text-warning')}>
                    {d.state}
                  </span>
                </button>
              ))}
              <div className="mt-1 flex items-center justify-between border-t border-line px-1 pt-1.5">
                <Button size="sm" variant="ghost" onClick={() => store.selectDevice(null)} disabled={!store.selectedDevice}>
                  清除选择（自动）
                </Button>
                <Button size="sm" variant="ghost" onClick={() => store.refreshDevices()}>
                  <RefreshCw size={12} /> 刷新
                </Button>
              </div>
            </div>
          )}
        </div>

        <div className="flex-1" />

        <button
          className="flex h-7 items-center gap-1.5 rounded-md border border-line px-2 text-[12px] text-muted hover:text-ink"
          onClick={() => store.setCommandPaletteOpen(true)}
          title="命令面板 (⌘K)"
        >
          <Command size={13} />
          <span className="hidden sm:inline">命令</span>
          <kbd className="hidden rounded bg-ink/5 px-1 text-[10px] md:inline">⌘K</kbd>
        </button>
        <button
          className="flex h-7 w-7 items-center justify-center rounded-md border border-line text-muted hover:text-ink"
          title={`主题：${store.theme}`}
          onClick={() => {
            const next = store.theme === 'light' ? 'dark' : store.theme === 'dark' ? 'system' : 'light'
            store.setTheme(next)
          }}
        >
          {store.theme === 'dark' ? <Moon size={14} /> : store.theme === 'light' ? <Sun size={14} /> : <span className="text-[10px]">A</span>}
        </button>
      </header>

      <div className="flex min-h-0 flex-1">
        {/* Sidebar */}
        <aside className={cls('flex shrink-0 flex-col border-r border-line bg-panel transition-all', sidebarCollapsed ? 'w-12' : 'w-52')}>
          <nav className="flex-1 space-y-0.5 overflow-y-auto p-1.5">
            {NAV.map((item, idx) => (
              <button
                key={item.id}
                onClick={() => store.setPage(item.id)}
                title={`${item.label} — ${item.hint} (⌘${idx + 1})`}
                className={cls(
                  'flex w-full items-center gap-2 rounded-md px-2 py-1.5 text-left text-[12.5px] transition-colors',
                  store.page === item.id
                    ? 'bg-primary/10 font-medium text-primary'
                    : 'text-muted hover:bg-ink/5 hover:text-ink',
                  sidebarCollapsed && 'justify-center px-0',
                )}
              >
                <span className="shrink-0">{item.icon}</span>
                {!sidebarCollapsed && <span className="truncate">{item.label}</span>}
                {!sidebarCollapsed && item.id === 'tasks' && runningTasks.some((t) => t.kind === 'workflow') && (
                  <span className="ml-auto rounded-full bg-warning/20 px-1.5 text-[10px] text-warning">运行中</span>
                )}
              </button>
            ))}
          </nav>
          {!sidebarCollapsed && (
            <div className="border-t border-line p-3 text-[11px] leading-relaxed text-muted">
              本地优先 · 默认不上传设备、APK、文件或日志。
            </div>
          )}
        </aside>

        {/* Main column */}
        <div className="flex min-w-0 flex-1 flex-col">
          <main className="min-h-0 flex-1 overflow-auto p-5">{renderPage()}</main>
          <TaskPanel />
        </div>
      </div>

      {/* Status bar */}
      <footer className="flex h-6 shrink-0 items-center gap-3 border-t border-line bg-panel px-3 text-[11px] text-muted">
        <span className="flex items-center gap-1">
          <span className={cls('h-1.5 w-1.5 rounded-full', store.tools.find((t) => t.id === 'adb')?.installed ? 'bg-success' : 'bg-danger')} />
          ADB {store.tools.find((t) => t.id === 'adb')?.installed ? '可用' : '未找到'}
        </span>
        <span>设备 {connected.length} 在线 / {store.devices.length} 总计</span>
        <span className={runningTasks.length ? 'text-primary' : ''}>运行中任务 {runningTasks.length}</span>
        {failedTasks.length > 0 && <span className="text-danger">失败 {failedTasks.length}</span>}
        {missingTools.length > 0 && (
          <button className="text-warning hover:underline" onClick={() => store.setPage('settings')}>
            缺失工具 {missingTools.length}
          </button>
        )}
        <span className="flex-1" />
        <button className="hover:text-ink" onClick={() => store.setBottomOpen(!store.bottomOpen)}>
          {store.bottomOpen ? '收起任务面板' : '展开任务面板'} (⌘J)
        </button>
        <span>v1.0.0</span>
      </footer>

      <CommandPalette />
      <Toasts />
    </div>
  )
}

function Toasts() {
  const toasts = useAppStore((s) => s.toasts)
  const dismiss = useAppStore((s) => s.dismissToast)
  return (
    <div className="pointer-events-none fixed bottom-8 right-4 z-50 flex w-[380px] max-w-[90vw] flex-col gap-2">
      {toasts.map((t) => {
        const tone =
          t.kind === 'error'
            ? 'border-danger/40 bg-danger/10 text-danger'
            : t.kind === 'success'
              ? 'border-success/40 bg-success/10 text-success'
              : t.kind === 'warning'
                ? 'border-warning/40 bg-warning/10 text-warning'
                : 'border-primary/40 bg-panel text-ink'
        const Icon = t.kind === 'error' ? AlertTriangle : t.kind === 'success' ? CheckCircle2 : Info
        return (
          <div key={t.id} className={cls('pointer-events-auto rounded-lg border px-3 py-2 shadow-lg backdrop-blur', tone)}>
            <div className="flex items-start gap-2">
              <Icon size={15} className="mt-0.5 shrink-0" />
              <div className="min-w-0 flex-1">
                <div className="text-[12px] font-medium leading-snug">{t.message}</div>
                {t.details && (
                  <pre className="mono mt-1 max-h-32 overflow-auto whitespace-pre-wrap break-words text-[11px] opacity-80">{t.details}</pre>
                )}
                {t.details && (
                  <button className="mt-1 text-[11px] underline" onClick={() => copyToClipboard(t.details || '')}>
                    复制详情
                  </button>
                )}
              </div>
              <button className="shrink-0 rounded p-0.5 hover:bg-black/10" onClick={() => dismiss(t.id)}>
                <X size={13} />
              </button>
            </div>
          </div>
        )
      })}
    </div>
  )
}
