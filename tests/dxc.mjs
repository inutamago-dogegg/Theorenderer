import { createHash } from 'node:crypto'
import { mkdirSync, writeFileSync } from 'node:fs'
import { execFileSync } from 'node:child_process'

const url = 'https://github.com/microsoft/DirectXShaderCompiler/releases/download/v1.10.2611/dxc_2026_11_26.zip'
const sha = 'c3a3a2ae487b80907671eb2b141749a875fe316f50de228d1bf20eb96374f113'
const response = await fetch(url)
if (!response.ok) throw Error(response.statusText)
const zip = Buffer.from(await response.arrayBuffer())
if (createHash('sha256').update(zip).digest('hex') !== sha) throw Error('DXC SHA-256 不一致')
mkdirSync('target/dxc', { recursive: true })
writeFileSync('target/dxc.zip', zip)
execFileSync(process.env.SystemRoot + "/System32/tar.exe", ['-xf', 'target/dxc.zip', '-C', 'target/dxc'])
