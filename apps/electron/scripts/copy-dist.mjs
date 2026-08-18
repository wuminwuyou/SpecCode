// 打包前把 web 渲染器构建产物拷贝到 apps/electron/dist（electron-builder 只打包项目目录内文件）
import fs from 'node:fs'
import { fileURLToPath } from 'node:url'
import path from 'node:path'

const here = path.dirname(fileURLToPath(import.meta.url))
const src = path.join(here, '..', '..', 'web', 'dist')
const dst = path.join(here, '..', 'dist')

fs.rmSync(dst, { recursive: true, force: true })
fs.cpSync(src, dst, { recursive: true })
console.log(`[speccode] web dist 已拷贝到 ${dst}`)
