import React, { useEffect, useRef, useState } from 'react'
import { ChevronDown, ChevronUp, Copy, Download, RotateCcw, Square, Trash2, XCircle } from 'lucide-react'
import { useAppStore } from '../stores/appStore'
import { api, errorText } from '../lib/api'
import { copyToClipboard, formatTime } from '../lib/format'
import { Button, EmptyState, StatusBadge } from './ui'
import type { TaskEvent } from '../types'

const EMPTY_EVENTS: TaskEvent[] = []

export default function TaskPanel() {
  const open = useAppStore((s) => s.bottomOpen)
  const setOpen = useAppStore((s) => s.setBottomOpen)
  const tasks = useAppStore((s) => s.tasks)
  const selectedTaskId = useAppStore((s) => s.selectedTaskId)
  const selectTask = useAppStore((s) => s.selectTask)
  const events = useAppStore((s) =>
    s.selectedTaskId ? s.taskEvents[s.selectedTaskId] ?? EMPTY_EVENTS : EMPTY_EVENTS,
  )
  const appendTaskEvent = useAppStore((s) => s.appendTaskEvent)
  const refreshTasks = useAppStore((s) => s.refreshTasks)
  const logs = useAppStore((s) => s.logs)
  const clearLogs = useAppStore((s) => s.clearLogs)
  const notify = useAppStore((s) => s.notify)
  const notifyError = useAppStore((s) => s.notifyError)
  const [height, setHeight] = useState(240)
  const [tab, setTab] = useState<'task' | 'logs'>('task')
  const [busy, setBusy] = useState<string | null>(null)
  const dragRef = useRef<{ startY: number; startH: number } | null>(null)
  const logEndRef = useRef<HTMLDivElement>(null)

  useEffect(() => {
    if (selectedTaskId) setTab('task')
  }, [selectedTaskId])

  useEffect(() => {
    if (!open) return
    refreshTasks()
    if (selectedTaskId) {
      api.tasksGet(selectedTaskId).then((res) => {
        res.events.forEach((ev) => appendTaskEvent(ev))
      }).catch(() => undefined)
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [selectedTaskId, open])

  useEffect(() => {
    logEndRef.current?.scrollIntoView({ block: 'end' })
  }, [events.length, logs.length, tab])

  useEffect(() => {
    const onMove = (e: MouseEvent) => {
      if (!dragRef.current) return
      const delta = dragRef.current.startY - e.clientY
      setHeight(Math.min(600, Math.max(140, dragRef.current.startH + delta)))
    }
    const onUp = () => {
      dragRef.current = null
    }
    window.addEventListener('mousemove', onMove)
    window.addEventListener('mouseup', onUp)
    return () => {
      window.removeEventListener('mousemove', onMove)
      window.removeEventListener('mouseup', onUp)
    }
  }, [])

  const selectedTask = tasks.find((t) => t.id === selectedTaskId) || null
  const activeTask = selectedTask || tasks[0] || null

  const taskAction = async (label: string, fn: () => Promise<string>) => {
    setBusy(label)
    try {
      const msg = await fn()
      notify('success', msg)
      await refreshTasks()
    } catch (e) {
      notifyError(e, label)
    } finally {
      setBusy(null)
    }
  }

  return (
    <div className="shrink-0 border-t border-line bg-panel" style={{ height: open ? height : 32 }}>
      <div
        className="flex h-8 cursor-row-resize items-center gap-2 border-b border-line px-3 text-[12px]"
        onMouseDown={(e) => {
          if (!open) return
          dragRef.current = { startY: e.clientY, startH: height }
        }}
      >
        <button className="flex items-center gap-1 font-medium text-ink" onClick={() => setOpen(!open)}>
          {open ? <ChevronDown size={13} /> : <ChevronUp size={13} />}
          任务与输出
        </button>
        {open && (
          <>
            <button className={tab === 'task' ? 'text-primary' : 'text-muted'} onClick={() => setTab('task')}>
              任务
            </button>
            <button className={tab === 'logs' ? 'text-primary' : 'text-muted'} onClick={() => setTab('logs')}>
              日志
            </button>
            <span className="ml-auto flex items-center gap-1">
              {activeTask && tab === 'task' && (
                <>
                  <Button size="sm" variant="ghost" disabled={busy !== null} onClick={() => taskAction('导出日志', () => api.tasksExportLog(activeTask.id))}>
                    <Download size={12} /> 导出日志
                  </Button>
                  <Button
                    size="sm"
                    variant="ghost"
                    disabled={busy !== null}
                    onClick={() => taskAction('取消任务', () => api.tasksCancel(activeTask.id))}
                  >
                    <Square size={12} /> 取消
                  </Button>
                  {(activeTask.status === 'failed' || activeTask.status === 'interrupted') && (
                    <Button size="sm" variant="ghost" disabled={busy !== null} onClick={() => taskAction('重试任务', () => api.tasksRetry(activeTask.id))}>
                      <RotateCcw size={12} /> 重试
                    </Button>
                  )}
                </>
              )}
              {tab === 'logs' && (
                <Button size="sm" variant="ghost" onClick={clearLogs}>
                  <Trash2 size={12} /> 清空界面日志
                </Button>
              )}
            </span>
          </>
        )}
      </div>
      {open && (
        <div className="flex h-[calc(100%-32px)] min-h-0">
          {tab === 'task' ? (
            <>
              <div className="w-64 shrink-0 overflow-auto border-r border-line p-1.5">
                {tasks.length === 0 && <div className="px-2 py-4 text-[12px] text-muted">暂无任务记录。</div>}
                {tasks.map((t) => (
                  <button
                    key={t.id}
                    onClick={() => selectTask(t.id)}
                    className={`mb-1 block w-full rounded-md px-2 py-1.5 text-left text-[12px] ${selectedTaskId === t.id ? 'bg-primary/10' : 'hover:bg-ink/5'}`}
                  >
                    <div className="flex items-center justify-between gap-2">
                      <span className="truncate font-medium">{t.title}</span>
                      <StatusBadge status={t.status} />
                    </div>
                    <div className="mt-0.5 flex items-center justify-between text-[10px] text-muted">
                      <span className="mono truncate">{t.kind}</span>
                      <span>{formatTime(t.startedAt)}</span>
                    </div>
                  </button>
                ))}
              </div>
              <div className="min-w-0 flex-1 overflow-auto p-3">
                {!activeTask ? (
                  <EmptyState title="选择任务查看输出" description="执行操作后，这里会展示真实任务事件、退出信息与可复制的错误详情。" />
                ) : (
                  <>
                    <div className="mb-2 flex flex-wrap items-center gap-2 text-[12px]">
                      <span className="font-medium">{activeTask.title}</span>
                      <StatusBadge status={activeTask.status} />
                      {activeTask.deviceSerial && <span className="mono text-muted">{activeTask.deviceSerial}</span>}
                      <span className="mono text-[11px] text-muted">{activeTask.id}</span>
                      <span className="ml-auto flex gap-1">
                        <Button size="sm" variant="ghost" onClick={() => copyToClipboard(events.map((e) => `[${e.level}] ${e.message}`).join('\n'))}>
                          <Copy size={12} /> 复制输出
                        </Button>
                      </span>
                    </div>
                    {activeTask.error && (
                      <pre className="mono mb-2 max-h-40 overflow-auto whitespace-pre-wrap break-words rounded-md border border-danger/30 bg-danger/8 p-2 text-[12px] text-danger">
                        {`${activeTask.error.message}${activeTask.error.details ? `\n${activeTask.error.details}` : ''}${activeTask.error.actionHint ? `\n建议：${activeTask.error.actionHint}` : ''}`}
                      </pre>
                    )}
                    <div className="space-y-1">
                      {events.length === 0 && (
                        <div className="text-[12px] text-muted">
                          {selectedTaskId ? '正在加载事件…' : '点击左侧任务查看其输出事件。'}
                        </div>
                      )}
                      {events.map((ev, i) => (
                        <div key={`${ev.seq}-${i}`} className="flex gap-2 font-mono text-[11.5px] leading-relaxed">
                          <span className="shrink-0 text-muted">{formatTime(ev.occurredAt)}</span>
                          <span className={`shrink-0 uppercase ${ev.level === 'error' ? 'text-danger' : ev.level === 'success' ? 'text-success' : ev.level === 'warning' ? 'text-warning' : 'text-primary'}`}>
                            {ev.level}
                          </span>
                          <span className="min-w-0 whitespace-pre-wrap break-words">{ev.message}</span>
                        </div>
                      ))}
                      <div ref={logEndRef} />
                    </div>
                  </>
                )}
              </div>
            </>
          ) : (
            <div className="min-w-0 flex-1 overflow-auto p-3">
              {logs.length === 0 ? (
                <EmptyState title="暂无界面日志" description="任务事件与操作结果会追加到这里（最多保留 1000 条）。" />
              ) : (
                <div className="space-y-0.5">
                  {logs.map((log) => (
                    <div key={log.id} className="flex gap-2 font-mono text-[11.5px]">
                      <span className="shrink-0 text-muted">{formatTime(log.time)}</span>
                      <span className="uppercase text-primary">{log.level}</span>
                      <span className="whitespace-pre-wrap break-words">{log.message}</span>
                    </div>
                  ))}
                  <div ref={logEndRef} />
                </div>
              )}
            </div>
          )}
        </div>
      )}
    </div>
  )
}
