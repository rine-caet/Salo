// Weight tab types (Plan 4). The wire types they build on stay in ../types.ts.

import type { WeightLogDto } from '../types';

/** A milestone ("flag") on the way to a goal weight; the server computes `reached_on` on read. */
export interface MilestoneDto {
  id: string;
  label: string;
  target_kg: number;
  start_kg: number;
  target_date: string | null;
  reached_on: string | null;
  created_at: string;
  updated_at: string;
}

export type WeightRange = '7D' | '30D' | '90D' | 'All';

/** One date on the chart: its latest weigh-in, and any older ones logged the same date. */
export interface WeightPoint {
  date: string;
  kg: number;
  entry: WeightLogDto;
  older: WeightLogDto[];
}
