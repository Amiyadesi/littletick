use std::path::PathBuf;

use chrono::{DateTime, Local, Utc};
use clap::{Parser, Subcommand};
use littletick_core::{
    default_db_path, parse_task_input, AiTaskStatus, CreateAiTaskInput, CreateTaskInput, Database,
    ExecutionType, InboxStatus, PlanSource, Priority, TaskFilter, TaskStatus, UpdateAiTaskInput,
};

#[derive(Parser)]
#[command(
    name = "littletick",
    about = "LittleTick · 小小待办命令行工具（与桌面端共享同一本地 SQLite 数据层）",
    version
)]
struct Cli {
    /// 可选：指定自定义 SQLite 数据库路径
    #[arg(long, global = true)]
    db: Option<PathBuf>,

    /// 可选：测试时钟（RFC3339），用于验证不同日期下的生命周期与展示
    #[arg(long, global = true)]
    now: Option<String>,

    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// 快速添加任务（支持本地自然语言规则解析）
    Add {
        text: String,
        #[arg(long)]
        today: bool,
        #[arg(long)]
        minutes: Option<i64>,
        #[arg(long)]
        category: Option<String>,
        #[arg(long, default_value = "ad_hoc")]
        source: String,
    },
    /// 列出任务
    List {
        #[arg(long)]
        today: bool,
        #[arg(long)]
        all: bool,
        #[arg(long)]
        json: bool,
    },
    /// 开始或恢复某个任务的专注计时
    Start { task_id: String },
    /// 暂停当前专注计时
    Pause,
    /// 完成指定任务
    Done { task_id: String },
    /// 设为或取消今日重点
    Focus {
        task_id: String,
        #[arg(long)]
        off: bool,
    },
    /// 临时想法收件箱（不计入今日待办）
    Inbox {
        #[command(subcommand)]
        action: InboxCommands,
    },
    /// 查看“找回思路”上下文
    Recover {
        #[arg(long)]
        json: bool,
    },
    /// 幂等导入真实初始任务（不会重复创建或覆盖用户修改）
    SeedImport,
    /// 查看今日时间预算
    Budget {
        #[arg(long)]
        json: bool,
    },
    /// 触发或撤销“今天够了”
    Enough {
        #[arg(long)]
        undo: bool,
        #[arg(long)]
        resume: bool,
    },
    /// 管理 AI 后台任务
    Ai {
        #[command(subcommand)]
        action: AiCommands,
    },
    /// 导出数据为 JSON 或 Markdown
    Export {
        #[arg(long, default_value = "md")]
        format: String,
        #[arg(long)]
        out: PathBuf,
    },
}

#[derive(Subcommand)]
enum InboxCommands {
    Add {
        text: String,
        #[arg(long, default_value = "")]
        notes: String,
    },
    List {
        #[arg(long)]
        all: bool,
        #[arg(long)]
        json: bool,
    },
    Archive {
        id: String,
    },
}

#[derive(Subcommand)]
enum AiCommands {
    Add {
        title: String,
        #[arg(long, default_value = "Codex")]
        agent: String,
        #[arg(long, default_value = "")]
        project: String,
        #[arg(long, default_value = "running")]
        status: String,
        #[arg(long)]
        path: Option<String>,
        #[arg(long)]
        note: Option<String>,
    },
    List {
        #[arg(long)]
        all: bool,
        #[arg(long)]
        json: bool,
    },
    Update {
        task_id: String,
        #[arg(long)]
        status: Option<String>,
        #[arg(long)]
        result: Option<String>,
        #[arg(long)]
        url: Option<String>,
    },
}

fn resolve_clock(now_arg: Option<&str>) -> Result<(DateTime<Utc>, DateTime<Local>), String> {
    if let Some(raw) = now_arg {
        let dt = DateTime::parse_from_rfc3339(raw)
            .map_err(|e| format!("无效测试时钟 ({raw}): {e}"))?;
        let utc = dt.with_timezone(&Utc);
        let local = utc.with_timezone(&Local);
        Ok((utc, local))
    } else {
        let utc = Utc::now();
        Ok((utc, utc.with_timezone(&Local)))
    }
}

