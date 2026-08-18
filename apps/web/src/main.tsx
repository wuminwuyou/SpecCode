import React from 'react'
import ReactDOM from 'react-dom/client'
import './index.css'
import './monaco' // Monaco 本地化加载（worker + loader 配置，须在任何编辑器挂载前）
import App from './App'

ReactDOM.createRoot(document.getElementById('root')!).render(
  <React.StrictMode>
    <App />
  </React.StrictMode>,
)
