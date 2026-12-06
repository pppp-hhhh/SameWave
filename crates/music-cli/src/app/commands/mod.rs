//! CLI 命令实现按领域拆分；共享的平台选择与搜索能力留在 `app`。

mod account;
mod comment;
mod discovery;
mod local;
mod login;
mod media;
mod migrate;
mod play;
mod playlist;
mod system;

pub(crate) use account::{cmd_account, AccountOptions};
pub(crate) use comment::cmd_comment;
pub(crate) use discovery::{cmd_radio, cmd_recommend, cmd_suggest};
pub(crate) use local::cmd_local;
pub(crate) use login::{
    cmd_login, cmd_logout, cmd_refresh, open_file, write_login_qr, write_login_qr_with_ext,
    LoginOptions,
};
#[cfg(test)]
pub(crate) use login::{import_method_id, resolve_login_method};
#[cfg(test)]
pub(crate) use media::format_publish_time;
pub(crate) use media::{cmd_album, cmd_artist, cmd_mv, cmd_search, cmd_song};
pub(crate) use migrate::cmd_migrate;
pub(crate) use play::cmd_play;
pub(crate) use playlist::cmd_playlist;
pub(crate) use system::{cmd_categories, cmd_kugou_device, cmd_kugou_salt, cmd_sources};
