// Diet reads. Writes never go through here: they are queued with `salo.commitMutation`.

import { request } from '../api';
import type { PantryItemDto } from '../types/diet';

export const dietApi = {
  /** The user's custom foods, recipes and saved foods. */
  getPantry: () => request<PantryItemDto[]>('/api/v1/pantry'),
};
