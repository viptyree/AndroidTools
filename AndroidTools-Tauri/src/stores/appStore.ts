import { create } from 'zustand'
import { api, errorText } from '../lib/api'
import type { AppErrorShape, Device, TaskEvent, TaskRecord, ToolStatus } from '../types'

export type PageId =
  | 'dashboard'
  | 'devices'
  | 'apps'
  | 'apk'
  | 'files'
  | 'media'
  | 'terminal'
  | 'tasks'
  | 'settings'

export interface LogEntry {
  id: string
  time: string
  level: string
  message: string
}

export interface ToastItem {
  id: string
  kind: 'info' | 'success' | 'warning' | 'error'
  message: string
  details?: string
}

type Theme = 'light' | 'dark' | 'system'

interface AppState {
  page: PageId
  setPage: (page: PageId) => void
  theme: Theme
  setTheme: (theme: Theme) => Promise<void>
  applyTheme: () => void

  settings: Record<string, any>
  loadSettings: () => Promise<void>
  updateSettings: (patch: Record<string, any>) => Promise<void>

  devices: Device[]
  selectedDevice: string | null
  refreshDevices: () => Promise<Device[]>
  selectDevice: (serial: string | null) => Promise<void>
  setDevicesFromEvent: (devices: Device[]) => void

  tools: ToolStatus[]
  refreshTools: () => Promise<ToolStatus[]>

  tasks: TaskRecord[]
  refreshTasks: () => Promise<void>
  bottomOpen: boolean
  setBottomOpen: (open: boolean) => void
  selectedTaskId: string | null
  selectTask: (id: string | null) => void
  taskEvents: Record<string, TaskEvent[]>
  appendTaskEvent: (event: TaskEvent) => void

  logs: LogEntry[]
  pushLog: (level: string, message: string) => void
  clearLogs: () => void

  toasts: ToastItem[]
  notify: (kind: ToastItem['kind'], message: string, details?: string) => void
  notifyError: (err: unknown, prefix?: string) => void
  dismissToast: (id: string) => void

  apkWorkspacePath: string | null
  setApkWorkspacePath: (path: string | null) => void
  pendingApkPath: string | null
  setPendingApkPath: (path: string | null) => void

  commandPaletteOpen: boolean
  setCommandPaletteOpen: (open: boolean) => void
}

let logSeq = 0
let toastSeq = 0

function currentThemeIsDark(theme: Theme): boolean {
  if (theme === 'dark') return true
  if (theme === 'light') return false
  return typeof window !== 'undefined' && window.matchMedia?.('(prefers-color-scheme: dark)').matches
}

