export interface AppErrorShape {
  code: string
  message: string
  details?: string
  retryable?: boolean
  actionHint?: string
  taskId?: string
}

export type DeviceState = 'device' | 'offline' | 'unauthorized' | 'unknown'

export interface Device {
  serial: string
  model?: string
  product?: string
  transportId?: string
  state: DeviceState
  lastSeen: string
  stateRaw?: string
}

export interface ToolStatus {
  id: string
  installed: boolean
  executablePath?: string
  version?: string
  source?: string
  issue?: string
}

export interface TaskRecord {
  id: string
  kind: string
  title: string
  status: string
  deviceSerial?: string
  progress?: number
  startedAt?: string
  endedAt?: string
  resultRef?: string
  error?: AppErrorShape
}

export interface TaskEvent {
  id: number
  taskId: string
  seq: number
  level: string
  message: string
  occurredAt: string
}

export interface FileItem {
  name: string
  path: string
  isDirectory: boolean
  isSymlink: boolean
  size?: number
  modifiedAt?: string
}

export interface FileOpResult {
  path: string
  ok: boolean
  message: string
  outputPath?: string
}

export interface PackageInfo {
  packageName: string
  versionName?: string
  versionCode?: string
  label?: string
  isSystem: boolean
  apkPath?: string
}

export interface DeviceInfo {
  serial: string
  model?: string
  manufacturer?: string
  androidVersion?: string
  sdk?: string
  abis?: string
  batteryLevel?: string
  batteryStatus?: string
  memoryTotal?: string
  storage?: string
}

export interface ApkInspect {
  path: string
  size: number
  sha256: string
  entryCount: number
  dexCount: number
  hasManifest: boolean
  packageName?: string
  versionName?: string
  versionCode?: string
  minSdk?: string
  targetSdk?: string
  permissions: string[]
  certsSummary?: string
  warnings: string[]
}

export interface JadxOutcome {
  status: 'success' | 'partial'
  outputDir: string
  message: string
  errorCount?: number
  log: string
}

export interface SignOutcome {
  outputPath: string
  verifyOutput: string
  verified: boolean
}

export interface ApkDiffResult {
  left: string
  right: string
  leftEntries: number
  rightEntries: number
  added: string[]
  removed: string[]
  changed: string[]
  unchangedCount: number
  warnings: string[]
}

export interface SearchMatch {
  file: string
  line: number
  column: number
  preview: string
}

export interface PreviewResult {
  kind: 'text' | 'image' | 'binary' | 'too_large'
  size: number
  truncated: boolean
  content: string
  mime?: string
}

export interface PortDef {
  id: string
  label: string
  dataType: string
}

export interface FieldDef {
  key: string
  label: string
  kind: string
  placeholder?: string
  required: boolean
  options?: string[]
  secret: boolean
}

export interface NodeTypeDef {
  typeId: string
  label: string
  category: string
  description: string
  inputs: PortDef[]
  outputs: PortDef[]
  fields: FieldDef[]
  riskLevel: string
  sideEffect: boolean
  idempotent: boolean
}

export interface TemplateDef {
  id: string
  name: string
  description: string
  inputs: Array<{ key: string; label: string; kind: string; required: boolean; default?: string }>
  nodes: any[]
  edges: any[]
}

export interface ValidationIssue {
  severity: 'error' | 'warning'
  nodeId?: string
  edgeId?: string
  field?: string
  message: string
}

export interface ValidationReport {
  valid: boolean
  errors: ValidationIssue[]
  warnings: ValidationIssue[]
}

export interface Workflow {
  id: string
  schemaVersion: number
  version: number
  name: string
  nodes: any[]
  edges: any[]
  updatedAt: string
}

export interface WorkflowRun {
  id: string
  workflowId: string
  version: number
  state: string
  selectedDevice?: string
  startedAt?: string
  endedAt?: string
  error?: string
}
