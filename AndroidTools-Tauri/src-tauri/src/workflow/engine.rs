use crate::context::AppContext;
use crate::db::now_iso;
use crate::domain::{resolve_device, NodeRun};
use crate::error::{AppError, AppResult};
use crate::security::{validate_serial, shell_quote};
use crate::services::files::FilesService;
use crate::services::apk::ApkService;
use crate::workflow::{bool_field, parse_edges, parse_nodes, ParsedEdge, ParsedNode};
use serde_json::{json, Map, Value};
use std::collections::{HashMap, HashSet, VecDeque};
use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::Mutex;
use tokio::task::JoinSet;

#[derive(Clone)]
pub struct EngineOptions {
    pub selected_device: Option<String>,
    pub inputs: Value,
    pub max_concurrency: usize,
    pub auto_approve: bool,
    pub resume_outputs: HashMap<String, Value>,
}

impl Default for EngineOptions {
    fn default() -> Self {
        Self {
            selected_device: None,
            inputs: json!({}),
            max_concurrency: 4,
            auto_approve: false,
            resume_outputs: HashMap::new(),
        }
    }
}

pub struct EngineCore {
    pub ctx: Arc<AppContext>,
    pub run_id: String,
    pub opts: EngineOptions,
    pub cancel: Arc<AtomicBool>,
    pub paused: Arc<AtomicBool>,
    pub outputs: Mutex<HashMap<String, Value>>,
    pub nodes: HashMap<String, ParsedNode>,
    pub edges: Vec<ParsedEdge>,
    pub depth_limit: usize,
}

#[derive(Clone, Debug)]
pub struct RunOutcome {
    pub state: String,
    pub error: Option<AppError>,
    pub outputs: Value,
}

#[derive(Clone)]
struct NodeOutcome {
    status: String,
    output: Value,
    error: Option<AppError>,
    continue_on_error: bool,
}

#[derive(Clone)]
struct Seed {
    active: bool,
    source_id: String,
    value: Value,
}

struct Scope {
    node_ids: HashSet<String>,
    edges: Vec<ParsedEdge>,
}

struct ScopeResult {
    outcomes: HashMap<String, NodeOutcome>,
    first_error: Option<AppError>,
    any_partial: bool,
    cancelled: bool,
}

pub fn new_core(
    ctx: Arc<AppContext>,
    run_id: String,
    nodes_json: &[Value],
    edges_json: &[Value],
    opts: EngineOptions,
    cancel: Arc<AtomicBool>,
    paused: Arc<AtomicBool>,
) -> Arc<EngineCore> {
    let parsed_nodes = parse_nodes(nodes_json);
    let mut nodes = HashMap::new();
    for n in parsed_nodes {
        nodes.insert(n.id.clone(), n);
    }
    let initial_outputs = opts.resume_outputs.clone();
    Arc::new(EngineCore {
        ctx,
        run_id,
        opts,
        cancel,
        paused,
        outputs: Mutex::new(initial_outputs),
        nodes,
        edges: parse_edges(edges_json),
        depth_limit: 6,
    })
}

pub async fn execute_run(core: Arc<EngineCore>) -> RunOutcome {
    let node_ids: HashSet<String> = core.nodes.keys().cloned().collect();
    let mut seeds: HashMap<String, Vec<Seed>> = HashMap::new();
    for (id, node) in &core.nodes {
        if node.node_type == "start" {
            seeds.insert(
                id.clone(),
                vec![Seed { active: true, source_id: "start".into(), value: core.opts.inputs.clone() }],
            );
        }
    }
    let scope = Scope { node_ids, edges: core.edges.clone() };
    let result = execute_scope(core.clone(), scope, HashMap::new(), seeds, 0).await;
    let mut outputs = core.outputs.lock().await.clone();
    let outcome = match result {
        Err(err) => {
            let cancelled = err.code == "CANCELLED";
            if cancelled {
                let _ = core.ctx.db.save_run(
                    &crate::domain::WorkflowRun {
                        id: core.run_id.clone(),
                        workflow_id: String::new(),
                        version: 0,
                        state: "cancelled".into(),
                        selected_device: core.opts.selected_device.clone(),
                        inputs: None,
                        started_at: None,
                        ended_at: Some(now_iso()),
                        error: Some(err.message.clone()),
                    },
                    None,
                );
            }
            RunOutcome {
                state: if cancelled { "cancelled".into() } else { "failed".into() },
                error: Some(err),
                outputs: json!(outputs),
            }
        }
        Ok(res) => {
            let cancelled = res.cancelled || core.cancel.load(Ordering::SeqCst);
            let state = if cancelled {
                "cancelled"
            } else if res.first_error.is_some() {
                "failed"
            } else if res.any_partial {
                "partial"
            } else {
                "success"
            };
            let _ = &mut outputs;
            RunOutcome {
                state: state.to_string(),
                error: res.first_error,
                outputs: json!(outputs),
            }
        }
    };
    outcome
}

fn compute_loop_body(loop_id: &str, edges: &[ParsedEdge], node_ids: &HashSet<String>) -> HashSet<String> {
    let mut body = HashSet::new();
    let mut queue: VecDeque<String> = VecDeque::new();
    for e in edges {
        if e.source == loop_id && e.source_handle.as_deref() == Some("item") && node_ids.contains(&e.target) {
            if e.target != loop_id && body.insert(e.target.clone()) {
                queue.push_back(e.target.clone());
            }
        }
    }
    while let Some(current) = queue.pop_front() {
        for e in edges {
            if e.source != current {
                continue;
            }
            if e.target == loop_id || !node_ids.contains(&e.target) {
                continue;
            }
            if body.insert(e.target.clone()) {
                queue.push_back(e.target.clone());
            }
        }
    }
    body
}

