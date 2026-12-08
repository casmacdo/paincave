import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";

import {
  archiveNote,
  createNote,
  listNotes,
  type CoachingNote,
} from "./settingsApi";

export interface NotesSectionProps {
  initialNotes?: CoachingNote[];
  onLoad?: () => Promise<CoachingNote[]>;
  onCreate?: (category: string, content: string, sport?: string) => Promise<CoachingNote>;
  onArchive?: (id: string) => Promise<void>;
}

export function NotesSection({
  initialNotes,
  onLoad,
  onCreate,
  onArchive,
}: NotesSectionProps) {
  const { t } = useTranslation();
  const [notes, setNotes] = useState<CoachingNote[]>(
    initialNotes ? [...initialNotes] : [],
  );
  const [category, setCategory] = useState("general");
  const [sport, setSport] = useState("");
  const [content, setContent] = useState("");
  const [loading, setLoading] = useState(initialNotes === undefined);
  const [statusKey, setStatusKey] = useState<string | null>(null);
  const [errorKey, setErrorKey] = useState<string | null>(null);

  const refresh = async (): Promise<void> => {
    setLoading(true);
    setErrorKey(null);
    try {
      setNotes(await (onLoad ?? listNotes)());
    } catch {
      setErrorKey("settings.notes.load_failed");
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    if (initialNotes !== undefined) return;
    void refresh();
  }, [initialNotes, onLoad]);

  const add = async (): Promise<void> => {
    setErrorKey(null);
    try {
      const created = await (onCreate ?? createNote)(category, content, sport || undefined);
      setNotes((current) => [created, ...current]);
      setContent("");
      setStatusKey("settings.notes.saved");
    } catch {
      setErrorKey("settings.notes.save_failed");
    }
  };

  const archive = async (id: string): Promise<void> => {
    try {
      await (onArchive ?? archiveNote)(id);
      setNotes((current) => current.filter((item) => item.id !== id));
      setStatusKey("settings.notes.archived");
    } catch {
      setErrorKey("settings.notes.save_failed");
    }
  };

  return (
    <section className="pc-card">
      <div className="flex items-center justify-between gap-3">
        <h2 className="text-base font-semibold text-[var(--pc-text)]">{t("settings.notes.title")}</h2>
        <button type="button" className="btn-secondary min-h-8 px-3 text-xs" onClick={() => void refresh()}>
          {t("common.refresh")}
        </button>
      </div>
      {statusKey ? <p className="mt-3 text-sm text-[var(--pc-accent)]" role="status">{t(statusKey)}</p> : null}
      {errorKey ? <p className="mt-3 text-sm text-[var(--pc-rust)]" role="alert">{t(errorKey)}</p> : null}
      <div className="mt-4 grid gap-2 sm:grid-cols-[140px_120px_minmax(0,1fr)_auto]">
        <select value={category} onChange={(event) => setCategory(event.target.value)} className="min-h-10 rounded-xl border border-[var(--pc-border)] bg-[var(--pc-card)] px-2.5 text-sm">
          {["injury", "preference", "response", "equipment", "schedule", "health", "general"].map((value) => (
            <option key={value} value={value}>{t(`settings.notes.categories.${value}`)}</option>
          ))}
        </select>
        <input value={sport} onChange={(event) => setSport(event.target.value)} placeholder={t("settings.notes.sport")} className="min-h-10 rounded-xl border border-[var(--pc-border)] bg-[var(--pc-card)] px-2.5 text-sm" />
        <input value={content} onChange={(event) => setContent(event.target.value)} placeholder={t("settings.notes.content")} className="min-h-10 rounded-xl border border-[var(--pc-border)] bg-[var(--pc-card)] px-2.5 text-sm" />
        <button type="button" className="btn-primary min-h-10 px-3 text-sm" onClick={() => void add()}>{t("settings.notes.add")}</button>
      </div>
      {loading ? (
        <p className="mt-3 text-sm text-[var(--pc-muted)]">{t("common.loading")}</p>
      ) : (
        <div className="mt-4 grid gap-2">
          {notes.map((note) => (
            <article key={note.id} className="flex items-start justify-between gap-3 rounded-xl border border-[var(--pc-border)] p-3">
              <div>
                <p className="text-xs text-[var(--pc-muted)]">
                  {t(`settings.notes.categories.${note.category}`, { defaultValue: note.category })}
                  {note.sport ? ` · ${note.sport}` : ""}
                </p>
                <p className="mt-1 text-sm">{note.content}</p>
              </div>
              <button type="button" className="min-h-8 rounded-lg border border-[var(--pc-rust)]/40 px-2 text-xs text-[var(--pc-rust)] hover:bg-[var(--pc-rust-soft)]" onClick={() => void archive(note.id)}>
                {t("settings.notes.archive")}
              </button>
            </article>
          ))}
        </div>
      )}
    </section>
  );
}