fn parse_ai_status(s: &str) -> Result<AiTaskStatus, String> {
    match s.to_ascii_lowercase().as_str() {
        "queued" => Ok(AiTaskStatus::Queued),
        "running" => Ok(AiTaskStatus::Running),
        "waiting_confirm" | "waiting" => Ok(AiTaskStatus::WaitingConfirm),
        "completed" | "done" => Ok(AiTaskStatus::Completed),
        "failed" => Ok(AiTaskStatus::Failed),
        _ => Err(format!("无效 AI 任务状态: {s}")),
    }
}

fn short_task_id(id: &str) -> String {
    if let Some(rest) = id.strip_prefix("seed_sample_") {
        return rest.to_string();
    }
    if let Some(rest) = id.strip_prefix("seed_real_") {
        return rest.to_string();
    }
    id.chars().take(8).collect()
}

fn match_task_id(db: &Database, prefix: &str) -> Result<String, String> {
    let all = db
        .list_tasks(&TaskFilter {
            include_archived: true,
            ..Default::default()
        })
        .map_err(|e| e.to_string())?;
    let matches: Vec<_> = all
        .into_iter()
        .filter(|t| t.id == prefix || t.id.starts_with(prefix) || short_task_id(&t.id) == prefix)
        .collect();
    match matches.as_slice() {
        [only] => Ok(only.id.clone()),
        [] => Err(format!("未找到匹配的任务 ID: {prefix}")),
        _ => Err(format!("任务 ID 前缀不唯一: {prefix}")),
    }
}

fn match_ai_id(db: &Database, prefix: &str) -> Result<String, String> {
    let all = db.list_ai_tasks(true).map_err(|e| e.to_string())?;
    let matches: Vec<_> = all
        .into_iter()
        .filter(|t| t.id == prefix || t.id.starts_with(prefix))
        .collect();
    match matches.as_slice() {
        [only] => Ok(only.id.clone()),
        [] => Err(format!("未找到匹配的 AI 任务 ID: {prefix}")),
        _ => Err(format!("AI 任务 ID 前缀不唯一: {prefix}")),
    }
}

