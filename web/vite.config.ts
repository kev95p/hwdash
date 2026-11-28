import { defineConfig } from 'vite';
import preact from '@preact/preset-vite';

// En desarrollo, `npm run dev` reenvía /api al hwdash-server local.
export default defineConfig({
  plugins: [preact()],
  build: { target: 'es2020', outDir: 'dist', emptyOutDir: true },
  server: {
    proxy: { '/api': { target: 'http://127.0.0.1:8080', changeOrigin: false } },
  },
});
