// Numeri, durate e date scritti come li legge una persona, nella lingua
// dell'interfaccia. Stanno in un posto solo perche prima ogni componente aveva
// la sua copia di formatDuration, e tutte scrivevano "07:46" senza dire se
// fossero minuti e secondi oppure ore e minuti.

export function localeOf(uiLanguage) {
  return uiLanguage === "en" ? "en-GB" : "it-IT";
}

export function formatNumber(value, uiLanguage, options) {
  return new Intl.NumberFormat(localeOf(uiLanguage), options).format(value);
}

/// "42 s", "4 min", "1 h 12 min": l'unita sempre scritta.
export function formatSpan(ms) {
  const seconds = Math.max(0, Math.round(ms / 1000));

  if (seconds < 60) {
    return `${seconds} s`;
  }

  const minutes = Math.round(seconds / 60);

  if (minutes < 60) {
    return `${minutes} min`;
  }

  const hours = Math.floor(minutes / 60);
  const rest = minutes % 60;
  return rest ? `${hours} h ${rest} min` : `${hours} h`;
}

/// La durata di una dettatura: "8 s", "1 min 04 s".
export function formatDictation(ms) {
  const seconds = Math.max(1, Math.round(ms / 1000));

  if (seconds < 60) {
    return `${seconds} s`;
  }

  return `${Math.floor(seconds / 60)} min ${String(seconds % 60).padStart(2, "0")} s`;
}

/// L'attesa dopo il rilascio: "0,21 s".
export function formatWait(ms, uiLanguage) {
  return `${formatNumber(ms / 1000, uiLanguage, {
    minimumFractionDigits: 2,
    maximumFractionDigits: 2,
  })} s`;
}

export function formatClock(timestamp, uiLanguage) {
  return new Intl.DateTimeFormat(localeOf(uiLanguage), {
    hour: "2-digit",
    minute: "2-digit",
  }).format(new Date(timestamp));
}

export function startOfDay(timestamp) {
  const date = new Date(timestamp);
  date.setHours(0, 0, 0, 0);
  return date.getTime();
}

/// "ven 27 nov", con l'anno solo quando non e quello in corso.
export function formatDate(timestamp, uiLanguage) {
  const date = new Date(timestamp);
  const sameYear = date.getFullYear() === new Date().getFullYear();

  return new Intl.DateTimeFormat(localeOf(uiLanguage), {
    weekday: "short",
    day: "numeric",
    month: "short",
    ...(sameYear ? {} : { year: "numeric" }),
  })
    .format(date)
    .replace(/[.,]/g, "");
}

/// Il lunedi della settimana a cui appartiene un istante.
export function startOfWeek(timestamp) {
  const date = new Date(startOfDay(timestamp));
  const fromMonday = (date.getDay() + 6) % 7;
  date.setDate(date.getDate() - fromMonday);
  return date.getTime();
}

export function formatShortDate(timestamp, uiLanguage) {
  return new Intl.DateTimeFormat(localeOf(uiLanguage), { day: "numeric", month: "short" })
    .format(new Date(timestamp))
    .replace(/[.,]/g, "");
}
