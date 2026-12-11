/** @type {import('tailwindcss').Config} */
// Di Tailwind resta solo la base, che azzera gli stili del browser. I colori,
// i caratteri e i componenti stanno in src/index.css come proprieta CSS.
export default {
  content: ["./index.html", "./src/**/*.{js,jsx}"],
  theme: { extend: {} },
  plugins: [],
};
