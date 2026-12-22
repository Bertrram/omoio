/// Line icons for the bar at the top and the rail, on a 16-unit grid.
const ICONS = {
  person: '<circle cx="8" cy="5.4" r="2.6"/><path d="M3 13.5a5 5 0 0 1 10 0"/>',
  pad: '<path d="M5 5h6a3 3 0 0 1 3 3.3l-.3 2.4a1.5 1.5 0 0 1-2.7.7L9.9 10H6.1L5 11.4a1.5 1.5 0 0 1-2.7-.7L2 8.3A3 3 0 0 1 5 5z"/><path d="M5.2 6.9v2.2M4.1 8h2.2M10.6 7.6h.01M11.6 8.6h.01"/>',
  layers: '<path d="M8 2.2l5.8 2.9L8 8 2.2 5.1z"/><path d="M2.2 8L8 10.9 13.8 8M2.2 10.9L8 13.8l5.8-2.9"/>',
  portal: '<ellipse cx="8" cy="6.5" rx="5.5" ry="2.3"/><path d="M2.5 6.5v3c0 1.3 2.5 2.3 5.5 2.3s5.5-1 5.5-2.3v-3"/>',
  pictures: '<rect x="2" y="3" width="12" height="10" rx="1.5"/><circle cx="6" cy="6.5" r="1.2"/><path d="M2.5 12l3.5-3.5 2.5 2.5 2-2 3 3"/>',
  version: '<path d="M13.5 8a5.5 5.5 0 1 1-1.9-4.2M13 2v3.5h-3.5"/>',
  down: '<path d="M8 2v8M5 7l3 3 3-3M3 13h10"/>',
  folder: '<path d="M2 4.5a1 1 0 0 1 1-1h3l1.5 1.5H13a1 1 0 0 1 1 1V12a1 1 0 0 1-1 1H3a1 1 0 0 1-1-1z"/>',
  logs: '<rect x="2.5" y="2" width="11" height="12" rx="1.5"/><path d="M5 5.5h6M5 8h6M5 10.5h3.5"/>',
  chip: '<rect x="4" y="4" width="8" height="8" rx="1.5"/><path d="M6.5 1.8V4M9.5 1.8V4M6.5 12v2.2M9.5 12v2.2M1.8 6.5H4M1.8 9.5H4M12 6.5h2.2M12 9.5h2.2"/>',
  settings: '<path d="M2.5 4.5h1.4M7.1 4.5h6.4M2.5 8h5.9M11.6 8h1.9M2.5 11.5h2.4M8.1 11.5h5.4"/><circle cx="5.5" cy="4.5" r="1.6"/><circle cx="10" cy="8" r="1.6"/><circle cx="6.5" cy="11.5" r="1.6"/>',
  home: '<rect x="2" y="2.5" width="5" height="5" rx="1"/><rect x="9" y="2.5" width="5" height="5" rx="1"/><rect x="2" y="9" width="5" height="5" rx="1"/><rect x="9" y="9" width="5" height="5" rx="1"/>',
  search: '<circle cx="7" cy="7" r="4.5"/><path d="M10.5 10.5L14 14"/>',
  plus: '<path d="M8 3.5v9M3.5 8h9"/>',
  cup: '<path d="M5 2.5h6v4a3 3 0 0 1-6 0zM5 4H2.8c0 2.2.9 3.4 2.6 3.6M11 4h2.2c0 2.2-.9 3.4-2.6 3.6M8 9.5v4M5.5 13.5h5"/>',
  lock: '<rect x="3.5" y="7" width="9" height="6.5" rx="1.5"/><path d="M5.5 7V5a2.5 2.5 0 0 1 5 0v2"/>',
  check: '<path d="M3.5 8.5l3 3 6-6.5"/>',
  close: '<path d="M4 4l8 8M12 4l-8 8"/>',
  chevron: '<path d="M6 3.5L10.5 8 6 12.5"/>',
  screen: '<rect x="1.5" y="2.5" width="13" height="8.5" rx="1.5"/><path d="M5.5 13.5h5"/>',
};

export type IconName = keyof typeof ICONS;

export function icon(name: IconName): string {
  return `<svg class="ico" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${ICONS[name]}</svg>`;
}

/// Omoio's mark, from Images/Icon/omoio-mark.svg.
export const MARK =
  '<svg class="mark" viewBox="0 0 256 256" fill="var(--brand)" fill-rule="evenodd" aria-hidden="true"><path d="M69,40 H54 A22,22 0 0 0 32,62 V194 A22,22 0 0 0 54,216 H69 Z"/><path d="M76.0,58.0 A26.0,26.0 0 0 1 102.0,32.0 L203.0,32.0 A25.0,25.0 0 0 1 228.0,57.0 L228.0,72.0 A10.0,10.0 0 0 1 218.0,82.0 L218.0,82.0 A10.0,10.0 0 0 0 208.0,92.0 L208.0,108.0 A10.0,10.0 0 0 0 218.0,118.0 L218.0,118.0 A10.0,10.0 0 0 1 228.0,128.0 L228.0,128.0 A10.0,10.0 0 0 1 218.0,138.0 L218.0,138.0 A10.0,10.0 0 0 0 208.0,148.0 L208.0,164.0 A10.0,10.0 0 0 0 218.0,174.0 L218.0,174.0 A10.0,10.0 0 0 1 228.0,184.0 L228.0,199.0 A25.0,25.0 0 0 1 203.0,224.0 L102.0,224.0 A26.0,26.0 0 0 1 76.0,198.0 L76.0,58.0 Z M112.0,105.9 A16.0,16.0 0 0 1 136.9,92.6 L170.0,114.7 A16.0,16.0 0 0 1 170.0,141.3 L136.9,163.4 A16.0,16.0 0 0 1 112.0,150.1 L112.0,105.9 Z"/></svg>';
