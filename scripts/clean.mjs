#!/usr/bin/env node
/**
 * Limpeza de artefactos de build deste repositorio.
 *
 * Configurado para o que existe aqui: artifacts
 * Nao toca em node_modules, .git, dist servido em runtime nem em auditorias.
 *
 * Uso:
 *   node scripts/clean.mjs --dry-run     # mostra o que apagaria
 *   node scripts/clean.mjs               # apaga o que esta na lista
 *   node scripts/clean.mjs --deep --yes  # apaga tambem node_modules
 */
import { readdirSync, rmSync, statSync, existsSync } from 'node:fs'
import { join, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'
import { spawnSync } from 'node:child_process'

const ROOT = resolve(fileURLToPath(new URL('.', import.meta.url)), '..')
const DRY = process.argv.includes('--dry-run')
const DEEP = process.argv.includes('--deep')
const YES = process.argv.includes('--yes')

// Directorios de build presentes neste repositorio (medidos em 2026-11-23).
const TARGETS = [
 {
  'name': 'artifacts',
  'recursive': false
 },
 {
  'name': 'dist',
  'recursive': true,
  'depth': 3
 },
 {
  'name': 'build',
  'recursive': true,
  'depth': 3
 },
 {
  'name': '.next',
  'recursive': true,
  'depth': 3
 },
 {
  'name': '.turbo',
  'recursive': true,
  'depth': 3
 },
 {
  'name': '.expo',
  'recursive': true,
  'depth': 3
 },
 {
  'name': 'coverage',
  'recursive': true,
  'depth': 3
 },
 {
  'name': 'artifacts',
  'recursive': true,
  'depth': 3
 },
 {
  'name': '.cache',
  'recursive': true,
  'depth': 3
 }
]

// Nunca descer para dentro destes.
const SKIP = new Set(['node_modules', '.git', '.next', 'dist', 'build', 'target', '.turbo', '.expo', 'coverage', '.cache', 'artifacts'])

const sizeOf = (p) => {
  let total = 0
  try {
    for (const e of readdirSync(p, { withFileTypes: true })) {
      const f = join(p, e.name)
      total += e.isDirectory() ? sizeOf(f) : statSync(f).size
    }
  } catch { /* ficheiros bloqueados contam 0 */ }
  return total
}

const mb = (b) => (b / 1024 / 1024).toFixed(1)

function remove(p, label) {
  if (!existsSync(p)) return 0
  const b = sizeOf(p)
  if (DRY) { console.log(`  [dry] ${label}: ${mb(b)} MB`) ; return b }
  try {
    rmSync(p, { recursive: true, force: true })
    console.log(`  removido ${label}: ${mb(b)} MB`)
    return b
  } catch (e) {
    console.log(`  FALHOU ${label} (em uso?): ${e.code}`)
    return 0
  }
}

function findDirs(base, name, depth = 4) {
  const out = []
  const walk = (dir, d) => {
    if (d > depth) return
    let entries = []
    try { entries = readdirSync(dir, { withFileTypes: true }) } catch { return }
    for (const e of entries) {
      if (!e.isDirectory()) continue
      if (e.name === name) { out.push(join(dir, e.name)); continue }
      if (SKIP.has(e.name) || e.name.startsWith('.')) continue
      walk(join(dir, e.name), d + 1)
    }
  }
  walk(base, 0)
  return out
}

console.log(DRY ? 'Limpeza (simulacao)' : 'Limpeza')
let total = 0
for (const t of TARGETS) {
  if (t.recursive) {
    for (const p of findDirs(ROOT, t.name, t.depth || 4)) total += remove(p, `${t.name} em ${p.slice(ROOT.length + 1)}`)
  } else {
    total += remove(join(ROOT, t.name), t.name)
  }
}

if (DEEP) {
  if (!YES) {
    console.log('\n--deep pedido sem --yes: node_modules NAO foi tocado.')
  } else {
    for (const p of findDirs(ROOT, 'node_modules', 3)) total += remove(p, `node_modules em ${p.slice(ROOT.length + 1)}`)
  }
}


// Workspace Rust: deixa o cargo limpar o que ele proprio geriu.
if (existsSync(join(ROOT, 'Cargo.toml'))) {
  const r = spawnSync('cargo', ['clean'], { cwd: ROOT, stdio: DRY ? 'ignore' : 'inherit', shell: true })
  console.log(r.status === 0 ? '  cargo clean OK' : '  cargo clean indisponivel ou falhou')
}

console.log(`\nTotal ${DRY ? 'a libertar' : 'libertado'}: ${mb(total)} MB`)
