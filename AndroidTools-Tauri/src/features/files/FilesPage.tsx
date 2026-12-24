import React, { useEffect, useMemo, useState } from 'react'
import {
  ArrowLeftRight,
  ArrowUp,
  Download,
  Eye,
  FolderPlus,
  Pencil,
  RefreshCw,
  Star,
  Trash2,
  Upload,
} from 'lucide-react'
import { useAppStore } from '../../stores/appStore'
import { api } from '../../lib/api'
import { pickFile } from '../../lib/dialogs'
import { basename, dirname, formatBytes, formatTime } from '../../lib/format'
import type { FileItem, FileOpResult, PreviewResult } from '../../types'
import { Button, Card, ConfirmDialog, EmptyState, ErrorBlock, InfoBanner, Modal, PageHeader, Spinner, StatusBadge } from '../../components/ui'

type Side = 'local' | 'remote'
type DialogState =
  | null
  | { kind: 'mkdir'; side: Side }
  | { kind: 'rename'; side: Side; item: FileItem }
  | { kind: 'delete'; side: Side; items: FileItem[] }
  | { kind: 'preview'; item: FileItem }

export default function FilesPage() {
  const store = useAppStore()
  const connected = store.devices.filter((d) => d.state === 'device')
  const active = connected.find((d) => d.serial === store.selectedDevice) || (connected.length === 1 ? connected[0] : null)
  const serial = active?.serial ?? null

  const [localPath, setLocalPath] = useState('')
  const [remotePath, setRemotePath] = useState('/sdcard')
  const [localItems, setLocalItems] = useState<FileItem[]>([])
  const [remoteItems, setRemoteItems] = useState<FileItem[]>([])
  const [localSelected, setLocalSelected] = useState<Set<string>>(new Set())
  const [remoteSelected, setRemoteSelected] = useState<Set<string>>(new Set())
  const [localLoading, setLocalLoading] = useState(false)
  const [remoteLoading, setRemoteLoading] = useState(false)
  const [error, setError] = useState<unknown>(null)
  const [notice, setNotice] = useState<string | null>(null)
  const [busy, setBusy] = useState<string | null>(null)
  const [pullConflict, setPullConflict] = useState('rename')
  const [pushConflict, setPushConflict] = useState('overwrite')
  const [results, setResults] = useState<{ op: 'push' | 'pull'; items: FileOpResult[] } | null>(null)
  const [dialog, setDialog] = useState<DialogState>(null)
  const [nameInput, setNameInput] = useState('')
  const [confirmDelete, setConfirmDelete] = useState(false)
  const [preview, setPreview] = useState<PreviewResult | null>(null)
  const [favorites, setFavorites] = useState<any[]>([])
  const [recent, setRecent] = useState<any[]>([])

  useEffect(() => {
    const s = store.settings
    if (typeof s['files.lastLocalDirectory'] === 'string' && !localPath) setLocalPath(s['files.lastLocalDirectory'])
    if (typeof s['files.remoteDestination'] === 'string' && s['files.remoteDestination'] && remotePath === '/sdcard') {
      setRemotePath(s['files.remoteDestination'])
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [])

  useEffect(() => {
    if (localPath !== '') loadLocal(localPath)
    else api.filesListLocal('').then((items) => {
      setLocalItems(items)
      setLocalPath('')
    }).catch(setError)
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [])

  useEffect(() => {
    if (serial) loadRemote(remotePath)
    else setRemoteItems([])
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [serial, remotePath])

  useEffect(() => {
    api.filesListFavorites().then(setFavorites).catch(() => undefined)
    api.filesRecent(15).then(setRecent).catch(() => undefined)
  }, [])

  const loadLocal = async (path: string) => {
    setLocalLoading(true)
    setError(null)
    try {
      const items = await api.filesListLocal(path)
      setLocalItems(items)
      setLocalPath(path)
      setLocalSelected(new Set())
      store.updateSettings({ 'files.lastLocalDirectory': path }).catch(() => undefined)
    } catch (e) {
      setError(e)
      setLocalItems([])
    } finally {
      setLocalLoading(false)
    }
  }

  const loadRemote = async (path: string) => {
    if (!serial) return
    setRemoteLoading(true)
    setError(null)
    try {
      const items = await api.filesListRemote(serial, path)
      setRemoteItems(items)
      setRemotePath(path)
      setRemoteSelected(new Set())
      store.updateSettings({ 'files.remoteDestination': path }).catch(() => undefined)
    } catch (e) {
      setError(e)
      setRemoteItems([])
    } finally {
      setRemoteLoading(false)
    }
  }

  const toggle = (side: Side, path: string) => {
    const setter = side === 'local' ? setLocalSelected : setRemoteSelected
    setter((prev) => {
      const next = new Set(prev)
      if (next.has(path)) next.delete(path)
      else next.add(path)
      return next
    })
  }
  const toggleAll = (side: Side, items: FileItem[]) => {
    const setter = side === 'local' ? setLocalSelected : setRemoteSelected
    setter((prev) => (prev.size === items.length ? new Set() : new Set(items.map((i) => i.path))))
  }

  const localSelectedItems = useMemo(() => localItems.filter((i) => localSelected.has(i.path)), [localItems, localSelected])
  const remoteSelectedItems = useMemo(() => remoteItems.filter((i) => remoteSelected.has(i.path)), [remoteItems, remoteSelected])

  const run = async (label: string, fn: () => Promise<any>, onOk?: (res: any) => void) => {
    setBusy(label)
    setError(null)
    setNotice(null)
    try {
      const res = await fn()
      onOk?.(res)
      if (typeof res === 'string') setNotice(res)
      return res
    } catch (e) {
      setError(e)
      return null
    } finally {
      setBusy(null)
    }
  }

  const doPush = async (onlyFailed = false) => {
    if (!serial) return
    const items = localSelectedItems.filter((i) => !i.isDirectory)
    const paths = onlyFailed
      ? (results?.items || []).filter((r) => !r.ok).map((r) => r.path)
      : items.map((i) => i.path)
    if (!paths.length) {
      setError({ code: 'INVALID_INPUT', message: '请在左侧选择要推送的本地文件（目录需进入后选择文件）。' })
      return
    }
    const res = await run('push', () => api.filesPush(serial, paths, remotePath, pushConflict), (r: FileOpResult[]) => {
      setResults({ op: 'push', items: r })
      loadRemote(remotePath)
    })
    if (res) await store.refreshTasks()
  }

  const doPull = async (onlyFailed = false) => {
    if (!serial) return
    const paths = onlyFailed
      ? (results?.items || []).filter((r) => !r.ok && r.path.startsWith('/')).map((r) => r.path)
      : remoteSelectedItems.map((i) => i.path)
    if (!paths.length) {
      const failed = (results?.items || []).filter((r) => !r.ok).map((r) => r.path)
      if (!failed.length) {
        setError({ code: 'INVALID_INPUT', message: '请在右侧选择要拉取的远端文件或目录。' })
        return
      }
      const res = await run('pull', () => api.filesPull(serial, failed, localPath || '', pullConflict), (r: FileOpResult[]) => {
        setResults({ op: 'pull', items: r })
        loadLocal(localPath)
      })
      if (res) await store.refreshTasks()
      return
    }
    const res = await run('pull', () => api.filesPull(serial, paths, localPath || '', pullConflict), (r: FileOpResult[]) => {
      setResults({ op: 'pull', items: r })
      loadLocal(localPath)
    })
    if (res) await store.refreshTasks()
  }

  const chooseLocalFile = async () => {
    // Keep selection consistent: pick files then select them if in the current directory.
    const p = await pickFile('选择本地文件')
    if (!p) return
    const parent = dirname(p)
    if (parent !== localPath) await loadLocal(parent)
    setLocalSelected((prev) => new Set(prev).add(p))
  }

  const openDialog = (d: DialogState) => {
    setDialog(d)
    setNameInput('')
    setConfirmDelete(false)
    setPreview(null)
  }

  const submitMkdir = async () => {
    if (!dialog || dialog.kind !== 'mkdir') return
    const parent = dialog.side === 'local' ? localPath : remotePath
    const res = await run('mkdir', () => api.filesMkdir(serial, dialog.side, parent || '', nameInput.trim()))
    if (res !== null) {
      setDialog(null)
      if (dialog.side === 'local') loadLocal(localPath)
      else loadRemote(remotePath)
    }
  }

  const submitRename = async () => {
    if (!dialog || dialog.kind !== 'rename') return
    const res = await run('rename', () => api.filesRename(serial, dialog.side, dialog.item.path, nameInput.trim()))
    if (res !== null) {
      setDialog(null)
      if (dialog.side === 'local') loadLocal(localPath)
      else loadRemote(remotePath)
    }
  }

  const submitDelete = async () => {
    if (!dialog || dialog.kind !== 'delete') return
    const res = await run('delete', () =>
      api.filesDelete(serial, dialog.side, dialog.items.map((i) => i.path), true),
    )
    if (res !== null) {
      setDialog(null)
      setConfirmDelete(false)
      const failed = (res as FileOpResult[]).filter((r) => !r.ok)
      if (failed.length) setError({ code: 'DELETE_PARTIAL', message: '部分删除失败', details: failed.map((f) => `${f.path}: ${f.message}`).join('\n') })
      if (dialog.side === 'local') loadLocal(localPath)
      else loadRemote(remotePath)
    }
  }

  const openPreview = async (item: FileItem) => {
    openDialog({ kind: 'preview', item })
    const res = await run('preview', () => api.filesPreview(item.path), (r) => setPreview(r))
    if (res === null) setDialog(null)
  }

  const addFavorite = async (side: Side) => {
    const path = side === 'local' ? (localPath || '~') : remotePath
    await run('favorite', () => api.filesAddFavorite(serial, path, side, basename(path) || path), () => {
      api.filesListFavorites().then(setFavorites).catch(() => undefined)
    })
  }

  const renderPane = (side: Side) => {
    const items = side === 'local' ? localItems : remoteItems
    const selected = side === 'local' ? localSelected : remoteSelected
    const path = side === 'local' ? localPath : remotePath
    const loading = side === 'local' ? localLoading : remoteLoading
    const nav = side === 'local' ? loadLocal : (p: string) => loadRemote(p)
    const title = side === 'local' ? '本地' : '远端设备'
    return (
      <Card
        title={`${title} · ${path || '（主目录）'}`}
        description={side === 'remote' && !serial ? '未选择在线设备' : undefined}
        actions={
          <>
            <Button size="sm" variant="ghost" onClick={() => nav('')} disabled={side === 'remote' && !serial || side === 'local' && path === ''} title="回到主目录/默认目录">
              主目录
            </Button>
            <Button size="sm" variant="ghost" onClick={() => { const parent = path ? dirname(path) : ''; if (parent && parent !== path) nav(side === 'remote' && !parent.startsWith('/') ? '/' : parent) }} disabled={!path || path === '/'}>
              <ArrowUp size={12} /> 上级
            </Button>
            <Button size="sm" variant="ghost" onClick={() => nav(path)}><RefreshCw size={12} /></Button>
            <Button size="sm" variant="ghost" onClick={() => addFavorite(side)}><Star size={12} /></Button>
            <Button size="sm" variant="ghost" onClick={() => openDialog({ kind: 'mkdir', side })}><FolderPlus size={12} /></Button>
          </>
        }
      >
        <div className="mb-2 flex gap-1.5">
          <input
            className="input mono"
            value={path}
            placeholder={side === 'local' ? '~/ 或 /绝对路径' : '/sdcard'}
            onChange={(e) => {
              if (side === 'local') setLocalPath(e.target.value)
              else setRemotePath(e.target.value)
            }}
            onKeyDown={(e) => e.key === 'Enter' && nav((e.target as HTMLInputElement).value)}
          />
          <Button onClick={() => nav(path)} disabled={side === 'remote' && !serial}>前往</Button>
        </div>
        <div className="mb-2 flex flex-wrap items-center gap-1.5 text-[11px] text-muted">
          <span>已选 {selected.size} 项</span>
          <button className="underline" onClick={() => toggleAll(side, items)}>全选/取消</button>
          {selected.size > 0 && (
            <>
              <Button size="sm" variant="ghost" disabled={busy !== null} onClick={() => openDialog({ kind: 'rename', side, item: items.find((i) => selected.has(i.path))! })}>
                <Pencil size={12} /> 重命名
              </Button>
              <Button size="sm" variant="ghost" disabled={busy !== null} onClick={() => openDialog({ kind: 'delete', side, items: items.filter((i) => selected.has(i.path)) })}>
                <Trash2 size={12} /> 删除
              </Button>
            </>
          )}
        </div>
        {loading ? (
          <Spinner label="读取目录…" />
        ) : items.length === 0 ? (
          <EmptyState title="目录为空" description={side === 'remote' && !serial ? '选择在线设备后浏览远端目录。' : '该目录没有可见条目。若远端权限不足会显示错误而不是假空目录。'} />
        ) : (
          <div className="max-h-[380px] overflow-auto rounded-md border border-line">
            <table className="w-full text-left text-[12px]">
              <thead className="sticky top-0 bg-panel text-muted">
                <tr className="border-b border-line">
                  <th className="w-8 px-2 py-1.5"></th>
                  <th className="px-2 py-1.5 font-medium">名称</th>
                  <th className="px-2 py-1.5 font-medium">大小</th>
                  <th className="px-2 py-1.5 font-medium">修改时间</th>
                </tr>
              </thead>
              <tbody>
                {items.map((item) => (
                  <tr
                    key={item.path}
                    className={`border-b border-line/50 hover:bg-ink/5 ${selected.has(item.path) ? 'bg-primary/8' : ''}`}
                    onDoubleClick={() => item.isDirectory && nav(item.path)}
                  >
                    <td className="px-2 py-1.5">
                      <input type="checkbox" checked={selected.has(item.path)} onChange={() => toggle(side, item.path)} />
                    </td>
                    <td className="max-w-[280px] px-2 py-1.5">
                      <button
                        className="flex w-full items-center gap-1.5 truncate text-left"
                        onClick={() => (item.isDirectory ? nav(item.path) : toggle(side, item.path))}
                      >
                        <span className={item.isDirectory ? 'text-warning' : 'text-muted'}>{item.isDirectory ? '📁' : item.isSymlink ? '🔗' : '📄'}</span>
                        <span className="truncate">{item.name}</span>
                      </button>
                    </td>
                    <td className="px-2 py-1.5 text-muted">{item.isDirectory ? '—' : formatBytes(item.size)}</td>
                    <td className="px-2 py-1.5 text-muted">{formatTime(item.modifiedAt)}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        )}
      </Card>
    )
  }

  return (
    <div>
      <PageHeader
        title="Files"
        description="双栏文件管理器：本地 ↔ 设备。Push/Pull 逐文件结果、冲突策略、失败重试；删除需二次确认，本地优先移至回收站。"
        actions={
          <>
            <Button onClick={chooseLocalFile} disabled={busy !== null}><Eye size={13} /> 选择本地文件</Button>
            <Button variant="primary" onClick={() => doPush()} loading={busy === 'push'} disabled={busy !== null || !serial || localSelected.size === 0}>
              <Upload size={13} /> Push 到右侧目录
            </Button>
            <Button variant="primary" onClick={() => doPull()} loading={busy === 'pull'} disabled={busy !== null || !serial || remoteSelected.size === 0}>
              <Download size={13} /> Pull 到左侧目录
            </Button>
          </>
        }
      />
      {!serial && (
        <div className="mb-3"><InfoBanner tone="warning">远端操作需要在线设备。请在顶部设备选择器选择设备，否则只能浏览本地文件。</InfoBanner></div>
      )}
      {error ? <ErrorBlock error={error} onDismiss={() => setError(null)} /> : null}
      {notice && <div className="mb-3"><InfoBanner tone="success">{notice}</InfoBanner></div>}

      <div className="mb-3 flex flex-wrap items-center gap-3 rounded-lg border border-line bg-panel px-3 py-2 text-[12px]">
        <span className="flex items-center gap-1.5 font-medium"><ArrowLeftRight size={13} /> 传输策略</span>
        <label className="flex items-center gap-1.5 text-muted">
          Push 冲突：
          <select className="input h-7 w-32 py-0" value={pushConflict} onChange={(e) => setPushConflict(e.target.value)}>
            <option value="overwrite">覆盖 Overwrite</option>
            <option value="skip">跳过 Skip</option>
            <option value="rename">重命名 Rename</option>
          </select>
        </label>
        <label className="flex items-center gap-1.5 text-muted">
          Pull 冲突：
          <select className="input h-7 w-32 py-0" value={pullConflict} onChange={(e) => setPullConflict(e.target.value)}>
            <option value="rename">重命名 Rename</option>
            <option value="skip">跳过 Skip</option>
            <option value="overwrite">覆盖 Overwrite</option>
          </select>
        </label>
        <span className="text-muted">不允许默认静默覆盖：请在执行前明确策略。</span>
      </div>

      <div className="grid gap-4 xl:grid-cols-2">
        {renderPane('local')}
        {renderPane('remote')}
      </div>

      {results && (
        <div className="mt-4">
          <Card
            title={`${results.op === 'push' ? 'Push' : 'Pull'} 结果（成功 ${results.items.filter((r) => r.ok).length} / 失败 ${results.items.filter((r) => !r.ok).length}）`}
            description="逐文件真实结果；支持仅重试失败项。"
            actions={
              results.items.some((r) => !r.ok) ? (
                <Button size="sm" variant="warning" disabled={busy !== null} onClick={() => (results.op === 'push' ? doPush(true) : doPull(true))}>
                  仅重试失败项
                </Button>
              ) : null
            }
          >
            <div className="max-h-64 overflow-auto rounded-md border border-line">
              {results.items.map((r, i) => (
                <div key={i} className="flex items-start gap-2 border-b border-line/50 px-2.5 py-1.5 text-[11.5px] last:border-0">
                  <StatusBadge status={r.ok ? 'success' : 'failed'} label={r.ok ? '成功' : '失败'} />
                  <div className="min-w-0 flex-1">
                    <div className="mono break-all">{r.path}</div>
                    {r.outputPath && <div className="mono break-all text-muted">→ {r.outputPath}</div>}
                    <div className="whitespace-pre-wrap break-words text-muted">{r.message}</div>
                  </div>
                </div>
              ))}
            </div>
          </Card>
        </div>
      )}

      <div className="mt-4 grid gap-4 xl:grid-cols-2">
        <Card title="收藏夹" description="来自 SQLite，跨设备仅作导航记录。">
          {favorites.length === 0 ? (
            <div className="text-[12px] text-muted">暂无收藏。打开目录后点击 ☆ 添加。</div>
          ) : (
            <div className="space-y-1">
              {favorites.map((f) => (
                <div key={f.id} className="flex items-center gap-2 rounded border border-line bg-app/40 px-2 py-1 text-[12px]">
                  <span className="rounded bg-ink/5 px-1 text-[10px] text-muted">{f.side}</span>
                  <button
                    className="mono min-w-0 flex-1 truncate text-left hover:text-primary"
                    onClick={() => (f.side === 'local' ? loadLocal(f.path) : loadRemote(f.path))}
                    title={f.path}
                  >
                    {f.label || f.path} <span className="text-muted">({f.path})</span>
                  </button>
                  <button className="text-muted hover:text-danger" onClick={async () => { await api.filesRemoveFavorite(f.id); setFavorites(await api.filesListFavorites()) }}>
                    <Trash2 size={12} />
                  </button>
                </div>
              ))}
            </div>
          )}
        </Card>
        <Card title="最近传输/工程" description="来自 SQLite recent_projects。">
          {recent.length === 0 ? (
            <div className="text-[12px] text-muted">暂无记录。</div>
          ) : (
            <div className="max-h-40 space-y-1 overflow-auto">
              {recent.map((r) => (
                <div key={r.id} className="flex items-center gap-2 text-[11.5px]">
                  <span className="rounded bg-ink/5 px-1 text-[10px] uppercase text-muted">{r.kind}</span>
                  <span className="mono min-w-0 flex-1 truncate" title={r.path}>{r.path}</span>
                  <span className="shrink-0 text-muted">{formatTime(r.updatedAt)}</span>
                </div>
              ))}
            </div>
          )}
        </Card>
      </div>

      {/* mkdir */}
      <Modal
        open={dialog?.kind === 'mkdir'}
        title={`新建文件夹（${dialog?.kind === 'mkdir' && dialog.side === 'local' ? '本地' : '远端'}）`}
        onClose={() => setDialog(null)}
        footer={
          <>
            <Button onClick={() => setDialog(null)}>取消</Button>
            <Button variant="primary" loading={busy === 'mkdir'} disabled={!nameInput.trim() || busy !== null} onClick={submitMkdir}>创建</Button>
          </>
        }
      >
        <label className="label">文件夹名称</label>
        <input className="input" autoFocus value={nameInput} onChange={(e) => setNameInput(e.target.value)} onKeyDown={(e) => e.key === 'Enter' && submitMkdir()} />
        <div className="mt-1 text-[11px] text-muted">父目录：<span className="mono">{dialog?.kind === 'mkdir' ? (dialog.side === 'local' ? localPath : remotePath) : ''}</span></div>
      </Modal>

      {/* rename */}
      <Modal
        open={dialog?.kind === 'rename'}
        title="重命名"
        onClose={() => setDialog(null)}
        footer={
          <>
            <Button onClick={() => setDialog(null)}>取消</Button>
            <Button variant="primary" loading={busy === 'rename'} disabled={!nameInput.trim() || busy !== null} onClick={submitRename}>重命名</Button>
          </>
        }
      >
        <div className="mb-2 text-[12px] text-muted">原名称：<span className="mono">{dialog?.kind === 'rename' ? dialog.item.name : ''}</span></div>
        <label className="label">新名称</label>
        <input className="input" autoFocus value={nameInput} onChange={(e) => setNameInput(e.target.value)} onKeyDown={(e) => e.key === 'Enter' && submitRename()} />
      </Modal>

      {/* delete */}
      <ConfirmDialog
        open={dialog?.kind === 'delete'}
        title="确认删除"
        message={
          <div>
            <div className="mb-2">将删除以下 {dialog?.kind === 'delete' ? dialog.items.length : 0} 个项目（{dialog?.kind === 'delete' && dialog.side === 'remote' ? '远端删除不可恢复' : '本地优先移至回收站'}）：</div>
            <div className="mono max-h-40 overflow-auto rounded border border-line bg-app p-2 text-[11px]">
              {dialog?.kind === 'delete' && dialog.items.map((i) => <div key={i.path} className="break-all">{i.path}</div>)}
            </div>
          </div>
        }
        requireCheck="我已核对删除对象，并确认执行删除"
        confirmLabel="删除"
        danger
        busy={busy === 'delete'}
        onCancel={() => setDialog(null)}
        onConfirm={submitDelete}
      />

      {/* preview */}
      <Modal open={dialog?.kind === 'preview'} title={`预览 ${dialog?.kind === 'preview' ? dialog.item.name : ''}`} onClose={() => setDialog(null)} width={760}>
        {!preview ? (
          <Spinner label="读取文件预览…" />
        ) : preview.kind === 'text' ? (
          <>
            {preview.truncated && <InfoBanner tone="warning">仅预览前 512KB（总大小 {formatBytes(preview.size)}）</InfoBanner>}
            <pre className="mono mt-2 max-h-[55vh] overflow-auto whitespace-pre-wrap break-words rounded border border-line bg-app p-3 text-[12px]">{preview.content}</pre>
          </>
        ) : preview.kind === 'image' ? (
          <img src={`data:${preview.mime || 'image/png'};base64,${preview.content}`} className="mx-auto max-h-[60vh] rounded object-contain" />
        ) : (
          <div className="py-6 text-center text-[12px] text-muted">{preview.content}</div>
        )}
      </Modal>
    </div>
  )
}