export const useAppStore = create<AppState>((set, get) => ({
  page: 'dashboard',
  setPage: (page) => set({ page }),

  theme: 'system',
  setTheme: async (theme) => {
    set({ theme })
    get().applyTheme()
    try {
      await get().updateSettings({ 'ui.theme': theme })
    } catch (e) {
      get().notifyError(e, '保存主题设置失败')
    }
  },
  applyTheme: () => {
    if (typeof document === 'undefined') return
    const dark = currentThemeIsDark(get().theme)
    document.documentElement.classList.toggle('dark', dark)
  },

  settings: {},
  loadSettings: async () => {
    try {
      const settings = await api.settingsGet()
      const theme = (settings['ui.theme'] as Theme) || 'system'
      const selected = (settings['ui.selectedDevice'] as string) || null
      const active = (settings['ui.activeTab'] as PageId) || undefined
      set({
        settings,
        theme,
        selectedDevice: selected || get().selectedDevice,
        page: active && ['dashboard','devices','apps','apk','files','media','terminal','tasks','settings'].includes(active) ? active : get().page,
      })
      get().applyTheme()
    } catch (e) {
      get().notifyError(e, '加载设置失败')
    }
  },
  updateSettings: async (patch) => {
    try {
      const settings = await api.settingsUpdate(patch)
      set({ settings })
    } catch (e) {
      get().notifyError(e, '保存设置失败')
      throw e
    }
  },

  devices: [],
  selectedDevice: null,
  refreshDevices: async () => {
    try {
      const devices = await api.listDevices()
      get().setDevicesFromEvent(devices)
      return devices
    } catch (e) {
      get().notifyError(e, '刷新设备失败')
      return []
    }
  },
  setDevicesFromEvent: (devices) => {
    set({ devices })
    const state = get()
    const connected = devices.filter((d) => d.state === 'device')
    const selected = state.selectedDevice
    if (selected && connected.some((d) => d.serial === selected)) return
    if (connected.length === 1) {
      const serial = connected[0].serial
      set({ selectedDevice: serial })
      api.selectDevice(serial).catch(() => undefined)
    } else if (selected && !devices.some((d) => d.serial === selected)) {
      // Keep the selection stale? No — clear when the device vanished.
      set({ selectedDevice: null })
      api.selectDevice(null).catch(() => undefined)
    }
  },
  selectDevice: async (serial) => {
    set({ selectedDevice: serial })
    try {
      await api.selectDevice(serial)
    } catch (e) {
      get().notifyError(e, '选择设备失败')
    }
  },

  tools: [],
  refreshTools: async () => {
    try {
      const tools = await api.detectTools()
      set({ tools })
      return tools
    } catch (e) {
      get().notifyError(e, '检测工具失败')
      return []
    }
  },

  tasks: [],
  refreshTasks: async () => {
    try {
      const tasks = await api.tasksList(100)
      set({ tasks })
    } catch {
      // task refresh must never spam errors
    }
  },
  bottomOpen: false,
  setBottomOpen: (open) => set({ bottomOpen: open }),
  selectedTaskId: null,
  selectTask: (id) => set({ selectedTaskId: id, bottomOpen: id ? true : get().bottomOpen }),
  taskEvents: {},
  appendTaskEvent: (event) => {
    set((state) => {
      const list = state.taskEvents[event.taskId] ? [...state.taskEvents[event.taskId], event] : [event]
      // Keep the last 2000 events per task in memory.
      const trimmed = list.length > 2000 ? list.slice(list.length - 2000) : list
      return {
        taskEvents: { ...state.taskEvents, [event.taskId]: trimmed },
        logs: [
          ...state.logs,
          {
            id: `log-${++logSeq}`,
            time: event.occurredAt || new Date().toISOString(),
            level: event.level,
            message: event.message,
          },
        ].slice(-1000),
      }
    })
  },

  logs: [],
  pushLog: (level, message) => {
    set((state) => ({
      logs: [...state.logs, { id: `log-${++logSeq}`, time: new Date().toISOString(), level, message }].slice(-1000),
    }))
  },
  clearLogs: () => set({ logs: [] }),

  toasts: [],
  notify: (kind, message, details) => {
    const id = `toast-${++toastSeq}`
    set((state) => ({ toasts: [...state.toasts, { id, kind, message, details }].slice(-5) }))
    if (kind !== 'error') {
      setTimeout(() => get().dismissToast(id), 5000)
    }
  },
  notifyError: (err, prefix) => {
    const shaped = err as AppErrorShape
    const text = errorText(err)
    const id = `toast-${++toastSeq}`
    set((state) => ({
      toasts: [
        ...state.toasts,
        {
          id,
          kind: 'error' as const,
          message: prefix ? `${prefix}：${shaped?.message || String(err)}` : shaped?.message || errorText(err),
          details: shaped?.details || (prefix ? text : undefined),
        },
      ].slice(-5),
    }))
  },
  dismissToast: (id) => set((state) => ({ toasts: state.toasts.filter((t) => t.id !== id) })),

  apkWorkspacePath: null,
  setApkWorkspacePath: (path) => set({ apkWorkspacePath: path, settings: { ...get().settings, 'apk.workspacePath': path } }),
  pendingApkPath: null,
  setPendingApkPath: (path) => set({ pendingApkPath: path }),

  commandPaletteOpen: false,
  setCommandPaletteOpen: (open) => set({ commandPaletteOpen: open }),
}))
