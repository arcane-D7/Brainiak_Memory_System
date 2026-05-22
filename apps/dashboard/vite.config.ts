import { defineConfig } from 'vite'

export default defineConfig({
  server: {
    port: 4173,
    proxy: {
      '/api': {
        target: 'http://127.0.0.1:7748',
        changeOrigin: true,
      },
    },
  },
  build: {
    chunkSizeWarningLimit: 900,
    rollupOptions: {
      output: {
        manualChunks: {
          'vendor-three': ['three'],
          'vendor-graph': ['3d-force-graph'],
          'vendor-react': ['react', 'react-dom'],
        },
      },
    },
  },
})
