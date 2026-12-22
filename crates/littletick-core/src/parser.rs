use chrono::{Datelike, Duration, Local, NaiveDate, NaiveTime, TimeZone, Weekday};

use crate::models::{ExecutionType, ParsedTaskDraft, Priority};

const KNOWN_AGENTS: &[(&str, &str)] = &[
    ("codex", "Codex"),
    ("gemini", "Gemini"),
    ("cursor", "Cursor"),
    ("devin", "Devin"),
    ("pi", "Pi"),
    ("agent", "Agent"),
];

/// Local rule-based natural-language parser for quick task creation.
/// Handles common Chinese/English dates, times, durations, `#category`, `#AI`, and priority hints.
pub fn parse_task_input(raw: &str, today: NaiveDate) -> ParsedTaskDraft {
    let original = raw.trim();
    let mut text = original.to_string();
    let mut planned_date: Option<NaiveDate> = None;
    let mut time_of_day: Option<NaiveTime> = None;
    let mut estimated_minutes: Option<i64> = None;
    let mut category_hint: Option<String> = None;
    let mut priority: Option<Priority> = None;
    let mut execution_type = ExecutionType::Human;
    let mut ai_agent_hint: Option<String> = None;
    let mut unrecognized_tokens = Vec::new();

    // 1. Extract hashtags (#学习, #AI, #开发, etc.)
    let mut cleaned_tokens = Vec::new();
    for tok in text.split_whitespace() {
        if let Some(tag) = tok.strip_prefix('#').or_else(|| tok.strip_prefix('＃')) {
            let tag_trimmed = tag.trim();
            if tag_trimmed.eq_ignore_ascii_case("ai") {
                execution_type = ExecutionType::Ai;
                continue;
            } else if !tag_trimmed.is_empty() {
                category_hint = Some(tag_trimmed.to_string());
                continue;
            }
        }
        // Priority markers: !高 !中 !低 !high !low !p1 !p2 !p3
        if let Some(p) = tok.strip_prefix('!').or_else(|| tok.strip_prefix('！')) {
            match p.to_ascii_lowercase().as_str() {
                "高" | "high" | "p1" | "urgent" => {
                    priority = Some(Priority::High);
                    continue;
                }
                "中" | "medium" | "med" | "p2" => {
                    priority = Some(Priority::Medium);
                    continue;
                }
                "低" | "low" | "p3" => {
                    priority = Some(Priority::Low);
                    continue;
                }
                _ => {
                    unrecognized_tokens.push(tok.to_string());
                }
            }
        }
        cleaned_tokens.push(tok.to_string());
    }
    text = cleaned_tokens.join(" ");

    // 2. Extract duration (60分钟, 45分, 1.5小时, 2h, 30m, 1小时30分)
    if let Some((mins, rest)) = extract_duration(&text) {
        estimated_minutes = Some(mins);
        text = rest;
    }

    // 3. Extract explicit clock time (HH:MM or HH：MM)
    if let Some((t, rest)) = extract_time_hhmm(&text) {
        time_of_day = Some(t);
        text = rest;
    }

    // 4. Extract relative/weekday date expressions
    if let Some((d, rest)) = extract_date(&text, today) {
        planned_date = Some(d);
        text = rest;
    } else if time_of_day.is_some() {
        // If user gave a clock time like "19:00 复习", assume today.
        planned_date = Some(today);
    }

    // 5. Extract AI agent hint if #AI was tagged (or leading known agent + action)
    let trimmed_text = collapse_whitespace(&text);
    let lower = trimmed_text.to_ascii_lowercase();
    for (needle, canonical) in KNOWN_AGENTS {
        if lower == *needle
            || lower.starts_with(&format!("{needle} "))
            || lower.starts_with(&format!("{needle}:"))
            || lower.starts_with(&format!("{needle}："))
        {
            if execution_type == ExecutionType::Ai {
                ai_agent_hint = Some((*canonical).to_string());
                text = trimmed_text[needle.len()..]
                    .trim_start_matches([':', '：', ' '])
                    .to_string();
                break;
            }
        }
    }

    let final_title = {
        let t = collapse_whitespace(&text);
        if t.is_empty() {
            original.to_string()
        } else {
            t
        }
    };

    let due_at = match (planned_date, time_of_day) {
        (Some(date), Some(time)) => {
            let naive_dt = date.and_time(time);
            Local
                .from_local_datetime(&naive_dt)
                .single()
                .or_else(|| Local.from_local_datetime(&naive_dt).earliest())
                .map(|dt| dt.to_rfc3339())
        }
        _ => None,
    };

    ParsedTaskDraft {
        raw_input: original.to_string(),
        title: final_title,
        planned_date: planned_date.map(|d| d.format("%Y-%m-%d").to_string()),
        due_at,
        estimated_minutes,
        category_hint,
        priority,
        execution_type,
        ai_agent_hint,
        unrecognized_tokens,
    }
}

