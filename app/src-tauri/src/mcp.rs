//! TD 工程启动器的 MCP 模式：`td-launcher.exe --mcp`
//! 让 Claude 直接调用启动器的功能（列工程、新建、改状态、规范检查、打开、打包……），
//! 用的是和界面同一套代码，识别和新建的规则完全一样。走 stdio，一行一条 JSON-RPC 消息。
//! 启动器界面里的设置（根目录、组件库、导入的工程）存在界面的本地存储里，
//! 界面每次扫描时会同步一份到 shared.json，这里读那份。
use super::*;
use std::io::{BufRead, Write};

const IDENT: &str = "com.tdxuezhang.launcher";
const DEFAULT_ROOT: &str = "F:/Projects/Touchdesigner Projects";

/// 启动器的数据目录（和界面 app_data_dir 同一个：%APPDATA%\com.tdxuezhang.launcher）
pub(crate) fn data_dir() -> Option<PathBuf> {
    std::env::var("APPDATA").ok().map(|a| PathBuf::from(a).join(IDENT))
        .or_else(|| std::env::var("HOME").ok().map(|h| PathBuf::from(h).join(".config").join(IDENT)))
}

fn shared_path() -> Option<PathBuf> {
    data_dir().map(|d| d.join("shared.json"))
}

pub(crate) fn read_shared() -> Value {
    shared_path().and_then(|p| fs::read_to_string(p).ok()).and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(json!({}))
}

fn write_shared_key(key: &str, v: Value) {
    let Some(p) = shared_path() else { return };
    let mut s = read_shared();
    if !s.is_object() {
        s = json!({});
    }
    s[key] = v;
    let _ = fs::create_dir_all(p.parent().unwrap());
    let _ = fs::write(p, serde_json::to_string_pretty(&s).unwrap_or_default());
}

/// 程序安装位置下的资源（resources/template/template.toe、resources/components/*.tox）
fn resource_file(rel: &[&str]) -> Option<PathBuf> {
    let mut c = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(d) = exe.parent() {
            c.push(d.join("resources"));
        }
    }
    c.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("resources"));
    c.into_iter().map(|mut p| {
        for r in rel {
            p = p.join(r);
        }
        p
    }).find(|p| p.is_file())
}

fn root_of(args: &Value) -> Result<String, String> {
    let r = args.get("root").and_then(|v| v.as_str()).map(String::from)
        .or_else(|| read_shared().get("root").and_then(|v| v.as_str()).map(String::from))
        .unwrap_or_else(|| DEFAULT_ROOT.to_string());
    if !Path::new(&r).is_dir() {
        return Err(format!("工程根目录不存在：{}（可以在参数里传 root）", r));
    }
    Ok(r)
}

fn imports() -> Vec<String> {
    read_shared().get("imports").and_then(|v| v.as_array()).map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default()
}

fn all_projects(root: &str) -> Result<Vec<Project>, String> {
    scan_projects(root.to_string(), Some(imports()))
}

fn s(v: &Value, k: &str) -> String {
    v.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string()
}

