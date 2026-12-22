import { copyFile, mkdir } from "node:fs/promises";

if (process.platform === "win32") {
  await mkdir("dist", { recursive: true });
  await copyFile("src-tauri/target/release/lyrito-ui.exe", "dist/Lyrito.exe");
  console.log("Windows desktop: dist/Lyrito.exe");
}
