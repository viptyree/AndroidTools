pub mod engine;
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PortDef {
    pub id: &'static str,
    pub label: &'static str,
    pub data_type: &'static str,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FieldDef {
    pub key: &'static str,
    pub label: &'static str,
    pub kind: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub placeholder: Option<&'static str>,
    pub required: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub options: Option<Vec<&'static str>>,
    pub secret: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NodeTypeDef {
    pub type_id: &'static str,
    pub label: &'static str,
    pub category: &'static str,
    pub description: &'static str,
    pub inputs: Vec<PortDef>,
    pub outputs: Vec<PortDef>,
    pub fields: Vec<FieldDef>,
    pub risk_level: &'static str,
    pub side_effect: bool,
    pub idempotent: bool,
}

fn port(id: &'static str, label: &'static str, data_type: &'static str) -> PortDef {
    PortDef { id, label, data_type }
}

fn field(key: &'static str, label: &'static str, kind: &'static str, required: bool) -> FieldDef {
    FieldDef { key, label, kind, placeholder: None, required, options: None, secret: false }
}

fn field_opt(key: &'static str, label: &'static str, kind: &'static str, placeholder: &'static str) -> FieldDef {
    FieldDef { key, label, kind, placeholder: Some(placeholder), required: false, options: None, secret: false }
}

fn field_select(key: &'static str, label: &'static str, options: Vec<&'static str>) -> FieldDef {
    FieldDef { key, label, kind: "select", placeholder: None, required: true, options: Some(options), secret: false }
}

fn field_secret(key: &'static str, label: &'static str, required: bool) -> FieldDef {
    FieldDef { key, label, kind: "password", placeholder: None, required, options: None, secret: true }
}

pub fn node_catalog() -> Vec<NodeTypeDef> {
    let any_in = vec![port("in", "输入", "any")];
    let any_out = vec![port("out", "输出", "any")];
    vec![
        NodeTypeDef {
            type_id: "start", label: "Start", category: "基础", description: "工作流唯一入口，定义输入变量。",
            inputs: vec![], outputs: vec![port("out", "开始", "any")],
            fields: vec![field_opt("inputs", "默认输入(JSON)", "json", "{}")],
            risk_level: "low", side_effect: false, idempotent: true,
        },
        NodeTypeDef {
            type_id: "end", label: "End", category: "基础", description: "工作流结束节点。",
            inputs: any_in.clone(), outputs: vec![], fields: vec![], risk_level: "low", side_effect: false, idempotent: true,
        },
        NodeTypeDef {
            type_id: "select_device", label: "选择设备", category: "设备", description: "按当前选择/自动/指定序列号解析设备句柄。",
            inputs: any_in.clone(), outputs: vec![port("out", "设备", "device")],
            fields: vec![field_opt("serial", "指定序列号", "string", "留空则使用已选设备或唯一在线设备")],
            risk_level: "low", side_effect: false, idempotent: true,
        },
        NodeTypeDef {
            type_id: "device_info", label: "设备信息", category: "设备", description: "读取型号、SDK、电量、内存与存储信息。",
            inputs: vec![port("in", "设备", "device")], outputs: vec![port("out", "设备信息", "json")],
            fields: vec![], risk_level: "low", side_effect: false, idempotent: true,
        },
        NodeTypeDef {
            type_id: "connect_pair", label: "配对/连接", category: "设备", description: "无线配对或连接到指定地址。",
            inputs: any_in.clone(), outputs: vec![port("out", "设备", "device")],
            fields: vec![
                field_select("mode", "模式", vec!["connect", "pair"]),
                field("address", "地址 host:port", "string", true),
                field_secret("pairingCode", "配对码（仅本次运行使用）", false),
            ],
            risk_level: "medium", side_effect: true, idempotent: false,
        },
        NodeTypeDef {
            type_id: "apk_import", label: "导入 APK", category: "APK", description: "导入 APK 并计算 SHA-256。",
            inputs: any_in.clone(), outputs: vec![port("out", "APK", "apk")],
            fields: vec![field_opt("path", "APK 路径", "path", "留空则使用上游 apkPath")],
            risk_level: "low", side_effect: false, idempotent: true,
        },
        NodeTypeDef {
            type_id: "apk_analyze", label: "APK 基础分析", category: "APK", description: "解析包名、版本、SDK、权限与证书摘要。",
            inputs: vec![port("in", "APK", "apk")], outputs: vec![port("out", "APK + 分析", "apk")],
            fields: vec![], risk_level: "low", side_effect: false, idempotent: true,
        },
        NodeTypeDef {
            type_id: "jadx_decompile", label: "jadx 反编译", category: "APK", description: "使用 jadx 生成可读 Java 代码（退出码 3 视为部分成功）。",
            inputs: vec![port("in", "APK", "apk")], outputs: vec![port("out", "反编译产物", "artifact")],
            fields: vec![field("outputDir", "输出目录", "path", true)],
            risk_level: "low", side_effect: true, idempotent: true,
        },
        NodeTypeDef {
            type_id: "apktool_decode", label: "apktool 解码", category: "APK", description: "将 APK 解码为可重建的 Smali/资源工程。",
            inputs: vec![port("in", "APK", "apk")], outputs: vec![port("out", "工程目录", "artifact")],
            fields: vec![field("outputDir", "输出目录", "path", true)],
            risk_level: "low", side_effect: true, idempotent: true,
        },
        NodeTypeDef {
            type_id: "apktool_build", label: "apktool 构建", category: "APK", description: "从解码工程构建未签名 APK。",
            inputs: any_in.clone(), outputs: vec![port("out", "未签名 APK", "apk")],
            fields: vec![field("projectDir", "工程目录", "path", true), field("outputApk", "输出 APK", "path", true)],
            risk_level: "medium", side_effect: true, idempotent: true,
        },
        NodeTypeDef {
            type_id: "zipalign", label: "zipalign 对齐", category: "APK", description: "4 字节对齐重建 APK。",
            inputs: vec![port("in", "APK", "apk")], outputs: vec![port("out", "对齐 APK", "apk")],
            fields: vec![field("outputApk", "输出 APK", "path", true)],
            risk_level: "medium", side_effect: true, idempotent: true,
        },
        NodeTypeDef {
            type_id: "sign", label: "APK 签名", category: "APK", description: "使用 apksigner 签名并通过密码环境变量传递，不改写 argv。",
            inputs: vec![port("in", "APK", "apk")], outputs: vec![port("out", "已签名 APK", "apk")],
            fields: vec![
                field("keystore", "Keystore 路径", "path", true),
                field("alias", "Key Alias", "string", true),
                field_secret("keystorePassword", "Keystore 密码（不持久化）", false),
                field_secret("keyPassword", "Key 密码（可选）", false),
                field("outputApk", "输出 APK", "path", true),
            ],
            risk_level: "high", side_effect: true, idempotent: true,
        },
        NodeTypeDef {
            type_id: "verify", label: "验签", category: "APK", description: "apksigner verify 验证签名。",
            inputs: vec![port("in", "APK", "apk")], outputs: vec![port("out", "APK", "apk")],
            fields: vec![], risk_level: "low", side_effect: false, idempotent: true,
        },
        NodeTypeDef {
            type_id: "apk_diff", label: "APK 差异对比", category: "APK", description: "对比两个 APK 的 ZIP 条目哈希。",
            inputs: any_in.clone(), outputs: vec![port("out", "差异报告", "json")],
            fields: vec![field("left", "左侧 APK", "path", true), field("right", "右侧 APK", "path", true)],
            risk_level: "low", side_effect: false, idempotent: true,
        },
        NodeTypeDef {
            type_id: "install", label: "安装 APK", category: "APK", description: "adb install -r 安装 APK 并校验 Success。",
            inputs: vec![port("in", "APK", "apk")], outputs: vec![port("out", "安装结果", "json")],
            fields: vec![field_opt("deviceSerial", "设备序列号", "string", "留空使用工作流设备"), field_opt("apkPath", "APK 路径覆盖", "path", "留空使用上游 APK")],
            risk_level: "medium", side_effect: true, idempotent: false,
        },
        NodeTypeDef {
            type_id: "uninstall", label: "卸载应用", category: "APK", description: "卸载指定包名（破坏性，需显式确认）。",
            inputs: any_in.clone(), outputs: vec![port("out", "结果", "json")],
            fields: vec![field("package", "包名", "string", true), field_opt("deviceSerial", "设备序列号", "string", "留空使用工作流设备"), field("confirmed", "我确认删除该应用及数据", "boolean", true)],
            risk_level: "high", side_effect: true, idempotent: false,
        },
        NodeTypeDef {
            type_id: "clear_data", label: "清除应用数据", category: "APK", description: "清除应用数据（不可恢复，需显式确认）。",
            inputs: any_in.clone(), outputs: vec![port("out", "结果", "json")],
            fields: vec![field("package", "包名", "string", true), field_opt("deviceSerial", "设备序列号", "string", "留空使用工作流设备"), field("confirmed", "我确认清除应用数据", "boolean", true)],
            risk_level: "high", side_effect: true, idempotent: false,
        },
        NodeTypeDef {
            type_id: "extract_apk", label: "提取 APK", category: "APK", description: "从设备提取已安装应用的 base/split APK。",
            inputs: any_in.clone(), outputs: vec![port("out", "提取结果", "json")],
            fields: vec![field("package", "包名", "string", true), field("outputDir", "本地输出目录", "path", true), field_opt("deviceSerial", "设备序列号", "string", "留空使用工作流设备")],
            risk_level: "low", side_effect: true, idempotent: true,
        },
        NodeTypeDef {
            type_id: "push", label: "Push 文件", category: "文件", description: "推送本地文件到远端目录，支持 Skip/Rename/Overwrite。",
            inputs: any_in.clone(), outputs: vec![port("out", "结果", "json")],
            fields: vec![field("localPaths", "本地文件(JSON 数组或单个路径)", "string", true), field("remoteDir", "远端目录", "string", true), field_opt("deviceSerial", "设备序列号", "string", "留空使用工作流设备"), field_select("conflict", "冲突策略", vec!["overwrite", "skip", "rename"])],
            risk_level: "medium", side_effect: true, idempotent: true,
        },
        NodeTypeDef {
            type_id: "pull", label: "Pull 文件", category: "文件", description: "拉取远端文件到本地目录。",
            inputs: any_in.clone(), outputs: vec![port("out", "结果", "json")],
            fields: vec![field("remotePaths", "远端路径(JSON 数组或单个路径)", "string", true), field("localDir", "本地目录", "path", true), field_opt("deviceSerial", "设备序列号", "string", "留空使用工作流设备"), field_select("conflict", "冲突策略", vec!["rename", "skip", "overwrite"])],
            risk_level: "low", side_effect: true, idempotent: true,
        },
        NodeTypeDef {
            type_id: "list_files", label: "列出文件", category: "文件", description: "列出本地或远端目录内容。",
            inputs: any_in.clone(), outputs: vec![port("out", "文件列表", "json")],
            fields: vec![field_select("side", "侧别", vec!["remote", "local"]), field("path", "目录路径", "string", true), field_opt("deviceSerial", "设备序列号", "string", "留空使用工作流设备")],
            risk_level: "low", side_effect: false, idempotent: true,
        },
        NodeTypeDef {
            type_id: "screenshot", label: "实时截图", category: "媒体", description: "adb exec-out screencap 并校验 PNG 签名。",
            inputs: any_in.clone(), outputs: vec![port("out", "截图文件", "json")],
            fields: vec![field("destDir", "保存目录", "path", true), field_opt("deviceSerial", "设备序列号", "string", "留空使用工作流设备")],
            risk_level: "low", side_effect: true, idempotent: true,
        },
        NodeTypeDef {
            type_id: "screenrecord", label: "录屏", category: "媒体", description: "screenrecord 录制后拉取并清理远端文件。",
            inputs: any_in.clone(), outputs: vec![port("out", "录屏文件", "json")],
            fields: vec![field("destDir", "保存目录", "path", true), field_opt("durationSec", "时长(1-180 秒)", "number", "10"), field_opt("deviceSerial", "设备序列号", "string", "留空使用工作流设备")],
            risk_level: "medium", side_effect: true, idempotent: true,
        },
        NodeTypeDef {
            type_id: "shell_command", label: "预定义 Shell 命令", category: "设备", description: "仅执行预定义白名单命令，不接受任意脚本。",
            inputs: any_in.clone(), outputs: vec![port("out", "命令输出", "json")],
            fields: vec![
                field_select("template", "预定义命令", vec!["device_props", "third_party_packages", "battery_status", "screen_size"]),
                field_opt("arg", "参数（如属性名）", "string", ""),
                field_opt("deviceSerial", "设备序列号", "string", "留空使用工作流设备"),
            ],
            risk_level: "medium", side_effect: true, idempotent: true,
        },
        NodeTypeDef {
            type_id: "parse_json", label: "解析 JSON", category: "数据", description: "从上游 JSON 提取字段或解析文本为 JSON。",
            inputs: vec![port("in", "输入", "json")], outputs: vec![port("out", "结果", "json")],
            fields: vec![field_opt("path", "字段路径（点分隔）", "string", "留空返回整个输入")],
            risk_level: "low", side_effect: false, idempotent: true,
        },
        NodeTypeDef {
            type_id: "condition", label: "条件分支", category: "逻辑", description: "比较表达式，仅激活匹配的分支。",
            inputs: any_in.clone(), outputs: vec![port("true", "True", "any"), port("false", "False", "any")],
            fields: vec![
                field("left", "左值 / 表达式", "string", true),
                field_select("operator", "运算符", vec!["eq", "ne", "gt", "lt", "contains", "truthy", "exists"]),
                field_opt("right", "右值", "string", ""),
            ],
            risk_level: "low", side_effect: false, idempotent: true,
        },
        NodeTypeDef {
            type_id: "switch", label: "多路分支", category: "逻辑", description: "按值匹配 case1 或 default 分支。",
            inputs: any_in.clone(), outputs: vec![port("case1", "Case 1", "any"), port("default", "Default", "any")],
            fields: vec![field("value", "表达式", "string", true), field("matchValue", "匹配值 1", "string", true)],
            risk_level: "low", side_effect: false, idempotent: true,
        },
        NodeTypeDef {
            type_id: "loop", label: "循环", category: "逻辑", description: "遍历 items（数组）或按 count 重复执行 item 分支，完成后走 done。",
            inputs: vec![port("in", "进入", "any"), port("next", "下一轮", "any")],
            outputs: vec![port("item", "每轮", "any"), port("done", "完成", "any")],
            fields: vec![field_opt("items", "数组表达式/JSON（如 ${inputs.items}）", "string", "[]"), field_opt("count", "次数（未设 items 时）", "number", "0"), field_opt("maxIterations", "最大轮次", "number", "100")],
            risk_level: "low", side_effect: false, idempotent: true,
        },
        NodeTypeDef {
            type_id: "parallel", label: "并行开始", category: "逻辑", description: "标记并行分支起点；各分支按 DAG 就绪并发执行。",
            inputs: any_in.clone(), outputs: vec![port("out", "并行", "any")],
            fields: vec![], risk_level: "low", side_effect: false, idempotent: true,
        },
        NodeTypeDef {
            type_id: "join", label: "汇合", category: "逻辑", description: "等待所有活跃前驱完成（all）或任一完成（any）。",
            inputs: any_in.clone(), outputs: vec![port("out", "汇合", "any")],
            fields: vec![field_select("policy", "策略", vec!["all", "any"])],
            risk_level: "low", side_effect: false, idempotent: true,
        },
        NodeTypeDef {
            type_id: "delay", label: "延迟", category: "逻辑", description: "可取消的定时等待（最长 60 秒）。",
            inputs: any_in.clone(), outputs: any_out.clone(),
            fields: vec![field("ms", "毫秒", "number", true)],
            risk_level: "low", side_effect: false, idempotent: true,
        },
        NodeTypeDef {
            type_id: "approval", label: "人工审批", category: "逻辑", description: "暂停并等待用户批准后继续。",
            inputs: any_in.clone(), outputs: any_out.clone(),
            fields: vec![field("message", "审批提示", "string", true), field_opt("timeoutSec", "超时秒数", "number", "300")],
            risk_level: "medium", side_effect: false, idempotent: true,
        },
        NodeTypeDef {
            type_id: "export_report", label: "导出报告", category: "数据", description: "将摘要写入 JSON/Markdown 报告文件。",
            inputs: any_in.clone(), outputs: any_out,
            fields: vec![field("outputPath", "报告路径", "path", true), field_select("format", "格式", vec!["json", "md"])],
            risk_level: "low", side_effect: true, idempotent: true,
        },
    ]
}

pub fn catalog_for(type_id: &str) -> Option<NodeTypeDef> {
    node_catalog().into_iter().find(|n| n.type_id == type_id)
}

#[derive(Debug, Clone)]
pub struct ParsedNode {
    pub id: String,
    pub node_type: String,
    pub data: Value,
}

#[derive(Debug, Clone)]
pub struct ParsedEdge {
    pub id: String,
    pub source: String,
    pub target: String,
    pub source_handle: Option<String>,
    pub target_handle: Option<String>,
}

pub fn parse_nodes(nodes: &[Value]) -> Vec<ParsedNode> {
    nodes
        .iter()
        .filter_map(|n| {
            let id = n.get("id")?.as_str()?.to_string();
            let node_type = n
                .get("type")
                .and_then(|t| t.as_str())
                .or_else(|| n.get("data").and_then(|d| d.get("type")).and_then(|t| t.as_str()))
                .unwrap_or("unknown")
                .to_string();
            let data = n.get("data").cloned().unwrap_or(Value::Null);
            Some(ParsedNode { id, node_type, data })
        })
        .collect()
}

pub fn parse_edges(edges: &[Value]) -> Vec<ParsedEdge> {
    edges
        .iter()
        .filter_map(|e| {
            let source = e.get("source").and_then(|s| s.as_str()).unwrap_or("").to_string();
            let target = e.get("target").and_then(|s| s.as_str()).unwrap_or("").to_string();
            if source.is_empty() || target.is_empty() {
                return None;
            }
            Some(ParsedEdge {
                id: e.get("id").and_then(|s| s.as_str()).unwrap_or("").to_string(),
                source,
                target,
                source_handle: e
                    .get("sourceHandle")
                    .and_then(|s| s.as_str())
                    .filter(|s| !s.is_empty() && *s != "null")
                    .map(|s| s.to_string()),
                target_handle: e
                    .get("targetHandle")
                    .and_then(|s| s.as_str())
                    .filter(|s| !s.is_empty() && *s != "null")
                    .map(|s| s.to_string()),
            })
        })
        .collect()
}

pub fn resolve_output_port(node_type: &str, handle: Option<&str>) -> Option<PortDef> {
    let def = catalog_for(node_type)?;
    let handle = handle.unwrap_or("out");
    let resolved = if def.outputs.iter().any(|p| p.id == handle) {
        handle
    } else if def.outputs.len() == 1 {
        def.outputs[0].id
    } else {
        return None;
    };
    def.outputs.into_iter().find(|p| p.id == resolved)
}

pub fn resolve_input_port(node_type: &str, handle: Option<&str>) -> Option<PortDef> {
    let def = catalog_for(node_type)?;
    if def.inputs.is_empty() {
        return None;
    }
    match handle {
        Some(h) => {
            if let Some(found) = def.inputs.iter().find(|p| p.id == h) {
                return Some(PortDef { id: found.id, label: found.label, data_type: found.data_type });
            }
            if def.inputs.len() == 1 && (h == "in" || h == "out") {
                let p = &def.inputs[0];
                return Some(PortDef { id: p.id, label: p.label, data_type: p.data_type });
            }
            None
        }
        None => {
            if def.inputs.len() == 1 {
                let p = &def.inputs[0];
                Some(PortDef { id: p.id, label: p.label, data_type: p.data_type })
            } else {
                None
            }
        }
    }
}

fn compatible(a: &str, b: &str) -> bool {
    a == b || a == "any" || b == "any" || (a == "apk" && b == "artifact") || (a == "artifact" && b == "apk")
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ValidationIssue {
    pub severity: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub node_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub edge_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub field: Option<String>,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ValidationReport {
    pub valid: bool,
    pub errors: Vec<ValidationIssue>,
    pub warnings: Vec<ValidationIssue>,
}

impl ValidationReport {
    fn error(&mut self, message: impl Into<String>, node_id: Option<&str>, edge_id: Option<&str>, field: Option<&str>) {
        self.errors.push(ValidationIssue {
            severity: "error".into(),
            node_id: node_id.map(|s| s.to_string()),
            edge_id: edge_id.map(|s| s.to_string()),
            field: field.map(|s| s.to_string()),
            message: message.into(),
        });
    }
    fn warning(&mut self, message: impl Into<String>, node_id: Option<&str>) {
        self.warnings.push(ValidationIssue {
            severity: "warning".into(),
            node_id: node_id.map(|s| s.to_string()),
            edge_id: None,
            field: None,
            message: message.into(),
        });
    }
}

pub fn validate_graph(nodes_json: &[Value], edges_json: &[Value]) -> ValidationReport {
    let mut report = ValidationReport { valid: false, errors: Vec::new(), warnings: Vec::new() };
    let nodes = parse_nodes(nodes_json);
    let edges = parse_edges(edges_json);

    if nodes.is_empty() {
        report.error("工作流为空，至少需要一个 Start 与 End 节点。", None, None, None);
        return report;
    }
    let mut node_map: HashMap<String, ParsedNode> = HashMap::new();
    for node in &nodes {
        if node.id.trim().is_empty() {
            report.error("存在缺少 id 的节点。", None, None, None);
            continue;
        }
        if node_map.insert(node.id.clone(), node.clone()).is_some() {
            report.error("节点 ID 重复。", Some(&node.id), None, None);
        }
        if catalog_for(&node.node_type).is_none() {
            report.error(format!("不支持的节点类型：{}", node.node_type), Some(&node.id), None, None);
        }
        if node.data.get("disabled").and_then(|v| v.as_bool()) == Some(true) {
            report.warning("节点已标记为禁用（仍会执行校验）。", Some(&node.id));
        }
    }

    let starts: Vec<&ParsedNode> = nodes.iter().filter(|n| n.node_type == "start").collect();
    let ends: Vec<&ParsedNode> = nodes.iter().filter(|n| n.node_type == "end").collect();
    if starts.is_empty() {
        report.error("工作流必须包含唯一的 Start 节点。", None, None, None);
    } else if starts.len() > 1 {
        report.error("工作流只能包含一个 Start 节点。", Some(&starts[1].id), None, None);
    }
    if ends.is_empty() {
        report.error("工作流必须至少包含一个 End 节点。", None, None, None);
    }

    // Edges: references, port types, loop back edges.
    let mut edge_ids = HashSet::new();
    let mut back_edges: HashSet<String> = HashSet::new();
    for edge in &edges {
        let source = node_map.get(&edge.source);
        let target = node_map.get(&edge.target);
        if !edge.id.is_empty() && !edge_ids.insert(edge.id.clone()) {
            report.error("边 ID 重复。", None, Some(&edge.id), None);
        }
        let (Some(source), Some(target)) = (source, target) else {
            report.error("边引用了不存在的节点。", None, Some(&edge.id), None);
            continue;
        };
        if source.node_type == "end" {
            report.error("End 节点不能作为边的起点。", Some(&source.id), Some(&edge.id), None);
        }
        if target.node_type == "start" {
            report.error("Start 节点不能作为边的终点。", Some(&target.id), Some(&edge.id), None);
        }
        let source_def = catalog_for(&source.node_type);
        let target_def = catalog_for(&target.node_type);
        if source_def.is_none() || target_def.is_none() {
            continue;
        }
        let out_port = resolve_output_port(&source.node_type, edge.source_handle.as_deref());
        let Some(out_port) = out_port else {
            report.error(
                format!("源端口无效：{}（节点类型 {}）", edge.source_handle.clone().unwrap_or_default(), source.node_type),
                Some(&source.id),
                Some(&edge.id),
                Some("sourceHandle"),
            );
            continue;
        };
        if target_def.as_ref().unwrap().inputs.is_empty() {
            report.error("目标节点不接受输入。", Some(&target.id), Some(&edge.id), None);
            continue;
        }
        let target_handle = match (&edge.target_handle, target.node_type.as_str()) {
            (Some(h), _) => Some(h.as_str()),
            (None, "loop") => None,
            (None, _) => None,
        };
        let Some(in_port) = resolve_input_port(&target.node_type, target_handle) else {
            report.error(
                "目标端口无效或缺失（Loop 节点需明确指定 in 或 next 端口）。",
                Some(&target.id),
                Some(&edge.id),
                Some("targetHandle"),
            );
            continue;
        };
        if !compatible(out_port.data_type, in_port.data_type) {
            report.error(
                format!(
                    "端口类型不兼容：{} ({}) → {} ({})",
                    source.node_type, out_port.data_type, target.node_type, in_port.data_type
                ),
                Some(&target.id),
                Some(&edge.id),
                Some("targetHandle"),
            );
        }
        if target.node_type == "loop" && in_port.id == "next" {
            back_edges.insert(edge.id.clone());
        }
    }

    // Cycle detection; only back edges returning to a loop's `next` port are allowed.
    let mut adjacency: HashMap<&str, Vec<&ParsedEdge>> = HashMap::new();
    for edge in &edges {
        adjacency.entry(edge.source.as_str()).or_default().push(edge);
    }
    let mut color: HashMap<String, u8> = HashMap::new();
    let mut stack: Vec<String> = Vec::new();
    fn dfs<'a>(
        id: &str,
        adjacency: &HashMap<&'a str, Vec<&'a ParsedEdge>>,
        node_map: &HashMap<String, ParsedNode>,
        color: &mut HashMap<String, u8>,
        stack: &mut Vec<String>,
        report: &mut ValidationReport,
        back_edges: &HashSet<String>,
    ) {
        color.insert(id.to_string(), 1);
        stack.push(id.to_string());
        if let Some(outs) = adjacency.get(id) {
            for edge in outs {
                if edge.target == id {
                    report.error("存在自环边。", Some(id), Some(&edge.id), None);
                    continue;
                }
                match color.get(&edge.target).copied().unwrap_or(0) {
                    1 => {
                        // Back edge: allowed only when targeting a loop node through `next`.
                        let target_node = node_map.get(&edge.target);
                        let allowed = target_node.map(|n| n.node_type == "loop").unwrap_or(false)
                            && back_edges.contains(&edge.id);
                        if !allowed {
                            report.error(
                                "工作流存在非法循环；仅 Loop 节点的 next 回边允许成环。",
                                Some(&edge.target),
                                Some(&edge.id),
                                None,
                            );
                        }
                    }
                    0 => dfs(&edge.target, adjacency, node_map, color, stack, report, back_edges),
                    _ => {}
                }
            }
        }
        stack.pop();
        color.insert(id.to_string(), 2);
    }
    for node in &nodes {
        if color.get(&node.id).copied().unwrap_or(0) == 0 {
            dfs(&node.id, &adjacency, &node_map, &mut color, &mut stack, &mut report, &back_edges);
        }
    }

    // Required fields + node-specific validation + variable references.
    let var_re = Regex::new(r"\$\{([^}]+)\}").unwrap();
    for node in &nodes {
        let Some(def) = catalog_for(&node.node_type) else { continue };
        for f in &def.fields {
            let value = node.data.get(f.key);
            let missing = match value {
                None | Some(Value::Null) => true,
                Some(Value::String(s)) => s.trim().is_empty(),
                Some(Value::Bool(_)) => false,
                Some(Value::Number(_)) => false,
                Some(v) => v.as_array().map(|a| a.is_empty()).unwrap_or(false) || v.as_object().map(|o| o.is_empty()).unwrap_or(false),
            };
            // Some fields have data-dependent requirements handled below.
            let conditional_optional = matches!(
                (node.node_type.as_str(), f.key),
                ("apk_import", "path")
                    | ("uninstall", "confirmed")
                    | ("clear_data", "confirmed")
                    | ("sign", "keystorePassword")
                    | ("sign", "keyPassword")
                    | ("connect_pair", "pairingCode")
                    | ("install", "apkPath")
            );
            if f.required && missing && !conditional_optional {
                report.error(format!("缺少必填字段：{}", f.label), Some(&node.id), None, Some(f.key));
            }
        }
        // Destructive nodes must carry an explicit confirmation.
        if matches!(node.node_type.as_str(), "uninstall" | "clear_data") {
            if node.data.get("confirmed").and_then(|v| v.as_bool()) != Some(true) {
                report.error("破坏性节点必须显式设置 confirmed=true 才能通过校验。", Some(&node.id), None, Some("confirmed"));
            }
        }
        match node.node_type.as_str() {
            "delay" => {
                let ms = number_field(&node.data, "ms").unwrap_or(0.0);
                if !(0.0..=60_000.0).contains(&ms) {
                    report.error("Delay 的 ms 必须在 0..=60000。", Some(&node.id), None, Some("ms"));
                }
            }
            "loop" => {
                let max = number_field(&node.data, "maxIterations").unwrap_or(100.0);
                if !(1.0..=100.0).contains(&max) {
                    report.error("Loop 的 maxIterations 必须在 1..=100。", Some(&node.id), None, Some("maxIterations"));
                }
            }
            "approval" => {
                let t = number_field(&node.data, "timeoutSec").unwrap_or(300.0);
                if !(1.0..=3600.0).contains(&t) {
                    report.error("Approval 的 timeoutSec 必须在 1..=3600。", Some(&node.id), None, Some("timeoutSec"));
                }
            }
            "sign" => {
                let pw = node.data.get("keystorePassword").and_then(|v| v.as_str()).unwrap_or("");
                if pw.trim().is_empty() {
                    report.error("签名节点必须提供 keystorePassword（可从运行输入 ${inputs.xxx} 解析）。", Some(&node.id), None, Some("keystorePassword"));
                }
            }
            "uninstall" | "clear_data" => {}
            "connect_pair" => {
                let mode = node.data.get("mode").and_then(|v| v.as_str()).unwrap_or("connect");
                if mode == "pair" && node.data.get("pairingCode").and_then(|v| v.as_str()).unwrap_or("").trim().is_empty() {
                    report.error("配对模式必须提供 pairingCode。", Some(&node.id), None, Some("pairingCode"));
                }
            }
            "apk_import" => {
                let path = node.data.get("path").and_then(|v| v.as_str()).unwrap_or("").trim();
                let has_input = edges.iter().any(|e| e.target == node.id);
                if path.is_empty() && !has_input {
                    report.error("导入 APK 需要提供 path 或连接上游节点。", Some(&node.id), None, Some("path"));
                }
            }
            "start" => {
                if let Some(inputs) = node.data.get("inputs") {
                    if !inputs.is_object() && !inputs.is_null() && !(inputs.is_string() && inputs.as_str().unwrap_or("").trim().is_empty()) {
                        report.error("Start 的 inputs 必须是 JSON 对象。", Some(&node.id), None, Some("inputs"));
                    }
                }
            }
            _ => {}
        }

        // Validate variable references in all string fields.
        for f in &def.fields {
            if let Some(Value::String(raw)) = node.data.get(f.key) {
                for cap in var_re.captures_iter(raw) {
                    let expr = cap.get(1).map(|m| m.as_str().trim()).unwrap_or("");
                    if expr.starts_with("inputs.")
                        || expr == "inputs"
                        || expr == "loop.index"
                        || expr == "loop.item"
                        || expr.starts_with("loop.item.")
                        || expr.starts_with("loop.index.")
                    {
                        continue;
                    }
                    if let Some(rest) = expr.strip_prefix("nodes.") {
                        let ref_id = rest.split('.').next().unwrap_or("");
                        if !node_map.contains_key(ref_id) {
                            report.error(
                                format!("变量引用了不存在的节点：{expr}"),
                                Some(&node.id),
                                None,
                                Some(f.key),
                            );
                        }
                    } else {
                        report.error(
                            format!("不支持的变量表达式：${{{expr}}}（仅支持 inputs.* / nodes.<id>.outputs.* / loop.index / loop.item）"),
                            Some(&node.id),
                            None,
                            Some(f.key),
                        );
                    }
                }
            }
        }
    }

    // End reachable from start (excluding loop back edges).
    if starts.len() == 1 && !ends.is_empty() {
        let mut visited = HashSet::new();
        let mut queue = vec![starts[0].id.clone()];
        while let Some(id) = queue.pop() {
            if !visited.insert(id.clone()) {
                continue;
            }
            if let Some(outs) = adjacency.get(id.as_str()) {
                for e in outs {
                    if back_edges.contains(&e.id) {
                        continue;
                    }
                    queue.push(e.target.clone());
                }
            }
        }
        if !ends.iter().any(|e| visited.contains(&e.id)) {
            report.error("没有任何 End 节点可以从 Start 到达。", None, None, None);
        }
        for node in &nodes {
            if !visited.contains(&node.id) {
                report.warning("该节点无法从 Start 到达，运行时不会执行。", Some(&node.id));
            }
        }
    }

    report.valid = report.errors.is_empty();
    report
}

fn number_field(data: &Value, key: &str) -> Option<f64> {
    match data.get(key) {
        Some(Value::Number(n)) => n.as_f64(),
        Some(Value::String(s)) => s.trim().parse::<f64>().ok(),
        _ => None,
    }
}

pub fn number_or(data: &Value, key: &str, default: f64) -> f64 {
    number_field(data, key).unwrap_or(default)
}

pub fn string_field(data: &Value, key: &str) -> String {
    match data.get(key) {
        Some(Value::String(s)) => s.clone(),
        Some(v) if !v.is_null() => v.to_string(),
        _ => String::new(),
    }
}

pub fn bool_field(data: &Value, key: &str) -> bool {
    match data.get(key) {
        Some(Value::Bool(b)) => *b,
        Some(Value::String(s)) => s == "true",
        Some(Value::Number(n)) => n.as_f64().unwrap_or(0.0) != 0.0,
        _ => false,
    }
}

/// Built-in runnable templates.
pub fn templates() -> Vec<Value> {
    let node = |id: &str, node_type: &str, x: f64, y: f64, data: Value| {
        json!({
            "id": id,
            "type": node_type,
            "position": { "x": x, "y": y },
            "data": data,
        })
    };
    let edge = |id: &str, source: &str, target: &str, source_handle: Option<&str>, target_handle: Option<&str>| {
        json!({
            "id": id,
            "source": source,
            "target": target,
            "sourceHandle": source_handle,
            "targetHandle": target_handle,
        })
    };

    let t1_nodes = vec![
        node("start", "start", 40.0, 120.0, json!({})),
        node("select", "select_device", 240.0, 120.0, json!({})),
        node("extract", "extract_apk", 450.0, 120.0, json!({ "package": "${inputs.package}", "outputDir": "${inputs.workDir}/extracted" })),
        node("import", "apk_import", 660.0, 120.0, json!({ "path": "${nodes.extract.outputs.apkPath}" })),
        node("analyze", "apk_analyze", 870.0, 120.0, json!({})),
        node("jadx", "jadx_decompile", 1080.0, 40.0, json!({ "outputDir": "${inputs.workDir}/jadx" })),
        node("decode", "apktool_decode", 1080.0, 220.0, json!({ "outputDir": "${inputs.workDir}/apktool" })),
        node("end", "end", 1300.0, 120.0, json!({})),
        node("end2", "end", 1300.0, 300.0, json!({})),
    ];
    let t1_edges = vec![
        edge("e1", "start", "select", Some("out"), Some("in")),
        edge("e2", "select", "extract", Some("out"), Some("in")),
        edge("e3", "extract", "import", Some("out"), Some("in")),
        edge("e4", "import", "analyze", Some("out"), Some("in")),
        edge("e5", "analyze", "jadx", Some("out"), Some("in")),
        edge("e6", "analyze", "decode", Some("out"), Some("in")),
        edge("e7", "jadx", "end", Some("out"), Some("in")),
        edge("e8", "decode", "end2", Some("out"), Some("in")),
    ];

    let t2_nodes = vec![
        node("start", "start", 40.0, 140.0, json!({})),
        node("select", "select_device", 230.0, 140.0, json!({})),
        node("build", "apktool_build", 420.0, 140.0, json!({ "projectDir": "${inputs.projectDir}", "outputApk": "${inputs.workDir}/unsigned.apk" })),
        node("align", "zipalign", 610.0, 140.0, json!({ "outputApk": "${inputs.workDir}/aligned.apk" })),
        node("sign", "sign", 800.0, 140.0, json!({ "keystore": "${inputs.keystore}", "alias": "${inputs.keyAlias}", "keystorePassword": "${inputs.keystorePassword}", "keyPassword": "${inputs.keystorePassword}", "outputApk": "${inputs.workDir}/signed.apk" })),
        node("verify", "verify", 990.0, 140.0, json!({})),
        node("install", "install", 1180.0, 140.0, json!({})),
        node("end", "end", 1370.0, 140.0, json!({})),
    ];
    let t2_edges = vec![
        edge("e1", "start", "select", Some("out"), Some("in")),
        edge("e2", "select", "build", Some("out"), Some("in")),
        edge("e3", "build", "align", Some("out"), Some("in")),
        edge("e4", "align", "sign", Some("out"), Some("in")),
        edge("e5", "sign", "verify", Some("out"), Some("in")),
        edge("e6", "verify", "install", Some("out"), Some("in")),
        edge("e7", "install", "end", Some("out"), Some("in")),
    ];

    let t3_nodes = vec![
        node("start", "start", 40.0, 120.0, json!({})),
        node("select", "select_device", 240.0, 120.0, json!({})),
        node("shot", "screenshot", 450.0, 40.0, json!({ "destDir": "${inputs.workDir}/screenshots" })),
        node("record", "screenrecord", 450.0, 210.0, json!({ "destDir": "${inputs.workDir}/videos", "durationSec": "${inputs.durationSec}" })),
        node("end", "end", 700.0, 120.0, json!({})),
    ];
    let t3_edges = vec![
        edge("e1", "start", "select", Some("out"), Some("in")),
        edge("e2", "select", "shot", Some("out"), Some("in")),
        edge("e3", "select", "record", Some("out"), Some("in")),
        edge("e4", "shot", "end", Some("out"), Some("in")),
        edge("e5", "record", "end", Some("out"), Some("in")),
    ];

    let t4_nodes = vec![
        node("start", "start", 40.0, 140.0, json!({})),
        node("loop", "loop", 250.0, 140.0, json!({ "items": "${inputs.devices}", "maxIterations": 20 })),
        node("install", "install", 470.0, 60.0, json!({ "deviceSerial": "${loop.item.serial}", "apkPath": "${loop.item.apk}" })),
        node("end", "end", 720.0, 140.0, json!({})),
    ];
    let t4_edges = vec![
        edge("e1", "start", "loop", Some("out"), Some("in")),
        edge("e2", "loop", "install", Some("item"), Some("in")),
        edge("e3", "install", "loop", Some("out"), Some("next")),
        edge("e4", "loop", "end", Some("done"), Some("in")),
    ];

    vec![
        json!({
            "id": "template-extract-analyze",
            "name": "模板① 提取 APK → 分析 → jadx + apktool 解码",
            "description": "从设备提取指定应用 APK，基础分析后并行执行 jadx 与 apktool 解码。",
            "inputs": [{ "key": "package", "label": "应用包名", "kind": "string", "required": true, "default": "com.example.app" }, { "key": "workDir", "label": "工作目录", "kind": "path", "required": true, "default": "" }],
            "nodes": t1_nodes, "edges": t1_edges,
        }),
        json!({
            "id": "template-build-sign-install",
            "name": "模板② apktool 构建 → 对齐 → 签名 → 验签 → 安装",
            "description": "完整 APK 重建链路；密码仅从运行时输入读取，不写入工作流。",
            "inputs": [{ "key": "projectDir", "label": "apktool 工程目录", "kind": "path", "required": true }, { "key": "workDir", "label": "工作目录", "kind": "path", "required": true }, { "key": "keystore", "label": "Keystore", "kind": "path", "required": true }, { "key": "keyAlias", "label": "Key Alias", "kind": "string", "required": true }, { "key": "keystorePassword", "label": "Keystore 密码", "kind": "password", "required": true }],
            "nodes": t2_nodes, "edges": t2_edges,
        }),
        json!({
            "id": "template-media-archive",
            "name": "模板③ 截图 + 录屏归档",
            "description": "并行执行截图与录屏，拉取并按目录归档。",
            "inputs": [{ "key": "workDir", "label": "归档目录", "kind": "path", "required": true }, { "key": "durationSec", "label": "录屏秒数", "kind": "number", "required": true, "default": "10" }],
            "nodes": t3_nodes, "edges": t3_edges,
        }),
        json!({
            "id": "template-batch-install",
            "name": "模板④ 多设备批量安装",
            "description": "显式设备列表逐设备安装，每台设备独立结果；失败延续到下一台。",
            "inputs": [{ "key": "devices", "label": "设备列表 JSON [{serial, apk}]", "kind": "json", "required": true, "default": "[]" }],
            "nodes": t4_nodes, "edges": t4_edges,
        }),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wf(nodes: Vec<Value>, edges: Vec<Value>) -> ValidationReport {
        validate_graph(&nodes, &edges)
    }

    #[test]
    fn templates_validate() {
        for t in templates() {
            let report = wf(t["nodes"].as_array().unwrap().clone(), t["edges"].as_array().unwrap().clone());
            assert!(report.valid, "template {} invalid: {:?}", t["id"], report.errors);
        }
    }

    #[test]
    fn rejects_type_mismatch() {
        let nodes = vec![
            json!({"id":"s","type":"start","data":{}}),
            json!({"id":"i","type":"apktool_build","data":{"projectDir":"/tmp/p","outputApk":"/tmp/a.apk"}}),
            json!({"id":"e","type":"end","data":{}}),
        ];
        let edges = vec![
            json!({"id":"e1","source":"s","target":"i"}),
            json!({"id":"e2","source":"i","target":"e"}),
        ];
        // start (any) -> build(any) is fine, build(apk) -> end(any) fine; now add device info -> apk input
        let nodes2 = vec![
            json!({"id":"s","type":"start","data":{}}),
            json!({"id":"d","type":"select_device","data":{}}),
            json!({"id":"j","type":"jadx_decompile","data":{"outputDir":"/tmp/out"}}),
            json!({"id":"e","type":"end","data":{}}),
        ];
        let edges2 = vec![
            json!({"id":"e1","source":"s","target":"d"}),
            json!({"id":"e2","source":"d","target":"j"}),
            json!({"id":"e3","source":"j","target":"e"}),
        ];
        let report = wf(nodes2, edges2);
        assert!(!report.valid);
        assert!(report.errors.iter().any(|e| e.message.contains("端口类型不兼容")));
        // valid baseline with only any ports
        let report_ok = wf(nodes, edges);
        assert!(report_ok.valid, "{:?}", report_ok.errors);
    }

    #[test]
    fn rejects_illegal_cycle_and_allows_loop_cycle() {
        let nodes = vec![
            json!({"id":"s","type":"start","data":{}}),
            json!({"id":"a","type":"delay","data":{"ms":1}}),
            json!({"id":"b","type":"delay","data":{"ms":1}}),
            json!({"id":"e","type":"end","data":{}}),
        ];
        let edges = vec![
            json!({"id":"e1","source":"s","target":"a"}),
            json!({"id":"e2","source":"a","target":"b"}),
            json!({"id":"e3","source":"b","target":"a"}),
            json!({"id":"e4","source":"b","target":"e"}),
        ];
        let report = wf(nodes, edges);
        assert!(!report.valid);
        assert!(report.errors.iter().any(|e| e.message.contains("非法循环")));
    }

    #[test]
    fn requires_start_and_end() {
        let report = wf(vec![json!({"id":"a","type":"delay","data":{"ms":1}})], vec![]);
        assert!(!report.valid);
        assert!(report.errors.iter().any(|e| e.message.contains("Start")));
        assert!(report.errors.iter().any(|e| e.message.contains("End")));
    }

    #[test]
    fn destructive_node_requires_confirm() {
        let nodes = vec![
            json!({"id":"s","type":"start","data":{}}),
            json!({"id":"u","type":"uninstall","data":{"package":"com.foo.bar"}}),
            json!({"id":"e","type":"end","data":{}}),
        ];
        let edges = vec![
            json!({"id":"e1","source":"s","target":"u"}),
            json!({"id":"e2","source":"u","target":"e"}),
        ];
        let report = wf(nodes, edges);
        assert!(!report.valid);
        assert!(report.errors.iter().any(|e| e.message.contains("confirmed")));
    }

    #[test]
    fn unknown_node_type_rejected() {
        let nodes = vec![
            json!({"id":"s","type":"start","data":{}}),
            json!({"id":"x","type":"evil_exec","data":{}}),
        ];
        let report = wf(nodes, vec![]);
        assert!(!report.valid);
        assert!(report.errors.iter().any(|e| e.message.contains("不支持的节点类型")));
    }

    #[test]
    fn bad_variable_reference_rejected() {
        let nodes = vec![
            json!({"id":"s","type":"start","data":{}}),
            json!({"id":"j","type":"jadx_decompile","data":{"outputDir":"${nodes.missing.outputs.path}"}}),
            json!({"id":"e","type":"end","data":{}}),
        ];
        let edges = vec![
            json!({"id":"e1","source":"s","target":"j"}),
            json!({"id":"e2","source":"j","target":"e"}),
        ];
        let report = wf(nodes, edges);
        assert!(!report.valid);
        assert!(report.errors.iter().any(|e| e.message.contains("不存在的节点")));
    }
}
