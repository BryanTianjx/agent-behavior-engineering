import { defineConfig } from 'vite';
import react from '@vitejs/plugin-react';

// 工作台是纯静态只读站点：`base: './'` 让 `dist/` 可以挂在任意前缀下分发
// （release 附件解压后直接打开即可），不依赖运行时 CDN（ADR-012 决策 5）。
export default defineConfig({
  plugins: [react()],
  base: './',
  server: {
    port: 5173,
    strictPort: true,
  },
  preview: {
    port: 4173,
    strictPort: true,
  },
  build: {
    outDir: 'dist',
    sourcemap: false,
  },
  test: {
    // bundle 校验是纯函数测试，不需要 DOM
    environment: 'node',
    include: ['src/**/*.test.ts'],
  },
});
