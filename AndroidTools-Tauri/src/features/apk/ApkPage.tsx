import React, { useEffect, useMemo, useState } from 'react'
import Editor from '@monaco-editor/react'
import {
  AlertTriangle,
  CheckCircle2,
  ChevronDown,
  ChevronRight,
  FileCode2,
  FileText,
  Folder,
  FolderOpen,
  Image as ImageIcon,
  Search,
  ShieldCheck,
  Upload,
} from 'lucide-react'
import { useAppStore } from '../../stores/appStore'
import { api, errorText } from '../../lib/api'
import { pickDirectory, pickFile } from '../../lib/dialogs'
import { basename, copyToClipboard, formatBytes, formatTime } from '../../lib/format'
import type { ApkDiffResult, ApkInspect, FileItem, JadxOutcome, PreviewResult } from '../../types'
import { Button, Card, CodeBlock, EmptyState, ErrorBlock, InfoBanner, KeyValue, PageHeader, Spinner, StatusBadge, Tabs } from '../../components/ui'

function langFor(path: string): string {
  const ext = path.split('.').pop()?.toLowerCase()
  switch (ext) {
    case 'java': return 'java'
    case 'kt': return 'kotlin'
    case 'xml': return 'xml'
    case 'json': return 'json'
    case 'smali': return 'smali'
    case 'js': return 'javascript'
    case 'ts': return 'typescript'
    case 'html': return 'html'
    case 'md': return 'markdown'
    case 'txt': return 'plaintext'
    default: return 'plaintext'
  }
}

