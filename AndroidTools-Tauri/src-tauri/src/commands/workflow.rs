use crate::context::{AppContext, RunControl};
use crate::db::now_iso;
use crate::domain::{TaskRecord, Workflow, WorkflowRun};
use crate::error::{AppError, AppResult};
use crate::workflow::engine::{dry_run_preview, execute_run, new_core, EngineOptions};
use crate::workflow::{catalog_for, bool_field, node_catalog, parse_nodes, templates, validate_graph, ValidationReport};
use serde_json::{json, Map, Value};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tauri::State;

const SUPPORTED_SCHEMA_VERSION: i64 = 1;

fn sanitize_nodes(nodes: &[Value]) -> Vec<Value> {
    nodes
        .iter()
        .map(|node| {
            let mut copy = node.clone();
            let node_type = copy
                .get("type")
                .and_then(|t| t.as_str())
                .or_else(|| copy.get("data").and_then(|d| d.get("type")).and_then(|t| t.as_str()))
                .unwrap_or("")
                .to_string();
            if let Some(def) = catalog_for(&node_type) {
                if let Some(data) = copy.get_mut("data").and_then(|d| d.as_object_mut()) {
                    for f in &def.fields {
                        if f.secret {
                            if let Some(v) = data.get(f.key).and_then(|v| v.as_str()) {
                                if !v.contains("${") {
                                    data.remove(f.key);
                                }
                            }
                        }
                    }
                }
            }
            copy
        })
        .collect()
}

fn redact_inputs(value: &Value) -> Value {
    match value {
        Value::Object(map) => {
            let mut out = Map::new();
            for (k, v) in map {
                let lower = k.to_lowercase();
                if ["password", "secret", "token", "code", "pairing"].iter().any(|w| lower.contains(w)) {
                    out.insert(k.clone(), json!("***"));
                } else {
                    out.insert(k.clone(), redact_inputs(v));
                }
            }
            Value::Object(out)
        }
        Value::Array(items) => Value::Array(items.iter().map(redact_inputs).collect()),
        other => other.clone(),
    }
}

fn parse_graph_input(nodes: Option<Vec<Value>>, edges: Option<Vec<Value>>) -> AppResult<(Vec<Value>, Vec<Value>)> {
    let nodes = nodes.ok_or_else(|| AppError::invalid_input("缺少工作流节点。"))?;
    let edges = edges.unwrap_or_default();
    Ok((nodes, edges))
}

#[tauri::command]
pub fn workflow_catalog() -> Value {
    json!({
        "nodeTypes": node_catalog(),
        "templates": templates(),
        "schemaVersion": SUPPORTED_SCHEMA_VERSION,
    })
}

#[tauri::command]
pub async fn workflow_list(ctx: State<'_, Arc<AppContext>>) -> AppResult<Vec<Workflow>> {
    let ctx = ctx.inner().clone();
    ctx.db.list_workflows()
}

#[tauri::command]
pub async fn workflow_get(ctx: State<'_, Arc<AppContext>>, id: String) -> AppResult<Workflow> {
    let ctx = ctx.inner().clone();
    ctx.db.get_workflow(&id)?.ok_or_else(|| AppError::not_found("工作流不存在。"))
}

#[tauri::command]
pub async fn workflow_save(
    ctx: State<'_, Arc<AppContext>>,
    id: Option<String>,
    name: String,
    nodes: Vec<Value>,
    edges: Vec<Value>,
    schema_version: Option<i64>,
) -> AppResult<Workflow> {
    let ctx = ctx.inner().clone();
    let schema_version = schema_version.unwrap_or(SUPPORTED_SCHEMA_VERSION);
    if schema_version > SUPPORTED_SCHEMA_VERSION || schema_version < 1 {
        return Err(AppError::invalid_input(format!(
            "不支持的 schemaVersion={schema_version}（当前仅支持 {SUPPORTED_SCHEMA_VERSION}）。"
        )));
    }
    if name.trim().is_empty() {
        return Err(AppError::invalid_input("工作流名称不能为空。"));
    }
    let id = id.filter(|s| !s.trim().is_empty()).unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
    let sanitized = sanitize_nodes(&nodes);
    let wf = Workflow {
        id: id.clone(),
        schema_version,
        version: 1,
        name,
        nodes: sanitized,
        edges,
        updated_at: now_iso(),
    };
    ctx.db.save_workflow(&wf)?;
    ctx.db
        .get_workflow(&id)?
        .ok_or_else(|| AppError::new("SAVE_FAILED", "保存后无法读回工作流。"))
}

