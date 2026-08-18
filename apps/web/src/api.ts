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

// ─── 布局 / 校验 ───

export async function fetchLayout(): Promise<LayoutFile> {
  const resp = await fetch(`${API_BASE}/layout${archQuery()}`);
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
  const resp = await fetch(`${API_BASE}/check${archQuery()}`, { method: 'POST' });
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

// ─── M3 规约编辑（/api/spec、/api/spec/edit）───

export interface SpecData {
  yaml: string;
  hash: string;
}

/** 读规约（Monaco 编辑输入） */
export async function fetchSpec(): Promise<SpecData> {
  const resp = await fetch(`${API_BASE}/spec${archQuery()}`);
  if (!resp.ok) throw new Error(`HTTP ${resp.status}`);
  const json = await resp.json();
  if (!json.success) throw new Error(json.error || 'Unknown error');
  return json.data;
}

export interface SaveSpecError extends Error {
  conflict?: boolean;
  current_hash?: string;
}

/** 保存规约（base_hash 冲突 → 抛 conflict 错误，前端弹覆盖/重新加载） */
export async function saveSpec(yaml: string, baseHash?: string): Promise<{ hash: string }> {
  const resp = await fetch(`${API_BASE}/spec${archQuery()}`, {
    method: 'PUT',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ yaml, base_hash: baseHash ?? null }),
  });
  const json = await resp.json();
  if (!json.success) {
    const err: SaveSpecError = new Error(json.error || '保存失败');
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

/** 画布结构化编辑（重命名/删除/归属移动） */
export async function editSpec(op: EditSpecOp): Promise<{ yaml: string }> {
  const resp = await fetch(`${API_BASE}/spec/edit`, {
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

// ─── M3 资源管理器（/api/tree，VS Code 式左栏：项目全文件目录树）───

export interface TreeNode {
  name: string;
  path: string;
  dir: boolean;
  children?: TreeNode[];
}

export async function fetchTree(): Promise<{ project: string; dir: string; root: TreeNode[] }> {
  const resp = await fetch(`${API_BASE}/tree${archQuery()}`);
  if (!resp.ok) throw new Error(`HTTP ${resp.status}`);
  const json = await resp.json();
  if (!json.success) throw new Error(json.error || 'Unknown error');
  return json.data;
}
