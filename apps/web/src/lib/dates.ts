export function localTodayIso(date: Date = new Date()): string {
  const year = date.getFullYear();
  const month = String(date.getMonth() + 1).padStart(2, "0");
  const day = String(date.getDate()).padStart(2, "0");
  return `${year}-${month}-${day}`;
}

export function sanitizeReturnTo(raw: string | null | undefined): string {
  if (
    typeof raw !== "string" ||
    !raw.startsWith("/") ||
    raw.startsWith("//") ||
    raw.startsWith("/\\") ||
    /[\u0000-\u001f\u007f-\u009f]/u.test(raw)
  ) {
    return "/";
  }
  for (const character of raw) {
    if (character <= "\u001f" || character === "\u007f") {
      return "/";
    }
  }
  return raw;
}

export const sanitizeReturnToPath = sanitizeReturnTo;
export const sanitize_return_to = sanitizeReturnTo;