#[tauri::command]
pub async fn workflow_delete(ctx: State<'_, Arc<AppContext>>, id: String) -> AppResult<()> {
    let ctx = ctx.inner().clone();
    ctx.db.delete_workflow(&id)
}

#[tauri::command]
pub fn workflow_validate(nodes: Vec<Value>, edges: Vec<Value>) -> ValidationReport {
    validate_graph(&nodes, &edges)
}

#[tauri::command]
pub fn workflow_dry_run(
    nodes: Vec<Value>,
    edges: Vec<Value>,
    selected_device: Option<String>,
) -> Value {
    let report = validate_graph(&nodes, &edges);
    let steps = dry_run_preview(&nodes, &edges, selected_device.as_deref());
    json!({
        "valid": report.valid,
        "report": report,
        "steps": steps,
        "runnerCalls": 0,
    })
}

#[tauri::command]
pub async fn workflow_run(
    ctx: State<'_, Arc<AppContext>>,
    workflow_id: Option<String>,
    name: Option<String>,
    nodes: Option<Vec<Value>>,
    edges: Option<Vec<Value>>,
    inputs: Option<Value>,
    selected_device: Option<String>,
) -> AppResult<String> {
    let ctx = ctx.inner().clone();
    let (graph_nodes, graph_edges, wf_id, version) = match (nodes, edges, workflow_id.clone()) {
        (Some(n), Some(e), id) => {
            let version = match &id {
                Some(wid) => ctx.db.get_workflow(wid)?.map(|w| w.version).unwrap_or(0),
                None => 0,
            };
            (n, e, id.unwrap_or_else(|| uuid::Uuid::new_v4().to_string()), version)
        }
        (Some(n), None, id) => {
            let version = match &id {
                Some(wid) => ctx.db.get_workflow(wid)?.map(|w| w.version).unwrap_or(0),
                None => 0,
            };
            (n, Vec::new(), id.unwrap_or_else(|| uuid::Uuid::new_v4().to_string()), version)
        }
        (None, _, Some(wid)) => {
            let wf = ctx
                .db
                .get_workflow(&wid)?
                .ok_or_else(|| AppError::not_found("工作流不存在，请先保存。"))?;
            (wf.nodes, wf.edges, wf.id, wf.version)
        }
        _ => return Err(AppError::invalid_input("请提供已保存的 workflowId 或节点/边定义。")),
    };
    let _ = name;
    start_workflow_run(
        ctx,
        wf_id,
        version,
        graph_nodes,
        graph_edges,
        selected_device,
        inputs.unwrap_or_else(|| json!({})),
        false,
        HashMap::new(),
    )
    .await
}

