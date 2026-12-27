// Mermaid to text: takes a JSON list of diagrams from stdin, gives a list of { text } or { error }
import { pathToFileURL } from 'node:url'
const { renderMermaidASCII } = await import(pathToFileURL(process.argv[2] + 'beautiful-mermaid/dist/index.js').href)

// Circles come out as boxes with a circle in each corner: round boxes instead, and a dot in the start of a state
function round(text) {
  const g = text.split('\n').map((l) => [...l])
  g.forEach((row, r) => row.forEach((c, x) => {
    if (c !== '●' && c !== '◯') return
    const right = row.indexOf(c, x + 1)
    if (right < 0 || row.slice(x + 1, right).some((d) => d === ' ')) return
    const under = g.findIndex((l, i) => i > r && l[x] === c && l[right] === c)
    if (under < 0) return
    row[x] = '╭'
    row[right] = '╮'
    g[under][x] = '╰'
    g[under][right] = '╯'
    if (c === '●') g[(r + under) >> 1][(x + right) >> 1] = '●'
  }))
  return g.map((l) => l.join('')).join('\n')
}

let input = ''
for await (const part of process.stdin) input += part
const out = JSON.parse(input).map((source) => {
  try {
    return { text: round(renderMermaidASCII(source, { colorMode: 'none', paddingX: 3, paddingY: 2 })) }
  } catch (e) {
    return { error: String(e?.message ?? e).split('\n')[0] }
  }
})
process.stdout.write(JSON.stringify(out))
