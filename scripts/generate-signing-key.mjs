#!/usr/bin/env node
// Generate an ed25519 keypair for official plugin packages.
//
// The private key never belongs in this repository. The default output sits
// under the user profile, outside the workspace; SIGNING_KEY can point at any
// other path. The public key hex is pasted into plugin_signature.rs (debug key)
// or supplied to release builds through PET_SIGNING_PUBLIC_KEY.

import { createPrivateKey, createPublicKey, generateKeyPairSync } from 'node:crypto'
import { existsSync, mkdirSync, writeFileSync } from 'node:fs'
import { homedir } from 'node:os'
import { dirname, resolve } from 'node:path'

const PKCS8_PREFIX = Buffer.from('302e020100300506032b657004220420', 'hex')
const SPKI_PREFIX = Buffer.from('302a300506032b6570032100', 'hex')

const target = resolve(
  process.argv[2] ?? process.env.SIGNING_KEY ?? `${homedir()}/.desktop-companion/signing-key.json`,
)
if (existsSync(target)) {
  console.error(`refusing to overwrite existing key: ${target}`)
  process.exit(1)
}

const { privateKey, publicKey } = generateKeyPairSync('ed25519')
const privateRaw = privateKey.export({ format: 'der', type: 'pkcs8' }).subarray(-32)
const publicRaw = publicKey.export({ format: 'der', type: 'spki' }).subarray(-32)

// Round-trip through the raw form so a broken prefix fails here, not at signing.
createPrivateKey({ key: Buffer.concat([PKCS8_PREFIX, privateRaw]), format: 'der', type: 'pkcs8' })
createPublicKey({ key: Buffer.concat([SPKI_PREFIX, publicRaw]), format: 'der', type: 'spki' })

mkdirSync(dirname(target), { recursive: true })
writeFileSync(
  target,
  `${JSON.stringify(
    {
      version: 1,
      createdAt: new Date().toISOString(),
      publicKey: publicRaw.toString('hex'),
      privateKey: privateRaw.toString('hex'),
    },
    null,
    2,
  )}\n`,
  { mode: 0o600 },
)
console.log(target)
console.log(`public key (paste into src-tauri/src/plugin_signature.rs): ${publicRaw.toString('hex')}`)