/// 按路径、文件夹名、工程名或案例编号（case16 / 16）找一个工程
fn find_project(root: &str, key: &str) -> Result<Project, String> {
    let key = key.trim();
    if key.is_empty() {
        return Err("要指定是哪个工程（路径、文件夹名、工程名或案例编号）".into());
    }
    let list = all_projects(root)?;
    let norm = |p: &str| p.replace('\\', "/").trim_end_matches('/').to_lowercase();
    let k = norm(key);
    let num = k.trim_start_matches("case").trim_start_matches('0').to_string();
    let hits: Vec<&Project> = list.iter().filter(|p| {
        norm(&p.path) == k || p.folder.to_lowercase() == k || p.name.to_lowercase() == k
            || (!num.is_empty() && num.chars().all(|c| c.is_ascii_digit()) && (s(&p.meta, "caseId").trim_start_matches("case").trim_start_matches('0') == num
                || p.folder.to_lowercase().strip_prefix("case").map(|r| r.trim_start_matches(['_', '-', ' ']).trim_start_matches('0').split(|c: char| !c.is_ascii_digit()).next() == Some(num.as_str())).unwrap_or(false)))
    }).collect();
    match hits.len() {
        1 => Ok(hits[0].clone()),
        0 => {
            // 再按包含关系找一次
            let loose: Vec<&Project> = list.iter().filter(|p| p.folder.to_lowercase().contains(&k) || p.name.to_lowercase().contains(&k)).collect();
            match loose.len() {
                1 => Ok(loose[0].clone()),
                0 => Err(format!("没找到「{}」", key)),
                _ => Err(format!("「{}」对上了好几个：{}", key, loose.iter().map(|p| p.folder.as_str()).collect::<Vec<_>>().join("、"))),
            }
        }
        _ => Err(format!("「{}」对上了好几个：{}", key, hits.iter().map(|p| p.path.as_str()).collect::<Vec<_>>().join("、"))),
    }
}

fn brief(p: &Project) -> Value {
    json!({
        "name": p.name, "folder": p.folder, "group": p.group, "path": p.path, "toe": p.toe,
        "status": s(&p.meta, "status"), "type": s(&p.meta, "type"), "caseId": s(&p.meta, "caseId"),
        "tags": p.meta.get("tags").cloned().unwrap_or(json!([])), "external": p.external,
        "modified": p.modified, "recognized": p.confidence,
    })
}

/// 今天的日期（本地时间），格式 2026-11-30
fn today() -> String {
    #[cfg(windows)]
    {
        if let Ok(o) = quiet(std::process::Command::new("powershell").args(["-NoProfile", "-Command", "Get-Date -Format yyyy-MM-dd"])).output() {
            let t = String::from_utf8_lossy(&o.stdout).trim().to_string();
            if t.len() == 10 {
                return t;
            }
        }
    }
    let days = std::time::SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() / 86400).unwrap_or(0) as i64;
    // 公历换算（UTC）
    let z = days + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + if m <= 2 { 1 } else { 0 };
    format!("{:04}-{:02}-{:02}", y, m, d)
}

/// 下一个没用过的案例编号：现有工程用过的、以前发过的（shared.json 里的 caseHigh）都算
fn next_case_no(list: &[Project]) -> u32 {
    let mut hi = read_shared().get("caseHigh").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
    for p in list {
        let a = s(&p.meta, "caseId").strip_prefix("case").and_then(|n| n.parse::<u32>().ok()).unwrap_or(0);
        let f = p.folder.to_lowercase();
        let b = f.strip_prefix("case").map(|r| r.trim_start_matches(['_', '-', ' ']).chars().take_while(|c| c.is_ascii_digit()).collect::<String>()).and_then(|n| n.parse::<u32>().ok()).unwrap_or(0);
        hi = hi.max(a).max(b);
    }
    hi + 1
}

/// 组件库：界面里设置好的那份（shared.json），每个都标出实际会复制的版本
fn components() -> Vec<Value> {
    let list = read_shared().get("components").and_then(|v| v.as_array()).cloned().unwrap_or_default();
    list.into_iter().map(|c| {
        let src = s(&c, "src");
        let mut out = json!({ "id": s(&c, "id"), "name": s(&c, "name"), "src": src, "defaultOn": c.get("on").and_then(|v| v.as_bool()).unwrap_or(false) });
        if let Some(id) = src.strip_prefix("builtin:") {
            out["builtin"] = json!(id);
        } else if Path::new(&src).exists() {
            let (p, v, _) = resolve_component(Path::new(&src));
            out["resolved"] = json!(p.to_string_lossy());
            out["version"] = json!(v);
        } else {
            out["missing"] = json!(true);
        }
        out["load"] = c.get("load").cloned().unwrap_or(json!([]));
        out
    }).collect()
}

