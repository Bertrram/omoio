/// Omoio's own drawings for the figures that have no element, and for the
/// villains, as the portal menu and the Skylanders page both show them.
export const KIND_MARKS: Record<"trap" | "villain" | "vehicle" | "trophy", string> = {
  trap: `<path d="M12 2.5 17.5 9 12 17 6.5 9z" fill="currentColor"/><path d="M8 19.5h8M12 17v2.5" stroke="currentColor" stroke-width="2" stroke-linecap="round"/>`,
  villain: `<path d="M12 2.5 20.5 7.3v9.4L12 21.5 3.5 16.7V7.3z" fill="none" stroke="currentColor" stroke-width="2" stroke-linejoin="round"/>`,
  vehicle: `<circle cx="12" cy="12" r="8.6" fill="none" stroke="currentColor" stroke-width="2.4"/><circle cx="12" cy="12" r="2.4" fill="currentColor"/><path d="m3.8 10.8 5.9.8m10.5-.8-5.9.8M12 14.4v6" stroke="currentColor" stroke-width="2.4" stroke-linecap="round"/>`,
  trophy: `<path d="M7 3h10v5a5 5 0 0 1-10 0zM7 5H4a3 3 0 0 0 3.3 4M17 5h3a3 3 0 0 1-3.3 4M12 13v4M9 21h6" fill="none" stroke="currentColor" stroke-width="2" stroke-linejoin="round" stroke-linecap="round"/>`,
};