/// Internal run starter shared by workflow_run/tasks_retry/workflow_recover.
pub async fn start_workflow_run(
    ctx: Arc<AppContext>,
    workflow_id: String,
    version: i64,
    nodes: Vec<Value>,
    edges: Vec<Value>,
    selected_device: Option<String>,
    inputs: Value,
    auto_approve: bool,
    resume_outputs: HashMap<String, Value>,
) -> AppResult<String> {
    let report = validate_graph(&nodes, &edges);
    if !report.valid {
        let details = serde_json::to_string_pretty(&report.errors).unwrap_or_default();
        return Err(AppError::invalid_input("工作流校验失败，已阻止运行。").details(details));
    }
    let run_id = uuid::Uuid::new_v4().to_string();
    let redacted_inputs = redact_inputs(&inputs);
    let run = WorkflowRun {
        id: run_id.clone(),
        workflow_id: workflow_id.clone(),
        version,
        state: "running".into(),
        selected_device: selected_device.clone(),
        inputs: Some(redacted_inputs),
        started_at: Some(now_iso()),
        ended_at: None,
        error: None,
    };
    let graph = json!({ "nodes": sanitize_nodes(&nodes), "edges": edges });
    ctx.db.save_run(&run, Some(&graph.to_string()))?;

    let task = TaskRecord {
        id: run_id.clone(),
        kind: "workflow".into(),
        title: format!("运行工作流 {}", workflow_id),
        status: "running".into(),
        device_serial: selected_device.clone(),
        progress: Some(0.0),
        started_at: Some(now_iso()),
        ended_at: None,
        result_ref: None,
        error: None,
    };
    ctx.db.insert_task(&task)?;
    ctx.log_task(&run_id, "info", &format!("工作流 {workflow_id} 开始运行（run {run_id}）")).await;

    let cancel = Arc::new(AtomicBool::new(false));
    let paused = Arc::new(AtomicBool::new(false));
    ctx.runs.lock().await.insert(
        run_id.clone(),
        Arc::new(RunControl {
            cancel: cancel.clone(),
            paused: paused.clone(),
            workflow_id: workflow_id.clone(),
        }),
    );

    let opts = EngineOptions {
        selected_device: selected_device.clone(),
        inputs: inputs.clone(),
        max_concurrency: 4,
        auto_approve,
        resume_outputs,
    };
    let core = new_core(ctx.clone(), run_id.clone(), &nodes, &edges, opts, cancel.clone(), paused.clone());
    let ctx_task = ctx.clone();
    let run_id_task = run_id.clone();
    ctx.emit_with_seq(
        "workflow.run.changed",
        &run_id,
        json!({ "runId": run_id, "workflowId": workflow_id, "state": "running", "startedAt": task.started_at }),
    );
    tokio::spawn(async move {
        let outcome = execute_run(core).await;
        let final_run = WorkflowRun {
            id: run_id_task.clone(),
            workflow_id: workflow_id.clone(),
            version,
            state: outcome.state.clone(),
            selected_device: selected_device.clone(),
            inputs: None,
            started_at: None,
            ended_at: Some(now_iso()),
            error: outcome.error.as_ref().map(|e| e.message.clone()),
        };
        let _ = ctx_task.db.save_run(&final_run, None);
        let thread_task = TaskRecord {
            id: run_id_task.clone(),
            kind: "workflow".into(),
            title: format!("运行工作流 {workflow_id}"),
            status: match outcome.state.as_str() {
                "success" => "success".into(),
                "partial" => "partial".into(),
                "cancelled" => "cancelled".into(),
                _ => "failed".into(),
            },
            device_serial: selected_device.clone(),
            progress: Some(1.0),
            started_at: None,
            ended_at: Some(now_iso()),
            result_ref: Some(run_id_task.clone()),
            error: outcome.error.clone(),
        };
        // update by reconstructing existing task from db to keep started_at
        if let Ok(Some(existing)) = ctx_task.db.get_task(&run_id_task) {
            let mut updated = existing;
            updated.status = thread_task.status.clone();
            updated.ended_at = thread_task.ended_at.clone();
            updated.progress = Some(1.0);
            updated.result_ref = thread_task.result_ref.clone();
            updated.error = thread_task.error.clone();
            let _ = ctx_task.db.update_task(&updated);
            ctx_task
                .emit_with_seq("task.changed", &run_id_task, serde_json::to_value(&updated).unwrap_or_default());
        }
        match &outcome.error {
            Some(err) => ctx_task.log_task(&run_id_task, "error", &format!("工作流结束：{}（{}）", outcome.state, err.message)).await,
            None => ctx_task.log_task(&run_id_task, "success", &format!("工作流结束：{}", outcome.state)).await,
        }
        ctx_task.emit_with_seq(
            "workflow.run.changed",
            &run_id_task,
            json!({
                "runId": run_id_task,
                "workflowId": workflow_id,
                "state": outcome.state,
                "error": outcome.error,
                "endedAt": now_iso(),
                "outputs": outcome.outputs,
            }),
        );
        ctx_task.runs.lock().await.remove(&run_id_task);
        let prefix = format!("{run_id_task}:");
        let mut approvals = ctx_task.approvals.lock().await;
        approvals.retain(|k, _| !k.starts_with(&prefix));
    });

    Ok(run_id)
}

#[tauri::command]
pub async fn workflow_pause(ctx: State<'_, Arc<AppContext>>, run_id: String) -> AppResult<String> {
    let ctx = ctx.inner().clone();
    let runs = ctx.runs.lock().await;
    let control = runs
        .get(&run_id)
        .ok_or_else(|| AppError::not_found("工作流运行不存在或已结束。"))?;
    control.paused.store(true, Ordering::SeqCst);
    ctx.emit_with_seq("workflow.run.changed", &run_id, json!({ "runId": run_id, "state": "paused" }));
    Ok("已请求暂停：当前运行中的节点完成后不再调度新节点。".into())
}

