// 服务层 API 客户端（技术设计 1.3 进程边界：浏览器 → 8080 spec-server）
// vite dev 代理 /api → http://127.0.0.1:8080（见 vite.config.ts）

import type { LayoutFile } from './types';

const API_BASE = '/api';

export async function fetchLayout(): Promise<LayoutFile> {
  const resp = await fetch(`${API_BASE}/layout`);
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
  const resp = await fetch(`${API_BASE}/layout/regen`, {
    method: 'POST',
  });
  if (!resp.ok) throw new Error(`HTTP ${resp.status}`);
  const json = await resp.json();
  if (!json.success) throw new Error(json.error || 'Unknown error');
  return json.data;
}

// ─── M2 规则校验（/api/check、/api/baseline、/api/rebase）───

export interface CheckViolation {
  rule_id: string;
  from: string;
  to: string;
  level: 'New' | 'Known';
  message: string;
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
  baseline_commit?: string;
  has_baseline: boolean;
}

/** 规约级校验：读 architecture.yaml → 规则引擎 → 基线 diff（New/Known） */
export async function fetchCheck(): Promise<CheckResult> {
  const resp = await fetch(`${API_BASE}/check`, { method: 'POST' });
  if (!resp.ok) throw new Error(`HTTP ${resp.status}`);
  const json = await resp.json();
  if (!json.success) throw new Error(json.error || 'Unknown error');
  return json.data;
}

/** 建基线：当前全部违规 → 已知（存量技术债） */
export async function createBaseline(): Promise<{ known_count: number; commit: string }> {
  const resp = await fetch(`${API_BASE}/baseline`, { method: 'POST' });
  if (!resp.ok) throw new Error(`HTTP ${resp.status}`);
  const json = await resp.json();
  if (!json.success) throw new Error(json.error || 'Unknown error');
  return json.data;
}

/** 更新基线：覆盖为当前状态（逐步收敛） */
export async function rebaseBaseline(): Promise<{ known_count: number; commit: string }> {
  const resp = await fetch(`${API_BASE}/rebase`, { method: 'POST' });
  if (!resp.ok) throw new Error(`HTTP ${resp.status}`);
  const json = await resp.json();
  if (!json.success) throw new Error(json.error || 'Unknown error');
  return json.data;
}