fn create(args: &Value) -> Result<Value, String> {
    let root = root_of(args)?;
    let name = s(args, "name").trim().trim_end_matches(['.', ' ']).to_string();
    if name.is_empty() {
        return Err("name（工程名）不能为空".into());
    }
    let cat = s(args, "category");
    let is_case = args.get("case").and_then(|v| v.as_bool()).unwrap_or_else(|| cat.contains("案例"));
    let order = !is_case && (cat.contains("商单") || cat.contains("交付"));
    let list = all_projects(&root)?;
    let date = today();
    let no = next_case_no(&list);
    let shared = read_shared();
    let date_prefix = args.get("datePrefix").and_then(|v| v.as_bool()).or_else(|| shared.get("datePrefix").and_then(|v| v.as_bool())).unwrap_or(true);
    let folder = if is_case { format!("CASE{:02}_{}", no, name) } else if date_prefix { format!("{}_{}", date, name) } else { name.clone() };
    let target_root = if cat.is_empty() { root.clone() } else { format!("{}/{}", root.trim_end_matches(['/', '\\']), cat) };
    if !Path::new(&target_root).is_dir() {
        return Err(format!("分类文件夹不存在：{}", cat));
    }
    // 组件：按名字从组件库里挑；不传就用库里「默认勾选」的
    let lib = shared.get("components").and_then(|v| v.as_array()).cloned().unwrap_or_default();
    let wanted: Option<Vec<String>> = args.get("components").and_then(|v| v.as_array()).map(|a| a.iter().filter_map(|x| x.as_str().map(|s| s.to_lowercase())).collect());
    let mut comps = Vec::new();
    let mut picked = Vec::new();
    for c in &lib {
        let (id, cname, src) = (s(c, "id"), s(c, "name"), s(c, "src"));
        let on = match &wanted {
            Some(w) => w.iter().any(|x| *x == id.to_lowercase() || *x == cname.to_lowercase()),
            None => c.get("on").and_then(|v| v.as_bool()).unwrap_or(false),
        };
        if !on {
            continue;
        }
        let path = match src.strip_prefix("builtin:") {
            Some("thumbnail") => match resource_file(&["components", "TDL_Thumbnail.tox"]) {
                Some(p) => p,
                None => continue,
            },
            Some(_) => continue,
            None => PathBuf::from(&src),
        };
        let load: Vec<String> = c.get("load").and_then(|v| v.as_array()).map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default();
        picked.push(cname.clone());
        comps.push((cname, path, load));
    }
    if let Some(w) = &wanted {
        let miss: Vec<&String> = w.iter().filter(|x| !lib.iter().any(|c| s(c, "id").to_lowercase() == **x || s(c, "name").to_lowercase() == **x)).collect();
        if !miss.is_empty() {
            return Err(format!("组件库里没有：{}（可用：{}）", miss.iter().map(|s| s.as_str()).collect::<Vec<_>>().join("、"), lib.iter().map(|c| s(c, "name")).collect::<Vec<_>>().join("、")));
        }
    }
    // 自己做的模板
    let tpl_dir = match s(args, "template") {
        t if t.is_empty() => None,
        t => {
            let d = data_dir().ok_or("找不到软件的数据目录")?.join("templates").join(safe_name(&t)?);
            if !d.is_dir() {
                return Err(format!("找不到模板「{}」", t));
            }
            Some(d)
        }
    };
    let made = create_project_at(target_root, folder.clone(), name.clone(), date.clone(), resource_file(&["template", "template.toe"]), tpl_dir, comps, is_case)?;
    if order {
        let _ = order_extras(Path::new(&made.path), &name, &date);
    }
    let mut extra = Map::new();
    if is_case {
        extra.insert("type".into(), json!("case"));
        extra.insert("caseId".into(), json!(format!("case{:02}", no)));
        write_shared_key("caseHigh", json!(no));
    } else if order {
        extra.insert("type".into(), json!("order"));
    }
    if !extra.is_empty() {
        save_meta(made.path.clone(), Value::Object(extra))?;
    }
    let mut res = json!({ "path": made.path, "toe": made.toe, "folder": folder, "components": picked });
    if is_case {
        res["caseId"] = json!(format!("case{:02}", no));
    }
    if args.get("open").and_then(|v| v.as_bool()).unwrap_or(false) {
        res["opened"] = json!(open_toe(&made.path).is_ok());
    }
    Ok(res)
}

