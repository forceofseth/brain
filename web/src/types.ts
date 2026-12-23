export interface Note {
  id: string;
  title: string;
  content: string;
  source: string;
  status: 'inbox' | 'overview' | 'done';
  type: 'note' | 'reminder' | 'todo';
  due: string | null;
  archived_at: string | null;
  created_at: string;
  updated_at: string;
  categories: string[];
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
