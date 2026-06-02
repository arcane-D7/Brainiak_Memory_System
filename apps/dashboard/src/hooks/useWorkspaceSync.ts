import { useEffect, useCallback } from 'react'
import { useDashboardStore } from '../stores/useDashboardStore'
import { api } from '../api'
import type { Workspace, Project } from '../types'

export function useWorkspaceSync() {
  const {
    workspaces,
    setWorkspaces,
    currentWorkspace,
    setCurrentWorkspace,
    projects,
    setProjects,
  } = useDashboardStore()

  const refreshWorkspaces = useCallback(() => {
    api.workspaces
      .list()
      .then((ws: Workspace[]) => {
        setWorkspaces(ws)
        if (!currentWorkspace || !ws.some((w) => w.id === currentWorkspace)) {
          if (ws.length > 0) setCurrentWorkspace(ws[0].id)
        }
      })
      .catch(() => {})
  }, [currentWorkspace, setWorkspaces, setCurrentWorkspace])

  useEffect(() => {
    refreshWorkspaces()
  }, [refreshWorkspaces])

  useEffect(() => {
    if (!currentWorkspace) {
      setProjects([])
      return
    }
    api.projects
      .list(currentWorkspace)
      .then((r: { projects?: Project[] }) => setProjects(r.projects ?? []))
      .catch(() => setProjects([]))
  }, [currentWorkspace, setProjects])

  return { workspaces, currentWorkspace, projects, refreshWorkspaces }
}
