# LittleTick · 小小待办

轻量级、完全离线、无强制登录与遥测的桌面常驻注意力与任务管理工具（时间感知版）。

它不是用来“监工”你的待办软件，而是你的**外置注意力面板**：始终安静地留在屏幕边缘，让你在大量长期目标与创作计划中只看到当下最值得关注的少数事项；同时把**自由娱乐、睡眠与休息**作为无惩罚的正式事项。

---

## 核心理念

- **渐进式信息展示**：即使导入大量长期任务与项目，桌面浮窗也保持固定尺寸与低视觉负担。
- **时间感知与生命周期分离**：区分“任务完成状态 (`status`)”与基于真实系统时间计算出的“时间状态 (`time_state`)”，时间流逝不等于任务完成。
- **今日重点与长期计划分离**：长期目标、未整理想法（Inbox）与暂缓项目不会自动涌入今日待办。
- **快速记录 & 找回思路**：本地规则解析 + 无需分类/日期的 Inbox + 非侵入式「找回思路」上下文面板。
- **允许计划变化，但保留原定计划**：`plan_source`、`execution_type`、`task_type`、`is_deferred`、`status` 各司其职。
- **AI 并行追踪，不混入个人专注**：AI 后台任务单独管理，绝不污染人类专注时长。

---

## 项目结构

```text
littletick/
├── Cargo.toml                  # Rust workspace（core / cli / desktop）
├── package.json                # Svelte 5 + Vite 7 + TypeScript 5 + Vitest
├── LICENSE                     # MIT + NO CLAUDE License (MITNC-1.0)
├── scripts/
│   └── generate_icons.py       # 多分辨率 PNG / ICO 图标生成脚本
├── docs/
│   ├── pet-skin-contract.md    # 可选桌宠本地资源包契约
│   └── integration-contracts.md# 未来创作/分发矩阵/AI/MCP 集成契约
├── crates/
│   ├── littletick-core/        # 核心领域、SQLite(WAL v2)、迁移、生命周期、幂等种子导入、NL 解析、计时、预算、提醒、备份导出
│   └── littletick-cli/         # 独立 CLI（共享 SQLite WAL 数据库，支持 --now 测试时钟）
├── src-tauri/                  # Tauri 2 桌面壳：三窗口、边缘吸附、DPI/多屏、托盘、全局快捷键、Win32 全屏/应用监测
└── src/                        # Svelte 5 + TypeScript 前端
    ├── views/
    │   ├── CapsuleView.svelte  # 常驻屏幕边缘胶囊
    │   ├── PopupView.svelte    # 固定尺寸快速展开面板（专注 / 找回思路 / Inbox）
    │   └── ManagerView.svelte  # 完整管理窗口（7 页 + 每日非强制规划引导）
    └── lib/
        ├── components/         # TaskItem / TaskEditor / QuickAddBar / BudgetBar / BarChart / EnoughModal / PetSlot
        ├── i18n/               # zh-CN（默认）、en-US、ja-JP
        ├── api.ts              # 强类型 Tauri IPC
        └── types.ts            # 与 Rust DTO 对齐的 TypeScript 类型
```

---

## 第二阶段主要更新

### 1. 渐进式信息展示
- **屏幕边缘胶囊 (`capsule`)**：固定 `196×68` 逻辑像素（折叠 `104×38`），仅展示当前任务、今日剩余任务数（不含长期目标/暂缓/Inbox）、计时状态、临近提醒与 AI 活跃数；悬停提供「? 找回思路」与折叠按钮。
- **快速展开面板 (`popup`)**：固定 `356×548` 逻辑像素（绝不随任务数量膨胀），顶部切换 `专注` / `找回思路` / `Inbox`。默认优先展示正在进行、下一项建议行动、今日重点（默认上限 3 项）与临近/到期日程；其余分组（今日其他任务、近期任务、长期任务池、等待中、AI 后台执行、已暂缓的项目）默认折叠显示计数，展开状态持久化保存。
- **完整管理窗口 (`manager`)**：新增「收件箱」、任务类型筛选、「仅顶层」开关、父子任务抽屉（子任务不会自动涌入今日）、今日重点星标、每日非强制「今天准备做什么？」规划引导（可随时跳过）。

### 2. 任务生命周期与真实时间感知
- 任务类型 `task_type`：`task` / `daily_plan` / `event` / `expiring_task` / `goal` / `recurring_task`
- 新增字段：`estimated_minutes_max`、`scheduled_start`、`scheduled_end`、`deadline`、`expires_at`、`review_at`、`recurrence_rule`、`parent_task_id`、`deferred_until`、`is_deferred`、`completion_policy`、`is_today_focus`、`focus_date`、`seed_key`、`related_task_ids`、`recurrence_source_id`、`recurrence_instance_date`
- 动态计算时间状态 `time_state`：`not_started` / `starting_soon` / `active_window` / `overdue` / `expired` / `needs_reschedule` / `deferred`
- 关键规则：
  - 使用真实系统时间与本地时区；提供 `Clock` trait 与 CLI `--now <rfc3339>` 测试时钟。
  - 当日计划跨日后进入 `needs_reschedule`（待重新安排），**绝不**误显示为今天任务。
  - 固定日程结束后进入 `expired`，不自动标记完成；有效期任务过期后停止重复提醒。
  - 长期目标不会自动变成今日任务；没有明确时间的事项不擅自制造截止日期。
  - 周期规则（`daily`、`weekdays`、`weekends`、`weekly:1,3,5`、`every:Nd`）按唯一约束 `(recurrence_source_id, recurrence_instance_date)` 生成独立实例，避免重复创建。

