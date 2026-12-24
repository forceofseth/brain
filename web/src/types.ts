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
  /**
   * Content still matches the last AI rewrite (whitespace-normalized) —
   * the rewrite button is hidden; a material edit makes it reappear.
   */
  ai_rewritten: boolean;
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
  /** True when the content being saved is an AI rewrite. */
  ai_rewritten?: boolean;
}

export interface UpdateNotePayload {
  title?: string;
  content?: string;
  status?: string;
  due?: string;
  categories?: string[];
  /** True when the content being saved is an AI rewrite. */
  ai_rewritten?: boolean;
}

/** Browser PushSubscription JSON (PushSubscription.toJSON()), as sent to
 * POST /push/subscriptions. */
export interface PushSubscriptionJSON {
  endpoint: string;
  keys: { p256dh: string; auth: string };
}
