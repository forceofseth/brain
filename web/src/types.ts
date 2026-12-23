export interface Note {
  id: string;
  title: string;
  content: string;
  source: string;
  status: 'inbox' | 'overview' | 'done';
  type: 'note' | 'reminder';
  due: string | null;
  archived_at: string | null;
  created_at: string;
  updated_at: string;
  categories: string[];
  /** AI has pending category suggestions for this note. */
  has_pending_proposals: boolean;
  /** An AI job for this note is queued/running (spinner while waiting). */
  ai_job_pending: boolean;
}

/** An AI category suggestion (slice 5). */
export interface Proposal {
  id: number;
  note_id: string;
  category_name: string;
  status: 'pending' | 'accepted' | 'rejected';
  created_at: string;
  resolved_at: string | null;
}

export interface CategoryCount {
  name: string;
  count: number;
}

export interface CreateNotePayload {
  title?: string;
  content: string;
  type?: string;
  due?: string | null;
  categories?: string[];
  source?: string;
}

export interface UpdateNotePayload {
  title?: string;
  content?: string;
  status?: string;
  due?: string;
  categories?: string[];
}
