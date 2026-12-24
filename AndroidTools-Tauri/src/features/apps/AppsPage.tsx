import React, { useEffect, useMemo, useRef, useState } from 'react'
import { Download, FileUp, Package, Play, RefreshCw, Search, Square, Trash2, Eye, Power, FolderOutput, Layers } from 'lucide-react'
import { useAppStore } from '../../stores/appStore'
import { api, errorText } from '../../lib/api'
import { pickDirectory, pickFile, pickFiles } from '../../lib/dialogs'
import type { FileOpResult, PackageInfo } from '../../types'
import { formatBytes } from '../../lib/format'
import { Button, Card, ConfirmDialog, EmptyState, ErrorBlock, InfoBanner, KeyValue, PageHeader, Spinner, StatusBadge } from '../../components/ui'

type ConfirmKind = 'uninstall' | 'clear' | 'disable'

export default function AppsPage() {
  const store = useAppStore()
  const connected = store.devices.filter((d) => d.state === 'device')
  const active = connected.find((d) => d.serial === store.selectedDevice) || (connected.length === 1 ? connected[0] : null)
  const [packages, setPackages] = useState<PackageInfo[]>([])
  const [loading, setLoading] = useState(false)
  const [error, setError] = useState<unknown>(null)
  const [notice, setNotice] = useState<string | null>(null)
  const [query, setQuery] = useState('')
  const [includeSystem, setIncludeSystem] = useState(false)
  const [selected, setSelected] = useState<PackageInfo | null>(null)
  const [info, setInfo] = useState<Record<string, any> | null>(null)
  const [busy, setBusy] = useState<string | null>(null)
  const [confirm, setConfirm] = useState<{ kind: ConfirmKind; pkg: string } | null>(null)
  const [extractResults, setExtractResults] = useState<FileOpResult[] | null>(null)
  const [installLog, setInstallLog] = useState<string | null>(null)
  const [installApk, setInstallApk] = useState('')
  const [splitApks, setSplitApks] = useState<string[]>([])

  const loadPackages = async () => {
    if (!active) return
    setLoading(true)
    setError(null)
    try {
      const list = await api.appsList(active.serial, includeSystem)
      setPackages(list)
      setSelected((prev) => (prev ? list.find((p) => p.packageName === prev.packageName) || null : null))
    } catch (e) {
      setError(e)
      setPackages([])
    } finally {
      setLoading(false)
    }
  }

  useEffect(() => {
    setPackages([])
    setSelected(null)
    setInfo(null)
    setError(null)
    if (active) loadPackages()
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [active?.serial, includeSystem])

  const filtered = useMemo(() => {
    const q = query.trim().toLowerCase()
    const list = q ? packages.filter((p) => p.packageName.toLowerCase().includes(q) || (p.versionName || '').toLowerCase().includes(q)) : packages
    return [...list].sort((a, b) => a.packageName.localeCompare(b.packageName))
  }, [packages, query])

  const action = async (label: string, fn: () => Promise<any>, onOk?: (res: any) => void) => {
    setBusy(label)
    setError(null)
    setNotice(null)
    try {
      const res = await fn()
      onOk?.(res)
      if (typeof res === 'string') setNotice(res)
      await store.refreshTasks()
      return res
    } catch (e) {
      setError(e)
      return null
    } finally {
      setBusy(null)
    }
  }

  const chooseAndInstall = async () => {
    const path = await pickFile('选择要安装的 APK', [{ name: 'Android APK', extensions: ['apk'] }])
    if (!path) return
    setInstallApk(path)
    await action('install', () => api.appsInstall(active?.serial ?? null, path), (res) => {
      setInstallLog(String(res))
      loadPackages()
    })
  }
  const chooseSplit = async () => {
    const paths = await pickFiles('选择同属一套的 Split APK（base + config）', [{ name: 'Android APK', extensions: ['apk'] }])
    if (!paths.length) return
    setSplitApks(paths)
  }
  const installSplit = async () => {
    if (!splitApks.length) return
    await action('install-split', () => api.appsInstallMultiple(active?.serial ?? null, splitApks), (res) => {
      setInstallLog(String(res))
      loadPackages()
    })
  }

  const loadInfo = async () => {
    if (!selected) return
    const res = await action('info', () => api.appsPackageInfo(active?.serial ?? null, selected.packageName), (r) => setInfo(r))
    if (res === null) setInfo(null)
  }

  const extract = async () => {
    if (!selected) return
    const dir = await pickDirectory('选择 APK 提取保存目录')
    if (!dir) return
    await action('extract', () => api.appsExtract(active?.serial ?? null, selected.packageName, dir), (res) => {
      setExtractResults(res)
    })
  }

  return (
    <div>
      <PageHeader
        title="Apps"
        description="管理设备上的应用：列表/筛选、安装 APK 与 Split、卸载、提取 APK、启动/停止、清除数据、查看权限与启停。破坏性操作均需明确确认。"
        actions={
          <>
            <Button onClick={loadPackages} loading={loading} disabled={!active}>
              <RefreshCw size={13} /> 刷新列表
            </Button>
            <Button variant="primary" disabled={!active || busy !== null} loading={busy === 'install'} onClick={chooseAndInstall}>
              <FileUp size={13} /> 安装 APK
            </Button>
            <Button disabled={!active || busy !== null} onClick={chooseSplit}>
              <Layers size={13} /> 选择 Split APK {splitApks.length > 0 ? `(${splitApks.length})` : ''}
            </Button>
            {splitApks.length > 0 && (
              <Button variant="primary" loading={busy === 'install-split'} disabled={busy !== null} onClick={installSplit}>
                安装 Split 套件
              </Button>
            )}
          </>
        }
      />
      {!active && (
        <InfoBanner tone="warning">
          需要一台已授权在线设备。请在顶部设备选择器或 <button className="underline" onClick={() => store.setPage('devices')}>Devices</button> 页面连接设备。
        </InfoBanner>
      )}
      {error ? <div className="mt-3"><ErrorBlock error={error} onDismiss={() => setError(null)} /></div> : null}
      {notice && <div className="mt-3"><InfoBanner tone="success">{notice}</InfoBanner></div>}
      {installApk && (
        <div className="mt-3 text-[11px] text-muted">
          最近安装源：<span className="mono">{installApk}</span>
        </div>
      )}
      {installLog && (
        <div className="mt-3">
          <Card title="最近安装输出">
            <pre className="mono max-h-40 overflow-auto whitespace-pre-wrap text-[12px]">{installLog}</pre>
          </Card>
        </div>
      )}

      <div className="mt-4 grid gap-4 xl:grid-cols-[minmax(0,1fr)_360px]">
        <Card
          title={`应用列表（${filtered.length}/${packages.length}）`}
          description={active ? `设备：${active.model || active.serial}（${active.serial}）` : '未选择设备'}
          actions={
            <label className="flex cursor-pointer items-center gap-1.5 text-[12px] text-muted">
              <input type="checkbox" checked={includeSystem} onChange={(e) => setIncludeSystem(e.target.checked)} />
              包含系统应用
            </label>
          }
        >
          <div className="mb-3 flex items-center gap-2 rounded-md border border-line bg-app px-2">
            <Search size={14} className="text-muted" />
            <input className="h-8 flex-1 bg-transparent text-[12px] outline-none" placeholder="按包名 / 版本搜索" value={query} onChange={(e) => setQuery(e.target.value)} />
          </div>
          {loading ? (
            <Spinner label="正在读取 pm list packages…" />
          ) : !active ? (
            <EmptyState title="无可用设备" description="连接设备后即可读取应用列表。" />
          ) : filtered.length === 0 ? (
            <EmptyState title={query ? '没有匹配的应用' : '设备没有可列出的应用'} description={query ? '尝试更换关键词。' : '可切换“包含系统应用”查看系统包。'} />
          ) : (
            <div className="max-h-[520px] overflow-auto rounded-md border border-line">
              <table className="w-full text-left text-[12px]">
                <thead className="sticky top-0 bg-panel text-muted">
                  <tr className="border-b border-line">
                    <th className="px-3 py-2 font-medium">包名</th>
                    <th className="px-3 py-2 font-medium">版本</th>
                    <th className="px-3 py-2 font-medium">类型</th>
                  </tr>
                </thead>
                <tbody>
                  {filtered.map((p) => (
                    <tr
                      key={p.packageName}
                      onClick={() => {
                        setSelected(p)
                        setInfo(null)
                        setExtractResults(null)
                      }}
                      className={`cursor-pointer border-b border-line/60 hover:bg-ink/5 ${selected?.packageName === p.packageName ? 'bg-primary/8' : ''}`}
                    >
                      <td className="mono px-3 py-1.5">{p.packageName}</td>
                      <td className="px-3 py-1.5 text-muted">{p.versionName || p.versionCode || '—'}</td>
                      <td className="px-3 py-1.5">{p.isSystem ? <StatusBadge status="warning" label="系统" /> : <StatusBadge status="success" label="第三方" />}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          )}
        </Card>

        <Card title="应用操作" description={selected ? selected.packageName : '从左侧列表选择一个应用'}>
          {!selected ? (
            <EmptyState icon={<Package size={22} />} title="未选择应用" description="选择应用后可执行启动、停止、详情、提取、启停、清除数据与卸载。" />
          ) : (
            <div className="space-y-2">
              <div className="grid grid-cols-2 gap-1.5">
                <Button size="sm" loading={busy === 'launch'} disabled={busy !== null} onClick={() => action('launch', () => api.appsLaunch(active?.serial ?? null, selected.packageName))}>
                  <Play size={12} /> 启动
                </Button>
                <Button size="sm" loading={busy === 'stop'} disabled={busy !== null} onClick={() => action('stop', () => api.appsForceStop(active?.serial ?? null, selected.packageName))}>
                  <Square size={12} /> 强制停止
                </Button>
                <Button size="sm" loading={busy === 'info'} disabled={busy !== null} onClick={loadInfo}>
                  <Eye size={12} /> 权限 / 信息
                </Button>
                <Button size="sm" loading={busy === 'extract'} disabled={busy !== null} onClick={extract}>
                  <FolderOutput size={12} /> 提取 APK
                </Button>
                <Button size="sm" loading={busy === 'enable'} disabled={busy !== null} onClick={() => action('enable', () => api.appsSetEnabled(active?.serial ?? null, selected.packageName, true, true))}>
                  <Power size={12} /> 启用
                </Button>
                <Button size="sm" disabled={busy !== null} onClick={() => setConfirm({ kind: 'disable', pkg: selected.packageName })}>
                  <Power size={12} /> 停用
                </Button>
                <Button size="sm" variant="warning" disabled={busy !== null} onClick={() => setConfirm({ kind: 'clear', pkg: selected.packageName })}>
                  <Trash2 size={12} /> 清除数据
                </Button>
                <Button size="sm" variant="danger" disabled={busy !== null} onClick={() => setConfirm({ kind: 'uninstall', pkg: selected.packageName })}>
                  <Trash2 size={12} /> 卸载
                </Button>
              </div>
              {selected.isSystem && (
                <InfoBanner tone="warning">这是系统应用。卸载/停用/清除数据可能被系统策略拒绝，并可能影响设备功能；即使前端允许，后端也会再次校验。</InfoBanner>
              )}
              {info && (
                <div className="rounded-md border border-line bg-app/50 p-2.5">
                  <div className="mb-1 text-[12px] font-medium">包信息与权限</div>
                  <KeyValue label="版本">{info.versionName} ({info.versionCode})</KeyValue>
                  <KeyValue label="min / target SDK">{info.minSdk} / {info.targetSdk}</KeyValue>
                  <KeyValue label="codePath" mono>{info.codePath}</KeyValue>
                  <KeyValue label="首次安装">{info.firstInstallTime}</KeyValue>
                  <KeyValue label="最近更新">{info.lastUpdateTime}</KeyValue>
                  <div className="mt-2 text-[11px] text-muted">请求权限（{(info.requestedPermissions || []).length}）</div>
                  <div className="mt-1 max-h-32 overflow-auto rounded border border-line bg-panel p-1.5">
                    {(info.requestedPermissions || []).length === 0 ? (
                      <span className="text-[11px] text-muted">未解析到权限列表（OEM 输出格式可能不同）。</span>
                    ) : (
                      (info.requestedPermissions || []).map((p: string) => (
                        <div key={p} className="mono text-[11px]">{p}</div>
                      ))
                    )}
                  </div>
                </div>
              )}
              {extractResults && (
                <div className="rounded-md border border-line bg-app/50 p-2.5">
                  <div className="mb-1 text-[12px] font-medium">提取结果</div>
                  {extractResults.map((r, i) => (
                    <div key={i} className="border-b border-line/50 py-1 text-[11px] last:border-0">
                      <div className="flex items-center gap-1.5">
                        {r.ok ? <StatusBadge status="success" label="成功" /> : <StatusBadge status="failed" label="失败" />}
                        <span className="mono truncate">{r.path}</span>
                      </div>
                      <div className="mono mt-0.5 break-all text-muted">{r.outputPath || r.message}</div>
                    </div>
                  ))}
                </div>
              )}
            </div>
          )}
        </Card>
      </div>

      <ConfirmDialog
        open={confirm?.kind === 'uninstall'}
        title="确认卸载应用"
        message={<div>将从当前设备卸载 <span className="mono">{confirm?.pkg}</span>，同时删除该应用数据，不可恢复。</div>}
        requireCheck={`我确认卸载 ${confirm?.pkg} 并删除其数据`}
        confirmLabel="卸载"
        danger
        busy={busy === 'uninstall'}
        onCancel={() => setConfirm(null)}
        onConfirm={async () => {
          if (!confirm) return
          const ok = await action('uninstall', () => api.appsUninstall(active?.serial ?? null, confirm.pkg, true))
          setConfirm(null)
          if (ok !== null) loadPackages()
        }}
      />
      <ConfirmDialog
        open={confirm?.kind === 'clear'}
        title="确认清除应用数据"
        message={<div>将清除 <span className="mono">{confirm?.pkg}</span> 的全部应用数据（账号、缓存、本地文件），不可恢复。此操作不可撤销。</div>}
        requireCheck={`我确认清除 ${confirm?.pkg} 的数据且无法恢复`}
        confirmLabel="清除数据"
        danger
        busy={busy === 'clear'}
        onCancel={() => setConfirm(null)}
        onConfirm={async () => {
          if (!confirm) return
          await action('clear', () => api.appsClearData(active?.serial ?? null, confirm.pkg, true))
          setConfirm(null)
        }}
      />
      <ConfirmDialog
        open={confirm?.kind === 'disable'}
        title="确认停用应用"
        message={<div>将停用 <span className="mono">{confirm?.pkg}</span>（pm disable-user --user 0）。系统组件或其他应用可能依赖它。</div>}
        requireCheck={`我确认停用 ${confirm?.pkg} 可能影响设备功能`}
        confirmLabel="停用"
        danger
        busy={busy === 'disable'}
        onCancel={() => setConfirm(null)}
        onConfirm={async () => {
          if (!confirm) return
          await action('disable', () => api.appsSetEnabled(active?.serial ?? null, confirm.pkg, false, true))
          setConfirm(null)
        }}
      />
    </div>
  )
}