export default function ApkPage() {
  const store = useAppStore()
  const [tab, setTab] = useState('analyze')
  const [apkPath, setApkPath] = useState(store.pendingApkPath || '')
  const [inspect, setInspect] = useState<ApkInspect | null>(null)
  const [recent, setRecent] = useState<any[]>([])
  const [busy, setBusy] = useState<string | null>(null)
  const [error, setError] = useState<unknown>(null)
  const [notice, setNotice] = useState<string | null>(null)

  const [jadxOut, setJadxOut] = useState('/tmp/androidtools-jadx')
  const [jadxResult, setJadxResult] = useState<JadxOutcome | null>(null)
  const [decodeOut, setDecodeOut] = useState('/tmp/androidtools-apktool')
  const [decodeResult, setDecodeResult] = useState<string | null>(null)

  const [projectDir, setProjectDir] = useState('')
  const [buildOutput, setBuildOutput] = useState('')
  const [buildResult, setBuildResult] = useState<string | null>(null)
  const [alignInput, setAlignInput] = useState('')
  const [alignOutput, setAlignOutput] = useState('')
  const [alignResult, setAlignResult] = useState<string | null>(null)
  const [signInput, setSignInput] = useState('')
  const [keystore, setKeystore] = useState('')
  const [alias, setAlias] = useState('')
  const [ksPassword, setKsPassword] = useState('')
  const [keyPassword, setKeyPassword] = useState('')
  const [signOutput, setSignOutput] = useState('')
  const [signResult, setSignResult] = useState<any | null>(null)
  const [verifyInput, setVerifyInput] = useState('')
  const [verifyResult, setVerifyResult] = useState<string | null>(null)
  const [installAfterSign, setInstallAfterSign] = useState(false)

  const [diffLeft, setDiffLeft] = useState('')
  const [diffRight, setDiffRight] = useState('')
  const [diffResult, setDiffResult] = useState<ApkDiffResult | null>(null)

  const workspacePath = store.apkWorkspacePath
  const [searchQuery, setSearchQuery] = useState('')
  const [searchRegex, setSearchRegex] = useState(false)
  const [searchResults, setSearchResults] = useState<any[] | null>(null)
  const [selectedFile, setSelectedFile] = useState<string | null>(null)
  const [preview, setPreview] = useState<PreviewResult | null>(null)
  const [previewLoading, setPreviewLoading] = useState(false)

  useEffect(() => {
    if (store.pendingApkPath) {
      setApkPath(store.pendingApkPath)
      store.setPendingApkPath(null)
      runImport(store.pendingApkPath)
    }
    api.apkRecent(12).then((r) => setRecent(r.items || [])).catch(() => undefined)
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [])

  const action = async (label: string, fn: () => Promise<any>, onOk?: (res: any) => void) => {
    setBusy(label)
    setError(null)
    setNotice(null)
    try {
      const res = await fn()
      onOk?.(res)
      if (typeof res === 'string') setNotice(res)
      api.apkRecent(12).then((r) => setRecent(r.items || [])).catch(() => undefined)
      await store.refreshTasks()
      return res
    } catch (e) {
      setError(e)
      return null
    } finally {
      setBusy(null)
    }
  }

  const runImport = async (path?: string) => {
    const target = (path ?? apkPath).trim()
    if (!target) {
      setError({ code: 'INVALID_INPUT', message: '请选择或输入一个 .apk 文件路径。' })
      return
    }
    setApkPath(target)
    await action('import', () => api.apkImport(target), (res: ApkInspect) => {
      setInspect(res)
      if (res.path) {
        if (!jadxOut || jadxOut === '/tmp/androidtools-jadx') {
          const base = res.path.replace(/\.apk$/i, '')
          setJadxOut(`${base}-jadx`)
          setDecodeOut(`${base}-apktool`)
        }
        if (!signInput) setSignInput(res.path)
        if (!alignInput) setAlignInput(res.path)
      }
    })
  }

  const chooseApk = async () => {
    const p = await pickFile('选择 APK 文件', [{ name: 'Android APK', extensions: ['apk'] }])
    if (p) {
      setApkPath(p)
      await runImport(p)
    }
  }

  const runJadx = async () => {
    if (!apkPath) return
    const res = await action('jadx', () => api.apkJadx(apkPath.trim(), jadxOut.trim()), (outcome: JadxOutcome) => {
      setJadxResult(outcome)
      if (outcome.outputDir) store.setApkWorkspacePath(outcome.outputDir)
      if (outcome.status === 'partial') {
        store.notify('warning', outcome.message)
      }
    })
    if (res) setTab('workspace')
  }

  const runDecode = async () => {
    if (!apkPath) return
    await action('decode', () => api.apkDecode(apkPath.trim(), decodeOut.trim()), (msg: string) => {
      setDecodeResult(msg)
      setProjectDir(decodeOut.trim())
      if (!buildOutput) setBuildOutput(`${decodeOut.trim()}/rebuilt.apk`)
      store.setApkWorkspacePath(decodeOut.trim())
    })
  }

  const runBuild = async () => {
    const res = await action('build', () => api.apkBuild(projectDir.trim(), buildOutput.trim()), (msg: string) => {
      setBuildResult(msg)
      if (!alignInput) setAlignInput(buildOutput.trim())
      if (!signInput) setSignInput(buildOutput.trim())
    })
    if (res) setTab('rebuild')
  }

  const runAlign = async () => {
    await action('align', () => api.apkAlign(alignInput.trim(), alignOutput.trim()), (msg: string) => {
      setAlignResult(msg)
      if (!signInput) setSignInput(alignOutput.trim())
      if (!verifyInput) setVerifyInput(alignOutput.trim())
    })
  }

  const runSign = async () => {
    if (!signInput.trim() || !keystore.trim() || !alias.trim() || !ksPassword) {
      setError({ code: 'INVALID_INPUT', message: '签名需要输入 APK、Keystore、Alias 与 Keystore 密码（密码不会保存）。' })
      return
    }
    const res = await action(
      'sign',
      () =>
        api.apkSign({
          inputApk: signInput.trim(),
          keystore: keystore.trim(),
          alias: alias.trim(),
          keystorePassword: ksPassword,
          keyPassword: keyPassword || undefined,
          outputApk: signOutput.trim(),
        }),
      (outcome) => {
        setSignResult(outcome)
        setVerifyInput(outcome.outputPath)
        if (installAfterSign) {
          const device = store.selectedDevice
          if (!device) {
            store.notify('warning', '签名已完成，但没有选中的在线设备，未执行安装。')
          } else {
            api
              .appsInstall(device, outcome.outputPath)
              .then((msg) => {
                setNotice(`签名成功并已安装：${msg}`)
                store.refreshTasks()
              })
              .catch((e) => setError(e))
          }
        }
      },
    )
    if (res) {
      // Never keep passwords in component state longer than needed.
      setKsPassword('')
      setKeyPassword('')
    }
  }

  const runVerify = async () => {
    await action('verify', () => api.apkVerify(verifyInput.trim()), (msg: string) => setVerifyResult(msg))
  }

  const runDiff = async () => {
    if (!diffLeft.trim() || !diffRight.trim()) {
      setError({ code: 'INVALID_INPUT', message: '请选择要对比的两个 APK。' })
      return
    }
    await action('diff', () => api.apkDiff(diffLeft.trim(), diffRight.trim()), (res: ApkDiffResult) => setDiffResult(res))
  }

  const selectFile = async (path: string) => {
    setSelectedFile(path)
    setPreview(null)
    setPreviewLoading(true)
    try {
      const res = await api.apkPreview(path)
      setPreview(res)
    } catch (e) {
      setError(e)
    } finally {
      setPreviewLoading(false)
    }
  }

  const runSearch = async () => {
    if (!workspacePath) {
      setError({ code: 'INVALID_INPUT', message: '请先导入 APK 并执行 jadx 或 apktool 解码以生成工作区。' })
      return
    }
    await action('search', () => api.apkSearch(workspacePath, searchQuery.trim(), searchRegex), (res) => setSearchResults(res))
  }

  const openFromRecent = async (item: any) => {
    if (item.kind === 'apk') {
      setApkPath(item.path)
      await runImport(item.path)
    } else {
      store.setApkWorkspacePath(item.path)
      setTab('workspace')
    }
  }

  const permissionsPreview = useMemo(() => inspect?.permissions || [], [inspect])

  return (
    <div>
      <PageHeader
        title="APK 逆向分析工作台"
        description="导入 → 基础分析 → jadx 反编译 / apktool 解码 →（重建 → 对齐 → 签名 → 验签 → 安装）→ 代码浏览与搜索。jadx 退出码 3 显示为部分成功。"
      />
      {error ? <ErrorBlock error={error} onDismiss={() => setError(null)} /> : null}
      {notice && <div className="mb-3"><InfoBanner tone="success">{notice}</InfoBanner></div>}

      <Card
        title="APK 导入与基础分析"
        description="ZIP 结构校验限制条目数、解压大小与路径穿越；aapt2/apksigner 缺失时保留可用字段并标注未解析。"
        actions={
          <>
            <Button variant="primary" onClick={chooseApk} disabled={busy !== null}><Upload size={13} /> 选择 APK</Button>
            <Button onClick={() => runImport()} loading={busy === 'import'} disabled={busy !== null || !apkPath.trim()}>导入并分析</Button>
          </>
        }
      >
        <div className="flex gap-2">
          <input className="input mono" placeholder="/path/to/app.apk" value={apkPath} onChange={(e) => setApkPath(e.target.value)} onKeyDown={(e) => e.key === 'Enter' && runImport()} />
        </div>
        {inspect && (
          <div className="mt-4 grid gap-4 lg:grid-cols-[minmax(0,1fr)_300px]">
            <div className="rounded-md border border-line bg-app/40 p-3">
              <KeyValue label="文件" mono>{inspect.path}</KeyValue>
              <KeyValue label="大小 / SHA-256" mono>{formatBytes(inspect.size)} · {inspect.sha256}</KeyValue>
              <KeyValue label="包名 / 版本">{inspect.packageName || '未解析（缺少 aapt2）'} {inspect.versionName ? `v${inspect.versionName}` : ''} {inspect.versionCode ? `(${inspect.versionCode})` : ''}</KeyValue>
              <KeyValue label="SDK">{inspect.minSdk || '—'} → {inspect.targetSdk || '—'}</KeyValue>
              <KeyValue label="结构">{inspect.entryCount} 条目 · {inspect.dexCount} 个 DEX · Manifest {inspect.hasManifest ? '存在' : '缺失'}</KeyValue>
              <KeyValue label="签名摘要" mono>{inspect.certsSummary || '未签名或未解析'}</KeyValue>
              {inspect.warnings.length > 0 && (
                <div className="mt-2 space-y-1">
                  {inspect.warnings.map((w, i) => (
                    <div key={i} className="flex items-start gap-1.5 rounded border border-warning/30 bg-warning/10 px-2 py-1 text-[11px] text-warning">
                      <AlertTriangle size={12} className="mt-0.5 shrink-0" /> {w}
                    </div>
                  ))}
                </div>
              )}
            </div>
            <div className="rounded-md border border-line bg-app/40 p-3">
              <div className="mb-1 text-[12px] font-medium">权限（{permissionsPreview.length}）</div>
              {permissionsPreview.length === 0 ? (
                <div className="text-[11px] text-muted">未解析到权限（需要 aapt2）。</div>
              ) : (
                <div className="max-h-48 space-y-0.5 overflow-auto">
                  {permissionsPreview.map((p) => (
                    <div key={p} className="mono text-[11px]">{p}</div>
                  ))}
                </div>
              )}
            </div>
          </div>
        )}
        {recent.length > 0 && (
          <div className="mt-3">
            <div className="mb-1 text-[11px] text-muted">最近工程</div>
            <div className="flex flex-wrap gap-1.5">
              {recent.map((r) => (
                <button key={r.id} className="max-w-[280px] truncate rounded border border-line bg-app px-2 py-1 text-left text-[11px] hover:border-primary/40" onClick={() => openFromRecent(r)} title={r.path}>
                  <span className="mr-1 uppercase text-muted">{r.kind}</span>
                  <span className="mono">{basename(r.path)}</span>
                </button>
              ))}
            </div>
          </div>
        )}
      </Card>

      <div className="mt-4">
        <Tabs
          tabs={[
            { id: 'analyze', label: '反编译 / 解码' },
            { id: 'rebuild', label: '重建 · 对齐 · 签名 · 验签' },
            { id: 'diff', label: 'APK 差异对比' },
            { id: 'workspace', label: '工作区浏览与搜索' },
          ]}
          active={tab}
          onChange={setTab}
        />
      </div>

      {tab === 'analyze' && (
        <div className="mt-4 grid gap-4 xl:grid-cols-2">
          <Card title="jadx 反编译" description="命令：jadx --show-bad-code --log-level error -d <out> <apk>。退出码 3 且输出目录存在 → 部分成功，不等同全成功。">
            <label className="label">输出目录</label>
            <div className="flex gap-1.5">
              <input className="input mono" value={jadxOut} onChange={(e) => setJadxOut(e.target.value)} />
              <Button onClick={async () => { const p = await pickDirectory('选择 jadx 输出目录'); if (p) setJadxOut(p) }}>浏览…</Button>
            </div>
            <div className="mt-2 flex items-center gap-2">
              <Button variant="primary" onClick={runJadx} loading={busy === 'jadx'} disabled={busy !== null || !apkPath.trim() || !jadxOut.trim()}>
                <FileCode2 size={13} /> 开始反编译
              </Button>
              <span className="text-[11px] text-muted">jadx 结果用于阅读；不能直接交给 apktool 构建。</span>
            </div>
            {jadxResult && (
              <div className="mt-3 space-y-2">
                <div className="flex items-center gap-2">
                  <StatusBadge status={jadxResult.status === 'partial' ? 'partial' : 'success'} label={jadxResult.status === 'partial' ? '部分成功' : '成功'} />
                  <span className="text-[12px]">{jadxResult.message}</span>
                </div>
                {jadxResult.errorCount != null && (
                  <div className="text-[12px] text-warning">jadx 报告 {jadxResult.errorCount} 个方法反编译出错。</div>
                )}
                <div className="text-[11px] text-muted">输出目录：<span className="mono">{jadxResult.outputDir}</span></div>
                <CodeBlock text={jadxResult.log || '（无额外日志输出）'} maxHeight={220} />
                <Button size="sm" onClick={() => { store.setApkWorkspacePath(jadxResult.outputDir); setTab('workspace') }}>在工作区打开</Button>
              </div>
            )}
          </Card>

          <Card title="apktool 解码" description="命令：apktool d -f <apk> -o <dir>。生成可重建的 Smali/资源工程（含 AndroidManifest.xml）。">
            <label className="label">输出目录</label>
            <div className="flex gap-1.5">
              <input className="input mono" value={decodeOut} onChange={(e) => setDecodeOut(e.target.value)} />
              <Button onClick={async () => { const p = await pickDirectory('选择 apktool 输出目录'); if (p) setDecodeOut(p) }}>浏览…</Button>
            </div>
            <div className="mt-2 flex items-center gap-2">
              <Button variant="primary" onClick={runDecode} loading={busy === 'decode'} disabled={busy !== null || !apkPath.trim() || !decodeOut.trim()}>
                <FileCode2 size={13} /> 开始解码
              </Button>
            </div>
            {decodeResult && (
              <div className="mt-3 space-y-2">
                <InfoBanner tone="success">{decodeResult}</InfoBanner>
                <div className="flex gap-1.5">
                  <Button size="sm" onClick={() => { store.setApkWorkspacePath(decodeOut.trim()); setTab('workspace') }}>在工作区打开</Button>
                  <Button size="sm" onClick={() => { setProjectDir(decodeOut.trim()); setBuildOutput(`${decodeOut.trim()}/rebuilt.apk`); setTab('rebuild') }}>继续构建</Button>
                </div>
              </div>
            )}
            <div className="mt-4">
              <InfoBanner>
                边界：jadx 输出是 Java 阅读视图，不是 apktool 工程。只选择 jadx 目录执行 apktool build 会被后端以“缺少 AndroidManifest.xml”阻止。
              </InfoBanner>
            </div>
          </Card>
        </div>
      )}

      {tab === 'rebuild' && (
        <div className="mt-4 space-y-4">
          <div className="grid gap-4 xl:grid-cols-2">
            <Card title="1. apktool 构建（未签名）" description="命令：apktool b <project> -o <out.apk> -f；要求工程目录存在 AndroidManifest.xml。">
              <Row label="工程目录 (apktool 解码产物)">
                <input className="input mono" value={projectDir} onChange={(e) => setProjectDir(e.target.value)} />
                <Button onClick={async () => { const p = await pickDirectory('选择 apktool 工程目录'); if (p) { setProjectDir(p); if (!buildOutput) setBuildOutput(`${p}/rebuilt.apk`) } }}>浏览…</Button>
              </Row>
              <Row label="输出 APK">
                <input className="input mono" value={buildOutput} onChange={(e) => setBuildOutput(e.target.value)} />
              </Row>
              <Button variant="primary" onClick={runBuild} loading={busy === 'build'} disabled={busy !== null || !projectDir.trim() || !buildOutput.trim()}>
                构建 APK
              </Button>
              {buildResult && <div className="mt-2"><InfoBanner tone="success">{buildResult}</InfoBanner></div>}
            </Card>

            <Card title="2. zipalign 对齐" description="命令：zipalign -f -p 4 <in> <out>；输出不能覆盖输入。">
              <Row label="输入 APK">
                <input className="input mono" value={alignInput} onChange={(e) => setAlignInput(e.target.value)} />
                <Button onClick={async () => { const p = await pickFile('选择待对齐 APK', [{ name: 'APK', extensions: ['apk'] }]); if (p) setAlignInput(p) }}>浏览…</Button>
              </Row>
              <Row label="输出 APK">
                <input className="input mono" value={alignOutput} onChange={(e) => setAlignOutput(e.target.value)} />
              </Row>
              <Button variant="primary" onClick={runAlign} loading={busy === 'align'} disabled={busy !== null || !alignInput.trim() || !alignOutput.trim()}>
                对齐 APK
              </Button>
              {alignResult && <div className="mt-2"><InfoBanner tone="success">{alignResult}</InfoBanner></div>}
            </Card>

            <Card title="3. apksigner 签名" description="密码通过子进程环境变量传递（env:），不出现在 argv、日志或数据库。签名后自动 verify，失败会删除无效产物。">
              <Row label="输入 APK">
                <input className="input mono" value={signInput} onChange={(e) => setSignInput(e.target.value)} />
              </Row>
              <Row label="Keystore 文件">
                <input className="input mono" value={keystore} onChange={(e) => setKeystore(e.target.value)} />
                <Button onClick={async () => { const p = await pickFile('选择 Keystore 文件', [{ name: 'Keystore', extensions: ['jks', 'keystore', 'p12', 'bks'] }]); if (p) setKeystore(p) }}>浏览…</Button>
              </Row>
              <div className="grid grid-cols-2 gap-2">
                <div><label className="label">Key Alias</label><input className="input" value={alias} onChange={(e) => setAlias(e.target.value)} /></div>
                <div><label className="label">输出 APK</label><input className="input mono" value={signOutput} onChange={(e) => setSignOutput(e.target.value)} /></div>
                <div><label className="label">Keystore 密码（不保存）</label><input className="input" type="password" autoComplete="off" value={ksPassword} onChange={(e) => setKsPassword(e.target.value)} /></div>
                <div><label className="label">Key 密码（可选，不保存）</label><input className="input" type="password" autoComplete="off" value={keyPassword} onChange={(e) => setKeyPassword(e.target.value)} /></div>
              </div>
              <label className="mt-2 flex items-center gap-1.5 text-[12px] text-muted">
                <input type="checkbox" checked={installAfterSign} onChange={(e) => setInstallAfterSign(e.target.checked)} />
                签名并验签成功后安装到当前设备（如已选择在线设备）
              </label>
              <div className="mt-2">
                <Button variant="primary" onClick={runSign} loading={busy === 'sign'} disabled={busy !== null || !signInput.trim() || !keystore.trim() || !alias.trim() || !ksPassword || !signOutput.trim()}>
                  <ShieldCheck size={13} /> 签名并验签
                </Button>
              </div>
              {signResult && (
                <div className="mt-3">
                  <InfoBanner tone="success">签名成功并验签通过：<span className="mono">{signResult.outputPath}</span></InfoBanner>
                  <div className="mt-2"><CodeBlock text={signResult.verifyOutput || ''} maxHeight={160} /></div>
                </div>
              )}
            </Card>

            <Card title="4. apksigner 验签" description="命令：apksigner verify --verbose --print-certs <apk>。">
              <Row label="APK 文件">
                <input className="input mono" value={verifyInput} onChange={(e) => setVerifyInput(e.target.value)} />
                <Button onClick={async () => { const p = await pickFile('选择待验签 APK', [{ name: 'APK', extensions: ['apk'] }]); if (p) setVerifyInput(p) }}>浏览…</Button>
              </Row>
              <Button variant="primary" onClick={runVerify} loading={busy === 'verify'} disabled={busy !== null || !verifyInput.trim()}>
                验证签名
              </Button>
              {verifyResult && <div className="mt-2"><InfoBanner tone="success">签名验证通过</InfoBanner><div className="mt-2"><CodeBlock text={verifyResult} maxHeight={180} /></div></div>}
            </Card>
          </div>
        </div>
      )}

      {tab === 'diff' && (
        <div className="mt-4">
          <Card title="APK 差异对比" description="对比 ZIP 条目 SHA-256 哈希，列出新增/移除/变化条目。不是语义等价或行为分析。">
            <div className="grid gap-3 md:grid-cols-2">
              <Row label="左侧 APK">
                <input className="input mono" value={diffLeft} onChange={(e) => setDiffLeft(e.target.value)} />
                <Button onClick={async () => { const p = await pickFile('选择左侧 APK', [{ name: 'APK', extensions: ['apk'] }]); if (p) setDiffLeft(p) }}>浏览…</Button>
              </Row>
              <Row label="右侧 APK">
                <input className="input mono" value={diffRight} onChange={(e) => setDiffRight(e.target.value)} />
                <Button onClick={async () => { const p = await pickFile('选择右侧 APK', [{ name: 'APK', extensions: ['apk'] }]); if (p) setDiffRight(p) }}>浏览…</Button>
              </Row>
            </div>
            <div className="mt-2">
              <Button variant="primary" onClick={runDiff} loading={busy === 'diff'} disabled={busy !== null || !diffLeft.trim() || !diffRight.trim()}>对比 APK</Button>
            </div>
            {diffResult && (
              <div className="mt-4 space-y-3">
                <div className="flex flex-wrap gap-2 text-[12px]">
                  <StatusBadge status="success" label={`相同 ${diffResult.unchangedCount}`} />
                  <StatusBadge status="primary" label={`新增 ${diffResult.added.length}`} />
                  <StatusBadge status="danger" label={`移除 ${diffResult.removed.length}`} />
                  <StatusBadge status="warning" label={`变化 ${diffResult.changed.length}`} />
                  <span className="text-muted">条目数 {diffResult.leftEntries} → {diffResult.rightEntries}</span>
                </div>
                {diffResult.warnings.map((w, i) => <InfoBanner key={i} tone="warning">{w}</InfoBanner>)}
                <div className="grid gap-3 md:grid-cols-3">
                  <DiffList title="新增" items={diffResult.added} tone="text-success" />
                  <DiffList title="移除" items={diffResult.removed} tone="text-danger" />
                  <DiffList title="变化" items={diffResult.changed} tone="text-warning" />
                </div>
              </div>
            )}
          </Card>
        </div>
      )}

      {tab === 'workspace' && (
        <div className="mt-4 grid gap-4 xl:grid-cols-[320px_minmax(0,1fr)]">
          <div className="space-y-4">
            <Card title="工作区" description={workspacePath ? '只读浏览；拒绝路径逃出工作区。' : '尚未打开工作区。'}>
              <div className="flex gap-1.5">
                <input className="input mono" placeholder="工作区目录" value={workspacePath || ''} onChange={(e) => store.setApkWorkspacePath(e.target.value || null)} />
                <Button onClick={async () => { const p = await pickDirectory('选择工作区目录'); if (p) store.setApkWorkspacePath(p) }}>浏览…</Button>
              </div>
              {workspacePath && (
                <div className="mt-3 max-h-[380px] overflow-auto rounded-md border border-line bg-app/30 p-1.5">
                  <DirNode path={workspacePath} name={basename(workspacePath)} depth={0} selectedFile={selectedFile} onSelect={selectFile} defaultOpen />
                </div>
              )}
            </Card>
            <Card title="全文搜索" description="仅遍历工作区文本文件（≤2MB，排除二进制），最多返回 200 条。">
              <div className="flex gap-1.5">
                <input className="input" placeholder="搜索词" value={searchQuery} onChange={(e) => setSearchQuery(e.target.value)} onKeyDown={(e) => e.key === 'Enter' && runSearch()} />
                <Button variant="primary" loading={busy === 'search'} disabled={busy !== null || !searchQuery.trim()} onClick={runSearch}><Search size={13} /></Button>
              </div>
              <label className="mt-1.5 flex items-center gap-1.5 text-[11px] text-muted">
                <input type="checkbox" checked={searchRegex} onChange={(e) => setSearchRegex(e.target.checked)} /> 正则模式
              </label>
              {searchResults && (
                <div className="mt-2">
                  <div className="mb-1 text-[11px] text-muted">{searchResults.length} 条结果（上限 200）</div>
                  <div className="max-h-56 overflow-auto rounded border border-line">
                    {searchResults.length === 0 && <div className="p-2 text-[12px] text-muted">没有匹配项。</div>}
                    {searchResults.map((m, i) => (
                      <button
                        key={i}
                        className="block w-full border-b border-line/50 p-1.5 text-left hover:bg-ink/5"
                        onClick={() => selectFile(`${workspacePath!.replace(/\/+$/, '')}/${m.file}`)}
                      >
                        <div className="mono truncate text-[11px] text-primary">{m.file}:{m.line}:{m.column}</div>
                        <div className="mono truncate text-[11px] text-muted">{m.preview}</div>
                      </button>
                    ))}
                  </div>
                </div>
              )}
            </Card>
          </div>

          <Card
            title={selectedFile ? basename(selectedFile) : '代码 / 资源预览'}
            description={selectedFile || '从左侧目录树或搜索结果选择一个文件（Monaco 只读预览，最大读取 512KB）。'}
            actions={
              selectedFile ? (
                <Button size="sm" variant="ghost" onClick={() => copyToClipboard(preview?.content || '')} disabled={!preview || preview.kind !== 'text'}>复制内容</Button>
              ) : null
            }
          >
            {previewLoading ? (
              <Spinner label="读取文件…" />
            ) : !selectedFile ? (
              <EmptyState icon={<FileText size={24} />} title="未选择文件" description="导入 APK 并执行 jadx 或 apktool 解码后，可在此浏览源码、Smali、XML 与资源。" />
            ) : !preview ? (
              <div className="text-[12px] text-muted">没有预览数据。</div>
            ) : preview.kind === 'text' ? (
              <div className="overflow-hidden rounded-md border border-line">
                {preview.truncated && <div className="border-b border-line bg-warning/10 px-2 py-1 text-[11px] text-warning">文件超过 512KB，仅预览前 512KB。</div>}
                <Editor
                  height="520px"
                  language={langFor(selectedFile)}
                  value={preview.content}
                  options={{ readOnly: true, minimap: { enabled: false }, fontSize: 12, wordWrap: 'on', scrollBeyondLastLine: false, automaticLayout: true }}
                  theme={store.theme === 'dark' ? 'vs-dark' : 'light'}
                />
              </div>
            ) : preview.kind === 'image' ? (
              <div className="flex flex-col items-center gap-2 rounded-md border border-line bg-app/40 p-4">
                <img src={`data:${preview.mime || 'image/png'};base64,${preview.content}`} alt={basename(selectedFile)} className="max-h-[480px] max-w-full rounded object-contain" />
                <div className="text-[11px] text-muted">{formatBytes(preview.size)} · {preview.mime}</div>
              </div>
            ) : (
              <EmptyState icon={<FileText size={22} />} title={preview.kind === 'too_large' ? '文件过大，无法预览' : '二进制文件'} description={`${preview.content}（${formatBytes(preview.size)}）`} />
            )}
          </Card>
        </div>
      )}
    </div>
  )
}

function Row({ label, children }: { label: string; children: React.ReactNode }) {
  return (
    <div className="mb-2">
      <label className="label">{label}</label>
      <div className="flex gap-1.5">{children}</div>
    </div>
  )
}

function DiffList({ title, items, tone }: { title: string; items: string[]; tone: string }) {
  return (
    <div className="rounded-md border border-line bg-app/40 p-2">
      <div className="mb-1 text-[12px] font-medium">{title}（{items.length}）</div>
      <div className="max-h-64 space-y-0.5 overflow-auto">
        {items.length === 0 ? <span className="text-[11px] text-muted">无</span> : items.map((it) => <div key={it} className={`mono break-all text-[11px] ${tone}`}>{it}</div>)}
      </div>
    </div>
  )
}

function DirNode({
  path,
  name,
  depth,
  selectedFile,
  onSelect,
  defaultOpen,
}: {
  path: string
  name: string
  depth: number
  selectedFile: string | null
  onSelect: (path: string) => void
  defaultOpen?: boolean
}) {
  const isDir = defaultOpen || depth >= 0 // root is dir; children determined on expand/load
  const [open, setOpen] = useState(!!defaultOpen)
  const [items, setItems] = useState<FileItem[] | null>(null)
  const [err, setErr] = useState<string | null>(null)
  // For files passed to DirNode we never render expand; handled by parent.
  const load = async () => {
    try {
      const res = await api.apkListDir(path)
      setItems(res)
      setErr(null)
    } catch (e) {
      setErr(errorText(e))
    }
  }
  useEffect(() => {
    if (open && items === null) load()
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [open])
  return (
    <div>
      <button
        className="flex w-full items-center gap-1 rounded px-1 py-0.5 text-left text-[12px] hover:bg-ink/5"
        onClick={() => setOpen((v) => !v)}
        style={{ paddingLeft: 4 + depth * 12 }}
      >
        {open ? <ChevronDown size={12} /> : <ChevronRight size={12} />}
        {open ? <FolderOpen size={13} className="text-warning" /> : <Folder size={13} className="text-warning" />}
        <span className="truncate">{name}</span>
      </button>
      {open && (
        <div>
          {err && <div className="px-2 text-[11px] text-danger">{err}</div>}
          {items === null && !err && <div className="px-2 text-[11px] text-muted">加载中…</div>}
          {items?.map((it) =>
            it.isDirectory ? (
              <DirNode key={it.path} path={it.path} name={it.name} depth={depth + 1} selectedFile={selectedFile} onSelect={onSelect} />
            ) : (
              <button
                key={it.path}
                className={`flex w-full items-center gap-1 rounded px-1 py-0.5 text-left text-[12px] hover:bg-ink/5 ${selectedFile === it.path ? 'bg-primary/10 text-primary' : ''}`}
                style={{ paddingLeft: 4 + (depth + 1) * 12 + 14 }}
                onClick={() => onSelect(it.path)}
              >
                {/\.(png|jpg|jpeg|webp|gif)$/i.test(it.name) ? <ImageIcon size={12} /> : <FileText size={12} />}
                <span className="min-w-0 flex-1 truncate">{it.name}</span>
                <span className="shrink-0 text-[10px] text-muted">{it.size != null ? formatBytes(it.size) : ''}</span>
              </button>
            ),
          )}
        </div>
      )}
    </div>
  )
}
