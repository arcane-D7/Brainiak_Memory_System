import { StrictMode } from 'react'
import { createRoot } from 'react-dom/client'

const pages = [
  'Overview',
  'Workspaces',
  'Project Map',
  'Memory Graph',
  'Context Packs',
  'MCP Clients',
  'Subagents',
  'Tools',
  'Security',
  'Backup',
  'Audit Logs',
  'Settings'
]

function App() {
  return (
    <main style={{ fontFamily: 'system-ui', margin: '2rem' }}>
      <h1>Brainiak Dashboard</h1>
      <p>Runtime: external_ide_subagent | Storage: local_only</p>
      <ul>
        {pages.map((page) => (
          <li key={page}>{page}</li>
        ))}
      </ul>
    </main>
  )
}

createRoot(document.getElementById('root')!).render(
  <StrictMode>
    <App />
  </StrictMode>
)
