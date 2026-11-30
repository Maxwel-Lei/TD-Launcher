#!/usr/bin/env node
// claude-local-mcp · 给 Claude 用的本地 MCP 服务器（Windows）
// 让 Claude 在这台电脑上跑 PowerShell 命令：装软件、编译打包、跑 ffmpeg、长任务放后台。
// 不依赖任何 npm 包，只用 Node 自带模块；MCP 走 stdio（一行一条 JSON-RPC 消息）。
// 权限很大：Claude 桌面端每次调用工具都会先问你，建议保持这个确认。
'use strict';
const { spawn } = require('child_process');
const fs = require('fs');
const os = require('os');
const path = require('path');

const VERSION = '1.0.0';
const MAX_OUT = 40000; // 一次返回给 Claude 的输出上限（字符），太长只留头尾
const JOB_DIR = path.join(os.tmpdir(), 'claude-local-mcp-jobs');
fs.mkdirSync(JOB_DIR, { recursive: true });
const jobs = new Map(); // id → { proc, log, cmd, cwd, start, end, code }

// PowerShell 输出统一 UTF-8，中文路径和报错不乱码
const PS_PRE = '[Console]::OutputEncoding=[Text.Encoding]::UTF8;$OutputEncoding=[Text.Encoding]::UTF8;$ProgressPreference="SilentlyContinue";';
function psArgs(command) {
  return ['-NoLogo', '-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'Bypass', '-Command', PS_PRE + command];
}

// 常用工具的目录补进 PATH（Claude 桌面端启动的进程拿到的 PATH 可能不全）
function env() {
  const e = { ...process.env };
  const home = os.homedir();
  const extra = [
    path.join(home, '.cargo', 'bin'),
    'C:\\Program Files\\nodejs',
    path.join(home, 'AppData', 'Roaming', 'npm'),
    path.join(home, 'AppData', 'Local', 'Microsoft', 'WinGet', 'Links'),
    path.join(home, 'AppData', 'Local', 'Microsoft', 'WindowsApps'),
    'C:\\Program Files\\Git\\cmd',
  ];
  e.PATH = extra.join(';') + ';' + (e.PATH || e.Path || '');
  return e;
}

function clip(s) {
  if (s.length <= MAX_OUT) return s;
  const half = Math.floor(MAX_OUT / 2);
  return s.slice(0, half) + `\n\n…（中间省略 ${s.length - MAX_OUT} 个字符）…\n\n` + s.slice(-half);
}

function checkCwd(cwd) {
  if (!cwd) return os.homedir();
  if (!fs.existsSync(cwd) || !fs.statSync(cwd).isDirectory()) throw new Error('工作目录不存在：' + cwd);
  return cwd;
}

// 跑一条命令，等它结束（或超时）再返回
function runCommand({ command, cwd, timeout_sec }) {
  return new Promise((resolve) => {
    let dir;
    try { dir = checkCwd(cwd); } catch (e) { return resolve({ text: String(e.message), isError: true }); }
    const limit = Math.min(Math.max(Number(timeout_sec) || 120, 1), 1800) * 1000;
    const t0 = Date.now();
    // stdin 不接管道：PowerShell 在 stdin 是管道时有时会等输入，卡住不退出
    const p = spawn('powershell.exe', psArgs(command), { cwd: dir, env: env(), windowsHide: true, stdio: ['ignore', 'pipe', 'pipe'] });
    let out = '', err = '', killed = false;
    p.stdout.on('data', (d) => { out += d.toString('utf8'); });
    p.stderr.on('data', (d) => { err += d.toString('utf8'); });
    const timer = setTimeout(() => { killed = true; spawn('taskkill', ['/PID', String(p.pid), '/T', '/F'], { windowsHide: true }); }, limit);
    p.on('error', (e) => { clearTimeout(timer); resolve({ text: '启动失败：' + e.message, isError: true }); });
    p.on('close', (code) => {
      clearTimeout(timer);
      const secs = ((Date.now() - t0) / 1000).toFixed(1);
      let text = `退出码 ${code}，用时 ${secs} 秒${killed ? `（超过 ${limit / 1000} 秒被结束了；长任务请用 start_job）` : ''}\n`;
      if (out.trim()) text += `\n--- 输出 ---\n${out.trimEnd()}\n`;
      if (err.trim()) text += `\n--- 错误输出 ---\n${err.trimEnd()}\n`;
      resolve({ text: clip(text), isError: killed || code !== 0 });
    });
  });
}

// 后台任务：编译、打包、长时间渲染。输出写进日志文件，用 job_status 看
function startJob({ command, cwd, name }) {
  const dir = checkCwd(cwd);
  const id = (name ? String(name).replace(/[^\w\-]/g, '_').slice(0, 30) + '-' : '') + Date.now().toString(36);
  const log = path.join(JOB_DIR, id + '.log');
  const fd = fs.openSync(log, 'w');
  const p = spawn('powershell.exe', psArgs(command), { cwd: dir, env: env(), windowsHide: true, stdio: ['ignore', fd, fd] });
  const job = { proc: p, log, cmd: command, cwd: dir, start: Date.now(), end: null, code: null };
  p.on('close', (code) => { job.end = Date.now(); job.code = code; try { fs.closeSync(fd); } catch (e) {} });
  p.on('error', (e) => { job.end = Date.now(); job.code = -1; fs.appendFileSync(log, '\n启动失败：' + e.message); });
  jobs.set(id, job);
  return `后台任务已启动：${id}\n日志：${log}\n用 job_status 查看进度。`;
}

function tail(file, n) {
  try {
    const s = fs.readFileSync(file).toString('utf8');
    const lines = s.split(/\r?\n/);
    return lines.slice(-n).join('\n');
  } catch (e) { return '（还没有输出）'; }
}

function jobStatus({ id, lines }) {
  if (!id) {
    if (!jobs.size) return '没有后台任务。';
    return [...jobs.entries()].map(([k, j]) => `${k} · ${j.end ? `已结束（退出码 ${j.code}）` : '运行中'} · ${Math.round(((j.end || Date.now()) - j.start) / 1000)} 秒 · ${j.cmd.slice(0, 80)}`).join('\n');
  }
  const j = jobs.get(id);
  if (!j) throw new Error('没有这个任务：' + id);
  const st = j.end ? `已结束，退出码 ${j.code}` : '运行中';
  return clip(`${id} · ${st} · ${Math.round(((j.end || Date.now()) - j.start) / 1000)} 秒\n命令：${j.cmd}\n\n--- 最后 ${lines || 40} 行 ---\n${tail(j.log, Math.min(Number(lines) || 40, 500))}`);
}

function stopJob({ id }) {
  const j = jobs.get(id);
  if (!j) throw new Error('没有这个任务：' + id);
  if (j.end) return `${id} 已经结束了（退出码 ${j.code}）`;
  spawn('taskkill', ['/PID', String(j.proc.pid), '/T', '/F'], { windowsHide: true });
  return `已结束 ${id}`;
}

const TOOLS = [
  {
    name: 'run_powershell',
    description: '在这台 Windows 电脑上跑一条 PowerShell 命令，等它结束后返回输出和退出码。适合短命令（默认 120 秒超时，最多 1800 秒）；编译、打包、长时间渲染请用 start_job。输出是 UTF-8，中文正常。',
    inputSchema: {
      type: 'object',
      properties: {
        command: { type: 'string', description: 'PowerShell 命令或脚本' },
        cwd: { type: 'string', description: '工作目录（绝对路径），不填就是用户主目录' },
        timeout_sec: { type: 'number', description: '超时秒数，默认 120，最多 1800' },
      },
      required: ['command'],
    },
  },
  {
    name: 'start_job',
    description: '在后台启动一条 PowerShell 命令（编译、打包、批量转码之类要跑很久的），马上返回任务 ID；输出写进日志，用 job_status 查看。',
    inputSchema: {
      type: 'object',
      properties: {
        command: { type: 'string', description: 'PowerShell 命令或脚本' },
        cwd: { type: 'string', description: '工作目录（绝对路径）' },
        name: { type: 'string', description: '任务名，方便认（可选）' },
      },
      required: ['command'],
    },
  },
  {
    name: 'job_status',
    description: '查看后台任务：不填 id 列出所有任务；填 id 看它是否结束、退出码和最后几行输出。',
    inputSchema: {
      type: 'object',
      properties: {
        id: { type: 'string', description: '任务 ID（start_job 返回的）' },
        lines: { type: 'number', description: '看最后多少行，默认 40' },
      },
    },
  },
  {
    name: 'stop_job',
    description: '结束一个还在跑的后台任务（连同它启动的子进程）。',
    inputSchema: { type: 'object', properties: { id: { type: 'string' } }, required: ['id'] },
  },
];

async function callTool(name, args) {
  args = args || {};
  try {
    switch (name) {
      case 'run_powershell': {
        if (!args.command) throw new Error('command 不能为空');
        const r = await runCommand(args);
        return { content: [{ type: 'text', text: r.text }], isError: r.isError };
      }
      case 'start_job':
        if (!args.command) throw new Error('command 不能为空');
        return { content: [{ type: 'text', text: startJob(args) }] };
      case 'job_status':
        return { content: [{ type: 'text', text: jobStatus(args) }] };
      case 'stop_job':
        return { content: [{ type: 'text', text: stopJob(args) }] };
      default:
        throw new Error('没有这个工具：' + name);
    }
  } catch (e) {
    return { content: [{ type: 'text', text: String(e.message || e) }], isError: true };
  }
}

/* ---------- MCP（JSON-RPC over stdio，一行一条消息） ---------- */
function send(msg) { process.stdout.write(JSON.stringify(msg) + '\n'); }

async function handle(msg) {
  const { id, method, params } = msg;
  if (id === undefined || id === null) return; // 通知（notifications/initialized 等）不用回
  try {
    let result;
    switch (method) {
      case 'initialize':
        result = {
          protocolVersion: (params && params.protocolVersion) || '2025-06-18',
          capabilities: { tools: { listChanged: false } },
          serverInfo: { name: 'claude-local-mcp', version: VERSION },
          instructions: '这台 Windows 电脑的本地命令行。短命令用 run_powershell，编译打包等长任务用 start_job + job_status。用户的工程在 F:\\Projects 下。',
        };
        break;
      case 'ping':
        result = {};
        break;
      case 'tools/list':
        result = { tools: TOOLS };
        break;
      case 'tools/call':
        result = await callTool(params && params.name, params && params.arguments);
        break;
      default:
        return send({ jsonrpc: '2.0', id, error: { code: -32601, message: 'Method not found: ' + method } });
    }
    send({ jsonrpc: '2.0', id, result });
  } catch (e) {
    send({ jsonrpc: '2.0', id, error: { code: -32603, message: String(e.message || e) } });
  }
}

let buf = '';
process.stdin.setEncoding('utf8');
process.stdin.on('data', (chunk) => {
  buf += chunk;
  let i;
  while ((i = buf.indexOf('\n')) >= 0) {
    const line = buf.slice(0, i).trim();
    buf = buf.slice(i + 1);
    if (!line) continue;
    let msg;
    try { msg = JSON.parse(line); } catch (e) { send({ jsonrpc: '2.0', id: null, error: { code: -32700, message: 'Parse error' } }); continue; }
    if (Array.isArray(msg)) msg.forEach(handle); else handle(msg);
  }
});
process.stdin.on('end', () => process.exit(0));