fn collapse_whitespace(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn extract_time_hhmm(input: &str) -> Option<(NaiveTime, String)> {
    let chars: Vec<(usize, char)> = input.char_indices().collect();
    for i in 0..chars.len() {
        let (byte_pos, ch) = chars[i];
        if !ch.is_ascii_digit() {
            continue;
        }
        // Check boundary before hour
        if i > 0 && chars[i - 1].1.is_ascii_digit() {
            continue;
        }
        // Match 1-2 hour digits
        let mut j = i;
        while j < chars.len() && chars[j].1.is_ascii_digit() && j - i < 2 {
            j += 1;
        }
        if j >= chars.len() {
            continue;
        }
        let sep = chars[j].1;
        if sep != ':' && sep != '：' {
            continue;
        }
        let min_start = j + 1;
        if min_start + 2 > chars.len() {
            continue;
        }
        if !chars[min_start].1.is_ascii_digit() || !chars[min_start + 1].1.is_ascii_digit() {
            continue;
        }
        let end_idx = min_start + 2;
        if end_idx < chars.len() && chars[end_idx].1.is_ascii_digit() {
            continue;
        }
        let hour_end_byte = chars[j].0;
        let min_start_byte = chars[min_start].0;
        let end_byte = if end_idx < chars.len() {
            chars[end_idx].0
        } else {
            input.len()
        };
        let hour: u32 = input[byte_pos..hour_end_byte].parse().ok()?;
        let min: u32 = input[min_start_byte..end_byte].parse().ok()?;
        if hour < 24 && min < 60 {
            let time = NaiveTime::from_hms_opt(hour, min, 0)?;
            let mut rest = String::with_capacity(input.len());
            rest.push_str(&input[..byte_pos]);
            rest.push(' ');
            rest.push_str(&input[end_byte..]);
            return Some((time, rest));
        }
    }
    None
}

fn extract_duration(input: &str) -> Option<(i64, String)> {
    // Pattern A: e.g. "1小时30分" / "1小时30分钟"
    if let Some(res) = extract_hours_and_minutes(input) {
        return Some(res);
    }
    // Pattern B: "<num><unit>" where unit is 分钟 | 分 | 小时 | min | mins | hr | hrs | h | m
    let units = [
        ("分钟", 1.0_f64),
        ("个小时", 60.0),
        ("小时", 60.0),
        ("mins", 1.0),
        ("min", 1.0),
        ("hrs", 60.0),
        ("hr", 60.0),
        ("分", 1.0),
        ("h", 60.0),
        ("m", 1.0),
    ];

    for (unit, multiplier) in units {
        let mut search_from = 0;
        while let Some(rel_idx) = input[search_from..].to_ascii_lowercase().find(unit) {
            let unit_start = search_from + rel_idx;
            let unit_end = unit_start + unit.len();
            // Ensure single-letter unit isn't part of a larger ASCII word
            if unit.len() == 1 {
                if let Some(next_ch) = input[unit_end..].chars().next() {
                    if next_ch.is_ascii_alphabetic() {
                        search_from = unit_end;
                        continue;
                    }
                }
            }
            // Scan backwards for number (digits and optional '.') skipping optional spaces
            let before = input[..unit_start].trim_end();
            let num_end = before.len();
            let mut num_start = num_end;
            for (idx, ch) in before.char_indices().rev() {
                if ch.is_ascii_digit() || ch == '.' {
                    num_start = idx;
                } else {
                    break;
                }
            }
            if num_start < num_end {
                let num_str = &before[num_start..num_end];
                if let Ok(val) = num_str.parse::<f64>() {
                    let mins = (val * multiplier).round() as i64;
                    if (1..=1440).contains(&mins) {
                        let mut rest = String::with_capacity(input.len());
                        rest.push_str(&input[..num_start]);
                        rest.push(' ');
                        rest.push_str(&input[unit_end..]);
                        return Some((mins, rest));
                    }
                }
            }
            search_from = unit_end;
        }
    }
    None
}

fn extract_hours_and_minutes(input: &str) -> Option<(i64, String)> {
    let lower = input;
    for hr_word in ["个小时", "小时"] {
        let Some(hr_pos) = lower.find(hr_word) else {
            continue;
        };
        let before = lower[..hr_pos].trim_end();
        let mut num_start = before.len();
        for (idx, ch) in before.char_indices().rev() {
            if ch.is_ascii_digit() {
                num_start = idx;
            } else {
                break;
            }
        }
        if num_start == before.len() {
            continue;
        }
        let hours: i64 = before[num_start..].parse().ok()?;
        let after = &lower[hr_pos + hr_word.len()..];
        let after_trim = after.trim_start();
        let leading_ws = after.len() - after_trim.len();
        let mut min_digits_end = 0;
        for (idx, ch) in after_trim.char_indices() {
            if ch.is_ascii_digit() {
                min_digits_end = idx + ch.len_utf8();
            } else {
                break;
            }
        }
        if min_digits_end == 0 {
            continue;
        }
        let rest_after_num = &after_trim[min_digits_end..];
        let min_unit = if rest_after_num.starts_with("分钟") {
            Some("分钟")
        } else if rest_after_num.starts_with('分') {
            Some("分")
        } else {
            None
        };
        if let Some(mu) = min_unit {
            let mins: i64 = after_trim[..min_digits_end].parse().ok()?;
            let total = hours * 60 + mins;
            if (1..=1440).contains(&total) {
                let end_byte = hr_pos + hr_word.len() + leading_ws + min_digits_end + mu.len();
                let mut rest = String::with_capacity(input.len());
                rest.push_str(&input[..num_start]);
                rest.push(' ');
                rest.push_str(&input[end_byte..]);
                return Some((total, rest));
            }
        }
    }
    None
}

fn extract_date(input: &str, today: NaiveDate) -> Option<(NaiveDate, String)> {
    // Explicit YYYY-MM-DD or MM-DD / MM/DD
    if let Some(res) = extract_numeric_date(input, today) {
        return Some(res);
    }

    // Relative keywords (longer first)
    let relatives = [
        ("大后天", 3_i64),
        ("后天", 2),
        ("明天", 1),
        ("明日", 1),
        ("今天", 0),
        ("今日", 0),
        ("tomorrow", 1),
        ("today", 0),
    ];
    for (kw, offset) in relatives {
        let lower = input.to_ascii_lowercase();
        let hay = if kw.is_ascii() { lower.as_str() } else { input };
        if let Some(pos) = hay.find(kw) {
            let end = pos + kw.len();
            if kw.is_ascii() {
                let prev_ok = input[..pos]
                    .chars()
                    .next_back()
                    .map(|c| !c.is_ascii_alphanumeric())
                    .unwrap_or(true);
                let next_ok = input[end..]
                    .chars()
                    .next()
                    .map(|c| !c.is_ascii_alphanumeric())
                    .unwrap_or(true);
                if !prev_ok || !next_ok {
                    continue;
                }
            }
            let d = today + Duration::days(offset);
            let mut rest = String::with_capacity(input.len());
            rest.push_str(&input[..pos]);
            rest.push(' ');
            rest.push_str(&input[end..]);
            return Some((d, rest));
        }
    }

    // Chinese weekdays: 下周一..下周日, 本周一..本周日, 周一..周日, 星期一..星期日
    let weekdays = [
        ("一", Weekday::Mon),
        ("二", Weekday::Tue),
        ("三", Weekday::Wed),
        ("四", Weekday::Thu),
        ("五", Weekday::Fri),
        ("六", Weekday::Sat),
        ("日", Weekday::Sun),
        ("天", Weekday::Sun),
    ];
    for prefix in ["下星期", "本星期", "下周", "本周", "星期", "周"] {
        for (day_ch, target_wd) in weekdays {
            let pat = format!("{prefix}{day_ch}");
            if let Some(pos) = input.find(&pat) {
                let end = pos + pat.len();
                let current_num = today.weekday().num_days_from_monday() as i64;
                let target_num = target_wd.num_days_from_monday() as i64;
                let delta = if prefix.starts_with('下') {
                    (7 - current_num) + target_num
                } else if prefix.starts_with('本') {
                    target_num - current_num
                } else {
                    let diff = target_num - current_num;
                    if diff < 0 {
                        diff + 7
                    } else {
                        diff
                    }
                };
                let d = today + Duration::days(delta);
                let mut rest = String::with_capacity(input.len());
                rest.push_str(&input[..pos]);
                rest.push(' ');
                rest.push_str(&input[end..]);
                return Some((d, rest));
            }
        }
    }

    None
}

fn extract_numeric_date(input: &str, today: NaiveDate) -> Option<(NaiveDate, String)> {
    // Match YYYY-MM-DD or YYYY/MM/DD
    for tok in input.split_whitespace() {
        let sep = if tok.contains('-') {
            '-'
        } else if tok.contains('/') {
            '/'
        } else {
            continue;
        };
        let parts: Vec<&str> = tok.split(sep).collect();
        let parsed = match parts.as_slice() {
            [y, m, d] if y.len() == 4 => {
                if let (Ok(yi), Ok(mi), Ok(di)) = (y.parse::<i32>(), m.parse::<u32>(), d.parse::<u32>()) {
                    NaiveDate::from_ymd_opt(yi, mi, di)
                } else {
                    None
                }
            }
            [m, d] if (1..=2).contains(&m.len()) && (1..=2).contains(&d.len()) => {
                if let (Ok(mi), Ok(di)) = (m.parse::<u32>(), d.parse::<u32>()) {
                    let candidate = NaiveDate::from_ymd_opt(today.year(), mi, di);
                    candidate.map(|c| {
                        if c < today {
                            NaiveDate::from_ymd_opt(today.year() + 1, mi, di).unwrap_or(c)
                        } else {
                            c
                        }
                    })
                } else {
                    None
                }
            }
            _ => None,
        };
        if let Some(date) = parsed {
            if let Some(pos) = input.find(tok) {
                let mut rest = String::with_capacity(input.len());
                rest.push_str(&input[..pos]);
                rest.push(' ');
                rest.push_str(&input[pos + tok.len()..]);
                return Some((date, rest));
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_plain_task() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 22).unwrap();
        let d = parse_task_input("复习数据结构", today);
        assert_eq!(d.title, "复习数据结构");
        assert_eq!(d.execution_type, ExecutionType::Human);
        assert!(d.planned_date.is_none());
        assert!(d.estimated_minutes.is_none());
    }

    #[test]
    fn parses_today_time_and_title() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 22).unwrap();
        let d = parse_task_input("今天 19:00 复习概率论", today);
        assert_eq!(d.title, "复习概率论");
        assert_eq!(d.planned_date.as_deref(), Some("2026-12-22"));
        assert!(d.due_at.as_deref().unwrap().contains("19:00:00"));
    }

    #[test]
    fn parses_tomorrow_and_duration() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 22).unwrap();
        let d = parse_task_input("明天写博客 60分钟", today);
        assert_eq!(d.title, "写博客");
        assert_eq!(d.planned_date.as_deref(), Some("2026-12-23"));
        assert_eq!(d.estimated_minutes, Some(60));
    }

    #[test]
    fn parses_weekday_and_category() {
        // 2026-12-22 is Tuesday
        let today = NaiveDate::from_ymd_opt(2026, 12, 22).unwrap();
        let d = parse_task_input("周五提交作业 #学习", today);
        assert_eq!(d.title, "提交作业");
        assert_eq!(d.planned_date.as_deref(), Some("2026-12-25"));
        assert_eq!(d.category_hint.as_deref(), Some("学习"));
    }

    #[test]
    fn parses_ai_task_with_agent() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 22).unwrap();
        let d = parse_task_input("Codex 优化游戏 #AI", today);
        assert_eq!(d.execution_type, ExecutionType::Ai);
        assert_eq!(d.ai_agent_hint.as_deref(), Some("Codex"));
        assert_eq!(d.title, "优化游戏");
    }

    #[test]
    fn parses_compound_duration_and_priority() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 22).unwrap();
        let d = parse_task_input("整理存档架构 1小时30分 #开发 !高", today);
        assert_eq!(d.title, "整理存档架构");
        assert_eq!(d.estimated_minutes, Some(90));
        assert_eq!(d.category_hint.as_deref(), Some("开发"));
        assert_eq!(d.priority, Some(Priority::High));
    }
}
