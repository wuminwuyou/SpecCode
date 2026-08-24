// 服务层 API 客户端（技术设计 1.3 进程边界：浏览器 → 8080 spec-server）
// vite dev 代理 /api → http://127.0.0.1:8080（见 vite.config.ts）
// M3 项目切换：currentArchPath 全局状态 → API 带 ?arch_path= 参数

import type { LayoutFile } from './types';

const API_BASE = '/api';

// ─── 全局项目状态（项目切换，M3 D 决策）───
export let currentArchPath: string | undefined;

export function setCurrentArchPath(p: string | undefined) {
  currentArchPath = p;
}

const archQuery = () =>
  currentArchPath ? `?arch_path=${encodeURIComponent(currentArchPath)}` : '';

// ─── 当前项目文件夹（打开文件夹后，规约库/文件树按此定位）───
export let currentProjectPath: string | undefined;

export function setCurrentProjectPath(p: string | undefined) {
  currentProjectPath = p;
}

/** 是否有打开的项目（文件夹或架构）——默认无项目，未打开前树/画布显示占位 */
export const hasActiveProject = () => !!(currentProjectPath || currentArchPath);

const projectQuery = () =>
  currentProjectPath ? `?project=${encodeURIComponent(currentProjectPath)}` : '';

// 树/图/校验查询：project（打开文件夹）优先 + arch_path
const treeQuery = () => {
  const p = new URLSearchParams()
  if (currentProjectPath) p.set('project', currentProjectPath)
  if (currentArchPath) p.set('arch_path', currentArchPath)
  const s = p.toString()
  return s ? `?${s}` : ''
}

// ─── 布局 / 校验 ───

export async function fetchLayout(): Promise<LayoutFile> {
  const resp = await fetch(`${API_BASE}/layout${treeQuery()}`);
  if (!resp.ok) throw new Error(`HTTP ${resp.status}`);
  const json = await resp.json();
  if (!json.success) throw new Error(json.error || 'Unknown error');
  return json.data;
}

export async function saveLayout(layout: LayoutFile): Promise<LayoutFile> {
  const resp = await fetch(`${API_BASE}/layout/save`, {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(layout),
  });
  if (!resp.ok) throw new Error(`HTTP ${resp.status}`);
  const json = await resp.json();
  if (!json.success) throw new Error(json.error || 'Unknown error');
  return json.data;
}

export async function regenerateLayout(): Promise<LayoutFile> {
  const resp = await fetch(`${API_BASE}/layout/regen`, { method: 'POST' });
  if (!resp.ok) throw new Error(`HTTP ${resp.status}`);
  const json = await resp.json();
  if (!json.success) throw new Error(json.error || 'Unknown error');
  return json.data;
}

// ─── M2 规则校验 ───

export interface CheckViolation {
  rule_id: string;
  from: string;
  to: string;
  level: 'New' | 'Known';
  message: string;
}

export interface AllowCandidate {
  rule_id: string;
  from: string;
  to: string;
}

export interface CheckResult {
  architecture_type?: string;
  total: number;
  new_count: number;
  known_count: number;
  resolved_count: number;
  warnings: string[];
  new_violations: CheckViolation[];
  known_violations: CheckViolation[];
  allow_candidates?: AllowCandidate[];
  baseline_commit?: string;
  has_baseline: boolean;
}

/** 规约级校验（arch_path 项目切换） */
export async function fetchCheck(): Promise<CheckResult> {
  const resp = await fetch(`${API_BASE}/check${treeQuery()}`, { method: 'POST' });
  if (!resp.ok) throw new Error(`HTTP ${resp.status}`);
  const json = await resp.json();
  if (!json.success) throw new Error(json.error || 'Unknown error');
  return json.data;
}

export async function createBaseline(): Promise<{ known_count: number; commit: string }> {
  const resp = await fetch(`${API_BASE}/baseline`, { method: 'POST' });
  if (!resp.ok) throw new Error(`HTTP ${resp.status}`);
  const json = await resp.json();
  if (!json.success) throw new Error(json.error || 'Unknown error');
  return json.data;
}

export async function rebaseBaseline(): Promise<{ known_count: number; commit: string }> {
  const resp = await fetch(`${API_BASE}/rebase`, { method: 'POST' });
  if (!resp.ok) throw new Error(`HTTP ${resp.status}`);
  const json = await resp.json();
  if (!json.success) throw new Error(json.error || 'Unknown error');
  return json.data;
}

// ─── M3 任意文件编辑（/api/file，取代 /api/spec 的规约专用读写）───

export interface FileData {
  content: string;
  hash: string;
  path: string;
  name: string;
  is_arch: boolean;
}

const fileQuery = (path?: string) => {
  const params = new URLSearchParams();
  if (currentProjectPath) params.set('project', currentProjectPath);
  if (currentArchPath) params.set('arch_path', currentArchPath);
  if (path) params.set('path', path);
  const s = params.toString();
  return s ? `?${s}` : '';
};

