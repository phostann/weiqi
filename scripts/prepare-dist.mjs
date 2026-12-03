import { copyFile, mkdir, rm } from "node:fs/promises";
import path from "node:path";

const root = process.cwd();
const source = path.join(root, "src");
const dist = path.join(root, "dist");

await rm(dist, { recursive: true, force: true });
await mkdir(dist, { recursive: true });

for (const file of ["index.html", "bundle.js", "bundle.css"]) {
  await copyFile(path.join(source, file), path.join(dist, file));
}

console.log("Prepared dist/ with only the current app files.");
