// Hero tab types. The DTOs mirror crates/salo-server/src/routes/recap.rs exactly.

export interface BadgeDto {
  badge_key: string;
  badge_name: string;
  week_start: string;
  earned_at: string;
}

export interface BossStatusDto {
  week_start: string;
  boss_key: string;
  name: string;
  max_hp: number;
  damage: number;
  hp_remaining: number;
  defeated_at: string | null;
  reward_coins: number;
  badge_key: string;
  badge_name: string;
  badges: BadgeDto[];
}

export type WorkoutStatus = 'done' | 'in_progress' | 'rest' | 'missed' | 'scheduled' | 'none';

export interface RecapDto {
  date: string;
  kcal: number;
  target_kcal: number;
  workout_status: WorkoutStatus | string;
  quests_completed: number;
  boss_damage: number;
  xp_earned: number;
  note: string | null;
  hearth_claimed: boolean;
  water_ml: number;
  water_goal_ml: number;
}

/** Local recap changes still waiting in the sync queue; they win over server reads. */
export interface PendingRecap {
  note?: string | null;
  hearth?: boolean;
}

/** The Customize panel's working copy of the avatar fields. */
export interface HeroDraft {
  hero_name: string;
  skin_tone: string;
  hair_style: string;
  hair_color: string;
  outfit: string;
  hat: string | null;
  accessory: string | null;
  pet: string | null;
}

export type PixelGrid = (string | null)[][];

// Sync op payloads (server: routes/sync.rs, fields flattened beside "op"):
//   save_recap_note { date, note }
//   claim_hearth { date, today }
//   update_tapestry { grid: PixelGrid | null }
