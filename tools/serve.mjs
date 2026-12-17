// Serves dist/ for testing: node tools/serve.mjs [port]
// The page reads itself with fetch(), so it must be served over HTTP(S), not
// opened as a file. WebGL2 works on any address; later features such as
// AudioWorklet need a secure context: https or localhost.
import {createServer} from 'node:http';
import {readFile} from 'node:fs/promises';
import {networkInterfaces} from 'node:os';

const port = Number(process.argv[2] || process.env.PORT || 8000);
const dist = new URL('../dist/', import.meta.url);
const types = {html: 'text/html', json: 'application/json', wasm: 'application/wasm'};

export const server = createServer(async (req, res) => {
  const name = new URL(req.url, 'http://x').pathname.slice(1) || 'index.html';
  try {
    if (name.includes('..')) throw 0;
    const body = await readFile(new URL(name, dist));
    res.writeHead(200, {'content-type': types[name.split('.').pop()] || 'application/octet-stream',
      'cache-control': 'no-store'});
    res.end(body);
  } catch {
    res.writeHead(404).end('not found');
  }
});

if (import.meta.url == `file://${process.argv[1]}`) {
  server.listen(port, () => {
    console.log(`http://localhost:${port}/`);
    for (const a of Object.values(networkInterfaces()).flat())
      if (a.family == 'IPv4' && !a.internal) console.log(`http://${a.address}:${port}/  (same Wi-Fi)`);
    console.log(`Android over USB: adb reverse tcp:${port} tcp:${port}, then open http://localhost:${port}/ on the phone`);
  });
}
