import { request } from '../api';
import { bossPath, recapPath } from '../hero';
import type { BossStatusDto, RecapDto } from '../types/hero';

/** Hero reads. Both always carry the device's local `today` (see `lib/hero.ts`). */
export const heroApi = {
  getBoss: (today: string) => request<BossStatusDto>(bossPath(today)),
  getRecap: (date: string, today: string) => request<RecapDto>(recapPath(date, today)),
};
