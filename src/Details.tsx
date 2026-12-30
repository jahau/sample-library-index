import { type FormEvent, useEffect, useRef, useState } from "react";
import type { Root, Sample } from "./api.ts";
import { channels, duration, encoding, sampleRate } from "./format.ts";
import { Icon } from "./Icons.tsx";
import { type Player, type Preview, peaks } from "./player.ts";

function Waveform({ preview, player, playing }: { preview: Preview | null; player: Player; playing: boolean }) {
  const ref = useRef<HTMLCanvasElement>(null);
  useEffect(() => {
    const canvas = ref.current;
    const context = canvas?.getContext("2d");
    if (!canvas || !context) return;
    const scale = window.devicePixelRatio || 1;
    canvas.width = canvas.clientWidth * scale;
    canvas.height = canvas.clientHeight * scale;
    const bars = Math.max(1, Math.floor(canvas.clientWidth / 3));
    const values = preview ? peaks(preview, bars) : [];
    const style = getComputedStyle(canvas);
    let frame = 0;
    const draw = () => {
      const played = playing ? player.progress : 0;
      context.clearRect(0, 0, canvas.width, canvas.height);
      values.forEach((value, i) => {
        const height = Math.max(scale, value * canvas.height);
        context.fillStyle = i / bars < played ? style.accentColor : style.color;
        context.fillRect(i * 3 * scale, (canvas.height - height) / 2, 2 * scale, height);
      });
      if (playing) frame = requestAnimationFrame(draw);
    };
    draw();
    return () => cancelAnimationFrame(frame);
  }, [preview, player, playing]);
  return <canvas ref={ref} className="waveform" aria-hidden="true" />;
}

export function Details({
  sample,
  root,
  player,
  preview,
  playing,
  knownTags,
  onPlay,
  onTags,
}: {
  sample: Sample;
  root: Root | undefined;
  player: Player;
  preview: Preview | null;
  playing: boolean;
  knownTags: string[];
  onPlay: () => void;
  /** Returns whether the tags were saved. */
  onTags: (tags: string[]) => Promise<boolean>;
}) {
  const [tag, setTag] = useState("");
  const add = (e: FormEvent) => {
    e.preventDefault();
    const added = tag.split(",").map((t) => t.trim()).filter(Boolean);
    if (added.length === 0) return;
    void onTags([...sample.tags, ...added]).then((saved) => {
      if (saved) setTag("");
    });
  };
  const usable = root?.state === "available" && !sample.missing && sample.error === null;
  return (
    <section className="details" aria-label="Selected sample">
      <button type="button" className="play" disabled={!usable} onClick={onPlay}>
        <Icon name={playing ? "stop" : "play"} filled />
        <span className="sr-only">{playing ? "Stop" : "Play"} the selected sample</span>
      </button>
      <div className="about">
        <h2>{sample.name}</h2>
        <p>
          {root?.name} / {sample.relPath}
        </p>
        <p>
          {sample.error ??
            [duration(sample.durationMs), sampleRate(sample.sampleRate), channels(sample.channels), encoding(sample)].join(" · ")}
          {preview?.shortened && " · plays the first 30 seconds"}
        </p>
      </div>
      <Waveform preview={preview} player={player} playing={playing} />
      <div className="edit-tags">
        <ul aria-label="Tags of the selected sample">
          {sample.tags.map((name) => (
            <li key={name}>
              {name}
              <button
                type="button"
                aria-label={`Remove tag ${name}`}
                onClick={() => void onTags(sample.tags.filter((t) => t !== name))}
              >
                <Icon name="close" />
              </button>
            </li>
          ))}
        </ul>
        <form onSubmit={add}>
          <input
            aria-label="New tag"
            placeholder="Add a tag"
            list="known-tags"
            maxLength={200}
            value={tag}
            onChange={(e) => setTag(e.target.value)}
          />
          <datalist id="known-tags">
            {knownTags.map((name) => (
              <option key={name} value={name} />
            ))}
          </datalist>
          <button type="submit">Add</button>
        </form>
      </div>
    </section>
  );
}
