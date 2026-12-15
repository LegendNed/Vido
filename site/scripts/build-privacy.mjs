// Writes public/privacy.html from the repository's PRIVACY.md, the policy's only source.
// The deploy, dev and check scripts run this first, so the site can't serve an old copy.
//
// usage: node scripts/build-privacy.mjs
import { readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

import { marked } from "marked";

const site = join(dirname(fileURLToPath(import.meta.url)), "..");
const source = readFileSync(join(site, "..", "PRIVACY.md"), "utf8");
const body = marked.parse(source, { gfm: true });

const page = `<!doctype html>
<!-- Generated from PRIVACY.md by site/scripts/build-privacy.mjs: edit that file, not this one. -->
<html lang="en">
<head>
<meta charset="utf-8" />
<meta name="viewport" content="width=device-width, initial-scale=1" />
<title>Privacy policy · Vido</title>
<meta name="description" content="What Vido records, where it keeps it, how long, how to delete it, and the one thing it sends over the internet." />
<link rel="canonical" href="https://vido.rip/privacy" />
<link rel="icon" type="image/png" href="/favicon.png" />
<meta name="theme-color" content="#09090b" />
<style>
  @font-face { font-family: "Geist"; src: url("/fonts/geist.woff2") format("woff2"); font-weight: 100 900; font-display: swap; }
  @font-face { font-family: "Geist Mono"; src: url("/fonts/geist-mono.woff2") format("woff2"); font-weight: 100 900; font-display: swap; }
  * { box-sizing: border-box; margin: 0; padding: 0; }
  body { background: #09090b; color: #f4f4f5; font-family: "Geist", "Segoe UI", sans-serif; -webkit-font-smoothing: antialiased; line-height: 1.65; }
  main { width: min(760px, 100% - 32px); margin: 0 auto; padding: 32px 0 80px; }
  a { color: #f4f4f5; text-decoration: underline; text-decoration-color: rgba(255,255,255,.3); text-underline-offset: 3px; }
  a:hover { text-decoration-color: #f4f4f5; }
  .brand { display: inline-flex; align-items: center; gap: 10px; font-weight: 700; font-size: 20px; text-decoration: none; letter-spacing: -0.02em; }
  .brand img { width: 30px; height: 30px; }
  h1 { font-size: clamp(34px, 6vw, 48px); letter-spacing: -0.035em; line-height: 1.1; margin: 48px 0 12px; }
  h1 + p, h1 + p em { color: #71717a; font-size: 15px; font-style: normal; }
  blockquote { margin: 32px 0 8px; padding: 20px 22px; border: 1px solid rgba(255,255,255,.14); border-radius: 12px; background: #131418; }
  h2 { font-size: 22px; letter-spacing: -0.02em; margin: 44px 0 12px; }
  p, li { color: #d4d4d8; font-size: 16px; }
  p + p, p + ul, ul + p, .table + p { margin-top: 12px; }
  ul { padding-left: 22px; }
  li + li { margin-top: 6px; }
  strong { color: #f4f4f5; }
  code { font-family: "Geist Mono", monospace; font-size: 14px; background: rgba(255,255,255,.06); padding: 1px 6px; border-radius: 5px; overflow-wrap: anywhere; }
  .table { overflow-x: auto; margin-top: 12px; }
  table { width: 100%; border-collapse: collapse; font-size: 15px; }
  th, td { text-align: left; vertical-align: top; padding: 10px 12px 10px 0; border-bottom: 1px solid rgba(255,255,255,.08); color: #d4d4d8; }
  th { color: #a1a1aa; font-weight: 600; }
  footer { margin-top: 56px; padding-top: 20px; border-top: 1px solid rgba(255,255,255,.08); color: #71717a; font-size: 14px; display: flex; flex-wrap: wrap; gap: 8px 20px; }
</style>
</head>
<body>
<main>
  <a class="brand" href="/"><img src="/img/icon.png" alt="" />Vido</a>
${body.replace(/<table>/g, '<div class="table"><table>').replace(/<\/table>/g, "</table></div>")}
  <footer>
    <span>© Vido contributors · GPL-3.0</span>
    <a href="/">Home</a><a href="https://github.com/LegendNed/Vido">GitHub</a>
  </footer>
</main>
</body>
</html>
`;

writeFileSync(join(site, "public", "privacy.html"), page);
console.log("Wrote public/privacy.html from PRIVACY.md");
