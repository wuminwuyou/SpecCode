import { defineConfig } from 'vite'
import react from '@vitejs/plugin-react'

// 外壳（浏览器 MVP）→ 服务层（spec-server）API 代理
export default defineConfig({
  plugins: [react()],
  server: {
    port: 5173,
    proxy: {
      '/api': 'http://127.0.0.1:7311',
      '/healthz': 'http://127.0.0.1:7311',
    },
  },
})
