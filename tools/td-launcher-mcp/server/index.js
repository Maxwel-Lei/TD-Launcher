#!/usr/bin/env node
// TD 工程启动器 MCP 的转接：找到装好的 td-launcher.exe，用 --mcp 模式启动，把 stdio 原样接过去。
// 真正的功能都在启动器程序里（和界面同一套代码），升级启动器 MCP 就跟着升级。
'use strict';
const { spawn } = require('child_process');
const fs = require('fs');
const path = require('path');

const cands = [];
if (process.env.TD_LAUNCHER_EXE) cands.push(process.env.TD_LAUNCHER_EXE);
for (const drive of ['C', 'D', 'E', 'F']) {
  for (const pf of ['Program Files', 'Program Files (x86)']) cands.push(`${drive}:\\${pf}\\TD Launcher\\td-launcher.exe`);
}
if (process.env.LOCALAPPDATA) cands.push(path.join(process.env.LOCALAPPDATA, 'TD Launcher', 'td-launcher.exe'), path.join(process.env.LOCALAPPDATA, 'Programs', 'TD Launcher', 'td-launcher.exe'));
const exe = cands.find((p) => { try { return fs.statSync(p).isFile(); } catch (e) { return false; } });

if (!exe) {
  // 没装启动器：照样完成握手，调用工具时说明原因
  const msg = '没找到 TD 工程启动器（td-launcher.exe）。请先安装启动器，或设置环境变量 TD_LAUNCHER_EXE 指向它。';
  let buf = '';
  process.stdin.setEncoding('utf8');
  process.stdin.on('data', (d) => {
    buf += d;
    let i;
    while ((i = buf.indexOf('\n')) >= 0) {
      const line = buf.slice(0, i).trim(); buf = buf.slice(i + 1);
      if (!line) continue;
      let m; try { m = JSON.parse(line); } catch (e) { continue; }
      if (m.id === undefined || m.id === null) continue;
      let result;
      if (m.method === 'initialize') result = { protocolVersion: (m.params && m.params.protocolVersion) || '2025-06-18', capabilities: { tools: {} }, serverInfo: { name: 'td-launcher', version: '0' } };
      else if (m.method === 'tools/list') result = { tools: [] };
      else result = { content: [{ type: 'text', text: msg }], isError: true };
      process.stdout.write(JSON.stringify({ jsonrpc: '2.0', id: m.id, result }) + '\n');
    }
  });
} else {
  const child = spawn(exe, ['--mcp'], { stdio: ['pipe', 'pipe', 'inherit'], windowsHide: true });
  process.stdin.pipe(child.stdin);
  child.stdout.pipe(process.stdout);
  child.on('exit', (code) => process.exit(code || 0));
  process.stdin.on('end', () => { try { child.stdin.end(); } catch (e) {} });
}
