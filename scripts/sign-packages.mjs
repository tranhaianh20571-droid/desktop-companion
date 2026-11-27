#!/usr/bin/env node
// Sign every official plugin zip with the ed25519 key at SIGNING_KEY.
//
//   node scripts/sign-packages.mjs [officialDir]           write <zip>.sig
//   node scripts/sign-packages.mjs --check [officialDir]   verify all pairs
//
// The signature covers the zip's raw bytes and is stored as 128 lowercase hex
// characters, one file per package: coach-0.1.0.zip -> coach-0.1.0.sig.
// --check fails on a missing .sig, a missing zip for an existing .sig, or a
// signature that does not match.

import { createPrivateKey, createPublicKey, sign, verify } from 'node:crypto'
import { existsSync, readFileSync, readdirSync, writeFileSync } from 'node:fs'
import { homedir } from 'node:os'
import { join, resolve } from 'node:path'

const PKCS8_PREFIX = Buffer.from('302e020100300506032b657004220420', 'hex')
const SPKI_PREFIX = Buffer.from('302a300506032b6570032100', 'hex')

const args = process.argv.slice(2)
const check = args.includes('--check')
const positional = args.filter((arg) => !arg.startsWith('--'))
const directory = resolve(positional[0] ?? 'official')
const keyPath = resolve(
  process.env.SIGNING_KEY ?? `${homedir()}/.desktop-companion/signing-key.json`,
)

if (!existsSync(directory)) {
  console.error(`official directory not found: ${directory}`)
  process.exit(1)
}
if (!existsSync(keyPath)) {
  console.error(`signing key not found: ${keyPath} (set SIGNING_KEY)`)
  process.exit(1)
}

const keyFile = JSON.parse(readFileSync(keyPath, 'utf8'))
const privateKey = createPrivateKey({
  key: Buffer.concat([PKCS8_PREFIX, Buffer.from(keyFile.privateKey, 'hex')]),
  format: 'der',
  type: 'pkcs8',
})
const publicKey = createPublicKey({
  key: Buffer.concat([SPKI_PREFIX, Buffer.from(keyFile.publicKey, 'hex')]),
  format: 'der',
  type: 'spki',
})

const files = readdirSync(directory)
const zips = files.filter((name) => name.toLowerCase().endsWith('.zip')).sort()
const sigs = files.filter((name) => name.toLowerCase().endsWith('.sig')).sort()

if (check) {
  const failures = []
  for (const zip of zips) {
    const sigName = `${zip.slice(0, -4)}.sig`
    const sigPath = join(directory, sigName)
    if (!existsSync(sigPath)) {
      failures.push(`${zip}: missing ${sigName}`)
      continue
    }
    const bytes = readFileSync(join(directory, zip))
    const signature = Buffer.from(readFileSync(sigPath, 'utf8').trim(), 'hex')
    if (signature.length !== 64) {
      failures.push(`${sigName}: expected 64 bytes, got ${signature.length}`)
      continue
    }
    if (!verify(null, bytes, publicKey, signature)) {
      failures.push(`${zip}: signature does not match`)
    }
  }
  for (const sig of sigs) {
    const zipName = `${sig.slice(0, -4)}.zip`
    if (!existsSync(join(directory, zipName))) {
      failures.push(`${sig}: missing ${zipName}`)
    }
  }
  if (failures.length > 0) {
    for (const failure of failures) console.error(failure)
    console.error(`${failures.length} problem(s) in ${directory}`)
    process.exit(1)
  }
  console.log(`${zips.length} package(s) verified in ${directory}`)
  process.exit(0)
}

if (zips.length === 0) {
  console.error(`no .zip packages in ${directory}`)
  process.exit(1)
}
for (const zip of zips) {
  const bytes = readFileSync(join(directory, zip))
  const signature = sign(null, bytes, privateKey).toString('hex')
  writeFileSync(join(directory, `${zip.slice(0, -4)}.sig`), `${signature}\n`)
  console.log(`signed ${zip}`)
}