#[tauri::command]
pub async fn workflow_resume(ctx: State<'_, Arc<AppContext>>, run_id: String) -> AppResult<String> {
    let ctx = ctx.inner().clone();
    let runs = ctx.runs.lock().await;
    let control = runs
        .get(&run_id)
        .ok_or_else(|| AppError::not_found("工作流运行不存在或已结束。"))?;
    control.paused.store(false, Ordering::SeqCst);
    ctx.emit_with_seq("workflow.run.changed", &run_id, json!({ "runId": run_id, "state": "running" }));
    Ok("已恢复运行。".into())
}

#[tauri::command]
pub async fn workflow_cancel(ctx: State<'_, Arc<AppContext>>, run_id: String) -> AppResult<String> {
    let ctx = ctx.inner().clone();
    let runs = ctx.runs.lock().await;
    let control = runs
        .get(&run_id)
        .ok_or_else(|| AppError::not_found("工作流运行不存在或已结束。"))?;
    control.cancel.store(true, Ordering::SeqCst);
    control.paused.store(false, Ordering::SeqCst);
    ctx.emit_with_seq("workflow.run.changed", &run_id, json!({ "runId": run_id, "state": "cancelling" }));
    Ok("已请求取消：子进程将被终止，未开始的节点不再执行。".into())
}

#[tauri::command]
pub async fn workflow_approve(
    ctx: State<'_, Arc<AppContext>>,
    run_id: String,
    node_id: String,
    approved: bool,
) -> AppResult<String> {
    let ctx = ctx.inner().clone();
    let key = format!("{run_id}:{node_id}");
    let sender = ctx.approvals.lock().await.remove(&key);
    match sender {
        Some(tx) => {
            let _ = tx.send(approved);
            Ok(if approved { "已批准节点继续执行。".into() } else { "已拒绝该节点。".into() })
        }
        None => Err(AppError::not_found("没有等待中的人工审批请求。")),
    }
}

#[tauri::command]
pub async fn workflow_history(
    ctx: State<'_, Arc<AppContext>>,
    workflow_id: Option<String>,
    limit: Option<i64>,
) -> AppResult<Vec<WorkflowRun>> {
    let ctx = ctx.inner().clone();
    ctx.db.list_runs(workflow_id.as_deref(), limit.unwrap_or(50))
}

#[tauri::command]
pub async fn workflow_run_detail(ctx: State<'_, Arc<AppContext>>, run_id: String) -> AppResult<Value> {
    let ctx = ctx.inner().clone();
    let (run, graph) = ctx
        .db
        .get_run(&run_id)?
        .ok_or_else(|| AppError::not_found("运行记录不存在。"))?;
    let node_runs = ctx.db.list_node_runs(&run_id)?;
    Ok(json!({ "run": run, "nodeRuns": node_runs, "graph": graph }))
}

#[tauri::command]
pub async fn workflow_import(
    json_text: Option<String>,
    document: Option<Value>,
) -> AppResult<Value> {
    let value: Value = match (document, json_text) {
        (Some(doc), _) => doc,
        (None, Some(text)) => serde_json::from_str(&text)
            .map_err(|e| AppError::invalid_input(format!("JSON 解析失败：{e}")))?,
        _ => return Err(AppError::invalid_input("请提供要导入的工作流 JSON。")),
    };
    let schema_version = value
        .get("schemaVersion")
        .or_else(|| value.get("schema_version"))
        .and_then(|v| v.as_i64())
        .unwrap_or(SUPPORTED_SCHEMA_VERSION);
    if schema_version > SUPPORTED_SCHEMA_VERSION || schema_version < 1 {
        return Err(AppError::invalid_input(format!(
            "不支持的工作流 schemaVersion={schema_version}，已拒绝导入。"
        )));
    }
    let name = value
        .get("name")
        .and_then(|v| v.as_str())
        .unwrap_or("导入的工作流")
        .to_string();
    let nodes = value
        .get("nodes")
        .and_then(|v| v.as_array())
        .cloned()
        .ok_or_else(|| AppError::invalid_input("工作流 JSON 缺少 nodes 数组。"))?;
    let edges = value
        .get("edges")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    let report = validate_graph(&nodes, &edges);
    Ok(json!({
        "name": name,
        "schemaVersion": schema_version,
        "nodes": nodes,
        "edges": edges,
        "report": report,
        "autoRun": false,
        "note": "导入仅载入编辑器，不会自动运行。请检查校验结果并显式保存/运行。",
    }))
}