fn run() -> Result<(), String> {
    let cli = Cli::parse();
    let (now_utc, now_local) = resolve_clock(cli.now.as_deref())?;
    let today_str = now_local.format("%Y-%m-%d").to_string();
    let db_path = match cli.db {
        Some(p) => p,
        None => default_db_path().map_err(|e| e.to_string())?,
    };
    let mut db = Database::open(&db_path).map_err(|e| e.to_string())?;

    match cli.command {
        Commands::Add {
            text,
            today,
            minutes,
            category,
            source,
        } => {
            let draft = parse_task_input(&text, now_local.date_naive());
            let plan_source = match source.as_str() {
                "planned" => PlanSource::Planned,
                _ => PlanSource::AdHoc,
            };
            let planned_date = if today {
                Some(today_str)
            } else {
                draft.planned_date
            };
            if draft.execution_type == ExecutionType::Ai {
                let ai = db
                    .create_ai_task(CreateAiTaskInput {
                        title: draft.title,
                        agent_name: draft.ai_agent_hint.unwrap_or_else(|| "AI".to_string()),
                        project_name: String::new(),
                        status: AiTaskStatus::Queued,
                        task_id: None,
                        project_path: None,
                        result_note: None,
                        result_url: None,
                    })
                    .map_err(|e| e.to_string())?;
                println!(
                    "已创建 AI 任务 [{}] {} · {}",
                    &ai.id[..ai.id.len().min(8)],
                    ai.agent_name,
                    ai.title
                );
                return Ok(());
            }
            let task = db
                .create_task(CreateTaskInput {
                    title: draft.title,
                    description: String::new(),
                    category_id: category.or(draft.category_hint),
                    priority: draft.priority.unwrap_or(Priority::Medium),
                    status: None,
                    plan_source,
                    execution_type: ExecutionType::Human,
                    planned_date,
                    due_at: draft.due_at,
                    estimated_minutes: minutes.or(draft.estimated_minutes),
                    reminder_muted: false,
                    ..Default::default()
                })
                .map_err(|e| e.to_string())?;
            println!(
                "已创建任务 [{}] {} ({})",
                &task.id[..task.id.len().min(8)],
                task.title,
                task.planned_date.as_deref().unwrap_or("任务池")
            );
        }
        Commands::List { today, all, json } => {
            let tasks = if today {
                db.build_snapshot_at(now_utc, now_local, None, None)
                    .map_err(|e| e.to_string())?
                    .today_tasks
            } else {
                db.list_tasks_at(
                    &TaskFilter {
                        include_archived: all,
                        ..Default::default()
                    },
                    now_utc,
                    now_local.date_naive(),
                )
                .map_err(|e| e.to_string())?
            };
            if json {
                println!("{}", serde_json::to_string_pretty(&tasks).unwrap());
                return Ok(());
            }
            if tasks.is_empty() {
                println!("暂无任务。");
                return Ok(());
            }
            for t in tasks {
                let mark = match t.status {
                    TaskStatus::Completed => "x",
                    TaskStatus::InProgress => ">",
                    TaskStatus::Paused => "||",
                    _ => " ",
                };
                let focus = if t.is_today_focus && t.focus_date.as_deref() == Some(today_str.as_str()) {
                    "★"
                } else {
                    " "
                };
                let defer = if t.is_deferred { "[暂缓] " } else { "" };
                println!(
                    "[{mark}]{focus} {}  {defer}{} ({:?}, {}, {:?})",
                    short_task_id(&t.id),
                    t.title,
                    t.task_type,
                    t.planned_date.as_deref().unwrap_or("任务池"),
                    t.time_state
                );
            }
        }
        Commands::Start { task_id } => {
            let full_id = match_task_id(&db, &task_id)?;
            let t = db.start_task(&full_id, now_utc).map_err(|e| e.to_string())?;
            println!("开始计时: [{}] {}", short_task_id(&t.id), t.title);
        }
        Commands::Pause => match db.pause_active_timer(now_utc).map_err(|e| e.to_string())? {
            Some(t) => println!("已暂停: [{}] {}", short_task_id(&t.id), t.title),
            None => println!("当前没有正在计时的任务。"),
        },
        Commands::Done { task_id } => {
            let full_id = match_task_id(&db, &task_id)?;
            let t = db.complete_task(&full_id, now_utc).map_err(|e| e.to_string())?;
            println!("已完成: [{}] {}", short_task_id(&t.id), t.title);
        }
        Commands::Focus { task_id, off } => {
            let full_id = match_task_id(&db, &task_id)?;
            let t = db
                .set_task_today_focus(&full_id, !off, &today_str)
                .map_err(|e| e.to_string())?;
            println!(
                "{}: [{}] {}",
                if off { "已取消今日重点" } else { "已设为今日重点" },
                short_task_id(&t.id),
                t.title
            );
        }
        Commands::Inbox { action } => match action {
            InboxCommands::Add { text, notes } => {
                let item = db.create_inbox_item(&text, &notes).map_err(|e| e.to_string())?;
                println!(
                    "已投入 Inbox [{}] {}（不计入今日待办）",
                    &item.id[..8],
                    item.content
                );
            }
            InboxCommands::List { all, json } => {
                let items = db.list_inbox_items(all).map_err(|e| e.to_string())?;
                if json {
                    println!("{}", serde_json::to_string_pretty(&items).unwrap());
                    return Ok(());
                }
                for i in items {
                    println!("[{}] ({}) {}", &i.id[..8], i.status.as_str(), i.content);
                }
            }
            InboxCommands::Archive { id } => {
                let all = db.list_inbox_items(true).map_err(|e| e.to_string())?;
                let found = all
                    .into_iter()
                    .find(|i| i.id == id || i.id.starts_with(&id))
                    .ok_or_else(|| format!("未找到 Inbox 项: {id}"))?;
                db.update_inbox_status(&found.id, InboxStatus::Archived)
                    .map_err(|e| e.to_string())?;
                println!("已归档 Inbox 项 [{}]", &found.id[..8]);
            }
        },
        Commands::Recover { json } => {
            let view = db
                .build_recover_thought_at(now_utc, now_local)
                .map_err(|e| e.to_string())?;
            if json {
                println!("{}", serde_json::to_string_pretty(&view).unwrap());
                return Ok(());
            }
            match &view.active_timer {
                Some(a) => println!("当前任务: {} ({}m)", a.task_title, a.total_task_seconds / 60),
                None => println!("当前无正在计时任务"),
            }
            if let Some(n) = &view.suggested_next_task {
                println!("建议下一步: {}", n.title);
            }
            if !view.recent_inbox.is_empty() {
                println!("最近想法: {}", view.recent_inbox[0].content);
            }
        }
        Commands::SeedImport => {
            let report = db.import_real_initial_tasks(false).map_err(|e| e.to_string())?;
            println!(
                "导入完成：新增 {} 项，跳过已存在 {} 项",
                report.inserted, report.skipped_existing
            );
        }
        Commands::Budget { json } => {
            let snap = db
                .build_snapshot_at(now_utc, now_local, None, None)
                .map_err(|e| e.to_string())?;
            if json {
                println!("{}", serde_json::to_string_pretty(&snap.budget).unwrap());
                return Ok(());
            }
            let b = snap.budget;
            println!("日期: {}", b.date);
            println!("原定计划剩余: {} 分钟", b.planned_remaining_minutes);
            println!("临时新增预计: {} 分钟", b.ad_hoc_remaining_minutes);
            println!("今日已投入: {} 分钟", b.actual_today_seconds / 60);
            println!("剩余可用时间: {} 分钟", b.remaining_available_minutes);
            if b.is_over_budget {
                println!("提示: 超出预算约 {} 分钟，可按需调整。", b.over_budget_minutes);
            }
        }
        Commands::Enough { undo, resume } => {
            if undo {
                db.undo_enough_for_today(now_utc, resume)
                    .map_err(|e| e.to_string())?;
                println!("已撤销“今天够了”。");
            } else {
                db.activate_enough_for_today(now_utc)
                    .map_err(|e| e.to_string())?;
                println!("已进入“今天够了”休息状态（AI 后台任务未受影响）。");
            }
        }
        Commands::Ai { action } => match action {
            AiCommands::Add {
                title,
                agent,
                project,
                status,
                path,
                note,
            } => {
                let st = parse_ai_status(&status)?;
                let ai = db
                    .create_ai_task(CreateAiTaskInput {
                        title,
                        agent_name: agent,
                        project_name: project,
                        status: st,
                        task_id: None,
                        project_path: path,
                        result_note: note,
                        result_url: None,
                    })
                    .map_err(|e| e.to_string())?;
                println!(
                    "已创建 AI 任务 [{}] {} · {} ({})",
                    &ai.id[..8],
                    ai.agent_name,
                    ai.title,
                    ai.status.as_str()
                );
            }
            AiCommands::List { all, json } => {
                let list = db.list_ai_tasks(all).map_err(|e| e.to_string())?;
                if json {
                    println!("{}", serde_json::to_string_pretty(&list).unwrap());
                    return Ok(());
                }
                if list.is_empty() {
                    println!("暂无 AI 后台任务。");
                    return Ok(());
                }
                for a in list {
                    println!(
                        "[{}] {} | {} · {} ({})",
                        &a.id[..8],
                        a.status.as_str(),
                        a.agent_name,
                        a.title,
                        a.project_name
                    );
                }
            }
            AiCommands::Update {
                task_id,
                status,
                result,
                url,
            } => {
                let full_id = match_ai_id(&db, &task_id)?;
                let st = status.as_deref().map(parse_ai_status).transpose()?;
                let updated = db
                    .update_ai_task(UpdateAiTaskInput {
                        id: full_id,
                        status: st,
                        result_note: result.map(Some),
                        result_url: url.map(Some),
                        ..Default::default()
                    })
                    .map_err(|e| e.to_string())?;
                println!(
                    "已更新 AI 任务 [{}] {} ({})",
                    &updated.id[..8],
                    updated.title,
                    updated.status.as_str()
                );
            }
        },
        Commands::Export { format, out } => {
            if format.eq_ignore_ascii_case("json") {
                db.export_json_to_file(&out).map_err(|e| e.to_string())?;
            } else {
                db.export_markdown_to_file(&out).map_err(|e| e.to_string())?;
            }
            println!("已导出到 {}", out.display());
        }
    }

    Ok(())
}

fn main() {
    if let Err(err) = run() {
        eprintln!("错误: {err}");
        std::process::exit(1);
    }
}
