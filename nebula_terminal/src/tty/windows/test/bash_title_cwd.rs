//! 标题协议 cwd 字段的盘符形态回归（分支自有）。从 `mod.rs` 的 `test`
//! 内联模块拆出：`mod.rs` 贴着 2000 行防灾上限，回归测试按既有
//! `test/bash_input.rs` 的子模块形式落位。

use super::run_bash_integration_case;

/// 标题协议的 cwd 字段必须是宿主盘符路径（`C:\Windows`），不能是 MSYS 的
/// `/c/Windows`：宿主侧的新 tab 继承与侧栏并组都按 `D:\…` 形态解析，POSIX
/// 串会被当成来宾路径（用户 10-11）。真 POSIX 路径（来宾自有目录）透传。
/// OSC 7 侧则保持 file URI 里的 `/C:/Windows`（终端解析时去前导斜杠）。
#[test]
fn bash_title_reports_the_host_drive_form_and_osc7_stays_a_uri() {
    run_bash_integration_case(
        r#"
PATH=/usr/bin:/mingw64/bin:$PATH
NEBULA_BASHRC_SOURCED=1
HOME=/__nebula_test_missing_home__
APPDATA=
"#,
        r#"
cd /c/Windows || exit 50
observed="$(__nebula_precmd)"
[[ $observed == *"]2;NEBULA|C:\Windows|"* ]] || exit 51
[[ $observed != *"]2;NEBULA|/c/Windows|"* ]] || exit 52
[[ $observed == *"]7;file://"*"/C:/Windows"* ]] || exit 53
cd /tmp || exit 54
observed="$(__nebula_precmd)"
[[ $observed == *"]2;NEBULA|/tmp|"* ]] || exit 55
"#,
    )
}
