//! 分类搜索、专辑/歌手/单曲/MV 详情与渲染。

use super::super::{
    ensure_platform_enabled, parse_category, parse_platform, platform_order, platforms_for,
    require_keyword, select_hit,
};
use super::playlist::render_tracks;
use crate::render;
use anyhow::{anyhow, Result};
use music_core::{
    Album, AlbumDetail, ArtistDetail, CommentSort, Lyric, MvDetail, PlatformId, SearchCategory,
    SearchHit, SearchQuery, Track,
};

pub async fn cmd_search(
    keyword: &str,
    only: Option<&str>,
    category: &str,
    limit: usize,
    kugou_live: bool,
) -> Result<()> {
    let keyword = require_keyword(keyword)?;
    let category = parse_category(category)?;
    let only = only.map(parse_platform).transpose()?;
    let platforms = platforms_for(kugou_live)?;
    if let Some(id) = only {
        ensure_platform_enabled(&platforms, id)?;
    }

    let order = platform_order(only, None)?;
    let explicit_single = only.is_some();

    let query = SearchQuery::new(keyword, category, limit);

    render::header(&format!(
        "搜索: {keyword}   分类: {}({})",
        category.display_name(),
        category.as_str()
    ));
    if let Some(only) = only {
        render::note(&format!("仅搜索: {}", only.display_name()));
    }

    let results = music_service::aggregate::search_all(&platforms, &order, &query).await;

    let mut total = 0usize;
    for result in results {
        let id = result.platform;
        println!("  {}", render::platform_tag(id));
        match result.result {
            Ok(hits) if hits.is_empty() => render::note("（无结果）"),
            Ok(hits) => {
                total += hits.len();
                for (i, h) in hits.iter().enumerate() {
                    println!("  {i:>2}. {}", h.display_line());
                }
            }
            Err(e) => {
                if explicit_single {
                    return Err(anyhow!("{} 搜索失败: {e}", id.display_name()));
                }
                render::warn(&e.to_string());
            }
        }
    }

    println!();
    render::note(&format!("共 {total} 条结果"));
    println!();
    Ok(())
}

pub async fn cmd_album(
    keyword: &str,
    pick: usize,
    from: Option<&str>,
    only: Option<&str>,
    track_limit: usize,
    kugou_live: bool,
) -> Result<()> {
    let keyword = require_keyword(keyword)?;
    if pick == 0 {
        return Err(anyhow!("--pick 从 1 开始"));
    }

    let only = only.map(parse_platform).transpose()?;
    let preferred = from.map(parse_platform).transpose()?;
    let order = platform_order(only, preferred)?;
    let platforms = platforms_for(kugou_live)?;
    for id in &order {
        ensure_platform_enabled(&platforms, *id)?;
    }

    let (platform_id, album) = select_hit(
        &platforms,
        &order,
        keyword,
        SearchCategory::Album,
        pick,
        |hit| match hit {
            SearchHit::Album(album) => Some(album),
            _ => None,
        },
    )
    .await?;
    let platform = platforms
        .get(&platform_id)
        .ok_or_else(|| anyhow!("{} 适配器未注册", platform_id.display_name()))?;
    tracing::debug!(
        platform = %platform_id,
        album_id = %album.album_id,
        "专辑详情请求"
    );
    let detail = platform
        .album_detail(&album.album_id)
        .await
        .map_err(|error| anyhow!("{} 专辑详情失败: {error}", platform_id.display_name()))?;

    render_album_detail(platform_id, &detail, track_limit);
    println!();
    Ok(())
}

pub async fn cmd_artist(
    keyword: &str,
    pick: usize,
    from: Option<&str>,
    only: Option<&str>,
    song_limit: usize,
    album_limit: usize,
    kugou_live: bool,
) -> Result<()> {
    let keyword = require_keyword(keyword)?;
    if pick == 0 {
        return Err(anyhow!("--pick 从 1 开始"));
    }

    let only = only.map(parse_platform).transpose()?;
    let preferred = from.map(parse_platform).transpose()?;
    let order = platform_order(only, preferred)?;
    let platforms = platforms_for(kugou_live)?;
    for id in &order {
        ensure_platform_enabled(&platforms, *id)?;
    }

    let (platform_id, artist) = select_hit(
        &platforms,
        &order,
        keyword,
        SearchCategory::Artist,
        pick,
        |hit| match hit {
            SearchHit::Artist(artist) => Some(artist),
            _ => None,
        },
    )
    .await?;
    let platform = platforms
        .get(&platform_id)
        .ok_or_else(|| anyhow!("{} 适配器未注册", platform_id.display_name()))?;
    let detail = platform
        .artist_detail(&artist.artist_id)
        .await
        .map_err(|error| anyhow!("{} 歌手详情失败: {error}", platform_id.display_name()))?;

    render_artist_detail(platform_id, &detail, song_limit, album_limit);
    println!();
    Ok(())
}

