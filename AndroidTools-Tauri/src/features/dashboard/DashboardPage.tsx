import React, { useEffect, useState } from 'react'
import {
  Activity,
  AlertTriangle,
  ArrowRight,
  FileCode2,
  FolderTree,
  Images,
  Package,
  RefreshCw,
  Smartphone,
  Wrench,
  Workflow,
} from 'lucide-react'
import { useAppStore } from '../../stores/appStore'
import { api, errorText } from '../../lib/api'
import { formatBytes, formatTime } from '../../lib/format'
import { Button, Card, EmptyState, ErrorBlock, PageHeader, Spinner, StatusBadge } from '../../components/ui'

export default function DashboardPage() {
  const store = useAppStore()
  const [status, setStatus] = useState<any>(null)
  const [loading, setLoading] = useState(true)
  const [error, setError] = useState<unknown>(null)

  const load = async () => {
    setLoading(true)
    setError(null)
    try {
      const [st] = await Promise.all([
        api.getStatus(),
        store.refreshDevices(),
        store.refreshTools(),
        store.refreshTasks(),
      ])
      setStatus(st)
    } catch (e) {
      setError(e)
    } finally {
      setLoading(false)
    }
  }

  useEffect(() => {
    load()
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [])

  const connected = store.devices.filter((d) => d.state === 'device')
  const installedTools = store.tools.filter((t) => t.installed)
  const missingTools = store.tools.filter((t) => !t.installed)
  const recent = status?.recentProjects || []
  const recentTasks = status?.tasks || []

  const openRecent = (item: any) => {
    if (item.kind === 'apk' || item.kind === 'jadx' || item.kind === 'apktool' || item.kind === 'push' || item.kind === 'pull' || item.kind === 'apk-install') {
      if (item.kind === 'apk') {
        store.setPendingApkPath(item.path)
        store.setPage('apk')
      } else if (['jadx', 'apktool'].includes(item.kind)) {
        store.setApkWorkspacePath(item.path)
        store.setPage('apk')
      } else {
        store.setPage('files')
      }
    } else {
      store.setPage('apk')
    }
  }

  return (
    <div>
      <PageHeader
        title="Dashboard"
        description="真实设备、工具、任务与最近工程概览；未连接设备时不会伪造数据。"
        actions={
          <>
            <Button onClick={load} loading={loading}>
              <RefreshCw size={13} /> 刷新
            </Button>
          </>
        }
      />
      {error ? <ErrorBlock error={error} onRetry={load} onDismiss={() => setError(null)} /> : null}

      {loading && !status ? (
        <Spinner label="正在扫描工具、设备与历史任务…" />
      ) : (
        <div className="space-y-4">
          {connected.length === 0 && (
            <Card className="border-dashed">
              <div className="flex flex-wrap items-center justify-between gap-4">
                <div className="flex items-center gap-3">
                  <div className="flex h-10 w-10 items-center justify-center rounded-full bg-primary/10 text-primary">
                    <Smartphone size={20} />
                  </div>
                  <div>
                    <div className="text-[14px] font-medium">{store.devices.length === 0 ? '尚未发现 Android 设备' : '设备已发现，但没有已授权在线设备'}</div>
                    <div className="mt-0.5 text-[12px] text-muted">
                      {store.devices.length === 0
                        ? '连接 USB 并开启 USB 调试，或在 Devices 页面使用无线调试配对/连接。'
                        : '请在设备上确认 USB 调试授权弹窗，或检查设备状态。'}
                    </div>
                  </div>
                </div>
                <div className="flex gap-2">
                  <Button variant="primary" onClick={() => store.setPage('devices')}>
                    打开 Devices <ArrowRight size={13} />
                  </Button>
                  <Button onClick={() => store.setPage('settings')}>检查 ADB 工具</Button>
                </div>
              </div>
            </Card>
          )}

          <div className="grid grid-cols-2 gap-3 lg:grid-cols-4">
            <StatCard icon={<Smartphone size={16} />} label="在线设备" value={`${connected.length}`} sub={`共发现 ${store.devices.length} 台`} onClick={() => store.setPage('devices')} />
            <StatCard icon={<Wrench size={16} />} label="可用工具" value={`${installedTools.length}/${store.tools.length}`} sub={missingTools.length ? `缺失 ${missingTools.length} 项` : '全部就绪'} onClick={() => store.setPage('settings')} tone={missingTools.length ? 'warning' : 'normal'} />
            <StatCard icon={<Activity size={16} />} label="运行中任务" value={`${store.tasks.filter((t) => ['running', 'queued', 'paused', 'retrying'].includes(t.status)).length}`} sub={`历史任务 ${store.tasks.length} 条`} onClick={() => store.setBottomOpen(true)} />
            <StatCard icon={<FolderTree size={16} />} label="最近工程" value={`${recent.length}`} sub="APK / 解码 / 传输" onClick={() => store.setPage('apk')} />
          </div>

          <div className="grid gap-4 lg:grid-cols-2">
            <Card title="快捷入口" description="路由到对应模块，并预填当前上下文。">
              <div className="grid grid-cols-2 gap-2">
                <QuickAction icon={<Package size={15} />} label="安装 APK / 管理应用" hint="Apps" onClick={() => store.setPage('apps')} />
                <QuickAction icon={<FileCode2 size={15} />} label="APK 逆向分析" hint="jadx / apktool / 签名" onClick={() => store.setPage('apk')} />
                <QuickAction icon={<FolderTree size={15} />} label="双栏文件管理" hint="本地 ↔ 设备 Push/Pull" onClick={() => store.setPage('files')} />
                <QuickAction icon={<Images size={15} />} label="截图 / 录屏 / 投屏" hint="Media" onClick={() => store.setPage('media')} />
                <QuickAction icon={<Workflow size={15} />} label="可视化工作流" hint="编辑器与执行引擎" onClick={() => store.setPage('tasks')} />
                <QuickAction icon={<Smartphone size={15} />} label="设备配对与重启" hint="Devices" onClick={() => store.setPage('devices')} />
              </div>
              {missingTools.length > 0 && (
                <div className="mt-3 flex items-start gap-2 rounded-md border border-warning/30 bg-warning/10 px-3 py-2 text-[12px] text-warning">
                  <AlertTriangle size={14} className="mt-0.5 shrink-0" />
                  <span>
                    缺失工具：{missingTools.map((t) => t.id).join('、')}。可在 Settings 中安装或设置路径；不会自动使用管理员权限。
                  </span>
                </div>
              )}
            </Card>

            <Card title="最近工程" description="来自本地 SQLite 的真实记录。">
              {recent.length === 0 ? (
                <EmptyState title="暂无最近工程" description="导入 APK、执行反编译或传输文件后会自动记录。" />
              ) : (
                <div className="max-h-56 divide-y divide-line overflow-auto">
                  {recent.map((item: any) => (
                    <button key={item.id} className="flex w-full items-center gap-2 py-2 text-left hover:bg-ink/5" onClick={() => openRecent(item)}>
                      <span className="rounded bg-ink/5 px-1.5 py-0.5 text-[10px] uppercase text-muted">{item.kind}</span>
                      <span className="mono min-w-0 flex-1 truncate text-[12px]">{item.path}</span>
                      <span className="shrink-0 text-[11px] text-muted">{formatTime(item.updatedAt)}</span>
                    </button>
                  ))}
                </div>
              )}
            </Card>
          </div>

          <Card title="最近任务" description="点击任务打开底部任务面板查看真实事件日志。">
            {recentTasks.length === 0 ? (
              <EmptyState title="暂无任务历史" description="执行操作后，TaskManager 会记录任务状态、设备与输出事件。" />
            ) : (
              <div className="max-h-64 divide-y divide-line overflow-auto">
                {recentTasks.map((t: any) => (
                  <button
                    key={t.id}
                    className="flex w-full items-center gap-2 py-2 text-left text-[12px] hover:bg-ink/5"
                    onClick={() => {
                      store.selectTask(t.id)
                      store.setBottomOpen(true)
                    }}
                  >
                    <StatusBadge status={t.status} />
                    <span className="min-w-0 flex-1 truncate">{t.title}</span>
                    <span className="mono shrink-0 text-[11px] text-muted">{t.kind}</span>
                    <span className="shrink-0 text-[11px] text-muted">{formatTime(t.startedAt)}</span>
                  </button>
                ))}
              </div>
            )}
          </Card>
        </div>
      )}
    </div>
  )
}

function StatCard({ icon, label, value, sub, onClick, tone }: { icon: React.ReactNode; label: string; value: string; sub: string; onClick?: () => void; tone?: 'normal' | 'warning' }) {
  return (
    <button onClick={onClick} className="rounded-lg border border-line bg-panel p-4 text-left shadow-sm transition-colors hover:border-primary/40">
      <div className="flex items-center gap-2 text-muted">
        {icon}
        <span className="text-[12px]">{label}</span>
      </div>
      <div className={`mt-1.5 text-[22px] font-semibold ${tone === 'warning' ? 'text-warning' : 'text-ink'}`}>{value}</div>
      <div className="mt-0.5 text-[11px] text-muted">{sub}</div>
    </button>
  )
}

function QuickAction({ icon, label, hint, onClick }: { icon: React.ReactNode; label: string; hint: string; onClick: () => void }) {
  return (
    <button onClick={onClick} className="flex items-center gap-2.5 rounded-md border border-line bg-app/60 px-3 py-2.5 text-left transition-colors hover:border-primary/40 hover:bg-primary/5">
      <span className="text-primary">{icon}</span>
      <span className="min-w-0">
        <span className="block truncate text-[12px] font-medium">{label}</span>
        <span className="block truncate text-[11px] text-muted">{hint}</span>
      </span>
    </button>
  )
}
