# LittleTick 未来集成契约说明

本文档定义后续外部系统（创作工作流、多语言分发矩阵、AI 代理、CLI、MCP Server）接入 LittleTick 的最小兼容数据结构。
当前版本**不**默认启动任何未授权网络服务，也不提前创建空置的自动化流水线。

## 1. 共享数据层与本地 CLI

所有外部本地脚本可优先通过 `littletick` CLI 与桌面端共享 SQLite（WAL 模式，`busy_timeout=5000ms`）：

- `littletick add "<text>"`：创建普通任务或 `#AI` 任务
- `littletick inbox add "<thought>"`：投入临时想法收件箱（不计入今日待办）
- `littletick inbox list [--json]`：查看待整理想法
- `littletick list --today [--json]`：查询今日重点/计划任务
- `littletick seed-import`：幂等导入初始真实任务（已存在 `seed_key` 不会重复创建或覆盖用户修改）
- `littletick ai add/list/update`：同步 AI 后台任务状态（与个人专注计时完全隔离）

## 2. 创作主题与多平台分发矩阵（预留契约）

对应 Rust 类型位于 `crates/littletick-core/src/contracts.rs`：

- `ContentTopicContract`：以创作主题为统一入口，包含 `article` / `video` / `image` 等资产类型。
- `ContentLanguageVariant`：每个语言版本独立记录制作状态（如中文/英文进度互不耦合）。
- `PlatformDistributionState`：记录各平台分发状态：
  - `pending_publish`（待发布）
  - `pending_localization`（待本地化）
  - `published`（已发布）
  - `failed`（失败）
  - `waiting_review`（等待审核）
  - `not_planned`（不计划发布）

后续外部工具（如 `content-publisher`、`video-pipeline`、`local-agent`）只需将**需要人工确认或处理**的事项以 `ExternalActionEnvelope` 同步到 LittleTick 的 `inbox` 或 `ai_tasks`。

## 3. MCP Server 预留方向（Phase 3）

未来若实现 MCP Server，应遵循：
- 默认关闭，需用户显式开启并配置访问令牌或仅绑定本地 stdio；
- 直接复用 `littletick-core` 的仓储与校验逻辑；
- 对写操作要求幂等键，避免重复创建任务或覆盖用户修改。
