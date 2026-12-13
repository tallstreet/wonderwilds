import { defineConfig } from 'vite';
import { fileURLToPath } from 'node:url';

export default defineConfig(() => {
  const apiPort = Number(process.env.WONDERWILDS_API_PORT ?? 3001);
  return {
    build: {
      rollupOptions: {
        input: {
          adventure: fileURLToPath(new URL('./index.html', import.meta.url)),
          characters: fileURLToPath(new URL('./characters.html', import.meta.url)),
          activityReview: fileURLToPath(new URL('./activity-review.html', import.meta.url)),
          story: fileURLToPath(new URL('./story.html', import.meta.url)),
        },
      },
    },
    server: {
      fs: { deny: ['.env', '.env.*', '*.{crt,pem}', '**/.git/**'] },
      proxy: {
        '/api': {
          target: `http://127.0.0.1:${apiPort}`,
          changeOrigin: false,
          ws: true,
        },
      },
    },
  };
});
