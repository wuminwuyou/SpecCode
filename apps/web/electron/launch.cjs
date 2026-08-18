// Electron 启动器 — 清除 ELECTRON_RUN_AS_NODE（本机环境被全局设置，会让 Electron 以纯 Node 运行、丢失内置 electron 模块）
// 用法：node electron/launch.cjs [electron 参数]（如 . / --version）

delete process.env.ELECTRON_RUN_AS_NODE
const { spawn } = require('child_process')
const electronPath = require('electron') // npm 包导出 electron.exe 路径

const child = spawn(electronPath, process.argv.slice(2), { stdio: 'inherit' })
child.on('exit', (code, signal) => {
  if (signal) process.kill(process.pid, signal)
  process.exit(code ?? 0)
})
