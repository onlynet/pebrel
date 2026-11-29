# 设置面自带底色：#1085 挪出终端卡后补回 `settings_content_bg`

## Status

Accepted（fork 内修复；上游 `main` 在 078e9839 同样存在，像素级观感待实机
验收）

## Context

设置页根节点与导航列按「背景和圆角归 workspace 卡容器」不铺底，
`theme::settings_content_bg`（面板色 × 卡面不透明度）是它唯一的底色。上游
#1085（76f74be1，2026-11-21「cached wallpaper glass」）把设置面从终端卡容器
里挪出来（`workspace/render.rs` 的 `if settings_active { div().flex_1().min_w_0()
.children(content) }`），而底色只在终端卡分支的卡容器上铺——设置面从此无人
铺底。#1085 自己的 note（2026-11-21-workspace-optics）写着「Settings
continues to use its existing background treatment」，代码与意图脱节。

## Evidence

- 合并前的 fork（2c726aba）设置内容渲染在卡容器内：
  `.bg(content_background)` → `card_layer` → `children(content)`。
- `paint_wallpaper` 的 `Window` 层在卡模式（`cover_chrome=false`，默认）直接
  返回，不画任何东西——所以卡模式下设置面无论有没有壁纸都透。
- 本机默认 `blur=None` → `WindowBackgroundAppearance::Transparent`、无壁纸、
  Windows 10：设置页整页透出桌面（2026-11-28 用户报障，安装版 2.5.0
  (61b9ec7a)）。
- 合并后 `render.rs`/`theme.rs`/`wallpaper.rs`/`settings_pane.rs` 与上游
  逐字一致（仅 diff 浮层挂载与 fork 的 `ai_agent_sidebar` 项不同），排除
  合并冲突解决失误。

## Decision

设置分支容器铺 `content_background`（设置时即 `settings_content_bg`，与卡内
同一份），壁纸层画在底色之上、内容之下：按住壁纸滑块的预览（`wallpaper_peek`）
用 `peek_layer`，否则用 `card_layer`——叠放次序与合并前卡内完全一致，只是
不再有圆角与卡缝（#1085 的边到边布局保留）。窗口级的 `window_layer` /
`peek_layer` 不动，设置模式下无底色的标题栏仍靠它。

## Rejected alternatives

- 只在无壁纸时铺底（有壁纸保持上游的透明面）：卡模式下 `Window` 层本就不
  画，透明面透出的是桌面而不是壁纸；条件铺底会把一个确定的 bug 变成随设置
  漂移的两种观感。
- 把设置面塞回终端卡：撤销 #1085 的布局（导航/命令行对齐）改动，不是本
  修复的范围。
- 容器内用 `window_layer`：卡模式它不画，壁纸在设置面就彻底不可见。

## Consequences

设置页在所有平台上都有面板色底（有 Mica/Acrylic 的机器上不再是「玻璃」
直接透出材质，而是与终端卡相同的 `面板色 × 不透明度`——与合并前一致）。
预览壁纸时底色在预览层之下，看到的是「卡内将呈现的样子」而不是桌面之上
的原图。容器区域壁纸会先被窗口级层画一次再被容器盖住，多一次纹理绘制。

## Validation

`settings_navigation/ui_tests.rs::settings_surface_spans_the_row_below_the_title_bar`
钉住承载底色的容器存在且铺满标题栏以下整行（无侧栏、无卡缝）。gpui 测试
读不到像素，底色与壁纸叠放的最终观感由实机验收：无壁纸、默认模糊档位下
设置页应为不透明面板色；设置壁纸后在设置页可见壁纸；按住壁纸滑块可见预览。

## Supersedes

None（补齐 2026-11-21-workspace-optics note 所述「Settings background
retains their composition」在代码里缺失的那一笔）。

## Revisit when

上游在 `main` 上补回设置面底色（届时改为对齐上游实现），或设置面改为
显式的「玻璃」材质设置（底色随设置走而不是恒铺）。
