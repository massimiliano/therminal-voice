import { resolve } from "node:path";
import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";

export default defineConfig({
  plugins: [react()],
  server: {
    host: "0.0.0.0",
    port: 1420,
    strictPort: true,
  },
  clearScreen: false,
  build: {
    rollupOptions: {
      // Due documenti separati. La pill non deve caricare il bundle React delle
      // impostazioni: e una finestra sempre viva, e tutto quello che le mettiamo
      // dentro lo paghiamo in memoria e in CPU per tutto il tempo in cui l'app
      // resta aperta, cioe sempre.
      input: {
        main: resolve(__dirname, "index.html"),
        pill: resolve(__dirname, "pill.html"),
      },
    },
  },
});
