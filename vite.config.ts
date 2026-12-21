import { defineConfig } from "vite";
import { resolve } from "node:path";

// Two pages: the control panel (index.html) and the lock overlay (lock.html).
export default defineConfig({
  clearScreen: false,
  server: {
    port: 1420,
    strictPort: true,
  },
  build: {
    target: "safari15",
    rollupOptions: {
      input: {
        main: resolve(__dirname, "index.html"),
        lock: resolve(__dirname, "lock.html"),
      },
    },
  },
});
