# TD 工程启动器 MCP

让 Claude 直接使用 TD 工程启动器。功能都在启动器程序里（`td-launcher.exe --mcp`，和界面同一套代码），这个文件夹只是给 Claude 桌面端安装用的扩展包。

## 工具

| 工具 | 干什么 |
|---|---|
| `list_projects` | 列出 / 查找工程（关键词、状态、类型、分类） |
| `get_project` | 工程详情、所有 .toe、按《工程规范》逐条检查的结果 |
| `create_project` | 按规范新建工程：模板、组件（同名取最新版本）、案例自动编号、商单加 docs / deliver |
| `update_project` | 改状态（进行中 / 已完成 / 搁置）、标签、备注等标注 |
| `open_project` | 用 TouchDesigner 打开 |
| `list_components` | 组件库，标出实际会复制的版本 |
| `watermark_status` | 案例视频水印同步情况（生成还是在启动器里点「同步」） |
| `pack_project` | 打官网上传包（web）或交付包（order） |

## 安装

1. 先装好（或升级到）带 MCP 模式的启动器。
2. 打开一次启动器：它会把根目录、组件库这些设置同步到 `%APPDATA%\com.tdxuezhang.launcher\shared.json`，MCP 读这份。
3. 双击 `td-launcher.mcpb`，在 Claude 桌面端弹出的窗口里点安装。

删除、移动工程这类会丢数据的操作没有放进 MCP，在启动器界面里做。

## 改了之后重新打包

`npx @anthropic-ai/mcpb pack . td-launcher.mcpb`
