import type { FigureElement, Run, RunMember } from "../api";
import { duration, host } from "./host";
import { dayWords, ENDS, RULES } from "./names";
import { plural, said, saidAs, t } from "../language";

/// The result as a picture to save or copy, drawn by Omoio: its own element
/// drawings and plain facts, and nothing out of the game. Nothing is sent
/// anywhere.

const WIDE = 1080;
const HIGH = 1350;
const EDGE = 72;

const colour = (name: string) => getComputedStyle(document.documentElement).getPropertyValue(`--${name}`).trim();

/// One of Omoio's element drawings, in the element's colour.
async function drawn(element: FigureElement | null, tint: string): Promise<HTMLImageElement> {
  const picture = new Image();
  const shape = host.drawing(element);
  picture.src = `data:image/svg+xml,${encodeURIComponent(
    shape.replace("<svg ", `<svg xmlns="http://www.w3.org/2000/svg" width="240" height="240" color="${tint}" `),
  )}`;
  await picture.decode();
  return picture;
}

export async function resultPicture(run: Run): Promise<Blob> {
  const canvas = document.createElement("canvas");
  canvas.width = WIDE;
  canvas.height = HIGH;
  const pen = canvas.getContext("2d")!;
  const face = getComputedStyle(document.body).fontFamily;
  const ink = colour("ink");
  const quiet = colour("mute");
  /// Writes a line, made smaller when it would run past `room`.
  const write = (text: string, x: number, y: number, size: number, fill: string, weight = 400, room = WIDE - EDGE * 2) => {
    pen.fillStyle = fill;
    pen.font = `${weight} ${size}px ${face}`;
    const long = pen.measureText(text).width;
    if (long > room) pen.font = `${weight} ${(size * room) / long}px ${face}`;
    pen.fillText(text, x, y);
  };
  pen.fillStyle = colour("panel");
  pen.fillRect(0, 0, WIDE, HIGH);

  write(said(run.title), EDGE, 116, 40, ink, 700);
  write(run.day !== null ? dayWords(run.day) : (run.games[run.games.length - 1]?.title ?? ""), EDGE, 164, 28, quiet);
  write(saidAs(run.count, "run"), EDGE, 292, 104, ink, 700);
  const facts = [plural(run.chapters, "1 chapter", "{n} chapters"), duration(run.seconds)];
  if (run.guests > 0) facts.push(plural(run.guests, "1 guest", "{n} guests"));
  write(facts.join(" · "), EDGE, 350, 34, quiet);
  if (run.rule) write(RULES[run.rule], EDGE, 400, 28, quiet);

  // Those met last first, when there are too many to show.
  const many = run.members.length > 12;
  const shown = many ? run.members.slice(-23) : run.members;
  const across = many ? 6 : shown.length > 6 || shown.length === 4 ? 4 : 3;
  const rows = Math.ceil((shown.length + Number(many)) / across);
  const top = 440;
  const gap = 24;
  const wide = (WIDE - EDGE * 2 - gap * (across - 1)) / across;
  const high = Math.min((HIGH - 130 - top - gap * (rows - 1)) / rows, wide * 1.3);
  const cell = (index: number) => ({ x: EDGE + (index % across) * (wide + gap), y: top + Math.floor(index / across) * (high + gap) });
  const words = many ? 19 : 26;
  const tile = async (one: RunMember, index: number) => {
    const { x, y } = cell(index);
    const lost = one.state === "out";
    const tint = colour(one.element ? `el-${one.element}` : "mute");
    pen.fillStyle = colour("raise");
    pen.beginPath();
    pen.roundRect(x, y, wide, high, 14);
    pen.fill();
    const size = Math.min(wide * 0.5, high * 0.5);
    pen.globalAlpha = lost ? 0.35 : 1;
    pen.drawImage(await drawn(one.element, tint), x + (wide - size) / 2, y + (high - words * 3.4 - size) / 2 + 6, size, size);
    pen.globalAlpha = 1;
    write(one.name, x + 16, y + high - words * 1.9, words, lost ? quiet : ink, 650, wide - 32);
    write(lost ? ((one.words && saidAs(one.words, "run")) || t("Out")) : run.setup.mode === "surprise" ? t("Met") : t("Still in"), x + 16, y + high - words * 0.7, words * 0.8, lost ? quiet : colour("go"), 400, wide - 32);
  };
  for (const [index, one] of shown.entries()) await tile(one, index);
  if (many) {
    const { x, y } = cell(shown.length);
    write(t("and {n} more", { n: run.members.length - shown.length }), x + 6, y + high / 2, 24, quiet, 400, wide - 12);
  }

  write(run.ended && run.ended !== "nobody_left" ? ENDS[run.ended] : "", EDGE, HIGH - 62, 28, ink, 650, 420);
  const beside = run.practice ? t("Practice") : run.code ? t("Play the same draw: {code}", { code: run.code }) : "";
  pen.textAlign = "right";
  write(beside ? t("{beside} · Omoio", { beside }) : "Omoio", WIDE - EDGE, HIGH - 62, 28, quiet, 400, 560);
  return new Promise((done, failed) => canvas.toBlob((blob) => (blob ? done(blob) : failed(new Error("no picture"))), "image/png"));
}
