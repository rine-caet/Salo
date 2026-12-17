export interface JournalEntryDto {
  date: string;
  /** Trimmed text; empty when the day has no entry. */
  body: string;
  word_count: number;
  updated_at: string | null;
}
