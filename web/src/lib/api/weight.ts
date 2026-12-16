// Weight reads. Writes never go through here: they are queued with `salo.commitMutation`.

import { request } from '../api';
import type { WeightHistoryResponse } from '../types';
import type { MilestoneDto } from '../types/weight';

export const weightApi = {
  /** Every weigh-in (ten years); the tab filters its ranges locally. */
  getAll: () => request<WeightHistoryResponse>('/api/v1/weight?days=3650'),
  listMilestones: () => request<MilestoneDto[]>('/api/v1/weight/milestones'),
};
