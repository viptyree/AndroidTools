import React, { useEffect, useState } from 'react'
import {
  Bot,
  CheckCircle2,
  Download,
  FileCog,
  History,
  RefreshCw,
  Settings2,
  ShieldAlert,
  Stethoscope,
  Wrench,
  XCircle,
} from 'lucide-react'
import { useAppStore } from '../../stores/appStore'
import { api } from '../../lib/api'
import { pickFile, pickSavePath } from '../../lib/dialogs'
import { copyToClipboard, formatTime } from '../../lib/format'
import type { ToolStatus } from '../../types'
import { Button, Card, CodeBlock, ConfirmDialog, ErrorBlock, InfoBanner, Modal, PageHeader, Spinner, StatusBadge } from '../../components/ui'

const TOOL_LABELS: Record<string, string> = {
  adb: 'Android Debug Bridge (adb)',
  jadx: 'jadx 反编译',
  apktool: 'apktool 解码/重建',
  apksigner: 'apksigner 签名/验签',
  zipalign: 'zipalign 对齐',
  aapt2: 'aapt2 解析',
  java: 'Java (JDK)',
  scrcpy: 'scrcpy 投屏',
  ffmpeg: 'FFmpeg',
  tesseract: 'Tesseract OCR',
}

const TOOL_HINTS: Record<string, string> = {
  adb: '设备发现、配对/连接、Push/Pull、安装与截图必需。macOS: brew install --cask android-platform-tools；Ubuntu: apt install android-tools-adb；Windows: winget install Google.PlatformTools 或使用 Android SDK platform-tools。',
  jadx: 'APK 反编译为可读 Java。macOS: brew install jadx；Ubuntu: apt install jadx。',
  apktool: 'APK 解码为 Smali/资源工程并重建。macOS: brew install apktool；Ubuntu: apt install apktool。',
  apksigner: 'APK 签名与验签。通常随 Android SDK build-tools 提供（sdkmanager 安装后设置路径）。',
  zipalign: 'APK 4 字节对齐。通常随 Android SDK build-tools 提供。',
  aapt2: '解析包名/版本/权限。通常随 Android SDK build-tools 提供。',
  java: 'jadx/apktool/apksigner 的运行时依赖，需 JAVA_HOME 或 PATH 可用。',
  scrcpy: 'USB/无线投屏窗口。macOS: brew install scrcpy；Ubuntu: apt install scrcpy；Windows: winget install Genymobile.scrcpy。',
  ffmpeg: '视频处理辅助（当前版本仅检测是否可用）。',
  tesseract: '本地 OCR（chi_sim+eng）。macOS: brew install tesseract tesseract-lang；Ubuntu: apt install tesseract-ocr。',
}

