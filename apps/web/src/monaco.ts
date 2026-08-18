// Monaco 本地化加载（IDE 应支持本地化加载与编辑，不依赖 CDN）
// 导入完整 monaco（含全部语言 tokenizer：yaml/ts/rust/java/py/md…）+ 语言 worker
// 供 @monaco-editor/react 的 loader 使用（替代默认 jsdelivr CDN 加载）

import * as monaco from 'monaco-editor'
// 0.56 exports map 已含 esm/vs 前缀——导入路径不带 esm/vs/，带 .js 命中 `./*.js` 模式
import editorWorker from 'monaco-editor/editor/editor.worker.js?worker'
import jsonWorker from 'monaco-editor/language/json/json.worker.js?worker'
import cssWorker from 'monaco-editor/language/css/css.worker.js?worker'
import htmlWorker from 'monaco-editor/language/html/html.worker.js?worker'
import tsWorker from 'monaco-editor/language/typescript/ts.worker.js?worker'
import { loader } from '@monaco-editor/react'

self.MonacoEnvironment = {
  getWorker(_: unknown, label: string) {
    if (label === 'json') return new jsonWorker()
    if (label === 'css' || label === 'scss' || label === 'less') return new cssWorker()
    if (label === 'html' || label === 'handlebars' || label === 'razor') return new htmlWorker()
    if (label === 'typescript' || label === 'javascript') return new tsWorker()
    return new editorWorker()
  },
}

loader.config({ monaco })
