// Journal reads. Writes never come here: they go through the journal store and the sync queue.

import { request } from '../api.ts';
import type { JournalEntryDto } from '../types/journal.ts';

export const journalApi = {
  get: (date: string) =>
    request<JournalEntryDto>(`/api/v1/journal/${encodeURIComponent(date)}`),
};
