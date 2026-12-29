// 手書きの式を変換する Microsoft DXC を target/dxc に用意する。Windows と Linux。
import { createHash } from 'node:crypto'
import { chmodSync, mkdirSync, writeFileSync } from 'node:fs'
import { execFileSync } from 'node:child_process'

const releases = 'https://github.com/microsoft/DirectXShaderCompiler/releases/download/'
const windows = process.platform === 'win32'
const sha = 'c3a3a2ae487b80907671eb2b141749a875fe316f50de228d1bf20eb96374f113'
const linuxSha = 'a1d3e3b5e1c5685b3eb27d5e8890e41d87df45def05112a2d6f1a63a931f7d60'
if (!windows && !(process.platform === 'linux' && process.arch === 'x64')) throw Error('この環境の DXC は配布されていません。')
const url = releases + (windows ? 'v1.10.2611/dxc_2026_11_26.zip' : 'v1.9.2602/linux_dxc_2026_02_20.x86_64.tar.gz')
const response = await fetch(url)
if (!response.ok) throw Error(response.statusText)
const file = Buffer.from(await response.arrayBuffer())
if (createHash('sha256').update(file).digest('hex') !== (windows ? sha : linuxSha)) throw Error('DXC SHA-256 不一致')
mkdirSync('target/dxc', { recursive: true })
const archive = windows ? 'target/dxc.zip' : 'target/dxc.tar.gz'
writeFileSync(archive, file)
execFileSync(windows ? process.env.SystemRoot + '/System32/tar.exe' : 'tar', ['-xf', archive, '-C', 'target/dxc'])
if (!windows) chmodSync('target/dxc/bin/dxc', 0o755)