pub async fn cmd_song(
    keyword: &str,
    pick: usize,
    from: Option<&str>,
    only: Option<&str>,
    info: bool,
    lyrics: bool,
    comments: Option<usize>,
    new_comments: bool,
    similar: Option<usize>,
    kugou_live: bool,
) -> Result<()> {
    let keyword = require_keyword(keyword)?;
    if pick == 0 {
        return Err(anyhow!("--pick 从 1 开始"));
    }
    if new_comments && comments.is_none() {
        return Err(anyhow!("--new 只能与 --comments 一起使用"));
    }
    if comments == Some(0) {
        return Err(anyhow!("--comments 条数必须大于 0"));
    }
    if similar == Some(0) {
        return Err(anyhow!("--similar 条数必须大于 0"));
    }

    let only = only.map(parse_platform).transpose()?;
    let preferred = from.map(parse_platform).transpose()?;
    // 显式指定平台时只查该平台；未指定时按默认顺序找到第一首可用结果。
    let order = platform_order(only, preferred)?;

    let platforms = platforms_for(kugou_live)?;
    for id in &order {
        ensure_platform_enabled(&platforms, *id)?;
    }

    let (platform_id, track) = select_hit(
        &platforms,
        &order,
        keyword,
        SearchCategory::Song,
        pick,
        |hit| match hit {
            SearchHit::Track(track) => Some(track),
            _ => None,
        },
    )
    .await?;
    let platform = platforms
        .get(&platform_id)
        .ok_or_else(|| anyhow!("{} 适配器未注册", platform_id.display_name()))?;

    let show_info = info || (!lyrics && comments.is_none() && similar.is_none());
    render::header(&format!(
        "{} 单曲: {}",
        platform_id.display_name(),
        track.title
    ));
    render::note(&format!(
        "第 {pick} 首 · {} · {}",
        track.artist_names(),
        render::format_duration(track.duration_secs)
    ));

    if show_info {
        let detail = platform
            .song_detail(&track)
            .await
            .map_err(|error| anyhow!("{} 详情失败: {error}", platform_id.display_name()))?;
        render_song_detail(&detail);
        let availability = platform
            .probe(&detail)
            .await
            .map_err(|error| anyhow!("{} 探测失败: {error}", platform_id.display_name()))?;
        render::availability_line(
            detail.source,
            &detail.title,
            &detail.artist_names(),
            &availability,
        );
    }

    if lyrics {
        let lyric = platform
            .lyric(&track)
            .await
            .map_err(|error| anyhow!("{} 歌词失败: {error}", platform_id.display_name()))?;
        render_lyric(&lyric);
    }

    if let Some(limit) = comments {
        let sort = if new_comments {
            CommentSort::New
        } else {
            CommentSort::Hot
        };
        let comments = platform
            .comments(&track, sort, limit)
            .await
            .map_err(|error| anyhow!("{} 评论失败: {error}", platform_id.display_name()))?;
        render_comments(&comments);
    }

    if let Some(limit) = similar {
        let tracks = platform
            .similar_songs(&track, limit)
            .await
            .map_err(|error| anyhow!("{} 相似歌曲失败: {error}", platform_id.display_name()))?;
        render::header("相似歌曲");
        if tracks.is_empty() {
            render::note("（暂无相似歌曲）");
        } else {
            render_tracks(&tracks, 0);
        }
    }

    println!();
    Ok(())
}

pub async fn cmd_mv(
    keyword: &str,
    pick: usize,
    br: u32,
    from: Option<&str>,
    only: Option<&str>,
    kugou_live: bool,
) -> Result<()> {
    let keyword = require_keyword(keyword)?;
    if pick == 0 {
        return Err(anyhow!("--pick 从 1 开始"));
    }
    if !matches!(br, 240 | 480 | 720 | 1080 | 2160) {
        return Err(anyhow!("--br 只支持 240 | 480 | 720 | 1080 | 2160"));
    }

    let only = only.map(parse_platform).transpose()?;
    let preferred = from.map(parse_platform).transpose()?;
    let order = platform_order(only, preferred)?;
    let platforms = platforms_for(kugou_live)?;
    for id in &order {
        ensure_platform_enabled(&platforms, *id)?;
    }

    let (platform_id, mv) = select_hit(
        &platforms,
        &order,
        keyword,
        SearchCategory::Mv,
        pick,
        |hit| match hit {
            SearchHit::Mv(mv) => Some(mv),
            _ => None,
        },
    )
    .await?;
    let platform = platforms
        .get(&platform_id)
        .ok_or_else(|| anyhow!("{} 适配器未注册", platform_id.display_name()))?;
    let detail = platform
        .mv_detail(&mv.mv_id)
        .await
        .map_err(|error| anyhow!("{} MV 详情失败: {error}", platform_id.display_name()))?;
    render_mv_detail(platform_id, &detail);

    let play = platform
        .mv_play_url(&mv.mv_id, br)
        .await
        .map_err(|error| anyhow!("{} MV 取流失败: {error}", platform_id.display_name()))?;
    render::header("MV 播放地址");
    println!("  清晰度: {}p", play.br);
    if let Some(size) = play.size {
        println!("  大小:   {size} 字节");
    }
    println!("  URL:    {}", play.url);
    if let Some(expires) = play.expires_in {
        render::note(&format!("直链约 {expires} 秒后过期，不持久化。"));
    }
    println!();
    Ok(())
}

