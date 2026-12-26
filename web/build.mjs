import { build } from 'esbuild';
import { cpSync, mkdirSync } from 'node:fs';
mkdirSync('dist', { recursive: true });
cpSync('src/index.html', 'dist/index.html');
await build({ entryPoints: { app: 'src/main.tsx' }, outdir: 'dist', bundle: true, minify: true, format: 'esm', target: 'safari17', jsx: 'automatic', jsxImportSource: 'preact', logLevel: 'warning' });
await build({ entryPoints: { app: 'src/app.css' }, outdir: 'dist', minify: true, target: 'safari17.5', logLevel: 'warning' });
