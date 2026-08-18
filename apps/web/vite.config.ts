import { defineConfig } from 'vite'
import react from '@vitejs/plugin-react'
import tailwindcss from '@tailwindcss/vite'

// 外壳（浏览器 MVP）→ 服务层（spec-server）API 代理
// spec-server 绑定 8080（技术设计 1.3 进程边界；M1 画布验证固定 8080）
export default defineConfig({
  plugins: [react(), tailwindcss()],
  server: {
    port: 5186,
    proxy: {
      '/api': 'http://127.0.0.1:8080',
      '/healthz': 'http://127.0.0.1:8080',
    },
  },
})
