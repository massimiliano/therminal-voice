/** @type {import('tailwindcss').Config} */
export default {
  content: ["./index.html", "./src/**/*.{js,jsx}"],
  theme: {
    extend: {
      colors: {
        "vp-bg": "#071113",
        "vp-surface": "#0e1a1d",
        "vp-border": "#1f3a3f",
        "vp-accent": "#62d8c8",
        "vp-accent-bright": "#8ef0dc",
        "vp-gold": "#d89a56",
        "vp-gold-soft": "#efbf78",
        "vp-text": "#ebf2ee",
        "vp-muted": "#7f9691",
        "vp-recording": "#d9894b",
        "vp-success": "#66ddb8",
        "vp-warning": "#efbf78",
      },
      fontFamily: {
        sans: ["DM Sans", "sans-serif"],
        mono: ["JetBrains Mono", "monospace"],
      },
      keyframes: {
        breathe: {
          "0%, 100%": { transform: "scale(1)" },
          "50%": { transform: "scale(1.05)" },
        },
        glow: {
          "0%, 100%": {
            boxShadow: "0 0 0 0 rgba(255, 71, 87, 0.45), 0 0 28px rgba(255, 71, 87, 0.2)",
          },
          "50%": {
            boxShadow: "0 0 0 12px rgba(255, 71, 87, 0), 0 0 36px rgba(255, 71, 87, 0.38)",
          },
        },
        spinSlow: {
          from: { transform: "rotate(0deg)" },
          to: { transform: "rotate(360deg)" },
        },
        wave: {
          "0%, 100%": { transform: "scaleY(0.5)", opacity: "0.45" },
          "50%": { transform: "scaleY(1)", opacity: "1" },
        },
        fadeInScale: {
          from: { opacity: "0", transform: "scale(0.96)" },
          to: { opacity: "1", transform: "scale(1)" },
        },
        scanLine: {
          "0%, 100%": { transform: "translateX(-8px)", opacity: "0.28" },
          "50%": { transform: "translateX(8px)", opacity: "0.82" },
        },
      },
      animation: {
        breathe: "breathe 3s ease-in-out infinite",
        glow: "glow 1s ease-in-out infinite",
        "spin-slow": "spinSlow 0.9s linear infinite",
        wave: "wave 1s ease-in-out infinite",
        "fade-in-scale": "fadeInScale 0.18s ease-out forwards",
        "scan-line": "scanLine 1.35s ease-in-out infinite",
      },
      boxShadow: {
        panel: "0 24px 80px rgba(0, 0, 0, 0.55)",
      },
      backdropBlur: {
        xs: "2px",
      },
    },
  },
  plugins: [],
};