/// 用系统默认程序（TouchDesigner）打开工程的主 .toe
fn open_toe(path: &str) -> Result<String, String> {
    let dir = Path::new(path);
    let prefer = read_meta(dir).and_then(|m| m.get("mainToe").and_then(|v| v.as_str()).map(String::from));
    let toe = main_toe(&project_toes(dir), prefer.as_deref()).ok_or("这个工程里没有 .toe 文件")?;
    #[cfg(windows)]
    let r = quiet(std::process::Command::new("cmd").args(["/C", "start", ""]).arg(&toe)).spawn();
    #[cfg(not(windows))]
    let r = std::process::Command::new("open").arg(&toe).spawn();
    r.map_err(|e| e.to_string())?;
    Ok(toe.to_string_lossy().to_string())
}

/// 允许改的标注字段；状态只能是这三个（和官网约定一致）
const META_KEYS: &[&str] = &["status", "tags", "note", "client", "name", "type", "caseId", "slug", "version", "title", "titleEn", "summary", "keywords", "devices", "interact", "price", "mainToe"];

fn update(args: &Value) -> Result<Value, String> {
    let root = root_of(args)?;
    let p = find_project(&root, &s(args, "project"))?;
    let patch = args.get("meta").and_then(|v| v.as_object()).ok_or("meta 要是一个对象，比如 {\"status\": \"已完成\"}")?;
    let mut clean = Map::new();
    for (k, v) in patch {
        if !META_KEYS.contains(&k.as_str()) {
            return Err(format!("不能改「{}」，能改的有：{}", k, META_KEYS.join("、")));
        }
        if k == "status" && !matches!(v.as_str(), Some("进行中") | Some("已完成") | Some("搁置")) {
            return Err("status 只能是 进行中 / 已完成 / 搁置".into());
        }
        clean.insert(k.clone(), v.clone());
    }
    save_meta(p.path.clone(), Value::Object(clean))?;
    Ok(json!({ "path": p.path, "meta": read_meta(Path::new(&p.path)) }))
}

