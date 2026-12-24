import React, { useEffect, useRef, useState } from 'react'
import { Activity, Cpu, PlugZap, Power, RefreshCw, ShieldCheck, Wifi, WifiOff } from 'lucide-react'
import { useAppStore } from '../../stores/appStore'
import { api, errorText } from '../../lib/api'
import type { Device, DeviceInfo } from '../../types'
import { formatTime } from '../../lib/format'
import { Button, Card, ConfirmDialog, EmptyState, ErrorBlock, InfoBanner, KeyValue, PageHeader, StatusBadge } from '../../components/ui'

export default function DevicesPage() {
  const store = useAppStore()
  const devices = store.devices
  const selectedSerial = store.selectedDevice
  const selected = devices.find((d) => d.serial === selectedSerial) || null
  const connected = devices.filter((d) => d.state === 'device')
  const active = selected && selected.state === 'device' ? selected : connected.length === 1 ? connected[0] : null

  const [busy, setBusy] = useState<string | null>(null)
  const [error, setError] = useState<unknown>(null)
  const [notice, setNotice] = useState<string | null>(null)
  const [info, setInfo] = useState<DeviceInfo | null>(null)
  const [root, setRoot] = useState<any>(null)
  const [pairAddress, setPairAddress] = useState('')
  const [pairCode, setPairCode] = useState('')
  const [connectAddress, setConnectAddress] = useState('')
  const [rebootMode, setRebootMode] = useState('system')
  const [confirm, setConfirm] = useState<null | { kind: 'reboot' | 'server-stop' | 'disconnect' | 'root-su' }>(null)
  const [metrics, setMetrics] = useState<any[]>([])
  const [sampling, setSampling] = useState(false)
  const timerRef = useRef<number | null>(null)

  useEffect(() => {
    store.refreshDevices()
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [])

  useEffect(() => {
    setPairAddress((store.settings['adb.pairAddress'] as string) || '')
    setConnectAddress((store.settings['adb.connectAddress'] as string) || '')
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [store.settings['adb.pairAddress'], store.settings['adb.connectAddress']])

  useEffect(() => {
    return () => {
      if (timerRef.current) window.clearInterval(timerRef.current)
    }
  }, [])

  const run = async (label: string, fn: () => Promise<any>, onOk?: (res: any) => void) => {
    setBusy(label)
    setError(null)
    setNotice(null)
    try {
      const res = await fn()
      onOk?.(res)
      if (typeof res === 'string') setNotice(res)
      await store.refreshDevices()
      await store.refreshTasks()
    } catch (e) {
      setError(e)
    } finally {
      setBusy(null)
    }
  }

  const savePairAddress = async (value: string) => {
    setPairAddress(value)
    try {
      await store.updateSettings({ 'adb.pairAddress': value })
    } catch {
      // error already surfaced by store
    }
  }
  const saveConnectAddress = async (value: string) => {
    setConnectAddress(value)
    try {
      await store.updateSettings({ 'adb.connectAddress': value })
    } catch {
      // error already surfaced by store
    }
  }

  const doPair = async () => {
    if (!pairAddress.trim() || !pairCode.trim()) {
      setError({ code: 'INVALID_INPUT', message: '请输入配对地址（host:pair_port）和配对码。' })
      return
    }
    await run('pair', async () => {
      try {
        return await api.pair(pairAddress.trim(), pairCode.trim())
      } finally {
        // One-time code must never persist beyond this attempt.
        setPairCode('')
      }
    })
  }

  const startMetrics = () => {
    if (!active) return
    if (timerRef.current) window.clearInterval(timerRef.current)
    setSampling(true)
    const poll = async () => {
      try {
        const m = await api.metrics(active.serial)
        setMetrics((prev) => [...prev, m].slice(-60))
      } catch (e) {
        setError(e)
      }
    }
    poll()
    timerRef.current = window.setInterval(poll, 2000)
  }
  const stopMetrics = () => {
    setSampling(false)
    if (timerRef.current) window.clearInterval(timerRef.current)
    timerRef.current = null
  }

  const isWirelessSerial = (d: Device) => d.serial.includes(':')
  const selectedWireless = active && isWirelessSerial(active) ? active : null

  return (
    <div>
      <PageHeader
        title="Devices"
        description="设备发现、无线配对/连接、设备信息、重启确认、Root 状态与环境监控。所有设备操作使用明确选中的设备。"
        actions={
          <>
            <Button onClick={() => run('refresh', () => store.refreshDevices())} loading={busy === 'refresh'}>
              <RefreshCw size={13} /> 刷新设备
            </Button>
            <Button variant="ghost" disabled={busy !== null} onClick={() => setConfirm({ kind: 'server-stop' })}>
              <Power size={13} /> 停止 ADB server
            </Button>
            <Button variant="ghost" disabled={busy !== null} onClick={() => run('server-start', () => api.serverAction('start'))}>
              启动 ADB server
            </Button>
          </>
        }
      />
      {error ? <ErrorBlock error={error} onDismiss={() => setError(null)} /> : null}
      {notice && <InfoBanner tone="success">{notice}</InfoBanner>}

      {devices.length === 0 ? (
        <EmptyState
          icon={<WifiOff size={26} />}
          title="未发现设备"
          description="连接 USB 并开启 USB 调试，或开启手机无线调试后使用下方配对。若 adb 未安装，请先前往 Settings。"
          action={<Button variant="primary" onClick={() => store.setPage('settings')}>检查 ADB 工具</Button>}
        />
      ) : (
        <Card title="设备列表" description="点击在线设备设为当前操作目标；offline / unauthorized 状态仅展示，不能执行破坏性操作。">
          <div className="overflow-auto">
            <table className="w-full text-left text-[12px]">
              <thead className="text-muted">
                <tr className="border-b border-line">
                  <th className="py-1.5 pr-3 font-medium">设备</th>
                  <th className="py-1.5 pr-3 font-medium">序列号</th>
                  <th className="py-1.5 pr-3 font-medium">状态</th>
                  <th className="py-1.5 pr-3 font-medium">产品</th>
                  <th className="py-1.5 pr-3 font-medium">Transport</th>
                  <th className="py-1.5 pr-3 font-medium">最近发现</th>
                  <th className="py-1.5 text-right font-medium">操作</th>
                </tr>
              </thead>
              <tbody>
                {devices.map((d) => (
                  <tr key={d.serial} className={`border-b border-line/60 ${selectedSerial === d.serial ? 'bg-primary/5' : ''}`}>
                    <td className="py-2 pr-3">
                      <div className="font-medium">{d.model || '未知型号'}</div>
                    </td>
                    <td className="mono py-2 pr-3">{d.serial}</td>
                    <td className="py-2 pr-3">
                      <StatusBadge status={d.state} label={d.stateRaw || d.state} />
                    </td>
                    <td className="py-2 pr-3 text-muted">{d.product || '—'}</td>
                    <td className="mono py-2 pr-3 text-muted">{d.transportId || '—'}</td>
                    <td className="py-2 pr-3 text-muted">{formatTime(d.lastSeen)}</td>
                    <td className="py-2 text-right">
                      <Button
                        size="sm"
                        variant={selectedSerial === d.serial ? 'primary' : 'default'}
                        disabled={d.state !== 'device'}
                        onClick={() => store.selectDevice(d.serial)}
                      >
                        选为当前设备
                      </Button>
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
          {connected.length > 1 && !selectedSerial && (
            <div className="mt-3">
              <InfoBanner tone="warning">
                检测到多台在线设备。为避免误操作，请先在列表或顶部选择器中明确选择目标设备；未选择时所有设备操作都会被后端拒绝。
              </InfoBanner>
            </div>
          )}
        </Card>
      )}

      <div className="mt-4 grid gap-4 xl:grid-cols-2">
        <Card title="无线调试" description="配对端口与连接端口不同：配对使用 host:pair_port，连接使用 host:connect_port。配对码仅本次使用，不写入日志/数据库。">
          <div className="space-y-3">
            <div>
              <label className="label">配对地址（host:pair_port）</label>
              <input
                className="input mono"
                placeholder="192.168.1.20:37123"
                value={pairAddress}
                onChange={(e) => setPairAddress(e.target.value)}
                onBlur={(e) => savePairAddress(e.target.value)}
              />
            </div>
            <div>
              <label className="label">一次性配对码（不持久化）</label>
              <input
                className="input mono"
                type="password"
                autoComplete="off"
                placeholder="6 位配对码"
                value={pairCode}
                onChange={(e) => setPairCode(e.target.value)}
              />
            </div>
            <div className="flex items-center gap-2">
              <Button variant="primary" loading={busy === 'pair'} onClick={doPair} disabled={busy !== null || !pairAddress.trim() || !pairCode.trim()}>
                <Wifi size={13} /> 配对
              </Button>
              <span className="text-[11px] text-muted">配对成功后配对码输入框会立即清空。</span>
            </div>
            <div className="h-px bg-line" />
            <div>
              <label className="label">连接地址（host:connect_port）</label>
              <input
                className="input mono"
                placeholder="192.168.1.20:39211"
                value={connectAddress}
                onChange={(e) => setConnectAddress(e.target.value)}
                onBlur={(e) => saveConnectAddress(e.target.value)}
              />
            </div>
            <div className="flex flex-wrap items-center gap-2">
              <Button variant="primary" loading={busy === 'connect'} onClick={() => run('connect', () => api.connect(connectAddress.trim()))} disabled={busy !== null || !connectAddress.trim()}>
                <PlugZap size={13} /> 连接
              </Button>
              <Button
                loading={busy === 'disconnect'}
                disabled={busy !== null || !selectedWireless}
                onClick={() => setConfirm({ kind: 'disconnect' })}
              >
                <WifiOff size={13} /> 断开当前无线设备
              </Button>
              {active && !selectedWireless && <span className="text-[11px] text-muted">当前设备不是无线连接，请选择一台无线设备后再断开。</span>}
              {selectedWireless && <span className="mono text-[11px] text-muted">{selectedWireless.serial}</span>}
            </div>
          </div>
        </Card>

        <Card title="设备信息与电源" description={active ? `当前目标：${active.model || active.serial}（${active.serial}）` : '未选择可用的在线设备'}>
          {!active ? (
            <EmptyState title="需要在线设备" description="选择一台已授权在线设备后可读取属性、电量、存储与 Root 状态。" />
          ) : (
            <div className="space-y-3">
              <div className="flex flex-wrap gap-2">
                <Button loading={busy === 'info'} disabled={busy !== null} onClick={() => run('info', () => api.deviceInfo(active.serial), (res) => setInfo(res))}>
                  读取设备信息
                </Button>
                <Button loading={busy === 'root'} disabled={busy !== null} onClick={() => run('root', () => api.rootStatus(active.serial, false), (res) => setRoot(res))}>
                  <ShieldCheck size={13} /> Root 检测（不尝试 su）
                </Button>
                <Button disabled={busy !== null} onClick={() => setConfirm({ kind: 'root-su' })}>
                  尝试 su -c id
                </Button>
              </div>
              {info && (
                <div className="rounded-md border border-line bg-app/50 p-3">
                  <KeyValue label="型号">{info.model}</KeyValue>
                  <KeyValue label="厂商">{info.manufacturer}</KeyValue>
                  <KeyValue label="Android">{info.androidVersion} (SDK {info.sdk})</KeyValue>
                  <KeyValue label="ABI">{info.abis}</KeyValue>
                  <KeyValue label="电量">{info.batteryLevel} {info.batteryStatus ? `(status ${info.batteryStatus})` : ''}</KeyValue>
                  <KeyValue label="内存">{info.memoryTotal}</KeyValue>
                  <KeyValue label="存储" mono>{info.storage}</KeyValue>
                </div>
              )}
              {root && (
                <div className="rounded-md border border-line bg-app/50 p-3 text-[12px]">
                  <div className="font-medium">Root 状态</div>
                  <div className="mt-1">{root.summary}</div>
                  <pre className="mono mt-1 text-[11px] text-muted">{JSON.stringify({ shellRoot: root.shellRoot, suAvailable: root.suAvailable }, null, 2)}</pre>
                </div>
              )}
              <div className="h-px bg-line" />
              <div className="flex flex-wrap items-end gap-2">
                <div>
                  <label className="label">重启模式</label>
                  <select className="input w-40" value={rebootMode} onChange={(e) => setRebootMode(e.target.value)}>
                    <option value="system">正常重启 (system)</option>
                    <option value="recovery">Recovery</option>
                    <option value="bootloader">Bootloader</option>
                  </select>
                </div>
                <Button variant="danger" disabled={busy !== null} onClick={() => setConfirm({ kind: 'reboot' })}>
                  <Power size={13} /> 重启设备…
                </Button>
              </div>
            </div>
          )}
        </Card>
      </div>

      <div className="mt-4 grid gap-4 xl:grid-cols-2">
        <Card
          title="指标监控"
          description="每 2 秒读取一次电量、内存与 load average；最多保留最近 60 个采样点。设备离线或命令失败会显示错误。"
          actions={
            active ? (
              sampling ? (
                <Button size="sm" onClick={stopMetrics}>停止采样</Button>
              ) : (
                <Button size="sm" variant="primary" onClick={startMetrics}><Activity size={12} /> 开始采样</Button>
              )
            ) : null
          }
        >
          {!active ? (
            <EmptyState title="等待在线设备" />
          ) : metrics.length === 0 ? (
            <div className="text-[12px] text-muted">尚未采样。点击“开始采样”后这里会显示真实时间序列。</div>
          ) : (
            <div>
              <div className="mb-2 flex flex-wrap gap-3 text-[12px]">
                <span>最新电量：{metrics[metrics.length - 1].batteryLevel ?? '—'}%</span>
                <span>
                  可用内存：
                  {metrics[metrics.length - 1].memAvailableKb != null
                    ? `${Math.round(metrics[metrics.length - 1].memAvailableKb / 1024)} MB`
                    : '—'}
                </span>
                <span>Load：{(metrics[metrics.length - 1].loadAverage || []).join(' / ') || '—'}</span>
              </div>
              <Sparkline values={metrics.map((m) => m.batteryLevel).filter((v) => typeof v === 'number')} />
              <div className="mt-1 text-[11px] text-muted">电量曲线（{metrics.length} 个采样点，最近在右）</div>
            </div>
          )}
        </Card>

        <Card title="操作说明与边界" description="安全策略由 Rust 后端强制执行，前端仅提供入口。">
          <ul className="list-disc space-y-1.5 pl-5 text-[12px] leading-relaxed text-muted">
            <li>单台在线设备会自动选中；多台设备必须显式选择，后端会再次校验。</li>
            <li>重启、断开无线连接、尝试 su 都需要本页确认对话框；重启前会明确显示目标设备。</li>
            <li>无线配对码只在内存中保留本次尝试，不写入 task 日志、SQLite 或设置。</li>
            <li>断开操作必须指定无线地址，避免误断开所有设备。</li>
            <li>停止 ADB server 会影响运行中的设备任务，请先确认没有关键任务。</li>
          </ul>
        </Card>
      </div>

      {/* Confirm dialogs */}
      <ConfirmDialog
        open={confirm?.kind === 'reboot'}
        title="确认重启设备"
        message={
          <div>
            将向 <b>{active?.model || active?.serial}</b>（<span className="mono">{active?.serial}</span>）发送重启指令，模式：
            <b>{rebootMode}</b>。重启会导致设备短暂离线，正在进行的操作可能中断。
          </div>
        }
        requireCheck="我确认目标设备正确，并了解重启会断开当前会话"
        confirmLabel={`重启 ${rebootMode}`}
        danger
        busy={busy === 'reboot'}
        onCancel={() => setConfirm(null)}
        onConfirm={async () => {
          if (!active) return
          await run('reboot', () => api.reboot(active.serial, rebootMode, true))
          setConfirm(null)
        }}
      />
      <ConfirmDialog
        open={confirm?.kind === 'server-stop'}
        title="停止 ADB server"
        message="停止 ADB server 会断开所有 ADB 会话，并且影响当前正在运行的设备任务（如 Push/Pull、反编译后的操作）。"
        requireCheck="我确认当前没有依赖 ADB 的关键任务"
        confirmLabel="停止 ADB server"
        danger
        busy={busy === 'server-stop'}
        onCancel={() => setConfirm(null)}
        onConfirm={async () => {
          await run('server-stop', () => api.serverAction('stop'))
          setConfirm(null)
        }}
      />
      <ConfirmDialog
        open={confirm?.kind === 'disconnect'}
        title="断开无线设备"
        message={<div>将断开无线设备 <span className="mono">{selectedWireless?.serial}</span>。USB 设备不受影响。</div>}
        confirmLabel="断开连接"
        busy={busy === 'disconnect'}
        onCancel={() => setConfirm(null)}
        onConfirm={async () => {
          if (!selectedWireless) return
          await run('disconnect', () => api.disconnect(selectedWireless.serial))
          setConfirm(null)
        }}
      />
      <ConfirmDialog
        open={confirm?.kind === 'root-su'}
        title="尝试 su -c id"
        message={<div>将在设备 <span className="mono">{active?.serial}</span> 上执行 <span className="mono">su -c 'id'</span>，设备可能弹出 Root 授权窗口。这不会修改系统，但需要你明确允许。</div>}
        confirmLabel="尝试 su"
        busy={busy === 'root-su'}
        onCancel={() => setConfirm(null)}
        onConfirm={async () => {
          if (!active) return
          await run('root-su', () => api.rootStatus(active.serial, true), (res) => setRoot(res))
          setConfirm(null)
        }}
      />
    </div>
  )
}

function Sparkline({ values }: { values: number[] }) {
  if (values.length === 0) return <div className="text-[12px] text-muted">暂无可绘制数据</div>
  const w = 520
  const h = 80
  const min = Math.min(...values, 0)
  const max = Math.max(...values, 100)
  const span = Math.max(1, max - min)
  const points = values
    .map((v, i) => {
      const x = values.length === 1 ? w / 2 : (i / (values.length - 1)) * w
      const y = h - ((v - min) / span) * h
      return `${x},${y}`
    })
    .join(' ')
  return (
    <svg viewBox={`0 0 ${w} ${h}`} className="h-20 w-full rounded border border-line bg-app">
      <polyline fill="none" stroke="rgb(var(--primary))" strokeWidth="2" points={points} />
    </svg>
  )
}