/** 读任意文件（path 缺省 → 当前项目 architecture.yaml） */
export async function fetchFile(path?: string): Promise<FileData> {
  const resp = await fetch(`${API_BASE}/file${fileQuery(path)}`);
  if (!resp.ok) throw new Error(`HTTP ${resp.status}`);
  const json = await resp.json();
  if (!json.success) throw new Error(json.error || 'Unknown error');
  return json.data;
}

export interface SaveFileError extends Error {
  conflict?: boolean;
  current_hash?: string;
}

/** 保存任意文件（base_hash 冲突 → 抛 conflict 错误，前端弹覆盖/重新加载） */
export async function saveFile(
  content: string,
  baseHash?: string,
  path?: string,
): Promise<{ hash: string; is_arch: boolean }> {
  const resp = await fetch(`${API_BASE}/file${fileQuery(path)}`, {
    method: 'PUT',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ content, base_hash: baseHash ?? null }),
  });
  const json = await resp.json();
  if (!json.success) {
    const err: SaveFileError = new Error(json.error || '保存失败');
    if (json.conflict) {
      err.conflict = true;
      err.current_hash = json.current_hash;
    }
    throw err;
  }
  return json.data;
}

export interface EditSpecOp {
  rename?: { id: string; new_name: string };
  delete?: { id: string };
  move?: { id: string; target_module: string };
}

/** 画布结构化编辑（重命名/删除/归属移动，POST /api/arch/edit） */
export async function editSpec(op: EditSpecOp): Promise<{ yaml: string }> {
  const resp = await fetch(`${API_BASE}/arch/edit`, {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(op),
  });
  const json = await resp.json();
  if (!json.success) throw new Error(json.error || '编辑失败');
  return json.data;
}

// ─── M3 豁免管理（/api/exemptions）───

export interface Exemption {
  id: string;
  from: string;
  to: string;
  reason?: string;
}

export async function fetchExemptions(): Promise<{ exemptions: Exemption[] }> {
  const resp = await fetch(`${API_BASE}/exemptions${archQuery()}`);
  if (!resp.ok) throw new Error(`HTTP ${resp.status}`);
  const json = await resp.json();
  if (!json.success) throw new Error(json.error || 'Unknown error');
  return json.data;
}

export async function saveExemptions(exemptions: Exemption[]): Promise<{ count: number }> {
  const resp = await fetch(`${API_BASE}/exemptions${archQuery()}`, {
    method: 'PUT',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ exemptions }),
  });
  const json = await resp.json();
  if (!json.success) throw new Error(json.error || '保存失败');
  return json.data;
}

// ─── M3 项目列表（/api/projects，IDE Open Recent 式）───

export interface ProjectInfo {
  name: string;
  path: string;
  arch_path: string;
}

export async function fetchProjects(): Promise<ProjectInfo[]> {
  const resp = await fetch(`${API_BASE}/projects`);
  if (!resp.ok) throw new Error(`HTTP ${resp.status}`);
  const json = await resp.json();
  if (!json.success) throw new Error(json.error || 'Unknown error');
  return json.data.projects;
}

// ─── 规约库（阶段二，/api/spec-library）───

export interface SpecLibraryNode {
  id: string;
  kind: string;
  dimension: string;
  spec_type?: string | null;
  name: string;
  path: string;
  status?: string | null;
  strength?: string | null;
  priority?: string | null;
  parent?: string | null;
  summary?: string | null;
}

export interface SpecLibraryEdge {
  from: string;
  to: string;
  type: string;
  source?: string | null;
}

/** 文档层规约图（画布） */
export async function fetchSpecLibraryGraph(): Promise<{
  nodes: SpecLibraryNode[];
  edges: SpecLibraryEdge[];
}> {
  const resp = await fetch(`${API_BASE}/spec-library/graph${projectQuery()}`);
  if (!resp.ok) throw new Error(`HTTP ${resp.status}`);
  const json = await resp.json();
  if (!json.success) throw new Error(json.error || 'Unknown error');
  return json.data;
}

/** 文档层节点（两级图）+ 子条目数 */
export async function fetchSpecLibraryDocuments(): Promise<
  { node: SpecLibraryNode; child_count: number }[]
> {
  const resp = await fetch(`${API_BASE}/spec-library/documents${projectQuery()}`);
  if (!resp.ok) throw new Error(`HTTP ${resp.status}`);
  const json = await resp.json();
  if (!json.success) throw new Error(json.error || 'Unknown error');
  return json.data.documents;
}

/** 条目聚焦子图（双击文档下钻） */
export async function fetchSpecLibrarySubgraph(parent: string): Promise<{
  nodes: SpecLibraryNode[];
  edges: SpecLibraryEdge[];
}> {
  const resp = await fetch(`${API_BASE}/spec-library/subgraph?id=${encodeURIComponent(parent)}${projectQuery()}`);
  if (!resp.ok) throw new Error(`HTTP ${resp.status}`);
  const json = await resp.json();
  if (!json.success) throw new Error(json.error || 'Unknown error');
  return json.data;
}