### 3. 示例任务幂等初始化
- 全新空数据库首次启动时自动导入 12 项通用示例任务（3 项当日计划 + 8 项待安排/长期目标 + 1 项默认暂缓项目），展示各生命周期类型；若数据库已存在任何任务（例如用户已有个人数据），则不会自动注入示例任务。
- 采用 `seed_key` 唯一索引 + `app_meta` 标记双层幂等保护：
  - 重复启动或手动点击「补齐示例初始任务」均**不会**生成重复记录。
  - **不会**覆盖用户已修改的标题、状态、日期或说明；**不会**重新创建用户已删除的任务。
  - 睡眠、休息、自由玩游戏示例标记 `completion_policy = "no_penalty_habit"`，不触发惩罚性提醒。

### 4. 数据库迁移（v1 → v2）
- 打开已有 v1 SQLite 数据库时，会先自动在 `backups/` 生成 `pre-v2-<timestamp>.db` 备份，随后在单一事务内通过 `ALTER TABLE` 补充新字段、创建 `inbox_items` 与 `task_switches` 表及索引，并将 `schema_migrations` 升级至 `2`。
- 完整保留已有任务、时间记录、AI 任务与设置（新设置字段全部带 `#[serde(default)]`）。
- 导出/备份格式同步升级为 `format_version = 2`，仍兼容导入 v1 JSON 备份。

### 5. “找回思路”与 Inbox
- 全局快捷键 `Ctrl+Alt+R`（可在设置自定义）或胶囊悬停 `?` 按钮打开「找回思路」，仅依据 LittleTick 内记录显示当前任务与计时、建议下一步、最近切换历史、最近添加的任务与想法。
- 独立 `inbox_items` 表保存临时想法，无需立即决定分类、优先级或日期，且不计入今日待办数。

---

## CLI 使用示例

```bash
littletick seed-import
littletick list --today
littletick --now "2026-12-23T09:00:00+08:00" list --today
littletick add "明天 19:00 复习概率论 60分钟 #学习"
littletick focus <task-id-or-short-key>
littletick start <task-id-or-short-key>
littletick pause
littletick done <task-id-or-short-key>
littletick inbox add "想到一个新的视频转场"
littletick inbox list
littletick recover
littletick budget
littletick enough
littletick enough --undo --resume
littletick ai add "优化游戏战斗逻辑" --agent codex --status running
littletick ai list --all
littletick ai update <ai-id-prefix> --status completed --result "已完成"
littletick export --format md --out ./littletick.md
littletick export --format json --out ./littletick-backup.json
```

数据默认路径（Windows）：
- SQLite：`%LOCALAPPDATA%\LittleTick\littletick.db`
- 自动备份：`%LOCALAPPDATA%\LittleTick\backups\`（每日最多 1 份，保留最近 7 份）

---

## 下载与运行（Windows）

可直接前往 GitHub [Releases](https://github.com/Amiyadesi/littletick/releases) 下载：
- `littletick-desktop.exe`：桌面端免安装可执行程序（需 Windows 10/11 与 WebView2 Runtime，Win11 默认自带）
- `littletick.exe`：命令行工具（与桌面端共享 `%LOCALAPPDATA%\LittleTick\littletick.db`）
- `SHA256SUMS.txt`：校验文件

校验示例（PowerShell）：
```powershell
Get-FileHash .\littletick-desktop.exe, .\littletick.exe -Algorithm SHA256
```

---

## 开发、测试与构建

```bash
npm install
npm run check
npm test
npm run build
cargo test -p littletick-core
cargo build --release -p littletick-cli
cargo tauri build --no-bundle
```

若本机未安装完整 Visual Studio Build Tools，可使用便携版 LLVM + `xwin` sysroot（`clang-cl` / `lld-link` / `llvm-lib` / `llvm-rc`）设置 `INCLUDE`、`LIB`、`CC_x86_64_pc_windows_msvc`、`CXX_x86_64_pc_windows_msvc`、`AR_x86_64_pc_windows_msvc`、`CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_LINKER`、`RC` 后执行上述 Cargo 命令。

---

## 已知限制与后续规划

- **WebView2 内存占用**：当前 `capsule` / `popup` / `manager` 三个 WebView 窗口随启动创建，后续可改为按需创建 `manager` 与 `popup` 窗口以进一步降低常驻内存。
- **跨平台原生钩子**：核心逻辑、SQLite、CLI、UI 均跨平台；全屏检测、前台进程统计与开机启动目前实现了 Windows 版本，macOS / Linux 为安全 stub（`src-tauri/src/platform/`）。
- **桌宠与 MCP Server（Phase 3）**：已预留契约文档（[docs/pet-skin-contract.md](docs/pet-skin-contract.md)、[docs/integration-contracts.md](docs/integration-contracts.md)），不渲染低质量占位角色，也不默认开放未授权网络接口。
- **安装包打包**：已构建 Release 可执行程序 `littletick-desktop.exe` 与 `littletick.exe`；NSIS/MSI 安装包需本机具备 WiX / NSIS 工具链后执行 `cargo tauri build`。

---

## 许可证

[MIT + NO CLAUDE License (MITNC-1.0)](LICENSE)（`SPDX-License-Identifier: LicenseRef-MITNC-1.0`）。

> 说明：MITNC-1.0 属于 Source-Available 定制许可（在 MIT 基础上排除了 Anthropic, PBC 及其关联方/代理的使用与训练抓取权限），不是 OSI 认证的开源许可证。完整条款见 [LICENSE](LICENSE)。
