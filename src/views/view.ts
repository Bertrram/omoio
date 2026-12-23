export interface View {
  title: string;
  subtitle: string;
  content: HTMLElement;
  /// It has its own heading and runs to the edges of the stage.
  bare?: boolean;
}

export function emptyState(title: string, subtitle: string): HTMLElement {
  const el = document.createElement("div");
  el.className = "empty";
  el.innerHTML = `<div class="empty-t"></div><div class="empty-s"></div>`;
  el.querySelector(".empty-t")!.textContent = title;
  el.querySelector(".empty-s")!.textContent = subtitle;
  return el;
}
