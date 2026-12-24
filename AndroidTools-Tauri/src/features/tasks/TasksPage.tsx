import React, { createContext, useCallback, useContext, useEffect, useMemo, useRef, useState } from 'react'
import {
  Background,
  Controls,
  Handle,
  MiniMap,
  Position,
  ReactFlow,
  ReactFlowProvider,
  addEdge,
  useEdgesState,
  useNodesState,
  useReactFlow,
  type Connection,
  type Edge,
  type Node,
} from '@xyflow/react'
import '@xyflow/react/dist/style.css'
import {
  AlertTriangle,
  CheckCircle2,
  Copy,
  Download,
  FileCode2,
  FolderOpen,
  History,
  Layers,
  Pause,
  Play,
  Plus,
  Redo2,
  Save,
  Search,
  Square,
  Trash2,
  Undo2,
  Upload,
  XCircle,
} from 'lucide-react'
import { useAppStore } from '../../stores/appStore'
import { api, errorText, normalizeError } from '../../lib/api'
import { emitBus, onBus } from '../../lib/bus'
import { pickFile, pickSavePath } from '../../lib/dialogs'
import { cls } from '../../lib/format'
import { portCompatible } from '../../lib/workflowGraph'
import type { FieldDef, NodeTypeDef, TemplateDef, ValidationReport, Workflow, WorkflowRun } from '../../types'
import { Button, Card, CodeBlock, ConfirmDialog, EmptyState, ErrorBlock, InfoBanner, Modal, StatusBadge } from '../../components/ui'

type WfNode = Node<Record<string, any>>
type WfEdge = Edge

interface WfContextValue {
  catalog: Record<string, NodeTypeDef>
  statuses: Record<string, { status: string; output?: any; error?: any; attempt?: number }>
  errorNodeIds: Set<string>
}

const WfContext = createContext<WfContextValue>({ catalog: {}, statuses: {}, errorNodeIds: new Set() })

function defaultData(def: NodeTypeDef): Record<string, any> {
  const data: Record<string, any> = { label: def.label }
  for (const f of def.fields) {
    if (f.kind === 'select') data[f.key] = f.options?.[0] ?? ''
    else if (f.kind === 'boolean') data[f.key] = false
    else if (f.kind === 'number') {
      if (f.key === 'ms') data[f.key] = 1000
      else if (f.key === 'maxIterations') data[f.key] = 100
      else if (f.key === 'timeoutSec') data[f.key] = 300
      else if (f.key === 'durationSec') data[f.key] = 10
      else data[f.key] = 0
    } else data[f.key] = ''
  }
  return data
}

function NodeCard({ id, data, type, selected }: { id: string; data: any; type: string; selected?: boolean }) {
  const ctx = useContext(WfContext)
  const def = ctx.catalog[type]
  const status = ctx.statuses[id]
  const hasError = ctx.errorNodeIds.has(id)
  const label = (data as any)?.label || def?.label || type
  const risk = def?.riskLevel || 'low'
  const hasBranch = def?.outputs.some((o) => ['true', 'false', 'item', 'done', 'case1', 'default'].includes(o.id))
  return (
    <div
      className={cls(
        'min-w-[168px] rounded-lg border-2 bg-panel px-2.5 py-1.5 text-[12px] shadow-sm transition-shadow',
        selected ? 'border-primary shadow-md' : hasError ? 'border-danger' : risk === 'high' ? 'border-danger/50' : risk === 'medium' ? 'border-warning/50' : 'border-line',
      )}
      style={{ width: hasBranch ? 190 : 172 }}
    >
      {def?.inputs.map((port, i) => (
        <Handle
          key={port.id}
          type="target"
          position={Position.Left}
          id={port.id}
          title={`${port.label} (${port.dataType})`}
          style={{ top: `${((i + 1) / (def.inputs.length + 1)) * 100}%` }}
        />
      ))}
      {def?.outputs.map((port, i) => (
        <Handle
          key={port.id}
          type="source"
          position={Position.Right}
          id={port.id}
          title={`${port.label} (${port.dataType})`}
          style={{ top: `${((i + 1) / (def.outputs.length + 1)) * 100}%`, background: port.id === 'item' ? '#b56804' : undefined }}
        />
      ))}
      <div className="flex items-center justify-between gap-1">
        <span className="truncate font-medium">{label}</span>
        {risk !== 'low' && <span className={cls('rounded px-1 text-[9px] uppercase', risk === 'high' ? 'bg-danger/15 text-danger' : 'bg-warning/15 text-warning')}>{risk}</span>}
      </div>
      <div className="mt-0.5 flex items-center justify-between gap-1">
        <span className="mono truncate text-[10px] text-muted">{type}</span>
        {status && <StatusBadge status={status.status} />}
      </div>
      {hasBranch && (
        <div className="mt-1 flex justify-between text-[9px] text-muted">
          <span>{def.inputs.map((p) => p.id).join('/')} ←</span>
          <span>→ {def.outputs.map((p) => p.id).join('/')}</span>
        </div>
      )}
    </div>
  )
}

export default function TasksPage() {
  return (
    <ReactFlowProvider>
      <WorkflowEditor />
    </ReactFlowProvider>
  )
}

