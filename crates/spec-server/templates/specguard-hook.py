#!/usr/bin/env python3
"""SpecCode 写中拦截 hook（Claude Code PreToolUse）— 检查 Edit/Write 是否引入**新增**违规 import。

B2 diff 增量（2026-08-17）：
  - 只校验本次编辑**新增**的 import（new_imports - old_imports）
  - 存量已知违规（baseline 技术债）不在本次新增里 → 不重复拦截 → 冻结文件可正常编辑
  - 新文件（Write）全量校验

机制：
  1. stdin 读工具 JSON（tool_name / tool_input.file_path / old_string / new_string / content）
  2. 重建旧/新内容 → 提取 import → 计算新增 import
  3. 无新增 → 放行；有新增 → 写临时文件 → guard-validate --imports <新增> → 命中违规 deny

配置（.claude/settings.json）：
  { "hooks": { "PreToolUse": [ { "matcher": "Edit|Write",
      "hooks": [{ "type": "command", "command": "python .claude/hooks/specguard-hook.py" }] } ] } }

由 speccode init 生成（{{GUARD_VALIDATE}} 在生成时写入）。
"""
import json
import os
import re
import subprocess
import sys
import tempfile

# guard-validate 路径：生成时写入；可被环境变量覆盖
_GUARD_DEFAULT = "{{GUARD_VALIDATE}}"
GUARD_VALIDATE = os.path.abspath(os.environ.get("SPECCODE_GUARD_VALIDATE", _GUARD_DEFAULT))

IMPORT_RE = re.compile(r"(?m)^import\s+(?:static\s+)?([\w.]+)")


def extract_imports(content: str):
    return set(m.group(1) for m in IMPORT_RE.finditer(content))


def reconstruct(data):
    """返回 (file_path, 旧内容, 新内容)；非写操作返回 (None, None, None)"""
    tool = data.get("tool_name", "")
    ti = data.get("tool_input", {})
    path = ti.get("file_path", "")
    if tool == "Write":
        new = ti.get("content", ti.get("new_string", ""))
        return path, "", new
    if tool == "Edit":
        old = ti.get("old_string", "")
        new = ti.get("new_string", "")
        try:
            with open(path, "r", encoding="utf-8", errors="ignore") as f:
                cur = f.read()
        except Exception:
            cur = ""
        new_content = cur.replace(old, new, 1) if old else cur
        return path, cur, new_content
    return None, None, None


def violation_count(out: str) -> int:
    m = re.search(r"violations:\s*(\d+)", out)
    return int(m.group(1)) if m else 0


def main():
    raw = sys.stdin.read()
    try:
        data = json.loads(raw)
    except Exception:
        sys.exit(0)

    if data.get("tool_name", "") not in ("Edit", "Write"):
        sys.exit(0)

    # guard-validate 未就绪（未配置路径/文件不存在）→ no-op 放行（greenfield 期）
    if not GUARD_VALIDATE or not os.path.exists(GUARD_VALIDATE):
        sys.exit(0)

    path, old_content, new_content = reconstruct(data)
    if path is None:
        sys.exit(0)

    # B2 diff 增量：只校验新增 import
    old_imports = extract_imports(old_content)
    new_imports = extract_imports(new_content)
    new_only = new_imports - old_imports
    if not new_only:
        # 本次编辑没新增任何 import → 不可能引入新违规（存量已知违规放行）
        sys.exit(0)

    # 写临时文件（guard-validate 用 package 声明解析模块）
    fd, tmp = tempfile.mkstemp(suffix=".java")
    try:
        with os.fdopen(fd, "w", encoding="utf-8") as f:
            f.write(new_content)
        cmd = [
            GUARD_VALIDATE,
            "--file",
            tmp,
            "--imports",
            ",".join(sorted(new_only)),
            # 检查项目自己的规约 + 豁免（hook cwd = 项目根）
            "--arch",
            os.path.abspath(os.path.join(".speccode", ".architecture", "architecture.yaml")),
        ]
        proc = subprocess.run(cmd, capture_output=True, text=True, timeout=30)
        out = proc.stdout or proc.stderr
    finally:
        try:
            os.unlink(tmp)
        except OSError:
            pass

    n = violation_count(out)
    if n > 0:
        lines = []
        from_id = to_id = from_comp = to_comp = ""
        for line in out.splitlines():
            s = line.strip()
            if s.startswith("rule_id:") or s.startswith("import:") or s.startswith("message:"):
                lines.append(s)
            elif s.startswith("from_component:"):
                from_comp = s[len("from_component:"):].strip()
            elif s.startswith("to_component:"):
                to_comp = s[len("to_component:"):].strip()
            elif s.startswith("from:"):
                from_id = s[len("from:"):].strip()
            elif s.startswith("to:"):
                to_id = s[len("to:"):].strip()
        reason = "新代码违反架构规则（新增依赖）：" + "；".join(lines[:5])
        # M3 豁免裁决引导：组件级豁免优先（精确），模块级兜底（粒度粗，会放行整个模块对）
        if from_id and to_id:
            cmd_from, cmd_to = (from_comp, to_comp) if (from_comp and to_comp) else (from_id, to_id)
            arch_abs = os.path.abspath(
                os.path.join(".speccode", ".architecture", "architecture.yaml")
            )
            speccode = os.path.join(os.path.dirname(GUARD_VALIDATE), "speccode.exe")
            if not os.path.exists(speccode):
                speccode = "speccode"
            reason += (
                "\n若你认为此依赖合理，可请求架构师豁免（AskUserQuestion 将决定权交给开发者，架构师批准后重试）：\n"
                + f"  {speccode} guard exempt --from {cmd_from} --to {cmd_to} "
                + f'--reason "<理由>" --arch {arch_abs}'
            )
        print(
            json.dumps(
                {
                    "hookSpecificOutput": {
                        "hookEventName": "PreToolUse",
                        "permissionDecision": "deny",
                        "permissionDecisionReason": reason,
                    }
                },
                ensure_ascii=False,
            )
        )
        sys.exit(2)
    sys.exit(0)


if __name__ == "__main__":
    main()
