export function formatWeight(kg: number, imperial: boolean): string {
  return imperial ? `${kgToLb(kg).toFixed(1)} lb` : `${kg.toFixed(1)} kg`;
}

export function todayIsoDate(): string {
  const now = new Date();
  const y = now.getFullYear();
  const m = String(now.getMonth() + 1).padStart(2, '0');
  const d = String(now.getDate()).padStart(2, '0');
  return `${y}-${m}-${d}`;
}

export function shiftIsoDate(iso: string, deltaDays: number): string {
  const [y, m, d] = iso.split('-').map(Number);
  const dt = new Date(y, m - 1, d);
  dt.setDate(dt.getDate() + deltaDays);
  const ny = dt.getFullYear();
  const nm = String(dt.getMonth() + 1).padStart(2, '0');
  const nd = String(dt.getDate()).padStart(2, '0');
  return `${ny}-${nm}-${nd}`;
}

export function formatFriendlyDate(iso: string, today: string = todayIsoDate()): string {
  if (iso === today) return 'Today';
  if (iso === shiftIsoDate(today, -1)) return 'Yesterday';
  if (iso === shiftIsoDate(today, 1)) return 'Tomorrow';
  const [y, m, d] = iso.split('-').map(Number);
  const dt = new Date(y, m - 1, d);
  return dt.toLocaleDateString(undefined, { weekday: 'short', month: 'short', day: 'numeric' });
}

/** The day stepper's label: "Today · Thu, Dec 17" near today, the plain date otherwise. */
export function dayStepperLabel(iso: string, today: string = todayIsoDate()): string {
  const [y, m, d] = iso.split('-').map(Number);
  const plain = new Date(y, m - 1, d).toLocaleDateString(undefined, {
    weekday: 'short',
    month: 'short',
    day: 'numeric',
  });
  const near = formatFriendlyDate(iso, today);
  return near === plain ? plain : `${near} · ${plain}`;
}

/** Pounds in one kilogram: the one factor every weight shown in lb goes through. */
export const LB_PER_KG = 2.20462;

export function kgToLb(kg: number): number {
  return kg * LB_PER_KG;
}

export function lbToKg(lb: number): number {
  return lb / LB_PER_KG;
}