#[tauri::command]
pub async fn workflow_export(ctx: State<'_, Arc<AppContext>>, workflow_id: String) -> AppResult<String> {
    let ctx = ctx.inner().clone();
    let wf = ctx
        .db
        .get_workflow(&workflow_id)?
        .ok_or_else(|| AppError::not_found("工作流不存在。"))?;
    Ok(serde_json::to_string_pretty(&json!({
        "format": "androidtools-workflow",
        "schemaVersion": wf.schema_version,
        "name": wf.name,
        "version": wf.version,
        "nodes": sanitize_nodes(&wf.nodes),
        "edges": wf.edges,
        "exportedAt": now_iso(),
        "requires": ["AndroidTools >= 1.0.0"],
    }))?)
}

#[tauri::command]
pub async fn workflow_recover(
    ctx: State<'_, Arc<AppContext>>,
    run_id: String,
    confirm_non_idempotent: Option<bool>,
) -> AppResult<String> {
    let ctx = ctx.inner().clone();
    let (run, graph) = ctx
        .db
        .get_run(&run_id)?
        .ok_or_else(|| AppError::not_found("运行记录不存在。"))?;
    if run.state != "interrupted" && run.state != "failed" && run.state != "cancelled" {
        return Err(AppError::invalid_input("只有中断/失败/取消的运行可以恢复。"));
    }
    let graph = graph.ok_or_else(|| AppError::not_found("运行记录没有保存工作流图。"))?;
    let nodes = graph.get("nodes").and_then(|v| v.as_array()).cloned().unwrap_or_default();
    let edges = graph.get("edges").and_then(|v| v.as_array()).cloned().unwrap_or_default();
    let parsed = parse_nodes(&nodes);

    let node_runs = ctx.db.list_node_runs(&run_id)?;
    let mut completed: HashMap<String, Value> = HashMap::new();
    for record in node_runs {
        if (record.state == "success" || record.state == "partial") {
            if let Some(out) = record.output {
                completed.insert(record.node_id, out);
            }
        }
    }
    let mut needs_confirmation: Vec<String> = Vec::new();
    for node in &parsed {
        let idempotent = catalog_for(&node.node_type).map(|d| d.idempotent).unwrap_or(true);
        if !idempotent && !completed.contains_key(&node.id) && node.node_type != "start" {
            needs_confirmation.push(node.id.clone());
        }
    }
    if !needs_confirmation.is_empty() && confirm_non_idempotent != Some(true) {
        return Err(AppError::new(
            "RECOVERY_CONFIRMATION_REQUIRED",
            "恢复运行需要确认可能已产生副作用的非幂等节点。",
        )
        .details(format!("未完成且非幂等的节点：{}", needs_confirmation.join(", ")))
        .hint("确认后以 confirmNonIdempotent=true 重试恢复"));
    }
    let new_run_id = start_workflow_run(
        ctx,
        run.workflow_id.clone(),
        run.version,
        nodes,
        edges,
        run.selected_device.clone(),
        run.inputs.clone().unwrap_or_else(|| json!({})),
        false,
        completed,
    )
    .await?;
    Ok(new_run_id)
}

#[tauri::command]
pub async fn workflow_templates_validate() -> AppResult<Value> {
    let mut results = Vec::new();
    for t in templates() {
        let nodes = t["nodes"].as_array().cloned().unwrap_or_default();
        let edges = t["edges"].as_array().cloned().unwrap_or_default();
        let report = validate_graph(&nodes, &edges);
        results.push(json!({ "id": t["id"], "name": t["name"], "valid": report.valid, "errors": report.errors }));
    }
    Ok(json!({ "templates": results }))
}

#[allow(dead_code)]
fn _use_bool_field(v: &Value) -> bool {
    bool_field(v, "x")
}