fn render_mv_detail(platform_id: PlatformId, detail: &MvDetail) {
    render::header(&format!(
        "{} MV: {}",
        platform_id.display_name(),
        detail.mv.title
    ));
    println!("  歌手:     {}", join_artists(&detail.mv.artists));
    println!(
        "  时长:     {}",
        render::format_duration(detail.mv.duration_secs)
    );
    if let Some(date) = &detail.publish_date {
        println!("  发行时间: {date}");
    }
    if let Some(cover) = &detail.mv.cover_url {
        println!("  封面:     {cover}");
    }
    if let Some(description) = &detail.description {
        render_description(description);
    }
    for (label, value, suffix) in [
        ("播放", detail.play_count, "次"),
        ("收藏", detail.subscribed_count, "次"),
        ("分享", detail.share_count, "次"),
        ("评论", detail.comment_count, "条"),
    ] {
        if let Some(value) = value {
            println!("  {label}:     {value} {suffix}");
        }
    }
    if !detail.qualities.is_empty() {
        println!(
            "  清晰度:   {}",
            detail
                .qualities
                .iter()
                .map(|quality| format!("{}p", quality.br))
                .collect::<Vec<_>>()
                .join(" / ")
        );
    }
    println!();
}

fn render_album_detail(platform_id: PlatformId, detail: &AlbumDetail, track_limit: usize) {
    render::header(&format!(
        "{} 专辑: {}",
        platform_id.display_name(),
        detail.album.title
    ));
    println!("  歌手:     {}", join_artists(&detail.album.artists));
    if let Some(count) = detail.album.song_count {
        println!("  曲目数:   {count}");
    }
    if let Some(ms) = detail.publish_time_ms {
        println!("  发行时间: {}", format_publish_time(ms));
    }
    if let Some(company) = &detail.company {
        println!("  发行公司: {company}");
    }
    if !detail.aliases.is_empty() {
        println!("  别名:     {}", detail.aliases.join(" / "));
    }
    println!("  主键:     {}", detail.album.album_id);
    if let Some(cover) = &detail.album.cover_url {
        println!("  封面:     {cover}");
    }
    if let Some(description) = &detail.description {
        render_description(description);
    }

    if track_limit > 0 {
        render::header("专辑曲目");
        if detail.tracks.is_empty() {
            render::note("（暂无曲目）");
        } else {
            let shown = track_limit.min(detail.tracks.len());
            render_tracks(&detail.tracks[..shown], 0);
            if shown < detail.tracks.len() {
                render::note(&format!(
                    "仅显示前 {shown} 首，共 {} 首",
                    detail.tracks.len()
                ));
            }
        }
    }
}

