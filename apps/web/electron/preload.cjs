// SpecCode 桌面壳 — preload 安全桥（contextIsolation）
// 渲染进程不直接访问 Node——只暴露最小 native 能力；菜单/文件对话框/托盘按需扩展

const { contextBridge } = require('electron')

contextBridge.exposeInMainWorld('specCode', {
  platform: process.platform,
  isElectron: true,
  versions: {
    electron: process.versions.electron,
    chrome: process.versions.chrome,
    node: process.versions.node,
  },
})