fn tool_list() -> Value {
    let proj = json!({ "type": "string", "description": "哪个工程：路径、文件夹名、工程名或案例编号（case16 / 16）" });
    let root = json!({ "type": "string", "description": "工程根目录，不填用启动器里设置的" });
    json!([
        { "name": "list_projects", "description": "列出启动器识别到的所有 TD 工程（含从别处导入的），可按关键词、状态、类型、分类过滤。返回名称、路径、主 .toe、状态、类型、案例编号、标签。",
          "inputSchema": { "type": "object", "properties": {
              "query": { "type": "string", "description": "关键词，匹配文件夹名、工程名、标签" },
              "status": { "type": "string", "enum": ["进行中", "已完成", "搁置"] },
              "type": { "type": "string", "enum": ["case", "order"], "description": "case 案例工程 / order 定制交付工程" },
              "group": { "type": "string", "description": "分类文件夹，比如 02_案例工程" }, "root": root } } },
        { "name": "get_project", "description": "看一个工程的完整标注（project.json）、主 .toe、所有 .toe，以及按《工程规范》逐条检查的结果。",
          "inputSchema": { "type": "object", "properties": { "project": proj, "root": root }, "required": ["project"] } },
        { "name": "create_project", "description": "新建 TD 工程，和启动器「新建工程」一样：按规范建文件夹结构、复制模板 .toe、复制勾选的组件（同名组件自动取版本号最高的）。案例工程自动编号成 CASE17_名称 并写好 caseId；商单分类下的自动加 docs / deliver。",
          "inputSchema": { "type": "object", "properties": {
              "name": { "type": "string", "description": "工程名" },
              "category": { "type": "string", "description": "放在根目录下哪个分类文件夹，比如 02_案例工程；不填放根目录" },
              "case": { "type": "boolean", "description": "是不是案例工程；不填时分类名里有「案例」就算" },
              "components": { "type": "array", "items": { "type": "string" }, "description": "要带的组件名（如 TDMCP、BTDR、Mediapipe、缩略图截取）；不填用组件库里默认勾选的" },
              "template": { "type": "string", "description": "自己做的模板名；不填用默认模板" },
              "datePrefix": { "type": "boolean", "description": "非案例工程的文件夹名前面加日期；不填跟启动器设置" },
              "open": { "type": "boolean", "description": "建好后用 TouchDesigner 打开" }, "root": root }, "required": ["name"] } },
        { "name": "update_project", "description": "改工程的标注（写进 project.json，其它字段保留）。status 只能是 进行中 / 已完成 / 搁置。",
          "inputSchema": { "type": "object", "properties": { "project": proj,
              "meta": { "type": "object", "description": "要改的字段，比如 {\"status\":\"已完成\",\"tags\":[\"手势\"],\"note\":\"…\"}。可改：status tags note client name type caseId slug version title titleEn summary keywords devices interact price mainToe" },
              "root": root }, "required": ["project", "meta"] } },
        { "name": "open_project", "description": "用 TouchDesigner 打开工程的主 .toe。",
          "inputSchema": { "type": "object", "properties": { "project": proj, "root": root }, "required": ["project"] } },
        { "name": "list_components", "description": "组件库：新建工程时可以带的 .tox 组件，标出每个实际会复制哪个文件、哪个版本。",
          "inputSchema": { "type": "object", "properties": {} } },
        { "name": "watermark_status", "description": "案例视频加水印的同步情况：无水印 文件夹里有哪些视频、哪些还没生成水印版、体积有没有超过官网的 30 MB、有没有封面、用的是哪个 ffmpeg。生成水印版要在启动器里点「同步」（水印图由界面绘制）。",
          "inputSchema": { "type": "object", "properties": { "root": root } } },
        { "name": "pack_project", "description": "打包。kind=web：案例工程打官网上传包（要先填好编号、英文短名、版本）；kind=order：定制工程打交付压缩包，放进工程的 deliver 文件夹。",
          "inputSchema": { "type": "object", "properties": { "project": proj, "kind": { "type": "string", "enum": ["web", "order"] }, "root": root }, "required": ["project", "kind"] } }
    ])
}

