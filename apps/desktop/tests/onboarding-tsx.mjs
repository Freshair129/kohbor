// Load one .tsx component for a static render, with its local imports supplied by the test.
import { readFileSync } from "node:fs";
import { createRequire } from "node:module";
import { runInThisContext } from "node:vm";
import { fileURLToPath } from "node:url";
import { transformWithOxc } from "vite";

const requireFromApp = createRequire(import.meta.url);

export async function loadTsx(relative, exportsList, modules) {
  const path = fileURLToPath(new URL(relative, import.meta.url));
  const source = readFileSync(path, "utf8").replace(/^import "\.\/[\w-]+\.css";\s*$/gm, "");
  const transformed = await transformWithOxc(source, path, { lang: "tsx", sourceType: "module", jsx: { runtime: "automatic", development: false } });
  const code = transformed.code
    .replace(/^import\s+\{([\s\S]*?)\}\s+from\s+["']([^"']+)["'];?\s*/gm, (_m, bindings, specifier) => {
      const props = bindings.split(",").map((b) => b.trim()).filter(Boolean).map((b) => b.split(/\s+as\s+/).join(": ")).join(", ");
      return `const { ${props} } = require(${JSON.stringify(specifier)});\n`;
    })
    .replace(/\bexport\s+(function|const)\s+(\w+)/g, "$1 $2")
    + `\nmodule.exports = { ${exportsList.join(", ")} };`;
  const wrapped = runInThisContext(`(function(exports, require, module) { ${code}\n })`, { filename: path });
  const mod = { exports: {} };
  wrapped(mod.exports, (specifier) => modules[specifier] ?? requireFromApp(specifier), mod);
  return mod.exports;
}
