# SpecCode Electron 壳（桌面外壳）

桌面打包形态——Codex 式「单内核、多外壳」中的桌面外壳。**Web 先行，Electron 打包**（CC/Codex 处理办法）。

- **内核/服务层不变**：渲染进程通过 `/api` 消费本地 spec-server(8080)，Electron 主进程只在打包后替代 vite 代理
- **布局**：
  - `main.mjs` — 主进程（dev 加载 vite / prod 本地静态服务 `dist` + 代理 `/api|/healthz` → 8080）
  - `preload.cjs` — contextBridge 安全桥（native 能力按需扩展：菜单/文件对话框/托盘）
  - `launch.cjs` — 启动器（清除 `ELECTRON_RUN_AS_NODE`，本机全局设置会让 Electron 以纯 Node 运行）
  - `scripts/copy-dist.mjs` — 打包前把 `../web/dist` 拷贝到本地 `dist`（electron-builder 只打包项目目录内文件）
- **命令**（在 `apps/electron` 下）：
  - `npm run dev` — 起 web vite(5186) + Electron 窗口（HMR）
  - `npm run start` — 加载已构建的 `../web/dist`（需先 `npm --prefix ../web run build` + spec-server 8080）
  - `npm run dist` — 构建 web + 拷贝 dist + electron-builder 打包（win nsis → `release/`）
- **注意**：`ELECTRON_RUN_AS_NODE=1` 是本机全局环境变量，必须经 `launch.cjs` 启动（`npm run start/dev` 已内置）
- **远期备选**：Tauri（Rust + 系统 webview 更轻，但需自研生态组件多）——记录不阻断
- **相关**：技术设计 2.2 应用选型、《SpecCode Agent 开发文档.md》§4.3 外壳矩阵
