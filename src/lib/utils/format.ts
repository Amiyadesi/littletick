export function formatDurationCompact(totalSeconds: number): string {
  const s = Math.max(0, Math.floor(totalSeconds));
  const h = Math.floor(s / 3600);
  const m = Math.floor((s % 3600) / 60);
  const sec = s % 60;
  if (h > 0) {
    return `${h}:${String(m).padStart(2, '0')}:${String(sec).padStart(2, '0')}`;
  }
  return `${String(m).padStart(2, '0')}:${String(sec).padStart(2, '0')}`;
}

export function formatMinutesLabel(minutes: number): string {
  const m = Math.max(0, Math.round(minutes));
  if (m >= 60) {
    const h = Math.floor(m / 60);
    const rem = m % 60;
    return rem === 0 ? `${h}h` : `${h}h ${rem}m`;
  }
  return `${m}m`;
}

export function formatSecondsShort(totalSeconds: number): string {
  return formatMinutesLabel(Math.round(Math.max(0, totalSeconds) / 60));
}

export function localDateIso(offsetDays = 0): string {
  const d = new Date();
  d.setDate(d.getDate() + offsetDays);
  const y = d.getFullYear();
  const m = String(d.getMonth() + 1).padStart(2, '0');
  const day = String(d.getDate()).padStart(2, '0');
  return `${y}-${m}-${day}`;
}

export function formatTimeClock(rfc3339: string | null): string {
  if (!rfc3339) return '';
  const dt = new Date(rfc3339);
  if (Number.isNaN(dt.getTime())) return '';
  return dt.toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' });
}

export function formatDateTimeShort(rfc3339: string | null): string {
  if (!rfc3339) return '';
  const dt = new Date(rfc3339);
  if (Number.isNaN(dt.getTime())) return '';
  const mm = String(dt.getMonth() + 1).padStart(2, '0');
  const dd = String(dt.getDate()).padStart(2, '0');
  const hh = String(dt.getHours()).padStart(2, '0');
  const min = String(dt.getMinutes()).padStart(2, '0');
  return `${mm}-${dd} ${hh}:${min}`;
}

export function resolveTheme(mode: 'light' | 'dark' | 'system'): 'light' | 'dark' {
  if (mode === 'light' || mode === 'dark') return mode;
  return window.matchMedia && window.matchMedia('(prefers-color-scheme: dark)').matches
    ? 'dark'
    : 'light';
}

export function applyDocumentTheme(mode: 'light' | 'dark' | 'system'): void {
  document.documentElement.setAttribute('data-theme', resolveTheme(mode));
}

export function formatEstimateRange(min: number | null, max: number | null): string {
  if (min && max && max > min) return `${min}-${max}m`;
  if (min) return formatMinutesLabel(min);
  return '';
}

export function taskTypeLabel(t: string): string {
  switch (t) {
    case 'daily_plan':
      return '当日计划';
    case 'event':
      return '日程';
    case 'expiring_task':
      return '限时';
    case 'goal':
      return '目标';
    case 'recurring_task':
      return '周期';
    default:
      return '任务';
  }
}

export function timeStateLabel(ts: string): string {
  switch (ts) {
    case 'starting_soon':
      return '即将开始';
    case 'active_window':
      return '当前有效';
    case 'overdue':
      return '已逾期';
    case 'expired':
      return '已过期';
    case 'needs_reschedule':
      return '待重新安排';
    case 'deferred':
      return '已暂缓';
    default:
      return '';
  }
}
