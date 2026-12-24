import { invoke } from '@tauri-apps/api/core'
import type {
  ApkDiffResult,
  ApkInspect,
  AppErrorShape,
  Device,
  DeviceInfo,
  FileItem,
  FileOpResult,
  JadxOutcome,
  NodeTypeDef,
  PackageInfo,
  PreviewResult,
  SearchMatch,
  SignOutcome,
  TaskEvent,
  TaskRecord,
  TemplateDef,
  ToolStatus,
  ValidationReport,
  Workflow,
  WorkflowRun,
} from '../types'

export function normalizeError(err: unknown): AppErrorShape {
  if (err && typeof err === 'object') {
    const e = err as any
    if (typeof e.message === 'string' && typeof e.code === 'string') return e
    if (typeof e === 'string') return { code: 'ERROR', message: e }
    if (typeof e.message === 'string') return { code: 'ERROR', message: e.message }
  }
  return { code: 'ERROR', message: String(err) }
}

export function errorText(err: unknown): string {
  const e = normalizeError(err)
  const parts = [`${e.message}${e.code && e.code !== 'ERROR' ? ` [${e.code}]` : ''}`]
  if (e.details) parts.push(e.details)
  if (e.actionHint) parts.push(`建议：${e.actionHint}`)
  return parts.join('\n')
}

