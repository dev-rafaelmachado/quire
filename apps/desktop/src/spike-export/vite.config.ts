// T7 spike (disposable, v0.3): export HTML built in the real WebKitGTK. Separate Vite project
// rooted at src/spike-export, never part of the app build. The page POSTs its metrics to
// /__spike/report and each generated document to /__spike/file?name=…, written under
// $SPIKE_OUT (a temporary folder chosen by the caller).
import { appendFileSync, writeFileSync } from "node:fs";
import { basename, join } from "node:path";
import { fileURLToPath } from "node:url";
import { type Connect, defineConfig, type Plugin } from "vite";

const root = fileURLToPath(new URL(".", import.meta.url));

function reportPlugin(): Plugin {
  const handler: Connect.NextHandleFunction = (req, res, next) => {
    const url = new URL(req.url ?? "/", "http://localhost");
    if (req.method !== "POST" || !url.pathname.startsWith("/__spike/")) {
      next();
      return;
    }
    let body = "";
    req.on("data", (chunk: Buffer) => {
      body += chunk.toString("utf8");
    });
    req.on("end", () => {
      const out = process.env.SPIKE_OUT;
      if (!out) throw new Error("SPIKE_OUT is not set");
      if (url.pathname === "/__spike/report") appendFileSync(join(out, "report.jsonl"), `${body.replace(/\n/g, " ")}\n`);
      else writeFileSync(join(out, basename(url.searchParams.get("name") ?? "out.html")), body);
      res.statusCode = 204;
      res.end();
    });
  };
  return {
    name: "spike-report",
    configureServer(server) {
      server.middlewares.use(handler);
    },
    configurePreviewServer(server) {
      server.middlewares.use(handler);
    },
  };
}

export default defineConfig({
  root,
  plugins: [reportPlugin()],
  clearScreen: false,
  server: { port: 1420, strictPort: true },
  preview: { port: 1420, strictPort: true },
  build: { outDir: "../../dist-spike-export", emptyOutDir: true },
});
