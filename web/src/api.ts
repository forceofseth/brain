import type {
  CategoryCount,
  CreateNotePayload,
  Note,
  Proposal,
  PushSubscriptionJSON,
  UpdateNotePayload,
} from './types';

const TOKEN_KEY = 'brain-token';

export const getToken = (): string => localStorage.getItem(TOKEN_KEY) ?? '';

export function setToken(token: string): void {
  if (token) {
    localStorage.setItem(TOKEN_KEY, token);
  } else {
    localStorage.removeItem(TOKEN_KEY);
  }
}

export class ApiError extends Error {
  status: number;
  constructor(status: number, message: string) {
    super(message);
    this.status = status;
  }
}

async function request<T>(path: string, options: RequestInit = {}): Promise<T> {
  const resp = await fetch(path, {
    ...options,
    headers: {
      'Content-Type': 'application/json',
      Authorization: `Bearer ${getToken()}`,
      ...(options.headers ?? {}),
    },
  });
  if (resp.status === 401) {
    setToken('');
    window.location.assign('/login');
    throw new ApiError(401, 'unauthorized');
  }
  if (!resp.ok) {
    throw new ApiError(resp.status, await resp.text());
  }
  if (resp.status === 204) {
    return undefined as T;
  }
  return (await resp.json()) as T;
}

export interface ListOptions {
  status?: string;
  categories?: string[];
  /** RFC3339 UTC lower bound on created_at (inclusive). */
  since?: string;
  /** RFC3339 UTC upper bound on created_at (inclusive). */
  until?: string;
  /** true → archive only; absent/false → active notes only. */
  archived?: boolean;
}

export const api = {
  listNotes: (opts: ListOptions = {}): Promise<Note[]> => {
    const params = new URLSearchParams();
    if (opts.status) params.set('status', opts.status);
    if (opts.categories && opts.categories.length > 0) {
      params.set('categories', opts.categories.join(','));
    }
    if (opts.since) params.set('since', opts.since);
    if (opts.until) params.set('until', opts.until);
    if (opts.archived) params.set('archived', 'true');
    const qs = params.toString();
    return request<Note[]>(`/notes${qs ? `?${qs}` : ''}`);
  },
  getNote: (id: string, archived = false): Promise<Note> =>
    request<Note>(`/notes/${id}${archived ? '?archived=true' : ''}`),
  createNote: (payload: CreateNotePayload): Promise<Note> =>
    request<Note>('/notes', { method: 'POST', body: JSON.stringify(payload) }),
  updateNote: (id: string, payload: UpdateNotePayload): Promise<Note> =>
    request<Note>(`/notes/${id}`, {
      method: 'PATCH',
      body: JSON.stringify(payload),
    }),
  /** Permanent delete — API only allows this for archived notes. */
  deleteNote: (id: string): Promise<void> =>
    request<void>(`/notes/${id}`, { method: 'DELETE' }),
  archiveNote: (id: string): Promise<Note> =>
    request<Note>(`/notes/${id}/archive`, { method: 'POST' }),
  unarchiveNote: (id: string): Promise<Note> =>
    request<Note>(`/notes/${id}/unarchive`, { method: 'POST' }),
  listCategories: (): Promise<CategoryCount[]> =>
    request<CategoryCount[]>('/categories'),
  createCategory: (name: string): Promise<CategoryCount> =>
    request<CategoryCount>('/categories', {
      method: 'POST',
      body: JSON.stringify({ name }),
    }),
  deleteCategory: (name: string): Promise<{ name: string; affected_notes: number }> =>
    request<{ name: string; affected_notes: number }>(
      `/categories/${encodeURIComponent(name)}`,
      { method: 'DELETE' },
    ),
  // --- AI proposals (slice 5) ---
  getProposals: (noteId: string): Promise<Proposal[]> =>
    request<Proposal[]>(`/notes/${noteId}/proposals`),
  acceptProposal: (id: number): Promise<Proposal> =>
    request<Proposal>(`/proposals/${id}/accept`, { method: 'POST' }),
  rejectProposal: (id: number): Promise<Proposal> =>
    request<Proposal>(`/proposals/${id}/reject`, { method: 'POST' }),
  // --- AI rewrite (user-initiated, synchronous) ---
  rewriteContent: async (content: string): Promise<string> => {
    const resp = await request<{ content: string }>('/ai/rewrite', {
      method: 'POST',
      body: JSON.stringify({ content }),
    });
    return resp.content;
  },
  search: (q: string, archived = false): Promise<Note[]> =>
    request<Note[]>(
      `/search?q=${encodeURIComponent(q)}${archived ? '&archived=true' : ''}`,
    ),
  // --- Web push (reminder + daily nudge delivery) ---
  getVapidPublicKey: async (): Promise<string> => {
    const resp = await request<{ publicKey: string }>('/push/vapid-public-key');
    return resp.publicKey;
  },
  subscribePush: (subscription: PushSubscriptionJSON): Promise<void> =>
    request<void>('/push/subscriptions', {
      method: 'POST',
      body: JSON.stringify(subscription),
    }),
  unsubscribePush: (endpoint: string): Promise<void> =>
    request<void>('/push/subscriptions', {
      method: 'DELETE',
      body: JSON.stringify({ endpoint }),
    }),
};