function WorkflowEditor() {
  const store = useAppStore()
  const rf = useReactFlow()
  const [catalogList, setCatalogList] = useState<NodeTypeDef[]>([])
  const [templates, setTemplates] = useState<TemplateDef[]>([])
  const [saved, setSaved] = useState<Workflow[]>([])
  const [nodes, setNodes, onNodesChange] = useNodesState<WfNode>([])
  const [edges, setEdges, onEdgesChange] = useEdgesState<WfEdge>([])
  const [wfId, setWfId] = useState<string | null>(null)
  const [name, setName] = useState('未命名工作流')
  const [templateInputs, setTemplateInputs] = useState<TemplateDef['inputs']>([])
  const [inputs, setInputs] = useState<Record<string, string>>({})
  const [selectedNodeId, setSelectedNodeId] = useState<string | null>(null)
  const [selectedEdgeId, setSelectedEdgeId] = useState<string | null>(null)
  const [paletteQuery, setPaletteQuery] = useState('')
  const [validation, setValidation] = useState<ValidationReport | null>(null)
  const [dryRun, setDryRun] = useState<any | null>(null)
  const [bottomTab, setBottomTab] = useState<'logs' | 'validate' | 'dryrun' | 'variables'>('logs')
  const [runId, setRunId] = useState<string | null>(null)
  const runIdRef = useRef<string | null>(null)
  const [runState, setRunState] = useState<string>('idle')
  const [nodeStatuses, setNodeStatuses] = useState<Record<string, { status: string; output?: any; error?: any; attempt?: number }>>({})
  const [runLogs, setRunLogs] = useState<string[]>([])
  const [approvals, setApprovals] = useState<Record<string, string>>({})
  const [history, setHistory] = useState<WorkflowRun[]>([])
  const [historyOpen, setHistoryOpen] = useState(false)
  const [historyDetail, setHistoryDetail] = useState<any | null>(null)
  const [recoverTarget, setRecoverTarget] = useState<{ runId: string; needsConfirm: boolean } | null>(null)
  const [busy, setBusy] = useState<string | null>(null)
  const [error, setError] = useState<unknown>(null)
  const [notice, setNotice] = useState<string | null>(null)
  const [runModalOpen, setRunModalOpen] = useState(false)
  const [saveAsOpen, setSaveAsOpen] = useState(false)
  const [saveAsName, setSaveAsName] = useState('')
  const [importReport, setImportReport] = useState<ValidationReport | null>(null)
  const [draftBanner, setDraftBanner] = useState(false)
  const undoStack = useRef<Array<{ nodes: WfNode[]; edges: WfEdge[] }>>([])
  const redoStack = useRef<Array<{ nodes: WfNode[]; edges: WfEdge[] }>>([])
  const idCounter = useRef(1)
  const logEndRef = useRef<HTMLDivElement>(null)
  const initialised = useRef(false)

  const catalog = useMemo(() => Object.fromEntries(catalogList.map((d) => [d.typeId, d])) as Record<string, NodeTypeDef>, [catalogList])
  const nodeTypes = useMemo(() => {
    const map: Record<string, any> = {}
    for (const def of catalogList) map[def.typeId] = NodeCard
    return map
  }, [catalogList])

  const errorNodeIds = useMemo(() => {
    const s = new Set<string>()
    validation?.errors.forEach((e) => e.nodeId && s.add(e.nodeId))
    return s
  }, [validation])
  const errorEdgeIds = useMemo(() => new Set(validation?.errors.map((e) => e.edgeId).filter(Boolean) as string[]), [validation])

  const reloadSaved = async () => {
    try {
      setSaved(await api.workflowList())
    } catch (e) {
      setError(e)
    }
  }

  useEffect(() => {
    ;(async () => {
      try {
        const cat = await api.workflowCatalog()
        setCatalogList(cat.nodeTypes)
        setTemplates(cat.templates)
        await reloadSaved()
      } catch (e) {
        setError(e)
      }
    })()
    try {
      const raw = localStorage.getItem('androidtools.workflow.draft')
      if (raw) {
        const draft = JSON.parse(raw)
        if (Array.isArray(draft.nodes) && draft.nodes.length > 0) {
          setNodes(draft.nodes)
          setEdges(draft.edges || [])
          if (draft.name) setName(draft.name)
          setDraftBanner(true)
        }
      }
    } catch {
      // ignore corrupt local draft
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [])

  useEffect(() => {
    initialised.current = true
  }, [])

  useEffect(() => {
    if (!initialised.current) return
    const timer = setTimeout(() => {
      try {
        localStorage.setItem('androidtools.workflow.draft', JSON.stringify({ name, nodes, edges, savedAt: Date.now() }))
      } catch {
        // ignore storage quota errors
      }
    }, 600)
    return () => clearTimeout(timer)
  }, [name, nodes, edges])

  const pushUndo = useCallback(() => {
    undoStack.current.push({ nodes: JSON.parse(JSON.stringify(nodes)), edges: JSON.parse(JSON.stringify(edges)) })
    if (undoStack.current.length > 40) undoStack.current.shift()
    redoStack.current = []
  }, [nodes, edges])

  const undo = () => {
    const prev = undoStack.current.pop()
    if (!prev) return
    redoStack.current.push({ nodes: JSON.parse(JSON.stringify(nodes)), edges: JSON.parse(JSON.stringify(edges)) })
    setNodes(prev.nodes)
    setEdges(prev.edges)
    setValidation(null)
  }
  const redo = () => {
    const next = redoStack.current.pop()
    if (!next) return
    undoStack.current.push({ nodes: JSON.parse(JSON.stringify(nodes)), edges: JSON.parse(JSON.stringify(edges)) })
    setNodes(next.nodes)
    setEdges(next.edges)
    setValidation(null)
  }

  // Event bus from Rust engine
  useEffect(() => {
    const offNode = onBus('workflow.node.changed', (p) => {
      if (!p || p.runId !== runIdRef.current) return
      const status = p.status as string
      setNodeStatuses((prev) => ({
        ...prev,
        [p.nodeId]: { status, output: p.output, error: p.error, attempt: p.attempt },
      }))
      const t = new Date().toLocaleTimeString()
      let line = `[${t}] ${p.nodeId} → ${status}`
      if (p.attempt && p.attempt > 1) line += ` (attempt ${p.attempt})`
      if (p.error?.message) line += ` · ${p.error.message}`
      if (status === 'waiting_approval') line += ` · ${p.output?.message || '等待审批'}`
      setRunLogs((prev) => [...prev, line].slice(-500))
      if (status === 'waiting_approval') {
        setApprovals((prev) => ({ ...prev, [p.nodeId]: p.output?.message || '该节点需要人工批准后才能继续' }))
      } else {
        setApprovals((prev) => {
          if (!(p.nodeId in prev)) return prev
          const next = { ...prev }
          delete next[p.nodeId]
          return next
        })
      }
    })
    const offRun = onBus('workflow.run.changed', (p) => {
      if (!p || p.runId !== runIdRef.current) return
      setRunState(p.state)
      if (p.state !== 'paused' && p.state !== 'pausing') {
        setRunLogs((prev) => [...prev, `[${new Date().toLocaleTimeString()}] 运行状态：${p.state}${p.error?.message ? ` · ${p.error.message}` : ''}`].slice(-500))
      }
      if (['success', 'failed', 'cancelled', 'partial'].includes(p.state)) {
        store.refreshTasks()
        reloadSaved()
        api.workflowRunDetail(p.runId).then(setHistoryDetail).catch(() => undefined)
      }
    })
    return () => {
      offNode()
      offRun()
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [])

  useEffect(() => {
    logEndRef.current?.scrollIntoView({ block: 'end' })
  }, [runLogs.length, bottomTab])

  const addNode = (typeId: string, pos?: { x: number; y: number }) => {
    const def = catalog[typeId]
    if (!def) {
      store.notify('warning', `不支持的节点类型：${typeId}`)
      return
    }
    pushUndo()
    const id = `n${Date.now().toString(36)}${idCounter.current++}`
    const count = nodes.length
    const position = pos || { x: 120 + (count % 4) * 200, y: 80 + Math.floor(count / 4) * 120 }
    const node: WfNode = { id, type: typeId, position, data: defaultData(def) }
    setNodes((prev) => [...prev, node])
    setSelectedNodeId(id)
    setValidation(null)
  }

  const loadGraph = (n: any[], e: any[], nextName: string, nextId: string | null, tplInputs?: TemplateDef['inputs']) => {
    const clonedNodes = JSON.parse(JSON.stringify(n || [])) as WfNode[]
    const clonedEdges = JSON.parse(JSON.stringify(e || [])) as WfEdge[]
    undoStack.current = []
    redoStack.current = []
    setNodes(clonedNodes)
    setEdges(clonedEdges)
    setName(nextName)
    setWfId(nextId)
    setTemplateInputs(tplInputs || [])
    setInputs(Object.fromEntries((tplInputs || []).map((i) => [i.key, i.default ?? ''])))
    setSelectedNodeId(null)
    setValidation(null)
    setDryRun(null)
    setRunLogs([])
    setNodeStatuses({})
    setRunId(null)
    runIdRef.current = null
    setRunState('idle')
    setApprovals({})
    setError(null)
    setNotice(null)
  }

  const newWorkflow = () => {
    const startNode: WfNode = { id: 'start', type: 'start', position: { x: 80, y: 140 }, data: { label: 'Start', inputs: '{}' } }
    const endNode: WfNode = { id: 'end', type: 'end', position: { x: 520, y: 140 }, data: { label: 'End' } }
    loadGraph([startNode, endNode], [], '未命名工作流', null, [])
  }

  const openSaved = async (id: string) => {
    await action('open', async () => {
      const wf = await api.workflowGet(id)
      loadGraph(wf.nodes, wf.edges, wf.name, wf.id, [])
      setNotice(`已打开工作流：${wf.name} (v${wf.version})`)
    })
  }

  const applyTemplate = (tpl: TemplateDef) => {
    loadGraph(tpl.nodes, tpl.edges, tpl.name, null, tpl.inputs)
    setNotice(`已载入模板：${tpl.name}（尚未保存，运行前需补齐输入）`)
  }

  const action = async (label: string, fn: () => Promise<any>, onOk?: (res: any) => void) => {
    setBusy(label)
    setError(null)
    try {
      const res = await fn()
      onOk?.(res)
      return res
    } catch (e) {
      setError(e)
      return null
    } finally {
      setBusy(null)
    }
  }

  const onConnect = (connection: Connection) => {
    if (!connection.source || !connection.target) return
    const sourceNode = nodes.find((n) => n.id === connection.source)
    const targetNode = nodes.find((n) => n.id === connection.target)
    if (!sourceNode || !targetNode) return
    const sourceDef = catalog[sourceNode.type!]
    const targetDef = catalog[targetNode.type!]
    if (!sourceDef || !targetDef) return
    // Resolve ports according to backend rules.
    const sh = connection.sourceHandle || (sourceDef.outputs.length === 1 ? sourceDef.outputs[0].id : undefined)
    const shPort = sourceDef.outputs.find((p) => p.id === sh)
    if (!shPort) {
      store.notify('warning', '连接被拒绝：请从有效输出端口拖出连接。')
      return
    }
    let th = connection.targetHandle || undefined
    let thPort = targetDef.inputs.find((p) => p.id === th)
    if (!thPort && targetDef.inputs.length === 1 && (!th || th === 'in' || th === 'out' || th === 'a')) {
      thPort = targetDef.inputs[0]
      th = thPort.id
    }
    if (!thPort) {
      store.notify('warning', '连接被拒绝：请连接到有效输入端口（Loop 需明确连接 in 或 next）。')
      return
    }
    if (!portCompatible(shPort.dataType, thPort.dataType)) {
      store.notify('warning', `连接被拒绝：端口类型不兼容 ${sourceNode.type}.${shPort.id} (${shPort.dataType}) → ${targetNode.type}.${thPort.id} (${thPort.dataType})`)
      return
    }
    // Cycle prevention: a cycle is only valid when it closes into a Loop node's `next` port.
    const adjacency = new Map<string, string[]>()
    for (const e of edges) {
      if (!adjacency.has(e.source)) adjacency.set(e.source, [])
      adjacency.get(e.source)!.push(e.target)
    }
    const canReach = (from: string, to: string): boolean => {
      const seen = new Set<string>()
      const stack = [from]
      while (stack.length) {
        const cur = stack.pop()!
        if (cur === to) return true
        if (seen.has(cur)) continue
        seen.add(cur)
        for (const next of adjacency.get(cur) || []) stack.push(next)
      }
      return false
    }
    if (canReach(connection.target, connection.source)) {
      const allowed = targetNode.type === 'loop' && thPort.id === 'next' && sh !== 'item'
      if (!allowed) {
        store.notify('warning', '连接被拒绝：会形成非法循环；仅 Loop 节点的 next 回边允许成环（且不能从 item 端口回连）。')
        return
      }
    }
    pushUndo()
    setEdges((eds) =>
      addEdge(
        {
          ...connection,
          sourceHandle: shPort.id,
          targetHandle: thPort!.id,
          id: `e_${connection.source}_${shPort.id}_${connection.target}_${thPort!.id}_${Date.now().toString(36)}`,
          animated: true,
          style: { stroke: errorEdgeIds.has('') ? '#d92d20' : '#2869e6', strokeWidth: 1.6 },
        },
        eds,
      ),
    )
    setValidation(null)
  }

  const isValidConnection = (conn: Connection | Edge) => {
    // Let onConnect produce detailed rejection toasts; allow UI to attempt so user sees the reason.
    return conn.source !== conn.target || !!catalog[nodes.find((n) => n.id === conn.source)?.type || '']?.typeId
  }

  const updateNodeData = (nodeId: string, patch: Record<string, any>) => {
    setNodes((prev) => prev.map((n) => (n.id === nodeId ? { ...n, data: { ...n.data, ...patch } } : n)))
    setValidation(null)
  }

  const deleteSelectedNode = () => {
    if (!selectedNodeId) return
    pushUndo()
    setNodes((prev) => prev.filter((n) => n.id !== selectedNodeId))
    setEdges((prev) => prev.filter((e) => e.source !== selectedNodeId && e.target !== selectedNodeId))
    setSelectedNodeId(null)
    setValidation(null)
  }

  const duplicateSelectedNode = () => {
    const source = nodes.find((n) => n.id === selectedNodeId)
    if (!source) return
    pushUndo()
    const id = `n${Date.now().toString(36)}${idCounter.current++}`
    const copy: WfNode = {
      id,
      type: source.type,
      position: { x: source.position.x + 40, y: source.position.y + 50 },
      data: JSON.parse(JSON.stringify(source.data)),
    }
    setNodes((prev) => [...prev, copy])
    setSelectedNodeId(id)
    setValidation(null)
  }

  const onDrop = (e: React.DragEvent) => {
    e.preventDefault()
    const typeId = e.dataTransfer.getData('application/reactflow')
    if (!typeId) return
    const pos = rf.screenToFlowPosition({ x: e.clientX, y: e.clientY })
    addNode(typeId, pos)
  }

  const runValidate = async () => {
    const report = await action('validate', () => api.workflowValidate(nodes, edges), (r: ValidationReport) => {
      setValidation(r)
      setBottomTab('validate')
    })
    return report as ValidationReport | null
  }

  const runDryRun = async () => {
    const report = await action('dryrun', () => api.workflowDryRun(nodes, edges, store.selectedDevice), (r) => {
      setDryRun(r)
      setValidation(r.report)
      setBottomTab('dryrun')
    })
    return report
  }

  const save = async (asNew = false) => {
    if (!name.trim()) {
      setError({ code: 'INVALID_INPUT', message: '工作流名称不能为空。' })
      return
    }
    await action('save', () =>
      api.workflowSave({
        id: asNew ? undefined : wfId,
        name: name.trim(),
        nodes,
        edges,
        schemaVersion: 1,
      }),
    (wf: Workflow) => {
      setWfId(wf.id)
      setNotice(`已保存：${wf.name} (v${wf.version})；敏感字段未写入数据库`)
      reloadSaved()
    })
  }

  const loadWorkflowFile = async () => {
    const path = await pickFile('导入工作流 JSON', [{ name: 'JSON', extensions: ['json'] }])
    if (!path) return
    await action('import', async () => {
      const preview = await api.apkPreview(path)
      if (preview.kind !== 'text') throw { code: 'IMPORT_FAILED', message: '工作流文件不是文本 JSON 或过大。' }
      const doc = JSON.parse(preview.content)
      const res = await api.workflowImport({ document: doc })
      loadGraph(res.nodes, res.edges, res.name, null, [])
      setValidation(res.report)
      setImportReport(res.report)
      setBottomTab('validate')
      setNotice('已导入工作流定义（不会自动运行）；请检查校验结果。')
      return res
    })
  }

  const exportWorkflowFile = async () => {
    const path = await pickSavePath('导出工作流 JSON', `${name.replace(/[^\w一-龥-]+/g, '_') || 'workflow'}.json`)
    if (!path) return
    await action('export', async () => {
      let content: string
      if (wfId) {
        content = await api.workflowExport(wfId)
      } else {
        content = JSON.stringify({ format: 'androidtools-workflow', schemaVersion: 1, name, nodes, edges, exportedAt: new Date().toISOString() }, null, 2)
      }
      const savedPath = await api.filesExportText(path, content)
      setNotice(`已导出工作流（不含秘密值）：${savedPath}`)
      return savedPath
    })
  }

  const openRunModal = async () => {
    if (validation && !validation.valid) {
      setBottomTab('validate')
      store.notify('warning', '当前图存在校验错误，请先修正后再运行。')
      return
    }
    if (!validation) {
      const report = await runValidate()
      if (!report?.valid) {
        store.notify('warning', '校验未通过，已阻止运行。')
        return
      }
    }
    if (selectedNodeId && catalog[nodes.find((n) => n.id === selectedNodeId)?.type || '']) {
      // Keep inspector selection; no-op.
    }
    setRunModalOpen(true)
  }

  const startRun = async () => {
    let parsedInputs: Record<string, any> = {}
    if (templateInputs.length > 0) {
      for (const field of templateInputs) {
        const value = inputs[field.key] ?? ''
        if (field.required && !value.trim()) {
          setError({ code: 'INVALID_INPUT', message: `请填写运行输入：${field.label}` })
          return
        }
        if (field.kind === 'json') {
          try {
            parsedInputs[field.key] = value.trim() ? JSON.parse(value) : []
          } catch (e: any) {
            setError({ code: 'INVALID_INPUT', message: `输入 ${field.key} 不是有效 JSON：${e.message}` })
            return
          }
        } else if (field.kind === 'number') {
          parsedInputs[field.key] = Number(value)
        } else {
          parsedInputs[field.key] = value
        }
      }
    }
    const report = await api.workflowValidate(nodes, edges)
    setValidation(report)
    if (!report.valid) {
      setRunModalOpen(false)
      setBottomTab('validate')
      setError({ code: 'INVALID_WORKFLOW', message: '工作流校验失败，已阻止运行。', details: report.errors.map((e) => e.message).join('\n') })
      return
    }
    await action('run', () =>
      api.workflowRun({
        workflowId: wfId,
        name,
        nodes,
        edges,
        inputs: parsedInputs,
        selectedDevice: store.selectedDevice,
      }),
    (id: string) => {
      runIdRef.current = id
      setRunId(id)
      setRunState('running')
      setNodeStatuses({})
      setApprovals({})
      setRunLogs([`[${new Date().toLocaleTimeString()}] 已创建运行 ${id}，等待 backend 事件…`])
      setBottomTab('logs')
      setRunModalOpen(false)
      // Clear password-like inputs after launching; they are not persisted anywhere.
      setInputs((prev) => Object.fromEntries(Object.entries(prev).map(([k, v]) => [/password|secret|code/i.test(k) ? k : k, /password|secret|code/i.test(k) ? '' : v])))
      store.refreshTasks()
    })
  }

  const control = async (label: string, fn: () => Promise<string>) => {
    await action(label, fn, (msg) => setNotice(String(msg)))
  }

  const approve = async (nodeId: string, approved: boolean) => {
    if (!runId) return
    await action('approve', () => api.workflowApprove(runId, nodeId, approved), (msg) => setNotice(String(msg)))
  }

  const loadHistory = async () => {
    await action('history', () => api.workflowHistory(wfId, 50), (list: WorkflowRun[]) => {
      setHistory(list)
      setHistoryOpen(true)
    })
  }

  const showHistoryDetail = async (id: string) => {
    await action('history-detail', () => api.workflowRunDetail(id), (detail) => setHistoryDetail(detail))
  }

  const recover = async (target: { runId: string; needsConfirm: boolean }, confirm = false) => {
    await action('recover', () => api.workflowRecover(target.runId, confirm), (newId: string) => {
      runIdRef.current = newId
      setRunId(newId)
      setRunState('running')
      setNodeStatuses({})
      setRunLogs([`[${new Date().toLocaleTimeString()}] 恢复运行创建新运行 ${newId}（已完成节点不重跑）`])
      setBottomTab('logs')
      setRecoverTarget(null)
      setHistoryOpen(false)
      setHistoryDetail(null)
      store.refreshTasks()
    })
  }

  const attemptRecover = async (id: string) => {
    setBusy('recover')
    setError(null)
    try {
      const newId = await api.workflowRecover(id, false)
      runIdRef.current = newId
      setRunId(newId)
      setRunState('running')
      setNodeStatuses({})
      setRunLogs([`[${new Date().toLocaleTimeString()}] 恢复运行创建新运行 ${newId}`])
      setBottomTab('logs')
      setHistoryOpen(false)
      setHistoryDetail(null)
    } catch (e) {
      const shaped = normalizeError(e)
      if (shaped.code === 'RECOVERY_CONFIRMATION_REQUIRED') {
        setRecoverTarget({ runId: id, needsConfirm: true })
      } else {
        setError(e)
      }
    } finally {
      setBusy(null)
    }
  }

  const selectedNode = nodes.find((n) => n.id === selectedNodeId) || null
  const selectedDef = selectedNode ? catalog[selectedNode.type!] : null
  const selectedEdge = edges.find((e) => e.id === selectedEdgeId) || null

  const filteredPalette = useMemo(() => {
    const q = paletteQuery.trim().toLowerCase()
    return catalogList.filter((d) => !q || d.label.toLowerCase().includes(q) || d.typeId.toLowerCase().includes(q) || d.category.toLowerCase().includes(q))
  }, [catalogList, paletteQuery])
  const categories = useMemo(() => {
    const map = new Map<string, NodeTypeDef[]>()
    for (const d of filteredPalette) {
      if (!map.has(d.category)) map.set(d.category, [])
      map.get(d.category)!.push(d)
    }
    return Array.from(map.entries())
  }, [filteredPalette])

  const wfContextValue: WfContextValue = useMemo(
    () => ({ catalog, statuses: nodeStatuses, errorNodeIds }),
    [catalog, nodeStatuses, errorNodeIds],
  )

  return (
    <div className="-m-5 flex h-[calc(100vh-27px)] min-h-[620px] flex-col">
      <WfContext.Provider value={wfContextValue}>
        {/* Toolbar */}
        <div className="flex flex-wrap items-center gap-1.5 border-b border-line bg-panel px-3 py-2">
          <input
            className="input h-8 w-56 font-medium"
            value={name}
            onChange={(e) => setName(e.target.value)}
            placeholder="工作流名称"
            aria-label="工作流名称"
          />
          <Button size="sm" onClick={newWorkflow}><Plus size={12} /> 新建</Button>
          <Button size="sm" onClick={() => save(false)} loading={busy === 'save'}><Save size={12} /> 保存</Button>
          <Button size="sm" variant="ghost" onClick={() => { setSaveAsName(`${name} 副本`); setSaveAsOpen(true) }}>另存为</Button>
          <Button size="sm" variant="ghost" onClick={loadWorkflowFile} loading={busy === 'import'}><Upload size={12} /> 导入 JSON</Button>
          <Button size="sm" variant="ghost" onClick={exportWorkflowFile} loading={busy === 'export'}><Download size={12} /> 导出 JSON</Button>
          <div className="mx-1 h-5 w-px bg-line" />
          <Button size="sm" variant="ghost" onClick={undo} disabled={undoStack.current.length === 0} title="撤销"><Undo2 size={13} /></Button>
          <Button size="sm" variant="ghost" onClick={redo} disabled={redoStack.current.length === 0} title="重做"><Redo2 size={13} /></Button>
          <div className="mx-1 h-5 w-px bg-line" />
          <Button size="sm" onClick={runValidate} loading={busy === 'validate'}><CheckCircle2 size={12} /> 校验</Button>
          <Button size="sm" onClick={runDryRun} loading={busy === 'dryrun'}><Search size={12} /> 试运行</Button>
          <Button
            size="sm"
            variant="primary"
            onClick={openRunModal}
            loading={busy === 'run'}
            disabled={busy !== null || (validation !== null && !validation.valid) || (runState === 'running' || runState === 'paused' || runState === 'cancelling')}
          >
            <Play size={12} /> 运行
          </Button>
          <Button size="sm" variant="ghost" onClick={() => control('pause', () => api.workflowPause(runId!))} loading={busy === 'pause'} disabled={!runId || runState !== 'running'}>
            <Pause size={12} /> 暂停
          </Button>
          <Button size="sm" variant="ghost" onClick={() => control('resume', () => api.workflowResume(runId!))} loading={busy === 'resume'} disabled={!runId || runState !== 'paused'}>
            <Play size={12} /> 恢复
          </Button>
          <Button size="sm" variant="ghost" onClick={() => control('cancel', () => api.workflowCancel(runId!))} loading={busy === 'cancel'} disabled={!runId || !['running', 'paused', 'running'].includes(runState)}>
            <Square size={12} /> 取消
          </Button>
          <Button size="sm" variant="ghost" onClick={loadHistory} loading={busy === 'history'}><History size={12} /> 查看历史</Button>
          <div className="flex-1" />
          {runId && (
            <span className="flex items-center gap-1.5 text-[11px] text-muted">
              运行 <span className="mono">{runId.slice(0, 8)}</span> <StatusBadge status={runState} />
            </span>
          )}
        </div>

        {draftBanner && (
          <div className="border-b border-line bg-primary/5 px-3 py-1.5 text-[11.5px] text-primary">
            已恢复上次自动保存的草稿（{nodes.length} 个节点）。<button className="ml-2 underline" onClick={() => setDraftBanner(false)}>知道了</button>
          </div>
        )}
        {error ? <div className="max-h-40 overflow-auto border-b border-line p-2"><ErrorBlock error={error} onDismiss={() => setError(null)} /></div> : null}
        {notice && <div className="border-b border-line px-3 py-1.5"><InfoBanner tone="success">{notice}</InfoBanner></div>}

        <div className="flex min-h-0 flex-1">
          {/* Left: saved + templates + palette */}
          <aside className="w-56 shrink-0 overflow-y-auto border-r border-line bg-panel p-2">
            <div className="mb-1 text-[11px] font-semibold uppercase tracking-wide text-muted">已保存工作流</div>
            {saved.length === 0 ? (
              <div className="mb-2 px-1 text-[11px] text-muted">还没有保存的工作流。</div>
            ) : (
              <div className="mb-2 space-y-0.5">
                {saved.map((w) => (
                  <div key={w.id} className={cls('group flex items-center gap-1 rounded px-1.5 py-1 text-[11.5px]', wfId === w.id ? 'bg-primary/10 text-primary' : 'hover:bg-ink/5')}>
                    <button className="min-w-0 flex-1 truncate text-left" onClick={() => openSaved(w.id)} title={`${w.name} · v${w.version}`}>
                      {w.name} <span className="text-[10px] text-muted">v{w.version}</span>
                    </button>
                    <button
                      className="opacity-0 transition-opacity group-hover:opacity-100 hover:text-danger"
                      title="删除已保存工作流"
                      onClick={async () => {
                        if (!confirm(`删除已保存工作流“${w.name}”？`)) return
                        await api.workflowDelete(w.id)
                        if (wfId === w.id) setWfId(null)
                        reloadSaved()
                      }}
                    >
                      <Trash2 size={11} />
                    </button>
                  </div>
                ))}
              </div>
            )}

            <div className="mb-1 mt-3 text-[11px] font-semibold uppercase tracking-wide text-muted">预置模板</div>
            <div className="mb-2 space-y-1">
              {templates.map((t) => (
                <button
                  key={t.id}
                  className="block w-full rounded border border-line bg-app/50 px-2 py-1.5 text-left text-[11px] hover:border-primary/40"
                  onClick={() => applyTemplate(t)}
                  title={t.description}
                >
                  <span className="block font-medium leading-snug">{t.name}</span>
                  <span className="mt-0.5 block text-[10px] text-muted">{t.nodes.length} 节点 · 点击载入</span>
                </button>
              ))}
            </div>

            <div className="mb-1 mt-3 flex items-center justify-between text-[11px] font-semibold uppercase tracking-wide text-muted">
              <span>节点库</span>
            </div>
            <input
              className="input mb-2 h-7 text-[11.5px]"
              placeholder="搜索节点…"
              value={paletteQuery}
              onChange={(e) => setPaletteQuery(e.target.value)}
            />
            {categories.map(([cat, defs]) => (
              <div key={cat} className="mb-2">
                <div className="mb-0.5 px-1 text-[10px] text-muted">{cat}</div>
                <div className="space-y-0.5">
                  {defs.map((d) => (
                    <button
                      key={d.typeId}
                      draggable
                      onDragStart={(e) => {
                        e.dataTransfer.setData('application/reactflow', d.typeId)
                        e.dataTransfer.effectAllowed = 'move'
                      }}
                      onClick={() => addNode(d.typeId)}
                      className="flex w-full items-center justify-between gap-1 rounded px-1.5 py-1 text-left text-[11.5px] hover:bg-primary/8"
                      title={`${d.description}${d.sideEffect ? '（有副作用）' : ''}`}
                    >
                      <span className="truncate">{d.label}</span>
                      {d.riskLevel !== 'low' && <span className={cls('h-1.5 w-1.5 shrink-0 rounded-full', d.riskLevel === 'high' ? 'bg-danger' : 'bg-warning')} />}
                    </button>
                  ))}
                </div>
              </div>
            ))}
          </aside>

          {/* Center + right */}
          <div className="flex min-w-0 flex-1 flex-col">
            <div className="flex min-h-0 flex-1">
              <div className="min-w-0 flex-1" onDragOver={(e) => { e.preventDefault(); e.dataTransfer.dropEffect = 'move' }} onDrop={onDrop}>
                <ReactFlow
                  nodes={nodes}
                  edges={edges.map((e) => ({
                    ...e,
                    style: { stroke: errorEdgeIds.has(e.id) ? '#d92d20' : e.targetHandle === 'next' ? '#b56804' : '#2869e6', strokeWidth: 1.6 },
                  }))}
                  nodeTypes={nodeTypes}
                  onNodesChange={(changes) => {
                    if (changes.some((c) => c.type === 'remove' || c.type === 'position')) setValidation(null)
                    onNodesChange(changes)
                  }}
                  onEdgesChange={(changes) => {
                    if (changes.some((c) => c.type === 'remove')) setValidation(null)
                    onEdgesChange(changes)
                  }}
                  onConnect={onConnect}
                  isValidConnection={isValidConnection}
                  onNodeClick={(_, n) => { setSelectedNodeId(n.id); setSelectedEdgeId(null) }}
                  onEdgeClick={(_, e) => { setSelectedEdgeId(e.id); setSelectedNodeId(null) }}
                  onPaneClick={() => { setSelectedNodeId(null); setSelectedEdgeId(null) }}
                  fitView
                  fitViewOptions={{ padding: 0.2 }}
                  deleteKeyCode={['Backspace', 'Delete']}
                  multiSelectionKeyCode={['Meta', 'Control', 'Shift']}
                  snapToGrid
                  snapGrid={[12, 12]}
                  proOptions={{ hideAttribution: true }}
                >
                  <Background gap={16} size={1} color="rgb(var(--border-color))" />
                  <MiniMap pannable zoomable className="!bg-panel" nodeColor={(n) => (nodeStatuses[n.id]?.status === 'failed' ? '#d92d20' : '#2869e6')} />
                  <Controls showInteractive={false} />
                </ReactFlow>
              </div>

              {/* Inspector */}
              <aside className="w-80 shrink-0 overflow-y-auto border-l border-line bg-panel p-3">
                {selectedNode && selectedDef ? (
                  <div>
                    <div className="mb-2 flex items-center justify-between gap-2">
                      <div className="min-w-0">
                        <div className="text-[13px] font-semibold">{selectedDef.label}</div>
                        <div className="mono text-[10.5px] text-muted">{selectedNode.id} · {selectedNode.type}</div>
                      </div>
                      <div className="flex gap-1">
                        <button className="rounded p-1 text-muted hover:bg-ink/10" title="复制节点" onClick={duplicateSelectedNode}><Copy size={13} /></button>
                        <button className="rounded p-1 text-muted hover:bg-danger/10 hover:text-danger" title="删除节点" onClick={deleteSelectedNode}><Trash2 size={13} /></button>
                      </div>
                    </div>
                    <p className="mb-2 text-[11.5px] leading-relaxed text-muted">{selectedDef.description}</p>
                    <div className="mb-2 flex flex-wrap gap-1 text-[10px]">
                      <span className="rounded bg-ink/5 px-1.5 py-0.5">风险：{selectedDef.riskLevel}</span>
                      {selectedDef.sideEffect && <span className="rounded bg-warning/15 px-1.5 py-0.5 text-warning">有副作用</span>}
                      {!selectedDef.idempotent && <span className="rounded bg-danger/10 px-1.5 py-0.5 text-danger">非幂等</span>}
                    </div>

                    <div className="mb-2 rounded border border-line bg-app/40 p-2 text-[10.5px]">
                      <div className="mb-0.5 text-muted">输入端口</div>
                      {selectedDef.inputs.length === 0 ? <span className="text-muted">无</span> : selectedDef.inputs.map((p) => (
                        <div key={p.id} className="flex justify-between"><span className="mono">{p.id}</span><span className="text-muted">{p.label} · {p.dataType}</span></div>
                      ))}
                      <div className="mb-0.5 mt-1.5 text-muted">输出端口</div>
                      {selectedDef.outputs.length === 0 ? <span className="text-muted">无</span> : selectedDef.outputs.map((p) => (
                        <div key={p.id} className="flex justify-between"><span className="mono">{p.id}</span><span className="text-muted">{p.label} · {p.dataType}</span></div>
                      ))}
                    </div>

                    <label className="label">显示名称</label>
                    <input className="input mb-2" value={selectedNode.data.label || ''} onChange={(e) => updateNodeData(selectedNode.id, { label: e.target.value })} />

                    {selectedDef.fields.map((f) => (
                      <FieldEditor
                        key={f.key}
                        field={f}
                        value={selectedNode.data[f.key]}
                        onChange={(value) => updateNodeData(selectedNode.id, { [f.key]: value })}
                      />
                    ))}
                    {selectedDef.typeId !== 'start' && selectedDef.typeId !== 'end' && (
                      <>
                        <div className="mt-3 grid grid-cols-2 gap-2">
                          <div>
                            <label className="label">重试次数 (0..5)</label>
                            <input className="input" type="number" min={0} max={5} value={selectedNode.data.retryMax ?? 0} onChange={(e) => updateNodeData(selectedNode.id, { retryMax: Number(e.target.value) })} />
                          </div>
                          <div>
                            <label className="label">重试退避 ms</label>
                            <input className="input" type="number" min={0} max={10000} value={selectedNode.data.retryBackoffMs ?? 400} onChange={(e) => updateNodeData(selectedNode.id, { retryBackoffMs: Number(e.target.value) })} />
                          </div>
                        </div>
                        <label className="label mt-2">失败策略</label>
                        <select className="input" value={selectedNode.data.onError ?? 'stop'} onChange={(e) => updateNodeData(selectedNode.id, { onError: e.target.value })}>
                          <option value="stop">失败时停止工作流</option>
                          <option value="continue">失败后继续其他分支</option>
                        </select>
                      </>
                    )}
                    {selectedDef.typeId === 'loop' && (
                      <InfoBanner tone="info">
                        将 Loop 的 item 端口连到循环体起点，循环体终点连回 Loop 的 next 端口；完成后由 done 端口继续。最多 100 轮。
                      </InfoBanner>
                    )}
                    {selectedDef.typeId === 'install' && <InfoBanner tone="warning">设备默认使用工作流选中的设备；可在 deviceSerial 字段用表达式（如 ${"{loop.item.serial}"}）指定。</InfoBanner>}
                    {selectedDef.typeId === 'sign' && <InfoBanner tone="warning">密码字段请使用运行输入表达式（如 ${"{inputs.keystorePassword}"}），字面密码不会被保存。</InfoBanner>}
                    {selectedDef.typeId === 'approval' && <InfoBanner tone="info">运行到该节点会进入 waiting_approval，由底部日志区的“批准/拒绝”按钮处理。</InfoBanner>}
                  </div>
                ) : selectedEdge ? (
                  <div>
                    <div className="mb-2 text-[13px] font-semibold">连线</div>
                    <div className="mono mb-2 text-[11px] text-muted">{selectedEdge.source} → {selectedEdge.target}</div>
                    <div className="text-[11.5px] text-muted">端口：{selectedEdge.sourceHandle} → {selectedEdge.targetHandle}</div>
                    {errorEdgeIds.has(selectedEdge.id) && (
                      <div className="mt-2">
                        {validation?.errors.filter((e) => e.edgeId === selectedEdge.id).map((e, i) => (
                          <div key={i} className="mb-1 rounded border border-danger/30 bg-danger/8 px-2 py-1 text-[11px] text-danger">{e.message}</div>
                        ))}
                      </div>
                    )}
                    <Button
                      size="sm"
                      variant="danger"
                      className="mt-3"
                      onClick={() => {
                        pushUndo()
                        setEdges((prev) => prev.filter((e) => e.id !== selectedEdge.id))
                        setSelectedEdgeId(null)
                        setValidation(null)
                      }}
                    >
                      <Trash2 size={12} /> 删除连线
                    </Button>
                  </div>
                ) : (
                  <EmptyState
                    icon={<FileCode2 size={22} />}
                    title="Inspector"
                    description="选择节点以编辑参数、查看输入/输出端口类型、超时/重试/失败策略与设备绑定。拖动左侧节点到画布，或点击添加；拖动端口连线（类型不兼容或非法环会被阻止）。"
                  />
                )}
              </aside>
            </div>

            {/* Bottom drawer */}
            <div className="h-44 shrink-0 border-t border-line bg-panel">
              <div className="flex items-center gap-2 border-b border-line px-3 py-1.5 text-[11.5px]">
                {([['logs', `运行日志 (${runLogs.length})`], ['validate', `校验 (${validation ? validation.errors.length : 0})`], ['dryrun', '试运行'], ['variables', '变量观察']] as const).map(([id, label]) => (
                  <button key={id} className={cls('rounded px-1.5 py-0.5', bottomTab === id ? 'bg-primary/10 text-primary' : 'text-muted hover:text-ink')} onClick={() => setBottomTab(id as any)}>
                    {label}
                  </button>
                ))}
                <span className="ml-auto text-[10.5px] text-muted">
                  {validation ? (validation.valid ? '校验通过' : `${validation.errors.length} 个错误 · ${validation.warnings.length} 个警告`) : '尚未校验'} · 节点 {nodes.length} · 连线 {edges.length}
                </span>
              </div>
              <div className="h-[calc(100%-30px)] overflow-auto p-2.5 text-[11.5px]">
                {bottomTab === 'logs' && (
                  <div>
                    {Object.entries(approvals).map(([nodeId, msg]) => (
                      <div key={nodeId} className="mb-2 flex flex-wrap items-center gap-2 rounded border border-warning/40 bg-warning/10 px-2 py-1.5 text-warning">
                        <AlertTriangle size={13} />
                        <span className="min-w-0 flex-1">节点 <span className="mono">{nodeId}</span> 等待人工审批：{msg}</span>
                        <Button size="sm" variant="primary" onClick={() => approve(nodeId, true)}>批准</Button>
                        <Button size="sm" variant="danger" onClick={() => approve(nodeId, false)}>拒绝</Button>
                      </div>
                    ))}
                    {runLogs.length === 0 ? (
                      <div className="text-muted">尚无运行日志。校验 → 试运行 → 运行后会在这里显示节点状态、重试、部分成功与错误信息。</div>
                    ) : (
                      <div className="space-y-0.5 font-mono text-[11px]">
                        {runLogs.map((l, i) => (
                          <div key={i} className={cls('break-words', l.includes('failed') ? 'text-danger' : l.includes('partial') ? 'text-warning' : 'text-ink')}>{l}</div>
                        ))}
                        <div ref={logEndRef} />
                      </div>
                    )}
                  </div>
                )}
                {bottomTab === 'validate' && (
                  <div>
                    {!validation ? (
                      <div className="text-muted">点击“校验”生成节点/端口/环/必填/危险确认/变量引用诊断。</div>
                    ) : (
                      <div className="space-y-1">
                        {validation.valid && <InfoBanner tone="success">校验通过：可 dry-run 或运行。</InfoBanner>}
                        {validation.errors.map((e, i) => (
                          <div key={i} className="flex items-start gap-2 rounded border border-danger/25 bg-danger/8 px-2 py-1 text-[11px] text-danger">
                            <XCircle size={12} className="mt-0.5 shrink-0" />
                            <span className="min-w-0 flex-1">
                              {e.nodeId && <button className="mono mr-1 underline" onClick={() => setSelectedNodeId(e.nodeId!)}>{e.nodeId}</button>}
                              {e.edgeId && <span className="mono mr-1">[{e.edgeId}]</span>}
                              {e.message}
                            </span>
                          </div>
                        ))}
                        {validation.warnings.map((w, i) => (
                          <div key={i} className="flex items-start gap-2 rounded border border-warning/25 bg-warning/8 px-2 py-1 text-[11px] text-warning">
                            <AlertTriangle size={12} className="mt-0.5 shrink-0" />
                            <span>{w.nodeId ? `${w.nodeId}: ` : ''}{w.message}</span>
                          </div>
                        ))}
                      </div>
                    )}
                    {importReport && <div className="mt-1 text-[10.5px] text-muted">以上包含刚导入 JSON 的校验报告（导入不会自动运行）。</div>}
                  </div>
                )}
                {bottomTab === 'dryrun' && (
                  <div>
                    {!dryRun ? (
                      <div className="text-muted">点击“试运行”仅做静态校验与命令预览：不会调用任何外部 Runner（runnerCalls 始终为 0），也不会产生副作用。</div>
                    ) : (
                      <div className="space-y-1">
                        <div className="flex flex-wrap items-center gap-2">
                          {dryRun.valid ? <StatusBadge status="success" label="校验通过" /> : <StatusBadge status="failed" label="校验失败" />}
                          <span className="text-muted">外部 Runner 调用次数：<b>{dryRun.runnerCalls}</b>（dry-run 不会真正执行）</span>
                        </div>
                        {dryRun.steps?.map((s: any) => (
                          <div key={s.nodeId} className="rounded border border-line bg-app/40 px-2 py-1">
                            <div className="flex flex-wrap items-center gap-2">
                              <span className="mono font-medium">{s.nodeId}</span>
                              <span className="text-muted">{s.nodeType}</span>
                              {s.sideEffect && <span className="rounded bg-warning/15 px-1 text-[10px] text-warning">副作用</span>}
                              <span className="rounded bg-ink/5 px-1 text-[10px]">风险 {s.riskLevel}</span>
                            </div>
                            {s.previewCommand && <div className="mono mt-0.5 break-all text-[11px] text-primary">{s.previewCommand}</div>}
                            {s.notes?.map((n: string, i: number) => <div key={i} className="text-[10.5px] text-muted">· {n}</div>)}
                          </div>
                        ))}
                      </div>
                    )}
                  </div>
                )}
                {bottomTab === 'variables' && (
                  <div>
                    {Object.keys(nodeStatuses).length === 0 ? (
                      <div className="text-muted">运行后在此查看每个节点的输出变量（用于 ${'{nodes.<id>.outputs.<field>}'} 引用）。</div>
                    ) : (
                      <div className="grid gap-2 md:grid-cols-2">
                        {Object.entries(nodeStatuses).map(([nid, st]) => (
                          <div key={nid} className="rounded border border-line bg-app/40 p-2">
                            <div className="mb-1 flex items-center gap-2">
                              <span className="mono font-medium">{nid}</span>
                              <StatusBadge status={st.status} />
                              {st.attempt && st.attempt > 1 && <span className="text-[10px] text-muted">attempt {st.attempt}</span>}
                            </div>
                            {st.error && <div className="whitespace-pre-wrap text-[11px] text-danger">{st.error.message}{st.error.details ? `\n${st.error.details}` : ''}</div>}
                            {st.output !== undefined && st.output !== null && (
                              <pre className="mono max-h-24 overflow-auto whitespace-pre-wrap break-words text-[10.5px] text-muted">{JSON.stringify(st.output, null, 2)}</pre>
                            )}
                          </div>
                        ))}
                      </div>
                    )}
                  </div>
                )}
              </div>
            </div>
          </div>
        </div>

        {/* Run modal */}
        <Modal
          open={runModalOpen}
          title={`运行工作流：${name}`}
          onClose={() => setRunModalOpen(false)}
          width={560}
          footer={
            <>
              <Button onClick={() => setRunModalOpen(false)}>取消</Button>
              <Button variant="primary" loading={busy === 'run'} onClick={startRun}><Play size={12} /> 开始运行</Button>
            </>
          }
        >
          <div className="space-y-2">
            <InfoBanner>
              {store.selectedDevice ? `目标设备：${store.selectedDevice}` : '未选择设备：不含设备的节点可运行；设备节点会在运行时要求唯一在线设备，否则报错。'}
            </InfoBanner>
            {templateInputs.length > 0 ? (
              templateInputs.map((field) => (
                <div key={field.key}>
                  <label className="label">{field.label} {field.required ? '*' : ''}</label>
                  {field.kind === 'json' ? (
                    <textarea
                      className="input mono min-h-[90px]"
                      value={inputs[field.key] ?? ''}
                      placeholder={field.default || '[]'}
                      onChange={(e) => setInputs((prev) => ({ ...prev, [field.key]: e.target.value }))}
                    />
                  ) : (
                    <input
                      className="input"
                      type={field.kind === 'password' ? 'password' : field.kind === 'number' ? 'number' : 'text'}
                      autoComplete="off"
                      value={inputs[field.key] ?? ''}
                      placeholder={field.default || ''}
                      onChange={(e) => setInputs((prev) => ({ ...prev, [field.key]: e.target.value }))}
                    />
                  )}
                  {field.kind === 'password' && <div className="mt-0.5 text-[10.5px] text-muted">密码仅在本次运行内存中使用，不写入数据库/日志/导出。</div>}
                </div>
              ))
            ) : (
              <div>
                <label className="label">运行输入（JSON 对象，可选）</label>
                <textarea
                  className="input mono min-h-[100px]"
                  placeholder='{"workDir": "/tmp/work"}'
                  value={inputs.__raw ?? ''}
                  onChange={(e) => setInputs((prev) => ({ ...prev, __raw: e.target.value }))}
                />
                <SimpleInputsEditor value={inputs.__raw || ''} onChange={(obj) => setInputs(obj)} />
              </div>
            )}
            <div className="text-[11px] text-muted">变量表达式仅支持 $&#123;inputs.*&#125;、$&#123;nodes.&lt;id&gt;.outputs.*&#125;、$&#123;loop.index&#125;、$&#123;loop.item&#125;；不含任意 shell 求值。</div>
          </div>
        </Modal>

        {/* Save as */}
        <Modal
          open={saveAsOpen}
          title="另存为"
          onClose={() => setSaveAsOpen(false)}
          footer={
            <>
              <Button onClick={() => setSaveAsOpen(false)}>取消</Button>
              <Button
                variant="primary"
                onClick={() => {
                  if (!saveAsName.trim()) return
                  const oldName = name
                  setName(saveAsName.trim())
                  setSaveAsOpen(false)
                  api
                    .workflowSave({ id: undefined, name: saveAsName.trim(), nodes, edges, schemaVersion: 1 })
                    .then((wf) => {
                      setWfId(wf.id)
                      setNotice(`已另存为：${wf.name} (v${wf.version})`)
                      reloadSaved()
                    })
                    .catch((e) => {
                      setName(oldName)
                      setError(e)
                    })
                }}
              >
                <Save size={12} /> 保存副本
              </Button>
            </>
          }
        >
          <label className="label">新工作流名称</label>
          <input className="input" autoFocus value={saveAsName} onChange={(e) => setSaveAsName(e.target.value)} />
        </Modal>

        {/* History modal */}
        <Modal
          open={historyOpen}
          title="运行历史"
          onClose={() => setHistoryOpen(false)}
          width={720}
          footer={
            <>
              <Button onClick={() => setHistoryOpen(false)}>关闭</Button>
              <Button variant="primary" loading={busy === 'history'} onClick={loadHistory}>刷新</Button>
            </>
          }
        >
          {history.length === 0 ? (
            <EmptyState title="暂无运行历史" description="运行工作流后，WorkflowRun 与 NodeRun 记录会保存到 SQLite。" />
          ) : (
            <div className="space-y-1.5">
              {history.map((r) => (
                <div key={r.id} className="flex flex-wrap items-center gap-2 rounded border border-line bg-app/40 px-2.5 py-2 text-[12px]">
                  <StatusBadge status={r.state} />
                  <span className="mono text-[11px]">{r.id.slice(0, 8)}</span>
                  <span className="text-muted">{r.startedAt || ''}</span>
                  {r.error && <span className="w-full text-[11px] text-danger">{r.error}</span>}
                  <div className="ml-auto flex gap-1.5">
                    <Button size="sm" onClick={() => showHistoryDetail(r.id)}>详情</Button>
                    {['interrupted', 'failed', 'cancelled'].includes(r.state) && (
                      <Button size="sm" variant="warning" loading={busy === 'recover'} onClick={() => attemptRecover(r.id)}>恢复…</Button>
                    )}
                  </div>
                </div>
              ))}
            </div>
          )}
          {historyDetail && (
            <div className="mt-3 rounded border border-line bg-app/50 p-2.5">
              <div className="mb-1 text-[12px] font-semibold">
                运行 {historyDetail.run.id.slice(0, 8)} · 节点记录 {historyDetail.nodeRuns?.length || 0}
              </div>
              <div className="max-h-56 space-y-1 overflow-auto">
                {(historyDetail.nodeRuns || []).map((nr: any, i: number) => (
                  <div key={i} className="rounded border border-line bg-panel px-2 py-1 text-[11px]">
                    <div className="flex items-center gap-2">
                      <span className="mono font-medium">{nr.nodeId}</span>
                      <StatusBadge status={nr.state} />
                      <span className="text-muted">attempt {nr.attempt}</span>
                      <span className="ml-auto text-muted">{nr.startedAt} → {nr.endedAt}</span>
                    </div>
                    {nr.error && <div className="mt-0.5 text-danger">{nr.error.message}</div>}
                    {nr.output && <pre className="mono mt-0.5 max-h-20 overflow-auto whitespace-pre-wrap text-[10.5px] text-muted">{JSON.stringify(nr.output)}</pre>}
                  </div>
                ))}
              </div>
            </div>
          )}
        </Modal>

        <ConfirmDialog
          open={recoverTarget !== null}
          title="恢复中断的运行"
          message={
            <div>
              <p>恢复将从上次已完成的节点输出继续，不会重跑已完成节点。但以下情况已产生或可能产生侧副作用的非幂等节点尚未完成，需要你明确确认后才允许重放：</p>
              <p className="mt-1 text-[12px] text-warning">设备安装、卸载、清除数据、配对/连接等。确认后创建新的运行记录。</p>
            </div>
          }
          requireCheck="我确认可能重复执行未完成的非幂等节点"
          confirmLabel="确认恢复"
          danger
          busy={busy === 'recover'}
          onCancel={() => setRecoverTarget(null)}
          onConfirm={() => recoverTarget && recover(recoverTarget, true)}
        />
      </WfContext.Provider>
    </div>
  )
}

function FieldEditor({ field, value, onChange }: { field: FieldDef; value: any; onChange: (v: any) => void }) {
  const label = (
    <label className="label">
      {field.label} {field.required && <span className="text-danger">*</span>}
      {field.secret && <span className="ml-1 text-[10px] text-warning">秘密</span>}
    </label>
  )
  if (field.kind === 'boolean') {
    return (
      <label className="mb-2 flex items-start gap-2 rounded border border-line bg-app/40 px-2 py-1.5 text-[11.5px]">
        <input type="checkbox" className="mt-0.5" checked={value === true} onChange={(e) => onChange(e.target.checked)} />
        <span>{field.label}{field.required ? ' *' : ''}</span>
      </label>
    )
  }
  if (field.kind === 'select') {
    return (
      <div className="mb-2">
        {label}
        <select className="input" value={value ?? ''} onChange={(e) => onChange(e.target.value)}>
          {(field.options || []).map((o) => (
            <option key={o} value={o}>{o}</option>
          ))}
        </select>
      </div>
    )
  }
  if (field.kind === 'json' || field.key === 'items' || field.key === 'localPaths' || field.key === 'remotePaths' || field.key === 'inputs') {
    return (
      <div className="mb-2">
        {label}
        <textarea
          className="input mono min-h-[64px] text-[11.5px]"
          value={value ?? ''}
          placeholder={field.placeholder || ''}
          onChange={(e) => onChange(e.target.value)}
        />
      </div>
    )
  }
  return (
    <div className="mb-2">
      {label}
      <input
        className="input"
        type={field.secret ? 'password' : field.kind === 'number' ? 'number' : 'text'}
        autoComplete="off"
        value={value ?? ''}
        placeholder={field.placeholder || ''}
        onChange={(e) => onChange(field.kind === 'number' ? (e.target.value === '' ? '' : Number(e.target.value)) : e.target.value)}
      />
      {field.secret && <div className="mt-0.5 text-[10px] text-muted">字面值不会保存；建议填写 $&#123;inputs.xxx&#125; 在运行时提供。</div>}
    </div>
  )
}

function SimpleInputsEditor({ value, onChange }: { value: string; onChange: (obj: Record<string, any>) => void }) {
  let keys: string[] = []
  try {
    const parsed = JSON.parse(value || '{}')
    if (parsed && typeof parsed === 'object' && !Array.isArray(parsed)) keys = Object.keys(parsed)
  } catch {
    return null
  }
  if (!keys.length) return null
  return (
    <div className="mt-1 flex flex-wrap gap-1">
      {keys.map((k) => (
        <span key={k} className="rounded bg-primary/10 px-1.5 py-0.5 text-[10.5px] text-primary mono">{k}</span>
      ))}
    </div>
  )
}