/** 节点检索（壳精确 + FTS5） */
export async function fetchSpecLibraryNodes(params: {
  dimension?: string;
  kind?: string;
  q?: string;
}): Promise<SpecLibraryNode[]> {
  const qs = new URLSearchParams();
  if (params.dimension) qs.set('dimension', params.dimension);
  if (params.kind) qs.set('kind', params.kind);
  if (params.q) qs.set('q', params.q);
  const resp = await fetch(`${API_BASE}/spec-library/nodes?${qs}${projectQuery()}`);
  if (!resp.ok) throw new Error(`HTTP ${resp.status}`);
  const json = await resp.json();
  if (!json.success) throw new Error(json.error || 'Unknown error');
  return json.data.nodes;
}

/** 重建索引 */
export async function rebuildSpecLibraryIndex(): Promise<{
  nodes: number;
  documents: number;
  edges: number;
  errors: number;
}> {
  const resp = await fetch(`${API_BASE}/spec-library/index/rebuild`, { method: 'POST' });
  if (!resp.ok) throw new Error(`HTTP ${resp.status}`);
  const json = await resp.json();
  if (!json.success) throw new Error(json.error || 'Unknown error');
  return json.data;
}

// ─── M3 资源管理器（/api/tree，VS Code 式左栏：项目全文件目录树）───

export interface TreeNode {
  name: string;
  path: string;
  dir: boolean;
  children?: TreeNode[];
}

export async function fetchTree(): Promise<{
  project: string;
  dir: string;
  arch_path: string;
  root: TreeNode[];
}> {
  const resp = await fetch(`${API_BASE}/tree${treeQuery()}`);
  if (!resp.ok) throw new Error(`HTTP ${resp.status}`);
  const json = await resp.json();
  if (!json.success) throw new Error(json.error || 'Unknown error');
  return json.data;
}

// ─── Agent Harness（A2 事件流，Agent 面板集成验证）───

export type HarnessEvent = {
  type: string
  [k: string]: unknown
}

export type HarnessRunResult = {
  events: HarnessEvent[]
  summary: {
    turns: number
    blocked: number
    written: number
    teach_count: number
    plan_accepted: boolean
    exempt_count: number
    elapsed_ms: number
    token_in?: number
    token_out?: number
    token_total?: number
    token_steps?: number
  }
}

export async function runHarness(task: string): Promise<HarnessRunResult> {
  // 单一源：Agent 与中间栏规约库同用打开项目的 .speccode/library.db（无项目时后端回退默认）
  const resp = await fetch(`${API_BASE}/harness/run`, {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ task, project: currentProjectPath }),
  })
  if (!resp.ok) throw new Error(`HTTP ${resp.status}`)
  const json = await resp.json()
  if (!json.success) throw new Error(json.error || 'Unknown error')
  return { events: json.events, summary: json.summary }
}

/** A2 事件流（SSE）：实时消费 harness 事件，直到 summary 结束。
 *  onEvent 每收到一个事件调用一次；返回 { events, summary }（供状态展示）。 */
export async function streamHarness(
  task: string,
  onEvent: (ev: HarnessEvent) => void,
): Promise<HarnessRunResult> {
  const resp = await fetch(`${API_BASE}/harness/stream`, {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ task, project: currentProjectPath }),
  })
  if (!resp.ok) throw new Error(`HTTP ${resp.status}`)
  if (!resp.body) throw new Error('无响应体')
  const reader = resp.body.getReader()
  const decoder = new TextDecoder()
  const events: HarnessEvent[] = []
  let summary: HarnessRunResult['summary'] | null = null
  let buf = ''
  for (;;) {
    const { done, value } = await reader.read()
    if (done) break
    buf += decoder.decode(value, { stream: true })
    // SSE 帧以空行分隔；行前缀 "data: "
    let idx: number
    while ((idx = buf.indexOf('\n\n')) >= 0) {
      const frame = buf.slice(0, idx)
      buf = buf.slice(idx + 2)
      const line = frame.split('\n').find((l) => l.startsWith('data:'))
      if (!line) continue
      try {
        const ev = JSON.parse(line.slice(5).trim())
        if (ev.type === 'summary') {
          summary = ev.summary
        } else {
          events.push(ev)
          onEvent(ev)
        }
      } catch {
        // 忽略畸形帧
      }
    }
  }
  if (!summary) throw new Error('流提前结束（未收到 summary）')
  return { events, summary }
}

// ─── 打开文件夹（选择打开 + 自动查找规约库）───

export type OpenProjectResult = {
  name: string
  path: string
  arch_path: string
  library_found: boolean
}

export async function openProject(arg: { path?: string; name?: string }): Promise<OpenProjectResult> {
  const resp = await fetch(`${API_BASE}/project/open`, {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(arg),
  })
  if (!resp.ok) throw new Error(`HTTP ${resp.status}`)
  const json = await resp.json()
  if (!json.success) throw new Error(json.error || 'Unknown error')
  return json.data
}
