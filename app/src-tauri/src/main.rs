// 发布版在 Windows 上不弹黑色控制台窗口
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    // td-launcher.exe --mcp：不开界面，作为 MCP 服务器给 Claude 用（stdio）
    if std::env::args().any(|a| a == "--mcp") {
        td_launcher_lib::run_mcp();
        return;
    }
    td_launcher_lib::run()
}
