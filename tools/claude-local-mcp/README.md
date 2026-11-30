# claude-local-mcp

给 Claude 用的本地 MCP 服务器：让 Claude 直接在这台 Windows 电脑上跑 PowerShell 命令（装软件、编译打包启动器、跑 ffmpeg、长任务放后台），不用再借 TouchDesigner 里的 Python 间接跑。

不依赖任何 npm 包，只要装了 Node.js 就能跑。

## 工具

| 工具 | 干什么 |
|---|---|
| `run_powershell` | 跑一条命令，等它结束返回输出和退出码（默认 120 秒超时，最多 1800 秒） |
| `start_job` | 后台跑长任务（编译、打包、批量转码），马上返回任务 ID |
| `job_status` | 看后台任务是否结束、退出码、最后几行输出 |
| `stop_job` | 结束一个后台任务 |

## 装进 Claude 桌面端

**最简单：** 双击同一个文件夹里的 `claude-local-mcp.mcpb`，Claude 桌面端会弹出安装窗口，点安装。扩展用桌面端自带的 Node 运行，不用另外配置。

**手动方式：** 在 `%APPDATA%\Claude\claude_desktop_config.json` 的 `mcpServers` 里加下面这段，然后重启 Claude 桌面端：

```json
"local-shell": {
  "command": "C:\\Program Files\\nodejs\\node.exe",
  "args": ["F:\\Projects\\VibeCoding\\TDFileManager\\tools\\claude-local-mcp\\server.js"]
}
```

改了 `server.js` 之后重新打包：把 `server.js` 复制成 `server/index.js`，和 `manifest.json` 放在一起，运行 `npx @anthropic-ai/mcpb pack`。

## 注意

这个服务器能执行任意命令，权限很大。Claude 桌面端每次调用工具都会先问你，建议保持这个确认，不要设成「总是允许」。
