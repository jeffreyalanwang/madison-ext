import react from "@vitejs/plugin-react"
import { defineConfig } from "vitest/config"

// https://vite.dev/config/
export default defineConfig({
    plugins: [
        react(),
        {
            name: "react-devtools",
            apply: 'serve',
            transformIndexHtml(html) {
                // Easiest to insert right after <!doctype html>
                const insertLine = `<script src="http://localhost:8097"></script>` + '\n'
                const secondLineStart = html.indexOf('\n') + 1
                return html.slice(0, secondLineStart) + insertLine + html.slice(secondLineStart)
            }
        },
    ],
    server: {
        host: '127.0.0.1',
    },
    test: {
        environment: 'jsdom',
        includeSource: ['src/**/*.{js,ts,jsx,tsx}'],
        setupFiles: ['@vitest/web-worker'],
        // pool: 'threads', execArgv: ['--cpu-prof'],
    },
})
