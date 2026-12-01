import { createServerFn } from "@tanstack/react-start";
import { z } from "zod";
import bundled from "../../suyin/data/latest.json";
import type { CollectResponse, Report } from "@/lib/suyin-types";

const bundledReport = bundled as Report;

async function snapshotPath() {
  const path = await import("node:path");
  return path.join(process.cwd(), "suyin/data/latest.json");
}

export const getSnapshot = createServerFn({ method: "GET" }).handler(async (): Promise<Report | null> => {
  const fs = await import("node:fs/promises");
  try {
    const raw = await fs.readFile(await snapshotPath(), "utf8");
    return JSON.parse(raw) as Report;
  } catch {
    return bundledReport;
  }
});

const querySchema = z.object({
  query: z.string().trim().min(2).max(180),
});

export const collect = createServerFn({ method: "POST" })
  .validator((data: unknown) => querySchema.parse(data))
  .handler(async ({ data }): Promise<CollectResponse> => {
    const path = await import("node:path");
    const fs = await import("node:fs/promises");
    const { execFile } = await import("node:child_process");
    const { promisify } = await import("node:util");
    const root = process.cwd();
    const candidates = [
      path.join(root, "suyin/target/release/suyin"),
      path.join(root, "suyin/target/debug/suyin"),
    ];
    let bin: string | null = null;
    for (const candidate of candidates) {
      try {
        await fs.access(candidate);
        bin = candidate;
        break;
      } catch {
        // try the next build
      }
    }
    if (!bin) {
      return { ok: false, error: "采集引擎还没准备好。" };
    }
    const exec = promisify(execFile);
    try {
      const { stdout } = await exec(
        bin,
        [
          "collect",
          "--config",
          "suyin/sources.toml",
          "--query",
          data.query,
          "--ledger",
          "suyin/data/ledger.jsonl",
          "--out",
          "-",
        ],
        {
          cwd: root,
          timeout: 50_000,
          maxBuffer: 12 * 1024 * 1024,
          killSignal: "SIGKILL",
        },
      );
      const report = JSON.parse(stdout) as Report;
      const file = await snapshotPath();
      await fs.mkdir(path.dirname(file), { recursive: true });
      const tmp = `${file}.tmp`;
      await fs.writeFile(tmp, JSON.stringify(report));
      await fs.rename(tmp, file);
      return { ok: true, report };
    } catch (error) {
      const message = error instanceof Error ? error.message : "采集失败";
      const timedOut = /timed out|SIGKILL|ETIMEDOUT/i.test(message);
      return {
        ok: false,
        error: timedOut ? "采集超时，可以再试一次。" : clip(message),
      };
    }
  });

function clip(text: string) {
  const clean = text.replace(/\s+/g, " ").trim();
  return clean.length > 180 ? `${clean.slice(0, 180)}…` : clean;
}