fn execute_scope(
    core: Arc<EngineCore>,
    scope: Scope,
    loop_vars: HashMap<String, Value>,
    seeds: HashMap<String, Vec<Seed>>,
    depth: usize,
) -> Pin<Box<dyn Future<Output = AppResult<ScopeResult>> + Send>> {
    Box::pin(async move {
        if depth > core.depth_limit {
            return Err(AppError::new("LOOP_DEPTH", "循环嵌套层级超过限制。"));
        }
        // Remove nodes that belong to a loop body in this scope; they run inside the loop node.
        let mut outer: HashSet<String> = scope.node_ids.clone();
        let mut body_sets: HashMap<String, HashSet<String>> = HashMap::new();
        let loop_ids: Vec<String> = scope
            .node_ids
            .iter()
            .filter(|id| core.nodes.get(*id).map(|n| n.node_type == "loop").unwrap_or(false))
            .cloned()
            .collect();
        for lid in &loop_ids {
            let body = compute_loop_body(lid, &scope.edges, &scope.node_ids);
            for b in &body {
                outer.remove(b);
            }
            body_sets.insert(lid.clone(), body);
        }
        // Edges fully inside the outer scope.
        let outer_edges: Vec<ParsedEdge> = scope
            .edges
            .iter()
            .filter(|e| outer.contains(&e.source) && outer.contains(&e.target))
            .cloned()
            .collect();
        // For a loop node, body edges (loop -> item target, body -> loop, and body internal) are excluded; done edges remain.
        let outer_edges: Vec<ParsedEdge> = outer_edges
            .into_iter()
            .filter(|e| {
                let is_loop = core.nodes.get(&e.source).map(|n| n.node_type == "loop").unwrap_or(false);
                if is_loop && (e.source_handle.as_deref() == Some("item") || e.source_handle.as_deref() == Some("next")) {
                    return false;
                }
                true
            })
            .collect();

        let mut incoming: HashMap<String, Vec<(ParsedEdge, Option<Seed>)>> = HashMap::new();
        for id in &outer {
            incoming.entry(id.clone()).or_default();
        }
        for e in &outer_edges {
            incoming.entry(e.target.clone()).or_default().push((e.clone(), None));
        }
        for (nid, list) in &seeds {
            if outer.contains(nid) {
                for seed in list {
                    // External seed consumes one pending slot, represented as a synthetic incoming entry.
                    incoming.entry(nid.clone()).or_default().push((
                        ParsedEdge {
                            id: format!("seed:{}", nid),
                            source: seed.source_id.clone(),
                            target: nid.clone(),
                            source_handle: None,
                            target_handle: None,
                        },
                        Some(seed.clone()),
                    ));
                }
            }
        }

        let mut pending: HashMap<String, usize> = HashMap::new();
        let mut active_count: HashMap<String, usize> = HashMap::new();
        let mut failed_count: HashMap<String, usize> = HashMap::new();
        let mut active_inputs: HashMap<String, Vec<(String, Value)>> = HashMap::new();
        let mut ready: VecDeque<String> = VecDeque::new();
        let mut initial_outcomes: HashMap<String, NodeOutcome> = HashMap::new();
        let mut skipped_queue: Vec<(String, NodeOutcome)> = Vec::new();

        for nid in &outer {
            let entries = incoming.get(nid).cloned().unwrap_or_default();
            if entries.is_empty() {
                continue; // unreachable / unseeded node
            }
            let mut remain = 0usize;
            for (edge, seed_opt) in &entries {
                if let Some(seed) = seed_opt {
                    if seed.active {
                        *active_count.entry(nid.clone()).or_insert(0) += 1;
                        active_inputs
                            .entry(nid.clone())
                            .or_default()
                            .push((seed.source_id.clone(), seed.value.clone()));
                    }
                } else {
                    let _ = edge;
                    remain += 1;
                }
            }
            pending.insert(nid.clone(), remain);
            if remain == 0 {
                if active_count.get(nid).copied().unwrap_or(0) > 0 {
                    ready.push_back(nid.clone());
                } else {
                    let skipped = NodeOutcome {
                        status: "skipped".into(),
                        output: Value::Null,
                        error: None,
                        continue_on_error: true,
                    };
                    initial_outcomes.insert(nid.clone(), skipped.clone());
                    skipped_queue.push((nid.clone(), skipped));
                }
            }
        }

        struct State {
            outcomes: HashMap<String, NodeOutcome>,
            pending: HashMap<String, usize>,
            active_count: HashMap<String, usize>,
            failed_count: HashMap<String, usize>,
            active_inputs: HashMap<String, Vec<(String, Value)>>,
            ready: VecDeque<String>,
            pending_completions: VecDeque<(String, NodeOutcome)>,
            finished: HashSet<String>,
        }

        let mut running: JoinSet<(String, NodeOutcome)> = JoinSet::new();
        let mut state = State {
            outcomes: initial_outcomes,
            pending,
            active_count,
            failed_count,
            active_inputs,
            ready,
            pending_completions: VecDeque::new(),
            finished: HashSet::new(),
        };
        for item in skipped_queue {
            state.pending_completions.push_back(item);
        }

        let outgoing: HashMap<String, Vec<ParsedEdge>> = {
            let mut map: HashMap<String, Vec<ParsedEdge>> = HashMap::new();
            for e in &outer_edges {
                map.entry(e.source.clone()).or_default().push(e.clone());
            }
            map
        };

        loop {
            // Spawn ready nodes up to concurrency limit unless cancelled.
            while running.len() < core.opts.max_concurrency.max(1) && !core.cancel.load(Ordering::SeqCst) {
                let Some(nid) = state.ready.pop_front() else { break };
                if state.finished.contains(&nid) {
                    continue;
                }
                state.finished.insert(nid.clone());
                if let Some(saved) = core.opts.resume_outputs.get(&nid).cloned() {
                    // Crash recovery: already completed nodes are not re-executed.
                    state.pending_completions.push_back((
                        nid.clone(),
                        NodeOutcome {
                            status: "success".into(),
                            output: saved,
                            error: None,
                            continue_on_error: false,
                        },
                    ));
                    continue;
                }
                let node = match core.nodes.get(&nid) {
                    Some(n) => n.clone(),
                    None => continue,
                };
                let inputs_list = state.active_inputs.get(&nid).cloned().unwrap_or_default();
                let input = match inputs_list.len() {
                    0 => Value::Null,
                    1 => inputs_list[0].1.clone(),
                    _ => {
                        let mut by_node = Map::new();
                        let mut values = Vec::new();
                        for (src, val) in &inputs_list {
                            by_node.insert(src.clone(), val.clone());
                            values.push(val.clone());
                        }
                        json!({ "values": values, "byNode": Value::Object(by_node) })
                    }
                };
                let core_clone = core.clone();
                let lv = loop_vars.clone();
                running.spawn(async move {
                    let outcome = execute_node(core_clone, node, input, lv, depth).await;
                    (nid, outcome)
                });
            }

            if let Some((nid, outcome)) = state.pending_completions.pop_front() {
                // Persist/propagate a skipped or completed outcome.
                if outcome.status != "skipped" {
                    state.outcomes.insert(nid.clone(), outcome.clone());
                }
                if let Some(outs) = outgoing.get(&nid).cloned() {
                    for edge in outs {
                        if let Some(p) = state.pending.get_mut(&edge.target) {
                            if *p == 0 {
                                continue;
                            }
                            *p -= 1;
                        } else {
                            continue;
                        }
                        let active = edge_active(&edge, &outcome);
                        if active {
                            *state.active_count.entry(edge.target.clone()).or_insert(0) += 1;
                            if outcome.status == "failed" && !outcome.continue_on_error {
                                *state.failed_count.entry(edge.target.clone()).or_insert(0) += 1;
                            }
                            state
                                .active_inputs
                                .entry(edge.target.clone())
                                .or_default()
                                .push((nid.clone(), outcome.output.clone()));
                        }
                        let is_join_any = core
                            .nodes
                            .get(&edge.target)
                            .map(|n| n.node_type == "join" && n.data.get("policy").and_then(|v| v.as_str()) == Some("any"))
                            .unwrap_or(false);
                        if is_join_any && active && outcome.status != "failed" {
                            state.pending.insert(edge.target.clone(), 0);
                        }
                        if state.pending.get(&edge.target).copied().unwrap_or(0) > 0 {
                            continue;
                        }
                        if state.finished.contains(&edge.target) {
                            continue;
                        }
                        let active_n = state.active_count.get(&edge.target).copied().unwrap_or(0);
                        let failed_n = state.failed_count.get(&edge.target).copied().unwrap_or(0);
                        if active_n > 0 && failed_n == 0 {
                            if !state.ready.contains(&edge.target) {
                                state.ready.push_back(edge.target.clone());
                            }
                        } else {
                            let skipped = NodeOutcome {
                                status: "skipped".into(),
                                output: Value::Null,
                                error: None,
                                continue_on_error: true,
                            };
                            if state.outcomes.insert(edge.target.clone(), skipped.clone()).is_none() {
                                state.pending_completions.push_back((edge.target.clone(), skipped));
                            }
                        }
                    }
                }
                continue;
            }

            if state.ready.is_empty() && running.is_empty() {
                break;
            }
            if state.ready.is_empty() {
                match running.join_next().await {
                    Some(joined) => {
                        if let Ok((nid, outcome)) = joined {
                            if outcome.status == "success" || outcome.status == "partial" {
                                core.outputs.lock().await.insert(nid.clone(), outcome.output.clone());
                            }
                            state.pending_completions.push_back((nid, outcome));
                        }
                    }
                    None => break,
                }
            }
        }

        // Drain any still-running tasks if loop exited (e.g. cancellation).
        while let Some(joined) = running.join_next().await {
            if let Ok((nid, outcome)) = joined {
                if outcome.status == "success" || outcome.status == "partial" {
                    core.outputs.lock().await.insert(nid.clone(), outcome.output.clone());
                }
                state.outcomes.insert(nid, outcome);
            }
        }

        let mut first_error = None;
        let mut any_partial = false;
        let mut cancelled = core.cancel.load(Ordering::SeqCst);
        for (_, outcome) in &state.outcomes {
            if outcome.status == "partial" {
                any_partial = true;
            }
            if outcome.status == "cancelled" {
                cancelled = true;
            }
            if outcome.status == "failed" && !outcome.continue_on_error && first_error.is_none() {
                first_error = outcome
                    .error
                    .clone()
                    .or_else(|| Some(AppError::new("NODE_FAILED", "节点执行失败")));
            }
        }
        Ok(ScopeResult {
            outcomes: state.outcomes,
            first_error,
            any_partial,
            cancelled,
        })
    })
}

fn edge_active(edge: &ParsedEdge, outcome: &NodeOutcome) -> bool {
    match outcome.status.as_str() {
        "skipped" | "cancelled" => false,
        "failed" => outcome.continue_on_error,
        "success" | "partial" => {
            if let Some(branch) = outcome.output.get("branch").and_then(|b| b.as_str()) {
                let handle = edge.source_handle.as_deref().unwrap_or("");
                // normalize source handle may be prefixed by React Flow with source id? We emit plain handle ids.
                let handle = handle.rsplit('-').next().unwrap_or(handle);
                handle == branch
            } else {
                true
            }
        }
        _ => false,
    }
}

