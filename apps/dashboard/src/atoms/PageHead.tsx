import React, { memo } from 'react'

interface PageHeadProps {
  prefix: string
  title: string
}

export const PageHead = memo(function PageHead({ prefix, title }: PageHeadProps) {
  return (
    <div style={{ display: 'flex', alignItems: 'baseline', gap: 10, marginBottom: 22 }}>
      <span style={{
        fontFamily: "'JetBrains Mono', monospace",
        fontSize: '0.67rem',
        color: 'var(--accent)',
        letterSpacing: '0.1em',
        textTransform: 'uppercase',
      }}>
        {prefix}
      </span>
      <h1 style={{
        fontSize: '1.2rem',
        fontWeight: 700,
        letterSpacing: '-0.02em',
        color: 'var(--t1)',
      }}>
        {title}
      </h1>
    </div>
  )
})
