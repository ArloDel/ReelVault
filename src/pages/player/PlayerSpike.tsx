// THROWAWAY: mpv embedding check. Task 13 deletes this file.
import { useEffect, useState } from "react";
import { getCurrentWindow, LogicalSize } from "@tauri-apps/api/window";
import { command, destroy, getProperty, init, listenEvents, setProperty } from "tauri-plugin-libmpv-api";
import { Button } from "@/components/ui/button";

// JSON array of absolute paths. First: clip with tracks and side subtitles. Last: broken file.
const files: string[] = JSON.parse(import.meta.env.VITE_SPIKE_FILES ?? "[]");
const wait = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms));
const time = async () => (await getProperty("time-pos", "double").catch(() => null)) ?? -1;

interface Track {
  id: number;
  type: string;
  codec?: string;
  lang?: string;
  external?: boolean;
}

// init and destroy must never overlap: init is skipped while an old instance is still closing.
let queue: Promise<unknown> = Promise.resolve();
const enqueue = (run: () => Promise<unknown>) => (queue = queue.catch(() => {}).then(run));
const stop = () => enqueue(() => destroy());

const start = () => enqueue(() =>
  init({
    initialOptions: {
      vo: "gpu-next",
      hwdec: "auto-safe",
      "keep-open": "yes",
      "force-window": "yes",
      "sub-auto": "exact",
      volume: 0,
    },
    observedProperties: [
      ["time-pos", "double"],
      ["playback-time", "double"],
      ["audio-pts", "double"],
      ["estimated-frame-number", "int64"],
      ["demuxer-cache-state", "node"],
      ["track-list", "node"],
    ],
  }),
);

async function open(path: string) {
  await command("loadfile", [path]);
  for (let i = 0; i < 50; i++) {
    await wait(100);
    if ((await time()) >= 0) return;
  }
  throw new Error("not loaded after 5s");
}

Object.assign(window, { spike: { start, stop, open, wait, files, command, getProperty, setProperty } });

// Never read with format "node": libmpv-wrapper 0.1.1 corrupts memory and the app crashes.
// Never setProperty an integer: the wrapper sends a double, and aid/sid reject it.
const readTracks = async (): Promise<Track[]> => JSON.parse((await getProperty("track-list", "string"))!);

export function PlayerSpike() {
  const [log, setLog] = useState<string[]>([]);
  const [clicks, setClicks] = useState(0);
  const add = (line: string) => setLog((lines) => [...lines, line]);

  useEffect(() => {
    document.documentElement.style.background = "transparent";
    let active = true;
    start()
      .then(() => (active && location.search === "?auto" ? runAll() : undefined))
      .catch((e) => add(`init FAIL ${e}`));
    const unlisten = listenEvents((e) => {
      if (e.event === "end-file" && !["quit", "stop"].includes(e.reason)) add(`end-file ${JSON.stringify(e)}`);
    });
    return () => {
      active = false;
      unlisten.then((off) => off());
      stop();
    };
  }, []);

  async function check(name: string, run: () => Promise<unknown>) {
    try {
      add(`PASS ${name}: ${JSON.stringify(await run())}`);
    } catch (e) {
      add(`FAIL ${name}: ${e instanceof Error ? e.message : JSON.stringify(e)}`);
    }
  }

  async function runAll() {
    setLog([]);
    await check("open and close 30 times", async () => {
      for (let i = 0; i < 30; i++) {
        await stop();
        await start();
        await open(files[0]);
      }
    });
    for (const path of files.slice(0, -1)) {
      await check(`open ${path.split("\\").pop()}`, async () => {
        await open(path);
        return {
          hwdec: await getProperty("hwdec-current", "string").catch(() => null),
          codec: await getProperty("video-codec", "string"),
          duration: await getProperty("duration", "double"),
        };
      });
      await check("position advances", async () => {
        const from = await time();
        await wait(1000);
        const to = await time();
        if (to - from < 0.5) throw new Error(`${from} -> ${to}`);
        return [from, to];
      });
      await check("20 fast seeks", async () => {
        const duration = (await getProperty("duration", "double"))!;
        for (let i = 0; i < 20; i++) {
          await command("seek", [duration * ((i * 7) % 20) * 0.045, "absolute"]);
          await wait(50);
        }
        await command("seek", [30, "absolute", "exact"]);
        await wait(1500);
        const now = await time();
        if (now < 30 || now > 33) throw new Error(`at ${now}`);
        return now;
      });
      await check("speed 0.5x and 2x", async () => {
        const rates: number[] = [];
        for (const speed of [0.5, 2]) {
          await setProperty("speed", speed);
          await wait(300);
          const from = await time();
          await wait(2000);
          rates.push(((await time()) - from) / 2);
        }
        await setProperty("speed", 1);
        if (Math.abs(rates[0] - 0.5) > 0.2 || Math.abs(rates[1] - 2) > 0.4) throw new Error(`${rates}`);
        return rates;
      });
      await check("tracks", async () => {
        const tracks = await readTracks();
        for (const track of tracks.filter((t) => t.type !== "video")) {
          const property = track.type === "audio" ? "aid" : "sid";
          await command("set", [property, String(track.id)]);
          await wait(200);
          const current = await getProperty(property, "int64");
          if (current !== track.id) throw new Error(`${property} ${current} != ${track.id}`);
        }
        return tracks.map((t) => [t.type, t.id, t.codec, t.lang, t.external ? "ext" : "int"].join("/"));
      });
    }
    await check("close and reopen 10 times", async () => {
      for (let i = 0; i < 10; i++) {
        await stop();
        await start();
        await open(files[i % (files.length - 1)]);
      }
      return await time();
    });
    await check("window resize, minimize, fullscreen", async () => {
      const win = getCurrentWindow();
      const from = await time();
      await win.setSize(new LogicalSize(900, 600));
      await wait(500);
      await win.minimize();
      await wait(700);
      await win.unminimize();
      await win.setFullscreen(true);
      await wait(1000);
      await win.setFullscreen(false);
      await win.setSize(new LogicalSize(1280, 800));
      await wait(500);
      const to = await time();
      if (to <= from) throw new Error(`${from} -> ${to}`);
      return [from, to];
    });
    await check("broken file is reported, player survives", async () => {
      await command("loadfile", [files[files.length - 1]]);
      await wait(1000);
      await open(files[0]);
      return await time();
    });
    add("DONE");
  }

  return (
    <div className="flex h-screen flex-col justify-between">
      <pre aria-label="log" className="w-fit max-w-3xl bg-black/60 p-2 text-xs whitespace-pre-wrap">
        {log.join("\n")}
      </pre>
      <div className="flex flex-wrap gap-2 bg-black/60 p-4">
        <Button onClick={runAll}>Run all</Button>
        {files.map((path, i) => (
          <Button key={path} variant="secondary" onClick={() => open(path).catch((e) => add(String(e)))}>
            File {i + 1}
          </Button>
        ))}
        <Button variant="secondary" onClick={() => command("cycle", ["pause"])}>Pause</Button>
        <Button variant="secondary" onClick={() => command("cycle", ["sub"])}>Next subtitle</Button>
        <Button
          variant="secondary"
          onClick={async () => getCurrentWindow().setFullscreen(!(await getCurrentWindow().isFullscreen()))}
        >
          Fullscreen
        </Button>
        <Button variant="secondary" onClick={() => setClicks(clicks + 1)}>Clicks: {clicks}</Button>
      </div>
    </div>
  );
}
