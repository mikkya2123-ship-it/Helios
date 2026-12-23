import { createServer } from 'node:http';
import { readFile, realpath, stat } from 'node:fs/promises';
import { extname, join, normalize, resolve, sep } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = resolve(fileURLToPath(new URL('..', import.meta.url)));
const allowedRoots = [join(root, 'src'), join(root, 'preview')];
const port = Number(process.env.PORT || 4173);
const mime = {
  '.html': 'text/html; charset=utf-8',
  '.css': 'text/css; charset=utf-8',
  '.js': 'text/javascript; charset=utf-8',
  '.mjs': 'text/javascript; charset=utf-8',
  '.json': 'application/json; charset=utf-8',
  '.woff2': 'font/woff2',
  '.ttf': 'font/ttf',
  '.png': 'image/png',
  '.jpg': 'image/jpeg',
  '.jpeg': 'image/jpeg',
  '.webp': 'image/webp',
  '.svg': 'image/svg+xml',
  '.ico': 'image/x-icon',
};

createServer(async (req, res) => {
  try {
    if (req.method !== 'GET' && req.method !== 'HEAD') {
      res.writeHead(405, { 'Allow': 'GET, HEAD' });
      res.end('Method Not Allowed');
      return;
    }
    const url = new URL(req.url, `http://127.0.0.1:${port}`);
    const rel = decodeURIComponent(url.pathname);
    if (rel === '/') {
      res.writeHead(302, { Location: '/preview/index.html' });
      res.end();
      return;
    }
    if (rel.includes('\0') || rel.split('/').some((seg) => seg.startsWith('.'))) {
      res.writeHead(403);
      res.end('Forbidden');
      return;
    }
    const candidate = normalize(join(root, rel));
    if (!allowedRoots.some((ar) => candidate.startsWith(ar + sep))) {
      res.writeHead(403);
      res.end('Forbidden');
      return;
    }
    const realRoot = await realpath(root);
    const realAllowed = await Promise.all(
      allowedRoots.map((ar) => realpath(ar).catch(() => ar))
    );
    const realPath = await realpath(candidate);
    if (
      !realPath.startsWith(realRoot + sep) ||
      !realAllowed.some((ar) => realPath.startsWith(ar + sep))
    ) {
      res.writeHead(403);
      res.end('Forbidden');
      return;
    }
    const info = await stat(realPath);
    if (info.isDirectory()) {
      res.writeHead(404);
      res.end('Not found');
      return;
    }
    const ext = extname(realPath).toLowerCase();
    const headers = {
      'Content-Type': mime[ext] || 'application/octet-stream',
      'Cache-Control': 'no-store',
      'X-Content-Type-Options': 'nosniff',
    };
    if (ext === '.svg') {
      headers['Content-Security-Policy'] = "default-src 'none'; style-src 'unsafe-inline'";
    }
    if (req.method === 'HEAD') {
      headers['Content-Length'] = String(info.size);
      res.writeHead(200, headers);
      res.end();
      return;
    }
    const data = await readFile(realPath);
    res.writeHead(200, headers);
    res.end(data);
  } catch {
    res.writeHead(404, { 'Content-Type': 'text/plain; charset=utf-8' });
    res.end('Not found');
  }
}).listen(port, '127.0.0.1', () => {
  console.log(`Helios preview: http://127.0.0.1:${port}/preview/index.html`);
});
