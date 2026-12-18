// Water reads. Writes never come here: they go through the water store and the sync queue.

import { request } from '../api.ts';
import type { WaterDayDto } from '../types/water.ts';

export const waterApi = {
  get: (date: string) => request<WaterDayDto>(`/api/v1/water/${encodeURIComponent(date)}`),
};