fn execute_node(
    core: Arc<EngineCore>,
    node: ParsedNode,
    input: Value,
    loop_vars: HashMap<String, Value>,
    depth: usize,
) -> Pin<Box<dyn Future<Output = NodeOutcome> + Send>> {
    Box::pin(async move {
        if core.cancel.load(Ordering::SeqCst) {
            return NodeOutcome {
                status: "cancelled".into(),
                output: Value::Null,
                error: Some(AppError::cancelled()),
                continue_on_error: false,
            };
        }
        // Pause gate (runs before each node; loops/pause during waits handled separately).
        while core.paused.load(Ordering::SeqCst) {
            if core.cancel.load(Ordering::SeqCst) {
                return NodeOutcome {
                    status: "cancelled".into(),
                    output: Value::Null,
                    error: Some(AppError::cancelled()),
                    continue_on_error: false,
                };
            }
            tokio::time::sleep(Duration::from_millis(80)).await;
        }

        let idempotent = crate::workflow::catalog_for(&node.node_type).map(|d| d.idempotent).unwrap_or(true);
        let retry_max = crate::workflow::number_or(&node.data, "retryMax", 0.0).clamp(0.0, 5.0) as usize;
        let backoff = crate::workflow::number_or(&node.data, "retryBackoffMs", 400.0).clamp(0.0, 10_000.0) as u64;
        let continue_on_error = node.data.get("onError").and_then(|v| v.as_str()) == Some("continue");
        let max_attempts = retry_max + 1;

        for attempt in 1..=max_attempts {
            if core.cancel.load(Ordering::SeqCst) {
                return NodeOutcome {
                    status: "cancelled".into(),
                    output: Value::Null,
                    error: Some(AppError::cancelled()),
                    continue_on_error: false,
                };
            }
            save_node_run(&core, &node.id, attempt as i64, "running", &input, None, None, true, false);
            emit_node(&core, &node.id, "running", Value::Null, None, attempt as i64);
            let started = Instant::now();
            let result = run_node_once(core.clone(), node.clone(), input.clone(), loop_vars.clone(), depth).await;
            match result {
                Ok(mut output) => {
                    let partial = output.get("__partial").and_then(|v| v.as_bool()) == Some(true);
                    if let Some(obj) = output.as_object_mut() {
                        obj.remove("__partial");
                    }
                    let status = if partial { "partial" } else { "success" };
                    save_node_run(
                        &core,
                        &node.id,
                        attempt as i64,
                        status,
                        &input,
                        Some(&output),
                        None,
                        false,
                        true,
                    );
                    emit_node(&core, &node.id, status, output.clone(), None, attempt as i64);
                    let _ = started;
                    return NodeOutcome {
                        status: status.into(),
                        output,
                        error: None,
                        continue_on_error,
                    };
                }
                Err(err) => {
                    let cancelled = err.code == "CANCELLED";
                    save_node_run(
                        &core,
                        &node.id,
                        attempt as i64,
                        if cancelled { "cancelled" } else { "failed" },
                        &input,
                        None,
                        Some(&err),
                        false,
                        true,
                    );
                    emit_node(&core, &node.id, if cancelled { "cancelled" } else { "failed" }, Value::Null, Some(&err), attempt as i64);
                    if cancelled {
                        return NodeOutcome {
                            status: "cancelled".into(),
                            output: Value::Null,
                            error: Some(err),
                            continue_on_error: false,
                        };
                    }
                    let retry_allowed = attempt < max_attempts && (idempotent || err.retryable || bool_field(&node.data, "retryUnsafe"));
                    if retry_allowed {
                        let wait_ms = backoff.saturating_mul(attempt as u64).min(5000);
                        let deadline = Instant::now() + Duration::from_millis(wait_ms);
                        loop {
                            if core.cancel.load(Ordering::SeqCst) {
                                return NodeOutcome {
                                    status: "cancelled".into(),
                                    output: Value::Null,
                                    error: Some(AppError::cancelled()),
                                    continue_on_error: false,
                                };
                            }
                            if Instant::now() >= deadline {
                                break;
                            }
                            tokio::time::sleep(Duration::from_millis(60)).await;
                        }
                        save_node_run(&core, &node.id, attempt as i64, "retrying", &input, None, Some(&err), false, false);
                        emit_node(&core, &node.id, "retrying", Value::Null, Some(&err), attempt as i64);
                        continue;
                    }
                    return NodeOutcome {
                        status: "failed".into(),
                        output: Value::Null,
                        error: Some(err),
                        continue_on_error,
                    };
                }
            }
        }
        NodeOutcome {
            status: "failed".into(),
            output: Value::Null,
            error: Some(AppError::new("RETRY_EXHAUSTED", "节点重试次数耗尽")),
            continue_on_error,
        }
    })
}

fn save_node_run(
    core: &EngineCore,
    node_id: &str,
    attempt: i64,
    state: &str,
    input: &Value,
    output: Option<&Value>,
    error: Option<&AppError>,
    starting: bool,
    ending: bool,
) {
    let record = NodeRun {
        run_id: core.run_id.clone(),
        node_id: node_id.to_string(),
        attempt,
        state: state.to_string(),
        inputs: if core.opts.inputs == Value::Null { None } else { Some(input.clone()) },
        output: output.cloned(),
        error: error.cloned(),
        started_at: if starting || attempt == 1 { Some(now_iso()) } else { None },
        ended_at: if ending { Some(now_iso()) } else { None },
    };
    let _ = core.ctx.db.upsert_node_run(&record);
}

fn emit_node(core: &EngineCore, node_id: &str, status: &str, output: Value, error: Option<&AppError>, attempt: i64) {
    core.ctx.emit_with_seq(
        "workflow.node.changed",
        &core.run_id,
        json!({
            "runId": core.run_id,
            "nodeId": node_id,
            "status": status,
            "attempt": attempt,
            "output": output,
            "error": error,
        }),
    );
}

struct VarEnv {
    outputs: HashMap<String, Value>,
    inputs: Value,
    loop_vars: HashMap<String, Value>,
}

impl VarEnv {
    async fn new(core: &EngineCore, loop_vars: &HashMap<String, Value>) -> Self {
        Self {
            outputs: core.outputs.lock().await.clone(),
            inputs: core.opts.inputs.clone(),
            loop_vars: loop_vars.clone(),
        }
    }
}

fn traverse<'a>(value: &'a Value, path: &str) -> Value {
    if path.is_empty() {
        return value.clone();
    }
    let mut current = value;
    for part in path.split('.') {
        if part.is_empty() {
            continue;
        }
        match current {
            Value::Object(map) => match map.get(part) {
                Some(next) => current = next,
                None => return Value::Null,
            },
            Value::Array(arr) => match part.parse::<usize>() {
                Ok(idx) => match arr.get(idx) {
                    Some(next) => current = next,
                    None => return Value::Null,
                },
                Err(_) => return Value::Null,
            },
            _ => return Value::Null,
        }
    }
    current.clone()
}

fn resolve_expr(expr: &str, env: &VarEnv) -> Value {
    let expr = expr.trim();
    if expr == "inputs" {
        return env.inputs.clone();
    }
    if let Some(rest) = expr.strip_prefix("inputs.") {
        return traverse(&env.inputs, rest);
    }
    if expr == "loop" {
        return Value::Object(env.loop_vars.clone().into_iter().collect());
    }
    if let Some(rest) = expr.strip_prefix("loop.") {
        return traverse(&Value::Object(env.loop_vars.clone().into_iter().collect()), rest);
    }
    if let Some(rest) = expr.strip_prefix("nodes.") {
        let mut parts = rest.splitn(2, '.');
        let node_id = parts.next().unwrap_or("");
        let rest = parts.next().unwrap_or("");
        let output = env.outputs.get(node_id).cloned().unwrap_or(Value::Null);
        let field_path = rest.strip_prefix("outputs").map(|s| s.trim_start_matches('.')).unwrap_or("");
        return traverse(&output, field_path);
    }
    Value::Null
}

fn resolve_template(raw: &str, env: &VarEnv) -> Value {
    let trimmed = raw.trim();
    if trimmed.starts_with("${") && trimmed.ends_with('}') && trimmed.matches("${").count() == 1 && !trimmed[2..trimmed.len() - 1].contains('}') {
        return resolve_expr(&trimmed[2..trimmed.len() - 1], env);
    }
    if !raw.contains("${") {
        return Value::String(raw.to_string());
    }
    let re = regex::Regex::new(r"\$\{([^}]+)\}").unwrap();
    let result = re.replace_all(raw, |caps: &regex::Captures| {
        let val = resolve_expr(&caps[1], env);
        match val {
            Value::String(s) => s,
            Value::Null => String::new(),
            other => other.to_string(),
        }
    });
    Value::String(result.to_string())
}

