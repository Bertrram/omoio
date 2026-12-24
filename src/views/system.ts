import { getHardwareInfo, getSettings, type HardwareInfo } from "../api";
import { row, section, value } from "../components/settingRow";
import type { View } from "./view";

function bytesToGB(bytes: number): number {
  return Math.round(bytes / 1024 ** 3);
}

function fact(label: string, what: string, detail = ""): HTMLElement {
  const { row: line, right } = row(label, what);
  if (detail) right.append(value(detail));
  return line;
}

function hardware({ cpu, gpu, memory, display }: HardwareInfo): HTMLElement {
  return section(
    "Hardware",
    fact(
      "Processor",
      cpu.brand,
      cpu.physical_cores ? `${cpu.physical_cores} ${cpu.physical_cores === 1 ? "core" : "cores"} / ${cpu.logical_cores} threads` : `${cpu.logical_cores} threads`
    ),
    fact(
      "Graphics card",
      gpu?.name ?? "Not detected",
      gpu ? `${bytesToGB(gpu.dedicated_memory_bytes)} GB` : ""
    ),
    fact("Memory", "", `${bytesToGB(memory.total_bytes)} GB`),
    fact(
      "Display",
      display ? `${display.width} × ${display.height}` : "Not detected",
      display ? `${display.refresh_hz} Hz` : ""
    )
  );
}

/// What Omoio set the picture to, and why, so the choice can be seen rather than
/// having happened behind the user's back.
function picture(scale: number | null): HTMLElement {
  return section(
    "Picture",
    fact(
      "PS3 games",
      scale
        ? `Drawn at ${scale}% of the PS3's 1280×720, to suit this display and graphics card.`
        : "Set the first time a game starts, to suit this display and graphics card.",
      scale ? `${scale}%` : "Not set yet"
    )
  );
}

export async function renderSystem(): Promise<View> {
  const [hw, settings] = await Promise.all([getHardwareInfo(), getSettings()]);
  const content = document.createElement("div");
  content.className = "hw";
  content.append(hardware(hw), picture(settings.tuned_scale));
  return { title: "This computer", subtitle: "", content };
}
