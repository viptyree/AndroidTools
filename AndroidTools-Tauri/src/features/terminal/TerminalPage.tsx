import React, { useEffect, useMemo, useRef, useState } from 'react'
import { Terminal } from '@xterm/xterm'
import { FitAddon } from '@xterm/addon-fit'
import { Download, Pause, Play, Search, Square, TerminalSquare, Trash2 } from 'lucide-react'
import { useAppStore } from '../../stores/appStore'
import { api } from '../../lib/api'
import { onBus } from '../../lib/bus'
import { copyToClipboard } from '../../lib/format'
import { pickSavePath } from '../../lib/dialogs'
import { Button, Card, CodeBlock, EmptyState, ErrorBlock, InfoBanner, PageHeader, StatusBadge, Tabs } from '../../components/ui'

const MAX_LOGCAT_LINES = 5000

export default function TerminalPage() {
  const store = useAppStore()
  const connected = store.devices.filter((d) => d.state === 'device')
  const active = connected.find((d) => d.serial === store.selectedDevice) || (connected.length === 1 ? connected[0] : null)
  const serial = active?.serial ?? null
  const [tab, setTab] = useState('shell')

  // Terminal state
  const [sessionId, setSessionId] = useState<string | null>(null)
  const [shellStatus, setShellStatus] = useState<'closed' | 'opening' | 'open' | 'exited'>('closed')
  const termContainerRef = useRef<HTMLDivElement>(null)
  const termRef = useRef<Terminal | null>(null)
  const fitRef = useRef<FitAddon | null>(null)

  // Logcat state
  const [logSession, setLogSession] = useState<string | null>(null)
  const [logLines, setLogLines] = useState<string[]>([])
  const [logPaused, setLogPaused] = useState(false)
  const [logFilter, setLogFilter] = useState('')
  const [levelFilter, setLevelFilter] = useState('all')
  const [logError, setLogError] = useState<unknown>(null)
  const [logNotice, setLogNotice] = useState<string | null>(null)
  const pausedRef = useRef(false)
  const pendingRef = useRef<string[]>([])
  const logSessionRef = useRef<string | null>(null)
  const logEndRef = useRef<HTMLDivElement>(null)

  // Presets
  const [presetArg, setPresetArg] = useState('ro.product.model')
  const [presetBusy, setPresetBusy] = useState<string | null>(null)
  const [presetResult, setPresetResult] = useState<{ presetId: string; command: string; output: string } | null>(null)
  const [presetError, setPresetError] = useState<unknown>(null)

  useEffect(() => {
    pausedRef.current = logPaused
    if (!logPaused && pendingRef.current.length) {
      const pending = pendingRef.current
      pendingRef.current = []
      setLogLines((prev) => [...prev, ...pending].slice(-MAX_LOGCAT_LINES))
    }
  }, [logPaused])

  useEffect(() => {
    logSessionRef.current = logSession
  }, [logSession])

  // Logcat event stream
  useEffect(() => {
    const off = onBus('logcat_output', (payload: any) => {
      if (!payload || payload.sessionId !== logSessionRef.current) return
      if (payload.eof) {
        setLogNotice('logcat 流已结束（设备可能已断开）。')
        setLogSession(null)
        return
      }
      const raw = String(payload.data ?? '')
      const text = payload.stream === 'stderr' ? `[stderr] ${raw}` : raw
      const incoming = text
        .split(/\r?\n/)
        .filter((line) => line.length > 0)
      if (!incoming.length) return
      if (pausedRef.current) {
        pendingRef.current.push(...incoming)
        if (pendingRef.current.length > MAX_LOGCAT_LINES) {
          pendingRef.current = pendingRef.current.slice(-MAX_LOGCAT_LINES)
        }
      } else {
        setLogLines((prev) => [...prev, ...incoming].slice(-MAX_LOGCAT_LINES))
      }
    })
    return off
  }, [])

  useEffect(() => {
    if (!logPaused) logEndRef.current?.scrollIntoView({ block: 'end' })
  }, [logLines, logPaused])

  useEffect(() => {
    return () => {
      if (logSessionRef.current) {
        api.terminalLogcatStop(logSessionRef.current).catch(() => undefined)
      }
    }
  }, [])

  const openShell = async () => {
    if (!serial) return
    if (sessionId) await closeShell()
    setShellStatus('opening')
    try {
      const id = await api.terminalOpen(serial, 32, 100)
      setSessionId(id)
      setShellStatus('open')
    } catch (e) {
      setShellStatus('closed')
      store.notifyError(e, '打开 ADB shell 失败')
    }
  }

  const closeShell = async () => {
    if (sessionId) {
      try {
        await api.terminalClose(sessionId)
      } catch {
        // ignore close errors
      }
    }
    setSessionId(null)
    setShellStatus('closed')
  }

  // Mount xterm when session is open
  useEffect(() => {
    if (!sessionId || tab !== 'shell' || !termContainerRef.current) return
    const term = new Terminal({
      cursorBlink: true,
      fontSize: 12.5,
      fontFamily: 'ui-monospace, SFMono-Regular, Menlo, Consolas, monospace',
      scrollback: 5000,
      theme: store.theme === 'dark'
        ? { background: '#0f1117', foreground: '#e4e8f0', cursor: '#5b8dff' }
        : { background: '#ffffff', foreground: '#111827', cursor: '#2869e6' },
    })
    const fit = new FitAddon()
    term.loadAddon(fit)
    term.open(termContainerRef.current)
    try {
      fit.fit()
    } catch {
      // ignore initial fit race
    }
    termRef.current = term
    fitRef.current = fit
    const disposers: Array<() => void> = []

    const inputSub = term.onData((data) => {
      api.terminalSendInput(sessionId, data).catch((e) => store.notifyError(e, '写入终端失败'))
    })
    disposers.push(() => inputSub.dispose())

    disposers.push(
      onBus('terminal_output', (payload: any) => {
        if (!payload || payload.sessionId !== sessionId) return
        if (payload.eof) {
          setShellStatus('exited')
          term.write('\r\n\x1b[33m[会话已结束]\x1b[0m\r\n')
          return
        }
        term.write(payload.data || '')
      }),
    )

    let raf = 0
    const resize = () => {
      cancelAnimationFrame(raf)
      raf = requestAnimationFrame(() => {
        try {
          fit.fit()
          const { rows, cols } = term
          if (rows > 0 && cols > 0) {
            api.terminalResize(sessionId, rows, cols).catch(() => undefined)
          }
        } catch {
          // ignore resize errors during teardown
        }
      })
    }
    const observer = new ResizeObserver(resize)
    observer.observe(termContainerRef.current)
    window.addEventListener('resize', resize)
    setTimeout(() => {
      resize()
      term.focus()
    }, 60)

    return () => {
      observer.disconnect()
      window.removeEventListener('resize', resize)
      cancelAnimationFrame(raf)
      disposers.forEach((fn) => fn())
      term.dispose()
      termRef.current = null
      fitRef.current = null
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [sessionId, tab])

  const startLogcat = async () => {
    if (!serial) {
      setLogError({ code: 'NO_DEVICE', message: '请先选择在线设备。' })
      return
    }
    setLogError(null)
    setLogNotice(null)
    try {
      if (logSession) await api.terminalLogcatStop(logSession)
      const id = await api.terminalLogcatStart(serial)
      setLogSession(id)
      logSessionRef.current = id
      setLogLines([])
      pendingRef.current = []
      setLogPaused(false)
    } catch (e) {
      setLogError(e)
    }
  }

  const stopLogcat = async () => {
    if (!logSession) return
    try {
      await api.terminalLogcatStop(logSession)
      setLogNotice('已停止 logcat。')
    } catch (e) {
      setLogError(e)
    } finally {
      setLogSession(null)
      logSessionRef.current = null
    }
  }

  const filteredLines = useMemo(() => {
    const q = logFilter.trim().toLowerCase()
    return logLines.filter((line) => {
      if (q && !line.toLowerCase().includes(q)) return false
      if (levelFilter !== 'all') {
        const m = line.match(/\s([VDIWEFA])\//)
        if (!m || m[1] !== levelFilter) return false
      }
      return true
    })
  }, [logLines, logFilter, levelFilter])

  const exportLogcat = async () => {
    const path = await pickSavePath('导出 Logcat 日志', 'logcat.txt')
    if (!path) return
    try {
      const saved = await api.filesExportText(path, filteredLines.join('\n'))
      setLogNotice(`已导出 ${filteredLines.length} 行到 ${saved}`)
    } catch (e) {
      setLogError(e)
    }
  }

  const runPreset = async (presetId: string) => {
    if (!serial) {
      setPresetError({ code: 'NO_DEVICE', message: '请先选择在线设备。' })
      return
    }
    setPresetBusy(presetId)
    setPresetError(null)
    setPresetResult(null)
    try {
      const res = await api.terminalRunPreset(serial, presetId, presetId === 'device_props' ? presetArg : undefined)
      setPresetResult(res)
    } catch (e) {
      setPresetError(e)
    } finally {
      setPresetBusy(null)
    }
  }

  return (
    <div className="flex h-full flex-col">
      <PageHeader
        title="Terminal"
        description="ADB Shell 交互 PTY、实时 Logcat 与预定义一次性命令。后端不接受任意宿主 shell 脚本；Logcat 前端环形缓冲上限 5000 行。"
      />
      {!serial && <div className="mb-3"><InfoBanner tone="warning">需要在线设备。请在顶部选择器选择设备。</InfoBanner></div>}
      <Tabs
        tabs={[
          { id: 'shell', label: 'ADB Shell' },
          { id: 'logcat', label: 'Logcat', badge: logLines.length || undefined },
          { id: 'presets', label: '预设命令' },
        ]}
        active={tab}
        onChange={setTab}
      />

      {tab === 'shell' && (
        <div className="mt-4 flex min-h-0 flex-1 flex-col">
          <div className="mb-2 flex flex-wrap items-center gap-2">
            <Button variant="primary" loading={shellStatus === 'opening'} disabled={!serial || shellStatus === 'opening'} onClick={openShell}>
              <TerminalSquare size={13} /> {sessionId ? '重新打开 Shell' : '打开 ADB Shell'}
            </Button>
            <Button onClick={closeShell} disabled={!sessionId}>
              <Square size={12} /> 关闭会话
            </Button>
            <StatusBadge
              status={shellStatus === 'open' ? 'success' : shellStatus === 'opening' ? 'running' : shellStatus === 'exited' ? 'warning' : 'muted'}
              label={shellStatus === 'open' ? '会话运行中' : shellStatus === 'opening' ? '正在启动' : shellStatus === 'exited' ? '已结束' : '未连接'}
            />
            {active && <span className="mono text-[11px] text-muted">{active.serial}</span>}
            <span className="text-[11px] text-muted">终端尺寸自适应；设备断开时 PTY 会收到 EOF 并保留上述输出。</span>
          </div>
          <Card className="flex min-h-0 flex-1 flex-col p-0" >
            <div className="min-h-[420px] flex-1 overflow-hidden rounded-md bg-panel p-1" ref={termContainerRef}>
              {!sessionId && (
                <div className="flex h-full items-center justify-center">
                  <EmptyState icon={<TerminalSquare size={26} />} title="未打开终端会话" description="点击“打开 ADB Shell”启动 adb -s <serial> shell 的伪终端会话。" />
                </div>
              )}
            </div>
          </Card>
        </div>
      )}

      {tab === 'logcat' && (
        <div className="mt-4 min-h-0 flex-1">
          {logError ? <ErrorBlock error={logError} onDismiss={() => setLogError(null)} /> : null}
          {logNotice && <div className="mb-2"><InfoBanner tone="info">{logNotice}</InfoBanner></div>}
          <Card
            title="Logcat 实时流"
            description="adb -s <serial> logcat -v threadtime；最多保留最近 5000 行，暂停时缓存并在恢复后合并。"
            actions={
              <>
                {!logSession ? (
                  <Button size="sm" variant="primary" disabled={!serial} onClick={startLogcat}><Play size={12} /> 开始捕获</Button>
                ) : (
                  <Button size="sm" variant="danger" onClick={stopLogcat}><Square size={12} /> 停止捕获</Button>
                )}
                <Button size="sm" onClick={() => setLogPaused((v) => !v)} disabled={!logSession}>
                  {logPaused ? <Play size={12} /> : <Pause size={12} />} {logPaused ? '恢复滚动' : '暂停滚动'}
                </Button>
                <Button size="sm" onClick={() => setLogLines([])}><Trash2 size={12} /> 清空</Button>
                <Button size="sm" onClick={() => copyToClipboard(filteredLines.join('\n'))}>复制</Button>
                <Button size="sm" onClick={exportLogcat}><Download size={12} /> 导出</Button>
              </>
            }
          >
            <div className="mb-2 flex flex-wrap items-center gap-2">
              <div className="flex flex-1 items-center gap-1.5 rounded-md border border-line bg-app px-2">
                <Search size={13} className="text-muted" />
                <input className="h-7 flex-1 bg-transparent text-[12px] outline-none" placeholder="过滤关键字" value={logFilter} onChange={(e) => setLogFilter(e.target.value)} />
              </div>
              <select className="input h-7 w-36 py-0" value={levelFilter} onChange={(e) => setLevelFilter(e.target.value)}>
                <option value="all">全部级别</option>
                <option value="V">Verbose</option>
                <option value="D">Debug</option>
                <option value="I">Info</option>
                <option value="W">Warn</option>
                <option value="E">Error</option>
                <option value="F">Fatal</option>
              </select>
              <span className="text-[11px] text-muted">
                显示 {filteredLines.length} / 缓冲 {logLines.length} 行 {logPaused ? '（已暂停，新日志在缓存）' : ''}
              </span>
            </div>
            <div className="max-h-[calc(100vh-360px)] min-h-[300px] overflow-auto rounded-md border border-line bg-app p-2">
              {filteredLines.length === 0 ? (
                <div className="py-10 text-center text-[12px] text-muted">
                  {logSession ? '等待 logcat 输出…' : '尚未开始捕获。点击“开始捕获”读取设备日志。'}
                </div>
              ) : (
                filteredLines.map((line, i) => {
                  const isErr = /\sE\//.test(line) || /\sF\//.test(line)
                  const isWarn = /\sW\//.test(line)
                  return (
                    <div key={i} className={`mono whitespace-pre-wrap break-words text-[11px] leading-[1.5] ${isErr ? 'text-danger' : isWarn ? 'text-warning' : 'text-ink'}`}>
                      {line}
                    </div>
                  )
                })
              )}
              {!logPaused && <div ref={logEndRef} />}
            </div>
          </Card>
        </div>
      )}

      {tab === 'presets' && (
        <div className="mt-4 grid gap-4 xl:grid-cols-[minmax(0,360px)_minmax(0,1fr)]">
          <Card title="预定义一次性 ADB 命令" description="后端白名单：仅以下四种固定命令模板；不接受自由脚本。">
            <div className="space-y-2">
              <div>
                <label className="label">device_props 属性名（默认 ro.product.model）</label>
                <input className="input mono" value={presetArg} onChange={(e) => setPresetArg(e.target.value)} />
              </div>
              <div className="grid grid-cols-2 gap-1.5">
                <Button variant="primary" loading={presetBusy === 'device_props'} disabled={!serial || presetBusy !== null} onClick={() => runPreset('device_props')}>
                  读取设备属性
                </Button>
                <Button loading={presetBusy === 'third_party_packages'} disabled={!serial || presetBusy !== null} onClick={() => runPreset('third_party_packages')}>
                  列出第三方应用
                </Button>
                <Button loading={presetBusy === 'battery_status'} disabled={!serial || presetBusy !== null} onClick={() => runPreset('battery_status')}>
                  查看电池状态
                </Button>
                <Button loading={presetBusy === 'screen_size'} disabled={!serial || presetBusy !== null} onClick={() => runPreset('screen_size')}>
                  查看屏幕分辨率
                </Button>
              </div>
              <InfoBanner>
                无历史保存：本页每次执行只记录 TaskManager 任务事件；不保存配对码、密码等凭据。超时 60 秒。
              </InfoBanner>
            </div>
          </Card>
          <Card title="命令输出" description={presetResult ? presetResult.command : '选择左侧预设并执行'}>
            {presetError ? <ErrorBlock error={presetError} onDismiss={() => setPresetError(null)} /> : null}
            {!presetResult ? (
              <EmptyState title="等待执行" description="输出会原样显示，可复制。" />
            ) : (
              <>
                <CodeBlock text={presetResult.output || '（空输出）'} maxHeight={460} />
                <Button size="sm" className="mt-2" onClick={() => copyToClipboard(presetResult.output)}>复制输出</Button>
              </>
            )}
          </Card>
        </div>
      )}
    </div>
  )
}