fn resolve_data_value(value: &Value, env: &VarEnv) -> Value {
    match value {
        Value::String(s) => resolve_template(s, env),
        Value::Array(items) => Value::Array(items.iter().map(|v| resolve_data_value(v, env)).collect()),
        Value::Object(map) => Value::Object(
            map.iter()
                .map(|(k, v)| (k.clone(), resolve_data_value(v, env)))
                .collect(),
        ),
        other => other.clone(),
    }
}

fn field(data: &Value, key: &str, env: &VarEnv) -> Value {
    match data.get(key) {
        Some(v) => resolve_data_value(v, env),
        None => Value::Null,
    }
}

fn field_str(data: &Value, key: &str, env: &VarEnv) -> String {
    match field(data, key, env) {
        Value::String(s) => s,
        Value::Null => String::new(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => n.to_string(),
        other => other.to_string(),
    }
}

fn input_path(input: &Value) -> Option<String> {
    match input {
        Value::String(s) if !s.trim().is_empty() => Some(s.trim().to_string()),
        Value::Object(map) => ["apkPath", "path", "outputPath", "outputDir", "projectDir", "signedApk", "file"]
            .iter()
            .find_map(|k| map.get(*k).and_then(|v| v.as_str()).filter(|s| !s.trim().is_empty()).map(|s| s.to_string())),
        _ => None,
    }
}

async fn resolve_device_serial(core: &Arc<EngineCore>, data: &Value, env: &VarEnv) -> AppResult<String> {
    let explicit = field_str(data, "deviceSerial", env);
    if !explicit.trim().is_empty() {
        return validate_serial(&explicit);
    }
    if let Some(selected) = &core.opts.selected_device {
        if !selected.trim().is_empty() {
            return validate_serial(selected);
        }
    }
    let devices = core.ctx.adb.list_devices().await?;
    let device = resolve_device(&devices, None)?;
    validate_serial(&device.serial)
}

async fn handler_requires_device(core: &Arc<EngineCore>, data: &Value, env: &VarEnv) -> AppResult<String> {
    resolve_device_serial(core, data, env).await
}

fn list_from_field(value: Value) -> Vec<String> {
    match value {
        Value::Array(arr) => arr
            .iter()
            .filter_map(|v| match v {
                Value::String(s) if !s.trim().is_empty() => Some(s.trim().to_string()),
                _ => None,
            })
            .collect(),
        Value::String(s) => {
            let trimmed = s.trim();
            if trimmed.starts_with('[') {
                serde_json::from_str::<Vec<String>>(trimmed).unwrap_or_default()
            } else if trimmed.is_empty() {
                Vec::new()
            } else {
                vec![trimmed.to_string()]
            }
        }
        _ => Vec::new(),
    }
}

fn run_node_once(
    core: Arc<EngineCore>,
    node: ParsedNode,
    input: Value,
    loop_vars: HashMap<String, Value>,
    depth: usize,
) -> Pin<Box<dyn Future<Output = AppResult<Value>> + Send>> {
    Box::pin(async move {
        let env = VarEnv::new(&core, &loop_vars).await;
        let data = &node.data;
        let node_type = node.node_type.as_str();
        match node_type {
            "start" => {
                let defaults = field(data, "inputs", &env);
                let merged = match (core.opts.inputs.as_object(), defaults.as_object()) {
                    (Some(a), Some(b)) => {
                        let mut map = b.clone();
                        for (k, v) in a {
                            map.insert(k.clone(), v.clone());
                        }
                        Value::Object(map)
                    }
                    _ => core.opts.inputs.clone(),
                };
                Ok(json!({ "inputs": merged }))
            }
            "end" => Ok(input),
            "select_device" => {
                let explicit = field_str(data, "serial", &env);
                let devices = core.ctx.adb.list_devices().await?;
                let selected = if !explicit.trim().is_empty() {
                    Some(explicit.trim().to_string())
                } else {
                    core.opts.selected_device.clone()
                };
                let device = resolve_device(&devices, selected.as_deref())?;
                let device = device.clone();
                Ok(json!({
                    "serial": device.serial,
                    "model": device.model,
                    "state": device.state,
                    "device": device,
                }))
            }
            "device_info" => {
                let serial = handler_requires_device(&core, data, &env).await?;
                let info = core.ctx.adb.device_info(&serial).await?;
                Ok(serde_json::to_value(info)?)
            }
            "connect_pair" => {
                let mode = field_str(data, "mode", &env);
                let address = field_str(data, "address", &env);
                if mode == "pair" {
                    let code = field_str(data, "pairingCode", &env);
                    if code.trim().is_empty() {
                        return Err(AppError::invalid_input("配对模式需要 pairingCode。"));
                    }
                    let msg = core.ctx.adb.pair(&address, &code).await?;
                    Ok(json!({ "address": address, "paired": true, "message": msg }))
                } else {
                    let msg = core.ctx.adb.connect(&address, Some(core.cancel.clone())).await?;
                    Ok(json!({ "address": address, "connected": true, "message": msg }))
                }
            }
            "apk_import" => {
                let mut path = field_str(data, "path", &env);
                if path.trim().is_empty() {
                    path = input_path(&input).unwrap_or_default();
                }
                if path.trim().is_empty() {
                    return Err(AppError::invalid_input("缺少 APK 路径。"));
                }
                let inspect = core.ctx.apk.inspect(&path).await?;
                let mut value = serde_json::to_value(inspect)?;
                if let Some(obj) = value.as_object_mut() {
                    obj.insert("path".into(), json!(path));
                    obj.insert("apkPath".into(), json!(path));
                }
                Ok(value)
            }
            "apk_analyze" => {
                let path = input_path(&input).ok_or_else(|| AppError::invalid_input("分析节点缺少上游 APK 路径。"))?;
                let inspect = core.ctx.apk.inspect(&path).await?;
                let mut value = serde_json::to_value(inspect)?;
                if let Some(obj) = value.as_object_mut() {
                    obj.insert("path".into(), json!(path));
                    obj.insert("apkPath".into(), json!(path));
                }
                Ok(value)
            }
            "jadx_decompile" => {
                let apk = input_path(&input).ok_or_else(|| AppError::invalid_input("jadx 节点缺少上游 APK。"))?;
                let output_dir = field_str(data, "outputDir", &env);
                let outcome = core.ctx.apk.jadx_decompile(&apk, &output_dir, Some(core.cancel.clone())).await?;
                let partial = outcome.status == "partial";
                let mut value = json!({
                    "path": outcome.output_dir,
                    "outputDir": outcome.output_dir,
                    "status": outcome.status,
                    "errorCount": outcome.error_count,
                    "message": outcome.message,
                    "log": outcome.log,
                });
                if partial {
                    value["__partial"] = json!(true);
                }
                Ok(value)
            }
            "apktool_decode" => {
                let apk = input_path(&input).ok_or_else(|| AppError::invalid_input("apktool 解码缺少上游 APK。"))?;
                let output_dir = field_str(data, "outputDir", &env);
                let msg = core.ctx.apk.apktool_decode(&apk, &output_dir, Some(core.cancel.clone())).await?;
                Ok(json!({ "path": output_dir, "projectDir": output_dir, "message": msg }))
            }
            "apktool_build" => {
                let project = field_str(data, "projectDir", &env);
                let output_apk = field_str(data, "outputApk", &env);
                let msg = core.ctx.apk.apktool_build(&project, &output_apk, Some(core.cancel.clone())).await?;
                Ok(json!({ "path": output_apk, "apkPath": output_apk, "message": msg }))
            }
            "zipalign" => {
                let input_apk = input_path(&input).ok_or_else(|| AppError::invalid_input("对齐节点缺少上游 APK。"))?;
                let output_apk = field_str(data, "outputApk", &env);
                let msg = core.ctx.apk.align(&input_apk, &output_apk).await?;
                Ok(json!({ "path": output_apk, "apkPath": output_apk, "message": msg }))
            }
            "sign" => {
                let input_apk = input_path(&input).ok_or_else(|| AppError::invalid_input("签名节点缺少上游 APK。"))?;
                let keystore = field_str(data, "keystore", &env);
                let alias = field_str(data, "alias", &env);
                let password = field_str(data, "keystorePassword", &env);
                let key_password = field_str(data, "keyPassword", &env);
                let output_apk = field_str(data, "outputApk", &env);
                let outcome = core
                    .ctx
                    .apk
                    .sign(
                        &input_apk,
                        &keystore,
                        &alias,
                        &password,
                        if key_password.is_empty() { None } else { Some(key_password.as_str()) },
                        &output_apk,
                    )
                    .await?;
                Ok(json!({
                    "path": outcome.output_path,
                    "apkPath": outcome.output_path,
                    "verified": outcome.verified,
                    "verifyOutput": outcome.verify_output,
                }))
            }
            "verify" => {
                let apk = input_path(&input).ok_or_else(|| AppError::invalid_input("验签节点缺少上游 APK。"))?;
                let output = core.ctx.apk.verify(&apk).await?;
                Ok(json!({ "path": apk, "apkPath": apk, "verified": true, "output": output }))
            }
            "apk_diff" => {
                let left = field_str(data, "left", &env);
                let right = field_str(data, "right", &env);
                let diff = core.ctx.apk.diff(&left, &right).await?;
                Ok(serde_json::to_value(diff)?)
            }
            "install" => {
                let serial = handler_requires_device(&core, data, &env).await?;
                let mut apk = field_str(data, "apkPath", &env);
                if apk.trim().is_empty() {
                    apk = input_path(&input).unwrap_or_default();
                }
                if apk.trim().is_empty() {
                    return Err(AppError::invalid_input("安装节点缺少 APK 路径。"));
                }
                let msg = core.ctx.adb.install(&serial, &apk).await?;
                Ok(json!({ "serial": serial, "apkPath": apk, "message": msg }))
            }
            "uninstall" => {
                let serial = handler_requires_device(&core, data, &env).await?;
                let package = field_str(data, "package", &env);
                let confirmed = field(data, "confirmed", &env) == json!(true);
                let msg = core.ctx.apps.uninstall(&serial, &package, confirmed).await?;
                Ok(json!({ "serial": serial, "package": package, "message": msg }))
            }
            "clear_data" => {
                let serial = handler_requires_device(&core, data, &env).await?;
                let package = field_str(data, "package", &env);
                let confirmed = field(data, "confirmed", &env) == json!(true);
                let msg = core.ctx.apps.clear_data(&serial, &package, confirmed).await?;
                Ok(json!({ "serial": serial, "package": package, "message": msg }))
            }
            "extract_apk" => {
                let serial = handler_requires_device(&core, data, &env).await?;
                let package = field_str(data, "package", &env);
                let output_dir = field_str(data, "outputDir", &env);
                let results = core.ctx.apps.extract(&serial, &package, &output_dir).await?;
                let apk_path = results
                    .iter()
                    .filter_map(|r| r.output_path.clone())
                    .find(|p| p.ends_with(".apk"))
                    .unwrap_or_default();
                Ok(json!({
                    "dir": output_dir,
                    "results": results,
                    "apkPath": apk_path,
                    "package": package,
                    "branch": Value::Null,
                }))
            }
            "push" => {
                let serial = handler_requires_device(&core, data, &env).await?;
                let paths = list_from_field(field(data, "localPaths", &env));
                let remote_dir = field_str(data, "remoteDir", &env);
                let conflict = {
                    let c = field_str(data, "conflict", &env);
                    if c.is_empty() { "overwrite".into() } else { c }
                };
                let results = core.ctx.files.push(&serial, &paths, &remote_dir, &conflict, Some(core.cancel.clone())).await?;
                let all_ok = results.iter().all(|r| r.ok);
                let any_ok = results.iter().any(|r| r.ok);
                if !any_ok && !results.is_empty() {
                    let details = results.iter().map(|r| format!("{}: {}", r.path, r.message)).collect::<Vec<_>>().join("\n");
                    return Err(AppError::new("PUSH_FAILED", "所有文件推送失败").details(details).retryable());
                }
                let mut out = json!({ "serial": serial, "results": results, "ok": all_ok });
                if !all_ok {
                    out["__partial"] = json!(true);
                }
                Ok(out)
            }
            "pull" => {
                let serial = handler_requires_device(&core, data, &env).await?;
                let paths = list_from_field(field(data, "remotePaths", &env));
                let local_dir = field_str(data, "localDir", &env);
                let conflict = {
                    let c = field_str(data, "conflict", &env);
                    if c.is_empty() { "rename".into() } else { c }
                };
                let results = core.ctx.files.pull(&serial, &paths, &local_dir, &conflict, Some(core.cancel.clone())).await?;
                let all_ok = results.iter().all(|r| r.ok);
                let any_ok = results.iter().any(|r| r.ok);
                if !any_ok && !results.is_empty() {
                    let details = results.iter().map(|r| format!("{}: {}", r.path, r.message)).collect::<Vec<_>>().join("\n");
                    return Err(AppError::new("PULL_FAILED", "所有文件拉取失败").details(details).retryable());
                }
                let mut out = json!({ "serial": serial, "results": results, "ok": all_ok });
                if !all_ok {
                    out["__partial"] = json!(true);
                }
                Ok(out)
            }
            "list_files" => {
                let side = field_str(data, "side", &env);
                let path = field_str(data, "path", &env);
                if side == "local" {
                    let items = FilesService::list_local(&path)?;
                    Ok(json!({ "items": items, "count": items.len() }))
                } else {
                    let serial = handler_requires_device(&core, data, &env).await?;
                    let items = core.ctx.files.list_remote(&serial, &path).await?;
                    Ok(json!({ "items": items, "count": items.len() }))
                }
            }
            "screenshot" => {
                let serial = handler_requires_device(&core, data, &env).await?;
                let dest_dir = field_str(data, "destDir", &env);
                let result = core.ctx.media.screenshot(&serial, &dest_dir).await?;
                Ok(json!({
                    "path": result.output_path,
                    "outputPath": result.output_path,
                    "message": result.message,
                }))
            }
            "screenrecord" => {
                let serial = handler_requires_device(&core, data, &env).await?;
                let dest_dir = field_str(data, "destDir", &env);
                let duration = crate::workflow::number_or(&field(data, "durationSec", &env), "value", 10.0);
                let duration = if duration <= 0.0 {
                    field(data, "durationSec", &env).as_f64().or_else(|| field(data, "durationSec", &env).as_str().and_then(|s| s.parse().ok())).unwrap_or(10.0)
                } else { duration };
                let result = core.ctx.media.record(&serial, &dest_dir, duration as u32, 4_000_000, Some(core.cancel.clone())).await?;
                if !result.ok {
                    return Err(AppError::new("RECORD_FAILED", result.message));
                }
                Ok(json!({
                    "path": result.output_path,
                    "outputPath": result.output_path,
                    "message": result.message,
                }))
            }
            "shell_command" => {
                let serial = handler_requires_device(&core, data, &env).await?;
                let template = field_str(data, "template", &env);
                let arg = field_str(data, "arg", &env);
                let command = match template.as_str() {
                    "device_props" => {
                        let prop = if arg.trim().is_empty() { "ro.product.model".to_string() } else { arg.trim().to_string() };
                        if !prop.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-')) {
                            return Err(AppError::invalid_input("属性名包含非法字符。"));
                        }
                        format!("getprop {}", shell_quote(&prop))
                    }
                    "third_party_packages" => "pm list packages -3".to_string(),
                    "battery_status" => "dumpsys battery".to_string(),
                    "screen_size" => "wm size".to_string(),
                    _ => return Err(AppError::invalid_input("不支持的预定义命令模板。")),
                };
                let output = core.ctx.adb.shell_string(&serial, &command, Some(60_000)).await?;
                Ok(json!({ "template": template, "output": output, "serial": serial }))
            }
            "parse_json" => {
                let mut value = input.clone();
                if let Value::String(s) = &value {
                    if let Ok(parsed) = serde_json::from_str::<Value>(s) {
                        value = parsed;
                    }
                }
                let path = field_str(data, "path", &env);
                Ok(traverse(&value, &path))
            }
            "condition" => {
                let left = field(data, "left", &env);
                let operator = field_str(data, "operator", &env);
                let right = field(data, "right", &env);
                let left_str = match &left {
                    Value::String(s) => s.clone(),
                    Value::Null => String::new(),
                    other => other.to_string(),
                };
                let right_str = match &right {
                    Value::String(s) => s.clone(),
                    Value::Null => String::new(),
                    other => other.to_string(),
                };
                let result = match operator.as_str() {
                    "eq" => left_str.trim() == right_str.trim() || left_str == right_str,
                    "ne" => left_str != right_str,
                    "gt" => left_str.trim().parse::<f64>().ok().zip(right_str.trim().parse::<f64>().ok()).map(|(a, b)| a > b).unwrap_or(false),
                    "lt" => left_str.trim().parse::<f64>().ok().zip(right_str.trim().parse::<f64>().ok()).map(|(a, b)| a < b).unwrap_or(false),
                    "contains" => left_str.contains(&right_str),
                    "truthy" => match &left {
                        Value::Bool(b) => *b,
                        Value::Number(n) => n.as_f64().unwrap_or(0.0) != 0.0,
                        Value::String(s) => !s.trim().is_empty() && s != "false" && s != "0",
                        Value::Null => false,
                        Value::Array(a) => !a.is_empty(),
                        Value::Object(o) => !o.is_empty(),
                    },
                    "exists" => !left.is_null() && left_str != "null",
                    _ => return Err(AppError::invalid_input("不支持的比较运算符。")),
                };
                Ok(json!({ "branch": if result { "true" } else { "false" }, "result": result, "left": left, "right": right }))
            }
            "switch" => {
                let value = field(data, "value", &env);
                let match_value = field(data, "matchValue", &env);
                let matched = match (&value, &match_value) {
                    (Value::String(a), Value::String(b)) => a.trim() == b.trim(),
                    _ => value == match_value,
                };
                Ok(json!({
                    "branch": if matched { "case1" } else { "default" },
                    "matched": matched,
                    "value": value,
                }))
            }
            "loop" => {
                let items_raw = field(data, "items", &env);
                let mut items: Vec<Value> = Vec::new();
                match &items_raw {
                    Value::Array(arr) => items = arr.clone(),
                    Value::String(s) if !s.trim().is_empty() && s.trim() != "[]" => {
                        match serde_json::from_str::<Value>(s.trim()) {
                            Ok(Value::Array(arr)) => items = arr,
                            _ => {
                                let count = crate::workflow::number_or(data, "count", 0.0);
                                if count > 0.0 {
                                    items = (0..(count as usize)).map(|i| json!(i)).collect();
                                } else {
                                    return Err(AppError::invalid_input("Loop 的 items 必须是数组或提供 count。"));
                                }
                            }
                        }
                    }
                    _ => {
                        let count = crate::workflow::number_or(data, "count", 0.0);
                        if count > 0.0 {
                            items = (0..(count as usize)).map(|i| json!(i)).collect();
                        }
                    }
                }
                let max_iterations = crate::workflow::number_or(data, "maxIterations", 100.0).clamp(1.0, 100.0) as usize;
                if items.len() > max_iterations {
                    return Err(AppError::invalid_input(format!(
                        "循环次数 {} 超过 maxIterations={}。",
                        items.len(),
                        max_iterations
                    )));
                }
                let body = compute_loop_body(&node.id, &core.edges, &core.nodes.keys().cloned().collect());
                if body.is_empty() {
                    return Err(AppError::invalid_input("Loop 节点没有连接 item 分支。"));
                }
                let body_edges: Vec<ParsedEdge> = core
                    .edges
                    .iter()
                    .filter(|e| (body.contains(&e.source) && body.contains(&e.target)))
                    .cloned()
                    .collect();
                let mut results: Vec<Value> = Vec::new();
                let mut partial_any = false;
                for (index, item) in items.iter().enumerate() {
                    if core.cancel.load(Ordering::SeqCst) {
                        return Err(AppError::cancelled());
                    }
                    while core.paused.load(Ordering::SeqCst) {
                        if core.cancel.load(Ordering::SeqCst) {
                            return Err(AppError::cancelled());
                        }
                        tokio::time::sleep(Duration::from_millis(80)).await;
                    }
                    let mut vars = loop_vars.clone();
                    vars.insert("index".into(), json!(index));
                    vars.insert("item".into(), item.clone());
                    let mut body_seeds: HashMap<String, Vec<Seed>> = HashMap::new();
                    for e in &core.edges {
                        if e.source == node.id && e.source_handle.as_deref() == Some("item") && body.contains(&e.target) {
                            body_seeds.entry(e.target.clone()).or_default().push(Seed {
                                active: true,
                                source_id: node.id.clone(),
                                value: item.clone(),
                            });
                        }
                    }
                    let scope = Scope { node_ids: body.clone(), edges: body_edges.clone() };
                    let res = execute_scope(core.clone(), scope, vars, body_seeds, depth + 1).await?;
                    if res.cancelled {
                        return Err(AppError::cancelled());
                    }
                    if res.any_partial {
                        partial_any = true;
                    }
                    if let Some(err) = res.first_error {
                        return Err(err);
                    }
                    let snapshot: Map<String, Value> = res
                        .outcomes
                        .iter()
                        .filter(|(_, o)| o.status == "success" || o.status == "partial")
                        .map(|(k, o)| (k.clone(), o.output.clone()))
                        .collect();
                    results.push(json!({ "index": index, "item": item, "nodes": Value::Object(snapshot) }));
                }
                let mut out = json!({
                    "branch": "done",
                    "iterations": items.len(),
                    "results": results,
                });
                if partial_any {
                    out["__partial"] = json!(true);
                }
                let _ = &mut partial_any;
                Ok(out)
            }
            "parallel" => Ok(input),
            "join" => Ok(input),
            "delay" => {
                let ms = crate::workflow::number_or(data, "ms", 0.0).clamp(0.0, 60_000.0) as u64;
                let deadline = Instant::now() + Duration::from_millis(ms);
                loop {
                    if core.cancel.load(Ordering::SeqCst) {
                        return Err(AppError::cancelled());
                    }
                    if Instant::now() >= deadline {
                        break;
                    }
                    tokio::time::sleep(Duration::from_millis(50)).await;
                }
                Ok(json!({ "delayedMs": ms }))
            }
            "approval" => {
                let message = field_str(data, "message", &env);
                let timeout_sec = crate::workflow::number_or(data, "timeoutSec", 300.0).clamp(1.0, 3600.0) as u64;
                if core.opts.auto_approve {
                    return Ok(json!({ "approved": true, "autoApproved": true, "message": message }));
                }
                let key = format!("{}:{}", core.run_id, node.id);
                let (tx, mut rx) = tokio::sync::oneshot::channel::<bool>();
                core.ctx.approvals.lock().await.insert(key.clone(), tx);
                emit_node(&core, &node.id, "waiting_approval", json!({ "message": message }), None, 1);
                let deadline = Instant::now() + Duration::from_secs(timeout_sec);
                let approved = loop {
                    if core.cancel.load(Ordering::SeqCst) {
                        core.ctx.approvals.lock().await.remove(&key);
                        return Err(AppError::cancelled());
                    }
                    if Instant::now() >= deadline {
                        core.ctx.approvals.lock().await.remove(&key);
                        return Err(AppError::new("APPROVAL_TIMEOUT", "等待人工审批超时。"));
                    }
                    tokio::select! {
                        res = &mut rx => break res.unwrap_or(false),
                        _ = tokio::time::sleep(Duration::from_millis(100)) => {}
                    }
                };
                core.ctx.approvals.lock().await.remove(&key);
                if approved {
                    Ok(json!({ "approved": true, "message": message }))
                } else {
                    Err(AppError::new("APPROVAL_DENIED", "用户拒绝或取消了审批。"))
                }
            }
            "export_report" => {
                let output_path = field_str(data, "outputPath", &env);
                let format = field_str(data, "format", &env);
                if output_path.trim().is_empty() {
                    return Err(AppError::invalid_input("报告输出路径不能为空。"));
                }
                let path = std::path::PathBuf::from(&output_path);
                if let Some(parent) = path.parent() {
                    std::fs::create_dir_all(parent)?;
                }
                let outputs = core.outputs.lock().await.clone();
                let content = if format == "md" {
                    let mut md = format!("# AndroidTools 工作流报告\n\n运行 ID：{}\n时间：{}\n\n", core.run_id, now_iso());
                    for (nid, out) in &outputs {
                        md.push_str(&format!("## 节点 {nid}\n\n```json\n{}\n```\n\n", serde_json::to_string_pretty(out).unwrap_or_default()));
                    }
                    md
                } else {
                    serde_json::to_string_pretty(&json!({
                        "runId": core.run_id,
                        "generatedAt": now_iso(),
                        "outputs": outputs,
                        "input": input,
                    }))?
                };
                std::fs::write(&path, content)?;
                Ok(json!({ "path": output_path, "outputPath": output_path }))
            }
            other => Err(AppError::new("UNSUPPORTED_NODE", format!("不支持的节点类型：{other}"))),
        }
    })
}

