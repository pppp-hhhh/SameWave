//! 网易云 —— 歌单。
//!
//! 职责：歌单实体本身，不涉及账号收藏关系（那在 user.rs）。
//!
//! 当前只提供参数构造，不伪造读写成功。

/// 歌单详情。注意官方只返回前 10 首，全量必须再调 track/all。
pub const ENDPOINT_DETAIL: &str = "/playlist/detail";

/// 歌单全量曲目。
pub const ENDPOINT_TRACK_ALL: &str = "/playlist/track/all";

pub const ENDPOINT_CREATE: &str = "/playlist/create";
pub const ENDPOINT_DELETE: &str = "/playlist/delete";
pub const ENDPOINT_TRACKS: &str = "/playlist/tracks";
pub const ENDPOINT_UPDATE_NAME: &str = "/playlist/update/name";
pub const ENDPOINT_UPDATE_DESC: &str = "/playlist/update/desc";
pub const ENDPOINT_UPDATE_TAGS: &str = "/playlist/update/tags";
pub const ENDPOINT_CATLIST: &str = "/playlist/catlist";
pub const ENDPOINT_HIGHQUALITY: &str = "/playlist/highquality";

/// 歌单曲目操作。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrackOp {
    Add,
    Del,
}

impl TrackOp {
    pub fn as_param(self) -> &'static str {
        match self {
            TrackOp::Add => "add",
            TrackOp::Del => "del",
        }
    }
}

pub fn build_detail_params(id: &str) -> Vec<(String, String)> {
    vec![("id".to_string(), id.to_string())]
}

pub fn build_track_all_params(id: &str, limit: usize, offset: usize) -> Vec<(String, String)> {
    vec![
        ("id".to_string(), id.to_string()),
        ("limit".to_string(), limit.to_string()),
        ("offset".to_string(), offset.to_string()),
    ]
}

pub fn build_create_params(name: &str, private: bool) -> Vec<(String, String)> {
    vec![
        ("name".to_string(), name.to_string()),
        // 官方取值：0 公开，10 私密。
        (
            "privacy".to_string(),
            if private { "10" } else { "0" }.to_string(),
        ),
    ]
}

/// 删除歌单。对外路由 `/playlist/delete` 用 `id`，多个 id 用逗号分隔；
/// 底层增强实现会把它转换成 `ids='[id]'`，这里保留对外路由口径。
pub fn build_delete_params(id: &str) -> Vec<(String, String)> {
    vec![("id".to_string(), id.to_string())]
}

/// 增删歌单歌曲。对外路由 `/playlist/tracks` 用 `tracks` 逗号串；
/// 底层增强实现使用 `trackIds=JSON.stringify([...])` + `imme=true`。
/// 真实接入时二选一，不能把两套参数混在一起。
pub fn build_tracks_params(
    op: TrackOp,
    playlist_id: &str,
    track_ids: &[&str],
) -> Vec<(String, String)> {
    vec![
        ("op".to_string(), op.as_param().to_string()),
        ("pid".to_string(), playlist_id.to_string()),
        ("tracks".to_string(), track_ids.join(",")),
    ]
}

pub fn build_update_name_params(id: &str, name: &str) -> Vec<(String, String)> {
    vec![
        ("id".to_string(), id.to_string()),
        ("name".to_string(), name.to_string()),
    ]
}

pub fn build_update_desc_params(id: &str, desc: &str) -> Vec<(String, String)> {
    vec![
        ("id".to_string(), id.to_string()),
        ("desc".to_string(), desc.to_string()),
    ]
}

pub fn build_update_tags_params(id: &str, tags: &[&str]) -> Vec<(String, String)> {
    vec![
        ("id".to_string(), id.to_string()),
        ("tags".to_string(), tags.join(",")),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_write_params_without_executing() {
        assert_eq!(
            build_create_params("通勤歌单", true),
            vec![
                ("name".to_string(), "通勤歌单".into()),
                ("privacy".to_string(), "10".into())
            ]
        );
        assert_eq!(
            build_tracks_params(TrackOp::Del, "3778678", &["186016"]),
            vec![
                ("op".to_string(), "del".into()),
                ("pid".to_string(), "3778678".into()),
                ("tracks".to_string(), "186016".into())
            ]
        );
    }
}
