//! 终端输出格式。

use music_core::{Availability, PlatformId, PlatformStatus};

pub fn header(text: &str) {
    println!("\n{text}");
}

pub fn platform_tag(id: PlatformId) -> String {
    format!("[{}]", id.display_name())
}

pub fn status_line(id: PlatformId, status: &PlatformStatus) {
    let desc = match status {
        PlatformStatus::LoggedOut => "未登录".to_string(),
        PlatformStatus::Expired => "登录已过期".to_string(),
        PlatformStatus::LoggedIn { .. } => status.describe(),
    };
    println!("  {:<14} {}", id.display_name(), desc);
}

pub fn availability_line(id: PlatformId, title: &str, artists: &str, avail: &Availability) {
    println!(
        "  {} {} ({}) -> {}",
        platform_tag(id),
        title,
        artists,
        avail.describe()
    );
}

pub fn note(text: &str) {
    println!("  {text}");
}

pub fn warn(text: &str) {
    println!("  ! {text}");
}

pub fn format_duration(secs: u32) -> String {
    format!("{:02}:{:02}", secs / 60, secs % 60)
}
