"""dmgbuild 布局配置：左侧 SameWave.app，右侧 Applications 快捷方式。"""

import os.path

app = defines.get("app")
background = defines.get("background")

files = [app]
symlinks = {"Applications": "/Applications"}
icon_locations = {
    os.path.basename(app): (180, 230),
    "Applications": (480, 230),
}

background = background
window_rect = ((100, 100), (660, 420))
default_view = "icon-view"
show_icon_preview = False
show_status_bar = False
show_tab_view = False
show_toolbar = False
show_pathbar = False
show_sidebar = False
arrange_by = None
grid_offset = (0, 0)
scroll_position = (0, 0)
label_pos = "bottom"
text_size = 14
icon_size = 100

format = "UDZO"
compression_level = 9
