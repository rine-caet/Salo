// Drinking water, as the server's /api/v1/water routes return it.

export interface WaterEntryDto {
  id: string;
  client_uuid: string | null;
  /** The local day it was drunk, YYYY-MM-DD. */
  date: string;
  ml: number;
  created_at: string;
}

export interface WaterDayDto {
  date: string;
  /** Oldest first. */
  entries: WaterEntryDto[];
  total_ml: number;
  goal_ml: number;
}