fn call(name: &str, args: &Value) -> Result<Value, String> {
    match name {
        "list_projects" => {
            let root = root_of(args)?;
            let (q, st, ty, gr) = (s(args, "query").to_lowercase(), s(args, "status"), s(args, "type"), s(args, "group"));
            let list: Vec<Value> = all_projects(&root)?.iter().filter(|p| {
                let tags = p.meta.get("tags").map(|t| t.to_string().to_lowercase()).unwrap_or_default();
                (q.is_empty() || p.folder.to_lowercase().contains(&q) || p.name.to_lowercase().contains(&q) || tags.contains(&q))
                    && (st.is_empty() || s(&p.meta, "status") == st)
                    && (ty.is_empty() || s(&p.meta, "type") == ty)
                    && (gr.is_empty() || p.group == gr)
            }).map(brief).collect();
            Ok(json!({ "root": root, "count": list.len(), "projects": list }))
        }
        "get_project" => {
            let root = root_of(args)?;
            let p = find_project(&root, &s(args, "project"))?;
            let toes: Vec<String> = project_toes(Path::new(&p.path)).iter().map(|t| t.path.to_string_lossy().to_string()).collect();
            let kind = s(&p.meta, "type");
            let checks = check_case(p.path.clone(), if kind.is_empty() { None } else { Some(kind.clone()) });
            Ok(json!({ "project": brief(&p), "meta": p.meta, "toes": toes, "checks": checks, "thumb": p.thumb }))
        }
        "create_project" => create(args),
        "update_project" => update(args),
        "open_project" => {
            let root = root_of(args)?;
            let p = find_project(&root, &s(args, "project"))?;
            Ok(json!({ "opened": open_toe(&p.path)? }))
        }
        "list_components" => Ok(json!({ "components": components() })),
        "watermark_status" => {
            let root = root_of(args)?;
            let scan = wm_scan(root, false)?;
            Ok(serde_json::to_value(scan).unwrap_or(Value::Null))
        }
        "pack_project" => {
            let root = root_of(args)?;
            let p = find_project(&root, &s(args, "project"))?;
            match s(args, "kind").as_str() {
                "web" => Ok(serde_json::to_value(web_pack(root, p.path)?).unwrap_or(Value::Null)),
                "order" => Ok(serde_json::to_value(pack_order(p.path, today())?).unwrap_or(Value::Null)),
                _ => Err("kind 只能是 web 或 order".into()),
            }
        }
        _ => Err(format!("没有这个工具：{}", name)),
    }
}

fn handle(msg: &Value) -> Option<Value> {
    let id = msg.get("id").cloned().filter(|v| !v.is_null())?; // 通知不用回
    let method = msg.get("method").and_then(|v| v.as_str()).unwrap_or("");
    let params = msg.get("params").cloned().unwrap_or(json!({}));
    let result = match method {
        "initialize" => json!({
            "protocolVersion": params.get("protocolVersion").and_then(|v| v.as_str()).unwrap_or("2025-06-18"),
            "capabilities": { "tools": { "listChanged": false } },
            "serverInfo": { "name": "td-launcher", "version": env!("CARGO_PKG_VERSION") },
            "instructions": "TD 工程启动器（TD学长）。管理 TouchDesigner 工程：先用 list_projects 找工程，再 get_project / update_project / open_project；新建用 create_project（会按工程规范建结构、带组件、案例自动编号）。状态只有 进行中 / 已完成 / 搁置。"
        }),
        "ping" => json!({}),
        "tools/list" => json!({ "tools": tool_list() }),
        "tools/call" => {
            let name = params.get("name").and_then(|v| v.as_str()).unwrap_or("");
            let args = params.get("arguments").cloned().unwrap_or(json!({}));
            match call(name, &args) {
                Ok(v) => json!({ "content": [{ "type": "text", "text": serde_json::to_string_pretty(&v).unwrap_or_default() }] }),
                Err(e) => json!({ "content": [{ "type": "text", "text": e }], "isError": true }),
            }
        }
        _ => return Some(json!({ "jsonrpc": "2.0", "id": id, "error": { "code": -32601, "message": format!("Method not found: {}", method) } })),
    };
    Some(json!({ "jsonrpc": "2.0", "id": id, "result": result }))
}

/// MCP 主循环：读 stdin 一行一条消息，回到 stdout
pub fn run_mcp() {
    let stdin = std::io::stdin();
    let mut out = std::io::stdout();
    for line in stdin.lock().lines() {
        let Ok(line) = line else { break };
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let msgs: Vec<Value> = match serde_json::from_str::<Value>(line) {
            Ok(Value::Array(a)) => a,
            Ok(v) => vec![v],
            Err(_) => {
                let _ = writeln!(out, "{}", json!({ "jsonrpc": "2.0", "id": null, "error": { "code": -32700, "message": "Parse error" } }));
                let _ = out.flush();
                continue;
            }
        };
        for m in msgs {
            if let Some(r) = handle(&m) {
                let _ = writeln!(out, "{}", r);
                let _ = out.flush();
            }
        }
    }
}