export const api = {
  // system
  getStatus: () => invoke<any>('system_get_status'),
  detectTools: () => invoke<ToolStatus[]>('system_detect_tools'),
  installTool: (toolId: string) => invoke<string>('system_install_tool', { toolId }),
  setToolPath: (toolId: string, path: string | null) => invoke<ToolStatus>('system_set_tool_path', { toolId, path }),
  // devices
  listDevices: () => invoke<Device[]>('adb_list_devices'),
  selectDevice: (serial: string | null) => invoke<string | null>('adb_select_device', { serial }),
  pair: (address: string, code: string) => invoke<string>('adb_pair', { address, code }),
  connect: (address: string) => invoke<string>('adb_connect', { address }),
  disconnect: (address: string | null) => invoke<string>('adb_disconnect', { address }),
  serverAction: (action: 'start' | 'stop') => invoke<string>('adb_server_action', { action }),
  deviceInfo: (serial?: string | null) => invoke<DeviceInfo>('adb_device_info', { serial: serial ?? null }),
  reboot: (serial: string | null, mode: string, confirmed: boolean) =>
    invoke<string>('adb_reboot', { serial, mode, confirmed }),
  rootStatus: (serial: string | null, trySu: boolean) =>
    invoke<any>('adb_root_status', { serial, trySu }),
  metrics: (serial?: string | null) => invoke<any>('adb_metrics', { serial: serial ?? null }),
  // apps
  appsList: (serial: string | null, includeSystem: boolean) =>
    invoke<PackageInfo[]>('apps_list', { serial, includeSystem }),
  appsInstall: (serial: string | null, apk: string) => invoke<string>('apps_install', { serial, apk }),
  appsInstallMultiple: (serial: string | null, apks: string[]) =>
    invoke<string>('apps_install_multiple', { serial, apks }),
  appsUninstall: (serial: string | null, pkg: string, confirmed: boolean) =>
    invoke<string>('apps_uninstall', { serial, package: pkg, confirmed }),
  appsExtract: (serial: string | null, pkg: string, outputDir: string) =>
    invoke<FileOpResult[]>('apps_extract', { serial, package: pkg, outputDir }),
  appsLaunch: (serial: string | null, pkg: string) => invoke<string>('apps_launch', { serial, package: pkg }),
  appsForceStop: (serial: string | null, pkg: string) =>
    invoke<string>('apps_force_stop', { serial, package: pkg }),
  appsClearData: (serial: string | null, pkg: string, confirmed: boolean) =>
    invoke<string>('apps_clear_data', { serial, package: pkg, confirmed }),
  appsPackageInfo: (serial: string | null, pkg: string) =>
    invoke<Record<string, any>>('apps_package_info', { serial, package: pkg }),
  appsSetEnabled: (serial: string | null, pkg: string, enabled: boolean, confirmed: boolean) =>
    invoke<string>('apps_set_enabled', { serial, package: pkg, enabled, confirmed }),
  // apk
  apkImport: (path: string) => invoke<ApkInspect>('apk_import', { path }),
  apkAnalyze: (path: string) => invoke<ApkInspect>('apk_analyze', { path }),
  apkJadx: (apk: string, outputDir: string) => invoke<JadxOutcome>('apk_jadx', { apk, outputDir }),
  apkDecode: (apk: string, outputDir: string) => invoke<string>('apk_decode', { apk, outputDir }),
  apkBuild: (projectDir: string, outputApk: string) =>
    invoke<string>('apk_build', { projectDir, outputApk }),
  apkAlign: (inputApk: string, outputApk: string) =>
    invoke<string>('apk_align', { inputApk, outputApk }),
  apkSign: (params: {
    inputApk: string
    keystore: string
    alias: string
    keystorePassword: string
    keyPassword?: string
    outputApk: string
  }) => invoke<SignOutcome>('apk_sign', params),
  apkVerify: (apk: string) => invoke<string>('apk_verify', { apk }),
  apkDiff: (left: string, right: string) => invoke<ApkDiffResult>('apk_diff', { left, right }),
  apkSearch: (workspace: string, query: string, regex: boolean) =>
    invoke<SearchMatch[]>('apk_search', { workspace, query, regex }),
  apkPreview: (path: string) => invoke<PreviewResult>('apk_preview', { path }),
  apkListDir: (path: string) => invoke<FileItem[]>('apk_list_dir', { path }),
  apkRecent: (limit = 20) => invoke<{ items: any[] }>('apk_recent', { limit }),
  // files
  filesListLocal: (path: string) => invoke<FileItem[]>('files_list_local', { path }),
  filesListRemote: (serial: string | null, path: string) =>
    invoke<FileItem[]>('files_list_remote', { serial, path }),
  filesPush: (
    serial: string | null,
    localPaths: string[],
    remoteDir: string,
    conflict: string,
  ) => invoke<FileOpResult[]>('files_push', { serial, localPaths, remoteDir, conflict }),
  filesPull: (
    serial: string | null,
    remotePaths: string[],
    localDir: string,
    conflict: string,
  ) => invoke<FileOpResult[]>('files_pull', { serial, remotePaths, localDir, conflict }),
  filesMkdir: (serial: string | null, side: string, parent: string, name: string) =>
    invoke<string>('files_mkdir', { serial, side, parent, name }),
  filesRename: (serial: string | null, side: string, path: string, newName: string) =>
    invoke<string>('files_rename', { serial, side, path, newName }),
  filesDelete: (serial: string | null, side: string, paths: string[], confirmed: boolean) =>
    invoke<FileOpResult[]>('files_delete', { serial, side, paths, confirmed }),
  filesPreview: (path: string) => invoke<PreviewResult>('files_preview', { path }),
  filesAddFavorite: (serial: string | null, path: string, side: string, label: string) =>
    invoke<void>('files_add_favorite', { serial, path, side, label }),
  filesListFavorites: () => invoke<any[]>('files_list_favorites'),
  filesRemoveFavorite: (id: number) => invoke<void>('files_remove_favorite', { id }),
  filesRecent: (limit = 20) => invoke<any[]>('files_recent', { limit }),
  filesExportText: (path: string, content: string) =>
    invoke<string>('files_export_text', { path, content }),
  // media
  mediaScreenshot: (serial: string | null, destDir: string) =>
    invoke<FileOpResult>('media_screenshot', { serial, destDir }),
  mediaLatestScreenshots: (serial: string | null, remoteDir: string, count: number, destDir: string) =>
    invoke<FileOpResult[]>('media_latest_screenshots', { serial, remoteDir, count, destDir }),
  mediaRecord: (serial: string | null, destDir: string, durationSec: number, bitrate: number) =>
    invoke<FileOpResult>('media_record', { serial, destDir, durationSec, bitrate }),
  mediaScrcpyStart: (serial: string | null, args: string[]) =>
    invoke<string>('media_scrcpy_start', { serial, args }),
  mediaScrcpyStop: () => invoke<string>('media_scrcpy_stop'),
  mediaOcr: (imagePath: string) => invoke<string>('media_ocr', { imagePath }),
  mediaHistory: (limit = 50) => invoke<any[]>('media_history', { limit }),
  mediaSavePng: (dataUrl: string, outputPath: string) =>
    invoke<string>('media_save_png', { dataUrl, outputPath }),
  // terminal
  terminalOpen: (serial: string | null, rows: number, cols: number) =>
    invoke<string>('terminal_open', { serial, rows, cols }),
  terminalSendInput: (sessionId: string, data: string) =>
    invoke<void>('terminal_send_input', { sessionId, data }),
  terminalResize: (sessionId: string, rows: number, cols: number) =>
    invoke<void>('terminal_resize', { sessionId, rows, cols }),
  terminalClose: (sessionId: string) => invoke<void>('terminal_close', { sessionId }),
  terminalLogcatStart: (serial: string | null) =>
    invoke<string>('terminal_logcat_start', { serial }),
  terminalLogcatStop: (sessionId: string) => invoke<void>('terminal_logcat_stop', { sessionId }),
  terminalRunPreset: (serial: string | null, presetId: string, arg?: string) =>
    invoke<any>('terminal_run_preset', { serial, presetId, arg: arg ?? null }),
  // tasks
  tasksList: (limit = 100, state?: string) =>
    invoke<TaskRecord[]>('tasks_list', { limit, state: state ?? null }),
  tasksGet: (taskId: string) =>
    invoke<{ task: TaskRecord; events: TaskEvent[] }>('tasks_get', { taskId }),
  tasksCancel: (taskId: string) => invoke<string>('tasks_cancel', { taskId }),
  tasksRetry: (taskId: string) => invoke<string>('tasks_retry', { taskId }),
  tasksExportLog: (taskId: string, outputPath?: string) =>
    invoke<string>('tasks_export_log', { taskId, outputPath: outputPath ?? null }),
  tasksClear: (state?: string) => invoke<string>('tasks_clear', { state: state ?? null }),
  // workflow
  workflowCatalog: () =>
    invoke<{ nodeTypes: NodeTypeDef[]; templates: TemplateDef[]; schemaVersion: number }>(
      'workflow_catalog',
    ),
  workflowList: () => invoke<Workflow[]>('workflow_list'),
  workflowGet: (id: string) => invoke<Workflow>('workflow_get', { id }),
  workflowSave: (params: {
    id?: string | null
    name: string
    nodes: any[]
    edges: any[]
    schemaVersion?: number
  }) => invoke<Workflow>('workflow_save', params),
  workflowDelete: (id: string) => invoke<void>('workflow_delete', { id }),
  workflowValidate: (nodes: any[], edges: any[]) =>
    invoke<ValidationReport>('workflow_validate', { nodes, edges }),
  workflowDryRun: (nodes: any[], edges: any[], selectedDevice?: string | null) =>
    invoke<any>('workflow_dry_run', {
      nodes,
      edges,
      selectedDevice: selectedDevice ?? null,
    }),
  workflowRun: (params: {
    workflowId?: string | null
    name?: string | null
    nodes: any[]
    edges: any[]
    inputs: any
    selectedDevice?: string | null
  }) => invoke<string>('workflow_run', params),
  workflowPause: (runId: string) => invoke<string>('workflow_pause', { runId }),
  workflowResume: (runId: string) => invoke<string>('workflow_resume', { runId }),
  workflowCancel: (runId: string) => invoke<string>('workflow_cancel', { runId }),
  workflowApprove: (runId: string, nodeId: string, approved: boolean) =>
    invoke<string>('workflow_approve', { runId, nodeId, approved }),
  workflowHistory: (workflowId?: string | null, limit = 50) =>
    invoke<WorkflowRun[]>('workflow_history', { workflowId: workflowId ?? null, limit }),
  workflowRunDetail: (runId: string) => invoke<any>('workflow_run_detail', { runId }),
  workflowImport: (params: { jsonText?: string; document?: any }) =>
    invoke<any>('workflow_import', params),
  workflowExport: (workflowId: string) => invoke<string>('workflow_export', { workflowId }),
  workflowRecover: (runId: string, confirmNonIdempotent?: boolean) =>
    invoke<string>('workflow_recover', {
      runId,
      confirmNonIdempotent: confirmNonIdempotent ?? null,
    }),
  // settings
  settingsGet: () => invoke<Record<string, any>>('settings_get'),
  settingsUpdate: (patch: Record<string, any>) =>
    invoke<Record<string, any>>('settings_update', { patch }),
  settingsExport: () => invoke<string>('settings_export'),
  settingsDiagnostics: () => invoke<any>('settings_diagnostics'),
  settingsImportLegacy: (dryRun: boolean) =>
    invoke<any>('settings_import_legacy', { dryRun }),
  settingsAiInvoke: (endpoint: string, model: string, prompt: string) =>
    invoke<{ content: string; endpoint: string; model: string; raw: any }>('settings_ai_invoke', { endpoint, model, prompt }),
}
