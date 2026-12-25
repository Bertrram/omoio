import { getHardwareInfo, getSettings, type HardwareInfo } from "../api";
import { row, section, value } from "../components/settingRow";
import type { View } from "./view";
import { t } from "../language";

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
    t("Hardware"),
    fact(
      t("Processor"),
      cpu.brand,
      cpu.physical_cores ? (cpu.physical_cores === 1
            ? t("1 core / {threads} threads", { threads: cpu.logical_cores })
            : t("{cores} cores / {threads} threads", { cores: cpu.physical_cores, threads: cpu.logical_cores }))
        : t("{threads} threads", { threads: cpu.logical_cores })
    ),
    fact(
      t("Graphics card"),
      gpu?.name ?? t("Not detected"),
      gpu ? t("{n} GB", { n: bytesToGB(gpu.dedicated_memory_bytes) }) : ""
    ),
    fact(t("Memory"), "", t("{n} GB", { n: bytesToGB(memory.total_bytes) })),
    fact(
      t("Display"),
      display ? t("{width} × {height}", { width: display.width, height: display.height }) : t("Not detected"),
      display ? t("{refresh_hz} Hz", { refresh_hz: display.refresh_hz }) : ""
    )
  );
}

/// What Omoio set the picture to, and why, so the choice can be seen rather than
/// having happened behind the user's back.
function picture(scale: number | null): HTMLElement {
  return section(
    t("Picture"),
    fact(
      t("PS3 games"),
      scale
        ? t("Drawn at {scale}% of the PS3's 1280×720, to suit this display and graphics card.", { scale })
        : t("Set the first time a game starts, to suit this display and graphics card."),
      scale ? t("{scale}%", { scale }) : t("Not set yet")
    )
  );
}

export async function renderSystem(): Promise<View> {
  const [hw, settings] = await Promise.all([getHardwareInfo(), getSettings()]);
  const content = document.createElement("div");
  content.className = "hw";
  content.append(hardware(hw), picture(settings.tuned_scale));
  return { title: t("This computer"), subtitle: "", content };
}
