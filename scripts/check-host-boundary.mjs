// Host boundary gate for the coach split.
//
// Fails when the host source still names the review feature, its model
// settings, or its template commands. Run it with `--report` to list hits
// without failing while earlier phases are still in flight.
import { readdirSync, readFileSync, statSync } from 'node:fs'
import { dirname, join, relative } from 'node:path'
import { fileURLToPath } from 'node:url'

// The workspace path contains non-ASCII characters, so `URL.pathname` would
// stay percent-encoded; resolve through fileURLToPath instead.
const root = join(dirname(fileURLToPath(import.meta.url)), '..')
const reportOnly = process.argv.includes('--report')

const targets = [
  'src',
  'src-tauri/src',
  'src-tauri/build.rs',
  'src-tauri/capabilities',
  'src-tauri/tauri.conf.json',
]

// Build the terms from pieces so this file never matches itself.
const terms = [
  'coa' + 'ch',
  '复盘',
  'model' + '_settings',
  'model' + '_connection',
  'test_model' + '_connection',
  'template' + 's',
  'list_' + 'templates',
  'open_' + 'coach',
  '模型' + '设置',
]

const skipDirs = new Set(['node_modules', 'target', 'dist', '.git'])

function walk(path, files) {
  const info = statSync(path)
  if (info.isDirectory()) {
    for (const entry of readdirSync(path)) {
      if (skipDirs.has(entry)) continue
      walk(join(path, entry), files)
    }
    return
  }
  if (/\.(rs|ts|tsx|js|jsx|json|toml|html|css|md)$/.test(path)) files.push(path)
}

const files = []
for (const target of targets) {
  try {
    walk(join(root, target), files)
  } catch {
    // A missing target is fine early on; it becomes an error once the phase
    // that creates it has landed.
  }
}

const hits = []
for (const file of files) {
  let text
  try {
    text = readFileSync(file, 'utf8')
  } catch {
    continue
  }
  const lines = text.split(/\r?\n/)
  for (const [index, line] of lines.entries()) {
    const lower = line.toLowerCase()
    for (const term of terms) {
      if (lower.includes(term.toLowerCase())) {
        hits.push(`${relative(root, file)}:${index + 1}: ${term}`)
        break
      }
    }
  }
}

if (hits.length === 0) {
  console.log('host boundary clean')
  process.exit(0)
}

console.log(`host boundary hits: ${hits.length}`)
for (const hit of hits.slice(0, 200)) console.log(`  ${hit}`)
if (!reportOnly) process.exit(1)