fn render_artist_detail(
    platform_id: PlatformId,
    detail: &ArtistDetail,
    song_limit: usize,
    album_limit: usize,
) {
    render::header(&format!(
        "{} 歌手: {}",
        platform_id.display_name(),
        detail.artist.name
    ));
    if !detail.aliases.is_empty() {
        println!("  别名:     {}", detail.aliases.join(" / "));
    }
    println!("  关注:     {}", if detail.followed { "是" } else { "否" });
    let music = detail
        .music_count
        .map(|count| format!("{count} 首"))
        .unwrap_or_else(|| "未知".into());
    let albums = detail
        .album_count
        .map(|count| format!("{count} 张"))
        .unwrap_or_else(|| "未知".into());
    let mvs = detail
        .mv_count
        .map(|count| format!("{count} 个"))
        .unwrap_or_else(|| "未知".into());
    println!("  作品:     歌曲 {music} · 专辑 {albums} · MV {mvs}");
    println!("  主键:     {}", detail.artist.artist_id);
    if let Some(cover) = &detail.artist.cover_url {
        println!("  头像:     {cover}");
    }
    if let Some(description) = &detail.description {
        render_description(description);
    }

    if song_limit > 0 {
        render::header("热门歌曲");
        if detail.hot_songs.is_empty() {
            render::note("（暂无热门歌曲）");
        } else {
            let shown = song_limit.min(detail.hot_songs.len());
            render_tracks(&detail.hot_songs[..shown], 0);
            if shown < detail.hot_songs.len() || detail.hot_songs_more {
                render::note(&format!(
                    "已显示 {shown} 首{}",
                    if detail.hot_songs_more {
                        "，上游还有更多"
                    } else {
                        ""
                    }
                ));
            }
        }
    }

    if album_limit > 0 {
        render::header("热门专辑");
        if detail.albums.is_empty() {
            render::note("（暂无专辑）");
        } else {
            let shown = album_limit.min(detail.albums.len());
            render_albums(&detail.albums[..shown], 0);
            if shown < detail.albums.len() || detail.albums_more {
                render::note(&format!(
                    "已显示 {shown} 张{}",
                    if detail.albums_more {
                        "，上游还有更多"
                    } else {
                        ""
                    }
                ));
            }
        }
    }
}

fn render_albums(albums: &[Album], offset: usize) {
    for (index, album) in albums.iter().enumerate() {
        let count = album
            .song_count
            .map(|count| format!("{count} 首"))
            .unwrap_or_else(|| "曲目未知".into());
        println!(
            "  {:>3}. {} - {}  [{}]  id={}",
            offset + index + 1,
            album.title,
            join_artists(&album.artists),
            count,
            album.album_id
        );
    }
}

fn join_artists(artists: &[music_core::Artist]) -> String {
    let names: Vec<&str> = artists.iter().map(|artist| artist.name.as_str()).collect();
    if names.is_empty() {
        "未知".into()
    } else {
        names.join("/")
    }
}

fn render_description(text: &str) {
    render::header("简介");
    let max_lines = 8;
    let mut shown = 0;
    for line in text.lines().map(str::trim).filter(|line| !line.is_empty()) {
        if shown >= max_lines {
            render::note("（简介已截断）");
            break;
        }
        println!("  {}", truncate_chars(line, 160));
        shown += 1;
    }
    if shown == 0 {
        render::note("（暂无简介）");
    }
}

fn truncate_chars(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_string();
    }
    let mut out: String = text.chars().take(max).collect();
    out.push('…');
    out
}

/// 把毫秒时间戳按 UTC+8 显示为日期。
pub(crate) fn format_publish_time(ms: u64) -> String {
    let seconds = (ms / 1000).saturating_add(8 * 3600);
    let days = (seconds / 86_400) as i64;
    let (year, month, day) = civil_from_days(days);
    format!("{year:04}-{month:02}-{day:02}")
}

fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let year = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    (
        if month <= 2 { year + 1 } else { year },
        month as u32,
        day as u32,
    )
}

fn render_song_detail(track: &Track) {
    render::header("歌曲详情");
    println!("  标题:     {}", track.title);
    println!("  歌手:     {}", track.artist_names());
    println!(
        "  专辑:     {}",
        track.album.as_deref().unwrap_or("（未知）")
    );
    println!(
        "  时长:     {}",
        render::format_duration(track.duration_secs)
    );
    println!("  主键:     {}", track.source_id);
    if let Some(cover) = &track.cover_url {
        println!("  封面:     {cover}");
    }
    if let Some(credits) = track.credits.summary() {
        println!("  词曲编:   {credits}");
    }
}

fn render_lyric(lyric: &Lyric) {
    render::header("歌词");
    if lyric.is_empty() {
        render::note("（暂无歌词）");
        return;
    }
    for line in &lyric.lines {
        println!("  [{}] {}", format_lyric_time(line.time_ms), line.text);
        if let Some(translated) = lyric
            .translated
            .iter()
            .find(|translated| translated.time_ms == line.time_ms)
        {
            println!("           {}", translated.text);
        }
    }
}

fn render_comments(comments: &[music_core::Comment]) {
    render::header("评论");
    if comments.is_empty() {
        render::note("（暂无评论）");
        return;
    }
    for (index, comment) in comments.iter().enumerate() {
        println!(
            "  {:>2}. {}  [{} 赞]",
            index + 1,
            comment.user_name,
            comment.liked_count
        );
        for line in comment.content.lines() {
            println!("      {line}");
        }
    }
}

fn format_lyric_time(ms: u64) -> String {
    let total_secs = ms / 1000;
    format!("{:02}:{:02}", total_secs / 60, total_secs % 60)
}
