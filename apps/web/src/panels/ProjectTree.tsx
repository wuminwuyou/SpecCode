// 项目/规约导航（M3 左栏）— 项目切换（借鉴 IDE Open Recent）
// 切换 → setCurrentArchPath + dispatch 'project-changed'（各视图 reload）

import { useEffect, useState } from 'react'
import { fetchProjects, setCurrentArchPath, currentArchPath, ProjectInfo } from '../api'

export function ProjectTree() {
  const [projects, setProjects] = useState<ProjectInfo[]>([])
  const [active, setActive] = useState<string | undefined>(currentArchPath)

  useEffect(() => {
    fetchProjects()
      .then(setProjects)
      .catch(() => {})
    setActive(currentArchPath)
  }, [])

  const switchProject = (p: ProjectInfo) => {
    setCurrentArchPath(p.arch_path)
    setActive(p.arch_path)
    window.dispatchEvent(new CustomEvent('project-changed', { detail: { archPath: p.arch_path } }))
  }

  return (
    <div style={{ padding: 8, overflow: 'auto' }}>
      <h4 style={{ margin: '0 0 8px' }}>项目</h4>
      {projects.map((p) => (
        <div
          key={p.arch_path}
          onClick={() => switchProject(p)}
          style={{
            padding: '6px 8px',
            cursor: 'pointer',
            borderRadius: 4,
            marginBottom: 2,
            background: active === p.arch_path ? '#2d5c8a' : 'transparent',
          }}
        >
          {p.name}
        </div>
      ))}
    </div>
  )
}