export default function SettingsPage() {
  const store = useAppStore()
  const [tools, setTools] = useState<ToolStatus[]>([])
  const [loading, setLoading] = useState(false)
  const [error, setError] = useState<unknown>(null)
  const [notice, setNotice] = useState<string | null>(null)
  const [busy, setBusy] = useState<string | null>(null)
  const [installConfirm, setInstallConfirm] = useState<string | null>(null)
  const [diagnostics, setDiagnostics] = useState<any | null>(null)
  const [diagOpen, setDiagOpen] = useState(false)
  const [legacyPreview, setLegacyPreview] = useState<any | null>(null)
  const [legacyModalOpen, setLegacyModalOpen] = useState(false)
  const [legacyImporting, setLegacyImporting] = useState(false)
  const [aiEnabled, setAiEnabled] = useState(false)
  const [aiEndpoint, setAiEndpoint] = useState('')
  const [aiModel, setAiModel] = useState('')
  const [aiPrompt, setAiPrompt] = useState('')
  const [aiResult, setAiResult] = useState<string | null>(null)
  const [aiBusy, setAiBusy] = useState(false)
  const [aiError, setAiError] = useState<unknown>(null)

  const loadTools = async () => {
    setLoading(true)
    setError(null)
    try {
      const list = await api.detectTools()
      setTools(list)
      await store.refreshTools()
    } catch (e) {
      setError(e)
    } finally {
      setLoading(false)
    }
  }

  useEffect(() => {
    loadTools()
    const s = store.settings
    if (typeof s['ai.endpoint'] === 'string') setAiEndpoint(s['ai.endpoint'])
    if (typeof s['ai.model'] === 'string') setAiModel(s['ai.model'])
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
      return res
    } catch (e) {
      setError(e)
      return null
    } finally {
      setBusy(null)
    }
  }

  const chooseToolPath = async (tool: ToolStatus) => {
    const p = await pickFile(`选择 ${TOOL_LABELS[tool.id] || tool.id} 可执行文件`)
    if (!p) return
    await action(`path-${tool.id}`, () => api.setToolPath(tool.id, p), () => {
      setNotice(`已设置 ${tool.id} 路径并重新检测`)
      loadTools()
    })
  }

  const resetToolPath = async (tool: ToolStatus) => {
    await action(`reset-${tool.id}`, () => api.setToolPath(tool.id, null), () => {
      setNotice(`${tool.id} 已恢复自动探测`)
      loadTools()
    })
  }

  const installTool = async (toolId: string) => {
    await action(`install-${toolId}`, () => api.installTool(toolId), (msg) => {
      setNotice(String(msg))
      loadTools()
      store.refreshTasks()
    })
    setInstallConfirm(null)
  }

  const exportSettings = async () => {
    const path = await pickSavePath('导出设置 JSON', 'androidtools-settings.json')
    if (!path) return
    await action('export-settings', async () => {
      const content = await api.settingsExport()
      return api.filesExportText(path, content)
    }, (saved) => setNotice(`设置已导出（不含密码/配对码）：${saved}`))
  }

  const previewLegacy = async () => {
    const res = await action('legacy-preview', () => api.settingsImportLegacy(true), (r) => {
      setLegacyPreview(r)
      setLegacyModalOpen(true)
    })
    if (!res) return
  }

  const importLegacy = async () => {
    setLegacyImporting(true)
    const res = await action('legacy-import', () => api.settingsImportLegacy(false))
    setLegacyImporting(false)
    if (res) {
      setNotice('已导入旧版设置（原值已备份到 legacy.migration.backup）')
      setLegacyModalOpen(false)
      await store.loadSettings()
      await loadTools()
    }
  }

  const runDiagnostics = async () => {
    const res = await action('diagnostics', () => api.settingsDiagnostics(), (r) => {
      setDiagnostics(r)
      setDiagOpen(true)
    })
    if (!res) return
  }

  const invokeAi = async () => {
    if (!aiEnabled) return
    setAiBusy(true)
    setAiError(null)
    setAiResult(null)
    try {
      // Persist only non-secret config.
      await store.updateSettings({ 'ai.endpoint': aiEndpoint, 'ai.model': aiModel })
      const res = await api.settingsAiInvoke(aiEndpoint, aiModel, aiPrompt)
      setAiResult(res.content)
    } catch (e) {
      setAiError(e)
    } finally {
      setAiBusy(false)
    }
  }

  return (
    <div>
      <PageHeader
        title="Settings"
        description="工具探测与手动路径、环境诊断、设置导出/旧版导入、本地数据清理与可选本地 AI 适配器。所有路径均经过存在性与可执行权限校验。"
        actions={
          <>
            <Button onClick={loadTools} loading={loading}><RefreshCw size={13} /> 重新检测全部工具</Button>
          </>
        }
      />
      {error ? <ErrorBlock error={error} onDismiss={() => setError(null)} /> : null}
      {notice && <div className="mb-3"><InfoBanner tone="success">{notice}</InfoBanner></div>}

      <Card title="工具与环境" description="手动路径优先于自动探测；自动探测扫描 PATH、Homebrew、Android SDK 与 build-tools 版本目录。">
        {loading && tools.length === 0 ? (
          <Spinner label="正在探测工具版本…" />
        ) : (
          <div className="grid gap-3 lg:grid-cols-2">
            {tools.map((tool) => (
              <div key={tool.id} className="rounded-md border border-line bg-app/40 p-3">
                <div className="flex items-start justify-between gap-2">
                  <div className="min-w-0">
                    <div className="flex items-center gap-2">
                      <Wrench size={14} className="text-muted" />
                      <span className="text-[13px] font-medium">{TOOL_LABELS[tool.id] || tool.id}</span>
                      <StatusBadge status={tool.installed ? 'success' : 'danger'} label={tool.installed ? '已安装' : '未找到'} />
                    </div>
                    <div className="mt-1 text-[11px] leading-relaxed text-muted">{TOOL_HINTS[tool.id] || ''}</div>
                  </div>
                </div>
                <div className="mt-2 space-y-1 text-[11px]">
                  {tool.version && <div><span className="text-muted">版本：</span><span className="mono">{tool.version}</span></div>}
                  {tool.executablePath && <div><span className="text-muted">路径：</span><span className="mono break-all">{tool.executablePath}</span></div>}
                  {tool.source && <div><span className="text-muted">来源：</span>{tool.source === 'manual' ? '手动设置' : '自动探测'}</div>}
                  {tool.issue && <div className="break-words text-warning">{tool.issue}</div>}
                </div>
                <div className="mt-2 flex flex-wrap gap-1.5">
                  <Button size="sm" disabled={busy !== null} onClick={() => chooseToolPath(tool)}>选择路径…</Button>
                  <Button size="sm" disabled={busy !== null || tool.source !== 'manual'} onClick={() => resetToolPath(tool)}>恢复自动探测</Button>
                  {(tool.id === 'adb' || tool.id === 'jadx' || tool.id === 'apktool' || tool.id === 'scrcpy' || tool.id === 'tesseract') && (
                    <Button size="sm" variant="ghost" disabled={busy !== null} loading={busy === `install-${tool.id}`} onClick={() => setInstallConfirm(tool.id)}>
                      安装 / 更新…
                    </Button>
                  )}
                </div>
              </div>
            ))}
          </div>
        )}
        <div className="mt-3">
          <InfoBanner>
            安装策略：macOS 使用 Homebrew（adb 为 cask，其余为 formula），Windows 使用 winget；Linux 需要管理员权限，本应用不会自动提权，会给出可复制命令。安装前会明确确认，安装后重新探测版本并记录到 tool_installs。
          </InfoBanner>
        </div>
      </Card>

      <div className="mt-4 grid gap-4 xl:grid-cols-2">
        <Card title="外观与界面" description="主题即时生效并持久化到本地 SQLite；窄窗口下侧栏可折叠。">
          <div className="space-y-3">
            <div>
              <label className="label">主题</label>
              <div className="flex gap-1.5">
                {(['light', 'dark', 'system'] as const).map((t) => (
                  <Button key={t} size="sm" variant={store.theme === t ? 'primary' : 'default'} onClick={() => store.setTheme(t)}>
                    {t === 'light' ? '浅色' : t === 'dark' ? '深色' : '跟随系统'}
                  </Button>
                ))}
              </div>
            </div>
            <div>
              <label className="label">语言</label>
              <select
                className="input w-52"
                value={(store.settings['ui.language'] as string) || 'zh-CN'}
                onChange={(e) => store.updateSettings({ 'ui.language': e.target.value })}
              >
                <option value="zh-CN">简体中文</option>
              </select>
              <div className="mt-1 text-[11px] text-muted">当前版本界面文案为简体中文；语言字段已持久化，便于后续扩展。</div>
            </div>
            <div>
              <div className="label">快捷键</div>
              <div className="grid grid-cols-2 gap-1 text-[11.5px] text-muted">
                <span><kbd className="rounded bg-ink/5 px-1">⌘/Ctrl + K</kbd> 命令面板</span>
                <span><kbd className="rounded bg-ink/5 px-1">⌘/Ctrl + 1..9</kbd> 切换页面</span>
                <span><kbd className="rounded bg-ink/5 px-1">⌘/Ctrl + J</kbd> 任务面板</span>
                <span><kbd className="rounded bg-ink/5 px-1">Esc</kbd> 关闭弹窗</span>
              </div>
            </div>
          </div>
        </Card>

        <Card title="数据与迁移" description="导出设置、导入旧版 UserDefaults（仅 macOS 域 com.androidtools.mac）、清理任务记录。">
          <div className="flex flex-wrap gap-1.5">
            <Button onClick={exportSettings} disabled={busy !== null}><Download size={13} /> 导出设置 JSON</Button>
            <Button onClick={previewLegacy} loading={busy === 'legacy-preview'} disabled={busy !== null}><History size={13} /> 预览旧版设置</Button>
            <Button onClick={runDiagnostics} loading={busy === 'diagnostics'} disabled={busy !== null}><Stethoscope size={13} /> 环境诊断</Button>
          </div>
          <div className="mt-3 space-y-2">
            <div className="flex flex-wrap gap-1.5">
              <Button size="sm" onClick={async () => { await action('clear-finished', () => api.tasksClear('finished'), () => { store.refreshTasks(); setNotice('已清理已结束的任务记录') }) }} disabled={busy !== null}>
                清理已结束任务记录
              </Button>
              <Button size="sm" onClick={() => { store.clearLogs(); setNotice('界面日志已清空') }}>清空界面日志</Button>
            </div>
            <div className="text-[11px] leading-relaxed text-muted">
              设置与任务保存在本地应用数据目录的 SQLite 数据库。配对码、Keystore 密码等敏感值不会写入 SQLite 或设置导出。导入旧版设置前会先预览并校验路径，原值备份到 legacy.migration.backup。
            </div>
          </div>
        </Card>
      </div>

      <div className="mt-4">
        <Card title="AI 适配器（默认关闭，本地接口）" description="仅在你显式开启并点击调用时，向你自己配置的 OpenAI 兼容接口发送提示词。未配置或未开启时保持禁用；应用不会自动发送任何设备、APK、文件或日志。">
          <label className="flex items-center gap-2 text-[12px]">
            <input type="checkbox" checked={aiEnabled} onChange={(e) => setAiEnabled(e.target.checked)} />
            我了解数据将发送到以下 endpoint，并显式启用调用
          </label>
          <div className="mt-2 grid gap-2 md:grid-cols-2">
            <div>
              <label className="label">Endpoint（OpenAI 兼容，如 http://127.0.0.1:11434）</label>
              <input className="input mono" placeholder="http://127.0.0.1:11434" value={aiEndpoint} onChange={(e) => setAiEndpoint(e.target.value)} disabled={!aiEnabled} />
            </div>
            <div>
              <label className="label">Model</label>
              <input className="input mono" placeholder="qwen2.5:7b 或本地模型名" value={aiModel} onChange={(e) => setAiModel(e.target.value)} disabled={!aiEnabled} />
            </div>
          </div>
          <div className="mt-2">
            <label className="label">Prompt（仅本次调用，不持久化）</label>
            <textarea className="input min-h-[72px]" value={aiPrompt} onChange={(e) => setAiPrompt(e.target.value)} disabled={!aiEnabled} placeholder="例如：根据以下错误日志给出排查建议…" />
          </div>
          <Button className="mt-2" variant="primary" disabled={!aiEnabled || busy !== null} loading={aiBusy} onClick={invokeAi}>
            <Bot size={13} /> 调用接口（显式发送）
          </Button>
          {!aiEnabled && <div className="mt-2 text-[11px] text-muted">当前禁用：勾选确认后输入 endpoint 与模型才能调用。</div>}
          {aiError ? <div className="mt-2"><ErrorBlock error={aiError} onDismiss={() => setAiError(null)} /></div> : null}
          {aiResult !== null && (
            <div className="mt-3">
              <div className="mb-1 text-[12px] font-medium">接口响应</div>
              <CodeBlock text={aiResult || '（空响应）'} maxHeight={260} />
            </div>
          )}
        </Card>
      </div>

      {/* Install confirm */}
      <ConfirmDialog
        open={installConfirm !== null}
        title={`安装 / 更新 ${installConfirm ? TOOL_LABELS[installConfirm] || installConfirm : ''}`}
        message={
          <div>
            <p>将调用系统包管理器安装或更新该工具（不隐式提权）。请确认来源与许可，安装过程中应用可能需要数十秒。</p>
            <div className="mt-2 rounded border border-line bg-app p-2 text-[11px] text-muted">{installConfirm ? TOOL_HINTS[installConfirm] : ''}</div>
          </div>
        }
        confirmLabel="开始安装"
        busy={installConfirm ? busy === `install-${installConfirm}` : false}
        onCancel={() => setInstallConfirm(null)}
        onConfirm={() => installConfirm && installTool(installConfirm)}
      />

      {/* Legacy preview / import */}
      <Modal
        open={legacyModalOpen}
        title="旧版设置预览"
        onClose={() => setLegacyModalOpen(false)}
        width={640}
        footer={
          <>
            <Button onClick={() => setLegacyModalOpen(false)} disabled={legacyImporting}>取消</Button>
            <Button variant="primary" loading={legacyImporting} onClick={importLegacy}>确认导入（校验通过项）</Button>
          </>
        }
      >
        {legacyPreview ? (
          <div className="space-y-2 text-[12px]">
            <InfoBanner>来源：macOS UserDefaults 域 com.androidtools.mac；仅导入校验通过的值，配对码不会迁移。</InfoBanner>
            <div className="rounded border border-line bg-app p-2">
              <div className="mb-1 font-medium">将导入（{Object.keys(legacyPreview.imported || {}).length}）</div>
              <pre className="mono max-h-52 overflow-auto whitespace-pre-wrap text-[11px]">{JSON.stringify(legacyPreview.imported, null, 2)}</pre>
            </div>
            {(legacyPreview.skipped || []).length > 0 && (
              <div className="rounded border border-warning/30 bg-warning/10 p-2">
                <div className="mb-1 font-medium text-warning">跳过（{legacyPreview.skipped.length}）</div>
                <pre className="mono max-h-32 overflow-auto whitespace-pre-wrap text-[11px]">{legacyPreview.skipped.join('\n')}</pre>
              </div>
            )}
            <div className="text-[11px] text-muted">{legacyPreview.note}</div>
          </div>
        ) : null}
      </Modal>

      {/* Diagnostics */}
      <Modal
        open={diagOpen}
        title="环境诊断报告"
        onClose={() => setDiagOpen(false)}
        width={720}
        footer={
          <>
            <Button onClick={() => copyToClipboard(JSON.stringify(diagnostics, null, 2))}>复制报告</Button>
            <Button
              onClick={async () => {
                const path = await pickSavePath('保存诊断报告', 'androidtools-diagnostics.json')
                if (path) {
                  try {
                    await action('save-diag', () => api.filesExportText(path, JSON.stringify(diagnostics, null, 2)))
                  } catch {
                    // handled by action
                  }
                }
              }}
            >
              保存为 JSON…
            </Button>
            <Button variant="primary" onClick={() => setDiagOpen(false)}>关闭</Button>
          </>
        }
      >
        {diagnostics ? <CodeBlock text={JSON.stringify(diagnostics, null, 2)} maxHeight={480} copyable={false} /> : null}
      </Modal>
    </div>
  )
}
