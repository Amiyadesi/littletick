# LittleTick 可选桌宠皮肤资源契约

桌宠不是 LittleTick 的核心功能，默认完全关闭（`skin: "none"`, `enabled: false`）。
在用户未提供正式本地美术资源前，LittleTick 不会渲染任何占位角色。

## 预留皮肤 ID

- `none`：无桌宠（默认）
- `amiya_desi`：Amiya_desi
- `lyra`：Lyra / 栖弦

## 目录结构

```text
<custom_asset_dir>/
├── manifest.json
├── idle.png
├── task_complete.png
├── reminder.png
├── rest.png
└── ai_complete.png
```

## `manifest.json` 示例

```json
{
  "id": "lyra",
  "display_name": "Lyra / 栖弦",
  "author": "Your Name",
  "license": "Personal / CC-BY-NC-4.0",
  "animations": [
    {
      "state": "idle",
      "file": "idle.png",
      "frame_count": 4,
      "frame_width": 128,
      "frame_height": 128,
      "fps": 6
    },
    {
      "state": "task_complete",
      "file": "task_complete.png"
    },
    {
      "state": "reminder",
      "file": "reminder.png"
    },
    {
      "state": "rest",
      "file": "rest.png"
    },
    {
      "state": "ai_complete",
      "file": "ai_complete.png"
    }
  ]
}
```

支持的状态值：`idle` | `task_complete` | `reminder` | `rest` | `ai_complete`。
在「设置 → 可选桌宠模式」中选择目录后，点击「校验」即可验证 `manifest.json` 与所有动画文件是否存在。