/// Static dry-run preview: validates and previews commands without invoking any Runner.
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DryRunStep {
    pub node_id: String,
    pub node_type: String,
    pub side_effect: bool,
    pub risk_level: String,
    pub preview_command: Option<String>,
    pub requires_device: bool,
    pub notes: Vec<String>,
}

pub fn dry_run_preview(nodes_json: &[Value], edges_json: &[Value], selected_device: Option<&str>) -> Vec<DryRunStep> {
    let nodes = parse_nodes(nodes_json);
    let edges = parse_edges(edges_json);
    let mut steps = Vec::new();
    for node in nodes {
        let Some(def) = crate::workflow::catalog_for(&node.node_type) else { continue };
        let data = &node.data;
        let s = |k: &str| data.get(k).and_then(|v| v.as_str()).unwrap_or("").to_string();
        let mut notes = Vec::new();
        let requires_device = matches!(
            node.node_type.as_str(),
            "select_device" | "device_info" | "connect_pair" | "install" | "uninstall" | "clear_data"
                | "extract_apk" | "push" | "pull" | "list_files" | "screenshot" | "screenrecord" | "shell_command"
        ) && node.node_type != "select_device";
        let preview = match node.node_type.as_str() {
            "select_device" => Some(format!("adb devices -l  # {}", if selected_device.unwrap_or("").is_empty() { "auto resolve single connected device" } else { selected_device.unwrap_or("") })),
            "device_info" => Some("adb -s <serial> shell getprop ro.product.model; dumpsys battery; cat /proc/meminfo".into()),
            "connect_pair" => if s("mode") == "pair" {
                Some(format!("adb pair {} <pairing-code redacted>", s("address")))
            } else {
                Some(format!("adb connect {}", s("address")))
            },
            "jadx_decompile" => Some(format!("jadx --show-bad-code --log-level error -d {} <apk>", s("outputDir"))),
            "apktool_decode" => Some(format!("apktool d -f <apk> -o {}", s("outputDir"))),
            "apktool_build" => Some(format!("apktool b {} -o {} -f", s("projectDir"), s("outputApk"))),
            "zipalign" => Some(format!("zipalign -f -p 4 <apk> {}", s("outputApk"))),
            "sign" => Some(format!("apksigner sign --ks {} --ks-key-alias {} --ks-pass env:ANDROIDTOOLS_KS_PASS --out {} <apk>", s("keystore"), s("alias"), s("outputApk"))),
            "verify" => Some("apksigner verify --verbose --print-certs <apk>".into()),
            "install" => Some("adb -s <serial> install -r <apk>".into()),
            "uninstall" => Some(format!("adb -s <serial> shell pm uninstall {}", s("package"))),
            "clear_data" => Some(format!("adb -s <serial> shell pm clear {}", s("package"))),
            "extract_apk" => Some(format!("adb -s <serial> shell pm path {} → adb pull <remote> {}", s("package"), s("outputDir"))),
            "push" => Some(format!("adb -s <serial> push <local> {}", s("remoteDir"))),
            "pull" => Some(format!("adb -s <serial> pull <remote> {}", s("localDir"))),
            "list_files" => Some(if s("side") == "local" { format!("fs::read_dir {}", s("path")) } else { format!("adb -s <serial> shell ls -1Ap -- {}", s("path")) }),
            "screenshot" => Some("adb -s <serial> exec-out screencap -p".into()),
            "screenrecord" => Some(format!("adb -s <serial> shell screenrecord --time-limit {} --bit-rate 4000000 /sdcard/Download/screenrecord-*.mp4", s("durationSec"))),
            "shell_command" => Some(format!("adb -s <serial> shell <predefined:{}>", s("template"))),
            "apk_import" | "apk_analyze" => Some("APK ZIP 结构校验 / aapt2 dump badging <apk>".into()),
            "apk_diff" => Some("ZIP 条目 SHA-256 差异对比".into()),
            "approval" => Some(format!("等待人工审批：{}", s("message"))),
            "export_report" => Some(format!("write report {}", s("outputPath"))),
            _ => None,
        };
        if def.side_effect {
            notes.push("该节点会在真实运行时产生副作用".into());
        }
        if def.risk_level == "high" {
            notes.push("高风险节点；执行前由后端再次校验确认".into());
        }
        if let Some(edge_count) = Some(edges.iter().filter(|e| e.target == node.id).count()) {
            if data.get("retryMax").and_then(|v| v.as_f64()).unwrap_or(0.0) > 0.0 {
                notes.push(format!("重试策略：最多 {} 次", data.get("retryMax").and_then(|v| v.as_f64()).unwrap_or(0.0)));
            }
            let _ = edge_count;
        }
        if data.get("onError").and_then(|v| v.as_str()) == Some("continue") {
            notes.push("失败后继续后续节点".into());
        }
        steps.push(DryRunStep {
            node_id: node.id,
            node_type: node.node_type,
            side_effect: def.side_effect,
            risk_level: def.risk_level.to_string(),
            preview_command: preview,
            requires_device,
            notes,
        });
    }
    steps
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Database;
    use crate::runtime::process::tests::FakeRunner;
    use crate::runtime::process::RawOutput;
    use crate::services::tools::ToolKind;
    use serde_json::{json, Value};
    use std::time::Duration;

    fn node(id: &str, ty: &str, data: Value) -> Value {
        json!({ "id": id, "type": ty, "data": data, "position": { "x": 0, "y": 0 } })
    }
    fn edge(id: &str, s: &str, sh: &str, t: &str, th: &str) -> Value {
        json!({ "id": id, "source": s, "sourceHandle": sh, "target": t, "targetHandle": th })
    }

    async fn test_ctx(responses: Vec<RawOutput>) -> (Arc<AppContext>, Arc<FakeRunner>, tempfile::TempDir) {
        let db = Arc::new(Database::open_in_memory().unwrap());
        let fake = Arc::new(FakeRunner::new(responses));
        let ctx = AppContext::new(db, fake.clone(), None);
        let tmp = tempfile::tempdir().unwrap();
        let adb = tmp.path().join("adb");
        std::fs::write(&adb, "#!/bin/sh\n").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&adb, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        ctx.tools.set_manual_path(ToolKind::Adb, Some(adb.to_str().unwrap())).unwrap();
        (ctx, fake, tmp)
    }

    fn opts(inputs: Value) -> EngineOptions {
        EngineOptions {
            selected_device: Some("SERIAL1".into()),
            inputs,
            max_concurrency: 4,
            auto_approve: true,
            resume_outputs: HashMap::new(),
        }
    }

    async fn run_graph(
        ctx: Arc<AppContext>,
        nodes: &[Value],
        edges: &[Value],
        options: EngineOptions,
    ) -> RunOutcome {
        let core = new_core(
            ctx,
            "run-test".into(),
            nodes,
            edges,
            options,
            Arc::new(AtomicBool::new(false)),
            Arc::new(AtomicBool::new(false)),
        );
        execute_run(core).await
    }

    #[tokio::test]
    async fn condition_only_runs_matching_branch() {
        let (ctx, fake, _tmp) = test_ctx(vec![]).await;
        let nodes = vec![
            node("s", "start", json!({})),
            node("cond", "condition", json!({"left": "1", "operator": "eq", "right": "1"})),
            node("a", "delay", json!({"ms": 5})),
            node("b", "delay", json!({"ms": 5})),
            node("e", "end", json!({})),
        ];
        let edges = vec![
            edge("e1", "s", "out", "cond", "in"),
            edge("e2", "cond", "true", "a", "in"),
            edge("e3", "cond", "false", "b", "in"),
            edge("e4", "a", "out", "e", "in"),
            edge("e5", "b", "out", "e", "in"),
        ];
        let outcome = run_graph(ctx, &nodes, &edges, opts(json!({}))).await;
        assert_eq!(outcome.state, "success", "{:?}", outcome.error);
        assert!(outcome.outputs.get("a").is_some());
        assert!(outcome.outputs.get("b").is_none(), "inactive branch must be skipped");
        assert!(outcome.outputs.get("e").is_some());
        assert_eq!(fake.call_count(), 0);
    }

    #[tokio::test]
    async fn parallel_branches_join_all() {
        let (ctx, fake, _tmp) = test_ctx(vec![]).await;
        let nodes = vec![
            node("s", "start", json!({})),
            node("par", "parallel", json!({})),
            node("a", "delay", json!({"ms": 20})),
            node("b", "delay", json!({"ms": 20})),
            node("join", "join", json!({"policy": "all"})),
            node("e", "end", json!({})),
        ];
        let edges = vec![
            edge("e1", "s", "out", "par", "in"),
            edge("e2", "par", "out", "a", "in"),
            edge("e3", "par", "out", "b", "in"),
            edge("e4", "a", "out", "join", "in"),
            edge("e5", "b", "out", "join", "in"),
            edge("e6", "join", "out", "e", "in"),
        ];
        let outcome = run_graph(ctx, &nodes, &edges, opts(json!({}))).await;
        assert_eq!(outcome.state, "success", "{:?}", outcome.error);
        let join_out = &outcome.outputs["join"];
        assert!(join_out["byNode"]["a"].is_object());
        assert!(join_out["byNode"]["b"].is_object());
        assert_eq!(fake.call_count(), 0);
    }

    #[tokio::test]
    async fn loop_runs_item_body_for_each_entry() {
        let (ctx, _fake, _tmp) = test_ctx(vec![]).await;
        let nodes = vec![
            node("s", "start", json!({})),
            node("loop", "loop", json!({"items": "[\"one\",\"two\",\"three\"]", "maxIterations": 10})),
            node("body", "delay", json!({"ms": 5})),
            node("e", "end", json!({})),
        ];
        let edges = vec![
            edge("e1", "s", "out", "loop", "in"),
            edge("e2", "loop", "item", "body", "in"),
            edge("e3", "body", "out", "loop", "next"),
            edge("e4", "loop", "done", "e", "in"),
        ];
        let outcome = run_graph(ctx, &nodes, &edges, opts(json!({}))).await;
        assert_eq!(outcome.state, "success", "{:?}", outcome.error);
        assert_eq!(outcome.outputs["loop"]["iterations"], 3);
        assert_eq!(outcome.outputs["loop"]["results"].as_array().unwrap().len(), 3);
    }

    #[tokio::test]
    async fn retry_succeeds_after_two_failures_and_records_attempts() {
        let (ctx, fake, _tmp) = test_ctx(vec![
            FakeRunner::raw_fail(1, "temporary failure 1"),
            FakeRunner::raw_fail(1, "temporary failure 2"),
            FakeRunner::raw_ok("Pixel 9\n"),
        ])
        .await;
        let nodes = vec![
            node("s", "start", json!({})),
            node("sh", "shell_command", json!({"template": "device_props", "retryMax": 2, "retryBackoffMs": 10})),
            node("e", "end", json!({})),
        ];
        let edges = vec![edge("e1", "s", "out", "sh", "in"), edge("e2", "sh", "out", "e", "in")];
        let outcome = run_graph(ctx.clone(), &nodes, &edges, opts(json!({}))).await;
        assert_eq!(outcome.state, "success", "{:?}", outcome.error);
        assert_eq!(outcome.outputs["sh"]["output"], "Pixel 9\n");
        assert_eq!(fake.call_count(), 3);
        let runs = ctx.db.list_node_runs("run-test").unwrap();
        let attempts: Vec<i64> = runs.iter().filter(|r| r.node_id == "sh").map(|r| r.attempt).collect();
        assert_eq!(attempts, vec![1, 2, 3]);
        assert_eq!(runs.iter().filter(|r| r.node_id == "sh" && r.state == "success").count(), 1);
    }

    #[tokio::test]
    async fn cancelled_delay_ends_run_as_cancelled() {
        let (ctx, _fake, _tmp) = test_ctx(vec![]).await;
        let nodes = vec![
            node("s", "start", json!({})),
            node("d", "delay", json!({"ms": 5000})),
            node("e", "end", json!({})),
        ];
        let edges = vec![edge("e1", "s", "out", "d", "in"), edge("e2", "d", "out", "e", "in")];
        let cancel = Arc::new(AtomicBool::new(false));
        let paused = Arc::new(AtomicBool::new(false));
        let core = new_core(ctx, "run-cancel".into(), &nodes, &edges, opts(json!({})), cancel.clone(), paused);
        let handle = tokio::spawn(execute_run(core));
        tokio::time::sleep(Duration::from_millis(150)).await;
        cancel.store(true, Ordering::SeqCst);
        let outcome = tokio::time::timeout(Duration::from_secs(3), handle).await.unwrap().unwrap();
        assert_eq!(outcome.state, "cancelled");
    }

    #[tokio::test]
    async fn manual_approval_waits_then_continues_or_fails() {
        let (ctx, _fake, _tmp) = test_ctx(vec![]).await;
        let nodes = vec![
            node("s", "start", json!({})),
            node("approve", "approval", json!({"message": "proceed?", "timeoutSec": 5})),
            node("d", "delay", json!({"ms": 1})),
            node("e", "end", json!({})),
        ];
        let edges = vec![
            edge("e1", "s", "out", "approve", "in"),
            edge("e2", "approve", "out", "d", "in"),
            edge("e3", "d", "out", "e", "in"),
        ];
        let mut options = opts(json!({}));
        options.auto_approve = false;
        let core = new_core(
            ctx.clone(),
            "run-approve".into(),
            &nodes,
            &edges,
            options,
            Arc::new(AtomicBool::new(false)),
            Arc::new(AtomicBool::new(false)),
        );
        let handle = tokio::spawn(execute_run(core));
        let mut sender = None;
        for _ in 0..100 {
            if let Some(tx) = ctx.approvals.lock().await.remove("run-approve:approve") {
                sender = Some(tx);
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        let tx = sender.expect("approval request should be registered");
        tx.send(false).unwrap();
        let denied = handle.await.unwrap();
        assert_eq!(denied.state, "failed");
        assert_eq!(denied.error.as_ref().unwrap().code, "APPROVAL_DENIED");

        // Approved path
        let core2 = new_core(
            ctx.clone(),
            "run-approve2".into(),
            &nodes,
            &edges,
            EngineOptions { auto_approve: false, ..opts(json!({})) },
            Arc::new(AtomicBool::new(false)),
            Arc::new(AtomicBool::new(false)),
        );
        let handle2 = tokio::spawn(execute_run(core2));
        let mut sender2 = None;
        for _ in 0..100 {
            if let Some(tx) = ctx.approvals.lock().await.remove("run-approve2:approve") {
                sender2 = Some(tx);
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        sender2.expect("approval request 2").send(true).unwrap();
        let approved = handle2.await.unwrap();
        assert_eq!(approved.state, "success", "{:?}", approved.error);
        assert!(approved.outputs.get("d").is_some());
    }

    #[tokio::test]
    async fn resume_skips_already_completed_nodes() {
        let (ctx, fake, _tmp) = test_ctx(vec![]).await;
        let nodes = vec![
            node("s", "start", json!({})),
            node("d", "delay", json!({"ms": 30})),
            node("e", "end", json!({})),
        ];
        let edges = vec![edge("e1", "s", "out", "d", "in"), edge("e2", "d", "out", "e", "in")];
        let mut options = opts(json!({}));
        options.resume_outputs.insert("d".into(), json!({"delayedMs": 1, "resumed": true}));
        options.resume_outputs.insert("s".into(), json!({"inputs": {}}));
        let outcome = run_graph(ctx, &nodes, &edges, options).await;
        assert_eq!(outcome.state, "success", "{:?}", outcome.error);
        assert_eq!(outcome.outputs["d"]["resumed"], true);
        assert_eq!(fake.call_count(), 0);
    }

    #[test]
    fn dry_run_preview_is_pure_and_lists_side_effects() {
        let tpl = crate::workflow::templates()
            .into_iter()
            .find(|t| t["id"] == "template-build-sign-install")
            .unwrap();
        let nodes = tpl["nodes"].as_array().unwrap();
        let edges = tpl["edges"].as_array().unwrap();
        let report = crate::workflow::validate_graph(nodes, edges);
        assert!(report.valid);
        let steps = dry_run_preview(nodes, edges, Some("SERIAL1"));
        assert!(steps.iter().any(|s| s.node_type == "apktool_build" && s.side_effect));
        assert!(steps.iter().any(|s| s.node_type == "sign"));
        let sign = steps.iter().find(|s| s.node_type == "sign").unwrap();
        assert!(sign.preview_command.as_ref().unwrap().contains("env:ANDROIDTOOLS_KS_PASS"));
        assert!(!sign.preview_command.as_ref().unwrap().contains("password"));
    }
}
