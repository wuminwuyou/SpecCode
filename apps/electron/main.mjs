// SpecCode 桌面壳 — Electron 主进程（ESM，Electron 28+ 原生支持；package.json type:module 下 CJS require('electron') 不被内置拦截）
// 模式：dev（未打包且未 SPECCODE_PROD=1）= 加载 vite dev server；prod（打包）= 本地静态服务 dist + 代理 /api → spec-server(8080)
// 学习 CC/Codex 处理办法：web 完成 UI，Electron 只做壳（原生窗口/后续菜单/托盘/更新）；内核/服务层不变

import { app, BrowserWindow } from 'electron'
import path from 'node:path'
import http from 'node:http'
import fs from 'node:fs'
import { fileURLToPath } from 'node:url'

const __dirname = path.dirname(fileURLToPath(import.meta.url))

const PROXY_TARGET = { host: '127.0.0.1', port: 8080 }
const DEV_URL = process.env.SPECCODE_DEV_URL || 'http://localhost:5186'
// dev = 未打包且未显式 SPECCODE_PROD=1；prod = 打包或显式指定（本地静态服务 dist + 代理）
const isDev = !app.isPackaged && process.env.SPECCODE_PROD !== '1'

function createWindow() {
  const win = new BrowserWindow({
    width: 1440,
    height: 900,
    minWidth: 960,
    minHeight: 600,
    title: 'SpecCode',
    backgroundColor: '#0d1117',
    webPreferences: {
      preload: path.join(__dirname, 'preload.cjs'),
      contextIsolation: true,
      nodeIntegration: false,
    },
  })

  if (isDev) {
    win.loadURL(DEV_URL)
    win.webContents.openDevTools({ mode: 'detach' })
  } else {
    startProdServer(win)
  }

  win.webContents.on('did-fail-load', (_e, code, desc) => {
    console.error('[speccode] 页面加载失败:', code, desc)
  })
  win.webContents.on('did-finish-load', () => {
    console.log('[speccode] 页面加载完成')
  })
}

// prod：本地静态服务 dist + /api|/healthz 代理到 spec-server(8080)
function startProdServer(win) {
  // 源码运行加载 ../web/dist（web 渲染器构建产物）；打包后 dist 已由 build 脚本拷贝到本地
  const dist = app.isPackaged
    ? path.join(__dirname, 'dist')
    : path.join(__dirname, '..', 'web', 'dist')
  const MIME = {
    '.html': 'text/html; charset=utf-8',
    '.js': 'application/javascript',
    '.css': 'text/css',
    '.json': 'application/json',
    '.png': 'image/png',
    '.jpg': 'image/jpeg',
    '.svg': 'image/svg+xml',
    '.ico': 'image/x-icon',
    '.woff2': 'font/woff2',
    '.wasm': 'application/wasm',
  }

  const server = http.createServer((req, res) => {
    const url = (req.url || '/').split('?')[0]

    // 代理内核 API → spec-server（vite dev 的 proxy 由 Electron 主进程替代）
    if (url.startsWith('/api') || url.startsWith('/healthz')) {
      const proxyReq = http.request(
        {
          host: PROXY_TARGET.host,
          port: PROXY_TARGET.port,
          path: req.url,
          method: req.method,
          headers: { ...req.headers, host: `${PROXY_TARGET.host}:${PROXY_TARGET.port}` },
        },
        (proxyRes) => {
          res.writeHead(proxyRes.statusCode || 500, proxyRes.headers)
          proxyRes.pipe(res)
        },
      )
      proxyReq.on('error', () => {
        res.writeHead(502, { 'Content-Type': 'text/plain' })
        res.end('spec-server 未启动（请先启动 8080 内核服务）')
      })
      req.pipe(proxyReq)
      return
    }

    // 静态资源（防目录穿越）
    const filePath = path.normalize(path.join(dist, url === '/' ? 'index.html' : url))
    if (!filePath.startsWith(dist)) {
      res.writeHead(403, { 'Content-Type': 'text/plain' })
      res.end('forbidden')
      return
    }
    fs.readFile(filePath, (err, data) => {
      if (err) {
        res.writeHead(404, { 'Content-Type': 'text/plain' })
        res.end('not found')
        return
      }
      const ext = path.extname(filePath).toLowerCase()
      res.writeHead(200, { 'Content-Type': MIME[ext] || 'application/octet-stream' })
      res.end(data)
    })
  })

  server.listen(0, '127.0.0.1', () => {
    const port = server.address().port
    console.log(`[speccode] 桌面壳静态服务 http://127.0.0.1:${port}`)
    win.loadURL(`http://127.0.0.1:${port}/`)
  })
}

app.whenReady().then(() => {
  createWindow()
  app.on('activate', () => {
    if (BrowserWindow.getAllWindows().length === 0) createWindow()
  })
})

app.on('window-all-closed', () => {
  if (process.platform !== 'darwin') app.quit()
})
