import React, { useEffect, useRef, useState } from 'react'
import { Camera, Circle, Download, Film, Image as ImageIcon, MonitorPlay, Pencil, Play, ScanText, Square, StopCircle } from 'lucide-react'
import { useAppStore } from '../../stores/appStore'
import { api } from '../../lib/api'
import { pickDirectory, pickFile, pickSavePath } from '../../lib/dialogs'
import { basename, copyToClipboard, formatBytes, formatTime } from '../../lib/format'
import type { FileOpResult, PreviewResult } from '../../types'
import { Button, Card, EmptyState, ErrorBlock, InfoBanner, Modal, PageHeader, Spinner, StatusBadge } from '../../components/ui'

export default function MediaPage() {
  const store = useAppStore()
  const connected = store.devices.filter((d) => d.state === 'device')
  const active = connected.find((d) => d.serial === store.selectedDevice) || (connected.length === 1 ? connected[0] : null)
  const serial = active?.serial ?? null

  const [destDir, setDestDir] = useState('')
  const [remoteDir, setRemoteDir] = useState('/sdcard/Pictures/Screenshots')
  const [latestCount, setLatestCount] = useState(5)
  const [duration, setDuration] = useState(10)
  const [bitrateMbps, setBitrateMbps] = useState(4)
  const [scrcpyMaxSize, setScrcpyMaxSize] = useState(0)
  const [scrcpyBitrate, setScrcpyBitrate] = useState(8)
  const [scrcpyFps, setScrcpyFps] = useState(60)
  const [busy, setBusy] = useState<string | null>(null)
  const [error, setError] = useState<unknown>(null)
  const [notice, setNotice] = useState<string | null>(null)
  const [shot, setShot] = useState<{ path: string; preview: PreviewResult | null } | null>(null)
  const [latestResults, setLatestResults] = useState<FileOpResult[] | null>(null)
  const [recordResult, setRecordResult] = useState<FileOpResult | null>(null)
  const [scrcpyRunning, setScrcpyRunning] = useState(false)
  const [ocrText, setOcrText] = useState<string | null>(null)
  const [history, setHistory] = useState<any[]>([])
  const [annotateOpen, setAnnotateOpen] = useState(false)
  const [annotateImage, setAnnotateImage] = useState<{ path: string; dataUrl: string; width: number; height: number } | null>(null)
  const [annotateRects, setAnnotateRects] = useState<Array<{ x: number; y: number; w: number; h: number }>>([])
  const [annotateSaving, setAnnotateSaving] = useState(false)
  const canvasRef = useRef<HTMLCanvasElement>(null)
  const dragRef = useRef<{ x: number; y: number } | null>(null)

  useEffect(() => {
    const saved = store.settings['media.destDir']
    if (typeof saved === 'string' && saved) setDestDir(saved)
    refreshHistory()
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [])

  const refreshHistory = async () => {
    try {
      setHistory(await api.mediaHistory(50))
    } catch {
      // ignore history read failure; main actions report errors
    }
  }

  const setDest = async (value: string) => {
    setDestDir(value)
    store.updateSettings({ 'media.destDir': value }).catch(() => undefined)
  }

  const run = async (label: string, fn: () => Promise<any>, onOk?: (res: any) => void) => {
    setBusy(label)
    setError(null)
    setNotice(null)
    try {
      const res = await fn()
      onOk?.(res)
      await refreshHistory()
      await store.refreshTasks()
      return res
    } catch (e) {
      setError(e)
      return null
    } finally {
      setBusy(null)
    }
  }

  const loadPreview = async (path: string): Promise<PreviewResult | null> => {
    try {
      return await api.filesPreview(path)
    } catch {
      return null
    }
  }

  const capture = async () => {
    if (!serial) return
    await run('shot', () => api.mediaScreenshot(serial, destDir), async (res: FileOpResult) => {
      setNotice(res.message)
      if (res.outputPath) {
        const preview = await loadPreview(res.outputPath)
        setShot({ path: res.outputPath, preview })
      }
    })
  }

  const pullLatest = async () => {
    if (!serial) return
    if (latestCount < 1 || latestCount > 50) {
      setError({ code: 'INVALID_INPUT', message: '数量必须在 1..50。' })
      return
    }
    await run('latest', () => api.mediaLatestScreenshots(serial, remoteDir, latestCount, destDir), (res: FileOpResult[]) => {
      setLatestResults(res)
      setNotice(res.length === 0 ? '远端目录没有匹配的图片文件。' : `处理 ${res.length} 个图片文件`)
    })
  }

  const record = async () => {
    if (!serial) return
    if (duration < 1 || duration > 180) {
      setError({ code: 'INVALID_INPUT', message: '录屏时长必须在 1..180 秒。' })
      return
    }
    await run('record', () => api.mediaRecord(serial, destDir, duration, bitrateMbps * 1_000_000), (res: FileOpResult) => {
      setRecordResult(res)
      setNotice(res.message)
    })
  }

  const startScrcpy = async () => {
    if (!serial) return
    const args: string[] = []
    if (scrcpyMaxSize > 0) args.push(`--max-size=${Math.round(scrcpyMaxSize)}`)
    if (scrcpyBitrate > 0) args.push(`--video-bit-rate=${Math.round(scrcpyBitrate)}M`)
    if (scrcpyFps > 0) args.push(`--max-fps=${Math.round(scrcpyFps)}`)
    await run('scrcpy-start', () => api.mediaScrcpyStart(serial, args), (msg: string) => {
      setScrcpyRunning(true)
      setNotice(msg)
    })
  }
  const stopScrcpy = async () => {
    await run('scrcpy-stop', () => api.mediaScrcpyStop(), (msg: string) => {
      setScrcpyRunning(false)
      setNotice(msg)
    })
  }

  const runOcr = async () => {
    const path = await pickFile('选择要 OCR 的图片', [{ name: '图片', extensions: ['png', 'jpg', 'jpeg', 'webp', 'bmp', 'gif'] }])
    if (!path) return
    await run('ocr', () => api.mediaOcr(path), (text: string) => setOcrText(text))
  }

  const openAnnotate = async () => {
    const path = await pickFile('选择要标注的图片', [{ name: '图片', extensions: ['png', 'jpg', 'jpeg', 'webp'] }])
    if (!path) return
    const preview = await loadPreview(path)
    if (!preview || preview.kind !== 'image' || !preview.mime) {
      setError({ code: 'ANNOTATE_FAILED', message: '无法读取图片用于标注。' })
      return
    }
    const dataUrl = `data:${preview.mime};base64,${preview.content}`
    const img = new Image()
    img.onload = () => {
      setAnnotateImage({ path, dataUrl, width: img.naturalWidth, height: img.naturalHeight })
      setAnnotateRects([])
      setAnnotateOpen(true)
    }
    img.onerror = () => setError({ code: 'ANNOTATE_FAILED', message: '图片解码失败，无法标注。' })
    img.src = dataUrl
  }

  useEffect(() => {
    if (!annotateOpen || !annotateImage || !canvasRef.current) return
    const canvas = canvasRef.current
    const ctx = canvas.getContext('2d')
    if (!ctx) return
    const img = new Image()
    img.onload = () => {
      ctx.clearRect(0, 0, canvas.width, canvas.height)
      ctx.drawImage(img, 0, 0, canvas.width, canvas.height)
      ctx.strokeStyle = '#e5484d'
      ctx.lineWidth = Math.max(2, canvas.width / 400)
      ctx.fillStyle = 'rgba(229,72,77,0.15)'
      for (const r of annotateRects) {
        ctx.fillRect(r.x, r.y, r.w, r.h)
        ctx.strokeRect(r.x, r.y, r.w, r.h)
      }
    }
    img.src = annotateImage.dataUrl
  }, [annotateOpen, annotateImage, annotateRects])

  const canvasPoint = (e: React.MouseEvent<HTMLCanvasElement>) => {
    const canvas = canvasRef.current!
    const rect = canvas.getBoundingClientRect()
    return {
      x: ((e.clientX - rect.left) / rect.width) * canvas.width,
      y: ((e.clientY - rect.top) / rect.height) * canvas.height,
    }
  }

  const saveAnnotate = async () => {
    if (!canvasRef.current || !annotateImage) return
    const out = await pickSavePath('保存标注后的 PNG', `${annotateImage.path.replace(/\.[^.]+$/, '')}-annotated.png`)
    if (!out) return
    setAnnotateSaving(true)
    try {
      const dataUrl = canvasRef.current.toDataURL('image/png')
      const path = await api.mediaSavePng(dataUrl, out.endsWith('.png') ? out : `${out}.png`)
      setNotice(`标注图片已保存：${path}`)
      setAnnotateOpen(false)
    } catch (e) {
      setError(e)
    } finally {
      setAnnotateSaving(false)
    }
  }

  const previewHistoryItem = async (item: any) => {
    if (item.kind === 'screenrecord') {
      setNotice(`视频文件：${item.path}`)
      return
    }
    const preview = await loadPreview(item.path)
    if (preview?.kind === 'image') {
      setShot({ path: item.path, preview })
      setNotice(`已加载历史图片：${basename(item.path)}`)
    } else {
      setError({ code: 'PREVIEW_FAILED', message: '文件已移走或不是可预览图片。', details: item.path })
    }
  }

  const runningTasks = store.tasks.filter((t) => t.kind === 'media.record' && t.status === 'running')
  const cancelRecord = async () => {
    const latest = runningTasks[0]
    if (!latest) return
    try {
      const msg = await api.tasksCancel(latest.id)
      setNotice(msg)
    } catch (e) {
      setError(e)
    }
  }

  return (
    <div>
      <PageHeader
        title="Media"
        description="实时截图、拉取最新截图、录屏、scrcpy 投屏、本地 OCR 与图片标注。所有结果保存到本地，不上传。"
      />
      {!serial && <div className="mb-3"><InfoBanner tone="warning">需要一台在线选中设备。请在顶部设备选择器选择设备。</InfoBanner></div>}
      {error ? <ErrorBlock error={error} onDismiss={() => setError(null)} /> : null}
      {notice && <div className="mb-3"><InfoBanner tone="success">{notice}</InfoBanner></div>}

      <div className="mb-4 rounded-lg border border-line bg-panel px-3 py-2">
        <label className="label">保存目录（截图 / 录屏 / 拉取）</label>
        <div className="flex gap-1.5">
          <input className="input mono" placeholder="留空则使用 ~/Downloads" value={destDir} onChange={(e) => setDestDir(e.target.value)} onBlur={(e) => setDest(e.target.value)} />
          <Button onClick={async () => { const p = await pickDirectory('选择保存目录'); if (p) setDest(p) }}>浏览…</Button>
        </div>
      </div>

      <div className="grid gap-4 xl:grid-cols-2">
        <Card title="实时截图" description="adb -s <serial> exec-out screencap -p，校验 PNG 签名后保存。">
          <Button variant="primary" loading={busy === 'shot'} disabled={!serial || busy !== null} onClick={capture}>
            <Camera size={13} /> 截取当前屏幕
          </Button>
          {shot && (
            <div className="mt-3 rounded-md border border-line bg-app/40 p-3">
              <div className="mono break-all text-[11px] text-muted">{shot.path}</div>
              {shot.preview?.kind === 'image' ? (
                <img src={`data:${shot.preview.mime || 'image/png'};base64,${shot.preview.content}`} className="mt-2 max-h-72 rounded object-contain" />
              ) : (
                <div className="mt-2 text-[12px] text-muted">预览不可用（文件可能过大）。</div>
              )}
              <div className="mt-2 flex gap-1.5">
                <Button size="sm" onClick={() => copyToClipboard(shot.path)}>复制路径</Button>
              </div>
            </div>
          )}
        </Card>

        <Card title="拉取最新 N 张截图" description="按远端目录修改时间排序，过滤图片扩展名，数量 1..50，逐个 Pull。">
          <div className="grid gap-2 sm:grid-cols-[minmax(0,1fr)_100px]">
            <div>
              <label className="label">远端目录</label>
              <input className="input mono" value={remoteDir} onChange={(e) => setRemoteDir(e.target.value)} />
            </div>
            <div>
              <label className="label">数量 (1..50)</label>
              <input className="input" type="number" min={1} max={50} value={latestCount} onChange={(e) => setLatestCount(Number(e.target.value))} />
            </div>
          </div>
          <Button className="mt-2" variant="primary" loading={busy === 'latest'} disabled={!serial || busy !== null} onClick={pullLatest}>
            <Download size={13} /> 拉取最新截图
          </Button>
          {latestResults && (
            <div className="mt-3 space-y-1">
              {latestResults.length === 0 && <div className="text-[12px] text-muted">没有找到符合条件的图片。</div>}
              {latestResults.map((r, i) => (
                <div key={i} className="flex items-start gap-2 rounded border border-line bg-app/40 px-2 py-1 text-[11.5px]">
                  <StatusBadge status={r.ok ? 'success' : 'failed'} label={r.ok ? '成功' : '失败'} />
                  <div className="min-w-0">
                    <div className="mono truncate">{r.path}</div>
                    <div className="mono break-all text-muted">{r.outputPath || r.message}</div>
                  </div>
                </div>
              ))}
            </div>
          )}
        </Card>

        <Card title="录屏" description="screenrecord 最长 180 秒，结束后 Pull 到保存目录并清理远端临时文件。">
          <div className="grid grid-cols-2 gap-2">
            <div>
              <label className="label">时长（秒，1..180）</label>
              <input className="input" type="number" min={1} max={180} value={duration} onChange={(e) => setDuration(Number(e.target.value))} />
            </div>
            <div>
              <label className="label">码率（Mbps）</label>
              <input className="input" type="number" min={1} max={50} step={0.5} value={bitrateMbps} onChange={(e) => setBitrateMbps(Number(e.target.value))} />
            </div>
          </div>
          <div className="mt-2 flex items-center gap-2">
            <Button variant="primary" loading={busy === 'record'} disabled={!serial || busy !== null} onClick={record}>
              <Circle size={13} className="fill-current" /> 开始录屏（{duration}s）
            </Button>
            {runningTasks.length > 0 && (
              <Button variant="danger" onClick={cancelRecord}><Square size={13} /> 取消当前录屏（任务 {runningTasks[0].id.slice(0, 8)}）</Button>
            )}
          </div>
          {recordResult && (
            <div className="mt-3 rounded-md border border-line bg-app/40 px-3 py-2 text-[12px]">
              <div className="flex items-center gap-2"><StatusBadge status={recordResult.ok ? 'success' : 'failed'} label={recordResult.ok ? '成功' : '失败'} /> <span>{recordResult.message}</span></div>
              <div className="mono mt-1 break-all text-muted">{recordResult.outputPath || recordResult.path}</div>
            </div>
          )}
          <div className="mt-2 text-[11px] text-muted">取消录屏会终止 screenrecord 子进程并尝试清理远端临时 MP4；部分设备不支持 screenrecord 音频。</div>
        </Card>

        <Card title="scrcpy 投屏" description="独立子进程窗口运行；参数仅允许白名单（--max-size / --video-bit-rate / --max-fps）。">
          <div className="grid grid-cols-3 gap-2">
            <div>
              <label className="label">最大尺寸 (0=默认)</label>
              <input className="input" type="number" min={0} value={scrcpyMaxSize} onChange={(e) => setScrcpyMaxSize(Number(e.target.value))} />
            </div>
            <div>
              <label className="label">码率 Mbps</label>
              <input className="input" type="number" min={1} max={50} value={scrcpyBitrate} onChange={(e) => setScrcpyBitrate(Number(e.target.value))} />
            </div>
            <div>
              <label className="label">最大 FPS</label>
              <input className="input" type="number" min={1} max={120} value={scrcpyFps} onChange={(e) => setScrcpyFps(Number(e.target.value))} />
            </div>
          </div>
          <div className="mt-2 flex gap-2">
            <Button variant="primary" loading={busy === 'scrcpy-start'} disabled={!serial || busy !== null || scrcpyRunning} onClick={startScrcpy}>
              <MonitorPlay size={13} /> 启动投屏
            </Button>
            <Button loading={busy === 'scrcpy-stop'} disabled={busy !== null} onClick={stopScrcpy}>
              <StopCircle size={13} /> 停止投屏
            </Button>
          </div>
          <div className="mt-2 text-[11px] text-muted">如未安装 scrcpy，请在 Settings 查看安装提示；投屏窗口由 scrcpy 自身创建。</div>
        </Card>

        <Card title="本地 OCR" description="调用本机 Tesseract（chi_sim+eng），图片不会上传。">
          <Button variant="primary" loading={busy === 'ocr'} disabled={busy !== null} onClick={runOcr}>
            <ScanText size={13} /> 选择图片并识别
          </Button>
          {ocrText !== null && (
            <div className="mt-3">
              <pre className="mono max-h-48 overflow-auto whitespace-pre-wrap break-words rounded-md border border-line bg-app p-2.5 text-[12px]">{ocrText || '（未识别到文字）'}</pre>
              <Button size="sm" className="mt-1.5" onClick={() => copyToClipboard(ocrText)}>复制文本</Button>
            </div>
          )}
        </Card>

        <Card title="图片标注" description="在本地图片上拖拽添加矩形标注，导出为新 PNG 文件。">
          <Button variant="primary" disabled={busy !== null} onClick={openAnnotate}>
            <Pencil size={13} /> 选择图片并标注
          </Button>
          <div className="mt-2 text-[11px] text-muted">选区以红色矩形叠加，保存时导出到新文件，不覆盖原图。</div>
        </Card>
      </div>

      <div className="mt-4">
        <Card title="媒体历史" description="来自 SQLite media_history；文件被移走后预览会明确报错。">
          {history.length === 0 ? (
            <EmptyState title="暂无媒体记录" description="截图、录屏与拉取截图后会自动记录。" />
          ) : (
            <div className="max-h-64 overflow-auto rounded-md border border-line">
              <table className="w-full text-left text-[12px]">
                <thead className="sticky top-0 bg-panel text-muted">
                  <tr className="border-b border-line">
                    <th className="px-2 py-1.5 font-medium">时间</th>
                    <th className="px-2 py-1.5 font-medium">类型</th>
                    <th className="px-2 py-1.5 font-medium">设备</th>
                    <th className="px-2 py-1.5 font-medium">文件</th>
                    <th className="px-2 py-1.5 text-right font-medium">操作</th>
                  </tr>
                </thead>
                <tbody>
                  {history.map((h) => (
                    <tr key={h.id} className="border-b border-line/50">
                      <td className="px-2 py-1.5 text-muted">{formatTime(h.createdAt)}</td>
                      <td className="px-2 py-1.5">{h.kind}</td>
                      <td className="mono px-2 py-1.5 text-muted">{h.deviceSerial || '—'}</td>
                      <td className="mono max-w-[420px] truncate px-2 py-1.5" title={h.path}>{h.path}</td>
                      <td className="px-2 py-1.5 text-right">
                        <Button size="sm" variant="ghost" onClick={() => previewHistoryItem(h)}><ImageIcon size={12} /> 预览</Button>
                        <Button size="sm" variant="ghost" onClick={() => copyToClipboard(h.path)}>复制</Button>
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          )}
        </Card>
      </div>

      <Modal
        open={annotateOpen}
        title={`图片标注 · ${annotateImage ? basename(annotateImage.path) : ''}`}
        onClose={() => setAnnotateOpen(false)}
        width={880}
        footer={
          <>
            <Button onClick={() => setAnnotateRects([])} disabled={annotateSaving}>清空标注</Button>
            <Button onClick={() => setAnnotateOpen(false)} disabled={annotateSaving}>取消</Button>
            <Button variant="primary" loading={annotateSaving} onClick={saveAnnotate}>导出 PNG…</Button>
          </>
        }
      >
        {annotateImage && (
          <div>
            <canvas
              ref={canvasRef}
              width={annotateImage.width}
              height={annotateImage.height}
              className="mx-auto block max-h-[58vh] max-w-full cursor-crosshair rounded border border-line"
              onMouseDown={(e) => {
                dragRef.current = canvasPoint(e)
                setAnnotateRects((prev) => [...prev, { x: dragRef.current!.x, y: dragRef.current!.y, w: 0, h: 0 }])
              }}
              onMouseMove={(e) => {
                if (!dragRef.current) return
                const p = canvasPoint(e)
                const start = dragRef.current
                setAnnotateRects((prev) => {
                  const next = [...prev]
                  next[next.length - 1] = { x: Math.min(start.x, p.x), y: Math.min(start.y, p.y), w: Math.abs(p.x - start.x), h: Math.abs(p.y - start.y) }
                  return next
                })
              }}
              onMouseUp={() => { dragRef.current = null }}
              onMouseLeave={() => { dragRef.current = null }}
            />
            <div className="mt-2 text-center text-[11px] text-muted">
              {annotateImage.width}×{annotateImage.height} · 在图片上拖拽绘制矩形（{annotateRects.length} 个标注）
            </div>
          </div>
        )}
      </Modal>
    </div>
  )
}
