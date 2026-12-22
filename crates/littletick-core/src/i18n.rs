use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Locale {
    #[default]
    ZhCn,
    EnUs,
    JaJp,
}

impl Locale {
    pub fn from_code(code: &str) -> Self {
        match code {
            "en" | "en-US" | "en_US" => Locale::EnUs,
            "ja" | "ja-JP" | "ja_JP" => Locale::JaJp,
            _ => Locale::ZhCn,
        }
    }

    pub fn code(self) -> &'static str {
        match self {
            Locale::ZhCn => "zh-CN",
            Locale::EnUs => "en-US",
            Locale::JaJp => "ja-JP",
        }
    }
}

pub fn reminder_overrun(locale: Locale) -> &'static str {
    match locale {
        Locale::ZhCn => "这个任务已经超过预计时间，要继续还是切换？",
        Locale::EnUs => "This task is past its estimate. Continue or switch?",
        Locale::JaJp => "このタスクは予定時間を過ぎました。続けますか、切り替えますか？",
    }
}

pub fn reminder_unstarted_planned(locale: Locale, count: usize) -> String {
    match locale {
        Locale::ZhCn => format!("今天还有 {count} 项原定计划没有开始"),
        Locale::EnUs => format!("{count} planned task(s) for today haven't started yet"),
        Locale::JaJp => format!("今日の予定タスクがまだ {count} 件未着手です"),
    }
}

pub fn reminder_budget_overrun(locale: Locale, minutes: i64) -> String {
    match locale {
        Locale::ZhCn => format!("当前今日计划超出可用时间约 {minutes} 分钟，可以随时调整"),
        Locale::EnUs => format!("Today's plan exceeds available time by ~{minutes} min"),
        Locale::JaJp => format!("今日の予定が残り時間を約 {minutes} 分超過しています"),
    }
}

pub fn reminder_idle(locale: Locale) -> &'static str {
    match locale {
        Locale::ZhCn => "有一段时间没看计划了，要不要挑一件轻松的事或先休息？",
        Locale::EnUs => "It's been a while since your last check-in. Pick a task or take a break?",
        Locale::JaJp => "しばらく確認が開いています。次のタスクを選ぶか、少し休みますか？",
    }
}

pub fn reminder_due(locale: Locale, title: &str) -> String {
    match locale {
        Locale::ZhCn => format!("到期提醒：{title}"),
        Locale::EnUs => format!("Due soon: {title}"),
        Locale::JaJp => format!("期限リマインダー：{title}"),
    }
}

pub fn reminder_ai_done(locale: Locale, agent: &str, title: &str) -> String {
    match locale {
        Locale::ZhCn => format!("后台任务已完成：{agent} · {title}，可以稍后查看"),
        Locale::EnUs => format!("Background task completed: {agent} · {title}"),
        Locale::JaJp => format!("バックグラウンドタスク完了：{agent} · {title}"),
    }
}

pub fn reminder_ai_waiting(locale: Locale, agent: &str, title: &str) -> String {
    match locale {
        Locale::ZhCn => format!("后台任务等待确认：{agent} · {title}"),
        Locale::EnUs => format!("Background task waiting for confirmation: {agent} · {title}"),
        Locale::JaJp => format!("確認待ちのバックグラウンドタスク：{agent} · {title}"),
    }
}
